mod options;
use super::{Ui, layout::*};
use crate::keys;
use crate::{
    search::{Column, Hit, Kind},
    settings::Mode,
};
use windows::{
    Win32::{
        Foundation::RECT,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::HDC,
        },
    },
    core::{Result, w},
};
use windows_numerics::Vector2;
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
pub const TINT: u32 = 0xf3f6fb;
const MINI: usize = 0;
const TEXT: usize = 1;
const EMPH: usize = 2;
const TITLE: usize = 3;
const BADGE: usize = 4;
const HERO: usize = 5;

fn rgb(color: u32) -> D2D1_COLOR_F {
    let v = |x: u32| ((color >> x) & 255) as f32 / 255.;
    D2D1_COLOR_F {
        r: v(16),
        g: v(8),
        b: v(0),
        a: 1.,
    }
}
fn box_at(x: i32, y: i32, w: i32, h: i32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x as _,
        top: y as _,
        right: (x + w) as _,
        bottom: (y + h) as _,
    }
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

pub struct Painter {
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    accent: ID2D1SolidColorBrush,
    dw: IDWriteFactory,
    fonts: Vec<IDWriteTextFormat>,
}
impl Painter {
    pub fn new(dpi: i32) -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                dpiX: dpi as f32,
                dpiY: dpi as f32,
                ..Default::default()
            })?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = target.CreateSolidColorBrush(&rgb(INK), None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut fonts = vec![];
            for (size, bold) in [
                (12.5, false),
                (14., false),
                (14., true),
                (16., true),
                (11., true),
                (21., true),
                (17., false),
            ] {
                let fmt = dw.CreateTextFormat(
                    if fonts.len() == 6 {
                        w!("Segoe MDL2 Assets")
                    } else {
                        w!("Microsoft YaHei UI")
                    },
                    None,
                    if bold {
                        DWRITE_FONT_WEIGHT_SEMI_BOLD
                    } else {
                        DWRITE_FONT_WEIGHT_NORMAL
                    },
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("zh-CN"),
                )?;
                fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                let dots = dw.CreateEllipsisTrimmingSign(&fmt)?;
                fmt.SetTrimming(
                    &DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        ..Default::default()
                    },
                    &dots,
                )?;
                fonts.push(fmt);
            }
            Ok(Self {
                accent: target.CreateSolidColorBrush(&rgb(0x245e91), None)?,
                dw,
                target,
                brush,
                fonts,
            })
        }
    }
    fn color(&self, c: u32) -> &ID2D1SolidColorBrush {
        unsafe {
            self.brush.SetColor(&rgb(c));
        }
        &self.brush
    }
    fn shape(&self, area: D2D_RECT_F, r: f32, c: u32, border: Option<u32>) {
        let rounded = D2D1_ROUNDED_RECT {
            rect: area,
            radiusX: r,
            radiusY: r,
        };
        unsafe {
            self.target.FillRoundedRectangle(&rounded, self.color(c));
            if let Some(b) = border {
                self.target
                    .DrawRoundedRectangle(&rounded, self.color(b), 1., None);
            }
        }
    }
    fn line(&self, a: (i32, i32), b: (i32, i32), c: u32, weight: f32) {
        let v = |(x, y): (i32, i32)| Vector2 {
            X: x as f32 + 0.5,
            Y: y as f32 + 0.5,
        };
        unsafe {
            self.target
                .DrawLine(v(a), v(b), self.color(c), weight, None);
        }
    }
    fn circle(&self, x: i32, y: i32, r: f32, c: u32, border: f32) {
        let circle = D2D1_ELLIPSE {
            point: Vector2 {
                X: x as f32,
                Y: y as f32,
            },
            radiusX: r,
            radiusY: r,
        };
        unsafe {
            if border == 0. {
                self.target.FillEllipse(&circle, self.color(c));
            } else {
                self.target
                    .DrawEllipse(&circle, self.color(c), border, None);
            }
        }
    }
    fn txt(&self, s: &str, area: D2D_RECT_F, style: usize, c: u32, align: DWRITE_TEXT_ALIGNMENT) {
        if area.right <= area.left || s.is_empty() {
            return;
        }
        let font = &self.fonts[style];
        unsafe {
            let _ = font.SetTextAlignment(align);
            self.target.DrawText(
                &s.encode_utf16().collect::<Vec<_>>(),
                font,
                &area,
                self.color(c),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
    fn text(&self, s: &str, area: D2D_RECT_F, style: usize, c: u32) {
        self.txt(s, area, style, c, DWRITE_TEXT_ALIGNMENT_LEADING);
    }
    fn center(&self, s: &str, area: D2D_RECT_F, style: usize, c: u32) {
        self.txt(s, area, style, c, DWRITE_TEXT_ALIGNMENT_CENTER);
    }
    fn right(&self, s: &str, area: D2D_RECT_F, style: usize, c: u32) {
        self.txt(s, area, style, c, DWRITE_TEXT_ALIGNMENT_TRAILING);
    }
    fn matched(&self, query: &str, s: &str, area: D2D_RECT_F, style: usize, c: u32) {
        if area.right <= area.left || s.is_empty() {
            return;
        }
        let ranges = crate::search::highlights(query, s, style == MINI);
        if !ranges.is_empty() {
            let font = &self.fonts[style];
            // The text layout copies the UTF-16 string and retains its drawing effects.
            unsafe {
                let _ = font.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                if let Ok(layout) = self.dw.CreateTextLayout(
                    &s.encode_utf16().collect::<Vec<_>>(),
                    font,
                    area.right - area.left,
                    area.bottom - area.top,
                ) {
                    for (start, end) in ranges {
                        let span = DWRITE_TEXT_RANGE {
                            startPosition: start,
                            length: end - start,
                        };
                        let _ = layout.SetFontWeight(DWRITE_FONT_WEIGHT_BOLD, span);
                        let _ = layout.SetDrawingEffect(&self.accent, span);
                    }
                    self.target.DrawTextLayout(
                        Vector2 {
                            X: area.left,
                            Y: area.top,
                        },
                        &layout,
                        self.color(c),
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                    return;
                }
            }
        }
        self.text(s, area, style, c);
    }
    fn folder_icon(&self, x: i32, y: i32) {
        self.shape(box_at(x - 10, y - 8, 10, 6), 2., 0xe6a02a, None);
        self.shape(box_at(x - 10, y - 6, 20, 13), 2., 0xf5b640, None);
        self.shape(box_at(x - 10, y - 4, 20, 12), 2., 0xffcb5a, None);
    }
    fn file_icon(&self, hit: &Hit, x: i32, y: i32) {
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
    fn header(&self, u: &Ui) {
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
                6,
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

    fn body(&self, u: &Ui) {
        let l = u.layout;
        if let Some(mode) = &u.preferences {
            self.options(u, mode);
            return;
        }
        self.header(u);
        if l.rows == 0 {
            return;
        }
        let width = l.width;
        let cols = l.cols();
        self.line((0, HEAD - 1), (width, HEAD - 1), LINE, 1.);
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
    pub(super) fn menu_row(
        &self,
        draw: &windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT,
        item: &super::results::MenuItem,
    ) -> Result<()> {
        use windows_sys::Win32::UI::Controls::ODS_SELECTED;
        let r = draw.rcItem;
        let w = super::dip(r.right - r.left);
        let gap = super::results::group_gap(item.id);
        let h = super::dip(r.bottom - r.top) - gap;
        let selected = !item.disabled && draw.itemState & ODS_SELECTED != 0;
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
        unsafe {
            self.target.BindDC(
                HDC(draw.hDC),
                &RECT {
                    left: r.left,
                    top: r.top,
                    right: r.right,
                    bottom: r.bottom,
                },
            )?;
            let dpi = super::dpi() as f32;
            self.target.SetDpi(dpi, dpi);
            self.target.BeginDraw();
            self.target.Clear(Some(&rgb(WHITE)));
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
                6,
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
            self.target.EndDraw(None, None)
        }
    }
    pub fn draw(
        &self,
        dc: windows_sys::Win32::Graphics::Gdi::HDC,
        width: i32,
        height: i32,
        u: &Ui,
    ) -> Result<()> {
        unsafe {
            self.target.BindDC(
                HDC(dc),
                &RECT {
                    left: 0,
                    top: 0,
                    right: width,
                    bottom: height,
                },
            )?;
            let scale = if u.preferences.is_some() {
                u.layout.width as f32 / OPTIONS_W as f32
            } else {
                1.
            };
            let dpi = super::dpi() as f32 * scale;
            self.target.SetDpi(dpi, dpi);
            self.target.BeginDraw();
            self.target.Clear(Some(&rgb(WHITE)));
            self.body(u);
            self.target.EndDraw(None, None)?;
            if u.preferences.is_some() {
                use windows_sys::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DrawIconEx};
                // The Direct2D draw has completed and the same UI-owned DC is still bound.
                let px = |n: f32| (n * dpi / 96.).round() as i32;
                DrawIconEx(
                    dc,
                    px(21.),
                    px(20.),
                    u.icon,
                    px(34.),
                    px(34.),
                    0,
                    std::ptr::null_mut(),
                    DI_NORMAL,
                );
            }
            Ok(())
        }
    }
}
