#[cfg(test)]
mod bench;
mod cache;
mod category;
pub use category::Category;
mod column_sort;
pub(crate) mod filters;
use column_sort::sort_rows;
#[cfg(test)]
mod fixtures;
mod index;
pub(crate) mod priority;
mod schedule;
mod syntax;
mod volume;
use syntax::Expr;
#[cfg(test)]
use syntax::highlights;
pub(crate) use syntax::{Highlights, normalize};

use pinyin::ToPinyin;
use std::{
    collections::{HashSet, VecDeque},
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    ptr::null_mut,
    sync::{Arc, mpsc},
    thread,
};
use windows_sys::Win32::{System::Com::CoTaskMemFree, UI::Shell::*};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Column {
    Name,
    Path,
    Modified,
    Size,
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Query {
    pub term: String,
    pub category: Category,
    pub attached: bool,
    pub min_bytes: u64,
    pub nearby: Option<Arc<PathBuf>>,
    pub sort: Option<(Column, bool)>,
}
impl Query {
    pub fn order(&self) -> Option<(Column, bool)> {
        self.sort
    }
}

mod record;
#[cfg(test)]
use record::Entry;
use record::{Block, Table};
pub use record::{Hit, Kind};
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(test)]
fn query(entries: &[Entry], q: &Query) -> Vec<Hit> {
    Matcher::default().run(entries, q)
}

// OR and NOT can widen a result while typing. Reuse candidates only when
// both queries are ordinary conjunctions and the previous text is a prefix.
#[derive(Default)]
struct Matcher {
    priorities: priority::Compiled,
    filters: filters::Filters,
    patterns: Vec<regex::Regex>,
    term: String,
    candidates: Vec<usize>,
    category: Category,
    min_bytes: u64,
}
impl Matcher {
    fn clear(&mut self) {
        self.term.clear();
        self.candidates = Vec::new();
    }
    fn set_filters(&mut self, filters: &filters::Filters) {
        if &self.filters != filters {
            let field = filters::Field::Pattern;
            if self.filters.list(field) != filters.list(field) {
                self.patterns = filters.compiled();
            }
            self.filters.clone_from(filters);
            self.clear();
        }
    }
    fn configure(&mut self, rules: &priority::Rules) {
        if self.priorities.update(rules) {
            self.clear();
        }
    }
    #[cfg(test)]
    fn run(&mut self, entries: &[Entry], q: &Query) -> Vec<Hit> {
        let table = Table::from_hits(entries);
        self.rank(&table, q, &|| false)
            .unwrap()
            .into_iter()
            .map(|id| table.hit(id))
            .collect()
    }
    fn rank(
        &mut self,
        entries: &Table,
        q: &Query,
        cancelled: &(impl Fn() -> bool + Sync),
    ) -> Option<Vec<usize>> {
        let workers = if entries.len() < 200_000 || q.term.trim().is_empty() {
            1
        } else {
            thread::available_parallelism()
                .map_or(1, |n| n.get().min(4).min(entries.len() / 100_000))
        };
        self.rank_with(entries, q, cancelled, workers)
    }
    fn rank_with(
        &mut self,
        entries: &Table,
        q: &Query,
        cancelled: &(impl Fn() -> bool + Sync),
        workers: usize,
    ) -> Option<Vec<usize>> {
        let text = syntax::normalize(q.term.trim());
        if text.is_empty() {
            self.clear();
            return Some(Vec::new());
        }
        let expr = Expr::parse(&text);
        let plain = matches!(expr, Expr::Plain(_));
        // Normalize once per query. FolderKey already folds each distinct parent.
        let nearby = q.nearby.as_deref().filter(|_| q.sort.is_none()).map(|p| {
            normalize(&p.to_string_lossy())
                .replace('/', "\\")
                .trim_end_matches('\\')
                .to_owned()
        });
        let boost = !q.attached && q.sort.is_none() && plain;
        // Scans and cached candidates both visit rows in snapshot order.
        // Within a (rank, length) group that is already the final tie order.
        let filter_names = self.filters.active();
        let min_bytes = if self.filters.paused || q.min_bytes != 0 && expr.has_size() {
            0
        } else {
            q.min_bytes
        };
        // Application shortcuts are checked from their current metadata.
        let prefix = plain
            && q.category != Category::App
            && self.min_bytes == min_bytes
            && (self.category == q.category || self.category == Category::All)
            && !self.term.is_empty()
            && text.starts_with(&self.term);
        let (parent, residual) = expr.split_parent();
        let word = if entries.len() >= 512 {
            residual.as_ref().and_then(Expr::prefilter)
        } else {
            None
        };
        let need_parent = nearby.is_some() || self.priorities.has_paths();
        // A wide prefix can still leave hundreds of thousands of candidates.
        // Divide cached IDs in their existing order just like a full scan.
        const BATCH: usize = 512;
        let part = |range: std::ops::Range<usize>| {
            let mut groups =
                std::collections::BTreeMap::<(priority::Level, bool, u32, u32), Vec<usize>>::new();
            let mut last = None;
            let mut folder = record::FolderKey::default();
            let mut policy = self.priorities.group("");
            let mut outside = false;
            let mut visit = |id: usize, e: record::Record<&Block>| {
                let score = if let Some(expr) = &residual {
                    let Some(score) = expr.score_with(&e, &mut folder) else {
                        return;
                    };
                    score
                } else {
                    0
                };
                if !q.category.matches(&e) {
                    return;
                }
                // Shortcuts are ranked as applications, but the size threshold
                // applies to the link itself. Folders have no size.
                if min_bytes != 0
                    && e.size().is_some_and(|n| n < min_bytes)
                    && !e.lower().ends_with(".exe")
                {
                    return;
                }
                if filter_names && self.filters.excludes(&e, &self.patterns) {
                    return;
                }
                let dir = e.folder();
                let ptr = dir.id();
                if need_parent && last != Some(ptr) {
                    last = Some(ptr);
                    let parent = folder.get(dir);
                    policy = self.priorities.group(parent);
                    outside = nearby.as_deref().is_some_and(|base| {
                        !parent
                            .strip_prefix(base)
                            .is_some_and(|rest| rest.is_empty() || rest.starts_with('\\'))
                    });
                }
                let level = policy.level(e.lower());
                if level == priority::Level::Hide {
                    return;
                }
                let key = if q.sort.is_some() {
                    (priority::Level::Normal, false, 0, 0)
                } else {
                    let app = boost && e.kind() == Kind::Application;
                    let exact = app && e.lower().get(..e.lower().len() - 4) == Some(text.as_str());
                    (
                        level,
                        outside,
                        if exact {
                            0
                        } else {
                            score * 2 + u32::from(!app)
                        },
                        e.lower().chars().count() as u32,
                    )
                };
                groups.entry(key).or_default().push(id);
            };
            if prefix {
                let ids = &self.candidates
                    [range.start * BATCH..(range.end * BATCH).min(self.candidates.len())];
                for slice in ids.chunks(BATCH) {
                    if cancelled() {
                        return None;
                    }
                    for &id in slice {
                        visit(id, entries.view(id))
                    }
                }
            } else if !entries.scan(range, word, parent.as_deref(), cancelled, visit) {
                return None;
            }
            Some(groups)
        };
        let (runs, n) = if prefix {
            let len = self.candidates.len();
            (len.div_ceil(BATCH), workers.min(len / 50_000))
        } else {
            (entries.partitions(), workers.min(entries.partitions()))
        };
        let groups = if n <= 1 {
            part(0..runs)?
        } else {
            // Merge partitions in input order even when a later one finishes first.
            thread::scope(|scope| {
                let chunk = runs.div_ceil(n);
                let pending: Vec<_> = (chunk..runs)
                    .step_by(chunk)
                    .map(|start| {
                        let range = start..(start + chunk).min(runs);
                        let part = &part;
                        thread::Builder::new().spawn_scoped(scope, move || part(range))
                    })
                    .collect();
                let mut groups = part(0..chunk)?;
                for (i, h) in pending.into_iter().enumerate() {
                    let piece = match h {
                        Ok(h) => h.join().unwrap()?,
                        Err(_) => part((i + 1) * chunk..((i + 2) * chunk).min(runs))?,
                    };
                    if cancelled() {
                        return None;
                    }
                    for (key, mut ids) in piece {
                        groups.entry(key).or_default().append(&mut ids);
                    }
                }
                Some(groups)
            })?
        };
        if cancelled() {
            return None;
        }
        let count: usize = groups.values().map(Vec::len).sum();
        let mut groups = groups.into_values();
        let mut ids = groups.next().unwrap_or_default();
        ids.reserve_exact(count - ids.len());
        for mut group in groups {
            ids.append(&mut group)
        }
        // Explicit column sorting starts with one bucket in snapshot order.
        // Save narrowing candidates now so they don't need a second sort.
        if plain
            && q.category != Category::App
            && (entries.len() < 4096 || count <= entries.len() / 3)
        {
            // Keep one complete set across category changes and refinements
            // after a space. Backspace can then return to the original word.
            let keep = prefix
                && (self.category != q.category
                    || text == self.term
                    || text[self.term.len()..].starts_with(char::is_whitespace));
            if !keep {
                self.term = text;
                self.min_bytes = min_bytes;
                self.category = q.category;
                self.candidates.clone_from(&ids);
                if !self.candidates.is_sorted() {
                    self.candidates.sort_unstable();
                }
            }
        } else {
            self.clear();
        }
        if cancelled() {
            return None;
        }
        if let Some((col, desc)) = q.order() {
            if col == Column::Path
                && column_sort::group_paths(entries, &mut ids, desc, cancelled, workers)?
            {
                return Some(ids);
            }
            let compare = |a: &usize, b: &usize| {
                let (x, y) = (entries.view(*a), entries.view(*b));
                let ord = match col {
                    Column::Name => x.lower().cmp(y.lower()),
                    Column::Path if x.folder().id() == y.folder().id() => std::cmp::Ordering::Equal,
                    Column::Path => x.parent().cmp(&y.parent()),
                    Column::Modified => x.modified().cmp(&y.modified()),
                    Column::Size => x.size().cmp(&y.size()),
                };
                (if desc { ord.reverse() } else { ord })
                    .then_with(|| x.lower().cmp(y.lower()))
                    .then(a.cmp(b))
            };
            sort_rows(&mut ids, &compare, cancelled, workers)?;
        }
        Some(ids)
    }
}

// The UI owns one immutable snapshot and row numbers. Only visible rows and
// actions need independent block references. Favorites and aliases are standalone.
#[derive(Default)]
pub struct Hits {
    extra: Vec<Hit>,
    snapshot: Arc<Table>,
    ids: Vec<usize>,
}
impl Hits {
    #[cfg(test)]
    pub(crate) fn indexed(rows: &[Hit]) -> Self {
        let snapshot = Arc::new(Table::from_hits(rows));
        let mut ids = Vec::new();
        snapshot.groups(|_, range| ids.extend(range));
        Self {
            snapshot,
            ids,
            extra: vec![],
        }
    }

    pub fn len(&self) -> usize {
        self.extra.len() + self.ids.len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn get(&self, i: usize) -> Option<Hit> {
        if i < self.extra.len() {
            self.extra.get(i).cloned()
        } else {
            self.ids
                .get(i - self.extra.len())
                .map(|&id| self.snapshot.hit(id))
        }
    }
    pub fn iter(&self) -> impl Iterator<Item = Hit> + '_ {
        self.extra
            .iter()
            .cloned()
            .chain(self.ids.iter().map(|&id| self.snapshot.hit(id)))
    }
    // Inspect only a bounded neighborhood on the UI thread. A large reorder
    // requires a new selection instead of walking millions of rows synchronously.
    pub fn relocated(&self, previous: &Hit, at: usize) -> Option<usize> {
        let matches = |i: usize| {
            if i < self.extra.len() {
                return self.extra[i].same_target(previous);
            }
            let Some(&id) = self.ids.get(i - self.extra.len()) else {
                return false;
            };
            let item = self.snapshot.view(id);
            item.name() == previous.name()
                && item.parent() == previous.parent()
                && item.kind() == previous.kind()
        };
        if matches(at) {
            return Some(at);
        }
        (at.saturating_sub(256)..self.len().min(at.saturating_add(257))).find(|i| matches(*i))
    }
    pub fn command(&mut self, alias: Hit) {
        let path = alias.path();
        self.ids.retain(|&id| {
            let entry = self.snapshot.view(id);
            !path
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case(std::ffi::OsStr::new(entry.spelling())))
                || !entry
                    .path()
                    .as_os_str()
                    .eq_ignore_ascii_case(path.as_os_str())
        });
        self.extra.clear();
        self.extra.push(alias);
    }
}
impl From<Vec<Hit>> for Hits {
    fn from(extra: Vec<Hit>) -> Self {
        Self {
            extra,
            ..Default::default()
        }
    }
}

#[cfg(test)]
thread_local! { pub(crate) static BENCH:std::cell::Cell<Option<usize>> = const {std::cell::Cell::new(None)}; }
fn roots() -> Vec<PathBuf> {
    let mut list = volume::fixed_roots();
    for id in [
        FOLDERID_Programs,
        FOLDERID_CommonPrograms,
        FOLDERID_Desktop,
        FOLDERID_PublicDesktop,
        FOLDERID_Documents,
        FOLDERID_Downloads,
    ] {
        unsafe {
            let mut p = null_mut();
            if SHGetKnownFolderPath(&id, KF_FLAG_DONT_VERIFY as u32, null_mut(), &mut p) >= 0
                && !p.is_null()
            {
                let mut n = 0;
                while *p.add(n) != 0 {
                    n += 1;
                }
                list.push(PathBuf::from(String::from_utf16_lossy(
                    std::slice::from_raw_parts(p, n),
                )));
                CoTaskMemFree(p.cast());
            }
        }
    }
    if let Ok(exe) = std::env::current_exe()
        && let Ok(config) = fs::read_to_string(exe.with_file_name("folders.txt"))
    {
        for line in config.lines().map(str::trim) {
            let p = Path::new(line.trim_start_matches('\u{feff}'));
            if p.is_absolute() {
                list.push(p.to_owned());
            }
        }
    }
    let mut seen = HashSet::new();
    list.retain(|p| seen.insert(cache::key(p)));
    list
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CacheState {
    #[default]
    Building,
    Expanding,
    Saving,
    Checking,
    Restored,
    Saved,
    Unavailable,
}
#[derive(Default, Clone)]
pub struct IndexInfo {
    pub sources: Arc<Vec<PathBuf>>,
    pub state: CacheState,
    pub last: Arc<std::collections::HashMap<PathBuf, String>>,
    pub manual: Arc<HashSet<PathBuf>>,
}
pub struct Results {
    generation: u64,
    pub index: IndexInfo,
    pub query: Query,
    // None updates progress only. Some(empty) explicitly clears the list.
    pub hits: Option<Hits>,
    pub count: usize,
    pub busy: bool,
    pub partial: bool,
}
pub enum Request {
    Find(Query, u64),
    Refresh,
    Configure,
    Check(PathBuf),
    Probe(PathBuf),
    Update(index::Update),
    Snapshot(u64, mpsc::Sender<Arc<Table>>),
    Stop,
}
pub struct Search {
    generation: Arc<AtomicU64>,
    pub tx: mpsc::Sender<Request>,
    pub rx: mpsc::Receiver<Results>,
}
// A failed open can mean many things. Only request removal on a confirmed
// local miss and stop at the first existing ancestor. The scanner validates
// watch ownership and re-reads metadata, so a recreated item is kept.
pub fn probe_missing(tx: mpsc::Sender<Request>, path: PathBuf) {
    if !matches!(path.components().next(), Some(std::path::Component::Prefix(prefix)) if matches!(prefix.kind(),std::path::Prefix::Disk(_)))
    {
        return;
    }
    thread::spawn(move || {
        let mut missing = None;
        for p in path.ancestors() {
            match fs::symlink_metadata(p) {
                Ok(_) => {
                    if let Some(path) = missing {
                        let _ = tx.send(Request::Probe(path));
                    }
                    break;
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                    missing = Some(p.to_owned())
                }
                Err(_) => break,
            }
        }
    });
}

impl Search {
    pub fn current(&self, r: &Results) -> bool {
        r.generation == self.generation.load(Ordering::Relaxed)
    }
    pub fn find(&self, q: Query) {
        let generation = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        let _ = self.tx.send(Request::Find(q, generation));
    }
}
impl Drop for Search {
    fn drop(&mut self) {
        let _ = self.tx.send(Request::Stop);
    }
}

#[cfg(test)]
pub fn bench_file() -> PathBuf {
    std::env::temp_dir().join(format!("popik-{}-desktop-bench.bin", std::process::id()))
}

pub fn start(shared: crate::settings::Shared, notify: impl Fn() + Send + 'static) -> Search {
    #[cfg(not(test))]
    let file = Some(crate::settings::config_path().with_file_name("index.bin"));
    #[cfg(test)]
    let file = BENCH
        .get()
        .filter(|_| std::env::var_os("POPIK_BENCH_CACHE").is_some())
        .map(|_| bench_file());
    start_with_cache(shared, notify, file)
}

fn start_with_cache(
    shared: crate::settings::Shared,
    notify: impl Fn() + Send + 'static,
    file: Option<PathBuf>,
) -> Search {
    let (tx, jobs) = mpsc::channel();
    let (done, rx) = mpsc::channel();
    let generation = Arc::new(AtomicU64::new(0));
    let latest = generation.clone();
    let scan = index::start(shared.clone(), tx.clone(), file);
    thread::spawn(move || {
        let mut index = IndexInfo::default();
        let mut current = Query::default();
        let mut requested = 0;
        let mut matcher = Matcher::default();
        // Keep one published table. The scanner prepares replacements off-thread.
        let mut dirty = false;
        let mut entries = Arc::new(Table::default());
        let mut busy = true;
        let mut partial = false;
        let mut revision = 0;
        let mut next = std::time::Instant::now();
        // Only background re-ranking waits for a brief pause in typing. New
        // queries always see the latest table, even during a burst of updates.
        let mut quiet_until = next;
        let mut deferred = false;
        loop {
            let first = if deferred {
                match jobs
                    .recv_timeout(quiet_until.saturating_duration_since(std::time::Instant::now()))
                {
                    Ok(job) => Some(job),
                    Err(mpsc::RecvTimeoutError::Timeout) => None,
                    Err(_) => break,
                }
            } else if let Ok(job) = jobs.recv() {
                Some(job)
            } else {
                break;
            };
            let mut publish = deferred && std::time::Instant::now() >= quiet_until;
            let mut immediate = false;
            for job in first.into_iter().chain(jobs.try_iter().take(64)) {
                match job {
                    Request::Find(q, seq) => {
                        immediate = true;
                        quiet_until =
                            std::time::Instant::now() + std::time::Duration::from_millis(220);
                        requested = seq;
                        current = q;
                        dirty = true;
                        publish = true;
                    }
                    Request::Refresh => {
                        immediate = true;
                        revision += 1;
                        index.state = CacheState::Building;
                        entries = Arc::default();
                        matcher.clear();
                        dirty = true;
                        busy = true;
                        partial = false;
                        publish = true;
                        scan.refresh(revision);
                    }
                    Request::Configure => scan.configure(),
                    Request::Check(path) => scan.check(path),
                    Request::Probe(path) => scan.probe(path),
                    Request::Stop => return,
                    Request::Snapshot(expected, reply) => {
                        if expected == revision {
                            let _ = reply.send(entries.clone());
                            break;
                        }
                    }
                    Request::Update(mut patch) => {
                        if patch.revision != revision {
                            continue;
                        }
                        let was_building = busy && index.state == CacheState::Building;
                        if let Some(info) = patch.index.take() {
                            publish |= info.state == CacheState::Checking;
                            index = info;
                        }
                        if patch.changed() {
                            matcher.clear();
                            dirty = true;
                            if patch.replace || entries.is_empty() {
                                entries = Arc::new(patch.entries);
                            } else {
                                Arc::make_mut(&mut entries).append(patch.entries);
                            }
                        }

                        let ready =
                            was_building && (!patch.busy || index.state != CacheState::Building);
                        immediate |= ready;
                        busy = patch.busy;
                        partial |= patch.partial;
                        publish |= ready || !busy || std::time::Instant::now() >= next;
                    }
                }
            }
            if publish {
                deferred = dirty
                    && !immediate
                    && !current.term.trim().is_empty()
                    && !(busy && index.state == CacheState::Building)
                    && std::time::Instant::now() < quiet_until;
                if deferred {
                    continue;
                }
                let cancelled = || latest.load(Ordering::Relaxed) != requested;
                // Retain only the newest query while a full build streams batches.
                // A restored index remains searchable during ordinary checks.
                let building = busy && index.state == CacheState::Building;
                let hits = if dirty && !building {
                    let settings = shared.read().unwrap().clone();
                    matcher.configure(&settings.priorities);
                    matcher.set_filters(&settings.filters);
                    let Some(ids) = matcher.rank(&entries, &current, &cancelled) else {
                        continue;
                    };
                    Some(if ids.is_empty() {
                        Hits::default()
                    } else {
                        Hits {
                            ids,
                            snapshot: entries.clone(),
                            extra: vec![],
                        }
                    })
                } else {
                    None
                };
                if cancelled() {
                    continue;
                }
                dirty &= building;
                let result = Results {
                    generation: requested,
                    index: index.clone(),
                    query: current.clone(),
                    hits,
                    count: entries.len(),
                    busy,
                    partial,
                };
                if done.send(result).is_err() {
                    return;
                }
                notify();
                next = std::time::Instant::now() + std::time::Duration::from_millis(350);
            }
        }
    });
    Search { tx, rx, generation }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn names() -> Vec<Entry> {
        [
            "实验数据.xlsx",
            "微信.lnk",
            "wxdocs.doc",
            "实验记录",
            "数据",
        ]
        .into_iter()
        .enumerate()
        .map(|(i, n)| Entry::new(n.into(), false, i as u64, 100 - i as u64))
        .collect()
    }
    fn find(s: &str) -> Vec<Hit> {
        query(
            &names(),
            &Query {
                term: s.into(),
                ..Default::default()
            },
        )
    }
    #[test]
    fn category_switches_match_full_queries_and_preserve_other_constraints() {
        let items: Vec<_> = [
            "lab.png",
            "lab.JPG",
            "lab.jpg.bak",
            "lab．png",
            "lab.ｐｎｇ",
            "lab．exe",
            "lab.rs",
            "lab.TS",
            "lab.log",
            "lab.md",
            "lab.pdf",
            "lab.zip",
            "lab.mp3",
            "lab.mp4",
            "lab.exe",
            "lab.lnk",
            "lab",
            "lab.folder.png",
        ]
        .into_iter()
        .map(|n| Entry::new(n.into(), n.ends_with("folder.png"), 0, 123))
        .collect();
        for attached in [false, true] {
            let mut matcher = Matcher::default();
            let mut q = Query {
                term: "lab".into(),
                attached,
                ..Default::default()
            };
            for (name, expected) in [
                ("image", 2),
                ("folder", 1),
                ("app", 1),
                ("text", 2),
                ("code", 2),
                ("video", 1),
                ("audio", 1),
                ("archive", 1),
                ("doc", 1),
                ("file", items.len() - 1),
            ] {
                q.category = Category::parse(name).unwrap();
                let hits = matcher.run(&items, &q);
                assert_eq!(hits.len(), expected, "{name}");
                let full = query(
                    &items,
                    &Query {
                        term: format!("lab type:{name}"),
                        attached,
                        ..Default::default()
                    },
                );
                assert_eq!(hits.len(), full.len());
                assert!(hits.iter().all(|h| full.iter().any(|f| h.same(f))));
            }
            q.category = Category::All;
            assert_eq!(matcher.run(&items, &q).len(), items.len());
            q.category = Category::Image;
            q.sort = Some((Column::Size, true));
            q.term = "png OR lab.TS OR lab.JPG".into();
            assert_eq!(matcher.run(&items, &q).len(), 2);
            q.min_bytes = 124;
            assert!(matcher.run(&items, &q).is_empty());
            q.term = "lab size:any NOT ext:png".into();
            let filtered = matcher.run(&items, &q);
            assert_eq!(filtered.len(), 1);
            assert_eq!(filtered[0].name(), "lab.JPG");
            q.term = "lab type:code".into();
            assert!(matcher.run(&items, &q).is_empty());
        }
    }
    #[test]
    fn app_filter_uses_shortcut_target_instead_of_displayed_name() {
        use windows::{
            Win32::{
                System::Com::*,
                UI::Shell::{IShellLinkW, ShellLink},
            },
            core::{HSTRING, Interface, w},
        };

        let folder = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("category-shortcuts-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let note = folder.join("case.md");
        fs::write(&note, "sample").unwrap();
        let note_link = folder.join("case.md.lnk");
        let renamed_note_link = folder.join("case-reference.lnk");
        let app_link = folder.join("case-editor.lnk");
        let broken_link = folder.join("case-broken.lnk");
        fs::write(&broken_link, "invalid shell link").unwrap();
        let exe_named_folder = folder.join("case-folder.exe");
        fs::create_dir(&exe_named_folder).unwrap();
        let folder_link = folder.join("case-folder.lnk");

        // Shell links contain test paths only. No target is launched or resolved.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            for (path, target, args) in [
                (&note_link, note.clone(), w!("")),
                (&renamed_note_link, note.clone(), w!("")),
                (&folder_link, exe_named_folder.clone(), w!("")),
                (
                    &app_link,
                    crate::launcher::system_dir().join("notepad.exe"),
                    w!("/test"),
                ),
            ] {
                let link: IShellLinkW =
                    CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
                link.SetPath(&HSTRING::from(target.as_os_str())).unwrap();
                link.SetArguments(args).unwrap();
                let file: IPersistFile = link.cast().unwrap();
                file.Save(&HSTRING::from(path.as_os_str()), true).unwrap();
            }
            CoUninitialize();
        }

        let items: Vec<_> = [
            &note,
            &note_link,
            &renamed_note_link,
            &app_link,
            &broken_link,
            &folder_link,
        ]
        .into_iter()
        .map(|p| Entry::new(p.clone(), false, 0, 123))
        .collect();
        // The old rule accepted Kind::Application for this shortcut, whose
        // row used the same visible title as the real Markdown document.
        assert_eq!(items[1].kind(), Kind::Application);
        assert_eq!(items[1].title(), "case.md");
        for attached in [false, true] {
            for (term, category) in [
                ("case", Category::App),
                ("case type:app", Category::All),
                ("app:case", Category::All),
            ] {
                let hits = query(
                    &items,
                    &Query {
                        term: term.into(),
                        category,
                        attached,
                        ..Default::default()
                    },
                );
                assert_eq!(hits.len(), 1);
                assert_eq!(hits[0].path(), app_link);
            }
            for category in [Category::Text, Category::Document] {
                let hits = query(
                    &items,
                    &Query {
                        term: "case".into(),
                        category,
                        attached,
                        ..Default::default()
                    },
                );
                let expected = (category == Category::Text).then_some(note.as_path());
                assert_eq!(hits.len(), usize::from(expected.is_some()));
                assert_eq!(hits.first().map(Hit::path).as_deref(), expected);
            }
        }
    }

    #[test]
    fn search_minimum_is_reversible_and_applies_to_both_windows() {
        let items: Vec<_> = [
            ("lab.txt", 0),
            ("lab.md", 1023),
            ("lab.pdf", 1024),
            ("lab.lnk", 42),
            ("lab.exe", 300),
            ("lab", 0),
        ]
        .into_iter()
        .map(|(name, size)| Entry::new(name.into(), name == "lab", 0, size))
        .collect();
        for attached in [false, true] {
            let mut matcher = Matcher::default();
            let mut q = Query {
                term: "lab".into(),
                attached,
                min_bytes: 1024,
                ..Default::default()
            };
            let hits = matcher.run(&items, &q);
            assert_eq!(hits.len(), 3);
            assert!(
                hits.iter()
                    .all(|h| !matches!(h.name().as_ref(), "lab.txt" | "lab.md" | "lab.lnk"))
            );
            q.min_bytes = 42;
            assert_eq!(matcher.run(&items, &q).len(), 5);
            q.min_bytes = 0;
            assert_eq!(matcher.run(&items, &q).len(), 6);
            q.min_bytes = 3072;
            assert_eq!(matcher.run(&items, &q).len(), 2);
            for (term, n) in [
                ("lab size:any", 6),
                ("lab ＳＩＺＥ：ＡＮＹ", 6),
                ("lab size:0", 1),
                ("lab size:<1kb", 4),
                ("lab size：＜１ＫＢ ＥＸＴ：ＭＤ", 1),
                ("lab (size:0 OR ext:pdf)", 2),
                ("lab NOT size:>=1kb", 5),
                ("lab size:0..1kb", 5),
                ("lab size:>1kb", 0),
            ] {
                q.term = term.into();
                assert_eq!(matcher.run(&items, &q).len(), n, "{term}");
            }
        }
    }
    #[test]
    fn size_bounds_units_and_width() {
        let items: Vec<_> = [
            0, 1, 1023, 1024, 1126, 1127, 1536, 10240, 1048576, 5242880, 5242881,
        ]
        .into_iter()
        .map(|size| Entry::new(format!(r"D:\lab\data{size}.pdf").into(), false, 0, size))
        .collect();
        for (term, n) in [
            ("size：＞＝１０ＫＢ", 4),
            ("size：≥１０ＫＢ", 4),
            ("ＳＩＺＥ：＜＝１ＫｉＢ", 4),
            ("size：≤１ＫＢ", 4),
            ("size：１ＭＢ。。５ＭＢ", 2),
            ("size：１ＭＢ～５ＭＢ", 2),
            ("size:1mb..5mb", 2),
            ("size:1.5KB", 1),
            ("size:1.1kb", 0),
            ("size:<1.1kb", 5),
            ("size:>=1.1kb", 6),
            ("size:1B", 1),
            ("data path:lab ext:pdf size:>1kb size:<1mb", 4),
            ("size:1kb..0", 0),
            ("size:wrong", 0),
            ("size:18446744073709551615tb", 0),
            ("size:>18446744073709551615", 0),
            ("size:<0", 0),
        ] {
            let q = Query {
                term: term.into(),
                sort: Some((Column::Size, false)),
                ..Default::default()
            };
            let result = query(&items, &q);
            assert_eq!(result.len(), n, "{term}");
            assert!(result.is_sorted_by_key(|h| h.size()));
        }
    }
    #[test]
    fn pinyin() {
        assert_eq!(find("SYSJ")[0].title(), "实验数据.xlsx");
        assert_eq!(find("weixin")[0].kind(), Kind::Application);
    }
    #[test]
    fn multi() {
        assert_eq!(find("实验 xls").len(), 1);
        assert_eq!(find("数据")[0].title(), "数据");
        assert!(find("  ").is_empty());
    }
    #[test]
    fn all_words_in_one_name_in_either_order() {
        let items = [
            "高温用传感器.pdf",
            "传感器-高温.xlsx",
            "高温.pdf",
            r"高温\传感器.xlsx",
        ]
        .map(|p| Entry::new(p.into(), false, 0, 0));
        for attached in [false, true] {
            for term in ["高温 传感器", "  传感器　 高温 ", "gaowen 传感器"] {
                let hits = query(
                    &items,
                    &Query {
                        attached,
                        term: term.into(),
                        ..Default::default()
                    },
                );
                assert_eq!(hits.len(), 2);
                assert!(
                    hits.iter()
                        .all(|h| h.title().contains("高温") && h.title().contains("传感器"))
                );
            }
        }
    }

    fn check_queries(files: &[&str], cases: &[(&str, &[usize])]) {
        let items: Vec<_> = files
            .iter()
            .enumerate()
            .map(|(i, p)| Entry::new(p.into(), false, i as u64, 0))
            .collect();
        for attached in [false, true] {
            let mut matcher = Matcher::default();
            for &(term, expected) in cases {
                let q = Query {
                    attached,
                    term: term.into(),
                    ..Default::default()
                };
                let hits = matcher.run(&items, &q);
                let mut indices: Vec<_> = hits.iter().map(|h| h.modified() as usize).collect();
                indices.sort_unstable();
                assert_eq!(indices, expected, "attached={attached} {term}");
            }
        }
    }

    #[test]
    fn boolean_precedence_and_groups() {
        check_queries(
            &[
                "高温传感器.docx",
                "传感器低温.pdf",
                "高温草稿.pdf",
                "低温传感器草稿.doc",
                "高温传感器备份.pdf",
                "其他.txt",
            ],
            &[
                ("高温 AND 传感器", &[0, 4]),
                ("高温&传感器", &[0, 4]),
                ("高温 OR 低温 传感器", &[0, 1, 2, 3, 4]),
                ("(高温 OR 低温) 传感器", &[0, 1, 3, 4]),
                ("传感器 (高温|低温) -草稿", &[0, 1, 4]),
                ("传感器（高温｜低温）！草稿", &[0, 1, 4]),
                ("传感器 and (高温 or 低温) not (备份 or 草稿)", &[0, 1]),
                ("传感器 !(草稿|备份)", &[0, 1]),
                ("!(高温 | 低温)", &[5]),
                ("NOT NOT 低温", &[1, 3]),
                ("高温 (doc | pdf) !草稿", &[0, 4]),
                ("(gaowen | 低温) (*.docx | *.doc)", &[0, 3]),
                ("(高温 | 传感器) !(*.pdf | *.doc)", &[0]),
            ],
        );
    }

    #[test]
    fn mixed_width_operators_and_extensions() {
        check_queries(
            &[
                "高温传感器.PNG",
                "低温传感器.png.bak",
                "低温传感器草稿.png",
                "高温报告.docx",
            ],
            &[
                ("传感器 (高温 | 低温) -草稿", &[0, 1]),
                ("传感器　（高温｜低温）　－草稿", &[0, 1]),
                ("传感器＆(高温｜低温）！草稿", &[0, 1]),
                ("传感器 ＡＮＤ （高温 ｏＲ 低温) ＮｏＴ 草稿", &[0, 1]),
                ("传感器 －＂草稿＂", &[0, 1]),
                ("传感器　＊．ＰＮＧ", &[0, 2]),
                ("传感器 ＊。png －草稿", &[0]),
                ("传感器 *.ｐnＧ", &[0, 2]),
                ("传感器 *．png", &[0, 2]),
                ("传感器 ＊.png", &[0, 2]),
                ("传感器 ．ｐｎｇ", &[0, 1, 2]),
                ("。ｄｏｃ", &[3]),
                ("ＧＷｃＧｑ", &[0]),
            ],
        );
    }

    #[test]
    fn quoted_width_and_incremental_input() {
        check_queries(
            &[
                "ABC-2026.txt",
                "ＡＢＣ－２０２６.txt",
                "甲　乙.ＤＯＣ",
                "甲 乙.doc",
                "甲（乙）！.lnk",
                "甲(乙)!.lnk",
            ],
            &[
                ("ＡＢ", &[0, 1]),
                ("ＡＢc", &[0, 1]),
                ("abc-２０２６", &[0, 1]),
                ("ＡＢＣ－２０２６", &[0, 1]),
                ("＂ＡＢＣ＂", &[1]),
                ("“ＡＢＣ”", &[1]),
                ("＂ABC＂", &[0]),
                ("“甲　乙”", &[2]),
                ("＂甲 乙\"", &[3]),
                ("＂甲（乙）！.lnk＂", &[4]),
                ("“甲(乙)!”", &[5]),
                ("甲　Ｏ", &[2, 3]),
                ("甲　ＯＲ　ＡＢＣ", &[0, 1, 2, 3, 4, 5]),
                ("甲　＊。ＤＯＣ", &[2, 3]),
            ],
        );
    }

    #[test]
    fn literal_phrases_and_filename_symbols() {
        check_queries(
            &[
                "A AND B-2026.pdf",
                "A B.pdf",
                "B A.pdf",
                "R&D (1).txt",
                "A-2026.txt",
                "Android.pdf",
            ],
            &[
                (r#""A B""#, &[1]),
                ("“A B”", &[1]),
                (r#""AND" *.pdf"#, &[0, 5]),
                (r#""R&D (1)""#, &[3]),
                ("A-2026", &[4]),
                ("android", &[5]),
                ("*.pdf -\"A B\"", &[0, 2, 5]),
            ],
        );
    }

    #[test]
    fn partial_input_and_widening_queries() {
        check_queries(
            &["报告.docx", "论文.pdf", "报告.pdf", "报告草稿.txt"],
            &[
                ("报告", &[0, 2, 3]),
                ("论文 o", &[]),
                ("论文 or", &[1]),
                ("论文 or 报告", &[0, 1, 2, 3]),
                ("报告 or", &[0, 2, 3]),
                ("报告 or 论文", &[0, 1, 2, 3]),
                ("报告|", &[0, 2, 3]),
                ("报告|论文", &[0, 1, 2, 3]),
                ("报告 !", &[0, 2, 3]),
                ("报告 !草", &[0, 2]),
                ("报告 !草图", &[0, 2, 3]),
                ("报告 -(草稿|pdf", &[0]),
                ("报告 *.doc", &[]),
                ("报告 *.docx", &[0]),
                ("报告 doc", &[0]),
                ("(", &[]),
                ("!", &[]),
                ("()", &[]),
                ("|", &[]),
                (&"(".repeat(1000), &[]),
            ],
        );
    }

    #[test]
    fn doc_matches_docx_and_embedded_text() {
        let items = [
            "报告.doc",
            "报告.DOCX",
            "报告.doc.bak",
            "doc说明.txt",
            "报告.pdf",
        ]
        .map(|p| Entry::new(p.into(), false, 0, 0));
        for attached in [false, true] {
            let mut matcher = Matcher::default();
            for (term, expected) in [
                ("doc", 4),
                ("docx", 1),
                (".doc", 3),
                ("报告 doc", 3),
                ("报告 docx", 1),
                ("报告 *.doc", 1),
            ] {
                let hits = matcher.run(
                    &items,
                    &Query {
                        attached,
                        term: term.into(),
                        ..Default::default()
                    },
                );
                assert_eq!(hits.len(), expected, "{term}");
                assert_eq!(
                    hits.iter().any(|h| h.title() == "报告.DOCX"),
                    term != "报告 *.doc"
                );
            }
        }
    }

    #[test]
    fn full_name_and_incremental_typing() {
        let mut items = [
            "箱线图.v2.PNG",
            "箱线图.png.bak",
            "箱线图png说明.txt",
            "箱线图.pngx",
            "箱线图.png.lnk",
            "曲线图.png",
            "箱线图.odb",
            "箱线图png",
        ]
        .map(|p| Entry::new(p.into(), false, 0, 0))
        .into_iter()
        .collect::<Vec<_>>();
        items.push(Entry::new("箱线图.png".into(), true, 0, 0));
        for attached in [false, true] {
            let mut matcher = Matcher::default();
            for (term, expected) in [
                ("箱线图 p", 7),
                ("箱线图 pn", 7),
                ("箱线图 png", 7),
                ("png 箱线图", 7),
                ("箱线图 png说明", 1),
                ("箱线图 PNG", 7),
                ("箱线图  .png", 5),
                ("箱线图 .lnk", 1),
                ("箱线图 *.png", 1),
                ("箱线图 .pn", 5),
                ("箱线图 .png", 5),
                ("箱线图 .pngx", 1),
                ("箱线图 .odb", 1),
                (".png", 6),
                ("*.png", 2),
                ("箱线图 v2 png", 1),
            ] {
                let q = Query {
                    attached,
                    term: term.into(),
                    ..Default::default()
                };
                let hits = matcher.run(&items, &q);
                assert_eq!(hits.len(), expected, "{term}");
                assert!(hits.iter().zip(query(&items, &q)).all(|(a, b)| a.same(&b)));
                if term == "箱线图 png" {
                    for wanted in ["箱线图.png.bak", "箱线图png", "箱线图png说明.txt"] {
                        assert!(hits.iter().any(|h| h.title() == wanted), "{wanted}");
                    }
                }
                if term == "箱线图 *.png" || term == "箱线图 v2 png" {
                    assert_eq!(hits[0].title(), "箱线图.v2.PNG");
                }
                if term.ends_with("说明") {
                    assert_eq!(hits[0].title(), "箱线图png说明.txt");
                }
            }
        }
    }

    #[test]
    fn all_matches() {
        let list = (0..10_000)
            .map(|i| Entry::new(format!("test{i}").into(), false, 0, 0))
            .collect::<Vec<_>>();
        for attached in [false, true] {
            let hits = query(
                &list,
                &Query {
                    attached,
                    term: "test".into(),
                    ..Default::default()
                },
            );
            assert_eq!(hits.len(), 10_000);
            assert!(hits[0].same(&list[0]));
        }
    }
    #[test]
    fn broad_prefix_does_not_retain_duplicate_candidates() {
        let mut rows = Table::default();
        let mut block = Block::default();
        for i in 0..5000 {
            block.push_name(
                &mut rows,
                Path::new(r"D:\test"),
                &format!("Report-{i}.xls"),
                false,
                i,
                3,
            );
        }
        block.finish(&mut rows);
        let rows = rows.owned();
        let mut matcher = Matcher::default();
        for term in [
            "report",
            "report-41",
            "report-411",
            "xls | 2",
            "report !99",
            "Report 123",
        ] {
            let q = Query {
                term: term.into(),
                ..Default::default()
            };
            let actual = matcher.run(&rows, &q);
            if term == "report" {
                assert_eq!(actual.len(), rows.len());
                assert_eq!(matcher.candidates.capacity(), 0);
            }
            let normalized = normalize(term);
            let expr = Expr::parse(&normalized);
            let mut expected: Vec<_> = rows
                .iter()
                .filter_map(|e| Some((expr.score(e)?, e.lower().len(), e.modified())))
                .collect();
            expected.sort_unstable();
            assert_eq!(
                actual.iter().map(Hit::modified).collect::<Vec<_>>(),
                expected.iter().map(|k| k.2).collect::<Vec<_>>()
            );
        }
    }
    #[test]
    fn partitions_match_full_order_and_keep_selection() {
        let mut table = Table::default();
        let mut b = Block::default();
        for i in 0..8193 {
            let name = format!(
                "{}-{}.{}",
                if i % 3 == 0 { "实验数据" } else { "Report" },
                i % 73,
                if i % 7 == 0 { "exe" } else { "txt" }
            );
            b.push_name(
                &mut table,
                if i % 2 == 0 {
                    Path::new(r"D:\b")
                } else {
                    Path::new(r"D:\a")
                },
                &name,
                false,
                i,
                9000 - i,
            );
        }
        b.finish(&mut table);
        table.retain(|e| !e.modified().is_multiple_of(83));
        let mut snapshot = Arc::new(table);
        let mut cached = Matcher::default();
        for term in [
            "t",
            "tx",
            "txt",
            "txt 1",
            "sysj",
            "实验 | report",
            "!missing",
            r"path:D:\a",
        ] {
            for sort in [
                None,
                Some((Column::Name, true)),
                Some((Column::Modified, false)),
                Some((Column::Path, false)),
                Some((Column::Size, true)),
            ] {
                let q = Query {
                    term: term.into(),
                    sort,
                    attached: true,
                    ..Default::default()
                };
                let ids = Matcher::default()
                    .rank_with(&snapshot, &q, &|| false, 4)
                    .unwrap();
                let single = Matcher::default()
                    .rank_with(&snapshot, &q, &|| false, 1)
                    .unwrap();
                assert_eq!(single, ids);
                assert_eq!(cached.rank_with(&snapshot, &q, &|| false, 2).unwrap(), ids);
                if sort.is_none() {
                    let text = normalize(term);
                    let expr = Expr::parse(&text);
                    let mut reference: Vec<_> = snapshot
                        .iter()
                        .filter_map(|e| {
                            Some((expr.score(&e)?, e.lower().chars().count(), e.modified()))
                        })
                        .collect();
                    reference.sort_unstable();
                    assert_eq!(
                        ids.iter()
                            .map(|&id| snapshot.view(id).modified())
                            .collect::<Vec<_>>(),
                        reference.iter().map(|k| k.2).collect::<Vec<_>>()
                    );
                }
            }
        }
        let q = Query {
            term: "!missing".into(),
            ..Default::default()
        };
        let ids = Matcher::default()
            .rank_with(&snapshot, &q, &|| false, 4)
            .unwrap();
        let hits = Hits {
            ids,
            snapshot: snapshot.clone(),
            extra: vec![],
        };
        let last = hits.len() - 1;
        let before = hits.get(last).unwrap();
        Arc::make_mut(&mut snapshot).retain(|h| h.modified() != before.modified());
        assert!(hits.get(last).unwrap().same(&before));
        assert!(hits.get(last + 1).is_none());
        assert_eq!(hits.len(), snapshot.len() + 1);
    }

    #[test]
    fn grouped_parents_match_row_scoring_after_deletions() {
        let mut table = Table::default();
        let mut block = Block::default();
        for i in 0..2600 {
            let parent = match (i / 320) % 3 {
                0 => r"D:\Lab 01\数据",
                1 => r"D:\Lab 02\数据",
                _ => r"D:\其他",
            };
            let name = ["高温传感器.png", "报告.txt", "实验.exe", "高温"][i % 4];
            block.push_name(
                &mut table,
                Path::new(parent),
                name,
                i % 4 == 3,
                i as u64,
                (i % 9) as u64,
            );
        }
        block.finish(&mut table);
        table.retain(|row| !row.modified().is_multiple_of(79));
        let mut matcher = Matcher::default();
        for term in [
            r#"ＰＡＴＨ：“ＬＡＢ ０１”"#,
            r#"ＰＡＴＨ："LAB 01/数据""#,
            "path:lab",
            "gwcgq ＰＡＴＨ：数据",
            "path:lab gaowen ext:png",
            "path:数据 path:02 !报告",
            "path:lab (传感器 | type:folder)",
            "(path:01 | path:其他) png",
            "!path:lab",
            "path:missing | 实验",
            r"数据\高温",
            "path:missing",
        ] {
            for sort in [
                None,
                Some((Column::Name, true)),
                Some((Column::Size, false)),
                Some((Column::Modified, true)),
                Some((Column::Path, false)),
            ] {
                let q = Query {
                    term: term.into(),
                    sort,
                    attached: true,
                    ..Default::default()
                };
                // An equivalent disjunction forces row-by-row evaluation.
                let reference = Query {
                    term: format!("({term}) | ({term})"),
                    ..q.clone()
                };
                let expected = Matcher::default()
                    .rank_with(&table, &reference, &|| false, 1)
                    .unwrap();
                assert_eq!(
                    matcher.rank_with(&table, &q, &|| false, 4).unwrap(),
                    expected,
                    "{q:?}"
                );
            }
        }
        let q = Query {
            term: "path:lab".into(),
            ..Default::default()
        };
        let checks = std::sync::atomic::AtomicUsize::new(0);
        assert!(
            matcher
                .rank_with(
                    &table,
                    &q,
                    &|| checks.fetch_add(1, Ordering::Relaxed) > 1,
                    1
                )
                .is_none()
        );
        assert!(!matcher.rank(&table, &q, &|| false).unwrap().is_empty());
    }

    #[test]
    fn parallel_sort_is_total_and_cancellable() {
        let cmp = |a: &usize, b: &usize| (a % 97).cmp(&(b % 97)).then(a.cmp(b));
        let input: Vec<_> = (0..150_013).rev().collect();
        let mut expected = input.clone();
        expected.sort_unstable_by(cmp);
        for n in [1, 2, 4] {
            let mut ids = input.clone();
            sort_rows(&mut ids, &cmp, &|| false, n).unwrap();
            assert_eq!(ids, expected);
        }
        let mut ids = input;
        let checks = std::sync::atomic::AtomicUsize::new(0);
        assert!(
            sort_rows(
                &mut ids,
                &cmp,
                &|| checks.fetch_add(1, Ordering::Relaxed) > 1,
                4
            )
            .is_none()
        );
    }

    #[test]
    fn path_groups_merge_repeated_directories_and_keep_name_ties() {
        let mut table = Table::default();
        let mut block = Block::default();
        let dirs = [
            r"D:\root\实验\a",
            r"D:\root\实验\b",
            r"D:\root\实验\aa",
            r"D:/root/实验/a",
        ];
        for i in 0..18073 {
            let name = format!("file-{}.TXT", i * 31 % 97);
            block.push_name(
                &mut table,
                Path::new(dirs[i / 113 % dirs.len()]),
                &name,
                false,
                i as u64,
                3,
            );
        }
        block.finish(&mut table);
        table.retain(|row| !row.modified().is_multiple_of(43));
        let mut matcher = Matcher::default();
        let mut q = Query {
            term: "file".into(),
            ..Default::default()
        };
        let base = matcher.rank(&table, &q, &|| false).unwrap();
        for descending in [false, true] {
            q.sort = Some((Column::Path, descending));
            let mut expected = base.clone();
            expected.sort_unstable_by(|a, b| {
                let (x, y) = (table.view(*a), table.view(*b));
                let ord = x.parent().cmp(&y.parent());
                (if descending { ord.reverse() } else { ord })
                    .then_with(|| x.lower().cmp(y.lower()))
                    .then(a.cmp(b))
            });
            assert_eq!(
                matcher.rank_with(&table, &q, &|| false, 4).unwrap(),
                expected
            );
        }
        let mut ids = base;
        ids.sort_unstable();
        let checks = std::sync::atomic::AtomicUsize::new(0);
        assert!(
            column_sort::group_paths(
                &table,
                &mut ids,
                false,
                &|| checks.fetch_add(1, Ordering::Relaxed) > 12,
                4
            )
            .is_none()
        );
    }

    #[test]
    fn refinements_restore_the_complete_plain_query() {
        let mut table = Table::default();
        let mut block = Block::default();
        for i in 0..12000 {
            let name = match i % 10 {
                0 => "实验数据.txt",
                1 => "实验记录.png",
                _ => "other.pdf",
            };
            block.push_name(&mut table, Path::new(r"D:\Data"), name, false, i, i);
        }
        block.finish(&mut table);
        let mut cached = Matcher::default();
        for (term, category, limit) in [
            ("sy", Category::All, 0),
            ("sy sj", Category::All, 0),
            ("sy", Category::Text, 0),
            ("sy", Category::Image, 0),
            ("sy", Category::All, 0),
            ("sy", Category::Text, 6000),
            ("sy", Category::All, 6000),
            ("ＳＹ", Category::All, 0),
            ("sy NOT png", Category::All, 0),
            ("项目 | other", Category::All, 0),
            ("实验", Category::All, 0),
            ("实", Category::All, 0),
        ] {
            let q = Query {
                term: term.to_owned(),
                category,
                min_bytes: limit,
                ..Default::default()
            };
            let expected = Matcher::default()
                .rank_with(&table, &q, &|| false, 1)
                .unwrap();
            let actual = cached.rank_with(&table, &q, &|| false, 4).unwrap();
            assert_eq!(actual, expected);
            assert!(!actual.is_empty());
            if term.starts_with("sy") && limit == 0 && !term.contains("NOT") {
                assert_eq!(cached.candidates.len(), 2400);
            }
        }
    }

    #[test]
    fn wide_prefix_preserves_order_across_gaps() {
        let mut table = Table::default();
        let mut block = Block::default();
        for i in 0..310_017 {
            let name = match i % 6 {
                0 => "logA",
                3 => "logB",
                _ => "item",
            };
            block.push_name(&mut table, Path::new(r"D:\data"), name, false, i, i % 27);
        }
        block.finish(&mut table);
        table.retain(|row| !row.modified().is_multiple_of(701));
        let mut m = Matcher::default();
        let mut q = Query {
            term: "log".into(),
            sort: Some((Column::Size, true)),
            ..Default::default()
        };
        m.rank_with(&table, &q, &|| false, 4).unwrap();
        assert!(m.candidates.len() > 100_000 && m.candidates.is_sorted());
        q.term.push('a');
        q.sort = None;
        let expected = Matcher::default()
            .rank_with(&table, &q, &|| false, 1)
            .unwrap();
        assert_eq!(m.rank_with(&table, &q, &|| false, 4).unwrap(), expected);
    }

    #[test]
    fn cancellation_does_not_reuse_a_partial_answer() {
        let rows = names();
        let table = Table::from_hits(&rows);
        let mut matcher = Matcher::default();
        let q = Query {
            term: "数".into(),
            ..Default::default()
        };
        let checks = std::sync::atomic::AtomicUsize::new(0);
        assert!(
            matcher
                .rank_with(
                    &table,
                    &q,
                    &|| checks.fetch_add(1, Ordering::Relaxed) > 0,
                    1
                )
                .is_none()
        );
        assert_eq!(matcher.rank(&table, &q, &|| false).unwrap().len(), 2);
        assert!(matcher.rank(&table, &q, &|| true).is_none());
        assert_eq!(matcher.rank(&table, &q, &|| false).unwrap().len(), 2);
    }

    #[test]
    fn search_priority_is_query_only() {
        let entries = [
            r"D:\Work\item-long.pdf",
            r"D:\OS\item.pdf",
            r"D:\item-2.pdf",
            r"D:\Work\item-1.pdf",
        ]
        .map(|p| Entry::new(p.into(), false, 1, 20));
        let mut rules = priority::Rules(vec![]);
        rules.add(r"D:\OS".into());
        rules.0[0].level = priority::Level::Low;
        rules.add(r"D:\Work".into());
        rules.add(r"D:\Work\item-1.pdf".into());
        rules.0[0].level = priority::Level::Hide;
        let mut m = Matcher::default();
        m.configure(&rules);
        let mut q = Query {
            term: "item".into(),
            ..Default::default()
        };
        let hits = m.run(&entries, &q);
        assert_eq!(hits.len(), 3);
        assert_eq!(hits[0].title(), "item-long.pdf");
        assert_eq!(hits[2].title(), "item.pdf");
        q.attached = true;
        assert_eq!(m.run(&entries, &q)[0].title(), "item-long.pdf");
        q.sort = Some((Column::Name, false));
        let hits = m.run(&entries, &q);
        assert_eq!(hits.len(), 3);
        assert_eq!(hits[0].title(), "item-2.pdf");
        rules.0.remove(0);
        m.configure(&rules);
        assert_eq!(m.run(&entries, &q).len(), 4);
    }
    #[test]
    fn nearby_folder_keeps_all_matches_and_respects_boundaries() {
        let entries = [
            r"D:\workshop\item.pdf",
            r"D:\work\next\item-long.pdf",
            r"D:\work\item-a.pdf",
            r"E:\work\item-b.pdf",
        ]
        .map(|p| Entry::new(p.into(), false, 1, 10));
        let mut m = Matcher::default();
        let mut q = Query {
            term: "item".into(),
            nearby: Some(Arc::new("d:/WORK/".into())),
            ..Default::default()
        };
        for attached in [false, true] {
            q.attached = attached;
            let hits = m.run(&entries, &q);
            assert_eq!(hits.len(), 4);
            assert_eq!(hits[0].title(), "item-a.pdf");
            assert_eq!(hits[1].title(), "item-long.pdf");
            assert_eq!(hits[2].title(), "item.pdf");
        }
        q.nearby = Some(Arc::new("E:/".into()));
        assert_eq!(m.run(&entries, &q)[0].title(), "item-b.pdf");
        q.sort = Some((Column::Name, false));
        let explicit = m.run(&entries, &q);
        q.nearby = None;
        let global = m.run(&entries, &q);
        assert!(
            explicit
                .iter()
                .map(Hit::path)
                .eq(global.iter().map(Hit::path))
        );
    }

    #[test]
    fn launch_ranking_and_picker_isolation() {
        let list = [
            "code.txt",
            "code.exe",
            "code book.pdf",
            "Code Editor.lnk",
            "decode.exe",
        ]
        .map(|s| Entry::new(s.into(), false, 0, 1));
        let mut q = Query {
            term: "code".into(),
            ..Default::default()
        };
        let result = query(&list, &q);
        assert_eq!(result[0].title(), "code.exe");
        assert_eq!(result[1].title(), "Code Editor");
        assert_eq!(result.last().unwrap().title(), "decode.exe");
        q.attached = true;
        assert_eq!(query(&list, &q)[0].title(), "code.txt");
        q.attached = false;
        q.sort = Some((Column::Name, false));
        assert_eq!(query(&list, &q)[0].title(), "code book.pdf");
    }
    #[test]
    fn empty_and_sort() {
        let l = names();
        let mut q = Query::default();
        assert!(query(&l, &q).is_empty());
        q.attached = true;
        assert!(query(&l, &q).is_empty());
        q.term = "数据".into();
        q.sort = Some((Column::Size, true));
        assert_eq!(query(&l, &q)[0].title(), "实验数据.xlsx");
        assert_eq!(query(&l, &q).len(), 2);
    }

    #[test]
    fn snapshot_is_shared_and_invalidated_on_refresh() {
        use std::time::Duration;
        let shared = Arc::new(std::sync::RwLock::new(Arc::new(
            crate::settings::Settings::default(),
        )));
        let engine = start(shared, || {});
        let ready = || {
            while engine.rx.recv_timeout(Duration::from_secs(5)).unwrap().busy {}
        };
        let capture = |revision| {
            let (tx, rx) = mpsc::channel();
            engine.tx.send(Request::Snapshot(revision, tx)).unwrap();
            rx.recv_timeout(Duration::from_secs(5))
        };
        ready();
        let first = capture(0).unwrap();
        assert!(!first.is_empty());
        assert!(Arc::ptr_eq(&first, &capture(0).unwrap()));
        engine.tx.send(Request::Refresh).unwrap();
        assert!(matches!(
            capture(0),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ));
        ready();
        let second = capture(1).unwrap();
        assert!(!Arc::ptr_eq(&first, &second));
        assert_eq!(first.len(), second.len());
    }

    #[test]
    fn background_changes_settle_and_new_input_uses_latest_table() {
        use std::time::Duration;
        BENCH.set(Some(0));
        let engine = start_with_cache(Default::default(), || {}, None);
        BENCH.set(None);
        let recv = || engine.rx.recv_timeout(Duration::from_secs(4)).unwrap();
        while recv().busy {}
        let find = |term: &str| {
            engine.find(Query {
                term: term.into(),
                ..Default::default()
            })
        };
        let patch = |path: &str| {
            engine
                .tx
                .send(Request::Update(index::Update {
                    entries: Table::from_hits(&[Hit::new(path.into(), false, 0, 1)]),
                    replace: true,
                    ..Default::default()
                }))
                .unwrap()
        };
        find("first");
        assert!(recv().hits.unwrap().is_empty());
        patch(r"D:\first.txt");
        assert_eq!(recv().hits.unwrap().len(), 1);
        find("empty");
        assert!(recv().hits.unwrap().is_empty());
        patch(r"D:\second.txt");
        find("second");
        loop {
            let r = recv();
            if engine.current(&r) {
                assert_eq!(r.query.term, "second");
                assert_eq!(r.hits.unwrap().get(0).unwrap().name(), "second.txt");
                break;
            }
        }
    }
    #[test]
    fn keep_selected_path_across_insertions() {
        let f = |p: &str| Hit::new(p.into(), false, 0, 0);
        let a = f(r"D:\a\x");
        let b = f(r"D:\b\x");
        let items = vec![b.clone(), a.clone()];
        let hits = Hits::indexed(&items);
        assert_eq!(hits.relocated(&a, 0), Some(1));
        assert_eq!(hits.relocated(&b, 1), Some(0));
        assert_eq!(hits.relocated(&f(r"D:\c\x"), 1), None);
        let mut rows = vec![b; 257];
        rows.push(a.clone());
        let hits = Hits::indexed(&rows);
        assert_eq!(hits.relocated(&a, 0), None);
        assert_eq!(hits.relocated(&a, 1), Some(257));
        let hits = Hits::indexed(&[a.clone(), Hit::new(a.path(), true, 0, 0)]);
        assert_eq!(hits.relocated(&a, 257), None);
        assert_eq!(hits.relocated(&a, 256), Some(0));
        assert_eq!(hits.relocated(&a, 1), Some(0));
    }

    #[test]
    fn final_batch_unlocks_latest_query_before_cache_flush() {
        BENCH.set(Some(0));
        let engine = start_with_cache(Default::default(), || {}, None);
        BENCH.set(None);
        let recv = || {
            engine
                .rx
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap()
        };
        while recv().busy {}
        let send = |state, name: &str| {
            engine
                .tx
                .send(Request::Update(index::Update {
                    index: Some(IndexInfo {
                        state,
                        ..Default::default()
                    }),
                    busy: state != CacheState::Saved,
                    entries: if name.is_empty() {
                        Table::default()
                    } else {
                        Table::from_hits(&[Hit::new(name.into(), false, 0, 1)])
                    },
                    ..Default::default()
                }))
                .unwrap();
        };
        send(CacheState::Building, r"D:\first.txt");
        for term in ["first", "txt"] {
            engine.find(Query {
                term: term.into(),
                ..Default::default()
            });
            let pending = loop {
                let r = recv();
                if engine.current(&r) {
                    break r;
                }
            };
            assert_eq!(pending.index.state, CacheState::Building);
            assert!(pending.hits.is_none());
        }
        send(CacheState::Saving, r"D:\last.txt");
        let ready = recv();
        assert!(ready.busy && engine.current(&ready));
        assert_eq!(ready.index.state, CacheState::Saving);
        assert_eq!(ready.query.term, "txt");
        assert_eq!(ready.hits.unwrap().len(), 2);
        send(CacheState::Saved, "");
        let done = recv();
        assert!(!done.busy && done.hits.is_none());
    }

    #[test]
    fn progress_keeps_hits_and_empty_rebuild_clears_them() {
        let engine = start_with_cache(Default::default(), || {}, None);
        let recv = || {
            engine
                .rx
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap()
        };
        while recv().busy {}
        engine.find(Query {
            term: "sysj".into(),
            ..Default::default()
        });
        let hits = recv().hits.unwrap();
        assert!(!hits.is_empty());
        engine.tx.send(Request::Configure).unwrap();
        assert!(recv().hits.is_none());

        BENCH.set(Some(0));
        let empty = start_with_cache(Default::default(), || {}, None);
        BENCH.set(None);
        let next = || {
            empty
                .rx
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap()
        };
        while next().busy {}
        empty
            .tx
            .send(Request::Update(index::Update {
                entries: Table::from_hits(&fixtures::examples()),
                ..Default::default()
            }))
            .unwrap();
        empty.find(Query {
            term: "sysj".into(),
            ..Default::default()
        });
        let first = loop {
            let r = next();
            if empty.current(&r) {
                break r;
            }
        };
        assert!(!first.hits.unwrap().is_empty());
        empty.tx.send(Request::Refresh).unwrap();
        let progress = next();
        assert!(progress.busy && progress.hits.is_none());
        assert_eq!(progress.count, 0);
        let done = next();
        assert!(!done.busy && done.hits.unwrap().is_empty());
        assert_eq!(done.count, 0);
    }

    #[test]
    fn empty_query_releases_candidate_storage() {
        let mut matcher = Matcher::default();
        matcher.run(
            &names(),
            &Query {
                term: "数据".into(),
                ..Default::default()
            },
        );
        assert!(matcher.candidates.capacity() > 0);
        matcher.run(&names(), &Query::default());
        assert_eq!(matcher.candidates.capacity(), 0);
    }

    #[test]
    fn incremental_matches_equal_fresh_queries() {
        let data = names();
        let mut matcher = Matcher::default();
        for text in [
            "s",
            "sy",
            "sys",
            "sysj",
            "sys",
            "实验",
            "实验 x",
            "实验 xls",
            "",
            "w",
            "wx",
            "wxdo",
            "数据",
        ] {
            let q = Query {
                term: text.into(),
                ..Default::default()
            };
            let actual = matcher.run(&data, &q);
            let full = query(&data, &q);
            assert_eq!(actual.len(), full.len());
            assert!(actual.iter().zip(full).all(|(a, b)| a.same(&b)));
        }
    }

    #[test]
    fn filesystem_search_and_live_updates() {
        use std::time::{Duration, Instant};
        let root = std::env::temp_dir().join(format!("Popik 文件测试 {}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let a = root.join("实验数据.xlsx");
        fs::write(&a, b"test").unwrap();
        let s = crate::settings::Settings {
            folders: vec![root.clone()],
            ..Default::default()
        };
        let engine = start(Arc::new(std::sync::RwLock::new(Arc::new(s))), || {});
        let revision = std::cell::Cell::new(0);
        let wait = |term: &str, expected: &[&Path]| {
            let end = Instant::now() + Duration::from_secs(6);
            let mut last = None;
            let mut paths = None;
            loop {
                let r = engine
                    .rx
                    .recv_timeout(end.saturating_duration_since(Instant::now()))
                    .unwrap_or_else(|e| {
                        panic!(
                            "{e}: query={term} expected={} last (state, busy, rows, hits)={last:?}",
                            expected.len()
                        )
                    });
                if !engine.current(&r) || r.query.term != term {
                    continue;
                }
                assert!(!r.partial && r.index.manual.is_empty());
                // A progress-only completion keeps the last published hits.
                if let Some(hits) = r.hits {
                    paths = Some(hits.iter().map(|h| h.path()).collect::<Vec<_>>());
                }
                last = Some((r.index.state, r.busy, r.count, paths.as_ref().map(Vec::len)));
                if !r.busy
                    && paths.as_ref().is_some_and(|actual| {
                        actual.len() == expected.len()
                            && expected.iter().all(|p| actual.iter().any(|a| a == p))
                    })
                {
                    bench::consistency::verify_live(&engine, revision.get(), &root);
                    break;
                }
            }
        };
        let find = |term: &str| {
            engine.find(Query {
                term: term.to_owned(),
                ..Default::default()
            })
        };
        find("SYSJ");
        wait("SYSJ", &[&a]);
        let b = root.join("实验数据 2.xlsx");
        fs::write(&b, b"x").unwrap();
        wait("SYSJ", &[&a, &b]);
        let c = root.join("报告.docx");
        fs::rename(&b, &c).unwrap();
        wait("SYSJ", &[&a]);
        find("baogao");
        wait("baogao", &[&c]);
        fs::remove_file(&c).unwrap();
        wait("baogao", &[]);
        let d = root.join("新目录");
        fs::create_dir(&d).unwrap();
        let nested = d.join("报告.txt");
        fs::write(&nested, b"x").unwrap();
        wait("baogao", &[&nested]);
        let e = root.join("移动");
        fs::rename(&d, &e).unwrap();
        let after = e.join("报告.txt");
        wait("baogao", &[&after]);
        fs::remove_file(&after).unwrap();
        fs::remove_dir(&e).unwrap();
        wait("baogao", &[]);
        engine.tx.send(Request::Refresh).unwrap();
        revision.set(1);
        find("实验 xls");
        wait("实验 xls", &[&a]);
        let image = root.join("高温传感器 箱线图.PNG");
        let note = root.join("箱线图png说明.txt");
        let backup = root.join("箱线图.png.bak");
        let plain = root.join("箱线图png");
        fs::write(&backup, b"backup").unwrap();
        fs::write(&plain, b"plain").unwrap();
        fs::write(&note, b"note").unwrap();
        fs::write(&image, b"image").unwrap();
        for term in ["箱线图", "箱线图 png", "PNG 箱线图"] {
            find(term);
            wait(term, &[&image, &note, &backup, &plain]);
        }
        find("箱线图 .png");
        wait("箱线图 .png", &[&image, &backup]);
        for term in [
            "高温 传感器",
            "箱线图 *.png",
            "传感器 高温 .png",
            "＂箱线图＂　＊。ＰＮＧ",
            "箱线图 ＡＮＤ （传感器｜实验） －说明",
        ] {
            find(term);
            wait(term, &[&image]);
        }
        drop(engine);
        fs::remove_file(backup).unwrap();
        fs::remove_file(plain).unwrap();
        fs::remove_file(image).unwrap();
        fs::remove_file(note).unwrap();
        fs::remove_file(a).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    #[ignore = "release-only synthetic in-memory query timing"]
    fn query_latency() {
        let mut block = Block::default();
        let mut entries = Table::default();
        for i in 0..120_000 {
            let path = if i % 10 == 0 {
                format!(r"D:\项目\实验数据 {i:06}.xlsx")
            } else {
                format!(r"D:\Data\Report {i:06}.pdf")
            };
            block.push(&mut entries, Path::new(&path), false, i as u64, 80);
        }
        block.finish(&mut entries);
        let mut matcher = Matcher::default();
        let mut costs = [Vec::new(), Vec::new(), Vec::new()];
        for pass in 0..32 {
            for (i, term) in ["sysj", "sysj 000", "report 010"].iter().enumerate() {
                let q = Query {
                    term: (*term).to_owned(),
                    ..Default::default()
                };
                let start = std::time::Instant::now();
                let hits = matcher.rank(&entries, &q, &|| false).unwrap();
                let micros = start.elapsed().as_micros();
                assert!(!hits.is_empty());
                if pass >= 2 {
                    costs[i].push(micros);
                }
            }
        }
        for (name, mut times) in ["pinyin", "refine", "latin"].into_iter().zip(costs) {
            times.sort_unstable();
            println!("{name}: median {} us, P95 {} us", times[14], times[28]);
        }
    }
}

#[test]
fn chinese_labels_are_filename_text_even_before_a_colon() {
    let labels = [
        "大小：1MB～5MB",
        "路径：论文",
        "类型：图片",
        "后缀：png",
        "文件：报告",
        "文件夹：归档",
        "应用：示例",
        "大小：不限",
    ];
    let mut items: Vec<_> = labels
        .iter()
        .map(|name| Entry::new(format!(r"D:\data\{name}.txt").into(), false, 0, 42))
        .collect();
    items.push(Entry::new(r"D:\论文\报告.png".into(), false, 0, 2 << 20));
    for (i, label) in labels.iter().enumerate() {
        for term in [
            label.to_string(),
            label.replace('：', ":"),
            format!("{label} ext：txt"),
        ] {
            let hits = query(
                &items,
                &Query {
                    term: term.clone(),
                    ..Default::default()
                },
            );
            assert_eq!(hits.len(), 1, "{term}");
            assert_eq!(hits[0].path(), items[i].path());
        }
    }
    for term in ["type:图片", "type:文件", "size:不限", "size:42字节"] {
        assert!(
            query(
                &items,
                &Query {
                    term: term.into(),
                    ..Default::default()
                }
            )
            .is_empty(),
            "{term}"
        );
    }
    let q = Query {
        term: "大小：不限".into(),
        min_bytes: 1024,
        ..Default::default()
    };
    assert!(query(&items, &q).is_empty());
    let q = Query {
        term: "大小：不限 size:any".into(),
        ..q
    };
    assert_eq!(query(&items, &q).len(), 1);
    assert_eq!(
        highlights("类型：图片", "类型：图片.txt", false),
        vec![(0, 15)]
    );
}

#[test]
fn filters_path_type_and_extension() {
    let items = [
        Entry::new(r"D:\高温\科研 资料\实验数据.docx".into(), false, 0, 1),
        Entry::new(r"D:\低温\科研\实验数据.png".into(), false, 1, 1),
        Entry::new(r"D:\低温\实验数据".into(), true, 2, 0),
        Entry::new(r"D:\bin\demo.exe".into(), false, 3, 3),
    ];
    for (q, id) in [
        (r#"path:"科研 资料" doc"#, 0),
        ("path：高温 sysj", 0),
        ("dir: 实验", 2),
        ("ＴＹＰＥ：ＩＭＡＧＥ 实验", 1),
        ("type:doc", 0),
        ("file: ext:png;jpg", 1),
        ("app:demo", 3),
        ("path:低温 -dir: 实验", 1),
        (r"D:\高温 doc", 0),
        (r"D:\低温\科研\实验数据.png", 1),
    ] {
        let hits = query(
            &items,
            &Query {
                term: q.into(),
                ..Default::default()
            },
        );
        assert_eq!(hits.len(), 1, "{q}");
        assert_eq!(hits[0].modified(), id, "{q}");
    }
}
