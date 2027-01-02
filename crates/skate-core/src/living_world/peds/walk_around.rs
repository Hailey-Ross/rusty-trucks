//! How a walking ped of the first Skate goes around the people in its way: it looks along seven headings and takes the
//! open one nearest to where it wants to go (`8255eff0`, `8255e898`, `82559a28`).
//! Rules and sources: docs/hails-additions/65-other-skate-games.md#walking-around-each-other

use std::collections::VecDeque;

use super::super::Vec3;

pub const HEADINGS: usize = 7;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AroundRules {
    /// Off: a ped walks straight on.
    pub enabled: bool,
    /// The headings from the ped's own, degrees, in the order they are tried.
    pub angles: [f32; HEADINGS],
    /// How far it looks, m.
    pub range: f32,
    /// A heading is open when it is clear for the way walked in this many seconds.
    pub look_ahead: f32,
    /// The size of another person, m; the second one counts when the first is not met.
    pub radii: [f32; 2],
    /// Headings nearer than this are tried first, degrees.
    pub near: f32,
    /// A goal farther behind than this needs half the clear way, degrees.
    pub behind: f32,
    /// At this speed or slower it walks straight on, m/s.
    pub min_speed: f32,
    /// It stands while no heading is clear for more than this, m (`82559bc0`).
    pub stop: f32,
    /// The heading is the mean of this many seconds (20 updates at 30 per second).
    pub smooth: f32,
}

impl AroundRules {
    pub const FIRST: Self = Self {
        enabled: true,
        angles: [0.0, -11.0, -55.0, -125.0, 11.0, 55.0, 125.0],
        range: 20.0,
        look_ahead: 1.0,
        radii: [1.0, 0.5],
        near: 60.0,
        behind: 160.0,
        min_speed: 1.4,
        stop: 2.7,
        smooth: 20.0 / 30.0,
    };
}

impl Default for AroundRules {
    fn default() -> Self {
        Self::FIRST
    }
}

/// What the ped does now. Directions are `[x, z]`, length 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    Walk([f32; 2]),
    /// Boxed in.
    Stand,
}

/// The headings a ped took lately.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WalkAround {
    recent: VecDeque<[f32; 2]>,
}

fn turned(d: [f32; 2], degrees: f32) -> [f32; 2] {
    let (s, c) = degrees.to_radians().sin_cos();
    [d[0] * c + d[1] * s, d[1] * c - d[0] * s]
}

fn dot(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

fn unit(d: [f32; 2]) -> Option<[f32; 2]> {
    let l = d[0].hypot(d[1]);
    (l > 1e-4).then(|| [d[0] / l, d[1] / l])
}

/// The way along `d` to the line `a` - `b`.
fn to_line(at: Vec3, d: [f32; 2], [a, b]: [Vec3; 2]) -> Option<f32> {
    let (e, q) = ([b[0] - a[0], b[2] - a[2]], [a[0] - at[0], a[2] - at[2]]);
    let den = d[0] * e[1] - d[1] * e[0];
    if den.abs() < 1e-6 {
        return None;
    }
    let (t, u) = ((q[0] * e[1] - q[1] * e[0]) / den, (q[0] * d[1] - q[1] * d[0]) / den);
    (t >= 0.0 && (0.0..=1.0).contains(&u)).then_some(t)
}

/// The way along `d` to a person. Someone it already stands in is not in the way.
fn to_person(at: Vec3, d: [f32; 2], person: Vec3, radii: [f32; 2]) -> Option<f32> {
    let q = [person[0] - at[0], person[2] - at[2]];
    let p = dot(q, d);
    radii.iter().find_map(|r| {
        let under = p * p + r * r - dot(q, q);
        let t = p - under.max(0.0).sqrt();
        (under >= 0.0 && t >= 0.0).then_some(t)
    })
}

/// How far each heading from `facing` is clear.
pub fn clearances(rules: &AroundRules, at: Vec3, facing: [f32; 2], people: &[Vec3], lines: &[[Vec3; 2]]) -> [f32; HEADINGS] {
    rules.angles.map(|angle| {
        let d = turned(facing, angle);
        let lines = lines.iter().filter_map(|l| to_line(at, d, *l));
        let people = people.iter().filter_map(|p| to_person(at, d, *p, rules.radii));
        lines.chain(people).fold(rules.range, f32::min)
    })
}

/// The clear way toward `angle`, read between the two headings beside it.
fn between(rules: &AroundRules, clear: &[f32; HEADINGS], angle: f32) -> f32 {
    let gap = |from: f32, to: f32| (to - from).rem_euclid(360.0);
    let side = |f: &dyn Fn(usize) -> f32| (0..HEADINGS).map(|i| (f(i), i)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((0.0, 0));
    let (below, i) = side(&|i| gap(rules.angles[i], angle));
    let (above, j) = side(&|j| gap(angle, rules.angles[j]));
    if below + above > 1e-3 { clear[i] + (clear[j] - clear[i]) * below / (below + above) } else { clear[i] }
}

/// The heading to take toward `wanted`; `None` = the wanted way itself is open.
pub fn choose(rules: &AroundRules, facing: [f32; 2], wanted: [f32; 2], clear: &[f32; HEADINGS], speed: f32) -> Option<usize> {
    let ahead = speed * rules.look_ahead;
    let angle = (facing[1] * wanted[0] - facing[0] * wanted[1]).atan2(dot(facing, wanted)).to_degrees();
    if angle.abs() <= 1.0 && clear[0] > ahead {
        return None;
    }
    let need = if angle.abs() > rules.behind { ahead * 0.5 } else { ahead };
    if between(rules, clear, angle) > need {
        return None;
    }
    let (mut best, mut score) = (0, 0.0);
    for (i, a) in rules.angles.iter().enumerate() {
        let s = dot(turned(facing, *a), wanted);
        if s > score {
            (best, score) = (i, s);
        }
    }
    if clear[best] > ahead {
        return Some(best);
    }
    let open = |near: bool| (0..HEADINGS).find(|&i| (rules.angles[i].abs() < rules.near) == near && clear[i] > ahead);
    Some(open(true).or_else(|| open(false)).unwrap_or(0))
}

impl WalkAround {
    pub fn reset(&mut self) {
        self.recent.clear();
    }

    /// One update of `dt` seconds: the ped at `at` faces `heading` (radians) and wants to walk to `goal`.
    #[allow(clippy::too_many_arguments)]
    pub fn step(&mut self, rules: &AroundRules, at: Vec3, heading: f32, speed: f32, goal: Vec3, people: &[Vec3], lines: &[[Vec3; 2]], dt: f32) -> Way {
        let facing = [heading.sin(), heading.cos()];
        let wanted = unit([goal[0] - at[0], goal[2] - at[2]]).unwrap_or(facing);
        let clear = clearances(rules, at, facing, people, lines);
        if clear.iter().fold(0.0f32, |a, b| a.max(*b)) <= rules.stop {
            return Way::Stand;
        }
        let pick = if speed <= rules.min_speed { None } else { choose(rules, facing, wanted, &clear, speed) };
        let now = pick.map_or(wanted, |i| turned(facing, rules.angles[i]));
        let keep = ((rules.smooth / dt.max(1e-3)).round() as usize).clamp(1, 240);
        self.recent.push_front(now);
        self.recent.truncate(keep);
        let sum = self.recent.iter().fold([0.0; 2], |s, d| [s[0] + d[0], s[1] + d[1]]);
        Way::Walk(unit(sum).unwrap_or(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: AroundRules = AroundRules::FIRST;
    const NORTH: [f32; 2] = [0.0, 1.0];

    #[test]
    fn an_open_way_is_walked_straight() {
        let clear = clearances(&R, [0.0; 3], NORTH, &[], &[]);
        assert_eq!(clear, [20.0; 7]);
        assert_eq!(choose(&R, NORTH, NORTH, &clear, 1.5), None);
        // Someone far off or behind changes nothing.
        let clear = clearances(&R, [0.0; 3], NORTH, &[[0.0, 0.0, 6.0], [0.0, 0.0, -2.0]], &[]);
        assert!((clear[0] - 5.0).abs() < 1e-4);
        assert_eq!(choose(&R, NORTH, NORTH, &clear, 1.5), None);
    }

    #[test]
    fn someone_in_front_is_passed_on_the_open_side() {
        let person = [[0.0, 0.0, 2.2]];
        let clear = clearances(&R, [0.0; 3], NORTH, &person, &[]);
        assert!((clear[0] - 1.2).abs() < 1e-4);
        assert_eq!(choose(&R, NORTH, NORTH, &clear, 1.5), Some(2), "the first open heading within 60 degrees");
        // A curb on that side: the other one.
        let side = turned(NORTH, R.angles[2])[0].signum();
        let curb = [[[side, 0.0, -50.0], [side, 0.0, 50.0]]];
        let clear = clearances(&R, [0.0; 3], NORTH, &person, &curb);
        assert!((clear[2] - 1.0 / 55f32.to_radians().sin()).abs() < 1e-3);
        assert_eq!(choose(&R, NORTH, NORTH, &clear, 1.5), Some(5));
    }

    #[test]
    fn a_person_it_stands_in_blocks_only_the_core() {
        assert_eq!(to_person([0.0; 3], NORTH, [0.0, 0.0, 0.8], R.radii).map(|t| (t * 10.0).round()), Some(3.0));
        assert_eq!(to_person([0.0; 3], NORTH, [0.0, 0.0, 0.3], R.radii), None);
    }

    #[test]
    fn a_ped_boxed_in_stands() {
        let ring: Vec<Vec3> = (0..24).map(|i| (i as f32 * 15.0).to_radians()).map(|a| [a.sin() * 2.5, 0.0, a.cos() * 2.5]).collect();
        let mut w = WalkAround::default();
        assert_eq!(w.step(&R, [0.0; 3], 0.0, 1.5, [0.0, 0.0, 20.0], &ring, &[], 1.0 / 60.0), Way::Stand);
    }

    #[test]
    fn two_peds_pass_each_other() {
        let mut at = [[0.0f32, 0.0, 0.0], [0.1, 0.0, 16.0]];
        let goals = [[0.0, 0.0, 16.0], [0.0, 0.0, 0.0]];
        let mut heading = [0.0f32, std::f32::consts::PI];
        let mut walkers = [WalkAround::default(), WalkAround::default()];
        let (dt, mut nearest) = (1.0 / 60.0, f32::MAX);
        for _ in 0..1000 {
            for i in 0..2 {
                if let Way::Walk(d) = walkers[i].step(&R, at[i], heading[i], 1.5, goals[i], &[at[1 - i]], &[], dt) {
                    use std::f32::consts::{PI, TAU};
                    let error = (d[0].atan2(d[1]) - heading[i] + PI).rem_euclid(TAU) - PI;
                    heading[i] += error.clamp(-PI * dt, PI * dt);
                    at[i][0] += heading[i].sin() * 1.5 * dt;
                    at[i][2] += heading[i].cos() * 1.5 * dt;
                }
            }
            nearest = nearest.min((at[0][0] - at[1][0]).hypot(at[0][2] - at[1][2]));
        }
        assert!(nearest > 0.6, "they came within {nearest} m");
        assert!(at[0][2] > 10.0 && at[1][2] < 6.0, "both got past: {at:?}");
    }
}
