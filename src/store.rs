//! Chrome Web Store downloads, verification, staging and explicit user approval.
use base64::{engine::general_purpose::STANDARD, Engine};
use p256::ecdsa::signature::DigestVerifier;
use prost::Message;
use rsa::pkcs8::DecodePublicKey;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
};
type Res<T> = Result<T, &'static str>;
const BAD: &str = "Не удалось подтвердить подписи или идентификатор пакета Chrome Web Store.";
const ZIP: &str = "Недопустимый или слишком большой архив расширения.";
const IO: &str = "Не удалось сохранить файлы расширения.";
// Production Chrome Web Store publisher SPKI digest from Chromium components/crx_file/crx_verifier.cc.
const STORE: [u8; 32] = [
    0x61, 0xf7, 0xf2, 0xa6, 0xbf, 0xcf, 0x74, 0xcd, 0x0b, 0xc1, 0xfe, 0x24, 0x97, 0xcc, 0x9b, 0x04,
    0x25, 0x4c, 0x65, 0x8f, 0x79, 0xf2, 0x14, 0x53, 0x92, 0x86, 0x7e, 0xa8, 0x36, 0x63, 0x67, 0xcf,
];
#[derive(Clone, PartialEq, Message)]
struct Proof {
    #[prost(bytes = "vec", tag = "1")]
    key: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    signature: Vec<u8>,
}
#[derive(Clone, PartialEq, Message)]
struct Header {
    #[prost(message, repeated, tag = "2")]
    rsa: Vec<Proof>,
    #[prost(message, repeated, tag = "3")]
    ec: Vec<Proof>,
    #[prost(bytes = "vec", tag = "10000")]
    signed: Vec<u8>,
}
#[derive(Clone, PartialEq, Message)]
struct Signed {
    #[prost(bytes = "vec", tag = "1")]
    id: Vec<u8>,
}
fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|c| matches!(c, b'a'..=b'p'))
}
pub fn listing(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok()?;
    if u.scheme() != "https"
        || u.host_str() != Some("chromewebstore.google.com")
        || u.port().is_some()
        || u.password().is_some()
        || !u.username().is_empty()
    {
        return None;
    }
    let mut parts = u.path().trim_end_matches('/').split('/');
    if parts.next() != Some("") || parts.next() != Some("detail") {
        return None;
    }
    let id = parts.next_back()?;
    (parts.count() <= 1 && valid_id(id)).then(|| id.into())
}
fn encode(b: &[u8]) -> String {
    b.iter()
        .flat_map(|b| [b >> 4, b & 15])
        .map(|n| (n + b'a') as char)
        .collect()
}
fn verify<'a>(data: &'a [u8], id: &str) -> Res<(&'a [u8], String)> {
    if !valid_id(id) || data.len() < 16 || &data[..8] != b"Cr24\x03\0\0\0" {
        return Err(BAD);
    }
    let n = u32::from_le_bytes(data[8..12].try_into().unwrap()) as usize;
    if n > 1024 * 1024 || n + 16 > data.len() {
        return Err(BAD);
    }
    let header = Header::decode(&data[12..12 + n]).map_err(|_| BAD)?;
    let archive = &data[12 + n..];
    if !archive.starts_with(b"PK\x03\x04") || header.rsa.len() + header.ec.len() > 8 {
        return Err(BAD);
    }
    let signed = Signed::decode(header.signed.as_slice()).map_err(|_| BAD)?;
    if encode(&signed.id) != id {
        return Err(BAD);
    }
    let mut sha = Sha256::new();
    sha.update(b"CRX3 SignedData\0");
    sha.update((header.signed.len() as u32).to_le_bytes());
    sha.update(&header.signed);
    sha.update(archive);
    let mut publisher = false;
    let mut developer = None;
    for (rsa, p) in header
        .rsa
        .iter()
        .map(|p| (true, p))
        .chain(header.ec.iter().map(|p| (false, p)))
    {
        if rsa {
            let k = rsa::PublicKey::from_public_key_der(&p.key).map_err(|_| BAD)?;
            k.verify(
                rsa::pkcs1v15::Pkcs1v15Sign::new::<Sha256>(),
                &sha.clone().finalize(),
                &p.signature,
            )
            .map_err(|_| BAD)?;
        } else {
            let k = p256::ecdsa::VerifyingKey::from_public_key_der(&p.key).map_err(|_| BAD)?;
            k.verify_digest(
                |state: &mut Sha256| {
                    *state = sha.clone();
                    Ok(())
                },
                &p256::ecdsa::Signature::from_der(&p.signature).map_err(|_| BAD)?,
            )
            .map_err(|_| BAD)?;
        }
        let fp = Sha256::digest(&p.key);
        if fp[..] == STORE {
            publisher = true
        }
        if fp[..16] == signed.id[..] {
            developer = Some(STANDARD.encode(&p.key))
        }
    }
    if !publisher {
        return Err(BAD);
    }
    Ok((archive, developer.ok_or(BAD)?))
}
fn safe(name: &str) -> bool {
    if name.len() > 512 || name.contains(['\\', ':', '\0']) {
        return false;
    }
    name.strip_suffix('/').unwrap_or(name).split('/').all(|s| {
        let stem = s
            .split('.')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_uppercase();
        !s.is_empty()
            && !s.ends_with(['.', ' '])
            && !matches!(
                stem.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            )
            && !((stem.starts_with("COM") || stem.starts_with("LPT")) && stem.chars().count() == 4)
    })
}
pub struct Package {
    pub id: String,
    pub path: PathBuf,
    pub prompt: String,
    pub version: String,
    keep: bool,
}
impl Drop for Package {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
impl Package {
    pub fn commit(&mut self) {
        self.keep = true;
    }
}
fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .take(110)
        .collect()
}
fn read_json(p: &Path) -> Option<Value> {
    let bytes = fs::read(p).ok()?;
    serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)).ok()
}
pub fn stage(root: &Path, id: &str, data: &[u8]) -> Res<Package> {
    let (archive, key) = verify(data, id)?;
    let mut zip = zip::ZipArchive::new(Cursor::new(archive)).map_err(|_| ZIP)?;
    if zip.len() > 10000 {
        return Err(ZIP);
    }
    let base = root.join("Store");
    fs::create_dir_all(&base).map_err(|_| IO)?;
    let path = base.join(format!(
        "{}-{}",
        id,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| IO)?
            .as_nanos()
    ));
    fs::create_dir(&path).map_err(|_| IO)?;
    let mut pkg = Package {
        id: id.to_owned(),
        path,
        prompt: String::new(),
        version: String::new(),
        keep: false,
    };
    let mut budget = 192u64 * 1024 * 1024;
    for i in 0..zip.len() {
        let mut z = zip.by_index(i).map_err(|_| ZIP)?;
        let name = z.name().map_err(|_| ZIP)?;
        if !safe(name.as_ref())
            || z.is_symlink()
            || z.size() > budget
            || z.size() > 64 * 1024 * 1024
        {
            return Err(ZIP);
        }
        if z.is_dir() || name.starts_with("_metadata/") {
            continue;
        }
        let dst = pkg.path.join(z.enclosed_name().ok_or(ZIP)?);
        fs::create_dir_all(dst.parent().ok_or(ZIP)?).map_err(|_| IO)?;
        let mut out = fs::File::create_new(dst).map_err(|_| IO)?;
        let size = z.size();
        if std::io::copy(&mut z.by_ref().take(size + 1), &mut out).map_err(|_| ZIP)? != size {
            return Err(ZIP);
        }
        budget -= size;
    }
    let manifest = pkg.path.join("manifest.json");
    let mut m = read_json(&manifest).ok_or("Не удалось прочитать manifest.json.")?;
    if m["manifest_version"] != 3 || m.get("theme").is_some() || m.get("app").is_some() {
        return Err(
            "Поддерживаются только расширения Manifest V3. Темы и приложения установить нельзя.",
        );
    }
    if let Some(value) = m.get("key") {
        if value
            .as_str()
            .unwrap_or("")
            .split_whitespace()
            .collect::<String>()
            != key
        {
            return Err(BAD);
        }
    } else {
        m["key"] = Value::String(key);
        fs::write(&manifest, serde_json::to_vec(&m).map_err(|_| ZIP)?).map_err(|_| IO)?;
    }
    let mut name = clean(m["name"].as_str().ok_or(ZIP)?);
    if let Some(k) = name
        .strip_prefix("__MSG_")
        .and_then(|v| v.strip_suffix("__"))
    {
        for lang in ["ru", m["default_locale"].as_str().unwrap_or("en"), "en"] {
            if !lang.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                continue;
            }
            if let Some(v) = read_json(&pkg.path.join("_locales").join(lang).join("messages.json"))
            {
                if let Some(t) = v[k]["message"].as_str() {
                    name = clean(t);
                    break;
                }
            }
        }
    }
    pkg.version = clean(m["version"].as_str().ok_or(ZIP)?);
    let mut hosts = std::collections::BTreeSet::new();
    let list = |v: &Value| {
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_str())
            .map(clean)
            .collect::<Vec<_>>()
    };
    hosts.extend(list(&m["host_permissions"]));
    for script in m["content_scripts"].as_array().into_iter().flatten() {
        hosts.extend(list(&script["matches"]));
    }
    let sites = if hosts.len() > 6
        || hosts.iter().any(|h| {
            matches!(
                h.as_str(),
                "<all_urls>" | "*://*/*" | "https://*/*" | "http://*/*"
            )
        }) {
        "Широкий доступ к сайтам. Расширение может читать и менять содержимое страниц.".into()
    } else if hosts.is_empty() {
        "Постоянный доступ к сайтам не указан.".into()
    } else {
        format!(
            "Сайты ({}): {}",
            hosts.len(),
            hosts.into_iter().take(6).collect::<Vec<_>>().join(", ")
        )
    };
    let mut permissions = list(&m["permissions"]);
    permissions.extend(list(&m["optional_permissions"]));
    permissions.extend(list(&m["optional_host_permissions"]));
    let rights = if permissions.is_empty() {
        "нет".to_string()
    } else {
        permissions.join(", ")
    };
    pkg.prompt=format!("Установить «{}» в Lira?\nВерсия {}  ·  Chrome Web Store\n{}\n\n{}\n\nРазрешения, включая дополнительные:\n{}\n\nПодписи пакета проверены. Устанавливай только расширения, которым доверяешь. Некоторые функции Chrome в WebView2 недоступны.",name,pkg.version,id,sites,if rights.chars().count()>700{return Err("Слишком много разрешений для безопасного просмотра.")}else{rights});
    Ok(pkg)
}

pub fn download(id: &str) -> Res<Vec<u8>> {
    use super::wide;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Networking::WinHttp::*;
    if !valid_id(id) {
        return Err(BAD);
    }
    struct H(*mut std::ffi::c_void);
    impl Drop for H {
        fn drop(&mut self) {
            unsafe {
                if !self.0.is_null() {
                    WinHttpCloseHandle(self.0);
                }
            }
        }
    }
    let error = "Нет ответа от Chrome Web Store. Проверь подключение и повтори попытку.";
    unsafe {
        let session = H(WinHttpOpen(
            wide("Lira/1.11.1").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ));
        if session.0.is_null() {
            return Err(error);
        }
        WinHttpSetTimeouts(session.0, 6000, 8000, 10000, 18000);
        let host = H(WinHttpConnect(
            session.0,
            wide("clients2.google.com").as_ptr(),
            443,
            0,
        ));
        if host.0.is_null() {
            return Err(error);
        }
        let path=format!("/service/update2/crx?response=redirect&prodversion=145.0.0.0&acceptformat=crx3&x=id%3D{id}%26uc");
        let q = H(WinHttpOpenRequest(
            host.0,
            wide("GET").as_ptr(),
            wide(&path).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ));
        if q.0.is_null()
            || WinHttpSendRequest(q.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(q.0, null_mut()) == 0
        {
            return Err(error);
        }
        let mut status = 0u32;
        let mut size = 4;
        if WinHttpQueryHeaders(
            q.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut size,
            null_mut(),
        ) == 0
            || status != 200
        {
            return Err(
                "Магазин не выдал пакет. Проверь карточку расширения или повтори попытку позже.",
            );
        }
        let mut bytes = Vec::new();
        let mut buf = vec![0u8; 65536];
        loop {
            let mut n = 0;
            if WinHttpReadData(q.0, buf.as_mut_ptr().cast(), 65536, &mut n) == 0 {
                return Err(error);
            }
            if n == 0 {
                break;
            }
            if bytes.len() + n as usize > 48 * 1024 * 1024 {
                return Err("Пакет больше 48 МБ.");
            }
            bytes.extend_from_slice(&buf[..n as usize]);
        }
        Ok(bytes)
    }
}
use super::{privacy, wide, Action, App};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
pub type Pending = std::sync::mpsc::Receiver<Res<Package>>;
impl App {
    pub fn store_id(&self) -> Option<String> {
        listing(&self.model.current_tab().link.url)
    }
    pub fn store_target(&self) -> Option<String> {
        if self.panel == Action::Catalog {
            listing(self.query.trim())
        } else {
            self.store_id()
        }
    }
    pub fn has_store_id(&self, id: &str) -> bool {
        self.extensions.iter().any(|e| e.id == id)
    }
    pub unsafe fn begin_download(&mut self) {
        if self.store_job.is_some() || self.installing {
            return;
        }
        let Some(id) = self.store_target() else {
            return;
        };
        if self.has_store_id(&id) {
            self.action(Action::Extensions);
            return;
        }
        if self.profile().is_none() {
            self.need_profile = Some(Action::StoreInstall);
            self.ensure();
            return;
        }
        let dir = self.dir.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.store_job = Some(rx);
        if self.panel != Action::Catalog {
            self.pane(Action::None);
        } else {
            self.popup_layout();
        }
        self.say("Получаю пакет Chrome Web Store и проверяю подписи…");
        std::thread::spawn(move || {
            let _ = tx.send(download(&id).and_then(|b| stage(&dir, &id, &b)));
        });
        SetTimer(self.hwnd, 5, 120, None);
        self.redraw();
    }
    pub unsafe fn poll_download(&mut self) {
        let Some(job) = &self.store_job else { return };
        let msg = match job.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("Проверка прервана."),
            Ok(v) => v,
        };
        KillTimer(self.hwnd, 5);
        self.store_job = None;
        match msg {
            Err(e) => {
                self.say(e);
                if self.store_target().is_some() && !cfg!(feature = "smoke") {
                    MessageBoxW(
                        self.hwnd,
                        wide(e).as_ptr(),
                        wide("Lira · Chrome Web Store").as_ptr(),
                        MB_OK | MB_ICONWARNING,
                    );
                }
            }
            Ok(pkg) => {
                if self.store_target().as_ref() != Some(&pkg.id) || self.has_store_id(&pkg.id) {
                    self.say("Карточка изменилась. Установка отменена.");
                } else {
                    self.note.clear();
                    self.staged = Some(pkg);
                    if GetForegroundWindow() == self.hwnd && !cfg!(feature = "smoke") {
                        self.approve_store();
                    }
                }
            }
        }
        if self.panel == Action::Catalog {
            self.popup_layout();
        }
        self.redraw();
    }
    pub unsafe fn approve_store(&mut self) {
        let Some(package) = self.staged.take() else {
            return;
        };
        if self.store_target().as_ref() != Some(&package.id) || self.has_store_id(&package.id) {
            return;
        }
        if !self.confirm(&package.prompt) {
            self.say("Установка отменена");
            self.popup_layout();
            self.redraw();
            return;
        }
        self.start_install(package);
    }
    pub unsafe fn start_install(&mut self, package: Package) {
        if self
            .profile()
            .is_some_and(|p| privacy::install_store(&p, package).is_ok())
        {
            self.installing = true;
            self.say("Установка расширения…");
        } else {
            self.say("WebView2 не смог запустить установку");
        }
        self.redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DR: &str = "eimadpbcbfnmbkopoojfekhnkhdbieeh";
    #[test]
    fn store_urls_and_names() {
        assert_eq!(
            listing(&format!(
                "https://chromewebstore.google.com/detail/dark-reader/{DR}?hl=ru"
            ))
            .as_deref(),
            Some(DR)
        );
        for fake in [
            "http://chromewebstore.google.com",
            "https://chromewebstore.google.com.fake.net",
            "https://chromewebstore.google.com@else.co",
            "https://chromewebstore.google.com:404",
        ] {
            assert!(listing(&format!("{fake}/detail/x/{DR}")).is_none());
        }
        for path in [
            "..", "../x", "a/../b", "c:abc", "a//b", "a\\b", "/a", "aux.txt", "a. /b", "com2",
        ] {
            assert!(!safe(path));
        }
        assert!(safe("_locales/ru/messages.json"));
    }
    #[test]
    #[ignore = "Contacts Google to check a real store package without installing it"]
    fn store_online() {
        let bytes = download(DR).unwrap();
        let dir = std::env::temp_dir().join("LiraPackageTest");
        let pkg = stage(&dir, DR, &bytes).unwrap();
        println!("{}", pkg.prompt);
        let path = pkg.path.clone();
        drop(pkg);
        assert!(!path.exists());
        assert!(verify(&bytes, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa").is_err());
        let mut bad = bytes;
        let l = bad.len();
        bad[l - 5] ^= 1;
        assert!(verify(&bad, DR).is_err());
    }
}
