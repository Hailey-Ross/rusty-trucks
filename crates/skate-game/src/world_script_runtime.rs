//! Runs world script commands in play (doc 42 "World scripts"): the presentation's WorldScriptCommand requests go to
//! the instance manager (`skate_core::challenges::world_scripts`) over the exported `world_scripts` folder, with the
//! bindings of `skate_core::challenges::world_bindings`. NOT RETAIL YET: Vehicle.DetachFromSpline (logged, nil).
use bevy::prelude::*;
use std::collections::BTreeMap;
use skate_core::challenges::world_bindings::{Available, Bindings, Kind, Places, Matrix, Request, ScriptState, SEGMENT_FLOATS};
use skate_core::challenges::world_scripts::WorldScripts;

use crate::challenge_graphs::GraphLibrary;
use crate::presentation_run::Presenter;

/// Every binding a disc world script calls (b1192 section 3).
pub(crate) const BINDINGS: [&str; 22] = [
    "ChallengeTimer.AddCountdownTimer", "ChallengeTimer.ResetCountdownTimer", "ChallengeTimer.RemoveCountdownTimer",
    "Pedestrian.Spawn", "Pedestrian.Unspawn", "Pedestrian.ShowVI", "Pedestrian.GetAvailableModel",
    "Vehicle.Spawn", "Vehicle.Unspawn", "Vehicle.ShowVI", "Vehicle.GetAvailableModel", "Vehicle.DetachFromSpline",
    "Spline.GetTransform", "Spline.Start", "Spline.AttachPedestrian", "Spline.DetachPedestrian", "Spline.AttachVehicle",
    "Spline.DetachVehicle", "Spline.AddDistanceEvent", "Location.GetTransform", "Dmo.Spawn", "Dmo.Unspawn",
];

/// The world scripts as the challenge objectives read them (WorldScripting.GetSharedVars, Pedestrian.GetState), taken
/// once a frame after the scripts ran.
#[derive(Resource, Default)]
pub(crate) struct WorldScriptSnapshot(pub skate_core::challenges::api::WorldSnapshot);

#[derive(Resource, Default)]
pub(crate) struct WorldScriptRuntime {
    loaded: Option<Result<(GraphLibrary, WorldScripts, Places), String>>,
    state: ScriptState,
    rng_seed: u64,
    /// Script handle -> the placed ped or car (`SpawnChoice::Placed`).
    placed: std::collections::BTreeMap<u64, skate_core::living_world::LivingWorldId>,
    /// Seconds not yet stepped by the followers' fixed 1/60 s updates.
    follow_time: f32,
    /// A challenge ran last frame (its end drops the instances it started and their peds).
    challenge_was_active: bool,
    /// Requests for [`apply_world`] (props need the physics world and the render templates; indicators the
    /// spawn poses): Dmo.Spawn / Unspawn, ShowVI, and a copy of every ped / car spawn and unspawn.
    world_pending: Vec<Request>,
    /// Script handle -> the ped's or car's spawn transform (ShowVI's anchor).
    poses: BTreeMap<u64, Matrix>,
    /// Dmo.Spawn name -> library template (built on the first Dmo.Spawn).
    dmo_templates: Option<BTreeMap<String, String>>,
    /// Script handle -> the prop's body id and visible copy.
    dmos: BTreeMap<u64, (u32, Option<Entity>)>,
    /// The challenge ended: every script prop goes.
    dmo_clear: bool,
    /// Commands whose graph has not reached its complete state yet (an AndWait on them holds).
    waiting: Vec<u64>,
}

/// GetAvailableModel's lists from the exported entity tables: every row whose parent chain reaches the root, kept when
/// its model has a recipe (ours for retail's resident check: every census recipe is preloaded). NOT RETAIL YET: rows in
/// key order (retail: the attrib collection order, not read). A missing table gives empty lists (nil to the script).
pub(crate) fn available(tables: &std::path::Path) -> Available {
    let Ok(text) = std::fs::read_to_string(tables) else { return Available::default() };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else { return Available::default() };
    let classes = &json["classes"];
    let (Some(entities), Some(models)) = (classes["livingworld_entities"].as_object(), classes["livingworld_models"].as_object()) else {
        return Available::default();
    };
    let under = |root: &str| -> Vec<String> {
        entities
            .iter()
            .filter(|(key, _)| {
                let mut parent = entities.get(*key).and_then(|e| e["parent"].as_str());
                let mut depth = 0;
                while let Some(p) = parent.filter(|_| depth < 64) {
                    if p == root {
                        return true;
                    }
                    parent = entities.get(p).and_then(|e| e["parent"].as_str());
                    depth += 1;
                }
                false
            })
            .filter(|(_, e)| {
                e["fields"]["model"]["key"].as_str().and_then(|m| models.get(m)).and_then(|m| m["fields"]["recipe"].as_str()).is_some_and(|r| !r.is_empty())
            })
            .map(|(key, _)| key.clone())
            .collect()
    };
    Available { peds: under("regular"), vehicles: under("vehicles") }
}

/// Dmo.Spawn's name -> the model id (the `dmo_models` row's model field, 0x73061AB91FDAE615, as exported hex); the
/// dropper catalog item with that arena is the prop placed.
pub(crate) fn dmo_models(tables: &std::path::Path) -> BTreeMap<String, String> {
    let Some(json) = std::fs::read_to_string(tables).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) else { return BTreeMap::new() };
    let Some(rows) = json["classes"]["dmo_models"].as_object() else { return BTreeMap::new() };
    rows.iter()
        .filter_map(|(key, row)| Some((key.clone(), row["fields"]["Hash_73061AB91FDAE615"]["hex"].as_str()?.to_ascii_uppercase())))
        .collect()
}

/// Dmo.Spawn name -> library template: each `dmo_models` row through the dropper catalog's arena ids, and every catalog
/// item by its own name (mods may name a template directly).
fn dmo_templates(models: &BTreeMap<String, String>, catalog: Option<&crate::object_dropper::Catalog>) -> BTreeMap<String, String> {
    let Some(catalog) = catalog else { return BTreeMap::new() };
    let mut out: BTreeMap<String, String> = catalog.items.iter().map(|i| (i.name.clone(), i.name.clone())).collect();
    for (row, model) in models {
        if let Some(item) = catalog.items.iter().find(|i| i.arena.eq_ignore_ascii_case(model)) {
            out.insert(row.clone(), item.name.clone());
        }
    }
    out
}

/// Yaw about +y of a transform's forward row (the engine's heading: forward = (sin, cos) in x / z).
pub(crate) fn heading(m: &skate_core::challenges::world_bindings::Matrix) -> f32 {
    m[2][0].atan2(m[2][2])
}

pub(crate) fn places(library: &GraphLibrary) -> Result<Places, String> {
    let mut places = Places { locators: library.locators.clone(), ..Default::default() };
    for (key, spline) in &library.splines {
        let segments = spline.segments.iter().map(|s| <[f32; SEGMENT_FLOATS]>::try_from(s.as_slice()))
            .collect::<Result<Vec<_>, _>>().map_err(|_| format!("spline {key:016X}: segment is not {SEGMENT_FLOATS} floats"))?;
        places.splines.insert(*key, segments);
    }
    Ok(places)
}

pub(crate) fn install(app: &mut App) {
    app.init_resource::<WorldScriptRuntime>().init_resource::<WorldScriptSnapshot>().add_systems(Update, (run, apply_world).chain());
}

fn load(assets: &std::path::Path) -> Result<(GraphLibrary, WorldScripts, Places), String> {
    let library = GraphLibrary::load_world(&[assets.join("private").join("world_scripts")])?;
    let mut scripts = WorldScripts::new(library.instances.clone());
    scripts.natives = BINDINGS.iter().map(|b| b.to_string()).collect();
    let mut places = places(&library)?;
    places.available = available(&assets.join("private").join("living_world").join("tables.json"));
    Ok((library, scripts, places))
}

fn run(
    presenter: Option<Res<Presenter>>,
    config: Res<crate::config::Config>,
    mut rt: ResMut<WorldScriptRuntime>,
    mut population: Option<ResMut<crate::living_world::PopulationState>>,
    challenges: Option<Res<crate::challenges::Challenges>>,
    ftl: Option<Res<crate::ftl_host::FollowTheLeader>>,
    (time, pause): (Res<Time>, Option<Res<crate::pause_man::ThePauseMan>>),
    mut cars: Query<(&crate::living_world::vehicles::TrafficCar, &mut crate::living_world::vehicles::CarMotion), With<crate::living_world::vehicles::ScriptCar>>,
    mut snapshot: ResMut<WorldScriptSnapshot>,
    (peds, mut goals): (Query<(&crate::living_world::peds::Pedestrian, &crate::living_world::peds::PedBody)>, Option<ResMut<crate::living_world::peds::ScriptPedGoals>>),
) {
    // The world step's pick table refill (828A80F8), from a generator derived from the living world's session seed.
    let seed = population.as_ref().map_or(0, |p| p.world.seed());
    if rt.state.rng.is_none() || rt.rng_seed != seed {
        rt.rng_seed = seed;
        rt.state.rng = Some(skate_core::living_world::rng::Rng::new(skate_core::living_world::rng::derive(seed, &[0x5753_5049_434B])));
    }
    rt.state.refill();
    // UpdateFollowers' ped hold (8223869C = 2.5 m): the point waits while its ped is farther behind.
    let rt_ref = &mut *rt;
    for a in rt_ref.state.followers.values_mut().filter(|a| a.kind == Kind::Pedestrian) {
        let Some(id) = rt_ref.placed.get(&a.target) else { continue };
        if let Some((_, body)) = peds.iter().find(|(p, _)| p.id == *id) {
            let f = a.follower.position;
            a.follower.hold = (body.position.x - f[0]).hypot(body.position.z - f[2]).hypot(body.position.y - f[1]) > PED_HOLD_DISTANCE;
        }
    }
    // UpdateFollowers runs on the world step's bit 0 only (82859E70, b1204): no steps while a pause mode holds the world.
    let dt = if crate::pause_man::world_steps(pause.as_deref()) { time.delta_secs() } else { 0.0 };
    let (poses, ped_goals, requests) = follow(&mut rt, dt);
    {
        let rt = &mut *rt;
        for r in requests {
            carry_out(r, &mut rt.placed, &mut rt.world_pending, population.as_deref_mut());
        }
    }
    if let Some(g) = goals.as_deref_mut() {
        let live: std::collections::BTreeSet<_> = rt.placed.values().copied().collect();
        g.0.retain(|id, _| live.contains(id));
        for (handle, goal) in ped_goals {
            if let Some(id) = rt.placed.get(&handle) {
                g.0.insert(*id, goal);
            }
        }
    }
    for (handle, m) in poses {
        let Some(id) = rt.placed.get(&handle).copied() else { continue };
        if let Some((_, mut motion)) = cars.iter_mut().find(|(c, _)| c.id == id) {
            let t = Transform::from_translation(Vec3::new(m[3][0], m[3][1], m[3][2]))
                .with_rotation(crate::living_world::vehicles::car_rotation([m[2][0], m[2][1], m[2][2]]));
            motion.velocity = (t.translation - motion.curr.translation) / skate_core::challenges::spline_follow::STEP_SECONDS;
            motion.drawn_prev = t;
            motion.prev = t;
            motion.curr = t;
        }
    }
    // GetState 828A9B18 (b1205): 1 for a world script ped that is knocked down (retail: brain bits 0x04 @+0xCCD and
    // 0x40 @+0xC7C; ours: the knock-down running), 0 for anything else.
    snapshot.0.ped_states = rt.placed.iter().map(|(handle, id)| {
        let down = peds.iter().find(|(p, _)| p.id == *id).is_some_and(|(_, body)| body.player.knocked_down());
        (*handle, i32::from(down))
    }).collect();
    snapshot.0.shared_vars = match rt.loaded.as_ref() {
        Some(Ok((_, scripts, _))) => scripts.shared_vars(),
        _ => Default::default(),
    };
    let active = challenges.is_some_and(|c| c.run.is_some()) || ftl.is_some_and(|f| f.hom.is_some());
    if std::mem::replace(&mut rt.challenge_was_active, active) && !active {
        end_challenge(&mut rt, population.as_deref_mut());
    }
    let Some(presenter) = presenter else { return };
    if !rt.waiting.is_empty() {
        let complete: Vec<u64> = match rt.loaded.as_ref() {
            Some(Ok((_, scripts, _))) => rt.waiting.iter().copied()
                .filter(|g| scripts.state(*g) == Some(skate_core::challenges::world_scripts::COMPLETE_STATE)).collect(),
            _ => Vec::new(),
        };
        if !complete.is_empty() {
            rt.waiting.retain(|g| !complete.contains(g));
            info!("WORLD_SCRIPT commands complete: {:016X?}", complete);
            if let Ok(mut h) = presenter.world_script.lock() {
                h.finished.extend(complete);
            }
        }
    }
    let requests = match presenter.world_script.lock() {
        Ok(mut h) if !h.requests.is_empty() => std::mem::take(&mut h.requests),
        _ => return,
    };
    let rt = &mut *rt;
    let loaded = rt.loaded.get_or_insert_with(|| {
        let l = load(&config.asset_root);
        if let Err(e) = &l {
            warn!("WORLD_SCRIPT world scripts not loaded: {e}");
        }
        l
    });
    let mut done = Vec::new();
    if let Ok((library, scripts, places)) = loaded {
        for (guid, command) in requests {
            let mut host = Bindings::new(places, guid, &mut rt.state);
            match scripts.command(guid, &command, "challenge", &mut |n| library.graph(n), &mut host) {
                Ok(errors) => {
                    info!("WORLD_SCRIPT {guid:016X} {command}: state {:?}, {} errors", scripts.state(guid), errors.len());
                    for e in errors {
                        warn!("WORLD_SCRIPT {guid:016X} {command}: {e:?}");
                    }
                }
                Err(e) => warn!("WORLD_SCRIPT {guid:016X} {command}: {e:?}"),
            }
            for r in std::mem::take(&mut host.requests) {
                carry_out(r, &mut rt.placed, &mut rt.world_pending, population.as_deref_mut());
            }
            if !host.unported.is_empty() {
                info!("WORLD_SCRIPT bindings not ported (returned nil): {:?}", host.unported);
            }
            rt.waiting.retain(|g| *g != guid);
            if scripts.state(guid) == Some(skate_core::challenges::world_scripts::COMPLETE_STATE) {
                done.push(guid);
            } else {
                rt.waiting.push(guid);
            }
        }
    } else {
        done.extend(requests.into_iter().map(|(g, _)| g));
    }
    if let Ok(mut h) = presenter.world_script.lock() {
        h.finished.extend(done);
    }
}

/// The spline followers at their fixed 1/60 s step (once per world step, b1204) and their distance
/// events to the owning instance. NOT RETAIL YET: the poses are logged; script cars and the ped mover goal are not
/// placed by them yet.
/// UpdateFollowers holds a ped's point while the ped is farther than this behind it (8223869C, b1196).
const PED_HOLD_DISTANCE: f32 = 2.5;

/// The followers' fixed steps for this frame: the cars' last poses, and every attached ped's last goal and speed (m/s).
type Followed = (Vec<(u64, skate_core::challenges::world_bindings::Matrix)>, BTreeMap<u64, ([f32; 3], f32)>, Vec<Request>);

fn follow(rt: &mut WorldScriptRuntime, dt: f32) -> Followed {
    let mut cars = Vec::new();
    let mut peds = BTreeMap::new();
    let mut requests = Vec::new();
    if rt.state.followers.is_empty() && rt.state.timer_owner.is_empty() {
        rt.follow_time = 0.0;
        return (cars, peds, requests);
    }
    let Some(Ok((_, scripts, places))) = rt.loaded.as_mut() else { return (cars, peds, requests) };
    rt.follow_time = (rt.follow_time + dt).min(0.25);
    while rt.follow_time >= skate_core::challenges::spline_follow::STEP_SECONDS {
        rt.follow_time -= skate_core::challenges::spline_follow::STEP_SECONDS;
        let tick = rt.state.tick(places);
        for (_, handle, m) in tick.poses.into_iter().filter(|(k, _, _)| *k == Kind::Vehicle) {
            cars.retain(|(h, _)| *h != handle);
            cars.push((handle, m));
        }
        for (handle, at, speed) in tick.ped_goals {
            peds.insert(handle, (at, speed));
        }
        for (guid, id) in tick.events {
            let mut host = Bindings::new(places, guid, &mut rt.state);
            let fields = [("EventId", skate_core::challenges::graph_vm::value::Value::Num(id as f32))];
            for e in scripts.post_to(guid, &mut host, SPLINE_DISTANCE_EVENT, &fields) {
                warn!("WORLD_SCRIPT {guid:016X} splinedistanceevent {id}: {e:?}");
            }
            requests.append(&mut host.requests);
            info!("WORLD_SCRIPT {guid:016X} splinedistanceevent {id}");
        }
        for (guid, id) in tick.timers {
            let mut host = Bindings::new(places, guid, &mut rt.state);
            let fields = [("TimerID", skate_core::challenges::graph_vm::value::Value::Num(id as f32))];
            for e in scripts.post_to(guid, &mut host, crate::challenge_graph_host::TIMER_EXPIRED, &fields) {
                warn!("WORLD_SCRIPT {guid:016X} timerexpired {id}: {e:?}");
            }
            requests.append(&mut host.requests);
        }
    }
    (cars, peds, requests)
}

/// Dmo.Spawn / Unspawn (828A65F0 / 828A6918): a library prop by name at the script's transform (`object_dropper::place_prop`,
/// outside the dropper's limit and list); the challenge's end removes them all. A name without a library template is
/// logged and its handle stays empty, so its Unspawn does nothing.
/// ShowVI (peds 828A5BA0, cars alike): an indicator (`ribbon_indicator` key, `ribbon_spline_colour` row) at the target's
/// pose when called (retail copies the transform into the entry, 82D4F0B0; the manager has no later move call), gone
/// with the target (82D4F220) or the challenge.
fn apply_world(world: &mut World) {
    let dmos = std::mem::take(&mut world.resource_mut::<WorldScriptRuntime>().dmos);
    let dmos = crate::object_dropper::park_tutorial::share_script_props(world, dmos);
    world.resource_mut::<WorldScriptRuntime>().dmos = dmos;
    let (pending, clear) = {
        let mut rt = world.resource_mut::<WorldScriptRuntime>();
        (std::mem::take(&mut rt.world_pending), std::mem::take(&mut rt.dmo_clear))
    };
    if clear {
        world.resource_mut::<WorldScriptRuntime>().poses.clear();
        if let Some(mut s) = world.get_resource_mut::<crate::visual_indicators::ScriptIndicators>() {
            s.0.clear();
        }
        let gone = std::mem::take(&mut world.resource_mut::<WorldScriptRuntime>().dmos);
        for (handle, (id, entity)) in gone {
            crate::object_dropper::remove_placed(world, id, entity);
            info!("WORLD_SCRIPT dmo removed (handle {handle}): challenge ended");
        }
    }
    for r in pending {
        match r {
            Request::SpawnDmo { handle, name, transform, .. } => {
                use skate_core::math::{Basis3, Vector3};
                let row = |i: usize| [transform[i][0], transform[i][1], transform[i][2]];
                let origin = Vector3::new(transform[3][0], transform[3][1], transform[3][2]);
                if world.resource::<WorldScriptRuntime>().dmo_templates.is_none() {
                    let root = world.resource::<crate::config::Config>().asset_root.clone();
                    let models = dmo_models(&root.join("private").join("living_world").join("tables.json"));
                    let templates = dmo_templates(&models, crate::object_dropper::Catalog::load(&root).as_ref());
                    info!("WORLD_SCRIPT dmo names: {} ({} dmo_models rows)", templates.len(), models.len());
                    world.resource_mut::<WorldScriptRuntime>().dmo_templates = Some(templates);
                }
                let template = world.resource::<WorldScriptRuntime>().dmo_templates.as_ref().and_then(|t| t.get(&name).cloned());
                let Some(template) = template else {
                    warn!("WORLD_SCRIPT dmo {name} (handle {handle}): no dropper template for it");
                    continue;
                };
                match crate::object_dropper::place_prop(world, &template, origin, Basis3 { columns: [row(0), row(1), row(2)] }) {
                    Ok((id, entity)) => {
                        info!("WORLD_SCRIPT dmo {name} id={id} at {:?} (handle {handle})", [transform[3][0], transform[3][1], transform[3][2]]);
                        world.resource_mut::<WorldScriptRuntime>().dmos.insert(handle, (id, entity));
                    }
                    Err(e) => warn!("WORLD_SCRIPT dmo {name} (handle {handle}): {e}"),
                }
            }
            Request::UnspawnDmo { handle, .. } => {
                if let Some((id, entity)) = world.resource_mut::<WorldScriptRuntime>().dmos.remove(&handle) {
                    crate::object_dropper::remove_placed(world, id, entity);
                    info!("WORLD_SCRIPT dmo unspawn id={id} (handle {handle})");
                }
            }
            Request::Spawn { handle, transform, .. } => {
                world.resource_mut::<WorldScriptRuntime>().poses.insert(handle, transform);
            }
            Request::Unspawn { handle, .. } => {
                world.resource_mut::<WorldScriptRuntime>().poses.remove(&handle);
                if let Some(mut s) = world.get_resource_mut::<crate::visual_indicators::ScriptIndicators>() {
                    s.0.remove(&handle);
                }
            }
            Request::ShowIndicator { handle, indicator, color, value } => {
                let Some(mut matrix) = world.resource::<WorldScriptRuntime>().poses.get(&handle).copied() else {
                    warn!("WORLD_SCRIPT show {indicator} {color}: handle {handle} has no spawned target");
                    continue;
                };
                // 828A5A90: the value lifts the icon.
                matrix[3][1] += value as f32;
                let placement = crate::visual_indicators::Placement {
                    key: indicator.clone(),
                    locator: String::new(),
                    matrix,
                    style: None,
                    colour: Some(color.clone()),
                    // 82D4F0B0 sets the entry's drawn byte (+88) itself, which the draw list (82D4F8A8) tests, so the row's
                    // Enabled (0 on arrow_medium) does not hide it.
                    always: true,
                    fit: None,
                };
                info!("WORLD_SCRIPT show {indicator} {color} value {value} (handle {handle})");
                world.get_resource_or_init::<crate::visual_indicators::ScriptIndicators>().0.insert(handle, placement);
            }
        }
    }
}

/// cMsgSplineDistanceEvent's bus type, the graphs' splinedistanceevent handler id (828A6FF8; ws_out hom_dwtn_05).
const SPLINE_DISTANCE_EVENT: u32 = 0xB0B4_25B8;

/// The challenge ended: NOT RETAIL YET (who sends stop is not known, b1192): the instances it started are dropped
/// without their stop command and their placed peds and cars removed.
fn end_challenge(rt: &mut WorldScriptRuntime, population: Option<&mut crate::living_world::PopulationState>) {
    if let Some(Ok((_, scripts, _))) = rt.loaded.as_mut() {
        for guid in scripts.drop_owner("challenge") {
            rt.state.drop_instance(guid);
            rt.waiting.retain(|g| *g != guid);
            info!("WORLD_SCRIPT {guid:016X} dropped: challenge ended");
        }
    }
    rt.dmo_clear = true;
    rt.world_pending.clear();
    let placed = std::mem::take(&mut rt.placed);
    if let Some(p) = population {
        for id in placed.into_values() {
            p.despawn_placed(id);
        }
    }
}

/// Spawns become placed peds (they stand on the point, b1195) and script cars (moved only by their spline follower,
/// b1196); props and indicators go to [`apply_world`].
fn carry_out(
    r: Request,
    placed: &mut std::collections::BTreeMap<u64, skate_core::living_world::LivingWorldId>,
    world: &mut Vec<Request>,
    population: Option<&mut crate::living_world::PopulationState>,
) {
    match r {
        Request::SpawnDmo { .. } | Request::UnspawnDmo { .. } | Request::ShowIndicator { .. } => {
            world.push(r);
            return;
        }
        Request::Spawn { .. } | Request::Unspawn { .. } => world.push(r.clone()),
    }
    let lw = |k: &Kind| match k {
        Kind::Pedestrian => skate_core::living_world::Kind::Pedestrian,
        Kind::Vehicle => skate_core::living_world::Kind::Vehicle,
    };
    match (&r, population) {
        (Request::Spawn { guid, handle, kind, model, transform }, Some(p)) => {
            let at = [transform[3][0], transform[3][1], transform[3][2]];
            let id = p.spawn_placed(lw(kind), model, *guid, at, heading(transform));
            info!("WORLD_SCRIPT spawn {kind:?} #{} {model} at {at:?} (handle {handle})", id.serial);
            placed.insert(*handle, id);
        }
        (Request::Unspawn { handle, kind, .. }, Some(p)) => {
            if let Some(id) = placed.remove(handle) {
                p.despawn_placed(id);
                info!("WORLD_SCRIPT unspawn {kind:?} #{} (handle {handle})", id.serial);
            }
        }
        _ => info!("WORLD_SCRIPT request {r:?} (not carried out yet)"),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn heading_follows_the_forward_row_like_peds_do() {
        let mut m = skate_core::challenges::world_bindings::IDENTITY;
        m[2] = [1.0, 0.0, 0.0, 0.0];
        let h = super::heading(&m);
        assert!((h - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
        assert!((h.sin() - 1.0).abs() < 1e-6 && h.cos().abs() < 1e-6, "forward = (sin, cos) in x / z");
        assert_eq!(super::heading(&skate_core::challenges::world_bindings::IDENTITY), 0.0);
    }

    #[test]
    fn dmo_names_map_through_the_model_id_to_the_dropper_item() {
        let item = |name: &str, arena: &str| crate::object_dropper::Item {
            piece: "0".into(), name: name.into(), comp: "DMO_Misc".into(), arena: arena.into(), fps_cost: None, unlock: None, size: None, text: None,
        };
        let mut catalog = crate::object_dropper::Catalog::default();
        catalog.items = vec![item("ag_DMO_glbl_Pylon", "0000AA6403E38707"), item("other", "1")];
        let models = std::collections::BTreeMap::from([("pylon_dmo".to_string(), "0000AA6403E38707".to_string()), ("lost_dmo".into(), "99".into())]);
        let t = super::dmo_templates(&models, Some(&catalog));
        assert_eq!(t.get("pylon_dmo").map(String::as_str), Some("ag_DMO_glbl_Pylon"));
        assert_eq!(t.get("other").map(String::as_str), Some("other"), "a template name passes through");
        assert!(!t.contains_key("lost_dmo"));
        assert!(super::dmo_templates(&models, None).is_empty());
    }

    #[test]
    fn available_lists_take_every_descendant_with_a_recipe() {
        let tables = serde_json::json!({"classes": {
            "livingworld_entities": {
                "regular": {"parent": "pedestrians", "fields": {}},
                "granny": {"parent": "regular", "fields": {"model": {"key": "group"}}},
                "granny_2": {"parent": "granny", "fields": {"model": {"key": "granny_2"}}},
                "adult_1": {"parent": "regular", "fields": {"model": {"key": "adult_1"}}},
                "coach": {"parent": "pedestrians", "fields": {"model": {"key": "adult_1"}}},
                "suv01": {"parent": "vehicles", "fields": {"model": {"key": "suv"}}}
            },
            "livingworld_models": {
                "group": {"fields": {"recipe": ""}},
                "granny_2": {"fields": {"recipe": "female_granny_2"}},
                "adult_1": {"fields": {"recipe": "female_adult_1"}},
                "suv": {"fields": {"recipe": "suv_01"}}
            }
        }});
        let path = std::env::temp_dir().join(format!("skate3-available-{}.json", std::process::id()));
        std::fs::write(&path, tables.to_string()).unwrap();
        let a = super::available(&path);
        let _ = std::fs::remove_file(&path);
        assert_eq!(a.peds, ["adult_1", "granny_2"], "any depth, groups without a recipe left out, not the root itself");
        assert_eq!(a.vehicles, ["suv01"]);
        assert!(super::available(std::path::Path::new("does-not-exist.json")).peds.is_empty());
    }
}
