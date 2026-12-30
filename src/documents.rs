use super::file_types::TYPES;
use std::path::{Component, Path, PathBuf, Prefix};
use url::Url;

fn supported(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|v| v.to_str()) else {
        return false;
    };
    TYPES
        .iter()
        .any(|(_, _, list)| list.iter().any(|item| item[1..].eq_ignore_ascii_case(ext)))
}

fn local_path(path: &Path) -> bool {
    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return false;
    };
    if !matches!(prefix.kind(), Prefix::Disk(_))
        || parts.next() != Some(Component::RootDir)
        || !supported(path)
    {
        return false;
    }
    parts.all(|component| {
        let Component::Normal(name) = component else {
            return false;
        };
        name.to_str().is_some_and(|s| {
            !s.contains([':', '"', '*', '?', '<', '>', '|'])
                && !s.ends_with([' ', '.'])
                && !s.chars().any(char::is_control)
        })
    })
}

// Parsing is independent of the disk. A deleted file must not invalidate a session.
pub fn path(input: &str) -> Option<PathBuf> {
    if !input.starts_with("file:///") || input.len() > 32768 {
        return None;
    }
    let uri = Url::parse(input).ok()?;
    if uri.host().is_some() || uri.query().is_some() {
        return None;
    }
    let path = uri.to_file_path().ok()?;
    local_path(&path).then_some(path)
}
pub fn open(file: &Path) -> Option<String> {
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    if !local_path(file) {
        return None;
    }
    let drive = super::wide(&file.to_str()?[..3]);
    // Removable, fixed, optical and RAM disks. Reject mapped network drives.
    if !matches!(unsafe { GetDriveTypeW(drive.as_ptr()) }, 2 | 3 | 5 | 6) {
        return None;
    }
    for parent in file
        .ancestors()
        .take_while(|p| p.parent().is_some())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        if std::fs::symlink_metadata(parent)
            .ok()?
            .file_type()
            .is_symlink()
        {
            return None;
        }
    }
    if !file.is_file() {
        return None;
    }
    let url = Url::from_file_path(file).ok()?.to_string();
    (url.len() <= 32768).then_some(url)
}
pub fn resolve(uri: &str) -> Option<String> {
    open(&path(uri)?)
}
pub fn matches(grant: &Option<PathBuf>, uri: &str) -> bool {
    grant
        .as_ref()
        .is_some_and(|known| path(uri).is_some_and(|p| p == *known))
}
pub unsafe fn pick(hwnd: windows_sys::Win32::Foundation::HWND) -> Option<String> {
    let mut filter = String::new();
    let patterns = |list: &[&str]| {
        list.iter()
            .map(|s| format!("*{s}"))
            .collect::<Vec<_>>()
            .join(";")
    };
    let all = TYPES
        .iter()
        .flat_map(|(_, _, exts)| exts.iter().copied())
        .collect::<Vec<_>>();
    filter.push_str(&format!(
        "Все поддерживаемые документы\0{}\0",
        patterns(&all)
    ));
    for (_, name, list) in TYPES {
        filter.push_str(&format!("{name}\0{}\0", patterns(list)));
    }
    super::start::pick_file(hwnd, "Открыть файл в Lira", &filter)
}
#[test]
fn document_paths() {
    for bad in [
        r"\\host\drive\a.html",
        r"\\?\C:\a.html",
        r"\\.\C:\a.svg",
        r"C:\a:stream.pdf",
        r"C:\a.html.exe",
        r"C:\..\a.html",
        r"a.mht",
        r"C:a.svg",
    ] {
        assert!(!local_path(Path::new(bad)), "{bad}");
    }
    for uri in [
        "https://example.org/a.pdf",
        "file://host/a.html",
        "file:///C:/test.exe",
        "file:///C:/x%3Ay.html",
        "file:///C:/x.pdf?query",
    ] {
        assert!(path(uri).is_none());
    }
    let grant = path("file:///C:/Folder/My%20%23file.PDF");
    assert!(matches(&grant, "file:///C:/Folder/My%20%23file.PDF#page=2"));
    assert!(!matches(&grant, "file:///C:/Folder/other.PDF"));
}
