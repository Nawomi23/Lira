//! Only pay for a color-capable text renderer when a title needs it.
use super::paint::{Canvas, R};
use windows::{
    core::{w, Result},
    Win32::{
        Foundation::RECT,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::HDC,
        },
    },
};
use windows_sys::Win32::Graphics::GdiPlus::GdipFlush;

struct Renderer {
    target: ID2D1DCRenderTarget,
    format: IDWriteTextFormat,
}
thread_local! {
    static TITLES:std::cell::RefCell<Option<Renderer>>=const{std::cell::RefCell::new(None)};
}
fn color(rgb: u32) -> D2D1_COLOR_F {
    let f = |shift: u32| ((rgb >> shift) & 255) as f32 / 255.;
    D2D1_COLOR_F {
        r: f(16),
        g: f(8),
        b: f(0),
        a: 1.,
    }
}
impl Renderer {
    unsafe fn new() -> Result<Self> {
        let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let target = d2d.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_IGNORE,
            },
            dpiX: 96.,
            dpiY: 96.,
            ..Default::default()
        })?;
        let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let format = write.CreateTextFormat(
            w!("Segoe UI"),
            None,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            13.,
            w!("ru-RU"),
        )?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        let ellipsis = write.CreateEllipsisTrimmingSign(&format)?;
        format.SetTrimming(
            &DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                ..Default::default()
            },
            &ellipsis,
        )?;
        Ok(Self { target, format })
    }
    unsafe fn draw(
        &self,
        c: &Canvas,
        title: &str,
        (x, y, width, height): R,
        fg: u32,
        bg: u32,
    ) -> Result<()> {
        let px = |n: i32| (n as f32 * c.scale).round() as i32;
        let bounds = RECT {
            left: px(x),
            top: px(y),
            right: px(x + width),
            bottom: px(y + height),
        };
        let area = D2D_RECT_F {
            left: 0.,
            top: 0.,
            right: width as f32,
            bottom: height as f32,
        };
        let brush = self
            .target
            .CreateSolidColorBrush(&color(c.look.resolve(fg)), None)?;
        let text: Vec<_> = title.encode_utf16().collect();
        GdipFlush(c.g, 1);
        self.target.SetDpi(96. * c.scale, 96. * c.scale);
        self.target.BindDC(HDC(c.dc), &bounds)?;
        self.target.BeginDraw();
        self.target.Clear(Some(&color(c.look.resolve(bg))));
        self.target.DrawText(
            &text,
            &self.format,
            &area,
            &brush,
            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT | D2D1_DRAW_TEXT_OPTIONS_CLIP,
            DWRITE_MEASURING_MODE_NATURAL,
        );
        self.target.EndDraw(None, None)
    }
}
impl Canvas {
    pub fn tab_title(&mut self, s: &str, r: R, fg: u32, bg: u32) {
        if r.2 < 3 {
            return;
        }
        let emoji = s
            .chars()
            .any(|ch| matches!(ch as u32,0x1f000..=0x1faff|0x2300..=0x27ff|0xfe0f));
        if emoji
            && TITLES.with_borrow_mut(|slot| unsafe {
                if slot.is_none() {
                    *slot = Renderer::new().ok();
                }
                let ok = slot
                    .as_ref()
                    .is_some_and(|renderer| renderer.draw(self, s, r, fg, bg).is_ok());
                if !ok {
                    *slot = None;
                }
                ok
            })
        {
            return;
        }
        self.text(s, r, 13, fg, if emoji { 4 } else { 0 }, false);
    }
}
