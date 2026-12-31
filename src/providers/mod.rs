//! Built-in directory readers. Dialog navigation stays in the jump module.
mod arke;
#[cfg(test)]
pub(crate) use arke::switch_test_tab;
mod automation;
mod captions;
mod combo;
pub(crate) use combo::{capture_focus, remember};
mod explorer;
mod opus;
mod pulse;
mod tabs;
mod totalcmd;
mod transport;

use crate::i18n::Msg;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::GetWindowTextW};

pub(crate) trait FileManagerProvider: Sync {
    fn active_folder(&self, window: HWND) -> Option<PathBuf>;
}
#[test]
fn old_settings_and_process_matching() {
    let m: Managers = serde_json::from_str(r#"{"arke":false,"explorer":true}"#).unwrap();
    assert!(
        !m.arke
            && m.explorer
            && m.files
            && m.freecommander
            && m.onecommander
            && m.xyplorer
            && m.doublecmd
            && m.qdir
            && m.pulse
    );
    for (class, image, expected) in [
        (
            "HwndWrapper[OneCommander.exe;;1234]",
            "OneCommander.exe",
            "OneCommander",
        ),
        ("WinUIDesktopWin32WindowClass", "Files.exe", "Files"),
        ("TfcForm", "FreeCommander.exe", "FreeCommander XE"),
        ("ThunderRT6FormDC", "XYPLORER64.EXE", "XYplorer"),
        ("ATL:12345", "Q-Dir.exe", "Q-Dir"),
        ("PulseMainWindow", "pulse.exe", "Pulse"),
        ("TTOTAL_CMD", "doublecmd.exe", "Double Commander"),
        (
            "FreeCommanderXE.SingleInst.1",
            "FreeCommander.exe",
            "FreeCommander XE",
        ),
        ("TfrmMain", "doublecmd.exe", "Double Commander"),
    ] {
        let a = ADAPTERS.iter().find(|a| a.name == expected).unwrap();
        assert!(a.accepts_class(class) && a.accepts_image(image));
        assert!(!a.accepts_image("other.exe") && !a.accepts_class("#32770"));
    }
}

const EXPLORER: &[&str] = &["CabinetWClass", "ExploreWClass"];
pub(crate) fn owner(h: HWND) -> Option<u32> {
    let mut pid = 0;
    // This call writes only the process id to the local DWORD.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(h, &mut pid);
    }
    (pid != 0).then_some(pid)
}

pub(crate) fn process_path(window: HWND) -> Option<String> {
    use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::*};
    // Only request image-name access and close the process handle on both paths.
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, owner(window)?);
        if p.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(p, 0, buf.as_mut_ptr(), &mut n);
        CloseHandle(p);
        if ok == 0 {
            return None;
        }
        String::from_utf16(&buf[..n as usize]).ok()
    }
}

fn process_name(window: HWND) -> Option<String> {
    Some(
        std::path::Path::new(&process_path(window)?)
            .file_name()?
            .to_str()?
            .to_owned(),
    )
}

pub(crate) fn local_path(path: &str) -> Option<PathBuf> {
    let bytes = path.as_bytes();
    if bytes.len() < 3
        || !bytes[0].is_ascii_alphabetic()
        || &bytes[1..3] != b":\\"
        || path[3..].contains([':', '"', '<', '>', '|', '*', '?', '/'])
        || path[3..].split('\\').any(|p| p.ends_with(['.', ' ']))
        || path.chars().any(char::is_control)
    {
        return None;
    }
    Some(path.into())
}

pub(crate) fn class(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetClassNameW(hwnd, buf.as_mut_ptr(), 128)
    };
    String::from_utf16_lossy(&buf[..n as usize])
}
fn window_text(hwnd: HWND) -> Option<String> {
    let mut buf = [0u16; 32768];
    // The output buffer stays alive during the bounded title read.
    let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if n <= 0 || n as usize >= buf.len() - 1 {
        return None;
    }
    String::from_utf16(&buf[..n as usize]).ok()
}

fn title(hwnd: HWND, suffix: &str) -> Option<PathBuf> {
    let text = window_text(hwnd)?;
    local_path(text.strip_suffix(suffix)?)
}

pub(crate) struct Adapter {
    pub name: &'static str,
    pub hint: Msg,
    classes: &'static [&'static str],
    processes: &'static [&'static str],
    read: fn(HWND) -> Option<PathBuf>,
    flag: fn(&mut Managers) -> &mut bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Managers {
    pub explorer: bool,
    pub arke: bool,
    pub totalcmd: bool,
    pub dopus: bool,
    pub explorerpp: bool,
    pub xplorer2: bool,
    pub files: bool,
    pub onecommander: bool,
    pub freecommander: bool,
    pub xyplorer: bool,
    pub doublecmd: bool,
    pub qdir: bool,
    pub pulse: bool,
}
impl Default for Managers {
    fn default() -> Self {
        Self {
            explorer: true,
            arke: true,
            totalcmd: true,
            dopus: true,
            explorerpp: true,
            xplorer2: true,
            files: true,
            onecommander: true,
            freecommander: true,
            xyplorer: true,
            doublecmd: true,
            qdir: true,
            pulse: true,
        }
    }
}

pub(crate) const ADAPTERS: &[Adapter] = &[
    Adapter {
        name: "Windows Explorer",
        hint: Msg::BuiltIn,
        classes: EXPLORER,
        processes: &[],
        read: |h| explorer::Explorer.active_folder(h),
        flag: |m| &mut m.explorer,
    },
    Adapter {
        name: "Arke",
        hint: Msg::ArkePath,
        classes: &["ArkeWindow"],
        processes: &["arke.exe"],
        read: arke::active_folder,
        flag: |m| &mut m.arke,
    },
    Adapter {
        name: "Total Commander (64-bit)",
        hint: Msg::SourcePanel,
        classes: &["TTOTAL_CMD"],
        processes: &["TOTALCMD64.EXE"],
        read: totalcmd::active_folder,
        flag: |m| &mut m.totalcmd,
    },
    Adapter {
        name: "Directory Opus",
        hint: Msg::OpusPath,
        classes: &["dopus.lister"],
        processes: &["dopus.exe"],
        read: |h| combo::opus(h).or_else(|| title(h, "")),
        flag: |m| &mut m.dopus,
    },
    Adapter {
        name: "Explorer++",
        hint: Msg::TitlePath,
        classes: &["Explorer++"],
        processes: &["Explorer++.exe"],
        read: |h| combo::explorerpp(h).or_else(|| title(h, " - Explorer++")),
        flag: |m| &mut m.explorerpp,
    },
    Adapter {
        name: "xplorer² (64-bit)",
        hint: Msg::ComboPath,
        classes: &["ATL:ExplorerFrame"],
        processes: &["xplorer2_64.exe"],
        read: combo::read,
        flag: |m| &mut m.xplorer2,
    },
    Adapter {
        name: "Files",
        hint: Msg::ManagerAutomation,
        classes: &["WinUIDesktopWin32WindowClass"],
        processes: &["Files.exe"],
        read: automation::read,
        flag: |m| &mut m.files,
    },
    Adapter {
        name: "OneCommander",
        hint: Msg::ManagerAutomation,
        classes: &["HwndWrapper[*"],
        processes: &["OneCommander.exe"],
        read: automation::read,
        flag: |m| &mut m.onecommander,
    },
    Adapter {
        name: "FreeCommander XE",
        hint: Msg::FreeCommanderPath,
        classes: &[
            "FreeCommanderXE.SingleInst.*",
            "TfcForm",
            "TfcFormMain",
            "TfcMainForm",
            "TMainForm",
        ],
        processes: &["FreeCommander.exe", "FreeCommander64.exe"],
        read: |h| captions::free(&window_text(h)?),
        flag: |m| &mut m.freecommander,
    },
    Adapter {
        name: "XYplorer",
        hint: Msg::XYplorerPath,
        classes: &["ThunderRT6FormDC"],
        processes: &[
            "XYplorer.exe",
            "XYplorer64.exe",
            "XYplorerFree.exe",
            "XYplorerPortable.exe",
        ],
        read: |h| captions::xy(&window_text(h)?),
        flag: |m| &mut m.xyplorer,
    },
    Adapter {
        name: "Double Commander",
        hint: Msg::DoubleCommanderPath,
        classes: &["TfrmMain", "TTOTAL_CMD"],
        processes: &["doublecmd.exe"],
        read: |h| captions::double(&window_text(h)?),
        flag: |m| &mut m.doublecmd,
    },
    Adapter {
        name: "Q-Dir",
        hint: Msg::ActivePane,
        classes: &["ATL:*"],
        processes: &["Q-Dir.exe", "Q-Dir_x64.exe", "Q-Dir_x32.exe"],
        read: combo::qdir,
        flag: |m| &mut m.qdir,
    },
    Adapter {
        name: "Pulse",
        hint: Msg::PulsePath,
        classes: &["PulseMainWindow"],
        processes: &["pulse.exe"],
        read: pulse::read,
        flag: |m| &mut m.pulse,
    },
];

impl Adapter {
    // OneCommander's title names the active tab. Only corroborate a changed
    // full path from CurrentPathGet, never manufacture one from the title.
    pub(super) fn confirms(&self, h: HWND, path: &std::path::Path) -> bool {
        self.name == "OneCommander"
            && window_text(h)
                .is_some_and(|title| path.file_name().is_some_and(|leaf| leaf == title.as_str()))
    }
    pub(super) fn sampler(&self, h: HWND, pid: u32) -> impl FnMut() -> Option<PathBuf> {
        let mut automation =
            matches!(self.name, "OneCommander" | "Files").then(|| automation::sampler(h, pid));
        move || {
            if owner(h) != Some(pid) || !self.accepts_class(&class(h)) {
                return None;
            }
            let path = match automation.as_mut() {
                Some(read) => read(),
                None => (self.read)(h),
            }?;
            normalize_folder(path)
        }
    }
    // Some managers publish a new path after their foreground/title event.
    pub(super) fn settle_delay(&self) -> std::time::Duration {
        std::time::Duration::from_millis(match self.name {
            "Pulse" => 160,
            "Q-Dir"
            | "Directory Opus"
            | "FreeCommander XE"
            | "XYplorer"
            | "Total Commander (64-bit)"
            | "OneCommander" => 80,
            _ => 32,
        })
    }
    pub(super) fn label(&self) -> &'static str {
        self.name.strip_suffix(" (64-bit)").unwrap_or(self.name)
    }
    pub(super) fn inspect_tabs(&self) -> bool {
        !matches!(self.name, "Windows Explorer" | "Arke" | "Pulse")
    }
    // Background tab history must not walk an entire file list just to
    // learn a short caption. The folder menu still explicitly requests all tab data.
    pub(super) fn observe_tabs(&self, h: HWND) -> bool {
        self.inspect_tabs() && (self.name == "Files" || tabs::native_strips(h).next().is_some())
    }
    pub(crate) fn accepts_class(&self, class: &str) -> bool {
        self.classes.iter().any(|c| match c.strip_suffix('*') {
            Some(prefix) => class.starts_with(prefix),
            None => c.eq_ignore_ascii_case(class),
        })
    }
    fn accepts_image(&self, image: &str) -> bool {
        self.processes
            .iter()
            .any(|name| image.eq_ignore_ascii_case(name))
    }
}

// One folder menu invocation owns this cache. All Arke windows of a process
// are in one state reply; the next invocation starts from a fresh snapshot.
#[derive(Default)]
pub(crate) struct OpenFolders {
    arke: std::collections::HashMap<u32, Option<arke::Snapshot>>,
}
impl OpenFolders {
    pub fn read(&mut self, managers: &Managers, class: &str, h: HWND) -> Vec<(String, PathBuf)> {
        let Some(pid) = owner(h) else { return vec![] };
        let Some(i) = managers.identify(class, h).filter(|&i| managers.enabled(i)) else {
            return vec![];
        };
        let rows = if class == "ArkeWindow" {
            let state = self
                .arke
                .entry(pid)
                .or_insert_with(|| arke::Snapshot::read(h));
            state
                .as_ref()
                .map(|s| s.choices(h as usize))
                .unwrap_or_default()
        } else if i == 0 {
            explorer::choices(h)
                .into_iter()
                .map(|p| (Msg::ExplorerShort.text().to_owned(), p))
                .collect()
        } else {
            let adapter = &ADAPTERS[i];
            let mut paths = if matches!(adapter.name, "Files" | "OneCommander") {
                automation::choices(h)
            } else {
                (adapter.read)(h).into_iter().collect()
            };
            match adapter.name {
                "Pulse" => paths.extend(pulse::choices(h)),
                "Total Commander (64-bit)" => paths.extend(totalcmd::other_panel(h)),
                "Directory Opus" => paths.extend(combo::choices(h, true)),
                "Q-Dir" => paths.extend(combo::choices(h, false)),
                _ => {}
            }
            paths
                .into_iter()
                .map(|p| (adapter.label().to_owned(), p))
                .collect()
        };
        if owner(h) != Some(pid) {
            return vec![];
        }
        rows.into_iter()
            .filter_map(|(label, path)| normalize_folder(path).map(|p| (label, p)))
            .collect()
    }
}
#[derive(Default)]
pub(crate) struct ManualTabs {
    opus: std::collections::HashMap<u32, Vec<(usize, PathBuf)>>,
}
impl ManualTabs {
    pub fn read(
        &mut self,
        adapter: &Adapter,
        h: HWND,
        pid: u32,
        active: &[PathBuf],
    ) -> Vec<PathBuf> {
        if adapter.name == "Directory Opus" {
            let rows = self
                .opus
                .entry(pid)
                .or_insert_with(|| opus::tabs(h, pid).unwrap_or_default());
            return rows
                .iter()
                .filter(|(id, _)| *id == h as usize && owner(h) == Some(pid))
                .filter_map(|(_, p)| normalize_folder(p.clone()))
                .collect();
        }
        tab_paths(h, pid, active)
    }
}
// Called in an MTA on the manual reader or the post-navigation observer.
pub(crate) fn tab_paths(h: HWND, pid: u32, active: &[PathBuf]) -> Vec<PathBuf> {
    if owner(h) != Some(pid) {
        return vec![];
    }
    tabs::read(h, pid, active)
        .into_iter()
        .filter_map(normalize_folder)
        .collect()
}

fn normalize_folder(mut p: PathBuf) -> Option<PathBuf> {
    if p.as_os_str().as_encoded_bytes().last() == Some(&b'\\') && p.parent().is_some() {
        p = p.components().collect();
    }
    p.is_absolute().then_some(p)
}

impl Managers {
    pub fn enabled(&self, i: usize) -> bool {
        let mut flags = *self;
        *(ADAPTERS[i].flag)(&mut flags)
    }
    pub fn toggle(&mut self, i: usize) {
        let flag = (ADAPTERS[i].flag)(self);
        *flag = !*flag;
    }
    pub fn disabled() -> Self {
        let mut value = Self::default();
        for adapter in ADAPTERS {
            *(adapter.flag)(&mut value) = false;
        }
        value
    }
    // Identify disabled managers too so we cannot fall back to another window.
    pub fn identify(&self, class: &str, h: HWND) -> Option<usize> {
        ADAPTERS.iter().position(|a| {
            if !a.accepts_class(class) {
                return false;
            }
            #[cfg(test)]
            if matches!(class, "Explorer++" | "ThunderRT6FormDC")
                && owner(h) == Some(std::process::id())
            {
                return true;
            }
            a.processes.is_empty() || process_name(h).is_some_and(|p| a.accepts_image(&p))
        })
    }
    pub fn resolve(&self, class: &str, h: HWND) -> Option<PathBuf> {
        let pid = owner(h)?;
        let i = self.identify(class, h)?;
        if !self.enabled(i) {
            return None;
        }
        let p = normalize_folder((ADAPTERS[i].read)(h)?)?;
        (owner(h) == Some(pid)).then_some(p)
    }
}
#[test]
fn independent_switches() {
    assert_eq!(
        ADAPTERS
            .iter()
            .find(|a| a.name.starts_with("xplorer"))
            .unwrap()
            .label(),
        "xplorer²"
    );
    let mut m = Managers::disabled();
    for i in 0..ADAPTERS.len() {
        m.toggle(i);
        for j in 0..ADAPTERS.len() {
            assert_eq!(m.enabled(j), i == j);
        }
        m.toggle(i);
    }
    assert_eq!(local_path(r"D:\Work"), Some(r"D:\Work".into()));
    assert!(local_path("This PC").is_none());
}
