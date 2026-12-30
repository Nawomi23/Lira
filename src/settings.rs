use super::*;
use Action as A;
const TEXT: u32 = 0xfff5f5f5;
const SOFT: u32 = 0xffb9b9b9;
const RULE: u32 = 0xff303135;
const SELECT: u32 = 0xffa5c7ff;
pub const PAGE_COUNT: usize = 17;
const ITEMS: [(&str, u32); PAGE_COUNT] = [
    ("Общие", 0xe9e9),
    ("Вкладки", 0xe8a5),
    ("Интерфейс", 0xe790),
    ("Главная", 0xe80f),
    ("Защита", 0xea18),
    ("Расширения", 0xe74c),
    ("Оформление", 0xe790),
    ("Виджеты", 0xe753),
    ("Профили", 0xe77b),
    ("Боковая панель", 0xe700),
    ("Обновления", 0xe895),
    ("Анимации", 0xe768),
    ("Разрешения", 0xe72e),
    ("Система", 0xe7f4),
    ("Быстрый доступ", 0xe8a9),
    ("Быстрые команды", 0xe756),
    ("Видео и сайты", 0xe714),
];
pub const NAV: [usize; 11] = [0, 1, 8, 3, 6, 11, 4, 12, 16, 13, 10];
pub unsafe fn open_defaults(hwnd: HWND) {
    windows_sys::Win32::UI::Shell::ShellExecuteW(
        hwnd,
        wide("open").as_ptr(),
        wide("ms-settings:defaultapps").as_ptr(),
        null(),
        null(),
        SW_SHOWNORMAL,
    );
}
pub unsafe fn current_default() -> String {
    use windows_sys::Win32::UI::Shell::*;
    let read = |proto: &str| {
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        if AssocQueryStringW(
            ASSOCF_IS_PROTOCOL,
            ASSOCSTR_EXECUTABLE,
            wide(proto).as_ptr(),
            null(),
            buf.as_mut_ptr(),
            &mut len,
        ) != 0
        {
            return "не определено".into();
        }
        let name = String::from_utf16_lossy(&buf[..len.saturating_sub(1) as usize]);
        std::path::Path::new(&name)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string()
    };
    format!("HTTP — {}     HTTPS — {}", read("http"), read("https"))
}

const LISTS: [&[&str]; 7] = [
    &["Яндекс", "Google", "DuckDuckGo"],
    &["Обычный", "Компактный", "Широкий"],
    &[
        "Сверху справа",
        "Сверху слева",
        "Снизу справа",
        "Снизу слева",
    ],
    &[
        "Как в Windows",
        "UTC",
        "Москва",
        "Екатеринбург",
        "Новосибирск",
        "Владивосток",
    ],
    &["Обычно", "Быстро", "Медленно"],
    &["Обычная", "Слабая", "Сильная"],
    &[
        "По умолчанию",
        "Chrome · Windows",
        "Firefox · Windows",
        "Safari · Mac",
        "Chrome · Android",
        "Safari · iPhone",
    ],
];

impl App {
    fn option_cards(&self, c: &mut Canvas, page: usize, x: i32, y: i32, w: i32, h: i32) {
        let m = &self.model;
        let l = &m.look;
        let mut rows: Vec<(&str, A, Option<bool>, &str)> = vec![];
        let mut title = "";
        let mut group = None;
        let mut top = y;
        let reset = matches!(page, 3 | 11);
        let access;
        match page {
            0 => {
                let card = if h < 365 { 96 } else { 123 };
                c.rect((x, y, w, card), 12, 0xff1a1b1f);
                c.text(
                    "Браузер по умолчанию",
                    (x + 16, y + 5, w - 30, 27),
                    16,
                    TEXT,
                    1,
                    false,
                );
                c.text(
                    if self.default_browser.is_empty() {
                        "Приложения для ссылок HTTP и HTTPS"
                    } else {
                        &self.default_browser
                    },
                    (x + 16, y + 30, w - 30, 22),
                    13,
                    SOFT,
                    0,
                    false,
                );
                for (i, (a, name)) in [
                    (A::WinDefault, "Открыть параметры Windows"),
                    (A::CheckDefault, "Проверить"),
                ]
                .into_iter()
                .enumerate()
                {
                    let r = (
                        x + 15 + 224 * i as i32,
                        y + card - 43,
                        if i == 0 { 216 } else { 111 },
                        33,
                    );
                    c.rect(
                        r,
                        8,
                        if i == 0 {
                            ACC
                        } else if c.hover == a {
                            0xff34353a
                        } else {
                            0xff232428
                        },
                    );
                    c.text(name, r, 13, if i == 0 { 0xff111215 } else { TEXT }, 1, true);
                    c.hit(r, a, name);
                }
                top += card + 9;
                group = Some((1, "ЗАПУСК"));
                rows.extend([
                    (
                        "Подсказки при вводе",
                        A::SuggestEnabled,
                        Some(m.suggest),
                        "",
                    ),
                    (
                        "Сохранять вкладки при выходе",
                        A::Restore,
                        Some(m.restore),
                        "",
                    ),
                    (
                        "Начинать с экспресс-панели",
                        A::StartHome,
                        Some(m.start_home),
                        "",
                    ),
                    ("Подтверждать закрытие", A::AskClose, Some(m.ask_close), ""),
                ]);
            }
            3 => {
                title = "ПОИСК И ЧАСЫ";
                access = format!("{} из 5", m.launchers.len().min(5));
                group = Some((5, ""));
                rows.extend([
                    ("Поиск", A::SelectMenu(0), None, ""),
                    ("Размер поиска", A::SelectMenu(1), None, ""),
                    ("Часы и дата", A::Clock, Some(m.clock), ""),
                    ("Угол экрана", A::SelectMenu(2), None, ""),
                    ("Часовой пояс", A::SelectMenu(3), None, ""),
                    ("Быстрый доступ", A::Prefs(14), None, access.as_str()),
                    ("Быстрые команды", A::Prefs(15), None, "Ctrl+Shift+P"),
                ]);
            }
            11 => {
                title = "ИНТЕРФЕЙС";
                group = Some((2, "ПОРТРЕТ И ФОН"));
                rows.extend([
                    ("Анимации интерфейса", A::Motion, Some(m.motion), ""),
                    ("Скорость анимаций", A::SelectMenu(4), None, ""),
                    ("Движение волос", A::Hair, Some(l.hair), ""),
                    ("Сила ветра", A::SelectMenu(5), None, ""),
                    ("Моргание", A::Blink, Some(l.blink), ""),
                    ("Звездопад", A::Meteors, Some(l.meteors), ""),
                ]);
            }
            12 => {
                title = "БЛОКИРОВАТЬ НОВЫЕ ЗАПРОСЫ САЙТОВ";
                for (i, name) in [
                    "Камера",
                    "Микрофон",
                    "Геолокация",
                    "Уведомления",
                    "Чтение буфера обмена",
                ]
                .into_iter()
                .enumerate()
                {
                    rows.push((name, A::Deny(i as u8), Some(l.deny & (1 << i) != 0), ""));
                }
            }
            13 => {
                title = "ПАРАМЕТРЫ БРАУЗЕРА";
                for i in [1, 2, 9, 7, 8, 5, 14] {
                    rows.push((ITEMS[i].0, A::Prefs(i), None, ""))
                }
            }
            14 => {
                title = "ГЛАВНАЯ СТРАНИЦА";
                rows.extend([
                    (
                        "Классическое оформление",
                        A::Classic(!l.classic),
                        Some(l.classic),
                        "",
                    ),
                    ("Поле поиска", A::ShowSearch, Some(!l.hide_search), ""),
                    (
                        "Быстрые ссылки",
                        A::ShowTiles,
                        Some(if l.classic {
                            m.show_tiles
                        } else {
                            !l.no_launchers
                        }),
                        "",
                    ),
                    ("Добавить сайт", A::AddDial, None, ""),
                    ("Вид главной страницы", A::Prefs(6), None, ""),
                ]);
                if l.classic {
                    rows.push(("Обои и группы", A::Customize, None, ""));
                }
            }
            15 => {
                title = "ВЫБЕРИ КОМАНДУ";
                rows.extend([
                    ("Новая вкладка", A::New, None, "Ctrl+T"),
                    ("Пространства", A::Spaces, None, "Ctrl+E"),
                    ("Найти вкладку", A::Search, None, "Ctrl+Пробел"),
                    ("История", A::History, None, "Ctrl+H"),
                    ("Закладки", A::Marks, None, "Ctrl+B"),
                    ("Загрузки", A::Downloads, None, "Ctrl+J"),
                    ("Расширения", A::Extensions, None, ""),
                ]);
            }
            16 => {
                title = "ПРЕДПРОСМОТР ВКЛАДОК";
                group = Some((1, "ЗАПРОСЫ К САЙТАМ"));
                rows.extend([
                    (
                        "Предпросмотр при наведении",
                        A::Island,
                        Some(!m.hide_island),
                        "",
                    ),
                    ("User-Agent", A::SelectMenu(6), None, ""),
                    (
                        "Ограничивать HTTP Referer",
                        A::Referer,
                        Some(m.hide_referer),
                        "",
                    ),
                ]);
            }
            _ => return,
        }
        let title_height = if h < 360 { 23 } else { 32 };
        if !title.is_empty() {
            c.text(title, (x + 2, top, w - 4, title_height), 11, SOFT, 1, false);
            top += title_height;
        }
        let gap = if let Some((_, name)) = group {
            if name.is_empty() {
                10
            } else {
                title_height + 6
            }
        } else {
            0
        };
        let count = rows.len() as i32;
        let step = ((y + h - top - gap - if reset { 32 } else { 0 }) / count).min(55);
        let split = group.map_or(count, |v| v.0);
        let pick = [
            m.engine,
            l.search_size,
            l.clock_corner,
            l.timezone,
            l.motion_speed,
            l.wind,
            m.ua,
        ];
        let mut drop = None;
        c.rect((x, top, w, split * step), 11, 0xff1a1b1e);
        if let Some((n, name)) = group {
            c.text(
                name,
                (x + 2, top + n * step + 4, w - 2, gap - 4),
                11,
                SOFT,
                1,
                false,
            );
            c.rect(
                (x, top + n * step + gap, w, (count - n) * step),
                11,
                0xff1a1b1e,
            );
        }
        for (i, (name, a, on, key)) in rows.into_iter().enumerate() {
            let i = i as i32;
            let yy = top + i * step + if i >= split { gap } else { 0 };
            let r = (x + 3, yy + 1, w - 6, step - 2);
            if i > 0 && i != split {
                c.rect((x + 15, yy, w - 30, 1), 0, 0xff232427);
            }
            let ww = (w * 44 / 100).min(220);
            let dd = matches!(a, A::SelectMenu(_));
            c.text(
                name,
                (
                    x + 16,
                    yy,
                    w - if dd {
                        ww + 38
                    } else if !key.is_empty() {
                        145
                    } else {
                        80
                    },
                    step,
                ),
                14,
                c.hover_ink(a, 0xffe6e6e9),
                0,
                false,
            );
            if let Some(v) = on {
                let t = yy + (step - 20) / 2;
                c.rect(
                    (x + w - 54, t, 38, 20),
                    10,
                    if v { ACC } else { 0xff393a40 },
                );
                c.rect(
                    (x + w - if v { 34 } else { 51 }, t + 3, 14, 14),
                    7,
                    if v { 0xff111215 } else { TEXT },
                );
            } else if let A::SelectMenu(k) = a {
                let r = (
                    x + w - ww - 13,
                    yy + (step - 34).max(4) / 2,
                    ww,
                    (step - 4).min(34),
                );
                c.rect(r, 7, 0xff101114);
                c.text(
                    LISTS[k][pick[k].min(LISTS[k].len() - 1)],
                    (r.0 + 12, r.1, ww - 42, r.3),
                    13,
                    TEXT,
                    0,
                    false,
                );
                c.icon(0xe70d, (r.0 + ww - 29, r.1, 23, r.3), 10, TEXT);
                if self.select_menu == Some(k) {
                    drop = Some((k, r));
                }
            } else {
                if !key.is_empty() {
                    c.text(key, (x + w - 133, yy, 103, step), 12, SOFT, 0, true);
                }
                c.icon(0xe76c, (x + w - 34, yy, 21, step), 11, SOFT);
            }
            c.hit(r, a, name);
        }
        let foot = top + count * step + gap;
        if reset {
            let r = (x, foot + 3, w, 28);
            c.text(
                "Сбросить раздел",
                r,
                13,
                if c.hover == A::ResetSection(page) {
                    TEXT
                } else {
                    SOFT
                },
                0,
                true,
            );
            c.hit(r, A::ResetSection(page), "Сбросить раздел");
        } else if page == 16 {
            let value = privacy::agent(m.ua);
            let value = if value.is_empty() {
                "Стандартный User-Agent WebView2"
            } else {
                value
            };
            c.text(
                "Обнови страницу для применения. Сайт может задать свою политику.",
                (x, foot + 3, w, 24),
                12,
                SOFT,
                0,
                false,
            );
            if foot + 72 <= y + h {
                c.text(
                    "Запросы к сайтам · User-Agent",
                    (x, foot + 31, w, 21),
                    12,
                    TEXT,
                    1,
                    false,
                );
                let mut line = String::new();
                let mut yy = foot + 53;
                for word in value.split_ascii_whitespace().chain(std::iter::once("")) {
                    if line.len() + word.len() > (w / 7) as usize || word.is_empty() {
                        if yy + 18 <= y + h {
                            c.text(&line, (x, yy, w, 18), 12, SOFT, 0, false);
                        }
                        yy += 18;
                        line.clear();
                    }
                    line.push_str(word);
                    line.push(' ');
                }
            }
        } else if page == 12 {
            c.text(
                "Выключено — сайт использует разрешения WebView2.",
                (x, foot + 4, w, 26),
                12,
                SOFT,
                0,
                false,
            );
        }
        if let Some((k, (a, b, ww, hh))) = drop {
            let height = LISTS[k].len() as i32 * 32 + 8;
            let t = if b + hh + height + 6 <= y + h + 14 {
                b + hh + 4
            } else {
                (b - height - 4).max(y)
            };
            c.hits.retain(|&((x, y, w, h), _, _)| {
                x + w <= a || y + h <= t || x >= a + ww || y >= t + height
            });
            c.rect((a, t, ww, height), 9, 0xff494a51);
            c.rect((a + 1, t + 1, ww - 2, height - 2), 8, 0xff24252a);
            for (i, s) in LISTS[k].iter().enumerate() {
                let r = (a + 4, t + 4 + i as i32 * 32, ww - 8, 31);
                let act = A::SelectOption(k, i);
                c.text(
                    s,
                    (r.0 + 9, r.1, r.2 - 36, 31),
                    13,
                    c.hover_ink(act, WHITE),
                    0,
                    false,
                );
                if pick[k] == i {
                    c.icon(0xe73e, (r.0 + ww - 38, r.1, 22, 31), 14, ACC);
                }
                c.hit(r, act, s);
            }
        }
    }
}

struct Form<'a> {
    c: &'a mut Canvas,
    x: i32,
    y: i32,
    w: i32,
    step: i32,
}
impl Form<'_> {
    fn line(&mut self, idx: i32, title: &str, hint: &str, on: Option<bool>, action: A) {
        let (x, y, w, h) = (self.x, self.y + self.step * idx, self.w, self.step);
        let r = (x - 7, y + 1, w + 14, h - 2);
        let c = &mut self.c;
        if idx > 0 {
            c.rect((x, y, w, 1), 0, RULE);
        }
        let mid = y + h / 2;
        c.text(
            title,
            (x, mid - 22, w - 66, 24),
            15,
            c.hover_ink(action, 0xffe6e6e9),
            1,
            false,
        );
        c.text(hint, (x, mid + 1, w - 62, 21), 13, SOFT, 0, false);
        if let Some(b) = on {
            c.rect(
                (x + w - 44, mid - 11, 42, 22),
                11,
                if b { SELECT } else { 0xff686868 },
            );
            c.rect(
                (x + w - if b { 21 } else { 41 }, mid - 8, 16, 16),
                8,
                if b { 0xff1d344c } else { 0xffededed },
            );
        } else {
            c.icon(0xe76c, (x + w - 38, mid - 14, 32, 28), 14, SOFT);
        }
        c.hit(r, action, title);
    }
    fn choices(&mut self, title: &str, items: &[(&str, A)], selected: A) {
        let (x, y, w) = (self.x, self.y, self.w);
        self.c.text(title, (x, y, w, 26), 14, TEXT, 1, false);
        self.c.rect((x, y + 32, w, 39), 8, 0xff202020);
        for (i, (s, a)) in items.iter().enumerate() {
            let width = (w - 6) / items.len() as i32;
            let r = (x + 3 + width * i as i32, y + 35, width, 33);
            if *a == selected {
                self.c.rect(r, 6, ACC);
            }
            self.c.text(
                s,
                r,
                13,
                if *a == selected {
                    0xff152337
                } else {
                    self.c.hover_ink(*a, 0xffd0d0d0)
                },
                1,
                true,
            );
            self.c.hit(r, *a, s);
        }
        self.y += 84;
    }
}
impl App {
    pub fn settings_results(&self) -> Vec<usize> {
        let q = self.query.to_lowercase().replace('ё', "е");
        let keys = [
            "по умолчанию windows подсказки восстановить сохранять запуск выход",
            "сон усыплять колесо закрытие",
            "ширина вкладок панель значки",
            "поиск яндекс google duckduckgo часы время пояс дата угол размер",
            "защита история слежение блокировать реклама данные cookies",
            "chrome магазин установка",
            "цвет акцент тема масштаб портрета",
            "погода город отчет приватность",
            "создать имя аватар почта вход аккаунт синхронизация",
            "история загрузки пространства закладки",
            "версия лира lira",
            "движение волос сила ветра моргание звездопад скорость",
            "камера микрофон геолокация уведомления буфер обмена",
            "параметры браузера",
            "обои ссылки плитки классика группы оформление",
            "клавиши",
            "предпросмотр наведение вкладка плеер видео user-agent браузер referer chrome firefox safari android iphone http",
        ];
        if q.trim().is_empty() {
            return NAV.to_vec();
        }
        [0, 3, 6, 11, 4, 12, 13, 10, 2, 1, 5, 7, 9, 8, 14, 15, 16]
            .into_iter()
            .filter(|&i| {
                let s = format!("{} {}", ITEMS[i].0, keys[i]).to_lowercase();
                q.split_whitespace().all(|term| s.contains(term))
            })
            .collect()
    }
    pub fn settings(&self, c: &mut Canvas) {
        let page = self.pref_page.min(ITEMS.len() - 1);
        let (x, y) = (self.rail(), 86);
        let (_, _, w, h) = self.pop_rect();
        let sidebar = if w >= 800 { 220 } else { 191 };
        let m = &self.model;
        let left = x + sidebar + 14;
        let width = w - sidebar - 38;
        c.rect((x, y, w, h), 12, 0xff34353a);
        c.rect((x + 1, y + 1, w - 2, h - 2), 11, 0xff111215);
        let back = !self.pref_trail.is_empty();
        if back {
            c.button(
                A::PrefsBack,
                (x + 13, y + 9, 32, 32),
                0xe72b,
                "Предыдущий раздел",
                WHITE,
            );
        }
        c.text(
            "Настройки",
            (x + if back { 52 } else { 20 }, y + 6, w - 110, 40),
            19,
            TEXT,
            1,
            false,
        );
        c.button(
            A::Hide,
            (x + w - 47, y + 9, 32, 32),
            0xe711,
            "Закрыть настройки",
            WHITE,
        );
        c.rect((x + 2, y + 50, w - 4, 1), 0, 0xff25262b);
        c.rect((x + 16, y + 60, w - 32, 37), 9, 0xff212121);
        if self.preview {
            c.text(
                "Найти настройку",
                (x + 28, y + 60, w - 66, 37),
                14,
                SOFT,
                0,
                false,
            );
        }
        let results = self.settings_results();
        let grouped = self.query.trim().is_empty();
        let group_h = if h < 520 { 20 } else { 28 };
        let spacing = ((h - 114 - if grouped { 4 * group_h } else { 0 })
            / results.len().max(1) as i32)
            .clamp(18, 44);
        c.rect((x + 10, y + 106, sidebar - 12, h - 116), 11, 0xff191a1f);
        c.rect((x + sidebar + 5, y + 111, 1, h - 130), 0, 0xff292b32);
        let page = if self.query.trim().is_empty() {
            page
        } else if let Some(i) = results.first() {
            *i
        } else {
            c.text(
                "Ничего не найдено",
                (left, y + 126, width, 45),
                16,
                SOFT,
                0,
                true,
            );
            return;
        };
        let mut yy = y + 109;
        for (order, i) in results.into_iter().enumerate() {
            if grouped {
                let heading = match order {
                    0 => "БРАУЗЕР",
                    3 => "ВНЕШНИЙ ВИД",
                    6 => "ПРИВАТНОСТЬ",
                    9 => "СЛУЖЕБНЫЕ",
                    _ => "",
                };
                if !heading.is_empty() {
                    if order > 0 {
                        c.rect((x + 25, yy, sidebar - 44, 1), 0, 0xff30323a);
                    }
                    c.text(
                        heading,
                        (x + 26, yy, sidebar - 36, group_h),
                        if h < 520 { 10 } else { 11 },
                        0xff969ba9,
                        1,
                        false,
                    );
                    yy += group_h;
                }
            }
            let (name, code) = ITEMS[i];
            let a = A::Prefs(i);
            let r = (x + 16, yy, sidebar - 24, spacing - 2);
            let active = i == page || (grouped && !NAV.contains(&page) && i == 13);
            let fg = if active {
                c.rect(r, 7, 0xff303139);
                c.rect((r.0 + 1, r.1 + 4, 3, r.3 - 8), 2, ACC);
                ACC
            } else {
                c.hover_ink(a, WHITE)
            };
            c.icon(
                code,
                (x + 23, r.1, 26, r.3),
                if spacing < 28 { 13 } else { 15 },
                fg,
            );
            c.text(
                name,
                (x + 55, r.1, sidebar - 67, r.3),
                if spacing < 28 { 13 } else { 14 },
                if active { TEXT } else { fg },
                if active { 1 } else { 0 },
                false,
            );
            c.hit(r, a, name);
            yy += spacing;
        }
        c.text(
            ITEMS[page].0,
            (left, y + 104, width, 36),
            19,
            TEXT,
            1,
            false,
        );
        let area = h - 182;
        if matches!(page, 0 | 11..=16) || page == 3 && !m.look.classic {
            return self.option_cards(c, page, left, y + 145, width, h - 162);
        }
        let extra = if matches!(page, 0 | 1 | 2 | 3 | 7) {
            84
        } else {
            0
        };
        let rows = [3, 3, 4, 4, 5, 3, 1, 5, 5, 5, 1][page];
        let step = ((area - extra) / rows).clamp(44, 85);
        if page == 6 {
            if m.look.classic {
                self.color_settings(c, left, y + 145, width, area);
            } else {
                self.art_settings(c, left, y + 145, width, area);
            }
            return;
        }
        if page == 10 {
            let ph = (area - 116).clamp(106, 188);
            self.portrait(c, (left, y + 146, width, ph), true);
            c.text(
                concat!("Лира  ", env!("CARGO_PKG_VERSION")),
                (left + width / 2, y + 146, width / 2, ph),
                24,
                TEXT,
                1,
                true,
            );
            for (i, s) in [
                "Главная LIRA и новая иконка приложения",
                "Поиск по настройкам и четыре акцента",
                "Быстрые ссылки, заметки и выбор поисковика",
            ]
            .iter()
            .enumerate()
            {
                c.text(
                    s,
                    (left, y + 158 + ph + i as i32 * 30, width, 29),
                    14,
                    TEXT,
                    0,
                    false,
                );
            }
            c.text(
                "Версия установлена на этом компьютере",
                (left, y + h - 38, width, 24),
                13,
                SOFT,
                0,
                false,
            );
            return;
        }
        let mut f = Form {
            c,
            x: left,
            y: y + 145,
            w: width,
            step,
        };
        match page {
            1 => {
                f.choices(
                    "Усыплять неактивные вкладки через",
                    &[
                        ("1 мин", A::Delay(1)),
                        ("5 мин", A::Delay(5)),
                        ("15 мин", A::Delay(15)),
                        ("30 мин", A::Delay(30)),
                        ("Никогда", A::Delay(0)),
                    ],
                    A::Delay(m.sleep),
                );
                f.line(
                    0,
                    "Переключать вкладки колесом",
                    "Когда указатель находится на панели вкладок",
                    Some(m.wheel_tabs),
                    A::WheelTabs,
                );
                f.line(
                    1,
                    "Подтверждать закрытие браузера",
                    "Если открыто несколько сайтов",
                    Some(m.ask_close),
                    A::AskClose,
                );
                f.line(
                    2,
                    "Рабочие пространства",
                    "Создать, изменить или переместить пространство",
                    None,
                    A::Spaces,
                );
            }
            2 => {
                f.choices(
                    "Ширина вкладок",
                    &[
                        ("Обычные", A::TabWidth(0)),
                        ("Узкие", A::TabWidth(1)),
                        ("Широкие", A::TabWidth(2)),
                    ],
                    A::TabWidth(m.look.tab_width),
                );
                f.line(
                    0,
                    "Боковая панель",
                    "Закладки, загрузки, история и пространства",
                    Some(m.sidebar()),
                    A::SwitchRail,
                );
                f.line(
                    1,
                    "Плавное открытие",
                    "Анимация меню пространств и виджетов",
                    Some(m.motion),
                    A::Motion,
                );
                f.line(
                    2,
                    "Часы",
                    "Дата и время на главной странице",
                    Some(m.clock),
                    A::Clock,
                );
                f.line(
                    3,
                    "Значки на вкладках",
                    "Показывать значок сайта рядом с названием",
                    Some(m.tab_icons),
                    A::TabIcons,
                );
            }
            3 => {
                f.choices(
                    "Оформление",
                    &[("LIRA", A::Classic(false)), ("Классика", A::Classic(true))],
                    A::Classic(m.look.classic),
                );
                f.step = ((area - 168) / 3).clamp(43, 75);
                f.choices(
                    "Плиток в ряду",
                    &[
                        ("Авто", A::Columns(0)),
                        ("3", A::Columns(3)),
                        ("4", A::Columns(4)),
                        ("5", A::Columns(5)),
                        ("6", A::Columns(6)),
                        ("7", A::Columns(7)),
                        ("9", A::Columns(9)),
                    ],
                    A::Columns(m.look.columns),
                );
                f.line(
                    0,
                    "Обои и группы",
                    "Выбрать фон и настроить группы сайтов",
                    None,
                    A::Customize,
                );
                f.line(
                    1,
                    "Поле поиска",
                    "Показывать на главной странице",
                    Some(!m.look.hide_search),
                    A::ShowSearch,
                );
                f.line(
                    2,
                    "Быстрые ссылки",
                    "Показывать плитки сайтов",
                    Some(m.show_tiles),
                    A::ShowTiles,
                );
                return;
            }
            7 => {
                f.choices(
                    "Период отчёта о приватности",
                    &[
                        ("30 дней", A::Period(0)),
                        ("7 дней", A::Period(1)),
                        ("За день", A::Period(2)),
                    ],
                    A::Period(m.look.period),
                );
                f.line(
                    0,
                    "Погода",
                    "Прогноз от Open-Meteo на главной странице",
                    Some(m.weather),
                    A::ShowWeather,
                );
                f.line(1, "Город", &m.look.city.name, None, A::City);
                f.line(
                    2,
                    "Отчёт о приватности",
                    "Статистика блокировок и открытых вкладок",
                    Some(m.privacy_card),
                    A::ShowReport,
                );
                f.line(
                    3,
                    "Компактный вид",
                    "Уменьшить высоту виджетов",
                    Some(m.look.compact),
                    A::CompactWidgets,
                );
                f.line(
                    4,
                    "Сначала отчёт",
                    "Разместить отчёт слева от погоды",
                    Some(m.look.reverse),
                    A::SwapWidgets,
                );
            }
            8 => {
                f.line(
                    0,
                    &self.people.me.name,
                    "Имя, фотография и цвет аватара",
                    None,
                    A::EditPerson(false),
                );
                f.line(
                    1,
                    "Создать профиль",
                    "Сохранить текущие настройки для нового профиля",
                    None,
                    A::EditPerson(true),
                );
                f.line(
                    2,
                    "Все профили",
                    &format!("На этом компьютере — {}", self.people.others.len() + 1),
                    None,
                    A::Profiles,
                );
                f.line(
                    4,
                    "Почта и синхронизация",
                    "Войти по коду и перенести данные",
                    None,
                    A::Account,
                );
                let current = self.people.me.id == self.people.default;
                f.line(
                    3,
                    if current {
                        "Выбран при запуске"
                    } else {
                        "Запускать этот профиль"
                    },
                    if current {
                        "Для смены открой другой профиль"
                    } else {
                        "Использовать при запуске с ярлыка"
                    },
                    None,
                    if current {
                        A::Profiles
                    } else {
                        A::DefaultPerson
                    },
                );
            }
            9 => {
                for (i, (title, desc)) in [
                    ("Закладки", "Сохранённые ссылки"),
                    ("История", "Последние посещения"),
                    ("Загрузки", "Загруженные файлы"),
                    ("Поиск по вкладкам", "Все рабочие пространства"),
                    ("Пространства", "Создание и переключение"),
                ]
                .into_iter()
                .enumerate()
                {
                    f.line(
                        i as i32,
                        title,
                        desc,
                        Some(m.look.hidden & (1 << i) == 0),
                        A::RailItem(i),
                    );
                }
            }
            4 => {
                f.line(
                    0,
                    "Блокировать рекламу и трекеры",
                    "Использовать локальный список доменов",
                    Some(m.protect),
                    A::Protect,
                );
                f.line(
                    1,
                    "Строгая защита от слежения",
                    "Некоторые сайты могут работать некорректно",
                    Some(m.strict),
                    A::Strict,
                );
                f.line(
                    2,
                    "Сохранять историю",
                    "Посещённые сайты и недавно закрытые вкладки",
                    Some(m.remember),
                    A::Remember,
                );
                f.line(
                    3,
                    "Очистить историю Лиры",
                    "Удалить записи о посещениях и закрытых вкладках",
                    None,
                    A::Clear,
                );
                f.line(
                    4,
                    "Очистить данные сайтов",
                    "Удалить cookies, кеш и журнал WebView2",
                    None,
                    A::ClearData,
                );
            }
            _ => {
                f.line(
                    0,
                    "Мои расширения",
                    "Включить, отключить или удалить расширение",
                    None,
                    A::Extensions,
                );
                f.line(
                    1,
                    "Chrome Web Store",
                    "Перейти в магазин Google",
                    None,
                    A::WebStore,
                );
                f.line(
                    2,
                    "Другие способы установки",
                    "Локальный каталог и установка по ссылке",
                    None,
                    A::Catalog,
                );
            }
        }
        if area - extra < rows * 44 {
            return;
        }
        c.text(
            if page == 7 && !m.look.classic {
                "Виджеты доступны в оформлении «Классика»"
            } else if page == 9 && !m.sidebar() {
                "Включи панель в разделе «Интерфейс»"
            } else if page == 8 {
                "Профили хранятся на этом компьютере"
            } else {
                "Изменения сохраняются автоматически"
            },
            (left, y + h - 39, width, 25),
            12,
            SOFT,
            0,
            false,
        );
    }
}
