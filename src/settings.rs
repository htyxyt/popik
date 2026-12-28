use crate::providers::Managers;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, RwLock};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize, Eq, PartialEq)]
pub enum FileWindow {
    #[default]
    AutoHide,
    KeepOpen,
    Topmost,
}
impl FileWindow {
    pub const MODES: [Self; 3] = [Self::AutoHide, Self::KeepOpen, Self::Topmost];
}
#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize, Eq, PartialEq)]
pub enum Mode {
    #[default]
    Quick,
    Files,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Companion {
    pub enabled: bool,
    pub mode: Mode,
}
impl Default for Companion {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: Mode::Quick,
        }
    }
}

pub fn config_path() -> PathBuf {
    std::env::current_exe()
        .expect("executable path")
        .with_file_name("settings.json")
}

// The EXE directory owns the profile. Never mirror it back into AppData.
pub fn portable_config() -> PathBuf {
    let target = config_path();
    if !target.exists() {
        let data = Settings::default();
        // A read-only directory must not silently redirect writes elsewhere.
        if data.save(&target).is_err() {
            // This startup warning precedes the main window.
            unsafe {
                use windows_sys::{Win32::UI::WindowsAndMessaging::*, core::w};
                MessageBoxW(
                    std::ptr::null_mut(),
                    wide_msg!(ReadOnly),
                    w!("Popik"),
                    MB_ICONWARNING,
                );
            }
        }
    }
    target
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Plan {
    #[default]
    Auto,
    Manual,
    Every(u16),
    Daily(u16),
}

impl Plan {
    pub fn label(self) -> String {
        match self {
            Self::Auto => crate::i18n::Msg::Auto.text().into(),
            Self::Manual => crate::i18n::Msg::Manual.text().into(),
            Self::Every(n) if n.is_multiple_of(60) => msg_format!(Hours, n / 60),
            Self::Every(n) => msg_format!(Minutes, n),
            Self::Daily(n) => msg_format!(Daily, n / 60, n % 60),
        }
    }
}
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub remember_position: bool,
    pub positions: [Option<[i32; 2]>; 2],
    pub file_window: FileWindow,
    pub language: crate::i18n::Language,
    pub keys: crate::keys::Keys,
    pub commands: crate::launcher::Commands,
    pub mode: Mode,
    pub companion: Companion,
    pub managers: Managers,
    pub folders: Vec<PathBuf>,
    pub excluded: Vec<PathBuf>,
    pub include_qq_group_images: bool,
    // Query preference only. Keep snapshots and watchers independent of it.
    pub search_min_bytes: u64,
    pub priorities: crate::search::priority::Rules,
    pub schedules: Vec<(PathBuf, Plan)>,
    pub disabled_roots: Vec<PathBuf>,
    pub favorites: Vec<crate::favorites::Favorite>,
    pub show_windows: bool,
}
pub type Shared = Arc<RwLock<Arc<Settings>>>;
impl Settings {
    pub fn plan(&self, path: &Path) -> Plan {
        self.schedules
            .iter()
            .find(|(p, _)| p == path)
            .map_or(Plan::Auto, |(_, v)| *v)
    }
    pub fn set_plan(&mut self, path: PathBuf, plan: Plan) {
        self.schedules.retain(|(p, _)| *p != path);
        if plan != Plan::Auto {
            self.schedules.push((path, plan));
        }
    }
    pub fn same_index(&self, other: &Self) -> bool {
        self.folders == other.folders
            && self.excluded == other.excluded
            && self.include_qq_group_images == other.include_qq_group_images
            && self.disabled_roots == other.disabled_roots
    }
    pub fn load(p: &Path) -> Self {
        if let Ok(bytes) = fs::read(p) {
            if let Some(mut s) = serde_json::from_slice::<Self>(&bytes).ok()
                && s.folders
                    .iter()
                    .chain(&s.excluded)
                    .chain(&s.disabled_roots)
                    .all(|p| p.is_absolute())
                && s.favorites.iter().all(|f| f.path.is_absolute())
            {
                s.schedules.retain(|(p, plan)| {
                    p.is_absolute()
                        && matches!(
                            plan,
                            Plan::Manual | Plan::Every(1..=10080) | Plan::Daily(0..=1439)
                        )
                });
                if !s.keys.valid() {
                    s.keys = Default::default();
                }
                return s;
            }
            // Do not silently turn jumping back on when a saved policy is invalid.
            return Self {
                managers: Managers::disabled(),
                ..Default::default()
            };
        }
        let mut s = Self::default();
        if fs::read_to_string(p.with_file_name("search-mode.txt"))
            .unwrap_or_default()
            .trim()
            == "files"
        {
            s.mode = Mode::Files;
        }
        s
    }
    pub fn save(&self, p: &Path) -> io::Result<()> {
        if let Some(d) = p.parent() {
            fs::create_dir_all(d)?;
        }
        let tmp = p.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, p)
    }
}

#[cfg(test)]
#[test]
fn persisted_settings_and_migration() {
    let dir = std::env::temp_dir().join(format!("popik-config-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let p = dir.join("settings.json");
    let old = dir.join("search-mode.txt");
    fs::write(&old, "files").unwrap();
    let mut s = Settings::load(&p);
    assert_eq!(s.mode, Mode::Files);
    assert_eq!(s.companion, Companion::default());
    let legacy: Settings = serde_json::from_str(r#"{"mode":"Files"}"#).unwrap();
    assert_eq!(legacy.companion.mode, Mode::Quick);
    assert_eq!(legacy.search_min_bytes, 0);
    s.search_min_bytes = 4096;
    assert_eq!(legacy.language, crate::i18n::Language::ZhCn);
    assert_eq!(s.file_window, FileWindow::AutoHide);
    s.file_window = FileWindow::Topmost;
    s.remember_position = true;
    s.positions = [Some([-10, 200]), Some([100, 100])];
    s.language = crate::i18n::Language::En;
    s.companion.enabled = false;
    s.show_windows = true;
    s.add_favorite(r"D:\实验\测试.txt".into(), false).unwrap();
    s.add_favorite(r"D:\实验".into(), true).unwrap();
    s.managers.explorer = false;
    s.set_plan(r"D:\资料".into(), Plan::Daily(1023));
    s.folders.push(r"D:\资料".into());
    s.excluded.push(r"D:\资料\不收录".into());
    s.disabled_roots.push(r"C:\Documents".into());
    s.save(&p).unwrap();
    assert_eq!(s, Settings::load(&p));
    s.managers.arke = false;
    s.save(&p).unwrap();
    assert_eq!(s, Settings::load(&p));
    fs::remove_file(p).unwrap();
    fs::remove_file(old).unwrap();
    fs::remove_dir(dir).unwrap();
}
