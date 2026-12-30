//! A world script's spline follower (Spline.Start / AddDistanceEvent; research b1196, doc 42 "World scripts"): moves
//! along the exported cubic segments at a speed in meters per second, t 0..1 inside each segment, and reports the
//! distance (percent of the spline, an equal share per segment) and the distance events it crosses.

use super::world_bindings::SEGMENT_FLOATS;

/// The fixed step time of StepFollower (820849C8): not the frame time.
pub const STEP_SECONDS: f32 = 1.0 / 60.0;
/// The first t step of a new run (82063A48 / 822F8FF8).
pub const FIRST_T_STEP: f32 = 0.001;
/// Start's speed is km/h (822F88AC = 1 / 3.6).
pub const KMH_TO_MPS: f32 = 1.0 / 3.6;
/// AddDistanceEvent clamps 100 and above to this (822F94C8).
pub const EVENT_DISTANCE_MAX: f32 = 99.999;
/// The forward is only replaced while |dot(up, forward)| stays below this (820ED800).
pub const VERTICAL_LIMIT: f32 = 0.999;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum EndMode {
    #[default]
    StopAtEnd,
    Looping,
    Oscillate,
}

impl EndMode {
    /// Spline.eStartType: 0 StopAtEnd, 1 Looping, 2 Oscillate; anything else stops at the end (82D01CD0).
    pub fn from_start_type(v: i64) -> EndMode {
        match v {
            1 => EndMode::Looping,
            2 => EndMode::Oscillate,
            _ => EndMode::StopAtEnd,
        }
    }
}

fn eval(s: &[f32; SEGMENT_FLOATS], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| ((s[i] * t + s[4 + i]) * t + s[8 + i]) * t + s[12 + i])
}

fn tangent(s: &[f32; SEGMENT_FLOATS], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| (3.0 * s[i] * t + 2.0 * s[4 + i]) * t + s[8 + i])
}

fn length(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Follower {
    pub index: usize,
    pub t: f32,
    t_step: f32,
    pub speed: f32,
    pub distance: f32,
    pub distance_last: f32,
    pub forward: bool,
    pub mode: EndMode,
    pub moving: bool,
    /// The ped fell behind (UpdateFollowers: more than 2.5 m): the point waits.
    pub hold: bool,
    pub reached_end: bool,
    pub position: [f32; 3],
    pub direction: [f32; 3],
}

impl Follower {
    /// Attach (82D01BA0): forward starts at index 0, t 0, distance 0; backward at the last index, t 1, distance 100.
    pub fn attach(segments: &[[f32; SEGMENT_FLOATS]], forward: bool) -> Follower {
        let index = if forward { 0 } else { segments.len().saturating_sub(1) };
        let t = if forward { 0.0 } else { 1.0 };
        let mut f = Follower {
            index,
            t,
            t_step: if forward { FIRST_T_STEP } else { -FIRST_T_STEP },
            speed: 0.0,
            distance: if forward { 0.0 } else { 100.0 },
            distance_last: 0.0,
            forward,
            mode: EndMode::StopAtEnd,
            moving: false,
            hold: false,
            reached_end: false,
            position: [0.0; 3],
            direction: [1.0, 0.0, 0.0],
        };
        f.distance_last = f.distance;
        f.place(segments);
        f
    }

    /// Spline.Start (82D01CD0): reset to the attach point, speed in km/h, moving.
    pub fn start(&mut self, segments: &[[f32; SEGMENT_FLOATS]], kmh: f32, mode: EndMode) {
        *self = Follower::attach(segments, self.forward);
        self.speed = kmh.abs() * KMH_TO_MPS;
        self.mode = mode;
        self.moving = true;
    }

    fn place(&mut self, segments: &[[f32; SEGMENT_FLOATS]]) {
        let Some(s) = segments.get(self.index) else { return };
        self.position = eval(s, self.t);
        let d = tangent(s, self.t);
        let len = length(d);
        if len > 0.0 {
            let mut d = d.map(|x| x / len);
            if !self.forward {
                d = d.map(|x| -x);
            }
            if d[1].abs() < VERTICAL_LIMIT {
                self.direction = d;
            }
        }
    }

    fn percent(&self, n: usize) -> f32 {
        let n = n.max(1) as f32;
        if self.forward {
            100.0 * (self.index as f32 + self.t) / n
        } else {
            100.0 * ((n - self.index as f32 - 1.0) + (1.0 - self.t)) / n
        }
    }

    /// One secant step from the segment boundary `t0`: the meters left after the old position's distance to it
    /// (b1204, 82D01588). The zero-length guard is ours.
    fn correct(&mut self, s: &[f32; SEGMENT_FLOATS], t0: f32, meters: f32) -> f32 {
        let a = eval(s, t0);
        let p = self.position;
        let used = length([p[0] - a[0], p[1] - a[1], p[2] - a[2]]);
        let b = eval(s, t0 + self.t_step);
        let probe = length([b[0] - a[0], b[1] - a[1], b[2] - a[2]]);
        if probe <= 0.0 {
            return t0;
        }
        let t = t0 + self.t_step * (meters - used) / probe;
        self.t_step = t - t0;
        t
    }

    /// StepFollower (82D01588, research b1204): one fixed step of speed x 1/60 s meters along the curve, a secant
    /// from the stored position; past a segment end (and after an Oscillate turn) t restarts at the boundary and one
    /// more secant step spends the rest. Held or stopped, it returns before the distance window moves. The
    /// distance's floor(x + 0.5) roundings act on whole numbers only, so they are left out.
    pub fn step(&mut self, segments: &[[f32; SEGMENT_FLOATS]]) {
        self.reached_end = false;
        if !self.moving || self.hold || segments.is_empty() {
            return;
        }
        self.distance_last = self.distance;
        let n = segments.len();
        let meters = self.speed * STEP_SECONDS;
        let s = &segments[self.index];
        let here = self.position;
        let ahead = eval(s, self.t + self.t_step);
        let chord = length([ahead[0] - here[0], ahead[1] - here[1], ahead[2] - here[2]]);
        let mut t = if chord > 0.0 { self.t + self.t_step * meters / chord } else { self.t + self.t_step };
        if chord > 0.0 && t != self.t {
            self.t_step = t - self.t;
        }
        let mut wrapped = false;
        let past_end = if self.t_step >= 0.0 { t > 1.0 } else { t < 0.0 };
        if past_end {
            let going_up = self.t_step >= 0.0;
            let last = if going_up { self.index + 1 >= n } else { self.index == 0 };
            if !last {
                self.index = if going_up { self.index + 1 } else { self.index - 1 };
                let t0 = if going_up { 0.0 } else { 1.0 };
                t = self.correct(&segments[self.index], t0, meters);
            } else {
                self.reached_end = true;
                match self.mode {
                    EndMode::Looping => {
                        self.index = if going_up { 0 } else { n - 1 };
                        t = if going_up { 0.0 } else { 1.0 };
                        wrapped = true;
                    }
                    EndMode::Oscillate => {
                        let t0 = if going_up { 1.0 } else { 0.0 };
                        self.forward = !self.forward;
                        self.t_step = -self.t_step;
                        t = self.correct(&segments[self.index], t0, meters);
                    }
                    EndMode::StopAtEnd => {
                        t = if going_up { 1.0 } else { 0.0 };
                        self.moving = false;
                    }
                }
            }
        }
        self.t = t;
        self.place(segments);
        self.distance = if wrapped { 100.0 } else { self.percent(n) };
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DistanceEvent {
    pub id: u32,
    /// The attach record it watches.
    pub handle: u64,
    pub distance: f32,
    pub remove_after_fire: bool,
    fired: bool,
}

/// AddDistanceEvent / PostDistanceEvent (828A7A68, 828A6FF8): ids from one counter per manager.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DistanceEvents {
    pub entries: Vec<DistanceEvent>,
    pub next_id: u32,
}

impl DistanceEvents {
    pub fn add(&mut self, distance: f32, remove_after_fire: bool) -> u32 {
        self.add_for(0, distance, remove_after_fire, true)
    }

    /// The id counter advances even when the attach record has no follower; the entry is only kept with one.
    pub fn add_for(&mut self, handle: u64, distance: f32, remove_after_fire: bool, has_follower: bool) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        let distance = distance.abs();
        let distance = if distance >= 100.0 { EVENT_DISTANCE_MAX } else { distance };
        if has_follower {
            self.entries.push(DistanceEvent { id, handle, distance, remove_after_fire, fired: false });
        }
        id
    }

    /// The events the move from `last` to `now` crossed (wrap-around included; backward runs swap the ends). An entry
    /// fires once until the distance leaves its window.
    pub fn crossed(&mut self, last: f32, now: f32, forward: bool) -> Vec<u32> {
        self.crossed_for(0, last, now, forward)
    }

    pub fn crossed_for(&mut self, handle: u64, last: f32, now: f32, forward: bool) -> Vec<u32> {
        let (a, b) = if forward { (last, now) } else { (now, last) };
        let mut out = Vec::new();
        for e in self.entries.iter_mut().filter(|e| e.handle == handle) {
            let inside = if a <= b { a <= e.distance && e.distance <= b } else { e.distance <= b || e.distance >= a };
            if inside && !e.fired {
                e.fired = true;
                out.push(e.id);
            } else if !inside {
                e.fired = false;
            }
        }
        self.entries.retain(|e| !(e.fired && e.remove_after_fire));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(from: [f32; 3], to: [f32; 3]) -> [f32; SEGMENT_FLOATS] {
        let mut s = [0.0; SEGMENT_FLOATS];
        for i in 0..3 {
            s[8 + i] = to[i] - from[i];
            s[12 + i] = from[i];
        }
        s
    }

    fn road() -> Vec<[f32; SEGMENT_FLOATS]> {
        vec![line([0.0; 3], [10.0, 0.0, 0.0]), line([10.0, 0.0, 0.0], [20.0, 0.0, 0.0])]
    }

    #[test]
    fn start_moves_meters_along_the_curve_at_km_h() {
        let segs = road();
        let mut f = Follower::attach(&segs, true);
        f.start(&segs, 36.0, EndMode::StopAtEnd);
        assert!((f.speed - 10.0).abs() < 1e-5, "36 km/h = 10 m/s");
        f.step(&segs);
        f.step(&segs);
        assert!((f.position[0] - 2.0 * 10.0 / 60.0).abs() < 1e-3, "{:?}", f.position);
        assert!((f.distance - 100.0 * f.position[0] / 20.0).abs() < 1e-2, "equal share per segment");
        for _ in 0..200 {
            f.step(&segs);
        }
        assert_eq!((f.index, f.t, f.moving), (1, 1.0, false), "StopAtEnd parks on the end point");
        assert!((f.position[0] - 20.0).abs() < 1e-4);
    }

    #[test]
    fn a_step_over_a_segment_end_spends_its_rest_on_the_next_segment_and_held_steps_keep_the_window() {
        let segs = road();
        let mut f = Follower::attach(&segs, true);
        f.start(&segs, 36.0, EndMode::StopAtEnd);
        let mut before = f.position;
        let mut crossed = false;
        for _ in 0..80 {
            before = f.position;
            f.step(&segs);
            if f.index == 1 {
                crossed = true;
                break;
            }
        }
        assert!(crossed);
        let moved = f.position[0] - before[0];
        assert!((moved - 10.0 / 60.0).abs() < 1e-3, "one step of meters across the boundary: {moved}");
        assert!((f.t - (f.position[0] - 10.0) / 10.0).abs() < 1e-4, "t restarts at 0 on the new segment");
        let window = (f.distance_last, f.distance);
        f.hold = true;
        f.step(&segs);
        assert_eq!((f.distance_last, f.distance), window, "held: the distance window stays");
    }

    #[test]
    fn looping_wraps_and_oscillate_turns_around() {
        let segs = road();
        let mut f = Follower::attach(&segs, true);
        f.start(&segs, 360.0, EndMode::Looping);
        let mut wrapped = false;
        for _ in 0..30 {
            f.step(&segs);
            wrapped |= f.reached_end && f.distance == 100.0 && f.index == 0;
        }
        assert!(wrapped && f.moving);
        let mut f = Follower::attach(&segs, true);
        f.start(&segs, 360.0, EndMode::Oscillate);
        let mut turned = false;
        for _ in 0..30 {
            f.step(&segs);
            if f.reached_end && !f.forward {
                turned = true;
                break;
            }
        }
        assert!(turned && f.moving);
        assert_eq!(f.direction, [-1.0, 0.0, 0.0], "facing back along the spline");
    }

    #[test]
    fn distance_events_fire_on_crossing_and_once_per_pass() {
        let mut ev = DistanceEvents::default();
        let a = ev.add(50.0, true);
        let b = ev.add(150.0, false);
        let c = ev.add(-10.0, false);
        assert_eq!((a, b, c), (0, 1, 2));
        assert_eq!(ev.entries[1].distance, EVENT_DISTANCE_MAX);
        assert_eq!(ev.crossed(0.0, 9.0, true), Vec::<u32>::new());
        assert_eq!(ev.crossed(9.0, 11.0, true), vec![2]);
        assert_eq!(ev.crossed(11.0, 60.0, true), vec![0]);
        assert_eq!(ev.entries.len(), 2, "removeAfterFire drops the entry");
        assert_eq!(ev.crossed(95.0, 100.0, true), vec![1]);
        assert_eq!(ev.crossed(100.0, 5.0, true), Vec::<u32>::new(), "the wrapped window (>= 100 or <= 5) misses 99.999");
        assert_eq!(ev.crossed(5.0, 12.0, true), vec![2]);
    }
}
