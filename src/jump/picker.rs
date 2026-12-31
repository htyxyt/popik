use super::{class, dialog, foreground_target};
use std::path::Path;
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{Input::KeyboardAndMouse::IsWindowEnabled, WindowsAndMessaging::*},
};

// The window and its address band must still belong to the original process
// and UI thread when the user acts. HWND values are borrowed, never owned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Picker {
    id: usize,
    band: usize,
    pid: u32,
    tid: u32,
    open: Option<(usize, usize)>,
}

pub(crate) fn active() -> HWND {
    #[cfg(test)]
    if let Some(id) = TEST_FRONT.with(|f| f.get()) {
        return id as HWND;
    }
    foreground_target(unsafe { GetForegroundWindow() })
}

#[cfg(test)]
thread_local! {pub(crate) static TEST_FRONT: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };}

impl Picker {
    pub(crate) fn hwnd(self) -> HWND {
        self.id as HWND
    }
    // Only query the read-only toolbar of the original address band. Never
    // inspect the filename edit, focus a control or navigate to discover a path.
    pub(crate) fn folder(self) -> Option<std::path::PathBuf> {
        self.address_labels()?.iter().find_map(|text| {
            let i = text.find(":\\")?.checked_sub(1)?;
            crate::providers::local_path(text.get(i..)?)
        })
    }

    // Compare the visible address even for virtual folders without a drive path.
    pub(super) fn address_labels(self) -> Option<Vec<String>> {
        if !self.valid() {
            return None;
        }
        let mut labels = Vec::new();
        for child in dialog::children(self.band as HWND) {
            if class(child) != "ToolbarWindow32" || unsafe { IsWindowVisible(child) } == 0 {
                continue;
            }
            let mut buf = [0u16; 4096];
            let n = dialog::send(child, WM_GETTEXT, buf.len(), buf.as_mut_ptr() as isize)?;
            if n >= buf.len() - 1 {
                return None;
            }
            if n > 0 {
                labels.push(String::from_utf16(&buf[..n]).ok()?);
            }
        }
        (!labels.is_empty() && self.valid()).then_some(labels)
    }
    pub(crate) fn can_open(self) -> bool {
        self.open.is_some()
    }
    pub(crate) fn detect(h: HWND) -> Option<Self> {
        let mut p = Self::navigation_target(h)?;
        p.open = open_controls(h);
        p.valid().then_some(p)
    }

    pub(super) fn navigation_target(h: HWND) -> Option<Self> {
        let band = dialog::address(h)?;
        let mut pid = 0;
        // Win32 fills the local PID, no references retained.
        let tid = unsafe { GetWindowThreadProcessId(h, &mut pid) };
        let p = Self {
            id: h as usize,
            band: band as usize,
            pid,
            tid,
            open: None,
        };
        p.valid().then_some(p)
    }

    pub(super) fn band(self) -> HWND {
        self.band as HWND
    }

    pub(crate) fn valid(self) -> bool {
        let h = self.hwnd();
        let mut pid = 0;
        // Check lifetime and parentage before following a foreign window.
        unsafe {
            self.tid != 0
                && GetWindowThreadProcessId(h, &mut pid) == self.tid
                && pid == self.pid
                && IsWindowVisible(h) != 0
                && IsIconic(h) == 0
                && IsWindowEnabled(h) != 0
                && IsChild(h, self.band as HWND) != 0
                && IsWindowVisible(self.band as HWND) != 0
        }
    }

    // Called only by a user action in the attached search UI. The automatic
    // file-manager follower has no path to the file-submission branch.
    pub(crate) fn apply(self, path: &Path, submit: bool, current: impl Fn() -> bool) -> bool {
        let h = self.hwnd();
        let ready = || current() && self.valid() && dialog::address(h) == Some(self.band as HWND);
        if !path.is_absolute() || !ready() {
            return false;
        }
        if !submit {
            return dialog::navigate(h, self.band as HWND, path, || current() && self.valid());
        }
        let Some((edit, button)) = self.open else {
            return false;
        };
        if !path.is_file() || open_controls(h) != self.open || !ready() {
            return false;
        }
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let edit = edit as HWND;
        // WM_SETTEXT and WM_GETTEXT use synchronous marshalled buffers. Never
        // retry a timed-out click: the host may already have accepted the file.
        if dialog::send(edit, WM_SETTEXT, 0, wide.as_ptr() as isize) != Some(1) {
            return false;
        }
        let mut check = vec![0u16; wide.len() + 1];
        if dialog::send(edit, WM_GETTEXT, check.len(), check.as_mut_ptr() as isize)
            != Some(wide.len() - 1)
            || !check.starts_with(&wide)
            || !ready()
            || open_controls(h) != self.open
            || !current()
        {
            return false;
        }
        dialog::send(button as HWND, BM_CLICK, 0, 0).is_some()
    }
}

fn label(h: HWND) -> String {
    let mut b = [0u16; 256];
    let n = dialog::send(h, WM_GETTEXT, b.len(), b.as_mut_ptr() as isize).unwrap_or(0);
    String::from_utf16_lossy(&b[..n.min(b.len())])
        .to_lowercase()
        .replace('&', "")
}

// IDOK alone also means Save. Require an explicit Open action and exactly
// one standard filename edit (cmb13). Unrecognized dialogs are folder-only.
fn open_controls(h: HWND) -> Option<(usize, usize)> {
    let mut edit = None;
    let mut button = None;
    // Enumerated children are handles only. Re-enumerate immediately before
    // submitting, and require the same pair and active dialog.
    unsafe {
        for c in dialog::children(h) {
            if IsWindowVisible(c) == 0 || IsWindowEnabled(c) == 0 {
                continue;
            }
            let slot = match GetDlgCtrlID(c) {
                1148 if class(c) == "Edit" && class(GetParent(c)) == "ComboBox" => &mut edit,
                IDOK if class(c) == "Button" => &mut button,
                _ => continue,
            };
            if slot.replace(c as usize).is_some() {
                return None;
            }
        }
    }
    let pair = (edit?, button?);
    let caption = label(pair.1 as HWND);
    if !matches!(
        caption.trim(),
        "打开" | "打开(o)" | "open" | "開啟" | "開啟(o)"
    ) {
        return None;
    }
    let title = label(h);
    (!title.is_empty()
        && !["保存", "另存", "儲存", "save"]
            .iter()
            .any(|s| title.contains(s)))
    .then_some(pair)
}

#[test]
fn first_open_and_return_with_reused_handles() {
    let mut v = super::Visits::default();
    let first = Path::new(r"D:\one");
    let second = Path::new(r"D:\two");
    let a = Picker {
        id: 1,
        band: 2,
        pid: 3,
        tid: 4,
        open: None,
    };
    let b = Picker {
        id: 5,
        band: 6,
        ..a
    };
    assert!(v.should_jump(a, first));
    v.seen.insert(a, (v.visits, first.into()));
    assert!(!v.should_jump(a, first));
    assert!(v.should_jump(a, second));
    // Reusing the top-level HWND must not inherit another picker's history.
    for replacement in [
        b,
        Picker { band: 7, ..a },
        Picker { tid: 8, ..a },
        Picker { pid: 9, ..a },
    ] {
        assert!(v.should_jump(replacement, first));
    }
    v.visit(9);
    assert!(v.should_jump(a, first));
    assert!(v.should_jump(b, first));
    v.seen.insert(b, (v.visits, first.into()));
    assert!(!v.should_jump(b, first));
    assert!(v.should_jump(a, first));
}
