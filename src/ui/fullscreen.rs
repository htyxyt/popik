//! Give the wake shortcut back to a fullscreen application. Observe only
//! foreground switches and geometry events on the active window's own thread.
use super::*;
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};

pub(super) const CHECK: u32 = WM_APP + 17;
thread_local! {
    static POPUP: std::cell::Cell<HWND> = const { std::cell::Cell::new(null_mut()) };
}

#[derive(Default)]
pub(super) struct Watch {
    focus: HWINEVENTHOOK,
    geometry: HWINEVENTHOOK,
    window: HWND,
    pub(super) suspended: bool,
}

// Out-of-context callbacks run on our message loop. Defer all state access
// to the host so reentrant accessibility events never borrow the UI.
unsafe extern "system" fn changed(
    _: HWINEVENTHOOK,
    event: u32,
    w: HWND,
    object: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND || (object == 0 && w == GetForegroundWindow()) {
        let h = POPUP.get();
        if !h.is_null() {
            PostMessageW(h, CHECK, 0, 0);
        }
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        // Both hooks are installed and destroyed on the popup thread.
        unsafe {
            for hook in [self.focus, self.geometry] {
                if !hook.is_null() {
                    UnhookWinEvent(hook);
                }
            }
        }
    }
}

fn covers(client: RECT, monitor: RECT) -> bool {
    client.left <= monitor.left
        && client.top <= monitor.top
        && client.right >= monitor.right
        && client.bottom >= monitor.bottom
}

pub(super) unsafe fn active(w: HWND) -> bool {
    if w.is_null()
        || IsWindowVisible(w) == 0
        || IsIconic(w) != 0
        || crate::providers::owner(w) == Some(std::process::id())
        || matches!(
            crate::providers::class(w).as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        )
    {
        return false;
    }
    // Use the client area: a maximized window's invisible resize border can
    // extend past the monitor even though the caption and taskbar are visible.
    let mut client = RECT::default();
    let mut origin = POINT::default();
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetClientRect(w, &mut client) == 0
        || ClientToScreen(w, &mut origin) == 0
        || GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut monitor) == 0
    {
        return false;
    }
    OffsetRect(&mut client, origin.x, origin.y);
    covers(client, monitor.rcMonitor)
}

pub(super) unsafe fn blocked() -> bool {
    !ui(|u| u.shared.read().unwrap().allow_fullscreen) && active(GetForegroundWindow())
}

pub(super) unsafe fn start(h: HWND) {
    POPUP.set(h);
    let hook = SetWinEventHook(
        EVENT_SYSTEM_FOREGROUND,
        EVENT_SYSTEM_FOREGROUND,
        null_mut(),
        Some(changed),
        0,
        0,
        WINEVENT_OUTOFCONTEXT,
    );
    ui(|u| u.fullscreen.focus = hook);
    sync(h);
}
pub(super) unsafe fn sync(h: HWND) {
    let w = if ui(|u| u.shared.read().unwrap().allow_fullscreen) {
        null_mut()
    } else {
        GetForegroundWindow()
    };
    if ui(|u| u.fullscreen.focus.is_null()) {
        return;
    }
    if ui(|u| u.fullscreen.window != w) {
        let old = ui(|u| std::mem::take(&mut u.fullscreen.geometry));
        if !old.is_null() {
            UnhookWinEvent(old);
        }
        let mut pid = 0;
        let tid = if w.is_null() {
            0
        } else {
            GetWindowThreadProcessId(w, &mut pid)
        };
        let hook = if tid != 0 && pid != 0 && pid != std::process::id() {
            SetWinEventHook(
                EVENT_OBJECT_LOCATIONCHANGE,
                EVENT_OBJECT_LOCATIONCHANGE,
                null_mut(),
                Some(changed),
                pid,
                tid,
                WINEVENT_OUTOFCONTEXT,
            )
        } else {
            null_mut()
        };
        ui(|u| {
            u.fullscreen.geometry = hook;
            u.fullscreen.window = w;
        });
    }
    let (id, suspended) = ui(|u| (u.hotkey_id, u.fullscreen.suspended));
    if active(w) {
        if id != 0 && !suspended && UnregisterHotKey(h, id) != 0 {
            ui(|u| u.fullscreen.suspended = true);
        }
    } else if suspended && register(h, id, binding(keys::WAKE)) {
        ui(|u| u.fullscreen.suspended = false);
    }
}

#[test]
fn full_client_on_a_secondary_monitor() {
    let m = RECT {
        left: -1920,
        top: -100,
        right: 0,
        bottom: 980,
    };
    assert!(covers(m, m));
    assert!(!covers(RECT { top: -70, ..m }, m));
    assert!(!covers(RECT { bottom: 940, ..m }, m));
}
