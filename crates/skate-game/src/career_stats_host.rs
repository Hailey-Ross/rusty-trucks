//! Career stats for the local player (`skate_core::career_stats`): fed from the fixed step, kept in
//! `settings/career-stats.json`, shown on the loading screen's Stats panel. Details:
//! docs/hails-additions/31-retail-menus.md "Career stats".
use bevy::prelude::*;
use skate_core::career_stats::{best, row, Run, BailRecord, CareerStats, Format, PushLatch};
use std::collections::BTreeMap;

/// A position step longer than this in one fixed tick is a teleport or a map switch, not travel.
const MAX_STEP: f32 = 5.0;
/// Bail distance steps at or under this are not counted (0x82775158, 0.005 m).
const BAIL_MIN_STEP: f32 = 0.005;
/// A Personal Best's key in the saved file, before its row number.
const BEST_KEY: &str = "best_";
/// The key of an object kind's moved seconds, before its EMovableObjectType.
const MOVED_KEY: &str = "moved_";
/// How far a held object must get from where it was taken before moving it counts, m (0x8209BE90 is its square).
const MOVED_DISTANCE: f32 = 0.01;
/// How often changed totals are written.
const SAVE_SECONDS: f32 = 30.0;

/// The hit rows by ped entity key (0x826C0730 compares the entity key's hash64); any other ped counts as a bum.
const HIT_TYPES: [(&str, usize); 13] = [
    ("jock01", 1),
    ("teenage_female01", 2),
    ("teenage_male01", 3),
    ("adult_male01", 4),
    ("adult_female01", 5),
    ("business_male01", 6),
    ("business_female01", 7),
    ("skater_male01", 8),
    ("skater_female01", 9),
    ("tourist_male01", 10),
    ("tourist_female01", 11),
    ("security_street01", 12),
    ("security_nsz01", 12),
];
/// security_nsz02 also counts as a security guard.
const SECURITY_NSZ02: &str = "security_nsz02";

/// The ped type names by type (`ID_LIVINGWORLD_<TYPE>`), bum first.
const TYPE_NAMES: [&str; 14] = [
    "BUM", "JOCK", "TEENGIRL", "TEENGUY", "ADULTMALE", "ADULTFEMALE", "BUSINESSMAN", "BUSINESSWOMAN", "MALESKATER",
    "FEMALESKATER", "MALETOURIST", "FEMALETOURIST", "SECURITYGUARD", "GRANNY",
];

pub(crate) fn hit_type(entity: &str) -> usize {
    if entity == SECURITY_NSZ02 {
        return 12;
    }
    HIT_TYPES.iter().find(|(k, _)| *k == entity).map_or(0, |(_, t)| *t)
}

#[derive(Resource, Default)]
pub(crate) struct CareerStatsHost {
    pub stats: CareerStats,
    /// The table's labels and enabled flags (menu tables `career_stats`; empty before setup exported them).
    pub labels: Vec<String>,
    pub enabled: Vec<bool>,
    /// The Personal Bests labels (menu tables `personal_bests`; empty before setup exported them).
    pub best_labels: Vec<String>,
    /// The line running now: its seconds and tricks.
    line: Option<(f32, u32)>,
    /// Skitching and on foot without a break.
    runs: [Run; 2],
    /// The object held now and where it was taken.
    held: Option<(u32, [f32; 3])>,
    path: Option<std::path::PathBuf>,
    last: Option<[f32; 3]>,
    bail_seq: Option<u32>,
    /// Bail distance not yet added (0x82775018 adds whole meters).
    bail_metres: f32,
    pushes: PushLatch,
    /// The bail running now (Hall of Meat record), added to the rows when it ends.
    bail: Option<BailRecord>,
    dirty: bool,
    since_save: f32,
}

impl CareerStatsHost {
    fn load(path: std::path::PathBuf, tables: Option<skate_data::menu_tables::MenuTables>) -> Self {
        let mut stats = CareerStats::default();
        if let Some(saved) = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<BTreeMap<String, f32>>(&t).ok()) {
            for (k, v) in saved {
                if let Ok(i) = k.parse::<usize>() {
                    stats.record(i, v);
                } else if let Some(total) = k.strip_prefix(MOVED_KEY).and_then(|i| i.parse::<usize>().ok()).and_then(|i| stats.moved.get_mut(i)) {
                    *total = v;
                } else if let Some(i) = k.strip_prefix(BEST_KEY).and_then(|i| i.parse::<usize>().ok()) {
                    stats.record_best(i, v);
                }
            }
        }
        let (rows, best_labels) = tables.map(|t| (t.career_stats, t.personal_bests)).unwrap_or_default();
        Self {
            stats,
            labels: rows.iter().map(|r| r.label.clone()).collect(),
            enabled: rows.iter().map(|r| r.enabled).collect(),
            best_labels,
            path: Some(path),
            ..default()
        }
    }

    /// The totals as JSON (row index -> value, rows at 0 left out).
    fn snapshot(&self) -> Option<Vec<u8>> {
        let map: BTreeMap<String, f32> =
            self.stats.values.iter().enumerate().map(|(i, v)| (i.to_string(), *v))
                .chain(self.stats.bests.iter().enumerate().map(|(i, v)| (format!("{BEST_KEY}{i}"), *v)))
                .chain(self.stats.moved.iter().enumerate().map(|(i, v)| (format!("{MOVED_KEY}{i}"), *v)))
                .filter(|(_, v)| *v != 0.0).collect();
        serde_json::to_vec_pretty(&map).ok()
    }

    fn save(&mut self) {
        if let (Some(path), Some(text)) = (self.path.clone(), self.snapshot()) {
            self.dirty = !write(&path, &text);
        }
    }

    /// Off the game thread: the snapshot is written on a short-lived thread (the exit save stays on this one).
    fn save_in_background(&mut self) {
        if let (Some(path), Some(text)) = (self.path.clone(), self.snapshot()) {
            self.dirty = false;
            let writing = crate::save_tag::Writing::begin();
            if std::thread::Builder::new().name("career-stats-save".into()).spawn(move || { let _writing = writing; write(&path, &text) }).is_err() {
                self.dirty = true;
            }
        }
    }

    /// A scoring runtime event: trick counts (0x82773D98: success / failure, flip or late flip), move ends with their
    /// time or distance (0x82774230: invert, manual, powerslide, grind), body flips (0x82773C00 / 0x82775328).
    fn event(&mut self, event: crate::scoring_runtime::StatEvent) {
        use crate::scoring_runtime::StatEvent;
        use skate_core::{challenges::context_set, scoring::catalog};
        match event {
            StatEvent::TrickEnd { id, success, announced, held, distance } => {
                let i = id as i16;
                if announced && success && let Some(line) = &mut self.line {
                    line.1 += 1;
                    let tricks = line.1;
                    self.best(best::LINE_TRICKS, tricks as f32);
                }
                if announced {
                    self.record(if success { row::SUCCESSFUL_TRICKS } else { row::UNSUCCESSFUL_TRICKS }, 1.0);
                    if success && catalog::category(i) == Some(catalog::FLIP) {
                        let late = catalog::base(i) == catalog::OLLIE && i != catalog::OLLIE;
                        self.record(if late { row::LATE_FLIPS } else { row::FLIP_TRICKS }, 1.0);
                    }
                }
                if success {
                    match catalog::category(i) {
                        Some(catalog::HANDPLANT) => self.record(row::INVERT_TIME, held),
                        Some(catalog::MANUAL) => self.trick_distance(row::MANUAL_DISTANCE, best::MANUAL, distance),
                        Some(catalog::POWERSLIDE) => self.trick_distance(row::POWERSLIDE_DISTANCE, best::POWERSLIDE, distance),
                        Some(catalog::GRIND) => self.trick_distance(row::GRIND_DISTANCE, best::GRIND, distance),
                        _ => {}
                    }
                }
            }
            StatEvent::BodyFlipAttempt => self.record(row::BODY_FLIP_ATTEMPTS, 1.0),
            StatEvent::BodyFlips(n) => self.record(row::BODY_FLIPS, n as f32),
            StatEvent::Air { air, over } => {
                self.best(best::AIR_TIME, air.time());
                self.best(best::LAUNCH_HEIGHT, air.height);
                self.best(best::DROP, -air.rise);
                self.best(best::AIR_DISTANCE, air.horizontal_distance);
                self.best(best::GRASS_GAP, air.grass_gap);
                self.best(best::STAIR_GAP, air.stair_gap);
                self.record(row::AIR_GRAB_TIME, air.grab_time);
                self.record(row::PEDS_JUMPED, over[context_set::GROUP_PEDS] as f32);
                self.record(row::VEHICLES_JUMPED, over[context_set::GROUP_VEHICLES] as f32);
            }
            StatEvent::Sequence { points, seconds, tricks } => {
                self.best(best::SEQUENCE_SCORE, points);
                self.best(best::SEQUENCE_TIME, seconds);
                self.best(best::SEQUENCE_TRICKS, tricks as f32);
            }
        }
    }

    /// The object held this tick: its id, place and EMovableObjectType (0x82773788).
    fn moving(&mut self, held: Option<(u32, [f32; 3], Option<usize>)>, dt: f32) {
        let Some((id, at, kind)) = held else {
            self.held = None;
            return;
        };
        let Some((_, from)) = self.held.filter(|h| h.0 == id) else {
            self.held = Some((id, at));
            return;
        };
        if (0..3).map(|i| (at[i] - from[i]).powi(2)).sum::<f32>() > MOVED_DISTANCE * MOVED_DISTANCE {
            self.stats.record_moved(kind, dt);
            self.dirty = true;
        }
    }

    fn trick_distance(&mut self, total: usize, record: usize, metres: f32) {
        self.best(record, metres);
        self.record(total, metres);
    }

    /// The line's clock and score (0x82500EB0, 0x825014D8): `score` while its timer runs, None once it is over.
    fn line(&mut self, score: Option<f32>, dt: f32) {
        let Some(score) = score else {
            self.line = None;
            return;
        };
        let line = self.line.get_or_insert_default();
        line.0 += dt;
        let seconds = line.0;
        self.best(best::LINE_TIME, seconds);
        self.best(best::LINE_SCORE, score);
    }

    /// Offers a Personal Best (0x8250EB78).
    pub(crate) fn best(&mut self, index: usize, value: f32) {
        self.dirty |= self.stats.record_best(index, value);
    }

    pub(crate) fn record(&mut self, index: usize, value: f32) {
        if value != 0.0 {
            self.stats.record(index, value);
            self.dirty = true;
        }
    }

    /// The Skate Profile's Stats page (0x825ABA28): as many rows from the top as the table has enabled ones.
    pub(crate) fn profile_rows(&self, language: &BTreeMap<String, String>, numbers: &crate::fe_language::NumberFormat, imperial: bool) -> Vec<skate_core::offline_profile::StatRow> {
        let count = self.enabled.iter().filter(|e| **e).count();
        page(self.texts(0..count, language, numbers, imperial, |i, f| Some((self.labels.get(i)?.clone(), self.stats.format(i, f)))))
    }

    /// The Personal Bests page (0x825AC180): every row.
    pub(crate) fn best_rows(&self, language: &BTreeMap<String, String>, numbers: &crate::fe_language::NumberFormat, imperial: bool) -> Vec<skate_core::offline_profile::StatRow> {
        page(self.texts(0..best::ROWS, language, numbers, imperial, |i, f| Some((self.best_labels.get(i)?.clone(), self.stats.format_best(i, f)))))
    }

    /// The Stats panel rows (label id, value text): the offline fetch's 16 at most, empty without the table.
    pub(crate) fn panel_rows(&self, language: &BTreeMap<String, String>, numbers: &crate::fe_language::NumberFormat, imperial: bool, rng: &mut dyn FnMut() -> u32) -> Vec<(String, String)> {
        self.texts(self.stats.fetch(&self.enabled, rng), language, numbers, imperial, |i, f| Some((self.labels.get(i)?.clone(), self.stats.format(i, f))))
    }

    fn texts(&self, rows: impl IntoIterator<Item = usize>, language: &BTreeMap<String, String>, numbers: &crate::fe_language::NumberFormat, imperial: bool,
        text: impl Fn(usize, &Format) -> Option<(String, String)>) -> Vec<(String, String)> {
        let template = |id: &str| crate::fe_language::template(language, id).to_owned();
        let (metres, feet, seconds) = (template("ID_COMMON_METRIC_DISTANCE"), template("ID_COMMON_METRIC_NEW_FEET"), template("ID_COMMON_METRIC_TIME"));
        let int = |n: i64| numbers.int(n);
        let float = |x: f64, d: usize| numbers.float(x, d);
        // NOT RETAIL YET: retail's locale currency format (0x8290DCB8); money rows are disabled in the table.
        let money = |x: f64| format!("${}", numbers.int(x as i64));
        let ped_type = |t: usize| TYPE_NAMES.get(t).map(|n| format!("ID_LIVINGWORLD_{n}")).unwrap_or_default();
        let format = Format { imperial, metres: &metres, feet: &feet, seconds: &seconds, int: &int, float: &float, money: &money, ped_type: &ped_type };
        rows.into_iter()
            .filter_map(|i| text(i, &format))
            .collect()
    }
}

fn page(rows: Vec<(String, String)>) -> Vec<skate_core::offline_profile::StatRow> {
    use skate_core::offline_profile::{StatRow, StatValue};
    rows.into_iter().map(|(label, value)| StatRow { id: label.clone(), label, value: StatValue::Text(value) }).collect()
}

/// Atomic write (`.part`, then rename); false when it failed (logged).
fn write(path: &std::path::Path, text: &[u8]) -> bool {
    let part = path.with_extension("json.part");
    let written = path.parent().is_none_or(|p| std::fs::create_dir_all(p).is_ok())
        && std::fs::write(&part, text).is_ok()
        && std::fs::rename(&part, path).is_ok();
    if !written {
        warn!("CAREER_STATS could not write {}", path.display());
    }
    written
}

fn load(mut commands: Commands, config: Res<crate::config::Config>) {
    let tables = std::fs::read_to_string(config.asset_root.join(crate::retail_menus::TABLES))
        .ok()
        .and_then(|t| skate_data::menu_tables::MenuTables::from_json(&t).ok());
    commands.insert_resource(CareerStatsHost::load(crate::user_settings::file(&config.asset_root, "career-stats.json"), tables));
}

/// One fixed step of the local player: time played, distance on and off the board, skitching, push starts, bails and
/// their distance (0x82775158, 0x82774DA0), and the scoring runtime's trick, move and body flip events.
fn track(
    host: Option<ResMut<CareerStatsHost>>,
    skater: Option<ResMut<crate::physics::SkaterRuntime>>,
    physics: Option<Res<crate::physics::GamePhysics>>,
    time: Res<Time<Fixed>>,
    transition: Res<crate::map_transition::MapTransition>,
    mut challenges: Option<ResMut<crate::challenges::Challenges>>,
    peds: Query<&crate::living_world::peds::Pedestrian>,
    cars: Query<&crate::living_world::vehicles::TrafficCar>,
    living: Option<Res<crate::living_world::PopulationState>>,
    mut dirt: Option<ResMut<crate::dirt::SkaterDirt>>,
) {
    let (Some(mut host), Some(mut s)) = (host, skater) else { return };
    s.player_input.physical.scoring.broken_bone_200 = 0.0;
    let events = std::mem::take(&mut s.scoring.stat_events);
    for event in events {
        host.event(event);
    }
    host.line((s.scoring.line_time() > 0.0).then(|| s.scoring.line_score()), time.delta_secs());
    let bail_seq = s.scoring.bail_seq;
    if let Some(last) = host.bail_seq.filter(|l| bail_seq > *l) {
        host.record(row::WIPEOUTS, (bail_seq - last) as f32);
    }
    host.bail_seq = Some(bail_seq);
    let packet = &s.animation.packet;
    if let Some(i) = host.pushes.update(s.player_input.processed.flags_2468, packet.regular_stance, packet.riding_switch) {
        host.record(i, 1.0);
    }
    let dt = time.delta_secs();
    let root = s.animated_skeleton.roots.animation_to_world;
    let at = [root[3][0], root[3][1], root[3][2]];
    if transition.busy() {
        host.last = None;
        host.bail = None;
        return;
    }
    host.record(row::TIME_PLAYED, dt);
    // In the bail (0x82DAE4F0, research b1026): the filtered state category is Wipeout (PhysOut_Filtered, 4; set by
    // 0x82DE5BA0 for state 300, the ragdoll in the air included, kept through 701, ended by a teleport's 702) and the
    // wipeout has not started its automatic reset (PhysOut_State +0x44 teleport countdown, +0x45 reset request: our
    // state flags 68 / 69).
    let flags = &s.player_state.state_flags;
    let wiping = s.player_input.physical.filtered_state_0 == skate_core::physics::filtered_state::FilteredCategory::Wipeout as u32
        && !flags[68 - 52]
        && !flags[69 - 52];
    let held = physics.as_ref().and_then(|p| {
        let (id, props) = (p.prop_carry.held()?, p.prop_dynamics()?);
        let at = props.position_of(id)?;
        Some((id, [at.x, at.y, at.z], props.dmo_movable(id)))
    });
    host.moving(held, dt);
    let (category, wheels) = (s.player_input.physical.filtered_state_0, s.player_input.processed.wheel_count_2556);
    if let Some(c) = challenges.as_mut().filter(|c| c.hom_feed.is_open() && skate_core::hall_of_meat::hud_clears(category, wheels)) {
        c.hom_feed.clear();
    }
    if wiping {
        let skeleton = &s.player_input.physical.skeleton;
        let (over, strength) = (skeleton.over_599 != 0, skeleton.response_strength_580);
        // One contact per entity (retail keys its lists by entity): a ped's body parts share its serial. Points by the
        // entity row's scoring type (0x82DAF948 / 0x82DAFBC0 -> 0x82DAFAB0).
        let scoring = physics.as_ref().and_then(|p| p.settings.hall_of_meat_scoring.as_ref());
        let points = |entity: Option<&str>| scoring.map_or(0, |sc| {
            sc.entity_points(entity.and_then(|e| living.as_ref()?.scoring.get(e)).map(String::as_str))
        });
        let peds: Vec<(u64, u32)> = s.ped_hits.iter().map(|h| match crate::living_world::ped_body::proxy_serial(h.0) {
            Some(serial) => (u64::from(serial), points(peds.iter().find(|p| p.id.serial == serial).map(|p| p.entity.as_str()))),
            None => (h.0, points(None)),
        }).collect();
        let vehicles: Vec<(u64, u32)> = s.vehicle_hits.iter().map(|h| {
            let entity = cars.iter().find(|c| (crate::living_world::vehicles::PROXY_ID_TAG | c.id.to_u64()) == h.0).map(|c| c.entity.as_str());
            (h.0, points(entity))
        }).collect();
        let contacts = &s.collision_feedback.bones;
        let airborne = skate_core::hall_of_meat::airborne(&contacts.map(|b| b.groups[3]), &contacts.map(|b| b.normal[1]),
            &contacts.map(|b| b.specific_normal[1]));
        let opened = host.bail.is_none();
        let bail = host.bail.get_or_insert_default();
        let frames = &s.animated_skeleton.board_frames;
        let speed = frames.com_velocity[..3].iter().map(|v| v * v).sum::<f32>().sqrt();
        let hips = s.skeleton.record.pose[23];
        let tick = skate_core::career_stats::BailTick {
            dt,
            over,
            frozen: s.player_input.physical.air.use_air_reckoning_452 != 0,
            response_strength: strength,
            airborne,
            centre: (frames.centre_of_mass[1], speed),
            hips: [hips[0], hips[1], hips[2]],
            stick: s.animation_input.extra.wipeout_gesture,
            poses: physics.as_ref().and_then(|p| p.settings.hall_of_meat_poses.as_ref()),
        };
        bail.tick(&tick, peds, vehicles);
        // Props in the active DMO slots, with their type's points (0x82DAFE38).
        if let Some(dynamics) = physics.as_ref().and_then(|p| p.prop_dynamics()) {
            let q = challenges.as_ref().map(|c| c.dmo_query).unwrap_or_default();
            let slots = dynamics.dmo_slots(crate::physics::prop_dynamics::LOCAL_PUSHER, at, q.radius, q.pad);
            bail.hit_objects(slots.into_iter().map(|id| (id, scoring.map_or(0, |sc| sc.prop_points(dynamics.dmo_hom(id))))));
        }
        if let Some(tuning) = physics.as_ref().and_then(|p| p.settings.hall_of_meat.as_ref()) {
            let bones = &s.collision_feedback.bones;
            let impacts = skate_core::hall_of_meat::part_impacts(&bones.map(|b| b.force), &bones.map(|b| b.specific_force));
            bail.injuries.tick(tuning, &impacts, dt * BailRecord::TICK_RATE);
            s.player_input.physical.scoring.broken_bone_200 = f32::from(u8::from(bail.injuries.breaking()));
        }
        if let Some(dirt) = dirt.as_mut() {
            dirt.tick(Some(&bail.injuries.level), physics.as_deref(), dt);
        }
        if let (Some(c), Some(scoring)) = (challenges.as_mut(), scoring) {
            let tuning = physics.as_ref().and_then(|p| p.settings.hall_of_meat.as_ref());
            c.hom_feed.bail(opened, bail.hud(tuning, scoring));
        }
    } else if let Some(dirt) = dirt.as_mut() {
        dirt.tick(None, physics.as_deref(), dt);
    }
    if let Some(bail) = (!wiping).then(|| host.bail.take()).flatten() {
        let mut hom_score = 0;
        if let Some(mut c) = challenges {
            c.last_bail_pose = bail.poses.pose_at_close();
            c.bails_closed += 1;
            c.last_bail = bail.summary();
            let settings = physics.as_ref().map(|p| &p.settings);
            if let Some(scoring) = settings.and_then(|s| s.hall_of_meat_scoring.as_ref()) {
                let score = bail.score(settings.and_then(|s| s.hall_of_meat.as_ref()), scoring);
                bevy::log::info!("HALL_OF_MEAT bail closed: {score:?}");
                hom_score = score.total;
                c.last_bail_score = Some(score);
            }
        }
        for (i, v) in bail.rows() {
            host.record(i, v);
        }
        for (i, v) in bail.bests(hom_score) {
            host.best(i, v);
        }
    }
    let step = host.last.map(|l| ((at[0] - l[0]).powi(2) + (at[1] - l[1]).powi(2) + (at[2] - l[2]).powi(2)).sqrt()).filter(|d| d.is_finite() && *d <= MAX_STEP);
    host.last = Some(at);
    let Some(step) = step else { return };
    let on_board = s.player_input.physical.state.category_12 != 500;
    host.record(if on_board { row::DISTANCE } else { row::DISTANCE_OFFBOARD }, step);
    let skitching = s.skitch_state.car.is_some();
    if skitching {
        host.record(row::SKITCH_DISTANCE, step);
        host.record(row::SKITCH_TIME, dt);
    }
    for (going, index, run) in [(skitching && !wiping, best::SKITCH, 0), (!on_board && !skitching && !wiping, best::ON_FOOT, 1)] {
        if !going {
            host.runs[run] = Run::default();
        } else if let Some(metres) = host.runs[run].add(step) {
            host.best(index, metres);
        }
    }
    if wiping && step > BAIL_MIN_STEP {
        host.bail_metres += step;
        let whole = host.bail_metres.floor();
        if whole >= 1.0 {
            host.bail_metres -= whole;
            host.record(row::BAIL_DISTANCE, whole);
        }
    }
}

/// The local player's ped hits by type (0x826C0730).
fn hits(
    host: Option<ResMut<CareerStatsHost>>,
    mut events: MessageReader<crate::living_world::peds::PedEvent>,
    peds: Query<&crate::living_world::peds::Pedestrian>,
) {
    let Some(mut host) = host else {
        events.clear();
        return;
    };
    for event in events.read() {
        if let crate::living_world::peds::PedEvent::Hit { id, toucher, .. } = event {
            if *toucher != crate::living_world::peds::PLAYER_TARGET_BASE {
                continue;
            }
            let entity = peds.iter().find(|p| p.id == *id).map(|p| p.entity.as_str()).unwrap_or("");
            host.record(row::PED_HITS + hit_type(entity), 1.0);
        }
    }
}

fn save(host: Option<ResMut<CareerStatsHost>>, time: Res<Time<Real>>, mut exit: MessageReader<AppExit>) {
    let Some(mut host) = host else { return };
    host.since_save += time.delta_secs();
    let exiting = exit.read().count() > 0;
    if host.dirty && exiting {
        host.save();
    } else if host.dirty && host.since_save >= SAVE_SECONDS {
        host.since_save = 0.0;
        host.save_in_background();
    }
}

pub(crate) struct CareerStatsPlugin;

impl Plugin for CareerStatsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, load)
            // Before traffic takes the tick's car hits (apply_vehicle_hits drains skater.vehicle_hits).
            .add_systems(FixedUpdate, track.after(crate::app::SimulationSet::Physics).before(crate::living_world::vehicles::apply_vehicle_hits))
            .add_systems(Update, hits)
            .add_systems(Last, save);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entity_keys_pick_the_hit_row_and_others_count_as_bums() {
        assert_eq!(hit_type("jock01"), 1);
        assert_eq!(hit_type("security_nsz02"), 12);
        assert_eq!(hit_type("jock02"), 0);
        assert_eq!(hit_type(""), 0);
    }

    /// Trick ends count announced tricks, flips and late flips apart, and add a move's time or distance only when it
    /// completed (0x82773D98, 0x82774230).
    #[test]
    fn scoring_events_feed_the_trick_and_move_rows() {
        use crate::scoring_runtime::StatEvent;
        let mut host = CareerStatsHost::default();
        let end = |id: usize, success: bool, held: f32, distance: f32| StatEvent::TrickEnd { id, success, announced: true, held, distance };
        host.event(end(92, true, 0.0, 0.0)); // a flip
        host.event(end(100, true, 0.0, 0.0)); // a late flip
        host.event(end(2, true, 0.0, 4.5)); // nose manual
        host.event(end(0, false, 0.0, 9.0)); // a failed powerslide: no distance
        host.event(StatEvent::TrickEnd { id: 7, success: true, announced: false, held: 0.0, distance: 3.0 }); // grind
        host.event(StatEvent::BodyFlipAttempt);
        host.event(StatEvent::BodyFlips(2));
        let v = |r: usize| host.stats.value(r);
        assert_eq!((v(row::SUCCESSFUL_TRICKS), v(row::UNSUCCESSFUL_TRICKS)), (3.0, 1.0));
        assert_eq!((v(row::FLIP_TRICKS), v(row::LATE_FLIPS)), (1.0, 1.0));
        assert_eq!((v(row::MANUAL_DISTANCE), v(row::POWERSLIDE_DISTANCE), v(row::GRIND_DISTANCE)), (4.5, 0.0, 3.0));
        assert_eq!((v(row::BODY_FLIP_ATTEMPTS), v(row::BODY_FLIPS)), (1.0, 2.0));
    }

    #[test]
    fn totals_survive_a_save_and_load() {
        let dir = std::env::temp_dir().join(format!("career-stats-{}", std::process::id()));
        let path = dir.join("career-stats.json");
        let mut host = CareerStatsHost::load(path.clone(), None);
        host.record(row::DISTANCE, 12.5);
        host.record(row::PED_HITS + 1, 1.0);
        host.best(best::GRIND, 7.5);
        host.save();
        let again = CareerStatsHost::load(path, None);
        assert_eq!((again.stats.value(row::DISTANCE), again.stats.value(row::PED_HITS + 1), again.stats.bests[best::GRIND]), (12.5, 1.0, 7.5));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn airs_sequences_and_lines_set_personal_bests() {
        use crate::scoring_runtime::StatEvent;
        let mut host = CareerStatsHost::default();
        let trick = StatEvent::TrickEnd { id: 7, success: true, announced: true, held: 0.0, distance: 3.0 };
        host.event(trick);
        assert_eq!(host.stats.bests[best::LINE_TRICKS], 0.0, "no line runs yet");
        host.line(Some(100.0), 0.5);
        host.event(trick);
        host.line(Some(250.0), 0.5);
        host.line(None, 0.5);
        host.line(Some(40.0), 0.5);
        host.event(StatEvent::Air { over: [2, 1, 0, 0, 0], air: skate_core::challenges::contest_run::CompletedAir { ticks: 60, height: 2.0, horizontal_distance: 5.0, grab_time: 0.4, rise: -1.5, stair_gap: 3.0, ..Default::default() } });
        host.event(StatEvent::Sequence { points: 900.0, seconds: 3.0, tricks: 4 });
        let b = &host.stats.bests;
        assert_eq!([best::LINE_SCORE, best::LINE_TIME, best::LINE_TRICKS, best::LAUNCH_HEIGHT, best::AIR_DISTANCE, best::SEQUENCE_SCORE, best::SEQUENCE_TRICKS].map(|i| b[i]),
            [250.0, 1.0, 1.0, 2.0, 5.0, 900.0, 4.0]);
        assert!((b[best::AIR_TIME] - 1.0).abs() < 1e-4 && host.dirty);
        assert_eq!([best::DROP, best::STAIR_GAP, best::GRASS_GAP].map(|i| b[i]), [1.5, 3.0, 0.0]);
        assert_eq!([row::AIR_GRAB_TIME, row::PEDS_JUMPED, row::VEHICLES_JUMPED].map(|i| host.stats.value(i)), [0.4, 2.0, 1.0]);
    }

    #[test]
    fn a_held_object_counts_once_it_has_moved() {
        let mut host = CareerStatsHost::default();
        let at = |x: f32| Some((7, [x, 0.0, 0.0], Some(4)));
        for held in [at(0.0), at(0.005), at(0.5), at(0.5), None, at(0.5)] {
            host.moving(held, 0.5);
        }
        assert_eq!((host.stats.value(row::OBJECT_MOVE_TIME), host.stats.value(row::OBJECTS_MOVED), host.stats.moved[4]), (1.0, 1.0, 1.0));
    }

    #[test]
    fn panel_rows_need_the_table_and_format_by_kind() {
        let mut host = CareerStatsHost::default();
        host.record(row::DISTANCE, 1234.5);
        let language = BTreeMap::from([("ID_COMMON_METRIC_DISTANCE".to_owned(), "m".to_owned())]);
        let numbers = crate::fe_language::NumberFormat::default();
        assert!(host.panel_rows(&language, &numbers, false, &mut || 0).is_empty(), "no table: no Stats panel");
        host.labels = (0..skate_core::career_stats::ROWS).map(|i| format!("ID_RECORD_{i}")).collect();
        host.enabled = vec![true; skate_core::career_stats::ROWS];
        assert_eq!(host.panel_rows(&language, &numbers, false, &mut || 0), [("ID_RECORD_7".to_owned(), "1,234.0 m".to_owned())]);
        assert!(CareerStatsHost::default().profile_rows(&language, &numbers, false).is_empty());
        host.enabled[47..].fill(false);
        let rows = host.profile_rows(&language, &numbers, false);
        assert_eq!((rows.len(), rows[7].id.as_str()), (47, "ID_RECORD_7"));
        assert_eq!(rows[7].value, skate_core::offline_profile::StatValue::Text("1,234.0 m".into()));
    }
}
