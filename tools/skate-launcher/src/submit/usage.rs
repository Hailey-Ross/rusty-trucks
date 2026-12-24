//! The usage counters: only the names on the server's list for rusty-trucks, and the map file name to slug table
//! (no map file name is ever sent). Both are data: `reports-names.json` in the launcher folder replaces the defaults.
use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use super::wire::COUNT_MAX;

pub const BASE_NAMES: &[&str] = &["game.launch", "game.crash", "game.minutes", "setup.run", "setup.fail", "launcher.update", "mods.enabled"];

pub const MAPS: &[(&str, &str)] = &[
    ("AGPark", "park_ag"),
    ("BackLotParkDLC", "backlot_park_dlc"),
    ("BlackBoxPark", "studio_park"),
    ("DLC_DW_MegaCompund", "mega_compound_dlc"),
    ("DownTown", "downtown"),
    ("DownTownSkatePark", "downtown_skatepark"),
    ("DownTownSkateParkNightDLC", "downtown_skatepark_night_dlc"),
    ("Industrial", "industrial"),
    ("IndustrialSkatePark", "industrial_skatepark"),
    ("MaloofMoneyCup", "cup_park"),
    ("MaloofMoneyCupDLC", "cup_park_dlc"),
    ("MegaPark", "mega_park"),
    ("SanitariumDLC", "sanitarium_dlc"),
    ("SkateSchool", "skate_school"),
    ("StartPark", "start_park"),
    ("University", "university"),
    ("Zen", "zen"),
];

#[derive(Deserialize, Default)]
#[serde(default)]
struct NamesFile {
    counters: Vec<String>,
    maps: BTreeMap<String, String>,
}

pub struct Names {
    pub allowed: Vec<String>,
    pub maps: BTreeMap<String, String>,
}

/// A name the server can take: 1 to 48 of `a-z 0-9 . _ -`.
pub fn valid_name(n: &str) -> bool {
    (1..=48).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
}

impl Names {
    pub fn defaults() -> Names {
        let maps: BTreeMap<String, String> = MAPS.iter().map(|(f, s)| ((*f).to_owned(), (*s).to_owned())).collect();
        let mut allowed: Vec<String> = BASE_NAMES.iter().map(|s| (*s).to_owned()).collect();
        allowed.extend(maps.values().map(|s| format!("map.{s}.load")));
        Names { allowed, maps }.normalized()
    }

    /// `reports-names.json` ({"counters": [...], "maps": {"FileName": "slug"}}) in the launcher folder, else the
    /// defaults; each part left out keeps its default.
    pub fn load(here: &Path) -> Names {
        let mut n = Names::defaults();
        let Some(file) = std::fs::read_to_string(here.join("reports-names.json")).ok()
            .and_then(|t| serde_json::from_str::<NamesFile>(t.trim_start_matches('\u{feff}')).ok()) else { return n };
        if !file.maps.is_empty() {
            n.maps = file.maps;
        }
        if !file.counters.is_empty() {
            n.allowed = file.counters;
        }
        n.normalized()
    }

    fn normalized(mut self) -> Names {
        self.allowed.retain(|a| valid_name(a));
        self.allowed.sort();
        self.allowed.dedup();
        self.maps.retain(|_, s| valid_name(&format!("map.{s}.load")));
        self
    }

    /// The counter for a map load, from the map's file name; None for a map the table does not know.
    pub fn map_counter(&self, file_name: &str) -> Option<String> {
        let slug = self.maps.get(file_name).or_else(|| self.maps.iter().find(|(f, _)| f.eq_ignore_ascii_case(file_name)).map(|(_, s)| s))?;
        let name = format!("map.{slug}.load");
        self.allowed.contains(&name).then_some(name)
    }
}

/// The pairs to send: allowed names only, count above 0, clamped to the server's maximum, rising by name, no repeats,
/// at most 200.
pub fn counts_for_send(counts: &BTreeMap<String, u64>, names: &Names) -> Vec<(String, u64)> {
    counts.iter()
        .filter(|(n, c)| **c > 0 && names.allowed.binary_search(*n).is_ok())
        .map(|(n, c)| (n.clone(), (*c).min(COUNT_MAX)))
        .take(200)
        .collect()
}

/// `from` and `to` on the server's clock: `to` = the package's `created`, `from` = as long before as the window ran
/// on this PC's clock, at least 60 s and at most 31 days back.
pub fn window(created: u64, local_now: u64, local_since: u64) -> (u64, u64) {
    let span = local_now.saturating_sub(local_since).clamp(60, 31 * 86400 - 60);
    (created.saturating_sub(span), created)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlist_sorting_and_dedupe() {
        let n = Names::defaults();
        assert_eq!(n.allowed.len(), 7 + 17);
        assert!(n.allowed.windows(2).all(|w| w[0] < w[1]), "rising, no repeats");
        assert!(n.allowed.iter().all(|a| valid_name(a)));
        assert_eq!(n.map_counter("DownTownSkateParkNightDLC").as_deref(), Some("map.downtown_skatepark_night_dlc.load"));
        assert_eq!(n.map_counter("dlc_dw_megacompund").as_deref(), Some("map.mega_compound_dlc.load"));
        assert_eq!(n.map_counter("SomeModMap"), None);
        let mut counts = BTreeMap::new();
        counts.insert("game.minutes".to_owned(), 99_000_000);
        counts.insert("game.launch".to_owned(), 3);
        counts.insert("DownTown".to_owned(), 5);
        counts.insert("map.zen.load".to_owned(), 2);
        counts.insert("free.text here".to_owned(), 1);
        counts.insert("setup.fail".to_owned(), 0);
        let sent = counts_for_send(&counts, &n);
        assert_eq!(sent, vec![("game.launch".into(), 3), ("game.minutes".into(), COUNT_MAX), ("map.zen.load".into(), 2)]);
        for (name, _) in &sent {
            assert!(!MAPS.iter().any(|(f, _)| name.contains(f)), "no map file name is sent");
        }
    }

    #[test]
    fn names_file_replaces_defaults_and_bad_names_drop() {
        let dir = std::env::temp_dir().join(format!("skate-launcher-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("reports-names.json"), r#"{"counters":["map.my_park.load","game.launch","game.launch","Bad Name"],"maps":{"MyPark":"my_park"}}"#).unwrap();
        let n = Names::load(&dir);
        assert_eq!(n.allowed, vec!["game.launch".to_owned(), "map.my_park.load".to_owned()]);
        assert_eq!(n.map_counter("MyPark").as_deref(), Some("map.my_park.load"));
        assert_eq!(n.map_counter("Zen"), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn window_is_on_the_server_clock_and_bounded() {
        assert_eq!(window(1_000_000, 500, 100), (1_000_000 - 400, 1_000_000));
        assert_eq!(window(10_000_000, 100 * 86400, 0), (10_000_000 - (31 * 86400 - 60), 10_000_000));
        assert_eq!(window(1_000_000, 100, 100), (1_000_000 - 60, 1_000_000));
    }
}
