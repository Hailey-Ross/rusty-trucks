//! The game's text language: English plus the disc's other front-end tables (exported to
//! `assets/private/menu-movies/languages/<name>.json`), chosen at start and changed by the LanguageSelect screen
//! (SetLanguage 82D08330; text built before a change re-reads it when [`revision`] moves). Details:
//! docs/hails-additions/52-languages.md
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

/// The disc's playable languages, English first (research b1165).
pub(crate) const LANGUAGES: [&str; 6] = ["english", "french", "german", "italian", "spanish", "dutch"];

#[derive(Default, Debug, PartialEq)]
pub(crate) struct Active {
    name: String,
    strings: BTreeMap<String, String>,
}

static ACTIVE: RwLock<Option<Arc<Active>>> = RwLock::new(None);
/// Bumped by every language change after the first choice.
static REVISION: AtomicU64 = AtomicU64::new(0);
/// The running mods' strings (modding/text.rs), laid over the language and the engine strings.
static MOD_TEXT: std::sync::RwLock<BTreeMap<String, String>> = std::sync::RwLock::new(BTreeMap::new());

/// The disc's English text, from the menu movie set (retail_menu_movies.rs).
static ENGLISH: RwLock<BTreeMap<String, String>> = RwLock::new(BTreeMap::new());

pub(crate) fn set_english(table: Option<&serde_json::Value>) {
    let Some(table) = table.and_then(serde_json::Value::as_object).filter(|t| !t.is_empty()) else { return };
    *ENGLISH.write().unwrap_or_else(|e| e.into_inner()) =
        table.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned()))).collect();
}

#[derive(serde::Deserialize)]
struct Setting {
    language: String,
}

/// `SKATE_LANGUAGE`, else `settings/language.json` (`{"language": "french"}`), else the system language
/// ([`from_locale`]), else English; an unknown name is English.
pub(crate) fn choose(env: Option<&str>, setting: Option<&str>, system: Option<&'static str>) -> &'static str {
    if env.is_none() && setting.is_none() {
        return system.unwrap_or("english");
    }
    let wanted = env.or(setting).map(|s| s.trim().to_ascii_lowercase());
    match wanted {
        Some(w) => LANGUAGES.iter().copied().find(|l| *l == w).unwrap_or_else(|| {
            bevy::log::warn!("language {w:?} is not one of {LANGUAGES:?}; English");
            "english"
        }),
        None => "english",
    }
}

/// The disc language for a system locale's language code, like retail's console language map (82D08010: de, fr, es,
/// it, nl; anything else English).
pub(crate) fn from_locale(code: &str) -> &'static str {
    match code.get(..2).map(|c| c.to_ascii_lowercase()).as_deref() {
        Some("fr") => "french",
        Some("de") => "german",
        Some("it") => "italian",
        Some("es") => "spanish",
        Some("nl") => "dutch",
        _ => "english",
    }
}

/// The first preferred locale of the system (SDL), as a disc language; None when SDL reports none.
fn system_language() -> Option<&'static str> {
    use sdl3::sys::{locale::SDL_GetPreferredLocales, stdinc::SDL_free};
    let mut count = 0;
    // SAFETY: SDL returns a NULL-terminated array of locale pointers (or NULL) that the caller frees with SDL_free;
    // the strings live inside that allocation and are read before it is freed.
    unsafe {
        let list = SDL_GetPreferredLocales(&mut count);
        if list.is_null() {
            return None;
        }
        let first = *list;
        let code = (count > 0 && !first.is_null() && !(*first).language.is_null()).then(|| std::ffi::CStr::from_ptr((*first).language).to_string_lossy().into_owned());
        SDL_free(list.cast());
        code.map(|c| from_locale(&c))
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

/// The language a start would pick (`asset_root`: the installation, none before the first setup).
pub(crate) fn wanted(asset_root: Option<&Path>) -> &'static str {
    let setting = asset_root.and_then(|root| std::fs::read(crate::user_settings::file(root, "language.json")).ok())
        .and_then(|d| serde_json::from_slice::<Setting>(&d).ok())
        .map(|s| s.language);
    let env = std::env::var("SKATE_LANGUAGE").ok();
    let system = (env.is_none() && setting.is_none()).then(system_language).flatten();
    choose(env.as_deref(), setting.as_deref(), system)
}

/// The voices a language is heard with: the disc has French and German speech, everything else is English.
pub(crate) fn voices(language: &str) -> &'static str {
    match language {
        "french" => "french",
        "german" => "german",
        _ => "english",
    }
}

/// Picks and loads the start language (first call wins).
pub(crate) fn init(asset_root: &Path) {
    let active = load(asset_root, wanted(Some(asset_root)));
    bevy::log::info!("language {} ({} strings)", active.name, active.strings.len());
    let mut slot = ACTIVE.write().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        bevy::log::warn!("language already chosen; keeping the first choice");
        return;
    }
    *slot = Some(Arc::new(active));
}

/// SetLanguage (82D08330): load and switch to `name` (one of [`LANGUAGES`]); text built before re-reads it.
pub(crate) fn set(asset_root: &Path, name: &str) {
    if id() == name {
        return;
    }
    let active = load(asset_root, name);
    bevy::log::info!("language set to {} ({} strings)", active.name, active.strings.len());
    *ACTIVE.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(active));
    REVISION.fetch_add(1, Ordering::SeqCst);
}

/// Moves on every change after the start choice; text tables compare it to rebuild.
pub(crate) fn revision() -> u64 {
    REVISION.load(Ordering::SeqCst)
}

/// Before `init` (or without it) the text stays English; reading it early does not fix the language.
fn active() -> Arc<Active> {
    ACTIVE.read().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}

/// The chosen language's file name (`english`, `french`...).
pub(crate) fn id() -> &'static str {
    LANGUAGES.iter().copied().find(|l| *l == active().name).unwrap_or("english")
}

pub(crate) fn set_mod_text(strings: BTreeMap<String, String>) {
    *MOD_TEXT.write().unwrap_or_else(|e| e.into_inner()) = strings;
}

/// The running mods' strings over a movie's text map (movies loaded after a mod change pick it up).
pub(crate) fn overlay_mods(map: &mut BTreeMap<String, String>) {
    for (id, text) in MOD_TEXT.read().unwrap_or_else(|e| e.into_inner()).iter() {
        map.insert(id.clone(), text.clone());
    }
}

/// A string of the chosen language, a mod's text over it, the disc's English under it; None when none has it.
pub(crate) fn string(id: &str) -> Option<String> {
    let mods = MOD_TEXT.read().unwrap_or_else(|e| e.into_inner()).get(id).cloned();
    mods.or_else(|| active().strings.get(id).cloned()).or_else(|| ENGLISH.read().unwrap_or_else(|e| e.into_inner()).get(id).cloned())
}

/// The language's name as FELanguage.GetLanguage gives it (825AA7F0: the table entry's name, capitalized).
pub(crate) fn name() -> &'static str {
    const NAMES: [&str; 6] = ["English", "French", "German", "Italian", "Spanish", "Dutch"];
    LANGUAGES.iter().position(|l| *l == active().name).map_or("English", |i| NAMES[i])
}

/// The movie audio track for the language (retail ships EN / FR / GE tracks; other languages hear English).
pub(crate) fn movie_track() -> [u8; 2] {
    match active().name.as_str() {
        "french" => *b"FR",
        "german" => *b"GE",
        _ => *b"EN",
    }
}

/// A movie's text map with the language's strings over it (an id the language leaves empty keeps its English text).
pub(crate) fn overlay(map: &mut BTreeMap<String, String>) {
    overlay_with(map, &active());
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
        assert_eq!(choose(None, None, None), "english");
        assert_eq!(choose(None, Some("French"), Some("german")), "french", "the setting beats the system language");
        assert_eq!(choose(Some("german"), Some("french"), None), "german");
        assert_eq!(choose(Some("japanese"), None, None), "english", "an empty stub is not a choice");
        assert_eq!(choose(None, None, Some("dutch")), "dutch");
    }

    #[test]
    fn a_system_locale_maps_like_the_console_language() {
        for (code, want) in [("de", "german"), ("fr", "french"), ("fr_CA", "french"), ("es", "spanish"), ("it", "italian"), ("nl", "dutch"), ("en", "english"), ("ja", "english"), ("pt", "english"), ("", "english")] {
            assert_eq!(from_locale(code), want, "{code}");
        }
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

    #[test]
    fn english_text_answers_when_no_other_language_has_the_string() {
        set_english(Some(&serde_json::json!({"ID_TEST_ENGLISH_ONLY": "Km/h"})));
        set_english(Some(&serde_json::json!({})));
        assert_eq!(string("ID_TEST_ENGLISH_ONLY").as_deref(), Some("Km/h"), "an empty set changes nothing");
        assert_eq!(string("ID_TEST_NOWHERE"), None);
    }

    #[test]
    fn a_language_change_moves_the_revision_and_loaded_text_rebuilds() {
        let mut text = crate::apt_text::TextAssets::load(&serde_json::json!({"language": {"ID_A": "A"}, "characters": []})).unwrap();
        assert!(!text.sync_language(), "built for the current revision");
        let before = revision();
        // A missing file keeps English text, so tests running beside this one still read English.
        set(Path::new("no-such-assets"), "french");
        assert!(revision() > before);
        assert_eq!(id(), "english");
        assert!(text.sync_language());
        assert!(!text.sync_language());
        assert_eq!(text.language["ID_A"], "A");
    }
}
