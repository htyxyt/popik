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

type Json = serde_json::Value;
pub(super) struct Snapshot(Json);

fn window_id(w: &Json) -> Option<usize> {
    usize::from_str_radix(w["hwnd"].as_str()?.strip_prefix("0x")?, 16).ok()
}

fn folder(pane: &Json) -> Option<PathBuf> {
    let loc = &pane["location"];
    if loc["kind"] != "folder" {
        return None;
    }
    let text = loc["path"].as_str()?;
    let path = PathBuf::from(text);
    (path.is_absolute() && !text.chars().any(char::is_control)).then_some(path)
}

impl Snapshot {
    fn parse(bytes: &[u8]) -> Option<Self> {
        let root: Json = serde_json::from_slice(bytes).ok()?;
        (root["v"] == 1 && root["windows"].is_array()).then_some(Self(root))
    }
    pub(super) fn read(window: HWND) -> Option<Self> {
        match transport::query(window, TAG, TAG, REQUEST, 1048576) {
            Some(bytes) => Self::parse(&bytes),
            None => state_via_cli(window),
        }
    }
    fn window(&self, hwnd: usize) -> Option<&Json> {
        unique_match(&self.0["windows"], |w| window_id(w) == Some(hwnd))
    }
    // Auto-follow must never fall back to a neighboring pane or another tab.
    fn active(&self, hwnd: usize) -> Option<PathBuf> {
        let window = self.window(hwnd)?;
        let tab = unique_match(&window["tabs"], |t| t["active"] == true)?;
        folder(unique_match(&tab["panes"], |p| p["active"] == true)?)
    }
    // Manual navigation includes background tabs and both split-view layouts.
    // Keep the original tab and pane numbers when moving active entries first.
    pub(super) fn choices(&self, hwnd: usize) -> Vec<(String, PathBuf)> {
        let Some(window) = self.window(hwnd) else {
            return vec![];
        };
        let windows = self.0["windows"].as_array().unwrap();
        let source = if windows.len() > 1 {
            let index = windows
                .iter()
                .position(|w| window_id(w) == Some(hwnd))
                .unwrap();
            format!("Arke {}", index + 1)
        } else {
            "Arke".to_owned()
        };
        let mut rows = Vec::new();
        for (tab_id, tab) in window["tabs"].as_array().into_iter().flatten().enumerate() {
            let Some(panes) = tab["panes"].as_array() else {
                continue;
            };
            for (pane_id, pane) in panes.iter().enumerate() {
                let Some(path) = folder(pane) else {
                    continue;
                };
                let mut label = msg_format!(ArkeTab, source, tab_id + 1);
                if panes.len() > 1 {
                    label.push_str(&msg_format!(ArkePane, pane_id + 1));
                }
                let rank = if tab["active"] == true {
                    0
                } else if tab["beside"] == true {
                    1
                } else {
                    2
                };
                let inactive = pane["active"] != true;
                if rank == 0 && !inactive {
                    label.push_str(" ●");
                }
                rows.push(((rank, tab_id, inactive), (label, path)));
            }
        }
        rows.sort_by_key(|r| r.0);
        rows.into_iter().map(|(_, item)| item).collect()
    }
}

#[cfg(test)]
fn active_path(bytes: &[u8], hwnd: usize) -> Option<PathBuf> {
    Snapshot::parse(bytes)?.active(hwnd)
}

// Use the documented CLI only for a known local installation of the current
// Arke process. No executable path or arguments come from a window title.
fn state_via_cli(window: HWND) -> Option<Snapshot> {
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
            return Snapshot::parse(&bytes.ok()?);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = child.kill();
    let _ = child.wait();
    None
}

pub(super) fn active_folder(window: HWND) -> Option<PathBuf> {
    Snapshot::read(window)?.active(window as usize)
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
    let result = state_via_cli(h).and_then(|s| s.active(h as usize));
    assert!(result.as_ref().is_some_and(|p| p.is_dir()));
    assert!(active_folder(h) == result);
}
#[test]
fn all_tabs_for_manual_jump_only_active_pane_for_auto() {
    let pane = |path: &str, active: bool| serde_json::json!({"active":active,"location":{"kind":"folder","path":path}});
    let mut state = serde_json::json!({"v":1,"windows":[
        {"hwnd":"0xAA","tabs":[
            {"active":false,"panes":[pane(r"D:\A",true)]},
            {"active":true,"panes":[pane(r"D:\B",false),pane(r"D:\C",true)]},
            {"active":false,"beside":true,"panes":[pane(r"D:\D",true)]},
            {"active":false,"panes":[{"active":true,"location":{"kind":"archive","path":"D:\\a.zip"}}]},
            {"active":false,"panes":[pane("relative",true),pane("D:\\foo\nbar",false)]}
        ]},
        {"hwnd":"0xBB","tabs":[{"active":true,"panes":[pane(r"D:\E",true)]}]}
    ]});
    let parse = |s: &Json| Snapshot::parse(&serde_json::to_vec(s).unwrap()).unwrap();
    let snapshot = parse(&state);
    assert_eq!(snapshot.active(170), Some(r"D:\C".into()));
    let labels = snapshot.choices(170);
    assert!(labels[0].0.ends_with('●'));
    assert_eq!(
        labels.into_iter().map(|(_, p)| p).collect::<Vec<_>>(),
        [r"D:\C", r"D:\B", r"D:\D", r"D:\A"].map(PathBuf::from)
    );
    assert_eq!(snapshot.choices(187).len(), 1);
    assert!(snapshot.choices(199).is_empty());
    let tabs = &mut state["windows"][0]["tabs"];
    tabs[1]["active"] = false.into();
    tabs[0]["active"] = true.into();
    assert_eq!(parse(&state).active(170), Some(r"D:\A".into()));
    state["windows"][0]["tabs"][0]["panes"][0]["location"]["kind"] = "home".into();
    assert_eq!(parse(&state).active(170), None);
    assert_eq!(parse(&state).choices(170).len(), 3);
}

#[cfg(test)]
pub(crate) fn switch_test_tab(window: HWND) -> Option<PathBuf> {
    let state = Snapshot::read(window)?;
    let tabs = state.window(window as usize)?["tabs"].as_array()?;
    // Touch only the dedicated two-tab fixture created by the integration test.
    let root = std::env::current_dir().ok()?;
    let before = state.active(window as usize)?;
    let after = if before == root.join("src") {
        root.join("assets")
    } else {
        root.join("src")
    };
    let choices = state.choices(window as usize);
    if tabs.len() != 2
        || choices.len() != 2
        || ![root.join("src"), root.join("assets")]
            .iter()
            .all(|p| choices.iter().any(|(_, path)| path == p))
    {
        return None;
    }
    let bytes = transport::query(
        window,
        TAG,
        TAG,
        br#"{"v":1,"cmd":"run","id":"next_tab"}"#,
        1048576,
    )?;
    let result: Json = serde_json::from_slice(&bytes).ok()?;
    if result["ok"] != true {
        return None;
    }
    for _ in 0..40 {
        std::thread::sleep(std::time::Duration::from_millis(20));
        if active_folder(window) == Some(after.clone()) {
            return Some(after);
        }
    }
    None
}
