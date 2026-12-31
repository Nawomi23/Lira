use super::*;
use Action as A;
const PAPER: u32 = 0xfff6f6fa;
const BLACK: u32 = 0xff06070a;
const SUB: u32 = 0xffb3b3bd;
const TONES: [u32; 4] = [0xfff6f6fa, 0xff9bcaff, 0xffc7a6ff, 0xffffa4bd];

impl personalization::Look {
    pub fn art_color(&self) -> u32 {
        TONES[self.art_accent.min(3)]
    }
}

// The same L and four-point star as in the multi-resolution application icon.
pub(super) fn wordmark(c: &Canvas, mid: i32, top: i32, w: i32) {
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
fn clock_time(zone: usize) -> SYSTEMTIME {
    if zone == 0 {
        return dashboard::local();
    }
    let offset = [0, 0, 3, 5, 7, 10][zone.min(5)];
    let sec = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let ticks = (sec + 11644473600 + offset * 3600) * 10000000;
    let ft = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut time = SYSTEMTIME::default();
    unsafe {
        windows_sys::Win32::System::Time::FileTimeToSystemTime(&ft, &mut time);
    }
    time
}

// A bottom-aligned square inscribed in the available area. Never crop the crown.
#[test]
fn portrait_fits_every_size() {
    for (w, h) in [
        (800, 471),
        (758, 471),
        (1920, 948),
        (2560, 976),
        (980, 1100),
        (568, 202),
        (548, 113),
    ] {
        let mut sizes = vec![];
        for scale in [1, 0, 2] {
            let (left, top, sw, sh) = portrait_rect((42, 84, w, h), scale);
            assert!(
                top >= 84 && top + sh == 84 + h && left == 42 && sw == sh && sw <= w * 60 / 100
            );
            sizes.push(sw);
        }
        assert!(sizes[0] < sizes[1] && sizes[1] < sizes[2]);
    }
}
fn portrait_rect((x, y, w, h): R, scale: usize) -> R {
    let side = h.min(w * 60 / 100) * [94, 79, 100][scale.min(2)] / 100;
    (x, y + h - side, side, side)
}

// Evaluate the glow at screen resolution on the cached layer. The Gaussian
// separates into a row and a column term, so no resampling step is needed.
fn glow(c: &mut Canvas, rgb: [i32; 3]) -> bool {
    let Some((bits, stride)) = c.raster() else {
        return false;
    };
    let width = stride / 4;
    let height = bits.len() / stride;
    let columns = (0..width)
        .map(|x| {
            let i = x as f32 * 160. / width as f32;
            let f = ((i - 69.) / 22.).clamp(0., 1.);
            (f, (-1.35 * ((i - 118.) / 40.).powi(2)).exp())
        })
        .collect::<Vec<_>>();
    for (y, row) in bits.chunks_exact_mut(stride).enumerate() {
        let j = y as f32 * 90. / height as f32;
        let v = (j / 90.).powi(11);
        let gy = (-1.35 * ((j - 43.) / 39.).powi(2)).exp();
        let base = [2. + v * 26., 2. + v * 15., 2. + v * 17.];
        for (pixel, &(fade, gx)) in row.as_chunks_mut::<4>().0.iter_mut().zip(&columns) {
            let a = fade.max(v * 0.64);
            if a < 0.001 {
                continue;
            }
            let g = gx * gy;
            for k in 0..3 {
                let target = base[k] + rgb[2 - k] as f32 * g;
                pixel[k] = ((1. - a) * pixel[k] as f32 + a * target + 0.5) as u8;
            }
        }
    }
    true
}
fn stars(c: &Canvas, (x, y, w, h): R, (dx, dy, size, _): R) {
    // Hash each coordinate separately. A fixed seed keeps the sky still while hovering.
    let mut seed = 0x5c82a397u32;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    let mut occupied = vec![];
    for _ in 0..((w * h) / 4080).clamp(33, 1250) {
        let a = x + 7 + (next() % ((w - 14).max(1) as u32)) as i32;
        let b = y + 7 + (next() % ((h - 14).max(1) as u32)) as i32;
        let style = next();
        let u = (a - dx) as f32 / size.max(1) as f32;
        let v = (b - dy) as f32 / size.max(1) as f32;
        let head = ((u - 0.46) / 0.28).powi(2) + ((v - 0.31) / 0.31).powi(2);
        if head < 1.
            || (v > 0.31 && u < 0.7 + 0.20 * v)
            || (v > 0.18 && v < 0.32 && u < 0.25 && v + u * 0.49 > 0.31)
        {
            continue;
        }
        if occupied
            .iter()
            .any(|&(i, j): &(i32, i32)| (i - a).pow(2) + (j - b).pow(2) < 100)
        {
            continue;
        }
        occupied.push((a, b));
        let color = ((89 + (style % 154)) << 24) | 0x00f2f2ff;
        if style % 9 == 0 {
            let r = if style % 3 == 0 { 5 } else { 3 };
            c.poly(
                &[
                    (a - r, b),
                    (a - 1, b - 1),
                    (a, b - r - 1),
                    (a + 1, b - 1),
                    (a + r, b),
                    (a + 1, b + 1),
                    (a, b + r + 1),
                    (a - 1, b + 1),
                ],
                color,
            );
        } else {
            let d = if style % 3 == 0 { 2 } else { 1 };
            c.rect((a, b, d, d), 1, color);
        }
    }
}
fn shortcut(c: &mut Canvas, url: &str, x: i32, y: i32) -> bool {
    let poly = |v: &[(i32, i32)], color| {
        c.poly(
            &v.iter().map(|(a, b)| (x + a, y + b)).collect::<Vec<_>>(),
            color,
        )
    };
    match url {
        "https://www.youtube.com/" => {
            c.rect((x - 11, y - 8, 22, 16), 5, PAPER);
            poly(&[(-3, -4), (5, 0), (-3, 4)], BLACK);
        }
        "https://web.telegram.org/" => {
            c.rect((x - 11, y - 11, 22, 22), 11, PAPER);
            poly(&[(-8, 0), (7, -6), (5, 6), (0, 2), (4, -3), (-3, 2)], BLACK);
        }
        "https://vk.com/" => {
            poly(
                &[
                    (-12, -7),
                    (-8, -7),
                    (-6, -1),
                    (-3, 2),
                    (-2, 2),
                    (-2, -7),
                    (2, -7),
                    (2, -1),
                    (5, -3),
                    (7, -7),
                    (11, -7),
                    (9, -3),
                    (6, 0),
                    (10, 4),
                    (12, 7),
                    (7, 7),
                    (5, 4),
                    (2, 2),
                    (2, 7),
                    (-2, 7),
                    (-7, 4),
                    (-10, 0),
                ],
                PAPER,
            );
        }
        "https://github.com/" => {
            c.rect((x - 11, y - 11, 22, 22), 11, PAPER);
            c.rect((x - 7, y - 5, 14, 10), 5, BLACK);
            poly(
                &[(-6, -2), (-6, -8), (-1, -5), (2, -5), (6, -8), (6, -2)],
                BLACK,
            );
            c.rect((x - 3, y + 3, 6, 9), 3, BLACK);
            poly(
                &[(-3, 6), (-6, 6), (-9, 3), (-7, 4), (-5, 5), (-3, 5)],
                BLACK,
            );
        }
        _ => return false,
    }
    true
}
impl App {
    pub fn art_search(&self) -> R {
        let l = self.left();
        let w = self.w - l;
        let y = if self.full { 0 } else { 84 };
        let sw = (w * [43, 36, 49][self.model.look.search_size.min(2)] / 100)
            .clamp(340, 860)
            .min(w - 36);
        let cx = if w < 670 {
            l + w / 2
        } else {
            (l + w * 74 / 100).min(self.w - sw / 2 - 26)
        };
        let bottom_clock = self.model.clock && self.model.look.clock_corner == 2;
        let sy = y + (self.h - y) * 48 / 100 - 26;
        let sy = if bottom_clock {
            sy.min(self.h - 312)
        } else {
            sy
        };
        (cx - sw / 2, sy, sw, 52)
    }
    pub fn portrait(&self, c: &mut Canvas, (x, y, w, h): R, preview: bool) {
        let img = self.portrait.get_or_init(|| unsafe {
            Favicon::embedded(include_bytes!("../assets/portrait-v2.png"))
        });
        let portrait = portrait_rect((x, y, w, h), self.model.look.portrait_scale);
        let tone = self.model.look.art_accent.min(3);
        let rgb = [[22, 23, 30], [20, 35, 59], [36, 21, 59], [50, 19, 37]][tone];
        c.rect((x, y, w, h), 0, 0xff000000);
        unsafe {
            let mut state = 0;
            GdipSaveGraphics(c.g, &mut state);
            GdipSetClipRectI(c.g, x, y, w, h, 1);
            GdipSetInterpolationMode(c.g, 7);
            if let Some(img) = img {
                let (dx, top, size, _) = portrait;
                GdipDrawImageRectI(c.g, img.img, dx, top, size, size);
            }
            if preview || !glow(c, rgb) {
                let mut pixels = vec![0u8; 160 * 90 * 4];
                for j in 0..90 {
                    for i in 0..160 {
                        let d =
                            ((i as f32 - 118.) / 40.).powi(2) + ((j as f32 - 43.) / 39.).powi(2);
                        let fade = ((i as f32 - 69.) / 22.).clamp(0., 1.);
                        let g = (-d * 1.35).exp();
                        let v = (j as f32 / 90.).powi(11);
                        let at = 4 * (i + j * 160);
                        for k in 0..3 {
                            pixels[at + k] =
                                (2. + rgb[2 - k] as f32 * g + v * [26., 15., 17.][k]) as u8;
                        }
                        pixels[at + 3] = (255. * fade.max(v * 0.64)) as u8;
                    }
                }
                let mut bmp = null_mut();
                if GdipCreateBitmapFromScan0(160, 90, 640, 0x26200a, pixels.as_mut_ptr(), &mut bmp)
                    == 0
                {
                    GdipDrawImageRectI(c.g, bmp.cast(), x - 6, y - 4, w + 12, h + 8);
                    GdipDisposeImage(bmp.cast());
                }
            }
            GdipRestoreGraphics(c.g, state);
        }
        stars(c, (x, y, w, h), portrait);
    }
    pub fn effects(&self) -> bool {
        let l = &self.model.look;
        !self.preview
            && !l.classic
            && (l.hair || l.blink || l.meteors)
            && self.model.current_tab().link.url.is_empty()
            && self.panel == A::None
    }

    // Draw only moving ink and light over the cached home page.
    pub unsafe fn animate_ink(&self, c: &Canvas) {
        let l = &self.model.look;
        let y = if self.full { 0 } else { 84 };
        let area = (self.left(), y, self.w - self.left(), self.h - y);
        let (x, top, size, _) = portrait_rect(area, l.portrait_scale);
        let mut state = 0;
        GdipSaveGraphics(c.g, &mut state);
        GdipSetClipRectI(c.g, area.0, y, area.2, area.3, 1);
        let t = self.motion_clock.elapsed().as_secs_f32();
        let k = size as f32 / 1254.;
        let xx = |u: f32| x as f32 + u * k;
        let yy = |v: f32| top as f32 + v * k;
        if l.hair {
            let gust =
                [1., 0.46, 1.52][l.wind.min(2)] * ((t * 1.35).sin() + 0.38 * (t * 2.51).sin());
            for i in 0..5 {
                let p = i as f32;
                let drift = (t * 1.8 + p * 0.52).cos() * 8. + gust * (17. + p * 3.);
                let mut pen = null_mut();
                GdipCreatePen1(0xbde9e9ee, (1.6 + p * 0.22) * k, UnitWorld, &mut pen);
                GdipDrawBezier(
                    c.g,
                    pen,
                    xx(367. + p * 6.),
                    yy(162. + p * 9.),
                    xx(283.),
                    yy(345. + p * 11. + drift * 0.4),
                    xx(145.),
                    yy(422. + p * 10. + drift),
                    xx(-5.),
                    yy(362. + p * 19. + drift * 1.6),
                );
                GdipDeletePen(pen);
            }
        }
        let phase = t % 5.8;
        if l.blink && phase < 0.205 {
            let close = if phase < 0.08 {
                phase / 0.08
            } else {
                (0.205 - phase) / 0.125
            };
            for (a, b, w, tilt) in [(488., 291., 104., 7.), (665., 338., 90., 15.)] {
                let (x0, y0, x1, y1) = (xx(a), yy(b), xx(a + w), yy(b + tilt));
                let depth = (close * 92. - 36.) * k;
                let mut path = null_mut();
                GdipCreatePath(0, &mut path);
                GdipAddPathBezier(
                    path,
                    x0,
                    y0,
                    xx(a + 17.),
                    y0 - 42. * k,
                    xx(a + w - 20.),
                    y1 - 44. * k,
                    x1,
                    y1,
                );
                GdipAddPathBezier(
                    path,
                    x1,
                    y1,
                    xx(a + w - 11.),
                    y1 + depth * 1.55,
                    xx(a + 9.),
                    y0 + depth * 1.62,
                    x0,
                    y0,
                );
                let mut brush = null_mut();
                GdipCreateSolidFill(0xfffafafa, &mut brush);
                GdipFillPath(c.g, brush.cast(), path);
                GdipDeleteBrush(brush.cast());
                GdipDeletePath(path);
                let mut pen = null_mut();
                GdipCreatePen1(0xff16161a, 5. * k, UnitWorld, &mut pen);
                GdipDrawBezier(
                    c.g,
                    pen,
                    x0,
                    y0,
                    xx(a + 9.),
                    y0 + depth * 1.62,
                    xx(a + w - 11.),
                    y1 + depth * 1.55,
                    x1,
                    y1,
                );
                GdipDeletePen(pen);
            }
        }
        if l.meteors {
            let (sx, _, _, _) = self.search_rect();
            for i in 0..4 {
                let period = 4.2 + i as f32 * 0.71;
                let progress = (t + i as f32 * 1.15) % period;
                if progress > 1.4 {
                    continue;
                }
                let u = progress / 1.4;
                let x = sx as f32 + (self.w - sx) as f32 * (0.62 + 0.08 * i as f32 - 0.44 * u);
                let y = if i % 2 == 0 {
                    area.1 as f32 + area.3 as f32 * (0.035 + 0.20 * u)
                } else {
                    self.h as f32 - area.3 as f32 * (0.22 - 0.135 * u)
                };
                for j in 0..16 {
                    let alpha =
                        (200. * (u * std::f32::consts::PI).sin() * (1. - j as f32 / 16.)) as u32;
                    let mut pen = null_mut();
                    GdipCreatePen1(
                        (alpha << 24) | (l.art_color() & 0xffffff),
                        1.6,
                        UnitWorld,
                        &mut pen,
                    );
                    let d = j as f32;
                    GdipDrawLine(
                        c.g,
                        pen,
                        x + 4. * d,
                        y - 2. * d,
                        x + 4. * d + 4.,
                        y - 2. * d - 2.,
                    );
                    GdipDeletePen(pen);
                }
            }
        }
        GdipRestoreGraphics(c.g, state);
    }
    pub fn art_start(&self, c: &mut Canvas, r: R) {
        let (l, y, w, h) = r;
        let (sx, sy, sw, sh) = self.art_search();
        let mid = sx + sw / 2;
        let look = &self.model.look;
        let accent = look.art_color();
        // The large illustration is static. Keep its pixels separate from tabs,
        // search controls, time and the animated foreground.
        let mut scene = self.art_cache.borrow_mut();
        let px = |n: i32| (n as f32 * c.scale).round() as i32;
        let (pw, ph) = (px(w + 1), px(h + 1));
        if scene.as_ref().is_none_or(|(size, dpi, zoom, tone, _)| {
            (*size, *dpi, *zoom, *tone) != (r, c.scale, look.portrait_scale, look.art_accent)
        }) {
            *scene = None;
            if pw > 0 && ph > 0 && i64::from(pw) * i64::from(ph) <= 24 * 1024 * 1024 {
                unsafe {
                    let mut layer = Canvas::new(c.dc, pw, ph, c.scale, A::None);
                    if !layer.g.is_null() {
                        self.portrait(&mut layer, (0, 0, w, h), false);
                        GdipFlush(layer.g, 1);
                        *scene = Some((r, c.scale, look.portrait_scale, look.art_accent, layer));
                    }
                }
            }
        }
        if let Some((_, _, _, _, layer)) = scene.as_ref() {
            unsafe {
                GdipFlush(c.g, 1);
                BitBlt(c.dc, px(l), px(y), px(w), px(h), layer.dc, 0, 0, SRCCOPY);
            }
        } else {
            self.portrait(c, r, true);
        }
        drop(scene);
        if w < 670 {
            c.rect(r, 0, 0xb0000000);
        }
        if self.model.clock {
            let t = clock_time(look.timezone);
            let date = format!(
                "{}, {} {}",
                [
                    "Воскресенье",
                    "Понедельник",
                    "Вторник",
                    "Среда",
                    "Четверг",
                    "Пятница",
                    "Суббота"
                ][t.wDayOfWeek as usize],
                t.wDay,
                [
                    "",
                    "января",
                    "февраля",
                    "марта",
                    "апреля",
                    "мая",
                    "июня",
                    "июля",
                    "августа",
                    "сентября",
                    "октября",
                    "ноября",
                    "декабря"
                ][t.wMonth as usize]
            );
            let left = matches!(look.clock_corner, 1 | 3);
            let y = if matches!(look.clock_corner, 2 | 3) {
                y + h - 164
            } else {
                y
            };
            let right = if left {
                l + 237
            } else {
                l + w - if self.full { 72 } else { 26 }
            };
            if left {
                c.rect((l + 17, y + 14, 232, 72), 15, 0xc006070a);
            }
            let edge = if left { l + 30 } else { right - 209 };
            let align = if left { 0 } else { 2 };
            c.aligned_text(
                &format!("{:02}:{:02}", t.wHour, t.wMinute),
                (edge - 2, y + 20, 213, 37),
                29,
                PAPER,
                0,
                align,
            );
            c.aligned_text(&date, (edge, y + 57, 209, 23), 13, SUB, 0, align);
        }
        let logo = (sw * 51 / 100).min(h * 48 / 100);
        wordmark(c, mid, sy - logo * 51 / 247 - (h / 22).clamp(17, 36), logo);
        if !look.hide_search {
            let focus = unsafe { GetFocus() == self.center };
            if focus {
                for i in 1..8 {
                    c.rect(
                        (sx - i, sy - i, sw + i * 2, sh + i * 2),
                        26 + i,
                        accent & 0xffffff | 0x05_000000,
                    );
                }
            }
            c.rect(
                (sx, sy, sw, sh),
                26,
                if focus {
                    accent & 0xffffff | 0xbe000000
                } else {
                    0xff37373e
                },
            );
            c.rect((sx + 1, sy + 1, sw - 2, sh - 2), 25, 0xff212121);
            c.icon(0xe721, (sx + 11, sy, 24, sh), 18, PAPER);
            c.icon(0xe70d, (sx + 36, sy, 16, sh), 9, SUB);
            c.rect((sx + 57, sy + 15, 1, 22), 0, 0xff39393e);
            c.hit((sx, sy, 58, sh), A::Engines, "Выбрать поисковую систему");
            c.hit((sx + 59, sy, sw - 106, sh), A::Center, "Адрес или поиск");
            let go = (sx + sw - 45, sy + 7, 38, 38);
            c.rect(go, 19, accent);
            c.icon(0xe72a, go, 19, BLACK);
            c.hit((sx + sw - 47, sy, 47, sh), A::CenterSubmit, "Перейти");
            if self.preview {
                c.text(
                    "Поиск или адрес сайта",
                    (sx + 69, sy, sw - 125, sh),
                    15,
                    SUB,
                    0,
                    false,
                );
            }
        }
        if !look.no_launchers {
            let tiles = self.model.tiles();
            let pages = tiles.len() / 5;
            let page = self.page.min(pages);
            let step = ((sw - 32) / 5).min(100);
            let top = sy
                + if look.hide_search {
                    8
                } else {
                    sh + (h / 23).clamp(16, 34)
                };
            let count = (tiles.len() + 1 - page * 5).min(5) as i32;
            for j in 0..count {
                let i = page * 5 + j as usize;
                let x = mid + (2 * j + 1 - count) * step / 2;
                let (a, label) = if let Some(tile) = tiles.get(i) {
                    c.rect((x - 23, top, 46, 46), 13, 0xff37373e);
                    c.rect((x - 22, top + 1, 44, 44), 12, 0xff1d1d23);
                    if !shortcut(c, &tile.url, x, top + 23)
                        && !self.favicon(c, &tile.url, x - 10, top + 13, 20)
                    {
                        c.text(
                            &tile
                                .name()
                                .chars()
                                .take(1)
                                .collect::<String>()
                                .to_uppercase(),
                            (x - 22, top, 44, 46),
                            20,
                            PAPER,
                            1,
                            true,
                        );
                    }
                    (A::Dial(i), tile.name())
                } else {
                    c.rect((x - 23, top, 46, 46), 13, 0xff383842);
                    c.rect((x - 22, top + 1, 44, 44), 12, 0xff101016);
                    c.icon(0xe710, (x - 22, top, 44, 46), 15, PAPER);
                    (A::AddDial, "Добавить")
                };
                let slot = (x - step / 2 + 1, top - 5, step - 2, 80);
                c.text(
                    label,
                    (slot.0, top + 51, step - 2, 22),
                    if step < 70 { 11 } else { 12 },
                    PAPER,
                    0,
                    true,
                );
                c.hit(slot, a, label);
            }
            if page > 0 {
                c.button(
                    A::Page(-1),
                    (sx - 14, top + 8, 28, 30),
                    0xe76b,
                    "Предыдущие",
                    PAPER,
                );
            }
            if page < pages {
                c.button(
                    A::Page(1),
                    (sx + sw - 14, top + 8, 28, 30),
                    0xe76c,
                    "Дальше",
                    PAPER,
                );
            }
        }
        let t = y + h - 61;
        for (x, a, ic, name) in [
            (l + 22, A::Spaces, 0xe8a9, "Пространства"),
            (l + w - 246, A::Marks, 0xe736, "Закладки"),
            (l + w - 197, A::Notes, 0xe70b, "Заметки"),
        ] {
            c.rect((x, t, 39, 39), 20, 0xff34343b);
            c.rect((x + 1, t + 1, 37, 37), 19, 0xe3111116);
            c.icon(ic, (x, t, 39, 39), 16, PAPER);
            c.hit((x, t, 39, 39), a, name);
        }
        let button = (l + w - 148, t, 125, 39);
        c.rect(button, 20, 0xff34343b);
        c.rect((button.0 + 1, t + 1, 123, 37), 19, 0xff101015);
        c.icon(0xe9e9, (button.0 + 9, t, 26, 39), 15, PAPER);
        c.text("Настроить", (button.0 + 39, t, 82, 39), 14, PAPER, 0, false);
        c.hit(button, A::Prefs(0), "Настроить");
    }

    pub fn art_settings(&self, c: &mut Canvas, x: i32, y: i32, w: i32, h: i32) {
        let ph = (h - 162).clamp(84, 202);
        self.portrait(c, (x, y, w, ph), true);
        let cx = x + w * 74 / 100;
        wordmark(c, cx, y + ph * 31 / 100, (w / 4).min(ph * 8 / 10));
        let t = y + ph * 56 / 100;
        c.rect((cx - w / 5, t, w * 2 / 5, 24), 12, 0xff292a32);
        c.rect((cx + w / 5 - 21, t + 3, 18, 18), 9, ACC);
        c.icon(0xe72a, (cx + w / 5 - 21, t + 3, 18, 18), 10, BLACK);
        let t = y + ph + 10;
        c.rect((x, t, w, 99), 10, 0xff1a1b1f);
        c.text("Акцент", (x + 15, t, w - 185, 48), 14, PAPER, 0, false);
        for (i, color) in TONES.into_iter().enumerate() {
            let l = x + w - 141 + i as i32 * 34;
            let a = A::ArtAccent(i);
            if i == self.model.look.art_accent || c.hover == a {
                c.rect((l - 14, t + 10, 28, 28), 14, color);
                c.rect((l - 13, t + 11, 26, 26), 13, BLACK);
            }
            c.literal_rect((l - 9, t + 15, 18, 18), 9, color);
            c.hit(
                (l - 16, t + 8, 32, 32),
                a,
                ["Белый", "Голубой", "Сиреневый", "Розовый"][i],
            );
        }
        c.rect((x + 15, t + 49, w - 30, 1), 0, 0xff292a30);
        c.text(
            "Масштаб портрета",
            (x + 15, t + 50, w - 233, 48),
            13,
            PAPER,
            0,
            false,
        );
        let selected = self.model.look.portrait_scale.min(2);
        let r = (x + w - 193, t + 56, 180, 36);
        c.rect(r, 7, 0xff111215);
        c.text(
            ["Обычный", "Меньше", "Крупнее"][selected],
            (r.0 + 10, r.1, 130, 36),
            13,
            PAPER,
            0,
            false,
        );
        c.icon(0xe70d, (r.0 + 148, r.1, 24, 36), 11, PAPER);
        c.hit(r, A::ScaleMenu, "Изменить масштаб");
        let reset = (x, t + 108, w, 32);
        c.text(
            "Сбросить раздел",
            reset,
            13,
            if c.hover == A::ArtReset { PAPER } else { SUB },
            0,
            true,
        );
        c.hit(reset, A::ArtReset, "Белый акцент и обычный размер");
        if self.scale_menu {
            let top = if r.1 + 148 <= y + h + 26 {
                r.1 + 39
            } else {
                r.1 - 112
            };
            let menu = (r.0, top, 180, 108);
            c.hits.retain(|&((x, y, w, h), _, _)| {
                x + w <= menu.0 || y + h <= top || x >= menu.0 + 180 || y >= top + 108
            });
            c.rect(menu, 9, 0xff48484f);
            c.rect((menu.0 + 1, top + 1, 178, 106), 8, 0xff222328);
            for (row, i) in [1, 0, 2].into_iter().enumerate() {
                let item = (menu.0 + 4, top + 3 + row as i32 * 34, 172, 33);
                let a = A::PortraitSize(i);
                let name = ["Обычный", "Меньше", "Крупнее"][i];
                c.text(
                    name,
                    (item.0 + 9, item.1, 130, 33),
                    14,
                    c.hover_ink(a, WHITE),
                    0,
                    false,
                );
                if i == selected {
                    c.icon(0xe73e, (item.0 + 137, item.1, 26, 33), 14, ACC);
                }
                c.hit(item, a, name);
            }
        }
    }
    pub fn art_pop(&self, c: &mut Canvas) {
        let x = self.rail();
        let y = 86;
        let (_, _, w, h) = self.pop_rect();
        c.rect((x, y, w, h), 10, 0xff34343b);
        c.rect((x + 1, y + 1, w - 2, h - 2), 9, 0xff15161a);
        if self.panel == A::Engines {
            for (i, name) in ["Яндекс", "Google", "DuckDuckGo"].into_iter().enumerate() {
                let r = (x + 7, y + 6 + 36 * i as i32, w - 14, 35);
                c.text(
                    name,
                    (x + 18, r.1, w - 50, 35),
                    14,
                    c.hover_ink(A::Engine(i), WHITE),
                    0,
                    false,
                );
                if i == self.model.engine {
                    c.icon(0xe73e, (x + w - 43, r.1, 32, 35), 15, ACC);
                }
                c.hit(r, A::Engine(i), name);
            }
            return;
        }
        c.text("Заметки", (x + 16, y + 5, w - 70, 39), 18, PAPER, 1, false);
        c.button(
            A::Hide,
            (x + w - 43, y + 8, 32, 32),
            0xe711,
            "Закрыть",
            PAPER,
        );
        c.rect((x + 14, y + 50, w - 69, 37), 8, 0xff212121);
        if self.model.look.notes.len() < 6 {
            c.button(
                A::AddNote,
                (x + w - 48, y + 50, 36, 37),
                0xe710,
                "Добавить",
                PAPER,
            );
        }
        for (i, s) in self.model.look.notes.iter().take(6).enumerate() {
            let y = y + 94 + i as i32 * 35;
            c.text(s, (x + 16, y, w - 64, 34), 14, PAPER, 0, false);
            c.button(
                A::RemoveNote(i),
                (x + w - 42, y + 2, 29, 30),
                0xe74d,
                "Удалить",
                DIM,
            );
        }
        c.text(
            "До 6 заметок  ·  Сохраняются в этом профиле",
            (x + 16, y + h - 36, w - 30, 30),
            12,
            SUB,
            0,
            false,
        );
    }
}
