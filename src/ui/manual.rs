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

struct Menu<'a> {
    rows: &'a Items,
    dpi: i32,
    width: i32,
    surface: RefCell<Option<Box<Surface>>>,
}
// The subclass is removed before the stack-owned menu and its rows expire.
// The disabled header occupies position zero in this local menu.
unsafe extern "system" fn shortcut(
    h: HWND,
    msg: u32,
    w: usize,
    l: isize,
    _: usize,
    data: usize,
) -> isize {
    let menu = &*(data as *const Menu<'_>);
    let count = menu.rows.len();
    if msg == WM_MEASUREITEM && w == 0 && l != 0 {
        let m = &mut *(l as *mut MEASUREITEMSTRUCT);
        if m.CtlType == ODT_MENU {
            m.itemHeight = ((if m.itemID == 0 { 36 } else { 56 }) * menu.dpi / 96) as u32;
            m.itemWidth = menu.width as u32;
            return 1;
        }
    }
    if msg == WM_DRAWITEM && w == 0 && l != 0 {
        let d = &*(l as *const DRAWITEMSTRUCT);
        let i = d.itemID as usize;
        if d.CtlType == ODT_MENU && i <= count {
            let path = if i == 0 {
                None
            } else {
                Some(menu.rows[i - 1].1.to_string_lossy())
            };
            let title = if i > 0 {
                &menu.rows[i - 1].0
            } else if count == 0 {
                crate::i18n::Msg::NoFolders.text()
            } else {
                crate::i18n::Msg::Jump.text()
            };
            let mut row = render::PlaceRow {
                title: title.to_owned(),
                path: path.map(|s| s.into_owned()),
                selected: d.itemState & ODS_SELECTED != 0,
                number: i,
            };
            if Surface::present(
                &mut menu.surface.borrow_mut(),
                d.hDC,
                d.rcItem,
                menu.dpi as f32 / 96.,
                &mut row,
            ) {
                return 1;
            }
        }
    }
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
    let title = if rows.is_empty() {
        crate::i18n::Msg::NoFolders
    } else {
        crate::i18n::Msg::Jump
    };
    AppendMenuW(menu, MF_DISABLED, 0, wide(title.text()).as_ptr());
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
    let mut bar = RECT::default();
    let attached = ui(|u| u.dock.as_ref().is_some_and(|dock| dock.picker == p))
        && IsWindowVisible(h) != 0
        && GetWindowRect(h, &mut bar) != 0;
    let gap = (4 * d / 96).max(1);
    let (x, y) = if attached {
        bar.bottom = bar.top + HEAD * d / 96 + gap;
        bar.top -= gap;
        (bar.left + gap, bar.bottom)
    } else {
        (rect.left + 40 * d / 96, rect.top + 64 * d / 96)
    };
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
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as _,
            ..Default::default()
        };
        let mut width = (456 * d / 96).min((bar.right - bar.left - 6 * gap).max(1));
        if GetMonitorInfoW(MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST), &mut mi) != 0 {
            width = width.min((mi.rcWork.right - mi.rcWork.left - 64).max(1));
        }
        let context = Menu {
            rows: &rows,
            dpi: d,
            width,
            surface: RefCell::new(None),
        };
        if SetWindowSubclass(owner, Some(shortcut), 1, (&raw const context) as usize) != 0
            && attached
        {
            for i in 0..=rows.len() {
                let info = MENUITEMINFOW {
                    cbSize: size_of::<MENUITEMINFOW>() as _,
                    fMask: MIIM_FTYPE,
                    fType: MFT_OWNERDRAW,
                    ..Default::default()
                };
                SetMenuItemInfoW(menu, i as _, 1, &info);
            }
        }
        SetForegroundWindow(owner);
        action = if attached {
            let params = TPMPARAMS {
                cbSize: size_of::<TPMPARAMS>() as _,
                rcExclude: bar,
            };
            TrackPopupMenuEx(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_VERTICAL | TPM_WORKAREA,
                x,
                y,
                owner,
                &params,
            )
        } else {
            TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                x,
                y,
                0,
                owner,
                null_mut(),
            )
        };
        if GetForegroundWindow() == owner && p.valid() {
            SetForegroundWindow(p.hwnd());
        }
        RemoveWindowSubclass(owner, Some(shortcut), 1);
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
