//! Best-effort read of this profile's WebView2 icon cache. No network lookups.
use std::{
    collections::HashMap,
    ffi::{c_char, c_void, CString},
    path::Path,
    ptr::null_mut,
};
type Handle = *mut c_void;
#[link(name = "winsqlite3", kind = "raw-dylib")]
extern "C" {
    fn sqlite3_open_v2(file: *const c_char, db: *mut Handle, flags: i32, vfs: *const c_char)
        -> i32;
    fn sqlite3_prepare_v2(
        db: Handle,
        sql: *const c_char,
        n: i32,
        s: *mut Handle,
        tail: *mut *const c_char,
    ) -> i32;
    fn sqlite3_step(s: Handle) -> i32;
    fn sqlite3_column_int64(s: Handle, col: i32) -> i64;
    fn sqlite3_column_bytes(s: Handle, col: i32) -> i32;
    fn sqlite3_column_blob(s: Handle, col: i32) -> *const u8;
    fn sqlite3_finalize(s: Handle) -> i32;
    fn sqlite3_close(db: Handle) -> i32;
}
struct Db(Handle);
impl Drop for Db {
    fn drop(&mut self) {
        unsafe {
            sqlite3_close(self.0);
        }
    }
}
struct Statement(Handle);
impl Drop for Statement {
    fn drop(&mut self) {
        unsafe {
            sqlite3_finalize(self.0);
        }
    }
}
impl Statement {
    fn bytes(&self, index: i32, max: usize) -> Option<&[u8]> {
        unsafe {
            let data = sqlite3_column_blob(self.0, index);
            let len = sqlite3_column_bytes(self.0, index) as usize;
            if data.is_null() || len == 0 || len > max {
                return None;
            }
            Some(std::slice::from_raw_parts(data, len))
        }
    }
}
// Chromium keeps download records alongside history. Only fetch the display
// fields from the current profile, without importing URLs or keeping a second log.
pub fn recent_downloads(dir: &Path) -> Option<Vec<super::downloads::Entry>> {
    let file = dir.join("Web/EBWebView/Default/History");
    if !file.try_exists().ok()? {
        return Some(Vec::new());
    }
    let path = CString::new(file.to_string_lossy().as_bytes()).ok()?;
    let sql=c"SELECT target_path,start_time,received_bytes,total_bytes,state FROM downloads WHERE target_path != '' ORDER BY start_time DESC,id DESC LIMIT 50";
    unsafe {
        let mut db = Db(null_mut());
        if sqlite3_open_v2(path.as_ptr(), &mut db.0, 1, std::ptr::null()) != 0 {
            return None;
        }
        let mut s = Statement(null_mut());
        if sqlite3_prepare_v2(db.0, sql.as_ptr(), -1, &mut s.0, null_mut()) != 0 {
            return None;
        }
        let mut out = Vec::new();
        loop {
            match sqlite3_step(s.0) {
                101 => return Some(out),
                100 => {
                    let Some(name) = s
                        .bytes(0, 131072)
                        .and_then(|b| std::str::from_utf8(b).ok())
                        .and_then(|p| Path::new(p).file_name())
                        .and_then(|s| s.to_str())
                    else {
                        continue;
                    };
                    let val = |i| sqlite3_column_int64(s.0, i);
                    out.push(super::downloads::Entry::new(
                        name,
                        val(1),
                        val(2),
                        val(3),
                        val(4),
                    ));
                }
                _ => return None,
            }
        }
    }
}
pub fn origin(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") || !parsed.has_host() {
        return None;
    }
    Some(parsed.origin().ascii_serialization())
}
pub fn valid_png(b: &[u8]) -> bool {
    b.len() >= 33
        && b.len() <= 256 * 1024
        && b.starts_with(b"\x89PNG\r\n\x1a\n")
        && &b[12..16] == b"IHDR"
        && [16, 20]
            .iter()
            .all(|&i| (1..=512).contains(&u32::from_be_bytes(b[i..i + 4].try_into().unwrap())))
}
pub type Images = HashMap<String, Vec<u8>>;
pub fn cached(dir: &Path) -> Images {
    let mut out = Images::new();
    let file = dir.join("Web/EBWebView/Default/Favicons");
    if !file.is_file() {
        return out;
    }
    let Ok(path) = CString::new(file.to_string_lossy().as_bytes()) else {
        return out;
    };
    let sql=c"SELECT m.page_url,b.image_data FROM icon_mapping AS m JOIN favicon_bitmaps AS b ON b.icon_id=m.icon_id WHERE b.width BETWEEN 1 AND 512 AND b.height BETWEEN 1 AND 512 AND length(b.image_data) <= 262144 ORDER BY m.id DESC,abs(b.width-32) LIMIT 4096";
    unsafe {
        let mut db = Db(null_mut());
        // SQLITE_OPEN_READONLY. An incompatible schema or busy database just skips the cache.
        if sqlite3_open_v2(path.as_ptr(), &mut db.0, 1, std::ptr::null()) != 0 {
            return out;
        }
        let mut s = Statement(null_mut());
        if sqlite3_prepare_v2(db.0, sql.as_ptr(), -1, &mut s.0, null_mut()) != 0 {
            return out;
        }
        let mut total = 0;
        while out.len() < 800 && total < 8 * 1024 * 1024 && sqlite3_step(s.0) == 100 {
            let Some(key) = s
                .bytes(0, 32768)
                .and_then(|b| std::str::from_utf8(b).ok())
                .and_then(origin)
            else {
                continue;
            };
            if out.contains_key(&key) {
                continue;
            }
            if let Some(data) = s.bytes(1, 262144).filter(|b| valid_png(b)) {
                total += data.len();
                out.insert(key, data.to_vec());
            }
        }
    }
    out
}
use super::web::Favicon;
use std::{cell::RefCell, rc::Rc};
#[derive(Default)]
pub struct Cache {
    bytes: Images,
    decoded: RefCell<HashMap<String, Rc<Favicon>>>,
}
impl Cache {
    pub fn load(dir: &Path) -> Self {
        Self {
            bytes: cached(dir),
            ..Self::default()
        }
    }
    pub fn remember(&self, key: String, image: Rc<Favicon>) {
        let mut map = self.decoded.borrow_mut();
        if map.len() >= 160 && !map.contains_key(&key) {
            if let Some(old) = map.keys().next().cloned() {
                map.remove(&old);
            }
        }
        map.insert(key, image);
    }
    pub fn get(&self, url: &str) -> Option<Rc<Favicon>> {
        let key = origin(url)?;
        if let Some(img) = self.decoded.borrow().get(&key) {
            return Some(img.clone());
        }
        let bytes = self.bytes.get(&key)?;
        let img = Rc::new(unsafe { Favicon::png(bytes)? });
        self.remember(key, img.clone());
        Some(img)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys() {
        assert_eq!(
            origin("https://rust-lang.org/docs?a=b").as_deref(),
            Some("https://rust-lang.org")
        );
        assert_ne!(origin("http://x.test"), origin("https://x.test"));
        assert!(!valid_png(&[0; 48]));
    }
    #[test]
    #[ignore = "Read-only audit of current Lira profile; emits counts only"]
    fn audit_icons() {
        let dir = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("Lira");
        let images = cached(&dir);
        let m = crate::model::Session::load(&dir);
        let hits = m
            .history
            .iter()
            .filter(|l| origin(&l.url).is_some_and(|k| images.contains_key(&k)))
            .count();
        eprintln!(
            "{} cached origins, {} of {} history entries covered",
            images.len(),
            hits,
            m.history.len()
        );
    }
}
