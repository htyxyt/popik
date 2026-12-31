//! Standalone reader. It must work with only Popik.exe in a read-only directory,
//! without creating a profile, starting an index or activating a resident copy.
use super::*;

pub(super) const SUMMARY: &str = "MITNC-1.0  ·  © 2026 htyxyt";

const TEXT: &str = concat!(
    "LICENSE\n\n",
    include_str!("../../LICENSE"),
    "\n\nTHIRD_PARTY_NOTICES.txt\n\n",
    include_str!("../../THIRD_PARTY_NOTICES.txt")
);

unsafe extern "system" fn window(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    match msg {
        WM_SIZE if w != SIZE_MINIMIZED as usize => {
            let edit = GetDlgItem(h, 1);
            if !edit.is_null() {
                MoveWindow(
                    edit,
                    0,
                    0,
                    (l & 0xffff) as i32,
                    ((l >> 16) & 0xffff) as i32,
                    1,
                );
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        WM_SETFOCUS => {
            SetFocus(GetDlgItem(h, 1));
            0
        }
        _ => DefWindowProcW(h, msg, w, l),
    }
}

// The standalone viewer owns its message loop and posts WM_QUIT on close.
// Run the existing --licenses entry point without disturbing the settings draft.
pub(super) unsafe fn launch_reader(h: HWND) {
    let child = std::env::current_exe()
        .and_then(|exe| std::process::Command::new(exe).arg("--licenses").spawn());
    if child.is_err() {
        prompt::error(h, crate::i18n::Msg::LicenseError);
    }
}

pub(super) unsafe fn show() {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
    let instance = GetModuleHandleW(null_mut());
    let class = WNDCLASSW {
        lpszClassName: w!("Popik.Licenses"),
        lpfnWndProc: Some(window),
        hInstance: instance,
        hIcon: LoadIconW(instance, APP_ICON),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        ..Default::default()
    };
    if RegisterClassW(&class) == 0 {
        return;
    }
    let h = CreateWindowExW(
        0,
        class.lpszClassName,
        w!("Popik · LICENSE & THIRD_PARTY_NOTICES.txt"),
        WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        px(850).min(GetSystemMetrics(SM_CXSCREEN) * 9 / 10),
        px(660).min(GetSystemMetrics(SM_CYSCREEN) * 9 / 10),
        null_mut(),
        null_mut(),
        instance,
        null_mut(),
    );
    if h.is_null() {
        return;
    }
    let mut area = RECT::default();
    GetClientRect(h, &mut area);
    let edit = CreateWindowExW(
        0,
        w!("EDIT"),
        null_mut(),
        WS_CHILD | WS_VISIBLE | WS_VSCROLL | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32,
        0,
        0,
        area.right,
        area.bottom,
        h,
        1 as _,
        instance,
        null_mut(),
    );
    if edit.is_null() {
        DestroyWindow(h);
        return;
    }
    let font = scale::font(px(15));
    SendMessageW(edit, WM_SETFONT, font as usize, 0);
    SendMessageW(edit, EM_SETLIMITTEXT, 0, 0);
    SendMessageW(
        edit,
        EM_SETMARGINS,
        (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize,
        (px(16) * 0x10001) as isize,
    );
    let text = wide(&TEXT.replace("\r\n", "\n").replace('\n', "\r\n"));
    SetWindowTextW(edit, text.as_ptr());
    ShowWindow(h, SW_SHOW);
    SetFocus(edit);
    let mut msg = MSG::default();
    while IsWindow(h) != 0 && GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        if msg.message == WM_KEYDOWN {
            match msg.wParam as u16 {
                VK_ESCAPE => break,
                VK_A if GetKeyState(VK_CONTROL as i32) < 0 => {
                    SendMessageW(edit, EM_SETSEL, 0, -1);
                    continue;
                }
                _ => {}
            }
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    if IsWindow(h) != 0 {
        DestroyWindow(h);
    }
    DeleteObject(font);
}
