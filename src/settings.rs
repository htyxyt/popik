use crate::providers::Managers;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, RwLock};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize, Eq, PartialEq)]
pub enum WindowBehavior {
    #[default]
    AutoHide,
    KeepOpen,
    Topmost,
}
impl WindowBehavior {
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
        let data = Settings::new_profile();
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

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub remember_position: bool,
    pub positions: [Option<[i32; 2]>; 2],
    // Keep the old settings key so both layouts inherit existing preferences.
    #[serde(rename = "file_window")]
    pub window_behavior: WindowBehavior,
    pub language: crate::i18n::Language,
    pub keys: crate::keys::Keys,
    pub result_menu: ResultMenu,
    pub commands: crate::launcher::Commands,
    pub mode: Mode,
    pub companion: Companion,
    pub managers: Managers,
    pub jump_exceptions: Vec<PathBuf>,
    pub folders: Vec<PathBuf>,
    pub excluded: Vec<PathBuf>,
    // Query preference only. Keep snapshots and watchers independent of it.
    pub search_min_bytes: u64,
    pub filters: crate::search::filters::Filters,
    pub hide_categories: bool,
    pub allow_fullscreen: bool,
    pub priorities: crate::search::priority::Rules,
    pub schedules: Vec<(PathBuf, Plan)>,
    pub disabled_roots: Vec<PathBuf>,
    pub favorites: Vec<crate::favorites::Favorite>,
    pub show_windows: bool,
}
pub type Shared = Arc<RwLock<Arc<Settings>>>;
impl Settings {
    // Only new installations opt into the size filter. An absent field in an
    // older profile has the same meaning as an explicit zero.
    fn new_profile() -> Self {
        Self {
            search_min_bytes: 3 * 1024,
            ..Self::default()
        }
    }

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
    pub fn excepts(&self, image: &Path) -> bool {
        let key = image.to_string_lossy().replace('/', "\\").to_lowercase();
        self.jump_exceptions
            .iter()
            .any(|p| p.to_string_lossy().replace('/', "\\").to_lowercase() == key)
    }
    pub fn executable(path: &Path) -> bool {
        path.is_absolute()
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
    }
    pub fn same_index(&self, other: &Self) -> bool {
        self.folders == other.folders
            && self.excluded == other.excluded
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
                && s.jump_exceptions.iter().all(|p| Self::executable(p))
                && s.favorites.iter().all(|f| f.path.is_absolute())
            {
                s.filters.sanitize();
                s.schedules.retain(|(p, plan)| {
                    p.is_absolute()
                        && matches!(
                            plan,
                            Plan::Manual | Plan::Every(1..=10080) | Plan::Daily(0..=1439)
                        )
                });
                if !s.result_menu.valid() {
                    s.result_menu = ResultMenu::default();
                }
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
        let mut s = Self::new_profile();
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
    assert_eq!(s.search_min_bytes, 3072);
    assert!(!s.allow_fullscreen);
    s.allow_fullscreen = true;
    s.search_min_bytes = 0;
    s.save(&p).unwrap();
    assert_eq!(Settings::load(&p), s);
    assert_eq!(s.companion, Companion::default());
    let legacy: Settings = serde_json::from_str(r#"{"mode":"Files"}"#).unwrap();
    assert_eq!(legacy.companion.mode, Mode::Quick);
    assert_eq!(legacy.search_min_bytes, 0);
    assert!(!legacy.hide_categories && !legacy.allow_fullscreen);
    s.hide_categories = true;
    assert!(legacy.jump_exceptions.is_empty());
    s.jump_exceptions.push(r"D:\工具\Editor.exe".into());
    assert!(s.excepts(Path::new("d:/工具/EDITOR.EXE")));
    assert!(!s.excepts(Path::new("d:/其他/Editor.exe")));
    assert!(s.same_index(&legacy));
    assert_eq!(legacy.filters, Default::default());
    s.filters
        .put(crate::search::filters::Field::Extension, None, ".tmp, bak")
        .unwrap();
    s.filters
        .put(crate::search::filters::Field::Keyword, None, "草稿")
        .unwrap();
    s.filters
        .put(
            crate::search::filters::Field::Pattern,
            None,
            r"^报告\d+\.txt$",
        )
        .unwrap();
    let previous: Settings = serde_json::from_str(
        r#"{"file_window":"KeepOpen","filters":{"office_locks":true,"downloads":true,"extensions":["tmp"]}}"#,
    ).unwrap();
    assert_eq!(previous.window_behavior, WindowBehavior::KeepOpen);
    assert_eq!(
        previous
            .filters
            .list(crate::search::filters::Field::Extension),
        ["tmp"]
    );
    let saved = serde_json::to_value(&previous).unwrap();
    assert_eq!(saved["file_window"], "KeepOpen");
    assert!(saved["filters"].get("office_locks").is_none());
    assert!(saved["filters"].get("downloads").is_none());
    assert!(s.same_index(&legacy));
    s.search_min_bytes = 4096;
    assert_eq!(legacy.language, crate::i18n::Language::ZhCn);
    assert_eq!(s.window_behavior, WindowBehavior::AutoHide);
    s.window_behavior = WindowBehavior::Topmost;
    s.remember_position = true;
    s.positions = [Some([-10, 200]), Some([100, 100])];
    s.language = crate::i18n::Language::En;
    s.companion.enabled = false;
    s.show_windows = true;
    s.add_favorite(r"D:\实验\测试.txt".into(), false).unwrap();
    s.add_favorite(r"D:\实验".into(), true).unwrap();
    s.managers.explorer = false;
    s.set_plan(r"D:\资料".into(), Plan::Daily(1023));
    s.set_plan(r"D:\示例".into(), Plan::Every(10080));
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

#[derive(Debug, Clone, Copy, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize, Hash)]
pub enum Placement {
    Top,
    List,
    More,
}
// Shell command offsets are valid only for one IContextMenu. Persist a canonical
// verb and its last label instead. The label is never used to invoke a command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MenuCommand {
    Builtin(i32),
    Windows { verb: String, label: String },
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResultMenu(pub Vec<(MenuCommand, Placement)>);
impl Default for ResultMenu {
    fn default() -> Self {
        use Placement::*;
        Self(
            [
                (4, Top),
                (5, Top),
                (7, Top),
                (9, Top),
                (2, List),
                (3, List),
                (8, List),
                (6, List),
                (10, List),
            ]
            .into_iter()
            .map(|(id, p)| (MenuCommand::Builtin(id), p))
            .collect(),
        )
    }
}
impl ResultMenu {
    pub fn valid(&self) -> bool {
        let mut ids = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for (entry, _) in &self.0 {
            match entry {
                MenuCommand::Builtin(id) => ids.push(*id),
                MenuCommand::Windows { verb, label } => {
                    if verb.is_empty()
                        || label.is_empty()
                        || !seen.insert(verb.to_ascii_lowercase())
                    {
                        return false;
                    }
                }
            }
        }
        ids.sort_unstable();
        ids == [2, 3, 4, 5, 6, 7, 8, 9, 10]
            && self.0.windows(2).all(|p| p[0].1 <= p[1].1)
            && self.0.iter().filter(|v| v.1 == Placement::Top).count() <= 4
    }
    pub fn include(&mut self, available: &[MenuCommand]) {
        for cmd in available {
            if let MenuCommand::Windows { verb, .. } = cmd
                && !self
                    .0
                    .iter()
                    .any(|(c, _)| matches!(c,MenuCommand::Windows{verb:v,..} if v==verb))
            {
                self.0.push((cmd.clone(), Placement::More));
            }
        }
    }
    // 'before' is a slot in the original list, before removing the source.
    pub fn relocate(&mut self, from: usize, p: Placement, before: usize) -> usize {
        let (cmd, _) = self.0.remove(from);
        let start = self.0.partition_point(|v| v.1 < p);
        let end = self.0.partition_point(|v| v.1 <= p);
        let mut to = before
            .saturating_sub(usize::from(from < before))
            .clamp(start, end);
        if p == Placement::Top && end == 4 {
            self.0[3].1 = Placement::List;
            to = to.min(3);
        }
        self.0.insert(to, (cmd, p));
        to
    }
}
#[test]
fn result_menu_pins_preserve_all_commands() {
    use MenuCommand::*;
    let mut m = ResultMenu::default();
    assert_eq!(m.relocate(6, Placement::Top, usize::MAX), 3);
    assert_eq!(m.0[3].0, Builtin(8));
    assert_eq!(m.0[4], (Builtin(9), Placement::List));
    assert_eq!(m.relocate(3, Placement::Top, 2), 2);
    assert_eq!(m.relocate(2, Placement::More, usize::MAX), 8);
    assert!(m.valid());
    let windows = Windows {
        verb: "print".into(),
        label: "Print".into(),
    };
    m.include(&[windows.clone(), windows.clone()]);
    assert_eq!(m.0.len(), 10);
    assert_eq!(m.relocate(9, Placement::Top, 0), 0);
    assert_eq!(m.0[0].0, windows);
    let json = serde_json::to_string(&m).unwrap();
    assert_eq!(m, serde_json::from_str::<ResultMenu>(&json).unwrap());
    for i in 0..10 {
        for p in [Placement::Top, Placement::List, Placement::More] {
            for j in 0..=10 {
                m.relocate(i, p, j);
                assert!(m.valid());
            }
        }
    }
    m.0[0] = m.0[1].clone();
    assert!(!m.valid());
}
