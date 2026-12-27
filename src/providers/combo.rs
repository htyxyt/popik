//! Read a single visible address combo without activating its window.
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};
struct Probe {
    pid: u32,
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
    if n != 8
        || !name[..8].iter().copied().eq("ComboBox".encode_utf16())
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
    let mut probe = Probe {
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
