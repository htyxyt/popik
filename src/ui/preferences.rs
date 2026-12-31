use super::*;
use crate::search::priority::Level;
use crate::settings::Settings;
use std::path::PathBuf;
pub(super) struct Form {
    pub index: Option<usize>,
    pub path: PathBuf,
}

#[derive(Default)]
pub(super) struct Draft {
    pub data: Settings,
    // Presentation order only. Keep the stored rules untouched when navigating.
    pub priority_order: Vec<usize>,
    pub frame: SettingsFrame,
    pub sample: Vec<settings::MenuCommand>,
    pub sample_type: Option<String>,
    pub fetching: Option<std::sync::mpsc::Receiver<Vec<settings::MenuCommand>>>,
    pub sampled: bool,
    pub form: Option<Form>,
    pub recording: Option<usize>,
    pub companion: bool,
    pub page: Page,
    pub focus: usize,
    pub scroll_y: i32,
    pub goal: i32,
    pub favorite_files: bool,
    pub sources: Arc<Vec<PathBuf>>,
    pub excluding: bool,
    pub positions: [(usize, i32); TABS.len()],
    pub finder: Option<finder::Finder>,
    pub error: Option<&'static str>,
}
pub(super) mod finder;

impl Draft {
    pub fn changed(&self, page: Page, saved: &Settings) -> bool {
        let data = &self.data;
        match page {
            Page::About => false,
            Page::Layout => data.mode != saved.mode || data.companion != saved.companion,
            Page::Behavior => {
                data.file_window != saved.file_window
                    || data.remember_position != saved.remember_position
            }
            Page::Results => {
                data.search_min_bytes != saved.search_min_bytes
                    || data.priorities != saved.priorities
            }
            Page::Folders => !data.same_index(saved) || data.schedules != saved.schedules,
            Page::Exceptions => data.jump_exceptions != saved.jump_exceptions,
            Page::Managers => data.managers != saved.managers,
            Page::Menu => data.result_menu != saved.result_menu,
            Page::Keys => data.keys != saved.keys,
            Page::Commands => data.commands != saved.commands,
            Page::Favorites => {
                data.favorites != saved.favorites || data.show_windows != saved.show_windows
            }
        }
    }
    fn navigate(&mut self, page: Page) {
        self.positions[self.page as usize] = (self.focus, self.scroll_y);
        self.page = page;
        if page == Page::Results {
            self.group_rules();
        }
        let (focus, scroll) = self.positions[page as usize];
        self.focus = focus.min(self.count().saturating_sub(1));
        self.scroll_y = scroll.min(self.limit());
        self.goal = self.scroll_y;
    }

    fn add_commands(&mut self, entries: Vec<settings::MenuCommand>) {
        for entry in entries {
            if let settings::MenuCommand::Windows { verb, .. } = &entry
                && !self
                    .sample
                    .iter()
                    .any(|c| matches!(c,settings::MenuCommand::Windows{verb:v,..} if v==verb))
            {
                self.sample.push(entry);
            }
        }
    }
    pub fn menu(&self) -> settings::ResultMenu {
        let mut menu = self.data.result_menu.clone();
        menu.include(&self.sample);
        menu
    }
    pub fn favorites(&self) -> impl Iterator<Item = (usize, &crate::favorites::Favorite)> {
        self.data
            .favorites
            .iter()
            .enumerate()
            .filter(|(_, f)| f.folder != self.favorite_files)
    }
    pub fn minimum_label(&self) -> String {
        minimum_label(self.data.search_min_bytes)
    }
    pub fn fixed(&self) -> usize {
        if self.page != Page::Folders || self.excluding {
            0
        } else {
            self.sources.len()
        }
    }
    pub fn index_path(&self, i: usize) -> &std::path::Path {
        if self.excluding {
            &self.data.excluded[i]
        } else if i < self.fixed() {
            &self.sources[i]
        } else {
            &self.data.folders[i - self.fixed()]
        }
    }
    pub fn included(&self, i: usize) -> bool {
        self.page == Page::Folders && !self.excluding && i < self.count()
    }
    pub fn can_scan(&self, i: usize, busy: bool, saved: &Settings) -> bool {
        !busy
            && self.included(i)
            && self.data.same_index(saved)
            && !self
                .data
                .disabled_roots
                .iter()
                .any(|p| p == self.index_path(i))
    }
    pub fn count(&self) -> usize {
        match self.page {
            Page::Exceptions => self.data.jump_exceptions.len(),
            Page::Managers => crate::providers::ADAPTERS.len(),
            Page::Favorites => self.favorites().count(),
            Page::Results => self.data.priorities.0.len(),
            Page::Folders if self.excluding => self.data.excluded.len(),
            Page::Folders => self.fixed() + self.data.folders.len(),
            Page::Layout | Page::About => 0,
            Page::Behavior => WINDOW_OPTIONS.len(),
            Page::Commands => self.data.commands.0.len(),
            Page::Keys => keys::ROWS,
            Page::Menu => self.menu().0.len(),
        }
    }
    pub fn viewport(&self) -> (i32, i32, i32) {
        let (top, row, bottom) = match self.page {
            Page::Menu => (HEADER, 49, 12),
            Page::Managers => (HEADER, MANAGER_ROW, 10),
            Page::Keys => (HEADER, KEY_ROW, 10),
            Page::Folders => (INDEX_TOP, INDEX_ROW, 40),
            Page::Results => (INDEX_TOP, INDEX_ROW, 10),
            _ => (HEADER, LIST_ROW, 10),
        };
        let reserve = if self.error.is_some() { 40 } else { bottom };
        (
            top,
            row,
            self.frame.height - top - reserve - self.frame.footer(),
        )
    }
    fn group_rules(&mut self) {
        let rules = &self.data.priorities.0;
        self.priority_order.clear();
        self.priority_order.extend(0..rules.len());
        self.priority_order.sort_by_key(|&i| rules[i].level);
    }
    pub fn move_rule(&mut self, right: bool) {
        let Some(&index) = self.priority_order.get(self.focus) else {
            return;
        };
        let current = self.data.priorities.0[index].level as usize;
        let next = if right {
            current + 1
        } else {
            current.saturating_sub(1)
        };
        if let Some(&level) = Level::ALL.get(next) {
            self.action(Target::Level(self.focus, level));
        }
    }
    pub fn limit(&self) -> i32 {
        let (_, row, height) = self.viewport();
        (self.count() as i32 * row - height).max(0)
    }
    pub fn wheel(&mut self, delta: i32) -> bool {
        if self.form.is_some()
            || !(self.page.collection() || matches!(self.page, Page::Managers | Page::Keys))
        {
            return false;
        }
        self.goal = (self.goal - delta).clamp(0, self.limit());
        self.goal != self.scroll_y
    }
    pub fn animate(&mut self) -> bool {
        let diff = self.goal - self.scroll_y;
        self.scroll_y += if diff.abs() <= 3 { diff } else { diff / 3 };
        self.scroll_y != self.goal
    }
    pub fn step(&mut self, by: i32) {
        self.focus =
            (self.focus as i32 + by).clamp(0, self.count().saturating_sub(1) as i32) as usize;
        if self.page == Page::Results {
            return;
        }
        let (_, row, h) = self.viewport();
        let y = self.focus as i32 * row;
        self.scroll_y = self.scroll_y.clamp(y + row - h, y).clamp(0, self.limit());
        self.goal = self.scroll_y;
    }
    fn reveal_rule(&mut self, index: usize) {
        self.group_rules();
        self.focus = self
            .priority_order
            .iter()
            .position(|&i| i == index)
            .unwrap();
        self.step(0);
    }
    pub fn action(&mut self, t: Target) {
        self.goal = self.scroll_y;
        if matches!(t, Target::Excluded(_) | Target::FavoriteFiles(_)) {
            self.goal = 0;
            self.scroll_y = 0;
        }
        self.error = None;
        self.recording = None;
        match t {
            Target::Language(language) => {
                self.data.language = language;
                crate::i18n::set(language);
            }
            Target::Behavior(i) if i < WINDOW_OPTIONS.len() => {
                self.focus = i;
                if i < 2 {
                    self.data.remember_position = i == 1;
                } else {
                    self.data.file_window = settings::FileWindow::MODES[i - 2];
                }
            }
            Target::Tab(p) => self.navigate(p),
            Target::Plan(i, plan) if self.included(i) => {
                let path = self.index_path(i).to_owned();
                self.data.set_plan(path, plan);
                self.focus = i;
            }
            Target::Excluded(excluding) if self.page == Page::Folders => {
                self.excluding = excluding;
                self.focus = 0;
            }
            Target::Level(i, level) if self.page == Page::Results => {
                if let Some(&index) = self.priority_order.get(i) {
                    self.data.priorities.0[index].level = level;
                    self.reveal_rule(index);
                }
            }
            Target::Toggle(i) if self.page == Page::Folders && i < self.fixed() => {
                let path = &self.sources[i];
                let list = &mut self.data.disabled_roots;
                if let Some(n) = list.iter().position(|p| p == path) {
                    list.remove(n);
                } else {
                    list.push(path.clone());
                }
                self.focus = i;
            }
            Target::Remove(i) if matches!(self.page, Page::Folders | Page::Results) => {
                let n = self.fixed();
                if i >= n && i < self.count() {
                    if self.page == Page::Results {
                        self.data.priorities.0.remove(self.priority_order[i]);
                        self.group_rules();
                        self.focus = i;
                    } else if self.excluding {
                        self.data.excluded.remove(i);
                    } else {
                        let path = self.data.folders.remove(i - n);
                        self.data.set_plan(path, settings::Plan::Auto);
                    }
                    self.step(0);
                }
            }
            Target::Record(i) if self.page == Page::Keys && i < keys::LABELS.len() => {
                self.recording = Some(i);
                self.focus = i;
            }
            Target::Reset if self.page == Page::Results => {
                self.data.priorities = Default::default();
                self.group_rules();
                self.focus = 0;
                self.step(0);
            }
            Target::ListFocus(i)
                if matches!(self.page, Page::Menu | Page::Results) && i < self.count() =>
            {
                self.focus = i
            }
            Target::DropCommand(i, p, slot) if self.page == Page::Menu && i < self.count() => {
                let mut m = self.menu();
                self.focus = m.relocate(i, p, slot);
                m.0.truncate((self.focus + 1).max(
                    self.data.result_menu.0.len() + usize::from(i >= self.data.result_menu.0.len()),
                ));
                self.data.result_menu = m;
            }
            Target::Shift(i, down) if self.page == Page::Menu && i < self.count() => {
                let mut m = self.menu();
                self.focus = m.shift(i, down);
                m.0.truncate((self.focus.max(i) + 1).max(self.data.result_menu.0.len()));
                self.data.result_menu = m;
            }
            Target::Reset if self.page == Page::Menu => {
                self.data.result_menu = Default::default();
                self.focus = 0;
            }
            Target::Reset if self.page == Page::Keys => self.data.keys = Default::default(),
            Target::Remove(i) if self.page == Page::Exceptions && i < self.count() => {
                self.data.jump_exceptions.remove(i);
                self.step(0);
            }
            Target::Remove(i) if self.page == Page::Commands && i < self.count() => {
                self.data.commands.0.remove(i);
                self.step(0);
            }
            Target::Toggle(i) if self.page == Page::Managers && i < self.count() => {
                self.focus = i;
                self.data.managers.toggle(i);
            }
            Target::FavoriteFiles(files) => {
                self.favorite_files = files;
                self.focus = 0;
            }
            Target::Toggle(0) if self.page == Page::Favorites => {
                self.data.show_windows = !self.data.show_windows
            }
            Target::Remove(i) if self.page == Page::Favorites => {
                let index = self.favorites().nth(i).map(|(index, _)| index);
                if let Some(index) = index {
                    self.data.favorites.remove(index);
                    self.step(0);
                }
            }
            Target::Toggle(0) if self.page == Page::Layout => {
                self.data.companion.enabled = !self.data.companion.enabled;
            }
            Target::Choice(attached, mode) => {
                self.companion = attached;
                if attached {
                    self.data.companion.mode = mode;
                } else {
                    self.data.mode = mode;
                }
            }
            _ => {}
        }
    }
    pub fn add(&mut self, path: PathBuf) -> Result<(), &'static str> {
        if self.page == Page::Exceptions {
            if !Settings::executable(&path) {
                return Err(crate::i18n::Msg::AimError.text());
            }
            if self.data.excepts(&path) {
                return Err(crate::i18n::Msg::DuplicateApp.text());
            }
            self.data.jump_exceptions.push(path);
        } else if self.page == Page::Favorites {
            self.data.add_favorite(path, !self.favorite_files)?;
        } else if matches!(self.page, Page::Folders | Page::Results) {
            let same = |p: &PathBuf| {
                p.to_string_lossy().to_lowercase() == path.to_string_lossy().to_lowercase()
            };
            if !path.is_absolute() {
                return Err(crate::i18n::Msg::PickFolder.text());
            }
            if self.page == Page::Results {
                let index = self
                    .data
                    .priorities
                    .add(path.to_string_lossy().into_owned());
                self.reveal_rule(index);
                return Ok(());
            }
            if !self.excluding && self.sources.iter().any(same) {
                return Err(crate::i18n::Msg::EnableFolder.text());
            }
            let list = if self.excluding {
                &mut self.data.excluded
            } else {
                &mut self.data.folders
            };
            if list.iter().any(same) {
                return Err(crate::i18n::Msg::DuplicateFolder.text());
            }
            list.push(path);
        } else {
            return Ok(());
        }
        self.focus = self.count() - 1;
        self.step(0);
        Ok(())
    }
}

impl Ui {
    pub fn draft(&mut self) -> &mut Draft {
        self.preferences.as_mut().expect("preferences open")
    }
}

pub(super) fn add(h: HWND, file_rule: bool) {
    let (folders, favorite, excluding, priority, program) = ui(|u| {
        u.picking = true;
        let d = u.draft();
        let favorite = d.page == Page::Favorites;
        (
            matches!(d.page, Page::Folders | Page::Results) && !file_rule
                || favorite && !d.favorite_files,
            favorite,
            d.page == Page::Folders && d.excluding,
            d.page == Page::Results,
            d.page == Page::Exceptions,
        )
    });
    // The modal picker pumps messages. Do not hold RefCell borrows across Show.
    let result = pick(h, folders, favorite, program, excluding, priority, false);
    ui(|u| {
        u.picking = false;
        if let Some(d) = u.preferences.as_mut() {
            d.error = match result {
                Ok(Some(p)) => d.add(p).err(),
                Ok(None) => None,
                Err(_) => Some(crate::i18n::Msg::PickerError.text()),
            };
        }
    });
}

fn pick(
    h: HWND,
    folders: bool,
    favorite: bool,
    program: bool,
    excluding: bool,
    priority: bool,
    sample: bool,
) -> windows::core::Result<Option<PathBuf>> {
    use windows::{
        Win32::{
            Foundation::{ERROR_CANCELLED, HWND as Window},
            System::Com::*,
            UI::Shell::*,
        },
        core::{HRESULT, w},
    };
    // The owner lives on this COM STA. Shell allocates the returned path with CoTaskMemAlloc.
    unsafe {
        let picker: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        let mut flags =
            picker.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_DONTADDTORECENT | FOS_NOCHANGEDIR;
        if sample {
            if folders {
                flags |= FOS_PICKFOLDERS;
            }
            picker.SetTitle(windows::core::PCWSTR(
                wide(
                    if folders {
                        crate::i18n::Msg::SampleDir
                    } else {
                        crate::i18n::Msg::SampleFile
                    }
                    .text(),
                )
                .as_ptr(),
            ))?;
        } else if priority {
            if folders {
                flags |= FOS_PICKFOLDERS;
            }
            picker.SetTitle(wide_msg!(PickPriority))?;
        } else if program {
            picker.SetFileTypes(&[Common::COMDLG_FILTERSPEC {
                pszName: wide_msg!(Apps),
                pszSpec: w!("*.exe"),
            }])?;
            picker.SetTitle(wide_msg!(ChooseApp))?;
        } else if folders {
            flags |= FOS_PICKFOLDERS;
            picker.SetTitle(if favorite {
                wide_msg!(StarFolder)
            } else if excluding {
                wide_msg!(PickExclude)
            } else {
                wide_msg!(PickIndex)
            })?;
        } else {
            picker.SetTitle(wide_msg!(StarFile))?;
        }
        picker.SetOptions(flags)?;
        if let Err(e) = picker.Show(Some(Window(h))) {
            if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
                return Ok(None);
            }
            return Err(e);
        }
        let path = picker.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let value = path.to_string();
        CoTaskMemFree(Some(path.0.cast()));
        Ok(Some(PathBuf::from(value?)))
    }
}
pub(super) unsafe fn form(h: HWND, t: Target) {
    let field = ui(|u| u.keyword);
    if t == Target::Browse {
        ui(|u| u.picking = true);
        let result = pick(h, false, false, true, false, false, false);
        ui(|u| {
            u.picking = false;
            let d = u.draft();
            match result {
                Ok(Some(path)) => {
                    d.form.as_mut().unwrap().path = path;
                    d.error = None;
                }
                Err(_) => d.error = Some(crate::i18n::Msg::AppPickerError.text()),
                _ => {}
            }
        });
        SetFocus(field);
    } else if matches!(t, Target::Back | Target::Confirm) {
        let mut buf = [0u16; 128];
        let n = GetWindowTextW(field, buf.as_mut_ptr(), 128);
        let word = String::from_utf16_lossy(&buf[..n as usize]);
        let done = ui(|u| {
            let d = u.draft();
            let form = d.form.as_ref().unwrap();
            if t == Target::Confirm {
                if let Err(e) = d.data.commands.put(form.index, &word, form.path.clone()) {
                    d.error = Some(e);
                    return false;
                }
                d.focus = form.index.unwrap_or(d.count() - 1);
                d.step(0);
            }
            d.form = None;
            d.error = None;
            true
        });
        if done {
            ShowWindow(field, SW_HIDE);
            SetFocus(h);
        }
    } else {
        let word = ui(|u| {
            let d = u.draft();
            let index = if let Target::Edit(i) = t {
                Some(i)
            } else {
                None
            };
            let a = index.map(|i| d.data.commands.0[i].clone());
            d.form = Some(Form {
                index,
                path: a.as_ref().map(|a| a.path.clone()).unwrap_or_default(),
            });
            d.error = None;
            a.map(|a| a.keyword).unwrap_or_default()
        });
        scale::controls();
        SetWindowTextW(field, wide(&word).as_ptr());
        ShowWindow(field, SW_SHOW);
        SetFocus(field);
        SendMessageW(field, EM_SETSEL, 0, -1);
    }
    InvalidateRect(h, null_mut(), 0);
}

#[test]
fn independent_companion_controls() {
    let mut d = Draft::default();
    d.action(Target::Choice(true, Mode::Files));
    assert_eq!(
        (d.data.mode, d.data.companion.mode),
        (Mode::Quick, Mode::Files)
    );
    d.action(Target::Toggle(0));
    assert!(!d.data.companion.enabled);
    d.action(Target::Choice(false, Mode::Quick));
    assert_eq!(d.data.companion.mode, Mode::Files);
}
#[test]
fn scroll_limits_and_keyboard_selection() {
    let mut d = Draft::default();
    d.action(Target::Tab(Page::Managers));
    assert!(d.wheel(-117));
    assert!(d.animate());
    assert_eq!(d.scroll_y, 39);
    while d.animate() {}
    for i in 0..d.count() {
        d.step(i as i32 - d.focus as i32);
        let y = MANAGER_ROW * i as i32 - d.scroll_y;
        assert!(y >= 0 && y + MANAGER_ROW <= d.viewport().2);
        d.action(Target::Toggle(i));
        assert!(!d.data.managers.enabled(i));
    }
    assert!(!d.wheel(-120));
    d.action(Target::Tab(Page::Folders));
    d.sources = Arc::new(vec![r"C:\默认目录".into()]);
    for i in 0..6 {
        d.add(PathBuf::from(format!(r"D:\素材 {i}"))).unwrap();
    }
    assert_eq!(d.scroll_y, d.limit());
    assert!(d.wheel(500));
    while d.animate() {}
    assert_eq!(d.scroll_y, 0);
    d.action(Target::Remove(1));
    assert_eq!(d.data.folders[0], PathBuf::from(r"D:\素材 1"));
}
#[test]
fn favorites_edit_separate_groups() {
    let mut d = Draft::default();
    d.action(Target::Tab(Page::Favorites));
    d.add(r"D:\资料".into()).unwrap();
    d.action(Target::FavoriteFiles(true));
    assert_eq!(d.count(), 0);
    d.add(r"D:\资料\说明.txt".into()).unwrap();
    d.action(Target::Toggle(0));
    assert!(d.data.show_windows);
    d.action(Target::Remove(0));
    assert_eq!(d.count(), 0);
    d.action(Target::FavoriteFiles(false));
    assert!(d.favorites().next().unwrap().1.folder);
}

#[test]
fn folder_plans_and_manual_scans_follow_the_saved_scope() {
    use settings::Plan;
    let mut d = Draft {
        page: Page::Folders,
        sources: Arc::new(vec![r"C:\Docs".into()]),
        ..Default::default()
    };
    let saved = d.data.clone();
    assert!(d.can_scan(0, false, &saved));
    assert!(!d.can_scan(0, true, &saved));
    assert!(!d.can_scan(1, false, &saved));
    for next in [
        Plan::Every(10080),
        Plan::Daily(1439),
        Plan::Daily(0),
        Plan::Manual,
        Plan::Auto,
    ] {
        d.action(Target::Plan(0, next));
        assert_eq!(d.data.plan(d.index_path(0)), next);
        assert!(d.can_scan(0, false, &saved));
    }
    assert_eq!(d.data, saved);
    d.action(Target::Toggle(0));
    assert!(!d.can_scan(0, false, &d.data));
    d.action(Target::Toggle(0));
    d.add(r"D:\Lab".into()).unwrap();
    assert!(!d.can_scan(0, false, &saved));
    d.action(Target::Plan(1, Plan::Every(10)));
    assert_eq!(d.data.plan(d.index_path(1)), Plan::Every(10));
    assert!(d.can_scan(1, false, &d.data));
    d.action(Target::Remove(1));
    assert_eq!(d.data, saved);
    d.action(Target::Tab(Page::Results));
    assert!(!d.can_scan(0, false, &saved));
    d.action(Target::Tab(Page::Folders));
    d.action(Target::Excluded(true));
    assert!(!d.can_scan(0, false, &saved));
}

#[test]
fn index_actions_keep_exclusions_separate() {
    let mut d = Draft {
        page: Page::Folders,
        sources: Arc::new(vec![r"C:\Desktop".into()]),
        ..Default::default()
    };
    let saved = d.data.clone();
    d.data.search_min_bytes = 1024;
    assert!(saved.same_index(&d.data));
    assert_eq!(d.minimum_label(), "1 KiB");
    d.action(Target::Tab(Page::Results));
    assert_eq!(d.page, Page::Results);
    d.add(r"D:\Reports".into()).unwrap();
    assert_eq!(d.data.priorities.0[0].level, Level::High);
    d.action(Target::Level(0, Level::Hide));
    assert_eq!(d.priority_order[d.focus], 0);
    d.move_rule(false);
    assert_eq!(d.data.priorities.0[0].level, Level::Low);
    assert_eq!(d.priority_order[d.focus], 0);
    assert!(saved.same_index(&d.data));
    d.action(Target::Remove(d.focus));
    assert_eq!(d.data.priorities, saved.priorities);
    d.action(Target::Tab(Page::Folders));
    d.action(Target::Toggle(0));
    assert_eq!(d.data.disabled_roots.len(), 1);
    d.action(Target::Toggle(0));
    assert!(d.data.disabled_roots.is_empty());
    d.add(r"D:\实验".into()).unwrap();
    assert!(d.add(r"d:\实验".into()).is_err());
    d.action(Target::Excluded(true));
    assert!(d.excluding);
    assert_eq!(d.count(), 0);
    d.add(r"D:\实验\输出".into()).unwrap();
    d.action(Target::Remove(0));
    assert!(d.data.excluded.is_empty());
    d.action(Target::Excluded(false));
    assert_eq!(d.count(), 2);
    d.action(Target::Remove(1));
    assert_eq!(d.count(), 1);
}

pub(super) fn minimum_label(n: u64) -> String {
    match n {
        0 => crate::i18n::Msg::NoMinimum.text().into(),
        n if n.is_multiple_of(1 << 20) => format!("{} MiB", n >> 20),
        n if n.is_multiple_of(1024) => format!("{} KiB", n >> 10),
        _ => format!("{n} B"),
    }
}

pub(super) unsafe fn sample(h: HWND, folder: bool) {
    ui(|u| u.picking = true);
    let result = pick(h, folder, false, false, false, false, true).map(|path| {
        path.map(|p| {
            let kind = if folder {
                crate::i18n::Msg::SampleFolder.text().to_owned()
            } else {
                p.extension()
                    .map(|s| format!(".{}", s.to_string_lossy()))
                    .unwrap_or_else(|| crate::i18n::Msg::Files.text().to_owned())
            };
            (kind, shell_menu::sample(&p))
        })
    });
    ui(|u| {
        u.picking = false;
        let Some(d) = &mut u.preferences else {
            return;
        };
        match result {
            Ok(Some((name, Some(entries)))) => {
                d.sample_type = Some(name);
                d.add_commands(entries);
                d.focus = 0;
                d.error = None;
            }
            Ok(None) => {}
            _ => d.error = Some(crate::i18n::Msg::NoShell.text()),
        }
    });
}

pub(super) const COMMANDS_READY: u32 = WM_APP + 15;

// Query extensions once per settings session on their own STA. A closed draft
// drops its receiver, so an older worker cannot populate the next session.
pub(super) unsafe fn load_commands(h: HWND) {
    let Some(tx) = ui(|u| {
        let d = u.preferences.as_mut()?;
        if d.page != Page::Menu || d.fetching.is_some() || d.sampled {
            return None;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        d.fetching = Some(rx);
        Some(tx)
    }) else {
        return;
    };
    let hwnd = h as usize;
    std::thread::spawn(move || {
        use windows_sys::Win32::System::Ole::{OleInitialize, OleUninitialize};
        let mut list = Vec::new();
        if OleInitialize(null_mut()) >= 0 {
            let temp = std::env::temp_dir();
            // Use only a new, empty text file, our own program and a directory.
            // Never enumerate personal folders or execute a verb while sampling.
            let file = temp.join(format!(
                "Popik-{}-{}.txt",
                std::process::id(),
                windows_sys::Win32::System::Threading::GetCurrentThreadId()
            ));
            if let Ok(f) = std::fs::File::create_new(&file) {
                drop(f);
                list.extend(shell_menu::sample(&file).unwrap_or_default());
                let _ = std::fs::remove_file(file);
            }
            list.extend(shell_menu::sample(&temp).unwrap_or_default());
            if let Ok(exe) = std::env::current_exe() {
                list.extend(shell_menu::sample(&exe).unwrap_or_default());
            }
            OleUninitialize();
        }
        if tx.send(list).is_ok() {
            PostMessageW(hwnd as HWND, COMMANDS_READY, 0, 0);
        }
    });
}
pub(super) unsafe fn commands_ready(h: HWND) {
    ui(|u| {
        if let Some(d) = u.preferences.as_mut()
            && let Some(rx) = &d.fetching
            && let Ok(entries) = rx.try_recv()
        {
            d.add_commands(entries);
            d.fetching = None;
            d.sampled = true;
            InvalidateRect(h, null_mut(), 0);
        }
    });
}

#[test]
fn settings_pages_restore_selection_and_mark_only_changes() {
    let mut d = Draft::default();
    let saved = d.data.clone();
    for (i, (p, _, _)) in TABS.into_iter().enumerate() {
        assert_eq!(p as usize, i);
        assert!(!d.changed(p, &saved));
    }
    d.action(Target::Tab(Page::Managers));
    d.step(12);
    let scroll = d.scroll_y;
    assert!(scroll > 0);
    d.action(Target::Tab(Page::Folders));
    d.action(Target::Excluded(true));
    d.action(Target::Tab(Page::Results));
    d.add(r"D:\Reports".into()).unwrap();
    assert!(d.changed(Page::Results, &saved));
    assert!(!d.changed(Page::Folders, &saved));
    assert!(d.data.same_index(&saved));
    d.action(Target::Reset);
    assert!(!d.changed(Page::Results, &saved));
    d.action(Target::Tab(Page::Folders));
    assert!(d.excluding);
    d.action(Target::Tab(Page::Managers));
    assert_eq!((d.focus, d.scroll_y, d.goal), (12, scroll, scroll));
}

#[test]
fn settings_sidebar_and_list_fit_all_heights() {
    let mut d = Draft::default();
    for h in 512..=OPTIONS_H {
        let f = Layout::measure(Mode::Quick, true, 0, true, (900, h), (0, 0)).frame;
        let groups = TABS.iter().filter(|t| t.2.is_some()).count() as i32;
        let used = f.brand()
            + f.search_row()
            + groups * f.group()
            + TABS.len() as i32 * f.nav_row()
            + ABOUT_GAP
            + LANG_ROW
            + f.language();
        assert!(used <= f.height);
        assert!(!f.draggable(Page::Layout, false, 60, f.brand() + 16));
        for page in [Page::Folders, Page::Results, Page::Favorites] {
            assert!(!f.draggable(page, false, f.right() - 100, HEADER / 2));
        }
        assert!(!f.draggable(Page::Favorites, false, f.left() + 54, HEADER / 2));
        assert!(f.draggable(Page::Layout, false, f.left() + 65, HEADER / 2));
        d.frame = f;
        for (p, _, _) in TABS {
            d.page = p;
            d.error = Some("test");
            let (top, row, visible) = d.viewport();
            assert!(visible >= row * 2);
            if matches!(p, Page::Results | Page::Folders) {
                assert_eq!(top, HEADER + 56);
            } else if p.collection() || matches!(p, Page::Managers | Page::Keys) {
                assert_eq!(top, HEADER);
            }
            assert!(top + visible + 30 + 1 + f.footer() <= f.height);
        }
    }
}

pub(super) fn aimed_program(h: HWND, release: isize) -> Option<PathBuf> {
    let mut pt = POINT {
        x: release as i16 as i32,
        y: (release >> 16) as i16 as i32,
    };
    // Mouse capture supplies signed client coordinates, including on secondary monitors.
    // Window handles are borrowed only during this message. Never activate the target.
    let root = unsafe {
        if ClientToScreen(h, &mut pt) == 0 {
            return None;
        }
        GetAncestor(WindowFromPoint(pt), GA_ROOT)
    };
    if matches!(
        crate::providers::class(root).as_str(),
        "WorkerW" | "Progman" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
    ) {
        return None;
    }
    let pid = crate::providers::owner(root)?;
    if pid == std::process::id() {
        return None;
    }
    let path = crate::providers::process_path(root)?;
    (crate::providers::owner(root) == Some(pid)).then(|| path.into())
}

#[test]
fn jump_exceptions_edit_only_the_draft() {
    let mut d = Draft::default();
    let saved = d.data.clone();
    d.action(Target::Tab(Page::Exceptions));
    assert!(d.add("relative.exe".into()).is_err());
    assert!(d.add("C:/Demo/file.txt".into()).is_err());
    d.add("C:/Demo/host.exe".into()).unwrap();
    assert!(d.add("c:/demo/HOST.EXE".into()).is_err());
    assert!(d.changed(Page::Exceptions, &saved));
    assert!(d.data.same_index(&saved));
    d.action(Target::Remove(0));
    assert_eq!(d.data, saved);
}

#[test]
fn priority_moves_and_fixed_shortcuts_are_non_destructive() {
    let mut d = Draft::default();
    d.action(Target::Tab(Page::Results));
    let saved = d.data.priorities.clone();
    d.action(Target::Toggle(0));
    assert_eq!(d.data.priorities, saved);
    for level in Level::ALL {
        d.action(Target::Level(d.focus, level));
        assert_eq!(d.priority_order[d.focus], 0);
        assert_eq!(d.data.priorities.0[0].level, level);
        assert_eq!(d.data.priorities.0.len(), saved.0.len());
    }
    while d.count() > 0 {
        d.action(Target::Remove(d.focus));
    }
    d.move_rule(true);
    d.action(Target::Reset);
    assert_eq!(d.data.priorities, saved);
    d.action(Target::Tab(Page::Keys));
    for i in keys::LABELS.len()..keys::ROWS {
        d.action(Target::Record(i));
        assert!(d.recording.is_none());
    }
}
