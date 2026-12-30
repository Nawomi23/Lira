use super::*;
use serde::Deserialize;
use std::sync::mpsc::{self, Receiver};
use windows_sys::Win32::Networking::WinHttp::*;
#[derive(Deserialize)]
pub struct Forecast {
    time: String,
    temperature_2m: f64,
    apparent_temperature: f64,
    precipitation: f64,
    wind_speed_10m: f64,
    weather_code: i32,
}
struct Handle(*mut std::ffi::c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}
fn fetch(host: &str, path: &str) -> Option<serde_json::Value> {
    unsafe {
        let s = Handle(WinHttpOpen(
            wide("Lira/1.10.7").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ));
        if s.0.is_null() {
            return None;
        }
        WinHttpSetTimeouts(s.0, 3000, 3500, 3500, 5000);
        let c = Handle(WinHttpConnect(s.0, wide(host).as_ptr(), 443, 0));
        if c.0.is_null() {
            return None;
        }
        let q = Handle(WinHttpOpenRequest(
            c.0,
            wide("GET").as_ptr(),
            wide(path).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ));
        if q.0.is_null()
            || WinHttpSendRequest(q.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(q.0, null_mut()) == 0
        {
            return None;
        }
        let mut bytes = vec![];
        let mut buf = [0u8; 4096];
        loop {
            let mut n = 0;
            if WinHttpReadData(q.0, buf.as_mut_ptr().cast(), 4096, &mut n) == 0 {
                return None;
            }
            if n == 0 {
                break;
            }
            bytes.extend_from_slice(&buf[..n as usize]);
            if bytes.len() > 65536 {
                return None;
            }
        }
        serde_json::from_slice(&bytes).ok()
    }
}

#[derive(Clone, Debug, Deserialize, serde::Serialize, PartialEq)]
pub struct City {
    pub name: String,
    latitude: f64,
    longitude: f64,
    #[serde(default)]
    admin1: String,
    #[serde(default)]
    admin2: String,
    #[serde(default)]
    country: String,
}
impl Default for City {
    fn default() -> Self {
        Self {
            name: "Москва".into(),
            latitude: 55.75,
            longitude: 37.62,
            admin1: String::new(),
            admin2: String::new(),
            country: "Россия".into(),
        }
    }
}
impl City {
    fn valid(&self) -> bool {
        self.latitude.abs() <= 90.
            && self.longitude.abs() <= 180.
            && !self.name.is_empty()
            && self.name.chars().count() <= 96
    }
}
fn get(city: &City) -> Option<Forecast> {
    if !city.valid() {
        return None;
    }
    let path=format!("/v1/forecast?latitude={:.4}&longitude={:.4}&current=temperature_2m,apparent_temperature,precipitation,weather_code,wind_speed_10m&wind_speed_unit=ms&timezone=auto",city.latitude,city.longitude);
    let mut v = fetch("api.open-meteo.com", &path)?;
    serde_json::from_value(v["current"].take()).ok()
}
fn find_cities(term: &str) -> Option<Vec<City>> {
    let q = url::form_urlencoded::byte_serialize(term.as_bytes()).collect::<String>();
    let v = fetch(
        "geocoding-api.open-meteo.com",
        &format!("/v1/search?name={q}&count=5&language=ru&format=json"),
    )?;
    if v.get("error").is_some() {
        return None;
    }
    Some(
        v["results"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|row| serde_json::from_value::<City>(row.clone()).ok())
            .filter(City::valid)
            .take(5)
            .collect(),
    )
}
impl Dashboard {
    pub fn reset_location(&mut self) {
        self.forecast = None;
        self.last = None;
        self.pending = None;
    }
    pub fn cancel_search(&mut self) {
        self.searching = None;
        self.cities.clear();
        self.hint.clear();
    }
    pub fn choice(&self, i: usize) -> Option<City> {
        self.cities.get(i).cloned()
    }
    pub fn search(&mut self, text: &str) {
        self.cancel_search();
        let term = text.trim().to_owned();
        if !(2..=80).contains(&term.chars().count()) {
            self.hint = "Введи название города от 2 до 80 символов".into();
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.searching = Some(rx);
        self.hint = "Идёт поиск…".into();
        std::thread::spawn(move || {
            let _ = tx.send(find_cities(&term));
        });
    }
}

#[derive(Default)]
pub struct Dashboard {
    cities: Vec<City>,
    searching: Option<Receiver<Option<Vec<City>>>>,
    hint: String,
    pub forecast: Option<Forecast>,
    pending: Option<Receiver<Option<Forecast>>>,
    last: Option<Instant>,
    minute: u16,
    pub tracked: std::rc::Rc<Cell<u64>>,
    total: u64,
    tracks: u64,
}
pub fn local() -> SYSTEMTIME {
    unsafe {
        let mut s = SYSTEMTIME::default();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut s);
        s
    }
}
impl App {
    pub fn dashboard_tick(&mut self) {
        let d = &mut self.dash;
        let mut draw = false;
        if let Some(rx) = &d.searching {
            if let Ok(result) = rx.try_recv() {
                d.searching = None;
                d.hint = if result.is_none() {
                    "Нет ответа от сервиса погоды".into()
                } else {
                    "Ничего не найдено".into()
                };
                d.cities = result.unwrap_or_default();
                if self.panel == Action::City {
                    self.pop_hits.clear();
                    unsafe {
                        InvalidateRect(self.popup, null(), 0);
                    }
                }
            }
        }
        let n = self.counter.get();
        let t = d.tracked.get();
        let today = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
            / 86400;
        if n != d.total
            || self
                .model
                .blocked_days
                .iter()
                .any(|r| r.0 > today || today - r.0 >= 30)
        {
            let tr = t.saturating_sub(d.tracks);
            self.model
                .count_blocked(today, n.saturating_sub(d.total).saturating_sub(tr), tr);
            d.total = n;
            d.tracks = t;
            self.dirty = true;
            draw = self.model.current_tab().link.url.is_empty();
        }
        let minute = local().wMinute;
        if d.minute != minute {
            d.minute = minute;
            draw = true;
        }
        if self.model.weather
            && self.model.look.classic
            && self.model.group == 0
            && self.model.current_tab().link.url.is_empty()
            && !self.preview
            && !cfg!(feature = "smoke")
        {
            if let Some(rx) = &d.pending {
                if let Ok(data) = rx.try_recv() {
                    if data.is_some() {
                        d.forecast = data;
                    }
                    d.pending = None;
                    draw = true;
                }
            } else if d.last.is_none_or(|x| {
                x.elapsed().as_secs() > if d.forecast.is_none() { 180 } else { 1800 }
            }) {
                let (tx, rx) = mpsc::channel();
                d.pending = Some(rx);
                d.last = Some(Instant::now());
                let city = self.model.look.city.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(get(&city));
                });
            }
        }
        if draw {
            self.redraw();
        }
    }
    pub fn refresh_weather(&mut self) {
        self.dash.last = None;
        self.dashboard_tick();
        self.redraw();
    }

    pub fn city_popup(&self, c: &mut Canvas) {
        let x = self.rail();
        let y = 86;
        let (_, _, w, h) = self.pop_rect();
        c.rect((x, y, w, h), 10, 0xff535660);
        c.rect((x + 1, y + 1, w - 2, h - 2), 9, BG);
        c.text(
            "Город для погоды",
            (x + 20, y + 11, w - 80, 34),
            18,
            WHITE,
            1,
            false,
        );
        c.button(
            Action::Hide,
            (x + w - 45, y + 10, 34, 32),
            0xe711,
            "Закрыть",
            WHITE,
        );
        c.rect((x + 18, y + 54, w - 121, 40), 8, 0xff212121);
        let r = (x + w - 94, y + 54, 76, 40);
        c.rect(r, 8, ACC);
        c.text("Найти", r, 14, 0xff172332, 1, true);
        c.hit(r, Action::FindCity, "Найти город");
        c.text(
            "Поиск по названию через Open-Meteo",
            (x + 21, y + 98, w - 36, 26),
            12,
            DIM,
            0,
            false,
        );
        if self.dash.cities.is_empty() {
            let hint = if self.dash.hint.is_empty() {
                format!("Сейчас выбран город — {}", self.model.look.city.name)
            } else {
                self.dash.hint.clone()
            };
            c.text(&hint, (x + 20, y + 187, w - 40, 41), 14, DIM, 0, true);
        }
        for (i, p) in self.dash.cities.iter().enumerate() {
            let a = Action::PickCity(i);
            let t = y + 128 + i as i32 * 53;
            let r = (x + 12, t, w - 24, 51);
            c.icon(0xe707, (x + 20, t, 32, 51), 16, ACC);
            c.text(
                &p.name,
                (x + 59, t + 2, w - 86, 24),
                14,
                c.hover_ink(a, WHITE),
                1,
                false,
            );
            let mut detail = [&p.admin2, &p.admin1, &p.country]
                .into_iter()
                .filter(|s| !s.is_empty())
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(", ");
            if self.dash.cities.iter().enumerate().any(|(j, q)| {
                i != j
                    && q.name == p.name
                    && q.admin1 == p.admin1
                    && q.admin2 == p.admin2
                    && q.country == p.country
            }) {
                detail = format!("{:.3}, {:.3}  ·  {}", p.latitude, p.longitude, detail);
            }
            c.text(&detail, (x + 59, t + 24, w - 86, 22), 12, DIM, 0, false);
            c.hit(r, a, &p.name);
        }
    }
    fn widget_header(&self, c: &mut Canvas, x: i32, y: i32, w: i32, weather: bool) {
        let h = self.widget_height();
        let title = if weather {
            "Погода"
        } else {
            "Приватность"
        };
        c.rect((x, y, w, h), 14, 0xee1b1e24);
        c.icon(
            if weather { 0xe753 } else { 0xea18 },
            (x + 14, y + 8, 26, 28),
            16,
            if weather { 0xffacd6ff } else { 0xff88dbc7 },
        );
        c.text(title, (x + 47, y + 7, 120, 30), 14, 0xffeef2fb, 1, false);
        if !weather {
            c.text(
                match self.model.look.days() {
                    1 => "За день",
                    7 => "За 7 дней",
                    _ => "За 30 дней",
                },
                (x + 160, y + 9, w - 209, 26),
                12,
                0xffaeb9ca,
                0,
                true,
            );
        }
        c.button(
            Action::WidgetMenu(weather),
            (x + w - 44, y + 7, 32, 28),
            0xe712,
            "Меню виджета",
            WHITE,
        );
    }
    pub fn widget_height(&self) -> i32 {
        if self.model.look.compact || self.h < 655 {
            122
        } else {
            190
        }
    }
    pub fn show_weather(&self, c: &mut Canvas, x: i32, y: i32, w: i32) {
        self.widget_header(c, x, y, w, true);
        let compact = self.widget_height() == 122;
        let h = self.widget_height();
        let col = 0xfff0f3f9;
        let soft = 0xffb3becd;
        let city = &self.model.look.city.name;
        if let Some(f) = &self.dash.forecast {
            let sym = match f.weather_code {
                0 | 1 => 0xe706,
                51..=67 | 80..=82 => 0xe9c4,
                71..=77 | 85 | 86 => 0xe9c8,
                _ => 0xe753,
            };
            c.icon(
                sym,
                (x + 17, y + 44, 44, 45),
                30,
                if f.weather_code < 2 {
                    0xffffcd63
                } else {
                    0xffbddfff
                },
            );
            c.text(
                &format!("{:.0}°", f.temperature_2m),
                (x + 69, y + 39, 88, 52),
                34,
                col,
                1,
                false,
            );
            c.text(city, (x + 152, y + 40, w - 166, 28), 18, col, 1, false);
            c.text(
                &format!("Ощущается как {:.0}°", f.apparent_temperature),
                (x + 152, y + 66, w - 166, 23),
                13,
                soft,
                0,
                false,
            );
            if !compact {
                c.rect((x + 18, y + 101, w - 36, 1), 0, 0x24ffffff);
                for (i, (name, value)) in [
                    ("Осадки", format!("{:.1} мм", f.precipitation)),
                    ("Ветер", format!("{:.1} м/с", f.wind_speed_10m)),
                ]
                .into_iter()
                .enumerate()
                {
                    let l = x + 19 + i as i32 * (w / 2);
                    c.text(name, (l, y + 108, 70, 26), 13, soft, 0, false);
                    c.text(&value, (l + 65, y + 108, w / 2 - 89, 26), 14, col, 1, false);
                }
                let date = f
                    .time
                    .get(0..10)
                    .unwrap_or_default()
                    .split('-')
                    .rev()
                    .take(2)
                    .collect::<Vec<_>>()
                    .join(".");
                c.text(
                    &format!("Прогноз на {date}"),
                    (x + 19, y + 132, w - 36, 22),
                    12,
                    soft,
                    0,
                    false,
                );
            }
            c.text(
                &format!("Данные на {}", f.time.get(11..16).unwrap_or("—")),
                (x + w - 133, y + h - 30, 120, 22),
                12,
                soft,
                0,
                false,
            );
        } else {
            c.text(city, (x + 19, y + 40, w - 36, 27), 18, col, 1, false);
            c.text(
                if self.dash.pending.is_some() || self.dash.last.is_none() {
                    "Загрузка прогноза…"
                } else {
                    "Прогноз временно недоступен"
                },
                (x + 19, y + 65, w - 36, 24),
                13,
                soft,
                0,
                false,
            );
        }
        c.text(
            "Open-Meteo",
            (x + 19, y + h - 30, 156, 22),
            12,
            soft,
            0,
            false,
        );
    }
    pub fn show_report(&self, c: &mut Canvas, x: i32, y: i32, w: i32) {
        self.widget_header(c, x, y, w, false);
        let days = self.model.look.days();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
            / 86400;
        let (ad, tr) = self
            .model
            .blocked_days
            .iter()
            .filter(|r| r.0 <= now && now - r.0 < days)
            .fold((0u64, 0u64), |(a, b), r| {
                (a.saturating_add(r.1), b.saturating_add(r.2))
            });
        let total = ad.saturating_add(tr);
        let count = |v: u64| {
            if v >= 1000000 {
                format!("{:.1} млн", v as f64 / 1000000.)
            } else if v >= 10000 {
                format!("{:.1} тыс.", v as f64 / 1000.)
            } else {
                v.to_string()
            }
        };
        c.text(
            &count(total),
            (x + 18, y + 38, 118, 46),
            29,
            0xfff2f6fd,
            1,
            false,
        );
        let dx = if total < 1000 { 88 } else { 142 };
        c.text(
            "запросов заблокировано",
            (x + dx, y + 45, w - dx - 12, 32),
            14,
            WHITE,
            0,
            false,
        );
        let compact = self.widget_height() == 122;
        if !compact {
            let bar = w - 36;
            c.rect(
                (x + 18, y + 91, bar, 6),
                3,
                if total > 0 { 0xff90b7fc } else { 0xff434854 },
            );
            if tr > 0 {
                c.rect(
                    (
                        x + 18,
                        y + 91,
                        (bar as f64 * tr as f64 / total as f64).round() as i32,
                        6,
                    ),
                    3,
                    0xff88dbc7,
                );
            }
            let active = self.views.values().filter(|v| !v.asleep).count();
            let tabs: usize = self.model.spaces.iter().map(|s| s.tabs.len()).sum();
            c.rect((x + 18, y + 143, w - 36, 1), 0, 0x24ffffff);
            c.text(
                &format!("Активных страниц  {active}     ·     Вкладок  {tabs}"),
                (x + 18, y + 151, w - 36, 25),
                12,
                0xffb3becd,
                0,
                false,
            );
        }
        let t = if compact { y + 82 } else { y + 108 };
        for (i, (name, n, color)) in [("Трекеры", tr, 0xff88dbc7), ("Реклама", ad, 0xff90b7fc)]
            .into_iter()
            .enumerate()
        {
            let l = x + 19 + i as i32 * (w / 2 - 4);
            c.rect((l, t + 9, 8, 8), 4, color);
            c.text(
                &format!("{name}  {}", count(n)),
                (l + 15, t, w / 2 - 37, 26),
                13,
                WHITE,
                0,
                false,
            );
        }
    }
}
pub fn preview_weather() -> Option<Forecast> {
    get(&City::default())
}
