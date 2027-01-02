//! Standing challenge hosts: the one place that decides which pros stand at the challenge spots of the running map.
//! Details: docs/hails-additions/26g-living-world-ped-interactions.md#standing-pros-the-host-controller-2026-12-30

use super::{LivingWorldObservers, LivingWorldSettings, NetRole, PopulationState};
use bevy::prelude::*;
use serde::Deserialize;
use skate_core::living_world::marquee_hosts::{heading, position, wanted, Host, HostId, HostRules, HostView, Matrix, Standing};
use skate_core::living_world::{Kind, LivingWorldId, Vec3 as Point};
use std::collections::BTreeMap;
use std::path::Path;

pub(crate) const FILE: &str = "private/living_world/marquee_hosts.json";

#[derive(Deserialize)]
struct Export {
    version: u32,
    hosts: Vec<Row>,
}

#[derive(Deserialize)]
struct Row {
    challenge: String,
    element: u32,
    entity_name: Option<String>,
    flag: u32,
    map: Option<String>,
    matrix: Option<Matrix>,
    /// The spot during the own challenge (setups before 2026-12-30 do not write it).
    #[serde(default)]
    challenge_matrix: Option<Matrix>,
}

/// The exported hosts that have a spot.
pub(crate) fn load(asset_root: &Path) -> Result<BTreeMap<HostId, Host>, String> {
    let bytes = std::fs::read(asset_root.join(FILE)).map_err(|e| e.to_string())?;
    let export: Export = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if export.version != 1 {
        return Err(format!("unknown version {}", export.version));
    }
    Ok(export.hosts.into_iter().filter_map(|r| {
        let host = Host { entity: r.entity_name?, map: r.map?, flag: r.flag, spot: r.matrix?, challenge_spot: r.challenge_matrix };
        Some(((r.challenge, r.element), host))
    }).collect())
}

struct Live {
    ped: LivingWorldId,
    standing: Standing,
    /// No greeting (brain `+3277` bit 0x40): set once a challenge started, and at a spawn for the own challenge.
    quiet: bool,
}

/// Every challenge host: the retail list plus the mods' changes.
#[derive(Resource, Default)]
pub(crate) struct MarqueeHosts {
    pub rules: HostRules,
    stock: Option<BTreeMap<HostId, Host>>,
    /// Owner -> host -> the mod's host (`None` = removed). Later owners win.
    edits: BTreeMap<String, BTreeMap<HostId, Option<Host>>>,
    merged: BTreeMap<HostId, Host>,
    live: BTreeMap<HostId, Live>,
    running: Option<String>,
}

impl MarqueeHosts {
    /// A mod adds or changes a host (`Some`) or removes it (`None`); it stands or leaves from the next tick.
    pub(crate) fn set(&mut self, owner: &str, id: HostId, host: Option<Host>) {
        self.edits.entry(owner.to_owned()).or_default().insert(id, host);
        self.merge();
    }

    /// Undo one change of a mod.
    pub(crate) fn reset(&mut self, owner: &str, id: &HostId) {
        if self.edits.get_mut(owner).is_some_and(|e| e.remove(id).is_some()) {
            self.merge();
        }
    }

    /// How many hosts besides `id` the mod changes.
    pub(crate) fn edit_count(&self, owner: &str, id: &HostId) -> usize {
        self.edits.get(owner).map_or(0, |e| e.len() - usize::from(e.contains_key(id)))
    }

    pub(crate) fn standing(&self, id: &HostId) -> bool {
        self.live.contains_key(id)
    }

    pub(crate) fn clear_owner(&mut self, owner: &str) {
        if self.edits.remove(owner).is_some() {
            self.merge();
        }
    }

    pub(crate) fn clear_edits(&mut self) {
        self.edits.clear();
        self.merge();
    }

    pub(crate) fn hosts(&self) -> &BTreeMap<HostId, Host> {
        &self.merged
    }

    fn merge(&mut self) {
        self.merged = self.stock.clone().unwrap_or_default();
        for (id, host) in self.edits.values().flatten() {
            match host {
                Some(host) => self.merged.insert(id.clone(), host.clone()),
                None => self.merged.remove(id),
            };
        }
    }

    fn load_stock(&mut self, asset_root: &Path) {
        if self.stock.is_some() {
            return;
        }
        self.stock = Some(match load(asset_root) {
            Ok(hosts) => {
                info!("MARQUEE_HOSTS loaded: {} placed hosts", hosts.len());
                hosts
            }
            Err(error) => {
                info!("MARQUEE_HOSTS none (refresh the game files to get them): {FILE}: {error}");
                BTreeMap::new()
            }
        });
        self.merge();
    }

    /// Bring the standing peds to `want`. `spawning` off (Free Play, 82554C68): nobody new comes.
    fn apply(&mut self, state: &mut PopulationState, want: BTreeMap<HostId, Standing>, running: Option<&str>, spawning: bool) {
        // A map load or a population reset took the peds along.
        self.live.retain(|_, l| state.world.is_placed(l.ped));
        if running.is_some() && self.running.as_deref() != running {
            self.live.values_mut().for_each(|l| l.quiet = true);
        }
        self.running = running.map(str::to_owned);
        self.live.retain(|(challenge, element), l| {
            let stays = want.get(&(challenge.clone(), *element)) == Some(&l.standing);
            if !stays {
                info!("MARQUEE_HOST {challenge}#{element} {} leaves ped=#{}", l.standing.entity, l.ped.serial);
                state.despawn_placed(l.ped);
            }
            stays
        });
        for (id, standing) in want {
            if !spawning || self.live.contains_key(&id) {
                continue;
            }
            let (challenge, element) = &id;
            let (at, yaw) = (position(&standing.spot), heading(&standing.spot));
            let ped = state.spawn_placed(Kind::Pedestrian, &standing.entity, super::name_hash(&format!("marquee_host:{challenge}#{element}")), at, yaw);
            info!("MARQUEE_HOST {challenge}#{element} {} stands ped=#{} at [{:.2}, {:.2}, {:.2}] heading {yaw:.2}", standing.entity, ped.serial, at[0], at[1], at[2]);
            let quiet = running == Some(challenge.as_str());
            self.live.insert(id, Live { ped, standing, quiet });
        }
    }
}

/// The challenge run states of every family, for the running challenge's id.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct Runs<'w> {
    challenges: Option<Res<'w, crate::challenges::Challenges>>,
    contests: Option<Res<'w, crate::contest_host::Contests>>,
    races: Option<Res<'w, crate::race_host::Races>>,
    ftl: Option<Res<'w, crate::ftl_host::FollowTheLeader>>,
}

impl Runs<'_> {
    fn running(&self) -> Option<&str> {
        let ftl = self.ftl.as_deref();
        self.challenges.as_deref().and_then(|c| c.run.as_ref()).map(|r| r.challenge.id.as_str())
            .or_else(|| self.challenges.as_deref().and_then(|c| c.tutorial.as_ref()).map(|t| t.data.id.as_str()))
            .or_else(|| self.contests.as_deref().and_then(|c| c.run.as_ref()).map(|r| r.contest.id.as_str()))
            .or_else(|| self.races.as_deref().and_then(|r| r.run.as_ref()).map(|r| r.race.id.as_str()))
            .or_else(|| ftl.and_then(|f| f.run.as_ref()).map(|r| r.data.id.as_str()))
            .or_else(|| ftl.and_then(|f| f.hom.as_ref()).map(|r| r.data.id.as_str()))
            .or_else(|| ftl.and_then(|f| f.one_up.as_ref()).map(|r| r.data.id.as_str()))
            .or_else(|| ftl.and_then(|f| f.skate_game.as_ref()).map(|r| r.data.id.as_str()))
            .or_else(|| ftl.and_then(|f| f.activity.as_ref()).map(|r| r.data.id.as_str()))
    }
}

/// Once per fixed step, before the population's records go out.
#[allow(clippy::too_many_arguments)]
pub(crate) fn step_hosts(
    settings: Res<LivingWorldSettings>,
    observers: Res<LivingWorldObservers>,
    config: Res<crate::config::Config>,
    data: Res<super::peds::PedData>,
    index: Res<super::peds::PedIndex>,
    runs: Runs,
    mut state: ResMut<PopulationState>,
    mut hosts: ResMut<MarqueeHosts>,
    mut minds: Query<&mut super::peds::PedMind>,
) {
    // A client mirrors the host's records.
    if settings.net_role == NetRole::Client {
        return;
    }
    let Some((map, _)) = state.loaded_for.clone().filter(|_| data.loaded_for == state.loaded_for && data.ready()) else { return };
    let on = settings.enabled && settings.pedestrians.enabled && settings.user_opt_ins.challenges && !observers.online;
    let hosts = &mut *hosts;
    let running = runs.running();
    let want = match (&state.data_config.pedestrians.range, on) {
        (Some(range), true) => {
            hosts.load_stock(&config.asset_root);
            let players: Vec<Point> = observers.observers.iter().map(|o| o.position).collect();
            let rules = hosts.rules;
            let category = |h: &Host| data.catalog.entities.get(&h.entity).and_then(|e| data.catalog.models.get(e.model.as_ref()?)).and_then(|m| m.category);
            let view = HostView {
                map: &map,
                players: &players,
                running,
                available: &|id| runs.challenges.as_deref().is_some_and(|c| c.available(id)),
                reach: &|h| rules.reach(range, category(h)),
            };
            wanted(&hosts.merged, &rules, &view)
        }
        _ => BTreeMap::new(),
    };
    hosts.apply(&mut state, want, running, settings.free_play.is_none());
    for live in hosts.live.values().filter(|l| l.quiet) {
        if let Some(entity) = index.0.get(&live.ped)
            && let Ok(mut mind) = minds.get_mut(*entity)
        {
            mind.brain.greet_blocked = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32) -> Matrix {
        [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [x, 0.0, 0.0, 1.0]]
    }

    fn host(entity: &str, x: f32) -> Host {
        Host { entity: entity.into(), map: "Town".into(), flag: 1, spot: at(x), challenge_spot: None }
    }

    fn step(hosts: &mut MarqueeHosts, state: &mut PopulationState, player: Point, running: Option<&str>, spawning: bool) -> Vec<String> {
        let view = HostView { map: "Town", players: &[player], running, available: &|_| true, reach: &|_| 20.0 };
        let want = wanted(&hosts.merged, &hosts.rules, &view);
        hosts.apply(state, want, running, spawning);
        assert_eq!(state.world.placed_count(), hosts.live.len());
        hosts.live.iter().map(|((c, e), l)| format!("{c}#{e} {}", l.standing.entity)).collect()
    }

    fn stock() -> MarqueeHosts {
        let mut hosts = MarqueeHosts { stock: Some(BTreeMap::from([(("a".into(), 0), host("p", 0.0))])), ..Default::default() };
        hosts.merge();
        hosts
    }

    #[test]
    fn marquee_hosts_come_near_and_leave_far() {
        let (mut hosts, mut state) = (stock(), PopulationState::default());
        assert!(step(&mut hosts, &mut state, [30.0, 0.0, 0.0], None, true).is_empty());
        assert!(step(&mut hosts, &mut state, [10.0, 0.0, 0.0], None, false).is_empty(), "Free Play spawns nobody");
        assert_eq!(step(&mut hosts, &mut state, [10.0, 0.0, 0.0], None, true), ["a#0 p"]);
        let ped = hosts.live.values().next().unwrap().ped;
        step(&mut hosts, &mut state, [11.0, 0.0, 0.0], None, true);
        assert_eq!(hosts.live.values().next().unwrap().ped, ped, "the same ped keeps standing");
        assert!(step(&mut hosts, &mut state, [30.0, 0.0, 0.0], None, true).is_empty());
    }

    #[test]
    fn marquee_hosts_come_back_after_a_population_reset_and_stop_greeting_in_a_challenge() {
        let (mut hosts, mut state) = (stock(), PopulationState::default());
        step(&mut hosts, &mut state, [0.0; 3], None, true);
        state.world.reset_world();
        step(&mut hosts, &mut state, [0.0; 3], None, true);
        let live = hosts.live.values().next().unwrap();
        assert!(state.world.is_placed(live.ped) && !live.quiet);
        step(&mut hosts, &mut state, [0.0; 3], Some("other"), true);
        step(&mut hosts, &mut state, [0.0; 3], None, true);
        assert!(hosts.live.values().next().unwrap().quiet, "until it leaves");
    }

    #[test]
    fn marquee_host_mod_edits_apply_and_end_with_the_mod() {
        let (mut hosts, mut state) = (stock(), PopulationState::default());
        step(&mut hosts, &mut state, [0.0; 3], None, true);
        hosts.set("dev.a", ("mod".into(), 0), Some(host("q", 2.0)));
        hosts.set("dev.a", ("a".into(), 0), None);
        assert_eq!(step(&mut hosts, &mut state, [0.0; 3], None, true), ["mod#0 q"]);
        hosts.set("dev.b", ("a".into(), 0), Some(host("r", 1.0)));
        assert_eq!(step(&mut hosts, &mut state, [0.0; 3], None, true), ["a#0 r", "mod#0 q"]);
        hosts.clear_owner("dev.b");
        hosts.clear_owner("dev.a");
        assert_eq!(step(&mut hosts, &mut state, [0.0; 3], None, true), ["a#0 p"]);
    }

    #[test]
    fn marquee_hosts_without_a_file_are_none() {
        let mut hosts = MarqueeHosts::default();
        hosts.load_stock(Path::new("no-such-asset-root"));
        assert!(hosts.hosts().is_empty() && hosts.stock.is_some(), "asked once");
    }

    /// `SKATE3_ASSET_ROOT=<assets>`: the installed list against the installed tables and graphs.
    #[test]
    #[ignore = "reads the converted game files"]
    fn installed_marquee_hosts_resolve() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT"));
        let hosts = load(&root).unwrap();
        assert_eq!(hosts.len(), 77);
        let tables = skate_data::ped_anim::PedTables::parse(&std::fs::read(root.join("private/living_world/tables.json")).unwrap()).unwrap();
        for (id, host) in &hosts {
            let entity = tables.catalog.entities.get(&host.entity).unwrap_or_else(|| panic!("{id:?}: unknown entity {}", host.entity));
            let model = tables.catalog.models.get(entity.model.as_ref().unwrap()).unwrap();
            assert_eq!(model.category, Some(1), "{id:?} {}", host.entity);
            assert!(tables.catalog.choose_entity(&host.entity, 1, &Default::default()).is_some_and(|l| !l.recipe.is_empty()), "{id:?}");
            let graph = super::super::ped_graph::stategraph_path(entity.ai_graph.as_ref().unwrap());
            assert_ne!(graph, super::super::ped_graph::AI_GRAPH, "{id:?} never runs the pedestrian graph");
            super::super::ped_graph::PedGraph::load(&root, &graph).unwrap();
        }
    }
}
