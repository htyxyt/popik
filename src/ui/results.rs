//! Dispatch result actions against the original selection and picker.
use super::*;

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
        if msg.message == WM_KEYDOWN && msg.wParam == VK_LEFT as usize {
            EndMenu();
            return 1;
        }
    }
    CallNextHookEx(null_mut(), code, w, l)
}

pub(super) unsafe fn result_menu(h: HWND, index: usize, at: POINT, keyboard: bool) {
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
    if attached.is_none() || path.size().is_none() {
        AppendMenuW(
            menu,
            0,
            1,
            if attached.is_some() {
                wide_msg!(EnterFolder)
            } else {
                wide_msg!(EnterFile)
            },
        );
    }
    AppendMenuW(
        menu,
        0,
        2,
        wide(&msg_format!(LocateItem, binding(keys::LOCATE).label())).as_ptr(),
    );
    AppendMenuW(
        menu,
        0,
        3,
        wide(&format!(
            "{}\t{}",
            if ui(|u| u.starred(&path)) {
                crate::i18n::Msg::Unstar.text()
            } else {
                crate::i18n::Msg::AddStar.text()
            },
            binding(keys::STAR).label()
        ))
        .as_ptr(),
    );
    AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
    let label = |id: usize| {
        let key = binding(id);
        let name = keys::LABELS[id].text();
        if key.1 == 0 {
            wide(name)
        } else {
            wide(&format!("{}\t{}", name, key.label()))
        }
    };
    if path.kind() != Kind::Command {
        let root = path.path().file_name().is_none();
        let locked = if root { MF_GRAYED } else { 0 };
        AppendMenuW(menu, locked, actions::CUT as usize, wide_msg!(Cut));
        AppendMenuW(menu, 0, actions::COPY as usize, wide_msg!(Copy));
        AppendMenuW(
            menu,
            0,
            actions::PASTE as usize,
            if path.size().is_none() {
                wide_msg!(PasteFolder)
            } else {
                wide_msg!(PasteParent)
            },
        );
        AppendMenuW(
            menu,
            locked,
            actions::RENAME as usize,
            label(keys::RENAME).as_ptr(),
        );
    }
    AppendMenuW(
        menu,
        0,
        actions::PATH as usize,
        label(keys::COPY_PATH).as_ptr(),
    );
    let filter = SetWindowsHookExW(
        WH_MSGFILTER,
        Some(menu_filter),
        null_mut(),
        windows_sys::Win32::System::Threading::GetCurrentThreadId(),
    );
    if keyboard {
        PostMessageW(h, WM_KEYDOWN, VK_DOWN as usize, 1);
    }
    let action = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        at.x,
        at.y,
        0,
        h,
        null_mut(),
    );
    if !filter.is_null() {
        UnhookWindowsHookEx(filter);
    }
    DestroyMenu(menu);
    #[cfg(test)]
    if keyboard {
        super::gui_tests::MENU_RESULT.store(action, Ordering::SeqCst);
        return;
    }
    if (actions::CUT..=actions::PATH).contains(&action) {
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
        MessageBoxW(h, wide_msg!(OpenError), w!("Popik"), MB_ICONWARNING);
    }
}
