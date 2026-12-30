use super::*;
use Action as A;
const ROW: i32 = 57;
#[derive(PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub info: String,
    pub progress: u32,
    pub(super) state: i64,
    pub stamp: i64,
}
pub fn unexpected_program(path: &str) -> bool {
    use std::{io::Read, os::windows::fs::MetadataExt, path::Path};
    let p = Path::new(path);
    let Some(root) = std::env::var_os("LOCALAPPDATA") else {
        return false;
    };
    if !p.is_absolute()
        || p.components().next() != Path::new(&root).components().next()
        || p.extension().and_then(|v| v.to_str()).is_some_and(|s| {
            matches!(
                s.to_ascii_lowercase().as_str(),
                "exe" | "dll" | "scr" | "com" | "sys" | "cpl" | "ocx"
            )
        })
    {
        return false;
    }
    if !std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file() && m.file_attributes() & 0x1400 == 0)
    {
        return false;
    }
    let mut header = [0; 2];
    std::fs::File::open(p)
        .and_then(|mut f| f.read_exact(&mut header))
        .is_ok()
        && header == *b"MZ"
}
fn size(n: i64) -> String {
    let mut f = n.max(0) as f64;
    let mut units = ["Б", "КБ", "МБ", "ГБ", "ТБ"].into_iter();
    let mut unit = units.next().unwrap();
    for next in units {
        if f < 1024. {
            break;
        }
        f /= 1024.;
        unit = next;
    }
    if unit == "Б" {
        format!("{f:.0} Б")
    } else {
        format!("{f:.1} {unit}").replace('.', ",")
    }
}
fn date(us: i64) -> Option<String> {
    use windows_sys::Win32::System::Time::*;
    let n = u64::try_from(us).ok()?.checked_mul(10)?;
    if n == 0 {
        return None;
    }
    let ft = FILETIME {
        dwLowDateTime: n as u32,
        dwHighDateTime: (n >> 32) as u32,
    };
    let (mut utc, mut t) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        if FileTimeToSystemTime(&ft, &mut utc) == 0
            || SystemTimeToTzSpecificLocalTime(null(), &utc, &mut t) == 0
        {
            return None;
        }
    }
    Some(format!(
        "{:02}.{:02}.{}  {:02}:{:02}",
        t.wDay, t.wMonth, t.wYear, t.wHour, t.wMinute
    ))
}
impl Entry {
    pub fn warn(&mut self) {
        self.state = 4;
        self.info = "Возможно, программа под другим именем".into();
    }
    pub fn new(name: &str, start: i64, received: i64, total: i64, state: i64) -> Self {
        let label = match state {
            0 if total > 0 => format!("Загрузка  {} из {}", size(received), size(total)),
            0 => format!("Загрузка  {}", size(received)),
            1 => size(received.max(total)),
            2 => "Отменено".into(),
            _ => "Прервано".into(),
        };
        let info = date(start).map_or_else(|| label.clone(), |d| format!("{label}   ·   {d}"));
        let bidi = |c: char| matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}');
        let mut item = Self {
            name: name
                .chars()
                .filter(|c| !c.is_control() && !bidi(*c))
                .collect(),
            info,
            state,
            progress: if total > 0 {
                ((received as f64 / total as f64) * 100.).clamp(0., 100.) as u32
            } else {
                0
            },
            stamp: start,
        };
        if state == 1 && name.contains(bidi) {
            item.warn();
        }
        item
    }
}
#[derive(Default)]
pub struct List {
    pub(super) entries: Vec<Entry>,
    unavailable: bool,
    pub right: bool,
}
impl List {
    // Take the last session's records before WebView2 opens its database.
    // Once the engine starts, download events are the authoritative source.
    pub fn load(dir: &std::path::Path) -> Self {
        let saved = icons::recent_downloads(dir);
        Self {
            unavailable: saved.is_none(),
            entries: saved.unwrap_or_default(),
            right: false,
        }
    }
    pub fn example(&mut self) {
        self.right = true;
        self.entries = vec![
            Entry::new(
                "Материалы к уроку.pdf",
                13442919300000000,
                4500000,
                4500000,
                1,
            ),
            Entry::new("Панорама города.jpg", 13442918700000000, 763000, 763000, 1),
            Entry::new("Архив.zip", 13442916700000000, 0, 500, 2),
        ];
    }
}
impl App {
    pub unsafe fn record_download(&mut self, item: Entry) {
        let rows = &mut self.recent.entries;
        if let Some(row) = rows.iter_mut().find(|row| row.stamp == item.stamp) {
            if *row == item {
                return;
            }
            *row = item;
        } else {
            rows.insert(0, item);
            rows.truncate(50);
        }
        if self.panel == A::Downloads {
            self.scroll = self.scroll.min(self.popup_scroll_max());
            self.pop_hits.clear();
            self.popup_layout();
        }
    }
    fn download_rows(&self) -> usize {
        ((self.h - 160) / ROW).clamp(1, 8) as usize
    }
    pub fn downloads_limit(&self) -> usize {
        self.recent
            .entries
            .len()
            .saturating_sub(self.download_rows())
    }
    pub fn downloads_rect(&self) -> R {
        let w = 416.min(self.w - 16);
        let left = if self.recent.right {
            self.w - w - 10
        } else {
            self.rail() + 6
        };
        let height = if self.recent.entries.is_empty() {
            148
        } else {
            62 + ROW * self.download_rows().min(self.recent.entries.len()) as i32
        };
        let y = if self.recent.right {
            83
        } else {
            self.hits
                .iter()
                .find(|h| h.1 == A::DownloadsRail)
                .map_or(88, |p| p.0 .1)
                .min(self.h - height - 8)
        };
        (left, y, w, height)
    }
    pub fn downloads_panel(&self, c: &mut Canvas) {
        let (x, y) = (self.rail(), 86);
        let (_, _, w, h) = self.downloads_rect();
        c.rect((x, y, w, h), 10, 0xff43454b);
        c.rect((x + 1, y + 1, w - 2, h - 2), 9, BG);
        c.icon(0xe896, (x + 11, y + 9, 32, 34), 17, ACC);
        c.text(
            "Недавние загрузки",
            (x + 48, y + 9, w - 166, 34),
            16,
            WHITE,
            1,
            false,
        );
        c.button(A::Hide, (x + w - 42, y + 9, 32, 32), 0xe711, "Закрыть", DIM);
        c.rect((x + 15, y + 51, w - 30, 1), 0, 0x24ffffff);
        let entries = &self.recent.entries;
        if entries.is_empty() {
            c.text(
                if self.recent.unavailable {
                    "Журнал временно недоступен"
                } else {
                    "Пока нет загрузок"
                },
                (x + 10, y + 54, w - 20, h - 62),
                14,
                DIM,
                0,
                true,
            );
            return;
        }
        let offset = self.scroll.min(self.downloads_limit());
        let count = self.download_rows().min(entries.len());
        let pages = if count < entries.len() {
            format!("{}–{} / {}", offset + 1, offset + count, entries.len())
        } else {
            entries.len().to_string()
        };
        c.text(&pages, (x + w - 128, y + 8, 86, 35), 12, DIM, 0, true);
        for (i, e) in entries.iter().skip(offset).take(count).enumerate() {
            let top = y + 54 + i as i32 * ROW;
            let (glyph, tint) = match e.state {
                1 => (0xe7c3, ACC),
                0 => (0xe896, ACC),
                _ => (0xe783, 0xfff0a589),
            };
            c.icon(glyph, (x + 12, top, 34, ROW), 18, tint);
            c.text(&e.name, (x + 51, top + 4, w - 69, 25), 14, WHITE, 1, false);
            c.text(&e.info, (x + 51, top + 27, w - 69, 23), 12, DIM, 0, false);
            if i + 1 < count {
                c.rect((x + 51, top + ROW - 1, w - 70, 1), 0, 0x16ffffff);
            }
        }
        if entries.len() > count {
            let track = ROW * count as i32;
            let thumb = (track * count as i32 / entries.len() as i32).max(18);
            c.rect(
                (
                    x + w - 7,
                    y + 54 + (track - thumb) * offset as i32 / self.downloads_limit() as i32,
                    3,
                    thumb,
                ),
                1,
                0x62ffffff,
            );
        }
    }
}
#[test]
fn download_details() {
    let item = Entry::new("пример\u{202e}.txt", 0, 15, 15, 1);
    assert_eq!(item.state, 4);
    assert_eq!(item.name, "пример.txt");
    assert_eq!(size(1024 * 1536), "1,5 МБ");
    assert_eq!(Entry::new("x", 0, 250, 0, 2).info, "Отменено");
    assert_eq!(
        Entry::new("y", 0, 100, 900, 0).info,
        "Загрузка  100 Б из 900 Б"
    );
    assert!(date(13_400_000_000_000_000).is_some());
}
