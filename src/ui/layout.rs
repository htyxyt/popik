use crate::{search::Column, settings::Mode};
pub const HEAD: i32 = 68;
pub const BAR: i32 = 34;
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
    // Keep the close button and first-row controls out of the drag region.
    pub fn draggable(self, page: Page, editing: bool, x: i32, y: i32) -> bool {
        if x < SIDEBAR {
            return y < self.brand();
        }
        if y >= HEADER || x >= self.right() - CLOSE_SPACE {
            return false;
        }
        if editing {
            return true;
        }
        match page {
            Page::Favorites => x < self.left() || y < 12,
            Page::Results | Page::Folders => x < self.right() - CLOSE_SPACE - 168,
            _ => true,
        }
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
}
impl Layout {
    pub fn measure(
        mode: Mode,
        empty: bool,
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
            let top = HEAD + BAR;
            let rows = ((height - top - FOOT) / ROW).max(1) as usize;
            return Self {
                frame: Default::default(),
                width,
                height,
                row: ROW,
                rows,
                top,
                files: true,
            };
        }
        let width = 680.min(aw);
        let rows = if empty {
            0
        } else {
            count
                .clamp(1, 8)
                .min(((ah - HEAD - FOOT) / ITEM).max(1) as usize)
        };
        let height = if empty {
            HEAD
        } else {
            HEAD + rows as i32 * ITEM + FOOT
        };
        Self {
            frame: Default::default(),
            width,
            height,
            row: ITEM,
            rows,
            top: HEAD,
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
    pub fn at(self, x: i32, y: i32, count: usize, offset: usize, prefs: bool) -> Target {
        if x < 0 || x >= self.width || y < 0 || y >= self.height {
            return Target::None;
        }
        if prefs {
            return Target::None;
        }
        if self.files && x >= self.width - 20 && y >= self.height - 20 {
            return Target::Resize;
        }
        if y < HEAD {
            if (self.width - 58..self.width - 12).contains(&x) {
                return Target::Settings;
            }
            if x < 52 || y < 10 {
                return Target::Move;
            }
            return Target::Input;
        }
        if y < self.top {
            for (col, start, end) in self.cols() {
                if (start..end).contains(&x) {
                    return Target::Sort(col);
                }
            }
        } else if y < self.top + self.row * self.rows as i32 && self.rows > 0 {
            if x > self.width - 14 && count > self.rows {
                return Target::Scroll;
            }
            let i = offset + ((y - self.top) / self.row) as usize;
            if i < count {
                let dy = (y - self.top) % self.row;
                if !self.files
                    && (self.width - 132..self.width - 24).contains(&x)
                    && (11..43).contains(&dy)
                {
                    return Target::Locate(i);
                }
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
pub const HEADER: i32 = 72;
pub const EDIT_Y: i32 = HEADER + 48;
pub const WINDOW_OPTIONS: [(Msg, Msg); 5] = [
    (Msg::Centered, Msg::CenteredHint),
    (Msg::Remember, Msg::RememberHint),
    (Msg::AutoHide, Msg::AutoHideHint),
    (Msg::KeepOpen, Msg::KeepOpenHint),
    (Msg::Pin, Msg::PinHint),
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
    CopyProject,
    ShowLicenses,
    Aim,
    RuleFile,
    Reindex,
    Minimum(u64),
    Level(usize, crate::search::priority::Level),
    DropCommand(usize, crate::settings::Placement, usize),
    Sample(bool),
    ListFocus(usize),
    Shift(usize, bool),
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
    Template(usize),
    Confirm,
    Back,
    Cancel,
    Done,
    Row(usize),
    Locate(usize),
    Sort(Column),
    Scroll,
    Resize,
}

#[cfg(test)]
#[test]
fn two_exclusive_layouts() {
    let measure = |mode, empty, n| Layout::measure(mode, empty, n, false, (1300, 880), (960, 648));
    assert_eq!(measure(Mode::Quick, true, 100).height, HEAD);
    assert_eq!(measure(Mode::Quick, false, 2).rows, 2);
    assert_eq!(measure(Mode::Quick, false, 500).rows, 8);
    let l = measure(Mode::Files, true, 0);
    assert_eq!(l.height, measure(Mode::Files, false, 1).height);
    assert!(l.rows >= 14);
    assert_eq!(l.at(50, l.top + ROW, 500, 42, false), Target::Row(43));
    assert_eq!(
        l.at(60, HEAD + 4, 500, 42, false),
        Target::Sort(Column::Name)
    );
}

#[cfg(test)]
#[test]
fn quick_folder_button_follows_scroll() {
    let l = Layout::measure(Mode::Quick, false, 25, false, (1300, 880), (960, 648));
    assert_eq!(l.at(580, HEAD + 25, 25, 9, false), Target::Locate(9));
    assert_eq!(l.at(100, HEAD + 25, 25, 9, false), Target::Row(9));
    assert_eq!(
        l.at(580, HEAD + ITEM + 25, 25, 9, false),
        Target::Locate(10)
    );
    assert_eq!(l.at(580, HEAD + 25, 0, 0, false), Target::None);
}
