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
fn pane(window: HWND, focus: HWND) -> Option<HWND> {
    let mut child = focus;
    unsafe {
        if IsChild(window, child) == 0 || super::owner(window) != super::owner(child) {
            return None;
        }
        for _ in 0..20 {
            let parent = GetParent(child);
            if parent.is_null() {
                break;
            }
            let class = super::class(child);
            if class == "dopus.filedisplaycontainer"
                || (class == "#32770" && super::class(parent) == "WTL_XSplitterWindow")
            {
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

// A tab switch may destroy the file view or move focus to the tab strip.
// Keep the stable pane instead of the leaf control. Ignore unrelated focus.
static PANES: std::sync::Mutex<Vec<(usize, u32, usize)>> = std::sync::Mutex::new(Vec::new());
pub(crate) fn remember(window: HWND, focus: HWND) {
    let (Some(pid), Some(container)) = (super::owner(window), pane(window, focus)) else {
        return;
    };
    let mut panes = PANES.lock().unwrap();
    panes.retain(|(root, _, _)| *root != window as usize);
    if panes.len() >= 16 {
        panes.remove(0);
    }
    panes.push((window as usize, pid, container as usize));
}

fn containers(window: HWND, opus: bool) -> Vec<HWND> {
    let pid = super::owner(window);
    crate::jump::dialog::children(window)
        .into_iter()
        .filter(|&c| unsafe {
            let class = super::class(c);
            let matched = if opus {
                class == "dopus.filedisplaycontainer"
            } else {
                class == "#32770" && super::class(GetParent(c)) == "WTL_XSplitterWindow"
            };
            matched && IsWindowVisible(c) != 0 && pid.is_some() && super::owner(c) == pid
        })
        .collect()
}
fn active_container(window: HWND, opus: bool) -> Option<HWND> {
    let pid = super::owner(window)?;
    let choices = containers(window, opus);
    if let [single] = choices.as_slice() {
        return Some(*single);
    }
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as _,
        ..Default::default()
    };
    unsafe {
        let tid = GetWindowThreadProcessId(window, std::ptr::null_mut());
        if tid != 0
            && GetGUIThreadInfo(tid, &mut info) != 0
            && let Some(current) = pane(window, info.hwndFocus).filter(|c| choices.contains(c))
        {
            return Some(current);
        }
    }
    PANES
        .lock()
        .unwrap()
        .iter()
        .find(|(h, p, _)| *h == window as usize && *p == pid)
        .map(|(_, _, c)| *c as HWND)
        .filter(|c| choices.contains(c))
}

fn pane_path(container: HWND, opus: bool) -> Option<PathBuf> {
    if opus {
        super::local_path(&super::window_text(container)?)
    } else {
        read_control(container, "ComboBoxEx32").or_else(|| read_control(container, "Edit"))
    }
}
pub(super) fn choices(window: HWND, opus: bool) -> Vec<PathBuf> {
    containers(window, opus)
        .into_iter()
        .filter_map(|p| pane_path(p, opus))
        .collect()
}
pub(super) fn opus(window: HWND) -> Option<PathBuf> {
    pane_path(active_container(window, true)?, true)
}
pub(super) fn qdir(window: HWND) -> Option<PathBuf> {
    pane_path(active_container(window, false)?, false)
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
fn opus_initial_and_recreated_file_views() {
    use std::ptr::null_mut;
    use windows_sys::{Win32::System::LibraryLoader::GetModuleHandleW, core::w};
    unsafe {
        let instance = GetModuleHandleW(null_mut());
        let kind = w!("dopus.filedisplaycontainer");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(DefWindowProcW),
            lpszClassName: kind,
            hInstance: instance,
            ..Default::default()
        });
        let root = CreateWindowExW(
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
            instance,
            null_mut(),
        );
        let child = |parent, kind, text| {
            CreateWindowExW(
                0,
                kind,
                text,
                WS_CHILD | WS_VISIBLE,
                0,
                0,
                1,
                1,
                parent,
                null_mut(),
                instance,
                null_mut(),
            )
        };
        let left = child(root, kind, w!("C:\\one"));
        let first = opus(root);
        let right = child(root, kind, w!("D:\\two"));
        let ambiguous = opus(root);
        let both = choices(root, true);
        let view = child(right, w!("Static"), null_mut());
        remember(root, view);
        DestroyWindow(view);
        let toolbar = child(root, w!("Static"), null_mut());
        remember(root, toolbar);
        SetWindowTextW(right, w!("D:\\two\\child"));
        let moved = opus(root);
        remember(root, left);
        let back = opus(root);
        DestroyWindow(root);
        UnregisterClassW(kind, instance);
        assert_eq!(first, Some(r"C:\one".into()));
        assert_eq!(ambiguous, None);
        assert_eq!(both.len(), 2);
        assert_eq!(moved, Some(r"D:\two\child".into()));
        assert_eq!(back, first);
    }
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
