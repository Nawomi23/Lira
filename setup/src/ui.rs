mod paint;
use super::{Plan, Progress, VERSION};
use paint::Canvas;
use std::result::Result::Ok;
use std::{
    cell::RefCell,
    process::Command,
    ptr::{null, null_mut},
    sync::mpsc::{channel, Receiver},
};
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*, GdiPlus::*},
    System::LibraryLoader::GetModuleHandleW,
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
const W: i32 = 800;
const H: i32 = 490;
const SIDE: i32 = 306;
const LEFT: i32 = 346;
const WIDTH: i32 = 414;
const BG: u32 = 0xff121217;
const PAPER: u32 = 0xfff5f4fa;
const DIM: u32 = 0xffb0afbf;
const ACC: u32 = 0xffc7a6ff;
const DARK: u32 = 0xff1a0f2c;
type R = (i32, i32, i32, i32);
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Key {
    Desktop,
    Start,
    Folder,
    Primary,
    Cancel,
    Close,
    Minimize,
}
use Key::*;
#[derive(PartialEq, Eq)]
enum Page {
    Ready,
    Working,
    Done,
    Failed,
}
struct Wizard {
    plan: Plan,
    page: Page,
    message: String,
    percent: i32,
    rx: Option<Receiver<Progress>>,
    hover: Option<Key>,
    pressed: Option<Key>,
    focus: Option<Key>,
    scale: f32,
    art: Option<Canvas>,
}
thread_local! {static UI:RefCell<Option<Wizard>>=const{RefCell::new(None)};}
impl Wizard {
    fn new(plan: Plan, scale: f32) -> Self {
        Self {
            plan,
            scale,
            page: Page::Ready,
            message: String::new(),
            percent: 0,
            rx: None,
            hover: None,
            pressed: None,
            focus: None,
            art: None,
        }
    }
    fn px(&self, n: i32) -> i32 {
        (n as f32 * self.scale).round() as i32
    }
    fn controls(&self) -> Vec<(Key, R)> {
        let mut v = vec![];
        if self.page == Page::Ready {
            if self.plan.previous.is_none() {
                v.push((Folder, (LEFT, 144, WIDTH, 76)));
            }
            v.push((Desktop, (LEFT, 246, WIDTH, 36)));
            v.push((Start, (LEFT, 284, WIDTH, 36)));
        }
        if self.page != Page::Working {
            v.push((Primary, (572, 412, 188, 46)));
            v.push((Cancel, (LEFT, 412, 122, 46)));
            v.push((Close, (754, 0, 46, 38)));
        }
        v.push((Minimize, (708, 0, 46, 38)));
        v
    }
    fn hit(&self, p: isize) -> Option<Key> {
        let x = p as i16 as i32;
        let y = (p >> 16) as i16 as i32;
        self.controls()
            .into_iter()
            .find(|&(_, (a, b, w, h))| {
                x >= self.px(a) && x < self.px(a + w) && y >= self.px(b) && y < self.px(b + h)
            })
            .map(|k| k.0)
    }
    fn cycle(&mut self, back: bool) {
        let v = self.controls();
        let next = match v.iter().position(|k| Some(k.0) == self.focus) {
            None if back => v.len() - 1,
            None => 0,
            Some(i) if back => (v.len() + i - 1) % v.len(),
            Some(i) => (i + 1) % v.len(),
        };
        self.focus = Some(v[next].0)
    }
    fn switch(&mut self, page: Page, msg: String) {
        self.message = msg;
        self.page = page;
        self.focus = None;
        self.hover = None;
        self.pressed = None;
    }
    fn update(&mut self, p: Progress) {
        match p {
            Progress::Check => {
                self.percent = 5;
                self.message = "Проверяем папку установки…".into();
            }
            Progress::Copy(i) => {
                self.percent = 10 + 65 * i as i32 / super::FILES.len() as i32;
                self.message = format!("Подготовка файлов   ·   {i} из {}", super::FILES.len());
            }
            Progress::Verify => {
                self.percent = 85;
                self.message = "Проверяем установленные файлы…".into();
            }
            Progress::Links => {
                self.percent = 95;
                self.message = "Обновляем ярлыки…".into();
            }
            Progress::Finish(result) => {
                self.rx = None;
                match result {
                    Ok(warning) => {
                        self.percent = 100;
                        self.switch(Page::Done, warning);
                    }
                    Err(msg) => self.switch(Page::Failed, msg),
                }
            }
        }
    }
    fn begin(&mut self) {
        let plan = self.plan.clone();
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.switch(Page::Working, "Подготовка…".into());
        self.percent = 0;
        if let Err(e) = std::thread::Builder::new()
            .name("lira-setup".into())
            .spawn(move || {
                let result = super::run(&plan, |p| {
                    let _ = tx.send(p);
                });
                let _ = tx.send(Progress::Finish(result));
            })
        {
            self.update(Progress::Finish(Err(e.to_string())))
        }
    }
    fn poll(&mut self) -> bool {
        use std::sync::mpsc::TryRecvError::*;
        let mut changed = false;
        while let Some(rx) = &self.rx {
            let p = match rx.try_recv() {
                Ok(p) => p,
                Err(Empty) => break,
                Err(Disconnected) => {
                    Progress::Finish(Err("Установка прервалась. Повторите попытку.".into()))
                }
            };
            self.update(p);
            changed = true;
        }
        changed
    }
    fn fill(&self, k: Key, base: u32, hot: u32, down: u32) -> u32 {
        if self.hover == Some(k) {
            if self.pressed == Some(k) {
                down
            } else {
                hot
            }
        } else {
            base
        }
    }
    fn folder(&self, c: &mut Canvas, y: i32) {
        let pick = self.plan.previous.is_none() && self.page == Page::Ready;
        c.rect(
            (LEFT, y, WIDTH, 44),
            9,
            if pick {
                self.fill(Folder, 0xff35353f, ACC, 0xffb494ef)
            } else {
                0xff30303a
            },
        );
        c.rect((LEFT + 1, y + 1, WIDTH - 2, 42), 8, 0xff1d1d24);
        c.text("\u{e8b7}", (LEFT + 6, y, 32, 44), 17, ACC, 2, true);
        let path = self.plan.root.to_string_lossy();
        c.text(&path, (LEFT + 40, y, 366, 44), 13, PAPER, 0, false);
        if pick {
            c.aligned_text(
                "Изменить",
                (LEFT + 302, y - 32, WIDTH - 302, 25),
                14,
                ACC,
                1,
                2,
            );
        }
    }
    fn paragraph(c: &mut Canvas, msg: &str, y: i32, color: u32) {
        let mut line = String::new();
        let mut row = 0;
        for word in msg.split_whitespace() {
            if !line.is_empty() && line.chars().count() + word.chars().count() > 47 {
                c.text(&line, (LEFT, y + row * 23, WIDTH, 23), 14, color, 0, false);
                row += 1;
                line.clear();
            }
            if row >= 4 {
                break;
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        c.text(&line, (LEFT, y + row * 23, WIDTH, 23), 14, color, 0, false);
    }
    unsafe fn draw(&mut self, c: &mut Canvas) {
        if self.art.is_none() {
            let mut a = Canvas::new(c.dc, self.px(SIDE), self.px(H), self.scale);
            paint::hero(&mut a);
            self.art = Some(a);
        }
        c.rect((0, 0, W + 1, H + 1), 0, BG);
        GdipFlush(c.g, 1);
        BitBlt(
            c.dc,
            0,
            0,
            self.px(SIDE),
            self.px(H),
            self.art.as_ref().unwrap().dc,
            0,
            0,
            SRCCOPY,
        );
        let previous = self.plan.previous.as_deref();
        let same = previous == Some(VERSION);
        let (title, action, cancel) = match self.page {
            Page::Ready => (
                if same {
                    "Переустановка Лиры"
                } else if previous.is_some() {
                    "Обновление Лиры"
                } else {
                    "Установка Лиры"
                },
                self.plan.mode(),
                "Отмена",
            ),
            Page::Done => (
                if previous.is_some() && !same {
                    "Лира обновлена"
                } else {
                    "Лира установлена"
                },
                "Открыть Лиру",
                "Закрыть",
            ),
            Page::Working => ("Устанавливаем Лиру", "", ""),
            Page::Failed => ("Установка прервана", "Повторить", "Назад"),
        };
        c.text(title, (LEFT, 49, WIDTH, 45), 29, PAPER, 1, false);
        let size = super::FILES.iter().map(|(_, b)| b.len()).sum::<usize>() as f32 / 1048576.;
        let version =
            if let Some(v) = previous.filter(|v| *v != VERSION && self.page == Page::Ready) {
                format!("Версия {v}   →   {VERSION}     ·     Windows x64")
            } else {
                format!("Версия {VERSION}     ·     Windows x64     ·     {size:.1} МБ").replace(
                    &format!("{size:.1}"),
                    &format!("{size:.1}").replace('.', ","),
                )
            };
        c.text(&version, (LEFT, 96, WIDTH, 24), 14, DIM, 0, false);
        match self.page {
            Page::Ready => {
                c.text(
                    "Папка установки",
                    (LEFT, 144, WIDTH, 25),
                    14,
                    PAPER,
                    1,
                    false,
                );
                self.folder(c, 176);
                for (k, y, enabled, bold) in [
                    (
                        Desktop,
                        246,
                        self.plan.desktop,
                        if previous.is_some() {
                            "Обновить ярлык на рабочем столе"
                        } else {
                            "Создать ярлык на рабочем столе"
                        },
                    ),
                    (
                        Start,
                        284,
                        self.plan.start,
                        if previous.is_some() {
                            "Обновить ярлык в меню «Пуск»"
                        } else {
                            "Добавить ярлык в меню «Пуск»"
                        },
                    ),
                ] {
                    c.rect(
                        (LEFT, y + 9, 18, 18),
                        5,
                        if enabled {
                            self.fill(k, ACC, 0xffdecaff, 0xffaa87dd)
                        } else {
                            self.fill(k, 0xff727183, ACC, ACC)
                        },
                    );
                    if enabled {
                        c.poly(
                            &[
                                (LEFT + 3, y + 18),
                                (LEFT + 5, y + 16),
                                (LEFT + 8, y + 19),
                                (LEFT + 14, y + 13),
                                (LEFT + 16, y + 15),
                                (LEFT + 8, y + 23),
                            ],
                            DARK,
                        );
                    } else {
                        c.rect((LEFT + 1, y + 10, 16, 16), 4, BG);
                    }
                    c.text(
                        bold,
                        (LEFT + 30, y, WIDTH - 30, 36),
                        15,
                        if self.hover == Some(k) { ACC } else { PAPER },
                        0,
                        false,
                    );
                }
                c.text("\u{e946}", (LEFT - 1, 334, 20, 28), 15, DIM, 2, true);
                c.text(
                    if previous.is_some() {
                        "Профили, вкладки и настройки сохранятся."
                    } else {
                        "Браузер по умолчанию останется прежним."
                    },
                    (LEFT + 29, 334, WIDTH - 29, 28),
                    13,
                    DIM,
                    0,
                    false,
                );
            }
            Page::Working => {
                c.text(&self.message, (LEFT, 213, 340, 30), 16, PAPER, 1, false);
                c.aligned_text(
                    &format!("{}%", self.percent),
                    (LEFT + 339, 213, 75, 30),
                    15,
                    ACC,
                    1,
                    2,
                );
                c.rect((LEFT, 257, WIDTH, 7), 4, 0xff32323b);
                c.rect((LEFT, 257, WIDTH * self.percent / 100, 7), 4, ACC);
            }
            Page::Failed | Page::Done => {
                let done = self.page == Page::Done;
                let color = if done { 0xff89dfba } else { 0xffffa4a8 };
                c.rect((LEFT, 151, 40, 40), 20, color & 0xffffff | 0x24000000);
                c.text(
                    if done { "\u{e73e}" } else { "\u{e7ba}" },
                    (LEFT, 151, 40, 40),
                    19,
                    color,
                    2,
                    true,
                );
                c.text(
                    if done {
                        "Файлы проверены"
                    } else {
                        "Проверьте папку и доступ к файлам"
                    },
                    (LEFT + 52, 151, WIDTH - 52, 40),
                    18,
                    PAPER,
                    1,
                    false,
                );
                if done {
                    self.folder(c, 213);
                }
                let info = if self.message.is_empty() {
                    "Браузер готов к работе."
                } else {
                    &self.message
                };
                Self::paragraph(
                    c,
                    info,
                    if done { 279 } else { 212 },
                    if self.message.is_empty() {
                        DIM
                    } else {
                        0xffffbfaa
                    },
                );
            }
        }
        for (k, (x, y, w, h)) in self.controls() {
            let r = (x, y, w, h);
            match k {
                Close | Minimize => {
                    c.rect(
                        r,
                        0,
                        self.fill(
                            k,
                            0,
                            if k == Close { 0xffbb3149 } else { 0xff303039 },
                            0xff443848,
                        ),
                    );
                    c.text(
                        if k == Close { "\u{e8bb}" } else { "\u{e921}" },
                        r,
                        12,
                        PAPER,
                        2,
                        true,
                    );
                }
                Primary => {
                    c.rect((LEFT, 385, WIDTH, 1), 0, 0xff2e2e38);
                    c.rect(r, 10, self.fill(k, ACC, 0xffd9c2ff, 0xffad8ae1));
                    c.text(action, (x + 4, y, w - 29, h), 15, DARK, 1, true);
                    c.text("\u{e72a}", (x + w - 42, y, 30, h), 15, DARK, 2, true);
                }
                Cancel => {
                    c.rect(r, 10, self.fill(k, 0xff23232c, 0xff30303b, 0xff1e1e25));
                    c.text(cancel, r, 15, PAPER, 1, true);
                }
                _ => {}
            }
            if self.focus == Some(k) {
                c.rect(
                    (x + 4, y + h - 4, w - 8, 2),
                    1,
                    if k == Primary { DARK } else { ACC },
                );
            }
        }
        GdipFlush(c.g, 1);
    }
}

unsafe fn apply(hwnd: HWND, key: Key) {
    // Drop the state borrow before entering a native dialog or window loop.
    let mut browse = false;
    let mut minimize = false;
    let mut close = false;
    UI.with_borrow_mut(|u| {
        let Some(s) = u.as_mut() else { return };
        if !s.controls().iter().any(|a| a.0 == key) {
            return;
        }
        match key {
            Desktop => s.plan.desktop ^= true,
            Start => s.plan.start ^= true,
            Folder => browse = true,
            Minimize => minimize = true,
            Cancel if s.page == Page::Failed => s.switch(Page::Ready, String::new()),
            Close | Cancel => close = true,
            Primary if s.page == Page::Done => {
                match Command::new(s.plan.root.join("Lira.exe"))
                    .current_dir(&s.plan.root)
                    .spawn()
                {
                    Ok(_) => close = true,
                    Err(e) => s.message = format!("Не удалось открыть браузер. {e}"),
                }
            }
            Primary => {
                if SetTimer(hwnd, 1, 30, None) != 0 {
                    s.begin()
                } else {
                    s.switch(Page::Failed, "Не удалось запустить установку.".into())
                }
            }
        }
    });
    if close {
        DestroyWindow(hwnd);
        return;
    }
    if minimize {
        ShowWindow(hwnd, SW_MINIMIZE);
        return;
    }
    if browse {
        let selected = super::choose(windows::Win32::Foundation::HWND(hwnd));
        UI.with_borrow_mut(|u| {
            if let Some(s) = u.as_mut() {
                match selected {
                    Ok(Some(folder)) => s.plan.root = folder,
                    Err(e) => s.switch(Page::Failed, format!("Не удалось выбрать папку. {e}")),
                    _ => {}
                }
                s.hover = None;
            }
        });
    }
    InvalidateRect(hwnd, null(), 0);
}
unsafe fn scale(dpi: u32) -> f32 {
    let mut area = RECT::default();
    if SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0) == 0 {
        return dpi as f32 / 96.;
    }
    (dpi as f32 / 96.)
        .min((area.bottom - area.top - 12) as f32 / H as f32)
        .min((area.right - area.left - 12) as f32 / W as f32)
        .max(0.55)
}
unsafe extern "system" fn proc(h: HWND, m: u32, wp: usize, lp: isize) -> isize {
    match m {
        WM_ERASEBKGND => return 1,
        WM_DESTROY => {
            PostQuitMessage(0);
        }
        WM_CLOSE => apply(h, Close),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            UI.with_borrow_mut(|u| {
                if let Some(s) = u.as_mut() {
                    let (w, h) = (s.px(W), s.px(H));
                    let mut c = Canvas::new(dc, w, h, s.scale);
                    s.draw(&mut c);
                    BitBlt(dc, 0, 0, w, h, c.dc, 0, 0, SRCCOPY);
                }
            });
            EndPaint(h, &ps);
        }
        WM_DPICHANGED => {
            let factor = scale((wp & 0xffff) as u32);
            UI.with_borrow_mut(|u| {
                if let Some(s) = u.as_mut() {
                    s.scale = factor;
                    s.art = None;
                }
            });
            let r = &*(lp as *const RECT);
            SetWindowPos(
                h,
                null_mut(),
                r.left,
                r.top,
                (W as f32 * factor).round() as i32,
                (H as f32 * factor).round() as i32,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            InvalidateRect(h, null(), 0);
        }
        WM_NCHITTEST => {
            let mut p = POINT {
                x: lp as i16 as i32,
                y: (lp >> 16) as i16 as i32,
            };
            ScreenToClient(h, &mut p);
            if UI.with_borrow(|u| {
                u.as_ref()
                    .is_some_and(|s| p.x < s.px(SIDE) || p.y < s.px(39) && p.x < s.px(708))
            }) {
                return HTCAPTION as isize;
            }
            return HTCLIENT as isize;
        }
        WM_MOUSEMOVE | WM_MOUSELEAVE => {
            if m == WM_MOUSEMOVE {
                let mut t = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: h,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut t);
            }
            UI.with_borrow_mut(|u| {
                if let Some(s) = u.as_mut() {
                    let k = if m == WM_MOUSELEAVE { None } else { s.hit(lp) };
                    if k != s.hover {
                        s.hover = k;
                        InvalidateRect(h, null(), 0);
                    }
                    if k.is_some() {
                        SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                    }
                }
            });
        }
        WM_LBUTTONDOWN => {
            SetCapture(h);
            UI.with_borrow_mut(|u| {
                if let Some(s) = u.as_mut() {
                    s.focus = None;
                    s.pressed = s.hit(lp);
                }
            });
            InvalidateRect(h, null(), 0);
        }
        WM_LBUTTONUP => {
            let key = UI.with_borrow_mut(|u| {
                let s = u.as_mut()?;
                s.pressed.take().filter(|&k| Some(k) == s.hit(lp))
            });
            ReleaseCapture();
            if let Some(k) = key {
                apply(h, k)
            }
        }
        WM_CAPTURECHANGED => {
            UI.with_borrow_mut(|u| {
                if let Some(s) = u.as_mut() {
                    s.pressed = None;
                }
            });
            InvalidateRect(h, null(), 0);
        }
        WM_KEYDOWN if (lp & (1 << 30)) == 0 => {
            let key = UI.with_borrow_mut(|u| {
                let s = u.as_mut()?;
                match wp as u16 {
                    VK_TAB => {
                        s.cycle(GetKeyState(VK_SHIFT as i32) < 0);
                        InvalidateRect(h, null(), 0);
                        None
                    }
                    VK_RETURN => Some(s.focus.unwrap_or(Primary)),
                    VK_ESCAPE => Some(Cancel),
                    VK_SPACE => s.focus,
                    _ => None,
                }
            });
            if let Some(k) = key {
                apply(h, k)
            }
        }
        WM_TIMER => {
            UI.with_borrow_mut(|u| {
                if let Some(s) = u.as_mut() {
                    if s.poll() {
                        InvalidateRect(h, null(), 0);
                    }
                    if s.rx.is_none() {
                        KillTimer(h, 1);
                    }
                }
            });
        }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    0
}

pub fn start(plan: Plan) -> Result<(), String> {
    let _com = super::Com::new().map_err(|e| e.to_string())?;
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut token = 0;
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            ..Default::default()
        };
        if GdiplusStartup(&mut token, &input, null_mut()) != 0 {
            return Err("Не удалось запустить графику Windows.".into());
        }
        let result = window(plan);
        UI.take();
        GdiplusShutdown(token);
        result
    }
}
unsafe fn window(plan: Plan) -> Result<(), String> {
    let instance = GetModuleHandleW(null());
    let name = wide(if cfg!(test) {
        "Lira.Setup.Test"
    } else {
        "Lira.Setup.Wizard"
    });
    let title = wide("Лира — установка");
    let other = if cfg!(test) {
        null_mut()
    } else {
        FindWindowW(name.as_ptr(), title.as_ptr())
    };
    if !other.is_null() {
        ShowWindow(other, SW_RESTORE);
        SetForegroundWindow(other);
        return Ok(());
    }
    let wc = WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: instance,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hIcon: LoadIconW(instance, 1usize as _),
        lpszClassName: name.as_ptr(),
        ..Default::default()
    };
    if RegisterClassW(&wc) == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let mut r = RECT::default();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut r as *mut RECT).cast(), 0);
    let s = Wizard::new(plan, scale(GetDpiForSystem()));
    let (w, h) = (s.px(W), s.px(H));
    UI.set(Some(s));
    let hwnd = CreateWindowExW(
        WS_EX_APPWINDOW,
        name.as_ptr(),
        title.as_ptr(),
        WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU,
        (r.left + r.right - w) / 2,
        (r.top + r.bottom - h) / 2,
        w,
        h,
        null_mut(),
        null_mut(),
        instance,
        null(),
    );
    if hwnd.is_null() {
        return Err(std::io::Error::last_os_error().to_string());
    }
    for (attr, value) in [
        (DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND as u32),
        (DWMWA_BORDER_COLOR, 0x00443b40),
    ] {
        DwmSetWindowAttribute(hwnd, attr as u32, (&value as *const u32).cast(), 4);
    }
    #[cfg(not(test))]
    {
        ShowWindow(hwnd, SW_SHOWNORMAL);
        UpdateWindow(hwnd);
    }
    #[cfg(test)]
    {
        // Exercise the wizard with its own invisible HWND. No shell links,
        // desktop input, or access to a user's installation.
        apply(hwnd, Desktop);
        apply(hwnd, Start);
        UI.with_borrow(|u| {
            let s = u.as_ref().unwrap();
            assert!(!s.plan.desktop && !s.plan.start);
            assert!(s.plan.base.starts_with(std::env::temp_dir()));
        });
        apply(hwnd, Primary);
        let timeout = std::time::Instant::now();
        while UI.with_borrow(|u| u.as_ref().unwrap().page == Page::Working) {
            assert!(timeout.elapsed().as_secs() < 10);
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, hwnd, 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        UI.with_borrow(|u| assert!(u.as_ref().unwrap().page == Page::Done));
        apply(hwnd, Cancel);
    }
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    Ok(())
}

#[test]
fn preview_states_and_dpi() {
    let _com = super::Com::new().unwrap();
    unsafe {
        let mut token = 0;
        assert_eq!(
            GdiplusStartup(
                &mut token,
                &GdiplusStartupInput {
                    GdiplusVersion: 1,
                    ..Default::default()
                },
                null_mut()
            ),
            0
        );
        let dc = GetDC(null_mut());
        for (i, page, scale, version) in [
            (0, Page::Ready, 1., None),
            (1, Page::Ready, 1.25, Some(VERSION)),
            (2, Page::Ready, 1., Some("1.8.1")),
            (3, Page::Working, 1., None),
            (4, Page::Done, 1., None),
            (5, Page::Failed, 1., None),
            (6, Page::Ready, 2., None),
        ] {
            let mut plan = Plan::at(std::path::PathBuf::from(r"C:\Users\Example\AppData\Local"));
            plan.previous = version.map(str::to_string);
            let mut s = Wizard::new(plan, scale);
            s.page = page;
            if s.page == Page::Working {
                s.update(Progress::Copy(3));
            }
            if s.page == Page::Failed {
                s.message =
                    "Файлы используются. Закройте все окна Лиры и повторите попытку.".into();
            }
            for (k, (x, y, w, h)) in s.controls() {
                assert!(x >= 0 && y >= 0 && x + w <= W && y + h <= H);
                let pos = s.px(x + w / 2) | (s.px(y + h / 2) << 16);
                assert_eq!(s.hit(pos as isize), Some(k));
            }
            if s.page == Page::Working {
                assert_eq!(s.controls().len(), 1);
            }
            let mut c = Canvas::new(dc, s.px(W), s.px(H), s.scale);
            s.draw(&mut c);
            if let Some(dir) = std::env::var_os("LIRA_PREVIEWS") {
                let path = std::path::PathBuf::from(dir).join(format!("setup-{i}.png"));
                c.save(path.to_str().unwrap());
                assert!(path.exists());
            }
        }
        ReleaseDC(null_mut(), dc);
        GdiplusShutdown(token);
    }
}

#[test]
fn worker_installs_in_temp_and_reports_error_and_retry() {
    let tmp = std::env::temp_dir().join(format!("LiraWizard-{}", std::process::id()));
    std::fs::create_dir(&tmp).unwrap();
    let mut plan = Plan::at(tmp.clone());
    plan.desktop = false;
    plan.start = false;
    std::fs::create_dir_all(&plan.root).unwrap();
    let obstruction = plan.root.join("unrelated");
    std::fs::write(&obstruction, "test").unwrap();
    let mut s = Wizard::new(plan, 1.);
    for success in [false, true] {
        s.begin();
        assert!(s.page == Page::Working);
        let start = std::time::Instant::now();
        while s.page == Page::Working {
            assert!(start.elapsed().as_secs() < 10);
            s.poll();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        if success {
            assert!(s.page == Page::Done && s.percent == 100 && s.message.is_empty());
            assert!(s.plan.root.join("Lira.exe").is_file());
        } else {
            assert!(s.page == Page::Failed && s.message.contains("занята"));
            assert!(!s.plan.root.join("Lira.exe").exists());
            std::fs::remove_file(&obstruction).unwrap();
        }
    }
    std::fs::remove_dir_all(&tmp).unwrap();
}

#[test]
fn native_wizard_lifecycle() {
    let tmp = std::env::temp_dir().join(format!("LiraNative-{}", std::process::id()));
    std::fs::create_dir(&tmp).unwrap();
    let plan = Plan::at(tmp.clone());
    let exe = plan.root.join("Lira.exe");
    start(plan).unwrap();
    assert_eq!(
        std::fs::metadata(exe).unwrap().len(),
        super::FILES[1].1.len() as u64
    );
    assert!(UI.with_borrow(Option::is_none));
    std::fs::remove_dir_all(&tmp).unwrap();
}
