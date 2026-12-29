//! Ctrl+G exists only while a shell picker is active. It never submits files.
use super::*;
use crate::jump::picker::{self, Picker};
use std::{path::PathBuf, sync::mpsc};

pub const HOTKEY: usize = 52;
pub const READY: u32 = WM_APP + 14;
type Items = Vec<(String, PathBuf)>;
#[derive(Default)]
pub struct State {
    bound: Option<Picker>,
    loading: Option<mpsc::Receiver<(Picker, Arc<settings::Settings>, Items)>>,
}

pub unsafe fn bind(h: HWND, target: Option<Picker>) {
    let p = target.filter(|p| p.hwnd() != h && p.valid() && p.hwnd() == picker::active());
    if ui(|u| u.manual.bound) == p {
        return;
    }
    UnregisterHotKey(h, HOTKEY as i32);
    let bound = p.filter(|_| register(h, HOTKEY as i32, keys::Chord(MOD_CONTROL, VK_G)));
    ui(|u| {
        u.manual.bound = bound;
        u.manual.loading = None;
    });
}

fn current(h: HWND, p: Picker) -> bool {
    let active = picker::active();
    p.valid()
        && ui(|u| {
            u.preferences.is_none()
                && u.manual.bound == Some(p)
                && (active == p.hwnd()
                    || active == h && u.dock.as_ref().is_some_and(|d| d.picker == p && !d.pending))
        })
}

fn choices(mut rows: Items, settings: &settings::Settings) -> Items {
    let mut seen = std::collections::HashSet::new();
    rows.extend(
        settings
            .favorites
            .iter()
            .filter(|f| f.folder)
            .map(|f| (crate::i18n::Msg::Star.text().into(), f.path.clone())),
    );
    rows.retain(|(_, p)| p.is_absolute() && seen.insert(p.to_string_lossy().to_lowercase()));
    rows
}

pub unsafe fn request(h: HWND) {
    let Some(p) = ui(|u| u.manual.bound) else {
        return;
    };
    if !current(h, p) {
        bind(h, None);
        return;
    }
    let (tx, rx) = mpsc::channel();
    let Some(settings) = ui(|u| {
        if u.manual.loading.is_some() {
            return None;
        }
        u.manual.loading = Some(rx);
        Some(u.shared.read().unwrap().clone())
    }) else {
        return;
    };
    let popup = h as usize;
    std::thread::spawn(move || {
        crate::i18n::set(settings.language);
        let rows = choices(
            if cfg!(test) {
                vec![]
            } else {
                jump::opened(&settings.managers)
            },
            &settings,
        );
        if tx.send((p, settings, rows)).is_ok() {
            // The UI thread owns the receiver and rechecks the picker before use.
            PostMessageW(popup as HWND, READY, 0, 0);
        }
    });
}

// Keep number shortcuts without putting window or item numbers in the labels.
// The disabled header occupies position zero in this local menu.
unsafe extern "system" fn shortcut(
    h: HWND,
    msg: u32,
    w: usize,
    l: isize,
    _: usize,
    count: usize,
) -> isize {
    if msg == WM_MENUCHAR {
        let key = w & 0xffff;
        if (49..=57).contains(&key) && key - 48 <= count {
            return ((MNC_EXECUTE as isize) << 16) | (key - 48) as isize;
        }
    }
    DefSubclassProc(h, msg, w, l)
}

pub unsafe fn show(h: HWND) {
    let Some((p, settings, rows)) = ui(|u| {
        let ready = u.manual.loading.as_ref()?.try_recv().ok()?;
        u.manual.loading = None;
        Some(ready)
    }) else {
        return;
    };
    if !current(h, p) || !ui(|u| Arc::ptr_eq(&settings, &u.shared.read().unwrap())) {
        return;
    }
    let mut rect = RECT::default();
    if GetWindowRect(p.hwnd(), &mut rect) == 0 {
        return;
    }
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    AppendMenuW(
        menu,
        MF_DISABLED,
        0,
        if rows.is_empty() {
            wide_msg!(NoFolders)
        } else {
            wide_msg!(Jump)
        },
    );
    for (i, (label, path)) in rows.iter().enumerate() {
        let text = format!("{label}\t{}", path.display())
            .replace('&', "&&")
            .replace(['\n', '\r'], " ");
        AppendMenuW(menu, 0, i + 1, wide(&text).as_ptr());
    }
    // A local menu owner also works when the search companion is disabled.
    // Never use a foreign HWND as the owner of a popup menu.
    let d = scale::target(
        h,
        MonitorFromWindow(p.hwnd(), MONITOR_DEFAULTTONEAREST),
        rect,
    );
    let x = rect.left + 40 * d / 96;
    let y = rect.top + 64 * d / 96;
    ui(|u| u.picking = true);
    let owner = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        w!("STATIC"),
        w!("Popik.ManualMenu"),
        WS_POPUP | WS_VISIBLE,
        x,
        y,
        1,
        1,
        null_mut(),
        null_mut(),
        GetModuleHandleW(null_mut()),
        null_mut(),
    );
    let mut action = 0;
    if !owner.is_null() {
        SetWindowSubclass(owner, Some(shortcut), 1, rows.len());
        SetForegroundWindow(owner);
        action = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            x,
            y,
            0,
            owner,
            null_mut(),
        );
        if GetForegroundWindow() == owner && p.valid() {
            SetForegroundWindow(p.hwnd());
        }
        DestroyWindow(owner);
    }
    DestroyMenu(menu);
    ui(|u| u.picking = false);
    if action > 0
        && let Some((_, path)) = rows.get(action as usize - 1)
        && current(h, p)
    {
        companion::apply(h, p, path.clone(), false);
    }
}

#[test]
fn deduplicate_locations_and_skip_files() {
    let mut s = settings::Settings::default();
    s.add_favorite(r"D:\项目".into(), true).unwrap();
    s.add_favorite(r"D:\文档".into(), true).unwrap();
    s.add_favorite(r"D:\报告.doc".into(), false).unwrap();
    let rows = choices(vec![("Arke".into(), r"d:\项目".into())], &s);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].0, "Arke");
    assert_eq!(rows[1].0, crate::i18n::Msg::Star.text());
}
