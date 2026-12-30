use super::*;
use serde::{Deserialize, Serialize};
use Action as A;
#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct Look {
    pub classic: bool,
    pub art_rail: bool,
    pub art_accent: usize,
    pub portrait_scale: usize,
    pub search_size: usize,
    pub clock_corner: usize,
    pub timezone: usize,
    pub motion_speed: usize,
    pub wind: usize,
    pub hair: bool,
    pub blink: bool,
    pub meteors: bool,
    pub deny: u8,
    pub no_launchers: bool,
    pub notes: Vec<String>,
    pub theme: usize,
    pub accent: usize,
    pub custom: Option<u32>,
    pub tint_tab: bool,
    pub tab_width: usize,
    pub columns: usize,
    pub hide_search: bool,
    pub hidden: u8,
    pub city: dashboard::City,
    pub compact: bool,
    pub reverse: bool,
    pub period: usize,
}
const THEMES: [(&str, u32, u32); 6] = [
    ("Графит", 0xff333333, 0xff292929),
    ("Ночь", 0xff191b20, 0xff101115),
    ("Океан", 0xff20344a, 0xff172537),
    ("Хвоя", 0xff203b38, 0xff152d2c),
    ("Слива", 0xff382945, 0xff281e32),
    ("Кофе", 0xff42332e, 0xff302420),
];
const ACCENTS: [u32; 8] = [
    ACC, 0xff6ed3fe, 0xff66e0c0, 0xffabd879, 0xffffcd77, 0xffff9989, 0xfff89acc, 0xffb49aff,
];
#[derive(Clone, Copy)]
pub struct Palette {
    surface: u32,
    tab: u32,
    active: u32,
    accent: u32,
}
impl Default for Palette {
    fn default() -> Self {
        Self {
            surface: BAR,
            tab: 0xff292929,
            active: 0xffcfcfcf,
            accent: ACC,
        }
    }
}
impl Look {
    pub unsafe fn pick(&self, hwnd: HWND) -> Option<u32> {
        use windows_sys::Win32::UI::Controls::Dialogs::*;
        fn swap(rgb: u32) -> u32 {
            ((rgb & 255) << 16) | (rgb & 0xff00) | ((rgb >> 16) & 255)
        }
        let mut custom = [0xffffffu32; 16];
        for (i, col) in ACCENTS.into_iter().enumerate() {
            custom[i] = swap(col);
        }
        let mut options = CHOOSECOLORW {
            lStructSize: std::mem::size_of::<CHOOSECOLORW>() as u32,
            hwndOwner: hwnd,
            rgbResult: swap(self.custom.unwrap_or(self.palette().accent)),
            lpCustColors: custom.as_mut_ptr(),
            Flags: CC_RGBINIT | CC_FULLOPEN,
            ..Default::default()
        };
        (ChooseColorW(&mut options) != 0).then(|| swap(options.rgbResult) | 0xff000000)
    }
    pub fn tab_size(&self) -> i32 {
        [181, 132, 238][self.tab_width.min(2)]
    }
    pub fn days(&self) -> u64 {
        [30, 7, 1][self.period.min(2)]
    }
    pub fn palette(&self) -> Palette {
        if !self.classic {
            return Palette {
                surface: 0xff111215,
                tab: 0xff090a0d,
                active: 0xff232428,
                accent: self.art_color(),
            };
        }
        let (_, surface, tab) = THEMES[self.theme.min(5)];
        let mut accent = self.custom.unwrap_or(ACCENTS[self.accent.min(7)]) | 0xff000000;
        // Preserve contrast with both dark text and dark browser panels.
        if self.custom.is_some() {
            let [_, mut r, mut g, mut b] = accent.to_be_bytes();
            while 3 * (r as u32) + 6 * (g as u32) + (b as u32) < 1540 {
                for channel in [&mut r, &mut g, &mut b] {
                    *channel = channel.saturating_add((255 - *channel) / 8 + 1);
                }
            }
            accent = u32::from_be_bytes([255, r, g, b]);
        }
        Palette {
            surface,
            tab,
            active: if self.tint_tab { accent } else { 0xffcfcfcf },
            accent,
        }
    }
}
impl Palette {
    pub fn resolve(&self, color: u32) -> u32 {
        match color {
            BAR => self.surface,
            0xff292929 => self.tab,
            0xffcfcfcf => self.active,
            ACC | 0xffa5c7ff | 0xffa7c7ff => self.accent,
            _ => color,
        }
    }
}
impl Canvas {
    pub fn set_look(&mut self, look: &Look) {
        self.look = look.palette();
    }
}
impl App {
    pub fn color_settings(&self, c: &mut Canvas, x: i32, y: i32, w: i32, h: i32) {
        let look = &self.model.look;
        let row = ((h - 157) / 2).clamp(50, 93);
        let width = (w - 20) / 3;
        for (i, (name, surface, bar)) in THEMES.into_iter().enumerate() {
            let l = x + (i % 3) as i32 * (width + 10);
            let t = y + (i / 3) as i32 * row;
            let act = A::Theme(i);
            let r = (l, t, width, row - 8);
            c.literal_rect(
                r,
                8,
                if look.theme == i {
                    look.palette().accent
                } else {
                    0xff595e67
                },
            );
            c.literal_rect((l + 2, t + 2, width - 4, row - 12), 7, surface);
            if row >= 65 {
                c.literal_rect((l + 10, t + 9, width - 20, 20), 4, bar);
                c.literal_rect(
                    (l + 14, t + 13, (width - 24) / 2, 12),
                    3,
                    if look.tint_tab {
                        look.palette().accent
                    } else {
                        0xffdde0e5
                    },
                );
            }
            c.text(
                name,
                (l + 12, t + row - 42, width - 38, 29),
                14,
                c.hover_ink(act, 0xfff4f4f4),
                1,
                false,
            );
            if i == look.theme {
                c.icon(0xe73e, (l + width - 39, t + row - 43, 32, 31), 15, ACC);
            }
            c.hit(r, act, name);
        }
        let t = y + 2 * row + 2;
        c.text("Цвет выделения", (x, t, w, 24), 14, WHITE, 1, false);
        for (i, col) in ACCENTS.into_iter().enumerate() {
            let act = A::Accent(i);
            let l = x + i as i32 * (w / 9).min(55);
            let r = (l, t + 29, 36, 36);
            if i == look.accent && look.custom.is_none() || c.hover == act {
                c.literal_rect(r, 18, 0xffeeeeee);
                c.rect((l + 2, t + 31, 32, 32), 16, BG);
            }
            c.literal_rect((l + 5, t + 34, 26, 26), 13, col);
            if i == look.accent && look.custom.is_none() {
                c.icon(0xe73e, (l, t + 29, 36, 36), 13, 0xff172132);
            }
            c.hit(r, act, "Цвет выделения");
        }
        let l = x + 8 * (w / 9).min(55);
        let r = (l, t + 29, 36, 36);
        c.literal_rect(
            r,
            18,
            if look.custom.is_some() || c.hover == A::CustomAccent {
                WHITE
            } else {
                0xff717781
            },
        );
        c.literal_rect(
            (l + 2, t + 31, 32, 32),
            16,
            if look.custom.is_some() {
                look.palette().accent
            } else {
                look.palette().surface
            },
        );
        c.icon(
            0xe710,
            r,
            14,
            if look.custom.is_some() {
                0xff121921
            } else {
                WHITE
            },
        );
        c.hit(r, A::CustomAccent, "Выбрать свой цвет");
        if look.custom.is_some() {
            c.text(
                &format!("#{:06X}", look.palette().accent & 0xffffff),
                (x + w - 112, t, 110, 24),
                13,
                WHITE,
                0,
                true,
            );
        }
        for (i, (act, label)) in [
            (A::TintTab, "Цветная активная вкладка"),
            (A::ResetColors, "Вернуть исходные цвета"),
        ]
        .into_iter()
        .enumerate()
        {
            let r = (x, t + 74 + i as i32 * 37, w, 35);
            c.icon(
                if i == 1 {
                    0xe777
                } else if look.tint_tab {
                    0xe73e
                } else {
                    0xe739
                },
                (x, r.1, 34, 35),
                16,
                ACC,
            );
            c.text(
                label,
                (x + 39, r.1, w - 39, 35),
                14,
                c.hover_ink(act, WHITE),
                0,
                false,
            );
            c.hit(r, act, label);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_accent_contrast() {
        let mut l = Look {
            classic: true,
            custom: Some(0xff000000),
            ..Default::default()
        };
        assert_ne!(l.palette().accent, 0xff000000);
        l.custom = Some(0xffcbdbef);
        assert_eq!(l.palette().accent, 0xffcbdbef);
    }
    #[test]
    fn theme_and_widgets() {
        let m = Session {
            look: Look {
                classic: true,
                theme: 2,
                accent: 5,
                tint_tab: true,
                tab_width: 1,
                columns: 6,
                hide_search: true,
                hidden: 9,
                compact: true,
                reverse: true,
                period: 1,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut v = serde_json::to_value(&m).unwrap();
        let other: Session = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(other.look, m.look);
        assert_eq!(other.look.days(), 7);
        let p = other.look.palette();
        assert_eq!(p.resolve(BG), p.resolve(BAR));
        assert_eq!(p.resolve(0xffcfcfcf), p.accent);
        v.as_object_mut().unwrap().remove("look");
        let old: Session = serde_json::from_value(v).unwrap();
        assert_eq!(old.look, Look::default());
    }
}
