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
    if n <= 0
        || !name[..n as usize]
            .iter()
            .copied()
            .eq(probe.class.encode_utf16())
        || IsWindowVisible(child) == 0
        || super::owner(child) != Some(probe.pid)
        || (probe.class == "Edit"
            && (GetDlgCtrlID(child) != 100 || super::class(GetParent(child)) != "ComboBox"))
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

pub(crate) fn capture_focus(window: HWND) {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as _,
        ..Default::default()
    };
    unsafe {
        let tid = GetWindowThreadProcessId(window, std::ptr::null_mut());
        if tid != 0 && GetGUIThreadInfo(tid, &mut info) != 0 {
            remember(window, info.hwndFocus);
        }
    }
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
    capture_focus(window);
    PANES
        .lock()
        .unwrap()
        .iter()
        .find(|(h, p, _)| *h == window as usize && *p == pid)
        .map(|(_, _, c)| *c as HWND)
        .filter(|c| choices.contains(c))
}

// Opus can show the localized Shell name for the Users directory even
// in an otherwise absolute path. Resolve just that exact path component.
fn profile_names() -> Option<(PathBuf, PathBuf)> {
    use windows::Win32::{System::Com::CoTaskMemFree, UI::Shell::*};
    // The worker has initialized COM. Both display strings belong to the
    // caller, and must be freed even if a conversion fails.
    unsafe {
        let item: IShellItem =
            SHGetKnownFolderItem(&FOLDERID_UserProfiles, KF_FLAG_DONT_VERIFY, None).ok()?;
        let name = |kind| {
            let p = item.GetDisplayName(kind).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0.cast()));
            s
        };
        let actual = super::local_path(&name(SIGDN_FILESYSPATH)?)?;
        let label = name(SIGDN_NORMALDISPLAY)?;
        if label.is_empty() || label.contains(['\\', '/', ':']) {
            return None;
        }
        Some((actual.with_file_name(label), actual))
    }
}

fn opus_path(text: &str) -> Option<PathBuf> {
    let path = super::local_path(text)?;
    let Some((display, actual)) = profile_names() else {
        return Some(path);
    };
    resolve_profile(path, display, actual, |p| p.try_exists().ok())
}

fn resolve_profile(
    path: PathBuf,
    display: PathBuf,
    actual: PathBuf,
    exists: impl FnOnce(&std::path::Path) -> Option<bool>,
) -> Option<PathBuf> {
    if display != actual
        && let Ok(rest) = path.strip_prefix(&display)
    {
        // A real folder with the display name would make this ambiguous.
        if exists(&display)? {
            return None;
        }
        return Some(actual.join(rest));
    }
    Some(path)
}

fn pane_path(container: HWND, opus: bool) -> Option<PathBuf> {
    if opus {
        opus_path(&super::window_text(container)?)
    } else {
        // Q-Dir rebuilds its file view when a tab changes. The visible
        // address edit changes before the outer combo's display text.
        read_control(container, "Edit").or_else(|| read_control(container, "ComboBoxEx32"))
    }
}
pub(super) fn choices(window: HWND, opus: bool) -> Vec<PathBuf> {
    containers(window, opus)
        .into_iter()
        .filter_map(|p| pane_path(p, opus))
        .collect()
}
pub(super) fn opus(window: HWND) -> Option<PathBuf> {
    if let Some(panel) = active_container(window, true) {
        return pane_path(panel, true);
    }
    // On first activation focus can still belong to the tree or tab strip.
    // Match the default title against complete, visible panel paths only.
    let title = super::window_text(window)?;
    let paths: Option<Vec<_>> = containers(window, true)
        .into_iter()
        .map(|h| pane_path(h, true))
        .collect();
    let mut matches = paths?
        .into_iter()
        .filter(|p| p.file_name().and_then(|s| s.to_str()) == Some(title.as_str()));
    let path = matches.next()?;
    matches.next().is_none().then_some(path)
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
fn localized_profile_is_a_whole_component_only() {
    let map = |path: &str, exists| {
        resolve_profile(
            path.into(),
            r"D:\Profiles".into(),
            r"D:\Users".into(),
            |_| exists,
        )
    };
    assert_eq!(
        map(r"D:\Profiles\sample", Some(false)),
        Some(r"D:\Users\sample".into())
    );
    for other in [r"D:\Profiles2", r"C:\Profiles", r"D:\data\Profiles"] {
        assert_eq!(map(other, None), Some(other.into()));
    }
    assert!(map(r"D:\Profiles\sample", Some(true)).is_none());
    assert!(map(r"D:\Profiles\sample", None).is_none());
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
        SetWindowTextW(root, w!("two"));
        assert_eq!(opus(root), Some(r"D:\two".into()));
        SetWindowTextW(left, w!(r"C:\two"));
        assert!(opus(root).is_none());
        SetWindowTextW(left, w!(r"C:\one"));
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
