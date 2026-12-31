//! A disposable per-user snapshot. Only the scanner reads and writes this file.
use super::*;
use std::io::{self, Read, Write};

// Hash the buffered transfers, not each tiny field. The four-byte checksum
// itself is outside the stream in both supported snapshot formats.
struct Checked<T> {
    inner: T,
    crc: crc32fast::Hasher,
}
impl<T> Checked<T> {
    fn new(inner: T) -> Self {
        Self {
            inner,
            crc: crc32fast::Hasher::new(),
        }
    }
}
impl<T: Read> Read for Checked<T> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.crc.update(&buf[..n]);
        Ok(n)
    }
}
impl<T: Write> Write for Checked<T> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.crc.update(&buf[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

const MAGIC: &[u8] = b"LITIDX02";
const LEGACY: &[u8] = b"LITIDX01";

pub(super) fn key(p: &Path) -> PathBuf {
    p.to_string_lossy().replace('/', "\\").to_lowercase().into()
}

#[derive(Clone)]
pub(super) struct Scope {
    pub roots: Vec<PathBuf>,
    excluded: Vec<PathBuf>,
    file: Option<PathBuf>,
    tmp: Option<PathBuf>,
}

impl Scope {
    pub fn new(
        sources: &[PathBuf],
        settings: &crate::settings::Settings,
        file: Option<PathBuf>,
    ) -> Self {
        let disabled: HashSet<_> = settings.disabled_roots.iter().map(|p| key(p)).collect();
        let mut seen = HashSet::new();
        let mut result = Self {
            roots: Vec::new(),
            excluded: settings.excluded.iter().map(|p| key(p)).collect(),
            tmp: file.as_ref().map(|p| p.with_extension("bin.tmp")),
            file,
        };
        // A disabled nested source must not reappear via a drive scan.
        result.excluded.extend(
            settings
                .disabled_roots
                .iter()
                .filter(|p| p.parent().is_some())
                .map(|p| key(p)),
        );
        let roots = sources
            .iter()
            .filter(|p| !disabled.contains(&key(p)))
            .chain(&settings.folders);
        for path in roots {
            let Ok(p) = std::path::absolute(path) else {
                continue;
            };
            if !result.excluded(&p) && seen.insert(key(&p)) {
                result.roots.push(p);
            }
        }
        result
    }
    pub fn is_root(&self, path: &Path) -> bool {
        self.roots
            .iter()
            .any(|r| r == path || r.as_os_str().eq_ignore_ascii_case(path.as_os_str()))
    }
    // A nested source owns its subtree even when a parent is watched.
    pub fn in_roots(&self, dir: &Path, selected: &HashSet<PathBuf>) -> bool {
        self.roots
            .iter()
            .filter(|p| dir.starts_with(p))
            .max_by_key(|p| p.as_os_str().len())
            .is_some_and(|p| selected.contains(p))
    }
    pub fn excluded(&self, p: &Path) -> bool {
        if self.excluded.is_empty() {
            return false;
        }
        let p = key(p);
        self.excluded.iter().any(|dir| p.starts_with(dir))
    }
    // Call only after validating the parent itself. Its immediate children
    // can be excluded only by rules whose parent is this directory.
    pub fn has_excluded_child(&self, parent: &Path) -> bool {
        !self.excluded.is_empty() && {
            let dir = key(parent);
            self.excluded.iter().any(|p| p.parent() == Some(&dir))
        }
    }
    pub fn own_file(&self, p: &Path) -> bool {
        if !p
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("bin") || e.eq_ignore_ascii_case("tmp"))
        {
            return false;
        }
        self.file.iter().chain(&self.tmp).any(|f| key(p) == key(f))
    }
    fn header(&self) -> io::Result<Vec<u8>> {
        self.scope_header(true)
    }
    fn scope_header(&self, complete: bool) -> io::Result<Vec<u8>> {
        let mut header = MAGIC.to_vec();
        // The third field keeps snapshots made with the complete scope compatible.
        serde_json::to_writer(&mut header, &(&self.roots, &self.excluded, complete))?;
        header.push(0);
        Ok(header)
    }
    #[cfg(test)]
    pub fn load(&self) -> Option<Table> {
        self.restore(false).map(|(entries, _)| entries)
    }
    // An older, narrower snapshot is useful while all its roots are being
    // checked. Manual and offline roots cannot be assumed to get that check.
    pub fn restore(&self, allow_subset: bool) -> Option<(Table, bool)> {
        let file = fs::File::open(self.file.as_ref()?).ok()?;
        let size = file.metadata().ok()?.len();
        let body = file.take(size.checked_sub(4)?);
        let mut input = io::BufReader::with_capacity(128 * 1024, Checked::new(body));
        let mut read = |dest: &mut [u8]| input.read_exact(dest).ok();
        let header = self.header().ok()?;
        let mut buf = vec![0; header.len()];
        read(&mut buf)?;
        let legacy = buf.starts_with(LEGACY);
        if legacy {
            buf[..LEGACY.len()].copy_from_slice(MAGIC);
        }
        let subset = header != buf;
        if subset {
            if !allow_subset {
                return None;
            }
            let old = self.scope_header(false).ok()?;
            if old.len() != buf.len() + 1 {
                return None;
            }
            buf.push(0);
            read(&mut buf[header.len()..])?;
            if buf != old {
                return None;
            }
        }
        let mut num = [0; 8];
        read(&mut num)?;
        let count = u64::from_le_bytes(num);
        if count > size / 18 {
            return None;
        }
        let mut records = Table::default();
        let mut block = Block::default();
        let mut name = Vec::new();
        let mut left = count;
        while left != 0 {
            if !legacy {
                // A run stores the common parent only once. A later patch may
                // append another run with the same parent, preserving rank ties.
                let mut group = [0u8; 8];
                read(&mut group)?;
                let len = u32::from_le_bytes(group[..4].try_into().ok()?) as usize;
                let n = u64::from(u32::from_le_bytes(group[4..].try_into().ok()?));
                if n == 0 || n > left || len > 4 * 32768 {
                    return None;
                }
                buf.resize(len, 0);
                read(&mut buf)?;
                let dir = std::str::from_utf8(&buf).ok()?;
                let parent = Path::new(dir);
                if dir.contains('\0')
                    || parent
                        .components()
                        .any(|c| c == std::path::Component::ParentDir)
                    || !self.roots.iter().any(|root| parent.starts_with(root))
                    || self.excluded(parent)
                {
                    return None;
                }
                let check_children = self.has_excluded_child(parent);
                for _ in 0..n {
                    let mut meta = [0u8; 18];
                    read(&mut meta)?;
                    let len = u16::from_le_bytes([meta[0], meta[1]]) as usize;
                    if len == 0 {
                        return None;
                    }
                    name.resize(len, 0);
                    read(&mut name)?;
                    let name = std::str::from_utf8(&name).ok()?;
                    if matches!(name, "." | "..")
                        || name
                            .as_bytes()
                            .iter()
                            .any(|b| matches!(*b, 0 | b'/' | b'\\' | b':'))
                    {
                        return None;
                    }
                    let modified = u64::from_le_bytes(meta[2..10].try_into().ok()?);
                    let size = u64::from_le_bytes(meta[10..].try_into().ok()?);
                    if check_children
                        || name.as_bytes().last_chunk::<4>().is_some_and(|ext| {
                            ext.eq_ignore_ascii_case(b".bin") || ext.eq_ignore_ascii_case(b".tmp")
                        })
                    {
                        let path = parent.join(name);
                        if self.excluded(&path) || self.own_file(&path) {
                            return None;
                        }
                    }
                    block.push_name(&mut records, parent, name, size == u64::MAX, modified, size);
                }
                left -= n;
                continue;
            }
            left -= 1;
            let mut len = [0; 4];
            read(&mut len)?;
            let len = u32::from_le_bytes(len) as usize;
            if len > 4 * 32768 {
                return None;
            }
            buf.resize(len, 0);
            read(&mut buf)?;
            let s = std::str::from_utf8(&buf).ok()?;
            let path = Path::new(s);
            if s.contains('\0')
                || path
                    .components()
                    .any(|c| c == std::path::Component::ParentDir)
                || !self
                    .roots
                    .iter()
                    .any(|root| path != root && path.starts_with(root))
                || self.excluded(path)
                || self.own_file(path)
            {
                return None;
            }
            read(&mut num)?;
            let modified = u64::from_le_bytes(num);
            read(&mut num)?;
            let size = u64::from_le_bytes(num);
            block.push(&mut records, path, size == u64::MAX, modified, size);
        }
        block.finish(&mut records);
        if !input.buffer().is_empty() || input.get_ref().inner.limit() != 0 {
            return None;
        }
        let checked = input.into_inner();
        let mut file = checked.inner.into_inner();
        let mut expected = [0; 4];
        file.read_exact(&mut expected).ok()?;
        (checked.crc.finalize().to_le_bytes() == expected && file.read(&mut num).ok()? == 0)
            .then_some((records, subset))
    }

    pub fn save(&self, hits: &Table) -> io::Result<()> {
        let (Some(file), Some(tmp)) = (&self.file, &self.tmp) else {
            return Ok(());
        };
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir)?;
        }
        let result = (|| {
            let mut f =
                io::BufWriter::with_capacity(128 * 1024, Checked::new(fs::File::create(tmp)?));
            let mut write = |bytes: &[u8]| f.write_all(bytes);
            write(&self.header()?)?;
            write(&(hits.len() as u64).to_le_bytes())?;
            let mut spelling = [0; 255];
            let mut remaining = hits.iter();
            while let Some(first) = remaining.clone().next() {
                let id = first.folder().id();
                let parent = first.parent();
                let dir = parent.to_str().ok_or(io::ErrorKind::InvalidData)?;
                let n = remaining
                    .clone()
                    .take(u32::MAX as usize)
                    .take_while(|h| {
                        h.folder().id() == id || h.parent().as_os_str() == parent.as_os_str()
                    })
                    .count();
                write(&(dir.len() as u32).to_le_bytes())?;
                write(&(n as u32).to_le_bytes())?;
                write(dir.as_bytes())?;
                for hit in remaining.by_ref().take(n) {
                    let name = hit.name_in(&mut spelling).as_bytes();
                    let mut meta = [0u8; 18];
                    meta[..2].copy_from_slice(&(name.len() as u16).to_le_bytes());
                    meta[2..10].copy_from_slice(&hit.modified().to_le_bytes());
                    meta[10..].copy_from_slice(&hit.size().unwrap_or(u64::MAX).to_le_bytes());
                    write(&meta)?;
                    write(name)?;
                }
            }
            let checked = f.into_inner().map_err(|e| e.into_error())?;
            let mut file_body = checked.inner;
            file_body.write_all(&checked.crc.finalize().to_le_bytes())?;
            file_body.sync_all()?;
            drop(file_body);
            #[cfg(test)]
            bench::consistency::checkpoint(file);
            fs::rename(tmp, file)
        })();
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }
    pub fn enabled(&self) -> bool {
        self.file.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Settings, Shared};
    use std::{
        sync::RwLock,
        time::{Duration, Instant},
    };

    #[test]
    fn previous_scope_requires_full_reconciliation() {
        let file = std::env::temp_dir().join(format!("popik-subset-{}.bin", std::process::id()));
        let scope = Scope::new(
            &[r"C:\sample".into()],
            &Settings::default(),
            Some(file.clone()),
        );
        let mut raw = scope.scope_header(false).unwrap();
        raw.extend(0u64.to_le_bytes());
        raw.extend(crc32fast::hash(&raw).to_le_bytes());
        fs::File::create_new(&file)
            .unwrap()
            .write_all(&raw)
            .unwrap();
        assert!(scope.restore(false).is_none());
        assert!(scope.restore(true).is_some_and(|(r, s)| s && r.is_empty()));
        let other = Scope::new(
            &[r"C:\other".into()],
            &Settings::default(),
            Some(file.clone()),
        );
        assert!(other.restore(true).is_none());
        fs::remove_file(file).unwrap();
    }

    #[test]
    fn legacy_snapshot_and_invalid_group() {
        let root = PathBuf::from(r"C:\test");
        let path = root.join("报告.txt");
        let file = std::env::temp_dir().join(format!("Popik-v1-{}.bin", std::process::id()));
        let scope = Scope::new(&[root], &Settings::default(), Some(file.clone()));
        let mut raw = scope.header().unwrap();
        raw[..8].copy_from_slice(LEGACY);
        raw.extend(1u64.to_le_bytes());
        let text = path.to_str().unwrap();
        raw.extend((text.len() as u32).to_le_bytes());
        raw.extend(text.as_bytes());
        raw.extend(100u64.to_le_bytes());
        raw.extend(90u64.to_le_bytes());
        raw.extend(crc32fast::hash(&raw).to_le_bytes());
        fs::write(&file, raw).unwrap();
        let hits = scope.load().unwrap();
        assert_eq!(hits.view(0).path(), path);
        scope.save(&hits).unwrap();
        let mut raw = fs::read(&file).unwrap();
        let len = raw.len() - 4;
        raw[len - text.rsplit('\\').next().unwrap().len()] = b'\\';
        let crc = crc32fast::hash(&raw[..len]);
        raw[len..].copy_from_slice(&crc.to_le_bytes());
        fs::write(&file, raw).unwrap();
        assert!(scope.load().is_none());
        fs::remove_file(file).unwrap();
    }

    #[test]
    fn default_scope_has_no_product_specific_exclusions() {
        let settings = Settings::default();
        let scope = Scope::new(&[], &settings, None);
        assert!(scope.excluded.is_empty());
        assert!(!scope.excluded(Path::new(r"D:\Photos\12345\Image\Group2")));
    }
    #[test]
    fn disabled_children_stay_out_of_drive_scans() {
        let settings = Settings {
            disabled_roots: vec![r"C:\Users\Demo\Downloads".into(), r"D:\".into()],
            folders: vec![r"D:\Keep".into()],
            ..Default::default()
        };
        let scope = Scope::new(
            &[
                r"C:\".into(),
                r"D:\".into(),
                r"C:\Users\Demo\Downloads".into(),
            ],
            &settings,
            None,
        );
        assert_eq!(scope.roots.len(), 2);
        assert!(scope.is_root(Path::new(r"d:\keep")));
        assert!(scope.excluded(Path::new(r"C:\Users\Demo\downloads\x")));
        assert!(!scope.excluded(Path::new(r"C:\Users\Demo\Downloads2")));
    }
    #[test]
    fn scope_rules_and_cache_integrity() {
        let folder = PathBuf::from(r"D:\试验");
        let disabled = PathBuf::from(r"C:\Downloads");
        let mut settings = Settings {
            folders: vec![folder.clone(), folder.join("TEMP").join("nested")],
            excluded: vec![folder.join("temp")],
            disabled_roots: vec![disabled.clone()],
            ..Default::default()
        };
        let file = std::env::temp_dir().join(format!("popik-snapshot-{}.bin", std::process::id()));
        let scope = Scope::new(&[disabled, folder.clone()], &settings, Some(file.clone()));
        assert_eq!(scope.roots, vec![folder.clone()]);
        assert!(scope.excluded(&folder.join("TeMp").join("a")));
        assert!(!scope.excluded(&folder.join("temp2")));
        let hit = Entry::new(folder.join("实验数据.xlsx"), false, 123, 1234);
        scope.save(&Table::from_hits(&[hit])).unwrap();
        let entries = scope.load().unwrap();
        assert_eq!(entries.view(0).initials(), "sysj.xlsx");
        assert_eq!(entries.view(0).size(), Some(1234));
        settings.excluded.clear();
        assert!(
            Scope::new(&[], &settings, Some(file.clone()))
                .load()
                .is_none()
        );
        let mut buf = fs::read(&file).unwrap();
        let mut extended = buf[..buf.len() - 4].to_vec();
        extended.push(1);
        extended.extend(crc32fast::hash(&extended).to_le_bytes());
        fs::write(&file, extended).unwrap();
        assert!(
            scope.load().is_none(),
            "unexpected bytes before a valid checksum"
        );
        scope
            .save(&Table::from_hits(&[Entry::new(
                folder.join("TeMp"),
                true,
                0,
                0,
            )]))
            .unwrap();
        assert!(scope.load().is_none(), "excluded leaf");
        let n = buf.len();
        buf[n - 6] ^= 1;
        fs::write(&file, &buf).unwrap();
        assert!(scope.load().is_none());
        fs::write(&file, &buf[..12]).unwrap();
        assert!(scope.load().is_none());
        fs::remove_file(file).unwrap();
    }

    fn next(engine: &Search, accept: impl Fn(&Results) -> bool) -> Results {
        let end = Instant::now() + Duration::from_secs(15);
        loop {
            let result = engine
                .rx
                .recv_timeout(end.saturating_duration_since(Instant::now()))
                .unwrap();
            if accept(&result) {
                return result;
            }
        }
    }

    #[test]
    #[ignore = "one full wall-clock minute on local disk"]
    fn real_interval_only_updates_scheduled_directory() {
        use crate::settings::Plan;
        let base = std::env::temp_dir().join(format!("Popik-timer-{}", std::process::id()));
        let manual = base.join("manual");
        let timed = base.join("timed");
        fs::create_dir(&base).unwrap();
        fs::create_dir(&manual).unwrap();
        fs::create_dir(&timed).unwrap();
        let mut prefs = Settings {
            folders: vec![manual.clone(), timed.clone()],
            ..Default::default()
        };
        prefs.set_plan(manual.clone(), Plan::Manual);
        prefs.set_plan(timed.clone(), Plan::Every(1));
        let shared: Shared = Arc::new(RwLock::new(Arc::new(prefs)));
        let file = base.join("index.bin");
        let engine = start_with_cache(shared, || {}, Some(file.clone()));
        assert_eq!(next(&engine, |p| !p.busy).count, 0);
        let start = Instant::now();
        fs::write(manual.join("later"), b"a").unwrap();
        fs::write(timed.join("now"), b"b").unwrap();
        loop {
            let p = engine
                .rx
                .recv_timeout(Duration::from_secs(78).saturating_sub(start.elapsed()))
                .unwrap();
            if !p.busy && p.count != 0 {
                assert!(start.elapsed() >= Duration::from_secs(58));
                assert_eq!(p.count, 1);
                println!(
                    "scheduled scan completed at {:.2} s",
                    start.elapsed().as_secs_f32()
                );
                break;
            }
        }
        engine.find(Query {
            term: "now".into(),
            ..Default::default()
        });
        let hits = next(&engine, |p| p.query.term == "now").hits.unwrap();
        assert_eq!(hits.get(0).unwrap().path(), timed.join("now"));
        drop(engine);
        for path in [manual.join("later"), timed.join("now"), file] {
            fs::remove_file(path).unwrap();
        }
        for dir in [manual, timed, base] {
            fs::remove_dir(dir).unwrap();
        }
    }

    #[test]
    fn manual_and_timed_snapshots_update_independently() {
        use crate::settings::Plan;
        let base = std::env::temp_dir().join(format!("Popik-plan-{}", std::process::id()));
        let a = base.join("manual");
        let b = base.join("timed");
        fs::create_dir(&base).unwrap();
        for dir in [&a, &b] {
            fs::create_dir(dir).unwrap();
            fs::write(dir.join("old"), b"a").unwrap();
        }
        let mut prefs = Settings {
            folders: vec![a.clone(), b.clone()],
            ..Default::default()
        };
        prefs.set_plan(a.clone(), Plan::Manual);
        prefs.set_plan(b.clone(), Plan::Every(60));
        let shared: Shared = Arc::new(RwLock::new(Arc::new(prefs.clone())));
        let file = base.join("index.bin");
        let start = || start_with_cache(shared.clone(), || {}, Some(file.clone()));
        let engine = start();
        assert_eq!(next(&engine, |p| !p.busy).count, 2);
        drop(engine);
        fs::remove_file(a.join("old")).unwrap();
        fs::write(b.join("new"), b"b").unwrap();
        let engine = start();
        let warm = next(&engine, |p| !p.busy);
        assert_eq!(warm.count, 2);
        assert!(warm.index.last.is_empty());
        engine.tx.send(Request::Check(a.clone())).unwrap();
        let one = next(&engine, |p| !p.busy && p.count == 1);
        assert!(one.index.last.contains_key(&a));
        assert!(!one.index.last.contains_key(&b));
        prefs.set_plan(b.clone(), Plan::Auto);
        *shared.write().unwrap() = Arc::new(prefs);
        engine.tx.send(Request::Configure).unwrap();
        next(&engine, |p| {
            !p.busy && p.count == 2 && p.index.last.contains_key(&b)
        });
        fs::write(a.join("new"), b"a").unwrap();
        engine.tx.send(Request::Refresh).unwrap();
        next(&engine, |p| !p.busy && p.count == 3);
        drop(engine);
        for path in [a.join("new"), b.join("old"), b.join("new"), file] {
            fs::remove_file(path).unwrap();
        }
        for dir in [a, b, base] {
            fs::remove_dir(dir).unwrap();
        }
    }

    #[test]
    fn startup_delta_exclusion_and_live_snapshot() {
        let root = std::env::temp_dir().join(format!("Popik-offline-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let file = root.join("index.bin");
        let ignored = root.join("备份");
        fs::create_dir(&ignored).unwrap();
        let keep = root.join("实验数据.xlsx");
        let deleted = root.join("旧.txt");
        let new = root.join("新.txt");
        fs::write(&keep, b"abc").unwrap();
        fs::write(&deleted, b"old").unwrap();
        fs::write(ignored.join("隐藏.txt"), b"skip").unwrap();
        let settings = Settings {
            folders: vec![root.clone()],
            excluded: vec![ignored.clone()],
            search_min_bytes: 1024,
            ..Default::default()
        };
        let shared: Shared = Arc::new(RwLock::new(Arc::new(settings.clone())));
        let start = || start_with_cache(shared.clone(), || {}, Some(file.clone()));
        let engine = start();
        let p = next(&engine, |p| !p.busy);
        assert_eq!(p.count, 2);
        assert_eq!(p.index.state, CacheState::Saved);
        drop(engine);
        fs::rename(&deleted, &new).unwrap();
        fs::write(&keep, b"changed").unwrap();
        let engine = start();
        let restored = next(&engine, |p| p.index.state == CacheState::Checking);
        assert!(restored.busy);
        assert_eq!(restored.count, 2);
        next(&engine, |p| !p.busy);
        let find = |term: &str| {
            engine.find(Query {
                term: term.into(),
                ..Default::default()
            });
            next(&engine, |p| {
                !p.busy && p.query.term == term && p.hits.is_some()
            })
            .hits
            .unwrap()
        };
        engine.find(Query {
            term: "sysj".into(),
            min_bytes: 1024,
            ..Default::default()
        });
        let filtered = next(&engine, |p| p.query.min_bytes == 1024 && p.hits.is_some());
        assert_eq!(filtered.count, 2);
        assert!(filtered.hits.unwrap().is_empty());
        let hits = find("sysj");
        assert_eq!(hits.len(), 1);
        assert_eq!(
            (hits.get(0).unwrap().path(), hits.get(0).unwrap().size()),
            (keep.clone(), Some(7))
        );
        assert_eq!(find("旧").len(), 0);
        assert_eq!(find("新").get(0).unwrap().path(), new);
        drop(engine);

        let engine = start();
        let p = next(&engine, |p| !p.busy);
        assert_eq!(p.index.state, CacheState::Restored);
        assert_eq!(p.count, 2);
        fs::write(ignored.join("不收录.txt"), b"skip").unwrap();
        let live = root.join("实时.txt");
        fs::write(&live, b"live").unwrap();
        engine.find(Query {
            term: "实时 size：≤４Ｂ".into(),
            min_bytes: 1024,
            ..Default::default()
        });
        let p = next(&engine, |p| {
            p.count == 3 && p.hits.as_ref().is_some_and(|h| !h.is_empty())
        });
        assert_eq!(p.hits.unwrap().get(0).unwrap().path(), live);
        next(&engine, |p| p.index.state == CacheState::Saved && !p.busy);
        let saved = Scope::new(&[], &settings, Some(file.clone()))
            .load()
            .unwrap();
        assert_eq!(saved.len(), 3);
        assert!(saved.iter().any(|h| h.path() == live));
        engine.tx.send(Request::Refresh).unwrap();
        next(&engine, |p| p.busy);
        let p = next(&engine, |p| !p.busy);
        assert_eq!(p.count, 3);
        drop(engine);
        fs::write(&file, b"truncated").unwrap();
        let engine = start();
        let p = next(&engine, |p| !p.busy);
        assert_eq!(p.count, 3);
        assert_eq!(p.index.state, CacheState::Saved);
        drop(engine);
        for f in [
            live,
            keep,
            new,
            file,
            ignored.join("隐藏.txt"),
            ignored.join("不收录.txt"),
        ] {
            fs::remove_file(f).unwrap();
        }
        fs::remove_dir(ignored).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    #[ignore = "release snapshot benchmark with local default directories and synthetic large index"]
    fn cache_latency() {
        let file = std::env::temp_dir().join(format!("popik-bench-{}.bin", std::process::id()));
        let shared = Arc::new(RwLock::new(Arc::new(Settings::default())));
        BENCH.set(Some(usize::MAX));
        for mode in ["cold", "warm"] {
            let start = Instant::now();
            let engine = start_with_cache(shared.clone(), || {}, Some(file.clone()));
            if mode == "warm" {
                let p = next(&engine, |p| p.index.state == CacheState::Checking);
                println!("loaded {} in {:?}", p.count, start.elapsed());
            }
            let count = next(&engine, |p| !p.busy).count;
            println!(
                "{mode} checked {count} in {:?}, {} bytes",
                start.elapsed(),
                fs::metadata(&file).unwrap().len()
            );
        }
        BENCH.set(None);
        let scope = Scope::new(
            &[r"D:\项目".into()],
            &Settings::default(),
            Some(file.clone()),
        );
        let mut hits = Table::default();
        let mut block = Block::default();
        for i in 0..300_000 {
            block.push(
                &mut hits,
                Path::new(&format!(r"D:\项目\实验数据{i}.xlsx")),
                false,
                i,
                20,
            );
        }
        block.finish(&mut hits);
        let start = Instant::now();
        scope.save(&hits).unwrap();
        println!(
            "300k save {:?}, {} bytes",
            start.elapsed(),
            fs::metadata(&file).unwrap().len()
        );
        drop(hits);
        let start = Instant::now();
        let entries = scope.load().unwrap();
        println!("300k load {:?}", start.elapsed());
        assert_eq!(entries.len(), 300_000);
        assert_eq!(
            query(
                &entries.owned(),
                &Query {
                    term: "sysj299999".into(),
                    ..Default::default()
                }
            )
            .len(),
            1
        );
        fs::remove_file(file).unwrap();
    }
}
