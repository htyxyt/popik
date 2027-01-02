//! The guide is generated at compile time. The standalone reader owns all
//! child windows on this thread. No handles or text survive its message loop.
use super::*;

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
    SendMessageW(nav, LB_SETITEMHEIGHT, 0, px(42) as isize);
    for (i, (name, _)) in CHAPTERS.iter().enumerate() {
        if SendMessageW(nav, LB_ADDSTRING, 0, wide(name).as_ptr() as isize) != i as isize {
            return false;
        }
    }
    SendMessageW(nav, LB_SETCURSEL, 0, 0);
    select(h);
    true
}

pub(super) unsafe fn resize(h: HWND, width: i32, height: i32) {
    let left = px(202).min(width / 3);
    let body = (width - left).max(0);
    MoveWindow(GetDlgItem(h, NAV), 0, 0, left, height, 1);
    MoveWindow(
        GetDlgItem(h, TITLE),
        left + px(16),
        px(17),
        (body - px(16)).max(0),
        px(32),
        1,
    );
    MoveWindow(
        GetDlgItem(h, 1),
        left,
        px(60),
        body,
        (height - px(60)).max(0),
        1,
    );
}

pub(super) unsafe fn select(h: HWND) {
    let i = SendMessageW(GetDlgItem(h, NAV), LB_GETCURSEL, 0, 0) as usize;
    if let Some((title, body)) = CHAPTERS.get(i) {
        SetWindowTextW(GetDlgItem(h, TITLE), wide(title).as_ptr());
        let text = body.trim_end().replace('\n', "\r\n");
        SetWindowTextW(GetDlgItem(h, 1), wide(&text).as_ptr());
    }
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
    area.left += px(16);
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
    let text = CHAPTERS.iter().map(|(_, body)| *body).collect::<String>();
    assert_eq!(CHAPTERS.len(), 8);
    assert!(
        CHAPTERS
            .iter()
            .all(|(name, body)| !name.is_empty() && !body.trim().is_empty())
    );
    for sample in [
        "Alt + F",
        "size:any",
        r"(?i)^报告[0-9]+\.pdf$",
        "Ctrl + Enter",
        "可能直接触发上传或发送",
        "settings.json",
    ] {
        assert!(text.contains(sample), "{sample}");
    }
    for markup in ["](", "https://", "![", "`", "**", "| ---"] {
        assert!(!text.contains(markup), "{markup}");
    }
}
