//! Read a single visible address combo without activating its window.
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};
struct Probe {
    pid: u32,
    class: &'static str,
    until: Instant,
    found: Option<PathBuf>,
    incomplete: bool,
}
impl Probe {
    fn consider(&mut self, text: &str) {
        if let Some(path) = super::local_path(text) {
            if self.found.as_ref().is_some_and(|p| *p != path) {
                self.incomplete = true;
            }
            self.found = Some(path);
        }
    }
}
unsafe extern "system" fn visit(child: HWND, data: isize) -> i32 {
    // Synchronous EnumChildWindows holds the stack probe alive until return.
    let probe = &mut *(data as *mut Probe);
    let remaining = probe
        .until
        .saturating_duration_since(Instant::now())
        .as_millis();
    if remaining == 0 {
        probe.incomplete = true;
        return 0;
    }
    let mut name = [0u16; 32];
    let n = GetClassNameW(child, name.as_mut_ptr(), 32);
    if (probe.class == "Edit"
        && (GetDlgCtrlID(child) != 100 || super::class(GetParent(child)) != "ComboBox"))
        || n <= 0
        || !name[..n as usize]
            .iter()
            .copied()
            .eq(probe.class.encode_utf16())
        || IsWindowVisible(child) == 0
        || super::owner(child) != Some(probe.pid)
    {
        return 1;
    }
    // WM_GETTEXT is marshalled by Windows. Reject a truncated or timed-out response.
    let mut buf = vec![0u16; 32768];
    let mut len = 0;
    if SendMessageTimeoutW(
        child,
        WM_GETTEXT,
        buf.len(),
        buf.as_mut_ptr() as isize,
        SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
        remaining.min(120) as u32,
        &mut len,
    ) == 0
        || len >= buf.len() - 1
        || super::owner(child) != Some(probe.pid)
    {
        probe.incomplete = true;
        return 0;
    }
    if let Ok(text) = String::from_utf16(&buf[..len]) {
        probe.consider(&text);
    }
    i32::from(!probe.incomplete)
}
pub(super) fn read(window: HWND) -> Option<PathBuf> {
    read_control(window, "ComboBox")
}
pub(super) fn explorerpp(window: HWND) -> Option<PathBuf> {
    read_control(window, "ComboBoxEx32")
}
pub(super) fn opus(window: HWND) -> Option<PathBuf> {
    let container = active_container(window, |child, _| {
        super::class(child) == "dopus.filedisplaycontainer"
    })?;
    super::local_path(&super::window_text(container)?)
}
pub(super) fn qdir(window: HWND) -> Option<PathBuf> {
    // A Q-Dir pane is a dialog directly inside one of the splitters.
    // Resolve only that dialog, never another pane if the focused one is virtual.
    let pane = active_container(window, |child, parent| {
        super::class(parent) == "WTL_XSplitterWindow" && super::class(child) == "#32770"
    })?;
    let path = read_control(pane, "ComboBoxEx32").or_else(|| read_control(pane, "Edit"))?;
    (active_container(window, |h, _| h == pane) == Some(pane)).then_some(path)
}
// Some managers clear hwndFocus when they lose the foreground. Remember only
// the focused child, never a directory. Validate the HWND chain again at read time.
static PANES: std::sync::Mutex<Vec<(usize, u32, usize)>> = std::sync::Mutex::new(Vec::new());
pub(crate) fn remember(window: HWND, focus: HWND) {
    let Some(pid) = super::owner(window) else {
        return;
    };
    let mut panes = PANES.lock().unwrap();
    panes.retain(|(root, _, _)| *root != window as usize);
    if unsafe { IsChild(window, focus) } != 0 && super::owner(focus) == Some(pid) {
        if panes.len() >= 16 {
            panes.remove(0);
        }
        panes.push((window as usize, pid, focus as usize));
    }
}
fn active_container(window: HWND, test: impl Fn(HWND, HWND) -> bool) -> Option<HWND> {
    unsafe {
        let thread = GetWindowThreadProcessId(window, std::ptr::null_mut());
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as _,
            ..Default::default()
        };
        if thread == 0 {
            return None;
        }
        let mut child = if GetGUIThreadInfo(thread, &mut info) != 0 {
            info.hwndFocus
        } else {
            std::ptr::null_mut()
        };
        if child.is_null() || child == window || GetAncestor(child, GA_ROOT) != window {
            if GetForegroundWindow() == window {
                return None;
            }
            let pid = super::owner(window)?;
            child = PANES
                .lock()
                .unwrap()
                .iter()
                .find(|(h, p, _)| *h == window as usize && *p == pid)?
                .2 as HWND;
        }
        if IsChild(window, child) == 0
            || IsWindowVisible(child) == 0
            || super::owner(child) != super::owner(window)
        {
            return None;
        }
        for _ in 0..20 {
            let parent = GetParent(child);
            if parent.is_null() {
                break;
            }
            if test(child, parent) {
                return Some(child);
            }
            if parent == window {
                break;
            }
            child = parent;
        }
    }
    None
}
fn read_control(window: HWND, class: &'static str) -> Option<PathBuf> {
    let mut probe = Probe {
        class,
        pid: super::owner(window)?,
        until: Instant::now() + Duration::from_millis(320),
        found: None,
        incomplete: false,
    };
    // Only inspect descendants of this exact top-level manager window.
    unsafe {
        EnumChildWindows(window, Some(visit), (&raw mut probe) as isize);
    }
    if probe.incomplete { None } else { probe.found }
}

#[test]
fn reject_ambiguous_paths() {
    let mut p = Probe {
        pid: 1,
        class: "ComboBox",
        until: Instant::now(),
        found: None,
        incomplete: false,
    };
    for text in [
        "This PC",
        r"\\server\share",
        "C:relative",
        r"D:\one",
        r"D:\one",
    ] {
        p.consider(text);
    }
    assert_eq!(p.found, Some(r"D:\one".into()));
    assert!(!p.incomplete);
    p.consider(r"D:\two");
    assert!(p.incomplete);
}

#[test]
fn real_combo_controls_ignore_hidden_and_reject_conflicts() {
    use std::ptr::null_mut;
    use windows_sys::core::w;
    // Tiny offscreen, non-activating tool window. All controls belong to this thread.
    unsafe {
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("Static"),
            null_mut(),
            WS_POPUP | WS_VISIBLE,
            -32000,
            -32000,
            1,
            1,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        );
        assert!(!h.is_null());
        let combo = |text, visible| {
            let child = CreateWindowExW(
                0,
                w!("ComboBox"),
                null_mut(),
                WS_CHILD | CBS_DROPDOWN as u32 | visible,
                0,
                0,
                1,
                1,
                h,
                null_mut(),
                null_mut(),
                null_mut(),
            );
            assert!(!child.is_null());
            SetWindowTextW(child, text);
            child
        };
        let hidden = combo(w!("C:\\old"), 0);
        combo(w!("D:\\folder"), WS_VISIBLE);
        let current = read(h);
        ShowWindow(hidden, SW_SHOWNOACTIVATE);
        let conflict = read(h);
        DestroyWindow(h);
        assert_eq!(current, Some(r"D:\folder".into()));
        assert!(conflict.is_none());
    }
}
