use crate::{search::Column, settings::Mode};
pub const HEAD: i32 = 68;

// Both the CPUI toolbar and the native edit reserve the same space,
// including the star slot when the current result disappears.
pub const TOOL_GAP: i32 = 8;
pub const TOOL_WIDTH: i32 = 34;
pub const SETTINGS_WIDTH: i32 = 36;
pub const TOOL_PADDING: i32 = 16;
pub const SEARCH_LEFT: i32 = 57;
pub fn star_inset(main: bool) -> i32 {
    TOOL_PADDING
        + SETTINGS_WIDTH
        + TOOL_GAP * 2
        + 1
        + TOOL_WIDTH
        + if main { TOOL_GAP + TOOL_WIDTH } else { 0 }
}
pub fn search_right_inset(main: bool) -> i32 {
    star_inset(main) + 16
}
pub const BAR: i32 = 34;
pub const CATEGORY_ROW: i32 = 34;
use crate::search::Category;
pub const FILTERS: [(Category, Msg); 10] = [
    (Category::All, Msg::AllTypes),
    (Category::Folder, Msg::Folders),
    (Category::App, Msg::Apps),
    (Category::Document, Msg::OfficeDocuments),
    (Category::Text, Msg::Text),
    (Category::Code, Msg::Code),
    (Category::Image, Msg::Images),
    (Category::Audio, Msg::Audio),
    (Category::Video, Msg::Video),
    (Category::Archive, Msg::Archives),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SearchInput {
    Empty,
    Plain,
    WithCategories,
}

impl SearchInput {
    fn category_rows(self, width: i32) -> i32 {
        match self {
            Self::WithCategories if width < 624 => 2,
            Self::WithCategories => 1,
            _ => 0,
        }
    }
}
pub const FOOT: i32 = 36;
pub const ROW: i32 = 34;
pub const ITEM: i32 = 54;
pub const OPTIONS_W: i32 = 1040;
pub const OPTIONS_H: i32 = 720;
const MIN_W: i32 = 900;
const MIN_H: i32 = 512;

#[derive(Clone, Copy)]
pub struct SettingsFrame {
    pub width: i32,
    pub height: i32,
}
impl Default for SettingsFrame {
    fn default() -> Self {
        Self {
            width: OPTIONS_W,
            height: OPTIONS_H,
        }
    }
}
impl SettingsFrame {
    pub fn padding(self) -> i32 {
        PADDING.min((self.width - SIDEBAR - 662) / 2)
    }
    pub fn left(self) -> i32 {
        SIDEBAR + self.padding()
    }
    pub fn right(self) -> i32 {
        self.width - self.padding()
    }
    // Interpolate between the compact and regular layouts.
    pub fn fit(self, small: i32, large: i32) -> i32 {
        small + (large - small) * (self.height - MIN_H) / (OPTIONS_H - MIN_H)
    }
    pub fn footer(self) -> i32 {
        self.fit(60, 84)
    }
    pub fn nav_row(self) -> i32 {
        self.fit(24, 36)
    }
    pub fn brand(self) -> i32 {
        self.fit(46, 64)
    }
    pub fn search_row(self) -> i32 {
        self.fit(36, 42)
    }
    // CPUI excludes the controls within this strip.
    pub fn draggable(self, about: bool, x: f32, y: f32) -> bool {
        let height = if x < SIDEBAR as f32 {
            self.brand()
        } else if about {
            ABOUT_HEADER
        } else {
            HEADER
        };
        (0.0..self.width as f32).contains(&x) && (0.0..height as f32).contains(&y)
    }
    pub fn group(self) -> i32 {
        self.fit(19, 29)
    }
    pub fn language(self) -> i32 {
        self.fit(32, 47)
    }
    pub fn scale(self, width: i32) -> f32 {
        width.max(1) as f32 / self.width as f32
    }
}

#[derive(Clone, Copy, Default)]
pub struct Layout {
    pub width: i32,
    pub height: i32,
    pub frame: SettingsFrame,
    pub row: i32,
    pub rows: usize,
    pub top: i32,
    pub files: bool,
    pub category_rows: i32,
}
impl Layout {
    pub fn measure(
        mode: Mode,
        input: SearchInput,
        count: usize,
        prefs: bool,
        available: (i32, i32),
        file_size: (i32, i32),
    ) -> Self {
        let (aw, ah) = available;
        if prefs {
            let width = aw.min(OPTIONS_W).min(ah * MIN_W / MIN_H).max(1);
            let height = ah.min(OPTIONS_H).min(width * OPTIONS_H / MIN_W).max(1);
            let frame = SettingsFrame {
                width: width.max(MIN_W),
                height: (height * width.max(MIN_W) / width).clamp(MIN_H, OPTIONS_H),
            };
            return Self {
                width,
                height,
                frame,
                ..Self::default()
            };
        }
        if mode == Mode::Files {
            let width = file_size.0.min(aw);
            let height = file_size.1.min(ah);
            let category_rows = input.category_rows(width);
            let top = HEAD + BAR + CATEGORY_ROW * category_rows;
            let rows = ((height - top - FOOT) / ROW).max(1) as usize;
            return Self {
                frame: Default::default(),
                width,
                height,
                row: ROW,
                rows,
                top,
                files: true,
                category_rows,
            };
        }
        let width = 680.min(aw);
        let category_rows = input.category_rows(width);
        let top = HEAD + CATEGORY_ROW * category_rows;
        let empty = input == SearchInput::Empty;
        let rows = if empty {
            0
        } else {
            count
                .clamp(1, 8)
                .min(((ah - top - FOOT) / ITEM).max(1) as usize)
        };
        let height = if empty {
            HEAD
        } else {
            top + rows as i32 * ITEM + FOOT
        };
        Self {
            frame: Default::default(),
            width,
            height,
            row: ITEM,
            rows,
            top,
            category_rows,
            files: false,
        }
    }
    pub fn cols(self) -> [(Column, i32, i32); 4] {
        let w = self.width;
        if w < 620 {
            let split = w * 52 / 100;
            return [
                (Column::Name, 18, split),
                (Column::Path, split, w - 14),
                (Column::Modified, w, w),
                (Column::Size, w, w),
            ];
        }
        let name = (w * 36 / 100).max(184);
        let size = w - 102;
        let date = size - 168;
        [
            (Column::Name, 18, name),
            (Column::Path, name, date),
            (Column::Modified, date, size),
            (Column::Size, size, w - 14),
        ]
    }
    pub fn at(self, x: i32, y: i32, count: usize, offset: usize) -> Target {
        if x < 0 || x >= self.width || y < 0 || y >= self.height {
            return Target::None;
        }
        if self.files && x >= self.width - 20 && y >= self.height - 20 {
            return Target::Resize;
        }
        if y < HEAD {
            if x < 52 || y < 10 {
                return Target::Move;
            }
            return Target::Input;
        }
        if y >= self.top && y < self.top + self.row * self.rows as i32 && self.rows > 0 {
            let i = offset + ((y - self.top) / self.row) as usize;
            if i < count {
                return Target::Row(i);
            }
        }
        Target::None
    }
}
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq)]
pub enum Page {
    #[default]
    Layout,
    Behavior,
    Folders,
    Results,
    Favorites,
    Managers,
    Exceptions,
    Keys,
    Menu,
    Commands,
    About,
}
impl Page {
    pub fn collection(self) -> bool {
        matches!(
            self,
            Self::Exceptions | Self::Folders | Self::Favorites | Self::Commands | Self::Results
        )
    }
    pub fn title(self) -> crate::i18n::Msg {
        TABS[self as usize].1
    }
    #[cfg(test)]
    pub fn y(self) -> i32 {
        let frame = SettingsFrame::default();
        if self == Page::About {
            return frame.height - frame.language() - LANG_ROW - frame.nav_row();
        }
        let groups = TABS[..=self as usize]
            .iter()
            .filter(|t| t.2.is_some())
            .count();
        frame.brand()
            + frame.search_row()
            + self as i32 * frame.nav_row()
            + groups as i32 * frame.group()
    }
}
use crate::i18n::Msg;
pub const TABS: [(Page, Msg, Option<Msg>); 11] = [
    (Page::Layout, Msg::Layout, Some(Msg::Windows)),
    (Page::Behavior, Msg::Behavior, None),
    (Page::Folders, Msg::Index, Some(Msg::SearchNavigation)),
    (Page::Results, Msg::Results, None),
    (Page::Favorites, Msg::Favorites, None),
    (Page::Managers, Msg::Managers, Some(Msg::AutoJumpGroup)),
    (Page::Exceptions, Msg::Exceptions, None),
    (Page::Keys, Msg::Keys, Some(Msg::ActionsGroup)),
    (Page::Menu, Msg::ResultMenu, None),
    (Page::Commands, Msg::Commands, None),
    (Page::About, Msg::About, None),
];
pub const FIND_Y: i32 = 88;
pub const CLOSE_SPACE: i32 = 48;
pub const INDEX_TOP: i32 = HEADER + 56;
pub const INDEX_ROW: i32 = 68;
pub const ABOUT_GAP: i32 = 13;

pub const MANAGER_ROW: i32 = 72;

pub const LIST_ROW: i32 = 76;
pub const KEY_ROW: i32 = 61;
pub const SIDEBAR: i32 = 212;
pub const PADDING: i32 = 36;
#[cfg(test)]
pub const LEFT: i32 = SIDEBAR + PADDING;
#[cfg(test)]
pub const RIGHT: i32 = OPTIONS_W - PADDING;
pub const ABOUT_HEADER: i32 = 48;
pub const HEADER: i32 = 72;
pub const EDIT_Y: i32 = HEADER + 48;
pub const CATEGORY_OPTION: usize = 5;
pub const FULLSCREEN_OPTION: usize = 6;
pub const STARTUP_OPTION: usize = 7;
pub const WINDOW_OPTIONS: [(Msg, Msg); 8] = [
    (Msg::Centered, Msg::CenteredHint),
    (Msg::Remember, Msg::RememberHint),
    (Msg::AutoHide, Msg::AutoHideHint),
    (Msg::KeepOpen, Msg::KeepOpenHint),
    (Msg::Pin, Msg::PinHint),
    (Msg::ShowCategories, Msg::CategoryHint),
    (Msg::DisableFullscreen, Msg::FullscreenHint),
    (Msg::Startup, Msg::StartupHint),
];
pub const LANG_ROW: i32 = 40;
#[cfg(test)]
pub const LANG_Y: i32 = OPTIONS_H - LANG_ROW - 47;
#[cfg(test)]
pub const LANG_X: i32 = 20;
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq)]
pub enum Target {
    #[default]
    None,
    Input,
    Settings,
    Star,
    Pin,
    Behavior(usize),
    Manage,
    FavoriteFiles(bool),
    Excluded(bool),
    FindSettings,
    Found(usize),
    OpenProject,
    OpenGuide,
    CopyProject,
    ShowLicenses,
    Aim,
    RuleFile,
    Reindex,
    Minimum(u64),
    FilterTab(bool),
    EnableFilters,
    FilterEdit(crate::search::filters::Field, Option<usize>),
    FilterRemove(crate::search::filters::Field, usize),
    Level(usize, crate::search::priority::Level),
    DropCommand(usize, crate::settings::Placement, usize),
    Sample(bool),
    ListFocus(usize),
    Plan(usize, crate::settings::Plan),
    Scan(usize),
    Language(crate::i18n::Language),
    Move,
    Tab(Page),
    Toggle(usize),
    Remove(usize),
    Add,
    Choice(bool, Mode),
    Record(usize),
    Reset,
    Edit(usize),
    Browse,
    Confirm,
    Back,
    Cancel,
    Done,
    Row(usize),
    Locate(usize),
    Sort(Column),
    Category(crate::search::Category),
    Scroll,
    Resize,
}

#[cfg(test)]
#[test]
fn categories_leave_room_for_results_and_never_hit_a_row() {
    for mode in [Mode::Quick, Mode::Files] {
        for (width, lines) in [(380, 2), (623, 2), (624, 1), (960, 1)] {
            let measure =
                |input| Layout::measure(mode, input, 30, false, (width, 240), (width, 240));
            let normal = measure(SearchInput::Plain);
            let l = measure(SearchInput::WithCategories);
            assert_eq!(l.category_rows, lines);
            assert_eq!(l.top, normal.top + lines * CATEGORY_ROW);
            assert!(l.top + l.rows as i32 * l.row + FOOT <= l.height);
            assert_eq!(l.at(38, l.top - 1, 30, 0), Target::None);
            assert_eq!(l.at(38, l.top, 30, 0), Target::Row(0));
            assert_eq!(measure(SearchInput::Empty).category_rows, 0);
        }
    }
}

#[test]
fn two_exclusive_layouts() {
    let measure = |mode, empty, n| {
        Layout::measure(
            mode,
            if empty {
                SearchInput::Empty
            } else {
                SearchInput::Plain
            },
            n,
            false,
            (1300, 880),
            (960, 648),
        )
    };
    assert_eq!(measure(Mode::Quick, true, 100).height, HEAD);
    assert_eq!(measure(Mode::Quick, false, 2).rows, 2);
    assert_eq!(measure(Mode::Quick, false, 500).rows, 8);
    let l = measure(Mode::Files, true, 0);
    assert_eq!(l.height, measure(Mode::Files, false, 1).height);
    assert!(l.rows >= 14);
    assert_eq!(l.at(50, l.top + ROW, 500, 42), Target::Row(43));
    assert_eq!(l.at(60, HEAD + 4, 500, 42), Target::None);
}

#[test]
fn quick_folder_button_and_row_share_the_same_press_identity() {
    let l = Layout::measure(
        Mode::Quick,
        SearchInput::Plain,
        25,
        false,
        (1300, 880),
        (960, 648),
    );
    for x in [100, 580] {
        assert_eq!(l.at(x, HEAD + 25, 25, 9), Target::Row(9));
        assert_eq!(l.at(x, HEAD + ITEM + 25, 25, 9), Target::Row(10));
    }
    assert_eq!(l.at(580, HEAD + 25, 0, 0), Target::None);
}
