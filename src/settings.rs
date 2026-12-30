use super::*;
use Action as A;
const TEXT: u32 = 0xfff5f5f5;
const SOFT: u32 = 0xffb9b9b9;
const TILE: u32 = 0xff202127;
const TINT: u32 = 0xffc7b5ff;
fn toggle(c: &Canvas, right: i32, mid: i32, active: bool) {
    c.rect(
        (right - 38, mid - 10, 38, 20),
        10,
        if active { TINT } else { 0xff474853 },
    );
    c.rect(
        (right - if active { 17 } else { 35 }, mid - 7, 14, 14),
        7,
        if active { 0xff251d38 } else { TEXT },
    );
}
fn sidebar_width(w: i32) -> i32 {
    (w / 4).clamp(182, 238)
}
pub(super) fn search_box(w: i32) -> R {
    let sx = sidebar_width(w) + 66;
    (sx, 15, (w - sx - 70).min(540), 36)
}
pub const PAGE_COUNT: usize = 17;
const ITEMS: [(&str, u32); PAGE_COUNT] = [
    ("Общие", 0xe9e9),
    ("Вкладки", 0xe8a5),
    ("Интерфейс", 0xe8a7),
    ("Главная", 0xe80f),
    ("Защита", 0xea18),
    ("Расширения", 0xe74c),
    ("Оформление", 0xe790),
    ("Виджеты", 0xe753),
    ("Профили", 0xe77b),
    ("Боковая панель", 0xe700),
    ("О браузере", 0xe895),
    ("Анимации", 0xe768),
    ("Разрешения", 0xe72e),
    ("Данные сайтов", 0xe8b7),
    ("Быстрый доступ", 0xe8a9),
    ("Быстрые команды", 0xe756),
    ("Видео и сайты", 0xe714),
];
pub const NAV: [usize; PAGE_COUNT] = [0, 8, 1, 16, 6, 3, 2, 9, 7, 11, 4, 12, 13, 5, 14, 15, 10];
const SECTIONS: [(usize, &str); 4] = [
    (0, "Основные"),
    (4, "Внешний вид"),
    (10, "Приватность и доступ"),
    (14, "Инструменты"),
];
const CAPTIONS: [&str; PAGE_COUNT] = [
    "Открытие ссылок, подсказки и запуск браузера",
    "Память, переключение вкладок и рабочие пространства",
    "Размер вкладок и элементы окна",
    "Поисковая система, часы и быстрые действия",
    "Блокировка рекламы и защита от слежения",
    "Установка и управление дополнениями",
    "Цвета и фон стартовой страницы",
    "Погода и отчёт о приватности",
    "Локальные данные, имя и аватар",
    "Выберите инструменты для быстрого доступа",
    "Сведения об установленной версии",
    "Движение на главной странице и в меню",
    "Управление запросами от сайтов",
    "История посещений и хранилище браузера",
    "Вид стартовой страницы и избранные сайты",
    "Действия с клавиатуры",
    "Миниатюры вкладок и параметры запросов",
];
pub unsafe fn open_defaults(hwnd: HWND) {
    windows_sys::Win32::UI::Shell::ShellExecuteW(
        hwnd,
        wide("open").as_ptr(),
        wide("ms-settings:defaultapps?registeredAppUser=Lira").as_ptr(),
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
        let title;
        let mut group = None;
        let mut top = y;
        let reset = matches!(page, 3 | 11);
        let access;
        match page {
            0 => {
                let card = if h < 390 { 86 } else { 112 };
                c.rect((x, y, w, card), 14, 0xff302b3e);
                let wide = w >= 565;
                let tx = if wide { 67 } else { 16 };
                if wide {
                    c.rect((x + 15, y + card / 2 - 20, 40, 40), 13, 0xff453c5b);
                    c.icon(0xe774, (x + 15, y + card / 2 - 20, 40, 40), 21, TINT);
                }
                let bw = if w < 465 { 110 } else { 147 };
                let bx = x + w - bw - 56;
                let label = if w < 465 {
                    "Ссылки в Windows"
                } else {
                    "Браузер по умолчанию"
                };
                c.text(
                    label,
                    (x + tx, y + card / 2 - 26, bx - x - tx - 8, 28),
                    if wide { 18 } else { 15 },
                    TEXT,
                    1,
                    false,
                );
                c.text(
                    if self.default_browser.is_empty() {
                        "Ссылки HTTP и HTTPS"
                    } else {
                        &self.default_browser
                    },
                    (x + tx, y + card / 2 + 3, bx - x - tx - 4, 22),
                    13,
                    0xffccc4db,
                    0,
                    false,
                );
                let b = (bx, y + card / 2 - 18, bw, 36);
                c.rect(
                    b,
                    11,
                    if c.hover == A::WinDefault {
                        0xffdfd4ff
                    } else {
                        TINT
                    },
                );
                c.text("Выбрать Lira", b, 14, 0xff201a2a, 1, true);
                c.hit(b, A::WinDefault, "Выбрать браузер в параметрах Windows");
                c.button(
                    A::CheckDefault,
                    (x + w - 47, y + card / 2 - 16, 32, 32),
                    0xe72c,
                    "Проверить браузер по умолчанию",
                    TEXT,
                );
                top += card + if h < 390 { 7 } else { 19 };
                title = "Адресная строка";
                group = Some((1, "Запуск и завершение работы"));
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
                title = "История и восстановление";
                group = Some((2, "Удаление данных"));
                rows.extend([
                    (
                        "Сохранять историю посещений",
                        A::Remember,
                        Some(m.remember),
                        "",
                    ),
                    (
                        "Сохранять вкладки при выходе",
                        A::Restore,
                        Some(m.restore),
                        "",
                    ),
                    ("Очистить историю Lira", A::Clear, None, ""),
                    (
                        "Удалить cookies, кеш и журнал WebView2",
                        A::ClearData,
                        None,
                        "",
                    ),
                ]);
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
                    ("Открыть файл", A::OpenDocument, None, "Ctrl+O"),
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
        let title_height = if h < 390 { 23 } else { 35 };
        if !title.is_empty() {
            c.text(title, (x + 2, top, w - 4, title_height), 13, SOFT, 1, false);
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
        let step = ((y + h - top - gap - if reset { 32 } else { 0 }) / count).min(if page == 0 {
            78
        } else {
            62
        });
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
        c.rect((x, top, w, split * step), 11, TILE);
        if let Some((n, name)) = group {
            c.text(
                name,
                (x + 2, top + n * step + 4, w - 2, gap - 4),
                13,
                SOFT,
                1,
                false,
            );
            c.rect((x, top + n * step + gap, w, (count - n) * step), 11, TILE);
        }
        for (i, (name, a, on, key)) in rows.into_iter().enumerate() {
            let i = i as i32;
            let yy = top + i * step + if i >= split { gap } else { 0 };
            let r = (x + 3, yy + 1, w - 6, step - 2);
            if i > 0 && i != split {
                c.rect((x + 15, yy, w - 30, 1), 0, 0xff32333c);
            }
            if c.hover == a {
                c.rect(r, 9, 0xff2a2b33);
            }
            let details = match a {
                A::SuggestEnabled => "Показывать варианты запроса в адресной строке",
                A::Restore => "Восстанавливать рабочие пространства и открытые страницы",
                A::StartHome => "При запуске показывать главную страницу",
                A::AskClose => "Запрашивать подтверждение перед выходом из Lira",
                _ => "",
            };
            let hint = step >= 51 && !details.is_empty();
            if hint {
                c.text(
                    details,
                    (x + 16, yy + step / 2, w - 86, 22),
                    13,
                    SOFT,
                    0,
                    false,
                );
            }
            let ww = (w * 44 / 100).min(220);
            let dd = matches!(a, A::SelectMenu(_));
            c.text(
                name,
                (
                    x + 16,
                    yy - if hint { 10 } else { 0 },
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
                if hint { 1 } else { 0 },
                false,
            );
            if let Some(v) = on {
                toggle(c, x + w - 16, yy + step / 2, v);
            } else if let A::SelectMenu(k) = a {
                let r = (
                    x + w - ww - 13,
                    yy + (step - 34).max(4) / 2,
                    ww,
                    (step - 4).min(34),
                );
                c.rect(r, 7, 0xff15161c);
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
        let r = (x, y + 1, w, h - 3);
        let c = &mut self.c;
        c.rect(r, 10, if c.hover == action { 0xff2a2b33 } else { TILE });
        let mid = y + h / 2;
        c.text(title, (x + 15, mid - 22, w - 83, 24), 15, TEXT, 1, false);
        c.text(hint, (x + 15, mid, w - 83, 21), 13, SOFT, 0, false);
        if let Some(b) = on {
            toggle(c, x + w - 16, mid, b);
        } else {
            c.icon(0xe76c, (x + w - 45, mid - 14, 32, 28), 14, SOFT);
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
                self.c.rect(r, 7, TINT);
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
            "защита слежение блокировать реклама",
            "chrome магазин установка",
            "цвет акцент тема масштаб портрета",
            "погода город отчет приватность",
            "создать имя аватар почта вход аккаунт синхронизация",
            "история загрузки пространства закладки",
            "обновления версия лира lira",
            "движение волос сила ветра моргание звездопад скорость",
            "камера микрофон геолокация уведомления буфер обмена",
            "история очистить cookies кеш посещения",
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
        let side = sidebar_width(w);
        let m = &self.model;
        let inset = if w >= 850 { 28 } else { 18 };
        let left = x + side + inset;
        let width = w - side - 2 * inset;
        c.rect((x, y, w, h), 16, 0xff3a3b43);
        c.rect((x + 1, y + 1, w - 2, h - 2), 15, 0xff131419);
        c.rect((x + 1, y + 1, side, h - 2), 15, 0xff1b1c22);
        c.rect((x + side - 16, y + 1, 17, h - 2), 0, 0xff1b1c22);
        c.rect((x + side, y + 1, 1, h - 2), 0, 0xff303038);
        c.logo(x + 18, y + 18, 29);
        c.text(
            "Настройки",
            (x + 56, y + 10, side - 62, 45),
            18,
            TEXT,
            1,
            false,
        );
        let (sx, sy, sw, sh) = search_box(w);
        let back = (x + side + 18, y + 16, 33, 33);
        if self.pref_trail.is_empty() {
            c.icon(0xe72b, back, 15, 0xff5d5e6b)
        } else {
            c.button(A::PrefsBack, back, 0xe72b, "Предыдущий раздел", WHITE);
        }
        c.rect((x + sx, y + sy, sw, sh), 12, 0xff212121);
        c.icon(0xe721, (x + sx + 3, y + sy, 34, sh), 15, SOFT);
        if self.preview {
            c.text(
                "Поиск по настройкам",
                (x + sx + 38, y + sy, sw - 50, sh),
                14,
                SOFT,
                0,
                false,
            );
        }
        c.button(
            A::Hide,
            (x + w - 50, y + 16, 33, 33),
            0xe711,
            "Закрыть настройки",
            WHITE,
        );
        let results = self.settings_results();
        let grouped = self.query.trim().is_empty();
        let page = if grouped {
            page
        } else if let Some(i) = results.first() {
            *i
        } else {
            c.icon(0xe721, (left, y + h / 2 - 60, width, 40), 29, TINT);
            c.text(
                "Ничего не найдено",
                (left, y + h / 2 - 13, width, 32),
                19,
                TEXT,
                1,
                true,
            );
            c.text(
                "Попробуйте другое название или очистите поиск",
                (left, y + h / 2 + 20, width, 24),
                13,
                SOFT,
                0,
                true,
            );
            return;
        };
        let group_h = if !grouped {
            0
        } else if h >= 640 {
            29
        } else if h >= 570 {
            22
        } else if h >= 445 {
            5
        } else {
            0
        };
        let spacing = ((h - 71 - 4 * group_h) / results.len() as i32).min(38);
        let mut yy = y + 61;
        for (order, i) in results.into_iter().enumerate() {
            if grouped {
                if let Some((_, label)) = SECTIONS.iter().find(|(n, _)| *n == order) {
                    if group_h >= 22 {
                        c.text(
                            label,
                            (x + 22, yy, side - 30, group_h),
                            12,
                            0xffa4a4b4,
                            1,
                            false,
                        );
                    } else if group_h > 0 && order != 0 {
                        c.rect((x + 20, yy + 1, side - 40, 1), 0, 0xff34353e);
                    }
                    yy += group_h;
                }
            }
            let a = A::Prefs(i);
            let r = (x + 10, yy, side - 20, spacing - 1);
            let active = i == page;
            let (name, icon) = ITEMS[i];
            if active || c.hover == a {
                c.rect(r, 8, if active { 0xff373144 } else { 0xff292a33 });
            }
            let ink = if active {
                TINT
            } else {
                c.hover_ink(a, 0xffdddde5)
            };
            c.icon(
                icon,
                (x + 14, yy, 30, r.3),
                if spacing < 25 { 13 } else { 15 },
                ink,
            );
            c.text(
                name,
                (x + 48, yy, side - 59, r.3),
                if side < 200 || spacing < 25 { 13 } else { 14 },
                ink,
                if active { 1 } else { 0 },
                false,
            );
            c.hit(r, a, name);
            yy += spacing;
        }
        let compact = h < 570;
        c.text(
            ITEMS[page].0,
            (left, y + if compact { 58 } else { 69 }, width, 36),
            if compact { 21 } else { 25 },
            TEXT,
            1,
            false,
        );
        if !compact {
            c.text(
                CAPTIONS[page],
                (left, y + 104, width, 22),
                14,
                0xffabaaba,
                0,
                false,
            );
        }
        let shift = if compact { 43 } else { 0 };
        let (y, h) = (y - shift, h + shift);
        let area = h - 165;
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
            c.rect((left, y + 145, width, 112), 14, 0xff302b3e);
            c.logo(left + 21, y + 169, 64);
            c.text(
                "Lira",
                (left + 105, y + 166, width - 120, 40),
                28,
                TEXT,
                1,
                false,
            );
            c.text(
                concat!("Версия ", env!("CARGO_PKG_VERSION")),
                (left + 105, y + 205, width - 120, 25),
                15,
                TINT,
                0,
                false,
            );
            for (i, (k, value)) in [
                ("Интерфейс", "Rust"),
                ("Отображение сайтов", "Microsoft Edge WebView2"),
                ("Платформа", "Windows • x64"),
            ]
            .into_iter()
            .enumerate()
            {
                let t = y + 273 + 49 * i as i32;
                c.rect((left, t, width, 46), 10, TILE);
                c.text(k, (left + 14, t, width / 2 - 14, 46), 14, SOFT, 0, false);
                c.text(
                    value,
                    (left + width / 2, t, width / 2 - 8, 46),
                    14,
                    TEXT,
                    1,
                    false,
                );
            }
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
                    "Ограничивать HTTP Referer",
                    "Сократить передачу адреса предыдущей страницы",
                    Some(m.hide_referer),
                    A::Referer,
                );
                f.line(
                    3,
                    "Разрешения",
                    "Камера, микрофон, уведомления и геолокация",
                    None,
                    A::Prefs(12),
                );
                f.line(
                    4,
                    "Данные сайтов",
                    "История, cookies и кеш браузера",
                    None,
                    A::Prefs(13),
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
