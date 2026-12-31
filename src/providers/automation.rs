//! Read-only UI Automation for managers exposing an active-path edit.
//! Never activate a window or read arbitrary address/search fields.
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};
use windows::Win32::{System::Com::*, UI::Accessibility::*};
use windows_sys::Win32::Foundation::HWND;

static FILES: AtomicBool = AtomicBool::new(false);
static ONE: AtomicBool = AtomicBool::new(false);

pub(super) fn read(h: HWND) -> Option<PathBuf> {
    paths(h)?.pop()
}
pub(super) fn choices(h: HWND) -> Vec<PathBuf> {
    // The manual reader already runs in a bounded, independent MTA.
    let Some(pid) = super::owner(h) else {
        return vec![];
    };
    let started = std::time::Instant::now();
    let read = || unsafe { lookup(h, pid, "CurrentPathGet", true) };
    // The WinUI/WPF address field can be temporarily absent while changing tabs.
    // Reconnect once, leaving time for the remaining windows of this provider.
    read()
        .or_else(|| {
            if started.elapsed() > Duration::from_millis(420) {
                return None;
            }
            std::thread::sleep(Duration::from_millis(40));
            (super::owner(h) == Some(pid)).then(read).flatten()
        })
        .unwrap_or_default()
}
fn paths(h: HWND) -> Option<Vec<PathBuf>> {
    let pid = super::owner(h)?;
    let id = h as usize;
    // Some out-of-process UIA providers can stall even with COM timeouts.
    // Cap outstanding workers, including calls from simultaneous folder menu requests.
    let slot = if super::class(h).starts_with("HwndWrapper[") {
        &ONE
    } else {
        &FILES
    };
    bounded(slot, Duration::from_millis(400), move || {
        let h = id as HWND;
        if super::owner(h) != Some(pid) {
            return None;
        }
        // This short-lived thread owns the apartment and releases all COM objects
        // before uninitializing it. No UI handles are dereferenced locally.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().ok()?;
            let result = lookup(h, pid, "CurrentPathGet", false);
            CoUninitialize();
            result
        }
    })
}

fn bounded<T: Send + 'static>(
    busy: &'static AtomicBool,
    timeout: Duration,
    run: impl FnOnce() -> Option<T> + Send + 'static,
) -> Option<T> {
    if busy.swap(true, Ordering::AcqRel) {
        return None;
    }
    let (tx, rx) = mpsc::sync_channel(1);
    if std::thread::Builder::new()
        .name("folder-reader".into())
        .spawn(move || {
            let value = run();
            busy.store(false, Ordering::Release);
            let _ = tx.send(value);
        })
        .is_err()
    {
        busy.store(false, Ordering::Release);
        return None;
    }
    rx.recv_timeout(timeout).ok().flatten()
}

unsafe fn connect() -> Option<IUIAutomation2> {
    let client: IUIAutomation2 =
        CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok()?;
    client.SetConnectionTimeout(140).ok()?;
    client.SetTransactionTimeout(160).ok()?;
    Some(client)
}

unsafe fn lookup(h: HWND, pid: u32, id: &str, manual: bool) -> Option<Vec<PathBuf>> {
    lookup_with(&connect()?, h, pid, id, manual)
}

// All samples of one automatic visit run on the same bounded MTA worker.
// Keep the client alive there, never reuse controls or values across samples.
pub(super) fn sampler(h: HWND, pid: u32) -> impl FnMut() -> Option<PathBuf> {
    let mut connection = None;
    move || unsafe {
        if connection.is_none() {
            connection = connect();
        }
        let paths = lookup_with(connection.as_ref()?, h, pid, "CurrentPathGet", false);
        if paths.is_none() {
            connection = None;
        }
        paths?.pop()
    }
}

unsafe fn lookup_with(
    client: &IUIAutomation2,
    h: HWND,
    pid: u32,
    id: &str,
    manual: bool,
) -> Option<Vec<PathBuf>> {
    let root = client
        .ElementFromHandle(windows::Win32::Foundation::HWND(h))
        .ok()?;
    if root.CurrentProcessId().ok()? as u32 != pid {
        return None;
    }
    let condition = client
        .CreatePropertyCondition(UIA_AutomationIdPropertyId, &id.into())
        .ok()?;
    // OneCommander exposes this on the root. Avoid traversing its entire file view.
    let scope = if super::class(h).starts_with("HwndWrapper[") {
        TreeScope_Children
    } else {
        TreeScope_Descendants
    };
    // Fetch the value and visibility with the matching elements. Separate
    // cross-process calls can straddle a tab switch (and cost several RPCs).
    let cache = client.CreateCacheRequest().ok()?;
    for property in [
        UIA_ProcessIdPropertyId,
        UIA_IsOffscreenPropertyId,
        UIA_ValueValuePropertyId,
    ] {
        cache.AddProperty(property).ok()?;
    }
    cache.AddPattern(UIA_ValuePatternId).ok()?;
    let edits = root.FindAllBuildCache(scope, &condition, &cache).ok()?;
    // A dedicated single path field may itself be hidden. For several
    // toolbars follow only a uniquely visible one, never an arbitrary tab.
    let count = edits.Length().ok()?;
    let mut paths = Vec::with_capacity(2);
    let mut visible = 0;
    for i in 0..count {
        let edit = edits.GetElement(i).ok()?;
        if edit.CachedProcessId().ok()? as u32 != pid {
            return None;
        }
        if !manual && count > 1 {
            if edit.CachedIsOffscreen().ok()?.as_bool() {
                continue;
            }
            visible += 1;
            if visible > 1 {
                return None;
            }
        }
        let value = edit
            .GetCachedPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
            .and_then(|v| v.CachedValue())
            .or_else(|_| {
                edit.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                    .and_then(|v| v.CurrentValue())
            });
        if let Ok(s) = value
            && let Ok(text) = String::from_utf16(&s)
            && let Some(path) = super::local_path(&text)
        {
            paths.push(path);
        }
    }
    (!paths.is_empty()).then_some(paths)
}

#[test]
fn timeout_does_not_spawn_a_second_worker() {
    static TEST: AtomicBool = AtomicBool::new(false);
    let (tx, rx) = mpsc::channel();
    assert_eq!(
        bounded(&TEST, Duration::from_millis(10), move || {
            let _ = rx.recv();
            None::<PathBuf>
        }),
        None
    );
    assert!(TEST.load(Ordering::Acquire));
    assert_eq!(
        bounded(&TEST, Duration::from_secs(1), || Some("ignored")),
        None
    );
    tx.send(()).unwrap();
}
#[test]
#[ignore = "uses offscreen native controls and Windows UI Automation"]
fn automation_path_control() {
    use std::ptr::null_mut;
    use windows_sys::{Win32::UI::WindowsAndMessaging::*, core::w};
    let (tx, rx) = mpsc::channel();
    let host = std::thread::spawn(move || unsafe {
        let h = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            w!("Static"),
            null_mut(),
            WS_POPUP | WS_VISIBLE,
            -32000,
            -32000,
            150,
            50,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        );
        assert!(!h.is_null());
        // Win32 exposes the numeric ID as a string in UI Automation.
        let edit = CreateWindowExW(
            0,
            w!("Edit"),
            w!("D:\\示例文件夹"),
            WS_CHILD | WS_VISIBLE,
            0,
            0,
            140,
            24,
            h,
            4221usize as HMENU,
            null_mut(),
            null_mut(),
        );
        assert!(!edit.is_null());
        tx.send(h as usize).unwrap();
        let mut msg = std::mem::zeroed();
        while IsWindow(h) != 0 && GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
    let h = rx.recv_timeout(Duration::from_secs(2)).unwrap() as HWND;
    let path = unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        let path = lookup(h, std::process::id(), "4221", false).and_then(|mut p| p.pop());
        let missing = lookup(h, std::process::id(), "CurrentPathGet", false);
        PostMessageW(h, WM_CLOSE, 0, 0);
        CoUninitialize();
        assert!(missing.is_none());
        path
    };
    host.join().unwrap();
    assert_eq!(path, Some(r"D:\示例文件夹".into()));
}
