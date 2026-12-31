use super::model::allowed;
use super::{key_action, post, Action, Event};
use std::time::Instant;
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::core::{Interface, Result, BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::System::Com::IStream;
use windows_sys::Win32::Graphics::GdiPlus::{GdipDisposeImage, GdipLoadImageFromStream, GpImage};
pub type Env = ICoreWebView2Environment;
pub type Control = ICoreWebView2Controller;
pub struct Favicon {
    pub img: *mut GpImage,
    _stream: IStream,
}
impl Drop for Favicon {
    fn drop(&mut self) {
        unsafe {
            GdipDisposeImage(self.img);
        }
    }
}
impl Favicon {
    pub unsafe fn png(bytes: &[u8]) -> Option<Self> {
        if !super::icons::valid_png(bytes) {
            return None;
        }
        Self::embedded(bytes)
    }
    pub(super) unsafe fn embedded(bytes: &[u8]) -> Option<Self> {
        let raw =
            windows_sys::Win32::UI::Shell::SHCreateMemStream(bytes.as_ptr(), bytes.len() as u32);
        if raw.is_null() {
            return None;
        }
        Self::read(IStream::from_raw(raw))
    }
    pub(super) unsafe fn read(stream: IStream) -> Option<Self> {
        let mut img = std::ptr::null_mut();
        (GdipLoadImageFromStream(stream.as_raw(), &mut img) == 0).then(|| Self {
            img,
            _stream: stream,
        })
    }
}

pub unsafe fn init(dir: &str) -> Result<()> {
    let post = super::scoped_post();
    let path = super::wide(dir);
    let o = CoreWebView2EnvironmentOptions::default();
    o.set_enable_tracking_prevention(true);
    o.set_language("ru-RU".into());
    o.set_are_browser_extensions_enabled(true);
    let opts: ICoreWebView2EnvironmentOptions = o.into();
    CreateCoreWebView2EnvironmentWithOptions(
        PCWSTR::null(),
        PCWSTR(path.as_ptr()),
        &opts,
        &CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |err, env| {
            post(Event::Env(if err.is_ok() { env } else { None }));
            Ok(())
        })),
    )
}
const BACKDROP: COREWEBVIEW2_COLOR = COREWEBVIEW2_COLOR {
    A: 255,
    R: 17,
    G: 18,
    B: 21,
};
pub unsafe fn controller(
    env: &Env,
    win: windows_sys::Win32::Foundation::HWND,
    id: u64,
    gen: u64,
) -> Result<()> {
    let post = super::scoped_post();
    let done = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |err, ctrl| {
        // A spare must never occupy the default child rectangle, even
        // during the gap between the COM callback and our event queue.
        if let Some(c) = &ctrl {
            let _ = c.SetIsVisible(false);
            let _ = c.SetBounds(RECT {
                left: -9,
                top: 0,
                right: -8,
                bottom: 1,
            });
            if id != 0 && err.is_ok() && super::privacy::register_patterns(c).is_err() {
                post(Event::Notice("Не все правила блокировки доступны"));
            }
        }
        post(Event::Ready(id, gen, if err.is_ok() { ctrl } else { None }));
        Ok(())
    }));
    if let Ok(e) = env.cast::<ICoreWebView2Environment10>() {
        if let Ok(opts) = e.CreateCoreWebView2ControllerOptions() {
            if opts
                .cast::<ICoreWebView2ControllerOptions3>()
                .and_then(|o| o.SetDefaultBackgroundColor(BACKDROP))
                .is_ok()
            {
                return e.CreateCoreWebView2ControllerWithOptions(HWND(win), &opts, &done);
            }
        }
    }
    env.CreateCoreWebView2Controller(HWND(win), &done)
}
unsafe fn download_event(op: &ICoreWebView2DownloadOperation, stamp: i64, post: impl Fn(Event)) {
    let mut path = PWSTR::null();
    if op.ResultFilePath(&mut path).is_err() {
        return;
    }
    let path = take_pwstr(path);
    let Some(name) = std::path::Path::new(&path)
        .file_name()
        .and_then(|v| v.to_str())
    else {
        return;
    };
    let (mut bytes, mut total) = (0, 0);
    let _ = op.BytesReceived(&mut bytes);
    let _ = op.TotalBytesToReceive(&mut total);
    let mut state = COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
    if op.State(&mut state).is_err() {
        return;
    }
    let code = match state {
        COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED => 1,
        COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS => 0,
        _ => {
            let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
            let _ = op.InterruptReason(&mut reason);
            if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED {
                2
            } else {
                3
            }
        }
    };
    let mut entry = super::downloads::Entry::new(name, stamp, bytes, total, code);
    if code == 1 && super::downloads::unexpected_program(&path) {
        entry.warn();
        post(Event::Notice(
            "Загружен файл с признаками программы. Проверь его перед открытием.",
        ));
    }
    post(Event::File(entry));
}
fn office_scheme(uri: &str) -> bool {
    let Some((scheme, _)) = uri.split_once(':') else {
        return true;
    };
    matches!(
        scheme.trim().to_ascii_lowercase().as_str(),
        "ms-word"
            | "ms-excel"
            | "ms-powerpoint"
            | "ms-publisher"
            | "ms-access"
            | "ms-visio"
            | "ms-project"
            | "ms-office"
            | "ms-officecmd"
            | "ms-outlook"
            | "ms-onenote"
            | "onenote"
            | "onenote-cmd"
            | "ms-spd"
            | "ms-infopath"
    )
}
#[test]
fn office_handlers() {
    assert!(office_scheme("MS-Word:"));
    assert!(office_scheme("ms-excel:"));
    assert!(!office_scheme("https://example.org/"));
    assert!(!office_scheme("mailto:"));
}
fn video_page(address: &str) -> bool {
    let Ok(url) = url::Url::parse(address) else {
        return false;
    };
    let host = url.host_str().unwrap_or_default();
    if cfg!(feature = "smoke") && host == "127.0.0.1" && url.path() == "/media" {
        return true;
    }
    url.scheme() == "https"
        && (host == "youtu.be"
            || ["youtube.com", "rutube.ru"]
                .iter()
                .any(|d| host == *d || host.strip_suffix(d).is_some_and(|p| p.ends_with('.'))))
}

#[test]
fn live_player_sites() {
    assert!(video_page("https://www.youtube.com/watch?v=test"));
    assert!(video_page("https://rutube.ru/video/test"));
    assert!(!video_page("https://notyoutube.com"));
    assert!(!video_page("https://youtube.com.example.org"));
    assert!(!video_page("https://example.org/youtube.com"));
    assert!(!video_page("http://www.youtube.com"));
}
pub struct View {
    document: std::rc::Rc<std::cell::RefCell<Option<std::path::PathBuf>>>,
    pub media: super::media::Media,
    pub original_ua: String,
    pub ref_revision: std::rc::Rc<std::cell::Cell<u64>>,
    pub ref_id: std::rc::Rc<std::cell::RefCell<Option<String>>>,
    pub ctrl: Control,
    pub web: ICoreWebView2,
    pub seen: Instant,
    pub asleep: bool,
    pub pending: bool,
    pub busy: bool,
    pub navigation: u64,
    pub gen: u64,
    pub icon: Option<std::rc::Rc<Favicon>>,
    pub visible: bool,
    pub first_frame: Option<Instant>,
    paint_watch: Option<super::first_paint::Watch>,
    youtube_open: bool,
    youtube_warm: bool,
    first_shell: Option<u64>,
    paint_probe: Option<Instant>,
    committed: Option<Instant>,
    previewing: bool,
    offscreen: bool,
    playback: Option<Instant>,
    probe: Option<Instant>,
    last_bounds: Option<RECT>,
    pub audio: bool,
    low_memory: bool,
    pub muted: bool,
    pub downloads: usize,
    pub back: bool,
    pub forward: bool,
    pub zoom: f64,
}
impl Drop for View {
    fn drop(&mut self) {
        unsafe {
            let _ = self.ctrl.Close();
        }
    }
}
impl View {
    pub unsafe fn new(
        ctrl: Control,
        id: u64,
        gen: u64,
        deny: std::rc::Rc<std::cell::Cell<u8>>,
    ) -> Result<Self> {
        let post = super::scoped_post();
        let web = ctrl.CoreWebView2()?;
        ctrl.SetIsVisible(false)?;
        if let Ok(c) = ctrl.cast::<ICoreWebView2Controller2>() {
            let _ = c.SetDefaultBackgroundColor(BACKDROP);
        }
        let settings = web.Settings()?;
        let mut original_ua = String::new();
        if let Ok(opts) = settings.cast::<ICoreWebView2Settings2>() {
            let mut s = PWSTR::null();
            if opts.UserAgent(&mut s).is_ok() {
                original_ua = take_pwstr(s);
            }
        }
        settings.SetIsWebMessageEnabled(false)?;
        settings.SetAreHostObjectsAllowed(false)?;
        let mut token = 0;
        // Keep external app launches behind a real user gesture and
        // leave WebView2's own confirmation in place for explicit clicks.
        if let Ok(v18) = web.cast::<ICoreWebView2_18>() {
            v18.add_LaunchingExternalUriScheme(
                &LaunchingExternalUriSchemeEventHandler::create(Box::new(|_, args| {
                    if let Some(args) = args {
                        let mut gesture = BOOL(0);
                        let mut raw = PWSTR::null();
                        let blocked =
                            args.Uri(&mut raw).is_err() || office_scheme(&take_pwstr(raw));
                        if blocked
                            || args.IsUserInitiated(&mut gesture).is_err()
                            || !gesture.as_bool()
                        {
                            args.SetCancel(true)?;
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;
        }
        web.add_PermissionRequested(
            &PermissionRequestedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                    args.PermissionKind(&mut kind)?;
                    let kinds = [
                        COREWEBVIEW2_PERMISSION_KIND_CAMERA,
                        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE,
                        COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION,
                        COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS,
                        COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ,
                    ];
                    if kinds
                        .iter()
                        .position(|k| *k == kind)
                        .is_some_and(|i| deny.get() & (1 << i) != 0)
                    {
                        if let Ok(opts) = args.cast::<ICoreWebView2PermissionRequestedEventArgs3>()
                        {
                            opts.SetSavesInProfile(false)?;
                        }
                        args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        ctrl.add_AcceleratorKeyPressed(
            &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut key = 0;
                    let mut kind = COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;
                    args.VirtualKey(&mut key)?;
                    args.KeyEventKind(&mut kind)?;
                    if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                        || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                    {
                        if let Some(cmd) = key_action(key) {
                            args.SetHandled(true)?;
                            post(Event::Do(cmd));
                        }
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        ctrl.add_GotFocus(
            &FocusChangedEventHandler::create(Box::new(move |_, _| {
                post(Event::Blur);
                Ok(())
            })),
            &mut token,
        )?;
        let document = std::rc::Rc::new(std::cell::RefCell::new(None));
        let permitted = document.clone();
        web.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, a| {
                let mut navigation = 0;
                if let Some(a) = a {
                    let _ = a.NavigationId(&mut navigation);
                    let mut p = PWSTR::null();
                    a.Uri(&mut p)?;
                    let url = take_pwstr(p);
                    if !allowed(&url)
                        && url != "about:blank"
                        && !super::documents::matches(&permitted.borrow(), &url)
                    {
                        a.SetCancel(true)?;
                        return Ok(());
                    }
                }
                post(Event::Web(id, gen, Change::Start(navigation)));
                Ok(())
            })),
            &mut token,
        )?;
        let permitted = document.clone();
        web.add_SourceChanged(
            &SourceChangedEventHandler::create(Box::new(move |web, _| {
                if let Some(web) = web {
                    let mut p = PWSTR::null();
                    web.Source(&mut p)?;
                    let s = take_pwstr(p);
                    if allowed(&s) || super::documents::matches(&permitted.borrow(), &s) {
                        post(Event::Web(id, gen, Change::Url(s)))
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        web.add_ContainsFullScreenElementChanged(
            &ContainsFullScreenElementChangedEventHandler::create(Box::new(move |web, _| {
                if let Some(web) = web {
                    let mut state = BOOL(0);
                    web.ContainsFullScreenElement(&mut state)?;
                    post(Event::Web(id, gen, Change::Fullscreen(state.as_bool())));
                }
                Ok(())
            })),
            &mut token,
        )?;
        web.add_DocumentTitleChanged(
            &DocumentTitleChangedEventHandler::create(Box::new(move |web, _| {
                if let Some(web) = web {
                    let mut p = PWSTR::null();
                    web.DocumentTitle(&mut p)?;
                    let title = take_pwstr(p)
                        .chars()
                        .filter(|c| !c.is_control())
                        .take(256)
                        .collect();
                    post(Event::Web(id, gen, Change::Title(title)));
                }
                Ok(())
            })),
            &mut token,
        )?;
        web.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |_, a| {
                let mut ok = BOOL(0);
                let mut navigation = 0;
                if let Some(a) = a {
                    let _ = a.NavigationId(&mut navigation);
                    let _ = a.IsSuccess(&mut ok);
                    #[cfg(feature = "smoke")]
                    if !ok.as_bool() && std::env::args().any(|arg| arg == "--check-launch") {
                        let mut status = COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN;
                        let _ = a.WebErrorStatus(&mut status);
                        super::smoke::report(&format!(
                            "Navigation {navigation} ended with status {}",
                            status.0
                        ));
                    }
                }
                post(Event::Web(id, gen, Change::End(navigation, ok.as_bool())));
                Ok(())
            })),
            &mut token,
        )?;
        web.add_HistoryChanged(
            &HistoryChangedEventHandler::create(Box::new(move |_, _| {
                post(Event::Web(id, gen, Change::History));
                Ok(())
            })),
            &mut token,
        )?;
        ctrl.add_ZoomFactorChanged(
            &ZoomFactorChangedEventHandler::create(Box::new(move |_, _| {
                post(Event::Web(id, gen, Change::Zoom));
                Ok(())
            })),
            &mut token,
        )?;
        web.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(move |_, a| {
                if let Some(a) = a {
                    let mut user = BOOL(0);
                    let _ = a.IsUserInitiated(&mut user);
                    a.SetHandled(true)?;
                    let mut p = PWSTR::null();
                    a.Uri(&mut p)?;
                    let url = take_pwstr(p);
                    if user.as_bool() && allowed(&url) {
                        let bg = super::down(0x11);
                        post(Event::Web(id, gen, Change::New(url, bg)));
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        web.add_WindowCloseRequested(
            &WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                post(Event::Web(id, gen, Change::Close));
                Ok(())
            })),
            &mut token,
        )?;
        web.add_ProcessFailed(
            &ProcessFailedEventHandler::create(Box::new(move |_, a| {
                if let Some(a) = a {
                    let mut k = COREWEBVIEW2_PROCESS_FAILED_KIND_UNKNOWN_PROCESS_EXITED;
                    a.ProcessFailedKind(&mut k)?;
                    if k == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED
                        || k == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
                    {
                        post(Event::Web(
                            id,
                            gen,
                            Change::Crashed(
                                k == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
                            ),
                        ));
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        if let Ok(w8) = web.cast::<ICoreWebView2_8>() {
            let _ = w8.add_IsDocumentPlayingAudioChanged(
                &IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |_, _| {
                    post(Event::Web(id, gen, Change::Audio));
                    Ok(())
                })),
                &mut token,
            );
        }
        if let Ok(w4) = web.cast::<ICoreWebView2_4>() {
            let _ = w4.add_DownloadStarting(
                &DownloadStartingEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let op = args.DownloadOperation()?;
                        #[cfg(feature = "smoke")]
                        if std::env::args().any(|a| a == "--smoke") {
                            let mut uri = PWSTR::null();
                            op.Uri(&mut uri)?;
                            let url = take_pwstr(uri);
                            if url.starts_with("http://127.0.0.1:") && url.ends_with("/fixture.txt")
                            {
                                let dir = std::path::PathBuf::from(
                                    std::env::var_os("LOCALAPPDATA").unwrap(),
                                )
                                .join(super::test_folder());
                                let path = super::wide(&dir.join("fixture.txt").to_string_lossy());
                                args.SetResultFilePath(PCWSTR(path.as_ptr()))?;
                                args.SetHandled(true)?;
                            }
                        }
                        let mut t = 0;
                        thread_local!{static LAST:std::cell::Cell<i64>=const{std::cell::Cell::new(0)};}
                        let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_micros() as i64+11644473600000000;
                        let stamp=now.max(LAST.get()+1);
                        LAST.set(stamp);
                        download_event(&op,stamp,post);
                        let mut last=Instant::now();
                        let _=op.add_BytesReceivedChanged(&BytesReceivedChangedEventHandler::create(Box::new(move|op,_|{
                            if let Some(op)=op{
                                if last.elapsed().as_millis()>=500{
                                    last=Instant::now();
                                    download_event(&op,stamp,post);
                                }
                            }
                            Ok(())
                        })),&mut t);
                        let mut done = false;
                        op.add_StateChanged(
                            &StateChangedEventHandler::create(Box::new(move |op, _| {
                                if let Some(op) = op {
                                    let mut state = COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
                                    op.State(&mut state)?;
                                    download_event(&op,stamp,post);
                                    if state != COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS && !done {
                                        done = true;
                                        post(Event::Web(id, gen, Change::Download(false)));
                                    }
                                }
                                Ok(())
                            })),
                            &mut t,
                        )?;
                        post(Event::Web(id, gen, Change::Download(true)));
                    }
                    Ok(())
                })),
                &mut token,
            );
        }
        if let Ok(w15) = web.cast::<ICoreWebView2_15>() {
            let _ = w15.add_FaviconChanged(
                &FaviconChangedEventHandler::create(Box::new(move |w, _| {
                    if let Some(w) = w {
                        let w = w.cast::<ICoreWebView2_15>()?;
                        let mut url = PWSTR::null();
                        w.Source(&mut url)?;
                        let Some(origin) = super::icons::origin(&take_pwstr(url)) else {
                            return Ok(());
                        };
                        let _ = w.GetFavicon(
                            COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG,
                            &GetFaviconCompletedHandler::create(Box::new(move |_, s| {
                                if let Some(s) = s {
                                    if let Some(img) = Favicon::read(s) {
                                        post(Event::Web(
                                            id,
                                            gen,
                                            Change::Icon(origin.clone(), img),
                                        ));
                                    }
                                }
                                Ok(())
                            })),
                        );
                    }
                    Ok(())
                })),
                &mut token,
            );
        }
        Ok(Self {
            document,
            media: super::media::Media::new(&web),
            original_ua,
            ref_id: Default::default(),
            ref_revision: Default::default(),
            ctrl,
            web,
            seen: Instant::now(),
            asleep: false,
            pending: false,
            busy: false,
            navigation: 0,
            gen,
            visible: false,
            first_frame: None,
            paint_watch: None,
            youtube_open: false,
            youtube_warm: false,
            first_shell: None,
            paint_probe: None,
            committed: None,
            previewing: false,
            offscreen: false,
            playback: None,
            probe: None,
            last_bounds: None,
            icon: None,
            audio: false,
            low_memory: false,
            muted: false,
            downloads: 0,
            back: false,
            forward: false,
            zoom: 1.0,
        })
    }
    pub unsafe fn navigate(&self, url: &str) -> Result<()> {
        if !allowed(url) {
            let Some(local) = super::documents::resolve(url) else {
                return Err(windows::core::Error::from_hresult(
                    windows::Win32::Foundation::E_INVALIDARG,
                ));
            };
            *self.document.borrow_mut() = super::documents::path(&local);
        }
        self.web.Navigate(PCWSTR(super::wide(url).as_ptr()))
    }
    // Let Chromium render at the final size outside the client area. The
    // host presents one intact frame until the new document paints content.
    pub unsafe fn prepare_frame(&mut self, bounds: RECT) -> bool {
        if self.first_frame.is_none() {
            return false;
        }
        if self.last_bounds != Some(bounds) {
            self.last_bounds = Some(bounds);
            self.offscreen = false;
        }
        if self.park() {
            return true;
        }
        self.finish_frame();
        false
    }
    pub unsafe fn begin_open(&mut self, url: &str, id: u64, warm: bool) {
        self.youtube_open = super::first_paint::youtube(url);
        self.youtube_warm = warm;
        self.first_shell = None;
        if super::first_paint::host(url, "rutube.ru") {
            self.paint_watch = super::first_paint::Watch::start(&self.web, id, self.gen).ok();
        }
    }
    pub fn accept_early(&self, key: &str) -> bool {
        self.first_frame.is_some()
            && self.committed.is_some()
            && self.paint_watch.as_ref().is_some_and(|w| w.matches(key))
    }
    pub fn stop_paint_watch(&mut self) {
        self.paint_watch = None;
    }
    pub fn finish_frame(&mut self) {
        self.stop_paint_watch();
        self.youtube_open = false;
        self.first_frame = None;
        self.paint_probe = None;
        self.committed = None;
    }
    // The parked surface already has the final size. A change to the client
    // area would have updated last_bounds through App::layout.
    pub unsafe fn present_frame(&mut self) -> bool {
        self.finish_frame();
        if let Some(bounds) = self.last_bounds.filter(|_| self.offscreen) {
            self.show(true, bounds);
        }
        self.visible
    }
    pub fn document_changed(&mut self, committed: bool) {
        self.paint_probe = None;
        self.committed = (committed && self.first_frame.is_some()).then(Instant::now);
    }
    pub fn frame_interval(&self) -> u32 {
        match self.committed {
            None => 100,
            Some(start) if start.elapsed().as_millis() < 350 => 16,
            Some(_) => 32,
        }
    }
    pub unsafe fn poll_frame(&mut self, id: u64) -> bool {
        let Some(start) = self.first_frame else {
            return false;
        };
        // Empty pages, downloads and documents without paint timing must
        // remain usable. Never wait for every subresource or the load event.
        // A slow connection must not consume the rendering budget before
        // the document even arrives. Bound both the total and the wait
        // after commit so a redirect loop cannot keep the surface parked.
        // A YouTube handoff may itself last longer than three seconds on
        // a busy machine. Do not expose it on the normal post-commit timer.
        let elapsed = start.elapsed().as_secs();
        if self.youtube_open {
            if elapsed >= 12 {
                return true;
            }
        } else if elapsed >= 5 || self.committed.is_some_and(|t| t.elapsed().as_secs() >= 3) {
            return true;
        }
        if self.committed.is_none() || self.paint_probe.is_some() {
            return false;
        }
        let sent = Instant::now();
        let post = super::scoped_post();
        let gen = self.gen;
        let yt = self.youtube_open;
        let done = ExecuteScriptCompletedHandler::create(Box::new(move |hr, data| {
            let state = if hr.is_err() {
                PaintState::Waiting
            } else if data == "true" {
                PaintState::Ready
            } else if yt && data == r#""live""# {
                PaintState::Player
            } else if yt {
                // WebView2 can serialize large JS numbers with a fractional part.
                data.trim_matches('"')
                    .parse::<u64>()
                    .ok()
                    .filter(|n| *n != 0)
                    .map_or(PaintState::Waiting, PaintState::Shell)
            } else {
                PaintState::Waiting
            };
            post(Event::Web(id, gen, Change::Paint(sent, state)));
            Ok(())
        }));
        let query = super::wide(if self.youtube_open {
            super::first_paint::YOUTUBE_READY
        } else {
            "performance.getEntriesByName('first-contentful-paint','paint').length>0"
        });
        self.paint_probe = Some(sent);
        self.web
            .ExecuteScript(PCWSTR(query.as_ptr()), &done)
            .is_err()
    }
    pub fn painted(&mut self, sent: Instant, state: PaintState) -> bool {
        if self.paint_probe != Some(sent) || self.first_frame.is_none() {
            return false;
        }
        self.paint_probe = None;
        match state {
            PaintState::Waiting => false,
            PaintState::Ready | PaintState::Player => true,
            // A cold YouTube session may paint an initial app shell, then
            // replace the document. Repeated polls of the same shell never
            // qualify as a replacement. No page content or URL is stored.
            PaintState::Shell(origin) => {
                self.youtube_warm || *self.first_shell.get_or_insert(origin) != origin
            }
        }
    }
    // A background player and a hover card can share the same live surface.
    // Moving between them must not send a hidden/visible cycle to Chromium.
    unsafe fn park(&mut self) -> bool {
        if self.offscreen {
            return true;
        }
        if self.asleep || self.pending {
            return false;
        }
        let Some(bounds) = self.last_bounds else {
            return false;
        };
        let off = RECT {
            left: bounds.left - bounds.right - 8,
            right: -8,
            ..bounds
        };
        if self.ctrl.SetBounds(off).is_err() {
            return false;
        }
        if !self.visible && self.ctrl.SetIsVisible(true).is_err() {
            let _ = self.ctrl.SetBounds(bounds);
            return false;
        }
        self.offscreen = true;
        self.visible = false;
        self.seen = Instant::now();
        true
    }
    unsafe fn release_surface(&mut self) {
        if self.offscreen
            && self.first_frame.is_none()
            && !self.previewing
            && self.playback.is_none()
            && self.ctrl.SetIsVisible(false).is_ok()
        {
            self.offscreen = false;
            // Keep the hidden surface outside the viewport. Chromium can
            // finish compositing its last frame after SetIsVisible(false).
        }
    }
    // Keep the DOM, navigation stack and form state. Older runtimes can
    // ignore this optional hint and continue using normal tab suspension.
    pub unsafe fn low_memory(&mut self, low: bool) {
        if self.low_memory == low {
            return;
        }
        if let Ok(page) = self.web.cast::<ICoreWebView2_19>() {
            let level = if low {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
            } else {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
            };
            let _ = page.SetMemoryUsageTargetLevel(level);
        }
        self.low_memory = low;
    }
    pub unsafe fn show(&mut self, on: bool, bounds: RECT) {
        if on {
            self.low_memory(false);
        }
        if !on && self.visible && self.park() {
            self.release_surface();
            return;
        }
        if on {
            if self.asleep || self.pending {
                self.resume();
            }
            if !self.visible || self.last_bounds != Some(bounds) {
                if self.ctrl.SetBounds(bounds).is_err() {
                    return;
                }
                self.last_bounds = Some(bounds);
            }
            self.cancel_playback_check();
            self.previewing = false;
            if self.offscreen {
                self.offscreen = false;
                self.visible = true;
                self.seen = Instant::now();
            }
        }
        if self.visible != on && self.ctrl.SetIsVisible(on).is_ok() {
            self.visible = on;
            self.seen = Instant::now();
        }
    }
    pub unsafe fn preview(&mut self, on: bool) {
        if self.visible {
            return;
        }
        if on {
            self.low_memory(false);
            self.previewing = self.park();
        } else {
            self.previewing = false;
            self.release_surface();
        }
    }
    unsafe fn cancel_playback_check(&mut self) {
        self.playback = None;
        self.probe = None;
    }
    pub unsafe fn stop_tracking(&mut self) {
        self.cancel_playback_check();
        self.release_surface();
    }
    pub unsafe fn keep_playing(&mut self, id: u64, url: &str) {
        if self.playback.is_some() || !video_page(url) || !self.park() {
            return;
        }
        self.playback = Some(Instant::now());
        self.check_player(id);
    }
    pub unsafe fn poll_player(&mut self, id: u64) {
        if let Some(sent) = self.probe {
            if sent.elapsed().as_secs() >= 5 {
                self.stop_tracking();
            }
        } else if self
            .playback
            .is_some_and(|last| last.elapsed().as_secs() >= 2)
        {
            self.check_player(id);
        } else {
            self.release_surface();
        }
    }
    unsafe fn check_player(&mut self, id: u64) {
        // Read a boolean only. Never invoke play(), alter page events or
        // override a pause requested by the user or the site.
        let query=super::wide("Array.from(document.querySelectorAll('video')).some(v=>!v.paused&&!v.ended&&(v.currentSrc||v.srcObject||v.readyState>0))");
        let sent = Instant::now();
        let gen = self.gen;
        self.probe = Some(sent);
        let done = ExecuteScriptCompletedHandler::create(Box::new(move |hr, data| {
            post(Event::Playing(id, gen, sent, hr.is_ok() && data == "true"));
            Ok(())
        }));
        if self
            .web
            .ExecuteScript(PCWSTR(query.as_ptr()), &done)
            .is_err()
        {
            self.stop_tracking();
        }
    }
    pub unsafe fn player_result(&mut self, sent: Instant, playing: bool) {
        if self.probe != Some(sent) {
            return;
        }
        self.probe = None;
        if playing {
            self.playback = Some(Instant::now());
        } else {
            self.stop_tracking();
        }
    }
    #[cfg(feature = "smoke")]
    pub fn live_background(&self) -> bool {
        self.offscreen && self.playback.is_some() && self.probe.is_none()
    }
    pub unsafe fn focus(&self) {
        if !self.visible {
            return;
        }
        let _ = self
            .ctrl
            .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
    }
    pub unsafe fn resume(&mut self) {
        self.low_memory(false);
        if let Ok(v) = self.web.cast::<ICoreWebView2_3>() {
            let _ = v.Resume();
        }
        self.asleep = false;
        self.pending = false;
    }
    pub fn idle(&self) -> bool {
        !self.visible
            && !self.offscreen
            && !self.asleep
            && !self.pending
            && !self.busy
            && !self.audio
            && self.downloads == 0
    }
    pub unsafe fn sleep(&mut self, id: u64) {
        if !self.idle() {
            return;
        }
        let g = self.gen;
        if let Ok(v) = self.web.cast::<ICoreWebView2_3>() {
            self.pending = v
                .TrySuspend(&TrySuspendCompletedHandler::create(Box::new(
                    move |err, ok| {
                        post(Event::Web(id, g, Change::Suspended(ok && err.is_ok())));
                        Ok(())
                    },
                )))
                .is_ok();
        }
    }
    pub unsafe fn history(&mut self) {
        let mut b = BOOL(0);
        let _ = self.web.CanGoBack(&mut b);
        self.back = b.as_bool();
        let _ = self.web.CanGoForward(&mut b);
        self.forward = b.as_bool();
    }
    pub unsafe fn exit_document_fullscreen(&self) {
        let js =
            super::wide("if(document.fullscreenElement) document.exitFullscreen().catch(()=>{});");
        let _ = self.web.ExecuteScript(PCWSTR(js.as_ptr()), None);
    }
    pub unsafe fn sound(&mut self) {
        if let Ok(v) = self.web.cast::<ICoreWebView2_8>() {
            let mut b = BOOL(0);
            let _ = v.IsDocumentPlayingAudio(&mut b);
            self.audio = b.as_bool();
        }
    }
    pub unsafe fn command(&mut self, a: Action) {
        use Action::*;
        match a {
            Back => {
                let _ = self.web.GoBack();
            }
            Forward => {
                let _ = self.web.GoForward();
            }
            Reload => {
                if self.busy {
                    let _ = self.web.Stop();
                } else {
                    let _ = self.web.Reload();
                }
            }
            Zoom(d) => {
                let _ = self.ctrl.SetZoomFactor(if d == 0 {
                    1.0
                } else {
                    (self.zoom + d as f64 / 10.0).clamp(0.25, 4.0)
                });
            }
            Tasks => {
                if let Ok(v) = self.web.cast::<ICoreWebView2_6>() {
                    let _ = v.OpenTaskManagerWindow();
                }
            }
            Mute(_) => {
                if let Ok(v) = self.web.cast::<ICoreWebView2_8>() {
                    if v.SetIsMuted(!self.muted).is_ok() {
                        self.muted = !self.muted;
                    }
                }
            }
            Dev => {
                let _ = self.web.OpenDevToolsWindow();
            }
            _ => {}
        }
    }
}
#[derive(Clone, Copy)]
pub enum PaintState {
    Waiting,
    Ready,
    Player,
    Shell(u64),
}
pub enum Change {
    Fullscreen(bool),
    EarlyPaint(String),
    Paint(Instant, PaintState),
    Start(u64),
    Url(String),
    Title(String),
    End(u64, bool),
    History,
    New(String, bool),
    Crashed(bool),
    Suspended(bool),
    Audio,
    Download(bool),
    Icon(String, Favicon),
    Zoom,
    Close,
}
