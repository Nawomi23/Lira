use super::model;
use windows_sys::Win32::{
    Foundation::*,
    System::{DataExchange::*, Memory::*},
};
struct Clipboard;
impl Drop for Clipboard {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}
pub unsafe fn read(window: HWND) -> Option<String> {
    if OpenClipboard(window) == 0 {
        return None;
    }
    let _guard = Clipboard;
    let v = GetClipboardData(13);
    if v.is_null() {
        return None;
    }
    let n = GlobalSize(v) / 2;
    if n == 0 || n > 4_000_000 {
        return None;
    }
    let p = GlobalLock(v);
    if p.is_null() {
        return None;
    }
    let chars = std::slice::from_raw_parts(p as *const u16, n);
    let end = chars.iter().position(|&x| x == 0).unwrap_or(n);
    let text = String::from_utf16_lossy(&chars[..end]);
    GlobalUnlock(v);
    Some(text)
}
pub unsafe fn write(window: HWND, s: &str) -> bool {
    if s.is_empty() || OpenClipboard(window) == 0 {
        return false;
    }
    let _guard = Clipboard;
    let w = super::wide(s);
    let v = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2);
    if v.is_null() {
        return false;
    }
    let p = GlobalLock(v);
    if p.is_null() {
        GlobalFree(v);
        return false;
    }
    std::ptr::copy_nonoverlapping(w.as_ptr(), p as *mut u16, w.len());
    GlobalUnlock(v);
    if EmptyClipboard() == 0 || SetClipboardData(13, v).is_null() {
        GlobalFree(v);
        return false;
    }
    true
}
pub fn parse(input: &str, space: &model::Space) -> Vec<String> {
    let mut urls = vec![];
    let mut seen: std::collections::HashSet<_> =
        space.tabs.iter().map(|t| t.link.url.clone()).collect();
    for s in input.split_whitespace() {
        if s.len() > 32768 || !model::allowed(s) {
            continue;
        }
        if let Ok(url) = url::Url::parse(s) {
            let link = url.to_string();
            if seen.insert(link.clone()) {
                urls.push(link);
            }
        }
    }
    urls
}
#[test]
fn import_urls() {
    let m = model::Session::default();
    let v=parse("https://example.org\nhttps://example.org/ javascript:bad\nfile:///path \nhttps://second.org/work",m.here());
    assert_eq!(v, vec!["https://example.org/", "https://second.org/work"]);
}
