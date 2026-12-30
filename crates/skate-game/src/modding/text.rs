//! Mod text: a running mod's `text/all.json` and `text/<language>.json` (label -> text) over the game's strings.
//! Details: docs/hails-additions/52-languages.md (Mods).
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

use super::Mods;

/// The largest text file read from a mod.
const MAX_TEXT_BYTES: u64 = 4 << 20;

static KEYS: Mutex<Vec<(String, u64)>> = Mutex::new(Vec::new());
/// `sdk.text.set` strings by mod id, over that mod's files.
static DIRTY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static SET: Mutex<BTreeMap<String, BTreeMap<String, String>>> = Mutex::new(BTreeMap::new());

/// `sdk.text.set` from mod `mod_id`; the next sync merges it.
pub(super) fn set(mod_id: &str, id: &str, text: Option<String>) {
    let mut set = SET.lock().unwrap_or_else(|e| e.into_inner());
    let strings = set.entry(mod_id.to_owned()).or_default();
    match text {
        Some(text) => strings.insert(id.to_owned(), text),
        None => strings.remove(id),
    };
    DIRTY.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// The mods' merged strings: each running mod's files, then its `sdk.text.set` text; a stopped mod's set text goes.
fn merge(running: &[(&String, BTreeMap<String, String>)]) -> BTreeMap<String, String> {
    let mut set = SET.lock().unwrap_or_else(|e| e.into_inner());
    set.retain(|id, _| running.iter().any(|(r, _)| *r == id));
    let mut merged = BTreeMap::new();
    for (id, files) in running {
        merged.extend(files.clone());
        if let Some(strings) = set.get(*id) {
            merged.extend(strings.clone());
        }
    }
    merged
}

/// The files a mod's text comes from for `language`, in merge order (all languages first).
pub(crate) fn files(language: &str) -> [String; 2] {
    ["text/all.json".to_owned(), format!("text/{language}.json")]
}

/// One mod's strings for `language`; a missing file adds nothing, a bad one is reported and skipped.
pub(crate) fn read(root: &Path, language: &str) -> (BTreeMap<String, String>, Vec<String>) {
    let mut strings = BTreeMap::new();
    let mut errors = Vec::new();
    for file in files(language) {
        if !root.join(&file).is_file() {
            continue;
        }
        match skate_mods::read_bounded(root, &file, MAX_TEXT_BYTES).and_then(|d| serde_json::from_slice::<BTreeMap<String, String>>(&d).map_err(|e| e.to_string())) {
            Ok(map) => strings.extend(map),
            Err(e) => errors.push(format!("{file}: {e}")),
        }
    }
    (strings, errors)
}

/// Rebuilds the mod text when the set of running mods or their content changed (mod id order, later mods win).
pub(super) fn sync_content(mods: &Mods) {
    let running: Vec<(&String, &Path, u64)> = mods.manager.packages.iter().filter(|(_, p)| p.running())
        .map(|(id, p)| (id, p.root.as_path(), p.content_fingerprint())).collect();
    let keys: Vec<(String, u64)> = running.iter().map(|(id, _, f)| ((*id).clone(), *f)).collect();
    {
        let mut last = KEYS.lock().unwrap_or_else(|e| e.into_inner());
        if *last == keys && !DIRTY.swap(false, std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        *last = keys;
    }
    let language = crate::language::id();
    let mut files = Vec::new();
    for (id, root, _) in running {
        let (strings, errors) = read(root, language);
        for e in errors {
            bevy::log::warn!("mod {id} text {e}");
        }
        files.push((id, strings));
    }
    crate::language::set_mod_text(merge(&files));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_text_goes_over_the_files_and_leaves_with_its_mod() {
        let (a, b) = ("text-test-a".to_owned(), "text-test-b".to_owned());
        set(&a, "ID_X", Some("set".into()));
        set(&b, "ID_Y", Some("other".into()));
        let files = BTreeMap::from([("ID_X".to_owned(), "file".to_owned()), ("ID_Z".to_owned(), "z".to_owned())]);
        let merged = merge(&[(&a, files.clone()), (&b, BTreeMap::new())]);
        assert_eq!(merged.get("ID_X").map(String::as_str), Some("set"));
        assert_eq!(merged.get("ID_Z").map(String::as_str), Some("z"));
        assert_eq!(merged.get("ID_Y").map(String::as_str), Some("other"));
        set(&a, "ID_X", None);
        let merged = merge(&[(&a, files)]);
        assert_eq!(merged.get("ID_X").map(String::as_str), Some("file"), "removed: the file text again");
        assert!(merged.get("ID_Y").is_none(), "a stopped mod takes its set text along");
    }

    #[test]
    fn a_mods_language_file_overrides_its_all_languages_file() {
        let dir = std::env::temp_dir().join(format!("skate-mod-text-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("text")).unwrap();
        std::fs::write(dir.join("text/all.json"), r#"{"ID_A":"all","ID_B":"all"}"#).unwrap();
        std::fs::write(dir.join("text/french.json"), r#"{"ID_B":"fr"}"#).unwrap();
        std::fs::write(dir.join("text/german.json"), "not json").unwrap();
        let (fr, errors) = read(&dir, "french");
        assert_eq!((fr["ID_A"].as_str(), fr["ID_B"].as_str()), ("all", "fr"));
        assert!(errors.is_empty());
        let (de, errors) = read(&dir, "german");
        assert_eq!(de["ID_B"], "all", "a bad language file is skipped, the all-languages text stays");
        assert_eq!(errors.len(), 1);
        let (en, _) = read(&dir, "english");
        assert_eq!(en.len(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
