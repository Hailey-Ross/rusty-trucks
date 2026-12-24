//! The skater's scoring context sets and the air collector behind ObjectiveContextual (research b1100).

use super::objectives::{Contextual, ACHIEVEMENT_AIR_OFF, ACHIEVEMENT_AIR_ONTO, ACHIEVEMENT_AIR_OVER};

/// Context groups: 0 peds, 1 vehicles, 2 skaters, 3 world objects, 4 other.
pub const GROUPS: usize = 5;
/// Pairs per group sub-list (the 68-byte sub-list holds 8 {id, entity}; 82DA14A0).
pub const GROUP_CAPACITY: usize = 8;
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
    /// How far below A the ground probe for B looks, m. NOT RETAIL: retail's probe length is not read.
    pub probe: f32,
}

impl Default for Tuning {
    fn default() -> Self {
        Self { segment: -10.0, margin: 0.001, probe: 500.0 }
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
    pub last: AirRecords,
}

impl AirCollector {
    /// One physics tick with this tick's set and whether the skater is in the air.
    pub fn step(&mut self, current: &ContextSet, in_air: bool) {
        match (self.in_air, in_air) {
            (false, true) => {
                self.takeoff = current.clone();
                self.union = current.clone();
            }
            (true, true) => self.union.union(current),
            (true, false) => self.commit(current),
            (false, false) => {}
        }
        self.in_air = in_air;
    }

    fn commit(&mut self, landing: &ContextSet) {
        let off = self.takeoff.minus(landing);
        let onto = landing.minus(&self.takeoff);
        let over = self.union.minus(&self.takeoff).minus(landing);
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
        assert_eq!(c.last.serial, 1);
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
