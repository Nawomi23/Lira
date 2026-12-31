use super::*;
use std::os::windows::fs::OpenOptionsExt;
struct TestDir(PathBuf);
impl TestDir {
    fn new(name: &str) -> Self {
        let d = std::env::temp_dir().join(format!("LiraTest-{name}-{}", std::process::id()));
        fs::create_dir(&d).unwrap();
        Self(d)
    }
    fn plan(&self) -> Plan {
        Plan {
            base: self.0.clone(),
            root: self.0.join("Programs/Lira"),
            previous: None,
            desktop: false,
            start: false,
        }
    }
}
impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn first_install_update_repair_preserves_profile() {
    let tmp = TestDir::new("first");
    let p = tmp.plan();
    let data = p.base.join("Lira");
    fs::create_dir(&data).unwrap();
    let session = data.join("session.json");
    fs::write(&session, "do not overwrite").unwrap();
    assert_eq!(p.mode(), "Установить");
    run(&p, |_| {}).unwrap();
    for (name, bytes) in FILES {
        assert_eq!(fs::read(p.root.join(name)).unwrap().as_slice(), bytes)
    }
    fs::write(p.root.join("Инструкция.txt"), "ЛИРА / 1.8.1 / Windows x64").unwrap();
    fs::write(p.root.join("Lira.exe"), "old executable").unwrap();
    let old = files::Plan::at(p.base.clone());
    assert_eq!(old.mode(), "Обновить");
    run(&p, |_| {}).unwrap();
    assert_eq!(Plan::at(p.base.clone()).mode(), "Переустановить");
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(p.root.join("Lira.exe"))
        .unwrap();
    run(&p, |_| {}).unwrap();
    drop(held);
    assert_eq!(fs::read_to_string(session).unwrap(), "do not overwrite");
}
#[test]
fn rollback_if_second_file_locked() {
    let tmp = TestDir::new("rollback");
    let p = tmp.plan();
    run(&p, |_| {}).unwrap();
    let first = p.root.join("Lira.exe");
    let second = p.root.join("WebView2Loader.dll");
    fs::write(&first, "old exe").unwrap();
    fs::write(&second, "old dll").unwrap();
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&second)
        .unwrap();
    let error = run(&p, |_| {}).unwrap_err();
    assert!(error.contains("Закройте"), "{error}");
    assert_eq!(fs::read_to_string(&first).unwrap(), "old exe");
    assert_eq!(fs::read_to_string(&second).unwrap(), "old dll");
    drop(held);
    run(&p, |_| {}).unwrap();
    assert_eq!(fs::read(&first).unwrap().len(), FILES[1].1.len());
}
#[test]
fn release_number_transition() {
    let tmp = TestDir::new("renumber");
    let p = tmp.plan();
    fs::create_dir_all(&p.root).unwrap();
    for previous in ["1.10.9", "1.11.0", "1.11.1"] {
        fs::write(
            p.root.join("Инструкция.txt"),
            format!("Lira / {previous} / Windows x64"),
        )
        .unwrap();
        let next = Plan::at(p.base.clone());
        next.validate().unwrap();
        assert_eq!(next.mode(), "Обновить");
    }
    run(&p, |_| {}).unwrap();
    assert_eq!(Plan::at(p.base.clone()).mode(), "Переустановить");
    fs::write(p.root.join("Инструкция.txt"), "Lira / 1.12.0 / Windows x64").unwrap();
    assert!(p.validate().is_err());
}
#[test]
fn reject_unrelated_folder_profile_and_downgrade() {
    let tmp = TestDir::new("guards");
    let mut p = tmp.plan();
    let folder = p.root.clone();
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("unrelated"), "content").unwrap();
    assert!(p.validate().is_err());
    fs::write(folder.join("Инструкция.txt"), "ЛИРА / 9.0.0 / Windows x64").unwrap();
    assert!(p.validate().is_err());
    p.root = p.base.join("Lira");
    assert!(p.validate().is_err());
}
#[test]
fn custom_location_and_real_shortcut_in_temporary_directory() {
    let tmp = TestDir::new("path");
    let mut p = tmp.plan();
    p.root = p.base.join("Другая папка/Lira");
    assert!(run(&p, |_| {}).unwrap().is_empty());
    assert_eq!(Plan::at(p.base.clone()).root, p.root);
    let _co = Com::new().unwrap();
    let exe = p.root.join("Lira.exe");
    let folder = p.base.join("links");
    unsafe {
        link(&folder, &exe).unwrap();
        fs::rename(folder.join("Lira.lnk"), folder.join("Лира.lnk")).unwrap();
        link(&folder, &exe).unwrap();
        assert!(link(&folder, &p.root.join("Other.exe")).is_err());
    }
    assert!(folder.join("Lira.lnk").exists());
    assert!(!folder.join("Лира.lnk").exists());
}
