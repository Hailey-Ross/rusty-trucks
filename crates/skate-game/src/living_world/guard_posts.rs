//! The security guards of the first Skate's guarded places: one walks each of the disc's guard routes while a player is near.
//! Details: docs/hails-additions/65-other-skate-games.md#the-first-skates-security-guards

use super::{LivingWorldObservers, LivingWorldSettings, NetRole, PopulationState};
use bevy::prelude::*;
use serde::Deserialize;
use skate_core::living_world::peds::skate1_guard::Beat;
use skate_core::living_world::{Kind, LivingWorldId};
use std::collections::BTreeMap;
use std::path::Path;

/// The `livingworld_entities` record of a guard.
const GUARD: &str = "security01";

/// When a guard is there. Ours: the program's rule was not found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GuardRules {
    pub enabled: bool,
    /// It comes when a player is this near to its route, and leaves when everyone is farther than `far`.
    pub near: f32,
    pub far: f32,
}

impl Default for GuardRules {
    fn default() -> Self {
        Self { enabled: true, near: 90.0, far: 130.0 }
    }
}

#[derive(Deserialize)]
struct Export {
    version: u32,
    routes: BTreeMap<String, Vec<[f32; 3]>>,
}

/// `private/living_world/<map>.guards.json`: the routes by the name of their first point.
fn load(asset_root: &Path, map: &str) -> Result<BTreeMap<String, Beat>, String> {
    let bytes = std::fs::read(asset_root.join(format!("private/living_world/{map}.guards.json"))).map_err(|e| e.to_string())?;
    let export: Export = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if export.version != 1 {
        return Err(format!("unknown version {}", export.version));
    }
    Ok(export.routes.into_iter().filter_map(|(name, points)| Some((name, Beat::new(points)?))).collect())
}

#[derive(Resource, Default)]
pub(crate) struct GuardPosts {
    map: Option<String>,
    routes: BTreeMap<String, Beat>,
    /// Route -> its guard and how many points it has passed.
    live: BTreeMap<String, (LivingWorldId, u32)>,
}

impl GuardPosts {
    /// The point of its route the guard `ped` at `at` walks to.
    pub(crate) fn post(&mut self, ped: LivingWorldId, at: [f32; 3]) -> Option<[f32; 3]> {
        let (name, (_, step)) = self.live.iter_mut().find(|(_, l)| l.0 == ped)?;
        let beat = self.routes.get(name)?;
        if beat.reached(*step, at) {
            *step = beat.wrap(*step + 1);
        }
        Some(beat.point(*step))
    }

    fn apply(&mut self, state: &mut PopulationState, rules: &GuardRules, players: &[[f32; 3]], spawning: bool) {
        self.live.retain(|_, l| state.world.is_placed(l.0));
        for (name, beat) in &self.routes {
            let near = players.iter().map(|p| beat.distance(*p)).fold(f32::INFINITY, f32::min);
            match self.live.get(name) {
                Some(&(ped, _)) if near > rules.far => {
                    info!("PED_GUARD {name} leaves ped=#{}", ped.serial);
                    state.despawn_placed(ped);
                    self.live.remove(name);
                }
                None if spawning && near <= rules.near => {
                    let step = beat.farthest(players);
                    let (at, next) = (beat.point(step), beat.point(beat.wrap(step + 1)));
                    let heading = (next[0] - at[0]).atan2(next[2] - at[2]);
                    let ped = state.spawn_placed(Kind::Pedestrian, GUARD, super::name_hash(&format!("guard:{name}")), at, heading);
                    info!("PED_GUARD {name} comes ped=#{} at [{:.1}, {:.1}, {:.1}]", ped.serial, at[0], at[1], at[2]);
                    self.live.insert(name.clone(), (ped, step));
                }
                _ => {}
            }
        }
    }
}

/// Once per fixed step, before the population's records go out.
pub(crate) fn step_guards(
    settings: Res<LivingWorldSettings>,
    observers: Res<LivingWorldObservers>,
    config: Res<crate::config::Config>,
    data: Res<super::peds::PedData>,
    mut state: ResMut<PopulationState>,
    mut posts: ResMut<GuardPosts>,
) {
    // A client mirrors the host's records.
    if settings.net_role == NetRole::Client {
        return;
    }
    let Some((map, _)) = state.loaded_for.clone().filter(|_| data.loaded_for == state.loaded_for && data.ready()) else { return };
    let rules = &settings.ped_brain.guards;
    if posts.map.as_ref() != Some(&map) {
        posts.routes = if data.graph_of(GUARD).is_some_and(|g| g.guards) {
            load(&config.asset_root, &map).inspect_err(|e| info!("PED_GUARD no routes on {map}: {e}")).unwrap_or_default()
        } else {
            BTreeMap::new()
        };
        posts.map = Some(map);
    }
    if posts.routes.is_empty() {
        return;
    }
    let on = settings.enabled && settings.pedestrians.enabled && rules.enabled && !observers.online;
    let players: Vec<[f32; 3]> = if on { observers.observers.iter().map(|o| o.position).collect() } else { Vec::new() };
    posts.apply(&mut state, rules, &players, settings.free_play.is_none());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guard_comes_near_its_route_walks_it_and_leaves() {
        let (mut state, rules) = (PopulationState::default(), GuardRules::default());
        let beat = Beat::new(vec![[0.0; 3], [10.0, 0.0, 0.0], [10.0, 0.0, 10.0], [0.0, 0.0, 10.0]]).unwrap();
        let mut posts = GuardPosts { map: None, routes: BTreeMap::from([("a".into(), beat)]), live: BTreeMap::new() };
        posts.apply(&mut state, &rules, &[[200.0, 0.0, 0.0]], true);
        assert!(posts.live.is_empty());
        posts.apply(&mut state, &rules, &[[50.0, 0.0, 0.0]], false);
        assert!(posts.live.is_empty(), "Free Play spawns nobody");
        posts.apply(&mut state, &rules, &[[50.0, 0.0, 0.0]], true);
        let (ped, step) = posts.live["a"];
        assert_eq!(step, 3, "the point farthest from the player");
        assert_eq!(posts.post(ped, [0.0, 0.0, 10.0]), Some([0.0; 3]), "on to the next one");
        assert_eq!(posts.post(ped, [0.0, 0.0, 5.0]), Some([0.0; 3]));
        posts.apply(&mut state, &rules, &[[120.0, 0.0, 0.0]], true);
        assert_eq!(posts.live["a"].0, ped, "it stays a while");
        posts.apply(&mut state, &rules, &[], true);
        assert!(posts.live.is_empty() && !state.world.is_placed(ped));
    }

    #[test]
    fn a_map_without_routes_has_no_guards() {
        assert!(load(Path::new("no-such-asset-root"), "City").is_err());
    }
}
