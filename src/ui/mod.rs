use crate::{jump, keys, search, settings};
mod actions;
mod companion;
mod fullscreen;
#[cfg(test)]
mod gui_tests;
mod layout;
mod licenses;
mod manual;
mod popup;
mod preferences;
mod prompt;
use preferences::Draft;
mod render;
mod results;
mod scale;
mod session;
mod shell_menu;
use scale::{dip, dpi, px};
mod shelf;
mod startup;
use layout::*;
use render::Surface;
use results::{activate, result_menu};
use search::{Column, Kind, Query};
use settings::{FileWindow, Mode};
use std::{
    cell::RefCell,
    ptr::null_mut,
    sync::{Arc, atomic::Ordering},
    time::Instant,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{Com::*, LibraryLoader::GetModuleHandleW},
        UI::{
            Accessibility::UnhookWinEvent, Controls::*, HiDpi::*, Input::KeyboardAndMouse::*,
            Shell::*, WindowsAndMessaging::*,
        },
    },
    core::w,
};

const CONTEXT: u32 = WM_APP + 16;
const RESULTS: u32 = WM_APP + 1;
const TRAY: u32 = WM_APP + 2;
const OPEN: u32 = WM_APP + 3;
const PREFS: u32 = WM_APP + 4;
const FEEDBACK: usize = 78;
const WIDGET_FRAME: usize = 77;
const SCROLL_SETTINGS: usize = 76;
// COLORREF stores BGR, CPUI uses RGB. Both text paths share one palette.
const fn native_color(rgb: u32) -> u32 {
    rgb.swap_bytes() >> 8
}
struct Ui {
    edit: HWND,
    keyword: HWND,
    renaming: Option<std::path::PathBuf>,
    hotkey_id: i32,
    fullscreen: fullscreen::Watch,
    font: HFONT,
    font_height: i32,
    search: search::Search,
    shelf: shelf::Shelf,
    hits: search::Hits,
    mode: Mode,
    query: Query,
    selected: usize,
    selection_lost: bool,
    offset: usize,
    count: usize,
    index: search::IndexInfo,
    busy: bool,
    partial: bool,
    pending: bool,
    icon: HICON,
    paused: bool,
    preferences: Option<Draft>,
    dock: Option<companion::Dock>,
    nearby: Option<std::sync::mpsc::Receiver<Option<std::path::PathBuf>>>,
    detected: std::sync::mpsc::Receiver<Option<jump::picker::Picker>>,
    manual: manual::State,
    shared: settings::Shared,
    picking: bool,
    aiming: bool,
    feedback: Option<crate::i18n::Msg>,
    layout: Layout,
    hover: Target,
    widgets: render::Interaction,
    surface: Option<Box<Surface>>,
    available: (i32, i32),
    file_size: (i32, i32),
    file_window: FileWindow,
    quick_pinned: bool,
    resizing: bool,
    wheel: i32,
    config: std::path::PathBuf,
}
impl Ui {
    fn file_list(&self) -> bool {
        self.mode == Mode::Files && self.dock.is_none() && self.preferences.is_none()
    }
    fn pinned(&self) -> bool {
        match self.mode {
            Mode::Quick => self.quick_pinned,
            Mode::Files => self.file_window == FileWindow::Topmost,
        }
    }
    fn keep_open(&self) -> bool {
        self.dock.is_none()
            && self.preferences.is_none()
            && (self.pinned() || self.file_list() && self.file_window == FileWindow::KeepOpen)
    }
    fn z_order(&self) -> HWND {
        if self.preferences.is_some()
            || (self.file_list() && self.file_window == FileWindow::KeepOpen)
        {
            HWND_NOTOPMOST
        } else {
            HWND_TOPMOST
        }
    }
    fn logical_point(&self, x: i32, y: i32) -> (f32, f32) {
        let scale = if self.preferences.is_some() {
            self.layout.frame.scale(self.layout.width)
        } else {
            1.
        };
        (x as f32 / scale, y as f32 / scale)
    }
    fn pointer(&mut self, x: i32, y: i32) {
        self.widgets.pointer = Some(self.logical_point(x, y));
    }
    fn hit(&self, x: i32, y: i32) -> Target {
        // CPUI resolves buttons. Only intercept empty header space for
        // native dragging and focusing the search edit.
        let (lx, ly) = self.logical_point(x, y);
        if ly < HEADER.max(HEAD) as f32
            && self
                .surface
                .as_ref()
                .is_some_and(|s| s.header_control(lx, ly))
        {
            return Target::None;
        }
        if let Some(d) = &self.preferences {
            let about = d.page == Page::About && d.form.is_none() && d.finder.is_none();
            return if self.widgets.select_open.is_none()
                && self.surface.is_some()
                && d.frame.draggable(about, lx, ly)
            {
                Target::Move
            } else {
                Target::None
            };
        }
        if self.widgets.track_at(lx, ly).is_some() {
            return Target::Scroll;
        }
        let t = self.layout.at(x, y, self.visual_len(), self.offset);
        if let Target::Row(row) = t {
            return self.item(row).map_or(Target::None, Target::Row);
        }
        if self.dock.is_some() && matches!(t, Target::Move | Target::Resize) {
            Target::Input
        } else {
            t
        }
    }
}
thread_local! {static COMPOSING:std::cell::Cell<bool> = const{std::cell::Cell::new(false)};}
thread_local! {static UI:RefCell<Option<Ui>>=const{RefCell::new(None)};}
fn ui<T>(f: impl FnOnce(&mut Ui) -> T) -> T {
    UI.with(|cell| f(cell.borrow_mut().as_mut().unwrap()))
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn coords(l: isize) -> (i32, i32) {
    (dip(l as i16 as i32), dip((l >> 16) as i16 as i32))
}
// Invalidate only the moving viewport, never erase the background. The
// index tip follows the item under the pointer as the list moves.
unsafe fn invalidate_list(h: HWND, d: &Draft, width: i32) {
    let (top, _, height) = d.viewport();
    let bottom = if d.page == Page::Folders {
        d.frame.height - d.frame.footer()
    } else {
        top + height
    };
    let scale = dpi() as f32 / 96. * d.frame.scale(width);
    let list = RECT {
        left: ((d.frame.left() - 2) as f32 * scale).floor() as i32,
        right: ((d.frame.right() + 13) as f32 * scale).ceil() as i32,
        top: (top as f32 * scale).floor() as i32,
        bottom: (bottom as f32 * scale).ceil() as i32,
    };
    InvalidateRect(h, &list, 0);
}

unsafe fn scroll_frame(h: HWND, now: Instant) {
    let more = ui(|u| {
        let Some(d) = &mut u.preferences else {
            return false;
        };
        let old = d.scroll_y;
        d.animate(now);
        if d.scroll_y != old {
            invalidate_list(h, d, u.layout.width);
        }
        d.glide.is_some()
    });
    if !more {
        KillTimer(h, SCROLL_SETTINGS);
    }
}

unsafe fn track_leave(h: HWND) {
    let mut tracking = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: h,
        ..Default::default()
    };
    TrackMouseEvent(&mut tracking);
}

unsafe fn client_cursor() {
    use cpui::CursorIcon as Cursor;
    let cursor = ui(|u| match (u.hover, u.widgets.cursor) {
        _ if u.aiming => IDC_CROSS,
        (Target::Resize, _) => IDC_SIZENWSE,
        (Target::Input, _) | (_, Cursor::Text | Cursor::VerticalText) => IDC_IBEAM,
        (_, Cursor::Pointer | Cursor::Grab | Cursor::Grabbing) => IDC_HAND,
        (_, Cursor::Move | Cursor::AllScroll) => IDC_SIZEALL,
        (_, Cursor::ResizeHorizontal | Cursor::ResizeColumn) => IDC_SIZEWE,
        (_, Cursor::ResizeVertical | Cursor::ResizeRow) => IDC_SIZENS,
        (_, Cursor::ResizeNwse) => IDC_SIZENWSE,
        (_, Cursor::ResizeNesw) => IDC_SIZENESW,
        _ => IDC_ARROW,
    });
    SetCursor(LoadCursorW(null_mut(), cursor));
}

unsafe fn frame(h: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(h, &mut ps);
    let cursor = ui(|u| u.widgets.cursor);
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    if r.right > 0
        && r.bottom > 0
        && IsWindowVisible(h) != 0
        && !ui(|u| u.draw(dc, r.right, r.bottom))
    {
        DrawTextW(
            dc,
            wide_msg!(GraphicsError),
            -1,
            &mut r,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }
    EndPaint(h, &ps);
    if ui(|u| u.widgets.cursor != cursor) {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt) != 0 && WindowFromPoint(pt) == h {
            client_cursor();
        }
    }
    preferences::load_commands(h);
    let redraw = ui(|u| {
        let mut moved = false;
        if let Some(offset) = u.widgets.offset.take() {
            if let Some(d) = &mut u.preferences {
                d.scroll_y = (offset as i32).min(d.limit());
                d.glide = None;
            } else if u.offset != offset {
                u.scroll(offset);
                moved = true;
            }
        }
        if moved {
            Some(16)
        } else {
            u.widgets.repaint_after
        }
    });
    schedule_frame(h, redraw);
}

unsafe fn schedule_frame(h: HWND, redraw: Option<u32>) {
    if let Some(ms) = redraw {
        SetTimer(h, WIDGET_FRAME, ms, None);
    } else {
        // A paint from another input may have already finished the glide.
        KillTimer(h, WIDGET_FRAME);
    }
}
// The native edit keeps the system IME, caret and selection. Draw a hint even
// when the focused edit has no v6 common-controls manifest.
unsafe extern "system" fn edit_proc(
    h: HWND,
    msg: u32,
    w: usize,
    l: isize,
    _: usize,
    _: usize,
) -> isize {
    if matches!(
        msg,
        WM_IME_STARTCOMPOSITION | WM_IME_ENDCOMPOSITION | WM_KILLFOCUS
    ) {
        COMPOSING.with(|c| c.set(msg == WM_IME_STARTCOMPOSITION));
    }
    let res = DefSubclassProc(h, msg, w, l);
    if GetDlgCtrlID(h) == 2 {
        return res;
    }
    if (msg == WM_PAINT || msg == WM_PRINTCLIENT) && GetWindowTextLengthW(h) == 0 {
        let dc = if msg == WM_PAINT { GetDC(h) } else { w as HDC };
        if !dc.is_null() {
            let old = SelectObject(dc, SendMessageW(h, WM_GETFONT, 0, 0) as HFONT);
            SetTextColor(dc, native_color(render::SUB));
            SetBkMode(dc, TRANSPARENT as i32);
            let mut r = RECT::default();
            GetClientRect(h, &mut r);
            r.left = px(3);
            DrawTextW(
                dc,
                wide_msg!(Placeholder),
                -1,
                &mut r,
                DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
            SelectObject(dc, old);
            if msg == WM_PAINT {
                ReleaseDC(h, dc);
            }
        }
    }
    res
}

unsafe fn place(h: HWND, center: bool) {
    layout_window(h, center, None)
}

unsafe fn layout_window(h: HWND, center: bool, suggested: Option<RECT>) {
    if let Some(p) = ui(|u| {
        u.dock
            .as_ref()
            .filter(|_| u.preferences.is_none())
            .map(|d| d.picker)
    }) {
        companion::place_attached(h, p);
        return;
    }
    let mut p = POINT::default();
    GetCursorPos(&mut p);
    let mut mi = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let saved = ui(|u| {
        let settings = u.shared.read().unwrap();
        if center && u.preferences.is_none() && settings.remember_position {
            settings.positions[usize::from(u.mode == Mode::Files)]
        } else {
            None
        }
    });
    if let Some([x, y]) = saved {
        p = POINT { x, y };
    }
    let monitor = if let Some(r) = suggested {
        MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST)
    } else if center {
        MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST)
    } else {
        MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)
    };
    if GetMonitorInfoW(monitor, &mut mi) == 0 {
        return;
    }
    let r = mi.rcWork;
    if center {
        scale::apply(scale::target(h, monitor, r));
    }
    let (layout, edit, prefs, changed) = ui(|u| {
        let aw = dip(r.right - r.left) - 12;
        let ah = dip(r.bottom - r.top) - 12;
        u.available = (aw.max(1), ah.max(1));
        let layout = Layout::measure(
            u.mode,
            u.search_input(),
            u.hits.len(),
            u.preferences.is_some(),
            u.available,
            u.file_size,
        );
        let changed = u.layout.width != layout.width || u.layout.height != layout.height;
        u.layout = layout;
        if let Some(d) = &mut u.preferences {
            d.frame = layout.frame;
            d.scroll_y = d.scroll_y.min(d.limit());
            d.glide = None;
        }
        if u.preferences.is_none() {
            u.scroll(u.offset);
        }
        (layout, u.edit, u.preferences.is_some(), changed)
    });
    if prefs {
        ShowWindow(edit, SW_HIDE);
    }
    if center || changed || suggested.is_some() {
        let (width, height) = (px(layout.width) + 2, px(layout.height) + 2);
        let mut old = RECT::default();
        GetWindowRect(h, &mut old);
        let [x, y] = if center {
            saved.unwrap_or([
                r.left + (r.right - r.left - width) / 2,
                r.top + (r.bottom - r.top - height) / 2,
            ])
        } else {
            let anchor = suggested.unwrap_or(old);
            [anchor.left, anchor.top]
        };
        SetWindowPos(
            h,
            ui(|u| u.z_order()),
            x.min(r.right - width).max(r.left),
            y.min(r.bottom - height).max(r.top),
            width,
            height,
            SWP_NOACTIVATE,
        );
        scale::controls();
    }
    if !prefs && IsWindowVisible(edit) == 0 {
        ShowWindow(edit, SW_SHOWNOACTIVATE);
    }
    InvalidateRect(h, null_mut(), 0);
}
// A completed native title drag is the only event that records an anchor.
// Changes caused by layout, displaying a dialog or dragging the resize grip are ignored.
unsafe fn remember_drag(h: HWND) {
    let mut rect = RECT::default();
    if GetWindowRect(h, &mut rect) == 0 {
        return;
    }
    ui(|u| {
        if u.dock.is_some() || u.preferences.is_some() {
            return;
        }
        let mut s = (**u.shared.read().unwrap()).clone();
        if !s.remember_position {
            return;
        }
        s.positions[usize::from(u.mode == Mode::Files)] = Some([rect.left, rect.top]);
        if s.save(&u.config).is_ok() {
            *u.shared.write().unwrap() = Arc::new(s);
        } else {
            u.shelf.save_error = Some(crate::i18n::Msg::PositionError.text());
        }
    });
}
unsafe fn hide(h: HWND) {
    actions::end(h, false);
    ShowWindow(h, SW_HIDE);
    ui(|u| {
        u.feedback = None;
        u.nearby = None;
        u.query.nearby = None;
        u.surface = None;
        u.widgets = Default::default();
        u.quick_pinned = false;
        u.file_window = u.shared.read().unwrap().file_window;
        // The next wake always starts empty. Discard the hidden session now
        // so file notifications won't keep rerunning the previous search.
        if !u.query.term.is_empty() && u.dock.is_none() {
            u.query.term.clear();
            u.issue();
        }
        u.preferences = None;
        u.hover = Target::None;
        u.resizing = false;
    });
    let edit = ui(|u| u.edit);
    if GetWindowTextLengthW(edit) != 0 {
        SetWindowTextW(edit, w!(""));
    }
}
// Only change the extended styles of this thread's popup. The settings
// view participates in Alt+Tab and yields z-order to other applications.
unsafe fn settings_style(h: HWND, active: bool) {
    let style = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
    let style = if active {
        (style & !WS_EX_TOOLWINDOW) | WS_EX_APPWINDOW
    } else {
        (style & !WS_EX_APPWINDOW) | WS_EX_TOOLWINDOW
    };
    SetWindowLongPtrW(h, GWL_EXSTYLE, style as isize);
    SetWindowTextW(
        h,
        if active {
            wide_msg!(PrefsTitle)
        } else {
            w!("Popik")
        },
    );
}
fn probe_folder(h: HWND, source: HWND, picker: Option<jump::picker::Picker>) {
    let managers = ui(|u| u.shared.read().unwrap().managers);
    let popup = h as usize;
    let rx = jump::probe(source, picker, managers, move || {
        // The callback never dereferences the window or carries a pointer.
        unsafe {
            PostMessageW(popup as HWND, CONTEXT, 0, 0);
        }
    });
    ui(|u| {
        if picker.is_some() && rx.is_none() {
            return;
        }
        u.nearby = rx;
        if picker.is_none() && u.query.nearby.take().is_some() && !u.query.term.trim().is_empty() {
            u.search.find(u.query.clone());
        }
    });
}
unsafe fn show(h: HWND, prefs: bool) {
    actions::end(h, false);
    if ui(|u| u.preferences.is_some()) {
        ShowWindow(h, SW_RESTORE);
        SetForegroundWindow(h);
        return;
    }
    manual::bind(h, None);
    if !prefs {
        let source = GetForegroundWindow();
        companion::detach(h);
        probe_folder(h, source, None);
    }
    let initial_startup = prefs
        && ui(|u| startup::at(&u.config))
            .as_deref()
            .is_some_and(startup::enabled);
    let edit = ui(|u| {
        u.widgets = Default::default();
        u.preferences = prefs.then(|| Draft {
            initial_startup,
            startup: initial_startup,
            data: (**u.shared.read().unwrap()).clone(),
            sources: u.index.sources.clone(),
            companion: u.dock.is_some(),
            ..Default::default()
        });
        u.hover = Target::None;
        if !prefs {
            u.selected = 0;
            u.selection_lost = false;
            u.offset = 0;
        }
        u.edit
    });
    if prefs {
        ShowWindow(h, SW_HIDE);
        settings_style(h, true);
    }
    if !prefs && GetWindowTextLengthW(edit) != 0 {
        SetWindowTextW(edit, w!(""));
    }
    place(h, true);
    ShowWindow(h, SW_SHOW);
    SetForegroundWindow(h);
    SetFocus(if prefs { h } else { edit });
}
fn binding(index: usize) -> keys::Chord {
    ui(|u| u.shared.read().unwrap().keys.bindings[index])
}
unsafe fn register(h: HWND, id: i32, c: keys::Chord) -> bool {
    RegisterHotKey(h, id, c.0 | MOD_NOREPEAT, c.1 as u32) != 0
}
unsafe fn close_prefs(h: HWND, save: bool) {
    // Register before replacing the saved binding. Keep the previous
    // registration live until both registration and disk write succeed.
    let (old, new, chord) = ui(|u| {
        let next = u.draft().data.keys.bindings[keys::WAKE];
        let different = next != u.shared.read().unwrap().keys.bindings[keys::WAKE];
        let id = if u.hotkey_id == 1 { 2 } else { 1 };
        (
            u.hotkey_id,
            if save && (different || u.hotkey_id == 0 || u.fullscreen.suspended) {
                id
            } else {
                u.hotkey_id
            },
            next,
        )
    });
    // Probe only changed dialog bindings. A swap with the outgoing global key
    // is safe because that registration is ours until the save succeeds.
    let jump = ui(|u| u.draft().data.keys.bindings[keys::JUMP]);
    if save && jump != binding(keys::JUMP) && !(old != 0 && jump == binding(keys::WAKE)) {
        if !register(h, manual::HOTKEY as i32, jump) {
            ui(|u| {
                let d = u.draft();
                d.action(Target::Tab(Page::Keys));
                d.focus = keys::JUMP;
                d.error = Some(crate::i18n::Msg::JumpKeyError.text());
                d.step(0);
            });
            InvalidateRect(h, null_mut(), 0);
            return;
        }
        UnregisterHotKey(h, manual::HOTKEY as i32);
    }
    if old != new && !register(h, new, chord) {
        ui(|u| {
            let d = u.draft();
            d.action(Target::Tab(Page::Keys));
            d.focus = keys::WAKE;
            d.error = Some(crate::i18n::Msg::GlobalKeyError.text());
            d.step(0);
        });
        InvalidateRect(h, null_mut(), 0);
        return;
    }
    if save {
        let startup_change = ui(|u| {
            let d = u.draft();
            (d.startup != d.initial_startup).then_some((d.startup, u.config.clone()))
        });
        let persist = || ui(|u| u.preferences.as_ref().unwrap().data.save(&u.config));
        let result = if let Some((enable, config)) = startup_change {
            startup::save(&config, enable, persist)
        } else {
            persist().map_err(|_| crate::i18n::Msg::SaveError)
        };
        if let Err(error) = result {
            if old != new {
                UnregisterHotKey(h, new);
            }
            ui(|u| {
                let d = u.draft();
                if matches!(
                    error,
                    crate::i18n::Msg::StartupError | crate::i18n::Msg::StartupRollback
                ) {
                    d.action(Target::Tab(Page::Behavior));
                    d.focus = STARTUP_OPTION;
                }
                d.error = Some(error.text());
            });
            InvalidateRect(h, null_mut(), 0);
            return;
        }
    }
    let (edit, changed) = ui(|u| {
        let mut changed = false;
        if let Some(d) = u.preferences.take()
            && save
        {
            let saved = u.shared.read().unwrap().clone();
            let aliases = d.data.language != saved.language || d.data.commands != saved.commands;
            let sources_changed = d.data.managers != saved.managers;
            if sources_changed && u.dock.is_none() {
                u.nearby = None;
                u.query.nearby = None;
            }
            let filter_changed = sources_changed
                || d.data.filters != saved.filters
                || d.data.search_min_bytes != saved.search_min_bytes
                || d.data.hide_categories != saved.hide_categories
                || d.data.priorities != saved.priorities;
            let reschedule = d.data.schedules != saved.schedules;
            let refresh = !d.data.same_index(&saved);
            let m = if u.dock.is_some() {
                d.data.companion.mode
            } else {
                d.data.mode
            };
            if d.data.file_window != saved.file_window {
                u.file_window = d.data.file_window;
            }
            *u.shared.write().unwrap() = Arc::new(d.data);
            u.shelf.save_error = None;
            if refresh {
                u.begin_rebuild();
            } else if reschedule {
                let _ = u.search.tx.send(search::Request::Configure);
            }
            if u.mode != m {
                u.quick_pinned = false;
                u.file_window = u.shared.read().unwrap().file_window;
                u.mode = m;
                u.query = Query {
                    nearby: u.query.nearby.take(),
                    ..Default::default()
                };
                u.issue();
                changed = true;
            } else if !refresh
                && (filter_changed || (aliases && u.dock.is_none()))
                && !u.query.term.trim().is_empty()
            {
                u.issue();
            } else {
                u.rebuild_home();
            }
        }
        u.widgets = Default::default();
        u.hover = Target::None;
        crate::i18n::set(u.shared.read().unwrap().language);
        (u.edit, changed)
    });
    ShowWindow(ui(|u| u.keyword), SW_HIDE);
    // Recreate the taskbar entry only while this is a settings window.
    ui(|u| u.picking = true);
    ShowWindow(h, SW_HIDE);
    settings_style(h, false);
    ui(|u| u.picking = false);
    if old != new {
        ui(|u| {
            u.hotkey_id = new;
            u.fullscreen.suspended = false;
        });
        if old != 0 {
            UnregisterHotKey(h, old);
        }
        if !cfg!(test) {
            notify(h, NIM_MODIFY);
        }
    }
    if save && !cfg!(test) {
        fullscreen::sync(h);
    }
    if ui(|u| u.dock.as_ref().map(|d| d.picker)).is_some_and(|p| !p.valid()) {
        companion::detach(h);
        return;
    }
    if save {
        shelf::refresh(h);
    }
    if ui(|u| u.dock.is_some() && !u.shared.read().unwrap().companion.enabled) {
        companion::return_to_picker(h);
        manual::resume(h);
        companion::detach(h);
        return;
    }
    if changed {
        SetWindowTextW(edit, w!(""));
    }
    place(h, true);
    ShowWindow(h, SW_SHOW);
    SetForegroundWindow(h);
    SetFocus(edit);
    manual::resume(h);
}
unsafe fn notify(h: HWND, action: u32) -> bool {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: h,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: TRAY,
        hIcon: ui(|u| u.icon),
        ..Default::default()
    };
    let tip = wide(&format!("Popik  ·  {}", binding(keys::WAKE).label()));
    data.szTip[..tip.len()].copy_from_slice(&tip);
    Shell_NotifyIconW(action, &data) != 0
}
unsafe fn menu(h: HWND) {
    let mut p = POINT::default();
    GetCursorPos(&mut p);
    let m = CreatePopupMenu();
    AppendMenuW(
        m,
        0,
        1,
        wide(&msg_format!(SearchKey, binding(keys::WAKE).label())).as_ptr(),
    );
    AppendMenuW(
        m,
        if ui(|u| u.paused) { 0 } else { MF_CHECKED },
        2,
        wide_msg!(Follow),
    );
    AppendMenuW(m, 0, 5, wide_msg!(Settings));
    AppendMenuW(m, MF_SEPARATOR, 0, null_mut());
    AppendMenuW(m, 0, 4, wide_msg!(Quit));
    SetForegroundWindow(h);
    let choice = TrackPopupMenu(
        m,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        p.x,
        p.y,
        0,
        h,
        null_mut(),
    );
    DestroyMenu(m);
    match choice {
        1 => show(h, false),
        5 => show(h, true),
        2 => ui(|u| {
            u.paused = !u.paused;
            jump::ENABLED.store(!u.paused, Ordering::Relaxed);
        }),
        4 => {
            DestroyWindow(h);
        }
        _ => {}
    }
}
fn rebuild_index() {
    ui(|u| {
        let saved = u.shared.read().unwrap().clone();
        let d = u.draft();
        if !d.data.same_index(&saved) {
            d.error = Some(crate::i18n::Msg::ScopePending.text());
            return;
        }
        d.error = None;
        if !u.busy {
            u.begin_rebuild();
        }
    })
}

unsafe fn feedback(h: HWND, msg: crate::i18n::Msg) {
    ui(|u| u.feedback = Some(msg));
    SetTimer(h, FEEDBACK, 1500, None);
    InvalidateRect(h, null_mut(), 0);
}
unsafe fn dispatch(h: HWND, t: Target, double: bool) {
    #[cfg(test)]
    if matches!(
        t,
        Target::OpenProject | Target::OpenGuide | Target::CopyProject | Target::ShowLicenses
    ) {
        *gui_tests::ABOUT_ACTION.lock().unwrap() = Some(t);
        return;
    }
    match t {
        Target::OpenProject => actions::open_project(h, actions::PROJECT_URL),
        Target::OpenGuide => actions::open_project(h, actions::GUIDE_URL),
        Target::ShowLicenses => licenses::launch_reader(h),
        Target::CopyProject => actions::copy_project(h),
        Target::Aim => {
            if GetCapture() == h {
                ui(|u| u.aiming = true);
                SetCursor(LoadCursorW(null_mut(), IDC_CROSS));
            }
        }
        Target::Input => {
            SetFocus(ui(|u| u.edit));
        }
        Target::Move => {
            SendMessageW(h, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
        }
        Target::Pin => {
            let order = ui(|u| {
                if u.mode == Mode::Quick {
                    u.quick_pinned = !u.quick_pinned;
                } else {
                    u.file_window = if u.file_window == FileWindow::Topmost {
                        match u.shared.read().unwrap().file_window {
                            FileWindow::AutoHide => FileWindow::AutoHide,
                            _ => FileWindow::KeepOpen,
                        }
                    } else {
                        FileWindow::Topmost
                    };
                }
                u.z_order()
            });
            SetWindowPos(
                h,
                order,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
        Target::Star => {
            if !double {
                shelf::toggle(h, ui(|u| u.current_hit()));
            }
        }
        Target::Manage => {
            show(h, true);
            ui(|u| u.draft().action(Target::Tab(Page::Favorites)));
        }
        Target::Settings => show(h, true),
        Target::Cancel => close_prefs(h, false),
        Target::FindSettings | Target::Found(_) => preferences::finder::handle(h, t),
        Target::Back | Target::Tab(_) if ui(|u| u.draft().finder.is_some()) => {
            preferences::finder::handle(h, t)
        }
        Target::Done => close_prefs(h, true),
        Target::Scan(i) => ui(|u| {
            let Some(d) = &u.preferences else { return };
            if d.can_scan(i, u.busy, &u.shared.read().unwrap()) {
                let _ = u
                    .search
                    .tx
                    .send(search::Request::Check(d.index_path(i).to_owned()));
            }
        }),
        Target::FilterEdit(..) => preferences::filters::handle(h, t),
        Target::Back | Target::Confirm if ui(|u| u.draft().filter_editor.is_some()) => {
            preferences::filters::handle(h, t)
        }
        Target::Language(_) => {
            ui(|u| u.draft().action(t));
            SetWindowTextW(h, wide_msg!(PrefsTitle));
        }
        Target::Reindex => rebuild_index(),
        Target::Sample(folders) => preferences::sample(h, folders),
        Target::ListFocus(_)
        | Target::FilterTab(_)
        | Target::EnableFilters
        | Target::OfficeLocks
        | Target::Downloads
        | Target::FilterRemove(..)
        | Target::Minimum(_)
        | Target::Level(..)
        | Target::DropCommand(..)
        | Target::Shift(..)
        | Target::Plan(..)
        | Target::Behavior(_)
        | Target::Excluded(_)
        | Target::Choice(_, _)
        | Target::Record(_)
        | Target::Reset
        | Target::Tab(_)
        | Target::FavoriteFiles(_)
        | Target::Remove(_)
        | Target::Toggle(_) => ui(|u| u.draft().action(t)),
        Target::Edit(_) | Target::Back | Target::Confirm | Target::Browse => {
            preferences::form(h, t)
        }
        Target::Add if ui(|u| u.draft().page == Page::Commands) => preferences::form(h, t),
        Target::Add => preferences::add(h, false),
        Target::RuleFile => preferences::add(h, true),
        Target::Locate(i) => {
            ui(|u| u.select(i));
            activate(h, true);
        }
        Target::Row(i) => {
            let quick = ui(|u| {
                u.select(i);
                !u.layout.files && u.dock.is_none()
            });
            if ui(|u| u.dock.is_some()) {
                SetFocus(ui(|u| u.edit));
                if double || GetKeyState(VK_CONTROL as i32) < 0 {
                    let parent = ui(|u| u.hits.get(i).is_some_and(|hit| hit.size().is_some()))
                        || GetKeyState(VK_CONTROL as i32) < 0;
                    activate(h, parent);
                }
            } else if quick || double {
                activate(h, false);
            } else {
                SetFocus(ui(|u| u.edit));
            }
        }
        Target::Category(category) => {
            ui(|u| {
                if u.search_input() == SearchInput::WithCategories && u.query.category != category {
                    u.query.category = category;
                    u.issue();
                }
            });
            SetFocus(ui(|u| u.edit));
        }
        Target::Sort(col) => {
            ui(|u| {
                let desc = match u.query.order() {
                    Some((cur, desc)) if cur == col => !desc,
                    _ => matches!(col, Column::Size | Column::Modified),
                };
                u.query.sort = Some((col, desc));
                u.issue();
            });
            SetFocus(ui(|u| u.edit));
        }
        Target::Scroll => {}
        Target::Resize => {
            ui(|u| u.resizing = true);
            SetCapture(h);
        }
        Target::None => {}
    }
    InvalidateRect(h, null_mut(), 0);
}
// CPUI reports clicks on release. Finish painting before a native menu,
// a dialog or a change of window mode can dispatch more messages.
unsafe fn deliver(h: HWND) {
    InvalidateRect(h, null_mut(), 0);
    UpdateWindow(h);
    let (action, double) = ui(|u| {
        let action = u.widgets.action.take().filter(|t| match *t {
            Target::Row(_) | Target::Locate(_) => {
                u.matches_press(*t, u.widgets.pressed_hit.as_ref())
            }
            _ => true,
        });
        if !u.widgets.down {
            u.widgets.pressed_hit = None;
        }
        (action, u.widgets.double)
    });
    if let Some(t) = action {
        if !matches!(
            t,
            Target::Plan(..) | Target::Toggle(_) | Target::Behavior(_) | Target::Choice(..)
        ) {
            ui(|u| u.widgets.end_navigation());
        }
        dispatch(h, t, double);
    }
}
// The context-menu key opens the same CPUI selector as a mouse click.
// With Shift, focus the interval or time instead.
unsafe fn schedule_control(h: HWND, i: usize, detail: bool) {
    let ready = ui(|u| {
        let d = u.draft();
        if d.excluding || i >= d.count() {
            return false;
        }
        d.focus = i;
        d.step(0);
        let detail = detail
            && matches!(
                d.data.plan(d.index_path(i)),
                settings::Plan::Every(_) | settings::Plan::Daily(_)
            );
        u.widgets.focus_control = Some((i, detail));
        true
    });
    if !ready {
        return;
    }
    deliver(h);
    let open = ui(|u| {
        u.widgets.focus_control = None;
        if u.widgets.select_open.is_none() {
            return false;
        }
        u.widgets.key = Some(cpui::Key::Enter);
        true
    });
    if open {
        deliver(h);
    }
}
unsafe fn modifiers() -> u32 {
    [
        (VK_CONTROL, MOD_CONTROL),
        (VK_SHIFT, MOD_SHIFT),
        (VK_MENU, MOD_ALT),
        (VK_LWIN, MOD_WIN),
        (VK_RWIN, MOD_WIN),
    ]
    .into_iter()
    .filter_map(|(key, flag)| (GetKeyState(key as i32) < 0).then_some(flag))
    .fold(0, |m, f| m | f)
}
unsafe fn key(h: HWND, k: u16, mods: u32) -> bool {
    if ui(|u| u.aiming) {
        if k == VK_ESCAPE {
            ReleaseCapture();
        }
        return true;
    }
    if ui(|u| u.renaming.is_some()) {
        if matches!(k, VK_ESCAPE | VK_RETURN) {
            actions::end(h, k == VK_RETURN);
            return true;
        }
        return false;
    }
    let chord = keys::Chord(mods, k);
    if ui(|u| u.preferences.is_some()) {
        ui(|u| u.draft().glide = None);
        if ui(|u| u.widgets.dragging) {
            if k != VK_ESCAPE {
                return true;
            }
            ui(|u| u.widgets.key = Some(cpui::Key::Escape));
            deliver(h);
            return true;
        }
        // Keep Tab for pages and Enter for saving. F6 walks the CPUI tab
        // order without intercepting native text or shortcut recording.
        if k == VK_F6
            && matches!(mods, 0 | MOD_SHIFT)
            && ui(|u| {
                let d = u.preferences.as_ref().unwrap();
                d.recording.is_none()
                    && !d.editing()
                    && d.finder.is_none()
                    && u.widgets.select_open.is_none()
                    && (u.widgets.navigating || u.widgets.schedule_edit.is_none())
            })
        {
            ui(|u| {
                let w = &mut u.widgets;
                w.navigating = true;
                w.backward = mods == MOD_SHIFT;
                w.schedule_edit = None;
                w.key = Some(cpui::Key::Tab);
            });
            deliver(h);
            return true;
        }
        if ui(|u| u.widgets.schedule_edit.is_some()) {
            ui(|u| {
                let numeric = u.widgets.schedule_edit.is_some_and(|i| {
                    u.preferences.as_ref().is_some_and(|d| {
                        d.included(i)
                            && matches!(d.data.plan(d.index_path(i)), settings::Plan::Every(_))
                    })
                });
                let w = &mut u.widgets;
                match k {
                    VK_A if numeric && mods == MOD_CONTROL => w.key = Some(cpui::Key::SelectAll),
                    VK_BACK if numeric => w.key = Some(cpui::Key::Backspace),
                    VK_DELETE if numeric => w.key = Some(cpui::Key::Delete),
                    VK_HOME if numeric => w.key = Some(cpui::Key::Home),
                    VK_END if numeric => w.key = Some(cpui::Key::End),
                    VK_TAB if numeric => {
                        w.schedule_edit = None;
                        w.navigating = false;
                        w.clear_focus = true;
                    }
                    VK_0..=VK_9 => w.digit = char::from_digit((k - VK_0) as u32, 10),
                    VK_NUMPAD0..=VK_NUMPAD9 => {
                        w.digit = char::from_digit((k - VK_NUMPAD0) as u32, 10)
                    }
                    VK_LEFT => w.key = Some(cpui::Key::Left),
                    VK_RIGHT | VK_TAB => w.key = Some(cpui::Key::Right),
                    VK_UP => w.key = Some(cpui::Key::Up),
                    VK_DOWN => w.key = Some(cpui::Key::Down),
                    VK_ESCAPE | VK_RETURN => {
                        w.schedule_edit = None;
                        w.navigating = false;
                        w.clear_focus = true;
                    }
                    _ => {}
                }
            });
            deliver(h);
            return true;
        }
        if ui(|u| u.widgets.select_open.is_some()) {
            let event = match k {
                VK_UP => cpui::Key::Up,
                VK_DOWN => cpui::Key::Down,
                VK_HOME => cpui::Key::Home,
                VK_END => cpui::Key::End,
                VK_ESCAPE | VK_F4 | VK_TAB => cpui::Key::Escape,
                VK_RETURN => cpui::Key::Enter,
                VK_SPACE => cpui::Key::Space,
                _ => return true,
            };
            ui(|u| {
                u.widgets.key = Some(event);
                if matches!(k, VK_ESCAPE | VK_F4 | VK_TAB | VK_RETURN | VK_SPACE) {
                    u.widgets.select_open = None;
                }
            });
            deliver(h);
            return true;
        }
        if ui(|u| u.widgets.navigating) {
            if k == VK_SPACE && mods == 0 {
                ui(|u| u.widgets.key = Some(cpui::Key::Space));
                deliver(h);
                return true;
            }
            // A header/footer control must not act on an old list selection.
            if (matches!(k, VK_DELETE | VK_APPS) || k == VK_RETURN && mods == MOD_CONTROL)
                && ui(|u| u.widgets.focused_row.is_none())
            {
                return true;
            }
            if !matches!(k, VK_SHIFT | VK_CONTROL | VK_MENU) {
                ui(|u| u.widgets.end_navigation());
            }
        }
        if ui(|u| u.draft().editing()) {
            match k {
                VK_ESCAPE => dispatch(h, Target::Back, false),
                VK_RETURN => dispatch(h, Target::Confirm, false),
                _ => return false,
            }
            return true;
        }
        if ui(|u| u.draft().finder.is_some()) {
            return preferences::finder::key(h, k, mods);
        }
        if let Some(i) = ui(|u| u.draft().recording) {
            if !matches!(k, VK_CONTROL | VK_MENU | VK_SHIFT | VK_LWIN | VK_RWIN) {
                ui(|u| {
                    let d = u.draft();
                    d.error = if k == VK_ESCAPE {
                        None
                    } else {
                        d.data.keys.assign(i, chord).err()
                    };
                    d.recording = None;
                });
            }
        } else {
            match k {
                VK_C if mods == MOD_CONTROL && ui(|u| u.draft().page == Page::About) => {
                    actions::copy_project(h)
                }
                VK_F if mods == MOD_CONTROL => preferences::finder::handle(h, Target::FindSettings),
                VK_ESCAPE => close_prefs(h, false),
                VK_RETURN if mods == MOD_CONTROL && ui(|u| u.draft().page == Page::Folders) => {
                    dispatch(h, Target::Scan(ui(|u| u.draft().focus)), false);
                }
                VK_RETURN => close_prefs(h, true),
                VK_F4 if mods == 0 => {
                    ui(|u| u.widgets.focus_language = true);
                    deliver(h);
                    ui(|u| u.widgets.key = Some(cpui::Key::Enter));
                    deliver(h);
                }
                VK_APPS if ui(|u| u.draft().page == Page::Folders) => {
                    schedule_control(h, ui(|u| u.draft().focus), mods == MOD_SHIFT)
                }
                VK_INSERT if ui(|u| u.draft().page == Page::Commands) => {
                    preferences::form(h, Target::Add)
                }
                VK_INSERT | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_SPACE | VK_DELETE
                    if ui(|u| u.draft().filtering()) =>
                {
                    return false;
                }
                VK_INSERT if ui(|u| u.draft().page.collection()) => preferences::add(h, false),
                VK_LEFT | VK_RIGHT | VK_TAB | VK_SPACE | VK_UP | VK_DOWN | VK_DELETE => ui(|u| {
                    let d = u.draft();
                    match k {
                        VK_TAB => d.action(Target::Tab(
                            TABS[(d.page as usize
                                + if mods & MOD_SHIFT != 0 {
                                    TABS.len() - 1
                                } else {
                                    1
                                })
                                % TABS.len()]
                            .0,
                        )),
                        VK_LEFT | VK_RIGHT if d.page == Page::Layout => d.action(Target::Choice(
                            d.companion,
                            if k == VK_LEFT {
                                Mode::Quick
                            } else {
                                Mode::Files
                            },
                        )),
                        VK_UP | VK_DOWN if d.page == Page::Layout => d.companion = k == VK_DOWN,
                        VK_UP | VK_DOWN if d.page == Page::Menu && mods == MOD_CONTROL => {
                            d.action(Target::Shift(d.focus, k == VK_DOWN))
                        }
                        VK_SPACE if d.page == Page::Menu => d.action(Target::DropCommand(
                            d.focus,
                            d.menu().0[d.focus].1.next(),
                            usize::MAX,
                        )),
                        VK_UP => d.step(-1),
                        VK_DOWN => d.step(1),
                        VK_LEFT | VK_RIGHT if d.page == Page::Results => d.move_rule(k == VK_RIGHT),
                        VK_LEFT | VK_RIGHT if d.page == Page::Folders => {
                            d.action(Target::Excluded(k == VK_RIGHT))
                        }
                        VK_LEFT | VK_RIGHT if d.page == Page::Favorites => {
                            d.action(Target::FavoriteFiles(k == VK_RIGHT))
                        }
                        VK_SPACE if matches!(d.page, Page::Layout | Page::Favorites) => {
                            d.action(Target::Toggle(0))
                        }
                        VK_SPACE if d.page == Page::Behavior => d.action(Target::Behavior(d.focus)),
                        VK_SPACE if d.page == Page::Keys => d.action(Target::Record(d.focus)),
                        VK_DELETE if d.page.collection() => d.action(Target::Remove(d.focus)),
                        VK_SPACE if matches!(d.page, Page::Managers | Page::Folders) => {
                            d.action(Target::Toggle(d.focus))
                        }
                        _ => {}
                    }
                }),
                _ => return false,
            }
        }
        InvalidateRect(h, null_mut(), 0);
        return true;
    }
    let action = ui(|u| u.shared.read().unwrap().keys.search_action(chord));
    match action {
        Some(keys::SETTINGS) => show(h, true),
        Some(keys::PIN) if ui(|u| u.dock.is_none()) => dispatch(h, Target::Pin, false),
        Some(keys::MENU) => {
            if ui(|u| u.current_hit().is_some()) {
                result_menu(h, ui(|u| u.selected), None);
            }
        }
        Some(keys::LOCATE) => activate(h, true),
        Some(keys::STAR) => shelf::toggle(h, ui(|u| u.current_hit())),
        Some(i @ (keys::RENAME | keys::COPY_PATH | keys::PROPERTIES)) => {
            if let Some(hit) = ui(|u| u.current_hit()) {
                if i == keys::COPY_PATH {
                    actions::apply(h, hit, actions::PATH);
                } else if i == keys::PROPERTIES && hit.kind() != Kind::Command {
                    actions::apply(h, hit, actions::PROPERTIES);
                } else if hit.kind() != Kind::Command && hit.path().file_name().is_some() {
                    actions::apply(h, hit, actions::RENAME);
                }
            }
        }
        _ => match k {
            VK_ESCAPE if ui(|u| u.dock.is_some()) => {
                let active = crate::jump::picker::active() == h;
                ui(|u| u.dock.as_mut().unwrap().escape_down = active);
            }
            VK_ESCAPE => hide(h),
            VK_RETURN if mods == 0 => activate(h, false),
            VK_RETURN => {}
            VK_TAB
                if matches!(mods, 0 | MOD_SHIFT)
                    && ui(|u| u.search_input() == SearchInput::WithCategories) =>
            {
                let current = ui(|u| u.query.category);
                let index = FILTERS.iter().position(|&(c, _)| c == current).unwrap_or(0);
                let step = if mods == MOD_SHIFT {
                    FILTERS.len() - 1
                } else {
                    1
                };
                dispatch(
                    h,
                    Target::Category(FILTERS[(index + step) % FILTERS.len()].0),
                    false,
                );
            }
            VK_RIGHT | VK_APPS if mods == 0 => {
                if k == VK_RIGHT {
                    let edit = ui(|u| u.edit);
                    let (mut start, mut end) = (0u32, 0u32);
                    SendMessageW(
                        edit,
                        EM_GETSEL,
                        (&raw mut start) as usize,
                        (&raw mut end) as isize,
                    );
                    // Both indices use UTF-16 code units, as does GetWindowTextLengthW.
                    if start != end || end != GetWindowTextLengthW(edit) as u32 {
                        return false;
                    }
                }
                if ui(|u| u.selection_lost || u.hits.is_empty()) {
                    return false;
                }
                result_menu(h, ui(|u| u.selected), None);
            }

            VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT | VK_HOME | VK_END => {
                // Let the edit control handle Ctrl/Shift and empty lists.
                if matches!(k, VK_HOME | VK_END) && (mods != 0 || ui(|u| u.hits.is_empty())) {
                    return false;
                }
                ui(|u| {
                    let i = match k {
                        VK_UP | VK_DOWN if u.selection_lost => u.selected,
                        VK_UP => u.selected.saturating_sub(1),
                        VK_DOWN => u.selected + 1,
                        VK_PRIOR => u.selected.saturating_sub(u.layout.rows),
                        VK_NEXT => u.selected + u.layout.rows,
                        VK_HOME => 0,
                        _ => u.hits.len(),
                    };
                    u.select(i);
                });
                InvalidateRect(h, null_mut(), 0);
            }
            _ => return false,
        },
    }
    true
}
unsafe extern "system" fn proc(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    if !UI.with(|c| c.try_borrow().is_ok_and(|v| v.is_some())) {
        return DefWindowProcW(h, msg, w, l);
    }
    if msg == WM_ACTIVATE && w & 0xffff == 0 {
        ui(|u| {
            if let Some(dock) = &mut u.dock {
                dock.escape_down = false;
            }
        });
    }
    if matches!(msg, WM_ACTIVATE | WM_HOTKEY | OPEN | PREFS | TRAY) && ui(|u| u.picking) {
        return 0;
    }
    match msg {
        #[cfg(test)]
        gui_tests::INSPECT => return gui_tests::inspect(h, w, l),
        CONTEXT => ui(|u| {
            let Some(path) = u.nearby.as_ref().and_then(|rx| rx.try_recv().ok()) else {
                return;
            };
            u.nearby = None;
            if u.query.nearby.as_deref() != path.as_ref() {
                u.query.nearby = path.map(Arc::new);
                // Keep the current selection on late replies, just like an index refresh.
                if !u.query.term.trim().is_empty() {
                    u.search.find(u.query.clone());
                }
            }
        }),
        WM_COMMAND if (w >> 16) as u32 == EN_SETFOCUS && l as HWND == ui(|u| u.edit) => {
            if let Some(p) = ui(|u| u.dock.as_ref().map(|d| d.picker)) {
                probe_folder(h, p.hwnd(), Some(p));
            }
        }
        shelf::LOADED => shelf::loaded(h),
        companion::CHECK => {
            if let Some(latest) = ui(|u| u.detected.try_iter().last()) {
                manual::bind(h, latest);
                companion::sync(h, latest);
            }
        }
        manual::READY => manual::show(h),
        preferences::COMMANDS_READY => preferences::commands_ready(h),
        WM_HOTKEY if w == manual::HOTKEY => manual::request(h, keys::Chord::from_hotkey(l)),
        // A queued notification can outlive the registration that generated it.
        WM_HOTKEY
            if w == 0
                || w != ui(|u| u.hotkey_id) as usize
                || keys::Chord::from_hotkey(l) != binding(keys::WAKE) =>
        {
            return 0;
        }
        fullscreen::CHECK => fullscreen::sync(h),
        WM_HOTKEY if !cfg!(test) && fullscreen::blocked() => return 0,
        companion::FINISHED => companion::finish(h, w, l != 0),
        WM_TIMER if w == FEEDBACK => {
            KillTimer(h, FEEDBACK);
            ui(|u| u.feedback = None);
            InvalidateRect(h, null_mut(), 0);
        }
        WM_TIMER if w == WIDGET_FRAME => {
            KillTimer(h, WIDGET_FRAME);
            if IsWindowVisible(h) != 0 {
                InvalidateRect(h, null_mut(), 0);
            }
        }
        WM_TIMER if w == SCROLL_SETTINGS => scroll_frame(h, Instant::now()),
        WM_TIMER if w == companion::TIMER => companion::sync(h, None),
        WM_DPICHANGED => {
            let next = (w & 0xffff) as i32;
            // A move we initiated was already laid out at the destination DPI.
            if next > 0 && next != dpi() && l != 0 {
                let rect = *(l as *const RECT);
                scale::apply(next);
                layout_window(h, false, Some(rect));
            }
        }
        WM_TIMECHANGE => {
            ui(|u| u.widgets.rows = Default::default());
            InvalidateRect(h, null_mut(), 0);
        }
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE
            if msg == WM_DISPLAYCHANGE || w == SPI_SETWORKAREA as usize =>
        {
            let mut rect = RECT::default();
            if IsWindowVisible(h) != 0 && GetWindowRect(h, &mut rect) != 0 {
                layout_window(h, false, Some(rect));
            }
            return DefWindowProcW(h, msg, w, l);
        }
        WM_EXITSIZEMOVE => remember_drag(h),
        WM_CLOSE if !cfg!(test) && ui(|u| u.preferences.is_some()) => close_prefs(h, false),
        WM_HOTKEY
            if ui(|u| {
                u.preferences
                    .as_ref()
                    .is_some_and(|d| d.recording.is_some())
            }) =>
        {
            // The live wake binding consumes its key before the recorder sees WM_KEYDOWN.
            let chord = keys::Chord::from_hotkey(l);
            key(h, chord.1, chord.0);
        }
        WM_HOTKEY | OPEN if ui(|u| u.preferences.is_some()) => show(h, true),
        WM_CLOSE if !cfg!(test) && ui(|u| u.dock.is_some()) => companion::detach(h),
        WM_HOTKEY | OPEN => {
            companion::detach(h);
            if IsWindowVisible(h) != 0 && ui(|u| u.keep_open()) && GetForegroundWindow() != h {
                probe_folder(h, GetForegroundWindow(), None);
                SetForegroundWindow(h);
                SetFocus(ui(|u| u.edit));
            } else if IsWindowVisible(h) != 0 && msg == WM_HOTKEY {
                hide(h);
            } else {
                show(h, false);
            }
        }
        PREFS => show(h, true),
        TRAY => match l as u32 {
            WM_LBUTTONUP => show(h, false),
            WM_RBUTTONUP => menu(h),
            _ => {}
        },
        WM_ACTIVATE if w & 0xffff == 0 => {
            actions::end(h, false);
            if ui(|u| u.preferences.is_some()) {
                ui(|u| {
                    u.widgets.end_navigation();
                    u.widgets.clear_focus |= u.widgets.schedule_edit.take().is_some();
                    if u.widgets.select_open.is_some() {
                        u.widgets.select_open = None;
                        u.widgets.key = Some(cpui::Key::Escape);
                    }
                    let d = u.draft();
                    d.glide = None;
                    d.recording = None;
                });
                InvalidateRect(h, null_mut(), 0);
            } else if ui(|u| u.dock.is_none() && !u.keep_open()) {
                hide(h);
            }
        }
        WM_ACTIVATE if ui(|u| u.dock.is_some() && u.preferences.is_none()) => {
            SetFocus(ui(|u| u.edit));
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT => frame(h),
        WM_CTLCOLOREDIT => {
            SetTextColor(w as HDC, native_color(render::INK));
            SetBkColor(w as HDC, native_color(render::WHITE));
            return GetStockObject(WHITE_BRUSH) as isize;
        }
        WM_COMMAND if (w >> 16) as u32 == EN_CHANGE && l as HWND == ui(|u| u.keyword) => {
            if ui(|u| u.preferences.as_ref().is_some_and(|d| d.finder.is_some())) {
                preferences::finder::update(h, l as HWND);
            } else if ui(|u| {
                u.preferences
                    .as_mut()
                    .is_some_and(|d| d.filter_editor.is_some() && d.error.take().is_some())
            }) {
                InvalidateRect(h, null_mut(), 0);
            }
        }
        WM_COMMAND if (w >> 16) as u32 == EN_CHANGE && l as HWND == ui(|u| u.edit) => {
            let mut buf = [0u16; 512];
            let len = GetWindowTextW(l as HWND, buf.as_mut_ptr(), 512);
            let term = String::from_utf16_lossy(&buf[..len as usize]);
            ui(|u| {
                if u.query.term != term {
                    u.query.term = term;
                    u.issue();
                }
            });
            if ui(|u| {
                (u.query.term.trim().is_empty()
                    || !u.hits.is_empty()
                    || u.building()
                    || (u.layout.category_rows == 0
                        && u.search_input() == SearchInput::WithCategories))
                    && u.preferences.is_none()
            }) {
                place(h, false);
            }
            InvalidateRect(h, null_mut(), 0);
        }
        RESULTS => {
            // A previous notification may already have drained the queue.
            if ui(Ui::receive) && IsWindowVisible(h) != 0 {
                if ui(|u| u.preferences.is_none()) {
                    place(h, false);
                } else {
                    InvalidateRect(h, null_mut(), 0);
                }
            }
        }
        WM_MOUSEWHEEL => {
            let delta = (w >> 16) as i16 as i32;
            if ui(|u| {
                u.widgets.select_open.is_some()
                    || u.preferences.as_ref().is_some_and(|d| {
                        matches!(d.page, Page::Menu | Page::Results) || d.finder.is_some()
                    })
            }) {
                ui(|u| u.widgets.queue_wheel(delta));
                InvalidateRect(h, null_mut(), 0);
                return 0;
            }
            ui(|u| {
                if let Some(d) = &mut u.preferences {
                    u.widgets.end_navigation();
                    u.widgets.clear_focus |= u.widgets.schedule_edit.take().is_some();
                    let active = d.glide.is_some();
                    let old = d.scroll_y;
                    d.wheel(delta, Instant::now());
                    // Resetting a running Win32 timer on each notch postpones
                    // the first paint indefinitely during a fast wheel burst.
                    if d.glide.is_some() && !active {
                        if SetTimer(h, SCROLL_SETTINGS, 15, None) == 0 {
                            d.scroll_y = d.goal();
                            d.glide = None;
                        }
                    } else if active && d.glide.is_none() {
                        KillTimer(h, SCROLL_SETTINGS);
                    }
                    if d.scroll_y != old {
                        invalidate_list(h, d, u.layout.width);
                    }
                    return;
                }
                u.wheel += delta;
                let rows = u.wheel / 120 * 3;
                u.wheel %= 120;
                let (offset, selected) = (u.offset, u.selected);
                u.scroll((offset as i32 - rows).max(0) as usize);
                if u.offset == offset {
                    return;
                }
                if matches!(u.hover, Target::Row(_)) {
                    u.hover = Target::None;
                }
                let l = u.layout;
                // The companion's footer can change when selection moves.
                let results = RECT {
                    left: 0,
                    top: px(l.top),
                    right: px(l.width),
                    bottom: px(l.height),
                };
                InvalidateRect(h, &results, 0);
                if selected != u.selected {
                    let star = RECT {
                        left: px(l.width - STAR_INSET - TOOL_GAP),
                        right: px(l.width - STAR_INSET + TOOL_WIDTH + TOOL_GAP),
                        top: 0,
                        bottom: px(HEAD),
                    };
                    InvalidateRect(h, &star, 0);
                }
            });
        }
        WM_MOUSEMOVE | WM_SETCURSOR if ui(|u| u.aiming) => {
            SetCursor(LoadCursorW(null_mut(), IDC_CROSS));
            return 1;
        }
        WM_SETCURSOR if w as HWND == h && l as u16 == HTCLIENT as u16 => {
            client_cursor();
            return 1;
        }
        WM_MOUSEMOVE => {
            let (x, y) = coords(l);
            track_leave(h);
            let (resize, redraw) = ui(|u| {
                if u.resizing {
                    let size = ((x + 5).max(660), (y + 5).max(302));
                    let changed = size != u.file_size;
                    u.file_size = size;
                    return (changed, false);
                }
                let old = u.hover;
                u.hover = u.hit(x, y);
                u.pointer(x, y);
                // A result row can gain a Locate button independently of
                // CPUI's hover highlight. Never suppress capture or dragging.
                let redraw = old != u.hover
                    || u.widgets.down
                    || u.widgets.dragging
                    || u.surface
                        .as_mut()
                        .is_none_or(|s| s.pointer_moved(u.widgets.pointer));
                (false, redraw)
            });
            client_cursor();
            if resize {
                place(h, false);
            } else if redraw {
                InvalidateRect(h, null_mut(), 0);
            }
        }
        WM_MOUSELEAVE => {
            // Mouse capture continues to deliver drag coordinates outside the client area.
            if GetCapture() == h {
                return 0;
            }
            ui(|u| {
                u.hover = Target::None;
                u.widgets.pointer = None;
            });
            InvalidateRect(h, null_mut(), 0);
        }
        WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => {
            let (x, y) = coords(l);
            ui(|u| u.widgets.right_hit = u.row_hit(u.hit(x, y)));
        }
        WM_RBUTTONUP => {
            actions::end(h, false);
            let (x, y) = coords(l);
            if let Some(i) = ui(|u| {
                let pressed = u.widgets.right_hit.take();
                let t = u.hit(x, y);
                let Target::Row(i) = t else {
                    return None;
                };
                u.matches_press(t, pressed.as_ref()).then_some(i)
            }) {
                let mut p = POINT::default();
                GetCursorPos(&mut p);
                result_menu(h, i, Some(p));
            }
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            actions::end(h, false);
            let (x, y) = coords(l);
            // Establish widget bounds even on a click immediately after opening.
            UpdateWindow(h);
            let t = ui(|u| {
                u.widgets.end_navigation();
                if let Some(d) = &mut u.preferences {
                    d.glide = None;
                }
                u.hit(x, y)
            });
            if matches!(t, Target::Move | Target::Resize | Target::Input) {
                dispatch(h, t, false);
                return 0;
            }
            if t == Target::Scroll
                && ui(|u| {
                    if u.surface.as_mut().is_some_and(|s| s.on_thumb(x, y)) {
                        return false;
                    }
                    let l = u.layout;
                    let Some(above) = u.widgets.track_at(x as f32, y as f32) else {
                        return false;
                    };
                    u.scroll(if above {
                        u.offset.saturating_sub(l.rows)
                    } else {
                        u.offset + l.rows
                    });
                    true
                })
            {
                InvalidateRect(h, null_mut(), 0);
                return 0;
            }
            SetCapture(h);
            ui(|u| {
                u.pointer(x, y);
                u.widgets.pressed_hit = if msg == WM_LBUTTONDBLCLK {
                    u.current_hit()
                } else {
                    u.row_hit(t)
                };
                let p = &mut u.widgets;
                p.double = msg == WM_LBUTTONDBLCLK;
                p.pressed = true;
                p.down = true;
                p.schedule_edit = None;
                p.previous_select = p.select_open.take();
                let (x, y) = p.pointer.unwrap();
                p.scroll_drag = p.previous_select.is_none() && p.track_at(x, y).is_some();
            });
            deliver(h);
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED if ui(|u| u.aiming) => {
            // Resolve before releasing capture. A lost capture or Escape cancels the pick.
            let image = (msg == WM_LBUTTONUP && GetCapture() == h)
                .then(|| preferences::aimed_program(h, l));
            ui(|u| {
                u.aiming = false;
                u.widgets.down = false;
                u.widgets.released = true;
                u.widgets.canceled = true;
            });
            if GetCapture() == h {
                ReleaseCapture();
            }
            SetCursor(LoadCursorW(null_mut(), IDC_ARROW));
            if let Some(image) = image {
                let page = ui(|u| u.preferences.as_ref().map(|d| d.page));
                match (page, image) {
                    (Some(Page::Commands), Some(path)) if ui(|u| u.draft().form.is_some()) => {
                        preferences::program(h, path)
                    }
                    (Some(Page::Exceptions), Some(path)) => ui(|u| {
                        let d = u.draft();
                        d.error = d.add(path).err();
                    }),
                    (Some(Page::Commands | Page::Exceptions), None) => ui(|u| {
                        u.draft().error = Some(crate::i18n::Msg::AimError.text());
                    }),
                    _ => {}
                }
            }
            deliver(h);
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            let (x, y) = coords(l);
            let held = ui(|u| {
                u.resizing = false;
                if !u.widgets.down {
                    return false;
                }
                if msg == WM_LBUTTONUP {
                    u.pointer(x, y);
                }
                u.widgets.down = false;
                u.widgets.released = true;
                u.widgets.canceled = msg == WM_CAPTURECHANGED;
                true
            });
            if GetCapture() == h {
                ReleaseCapture();
            }
            if held {
                deliver(h);
                if ui(|u| std::mem::take(&mut u.widgets.scroll_drag)) {
                    // Snap fractional list offsets back to the selected row boundary.
                    InvalidateRect(h, null_mut(), 0);
                }
            }
        }
        WM_DESTROY => {
            if !cfg!(test) {
                notify(h, NIM_DELETE);
            }
            PostQuitMessage(0);
        }
        _ => return DefWindowProcW(h, msg, w, l),
    }
    0
}
const APP_ICON: *const u16 = 101 as *const u16;
unsafe fn icon() -> HICON {
    // Private icon owned by Ui. DestroyIcon releases it after removing the tray entry.
    LoadImageW(
        GetModuleHandleW(null_mut()),
        APP_ICON,
        IMAGE_ICON,
        px(32),
        px(32),
        LR_DEFAULTCOLOR,
    )
}

fn startup_launch() -> bool {
    std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new(startup::ARG))
}

unsafe fn run(config: std::path::PathBuf) {
    if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) == 0 {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let name = w!("Popik.Popup.v1");
    let existing = FindWindowW(name, null_mut());
    if !existing.is_null() {
        if !startup_launch() {
            PostMessageW(existing, OPEN, 0, 0);
        }
        return;
    }
    windows_sys::Win32::System::Ole::OleInitialize(null_mut());
    let instance = GetModuleHandleW(null_mut());
    let wc = WNDCLASSW {
        style: CS_DBLCLKS,
        lpszClassName: name,
        lpfnWndProc: Some(proc),
        hInstance: instance,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hIcon: LoadIconW(instance, APP_ICON),
        ..Default::default()
    };
    RegisterClassW(&wc);
    let h = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        name,
        w!("Popik"),
        WS_POPUP | WS_CLIPCHILDREN | WS_BORDER,
        0,
        0,
        px(680),
        px(HEAD) + 2,
        null_mut(),
        null_mut(),
        instance,
        null_mut(),
    );
    if h.is_null() {
        return;
    }
    scale::initialize(h);
    for (kind, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
        let size = GetSystemMetricsForDpi(metric, dpi() as _);
        let image = LoadImageW(instance, APP_ICON, IMAGE_ICON, size, size, LR_SHARED);
        if !image.is_null() {
            SendMessageW(h, WM_SETICON, kind as usize, image as isize);
        }
    }
    DwmSetWindowAttribute(
        h,
        DWMWA_WINDOW_CORNER_PREFERENCE as u32,
        (&raw const CORNER).cast(),
        4,
    );
    let edit = CreateWindowExW(
        0,
        w!("EDIT"),
        w!(""),
        WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32,
        px(62),
        px(18),
        px(466),
        px(36),
        h,
        1 as _,
        instance,
        null_mut(),
    );
    let font = scale::font(px(21));
    SendMessageW(edit, WM_SETFONT, font as usize, 1);
    SetWindowSubclass(edit, Some(edit_proc), 1, 0);
    SendMessageW(edit, EM_SETLIMITTEXT, 510, 0);
    // Native child control for IME-aware keyword editing. Its owner destroys it.
    let keyword = CreateWindowExW(
        0,
        w!("EDIT"),
        w!(""),
        WS_CHILD | ES_AUTOHSCROLL as u32,
        0,
        0,
        0,
        0,
        h,
        2 as _,
        instance,
        null_mut(),
    );
    SetWindowSubclass(keyword, Some(edit_proc), 1, 0);
    SendMessageW(keyword, WM_SETFONT, font as usize, 1);
    SendMessageW(keyword, EM_SETLIMITTEXT, 64, 0);
    let paused = std::env::args_os().any(|a| a == "--search-only");
    let saved = settings::Settings::load(&config);
    crate::i18n::set(saved.language);
    let mode = saved.mode;
    let shared = Arc::new(std::sync::RwLock::new(Arc::new(saved)));
    let (detector, detected) = std::sync::mpsc::channel();
    let mut state = Ui {
        nearby: None,
        detected,
        manual: Default::default(),
        keyword,
        renaming: None,
        hotkey_id: 1,
        fullscreen: Default::default(),
        edit,
        font,
        font_height: px(21),
        config,
        search: {
            let hwnd = h as usize;
            search::start(shared.clone(), move || {
                PostMessageW(hwnd as HWND, RESULTS, 0, 0);
            })
        },
        shelf: Default::default(),
        hits: Default::default(),
        mode,
        query: Query::default(),
        selected: 0,
        selection_lost: false,
        offset: 0,
        count: 0,
        index: Default::default(),
        busy: true,
        partial: false,
        pending: true,
        icon: icon(),
        paused,
        preferences: None,
        dock: None,
        shared: shared.clone(),
        picking: false,
        aiming: false,
        feedback: None,
        layout: Layout::default(),
        hover: Target::None,
        widgets: Default::default(),
        surface: None,
        available: (0, 0),
        file_size: (980, 650),
        file_window: shared.read().unwrap().file_window,
        quick_pinned: false,
        resizing: false,
        wheel: 0,
    };
    state.issue();
    UI.with(|c| c.replace(Some(state)));
    shelf::refresh(h);
    if !cfg!(test) && !notify(h, NIM_ADD) {
        MessageBoxW(h, wide_msg!(TrayError), w!("Popik"), MB_ICONERROR);
        return;
    }
    if !cfg!(test) && !register(h, 1, binding(keys::WAKE)) {
        ui(|u| u.hotkey_id = 0);
        MessageBoxW(h, wide_msg!(RegisterError), w!("Popik"), MB_ICONWARNING);
    }
    jump::ENABLED.store(!paused, Ordering::Relaxed);
    let hook = if cfg!(test) {
        null_mut()
    } else {
        let popup = h as usize;
        let notify = move |p| {
            if detector.send(p).is_ok() {
                PostMessageW(popup as HWND, companion::CHECK, 0, 0);
            }
        };
        jump::listen(shared, if paused { None } else { Some(Box::new(notify)) })
    };
    if !cfg!(test) && hook.is_null() {
        MessageBoxW(h, wide_msg!(HookError), w!("Popik"), MB_ICONWARNING);
    }
    if !cfg!(test) {
        fullscreen::start(h);
    }
    if cfg!(test) || (!startup_launch() && !fullscreen::blocked()) {
        show(h, false);
    }
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        if (msg.hwnd == edit || msg.hwnd == h)
            && matches!(msg.message, WM_KEYUP | WM_SYSKEYUP)
            && msg.wParam == VK_ESCAPE as usize
            && companion::release_escape(h)
        {
            continue;
        }
        if (msg.hwnd == edit || msg.hwnd == h || msg.hwnd == keyword)
            && matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN)
        {
            let k = msg.wParam as u16;
            let mods = modifiers();
            let composing = COMPOSING.with(|c| c.get());
            if !composing
                && msg.lParam & (1 << 30) != 0
                && (matches!(k, VK_RETURN | VK_ESCAPE)
                    || (k == VK_SPACE && ui(|u| u.widgets.navigating))
                    || (ui(|u| u.preferences.is_none())
                        && ui(|u| {
                            u.shared
                                .read()
                                .unwrap()
                                .keys
                                .search_action(keys::Chord(mods, k))
                                .is_some()
                        })))
            {
                continue;
            }
            if !composing && key(h, k, mods) {
                continue;
            }
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    if !hook.is_null() {
        UnhookWinEvent(hook);
    }
    jump::stop_pane_hook();
    UnregisterHotKey(h, manual::HOTKEY as i32);
    UnregisterHotKey(h, ui(|u| u.hotkey_id));
    if let Some(u) = UI.with(|c| c.take()) {
        DeleteObject(u.font);
        DestroyIcon(u.icon);
    }
    windows_sys::Win32::System::Ole::OleUninitialize();
}
static CORNER: i32 = 2;
pub(crate) fn launch() {
    unsafe {
        if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--licenses")) {
            licenses::show();
            return;
        }
        // A tray app has no persistent taskbar window. If the launching
        // file manager stays alive, Task Manager can fold the resident into
        // that manager. Hand off once before opening the profile or watching
        // disks. A second invocation only wakes the existing window.
        let existing = FindWindowW(w!("Popik.Popup.v1"), null_mut());
        if !existing.is_null() {
            if !startup_launch() {
                PostMessageW(existing, OPEN, 0, 0);
            }
            return;
        }
        if std::env::args_os().nth(1).is_none()
            && let Ok(exe) = std::env::current_exe()
            && let Ok(child) = std::process::Command::new(exe).arg("--resident").spawn()
        {
            AllowSetForegroundWindow(child.id());
            return;
        }
        // Also run directly if Windows could not start the resident.
        SetCurrentProcessExplicitAppUserModelID(w!("Popik.Desktop.Search"));
        run(settings::portable_config());
    }
}
