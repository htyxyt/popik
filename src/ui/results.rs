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
    #[cfg(test)]
    if gui_tests::capture_activation(&p, locate) {
        return;
    }
    if ui(|u| u.dock.is_some()) {
        companion::act(h, &p, locate);
    } else {
        open_hit(h, &p, locate);
    }
}

pub(super) const BAR_ID: i32 = 11;
pub(super) const MORE: i32 = 12;
const COMMAND: i32 = 13;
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

pub(super) fn shortcut(keys: &keys::Keys, id: i32) -> String {
    let index = match id {
        2 => keys::LOCATE,
        3 => keys::STAR,
        actions::PATH => keys::COPY_PATH,
        actions::RENAME => keys::RENAME,
        actions::PROPERTIES => keys::PROPERTIES,
        _ => return String::new(),
    };
    let key = keys.bindings[index];
    if key.1 == 0 {
        String::new()
    } else {
        key.label()
    }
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
    let attached = ui(|u| u.dock.as_ref().map(|d| d.picker));
    use crate::i18n::Msg;
    use cpui::IconName as Icon;
    let starred = ui(|u| u.starred(&path));
    let keys = ui(|u| u.shared.read().unwrap().keys);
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
        let key = shortcut(&keys, id);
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
    if attached.is_none() && matches!(path.kind(), Kind::Application | Kind::Command) {
        items.push(MenuItem {
            id: COMMAND,
            label: if file {
                Msg::NewCommand
            } else {
                Msg::EditCommand
            }
            .text()
            .into(),
            glyph: Icon::Terminal,
            key: String::new(),
            disabled: false,
        });
    }
    if !buttons.is_empty() {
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
    let (at, above) = if let Some(at) = pointer {
        (at, at.y)
    } else {
        let (layout, row) = ui(|u| (u.layout, u.row(index).saturating_sub(u.offset)));
        let top = layout.top + row as i32 * layout.row;
        let mut origin = POINT::default();
        ClientToScreen(h, &mut origin);
        (
            POINT {
                x: origin.x + px(56),
                y: origin.y + px(top + layout.row + 2),
            },
            origin.y + px(top - 2),
        )
    };
    let rows = items
        .into_iter()
        .map(|item| {
            let mut row = popup::Row::command(item);
            if row.item.id == MORE {
                row.sub = more;
            }
            row
        })
        .collect();
    if let Some(s) = &shell {
        s.attach();
    }
    let width = if crate::i18n::current() == crate::i18n::Language::En {
        366
    } else {
        312
    };
    let action = popup::track(
        h,
        popup::Anchor {
            at,
            above,
            width,
            dpi: dpi(),
        },
        rows,
        buttons,
        pointer.is_none(),
        None,
    );
    shell_menu::ShellMenu::detach();
    if !more.is_null() {
        DestroyMenu(more);
    }
    // Shell extensions and the popup run nested message loops. A refresh can
    // move the item or invalidate the selection before a command is chosen.
    let action = if action == 0
        || ui(|u| {
            u.dock.as_ref().map(|d| d.picker) == attached
                && u.current_hit().is_some_and(|hit| hit.same_target(&path))
        }) {
        action
    } else {
        0
    };
    #[cfg(test)]
    if pointer.is_none() && action != COMMAND {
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
    if action == COMMAND {
        preferences::from_result(h, &path);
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
            open_hit(h, &path, action == 2);
        }
    }
}

unsafe fn open_hit(h: HWND, hit: &search::Hit, locate: bool) {
    let p = &hit.path();
    if hit.kind() == Kind::Command && !crate::launcher::available(p) {
        preferences::from_result(h, hit);
        return;
    }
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
