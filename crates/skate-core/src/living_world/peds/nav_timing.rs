//! Opt-in cost split of [`super::wander::Wander::step_avoiding`] (off unless the engine turns it on; doc 49 "Fixed
//! step split").
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

pub const NAMES: [&str; 14] = ["locate", "plan", "corners", "neighbours", "obstacles", "crosswalk", "plan.repath", "plan.arrive", "plan.detour", "arrive.choose", "arrive.path", "arrive.fail", "arrive.route", "path.nearest"];
pub const LOCATE: usize = 0;
pub const PLAN: usize = 1;
pub const CORNERS: usize = 2;
pub const NEIGHBOURS: usize = 3;
pub const OBSTACLES: usize = 4;
pub const CROSSWALK: usize = 5;
pub const REPATH: usize = 6;
pub const ARRIVE: usize = 7;
pub const DETOUR: usize = 8;
pub const CHOOSE: usize = 9;
pub const PATH: usize = 10;
pub const FAIL: usize = 11;
pub const ROUTE: usize = 12;
pub const NEAREST: usize = 13;

/// Counts of each part (calls), for the plan parts.
static CALLS: [AtomicU64; NAMES.len()] = [const { AtomicU64::new(0) }; NAMES.len()];

static ENABLED: AtomicBool = AtomicBool::new(false);
static NS: [AtomicU64; NAMES.len()] = [const { AtomicU64::new(0) }; NAMES.len()];

pub fn enable(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

/// Adds the time until it is dropped to part `index` (nothing when off).
pub struct Part(usize, Option<Instant>);

pub fn part(index: usize) -> Part {
    Part(index, ENABLED.load(Ordering::Relaxed).then(Instant::now))
}

impl Drop for Part {
    fn drop(&mut self) {
        if let Some(t) = self.1 {
            NS[self.0].fetch_add(t.elapsed().as_nanos() as u64, Ordering::Relaxed);
            CALLS[self.0].fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// The sums in nanoseconds since the last call, reset to zero.
pub fn take() -> [u64; NAMES.len()] {
    std::array::from_fn(|i| NS[i].swap(0, Ordering::Relaxed))
}

/// The call counts since the last call, reset to zero.
pub fn take_calls() -> [u64; NAMES.len()] {
    std::array::from_fn(|i| CALLS[i].swap(0, Ordering::Relaxed))
}
