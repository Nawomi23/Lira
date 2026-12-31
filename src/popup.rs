use super::*;
use Action as A;
const SPACE_MENU_SIZE: (i32, i32) = (174, 141);
impl App {
    fn space_row_offset(row: usize, count: usize) -> i32 {
        let j = row as i32;
        9 + 44 * j + 12 * j / (count as i32 - 1).max(1)
    }
    fn space_context_rect(&self, i: usize) -> R {
        let (x, y, w, _) = self.pop_rect();
        let (mw, mh) = SPACE_MENU_SIZE;
        let n = self.ws_rows();
        let first = self.scroll.min(self.model.spaces.len().saturating_sub(n));
        let row = i.saturating_sub(first).min(n.saturating_sub(1));
        let top = y + Self::space_row_offset(row, n);
        (x + w + 4, top.min(self.h - mh - 4).max(0), mw, mh)
    }
    pub(super) unsafe fn dismiss_space_context(&mut self) {
        if self.space_target.take().is_none() {
            return;
        }
        self.space_hover = A::None;
        self.space_hits.clear();
        self.expose_popup(self.space_popup);
        ShowWindow(self.space_popup, SW_HIDE);
        InvalidateRect(self.popup, null(), 0);
    }
    pub(super) unsafe fn open_space_context(&mut self, action: A) {
        let A::SpaceContext(i, _, _) = action else {
            return;
        };
        if i >= self.model.spaces.len() {
            return;
        }
        if !matches!(
            self.panel,
            A::Spaces | A::SpaceChoices | A::EditSpace(_) | A::NewSpace
        ) {
            self.pane(action);
            return;
        }
        if self.space_popup.is_null() {
            return;
        }
        self.space_hits.clear();
        self.space_hover = A::None;
        self.space_target = Some(i);
        self.place_space_context(i);
        InvalidateRect(self.popup, null(), 0);
    }
    unsafe fn place_space_context(&self, i: usize) {
        let (x, y, w, h) = self.space_context_rect(i);
        let d = self.px(18);
        self.expose_popup(self.space_popup);
        let region = CreateRoundRectRgn(0, 0, self.px(w) + 1, self.px(h) + 1, d, d);
        if SetWindowRgn(self.space_popup, region, 0) == 0 {
            DeleteObject(region);
        }
        SetWindowPos(
            self.space_popup,
            HWND_TOP,
            self.px(x),
            self.px(y),
            self.px(w),
            self.px(h),
            SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOCOPYBITS,
        );
        InvalidateRect(self.space_popup, null(), 0);
    }
    pub fn floating(&self) -> bool {
        matches!(
            self.panel,
            A::Suggestions
                | A::Downloads
                | A::Engines
                | A::Notes
                | A::History
                | A::Marks
                | A::Search
                | A::Settings
                | A::Privacy
                | A::Spaces
                | A::MoveList(_)
                | A::Widgets
                | A::WidgetMenu(_)
                | A::Account
                | A::Profiles
                | A::EditPerson(_)
                | A::City
                | A::TabList
                | A::NewGroup
                | A::EditGroup(_)
                | A::SpaceChoices
                | A::SpaceOpts(_)
                | A::SpaceContext(..)
                | A::NewSpace
                | A::EditSpace(_)
                | A::TabOpts(_)
                | A::Menu
                | A::RightMenu
                | A::Extensions
                | A::Catalog
                | A::Customize
                | A::EditDial(_)
                | A::AddDial
        )
    }
    fn ws_rows(&self) -> usize {
        let footer = match self.panel {
            A::EditSpace(_) | A::NewSpace => 294,
            A::SpaceChoices => 153,
            _ => 87,
        };
        self.model
            .spaces
            .len()
            .min(((self.h - 43 - footer) / 44).clamp(1, 10) as usize)
    }
    pub fn popup_scroll_max(&self) -> usize {
        if matches!(self.panel, A::History | A::Search | A::Marks) {
            self.library_limit()
        } else if self.panel == A::Downloads {
            self.downloads_limit()
        } else if self.panel == A::Profiles {
            self.people.others.len().saturating_sub(5)
        } else if self.panel == A::Extensions {
            self.extensions.len().saturating_sub(5)
        } else if self.panel == A::TabList {
            self.model.closed.len().saturating_sub(9)
        } else {
            self.model.spaces.len().saturating_sub(self.ws_rows())
        }
    }
    pub fn pop_rect(&self) -> R {
        let anchor = |a: A| self.hits.iter().find(|p| p.1 == a).map(|p| p.0);
        match self.panel {
            A::SpaceContext(_, x, y) => {
                let (w, h) = SPACE_MENU_SIZE;
                let left = if x + w + 4 > self.w { x - w } else { x };
                let top = if y + h + 4 > self.h { y - h } else { y };
                return (left.max(0), top.max(0), w, h);
            }
            A::Downloads => return self.downloads_rect(),
            A::History | A::Marks | A::Search => {
                let width = 544.min(self.w - self.rail() - 16).max(220);
                let top = if self.right_anchor || self.rail() > 0 {
                    84
                } else {
                    41
                };
                return (
                    if self.right_anchor {
                        self.w - width - 10
                    } else {
                        self.rail() + 6
                    },
                    top,
                    width,
                    (self.h - top - 8).min(self.library_height()).max(225),
                );
            }
            A::Engines => {
                let (x, y, _, h) = self.search_rect();
                return (x, y + h + 6, 186, 120);
            }
            A::Notes => return (self.w - 380, self.h - 418, 356, 346),
            A::Settings => {
                let w = (self.w - 30).clamp(580, 1010);
                let h = (self.h - 98).clamp(390, 760);
                let top = ((self.h - h) / 2).max(84).min(self.h - h - 6).max(0);
                return ((self.w - w) / 2, top, w, h);
            }
            A::Privacy => {
                let height = 405;
                return (
                    if self.right_anchor { self.w - 324 } else { 6 },
                    if self.right_anchor { 84 } else { 41 },
                    314,
                    height,
                );
            }
            A::Suggestions if self.center_suggestions => {
                let (x, y, w, h) = self.search_rect();
                return (x, y + h + 7, w, 12 + 46 * self.suggestions.len() as i32);
            }
            A::Suggestions => {
                return (
                    187,
                    80,
                    self.w - 297,
                    12 + 46 * self.suggestions.len() as i32,
                )
            }
            A::Spaces | A::MoveList(_) | A::NewSpace | A::EditSpace(_) | A::SpaceChoices => {
                let footer = match self.panel {
                    A::NewSpace | A::EditSpace(_) => 294,
                    A::SpaceChoices => 153,
                    _ => 75,
                };
                return (59, 36, 250, 44 * self.ws_rows() as i32 + footer);
            }
            A::TabList => {
                return (
                    self.w - 460,
                    37,
                    310,
                    142 + 33 * self.model.closed.len().min(9) as i32,
                )
            }
            A::Account => return (self.w - 416, 84, 406, 370),
            A::Profiles => {
                let n = self.people.others.len().min(5) as i32;
                return (
                    self.w - 362,
                    84,
                    352,
                    if n == 0 { 255 } else { 288 + 42 * n },
                );
            }
            A::EditPerson(_) => return (self.w - 362, 84, 352, 424),
            A::City => return ((self.w - 430) / 2, ((self.h - 408) / 2).max(84), 430, 408),
            A::Widgets | A::WidgetMenu(_) => {
                let (x, y) = self.widget_point.unwrap_or((self.w / 2, self.h - 108));
                let ht = match self.panel {
                    A::Widgets => 175,
                    A::WidgetMenu(true) => 242,
                    _ => 206,
                };
                return (
                    (x - 224).clamp(5, (self.w - 271).max(5)),
                    if y + ht + 14 < self.h {
                        y + 8
                    } else {
                        (y - ht - 8).max(84)
                    },
                    266,
                    ht,
                );
            }
            A::NewGroup | A::EditGroup(_) => {
                return (
                    self.left() + (self.w - self.left()) / 2 - 157,
                    134,
                    314,
                    201,
                )
            }
            A::EditDial(_) | A::AddDial => {
                let edit = matches!(self.panel, A::EditDial(_));
                let tile = if let A::EditDial(i) = self.panel {
                    A::Dial(i)
                } else {
                    A::AddDial
                };
                let (x, y, w, h) = anchor(tile).unwrap_or((self.w / 2, self.h / 2, 0, 0));
                let height = if edit { 198 } else { 172 };
                let top = if y + h + height + 40 < self.h {
                    y + h + 5
                } else {
                    (y - height - 6).max(86)
                };
                return (
                    (x + w / 2 - 157).clamp(8, (self.w - 322).max(8)),
                    top,
                    314,
                    height,
                );
            }
            A::TabOpts(t) => {
                return (
                    anchor(A::Tab(t))
                        .map_or(114, |r| r.0)
                        .clamp(6, (self.w - 320).max(6)),
                    41,
                    314,
                    349,
                )
            }
            A::RightMenu => return (self.w - 324, 84, 314, 437),
            A::Extensions => {
                return (
                    self.w - 354,
                    84,
                    344,
                    195 + 52 * self.extensions.len().min(5) as i32,
                )
            }
            A::Catalog => return (self.w - 672, 84, 662, 455),
            A::Customize => return (self.w - 380, 140.min(self.h - 387), 344, 372),
            _ => {}
        }
        let h = match self.panel {
            A::SpaceOpts(_) => 418,

            A::Menu => 436,
            _ => 0,
        };
        (
            if self.panel == A::Menu { 6 } else { 51 },
            41,
            314,
            h.min(self.h - 62),
        )
    }
    // Damage only pixels actually exposed by the previous child. Use
    // physical coordinates, since the current panel or DPI may have changed.
    unsafe fn expose_popup(&self, window: HWND) {
        if GetWindowLongW(window, GWL_STYLE) as u32 & WS_VISIBLE == 0 {
            return;
        }
        let mut r = RECT::default();
        if GetWindowRect(window, &mut r) != 0 {
            MapWindowPoints(null_mut(), self.hwnd, (&mut r as *mut RECT).cast(), 2);
            InvalidateRect(self.hwnd, &r, 0);
        }
    }
    pub unsafe fn popup_layout(&self) {
        if !self.floating() {
            if GetWindowLongW(self.popup, GWL_STYLE) as u32 & WS_VISIBLE != 0 {
                self.expose_popup(self.popup);
                ShowWindow(self.popup, SW_HIDE);
            }
            return;
        }
        let (x, y, w, h) = self.pop_rect();
        let d = self.px(18);
        let mut old = RECT::default();
        GetWindowRect(self.popup, &mut old);
        let mut prev = POINT {
            x: old.left,
            y: old.top,
        };
        ScreenToClient(self.hwnd, &mut prev);
        let changed = prev.x != self.px(x)
            || prev.y != self.px(y)
            || old.right - old.left != self.px(w)
            || old.bottom - old.top != self.px(h)
            || GetWindowLongW(self.popup, GWL_STYLE) as u32 & WS_VISIBLE == 0;
        if changed {
            // Moving a rounded region may expose portions of the old panel,
            // including the corners outside its new clipping region.
            self.expose_popup(self.popup);
            let region = CreateRoundRectRgn(0, 0, self.px(w) + 1, self.px(h) + 1, d, d);
            if SetWindowRgn(self.popup, region, 0) == 0 {
                DeleteObject(region);
            }
            SetWindowPos(
                self.popup,
                HWND_TOP,
                self.px(x),
                self.px(y),
                self.px(w),
                self.px(h),
                SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOCOPYBITS,
            );
        }
        if self.panel == A::Account {
            if self.cloud.input() {
                SetWindowPos(
                    self.edit,
                    HWND_TOP,
                    self.px(x + 32),
                    self.px(y + 160),
                    self.px(w - 64),
                    self.px(21),
                    SWP_SHOWWINDOW | SWP_NOACTIVATE,
                );
            } else {
                ShowWindow(self.edit, SW_HIDE);
            }
        }
        if matches!(self.panel, A::Settings | A::Notes) {
            let (left, top, width) = if self.panel == A::Settings {
                let (sx, sy, sw, _) = settings::search_box(w);
                (sx + 38, sy + 8, sw - 52)
            } else {
                (28, 58, w - 87)
            };
            SetWindowPos(
                self.edit,
                HWND_TOP,
                self.px(x + left),
                self.px(y + top),
                self.px(width),
                self.px(21),
                SWP_SHOWWINDOW | SWP_NOACTIVATE,
            );
        }
        if matches!(self.panel, A::City | A::EditPerson(_)) {
            let (top, width) = if self.panel == A::City {
                (64, w - 148)
            } else {
                (87, w - 62)
            };
            SetWindowPos(
                self.edit,
                HWND_TOP,
                self.px(x + 31),
                self.px(y + top),
                self.px(width),
                self.px(21),
                SWP_SHOWWINDOW | SWP_NOACTIVATE,
            );
        }
        if matches!(self.panel, A::History | A::Marks | A::Search) {
            SetWindowPos(
                self.edit,
                HWND_TOP,
                self.px(x + 53),
                self.px(y + 58),
                self.px(w - 78),
                self.px(21),
                SWP_SHOWWINDOW | SWP_NOACTIVATE,
            );
        }
        if matches!(
            self.panel,
            A::EditGroup(_) | A::NewGroup | A::EditDial(_) | A::AddDial
        ) {
            SetWindowPos(
                self.edit,
                HWND_TOP,
                self.px(x + 25),
                self.px(y + 66),
                self.px(260),
                self.px(21),
                SWP_SHOWWINDOW | SWP_NOACTIVATE,
            );
        }
        if matches!(self.panel, A::NewSpace | A::EditSpace(_)) {
            SetWindowPos(
                self.edit,
                HWND_TOP,
                self.px(x + 56),
                self.px(y + h - 252),
                self.px(175),
                self.px(21),
                SWP_SHOWWINDOW | SWP_NOACTIVATE,
            );
        }
        if self.panel == A::Catalog {
            SetWindowPos(
                self.edit,
                HWND_TOP,
                self.px(x + 53),
                self.px(y + 64),
                self.px(w - 89),
                self.px(21),
                SWP_SHOWWINDOW | SWP_NOACTIVATE,
            );
        }
        if let Some(i) = self.space_target {
            self.place_space_context(i);
        }
        InvalidateRect(self.popup, null(), 0);
    }
    fn draw_space_context(&self, c: &mut Canvas, i: usize) {
        let (x, y) = (self.rail(), 86);
        let (w, h) = SPACE_MENU_SIZE;
        c.rect((x, y, w, h), 0, 0xff212121);
        c.rect((x, y + 93, w, 1), 0, 0xff555555);
        // One window owns the session. A second writer would lose tabs.
        for (dy, label, action) in [
            (2, "Открыть в новом окне", None),
            (30, "Изменить пространство", Some(A::EditSpace(i))),
            (
                58,
                "Удалить пространство",
                (self.model.spaces.len() > 1).then_some(A::DelSpace(i)),
            ),
            (103, "Копировать все ссылки", Some(A::CopyLinks(i))),
        ] {
            let row = (x + 4, y + dy, w - 8, 28);
            if let Some(a) = action {
                if c.hover == a {
                    c.rect(row, 5, 0xff383838);
                }
                c.hit(row, a, label);
            }
            c.text(
                label,
                (x + 22, y + dy, w - 27, 28),
                12,
                if action.is_some() {
                    0xfffafafa
                } else {
                    0xff999999
                },
                0,
                false,
            );
        }
    }
    pub fn compact(&self, c: &mut Canvas) {
        c.set_look(&self.model.look);
        if let A::SpaceContext(i, _, _) = self.panel {
            return self.draw_space_context(c, i);
        }
        if self.panel == A::Account {
            return self.account_panel(c);
        }
        if self.panel == A::Downloads {
            return self.downloads_panel(c);
        }
        if matches!(self.panel, A::Profiles | A::EditPerson(_)) {
            return self.profile_popup(c);
        }
        if self.panel == A::City {
            return self.city_popup(c);
        }
        if matches!(self.panel, A::Widgets | A::WidgetMenu(_)) {
            return self.widgets(c);
        }
        if matches!(self.panel, A::Engines | A::Notes) {
            return self.art_pop(c);
        }
        if self.panel == A::Settings {
            return self.settings(c);
        }
        if matches!(self.panel, A::History | A::Marks | A::Search) {
            return self.library(c);
        }
        if self.panel == A::Suggestions {
            let x = self.rail();
            let y = 86;
            let (_, _, w, h) = self.pop_rect();
            c.rect((x, y, w, h), 0, 0xff292929);
            for (i, (title, url, tab)) in self.suggestions.iter().enumerate() {
                let a = A::Suggest(i);
                let ty = y + 6 + 46 * i as i32;
                let r = (x + 6, ty, w - 12, 45);
                if self.choice == i {
                    c.rect(
                        r,
                        9,
                        if self.model.look.classic {
                            0xff3d4c68
                        } else {
                            0xff24242b
                        },
                    );
                }
                c.icon(
                    if i == 0 {
                        0xe721
                    } else if tab.is_some() {
                        0xe8a9
                    } else {
                        0xe774
                    },
                    (x + 9, ty, 33, 45),
                    15,
                    WHITE,
                );
                c.text(
                    title,
                    (x + 43, ty + 1, w - 75, 23),
                    13,
                    c.hover_ink(a, WHITE),
                    0,
                    false,
                );
                c.text(url, (x + 43, ty + 21, w - 75, 21), 12, 0xffaebdd6, 0, false);
                c.hit(r, a, title);
            }
            return;
        }
        if self.panel == A::Customize {
            return self.appearance(c);
        }
        if self.panel == A::Extensions || self.panel == A::Catalog {
            return self.gallery(c);
        }
        let x = self.rail();
        let y = 86;
        let m = &self.model;
        let h = self.pop_rect().3;
        c.rect((x, y, 314, h), 0, BG);
        if matches!(
            self.panel,
            A::Spaces | A::MoveList(_) | A::EditSpace(_) | A::NewSpace | A::SpaceChoices
        ) {
            self.workspace_menu(c);
        } else if self.panel == A::TabList {
            c.text("Вкладки", (x + 15, y + 9, 243, 29), 15, WHITE, 1, false);
            c.button(A::Hide, (x + 271, y + 7, 27, 27), 0xe711, "Закрыть", DIM);
            for (j, (action, title, ic)) in [
                (A::Search, "Поиск по вкладкам             F2", 0xe721),
                (A::Undo, "Вернуть вкладку      Ctrl+Shift+T", 0xe72a),
            ]
            .into_iter()
            .enumerate()
            {
                let rect = (x + 7, y + 39 + j as i32 * 33, 295, 32);
                c.icon(ic, (x + 11, rect.1, 31, 32), 15, WHITE);
                c.text(
                    title,
                    (x + 43, rect.1, 247, 32),
                    13,
                    c.hover_ink(action, WHITE),
                    0,
                    false,
                );
                c.hit(rect, action, title);
            }
            c.text(
                "Недавно закрытые",
                (x + 16, y + 104, 280, 30),
                12,
                DIM,
                0,
                false,
            );
            for (i, t) in m
                .closed
                .iter()
                .skip(self.scroll.min(self.popup_scroll_max()))
                .take(9)
                .enumerate()
            {
                let rect = (x + 9, y + 134 + i as i32 * 33, 290, 32);
                let a = A::Reopen(t.id);
                if !self.favicon(c, &t.link.url, x + 17, rect.1 + 7, 18) {
                    if t.link.url.is_empty() {
                        c.speed_dial_icon(x + 20, rect.1 + 10, WHITE, BG);
                    } else {
                        c.icon(0xe774, (x + 15, rect.1, 22, 32), 14, DIM);
                    }
                }
                c.text(
                    t.link.name(),
                    (x + 44, rect.1, 246, 32),
                    13,
                    c.hover_ink(a, WHITE),
                    0,
                    false,
                );
                c.hit(rect, a, t.link.name());
            }
        } else {
            self.side(c);
        }
    }
    fn workspace_menu(&self, c: &mut Canvas) {
        let x = self.rail();
        let y = 86;
        let m = &self.model;
        let h = self.pop_rect().3;
        let edit = matches!(self.panel, A::NewSpace | A::EditSpace(_));
        let n = self.ws_rows();
        let first = self.scroll.min(m.spaces.len() - n);
        c.rect((x, y, 250, h), 0, BG);
        for (j, (i, w)) in m.spaces.iter().enumerate().skip(first).take(n).enumerate() {
            let top = y + Self::space_row_offset(j, n);
            if self.space_target == Some(i) {
                c.rect((x + 6, top + 1, 238, 42), 7, 0x1cffffff);
            }
            if j + 1 == n && !edit {
                c.rect((x + 13, y + 44 * n as i32 + 26, 224, 1), 0, 0xff34353a);
            }
            let action = if let A::MoveList(t) = self.panel {
                A::Transfer(t, i)
            } else {
                A::Space(i)
            };
            let pencil = self.panel == A::Spaces;
            let r = (x + 6, top, if pencil { 202 } else { 238 }, 44);
            c.workspace_icon(w.icon, x + 28, top + 22, WHITE);
            c.text(
                &w.title,
                (x + 53, top + 3, 128, 21),
                13,
                c.hover_ink(action, WHITE),
                0,
                false,
            );
            let num = w.tabs.len();
            let noun = match (num % 100, num % 10) {
                (11..=14, _) => "вкладок",
                (_, 1) => "вкладка",
                (_, 2..=4) => "вкладки",
                _ => "вкладок",
            };
            c.text(
                &format!("{num} {noun}"),
                (x + 53, top + 22, 126, 18),
                12,
                0xffb5bbc5,
                0,
                false,
            );
            c.hit(r, action, &w.title);
            if i == m.current {
                c.space_check(x + 194, top + 22, WHITE);
            }
            if pencil {
                let edit = A::EditSpace(i);
                c.space_pencil(x + 225, top + 22, c.hover_ink(edit, DIM));
                c.hit((x + 208, top + 4, 35, 36), edit, "Изменить пространство");
            }
        }
        if edit {
            let top = y + h - 264;
            c.rect((x + 6, top, 238, 218), 9, 0xff1d1e23);
            c.workspace_icon(self.selection, x + 28, top + 22, WHITE);
            c.rect((x + 49, top + 7, 190, 30), 6, ACC);
            c.rect((x + 51, top + 9, 186, 26), 4, 0xff212121);
            if self.preview {
                c.text(
                    if let A::EditSpace(i) = self.panel {
                        &m.spaces[i].title
                    } else {
                        "Новое пространство"
                    },
                    (x + 55, top + 8, 179, 26),
                    13,
                    WHITE,
                    0,
                    false,
                );
            }
            for k in 0..workspace_icons::COUNT {
                let cx = x + 27 + 28 * (k as i32 % 8);
                let cy = top + 60 + 35 * (k as i32 / 8);
                let r = (cx - 14, cy - 16, 28, 32);
                if self.selection == k || c.hover == A::PickIcon(k) {
                    c.rect(
                        (cx - 13, cy - 14, 26, 28),
                        6,
                        if self.selection == k {
                            0xff484950
                        } else {
                            0xff303139
                        },
                    );
                }
                c.workspace_icon(k, cx, cy, WHITE);
                c.hit(r, A::PickIcon(k), workspace_icons::name(k));
            }
            if let A::EditSpace(i) = self.panel {
                c.button(
                    A::SpaceOpts(i),
                    (x + 206, top + 224, 32, 28),
                    0xe712,
                    "Другие действия",
                    DIM,
                );
            }
            for (i, (t, a)) in [
                (
                    if self.panel == A::NewSpace {
                        "Создать"
                    } else {
                        "Сохранить"
                    },
                    A::SaveSpace,
                ),
                ("Отмена", A::Spaces),
            ]
            .into_iter()
            .enumerate()
            {
                let r = (x + 12 + 91 * i as i32, top + 224, 85, 28);
                c.rect(r, 5, if i == 0 { ACC } else { 0xff242424 });
                c.rect((r.0 + 1, r.1 + 1, 83, 26), 4, BAR);
                c.text(
                    t,
                    r,
                    13,
                    if i == 0 { ACC } else { c.hover_ink(a, WHITE) },
                    0,
                    true,
                );
                c.hit(r, a, t);
            }
        } else {
            let top = y + 44 * n as i32 + 36;
            c.rect((x + 12, top, 174, 28), 5, 0xff222222);
            c.rect((x + 13, top + 1, 172, 26), 4, BAR);
            if matches!(self.panel, A::MoveList(_)) {
                c.text("Отмена", (x + 17, top, 165, 27), 13, WHITE, 0, true);
                c.hit((x + 12, top, 174, 28), A::Hide, "Отмена");
            } else {
                c.text(
                    "Создать пространство",
                    (x + 22, top, 146, 27),
                    13,
                    c.hover_ink(A::NewSpace, WHITE),
                    0,
                    false,
                );
                c.poly(
                    &[
                        (x + 170, top + 12),
                        (x + 179, top + 12),
                        (x + 175, top + 17),
                    ],
                    DIM,
                );
                c.hit((x + 12, top, 150, 28), A::NewSpace, "Создать пространство");
                c.hit((x + 162, top, 24, 28), A::SpaceChoices, "Варианты создания");
                if self.panel == A::SpaceChoices {
                    for (j, (a, t)) in [
                        (A::NewSpace, "Создать пространство"),
                        (A::WithTab, "С текущей вкладкой"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let r = (x + 10, top + 33 + 34 * j as i32, 230, 33);
                        c.text(
                            t,
                            (x + 18, r.1, 218, 33),
                            13,
                            c.hover_ink(a, WHITE),
                            0,
                            false,
                        );
                        c.hit(r, a, t);
                    }
                }
            }
        }
    }
}
const FAINT_POP: u32 = 0xff86888d;
pub unsafe extern "system" fn popup_proc(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    if msg == WM_ERASEBKGND {
        return 1;
    }
    if msg == WM_PAINT {
        if !APP.with(|a| a.try_borrow_mut().is_ok()) {
            ValidateRect(h, null());
            PostMessageW(GetParent(h), REPAINT, 0, 0);
            return 0;
        }
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut ps);
        APP.with(|a| {
            if let Ok(mut app) = a.try_borrow_mut() {
                if let Some(s) = app.as_mut() {
                    let nested = h == s.space_popup;
                    let (w, ht, hover) = if nested {
                        if s.space_target.is_none() {
                            return;
                        }
                        (SPACE_MENU_SIZE.0, SPACE_MENU_SIZE.1, s.space_hover)
                    } else {
                        let (_, _, w, ht) = s.pop_rect();
                        (w, ht, s.pop_hover)
                    };
                    if ht > 0 {
                        let mut c = Canvas::new(dc, s.px(w + 1), s.px(ht + 1), s.scale, hover);
                        c.set_look(&s.model.look);
                        c.rect((0, 0, w + 1, ht + 1), 0, BG);
                        GdipTranslateWorldTransform(c.g, -(s.rail() as f32), -86., 0);
                        if nested {
                            if let Some(i) = s.space_target {
                                s.draw_space_context(&mut c, i);
                            }
                        } else {
                            s.compact(&mut c);
                        }
                        GdipFlush(c.g, 1);
                        BitBlt(dc, 0, 0, s.px(w + 1), s.px(ht + 1), c.dc, 0, 0, SRCCOPY);
                        let hits = if nested {
                            &mut s.space_hits
                        } else {
                            &mut s.pop_hits
                        };
                        *hits = std::mem::take(&mut c.hits);
                    }
                }
            }
        });
        EndPaint(h, &ps);
        return 0;
    }
    if matches!(
        msg,
        WM_LBUTTONUP | WM_RBUTTONUP | WM_MOUSEMOVE | WM_MOUSELEAVE | WM_MOUSEWHEEL | WM_LBUTTONDOWN
    ) {
        APP.with(|a| {
            if let Ok(mut app) = a.try_borrow_mut() {
                if let Some(s) = app.as_mut() {
                    let x = s.logical(lp as i16 as i32) + s.rail();
                    let y = s.logical((lp >> 16) as i16 as i32) + 86;
                    let nested = h == s.space_popup;
                    let hits = if nested { &s.space_hits } else { &s.pop_hits };
                    let hit = hits
                        .iter()
                        .rev()
                        .find(|p| inside(p.0, x, y))
                        .map_or(A::None, |p| p.1);
                    match msg {
                        WM_MOUSEWHEEL => {
                            s.dismiss_space_context();
                            if nested {
                                return;
                            }
                            let d = if (wp >> 16) as i16 > 0 { -1 } else { 1 };
                            if s.panel == A::Suggestions {
                                s.choice = s
                                    .choice
                                    .saturating_add_signed(d)
                                    .min(s.suggestions.len().saturating_sub(1));
                            } else {
                                s.scroll =
                                    s.scroll.saturating_add_signed(d).min(s.popup_scroll_max());
                            }
                            s.pop_hits.clear();
                            InvalidateRect(h, null(), 0);
                        }
                        WM_MOUSEMOVE | WM_MOUSELEAVE => {
                            let mut t = TRACKMOUSEEVENT {
                                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                                dwFlags: TME_LEAVE,
                                hwndTrack: h,
                                dwHoverTime: 0,
                            };
                            if msg == WM_MOUSEMOVE {
                                TrackMouseEvent(&mut t);
                            }
                            let a = if msg == WM_MOUSELEAVE { A::None } else { hit };
                            let hover = if nested {
                                &mut s.space_hover
                            } else {
                                &mut s.pop_hover
                            };
                            if *hover != a {
                                *hover = a;
                                InvalidateRect(h, null(), 0);
                            }
                        }
                        WM_LBUTTONDOWN => {
                            if !nested {
                                s.dismiss_space_context();
                            }
                            s.pressed = hit;
                            SetCapture(h);
                        }
                        WM_LBUTTONUP => {
                            ReleaseCapture();
                            let a = s.pressed;
                            s.pressed = A::None;
                            if a == hit && hit != A::None {
                                post(Event::Do(hit));
                            } else if let (A::Space(i), A::Space(j)) = (a, hit) {
                                s.model.swap(i, j);
                                s.sync();
                            }
                        }
                        WM_RBUTTONUP => {
                            if nested {
                                return;
                            }
                            if let A::Space(i) | A::EditSpace(i) = hit {
                                let (px, py, _, _) = s.pop_rect();
                                post(Event::Do(A::SpaceContext(
                                    i,
                                    px + x - s.rail(),
                                    py + y - 86,
                                )));
                            }
                        }
                        _ => {}
                    }
                }
            }
        });
        return 0;
    }
    DefWindowProcW(h, msg, wp, lp)
}
