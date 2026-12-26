use super::*;

const ID: &str = "0123456789abcdef0123456789abcdef";

struct Layout {
    data: PathBuf,
    assets: PathBuf,
    legacy: PathBuf,
    fixed: PathBuf,
}

fn layout(name: &str) -> Layout {
    let data = std::env::temp_dir().join(format!("skate-user-settings-{name}-{}", std::process::id())).join("data");
    let _ = std::fs::remove_dir_all(data.parent().unwrap());
    let install = data.join("installations").join(ID);
    let assets = install.join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    Layout { legacy: install.join("settings"), fixed: data.join("settings"), data, assets }
}

fn write(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn cleanup(l: &Layout) {
    let _ = std::fs::remove_dir_all(l.data.parent().unwrap());
}

#[test]
fn other_layouts_keep_the_folder_beside_the_assets() {
    let root = std::env::temp_dir().join("skate-user-settings-plain");
    assert_eq!(dir(&root.join("assets")), root.join("settings"));
    assert_eq!(migrate(&root.join("assets")), Ok(Migration::NotInstalled));
    let short = root.join("installations").join("abc").join("assets");
    assert_eq!(dir(&short), root.join("installations").join("abc").join("settings"));
}

#[test]
fn a_new_installation_uses_the_fixed_folder() {
    let l = layout("fresh");
    assert_eq!(migrate(&l.assets), Ok(Migration::NothingToCopy));
    assert!(!l.fixed.exists());
    assert_eq!(dir(&l.assets), l.fixed);
    assert_eq!(file(&l.assets, "graphics.json"), l.fixed.join("graphics.json"));
    cleanup(&l);
}

#[test]
fn the_first_start_copies_every_file_and_the_second_does_nothing() {
    let l = layout("copy");
    write(&l.legacy.join("graphics.json"), b"{\"fps\":60}");
    write(&l.legacy.join("profiles/local/career.json"), b"career");
    write(&l.legacy.join("profiles/local/career-photos/30.png"), &[0, 1, 2, 255]);
    write(&l.legacy.join("mods/custom-music.json"), b"{}");
    std::fs::create_dir_all(l.legacy.join("settings")).unwrap();
    assert_eq!(dir(&l.assets), l.legacy, "before the move the old folder is read");
    assert_eq!(migrate(&l.assets), Ok(Migration::Copied(4)));
    for name in ["graphics.json", "profiles/local/career.json", "profiles/local/career-photos/30.png", "mods/custom-music.json"] {
        assert_eq!(std::fs::read(l.fixed.join(name)).unwrap(), std::fs::read(l.legacy.join(name)).unwrap(), "{name}");
    }
    assert!(l.fixed.join("settings").is_dir(), "empty folders come along");
    assert!(l.legacy.join("graphics.json").is_file(), "the old folder stays as a backup");
    assert_eq!(dir(&l.assets), l.fixed);
    write(&l.fixed.join("graphics.json"), b"{\"fps\":30}");
    assert_eq!(migrate(&l.assets), Ok(Migration::AlreadyMoved));
    assert_eq!(std::fs::read(l.fixed.join("graphics.json")).unwrap(), b"{\"fps\":30}");
    cleanup(&l);
}

#[test]
fn a_copy_cut_short_by_a_crash_is_thrown_away_and_redone() {
    let l = layout("crash");
    write(&l.legacy.join("player.json"), b"\"Player\"");
    write(&l.data.join(format!("{TEMP_PREFIX}4242/half.json")), b"partial");
    assert_eq!(dir(&l.assets), l.legacy, "a temporary folder never counts as moved");
    assert_eq!(migrate(&l.assets), Ok(Migration::Copied(1)));
    assert!(!l.fixed.join("half.json").exists());
    assert!(!l.data.join(format!("{TEMP_PREFIX}4242")).exists());
    assert_eq!(std::fs::read(l.fixed.join("player.json")).unwrap(), b"\"Player\"");
    cleanup(&l);
}

#[test]
fn the_fixed_folder_wins_and_nothing_is_merged() {
    let l = layout("both");
    write(&l.legacy.join("graphics.json"), b"old");
    write(&l.legacy.join("camera.json"), b"only in the old folder");
    write(&l.fixed.join("graphics.json"), b"new");
    assert_eq!(migrate(&l.assets), Ok(Migration::AlreadyMoved));
    assert_eq!(std::fs::read(l.fixed.join("graphics.json")).unwrap(), b"new");
    assert!(!l.fixed.join("camera.json").exists());
    assert_eq!(std::fs::read(l.legacy.join("graphics.json")).unwrap(), b"old");
    assert_eq!(dir(&l.assets), l.fixed);
    cleanup(&l);
}

#[test]
fn a_failed_copy_says_why_and_keeps_the_old_folder_in_use() {
    let l = layout("error");
    write(&l.legacy.join("audio.json"), b"{}");
    write(&l.fixed, b"a file where the folder goes");
    let error = migrate(&l.assets).unwrap_err();
    assert!(error.contains("is not a folder"), "{error}");
    assert_eq!(dir(&l.assets), l.legacy);
    std::fs::remove_file(&l.fixed).unwrap();
    // The temporary folder cannot be made (a file holds its name): the copy fails before anything is renamed.
    write(&l.data.join(format!("{TEMP_PREFIX}{}", std::process::id())), b"blocker");
    let error = migrate(&l.assets).unwrap_err();
    assert!(error.starts_with("Could not copy the settings from"), "{error}");
    assert!(!l.fixed.exists());
    assert_eq!(dir(&l.assets), l.legacy);
    assert_eq!(std::fs::read(l.legacy.join("audio.json")).unwrap(), b"{}");
    cleanup(&l);
}

#[test]
fn launcher_data_needs_a_non_empty_value() {
    assert_eq!(launcher_data_from(None), None);
    assert_eq!(launcher_data_from(Some(std::ffi::OsString::new())), None);
    assert_eq!(launcher_data_from(Some("G:/Games/Skate/recompdata".into())), Some(PathBuf::from("G:/Games/Skate/recompdata")));
}
