//! Challenge courses (missions.big hulls, `private/hulls/<hull>.skate`) loaded over the district while a challenge or
//! a contest round wants them, and removed after: render, collision and rails. Details:
//! docs/hails-additions/42-challenges.md#challenge-courses-runtime-load
use crate::map_render::{MapEntity, SceneCommands, StagedAssets};
use bevy::prelude::*;
use serde::Deserialize;
use skate_core::physics::board_world::{BoardWorld, WorldMark};
use skate_data::skate_map::SkateMap;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};

/// The exported courses: which hulls exist and which a challenge loads with it.
#[derive(Default, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct HullCatalog {
    #[serde(default)]
    pub files: BTreeSet<String>,
    #[serde(default)]
    pub by_challenge: BTreeMap<String, Vec<String>>,
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    hulls: HullCatalog,
}

impl HullCatalog {
    pub(crate) fn load(assets: &Path) -> Self {
        let path = assets.join("private/challenges.json");
        std::fs::read(&path).ok().and_then(|data| serde_json::from_slice::<File>(&data).ok()).map_or_else(Self::default, |f| f.hulls)
    }

    pub(crate) fn path(assets: &Path, hull: &str) -> PathBuf {
        assets.join("private/hulls").join(format!("{hull}.skate"))
    }
}

/// A course's entities (also `MapEntity`, so a map change retires them with the map).
#[derive(Component, Clone, Debug)]
pub(crate) struct CourseEntity {
    pub hull: String,
}

struct Prepared {
    map: SkateMap,
    collision: BoardWorld,
    rails: crate::grind_world::StaticProvider,
}

struct Loaded {
    hull: String,
    collision: BoardWorld,
    rails: crate::grind_world::StaticProvider,
    entities: Vec<Entity>,
}

/// Who wants which course; mods add their own requests by name.
#[derive(Resource, Default)]
pub(crate) struct CourseHulls {
    catalog: Option<HullCatalog>,
    generation: u64,
    /// Mod requests: owner -> hulls.
    requested: BTreeMap<String, BTreeSet<String>>,
    pending: HashMap<String, std::sync::Mutex<mpsc::Receiver<Result<Prepared, String>>>>,
    failed: BTreeSet<String>,
    loaded: Vec<Loaded>,
    base: Option<(WorldMark, Arc<crate::grind_world::StaticProvider>)>,
    physics_dirty: bool,
}

impl CourseHulls {
    /// Every named hull is in the world (or failed to load, so a run does not wait on it forever).
    pub(crate) fn ready(&self, hulls: &[String]) -> bool {
        hulls.iter().all(|h| self.failed.contains(h) || (self.loaded.iter().any(|l| &l.hull == h) && !self.physics_dirty)
            || !self.catalog.as_ref().is_some_and(|c| c.files.contains(h)))
    }

    pub(crate) fn request(&mut self, owner: &str, hull: &str, loaded: bool) {
        if loaded {
            self.requested.entry(owner.to_owned()).or_default().insert(hull.to_owned());
        } else if let Some(set) = self.requested.get_mut(owner) {
            set.remove(hull);
            if set.is_empty() {
                self.requested.remove(owner);
            }
        }
    }

    pub(crate) fn clear_owner(&mut self, owner: &str) {
        self.requested.remove(owner);
    }

    pub(crate) fn clear_requests(&mut self) {
        self.requested.clear();
    }

    /// [`Self::ready`] for a challenge's own hulls plus a round's.
    pub(crate) fn ready_for(&self, challenge: &str, round: &[String]) -> bool {
        let own = self.catalog.as_ref().and_then(|c| c.by_challenge.get(challenge)).cloned().unwrap_or_default();
        self.ready(&own) && self.ready(round)
    }

    /// No course is laid over the world: its end is the map's (park_edit.rs swaps the placed pieces there).
    pub(crate) fn off_the_world(&self) -> bool {
        self.loaded.is_empty() && self.base.is_none()
    }

    pub(crate) fn loaded(&self) -> impl Iterator<Item = &str> {
        self.loaded.iter().map(|l| l.hull.as_str())
    }
}

fn prepare(path: PathBuf, material: skate_core::physics::contact::RetailContactMaterial) -> Result<Prepared, String> {
    let data = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let map = SkateMap::parse(&data)?;
    let collision = crate::skate_world::course_collision(&map, material)?;
    let rails = crate::grind_world::StaticProvider::new(Some(&map))?;
    Ok(Prepared { map, collision, rails })
}

/// The hulls the running challenges want, in a stable order: each family's challenge hulls, then the contest round's
/// own, then mod requests.
pub(crate) fn wanted(world: &World, catalog: &HullCatalog, requested: &BTreeSet<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |names: &[String]| {
        for n in names {
            if catalog.files.contains(n) && !out.contains(n) {
                out.push(n.clone());
            }
        }
    };
    let by = |id: &str| catalog.by_challenge.get(id).cloned().unwrap_or_default();
    if let Some(run) = world.get_resource::<crate::challenges::Challenges>().and_then(|c| c.run.as_ref()) {
        add(&by(&run.challenge.id));
    }
    if let Some(state) = world.get_resource::<crate::contest_host::Contests>().and_then(|c| c.run.as_ref()) {
        add(&by(&state.contest.id));
        add(&crate::contest_host::round_hulls(state));
    }
    if let Some(state) = world.get_resource::<crate::race_host::Races>().and_then(|r| r.run.as_ref()) {
        add(&by(&state.race.id));
    }
    if let Some(ftl) = world.get_resource::<crate::ftl_host::FollowTheLeader>() {
        // Follow the leader, photo and film runs, then Hall of Meat, 1-up and own the lot activities.
        for id in [ftl.run.as_ref().map(|s| &s.data.id), ftl.hom.as_ref().map(|s| &s.data.id),
            ftl.one_up.as_ref().map(|s| &s.data.id), ftl.skate_game.as_ref().map(|s| &s.data.id), ftl.activity.as_ref().map(|s| &s.data.id)].into_iter().flatten() {
            add(&by(id));
        }
    }
    add(&requested.iter().cloned().collect::<Vec<_>>());
    out
}

fn spawn_render(world: &mut World, hull: &str, map: &SkateMap) -> (Vec<Entity>, usize) {
    let config = world.resource::<crate::config::Config>();
    let asset_root = config.asset_root.clone();
    let district = world.get_resource::<crate::map_transition::CurrentMap>().map(|m| m.name.clone()).unwrap_or_default();
    let environment = crate::retail_sky::SkyPackage::load(&asset_root, &district)
        .map(|s| s.environment())
        .unwrap_or_default();
    let tuning = crate::retail_render::MaterialTuning::load(&asset_root);
    let mut meshes = StagedAssets::<Mesh>::staged(world);
    let mut materials = StagedAssets::<crate::retail_render::WorldMaterial>::staged(world);
    let mut images = StagedAssets::<Image>::staged(world);
    let mut buffers = StagedAssets::<bevy::render::storage::ShaderStorageBuffer>::staged(world);
    let mut commands = SceneCommands::default();
    let stats = crate::skate_world::spawn(map, &tuning, &environment, &mut commands, &mut meshes, &mut materials,
        &mut images, &mut buffers);
    meshes.publish_now(world);
    images.publish_now(world);
    materials.publish_now(world);
    buffers.publish_now(world);
    let before: std::collections::HashSet<Entity> = world.query_filtered::<Entity, With<MapEntity>>().iter(world).collect();
    commands.apply_now(world);
    let spawned: Vec<Entity> = world.query_filtered::<Entity, With<MapEntity>>().iter(world)
        .filter(|e| !before.contains(e)).collect();
    for &e in &spawned {
        world.entity_mut(e).insert(CourseEntity { hull: hull.to_owned() });
    }
    (spawned, stats.draws)
}

fn despawn(world: &mut World, entities: &[Entity]) {
    for &e in entities {
        if let Ok(entity) = world.get_entity_mut(e) {
            entity.despawn();
        }
    }
}

/// Re-lays the physics: the world cut back to the map, then every loaded course appended in order; the rails merged.
fn apply_physics(state: &mut CourseHulls, physics: &mut crate::physics::GamePhysics) -> bool {
    if state.loaded.is_empty() {
        let Some((mark, rails)) = state.base.take() else { return true };
        match physics.truncate_courses(mark) {
            Some(Ok(())) => {
                physics.set_grind_world(rails);
                true
            }
            Some(Err(error)) => {
                error!("SKATE_COURSE unload: {error}");
                true
            }
            None => {
                state.base = Some((mark, rails));
                false
            }
        }
    } else {
        let (mark, base_rails) = state
            .base
            .get_or_insert_with(|| (physics.world().mark(), Arc::clone(physics.grind_world())))
            .clone();
        match physics.truncate_courses(mark) {
            Some(Ok(())) => {}
            Some(Err(error)) => {
                error!("SKATE_COURSE relay: {error}; courses dropped from physics until the next change");
                state.base = None;
                return true;
            }
            None => return false,
        }
        for course in &state.loaded {
            if let Some(Err(error)) = physics.append_course(&course.collision) {
                error!("SKATE_COURSE {}: {error}", course.hull);
            }
        }
        physics.set_grind_world(Arc::new(base_rails.merged(state.loaded.iter().map(|l| &l.rails))));
        true
    }
}

fn notify(world: &mut World, hull: &str, state: &str) {
    if let Some(mut challenges) = world.get_resource_mut::<crate::challenges::Challenges>() {
        challenges.mods.events.push(serde_json::json!({ "name": "course", "hull": hull, "state": state }));
    }
}

pub(crate) fn update(world: &mut World) {
    let Some(mut state) = world.remove_resource::<CourseHulls>() else { return };
    let generation = world.get_resource::<crate::map_transition::CurrentMap>().map_or(0, |m| m.generation);
    if generation != state.generation {
        // A new map brought a new physics world; its own entities retired the courses' (MapEntity).
        state.generation = generation;
        state.loaded.clear();
        state.pending.clear();
        state.failed.clear();
        state.base = None;
        state.physics_dirty = false;
    }
    let asset_root = world.resource::<crate::config::Config>().asset_root.clone();
    let catalog = state.catalog.get_or_insert_with(|| HullCatalog::load(&asset_root)).clone();
    let requested: BTreeSet<String> = state.requested.values().flatten().cloned().collect();
    let wanted = wanted(world, &catalog, &requested);
    let mut changed = false;

    let gone: Vec<usize> = (0..state.loaded.len()).filter(|&i| !wanted.contains(&state.loaded[i].hull)).collect();
    for i in gone.into_iter().rev() {
        let course = state.loaded.remove(i);
        despawn(world, &course.entities);
        info!("SKATE_COURSE unload {}", course.hull);
        notify(world, &course.hull, "unloaded");
        changed = true;
    }
    state.pending.retain(|hull, _| wanted.contains(hull));
    state.failed.retain(|hull| wanted.contains(hull));

    let material = world.get_resource::<crate::physics::GamePhysics>().map(|p| p.settings.floor_material);
    for hull in &wanted {
        if state.loaded.iter().any(|l| &l.hull == hull) || state.pending.contains_key(hull) || state.failed.contains(hull) {
            continue;
        }
        let Some(material) = material else { break };
        let (send, receive) = mpsc::channel();
        let path = HullCatalog::path(&asset_root, hull);
        let spawned = std::thread::Builder::new().name(format!("course {hull}")).spawn(move || {
            let _ = send.send(prepare(path, material));
        });
        match spawned {
            Ok(_) => {
                info!("SKATE_COURSE load {hull}");
                state.pending.insert(hull.clone(), std::sync::Mutex::new(receive));
            }
            Err(error) => {
                error!("SKATE_COURSE {hull}: {error}");
                state.failed.insert(hull.clone());
            }
        }
    }

    let done: Vec<(String, Result<Prepared, String>)> = state
        .pending
        .iter()
        .filter_map(|(hull, receive)| match receive.lock().map_or(Err(mpsc::TryRecvError::Disconnected), |r| r.try_recv()) {
            Ok(result) => Some((hull.clone(), result)),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some((hull.clone(), Err("the loader stopped".into()))),
        })
        .collect();
    for (hull, result) in done {
        state.pending.remove(&hull);
        match result {
            Ok(prepared) => {
                let started = std::time::Instant::now();
                let (entities, draws) = spawn_render(world, &hull, &prepared.map);
                info!(
                    "SKATE_COURSE ready {hull} tris={} rails={} draws={draws} spawn_ms={:.1}",
                    prepared.collision.triangles().len(),
                    prepared.map.rails.len(),
                    started.elapsed().as_secs_f64() * 1000.0
                );
                notify(world, &hull, "ready");
                state.loaded.push(Loaded { hull, collision: prepared.collision, rails: prepared.rails, entities });
                changed = true;
            }
            Err(error) => {
                error!("SKATE_COURSE {hull}: {error}");
                notify(world, &hull, "failed");
                state.failed.insert(hull);
            }
        }
    }

    if changed || state.physics_dirty {
        if let Some(mut physics) = world.get_resource_mut::<crate::physics::GamePhysics>() {
            state.physics_dirty = !apply_physics(&mut state, &mut physics);
        }
    }
    world.insert_resource(state);
}

pub(crate) struct CourseHullsPlugin;

impl Plugin for CourseHullsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CourseHulls>().add_systems(Update, update.run_if(crate::challenges::opted_in));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalog_reads_the_export_and_tolerates_an_old_one() {
        let dir = std::env::temp_dir().join(format!("skate-course-catalog-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("private")).unwrap();
        std::fs::write(dir.join("private/challenges.json"),
            r#"{"format":"skate3rust.challenges","version":1,"challenges":[],"hulls":{"files":["street_univ_01","a_r1"],"by_challenge":{"street_univ_01":["street_univ_01"]}}}"#).unwrap();
        let catalog = HullCatalog::load(&dir);
        assert!(catalog.files.contains("a_r1"));
        assert_eq!(catalog.by_challenge["street_univ_01"], ["street_univ_01"]);
        std::fs::write(dir.join("private/challenges.json"), r#"{"format":"skate3rust.challenges","version":1,"challenges":[]}"#).unwrap();
        assert_eq!(HullCatalog::load(&dir), HullCatalog::default());
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(HullCatalog::path(Path::new("x"), "h"), Path::new("x").join("private/hulls").join("h.skate"));
    }

    #[test]
    fn wanted_keeps_only_exported_hulls_once_in_order() {
        let catalog = HullCatalog {
            files: ["a", "b", "c"].iter().map(|s| s.to_string()).collect(),
            by_challenge: BTreeMap::new(),
        };
        let requested: BTreeSet<String> = ["c", "missing", "a"].iter().map(|s| s.to_string()).collect();
        let world = World::new();
        assert_eq!(wanted(&world, &catalog, &requested), ["a", "c"]);
        let mut state = CourseHulls { catalog: Some(catalog), ..Default::default() };
        assert!(state.ready(&["missing".into()]), "a hull the export does not have never holds a run");
        assert!(!state.ready(&["a".into()]));
        state.failed.insert("a".into());
        assert!(state.ready(&["a".into()]), "a failed load releases the run");
    }

    #[test]
    fn a_run_waits_for_its_course_then_starts_with_or_without_it() {
        let catalog = HullCatalog {
            files: ["h".to_string()].into_iter().collect(),
            by_challenge: BTreeMap::from([("hom_x".to_string(), vec!["h".to_string()])]),
        };
        let mut courses = CourseHulls { catalog: Some(catalog), ..Default::default() };
        let hold = crate::ftl_host::hold_for_course;
        let mut wait = Some(0.0);
        assert!(hold(&mut wait, Some(&courses), "hom_x", 0.5));
        assert_eq!(wait, Some(0.5));
        assert!(!hold(&mut Some(0.0), Some(&courses), "hom_other", 0.5), "a row without a course starts at once");
        assert!(!hold(&mut Some(0.0), None, "hom_x", 0.5), "no course system: no wait");
        let mut late = Some(crate::contest_host::COURSE_WAIT_SECONDS);
        assert!(!hold(&mut late, Some(&courses), "hom_x", 0.5), "the wait ends");
        assert_eq!(late, None);
        courses.failed.insert("h".into());
        assert!(!hold(&mut wait, Some(&courses), "hom_x", 0.5));
        assert_eq!(wait, None);
        assert!(!hold(&mut wait, Some(&courses), "hom_x", 0.5), "started runs never wait again");
    }

    #[test]
    fn mod_requests_belong_to_their_mod_and_go_with_it() {
        let mut state = CourseHulls::default();
        state.request("dev.a", "h1", true);
        state.request("dev.b", "h1", true);
        state.request("dev.a", "h2", true);
        state.clear_owner("dev.a");
        assert_eq!(state.requested.values().flatten().cloned().collect::<Vec<_>>(), ["h1"]);
        state.request("dev.b", "h1", false);
        assert!(state.requested.is_empty());
    }
}
