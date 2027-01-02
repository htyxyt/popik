//! Use the shared settings EDIT so IME, paste and DPI handling match command editing.
use super::*;
use crate::{i18n::Msg, search::filters::Invalid};

pub(in crate::ui) unsafe fn handle(h: HWND, t: Target) {
    let field = ui(|u| u.keyword);
    if let Target::FilterEdit(kind, index) = t {
        let text = ui(|u| {
            let d = u.draft();
            d.filter_editor = Some((kind, index));
            d.error = None;
            index
                .map(|i| d.data.filters.list(kind)[i].clone())
                .unwrap_or_default()
        });
        scale::controls();
        SendMessageW(field, EM_SETLIMITTEXT, 1024, 0);
        SetWindowTextW(field, wide(&text).as_ptr());
        ShowWindow(field, SW_SHOW);
        SetFocus(field);
        SendMessageW(field, EM_SETSEL, 0, -1);
    } else {
        if t == Target::Confirm {
            let mut buf = [0u16; 1025];
            let n = GetWindowTextW(field, buf.as_mut_ptr(), buf.len() as i32);
            let value = String::from_utf16_lossy(&buf[..n as usize]);
            let failed = ui(|u| {
                let d = u.draft();
                let Some((kind, index)) = d.filter_editor else {
                    return true;
                };
                d.error = d.data.filters.put(kind, index, &value).err().map(|e| {
                    match e {
                        Invalid::Duplicate => Msg::FilterDuplicate,
                        Invalid::Extension => Msg::ExtensionInvalid,
                        Invalid::Keyword => Msg::KeywordInvalid,
                        Invalid::Syntax => Msg::RegexSyntax,
                        Invalid::EmptyMatch => Msg::RegexEmpty,
                        Invalid::TooLarge => Msg::RegexLarge,
                    }
                    .text()
                });
                d.error.is_some()
            });
            if failed {
                SetFocus(field);
                InvalidateRect(h, null_mut(), 0);
                return;
            }
        }
        ui(|u| {
            let d = u.draft();
            d.filter_editor = None;
            d.error = None;
        });
        ShowWindow(field, SW_HIDE);
        SendMessageW(field, EM_SETLIMITTEXT, 64, 0);
        SetFocus(h);
    }
    InvalidateRect(h, null_mut(), 0);
}
