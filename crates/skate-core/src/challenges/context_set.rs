//! The skater's scoring context sets and the air collector behind ObjectiveContextual (research b1100).

use super::objectives::{Contextual, ACHIEVEMENT_AIR_OFF, ACHIEVEMENT_AIR_ONTO, ACHIEVEMENT_AIR_OVER};

/// Context groups: 0 peds, 1 vehicles, 2 skaters, 3 world objects, 4 other.
pub const GROUPS: usize = 5;
/// Pairs per group sub-list (the 68-byte sub-list holds 8 {id, entity}; 82DA14A0).
pub const GROUP_CAPACITY: usize = 8;
pub const GROUP_PEDS: usize = 0;
pub const GROUP_VEHICLES: usize = 1;
pub const GROUP_SKATERS: usize = 2;
pub const GROUP_WORLD_OBJECTS: u32 = 3;
/// At most this many records per air: three achievements over every group.
pub const AIR_RECORDS: usize = 3 * GROUPS * GROUP_CAPACITY;

/// The over test's values (82DA6DB8); retail defaults, a mod or data can replace them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    /// The segment from A runs to A + (0, segment, 0) (821A0314 = -10.0).
    pub segment: f32,
    /// B must be this far above the hit point (82063A48 = 0.001).
    pub margin: f32,
    /// How far below A the ground probe for B looks, m (822F917C).
    pub probe: f32,
    /// Horizontal reach around a ped's body, m squared (822F9558).
    pub ped_reach_sq: f32,
    /// The same around another skater (822F9184).
    pub skater_reach_sq: f32,
    /// How near a ped, a car or another skater must be, m (82063B08, 82099250, the root of 8211F0F8).
    pub ped_range: f32,
    pub vehicle_range: f32,
    pub skater_range: f32,
    /// A car is passed over above this height of its own frame, m (82063B94).
    pub vehicle_lift: f32,
}

impl Default for Tuning {
    fn default() -> Self {
        Self { segment: -10.0, margin: 0.001, probe: 100.0, ped_reach_sq: 0.3025, skater_reach_sq: 0.64, ped_range: 3.0, vehicle_range: 8.0, skater_range: 3.0,
            vehicle_lift: 0.51 }
    }
}

/// Something with a body a skater can pass over: a ped, a car, another skater.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Passing {
    pub group: usize,
    pub id: u32,
    pub entity: u32,
    pub shape: PassingShape,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PassingShape {
    /// Two points of a body (827609F8, 82760C20), in the order they are tested.
    Body([[f32; 3]; 2]),
    /// A car's frame: position, rotation columns, half width (x) and half length (z).
    Car { position: [f32; 3], basis: [[f32; 3]; 3], half: [f32; 2] },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Height {
    Under,
    Over,
    Beside,
}

/// 82DA73B8 on both body points: `p` near one of them, against the heights the two span.
fn body_height(p: [f32; 3], body: &[[f32; 3]; 2], reach_sq: f32) -> Height {
    let near = body.iter().any(|b| (b[0] - p[0]).powi(2) + (b[2] - p[2]).powi(2) < reach_sq);
    let (low, high) = (body[0][1].min(body[1][1]), body[0][1].max(body[1][1]));
    match near {
        true if p[1] > high => Height::Over,
        true if p[1] < low => Height::Under,
        _ => Height::Beside,
    }
}

impl Passing {
    /// The skater is over it. `category`: the filtered state (1 ground and 3 grind test the board, 2 air the hips and
    /// then the board, the rest the hips; 82DA7550, 82DA76F8). A car tests the hips alone (82DA69B0).
    pub fn passed(&self, tuning: &Tuning, category: u32, hips: [f32; 3], board: [f32; 3]) -> bool {
        let distance_sq = |a: [f32; 3], b: [f32; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>();
        match &self.shape {
            PassingShape::Body(body) => {
                let (reach_sq, range) = match self.group {
                    GROUP_SKATERS => (tuning.skater_reach_sq, tuning.skater_range),
                    _ => (tuning.ped_reach_sq, tuning.ped_range),
                };
                if !body.iter().any(|b| distance_sq(*b, hips) < range * range) {
                    return false;
                }
                let height = match category {
                    1 | 3 => body_height(board, body, reach_sq),
                    2 => match body_height(hips, body, reach_sq) {
                        Height::Beside => body_height(board, body, reach_sq),
                        height => height,
                    },
                    _ => body_height(hips, body, reach_sq),
                };
                height == Height::Over
            }
            PassingShape::Car { position, basis, half } => {
                if distance_sq(*position, hips) >= tuning.vehicle_range * tuning.vehicle_range {
                    return false;
                }
                let from: [f32; 3] = std::array::from_fn(|i| hips[i] - position[i] - tuning.vehicle_lift * basis[1][i]);
                let [x, y, z]: [f32; 3] = std::array::from_fn(|axis| (0..3).map(|i| basis[axis][i] * from[i]).sum());
                z.abs() < half[1] && x.abs() < half[0] && y > 0.0
            }
        }
    }
}

/// A world object's box: center, rotation columns (local to world) and half extents.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ObjectBox {
    pub center: [f32; 3],
    pub basis: [[f32; 3]; 3],
    pub half: [f32; 3],
}

fn to_local(b: &ObjectBox, v: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| (0..3).map(|j| b.basis[i][j] * v[j]).sum())
}

/// 82DA6DB8 with the slab clip 82DA6CB0: true (result 1) when the segment from A down to A + segment meets the box
/// and B is more than the margin above the point where the segment leaves it (t_exit); false (result 2) otherwise.
pub fn over(tuning: &Tuning, a: [f32; 3], b: [f32; 3], object: &ObjectBox) -> bool {
    exit_height(tuning, a, object).is_some_and(|hit_y| above(tuning, b, hit_y))
}

/// Which test points count for world objects by the filtered state (82DA6F58): 0 the hips, 1 the board. On the ground and
/// in a grind the board, in the air the hips and then the board, else the hips.
pub fn over_points(category: u32) -> &'static [usize] {
    match category {
        1 | 3 => &[1],
        2 => &[0, 1],
        _ => &[0],
    }
}

/// The over test's comparison: B.y - hit.y > margin (NaN passes, as retail's `ble`).
pub fn above(tuning: &Tuning, b: [f32; 3], hit_y: f32) -> bool {
    let d = b[1] - hit_y;
    d > tuning.margin || d.is_nan()
}

/// The clip half of the over test: the height where the segment from A leaves the box, `None` on a miss.
pub fn exit_height(tuning: &Tuning, a: [f32; 3], object: &ObjectBox) -> Option<f32> {
    let start = to_local(object, std::array::from_fn(|i| a[i] - object.center[i]));
    let dir = to_local(object, [0.0, tuning.segment, 0.0]);
    let (mut enter, mut exit) = (0.0f32, 1.0f32);
    for axis in 0..3 {
        let (lo, hi) = (-object.half[axis], object.half[axis]);
        if dir[axis].abs() < 1e-6 {
            if start[axis] < lo || start[axis] > hi {
                return None;
            }
            continue;
        }
        let (t1, t2) = ((lo - start[axis]) / dir[axis], (hi - start[axis]) / dir[axis]);
        enter = enter.max(t1.min(t2));
        exit = exit.min(t1.max(t2));
        if enter > exit {
            return None;
        }
    }
    Some(a[1] + exit * tuning.segment)
}

/// One frame's context set: per group, sub-list 0 {object id, entity type}, unique, at most [`GROUP_CAPACITY`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContextSet {
    pub groups: [Vec<(u32, u32)>; GROUPS],
}

impl ContextSet {
    /// ScoreIdList_AddUnique 82DA14A0: a full list drops new entries.
    pub fn add(&mut self, group: usize, id: u32, entity: u32) {
        let list = &mut self.groups[group];
        if list.len() < GROUP_CAPACITY && !list.iter().any(|e| e.0 == id) {
            list.push((id, entity));
        }
    }

    pub fn union(&mut self, other: &ContextSet) {
        for (g, list) in other.groups.iter().enumerate() {
            for &(id, entity) in list {
                self.add(g, id, entity);
            }
        }
    }

    /// 82DA1570: drop every entry whose id is in the same group of `other`.
    pub fn minus(&self, other: &ContextSet) -> ContextSet {
        ContextSet { groups: std::array::from_fn(|g| self.groups[g].iter().copied()
            .filter(|e| !other.groups[g].iter().any(|o| o.0 == e.0)).collect()) }
    }

    pub fn counts(&self) -> [u32; GROUPS] {
        std::array::from_fn(|g| self.groups[g].len() as u32)
    }

    pub fn is_empty(&self) -> bool {
        self.groups.iter().all(Vec::is_empty)
    }
}

/// One air's records, in 82C74738's order (AirOff, AirOnto, AirOver), each group in order (82C74C40).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AirRecords {
    pub records: [Contextual; AIR_RECORDS],
    pub len: usize,
    /// Counts the airs that ended, so a reader can tell a new result from the last one.
    pub serial: u32,
}

impl Default for AirRecords {
    fn default() -> Self {
        Self { records: [Contextual::default(); AIR_RECORDS], len: 0, serial: 0 }
    }
}

impl AirRecords {
    pub fn as_slice(&self) -> &[Contextual] {
        &self.records[..self.len]
    }
}

/// Score_AirCollector's context part: Restart 82DA8078 keeps the takeoff set, UpdateScore 82DA8A70 unions every air
/// frame's set, Commit 8550 / 82C74738 make the records at the air's end.
#[derive(Clone, Debug, Default)]
pub struct AirCollector {
    takeoff: ContextSet,
    union: ContextSet,
    in_air: bool,
    /// Objects per group the air has passed over so far; the whole air's once it ended.
    pub over: [u32; GROUPS],
    pub last: AirRecords,
}

impl AirCollector {
    /// One physics tick with this tick's set and whether the skater is in the air.
    pub fn step(&mut self, current: &ContextSet, in_air: bool) {
        match (self.in_air, in_air) {
            (false, true) => {
                self.takeoff = current.clone();
                self.union = current.clone();
                self.over = [0; GROUPS];
            }
            (true, true) => {
                self.union.union(current);
                self.over = self.over_set(current).counts();
            }
            (true, false) => self.commit(current),
            (false, false) => {}
        }
        self.in_air = in_air;
    }

    fn over_set(&self, landing: &ContextSet) -> ContextSet {
        self.union.minus(&self.takeoff).minus(landing)
    }

    fn commit(&mut self, landing: &ContextSet) {
        let off = self.takeoff.minus(landing);
        let onto = landing.minus(&self.takeoff);
        let over = self.over_set(landing);
        self.over = over.counts();
        let mut out = AirRecords { serial: self.last.serial.wrapping_add(1), ..Default::default() };
        for (achievement, set) in [(ACHIEVEMENT_AIR_OFF, &off), (ACHIEVEMENT_AIR_ONTO, &onto), (ACHIEVEMENT_AIR_OVER, &over)] {
            for (g, list) in set.groups.iter().enumerate() {
                for &(id, entity) in list {
                    out.records[out.len] = Contextual { achievement, group: g as u32, id, entity };
                    out.len += 1;
                }
            }
        }
        self.last = out;
    }

    /// A placement or reset: the air in progress is dropped.
    pub fn reset(&mut self) {
        self.in_air = false;
        self.over = [0; GROUPS];
        self.takeoff = ContextSet::default();
        self.union = ContextSet::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDENTITY: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    // A dumpster-sized box standing on the street (y 6.41..8.18).
    const DUMPSTER: ObjectBox = ObjectBox { center: [0.0, 7.295, 0.0], basis: IDENTITY, half: [1.0, 0.885, 0.8] };

    #[test]
    fn the_state_picks_the_points_for_world_objects() {
        assert_eq!(over_points(1), [1]);
        assert_eq!(over_points(3), [1]);
        assert_eq!(over_points(2), [0, 1]);
        assert_eq!(over_points(4), [0]);
        assert_eq!(over_points(0), [0]);
    }

    #[test]
    fn over_needs_the_ground_point_above_the_box_bottom() {
        let t = Tuning::default();
        assert!(over(&t, [0.0, 9.5, 0.0], [0.0, 8.18, 0.0], &DUMPSTER), "B on the lid");
        assert!(!over(&t, [0.0, 7.3, 0.0], [0.0, 6.41, 0.0], &DUMPSTER), "B on the box bottom (inside)");
        assert!(!over(&t, [3.0, 9.5, 0.0], [3.0, 6.35, 0.0], &DUMPSTER), "no box under A");
        assert!(!over(&t, [0.0, 20.0, 0.0], [0.0, 8.18, 0.0], &DUMPSTER), "box more than 10 m below A");
    }

    #[test]
    fn rotated_box_uses_its_local_frame() {
        let t = Tuning::default();
        // A quarter turn about y: x extent 0.8, z extent 1.0 in the world.
        let turned = ObjectBox { basis: [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]], ..DUMPSTER };
        assert!(over(&t, [0.0, 9.5, 0.95], [0.0, 8.18, 0.95], &turned));
        assert!(!over(&t, [0.95, 9.5, 0.0], [0.95, 8.18, 0.0], &turned));
    }

    fn set(entries: &[(u32, u32)]) -> ContextSet {
        let mut s = ContextSet::default();
        for &(id, e) in entries {
            s.add(GROUP_WORLD_OBJECTS as usize, id, e);
        }
        s
    }

    #[test]
    fn air_over_is_the_union_minus_takeoff_and_landing() {
        let mut c = AirCollector::default();
        c.step(&set(&[(1, 21)]), false);
        c.step(&set(&[(1, 21)]), true);
        c.step(&set(&[(7, 25)]), true);
        c.step(&set(&[]), true);
        c.step(&set(&[(9, 22)]), false);
        let kinds: Vec<_> = c.last.as_slice().iter().map(|r| (r.achievement, r.group, r.id, r.entity)).collect();
        assert_eq!(kinds, vec![(ACHIEVEMENT_AIR_OFF, 3, 1, 21), (ACHIEVEMENT_AIR_ONTO, 3, 9, 22), (ACHIEVEMENT_AIR_OVER, 3, 7, 25)]);
        assert_eq!((c.last.serial, c.over), (1, [0, 0, 0, 1, 0]));
    }

    #[test]
    fn a_ped_is_passed_over_above_its_head_and_hips() {
        let t = Tuning::default();
        let ped = |group| Passing { group, id: 1, entity: 2, shape: PassingShape::Body([[0.0, 0.5, 0.0], [0.0, 1.3, 0.0]]) };
        let passed = |category, hips: f32, board: f32, x: f32| ped(GROUP_PEDS).passed(&t, category, [x, hips, 0.0], [x, board, 0.0]);
        assert!(passed(2, 2.0, 1.2, 0.0), "in the air the hips decide");
        assert!(!passed(2, 1.2, 1.5, 0.6), "too far to the side");
        assert!(passed(2, 1.2, 1.31, 0.0), "hips beside it: the board");
        assert!(!passed(1, 2.0, 1.2, 0.0) && passed(3, 1.0, 1.4, 0.0), "riding and grinding: the board alone");
        assert!(!passed(2, 0.4, 2.0, 0.0), "under it");
        assert!(!passed(2, 4.5, 3.6, 0.0), "out of range");
        assert!(ped(GROUP_SKATERS).passed(&t, 2, [0.7, 2.0, 0.0], [0.7, 1.4, 0.0]) && !passed(2, 2.0, 1.4, 0.7), "a skater reaches farther");
    }

    #[test]
    fn a_car_is_passed_over_inside_its_outline() {
        // Turned a quarter: its length lies along world x.
        let shape = PassingShape::Car { position: [10.0, 1.0, 0.0], basis: [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]], half: [0.9, 2.2] };
        let car = Passing { group: GROUP_VEHICLES, id: 1, entity: 2, shape };
        let passed = |hips| car.passed(&Tuning::default(), 2, hips, [0.0; 3]);
        assert!(passed([12.0, 3.0, 0.0]) && !passed([10.0, 3.0, 2.0]));
        assert!(!passed([10.0, 1.5, 0.0]), "not above the lift");
    }

    #[test]
    fn sets_are_unique_and_capped() {
        let mut s = ContextSet::default();
        for id in 0..12 {
            s.add(3, id, 25);
            s.add(3, id, 25);
        }
        assert_eq!(s.groups[3].len(), GROUP_CAPACITY);
        assert!(s.minus(&s).is_empty());
    }
}
