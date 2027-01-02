//! Standalone reader. It must work with only Popik.exe in a read-only directory,
//! without creating a profile, starting an index or activating a resident copy.
use super::*;
use crate::i18n::Msg;
mod guide;

pub(super) const SUMMARY: &str = "MITNC-1.0  ·  © 2026 htyxyt";

const TEXT: &str = concat!(
    "LICENSE\n\n",
    include_str!("../../LICENSE"),
    "\n\nTHIRD_PARTY_NOTICES.txt\n\n",
    include_str!("../../THIRD_PARTY_NOTICES.txt")
);

unsafe extern "system" fn window(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    match msg {
        WM_GETMINMAXINFO if l != 0 && !GetDlgItem(h, guide::NAV).is_null() => {
            // Windows lends the MINMAXINFO for this call only.
            let info = &mut *(l as *mut MINMAXINFO);
            info.ptMinTrackSize.x = px(660).min(GetSystemMetrics(SM_CXSCREEN) * 9 / 10);
            info.ptMinTrackSize.y = px(360).min(GetSystemMetrics(SM_CYSCREEN) * 9 / 10);
            0
        }
        WM_SIZE if w != SIZE_MINIMIZED as usize => {
            let edit = GetDlgItem(h, 1);
            if !GetDlgItem(h, guide::NAV).is_null() {
                guide::resize(h, (l & 0xffff) as i32, ((l >> 16) & 0xffff) as i32);
            } else if !edit.is_null() {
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
        WM_COMMAND if w & 0xffff == guide::NAV as usize && w >> 16 == LBN_SELCHANGE as usize => {
            guide::select(h);
            0
        }
        WM_DRAWITEM if w == guide::NAV as usize && l != 0 => {
            // The list box lends its draw data and DC for this synchronous notification.
            guide::draw(&*(l as *const DRAWITEMSTRUCT));
            1
        }
        WM_CTLCOLORSTATIC if !GetDlgItem(h, guide::NAV).is_null() => {
            let dc = w as HDC;
            SetTextColor(dc, native_color(render::INK));
            SetBkColor(dc, native_color(render::WHITE));
            GetStockObject(WHITE_BRUSH) as isize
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

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Document {
    Licenses,
    Guide,
}
impl Document {
    fn arg(self) -> &'static str {
        match self {
            Self::Licenses => "--licenses",
            Self::Guide => "--guide",
        }
    }

    pub(super) fn requested() -> Option<Self> {
        let arg = std::env::args_os().nth(1)?;
        [Self::Licenses, Self::Guide]
            .into_iter()
            .find(|doc| arg == doc.arg())
    }

    // A separate message loop keeps the draft and resident index untouched.
    pub(super) unsafe fn launch(self, h: HWND) {
        let child = std::env::current_exe()
            .and_then(|exe| std::process::Command::new(exe).arg(self.arg()).spawn());
        if child.is_err() {
            prompt::error(
                h,
                match self {
                    Self::Licenses => Msg::LicenseError,
                    Self::Guide => Msg::GuideError,
                },
            );
        }
    }

    pub(super) unsafe fn show(self) {
        let guide = self == Self::Guide;
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
        let instance = GetModuleHandleW(null_mut());
        let class = WNDCLASSW {
            lpszClassName: if guide {
                w!("Popik.Guide")
            } else {
                w!("Popik.Licenses")
            },
            hbrBackground: GetStockObject(WHITE_BRUSH),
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
            if guide {
                wide_msg!(GuideTitle)
            } else {
                w!("Popik · LICENSE & THIRD_PARTY_NOTICES.txt")
            },
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            px(if guide { 1040 } else { 850 }).min(GetSystemMetrics(SM_CXSCREEN) * 9 / 10),
            px(if guide { 760 } else { 660 }).min(GetSystemMetrics(SM_CYSCREEN) * 9 / 10),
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
        let style = WS_CHILD
            | WS_VISIBLE
            | WS_VSCROLL
            | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32;
        let mut edit = if guide {
            guide::create_body(h, style)
        } else {
            null_mut()
        };
        if edit.is_null() {
            edit = CreateWindowExW(
                0,
                w!("EDIT"),
                null_mut(),
                style,
                0,
                0,
                area.right,
                area.bottom,
                h,
                1 as _,
                instance,
                null_mut(),
            );
        }
        if edit.is_null() {
            DestroyWindow(h);
            return;
        }
        let font = scale::font(px(15));
        SendMessageW(edit, WM_SETFONT, font as usize, 0);
        SendMessageW(edit, EM_SETLIMITTEXT, 0, 0);
        if !guide {
            SendMessageW(
                edit,
                EM_SETMARGINS,
                (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize,
                (px(16) * 0x10001) as isize,
            );
        }
        let heading = guide.then(|| scale::weighted_font(px(25), 700));
        if let Some(title) = heading {
            if !guide::setup(h, font, title) {
                DestroyWindow(h);
                DeleteObject(title);
                DeleteObject(font);
                return;
            }
            guide::resize(h, area.right, area.bottom);
        } else {
            let text = wide(&TEXT.replace("\r\n", "\n").replace('\n', "\r\n"));
            SetWindowTextW(edit, text.as_ptr());
        }
        ShowWindow(h, SW_SHOW);
        SetFocus(edit);
        let mut msg = MSG::default();
        while IsWindow(h) != 0 && GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_KEYDOWN {
                match msg.wParam as u16 {
                    VK_ESCAPE => break,
                    VK_TAB if guide => {
                        let nav = GetDlgItem(h, guide::NAV);
                        SetFocus(if GetFocus() == nav { edit } else { nav });
                        continue;
                    }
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
        if let Some(title) = heading {
            DeleteObject(title);
        }
    }
}
