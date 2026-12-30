#![windows_subsystem = "windows"]
mod files;
#[cfg(not(test))]
mod registration;
#[cfg(test)]
mod tests;
mod ui;
use files::{Plan, Progress};
use std::{
    fs,
    path::{Path, PathBuf},
};
use windows::{
    core::{Interface, GUID, HSTRING},
    Win32::{
        System::Com::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};
type Res<T> = Result<T, Box<dyn std::error::Error>>;

unsafe fn refresh_icon(path: &Path) {
    let name = HSTRING::from(path.as_os_str());
    SHChangeNotify(
        SHCNE_UPDATEITEM,
        SHCNF_PATHW,
        Some(name.as_ptr().cast()),
        None,
    );
}

unsafe fn known(folder: &GUID) -> Res<PathBuf> {
    let path = SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, None)?;
    let pathstr = path.to_string();
    CoTaskMemFree(Some(path.0.cast()));
    Ok(PathBuf::from(pathstr?))
}
unsafe fn link(dir: &Path, exe: &Path) -> Res<()> {
    fs::create_dir_all(dir)?;
    let dest = dir.join("Lira.lnk");
    let old = dir.join("Лира.lnk");
    let migrate = !dest.exists() && old.is_file();
    let item: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
    let file: IPersistFile = item.cast()?;
    if dest.exists() || migrate {
        let source = if migrate { &old } else { &dest };
        file.Load(&HSTRING::from(source.as_os_str()), STGM_READ)?;
        let mut path = vec![0u16; 32768];
        item.GetPath(&mut path, std::ptr::null_mut(), 0)?;
        let end = path.iter().position(|&n| n == 0).unwrap_or(path.len());
        let target = PathBuf::from(String::from_utf16_lossy(&path[..end]));
        if target != exe
            && !target
                .to_string_lossy()
                .eq_ignore_ascii_case(&exe.to_string_lossy())
        {
            return Err("Ярлык с таким именем уже занят.".into());
        }
    } else {
        item.SetPath(&HSTRING::from(exe.as_os_str()))?;
        item.SetWorkingDirectory(&HSTRING::from(exe.parent().unwrap().as_os_str()))?;
    }
    item.SetDescription(&HSTRING::from("Lira — браузер с рабочими пространствами"))?;
    item.SetIconLocation(
        &HSTRING::from(exe.with_file_name(FILES[0].0).as_os_str()),
        0,
    )?;
    file.Save(&HSTRING::from(dest.as_os_str()), true)?;
    if migrate {
        fs::remove_file(old)?;
    }
    refresh_icon(&dest);
    Ok(())
}
const FILES: [(&str, &[u8]); 5] = [
    (
        "Lira-1.11.1.ico",
        include_bytes!(concat!(env!("OUT_DIR"), "/Lira-1.11.1.ico")),
    ),
    ("Lira.exe", include_bytes!("../../release/Lira.exe")),
    (
        "WebView2Loader.dll",
        include_bytes!("../../release/WebView2Loader.dll"),
    ),
    (
        "Инструкция.txt",
        include_bytes!("../../release/Инструкция.txt"),
    ),
    ("Licenses.txt", include_bytes!("../../release/Licenses.txt")),
];

const VERSION: &str = env!("CARGO_PKG_VERSION");
struct Com;
impl Com {
    fn new() -> Res<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        }
        Ok(Self)
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

unsafe fn choose(
    owner: windows::Win32::Foundation::HWND,
) -> windows::core::Result<Option<PathBuf>> {
    let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
    dialog.SetOptions(
        dialog.GetOptions()?
            | FOS_PICKFOLDERS
            | FOS_FORCEFILESYSTEM
            | FOS_PATHMUSTEXIST
            | FOS_DONTADDTORECENT,
    )?;
    dialog.SetTitle(&HSTRING::from("Выберите папку для установки Lira"))?;
    if let Err(e) = dialog.Show(Some(owner)) {
        if e.code().0 as u32 == 0x800704c7 {
            return Ok(None);
        }
        return Err(e);
    }
    let raw = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
    let path = raw.to_string();
    CoTaskMemFree(Some(raw.0.cast()));
    let mut folder = PathBuf::from(path?);
    if !folder
        .file_name()
        .is_some_and(|p| p.eq_ignore_ascii_case("Lira"))
    {
        folder.push("Lira");
    }
    Ok(Some(folder))
}

fn run(plan: &Plan, mut send: impl FnMut(Progress)) -> Result<String, String> {
    let _com = Com::new().map_err(|e| e.to_string())?;
    files::install(plan, &mut send)?;
    send(Progress::Links);
    let exe = plan.root.join("Lira.exe");
    unsafe {
        refresh_icon(&exe);
    }
    let mut warnings = Vec::new();
    #[cfg(not(test))]
    if registration::register(&exe).is_err() {
        warnings.push("Не удалось добавить Lira в список приложений по умолчанию.".to_string());
    }
    for (enabled, folder, label) in [
        (plan.desktop, &FOLDERID_Desktop, "на рабочем столе"),
        (plan.start, &FOLDERID_Programs, "в меню «Пуск»"),
    ] {
        if enabled && unsafe { known(folder).and_then(|d| link(&d, &exe)) }.is_err() {
            warnings.push(format!("Не удалось создать ярлык {label}."));
        }
    }
    Ok(warnings.join(" "))
}
fn main() {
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
    let quiet = std::env::args_os().any(|a| a == "--install-only");
    let result = Plan::discover().and_then(|p| {
        if quiet {
            run(&p, |_| {}).and_then(|m| if m.is_empty() { Ok(()) } else { Err(m) })
        } else {
            ui::start(p)
        }
    });
    if let Err(msg) = result {
        if !quiet {
            unsafe {
                MessageBoxW(
                    None,
                    &HSTRING::from(msg),
                    &HSTRING::from("Установка Lira"),
                    MB_ICONERROR,
                );
            }
        }
        std::process::exit(1)
    }
}
