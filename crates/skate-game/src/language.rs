//! The game's text language: English plus the disc's other front-end tables (exported to
//! `assets/private/menu-movies/languages/<name>.json`), chosen once at start. Details:
//! docs/hails-additions/52-languages.md
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;

/// The disc's playable languages, English first (research b1165).
pub(crate) const LANGUAGES: [&str; 6] = ["english", "french", "german", "italian", "spanish", "dutch"];

#[derive(Default, Debug, PartialEq)]
pub(crate) struct Active {
    name: String,
    strings: BTreeMap<String, String>,
}

static ACTIVE: OnceLock<Active> = OnceLock::new();
static ENGLISH: OnceLock<Active> = OnceLock::new();

#[derive(serde::Deserialize)]
struct Setting {
    language: String,
}

/// `SKATE_LANGUAGE`, else `settings/language.json` (`{"language": "french"}`), else English; an unknown name is English.
pub(crate) fn choose(env: Option<&str>, setting: Option<&str>) -> &'static str {
    let wanted = env.or(setting).map(|s| s.trim().to_ascii_lowercase());
    match wanted {
        Some(w) => LANGUAGES.iter().copied().find(|l| *l == w).unwrap_or_else(|| {
            bevy::log::warn!("language {w:?} is not one of {LANGUAGES:?}; English");
            "english"
        }),
        None => "english",
    }
}

pub(crate) fn load(asset_root: &Path, name: &str) -> Active {
    let mut active = Active { name: name.to_owned(), strings: BTreeMap::new() };
    if name == "english" {
        return active;
    }
    let path = asset_root.join("private/menu-movies/languages").join(format!("{name}.json"));
    match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|d| serde_json::from_slice::<BTreeMap<String, String>>(&d).map_err(|e| e.to_string())) {
        Ok(strings) => active.strings = strings.into_iter().filter(|(_, v)| !v.is_empty()).collect(),
        Err(error) => {
            bevy::log::warn!("language {name}: {}: {error}; English text", path.display());
            active.name = "english".into();
        }
    }
    active
}

/// Picks and loads the language once (first call wins).
pub(crate) fn init(asset_root: &Path) {
    let setting = std::fs::read(crate::user_settings::file(asset_root, "language.json"))
        .ok()
        .and_then(|d| serde_json::from_slice::<Setting>(&d).ok())
        .map(|s| s.language);
    let name = choose(std::env::var("SKATE_LANGUAGE").ok().as_deref(), setting.as_deref());
    let active = load(asset_root, name);
    bevy::log::info!("language {} ({} strings)", active.name, active.strings.len());
    if ACTIVE.set(active).is_err() {
        bevy::log::warn!("language already chosen; keeping the first choice");
    }
}

/// Before `init` (or without it) the text stays English; reading it early does not fix the language.
fn active() -> &'static Active {
    ACTIVE.get().unwrap_or_else(|| ENGLISH.get_or_init(Active::default))
}

/// The language's name as FELanguage.GetLanguage gives it (825AA7F0: the table entry's name, capitalized).
pub(crate) fn name() -> &'static str {
    const NAMES: [&str; 6] = ["English", "French", "German", "Italian", "Spanish", "Dutch"];
    LANGUAGES.iter().position(|l| *l == active().name).map_or("English", |i| NAMES[i])
}

/// A movie's text map with the language's strings over it (an id the language leaves empty keeps its English text).
pub(crate) fn overlay(map: &mut BTreeMap<String, String>) {
    overlay_with(map, active());
}

fn overlay_with(map: &mut BTreeMap<String, String>, active: &Active) {
    for (id, text) in &active.strings {
        map.insert(id.clone(), text.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_comes_from_the_env_then_the_setting_and_falls_back_to_english() {
        assert_eq!(choose(None, None), "english");
        assert_eq!(choose(None, Some("French")), "french");
        assert_eq!(choose(Some("german"), Some("french")), "german");
        assert_eq!(choose(Some("japanese"), None), "english", "an empty stub is not a choice");
    }

    #[test]
    fn a_language_overlays_english_and_keeps_english_where_it_is_empty() {
        let dir = std::env::temp_dir().join(format!("skate-language-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("private/menu-movies/languages")).unwrap();
        std::fs::write(dir.join("private/menu-movies/languages/french.json"), r#"{"ID_YES":"Oui","ID_ONLY_EN":""}"#).unwrap();
        let active = load(&dir, "french");
        let mut map: BTreeMap<String, String> = [("ID_YES", "Yes"), ("ID_ONLY_EN", "Only")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        overlay_with(&mut map, &active);
        assert_eq!(map["ID_YES"], "Oui");
        assert_eq!(map["ID_ONLY_EN"], "Only");
        let missing = load(&dir, "dutch");
        assert_eq!(missing.name, "english", "a language without its file falls back to English");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
