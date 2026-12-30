//! Short-lived notifications for pages where the script thread is busy during paint.
use super::{scoped_post, web::Change, Event};
use std::{cell::RefCell, rc::Rc};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::core::{w, Result, PCWSTR, PWSTR};

pub fn host(address: &str, domain: &str) -> bool {
    url::Url::parse(address).is_ok_and(|url| {
        url.host_str().is_some_and(|h| {
            h == domain || h.strip_suffix(domain).is_some_and(|s| s.ends_with('.'))
        })
    })
}

pub struct Watch {
    web: ICoreWebView2,
    subs: Vec<(ICoreWebView2DevToolsProtocolEventReceiver, i64)>,
    loader: Rc<RefCell<String>>,
}
impl Watch {
    unsafe fn command(&self, name: PCWSTR, args: PCWSTR) -> Result<()> {
        let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
        self.web.CallDevToolsProtocolMethod(name, args, &done)
    }
    pub fn matches(&self, key: &str) -> bool {
        !key.is_empty() && *self.loader.borrow() == key
    }
    pub unsafe fn start(web: &ICoreWebView2, id: u64, gen: u64) -> Result<Self> {
        let mut watch = Self {
            web: web.clone(),
            subs: Vec::new(),
            loader: Default::default(),
        };
        let post = scoped_post();
        for (event, frame) in [
            (w!("Page.frameNavigated"), true),
            (w!("Page.lifecycleEvent"), false),
        ] {
            let current = watch.loader.clone();
            let receiver = web.GetDevToolsProtocolEventReceiver(event)?;
            let mut token = 0;
            receiver.add_DevToolsProtocolEventReceived(
                &DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    let mut raw = PWSTR::null();
                    args.ParameterObjectAsJson(&mut raw)?;
                    let data = take_pwstr(raw);
                    let Ok(msg) = serde_json::from_str::<serde_json::Value>(&data) else {
                        return Ok(());
                    };
                    if frame {
                        let f = &msg["frame"];
                        if f["parentId"].is_null() {
                            current.borrow_mut().clear();
                            if f["url"].as_str().is_some_and(|s| host(s, "rutube.ru")) {
                                *current.borrow_mut() =
                                    f["loaderId"].as_str().unwrap_or_default().into();
                            }
                        }
                    } else if msg["name"] == "firstContentfulPaint"
                        && !current.borrow().is_empty()
                        && msg["loaderId"].as_str() == Some(current.borrow().as_str())
                    {
                        post(Event::Web(
                            id,
                            gen,
                            Change::EarlyPaint(current.borrow().clone()),
                        ));
                    }
                    Ok(())
                })),
                &mut token,
            )?;
            watch.subs.push((receiver, token));
        }
        watch.command(w!("Page.enable"), w!("{}"))?;
        watch.command(
            w!("Page.setLifecycleEventsEnabled"),
            w!("{\"enabled\":true}"),
        )?;
        Ok(watch)
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            for (receiver, token) in self.subs.drain(..) {
                let _ = receiver.remove_DevToolsProtocolEventReceived(token);
            }
            let _ = self.command(
                w!("Page.setLifecycleEventsEnabled"),
                w!("{\"enabled\":false}"),
            );
            let _ = self.command(w!("Page.disable"), w!("{}"));
        }
    }
}

// A YouTube handoff may paint an empty shell before navigating again. Wait for
// the app, player or interactive consent screen. No DOM changes or automatic consent.
pub fn youtube(address: &str) -> bool {
    host(address, "youtube.com") || host(address, "youtu.be")
}
pub const YOUTUBE_READY: &str = r#"(()=>{
 if(!performance.getEntriesByName('first-contentful-paint','paint').length ||
    document.querySelector('meta[http-equiv="refresh" i]')) return false;
 const visible=selector=>Array.from(document.querySelectorAll(selector)).some(el=>el.offsetWidth>0 && el.offsetHeight>0);
 const app=/^(www\.|m\.|music\.)?youtube\.com$/.test(location.hostname);
 if(app && visible('#movie_player,yt-player,ytd-masthead button,ytm-mobile-topbar-renderer button,ytmusic-nav-bar button')) return "live";
 if(visible('form button,button[aria-label]'))return app && document.querySelector('ytd-app,ytm-app,ytmusic-app') ? 'live' : true;
 if(app && (window.ytInitialData?.contents || window.ytInitialPlayerResponse?.videoDetails) && document.querySelector('ytd-app,ytm-app,ytmusic-app'))return String(Math.round(performance.timeOrigin));
 return false;
})()"#;

#[test]
fn domains_are_exact() {
    assert!(host("https://www.youtube.com/", "youtube.com"));
    assert!(host("https://rutube.ru/", "rutube.ru"));
    assert!(!host("https://notrutube.ru/", "rutube.ru"));
    assert!(!host("https://rutube.ru.example.org/", "rutube.ru"));
}
