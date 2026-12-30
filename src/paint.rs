use super::{wide, Action};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Graphics::{Gdi::*, GdiPlus::*};
pub type R = (i32, i32, i32, i32);
pub const WHITE: u32 = 0xffd3d9e3;
pub const DIM: u32 = 0xffbdbfc4;
pub const ACC: u32 = 0xff7aa0ff;
pub const CARD: u32 = BAR;
pub const BG: u32 = BAR;
pub const BAR: u32 = 0xff333333;
pub const COLORS: [u32; 8] = [
    0xffd3d9e3, 0xff76baff, 0xff65d7b4, 0xffffb16e, 0xffff8493, 0xffff99dd, 0xffeddb74, 0xffaeb7cd,
];
pub const GLYPH: [u32; 40] = [
    0xe709, 0xe804, 0xe8a5, 0xe804, 0xe7be, 0xe9d2, 0xe7c1, 0xe7fc, 0xe716, 0xeb51, 0xe76e, 0xe7c2,
    0xe825, 0xe72e, 0xe734, 0xe821, 0xe945, 0xe9d5, 0xe90f, 0xe81e, 0x2708, 0x1f6b2, 0x1f4dd,
    0x1f697, 0x1f393, 0x1f4ca, 0x1f374, 0x1f3ae, 0x1f381, 0x2764, 0x1f60a, 0x1f388, 0x26f5,
    0x1f6cd, 0x2b50, 0x1f4bc, 0x2694, 0x1f4cb, 0x1f527, 0x1f4da,
];
pub fn inside((x, y, w, h): R, a: i32, b: i32) -> bool {
    a >= x && a < x + w && b >= y && b < y + h
}
thread_local! {static SCENE:std::cell::RefCell<Option<(R,f32,Canvas)>>=const{std::cell::RefCell::new(None)};}
type BackgroundRequest = (R, i32, i32, f32, String);
type BackgroundJob = std::thread::JoinHandle<Option<Vec<u8>>>;
thread_local! {
    pub static ASYNC_SCENE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static JOB: std::cell::RefCell<Option<BackgroundJob>> = const { std::cell::RefCell::new(None) };
    static REQUEST: std::cell::RefCell<Option<BackgroundRequest>> = const { std::cell::RefCell::new(None) };
    // At most one job. Its result belongs exclusively to the cache that started it.
    static PENDING: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}
pub fn free_scene() {
    REQUEST.take();
    PENDING.set(None);
    SCENE.take();
}
unsafe fn queue_photo(area: R, pw: i32, ph: i32, scale: f32, path: String) -> bool {
    let len = pw as i64 * ph as i64 * 4;
    if !(1..=192 * 1024 * 1024).contains(&len) {
        return false;
    }
    if !JOB.with_borrow(Option::is_some) {
        REQUEST.set(Some((area, pw, ph, scale, path)));
    }
    true
}
pub unsafe fn run_photo() {
    let Some((area, pw, ph, scale, path)) = REQUEST.take() else {
        return;
    };
    let len = pw as usize * ph as usize * 4;
    let hwnd = super::MAIN.get() as usize;
    let job = std::thread::Builder::new()
        .name("lira-wallpaper".into())
        .spawn(move || {
            let pixels = {
                let dc = GetDC(null_mut());
                let c = Canvas::new(dc, pw, ph, scale, Action::None);
                ReleaseDC(null_mut(), dc);
                if c.bits.is_null() || c.g.is_null() {
                    None
                } else {
                    if !super::start::show_photo(&c, area, &path) {
                        super::start::ribbons(&c, area);
                    }
                    GdipFlush(c.g, 1);
                    GdiFlush();
                    Some(std::slice::from_raw_parts(c.bits, len).to_vec())
                }
            };
            windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                hwnd as _,
                super::SCENE_READY,
                0,
                0,
            );
            pixels
        });
    if let std::result::Result::Ok(job) = job {
        JOB.set(Some(job));
        PENDING.set(Some(len));
    } else {
        ASYNC_SCENE.set(false);
        free_scene();
        InvalidateRect(super::MAIN.get(), null(), 0);
    }
}
pub fn finish_background() -> bool {
    let Some(job) = JOB.take() else {
        return false;
    };
    let pixels = job.join().ok().flatten();
    if let Some(len) = PENDING.take() {
        if let Some(pixels) = pixels.filter(|b| b.len() == len) {
            SCENE.with_borrow(|cache| {
                if let Some((_, _, c)) = cache {
                    if !c.bits.is_null() {
                        unsafe {
                            GdiFlush();
                            std::ptr::copy_nonoverlapping(pixels.as_ptr(), c.bits, len);
                        }
                    }
                }
            });
        } else {
            ASYNC_SCENE.set(false);
            free_scene();
        }
    } else {
        // The window size, scale or wallpaper changed while decoding.
        free_scene();
    }
    true
}
pub struct Canvas {
    pub look: super::personalization::Palette,
    bits: *mut u8,
    dims: (i32, i32),
    pub scale: f32,
    pub g: *mut GpGraphics,
    pub dc: HDC,
    bm: HBITMAP,
    old: HGDIOBJ,
    format: *mut GpStringFormat,
    fonts: std::collections::HashMap<(u8, i32), *mut GpFont>,
    pub hits: Vec<(R, Action, String)>,
    pub hover: Action,
}
impl Canvas {
    pub unsafe fn new(target: HDC, w: i32, h: i32, scale: f32, hover: Action) -> Self {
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
            look: Default::default(),
            bits: bits.cast(),
            dims: (w, h),
            g,
            dc,
            bm,
            old,
            format,
            scale,
            fonts: Default::default(),
            hits: vec![],
            hover,
        }
    }
    pub(super) fn raster(&mut self) -> Option<(&mut [u8], usize)> {
        let (w, h) = self.dims;
        if self.bits.is_null() || w <= 0 || h <= 0 {
            return None;
        }
        let stride = (w as usize).checked_mul(4)?;
        let len = stride.checked_mul(h as usize)?;
        if len > isize::MAX as usize {
            return None;
        }
        // Canvas owns a top-down 32-bit DIB of these dimensions. Finish all
        // pending drawing before handing exclusive access to its pixel data.
        unsafe {
            GdipFlush(self.g, 1);
            GdiFlush();
            Some((std::slice::from_raw_parts_mut(self.bits, len), stride))
        }
    }
    pub fn hit(&mut self, r: R, a: Action, tip: &str) {
        self.hits.push((r, a, tip.into()));
    }
    pub fn rect(&self, (x, y, w, h): R, rad: i32, color: u32) {
        self.literal_rect((x, y, w, h), rad, self.look.resolve(color));
    }
    pub fn literal_rect(&self, (x, y, w, h): R, rad: i32, color: u32) {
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
        let color = self.look.resolve(color);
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
        let color = self.look.resolve(color);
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
    // Center ink bounds, not the font line box. Render the outline at the display DPI.
    pub fn symbol(
        &mut self,
        s: &str,
        family: &str,
        (x, y, w, h): R,
        diam: i32,
        color: u32,
    ) -> bool {
        unsafe {
            let mut font = null_mut();
            if GdipCreateFontFamilyFromName(wide(family).as_ptr(), null_mut(), &mut font) != 0 {
                return false;
            }
            let mut p = null_mut();
            GdipCreatePath(1, &mut p);
            let mut bounds = RectF::default();
            let ok = GdipAddPathString(
                p,
                wide(s).as_ptr(),
                -1,
                font,
                0,
                96.,
                &RectF::default(),
                null(),
            ) == 0
                && GdipGetPathWorldBounds(p, &mut bounds, null(), null()) == 0
                && bounds.Width > 0.
                && bounds.Height > 0.;
            if ok {
                let k = diam as f32 / bounds.Width.max(bounds.Height);
                let mut m = null_mut();
                GdipCreateMatrix2(
                    k,
                    0.,
                    0.,
                    k,
                    x as f32 + w as f32 * 0.5 - k * (bounds.X + bounds.Width * 0.5),
                    y as f32 + h as f32 * 0.5 - k * (bounds.Y + bounds.Height * 0.5),
                    &mut m,
                );
                GdipTransformPath(p, m);
                let mut b = null_mut();
                GdipCreateSolidFill(self.look.resolve(color), &mut b);
                GdipFillPath(self.g, b.cast(), p);
                GdipDeleteBrush(b.cast());
                GdipDeleteMatrix(m);
            }
            GdipDeletePath(p);
            GdipDeleteFontFamily(font);
            ok
        }
    }
    pub fn icon(&mut self, code: u32, r: R, size: i32, color: u32) {
        let s = char::from_u32(code).unwrap_or('?').to_string();
        let size = (size + if size >= 14 { 1 } else { 0 })
            .min(r.2.min(r.3) - 3)
            .max(7);
        if matches!(
            code,
            0xe721 | 0xe72a | 0xe72b | 0xe70d | 0xe710 | 0xe711 | 0xe8bb
        ) {
            let (x, y) = (r.0 as f32 + r.2 as f32 * 0.5, r.1 as f32 + r.3 as f32 * 0.5);
            let d = size as f32;
            let unit = d / 20.;
            unsafe {
                let mut pen = null_mut();
                GdipCreatePen1(
                    self.look.resolve(color),
                    (d * 0.096).clamp(1.25, 2.1),
                    UnitWorld,
                    &mut pen,
                );
                GdipSetPenLineCap197819(pen, LineCapRound, LineCapRound, DashCapRound);
                let line = |a: f32, b: f32, c: f32, e: f32| {
                    GdipDrawLine(
                        self.g,
                        pen,
                        x + a * unit,
                        y + b * unit,
                        x + c * unit,
                        y + e * unit,
                    );
                };
                match code {
                    0xe721 => {
                        GdipDrawEllipse(
                            self.g,
                            pen,
                            x - 9. * unit,
                            y - 9. * unit,
                            14. * unit,
                            14. * unit,
                        );
                        line(3., 3., 9., 9.);
                    }
                    0xe70d => {
                        line(-9., -4., 0., 5.);
                        line(0., 5., 9., -4.);
                    }
                    0xe710 => {
                        line(-8., 0., 8., 0.);
                        line(0., -8., 0., 8.);
                    }
                    0xe711 | 0xe8bb => {
                        line(-7., -7., 7., 7.);
                        line(7., -7., -7., 7.);
                    }
                    _ => {
                        let f = if code == 0xe72a { 1. } else { -1. };
                        line(-9. * f, 0., 9. * f, 0.);
                        line(f, -8., 9. * f, 0.);
                        line(f, 8., 9. * f, 0.);
                    }
                }
                GdipDeletePen(pen);
            }
            return;
        }
        let emoji = !(0xe000..0x10000).contains(&code);
        if emoji
            || (!self.symbol(&s, "Segoe Fluent Icons", r, size, color)
                && !self.symbol(&s, "Segoe MDL2 Assets", r, size, color))
        {
            self.text(&s, r, size, color, if emoji { 4 } else { 2 }, true);
        }
    }
    pub fn hover_ink(&self, a: Action, normal: u32) -> u32 {
        if self.hover != a {
            return normal;
        }
        match a {
            Action::Exit
            | Action::Remove(_)
            | Action::RemoveNote(_)
            | Action::DeleteExt(_)
            | Action::DeleteDial(_)
            | Action::DelSpace(_) => 0xffff939a,
            _ => 0xffffffff,
        }
    }
    pub fn button(&mut self, a: Action, r: R, code: u32, tip: &str, c: u32) {
        self.icon(
            code,
            r,
            if matches!(
                a,
                Action::Close(_) | Action::Mini | Action::Max | Action::Exit
            ) {
                12
            } else {
                16
            },
            self.hover_ink(a, c),
        );
        self.hit(r, a, tip);
    }
    pub fn workspace_icon(&mut self, icon: usize, x: i32, y: i32, color: u32) {
        if icon == 19 {
            let col = BAR;
            for dy in [4, 0, -4] {
                let v = y + dy;
                self.poly(&[(x - 8, v), (x, v - 4), (x + 8, v), (x, v + 5)], color);
                self.poly(&[(x - 6, v), (x, v - 3), (x + 6, v), (x, v + 3)], col);
            }
        } else if icon == 1 {
            for (u, v, r) in [(-5, 4, 3), (4, 4, 3), (2, -6, 2)] {
                self.rect((x + u - r, y + v - r, 2 * r, 2 * r), r, color);
                self.rect(
                    (x + u - r + 1, y + v - r + 1, 2 * r - 2, 2 * r - 2),
                    r - 1,
                    BAR,
                );
            }
            self.poly(
                &[
                    (x + 3, y + 3),
                    (x - 4, y - 2),
                    (x, y - 6),
                    (x + 1, y - 5),
                    (x - 2, y - 2),
                ],
                color,
            );
            self.rect((x - 2, y, 1, 6), 0, color);
        } else if icon == 5 {
            for (j, h) in [6, 15, 10].into_iter().enumerate() {
                self.rect((x - 8 + j as i32 * 6, y + 7 - h, 4, h), 1, color);
                self.rect((x - 7 + j as i32 * 6, y + 8 - h, 2, h - 2), 0, BAR);
            }
        } else {
            self.icon(GLYPH[icon], (x - 12, y - 13, 24, 26), 16, color);
        }
    }
    pub fn speed_dial_icon(&self, x: i32, y: i32, fg: u32, bg: u32) {
        for i in [0, 7] {
            for j in [0, 7] {
                self.rect((x + i, y + j, 5, 5), 1, fg);
                self.rect((x + i + 1, y + j + 1, 3, 3), 0, bg);
            }
        }
    }
    pub fn logo(&self, x: i32, y: i32, s: i32) {
        unsafe {
            let mut pixels = *include_bytes!(concat!(env!("OUT_DIR"), "/logo.bgra"));
            let mut bmp = null_mut();
            if GdipCreateBitmapFromScan0(128, 128, 512, 0x26200a, pixels.as_mut_ptr(), &mut bmp)
                == 0
            {
                GdipDrawImageRectI(self.g, bmp.cast(), x, y, s, s);
                GdipDisposeImage(bmp.cast());
            }
        }
    }
    pub unsafe fn save(&self, path: &str) {
        GdipFlush(self.g, 1);
        let mut b = null_mut();
        GdipCreateBitmapFromHBITMAP(self.bm, null_mut(), &mut b);
        let png = windows_sys::core::GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
        GdipSaveImageToFile(b.cast(), wide(path).as_ptr(), &png, null());
        GdipDisposeImage(b.cast());
    }
    pub fn scene(&self, r: R, mode: usize, photo: &str) {
        unsafe {
            let scale = self.scale;
            let px = |n: i32| (n as f32 * scale).round() as i32;
            let (x, y, w, h) = r;
            SCENE.with_borrow_mut(|cache| {
                if cache
                    .as_ref()
                    .is_none_or(|(size, d, _)| *size != r || *d != scale)
                {
                    PENDING.set(None);
                    REQUEST.take();
                    let bb = Canvas::new(self.dc, px(w + 2), px(h + 2), scale, Action::None);
                    let area = (0, 0, w + 1, h + 1);
                    match mode {
                        1 => bb.draw_scene(area),
                        2 => bb.rect(area, 0, 0xff191b22),
                        3 if ASYNC_SCENE.get()
                            && !bb.bits.is_null()
                            && queue_photo(area, px(w + 2), px(h + 2), scale, photo.to_owned()) =>
                        {
                            // During a resize, keep the old wallpaper on screen until the new one is ready.
                            if let Some(((_, _, old_w, old_h), old_scale, old)) = cache.as_ref() {
                                let old_px = |v: i32| ((v + 1) as f32 * old_scale).round() as i32;
                                StretchBlt(
                                    bb.dc,
                                    0,
                                    0,
                                    px(w + 1),
                                    px(h + 1),
                                    old.dc,
                                    0,
                                    0,
                                    old_px(*old_w),
                                    old_px(*old_h),
                                    SRCCOPY,
                                );
                            } else {
                                bb.rect(area, 0, 0xff191b22);
                            }
                        }
                        3 if super::start::show_photo(&bb, area, photo) => {}
                        _ => super::start::ribbons(&bb, area),
                    }
                    GdipFlush(bb.g, 1);
                    *cache = Some((r, scale, bb));
                }
                GdipFlush(self.g, 1);
                BitBlt(
                    self.dc,
                    px(x),
                    px(y),
                    px(w + 1),
                    px(h + 1),
                    cache.as_ref().unwrap().2.dc,
                    0,
                    0,
                    SRCCOPY,
                );
            });
        }
    }
    fn draw_scene(&self, (x, y, w, h): R) {
        unsafe {
            let mut b = null_mut();
            GdipCreateLineBrushI(
                &Point { X: x, Y: y - 1 },
                &Point { X: x, Y: y + h + 1 },
                0xff12122b,
                0xff181932,
                0,
                &mut b,
            );
            let colors = [
                0xff171933, 0xff333264, 0xff8a6295, 0xffed979f, 0xffffbc96, 0xff895d87, 0xff38325f,
                0xff151932,
            ];
            let stops = [0., 0.27, 0.5, 0.64, 0.7, 0.705, 0.83, 1.];
            GdipSetLinePresetBlend(b, colors.as_ptr(), stops.as_ptr(), 8);
            GdipFillRectangleI(self.g, b.cast(), x, y, w, h);
            GdipDeleteBrush(b.cast());
            let mut rng = 352u32;
            let mut rnd = |m: i32| {
                rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
                ((rng >> 8) % (m.max(1) as u32)) as i32
            };
            for _ in 0..(w / 8) {
                let a = x + rnd(w);
                let e = y + rnd(h * 47 / 100);
                let r = 1 + rnd(2);
                self.rect((a, e, r, r), 1, 0x68fff4fb);
            }
            let sx = x + 88 * w / 100;
            let sy = y + h * 43 / 100;
            let d = (h / 10).min(w / 9);
            for i in [3, 2, 1] {
                let v = d * i;
                self.rect(
                    (sx - v / 2, sy - v / 2, v, v),
                    v,
                    if i == 1 { 0xffffdfc4 } else { 0x10ffdac2 },
                );
            }
            for (j, col) in [
                0xff91608a, 0xff6a4c80, 0xff453865, 0xff312c55, 0xff212040, 0xff171834,
            ]
            .into_iter()
            .enumerate()
            {
                let j = j as i32;
                let mut v = vec![];
                let mut a = 0;
                let end = if j < 2 { w } else { w * (57 - 5 * j) / 100 };
                while a <= end + 22 {
                    let t = (a as f32 / w as f32).min(1.0);
                    let t2 = if j < 2 {
                        1. - (t - 0.58).abs() * 1.7
                    } else {
                        (a as f32 / end as f32).min(1.)
                    };
                    let k = 0.46
                        + j as f32 * 0.058
                        + t2 * 0.18
                        + (t * 22. + j as f32 * 2.).sin() * 0.033
                        + (t * 54. + j as f32).sin() * 0.009;
                    v.push((x + a, y + (k * h as f32) as i32 + rnd(7)));
                    a += 9 + rnd(14);
                }
                let bottom = y + h * (70 + (j - 1).max(0) * 6) / 100;
                for point in &mut v {
                    let k = ((end - point.0 + x).max(0) as f32 / (0.12 * w as f32)).min(1.);
                    point.1 = bottom - (((bottom - point.1).max(0) as f32) * k) as i32;
                }
                v.push((x + end + 22, bottom));
                v.push((x, bottom));
                self.poly(&v, col);
                if j >= 2 {
                    let v: Vec<_> = v
                        .iter()
                        .map(|(a, b)| (x + w - (*a - x) * 8 / 10, b + ((j - 3) * h / 44)))
                        .collect();
                    self.poly(&v, col);
                }
            }
            for _ in 0..120 {
                let a = x + w * 44 / 100 + rnd(w * 26 / 100);
                let e = y + h * 71 / 100 + rnd(h * 27 / 100);
                self.rect((a, e, 3 + rnd(w / 19), 1), 0, 0x22ffd7ce);
            }
            for side in [0, 1] {
                for i in 0..90 {
                    let dist = i * w / 230;
                    let a = if side == 0 { x + dist } else { x + w - dist };
                    let bottom = y + h;
                    let ht = (h * (23 + rnd(16)) / 100 - dist * h / w).max(0);
                    if ht < 8 {
                        continue;
                    }
                    let k = ht / 8;
                    for z in 0..6 {
                        let t = bottom - ht + z * ht / 7;
                        let size = k * (z + 2) / 7;
                        self.poly(
                            &[(a, t), (a - size, t + ht / 3), (a + size, t + ht / 3)],
                            0xff10132a,
                        );
                    }
                }
            }
        }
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
