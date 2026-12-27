//! Time the query channel, including contention with the real update path.
use super::*;
use std::time::Instant;

fn stats(name: &str, mut samples: Vec<u128>) {
    samples.sort_unstable();
    let n = samples.len();
    println!(
        "{name} n={n} median={} p95={} max={} us",
        samples[n / 2],
        samples[(n * 95).div_ceil(100) - 1],
        samples[n - 1]
    );
}

#[test]
#[ignore = "read-only check of a stable POPIK_BENCH_ROOT"]
fn local_check_latency() {
    let root = PathBuf::from(std::env::var_os("POPIK_BENCH_ROOT").unwrap());
    assert!(root.is_absolute() && root.parent().is_some() && root.is_dir());
    let mut prefs = Settings {
        folders: vec![root.clone()],
        ..Default::default()
    };
    prefs.set_plan(root.clone(), Plan::Manual);
    let engine = start_with_cache(
        Arc::new(std::sync::RwLock::new(Arc::new(prefs))),
        || {},
        None,
    );
    let recv = || engine.rx.recv_timeout(Duration::from_secs(60)).unwrap();
    let count = loop {
        let r = recv();
        if !r.busy {
            assert!(!r.partial);
            break r.count;
        }
    };
    println!("local rows={count}");
    let mut expected = [None, None];
    for checking in [false, true] {
        if checking {
            engine.tx.send(Request::Check(root.clone())).unwrap();
            assert!(recv().busy);
        }
        let mut samples = vec![];
        let mut finished = false;
        loop {
            let i = samples.len() % 2;
            let start = Instant::now();
            engine.find(Query {
                term: [".rs", ".md"][i].into(),
                ..Default::default()
            });
            loop {
                let r = recv();
                assert!(!r.partial && r.count == count);
                finished |= !r.busy;
                if engine.current(&r)
                    && let Some(hits) = r.hits
                {
                    samples.push(start.elapsed().as_micros());
                    assert_eq!(*expected[i].get_or_insert(hits.len()), hits.len());
                    break;
                }
            }
            if finished && (checking || samples.len() >= 60) {
                break;
            }
            thread::sleep(Duration::from_millis(1));
        }
        stats(if checking { "checking" } else { "idle" }, samples);
    }
}

#[test]
#[ignore = "million synthetic rows, one temporary index"]
fn refresh_latency() {
    const N: usize = 1_000_000;
    BENCH.set(Some(N));
    let engine = start_with_cache(Default::default(), || {}, None);
    BENCH.set(None);
    let recv = || engine.rx.recv_timeout(Duration::from_secs(20)).unwrap();
    while recv().busy {}
    let active = AtomicU64::new(0);
    let mut scan = Scan {
        tx: &engine.tx,
        active: &active,
        revision: 0,
        directories: Default::default(),
        scope: cache::Scope::new(&[], &Settings::default(), None),
        info: Default::default(),
        dirty: false,
        timers: vec![],
        watched: Default::default(),
    };
    let ask = |i: usize| {
        let term = format!("report {:06}", i * 10 + 1);
        let start = Instant::now();
        engine.find(Query {
            term: term.clone(),
            ..Default::default()
        });
        loop {
            let r = recv();
            if engine.current(&r) && r.query.term == term {
                return (
                    start.elapsed().as_micros(),
                    r.count,
                    r.hits.unwrap().len(),
                    r.busy,
                );
            }
        }
    };
    ask(99);
    for mode in ["idle", "status", "patch"] {
        let mut samples = Vec::new();
        for i in 0..40 {
            let mut patch = Update::default();
            if mode == "patch" {
                let path = PathBuf::from(format!(r"D:\Data\Report {:06}.pdf", i * 10 + 1));
                let mut block = Block::default();
                block.push(&mut patch.entries, &path, false, 1, 100);
                block.finish(&mut patch.entries);
                patch.removed.insert(path);
            }
            thread::scope(|s| {
                let (tx, rx) = mpsc::channel();
                let scanner = &mut scan;
                s.spawn(move || {
                    tx.send(()).unwrap();
                    if mode != "idle" {
                        assert!(scanner.emit(patch));
                    }
                });
                rx.recv().unwrap();
                thread::sleep(Duration::from_millis(1));
                let (us, count, hits, _) = ask(i);
                assert_eq!((count, hits), (N, 1));
                samples.push(us);
            });
            // Fence each update so one slow merge cannot spill into the next sample.
            assert_eq!(scan.snapshot().unwrap().len(), N);
        }
        stats(mode, samples);
    }
    let base = std::env::temp_dir().join(format!("popik-refresh-{}", std::process::id()));
    fs::create_dir(&base).unwrap();
    let path = base.join("index.bin");
    scan.scope = cache::Scope::new(&[], &Settings::default(), Some(path.clone()));
    let mut samples = vec![];
    for _ in 0..3 {
        thread::scope(|s| {
            let task = s.spawn(|| assert!(scan.flush()));
            while !task.is_finished() {
                let (us, count, hits, _) = ask(samples.len());
                assert_eq!((count, hits), (N, 1));
                samples.push(us);
            }
        });
    }
    fs::remove_file(path).unwrap();
    fs::remove_dir(base).unwrap();
    stats("saving", samples);
    bench::memory("steady");
    engine.tx.send(Request::Refresh).unwrap();
    // A status-only notification from the last save may still be queued.
    let progress = loop {
        let r = recv();
        if r.busy {
            break r;
        }
    };
    assert!(progress.index.state == CacheState::Building && progress.hits.is_none());
    assert_eq!(progress.count, 0);
    engine.find(Query {
        term: "sysj".into(),
        ..Default::default()
    });
    engine.find(Query {
        term: "report 000001".into(),
        ..Default::default()
    });
    loop {
        let r = recv();
        if !engine.current(&r) {
            continue;
        }
        if r.busy {
            assert!(r.hits.is_none());
            continue;
        }
        assert_eq!(r.count, N);
        assert_eq!(r.query.term, "report 000001");
        assert_eq!(r.hits.unwrap().len(), 1);
        break;
    }
    bench::memory("after rebuild");
}
