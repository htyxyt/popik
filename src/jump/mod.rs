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
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::sleep,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::*,
    UI::{Accessibility::*, WindowsAndMessaging::*},
};

use crate::providers::class;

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
static EVENTS: OnceLock<mpsc::Sender<usize>> = OnceLock::new();

thread_local! {
    static PANE_SETTINGS: std::cell::OnceCell<Shared>=const{std::cell::OnceCell::new()};
    static PANE_HOOK: std::cell::Cell<(usize,usize)>=const{std::cell::Cell::new((0,0))};
}
unsafe extern "system" fn pane_focus(
    _: HWINEVENTHOOK,
    _: u32,
    h: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    let (root, _) = PANE_HOOK.get();
    if root != 0 && !h.is_null() && GetAncestor(h, GA_ROOT) == root as HWND {
        crate::providers::remember(root as HWND, h);
    }
}
pub(crate) unsafe fn stop_pane_hook() {
    let (_, hook) = PANE_HOOK.replace((0, 0));
    if hook != 0 {
        UnhookWinEvent(hook as HWINEVENTHOOK);
    }
}
unsafe fn watch_pane(window: HWND, managers: &Managers) {
    stop_pane_hook();
    let c = class(window);
    if !managers.tracks_focus(window, &c) {
        return;
    }
    let mut pid = 0;
    let tid = GetWindowThreadProcessId(window, &mut pid);
    if tid == 0 || pid == 0 {
        return;
    }
    let hook = SetWinEventHook(
        EVENT_OBJECT_FOCUS,
        EVENT_OBJECT_FOCUS,
        null_mut(),
        Some(pane_focus),
        pid,
        tid,
        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
    );
    PANE_HOOK.set((window as usize, hook as usize));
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
        let _ = tx.send(h as usize);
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
        let expected_pid = self.manager_pid;
        self.dispatch_using(h, managers, current, |id| {
            if id != 0 && crate::providers::owner(id as HWND) != expected_pid {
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
        read: impl FnOnce(usize) -> Option<std::path::PathBuf>,
    ) -> bool {
        // Only retain visible pickers. HWNDs can be reused after their windows close.
        self.seen
            .retain(|key, _| unsafe { IsWindowVisible(*key as HWND) != 0 });
        let name = class(h);
        if managers.identify(&name, h).is_some() {
            self.visit(h as usize);
            return false;
        }
        if name != "#32770" || !current() {
            return false;
        }
        for delay in [16, 32, 50, 65, 65, 65, 65, 65, 65, 65] {
            sleep(Duration::from_millis(delay));
            if !current() {
                return false;
            }
            if let Some(band) = dialog::address(h) {
                let id = h as usize;
                // A tab switch need not produce a new top-level foreground event.
                // Re-read on picker activation, without polling or taking focus
                // from the manager while the user is choosing a tab.
                if self
                    .seen
                    .get(&id)
                    .is_some_and(|(visit, _)| *visit == self.visits)
                    && (self.manager == 0 || class(self.manager as HWND) != "ArkeWindow")
                {
                    return false;
                }
                let Some(path) = read(self.manager) else {
                    return false;
                };
                if !self.should_jump(id, &path) || !dialog::navigate(h, band, &path, current) {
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

pub fn listen(
    settings: Shared,
    notice: Option<Box<dyn Fn(Option<picker::Picker>) + Send>>,
) -> HWINEVENTHOOK {
    let (tx, rx) = mpsc::channel();
    let _ = EVENTS.set(tx);
    unsafe {
        let _ = PANE_SETTINGS.with(|s| s.set(settings.clone()));
        watch_pane(GetForegroundWindow(), &settings.read().unwrap().managers);
    }
    std::thread::spawn(move || unsafe {
        use windows::Win32::System::Com::*;
        let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let mut state = Visits::default();
        for id in rx {
            let h = foreground_target(id as HWND);
            #[cfg(test)]
            if !live::test_window(h) {
                continue;
            }
            let snapshot = settings.read().unwrap().clone();
            let started = std::time::Instant::now();
            let current = || {
                ENABLED.load(Ordering::Relaxed)
                    && Arc::ptr_eq(&snapshot, &settings.read().unwrap())
                    && foreground_target(GetForegroundWindow()) == h
                    && started.elapsed() < Duration::from_millis(1400)
            };
            let sent = state.dispatch(h, &snapshot.managers, current);
            // Finish automatic navigation before exposing manual actions.
            if let Some(ref notify) = notice {
                let mut found = None;
                // Pausing automatic navigation must not disable the search companion.
                // Some shell dialogs create their controls after becoming foreground.
                while class(h) == "#32770"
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
                notify(found);
            }
            #[cfg(test)]
            live::observe(h, state.manager, sent);
            #[cfg(not(test))]
            let _ = sent;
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

// Collect selectable folders for visible manager windows in Z order.
// Called only for an explicit Ctrl+G on a worker with its own COM apartment.
pub fn opened(managers: &Managers) -> Vec<(String, std::path::PathBuf)> {
    let mut out = Vec::new();
    let mut folders = crate::providers::OpenFolders::default();
    let mut seen = std::collections::HashSet::new();
    // Only borrow top-level HWNDs. OpenFolders rechecks window ownership.
    unsafe {
        use windows::Win32::System::Com::*;
        let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let mut h = GetTopWindow(null_mut());
        let start = std::time::Instant::now();
        for _ in 0..2048 {
            if h.is_null() || start.elapsed() > Duration::from_millis(1300) {
                break;
            }
            if IsWindowVisible(h) != 0 {
                let c = class(h);
                for (label, p) in folders.read(managers, &c, h) {
                    if seen.insert(p.to_string_lossy().to_lowercase()) {
                        out.push((label, p));
                    }
                }
            }
            h = GetWindow(h, GW_HWNDNEXT);
        }
        if initialized {
            CoUninitialize();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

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
