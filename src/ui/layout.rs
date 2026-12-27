use crate::{search::Column, settings::Mode};
pub const HEAD: i32 = 68;
pub const BAR: i32 = 34;
pub const FOOT: i32 = 36;
pub const ROW: i32 = 34;
pub const ITEM: i32 = 54;
pub const OPTIONS_W: i32 = 810;
pub const OPTIONS_H: i32 = 548;

#[derive(Clone, Copy, Default)]
pub struct Layout {
    pub width: i32,
    pub height: i32,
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
            return Self {
                width: OPTIONS_W.min(aw).min(ah * OPTIONS_W / OPTIONS_H),
                height: OPTIONS_H.min(ah).min(aw * OPTIONS_H / OPTIONS_W),
                ..Self::default()
            };
        }
        if mode == Mode::Files {
            let width = file_size.0.min(aw);
            let height = file_size.1.min(ah);
            let top = HEAD + BAR;
            let rows = ((height - top - FOOT) / ROW).max(1) as usize;
            return Self {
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
    pub fn thumb(self, offset: usize, count: usize) -> Option<(i32, i32, i32)> {
        if count <= self.rows || self.rows == 0 {
            return None;
        }
        let track = self.row * self.rows as i32 - 6;
        let len = (track * self.rows as i32 / count as i32).max(26);
        let travel = track - len;
        let y = self.top + 3 + (travel as usize * offset / (count - self.rows)) as i32;
        Some((y, len, travel))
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
            if x > self.width - 14 && self.thumb(offset, count).is_some() {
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
    Keys,
    Commands,
    Folders,
    Favorites,
    Managers,
}
impl Page {
    pub fn rows(self) -> usize {
        if self == Self::Managers { 6 } else { PAGE_ROWS }
    }
    pub fn collection(self) -> bool {
        matches!(self, Self::Folders | Self::Favorites | Self::Commands)
    }
    pub fn y(self) -> i32 {
        91 + self as i32 * 43 + if self as usize >= 4 { 32 } else { 0 }
    }
}
pub const TABS: [(Page, crate::i18n::Msg); 7] = [
    (Page::Layout, crate::i18n::Msg::Layout),
    (Page::Behavior, crate::i18n::Msg::Behavior),
    (Page::Keys, crate::i18n::Msg::Keys),
    (Page::Commands, crate::i18n::Msg::Commands),
    (Page::Folders, crate::i18n::Msg::Index),
    (Page::Favorites, crate::i18n::Msg::Favorites),
    (Page::Managers, crate::i18n::Msg::Managers),
];
pub const PAGE_ROWS: usize = 5;
pub const INDEX_TOP: i32 = 163;
pub const INDEX_ROW: i32 = 56;
pub const MANAGER_TOP: i32 = 104;
pub const MANAGER_ROW: i32 = 60;
pub const LIST_TOP: i32 = 125;
pub const LIST_ROW: i32 = 62;
pub const CARD_TOP: [i32; 2] = [105, 311];
pub const LEFT: i32 = 216;
pub const RIGHT: i32 = 782;
pub const FOOTER: i32 = 494;
pub const WINDOW_ROWS: [i32; 5] = [106, 170, 273, 337, 401];
pub const LANG_Y: i32 = 445;
pub const LANG_ROW: i32 = 36;
pub const LANG_X: i32 = 16;
pub const LANG_W: i32 = 156;
pub const LANG_VISIBLE: usize = 7;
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
    Reindex,
    Schedule(usize),
    LanguageMenu,
    DismissLanguage,
    Language(crate::i18n::Language),
    Move,
    Tab(Page),
    Toggle(usize),
    Remove(usize),
    Add,
    Prev,
    Next,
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
