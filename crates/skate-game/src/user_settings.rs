//! The player's settings and saves folder (doc 08 "Settings folder that survives a refresh"): `data/settings` beside the installations folder,
//! so a Refresh Game Files (a new `installations/<id>`) keeps it. Older builds kept it in `installations/<id>/settings`;
//! the first start copies that folder over once. Same rules as setup's `tools/asset_pipeline/settings_home.py`.
use std::path::{Path, PathBuf};

const TEMP_PREFIX: &str = "settings.migrating-";

/// The settings folder every reader and writer uses.
pub(crate) fn dir(asset_root: &Path) -> PathBuf {
    let legacy = legacy_dir(asset_root);
    match fixed_dir(asset_root) {
        Some(fixed) if fixed.is_dir() || !legacy.is_dir() => fixed,
        _ => legacy,
    }
}

/// RecompLauncher's folder for everything the game writes (`{install}/recompdata`, doc 50), when it started the game.
pub(crate) fn launcher_data() -> Option<PathBuf> {
    launcher_data_from(std::env::var_os("RECOMPLAUNCHER_DATA"))
}

fn launcher_data_from(value: Option<std::ffi::OsString>) -> Option<PathBuf> {
    value.filter(|v| !v.is_empty()).map(PathBuf::from)
}

pub(crate) fn file(asset_root: &Path, name: &str) -> PathBuf {
    dir(asset_root).join(name)
}

/// Which folder [`dir`] picked, for the session log (no path: logs get shared).
pub(crate) fn describe(asset_root: &Path) -> &'static str {
    match fixed_dir(asset_root) {
        Some(fixed) if dir(asset_root) == fixed => "data/settings",
        Some(_) => "installation (not moved yet)",
        None => "beside the assets",
    }
}

fn legacy_dir(asset_root: &Path) -> PathBuf {
    asset_root.parent().unwrap_or(asset_root).join("settings")
}

/// `<data>/settings` when the assets are a set-up `<data>/installations/<32 hex>/assets`; `None` for any other layout
/// (a development assets folder, tests), which keeps the folder beside the assets.
fn fixed_dir(asset_root: &Path) -> Option<PathBuf> {
    let install = asset_root.parent()?;
    let installations = install.parent()?;
    let id = install.file_name()?.to_str()?;
    let layout = asset_root.file_name()? == "assets"
        && installations.file_name()? == "installations"
        && id.len() == 32
        && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    layout.then(|| installations.parent().map(|data| data.join("settings"))).flatten()
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Migration {
    /// Not a set-up installation: nothing to move.
    NotInstalled,
    /// The fixed folder already exists; it wins and the installation's copy stays as it is.
    AlreadyMoved,
    /// No old folder to copy (a new installation).
    NothingToCopy,
    /// This many files were copied into the new folder.
    Copied(usize),
}

/// Copies the installation's settings into the fixed folder when that folder does not exist yet. The copy goes to a
/// temporary folder renamed into place at the end, so a crash never leaves a partial `settings` folder; the old folder
/// is never changed or removed.
pub(crate) fn migrate(asset_root: &Path) -> Result<Migration, String> {
    match fixed_dir(asset_root) {
        Some(fixed) => migrate_into(&legacy_dir(asset_root), &fixed),
        None => Ok(Migration::NotInstalled),
    }
}

fn migrate_into(legacy: &Path, fixed: &Path) -> Result<Migration, String> {
    let parent = fixed.parent().ok_or("The settings folder has no parent folder")?;
    if fixed.is_dir() {
        remove_temps(parent);
        return Ok(Migration::AlreadyMoved);
    }
    if fixed.exists() {
        return Err(format!("{} exists but is not a folder; settings stay in {}", fixed.display(), legacy.display()));
    }
    if !legacy.is_dir() {
        return Ok(Migration::NothingToCopy);
    }
    remove_temps(parent);
    let temp = parent.join(format!("{TEMP_PREFIX}{}", std::process::id()));
    let fail = |what: String| {
        let _ = std::fs::remove_dir_all(&temp);
        if fixed.is_dir() {
            Ok(Migration::AlreadyMoved)
        } else {
            Err(format!("Could not copy the settings from {} to {}: {what}", legacy.display(), fixed.display()))
        }
    };
    let copied = match copy_tree(legacy, &temp) {
        Ok(n) => n,
        Err(e) => return fail(e.to_string()),
    };
    match std::fs::rename(&temp, fixed) {
        Ok(()) => Ok(Migration::Copied(copied)),
        Err(e) => fail(e.to_string()),
    }
}

/// Leftover temporary folders of an interrupted copy.
fn remove_temps(parent: &Path) {
    let Ok(entries) = std::fs::read_dir(parent) else { return };
    for entry in entries.flatten() {
        if entry.file_name().to_str().is_some_and(|n| n.starts_with(TEMP_PREFIX)) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<usize> {
    std::fs::create_dir_all(to)?;
    let mut copied = 0;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copied += copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
            copied += 1;
        }
    }
    Ok(copied)
}

#[cfg(test)]
#[path = "user_settings_tests.rs"]
mod tests;
