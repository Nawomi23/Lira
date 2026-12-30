use super::*;
use Action as A;
const MUTED: u32 = 0xffadb2be;
const INK: u32 = 0xfff3f4f8;
const EDGE: u32 = 0xff42454b;
const BG_LIST: u32 = BG;
const ROW: i32 = 35;

fn date_label([y, m, d]: [u16; 3], now: SYSTEMTIME) -> String {
    if y == 0 {
        return "Ранее · без даты".into();
    }
    if (y, m, d) == (now.wYear, now.wMonth, now.wDay) {
        return "Сегодня".into();
    }
    let leap = y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    let last = match m {
        2 => {
            if leap {
                29
            } else {
                28
            }
        }
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    let tomorrow = if d < last {
        (y, m, d + 1)
    } else if m == 12 {
        (y.saturating_add(1), 1, 1)
    } else {
        (y, m.saturating_add(1), 1)
    };
    if tomorrow == (now.wYear, now.wMonth, now.wDay) {
        return "Вчера".into();
    }
    format!("{d:02}.{m:02}.{y:04}")
}
fn domain(link: &Link) -> String {
    if link.url.is_empty() {
        return "Экспресс-панель".into();
    }
    url::Url::parse(&link.url)
        .ok()
        .and_then(|u| {
            u.host_str()
                .map(|s| s.trim_start_matches("www.").to_owned())
        })
        .unwrap_or_default()
}
impl App {
    // Keep the search box stationary while the user is filtering the list.
    pub fn library_height(&self) -> i32 {
        let mut height = 148;
        if self.panel == A::History {
            let mut last = None;
            for link in &self.model.history {
                let day = link.visited.map(|t| [t[0], t[1], t[2]]).unwrap_or_default();
                height += ROW + if last == Some(day) { 0 } else { 26 };
                last = Some(day);
                if height >= 588 {
                    break;
                }
            }
        } else {
            let count = if self.panel == A::Search {
                self.model
                    .spaces
                    .iter()
                    .map(|s| s.tabs.len())
                    .sum::<usize>()
            } else {
                self.model.marks.len()
            };
            height += count.min(13) as i32 * ROW;
        }
        height.clamp(225, 588)
    }
    pub fn library_limit(&self) -> usize {
        let n = if self.panel == A::Search {
            self.model.matches(&self.query).len()
        } else {
            self.rows().len()
        };
        let mut space = self.pop_rect().3 - 148;
        if self.panel != A::History {
            return n.saturating_sub((space / ROW).max(1) as usize);
        }
        let rows = self.rows();
        let mut last = None;
        for (i, &idx) in rows.iter().enumerate().rev() {
            let day = self.model.history[idx]
                .visited
                .map(|t| [t[0], t[1], t[2]])
                .unwrap_or_default();
            space -= ROW + if last == Some(day) { 0 } else { 26 };
            if space < 0 {
                return (i + 1).min(n.saturating_sub(1));
            }
            last = Some(day);
        }
        0
    }
    pub fn library(&self, c: &mut Canvas) {
        let x = self.rail();
        let y = 86;
        let (_, _, w, h) = self.pop_rect();
        let bottom = y + h;
        let m = &self.model;
        let history = self.panel == A::History;
        let search = self.panel == A::Search;
        let (heading, icon, hint) = match self.panel {
            A::History => ("История", 0xe81c, "Поиск по названию или адресу"),
            A::Marks => ("Закладки", 0xe8a4, "Поиск по закладкам"),
            _ => ("Все вкладки", 0xe8a5, "Поиск по вкладкам и пространствам"),
        };
        let tabs = if search {
            m.matches(&self.query)
        } else {
            vec![]
        };
        let links = if search { vec![] } else { self.rows() };
        let n = if search { tabs.len() } else { links.len() };
        c.rect((x, y, w, h), 9, EDGE);
        c.rect((x + 1, y + 1, w - 2, h - 2), 9, BG_LIST);
        c.icon(icon, (x + 13, y + 8, 28, 34), 19, 0xffa7c7ff);
        c.text(heading, (x + 47, y + 7, 200, 35), 17, INK, 1, false);
        c.button(
            A::Hide,
            (x + w - 42, y + 9, 30, 30),
            0xe711,
            "Закрыть",
            MUTED,
        );
        c.rect((x + 14, y + 50, w - 28, 36), 8, EDGE);
        c.rect((x + 15, y + 51, w - 30, 34), 7, 0xff212121);
        c.icon(0xe721, (x + 19, y + 50, 30, 36), 15, MUTED);
        if self.preview {
            c.text(hint, (x + 53, y + 50, w - 76, 36), 14, MUTED, 0, false);
        }
        let now = dashboard::local();
        let start = self.scroll.min(self.library_limit());
        let mut end = start;
        let mut prev = None;
        let mut top = y + 96;
        if n == 0 {
            let msg = if !self.query.trim().is_empty() {
                "Ничего не найдено"
            } else if history && !m.remember {
                "Сохранение истории отключено"
            } else if history {
                "История пока пуста"
            } else {
                "Пока нет закладок"
            };
            c.text(msg, (x + 16, top + 18, w - 32, 32), 14, MUTED, 0, true);
        }
        for i in start..n {
            let (link, open, remove, space) = if search {
                let (s, id) = tabs[i];
                let Some(t) = m.get(id) else { continue };
                (
                    &t.link,
                    A::Tab(id),
                    A::Close(id),
                    m.spaces[s].title.as_str(),
                )
            } else {
                let idx = links[i];
                (
                    if history {
                        &m.history[idx]
                    } else {
                        &m.marks[idx]
                    },
                    A::Open(idx),
                    A::Remove(idx),
                    "",
                )
            };
            let day = link.visited.map(|t| [t[0], t[1], t[2]]).unwrap_or_default();
            let header = history && prev != Some(day);
            if top + ROW + if header { 26 } else { 0 } > bottom - 52 {
                break;
            }
            if header {
                c.text(
                    &date_label(day, now),
                    (x + 18, top, w - 36, 24),
                    12,
                    0xffc7d9f9,
                    1,
                    false,
                );
                c.rect((x + 159, top + 12, w - 177, 1), 0, 0xff444444);
                top += 26;
            }
            prev = Some(day);
            let area = (x + 9, top, w - 20, ROW - 1);
            let hover = c.hover == open || c.hover == remove;
            let selected = open == A::Tab(self.active());
            if selected {
                c.rect(area, 7, 0xff333d50);
            }
            let host = domain(link);
            let xx = x + 18;
            if link.url.is_empty() {
                c.speed_dial_icon(
                    xx + 3,
                    top + 11,
                    INK,
                    if selected { 0xff333d50 } else { BG_LIST },
                );
            } else if !self.favicon(c, &link.url, xx, top + 8, 18) {
                c.icon(0xe774, (xx - 2, top + 4, 22, 26), 14, MUTED);
            }
            let tail = if history { w - 71 } else { w - 46 };
            let desc_width = (w * 28 / 100).clamp(80, 175);
            let name_width = tail - desc_width - 58;
            let name = if link.title.is_empty() && !host.is_empty() {
                &host
            } else {
                link.name()
            };
            c.text(
                name,
                (x + 46, top, name_width, ROW - 1),
                14,
                c.hover_ink(open, INK),
                0,
                false,
            );
            let detail = if search { space } else { &host };
            if detail != name {
                c.text(
                    detail,
                    (x + tail - desc_width, top, desc_width - 4, ROW - 1),
                    12,
                    MUTED,
                    0,
                    false,
                );
            }
            c.hit(area, open, &link.url);
            if history && !hover {
                if let Some([_, _, _, hr, min]) = link.visited {
                    c.text(
                        &format!("{hr:02}:{min:02}"),
                        (x + w - 67, top, 51, ROW - 1),
                        12,
                        MUTED,
                        0,
                        true,
                    );
                }
            }
            let close = (x + w - 43, top + 4, 26, 26);
            if hover {
                c.icon(0xe711, close, 12, c.hover_ink(remove, INK));
            }
            c.hit(
                close,
                remove,
                if search {
                    "Закрыть вкладку"
                } else {
                    "Удалить запись"
                },
            );
            top += ROW;
            end = i + 1;
        }
        c.rect((x + 16, bottom - 46, w - 32, 1), 0, EDGE);
        if history && !m.history.is_empty() {
            let r = (x + 11, bottom - 39, 166, 32);
            let color = if c.hover == A::Clear {
                0xffffb1b1
            } else {
                MUTED
            };
            c.icon(0xe74d, (x + 14, r.1, 28, 32), 15, color);
            c.text(
                "Очистить историю",
                (x + 46, r.1, 130, 32),
                13,
                color,
                0,
                false,
            );
            c.hit(r, A::Clear, "Очистить историю");
        }
        if n > 0 {
            let range = if n == end && start == 0 {
                format!("Всего  {n}")
            } else {
                format!("{}–{} из {n}", start + 1, end)
            };
            c.text(
                &range,
                (x + w - 215, bottom - 39, 136, 32),
                12,
                MUTED,
                0,
                true,
            );
            for (off, dir, enabled, code) in [(76, -1, start > 0, 0xe70e), (44, 1, end < n, 0xe70d)]
            {
                let r = (x + w - off, bottom - 38, 29, 30);
                if enabled {
                    c.button(A::Scroll(dir), r, code, "Прокрутить", INK);
                } else {
                    c.icon(code, r, 15, 0xff5a5e66);
                }
            }
        }
    }
}
pub fn examples() -> Vec<Link> {
    let t = dashboard::local();
    [
        (
            "Расширения — Интернет-магазин Chrome",
            "https://chromewebstore.google.com/",
            Some([t.wYear, t.wMonth, t.wDay, 15, 28]),
        ),
        (
            "Rust — язык программирования",
            "https://rust-lang.org/",
            Some([t.wYear, t.wMonth, t.wDay, 14, 55]),
        ),
        (
            "Яндекс",
            "https://ya.ru/",
            Some([t.wYear, t.wMonth, t.wDay, 12, 10]),
        ),
        (
            "Все публикации / Хабр",
            "https://habr.com/",
            Some([2025, 5, 21, 18, 14]),
        ),
        (
            "WebView2 • Microsoft Learn",
            "https://learn.microsoft.com/",
            Some([2025, 5, 21, 13, 35]),
        ),
        ("Википедия", "https://www.wikipedia.org/", None),
        ("Библиотека", "https://example.org/", None),
    ]
    .into_iter()
    .map(|(name, url, visited)| Link {
        visited,
        ..Link::new(name, url)
    })
    .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn date_boundaries() {
        let mut today = SYSTEMTIME {
            wYear: 2028,
            wMonth: 3,
            wDay: 1,
            ..Default::default()
        };
        assert_eq!(date_label([2028, 2, 29], today), "Вчера");
        assert_eq!(date_label([2028, 3, 1], today), "Сегодня");
        assert_eq!(date_label([0, 0, 0], today), "Ранее · без даты");
        today.wMonth = 1;
        assert_eq!(date_label([2027, 12, 31], today), "Вчера");
    }
}
