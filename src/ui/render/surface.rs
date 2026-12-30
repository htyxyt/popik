//! CPUI owns layout, text and the CPU pixel buffer. The Win32 host keeps the
//! edit controls, menu loop and picker ownership on its existing UI thread.
use super::{HEAD, OPTIONS_W, Painter, Ui};
use crate::ui::{dpi, results::MenuItem};
use cpui::{App, Context, FontSet, FontSpec, FontStack, Frame, Offscreen, Rect, Sizing, Theme};
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::Gdi::*,
    UI::{
        Controls::{DRAWITEMSTRUCT, ODS_SELECTED},
        WindowsAndMessaging::{DI_NORMAL, DrawIconEx},
    },
};

const HEADER: u32 = 0;
const RESULTS: u32 = 1;
const SETTINGS: u32 = 2;

impl App for Ui {
    fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
        let fill = Sizing::FILL;
        if self.preferences.is_some() {
            ui.custom_area(SETTINGS, fill, fill).opaque();
        } else {
            ui.column().w_fill().h_fill().gap(0).children(|ui| {
                ui.custom_area(HEADER, fill, HEAD).opaque();
                if self.layout.rows != 0 {
                    ui.custom_area(RESULTS, fill, fill).opaque();
                }
            });
        }
    }

    fn paint(&mut self, tag: u32, frame: &mut Frame<'_>, rect: Rect) {
        let mut p = Painter::new(frame, rect);
        match tag {
            HEADER => p.header(self),
            RESULTS => p.results(self),
            SETTINGS => {
                if let Some(draft) = &self.preferences {
                    p.options(self, draft);
                }
            }
            _ => unreachable!(),
        }
    }
}

struct MenuRow {
    item: MenuItem,
    selected: bool,
    width: i32,
    height: i32,
}

impl App for MenuRow {
    fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
        ui.custom_area(0, Sizing::FILL, Sizing::FILL).opaque();
    }
    fn paint(&mut self, _: u32, frame: &mut Frame<'_>, rect: Rect) {
        Painter::new(frame, rect).menu_row(&self.item, self.selected, self.width, self.height);
    }
}

pub(in crate::ui) struct Surface {
    context: Context,
    target: Offscreen,
    scale: f32,
}

impl Surface {
    fn new(width: i32, height: i32, scale: f32) -> Result<Box<Self>, cpui::Error> {
        let mut fonts = FontSet::default();
        fonts.cjk_language = Some("zh-CN".into());
        let system = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default())
            .join("Fonts");
        fonts.add(FontStack::proportional(vec![FontSpec::Path(
            system.join("segmdl2.ttf"),
        )]));
        // Offscreen truncates fractional physical dimensions. Round into the
        // interior of the requested pixel at fractional monitor scales.
        let logical = |px: i32| (px as f32 + 0.25) / scale;
        let target =
            Offscreen::with_fonts(logical(width), logical(height), scale, &fonts)?.with_threads(1);
        Ok(Box::new(Self {
            context: Context::new(Theme::light()),
            target,
            scale,
        }))
    }

    fn present(
        slot: &mut Option<Box<Self>>,
        dc: HDC,
        rect: RECT,
        scale: f32,
        app: &mut impl App,
    ) -> bool {
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        if w <= 0 || h <= 0 || scale <= 0. {
            return false;
        }
        if slot.as_ref().is_none_or(|s| {
            let image = s.target.snapshot();
            s.scale != scale || image.width != w as u32 || image.height != h as u32
        }) {
            *slot = Self::new(w, h, scale).ok();
        }
        let Some(s) = slot else { return false };
        s.context.frame(&mut s.target, app);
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
            scale *= self.layout.width as f32 / OPTIONS_W as f32;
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
        if drawn && self.preferences.is_some() {
            let px = |n: f32| (n * scale).round() as i32;
            // The program icon belongs to the host window.
            unsafe {
                DrawIconEx(
                    dc,
                    px(21.),
                    px(20.),
                    self.icon,
                    px(34.),
                    px(34.),
                    0,
                    std::ptr::null_mut(),
                    DI_NORMAL,
                );
            }
        }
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
            item: item.clone(),
            selected: !item.disabled && draw.itemState & ODS_SELECTED != 0,
            width: crate::ui::dip(r.right - r.left),
            height: crate::ui::dip(r.bottom - r.top),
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
