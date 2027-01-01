//! Settings-only typography and states. Sizes are logical pixels before DPI scaling.
use super::{INK, SOFT, TINT, View, WHITE, color};
use cpui::{Element, Text, Theme};
use std::fmt::Display;

pub const BRAND: i32 = 22;
pub const TITLE: i32 = 20;
pub const HEADING: i32 = 17;
pub const LABEL: i32 = 15;
pub const BODY: i32 = 14;
pub const META: i32 = 13;

pub const MUTED: u32 = 0x556781;
pub const LINE: u32 = 0xd7e1ec;
pub const ROW: u32 = 0xf7f9fc;
pub const SELECTED: u32 = 0xe1effb;
pub const FOCUS: u32 = 0x85abcf;
pub const GRIP: u32 = 0x768aa3;
pub const SUCCESS: u32 = 0x117a60;
pub const WARNING: u32 = 0x995311;
pub const ERROR: u32 = 0xb23842;

pub const RADIUS: i32 = 8;
pub const PANEL_RADIUS: i32 = 10;
pub const GUTTER: i32 = 12;
pub const ACTION_WIDTH: i32 = 96;
pub const EDIT_INSET: i32 = 11;
pub const FIELD_HEIGHT: i32 = 48;
pub const EDIT_HEIGHT: i32 = FIELD_HEIGHT - 2 * EDIT_INSET;

pub fn theme(base: Theme) -> Theme {
    Theme {
        foreground: color(INK),
        muted_foreground: color(MUTED),
        muted: color(TINT),
        border: color(LINE),
        border_strong: color(0xb6c7d9),
        background: color(WHITE),
        success: color(SUCCESS),
        warning: color(WARNING),
        danger: color(ERROR),
        font_size: BODY as f32,
        font_size_sm: META as f32,
        font_size_heading: HEADING as f32,
        font_size_title: TITLE as f32,
        radius: RADIUS as f32,
        radius_lg: PANEL_RADIUS as f32,
        ..base
    }
}

pub fn heading(ui: &mut View<'_>, text: impl Display) {
    ui.text(text)
        .text_size(HEADING)
        .font_semibold()
        .text_color(color(INK));
}

pub fn label<'u, 'a>(ui: &'u mut View<'a>, text: impl Display) -> Element<'u, 'a, Text> {
    ui.text(text).text_size(LABEL).font_semibold()
}

pub fn meta<'u, 'a>(ui: &'u mut View<'a>, text: impl Display) -> Element<'u, 'a, Text> {
    ui.text(text).text_size(META).muted()
}

pub fn fill(selected: bool, idle: u32) -> cpui::Color {
    color(if selected { SELECTED } else { idle })
}

pub fn hover(selected: bool) -> cpui::Color {
    fill(selected, SOFT)
}

#[test]
fn settings_text_contrast() {
    fn luminance(rgb: u32) -> f64 {
        let channel = |shift: u32| {
            let c = ((rgb >> shift) & 255) as f64 / 255.;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
    }
    use super::BLUE;
    for fg in [INK, MUTED, BLUE, WARNING, ERROR] {
        for bg in [WHITE, ROW, TINT, SOFT, SELECTED] {
            let contrast = (luminance(bg) + 0.05) / (luminance(fg) + 0.05);
            assert!(
                contrast >= 4.5,
                "{fg:06x} on {bg:06x} has contrast {contrast:.2}"
            );
        }
    }
}
