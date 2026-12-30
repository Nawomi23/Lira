use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use std::rc::Rc;
use std::{fs, io, path::Path};
use Action as A;
type Picture = Option<Rc<Favicon>>;
fn circle(c: &Canvas, img: &Favicon, x: i32, y: i32, d: i32) {
    unsafe {
        let mut state = 0;
        let mut clip = null_mut();
        GdipSaveGraphics(c.g, &mut state);
        GdipCreatePath(0, &mut clip);
        GdipAddPathEllipseI(clip, x, y, d, d);
        GdipSetClipPath(c.g, clip, CombineModeIntersect);
        GdipDrawImageRectI(c.g, img.img, x, y, d, d);
        GdipDeletePath(clip);
        GdipRestoreGraphics(c.g, state);
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Person {
    #[serde(skip)]
    pub id: u32,
    pub name: String,
    pub color: usize,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub photo: String,
    #[serde(skip)]
    image: Picture,
}
impl Person {
    pub fn has_picture(&self) -> bool {
        self.image.is_some()
    }
    fn clean(&self) -> bool {
        let n = self.name.trim();
        !n.is_empty()
            && n.chars().count() <= 30
            && !n.chars().any(char::is_control)
            && self.color < COLORS.len()
    }
    pub fn avatar(&self, c: &mut Canvas, x: i32, y: i32, d: i32) {
        if let Some(img) = &self.image {
            circle(c, img, x, y, d);
            return;
        }
        c.rect((x, y, d, d), d / 2, COLORS[self.color]);
        let letter = self
            .name
            .chars()
            .next()
            .unwrap_or('Л')
            .to_uppercase()
            .to_string();
        if !c.symbol(
            &letter,
            "Segoe UI Semibold",
            (x, y, d, d),
            (d * 43 / 100).max(9),
            0xff101318,
        ) {
            c.text(&letter, (x, y, d, d), d / 2, 0xff101318, 1, true);
        }
    }
}
pub struct People {
    pub root: PathBuf,
    pub me: Person,
    pub others: Vec<Person>,
    pub default: u32,
    pub color: usize,
    pub error: String,
    pub draft: Option<Person>,
}
fn folder(root: &Path, id: u32) -> PathBuf {
    if id == 0 {
        root.to_path_buf()
    } else {
        root.join("Profiles").join(id.to_string())
    }
}
pub fn lock(dir: &Path) -> io::Result<fs::File> {
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("window.lock"))?;
    file.try_lock().map_err(io::Error::from)?;
    Ok(file)
}

impl Session {
    // Whitelist preferences. A new profile gets its own browsing data,
    // speed dials, notes, extensions, workspaces and WebView2 storage.
    fn new_profile(&self) -> Self {
        let mut look = self.look.clone();
        look.notes.clear();
        Self {
            look,
            weather: self.weather,
            privacy_card: self.privacy_card,
            style_revision: 2,
            background: self.background,
            photo: self.photo.clone(),
            show_tiles: self.show_tiles,
            show_brand: self.show_brand,
            compact_tiles: self.compact_tiles,
            motion: self.motion,
            suggest: self.suggest,
            start_home: self.start_home,
            wheel_tabs: self.wheel_tabs,
            ask_close: self.ask_close,
            clock: self.clock,
            tab_icons: self.tab_icons,
            protect: self.protect,
            remember: self.remember,
            restore: self.restore,
            strict: self.strict,
            sleep: self.sleep,
            hide_island: self.hide_island,
            hide_referer: self.hide_referer,
            ua: self.ua,
            engine: self.engine,
            rail: self.rail,
            ..Self::default()
        }
    }
}
fn read(root: &Path, id: u32) -> Option<Person> {
    let file = folder(root, id).join("profile.json");
    let mut p: Person = fs::read(file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .filter(Person::clean)
        .or_else(|| {
            (id == 0).then(|| Person {
                id: 0,
                name: "Основной".into(),
                color: 1,
                photo: String::new(),
                image: None,
            })
        })?;
    p.id = id;
    if !p.photo.is_empty() && p.photo.len() < 360000 {
        p.image = STANDARD
            .decode(&p.photo)
            .ok()
            .and_then(|b| unsafe { Favicon::png(&b) })
            .map(Rc::new);
    }
    Some(p)
}
fn save(dir: &Path, file: &str, bytes: &[u8]) -> io::Result<()> {
    let temp = dir.join(format!("{file}.{}.tmp", std::process::id()));
    fs::write(&temp, bytes)?;
    fs::rename(temp, dir.join(file))
}
pub fn startup(root: &Path, arg: Option<&str>) -> Option<u32> {
    let id = if let Some(value) = arg {
        value.parse::<u32>().ok()?
    } else {
        fs::read_to_string(root.join("startup-profile"))
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|&id| read(root, id).is_some())
            .unwrap_or(0)
    };
    read(root, id).map(|p| p.id)
}
impl People {
    pub fn load(root: PathBuf, id: u32) -> Option<Self> {
        let me = read(&root, id)?;
        let mut s = Self {
            root,
            me,
            others: vec![],
            default: 0,
            color: 0,
            error: String::new(),
            draft: None,
        };
        s.refresh();
        Some(s)
    }
    pub fn dir(&self) -> PathBuf {
        folder(&self.root, self.me.id)
    }
    pub fn refresh(&mut self) {
        self.default = startup(&self.root, None).unwrap_or(0);
        self.others.clear();
        let dirs = fs::read_dir(self.root.join("Profiles"))
            .into_iter()
            .flatten()
            .flatten();
        let mut ids = vec![0];
        for entry in dirs {
            let name = entry.file_name();
            if let Some(id) = name
                .to_str()
                .and_then(|x| x.parse::<u32>().ok())
                .filter(|id| *id > 0)
            {
                ids.push(id);
            }
        }
        ids.sort_unstable();
        ids.dedup();
        for id in ids {
            if let Some(p) = read(&self.root, id) {
                if id == self.me.id {
                    self.me = p;
                } else {
                    self.others.push(p)
                }
            }
        }
    }
    pub fn make_default(&mut self) -> io::Result<()> {
        save(
            &self.root,
            "startup-profile",
            self.me.id.to_string().as_bytes(),
        )?;
        self.default = self.me.id;
        Ok(())
    }
    pub fn begin(&mut self, create: bool) {
        let mut p = self.me.clone();
        if create {
            p.name = "Л".into();
            p.photo.clear();
            p.image = None;
        }
        p.color = self.color;
        self.draft = Some(p);
    }
    pub unsafe fn picture(&mut self, bytes: Option<Vec<u8>>) {
        if let Some(p) = &mut self.draft {
            if let Some(bytes) = bytes {
                p.image = Favicon::png(&bytes).map(Rc::new);
                p.photo = STANDARD.encode(bytes);
            } else {
                p.image = None;
                p.photo.clear();
            }
            self.error.clear();
        }
    }
    pub fn update(&mut self, create: bool, name: &str, settings: &Session) -> Result<u32, String> {
        self.refresh();
        let mut p = Person {
            id: self.me.id,
            name: name.trim().to_owned(),
            color: self.color,
            photo: self
                .draft
                .as_ref()
                .map(|d| d.photo.clone())
                .unwrap_or_default(),
            image: None,
        };
        if !p.clean() {
            return Err("Введи имя длиной от 1 до 30 символов".into());
        }
        let same = |other: &Person| other.name.to_lowercase() == p.name.to_lowercase();
        if (create && same(&self.me)) || self.others.iter().any(same) {
            return Err("Это имя уже занято".into());
        }
        let bytes = serde_json::to_vec(&p).map_err(|e| e.to_string())?;
        let err = "Не удалось сохранить профиль";
        if create {
            fs::create_dir_all(self.root.join("Profiles")).map_err(|_| err)?;
            for id in 1..=u32::MAX {
                match fs::create_dir(folder(&self.root, id)) {
                    Ok(()) => {
                        p.id = id;
                        break;
                    }
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(_) => return Err(err.into()),
                }
            }
        }
        let dir = folder(&self.root, p.id);
        if create {
            if p.id == self.me.id {
                return Err(err.into());
            }
            // Write the profile descriptor last. Incomplete profiles stay out of the menu.
            settings.new_profile().save(&dir).map_err(|_| err)?;
        }
        save(&dir, "profile.json", &bytes).map_err(|_| err)?;
        self.draft = None;
        self.refresh();
        Ok(p.id)
    }
}
impl App {
    pub unsafe fn update_title(&self) {
        SetWindowTextW(self.hwnd, wide("Лира").as_ptr());
    }
    pub unsafe fn open_person(&mut self, id: u32) {
        if self.preview || self.people.me.id == id {
            return;
        }
        if let Err(message) = self.switch_profile(id) {
            self.pane(A::None);
            self.say(message);
            self.redraw();
        }
    }
    unsafe fn switch_profile(&mut self, id: u32) -> Result<(), &'static str> {
        if self.views.values().any(|v| v.downloads > 0)
            || self.cloud.busy()
            || self.installing
            || self.store_job.is_some()
        {
            return Err("Дождись завершения загрузки, установки или синхронизации");
        }
        let people = People::load(self.people.root.clone(), id).ok_or("Профиль не найден")?;
        let guard = lock(&people.dir()).map_err(|_| "Профиль занят или недоступен")?;
        let has_sites = self
            .model
            .spaces
            .iter()
            .flat_map(|w| &w.tabs)
            .any(|t| !t.link.url.is_empty());
        if has_sites && !self.confirm(if self.model.restore {
            "Переключить профиль? Адреса вкладок сохранятся, но несохранённый ввод на сайтах может пропасть."
        }else{
            "Восстановление вкладок отключено. Переключить профиль и закрыть текущие вкладки?"
        }){return Ok(())}
        self.dashboard_tick();
        self.model
            .save(&self.dir)
            .map_err(|_| "Не удалось сохранить текущий профиль")?;
        let mut next = App::new(self.hwnd, people, false);
        next.profile_lock = Some(guard);
        if [
            next.bar,
            next.center,
            next.edit,
            next.popup,
            next.island.window,
        ]
        .iter()
        .any(|w| w.is_null())
        {
            next.release_controls();
            return Err("Не удалось подготовить профиль");
        }
        next.model.prepare_startup(false);
        next.seq = self.seq;
        next.full = self.full;
        next.window_before_full = self.window_before_full;
        self.hide_preview();
        for timer in [2, 5, 7, 8, 9, 10] {
            KillTimer(self.hwnd, timer);
        }
        SetFocus(self.hwnd);
        PROFILE_EPOCH.set(PROFILE_EPOCH.get().wrapping_add(1));
        self.discard_spare();
        self.views.clear();
        self.manager = None;
        self.release_controls();
        start::free_icons();
        finish_background();
        free_scene();
        for e in QUEUE.take() {
            if let Event::Ready(_, _, Some(ctrl)) = e {
                let _ = ctrl.Close();
            }
        }
        *self = next;
        self.update_title();
        if self.model.current_tab().link.url.is_empty() {
            self.starting = init(&self.dir.join("Web").to_string_lossy()).is_ok();
        }
        self.sync();
        self.redraw();
        Ok(())
    }
    unsafe fn release_controls(&self) {
        for child in [
            self.bar,
            self.center,
            self.edit,
            self.island.window,
            self.popup,
        ] {
            if !child.is_null() && IsWindow(child) != 0 {
                DestroyWindow(child);
            }
        }
        DeleteObject(self.font);
    }
    pub fn profile_popup(&self, c: &mut Canvas) {
        let x = self.rail();
        let y = 86;
        let (_, _, w, h) = self.pop_rect();
        let people = &self.people;
        c.rect((x, y, w, h), 10, 0xff50545b);
        c.rect((x + 1, y + 1, w - 2, h - 2), 9, BG);
        c.button(
            A::Hide,
            (x + w - 42, y + 10, 30, 30),
            0xe711,
            "Закрыть",
            DIM,
        );
        if let A::EditPerson(create) = self.panel {
            c.text(
                if create {
                    "Новый локальный профиль"
                } else {
                    "Изменить профиль"
                },
                (x + 20, y + 10, w - 70, 32),
                18,
                WHITE,
                1,
                false,
            );
            c.text("Имя профиля", (x + 20, y + 51, 240, 22), 13, DIM, 0, false);
            c.rect((x + 20, y + 78, w - 40, 38), 7, ACC);
            c.rect((x + 21, y + 79, w - 42, 36), 6, 0xff212121);
            let draft = people.draft.as_ref().unwrap_or(&people.me);
            draft.avatar(c, x + 22, y + 135, 72);
            let pic = draft.image.is_some();
            for (i, (act, label)) in [
                (
                    A::PhotoPick,
                    if pic {
                        "Сменить фото"
                    } else {
                        "Выбрать фото"
                    },
                ),
                (A::PhotoReset, "Вернуть инициалы"),
            ]
            .into_iter()
            .enumerate()
            {
                if i == 1 && !pic {
                    continue;
                }
                let r = (x + 110, y + 135 + i as i32 * 36, 211, 34);
                c.icon(
                    if i == 0 { 0xeb9f } else { 0xe777 },
                    (r.0, r.1, 26, 34),
                    15,
                    ACC,
                );
                c.text(
                    label,
                    (r.0 + 32, r.1, 178, 34),
                    14,
                    c.hover_ink(act, WHITE),
                    1,
                    false,
                );
                c.hit(r, act, label);
            }
            if !pic {
                c.text(
                    "PNG или JPEG до 32 МБ",
                    (x + 117, y + 171, 207, 30),
                    12,
                    DIM,
                    0,
                    false,
                );
            }
            c.hit((x + 22, y + 135, 72, 72), A::PhotoPick, "Выбрать фото");
            c.text(
                "Цвет инициалов",
                (x + 20, y + 221, 285, 22),
                13,
                DIM,
                0,
                false,
            );
            for (i, &col) in COLORS.iter().enumerate() {
                let l = x + 19 + i as i32 * 39;
                if i == people.color {
                    c.rect((l, y + 250, 34, 34), 17, col);
                    c.rect((l + 2, y + 252, 30, 30), 15, BG);
                }
                c.rect((l + 5, y + 255, 24, 24), 12, col);
                if i == people.color {
                    c.icon(0xe73e, (l + 5, y + 255, 24, 24), 12, 0xff172332);
                }
                c.hit((l, y + 250, 34, 34), A::PersonColor(i), "Цвет");
            }
            c.rect((x + 20, y + 301, w - 40, 1), 0, 0xff37373b);
            if people.error.is_empty() {
                c.text(
                    if create {
                        "Настройки и оформление сохранятся."
                    } else {
                        "Вкладки, история и расширения хранятся"
                    },
                    (x + 20, y + 312, w - 40, 21),
                    13,
                    DIM,
                    0,
                    false,
                );
                c.text(
                    if create {
                        "Вкладки и история будут отдельными."
                    } else {
                        "отдельно на этом компьютере."
                    },
                    (x + 20, y + 333, w - 40, 21),
                    13,
                    DIM,
                    0,
                    false,
                );
            } else {
                c.text(
                    &people.error,
                    (x + 20, y + 309, w - 40, 44),
                    13,
                    0xffffabab,
                    0,
                    false,
                );
            }
            for (act, l, width, t) in [
                (A::Profiles, 20, 104, "Назад"),
                (
                    A::SavePerson,
                    134,
                    w - 154,
                    if create {
                        "Создать профиль"
                    } else {
                        "Сохранить"
                    },
                ),
            ] {
                let r = (x + l, y + h - 56, width, 38);
                let primary = act == A::SavePerson;
                c.rect(
                    r,
                    8,
                    if primary {
                        ACC
                    } else if c.hover == act {
                        0xff515151
                    } else {
                        0xff444444
                    },
                );
                c.text(t, r, 14, if primary { 0xff131e2d } else { WHITE }, 1, true);
                c.hit(r, act, t);
            }
            return;
        }
        people.me.avatar(c, x + 18, y + 18, 40);
        c.text(
            &people.me.name,
            (x + 70, y + 13, w - 124, 27),
            17,
            WHITE,
            1,
            false,
        );
        c.text(
            if people.default == people.me.id {
                "Профиль при запуске"
            } else {
                "Локальный профиль"
            },
            (x + 70, y + 38, w - 118, 22),
            12,
            DIM,
            0,
            false,
        );
        self.person_row(
            c,
            (x + 10, y + 71, w - 20, 36),
            A::EditPerson(false),
            0xe70f,
            "Изменить фото и имя",
        );
        self.person_row(
            c,
            (x + 10, y + 109, w - 20, 36),
            A::Account,
            0xe753,
            "Почта и синхронизация",
        );
        c.rect((x + 16, y + 156, w - 32, 1), 0, 0xff37373b);
        if !people.others.is_empty() {
            c.text(
                "Переключить профиль",
                (x + 19, y + 162, w - 100, 29),
                12,
                DIM,
                0,
                false,
            );
            if people.others.len() > 5 {
                for (d, off, code) in [(-1, 76, 0xe70e), (1, 41, 0xe70d)] {
                    c.button(
                        A::Scroll(d),
                        (x + w - off, y + 162, 30, 28),
                        code,
                        "Прокрутить",
                        WHITE,
                    );
                }
            }
            for (i, p) in people.others.iter().skip(self.scroll).take(5).enumerate() {
                let a = A::OpenPerson(p.id);
                let t = y + 194 + i as i32 * 42;
                let r = (x + 10, t, w - 20, 40);
                p.avatar(c, x + 20, t + 6, 28);
                c.text(
                    &p.name,
                    (x + 60, t, w - 105, 40),
                    14,
                    c.hover_ink(a, WHITE),
                    0,
                    false,
                );
                c.icon(0xe76c, (x + w - 42, t, 26, 40), 14, DIM);
                c.hit(r, a, &p.name);
            }
        }
        self.person_row(
            c,
            (x + 10, y + h - 89, w - 20, 39),
            A::EditPerson(true),
            0xe710,
            "Создать локальный профиль",
        );
        self.person_row(
            c,
            (x + 10, y + h - 48, w - 20, 38),
            A::Prefs(8),
            0xe713,
            "Настройки профиля",
        );
    }
    fn person_row(&self, c: &mut Canvas, r: R, a: A, icon: u32, label: &str) {
        c.icon(icon, (r.0 + 4, r.1, 35, r.3), 16, ACC);
        c.text(
            label,
            (r.0 + 44, r.1, r.2 - 52, r.3),
            14,
            c.hover_ink(a, WHITE),
            0,
            false,
        );
        c.hit(r, a, label);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separate_profiles() {
        let root = std::env::temp_dir().join(format!(
            "Lira-test-people-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let mut first = People::load(root.clone(), 0).unwrap();
        let mut s = Session::default();
        s.add("https://example.com", true);
        s.save(&first.dir()).unwrap();
        s.look.art_accent = 2;
        s.look.portrait_scale = 2;
        s.look.notes.push("private".into());
        s.engine = 2;
        s.strict = true;
        s.addons.push("extension".into());
        s.history.push(s.current_tab().link.clone());
        assert!(first.update(true, "   ", &s).is_err());
        assert!(first.update(true, "основной", &s).is_err());
        let next = first.update(true, "Тест", &s).unwrap();
        let mut second = People::load(root.clone(), next).unwrap();
        let copy = Session::load(&second.dir());
        assert_eq!(
            (copy.look.art_accent, copy.look.portrait_scale, copy.engine),
            (2, 2, 2)
        );
        assert!(
            copy.strict
                && copy.look.notes.is_empty()
                && copy.history.is_empty()
                && copy.addons.is_empty()
        );
        assert!(Session::load(&second.dir())
            .matches("example.com")
            .is_empty());
        assert_ne!(second.dir().join("Web"), first.dir().join("Web"));
        second.update(false, "Рабочий", &s).unwrap();
        second.make_default().unwrap();
        assert_eq!(startup(&root, None), Some(next));
        assert_eq!(startup(&root, Some("0")), Some(0));
        assert!(startup(&root, Some("../0")).is_none());
        first.refresh();
        assert_eq!(first.others[0].name, "Рабочий");
        assert_eq!(Session::load(&first.dir()).matches("example.com").len(), 1);
        fs::remove_dir_all(&root).unwrap();
    }
}
