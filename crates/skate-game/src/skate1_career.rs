//! The first Skate's career while playing: what is finished, both kinds of points and the cash, kept in
//! `profiles/local/story.json`. Nothing is locked by it yet, since the film challenges between the others are not
//! playable (docs/hails-additions/65-other-skate-games.md).
use crate::career::{write_in_background, ChallengeResult};
use bevy::prelude::*;
use serde_json::{json, Value};
use skate_core::career::skate1::{Entry, Progress};
use skate_core::challenges::Completion;
use std::path::PathBuf;

#[derive(Resource)]
pub(crate) struct Skate1Career {
    pub entries: Vec<Entry>,
    pub progress: Progress,
    path: PathBuf,
}

fn pair(v: &Value) -> [i64; 2] {
    [v[0].as_i64().unwrap_or(0), v[1].as_i64().unwrap_or(0)]
}

fn entries(file: &Value) -> Vec<Entry> {
    file["challenges"].as_array().into_iter().flatten().filter_map(|c| {
        Some(Entry {
            id: c["id"].as_str()?.to_owned(),
            any_of: c["any_of"].as_array().into_iter().flatten().filter_map(|t| t.as_str().map(str::to_owned)).collect(),
            and: c["and"].as_str().map(str::to_owned),
            needs: pair(&c["needs"]),
            gives: pair(&c["gives"]),
            cash: c["cash"].as_i64().unwrap_or(0),
            brings: c["marks"].as_array().into_iter().flatten().filter_map(Value::as_str)
                .flat_map(|m| m.split(';')).filter_map(|m| m.strip_prefix("u=c:").map(str::to_ascii_lowercase)).collect(),
        })
    }).collect()
}

fn progress(save: &Value) -> Progress {
    Progress {
        finished: save["finished"].as_array().into_iter().flatten().filter_map(|t| t.as_str().map(str::to_ascii_lowercase)).collect(),
        points: pair(&save["points"]),
        cash: save["cash"].as_i64().unwrap_or(0),
    }
}

fn saved(p: &Progress) -> Value {
    json!({"version": 1, "finished": p.finished, "points": p.points, "cash": p.cash})
}

fn read(path: PathBuf) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

fn load(mut commands: Commands, config: Res<crate::config::Config>) {
    let Some(file) = read(config.asset_root.join("private/career.json")) else { return };
    let path = crate::user_settings::dir(&config.asset_root).join("profiles/local/story.json");
    let career = Skate1Career { entries: entries(&file), progress: read(path.clone()).map(|s| progress(&s)).unwrap_or_default(), path };
    info!("SKATE_STORY {} records, {} finished, points {:?}, cash {}", career.entries.len(), career.progress.finished.len(),
        career.progress.points, career.progress.cash);
    commands.insert_resource(career);
}

fn update(career: Option<ResMut<Skate1Career>>, mut results: MessageReader<ChallengeResult>) {
    let Some(mut career) = career else { return };
    for r in results.read().filter(|r| matches!(r.completion, Completion::Owned | Completion::Killed)) {
        let Skate1Career { entries, progress, path } = &mut *career;
        let Some(reward) = progress.finish(&r.challenge, entries) else { continue };
        info!("SKATE_STORY finished {} first={} points {:?} cash {} open={}", r.challenge, reward.first, reward.points, reward.cash,
            progress.open(entries).count());
        write_in_background(path.clone(), saved(progress).to_string());
    }
}

/// `sdk.career`'s `story`.
pub(crate) fn snapshot(world: &World) -> Value {
    let Some(c) = world.get_resource::<Skate1Career>() else { return Value::Null };
    json!({"points": c.progress.points, "cash": c.progress.cash, "finished": c.progress.finished, "riders": c.progress.riders(&c.entries).collect::<Vec<_>>(),
        "open": c.progress.open(&c.entries).map(|e| &e.id).collect::<Vec<_>>()})
}

pub(crate) fn install(app: &mut App) {
    app.add_systems(Startup, load)
        .add_systems(Update, update.after(crate::challenges::CareerResultSet).run_if(crate::challenges::opted_in));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_save_round_trips() {
        let p = Progress { finished: ["a".to_owned()].into(), points: [5, 2], cash: 150 };
        assert_eq!(progress(&saved(&p)), p);
        assert_eq!(progress(&json!({})), Progress::default());
    }

    #[test]
    fn the_discs_career_opens_with_the_lesson_and_the_spots() {
        let Some(root) = std::env::var_os("SKATE1_ASSET_ROOT").map(PathBuf::from) else { return };
        let all = entries(&read(root.join("private/career.json")).expect("career.json"));
        let mut p = Progress::default();
        let open = |p: &Progress| p.open(&all).map(|e| e.id.clone()).collect::<Vec<_>>();
        let first = open(&p);
        assert!(first.contains(&"fp_u2_tutorial01".to_owned()) && first.contains(&"fp_u1_ownspot01".to_owned()));
        assert!(!first.contains(&"he_u1_film01".to_owned()) && !first.contains(&"he_u2_photo01".to_owned()));
        for id in ["fp_u2_tutorial01", "fp_u2_tutorial02", "fp_u2_tutorial04", "fp_u2_tutorial05", "he_u1_film01", "he_u1_skate01"] {
            assert!(open(&p).contains(&id.to_owned()), "{id} is open in its turn");
            p.finish(id, &all);
        }
        assert_eq!(p.riders(&all).collect::<Vec<_>>(), ["ip_shingo"]);
        assert!(open(&p).contains(&"he_u2_follow01".to_owned()), "the first five points open the next mission");
    }
}
