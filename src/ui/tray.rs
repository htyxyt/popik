//! The tray shares menu rendering, never the result action dispatcher.
use super::*;
use crate::i18n::Msg;
use cpui::IconName as Icon;
use popup::Row;
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};

const SEARCH: i32 = 101;
const FOLLOW: i32 = 102;
const INDEX: i32 = 103;
const SETTINGS: i32 = 104;
const ABOUT: i32 = 105;
const QUIT: i32 = 106;

fn status(state: search::CacheState, partial: bool, count: usize) -> String {
    use search::CacheState::*;
    let state = match state {
        Building | Expanding => Msg::TrayIndexing,
        Checking => Msg::TrayChecking,
        Saving => Msg::TraySaving,
        Unavailable => Msg::TrayCacheError,
        Restored | Saved if partial => Msg::TrayPartial,
        Restored | Saved => Msg::TrayReady,
    };
    format!("{} · {}", state.text(), render::grouped_count(count))
}

fn rows(wake: String, following: bool, summary: String, editing: bool) -> Vec<Row> {
    let mut rows = Vec::new();
    for (id, msg, glyph) in [
        (SEARCH, Msg::TraySearch, Icon::Search),
        (FOLLOW, Msg::AutoJumpGroup, Icon::ArrowRight),
        (INDEX, Msg::Index, Icon::Database),
        (SETTINGS, Msg::Settings, Icon::Settings),
        (ABOUT, Msg::About, Icon::Info),
        (QUIT, Msg::TrayQuit, Icon::Power),
    ] {
        let mut row = Row::command(results::MenuItem {
            id,
            label: msg.text().into(),
            glyph,
            key: match id {
                SEARCH => wake.clone(),
                INDEX => summary.clone(),
                _ => String::new(),
            },
            disabled: editing && matches!(id, INDEX | ABOUT),
        });
        row.gap = if matches!(id, INDEX | QUIT) { 8 } else { 0 };
        row.toggle = (id == FOLLOW).then_some(following);
        rows.push(row);
    }
    rows
}

unsafe fn native_requested() -> bool {
    let mut reader = 0i32;
    let mut contrast = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // Both outputs live on this UI thread for the duration of the synchronous queries.
    SystemParametersInfoW(SPI_GETSCREENREADER, 0, (&raw mut reader).cast(), 0);
    SystemParametersInfoW(
        SPI_GETHIGHCONTRAST,
        contrast.cbSize,
        (&raw mut contrast).cast(),
        0,
    );
    reader != 0 || contrast.dwFlags & HCF_HIGHCONTRASTON != 0
}

// Keep system menu accessibility and a way to exit if a popup cannot be created.
unsafe fn native(h: HWND, p: POINT, rows: &[Row]) -> i32 {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return 0;
    }
    for row in rows {
        if row.gap != 0 {
            AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
        }
        let item = &row.item;
        let mut flags = if item.disabled { MF_GRAYED } else { 0 };
        if row.toggle == Some(true) {
            flags |= MF_CHECKED;
        }
        let mut title = item.label.clone();
        if !item.key.is_empty() {
            title.push('\t');
            title.push_str(&item.key);
        }
        AppendMenuW(menu, flags, item.id as usize, wide(&title).as_ptr());
    }
    SetForegroundWindow(h);
    let choice = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        p.x,
        p.y,
        0,
        h,
        null_mut(),
    );
    DestroyMenu(menu);
    PostMessageW(h, WM_NULL, 0, 0);
    choice
}

pub(super) unsafe fn show_menu(h: HWND) {
    let mut at = POINT::default();
    if GetCursorPos(&mut at) == 0 && !cfg!(test) {
        return;
    }
    ui(|u| u.picking = true);
    let entries = || {
        ui(|u| {
            rows(
                u.shared.read().unwrap().keys.bindings[keys::WAKE].label(),
                !u.paused,
                status(u.index.state, u.partial, u.count),
                u.preferences.as_ref().is_some_and(Draft::editing),
            )
        })
    };
    let choice = if !cfg!(test) && native_requested() {
        native(h, at, &entries())
    } else {
        let monitor = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
        let d = scale::target(
            h,
            monitor,
            RECT {
                left: at.x,
                right: at.x,
                top: at.y,
                bottom: at.y,
            },
        );
        let anchor = popup::Anchor {
            at,
            above: at.y,
            dpi: d,
            width: 280,
        };
        popup::tray(anchor, entries()).unwrap_or_else(|| native(h, at, &entries()))
    };
    ui(|u| u.picking = false);
    if IsWindow(h) == 0 {
        return;
    }
    match choice {
        SEARCH => show(h, false),
        SETTINGS => show(h, true),
        INDEX | ABOUT => {
            show(h, true);
            if ui(|u| u.preferences.as_ref().is_some_and(|d| !d.editing())) {
                dispatch(
                    h,
                    Target::Tab(if choice == INDEX {
                        Page::Folders
                    } else {
                        Page::About
                    }),
                    false,
                );
            }
        }
        FOLLOW => ui(|u| {
            u.paused = !u.paused;
            jump::ENABLED.store(!u.paused, Ordering::Relaxed);
        }),
        QUIT => {
            DestroyWindow(h);
        }
        _ => {}
    }
    if choice == FOLLOW {
        InvalidateRect(h, null_mut(), 0);
    }
}

#[test]
fn tray_state_and_settings_editor_guard() {
    use search::CacheState::*;
    for language in crate::i18n::Language::ALL {
        crate::i18n::set(*language);
        let ready = status(Saved, false, 1234567);
        assert!(ready.contains("1,234,567"));
        for state in [Building, Expanding, Checking, Saving, Unavailable] {
            assert_ne!(ready, status(state, false, 1234567));
        }
        assert_ne!(ready, status(Restored, true, 1234567));
        let items = rows("Alt + X".into(), false, ready, true);
        assert_eq!(items[0].item.key, "Alt + X");
        assert_eq!(items[1].toggle, Some(false));
        assert_eq!(
            items
                .iter()
                .filter(|r| r.item.disabled)
                .map(|r| r.item.id)
                .collect::<Vec<_>>(),
            [INDEX, ABOUT]
        );
    }
    crate::i18n::set(crate::i18n::Language::ZhCn);
}
