//! Opt-in interactive test. Only its own child process can receive navigation.
use super::*;
use std::sync::atomic::Ordering::SeqCst;
use std::{
    process::Command,
    sync::{
        RwLock,
        atomic::{AtomicU32, AtomicUsize},
    },
    time::Instant,
};
use windows::Win32::{System::Com::*, UI::Shell::*};
use windows_sys::core::w;
static CHILD: AtomicU32 = AtomicU32::new(0);
static SOURCE: AtomicUsize = AtomicUsize::new(0);
static SENT: AtomicUsize = AtomicUsize::new(0);

pub(super) fn test_window(h: HWND) -> bool {
    matches!(
        class(h).as_str(),
        "CabinetWClass" | "ExploreWClass" | "ArkeWindow"
    ) || owned(h)
}
fn owned(h: HWND) -> bool {
    let mut pid = 0;
    // GetWindowThreadProcessId writes a single DWORD to a stack local.
    unsafe {
        GetWindowThreadProcessId(h, &mut pid);
    }
    pid != 0 && pid == CHILD.load(SeqCst)
}
pub(super) fn observe(h: HWND, manager: usize, sent: bool) {
    SOURCE.store(manager, SeqCst);
    if sent && owned(h) {
        SENT.store(manager, SeqCst);
    }
}

fn until(mut f: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(4);
    while Instant::now() < deadline {
        // Deliver the real out-of-context hook events on its registering thread.
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if f() {
            return true;
        }
        sleep(Duration::from_millis(25));
    }
    false
}

fn picker(save: bool) {
    // This test host owns its file dialog, never chooses a file and never accepts.
    unsafe {
        let id = if save { FileSaveDialog } else { FileOpenDialog };
        let p: IFileDialog = CoCreateInstance(&id, None, CLSCTX_INPROC_SERVER).unwrap();
        let initial = std::env::current_dir().unwrap().join("src");
        let folder: IShellItem =
            SHCreateItemFromParsingName(&windows::core::HSTRING::from(initial.as_os_str()), None)
                .unwrap();
        p.SetOptions(p.GetOptions().unwrap() | FOS_DONTADDTORECENT | FOS_NOCHANGEDIR)
            .unwrap();
        p.SetFolder(&folder).unwrap();
        p.SetFileName(windows::core::w!("保留文件名.txt")).unwrap();
        p.SetTitle(windows::core::w!("Popik · 测试选择器")).unwrap();
        let _ = p.Show(None);
    }
}

struct TestPicker(std::process::Child);
impl Drop for TestPicker {
    fn drop(&mut self) {
        let h = window();
        if !h.is_null() && owned(h) {
            unsafe {
                PostMessageW(h, WM_CLOSE, 0, 0);
            }
        }
        CHILD.store(0, SeqCst);
        for _ in 0..40 {
            if self.0.try_wait().ok().flatten().is_some() {
                return;
            }
            sleep(Duration::from_millis(25));
        }
        // Only the helper test process spawned directly below is ever stopped.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn window() -> HWND {
    unsafe { FindWindowW(w!("#32770"), w!("Popik · 测试选择器")) }
}
fn matches_picker(h: HWND, expected: &str) -> bool {
    let mut kept = false;
    let mut found = false;
    if !owned(h) {
        return false;
    }
    for c in dialog::children(h) {
        let name = class(c);
        if !matches!(name.as_str(), "Edit" | "ToolbarWindow32") {
            continue;
        }
        let mut buf = [0u16; 1024];
        let len = dialog::send(c, WM_GETTEXT, buf.len(), buf.as_mut_ptr() as isize)
            .unwrap_or(0)
            .min(buf.len());
        let text = String::from_utf16_lossy(&buf[..len]);
        found |= name == "ToolbarWindow32" && text.ends_with(expected);
        kept |= name == "Edit" && text == "保留文件名.txt";
    }
    kept && found
}
fn activate(h: HWND) {
    // Only the explicitly validated test windows may be activated.
    unsafe {
        SetForegroundWindow(h);
    }
    assert!(
        until(|| unsafe { GetForegroundWindow() == h }),
        "could not activate {}",
        class(h)
    );
}

#[test]
#[ignore = "interactive, requires two real file managers open on designated test paths"]
fn foreground_managers() {
    // This thread owns its COM apartment for the duration of the test.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
    }
    if let Ok(kind) = std::env::var("POPIK_PICKER_HELPER") {
        picker(kind == "save");
        unsafe {
            CoUninitialize();
        }
        return;
    }
    let settings = crate::settings::Settings {
        managers: crate::providers::Managers::default(),
        ..Default::default()
    };
    let cases = [
        ("ArkeWindow", "POPIK_TEST_ARKE"),
        ("CabinetWClass", "POPIK_TEST_EXPLORER"),
    ]
    .map(|(class, key)| {
        let expected = std::env::var(key).expect("set expected test paths");
        let name: Vec<_> = class.encode_utf16().chain([0]).collect();
        let h = unsafe { FindWindowW(name.as_ptr(), null_mut()) };
        assert!(!h.is_null(), "no {class}");
        assert!(
            settings.managers.resolve(class, h).as_deref() == Some(std::path::Path::new(&expected)),
            "{class} does not show the expected folder"
        );
        (class, h, expected)
    });
    assert_ne!(cases[0].2, cases[1].2);
    let hook = listen(Arc::new(RwLock::new(Arc::new(settings))), None);
    assert!(!hook.is_null());
    for (i, kind) in ["open", "save"].into_iter().enumerate() {
        let (_, first, _) = cases[i];
        // Ensure a fresh foreground event, even if the first source was active before the test.
        if unsafe { GetForegroundWindow() == first } {
            activate(cases[1 - i].1);
        }
        activate(first);
        assert!(
            until(|| SOURCE.load(SeqCst) == first as usize),
            "source event missing"
        );
        SENT.store(0, SeqCst);
        let child = TestPicker(
            Command::new(std::env::current_exe().unwrap())
                .args(["--ignored", "--exact", "jump::live::foreground_managers"])
                .env("POPIK_PICKER_HELPER", kind)
                .spawn()
                .unwrap(),
        );
        CHILD.store(child.0.id(), SeqCst);
        assert!(until(|| owned(window())), "missing test picker");
        let h = window();
        for (n, (name, manager, expected)) in [&cases[i], &cases[1 - i]].into_iter().enumerate() {
            if n == 1 {
                SENT.store(0, SeqCst);
                activate(*manager);
                assert!(until(|| SOURCE.load(SeqCst) == *manager as usize));
            }
            activate(h);
            assert!(
                until(|| SENT.load(SeqCst) == *manager as usize),
                "{name} navigation not issued"
            );
            assert!(
                until(|| matches_picker(h, expected)),
                "{name} wrong directory or filename"
            );
            sleep(Duration::from_millis(300));
            assert!(
                matches_picker(h, expected),
                "directory changed unexpectedly"
            );
            println!(
                "{kind} {name} step {n}: foreground hook, exact directory and filename verified"
            );
        }
        drop(child);
    }
    unsafe {
        UnhookWinEvent(hook);
        CoUninitialize();
    }
}
