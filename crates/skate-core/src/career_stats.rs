//! Career stats (retail's Stats object, `[0x83067094]`): one running total per row of the career stats table, the
//! loading screen's Stats panel pick and the value formats. Details: docs/hails-additions/31-retail-menus.md
//! "Career stats", research b589.

/// Rows in the retail table (TU3: 65).
pub const ROWS: usize = 65;

/// Row indices the engine writes (retail's index order).
pub mod row {
    pub const OBJECT_MOVE_TIME: usize = 0;
    pub const OBJECTS_MOVED: usize = 1;
    pub const GENDER_SWITCHES: usize = 2;
    pub const WIPEOUTS: usize = 6;
    pub const DISTANCE: usize = 7;
    pub const TIME_PLAYED: usize = 8;
    pub const DISTANCE_OFFBOARD: usize = 9;
    pub const INVERT_TIME: usize = 10;
    pub const SKITCH_DISTANCE: usize = 11;
    pub const SKITCH_TIME: usize = 12;
    pub const GRIND_DISTANCE: usize = 13;
    pub const AIR_GRAB_TIME: usize = 14;
    pub const FLIP_TRICKS: usize = 15;
    pub const BODY_FLIPS: usize = 16;
    pub const BODY_FLIP_ATTEMPTS: usize = 17;
    pub const LATE_FLIPS: usize = 18;
    pub const PUSHES: usize = 19;
    pub const MONGO_PUSHES: usize = 20;
    pub const MANUAL_DISTANCE: usize = 21;
    pub const POWERSLIDE_DISTANCE: usize = 22;
    pub const UNSUCCESSFUL_TRICKS: usize = 23;
    pub const SUCCESSFUL_TRICKS: usize = 24;
    pub const BONES_BROKEN: usize = 3;
    pub const HEAD_HITS: usize = 4;
    pub const GROIN_HITS: usize = 5;
    pub const PEDS_JUMPED: usize = 25;
    pub const VEHICLES_JUMPED: usize = 27;
    pub const PEDS_HIT: usize = 26;
    pub const BAIL_GROUND_TIME: usize = 36;
    pub const BAIL_AIR_TIME: usize = 37;
    pub const BAIL_GROUND_DISTANCE: usize = 38;
    pub const BAIL_AIR_DISTANCE: usize = 39;
    pub const BODY_TWEAKS: usize = 34;
    pub const BARREL_ROLLS: usize = 41;
    pub const CANNONBALL_ROLLS: usize = 42;
    pub const JUDO_KICKS: usize = 43;
    pub const SPREAD_EAGLE_TIME: usize = 44;
    pub const VEHICLES_HIT: usize = 28;
    /// Distinct dynamic props hit in bails (record +0x458, b599).
    pub const OBJECTS_HIT: usize = 35;
    pub const BAIL_DISTANCE: usize = 29;
    pub const DISLOCATIONS: usize = 30;
    pub const SPRAINS: usize = 31;
    pub const BRUISES: usize = 32;
    pub const SCRAPES: usize = 33;
    pub const PUSH_OFFS: usize = 40;
    pub const TIME_IN_BAIL: usize = 45;
    pub const MOST_COLLIDED: usize = 46;
    /// Hits per ped type, in this order: bum, jock, teen girl, teen guy, man, woman, business man, business woman,
    /// male skater, female skater, male tourist, female tourist, security guard, granny.
    pub const PED_HITS: usize = 47;
    pub const PED_TYPES: usize = 14;
    pub const SPOT_TUTORIALS: usize = 61;
    pub const BOARDS_OWNED: usize = 64;

    /// The rows' stable names for mods.
    pub const NAMES: [&str; super::ROWS] = [
        "object_move_time", "objects_moved", "gender_switches", "bones_broken", "head_hits", "groin_hits", "wipeouts",
        "distance", "time_played", "distance_offboard", "invert_time", "skitch_distance", "skitch_time", "grind_distance",
        "air_grab_time", "flip_tricks", "body_flips", "body_flip_attempts", "late_flips", "pushes", "mongo_pushes",
        "manual_distance", "powerslide_distance", "unsuccessful_tricks", "successful_tricks", "peds_jumped", "peds_hit",
        "vehicles_jumped", "vehicles_hit", "bail_distance", "dislocations", "sprains", "bruises", "scrapes", "body_tweaks",
        "objects_hit", "bail_ground_time", "bail_air_time", "bail_ground_distance", "bail_air_distance", "push_offs",
        "barrel_rolls", "cannonball_rolls", "judo_kicks", "spread_eagle_time", "time_in_bail", "most_collided",
        "hits_bum", "hits_jock", "hits_teen_girl", "hits_teen_guy", "hits_man", "hits_woman", "hits_business_man",
        "hits_business_woman", "hits_male_skater", "hits_female_skater", "hits_male_tourist", "hits_female_tourist",
        "hits_security_guard", "hits_granny", "spot_tutorials", "money_earned", "money_spent", "boards_owned",
    ];
}

/// Personal Bests rows (0x830438B8, b1254).
pub mod best {
    pub const ROWS: usize = 35;
    pub const AIR_TIME: usize = 0;
    pub const POWERSLIDE: usize = 1;
    pub const MANUAL: usize = 2;
    pub const GRIND: usize = 3;
    pub const LAUNCH_HEIGHT: usize = 4;
    pub const DROP: usize = 5;
    pub const SKITCH: usize = 6;
    pub const ON_FOOT: usize = 7;
    pub const AIR_DISTANCE: usize = 8;
    pub const GRASS_GAP: usize = 9;
    pub const STAIR_GAP: usize = 10;
    pub const SEQUENCE_SCORE: usize = 11;
    pub const SEQUENCE_TIME: usize = 12;
    pub const SEQUENCE_TRICKS: usize = 13;
    pub const LINE_SCORE: usize = 14;
    pub const LINE_TIME: usize = 15;
    pub const LINE_TRICKS: usize = 16;
    pub const BROKEN_BONES: usize = 17;
    pub const HOM_SCORE: usize = 18;
    pub const FALL: usize = 19;
    pub const OBJECTS_HIT: usize = 20;
    pub const PEDS_HIT: usize = 21;
    pub const CARS_HIT: usize = 22;
    pub const CANNONBALLS: usize = 23;
    pub const BARREL_ROLLS: usize = 24;
    pub const JUDO_KICKS: usize = 25;
    pub const PUSH_OFFS: usize = 26;
    pub const BODY_TWEAKS: usize = 27;
    pub const BAIL_DISTANCE: usize = 28;
    pub const BAIL_GROUND_DISTANCE: usize = 29;
    pub const BAIL_SLIDE: usize = 30;
    pub const BAIL_TIME: usize = 31;
    pub const BAIL_AIR_TIME: usize = 32;
    pub const BAIL_GROUND_TIME: usize = 33;
    pub const SPREAD_EAGLE: usize = 34;

    /// The rows' stable names for mods.
    pub const NAMES: [&str; ROWS] = [
        "air_time", "powerslide", "manual", "grind", "launch_height", "drop", "skitch", "on_foot", "air_distance",
        "grass_gap", "stair_gap", "sequence_score", "sequence_time", "sequence_tricks", "line_score", "line_time",
        "line_tricks", "broken_bones", "hom_score", "fall", "objects_hit", "peds_hit", "cars_hit", "cannonballs",
        "barrel_rolls", "judo_kicks", "push_offs", "body_tweaks", "bail_distance", "bail_ground_distance", "bail_slide",
        "bail_time", "bail_air_time", "bail_ground_time", "spread_eagle",
    ];

    /// 0x8250E810.
    pub fn kind(index: usize) -> super::Kind {
        match index {
            AIR_TIME | SEQUENCE_TIME | LINE_TIME | BAIL_TIME..=SPREAD_EAGLE => super::Kind::Time,
            POWERSLIDE..=STAIR_GAP | FALL | BAIL_DISTANCE..=BAIL_SLIDE => super::Kind::Distance,
            _ => super::Kind::Integer,
        }
    }
}

/// How a row's value shows (the formatter vt+0x14 = 0x8250D6D0 switches on the index).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Seconds as `hh:mm:ss.ff` with leading zero fields left out, then " s".
    Time,
    /// Meters, cut to whole meters, through the 1-decimal distance template.
    DistanceWhole,
    /// Meters through the 1-decimal distance template.
    Distance,
    /// Row 17: the successes (row 16) over the attempts (this row), whole percent.
    Percent,
    /// Row 46: the ped type hit most (rows 47..60).
    PedType,
    Money,
    Integer,
}

pub fn kind(index: usize) -> Kind {
    match index {
        0 | 8 | 10 | 12 | 14 | 36 | 37 | 43 | 45 => Kind::Time,
        7 | 9 => Kind::DistanceWhole,
        11 | 13 | 21 | 22 | 29 | 38 | 39 => Kind::Distance,
        17 => Kind::Percent,
        46 => Kind::PedType,
        62 | 63 => Kind::Money,
        _ => Kind::Integer,
    }
}

/// The running totals (career, per player). Every write adds, except the rows retail sets (61, 64).
#[derive(Clone, Debug, PartialEq)]
pub struct CareerStats {
    pub values: Vec<f32>,
    /// Personal Bests by [`best`] row.
    pub bests: Vec<f32>,
    /// Seconds moved per EMovableObjectType.
    pub moved: Vec<f32>,
}

/// EMovableObjectType values.
pub const MOVABLE_TYPES: usize = 52;

impl Default for CareerStats {
    fn default() -> Self {
        Self { values: vec![0.0; ROWS], bests: vec![0.0; best::ROWS], moved: vec![0.0; MOVABLE_TYPES] }
    }
}

impl CareerStats {
    /// The setter vt+0x18 (0x8250DFF0): adds `value` to the row, sets rows 61 and 64.
    pub fn record(&mut self, index: usize, value: f32) {
        if !value.is_finite() {
            return;
        }
        if self.values.len() < ROWS {
            self.values.resize(ROWS, 0.0);
        }
        if let Some(v) = self.values.get_mut(index) {
            if matches!(index, row::SPOT_TUTORIALS | row::BOARDS_OWNED) {
                *v = value;
            } else {
                *v += value;
            }
        }
    }

    /// Time spent moving an object of `kind` (0x82773788); row 1 counts the kinds moved so far (0x8250E7A8).
    pub fn record_moved(&mut self, kind: Option<usize>, seconds: f32) {
        self.record(row::OBJECT_MOVE_TIME, seconds);
        if let Some(v) = kind.and_then(|k| self.moved.get_mut(k)) {
            *v += seconds;
        }
        self.values[row::OBJECTS_MOVED] = self.moved.iter().filter(|v| **v > 0.0).count() as f32;
    }

    /// Keeps `value` when it beats the row; true when it does.
    pub fn record_best(&mut self, index: usize, value: f32) -> bool {
        match self.bests.get_mut(index) {
            Some(v) if value.is_finite() && value > *v => {
                *v = value;
                true
            }
            _ => false,
        }
    }

    pub fn value(&self, index: usize) -> f32 {
        self.values.get(index).copied().unwrap_or(0.0)
    }

    /// The ped type hit most (row 46): ties keep the earlier type, the scan runs jock .. security guard, then bum,
    /// then granny (0x8250D6D0 case 0x2E). None when no ped was hit.
    pub fn most_collided(&self) -> Option<usize> {
        let order = (1..row::PED_TYPES - 1).chain([0, row::PED_TYPES - 1]);
        let mut best: Option<(usize, f32)> = None;
        for t in order {
            let v = self.value(row::PED_HITS + t);
            if v > 0.0 && best.is_none_or(|(_, b)| b < v) {
                best = Some((t, v));
            }
        }
        best.map(|(t, _)| t)
    }

    /// The offline fetch (sub_82607840): enabled rows with a value other than 0, shuffled, at most 16.
    pub fn fetch(&self, enabled: &[bool], rng: &mut dyn FnMut() -> u32) -> Vec<usize> {
        let mut rows: Vec<usize> = (0..ROWS.min(enabled.len())).filter(|&i| enabled[i] && self.value(i) != 0.0).collect();
        shuffle(&mut rows, rng);
        rows.truncate(16);
        rows
    }
}

/// One bail's Hall of Meat record (the tracker 0x82DAF1D8, copied to P+0x3030 and added to the rows at bail end by
/// 0x8250F820). Retail counts 1/60 s ticks; ours adds game time, so the totals match at any fixed rate.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BailRecord {
    /// Ticks with the body not yet at rest (wipeout over_599 clear): row 45, time in bail.
    pub active_seconds: f32,
    /// Ticks with the wipeout response strength (+580) above 0, at rest or not: row 40, push offs.
    pub push_off_ticks: f32,
    /// Distinct peds / vehicles the body touched (the scorers 0x82DAF948 / 0x82DAFBC0 refuse a 9th).
    pub peds: Vec<u64>,
    pub vehicles: Vec<u64>,
    /// Distinct dynamic props (DMOs) in the body's active DMO slots, max 8 (the DMO scorer 0x82DAFFA0, record +0x458).
    pub objects: Vec<u32>,
    /// Finished airs (no bone touching), s; an air still open at bail end is not added (0x82DAEBC0).
    pub air_seconds: f32,
    air_open: f32,
    /// Finished airs' fall height (apex less the height at the last air tick, 0x82DAECB8), m, and the open air's.
    pub air_distance: f32,
    air_open_distance: f32,
    air_apex: Option<f32>,
    /// The skeleton center of mass's path on ground ticks (|velocity| x time), m.
    pub ground_distance: f32,
    /// The whole path, air included (M+0x840), and the longest stretch of it without an air (M+0x83C), m.
    pub distance: f32,
    pub longest_slide: f32,
    slide: f32,
    /// The bones' injury levels (0x82DAE9A8 / 0x82DAF1D8), when the tuning is loaded.
    pub injuries: crate::hall_of_meat::Injuries,
    pub rotation: crate::hall_of_meat::Rotation,
    pub poses: crate::hall_of_meat::Poses,
    /// Points of the new distinct peds / vehicles / props (the scorers' +0x7C sums; a refused 9th adds none).
    pub hit_points: u32,
    /// New entity hits while the pose is the judo kick (M+0x878).
    pub judo_kicks: u32,
    /// Each finished air's (time s, fall m): the score applies its graphs per air (0x82DAECB8 / 0x82DAEBC0).
    pub airs: Vec<(f32, f32)>,
    /// |body velocity| on the bail's first tick (M+0x180, latched by 0x82DAD2C0).
    pub start_speed: Option<f32>,
    /// The most rotation the bail reached (M+0x820), degrees.
    pub max_rotation: f32,
    /// The response strength summed over push-off ticks (M+0x82C), per 1/60 s tick.
    pub push_off_strength: f32,
    /// The scorers' points per ped / vehicle / prop, for the score HUD.
    pub ped_points: crate::hall_of_meat::HitPoints,
    pub vehicle_points: crate::hall_of_meat::HitPoints,
    pub object_points: crate::hall_of_meat::HitPoints,
}

/// One tick of the bail for [`BailRecord::tick`].
pub struct BailTick<'a> {
    pub dt: f32,
    /// The wipeout's body at rest (over_599).
    pub over: bool,
    /// Retail cVar2, PhysOut_Air +452 (our `use_air_reckoning_452`): stops the counters but push offs.
    pub frozen: bool,
    pub response_strength: f32,
    pub airborne: bool,
    /// The skeleton center of mass height and speed (retail `[skater+0x24]`, the system reckoning).
    pub centre: (f32, f32),
    /// The hips (physical part 23) rows 0..2 (retail `[skater+0x14]` +0x30 / +0x50 / +0x60).
    pub hips: [[f32; 4]; 3],
    /// The wipeout gesture stick (PhysOut_Trick +116 / +120).
    pub stick: [f32; 2],
    pub poses: Option<&'a crate::hall_of_meat::PoseTable>,
}

impl BailRecord {
    pub const ENTITY_CAP: usize = 8;
    pub const TICK_RATE: f32 = 60.0;

    /// `peds` / `vehicles` are this tick's contacts as (entity id, its points).
    pub fn tick(&mut self, t: &BailTick, peds: impl IntoIterator<Item = (u64, u32)>, vehicles: impl IntoIterator<Item = (u64, u32)>) {
        let (dt, counting) = (t.dt, !t.frozen);
        let (height, speed) = t.centre;
        self.start_speed.get_or_insert(speed);
        let new_air = t.airborne && self.air_apex.is_none();
        if new_air {
            self.poses.air_start();
        }
        if counting {
            self.distance += speed * dt;
        }
        if t.airborne {
            self.slide = 0.0;
            if counting {
                self.air_open += dt;
            }
            let apex = self.air_apex.map_or(height, |a| a.max(height));
            self.air_apex = Some(apex);
            self.air_open_distance = apex - height;
            if let Some(table) = t.poses {
                self.poses.air_tick(table, t.stick, self.rotation.total, t.frozen, t.dt);
            }
        } else {
            if self.air_apex.is_some() {
                self.airs.push((self.air_open, self.air_open_distance));
            }
            self.air_seconds += std::mem::take(&mut self.air_open);
            self.air_distance += std::mem::take(&mut self.air_open_distance);
            self.air_apex = None;
            self.poses.counted = None;
            if counting {
                self.ground_distance += speed * dt;
                self.slide += speed * dt;
                self.longest_slide = self.longest_slide.max(self.slide);
            }
        }
        self.rotation.tick(&t.hips, counting && !t.over);
        self.max_rotation = self.max_rotation.max(self.rotation.total);
        if counting && !t.over {
            self.active_seconds += dt;
        }
        if t.response_strength > 0.0 {
            self.push_off_ticks += dt * Self::TICK_RATE;
            self.push_off_strength += t.response_strength * dt * Self::TICK_RATE;
        }
        let mut new_hits = 0;
        self.object_points.begin_tick();
        for (list, hits, ids) in [(&mut self.peds, &mut self.ped_points, peds.into_iter().collect::<Vec<_>>()),
            (&mut self.vehicles, &mut self.vehicle_points, vehicles.into_iter().collect())] {
            hits.begin_tick();
            for (id, points) in ids {
                if list.len() < Self::ENTITY_CAP && !list.contains(&id) {
                    list.push(id);
                    hits.add(points, true);
                    self.hit_points += points;
                    new_hits += 1;
                }
            }
        }
        if self.poses.judo() {
            self.judo_kicks += new_hits;
        }
    }

    /// The tick's active DMO slots as (prop id, points). Every new prop counts (row 35), only ones worth points add a
    /// judo kick (the DMO scorer 0x82DAFFA0 counts "connected" hits only when 0x82DAFE38 gives points, b597).
    pub fn hit_objects(&mut self, slots: impl IntoIterator<Item = (u32, u32)>) {
        for (id, points) in slots {
            if self.objects.len() < Self::ENTITY_CAP && !self.objects.contains(&id) {
                self.objects.push(id);
                self.object_points.add(points, points > 0);
                self.hit_points += points;
                if points > 0 && self.poses.judo() {
                    self.judo_kicks += 1;
                }
            }
        }
    }

    /// What the ObjectiveHOM getters read of this bail once it closed.
    pub fn summary(&self) -> crate::hall_of_meat::BailSummary {
        crate::hall_of_meat::BailSummary { duration: self.active_seconds, peds: self.peds.len() as u32,
            vehicles: self.vehicles.len() as u32, objects: self.objects.len() as u32, levels: self.injuries.level }
    }

    /// The Hall of Meat score at bail close (0x82DADC48 = damage 0x82DAD448 + bonus 0x82DADA30, b880 §1.3 / §1.4).
    /// Each graph caps itself; parts truncate to integers, the body tweak graphs summed as floats first. The open
    /// air counts too. NOT RETAIL YET: the alternate rotation graph (skater mode 2 / 7, M+0x8B5).
    pub fn score(&self, tuning: Option<&crate::hall_of_meat::Tuning>, scoring: &crate::hall_of_meat::HomScoring) -> crate::hall_of_meat::BailScore {
        use crate::hall_of_meat::graph as k;
        let g = |slot: usize, x: f32| scoring.graphs[slot].eval(x);
        let damage = tuning.map_or(0, |t| {
            t.bones.iter().zip(self.injuries.level).filter_map(|(b, l)| usize::try_from(l).ok().and_then(|l| b.levels.get(l)))
                .map(|(points, _)| *points).sum()
        });
        let rolls = |pose: usize| ((self.poses.rotation[pose] + 90.0) / 360.0).floor().max(0.0);
        let body = (g(k::JUDO_KICKS, self.judo_kicks as f32) + g(k::SWAN_DIVE, self.poses.time[1]) + g(k::BARREL, rolls(3))
            + g(k::CANNONBALL, rolls(0))) as u32 + self.poses.points;
        let rotation = g(k::ROTATION, self.max_rotation) as u32;
        let start_speed = g(k::START_SPEED, self.start_speed.unwrap_or(0.0)) as u32;
        let open = self.air_apex.map(|_| (self.air_open, self.air_open_distance));
        let air = self.airs.iter().copied().chain(open).map(|(time, fall)| g(k::AIR_TIME, time) as u32 + g(k::AIR_FALL, fall) as u32).sum();
        let time = g(k::TIME_IN_BAIL, self.active_seconds) as u32;
        let push_off = g(k::PUSH_OFF, self.push_off_strength) as u32;
        let hits = self.hit_points;
        let total = damage + body + rotation + start_speed + air + time + push_off + hits;
        crate::hall_of_meat::BailScore { total, damage, body, rotation, start_speed, air, time, push_off, hits }
    }

    /// This tick for the score HUD; its air values cover the finished airs only (0x82DAEBC0).
    pub fn hud(&self, tuning: Option<&crate::hall_of_meat::Tuning>, scoring: &crate::hall_of_meat::HomScoring) -> crate::hall_of_meat::BailHud {
        use crate::hall_of_meat::graph as k;
        let score = self.score(tuning, scoring);
        let points = |slot: usize, x: f32| scoring.graphs[slot].eval(x) as u32;
        crate::hall_of_meat::BailHud {
            total: score.total,
            start_speed: self.start_speed.unwrap_or(0.0),
            max_fall: self.airs.iter().map(|a| a.1).fold(0.0, f32::max),
            max_air: self.airs.iter().map(|a| a.0).fold(0.0, f32::max),
            duration: self.active_seconds,
            rotation: self.max_rotation,
            speed_points: score.start_speed,
            fall_points: self.airs.iter().map(|a| points(k::AIR_FALL, a.1)).sum(),
            air_points: self.airs.iter().map(|a| points(k::AIR_TIME, a.0)).sum(),
            time_points: score.time,
            rotation_points: score.rotation,
            vehicles: self.vehicle_points.fresh().to_vec(),
            props: self.object_points.fresh().to_vec(),
            peds: self.ped_points.fresh().to_vec(),
            tweak: self.poses.counted,
        }
    }

    /// What the bail offers to the Personal Bests (0x8250F820).
    pub fn bests(&self, hom_score: u32) -> [(usize, f32); 18] {
        let rolls = |pose: usize| ((self.poses.rotation[pose] + 90.0) / 360.0).floor().max(0.0);
        [
            (best::BROKEN_BONES, self.injuries.counts().broken as f32),
            (best::HOM_SCORE, hom_score as f32),
            (best::FALL, self.air_distance),
            (best::OBJECTS_HIT, self.objects.len() as f32),
            (best::PEDS_HIT, self.peds.len() as f32),
            (best::CARS_HIT, self.vehicles.len() as f32),
            (best::CANNONBALLS, rolls(0)),
            (best::BARREL_ROLLS, rolls(3)),
            (best::JUDO_KICKS, self.judo_kicks as f32),
            (best::PUSH_OFFS, self.push_off_ticks.round()),
            (best::BODY_TWEAKS, self.poses.tweaks as f32),
            (best::BAIL_DISTANCE, self.distance),
            (best::BAIL_GROUND_DISTANCE, self.ground_distance),
            (best::BAIL_SLIDE, self.longest_slide),
            (best::BAIL_TIME, self.active_seconds),
            (best::BAIL_AIR_TIME, self.air_seconds),
            (best::BAIL_GROUND_TIME, (self.active_seconds - self.air_seconds).max(0.0)),
            (best::SPREAD_EAGLE, self.poses.longest[1]),
        ]
    }

    /// The rows 0x8250F820 adds at bail end; the injury counts come from 0x82510990.
    pub fn rows(&self) -> [(usize, f32); 21] {
        // Rolls: floor((degrees rotated in the pose + 90) / 360); barrel = pose 3, cannonball = pose 0 (0x8250F820).
        let rolls = |pose: usize| ((self.poses.rotation[pose] + 90.0) / 360.0).floor().max(0.0);
        let c = self.injuries.counts();
        [
            (row::BONES_BROKEN, c.broken as f32),
            (row::HEAD_HITS, f32::from(u8::from(self.injuries.head_hit()))),
            (row::GROIN_HITS, f32::from(u8::from(self.injuries.groin_hit()))),
            (row::DISLOCATIONS, c.dislocations as f32),
            (row::SPRAINS, c.sprains as f32),
            (row::BRUISES, c.bruises as f32),
            (row::SCRAPES, c.scrapes as f32),
            (row::TIME_IN_BAIL, self.active_seconds),
            (row::PUSH_OFFS, self.push_off_ticks.round()),
            (row::PEDS_HIT, self.peds.len() as f32),
            (row::VEHICLES_HIT, self.vehicles.len() as f32),
            (row::OBJECTS_HIT, self.objects.len() as f32),
            // Row 36: the time in bail less the air time (0x8250F820).
            (row::BAIL_GROUND_TIME, (self.active_seconds - self.air_seconds).max(0.0)),
            (row::BAIL_AIR_TIME, self.air_seconds),
            (row::BAIL_GROUND_DISTANCE, self.ground_distance),
            (row::BAIL_AIR_DISTANCE, self.air_distance),
            (row::BODY_TWEAKS, self.poses.tweaks as f32),
            (row::BARREL_ROLLS, rolls(3)),
            (row::CANNONBALL_ROLLS, rolls(0)),
            (row::JUDO_KICKS, self.judo_kicks as f32),
            (row::SPREAD_EAGLE_TIME, self.poses.time[1]),
        ]
    }
}

/// A distance kept up without a break (0x827750A8): offered to its Personal Best each time another whole metre is done.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Run {
    whole: f32,
    rest: f32,
}

impl Run {
    pub fn add(&mut self, metres: f32) -> Option<f32> {
        self.rest += metres;
        let whole = self.rest.trunc();
        (whole > 0.0).then(|| {
            self.whole += whole;
            self.rest -= whole;
            self.whole + self.rest
        })
    }
}

/// Push starts (0x82DB6EC0 pulses Q+0xA4 / Q+0xA3, 0x82775328 adds rows 19 / 20). While the state word +2468 has the
/// pushing bit 25, the push is a mongo push when bit 26 equals (regular stance == riding switch), else a regular one;
/// each kind counts on its rising edge, a mongo start first. The last tick's kinds are retail's flags_1296 bits 22 / 23.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PushLatch {
    mongo: bool,
    regular: bool,
}

impl PushLatch {
    /// The row to add 1 to this tick, if a push started.
    pub fn update(&mut self, flags_2468: u32, regular_stance: bool, riding_switch: bool) -> Option<usize> {
        let (mut mongo, mut regular) = (false, false);
        if flags_2468 & (1 << 25) != 0 {
            if (flags_2468 & (1 << 26) != 0) == (regular_stance == riding_switch) {
                mongo = true;
            } else {
                regular = true;
            }
        }
        let started = if !self.mongo && mongo {
            Some(row::MONGO_PUSHES)
        } else if !self.regular && regular {
            Some(row::PUSHES)
        } else {
            None
        };
        *self = Self { mongo, regular };
        started
    }
}

/// Fisher-Yates with the tips RNG (retail's own shuffle order is not decoded; the outcome, a uniform order, is).
pub fn shuffle(rows: &mut [usize], rng: &mut dyn FnMut() -> u32) {
    for i in (1..rows.len()).rev() {
        let j = rng() as usize % (i + 1);
        rows.swap(i, j);
    }
}

/// Seconds in the default time format `hh:mm:ss.ff` (0x8290EB38): a field shows when it or an earlier field is not
/// zero, padded to its width; the hundredths show only without hours.
pub fn clock(seconds: f32) -> String {
    let total = (seconds.max(0.0) * 100.0) as u64;
    let (h, m, s, f) = (total / 360_000, total / 6_000 % 60, total / 100 % 60, total % 100);
    let mut out = String::new();
    if h > 0 {
        out.push_str(&format!("{h:02}:"));
    }
    if m > 0 || !out.is_empty() {
        out.push_str(&format!("{m:02}:"));
    }
    if s > 0 || f > 0 || !out.is_empty() {
        out.push_str(&format!("{s:02}"));
        if h == 0 {
            out.push_str(&format!(".{f:02}"));
        }
    }
    out
}

/// The `distance` text type (0x824FE848): one decimal and the meter word, or under imperial units the value times 3.0
/// (retail's factor) and the feet word.
pub fn distance_text(metres: f64, imperial: bool, float: &dyn Fn(f64, usize) -> String, metres_word: &str, feet_word: &str) -> String {
    if imperial {
        format!("{} {}", float(metres * 3.0, 1), feet_word)
    } else {
        format!("{} {}", float(metres, 1), metres_word)
    }
}

/// What a row shows: the localized pieces the caller passes in (units setting, unit words, number grouping and the
/// ped type names).
pub struct Format<'a> {
    /// Game Settings > Units: imperial (the distance handler 0x824FE848 multiplies by 3.0 and shows feet).
    pub imperial: bool,
    /// `ID_COMMON_METRIC_DISTANCE`, `ID_COMMON_METRIC_NEW_FEET`, `ID_COMMON_METRIC_TIME`.
    pub metres: &'a str,
    pub feet: &'a str,
    pub seconds: &'a str,
    pub int: &'a dyn Fn(i64) -> String,
    pub float: &'a dyn Fn(f64, usize) -> String,
    pub money: &'a dyn Fn(f64) -> String,
    /// The ped type name by type (0 bum .. 13 granny).
    pub ped_type: &'a dyn Fn(usize) -> String,
}

impl CareerStats {
    pub fn format(&self, index: usize, f: &Format) -> String {
        self.text(kind(index), self.value(index), f)
    }

    pub fn format_best(&self, index: usize, f: &Format) -> String {
        self.text(best::kind(index), self.bests.get(index).copied().unwrap_or(0.0), f)
    }

    fn text(&self, kind: Kind, v: f32, f: &Format) -> String {
        let distance = |metres: f64| distance_text(metres, f.imperial, f.float, f.metres, f.feet);
        match kind {
            Kind::Time if v <= 0.0 => format!("#0 {}", f.seconds),
            Kind::Time => format!("{} {}", clock(v), f.seconds),
            Kind::DistanceWhole => distance(v.trunc() as f64),
            Kind::Distance => distance(v as f64),
            Kind::Percent => {
                let attempts = v;
                let pct = if attempts > 0.0 { (self.value(row::BODY_FLIPS) / attempts * 100.0).floor().clamp(0.0, 100.0) } else { 0.0 };
                format!("{}%", pct as i64)
            }
            // With no hit at all retail names the first type it scans, the jock (0x8250DC9C).
            Kind::PedType => (f.ped_type)(self.most_collided().unwrap_or(1)),
            Kind::Money => (f.money)(v as f64),
            Kind::Integer => (f.int)(v as i64),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_has_its_own_name() {
        for names in [&row::NAMES[..], &best::NAMES[..]] {
            assert_eq!(names.iter().collect::<std::collections::BTreeSet<_>>().len(), names.len());
        }
        for (i, name) in [(row::WIPEOUTS, "wipeouts"), (row::SUCCESSFUL_TRICKS, "successful_tricks"), (row::BODY_TWEAKS, "body_tweaks"),
            (row::PUSH_OFFS, "push_offs"), (row::MOST_COLLIDED, "most_collided"), (row::PED_HITS, "hits_bum"),
            (row::PED_HITS + row::PED_TYPES - 1, "hits_granny"), (row::SPOT_TUTORIALS, "spot_tutorials"), (row::BOARDS_OWNED, "boards_owned")] {
            assert_eq!(row::NAMES[i], name);
        }
        for (i, name) in [(best::STAIR_GAP, "stair_gap"), (best::BROKEN_BONES, "broken_bones"), (best::CANNONBALLS, "cannonballs"),
            (best::BAIL_SLIDE, "bail_slide"), (best::SPREAD_EAGLE, "spread_eagle")] {
            assert_eq!(best::NAMES[i], name);
        }
    }

    fn fmt() -> Format<'static> {
        Format {
            imperial: false,
            metres: "m",
            feet: "ft",
            seconds: "s",
            int: &|n| n.to_string(),
            float: &|x, d| format!("{x:.d$}"),
            money: &|x| format!("${x:.0}"),
            ped_type: &|t| ["Bum", "Jock"].get(t).unwrap_or(&"?").to_string(),
        }
    }

    #[test]
    fn records_add_except_the_set_rows() {
        let mut s = CareerStats::default();
        s.record(row::PUSHES, 1.0);
        s.record(row::PUSHES, 1.0);
        s.record(row::BOARDS_OWNED, 3.0);
        s.record(row::BOARDS_OWNED, 2.0);
        s.record(row::DISTANCE, f32::NAN);
        assert_eq!((s.value(row::PUSHES), s.value(row::BOARDS_OWNED), s.value(row::DISTANCE)), (2.0, 2.0, 0.0));
    }

    #[test]
    fn the_clock_drops_leading_zero_fields_and_the_hundredths_with_hours() {
        assert_eq!(clock(83.45), "01:23.45");
        assert_eq!(clock(5.2), "05.20");
        assert_eq!(clock(3723.5), "01:02:03");
        assert_eq!(clock(0.0), "");
    }

    #[test]
    fn values_format_by_kind() {
        let mut s = CareerStats::default();
        s.record(row::DISTANCE, 1234.56);
        s.record(row::GRIND_DISTANCE, 12.34);
        s.record(row::TIME_PLAYED, 83.45);
        s.record(row::BODY_FLIPS, 2.0);
        s.record(row::BODY_FLIP_ATTEMPTS, 3.0);
        s.record(row::PED_HITS + 1, 2.0);
        s.record(row::PED_HITS, 2.0);
        let f = fmt();
        assert_eq!(s.format(row::DISTANCE, &f), "1234.0 m");
        assert_eq!(s.format(row::GRIND_DISTANCE, &f), "12.3 m");
        assert_eq!(s.format(row::TIME_PLAYED, &f), "01:23.45 s");
        assert_eq!(s.format(row::INVERT_TIME, &f), "#0 s");
        assert_eq!(s.format(row::BODY_FLIP_ATTEMPTS, &f), "66%");
        assert_eq!(s.format(row::MOST_COLLIDED, &f), "Jock", "a tie keeps the type scanned first (jock before bum)");
        assert_eq!(s.format(row::PUSHES, &f), "0");
        assert_eq!(CareerStats::default().format(row::MOST_COLLIDED, &f), "Jock", "no hit yet");
        let imperial = Format { imperial: true, ..fmt() };
        assert_eq!(s.format(row::GRIND_DISTANCE, &imperial), "37.0 ft");
    }

    #[test]
    fn a_best_only_rises_and_formats_by_its_row() {
        let mut s = CareerStats::default();
        assert!(s.record_best(best::GRIND, 12.34));
        assert!(!s.record_best(best::GRIND, 12.0) && !s.record_best(best::GRIND, f32::NAN) && !s.record_best(99, 1.0));
        s.record_best(best::AIR_TIME, 5.2);
        s.record_best(best::LINE_SCORE, 900.0);
        let f = fmt();
        assert_eq!([best::GRIND, best::AIR_TIME, best::LINE_SCORE, best::PEDS_HIT, best::SPREAD_EAGLE].map(|i| s.format_best(i, &f)),
            ["12.3 m", "05.20 s", "900", "0", "#0 s"]);
    }

    #[test]
    fn moved_kinds_are_counted_once() {
        let mut s = CareerStats::default();
        for kind in [Some(3), Some(3), Some(51), None, Some(52)] {
            s.record_moved(kind, 0.5);
        }
        assert_eq!((s.value(row::OBJECT_MOVE_TIME), s.value(row::OBJECTS_MOVED)), (2.5, 2.0));
    }

    #[test]
    fn a_run_is_offered_at_every_whole_metre() {
        let mut run = Run::default();
        assert_eq!([0.5, 0.25, 0.5, 0.25, 2.5].map(|m| run.add(m)), [None, None, Some(1.25), None, Some(4.0)]);
    }

    #[test]
    fn a_bail_offers_its_longest_slide_and_whole_path() {
        let mut b = BailRecord::default();
        let tick = |airborne: bool, speed: f32| BailTick { dt: 0.5, over: false, frozen: false, response_strength: 0.0, airborne, centre: (0.0, speed),
            hips: [[0.0; 4]; 3], stick: [0.0; 2], poses: None };
        for (airborne, speed) in [(false, 4.0), (false, 2.0), (true, 6.0), (false, 1.0)] {
            b.tick(&tick(airborne, speed), [(1, 0)], []);
        }
        let of = |row: usize| b.bests(700).iter().find(|r| r.0 == row).unwrap().1;
        assert_eq!([best::BAIL_DISTANCE, best::BAIL_GROUND_DISTANCE, best::BAIL_SLIDE, best::BAIL_TIME, best::BAIL_AIR_TIME, best::BAIL_GROUND_TIME].map(of),
            [6.5, 3.5, 3.0, 2.0, 0.5, 1.5]);
        assert_eq!([best::HOM_SCORE, best::PEDS_HIT, best::CARS_HIT].map(of), [700.0, 1.0, 0.0]);
    }

    #[test]
    fn the_fetch_keeps_enabled_rows_with_values_at_most_16() {
        let mut s = CareerStats::default();
        let mut enabled = vec![true; ROWS];
        enabled[row::PUSHES] = false;
        s.record(row::PUSHES, 1.0);
        s.record(row::DISTANCE, 5.0);
        assert_eq!(s.fetch(&enabled, &mut || 0), [row::DISTANCE]);
        for i in 0..30 {
            s.record(i, 1.0);
        }
        assert_eq!(s.fetch(&enabled, &mut || 7).len(), 16);
    }

    #[test]
    fn pushes_count_on_the_rising_edge_by_kind() {
        let mut l = PushLatch::default();
        let push = 1 << 25;
        let right = 1 << 26;
        assert_eq!(l.update(0, true, true), None);
        // Bit 26 clear, stance == switch: not equal, a regular push.
        assert_eq!(l.update(push, true, true), Some(row::PUSHES));
        assert_eq!(l.update(push, true, true), None);
        assert_eq!(l.update(push | right, true, false), None);
        // The kind changes while pushing: the new kind starts.
        assert_eq!(l.update(push | right, true, true), Some(row::MONGO_PUSHES));
        assert_eq!(l.update(0, true, true), None);
        assert_eq!(l.update(push, true, false), Some(row::MONGO_PUSHES));
    }

    fn tick(dt: f32, over: bool, response_strength: f32, airborne: bool, height: f32) -> BailTick<'static> {
        let hips = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];
        BailTick { dt, over, frozen: false, response_strength, airborne, centre: (height, 3.0), hips, stick: [0.0; 2], poses: None }
    }

    /// Every graph y = 1000 x on 0..7, so each part reads back its input.
    fn linear() -> crate::hall_of_meat::HomScoring {
        let g = crate::hall_of_meat::Graph { xs: std::array::from_fn(|i| i as f32), ys: std::array::from_fn(|i| i as f32 * 1000.0) };
        crate::hall_of_meat::HomScoring { graphs: [g; 12], ..Default::default() }
    }

    #[test]
    fn the_bail_score_is_damage_plus_the_graphed_bonus_parts() {
        let mut b = BailRecord { judo_kicks: 2, max_rotation: 3.0, start_speed: Some(2.0), active_seconds: 4.0,
            push_off_strength: 0.5, airs: vec![(1.0, 2.0)], ..Default::default() };
        b.poses.time[1] = 1.5;
        b.poses.points = 500;
        let s = b.score(None, &linear());
        assert_eq!((s.body, s.rotation, s.start_speed, s.air, s.time, s.push_off), (4000, 3000, 2000, 3000, 4000, 500),
            "body = judo 2000 + swan dive 1500 + 500 pose points");
        assert_eq!(s.total, 16500);
    }

    #[test]
    fn an_air_still_open_at_close_scores_and_each_air_is_graphed_on_its_own() {
        let mut b = BailRecord::default();
        b.tick(&tick(1.0, false, 0.0, true, 2.0), [], []);
        b.tick(&tick(1.0, false, 0.0, true, 1.0), [], []);
        b.tick(&tick(0.5, false, 0.0, false, 0.0), [], []);
        assert_eq!(b.airs, vec![(2.0, 1.0)], "a finished air keeps its own time and fall");
        b.tick(&tick(1.0, false, 0.0, true, 3.0), [], []);
        let s = b.score(None, &linear());
        assert_eq!(s.air, 2000 + 1000 + 1000, "the open air (1 s, no fall yet) counts at close");
        assert_eq!(s.start_speed, 3000, "the speed of the first tick");
    }

    /// 0x82DAFAB0: a type in the pairs takes its points, any other (also -1) the default; each new distinct entity under
    /// the cap of 8 adds its points once, and they join the total.
    #[test]
    fn new_ped_and_vehicle_hits_add_their_entity_points_to_the_score() {
        let points = crate::hall_of_meat::EntityPoints { pairs: vec![(11, 500)], default: 1000 };
        assert_eq!((points.points(11), points.points(0), points.points(crate::hall_of_meat::NO_ENTITY_TYPE)), (500, 1000, 1000));
        let mut b = BailRecord::default();
        let t = tick(1.0 / 60.0, false, 0.0, false, 0.0);
        b.tick(&t, [(1, 500), (1, 500), (2, 1000)], [(9, 1000)]);
        b.tick(&t, [(2, 1000)], []);
        for id in 10..20 {
            b.tick(&t, [], [(id, 1000)]);
        }
        assert_eq!(b.hit_points, 500 + 1000 + 8 * 1000, "repeats add nothing; the 9th vehicle is refused");
        b.hit_objects([(4, 1500), (4, 1500), (5, 0)]);
        assert_eq!(b.hit_points, 500 + 1000 + 8 * 1000 + 1500, "a new prop adds its points once");
        let table = crate::hall_of_meat::HomScoring {
            props: crate::hall_of_meat::EntityPoints { pairs: vec![(0, 0), (1, 500)], default: 1000 }, ..Default::default()
        };
        assert_eq!([table.prop_points(Some((10000, 1))), table.prop_points(Some((-1, 1))), table.prop_points(Some((-1, 0))),
            table.prop_points(Some((-1, 7))), table.prop_points(None)], [10000, 500, 0, 1000, 1000]);
        let s = b.score(None, &linear());
        assert_eq!(s.hits, b.hit_points);
        assert_eq!(s.total - s.hits, s.damage + s.body + s.rotation + s.start_speed + s.air + s.time + s.push_off);
    }

    #[test]
    fn the_hud_reads_finished_airs_and_this_ticks_hits() {
        let mut b = BailRecord::default();
        b.tick(&tick(1.0, false, 0.0, true, 3.0), [(1, 500)], []);
        let h = b.hud(None, &linear());
        assert_eq!((h.start_speed, h.speed_points, h.peds.clone()), (3.0, 3000, vec![500]));
        assert_eq!((h.max_air, h.max_fall, h.air_points, h.fall_points), (0.0, 0.0, 0, 0), "the air is still open");
        assert!(h.total > h.speed_points + 500, "the open air is in the total");
        b.tick(&tick(1.0, false, 0.0, true, 1.0), [(1, 500)], [(9, 1000), (10, 250)]);
        b.hit_objects([(4, 0), (5, 750)]);
        let h = b.hud(None, &linear());
        assert_eq!((h.peds.len(), h.vehicles.clone(), h.props.clone()), (0, vec![1000, 250], vec![750]));
        b.tick(&tick(1.0, false, 0.0, false, 0.0), [], []);
        let h = b.hud(None, &linear());
        assert_eq!((h.max_air, h.max_fall, h.air_points, h.fall_points), (2.0, 2.0, 2000, 2000));
        assert!(h.vehicles.is_empty() && h.props.is_empty() && h.tweak.is_none());
        assert_eq!(h.total, b.score(None, &linear()).total);
    }

    #[test]
    fn a_bail_record_counts_time_push_offs_and_distinct_entities() {
        let mut b = BailRecord::default();
        let dt = 1.0 / 60.0;
        for i in 0..20u64 {
            // Air 4..8 rises to 2 m at tick 5 and falls to 0.5 m; air 19 at 1 m.
            let height = match i { 4 => 1.0, 5 => 2.0, 6 => 1.0, 7 => 0.5, 19 => 1.0, _ => 0.0 };
            let t = tick(dt, i >= 12, if i < 5 || i >= 18 { 0.5 } else { 0.0 }, (4..8).contains(&i) || i >= 19, height);
            b.tick(&t, [(i % 3, 0), (100 + i, 0)], []);
        }
        b.tick(&tick(dt, true, 0.0, false, 0.0), [], [(7, 0), (7, 0)]);
        let rows = &b.rows()[7..11];
        assert!((rows[0].1 - 12.0 * dt).abs() < 1e-6);
        assert_eq!(rows[1], (row::PUSH_OFFS, 7.0));
        assert_eq!(rows[2], (row::PEDS_HIT, BailRecord::ENTITY_CAP as f32));
        assert_eq!(rows[3], (row::VEHICLES_HIT, 1.0));
        assert!(b.rows()[..7].iter().all(|r| r.1 == 0.0));
        // Props: distinct, max 8, each counts with or without points; outside the judo pose none adds a kick.
        b.hit_objects((0..12u32).map(|i| (i % 10, i % 2)));
        b.hit_objects([(3, 50)]);
        assert_eq!(b.objects.len(), BailRecord::ENTITY_CAP);
        assert_eq!(b.rows()[11], (row::OBJECTS_HIT, BailRecord::ENTITY_CAP as f32));
        assert_eq!(b.summary().objects, BailRecord::ENTITY_CAP as u32);
        assert_eq!(b.judo_kicks, 0);
        // Two airs: 4 ticks, then 1 tick closed by the last call.
        assert!((b.rows()[13].1 - 5.0 * dt).abs() < 1e-6);
        assert!((b.rows()[12].1 - 7.0 * dt).abs() < 1e-6);
        assert!((b.rows()[15].1 - 1.5).abs() < 1e-6, "{:?}", b.rows()[15]);
        // Ground ticks: 0..4, 8..19 and the last call = 16 at 3 m/s.
        assert!((b.rows()[14].1 - 16.0 * dt * 3.0).abs() < 1e-5);
    }
}
