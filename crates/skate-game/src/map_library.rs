//! Installed map discovery and the default pointer, shared by startup and the menu.
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default)]
pub(crate) struct Entry {
    pub label: String,
    pub path: Option<PathBuf>,
    /// The world row to load the map as (dist_megapark_full): which skate.Park layout it places (park_layout.rs).
    /// None = the stream's own row.
    pub world: Option<String>,
}

/// The Skate 3 names setup wrote into `maps.json` (`display`, user 2026-10-20: retail names for every map), by the
/// map file's name; the file stem stays the map's id.
fn display_names(install: &Path) -> std::collections::HashMap<String, String> {
    let Ok(bytes) = std::fs::read(install.join("maps.json")) else { return Default::default() };
    let Ok(rows) = serde_json::from_slice::<Vec<serde_json::Value>>(&bytes) else { return Default::default() };
    rows.iter()
        .filter_map(|r| {
            let file = Path::new(r.get("path")?.as_str()?).file_name()?.to_string_lossy().to_lowercase();
            Some((file, r.get("display")?.as_str()?.to_owned()))
        })
        .collect()
}

/// One map file's Skate 3 name, or its own name without the underscores.
pub(crate) fn display_name(assets: &Path, map: &Path) -> Option<String> {
    let file = map.file_name()?.to_string_lossy().to_lowercase();
    display_names(assets.parent().unwrap_or(assets)).remove(&file).or_else(|| Some(map.file_stem()?.to_string_lossy().replace('_', " ")))
}

pub(crate) fn discover(assets: &Path) -> Vec<Entry> {
    let mut maps = Vec::new();
    let install = assets.parent().unwrap_or(assets);
    let names = display_names(install);
    let root = install.join("maps");
    for directory in [&root, &root.join("private")] {
        if let Ok(entries) = std::fs::read_dir(directory) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("skate")) {
                    let file = path.file_name().unwrap().to_string_lossy().to_lowercase();
                    maps.push(Entry {
                        label: names.get(&file).cloned().unwrap_or_else(|| path.file_stem().unwrap().to_string_lossy().replace('_', " ")),
                        path: Some(path.canonicalize().unwrap_or(path)),
                        world: None,
                    });
                }
            }
        }
    }
    maps.sort_by(|a, b| a.label.to_lowercase().cmp(&b.label.to_lowercase()));
    maps.insert(0, Entry { label: "Test world".into(), path: None, world: None });
    maps
}

pub(crate) fn default_map(assets: &Path) -> Result<Option<PathBuf>, String> {
    // Only a completed release installation creates this pointer. Existing
    // development checkouts continue to boot the test world.
    let pointer = crate::user_settings::file(assets, "default-map.json");
    // The pointer is relative to the installation, which holds the maps.
    let bytes = match std::fs::read(&pointer) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", pointer.display())),
    };
    let relative: Option<String> = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let Some(relative) = relative else { return Ok(None); };
    let relative = Path::new(&relative);
    if relative.is_absolute() || relative.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
        return Err("Invalid installed default map path".into());
    }
    Ok(Some(assets.parent().unwrap_or(assets).join(relative)))
}

/// The world row the default map was loaded as. A file of its own: older builds and setup read `default-map.json` as a
/// plain path, and a pointer they changed no longer matches `map` here.
#[derive(serde::Serialize, serde::Deserialize)]
struct DefaultWorld {
    map: String,
    world: String,
}

const DEFAULT_WORLD: &str = "default-world.json";

fn relative_to_install(assets: &Path, map: &Path) -> Option<String> {
    let relative = map.strip_prefix(assets.parent().unwrap_or(assets)).ok()?;
    Some(relative.to_string_lossy().replace('\\', "/"))
}

/// The world row saved with default map `map`. None for a missing or damaged file, or one that names another map.
pub(crate) fn default_world(assets: &Path, map: &Path) -> Option<String> {
    let path = crate::user_settings::file(assets, DEFAULT_WORLD);
    let saved = match serde_json::from_slice::<DefaultWorld>(&std::fs::read(&path).ok()?) {
        Ok(saved) => saved,
        Err(error) => {
            eprintln!("{}: {error}; the map starts as its own world", path.display());
            return None;
        }
    };
    (relative_to_install(assets, map)? == saved.map).then_some(saved.world)
}

fn write_setting(directory: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    let temporary = directory.join(format!("{name}.tmp"));
    std::fs::write(&temporary, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(temporary, directory.join(name)).map_err(|e| e.to_string())
}

/// Save only a successfully activated map and the world row it was loaded as. Null explicitly selects the test world.
pub(crate) fn save_default(assets: &Path, map: Option<&Path>, world: Option<&str>) -> Result<(), String> {
    let relative = map.map(|path| relative_to_install(assets, path)
        .ok_or_else(|| "Map is outside this installation; default map unchanged".to_string())).transpose()?;
    let directory = crate::user_settings::dir(assets);
    std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    if let Some((map, world)) = relative.clone().zip(world) {
        let saved = DefaultWorld { map, world: world.to_owned() };
        write_setting(&directory, DEFAULT_WORLD, &serde_json::to_vec_pretty(&saved).map_err(|e| e.to_string())?)?;
    } else if let Err(error) = std::fs::remove_file(directory.join(DEFAULT_WORLD)) {
        if error.kind() != std::io::ErrorKind::NotFound {
            return Err(error.to_string());
        }
    }
    write_setting(&directory, "default-map.json", &serde_json::to_vec_pretty(&relative).map_err(|e| e.to_string())?)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// maps.json's `display` names the map in the lists; a map without one keeps its file name.
    #[test]
    fn maps_show_their_skate_3_names_from_maps_json() {
        let root = std::env::temp_dir().join(format!("skate-map-names-{}", std::process::id()));
        std::fs::create_dir_all(root.join("maps")).unwrap();
        std::fs::write(root.join("maps/MaloofMoneyCupDLC.skate"), b"").unwrap();
        std::fs::write(root.join("maps/Old_Map.skate"), b"").unwrap();
        std::fs::write(root.join("maps.json"), br#"[{"name":"MaloofMoneyCupDLC","path":"maps/MaloofMoneyCupDLC.skate","display":"Maloof Money Cup 2010 NYC"},{"name":"Old_Map","path":"maps/Old_Map.skate"}]"#).unwrap();
        let labels: Vec<_> = discover(&root.join("assets")).into_iter().map(|e| e.label).collect();
        std::fs::remove_dir_all(root).unwrap();
        assert_eq!(labels, ["Test world", "Maloof Money Cup 2010 NYC", "Old Map"]);
    }

    #[test]
    fn default_pointer_round_trips_map_and_explicit_test_world() {
        let root = std::env::temp_dir().join(format!("skate-map-pointer-{}", std::process::id()));
        let assets = root.join("assets");
        let map = root.join("maps/example.skate");
        save_default(&assets, Some(&map), None).unwrap();
        assert_eq!(default_map(&assets).unwrap(), Some(map));
        save_default(&assets, None, None).unwrap();
        assert_eq!(default_map(&assets).unwrap(), None);
        std::fs::write(root.join("settings/default-map.json"), br#""../outside.skate""#).unwrap();
        assert!(default_map(&assets).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_default_map_comes_back_as_the_world_it_was_loaded_as() {
        let root = std::env::temp_dir().join(format!("skate-map-world-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let assets = root.join("assets");
        let (park, city) = (root.join("maps/MegaPark.skate"), root.join("maps/University.skate"));
        let settings = root.join("settings");
        save_default(&assets, Some(&park), Some("dist_megapark_full")).unwrap();
        assert_eq!(default_map(&assets).unwrap(), Some(park.clone()));
        assert_eq!(default_world(&assets, &park).as_deref(), Some("dist_megapark_full"));
        // The pointer keeps its old form: an older build reads it, and its own choice leaves the row behind.
        let pointer = std::fs::read(settings.join("default-map.json")).unwrap();
        assert_eq!(serde_json::from_slice::<String>(&pointer).unwrap(), "maps/MegaPark.skate");
        assert_eq!(default_world(&assets, &city), None);
        // An install from before the row was saved, and a damaged file: the map's own world.
        std::fs::write(settings.join(DEFAULT_WORLD), b"{\"map\":").unwrap();
        assert_eq!(default_world(&assets, &park), None);
        std::fs::remove_file(settings.join(DEFAULT_WORLD)).unwrap();
        assert_eq!(default_world(&assets, &park), None);
        // The next map without a row takes the old one away.
        save_default(&assets, Some(&park), Some("dist_megapark_full")).unwrap();
        save_default(&assets, Some(&park), None).unwrap();
        assert_eq!(default_world(&assets, &park), None);
        assert!(!settings.join("default-map.json.tmp").exists() && !settings.join("default-world.json.tmp").exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}
