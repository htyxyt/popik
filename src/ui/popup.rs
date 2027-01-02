//! CPUI popups. The owner (or the standalone tray menu) has focus. Only the
//! root captures the pointer. The Windows Shell supplies commands, not windows.
use super::*;
use cpui::{App, Color};
use results::{BAR_ID, MenuItem};
use std::time::{Duration, Instant};

pub(super) struct Anchor {
    pub at: POINT,
    pub above: i32,
    pub width: i32,
    pub dpi: i32,
}
pub(super) struct Row {
    pub item: MenuItem,
    pub gap: i32,
    pub toggle: Option<bool>,
    pub sub: HMENU,
    pub position: usize,
    pub bitmap: HBITMAP,
    pub owner_data: Option<usize>,
    pub mnemonic: Option<char>,
    place: Option<render::PlaceRow>,
}
impl Row {
    pub fn command(item: MenuItem) -> Self {
        Self {
            gap: results::group_gap(item.id),
            toggle: None,
            item,
            sub: null_mut(),
            position: 0,
            bitmap: null_mut(),
            owner_data: None,
            mnemonic: None,
            place: None,
        }
    }
    pub fn place(title: &str, path: Option<String>, id: usize) -> Self {
        let mut row = Self::command(MenuItem {
            id: id as i32,
            label: String::new(),
            key: String::new(),
            glyph: cpui::IconName::FolderOpen,
            disabled: id == 0,
        });
        row.gap = 0;
        row.place = Some(render::PlaceRow {
            title: title.to_owned(),
            path,
            selected: false,
        });
        row
    }
    fn height(&self) -> i32 {
        if let Some(place) = &self.place {
            if place.path.is_some() { 56 } else { 36 }
        } else if self.item.id == BAR_ID {
            results::BAR_HEIGHT
        } else {
            34 + self.gap
        }
    }
}

const PAD: i32 = 4;
struct Model {
    rows: Vec<Row>,
    bar: Vec<MenuItem>,
    selected: Option<usize>,
    column: usize,
    first: usize,
    height: i32,
}
impl Model {
    fn visible(&self) -> std::ops::Range<usize> {
        let mut y = PAD;
        let mut end = self.first;
        for row in &self.rows[self.first..] {
            y += row.height();
            if y + PAD > self.height && end > self.first {
                break;
            }
            end += 1;
        }
        self.first..end
    }
    fn top(&self, i: usize) -> i32 {
        PAD + self.rows[self.first..i]
            .iter()
            .map(Row::height)
            .sum::<i32>()
    }
    fn pick(&mut self, index: Option<usize>, column: usize) {
        self.selected = index;
        self.column = column;
        if let Some(i) = index {
            self.first = self.first.min(i);
            while i >= self.visible().end {
                self.first += 1;
            }
        }
    }
    fn step(&mut self, down: bool) {
        let n = self.rows.len();
        let mut i = self.selected.unwrap_or(if down { n - 1 } else { 0 });
        for _ in 0..n {
            i = if down { (i + 1) % n } else { (i + n - 1) % n };
            if !self.rows[i].item.disabled {
                self.pick(Some(i), 0);
                break;
            }
        }
    }
    fn scroll(&mut self, amount: i32) {
        for _ in 0..amount.unsigned_abs().min(12) {
            if amount > 0 && self.visible().end < self.rows.len() {
                self.first += 1;
            } else if amount < 0 {
                self.first = self.first.saturating_sub(1);
            }
        }
        self.selected = None;
    }
    fn hit(&self, x: i32, y: i32, width: i32) -> Option<(usize, usize)> {
        let mut top = PAD;
        for i in self.visible() {
            let r = &self.rows[i];
            if y >= top + r.gap && y < top + r.height() && !r.item.disabled {
                let col = if r.item.id == BAR_ID && !self.bar.is_empty() {
                    (x.max(0) as usize * self.bar.len() / width.max(1) as usize)
                        .min(self.bar.len() - 1)
                } else {
                    0
                };
                return Some((i, col));
            }
            top += r.height();
        }
        None
    }
}
impl render::Present for Model {}
impl App for Model {
    fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
        let visible = self.visible();
        // The native window reserves exactly one physical pixel on each
        // side. Keep the Shell icon origins and the hit grid aligned.
        let pixel = 1. / ui.scale_factor();
        let edge = Color::hex(0xb9c6d6);
        ui.column()
            .w_fill()
            .h_fill()
            .p(pixel)
            .gap(0)
            .bg(edge)
            .children(|ui| {
                ui.column()
                    .w_fill()
                    .h_fill()
                    .gap(0)
                    .pt(PAD)
                    .bg(Color::hex(render::WHITE))
                    .children(|ui| {
                        for i in visible.clone() {
                            let selected = self.selected == Some(i);
                            let row = &mut self.rows[i];
                            ui.row().w_fill().h(row.height()).children(|ui| {
                                if let Some(p) = &mut row.place {
                                    p.selected = selected;
                                    p.ui(ui);
                                } else {
                                    let bar = if row.item.id == BAR_ID {
                                        self.bar.as_slice()
                                    } else {
                                        &[]
                                    };
                                    render::menu_row(ui, row, bar, self.column, selected);
                                }
                            });
                        }
                    });
            });
        if visible.len() < self.rows.len() {
            let (_, height) = ui.window_size();
            let y =
                |row: usize| pixel + (height - 2. * pixel) * row as f32 / self.rows.len() as f32;
            let top = y(visible.start);
            // Place::At adds a safety gap for floating controls. This bar
            // belongs directly against the inside of the window border.
            ui.overlay(cpui::Place::Edge(cpui::Side::Right))
                .w(3. + pixel)
                .h(height)
                .pt(top)
                .pr(pixel)
                .children(|ui| {
                    ui.row()
                        .w(3)
                        .h((y(visible.end) - top).max(pixel))
                        .bg(edge)
                        .children(|_| {});
                });
        }
    }
}

struct Panel {
    model: Model,
    surface: Option<Box<Surface>>,
    menu: HMENU,
    dpi: i32,
}
fn pixels(n: i32, d: i32) -> i32 {
    (n * d + 48) / 96
}
impl Panel {
    unsafe fn paint(&mut self, h: HWND, dc: HDC) {
        let mut rect = RECT::default();
        GetClientRect(h, &mut rect);
        let d = self.dpi;
        if !Surface::present(&mut self.surface, dc, rect, d as f32 / 96., &mut self.model) {
            return;
        }
        // Borrow the original Shell bitmaps only while their menu is alive.
        let m = &self.model;
        let visible = m.visible();
        let mut top = PAD;
        for i in visible {
            let row = &m.rows[i];
            let y = 1 + pixels(top + row.gap, d);
            top += row.height();
            if !row.bitmap.is_null() {
                let mut b = BITMAP::default();
                if GetObjectW(row.bitmap, size_of::<BITMAP>() as _, (&raw mut b).cast()) != 0 {
                    let src = CreateCompatibleDC(dc);
                    let old = SelectObject(src, row.bitmap);
                    let size = pixels(17, d);
                    GdiAlphaBlend(
                        dc,
                        1 + pixels(14, d),
                        y + pixels(8, d),
                        size,
                        size,
                        src,
                        0,
                        0,
                        b.bmWidth,
                        b.bmHeight,
                        BLENDFUNCTION {
                            BlendOp: AC_SRC_OVER as _,
                            BlendFlags: 0,
                            SourceConstantAlpha: 255,
                            AlphaFormat: if b.bmBitsPixel == 32 {
                                AC_SRC_ALPHA as _
                            } else {
                                0
                            },
                        },
                    );
                    SelectObject(src, old);
                    DeleteDC(src);
                }
            }
            if let Some(data) = row.owner_data {
                // A few extensions supply only a draw callback, without text.
                let mut draw = DRAWITEMSTRUCT {
                    CtlType: ODT_MENU,
                    itemID: row.item.id as u32,
                    itemAction: ODA_DRAWENTIRE,
                    itemState: if m.selected == Some(i) {
                        ODS_SELECTED
                    } else if row.item.disabled {
                        ODS_DISABLED
                    } else {
                        0
                    },
                    hwndItem: self.menu.cast(),
                    hDC: dc,
                    itemData: data,
                    rcItem: RECT {
                        left: 1 + pixels(6, d),
                        top: y,
                        right: rect.right - 1 - pixels(20, d),
                        bottom: 1 + pixels(top, d),
                    },
                    ..Default::default()
                };
                let saved = SaveDC(dc);
                let r = draw.rcItem;
                IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
                shell_menu::forward(WM_DRAWITEM, 0, (&raw mut draw) as isize);
                RestoreDC(dc, saved);
            }
        }
    }
}

pub(super) const CLASS: *const u16 = w!("Popik.Menu");
unsafe extern "system" fn proc(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    match msg {
        WM_ERASEBKGND => return 1,
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as _,
        WM_CAPTURECHANGED | WM_CANCELMODE | WM_KILLFOCUS => {
            if GetCapture() == h {
                ReleaseCapture();
            }
            PostMessageW(h, WM_NULL, 0, 0);
            return 0;
        }
        WM_PAINT | WM_PRINTCLIENT => {
            let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *const RefCell<Panel>;
            let mut ps = PAINTSTRUCT::default();
            let dc = if msg == WM_PAINT {
                BeginPaint(h, &mut ps)
            } else {
                w as HDC
            };
            if let Some(panel) = ptr.as_ref()
                && let Ok(mut p) = panel.try_borrow_mut()
            {
                p.paint(h, dc);
            }
            if msg == WM_PAINT {
                EndPaint(h, &ps);
            }
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(h, msg, w, l)
}

struct Window {
    h: HWND,
    panel: Box<RefCell<Panel>>,
    rect: RECT,
}
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            SetWindowLongPtrW(self.h, GWLP_USERDATA, 0);
            DestroyWindow(self.h);
            let menu = self.panel.get_mut().menu;
            if !menu.is_null() {
                shell_menu::forward(WM_UNINITMENUPOPUP, menu as usize, 0);
            }
        }
    }
}
impl Window {
    unsafe fn geometry(
        anchor: &Anchor,
        parent: Option<RECT>,
        rows: &[Row],
    ) -> Option<(i32, i32, i32, i32, i32, i32)> {
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as _,
            ..Default::default()
        };
        if GetMonitorInfoW(
            MonitorFromPoint(anchor.at, MONITOR_DEFAULTTONEAREST),
            &mut mi,
        ) == 0
        {
            return None;
        }
        let r = mi.rcWork;
        let d = anchor.dpi.max(1);
        let width = (pixels(anchor.width, d) + 2).min(r.right - r.left);
        let height = (rows.iter().map(Row::height).sum::<i32>() + PAD * 2)
            .min((r.bottom - r.top - 2) * 96 / d);
        let size = pixels(height, d) + 2;
        let x = if let Some(p) = parent
            && p.right + width > r.right
            && p.left - width >= r.left
        {
            p.left - width
        } else {
            anchor.at.x
        };
        let y = if parent.is_none() && anchor.at.y + size > r.bottom && anchor.above - size >= r.top
        {
            anchor.above - size
        } else {
            anchor.at.y
        };
        let x = x.clamp(r.left, r.right - width);
        let y = y.clamp(r.top, r.bottom - size);
        Some((d, x, y, width, size, height))
    }
    unsafe fn update_places(&mut self, anchor: &Anchor, rows: Vec<Row>) {
        let Some((_, x, y, width, size, height)) = Self::geometry(anchor, None, &rows) else {
            return;
        };
        self.change(|m| {
            m.rows = rows;
            m.height = height;
        });
        self.rect = RECT {
            left: x,
            top: y,
            right: x + width,
            bottom: y + size,
        };
        SetWindowPos(
            self.h,
            null_mut(),
            x,
            y,
            width,
            size,
            SWP_NOACTIVATE | SWP_NOZORDER,
        );
    }
    unsafe fn open(
        owner: HWND,
        anchor: &Anchor,
        parent: Option<RECT>,
        menu: HMENU,
        rows: Vec<Row>,
        bar: Vec<MenuItem>,
        keyboard: bool,
    ) -> Option<Self> {
        if rows.is_empty() {
            return None;
        }
        let (d, x, y, width, size, height) = Self::geometry(anchor, parent, &rows)?;
        let mut model = Model {
            rows,
            bar,
            selected: None,
            column: 0,
            first: 0,
            height,
        };
        if keyboard {
            if parent.is_none() && !model.bar.is_empty() {
                model.selected = Some(0);
            }
            model.step(true);
        }
        let panel = Box::new(RefCell::new(Panel {
            model,
            surface: None,
            menu,
            dpi: d,
        }));
        // Only the tray root has no visible owner. Give it keyboard focus
        // directly without ever showing the hidden search window.
        let standalone = owner.is_null();
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | if standalone { 0 } else { WS_EX_NOACTIVATE },
            CLASS,
            if parent.is_none() {
                w!("Popik.Menu")
            } else {
                w!("Popik.Submenu")
            },
            WS_POPUP,
            x,
            y,
            width,
            size,
            owner,
            null_mut(),
            GetModuleHandleW(null_mut()),
            null_mut(),
        );
        if h.is_null() {
            return None;
        }
        SetWindowLongPtrW(h, GWLP_USERDATA, (&raw const *panel) as isize);
        if standalone {
            DwmSetWindowAttribute(
                h,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&raw const CORNER).cast(),
                size_of::<i32>() as u32,
            );
            ShowWindow(h, SW_SHOW);
            SetForegroundWindow(h);
            SetFocus(h);
        } else {
            ShowWindow(h, SW_SHOWNOACTIVATE);
        }
        UpdateWindow(h);
        Some(Self {
            h,
            panel,
            rect: RECT {
                left: x,
                top: y,
                right: x + width,
                bottom: y + size,
            },
        })
    }
    fn change(&self, update: impl FnOnce(&mut Model)) {
        update(&mut self.panel.borrow_mut().model);
        unsafe {
            InvalidateRect(self.h, null_mut(), 0);
        }
    }
    fn hit(&self, pt: POINT) -> Option<(usize, usize)> {
        let p = self.panel.borrow();
        p.model.hit(
            (pt.x - self.rect.left - 1) * 96 / p.dpi,
            (pt.y - self.rect.top - 1) * 96 / p.dpi,
            (self.rect.right - self.rect.left - 2) * 96 / p.dpi,
        )
    }
    fn command(&self) -> i32 {
        let p = self.panel.borrow();
        let m = &p.model;
        let Some(i) = m.selected else { return 0 };
        let mut item = &m.rows[i].item;
        if item.id == BAR_ID && !m.bar.is_empty() {
            item = &m.bar[m.column];
        }
        if item.disabled { 0 } else { item.id }
    }
    fn child(&self) -> Option<(HMENU, usize, Anchor)> {
        let p = self.panel.borrow();
        let m = &p.model;
        let i = m.selected?;
        let row = &m.rows[i];
        if row.sub.is_null() {
            return None;
        }
        let at = POINT {
            x: self.rect.right,
            y: self.rect.top + pixels(m.top(i) + row.gap - PAD, p.dpi),
        };
        Some((
            row.sub,
            row.position,
            Anchor {
                at,
                above: at.y,
                width: 312,
                dpi: p.dpi,
            },
        ))
    }
}

unsafe fn expand(stack: &mut Vec<Window>, keyboard: bool) {
    let parent = stack.last().unwrap();
    let Some((menu, pos, anchor)) = parent.child() else {
        return;
    };
    if stack.iter().any(|w| w.panel.borrow().menu == menu) {
        return;
    }
    let rows = shell_menu::rows(menu, pos);
    if let Some(win) = Window::open(
        parent.h,
        &anchor,
        Some(parent.rect),
        menu,
        rows,
        vec![],
        keyboard,
    ) {
        stack.push(win);
    } else {
        shell_menu::forward(WM_UNINITMENUPOPUP, menu as usize, 0);
    }
}
fn close_children(stack: &mut Vec<Window>, keep: usize) {
    while stack.len() > keep {
        stack.pop();
    }
}

type Refresh<'a> = &'a mut dyn FnMut() -> Option<Vec<Row>>;

unsafe fn run(
    owner: HWND,
    stack: &mut Vec<Window>,
    anchor: &Anchor,
    mut refresh: Option<Refresh<'_>>,
) -> i32 {
    let root = stack[0].h;
    let mut hover = None;
    let mut pressed = None;
    let mut msg = MSG::default();
    let mut wheel = 0;
    let mut cursor = POINT::default();
    let mut last = (GetCursorPos(&mut cursor) != 0).then_some((cursor.x, cursor.y));
    let mut delay = None;
    SetCapture(root);
    SetTimer(root, 1, 40, None);
    while GetCapture() == root && IsWindowVisible(owner) != 0 {
        let got = GetMessageW(&mut msg, null_mut(), 0, 0);
        if got <= 0 {
            if got == 0 {
                PostQuitMessage(msg.wParam as _);
            }
            break;
        }
        if GetCapture() != root || IsWindowVisible(owner) == 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
            break;
        }
        let current = stack.last().unwrap();
        match msg.message {
            WM_TIMER if msg.hwnd == root => {
                if pressed.is_none()
                    && let Some(next) = refresh.as_mut().and_then(|f| f())
                {
                    stack[0].update_places(anchor, next);
                }
                if let Some((deadline, point)) = delay
                    && Instant::now() >= deadline
                {
                    delay = None;
                    // Re-evaluate the pointer if it has stopped over the parent.
                    last = None;
                    PostMessageW(root, WM_MOUSEMOVE, 0, point);
                }
                if let Some(deadline) = hover
                    && Instant::now() >= deadline
                {
                    hover = None;
                    expand(stack, false);
                }
            }
            WM_CANCELMODE | WM_SYSKEYDOWN => break,
            WM_KEYDOWN | WM_CHAR => {
                hover = None;
                delay = None;
                let key = msg.wParam as u16;
                if msg.message == WM_CHAR {
                    continue;
                }
                let bar = {
                    let p = current.panel.borrow();
                    !p.model.bar.is_empty() && p.model.selected == Some(0)
                };
                match key {
                    VK_LEFT if bar && current.panel.borrow().model.column > 0 => {
                        current.change(|m| m.column -= 1)
                    }
                    VK_LEFT | VK_ESCAPE => {
                        if stack.len() == 1 {
                            break;
                        }
                        stack.pop();
                    }
                    VK_DOWN | VK_UP => current.change(|m| m.step(key == VK_DOWN)),
                    VK_HOME | VK_END => current.change(|m| {
                        m.selected = None;
                        m.step(key == VK_HOME);
                    }),
                    VK_NEXT | VK_PRIOR => current.change(|m| {
                        for _ in 0..m.visible().len().max(1) {
                            m.step(key == VK_NEXT);
                        }
                    }),
                    VK_RIGHT if bar => current.change(|m| m.column = (m.column + 1) % m.bar.len()),
                    VK_RETURN | VK_SPACE | VK_RIGHT => {
                        if current.child().is_some() {
                            expand(stack, true);
                        } else if key != VK_RIGHT && current.command() > 0 {
                            return current.command();
                        }
                    }
                    _ => {
                        let (matches, selected) = {
                            let p = current.panel.borrow();
                            let matches: Vec<_> = p
                                .model
                                .rows
                                .iter()
                                .enumerate()
                                .filter(|(_, r)| {
                                    !r.item.disabled && r.mnemonic == char::from_u32(key as u32)
                                })
                                .map(|(i, _)| i)
                                .collect();
                            (matches, p.model.selected)
                        };
                        if let Some(&first) = matches.first() {
                            // Duplicate access keys cycle between entries. Only Enter activates one.
                            let i = matches
                                .iter()
                                .copied()
                                .find(|i| Some(*i) > selected)
                                .unwrap_or(first);
                            current.change(|m| m.pick(Some(i), 0));
                            if matches.len() > 1 {
                                continue;
                            }
                            if current.child().is_some() {
                                expand(stack, true);
                            } else {
                                return current.command();
                            }
                        }
                    }
                }
            }
            WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP
            | WM_MOUSEWHEEL => {
                let mut pt = POINT {
                    x: msg.lParam as i16 as i32,
                    y: (msg.lParam >> 16) as i16 as i32,
                };
                if msg.message != WM_MOUSEWHEEL {
                    ClientToScreen(msg.hwnd, &mut pt);
                }
                let moving = msg.message == WM_MOUSEMOVE;
                if moving && last == Some((pt.x, pt.y)) {
                    continue;
                }
                let previous = last.replace((pt.x, pt.y));
                delay = None;
                let index = stack.iter().rposition(|win| PtInRect(&win.rect, pt) != 0);
                let down = matches!(msg.message, WM_LBUTTONDOWN | WM_RBUTTONDOWN);
                let Some(level) = index else {
                    hover = None;
                    if !moving {
                        break;
                    }
                    continue;
                };
                let parent = &stack[level];
                if msg.message == WM_MOUSEWHEEL {
                    wheel -= (msg.wParam >> 16) as i16 as i32;
                    if wheel.abs() >= 120 {
                        let n = wheel / 120;
                        wheel %= 120;
                        hover = None;
                        parent.change(|m| m.scroll(3 * n));
                        close_children(stack, level + 1);
                    }
                    continue;
                }
                let hit = parent.hit(pt);
                let changed = {
                    let p = parent.panel.borrow();
                    p.model.selected.map(|i| (i, p.model.column)) != hit
                };
                if changed {
                    hover = None;
                    if hit.is_none() && level + 1 < stack.len() {
                        continue;
                    }
                    // Give the pointer time to cross other rows on a diagonal
                    // approach to a tall child, especially a submenu opening up.
                    if moving
                        && msg.hwnd == root
                        && let Some((x, _)) = previous
                        && let Some(child) = stack.get(level + 1)
                        && (if child.rect.left >= parent.rect.right {
                            pt.x > x
                        } else {
                            pt.x < x
                        })
                    {
                        delay = Some((Instant::now() + Duration::from_millis(190), msg.lParam));
                        continue;
                    }
                    parent.change(|m| m.pick(hit.map(|v| v.0), hit.map_or(0, |v| v.1)));
                    if parent.child().is_some() {
                        hover = Some(Instant::now() + Duration::from_millis(160));
                    }
                    close_children(stack, level + 1);
                }
                if moving {
                    continue;
                }
                let Some(hit) = hit else { continue };
                if down {
                    pressed = Some((level, hit));
                } else if pressed.take() == Some((level, hit)) {
                    hover = None;
                    if stack[level].child().is_some() {
                        if stack.len() == level + 1 {
                            expand(stack, false);
                        }
                    } else if stack[level].command() > 0 {
                        return stack[level].command();
                    }
                }
            }
            _ => {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
    0
}

unsafe fn register() {
    let cls = WNDCLASSW {
        lpfnWndProc: Some(proc),
        lpszClassName: CLASS,
        hInstance: GetModuleHandleW(null_mut()),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        ..Default::default()
    };
    RegisterClassW(&cls);
}

pub(super) unsafe fn tray(anchor: Anchor, rows: Vec<Row>) -> Option<i32> {
    register();
    let root = Window::open(null_mut(), &anchor, None, null_mut(), rows, vec![], false)?;
    root.panel.borrow().surface.as_ref()?;
    Some(track_root(root.h, root, anchor, None))
}

pub(super) unsafe fn track(
    owner: HWND,
    anchor: Anchor,
    rows: Vec<Row>,
    bar: Vec<MenuItem>,
    keyboard: bool,
    refresh: Option<Refresh<'_>>,
) -> i32 {
    register();
    let Some(root) = Window::open(owner, &anchor, None, null_mut(), rows, bar, keyboard) else {
        return 0;
    };
    track_root(owner, root, anchor, refresh)
}

unsafe fn track_root(
    owner: HWND,
    root: Window,
    anchor: Anchor,
    refresh: Option<Refresh<'_>>,
) -> i32 {
    let mut stack = vec![root];
    let result = run(owner, &mut stack, &anchor, refresh);
    KillTimer(stack[0].h, 1);
    if GetCapture() == stack[0].h {
        ReleaseCapture();
    }
    close_children(&mut stack, 0);
    result
}

#[cfg(test)]
pub(super) unsafe fn inspect(column: bool) -> isize {
    let h = FindWindowW(CLASS, w!("Popik.Menu"));
    if crate::providers::owner(h) != Some(std::process::id()) {
        return 0;
    }
    let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *const RefCell<Panel>;
    let Some(panel) = ptr.as_ref() else {
        return 0;
    };
    let p = panel.borrow();
    if column {
        p.model.column as isize
    } else {
        (p.model.selected == Some(0) && !p.model.bar.is_empty()) as isize
    }
}

#[test]
fn popup_frame_keeps_physical_border_and_overflow_indicator() {
    let mut model = Model {
        rows: (1..20).map(|i| Row::place("folder", None, i)).collect(),
        bar: vec![],
        selected: None,
        column: 0,
        first: 0,
        height: 180,
    };
    for scale in [1., 1.25, 1.5, 2.] {
        let mut ctx = cpui::Context::new(cpui::Theme::light());
        let mut target = cpui::Offscreen::new(300., 180., scale).unwrap();
        ctx.frame(&mut target, &mut model);
        let frame = target.snapshot();
        let w = frame.width as usize;
        let at = |x: usize, y: usize| frame.pixels[w * y + x] & 0xffffff;
        assert_eq!(at(0, 0), 0xb9c6d6);
        assert_eq!(at(1, 2), render::WHITE);
        assert_eq!(at(w - 3, 12), 0xb9c6d6, "overflow at {scale}");
        assert_eq!(at(w - 3, 120), render::WHITE);
        model.first = model.rows.len() - 4;
        ctx.frame(&mut target, &mut model);
        let pixels = &target.snapshot().pixels;
        assert_eq!(pixels[12 * w + w - 3] & 0xffffff, render::WHITE);
        assert_eq!(pixels[pixels.len() - 12 * w - 3] & 0xffffff, 0xb9c6d6);
        model.first = 0;
    }
}

#[test]
fn overflow_skips_headers_and_keeps_selection_visible() {
    let mut m = Model {
        rows: (0..20)
            .map(|i| Row::place("folder", (i > 0).then(String::new), i))
            .collect(),
        bar: vec![],
        selected: None,
        column: 0,
        first: 0,
        height: 180,
    };
    assert!(m.hit(12, 20, 300).is_none());
    assert_eq!(m.hit(30, 55, 300), Some((1, 0)));
    m.step(true);
    assert_eq!(m.selected, Some(1));
    m.step(false);
    assert_eq!(m.selected, Some(19));
    assert!(m.visible().contains(&19));
    m.scroll(-3);
    assert_eq!(m.selected, None);
    assert!(m.visible().end < 20);
}

#[test]
fn shell_submenus_keep_command_identity_and_state() {
    unsafe {
        let menu = CreatePopupMenu();
        let child = CreatePopupMenu();
        assert_ne!(AppendMenuW(child, MF_STRING, 0x1234, w!("&Edit")), 0);
        assert_ne!(AppendMenuW(menu, MF_GRAYED, 0x1200, w!("Unavailable")), 0);
        assert_ne!(AppendMenuW(menu, MF_SEPARATOR, 0, null_mut()), 0);
        assert_ne!(AppendMenuW(menu, MF_POPUP, child as usize, w!("&Tools")), 0);
        let rows = shell_menu::rows(menu, 0);
        assert_eq!(rows.len(), 2);
        assert!(rows[0].item.disabled);
        assert_eq!(rows[1].gap, 8);
        assert_eq!(rows[1].position, 2);
        assert_eq!(rows[1].sub, child);
        assert_eq!(rows[1].mnemonic, Some('T'));
        let nested = shell_menu::rows(rows[1].sub, rows[1].position);
        assert_eq!(nested[0].item.id, 0x1234);
        assert_eq!(nested[0].item.label, "Edit");
        DestroyMenu(menu);
    }
}
