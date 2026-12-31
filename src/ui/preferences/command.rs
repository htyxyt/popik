//! Only explicit confirmation writes the draft. Saving preferences publishes it.
use super::*;
use crate::{
    i18n::Msg,
    launcher::{self, Alias},
};

unsafe fn keyword(field: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = GetWindowTextW(field, buf.as_mut_ptr(), buf.len() as i32);
    String::from_utf16_lossy(&buf[..len as usize])
}

unsafe fn begin(h: HWND, index: Option<usize>, alias: Alias, error: Option<Msg>) {
    let field = ui(|u| {
        let d = u.draft();
        d.form = Some(Form {
            index,
            path: alias.path,
            suggested: if index.is_none() {
                alias.keyword.clone()
            } else {
                String::new()
            },
        });
        d.error = error.map(Msg::text);
        u.keyword
    });
    scale::controls();
    SetWindowTextW(field, wide(&alias.keyword).as_ptr());
    ShowWindow(field, SW_SHOW);
    SetFocus(field);
    SendMessageW(field, EM_SETSEL, 0, -1);
    InvalidateRect(h, null_mut(), 0);
}

pub(in crate::ui) unsafe fn from_result(h: HWND, hit: &search::Hit) {
    if ui(|u| u.dock.is_some() || u.preferences.is_some()) {
        return;
    }
    let path = hit.path();
    let edit = if hit.kind() == Kind::Command {
        let Some(i) = ui(|u| {
            let data = u.shared.read().unwrap();
            data.commands
                .find(&u.query.term)
                .filter(|&i| data.commands.0[i].path == path)
        }) else {
            return;
        };
        Some(i)
    } else {
        None
    };
    show(h, true);
    ui(|u| u.draft().action(Target::Tab(Page::Commands)));
    if let Some(i) = edit {
        form(h, Target::Edit(i));
    } else {
        program(h, path);
    }
}

pub(in crate::ui) unsafe fn program(h: HWND, path: PathBuf) {
    let field = ui(|u| u.keyword);
    let current = keyword(field);
    let resolved = launcher::program(path);
    if ui(|u| u.draft().form.is_none()) {
        let error = resolved.as_ref().err().copied();
        let path = resolved.unwrap_or_default();
        begin(
            h,
            None,
            Alias {
                keyword: launcher::suggest(&path),
                path,
            },
            error,
        );
        return;
    }
    let new_word = ui(|u| {
        let d = u.draft();
        let path = match resolved {
            Ok(path) => path,
            Err(e) => {
                d.error = Some(e.text());
                return None;
            }
        };
        let f = d.form.as_mut()?;
        d.error = None;
        f.path = path;
        if current.trim().is_empty() || current == f.suggested {
            f.suggested = launcher::suggest(&f.path);
            Some(f.suggested.clone())
        } else {
            None
        }
    });
    if let Some(word) = new_word {
        SetWindowTextW(field, wide(&word).as_ptr());
        SendMessageW(field, EM_SETSEL, 0, -1);
    }
    SetFocus(field);
    InvalidateRect(h, null_mut(), 0);
}

pub(in crate::ui) unsafe fn form(h: HWND, t: Target) {
    let field = ui(|u| u.keyword);
    match t {
        Target::Browse => {
            ui(|u| u.picking = true);
            let result = pick(h, false, false, true, false, false, false);
            if !ui(|u| {
                u.picking = false;
                u.preferences.as_ref().is_some_and(|d| d.form.is_some())
            }) {
                return;
            }
            match result {
                Ok(Some(path)) => program(h, path),
                Err(_) => ui(|u| u.draft().error = Some(Msg::AppPickerError.text())),
                Ok(None) => {}
            }
            SetFocus(field);
        }
        Target::Back | Target::Confirm => {
            if t == Target::Confirm {
                let word = keyword(field);
                let Some((index, path)) =
                    ui(|u| u.draft().form.as_ref().map(|f| (f.index, f.path.clone())))
                else {
                    return;
                };
                let result = if path.as_os_str().is_empty() {
                    Err(Msg::ExeRequired.text())
                } else if !launcher::available(&path) {
                    Err(Msg::CommandMissing.text())
                } else {
                    ui(|u| u.draft().data.commands.put(index, &word, path))
                };
                if let Err(e) = result {
                    ui(|u| u.draft().error = Some(e));
                    SetFocus(field);
                    InvalidateRect(h, null_mut(), 0);
                    return;
                }
                ui(|u| {
                    let d = u.draft();
                    d.error = None;
                    d.focus = index.unwrap_or(d.count() - 1);
                    d.step(0);
                });
            }
            ui(|u| {
                let d = u.draft();
                d.form = None;
                d.error = None;
            });
            ShowWindow(field, SW_HIDE);
            SetFocus(h);
        }
        Target::Add => begin(
            h,
            None,
            Alias {
                keyword: String::new(),
                path: PathBuf::new(),
            },
            None,
        ),
        Target::Edit(i) | Target::Template(i) => {
            let index = (t == Target::Edit(i)).then_some(i);
            let alias = if index.is_some() {
                ui(|u| u.draft().data.commands.0[i].clone())
            } else {
                launcher::template(i)
            };
            let error = (!launcher::available(&alias.path)).then_some(Msg::CommandMissing);
            begin(h, index, alias, error);
        }
        _ => unreachable!(),
    }
    InvalidateRect(h, null_mut(), 0);
}
