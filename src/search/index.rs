//! Only the scanner and its temporary directory helper touch the filesystem.
#[cfg(test)]
mod latency;
mod open;
use super::schedule::{Clock, Timer};
use super::*;
use crate::settings::{Plan, Settings};
use notify::{RecursiveMode, Watcher};
use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

#[derive(Default)]
pub struct Update {
    pub index: Option<IndexInfo>,
    pub revision: u64,
    pub entries: Table,
    pub replace: bool,
    pub removed: HashSet<PathBuf>,
    pub trees: Vec<PathBuf>,
    pub busy: bool,
    pub partial: bool,
}

impl Update {
    pub(super) fn changed(&self) -> bool {
        self.replace || !self.entries.is_empty()
    }
    // Only the scanner produces updates. Its snapshot includes all earlier
    // batches, and a newer revision discards this replacement as a whole.
    fn merge(&mut self, base: &Table) {
        let mut rows = base.clone();
        let removed = std::mem::take(&mut self.removed);
        let trees = std::mem::take(&mut self.trees);
        let mut keys = std::collections::HashMap::<&Path, HashSet<&str>>::new();
        for path in &removed {
            if let (Some(parent), Some(name)) =
                (path.parent(), path.file_name().and_then(|s| s.to_str()))
            {
                keys.entry(parent).or_default().insert(name);
            }
        }
        // Consecutive rows usually share a parent inside their immutable block.
        // The borrowed base keeps those paths alive throughout this pass.
        let mut last = None;
        let mut names = None;
        let mut subtree = false;
        rows.retain(|e| {
            let parent = e.parent();
            let id = std::ptr::from_ref(parent);
            if last != Some(id) {
                last = Some(id);
                names = keys.get(parent);
                subtree = trees.iter().any(|dir| parent.starts_with(dir));
            }
            !subtree && !names.is_some_and(|set| set.contains(e.name()))
        });
        rows.append(std::mem::take(&mut self.entries));
        self.entries = rows;
        self.replace = true;
    }
}
enum Event {
    Restart,
    Configure,
    Check(PathBuf),
    Changes(u64, notify::Result<notify::Event>),
    Stop,
}
pub(super) struct Scanner {
    revision: Arc<AtomicU64>,
    wake: mpsc::Sender<Event>,
}
impl Scanner {
    pub fn configure(&self) {
        let _ = self.wake.send(Event::Configure);
    }
    pub fn check(&self, root: PathBuf) {
        let _ = self.wake.send(Event::Check(root));
    }
    pub fn refresh(&self, rev: u64) {
        self.revision.store(rev, Ordering::Release);
        let _ = self.wake.send(Event::Restart);
    }
}
impl Drop for Scanner {
    fn drop(&mut self) {
        self.revision.store(u64::MAX, Ordering::Release);
        let _ = self.wake.send(Event::Stop);
    }
}

fn keep(path: &Path, meta: &fs::Metadata) -> bool {
    meta.file_attributes() & (0x400 | 0x2 | 0x4) == 0
        && !(meta.is_dir()
            && matches!(
                path.file_name().and_then(|s| s.to_str()),
                Some("node_modules" | "target" | ".git" | ".venv")
            ))
}

struct Scan<'a> {
    tx: &'a mpsc::Sender<Request>,
    active: &'a AtomicU64,
    directories: HashSet<PathBuf>,
    scope: cache::Scope,
    info: IndexInfo,
    dirty: bool,
    timers: Vec<Timer>,
    watched: HashSet<PathBuf>,
    revision: u64,
}

impl Scan<'_> {
    fn configure(
        &mut self,
        settings: &Settings,
        wake: &mpsc::Sender<Event>,
        watcher: &mut Option<notify::RecommendedWatcher>,
    ) {
        // Keep unaffected watches alive. Editing one timer should not rescan
        // every automatically watched folder.
        self.watched.retain(|dir| {
            if settings.plan(dir) == Plan::Auto {
                return true;
            }
            if let Some(w) = watcher.as_mut() {
                let _ = w.unwatch(dir);
            }
            false
        });
        let mut previous = std::mem::take(&mut self.timers);

        self.info.manual = Arc::default();
        let now = Clock::now();
        for dir in &self.scope.roots {
            let plan = settings.plan(dir);
            if plan == Plan::Auto {
                if self.watched.contains(dir) {
                    continue;
                }
                let watchable = volume::policy(dir) == volume::Policy::Watch;
                if watchable && watcher.is_none() {
                    let send = wake.clone();
                    let revision = self.revision;
                    *watcher = notify::recommended_watcher(move |e| {
                        let _ = send.send(Event::Changes(revision, e));
                    })
                    .ok();
                }
                if watchable
                    && watcher
                        .as_mut()
                        .is_some_and(|w| w.watch(dir, RecursiveMode::Recursive).is_ok())
                {
                    self.watched.insert(dir.clone());
                } else {
                    Arc::make_mut(&mut self.info.manual).insert(dir.clone());
                }
            } else if plan != Plan::Manual {
                let timer = previous
                    .iter()
                    .position(|t| t.path == *dir && t.plan == plan)
                    .map(|i| previous.swap_remove(i))
                    .unwrap_or_else(|| Timer::new(dir.clone(), plan, now));
                self.timers.push(timer);
            }
        }
        if self.watched.is_empty() {
            *watcher = None;
        }
    }
    fn rescan(&mut self, roots: &HashSet<PathBuf>) -> bool {
        let dirs: VecDeque<_> = self
            .scope
            .roots
            .iter()
            .filter(|p| {
                roots.contains(*p)
                    && matches!(
                        volume::policy(p),
                        volume::Policy::Watch | volume::Policy::Manual
                    )
                    && p.is_dir()
            })
            .cloned()
            .collect();
        for timer in &mut self.timers {
            if roots.contains(&timer.path) {
                timer.reset(Clock::now())
            }
        }
        if dirs.is_empty() {
            return self.send(Update {
                partial: !roots.is_empty(),
                ..Default::default()
            });
        }
        let partial = dirs.len() != roots.len();
        self.info.state = CacheState::Checking;
        self.send(Update {
            busy: true,
            ..Default::default()
        }) && self.walk(
            dirs,
            Update {
                partial,
                ..Default::default()
            },
            true,
        )
    }

    fn send(&self, mut update: Update) -> bool {
        if self.revision != self.active.load(Ordering::Acquire) {
            return false;
        }
        update.index = Some(self.info.clone());
        update.revision = self.revision;
        self.tx.send(Request::Update(update)).is_ok()
    }

    // FIFO with our patches. Refresh skips obsolete replies and Stop drops
    // queued senders, so this cannot wait on the UI or another disk operation.
    fn snapshot(&self) -> Option<Arc<Table>> {
        let (reply, rx) = mpsc::channel();
        self.tx.send(Request::Snapshot(self.revision, reply)).ok()?;
        rx.recv()
            .ok()
            .filter(|_| self.active.load(Ordering::Acquire) == self.revision)
    }

    fn emit(&mut self, mut update: Update) -> bool {
        if !update.removed.is_empty() {
            let Some(base) = self.snapshot() else {
                return false;
            };
            update.merge(&base);
        }
        if !self.scope.enabled() {
            if !update.busy {
                self.info.state = CacheState::Saved;
            }
            return self.send(update);
        }
        let initial = matches!(self.info.state, CacheState::Building | CacheState::Checking);
        self.dirty |= update.changed();
        if initial && !update.busy {
            self.dirty |= self.info.state == CacheState::Building;
            if self.dirty {
                // All rows are ready. Let the query worker search the complete
                // snapshot while we serialize it and wait for the disk flush.
                if self.info.state == CacheState::Building {
                    self.info.state = CacheState::Saving;
                }
                update.busy = true;
                return self.send(update) && self.flush();
            }
            self.info.state = CacheState::Restored;
        }
        self.send(update)
    }

    fn flush(&mut self) -> bool {
        let Some(rows) = self.snapshot() else {
            return false;
        };
        self.info.state = if self.scope.save(&rows).is_ok() {
            CacheState::Saved
        } else {
            CacheState::Unavailable
        };
        drop(rows);
        self.dirty = false;
        self.send(Update::default())
    }

    fn walk(&mut self, dirs: VecDeque<PathBuf>, update: Update, initial: bool) -> bool {
        // No extra directory handles during live checks, or on external drives.
        if initial
            && self.info.state == CacheState::Building
            && !dirs.is_empty()
            && dirs.iter().all(|dir| {
                self.watched.contains(dir) || volume::policy(dir) == volume::Policy::Watch
            })
        {
            return thread::scope(|s| {
                self.traverse(dirs, update, initial, open::Openers::start(s))
            });
        }
        self.traverse(dirs, update, initial, open::Openers::default())
    }

    fn traverse(
        &mut self,
        mut dirs: VecDeque<PathBuf>,
        mut update: Update,
        initial: bool,
        mut openers: open::Openers,
    ) -> bool {
        // Restore is already searchable. Compare directory entries off the query thread.
        // Only changed rows need new matching keys. Do not trust directory timestamps:
        // modifying a file in place need not update its parent directory.
        let checking = initial && self.info.state == CacheState::Checking;
        let checked: HashSet<_> = dirs.iter().cloned().collect();
        let previous = if checking && !checked.is_empty() {
            self.directories
                .retain(|p| !self.scope.in_roots(p, &checked));
            let Some(rows) = self.snapshot() else {
                return false;
            };
            Some(rows)
        } else {
            None
        };
        use std::collections::HashMap;
        // Each range stays within one immutable run of the old snapshot.
        let empty = Table::default();
        let rows = previous.as_deref().unwrap_or(&empty);
        let mut old: HashMap<&Path, Vec<std::ops::Range<usize>>> = HashMap::new();
        rows.groups(|parent, run| {
            if checked.len() == self.scope.roots.len() || self.scope.in_roots(parent, &checked) {
                old.entry(parent).or_default().push(run);
            }
        });
        let mut failed = HashSet::new();
        let mut block = Block::default();
        // Filter seeds before read-ahead. Children are filtered when enqueued.
        dirs.retain(|dir| !self.scope.excluded(dir));
        loop {
            if self.revision != self.active.load(Ordering::Acquire) {
                return false;
            }
            let Some((dir, iter)) = openers.next(&mut dirs) else {
                break;
            };
            if !self.directories.insert(dir.clone()) {
                continue;
            }
            let Ok(iter) = iter else {
                update.partial = true;
                failed.insert(dir.clone());
                continue;
            };
            let mut ordered = old
                .remove(dir.as_path())
                .into_iter()
                .flatten()
                .flatten()
                .map(|id| rows.view(id))
                .peekable();
            let mut lookup = HashMap::new();
            let check_children = self.scope.has_excluded_child(&dir);
            for item in iter {
                if self.revision != self.active.load(Ordering::Relaxed) {
                    return false;
                }
                let Ok((item, meta)) =
                    item.and_then(|item| item.metadata().map(|meta| (item, meta)))
                else {
                    update.partial = true;
                    failed.insert(dir.clone());
                    continue;
                };
                let raw_name = item.file_name();
                let name = raw_name.to_string_lossy();
                let leaf = Path::new(&raw_name);
                if !keep(leaf, &meta) {
                    continue;
                }
                if check_children && self.scope.excluded(&dir.join(&raw_name)) {
                    continue;
                }
                if meta.is_dir() {
                    let child = dir.join(&raw_name);
                    if !self.scope.roots.contains(&child) {
                        dirs.push_back(child);
                    }
                } else if leaf
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("bin") || s.eq_ignore_ascii_case("tmp"))
                    && self.scope.own_file(&dir.join(&raw_name))
                {
                    continue;
                }
                let prior = if ordered.peek().is_some_and(|h| h.name() == name) {
                    ordered.next()
                } else {
                    if ordered.peek().is_some() {
                        lookup.extend(ordered.by_ref().map(|h| (h.name().to_owned(), h)));
                    }
                    lookup.remove(name.as_ref())
                };
                if let Some(prior) = prior {
                    if prior.modified() == meta.last_write_time()
                        && prior.size() == (!meta.is_dir()).then(|| meta.file_size())
                    {
                        continue;
                    }
                    update.removed.insert(prior.path());
                }
                block.push_name(
                    &mut update.entries,
                    &dir,
                    &name,
                    meta.is_dir(),
                    meta.last_write_time(),
                    meta.file_size(),
                );
                if initial && !checking && update.entries.len() >= 1024 {
                    update.busy = true;
                    if !self.emit(std::mem::take(&mut update))
                        || self.revision != self.active.load(Ordering::Acquire)
                    {
                        return false;
                    }
                }
            }
            if !failed.contains(&dir) {
                update
                    .removed
                    .extend(ordered.chain(lookup.into_values()).map(|h| h.path()));
            }
        }
        drop(openers);
        block.finish(&mut update.entries);
        if initial {
            let now = Clock::now();
            for timer in &mut self.timers {
                if checked.contains(&timer.path) {
                    timer.reset(now)
                }
            }
            for root in &checked {
                if !failed.contains(root) {
                    Arc::make_mut(&mut self.info.last).insert(root.clone(), now.stamp());
                }
            }
        }
        update.removed.extend(
            old.into_iter()
                .filter(|(path, _)| !failed.iter().any(|p| path.starts_with(p)))
                .map(|(_, v)| v)
                .flat_map(|runs| runs.into_iter().flatten().map(|id| rows.view(id).path())),
        );
        drop(previous);
        self.emit(update)
    }

    fn patch(&mut self, paths: HashSet<PathBuf>) -> bool {
        let mut update = Update::default();
        let mut dirs = VecDeque::new();
        let mut batch = Block::default();
        let mut paths: Vec<_> = paths.into_iter().collect();
        paths.sort_by_key(|p| p.components().count());
        for p in paths {
            if self.scope.own_file(&p)
                || self.scope.excluded(&p)
                || !self.scope.in_roots(p.parent().unwrap_or(&p), &self.watched)
            {
                continue;
            }
            if !p
                .parent()
                .is_some_and(|parent| self.directories.contains(parent))
            {
                continue;
            }
            let meta = fs::symlink_metadata(&p).ok().filter(|m| keep(&p, m));
            if self.directories.contains(&p) {
                // A directory timestamp often changes along with a child.
                // Removed and renamed subtrees, however, need to be purged.
                if meta.as_ref().is_some_and(|m| m.is_dir()) {
                    continue;
                }
                self.directories.retain(|dir| !dir.starts_with(&p));
                update.trees.push(p.clone());
            }
            update.removed.insert(p.clone());
            if let Some(m) = meta {
                if m.is_dir() && !self.scope.roots.contains(&p) {
                    dirs.push_back(p.clone());
                }
                batch.push(
                    &mut update.entries,
                    &p,
                    m.is_dir(),
                    m.last_write_time(),
                    m.file_size(),
                );
            }
        }
        batch.finish(&mut update.entries);
        update.removed.is_empty() || self.walk(dirs, update, false)
    }
}

pub(super) fn start(
    settings: crate::settings::Shared,
    tx: mpsc::Sender<Request>,
    file: Option<PathBuf>,
) -> Scanner {
    let (wake, events) = mpsc::channel();
    let active = Arc::new(AtomicU64::new(0));
    let scanner = Scanner {
        revision: active.clone(),
        wake: wake.clone(),
    };
    #[cfg(test)]
    let bench = BENCH.get();
    thread::spawn(move || {
        'restart: loop {
            let revision = active.load(Ordering::Acquire);
            if revision == u64::MAX {
                return;
            }
            #[cfg(not(test))]
            let sources = roots();
            #[cfg(test)]
            let sources = if bench == Some(usize::MAX) {
                roots()
            } else {
                vec![]
            };
            let prefs = settings.read().unwrap().clone();
            let mut scope = cache::Scope::new(&sources, &prefs, file.clone());
            let before = scope.roots.len();
            // Unplugged drive letters stay in the cache signature and retain
            // their timers, but must not be enumerated while absent.
            let mut dirs = Vec::new();
            scope.roots.retain(|dir| match volume::policy(dir) {
                volume::Policy::Skip => false,
                volume::Policy::Offline => true,
                _ => {
                    dirs.push(dir.clone());
                    true
                }
            });
            let update = Update {
                partial: before != dirs.len(),
                ..Default::default()
            };
            #[cfg(test)]
            let mut update = update;
            #[cfg(test)]
            if let Some(n) = bench {
                if n != usize::MAX {
                    let mut block = Block::default();
                    for i in 0..n {
                        let p = if i % 10 == 0 {
                            format!(r"D:\项目\实验数据 {i:06}.xlsx")
                        } else {
                            format!(r"D:\Data\Report {i:06}.pdf")
                        };
                        block.push(&mut update.entries, Path::new(&p), false, i as u64, 80);
                    }
                    block.finish(&mut update.entries);
                }
            } else if dirs.is_empty() && file.is_none() {
                update.entries = Table::from_hits(&fixtures::examples());
            }
            let mut scan = Scan {
                tx: &tx,
                active: &active,
                revision,
                scope,
                info: IndexInfo {
                    sources: Arc::new(sources),
                    ..Default::default()
                },
                dirty: false,
                timers: vec![],
                watched: HashSet::new(),
                directories: HashSet::new(),
            };
            if revision == 0
                && let Some(entries) = scan.scope.load()
            {
                scan.info.state = CacheState::Checking;
                if !scan.send(Update {
                    entries,
                    busy: true,
                    ..Default::default()
                }) {
                    continue;
                }
            }
            let mut watcher = None;
            scan.configure(&prefs, &wake, &mut watcher);
            if scan.info.state == CacheState::Checking {
                dirs.retain(|p| scan.watched.contains(p));
            }
            if !scan.walk(dirs.into(), update, true) {
                continue;
            }
            loop {
                let now = Clock::now();
                let due: HashSet<_> = scan
                    .timers
                    .iter()
                    .filter(|t| t.delay(now) == Some(Duration::ZERO))
                    .map(|t| t.path.clone())
                    .collect();
                if !due.is_empty() {
                    if !scan.rescan(&due) {
                        continue 'restart;
                    }
                    continue;
                }
                let deadline = scan
                    .timers
                    .iter()
                    .filter_map(|t| t.delay(now))
                    .chain(scan.dirty.then_some(Duration::from_secs(2)))
                    .min();
                let first = if let Some(wait) = deadline {
                    match events.recv_timeout(wait) {
                        Ok(e) => e,
                        Err(mpsc::RecvTimeoutError::Disconnected) => return,
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            if scan.dirty && !scan.flush() {
                                continue 'restart;
                            }
                            continue;
                        }
                    }
                } else {
                    let Ok(e) = events.recv() else { return };
                    e
                };
                let mut check = HashSet::new();
                let mut paths = HashSet::new();
                if matches!(first, Event::Changes(..)) {
                    thread::sleep(Duration::from_millis(100));
                }
                for event in std::iter::once(first).chain(events.try_iter().take(4095)) {
                    match event {
                        Event::Stop => return,
                        Event::Check(root) => {
                            check.insert(root);
                        }
                        Event::Configure => {
                            let previous = scan.watched.clone();
                            let prefs = settings.read().unwrap().clone();
                            scan.configure(&prefs, &wake, &mut watcher);
                            check.extend(scan.watched.difference(&previous).cloned());
                            if check.is_empty() {
                                scan.send(Update::default());
                            }
                        }
                        Event::Restart if revision != active.load(Ordering::Acquire) => {
                            continue 'restart;
                        }
                        Event::Changes(r, e) if r == revision => match e {
                            Ok(e) if e.need_rescan() => {
                                check.extend(scan.watched.iter().cloned());
                            }
                            Ok(e) => paths.extend(e.paths),
                            Err(_) => {
                                scan.emit(Update {
                                    partial: true,
                                    ..Default::default()
                                });
                            }
                        },
                        _ => {}
                    }
                }
                if !check.is_empty() && !scan.rescan(&check) {
                    continue 'restart;
                }
                if !scan.patch(paths) {
                    continue 'restart;
                }
            }
        }
    });
    scanner
}
