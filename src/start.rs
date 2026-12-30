use super::*;
use windows_sys::Win32::UI::Controls::Dialogs::*;
use Action as A;

pub unsafe fn pick_photo(hwnd: HWND) -> Option<String> {
    pick_image(hwnd, "Выбрать фон главной страницы")
}
pub unsafe fn pick_image(hwnd: HWND, title: &str) -> Option<String> {
    pick_file(hwnd, title, "Изображения PNG и JPEG\0*.png;*.jpg;*.jpeg\0")
}
pub unsafe fn pick_file(hwnd: HWND, title: &str, filters: &str) -> Option<String> {
    let mut buf = vec![0u16; 32768];
    let filters = wide(filters);
    let title = wide(title);
    let mut f = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFile: buf.as_mut_ptr(),
        nMaxFile: buf.len() as u32,
        lpstrTitle: title.as_ptr(),
        lpstrFilter: filters.as_ptr(),
        Flags: OFN_NOCHANGEDIR | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_EXPLORER,
        ..Default::default()
    };
    if GetOpenFileNameW(&mut f) == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(
        &buf[..buf.iter().position(|&n| n == 0)?],
    ))
}

struct Photo(*mut GpImage, i32, i32);
impl Drop for Photo {
    fn drop(&mut self) {
        unsafe {
            GdipDisposeImage(self.0);
        }
    }
}
unsafe fn photo(path: &str) -> Option<Photo> {
    let file = std::path::Path::new(path);
    if !file.is_absolute()
        || path.starts_with("\\\\")
        || !matches!(
            file.extension()?.to_str()?.to_ascii_lowercase().as_str(),
            "png" | "jpg" | "jpeg"
        )
        || file.metadata().ok()?.len() > 32 * 1024 * 1024
    {
        return None;
    }
    let mut img = null_mut();
    if GdipLoadImageFromFile(wide(path).as_ptr(), &mut img) != 0 || img.is_null() {
        return None;
    }
    let guard = Photo(img, 0, 0);
    let (mut w, mut h) = (0, 0);
    if GdipGetImageWidth(img, &mut w) != 0
        || GdipGetImageHeight(img, &mut h) != 0
        || w == 0
        || h == 0
        || w as u64 * h as u64 > 64000000
    {
        return None;
    }
    let mut result = guard;
    result.1 = w as i32;
    result.2 = h as i32;
    Some(result)
}
pub unsafe fn thumbnail(hwnd: HWND, path: &str, dir: &std::path::Path) -> Option<Vec<u8>> {
    let img = photo(path)?;
    let side = img.1.min(img.2);
    let dc = GetDC(hwnd);
    let c = Canvas::new(dc, 192, 192, 1., A::None);
    ReleaseDC(hwnd, dc);
    c.rect((0, 0, 192, 192), 0, 0xff1d1e23);
    if GdipDrawImageRectRectI(
        c.g,
        img.0,
        0,
        0,
        192,
        192,
        (img.1 - side) / 2,
        (img.2 - side) / 2,
        side,
        side,
        UnitPixel,
        null(),
        0,
        null_mut(),
    ) != 0
    {
        return None;
    }
    let tmp = dir.join(format!(
        "avatar-{}-{}.tmp",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_nanos()
    ));
    c.save(tmp.to_str()?);
    let bytes = std::fs::read(&tmp);
    let _ = std::fs::remove_file(tmp);
    bytes.ok().filter(|v| icons::valid_png(v))
}
pub unsafe fn photo_usable(path: &str) -> bool {
    photo(path).is_some()
}
pub unsafe fn show_photo(c: &Canvas, (x, y, w, h): R, path: &str) -> bool {
    let Some(img) = photo(path) else { return false };
    let scale = (w as f64 / img.1 as f64).max((h + 120) as f64 / img.2 as f64);
    let (sw, sh) = (
        (w as f64 / scale).round() as i32,
        (h as f64 / scale).round() as i32,
    );
    c.rect((x, y, w, h), 0, 0xff191b22);
    GdipSetInterpolationMode(c.g, 7);
    GdipDrawImageRectRectI(
        c.g,
        img.0,
        x,
        y,
        w,
        h,
        (img.1 - sw) / 2,
        ((img.2 - sh) / 2 + (24.0 / scale).round() as i32).clamp(0, (img.2 - sh).max(0)),
        sw,
        sh,
        UnitPixel,
        null(),
        0,
        null_mut(),
    ) == 0
}

// The gradients are computed only when the background cache is invalidated.
pub unsafe fn ribbons(c: &Canvas, (x, y, w, h): R) {
    let (sx, sy) = (w.clamp(1, 1800), h.clamp(1, 1120));
    let mut pix = vec![0u32; (sx * sy) as usize];
    for i in 0..sx {
        let u = i as f32 / sx as f32;
        let curve1 = 0.15 + 0.58 * u + 0.15 * (u * 5.7 - 0.8).sin();
        let curve2 = 0.84 - 0.57 * u + 0.16 * (u * 5.5 - 1.6).sin();
        let curve3 = 0.94 - 0.21 * u - 0.12 * (u * 5.3 + 1.4).sin();
        let a = (1. - u).powi(3);
        let b = u * u;
        for j in 0..sy {
            let v = j as f32 / sy as f32;
            let band = |d: f32, k: f32| {
                let t = d * (if d < 0. { k * 0.36 } else { k });
                1. / (1. + t * t)
            };
            let f = band(v - curve1, 15.) * (0.14 + a);
            let g = band(v - curve2, 19.) * (0.10 + b);
            let t = band(v - curve3, 20.) * (0.24 + a * 0.6 + b);
            let glow = (1. - ((u - 0.48).powi(2) + (v - 0.33).powi(2)) * 2.).max(0.);
            let grain = ((i * 31 + j * 19 + (i * j % 103)) % 5) as f32 * 0.46;
            let r = 9. + 12. * glow + 6. * f + 12. * g + 21. * t + grain;
            let green = 16. + 19. * glow + 105. * f + 79. * g + 22. * t + grain;
            let blue = 31. + 27. * glow + 102. * f + 109. * g + 74. * t + grain;
            pix[(j * sx + i) as usize] =
                0xff000000 | ((r as u32) << 16) | ((green as u32) << 8) | blue as u32;
        }
    }
    let mut img = null_mut();
    if GdipCreateBitmapFromScan0(sx, sy, sx * 4, 0x26200A, pix.as_ptr().cast(), &mut img) == 0 {
        GdipDrawImageRectI(c.g, img.cast(), x, y, w, h);
        GdipDisposeImage(img.cast());
    } else {
        c.rect((x, y, w, h), 0, 0xff171f32);
    }
}

fn shortcut(url: &str) -> &'static str {
    match url {
        "https://vivaldi.com/" => "vivaldi_com",
        "https://social.vivaldi.net/" => "vivaldi_social",
        "https://vivaldi.net/" => "vivaldi_net",
        "https://ya.ru/" => "yandex_ru",
        "https://www.accuweather.com/" => "accuweather_com",
        "https://habr.com/" => "habr_com",
        "https://vivaldi.com/bk/vivaldia-game" => "vivaldi_game",
        "https://radio.vivaldi.net/" => "vivaldi_radio",
        "https://market.yandex.ru/" => "yandex_market_ru",
        "https://aliexpress.com/" => "aliexpress_com",
        "https://travel.yandex.ru/" => "yandex-travel",
        "https://www.aviasales.ru/" => "aviasales",
        "https://www.booking.com/" => "bookingcom_com",
        "https://www.trip.com/" => "trip",
        _ => "",
    }
}
thread_local! {static ICONS:RefCell<HashMap<String,Option<Photo>>>=Default::default();}
pub fn free_icons() {
    ICONS.with_borrow_mut(|icons| icons.clear());
}
impl App {
    pub fn wallpaper(dir: &std::path::Path, model: &mut Session) {
        if let Ok(path) = std::fs::read_to_string(dir.join("Wallpaper.txt")) {
            if unsafe { photo_usable(path.trim()) } {
                model.background = 3;
                model.photo = path.trim().into();
            }
        }
    }
    pub fn favicon(&self, c: &mut Canvas, url: &str, x: i32, y: i32, size: i32) -> bool {
        if let Some(image) = self.site_icons.get(url) {
            if unsafe { GdipDrawImageRectI(c.g, image.img, x, y, size, size) == 0 } {
                return true;
            }
        }
        let mut key = shortcut(url);
        if key.is_empty() {
            if let Some(site) = icons::origin(url) {
                key = shortcut(&format!("{site}/"));
            }
        }
        if key.is_empty() {
            return false;
        }
        ICONS.with_borrow_mut(|icons| unsafe {
            let image = icons.entry(key.to_string()).or_insert_with(|| {
                photo(
                    &self
                        .dir
                        .join("SiteIcons")
                        .join(format!("{key}.png"))
                        .to_string_lossy(),
                )
            });
            image
                .as_ref()
                .is_some_and(|img| GdipDrawImageRectI(c.g, img.0, x, y, size, size) == 0)
        })
    }
    pub fn search_rect(&self) -> R {
        if !self.model.look.classic {
            return self.art_search();
        }
        let left = self.left();
        let w = (self.w - left - 76).min(726);
        let y = if !self.model.show_brand {
            109
        } else if self.h < 715 {
            139
        } else if self.h < 840 {
            158
        } else {
            191
        };
        (left + (self.w - left - 6 - w) / 2, y, w, 46)
    }
    pub fn start(&self, c: &mut Canvas, r: R) {
        if !self.model.look.classic {
            return self.art_start(c, r);
        }
        let m = &self.model;
        let (left, _, w, _) = r;
        let mid = left + (w - 6) / 2;
        c.scene(r, m.background, &m.photo);
        let small = self.h < 740;
        let (sx, sy, sw, sh) = self.search_rect();
        if m.show_brand {
            let widths = m
                .pages
                .iter()
                .map(|(title, _)| (title.chars().count() as i32 * 7 + 27).clamp(54, 142))
                .collect::<Vec<_>>();
            let limit = w - 135;
            let mut first = m.group;
            let mut len = widths[first];
            while first > 0 && len + widths[first - 1] < limit - 48 {
                first -= 1;
                len += widths[first];
            }
            let mut end = m.group + 1;
            while end < widths.len() && len + widths[end] < limit - 48 {
                len += widths[end];
                end += 1;
            }
            let nav = if first > 0 { 27 } else { 0 } + if end < widths.len() { 27 } else { 0 };
            let mut x = mid - (len + nav + 51) / 2;
            c.rect((x, 95, len + nav + 51, 36), 9, 0xff333333);
            x += 4;
            if first > 0 {
                c.button(
                    A::Group(first - 1),
                    (x, 98, 27, 30),
                    0xe76b,
                    "Предыдущая группа",
                    DIM,
                );
                x += 27;
            }
            for i in first..end {
                let rr = (x, 98, widths[i], 30);
                let active = i == m.group;
                c.text(
                    &m.pages[i].0,
                    rr,
                    13,
                    if active { 0xffdee7f9 } else { 0xffd0d0d0 },
                    if active { 1 } else { 0 },
                    true,
                );
                c.hit(rr, A::Group(i), &m.pages[i].0);
                x += widths[i];
            }
            if end < widths.len() {
                c.button(
                    A::Group(end),
                    (x, 98, 27, 30),
                    0xe76c,
                    "Следующая группа",
                    DIM,
                );
                x += 27;
            }
            c.text("+", (x, 96, 31, 32), 17, WHITE, 1, true);
            c.hit((x, 96, 38, 33), A::NewGroup, "Добавить группу");
        }
        c.button(
            A::Customize,
            (self.w - 58, if small { 94 } else { 136 }, 32, 32),
            0xe713,
            "Настроить начальную страницу",
            0xffeeeeee,
        );
        if !m.look.hide_search {
            c.rect((sx, sy, sw, sh), 10, 0xff212121);
            let engine = ["Яндекс", "Google", "DuckDuckGo"][m.engine];
            if m.engine != 0 || !self.favicon(c, "https://ya.ru/", sx + 15, sy + 15, 16) {
                c.rect((sx + 15, sy + 15, 16, 16), 8, 0xffee4934);
                c.text(
                    &engine[..engine.chars().next().unwrap().len_utf8()],
                    (sx + 14, sy + 13, 18, 19),
                    12,
                    0xffffffff,
                    1,
                    true,
                );
            }
            if self.preview {
                c.text(
                    &format!("Искать в {engine}"),
                    (sx + 38, sy, sw - 66, sh),
                    13,
                    0xff646464,
                    0,
                    false,
                );
            }
            c.hit((sx, sy, sw, sh), A::Center, "");
        }
        let mut y = sy
            + if m.look.hide_search { 0 } else { sh }
            + if self.h < 605 {
                4
            } else if small {
                15
            } else if self.h < 840 {
                27
            } else {
                42
            };
        let wide = w >= 665;
        let widgets = m.group == 0 && (m.weather || m.privacy_card);
        if widgets {
            let both = m.weather && m.privacy_card && wide;
            let cw = if both {
                ((w - 50) / 2).min(394)
            } else {
                (w - 32).min(394)
            };
            let x = if both { mid - cw - 12 } else { mid - cw / 2 };
            if m.weather {
                self.show_weather(c, if both && m.look.reverse { mid + 12 } else { x }, y, cw);
            }
            if m.privacy_card && (!m.weather || wide) {
                self.show_report(c, if both && !m.look.reverse { mid + 12 } else { x }, y, cw);
            }
            y += self.widget_height()
                + if self.h < 605 {
                    8
                } else if self.h < 685 {
                    14
                } else if self.h < 840 {
                    30
                } else {
                    52
                };
        }
        let bottom = if self.h > 865 {
            self.h - 108
        } else {
            self.h - 60
        };
        let label = 0xfff9f9f9;
        let mut controls = vec![(A::AddDial, "Закладка", 101)];
        if m.group == 0 {
            controls.push((A::Widgets, "Виджет", 83));
        }
        let mut x = mid - controls.iter().map(|p| p.2).sum::<i32>() / 2;
        for (a, title, bw) in controls {
            c.text("+", (x, bottom - 16, 27, 30), 17, label, 0, true);
            c.text(
                title,
                (x + 26, bottom - 16, bw - 25, 30),
                13,
                label,
                0,
                false,
            );
            c.hit((x, bottom - 15, bw, 30), a, title);
            x += bw;
        }
        if !m.show_tiles || m.dial.is_empty() {
            return;
        }
        let micro = self.h < 605;
        let step = if m.compact_tiles || micro { 84 } else { 106 };
        let cols = ((w - 22) / step).clamp(
            1,
            if m.look.columns != 0 {
                m.look.columns.clamp(3, 9) as i32
            } else if m.compact_tiles {
                9
            } else {
                7
            },
        );
        let rows = ((bottom - y - 6) / step).max(1);
        let count = (rows * cols) as usize;
        let pages = m.dial.len().div_ceil(count);
        let page = self.page.min(pages - 1);
        let size = if micro {
            28
        } else if m.compact_tiles {
            36
        } else {
            44
        };
        for (j, (i, l)) in m
            .dial
            .iter()
            .enumerate()
            .skip(count * page)
            .take(count)
            .enumerate()
        {
            let xx = mid - (cols - 1) * step / 2 + (j as i32 % cols) * step;
            let yy = y + (j as i32 / cols) * step;
            c.rect((xx - size / 2, yy, size, size), 6, 0xf8323232);
            if !self.favicon(c, &l.url, xx - size / 2 + 4, yy + 4, size - 8) {
                c.text(
                    &l.name().chars().take(1).collect::<String>().to_uppercase(),
                    (xx - size / 2, yy - 1, size, size),
                    20,
                    WHITE,
                    1,
                    true,
                );
            }
            c.text(
                l.name(),
                (xx - step / 2 + 8, yy + size + 7, step - 16, 23),
                12,
                label,
                0,
                true,
            );
            c.hit(
                (xx - step / 2 + 6, yy - 6, step - 12, size + 38),
                A::Dial(i),
                &l.url,
            );
        }
        if pages > 1 {
            if page > 0 {
                c.button(A::Page(-1), (left + 6, y, 30, 39), 0xe76b, "Назад", WHITE);
            }
            if page + 1 < pages {
                c.button(A::Page(1), (self.w - 40, y, 30, 39), 0xe76c, "Далее", WHITE);
            }
        }
    }
    pub fn widgets(&self, c: &mut Canvas) {
        let x = self.rail();
        let y = 86;
        let (_, _, w, h) = self.pop_rect();
        let m = &self.model;
        let (heading, rows) = match self.panel {
            A::WidgetMenu(true) => (
                "Погода",
                vec![
                    (A::City, "Выбрать город", 0xe707),
                    (A::RefreshWeather, "Обновить прогноз", 0xe72c),
                    (A::WeatherSource, "Открыть Open-Meteo", 0xe8a7),
                    (A::SwapWidgets, "Поменять местами", 0xe8ab),
                    (A::ShowWeather, "Скрыть погоду", 0xe711),
                ],
            ),
            A::WidgetMenu(false) => (
                "Приватность",
                vec![
                    (A::Prefs(7), "Период отчёта", 0xe787),
                    (A::Prefs(4), "Настройки приватности", 0xea18),
                    (A::SwapWidgets, "Поменять местами", 0xe8ab),
                    (A::ShowReport, "Скрыть отчёт", 0xe711),
                ],
            ),
            _ => (
                "Виджеты",
                vec![
                    (
                        A::ShowWeather,
                        "Погода",
                        if m.weather { 0xe73e } else { 0xe739 },
                    ),
                    (
                        A::ShowReport,
                        "Отчёт о приватности",
                        if m.privacy_card { 0xe73e } else { 0xe739 },
                    ),
                    (A::Prefs(7), "Настроить виджеты", 0xe713),
                ],
            ),
        };
        c.rect((x, y, w, h), 10, 0xff55585e);
        c.rect((x + 1, y + 1, w - 2, h - 2), 9, BG);
        c.text(heading, (x + 16, y + 7, 190, 32), 15, WHITE, 1, false);
        c.button(A::Hide, (x + w - 40, y + 8, 29, 30), 0xe711, "Закрыть", DIM);
        let mut t = y + 44;
        for (a, label, icon) in rows {
            if a == A::SwapWidgets && !(m.weather && m.privacy_card) {
                continue;
            }
            let r = (x + 8, t, w - 16, 36);
            c.icon(icon, (x + 12, t, 34, 36), 15, ACC);
            c.text(
                label,
                (x + 49, t, w - 60, 36),
                13,
                c.hover_ink(a, WHITE),
                0,
                false,
            );
            c.hit(r, a, label);
            t += 38;
        }
    }
    pub fn appearance(&self, c: &mut Canvas) {
        let x = self.rail();
        let m = &self.model;
        c.rect((x, 86, 344, 372), 0, BG);
        c.text("Оформление", (x + 16, 95, 250, 35), 18, WHITE, 1, false);
        c.button(A::Hide, (x + 299, 97, 30, 30), 0xe711, "Закрыть", DIM);
        c.text(
            "Фон главной страницы",
            (x + 17, 138, 289, 23),
            13,
            DIM,
            1,
            false,
        );
        for (i, (co, s)) in [
            (0xff17647c, "Волна"),
            (0xff9a6786, "Закат"),
            (0xff191b22, "Графит"),
        ]
        .into_iter()
        .enumerate()
        {
            let a = A::Background(i);
            let r = (x + 16 + i as i32 * 106, 168, 99, 51);
            c.rect(r, 9, if m.background == i { ACC } else { 0xff43464c });
            c.rect((r.0 + 2, r.1 + 2, 95, 47), 7, co);
            c.text(s, r, 13, c.hover_ink(a, WHITE), 1, true);
            c.hit(r, a, s);
        }
        for (j, (a, on, t)) in [
            (A::ChoosePhoto, m.background == 3, "Выбрать своё фото…"),
            (A::ShowBrand, m.show_brand, "Группы экспресс-панели"),
            (A::ShowTiles, m.show_tiles, "Показывать быстрые ссылки"),
            (A::TileSize, m.compact_tiles, "Компактные плитки"),
        ]
        .into_iter()
        .enumerate()
        {
            let r = (x + 13, 231 + 41 * j as i32, 318, 37);
            c.icon(
                if j == 0 {
                    0xeb9f
                } else if on {
                    0xe73e
                } else {
                    0xe739
                },
                (r.0 + 2, r.1, 36, 37),
                15,
                if on { ACC } else { DIM },
            );
            c.text(
                t,
                (r.0 + 41, r.1, 270, 36),
                14,
                if j == 0 { ACC } else { c.hover_ink(a, WHITE) },
                0,
                false,
            );
            c.hit(r, a, t);
        }
        let reset = (x + 16, 405, 312, 35);
        c.rect(
            reset,
            8,
            if c.hover == A::ResetLook {
                0xff50545d
            } else {
                0xff363941
            },
        );
        c.text("Вернуть исходное оформление", reset, 13, WHITE, 1, true);
        c.hit(reset, A::ResetLook, "Сбросить");
    }
}
