use super::*;
use std::path::Path;
use Action as A;
pub struct Addon {
    pub title: &'static str,
    pub desc: &'static str,
    code: u32,
    color: u32,
    slug: &'static str,
    css: &'static str,
}
pub const ITEMS:[Addon;6]=[
 Addon{title:"Чтение",desc:"Больше воздуха между строками",code:0xe8f1,color:0xff80dbce,slug:"read",css:"article p, main p { line-height:1.75 !important; letter-spacing:.015em !important; max-width:76ch !important; }"},
 Addon{title:"Тише",desc:"Убирает анимацию и переходы",code:0xe916,color:0xffa5afff,slug:"quiet",css:"*,*::before,*::after {animation-duration:0.01ms!important;animation-iteration-count:1!important;transition-duration:0.01ms!important;scroll-behavior:auto!important}"},
 Addon{title:"Чистая печать",desc:"Скрывает меню при печати",code:0xe749,color:0xffefb67f,slug:"print",css:"@media print {nav,aside,footer,[role=navigation],video,iframe{display:none!important}main,article{overflow:visible!important;max-width:none!important}img{break-inside:avoid}}"},
 Addon{title:"Фокус",desc:"Выделяет переходы с клавиатуры",code:0xe765,color:0xff8fc2ff,slug:"focus",css:":focus-visible {outline:3px solid #0064ff!important;outline-offset:3px!important;box-shadow:0 0 0 6px #fff!important}"},
 Addon{title:"Перенос кода",desc:"Длинные строки кода без прокрутки",code:0xe943,color:0xff8adca8,slug:"code",css:"pre,pre code,pre span{white-space:pre-wrap!important;overflow-wrap:anywhere!important;word-break:break-word!important;tab-size:4!important}"},
 Addon{title:"Видимые ссылки",desc:"Подчёркивает ссылки в статьях",code:0xe71b,color:0xffffa4bd,slug:"links",css:"article a[href],main p a[href]{text-decoration:underline!important;text-decoration-thickness:1.5px!important;text-underline-offset:.18em!important}"},
];
pub fn prepare(dir: &Path, index: usize) -> std::io::Result<PathBuf> {
    let item = &ITEMS[index];
    let folder = dir.join("Addons").join(item.slug);
    let m = serde_json::json!({"manifest_version":3,"version":"1.0","name":format!("Lira · {}",item.title),"description":item.desc,"content_scripts":[{"matches":["http://*/*","https://*/*"],"css":["style.css"],"run_at":"document_start"}]});
    std::fs::create_dir_all(&folder)?;
    std::fs::write(folder.join("style.css"), item.css)?;
    std::fs::write(folder.join("manifest.json"), serde_json::to_vec_pretty(&m)?)?;
    Ok(folder)
}
impl App {
    pub fn catalog_matches(&self) -> Vec<usize> {
        let q = self.query.trim().to_lowercase();
        ITEMS
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                format!("{} {}", a.title, a.desc)
                    .to_lowercase()
                    .contains(&q)
            })
            .map(|(i, _)| i)
            .collect()
    }
    pub fn card_action(&self, i: usize) -> A {
        self.extensions
            .iter()
            .position(|e| {
                e.title == format!("Lira · {}", ITEMS[i].title)
                    || e.title == format!("Лира · {}", ITEMS[i].title)
            })
            .map_or(A::GetAddon(i), A::ToggleExt)
    }
    pub fn gallery(&self, c: &mut Canvas) {
        let x = self.rail();
        let y = 86;
        let (_, _, w, h) = self.pop_rect();
        c.rect((x, y, w, h), 0, 0xff25272d);
        let catalog = self.panel == A::Catalog;
        let btn = |c: &mut Canvas, r: R, a: A, label: &str, primary: bool| {
            let hover = c.hover == a;
            c.rect(
                r,
                8,
                match (primary, hover) {
                    (true, true) => 0xffaaeee4,
                    (true, false) => ACC,
                    (false, true) => 0xff484e5a,
                    _ => 0xff353943,
                },
            );
            c.text(
                label,
                r,
                13,
                if primary { 0xff132326 } else { WHITE },
                1,
                true,
            );
            c.hit(r, a, label);
        };
        c.text(
            if catalog {
                "Каталог расширений Lira"
            } else {
                "Расширения"
            },
            (x + 17, y + 8, w - 88, 36),
            18,
            WHITE,
            1,
            false,
        );
        c.button(
            A::Hide,
            (x + w - 44, y + 10, 31, 31),
            0xe711,
            "Закрыть",
            DIM,
        );
        if !catalog {
            btn(
                c,
                (x + 16, y + 55, 165, 38),
                A::WebStore,
                "Chrome Web Store ↗",
                true,
            );
            btn(
                c,
                (x + 188, y + 55, w - 204, 38),
                A::Catalog,
                "Ещё / по ссылке",
                false,
            );
            if self.extensions.is_empty() {
                c.text(
                    "Пока нет установленных расширений",
                    (x + 15, y + 103, w - 30, 30),
                    13,
                    DIM,
                    0,
                    true,
                );
            }
            for (j, (i, e)) in self
                .extensions
                .iter()
                .enumerate()
                .skip(self.scroll.min(self.popup_scroll_max()))
                .take(5)
                .enumerate()
            {
                let ty = y + 104 + j as i32 * 52;
                c.rect((x + 13, ty, w - 26, 48), 8, 0xff2e3138);
                c.text(&e.title, (x + 23, ty + 3, w - 124, 22), 14, WHITE, 1, false);
                c.text(
                    if e.enabled {
                        "Включено"
                    } else {
                        "Выключено"
                    },
                    (x + 23, ty + 24, 170, 20),
                    12,
                    if e.enabled { ACC } else { DIM },
                    0,
                    false,
                );
                c.button(
                    A::ToggleExt(i),
                    (x + w - 95, ty + 7, 35, 34),
                    if e.enabled { 0xe73e } else { 0xe739 },
                    "Включить / выключить",
                    ACC,
                );
                c.button(
                    A::DeleteExt(i),
                    (x + w - 54, ty + 7, 35, 34),
                    0xe74d,
                    "Удалить",
                    DIM,
                );
            }
            btn(
                c,
                (x + 16, y + h - 52, w - 77, 36),
                A::Install,
                "Установить из папки…",
                false,
            );
            c.button(
                A::RefreshExt,
                (x + w - 51, y + h - 52, 35, 36),
                0xe72c,
                "Обновить список",
                WHITE,
            );
            return;
        }
        c.rect((x + 18, y + 54, w - 36, 40), 9, 0xff212121);
        c.icon(0xe721, (x + 20, y + 54, 33, 40), 16, ACC);
        if self.preview {
            c.text(
                "Поиск или ссылка на расширение из Chrome Web Store",
                (x + 54, y + 54, w - 93, 40),
                14,
                DIM,
                0,
                false,
            );
        }
        let from_url = store::listing(self.query.trim());
        if let Some(id) = &from_url {
            let r = (x + 18, y + 111, w - 36, 101);
            c.rect(r, 9, 0xff30343c);
            c.text(
                "Chrome Web Store",
                (x + 34, y + 125, 398, 27),
                16,
                WHITE,
                1,
                false,
            );
            c.text(id, (x + 34, y + 157, 395, 28), 13, DIM, 0, false);
            let text = if self.has_store_id(id) {
                "Установлено"
            } else if self.store_job.is_some() {
                "Проверка…"
            } else if self.installing {
                "Установка…"
            } else if self.staged.is_some() {
                "Разрешения…"
            } else {
                "Установить в Lira"
            };
            btn(
                c,
                (x + w - 205, y + 142, 168, 36),
                A::StoreInstall,
                text,
                true,
            );
        }
        let found = self.catalog_matches();
        if from_url.is_none() && found.is_empty() {
            c.text(
                "Совпадений нет",
                (x + 20, y + 185, w - 40, 56),
                17,
                DIM,
                1,
                true,
            );
        }
        for (j, i) in found.into_iter().enumerate() {
            let item = &ITEMS[i];
            let l = x + 18 + 318 * (j as i32 % 2);
            let t = y + 108 + (j as i32 / 2) * 94;
            c.rect((l, t, 308, 85), 10, 0xff30343c);
            c.rect(
                (l + 12, t + 13, 37, 37),
                9,
                (item.color & 0xffffff) | 0x23000000,
            );
            c.icon(item.code, (l + 12, t + 13, 37, 37), 19, item.color);
            c.text(item.title, (l + 59, t + 13, 144, 31), 15, WHITE, 1, false);
            c.text(item.desc, (l + 13, t + 52, 282, 23), 13, DIM, 0, false);
            let a = self.card_action(i);
            let (label, bg) = if let A::ToggleExt(k) = a {
                (
                    if self.extensions[k].enabled {
                        "Отключить"
                    } else {
                        "Включить"
                    },
                    false,
                )
            } else {
                ("Установить", true)
            };
            btn(c, (l + 202, t + 12, 96, 33), a, label, bg);
        }
        btn(
            c,
            (x + 18, y + 402, 153, 36),
            A::Extensions,
            "Мои расширения",
            false,
        );
        c.text(
            "На странице расширения нажми «Установить в Lira».",
            (x + 182, y + 394, w - 199, 23),
            12,
            DIM,
            0,
            false,
        );
        let link = (x + 182, y + 416, 326, 24);
        c.text(
            "Открыть Chrome Web Store  ↗",
            link,
            13,
            if c.hover == A::WebStore { WHITE } else { ACC },
            1,
            false,
        );
        c.hit(link, A::WebStore, "Chrome Web Store");
    }
}
#[test]
fn catalog_packages() {
    let base = std::env::temp_dir().join(format!("Lira-addons-{}", std::process::id()));
    for (i, item) in ITEMS.iter().enumerate() {
        let dir = prepare(&base, i).unwrap();
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(dir.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(manifest["manifest_version"], 3);
        assert!(manifest["permissions"].is_null());
        assert_eq!(
            std::fs::read_to_string(dir.join("style.css")).unwrap(),
            item.css
        );
        for name in ["manifest.json", "style.css"] {
            std::fs::remove_file(dir.join(name)).unwrap();
        }
        std::fs::remove_dir(dir).unwrap();
    }
    std::fs::remove_dir(base.join("Addons")).unwrap();
    std::fs::remove_dir(base).unwrap();
}
