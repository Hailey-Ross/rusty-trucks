//! Runs world script commands in play (doc 42 "World scripts"): the presentation's WorldScriptCommand requests go to
//! the instance manager (`skate_core::challenges::world_scripts`) over the exported `world_scripts` folder, with the
//! bindings of `skate_core::challenges::world_bindings`. NOT RETAIL YET: ShowVI is logged only; a ped on a spline
//! walks at the nav's own speed (retail: Start's speed / 3.6); Detach* and Dmo.* are not ported (logged, nil).
use bevy::prelude::*;
use skate_core::challenges::world_bindings::{Available, Bindings, Kind, Places, Request, ScriptState, SEGMENT_FLOATS};
use skate_core::challenges::world_scripts::WorldScripts;

use crate::challenge_graphs::GraphLibrary;
use crate::presentation_run::Presenter;

/// Every binding a disc world script calls (b1192 section 3).
pub(crate) const BINDINGS: [&str; 22] = [
    "ChallengeTimer.AddCountdownTimer", "ChallengeTimer.Reset", "ChallengeTimer.Remove",
    "Pedestrian.Spawn", "Pedestrian.Unspawn", "Pedestrian.ShowVI", "Pedestrian.GetAvailableModel",
    "Vehicle.Spawn", "Vehicle.Unspawn", "Vehicle.ShowVI", "Vehicle.GetAvailableModel", "Vehicle.DetachFromSpline",
    "Spline.GetTransform", "Spline.Start", "Spline.AttachPedestrian", "Spline.DetachPedestrian", "Spline.AttachVehicle",
    "Spline.DetachVehicle", "Spline.AddDistanceEvent", "Location.GetTransform", "Dmo.Spawn", "Dmo.Unspawn",
];

#[derive(Resource, Default)]
pub(crate) struct WorldScriptRuntime {
    loaded: Option<Result<(GraphLibrary, WorldScripts, Places), String>>,
    state: ScriptState,
    /// Script handle -> the placed ped or car (`SpawnChoice::Placed`).
    placed: std::collections::BTreeMap<u64, skate_core::living_world::LivingWorldId>,
    /// Seconds not yet stepped by the followers' fixed 1/60 s updates.
    follow_time: f32,
    /// A challenge ran last frame (its end drops the instances it started and their peds).
    challenge_was_active: bool,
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
    Available { peds: under("regular"), vehicles: under("vehicles"), table: [0; 8] }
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
    app.init_resource::<WorldScriptRuntime>().add_systems(Update, run);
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
    time: Res<Time>,
    mut cars: Query<(&crate::living_world::vehicles::TrafficCar, &mut crate::living_world::vehicles::CarMotion), With<crate::living_world::vehicles::ScriptCar>>,
    (peds, mut goals): (Query<(&crate::living_world::peds::Pedestrian, &crate::living_world::peds::PedBody)>, Option<ResMut<crate::living_world::peds::ScriptPedGoals>>),
) {
    // UpdateFollowers' ped hold (8223869C = 2.5 m): the point waits while its ped is farther behind.
    let rt_ref = &mut *rt;
    for a in rt_ref.state.followers.values_mut().filter(|a| a.kind == Kind::Pedestrian) {
        let Some(id) = rt_ref.placed.get(&a.target) else { continue };
        if let Some((_, body)) = peds.iter().find(|(p, _)| p.id == *id) {
            let f = a.follower.position;
            a.follower.hold = (body.position.x - f[0]).hypot(body.position.z - f[2]).hypot(body.position.y - f[1]) > PED_HOLD_DISTANCE;
        }
    }
    let poses = follow(&mut rt, time.delta_secs());
    if let Some(g) = goals.as_deref_mut() {
        let live: std::collections::BTreeSet<_> = rt.placed.values().copied().collect();
        g.0.retain(|id, _| live.contains(id));
    }
    for (kind, handle, m) in poses {
        let Some(id) = rt.placed.get(&handle).copied() else { continue };
        if kind == Kind::Pedestrian {
            if let Some(g) = goals.as_deref_mut() {
                g.0.insert(id, [m[3][0], m[3][1], m[3][2]]);
            }
            continue;
        }
        if let Some((_, mut motion)) = cars.iter_mut().find(|(c, _)| c.id == id) {
            let t = Transform::from_translation(Vec3::new(m[3][0], m[3][1], m[3][2]))
                .with_rotation(crate::living_world::vehicles::car_rotation([m[2][0], m[2][1], m[2][2]]));
            motion.velocity = (t.translation - motion.curr.translation) / skate_core::challenges::spline_follow::STEP_SECONDS;
            motion.drawn_prev = t;
            motion.prev = t;
            motion.curr = t;
        }
    }
    let active = challenges.is_some_and(|c| c.run.is_some()) || ftl.is_some_and(|f| f.hom.is_some());
    if std::mem::replace(&mut rt.challenge_was_active, active) && !active {
        end_challenge(&mut rt, population.as_deref_mut());
    }
    let Some(presenter) = presenter else { return };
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
                carry_out(r, &mut rt.placed, population.as_deref_mut());
            }
            if !host.unported.is_empty() {
                info!("WORLD_SCRIPT bindings not ported (returned nil): {:?}", host.unported);
            }
            done.push(guid);
        }
    } else {
        done.extend(requests.into_iter().map(|(g, _)| g));
    }
    if let Ok(mut h) = presenter.world_script.lock() {
        h.finished.extend(done);
    }
}

/// The spline followers at their fixed 1/60 s step (UpdateFollowers' own rate is not read, b1196) and their distance
/// events to the owning instance. NOT RETAIL YET: the poses are logged; script cars and the ped mover goal are not
/// placed by them yet.
/// UpdateFollowers holds a ped's point while the ped is farther than this behind it (8223869C, b1196).
const PED_HOLD_DISTANCE: f32 = 2.5;

fn follow(rt: &mut WorldScriptRuntime, dt: f32) -> Vec<(Kind, u64, skate_core::challenges::world_bindings::Matrix)> {
    let mut cars = Vec::new();
    if rt.state.followers.is_empty() {
        rt.follow_time = 0.0;
        return cars;
    }
    let Some(Ok((_, scripts, places))) = rt.loaded.as_mut() else { return cars };
    rt.follow_time = (rt.follow_time + dt).min(0.25);
    while rt.follow_time >= skate_core::challenges::spline_follow::STEP_SECONDS {
        rt.follow_time -= skate_core::challenges::spline_follow::STEP_SECONDS;
        let tick = rt.state.tick(places);
        for (kind, handle, m) in tick.poses {
            cars.retain(|(_, h, _)| *h != handle);
            cars.push((kind, handle, m));
        }
        for (guid, id) in tick.events {
            let mut host = Bindings::new(places, guid, &mut rt.state);
            let fields = [("EventId", skate_core::challenges::graph_vm::value::Value::Num(id as f32))];
            for e in scripts.post_to(guid, &mut host, SPLINE_DISTANCE_EVENT, &fields) {
                warn!("WORLD_SCRIPT {guid:016X} splinedistanceevent {id}: {e:?}");
            }
            info!("WORLD_SCRIPT {guid:016X} splinedistanceevent {id}");
        }
    }
    cars
}

/// cMsgSplineDistanceEvent's bus type, the graphs' splinedistanceevent handler id (828A6FF8; ws_out hom_dwtn_05).
const SPLINE_DISTANCE_EVENT: u32 = 0xB0B4_25B8;

/// The challenge ended: NOT RETAIL YET (who sends stop is not known, b1192): the instances it started are dropped
/// without their stop command and their placed peds and cars removed.
fn end_challenge(rt: &mut WorldScriptRuntime, population: Option<&mut crate::living_world::PopulationState>) {
    if let Some(Ok((_, scripts, _))) = rt.loaded.as_mut() {
        for guid in scripts.drop_owner("challenge") {
            rt.state.drop_instance(guid);
            info!("WORLD_SCRIPT {guid:016X} dropped: challenge ended");
        }
    }
    let placed = std::mem::take(&mut rt.placed);
    if let Some(p) = population {
        for id in placed.into_values() {
            p.despawn_placed(id);
        }
    }
}

/// Spawns become placed peds (they stand on the point, b1195) and script cars (moved only by their spline follower,
/// b1196); the rest is logged. NOT RETAIL YET: ShowVI (doc 42 "World scripts").
fn carry_out(
    r: Request,
    placed: &mut std::collections::BTreeMap<u64, skate_core::living_world::LivingWorldId>,
    population: Option<&mut crate::living_world::PopulationState>,
) {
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
        assert_eq!(a.table, [0; 8]);
        assert!(super::available(std::path::Path::new("does-not-exist.json")).peds.is_empty());
    }
}
