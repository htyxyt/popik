mod options;
mod search_view;
mod surface;
use crate::i18n::Msg;
use cpui::{IconName as Icon, Response, Ui as View};
pub(super) use surface::Interaction;
fn color(value: u32) -> Color {
    Color::hex(value)
}
impl Interaction {
    fn response(&mut self, r: Response, t: Target) {
        self.hand |= r.hovered();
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
