use super::{FILES, VERSION};
use std::{
    fs, io,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};
#[derive(Clone)]
pub struct Plan {
    pub root: PathBuf,
    pub previous: Option<String>,
    pub desktop: bool,
    pub start: bool,
    pub base: PathBuf,
}
pub enum Progress {
    Check,
    Copy(usize),
    Verify,
    Links,
    Finish(Result<String, String>),
}

fn local(path: &Path) -> bool {
    path.is_absolute()
        && !path.to_string_lossy().starts_with("\\")
        && !path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
}
fn version(root: &Path) -> Option<String> {
    let s = fs::read_to_string(root.join("Инструкция.txt")).ok()?;
    let mut fields = s.lines().next()?.split('/').map(str::trim);
    let brand = fields.next()?.trim_start_matches('\u{feff}');
    if !brand.eq_ignore_ascii_case("Lira") && brand.to_uppercase() != "ЛИРА" {
        return None;
    }
    let v = fields.next()?;
    (!v.is_empty() && v.len() <= 16 && v.split('.').all(|n| n.parse::<u16>().is_ok()))
        .then(|| v.to_owned())
}
fn key(v: &str) -> [u16; 3] {
    let mut k = [0; 3];
    for (x, p) in k.iter_mut().zip(v.split('.')) {
        *x = p.parse().unwrap_or_default()
    }
    k
}
fn replaces_legacy_release(previous: &str) -> bool {
    VERSION == "1.4"
        && matches!(
            previous,
            "1.8.1" | "1.10.5" | "1.10.6" | "1.10.7" | "1.10.8" | "1.10.9" | "1.11.0" | "1.11.1"
        )
}
impl Plan {
    pub fn discover() -> Result<Self, String> {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| local(p))
            .ok_or("Не удалось найти локальную папку пользователя.")?;
        Ok(Self::at(base))
    }
    pub(super) fn at(base: PathBuf) -> Self {
        let root = fs::read_to_string(base.join("LiraSetup").join("location.txt"))
            .ok()
            .map(PathBuf::from)
            .filter(|p| local(p) && version(p).is_some())
            .unwrap_or_else(|| base.join("Programs").join("Lira"));
        let previous = version(&root);
        Self {
            root,
            previous,
            desktop: true,
            start: true,
            base,
        }
    }
    pub fn mode(&self) -> &'static str {
        match self.previous.as_deref() {
            Some(v) if key(v) == key(VERSION) => "Переустановить",
            Some(_) => "Обновить",
            None => "Установить",
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        if !local(&self.root)
            || !self
                .root
                .file_name()
                .is_some_and(|p| p.eq_ignore_ascii_case("Lira"))
        {
            return Err("Выберите папку на локальном диске.".into());
        }
        let normalized = |p: &Path| p.to_string_lossy().replace('/', "\\").to_lowercase();
        let profile = normalized(&self.base.join("Lira"));
        let target = normalized(&self.root);
        if target == profile
            || target.starts_with(&format!("{profile}\\"))
            || self.root.join("session.json").exists()
        {
            return Err("Здесь хранятся данные профиля. Выберите другую папку.".into());
        }
        if let Ok(meta) = fs::symlink_metadata(&self.root) {
            if !meta.is_dir() || meta.file_attributes() & 0x400 != 0 {
                return Err("Выберите обычную папку на локальном диске.".into());
            }
            if let Some(v) = version(&self.root) {
                if key(&v) > key(VERSION) && !replaces_legacy_release(&v) {
                    return Err(format!(
                        "Уже установлена более новая версия {v}. Понижение версии отменено."
                    ));
                }
            } else if fs::read_dir(&self.root).map_err(problem)?.next().is_some() {
                return Err("Папка уже занята. Выберите другую папку для установки.".into());
            }
        }
        Ok(())
    }
}
fn problem(e: io::Error) -> String {
    match e.raw_os_error() {
        Some(32 | 33 | 1224) => {
            "Файлы используются. Закройте все окна Lira и повторите попытку.".into()
        }
        Some(5) => "Нет доступа к файлам. Закройте Lira и проверьте права на папку.".into(),
        Some(112 | 39) => {
            "Недостаточно места на диске. Освободите место и повторите попытку.".into()
        }
        _ => format!("Не удалось записать файлы. {e}"),
    }
}
pub fn install(plan: &Plan, send: &mut impl FnMut(Progress)) -> Result<(), String> {
    send(Progress::Check);
    plan.validate()?;
    fs::create_dir_all(&plan.root).map_err(problem)?;
    let stage = plan.root.join(format!(".setup-{}", std::process::id()));
    fs::create_dir(&stage).map_err(problem)?;
    let mut saved = Vec::new();
    let mut changed = Vec::new();
    let result = (|| -> io::Result<()> {
        for (i, &(name, bytes)) in FILES.iter().enumerate() {
            let dest = plan.root.join(name);
            if let Ok(meta) = fs::symlink_metadata(&dest) {
                if !meta.is_file() || meta.file_attributes() & 0x400 != 0 {
                    return Err(io::Error::other("Недопустимый тип файла."));
                }
                if meta.len() == bytes.len() as u64 && fs::read(&dest)? == bytes {
                    send(Progress::Copy(i + 1));
                    continue;
                }
            }
            let tmp = stage.join(name);
            fs::write(&tmp, bytes)?;
            if fs::read(&tmp)? != bytes {
                return Err(io::Error::other("Не удалось проверить копию файла."));
            }
            changed.push((tmp, dest));
            send(Progress::Copy(i + 1));
        }
        // Replace the executable first. A running browser must never be
        // left with new supporting files when Windows locks its executable.
        changed.sort_by_key(|(_, p)| !p.ends_with("Lira.exe"));
        for (i, (tmp, dest)) in changed.iter().enumerate() {
            let backup = if dest.try_exists()? {
                let b = stage.join(format!("old-{i}"));
                fs::copy(dest, &b)?;
                Some(b)
            } else {
                None
            };
            fs::rename(tmp, dest)?;
            saved.push((backup, dest.clone()));
        }
        send(Progress::Verify);
        for (name, bytes) in FILES {
            if fs::read(plan.root.join(name))? != bytes {
                return Err(io::Error::other(
                    "Проверка установленных файлов не пройдена.",
                ));
            }
        }
        if plan.root != plan.base.join("Programs").join("Lira") {
            let settings = plan.base.join("LiraSetup");
            fs::create_dir_all(&settings)?;
            let temp = settings.join(format!("location-{}.tmp", std::process::id()));
            let mut file = fs::File::create_new(&temp)?;
            use io::Write;
            let written = file.write_all(plan.root.to_string_lossy().as_bytes());
            drop(file);
            if let Err(e) = written.and_then(|_| fs::rename(&temp, settings.join("location.txt"))) {
                let _ = fs::remove_file(temp);
                return Err(e);
            }
        }
        Ok(())
    })();
    if result.is_err() {
        let mut failed = false;
        for (old, dest) in saved.into_iter().rev() {
            let r = if let Some(b) = old {
                fs::rename(b, dest)
            } else {
                fs::remove_file(dest)
            };
            failed |= r.is_err();
        }
        if failed {
            return Err(format!(
                "Не все файлы удалось восстановить. Резервные копии в {}",
                stage.display()
            ));
        }
    }
    // Only the newly created private staging directory is disposable.
    let _ = fs::remove_dir_all(&stage);
    result.map_err(problem)
}
