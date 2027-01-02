//! The guide is generated at compile time. The standalone reader owns all
//! child windows on this thread. No handles or text survive its message loop.
use super::*;
mod format;

const CHAPTERS: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/guide.rs"));
pub(super) const NAV: i32 = 2;
const TITLE: i32 = 3;

pub(super) unsafe fn setup(h: HWND, font: HFONT, heading: HFONT) -> bool {
    let child = |class, id, style| {
        CreateWindowExW(
            0,
            class,
            null_mut(),
            WS_CHILD | WS_VISIBLE | style,
            0,
            0,
            0,
            0,
            h,
            id as _,
            GetModuleHandleW(null_mut()),
            null_mut(),
        )
    };
    let nav = child(
        w!("LISTBOX"),
        NAV,
        WS_VSCROLL
            | (LBS_NOINTEGRALHEIGHT | LBS_NOTIFY | LBS_OWNERDRAWFIXED | LBS_HASSTRINGS) as u32,
    );
    let title = child(w!("STATIC"), TITLE, 0);
    if nav.is_null() || title.is_null() {
        return false;
    }
    SendMessageW(title, WM_SETFONT, heading as usize, 0);
    SendMessageW(nav, WM_SETFONT, font as usize, 0);
    SendMessageW(nav, LB_SETITEMHEIGHT, 0, px(39) as isize);
    for (i, (name, _)) in CHAPTERS.iter().enumerate() {
        if SendMessageW(nav, LB_ADDSTRING, 0, wide(name).as_ptr() as isize) != i as isize {
            return false;
        }
    }
    SendMessageW(nav, LB_SETCURSEL, 0, 0);
    true
}

const RICH: *const u16 = w!("RICHEDIT50W");
const EM_SETTEXTEX: u32 = WM_USER + 97;
const EM_GETSCROLLPOS: u32 = WM_USER + 221;
const EM_SETSCROLLPOS: u32 = WM_USER + 222;

// Only load the system's rich text control for --guide. The module remains
// loaded until this standalone process exits, including child window teardown.
pub(super) unsafe fn create_body(h: HWND, style: u32) -> HWND {
    use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    let module = LoadLibraryExW(w!("Msftedit.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
    if module.is_null() {
        return null_mut();
    }
    CreateWindowExW(
        0,
        RICH,
        null_mut(),
        style,
        0,
        0,
        0,
        0,
        h,
        1 as _,
        GetModuleHandleW(null_mut()),
        null_mut(),
    )
}

pub(super) unsafe fn resize(h: HWND, width: i32, height: i32) {
    let left = (width / 4).clamp(px(178), px(224)).min(width / 3);
    let margin = (width / 42).min(px(24));
    let body = (width - left - margin).max(0);
    let edit = GetDlgItem(h, 1);
    let mut old = RECT::default();
    GetWindowRect(edit, &mut old);
    MoveWindow(GetDlgItem(h, NAV), 0, 0, left, height, 1);
    MoveWindow(GetDlgItem(h, TITLE), left + margin, px(18), body, px(36), 1);
    MoveWindow(
        edit,
        left + margin,
        px(65),
        body,
        (height - px(65)).max(0),
        1,
    );
    if old.right - old.left != body {
        update(h, true);
    }
}

pub(super) unsafe fn select(h: HWND) {
    update(h, false);
}

unsafe fn update(h: HWND, reflow: bool) {
    let i = SendMessageW(GetDlgItem(h, NAV), LB_GETCURSEL, 0, 0) as usize;
    let Some((title, body)) = CHAPTERS.get(i) else {
        return;
    };
    let edit = GetDlgItem(h, 1);
    SetWindowTextW(GetDlgItem(h, TITLE), wide(title).as_ptr());
    let mut name = [0u16; 24];
    let n = GetClassNameW(edit, name.as_mut_ptr(), name.len() as i32);
    let rich = name[..n as usize]
        .iter()
        .copied()
        .eq("RICHEDIT50W".encode_utf16());
    if reflow && (!rich || !body.contains("| ")) && GetWindowTextLengthW(edit) != 0 {
        return;
    }
    // All pointers are valid for the synchronous messages on the reader thread.
    let mut start = 0u32;
    let mut end = 0u32;
    let mut scroll = POINT::default();
    SendMessageW(edit, WM_SETREDRAW, 0, 0);
    if reflow && rich {
        SendMessageW(
            edit,
            EM_GETSEL,
            (&raw mut start) as usize,
            (&raw mut end) as isize,
        );
        SendMessageW(edit, EM_GETSCROLLPOS, 0, (&raw mut scroll) as isize);
    }
    let loaded = if rich {
        let mut rect = RECT::default();
        GetWindowRect(edit, &mut rect);
        // RTF uses twips. Reserve room for the scrollbar and the outer cell padding.
        let width = (dip(rect.right - rect.left) - 52).max(220) * 15;
        let text = format::render(body, width);
        // SETTEXTEX { ST_DEFAULT, CP_ACP }. The RTF stream is ASCII with Unicode escapes.
        let options = [0u32; 2];
        SendMessageW(
            edit,
            EM_SETTEXTEX,
            options.as_ptr() as usize,
            text.as_ptr() as isize,
        ) != 0
    } else {
        false
    };
    if !loaded {
        SetWindowTextW(edit, wide(&format::plain(body)).as_ptr());
    }
    SendMessageW(edit, EM_SETSEL, start as usize, end as isize);
    if rich {
        SendMessageW(edit, EM_SETSCROLLPOS, 0, (&raw mut scroll) as isize);
    }
    SendMessageW(edit, WM_SETREDRAW, 1, 0);
    InvalidateRect(edit, null_mut(), 1);
}

pub(super) unsafe fn draw(item: &DRAWITEMSTRUCT) {
    let Some((title, _)) = CHAPTERS.get(item.itemID as usize) else {
        return;
    };
    let dc = item.hDC;
    let selected = item.itemState & ODS_SELECTED != 0;
    let (bg, fg) = if selected {
        (render::SOFT, render::BLUE)
    } else {
        (render::WHITE, render::INK)
    };
    let mut area = item.rcItem;
    let saved = SaveDC(dc);
    SetDCBrushColor(dc, native_color(bg));
    FillRect(dc, &area, GetStockObject(DC_BRUSH));
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, native_color(fg));
    area.left += px(20);
    DrawTextW(
        dc,
        wide(title).as_mut_ptr(),
        -1,
        &mut area,
        DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
    );
    if item.itemState & ODS_FOCUS != 0 {
        DrawFocusRect(dc, &item.rcItem);
    }
    RestoreDC(dc, saved);
}

#[test]
fn offline_guide_preserves_examples_and_safety_notes() {
    assert_eq!(CHAPTERS.len(), 15);
    let mut all = String::new();
    for (name, md) in CHAPTERS {
        assert!(!name.is_empty() && !md.trim().is_empty());
        let text = format::plain(md);
        for markup in [
            "](",
            "https://",
            "![",
            "`",
            "**",
            "###",
            "| ---",
            "[!WARNING]",
        ] {
            assert!(!text.contains(markup), "{name}: {markup}");
        }
        let rich = format::render(md, 9600);
        let rows = md.lines().filter(|s| s.starts_with("| ")).count();
        assert_eq!(rich.matches(r"\trowd").count(), rows);
        assert!(rich.is_ascii());
        all.push_str(&text);
    }
    for sample in [
        "Alt + F",
        "size:any",
        r"(?i)^报告[0-9]+\.pdf$",
        "Ctrl + Enter",
        "可能直接触发上传或发送",
        "settings.json",
    ] {
        assert!(all.contains(sample), "{sample}");
    }
}
