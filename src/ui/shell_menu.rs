//! The Shell owns the verb IDs and any cascades for one selected item.
//! Load them only when Windows is about to open the More submenu.
use super::*;
use std::{
    cell::{Cell, OnceCell},
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    rc::Rc,
};
use windows::{
    Win32::{
        Foundation::{HWND as Owner, LPARAM, LRESULT, WPARAM},
        UI::{
            Shell::{
                BHID_SFUIObject, CMF_EXTENDEDVERBS, CMF_NORMAL, CMINVOKECOMMANDINFO, IContextMenu,
                IContextMenu2, IContextMenu3, IShellItem, SHCreateItemFromParsingName,
            },
            WindowsAndMessaging::HMENU as Handle,
        },
    },
    core::{Interface, PCSTR, PCWSTR, Result},
};
const FIRST: i32 = 0x1000;
const LAST: i32 = 0x7fff;

struct Verbs {
    context: IContextMenu,
    handler3: Option<IContextMenu3>,
    handler2: Option<IContextMenu2>,
}
impl Verbs {
    unsafe fn load(path: &Path, menu: HMENU, extended: bool) -> Result<Self> {
        let name: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None)?;
        let context: IContextMenu = item.BindToHandler(None, &BHID_SFUIObject)?;
        let flags = if extended {
            CMF_EXTENDEDVERBS
        } else {
            CMF_NORMAL
        };
        context
            .QueryContextMenu(Handle(menu), 0, FIRST as _, LAST as _, flags)
            .ok()?;
        Ok(Self {
            handler3: context.cast().ok(),
            handler2: context.cast().ok(),
            context,
        })
    }
    unsafe fn forward(&self, msg: u32, w: usize, l: isize) -> Option<isize> {
        if let Some(handler) = &self.handler3 {
            let mut ret = LRESULT(0);
            handler
                .HandleMenuMsg2(msg, WPARAM(w), LPARAM(l), Some(&mut ret))
                .ok()?;
            return Some(ret.0);
        }
        if msg != WM_MENUCHAR {
            self.handler2
                .as_ref()?
                .HandleMenuMsg(msg, WPARAM(w), LPARAM(l))
                .ok()?;
            return Some(0);
        }
        None
    }
}

use crate::settings::{MenuCommand, Placement, ResultMenu};
use windows::Win32::UI::Shell::GCS_VERBW;
use windows::core::PSTR;

#[derive(Clone)]
struct Entry {
    id: i32,
    position: u32,
    verb: String,
    label: String,
    disabled: bool,
}

fn clean_label(s: &str) -> String {
    let s = s.split('\t').next().unwrap_or("").trim();
    let s = if s.ends_with(')')
        && s.rsplit_once("(&")
            .is_some_and(|(_, k)| k.chars().count() == 2)
    {
        s.rsplit_once("(&").unwrap().0
    } else {
        s
    };
    s.replace("&&", "\0")
        .replace('&', "")
        .replace('\0', "&")
        .trim()
        .to_owned()
}
fn builtin(verb: &str) -> Option<i32> {
    Some(match verb {
        "open" => 1,
        "cut" => actions::CUT,
        "copy" => actions::COPY,
        "delete" => actions::DELETE,
        "rename" => actions::RENAME,
        "properties" => actions::PROPERTIES,
        "copyaspath" => actions::PATH,
        "paste" => actions::PASTE,
        _ => return None,
    })
}
impl Verbs {
    unsafe fn entries(&self, menu: HMENU) -> Vec<Entry> {
        let mut entries = Vec::new();
        for i in 0..GetMenuItemCount(menu) {
            let mut name = [0u16; 512];
            let mut info = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as _,
                fMask: MIIM_ID | MIIM_STRING | MIIM_SUBMENU | MIIM_FTYPE | MIIM_STATE,
                dwTypeData: name.as_mut_ptr(),
                cch: name.len() as u32,
                ..Default::default()
            };
            if GetMenuItemInfoW(menu, i as _, 1, &mut info) == 0
                || !info.hSubMenu.is_null()
                || info.fType & MFT_SEPARATOR != 0
            {
                continue;
            }
            let id = info.wID as i32;
            if !(FIRST..=LAST).contains(&id) {
                continue;
            }
            let mut key = [0u16; 512];
            if self
                .context
                .GetCommandString(
                    (id - FIRST) as usize,
                    GCS_VERBW,
                    None,
                    PSTR(key.as_mut_ptr().cast()),
                    key.len() as _,
                )
                .is_err()
            {
                continue;
            }
            let Some(len) = key.iter().position(|&c| c == 0) else {
                continue;
            };
            let Ok(verb) = String::from_utf16(&key[..len]) else {
                continue;
            };
            let verb = verb.trim().to_ascii_lowercase();
            if verb.is_empty() {
                continue;
            }
            let label = clean_label(&String::from_utf16_lossy(
                &name[..info.cch.min(name.len() as u32) as usize],
            ));
            if label.is_empty() && builtin(&verb).is_none() {
                continue;
            }
            entries.push(Entry {
                id,
                position: i as _,
                verb,
                label,
                disabled: info.fState & MFS_DISABLED != 0,
            });
        }
        entries
    }
}
fn unique(entries: &[Entry], key: &str) -> Option<Entry> {
    let mut it = entries.iter().filter(|e| e.verb == key);
    let first = it.next()?;
    it.next().is_none().then(|| first.clone())
}
pub(super) unsafe fn sample(path: &Path) -> Option<Vec<MenuCommand>> {
    let m = CreatePopupMenu();
    if m.is_null() {
        return None;
    }
    let entries = Verbs::load(path, m, false).ok().map(|v| v.entries(m));
    DestroyMenu(m);
    let entries = entries?;
    Some(
        entries
            .iter()
            .filter(|e| {
                !e.disabled && builtin(&e.verb).is_none() && unique(&entries, &e.verb).is_some()
            })
            .map(|e| MenuCommand::Windows {
                verb: e.verb.clone(),
                label: e.label.clone(),
            })
            .collect(),
    )
}

pub(super) struct ShellMenu {
    pub menu: HMENU,
    path: Option<PathBuf>,
    extended: bool,
    loaded: Cell<bool>,
    verbs: OnceCell<Verbs>,
    entries: OnceCell<Vec<Entry>>,
    model: ResultMenu,
    builtin_rows: Vec<results::MenuItem>,
}
thread_local! {static CURRENT: RefCell<Option<Rc<ShellMenu>>>=const{RefCell::new(None)};}
impl ShellMenu {
    pub unsafe fn new(
        path: Option<PathBuf>,
        model: ResultMenu,
        builtin_rows: Vec<results::MenuItem>,
    ) -> Option<Rc<Self>> {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        AppendMenuW(
            menu,
            MF_GRAYED,
            0,
            wide(crate::i18n::Msg::NoShell.text()).as_ptr(),
        );
        let s = Rc::new(Self {
            menu,
            path,
            extended: GetKeyState(VK_SHIFT as i32) < 0,
            loaded: Cell::new(false),
            verbs: OnceCell::new(),
            entries: OnceCell::new(),
            model,
            builtin_rows,
        });
        if s.model
            .0
            .iter()
            .any(|(c, p)| matches!(c, MenuCommand::Windows { .. }) && *p != Placement::More)
        {
            s.init();
        }
        Some(s)
    }
    pub fn attach(self: &Rc<Self>) {
        CURRENT.with(|c| c.replace(Some(self.clone())));
    }
    pub fn detach() {
        CURRENT.with(|c| c.take());
    }
    pub fn lookup(&self, verb: &str) -> Option<results::MenuItem> {
        let e = unique(self.entries.get()?, verb)?;
        Some(results::MenuItem {
            id: e.id,
            label: e.label,
            key: String::new(),
            glyph: cpui::IconName::ExternalLink,
            disabled: e.disabled,
        })
    }
    unsafe fn init(&self) {
        if self.loaded.replace(true) {
            return;
        }
        let m = self.menu;
        DeleteMenu(m, 0, MF_BYPOSITION);
        let entries = if let Some(path) = &self.path
            && let Ok(v) = Verbs::load(path, m, self.extended)
        {
            let entries = v.entries(m);
            let _ = self.verbs.set(v);
            entries
        } else {
            while GetMenuItemCount(m) > 0 && DeleteMenu(m, 0, MF_BYPOSITION) != 0 {}
            Vec::new()
        };
        let _ = self.entries.set(entries);
        let entries = self.entries.get().unwrap();
        // Only replace a leaf if we have its exact equivalent. Never flatten a
        // cascade or rely on translated captions, unstable positions or IDs.
        for e in entries.iter().rev() {
            let mapped =
                if let Some(id) = builtin(&e.verb) {
                    self.builtin_rows.iter().any(|b| b.id == id)
                } else {
                    self.model.0.iter().any(
                        |(cmd, _)| matches!(cmd,MenuCommand::Windows{verb,..} if verb==&e.verb),
                    ) && unique(entries, &e.verb).is_some()
                };
            if mapped {
                RemoveMenu(m, e.position, MF_BYPOSITION);
            }
        }
        let mut separator = true;
        for i in (0..GetMenuItemCount(m)).rev() {
            let here = GetMenuState(m, i as u32, MF_BYPOSITION) & MF_SEPARATOR != 0;
            if here && (separator || i == 0) {
                RemoveMenu(m, i as u32, MF_BYPOSITION);
            }
            separator = here;
        }
        let mut prefix = Vec::new();
        for (cmd, place) in &self.model.0 {
            if *place != Placement::More {
                continue;
            }
            let row = match cmd {
                MenuCommand::Builtin(id) => self.builtin_rows.iter().find(|b| b.id == *id).cloned(),
                MenuCommand::Windows { verb, .. } => self.lookup(verb),
            };
            if let Some(row) = row {
                prefix.push(row);
            }
        }
        if !prefix.is_empty() && GetMenuItemCount(m) > 0 {
            InsertMenuW(m, 0, MF_BYPOSITION | MF_SEPARATOR, 0, null_mut());
        }
        for row in prefix.iter().rev() {
            let label = wide(&row.label.replace('&', "&&"));
            InsertMenuW(
                m,
                0,
                MF_BYPOSITION | if row.disabled { MF_GRAYED } else { 0 },
                row.id as _,
                label.as_ptr(),
            );
        }
        if GetMenuItemCount(m) <= 0 {
            AppendMenuW(
                m,
                MF_GRAYED,
                0,
                wide(crate::i18n::Msg::NoShell.text()).as_ptr(),
            );
        }
    }

    pub unsafe fn invoke(&self, owner: HWND, id: i32) -> bool {
        if !(FIRST..=LAST).contains(&id) {
            return false;
        }
        let Some(verbs) = self.verbs.get() else {
            return false;
        };
        let info = CMINVOKECOMMANDINFO {
            cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
            hwnd: Owner(owner),
            lpVerb: PCSTR((id - FIRST) as usize as *const u8),
            nShow: SW_SHOWNORMAL,
            ..Default::default()
        };
        if verbs.context.InvokeCommand(&info).is_err() {
            prompt::error(owner, crate::i18n::Msg::ActionError);
        }
        true
    }
}
pub(super) unsafe fn forward(msg: u32, w: usize, l: isize) -> Option<isize> {
    // A shell handler may send window messages synchronously. Hold no UI borrow.
    let shell = CURRENT.with(|c| c.borrow().clone())?;
    if msg == WM_INITMENUPOPUP && w as HMENU == ui(|u| u.toolbar.root) {
        return None;
    }
    if msg == WM_INITMENUPOPUP && w == shell.menu as usize {
        shell.init();
    }
    shell.verbs.get()?.forward(msg, w, l)
}
#[cfg(test)]
pub(super) fn loaded() -> bool {
    CURRENT.with(|c| c.borrow().as_ref().is_some_and(|s| s.verbs.get().is_some()))
}

#[cfg(test)]
pub(super) unsafe fn verify_mapping() -> bool {
    let Some(s) = CURRENT.with(|c| c.borrow().clone()) else {
        return false;
    };
    let Some(entries) = s.entries.get() else {
        return false;
    };
    let remaining =
        |m: HMENU, id: i32| (0..GetMenuItemCount(m)).any(|i| GetMenuItemID(m, i) == id as u32);
    let mapped = entries
        .iter()
        .filter(|e| builtin(&e.verb).is_some())
        .collect::<Vec<_>>();
    println!(
        "Shell canonical leaves={} mapped={} remaining={}",
        entries.len(),
        mapped.len(),
        GetMenuItemCount(s.menu)
    );
    !mapped.is_empty() && mapped.iter().all(|e| !remaining(s.menu, e.id))
}

#[cfg(test)]
pub(super) unsafe fn verify_promotion(path: PathBuf) -> bool {
    let Some(candidates) = sample(&path) else {
        return false;
    };
    println!("Shell movable unique commands={}", candidates.len());
    let Some(MenuCommand::Windows { verb, .. }) = candidates.first() else {
        return false;
    };
    let mut model = ResultMenu::default();
    model.include(&candidates[..1]);
    model.relocate(9, Placement::List, 4);
    let Some(s) = ShellMenu::new(Some(path), model, Vec::new()) else {
        return false;
    };
    let ok = s.lookup(verb).is_some_and(|item| {
        (0..GetMenuItemCount(s.menu)).all(|i| GetMenuItemID(s.menu, i) != item.id as u32)
    });
    DestroyMenu(s.menu);
    ok
}
#[test]
fn shell_labels_and_canonical_match() {
    assert_eq!(clean_label("打开(&O)\tEnter"), "打开");
    assert_eq!(clean_label("&Copy && close"), "Copy & close");
    assert_eq!(builtin("copy"), Some(actions::COPY));
    assert_eq!(builtin("copyaspath"), Some(actions::PATH));
    assert_eq!(builtin("copyto"), None);
    let e = Entry {
        id: FIRST,
        position: 0,
        verb: "test".into(),
        label: "Example".into(),
        disabled: false,
    };
    assert!(unique(&[e.clone(), e], "test").is_none());
}
