//! The air collector's ground gaps (82DA89A0): docs/hails-additions/31-retail-menus.md#career-stats-2026-10-25-user-asks-334

/// Surface bits 0..6 of grass.
const GRASS: u32 = 10;
/// Surface bits 7..11 of stairs.
const STAIRS: u32 = 0x400;

pub fn is_grass(surface: Option<u32>) -> bool {
    surface.is_some_and(|s| s & 0x7F == GRASS)
}

pub fn is_stairs(surface: Option<u32>) -> bool {
    surface.is_some_and(|s| s & 0xF80 == STAIRS)
}

/// One gap tracker (82DA7B50): the horizontal distance flown while a condition holds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gap {
    start: Option<[f32; 3]>,
    closed: f32,
}

impl Gap {
    /// `keep` false drops the open span when it ends here.
    pub fn update(&mut self, on: bool, at: [f32; 3], keep: bool) {
        if on {
            self.start.get_or_insert(at);
        } else if let Some(s) = self.start.take().filter(|_| keep) {
            self.closed += ((at[0] - s[0]).powi(2) + (at[2] - s[2]).powi(2)).sqrt();
        }
    }

    pub fn total(&self) -> f32 {
        self.closed
    }
}

/// An air's grass and stair gaps.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AirGaps {
    from_grass: bool,
    pub grass: Gap,
    pub stairs: Gap,
}

impl AirGaps {
    pub fn start(surface: Option<u32>) -> Self {
        Self { from_grass: is_grass(surface), ..Default::default() }
    }

    pub fn update(&mut self, surface: Option<u32>, at: [f32; 3]) {
        self.grass.update(is_grass(surface) && !self.from_grass, at, true);
        self.stairs.update(is_stairs(surface), at, true);
    }

    /// 82DA8550: a landing on grass is no gap over it.
    pub fn land(&mut self, surface: Option<u32>, at: [f32; 3]) {
        self.grass.update(false, at, !is_grass(surface));
        self.stairs.update(false, at, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fly(from: u32, path: &[(u32, f32)], landing: u32) -> [f32; 2] {
        let mut gaps = AirGaps::start(Some(from));
        for &(surface, z) in path {
            gaps.update(Some(surface), [0., 5., z]);
        }
        gaps.land(Some(landing), [0., 0., path.last().unwrap().1 + 1.]);
        [gaps.grass.total(), gaps.stairs.total()]
    }

    #[test]
    fn a_gap_counts_from_its_first_to_its_last_sample() {
        assert_eq!(fly(3, &[(3, 0.), (10, 1.), (10, 2.), (3, 4.)], 3), [3., 0.]);
        assert_eq!(fly(3, &[(0x403, 1.), (0x403, 3.)], 3), [0., 3.], "still open: the landing closes it");
    }

    #[test]
    fn grass_needs_a_takeoff_and_a_landing_beside_it() {
        assert_eq!(fly(10, &[(10, 0.), (10, 2.)], 3), [0., 0.]);
        assert_eq!(fly(3, &[(10, 0.), (10, 2.)], 10), [0., 0.]);
        assert_eq!(fly(3, &[(10, 0.), (3, 2.), (10, 5.)], 10), [2., 0.]);
        assert_eq!(fly(0x403, &[(0x403, 0.), (0x403, 2.)], 0x403), [0., 3.]);
    }
}
