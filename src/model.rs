use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use url::Url;

#[derive(Clone, Debug, Deserialize, Serialize, Default)]
pub struct Link {
    pub title: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visited: Option<[u16; 5]>,
}
impl Link {
    pub fn new(title: &str, url: &str) -> Self {
        Self {
            title: title.into(),
            url: url.into(),
            visited: None,
        }
    }
    pub fn name(&self) -> &str {
        if self.title.is_empty() {
            if self.url.is_empty() {
                "Экспресс-панель"
            } else {
                &self.url
            }
        } else {
            &self.title
        }
    }
}
#[derive(Clone, Debug, Deserialize, Serialize, Default)]
pub struct Tab {
    pub id: u64,
    pub link: Link,
    pub pin: bool,
    pub keep: bool,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Space {
    pub title: String,
    pub icon: usize,
    pub color: usize,
    pub active: u64,
    pub tabs: Vec<Tab>,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Session {
    #[serde(default)]
    pub look: super::personalization::Look,
    #[serde(default)]
    pub pages: Vec<(String, Vec<Link>)>,
    #[serde(default)]
    pub group: usize,
    #[serde(default = "yes")]
    pub weather: bool,
    #[serde(default = "yes")]
    pub privacy_card: bool,
    #[serde(default)]
    pub blocked_days: Vec<(u64, u64, u64)>,
    #[serde(default)]
    pub style_revision: u8,
    #[serde(default)]
    pub background: usize,
    #[serde(default)]
    pub photo: String,
    #[serde(default = "yes")]
    pub show_tiles: bool,
    #[serde(default = "yes")]
    pub show_brand: bool,
    #[serde(default)]
    pub compact_tiles: bool,
    #[serde(default)]
    pub addons: Vec<String>,
    #[serde(default = "yes")]
    pub motion: bool,
    #[serde(default = "yes")]
    pub suggest: bool,
    #[serde(default)]
    pub start_home: bool,
    #[serde(default = "yes")]
    pub wheel_tabs: bool,
    #[serde(default)]
    pub ask_close: bool,
    #[serde(default = "yes")]
    pub clock: bool,
    #[serde(default = "yes")]
    pub tab_icons: bool,
    #[serde(default = "yes")]
    pub protect: bool,
    #[serde(default = "yes")]
    pub remember: bool,
    #[serde(default = "yes")]
    pub restore: bool,
    #[serde(default)]
    pub strict: bool,
    pub spaces: Vec<Space>,
    pub current: usize,
    pub seq: u64,
    pub closed: Vec<Tab>,
    pub history: Vec<Link>,
    pub marks: Vec<Link>,
    #[serde(default = "launchers")]
    pub launchers: Vec<Link>,
    pub dial: Vec<Link>,
    pub sleep: u64,
    #[serde(default)]
    pub hide_island: bool,
    #[serde(default)]
    pub hide_referer: bool,
    #[serde(default)]
    pub ua: usize,
    pub engine: usize,
    pub rail: bool,
}
fn launchers() -> Vec<Link> {
    [
        ("YouTube", "https://www.youtube.com/"),
        ("Telegram", "https://web.telegram.org/"),
        ("VK", "https://vk.com/"),
        ("GitHub", "https://github.com/"),
    ]
    .into_iter()
    .map(|(name, url)| Link::new(name, url))
    .collect()
}
impl Session {
    pub fn tiles(&self) -> &[Link] {
        if self.look.classic {
            &self.dial
        } else {
            &self.launchers
        }
    }
    pub fn tiles_mut(&mut self) -> &mut Vec<Link> {
        if self.look.classic {
            &mut self.dial
        } else {
            &mut self.launchers
        }
    }
    pub fn sidebar(&self) -> bool {
        if self.look.classic {
            self.rail
        } else {
            self.look.art_rail
        }
    }
}
fn yes() -> bool {
    true
}
impl Default for Session {
    fn default() -> Self {
        let mut m = Self {
            look: Default::default(),
            pages: vec![],
            group: 0,
            weather: true,
            privacy_card: true,
            blocked_days: vec![],
            style_revision: 0,
            background: 0,
            photo: String::new(),
            show_tiles: true,
            show_brand: true,
            compact_tiles: false,
            addons: vec![],
            motion: true,
            suggest: true,
            start_home: false,
            wheel_tabs: true,
            ask_close: false,
            clock: true,
            tab_icons: true,
            protect: true,
            remember: true,
            restore: true,
            strict: false,
            spaces: vec![],
            current: 0,
            seq: 0,
            closed: vec![],
            history: vec![],
            marks: vec![],
            launchers: launchers(),
            dial: vec![],
            sleep: 5,
            hide_island: false,
            hide_referer: false,
            ua: 0,
            engine: 0,
            rail: false,
        };
        for (icon, name) in ["Личное", "Работа", "Школа"].iter().enumerate() {
            m.create(name, icon, icon);
        }
        m.current = 0;
        for (name, url) in [
            ("Яндекс", "https://ya.ru/"),
            ("YouTube", "https://www.youtube.com/"),
            ("Почта", "https://mail.google.com/"),
            ("ВКонтакте", "https://vk.com/"),
            ("Telegram", "https://web.telegram.org/"),
            ("Диск", "https://drive.google.com/"),
            ("Таблицы", "https://docs.google.com/spreadsheets/"),
        ] {
            m.dial.push(Link::new(name, url));
        }
        m.upgrade_ui();
        m
    }
}
impl Session {
    pub fn upgrade_ui(&mut self) {
        if self.style_revision == 0 {
            if self.dial.iter().map(|l| l.title.as_str()).eq([
                "Яндекс",
                "YouTube",
                "Почта",
                "ВКонтакте",
                "Telegram",
                "Диск",
                "Таблицы",
            ]) && self.dial.iter().map(|l| l.url.as_str()).eq([
                "https://ya.ru/",
                "https://www.youtube.com/",
                "https://mail.google.com/",
                "https://vk.com/",
                "https://web.telegram.org/",
                "https://drive.google.com/",
                "https://docs.google.com/spreadsheets/",
            ]) {
                self.dial = vec![
                    Link::new("Vivaldi Browser", "https://vivaldi.com/"),
                    Link::new("Vivaldi Social", "https://social.vivaldi.net/"),
                    Link::new("Сообщество Vivaldi", "https://vivaldi.net/"),
                    Link::new("Яндекс", "https://ya.ru/"),
                    Link::new("AccuWeather", "https://www.accuweather.com/"),
                    Link::new("Хабр", "https://habr.com/"),
                    Link::new("Vivaldia Games", "https://vivaldi.com/bk/vivaldia-game"),
                    Link::new("Radio", "https://radio.vivaldi.net/"),
                ];
            }
            for (i, w) in self.spaces.iter_mut().enumerate() {
                if ["Личное", "Работа", "Школа"].get(i) == Some(&w.title.as_str()) && w.icon == i
                {
                    w.icon = [19, 1, 4][i];
                    w.color = 0;
                }
            }
            self.style_revision = 1;
        }
        if self.pages.is_empty() {
            self.pages = vec![
                ("Общие".into(), vec![]),
                (
                    "Покупки".into(),
                    vec![
                        Link::new("Яндекс Маркет", "https://market.yandex.ru/"),
                        Link::new("AliExpress", "https://aliexpress.com/"),
                    ],
                ),
                (
                    "Туризм".into(),
                    vec![
                        Link::new("Яндекс Путешествия", "https://travel.yandex.ru/"),
                        Link::new("Авиасейлс", "https://www.aviasales.ru/"),
                        Link::new("Booking.com", "https://www.booking.com/"),
                        Link::new("Trip.com", "https://www.trip.com/"),
                    ],
                ),
            ];
        }
        if self.group >= self.pages.len() {
            self.group = 0;
        }
    }
    pub fn group_to(&mut self, i: usize) {
        if i >= self.pages.len() || self.group == i {
            return;
        }
        std::mem::swap(&mut self.dial, &mut self.pages[self.group].1);
        self.group = i;
        std::mem::swap(&mut self.dial, &mut self.pages[i].1);
    }
    pub fn count_blocked(&mut self, day: u64, ads: u64, track: u64) {
        self.blocked_days
            .retain(|(d, _, _)| *d <= day && day - *d < 30);
        if ads + track == 0 {
            return;
        }
        if let Some((_d, a, t)) = self.blocked_days.iter_mut().find(|r| r.0 == day) {
            *a += ads;
            *t += track;
        } else {
            self.blocked_days.push((day, ads, track));
        }
    }
    pub fn here(&self) -> &Space {
        &self.spaces[self.current]
    }
    pub fn active(&self) -> u64 {
        self.here().active
    }
    pub fn current_tab(&self) -> &Tab {
        self.get(self.active()).unwrap()
    }
    pub fn pos(&self, id: u64) -> Option<(usize, usize)> {
        self.spaces
            .iter()
            .enumerate()
            .find_map(|(i, w)| w.tabs.iter().position(|t| t.id == id).map(|p| (i, p)))
    }
    pub fn get(&self, id: u64) -> Option<&Tab> {
        self.spaces
            .iter()
            .flat_map(|w| &w.tabs)
            .find(|t| t.id == id)
    }
    pub fn edit(&mut self, id: u64) -> Option<&mut Tab> {
        self.spaces
            .iter_mut()
            .flat_map(|w| &mut w.tabs)
            .find(|t| t.id == id)
    }
    pub fn create(&mut self, title: &str, icon: usize, color: usize) {
        self.current = self.spaces.len();
        self.spaces.push(Space {
            title: title.to_owned(),
            icon,
            color,
            tabs: vec![],
            active: 0,
        });
        self.add("", true);
    }
    pub fn add(&mut self, url: &str, activate: bool) -> u64 {
        self.seq += 1;
        let id = self.seq;
        let tab = Tab {
            id,
            link: Link::new("", url),
            ..Tab::default()
        };
        let w = &mut self.spaces[self.current];
        w.tabs.push(tab);
        if activate || w.active == 0 {
            w.active = id;
        }
        id
    }
    pub fn prepare_startup(&mut self, start_page: bool) {
        let start_page = start_page || self.start_home;
        let current = &self.current_tab().link.url;
        if current.is_empty() || (!start_page && !is_store_page(current)) {
            return;
        }
        // Keep every restored tab and stay in the selected workspace. A store tab
        // must never initiate navigation or receive focus on browser startup.
        let tabs = &self.here().tabs;
        let fallback = tabs
            .iter()
            .find(|t| t.link.url.is_empty())
            .or_else(|| {
                tabs.iter()
                    .rev()
                    .find(|t| !start_page && !is_store_page(&t.link.url))
            })
            .map(|t| t.id);
        if let Some(id) = fallback {
            self.select(id);
        } else {
            self.add("", true);
        }
    }
    pub fn open_shop(&mut self) {
        let existing = self
            .here()
            .tabs
            .iter()
            .find(|t| t.link.url == super::SHOP)
            .map(|t| t.id);
        if let Some(id) = existing {
            self.select(id);
        } else {
            self.add(super::SHOP, true);
        }
    }
    pub fn select(&mut self, id: u64) {
        if let Some((i, _)) = self.pos(id) {
            self.current = i;
            self.spaces[i].active = id;
        }
    }
    fn take(&mut self, id: u64) -> Option<Tab> {
        let (i, p) = self.pos(id)?;
        let w = &mut self.spaces[i];
        let tab = w.tabs.remove(p);
        if w.tabs.is_empty() {
            self.seq += 1;
            w.tabs.push(Tab {
                id: self.seq,
                ..Default::default()
            });
        }
        if id == w.active {
            w.active = w.tabs[p.min(w.tabs.len() - 1)].id;
        }
        Some(tab)
    }
    pub fn close(&mut self, id: u64) {
        if let Some(t) = self.take(id) {
            if self.remember && !t.link.url.is_empty() {
                self.closed.insert(0, t);
                self.closed.truncate(50);
            }
        }
    }
    pub fn undo(&mut self) {
        if !self.closed.is_empty() {
            let t = self.closed.remove(0);
            let w = &mut self.spaces[self.current];
            w.active = t.id;
            w.tabs.push(t);
            w.tabs.sort_by_key(|t| !t.pin);
        }
    }
    pub fn transfer(&mut self, id: u64, to: usize) {
        if to >= self.spaces.len() || self.pos(id).map(|p| p.0) == Some(to) {
            return;
        }
        if let Some(t) = self.take(id) {
            let w = &mut self.spaces[to];
            if w.tabs.len() == 1 && w.tabs[0].link.url.is_empty() && !w.tabs[0].pin {
                w.tabs.clear();
                w.active = id;
            }
            w.tabs.push(t);
            w.tabs.sort_by_key(|t| !t.pin);
        }
    }
    pub fn reorder(&mut self, src: u64, dst: u64) {
        if let (Some((a, p)), Some((b, q))) = (self.pos(src), self.pos(dst)) {
            if a != b {
                self.transfer(src, b);
                return;
            }
            let w = &mut self.spaces[a];
            let t = w.tabs.remove(p);
            w.tabs.insert(q, t);
            w.tabs.sort_by_key(|t| !t.pin);
        }
    }
    pub fn remove(&mut self, i: usize) {
        if self.spaces.len() < 2 || i >= self.spaces.len() {
            return;
        }
        let old = self.active();
        let w = self.spaces.remove(i);
        self.current = self.pos(old).map_or(i.saturating_sub(1), |p| p.0);
        let dest = &mut self.spaces[self.current];
        for t in w.tabs {
            if !t.link.url.is_empty() || t.pin {
                dest.tabs.push(t);
            }
        }
        dest.tabs.sort_by_key(|t| !t.pin);
    }
    pub fn swap(&mut self, i: usize, j: usize) {
        if i >= self.spaces.len() || j >= self.spaces.len() {
            return;
        }
        let id = self.active();
        self.spaces.swap(i, j);
        self.select(id);
    }
    pub fn pin(&mut self, id: u64) {
        if let Some((i, p)) = self.pos(id) {
            let w = &mut self.spaces[i];
            w.tabs[p].pin = !w.tabs[p].pin;
            w.tabs.sort_by_key(|t| !t.pin);
        }
    }
    pub fn visit(&mut self, id: u64) {
        if !self.remember {
            return;
        }
        if let Some(t) = self.get(id) {
            let mut l = t.link.clone();
            if !l.url.is_empty() {
                let t = super::dashboard::local();
                l.visited = Some([t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute]);
                self.history.retain(|v| v.url != l.url);
                self.history.insert(0, l);
                self.history.truncate(800);
            }
        }
    }
    pub fn bookmark(&mut self) {
        let l = self.current_tab().link.clone();
        if l.url.is_empty() {
            return;
        }
        if let Some(i) = self.marks.iter().position(|v| v.url == l.url) {
            self.marks.remove(i);
        } else {
            self.marks.insert(0, l);
        }
    }
    pub fn matches(&self, q: &str) -> Vec<(usize, u64)> {
        let s = q.trim().to_lowercase();
        let mut rows = Vec::new();
        for (i, w) in self.spaces.iter().enumerate() {
            for t in &w.tabs {
                if s.is_empty()
                    || w.title.to_lowercase().contains(&s)
                    || t.link.name().to_lowercase().contains(&s)
                    || t.link.url.to_lowercase().contains(&s)
                {
                    rows.push((i, t.id))
                }
            }
        }
        rows
    }
    fn valid(&self) -> bool {
        let mut ids = std::collections::HashSet::new();
        self.current < self.spaces.len()
            && self.seq < u64::MAX / 2
            && self.engine < 3
            && self.sleep <= 1440
            && self.spaces.iter().all(|w| {
                w.icon < super::workspace_icons::COUNT
                    && w.color < 8
                    && w.tabs.iter().any(|t| t.id == w.active)
            })
            && self
                .spaces
                .iter()
                .flat_map(|w| &w.tabs)
                .chain(&self.closed)
                .all(|t| {
                    t.id > 0
                        && t.id <= self.seq
                        && ids.insert(t.id)
                        && (t.link.url.is_empty()
                            || allowed(&t.link.url)
                            || super::documents::path(&t.link.url).is_some())
                })
    }
    pub fn load(dir: &Path) -> Self {
        for f in ["session.json", "previous.json"] {
            if let Some(m) = fs::read(dir.join(f))
                .ok()
                .and_then(|b| serde_json::from_slice::<Self>(&b).ok())
                .filter(|s| s.valid())
            {
                return m;
            }
        }
        Self::default()
    }
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        use std::io::Write;
        let tmp = dir.join("session.tmp");
        let path = dir.join("session.json");
        let mut file = fs::File::create(&tmp)?;
        let mut copy;
        let stored = if self.restore {
            self
        } else {
            copy = self.clone();
            for w in &mut copy.spaces {
                w.tabs = vec![Tab {
                    id: w.active,
                    ..Tab::default()
                }];
            }
            copy.closed.clear();
            &copy
        };
        file.write_all(&serde_json::to_vec(stored)?)?;
        file.sync_all()?;
        drop(file);
        if !self.restore || !self.remember {
            fs::copy(&tmp, dir.join("previous.json"))?;
        } else if path.exists()
            && fs::read(&path)
                .ok()
                .and_then(|b| serde_json::from_slice::<Self>(&b).ok())
                .is_some_and(|s| s.valid())
        {
            fs::copy(&path, dir.join("previous.json"))?;
        }
        fs::rename(tmp, path)
    }
}

fn is_store_page(s: &str) -> bool {
    let Ok(url) = Url::parse(s) else {
        return false;
    };
    match url.host_str() {
        Some("chromewebstore.google.com") => true,
        Some("chrome.google.com") => url.path().starts_with("/webstore"),
        Some("consent.google.com") => url.query_pairs().any(|(key, value)| {
            key == "continue"
                && Url::parse(&value)
                    .is_ok_and(|next| next.host_str() == Some("chromewebstore.google.com"))
        }),
        _ => false,
    }
}
pub fn allowed(s: &str) -> bool {
    Url::parse(s).is_ok_and(|u| {
        matches!(u.scheme(), "http" | "https")
            && u.has_host()
            && u.username().is_empty()
            && u.password().is_none()
    })
}
pub fn address(input: &str, engine: usize) -> Option<String> {
    let s = input.trim();
    if s.is_empty() || s.len() > 32768 || Path::new(s).is_absolute() && s.contains('\\') {
        return None;
    }
    if allowed(s) {
        return Some(Url::parse(s).ok()?.into());
    }
    let first = s.split(['/', '?', '#']).next()?;
    let local = first.split(':').next() == Some("localhost")
        || first.starts_with('[')
        || first
            .split(':')
            .next()
            .is_some_and(|x| x.parse::<std::net::Ipv4Addr>().is_ok());
    if !first.contains(char::is_whitespace)
        && !first.contains('@')
        && (local || first.contains('.'))
    {
        let a = format!("{}://{s}", if local { "http" } else { "https" });
        if allowed(&a) {
            return Some(Url::parse(&a).ok()?.into());
        }
    }
    if s.contains("://")
        || ["javascript:", "data:", "file:", "about:", "blob:"]
            .iter()
            .any(|p| s.to_lowercase().starts_with(p))
    {
        return None;
    }
    let mut url = Url::parse(
        [
            "https://yandex.ru/search/",
            "https://www.google.com/search",
            "https://duckduckgo.com/",
        ][engine],
    )
    .ok()?;
    url.query_pairs_mut()
        .append_pair(if engine == 0 { "text" } else { "q" }, s);
    Some(url.into())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migrate_to_portrait_theme() {
        let mut s = Session::default();
        s.create("Архив", 2, 3);
        s.add("https://example.org/", true);
        s.photo = "legacy.jpg".into();
        let mut old = serde_json::to_value(&s).unwrap();
        old.as_object_mut().unwrap().remove("launchers");
        old["look"] = serde_json::json!({"theme":3,"accent":2});
        let mut m: Session = serde_json::from_value(old.clone()).unwrap();
        assert!(m.valid() && !m.look.classic);
        assert_eq!(m.tiles().len(), 4);
        m.tiles_mut().remove(0);
        m.look.classic = true;
        assert_eq!(m.look.theme, 3);
        assert_eq!(m.photo, "legacy.jpg");
        let after = serde_json::to_value(&m).unwrap();
        for field in [
            "spaces", "current", "dial", "pages", "group", "marks", "history",
        ] {
            assert_eq!(old[field], after[field], "{field}");
        }
    }
    #[test]
    fn preferences_roundtrip() {
        let defaults = Session::default();
        let mut m = defaults.clone();
        m.clock = !m.clock;
        m.tab_icons = !m.tab_icons;
        m.rail = !m.rail;
        m.suggest = !m.suggest;
        m.wheel_tabs = !m.wheel_tabs;
        m.ask_close = !m.ask_close;
        m.start_home = !m.start_home;
        let fields = |s: &Session| {
            (
                s.clock,
                s.tab_icons,
                s.rail,
                s.suggest,
                s.wheel_tabs,
                s.ask_close,
                s.start_home,
            )
        };
        let mut saved = serde_json::to_value(&m).unwrap();
        let restored: Session = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(fields(&m), fields(&restored));
        for field in [
            "clock",
            "tab_icons",
            "suggest",
            "wheel_tabs",
            "ask_close",
            "start_home",
        ] {
            saved.as_object_mut().unwrap().remove(field);
        }
        let upgraded: Session = serde_json::from_value(saved).unwrap();
        assert_eq!(
            fields(&upgraded),
            fields(&Session {
                rail: m.rail,
                ..defaults
            })
        );
    }
    #[test]
    fn upgrade_from_1_0() {
        let mut old = Session::default();
        old.add("https://example.org/", true);
        let mut value = serde_json::to_value(&old).unwrap();
        for field in [
            "background",
            "photo",
            "show_brand",
            "show_tiles",
            "compact_tiles",
        ] {
            value.as_object_mut().unwrap().remove(field);
        }
        let new: Session = serde_json::from_value(value).unwrap();
        assert!(new.valid() && new.show_brand && new.show_tiles && !new.compact_tiles);
        assert_eq!(new.current_tab().link.url, "https://example.org/");
    }
    #[test]
    fn groups_and_days() {
        let mut s = Session::default();
        let orig = s.dial.len();
        s.group_to(1);
        s.dial.push(Link::new("Тест", "https://example.org/"));
        s.group_to(0);
        assert_eq!(s.dial.len(), orig);
        s.group_to(1);
        assert_eq!(s.dial.last().unwrap().title, "Тест");
        s.count_blocked(15, 1, 1);
        s.count_blocked(44, 0, 1);
        s.count_blocked(45, 2, 1);
        assert_eq!(s.blocked_days, [(44, 0, 1), (45, 2, 1)]);
    }
    #[test]
    fn address_bar() {
        assert_eq!(
            address("пример.рф", 1).unwrap(),
            "https://xn--e1afmkfd.xn--p1ai/"
        );
        assert_eq!(
            address("localhost:5000", 0).unwrap(),
            "http://localhost:5000/"
        );
        assert!(address("запрос & 123", 0).unwrap().ends_with("+%26+123"));
        for bad in [
            "javascript:alert(1)",
            "file:///tmp/x",
            "https://test:abc@evil.org",
            "data:text/html,hi",
            "",
        ] {
            assert!(address(bad, 0).is_none());
        }
    }
    #[test]
    fn persist_recover() {
        let p = std::env::temp_dir().join(format!("Lira-test-{}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        let mut s = Session::default();
        for _ in 0..250 {
            s.add("https://example.org", false);
        }
        s.create("Кружок", 5, 6);
        s.save(&p).unwrap();
        s.save(&p).unwrap();
        fs::write(p.join("session.json"), b"{").unwrap();
        let m = Session::load(&p);
        assert_eq!(m.here().title, "Кружок");
        assert_eq!(m.matches("example").len(), 250);
        for f in ["session.json", "previous.json"] {
            fs::remove_file(p.join(f)).unwrap();
        }
        fs::remove_dir(p).unwrap();
    }
    #[test]
    fn operations() {
        let mut s = Session::default();
        let a = s.active();
        let b = s.add("https://example.com", true);
        s.pin(b);
        assert_eq!(s.here().tabs[0].id, b);
        s.transfer(b, 1);
        assert_eq!(s.active(), a);
        s.select(b);
        s.swap(0, 1);
        assert_eq!(s.current, 0);
        s.remove(0);
        assert!(s.get(b).is_some());
        s.close(b);
        s.undo();
        assert_eq!(s.active(), b);
        assert!(s.valid());
    }
    #[test]
    fn startup_preserves_tabs_and_workspace_without_opening_store() {
        for url in [super::super::SHOP,"https://chromewebstore.google.com/detail/item/abc",
            "https://consent.google.com/m?continue=https%3A%2F%2Fchromewebstore.google.com%2Fcategory%2Fextensions"] {
            let mut s=Session{current:1,..Default::default()};
            let only=s.active();
            s.edit(only).unwrap().link.url=url.into();
            s.prepare_startup(false);
            assert_eq!(s.current,1);
            assert_eq!(s.get(only).unwrap().link.url,url);
            assert!(s.current_tab().link.url.is_empty());
            s.select(only);
            s.prepare_startup(false);
            assert_eq!(s.here().tabs.len(),2);
            let site=s.active();
            s.edit(site).unwrap().link.url="https://example.org/".into();
            s.select(only);
            s.prepare_startup(false);
            assert_eq!(s.active(),site);
            s.prepare_startup(true);
            assert_eq!(s.current,1);
            assert!(s.current_tab().link.url.is_empty());
            assert!(s.valid());
        }
    }
    #[test]
    fn shop_shortcut_reuses_tab_and_normal_sites_restore() {
        let mut s = Session::default();
        let id = s.add("https://example.org/?q=chromewebstore.google.com", true);
        s.prepare_startup(false);
        assert_eq!(s.active(), id);
        s.open_shop();
        let shop = s.active();
        s.select(id);
        s.open_shop();
        assert_eq!(s.active(), shop);
        assert_eq!(s.here().tabs.len(), 3);
    }
    #[test]
    fn last_tab() {
        let mut s = Session::default();
        for _ in 0..300 {
            s.close(s.active());
            assert!(s.valid());
        }
        s.remove(1);
        s.remove(1);
        s.remove(0);
        assert!(s.valid());
    }
}
