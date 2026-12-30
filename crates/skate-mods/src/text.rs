//! `sdk.text.get` / `sdk.text.language`: the game installs its string lookup once (docs/hails-additions/52-languages.md, Mods).
use std::sync::OnceLock;

/// A string id -> the text the game shows for it (the chosen language, running mods' text over it).
pub type Lookup = fn(&str) -> Option<String>;

static LOOKUP: OnceLock<(Lookup, fn() -> &'static str)> = OnceLock::new();

/// Called once by the game at start; later calls are ignored.
pub fn install(lookup: Lookup, language: fn() -> &'static str) {
    let _ = LOOKUP.set((lookup, language));
}

/// None when the id has no text or no game installed the lookup (tools, tests).
pub fn get(id: &str) -> Option<String> {
    LOOKUP.get().and_then(|(lookup, _)| lookup(id))
}

/// The chosen language's id ("english", "french", ...); "english" without a game.
pub fn language() -> &'static str {
    LOOKUP.get().map_or("english", |(_, language)| language())
}

/// A valid `sdk.text.set` id: a string id as the game's tables write them.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && id.chars().all(|c| c.is_ascii_graphic())
}

/// The longest text one `sdk.text.set` takes.
pub const MAX_TEXT: usize = 4096;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_short_printable_ascii() {
        assert!(valid_id("ID_COMMON_OK"));
        assert!(!valid_id(""));
        assert!(!valid_id("ID COMMON"));
        assert!(!valid_id(&"A".repeat(129)));
    }
}
