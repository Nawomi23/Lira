#![windows_subsystem = "windows"]
#![allow(dead_code)]
mod art;
mod documents;
mod file_types;
mod island;
mod media;
mod model;
mod tab_title;
mod thumbs;
mod web;
mod workspace_icons;
use std::result::Result::Ok;
use web::*;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    OpenDocument,
    None,
    Suggestions,
    Suggest(usize),
    Back,
    Forward,
    Reload,
    Zoom(i32),
    Group(usize),
    NewGroup,
    EditGroup(usize),
    RemoveGroup(usize),
    Widgets,
    WidgetMenu(bool),
    SwapWidgets,
    CompactWidgets,
    Period(usize),
    City,
    FindCity,
    PickCity(usize),
    Profiles,
    EditPerson(bool),
    SavePerson,
    PersonColor(usize),
    Account,
    CloudNext,
    CloudPush,
    CloudPull,
    CloudReset,
    CloudHelp,
    PhotoPick,
    PhotoReset,
    OpenPerson(u32),
    DefaultPerson,
    Theme(usize),
    Accent(usize),
    CustomAccent,
    TintTab,
    TabWidth(usize),
    Columns(usize),
    ShowSearch,
    RailItem(usize),
    ResetColors,
    ShowWeather,
    ShowReport,
    RefreshWeather,
    WeatherSource,
    TabList,
    Reopen(u64),
    SpaceChoices,
    WithTab,
    Downloads,
    DownloadsRail,
    Tasks,
    Mute(u64),
    Dev,
    Mini,
    Max,
    Exit,
    Menu,
    RightMenu,
    Catalog,
    GetAddon(usize),
    WebStore,
    StoreInstall,
    Customize,
    Background(usize),
    ChoosePhoto,
    ShowBrand,
    ShowTiles,
    TileSize,
    ResetLook,
    Page(i32),
    Spaces,
    Space(usize),
    NewSpace,
    EditSpace(usize),
    DelSpace(usize),
    MoveSpace(usize, i32),
    SleepSpace(usize),
    Unload(usize),
    Tab(u64),
    Close(u64),
    New,
    Next(i32),
    Nth(usize),
    Undo,
    Duplicate(u64),
    Pin(u64),
    Keep(u64),
    Transfer(u64, usize),
    MoveList(u64),
    TabOpts(u64),
    SpaceOpts(usize),
    SpaceContext(usize, i32, i32),
    Cycle(i32),
    Home,
    Bar,
    Submit,
    Escape,
    Search,
    Marks,
    History,
    Mark,
    ArtAccent(usize),
    Island,
    Referer,
    SelectMenu(usize),
    SelectOption(usize, usize),
    ResetSection(usize),
    WinDefault,
    CheckDefault,
    Hair,
    Blink,
    Meteors,
    Deny(u8),
    ScaleMenu,
    PortraitSize(usize),
    ArtReset,
    Classic(bool),
    Engines,
    Notes,
    AddNote,
    RemoveNote(usize),
    Settings,
    PrefsBack,
    Prefs(usize),
    SuggestEnabled,
    StartHome,
    WheelTabs,
    AskClose,
    Clock,
    TabIcons,
    Engine(usize),
    Delay(u64),
    SwitchRail,
    Clear,
    PickIcon(usize),
    SaveSpace,
    Open(usize),
    Remove(usize),
    Dial(usize),
    AddDial,
    EditDial(usize),
    DeleteDial(usize),
    AddCurrent,
    Scroll(i32),
    Hide,
    Full,
    Center,
    CenterSubmit,
    Privacy,
    Extensions,
    Install,
    RefreshExt,
    ToggleExt(usize),
    DeleteExt(usize),
    CopyLinks(usize),
    PasteLinks(usize),
    ClearData,
    Protect,
    Strict,
    Remember,
    Restore,
    Motion,
}
mod cloud;
mod dashboard;
mod downloads;
mod gallery;
mod icons;
mod links;
mod personalization;
mod popup;
mod privacy;
mod profiles;
mod settings;
#[cfg(feature = "smoke")]
mod smoke;
mod splash;
mod start;
mod store;
enum Event {
    OpenLink(String),
    Video(media::Update),
    Playing(u64, u64, Instant, bool),
    Thumbnail(media::Key, String, Option<Favicon>),
    File(downloads::Entry),
    Installed(String),
    StoreResult(bool),
    Listed(Vec<privacy::Extension>),
    Notice(&'static str),
    Blur,
    Env(Option<Env>),
    Ready(u64, u64, Option<Control>),
    Web(u64, u64, Change),
    Do(Action),
}
use model::{Link, Session};
use paint::*;
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    path::PathBuf,
    ptr::{null, null_mut},
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Gdi::*, GdiPlus::*},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::{EM_SETSEL, WM_MOUSELEAVE},
        HiDpi::*,
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::*,
    },
};
mod first_paint;
mod layout;
mod library;
mod links_win;
mod paint;
mod window;
// Never bind event handlers on the spare until a real tab consumes it.
const SPARE: u64 = u64::MAX;
const WAKE: u32 = WM_APP + 23;
const REPAINT: u32 = WM_APP + 25;
const RESTORE_FIELDS: u32 = WM_APP + 26;
const SCENE_READY: u32 = WM_APP + 24;
const SHOP: &str = "https://chromewebstore.google.com/category/extensions?hl=ru";
thread_local! {
 static MAIN:Cell<HWND>=const{Cell::new(null_mut())};
 static APP:RefCell<Option<App>>=const{RefCell::new(None)};
 static QUEUE:RefCell<VecDeque<Event>>=const{RefCell::new(VecDeque::new())};
 static PROFILE_EPOCH:Cell<u64>=const{Cell::new(0)};
}
// WebView2 callbacks can outlive a controller. Never deliver a late event
// (including a completed environment or extension list) to the next profile.
fn scoped_post() -> impl Fn(Event) + Copy {
    let epoch = PROFILE_EPOCH.get();
    move |event| {
        if PROFILE_EPOCH.get() == epoch {
            post(event);
        } else if let Event::Ready(_, _, Some(ctrl)) = event {
            unsafe {
                let _ = ctrl.Close();
            }
        }
    }
}
fn post(e: Event) {
    QUEUE.with_borrow_mut(|q| q.push_back(e));
    unsafe {
        PostMessageW(MAIN.get(), WAKE, 0, 0);
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn down(k: i32) -> bool {
    unsafe { GetKeyState(k) < 0 }
}
fn key_action(v: u32) -> Option<Action> {
    use Action as A;
    let ctrl = down(17);
    let shift = down(16);
    let alt = down(18);
    Some(match v {
        0x54 if ctrl && shift => A::Undo,
        0x54 if ctrl => A::New,
        0x57 if ctrl => A::Close(0),
        0x4c if ctrl => A::Bar,
        0x4f if ctrl => A::OpenDocument,
        0x44 if ctrl => A::Mark,
        0x48 if ctrl => A::History,
        0x42 if ctrl => A::Marks,
        0x4a if ctrl => A::Downloads,
        0x52 if ctrl => A::Reload,
        0x45 if ctrl && shift => A::WebStore,
        0x45 if ctrl => A::Spaces,
        0x50 if ctrl && shift => A::Prefs(15),
        0x20 if ctrl => A::Search,
        0x71 => A::Search,
        0x74 => A::Reload,
        0x75 => A::Bar,
        0x7b => A::Dev,
        0x7a => A::Full,
        9 if ctrl => A::Next(if shift { -1 } else { 1 }),
        0x21 if ctrl => A::Next(-1),
        0x22 if ctrl => A::Next(1),
        0x31..=0x39 if alt => A::Space(v as usize - 49),
        0x31..=0x39 if ctrl => A::Nth(v as usize - 49),
        0x25 if alt => A::Back,
        0x27 if alt => A::Forward,
        0x26 if alt => A::Cycle(-1),
        0x28 if alt => A::Cycle(1),
        0xbb | 0x6b if ctrl => A::Zoom(1),
        0xbd | 0x6d if ctrl => A::Zoom(-1),
        0x30 if ctrl => A::Zoom(0),
        0xbc if ctrl => A::Settings,
        0x1b => A::Escape,
        _ => return None,
    })
}
unsafe fn text_of(h: HWND) -> String {
    let mut b = vec![0; GetWindowTextLengthW(h) as usize + 1];
    let n = GetWindowTextW(h, b.as_mut_ptr(), b.len() as i32);
    String::from_utf16_lossy(&b[..n as usize])
}
unsafe fn set(h: HWND, s: &str) {
    SetWindowTextW(h, wide(s).as_ptr());
}
// A first mouse click copies the displayed page. Keyboard focus, partial
// selections, search drafts and subsequent caret placement are left alone.
unsafe extern "system" fn address_proc(
    h: HWND,
    msg: u32,
    wp: usize,
    lp: isize,
    uid: usize,
    pending: usize,
) -> isize {
    use windows_sys::Win32::UI::{
        Controls::EM_GETSEL,
        Shell::{DefSubclassProc, SetWindowSubclass},
    };
    if msg == WM_LBUTTONDOWN {
        SetWindowSubclass(
            h,
            Some(address_proc),
            uid,
            (GetFocus() != h && GetKeyState(VK_SHIFT as i32) >= 0) as usize,
        );
    } else if pending != 0
        && matches!(
            msg,
            WM_LBUTTONUP | WM_KILLFOCUS | WM_CANCELMODE | WM_CAPTURECHANGED
        )
    {
        SetWindowSubclass(h, Some(address_proc), uid, 0);
    }
    let result = DefSubclassProc(h, msg, wp, lp);
    if msg == WM_LBUTTONUP && pending != 0 && GetFocus() == h {
        let selection = SendMessageW(h, EM_GETSEL, 0, 0) as u32;
        if selection as u16 == (selection >> 16) as u16 {
            APP.with(|app| {
                if let Ok(state) = app.try_borrow() {
                    if let Some(a) = state.as_ref() {
                        a.copy_displayed_address();
                    }
                }
            });
        }
    }
    result
}
unsafe fn select_text(h: HWND) {
    SetFocus(h);
    SendMessageW(h, EM_SETSEL, 0, -1);
}
type ArtLayer = (R, f32, usize, usize, Canvas);
struct App {
    island: island::Island,
    thumbs: thumbs::Thumbs,
    clicked_tab: Option<u64>,
    activation_point: Option<(i32, i32)>,
    art_cache: RefCell<Option<ArtLayer>>,
    portrait: std::cell::OnceCell<Option<Favicon>>,
    select_menu: Option<usize>,
    default_browser: String,
    youtube_warm: bool,
    deny: std::rc::Rc<Cell<u8>>,
    motion_clock: Instant,
    scale_menu: bool,
    center_suggestions: bool,
    center: HWND,
    page: usize,
    cue_engine: usize,
    widget_point: Option<(i32, i32)>,
    suggestions: Vec<(String, String, Option<u64>)>,
    choice: usize,
    popup: HWND,
    space_popup: HWND,
    space_target: Option<usize>,
    space_hits: Vec<(R, Action, String)>,
    space_hover: Action,
    pop_hits: Vec<(R, Action, String)>,
    pop_hover: Action,
    anim: Instant,
    protect: std::rc::Rc<Cell<bool>>,
    counter: std::rc::Rc<Cell<u64>>,
    manager: Option<View>,
    extensions: Vec<privacy::Extension>,
    need_profile: Option<Action>,
    store_job: Option<store::Pending>,
    installing: bool,
    staged: Option<store::Package>,
    rebuild: Cell<bool>,
    chrome_only: Cell<bool>,
    home_cached: bool,
    revealing: bool,
    frame: Option<(i32, i32, f32, Canvas, Option<Canvas>)>,
    hot: Option<R>,
    hwnd: HWND,
    bar: HWND,
    edit: HWND,

    font: HFONT,
    scale: f32,
    w: i32,
    h: i32,
    model: Session,
    dir: PathBuf,
    env: Option<Env>,
    spare: Option<Control>,
    warming: Option<u64>,
    web_intent: Option<Instant>,
    web_idle: Option<Instant>,
    starting: bool,
    building: HashMap<u64, u64>,
    seq: u64,
    views: HashMap<u64, View>,
    hits: Vec<(R, Action, String)>,
    panel: Action,
    scroll: usize,
    hover: Action,
    pressed: Action,
    selection: usize,
    query: String,
    last: u64,
    pending_address: bool,
    dirty: bool,
    note: String,
    noted: Instant,
    broken: bool,
    full: bool,
    document_full: Option<(u64, bool)>,
    minimized: bool,
    window_before_full: WINDOWPLACEMENT,
    right_anchor: bool,
    pref_page: usize,
    pref_trail: Vec<usize>,
    cloud: cloud::Cloud,
    people: profiles::People,
    profile_lock: Option<std::fs::File>,
    recent: downloads::List,
    site_icons: icons::Cache,
    move_current: bool,
    dash: dashboard::Dashboard,
    preview: bool,
}
impl App {
    unsafe fn new(hwnd: HWND, people: profiles::People, preview: bool) -> Self {
        let dir = people.dir();
        let scale = GetDpiForWindow(hwnd) as f32 / 96.;
        let create = || {
            CreateWindowExW(
                0,
                wide("EDIT").as_ptr(),
                null(),
                WS_CHILD | WS_CLIPSIBLINGS | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                0,
                0,
                0,
                0,
                hwnd,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        let bar = create();
        windows_sys::Win32::UI::Shell::SetWindowSubclass(bar, Some(address_proc), 1, 0);
        let edit = create();
        let center = create();
        let create_popup = || {
            CreateWindowExW(
                0,
                wide("LiraPicker").as_ptr(),
                null(),
                WS_CHILD | WS_CLIPSIBLINGS,
                0,
                0,
                0,
                0,
                hwnd,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };

        let popup = create_popup();
        let space_popup = create_popup();
        let font = window::edit_font(scale);
        for e in [bar, edit, center] {
            SendMessageW(e, WM_SETFONT, font as usize, 1);
            SendMessageW(e, 0x00c5, 32768, 0);
        }
        SendMessageW(
            bar,
            0x1501,
            1,
            wide("Искать в Яндекс или ввести адрес").as_ptr() as isize,
        );
        let mut model = Session::load(&dir);
        model.upgrade_ui();
        if model.style_revision < 2 && model.background == 0 && model.photo.is_empty() {
            Self::wallpaper(&dir, &mut model);
        }
        model.style_revision = 2;
        Self {
            center,
            art_cache: Default::default(),
            portrait: Default::default(),
            select_menu: None,
            default_browser: String::new(),
            youtube_warm: false,
            deny: std::rc::Rc::new(Cell::new(model.look.deny)),
            motion_clock: Instant::now(),
            scale_menu: false,
            center_suggestions: false,
            page: 0,
            cue_engine: usize::MAX,
            popup,
            space_popup,
            space_target: None,
            space_hits: vec![],
            space_hover: Action::None,
            widget_point: None,
            suggestions: vec![],
            choice: 0,
            pop_hover: Action::None,
            pop_hits: vec![],
            anim: Instant::now(),
            protect: std::rc::Rc::new(Cell::new(model.protect)),
            counter: Default::default(),
            manager: None,
            extensions: vec![],
            need_profile: None,
            store_job: None,
            installing: false,
            staged: None,
            rebuild: Cell::new(true),
            chrome_only: Cell::new(false),
            home_cached: false,
            revealing: false,
            frame: None,
            hot: None,
            hwnd,
            bar,
            edit,
            font,
            scale,
            w: 1200,
            h: 780,
            model,
            cloud: cloud::Cloud::load(&dir),
            island: island::Island::new(hwnd),
            thumbs: thumbs::Thumbs::default(),
            clicked_tab: None,
            activation_point: None,
            recent: downloads::List::load(&dir),
            site_icons: icons::Cache::load(&dir),
            dir,
            env: None,
            spare: None,
            warming: None,
            web_intent: None,
            web_idle: None,
            starting: false,
            building: HashMap::new(),
            seq: 0,
            views: HashMap::new(),
            hits: vec![],
            panel: Action::None,
            scroll: 0,
            hover: Action::None,
            pressed: Action::None,
            selection: 0,
            query: String::new(),
            last: 0,
            pending_address: false,
            dirty: false,
            note: String::new(),
            noted: Instant::now(),
            broken: false,
            full: false,
            document_full: None,
            minimized: false,
            window_before_full: WINDOWPLACEMENT::default(),
            right_anchor: false,
            pref_page: 0,
            pref_trail: Vec::new(),
            people,
            profile_lock: None,
            move_current: false,
            dash: Default::default(),
            preview,
        }
    }
    fn active(&self) -> u64 {
        self.model.active()
    }
    fn rail(&self) -> i32 {
        if self.model.sidebar() && !self.full {
            42
        } else {
            0
        }
    }
    fn left(&self) -> i32 {
        self.rail()
            + if self.panel != Action::None && !self.floating() {
                314
            } else {
                0
            }
    }
    fn px(&self, n: i32) -> i32 {
        (n as f32 * self.scale).round() as i32
    }
    fn logical(&self, n: i32) -> i32 {
        (n as f32 / self.scale).floor() as i32
    }
    fn hit(&self, x: i32, y: i32) -> Action {
        self.hits
            .iter()
            .rev()
            .find(|(r, _, _)| inside(*r, x, y))
            .map_or(Action::None, |p| p.1)
    }
    fn redraw(&self) {
        self.chrome_only.set(false);
        self.rebuild.set(true);
        unsafe {
            InvalidateRect(self.hwnd, null(), 0);
        }
    }
    fn say(&mut self, s: &str) {
        self.note = s.into();
        self.noted = Instant::now();
    }
    unsafe fn confirm(&self, s: &str) -> bool {
        MessageBoxW(
            self.hwnd,
            wide(s).as_ptr(),
            wide("Lira").as_ptr(),
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
        ) == IDYES
    }
    unsafe fn layout(&mut self) {
        let mut r = RECT::default();
        GetClientRect(self.hwnd, &mut r);
        if r.right <= 0 || r.bottom <= 0 {
            return;
        }
        self.w = self.logical(r.right);
        self.h = self.logical(r.bottom);
        let scale = self.scale;
        let px = |i: i32| (i as f32 * scale).round() as i32;
        let hwnd = self.hwnd;
        let place = |win, x, y, w| {
            let (x, y, w, h) = (px(x), px(y), px(w), px(21));
            let mut r = RECT::default();
            GetWindowRect(win, &mut r);
            let mut pt = POINT {
                x: r.left,
                y: r.top,
            };
            ScreenToClient(hwnd, &mut pt);
            if pt.x != x || pt.y != y || r.right - r.left != w || r.bottom - r.top != h {
                SetWindowPos(win, null_mut(), x, y, w, h, SWP_NOACTIVATE | SWP_NOZORDER);
            }
            if GetWindowLongW(win, GWL_STYLE) as u32 & WS_VISIBLE == 0 {
                ShowWindow(win, SW_SHOWNA);
            }
        };
        if self.full {
            ShowWindow(self.bar, SW_HIDE);
        } else {
            place(self.bar, 222, 54, self.w - 394);
        }
        if self.cue_engine != self.model.engine {
            let prompt = format!(
                "Искать в {}",
                ["Яндекс", "Google", "DuckDuckGo"][self.model.engine]
            );
            let center_hint = if self.model.look.classic {
                prompt.as_str()
            } else {
                "Поиск или адрес сайта"
            };
            SendMessageW(self.center, 0x1501, 0, wide(center_hint).as_ptr() as isize);
            SendMessageW(
                self.bar,
                0x1501,
                1,
                wide(&format!("{prompt} или ввести адрес")).as_ptr() as isize,
            );
            self.cue_engine = self.model.engine;
        }
        let id = self.active();
        // Compose before detaching the old WebView. The destination DC is
        // reacquired afterwards because WS_CLIPCHILDREN changes its clip.
        let switching = self.views.iter().any(|(&k, v)| k != id && v.visible)
            || self
                .views
                .get(&id)
                .is_some_and(|v| !v.visible || v.first_frame.is_some());
        let prepared = if switching && !self.preview && IsIconic(self.hwnd) == 0 {
            let dc = GetDC(self.hwnd);
            if dc.is_null() {
                None
            } else {
                self.chrome_only.set(false);
                self.rebuild.set(true);
                let animated = self.effects() || self.hot.is_some();
                self.draw_frame(dc, None, true);
                ReleaseDC(self.hwnd, dc);
                self.frame.as_ref().map(|(_, _, _, base, c)| {
                    if animated {
                        c.as_ref().unwrap_or(base).dc
                    } else {
                        base.dc
                    }
                })
            }
        } else {
            None
        };
        if !self.full
            && self.model.current_tab().link.url.is_empty()
            && !self.model.look.hide_search
        {
            let (x, y, w, _) = self.search_rect();
            if self.model.look.classic {
                place(self.center, x + 40, y + 15, w - 65);
            } else {
                place(self.center, x + 69, y + 17, w - 129);
            }
        } else {
            ShowWindow(self.center, SW_HIDE);
        }
        if !matches!(
            self.panel,
            Action::Catalog
                | Action::Settings
                | Action::Notes
                | Action::City
                | Action::Account
                | Action::EditPerson(_)
                | Action::Search
                | Action::Marks
                | Action::History
                | Action::EditSpace(_)
                | Action::NewSpace
                | Action::AddDial
                | Action::EditDial(_)
                | Action::NewGroup
                | Action::EditGroup(_)
        ) {
            ShowWindow(self.edit, SW_HIDE);
        }
        let bounds = windows::Win32::Foundation::RECT {
            left: if self.full { 0 } else { self.px(self.left()) },
            top: if self.full {
                0
            } else {
                self.px(if self.store_id().is_some() { 130 } else { 84 })
            },
            right: r.right,
            bottom: r.bottom,
        };
        // Never expose the bare host between two ready WebViews.
        let mut waiting = false;
        if let Some(v) = self.views.get_mut(&id) {
            waiting = v.prepare_frame(bounds);
            if !waiting {
                v.show(true, bounds);
            }
        }
        if waiting {
            if SetTimer(self.hwnd, 10, self.views[&id].frame_interval(), None) == 0 {
                let v = self.views.get_mut(&id).unwrap();
                v.finish_frame();
                v.show(true, bounds);
            }
        } else {
            KillTimer(self.hwnd, 10);
        }
        for (&k, v) in &mut self.views {
            if k != id && v.first_frame.is_some() {
                v.finish_frame();
                v.stop_tracking();
            }
            if k != id && v.visible {
                if let Some(t) = self.model.get(k) {
                    v.keep_playing(k, &t.link.url);
                }
                if v.visible {
                    v.show(false, bounds);
                }
            }
        }
        self.commit_address();
        self.popup_layout();
        self.place_island();
        if self.effects() {
            SetTimer(self.hwnd, 7, 33, None);
        } else {
            KillTimer(self.hwnd, 7);
        }
        if let Some(src) = prepared {
            // EDIT repaints independently of the parent (WS_CLIPCHILDREN).
            // Flush its queued text change in the same presentation pass,
            // before the new tab strip and home canvas become visible.
            if !self.full {
                UpdateWindow(self.bar);
                if self.model.current_tab().link.url.is_empty() && !self.model.look.hide_search {
                    UpdateWindow(self.center);
                }
            }
            let dc = GetDC(self.hwnd);
            if !dc.is_null() {
                let ok = BitBlt(dc, 0, 0, r.right, r.bottom, src, 0, 0, SRCCOPY);
                GdiFlush();
                ReleaseDC(self.hwnd, dc);
                if ok != 0 {
                    ValidateRect(self.hwnd, null());
                    return;
                }
            }
        }
        self.redraw();
    }
    unsafe fn present_page(&mut self, _reason: &str) {
        KillTimer(self.hwnd, 10);
        let id = self.active();
        if let Some(v) = self.views.get_mut(&id) {
            #[cfg(feature = "smoke")]
            if std::env::args().any(|arg| arg == "--check-launch") {
                if let Some(start) = v.first_frame {
                    smoke::report(&format!(
                        "Presentation ({_reason}) after {} ms since controller",
                        start.elapsed().as_millis()
                    ));
                }
            }
            if !v.present_frame() {
                self.layout();
            }
            #[cfg(feature = "smoke")]
            smoke::page_shown(_reason);
            if self.panel == Action::None && GetFocus() == self.hwnd {
                self.views[&id].focus();
            }
        }
    }
    unsafe fn profile(&self) -> Option<privacy::Profile> {
        self.views
            .values()
            .next()
            .or(self.manager.as_ref())
            .and_then(|v| privacy::profile(v).ok())
    }
    // Warm up on user intent, without navigating or sending typed text.
    unsafe fn expect_navigation(&mut self) {
        if self.preview || self.broken || !self.model.current_tab().link.url.is_empty() {
            return;
        }
        self.web_intent = Some(Instant::now());
        self.web_idle = None;
        if self.env.is_none() && !self.starting {
            self.starting = init(&self.dir.join("Web").to_string_lossy()).is_ok();
        }
        self.prime();
    }
    unsafe fn web_maintenance(&mut self) {
        if self.env.is_none() {
            return;
        }
        if self.web_intent.is_some_and(|t| t.elapsed().as_secs() < 8) {
            self.prime();
            return;
        }
        let expired = self.web_intent.take().is_some();
        if self.starting
            || !self.building.is_empty()
            || self.need_profile.is_some()
            || self.store_job.is_some()
            || self.installing
            || matches!(
                self.panel,
                Action::Extensions | Action::Catalog | Action::Privacy
            )
        {
            self.web_idle = None;
            return;
        }
        if !self.views.is_empty() {
            self.web_idle = None;
            if expired || IsIconic(self.hwnd) != 0 {
                self.discard_spare();
            }
            return;
        }
        if !self.model.current_tab().link.url.is_empty() {
            return;
        }
        // Briefly reuse Chromium across close/open sequences. Never evict
        // a real tab (including sleeping pages, downloads and media).
        if !expired
            && self
                .web_idle
                .get_or_insert_with(Instant::now)
                .elapsed()
                .as_secs()
                < 8
        {
            return;
        }
        self.discard_spare();
        self.extensions.clear();
        self.manager = None;
        self.env = None;
        self.youtube_warm = false;
        self.web_idle = None;
    }
    unsafe fn prime(&mut self) {
        let Some(env) = self.env.as_ref() else { return };
        if self.broken
            || self.spare.is_some()
            || self.warming.is_some()
            || !self.building.is_empty()
            || IsIconic(self.hwnd) != 0
            || self.views.get(&self.active()).is_some_and(|v| v.busy)
        {
            return;
        }
        self.seq += 1;
        if controller(env, self.hwnd, SPARE, self.seq).is_ok() {
            self.warming = Some(self.seq);
        }
    }
    unsafe fn discard_spare(&mut self) {
        self.warming = None;
        if let Some(ctrl) = self.spare.take() {
            let _ = ctrl.Close();
        }
    }
    unsafe fn ensure(&mut self) {
        if self.need_profile.is_some() && self.profile().is_none() {
            if let Some(env) = &self.env {
                if !self.building.contains_key(&0) {
                    self.seq += 1;
                    if controller(env, self.hwnd, 0, self.seq).is_ok() {
                        self.building.insert(0, self.seq);
                    } else {
                        self.need_profile = None;
                        self.say("Профиль недоступен");
                    }
                }
            } else if !self.starting {
                self.starting = init(&self.dir.join("Web").to_string_lossy()).is_ok();
            }
            return;
        }
        let id = self.active();
        if self.views.contains_key(&id)
            || self.building.contains_key(&id)
            || self.model.current_tab().link.url.is_empty()
        {
            return;
        }
        self.web_idle = None;
        self.web_intent = None;
        if let Some(env) = &self.env {
            self.seq += 1;
            if let Some(ctrl) = self.spare.take() {
                self.building.insert(id, self.seq);
                self.event(Event::Ready(id, self.seq, Some(ctrl)));
            } else if self.warming.is_some() {
                // The completion callback re-checks which tab still wants a view.
            } else if controller(env, self.hwnd, id, self.seq).is_ok() {
                self.building.insert(id, self.seq);
            } else {
                self.broken = true;
            }
        } else if !self.starting {
            self.starting = init(&self.dir.join("Web").to_string_lossy()).is_ok();
            self.broken = !self.starting;
        }
    }
    fn static_home(&self) -> bool {
        !self.full
            && !self.preview
            && !self.model.look.classic
            && self.page == 0
            && self.model.current_tab().link.url.is_empty()
            && self.note.is_empty()
            && !self.model.look.meteors
            && !self.model.look.hair
            && !self.model.look.blink
            && (self.panel == Action::None || self.floating())
            && unsafe { GetFocus() != self.center }
    }
    fn refresh_chrome(&self) {
        self.refresh_toolbar();
        if self.rail() > 0 {
            unsafe {
                InvalidateRect(
                    self.hwnd,
                    &RECT {
                        left: 0,
                        top: self.px(84),
                        right: self.px(self.rail()),
                        bottom: self.px(self.h + 1),
                    },
                    0,
                );
            }
        }
    }
    fn refresh_toolbar(&self) {
        if !self.rebuild.replace(true) {
            self.chrome_only.set(self.home_cached && self.static_home());
        }
        unsafe {
            InvalidateRect(
                self.hwnd,
                &RECT {
                    left: 0,
                    top: 0,
                    right: self.px(self.w + 1),
                    bottom: self.px(84),
                },
                0,
            );
        }
    }
    unsafe fn copy_displayed_address(&self) {
        let url = &self.model.current_tab().link.url;
        if !url.is_empty() && text_of(self.bar) == *url {
            SendMessageW(self.bar, EM_SETSEL, 0, -1);
            #[cfg(feature = "smoke")]
            if std::env::args().any(|arg| arg == "--smoke") {
                smoke::COPIED.set(url.clone());
                return;
            }
            links::write(self.hwnd, url);
        }
    }
    unsafe fn commit_address(&mut self) {
        if std::mem::take(&mut self.pending_address) {
            set(self.bar, &self.model.current_tab().link.url);
        }
    }
    unsafe fn sync(&mut self) {
        let id = self.active();
        if self
            .document_full
            .is_some_and(|(owner, _)| owner != id || self.model.current_tab().link.url.is_empty())
        {
            self.leave_video();
        }
        // Keep the entire visible home surface intact across empty tabs.
        // Leave any existing damage from resize or a closing popup intact.
        let same_home = self.last != id
            && self.home_cached
            && self.static_home()
            && self.panel == Action::None
            && !self.views.contains_key(&self.last);
        let switching = self.last != id;
        self.views.retain(|k, v| {
            (switching && v.visible) || self.model.get(*k).is_some_and(|t| !t.link.url.is_empty())
        });
        self.thumbs.retain(&self.model);
        if self.last != id {
            if self.model.get(self.last).is_some()
                && self
                    .views
                    .get(&self.last)
                    .is_some_and(|v| v.visible && !v.audio)
            {
                self.request_thumbnail(self.last);
            }
            self.hide_preview();
            self.hot = None;
            self.hover = Action::None;
            self.staged = None;
            self.last = id;
            self.broken = false;
            self.page = 0;
            if GetWindowTextLengthW(self.center) > 0 {
                set(self.center, "");
            }
            SetFocus(self.hwnd);
            // SetWindowText on the native EDIT can paint synchronously.
            // Do not publish a new page's address over the previous surface.
            self.pending_address = true;
        }

        // Consuming a warm controller delivers Ready synchronously. Its
        // layout already presented the new tab and address in one pass.
        let had_view = self.views.contains_key(&id);
        if !self.broken {
            self.ensure();
        }
        self.dirty = true;
        if same_home {
            self.refresh_chrome();
        } else if had_view || !self.views.contains_key(&id) {
            self.layout();
        }
        if switching {
            // Handles same-home switches and layouts deferred by minimization.
            self.commit_address();
            self.views
                .retain(|k, _| self.model.get(*k).is_some_and(|t| !t.link.url.is_empty()));
            if let Some(v) = self.views.get(&id).filter(|v| v.visible) {
                v.focus();
            }
            if self.env.is_some() && self.model.current_tab().link.url.is_empty() {
                self.expect_navigation();
            }
        }
    }
    unsafe fn pane(&mut self, p: Action) {
        self.dismiss_space_context();
        if p != Action::None {
            self.hide_preview();
        }
        let prior = self.panel;
        if p == Action::Settings && prior != p && !self.preview {
            self.default_browser = settings::current_default();
        }
        if prior == Action::None && p == Action::None {
            return;
        }
        KillTimer(self.hwnd, 2);
        // Finish a cancelled reveal before reusing a child of the same size.
        if self.revealing {
            self.revealing = false;
            self.reveal(1.0);
        }
        if prior == Action::None || matches!(p, Action::Menu | Action::RightMenu) {
            self.right_anchor = p == Action::RightMenu;
        }
        let simple = prior == Action::None || self.floating();
        if self.floating() && prior != p && IsWindowVisible(self.edit) != 0 {
            ShowWindow(self.edit, SW_HIDE);
        }
        let old_focus = GetFocus();
        let was_hot = self.hot.is_some();
        self.pop_hover = Action::None;
        self.pop_hits.clear();
        self.scale_menu = false;
        self.select_menu = None;
        if prior != Action::Settings || p != Action::Settings {
            self.pref_trail.clear();
        }
        self.panel = p;
        self.hot = None;
        self.hover = Action::None;
        self.scroll = 0;
        self.suggestions.clear();
        self.choice = 0;
        self.query.clear();
        if p != Action::City {
            self.dash.cancel_search();
        }
        if matches!(
            p,
            Action::Profiles | Action::Settings | Action::EditPerson(_)
        ) {
            self.people.refresh();
        }
        set(self.edit, "");
        let hint = match p {
            Action::Settings => "Поиск по настройкам",
            Action::Notes => "Текст заметки",
            Action::Catalog => "Поиск или ссылка на расширение из Chrome Web Store",
            Action::History => "Поиск по названию или адресу",
            Action::Search | Action::Marks => "Поиск",
            Action::NewSpace => "Название пространства",
            Action::AddDial => "Адрес сайта",
            Action::NewGroup => "Название группы",
            Action::City => "Введи город",
            Action::Account => self.cloud.hint(),
            Action::EditPerson(_) => "Имя профиля",
            _ => "",
        };
        SendMessageW(self.edit, 0x1501, 1, wide(hint).as_ptr() as isize);
        match p {
            Action::EditPerson(create) => {
                self.people.error.clear();
                self.people.color = if create {
                    (self.people.others.len() + 2) % 8
                } else {
                    self.people.me.color
                };
                self.people.begin(create);
                if !create {
                    set(self.edit, &self.people.me.name);
                }
            }
            Action::City => {
                self.dash.cancel_search();
                set(self.edit, &self.model.look.city.name);
            }
            Action::NewSpace => {
                self.selection = 4;
                set(self.edit, "Новое пространство");
            }
            Action::EditSpace(i) => {
                let w = &self.model.spaces[i];
                self.selection = w.icon;
                set(self.edit, &w.title);
            }
            Action::EditGroup(i) => set(self.edit, &self.model.pages[i].0),
            Action::AddDial => {
                set(self.edit, &self.model.current_tab().link.url);
            }
            Action::EditDial(i) => {
                if let Some(link) = self.model.tiles().get(i) {
                    set(self.edit, &link.title);
                }
            }
            _ => {}
        }
        if self.floating() {
            SetFocus(self.hwnd);
        }
        if (self.floating() || p == Action::None) && simple && !self.preview && !self.full {
            if !matches!(
                p,
                Action::NewSpace
                    | Action::Settings
                    | Action::Notes
                    | Action::EditPerson(_)
                    | Action::Account
                    | Action::City
                    | Action::History
                    | Action::Marks
                    | Action::Search
                    | Action::EditSpace(_)
                    | Action::EditGroup(_)
                    | Action::NewGroup
                    | Action::AddDial
                    | Action::EditDial(_)
                    | Action::Catalog
            ) {
                ShowWindow(self.edit, SW_HIDE);
            }
            self.popup_layout();
            if prior != p || old_focus == self.bar || was_hot {
                if self.home_cached && self.static_home() {
                    self.refresh_chrome();
                } else {
                    self.redraw();
                }
            }
        } else {
            self.layout();
        }
        if prior != p && prior != Action::None {
            for edit in [self.center, self.bar] {
                if IsWindowVisible(edit) != 0 {
                    InvalidateRect(edit, null(), 0);
                }
            }
        }
        if self.model.motion
            && matches!(p, Action::Spaces | Action::TabList | Action::Widgets)
            && prior == Action::None
            && !self.preview
        {
            self.anim = Instant::now();
            self.revealing = true;
            self.reveal(0.84);
            SetTimer(self.hwnd, 2, 15, None);
        }
        if IsWindowVisible(self.edit) != 0 {
            select_text(self.edit);
        } else if GetFocus() == self.edit {
            SetFocus(self.hwnd);
        }
    }
    unsafe fn go(&mut self, url: &str) {
        self.hide_preview();
        if !model::allowed(url) {
            self.say("Проверь адрес сайта");
            return;
        }
        let id = self.active();
        self.pane(Action::None);
        self.broken = false;
        self.page = 0;
        set(self.center, "");
        let guard =
            first_paint::youtube(url) && !first_paint::youtube(&self.model.current_tab().link.url);
        self.model.edit(id).unwrap().link = Link::new("", url);
        set(self.bar, url);
        SetFocus(self.hwnd);
        if let Some(v) = self.views.get_mut(&id) {
            if v.navigate(url).is_err() {
                self.say("Не удалось открыть сайт");
            } else if guard {
                v.begin_open(url, id, self.youtube_warm);
                v.document_changed(false);
                v.first_frame = Some(Instant::now());
            } else {
                v.focus();
            }
        }
    }
    fn rows(&self) -> Vec<usize> {
        let q = self.query.trim().to_lowercase();
        let src = if self.panel == Action::Marks {
            &self.model.marks
        } else {
            &self.model.history
        };
        src.iter()
            .enumerate()
            .filter(|(_, l)| {
                l.name().to_lowercase().contains(&q) || l.url.to_lowercase().contains(&q)
            })
            .map(|(i, _)| i)
            .collect()
    }
    unsafe fn suggest(&mut self) {
        self.hide_preview();
        if !self.model.suggest {
            return;
        }
        self.center_suggestions = GetFocus() == self.center;
        let original = text_of(if self.center_suggestions {
            self.center
        } else {
            self.bar
        });
        let q = original.trim().to_lowercase();
        self.choice = 0;
        self.suggestions.clear();
        if q.is_empty() {
            if self.panel == Action::Suggestions {
                self.pane(Action::None);
            }
            return;
        }
        if !matches!(self.panel, Action::Suggestions | Action::None) {
            self.pane(Action::None);
        }
        let Some(url) = model::address(&original, self.model.engine) else {
            if self.panel == Action::Suggestions {
                self.pane(Action::None);
            }
            return;
        };
        self.suggestions.push((original, url, None));
        let links = self
            .model
            .spaces
            .iter()
            .flat_map(|w| {
                w.tabs
                    .iter()
                    .map(|t| (&t.link, Some(t.id), w.title.as_str()))
            })
            .chain(self.model.marks.iter().map(|l| (l, None, "Закладка")))
            .chain(
                self.model
                    .tiles()
                    .iter()
                    .map(|l| (l, None, "Экспресс-панель")),
            )
            .chain(self.model.history.iter().map(|l| (l, None, "История")));
        for (link, id, source) in links {
            if link.url.is_empty()
                || (!link.name().to_lowercase().contains(&q)
                    && !link.url.to_lowercase().contains(&q))
                || self.suggestions.iter().skip(1).any(|l| l.1 == link.url)
            {
                continue;
            }
            self.suggestions.push((
                format!("{}  ·  {}", link.name(), source),
                link.url.clone(),
                id,
            ));
            if self.suggestions.len()
                >= if self.center_suggestions {
                    ((self.h - self.search_rect().1 - 72) / 46).clamp(1, 6) as usize
                } else {
                    8
                }
            {
                break;
            }
        }
        self.panel = Action::Suggestions;
        self.pop_hits.clear();
        self.pop_hover = Action::None;
        self.popup_layout();
    }
    unsafe fn action(&mut self, a: Action) {
        use Action as A;
        if self.document_full.is_some() && matches!(a, A::Escape | A::Full) {
            self.leave_video();
            return;
        }
        if self.space_target.is_some() && matches!(a, A::Escape | A::Scroll(_)) {
            self.dismiss_space_context();
            if a == A::Escape {
                return;
            }
        }
        if self.full
            && !matches!(
                a,
                A::Full
                    | A::None
                    | A::Zoom(_)
                    | A::Reload
                    | A::Back
                    | A::Forward
                    | A::Center
                    | A::CenterSubmit
                    | A::Dial(_)
                    | A::Page(_)
                    | A::Exit
                    | A::Mini
                    | A::Group(_)
            )
        {
            self.leave_video();
            self.set_fullscreen(false);
            if a == A::Escape {
                return;
            }
        }
        let id = self.active();
        let n = self.model.spaces.len();
        let cur = self.model.current;
        if let A::SelectMenu(i) = a {
            self.select_menu = if self.select_menu == Some(i) {
                None
            } else {
                Some(i)
            };
            self.pop_hits.clear();
            InvalidateRect(self.popup, null(), 0);
            return;
        }
        if self.select_menu.take().is_some() {
            self.pop_hits.clear();
            InvalidateRect(self.popup, null(), 0);
            if a == A::Escape {
                return;
            }
        }
        if a == A::ScaleMenu {
            self.scale_menu ^= true;
            self.pop_hits.clear();
            InvalidateRect(self.popup, null(), 0);
            return;
        }
        if self.scale_menu {
            self.scale_menu = false;
            self.pop_hits.clear();
            InvalidateRect(self.popup, null(), 0);
            if a == A::Escape {
                return;
            }
        }
        match a{
   A::Submit|A::CenterSubmit if self.panel==A::Suggestions&&(GetFocus()==self.bar||GetFocus()==self.center)=>{self.action(A::Suggest(self.choice));return},
   A::Suggest(i)=>{if let Some((_,url,tab))=self.suggestions.get(i).cloned(){if let Some(t)=tab.filter(|t|self.model.get(*t).is_some()){self.action(A::Tab(t));set(self.bar,&self.model.current_tab().link.url);SetFocus(self.hwnd);if let Some(v)=self.views.get(&t){v.focus();}return}else{self.go(&url)}}},
   A::OpenDocument=>{
       self.pane(A::None);
       if let Some(path)=documents::pick(self.hwnd){
           if let Some(uri)=documents::open(std::path::Path::new(&path)){self.event(Event::OpenLink(uri))}
           else{self.say("Проверь формат и расположение файла на локальном диске");}
       }
       return
   },
   A::ShowWeather=>{self.model.weather = !self.model.weather;self.dashboard_tick();},
   A::RefreshWeather=>{self.pane(A::None);self.refresh_weather();return},
   A::WeatherSource=>{self.model.add("https://open-meteo.com/",true);self.pane(A::None);},
   A::ShowReport=>self.model.privacy_card = !self.model.privacy_card,
   A::Group(i)=>{self.model.group_to(i);self.page=0;self.pane(A::None);},
   A::RemoveGroup(i)=>if i>0&&i<self.model.pages.len()&&self.confirm("Убрать группу и сохранить её закладки в «Общие»?"){
      self.model.group_to(0);let (_,items)=self.model.pages.remove(i);self.model.dial.extend(items);self.page=0;self.pane(A::None);
   },
   A::Reopen(t)=>{if let Some(i)=self.model.closed.iter().position(|v|v.id==t){let tab=self.model.closed.remove(i);self.model.closed.insert(0,tab);self.model.undo();self.pane(A::None);}},
   A::NewSpace|A::WithTab=>{self.move_current=a==A::WithTab;self.pane(A::NewSpace);return},
   A::Center=>{if self.floating(){self.pane(A::None);}SetFocus(self.center);return},
   A::Customize if !self.model.look.classic=>{self.action(A::Prefs(3));return},
   A::Customize=>{
    if !self.model.current_tab().link.url.is_empty(){self.model.add("",true);self.sync();}
    self.pane(if self.panel==a{A::None}else{a});return
   },
   A::Background(i)=>{self.model.background=i;if i!=3{self.model.photo.clear();}free_scene();},
   A::ChoosePhoto=>{
    if let Some(path)=start::pick_photo(self.hwnd){
      if start::photo_usable(&path){self.model.photo=path;self.model.background=3;free_scene();}
      else{self.say("Не удалось открыть картинку. Выбери PNG или JPEG размером до 32 МБ.");}
    }
   },
   A::Page(delta)=>{self.page=self.page.saturating_add_signed(delta as isize);self.hot=None;self.redraw();return},
   A::ShowBrand=>{self.model.show_brand = !self.model.show_brand;if !self.model.show_brand{self.model.group_to(0);self.page=0;}},
   A::ShowTiles=>if self.model.look.classic{self.model.show_tiles^=true}else{self.model.look.no_launchers^=true},
   A::TileSize=>{self.page=0;self.model.compact_tiles = !self.model.compact_tiles;},
   A::ResetLook=>{self.model.background=0;self.model.photo.clear();Self::wallpaper(&self.dir,&mut self.model);self.model.show_tiles=true;self.model.show_brand=true;self.model.compact_tiles=false;self.page=0;free_scene();},
   A::StoreInstall=>{if self.staged.as_ref().is_some_and(|p|Some(&p.id)==self.store_target().as_ref()){self.approve_store();}else{self.staged=None;self.begin_download();}return},
   A::WebStore=>{self.model.open_shop();self.pane(A::None);},
   A::Privacy|A::Extensions|A::Catalog=>{
    let next=if self.panel==a{A::None}else{a};self.pane(next);
    if matches!(next,A::Extensions|A::Catalog){self.action(A::RefreshExt);}return
   },
   A::RefreshExt|A::Install|A::ClearData|A::GetAddon(_)=>{
    if matches!(a,A::GetAddon(_))&&self.panel!=A::Catalog{return}
    if a==A::RefreshExt&&self.profile().is_none()&&!matches!(self.panel,A::Extensions|A::Catalog){return}
    let Some(profile)=self.profile()else{self.need_profile=Some(a);self.ensure();return};
    let res=match a{
     A::RefreshExt=>privacy::list(&profile),
     A::GetAddon(i)=>{
       if let Some(item)=gallery::ITEMS.get(i){
        if !self.confirm(&format!("Установить «{}»?\n\n{}\n\nСтили расширения будут применяться на всех HTTP- и HTTPS-страницах. Для уже открытых страниц потребуется обновление.",item.title,item.desc)){return}
        let Ok(path)=gallery::prepare(&self.dir,i)else{self.say("Не удалось сохранить файлы расширения");self.redraw();return};
        privacy::add(&profile,&path.to_string_lossy())
       }else{return}
     },
     A::Install=>{if let Some(path)=privacy::pick_manifest(self.hwnd){
       if !self.confirm(&format!("Загрузить расширение из папки\n{path}?\n\nРасширения могут читать и изменять данные сайтов в пределах своих разрешений. Продолжай, только если доверяешь источнику.")){return}
       privacy::add(&profile,&path)
      }else{return}},
     _=>{if !self.confirm("Удалить cookies, кеш, данные сайтов и журнал движка Lira? Потребуется заново войти на сайты."){return}self.thumbs=thumbs::Thumbs::default();self.youtube_warm=false;privacy::clear(&profile)}
    };if res.is_err(){self.say("WebView2 не смог выполнить действие");}self.redraw();return
   },
   A::ToggleExt(i)|A::DeleteExt(i)=>{
    let remove=matches!(a,A::DeleteExt(_));if remove&&!self.confirm("Удалить расширение из Lira? Исходная папка останется на диске."){return}
    if let Some(ext)=self.extensions.get(i){if privacy::change(ext,remove).is_err(){self.say("Не удалось изменить расширение");}}
   },
   A::CopyLinks(i)=>{
    let links=self.model.spaces[i].tabs.iter().map(|t|t.link.url.as_str()).filter(|u|!u.is_empty()).collect::<Vec<_>>().join("\r\n");
    self.say(if links::write(self.hwnd,&links){"Ссылки пространства скопированы"}else{"Нет ссылок или буфер обмена недоступен"});
    if self.space_target.is_some(){self.dismiss_space_context();self.redraw();}else{self.pane(A::None);}
   },
   A::PasteLinks(i)=>{
    let links=links::parse(&links::read(self.hwnd).unwrap_or_default(),&self.model.spaces[i]);
    if links.is_empty(){self.say("В буфере нет новых ссылок. Скопируй ссылки пространства в Vivaldi.");self.redraw();return}
    if !self.confirm(&format!("Добавить ссылки из буфера в «{}»? Количество — {}. Фоновые страницы загрузятся только после выбора.",self.model.spaces[i].title,links.len())){return}
    self.model.current=i;let first=self.model.here().tabs.len()==1&&self.model.current_tab().link.url.is_empty();
    for (j,url) in links.iter().enumerate(){if first&&j==0{let t=self.model.active();self.model.edit(t).unwrap().link=Link::new("",url);self.last=0;}else{self.model.add(url,false);}}
    self.pane(A::None);self.say(&format!("Перенесено ссылок — {}",links.len()));
   },
   A::Protect=>{self.model.protect = !self.model.protect;self.protect.set(self.model.protect);self.say("Для изменения уже открытой страницы обнови её");},
   A::Strict=>{let on = !self.model.strict;if let Some(p)=self.profile(){if privacy::tracking(&p,on).is_err(){self.say("Не удалось изменить защиту");self.redraw();return}}
    self.model.strict=on;},
   A::Remember=>{if self.model.remember&&!self.confirm("Отключить историю Lira и удалить список посещённых и недавно закрытых страниц? Открытые вкладки и данные сайтов сохранятся."){return}
    self.model.remember = !self.model.remember;self.model.history.clear();self.model.closed.clear();},
   A::Restore=>{if self.model.restore&&!self.confirm("Отключить сохранение открытых вкладок? После перезапуска пространства будут пустыми."){return}
    self.model.restore = !self.model.restore;},
   A::ArtAccent(i)=>self.model.look.art_accent=i,
   A::PortraitSize(i)=>self.model.look.portrait_scale=i,
   A::ArtReset=>{self.model.look.art_accent=0;self.model.look.portrait_scale=0;},
   A::Classic(old)=>{self.model.look.classic=old;self.cue_engine=usize::MAX;self.page=0;self.hot=None;free_scene();},
   A::Engines|A::Notes=>{self.pane(a);return},
   A::AddNote=>{let s=text_of(self.edit);if !s.trim().is_empty() && self.model.look.notes.len()<6{self.model.look.notes.insert(0,s.trim().chars().take(240).collect());set(self.edit,"");select_text(self.edit);}},
   A::RemoveNote(i)=>{if i<self.model.look.notes.len(){self.model.look.notes.remove(i);}},
   A::Prefs(i)=>{
        if self.panel==A::Settings && self.pref_page!=i{
            if self.pref_trail.len()==32{self.pref_trail.remove(0);}
            self.pref_trail.push(self.pref_page);
        }
        self.pref_page=i;self.pane(A::Settings);return
   },
   A::PrefsBack|A::Back if self.panel==A::Settings=>{
        if let Some(page)=self.pref_trail.pop(){self.pref_page=page;self.pane(A::Settings)}
        else{self.pane(A::None)}
        return
   },
   A::Profiles|A::City|A::EditPerson(_)|A::WidgetMenu(_)=>{self.pane(if self.panel==a{A::None}else{a});return},
   A::Account=>{self.pane(a);return},
   A::CloudNext|A::CloudPush|A::CloudPull|A::CloudReset|A::CloudHelp=>{self.account_action(a);return},
   A::PhotoPick if matches!(self.panel,A::EditPerson(_))=>{
      if let Some(path)=start::pick_image(self.hwnd,"Выбрать фотографию профиля"){
          if let Some(bytes)=start::thumbnail(self.hwnd,&path,&self.dir){self.people.picture(Some(bytes));}
          else{self.people.error="Не удалось прочитать PNG или JPEG".into();}
      }
      self.popup_layout();self.redraw();return
   },
   A::PhotoReset=>{self.people.picture(None);InvalidateRect(self.popup,null(),0);return},
   A::PersonColor(i) if i<COLORS.len()=>{self.people.color=i;if let Some(p)=&mut self.people.draft{p.color=i;}InvalidateRect(self.popup,null(),0);return},
   A::DefaultPerson=>{if self.people.make_default().is_err(){self.say("Не удалось сохранить выбор профиля");}self.popup_layout();return},
   A::OpenPerson(profile)=>{self.open_person(profile);return},
   A::SavePerson=>{if let A::EditPerson(create)=self.panel{
    match self.people.update(create,&text_of(self.edit),&self.model){
      Ok(_)=>{self.update_title();self.pane(A::Profiles);if create{self.scroll=self.people.others.len().saturating_sub(5);}self.redraw();},
      Err(msg)=>{self.people.error=msg;InvalidateRect(self.popup,null(),0);select_text(self.edit);}
    }
   } return},
   A::FindCity=>{self.dash.search(&text_of(self.edit));self.pop_hits.clear();InvalidateRect(self.popup,null(),0);return},
   A::PickCity(i)=>{if let Some(city)=self.dash.choice(i){self.model.look.city=city;self.dash.reset_location();self.pane(A::None);self.dashboard_tick();}},
   A::Theme(i)=>self.model.look.theme=i,
   A::Accent(i)=>{self.model.look.accent=i;self.model.look.custom=None;},
   A::CustomAccent=>{if let Some(rgb)=self.model.look.pick(self.hwnd){self.model.look.custom=Some(rgb);}},
   A::ResetColors=>{self.model.look.theme=0;self.model.look.accent=0;self.model.look.custom=None;self.model.look.tint_tab=false;},
   A::TintTab=>self.model.look.tint_tab^=true,
   A::TabWidth(i)=>self.model.look.tab_width=i,
   A::Columns(i)=>{self.page=0;self.model.look.columns=i;},
   A::ShowSearch=>self.model.look.hide_search^=true,
   A::RailItem(i) if i<5=>self.model.look.hidden^=1<<i,
   A::Period(i)=>self.model.look.period=i,
   A::SwapWidgets=>self.model.look.reverse^=true,
   A::CompactWidgets=>self.model.look.compact^=true,
   A::SuggestEnabled=>self.model.suggest = !self.model.suggest,
   A::StartHome=>self.model.start_home = !self.model.start_home,
   A::WheelTabs=>self.model.wheel_tabs = !self.model.wheel_tabs,
   A::AskClose=>self.model.ask_close = !self.model.ask_close,
   A::Clock=>self.model.clock = !self.model.clock,
   A::TabIcons=>self.model.tab_icons = !self.model.tab_icons,
   A::Deny(i) if i<5=>{self.model.look.deny^=1<<i;self.deny.set(self.model.look.deny);},
   A::WinDefault=>{settings::open_defaults(self.hwnd);return},
   A::CheckDefault=>{self.default_browser=settings::current_default();InvalidateRect(self.popup,null(),0);return},
   A::Hair=>self.model.look.hair^=true,
   A::Blink=>self.model.look.blink^=true,
   A::Meteors=>self.model.look.meteors^=true,
   A::Island=>{self.model.hide_island^=true;self.hide_preview();self.thumbs=thumbs::Thumbs::default();},
   A::Referer=>{self.model.hide_referer^=true;for v in self.views.values(){let _=privacy::set_referrer_policy(v,self.model.hide_referer);}},
   A::SelectOption(k,v)=>match k{
    6=>{self.model.ua=v.min(5);
    let mut ok=true;
    for view in self.views.values(){ok &= privacy::apply_agent(view,self.model.ua).is_ok();}
    if !ok{self.say("Не удалось изменить User-Agent во всех вкладках");}
    },
    0=>self.model.engine=v.min(2),1=>self.model.look.search_size=v.min(2),2=>self.model.look.clock_corner=v.min(3),
    3=>self.model.look.timezone=v.min(5),4=>self.model.look.motion_speed=v.min(2),5=>self.model.look.wind=v.min(2),_=>{}
   },
   A::ResetSection(3)=>{self.model.engine=0;self.model.clock=true;let l=&mut self.model.look;l.search_size=0;l.clock_corner=0;l.timezone=0;l.no_launchers=false;l.hide_search=false;},
   A::ResetSection(11)=>{self.model.motion=true;let l=&mut self.model.look;l.hair=false;l.meteors=false;l.blink=false;l.motion_speed=0;l.wind=0;},
   A::Motion=>self.model.motion = !self.model.motion,
   A::None=>return,A::Exit=>{PostMessageW(self.hwnd,WM_CLOSE,0,0);return},A::Mini=>{PostMessageW(self.hwnd,WM_SYSCOMMAND,SC_MINIMIZE as _,0);return},
   A::Full=>{self.set_fullscreen(!self.full);return},
   A::Max=>{
    let cmd=if IsZoomed(self.hwnd)!=0 {SC_RESTORE} else {SC_MAXIMIZE};
    PostMessageW(self.hwnd, WM_SYSCOMMAND, cmd as usize,0);
    return
   },
   A::Spaces|A::Search|A::History|A::Marks|A::Settings|A::Menu|A::RightMenu|A::TabList|A::Widgets=>{self.pane(if self.panel==a{A::None}else{a});return},
   A::SpaceContext(i,_,_) if i<n=>{self.open_space_context(a);return},
   A::SpaceOpts(_)|A::EditSpace(_)|A::SpaceChoices|A::NewGroup|A::EditGroup(_)|A::TabOpts(_)|A::AddDial|A::MoveList(_)=>{self.pane(a);return},
   A::Hide=>{self.pane(A::None);return},
   A::Scroll(d)=>{self.scroll=self.scroll.saturating_add_signed(d as isize).min(self.popup_scroll_max());self.pop_hits.clear();InvalidateRect(self.popup,null(),0);return},
   A::Bar=>{self.hide_preview();if self.floating(){self.pane(A::None);}select_text(self.bar);return},
   A::Escape=>{if self.island.open{self.hide_preview();return}self.hide_preview();if self.panel!=A::None{self.pane(A::None)}else{set(self.center,"");set(self.bar,&self.model.current_tab().link.url);SetFocus(self.hwnd);if let Some(v)=self.views.get(&id){v.focus();}}return},
   A::Submit if GetFocus()==self.edit=>{match self.panel{
     A::Settings=>if let Some(i)=self.settings_results().first().copied(){self.action(A::Prefs(i));},
     A::Notes=>self.action(A::AddNote),
     A::Account=>self.action(A::CloudNext),
     A::EditPerson(_)=>self.action(A::SavePerson),
     A::City=>self.action(A::FindCity),
     A::Catalog=>{if store::listing(self.query.trim()).is_some(){self.action(A::StoreInstall);}else if let Some(i)=self.catalog_matches().first().copied(){self.action(self.card_action(i));}},
     A::NewSpace|A::EditSpace(_)|A::AddDial|A::EditDial(_)|A::NewGroup|A::EditGroup(_)=>self.action(A::SaveSpace),
     A::Search=>if let Some(&(_,t))=self.model.matches(&text_of(self.edit)).get(self.scroll.min(self.library_limit())){self.action(A::Tab(t))},
     A::Marks|A::History=>if let Some(&i)=self.rows().get(self.scroll.min(self.library_limit())){self.action(A::Open(i))},_=>()
    }return},
   A::Submit|A::CenterSubmit=>{if let Some(url)=model::address(&text_of(if a==A::CenterSubmit||GetFocus()==self.center{self.center}else{self.bar}),self.model.engine){self.go(&url)}else{self.say("Проверь адрес или поисковый запрос");}},
   A::New=>{self.model.add("",true);if self.pressed==A::None && IsWindowVisible(self.hwnd)!=0{self.clicked_tab=Some(self.active());}self.pane(A::None);self.sync();select_text(self.bar);return},
   A::Home=>{if !self.model.current_tab().link.url.is_empty(){self.action(A::New);return}self.pane(A::None);},
   A::Tab(t)=>{self.model.select(t);self.pane(A::None);},
   A::Close(t)=>{let t=if t==0{id}else{t};if self.views.get(&t).is_some_and(|v|v.downloads>0)&&!self.confirm("Загрузка ещё идёт. Закрыть вкладку?"){return}self.model.close(t);self.pane(A::None);},
   A::Undo=>{self.model.undo();self.pane(A::None);},
   A::Duplicate(t)=>{if let Some(tab)=self.model.get(t){let url=tab.link.url.clone();self.model.add(&url,true);}self.pane(A::None);},
   A::Pin(t)=>{self.model.pin(t);self.pane(A::None);},
   A::Keep(t)=>{if let Some(tab)=self.model.edit(t){tab.keep = !tab.keep;if tab.keep{if let Some(v)=self.views.get_mut(&t){v.resume();}}}self.pane(A::None);},
   A::Next(d)=>{let w=self.model.here();let i=self.model.pos(id).unwrap().1;let p=(i as i32+d).rem_euclid(w.tabs.len() as i32);self.model.select(w.tabs[p as usize].id);self.pane(A::None);},
   A::Nth(i)=>{let w=self.model.here();if let Some(t)=w.tabs.get(if i==8{w.tabs.len()-1}else{i}){self.model.select(t.id);}self.pane(A::None);},
   A::Cycle(d)=>{self.model.current=(cur as i32+d).rem_euclid(n as i32) as usize;self.pane(A::None);},
   A::Space(i)=>{if i<n{self.model.current=i;self.pane(A::None);}},
   A::Transfer(t,i)=>{self.model.transfer(t,i);self.pane(A::None);self.say("Вкладка перенесена");},
   A::MoveSpace(i,d)=>{let j=i.saturating_add_signed(d as isize);if j<n{self.model.swap(i,j);}self.pane(A::Spaces);},
   A::DelSpace(i)=>{if n>1&&self.confirm("Удалить пространство? Открытые страницы будут перенесены в оставшееся пространство."){self.model.remove(i);self.pane(A::Spaces);}},
   A::PickIcon(i) if i<workspace_icons::COUNT=>{self.selection=i;InvalidateRect(self.popup,null(),0);return},
   A::SaveSpace=>{
    let s=text_of(self.edit);let name:String=s.trim().chars().take(60).collect();let icon=self.selection;
    if name.is_empty(){self.say("Заполни поле");self.redraw();return}
    match self.panel{
     A::NewSpace=>{self.model.create(&name,icon,0);if self.move_current{self.model.transfer(id,self.model.current);self.move_current=false;}},
     A::NewGroup=>{self.model.pages.push((name,vec![]));self.model.group_to(self.model.pages.len()-1); self.page=0;},
     A::EditGroup(i)=>{if let Some(item)=self.model.pages.get_mut(i){item.0=name;}},

     A::EditDial(i)=>if let Some(link)=self.model.tiles_mut().get_mut(i){link.title=name;},
     A::EditSpace(i)=>{let w=&mut self.model.spaces[i];w.title=name;w.icon=icon;},
     A::AddDial=>{if let Some(url)=model::address(&s,self.model.engine){let label=url::Url::parse(&url).unwrap().host_str().unwrap_or("Сайт").trim_start_matches("www.").to_owned();self.model.tiles_mut().push(Link::new(&label,&url));}else{self.say("Не удалось добавить сайт");}},
     _=>{}
    }self.pane(A::None);
   },
   A::SleepSpace(i)|A::Unload(i)=>{
    if matches!(a,A::Unload(_))&&!self.confirm("Выгрузить фоновые страницы? При открытии они загрузятся заново. Несохранённые данные могут пропасть."){return}
    let mut count=0;
    for t in &self.model.spaces[i].tabs{
     if t.id==id||t.keep{continue}
     if let Some(v)=self.views.get_mut(&t.id){if v.audio||v.downloads>0||v.busy{continue}
      if matches!(a,A::Unload(_)){self.views.remove(&t.id);count+=1}else{v.sleep(t.id);if v.pending{count+=1;}}
     }
    }self.pane(A::Spaces);self.say(&format!("Обработано фоновых вкладок — {count}"));
   },
   A::Mark=>{if self.model.current_tab().link.url.is_empty(){self.pane(A::Marks);}else{self.model.bookmark();}},
   A::Open(i) if matches!(self.panel,A::Marks|A::History)=>{let src=if self.panel==A::Marks{&self.model.marks}else{&self.model.history};if let Some(l)=src.get(i){let u=l.url.clone();self.model.add(&u,true);self.pane(A::None);}},
   A::Remove(i) if matches!(self.panel,A::Marks|A::History)=>{let src=if self.panel==A::Marks{&mut self.model.marks}else{&mut self.model.history};if i<src.len(){src.remove(i);self.pop_hits.clear();self.scroll=self.scroll.min(self.library_limit());self.purge_backup();}},
   A::Clear=>{if self.confirm("Очистить список посещённых страниц в Lira?"){self.model.history.clear();self.model.closed.clear();self.purge_backup();}},
   A::Dial(i)=>if let Some(l)=self.model.tiles().get(i){let url=l.url.clone();self.go(&url)},
   A::DeleteDial(i)=>if i<self.model.tiles().len()&&self.confirm("Убрать сайт из экспресс-панели?"){self.model.tiles_mut().remove(i);self.pane(A::None);},
   A::Delay(d)=>self.model.sleep=d,A::Engine(i)=>{self.model.engine=i;if self.panel==A::Engines{self.pane(A::None);SetFocus(self.center);}},A::SwitchRail=>if self.model.look.classic{self.model.rail^=true}else{self.model.look.art_rail^=true},
   A::Mute(t)=>{if let Some(v)=self.views.get_mut(&t){v.command(a);}self.pane(A::None);},
   A::Downloads|A::DownloadsRail=>{
        if self.panel==A::Downloads {self.pane(A::None);}
        else{
            self.recent.right=a==A::Downloads;
            self.pane(A::Downloads);
        }
        return
   },
   A::Back|A::Forward|A::Reload|A::Dev|A::Tasks|A::Zoom(_)=>{
    self.pane(A::None);if let Some(v)=self.views.get_mut(&id){v.command(a);}
    else if a==A::Tasks{
      if let Some(t)=self.views.iter().max_by_key(|(_,v)|v.seen).map(|p|*p.0){self.model.select(t);self.sync();if let Some(v)=self.views.get_mut(&t){v.command(a);}}
      else{self.say("Открой сайт для доступа к этой функции");}
    }
    else if a==A::Reload{self.broken=false;}
   },
   _=>{}
  }
        if matches!(self.panel, A::WidgetMenu(_))
            && matches!(
                a,
                A::ShowWeather | A::ShowReport | A::SwapWidgets | A::CompactWidgets
            )
        {
            self.pane(A::None);
        }
        self.sync();
    }
    unsafe fn event(&mut self, e: Event) {
        match e {
            Event::OpenLink(url) => {
                self.pane(Action::None);
                self.model.add(&url, true);
                self.sync();
                return;
            }
            Event::Playing(id, g, sent, playing) => {
                if let Some(v) = self.views.get_mut(&id).filter(|v| v.gen == g) {
                    v.player_result(sent, playing);
                }
                return;
            }
            Event::Thumbnail(key, url, img) => {
                self.accept_thumbnail(key, url, img);
                return;
            }
            Event::Video(update) => {
                self.update_video(update);
                return;
            }
            Event::File(item) => {
                self.record_download(item);
                return;
            }
            Event::StoreResult(ok) => {
                self.installing = false;
                self.popup_layout();
                if let Some(p) = self.profile() {
                    let _ = privacy::list(&p);
                }
                if ok {
                    self.say("Расширение установлено. Обнови открытые страницы клавишей F5.");
                } else {
                    self.say("WebView2 отказал в установке. Расширение может быть несовместимо.");
                }
            }
            Event::Installed(id) => {
                if !self.model.addons.contains(&id) {
                    self.model.addons.push(id);
                    self.dirty = true;
                }
            }
            Event::Listed(items) => {
                self.extensions = items
                    .into_iter()
                    .filter(|e| self.model.addons.contains(&e.id))
                    .collect();
                if matches!(self.panel, Action::Extensions | Action::Catalog) {
                    self.popup_layout();
                }
            }
            Event::Notice(note) => self.say(note),
            Event::Blur => {
                if self.floating() {
                    self.pane(Action::None);
                }
            }
            Event::Do(a) => {
                self.action(a);
                return;
            }
            Event::Env(env) => {
                self.starting = false;
                self.broken = env.is_none();
                self.env = env;
                if self.broken {
                    self.need_profile = None;
                    self.say("WebView2 не запустился");
                }
                self.sync();
                if self.web_intent.is_some() {
                    self.prime();
                }
            }
            Event::Ready(SPARE, g, c) => {
                if self.warming != Some(g) {
                    if let Some(ctrl) = c {
                        let _ = ctrl.Close();
                    }
                    return;
                }
                self.warming = None;
                if let Some(ctrl) = c {
                    if ctrl.SetIsVisible(false).is_ok() {
                        self.spare = Some(ctrl)
                    } else {
                        let _ = ctrl.Close();
                    }
                }
                if !self.broken {
                    self.ensure();
                }
                return;
            }
            Event::Ready(id, g, c) => {
                if id == 0 {
                    self.building.remove(&0);
                    self.manager = c.and_then(|ctrl| View::new(ctrl, 0, g, self.deny.clone()).ok());
                    if let Some(p) = self.profile() {
                        let _ = privacy::tracking(&p, self.model.strict);
                        if let Some(a) = self.need_profile.take() {
                            post(Event::Do(a));
                        }
                    } else {
                        self.say("Профиль расширений недоступен");
                        self.need_profile = None;
                    }
                    self.redraw();
                    return;
                }
                if self.building.remove(&id) != Some(g)
                    || !self.model.get(id).is_some_and(|t| !t.link.url.is_empty())
                {
                    if let Some(ctrl) = c {
                        let _ = ctrl.Close();
                    }
                    return;
                }
                if let Some(v) = c.and_then(|ctrl| View::new(ctrl, id, g, self.deny.clone()).ok()) {
                    if let Some(env) = &self.env {
                        if privacy::filter(
                            &v,
                            env,
                            self.protect.clone(),
                            self.counter.clone(),
                            self.dash.tracked.clone(),
                        )
                        .is_err()
                        {
                            self.say("Фильтр рекламы недоступен");
                        }
                        if let Ok(p) = privacy::profile(&v) {
                            let _ = privacy::tracking(&p, self.model.strict);
                        }
                    }
                    #[cfg(feature = "smoke")]
                    let v = {
                        let mut v = v;
                        if std::env::args().any(|arg| {
                            matches!(arg.as_str(), "--check-playback" | "--check-host-video")
                        }) || std::env::current_exe().is_ok_and(|p| {
                            p.file_stem().is_some_and(|s| {
                                s.to_string_lossy()
                                    .to_ascii_lowercase()
                                    .starts_with("lira-island-")
                            })
                        }) {
                            v.command(Action::Mute(id));
                        }
                        v
                    };
                    if self.model.hide_referer {
                        let _ = privacy::set_referrer_policy(&v, true);
                    }
                    if self.model.ua != 0 && privacy::apply_agent(&v, self.model.ua).is_err() {
                        self.say("Не удалось применить User-Agent");
                    }
                    let url = &self.model.get(id).unwrap().link.url;
                    let mut v = v;
                    v.begin_open(url, id, self.youtube_warm);
                    if v.navigate(url).is_err() {
                        if id == self.active() {
                            self.broken = true;
                            self.redraw();
                        }
                        self.discard_spare();
                        return;
                    }
                    if id == self.active() {
                        v.first_frame = Some(Instant::now());
                    }
                    self.views.insert(id, v);
                    self.layout();
                    if id == self.active()
                        && self.views[&id].visible
                        && self.panel == Action::None
                        && GetFocus() == self.hwnd
                    {
                        self.views[&id].focus();
                    }
                } else if id == self.active() {
                    self.broken = true;
                }
            }
            Event::Web(id, g, change) => {
                let active = self.active() == id;
                let Some(v) = self.views.get_mut(&id).filter(|v| v.gen == g) else {
                    return;
                };
                match change {
                    Change::Fullscreen(on) => {
                        if on && !active {
                            v.exit_document_fullscreen();
                        } else {
                            self.document_mode(id, on);
                        }
                        return;
                    }
                    Change::EarlyPaint(key) => {
                        if active && v.accept_early(&key) {
                            self.present_page("event");
                        }
                        return;
                    }
                    Change::Paint(sent, state) => {
                        if v.painted(sent, state) && active {
                            #[cfg(feature = "smoke")]
                            if std::env::args().any(|a| a == "--check-sites") {
                                smoke::report(match state {
                                    PaintState::Shell(_) => "FRAME app",
                                    PaintState::Player => "FRAME controls",
                                    _ => "FRAME paint",
                                });
                            }
                            self.youtube_warm |=
                                matches!(state, PaintState::Player | PaintState::Shell(_));
                            self.present_page("paint");
                        }
                        return;
                    }
                    Change::Start(navigation) => {
                        if v.navigation != 0 && navigation != v.navigation {
                            v.stop_paint_watch();
                        }
                        v.navigation = navigation;
                        v.document_changed(false);
                        self.thumbs.forget(id);
                        v.stop_tracking();
                        v.media.reset();
                        v.busy = true;
                        v.icon = None;
                        if self.island.source.is_some_and(|k| k.id == id) {
                            self.hide_preview();
                        }
                    }
                    Change::Url(url) => {
                        v.document_changed(true);
                        let previous = store::listing(&self.model.get(id).unwrap().link.url);
                        let next = store::listing(&url);
                        if active && next.is_some() {
                            if let Ok(p) = privacy::profile(v) {
                                let _ = privacy::list(&p);
                            }
                        }
                        if active && v.first_frame.is_some() {
                            SetTimer(self.hwnd, 10, v.frame_interval(), None);
                            if v.poll_frame(id) {
                                self.present_page("fallback");
                            }
                        }
                        if active && GetFocus() != self.bar {
                            set(self.bar, &url);
                        }
                        self.model.edit(id).unwrap().link.url = url;
                        if active && previous != next {
                            self.staged = None;
                            self.layout();
                        }
                        self.dirty = true;
                    }
                    Change::Title(title) => {
                        let link = &mut self.model.edit(id).unwrap().link;
                        link.title = title;
                        if !v.busy && !link.title.is_empty() {
                            let updated = link.clone();
                            if let Some(record) =
                                self.model.history.iter_mut().find(|r| r.url == updated.url)
                            {
                                record.title = updated.title;
                            }
                        }
                        if matches!(self.panel, Action::History | Action::Search) {
                            self.pop_hits.clear();
                            InvalidateRect(self.popup, null(), 0);
                        }
                        self.dirty = true;
                    }
                    Change::End(navigation, ok) => {
                        // WebView2 can finish cancelling a previous navigation
                        // after the next document has already started loading.
                        if navigation != 0 && v.navigation != 0 && navigation != v.navigation {
                            return;
                        }
                        v.busy = false;
                        v.history();
                        if !ok && active && v.first_frame.is_some() {
                            self.present_page("navigation failed");
                        } else if active && v.first_frame.is_some() && v.poll_frame(id) {
                            self.present_page("fallback");
                        }
                        if ok {
                            self.model.visit(id);
                            if self.panel == Action::History {
                                self.pop_hits.clear();
                                self.popup_layout();
                                InvalidateRect(self.popup, null(), 0);
                            }
                            self.dirty = true;
                        }
                    }
                    Change::Icon(origin, img) => {
                        let image = std::rc::Rc::new(img);
                        if self
                            .model
                            .get(id)
                            .and_then(|t| icons::origin(&t.link.url))
                            .as_ref()
                            == Some(&origin)
                        {
                            v.icon = Some(image.clone());
                        }
                        self.site_icons.remember(origin, image);
                        self.thumbnail_changed(id);
                        if matches!(
                            self.panel,
                            Action::History | Action::Marks | Action::Search | Action::TabList
                        ) {
                            InvalidateRect(self.popup, null(), 0);
                        }
                    }
                    Change::History => v.history(),
                    Change::Audio => {
                        v.sound();
                        if v.audio {
                            v.low_memory(false);
                        }
                        if self.panel == Action::None {
                            self.refresh_toolbar();
                            return;
                        }
                    }
                    Change::Download(start) => {
                        if start {
                            v.low_memory(false);
                        }
                        v.downloads = if start {
                            v.downloads + 1
                        } else {
                            v.downloads.saturating_sub(1)
                        };
                    }
                    Change::Zoom => {
                        let _ = v.ctrl.ZoomFactor(&mut v.zoom);
                    }
                    Change::Suspended(ok) => {
                        v.pending = false;
                        v.asleep = ok;
                        if active || self.model.get(id).is_some_and(|t| t.keep) {
                            v.resume();
                        }
                    }
                    Change::New(url, bg) => {
                        if active {
                            self.model.add(&url, !bg);
                            self.sync();
                        }
                    }
                    Change::Close => self.action(Action::Close(id)),
                    Change::Crashed(all) => {
                        if all || active {
                            self.document_mode(self.active(), false);
                        }
                        if all {
                            self.views.clear();
                            self.manager = None;
                            self.discard_spare();
                            self.env = None;
                            self.building.clear();
                        } else {
                            self.views.remove(&id);
                        }
                        if active || all {
                            self.broken = true;
                            self.say("Вкладка остановлена. Нажми F5 для восстановления.");
                        }
                    }
                }
                if !active
                    && self.model.current_tab().link.url.is_empty()
                    && !self.full
                    && !self.model.look.classic
                    && self.note.is_empty()
                {
                    self.refresh_toolbar();
                    return;
                }
            }
        }
        self.redraw();
    }
    fn purge_backup(&mut self) {
        let save = self.model.save(&self.dir).and_then(|_| {
            std::fs::copy(
                self.dir.join("session.json"),
                self.dir.join("previous.json"),
            )
        });
        if save.is_err() {
            self.say("Не удалось обновить резервную копию");
        }
    }
    unsafe fn reveal(&self, t: f32) {
        let (_, _, w, h) = self.pop_rect();
        let d = self.px(18);
        let region = CreateRoundRectRgn(
            0,
            0,
            self.px(w) + 1,
            (self.px(h) as f32 * t).round() as i32 + 1,
            d,
            d,
        );
        if SetWindowRgn(self.popup, region, 1) == 0 {
            DeleteObject(region);
        }
    }
    unsafe fn tick(&mut self) {
        self.web_maintenance();
        // The scaled artwork already contains the decoded source image.
        if self.panel == Action::None && self.art_cache.get_mut().is_some() {
            self.portrait.take();
        }
        self.cloud_tick();
        self.dashboard_tick();
        for (&id, v) in &mut self.views {
            v.poll_player(id);
            if !v.asleep && !v.pending {
                let low = v.idle()
                    && v.seen.elapsed().as_secs() >= 20
                    && !self.island.playing(id)
                    && self.model.get(id).is_some_and(|tab| !tab.keep);
                v.low_memory(low);
            }
        }
        if self.dirty {
            if self.model.save(&self.dir).is_ok() {
                self.dirty = false;
            } else {
                self.say("Не удалось сохранить сессию");
            }
        }
        if !self.note.is_empty() && self.noted.elapsed().as_secs() >= 4 {
            self.note.clear();
            self.redraw();
        }
        if self.model.sleep > 0 {
            for (&id, v) in &mut self.views {
                if v.idle()
                    && !self.island.playing(id)
                    && v.seen.elapsed().as_secs() >= self.model.sleep * 60
                    && !self.model.get(id).unwrap().keep
                {
                    v.sleep(id);
                }
            }
        }
    }
    unsafe fn draw(&mut self, dc: HDC, capture: Option<&str>) {
        self.draw_frame(dc, capture, false);
    }
    unsafe fn draw_frame(&mut self, dc: HDC, capture: Option<&str>, prepare_only: bool) {
        let (w, h) = (self.px(self.w + 1), self.px(self.h + 1));
        if w < 10 || h < 10 {
            return;
        }
        let (mut base, overlay) = match self.frame.take() {
            Some((x, y, d, b, c)) if (w, h, self.scale) == (x, y, d) => (b, c),
            _ => {
                self.chrome_only.set(false);
                self.rebuild.set(true);
                (Canvas::new(dc, w, h, self.scale, Action::None), None)
            }
        };
        let animate = self.effects();
        let refresh = self.rebuild.replace(false) || capture.is_some();
        if refresh {
            base.hits.clear();
            let reuse = self.chrome_only.replace(false)
                && self.home_cached
                && self.static_home()
                && capture.is_none();
            if reuse {
                self.render_chrome(&mut base);
            } else {
                self.render(&mut base);
            }
            self.home_cached = self.static_home();
            GdipFlush(base.g, 1);
            std::mem::swap(&mut self.hits, &mut base.hits);
        }
        // Keep only the static page at rest. Hover highlights are confined
        // to the title strip and never need a second full-size surface.
        if !animate && self.hot.is_none() && capture.is_none() {
            if !prepare_only {
                BitBlt(dc, 0, 0, w, h, base.dc, 0, 0, SRCCOPY);
            }
            self.frame = Some((w, h, self.scale, base, None));
            return;
        }
        let strip = !animate && !prepare_only && capture.is_none();
        let height = if strip { h.min(self.px(44)) } else { h };
        let mut c = if strip { None } else { overlay }
            .unwrap_or_else(|| Canvas::new(dc, w, height, self.scale, Action::None));
        c.set_look(&self.model.look);
        BitBlt(c.dc, 0, 0, w, height, base.dc, 0, 0, SRCCOPY);
        if animate {
            self.animate_ink(&c);
        }
        // Hit boxes include padding for the pointer. They are never a paint primitive.
        if let Some(r) = self.hot {
            match self.hover {
                Action::Tab(id) | Action::Close(id) => {
                    let close = matches!(self.hover, Action::Close(_));
                    if self.views.get(&id).is_some_and(|v| v.audio || v.muted) {
                        let bg = if id == self.active() {
                            0xffcfcfcf
                        } else {
                            0xff292929
                        };
                        c.rect(r, 0, bg);
                        c.icon(
                            0xe711,
                            r,
                            10,
                            if close {
                                0xffff838c
                            } else if id == self.active() {
                                if self.model.look.classic {
                                    0xff232323
                                } else {
                                    WHITE
                                }
                            } else {
                                WHITE
                            },
                        );
                    } else if close {
                        c.icon(0xe711, r, 10, 0xffff838c);
                    }
                }
                Action::Exit => c.icon(0xe8bb, r, 12, 0xffff717d),
                _ => {}
            }
        }
        GdipFlush(c.g, 1);
        if let Some(path) = capture {
            c.save(path);
        } else if !prepare_only {
            BitBlt(dc, 0, 0, w, height, c.dc, 0, 0, SRCCOPY);
            if strip && height < h {
                BitBlt(dc, 0, height, w, h - height, base.dc, 0, height, SRCCOPY);
            }
        }
        self.frame = Some((w, h, self.scale, base, (!strip).then_some(c)));
    }
    unsafe fn mouse(&mut self, msg: u32, x: i32, y: i32) {
        use Action as A;
        let hit = self.hit(x, y);
        match msg {
            WM_MOUSEMOVE | WM_MOUSELEAVE => {
                if self.activation_point != Some((x, y)) || msg == WM_MOUSELEAVE {
                    self.activation_point = None;
                }
                if msg == WM_MOUSELEAVE || !matches!(hit,A::Tab(t) if self.clicked_tab==Some(t)) {
                    self.clicked_tab = None;
                }
                match hit {
                    A::Tab(id)
                        if msg == WM_MOUSEMOVE
                            && self.pressed == A::None
                            && self.activation_point.is_none()
                            && self.clicked_tab != Some(id) =>
                    {
                        self.hover_media(Some(id))
                    }
                    A::Close(_) if msg == WM_MOUSEMOVE => self.hide_preview(),
                    _ => self.hover_media(None),
                }
                if msg == WM_MOUSEMOVE && IsWindowVisible(self.hwnd) != 0 {
                    let mut t = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: self.hwnd,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut t);
                }
                // The native controls and the surrounding search pill share one calm surface.
                // Keep click/drag targets and the pointer cursor independent of visual feedback.
                let h = match hit {
                    _ if msg == WM_MOUSELEAVE => A::None,
                    A::Bar | A::Center | A::CenterSubmit | A::Engines => A::None,
                    A::Tab(id) | A::Mute(id)
                        if self.views.get(&id).is_some_and(|v| v.audio || v.muted) =>
                    {
                        A::Tab(id)
                    }
                    A::Close(_) | A::Exit => hit,
                    _ => A::None,
                };
                let found = self.hits.iter().rev().find(|p| match h {
                    A::Tab(id) => p.1 == A::Close(id) && p.0 .1 == 10,
                    _ => p.1 == h && inside(p.0, x, y),
                });
                let area = found.map(|p| p.0);
                if h != self.hover || area != self.hot {
                    self.hover = h;
                    for (a, b, w, ht) in [self.hot, area].into_iter().flatten() {
                        InvalidateRect(
                            self.hwnd,
                            &RECT {
                                left: self.px(a - 1),
                                top: self.px(b - 1),
                                right: self.px(a + w + 2),
                                bottom: self.px(b + ht + 2),
                            },
                            0,
                        );
                    }
                    self.hot = area;
                }
            }
            WM_LBUTTONDOWN => {
                self.hide_preview();
                if matches!(hit, A::Dial(_)) {
                    self.expect_navigation();
                }
                self.clicked_tab = if let A::Tab(t) = hit { Some(t) } else { None };
                self.pressed = hit;
                if matches!(hit, A::Widgets | A::WidgetMenu(_)) {
                    self.widget_point = Some((x, y));
                }
                SetCapture(self.hwnd);
                if GetFocus() == self.bar && hit != A::Bar {
                    SetFocus(self.hwnd);
                    set(self.bar, &self.model.current_tab().link.url);
                    self.refresh_toolbar();
                }
            }
            WM_LBUTTONUP => {
                let src = self.pressed;
                if let A::Tab(t) = hit {
                    self.clicked_tab = Some(t);
                }
                self.pressed = A::None;
                ReleaseCapture();
                match (src, hit) {
                    (A::Dial(i), A::Dial(j)) if i != j && i.max(j) < self.model.tiles().len() => {
                        let tile = self.model.tiles_mut().remove(i);
                        self.model.tiles_mut().insert(j, tile);
                        self.pane(A::None);
                        self.sync();
                    }
                    (A::Tab(a), A::Tab(b)) if a != b => {
                        self.model.reorder(a, b);
                        self.sync();
                    }
                    (A::Tab(t), A::Space(i)) => self.action(A::Transfer(t, i)),
                    (A::Space(i), A::Space(j)) if i != j => {
                        self.model.swap(i, j);
                        self.sync();
                    }
                    (A::Bar, A::Bar) => {
                        self.copy_displayed_address();
                        post(Event::Do(A::Bar));
                    }
                    (a, b) if a == b && a != A::None => post(Event::Do(a)),
                    _ => {
                        if hit == A::None && x > self.left() {
                            self.pane(A::None);
                        }
                    }
                }
            }
            WM_RBUTTONUP => match hit {
                A::Tab(t) | A::Close(t) => self.pane(A::TabOpts(t)),
                A::Space(i) => self.open_space_context(A::SpaceContext(i, x, y)),
                A::Spaces => self.open_space_context(A::SpaceContext(self.model.current, x, y)),
                A::Dial(i) => self.pane(A::EditDial(i)),
                A::Group(i) => self.pane(A::EditGroup(i)),
                _ => {}
            },
            WM_MBUTTONUP => {
                if let A::Tab(t) | A::Close(t) = hit {
                    self.action(A::Close(t))
                }
            }
            _ => {}
        }
    }
}
unsafe extern "system" fn proc(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    if msg == WM_COPYDATA {
        if let Some(url) = links_win::receive(lp) {
            post(Event::OpenLink(url));
            return 1;
        }
        return 0;
    }
    // Let Windows send WM_SIZE/WM_MOVE before borrowing the application state.
    if msg == WM_SYSCOMMAND {
        return DefWindowProcW(h, msg, wp, lp);
    }
    if msg == WM_DESTROY {
        PostQuitMessage(0);
        return 0;
    }
    if msg == WM_ERASEBKGND {
        return 1;
    }
    if msg == WM_NCACTIVATE {
        return DefWindowProcW(h, msg, wp, -1);
    }
    if msg == WM_NCPAINT {
        return 0;
    }
    if msg == WM_NCCALCSIZE {
        return 0;
    }
    if msg == WM_GETMINMAXINFO {
        let b = &mut *(lp as *mut MINMAXINFO);
        window::max_bounds(h, b);
        let d = GetDpiForWindow(h) as i32;
        b.ptMinTrackSize = POINT {
            x: 800 * d / 96,
            y: 555 * d / 96,
        };
        return 0;
    }
    if msg == WM_PAINT {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut ps);
        APP.with(|a| {
            if let Ok(mut app) = a.try_borrow_mut() {
                if let Some(s) = app.as_mut() {
                    s.draw(dc, None);
                }
            } else {
                // Moving a child can deliver a paint in the middle of a layout.
                PostMessageW(h, REPAINT, 0, 0);
            }
        });
        GdiFlush();
        EndPaint(h, &ps);
        run_photo();
        return 0;
    }
    if msg == WM_CTLCOLOREDIT {
        let dc = wp as HDC;
        SetBkColor(dc, 0x00212121);
        SetTextColor(dc, 0x00fcf5f3);
        SetDCBrushColor(dc, 0x00212121);
        return GetStockObject(DC_BRUSH) as isize;
    }
    let result = APP.with(|cell| -> Option<isize> {
        let Ok(mut app) = cell.try_borrow_mut() else {
            return None;
        };
        let s = app.as_mut()?;
        let (mut x, mut y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
        if msg == WM_NCHITTEST || msg == WM_MOUSEWHEEL {
            let mut p = POINT { x, y };
            ScreenToClient(h, &mut p);
            x = p.x;
            y = p.y;
        }
        let (x, y) = (s.logical(x), s.logical(y));
        match msg {
            WM_SETCURSOR if lp as u16 == HTCLIENT as u16 && wp == h as usize => {
                let mut pt = POINT::default();
                GetCursorPos(&mut pt);
                ScreenToClient(h, &mut pt);
                let cursor = match s.hit(s.logical(pt.x), s.logical(pt.y)) {
                    Action::Bar | Action::Center => IDC_IBEAM,
                    Action::None => IDC_ARROW,
                    _ => IDC_HAND,
                };
                SetCursor(LoadCursorW(null_mut(), cursor));
                return Some(1);
            }
            WM_NCHITTEST => {
                if s.full {
                    return Some(HTCLIENT as isize);
                }
                if IsZoomed(h) == 0 {
                    let edge = match (x < 5, x >= s.w - 5, y < 4, y >= s.h - 5) {
                        (true, _, true, _) => HTTOPLEFT,
                        (_, true, true, _) => HTTOPRIGHT,
                        (true, _, _, true) => HTBOTTOMLEFT,
                        (_, true, _, true) => HTBOTTOMRIGHT,
                        (true, _, _, _) => HTLEFT,
                        (_, true, _, _) => HTRIGHT,
                        (_, _, true, _) => HTTOP,
                        (_, _, _, true) => HTBOTTOM,
                        _ => 0,
                    };
                    if edge != 0 {
                        return Some(edge as isize);
                    }
                }
                if s.island.contains(x, y) {
                    return Some(HTCLIENT as isize);
                }
                if y < 40 && s.hit(x, y) == Action::None {
                    return Some(HTCAPTION as isize);
                }
                return Some(HTCLIENT as isize);
            }
            WAKE => loop {
                let Some(e) = QUEUE.with_borrow_mut(|q| q.pop_front()) else {
                    break;
                };
                s.event(e);
            },
            REPAINT => {
                s.redraw();
                if s.floating() {
                    InvalidateRect(s.popup, null(), 0);
                    if s.space_target.is_some() {
                        InvalidateRect(s.space_popup, null(), 0);
                    }
                }
            }
            WM_SIZE => {
                s.hide_preview();
                if wp as u32 == SIZE_MINIMIZED || IsIconic(h) != 0 {
                    s.minimized = true;
                } else {
                    s.layout();
                    if std::mem::take(&mut s.minimized) {
                        PostMessageW(h, RESTORE_FIELDS, 0, 0);
                    }
                }
            }
            RESTORE_FIELDS if IsIconic(h) == 0 => {
                // Repaint native children after DWM has restored their parent.
                s.layout();
                s.redraw();
                for edit in [s.bar, s.center, s.edit] {
                    if IsWindowVisible(edit) != 0 {
                        RedrawWindow(
                            edit,
                            null(),
                            null_mut(),
                            RDW_INVALIDATE | RDW_ERASE | RDW_FRAME,
                        );
                    }
                }
            }
            WM_MOVE => {
                for v in s.views.values().filter(|v| v.visible) {
                    let _ = v.ctrl.NotifyParentWindowPositionChanged();
                }
            }
            WM_DPICHANGED => {
                window::application_icons(h, (wp & 0xffff) as u32);
                s.scale = (wp & 0xffff) as f32 / 96.;
                s.refresh_font();
                let r = &*(lp as *const RECT);
                SetWindowPos(
                    h,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                s.layout();
            }
            SCENE_READY => {
                if finish_background() {
                    s.redraw();
                }
            }
            #[cfg(feature = "smoke")]
            WM_TIMER if wp == 3 => smoke::run(s),
            WM_TIMER if wp == 10 => {
                let id = s.active();
                if let Some(v) = s.views.get_mut(&id).filter(|v| v.first_frame.is_some()) {
                    if v.poll_frame(id) || SetTimer(s.hwnd, 10, v.frame_interval(), None) == 0 {
                        s.present_page("fallback");
                    }
                } else {
                    KillTimer(s.hwnd, 10);
                }
            }
            WM_TIMER if wp == 8 => s.poll_island(),
            WM_TIMER if wp == 9 => s.animate_island(),
            WM_TIMER if wp == 7 => {
                if s.effects() && IsIconic(h) == 0 && GetForegroundWindow() == h {
                    InvalidateRect(h, null(), 0);
                }
            }
            WM_TIMER if wp == 5 => s.poll_download(),
            WM_TIMER if wp == 2 => {
                if !s.revealing {
                    return Some(0);
                }
                let t = (s.anim.elapsed().as_secs_f32()
                    / [0.105, 0.06, 0.19][s.model.look.motion_speed.min(2)])
                .min(1.0);
                if s.floating() {
                    s.reveal(1.0 - 0.16 * (1. - t).powi(3));
                }
                if t >= 1. || !s.floating() {
                    s.revealing = false;
                    KillTimer(h, 2);
                }
            }
            WM_ACTIVATE if wp as u16 == 0 => {
                s.hide_preview();
                if s.floating() {
                    post(Event::Blur);
                }
            }
            WM_ACTIVATE => {
                let mut pt = POINT::default();
                if GetCursorPos(&mut pt) != 0 && ScreenToClient(h, &mut pt) != 0 {
                    s.activation_point = Some((s.logical(pt.x), s.logical(pt.y)));
                }
            }
            WM_COMMAND
                if (lp as HWND == s.bar || lp as HWND == s.center)
                    && (wp >> 16) == EN_SETFOCUS as usize =>
            {
                s.hide_preview();
                if GetKeyState(VK_LBUTTON as i32) < 0 {
                    s.expect_navigation();
                }
                s.redraw();
                if s.floating() {
                    post(Event::Blur);
                }
            }
            WM_COMMAND
                if (lp as HWND == s.bar || (lp as HWND == s.center && !s.model.look.classic))
                    && (wp >> 16) == EN_CHANGE as usize
                    && GetFocus() == lp as HWND =>
            {
                if GetWindowTextLengthW(lp as HWND) > 0 {
                    s.expect_navigation();
                }
                s.suggest()
            }
            WM_COMMAND if lp as HWND == s.center && (wp >> 16) == EN_KILLFOCUS as usize => {
                s.redraw()
            }
            WM_COMMAND if lp as HWND == s.bar && (wp >> 16) == EN_KILLFOCUS as usize => {
                if s.panel != Action::Suggestions {
                    set(s.bar, &s.model.current_tab().link.url);
                }
                s.redraw();
            }
            WM_TIMER => s.tick(),
            WM_COMMAND if lp as HWND == s.edit && (wp >> 16) == EN_CHANGE as usize => {
                s.query = text_of(s.edit);
                s.scale_menu = false;
                s.select_menu = None;
                if matches!(s.panel, Action::EditPerson(_)) {
                    if let Some(p) = &mut s.people.draft {
                        p.name = s.query.trim().to_owned();
                    }
                    InvalidateRect(s.popup, null(), 0);
                }
                if s.panel == Action::City {
                    s.dash.cancel_search();
                    s.pop_hits.clear();
                    InvalidateRect(s.popup, null(), 0);
                }
                s.scroll = 0;
                if matches!(
                    s.panel,
                    Action::Catalog
                        | Action::Settings
                        | Action::History
                        | Action::Marks
                        | Action::Search
                ) {
                    s.pop_hits.clear();
                    InvalidateRect(s.popup, null(), 0);
                } else if !s.floating() {
                    s.redraw();
                }
            }
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_MOUSEMOVE
            | WM_MOUSELEAVE => s.mouse(msg, x, y),
            WM_MOUSEWHEEL => {
                s.dismiss_space_context();
                let d = if (wp >> 16) as i16 > 0 { -1 } else { 1 };
                if s.panel == Action::Suggestions && !s.suggestions.is_empty() {
                    s.choice = s
                        .choice
                        .saturating_add_signed(d as isize)
                        .min(s.suggestions.len() - 1);
                    InvalidateRect(s.popup, null(), 0);
                } else if s.floating() {
                    s.scroll = s
                        .scroll
                        .saturating_add_signed(d as isize)
                        .min(s.popup_scroll_max());
                    s.pop_hits.clear();
                    InvalidateRect(s.popup, null(), 0);
                } else if y < 42 && s.model.wheel_tabs {
                    s.action(Action::Next(d));
                } else if down(17) {
                    s.action(Action::Zoom(-d));
                } else if x < s.left() {
                    s.action(Action::Scroll(d * 3));
                }
            }
            WM_XBUTTONUP => s.action(if wp >> 16 == 1 {
                Action::Back
            } else {
                Action::Forward
            }),
            WM_CLOSE => {
                if s.model.ask_close
                    && s.model
                        .spaces
                        .iter()
                        .flat_map(|w| &w.tabs)
                        .filter(|t| !t.link.url.is_empty())
                        .take(2)
                        .count()
                        > 1
                    && !s.confirm("Открыто несколько сайтов. Закрыть Lira?")
                {
                    return Some(0);
                }
                s.dashboard_tick();
                if s.views.values().any(|v| v.downloads > 0)
                    && !s.confirm("Ещё идут загрузки. Закрыть Lira?")
                {
                    return Some(0);
                }
                if s.model.save(&s.dir).is_err()
                    && !s.confirm("Сохранить сессию не удалось. Всё равно выйти?")
                {
                    return Some(0);
                }
                s.discard_spare();
                s.views.clear();
                DestroyWindow(h);
            }
            _ => return None,
        }
        Some(0)
    });
    result.unwrap_or_else(|| DefWindowProcW(h, msg, wp, lp))
}
fn test_folder() -> &'static str {
    static RELATIVE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    RELATIVE.get_or_init(|| {
        format!(
            "LiraBuild\\smoke-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis()
        )
    })
}
fn main() {
    let mut args = std::env::args_os().skip(1);
    let external = match args.next().as_deref().and_then(|s| s.to_str()) {
        Some(kind @ ("--open-url" | "--open-file")) => {
            let Some(arg) = args.next() else { return };
            if args.next().is_some() {
                return;
            }
            if kind == "--open-file" {
                let Some(url) = documents::open(std::path::Path::new(&arg)) else {
                    unsafe {
                        MessageBoxW(null_mut(),wide("Не удалось открыть документ. Проверь формат файла и его расположение на локальном диске.").as_ptr(),wide("Lira").as_ptr(),MB_OK|MB_ICONWARNING);
                    }
                    return;
                };
                Some(url)
            } else {
                let Some(url) = arg.to_str().and_then(links_win::parse) else {
                    return;
                };
                Some(url)
            }
        }
        _ => None,
    };
    // Limit dynamic library lookup to the application's folder, trusted
    // system directories and paths explicitly registered by components.
    unsafe {
        use windows_sys::Win32::System::LibraryLoader::{
            SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
        };
        if SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_DEFAULT_DIRS) == 0 {
            std::process::exit(1);
        }
    }
    unsafe {
        use windows::Win32::System::Com::{
            CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED,
        };
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
            return;
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut token = 0;
        let start = GdiplusStartupInput {
            GdiplusVersion: 1,
            ..Default::default()
        };
        if GdiplusStartup(&mut token, &start, null_mut()) != 0 {
            return;
        }
        let bench = std::env::args().any(|s| s == "--bench");
        let preview = bench || std::env::args().any(|s| s == "--preview");
        let dev = std::env::args().any(|s| s == "--prototype");
        let lab = cfg!(feature = "smoke")
            && std::env::current_exe()
                .ok()
                .and_then(|p| {
                    p.file_stem().map(|s| {
                        s.to_string_lossy()
                            .to_ascii_lowercase()
                            .starts_with("lira-island-")
                    })
                })
                .unwrap_or(false);
        let smoke = cfg!(feature = "smoke") && std::env::args().any(|a| a == "--smoke");
        let playback_lab = smoke
            && std::env::args().any(|a| a == "--check-playback")
            && std::env::args().any(|a| a == "--playback-lab");
        let temp_profile = if lab || playback_lab {
            String::from("LiraBuild\\island-lab-1102")
        } else {
            test_folder().to_owned()
        };
        let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join(if smoke || lab {
            temp_profile.as_str()
        } else if preview {
            "LiraBuild\\preview"
        } else if dev {
            "LiraPrototype"
        } else {
            "Lira"
        });
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let arg =
            std::env::args().find_map(|s| s.strip_prefix("--local-profile=").map(str::to_owned));
        let Some(id) = profiles::startup(&dir, arg.as_deref()) else {
            return;
        };
        let Some(people) = profiles::People::load(dir.clone(), id) else {
            return;
        };
        let class = if lab {
            "Lira.VideoLab"
        } else if smoke {
            "Lira.Smoke"
        } else if preview {
            "Lira.Preview"
        } else if dev {
            "Lira.Prototype"
        } else {
            "Lira.Desktop"
        };
        let name = wide(class);
        if !preview && !smoke {
            let prev = FindWindowW(name.as_ptr(), null());
            if !prev.is_null() {
                if let Some(url) = &external {
                    if !links_win::forward(prev, url) {
                        MessageBoxW(null_mut(),wide("Не удалось передать ссылку. Перезапустите Lira и повторите попытку.").as_ptr(),wide("Lira").as_ptr(),MB_OK|MB_ICONWARNING);
                        return;
                    }
                }
                if IsIconic(prev) != 0 {
                    ShowWindow(prev, SW_RESTORE);
                }
                SetForegroundWindow(prev);
                return;
            }
        }
        let _guard = if !preview {
            let Ok(file) = std::fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(dir.join("app.lock"))
            else {
                return;
            };
            if file.try_lock().is_err() {
                return;
            }
            Some(file)
        } else {
            None
        };
        let profile_lock = if preview {
            None
        } else {
            let Ok(lock) = profiles::lock(&people.dir()) else {
                return;
            };
            Some(lock)
        };
        let inst = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: inst,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hIcon: LoadIconW(inst, 1usize as _),
            lpszClassName: name.as_ptr(),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let popup_name = wide("LiraPicker");
        let pc = WNDCLASSW {
            lpfnWndProc: Some(popup::popup_proc),
            hCursor: LoadCursorW(null_mut(), IDC_HAND),
            lpszClassName: popup_name.as_ptr(),
            hInstance: inst,
            ..Default::default()
        };
        RegisterClassW(&pc);
        let d = GetDpiForSystem() as i32;
        let mut r = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut r as *mut RECT).cast(), 0);
        let background = std::env::args().any(|a| a == "--background-window");
        let secondary = (smoke && std::env::var_os("LIRA_SMOKE_SECONDARY").is_some())
            || (background && std::env::args().any(|a| a == "--secondary-window"));
        if secondary {
            unsafe extern "system" fn other(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> i32 {
                let mut info = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(m, &mut info) != 0 && info.dwFlags & 1 == 0 {
                    *(out as *mut RECT) = info.rcWork;
                    return 0;
                }
                1
            }
            r = RECT::default();
            EnumDisplayMonitors(
                null_mut(),
                null(),
                Some(other),
                &mut r as *mut RECT as isize,
            );
            if r.right <= r.left || r.bottom <= r.top {
                return;
            }
        }
        let width = if lab {
            1040 * d / 96
        } else if preview {
            1934
        } else {
            (1280 * d / 96).min(r.right - r.left - 32)
        };
        let height = if lab {
            620 * d / 96
        } else if preview {
            1046
        } else {
            (820 * d / 96).min(r.bottom - r.top - 30)
        };
        let hwnd = CreateWindowExW(
            if secondary && smoke {
                WS_EX_NOACTIVATE
                    | if std::env::args().any(|arg| arg == "--check-switches") {
                        WS_EX_APPWINDOW
                    } else {
                        WS_EX_TOOLWINDOW
                    }
            } else {
                0
            },
            name.as_ptr(),
            wide("Lira").as_ptr(),
            WS_POPUP
                | WS_THICKFRAME
                | WS_SYSMENU
                | WS_MAXIMIZEBOX
                | WS_MINIMIZEBOX
                | WS_CLIPCHILDREN,
            (r.left + r.right - width) / 2,
            (r.top + r.bottom - height) / 2,
            width,
            height,
            null_mut(),
            null_mut(),
            inst,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        MAIN.set(hwnd);
        let splash = if !preview && !smoke && !lab && !background {
            splash::Splash::show(hwnd, r)
        } else {
            None
        };
        window::application_icons(hwnd, GetDpiForWindow(hwnd));
        window::borderless(hwnd);
        ASYNC_SCENE.set(bench || (!preview && !smoke));
        let mut app = App::new(hwnd, people, preview);
        app.profile_lock = profile_lock;
        if smoke && std::env::args().any(|a| a == "--check-ref") {
            app.model.hide_referer = true;
        }
        app.update_title();
        if preview && std::env::args().any(|a| a == "--rail") {
            app.model.rail = true;
        }
        let opening = std::env::args().any(|a| a == "--start-page");
        app.model.prepare_startup(opening);
        if let Some(url) = external {
            if app.model.here().tabs.len() == 1 && app.model.current_tab().link.url.is_empty() {
                app.model.edit(app.active()).unwrap().link = Link::new("", &url);
            } else {
                app.model.add(&url, true);
            }
        }
        if playback_lab {
            app.model = Session::default();
        }
        if lab {
            app.model = Session::default();
            let home = app.active();
            app.model
                .add("https://www.youtube.com/watch?v=M7lc1UVf-VE", true);
            let rt = app.model.add(
                "https://rutube.ru/video/9c958575bc3374b385e813b3fa40f027/",
                false,
            );
            app.model.edit(rt).unwrap().link.title = "RUTUBE".into();
            app.model.edit(home).unwrap().link.title = "Lira".into();
        }
        app.sync();
        if preview {
            if !bench && std::env::args().any(|s| s == "--dashboard") {
                app.dash.forecast = dashboard::preview_weather();
            }
            let dc = GetDC(hwnd);
            if std::env::args().any(|a| a == "--splash-preview") {
                splash::save_preview(dc, &dir.join("splash.png").to_string_lossy());
                ReleaseDC(hwnd, dc);
                DestroyWindow(hwnd);
                return;
            }
            if std::env::args().any(|a| a == "--icons-preview") {
                for (tag, scale) in [("100", 1.), ("125", 1.25), ("150", 1.5), ("200", 2.)] {
                    let c = Canvas::new(
                        dc,
                        (544. * scale) as i32,
                        (316. * scale) as i32,
                        scale,
                        Action::None,
                    );
                    c.rect((0, 0, 544, 316), 0, 0xff14151a);
                    for i in 0..workspace_icons::COUNT {
                        let n = i as i32;
                        let (cx, cy) = (48 + 64 * (n % 8), 34 + 62 * (n / 8));
                        c.workspace_icon(i, cx, cy, WHITE);
                    }
                    c.save(&dir.join(format!("space-icons-{tag}.png")).to_string_lossy());
                }
                ReleaseDC(hwnd, dc);
                DestroyWindow(hwnd);
                return;
            }
            if std::env::args().any(|a| a == "--art-preview") {
                for (name, width, height, dpi, scale, panel) in [
                    ("narrow", 800, 555, 1., 2, None),
                    ("clock", 800, 555, 1., 2, None),
                    ("laptop", 1366, 768, 1., 0, None),
                    ("compact", 1152, 720, 1.25, 1, None),
                    ("wide", 1720, 720, 1., 0, None),
                    ("hidpi", 960, 600, 2., 2, None),
                    ("general", 1200, 900, 1., 0, Some(0)),
                    ("options", 990, 746, 1., 0, Some(3)),
                    ("animation", 990, 746, 1., 0, Some(11)),
                    ("small-options", 800, 555, 1., 0, Some(0)),
                    ("view", 990, 746, 1., 0, Some(6)),
                    ("small-view", 800, 555, 1., 2, Some(6)),
                    ("small-animation", 800, 555, 1., 0, Some(11)),
                ] {
                    app.w = width;
                    app.h = height;
                    app.scale = dpi;
                    app.model.look.portrait_scale = scale;
                    app.model.look.clock_corner = if name == "clock" { 2 } else { 0 };
                    app.panel = if panel.is_some() {
                        Action::Settings
                    } else {
                        Action::None
                    };
                    app.pref_page = panel.unwrap_or(0);
                    let mut target =
                        Canvas::new(dc, app.px(width), app.px(height), dpi, Action::None);
                    app.render(&mut target);
                    target.save(&dir.join(format!("{name}.png")).to_string_lossy());
                }
                ReleaseDC(hwnd, dc);
                DestroyWindow(hwnd);
                return;
            }
            if bench {
                let t0 = Instant::now();
                app.preview = false;
                app.model.motion = false;
                app.draw(dc, None);
                GdiFlush();
                let mut log = format!("first draw {} us\n", t0.elapsed().as_micros());
                run_photo();
                if finish_background() {
                    app.redraw();
                    app.draw(dc, None);
                    GdiFlush();
                    log += &format!("with wallpaper {} us\n", t0.elapsed().as_micros());
                }
                for p in [Action::Spaces, Action::New] {
                    let mut times = vec![];
                    for _ in 0..21 {
                        let start = Instant::now();
                        if p == Action::Spaces {
                            app.pane(p);
                        } else {
                            app.model.add("", true);
                            app.sync();
                        }
                        app.draw(dc, None);
                        GdiFlush();
                        times.push(start.elapsed().as_micros());
                        if p == Action::Spaces {
                            app.pane(Action::None);
                        } else {
                            app.model.close(app.active());
                            app.sync();
                        }
                        app.draw(dc, None);
                        GdiFlush();
                    }
                    times.sort();
                    log += &format!("{p:?}: median {} us, p95 {} us\n", times[10], times[19]);
                }
                app.preview = true;
                for p in [Action::None, Action::Spaces] {
                    app.pane(p);
                    app.draw(dc, None);
                    let mut list = vec![];
                    for i in 0..60 {
                        let now = Instant::now();
                        app.hover = Action::Dial(i % 7);
                        app.hot = app.hits.iter().find(|p| p.1 == app.hover).map(|p| p.0);
                        app.draw(dc, None);
                        list.push(now.elapsed().as_micros());
                    }
                    list.sort();
                    log += &format!("{p:?}: median {} us, p95 {} us\n", list[30], list[56]);
                }
                let _ = std::fs::write(dir.join("timing.txt"), log);
                ReleaseDC(hwnd, dc);
                DestroyWindow(hwnd);
                return;
            }
            if std::env::args().any(|a| a == "--library-preview") {
                app.model.history = library::examples();
                for (name, p) in [
                    ("downloads", Action::Downloads),
                    ("history", Action::History),
                    ("preferences", Action::Settings),
                    ("themes", Action::Settings),
                    ("home-options", Action::Settings),
                    ("motion", Action::Settings),
                    ("permissions", Action::Settings),
                    ("widgets", Action::Settings),
                    ("account", Action::Account),
                    ("workspace-edit", Action::EditSpace(0)),
                    ("workspace-context", Action::SpaceContext(0, 121, 61)),
                    ("workspaces", Action::Spaces),
                    ("profiles", Action::Profiles),
                    ("profile-create", Action::EditPerson(true)),
                    ("bookmarks", Action::Marks),
                    ("leftmenu", Action::Menu),
                    ("search-tabs", Action::Search),
                ] {
                    if p == Action::Downloads {
                        app.recent.example();
                    }
                    app.pref_page = match name {
                        "themes" => 6,
                        "home-options" => 3,
                        "motion" => 11,
                        "permissions" => 12,
                        "widgets" => 7,
                        _ => 0,
                    };
                    app.pane(p);
                    app.draw(dc, Some(&dir.join(format!("{name}.png")).to_string_lossy()));
                    if matches!(
                        p,
                        Action::History
                            | Action::Downloads
                            | Action::Menu
                            | Action::Settings
                            | Action::Profiles
                            | Action::Account
                            | Action::EditSpace(_)
                            | Action::SpaceContext(..)
                            | Action::Spaces
                            | Action::EditPerson(_)
                    ) {
                        let (_, _, w, h) = app.pop_rect();
                        let mut card = Canvas::new(dc, 2 * w, 2 * h, 2., Action::None);
                        GdipTranslateWorldTransform(card.g, -(app.rail() as f32), -86., 0);
                        app.compact(&mut card);
                        card.save(&dir.join(format!("{name}-panel.png")).to_string_lossy());
                    }
                }
                ReleaseDC(hwnd, dc);
                DestroyWindow(hwnd);
                return;
            }
            for (name, p) in [
                ("start", Action::None),
                ("spaces", Action::Spaces),
                ("tile", Action::EditDial(0)),
                ("create", Action::NewSpace),
                ("settings", Action::Settings),
                ("privacy", Action::Privacy),
                ("extensions", Action::Extensions),
                ("store", Action::Catalog),
                ("menu", Action::RightMenu),
                ("custom", Action::Customize),
            ] {
                app.pane(p);
                app.draw(dc, Some(&dir.join(format!("{name}.png")).to_string_lossy()));
            }
            ReleaseDC(hwnd, dc);
            DestroyWindow(hwnd);
            return;
        }
        let startup_motion = app.model.motion;
        APP.with_borrow_mut(|a| *a = Some(app));
        if smoke {
            if std::env::args().any(|arg| arg == "--check-sites") && !secondary {
                ShowWindow(hwnd, SW_SHOWMAXIMIZED);
                UpdateWindow(hwnd);
            }
            SetTimer(hwnd, 3, 200, None);
        } else if lab {
            ShowWindow(hwnd, SW_SHOWNORMAL);
            UpdateWindow(hwnd);
        } else if background {
            SetWindowPos(
                hwnd,
                HWND_BOTTOM,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            UpdateWindow(hwnd);
        } else {
            ShowWindow(hwnd, SW_SHOWMAXIMIZED);
            if opening {
                select_text(APP.with_borrow(|a| a.as_ref().unwrap().bar));
            }
            UpdateWindow(hwnd);
        }
        if let Some(screen) = splash {
            screen.finish(startup_motion);
        }
        SetTimer(hwnd, 1, 1000, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            if m.message == WM_KEYDOWN || m.message == WM_SYSKEYDOWN {
                let v = m.wParam as u32;
                if matches!(v, 38 | 40 | 33 | 34)
                    && !down(18)
                    && !down(17)
                    && APP.with_borrow_mut(|a| {
                        let Some(app) = a.as_mut() else {
                            return false;
                        };
                        if m.hwnd != app.edit
                            || !matches!(
                                app.panel,
                                Action::History | Action::Marks | Action::Search
                            )
                        {
                            return false;
                        }
                        app.action(Action::Scroll(match v {
                            38 => -1,
                            40 => 1,
                            33 => -6,
                            _ => 6,
                        }));
                        true
                    })
                {
                    continue;
                }
                if matches!(v, 38 | 40)
                    && !down(18)
                    && APP.with_borrow_mut(|a| {
                        let Some(app) = a.as_mut() else { return false };
                        if (m.hwnd != app.bar && m.hwnd != app.center)
                            || app.panel != Action::Suggestions
                            || app.suggestions.is_empty()
                        {
                            return false;
                        }
                        let n = app.suggestions.len();
                        app.choice = if v == 38 {
                            (app.choice + n - 1) % n
                        } else {
                            (app.choice + 1) % n
                        };
                        InvalidateRect(app.popup, null(), 0);
                        true
                    })
                {
                    continue;
                }
                if v == 13 && m.hwnd != hwnd && GetParent(m.hwnd) == hwnd {
                    let center =
                        APP.with_borrow(|a| a.as_ref().is_some_and(|s| s.center == m.hwnd));
                    post(Event::Do(if center {
                        Action::CenterSubmit
                    } else {
                        Action::Submit
                    }));
                    continue;
                }
                if let Some(a) = key_action(v) {
                    post(Event::Do(a));
                    continue;
                }
            }
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        if let Some(a) = APP.take() {
            DeleteObject(a.font);

            drop(a);
        }
        start::free_icons();
        finish_background();
        free_scene();
        GdiplusShutdown(token);
        CoUninitialize();
    }
}
