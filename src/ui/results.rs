//! Dispatch result actions against the original selection and picker.
use super::*;

#[derive(Clone)]
pub(super) struct MenuItem {
    pub id: i32,
    pub label: String,
    pub key: String,
    pub glyph: cpui::IconName,
    pub disabled: bool,
}

pub(super) fn group_gap(action: i32) -> i32 {
    if action == MORE { 8 } else { 0 }
}

pub(super) unsafe fn activate(h: HWND, locate: bool) {
    let Some(p) = ui(|u| u.current_hit()) else {
        return;
    };
    if ui(|u| u.dock.is_some()) {
        companion::act(h, &p, locate);
    } else {
        open_path(h, &p.path(), locate);
    }
}

pub(super) const BAR_ID: i32 = 11;
pub(super) const MORE: i32 = 12;
pub(super) const BAR_HEIGHT: i32 = 66;
pub(super) fn description(id: i32) -> (crate::i18n::Msg, cpui::IconName) {
    use crate::i18n::Msg;
    use cpui::IconName as I;
    match id {
        2 => (Msg::LocateItem, I::FolderOpen),
        3 => (Msg::ToggleStar, I::Star),
        actions::CUT => (Msg::Cut, I::Scissors),
        actions::COPY => (Msg::Copy, I::Copy),
        actions::PASTE => (Msg::ShortPaste, I::Clipboard),
        actions::RENAME => (Msg::Rename, I::Edit),
        actions::DELETE => (Msg::Delete, I::Trash),
        actions::PROPERTIES => (Msg::Properties, I::Info),
        actions::PATH => (Msg::CopyPath, I::Link),
        _ => unreachable!(),
    }
}

#[derive(Default)]
pub(super) struct Toolbar {
    pub buttons: Vec<MenuItem>,
    pub index: usize,
    pub selected: bool,
    pub root: HMENU,
    pub more: HMENU,
    pub expanded: bool,
}
impl Toolbar {
    fn choose(&self) -> i32 {
        self.buttons
            .get(self.index)
            .filter(|v| !v.disabled)
            .map_or(0, |v| v.id)
    }
}
unsafe fn bar_input(msg: &MSG) -> bool {
    let (root, count, selected, old) = ui(|u| {
        let bar = &u.toolbar;
        (bar.root, bar.buttons.len(), bar.selected, bar.index)
    });
    if count == 0 || root.is_null() {
        return false;
    }
    let mut rect = RECT::default();
    if GetMenuItemRect(null_mut(), root, 0, &mut rect) == 0 || rect.right <= rect.left {
        return false;
    }
    let keyboard = msg.message == WM_KEYDOWN;
    let next = if keyboard {
        if !selected {
            return false;
        }
        match msg.wParam as u16 {
            VK_LEFT if old > 0 => old - 1,
            VK_RIGHT => (old + 1) % count,
            _ => return false,
        }
    } else {
        let p = msg.pt;
        if p.x < rect.left || p.x >= rect.right || p.y < rect.top || p.y >= rect.bottom {
            return false;
        }
        ((p.x - rect.left) as usize * count) / (rect.right - rect.left) as usize
    };
    if next != old {
        ui(|u| u.toolbar.index = next);
        if selected {
            let popup = WindowFromPoint(POINT {
                x: rect.left + 1,
                y: rect.top + 1,
            });
            if !popup.is_null() && crate::providers::owner(popup) == Some(std::process::id()) {
                InvalidateRect(popup, null_mut(), 0);
            }
        }
    }
    keyboard
}

unsafe extern "system" fn menu_filter(code: i32, w: usize, l: isize) -> isize {
    if code == MSGF_MENU as i32 && l != 0 && !ui(|u| u.toolbar.expanded) {
        let msg = &*(l as *const MSG);
        if matches!(
            msg.message,
            WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_KEYDOWN
        ) && bar_input(msg)
        {
            return 1;
        }
        if msg.message == WM_KEYDOWN && matches!(msg.wParam as u16, VK_LEFT | VK_ESCAPE) {
            EndMenu();
            return 1;
        }
    }
    CallNextHookEx(null_mut(), code, w, l)
}

pub(super) unsafe fn result_menu(h: HWND, index: usize, pointer: Option<POINT>) {
    let Some(path) = ui(|u| {
        let path = u.hits.get(index)?;
        u.select(index);
        Some(path)
    }) else {
        return;
    };
    InvalidateRect(h, null_mut(), 0);
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    let attached = ui(|u| u.dock.as_ref().map(|d| d.picker));
    use crate::i18n::Msg;
    use cpui::IconName as Icon;
    let starred = ui(|u| u.starred(&path));
    let shortcut = |id| {
        let key = binding(id);
        if key.1 == 0 {
            String::new()
        } else {
            key.label()
        }
    };

    let file = path.kind() != Kind::Command;
    let root = path.path().file_name().is_none();
    let model = ui(|u| u.shared.read().unwrap().result_menu.clone());
    let mut items = Vec::new();
    let mut buttons = Vec::new();
    if attached.is_none() || path.size().is_none() {
        items.push(MenuItem {
            id: 1,
            label: if attached.is_some() {
                Msg::EnterFolder
            } else {
                Msg::EnterFile
            }
            .text()
            .into(),
            key: "Enter".into(),
            glyph: Icon::ExternalLink,
            disabled: false,
        });
    }
    use settings::Placement;
    let mut builtins = items.clone();
    for &(ref cmd, place) in &model.0 {
        let settings::MenuCommand::Builtin(id) = *cmd else {
            continue;
        };
        if !file && !matches!(id, 2 | 3 | actions::PATH) {
            continue;
        }
        let (mut label, glyph) = description(id);
        let top = place == Placement::Top;
        match id {
            2 if top => label = Msg::ShortFolder,
            3 => {
                label = match (starred, top) {
                    (true, true) => Msg::ShortUnstar,
                    (false, true) => Msg::Star,
                    (true, false) => Msg::Unstar,
                    (false, false) => Msg::AddStar,
                }
            }
            actions::PASTE if !top => {
                label = if path.size().is_none() {
                    Msg::PasteFolder
                } else {
                    Msg::PasteParent
                }
            }
            _ => {}
        }
        let key = match id {
            2 => shortcut(keys::LOCATE),
            3 => shortcut(keys::STAR),
            actions::PATH => shortcut(keys::COPY_PATH),
            actions::RENAME => shortcut(keys::RENAME),
            _ => String::new(),
        };
        let disabled = root && matches!(id, actions::CUT | actions::RENAME | actions::DELETE);
        let item = MenuItem {
            id,
            label: label.text().into(),
            key,
            glyph,
            disabled,
        };
        builtins.push(item);
    }
    let has_more = model.0.iter().any(|(cmd, p)| {
        *p == Placement::More
            && matches!(cmd,settings::MenuCommand::Builtin(id) if builtins.iter().any(|b|b.id==*id))
    });
    #[cfg(not(test))]
    let source = file.then(|| path.path());
    // The test search index has fictitious paths. Exercise the real Windows
    // menu against the test's own disposable file, never a user's file.
    #[cfg(test)]
    let source = file.then(|| ui(|u| u.config.clone()));
    let shell = if file || has_more {
        shell_menu::ShellMenu::new(source, model.clone(), builtins.clone())
    } else {
        None
    };
    for (cmd, p) in &model.0 {
        if *p == Placement::More {
            continue;
        }
        let item = match cmd {
            settings::MenuCommand::Builtin(id) => builtins.iter().find(|b| b.id == *id).cloned(),
            settings::MenuCommand::Windows { verb, .. } => {
                shell.as_ref().and_then(|s| s.lookup(verb))
            }
        };
        if let Some(item) = item {
            if *p == Placement::Top {
                buttons.push(item)
            } else {
                items.push(item)
            }
        }
    }
    let has_bar = !buttons.is_empty();
    if has_bar {
        items.insert(
            0,
            MenuItem {
                id: BAR_ID,
                label: Msg::QuickBar.text().into(),
                key: String::new(),
                glyph: Icon::More,
                disabled: false,
            },
        );
    }
    let more = shell.as_ref().map_or(null_mut(), |s| s.menu);
    if shell.is_some() {
        items.push(MenuItem {
            id: MORE,
            label: Msg::MoreOptions.text().into(),
            key: String::new(),
            glyph: Icon::More,
            disabled: false,
        });
    }
    if items.is_empty() {
        DestroyMenu(menu);
        return;
    }
    let skip_bar = has_bar && items.len() > 1;
    ui(|u| {
        u.menu_items = items.clone();
        u.toolbar = Toolbar {
            buttons,
            root: menu,
            more,
            ..Default::default()
        };
    });
    for item in &items {
        let mut label = wide(&item.label.replace('&', "&&"));
        let info = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as _,
            hSubMenu: if item.id == MORE { more } else { null_mut() },
            fMask: (if item.id == MORE { MIIM_SUBMENU } else { 0 })
                | MIIM_ID
                | MIIM_FTYPE
                | MIIM_STATE
                | MIIM_STRING,
            fType: MFT_OWNERDRAW,
            fState: if item.disabled {
                MFS_DISABLED
            } else {
                MFS_ENABLED
            },
            wID: item.id as _,
            dwTypeData: label.as_mut_ptr(),
            ..Default::default()
        };
        if InsertMenuItemW(menu, u32::MAX, 1, &info) == 0 && item.id == MORE {
            DestroyMenu(more);
        }
    }
    if let Some(s) = &shell {
        s.attach();
    }
    let filter = SetWindowsHookExW(
        WH_MSGFILTER,
        Some(menu_filter),
        null_mut(),
        windows_sys::Win32::System::Threading::GetCurrentThreadId(),
    );
    let flags = TPM_RETURNCMD | TPM_RIGHTBUTTON;
    let action = if let Some(at) = pointer {
        TrackPopupMenu(menu, flags, at.x, at.y, 0, h, null_mut())
    } else {
        // Exclude the entire visible row. With just the lower edge as a point,
        // Windows flips the popup over the filename when it runs out of space.
        let (layout, row) = ui(|u| (u.layout, u.row(index).saturating_sub(u.offset)));
        let top = layout.top + row as i32 * layout.row;
        let mut origin = POINT::default();
        ClientToScreen(h, &mut origin);
        let row = RECT {
            left: origin.x,
            right: origin.x + px(layout.width),
            top: origin.y + px(top - 2),
            bottom: origin.y + px(top + layout.row + 2),
        };
        let params = TPMPARAMS {
            cbSize: size_of::<TPMPARAMS>() as u32,
            rcExclude: row,
        };
        PostMessageW(h, WM_KEYDOWN, VK_DOWN as usize, 1);
        if skip_bar {
            PostMessageW(h, WM_KEYDOWN, VK_DOWN as usize, 1);
        }
        TrackPopupMenuEx(
            menu,
            flags | TPM_VERTICAL | TPM_WORKAREA,
            origin.x + px(56),
            row.bottom,
            h,
            &params,
        )
    };
    if !filter.is_null() {
        UnhookWindowsHookEx(filter);
    }
    shell_menu::ShellMenu::detach();
    let action = ui(|u| {
        let action = if action == BAR_ID {
            u.toolbar.choose()
        } else {
            action
        };
        u.toolbar = Default::default();
        u.menu_items.clear();
        u.menu_surface = None;
        action
    });
    DestroyMenu(menu);
    #[cfg(test)]
    if pointer.is_none() {
        super::gui_tests::MENU_RESULT.store(action, Ordering::SeqCst);
        return;
    }
    if let Some(s) = &shell
        && action >= 0x1000
    {
        ui(|u| u.picking = true);
        s.invoke(h, action);
        ui(|u| u.picking = false);
        return;
    }
    if (actions::CUT..=actions::PROPERTIES).contains(&action) {
        actions::apply(h, path, action);
        return;
    }
    if action == 3 {
        shelf::toggle(h, Some(path));
        return;
    }
    if matches!(action, 1 | 2) {
        if let Some(p) = attached {
            if ui(|u| u.dock.as_ref().is_some_and(|d| d.picker == p)) {
                companion::act(h, &path, action == 2);
            }
        } else if ui(|u| u.dock.is_none()) {
            open_path(h, &path.path(), action == 2);
        }
    }
}

unsafe fn open_path(h: HWND, p: &std::path::Path, locate: bool) {
    use std::os::windows::ffi::OsStrExt;
    let wide_path =
        |p: &std::path::Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let path = wide_path(p);
    if !ui(|u| u.keep_open()) {
        hide(h);
    }
    let open = |path: &[u16]| {
        ShellExecuteW(
            null_mut(),
            w!("open"),
            path.as_ptr(),
            null_mut(),
            null_mut(),
            SW_SHOWNORMAL,
        ) as isize
            > 32
    };
    let ok = if locate {
        // With cidl=0 the absolute PIDL identifies the item to select in its parent.
        let mut pidl = null_mut();
        let mut shown = false;
        if SHParseDisplayName(path.as_ptr(), null_mut(), &mut pidl, 0, null_mut()) >= 0
            && !pidl.is_null()
        {
            shown = SHOpenFolderAndSelectItems(pidl, 0, null_mut(), 0) >= 0;
            CoTaskMemFree(pidl.cast());
        }
        shown || p.parent().is_some_and(|parent| open(&wide_path(parent)))
    } else {
        open(&path)
    };
    if !ok {
        search::probe_missing(ui(|u| u.search.tx.clone()), p.to_owned());
        prompt::error(h, crate::i18n::Msg::OpenError);
    }
}
