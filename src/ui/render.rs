mod options;
mod surface;
use super::{Ui, layout::*};
use crate::keys;
use crate::{
    search::{Column, Hit, Kind},
    settings::Mode,
};
use cpui::{Color, Font, FontKind, Frame, Rect, Stroke, StrokeStyle, TextDirection};
pub(super) use surface::Surface;
use windows_sys::Win32::{
    Foundation::{FILETIME, SYSTEMTIME},
    System::Time::*,
};
const INK: u32 = 0x18243b;
const SUB: u32 = 0x63728b;
const LINE: u32 = 0xe5eaf1;
const BLUE: u32 = 0x396c98;
const SOFT: u32 = 0xeaf3fa;
const WHITE: u32 = 0xffffff;
const TINT: u32 = 0xf3f6fb;
const MINI: usize = 0;
const TEXT: usize = 1;
const EMPH: usize = 2;
const TITLE: usize = 3;
const BADGE: usize = 4;
const HERO: usize = 5;
const SYMBOL: usize = 6;

fn box_at(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect::new(x as f32, y as f32, w as f32, h as f32)
}
fn date(t: u64) -> String {
    let file = FILETIME {
        dwLowDateTime: t as u32,
        dwHighDateTime: (t >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    unsafe {
        if t == 0
            || FileTimeToSystemTime(&file, &mut utc) == 0
            || SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) == 0
        {
            return "—".into();
        }
    }
    format!(
        "{:04}-{:02}-{:02}  {:02}:{:02}",
        local.wYear, local.wMonth, local.wDay, local.wHour, local.wMinute
    )
}
fn size(n: Option<u64>) -> String {
    let Some(n) = n else {
        return "—".into();
    };
    if n < 1024 {
        return format!("{n} B");
    }
    let mut value = n as f64;
    for unit in ["KB", "MB", "GB", "TB"] {
        value /= 1024.;
        if value < 1024. || unit == "TB" {
            return format!("{value:.1} {unit}");
        }
    }
    String::new()
}

struct Painter<'a, 'f> {
    frame: &'a mut Frame<'f>,
    bounds: Rect,
    clip: Rect,
}

impl<'a, 'f> Painter<'a, 'f> {
    fn new(frame: &'a mut Frame<'f>, bounds: Rect) -> Self {
        frame.rect(bounds, Color::hex(WHITE));
        Self {
            frame,
            bounds,
            clip: bounds,
        }
    }

    fn shape(&mut self, area: Rect, r: f32, c: u32, border: Option<u32>) {
        if area.w <= 0. || area.h <= 0. {
            return;
        }
        self.frame.rect_clipped(area, r, Color::hex(c), self.clip);
        if let Some(b) = border {
            self.frame
                .stroke_rounded(area, r, StrokeStyle::new(1.), Color::hex(b), self.clip);
        }
    }
    fn line(&mut self, (x, y): (i32, i32), (u, v): (i32, i32), c: u32, weight: f32) {
        self.frame.stroke(
            &[Stroke::Line(
                x as f32 + 0.5,
                y as f32 + 0.5,
                u as f32 + 0.5,
                v as f32 + 0.5,
            )],
            weight,
            Color::hex(c),
            self.clip,
        );
    }
    fn circle(&mut self, x: i32, y: i32, r: f32, c: u32, border: f32) {
        let (radius, weight) = if border > 0. {
            (r, border)
        } else {
            (r * 0.5, r)
        };
        self.frame.stroke(
            &[Stroke::Circle(x as f32, y as f32, radius)],
            weight,
            Color::hex(c),
            self.clip,
        );
    }
    fn text(&mut self, s: &str, area: Rect, style: usize, c: u32) {
        self.label(s, area, style, c, 0., &[]);
    }
    fn center(&mut self, s: &str, area: Rect, style: usize, c: u32) {
        self.label(s, area, style, c, 0.5, &[]);
    }
    fn right(&mut self, s: &str, area: Rect, style: usize, c: u32) {
        self.label(s, area, style, c, 1., &[]);
    }
    fn matched(&mut self, query: &str, s: &str, area: Rect, style: usize, c: u32) {
        let ranges = crate::search::highlights(query, s, style == MINI);
        self.label(s, area, style, c, 0., &ranges);
    }

    fn label(
        &mut self,
        s: &str,
        area: Rect,
        style: usize,
        color: u32,
        align: f32,
        ranges: &[(usize, usize)],
    ) {
        let clip = self.clip.intersect(area);
        if s.is_empty() || clip.w <= 0. || clip.h <= 0. {
            return;
        }
        let font = match style {
            MINI => Font::ui(12.5),
            TEXT => Font::ui(14.),
            EMPH => Font::ui(14.).bold(),
            TITLE => Font::ui(16.).bold(),
            BADGE => Font::ui(11.).bold(),
            HERO => Font::ui(21.).bold(),
            SYMBOL => Font::new(FontKind::Custom(0), 17.),
            _ => unreachable!(),
        };
        let metrics = self.frame.metrics(font);
        let baseline = area.y + (area.h + metrics.ascent - metrics.descent) * 0.5;
        let width = self.frame.measure(font, s);
        let mut x = area.x + (area.w - width).max(0.) * align;
        let ink = Color::hex(color);
        let end = if width > area.w {
            let limit = (area.w - self.frame.measure(font, "…")).max(0.);
            let cut = self.frame.index_at(font, s, TextDirection::Ltr, limit);
            let mut end = s.floor_char_boundary(cut);
            while end > 0 && self.frame.measure_in(font, s, 0..end) > limit {
                end = s.floor_char_boundary(end - 1);
            }
            end
        } else {
            s.len()
        };
        // Each range addresses the original UTF-8 string. Overlapping terms
        // share their glyphs, even when a pinyin match spans several characters.
        let mut pos = 0;
        for &(start, stop) in ranges {
            if start >= end {
                break;
            }
            if start > pos {
                x = self
                    .frame
                    .text_in(font, (x, baseline), s, pos..start, ink, clip);
                pos = start;
            }
            let stop = stop.min(end);
            if stop > pos {
                x = self.frame.text_in(
                    font,
                    (x, baseline),
                    s,
                    pos..stop,
                    Color::hex(0x126bb5),
                    clip,
                );
                pos = stop;
            }
        }
        if pos < end {
            x = self
                .frame
                .text_in(font, (x, baseline), s, pos..end, ink, clip);
        }
        if end < s.len() {
            self.frame.text(font, (x, baseline), "…", ink, clip);
        }
    }

    fn folder_icon(&mut self, x: i32, y: i32) {
        self.shape(box_at(x - 10, y - 8, 10, 6), 2., 0xe6a02a, None);
        self.shape(box_at(x - 10, y - 6, 20, 13), 2., 0xf5b640, None);
        self.shape(box_at(x - 10, y - 4, 20, 12), 2., 0xffcb5a, None);
    }
    fn file_icon(&mut self, hit: &Hit, x: i32, y: i32) {
        if hit.size().is_none() {
            self.folder_icon(x, y);
            return;
        }
        let suffix = hit
            .path()
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        let (c, letter) = match suffix.as_str() {
            "lnk" | "exe" => (0x6b63d9, ""),
            "doc" | "docx" => (0x3974df, "W"),
            "pdf" => (0xeb5351, "P"),
            "ppt" | "pptx" => (0xe77839, "P"),
            "csv" | "xls" | "xlsx" => (0x15966c, "X"),
            "jpg" | "png" | "webp" | "jpeg" | "svg" => (0x9770dc, ""),
            "mp4" | "mov" | "mkv" => (0xd461a6, "▶"),
            "zip" | "7z" | "rar" => (0xcc8b3c, "Z"),
            "rs" | "ts" | "py" | "js" | "toml" | "json" => (0x327f9a, "<>"),
            _ => (0x8295af, ""),
        };
        if hit.kind() == Kind::Application || suffix == "exe" {
            for i in 0..4 {
                self.shape(
                    box_at(x - 9 + i % 2 * 10, y - 9 + i / 2 * 10, 8, 8),
                    2.5,
                    if i == 1 { 0x999bf7 } else { c },
                    None,
                );
            }
        } else if c == 0x9770dc {
            self.shape(box_at(x - 10, y - 8, 20, 16), 3., c, None);
            self.circle(x + 4, y - 3, 1.6, WHITE, 0.);
            self.line((x - 8, y + 4), (x - 3, y - 2), WHITE, 1.5);
            self.line((x - 3, y - 2), (x + 3, y + 5), WHITE, 1.5);
        } else {
            self.shape(box_at(x - 8, y - 10, 16, 20), 3., c, None);
            if letter == "<>" {
                for side in [-1, 1] {
                    for dy in [-3, 3] {
                        self.line((x + side * 5, y), (x + side * 2, y + dy), WHITE, 1.3);
                    }
                }
            } else if letter.is_empty() {
                for i in 0..3 {
                    self.line(
                        (x - 5, y - 4 + 4 * i),
                        (x + 4 - i, y - 4 + 4 * i),
                        WHITE,
                        1.2,
                    );
                }
            } else {
                self.center(letter, box_at(x - 8, y - 10, 16, 20), BADGE, WHITE);
            }
        }
    }
    fn header(&mut self, u: &Ui) {
        let w = u.layout.width;
        self.circle(30, 32, 8.2, BLUE, 2.4);
        self.line((36, 38), (42, 44), BLUE, 2.6);
        self.line((w - 71, 24), (w - 71, 44), LINE, 1.);
        if u.file_list() {
            let pinned = u.file_window == crate::settings::FileWindow::Topmost;
            let area = box_at(w - 155, 14, 38, 38);
            if pinned || u.hover == Target::Pin {
                self.shape(area, 8., if pinned { SOFT } else { TINT }, None);
            }
            self.center(
                if pinned { "\u{e840}" } else { "\u{e718}" },
                area,
                SYMBOL,
                if pinned { BLUE } else { SUB },
            );
        }
        if let Some(hit) = u.current_hit() {
            let area = box_at(w - 115, 14, 38, 38);
            if u.hover == Target::Star {
                self.shape(area, 8., TINT, None);
            }
            let saved = if u.home() {
                !u.shelf.groups.windows(u.selected)
            } else {
                u.starred(&hit)
            };
            self.center(
                if saved { "★" } else { "☆" },
                area,
                HERO,
                if saved { 0xe39714 } else { SUB },
            );
        }
        let x = w - 36;
        if u.hover == Target::Settings {
            self.shape(box_at(x - 18, 16, 36, 36), 9., TINT, None);
        }
        for (dy, shift) in [(-6, 4), (0, -4), (6, 2)] {
            self.line((x - 10, 34 + dy), (x + 9, 34 + dy), SUB, 1.6);
            self.circle(x + shift, 34 + dy, 3., SUB, 0.);
            self.circle(x + shift, 34 + dy, 1.4, WHITE, 0.);
        }
    }

    fn results(&mut self, u: &Ui) {
        let l = u.layout;
        let width = l.width;
        let cols = l.cols();
        self.line((0, HEAD), (width, HEAD), LINE, 1.);
        if u.home() {
            self.shape(box_at(0, HEAD, width, BAR), 0., 0xf7f9fc, None);
            self.text(
                crate::i18n::Msg::Favorites.text(),
                box_at(23, HEAD, 110, BAR),
                EMPH,
                INK,
            );
            let rect = box_at(width - 108, HEAD + 2, 90, BAR - 4);
            if u.hover == Target::Manage {
                self.shape(rect, 7., SOFT, None);
            }
            self.center(crate::i18n::Msg::Manage.text(), rect, EMPH, BLUE);
        } else if l.files {
            self.shape(box_at(0, HEAD, width, BAR), 0., 0xf7f9fc, None);
            for (col, start, end) in cols {
                if start >= end {
                    continue;
                }
                let name = match col {
                    Column::Name => crate::i18n::Msg::Name.text(),
                    Column::Path => crate::i18n::Msg::Parent.text(),
                    Column::Modified => crate::i18n::Msg::Modified.text(),
                    Column::Size => crate::i18n::Msg::Size.text(),
                };
                let left = if col == Column::Name { 56 } else { start + 8 };
                let mut c = SUB;
                if u.hover == Target::Sort(col) {
                    c = BLUE;
                }
                if let Some((sort, desc)) = u.query.order()
                    && sort == col
                {
                    c = BLUE;
                    let x = if col == Column::Size {
                        end - 55
                    } else {
                        left + name.chars().count() as i32 * 13 + 11
                    };
                    let y = HEAD + 17;
                    let d = if desc { 2 } else { -2 };
                    self.line((x - 4, y - d), (x, y + d), BLUE, 1.5);
                    self.line((x, y + d), (x + 4, y - d), BLUE, 1.5);
                }
                if col == Column::Size {
                    self.right(name, box_at(start, HEAD, end - start - 11, BAR), MINI, c);
                } else {
                    self.text(name, box_at(left, HEAD, end - left - 2, BAR), MINI, c);
                }
            }
        }
        for r in 0..l.rows {
            let vis = u.offset + r;
            if vis >= u.visual_len() {
                break;
            }
            let y = l.top + l.row * r as i32;
            let Some(i) = u.item(vis) else {
                let g = u.shelf.groups;
                let (label, n) = if vis == 0 && g.folders > 0 {
                    (crate::i18n::Msg::Folders.text(), g.folders)
                } else {
                    (crate::i18n::Msg::Files.text(), g.files)
                };
                self.text(
                    &format!("{label}   {n}"),
                    box_at(23, y, 86, l.row),
                    MINI,
                    SUB,
                );
                self.line((104, y + l.row / 2), (width - 26, y + l.row / 2), LINE, 1.);
                continue;
            };
            let item = &u.hits.get(i).expect("visible result");
            let selected = !u.selection_lost && i == u.selected;
            let actions = selected || u.hover == Target::Row(i) || u.hover == Target::Locate(i);
            if actions {
                self.shape(
                    box_at(9, y + 1, width - 20, l.row - 2),
                    7.,
                    if selected { SOFT } else { TINT },
                    None,
                );
                if selected {
                    self.shape(box_at(9, y + 7, 3, l.row - 14), 1.5, BLUE, None);
                }
            }
            self.file_icon(item, 33, y + l.row / 2);
            let name_color = if selected { 0x224d74 } else { INK };
            let directory = item.parent();
            let path = directory.to_string_lossy();
            if item.kind() == Kind::Command {
                self.text(
                    &item.title(),
                    box_at(56, y, width - 216, if l.files { l.row } else { 30 }),
                    EMPH,
                    name_color,
                );
                if !l.files {
                    self.text(
                        &item.path().to_string_lossy(),
                        box_at(56, y + 26, width - 216, 22),
                        MINI,
                        SUB,
                    );
                }
                self.center(
                    crate::i18n::Msg::Commands.text(),
                    box_at(width - 125, y, 96, l.row),
                    MINI,
                    BLUE,
                );
            } else if u.home() {
                let split = if width >= 520 {
                    width * 42 / 100
                } else {
                    width - 104
                };
                self.text(
                    &item.title(),
                    box_at(56, y, split - 66, l.row),
                    TEXT,
                    name_color,
                );
                if width >= 520 {
                    self.text(
                        &path,
                        box_at(split, y, width - split - 113, l.row),
                        MINI,
                        SUB,
                    );
                }
                let system = u.shelf.groups.windows(i);
                let badge = box_at(width - 99, y + 6, 74, l.row - 12);
                self.shape(badge, 6., if system { 0xeef1f5 } else { 0xe3f5ef }, None);
                self.center(
                    if system { "Windows" } else { "Popik" },
                    badge,
                    MINI,
                    if system { SUB } else { 0x16755c },
                );
            } else if l.files {
                self.matched(
                    &u.query.term,
                    &item.title(),
                    box_at(56, y, cols[0].2 - 66, l.row),
                    TEXT,
                    name_color,
                );
                let f = cols[1];
                self.matched(
                    &u.query.term,
                    &path,
                    box_at(f.1 + 8, y, f.2 - f.1 - 18, l.row),
                    MINI,
                    SUB,
                );
                if cols[2].1 < cols[2].2 {
                    self.text(
                        &date(item.modified()),
                        box_at(cols[2].1 + 8, y, 160, l.row),
                        MINI,
                        SUB,
                    );
                    self.right(
                        &size(item.size()),
                        box_at(width - 107, y, 82, l.row),
                        MINI,
                        SUB,
                    );
                }
            } else {
                self.matched(
                    &u.query.term,
                    &item.title(),
                    box_at(57, y + 4, width - if actions { 200 } else { 95 }, 25),
                    TITLE,
                    name_color,
                );
                self.matched(
                    &u.query.term,
                    &path,
                    box_at(57, y + 28, width - if actions { 200 } else { 95 }, 20),
                    MINI,
                    SUB,
                );
                if actions {
                    let hot = u.hover == Target::Locate(i);
                    let area = box_at(width - 132, y + 11, 108, 32);
                    self.shape(
                        area,
                        8.,
                        if hot { BLUE } else { WHITE },
                        Some(if hot { BLUE } else { 0xd5e1f5 }),
                    );
                    self.center(
                        if u.dock.is_some() {
                            crate::i18n::Msg::JumpParent.text()
                        } else {
                            crate::i18n::Msg::Location.text()
                        },
                        area,
                        MINI,
                        if hot { WHITE } else { BLUE },
                    );
                }
            }
        }
        let shortcuts = u.shared.read().unwrap().keys.bindings;
        let locate = shortcuts[keys::LOCATE].label();
        if u.hits.is_empty() {
            let msg = if u.home() {
                &msg_format!(EmptyStar, shortcuts[keys::STAR].label())
            } else if u.building() {
                crate::i18n::Msg::IndexWait.text()
            } else if u.pending {
                crate::i18n::Msg::Finding.text()
            } else {
                if u.index.state == crate::search::CacheState::Expanding {
                    crate::i18n::Msg::Expanding.text()
                } else {
                    crate::i18n::Msg::NoMatch.text()
                }
            };
            self.center(
                msg,
                box_at(16, l.top, width - 32, l.height - l.top - FOOT),
                TEXT,
                SUB,
            );
        }
        if let Some((y, len, _)) = l.thumb(u.offset, u.visual_len()) {
            self.shape(
                box_at(width - 8, y, 5, len),
                2.5,
                if u.hover == Target::Scroll {
                    SUB
                } else {
                    0xbcc9dc
                },
                None,
            );
        }
        let y = l.height - FOOT;
        self.line((0, y), (width, y), LINE, 1.);
        self.circle(
            23,
            y + 18,
            3.3,
            if u.busy { 0xe0a02c } else { 0x18ab86 },
            0.,
        );
        if u.selection_lost && !u.hits.is_empty() {
            self.text(
                crate::i18n::Msg::SelectAgain.text(),
                box_at(34, y, width - 68, FOOT),
                MINI,
                SUB,
            );
            return;
        }
        let status = if let Some(err) = u.shelf.save_error {
            err.into()
        } else if u.home() {
            if u.shelf.failed {
                crate::i18n::Msg::WindowsError.text().into()
            } else {
                msg_format!(StarCount, u.hits.len())
            }
        } else if u.busy {
            match u.index.state {
                crate::search::CacheState::Checking => msg_format!(CheckCount, u.count),
                crate::search::CacheState::Saving => msg_format!(Results, u.hits.len()),
                _ => msg_format!(IndexCount, u.count),
            }
        } else if u.pending {
            crate::i18n::Msg::Searching.text().into()
        } else {
            msg_format!(Results, u.hits.len())
        };
        if u.hits.is_empty() || u.shelf.save_error.is_some() || u.home() && u.shelf.failed {
            self.text(&status, box_at(34, y, width - 68, FOOT), MINI, SUB);
            return;
        }
        if let Some(d) = &u.dock {
            let file = u
                .hits
                .get(u.selected)
                .is_some_and(|hit| hit.size().is_some());
            let hint = if d.failed {
                crate::i18n::Msg::DialogError.text()
            } else if d.pending {
                crate::i18n::Msg::Pending.text()
            } else if file && d.picker.can_open() {
                crate::i18n::Msg::Submit.text()
            } else if file {
                crate::i18n::Msg::GoParent.text()
            } else {
                crate::i18n::Msg::GoInside.text()
            };
            let start = (width - 288).max(96);
            self.text(&status, box_at(34, y, start - 40, FOOT), MINI, SUB);
            self.right(
                &msg_format!(ParentHint, hint, locate.replace(" + ", "+")),
                box_at(start, y, width - start - 16, FOOT),
                MINI,
                if d.failed { 0xb42d38 } else { SUB },
            );
            return;
        }
        self.text(&status, box_at(34, y, width - 415, FOOT), MINI, SUB);
        self.right(
            &msg_format!(OpenHint, locate),
            box_at(width - 373, y, 342, FOOT),
            MINI,
            SUB,
        );
        if l.files {
            for k in [5, 10] {
                self.line(
                    (width - 6 - k, l.height - 6),
                    (width - 6, l.height - 6 - k),
                    0xb6c2d3,
                    1.1,
                );
            }
        }
    }
    fn menu_row(&mut self, item: &super::results::MenuItem, selected: bool, w: i32, height: i32) {
        let gap = super::results::group_gap(item.id);
        let h = height - gap;
        let delete = item.id == super::actions::DELETE;
        let ink = if item.disabled {
            0xaab4c6
        } else if delete {
            0xb52d44
        } else if selected {
            BLUE
        } else {
            INK
        };
        if gap > 0 {
            self.line((14, gap / 2), (w - 14, gap / 2), LINE, 1.);
        }
        if selected {
            self.shape(
                box_at(4, gap + 1, w - 8, h - 2),
                7.,
                if delete { 0xffeef0 } else { SOFT },
                None,
            );
        }
        self.center(
            item.glyph,
            box_at(10, gap, 26, h),
            SYMBOL,
            if delete || item.disabled { ink } else { BLUE },
        );
        let key_width = if item.key.is_empty() { 0 } else { 108 };
        self.text(
            item.label.text(),
            box_at(44, gap, w - 56 - key_width, h),
            TEXT,
            ink,
        );
        self.right(&item.key, box_at(w - 122, gap, 106, h), MINI, SUB);
    }
}
