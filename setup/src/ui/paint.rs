use super::*;
use windows::{core::Interface, Win32::System::Com::IStream};
use windows_sys::Win32::Graphics::GdiPlus::*;
pub struct Canvas {
    pub g: *mut GpGraphics,
    pub dc: HDC,
    bm: HBITMAP,
    old: HGDIOBJ,
    format: *mut GpStringFormat,
    fonts: std::collections::HashMap<(u8, i32), *mut GpFont>,
}
impl Canvas {
    pub unsafe fn new(target: HDC, w: i32, h: i32, scale: f32) -> Self {
        let dc = CreateCompatibleDC(target);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        let bm = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let bm = if bm.is_null() {
            CreateCompatibleBitmap(target, w, h)
        } else {
            bm
        };
        let old = SelectObject(dc, bm);
        let mut g = null_mut();
        GdipCreateFromHDC(dc, &mut g);
        GdipSetSmoothingMode(g, 4);
        GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHighQuality);
        GdipSetTextRenderingHint(g, TextRenderingHintClearTypeGridFit);
        GdipScaleWorldTransform(g, scale, scale, 0);
        let mut format = null_mut();
        GdipCreateStringFormat(4096, 0, &mut format);
        GdipSetStringFormatLineAlign(format, 1);
        GdipSetStringFormatTrimming(format, 3);
        Self {
            g,
            dc,
            bm,
            old,
            format,
            fonts: Default::default(),
        }
    }
    pub fn rect(&self, (x, y, w, h): R, rad: i32, color: u32) {
        unsafe {
            if w <= 0 || h <= 0 {
                return;
            }
            let mut b = null_mut();
            GdipCreateSolidFill(color, &mut b);
            let d = (rad * 2).min(w.min(h));
            if d <= 0 {
                GdipFillRectangleI(self.g, b.cast(), x, y, w, h);
            } else if d == w && d == h {
                GdipFillEllipseI(self.g, b.cast(), x, y, w, h);
            } else {
                let mut p = null_mut();
                GdipCreatePath(0, &mut p);
                for (a, e, t) in [
                    (x, y, 180.),
                    (x + w - d, y, 270.),
                    (x + w - d, y + h - d, 0.),
                    (x, y + h - d, 90.),
                ] {
                    GdipAddPathArcI(p, a, e, d, d, t, 90.);
                }
                GdipClosePathFigure(p);
                GdipFillPath(self.g, b.cast(), p);
                GdipDeletePath(p);
            }
            GdipDeleteBrush(b.cast());
        }
    }
    pub fn poly(&self, v: &[(i32, i32)], color: u32) {
        unsafe {
            let mut b = null_mut();
            GdipCreateSolidFill(color, &mut b);
            let pts: Vec<_> = v.iter().map(|(x, y)| Point { X: *x, Y: *y }).collect();
            GdipFillPolygonI(self.g, b.cast(), pts.as_ptr(), pts.len() as i32, 0);
            GdipDeleteBrush(b.cast());
        }
    }
    pub fn text(&mut self, s: &str, r: R, size: i32, color: u32, style: u8, center: bool) {
        self.aligned_text(s, r, size, color, style, center as i32);
    }
    pub fn aligned_text(
        &mut self,
        s: &str,
        (x, y, w, h): R,
        size: i32,
        color: u32,
        style: u8,
        align: i32,
    ) {
        unsafe {
            if w < 3 || h < 3 || s.is_empty() {
                return;
            }
            let font = *self.fonts.entry((style, size)).or_insert_with(|| {
                let mut fam = null_mut();
                let mut f = null_mut();
                let name = match style {
                    1 => "Segoe UI Semibold",
                    2 => "Segoe Fluent Icons",
                    4 => "Segoe UI Emoji",
                    3 => "Segoe UI Bold",
                    _ => "Segoe UI",
                };
                if GdipCreateFontFamilyFromName(wide(name).as_ptr(), null_mut(), &mut fam) != 0 {
                    GdipCreateFontFamilyFromName(
                        wide(if style == 2 {
                            "Segoe MDL2 Assets"
                        } else {
                            "Segoe UI"
                        })
                        .as_ptr(),
                        null_mut(),
                        &mut fam,
                    );
                }
                GdipCreateFont(fam, size as f32, if style == 3 { 1 } else { 0 }, 2, &mut f);
                GdipDeleteFontFamily(fam);
                f
            });
            let mut b = null_mut();
            GdipCreateSolidFill(color, &mut b);
            GdipSetStringFormatTrimming(
                self.format,
                if s.contains('\\') {
                    StringTrimmingEllipsisPath
                } else {
                    StringTrimmingEllipsisCharacter
                },
            );
            GdipSetStringFormatAlign(self.format, align);
            let r = RectF {
                X: x as f32,
                Y: y as f32,
                Width: w as f32,
                Height: h as f32,
            };
            GdipDrawString(
                self.g,
                wide(s).as_ptr(),
                -1,
                font,
                &r,
                self.format,
                b.cast(),
            );
            GdipDeleteBrush(b.cast());
        }
    }
    #[cfg(test)]
    pub unsafe fn save(&self, path: &str) {
        GdipFlush(self.g, 1);
        let mut b = null_mut();
        GdipCreateBitmapFromHBITMAP(self.bm, null_mut(), &mut b);
        let png = windows_sys::core::GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
        GdipSaveImageToFile(b.cast(), wide(path).as_ptr(), &png, null());
        GdipDisposeImage(b.cast());
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            for f in self.fonts.values() {
                GdipDeleteFont(*f);
            }
            GdipDeleteStringFormat(self.format);
            GdipDeleteGraphics(self.g);
            SelectObject(self.dc, self.old);
            DeleteObject(self.bm);
            DeleteDC(self.dc);
        }
    }
}
fn wordmark(c: &Canvas, mid: i32, top: i32, w: i32) {
    let shapes: &[&[(i32, i32)]] = &[
        &[(14, 0), (30, 0), (20, 38), (61, 38), (53, 51), (0, 51)],
        &[
            (48, 1),
            (51, 11),
            (61, 14),
            (51, 17),
            (48, 27),
            (45, 17),
            (35, 14),
            (45, 11),
        ],
        &[(70, 0), (86, 0), (86, 51), (70, 51)],
        &[
            (99, 0),
            (154, 0),
            (163, 9),
            (163, 27),
            (155, 35),
            (147, 35),
            (165, 51),
            (143, 51),
            (126, 35),
            (115, 35),
            (115, 51),
            (99, 51),
            (99, 23),
            (144, 23),
            (147, 20),
            (147, 15),
            (144, 12),
            (99, 12),
        ],
        &[
            (169, 51),
            (198, 0),
            (218, 0),
            (247, 51),
            (229, 51),
            (223, 40),
            (196, 40),
            (203, 28),
            (216, 28),
            (208, 13),
            (187, 51),
        ],
    ];
    for shape in shapes {
        let p = shape
            .iter()
            .map(|(x, y)| (mid - w / 2 + (x * w + 123) / 247, top + (y * w + 123) / 247))
            .collect::<Vec<_>>();
        c.poly(&p, PAPER);
    }
}

pub unsafe fn hero(c: &mut Canvas) {
    c.rect((0, 0, SIDE, H), 0, 0xff07070d);
    let mut state = 0;
    GdipSaveGraphics(c.g, &mut state);
    GdipSetClipRectI(c.g, 0, 0, SIDE, H, 1);
    let bytes = include_bytes!("../../../assets/portrait-v2.png");
    let raw = windows_sys::Win32::UI::Shell::SHCreateMemStream(bytes.as_ptr(), bytes.len() as u32);
    if !raw.is_null() {
        let stream = IStream::from_raw(raw);
        let mut img = null_mut();
        if GdipLoadImageFromStream(stream.as_raw(), &mut img) == 0 {
            GdipDrawImageRectI(c.g, img, -28, 105, H - 105, H - 105);
            GdipDisposeImage(img);
        }
    }
    // A continuous twilight gradient across the illustration and the logo.
    let mut b = null_mut();
    let x = Point { X: 0, Y: 0 };
    let y = Point { X: 0, Y: 250 };
    let colors = [0xff1d1531, 0xff100c1e, 0x980c0917, 0x000f0a1c, 0x000f0a1c];
    let stops = [0., 0.42, 0.55, 0.84, 1.];
    if GdipCreateLineBrushI(&x, &y, colors[0], colors[4], WrapModeTileFlipY, &mut b) == 0 {
        GdipSetLinePresetBlend(b, colors.as_ptr(), stops.as_ptr(), 5);
        GdipFillRectangleI(c.g, b.cast(), 0, 0, SIDE, 225);
        GdipDeleteBrush(b.cast());
    }
    for i in 0..53 {
        let x = (i * 89 + 13) % SIDE;
        let y = (i * i * 73 + 17) % 228;
        if y > 28 && y < 99 && (40..SIDE - 40).contains(&x) {
            continue;
        }
        c.rect((x, y, 1, 1), 0, 0x90e3d6ff);
    }
    for (x, y, r) in [
        (31, 83, 4),
        (218, 24, 3),
        (SIDE - 40, 119, 6),
        (72, 127, 3),
        (33, 187, 5),
        (SIDE - 23, 213, 3),
    ] {
        c.poly(
            &[
                (x, y - r),
                (x + 1, y - 1),
                (x + r, y),
                (x + 1, y + 1),
                (x, y + r),
                (x - 1, y + 1),
                (x - r, y),
                (x - 1, y - 1),
            ],
            0xffe6d9fc,
        );
    }
    wordmark(c, SIDE / 2, 44, 174);
    GdipRestoreGraphics(c.g, state);
    GdipFlush(c.g, 1);
}
