//! The front end's objective titles per challenge (setup's `objective_titles`, research b947 section 1): the Challenge
//! Map's GetChallengeNumObjectives / GetChallengeObjectiveTitle (8264C9C8, 8264CD98, 8264D130) read them. Details:
//! docs/hails-additions/42-challenges.md#challenge-map-objectives
use crate::fe_language::{format_string, template, Arg, NumberFormat};
use bevy::prelude::Resource;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;

/// What 8264D130 returns when it cannot build a title.
pub(crate) const NOT_VALID: &str = "#OBJECTIVE NOT VALID!";

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(crate) struct Entry {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub arg: Option<String>,
    /// A death race's killed it time (seconds).
    #[serde(default)]
    pub seconds: Option<f32>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub(crate) struct Sides {
    #[serde(default)]
    pub owned: Vec<Entry>,
    #[serde(default)]
    pub killed: Vec<Entry>,
}

impl Sides {
    pub fn side(&self, killed: bool) -> &[Entry] {
        if killed { &self.killed } else { &self.owned }
    }
}

/// Challenge id -> titles, from every family list of the export; a mod's challenge rows join through the same file.
#[derive(Resource, Clone, Default)]
pub(crate) struct ObjectiveTitles(pub Arc<HashMap<String, Sides>>);

#[derive(Deserialize)]
struct Row {
    id: String,
    #[serde(default)]
    objective_titles: Option<Sides>,
}

pub(crate) fn load(assets: &Path) -> ObjectiveTitles {
    let Ok(bytes) = std::fs::read(assets.join("private/challenges.json")) else { return ObjectiveTitles::default() };
    let Ok(file) = serde_json::from_slice::<BTreeMap<String, serde_json::Value>>(&bytes) else { return ObjectiveTitles::default() };
    let mut map = HashMap::new();
    for rows in file.into_values().filter(|v| v.is_array()) {
        for row in serde_json::from_value::<Vec<serde_json::Value>>(rows).unwrap_or_default() {
            if let Ok(Row { id, objective_titles: Some(t) }) = serde_json::from_value::<Row>(row) {
                map.insert(id, t);
            }
        }
    }
    ObjectiveTitles(Arc::new(map))
}

/// 8264D130's text for one entry: `#` + the localized id with its argument; a death race's killed title adds the
/// time ("#%s %s"). NOT RETAIL YET: the time uses the race rows' format; the flags value 1 it passes is not decoded.
pub(crate) fn text(entry: Option<&Entry>, language: &BTreeMap<String, String>, numbers: &NumberFormat,
    durations: &skate_core::challenges::timers::DurationFormat) -> String {
    let Some(Entry { id: Some(id), arg, seconds }) = entry else { return NOT_VALID.into() };
    let args: Vec<Arg> = arg.iter().map(|a| Arg::Text(a.clone())).collect();
    let title = format_string(numbers, template(language, id), &args);
    match seconds {
        Some(s) => format!("#{title} {}", durations.time_text(*s)),
        None => format!("#{title}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_format_like_8264d130() {
        let language = BTreeMap::from([
            ("ID_A".to_string(), "Land {0} tricks".to_string()),
            ("ID_OBJECTIVE_DEATH_RACE_KILL".to_string(), "Beat".to_string()),
        ]);
        let n = NumberFormat::default();
        let d = skate_core::challenges::timers::DurationFormat::default();
        let a = Entry { id: Some("ID_A".into()), arg: Some("5".into()), seconds: None };
        assert_eq!(text(Some(&a), &language, &n, &d), "#Land 5 tricks");
        let kill = Entry { id: Some("ID_OBJECTIVE_DEATH_RACE_KILL".into()), arg: None, seconds: Some(90.0) };
        assert_eq!(text(Some(&kill), &language, &n, &d), "#Beat 01:30.00");
        assert_eq!(text(Some(&Entry::default()), &language, &n, &d), NOT_VALID);
        assert_eq!(text(None, &language, &n, &d), NOT_VALID);
    }
}
