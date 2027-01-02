use super::*;
use crate::jump::picker::{self, Picker};

pub(super) const CHECK: u32 = WM_APP + 7;
pub(super) const FINISHED: u32 = WM_APP + 8;
pub(super) const TIMER: usize = 75;
pub(super) struct Dock {
    pub picker: Picker,
    pub(super) previous: Query,
    resume: Option<(FileWindow, [i32; 4])>,
    bounds: [i32; 4],
    pub(super) escape_down: bool,
    pub pending: bool,
    pub failed: bool,
}

fn bounds(h: HWND) -> Option<[i32; 4]> {
    let mut r = RECT::default();
    // The foreign window can disappear between any two events.
    (unsafe { GetWindowRect(h, &mut r) } != 0 && r.right > r.left && r.bottom > r.top)
        .then_some([r.left, r.top, r.right, r.bottom])
}

// All dimensions here are physical pixels in the UI thread's coordinate system.
// Keep a compact table when only part of the normal list width is available.
fn geometry(
    host: [i32; 4],
    work: RECT,
    mode: Mode,
    input: SearchInput,
    hits: usize,
) -> (Layout, i32, i32) {
    let [left, top, right, bottom] = host;
    let gap = px(4);
    let max_w = work.right - work.left - 2;
    let max_h = work.bottom - work.top - 2;
    let side = mode == Mode::Files;
    let left_space = left - work.left - gap;
    let right_space = work.right - right - gap;
    // If neither edge has space, overlap the navigation tree on the left,
    // keeping the dialog's Open/Cancel buttons on the right accessible.
    let on_left = right_space < px(380) && (left_space > right_space || left_space < px(380));
    let (width, height) = if side {
        let room = if on_left { left_space } else { right_space };
        (
            (room - 2).clamp(px(380), px(720)),
            (bottom - top - 2).max(px(240)),
        )
    } else {
        let room = work.bottom - bottom - gap - 2;
        (
            (right - left - 2).max(px(380)),
            room.max(px(HEAD + FOOT + ITEM)),
        )
    };
    let available = (scale::fit(width.min(max_w)), scale::fit(height.min(max_h)));
    let mut l = Layout::measure(mode, input, hits, false, available, available);
    if !side {
        l.width = available.0;
    }
    let (w, h) = (px(l.width) + 2, px(l.height) + 2);
    let x = if !side {
        left
    } else if on_left {
        left - gap - w
    } else {
        right + gap
    };
    let y = if side {
        top
    } else if bottom + gap + h <= work.bottom {
        bottom + gap
    } else {
        // A maximized or low dialog leaves no external bottom margin.
        // Move above the filename and confirmation area rather than covering it.
        bottom - px(100) - h
    };
    (
        l,
        x.min(work.right - w).max(work.left),
        y.min(work.bottom - h).max(work.top),
    )
}

pub(super) unsafe fn place_attached(h: HWND, p: Picker) {
    let Some(host) = bounds(p.hwnd()) else { return };
    let mut mi = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let monitor = MonitorFromWindow(p.hwnd(), MONITOR_DEFAULTTONEAREST);
    if GetMonitorInfoW(monitor, &mut mi) == 0 {
        return;
    }
    scale::apply(scale::target(h, monitor, mi.rcWork));
    let (l, x, y, edit) = ui(|u| {
        let (l, x, y) = geometry(host, mi.rcWork, u.mode, u.search_input(), u.hits.len());
        u.layout = l;
        u.scroll(u.offset);
        u.dock.as_mut().unwrap().bounds = host;
        (l, x, y, u.edit)
    });
    SetWindowPos(
        h,
        HWND_TOPMOST,
        x,
        y,
        px(l.width) + 2,
        px(l.height) + 2,
        SWP_NOACTIVATE,
    );
    scale::controls();
    ShowWindow(edit, SW_SHOWNOACTIVATE);
    InvalidateRect(h, null_mut(), 0);
}

pub(super) unsafe fn detach(h: HWND) {
    if let Some(d) = ui(|u| u.dock.take()) {
        manual::detached(h, d.picker);
        KillTimer(h, TIMER);
        hide(h);
        let edit = ui(|u| {
            u.mode = u.shared.read().unwrap().mode;
            u.query = d.previous;
            if let Some((policy, _)) = d.resume {
                u.file_window = policy;
                u.quick_pinned = u.mode == Mode::Quick;
            } else {
                u.query.term.clear();
            }
            u.issue();
            u.edit
        });
        if let Some((_, [x, y, _, _])) = d.resume {
            let text = ui(|u| wide(&u.query.term));
            SetWindowTextW(edit, text.as_ptr());
            SetWindowPos(
                h,
                ui(|u| u.z_order()),
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE,
            );
            place(h, false);
            ShowWindow(h, SW_SHOWNOACTIVATE);
        } else {
            SetWindowTextW(edit, w!(""));
        }
    }
}

// A foreground notification starts tracking. Poll only the associated HWND
// while the picker is visible, never enumerate all windows on an idle timer.
pub(super) unsafe fn sync(h: HWND, discovered: Option<Picker>) {
    if ui(|u| u.preferences.is_some() || u.picking) {
        return;
    }
    let active = picker::active();
    if let Some((p, old)) = ui(|u| u.dock.as_ref().map(|d| (d.picker, d.bounds))) {
        if (active == h || active == p.hwnd()) && p.valid() {
            if bounds(p.hwnd()) != Some(old) {
                place_attached(h, p);
            }
            return;
        }
        detach(h);
    }
    let Some(p) = discovered else {
        return;
    };
    if active != p.hwnd() || active == h {
        return;
    }
    let config = ui(|u| u.shared.read().unwrap().companion.clone());
    if !config.enabled {
        return;
    }
    if picker::active() != active || !p.valid() {
        return;
    }
    let resume = if IsWindowVisible(h) != 0 && ui(|u| u.keep_open()) {
        bounds(h).map(|rect| (ui(|u| u.file_window), rect))
    } else {
        None
    };
    let edit = ui(|u| {
        u.mode = config.mode;
        u.nearby = None;
        let previous = std::mem::take(&mut u.query);
        u.dock = Some(Dock {
            picker: p,
            previous,
            resume,
            bounds: [0; 4],
            escape_down: false,
            pending: false,
            failed: false,
        });
        u.issue();
        u.edit
    });
    SetWindowTextW(edit, w!(""));
    probe_folder(h, p.hwnd(), Some(p));
    place_attached(h, p);
    ShowWindow(h, SW_SHOWNOACTIVATE);
    SetTimer(h, TIMER, 40, None);
}

// Finish the entire keystroke here. If the picker closes on key-down,
// its owner can receive the release or auto-repeat and handle Escape too.
pub(super) unsafe fn release_escape(h: HWND) -> bool {
    let Some(p) = ui(|u| {
        let dock = u.dock.as_mut()?;
        std::mem::take(&mut dock.escape_down).then_some(dock.picker)
    }) else {
        return false;
    };
    if !p.valid() {
        detach(h);
    } else if picker::active() == h {
        // Let the modal dialog restore its own owner on cancellation.
        SetForegroundWindow(p.hwnd());
        if p.valid() {
            PostMessageW(p.hwnd(), WM_COMMAND, IDCANCEL as usize, 0);
        }
    }
    true
}

pub(super) unsafe fn return_to_picker(h: HWND) {
    let (edit, p) = ui(|u| (u.edit, u.dock.as_ref().unwrap().picker));
    SetWindowTextW(edit, w!(""));
    if p.valid() {
        SetForegroundWindow(p.hwnd());
    } else {
        detach(h);
    }
}

pub(super) unsafe fn act(h: HWND, hit: &search::Hit, parent: bool) {
    let Some(p) = ui(|u| u.dock.as_ref().filter(|d| !d.pending).map(|d| d.picker)) else {
        return;
    };
    let file = hit.size().is_some();
    let submit = !parent && file && p.can_open();
    let mut path = hit.path();
    if parent || (file && !submit) {
        path.pop();
    }
    if !p.valid() || picker::active() != h {
        sync(h, None);
        return;
    }
    ui(|u| {
        let d = u.dock.as_mut().unwrap();
        d.pending = true;
        d.failed = false;
    });
    apply(h, p, path, submit);
}
pub(super) unsafe fn apply(h: HWND, p: Picker, path: std::path::PathBuf, submit: bool) {
    SetForegroundWindow(p.hwnd());
    #[cfg(test)]
    picker::TEST_FRONT.with(|f| f.set(Some(p.hwnd() as usize)));
    #[cfg(test)]
    let desktop = windows_sys::Win32::System::StationsAndDesktops::GetThreadDesktop(
        windows_sys::Win32::System::Threading::GetCurrentThreadId(),
    ) as usize;
    let popup = h as usize;
    let search_tx = ui(|u| u.search.tx.clone());
    // File checks and cross-process messages must never block painting. Don't
    // retarget a different picker or retry if focus is lost during the action.
    std::thread::spawn(move || {
        #[cfg(test)]
        {
            use windows_sys::Win32::System::StationsAndDesktops::*;
            assert_ne!(SetThreadDesktop(desktop as HDESK), 0);
            let mut pid = 0;
            GetWindowThreadProcessId(p.hwnd(), &mut pid);
            assert_ne!(pid, 0);
            assert_eq!(pid, super::gui_tests::HOST_PID.load(Ordering::SeqCst));
            picker::TEST_FRONT.with(|f| f.set(Some(p.hwnd() as usize)));
        }
        let start = std::time::Instant::now();
        // Foreground changes between input queues can complete asynchronously.
        for _ in 0..12 {
            let active = picker::active();
            if active != popup as HWND {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let current = || {
            picker::active() == p.hwnd() && start.elapsed() < std::time::Duration::from_millis(1500)
        };
        let success = p.apply(&path, submit, current);
        if !success {
            search::probe_missing(search_tx, path);
        }
        PostMessageW(popup as HWND, FINISHED, p.hwnd() as usize, success as isize);
    });
}

pub(super) unsafe fn finish(h: HWND, id: usize, success: bool) {
    let edit = ui(|u| {
        let d = u.dock.as_mut()?;
        if d.picker.hwnd() as usize != id || !d.pending {
            return None;
        }
        d.pending = false;
        d.failed = !success;
        Some(u.edit)
    });
    if let Some(edit) = edit {
        if success && picker::active() != h {
            SetWindowTextW(edit, w!(""));
        }
        sync(h, None);
        if success && let Some(p) = ui(|u| u.dock.as_ref().map(|d| d.picker)) {
            probe_folder(h, p.hwnd(), Some(p));
        }
        InvalidateRect(h, null_mut(), 0);
    }
}

#[cfg(test)]
#[test]
pub(super) fn fits_work_area_and_keeps_buttons_clear() {
    let work = RECT {
        left: px(-1600),
        top: 0,
        right: 0,
        bottom: px(900),
    };
    let host = [px(-1500), px(60), px(-720), px(540)];
    let (bar, x, y) = geometry(host, work, Mode::Quick, SearchInput::Empty, 0);
    assert_eq!(bar.height, HEAD);
    assert_eq!(x, host[0]);
    assert!(y > host[3]);
    let (list, x, y) = geometry(host, work, Mode::Files, SearchInput::Empty, 0);
    assert!(x >= host[2] && x + px(list.width) + 2 <= work.right + 1 && y == host[1]);
    let right = [px(-760), px(360), px(-20), px(895)];
    let (list, x, _) = geometry(right, work, Mode::Files, SearchInput::WithCategories, 80);
    assert!(x + px(list.width) < right[0] && x >= work.left);
    let (bar, _, y) = geometry(right, work, Mode::Quick, SearchInput::WithCategories, 80);
    assert!(y + px(bar.height) + 2 <= right[3] - px(90));
    let max = [work.left, work.top, work.right, work.bottom];
    let (list, x, _) = geometry(max, work, Mode::Files, SearchInput::Empty, 0);
    assert_eq!(x, work.left);
    assert!(list.cols()[1].2 > list.cols()[1].1 && list.cols()[2].2 == list.cols()[2].1);
}
