//! Small owned windows keep confirmation text readable even for one-row searches.
//! Only explicit confirmation returns true. Closing, rendering failure and Esc cancel.
use super::*;
use crate::i18n::Msg;
use cpui::{App, Context, Offscreen};

struct Prompt {
    message: String,
    delete: bool,
    confirm: bool,
    answer: Option<bool>,
    input: render::Interaction,
}
impl App for Prompt {
    fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
        ui.column()
            .w_fill()
            .h_fill()
            .p(22)
            .gap(14)
            .bg(cpui::Color::hex(0xffffff))
            .children(|ui| {
                ui.row().w_fill().items_center().gap(10).children(|ui| {
                    ui.icon(if self.delete {
                        cpui::IconName::Trash
                    } else {
                        cpui::IconName::Alert
                    })
                    .size(22)
                    .text_color(cpui::Color::hex(0xb52d44));
                    ui.text(
                        if self.delete {
                            Msg::DeleteTitle
                        } else {
                            Msg::Failure
                        }
                        .text(),
                    )
                    .text_size(18)
                    .font_semibold();
                });
                ui.scroll().w_fill().h_fill().children(|ui| {
                    ui.text(&self.message).w_fill().text_size(14);
                });
                ui.row()
                    .w_fill()
                    .h(36)
                    .items_center()
                    .gap(10)
                    .children(|ui| {
                        ui.spacer();
                        let cancel = ui
                            .button(
                                if self.delete {
                                    Msg::Cancel
                                } else {
                                    Msg::Confirm
                                }
                                .text(),
                            )
                            .w(96)
                            .outline()
                            .response();
                        if !self.confirm {
                            ui.focus(&cancel);
                        }
                        if cancel.clicked() {
                            self.answer = Some(false);
                        }
                        if self.delete {
                            let delete = ui.button(Msg::Delete.text()).w(96).danger().response();
                            if self.confirm {
                                ui.focus(&delete);
                            }
                            if delete.clicked() {
                                self.answer = Some(true);
                            }
                        }
                    });
            });
    }
}
impl render::Present for Prompt {
    fn render_frame(&mut self, ctx: &mut Context, buffer: &mut Offscreen) {
        self.input.feed_pointer(&mut ctx.input);
        let output = ctx.frame(buffer, self);
        self.input.after_frame(output);
    }
}

struct State {
    prompt: Prompt,
    surface: Option<Box<Surface>>,
}
unsafe extern "system" fn proc(
    h: HWND,
    msg: u32,
    w: usize,
    l: isize,
    _: usize,
    data: usize,
) -> isize {
    let state = &*(data as *const RefCell<State>);
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            let mut r = RECT::default();
            GetClientRect(h, &mut r);
            let scale = GetDpiForWindow(h) as f32 / 96.;
            if let Ok(mut s) = state.try_borrow_mut() {
                let State { prompt, surface } = &mut *s;
                if !Surface::present(surface, dc, r, scale, prompt) {
                    prompt.answer = Some(false);
                }
            }
            EndPaint(h, &ps);
            if let Ok(s) = state.try_borrow() {
                schedule_frame(h, s.prompt.input.repaint_after);
            }
            return 0;
        }
        WM_TIMER if w == WIDGET_FRAME => {
            KillTimer(h, WIDGET_FRAME);
            InvalidateRect(h, null_mut(), 0);
            return 0;
        }
        WM_MOUSELEAVE | WM_CAPTURECHANGED => {
            if GetCapture() != h
                && let Ok(mut s) = state.try_borrow_mut()
            {
                let input = &mut s.prompt.input;
                if msg == WM_MOUSELEAVE {
                    input.pointer = None;
                } else if input.down {
                    input.down = false;
                    input.canceled = true;
                } else {
                    return 0;
                }
                InvalidateRect(h, null_mut(), 0);
            }
            return 0;
        }
        WM_DPICHANGED if l != 0 => {
            let r = *(l as *const RECT);
            SetWindowPos(
                h,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE | WM_MOUSEWHEEL => {
            if msg == WM_MOUSEMOVE {
                track_leave(h);
            }
            let factor = 96. / GetDpiForWindow(h).max(1) as f32;
            if let Ok(mut s) = state.try_borrow_mut() {
                let State { prompt, surface } = &mut *s;
                let input = &mut prompt.input;
                if msg == WM_MOUSEWHEEL {
                    input.queue_wheel((w >> 16) as i16 as i32);
                } else {
                    input.pointer =
                        Some((l as i16 as f32 * factor, (l >> 16) as i16 as f32 * factor));
                    if msg == WM_MOUSEMOVE
                        && !input.down
                        && surface
                            .as_mut()
                            .is_some_and(|s| !s.pointer_moved(input.pointer))
                    {
                        return 0;
                    }
                    if msg == WM_LBUTTONDOWN {
                        input.pressed = true;
                        input.down = true;
                    }
                    if msg == WM_LBUTTONUP {
                        input.released = input.down;
                        input.down = false;
                    }
                }
            }
            if msg == WM_LBUTTONDOWN {
                SetCapture(h);
            }
            if msg == WM_LBUTTONUP && GetCapture() == h {
                ReleaseCapture();
            }
            InvalidateRect(h, null_mut(), 0);
            if matches!(msg, WM_LBUTTONDOWN | WM_LBUTTONUP) {
                UpdateWindow(h);
            }
            return 0;
        }
        WM_CLOSE => {
            ShowWindow(h, SW_HIDE);
            return 0;
        }
        _ => {}
    }
    DefSubclassProc(h, msg, w, l)
}

pub(super) unsafe fn error(h: HWND, message: Msg) {
    show(h, message.text().into(), false);
}
pub(super) unsafe fn show(owner: HWND, message: String, delete: bool) -> bool {
    let mut anchor = RECT::default();
    GetWindowRect(owner, &mut anchor);
    let mut mi = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as _,
        ..Default::default()
    };
    if GetMonitorInfoW(MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
        return false;
    }
    let work = mi.rcWork;
    let width = px(490).min(work.right - work.left);
    let height = px(if delete { 292 } else { 228 }).min(work.bottom - work.top);
    let x = ((anchor.left + anchor.right - width) / 2).clamp(work.left, work.right - width);
    let y = ((anchor.top + anchor.bottom - height) / 2).clamp(work.top, work.bottom - height);
    let h = CreateWindowExW(
        WS_EX_DLGMODALFRAME,
        w!("STATIC"),
        w!("Popik"),
        WS_POPUP | WS_CAPTION | WS_SYSMENU,
        x,
        y,
        width,
        height,
        owner,
        null_mut(),
        GetModuleHandleW(null_mut()),
        null_mut(),
    );
    if h.is_null() {
        return false;
    }
    let state = RefCell::new(State {
        surface: None,
        prompt: Prompt {
            message,
            delete,
            confirm: false,
            answer: None,
            input: Default::default(),
        },
    });
    if SetWindowSubclass(h, Some(proc), 1, (&raw const state) as usize) == 0 {
        DestroyWindow(h);
        return false;
    }
    let previous = ui(|u| std::mem::replace(&mut u.picking, true));
    let focus = GetFocus();
    EnableWindow(owner, 0);
    ShowWindow(h, SW_SHOW);
    SetFocus(h);
    let mut msg = MSG::default();
    while IsWindowVisible(h) != 0 && state.borrow().prompt.answer.is_none() {
        let got = GetMessageW(&mut msg, null_mut(), 0, 0);
        if got <= 0 {
            if got == 0 {
                PostQuitMessage(msg.wParam as i32);
            }
            break;
        }
        if msg.hwnd == h && msg.message == WM_KEYDOWN {
            let k = msg.wParam as u16;
            if k == VK_ESCAPE {
                break;
            }
            if msg.lParam & (1 << 30) != 0 {
                continue;
            }
            if matches!(k, VK_RETURN | VK_SPACE) {
                let confirm = state.borrow().prompt.confirm;
                state.borrow_mut().prompt.answer = Some(confirm && delete);
                break;
            }
            if delete && matches!(k, VK_LEFT | VK_RIGHT | VK_TAB) {
                let mut s = state.borrow_mut();
                s.prompt.confirm = if k == VK_TAB {
                    !s.prompt.confirm
                } else {
                    k == VK_RIGHT
                };
                InvalidateRect(h, null_mut(), 0);
                continue;
            }
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    let active = GetForegroundWindow() == h;
    EnableWindow(owner, 1);
    RemoveWindowSubclass(h, Some(proc), 1);
    DestroyWindow(h);
    if active && IsWindowVisible(owner) != 0 {
        SetActiveWindow(owner);
        SetFocus(focus);
    }
    ui(|u| u.picking = previous);
    state.into_inner().prompt.answer == Some(true)
}
