//! One top-level window per UI thread. Keep conversion independent of Ui borrows:
//! WM_SETFONT and SetWindowPos can synchronously re-enter the window procedure.
use super::*;
use std::cell::Cell;
thread_local! {
    static CURRENT: Cell<i32> = Cell::new(unsafe {GetDpiForSystem() as i32}.max(96));
}
pub(super) fn dpi() -> i32 {
    CURRENT.get()
}
pub(super) fn px(x: i32) -> i32 {
    (x * dpi() + x.signum() * 48) / 96
}
pub(super) fn dip(x: i32) -> i32 {
    let scale = dpi();
    (x * 96 + x.signum() * scale / 2) / scale
}
pub(super) fn fit(px_limit: i32) -> i32 {
    px_limit.max(0) * 96 / dpi()
}

pub(super) unsafe fn initialize(h: HWND) {
    let d = GetDpiForWindow(h);
    if d != 0 {
        CURRENT.set(d as i32);
    }
}

// A foreign dialog can be DPI-unaware. Ask a hidden 1px native window only
// when targeting another display, before positioning our visible popup.
pub(super) unsafe fn target(h: HWND, monitor: HMONITOR, work: RECT) -> i32 {
    if MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) == monitor {
        return dpi();
    }
    let probe = CreateWindowExW(
        WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
        w!("STATIC"),
        null_mut(),
        WS_POPUP,
        work.left + (work.right - work.left) / 2,
        work.top + (work.bottom - work.top) / 2,
        1,
        1,
        null_mut(),
        null_mut(),
        null_mut(),
        null_mut(),
    );
    if probe.is_null() {
        return dpi();
    }
    let d = GetDpiForWindow(probe);
    DestroyWindow(probe);
    if d == 0 { dpi() } else { d as i32 }
}

pub(super) unsafe fn font(height: i32) -> HFONT {
    weighted_font(height, 400)
}

pub(super) unsafe fn weighted_font(height: i32, weight: i32) -> HFONT {
    CreateFontW(
        -height,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        0,
        0,
        CLEARTYPE_QUALITY as u32,
        0,
        w!("Microsoft YaHei UI"),
    )
}

pub(super) unsafe fn apply(next: i32) {
    if next <= 0 || next == dpi() {
        return;
    }
    CURRENT.set(next);
    let replacement = icon();
    let old = ui(|u| {
        u.hover = Target::None;
        if replacement.is_null() {
            null_mut()
        } else {
            std::mem::replace(&mut u.icon, replacement)
        }
    });
    if !old.is_null() {
        DestroyIcon(old);
    }
}

// Moving the owner does not move an edit in client coordinates. Avoid
// repainting it (and its IME composition) on every attached search result.
unsafe fn place_edit(h: HWND, x: i32, y: i32, w: i32, height: i32) {
    let mut r = RECT::default();
    if GetWindowRect(h, &mut r) != 0 {
        let mut origin = POINT {
            x: r.left,
            y: r.top,
        };
        if ScreenToClient(GetParent(h), &mut origin) != 0
            && (origin.x, origin.y, r.right - r.left, r.bottom - r.top) == (x, y, w, height)
        {
            return;
        }
    }
    SetWindowPos(
        h,
        null_mut(),
        x,
        y,
        w,
        height,
        SWP_NOACTIVATE | SWP_NOZORDER,
    );
}

// Settings reflow first and scale only below the minimum layout. Keep the editor
// aligned with CPUI and the hit testing transform, without resetting IME text.
pub(super) unsafe fn controls() {
    let (edit, field, l, prefs, rename, form, finding) = ui(|u| {
        (
            u.edit,
            u.keyword,
            u.layout,
            u.preferences.is_some(),
            u.renaming.as_ref().map(|_| {
                u.layout.top + u.row(u.selected).saturating_sub(u.offset) as i32 * u.layout.row
            }),
            u.preferences.as_ref().is_some_and(Draft::editing),
            u.preferences.as_ref().is_some_and(|d| d.finder.is_some()),
        )
    });
    let scale = |v: i32| {
        if prefs {
            (v as f32 * l.frame.scale(l.width) * dpi() as f32 / 96.).round() as i32
        } else {
            px(v)
        }
    };
    use render::settings_style as style;
    let height = scale(if prefs { style::HEADING } else { 21 });
    if ui(|u| u.font_height) != height {
        let next = font(height);
        if !next.is_null() {
            SendMessageW(edit, WM_SETFONT, next as usize, 1);
            SendMessageW(field, WM_SETFONT, next as usize, 1);
            let old = ui(|u| {
                u.font_height = height;
                std::mem::replace(&mut u.font, next)
            });
            DeleteObject(old);
        }
    }
    if !prefs {
        let right = search_right_inset(ui(|u| u.dock.is_none()));
        place_edit(
            edit,
            px(SEARCH_LEFT),
            px(19),
            px(l.width - SEARCH_LEFT - right),
            px(32),
        );
    }
    if form || finding {
        place_edit(
            field,
            scale(l.frame.left() + 18),
            scale((if finding { FIND_Y } else { EDIT_Y }) + style::EDIT_INSET),
            scale(l.frame.right() - l.frame.left() - 36),
            scale(style::EDIT_HEIGHT),
        );
    } else if let Some(y) = rename {
        place_edit(field, px(55), px(y + 2), px(l.width - 85), px(27));
    }
}

#[test]
fn conversions_and_companions() {
    let old = dpi();
    for d in [96, 120, 144, 168, 192, 240, 288] {
        CURRENT.set(d);
        for i in -1200..=1200 {
            assert_eq!(dip(px(i)), i);
        }
        assert!(px(fit(1918)) <= 1918);
        for (w, h) in [(1920, 1032), (1366, 720), (3840, 2100), (1024, 720)] {
            let layout = Layout::measure(
                Mode::Quick,
                SearchInput::Empty,
                0,
                true,
                (fit(w), fit(h)),
                (0, 0),
            );
            assert!(px(layout.width) <= w && px(layout.height) <= h);
            let frame = layout.frame;
            assert!(frame.right() - frame.left() >= 662);
            let factor = frame.scale(layout.width);
            assert!((frame.height as f32 * factor - layout.height as f32).abs() < 2.);
            if fit(w) >= 900 && fit(h) >= 512 {
                assert_eq!(factor, 1.);
            }
        }
        companion::fits_work_area_and_keeps_buttons_clear();
    }
    CURRENT.set(old);
}
