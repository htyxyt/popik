//! CPUI owns layout, text and the CPU pixel buffer. The Win32 host keeps the
//! edit controls, menu loop and picker ownership on its existing UI thread.
use super::Ui;
use crate::ui::{dpi, results::MenuItem};
use cpui::{App, Context, FontSet, Frame, Offscreen, Rect, Theme};
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::Gdi::*,
    UI::Controls::{DRAWITEMSTRUCT, ODS_SELECTED},
};

// Messages travel to CPUI before a frame. Run actions after EndPaint, outside
// the UI borrow: a native file picker or menu can run a nested message loop.
#[derive(Default)]
pub(in crate::ui) struct Interaction {
    pub pointer: Option<(f32, f32)>,
    pub down: bool,
    pub pressed: bool,
    pub released: bool,
    pub canceled: bool,
    pub double: bool,
    pub key: Option<cpui::Key>,
    pub digit: Option<char>,
    pub schedule_edit: Option<usize>,
    pub focus_language: bool,
    pub dragging: bool,
    pub focus_control: Option<(usize, bool)>,
    pub clear_focus: bool,
    pub select_open: Option<cpui::Id>,
    pub previous_select: Option<cpui::Id>,
    pub minimum_hover: bool,
    pub scan_hover: Option<usize>,
    pub wheel: f32,
    pub action: Option<super::Target>,
    pub hand: bool,
    pub repaint_after: Option<u32>,
    pub scroll_drag: bool,
    pub offset: Option<usize>,
}

impl App for Ui {
    fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
        let mut input = std::mem::take(&mut self.widgets);
        input.hand = false;
        input.scan_hover = None;
        if std::mem::take(&mut input.clear_focus) {
            ui.clear_focus();
        }
        if let Some(d) = &self.preferences {
            ui.key("preferences", |ui| {
                super::options::settings(ui, self, d, &mut input)
            });
        } else {
            ui.key("search", |ui| {
                super::search_view::search(ui, self, &mut input)
            });
        }
        // A time stepper can repeat on timed frames and request another
        // layout pass. Give it the updated draft value on that pass.
        if let Some(t @ super::Target::Plan(..)) = input.action {
            input.action = None;
            self.draft().action(t);
            ui.request_repaint();
        }
        self.widgets = input;
    }

    fn paint(&mut self, _: u32, frame: &mut Frame<'_>, rect: Rect) {
        super::options::logo(frame, rect);
    }
}

struct MenuRow {
    bar: Vec<MenuItem>,
    column: usize,
    item: MenuItem,
    selected: bool,
}

impl App for MenuRow {
    fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
        use super::{BLUE, INK, LINE, SOFT, WHITE, color};
        if !self.bar.is_empty() {
            ui.column()
                .w_fill()
                .h_fill()
                .gap(0)
                .bg(color(WHITE))
                .children(|ui| {
                    ui.row().w_fill().h_fill().gap(0).py(5).children(|ui| {
                        for (i, b) in self.bar.iter().enumerate() {
                            let on = self.selected && self.column == i && !b.disabled;
                            let danger = b.id == crate::ui::actions::DELETE;
                            let ink = if b.disabled {
                                0xaab4c6
                            } else if danger {
                                0xb52d44
                            } else if on {
                                BLUE
                            } else {
                                INK
                            };
                            let bg = if !on {
                                WHITE
                            } else if danger {
                                0xffeef0
                            } else {
                                SOFT
                            };
                            ui.column()
                                .w_fill()
                                .h_fill()
                                .gap(4)
                                .items_center()
                                .justify_center()
                                .bg(color(bg))
                                .rounded(7)
                                .children(|ui| {
                                    ui.icon(b.glyph).size(18).text_color(color(ink));
                                    ui.text(&b.label)
                                        .truncate()
                                        .text_size(13)
                                        .text_color(color(ink));
                                });
                        }
                    });
                    ui.row().w_fill().h(1).bg(color(LINE)).children(|_| {});
                });
            return;
        }
        let item = &self.item;
        let gap = crate::ui::results::group_gap(item.id);
        let delete = item.id == crate::ui::actions::DELETE;
        let ink = if item.disabled {
            0xaab4c6
        } else if delete {
            0xb52d44
        } else if self.selected {
            BLUE
        } else {
            INK
        };
        let bg = if !self.selected {
            WHITE
        } else if delete {
            0xffeef0
        } else {
            SOFT
        };
        ui.column()
            .w_fill()
            .h_fill()
            .gap(0)
            .bg(color(WHITE))
            .children(|ui| {
                if gap > 0 {
                    super::gap(ui, gap / 2);
                    ui.row().w_fill().h(1).bg(color(LINE)).children(|_| {});
                    super::gap(ui, gap / 2 - 1);
                }
                ui.row().w_fill().h_fill().px(4).py(1).children(|ui| {
                    ui.row()
                        .w_fill()
                        .h_fill()
                        .px(10)
                        .gap(11)
                        .rounded(7)
                        .bg(color(bg))
                        .items_center()
                        .children(|ui| {
                            ui.icon(item.glyph).size(17).text_color(color(
                                if delete || item.disabled { ink } else { BLUE },
                            ));
                            ui.text(&item.label)
                                .text_color(color(ink))
                                .w_fill()
                                .truncate();
                            ui.text(&item.key).text_size(12.5).muted();
                        });
                });
            });
    }
}

pub(in crate::ui) struct Surface {
    context: Context,
    target: Offscreen,
    scale: f32,
}

pub(in crate::ui) trait Present: App + Sized {
    fn render_frame(&mut self, ctx: &mut Context, buffer: &mut Offscreen) {
        ctx.frame(buffer, self);
    }
}
impl Present for MenuRow {}
impl Present for Ui {
    fn render_frame(&mut self, ctx: &mut Context, buffer: &mut Offscreen) {
        let state = &mut self.widgets;
        let input = &mut ctx.input;
        input.pointer = state.pointer;
        input.down = state.down;
        input.pressed = std::mem::take(&mut state.pressed);
        input.released = std::mem::take(&mut state.released);
        input.cancel = std::mem::take(&mut state.canceled);
        input.scroll = std::mem::take(&mut state.wheel);
        if let Some(c) = state.digit.take() {
            input.text.push(c);
        }
        if let Some(k) = state.key.take() {
            input.push_key(k);
        }
        let output = ctx.frame(buffer, self);
        self.widgets.repaint_after = if output.repaint {
            Some(16)
        } else {
            output.wake.map(|t| {
                t.saturating_duration_since(std::time::Instant::now())
                    .as_millis()
                    .clamp(16, u32::MAX as u128) as u32
            })
        };
    }
}

impl Surface {
    // CPUI exposes thumb hit testing, but only drags the thumb. Let the
    // host retain page-up/page-down clicks elsewhere on the track.
    pub(in crate::ui) fn on_thumb(&mut self, x: i32, y: i32) -> bool {
        let previous = self.context.input.pointer.replace((x as f32, y as f32));
        let hit = self.context.pointer_grabbed();
        self.context.input.pointer = previous;
        hit
    }

    #[cfg(test)]
    pub(in crate::ui) fn sample(&self, area: [i32; 4]) -> Vec<u32> {
        let [x, y, w, h] = area.map(|n| (n as f32 * self.scale).round() as usize);
        let frame = self.target.snapshot();
        frame
            .pixels
            .chunks_exact(frame.width as usize)
            .skip(y)
            .take(h)
            .flat_map(|line| line.iter().skip(x).take(w).copied())
            .collect()
    }

    fn buffer(width: i32, height: i32, scale: f32) -> Result<Offscreen, cpui::Error> {
        let mut fonts = FontSet::default();
        fonts.cjk_language = Some("zh-CN".into());
        // Offscreen truncates fractional physical dimensions. Round into the
        // interior of the requested pixel at fractional monitor scales.
        let logical = |px: i32| (px as f32 + 0.25) / scale;
        Ok(Offscreen::with_fonts(logical(width), logical(height), scale, &fonts)?.with_threads(1))
    }

    pub(in crate::ui) fn present(
        slot: &mut Option<Box<Self>>,
        dc: HDC,
        rect: RECT,
        scale: f32,
        app: &mut impl Present,
    ) -> bool {
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        if w <= 0 || h <= 0 || scale <= 0. {
            return false;
        }
        if slot.as_ref().is_none_or(|s| {
            let image = s.target.snapshot();
            s.scale != scale || image.width != w as u32 || image.height != h as u32
        }) {
            let Ok(target) = Self::buffer(w, h, scale) else {
                return false;
            };
            if let Some(s) = slot {
                s.target = target;
                s.scale = scale;
            } else {
                let mut theme = Theme::light().with_accent(cpui::Color::hex(super::BLUE));
                theme.foreground = cpui::Color::hex(super::INK);
                theme.muted_foreground = cpui::Color::hex(super::SUB);
                theme.border = cpui::Color::hex(super::LINE);
                theme.background = cpui::Color::hex(super::WHITE);
                theme.muted = cpui::Color::hex(super::TINT);
                theme.motion = 0.;
                *slot = Some(Box::new(Self {
                    context: Context::new(theme),
                    target,
                    scale,
                }));
            }
        }
        let Some(s) = slot else { return false };
        app.render_frame(&mut s.context, &mut s.target);
        let image = s.target.snapshot();
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: image.width as i32,
                biHeight: -(image.height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        // The borrowed snapshot is top-down AARRGGBB. GDI reads its BGRX
        // bytes synchronously and honors the DC's child control clipping.
        unsafe {
            SetDIBitsToDevice(
                dc,
                rect.left,
                rect.top,
                image.width,
                image.height,
                0,
                0,
                0,
                image.height,
                image.pixels.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
            ) != 0
        }
    }
}

impl Ui {
    pub(in crate::ui) fn draw(&mut self, dc: HDC, width: i32, height: i32) -> bool {
        let mut scale = dpi() as f32 / 96.;
        if self.preferences.is_some() {
            scale *= self.layout.frame.scale(self.layout.width);
        }
        let rect = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        let mut surface = self.surface.take();
        let drawn = Surface::present(&mut surface, dc, rect, scale, self);
        self.surface = surface;
        drawn
    }

    pub(in crate::ui) fn draw_menu(&mut self, draw: &DRAWITEMSTRUCT) -> bool {
        let Some(item) = self
            .menu_items
            .iter()
            .find(|row| row.id as u32 == draw.itemID)
        else {
            return false;
        };
        let r = draw.rcItem;
        let mut row = MenuRow {
            bar: if item.id == crate::ui::results::BAR_ID {
                self.toolbar.buttons.clone()
            } else {
                Vec::new()
            },
            column: self.toolbar.index,
            item: item.clone(),
            selected: !item.disabled && draw.itemState & ODS_SELECTED != 0,
        };
        Surface::present(
            &mut self.menu_surface,
            draw.hDC,
            r,
            dpi() as f32 / 96.,
            &mut row,
        )
    }
}
