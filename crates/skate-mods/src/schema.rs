use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// The games a mod can be for: `mod.json`'s `game` and its name for the player. A mod is for exactly one (doc 61).
pub const GAMES: [(&str, &str); 3] = [("skate", "skate."), ("skate2", "Skate 2"), (SKATE3, "Skate 3")];
/// The game of a [`crate::Manager`] that is told none. A mod that names none is invalid.
pub const SKATE3: &str = "skate3";

/// A game's name for the player; None for an unknown id.
pub fn game_name(id: &str) -> Option<&'static str> {
    GAMES.iter().find(|(g, _)| *g == id).map(|(_, n)| *n)
}

/// What decides whether a package is read at all. Lenient on purpose: another game's mod may use fields or an API
/// this build does not know.
#[derive(Deserialize)]
pub(crate) struct Target {
    #[serde(default)]
    pub name: String,
    pub game: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub id: String,
    pub api: u32,
    /// The one game the mod is for, an id of [`GAMES`]. Required.
    pub game: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub entry: String,
    #[serde(default)]
    pub settings: BTreeMap<String, Setting>,
    /// Whether the mod starts enabled when the player has no saved preference for it (default
    /// true). Dev / test mods set `false` so they only run when enabled in the mod menu, through a
    /// saved preference, or with `SKATE3_MODS_ENABLE=<id>[,<id>…]` for one run.
    #[serde(default = "default_enabled", skip_serializing_if = "is_true")]
    pub enabled_by_default: bool,
}

fn default_enabled() -> bool {
    true
}

fn is_true(v: &bool) -> bool {
    *v
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    pub label: String,
    pub description: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub default: Value,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    #[serde(default)]
    pub choices: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SettingValue {
    Bool(bool),
    Number(f64),
    String(String),
}

pub fn valid_id(s: &str) -> bool {
    let stem = s.split('.').next().unwrap_or("");
    let reserved = matches!(
        stem,
        "con" | "prn" | "aux" | "nul"
            | "com1" | "com2" | "com3" | "com4" | "com5" | "com6" | "com7" | "com8" | "com9"
            | "lpt1" | "lpt2" | "lpt3" | "lpt4" | "lpt5" | "lpt6" | "lpt7" | "lpt8" | "lpt9"
    );
    !reserved
        && !s.is_empty()
        && s.len() <= 64
        && s.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-' || b == b'.'
        })
        && s != "."
        && s != ".."
}

pub(crate) fn unknown_game(id: &str) -> String {
    format!("unknown game {id:?}; use one of {}", GAMES.map(|(g, _)| g).join(", "))
}

impl Manifest {
    pub fn validate(&self) -> Result<(), String> {
        if !valid_id(&self.id) || self.api != 2 {
            return Err(if self.api == 2 {
                format!("mod.json: id {:?} may use only a to z, 0 to 9 and . _ - (at most 64)", self.id)
            } else {
                format!("mod.json: api is {}, but this game needs 2", self.api)
            });
        }
        if game_name(&self.game).is_none() {
            return Err(unknown_game(&self.game));
        }
        if self.name.is_empty()
            || self.name.len() > 120
            || self.author.len() > 120
            || self.description.len() > 2048
        {
            return Err("mod.json: name must be 1 to 120 letters, author at most 120 and description at most 2048".into());
        }
        if self.version.split('.').count() != 3
            || self.version.split('.').any(|p| p.parse::<u32>().is_err())
        {
            return Err(format!("mod.json: version {:?} must look like 1.0.0", self.version));
        }
        if self.entry.is_empty()
            || self.entry.contains("..")
            || self.entry.contains('\\')
            || self.entry.contains(':')
        {
            return Err(format!("mod.json: entry {:?} must be a file in the mod's folder, such as main.lua", self.entry));
        }
        if self.settings.len() > 24 {
            return Err("mod.json: at most 24 settings".into());
        }
        for (key, s) in &self.settings {
            if !valid_id(key) || s.label.len() > 120 || s.description.len() > 512 {
                return Err(format!("mod.json: setting {key:?}: its name may use only a to z, 0 to 9 and . _ -, its label at most 120 letters and its description 512"));
            }
            if s.kind == "number"
                && !(s
                    .min
                    .zip(s.max)
                    .is_some_and(|(a, b)| a.is_finite() && b.is_finite() && a <= b)
                    && s.step.is_some_and(|v| v.is_finite() && v > 0.))
            {
                return Err(format!(
                    "mod.json: setting {key}: a number needs min, max and a step above 0"
                ));
            }
            if s.kind == "choice"
                && (s.choices.is_empty()
                    || s.choices.len() > 32
                    || s.choices.iter().any(|c| c.len() > 128))
            {
                return Err(format!("mod.json: setting {key}: choices must be 1 to 32 texts of at most 128 letters"));
            }
            if !s.accepts(&s.default) {
                return Err(format!("mod.json: setting {key}: type must be boolean, number, string or choice, and default must fit it"));
            }
        }
        Ok(())
    }
}

impl Setting {
    pub fn accepts(&self, v: &Value) -> bool {
        match self.kind.as_str() {
            "boolean" => v.is_boolean(),
            "number" => v.as_f64().is_some_and(|v| {
                v.is_finite()
                    && self.min.is_some_and(|a| v >= a)
                    && self.max.is_some_and(|b| v <= b)
            }),
            "string" => v
                .as_str()
                .is_some_and(|s| s.chars().count() <= 128 && !s.chars().any(char::is_control)),
            "choice" => v
                .as_str()
                .is_some_and(|s| self.choices.iter().any(|c| c == s)),
            _ => false,
        }
    }
}
