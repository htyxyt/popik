use super::transport;
use std::path::PathBuf;
#[cfg(test)]
use std::ptr::null_mut;
use windows_sys::Win32::{Foundation::*, UI::WindowsAndMessaging::GetWindowThreadProcessId};
#[cfg(test)]
use windows_sys::{Win32::UI::WindowsAndMessaging::FindWindowW, core::w};
const TAG: usize = 0x454B5241;
const REQUEST: &[u8] = br#"{"v":1,"cmd":"state","selection":false}"#;

fn unique_match(
    items: &serde_json::Value,
    matches: impl Fn(&serde_json::Value) -> bool,
) -> Option<&serde_json::Value> {
    let mut found = items.as_array()?.iter().filter(|item| matches(item));
    let item = found.next()?;
    found.next().is_none().then_some(item)
}

fn active_path(bytes: &[u8], hwnd: usize) -> Option<PathBuf> {
    let root: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    if root["v"] != 1 {
        return None;
    }
    // Arke returns all windows. Bind the result to the window we observed.
    let mut item = unique_match(&root["windows"], |w| {
        w["hwnd"]
            .as_str()
            .and_then(|s| s.strip_prefix("0x"))
            .and_then(|hex| usize::from_str_radix(hex, 16).ok())
            == Some(hwnd)
    })?;
    for key in ["tabs", "panes"] {
        item = unique_match(&item[key], |i| i["active"] == true)?;
    }
    let loc = &item["location"];
    if loc["kind"] != "folder" {
        return None;
    }
    let path = PathBuf::from(loc["path"].as_str()?);
    (path.is_absolute()
        && !path
            .as_os_str()
            .to_string_lossy()
            .chars()
            .any(char::is_control))
    .then_some(path)
}

// Use the documented CLI only for a known local installation of the current
// Arke process. No executable path or arguments come from a window title.
fn state_via_cli(window: HWND) -> Option<PathBuf> {
    use std::{
        io::Read,
        os::windows::process::CommandExt,
        process::{Command, Stdio},
        time::{Duration, Instant},
    };
    use windows_sys::Win32::System::Threading::*;
    let exe = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Programs\Arke\arke.exe");
    if !exe.is_absolute() {
        return None;
    }
    // Query only the image path of the HWND owner. Release the process handle before spawning.
    unsafe {
        if windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if proc.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(proc, 0, buf.as_mut_ptr(), &mut n);
        CloseHandle(proc);
        if ok == 0
            || !String::from_utf16(&buf[..n as usize])
                .ok()?
                .eq_ignore_ascii_case(exe.to_str()?)
        {
            return None;
        }
    }
    let mut child = Command::new(exe)
        .args(["--api", std::str::from_utf8(REQUEST).ok()?])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let out = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if out.take(1048577).read_to_end(&mut bytes).is_ok() && bytes.len() <= 1048576 {
            let _ = tx.send(bytes);
        }
    });
    let deadline = Instant::now() + Duration::from_millis(550);
    let bytes = rx.recv_timeout(Duration::from_millis(550));
    while Instant::now() < deadline {
        if let Ok(Some(status)) = child.try_wait() {
            if !status.success() {
                return None;
            }
            return active_path(&bytes.ok()?, window as usize);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = child.kill();
    let _ = child.wait();
    None
}

pub(super) fn active_folder(window: HWND) -> Option<PathBuf> {
    match transport::query(window, TAG, TAG, REQUEST, 1048576) {
        Some(bytes) => active_path(&bytes, window as usize),
        None => state_via_cli(window),
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires Arke open at a real folder"]
fn live_arke() {
    let h = unsafe { FindWindowW(w!("ArkeWindow"), null_mut()) };
    assert!(!h.is_null());
    let bytes = transport::query(h, TAG, TAG, REQUEST, 1048576).expect("Arke WM_COPYDATA");
    assert!(active_path(&bytes, h as usize).is_some_and(|p| p.is_dir()));
}

#[cfg(test)]
#[test]
fn selects_observed_window_and_active_pane() {
    let state = serde_json::json!({"v":1, "windows":[
        {"hwnd":"0x11", "active":true, "tabs":[]},
        {"hwnd":"0x2A", "active":false, "tabs":[
            {"active":false,"panes":[]},
            {"active":true,"panes":[
                {"active":false,"location":{"kind":"folder","path":"C:\\other"}},
                {"active":true,"location":{"kind":"folder","path":"D:\\实验 数据"}}
            ]}
        ]}
    ]});
    let data = serde_json::to_vec(&state).unwrap();
    assert_eq!(active_path(&data, 42), Some(PathBuf::from(r"D:\实验 数据")));
    assert!(active_path(&data, 99).is_none());
}

#[cfg(test)]
#[test]
fn skips_invalid_or_ambiguous_locations() {
    let mut state = serde_json::json!({"v":1,"windows":[{"hwnd":"0x1","tabs":[
        {"active":true,"panes":[{"active":true,"location":{"kind":"home"}}]}
    ]}]});
    let read = |s: &serde_json::Value| active_path(&serde_json::to_vec(s).unwrap(), 1);
    assert!(read(&state).is_none());
    state["windows"][0]["tabs"][0]["panes"][0]["location"] =
        serde_json::json!({"kind":"folder", "path":"relative"});
    assert!(read(&state).is_none());
    let pane = serde_json::json!({"active":true,"location":{"kind":"folder","path":"D:\\safe"}});
    state["windows"][0]["tabs"][0]["panes"] = serde_json::json!([pane, pane]);
    assert!(read(&state).is_none());
    assert!(active_path(b"not json", 1).is_none());
}
#[cfg(test)]
#[test]
#[ignore = "requires the local Arke installation running at normal integrity"]
fn live_arke_cli() {
    let h = unsafe { FindWindowW(w!("ArkeWindow"), null_mut()) };
    assert!(!h.is_null());
    let result = state_via_cli(h);
    assert!(result.as_ref().is_some_and(|p| p.is_dir()));
    assert!(active_folder(h) == result);
}
