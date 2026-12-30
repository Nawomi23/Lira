use super::*;
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
const WEB_LINK: usize = 0x4c495241;
const LOCAL_DOCUMENT: usize = 0x4c495242;
const MAX_BYTES: usize = 32768;
pub fn parse(input: &str) -> Option<String> {
    if input.len() > MAX_BYTES
        || input.contains(['"', '\\'])
        || input.chars().any(|c| c.is_control())
        || !model::allowed(input)
    {
        return None;
    }
    let url = url::Url::parse(input).ok()?.to_string();
    (url.len() <= MAX_BYTES).then_some(url)
}
pub unsafe fn forward(hwnd: HWND, url: &str) -> bool {
    let packet = COPYDATASTRUCT {
        dwData: if url.starts_with("file:///") {
            LOCAL_DOCUMENT
        } else {
            WEB_LINK
        },
        cbData: url.len() as u32,
        lpData: url.as_ptr() as *mut _,
    };
    let mut result = 0;
    SendMessageTimeoutW(
        hwnd,
        WM_COPYDATA,
        0,
        (&packet as *const COPYDATASTRUCT) as isize,
        SMTO_ABORTIFHUNG | SMTO_BLOCK,
        5000,
        &mut result,
    ) != 0
        && result == 1
}
pub unsafe fn receive(lp: isize) -> Option<String> {
    let packet = (lp as *const COPYDATASTRUCT).as_ref()?;
    if !matches!(packet.dwData, WEB_LINK | LOCAL_DOCUMENT)
        || !(1..=MAX_BYTES).contains(&(packet.cbData as usize))
        || packet.lpData.is_null()
    {
        return None;
    }
    let bytes = std::slice::from_raw_parts(packet.lpData.cast::<u8>(), packet.cbData as usize);
    let input = std::str::from_utf8(bytes).ok()?;
    if packet.dwData == LOCAL_DOCUMENT {
        documents::resolve(input)
    } else {
        parse(input)
    }
}
#[test]
fn accepts_only_web_links() {
    for bad in [
        "javascript:alert(1)",
        "file:///c:/tmp/index.html",
        "--preview",
        "https://name:pass@example.org",
        "https://example.org/\n",
        "https://example.org/\" --preview",
    ] {
        assert!(parse(bad).is_none())
    }
    assert_eq!(
        parse("https://example.org/a?x=1&y=2#link").as_deref(),
        Some("https://example.org/a?x=1&y=2#link")
    );
    assert!(parse("http://example.org/путь").is_some());
}
