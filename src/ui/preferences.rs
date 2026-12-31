use super::*;
use crate::i18n::Language;
use crate::settings::Settings;
use std::path::PathBuf;
pub(super) struct Form {
    pub index: Option<usize>,
    pub path: PathBuf,
}

#[derive(Default)]
pub(super) struct Draft {
    pub data: Settings,
    pub language_focus: Option<usize>,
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
    pub priority: bool,
    pub error: Option<&'static str>,
}
impl Draft {
    pub fn language_rows(&self) -> Option<(i32, std::ops::Range<usize>)> {
        let focus = self.language_focus?;
        let count = Language::ALL.len().min(LANG_VISIBLE);
        let first = focus
            .saturating_sub(count / 2)
            .min(Language::ALL.len() - count);
        Some((LANG_Y - 10 - LANG_ROW * count as i32, first..first + count))
    }
    pub fn step_language(&mut self, by: i32) {
        if let Some(i) = &mut self.language_focus {
            *i = i
                .saturating_add_signed(by as isize)
                .min(Language::ALL.len() - 1);
        }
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
        if self.excluding || self.priority {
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
    pub fn count(&self) -> usize {
        match self.page {
            Page::Managers => crate::providers::ADAPTERS.len(),
            Page::Favorites => self.favorites().count(),
            Page::Folders => {
                if self.priority {
                    self.data.priorities.0.len()
                } else if self.excluding {
                    self.data.excluded.len()
                } else {
                    self.fixed() + self.data.folders.len()
                }
            }
            Page::Layout => 0,
            Page::Behavior => WINDOW_ROWS.len(),
            Page::Commands => self.data.commands.0.len(),
            Page::Keys => keys::LABELS.len(),
        }
    }
    pub fn viewport(&self) -> (i32, i32, i32) {
        match self.page {
            Page::Managers => (MANAGER_TOP, MANAGER_ROW, 365),
            Page::Folders => (INDEX_TOP, INDEX_ROW, 280),
            _ => (LIST_TOP, LIST_ROW, 316),
        }
    }
    pub fn limit(&self) -> i32 {
        let (_, row, height) = self.viewport();
        (self.count() as i32 * row - height).max(0)
    }
    pub fn wheel(&mut self, delta: i32) -> bool {
        if self.form.is_some() || !(self.page.collection() || self.page == Page::Managers) {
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
        let (_, row, h) = self.viewport();
        let y = self.focus as i32 * row;
        self.scroll_y = self.scroll_y.clamp(y + row - h, y).clamp(0, self.limit());
        self.goal = self.scroll_y;
    }
    pub fn action(&mut self, t: Target) {
        self.goal = self.scroll_y;
        if matches!(
            t,
            Target::Tab(_) | Target::Priorities | Target::Excluded(_) | Target::FavoriteFiles(_)
        ) {
            self.goal = 0;
            self.scroll_y = 0;
        }
        self.language_focus = None;
        if t == Target::DismissLanguage {
            return;
        }
        self.error = None;
        self.recording = None;
        match t {
            Target::LanguageMenu => {
                self.language_focus = Language::ALL.iter().position(|&l| l == self.data.language);
            }
            Target::Language(language) => {
                self.data.language = language;
                crate::i18n::set(language);
            }
            Target::Behavior(i) if i < WINDOW_ROWS.len() => {
                self.focus = i;
                if i < 2 {
                    self.data.remember_position = i == 1;
                } else {
                    self.data.file_window = settings::FileWindow::MODES[i - 2];
                }
            }
            Target::Tab(p) => {
                self.page = p;
                self.focus = 0;
                self.companion = false;
            }
            Target::Priorities => {
                self.excluding = false;
                self.priority = true;
                self.focus = 0;
            }
            Target::Excluded(excluding) => {
                self.priority = false;
                self.excluding = excluding;
                self.focus = 0;
            }
            Target::Toggle(i) if self.page == Page::Folders && self.priority => {
                if let Some(rule) = self.data.priorities.0.get_mut(i) {
                    rule.enabled = !rule.enabled;
                    self.focus = i;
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
            Target::Remove(i) if self.page == Page::Folders => {
                let n = self.fixed();
                if i >= n && i < self.count() {
                    if self.priority {
                        self.data.priorities.0.remove(i);
                    } else if self.excluding {
                        self.data.excluded.remove(i);
                    } else {
                        let path = self.data.folders.remove(i - n);
                        self.data.set_plan(path, settings::Plan::Auto);
                    }
                    self.step(0);
                }
            }
            Target::Record(i) => {
                self.recording = Some(i);
                self.focus = i;
            }
            Target::Reset if self.page == Page::Folders && self.priority => {
                self.data.priorities = Default::default();
                self.focus = 0;
                self.step(0);
            }
            Target::Reset => self.data.keys = Default::default(),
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
        if self.page == Page::Favorites {
            self.data.add_favorite(path, !self.favorite_files)?;
        } else if self.page == Page::Folders {
            let same = |p: &PathBuf| {
                p.to_string_lossy().to_lowercase() == path.to_string_lossy().to_lowercase()
            };
            if !path.is_absolute() {
                return Err(crate::i18n::Msg::PickFolder.text());
            }
            if self.priority {
                self.focus = self
                    .data
                    .priorities
                    .add(path.to_string_lossy().into_owned());
                self.step(0);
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
    let (folders, favorite, excluding, priority) = ui(|u| {
        u.picking = true;
        let d = u.draft();
        let favorite = d.page == Page::Favorites;
        (
            d.page == Page::Folders && !file_rule || favorite && !d.favorite_files,
            favorite,
            d.page == Page::Folders && d.excluding,
            d.page == Page::Folders && d.priority,
        )
    });
    // The modal picker pumps messages. Do not hold RefCell borrows across Show.
    let result = pick(h, folders, favorite, false, excluding, priority);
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
        if priority {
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
        let result = pick(h, false, false, true, false, false);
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
fn language_selector_closes_without_selecting() {
    let mut d = Draft::default();
    for (page, _) in TABS {
        d.action(Target::Tab(page));
        d.action(Target::LanguageMenu);
        d.step_language(1);
        assert!(d.language_rows().unwrap().1.contains(&1));
        d.action(Target::DismissLanguage);
        assert_eq!(d.data.language, Language::ZhCn);
        assert!(d.language_rows().is_none());
    }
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
    d.action(Target::Priorities);
    assert!(d.priority && !d.excluding);
    d.add(r"D:\Reports".into()).unwrap();
    d.action(Target::Toggle(0));
    assert!(!d.data.priorities.0[0].enabled);
    assert!(saved.same_index(&d.data));
    d.action(Target::Remove(0));
    assert_eq!(d.data.priorities, saved.priorities);
    d.action(Target::Excluded(false));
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

// Native menus inherit keyboard navigation and scale with system DPI.
pub(super) unsafe fn schedule(h: HWND, i: usize) {
    use search::priority::Level;
    use settings::Plan;
    if ui(|u| u.draft().priority) {
        let Some(current) = ui(|u| u.draft().data.priorities.0.get(i).map(|r| r.level)) else {
            return;
        };
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        for (n, level) in Level::ALL.into_iter().enumerate() {
            AppendMenuW(
                menu,
                if current == level { MF_CHECKED } else { 0 },
                n + 1,
                wide(level.label()).as_ptr(),
            );
        }
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            h,
            null_mut(),
        );
        DestroyMenu(menu);
        if id > 0
            && let Some(&level) = Level::ALL.get(id as usize - 1)
        {
            ui(|u| {
                if let Some(d) = &mut u.preferences
                    && let Some(rule) = d.data.priorities.0.get_mut(i)
                {
                    rule.level = level;
                    rule.enabled = true;
                    d.focus = i;
                }
            });
        }
        return;
    }
    let Some((path, plan, can_update, last)) = ui(|u| {
        let d = u.preferences.as_ref()?;
        if d.excluding || i >= d.count() {
            return None;
        }
        let path = d.index_path(i).to_owned();
        let can_update = !u.busy
            && !d.data.disabled_roots.contains(&path)
            && d.data.same_index(&u.shared.read().unwrap());
        Some((
            path.clone(),
            d.data.plan(&path),
            can_update,
            u.index.last.get(&path).cloned(),
        ))
    }) else {
        return;
    };
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    let check = |on| if on { MF_CHECKED } else { 0 };
    AppendMenuW(
        menu,
        check(plan == Plan::Auto),
        1,
        wide(crate::i18n::Msg::AutoMenu.text()).as_ptr(),
    );
    AppendMenuW(
        menu,
        check(plan == Plan::Manual),
        2,
        wide(crate::i18n::Msg::Manual.text()).as_ptr(),
    );
    let intervals = CreatePopupMenu();
    for n in [5u16, 15, 30, 60, 120, 180, 360, 720, 1440, 10080] {
        let item = Plan::Every(n);
        AppendMenuW(
            intervals,
            check(plan == item),
            100 + n as usize,
            wide(&item.label()).as_ptr(),
        );
    }
    AppendMenuW(
        menu,
        MF_POPUP | check(matches!(plan, Plan::Every(_))),
        intervals as usize,
        wide(crate::i18n::Msg::Interval.text()).as_ptr(),
    );
    let daily = CreatePopupMenu();
    for hour in 0..24 {
        let times = CreatePopupMenu();
        for minute in [0, 15, 30, 45] {
            let n = hour * 60 + minute;
            AppendMenuW(
                times,
                check(plan == Plan::Daily(n)),
                20000 + n as usize,
                wide(&format!("{hour:02}:{minute:02}")).as_ptr(),
            );
        }
        AppendMenuW(
            daily,
            MF_POPUP | check(matches!(plan,Plan::Daily(t) if t/60==hour)),
            times as usize,
            wide(&format!("{hour:02}:00")).as_ptr(),
        );
    }
    AppendMenuW(
        menu,
        MF_POPUP | check(matches!(plan, Plan::Daily(_))),
        daily as usize,
        wide(crate::i18n::Msg::DailyTime.text()).as_ptr(),
    );
    AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
    if let Some(last) = last {
        AppendMenuW(
            menu,
            MF_GRAYED,
            0,
            wide(&msg_format!(LastScan, last)).as_ptr(),
        );
    }
    AppendMenuW(
        menu,
        if can_update { 0 } else { MF_GRAYED },
        3,
        wide(crate::i18n::Msg::ScanOne.text()).as_ptr(),
    );
    let mut point = POINT::default();
    GetCursorPos(&mut point);
    let id = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        point.x,
        point.y,
        0,
        h,
        null_mut(),
    );
    DestroyMenu(menu);
    ui(|u| {
        let Some(d) = u.preferences.as_mut() else {
            return;
        };
        let next = match id {
            1 => Plan::Auto,
            2 => Plan::Manual,
            3 if can_update => {
                let _ = u.search.tx.send(search::Request::Check(path));
                return;
            }
            105..=10180 => Plan::Every((id - 100) as u16),
            20000..=21439 => Plan::Daily((id - 20000) as u16),
            _ => return,
        };
        d.data.set_plan(path, next);
        d.focus = i;
        d.error = None;
    });
}
