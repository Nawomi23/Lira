use std::{io, path::Path};
use windows_sys::Win32::{System::Registry::*, UI::Shell::*};

fn set(path: &str, name: &str, value: &str) -> io::Result<()> {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    let data = wide(value);
    unsafe {
        let mut key = std::ptr::null_mut();
        let code = RegCreateKeyW(HKEY_CURRENT_USER, wide(path).as_ptr(), &mut key);
        if code != 0 {
            return Err(io::Error::from_raw_os_error(code as i32));
        }
        let code = RegSetValueExW(
            key,
            wide(name).as_ptr(),
            0,
            REG_SZ,
            data.as_ptr().cast(),
            (data.len() * 2) as u32,
        );
        RegCloseKey(key);
        if code != 0 {
            return Err(io::Error::from_raw_os_error(code as i32));
        }
    }
    Ok(())
}

// Advertise the protocols handled by Lira. Only Windows and the user choose defaults.
pub fn register(exe: &Path) -> io::Result<()> {
    let exe = exe
        .to_str()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    let client = r"Software\Clients\StartMenuInternet\Lira";
    let cap = format!(r"{client}\Capabilities");
    let class = r"Software\Classes\LiraURL";
    let icon = format!("\"{exe}\",0");
    set(client, "", "Lira")?;
    set(&format!(r"{client}\DefaultIcon"), "", &icon)?;
    set(
        &format!(r"{client}\shell\open\command"),
        "",
        &format!("\"{exe}\""),
    )?;
    set(class, "", "Lira")?;
    set(class, "URL Protocol", "")?;
    set(&format!(r"{class}\DefaultIcon"), "", &icon)?;
    set(
        &format!(r"{class}\shell\open\command"),
        "",
        &format!("\"{exe}\" --open-url \"%1\""),
    )?;
    set(&format!(r"{class}\Application"), "ApplicationName", "Lira")?;
    set(&format!(r"{class}\Application"), "ApplicationIcon", &icon)?;
    set(&cap, "ApplicationName", "Lira")?;
    set(
        &cap,
        "ApplicationDescription",
        "Браузер с рабочими пространствами и локальными профилями",
    )?;
    set(&cap, "ApplicationIcon", &icon)?;
    set(&format!(r"{cap}\Startmenu"), "StartMenuInternet", "Lira")?;
    for scheme in ["http", "https"] {
        set(&format!(r"{cap}\URLAssociations"), scheme, "LiraURL")?;
    }
    set(r"Software\RegisteredApplications", "Lira", &cap)?;
    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED as i32,
            SHCNF_IDLIST,
            std::ptr::null(),
            std::ptr::null(),
        );
    }
    Ok(())
}
