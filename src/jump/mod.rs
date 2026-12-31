pub(crate) mod dialog;
#[cfg(test)]
mod live;
pub(crate) mod picker;

use crate::{providers::Managers, settings::Shared};
use std::sync::Arc;
use std::{
    ptr::null_mut,
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread::sleep,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::*,
    UI::{Accessibility::*, WindowsAndMessaging::*},
};

use crate::providers::{ADAPTERS, class, owner};

// Some hosts reactivate a disabled owner while a modal file picker is still open.
// Never follow a popup from another process or an unrelated window.
fn foreground_target(h: HWND) -> HWND {
    if h.is_null() || class(h) == "#32770" {
        return h;
    }
    unsafe {
        let popup = GetLastActivePopup(h);
        if popup != h && !popup.is_null() && class(popup) == "#32770" && IsWindowVisible(popup) != 0
        {
            let mut a = 0;
            let mut b = 0;
            GetWindowThreadProcessId(h, &mut a);
            GetWindowThreadProcessId(popup, &mut b);
            if a != 0
                && a == b
                && GetWindow(popup, GW_OWNER) == h
                && windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(h) == 0
            {
                return popup;
            }
        }
    }
    h
}

fn source(last: usize, managers: &Managers) -> Option<(HWND, String)> {
    let h = last as HWND;
    if !h.is_null() {
        let c = class(h);
        // Never substitute a different manager after the last one closed or was removed.
        return managers.identify(&c, h).map(|_| (h, c));
    }
    unsafe {
        let mut h = GetTopWindow(null_mut());
        for _ in 0..2048 {
            if h.is_null() {
                break;
            }
            if IsWindowVisible(h) != 0 {
                let c = class(h);
                if managers.identify(&c, h).is_some() {
                    return Some((h, c));
                }
            }
            h = GetWindow(h, GW_HWNDNEXT);
        }
    }
    None
}

pub static ENABLED: AtomicBool = AtomicBool::new(true);
static SEQUENCE: AtomicU64 = AtomicU64::new(0);
static EVENTS: OnceLock<mpsc::Sender<(usize, u64)>> = OnceLock::new();

thread_local! {
    static PANE_SETTINGS: std::cell::OnceCell<Shared>=const{std::cell::OnceCell::new()};
    static PANE_HOOK: std::cell::Cell<(usize,usize,usize)>=const{std::cell::Cell::new((0,0,0))};
    static TAB_TIMER: std::cell::Cell<usize>=const{std::cell::Cell::new(0)};
}
unsafe extern "system" fn pane_focus(
    _: HWINEVENTHOOK,
    event: u32,
    h: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    let (root, _, _) = PANE_HOOK.get();
    if root == 0 || h.is_null() || GetAncestor(h, GA_ROOT) != root as HWND {
        return;
    }
    if event == EVENT_OBJECT_FOCUS {
        crate::providers::remember(root as HWND, h);
    }
    if (event == EVENT_OBJECT_NAMECHANGE && h == root as HWND)
        || (event == EVENT_OBJECT_SELECTION && (h == root as HWND || class(h) == "SysTabControl32"))
    {
        queue_tab();
    }
}
// Only the current manager's own UI thread is watched. Debounce bursts of
// title and tab events, with no periodic work while the desktop is idle.
unsafe fn queue_tab() {
    if PANE_SETTINGS.with(|s| s.get().is_none()) || !ENABLED.load(Ordering::Acquire) {
        return;
    }
    let prev = TAB_TIMER.replace(0);
    if prev != 0 {
        KillTimer(null_mut(), prev);
    }
    TAB_TIMER.set(SetTimer(null_mut(), 0, 100, Some(sample_tab)));
}
unsafe extern "system" fn sample_tab(_: HWND, _: u32, timer: usize, _: u32) {
    if timer != TAB_TIMER.get() {
        return;
    }
    KillTimer(null_mut(), timer);
    TAB_TIMER.set(0);
    let id = PANE_HOOK.get().0;
    let h = id as HWND;
    if id == 0 || GetForegroundWindow() != h || !ENABLED.load(Ordering::Acquire) {
        return;
    }
    let Some(settings) = PANE_SETTINGS.with(|s| s.get().cloned()) else {
        return;
    };
    let managers = settings.read().unwrap().managers;
    let Some(i) = managers
        .identify(&class(h), h)
        .filter(|&i| managers.enabled(i))
    else {
        return;
    };
    let Some(pid) = owner(h) else {
        return;
    };
    let sequence = SEQUENCE.load(Ordering::Acquire);
    worker(&OBSERVING[i], false, move || {
        let h = id as HWND;
        if owner(h) == Some(pid)
            && GetForegroundWindow() == h
            && let Some(path) = managers.resolve(&class(h), h)
            && GetForegroundWindow() == h
            && SEQUENCE.load(Ordering::Acquire) == sequence
            && settings.read().unwrap().managers.enabled(i)
        {
            crate::providers::tab_paths(h, pid, Some(&path));
        }
    });
}
pub(crate) unsafe fn stop_pane_hook() {
    let (_, hook, name_hook) = PANE_HOOK.replace((0, 0, 0));
    for token in [hook, name_hook] {
        if token != 0 {
            UnhookWinEvent(token as HWINEVENTHOOK);
        }
    }
    let timer = TAB_TIMER.replace(0);
    if timer != 0 {
        KillTimer(null_mut(), timer);
    }
}
unsafe fn watch_pane(window: HWND, managers: &Managers) {
    stop_pane_hook();
    let c = class(window);
    let Some(i) = managers
        .identify(&c, window)
        .filter(|&i| managers.enabled(i) && ADAPTERS[i].inspect_tabs())
    else {
        return;
    };
    let mut pid = 0;
    let tid = GetWindowThreadProcessId(window, &mut pid);
    if tid == 0 || pid == 0 {
        return;
    }
    let panes = matches!(ADAPTERS[i].name, "Q-Dir" | "Directory Opus");
    let hook = SetWinEventHook(
        if panes {
            EVENT_OBJECT_FOCUS
        } else {
            EVENT_OBJECT_SELECTION
        },
        EVENT_OBJECT_SELECTION,
        null_mut(),
        Some(pane_focus),
        pid,
        tid,
        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
    );
    let name_hook = SetWinEventHook(
        EVENT_OBJECT_NAMECHANGE,
        EVENT_OBJECT_NAMECHANGE,
        null_mut(),
        Some(pane_focus),
        pid,
        tid,
        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
    );
    PANE_HOOK.set((window as usize, hook as usize, name_hook as usize));
    queue_tab();
    if !panes {
        return;
    }
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as _,
        ..Default::default()
    };
    if GetGUIThreadInfo(tid, &mut info) != 0 {
        crate::providers::remember(window, info.hwndFocus);
    }
}

unsafe extern "system" fn on_focus(
    _: HWINEVENTHOOK,
    _: u32,
    h: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if !h.is_null()
        && let Some(tx) = EVENTS.get()
    {
        if let Some(settings) = PANE_SETTINGS.with(|s| s.get().cloned()) {
            let m = settings.read().unwrap().managers;
            watch_pane(h, &m);
        }
        let sequence = SEQUENCE.fetch_add(1, Ordering::AcqRel) + 1;
        let _ = tx.send((h as usize, sequence));
    }
}

#[derive(Default)]
struct Visits {
    manager: usize,
    manager_pid: Option<u32>,
    visits: u64,
    seen: std::collections::HashMap<usize, (u64, std::path::PathBuf)>,
}
impl Visits {
    fn dispatch(&mut self, h: HWND, managers: &Managers, current: impl Fn() -> bool) -> bool {
        // Resolve the startup source once, before retrying. Never mix observations
        // from two windows or jump to a different manager on a failed read.
        if class(h) == "#32770"
            && self.manager == 0
            && current()
            && let Some((window, _)) = source(0, managers)
        {
            self.visit(window as usize);
        }
        if class(h) == "#32770" && self.manager != 0 {
            let source = self.manager as HWND;
            if owner(source) != self.manager_pid
                || !managers
                    .identify(&class(source), source)
                    .is_some_and(|i| managers.enabled(i))
            {
                return false;
            }
        }
        let expected_pid = self.manager_pid;
        self.dispatch_using(h, managers, current, |id| {
            if id == 0 || crate::providers::owner(id as HWND) != expected_pid {
                return None;
            }
            source(id, managers).and_then(|(window, name)| managers.resolve(&name, window))
        })
    }
    fn dispatch_using(
        &mut self,
        h: HWND,
        managers: &Managers,
        current: impl Fn() -> bool,
        mut read: impl FnMut(usize) -> Option<std::path::PathBuf>,
    ) -> bool {
        // Only retain visible pickers. HWNDs can be reused after their windows close.
        self.seen
            .retain(|key, _| unsafe { IsWindowVisible(*key as HWND) != 0 });
        let name = class(h);
        if managers.identify(&name, h).is_some() {
            self.visit(h as usize);
            return false;
        }
        if self.manager == 0 || name != "#32770" || !current() {
            return false;
        }
        for delay in [16, 32, 50, 65, 65, 65, 65, 65, 65, 65] {
            sleep(Duration::from_millis(delay));
            if !current() {
                return false;
            }
            if let Some(band) = dialog::address(h) {
                let id = h as usize;
                let previous = self.seen.get(&id).map(|(_, p)| p.as_path());
                let Some(path) = settled_folder(previous, || read(self.manager), &current, sleep)
                else {
                    return false;
                };
                if !self.should_jump(id, &path)
                    || !current()
                    || !dialog::navigate(h, band, &path, &current)
                {
                    return false;
                }
                self.seen.insert(id, (self.visits, path));
                return true;
            }
        }
        false
    }
    fn visit(&mut self, h: usize) {
        self.manager = h;
        self.manager_pid = crate::providers::owner(h as HWND);
        self.visits += 1;
    }
    fn should_jump(&self, h: usize, path: &std::path::Path) -> bool {
        self.seen
            .get(&h)
            .is_none_or(|(visit, previous)| *visit != self.visits || previous != path)
    }
}

// Foreground changes can precede the address/selection update. Require a
// stable pair, allowing more time for an unchanged or not-yet-published path.
// The final sample wins. No retry ever re-sends a navigation command.
fn settled_folder(
    previous: Option<&std::path::Path>,
    mut read: impl FnMut() -> Option<std::path::PathBuf>,
    current: impl Fn() -> bool,
    wait: impl Fn(Duration),
) -> Option<std::path::PathBuf> {
    let mut last = None;
    let start = std::time::Instant::now();
    for (i, ms) in [0, 32, 55, 85, 120].into_iter().enumerate() {
        if ms > 0 {
            wait(Duration::from_millis(ms));
        }
        if !current() {
            return None;
        }
        let next = read();
        if !current() {
            return None;
        }
        if next.is_some() && next == last && (previous != next.as_deref() || i >= 3) {
            return next;
        }
        if start.elapsed() > Duration::from_millis(380) {
            return next;
        }
        last = next;
    }
    last
}

pub fn listen(
    settings: Shared,
    notice: Option<Box<dyn Fn(Option<picker::Picker>) + Send>>,
) -> HWINEVENTHOOK {
    let (tx, rx) = mpsc::channel();
    let _ = EVENTS.set(tx);
    unsafe {
        let _ = PANE_SETTINGS.with(|s| s.set(settings.clone()));
        let h = GetForegroundWindow();
        watch_pane(h, &settings.read().unwrap().managers);
        if settings
            .read()
            .unwrap()
            .managers
            .identify(&class(h), h)
            .is_some()
            && let Some(tx) = EVENTS.get()
        {
            let _ = tx.send((h as usize, SEQUENCE.load(Ordering::Acquire)));
        }
    }
    std::thread::spawn(move || unsafe {
        use windows::Win32::System::Com::*;
        let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let mut state = Visits::default();
        for (id, sequence) in rx {
            let h = foreground_target(id as HWND);
            #[cfg(test)]
            if !live::test_window(h) {
                continue;
            }
            let snapshot = settings.read().unwrap().clone();
            let started = std::time::Instant::now();
            let current = || {
                ENABLED.load(Ordering::Relaxed)
                    && SEQUENCE.load(Ordering::Acquire) == sequence
                    && Arc::ptr_eq(&snapshot, &settings.read().unwrap())
                    && foreground_target(GetForegroundWindow()) == h
                    && started.elapsed() < Duration::from_millis(1400)
            };
            let sent = state.dispatch(h, &snapshot.managers, current);
            // Finish automatic navigation before exposing manual actions.
            if let Some(ref notify) = notice
                && SEQUENCE.load(Ordering::Acquire) == sequence
            {
                let mut found = None;
                // Pausing automatic navigation must not disable the search companion.
                // Some shell dialogs create their controls after becoming foreground.
                while SEQUENCE.load(Ordering::Acquire) == sequence
                    && class(h) == "#32770"
                    && picker::active() == h
                    && started.elapsed() < Duration::from_millis(1800)
                {
                    if let Some(target) = picker::Picker::detect(h) {
                        found = Some(target);
                        break;
                    }
                    if started.elapsed() > Duration::from_millis(800) {
                        break;
                    }
                    sleep(Duration::from_millis(65));
                }
                if SEQUENCE.load(Ordering::Acquire) == sequence {
                    notify(found);
                }
            }
            if sent
                && current()
                && let Some((_, path)) = state.seen.get(&(h as usize))
            {
                observe_tab(&snapshot.managers, state.manager, path.clone(), sequence);
            }
            #[cfg(test)]
            live::observe(h, state.manager, sent);
        }
        if initialized {
            CoUninitialize();
        }
    });
    unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            null_mut(),
            Some(on_focus),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    }
}

// Out-of-process providers may block even after a transaction timeout.
const COUNT: usize = ADAPTERS.len();
static READING: [AtomicBool; COUNT] = [const { AtomicBool::new(false) }; COUNT];
static TAB_READS: [AtomicBool; COUNT] = [const { AtomicBool::new(false) }; COUNT];
static OBSERVING: [AtomicBool; COUNT] = [const { AtomicBool::new(false) }; COUNT];
fn worker(slot: &'static AtomicBool, shell: bool, f: impl FnOnce() + Send + 'static) {
    if slot.swap(true, Ordering::AcqRel) {
        return;
    }
    if std::thread::Builder::new()
        .name("manager-folders".into())
        .spawn(move || {
            use windows::Win32::System::Com::*;
            unsafe {
                let apartment = if shell {
                    COINIT_APARTMENTTHREADED
                } else {
                    COINIT_MULTITHREADED
                };
                if CoInitializeEx(None, apartment).is_ok() {
                    f();
                    CoUninitialize();
                }
            }
            slot.store(false, Ordering::Release);
        })
        .is_err()
    {
        slot.store(false, Ordering::Release);
    }
}

fn observe_tab(managers: &Managers, id: usize, path: std::path::PathBuf, sequence: u64) {
    let h = id as HWND;
    let Some(i) = managers.identify(&class(h), h) else {
        return;
    };
    let Some(pid) = owner(h) else {
        return;
    };
    if managers.enabled(i) && ADAPTERS[i].inspect_tabs() {
        worker(&OBSERVING[i], false, move || {
            if sequence == SEQUENCE.load(Ordering::Acquire) {
                crate::providers::tab_paths(id as HWND, pid, Some(&path));
            }
        });
    }
}

// Take one Z-order snapshot and query unrelated providers independently.
type Folders = Vec<(String, std::path::PathBuf)>;

#[cfg(test)]
pub fn opened(managers: &Managers) -> Folders {
    opened_progressive(managers, |_| {})
}

pub fn opened_progressive(managers: &Managers, preview: impl FnMut(Folders)) -> Folders {
    let until = std::time::Instant::now() + Duration::from_millis(1200);
    let first = std::time::Instant::now() + Duration::from_millis(24);
    let mut windows: [Vec<_>; COUNT] = std::array::from_fn(|_| vec![]);
    unsafe {
        let mut h = GetTopWindow(null_mut());
        for rank in 0..2048 {
            if h.is_null() {
                break;
            }
            if IsWindowVisible(h) != 0
                && let Some(i) = managers.identify(&class(h), h)
                && managers.enabled(i)
                && let Some(pid) = owner(h)
            {
                windows[i].push((rank, h as usize, pid));
            }
            h = GetWindow(h, GW_HWNDNEXT);
        }
    }
    let (tx, rx) = mpsc::channel();
    let language = crate::i18n::current();
    for (i, group) in windows.into_iter().enumerate() {
        if group.is_empty() {
            continue;
        }
        let managers = *managers;
        let tx = tx.clone();
        worker(&READING[i], i == 0, move || {
            crate::i18n::set(language);
            let mut folders = crate::providers::OpenFolders::default();
            let mut single = std::collections::HashMap::new();
            for &(rank, id, pid) in &group {
                if std::time::Instant::now() >= until {
                    return;
                }
                let h = id as HWND;
                if owner(h) == Some(pid) && managers.identify(&class(h), h) == Some(i) {
                    let rows = folders.read(&managers, &class(h), h);
                    if let [(_, path)] = rows.as_slice()
                        && ADAPTERS[i].inspect_tabs()
                    {
                        single.insert(id, path.clone());
                    }
                    if tx.send((rank, rows)).is_err() {
                        return;
                    }
                }
            }
            if ADAPTERS[i].inspect_tabs() {
                // Slow UI Automation must not lock out fresh primary reads on the next hotkey.
                worker(&TAB_READS[i], false, move || {
                    crate::i18n::set(language);
                    for (rank, id, pid) in group {
                        if std::time::Instant::now() >= until {
                            return;
                        }
                        let h = id as HWND;
                        if owner(h) != Some(pid) || managers.identify(&class(h), h) != Some(i) {
                            continue;
                        }
                        let rows = crate::providers::tab_paths(
                            h,
                            pid,
                            single.get(&id).map(|p| p.as_path()),
                        )
                        .into_iter()
                        .map(|p| (ADAPTERS[i].label().to_owned(), p))
                        .collect();
                        if tx.send((rank, rows)).is_err() {
                            return;
                        }
                    }
                });
            }
        });
    }
    drop(tx);
    collect_folders(rx, first, until, preview)
}

fn collect_folders(
    rx: mpsc::Receiver<(usize, Folders)>,
    first: std::time::Instant,
    until: std::time::Instant,
    mut preview: impl FnMut(Folders),
) -> Folders {
    use std::time::Instant;
    let mut batches = Vec::new();
    let mut output = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut deadline = first;
    loop {
        let done = loop {
            match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(batch) => batches.push(batch),
                Err(mpsc::RecvTimeoutError::Disconnected) => break true,
                Err(mpsc::RecvTimeoutError::Timeout) => break deadline == until,
            }
        };
        // Keep Z-order inside each delivery. Appending later replies preserves
        // both numeric shortcuts and the target under the pointer.
        batches.sort_by_key(|(rank, _)| *rank);
        let old = output.len();
        output.extend(
            batches
                .drain(..)
                .flat_map(|(_, rows)| rows)
                .filter(|(_, path)| seen.insert(path.to_string_lossy().to_lowercase())),
        );
        if done {
            return output;
        }
        if deadline == first || output.len() > old {
            preview(output.clone());
        }
        deadline = (Instant::now() + Duration::from_millis(40)).min(until);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progressive_folders_preserve_numbers_when_a_slow_tab_replies() {
        let (tx, rx) = mpsc::channel();
        let folder = |name: &str| ("Test".to_string(), std::path::PathBuf::from(name));
        tx.send((4, vec![folder("D:/second")])).unwrap();
        tx.send((3, vec![folder("D:/first")])).unwrap();
        let mut slow = Some(tx);
        let start = std::time::Instant::now();
        let all = collect_folders(rx, start, start + Duration::from_secs(1), |first| {
            assert_eq!(first, vec![folder("D:/first"), folder("D:/second")]);
            slow.take()
                .unwrap()
                .send((1, vec![folder("D:/FIRST"), folder("D:/late")]))
                .unwrap();
        });
        assert_eq!(
            all,
            vec![folder("D:/first"), folder("D:/second"), folder("D:/late")]
        );
    }

    #[test]
    fn settling_prefers_latest_and_cancels_stale_reads() {
        let old = std::path::Path::new(r"D:\one");
        let new = old.join("nested");
        let mut samples = [
            Some(old.to_owned()),
            Some(old.to_owned()),
            None,
            Some(new.clone()),
            Some(new.clone()),
        ]
        .into_iter();
        assert_eq!(
            settled_folder(Some(old), || samples.next().flatten(), || true, |_| {}),
            Some(new.clone())
        );
        let mut samples = [None, Some(old.to_owned()), Some(old.to_owned())].into_iter();
        assert_eq!(
            settled_folder(Some(&new), || samples.next().flatten(), || true, |_| {}),
            Some(old.to_owned())
        );
        let active = std::cell::Cell::new(true);
        assert_eq!(
            settled_folder(
                None,
                || {
                    active.set(false);
                    Some(new.clone())
                },
                || active.get(),
                |_| {}
            ),
            None
        );
        assert!(settled_folder(None, || None, || true, |_| {}).is_none());
    }
    #[test]
    fn first_open_and_return() {
        let mut v = Visits::default();
        let first = std::path::Path::new(r"D:\one");
        let second = std::path::Path::new(r"D:\two");
        assert!(v.should_jump(1, first));
        v.seen.insert(1, (v.visits, first.into()));
        assert!(!v.should_jump(1, first));
        assert!(v.should_jump(1, second));
        v.visit(9);
        assert!(v.should_jump(1, first));
        assert!(v.should_jump(2, first));
        v.seen.insert(2, (v.visits, first.into()));
        assert!(!v.should_jump(2, first));
    }
}
