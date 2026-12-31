use super::*;
use Action as A;
const INPUT: u32 = 0xff212121;
const LINE: u32 = 0xff414141;
impl App {
    pub fn tab_glyph(
        &self,
        c: &mut Canvas,
        id: u64,
        url: &str,
        (x, y): (i32, i32),
        fg: u32,
        bg: u32,
    ) {
        let v = self.views.get(&id);
        if url.is_empty() {
            c.speed_dial_icon(x + 3, y + 3, fg, bg);
            return;
        }
        if let Some(icon) = v.and_then(|v| v.icon.as_ref()) {
            if unsafe { GdipDrawImageRectI(c.g, icon.img, x, y, 18, 18) } == 0 {
                return;
            }
        }
        if self.favicon(c, url, x, y, 18) {
            return;
        }
        c.icon(
            if v.is_some_and(|v| v.busy) {
                0xe895
            } else if v.is_none_or(|v| v.asleep) {
                0xe708
            } else {
                0xe774
            },
            (x - 3, y - 6, 24, 30),
            14,
            fg,
        );
    }
    pub fn render(&mut self, c: &mut Canvas) {
        self.render_frame(c, false)
    }
    pub fn render_chrome(&mut self, c: &mut Canvas) {
        self.render_frame(c, true)
    }
    fn render_frame(&mut self, c: &mut Canvas, keep_home: bool) {
        c.set_look(&self.model.look);
        let (w, h, id) = (self.w, self.h, self.active());
        if self.full {
            if self.model.current_tab().link.url.is_empty() {
                self.start(c, (0, 0, w, h));
                c.rect((w - 55, 12, 39, 36), 8, 0xee29292c);
                c.button(
                    A::Full,
                    (w - 55, 12, 39, 36),
                    0xe73f,
                    "Выйти из полноэкранного режима",
                    WHITE,
                );
            } else if self.views.get(&id).is_none_or(|v| v.first_frame.is_some()) {
                c.rect((0, 0, w + 1, h + 1), 0, BG);
                if self.broken {
                    c.text(
                        "Повторить — F5   ·   Выйти — Esc",
                        (0, h / 2 - 20, w, 40),
                        16,
                        WHITE,
                        1,
                        true,
                    );
                }
            }
            return;
        }
        c.rect((0, 0, w + 1, 84), 0, BAR);
        let ws = self.model.here();

        let rail = self.rail();
        let left = self.left();
        let view = self.views.get(&id);
        if keep_home {
            // Home controls were drawn first. Preserve their hit order as
            // well as the pixels already present in the backing canvas.
            c.hits.extend(
                self.hits
                    .iter()
                    .filter(|((x, y, _, _), _, _)| *x >= left && *y >= 84)
                    .cloned(),
            );
        } else if self.model.current_tab().link.url.is_empty() {
            self.start(c, (left, 84, w - left, h - 84));
        } else {
            c.rect((left, 84, w - left + 1, h - 83), 0, BG);
            if self.broken && view.is_none_or(|v| v.first_frame.is_some()) {
                c.text(
                    "Не удалось открыть страницу. Повторить — F5",
                    (left, h / 2 - 20, w - left, 42),
                    18,
                    DIM,
                    1,
                    true,
                );
            }
        }

        let art = !self.model.look.classic;
        let ink = if art { 0xffeeeeef } else { 0xff171717 };
        if art {
            c.rect((0, 0, w, 41), 0, 0xff090a0d);
        }
        c.logo(7, 8, 26);
        for x in [39, 100] {
            c.poly(&[(x - 4, 19), (x + 4, 19), (x, 24)], 0xffaaaaaa);
        }
        c.hit((4, 4, 44, 33), A::Menu, "Меню Lira");
        c.workspace_icon(ws.icon, 76, 21, WHITE);
        c.hit(
            (58, 5, 51, 32),
            A::Spaces,
            &format!("{} · Рабочие пространства   Ctrl+E", ws.title),
        );
        let available = w - 114 - if art { 302 } else { 221 };
        if art {
            let r = (w - 264, 9, 71, 24);
            c.rect(r, 12, (self.model.look.art_color() & 0xffffff) | 0x18000000);
            c.icon(0xe734, (r.0 + 3, r.1, 22, 24), 12, ACC);
            c.text(
                env!("LIRA_VERSION"),
                (r.0 + 24, r.1, 42, 24),
                12,
                ACC,
                1,
                true,
            );
            c.hit(r, A::Prefs(10), "Обновления");
        }
        let slots = ws.tabs.len().min((available / 60).max(1) as usize).max(1);
        let tw = (available / slots as i32).clamp(60, self.model.look.tab_size());
        let offset = (self.model.pos(id).unwrap().1 + 1).saturating_sub(slots);
        let mut xx = 115;
        for t in ws.tabs.iter().skip(offset).take(slots) {
            let on = t.id == id;
            let fg = if on { ink } else { WHITE };
            let r = (xx, 6, tw - 4, 30);
            c.rect(r, 6, if on { 0xffcfcfcf } else { 0xff292929 });
            let hide_icon = !self.model.tab_icons && !t.link.url.is_empty();
            if !hide_icon {
                self.tab_glyph(
                    c,
                    t.id,
                    &t.link.url,
                    (xx + 6, 12),
                    fg,
                    if on { 0xffcfcfcf } else { 0xff292929 },
                );
            }
            let inset = if hide_icon { 8 } else { 27 };
            let media = self.views.get(&t.id).filter(|v| v.audio || v.muted);
            let inset = if media.is_some() { 31 } else { inset };
            let compact = media.is_some() && !t.pin;
            c.tab_title(
                if art && t.link.url.is_empty() {
                    "Новая вкладка"
                } else {
                    t.link.name()
                },
                (xx + inset, 7, tw - inset - if compact { 9 } else { 27 }, 28),
                fg,
                if on { 0xffcfcfcf } else { 0xff292929 },
            );
            c.hit(r, A::Tab(t.id), t.link.name());
            if let Some(view) = media {
                let badge = if hide_icon {
                    (xx + 7, 12, 17, 17)
                } else {
                    (xx + 15, 7, 14, 14)
                };
                c.rect(badge, badge.2 / 2, 0xff85baff);
                c.icon(
                    if view.muted { 0xe74f } else { 0xe767 },
                    badge,
                    10,
                    0xff102340,
                );
                c.hit(
                    (badge.0 - 1, badge.1 - 1, badge.2 + 2, badge.3 + 2),
                    A::Mute(t.id),
                    if view.muted {
                        "Включить звук"
                    } else {
                        "Выключить звук"
                    },
                );
            }
            if t.pin {
                c.icon(0xe718, (xx + tw - 29, 7, 23, 28), 12, fg);
            } else {
                if !compact {
                    c.icon(0xe711, (xx + tw - 29, 10, 22, 22), 10, fg);
                }
                c.hit(
                    (xx + tw - 29, 10, 22, 22),
                    A::Close(t.id),
                    "Закрыть вкладку",
                );
            }
            xx += tw;
        }
        c.icon(0xe710, (xx + 2, 5, 30, 31), 12, WHITE);
        c.hit((xx + 2, 5, 30, 31), A::New, "Новая вкладка   Ctrl+T");
        c.rect((w - 175, 11, 22, 20), 5, 0xff8a8a8a);
        c.rect((w - 174, 12, 20, 18), 4, 0xff444444);
        c.icon(0xe70d, (w - 174, 11, 20, 20), 12, WHITE);
        if !self.model.closed.is_empty() {
            c.rect((w - 160, 8, 9, 9), 5, WHITE);
        }
        c.hit(
            (w - 183, 4, 38, 33),
            A::TabList,
            "Вкладки и недавно закрытые",
        );
        for (i, (a, ic)) in [
            (A::Mini, 0xe921),
            (
                A::Max,
                if unsafe { IsZoomed(self.hwnd) } != 0 {
                    0xe923
                } else {
                    0xe922
                },
            ),
            (A::Exit, 0xe8bb),
        ]
        .into_iter()
        .enumerate()
        {
            let r = (w - 138 + 46 * i as i32, 1, 46, 41);
            c.icon(ic, r, 12, WHITE);
            c.hit(r, a, "");
        }
        c.rect((0, 41, w, 43), 0, CARD);
        c.rect((10, 53, 20, 18), 5, WHITE);
        c.rect((11, 54, 18, 16), 4, BAR);
        c.rect((17, 54, 1, 16), 0, WHITE);
        for y in [56, 60, 64] {
            c.rect((13, y, 2, 2), 1, WHITE);
        }
        c.hit((3, 45, 34, 34), A::SwitchRail, "Показать или скрыть панель");
        for (i, (a, ic, tip, ok)) in [
            (
                A::Back,
                0xe72b,
                "Назад   Alt+←",
                view.is_some_and(|v| v.back),
            ),
            (
                A::Forward,
                0xe72a,
                "Вперёд   Alt+→",
                view.is_some_and(|v| v.forward),
            ),
            (
                A::Reload,
                if view.is_some_and(|v| v.busy) {
                    0xe711
                } else {
                    0xe72c
                },
                "Обновить / Остановить",
                true,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            c.button(
                a,
                (75 + 37 * i as i32, 46, 32, 32),
                ic,
                tip,
                if ok { WHITE } else { 0xff969696 },
            );
        }
        let home = self.model.current_tab().link.url.is_empty();
        let focused =
            unsafe { GetFocus() == self.bar } || !art && self.preview && self.panel == A::None;
        if art {
            c.button(A::Home, (40, 46, 32, 32), 0xe80f, "Главная страница", WHITE);
        }
        c.rect(
            (187, 47, w - 297, 30),
            if art { 14 } else { 6 },
            if focused { ACC } else { INPUT },
        );
        c.rect((189, 49, w - 301, 26), if art { 12 } else { 4 }, INPUT);
        if home {
            c.icon(0xe721, (191, 47, 28, 30), 13, WHITE);
            c.hit((191, 47, 28, 30), A::Bar, "Адрес и поиск");
        } else {
            c.button(
                A::Privacy,
                (190, 47, 30, 30),
                0xea18,
                "Приватность и блокировка",
                WHITE,
            );
        }
        c.hit((220, 47, w - 392, 30), A::Bar, "Адрес и поиск   Ctrl+L");
        if self.preview {
            c.text(
                "Искать в Яндекс или ввести адрес",
                (220, 47, w - 395, 30),
                13,
                0xff696969,
                0,
                false,
            );
        }
        if let Some(id) = self.store_id() {
            let placed = self.has_store_id(&id);
            let busy = self.store_job.is_some() || self.installing;
            let rect = (w - 204, 91, 188, 32);
            c.rect((left, 84, w - left, 46), 0, 0xff202533);
            c.logo(left + 16, 96, 22);
            c.text(
                "Chrome Web Store",
                (left + 46, 85, 155, 44),
                14,
                WHITE,
                1,
                false,
            );
            if w - left > 660 {
                let title = self
                    .model
                    .current_tab()
                    .link
                    .name()
                    .split(" - ")
                    .next()
                    .unwrap_or("");
                c.text(
                    title,
                    (left + 209, 85, w - left - 438, 44),
                    13,
                    DIM,
                    0,
                    false,
                );
            }
            let label = if placed {
                "Управление"
            } else if self.installing {
                "Устанавливаю…"
            } else if busy {
                "Проверяю…"
            } else if self.staged.is_some() {
                "Разрешения…"
            } else {
                "Установить в Lira"
            };
            c.rect(
                rect,
                16,
                if placed || busy {
                    0xff3d4c68
                } else {
                    0xffa8c7fa
                },
            );
            c.text(
                label,
                rect,
                12,
                if placed || busy { WHITE } else { 0xff102340 },
                1,
                true,
            );
            c.hit(rect, A::StoreInstall, label);
        }
        if !home || art {
            let marked = self
                .model
                .marks
                .iter()
                .any(|m| m.url == self.model.current_tab().link.url);
            c.icon(
                if marked { 0xe735 } else { 0xe8a4 },
                (w - 141, 47, 26, 30),
                14,
                if marked { ACC } else { WHITE },
            );
            c.hit((w - 141, 47, 26, 30), A::Mark, "Закладка   Ctrl+D");
            c.icon(0xe896, (w - 166, 47, 26, 30), 15, WHITE);
            c.hit((w - 166, 47, 26, 30), A::Downloads, "Загрузки");
        }
        c.button(
            A::Extensions,
            (w - 72, 46, 31, 32),
            0xe74c,
            "Расширения",
            WHITE,
        );
        c.button(
            A::RightMenu,
            (w - 106, 46, 31, 32),
            0xe712,
            "Меню Lira",
            WHITE,
        );
        self.people.me.avatar(c, w - 33, 49, 26);
        c.hit(
            (w - 37, 46, 35, 32),
            A::Profiles,
            &format!("Профиль · {}", self.people.me.name),
        );
        if rail > 0 {
            c.rect((0, 84, rail, h - 84), 0, BAR);
            let mut shown = 0;
            for (i, (a, ic, t)) in [
                (A::Marks, 0xe8a4, "Закладки   Ctrl+B"),
                (A::History, 0xe81c, "История   Ctrl+H"),
                (A::DownloadsRail, 0xe896, "Загрузки   Ctrl+J"),
                (A::Search, 0xe8a5, "Все вкладки   F2"),
                (A::Spaces, 0xe8a9, "Пространства   Ctrl+E"),
            ]
            .into_iter()
            .enumerate()
            {
                if self.model.look.hidden & (1 << i) != 0 {
                    continue;
                }
                let r = (4, 94 + 40 * shown, 34, 34);
                shown += 1;
                if self.panel == a {
                    c.rect(r, 7, 0x22ffffff);
                }
                let tint = if self.panel == a { ACC } else { DIM };
                if a == A::Spaces {
                    c.spaces_grid(r.0 + 17, r.1 + 17, c.hover_ink(a, tint));
                    c.hit(r, a, t);
                } else {
                    c.button(a, r, ic, t, tint);
                }
            }
            let top = 96 + shown * 40;
            if shown > 0 {
                c.rect((10, top, 22, 1), 0, LINE);
            }
            for (i, sp) in self
                .model
                .spaces
                .iter()
                .enumerate()
                .take(((h - top - 50) / 38).max(0) as usize)
            {
                let r = (4, top + 10 + i as i32 * 38, 34, 34);
                let co = if i == self.model.current { WHITE } else { DIM };
                if i == self.model.current {
                    c.rect(r, 8, (co & 0xffffff) | 0x2a000000);
                    c.rect((0, r.1 + 8, 3, 18), 1, co);
                }
                c.workspace_icon(sp.icon, r.0 + r.2 / 2, r.1 + r.3 / 2, co);
                c.hit(
                    r,
                    A::Space(i),
                    &format!("{}  ·  {}", sp.title, sp.tabs.len()),
                );
            }
            c.button(A::Settings, (4, h - 39, 34, 34), 0xe713, "Настройки", DIM);
        }
        if self.panel != A::None && !self.floating() {
            self.side(c);
        }
        if self.preview && self.floating() {
            unsafe {
                let (x, y, ww, hh) = self.pop_rect();
                let mut state = 0;
                GdipSaveGraphics(c.g, &mut state);
                GdipSetClipRectI(c.g, x, y, ww, hh, 0);
                GdipTranslateWorldTransform(c.g, (x - self.rail()) as f32, (y - 86) as f32, 0);
                self.compact(c);
                GdipRestoreGraphics(c.g, state);
            }
        }

        if home {
            if !self.note.is_empty() {
                c.rect((left + 78, h - 61, w - left - 365, 37), 14, 0xe0121216);
                c.text(
                    &self.note,
                    (left + 88, h - 61, w - left - 385, 37),
                    13,
                    WHITE,
                    0,
                    true,
                );
            }
            return;
        }
        if !self.note.is_empty() && w - xx > 460 {
            c.text(
                &self.note,
                (xx + 38, 4, w - xx - 325, 33),
                12,
                DIM,
                0,
                false,
            );
        }
    }
    pub fn side(&self, c: &mut Canvas) {
        let x = self.rail();
        let h = self.h;
        let p = self.panel;
        let m = &self.model;
        c.rect(
            (
                x,
                86,
                314,
                if self.floating() {
                    self.pop_rect().3
                } else {
                    h - 86
                },
            ),
            0,
            BG,
        );
        c.rect(
            (
                x + 313,
                86,
                1,
                if self.floating() {
                    self.pop_rect().3
                } else {
                    h - 86
                },
            ),
            0,
            LINE,
        );
        let title = match p {
            A::Spaces => "Рабочие пространства",
            A::SpaceOpts(i) => &m.spaces[i].title,
            A::TabOpts(_) => "Вкладка",
            A::MoveList(_) => "Переместить в…",
            A::NewSpace => "Новое пространство",
            A::EditSpace(_) => "Изменить пространство",
            A::Search => "Все вкладки",
            A::Marks => "Закладки",
            A::History => "История",
            A::Privacy => "Конфиденциальность",
            A::Extensions => "Расширения",
            A::Settings => "Настройки",
            A::AddDial => "Добавить сайт",
            A::NewGroup => "Новая группа",
            A::EditGroup(_) => "Переименовать группу",
            A::EditDial(_) => "Название плитки",
            _ => "Lira",
        };
        c.text(title, (x + 16, 94, 249, 42), 18, WHITE, 1, false);
        c.button(
            A::Hide,
            (x + 269, 101, 28, 28),
            0xe711,
            "Скрыть панель",
            DIM,
        );
        let row = |c: &mut Canvas, y: i32, a: A, icon: u32, label: &str, active: bool| {
            let r = (x + 10, y, 293, 32);
            if active {
                c.rect(r, 7, 0xff3d4c68);
            }
            let fg = if active { ACC } else { c.hover_ink(a, WHITE) };
            c.icon(icon, (x + 14, y, 37, 36), 16, fg);
            c.text(label, (x + 54, y - 1, 244, 36), 14, fg, 0, false);
            c.hit(r, a, label);
        };
        let input = |c: &mut Canvas, placeholder: &str| {
            c.rect((x + 14, 144, 285, 37), 8, LINE);
            c.rect((x + 15, 145, 283, 35), 7, INPUT);
            if self.preview {
                c.text(placeholder, (x + 25, 144, 256, 37), 14, DIM, 0, false);
            }
        };
        let primary = |c: &mut Canvas, y, a, s: &str| {
            let r = (x + 15, y, 282, 37);
            c.rect(r, 8, if c.hover == a { 0xff4a6eb4 } else { 0xff395da3 });
            c.text(s, r, 14, WHITE, 1, true);
            c.hit(r, a, s);
        };
        match p {
            A::SpaceOpts(i) => {
                row(
                    c,
                    147,
                    A::EditSpace(i),
                    0xe70f,
                    "Изменить пространство",
                    false,
                );
                row(
                    c,
                    185,
                    A::SleepSpace(i),
                    0xe708,
                    "Усыпить фоновые вкладки",
                    false,
                );
                row(c, 223, A::Unload(i), 0xe74c, "Выгрузить из памяти", false);
                row(
                    c,
                    261,
                    A::CopyLinks(i),
                    0xe8c8,
                    "Копировать все ссылки",
                    false,
                );
                row(
                    c,
                    295,
                    A::PasteLinks(i),
                    0xe77f,
                    "Вставить ссылки из Vivaldi",
                    false,
                );
                if i > 0 {
                    row(c, 329, A::MoveSpace(i, -1), 0xe74a, "Поднять выше", false);
                }
                if i + 1 < m.spaces.len() {
                    row(c, 367, A::MoveSpace(i, 1), 0xe74b, "Опустить ниже", false);
                }
                if m.spaces.len() > 1 {
                    row(
                        c,
                        406,
                        A::DelSpace(i),
                        0xe74d,
                        "Удалить пространство",
                        false,
                    );
                }
                row(c, 455, A::Spaces, 0xe72b, "Все пространства", false);
            }
            A::NewGroup | A::EditGroup(_) => {
                input(c, "Название группы");
                primary(c, 196, A::SaveSpace, "Сохранить");
                if let A::EditGroup(i) = p {
                    if i != 0 {
                        row(c, 239, A::RemoveGroup(i), 0xe74d, "Убрать группу", false);
                    }
                }
            }
            A::AddDial => {
                input(c, "Адрес сайта");
                primary(c, 206, A::SaveSpace, "Добавить на экспресс-панель");
            }
            A::EditDial(i) => {
                input(c, "Название сайта");
                primary(c, 195, A::SaveSpace, "Сохранить");
                row(
                    c,
                    238,
                    A::DeleteDial(i),
                    0xe74d,
                    "Убрать с экспресс-панели",
                    false,
                );
            }
            A::TabOpts(t) => {
                if let Some(tab) = m.get(t) {
                    c.text(tab.link.name(), (x + 15, 138, 267, 32), 13, DIM, 0, false);
                    row(
                        c,
                        180,
                        A::Pin(t),
                        0xe718,
                        if tab.pin {
                            "Открепить"
                        } else {
                            "Закрепить"
                        },
                        false,
                    );
                    row(c, 218, A::Duplicate(t), 0xe8c8, "Дублировать", false);
                    row(
                        c,
                        256,
                        A::MoveList(t),
                        0xe8a9,
                        "Перенести в пространство",
                        false,
                    );
                    row(
                        c,
                        294,
                        A::Keep(t),
                        0xe708,
                        if tab.keep {
                            "Разрешить спящий режим"
                        } else {
                            "Никогда не усыплять"
                        },
                        tab.keep,
                    );
                    if let Some(v) = self.views.get(&t) {
                        row(
                            c,
                            332,
                            A::Mute(t),
                            0xe74f,
                            if v.muted {
                                "Включить звук"
                            } else {
                                "Выключить звук"
                            },
                            false,
                        );
                    }
                    row(c, 380, A::Close(t), 0xe711, "Закрыть вкладку", false);
                }
            }
            A::Privacy => {
                for (i, (on, a, t)) in [
                    (m.protect, A::Protect, "Фильтр рекламы и трекеров"),
                    (m.strict, A::Strict, "Строгая защита WebView2"),
                    (m.remember, A::Remember, "Вести историю Lira"),
                    (m.restore, A::Restore, "Восстанавливать вкладки"),
                ]
                .into_iter()
                .enumerate()
                {
                    row(
                        c,
                        144 + i as i32 * 41,
                        a,
                        if on { 0xe73e } else { 0xe739 },
                        t,
                        on,
                    );
                }
                c.text(
                    &format!("Блокировок за сеанс — {}", self.counter.get()),
                    (x + 17, 314, 285, 28),
                    13,
                    DIM,
                    1,
                    false,
                );
                c.text(
                    "Списки вкладок и история хранятся",
                    (x + 17, 353, 285, 21),
                    13,
                    DIM,
                    0,
                    false,
                );
                c.text(
                    "локально. У сайтов есть свои данные.",
                    (x + 17, 373, 285, 21),
                    13,
                    DIM,
                    0,
                    false,
                );
                row(c, 406, A::Clear, 0xe74d, "Очистить историю Lira", false);
                row(
                    c,
                    446,
                    A::ClearData,
                    0xe894,
                    "Очистить кеш и данные сайтов",
                    false,
                );
            }
            _ => {
                for (i, (a, ic, title, key)) in [
                    (A::New, 0xe710, "Новая вкладка", "Ctrl+T"),
                    (A::Spaces, 0xe8a9, "Пространства", "Ctrl+E"),
                    (A::Search, 0xe721, "Поиск вкладок", "F2"),
                    (A::Marks, 0xe8a4, "Закладки", "Ctrl+B"),
                    (A::History, 0xe81c, "История", "Ctrl+H"),
                    (A::Downloads, 0xe896, "Загрузки", "Ctrl+J"),
                    (A::Undo, 0xe7a7, "Вернуть вкладку", "Ctrl+Shift+T"),
                    (A::Settings, 0xe713, "Настройки", "Ctrl+,"),
                    (A::WebStore, 0xe719, "Chrome Web Store", "Ctrl+Shift+E"),
                    (A::Extensions, 0xe74c, "Расширения", ""),
                    (A::Privacy, 0xea18, "Конфиденциальность", ""),
                    (A::Tasks, 0xe9d9, "Диспетчер задач движка", ""),
                ]
                .into_iter()
                .enumerate()
                {
                    let top = 130 + i as i32 * 32;
                    row(c, top, a, ic, title, false);
                    c.text(key, (x + 209, top, 91, 32), 12, 0xffacb2be, 0, true);
                }
            }
        }
    }
}
