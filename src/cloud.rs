//! Optional Supabase sync. Sessions live only in this process.
use super::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::mpsc::{self, Receiver};
use windows_sys::Win32::Networking::WinHttp::*;
use Action as A;
type Res<T> = Result<T, &'static str>;
const MAX: usize = 2_000_000;
const INVALID: &str = "Не удалось проверить ответ сервера";
const OFFLINE: &str = "Сервер недоступен. Проверь подключение";
const EXPIRED: &str = "Сеанс истёк. Войди ещё раз";
#[derive(Serialize, Deserialize, Clone)]
struct Config {
    project: String,
    key: String,
}
impl Config {
    fn parse(s: &str) -> Option<Self> {
        let mut words = s.split_whitespace();
        let project = words.next()?;
        let key = words.next()?;
        if words.next().is_some()
            || project.len() != 20
            || !project
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            || !key.starts_with("sb_publishable_")
            || !(25..=256).contains(&key.len())
            || !clean(key)
        {
            return None;
        }
        Some(Self {
            project: project.into(),
            key: key.into(),
        })
    }
    fn host(&self) -> String {
        format!("{}.supabase.co", self.project)
    }
}
fn clean(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
}
#[derive(Serialize, Deserialize)]
struct Bundle {
    version: u8,
    bookmarks: Vec<(String, String)>,
    spaces: Vec<Group>,
}
#[derive(Serialize, Deserialize)]
struct Group {
    name: String,
    icon: usize,
    color: usize,
    tabs: Vec<(String, String)>,
}
impl Bundle {
    fn export(m: &Session) -> Self {
        let item = |l: &Link| (l.title.clone(), l.url.clone());
        Self {
            version: 1,
            bookmarks: m
                .marks
                .iter()
                .filter(|l| model::allowed(&l.url))
                .map(item)
                .collect(),
            spaces: m
                .spaces
                .iter()
                .map(|w| Group {
                    name: w.title.clone(),
                    icon: w.icon,
                    color: w.color,
                    tabs: w
                        .tabs
                        .iter()
                        .filter(|t| model::allowed(&t.link.url))
                        .map(|t| item(&t.link))
                        .collect(),
                })
                .collect(),
        }
    }
    fn valid(&self) -> bool {
        let safe = |(title, url): &(String, String)| {
            title.len() <= 4096
                && !title.chars().any(char::is_control)
                && url.len() <= 32768
                && model::allowed(url)
        };
        self.version == 1
            && self.spaces.len() <= 256
            && self.bookmarks.len() <= 10000
            && self.spaces.iter().map(|g| g.tabs.len()).sum::<usize>() <= 10000
            && self.bookmarks.iter().all(safe)
            && self.spaces.iter().all(|g| {
                g.icon < workspace_icons::COUNT
                    && g.color < COLORS.len()
                    && !g.name.trim().is_empty()
                    && !g.name.chars().any(char::is_control)
                    && g.name.chars().count() <= 60
                    && g.tabs.iter().all(safe)
            })
    }
    fn merge(self, m: &mut Session) -> Res<usize> {
        if !self.valid() {
            return Err(INVALID);
        }
        let original = m.current;
        let mut added = 0;
        let mut known = m
            .marks
            .iter()
            .map(|l| l.url.clone())
            .collect::<std::collections::HashSet<_>>();
        for (name, url) in self.bookmarks {
            if known.insert(url.clone()) {
                m.marks.push(Link::new(&name, &url));
                added += 1;
            }
        }
        for g in self.spaces {
            if let Some(i) = m.spaces.iter().position(|w| w.title == g.name) {
                m.current = i
            } else {
                m.create(&g.name, g.icon, g.color);
                added += 1;
            }
            let mut seen = m
                .here()
                .tabs
                .iter()
                .map(|t| t.link.url.clone())
                .collect::<std::collections::HashSet<_>>();
            for (name, url) in g.tabs {
                if seen.insert(url.clone()) {
                    let id = m.add(&url, false);
                    m.edit(id).unwrap().link.title = name;
                    added += 1;
                }
            }
        }
        m.current = original;
        Ok(added)
    }
}
#[derive(Clone)]
struct Login {
    email: String,
    uid: String,
    token: String,
}
enum Job {
    Send(String),
    Check(String, String),
    Upload(Login, Bundle),
    Fetch(Login),
}
enum Reply {
    Sent(String),
    Signed(Login),
    Uploaded,
    Downloaded(Bundle),
}
struct H(*mut std::ffi::c_void);
impl Drop for H {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}
fn https(config: &Config, path: &str, auth: &str, body: Option<Value>) -> Res<Value> {
    let method = if body.is_some() { "POST" } else { "GET" };
    let data = body.map(|b| b.to_string()).unwrap_or_default();
    if data.len() > MAX {
        return Err("Слишком много данных для одной копии");
    }
    let mut headers = format!(
        "apikey: {}\r\nContent-Type: application/json\r\nAccept: application/json\r\n",
        config.key
    );
    if !auth.is_empty() {
        if !clean(auth) {
            return Err(INVALID);
        }
        headers.push_str(&format!("Authorization: Bearer {auth}\r\n"));
        if method == "POST" {
            headers.push_str("Prefer: resolution=merge-duplicates,return=minimal\r\n");
        }
    }
    unsafe {
        let s = H(WinHttpOpen(
            wide("Lira Cloud").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ));
        if s.0.is_null() {
            return Err(OFFLINE);
        }
        WinHttpSetTimeouts(s.0, 4000, 5000, 10000, 15000);
        let c = H(WinHttpConnect(s.0, wide(&config.host()).as_ptr(), 443, 0));
        if c.0.is_null() {
            return Err(OFFLINE);
        }
        let r = H(WinHttpOpenRequest(
            c.0,
            wide(method).as_ptr(),
            wide(path).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ));
        let mut disable = WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES;
        let n = data.len() as u32;
        let ptr = if n == 0 { null() } else { data.as_ptr().cast() };
        if r.0.is_null()
            || WinHttpSetOption(
                r.0,
                WINHTTP_OPTION_DISABLE_FEATURE,
                (&mut disable as *mut u32).cast(),
                4,
            ) == 0
            || WinHttpSendRequest(r.0, wide(&headers).as_ptr(), u32::MAX, ptr, n, n, 0) == 0
            || WinHttpReceiveResponse(r.0, null_mut()) == 0
        {
            return Err(OFFLINE);
        }
        let (mut status, mut size) = (0u32, 4u32);
        if WinHttpQueryHeaders(
            r.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut size,
            null_mut(),
        ) == 0
        {
            return Err(OFFLINE);
        }
        match status {
            200..=299 => {}
            429 => return Err("Слишком много запросов. Попробуй позже"),
            401 if !auth.is_empty() => return Err(EXPIRED),
            _ if path == "/auth/v1/verify" => return Err("Код неверный или уже истёк"),
            _ if path == "/auth/v1/otp" => return Err("Проверь почту и настройки отправки кода"),
            _ => return Err("Проверь настройки таблицы и доступа"),
        }
        let mut bytes = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            let mut n = 0;
            if WinHttpReadData(r.0, buf.as_mut_ptr().cast(), 8192, &mut n) == 0 {
                return Err(OFFLINE);
            }
            if n == 0 {
                break;
            }
            bytes.extend_from_slice(&buf[..n as usize]);
            if bytes.len() > MAX {
                return Err(INVALID);
            }
        }
        if bytes.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&bytes).map_err(|_| INVALID)
    }
}
fn run(job: Job, request: impl FnOnce(&str, &str, Option<Value>) -> Res<Value>) -> Res<Reply> {
    match job {
        Job::Send(email) => {
            request(
                "/auth/v1/otp",
                "",
                Some(json!({"email":email,"create_user":true})),
            )?;
            Ok(Reply::Sent(email))
        }
        Job::Check(email, code) => {
            let v = request(
                "/auth/v1/verify",
                "",
                Some(json!({"type":"email","email":email,"token":code})),
            )?;
            let uid = v["user"]["id"]
                .as_str()
                .filter(|s| s.len() == 36 && s.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-'))
                .ok_or(INVALID)?;
            let token = v["access_token"]
                .as_str()
                .filter(|t| clean(t))
                .ok_or(INVALID)?;
            Ok(Reply::Signed(Login {
                uid: uid.into(),
                email,
                token: token.into(),
            }))
        }
        Job::Upload(l, b) => {
            if !b.valid() {
                return Err("Проверь объём и формат закладок и вкладок");
            }
            request(
                "/rest/v1/lira_sync?on_conflict=owner",
                &l.token,
                Some(json!({"owner":l.uid,"payload":b})),
            )?;
            Ok(Reply::Uploaded)
        }
        Job::Fetch(l) => {
            let v = request(
                &format!(
                    "/rest/v1/lira_sync?owner=eq.{}&select=payload&limit=1",
                    l.uid
                ),
                &l.token,
                None,
            )?;
            let row = v.get(0).ok_or("Сохранённых копий пока нет")?;
            let b = serde_json::from_value(row["payload"].clone()).map_err(|_| INVALID)?;
            Ok(Reply::Downloaded(b))
        }
    }
}
#[derive(Default)]
pub struct Cloud {
    config: Option<Config>,
    pending: Option<Receiver<Res<Reply>>>,
    email: Option<String>,
    login: Option<Login>,
    msg: String,
}
impl Cloud {
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }
    pub fn load(dir: &std::path::Path) -> Self {
        let config = std::fs::read_to_string(dir.join("sync-project.txt"))
            .ok()
            .and_then(|s| Config::parse(&s));
        Self {
            config,
            ..Default::default()
        }
    }
    pub fn input(&self) -> bool {
        self.login.is_none() && self.pending.is_none()
    }
    pub fn hint(&self) -> &'static str {
        if self.config.is_none() {
            "Идентификатор проекта и публичный ключ"
        } else if self.email.is_none() {
            "Электронная почта"
        } else {
            "Код из письма"
        }
    }
}

impl App {
    pub unsafe fn account_action(&mut self, act: A) {
        if self.panel != A::Account || self.cloud.pending.is_some() {
            return;
        }
        let input = text_of(self.edit).trim().to_owned();
        self.cloud.msg.clear();
        let mut job = None;
        match act {
            A::CloudHelp => {
                let file = self.dir.join("Lira-Sync.txt");
                if std::fs::write(&file, include_bytes!("../Sync.txt")).is_ok() {
                    windows_sys::Win32::UI::Shell::ShellExecuteW(
                        self.hwnd,
                        wide("open").as_ptr(),
                        wide(&file.to_string_lossy()).as_ptr(),
                        null(),
                        null(),
                        SW_SHOWNORMAL,
                    );
                } else {
                    self.cloud.msg = "Не удалось открыть инструкцию".into();
                }
            }
            A::CloudReset => {
                if self.cloud.login.take().is_some() || self.cloud.email.is_some() {
                    self.cloud.email = None;
                } else if self.cloud.config.is_some() {
                    if std::fs::remove_file(self.dir.join("sync-project.txt")).is_ok() {
                        self.cloud.config = None;
                    } else {
                        self.cloud.msg = "Не удалось отключить проект".into();
                    }
                }
            }
            A::CloudNext if self.cloud.config.is_none() => {
                if let Some(cfg) = Config::parse(&input) {
                    if std::fs::write(self.dir.join("sync-project.txt"), &input).is_ok() {
                        self.cloud.config = Some(cfg);
                        self.cloud.msg = "Проект сохранён в этом профиле".into();
                    } else {
                        self.cloud.msg = "Не удалось сохранить проект".into();
                    }
                } else {
                    self.cloud.msg = "Укажи ID и ключ sb_publishable_ через пробел".into();
                }
            }
            A::CloudNext if self.cloud.login.is_none() => {
                if let Some(email) = self.cloud.email.clone() {
                    if (6..=10).contains(&input.len()) && input.bytes().all(|b| b.is_ascii_digit())
                    {
                        job = Some(Job::Check(email, input))
                    } else {
                        self.cloud.msg = "Введи цифры из письма".into();
                    }
                } else if input.len() <= 254
                    && input
                        .split_once('@')
                        .is_some_and(|(a, b)| !a.is_empty() && b.contains('.') && !b.contains('@'))
                    && !input.chars().any(|c| c.is_whitespace() || c.is_control())
                {
                    job = Some(Job::Send(input))
                } else {
                    self.cloud.msg = "Проверь адрес почты".into();
                }
            }
            A::CloudPush if self.cloud.login.is_some() => {
                if !self.confirm("Заменить копию на сервере? Будут отправлены закладки, названия и значки пространств, заголовки и полные адреса вкладок. В адресах могут быть личные данные."){return}
                job = Some(Job::Upload(
                    self.cloud.login.clone().unwrap(),
                    Bundle::export(&self.model),
                ));
            }
            A::CloudPull if self.cloud.login.is_some() => {
                job = Some(Job::Fetch(self.cloud.login.clone().unwrap()));
            }
            _ => return,
        }
        if let (Some(job), Some(cfg)) = (job, self.cloud.config.clone()) {
            let (tx, rx) = mpsc::channel();
            self.cloud.pending = Some(rx);
            std::thread::spawn(move || {
                let _ = tx.send(run(job, |p, k, v| https(&cfg, p, k, v)));
            });
        }
        self.pane(A::Account);
    }
    pub unsafe fn cloud_tick(&mut self) {
        let Some(rx) = &self.cloud.pending else {
            return;
        };
        let result = match rx.try_recv() {
            Ok(v) => v,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err(OFFLINE),
        };
        self.cloud.pending = None;
        self.cloud.msg = match result {
            Err(e) => {
                if e == EXPIRED {
                    self.cloud.login = None;
                    self.cloud.email = None;
                }
                e.into()
            }
            Ok(Reply::Sent(e)) => {
                self.cloud.email = Some(e);
                "Проверь входящие и папку со спамом".into()
            }
            Ok(Reply::Signed(l)) => {
                self.cloud.login = Some(l);
                self.cloud.email = None;
                "Вход выполнен до завершения сеанса".into()
            }
            Ok(Reply::Uploaded) => "Копия сохранена".into(),
            Ok(Reply::Downloaded(b)) => match b.merge(&mut self.model) {
                Ok(n) => {
                    self.dirty = true;
                    self.redraw();
                    format!("Добавлено записей — {n}")
                }
                Err(e) => e.into(),
            },
        };
        if self.panel == A::Account {
            self.pane(A::Account);
        }
    }
    pub fn account_panel(&self, c: &mut Canvas) {
        let (x, y) = (self.rail(), 86);
        let (_, _, w, h) = self.pop_rect();
        let cloud = &self.cloud;
        c.rect((x, y, w, h), 12, 0xff3b3d42);
        c.rect((x + 1, y + 1, w - 2, h - 2), 11, BG);
        c.button(
            A::Profiles,
            (x + 11, y + 10, 31, 32),
            0xe72b,
            "Профили",
            WHITE,
        );
        c.button(
            A::Hide,
            (x + w - 44, y + 10, 31, 32),
            0xe711,
            "Закрыть",
            WHITE,
        );
        c.text(
            "Почта и синхронизация",
            (x + 54, y + 8, w - 100, 36),
            17,
            WHITE,
            1,
            false,
        );
        c.rect((x + 18, y + 53, w - 36, 1), 0, 0xff34353a);
        let mut buttons = vec![];
        let host = cloud.config.as_ref().map(Config::host).unwrap_or_default();
        let lines = if cloud.pending.is_some() {
            ["Ожидание ответа…", &host, ""]
        } else if let Some(l) = &cloud.login {
            buttons.extend([
                (A::CloudPush, "Сохранить копию"),
                (A::CloudPull, "Добавить из копии"),
                (A::CloudReset, "Выйти на этом устройстве"),
            ]);
            [
                l.email.as_str(),
                "Закладки, пространства и адреса вкладок",
                "При добавлении текущие вкладки сохранятся",
            ]
        } else if cloud.config.is_none() {
            buttons.extend([
                (A::CloudNext, "Подключить проект"),
                (A::CloudHelp, "Как настроить сервер"),
            ]);
            [
                "Сервер не подключён",
                "Локальный профиль уже работает.",
                "Для входа нужен проект Supabase.",
            ]
        } else if let Some(email) = &cloud.email {
            buttons.extend([
                (A::CloudNext, "Войти по коду"),
                (A::CloudReset, "Изменить почту"),
            ]);
            ["Письмо с кодом отправлено", email.as_str(), &host]
        } else {
            buttons.extend([
                (A::CloudNext, "Получить код"),
                (A::CloudReset, "Отключить проект"),
            ]);
            [
                "Вход или регистрация",
                &host,
                "При первом входе создаётся аккаунт.",
            ]
        };
        for (i, t) in lines.into_iter().enumerate() {
            c.text(
                t,
                (x + 21, y + 65 + i as i32 * 24, w - 42, 24),
                if i == 0 { 15 } else { 13 },
                if i == 0 { WHITE } else { DIM },
                if i == 0 { 1 } else { 0 },
                false,
            );
        }
        if cloud.input() {
            c.rect((x + 20, y + 151, w - 40, 39), 8, 0xff212121);
            if self.preview {
                c.text(
                    cloud.hint(),
                    (x + 32, y + 151, w - 60, 39),
                    13,
                    DIM,
                    0,
                    false,
                );
            }
        }
        for (i, (a, label)) in buttons.into_iter().enumerate() {
            let r = (
                x + 20,
                y + if cloud.login.is_some() { 151 } else { 201 } + i as i32 * 46,
                w - 40,
                38,
            );
            c.rect(r, 9, if i == 0 { ACC } else { 0xff292a30 });
            c.text(
                label,
                r,
                14,
                if i == 0 {
                    0xff121215
                } else {
                    c.hover_ink(a, WHITE)
                },
                1,
                true,
            );
            c.hit(r, a, label);
        }
        c.text(&cloud.msg, (x + 15, y + 292, w - 30, 33), 13, DIM, 0, true);
        c.text(
            "Синхронизация запускается вручную",
            (x + 10, y + h - 35, w - 20, 25),
            12,
            DIM,
            0,
            true,
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn config_only_publishable() {
        assert!(Config::parse("abcdefghijabcdefghij sb_publishable_123456789012345").is_some());
        assert!(Config::parse("abcdefghijabcdefghij sb_secret_123456789012345678").is_none());
        assert!(Config::parse("https://fake.example sb_publishable_123456789012345").is_none());
    }
    #[test]
    fn otp_and_sync_contract() {
        let email = "test@example.invalid".to_string();
        let Ok(Reply::Sent(mail)) = run(Job::Send(email), |url, key, b| {
            assert_eq!(url, "/auth/v1/otp");
            assert!(key.is_empty());
            assert_eq!(b.unwrap()["create_user"], true);
            Ok(json!({}))
        }) else {
            panic!()
        };
        let Ok(Reply::Signed(login)) = run(Job::Check(mail, "123456".into()), |url, _, b| {
            assert_eq!(url, "/auth/v1/verify");
            assert_eq!(b.unwrap()["type"], "email");
            Ok(
                json!({"access_token":"fake.token.value","user":{"id":"aaaaaaaa-0000-0000-0000-aaaaaaaaaaaa"}}),
            )
        }) else {
            panic!()
        };
        let mut remote = Session::default();
        remote.create("Курсы", 4, 2);
        remote.add("https://example.org/", true);
        remote.marks.push(Link::new("Курс", "https://example.org/"));
        remote
            .history
            .push(Link::new("secret", "https://private.invalid"));
        let mut data = Value::Null;
        assert!(run(
            Job::Upload(login.clone(), Bundle::export(&remote)),
            |_, key, b| {
                assert_eq!(key, "fake.token.value");
                data = b.unwrap();
                assert!(!data.to_string().contains("private.invalid"));
                Ok(Value::Null)
            }
        )
        .is_ok());
        let Ok(Reply::Downloaded(b)) = run(Job::Fetch(login), |p, _, _| {
            assert!(p.contains("owner=eq."));
            Ok(json!([data]))
        }) else {
            panic!()
        };
        let mut local = Session::default();
        let active = local.active();
        assert_eq!(b.merge(&mut local), Ok(3));
        assert_eq!(local.active(), active);
        assert_eq!(Bundle::export(&remote).merge(&mut local), Ok(0));
        let mut bad = Bundle::export(&remote);
        bad.spaces[0].icon = 999;
        assert!(bad.merge(&mut local).is_err());
    }
}
