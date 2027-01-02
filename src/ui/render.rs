mod menu_editor;
mod options;
mod search_view;
pub(super) mod settings_style;
mod surface;
use crate::i18n::Msg;
use cpui::{IconName as Icon, Response, Ui as View};
pub(super) use surface::{Interaction, menu_row};
fn color(value: u32) -> Color {
    Color::hex(value)
}
impl Interaction {
    fn clickable(&mut self, r: &Response) {
        if r.hovered() {
            self.cursor = cpui::CursorIcon::Pointer;
        }
    }
    fn response(&mut self, r: Response, t: Target) {
        if self.navigating && r.focused() {
            match t {
                Target::Edit(i)
                | Target::Remove(i)
                | Target::Scan(i)
                | Target::Record(i)
                | Target::Behavior(i) => self.focused_row = Some(i),
                _ => {}
            }
        }
        self.clickable(&r);
        if r.clicked() || r.changed() {
            self.action = Some(t);
        }
    }
}
fn gap(ui: &mut View<'_>, h: i32) {
    ui.row().h(h).children(|_| {});
}

use super::{Ui, layout::*};
use crate::keys;
use crate::{
    search::{Column, Hit, Kind},
    settings::Mode,
};
use cpui::{Color, Frame, Rect, Stroke};
pub(super) use surface::{Present, Surface};
use windows_sys::Win32::{
    Foundation::{FILETIME, SYSTEMTIME},
    System::Time::*,
};
pub(super) const INK: u32 = 0x18243b;
pub(super) const SUB: u32 = 0x63728b;
const LINE: u32 = 0xe5eaf1;
pub(super) const BLUE: u32 = 0x396c98;
pub(super) const SOFT: u32 = 0xeaf3fa;
pub(super) const WHITE: u32 = 0xffffff;
const TINT: u32 = 0xf3f6fb;
pub(super) fn grouped_count(n: usize) -> String {
    let count = n.to_string();
    let mut grouped = String::new();
    for (i, c) in count.chars().enumerate() {
        if i > 0 && (count.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(c);
    }
    grouped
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

pub(super) struct PlaceRow {
    pub title: String,
    pub path: Option<String>,
    pub selected: bool,
}
impl cpui::App for PlaceRow {
    fn ui(&mut self, ui: &mut View<'_>) {
        ui.row()
            .w_fill()
            .h_fill()
            .p(3)
            .bg(color(WHITE))
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .h_fill()
                    .gap(12)
                    .px(12)
                    .items_center()
                    .rounded(7)
                    .bg(color(if self.selected { SOFT } else { WHITE }))
                    .children(|ui| {
                        if let Some(path) = &self.path {
                            ui.icon(if self.title == Msg::Star.text() {
                                Icon::Star
                            } else {
                                Icon::FolderOpen
                            })
                            .size(19)
                            .text_color(color(BLUE));
                            ui.column().w_fill().gap(2).children(|ui| {
                                ui.text(&self.title)
                                    .font_semibold()
                                    .text_color(color(if self.selected { BLUE } else { INK }))
                                    .truncate()
                                    .w_fill();
                                ui.text(path).text_size(13).muted().truncate().w_fill();
                            });
                        } else {
                            ui.text(&self.title).muted().font_semibold().text_size(13);
                        }
                    });
            });
    }
}
