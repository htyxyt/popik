//! Exercise the live scanner against an independent walk of disposable files.
use super::*;

type Gate = (PathBuf, mpsc::Sender<mpsc::Sender<()>>);
static GATE: std::sync::Mutex<Option<Gate>> = std::sync::Mutex::new(None);
const LIMIT: Duration = Duration::from_secs(30);

fn pause_next(path: &Path) -> mpsc::Receiver<mpsc::Sender<()>> {
    let (ready, paused) = mpsc::channel();
    *GATE.lock().unwrap() = Some((path.to_owned(), ready));
    paused
}

// Only this test's root or snapshot pauses. Never hold the lock while waiting.
pub(in crate::search) fn checkpoint(path: &Path) {
    let gate = GATE.lock().unwrap().take_if(|(p, _)| p == path);
    if let Some((_, ready)) = gate {
        let (resume, wait) = mpsc::channel();
        // Deleting the tree may take longer than waiting for a query. The
        // test owns the only sender and drops it on unwind as well.
        if ready.send(resume).is_ok() {
            let _ = wait.recv();
        }
    }
}

fn next(engine: &Search, accept: impl Fn(&Results) -> bool) -> Results {
    let start = Instant::now();
    loop {
        let r = engine
            .rx
            .recv_timeout(LIMIT.saturating_sub(start.elapsed()))
            .unwrap();
        assert!(!r.partial && r.index.manual.is_empty());
        if engine.current(&r) && accept(&r) {
            return r;
        }
        assert!(start.elapsed() < LIMIT);
    }
}

fn snapshot(engine: &Search, revision: u64) -> Arc<Table> {
    let (tx, rx) = mpsc::channel();
    engine.tx.send(Request::Snapshot(revision, tx)).unwrap();
    rx.recv_timeout(LIMIT).unwrap()
}

pub(in crate::search) fn verify_live(engine: &Search, revision: u64, root: &Path) {
    verify(root, &snapshot(engine, revision));
}

fn verify(root: &Path, rows: &Table) {
    let mut paths = vec![root.to_owned()];
    let mut expected = vec![];
    while let Some(dir) = paths.pop() {
        for item in fs::read_dir(dir).unwrap() {
            let item = item.unwrap();
            let m = item.metadata().unwrap();
            if m.is_dir() {
                paths.push(item.path());
            }
            expected.push((
                item.path(),
                m.is_file().then(|| (m.file_size(), m.last_write_time())),
            ));
        }
    }
    let mut actual: Vec<_> = rows
        .iter()
        .map(|e| (e.path(), e.size().map(|size| (size, e.modified()))))
        .collect();
    expected.sort_unstable();
    actual.sort_unstable();
    assert_eq!(expected.len(), actual.len());
    assert!(
        actual == expected,
        "paths, file sizes or modification times differ"
    );
}

#[test]
#[ignore = "moves and deletes a tree of 9,216 disposable files during indexing"]
fn large_tree_rebuild_and_save() {
    const BRANCHES: usize = 128;
    const PER_BRANCH: usize = 72;
    const FILES: usize = BRANCHES * PER_BRANCH;
    let base = std::env::current_dir()
        .unwrap()
        .join("target")
        .join(format!("live-{}", std::process::id()));
    let root = base.join("root");
    let file = base.join("index.bin");
    let old = root.join("old");
    let moved = root.join("moved");
    let mut data = Fixtures::default();
    data.dir(&base);
    data.dir(&root);
    data.files
        .extend([file.clone(), file.with_extension("bin.tmp")]);
    let mut tree = Fixtures::default();
    tree.dir(&old);
    for i in 0..BRANCHES {
        let dir = old.join(format!("branch-{i}"));
        tree.dir(&dir);
        for j in 0..PER_BRANCH {
            tree.file(dir.join(format!("sample-{j}.txt")));
        }
    }
    let settings = Settings {
        folders: vec![root.clone()],
        ..Default::default()
    };
    let scope = cache::Scope::new(&[], &settings, Some(file.clone()));
    let shared = Arc::new(RwLock::new(Arc::new(settings)));
    let start = || start_with_cache(shared.clone(), || {}, Some(file.clone()));
    let engine = start();
    let find = |term: &str| {
        engine.find(Query {
            term: term.into(),
            ..Default::default()
        })
    };
    next(&engine, |r| !r.busy && r.index.state == CacheState::Saved);
    verify_live(&engine, 0, &root);

    tree.rename(&old, &moved);
    // Reuse the old path before the rename burst has been drained.
    data.dir(&old);
    data.file(old.join("keep.txt"));
    for term in ["sa", "sam", "sample-"] {
        find(term);
    }
    let moved_rows = FILES + BRANCHES + 1;
    let all = next(&engine, |r| {
        !r.busy && r.count == moved_rows + 2 && r.hits.as_ref().is_some_and(|h| h.len() == FILES)
    });
    assert!(
        all.hits
            .unwrap()
            .iter()
            .all(|h| h.path().starts_with(&moved))
    );
    verify_live(&engine, 0, &root);

    let listing = pause_next(&root);
    engine.tx.send(Request::Refresh).unwrap();
    next(&engine, |r| {
        r.index.state == CacheState::Building && r.count == 0
    });
    let finish = listing.recv_timeout(LIMIT).unwrap();
    let latest = root.join("latest");
    tree.rename(&moved, &latest);
    // Recheck both ends of the move before the reader publishes its older
    // listing. A snapshot request fences the two probes on the query thread.
    for path in [&moved, &latest] {
        engine.tx.send(Request::Probe(path.clone())).unwrap();
    }
    for term in ["old", "keep", "sample-"] {
        find(term);
    }
    drop(snapshot(&engine, 1));
    let paused = pause_next(&file);
    finish.send(()).unwrap();
    let last = next(&engine, |r| {
        if r.index.state == CacheState::Building {
            assert!(r.hits.is_none());
        }
        r.index.state == CacheState::Saving && r.hits.is_some()
    });
    assert_eq!(last.query.term, "sample-");
    let hits = last.hits.unwrap();
    assert_eq!(hits.len(), FILES);
    assert!(hits.iter().all(|h| h.path().starts_with(&latest)));
    verify_live(&engine, 1, &root);
    let resume = paused.recv_timeout(LIMIT).unwrap();
    assert!(file.with_extension("bin.tmp").exists());
    drop(tree);
    assert!(!latest.exists());
    for term in ["k", "ke", "keep.txt"] {
        find(term);
    }
    let live = next(&engine, |r| r.hits.is_some());
    assert!(live.busy && live.index.state == CacheState::Saving);
    assert_eq!(live.hits.unwrap().len(), 1);
    resume.send(()).unwrap();
    next(&engine, |r| !r.busy && r.count == 2);
    verify_live(&engine, 1, &root);
    find("sample-");
    assert!(next(&engine, |r| r.hits.is_some()).hits.unwrap().is_empty());
    next(&engine, |r| {
        !r.busy
            && r.index.state == CacheState::Saved
            && scope.load().is_some_and(|rows| rows.len() == 2)
    });
    verify(&root, &scope.load().unwrap());
    drop(engine);

    let restarted = start();
    let restored = next(&restarted, |r| r.index.state == CacheState::Checking);
    assert_eq!(restored.count, 2);
    next(&restarted, |r| !r.busy);
    verify_live(&restarted, 0, &root);
    drop(restarted);
    drop(data);
    assert!(!base.exists());
}
