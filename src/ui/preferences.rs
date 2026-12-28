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
        if self.excluding {
            1
        } else if self.priority {
            0
        } else {
            self.sources.len()
        }
    }
    pub fn index_path(&self, i: usize) -> &std::path::Path {
        if self.excluding {
            if i == 0 {
                std::path::Path::new(r"…\Tencent Files\*\Image\Group2")
            } else {
                &self.data.excluded[i - 1]
            }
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
                    self.data.excluded.len() + 1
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
    pub fn visible(&self) -> std::ops::Range<usize> {
        let (_, row, h) = self.viewport();
        self.scroll_y as usize / row as usize
            ..self
                .count()
                .min(((self.scroll_y + h + row - 1) / row) as usize)
    }
    pub fn row_y(&self, i: usize) -> i32 {
        let (top, row, _) = self.viewport();
        top + i as i32 * row - self.scroll_y
    }
    fn item_at(&self, y: i32) -> Option<usize> {
        let (top, row, h) = self.viewport();
        if !(top..top + h).contains(&y) {
            return None;
        }
        let offset = y - top + self.scroll_y;
        let i = (offset / row) as usize;
        (i < self.count() && offset % row < row - 5).then_some(i)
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
    pub fn at(&self, width: i32, x: i32, y: i32) -> Target {
        let (x, y) = (x * OPTIONS_W / width.max(1), y * OPTIONS_W / width.max(1));
        if let Some((top, rows)) = self.language_rows() {
            if (LANG_X..LANG_X + LANG_W).contains(&x)
                && y >= top
                && let Some(i) = rows.into_iter().nth(((y - top) / LANG_ROW) as usize)
            {
                return Target::Language(Language::ALL[i]);
            }
            return Target::DismissLanguage;
        }
        if x > 755 && y < 56 {
            return Target::Cancel;
        }
        if y < 56 {
            return Target::Move;
        }
        if self.form.is_some() {
            return match (x, y) {
                (674..782, 250..298) => Target::Browse,
                (680..782, 333..379) => Target::Confirm,
                (573..674, 333..379) => Target::Back,
                _ => Target::None,
            };
        }
        if (LANG_X..LANG_X + LANG_W).contains(&x) && (LANG_Y..LANG_Y + LANG_ROW).contains(&y) {
            return Target::LanguageMenu;
        }
        if (12..176).contains(&x) {
            for (page, _) in TABS {
                if (page.y()..page.y() + 42).contains(&y) {
                    return Target::Tab(page);
                }
            }
        }
        if (FOOTER..FOOTER + 40).contains(&y) {
            if (690..RIGHT).contains(&x) {
                return Target::Done;
            }
            if (590..680).contains(&x) {
                return Target::Cancel;
            }
            if self.page.collection() && (LEFT..358).contains(&x) {
                return Target::Add;
            }
            if self.page == Page::Folders && self.priority {
                if (366..478).contains(&x) {
                    return Target::RuleFile;
                }
                if (486..580).contains(&x) {
                    return Target::Reset;
                }
            }
            if self.page == Page::Keys && (LEFT..358).contains(&x) {
                return Target::Reset;
            }
        }
        if !(LEFT..RIGHT).contains(&x) {
            return Target::None;
        }
        if self.page == Page::Behavior {
            return WINDOW_ROWS
                .iter()
                .position(|top| (*top..*top + 56).contains(&y))
                .map_or(Target::None, Target::Behavior);
        }
        if self.page == Page::Managers {
            return self.item_at(y).map_or(Target::None, Target::Toggle);
        }
        if self.page == Page::Folders {
            if (63..107).contains(&y) && x >= 650 {
                return Target::Reindex;
            }
            if (113..154).contains(&y) {
                return match x {
                    LEFT..344 => Target::Excluded(false),
                    350..480 => Target::Excluded(true),
                    482..592 => Target::Priorities,
                    596..RIGHT => Target::SearchMinimum,
                    _ => Target::None,
                };
            }
            if let Some(i) = self.item_at(y) {
                if self.priority {
                    return match x {
                        715.. => Target::Remove(i),
                        657..715 => Target::Toggle(i),
                        _ => Target::Schedule(i),
                    };
                }
                if !self.excluding && (540..710).contains(&x) {
                    return Target::Schedule(i);
                }
                if i < self.fixed() {
                    return Target::Toggle(i);
                }
                if x >= 715 {
                    return Target::Remove(i);
                }
            }
            return Target::None;
        }
        if self.page == Page::Layout {
            if (260..308).contains(&y) && x >= 690 {
                return Target::Toggle(0);
            }
            for (i, top) in CARD_TOP.into_iter().enumerate() {
                if (top..top + 145).contains(&y) && !(492..506).contains(&x) {
                    return Target::Choice(i == 1, if x < 492 { Mode::Quick } else { Mode::Files });
                }
            }
        } else if self.page == Page::Favorites && (66..108).contains(&y) {
            return match x {
                LEFT..316 => Target::FavoriteFiles(false),
                322..422 => Target::FavoriteFiles(true),
                580..RIGHT => Target::Toggle(0),
                _ => Target::None,
            };
        } else if let Some(i) = self.item_at(y) {
            if self.page == Page::Keys {
                return Target::Record(i);
            }
            if (i > 0 || matches!(self.page, Page::Favorites | Page::Commands)) && x >= 715 {
                return Target::Remove(i);
            }
            if self.page == Page::Commands {
                return Target::Edit(i);
            }
        }
        Target::None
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
                if self.excluding {
                    self.data.include_qq_group_images = !self.data.include_qq_group_images;
                    self.focus = i;
                    return;
                }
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
                        self.data.excluded.remove(i - 1);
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
fn language_selector_tracks_layout_and_closes_without_selecting() {
    let mut d = Draft::default();
    assert_eq!(d.at(OPTIONS_W, 680, 32), Target::Move);
    for (page, _) in TABS {
        d.action(Target::Tab(page));
        let selector = d.at(OPTIONS_W / 2, 50, (LANG_Y + 10) / 2);
        assert_eq!(selector, Target::LanguageMenu);
        d.action(selector);
        let (top, rows) = d.language_rows().unwrap();
        for (slot, i) in rows.enumerate() {
            assert_eq!(
                d.at(OPTIONS_W, 45, top + slot as i32 * LANG_ROW + 10),
                Target::Language(Language::ALL[i])
            );
        }
        let away = d.at(OPTIONS_W, 730, FOOTER + 8);
        assert_eq!(away, Target::DismissLanguage);
        d.action(away);
        assert_eq!(d.data.language, Language::ZhCn);
        assert!(d.language_rows().is_none());
    }
}

#[test]
fn independent_companion_controls() {
    let mut d = Draft::default();
    d.action(d.at(810, 650, 370));
    assert_eq!(
        (d.data.mode, d.data.companion.mode),
        (Mode::Quick, Mode::Files)
    );
    d.action(d.at(810, 753, 285));
    assert!(!d.data.companion.enabled);
    d.action(d.at(810, 250, 160));
    assert_eq!(d.data.companion.mode, Mode::Files);
}
#[test]
fn continuous_scrolling_and_hit_testing() {
    let mut d = Draft::default();
    let click = |d: &mut Draft, x, y| d.action(d.at(810, x, y));
    click(&mut d, 70, Page::Managers.y() + 12);
    assert!(d.wheel(-117));
    assert!(d.animate());
    assert_eq!(d.scroll_y, 39);
    assert_eq!(d.at(810, 740, MANAGER_TOP + 26), Target::Toggle(1));
    while d.animate() {}
    for i in 0..d.count() {
        d.step(i as i32 - d.focus as i32);
        let y = d.row_y(i) + 18;
        assert_eq!(d.at(810, 740, y), Target::Toggle(i));
        click(&mut d, 740, y);
        assert!(!d.data.managers.enabled(i));
    }
    assert!(!d.wheel(-120));
    assert_eq!(d.at(810, 740, FOOTER + 5), Target::Done);
    click(&mut d, 70, Page::Folders.y() + 12);
    d.sources = Arc::new(vec![r"C:\默认目录".into()]);
    for i in 0..6 {
        d.add(PathBuf::from(format!(r"D:\素材 {i}"))).unwrap();
    }
    assert_eq!(d.scroll_y, d.limit());
    assert!(d.wheel(500));
    while d.animate() {}
    assert_eq!(d.scroll_y, 0);
    click(&mut d, 740, 238);
    assert_eq!(d.data.folders[0], PathBuf::from(r"D:\素材 1"));
}
#[test]
fn favorites_edit_separate_groups() {
    let mut d = Draft::default();
    let click = |d: &mut Draft, x, y| d.action(d.at(810, x, y));
    click(&mut d, 76, Page::Favorites.y() + 12);
    d.add(r"D:\资料".into()).unwrap();
    click(&mut d, 360, 85);
    assert_eq!(d.count(), 0);
    d.add(r"D:\资料\说明.txt".into()).unwrap();
    click(&mut d, 744, 85);
    assert!(d.data.show_windows);
    click(&mut d, 744, 150);
    assert_eq!(d.count(), 0);
    click(&mut d, 260, 85);
    assert!(d.favorites().next().unwrap().1.folder);
}

#[test]
fn index_actions_keep_exclusions_separate() {
    let mut d = Draft {
        page: Page::Folders,
        sources: Arc::new(vec![r"C:\Desktop".into()]),
        ..Default::default()
    };
    let click = |d: &mut Draft, x, y| d.action(d.at(810, x, y));
    assert_eq!(d.at(810, 580, 190), Target::Schedule(0));
    assert_eq!(d.at(810, 685, 129), Target::SearchMinimum);
    let saved = d.data.clone();
    d.data.search_min_bytes = 1024;
    assert!(saved.same_index(&d.data));
    assert_eq!(d.minimum_label(), "1 KiB");
    click(&mut d, 520, 132);
    assert!(d.priority && !d.excluding);
    d.add(r"D:\Reports".into()).unwrap();
    assert_eq!(d.at(810, 560, 188), Target::Schedule(0));
    click(&mut d, 680, 188);
    assert!(!d.data.priorities.0[0].enabled);
    assert!(saved.same_index(&d.data));
    click(&mut d, 749, 188);
    assert_eq!(d.data.priorities, saved.priorities);
    click(&mut d, 260, 132);
    click(&mut d, 740, 192);
    assert_eq!(d.data.disabled_roots.len(), 1);
    click(&mut d, 740, 192);
    assert!(d.data.disabled_roots.is_empty());
    d.add(r"D:\实验".into()).unwrap();
    assert!(d.add(r"d:\实验".into()).is_err());
    click(&mut d, 380, 132);
    assert!(d.excluding);
    assert_eq!(d.count(), 1);
    click(&mut d, 740, 190);
    assert!(d.data.include_qq_group_images);
    click(&mut d, 740, 190);
    assert!(!d.data.include_qq_group_images);
    d.add(r"D:\实验\输出".into()).unwrap();
    assert_eq!(d.at(810, 695, 85), Target::Reindex);
    click(&mut d, 738, 246);
    assert!(d.data.excluded.is_empty());
    click(&mut d, 260, 131);
    assert_eq!(d.count(), 2);
    click(&mut d, 740, 240);
    assert_eq!(d.count(), 1);
}

fn minimum_label(n: u64) -> String {
    match n {
        0 => crate::i18n::Msg::NoMinimum.text().into(),
        n if n.is_multiple_of(1 << 20) => format!("{} MiB", n >> 20),
        n if n.is_multiple_of(1024) => format!("{} KiB", n >> 10),
        _ => format!("{n} B"),
    }
}

pub(super) unsafe fn search_minimum(h: HWND) {
    const SIZES: [u64; 11] = [
        0, 1, 512, 1024, 2048, 4096, 10240, 32768, 102400, 512000, 1048576,
    ];
    let current = ui(|u| u.draft().data.search_min_bytes);
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    for (i, &n) in SIZES.iter().enumerate() {
        AppendMenuW(
            menu,
            if current == n { MF_CHECKED } else { 0 },
            i + 1,
            wide(&minimum_label(n)).as_ptr(),
        );
    }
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
    if id > 0
        && let Some(&n) = SIZES.get(id as usize - 1)
    {
        ui(|u| {
            if let Some(d) = &mut u.preferences {
                d.data.search_min_bytes = n;
            }
        });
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
