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

// A true value marks a structural event. Coalesce repeated writes before
// waking the scanner, even when a single copy generates thousands of events.
type Changes = std::collections::HashMap<PathBuf, bool>;

#[derive(Default)]
struct Pending {
    revision: u64,
    paths: Changes,
}

impl Pending {
    fn record(&mut self, revision: u64, event: notify::Event) -> bool {
        // Only an empty-to-nonempty transition wakes the scanner. An old
        // callback must not claim that transition for a discarded revision.
        if self.revision != revision {
            return false;
        }
        let structural = !matches!(
            event.kind,
            notify::EventKind::Modify(notify::event::ModifyKind::Any)
        );
        let empty = self.paths.is_empty();
        for p in event.paths {
            *self.paths.entry(p).or_default() |= structural;
        }
        empty && !self.paths.is_empty()
    }
}

#[derive(Default)]
struct Live {
    trees: HashSet<PathBuf>,
    files: std::collections::HashMap<PathBuf, HashSet<std::ffi::OsString>>,
}
impl Live {
    fn record(&mut self, path: &Path, subtree: bool) {
        if subtree {
            self.trees.insert(path.to_owned());
        }
        if let (Some(parent), Some(name)) = (path.parent(), path.file_name()) {
            self.files
                .entry(parent.to_owned())
                .or_default()
                .insert(name.to_owned());
        }
    }
    fn covers(&self, path: &Path) -> bool {
        if self.trees.len() <= 8 {
            self.trees.iter().any(|t| path.starts_with(t))
        } else {
            path.ancestors().any(|p| self.trees.contains(p))
        }
    }
}

impl Update {
    fn skip_live(&mut self, live: &Live) {
        if live.files.is_empty() {
            return;
        }
        self.removed.retain(|p| {
            !live.covers(p)
                && !p
                    .parent()
                    .and_then(|dir| live.files.get(dir))
                    .is_some_and(|names| p.file_name().is_some_and(|name| names.contains(name)))
        });
        live.filter(&mut self.entries);
    }
}
impl Live {
    fn filter(&self, rows: &mut Table) {
        let mut last = None;
        let mut names = None;
        let mut covered = false;
        let mut buffer = PathBuf::new();
        rows.retain(|e| {
            let id = e.folder().id();
            if last != Some(id) {
                last = Some(id);
                let parent = e.folder().in_buffer(&mut buffer);
                names = self.files.get(parent);
                covered = self.covers(parent);
            }
            !covered
                && !names.is_some_and(|set| set.contains(std::ffi::OsStr::new(e.name().as_ref())))
        });
    }
}
impl Update {
    pub(super) fn changed(&self) -> bool {
        self.replace || !self.entries.is_empty()
    }
    // Only the scanner produces updates. Its snapshot includes all earlier
    // batches, and a newer revision discards this replacement as a whole.
    fn merge(&mut self, base: &Table) {
        let mut rows = base.clone();
        let mut mask = Live::default();
        mask.trees.extend(std::mem::take(&mut self.trees));
        for path in std::mem::take(&mut self.removed) {
            mask.record(&path, false);
        }
        mask.filter(&mut rows);
        rows.append(std::mem::take(&mut self.entries));
        self.entries = rows;
        self.replace = true;
    }
}
enum Event {
    Restart,
    Configure,
    Check(PathBuf),
    Changes(u64),
    Rescan(u64),
    Stop,
}
pub(super) struct Scanner {
    revision: Arc<AtomicU64>,
    wake: mpsc::Sender<Event>,
    pending: Arc<std::sync::Mutex<Pending>>,
}
impl Scanner {
    pub fn configure(&self) {
        let _ = self.wake.send(Event::Configure);
    }
    pub fn check(&self, root: PathBuf) {
        let _ = self.wake.send(Event::Check(root));
    }
    pub fn probe(&self, path: PathBuf) {
        // A stale hit can be reported before the reader reaches its drive.
        self.pending.lock().unwrap().paths.insert(path, true);
        let _ = self
            .wake
            .send(Event::Changes(self.revision.load(Ordering::Acquire)));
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
                Some(
                    "node_modules"
                        | "target"
                        | ".git"
                        | ".venv"
                        | "__pycache__"
                        | ".cache"
                        | "$Recycle.Bin"
                        | "System Volume Information"
                        | "$WINDOWS.~BT"
                        | "$Windows.~WS"
                )
            ))
}

struct Scan<'a> {
    tx: &'a mpsc::Sender<Request>,
    active: &'a AtomicU64,
    pending: Arc<std::sync::Mutex<Pending>>,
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
                    let pending = self.pending.clone();
                    *watcher =
                        notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                            let event = match event {
                                Ok(e) if !e.need_rescan() => e,
                                _ => {
                                    let _ = send.send(Event::Rescan(revision));
                                    return;
                                }
                            };
                            if pending.lock().unwrap().record(revision, event) {
                                let _ = send.send(Event::Changes(revision));
                            }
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

    fn walking(&self) -> bool {
        matches!(
            self.info.state,
            CacheState::Building | CacheState::Expanding | CacheState::Checking
        )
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
        self.dirty |= update.changed();
        if self.walking() && !update.busy {
            self.dirty |= self.info.state != CacheState::Checking;
            if self.dirty {
                // All rows are ready. Let the query worker search the complete
                // snapshot while we serialize it and wait for the disk flush.
                if self.info.state != CacheState::Checking {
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
        if !initial || dirs.is_empty() {
            return self.traverse(dirs, update, initial, open::Openers::default(), None);
        }
        let local = dirs
            .iter()
            .all(|p| self.watched.contains(p) || volume::policy(p) == volume::Policy::Watch);
        let roots: Vec<_> = dirs.iter().filter(|p| p.parent().is_none()).collect();
        if roots.is_empty() && self.info.state != CacheState::Checking {
            return thread::scope(|s| {
                let openers = if local {
                    open::Openers::start(s)
                } else {
                    Default::default()
                };
                self.traverse(dirs, update, true, openers, None)
            });
        }

        // Readers enumerate independently. Only this coordinator merges with the
        // searchable snapshot, including changes arriving during a slow walk.
        let mut lanes = vec![VecDeque::new(); if local { roots.len().clamp(1, 3) } else { 1 }];
        for dir in &dirs {
            let lane = roots
                .iter()
                .position(|root| dir.starts_with(root))
                .unwrap_or(0)
                % lanes.len();
            lanes[lane].push_back(dir.clone());
        }
        let checking = self.info.state == CacheState::Checking;
        let completed = thread::scope(|s| {
            let (tx, rx) = mpsc::sync_channel::<Update>(6);
            let mut tasks = Vec::new();
            for queue in lanes {
                let mut worker = Scan {
                    tx: self.tx,
                    active: self.active,
                    revision: self.revision,
                    scope: self.scope.clone(),
                    info: self.info.clone(),
                    dirty: false,
                    timers: vec![],
                    watched: HashSet::new(),
                    pending: Default::default(),
                };
                let output = tx.clone();
                tasks.push(s.spawn(move || {
                    thread::scope(|helpers| {
                        let openers = if local {
                            open::Openers::start(helpers)
                        } else {
                            Default::default()
                        };
                        worker
                            .traverse(queue, Update::default(), true, openers, Some(&output))
                            .then_some(worker.info.last)
                    })
                }));
            }
            drop(tx);
            let mut shadow = Live::default();
            let mut tick = std::time::Instant::now();
            loop {
                if self.revision != self.active.load(Ordering::Acquire) {
                    return false;
                }
                if tick.elapsed() >= Duration::from_millis(350) {
                    tick = std::time::Instant::now();
                    let paths = self.take_changes();
                    if !paths.is_empty() && !self.patch(paths, Some(&mut shadow)) {
                        return false;
                    }
                }
                match rx.recv_timeout(Duration::from_millis(100)) {
                    Ok(mut batch) => {
                        // Never let older directory listings undo a newer notification.
                        batch.skip_live(&shadow);
                        if !checking && self.revision == 0 {
                            self.info.state = CacheState::Expanding;
                        }
                        batch.busy = true;
                        if !self.emit(batch) {
                            return false;
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
            for task in tasks {
                let Some(last) = task.join().unwrap() else {
                    return false;
                };
                Arc::make_mut(&mut self.info.last)
                    .extend(last.iter().map(|(k, v)| (k.clone(), v.clone())));
            }
            true
        });
        if !completed {
            return false;
        }
        for timer in &mut self.timers {
            if dirs.contains(&timer.path) {
                timer.reset(Clock::now());
            }
        }
        self.finish_walk(update)
    }

    fn finish_walk(&mut self, mut update: Update) -> bool {
        #[cfg(test)]
        if let Some(root) = self.scope.roots.first() {
            bench::consistency::checkpoint(root);
        }
        // A move may have arrived after the last periodic drain, or during a
        // single-root scan. Apply one last burst on top of the listing before
        // unlocking queries and saving. Later events keep their own wakeup.
        let paths = self.take_changes();
        if paths.is_empty() {
            return self.emit(update);
        }
        update.busy = true;
        self.emit(update) && self.patch(paths, None) && self.emit(Update::default())
    }
    fn traverse(
        &mut self,
        mut dirs: VecDeque<PathBuf>,
        mut update: Update,
        initial: bool,
        mut openers: open::Openers,
        output: Option<&mpsc::SyncSender<Update>>,
    ) -> bool {
        // Restore is already searchable. Compare directory entries off the query thread.
        // Only changed rows need new matching keys. Do not trust directory timestamps:
        // modifying a file in place need not update its parent directory.
        let checking = initial && self.info.state == CacheState::Checking;
        let checked: HashSet<_> = dirs.iter().cloned().collect();
        let previous = if checking && !checked.is_empty() {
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
        // Store only a lookup hint. Check the actual directory on every
        // match and preserve any other paths that share its hash bucket.
        use std::hash::BuildHasher;
        let hashes = std::collections::hash_map::RandomState::new();
        let mut old: HashMap<u64, Vec<std::ops::Range<usize>>> = HashMap::new();
        rows.groups(|parent, run| {
            if checked.len() == self.scope.roots.len() || self.scope.in_roots(parent, &checked) {
                old.entry(hashes.hash_one(parent)).or_default().push(run);
            }
        });
        let mut spelling = [0; 255];
        let mut failed = HashSet::new();
        let mut block = Block::default();
        // Filter seeds before read-ahead. Children are filtered when enqueued.
        dirs.retain(|dir| !self.scope.excluded(dir));
        // First use: publish common and explicitly added folders before
        // expanding to entire drives. Explicit rebuilds remain all-or-nothing.
        let mut drives = VecDeque::new();
        if initial && !checking && self.revision == 0 {
            dirs.retain(|dir| {
                if dir.parent().is_none() {
                    drives.push_back(dir.clone());
                    false
                } else {
                    true
                }
            });
        }
        let staged =
            !initial || !drives.is_empty() || (output.is_some() && !checking && self.revision == 0);
        let send = |scan: &mut Self, batch: Update| match output {
            Some(out) => out.send(batch).is_ok(),
            None => scan.emit(batch),
        };
        let final_busy = update.busy;
        let mut published = std::time::Instant::now();
        loop {
            if self.revision != self.active.load(Ordering::Acquire) {
                return false;
            }
            if (staged || checking) && published.elapsed() >= Duration::from_millis(750) {
                published = std::time::Instant::now();
                block.finish(&mut update.entries);
                if !update.entries.is_empty() || !update.removed.is_empty() {
                    if initial && !checking {
                        self.info.state = CacheState::Expanding;
                    }
                    update.busy = true;
                    if !send(self, std::mem::take(&mut update)) {
                        return false;
                    }
                }
            }
            let Some((dir, iter)) = openers.next(&mut dirs) else {
                if !drives.is_empty() {
                    dirs = std::mem::take(&mut drives);
                    block.finish(&mut update.entries);
                    if !update.entries.is_empty() {
                        self.info.state = CacheState::Expanding;
                        update.busy = true;
                        if !send(self, std::mem::take(&mut update)) {
                            return false;
                        }
                    }
                    continue;
                }
                break;
            };
            let Ok(iter) = iter else {
                update.partial = true;
                failed.insert(dir.clone());
                continue;
            };
            let mut runs = Vec::new();
            if checking {
                let key = hashes.hash_one(dir.as_path());
                if let Some(found) = old.remove(&key) {
                    runs = found;
                    runs.retain(|run| {
                        if rows.view(run.start).parent().as_ref() == dir {
                            true
                        } else {
                            old.entry(key).or_default().push(run.clone());
                            false
                        }
                    });
                }
            }
            let mut ordered = runs
                .into_iter()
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
                    if !self.scope.is_root(&child) {
                        dirs.push_back(child);
                    }
                } else if leaf
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("bin") || s.eq_ignore_ascii_case("tmp"))
                    && self.scope.own_file(&dir.join(&raw_name))
                {
                    continue;
                }
                let prior = if ordered
                    .peek()
                    .is_some_and(|h| h.name_in(&mut spelling) == name)
                {
                    ordered.next()
                } else {
                    if ordered.peek().is_some() {
                        lookup.extend(ordered.by_ref().map(|h| (h.name().into_owned(), h)));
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
                if !checking
                    && update.entries.len()
                        >= if !initial || self.info.state == CacheState::Expanding {
                            8192
                        } else {
                            1024
                        }
                {
                    published = std::time::Instant::now();
                    if staged && initial {
                        self.info.state = CacheState::Expanding;
                    }
                    update.busy = true;
                    if !send(self, std::mem::take(&mut update))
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
            old.into_values()
                .flatten()
                .filter(|run| {
                    let row = rows.view(run.start);
                    let path = row.parent();
                    !failed.iter().any(|p| path.starts_with(p))
                })
                .flatten()
                .map(|id| rows.view(id).path()),
        );
        drop(previous);
        update.busy = final_busy;
        if initial && output.is_none() {
            self.finish_walk(update)
        } else {
            send(self, update)
        }
    }

    fn take_changes(&self) -> Changes {
        std::mem::take(&mut self.pending.lock().unwrap().paths)
    }

    // Check only the parents touched by this burst instead of retaining a
    // second full path for every directory (including empty directories).
    fn eligible_parent(&self, p: &Path, valid: &mut HashSet<PathBuf>) -> bool {
        for dir in p.ancestors() {
            if self.scope.is_root(dir) || valid.contains(dir) {
                break;
            }
            if !fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir() && keep(dir, &m)) {
                return false;
            }
        }
        valid.insert(p.to_owned());
        true
    }

    fn patch(&mut self, paths: Changes, mut shadow: Option<&mut Live>) -> bool {
        let mut update = Update::default();
        let mut dirs = VecDeque::new();
        let mut batch = Block::default();
        let mut paths: Vec<_> = paths.into_iter().collect();
        paths.sort_by_key(|(p, _)| p.components().count());
        let mut valid = HashSet::new();
        let mut covered = HashSet::new();
        for (p, structural) in paths {
            let Some(parent) = p.parent() else {
                continue;
            };
            if self.scope.own_file(&p)
                || self.scope.excluded(&p)
                || !self.scope.in_roots(parent, &self.watched)
                || parent.ancestors().any(|dir| covered.contains(dir))
                || !self.eligible_parent(parent, &mut valid)
            {
                continue;
            }
            let meta = match fs::symlink_metadata(&p) {
                Ok(m) if keep(&p, &m) => Some(m),
                Ok(_) => None,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
                Err(_) => {
                    update.partial = true;
                    continue;
                }
            };
            let directory = meta.as_ref().is_some_and(|m| m.is_dir());
            // Changing a child also changes the parent timestamp. Only a
            // create/remove/rename can require re-enumerating a whole tree.
            if directory && !structural {
                continue;
            }
            let subtree = (structural || meta.is_none()) && !self.scope.is_root(&p);
            if subtree {
                covered.insert(p.clone());
                update.trees.push(p.clone());
                if directory {
                    dirs.push_back(p.clone());
                }
            }
            if let Some(live) = shadow.as_deref_mut() {
                live.record(&p, subtree);
            }
            update.removed.insert(p.clone());
            if let Some(m) = meta {
                batch.push(
                    &mut update.entries,
                    &p,
                    directory,
                    m.last_write_time(),
                    m.file_size(),
                );
            }
        }
        batch.finish(&mut update.entries);
        let walking = self.walking();
        update.busy = walking || !dirs.is_empty();
        if update.removed.is_empty() && !update.partial {
            return true;
        }
        // Publish removed paths and new folder roots before opening their children.
        if !self.emit(update) {
            return false;
        }
        if dirs.is_empty() {
            return true;
        }
        self.walk(
            dirs,
            Update {
                busy: walking,
                ..Default::default()
            },
            false,
        )
    }
}

pub(super) fn start(
    settings: crate::settings::Shared,
    tx: mpsc::Sender<Request>,
    file: Option<PathBuf>,
) -> Scanner {
    let (wake, events) = mpsc::channel();
    let active = Arc::new(AtomicU64::new(0));
    let pending = Arc::new(std::sync::Mutex::new(Pending::default()));
    let scanner = Scanner {
        pending: pending.clone(),
        revision: active.clone(),
        wake: wake.clone(),
    };
    #[cfg(test)]
    let bench = BENCH.get();
    #[cfg(test)]
    if bench == Some(usize::MAX) && std::env::var("POPIK_BENCH_INDEX").as_deref() == Ok("snapshot")
    {
        // Never watch or save to the frozen sample. Report a load failure
        // immediately to the test rather than waiting for a disk walk.
        thread::spawn(move || {
            let _ = tx.send(Request::Update(Update {
                entries: super::bench::sample().unwrap_or_default(),
                ..Default::default()
            }));
        });
        return scanner;
    }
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
            *pending.lock().unwrap() = Pending {
                revision,
                paths: Changes::new(),
            };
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
                pending: pending.clone(),
            };
            let mut watcher = None;
            scan.configure(&prefs, &wake, &mut watcher);
            if revision == 0
                && let Some((entries, subset)) = scan
                    .scope
                    .restore(scan.watched.len() == scan.scope.roots.len())
            {
                scan.dirty = subset;
                scan.info.state = CacheState::Checking;
                if !scan.send(Update {
                    entries,
                    busy: true,
                    ..Default::default()
                }) {
                    continue;
                }
            }
            if scan.info.state == CacheState::Checking {
                dirs.retain(|p| scan.watched.contains(p));
            }
            let full_disk = dirs.iter().any(|p| p.parent().is_none());
            if full_disk
                && scan.info.state == CacheState::Building
                && !scan.send(Update {
                    busy: true,
                    ..Default::default()
                })
            {
                continue;
            }
            if !scan.walk(dirs.into(), update, true) {
                continue;
            }
            // Avoid serializing a whole drive for every burst of file events.
            let mut checkpoint = None;
            loop {
                let now = Clock::now();
                let save_in = if full_disk && scan.dirty {
                    let due = checkpoint
                        .get_or_insert_with(|| std::time::Instant::now() + Duration::from_secs(60));
                    if due.elapsed() > Duration::ZERO {
                        if !scan.flush() {
                            continue 'restart;
                        }
                        checkpoint = None;
                        continue;
                    }
                    Some(due.saturating_duration_since(std::time::Instant::now()))
                } else {
                    checkpoint = None;
                    scan.dirty.then_some(Duration::from_secs(2))
                };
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
                    .chain(save_in)
                    .min();
                let first = if let Some(wait) = deadline {
                    match events.recv_timeout(wait) {
                        Ok(e) => e,
                        Err(mpsc::RecvTimeoutError::Disconnected) => return,
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            if !full_disk && scan.dirty && !scan.flush() {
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
                let mut changed = false;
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
                        Event::Changes(r) if r == revision => changed = true,
                        Event::Rescan(r) if r == revision => {
                            check.extend(scan.watched.iter().cloned())
                        }
                        _ => {}
                    }
                }
                if !check.is_empty() && !scan.rescan(&check) {
                    continue 'restart;
                }
                if changed && !scan.patch(scan.take_changes(), None) {
                    continue 'restart;
                }
            }
        }
    });
    scanner
}

#[test]
fn retired_watcher_cannot_swallow_the_first_wakeup_after_refresh() {
    let mut pending = Pending {
        revision: 1,
        ..Default::default()
    };
    let change = |name: &str| notify::Event::new(notify::EventKind::Any).add_path(name.into());
    // The old Windows watch may still deliver a callback after its handle
    // was dropped. The scanner ignores wakeups tagged with the old revision.
    let old = pending.record(0, change("old.txt"));
    assert!(
        pending.record(1, change("new.txt")),
        "current watch did not wake the scanner"
    );
    assert!(!old);
    assert!(!pending.record(1, change("second.txt")));
    assert_eq!(pending.paths.len(), 2);
    assert!(!pending.paths.contains_key(Path::new("old.txt")));
}

#[test]
fn late_listing_cannot_undo_an_observed_move() {
    let mut live = Live::default();
    live.record(Path::new(r"D:\old"), true);
    live.record(Path::new(r"D:\new"), true);
    live.record(Path::new(r"D:\other\updated.txt"), false);
    let mut listing = Update::default();
    let mut block = Block::default();
    for name in [
        r"D:\old",
        r"D:\old\deep\a.txt",
        r"D:\new\b.txt",
        r"D:\other\updated.txt",
        r"D:\older\keep.txt",
    ] {
        let p = Path::new(name);
        block.push(&mut listing.entries, p, false, 0, 0);
        listing.removed.insert(p.into());
    }
    block.finish(&mut listing.entries);
    listing.skip_live(&live);
    assert_eq!(listing.entries.len(), 1);
    assert_eq!(
        listing.entries.iter().next().unwrap().path(),
        Path::new(r"D:\older\keep.txt")
    );
    assert_eq!(
        listing.removed,
        HashSet::from([PathBuf::from(r"D:\older\keep.txt")])
    );
}
