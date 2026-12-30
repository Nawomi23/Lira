use super::*;
use media::{Key, State, Update};
use Action as A;
const INK: u32 = 0xfff5f5f8;
const MINT: u32 = 0xff70e5bb;
const BLACK: u32 = 0xff020204;
const SURFACE: i32 = 416;
const TOP: i32 = 36;

fn left_edge(anchor: i32, width: i32) -> i32 {
    (anchor - SURFACE / 2).clamp(6, (width - SURFACE - 6).max(6))
}

// Premultiplied alpha on all four corners. Transparent pixels pass clicks through.
fn silhouette(bits: &mut [u8], stride: usize, w: usize, h: usize, scale: f32) {
    let r = (14. * scale).min(h as f32 / 2.).min(w as f32 / 2.);
    for (y, row) in bits.chunks_exact_mut(stride).take(h).enumerate() {
        let d = y.min(h - 1 - y) as f32 + 0.5;
        let cut = if d < r {
            r - (r * r - (r - d).powi(2)).max(0.).sqrt()
        } else {
            0.
        };
        for px in row[..w * 4].as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        for i in 0..cut.ceil() as usize {
            let a = (i as f32 + 1. - cut).clamp(0., 1.);
            for x in [i, w - 1 - i] {
                for byte in &mut row[x * 4..x * 4 + 4] {
                    *byte = (*byte as f32 * a).round() as u8;
                }
            }
        }
    }
}

#[derive(Default)]
pub struct Island {
    pub window: HWND,
    pub source: Option<Key>,
    pub state: State,
    pub pixels: Option<Vec<u8>>,
    #[cfg(feature = "smoke")]
    pub distinct_frames: usize,
    target: Option<u64>,
    probed: bool,
    requested: bool,
    entered: Option<Instant>,
    over_player: bool,
    pub open: bool,
    geometry: R,
    pub phase: i32,
    progress: f32,
    surface: Option<(f32, Canvas)>,
    last_step: Option<Instant>,
    leave: Option<Instant>,
    anchor: i32,
    missing: Option<Instant>,
    tick: usize,
    cursor: (i32, i32),
    awaiting_pip: Option<Instant>,
}
impl Island {
    pub unsafe fn new(parent: HWND) -> Self {
        let name = wide("LiraMediaIsland");
        let inst = GetModuleHandleW(null());
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(island_proc),
            hCursor: LoadCursorW(null_mut(), IDC_HAND),
            lpszClassName: name.as_ptr(),
            hInstance: inst,
            ..Default::default()
        });
        let window = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_LAYERED,
            name.as_ptr(),
            null(),
            WS_CHILD | WS_CLIPSIBLINGS,
            0,
            0,
            0,
            0,
            parent,
            null_mut(),
            inst,
            null(),
        );
        Self {
            window,
            ..Default::default()
        }
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        let (left, _, w, h) = self.geometry;
        inside((left, TOP, w, h), x, y)
    }
    pub fn playing(&self, id: u64) -> bool {
        self.source.is_some_and(|k| k.id == id) && (!self.state.paused || self.state.pip)
    }
    pub(super) fn pointer(&mut self, over: bool, x: i32, y: i32) {
        // A delayed WM_MOUSELEAVE from the child must not dismiss a new
        // hover that has already arrived on its parent tab.
        if !self.open || (!over && !self.over_player) {
            return;
        }
        self.over_player = over;
        self.cursor = if over { (x, y) } else { (-1, -1) };
        self.leave = (!over).then(Instant::now);
    }
    fn clear(&mut self) {
        self.missing = None;
        self.source = None;
        self.state = State::default();
        self.pixels = None;
        self.awaiting_pip = None;
    }
}
impl App {
    pub unsafe fn thumbnail_changed(&mut self, id: u64) {
        if self.island.target == Some(id) && self.island.open {
            self.present_island();
        }
    }
    fn current_key(&self, k: Key) -> bool {
        self.views
            .get(&k.id)
            .is_some_and(|v| v.gen == k.gen && v.media.valid(k) && !v.pending && !v.asleep)
    }
    pub unsafe fn update_video(&mut self, Update(k, s, mode, index): Update) {
        if self.island.target != Some(k.id) || self.model.hide_island || !self.current_key(k) {
            return;
        }

        let same = self.island.source == Some(k);
        let Some(mut s) = s else {
            if same && matches!(mode, "probe" | "frame") && index == self.island.state.i {
                // A player can replace the video element between clips.
                // Keep its slot but never send controls to a missing element.
                let since = self.island.missing.get_or_insert_with(Instant::now);
                if since.elapsed().as_millis() > 950 {
                    self.hide_preview();
                }
            }
            return;
        };
        if !same
            && (mode != "probe"
                || self.island.source.is_some() && (s.paused || !self.island.state.paused))
        {
            return;
        }
        self.island.missing = None;
        if same && mode != "probe" && index != self.island.state.i {
            return;
        }
        if !same || s.i != self.island.state.i {
            self.island.clear();
        }
        if mode == "frame" {
            if let Some(pixels) = s.take_frame() {
                #[cfg(feature = "smoke")]
                if self.island.pixels.as_ref() != Some(&pixels) {
                    self.island.distinct_frames += 1;
                }
                self.island.pixels = Some(pixels);
            } else if s.unavailable {
                self.island.pixels = None;
            }
        } else {
            s.unavailable = self.island.state.unavailable;
        }
        if s.pip != self.island.state.pip {
            self.island.awaiting_pip = None;
        }
        self.island.source = Some(k);
        self.island.state = s;
        if (!self.island.state.paused || mode == "seek")
            && !self.island.state.unavailable
            && k.id != self.active()
        {
            if let Some(v) = self.views.get_mut(&k.id) {
                v.preview(true);
                if !self.island.state.paused && k.frame == 0 {
                    if let Some(t) = self.model.get(k.id) {
                        v.keep_playing(k.id, &t.link.url);
                    }
                }
            }
        }
        if mode == "probe" && !same {
            self.island_command("frame", 0.);
            return;
        }
        if self.island.open {
            self.present_island();
        } else {
            self.animate_island();
        }
    }

    pub unsafe fn hide_preview(&mut self) {
        if self.island.target.is_none() {
            return;
        }
        KillTimer(self.hwnd, 8);
        KillTimer(self.hwnd, 9);
        if let Some(id) = self.island.target {
            if let Some(v) = self.views.get_mut(&id) {
                v.preview(false);
            }
        }
        let window = self.island.window;
        if self.island.open {
            ShowWindow(window, SW_HIDE);
        }
        self.island = Island {
            window,
            ..Default::default()
        };
    }

    // Only a regular tab hit can arm the preview. Neither downloads nor
    // playback events change the strip or wake a background WebView.
    pub unsafe fn hover_media(&mut self, tab: Option<u64>) {
        let Some(id) = tab else {
            if !self.island.open {
                self.hide_preview();
            } else if !self.island.over_player {
                self.island.leave.get_or_insert_with(Instant::now);
            }
            return;
        };
        if self.island.target == Some(id) {
            self.island.leave = None;
            self.island.over_player = false;
            self.island.cursor = (-1, -1);
            return;
        }
        self.hide_preview();
        if self.model.hide_island
            || self.full
            || self.panel != A::None
            || self.island.window.is_null()
            || self.w < SURFACE + 12
            || self.model.get(id).is_none()
        {
            return;
        }
        let Some(&((x, _, w, _), _, _)) = self.hits.iter().find(|h| h.1 == A::Tab(id)) else {
            return;
        };
        self.island.anchor = x + w / 2;
        self.island.target = Some(id);
        self.island.entered = Some(Instant::now());
        SetTimer(self.hwnd, 9, 175, None);
    }

    pub unsafe fn poll_island(&mut self) {
        let Some(id) = self.island.target else { return };
        if self.full
            || self.model.hide_island
            || self.panel != A::None
            || IsIconic(self.hwnd) != 0
            || self.model.get(id).is_none()
            || self.island.source.is_some_and(|k| !self.current_key(k))
        {
            self.hide_preview();
            return;
        }
        let Some(v) = self.views.get(&id).filter(|v| !v.pending && !v.asleep) else {
            return;
        };
        if self.island.open
            && self.island.source.is_none()
            && !v.busy
            && self
                .model
                .get(id)
                .is_some_and(|t| self.thumbs.get(id, &t.link.url).is_none())
            && self.island.tick < 100
        {
            self.request_thumbnail(id);
        }
        let v = &self.views[&id];
        if !self.island.open
            || self.island.source.is_none()
            || self.island.missing.is_some()
            || self.island.state.paused
            || self.island.state.unavailable
        {
            let key = Key {
                id,
                gen: v.gen,
                epoch: v.media.epoch,
                frame: 0,
            };
            v.media.probe(
                &v.web,
                key,
                self.island.source.map(|k| (k, self.island.state.i)),
            );
        }
        if self
            .island
            .awaiting_pip
            .is_some_and(|t| t.elapsed().as_secs() >= 2)
        {
            self.island.awaiting_pip = None;
            self.say("Этот плеер не разрешил показать видео в отдельном окне");
        }
    }
    pub unsafe fn island_command(&mut self, mode: &'static str, ratio: f64) {
        if self.island.missing.is_some() && mode != "frame" {
            return;
        }
        if let Some(k) = self.island.source.filter(|&k| self.current_key(k)) {
            let v = &self.views[&k.id];
            if mode == "pip" {
                self.island.awaiting_pip = Some(Instant::now());
            }
            v.media.run(&v.web, k, mode, self.island.state.i, ratio);
        }
    }
    pub unsafe fn place_island(&mut self) {
        if self.full
            || self.model.hide_island
            || self.panel != A::None
            || self.island.source.is_some_and(|k| !self.current_key(k))
        {
            self.hide_preview();
            return;
        }
        if !self.island.open {
            return;
        }
        let x = left_edge(self.island.anchor, self.w);
        self.island.geometry = (x, TOP, SURFACE, 270);
        SetWindowPos(
            self.island.window,
            HWND_TOP,
            self.px(x),
            self.px(TOP),
            self.px(SURFACE),
            self.px(270),
            SWP_NOACTIVATE | SWP_NOCOPYBITS,
        );
        self.present_island();
    }
    unsafe fn present_island(&mut self) {
        let (_, _, w, h) = self.island.geometry;
        if w == 0 {
            return;
        }
        let (pw, ph) = (self.px(SURFACE), self.px(270));
        let mut c = match self.island.surface.take() {
            Some((scale, c)) if scale == self.scale => c,
            _ => {
                let dc = GetDC(self.hwnd);
                let c = Canvas::new(dc, pw, ph, self.scale, A::None);
                ReleaseDC(self.hwnd, dc);
                c
            }
        };
        self.draw_island(&mut c);
        if let Some((bits, stride)) = c.raster() {
            silhouette(
                bits,
                stride,
                self.px(w) as usize,
                self.px(h) as usize,
                self.scale,
            );
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: (255. * (1. - (1. - self.island.progress).powi(3))) as u8,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let origin = POINT::default();
            let size = SIZE { cx: pw, cy: ph };
            UpdateLayeredWindow(
                self.island.window,
                null_mut(),
                null(),
                &size,
                c.dc,
                &origin,
                0,
                &blend,
                ULW_ALPHA,
            );
        }
        self.island.surface = Some((self.scale, c));
    }
    pub unsafe fn animate_island(&mut self) {
        if self.island.target.is_none() {
            return;
        }
        if self
            .island
            .leave
            .is_some_and(|t| t.elapsed().as_millis() >= 145)
        {
            self.hide_preview();
            return;
        }
        if !self.island.open {
            let Some(id) = self.island.target else { return };
            let elapsed = self.island.entered.map_or(0, |t| t.elapsed().as_millis());
            if elapsed < 155 {
                return;
            }
            if !self.island.probed {
                self.island.probed = true;
                SetTimer(self.hwnd, 9, 24, None);
                SetTimer(self.hwnd, 8, 850, None);
                self.poll_island();
                if self.island.target.is_none() {
                    return;
                }
            }
            if self.island.source.is_some() {
                // Keep the first presentation atomic. Avoid a camera glyph between
                // the tab and the first decoded video frame.
                if self.island.pixels.is_none() && !self.island.state.unavailable && elapsed < 510 {
                    self.island_command("frame", 0.);
                    return;
                }
            } else {
                let Some(t) = self.model.get(id) else {
                    self.hide_preview();
                    return;
                };
                if t.link.url.is_empty() {
                    self.preview_home();
                } else if self.views.get(&id).is_some_and(|v| !v.asleep && !v.pending) {
                    if elapsed < 225 {
                        return;
                    }
                    let cached = self.thumbs.get(id, &t.link.url).is_some();
                    if !self.island.requested && (!cached || id == self.active()) {
                        self.island.requested = true;
                        self.request_thumbnail(id);
                    }
                    if !cached && elapsed < 460 {
                        return;
                    }
                }
            }
            self.island.open = true;
            self.island.cursor = (-1, -1);
            self.island.progress = if self.model.motion { 0.04 } else { 1. };
            self.island.last_step = Some(Instant::now());
            self.place_island();
            if !self.island.open {
                return;
            }
            ShowWindow(self.island.window, SW_SHOWNOACTIVATE);
            SetTimer(self.hwnd, 9, 15, None);
            self.island_command("frame", 0.);
            return;
        }
        if self.island.last_step.is_some() {
            let now = Instant::now();
            let dt = now
                .duration_since(self.island.last_step.replace(now).unwrap())
                .as_secs_f32();
            let speed = [1., 0.72, 1.3][self.model.look.motion_speed.min(2)];
            self.island.progress = (self.island.progress + dt / (0.14 * speed)).min(1.);
            self.island.phase = (self.island.progress * 10.) as i32;
            self.present_island();
            if self.island.phase == 10 {
                self.island.last_step = None;
                SetTimer(self.hwnd, 9, 30, None);
            }
        }
        self.island.tick = self.island.tick.wrapping_add(1);
        if self.island.source.is_some()
            && (!self.island.state.unavailable || self.island.tick.is_multiple_of(10))
            && (!self.island.state.paused
                || self.island.pixels.is_none()
                || self.island.tick.is_multiple_of(20))
        {
            self.island_command("frame", 0.);
        }
    }

    fn island_video_header(&self, c: &mut Canvas, w: i32) {
        let Some(k) = self.island.source else { return };
        let Some(t) = self.model.get(k.id) else {
            return;
        };
        self.tab_glyph(c, k.id, &t.link.url, (12, 9), INK, BLACK);
        c.text(t.link.name(), (37, 1, w - 186, 34), 13, INK, 1, false);
        for (i, &glyph) in [
            if self.island.state.paused {
                0xe768
            } else {
                0xe769
            },
            0xe8a7,
            0xe72a,
            0xe70e,
        ]
        .iter()
        .enumerate()
        {
            let r = button(w, i as i32);
            if inside(r, self.island.cursor.0, self.island.cursor.1) {
                c.literal_rect(r, 16, 0xff292932);
            }
            if i == 1 {
                let (x, y) = (r.0 + 9, r.1 + 11);
                let ink = if self.island.state.pip { MINT } else { INK };
                c.literal_rect((x - 1, y - 1, 16, 12), 2, ink);
                c.literal_rect((x, y, 14, 10), 1, BLACK);
                c.literal_rect((x + 6, y + 4, 7, 5), 1, ink);
            } else if i == 0 && !self.island.state.paused {
                for dx in [11, 17] {
                    c.literal_rect((r.0 + dx, r.1 + 10, 3, 12), 1, INK);
                }
            } else {
                c.icon(glyph, r, if i == 3 { 11 } else { 14 }, INK);
            }
        }
    }
    pub unsafe fn draw_island(&self, c: &mut Canvas) {
        let (_, _, w, h) = self.island.geometry;
        c.literal_rect((0, 0, w + 1, h + 1), 0, BLACK);
        if self.island.source.is_none() {
            if let Some(id) = self.island.target {
                if let Some(t) = self.model.get(id) {
                    let url = &t.link.url;
                    self.tab_glyph(c, id, url, (12, 9), INK, BLACK);
                    let title = if url.is_empty() && !self.model.look.classic {
                        "Новая вкладка"
                    } else {
                        t.link.name()
                    };
                    c.text(title, (37, 1, w - 85, 34), 13, INK, 1, false);
                    let r = button(w, 3);
                    if inside(r, self.island.cursor.0, self.island.cursor.1) {
                        c.literal_rect(r, 16, 0xff292932);
                    }
                    c.icon(0xe70e, r, 11, INK);
                    if !self.draw_thumbnail(c, id, url) {
                        c.literal_rect((0, 36, w, 234), 0, 0xff15151b);
                        let host = url::Url::parse(url)
                            .ok()
                            .and_then(|u| u.host_str().map(str::to_owned))
                            .unwrap_or_default();
                        let asleep = self.views.get(&id).is_none_or(|v| v.asleep || v.pending);
                        c.icon(
                            if asleep { 0xe708 } else { 0xe774 },
                            (w / 2 - 22, 89, 44, 40),
                            24,
                            0xffbcaff4,
                        );
                        c.text(&host, (18, 135, w - 36, 28), 16, INK, 1, true);
                        c.text(
                            if asleep {
                                "Открыть вкладку"
                            } else {
                                "Перейти на страницу"
                            },
                            (18, 167, w - 36, 21),
                            13,
                            DIM,
                            0,
                            true,
                        );
                    }
                }
            }
            return;
        }
        self.island_video_header(c, w);
        if let Some(bits) = &self.island.pixels {
            GdipFlush(c.g, 1);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: 400,
                    biHeight: -225,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            SetStretchBltMode(c.dc, HALFTONE);
            StretchDIBits(
                c.dc,
                0,
                self.px(36),
                self.px(w),
                self.px(w * 9 / 16),
                0,
                0,
                400,
                225,
                bits.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        } else {
            c.literal_rect((0, 36, w, 234), 0, 0xff111115);
            let s = &self.island.state;
            if s.unavailable {
                let clock = |secs: f64| {
                    let n = secs.max(0.) as u64;
                    if n >= 3600 {
                        format!("{}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60)
                    } else {
                        format!("{}:{:02}", n / 60, n % 60)
                    }
                };
                let total = if s.duration > 0. {
                    format!("  /  {}", clock(s.duration))
                } else {
                    String::new()
                };
                c.text(
                    &format!("{}{total}", clock(s.pos)),
                    (8, 83, 400, 40),
                    25,
                    INK,
                    1,
                    true,
                );
                c.text(
                    "Плеер ограничил предпросмотр",
                    (8, 123, 400, 26),
                    13,
                    DIM,
                    0,
                    true,
                );
                let r = (120, 167, 176, 35);
                let (mx, my) = self.island.cursor;
                c.literal_rect(
                    r,
                    17,
                    if inside(r, mx, my) {
                        0xff484462
                    } else {
                        0xff2e2b3d
                    },
                );
                c.text(
                    if s.pip {
                        "Вернуть в браузер"
                    } else {
                        "Видео в окне"
                    },
                    r,
                    14,
                    INK,
                    1,
                    true,
                );
            } else {
                c.icon(0xe714, (181, 121, 54, 45), 29, DIM);
            }
        }
        let s = &self.island.state;
        if self.island.phase < 10 {
            return;
        }
        let (mx, my) = self.island.cursor;
        if let Some(i) = (0..4).find(|i| inside(button(w, *i), mx, my)) {
            let tip = match i {
                0 => {
                    if s.paused {
                        "Продолжить"
                    } else {
                        "Пауза"
                    }
                }
                1 => {
                    if s.pip {
                        "Вернуть в браузер"
                    } else {
                        "Видео в отдельном окне"
                    }
                }
                2 => "К исходной вкладке",
                _ => "Скрыть предпросмотр",
            };
            let width = tip.chars().count() as i32 * 7 + 22;
            let tx = (button(w, i).0 + 16 - width / 2).min(w - width - 8);
            c.literal_rect((tx, 43, width, 28), 7, 0xea17161c);
            c.text(tip, (tx, 43, width, 28), 12, INK, 0, true);
        }
        c.literal_rect((16, 255, 384, 3), 2, 0x88ffffff);
        if s.duration > 0. {
            let width = (384. * (s.pos / s.duration).clamp(0., 1.)) as i32;
            c.literal_rect((16, 255, width, 3), 2, 0xffff4057);
        } else {
            c.literal_rect((16, 255, 384, 3), 2, 0xffb29cff);
        }
    }
    pub unsafe fn island_click(&mut self, x: i32, y: i32) {
        let (_, _, w, _) = self.island.geometry;
        if !self.island.open {
            return;
        }
        if self.island.source.is_none() {
            let id = self.island.target;
            self.hide_preview();
            if !inside(button(w, 3), x, y) {
                if let Some(id) = id {
                    self.action(A::Tab(id));
                }
            }
            return;
        }
        if self.island.state.unavailable && inside((120, 167, 176, 35), x, y) {
            self.island_command("pip", 0.);
            return;
        }
        if y >= 246 && self.island.state.duration > 0. {
            self.island_command("seek", (x - 16) as f64 / 384.);
            return;
        }
        let hit = (0..4).find(|i| inside(button(w, *i), x, y));
        match hit {
            Some(0) => self.island_command("toggle", 0.),
            Some(1) => self.island_command("pip", 0.),
            Some(3) => {
                self.hide_preview();
            }
            _ => {
                if let Some(k) = self.island.source.filter(|&k| self.current_key(k)) {
                    self.hide_preview();
                    self.action(A::Tab(k.id));
                }
            }
        }
    }
}
fn button(w: i32, index: i32) -> R {
    (w - 144 + index * 34, 2, 32, 32)
}
unsafe extern "system" fn island_proc(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            ValidateRect(h, null());
            return 0;
        }
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as isize,
        WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
            APP.with(|cell| {
                if let Ok(mut app) = cell.try_borrow_mut() {
                    if let Some(a) = app.as_mut() {
                        if !a.island.open {
                            return;
                        }
                        let (x, y) = (
                            a.logical(lp as i16 as i32),
                            a.logical((lp >> 16) as i16 as i32),
                        );
                        if msg == WM_MOUSELEAVE {
                            a.island.pointer(false, x, y);
                            a.present_island();
                        } else if msg == WM_MOUSEMOVE {
                            TrackMouseEvent(&mut TRACKMOUSEEVENT {
                                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                                dwFlags: TME_LEAVE,
                                hwndTrack: h,
                                dwHoverTime: 0,
                            });
                            let zone = |(x, y)| {
                                (0..4)
                                    .find(|i| inside(button(SURFACE, *i), x, y))
                                    .or_else(|| inside((120, 167, 176, 35), x, y).then_some(4))
                            };
                            let changed = zone(a.island.cursor) != zone((x, y));
                            a.island.pointer(true, x, y);
                            if changed {
                                a.present_island();
                            }
                        } else {
                            if msg == WM_LBUTTONUP {
                                a.island_click(x, y);
                            } else if let Some(id) = a.island.target {
                                a.hide_preview();
                                post(Event::Do(if msg == WM_MBUTTONUP {
                                    A::Close(id)
                                } else {
                                    A::TabOpts(id)
                                }));
                            }
                        }
                    }
                }
            });
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(h, msg, wp, lp)
}
#[cfg(feature = "smoke")]
impl App {
    pub unsafe fn island_save(&self, name: &str) {
        if let Some(dir) = std::env::var_os("LIRA_PREVIEWS") {
            let dc = GetDC(self.hwnd);
            let (_, _, w, h) = self.island.geometry;
            let mut c = Canvas::new(dc, self.px(w), self.px(h), self.scale, A::None);
            self.draw_island(&mut c);
            c.save(
                &PathBuf::from(dir)
                    .join(format!("{name}.png"))
                    .to_string_lossy(),
            );
            ReleaseDC(self.hwnd, dc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn card_follows_tab_and_stays_inside_window() {
        for width in [640, 800, 1024, 1366, 1920, 3840] {
            for center in 115..width - 100 {
                let left = left_edge(center, width);
                assert!(left >= 6 && left + SURFACE <= width - 6);
                assert!((left..left + SURFACE).contains(&center));
                if left > 6 && left + SURFACE < width - 6 {
                    assert_eq!(left + SURFACE / 2, center);
                }
            }
        }
    }
    #[test]
    fn rounded_corners_and_opaque_video() {
        for scale in [1., 1.25, 1.5, 2., 2.5] {
            let px = |n: i32| (n as f32 * scale).round() as usize;
            let (w, h) = (px(SURFACE), px(270));
            let mut bits = vec![255; w * h * 4];
            silhouette(&mut bits, w * 4, w, h, scale);
            for y in [0, h - 1] {
                for x in [0, w - 1] {
                    assert_eq!(&bits[(y * w + x) * 4..][..4], &[0; 4]);
                }
                assert_eq!(bits[(y * w + w / 2) * 4 + 3], 255);
            }
            assert!(bits[px(16) * w * 4..(h - px(16)) * w * 4]
                .iter()
                .all(|&b| b == 255));
        }
    }
}
