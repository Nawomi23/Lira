use super::{post, wide, Action, Env, Event, View};
use std::cell::Cell;
use std::rc::Rc;
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::core::{Interface, Result, BOOL, PCWSTR, PWSTR};
pub struct Extension {
    pub id: String,
    pub title: String,
    pub enabled: bool,
    pub handle: ICoreWebView2BrowserExtension,
}
pub type Profile = ICoreWebView2Profile7;
pub unsafe fn profile(v: &View) -> Result<Profile> {
    v.web.cast::<ICoreWebView2_13>()?.Profile()?.cast()
}
pub unsafe fn list(p: &Profile) -> Result<()> {
    let post = super::scoped_post();
    p.GetBrowserExtensions(&ProfileGetBrowserExtensionsCompletedHandler::create(
        Box::new(move |err, items| {
            let mut out = vec![];
            if let Some(items) = items {
                let mut n = 0;
                items.Count(&mut n)?;
                for i in 0..n {
                    let h = items.GetValueAtIndex(i)?;
                    let mut on = BOOL(0);
                    let mut s = PWSTR::null();
                    h.IsEnabled(&mut on)?;
                    h.Name(&mut s)?;
                    let title = take_pwstr(s);
                    let mut key = PWSTR::null();
                    h.Id(&mut key)?;
                    out.push(Extension {
                        id: take_pwstr(key),
                        title,
                        enabled: on.as_bool(),
                        handle: h,
                    });
                }
            }
            post(Event::Listed(out));
            if err.is_err() {
                post(Event::Notice("Не удалось получить расширения"));
            }
            Ok(())
        }),
    ))
}
fn refresh(ok: bool, post: impl Fn(Event)) {
    post(Event::Notice(if ok {
        "Список расширений обновлён"
    } else {
        "Не удалось изменить расширение. Проверь файлы и версию манифеста."
    }));
    post(Event::Do(Action::RefreshExt));
}
pub unsafe fn add(p: &Profile, path: &str) -> Result<()> {
    let post = super::scoped_post();
    p.AddBrowserExtension(
        PCWSTR(wide(path).as_ptr()),
        &ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |res, obj| {
            if let Some(h) = obj {
                let mut key = PWSTR::null();
                h.Id(&mut key)?;
                post(Event::Installed(take_pwstr(key)));
                refresh(res.is_ok(), post);
            } else {
                refresh(false, post);
            }
            Ok(())
        })),
    )
}
pub unsafe fn change(ext: &Extension, remove: bool) -> Result<()> {
    let post = super::scoped_post();
    if remove {
        ext.handle
            .Remove(&BrowserExtensionRemoveCompletedHandler::create(Box::new(
                move |res| {
                    refresh(res.is_ok(), post);
                    Ok(())
                },
            )))
    } else {
        ext.handle.Enable(
            !ext.enabled,
            &BrowserExtensionEnableCompletedHandler::create(Box::new(move |res| {
                refresh(res.is_ok(), post);
                Ok(())
            })),
        )
    }
}
pub unsafe fn tracking(p: &Profile, strict: bool) -> Result<()> {
    p.SetPreferredTrackingPreventionLevel(if strict {
        COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT
    } else {
        COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED
    })
}
pub unsafe fn clear(p: &Profile) -> Result<()> {
    let post = super::scoped_post();
    p.ClearBrowsingData(
        COREWEBVIEW2_BROWSING_DATA_KINDS(
            COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE.0
                | COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE.0
                | COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY.0,
        ),
        &ClearBrowsingDataCompletedHandler::create(Box::new(move |res| {
            post(Event::Notice(if res.is_ok() {
                "Данные сайтов, журнал движка и кеш очищены"
            } else {
                "Очистить данные не удалось"
            }));
            Ok(())
        })),
    )
}
pub unsafe fn pick_manifest(hwnd: windows_sys::Win32::Foundation::HWND) -> Option<String> {
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut name = vec![0u16; 32768];
    let filter = wide("Манифест расширения\0manifest.json\0");
    let title = wide("Открой manifest.json распакованного расширения");
    let mut of = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrTitle: title.as_ptr(),
        lpstrFilter: filter.as_ptr(),
        lpstrFile: name.as_mut_ptr(),
        nMaxFile: name.len() as u32,
        Flags: OFN_NOCHANGEDIR | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_EXPLORER,
        ..Default::default()
    };
    if GetOpenFileNameW(&mut of) == 0 {
        return None;
    }
    let path = String::from_utf16_lossy(&name[..name.iter().position(|&n| n == 0)?]);
    let file = std::path::Path::new(&path);
    if !file
        .file_name()?
        .to_str()?
        .eq_ignore_ascii_case("manifest.json")
    {
        return None;
    }
    Some(file.parent()?.to_string_lossy().into())
}
const HOSTS: &str = include_str!("blocklist.txt");
pub fn blocked(url: &str) -> bool {
    let Ok(url) = url::Url::parse(url) else {
        return false;
    };
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.trim_end_matches('.');
    HOSTS.split_ascii_whitespace().any(|s| {
        host == s
            || host
                .strip_suffix(s)
                .is_some_and(|prefix| prefix.ends_with('.'))
    })
}
pub fn agent(i: usize) -> &'static str {
    match i{
    1=>"Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/145.0.0.0 Safari/537.36",
    2=>"Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:147.0) Gecko/20100101 Firefox/147.0",
    3=>"Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 Safari/605.1.15",
    4=>"Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/145.0.0.0 Mobile Safari/537.36",
    5=>"Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 Mobile/15E148 Safari/604.1",
    _=>""
    }
}
pub unsafe fn apply_agent(v: &View, i: usize) -> Result<()> {
    let value = if i == 0 { &v.original_ua } else { agent(i) };
    v.web
        .Settings()?
        .cast::<ICoreWebView2Settings2>()?
        .SetUserAgent(PCWSTR(wide(value).as_ptr()))
}
pub unsafe fn set_referrer_policy(v: &View, hide: bool) -> Result<()> {
    let revision = v.ref_revision.clone();
    let number = revision.get().wrapping_add(1);
    revision.set(number);
    if let Some(id) = v.ref_id.borrow_mut().take() {
        v.web
            .RemoveScriptToExecuteOnDocumentCreated(PCWSTR(wide(&id).as_ptr()))?;
    }
    if !hide {
        return Ok(());
    }
    let id = Rc::downgrade(&v.ref_id);
    let web = v.web.clone();
    const POLICY: &str = r#"(()=>{
        if (!(document instanceof HTMLDocument)) return;
        const apply=()=>{
            if(!document.head)return false;
            const m=document.createElement('meta');
            m.name='referrer';m.content='no-referrer';
            document.head.prepend(m);return true;
        };
        if(!apply()){
            const obs=new MutationObserver(()=>{if(apply())obs.disconnect()});
            obs.observe(document,{subtree:true,childList:true});
        }
    })()"#;
    v.web.AddScriptToExecuteOnDocumentCreated(
        PCWSTR(wide(POLICY).as_ptr()),
        &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |result, s| {
            if let Some(id) = id.upgrade() {
                if result.is_ok() {
                    if revision.get() == number {
                        *id.borrow_mut() = Some(s);
                    } else {
                        let _ =
                            web.RemoveScriptToExecuteOnDocumentCreated(PCWSTR(wide(&s).as_ptr()));
                    }
                } else {
                    post(Event::Notice("Не удалось задать политику Referer"));
                }
            }
            Ok(())
        })),
    )
}
// These patterns are constant for the lifetime of a controller. Register
// them while it is idle, before the tab-specific callback is attached.
pub unsafe fn register_patterns(ctrl: &super::Control) -> Result<()> {
    let w = ctrl.CoreWebView2()?.cast::<ICoreWebView2_22>()?;
    for domain in HOSTS.split_ascii_whitespace() {
        let pattern = wide(&format!("*://*{domain}/*"));
        w.AddWebResourceRequestedFilterWithRequestSourceKinds(
            PCWSTR(pattern.as_ptr()),
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
            COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
        )?;
    }
    Ok(())
}
pub unsafe fn filter(
    view: &View,
    env: &Env,
    enabled: Rc<Cell<bool>>,
    counter: Rc<Cell<u64>>,
    tracked: Rc<Cell<u64>>,
) -> Result<()> {
    let w = view.web.cast::<ICoreWebView2_22>()?;
    let env = env.clone();
    let mut token = 0;
    w.add_WebResourceRequested(
        &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
            if !enabled.get() {
                return Ok(());
            }
            if let Some(a) = args {
                let mut uri = PWSTR::null();
                a.Request()?.Uri(&mut uri)?;
                let address = take_pwstr(uri);
                if blocked(&address) {
                    let host = url::Url::parse(&address)
                        .ok()
                        .and_then(|u| u.host_str().map(str::to_string))
                        .unwrap_or_default();
                    if [
                        "analytics",
                        "mc.yandex",
                        "metrica",
                        "counter.",
                        "chartbeat",
                        "clarity.",
                        "mixpanel",
                        "fullstory",
                        "hotjar",
                        "scorecard",
                        "connect.facebook",
                        "top.mail",
                        "top-fwz",
                        "gemius",
                        "quantserve",
                    ]
                    .iter()
                    .any(|k| host.contains(k))
                    {
                        tracked.set(tracked.get() + 1);
                    }
                    let response = env.CreateWebResourceResponse(
                        None,
                        403,
                        windows::core::w!("Blocked"),
                        windows::core::w!(
                            "Cache-Control: no-store\r\nContent-Type: text/plain\r\n"
                        ),
                    )?;
                    a.SetResponse(&response)?;
                    counter.set(counter.get() + 1);
                }
            }
            Ok(())
        })),
        &mut token,
    )
}
pub unsafe fn install_store(p: &Profile, mut package: super::store::Package) -> Result<()> {
    let post = super::scoped_post();
    let path = wide(&package.path.to_string_lossy());
    p.AddBrowserExtension(
        PCWSTR(path.as_ptr()),
        &ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |result, installed| {
            if let Some(ext) = installed {
                let mut raw = PWSTR::null();
                if result.is_ok() && ext.Id(&mut raw).is_ok() && take_pwstr(raw) == package.id {
                    package.commit();
                    post(Event::Installed(package.id.clone()));
                    post(Event::StoreResult(true));
                    return Ok(());
                }
                let _ = ext.Remove(&BrowserExtensionRemoveCompletedHandler::create(Box::new(
                    |_| Ok(()),
                )));
            }
            post(Event::StoreResult(false));
            Ok(())
        })),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn domain_boundaries() {
        for u in [
            "https://DOUBLECLICK.net/ad",
            "https://ads.doubleclick.net/a",
            "https://mc.yandex.ru/tag.js",
        ] {
            assert!(super::blocked(u));
        }
        for u in [
            "https://notdoubleclick.net/",
            "https://doubleclick.net.other.example/",
            "https://yandex.ru/?ad=mc.yandex.ru",
            "https://www.google.com/",
        ] {
            assert!(!super::blocked(u));
        }
    }
}
