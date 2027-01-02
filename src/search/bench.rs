//! Independent Release processes for comparable measurements. Synthetic by
//! default. The opt-in local measurement only reports counts and timings.
pub(super) mod consistency;
use super::*;
use crate::settings::Settings;
use std::{
    sync::RwLock,
    time::{Duration, Instant},
};
use windows_sys::Win32::System::{ProcessStatus::*, Threading::*};

pub(super) fn sample() -> Option<Table> {
    let file = std::env::var_os("POPIK_BENCH_SNAPSHOT")?;
    cache::Scope::new(&roots(), &Settings::default(), Some(file.into())).load()
}

#[test]
#[ignore = "read-only POPIK_BENCH_SNAPSHOT and an isolated temporary output"]
fn snapshot_round_trip() {
    use std::io::Read;
    let table = sample().expect("snapshot matching the default roots");
    let temp = std::env::temp_dir().join(format!("popik-check-{}", std::process::id()));
    fs::create_dir(&temp).unwrap();
    let out = temp.join("check.bin");
    let start = Instant::now();
    let saved = cache::Scope::new(&roots(), &Settings::default(), Some(out.clone())).save(&table);
    println!("rows={} save={:?}", table.len(), start.elapsed());
    let equal = || -> std::io::Result<bool> {
        let mut a = fs::File::open(std::env::var_os("POPIK_BENCH_SNAPSHOT").unwrap())?;
        let mut b = fs::File::open(&out)?;
        let mut left = a.metadata()?.len();
        if left != b.metadata()?.len() {
            return Ok(false);
        }
        let mut src = [0; 65536];
        let mut dst = [0; 65536];
        while left != 0 {
            let n = left.min(src.len() as u64) as usize;
            a.read_exact(&mut src[..n])?;
            b.read_exact(&mut dst[..n])?;
            if src[..n] != dst[..n] {
                return Ok(false);
            }
            left -= n as u64;
        }
        Ok(true)
    };
    let result = saved.and_then(|_| equal());
    let _ = fs::remove_file(out);
    fs::remove_dir(temp).unwrap();
    assert!(result.unwrap(), "snapshot encoding changed");
}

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
#[ignore = "Opt-in local drive benchmark, reports aggregates only"]
fn first_use() {
    let start = Instant::now();
    BENCH.set(Some(usize::MAX));
    let shared = Arc::new(RwLock::new(Arc::new(Settings::default())));
    let engine = start_with_cache(shared, || {}, None);
    BENCH.set(None);
    let mut report = Duration::from_secs(10);
    let mut first = false;
    let mut found = false;
    loop {
        let r = engine.rx.recv_timeout(Duration::from_secs(600)).unwrap();
        if start.elapsed() >= report {
            println!("progress={} {:?}", r.count, start.elapsed());
            report = start.elapsed() + Duration::from_secs(20);
        }
        if !first && r.index.state == CacheState::Expanding && r.count > 0 {
            println!(
                "fixed={} first={} {:?}",
                r.index
                    .sources
                    .iter()
                    .filter(|p| p.parent().is_none())
                    .count(),
                r.count,
                start.elapsed()
            );
            first = true;
            engine.find(Query {
                term: "e".into(),
                ..Default::default()
            });
        } else if first && !found && r.hits.as_ref().is_some_and(|h| !h.is_empty()) {
            println!("first query {:?}", start.elapsed());
            found = true;
            engine.find(Query::default());
        }
        if !r.busy {
            println!(
                "done={} {:?} partial={}",
                r.count,
                start.elapsed(),
                r.partial
            );
            memory("complete");
            assert!(first && found);
            break;
        }
    }
}

#[test]
#[ignore = "synthetic queries or an opt-in read-only POPIK_BENCH_SNAPSHOT"]
fn query_sequences() {
    if std::env::var_os("POPIK_BENCH_SNAPSHOT").is_some() {
        let table = sample().expect("compatible local snapshot");
        println!("local rows={}", table.len());
        measure_queries(&table, true);
        return;
    }
    for (per, chinese, n) in [(100, 10, 1_000_000), (3, 70, 120_000)] {
        let mut table = Table::default();
        let mut block = Block::default();
        for d in 0..n / per {
            let dir = PathBuf::from(format!(
                r"D:\Lab\archive\实验资料\run-{:05}",
                d * 7919 % (n / per)
            ));
            for j in 0..per {
                let i = d * per + j;
                let ext = ["txt", "pdf", "jpg", "rs"][i % 4];
                let label = if i % 100 < chinese {
                    "实验数据"
                } else {
                    "report"
                };
                let serial = if per == 100 { j } else { i };
                let name = format!("{label}-{serial:06}.{ext}");
                block.push_name(
                    &mut table,
                    &dir,
                    &name,
                    false,
                    i as u64,
                    (i * 7919 % 999983) as u64,
                );
            }
        }
        block.finish(&mut table);
        assert_eq!(table.len(), n);
        println!("rows={n} per={per} chinese={chinese}%");
        measure_queries(&table, false);
    }
}

fn measure_queries(table: &Table, local: bool) {
    memory("ready");
    let plain = |term: &str| Query {
        term: term.into(),
        ..Default::default()
    };
    let mut matcher = Matcher::default();
    let mut measure = |name: &str, q: Query, passes: usize| {
        let mut times = Vec::new();
        let mut signature = None;
        for pass in 0..=passes {
            matcher.clear();
            let mut seed = |q| {
                matcher.rank_with(table, &q, &|| false, 4).unwrap();
            };
            if matches!(name, "prefix" | "erase" | "text" | "picture" | "reset") {
                seed(plain("sysj"));
            }
            if name == "erase" {
                seed(plain("sysj 000001"));
            }
            if matches!(name, "picture" | "reset") {
                seed(Query {
                    category: Category::Text,
                    ..plain("sysj")
                });
            }
            let t = Instant::now();
            let ids = matcher.rank_with(table, &q, &|| false, 4).unwrap();
            let us = t.elapsed().as_micros();
            if pass > 0 {
                times.push(us);
            }
            let sig = (
                ids.len(),
                ids.iter()
                    .fold(0u64, |h, &v| h.wrapping_mul(31).wrapping_add(v as u64)),
            );
            assert_eq!(*signature.get_or_insert(sig), sig);
        }
        times.sort_unstable();
        let (count, hash) = signature.unwrap();
        println!(
            "{name} count={count} hash={hash:x} median={} max={} us",
            times[passes / 2],
            times[passes - 1]
        );
    };
    if local {
        for (name, term) in [
            ("common", "pdf"),
            ("zh", "文"),
            ("pinyin", "wj"),
            ("english", "report"),
        ] {
            measure(name, plain(term), 7);
        }
        measure(
            "path",
            Query {
                sort: Some((Column::Path, false)),
                ..plain("e")
            },
            3,
        );
        memory("done");
        return;
    }
    for (name, term) in [
        ("pinyin", "sysj"),
        ("hanzi", "实验"),
        ("roman", "shiyanshuju"),
        ("prefix", "sysj 000001"),
        ("erase", "sysj"),
        ("logic", "报告 | sysj !jpg"),
    ] {
        measure(name, plain(term), 7);
    }

    for (name, category) in [
        ("text", Category::Text),
        ("picture", Category::Image),
        ("reset", Category::All),
    ] {
        measure(
            name,
            Query {
                category,
                ..plain("sysj")
            },
            5,
        );
    }
    measure(
        "path",
        Query {
            sort: Some((Column::Path, false)),
            ..plain("path:lab")
        },
        3,
    );
    memory("done");
}

#[test]
#[ignore = "in-memory directory selectivity and explicit column sorting"]
fn directory_queries() {
    for per in [100, 4, 1] {
        let n = if per == 1 { 200_000 } else { 1_000_000 };
        let mut table = Table::default();
        let mut block = Block::default();
        for d in 0..n / per {
            let folder = PathBuf::from(format!(
                r"D:\archive\lab{:03}\实验数据\2026\run-{d:07}",
                d % 100
            ));
            for j in 0..per {
                let i = d * per + j;
                let name = if i % 4 == 0 {
                    format!("高温传感器-{j:04}.png")
                } else {
                    format!("report-{i:07}.txt")
                };
                block.push_name(
                    &mut table,
                    &folder,
                    &name,
                    false,
                    i as u64,
                    (i as u64 * 7919) % 999983,
                );
            }
        }
        block.finish(&mut table);
        assert_eq!(table.len(), n);
        println!("rows={n} per={per}");
        memory("ready");
        for (term, count, sort) in [
            ("path:lab042", n / 100, None),
            (
                "path:lab042 传感器",
                if per == 1 { 0 } else { n / 400 },
                None,
            ),
            ("path:archive", n, None),
            ("path:missing", 0, None),
            ("传感器", n / 4, None),
            ("png", n / 4, Some((Column::Size, false))),
        ] {
            if per != 100 && sort.is_some() {
                continue;
            }
            let q = Query {
                term: term.into(),
                sort,
                ..Default::default()
            };
            let mut times = vec![];
            let mut expected = None;
            for pass in 0..23 {
                let mut matcher = Matcher::default();
                let t = Instant::now();
                let ids = matcher.rank_with(&table, &q, &|| false, 4).unwrap();
                let us = t.elapsed().as_micros();
                assert_eq!(ids.len(), count);
                let checksum = ids
                    .iter()
                    .fold(0u64, |h, &id| h.wrapping_mul(31).wrapping_add(id as u64));
                assert_eq!(*expected.get_or_insert(checksum), checksum);
                if pass >= 3 {
                    times.push(us);
                }
            }
            times.sort_unstable();
            println!(
                "{term} {count} {expected:x?} median={} p95={} us",
                times[9], times[18]
            );
        }
        memory("end");
    }
}

#[test]
#[ignore = "one million in-memory rows, one disposable snapshot"]
fn snapshot_and_typing() {
    let base = std::env::current_dir()
        .unwrap()
        .join("target")
        .join(format!("snap-{}", std::process::id()));
    let mut fixtures = Fixtures::default();
    fixtures.dir(&base);
    let file = base.join("index.bin");
    fixtures
        .files
        .extend([file.clone(), file.with_extension("bin.tmp")]);
    let root = PathBuf::from(r"D:\bench");
    let scope = cache::Scope::new(
        std::slice::from_ref(&root),
        &Settings {
            excluded: vec![root.join("skip")],
            ..Default::default()
        },
        Some(file.clone()),
    );
    let mut table = Table::default();
    let mut block = Block::default();
    for d in 0..10000 {
        let parent = root.join(format!("run-{d}"));
        for j in 0..100 {
            let i = d * 100 + j;
            let name = if j % 4 == 0 {
                format!("实验数据-{i:06}.xlsx")
            } else {
                format!("report-{i:06}.pdf")
            };
            block.push_name(&mut table, &parent, &name, false, i, i * 7919 % 999983);
        }
    }
    block.finish(&mut table);
    memory("ready");
    let mut times = [vec![], vec![], vec![], vec![]];
    let mut crc = None;
    for pass in 0..6 {
        let start = Instant::now();
        scope.save(&table).unwrap();
        let save = start.elapsed();
        let start = Instant::now();
        let restored = scope.load().unwrap();
        let load = start.elapsed();
        assert_eq!(restored.len(), 1_000_000);
        drop(restored);
        use std::io::{Read, Seek, SeekFrom};
        let mut f = fs::File::open(&file).unwrap();
        let mut tail = [0u8; 4];
        let bytes = f.seek(SeekFrom::End(-4)).unwrap() + 4;
        f.read_exact(&mut tail).unwrap();
        let sig = (bytes, u32::from_le_bytes(tail));
        assert_eq!(*crc.get_or_insert(sig), sig);
        let mut m = Matcher::default();
        let mut q = Query {
            term: "sysj".into(),
            ..Default::default()
        };
        assert_eq!(m.rank(&table, &q, &|| false).unwrap().len(), 250000);
        q.term.push_str(" 010");
        let start = Instant::now();
        let hits = m.rank(&table, &q, &|| false).unwrap();
        let refine = start.elapsed();
        assert!(!hits.is_empty());
        q.term = "xlsx".into();
        q.sort = Some((Column::Size, false));
        let start = Instant::now();
        let ids = m.rank(&table, &q, &|| false).unwrap();
        let sort = start.elapsed();
        assert_eq!(ids.len(), 250000);
        assert!(ids.is_sorted_by_key(|&id| table.view(id).size()));
        if pass > 0 {
            for (times, elapsed) in times.iter_mut().zip([save, load, refine, sort]) {
                times.push(elapsed.as_micros());
            }
        }
    }
    // Compare the same broad query on the same table, alternating order.
    let mut samples = [Vec::new(), Vec::new()];
    let mut m = Matcher::default();
    let base = Arc::new(root.join("run-9000"));
    for i in 0..22 {
        for b in [i % 2, 1 - i % 2] {
            let q = Query {
                term: "xlsx".into(),
                nearby: (b == 1).then(|| base.clone()),
                ..Default::default()
            };
            m.clear();
            let start = Instant::now();
            let hits = m.rank(&table, &q, &|| false).unwrap();
            if i > 0 {
                samples[b].push(start.elapsed().as_micros());
            }
            assert_eq!(hits.len(), 250000);
            assert_eq!(hits[0] >= 900000 && hits[0] < 900100, b == 1);
        }
    }
    for (i, values) in samples.iter_mut().enumerate() {
        values.sort_unstable();
        println!(
            "nearby={i} hits=250000 median={} p95={} us",
            values[10], values[19]
        );
    }
    println!("snapshot={crc:?}");
    for (name, mut values) in ["save", "load", "refine", "sort"].into_iter().zip(times) {
        values.sort_unstable();
        println!("{name} median={} us {values:?}", values[2]);
    }
    memory("after");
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

#[test]
#[ignore = "first query on a stable read-only POPIK_BENCH_ROOT, isolated cache"]
fn first_search() {
    use std::io::{Read, Seek, SeekFrom};
    let root = PathBuf::from(std::env::var_os("POPIK_BENCH_ROOT").unwrap());
    assert!(root.is_absolute() && root.parent().is_some() && root.is_dir());
    let shared = Arc::new(RwLock::new(Arc::new(Settings {
        folders: vec![root.clone()],
        ..Default::default()
    })));
    let base = std::env::current_dir()
        .unwrap()
        .join("target")
        .join(format!("first-{}", std::process::id()));
    assert!(!base.starts_with(&root));
    let mut fixtures = Fixtures::default();
    fixtures.dir(&base);
    let file = base.join("index.bin");
    fixtures
        .files
        .extend([file.clone(), file.with_extension("bin.tmp")]);
    let mut times = [vec![], vec![], vec![]];
    let mut expected = None;
    for pass in 0..8 {
        let start = Instant::now();
        let engine = start_with_cache(shared.clone(), || {}, Some(file.clone()));
        engine.find(Query {
            term: "path:src".into(),
            ..Default::default()
        });
        let mut result = None;
        let count = loop {
            let r = engine.rx.recv_timeout(Duration::from_secs(90)).unwrap();
            assert!(!r.partial);
            if engine.current(&r)
                && let Some(hits) = r.hits
            {
                assert!(result.is_none());
                result = Some((start.elapsed(), r.count, hits.len()));
            }
            if !r.busy && result.is_some() {
                assert_eq!(r.index.state, CacheState::Saved);
                break r.count;
            }
        };
        let saved = start.elapsed();
        let (first, seen, hits) = result.unwrap();
        assert_eq!(seen, count);
        drop(engine);
        let mut f = fs::File::open(&file).unwrap();
        let bytes = f.seek(SeekFrom::End(-4)).unwrap() + 4;
        let mut crc = [0; 4];
        f.read_exact(&mut crc).unwrap();
        drop(f);
        let sig = (count, hits, bytes, u32::from_le_bytes(crc));
        assert_eq!(*expected.get_or_insert(sig), sig);
        let read = Instant::now();
        let restored = cache::Scope::new(&[], &shared.read().unwrap(), Some(file.clone()))
            .load()
            .unwrap();
        let loaded = read.elapsed();
        assert_eq!(restored.len(), count);
        fs::remove_file(&file).unwrap();
        if pass > 0 {
            for (t, v) in times.iter_mut().zip([first, saved, loaded]) {
                t.push(v.as_micros());
            }
        }
        if pass == 0 {
            println!("rows hits bytes checksum {sig:?}, first={first:?} saved={saved:?}");
        }
    }
    for (label, mut values) in ["first", "saved", "load"].into_iter().zip(times) {
        values.sort_unstable();
        println!("{label} median={} us {values:?}", values[3]);
    }
    memory("finished");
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
    fn rename(&mut self, from: &Path, to: &Path) {
        fs::rename(from, to).unwrap();
        for path in self.files.iter_mut().chain(&mut self.dirs) {
            if let Ok(relative) = path.strip_prefix(from) {
                *path = to.join(relative);
            }
        }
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

#[test]
#[ignore = "million synthetic rows and a move of 512 disposable files"]
fn moved_tree_latency() {
    const N: usize = 1_000_000;
    let root = std::env::temp_dir().join(format!("popik-move-{}", std::process::id()));
    let mut data = Fixtures::default();
    data.dir(&root);
    let from = root.join("before");
    let to = root.join("after");
    data.dir(&from);
    for i in 0..32 {
        let dir = from.join(format!("folder-{i}"));
        data.dir(&dir);
        for j in 0..16 {
            data.file(dir.join(format!("popik-move-sample-{j}.txt")));
        }
    }
    let shared = Arc::new(RwLock::new(Arc::new(Settings {
        folders: vec![root.clone()],
        ..Default::default()
    })));
    BENCH.set(Some(N));
    let engine = start_with_cache(shared, || {}, None);
    BENCH.set(None);
    let recv = || engine.rx.recv_timeout(Duration::from_secs(15)).unwrap();
    while recv().busy {}
    engine.find(Query {
        term: "popik-move-sample".into(),
        ..Default::default()
    });
    let hits = loop {
        let r = recv();
        if engine.current(&r)
            && let Some(h) = r.hits
        {
            break h;
        }
    };
    assert_eq!(hits.len(), 512);
    assert!(hits.iter().all(|h| h.path().starts_with(&from)));
    drop(hits);
    let t = Instant::now();
    data.rename(&from, &to);
    loop {
        let r = recv();
        if let Some(hits) = r.hits {
            if hits.iter().any(|h| h.path().starts_with(&from)) {
                continue;
            }
            println!("old paths gone after {:?}, new={}", t.elapsed(), hits.len());
            if hits.len() == 512 {
                assert!(hits.iter().all(|h| h.path().starts_with(&to)));
                assert_eq!(r.count, N + 545);
                break;
            }
        }
    }
    drop(engine);
    drop(data);
    assert!(!root.exists());
}
