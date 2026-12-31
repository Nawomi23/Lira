use super::*;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
thread_local! {pub(super) static COPIED:RefCell<String>=const{RefCell::new(String::new())};}
struct Test {
    splash: HWND,
    step: i32,
    ticks: u32,
    url: String,
    tab: u64,
}
thread_local! {static TEST:RefCell<Test>=const{RefCell::new(Test{step:0,ticks:0,url:String::new(),tab:0,splash:null_mut()})};}
thread_local! {static STARTED:std::cell::Cell<Option<Instant>>=const{std::cell::Cell::new(None)};}
const SITES: [(&str, &str); 3] = [
    ("YouTube", "https://www.youtube.com/"),
    ("RUTUBE", "https://rutube.ru/"),
    ("Telegram", "https://web.telegram.org/"),
];
// Only timing numbers and flags from a disposable session, never URLs,
// document text, account details or cookies.
unsafe fn site_metrics(a: &App, run: u64) {
    let Some(v) = a.views.get(&a.active()) else {
        return;
    };
    let script = wide(
        r#"(()=>{
        const n=performance.getEntriesByType('navigation')[0];
        if(!n)return [];
        const f=performance.getEntriesByName('first-contentful-paint','paint')[0];
        const h=location.hostname;
        const site = h.startsWith('consent.')?4:h.endsWith('youtube.com')?1:h.endsWith('rutube.ru')?2:h.endsWith('telegram.org')?3:0;
        const dialog=Array.from(document.querySelectorAll('ytd-consent-bump-v2-lightbox, form[action*="consent.youtube"], form[action*="consent.google"]')).some(d=>d.getClientRects().length&&d.offsetHeight>60);
        return [performance.timeOrigin,n.responseStart,n.responseEnd,f?.startTime||0,
          n.domContentLoadedEventEnd,n.loadEventEnd,n.domainLookupEnd-n.domainLookupStart,
          n.connectEnd-n.connectStart,n.requestStart,n.responseStatus||0,site,+dialog,
          +!!document.querySelector('a[href*="/video/"],a[href*="/watch?"],canvas,input[type=tel]'),
          n.transferSize].map(x=>Math.round(Number(x)||0)).join(',');
    })()"#,
    );
    let _ = v.web.ExecuteScript(
        windows::core::PCWSTR(script.as_ptr()),
        &webview2_com::ExecuteScriptCompletedHandler::create(Box::new(move |hr, data| {
            if hr.is_ok() && data.len() < 240 {
                if let Ok(values) = serde_json::from_str::<String>(&data) {
                    let numbers = format!("[{values}]");
                    if let Ok(metrics) = serde_json::from_str::<[i64; 14]>(&numbers) {
                        report(&format!(
                            "TIMING {run} {}",
                            serde_json::to_string(&metrics).unwrap()
                        ));
                        return Ok(());
                    }
                }
            }
            report(&format!(
                "NO_TIMING {run} ok={} len={}",
                hr.is_ok(),
                data.len()
            ));
            Ok(())
        })),
    );
}
pub(super) fn page_shown(reason: &str) {
    if let Some(start) = STARTED.take() {
        report(&format!("OPEN {reason} {}", start.elapsed().as_micros()));
    }
}
pub(super) fn report(msg: &str) {
    let log = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap())
        .join("LiraBuild")
        .join("smoke.log");
    if let Ok(mut f) = fs::OpenOptions::new().append(true).create(true).open(log) {
        let _ = writeln!(f, "{msg}");
    }
}
// Observations only. Never start, pause or resume the player under test.
unsafe fn sample_player(a: &App, id: u64, phase: &'static str, tick: u32) {
    let Some(v) = a.views.get(&id) else { return };
    let query = wide(
        r#"(()=>{
        const v=document.querySelector('video');
        const consent=!!document.querySelector('ytd-consent-bump-v2-lightbox,form[action*="consent.youtube"],form[action*="consent.google"]');
        const dialog=Array.from(document.querySelectorAll('[role=dialog],tp-yt-paper-dialog')).some(d=>d.getClientRects().length&&d.offsetHeight>120);
        return [document.visibilityState,consent,dialog,v?.paused,v?.readyState,Math.round((v?.currentTime||0)*100)/100,v?.getVideoPlaybackQuality()?.totalVideoFrames];
    })()"#,
    );
    let suspended = v.asleep || v.pending;
    let _ = v.web.ExecuteScript(
        windows::core::PCWSTR(query.as_ptr()),
        &webview2_com::ExecuteScriptCompletedHandler::create(Box::new(move |hr, data| {
            if hr.is_ok() && data.len() < 120 {
                report(&format!(
                    "PLAYER {phase} {tick} suspended={suspended} {data}"
                ));
            }
            Ok(())
        })),
    );
}
fn start() -> String {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", server.local_addr().unwrap());
    std::thread::spawn(move || {
        for conn in server.incoming().flatten() {
            std::thread::spawn(move || {
                let mut conn = conn;
                let _ = conn.set_read_timeout(Some(std::time::Duration::from_secs(3)));
                let mut bytes = [0u8; 4096];
                let _ = conn.read(&mut bytes);
                if bytes.starts_with(b"GET /delayed ") {
                    let body = r#"<!doctype html><title>Blank</title><body style="background:white"><script>setTimeout(()=>{document.body.style.background='#16432e';document.body.textContent='Loaded';document.title='Painted'},450)</script>"#;
                    let _=write!(conn,"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body);
                    return;
                }
                if bytes.starts_with(b"GET /fixture.txt ") {
                    let _=conn.write_all(b"HTTP/1.1 200 OK\r\nContent-Disposition: attachment; filename=\"fixture.txt\"\r\nContent-Type: text/plain\r\nContent-Length: 4\r\nConnection: close\r\n\r\nLira");
                    return;
                }
                if bytes.starts_with(b"GET /headers") || bytes.starts_with(b"GET /echo ") {
                    let headers = String::from_utf8_lossy(&bytes).to_lowercase();
                    let body = if bytes.starts_with(b"GET /echo ") {
                        format!(
                            "ua{}ref{}",
                            headers.contains("firefox/147.0") as i32,
                            headers.contains("\r\nreferer:") as i32
                        )
                    } else {
                        "<script>fetch('/echo').then(r=>r.text()).then(s=>document.title=s)</script>".to_owned()
                    };
                    let _=write!(conn,"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body);
                    return;
                }
                if bytes.starts_with(b"GET /jade ") || bytes.starts_with(b"GET /indigo ") {
                    let (name, color) = if bytes.starts_with(b"GET /jade ") {
                        ("Jade", "#146655")
                    } else {
                        ("Indigo", "#4b3686")
                    };
                    let body = format!(
                        r#"<!doctype html><title>{name}</title><body style="display:grid;place-items:center;margin:0;height:100vh;background:{color};color:white;font:36px system-ui">{name}</body>"#
                    );
                    let _=write!(conn,"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body);
                    return;
                }
                if bytes.starts_with(b"GET /media ") || bytes.starts_with(b"GET /embed ") {
                    let body = if bytes.starts_with(b"GET /embed ") {
                        r#"<title>Embedded player</title><iframe src="/media" width=800 height=480 allow="autoplay; picture-in-picture"></iframe>"#
                    } else {
                        r#"<meta charset=utf-8><title>Видео для проверки · Lira</title><video width=640 height=360 muted autoplay></video><script>
                    const c=document.createElement('canvas');c.width=640;c.height=360;
                    const g=c.getContext('2d');const v=document.querySelector('video');
                    v.srcObject=c.captureStream(12); v.muted=true;v.play();
                    if(window===top)document.addEventListener('visibilitychange',()=>{if(document.hidden)v.pause();});
                    setInterval(()=>{let n=Date.now()/1000;
                    let grad=g.createLinearGradient(0,0,640,360);grad.addColorStop(0,'#1c2049');grad.addColorStop(1,'#753790');g.fillStyle=grad;g.fillRect(0,0,640,360);
                    g.fillStyle='#DCC9FF';g.beginPath();g.arc(320+180*Math.sin(n),180,70,0,7);g.fill();g.fillStyle='white';g.font='bold 34px sans-serif';g.fillText('Lira',30,318);},70);
                    </script>"#
                    };
                    let _=write!(conn,"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body);
                    return;
                }
                let body = r#"<!doctype html><meta charset=utf-8><title>Local page</title><article><p style="font-size:20px">WebView2</p></article><script>window.addEventListener('load',()=>{if(location.pathname==='/sample') location.href='/fixture.txt';if(getComputedStyle(document.querySelector('p')).lineHeight==='35px') document.title='Local style applied';});</script><img src="https://ads.lira.invalid/pixel.gif">"#;
                let _=write!(conn,"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body);
            });
        }
    });
    url
}
unsafe fn footprint(a: &App, stage: &str) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Environment8;
    use windows::core::Interface;
    use windows_sys::Win32::System::{ProcessStatus::*, Threading::*};
    let mut ids = vec![std::process::id()];
    if let Some(p) = a
        .env
        .as_ref()
        .and_then(|e| e.cast::<ICoreWebView2Environment8>().ok())
        .and_then(|e| e.GetProcessInfos().ok())
    {
        let mut count = 0;
        let _ = p.Count(&mut count);
        for n in 0..count {
            let mut id = 0;
            if let Ok(item) = p.GetValueAtIndex(n) {
                if item.ProcessId(&mut id).is_ok() && id > 0 && !ids.contains(&(id as u32)) {
                    ids.push(id as u32);
                }
            }
        }
    }
    let (mut measured, mut private) = (0, 0usize);
    for &pid in &ids {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            continue;
        }
        let mut b = PROCESS_MEMORY_COUNTERS_EX::default();
        b.cb = std::mem::size_of_val(&b) as u32;
        if K32GetProcessMemoryInfo(h, (&mut b as *mut PROCESS_MEMORY_COUNTERS_EX).cast(), b.cb) != 0
        {
            private += b.PrivateUsage;
            measured += 1;
        }
        CloseHandle(h);
    }
    report(&format!(
        "MEM {stage} - {measured}/{} processes, {} WebViews, private commit {:.2} MiB",
        ids.len(),
        a.views.len(),
        private as f64 / 1048576.0
    ));
}
unsafe fn workspace_artwork(a: &App) -> bool {
    let dc = GetDC(a.hwnd);
    let ok = (|| {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let size = (32. * scale) as i32;
            let mut canvas = Canvas::new(dc, size, size, scale, Action::None);
            let mut rendered = std::collections::HashSet::new();
            for icon in 0..workspace_icons::COUNT {
                canvas.rect((0, 0, 32, 32), 0, 0xff101010);
                canvas.workspace_icon(icon, 16, 16, WHITE);
                let Some((pixels, stride)) = canvas.raster() else {
                    return false;
                };
                let mut count = 0;
                for (y, row) in pixels.chunks_exact(stride).enumerate() {
                    for (x, p) in row.as_chunks::<4>().0.iter().enumerate() {
                        if p[0] > 28 {
                            count += 1;
                            if x < 3 || y < 3 || x + 3 >= size as usize || y + 3 >= size as usize {
                                return false;
                            }
                        }
                    }
                }
                if count < 45 || !rendered.insert(pixels.to_vec()) {
                    report(&format!("FAIL workspace icon {icon} scale {scale}"));
                    return false;
                }
            }
        }
        true
    })();
    ReleaseDC(a.hwnd, dc);
    ok
}
unsafe fn preferences_fit(a: &mut App) -> bool {
    let old = (a.w, a.h, a.panel, a.pref_page, a.model.rail);
    let dc = GetDC(a.hwnd);
    let ok = (|| {
        a.panel = Action::Settings;
        for (width, height) in [(800, 555), (1024, 620), (1920, 1040)] {
            a.w = width;
            a.h = height;
            let mut c = Canvas::new(dc, a.px(1100), a.px(870), a.scale, Action::None);
            for rail in [true, false] {
                a.model.rail = rail;
                let (x, y, w, h) = a.pop_rect();
                if x < 0 || y < 0 || x + w > width || y + h > height {
                    return false;
                }
                for page in 0..settings::PAGE_COUNT {
                    a.pref_page = page;
                    c.hits.clear();
                    a.compact(&mut c);
                    if page == 16 && width == 1920 && rail {
                        if let Some(dir) = std::env::var_os("LIRA_PREVIEWS") {
                            c.save(
                                &PathBuf::from(dir)
                                    .join("media-settings.png")
                                    .to_string_lossy(),
                            );
                        }
                    }
                    if !settings::NAV
                        .into_iter()
                        .all(|i| c.hits.iter().any(|e| e.1 == Action::Prefs(i)))
                    {
                        return false;
                    }
                    if c.hits.len() < settings::NAV.len() + 1
                        || (page != 10 && c.hits.len() == settings::NAV.len() + 1)
                    {
                        return false;
                    }
                    for (i, hit) in c.hits.iter().enumerate() {
                        let (l, t, ww, hh) = hit.0;
                        if l < a.rail()
                            || t < 86
                            || l + ww > a.rail() + w
                            || t + hh > 86 + h
                            || ww <= 0
                            || hh <= 0
                        {
                            report(&format!("FAIL bounds page {page} {hit:?} inside {w} {h}"));
                            return false;
                        }
                        for item in &c.hits[..i] {
                            let (x, y, w, h) = item.0;
                            if x < l + ww && y < t + hh && x + w > l && y + h > t {
                                report(&format!("FAIL overlap page {page} {hit:?} {item:?}"));
                                return false;
                            }
                        }
                    }
                }
            }
        }
        true
    })();
    ReleaseDC(a.hwnd, dc);
    (a.w, a.h, a.panel, a.pref_page, a.model.rail) = old;
    ok
}
// Compare actual rendered pixels, including transparent corners of the search pill.
// Captures use a disposable profile and a memory DC; no desktop or user input is involved.
unsafe fn hover_regression(a: &mut App) -> bool {
    use Action as A;
    let (width, height, scale) = (a.w, a.h, a.scale);
    let dc = GetDC(a.hwnd);
    let ok = (|| {
        for dpi in [1.0, 1.25, 2.0] {
            a.w = 960;
            a.h = 620;
            a.scale = dpi;
            let (w, h) = (a.px(a.w + 1), a.px(a.h + 1));
            let out = Canvas::new(dc, w, h, dpi, A::None);
            a.redraw();
            a.draw(out.dc, None);
            let mut bitmap = BITMAP::default();
            if GetObjectW(
                GetCurrentObject(out.dc, OBJ_BITMAP as u32),
                size_of::<BITMAP>() as i32,
                (&mut bitmap as *mut BITMAP).cast(),
            ) == 0
                || bitmap.bmBits.is_null()
                || bitmap.bmWidthBytes != 4 * w
                || bitmap.bmHeight != h
            {
                return false;
            }
            let pixels = || {
                GdiFlush();
                std::slice::from_raw_parts(bitmap.bmBits as *const u8, (w * h * 4) as usize)
                    .to_vec()
            };
            let original = pixels();
            for key in [
                A::Engines,
                A::Center,
                A::CenterSubmit,
                A::Profiles,
                A::Dial(0),
                A::AddDial,
                A::Prefs(0),
                A::Notes,
                A::Marks,
                A::Spaces,
                A::New,
                A::Tab(a.active()),
                A::Extensions,
                A::RightMenu,
                A::Home,
                A::Reload,
            ] {
                let Some(&((x, y, ww, hh), _, _)) = a.hits.iter().find(|e| e.1 == key) else {
                    return false;
                };
                let (mx, my) = (x + ww / 2, y + hh / 2);
                if a.hit(mx, my) != key {
                    report(&format!("FAIL hit {key:?}"));
                    return false;
                }
                a.mouse(WM_MOUSEMOVE, mx, my);
                if a.hot.is_some() || a.rebuild.get() {
                    report(&format!("FAIL hover {key:?}"));
                    return false;
                }
                a.draw(out.dc, None);
                if pixels() != original {
                    report(&format!("FAIL hover paint {key:?}"));
                    return false;
                }
            }
            let (x, y, _, _) = a.search_rect();
            for dx in [1, 11, 23, 44, 55, 61] {
                for dy in [1, 26, 50] {
                    a.mouse(WM_MOUSEMOVE, x + dx, y + dy);
                    if a.hot.is_some() || a.rebuild.get() {
                        return false;
                    }
                }
            }
            for key in [A::Close(a.active()), A::Exit] {
                let Some(&((x, y, ww, hh), _, _)) = a.hits.iter().find(|e| e.1 == key) else {
                    return false;
                };
                a.mouse(WM_MOUSEMOVE, x + ww / 2, y + hh / 2);
                a.draw(out.dc, None);
                let changed = pixels()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(original.as_chunks::<4>().0.iter())
                    .filter(|(p, q)| p != q)
                    .count();
                if changed == 0 || changed > (a.px(15) * a.px(15)) as usize {
                    return false;
                }
                a.mouse(WM_MOUSELEAVE, 0, 0);
                a.draw(out.dc, None);
                if pixels() != original {
                    return false;
                }
            }
        }
        true
    })();
    ReleaseDC(a.hwnd, dc);
    (a.w, a.h, a.scale) = (width, height, scale);
    a.hot = None;
    a.hover = A::None;
    a.redraw();
    ok
}
// Observe the update regions that Windows would pass to BeginPaint. The
// previous image test alone cannot detect an unnecessary full-window blit.
unsafe fn damage_regression(a: &mut App) -> bool {
    use Action as A;
    let old = a.model.clone();
    // Hidden windows do not accumulate Win32 update regions. Keep this
    // disposable test window behind the desktop apps without activating it.
    SetWindowPos(
        a.hwnd,
        HWND_BOTTOM,
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );
    let dc = GetDC(a.hwnd);
    let ok = (|| {
        a.model.look.art_rail = true;
        a.model.clock = false;
        a.model.motion = true;
        a.model.look.hair = false;
        a.model.look.blink = false;
        a.model.look.meteors = false;
        a.sync();
        let start = a.model.current;
        let other = (start + 1) % a.model.spaces.len();
        let mut out = Canvas::new(dc, a.px(a.w + 1), a.px(a.h + 1), a.scale, A::None);
        a.draw(out.dc, None);
        let mut full = 0;
        let mut overlaps = 0;
        let mut count = 0;
        let rgn = CreateRectRgn(0, 0, 0, 0);
        if rgn.is_null() {
            return false;
        }
        InvalidateRect(a.hwnd, null(), 0);
        GetUpdateRgn(a.hwnd, rgn, 0);
        let mut bad = if PtInRegion(rgn, a.px(a.w - 5), a.px(a.h - 5)) == 0 {
            1
        } else {
            0
        };
        for _ in 0..3 {
            for action in [
                A::New,
                A::New,
                A::Next(-1),
                A::Close(0),
                A::Close(0),
                A::Space(other),
                A::Space(start),
                A::Marks,
                A::DownloadsRail,
                A::History,
                A::Search,
                A::Prefs(6),
                A::Prefs(0),
                A::PrefsBack,
                A::Hide,
                A::Spaces,
                A::Spaces,
            ] {
                ValidateRect(a.hwnd, null());
                a.action(action);
                count += 1;
                // Lower right corner is outside the rail, toolbar and all
                // panels involved in this sequence.
                GetUpdateRgn(a.hwnd, rgn, 0);
                if PtInRegion(rgn, a.px(a.w - 5), a.px(a.h - 5)) != 0 {
                    full += 1;
                    if count <= 17 {
                        report(&format!("damage reaches bottom right on {action:?}"));
                    }
                }
                if a.floating() {
                    let (x, y, w, h) = a.pop_rect();
                    if x < a.rail()
                        || x + w > a.w
                        || y + h > a.h
                        || (matches!(a.panel, A::Marks | A::History | A::Search) && y < 84)
                    {
                        overlaps += 1;
                    }
                }
                if (GetWindowLongW(a.popup, GWL_STYLE) as u32 & WS_VISIBLE != 0) != a.floating() {
                    bad += 1;
                }
                a.draw(out.dc, None);
                let mut reference = Canvas::new(dc, a.px(a.w + 1), a.px(a.h + 1), a.scale, A::None);
                a.render(&mut reference);
                GdipFlush(reference.g, 1);
                GdiFlush();
                if out.raster().unwrap().0 != reference.raster().unwrap().0
                    || a.hits != reference.hits
                {
                    bad += 1;
                    if count <= 17 {
                        report(&format!("inconsistent frame for {action:?}"));
                    }
                }
            }
        }
        DeleteObject(rgn);
        report(&format!("Native damage test: {count} transitions, {full} unrelated repaints, {overlaps} panel overlaps, {bad} inconsistent frames"));
        full == 0 && overlaps == 0 && bad == 0
    })();
    ReleaseDC(a.hwnd, dc);
    ShowWindow(a.hwnd, SW_HIDE);
    a.pane(A::None);
    a.model = old;
    a.sync();
    ok
}

unsafe fn loading_surface_regression(a: &mut App) -> bool {
    let (id, full, broken) = (a.active(), a.full, a.broken);
    let original = a.model.current_tab().link.clone();
    a.model.edit(id).unwrap().link = Link::new("", "https://example.org/");
    let dc = GetDC(a.hwnd);
    let mut out = Canvas::new(dc, a.px(a.w + 1), a.px(a.h + 1), a.scale, Action::None);
    ReleaseDC(a.hwnd, dc);
    let ok = [false, true].into_iter().all(|fullscreen| {
        a.full = fullscreen;
        [false, true].into_iter().all(|error| {
            a.broken = error;
            a.render(&mut out);
            let Some((pixels, stride)) = out.raster() else {
                return false;
            };
            let x = a.px(a.w / 2 - 200) as usize * 4;
            let y = a.px(a.h / 2 - 30) as usize;
            let width = a.px(400) as usize * 4;
            let background = &pixels[y * stride + x..y * stride + x + 3];
            let has_text = pixels
                .chunks_exact(stride)
                .skip(y)
                .take(a.px(60) as usize)
                .any(|row| {
                    row[x..x + width]
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|p| &p[..3] != background)
                });
            has_text == error
        })
    });
    a.model.edit(id).unwrap().link = original;
    a.full = full;
    a.broken = broken;
    ok
}

unsafe fn transition_regression(a: &mut App) -> bool {
    use Action as A;
    let old = a.model.clone();
    let dc = GetDC(a.hwnd);
    let ok = (|| {
        a.model.look.art_rail = true;
        a.model.clock = false;
        a.model.motion = false;
        a.sync();
        let mut out = Canvas::new(dc, a.px(a.w + 1), a.px(a.h + 1), a.scale, A::None);
        let mut image = |a: &mut App| {
            a.draw(out.dc, None);
            let start = a.px(85) as usize;
            let (pixels, stride) = out.raster().unwrap();
            pixels[start * stride..].to_vec()
        };
        let original = image(a);
        for action in [
            A::New,
            A::New,
            A::Marks,
            A::Downloads,
            A::Marks,
            A::DownloadsRail,
            A::Prefs(6),
            A::Prefs(0),
            A::PrefsBack,
            A::Prefs(8),
            A::Profiles,
            A::Account,
            A::Profiles,
            A::Hide,
            A::Spaces,
        ] {
            a.action(action);
            if action == A::PrefsBack
                && (a.pref_page != 6
                    || a.panel != A::Settings
                    || a.scale_menu
                    || a.select_menu.is_some())
            {
                return false;
            }
            let back = image(a);
            let offset = a.px(44) as usize * 4;
            let stride = a.px(a.w + 1) as usize * 4;
            if original
                .chunks_exact(stride)
                .zip(back.chunks_exact(stride))
                .any(|(l, r)| l[offset..] != r[offset..])
            {
                report(&format!("FAIL background changed for {action:?}"));
                return false;
            }
            if a.rail() != 42 || a.left() != 42 {
                return false;
            }
            if a.floating() {
                let (_, _, w, h) = a.pop_rect();
                let mut pop = Canvas::new(dc, a.px(w), a.px(h), a.scale, A::None);
                GdipTranslateWorldTransform(pop.g, -42., -86., 0);
                a.compact(&mut pop);
                if action == A::Spaces {
                    for i in 0..a.model.spaces.len() {
                        if !pop.hits.iter().any(|e| e.1 == A::EditSpace(i)) {
                            return false;
                        }
                    }
                }
            }
        }
        let current = a.active();
        let color = a.model.spaces[1].color;
        a.pane(A::Spaces);
        let parent = a.pop_rect();
        // The native damage test hides the host. Check each child's own
        // visibility flag independently of the host, as in that test.
        let shown = |h| GetWindowLongW(h, GWL_STYLE) as u32 & WS_VISIBLE != 0;
        for i in [1, 0, 2] {
            a.action(A::SpaceContext(i, 126, 101));
            if a.panel != A::Spaces
                || a.space_target != Some(i)
                || a.pop_rect() != parent
                || a.active() != current
                || !shown(a.space_popup)
                || !shown(a.popup)
            {
                report("FAIL workspace list or child hidden after right click");
                return false;
            }
            let mut list = Canvas::new(dc, a.px(parent.2), a.px(parent.3), a.scale, A::None);
            a.compact(&mut list);
            if !list.hits.iter().any(|e| e.1 == A::Space(i)) {
                return false;
            }
        }
        a.action(A::Escape);
        if a.space_target.is_some()
            || a.panel != A::Spaces
            || shown(a.space_popup)
            || !shown(a.popup)
            || a.pop_rect() != parent
        {
            return false;
        }
        a.action(A::Escape);
        if a.panel != A::None {
            return false;
        }
        report("PASS nested workspace menu preserves list, selection and two-stage Escape");
        for (x, y) in [(12, 34), (a.w - 1, a.h - 1)] {
            a.action(A::SpaceContext(1, x, y));
            let (left, top, w, h) = a.pop_rect();
            if left < 0 || top < 0 || left + w > a.w || top + h > a.h || (w, h) != (174, 141) {
                return false;
            }
            let mut menu = Canvas::new(dc, a.px(w), a.px(h), a.scale, A::None);
            a.compact(&mut menu);
            if !menu
                .hits
                .iter()
                .map(|e| e.1)
                .eq([A::EditSpace(1), A::DelSpace(1), A::CopyLinks(1)])
            {
                return false;
            }
        }
        a.action(A::EditSpace(1));
        let (_, _, w, h) = a.pop_rect();
        let mut editor = Canvas::new(dc, a.px(w), a.px(h), a.scale, A::None);
        a.compact(&mut editor);
        for k in 0..workspace_icons::COUNT {
            if !editor.hits.iter().any(|e| e.1 == A::PickIcon(k)) {
                return false;
            }
        }
        report("PASS workspace context at both edges and single 40-icon grid");
        a.action(A::PickIcon(12));
        set(a.edit, "Переименовано");
        a.action(A::SaveSpace);
        let s = &a.model.spaces[1];
        if s.title != "Переименовано" || s.icon != 12 || s.color != color || a.active() != current
        {
            return false;
        }
        let sample = Canvas::new(dc, 360, 240, 1., A::None);
        sample.rect((0, 0, 360, 240), 0, 0xff8844aa);
        sample.rect((60, 10, 72, 160), 8, 0xffaabbcc);
        let file = a.dir.join("avatar-fixture.png");
        sample.save(file.to_str().unwrap());
        let Some(png) = start::thumbnail(a.hwnd, file.to_str().unwrap(), &a.dir) else {
            return false;
        };
        a.action(A::EditPerson(false));
        a.people.picture(Some(png));
        a.action(A::SavePerson);
        if a.people.me.photo.is_empty() || !a.people.me.has_picture() {
            return false;
        }
        a.action(A::EditPerson(false));
        a.action(A::PhotoReset);
        a.action(A::SavePerson);
        a.people.me.photo.is_empty()
    })();
    a.pane(A::None);
    a.model = old;
    a.sync();
    ReleaseDC(a.hwnd, dc);
    ok
}
unsafe fn point_at_tab(a: &mut App, tab: u64) -> bool {
    let dc = GetDC(a.hwnd);
    a.draw(dc, None);
    ReleaseDC(a.hwnd, dc);
    let Some(&((x, y, _, h), _, _)) = a.hits.iter().find(|e| e.1 == Action::Tab(tab)) else {
        return false;
    };
    a.mouse(WM_MOUSEMOVE, x + 10, y + h / 2);
    true
}

// Read the browser's own backing canvas and its client DC. Child WebViews
// have separate compositor surfaces, so check their bounds/visibility too.
unsafe fn check_presented(a: &App) -> bool {
    let Some((_, _, _, base, _)) = &a.frame else {
        return false;
    };
    let home = a.model.current_tab().link.url.is_empty();
    let id = a.active();
    if text_of(a.bar) != a.model.current_tab().link.url
        || GetUpdateRect(a.bar, null_mut(), 0) != 0
        || (home && GetUpdateRect(a.center, null_mut(), 0) != 0)
    {
        report("FAIL address field is stale or still waiting for paint");
        return false;
    }
    if a.views.iter().any(|(&k, v)| v.visible != (k == id)) {
        return false;
    }
    if !home {
        let Some(v) = a.views.get(&id) else {
            return false;
        };
        let mut r = windows::Win32::Foundation::RECT::default();
        let mut visible = windows::core::BOOL::default();
        if v.ctrl.IsVisible(&mut visible).is_err()
            || !visible.as_bool()
            || v.ctrl.Bounds(&mut r).is_err()
            || r.left != a.px(a.left())
            || r.top != a.px(84)
            || (r.right - a.px(a.w)).abs() > 1
            || (r.bottom - a.px(a.h)).abs() > 1
        {
            return false;
        }
    }
    let dc = GetDC(a.hwnd);
    if dc.is_null() {
        return false;
    }
    let same = |x: i32, y: i32| {
        let (x, y) = (a.px(x), a.px(y));
        let pixel = GetPixel(dc, x, y);
        pixel != u32::MAX && pixel == GetPixel(base.dc, x, y)
    };
    let ok = same(104, 14)
        && same(197, 70)
        && (!home
            || [
                (90, 160),
                (175, 250),
                (240, a.h - 125),
                (a.w - 125, a.h - 175),
                (a.w / 2, 120),
            ]
            .iter()
            .all(|&(x, y)| same(x, y)));
    ReleaseDC(a.hwnd, dc);
    ok
}

unsafe fn check_header(a: &App) -> bool {
    let Some((_, _, _, base, _)) = &a.frame else {
        return false;
    };
    let dc = GetDC(a.hwnd);
    if dc.is_null() {
        return false;
    }
    let same = (4..242).step_by(5).all(|x| {
        (4..36).step_by(4).all(|y| {
            let (x, y) = (a.px(x), a.px(y));
            let p = GetPixel(dc, x, y);
            p != u32::MAX && p == GetPixel(base.dc, x, y)
        })
    });
    ReleaseDC(a.hwnd, dc);
    same
}
fn sample_document(ext: &str) -> String {
    let html = "<html><head><title>LiraDocument</title></head><body>LiraDocument</body></html>";
    match ext {
        ".mht"|".mhtml"=>format!("From: <Saved by Lira>\r\nSubject: LiraDocument\r\nMIME-Version: 1.0\r\nContent-Type: multipart/related; type=\"text/html\"; boundary=\"LiraBoundary\"\r\n\r\n--LiraBoundary\r\nContent-Type: text/html; charset=utf-8\r\nContent-Transfer-Encoding: 8bit\r\nContent-Location: https://example.invalid/test.html\r\n\r\n{html}\r\n--LiraBoundary--\r\n"),
        ".svg"=>r#"<svg xmlns="http://www.w3.org/2000/svg" width="300" height="120"><title>LiraDocument</title><text x="20" y="60">LiraDocument</text></svg>"#.into(),
        ".pdf"=>{
            let mut pdf=String::from("%PDF-1.4\n");
            let mut xref=String::from("xref\n0 6\n0000000000 65535 f \n");
            let stream="BT /F1 22 Tf 30 180 Td (LiraDocument) Tj ET\n";
            for (i,obj) in ["<< /Type /Catalog /Pages 2 0 R >>","<< /Type /Pages /Count 1 /Kids [3 0 R] >>","<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>","<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",&format!("<< /Length {} >>\nstream\n{stream}endstream",stream.len())].iter().enumerate(){
                xref+=&format!("{:010} 00000 n \n",pdf.len());
                pdf+=&format!("{} 0 obj\n{obj}\nendobj\n",i+1);
            }
            format!("{pdf}{xref}trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",pdf.len())
        }
        _=>html.into()
    }
}
const DOC_EXT: [&str; 7] = [".htm", ".html", ".shtml", ".svg", ".mht", ".mhtml", ".pdf"];
// Observe public video pages only in the disposable, muted test profile.
unsafe fn host_video(a: &mut App, s: &mut Test) {
    let yt = std::env::args().any(|a| a == "--host-youtube");
    let site = if yt { "YouTube" } else { "RUTUBE" };
    let end = |note: &str| {
        report(&format!("HOST {site} {note}"));
        KillTimer(a.hwnd, 3);
        PostMessageW(a.hwnd, WM_CLOSE, 0, 0);
    };
    let Some(m) = window::monitor(a.hwnd).filter(|m| m.dwFlags & 1 == 0) else {
        end("FAIL secondary monitor");
        return;
    };
    if s.step == 200 {
        if s.ticks == 1 {
            let r = m.rcWork;
            SetWindowPos(
                a.hwnd,
                HWND_TOP,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            a.layout();
            a.redraw();
            report(&format!("HOST {site} home"));
        }
        if s.ticks < 35 {
            return;
        }
        footprint(a, "home");
        a.go(if yt && std::env::args().any(|a| a == "--host-long") {
            "https://www.youtube.com/watch?v=aqz-KE-bpKQ"
        } else if yt {
            "https://www.youtube.com/watch?v=M7lc1UVf-VE"
        } else {
            "https://rutube.ru/video/9c958575bc3374b385e813b3fa40f027/"
        });
        a.sync();
        report(&format!("HOST {site} loading"));
        s.step = 201;
        s.ticks = 0;
        return;
    }
    let id = a.active();
    let Some(v) = a.views.get(&id) else { return };
    if !v.muted {
        end("FAIL unmuted");
        return;
    }
    if s.ticks.is_multiple_of(5) {
        let js = wide(
            r#"(()=>{const videos=Array.from(document.querySelectorAll('video')).sort((a,b)=>b.clientWidth-a.clientWidth);const v=videos[0];return {site:location.hostname,nav:performance.timeOrigin,stage:document.readyState,states:videos.slice(0,3).map(u=>[u.paused,u.duration,u.currentTime,u.clientWidth]),dialog:!!document.querySelector('[role=dialog]:not([hidden])'),ready:v?.readyState,time:v?.currentTime,paused:v?.paused,fs:!!document.fullscreenElement,view:[innerWidth,innerHeight],video:v&&[v.clientWidth,v.clientHeight],buttons:!document.fullscreenElement&&Array.from(document.querySelectorAll('button,[role=button]')).map(x=>[x.title,x.getAttribute('aria-label'),x.className].join(' ')).filter(s=>/fullscreen|во весь экран|полноэкран|full-screen|на весь экран/i.test(s)).slice(0,3).map(s=>s.slice(0,120)),blocked:!!document.querySelector('form[action*="consent.youtube"],#captcha,iframe[src*="recaptcha"]')}})()"#,
        );
        let _ = v.web.ExecuteScript(
            windows::core::PCWSTR(js.as_ptr()),
            &webview2_com::ExecuteScriptCompletedHandler::create(Box::new(move |hr, data| {
                if hr.is_ok() && data.len() < 900 {
                    report(&format!("HOST {site} {data}"));
                }
                Ok(())
            })),
        );
    }
    match s.step {
        201 => {
            if a.document_full == Some((id, false)) {
                s.step = 202;
                s.ticks = 0;
                report(&format!("HOST {site} fullscreen"));
                return;
            }
            if s.ticks > 200 {
                end("FAIL fullscreen timeout");
                return;
            }
            if s.ticks % 10 != 3 || !v.visible || (yt && s.ticks < 55) {
                return;
            }
            let js = r#"(()=>{const v=Array.from(document.querySelectorAll('video')).sort((a,b)=>b.clientWidth-a.clientWidth)[0];if(!v||document.fullscreenElement||document.querySelector('#captcha,iframe[src*="recaptcha"]'))return;
            // The clean test profile can receive YouTube's first-visit cookie prompt.
            if(location.origin==='https://www.youtube.com'){
                const reject=Array.from(document.querySelectorAll('button')).find(b=>b.getClientRects().length&&/^(Отклонить все|Reject all)$/i.test(b.innerText.trim()));
                if(reject){reject.click();return}
            }
            if(v.paused){v.muted=true;v.play().catch(()=>{});return}
            if(v.currentTime<0.25||v.readyState<2||document.readyState==='loading')return;
            const btn=Array.from(document.querySelectorAll('button,[role=button]')).find(x=>x.getBoundingClientRect().width>0&&/fullscreen|во весь экран|полноэкран|full-screen|на весь экран/i.test([x.title,x.getAttribute('aria-label'),x.className].join(' ')));
            if(btn)btn.click();})()"#;
            let args = wide(&serde_json::json!({"expression":js,"userGesture":true}).to_string());
            let _ = v.web.CallDevToolsProtocolMethod(
                windows::core::w!("Runtime.evaluate"),
                windows::core::PCWSTR(args.as_ptr()),
                None,
            );
        }
        202 => {
            if s.ticks < 6 {
                return;
            }
            let mut r = RECT::default();
            GetWindowRect(a.hwnd, &mut r);
            let screen = m.rcMonitor;
            let mut b = windows::Win32::Foundation::RECT::default();
            let _ = v.ctrl.Bounds(&mut b);
            if !a.full
                || !v.visible
                || IsWindowVisible(a.bar) != 0
                || IsWindowVisible(a.center) != 0
                || r.left != screen.left
                || r.top != screen.top
                || r.right != screen.right
                || r.bottom != screen.bottom
                || b.top != 0
                || b.left != 0
                || b.right != screen.right - screen.left
                || b.bottom != screen.bottom - screen.top
            {
                end("FAIL bounds");
                return;
            }
            if s.ticks == 20 || s.ticks == 40 {
                let bottom = WindowFromPoint(POINT {
                    x: screen.left + (screen.right - screen.left) / 2,
                    y: screen.bottom - 3,
                });
                let clear = GetAncestor(bottom, GA_ROOT) == a.hwnd;
                report(&format!(
                    "HOST {site} {}x{} bottom={clear}",
                    b.right, b.bottom
                ));
                footprint(a, "fullscreen");
            }
            if s.ticks >= 52 {
                a.action(Action::Escape);
                s.step = 203;
                s.ticks = 0;
            }
        }
        203 => {
            if s.ticks < 9 {
                return;
            }
            if a.full || a.document_full.is_some() || IsWindowVisible(a.bar) == 0 {
                end("FAIL restore");
                return;
            }
            end("bounds + restore DONE");
        }
        _ => {}
    }
}
pub unsafe fn run(a: &mut App) {
    TEST.with_borrow_mut(|s|{
  let id=a.active();let link=a.model.current_tab().link.clone();
  let idle=a.views.get(&id).is_some_and(|v|!v.busy && v.first_frame.is_none());
  s.ticks+=1;
  if s.ticks>140 && s.step!=201{
   report(&format!("FAIL step {} (busy {}, flag {}, views {}, title {:?}, ext {}, blocks {}, note {})",s.step,!idle,a.broken,a.views.len(),link.title,a.extensions.len(),a.counter.get(),a.note));
   KillTimer(a.hwnd,3);PostMessageW(a.hwnd,WM_CLOSE,0,0);return
  }
  match s.step{
   0=>{
    report("Session initialized");
    if std::env::args().any(|arg|arg=="--check-host-video"){s.step=200;s.ticks=0;return}
    if std::env::args().any(|arg|arg=="--check-window"){
        ShowWindow(a.hwnd,SW_SHOW);
        set(a.center,"Lira test");s.step=190;s.ticks=0;return
    }
    if std::env::args().any(|arg|arg=="--check-resources"){
        SetWindowPos(a.hwnd, HWND_BOTTOM,0,0,0,0,SWP_NOMOVE|SWP_NOSIZE|SWP_NOACTIVATE|SWP_SHOWWINDOW);
        UpdateWindow(a.hwnd);
        report(&format!("RES client={}x{} dpi={}",a.w,a.h,a.scale));
        s.tab=0;s.step=180;s.ticks=0;return
    }
    if std::env::args().any(|arg|arg=="--check-documents"){
       ShowWindow(a.hwnd,SW_SHOWNOACTIVATE);
       s.tab=0;s.step=118;s.ticks=0;return
    }
    if std::env::args().any(|arg|arg=="--check-links"){
        s.url=format!("{}jade#external",start());
        s.tab=id;
        if links_win::forward(a.hwnd,"file:///invalid") || !links_win::forward(a.hwnd,&s.url){
           report("FAIL protocol forwarding");PostMessageW(a.hwnd,WM_CLOSE,0,0);return
        }
        s.step=117;s.ticks=0;return
    }
    if std::env::args().any(|arg|arg=="--check-sites"){
        for (i,(name,url)) in SITES.iter().enumerate(){a.model.tiles_mut()[i]=Link::new(name,url);}
        a.redraw();
        s.tab=0;s.step=114;s.ticks=0;return
    }
    if std::env::args().any(|arg|arg=="--check-launch"||arg=="--check-speed"){
        if std::env::var_os("LIRA_SMOKE_SECONDARY").is_none(){report("FAIL second monitor required");PostMessageW(a.hwnd,WM_CLOSE,0,0);return}
        SetWindowPos(a.hwnd,HWND_TOP,0,0,0,0,SWP_NOMOVE|SWP_NOSIZE|SWP_NOACTIVATE|SWP_SHOWWINDOW);
        s.url=start();
        s.tab=0;s.step=if std::env::args().any(|arg|arg=="--check-speed"){112}else{110};s.ticks=0;return
    }
    if std::env::args().any(|arg|arg=="--check-profiles"){
        s.url=start();
        a.action(Action::ArtAccent(2));a.action(Action::PortraitSize(2));
        a.model.engine=2;a.model.strict=true;a.model.look.notes.push("private".into());
        a.go(&format!("{}jade",s.url));a.sync();s.tab=id;s.step=100;s.ticks=0;return
    }
    if std::env::args().any(|arg|arg=="--check-switches") {
        if std::env::var_os("LIRA_SMOKE_SECONDARY").is_none(){report("FAIL second monitor required");PostMessageW(a.hwnd,WM_CLOSE,0,0);return}
        s.tab=id;s.url=start();
        SetWindowPos(a.hwnd,HWND_TOP,0,0,0,0,SWP_NOMOVE|SWP_NOSIZE|SWP_NOACTIVATE|SWP_SHOWWINDOW);
        a.model.add(&format!("{}jade",s.url),true);
        a.sync();s.step=95;s.ticks=0;return
    }
    if std::env::args().any(|a|a=="--check-playback"){
        a.go("https://www.youtube.com/watch?v=M7lc1UVf-VE");a.sync();s.tab=id;s.step=90;s.ticks=0;return
    }
    if std::env::args().any(|a|a=="--check-ref"||a=="--check-video"){
      s.url=start();a.action(Action::SelectOption(6,2));a.go(&format!("{}headers",s.url));a.sync();s.step=58;s.ticks=0;return
    }
    let Some(win)=splash::test_start(a.hwnd) else {
        report("FAIL splash visibility, input or instant dismissal");KillTimer(a.hwnd,3);PostMessageW(a.hwnd,WM_CLOSE,0,0);return
    };
    s.splash=win;s.step = -1;s.ticks=0;return
   },
   -1=>{
    if IsWindow(s.splash)!=0 {
        if s.ticks>10{report("FAIL splash timeout");KillTimer(a.hwnd,3);PostMessageW(a.hwnd,WM_CLOSE,0,0);}
        return
    }
    report("PASS non-activating splash, click-through, instant dismissal and timed fade");
    if !workspace_artwork(a){report("FAIL workspace icon raster bounds");KillTimer(a.hwnd,3);PostMessageW(a.hwnd,WM_CLOSE,0,0);return}
    report("PASS 40 distinct workspace icons at 100%, 125%, 150% and 200% without clipping");
    let spaces=serde_json::to_value(&a.model.spaces).unwrap();
    let dc=GetDC(a.hwnd);a.draw(dc,None);ReleaseDC(a.hwnd,dc);
    if !a.portrait.get().is_some_and(|p|p.is_some())||![Action::CenterSubmit,Action::Engines,Action::Notes,Action::Dial(3),Action::AddDial,Action::Prefs(0)].iter().all(|act|a.hits.iter().any(|e|e.1==*act)){report("FAIL art homepage");return}
    if !damage_regression(a){report("FAIL native update regions and panel placement");KillTimer(a.hwnd,3);PostMessageW(a.hwnd,WM_CLOSE,0,0);return}
    report("PASS native update regions, panel bounds, full-frame and hit-test parity");
    if !loading_surface_regression(a){report("FAIL loading surface or missing error text");KillTimer(a.hwnd,3);PostMessageW(a.hwnd,WM_CLOSE,0,0);return}
    report("PASS plain loading surface and visible error text in windowed and fullscreen modes");
    if !transition_regression(a){report("FAIL panel transitions, workspace editor or avatar");KillTimer(a.hwnd,3);PostMessageW(a.hwnd,WM_CLOSE,0,0);return}
    report("PASS home pixels after two new tabs, settings Back and repeated panel swaps, rail bounds, edit pencils, inactive workspace rename, avatar crop/save/remove");
    if !hover_regression(a){report("FAIL hover pixel regression");return}
    report("PASS hover pixels identical on 16 home and toolbar targets at 100%, 125%, 200%, only glyph changes on close, leave restores frame");
    a.action(Action::Prefs(6));a.action(Action::ArtAccent(2));a.action(Action::ScaleMenu);
    if !a.scale_menu||!preferences_fit(a){report("FAIL portrait dropdown geometry");return}
    a.action(Action::PortraitSize(2));if a.scale_menu{return}
    a.query="масштаб".into();
    if a.settings_results().first()!=Some(&6)||a.model.look.art_color()!=0xffc7a6ff||a.model.look.portrait_scale!=2{return}
    a.action(Action::ArtReset);a.action(Action::Hide);
    if !preferences_fit(a){report("FAIL art geometry");return}
    a.action(Action::Notes);set(a.edit,"Проверка");a.action(Action::AddNote);if a.model.look.notes.len()!=1{return}a.action(Action::RemoveNote(0));a.action(Action::Hide);
    a.action(Action::AddDial);set(a.edit,"https://example.org");a.action(Action::SaveSpace);
    if a.model.launchers.len()!=5||serde_json::to_value(&a.model.spaces).unwrap()!=spaces{report("FAIL art state");return}
    a.action(Action::Engines);a.action(Action::Engine(1));
    if a.model.engine!=1||a.panel!=Action::None{report("FAIL engine menu");return}
    a.action(Action::Engine(0));
    for (k,v) in [(0,2),(1,2),(2,3),(3,2),(4,1),(5,2)]{
        a.action(Action::Prefs(if k<4{3}else{11}));a.action(Action::SelectMenu(k));
        let dc=GetDC(a.hwnd);let mut c=Canvas::new(dc,1000,800,1.,Action::None);a.compact(&mut c);ReleaseDC(a.hwnd,dc);
        if !c.hits.iter().any(|e|e.1==Action::SelectOption(k,v)){report("FAIL dropdown choice");return}
        a.action(Action::SelectOption(k,v));
    }
    if a.model.look.timezone!=2||a.model.look.wind!=2||a.model.look.clock_corner!=3||a.model.look.search_size!=2||a.model.engine!=2{return}
    a.action(Action::Deny(2));if a.deny.get()!=4{return}a.action(Action::Deny(2));
    a.action(Action::Hair);a.action(Action::Meteors);a.action(Action::Blink);a.action(Action::Hide);
    if !a.effects(){report("FAIL effects");return}
    let dc=GetDC(a.hwnd);a.draw(dc,None);a.draw(dc,None);ReleaseDC(a.hwnd,dc);
    a.action(Action::ResetSection(3));a.action(Action::ResetSection(11));
    if a.effects()||a.model.look.search_size!=0||a.model.engine!=0{return}
    report("PASS home and animation menus, timezone, search size, clock corner, request policy state, effects render, section reset");
    a.action(Action::Classic(true));
    report("PASS portrait, controls, 17 settings pages, filter, scale, accent, notes, independent shortcuts and intact spaces");
    let dc=GetDC(a.hwnd);a.draw(dc,None);ReleaseDC(a.hwnd,dc);footprint(a,"start");s.url=start();s.tab=id;
    let (x,y,w,_)=a.search_rect();
    let mut before=RECT::default();GetWindowRect(a.center,&mut before);
    for &(x,y) in &[(228,48),(267,52),(a.w-182,69),(x+34,y+10),(x+w/2,y+21),(x+w-10,y+28)]{
      a.mouse(WM_MOUSEMOVE,x,y);
      if a.hot.is_some()||a.rebuild.get(){report("FAIL input hover");return}
    }
    let mut after=RECT::default();GetWindowRect(a.center,&mut after);
    if before.left!=after.left||before.top!=after.top||after.bottom<=after.top{return}
    report("PASS hover without re-paint, field bounds unchanged");
    for kind in [ICON_SMALL,ICON_BIG] {
        if SendMessageW(a.hwnd,WM_GETICON,kind as usize,0)==0 {report("FAIL shell icon");return}
    }
    report("PASS both taskbar and Alt+Tab icons assigned");
    let (w,h)=(a.w,a.h);
    if a.panel!=Action::None||!a.model.current_tab().link.url.is_empty(){report("FAIL startup");return}
    let before=a.search_rect();
    a.model.history=library::examples();
    for i in 0..70{a.model.history.push(Link::new(&format!("Older {i}"),&format!("https://example.com/{i}")));}
    for side in [Action::Menu,Action::RightMenu]{
        a.action(side);
        let menu=a.pop_rect();
        a.action(Action::History);
        let panel=a.pop_rect();
        if a.left()!=0||before!=a.search_rect()||!a.floating()||panel.1!=menu.1||panel.1+panel.3>h||panel.0+panel.2>w{
            report("FAIL anchored history");return
        }
        a.query="microsoft".into();
        if a.rows()!=[4]{report("FAIL history search");return}
        a.query.clear();
        a.action(Action::Scroll(500));
        let dc=GetDC(a.hwnd);
        let mut c=Canvas::new(dc,a.px(w),a.px(h),a.scale,Action::None);
        a.compact(&mut c);
        ReleaseDC(a.hwnd,dc);
        if !c.hits.iter().any(|e|e.1==Action::Open(a.model.history.len()-1)){report("FAIL history end");return}
        a.action(Action::Hide);
    }
    a.model.history.clear();
    for _ in 0..52{let temp=a.model.add("https://example.org/",false);a.model.close(temp);}
    a.pane(Action::TabList);
    if a.popup_scroll_max()!=41{report("FAIL closed tab scroll");return}
    a.model.closed.clear();a.pane(Action::None);
    report("PASS startup, history on both menu anchors, search, last history row and 50 closed tabs");
    if !preferences_fit(a) {report("FAIL settings geometry");return}
    report(&format!("PASS all {} preferences pages, no clipped or overlapping controls at 3 window sizes with sidebar on and off",settings::PAGE_COUNT));
    let dc=GetDC(a.hwnd);
    for compact in [false,true]{
        a.model.look.compact=compact;
        let mut c=Canvas::new(dc,950,240,1.0,Action::None);
        a.show_weather(&mut c,0,0,370);
        a.show_report(&mut c,388,0,370);
        if c.hits.len()!=2 || !c.hits.iter().all(|e|matches!(e.1,Action::WidgetMenu(_)) && e.0.1+e.0.3<=36) {
            report("FAIL passive widgets");return
        }
    }
    a.model.look.compact=false;
    ReleaseDC(a.hwnd,dc);
    report("PASS standard and compact weather and privacy widgets have no click zones outside ellipses");
    a.action(Action::Profiles);a.action(Action::EditPerson(true));
    set(a.edit,"Проверка");a.action(Action::PersonColor(4));a.action(Action::SavePerson);
    if a.people.others.len()!=1||a.people.others[0].name!="Проверка"||a.people.others[0].color!=4{report("FAIL create profile");return}
    a.action(Action::EditPerson(false));set(a.edit,"Основной тест");a.action(Action::SavePerson);
    if a.people.me.name!="Основной тест"{report("FAIL rename profile");return}
    a.action(Action::Hide);
    report("PASS profile creation, selection of avatar color and rename in disposable profile");
    for a1 in [Action::Theme(3),Action::Accent(2),Action::TintTab,Action::ShowSearch,Action::RailItem(3),Action::TabWidth(1),Action::SwapWidgets,Action::Period(1),Action::Columns(4)] {a.action(a1);}
    if a.model.look.palette().resolve(BAR)!=0xff203b38||a.model.look.hidden!=8||!a.model.look.reverse||a.model.look.days()!=7||a.model.look.tab_size()!=132||!a.model.look.hide_search||a.model.look.columns!=4 ||GetWindowLongW(a.center,GWL_STYLE) as u32 & WS_VISIBLE!=0 {report("FAIL appearance actions");return}
    a.model.look=Default::default();a.model.look.classic=true;a.sync();
    report("PASS live theme, sidebar, tab size, search visibility, columns, order and report period");
    a.model.history=library::examples();a.model.history.truncate(2);
    a.pane(Action::History);
    if a.pop_rect().3!=244||a.library_limit()!=0{report("FAIL short history");return}
    a.query="rust".into();
    if a.pop_rect().3!=244||a.rows()!=[1]{report("FAIL filtered history");return}
    a.model.history.clear();a.pane(Action::None);
    report("PASS compact two-row history and stable search geometry");
    let dc=GetDC(a.hwnd);
    for (url,expected) in [
        (SHOP,false),
        ("https://chromewebstore.google.com/detail/dark-reader/eimadpbcbfnmbkopoojfekhnkhdbieeh?hl=ru",true),
        ("https://example.org/detail/dark-reader/eimadpbcbfnmbkopoojfekhnkhdbieeh",false),
        ("",false),
    ]{
        a.model.edit(id).unwrap().link.url=url.into();
        a.layout();a.redraw();a.draw(dc,None);
        let button=a.hits.iter().any(|(r,k,_)|*k==Action::StoreInstall&&r.1>=84&&r.1+r.3<=130&&r.0+r.2<=a.w);
        if button!=expected {report("FAIL native install control");return}
    }
    ReleaseDC(a.hwnd,dc);
    report("PASS native install button geometry and visibility for simulated store listing URLs");
    let tile=|i|a.hits.iter().find(|p|p.1==Action::Dial(i)).unwrap().0;
    let ((x,y,_,_),(u,v,_,_))=(tile(0),tile(1));
    let first=a.model.dial[0].url.clone();
    a.mouse(WM_LBUTTONDOWN,x+10,y+10);a.mouse(WM_LBUTTONUP,u+10,v+10);
    if a.model.dial[1].url!=first{return}
    a.mouse(WM_RBUTTONUP,u+10,v+10);
    if a.panel!=Action::EditDial(1)||a.left()!=0{return}
    set(a.edit,"Переименовано");a.action(Action::SaveSpace);
    if a.model.dial[1].title!="Переименовано"||a.model.dial[1].url!=first{return}
    report("PASS reorder and rename speed dial without changing URL");
    a.action(Action::NewGroup);set(a.edit,"Группа");a.action(Action::SaveSpace);
    if a.model.group!=3||!a.model.dial.is_empty(){return}
    a.action(Action::AddDial);set(a.edit,"https://example.org");a.action(Action::SaveSpace);a.action(Action::Group(0));a.action(Action::Group(3));
    if a.model.dial.len()!=1||a.model.dial[0].url!="https://example.org/"{return}
    a.action(Action::Group(0));a.action(Action::Widgets);a.action(Action::ShowWeather);a.action(Action::ShowReport);
    if a.model.weather||a.model.privacy_card{return}
    a.action(Action::ShowWeather);a.action(Action::ShowReport);a.action(Action::Hide);
    report("PASS add and switch groups, save links, toggle both widgets");
    set(a.bar,"habr");a.suggest();if a.suggestions.len()<2||a.panel!=Action::Suggestions||a.suggestions[1].1!="https://habr.com/"{return}
    a.action(Action::Hide);set(a.bar,"");report("PASS local suggestions from speed dial");
    for p in [Action::RightMenu,Action::Extensions,Action::Catalog]{
      a.pane(p);let (x,y,w,h)=a.pop_rect();if x+w<a.w-20||y<80||y+h>a.h||a.left()!=0{return}
    }
    report("PASS three right popups anchored to toolbar without shifting content");
    a.pane(Action::Customize);a.action(Action::ShowTiles);a.action(Action::ShowBrand);a.action(Action::TileSize);
    if a.model.show_tiles||a.model.show_brand||!a.model.compact_tiles{return}
    let path=a.dir.join("fixture.png");let dc=GetDC(a.hwnd);let test=Canvas::new(dc,120,105,1.0,Action::None);
    test.rect((0,0,120,105),0,0xff119977);test.save(&path.to_string_lossy());drop(test);
    if !start::photo_usable(&path.to_string_lossy()){report("FAIL image fixture");return}
    ASYNC_SCENE.set(true);
    a.model.photo=path.to_string_lossy().to_string();a.action(Action::Background(3));a.draw(dc,None);
    run_photo();
    if !finish_background(){report("FAIL background task");return}
    ASYNC_SCENE.set(false);
    a.redraw();a.draw(dc,None);
    let sample=GetPixel(a.frame.as_ref().unwrap().3.dc, a.px(62),a.px(127));
    if a.model.photo.is_empty() || (sample&255).abs_diff(17)>3 || ((sample>>8)&255).abs_diff(153)>3 {report("FAIL background");return}
    ReleaseDC(a.hwnd,dc);a.model.save(&a.dir).unwrap();let restored=Session::load(&a.dir);
    if restored.background!=3||restored.show_brand||restored.show_tiles||restored.photo!=a.model.photo{return}
    a.action(Action::ResetLook);if a.model.background!=0||!a.model.show_brand||!a.model.show_tiles{return}
    report("PASS custom wallpaper rendered, settings persisted and reset");
    a.action(Action::Spaces);if a.pop_rect()!=(59,36,250,207){return}
    a.action(Action::NewSpace);if a.pop_rect()!=(59,36,250,426){return}
    a.action(Action::PickIcon(24));
    if a.selection!=24||!a.floating(){return}
    report("PASS workspace popup geometry 250x207 and inline editor 250x426");
    set(a.edit,"Проверка");a.action(Action::PickIcon(8));a.action(Action::SaveSpace);
    if a.model.here().title!="Проверка"||a.model.here().icon!=8||a.model.here().color!=0{return}
    a.action(Action::Space(0));report("PASS create custom workspace");
    a.action(Action::WithTab);set(a.edit,"С вкладкой");a.action(Action::SaveSpace);if a.model.here().title!="С вкладкой"||a.active()!=id{return}
    a.action(Action::Transfer(id,0));a.action(Action::Space(0));if a.active()!=id{return}
    report("PASS new workspace with current tab and transfer back");
    a.action(Action::Spaces);if !a.floating()||a.left()!=0{return}
    a.action(Action::Hide);a.action(Action::Center);set(a.center,&s.url);
    PostMessageW(a.center,WM_KEYDOWN,13,0);
    s.step=1;s.ticks=0;return
   },
   1=>{
    if !idle||link.title!="Local page"||a.counter.get()==0{return}
    report("PASS center edit + Enter, WebView2, local HTML, title, ad filter");
    let isolated=a.views[&id].web.Settings().is_ok_and(|settings|{
        let mut messages=windows::core::BOOL(1);
        let mut objects=windows::core::BOOL(1);
        settings.IsWebMessageEnabled(&mut messages).is_ok() && !messages.as_bool()
        && settings.AreHostObjectsAllowed(&mut objects).is_ok() && !objects.as_bool()
    });
    if !isolated{report("FAIL WebView host isolation");KillTimer(a.hwnd,3);PostMessageW(a.hwnd,WM_CLOSE,0,0);return}
    report("PASS live WebView host objects and page-to-host messages disabled");
    let mut client=RECT::default();GetClientRect(a.hwnd,&mut client);
    let mut content=windows::Win32::Foundation::RECT::default();
    let _=a.views[&id].ctrl.Bounds(&mut content);
    if content.bottom!=client.bottom||content.top!=a.px(84){report("FAIL browser floor");return}
    a.action(Action::Downloads);if a.panel!=Action::Downloads||!a.floating()||a.active()!=id||!a.recent.entries.is_empty(){report("FAIL empty recent downloads");return}
    a.action(Action::Escape);
    if a.panel!=Action::None||a.active()!=id{return}
    report("PASS WebView reaches client bottom, empty downloads and Escape stay on current site");
    if !a.model.history.iter().any(|l|l.url==s.url&&l.visited.is_some()){report("FAIL history time");return}
    let mut before=RECT::default();GetWindowRect(a.hwnd,&mut before);
    let m=window::monitor(a.hwnd).unwrap();
    let mut bounds=MINMAXINFO::default();window::max_bounds(a.hwnd,&mut bounds);
    if bounds.ptMaxSize.x!=m.rcWork.right-m.rcWork.left || bounds.ptMaxSize.y!=m.rcWork.bottom-m.rcWork.top {report("FAIL maximize bounds");return}
    for exit in [Action::Escape,Action::Full]{
      a.action(Action::Full);
      let mut rect=RECT::default();GetWindowRect(a.hwnd,&mut rect);
      let mut page=windows::Win32::Foundation::RECT::default();
      let _=a.views[&id].ctrl.Bounds(&mut page);
      if !a.full || rect.left!=m.rcMonitor.left||rect.top!=m.rcMonitor.top||rect.bottom!=m.rcMonitor.bottom||rect.right!=m.rcMonitor.right
          ||page.left!=0||page.top!=0||page.bottom!=rect.bottom-rect.top||page.right!=rect.right-rect.left||GetWindowLongW(a.hwnd,GWL_STYLE) as u32 & WS_THICKFRAME!=0{
          report(&format!("FAIL monitor or browser bounds {}x{} at {},{} page {},{} {},{}",rect.right-rect.left,rect.bottom-rect.top,rect.left,rect.top,page.left,page.top,page.right,page.bottom));return
      }
      a.action(exit);GetWindowRect(a.hwnd,&mut rect);
      if a.full||rect.left!=before.left||rect.right!=before.right||rect.top!=before.top||rect.bottom!=before.bottom{
        report(&format!("FAIL previous window bounds {},{} {},{} expected {},{} {},{}",rect.left,rect.top,rect.right,rect.bottom,before.left,before.top,before.right,before.bottom));return
      }
    }
    report("PASS visit time, work area, two borderless F11 cycles, WebView covers monitor, Esc and F11 restore original bounds");
    a.action(Action::Mark);point_at_tab(a,id);s.step=80;s.ticks=0;return
   },
   80=>{
    if a.island.phase<10 || a.thumbs.get(id,&link.url).is_none(){return}
    if a.island.source.is_some(){report("FAIL false video controls");return}
    a.island_save("ordinary-page");
    a.action(Action::New);point_at_tab(a,s.tab);s.step=81;s.ticks=0;return
   },
   81=>{
    if a.island.phase<10{return}
    if a.active()==s.tab||a.island.source.is_some()||a.thumbs.get(s.tab,&s.url).is_none(){report("FAIL normal tab hover");return}
    a.island_save("ordinary-background");point_at_tab(a,id);s.step=82;s.ticks=0;return
   },
   82=>{
    if a.island.phase<10{return}
    if a.thumbs.get(id,"").is_none(){report("FAIL missing home thumb");return}
    a.island_save("home-thumb");
    a.hide_preview();a.action(Action::SleepSpace(0));s.step=83;s.ticks=0;return
   },
   83=>{
    if !a.views.get(&s.tab).is_some_and(|v|v.asleep){return}
    if a.panel==Action::Spaces {a.action(Action::Hide);}
    point_at_tab(a,s.tab);s.step=84;s.ticks=0;return
   },
   84=>{
    if a.island.phase<10{return}
    if !a.views[&s.tab].asleep || a.thumbs.get(s.tab,&s.url).is_none() || a.active()==s.tab{report("FAIL hover woke sleeping page");return}
    a.action(Action::Escape);
    if a.island.open{return}
    report("PASS thumbnails for ordinary, background, home and sleeping tabs without wake or activation");
    s.step=2;s.ticks=0;return
   },
   2=>{
    if !a.views.get(&s.tab).is_some_and(|v|v.asleep){return}
    a.action(Action::Tab(s.tab));if a.views[&s.tab].asleep{return}
    report("PASS background sleep, resume, bookmarks");
    a.action(Action::Transfer(s.tab,2));a.action(Action::Space(2));if a.active()!=s.tab{return}
    a.action(Action::Close(s.tab));a.action(Action::Undo);
   },
   3=>{
    if !idle||a.active()!=s.tab||a.model.marks.is_empty()||a.model.history.is_empty(){return}
    report("PASS change space, transfer, reopen, history");
    a.action(Action::Extensions);
    let ext=a.dir.join("local-test");fs::create_dir_all(&ext).unwrap();
    fs::write(ext.join("manifest.json"),r#"{"manifest_version":3,"name":"Lira local fixture","version":"1.0","content_scripts":[{"matches":["http://127.0.0.1/*"],"js":["local.js"]}]}"#).unwrap();
    fs::write(ext.join("local.js"),"document.title='Local extension ran';").unwrap();
    if let Some(p)=a.profile(){if privacy::add(&p,&ext.to_string_lossy()).is_err(){report("ERROR AddExtension");return}}
   },
   4=>{
    if !a.extensions.iter().any(|e|e.enabled&&e.title=="Lira local fixture"){return}
    a.action(Action::Reload);
   },
   5=>{
    if link.title!="Local extension ran"||!idle{return}
    report("PASS MV3 installed, listed and executed on a local page");
    a.action(Action::Extensions);let pos=a.extensions.iter().position(|e|e.title=="Lira local fixture").unwrap();a.action(Action::ToggleExt(pos));
   },
   6=>{
    let Some(ext)=a.extensions.iter().find(|e|e.title=="Lira local fixture"&&!e.enabled)else{return};
    if privacy::change(ext,true).is_err(){return}
   },
   7=>{
    if a.extensions.iter().any(|e|e.title=="Lira local fixture"){return}
    report("PASS disable and remove extension");
    a.action(Action::Catalog);a.query="чте".into();if a.catalog_matches()!=[0]{return}
    let path=gallery::prepare(&a.dir,0).unwrap();
    if let Some(p)=a.profile(){if privacy::add(&p,&path.to_string_lossy()).is_err(){report("FAIL catalog add");return}}
   },
   8=>{
    if !matches!(a.card_action(0),Action::ToggleExt(_)){return}
    a.action(Action::Reload);
   },
   9=>{
    if !idle||link.title!="Local style applied"{return}
    a.action(Action::Extensions);
    let Some(e)=a.extensions.iter().find(|e|e.title=="Lira · Чтение")else{return};
    if privacy::change(e,true).is_err(){return}
   },
   10=>{
    if !a.extensions.is_empty(){return}
    if a.spare.is_none(){a.prime();return}
    report("PASS catalog search, MV3 reading style applied, extension removed");
    a.action(Action::Hide);a.action(Action::New);
    let before=a.views.len();
    let t=Instant::now();
    a.go(&format!("{}sample",s.url));a.sync();
    if a.views.len()!=before+1||!a.views.contains_key(&a.active())||a.spare.is_some(){report("FAIL spare not adopted");return}
    report(&format!("PASS spare controller used, navigation dispatched within {} us",t.elapsed().as_micros()));
    s.step=40;s.ticks=0;return
   },
   40=>{
    if fs::read(a.dir.join("fixture.txt")).ok().as_deref()!=Some(b"Lira"){return}
    if !a.recent.entries.first().is_some_and(|e|e.name=="fixture.txt" && e.state==1){return}
    a.action(Action::Downloads);if a.active()!=id||a.panel!=Action::Downloads||a.recent.entries[0].name!="fixture.txt"{report("FAIL site downloads");return}
    a.action(Action::Hide);a.action(Action::New);
    let home=a.active();let n=a.views.len();
    for akey in [Action::DownloadsRail,Action::Downloads] {
        a.action(akey);
        let (x,y,w,h)=a.pop_rect();
        if a.active()!=home||a.views.len()!=n||!a.model.current_tab().link.url.is_empty()||a.panel!=Action::Downloads||a.recent.entries[0].name!="fixture.txt"||x+w>a.w||y+h>a.h||((x<100)!=(akey==Action::DownloadsRail)){report("FAIL new tab downloads");return}
        a.action(akey);
        if a.panel!=Action::None||a.active()!=home{report("FAIL downloads toggle");return}
    }
    report("PASS real local download, recent file on site and home, left and right popups without tab change");
    a.go(&format!("{}media",s.url));a.sync();s.step=50;s.ticks=0;return
   },
   50=>{
    if !idle || !link.title.starts_with("Видео для проверки") || s.ticks<4{return}
    if a.island.source.is_some() || IsWindowVisible(a.island.window)!=0{report("FAIL unexpected preview before hover");return}
    s.tab=id;a.action(Action::New);
    let (spaces,seq,old_w,tabwidth)=(a.model.spaces.clone(),a.model.seq,a.w,a.model.look.tab_width);
    let dc=GetDC(a.hwnd);
    for _ in 0..40{a.model.add("",true);}
    let mut lines=Canvas::new(dc,2100,100,1.,Action::None);
    for width in [800,856,900,1024,1280,1366,1440,1920]{
        a.w=width;

        for size in 0..3{
            a.model.look.tab_width=size;
            lines.hits.clear();a.render_chrome(&mut lines);
            if !lines.hits.iter().any(|entry|entry.1==Action::Tab(a.active())) ||
               lines.hits.iter().filter(|e|matches!(e.1,Action::Tab(_))).map(|e|e.0).collect::<Vec<_>>().windows(2).any(|p|p[1].0 != p[0].0+p[0].2+4) {
                report(&format!("FAIL tab layout w={width}, size={size}"));return;
            }
        }
    }
    a.model.spaces=spaces;a.model.seq=seq;a.model.look.tab_width=tabwidth;a.w=old_w;ReleaseDC(a.hwnd,dc);
    report("PASS uninterrupted strip with 40 extra tabs, eight widths and three tab sizes");
    if !point_at_tab(a,s.tab) || a.island.open {report("FAIL video tab hit or delay");return}
    a.mouse(WM_MOUSEMOVE,10,70);
   },
   51=>{
    if s.ticks<3{return}
    if a.island.open||a.island.source.is_some(){report("FAIL preview on passing cursor");return}
    if !a.views.get(&s.tab).is_some_and(|v|v.live_background()&&!v.idle()){if s.ticks<10{return}report("FAIL muted playback is eligible for sleep");return}
    let start=Instant::now();
    for _ in 0..6 {
        a.action(Action::Tab(s.tab));
        if !a.views[&s.tab].visible {report("FAIL missing restored view");return}
        a.action(Action::Tab(id));
        if a.views[&s.tab].visible || a.views[&s.tab].idle() || a.rebuild.get() || a.frame.is_none() {report("FAIL stale frame or background eligible for sleep");return}
    }
    report(&format!("PASS 12 immediate switches with precomposed frame in {} ms, muted video excluded from sleep",start.elapsed().as_millis()));
    if !point_at_tab(a,s.tab){report("FAIL missing background tab");return}
   },
   52=>{
    if s.ticks==10 { report(&format!("CHECK hover source {:?}, phase {}, pos {}, pixels {}, pending {:?}, panel {:?}, pressed {:?}",a.island.source.map(|k|k.id),a.island.phase,a.island.state.pos,a.island.pixels.is_some(),a.views.get(&s.tab).map(|v|(v.pending,v.asleep)),a.panel,a.pressed)); }
    if s.ticks>=10 && a.island.source.is_some() && a.island.state.paused {report("FAIL visibility change interrupted playback");return}
    if a.island.pixels.is_none() || a.island.state.pos<=0.0 || a.island.distinct_frames<3{return}
    if a.island.phase<10{return}
    if a.active()==s.tab||!a.island.source.is_some_and(|k|k.id==s.tab && k.frame==0){report("FAIL wrong hover source");return}
    let mut bounds=RECT::default();GetWindowRect(a.island.window,&mut bounds);
    let mut top=POINT::default();ClientToScreen(a.hwnd,&mut top);
    let dc=GetDC(a.hwnd);let mut chrome=Canvas::new(dc,a.px(a.w),a.px(100),a.scale,Action::None);ReleaseDC(a.hwnd,dc);
    a.render_chrome(&mut chrome);
    let (x,_,w,_)=chrome.hits.iter().find(|h|h.1==Action::Tab(s.tab)).unwrap().0;
    let cx=top.x+a.px(x+w/2);
    if bounds.top!=top.y+a.px(36)||cx<bounds.left||cx>=bounds.right{report("FAIL preview placement");return}
    report("PASS real tab hover, background source, card directly below tab, no activation");
    a.island_save("player");
    a.island.state.unavailable=true;
    let pixels=a.island.pixels.take();a.island_save("limited");
    a.island.pixels=pixels;a.island.state.unavailable=false;
    a.mouse(WM_MOUSELEAVE,0,0);
    a.island.pointer(true,287,16);
    s.step=72;s.ticks=0;return
   },
   72=>{
    if s.ticks<3{return}
    if !a.island.open{report("FAIL moving from tab to controls");return}
    point_at_tab(a,s.tab);
    a.island.pointer(false,0,0);
    s.step=76;s.ticks=0;return
   },
   76=>{
    if s.ticks<3{return}
    if !a.island.open{report("FAIL delayed child leave on return to tab");return}
    a.mouse(WM_MOUSELEAVE,0,0);a.island.pointer(true,287,16);
    a.island.pointer(false,0,0);s.step=73;s.ticks=0;return
   },
   73=>{
    if s.ticks<3{return}
    if a.island.open || a.island.source.is_some() || IsWindowVisible(a.island.window)!=0{report("FAIL preview stays after leave");return}
    point_at_tab(a,s.tab);s.step=74;s.ticks=0;return
   },
   74=>{
    if a.island.phase<10{return}
    if !point_at_tab(a,id)||a.island.open{report("FAIL stale preview on neighbor");return}
    report("PASS move into controls, hide on leave, hide on adjacent empty tab");
    point_at_tab(a,s.tab);s.step=75;s.ticks=0;return
   },
   75=>{
    if a.island.phase<10 || a.island.pixels.is_none(){return}
    a.island_click(287,16);
    s.step=53;s.ticks=0;return
   },
   53=>{
    if !a.island.state.paused {return}
    a.action(Action::Escape);
    if a.island.open || a.island.pixels.is_some(){report("FAIL Escape kept paused preview");return}
    point_at_tab(a,s.tab);
    s.step=77;s.ticks=0;return
   },
   77=>{
    if a.island.phase<10 || a.island.pixels.is_none(){return}
    if a.views[&s.tab].live_background() && s.ticks<22{return}
    if a.views[&s.tab].live_background() {report("FAIL paused video kept live");return}
    if !a.island.state.paused || a.active()==s.tab {report("FAIL hover resumed paused tab");return}
    report("PASS Escape, paused frame on re-entry without auto-play, delayed child leave");
    a.island_click(287,16);
    s.step=54;s.ticks=0;return
   },
   54=>{
    if a.island.state.paused{return}
    report("PASS live video frame on a background tab, pause and resume");
    if std::env::var_os("LIRA_SMOKE_SECONDARY").is_some(){
        report("SKIP native PiP window during secondary monitor tests");
        s.step=56;s.ticks=0;return
    }
    a.island_click(321,16);
   },
   55=>{
    if !a.island.state.pip && s.ticks<12{return}
    if a.island.state.pip {report("PASS native picture in picture");a.island_command("pip",0.);}else{report("WARN native PiP did not open");}
   },
   56=>{
    if !a.island.open {point_at_tab(a,s.tab);return}
    if a.island.state.pip{a.island_command("pip",0.);return}
    a.island_click(356,16);if a.active()!=s.tab{return}
    a.go(&format!("{}embed",s.url));a.sync();
   },
   57=>{
    if !idle{return}point_at_tab(a,id);
    if !a.island.source.is_some_and(|k|k.id==id&&k.frame!=0){return}
    report("PASS go to original tab and detect iframe video");
    a.action(Action::Close(id));a.poll_island();
    if a.island.source.is_some(){report("FAIL island still visible");return}
    a.action(Action::Island);a.poll_island();
    if !a.model.hide_island||a.island.source.is_some(){return}
    a.action(Action::Island);
    a.action(Action::New);a.action(Action::SelectOption(6,2));a.go(&format!("{}headers",s.url));a.sync();
   },
   58=>{
    if a.model.hide_referer{
      if !link.title.starts_with("ua1ref"){return}
      if link.title=="ua1ref0"{report("PASS Referer absent on localhost. DONE");}else{report("FAIL Referer sent");}
      KillTimer(a.hwnd,3);PostMessageW(a.hwnd,WM_CLOSE,0,0);return
    }
    if link.title!="ua1ref1"{return}
    a.action(Action::SelectOption(6,0));
    a.go(&format!("{}headers2",s.url));a.sync();
   },
   59=>{
    if link.title!="ua0ref1"{
        if s.ticks<18{return}
        report(&format!("FAIL UA reset: {:?}",link.title));
        if !std::env::args().any(|a|a=="--check-video"){return}
    }else{report("PASS User-Agent and restore verified by localhost");}
    if std::env::args().any(|a|a=="--check-video"){
        a.views.get_mut(&id).unwrap().command(Action::Mute(id));
        a.go("https://www.youtube.com/watch?v=M7lc1UVf-VE");a.sync();s.step=60;s.ticks=0;return
    }
    s.step=61;
   },
   100=>{
    if !idle || link.title!="Jade"{return}
    let hwnd=a.hwnd;
    a.action(Action::New);a.action(Action::Close(s.tab));
    let old=(a.active(),a.model.look.clone(),a.people.me.id,a.dir.clone());
    a.action(Action::Profiles);a.action(Action::EditPerson(true));
    set(a.edit,"Проверка");a.action(Action::PersonColor(4));a.action(Action::SavePerson);
    if a.people.others.len()!=1 || old!=(a.active(),a.model.look.clone(),a.people.me.id,a.dir.clone()) || a.panel!=Action::Profiles || a.hwnd!=hwnd {report("FAIL creating profile changed current selection");return}
    report("PASS creation retained original window, profile, active tab and appearance");
    let late=scoped_post();
    let other=a.people.others[0].id;
    a.action(Action::OpenPerson(other));
    late(Event::Notice("wrong profile"));
    if a.people.me.id!=other || a.hwnd!=hwnd || text_of(hwnd)!="Lira" || a.model.look.art_accent!=2 || a.model.look.portrait_scale!=2 || a.model.engine!=2 || !a.model.strict || !a.model.history.is_empty() || !a.model.closed.is_empty() || !a.model.look.notes.is_empty() || !a.dir.ends_with(other.to_string()) || QUEUE.with_borrow(|q|q.iter().any(|e|matches!(e,Event::Notice("wrong profile")))){report("FAIL settings inheritance, profile boundary, window or title");return}
    report("PASS inherited preferences, isolated history/notes, stale event rejected, stable HWND and title");
    a.model.look.art_accent=1;
    a.go(&format!("{}indigo",s.url));a.sync();s.tab=a.active();
   },
   101=>{
    if !idle || link.title!="Indigo"{return}
    let hwnd=a.hwnd;
    a.action(Action::New);a.action(Action::Close(s.tab));
    let other=a.people.me.id;
    for _ in 0..3{
        a.action(Action::OpenPerson(0));
        if a.hwnd!=hwnd || text_of(hwnd)!="Lira" || a.people.me.id!=0 || a.model.look.notes.len()!=1 || a.model.look.art_accent!=2 || !a.model.history.iter().any(|l|l.title=="Jade") || a.model.history.iter().any(|l|l.title=="Indigo"){report("FAIL original profile restore");return}
        a.action(Action::OpenPerson(other));
        if a.hwnd!=hwnd || text_of(hwnd)!="Lira" || a.people.me.id!=other || a.model.look.art_accent!=1 || !a.model.history.iter().any(|l|l.title=="Indigo") || a.model.history.iter().any(|l|l.title=="Jade"){report("FAIL secondary profile restore");return}
    }
    a.action(Action::OpenPerson(0));
    a.go(&format!("{}jade",s.url));a.sync();
   },
   102=>{
    if !idle || link.title!="Jade" || a.people.me.id!=0{return}
    report("PASS eight switches, two WebView2 profiles, isolated settings and history, restored navigation. DONE");
    KillTimer(a.hwnd,3);PostMessageW(a.hwnd,WM_CLOSE,0,0);return
   },
   118=>{
       if s.tab as usize==DOC_EXT.len(){
           if a.model.save(&a.dir).is_err()||Session::load(&a.dir).current_tab().link.url!=s.url{report("FAIL local document session");}
           report("Document checks DONE");KillTimer(a.hwnd,3);PostMessageW(a.hwnd,WM_CLOSE,0,0);return
       }
       let ext=DOC_EXT[s.tab as usize];
       let file=a.dir.join(format!("Пример #1 50%{ext}"));
       fs::write(&file,sample_document(ext)).unwrap();
       s.url=documents::open(&file).unwrap();
       if !links_win::forward(a.hwnd,&s.url){report("FAIL document IPC");}
       s.step=119;s.ticks=0;return
   },
   119=>{
       if s.ticks<6 || (!idle&&s.ticks<25){return}
       let ext=DOC_EXT[s.tab as usize];
       if let Some(v)=a.views.get(&id).filter(|v|v.visible && !a.broken && idle && link.url==s.url) {
           let js=wide(r#"(()=>{if(location.protocol!=='file:')return false;if(location.pathname.endsWith('.pdf'))return !!document.querySelector('embed[type="application/pdf"]')||document.contentType==='application/pdf';return document.documentElement.textContent.includes('LiraDocument')})()"#);
           let _=v.web.ExecuteScript(windows::core::PCWSTR(js.as_ptr()),&webview2_com::ExecuteScriptCompletedHandler::create(Box::new(move|hr,data|{
              report(&format!("{} rendered {ext}",if hr.is_ok()&&data=="true"{"PASS"}else{"FAIL"}));
              Ok(())
           })));
       }else{report(&format!("FAIL open {ext} idle={idle} broken={} same={}",a.broken,link.url==s.url));}
       s.step=120;s.ticks=0;return
   },
   120=>{
       if s.ticks<3{return}
       s.tab+=1;s.step=118;s.ticks=0;return
   },
   117=>{
       if !idle || link.title!="Jade"{return}
       if link.url!=s.url || s.tab==id || a.model.get(s.tab).is_none(){
          report("FAIL protocol lost tab or fragment");
       }else{ report("PASS external link opened in new tab, rejected file link. DONE"); }
       KillTimer(a.hwnd,3);PostMessageW(a.hwnd,WM_CLOSE,0,0);return
   },
   114=>{
       if s.tab==12 {
           report("Site observation DONE"); KillTimer(a.hwnd,3);PostMessageW(a.hwnd,WM_CLOSE,0,0);return
       }
       if a.env.is_none() && !a.starting {a.starting=init(&a.dir.join("Web").to_string_lossy()).is_ok();}
       if a.spare.is_none(){a.prime();return}
       if s.ticks<3{return}
       if !link.url.is_empty(){report("FAIL unexpected navigation");KillTimer(a.hwnd,3);return}
       let site=(s.tab%3) as usize;
       let epoch=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
       let start=Instant::now();

       STARTED.set(Some(start));
       a.action(Action::Dial(site));
       report(&format!("SITE {} {} {epoch}",s.tab,SITES[site].0));
   },
   115=>{
       if s.ticks<23 || (s.ticks<60 && (!idle || STARTED.get().is_some())){return}
       if STARTED.get().is_some(){report("MISS first paint");}
       site_metrics(a,s.tab);
   },
   116=>{
       if s.ticks<3{return}
       a.action(Action::Close(id));s.tab+=1;s.step=114;s.ticks=0;return
   },
   200..=203=>{host_video(a,s);return},
   190=>{
      if s.ticks<2{return}
      if IsIconic(a.hwnd)!=0||IsWindowVisible(a.center)==0||IsWindowVisible(a.bar)==0||text_of(a.center)!="Lira test"{
         report("FAIL restored fields");PostMessageW(a.hwnd,WM_CLOSE,0,0);return
      }
      if s.tab<8 {
         a.action(Action::Mini);
         PostMessageW(a.hwnd,WM_SYSCOMMAND,SC_RESTORE as _,0);
         s.tab+=1;s.ticks=0;return
      }
      report("PASS restored both fields 8 cycles");
      s.url=start();
      a.model.tiles_mut()[0]=Link::new("Launch",&format!("{}jade",s.url));
      a.action(Action::Dial(0));
   },
   191=>{
      if !idle || link.title!="Jade"||!a.views[&id].visible{return}
      SetFocus(a.hwnd);
      PostMessageW(a.bar,WM_LBUTTONDOWN,1,0x0009000a);
      PostMessageW(a.bar,WM_LBUTTONUP,0,0x0009000a);
   },
   192=>{
      let range=SendMessageW(a.bar,windows_sys::Win32::UI::Controls::EM_GETSEL,0,0) as u32;
      if range as u16!=0 || (range>>16) as usize!=link.url.encode_utf16().count() || !COPIED.with_borrow(|x|*x==link.url){
         report(&format!("FAIL first click copy range {range}"));PostMessageW(a.hwnd,WM_CLOSE,0,0);return
      }
      PostMessageW(a.bar,WM_LBUTTONDOWN,1,0x0009000a);
      PostMessageW(a.bar,WM_LBUTTONUP,0,0x0009000a);
   },
   193=>{
      let range=SendMessageW(a.bar,windows_sys::Win32::UI::Controls::EM_GETSEL,0,0) as u32;
      if range as u16!=(range>>16) as u16{report("FAIL caret");PostMessageW(a.hwnd,WM_CLOSE,0,0);return}
      report("PASS first click copy (test clipboard), second click caret");
      a.model.edit(id).unwrap().link.title="(531) 😱 Майнкрафт, но…".into();
      a.views.get_mut(&id).unwrap().audio=true;
      a.redraw();
   },
   194=>{
      let Some((_,_,_,base,_))=a.frame.as_ref() else{return};
      if !a.hits.iter().any(|h|h.1==Action::Mute(id)) {report("FAIL sound badge");PostMessageW(a.hwnd,WM_CLOSE,0,0);return}
      let colorful=(a.px(149)..a.px(223)).any(|x| (a.px(10)..a.px(33)).any(|y|{
          let rgb=GetPixel(base.dc,x,y);
          (rgb&255)>165 && ((rgb>>16)&255)<115
      }));
      if !colorful {report("FAIL no emoji color");PostMessageW(a.hwnd,WM_CLOSE,0,0);return}
      report("PASS color emoji pixels + mute hit target");
      a.views.get_mut(&id).unwrap().audio=false;
      a.views[&id].focus();
      // Real fullscreen API with a simulated user gesture on the local test document only.
      let args=wide(r#"{"expression":"document.body.appendChild(document.createElement('video')).requestFullscreen()","userGesture":true}"#);
      let _=a.views[&id].web.CallDevToolsProtocolMethod(windows::core::w!("Runtime.evaluate"),windows::core::PCWSTR(args.as_ptr()),None);
   },
   195=>{
       if a.document_full!=Some((id,false))||!a.full{return}
       let mut r=RECT::default();GetWindowRect(a.hwnd,&mut r);
       let m=window::monitor(a.hwnd).unwrap().rcMonitor;
       let mut b=windows::Win32::Foundation::RECT::default();let _=a.views[&id].ctrl.Bounds(&mut b);
       if IsWindowVisible(a.bar)!=0||IsWindowVisible(a.center)!=0||r.left!=m.left||r.top!=m.top||r.right!=m.right||r.bottom!=m.bottom||b.top!=0||b.left!=0||b.right!=m.right-m.left||b.bottom!=m.bottom-m.top{
         report("FAIL video fullscreen bounds");PostMessageW(a.hwnd,WM_CLOSE,0,0);return
       }
       a.views[&id].exit_document_fullscreen();
   },
   196=>{
       if a.full||a.document_full.is_some()||IsWindowVisible(a.bar)==0{return}
       report("PASS HTML video fullscreen covers monitor and restores address bar");
       a.action(Action::Full);
       let args=wide(r#"{"expression":"document.querySelector('video').requestFullscreen()","userGesture":true}"#);
       let _=a.views[&id].web.CallDevToolsProtocolMethod(windows::core::w!("Runtime.evaluate"),windows::core::PCWSTR(args.as_ptr()),None);
   },
   197=>{
       if a.document_full!=Some((id,true)){return}
       a.action(Action::Escape);
   },
   198=>{
       if s.ticks<3 || !a.full || a.document_full.is_some(){return}
       a.action(Action::Full);
       report("PASS video inside F11 and Escape. DONE");KillTimer(a.hwnd,3);PostMessageW(a.hwnd,WM_CLOSE,0,0);return
   },
   180=>{
       if s.ticks<24{return}
       if s.tab==0 {
           footprint(a,"home");
           s.url=start();
       }
       if !link.url.is_empty(){report("FAIL expected home");PostMessageW(a.hwnd,WM_CLOSE,0,0);return}
       a.model.tiles_mut()[0]=Link::new("Launch",&format!("{}jade",s.url));
       report(&format!("RES opening {} spare={}",s.tab,a.spare.is_some()));
       STARTED.set(Some(Instant::now()));
       a.action(Action::Dial(0));
   },
   181=>{
       if !idle || link.title!="Jade" || !a.views[&id].visible || s.ticks<10{return}
       if STARTED.get().is_some() || !check_presented(a){report("FAIL resource test web surface");PostMessageW(a.hwnd,WM_CLOSE,0,0);return}
       footprint(a,"site");
       a.action(Action::Close(id));s.tab+=1;
       if s.tab<3{s.step=180;s.ticks=17;return}
   },
   182=>{
       if s.ticks<75{return}
       footprint(a,"after close");
       report(&format!("RES after close spare={} manager={} views={}. DONE",a.spare.is_some(),a.manager.is_some(),a.views.len()));
       KillTimer(a.hwnd,3);PostMessageW(a.hwnd,WM_CLOSE,0,0);return
   },
   112=>{
       if a.env.is_none() && !a.starting {
           a.starting=init(&a.dir.join("Web").to_string_lossy()).is_ok();
       }
       if s.tab==16{
           report("PASS 16 local speed dial loads. DONE");
           KillTimer(a.hwnd,3);PostMessageW(a.hwnd,WM_CLOSE,0,0);return
       }
       if a.spare.is_none(){a.prime();return}
       if !check_presented(a){report("FAIL speed test home");PostMessageW(a.hwnd,WM_CLOSE,0,0);return}
       a.model.tiles_mut()[0]=Link::new("Launch",&format!("{}jade",s.url));
       STARTED.set(Some(Instant::now()));
       a.action(Action::Dial(0));
       report(&format!("DISPATCH {}",STARTED.get().unwrap().elapsed().as_micros()));
   },
   113=>{
       if !idle || link.title!="Jade" || !a.views[&id].visible{return}
       if STARTED.get().is_some() || !check_presented(a){report("FAIL speed test web surface");PostMessageW(a.hwnd,WM_CLOSE,0,0);return}
       a.action(Action::Close(id));s.tab+=1;s.step=112;s.ticks=0;return
   },
   110=>{
       if s.ticks<2{return}
       if !link.url.is_empty() || !check_presented(a) || !check_header(a) {
           report("FAIL restored home or title strip");PostMessageW(a.hwnd,WM_CLOSE,0,0);return
       }
       if s.tab==8{
           report("PASS eight speed dial launches, cancellation, close, home and title strip. DONE");
           KillTimer(a.hwnd,3);PostMessageW(a.hwnd,WM_CLOSE,0,0);return
       }
       let url=match s.tab{
           0..=2=>format!("{}delayed",s.url),
           3=>format!("{}jade",s.url),
           4|6=>"https://web.telegram.org/".to_owned(),
           _=>"https://www.youtube.com/".to_owned(),
       };
       a.model.tiles_mut()[0]=Link::new("Launch",&url);
       report(&format!("LAUNCH {} spare={}",s.tab,a.spare.is_some()));
       STARTED.set(Some(Instant::now()));
       a.action(Action::Dial(0));
   },
   111=>{
       if s.tab==1 {
           let Some(v)=a.views.get(&id).filter(|v|v.navigation!=0) else{return};
           let (gen,stale)=(v.gen,v.navigation+1);
           let state=(v.busy,v.first_frame);
           a.event(Event::Web(id,gen,Change::End(stale,false)));
           let v=&a.views[&id];
           if (v.busy,v.first_frame)!=state || v.visible { report("FAIL stale navigation completion"); }
       }
       let Some(v)=a.views.get(&id) else{return};
       if v.visible && s.tab<3 && link.title!="Painted" {report("FAIL white blank shown");}
       if v.first_frame.is_some(){
           let mut r=windows::Win32::Foundation::RECT::default();
           if v.ctrl.Bounds(&mut r).is_err() || r.right>0 || v.visible { report("FAIL pending document on screen"); }
       }
       if s.tab!=1 && (!v.visible || s.ticks<4) {return}
       if !check_header(a) {report("FAIL web title strip");}
       if s.tab>=4 {report(&format!("Site tick={} idle={idle} title={} visible={}",s.ticks,!link.title.is_empty(),v.visible));}
       a.action(Action::Close(id));
       s.tab+=1;s.step=110;s.ticks=0;return
   },
   95|96=>{
    if !idle || link.title!=if s.step==95{"Jade"}else{"Indigo"}{return}
    let path=if s.step==95{"indigo"}else{"media"};
    a.model.add(&format!("{}{path}",s.url),true);a.sync();
   },
   97=>{
    if !idle || !link.title.starts_with("Видео для проверки") || s.ticks<6{return}
    if !check_presented(a){report("FAIL initial client presentation");PostMessageW(a.hwnd,WM_CLOSE,0,0);return}
    report("Switching between home, two ordinary web pages and a video");
   },
   98=>{
    let idx=[0,1,2,1,0,3,2,0,2,3,1,3][(s.ticks as usize-1)%12];
    let tab=a.model.spaces[a.model.current].tabs[idx].id;
    let before=check_presented(a);
    let now=Instant::now();
    a.action(Action::Tab(tab));
    let us=now.elapsed().as_micros();
    let after=check_presented(a);
    if !before || !after || a.active()!=tab {report(&format!("FAIL transition {} to {idx} before={before} after={after}",s.ticks));}
    report(&format!("SWITCH {} {idx} {us}",s.ticks));
    if s.ticks<120{return}
    report("Switch observation DONE");KillTimer(a.hwnd,3);PostMessageW(a.hwnd,WM_CLOSE,0,0);return
   },
   90=>{
    if let Some(v)=a.views.get_mut(&id){if !v.muted{v.command(Action::Mute(id));}}else{return}
    if s.ticks.is_multiple_of(5){sample_player(a,id,"foreground",s.ticks);}
    if s.ticks<42{return}
    a.action(Action::New);
   },
   91..=93=>{
    let phase=match s.step {91=>"background",92=>"hover",_=>"leave"};
    if s.ticks.is_multiple_of(5){sample_player(a,s.tab,phase,s.ticks);}
    if s.ticks<30{return}
    if s.step==91{point_at_tab(a,s.tab);}
    if s.step==92{
        report(&format!("HOVER distinct={} open={}",a.island.distinct_frames,a.island.open));
        a.mouse(WM_MOUSEMOVE,15,71);
    }
    if s.step==93{a.action(Action::Tab(s.tab));}
   },
   94=>{
    if s.ticks==5{sample_player(a,s.tab,"return",s.ticks);}
    if s.ticks<9{return}
    report("Playback observation DONE");KillTimer(a.hwnd,3);PostMessageW(a.hwnd,WM_CLOSE,0,0);return
   },
   60|61=>{
    if !a.island.open{point_at_tab(a,id);}
    let name=if s.step==60{"YouTube"}else{"Rutube"};
    if a.island.source.is_some_and(|k|k.id==id)&&a.island.state.paused && (s.ticks==24 || s.ticks==46){
      report(&format!("CHECK {name} paused preview, pixels={}, position={}, denied={}",a.island.pixels.is_some(),a.island.state.pos,a.island.state.unavailable));a.island_command("toggle",0.);return
    }
    if a.island.source.is_some_and(|k|k.id==id)&&!a.island.state.paused{
        if !a.island.open{return}
        if s.ticks.is_multiple_of(15){report(&format!("CHECK {name} has frame {} denied {} phase {} time {}",a.island.pixels.is_some(),a.island.state.unavailable,a.island.phase,a.island.state.pos));}
        if (a.island.pixels.is_none() || a.island.state.pos<0.7)&&s.ticks<87{return}
        report(&format!("VIDEO {name}: playing, pixels={}, position={}, denied={}, title={:?}",a.island.pixels.is_some(),a.island.state.pos,a.island.state.unavailable,link.title));
        a.hide_preview();
        s.tab=id;a.action(Action::New);s.step+=10;s.ticks=0;return
    }else if s.ticks<90{return}else{
        report(&format!("VIDEO {name}: could not confirm playback, title={:?}",link.title));
        if a.island.open && a.island.source.is_some_and(|k|k.id==id) {
            a.hide_preview();s.tab=id;a.action(Action::New);s.step+=10;s.ticks=0;return
        }
    }
    if s.step==60{a.go("https://rutube.ru/video/9c958575bc3374b385e813b3fa40f027/");a.sync();}
   },
   70|71=>{
    let name=if s.step==70{"YouTube"}else{"Rutube"};
    if !a.island.open{point_at_tab(a,s.tab);}
    // A site may replace the player as it finishes loading. A page thumbnail
    // is a valid hover result but does not confirm video playback.
    if s.ticks<5{return}
    if s.ticks==5 || s.ticks==24 {
        report(&format!("CHECK {name} background tick {}, card={}, player={}, page={}, busy={}, position={}, frames={}",s.ticks,a.island.open,a.island.source.is_some(),a.model.get(s.tab).is_some_and(|t|a.thumbs.get(s.tab,&t.link.url).is_some()),a.views.get(&s.tab).is_some_and(|v|v.busy),a.island.state.pos,a.island.distinct_frames));
    }
    if s.ticks<60 && (!a.island.open || a.island.source.is_none()){return}
    if a.island.source.is_some_and(|k|k.id==s.tab){
        if !a.island.open{return}
        if matches!(s.ticks,10|32) && a.island.state.paused{a.island_command("toggle",0.);}
        if s.ticks<24 || (s.ticks<60 && a.island.distinct_frames<3){return}
    }
    report(&format!("BACKGROUND {name}: pixels={}, playing={}, time={}, denied={}, distinct_frames={}",a.island.pixels.is_some(),a.island.source.is_some()&&!a.island.state.paused,a.island.state.pos,a.island.state.unavailable,a.island.distinct_frames));
    a.hide_preview();a.action(Action::Close(id));a.action(Action::Tab(s.tab));s.step-=10;
    if s.step==60{a.go("https://rutube.ru/video/9c958575bc3374b385e813b3fa40f027/");a.sync();}
   },
   62=>{
    if std::env::args().any(|a|a=="--check-video"){report("Video sites checked. DONE");KillTimer(a.hwnd,3);PostMessageW(a.hwnd,WM_CLOSE,0,0);return}
    a.action(Action::Close(id));a.action(Action::New);
    s.step=10;
    if std::env::args().any(|a|a=="--check-store"){
       set(a.bar,"https://chromewebstore.google.com/detail/dark-reader/eimadpbcbfnmbkopoojfekhnkhdbieeh");PostMessageW(a.bar,WM_KEYDOWN,13,0);s.step=30;s.ticks=0;return
    }
    set(a.bar,"https://example.org/");PostMessageW(a.bar,WM_KEYDOWN,13,0);
   },
   30=>{
     if !idle&&s.ticks<65{return}
     if !link.title.to_lowercase().contains("dark reader")||a.store_id().is_none(){
       if s.ticks<22{return}
       let reason=match url::Url::parse(&link.url).ok().as_ref().and_then(|u|u.host_str()){
            Some("consent.google.com")=>"Google consent is required",
            Some("chromewebstore.google.com") if a.store_id().is_some()=>"listing URL recognized, page title not confirmed",
            Some("chromewebstore.google.com")=>"listing redirected within the store",
            _=>"listing unavailable"
       };
       report(&format!("WARN {reason}. Checking direct store link in catalog."));
       a.action(Action::Catalog);a.query="https://chromewebstore.google.com/detail/dark-reader/eimadpbcbfnmbkopoojfekhnkhdbieeh".to_string();
       a.action(Action::StoreInstall);s.step=31;s.ticks=0;return
     }
     let dc=GetDC(a.hwnd);a.draw(dc,None);ReleaseDC(a.hwnd,dc);
     if !a.hits.iter().any(|h|h.1==Action::StoreInstall){return}
     report("PASS live Chrome Web Store listing and native install button");a.action(Action::StoreInstall);
   },
   31=>{
     let Some(pkg)=a.staged.take()else{return};
     if pkg.id!="eimadpbcbfnmbkopoojfekhnkhdbieeh"||!pkg.prompt.contains("Dark Reader"){return}
     report("PASS publisher and developer verified, ID matched, permission prompt prepared");a.start_install(pkg);
   },
   32=>{
     let Some(ext)=a.extensions.iter().find(|e|e.id=="eimadpbcbfnmbkopoojfekhnkhdbieeh"&&e.enabled)else{return};
     report("PASS real signed Dark Reader installed and enabled in disposable WebView2");
     if privacy::change(ext,false).is_err(){return}a.action(Action::Extensions);
   },
   33=>{
      let Some(ext)=a.extensions.iter().find(|e|e.id=="eimadpbcbfnmbkopoojfekhnkhdbieeh"&&!e.enabled)else{return};
      if privacy::change(ext,true).is_err(){return}
   },
   34=>{
     if !a.extensions.is_empty(){return}
     report("PASS Chrome Web Store extension disabled and removed");a.action(Action::Hide);a.action(Action::New);set(a.bar,"https://example.org/");PostMessageW(a.bar,WM_KEYDOWN,13,0);s.step=11;s.ticks=0;return
   },
   11=>{
    if !idle||!link.title.contains("Example Domain"){if s.ticks<65{return}report("WARN public example.org unreachable");}else{report("PASS address bar + Enter, HTTPS example.org");}
    set(a.bar,"https://www.rust-lang.org/");PostMessageW(a.bar,WM_KEYDOWN,13,0);
   },
   12=>{
    if !idle||!link.title.contains("Rust"){if s.ticks<75{return}report("WARN rust-lang.org timed out");}else{report("PASS public HTTPS Rust website");}
    a.action(Action::New);a.action(Action::Center);set(a.center,"Rust язык программирования");PostMessageW(a.center,WM_KEYDOWN,13,0);
   },
   13=>{
    if !idle||!link.url.contains("yandex."){if s.ticks<90{return}report("WARN search unavailable");}
    else{report(&format!("Search loaded: {}",link.title));}
    a.action(Action::Space(0));let before=a.views.len();footprint(a,"before");
    for _ in 0..250{a.model.add(&s.url,false);}a.sync();
    if a.views.len()!=before{return}
    a.model.save(&a.dir).unwrap();let saved=Session::load(&a.dir);
    if saved.matches(&s.url).len()<250{return}
    footprint(a,"plus 250");report("PASS 250 background URLs retained without additional WebView2 controls, session reloaded");
    if let Some(p)=a.profile(){if privacy::clear(&p).is_err(){return}}
   },
   14=>{
    if !a.note.starts_with("Данные сайтов"){return}
    report("PASS clear disposable profile cache, cookies and browser history");
    a.model.remember=false;a.model.restore=false;a.model.history.clear();a.model.closed.clear();
    a.model.save(&a.dir).unwrap();let saved=Session::load(&a.dir);
    if !saved.matches(&s.url).is_empty()||!saved.history.is_empty(){return}
    report("PASS history and restore disabled. DONE");KillTimer(a.hwnd,3);PostMessageW(a.hwnd,WM_CLOSE,0,0);
   },
   _=>{}
  }s.step+=1;s.ticks=0;
 })
}
