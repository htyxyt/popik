//! Independent Release processes for comparable measurements. Synthetic by
//! default. The opt-in local measurement only reports counts and timings.
use super::*;
use crate::settings::Settings;
use std::{
    sync::RwLock,
    time::{Duration, Instant},
};
use windows_sys::Win32::System::{ProcessStatus::*, Threading::*};

pub(super) fn memory(label: &str) {
    let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
    // The pseudo handle and output buffer are valid throughout this call.
    unsafe {
        assert_ne!(
            GetProcessMemoryInfo(
                GetCurrentProcess(),
                (&raw mut m).cast(),
                size_of_val(&m) as u32
            ),
            0
        );
    }
    let mib = |n: usize| n as f64 / 1048576.;
    println!(
        "{label} private={:.2} working={:.2} peak_private={:.2} peak_working={:.2} MiB",
        mib(m.PrivateUsage),
        mib(m.WorkingSetSize),
        mib(m.PeakPagefileUsage),
        mib(m.PeakWorkingSetSize)
    );
}

#[test]
#[ignore = "read-only directory measurement, requires POPIK_BENCH_ROOT"]
fn local_metadata_only() {
    let root = PathBuf::from(
        std::env::var_os("POPIK_BENCH_ROOT").expect("select a local benchmark directory"),
    );
    assert!(root.is_absolute() && root.parent().is_some() && root.is_dir());
    let shared = Arc::new(RwLock::new(Arc::new(Settings {
        folders: vec![root],
        ..Default::default()
    })));
    let mut times = vec![];
    for pass in 0..6 {
        let t = Instant::now();
        // No cache path, no default roots in this test process.
        let engine = start_with_cache(shared.clone(), || {}, None);
        let count = loop {
            let r = engine.rx.recv_timeout(Duration::from_secs(90)).unwrap();
            if !r.busy {
                assert!(!r.partial);
                break r.count;
            }
        };
        if pass > 0 {
            times.push(t.elapsed().as_micros());
        }
        assert!(count > 0);
        println!("pass={pass} indexed={count}");
        drop(engine);
        thread::sleep(Duration::from_millis(80));
    }
    times.sort_unstable();
    println!("read-only build median={} us, all={times:?}", times[2]);
    memory("after local scans");
}

// Never walk a directory to delete test data. Track only files we created
// exclusively and remove directories only when empty, even on test unwind.
#[derive(Default)]
struct Fixtures {
    files: Vec<PathBuf>,
    dirs: Vec<PathBuf>,
}
impl Fixtures {
    fn dir(&mut self, path: &Path) {
        fs::create_dir(path).unwrap();
        self.dirs.push(path.to_owned());
    }
    fn file(&mut self, path: PathBuf) {
        use std::io::Write;
        let mut handle = fs::File::create_new(&path).unwrap();
        self.files.push(path);
        handle.write_all(b"data").unwrap();
    }
}
impl Drop for Fixtures {
    fn drop(&mut self) {
        for file in &self.files {
            let _ = fs::remove_file(file);
        }
        for dir in self.dirs.iter().rev() {
            let _ = fs::remove_dir(dir);
        }
    }
}

#[test]
#[ignore = "creates 16,000 temporary files under target"]
fn tree_benchmark() {
    let base = std::env::current_dir()
        .unwrap()
        .join("target")
        .join(format!("tree-{}", std::process::id()));
    let mut fixtures = Fixtures::default();
    fixtures.dir(&base);
    let root = base.join("项目");
    fixtures.dir(&root);
    let cache = base.join("index.bin");
    let folder = |i| root.join(format!("Project-{i:03}"));
    let file = |i, j| {
        folder(i).join(if j % 2 == 0 {
            format!("高温传感器 实验记录-{j:03}.xlsx")
        } else {
            format!("Report sample {j:03}.pdf")
        })
    };
    for i in 0..160 {
        fixtures.dir(&folder(i));
        for j in 0..100 {
            fixtures.file(file(i, j));
        }
    }
    let shared = Arc::new(RwLock::new(Arc::new(Settings {
        folders: vec![root.clone()],
        ..Default::default()
    })));
    let mut timings = [vec![], vec![], vec![]];
    for iteration in 0..5 {
        for warm in [false, true] {
            let start = Instant::now();
            let engine = start_with_cache(shared.clone(), || {}, Some(cache.clone()));
            let mut loaded = false;
            loop {
                let p = engine.rx.recv_timeout(Duration::from_secs(30)).unwrap();
                if warm && !loaded && p.index.state == CacheState::Checking {
                    timings[1].push(start.elapsed().as_micros());
                    loaded = true;
                }
                if !p.busy {
                    timings[if warm { 2 } else { 0 }].push(start.elapsed().as_micros());
                    assert_eq!(p.count, 16160);
                    assert!(!p.partial);
                    assert_eq!(loaded, warm);
                    break;
                }
            }
            for (term, count) in [("gwcgq", 8000), ("report 051", 160), ("高温 xls", 8000)] {
                engine.find(Query {
                    term: term.into(),
                    ..Default::default()
                });
                loop {
                    let p = engine.rx.recv_timeout(Duration::from_secs(10)).unwrap();
                    if p.query.term == term {
                        assert_eq!(p.hits.unwrap().len(), count);
                        break;
                    }
                }
            }
            drop(engine);
            thread::sleep(Duration::from_millis(35));
        }
        if iteration == 4 {
            println!("snapshot={} bytes", fs::metadata(&cache).unwrap().len());
        }
        fs::remove_file(&cache).unwrap();
    }
    for (stage, mut samples) in ["build", "restore", "checked"].into_iter().zip(timings) {
        samples.sort_unstable();
        println!("{stage} median={} us, all={samples:?}", samples[2]);
    }
    memory("tree");
    compare_walkers(&root);
    drop(fixtures);
    assert!(!base.exists());
}

#[test]
#[ignore = "500k in-memory records, half Chinese names"]
fn mixed_benchmark() {
    let mut block = Block::default();
    let mut rows = Table::default();
    memory("before");
    let start = Instant::now();
    for i in 0..500_000 {
        let parent = i / 100;
        let p = if i % 2 == 0 {
            format!(r"D:\研究资料\Project-{parent:04}\高温传感器 实验记录-{i:06}.xlsx")
        } else {
            format!(r"D:\研究资料\Project-{parent:04}\Report sample {i:06}.pdf")
        };
        block.push(&mut rows, Path::new(&p), false, i, 20);
    }
    block.finish(&mut rows);
    println!("constructed={:?}", start.elapsed());
    memory("ready");
    for (term, count) in [
        ("gwcgq", 250_000),
        ("高温 012", 1499),
        ("report 010", 995),
        ("no-such-item", 0),
    ] {
        let q = Query {
            term: term.into(),
            ..Default::default()
        };
        let mut times = [vec![], vec![], vec![]];
        for round in 0..14 {
            for i in 0..3 {
                let k = (round + i) % 3;
                let t = Instant::now();
                let hits = Matcher::default()
                    .rank_with(&rows, &q, &|| false, 1 << k)
                    .unwrap();
                if round >= 1 {
                    times[k].push(t.elapsed().as_micros());
                }
                assert_eq!(hits.len(), count, "{term}");
            }
        }
        for (k, mut time) in times.into_iter().enumerate() {
            time.sort_unstable();
            println!("{term} hits={count} lanes={} median={} us", 1 << k, time[6]);
        }
    }
    memory("queried");
    std::hint::black_box(&rows);
}

// Compare equivalent per-directory work on the same temporary tree.
// Includes metadata and matching keys. No watcher, IPC, sorting or persistence.
fn compare_walkers(root: &Path) {
    let dirs: Vec<_> = fs::read_dir(root)
        .unwrap()
        .map(|d| d.unwrap().path())
        .collect();
    let run = |dirs: &[PathBuf]| {
        let mut rows = Table::default();
        let mut block = Block::default();
        for dir in dirs {
            for item in fs::read_dir(dir).unwrap() {
                let item = item.unwrap();
                let m = item.metadata().unwrap();
                block.push_name(
                    &mut rows,
                    dir,
                    &item.file_name().to_string_lossy(),
                    m.is_dir(),
                    m.last_write_time(),
                    m.file_size(),
                );
            }
        }
        block.finish(&mut rows);
        rows
    };
    let mut timings = [vec![], vec![], vec![]];
    for step in 0..9 {
        for i in 0..3 {
            let k = (step + i) % 3;
            let n = 1 << k;
            let start = Instant::now();
            let hits = if n == 1 {
                run(&dirs)
            } else {
                thread::scope(|scope| {
                    let handles: Vec<_> = dirs
                        .chunks(dirs.len().div_ceil(n))
                        .map(|slice| scope.spawn(move || run(slice)))
                        .collect();
                    let mut table = Table::default();
                    for h in handles {
                        table.append(h.join().unwrap());
                    }
                    table
                })
            };
            timings[k].push(start.elapsed().as_micros());
            assert_eq!(hits.len(), 16000);
            assert_eq!(
                hits.iter()
                    .filter(|h| h.initials().starts_with("gwcgq"))
                    .count(),
                8000
            );
        }
    }
    for (k, mut sample) in timings.into_iter().enumerate() {
        sample.sort_unstable();
        println!(
            "walk workers={} median={} us, all={sample:?}",
            1 << k,
            sample[4]
        );
    }
}

// Compare only ranking and materialization after a broad query has matched.
// Both methods start with identical keys. The tie breaker is the row index.
#[test]
#[ignore = "isolated ranking experiment on 250k synthetic hits"]
fn first_page_experiment() {
    use std::hint::black_box;
    const PAGE: usize = 256;
    let mut rows = Table::default();
    let mut block = Block::default();
    for i in 0..250_000u64 {
        let n = (i * 48271) % 250_000;
        let suffix = "x".repeat((n % 53) as usize);
        let name = if n.is_multiple_of(3) {
            format!("report-{n}-{suffix}.txt")
        } else {
            format!("{suffix}-{n}-report.txt")
        };
        block.push_name(&mut rows, Path::new(r"D:\sample"), &name, false, i, 10);
    }
    block.finish(&mut rows);
    let rows = rows.owned();
    let keys: Vec<_> = rows
        .iter()
        .enumerate()
        .map(|(i, h)| {
            (
                u32::from(h.score("report").unwrap()) * 2 + 1,
                h.lower().chars().count() as u32,
                i,
            )
        })
        .collect();
    let mut reference = keys.clone();
    reference.sort_unstable();
    println!(
        "hits={} hit_bytes={} key_bytes={} u32_bytes={}",
        keys.len(),
        size_of::<Hit>(),
        size_of_val(&keys[0]),
        size_of::<u32>()
    );
    let mut samples = [Vec::new(), Vec::new()];
    for round in 0..23 {
        for k in 0..2 {
            let mode = (round + k) % 2;
            let mut ranked = keys.clone();
            let t = Instant::now();
            let count = if mode == 1 {
                ranked.select_nth_unstable(PAGE);
                PAGE
            } else {
                ranked.len()
            };
            ranked[..count].sort_unstable();
            let page: Vec<_> = ranked[..count]
                .iter()
                .map(|key| rows[key.2].clone())
                .collect();
            black_box(&page);
            let us = t.elapsed().as_micros();
            if round >= 2 {
                samples[mode].push(us);
            }
            assert_eq!(&ranked[..PAGE], &reference[..PAGE]);
            assert!(
                page.iter()
                    .zip(&reference)
                    .all(|(a, key)| a.same(&rows[key.2]))
            );
            // Sorting the remainder later must still recover the full order.
            if mode == 1 {
                ranked[PAGE..].sort_unstable();
                assert_eq!(ranked, reference);
            }
        }
    }
    for (i, mut times) in samples.into_iter().enumerate() {
        times.sort_unstable();
        println!(
            "mode={} median={} us p95={} us",
            ["full", "page"][i],
            times[10],
            times[19]
        );
    }
}
