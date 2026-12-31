//! Dispatch result actions against the original selection and picker.
use super::*;

#[derive(Clone)]
pub(super) struct MenuItem {
    pub id: i32,
    pub label: crate::i18n::Msg,
    pub key: String,
    pub glyph: cpui::IconName,
    pub disabled: bool,
}

pub(super) fn group_gap(action: i32) -> i32 {
    if matches!(action, actions::CUT | actions::RENAME) {
        8
    } else {
        0
    }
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

// Keep the selected path stable while the native menu runs its own message loop.
unsafe extern "system" fn menu_filter(code: i32, w: usize, l: isize) -> isize {
    // Active only in this thread's native menu loop.
    if code == MSGF_MENU as i32 && l != 0 {
        let msg = &*(l as *const MSG);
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
    let mut items = Vec::new();
    let mut add = |id, label, key, glyph, disabled| {
        items.push(MenuItem {
            id,
            label,
            key,
            glyph,
            disabled,
        });
    };
    if attached.is_none() || path.size().is_none() {
        add(
            1,
            if attached.is_some() {
                Msg::EnterFolder
            } else {
                Msg::EnterFile
            },
            "Enter".into(),
            Icon::ExternalLink,
            false,
        );
    }
    add(
        2,
        Msg::LocateItem,
        shortcut(keys::LOCATE),
        Icon::FolderOpen,
        false,
    );
    add(
        3,
        if starred { Msg::Unstar } else { Msg::AddStar },
        shortcut(keys::STAR),
        Icon::Star,
        false,
    );
    let file = path.kind() != Kind::Command;
    let root = path.path().file_name().is_none();
    if file {
        add(actions::CUT, Msg::Cut, String::new(), Icon::Scissors, root);
        add(actions::COPY, Msg::Copy, String::new(), Icon::Copy, false);
        add(
            actions::PASTE,
            if path.size().is_none() {
                Msg::PasteFolder
            } else {
                Msg::PasteParent
            },
            String::new(),
            Icon::Clipboard,
            false,
        );
    }
    add(
        actions::PATH,
        Msg::CopyPath,
        shortcut(keys::COPY_PATH),
        Icon::Link,
        false,
    );
    if file {
        add(
            actions::RENAME,
            Msg::Rename,
            shortcut(keys::RENAME),
            Icon::Edit,
            root,
        );
        add(
            actions::DELETE,
            Msg::Delete,
            String::new(),
            Icon::Trash,
            root,
        );
        add(
            actions::PROPERTIES,
            Msg::Properties,
            String::new(),
            Icon::Info,
            false,
        );
    }
    for item in &items {
        let mut label = wide(item.label.text());
        let info = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as _,
            fMask: MIIM_ID | MIIM_FTYPE | MIIM_STATE | MIIM_STRING,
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
        InsertMenuItemW(menu, u32::MAX, 1, &info);
    }
    ui(|u| u.menu_items = items);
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
    DestroyMenu(menu);
    ui(|u| {
        u.menu_items.clear();
        u.menu_surface = None;
    });
    #[cfg(test)]
    if pointer.is_none() {
        super::gui_tests::MENU_RESULT.store(action, Ordering::SeqCst);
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
        MessageBoxW(h, wide_msg!(OpenError), w!("Popik"), MB_ICONWARNING);
    }
}
