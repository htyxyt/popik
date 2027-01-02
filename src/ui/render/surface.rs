//! CPUI owns layout, text and the CPU pixel buffer. The Win32 host keeps the
//! edit controls, menu loop and picker ownership on its existing UI thread.
use super::Ui;
use crate::ui::{dpi, results::MenuItem};
use cpui::{App, Context, FontSet, Frame, Offscreen, Rect, Theme};
use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*};

// Messages travel to CPUI before a frame. Run actions after EndPaint, outside
// the UI borrow: a native file picker or menu can run a nested message loop.
#[derive(Default)]
pub(in crate::ui) struct Interaction {
    pub(in crate::ui) rows: super::search_view::VisibleRows,
    pub pressed_hit: Option<crate::search::Hit>,
    pub right_hit: Option<crate::search::Hit>,
    pub pointer: Option<(f32, f32)>,
    pub down: bool,
    pub pressed: bool,
    pub released: bool,
    pub canceled: bool,
    pub double: bool,
    pub key: Option<cpui::Key>,
    pub navigating: bool,
    pub focused_row: Option<usize>,
    pub backward: bool,
    pub digit: Option<char>,
    pub schedule_edit: Option<usize>,
    pub focus_language: bool,
    pub dragging: bool,
    pub focus_control: Option<(usize, bool)>,
    pub clear_focus: bool,
    pub select_open: Option<cpui::Id>,
    pub previous_select: Option<cpui::Id>,
    pub reveal_match: bool,
    pub scan_hover: Option<usize>,
    wheel: f32,
    wheel_at: Option<std::time::Instant>,
    precise: bool,
    pub action: Option<super::Target>,
    pub cursor: cpui::CursorIcon,
    pub repaint_after: Option<u32>,
    track: Option<(Rect, cpui::ScrollMetrics)>,
    pub scroll_drag: bool,
    pub offset: Option<usize>,
}

impl Interaction {
    pub(super) fn list_track(&mut self, ui: &mut cpui::Ui<'_>, list: &cpui::Response) {
        self.track = ui
            .scroll_viewport(list)
            .zip(ui.scroll_metrics(list))
            .filter(|(_, metrics)| metrics.max_offset() > 0.);
    }

    // CPUI exposes the viewport and metrics, but not its widest bar's
    // 10px width and the 2px insets. Only keep that one hit allowance here.
    pub(in crate::ui) fn track_at(&self, x: f32, y: f32) -> Option<bool> {
        let (area, metrics) = self.track?;
        if self.select_open.is_some() || !area.contains(x, y) || x < area.right() - 14. {
            return None;
        }
        let center = (metrics.offset + metrics.viewport / 2.) / metrics.extent;
        Some(y < area.y + area.h * center)
    }

    pub(in crate::ui) fn feed_pointer(&mut self, input: &mut cpui::Input) {
        input.pointer = self.pointer;
        input.down = self.down;
        input.pressed = std::mem::take(&mut self.pressed);
        input.released = std::mem::take(&mut self.released);
        input.cancel = std::mem::take(&mut self.canceled);
        input.scroll = std::mem::take(&mut self.wheel);
        input.scroll_at = self.wheel_at.take();
        input.scroll_notches = !std::mem::take(&mut self.precise)
            && input.scroll != 0.
            && self.select_open.is_none()
            && !self.dragging
            && !self.down;
    }

    pub(in crate::ui) fn after_frame(&mut self, output: cpui::FrameOutput) {
        if output.cursor != cpui::CursorIcon::Default {
            self.cursor = output.cursor;
        }
        self.repaint_after = if output.repaint {
            Some(16)
        } else {
            output.wake.map(|t| {
                t.saturating_duration_since(std::time::Instant::now())
                    .as_millis()
                    .clamp(16, u32::MAX as u128) as u32
            })
        };
    }

    pub(in crate::ui) fn queue_wheel(&mut self, delta: i32) {
        self.wheel_at.get_or_insert_with(std::time::Instant::now);
        self.wheel -= delta as f32;
        // Several precision deltas can add up to a notch before WM_PAINT.
        self.precise |= delta % 120 != 0;
    }

    pub(in crate::ui) fn end_navigation(&mut self) {
        if std::mem::take(&mut self.navigating) {
            self.clear_focus = true;
        }
    }
}

impl App for Ui {
    fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
        let mut input = std::mem::take(&mut self.widgets);
        input.cursor = cpui::CursorIcon::Default;
        input.scan_hover = None;
        input.track = None;
        input.focused_row = None;
        if input.navigating {
            // Tab may settle in a second pass, after focus left a time field.
            input.schedule_edit = None;
        }
        if std::mem::take(&mut input.clear_focus) {
            ui.clear_focus();
        }
        if let Some(d) = &self.preferences {
            ui.key("preferences", |ui| {
                ui.with_theme(super::settings_style::theme(ui.theme()), |ui| {
                    super::options::settings(ui, self, d, &mut input)
                })
            });
        } else {
            ui.key("search", |ui| {
                super::search_view::search(ui, self, &mut input)
            });
        }
        // Keep row shortcuts aligned with the control CPUI actually focused.
        if input.navigating
            && let Some(d) = &mut self.preferences
            && let Some(i) = input.focused_row.or(input.schedule_edit)
            && i < d.count()
            && d.focus != i
        {
            d.focus = i;
            ui.request_repaint();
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

    fn paint(&mut self, tag: u32, frame: &mut Frame<'_>, rect: Rect) {
        if tag == 0 {
            super::options::logo(frame, rect);
        } else {
            super::options::window::preview(frame, rect, tag);
        }
    }
}

pub(in crate::ui) fn menu_row(
    ui: &mut cpui::Ui<'_>,
    row: &crate::ui::popup::Row,
    bar: &[MenuItem],
    column: usize,
    selected: bool,
) {
    use super::{BLUE, INK, LINE, SOFT, WHITE, color};
    if !bar.is_empty() {
        ui.column()
            .w_fill()
            .h_fill()
            .gap(0)
            .bg(color(WHITE))
            .children(|ui| {
                ui.row().w_fill().h_fill().gap(0).py(5).children(|ui| {
                    for (i, b) in bar.iter().enumerate() {
                        let on = selected && column == i && !b.disabled;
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
    let item = &row.item;
    let gap = row.gap;
    let delete = item.id == crate::ui::actions::DELETE;
    let ink = if item.disabled {
        0xaab4c6
    } else if delete {
        0xb52d44
    } else if selected {
        BLUE
    } else {
        INK
    };
    let bg = if !selected {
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
                        if !row.bitmap.is_null() || row.owner_data.is_some() {
                            ui.row().w(17).h(17).children(|_| {});
                        } else {
                            ui.icon(item.glyph).size(17).text_color(color(
                                if delete || item.disabled { ink } else { BLUE },
                            ));
                        }
                        ui.text(&item.label)
                            .text_color(color(ink))
                            .w_fill()
                            .truncate();
                        if let Some(mut checked) = row.toggle {
                            // The popup tracks the complete row, including the indicator.
                            ui.switch(&mut checked, "")
                                .aria_label(&item.label)
                                .tab_stop(false)
                                .response();
                        } else if !item.key.is_empty() {
                            ui.text(&item.key).text_size(12.5).muted();
                        }
                        if !row.sub.is_null() {
                            ui.icon(cpui::IconName::ChevronRight)
                                .size(15)
                                .text_color(color(if selected { BLUE } else { super::SUB }));
                        }
                    });
            });
        });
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
impl Present for Ui {
    fn render_frame(&mut self, ctx: &mut Context, buffer: &mut Offscreen) {
        let state = &mut self.widgets;
        let input = &mut ctx.input;
        input.shift = std::mem::take(&mut state.backward);
        state.feed_pointer(input);
        if let Some(c) = state.digit.take() {
            input.text.push(c);
        }
        if let Some(k) = state.key.take() {
            input.push_key(k);
        }
        let output = ctx.frame(buffer, self);
        self.widgets.after_frame(output);
    }
}

impl Surface {
    // Ask the last completed layout. Keep the actual input for the next frame
    // even when movement within the same widget needs no paint.
    pub(in crate::ui) fn pointer_moved(&mut self, pointer: Option<(f32, f32)>) -> bool {
        let old = std::mem::replace(&mut self.context.input.pointer, pointer);
        let moved = self.context.pointer_moved();
        self.context.input.pointer = old;
        moved
    }

    // The completed layout includes nested controls and their clipping.
    pub(in crate::ui) fn header_control(&self, x: f32, y: f32) -> bool {
        self.context.title_bar_widget_at(x, y)
    }

    // CPUI exposes thumb hit testing, but only drags the thumb. Let the
    // host retain page-up/page-down clicks elsewhere on the track.
    pub(in crate::ui) fn on_thumb(&mut self, x: i32, y: i32) -> bool {
        let previous = self.context.input.pointer.replace((x as f32, y as f32));
        let hit = self.context.pointer_grabbed();
        self.context.input.pointer = previous;
        hit
    }

    #[cfg(test)]
    pub(in crate::ui) fn accessible_focus(&self) -> Option<String> {
        let tree = self.context.accessibility();
        tree.nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .and_then(|(_, n)| n.label())
            .map(str::to_owned)
    }

    #[cfg(test)]
    pub(in crate::ui) fn frame_time(&mut self, time: Option<std::time::Instant>) {
        self.context.input.time = time;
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
                theme.motion_effects = cpui::MotionEffects {
                    scroll: true,
                    reorder: false,
                    popup: false,
                    feedback: false,
                };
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
}
