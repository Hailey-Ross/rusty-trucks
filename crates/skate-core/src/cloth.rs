//! Retail ROPA cloth step (doc 54, research b1208..b1213): Verlet integration with gravity and wind, then distance
//! links, then driver links toward the skinned garment. Engine-independent: positions in model space, meters.

pub type Vec3 = [f32; 3];

/// The solver values retail sets every frame (82817930); defaults are the disc's, every field mod-overridable.
#[derive(Clone, Debug, PartialEq)]
pub struct ClothParams {
    /// Gravity along y (retail: -(+0x9C) = -2.0; the file's gforce is unused).
    pub gravity: f32,
    /// How far a pair may compress below its rest length (+0xA4).
    pub slack: f32,
    /// Constraint passes per step (+0xB0).
    pub iterations: u32,
    /// Driver leash: the y axis (+0xA8) and the target's direction (+0xAC) are squashed by these.
    pub squash_y: f32,
    pub squash_n: f32,
    /// How much of the constrained position a driver keeps against its target ((+0x1B8) * (+0x1B4)).
    pub driver_keep: f32,
    /// Frames in the dt average (the ring at +0x00..+0x74).
    pub dt_frames: usize,
    /// Wind: phase rates C, amplitudes D, frequencies E (+0xC0 / +0xD0 / +0xE0) and the per-axis switches (+0xF0..F2).
    pub wind_phase: Vec3,
    pub wind_amplitude: Vec3,
    pub wind_frequency: Vec3,
    pub wind_axes: [bool; 3],
}

impl Default for ClothParams {
    fn default() -> Self {
        Self {
            gravity: -2.0,
            slack: 0.057,
            iterations: 1,
            squash_y: 0.375,
            squash_n: 1.5,
            driver_keep: 1.0,
            dt_frames: 30,
            wind_phase: [0.0; 3],
            wind_amplitude: [0.0; 3],
            wind_frequency: [0.0; 3],
            wind_axes: [false; 3],
        }
    }
}

/// A distance link (the file's kind 0): keeps `a` and `b` between `min - slack` and `max` apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pair {
    pub a: u32,
    pub b: u32,
    pub min: f32,
    pub max: f32,
}

/// A driver link (the file's kind 1): leashes a particle to its skinned target within `max` (or `min` when max is 0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Driver {
    pub particle: u32,
    pub min: f32,
    pub max: f32,
}

/// Where the skinned garment puts a particle this frame: position and direction (retail's two vec4 per target).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub pos: Vec3,
    pub dir: Vec3,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cloth {
    pub pos: Vec<Vec3>,
    prev: Vec<Vec3>,
    pub inverse_mass: Vec<f32>,
    /// Pinned particles (retail: w = -1.0) never move on their own.
    pub pinned: Vec<bool>,
    /// Particles without a render vertex are not integrated (retail: the bit array at +0x1A8).
    pub has_vertex: Vec<bool>,
    pub pairs: Vec<Pair>,
    pub drivers: Vec<Driver>,
    ring: Vec<f32>,
    ring_at: usize,
    prev_dt: Option<f32>,
    /// The wind clock (retail: a global, +dt each frame, wrapped by -3.14 above 3.3).
    pub clock: f32,
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: Vec3, s: f32) -> Vec3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

const MIN_LENGTH: f32 = 1e-5;

impl Cloth {
    /// A cloth at rest. Every vector has one entry per particle.
    pub fn new(rest: Vec<Vec3>, inverse_mass: Vec<f32>, pinned: Vec<bool>, has_vertex: Vec<bool>, pairs: Vec<Pair>, drivers: Vec<Driver>) -> Self {
        Self { prev: rest.clone(), pos: rest, inverse_mass, pinned, has_vertex, pairs, drivers, ring: Vec::new(), ring_at: 0, prev_dt: None, clock: 0.0 }
    }

    /// The frame's dt as retail averages it. NOT RETAIL YET: the ring's starting content is not read; ours starts it
    /// full of the first dt.
    fn average_dt(&mut self, dt: f32, frames: usize) -> f32 {
        let frames = frames.max(1);
        if self.ring.len() != frames {
            self.ring = vec![dt; frames];
            self.ring_at = 0;
        }
        self.ring[self.ring_at] = dt;
        self.ring_at = (self.ring_at + 1) % frames;
        self.ring.iter().sum::<f32>() / frames as f32
    }

    fn integrate(&mut self, p: &ClothParams, dt: f32, prev_dt: f32) {
        let ratio = if prev_dt > 0.0 { dt / prev_dt } else { 1.0 };
        let c = scale(p.wind_phase, self.clock);
        for i in 0..self.pos.len() {
            if self.pinned[i] || !self.has_vertex[i] {
                continue;
            }
            let (now, before) = (self.pos[i], self.prev[i]);
            let n = add(add(now, scale(sub(now, before), ratio)), [0.0, p.gravity * dt * dt, 0.0]);
            let (d, e, on) = (p.wind_amplitude, p.wind_frequency, p.wind_axes);
            let gust = |k: usize, angle: f32| if on[k] { d[k] * angle.sin() } else { 0.0 };
            self.prev[i] = now;
            self.pos[i] = [
                n[0] + gust(0, e[2] * n[2] + c[2]),
                n[1] + gust(1, e[0] * n[0] + c[0]),
                n[2] + gust(2, e[1] * (n[1] - 1.0) + c[1]),
            ];
        }
    }

    fn solve_pairs(&mut self, slack: f32) {
        for k in 0..self.pairs.len() {
            let Pair { a, b, min, max } = self.pairs[k];
            let (a, b) = (a as usize, b as usize);
            let d = sub(self.pos[a], self.pos[b]);
            let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            if len <= MIN_LENGTH {
                continue;
            }
            let bound = if len < min - slack { min - slack } else if len > max { max } else { continue };
            let (wa, wb) = (
                if self.pinned[a] { 0.0 } else { self.inverse_mass[a] },
                if self.pinned[b] { 0.0 } else { self.inverse_mass[b] },
            );
            if wa + wb <= 0.0 {
                continue;
            }
            let s = (len - bound) / (len * (wa + wb));
            self.pos[a] = sub(self.pos[a], scale(d, wa * s));
            self.pos[b] = add(self.pos[b], scale(d, wb * s));
        }
    }

    /// Retail 8281B8E8 (research b1213): an ellipsoid leash around the target, a one-sided plane through it, then a
    /// blend from the target. Pinned particles sit on their target.
    fn solve_drivers(&mut self, p: &ClothParams, targets: &[Target]) {
        let (a, b, k) = (p.squash_y, p.squash_n, p.driver_keep);
        for drv in &self.drivers {
            let i = drv.particle as usize;
            let Some(tg) = targets.get(i) else { continue };
            let t = tg.pos;
            let (sgn, l) = if drv.max > 0.0 { (-1.0, drv.max) } else { (1.0, drv.min) };
            let n = scale(tg.dir, sgn);
            let pos = self.pos[i];
            let mut d = sub(t, pos);
            d[1] /= a;
            let dn = dot(n, d);
            let e = add(sub(d, scale(n, dn)), scale(n, dn / b));
            let len2 = dot(e, e);
            let inv = if len2 == 0.0 { 0.0 } else { 1.0 / len2.sqrt() };
            let len = len2 * inv;
            let mut r = pos;
            if len > l {
                let c = scale(e, (len - l) * inv);
                let cn = dot(n, c);
                let mut cp = add(sub(c, scale(n, cn)), scale(n, cn * b));
                cp[1] *= a;
                r = add(pos, cp);
            }
            let h = dot(n, sub(t, r));
            if h > 0.0 {
                r = add(r, scale(n, h));
            }
            let s = if self.pinned[i] { t } else { r };
            self.pos[i] = add(t, scale(sub(s, t), k));
        }
    }

    /// One frame: average dt, integrate, then the distance links and the driver links `iterations` times.
    /// NOT RETAIL YET: the pass order inside an iteration and a pinned particle's previous position (the scalar
    /// path resets it, the vector path does not) are not read.
    pub fn step(&mut self, p: &ClothParams, dt: f32, targets: &[Target]) {
        let dt = self.average_dt(dt, p.dt_frames);
        let prev_dt = self.prev_dt.unwrap_or(dt);
        self.clock += dt;
        if self.clock > 3.3 {
            self.clock -= 3.14;
        }
        self.integrate(p, dt, prev_dt);
        self.prev_dt = Some(dt);
        for _ in 0..p.iterations {
            self.solve_pairs(p.slack);
            self.solve_drivers(p, targets);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two(pinned_top: bool) -> Cloth {
        Cloth::new(vec![[0.0, 1.0, 0.0], [0.0, 0.5, 0.0]], vec![1.0, 1.0], vec![pinned_top, false], vec![true, true],
            vec![Pair { a: 0, b: 1, min: 0.5, max: 0.5 }], vec![])
    }

    #[test]
    fn a_free_particle_falls_with_gravity() {
        let mut c = Cloth::new(vec![[0.0; 3]], vec![1.0], vec![false], vec![true], vec![], vec![]);
        let p = ClothParams::default();
        c.step(&p, 1.0 / 60.0, &[]);
        assert!((c.pos[0][1] - (-2.0 / 3600.0)).abs() < 1e-7);
        c.step(&p, 1.0 / 60.0, &[]);
        assert!((c.pos[0][1] - 3.0 * (-2.0 / 3600.0)).abs() < 1e-6, "Verlet keeps the velocity");
    }

    #[test]
    fn a_pinned_particle_and_one_without_a_vertex_stay() {
        let mut c = Cloth::new(vec![[0.0; 3], [1.0, 0.0, 0.0]], vec![1.0; 2], vec![true, false], vec![true, false], vec![], vec![]);
        c.step(&ClothParams::default(), 1.0 / 60.0, &[]);
        assert_eq!(c.pos, [[0.0; 3], [1.0, 0.0, 0.0]]);
    }

    #[test]
    fn a_pair_may_compress_by_the_slack_but_not_stretch() {
        let mut c = two(true);
        c.pos[1] = [0.0, 0.2, 0.0];
        c.solve_pairs(0.057);
        assert!((c.pos[1][1] - 0.5).abs() < 1e-6, "0.8 apart: pulled back to 0.5");
        let mut c = two(true);
        c.pos[1] = [0.0, 0.53, 0.0];
        c.solve_pairs(0.057);
        assert!((c.pos[1][1] - 0.53).abs() < 1e-6, "0.47 apart is within the slack: left alone");
        let mut c = two(true);
        c.pos[1] = [0.0, 0.6, 0.0];
        c.solve_pairs(0.057);
        assert!((c.pos[1][1] - 0.557).abs() < 1e-5, "0.4 apart: pushed out to 0.443");
    }

    #[test]
    fn a_hanging_pair_settles_under_its_pin() {
        let mut c = two(true);
        let p = ClothParams::default();
        for _ in 0..120 {
            c.step(&p, 1.0 / 60.0, &[]);
        }
        assert_eq!(c.pos[0], [0.0, 1.0, 0.0]);
        let len = (c.pos[0][1] - c.pos[1][1]).abs();
        assert!((len - 0.5).abs() < 1e-3, "{len}");
    }

    fn leashed(pos: Vec3, max: f32, pinned: bool) -> (Cloth, Vec<Target>) {
        let c = Cloth::new(vec![pos], vec![1.0], vec![pinned], vec![true], vec![], vec![Driver { particle: 0, min: 0.0, max }]);
        (c, vec![Target { pos: [0.0; 3], dir: [0.0, 0.0, 1.0] }])
    }

    #[test]
    fn a_driver_pulls_its_particle_onto_the_squashed_leash() {
        let (mut c, t) = leashed([0.3, 0.075, 0.0], 0.1, false);
        c.solve_drivers(&ClothParams::default(), &t);
        let [x, y, z] = c.pos[0];
        assert!((x - 0.0832).abs() < 1e-3 && (y - 0.0208).abs() < 1e-3 && z == 0.0, "{:?}", c.pos[0]);
        assert!(((x * x + (y / 0.375) * (y / 0.375)).sqrt() - 0.1).abs() < 1e-5);
    }

    #[test]
    fn a_driver_keeps_its_particle_behind_the_target_plane() {
        let (mut c, t) = leashed([0.0, 0.0, 0.05], 0.1, false);
        c.solve_drivers(&ClothParams::default(), &t);
        assert!(c.pos[0].iter().all(|v| v.abs() < 1e-6), "{:?}", c.pos[0]);
    }

    #[test]
    fn a_pinned_or_zero_leash_particle_sits_on_its_target() {
        for (max, pinned) in [(0.1, true), (0.0, false)] {
            let (mut c, t) = leashed([0.3, 0.2, -0.1], max, pinned);
            c.solve_drivers(&ClothParams::default(), &t);
            assert!(c.pos[0].iter().all(|v| v.abs() < 1e-5), "{max} {pinned}: {:?}", c.pos[0]);
        }
    }

    #[test]
    fn wind_moves_only_switched_axes() {
        let mut c = Cloth::new(vec![[0.0; 3]], vec![1.0], vec![false], vec![true], vec![], vec![]);
        let p = ClothParams { gravity: 0.0, wind_amplitude: [0.1; 3], wind_phase: [1.0; 3], wind_axes: [true, false, false], ..Default::default() };
        c.step(&p, 1.0 / 60.0, &[]);
        assert!(c.pos[0][0] != 0.0 && c.pos[0][1] == 0.0 && c.pos[0][2] == 0.0);
    }
}
