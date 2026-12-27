//! Sk8::ParticleSystem simulation (attrib class 492A): emitter step, particle update, per-type effect lists.
//! Retail rules and their addresses: docs/hails-additions/51-particles.md. No drawing here.

pub type Vec3 = [f32; 3];
pub type Vec4 = [f32; 4];

/// Effect type ids (`eParticleEffectTypeId`) run 0..=15; 15 (`invalid`) never creates an effect.
pub const TYPE_COUNT: usize = 16;
pub const INVALID_TYPE: u8 = 15;

/// One class 492A row, every field by its readable name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EmitterDef {
    pub id: String,
    pub type_id: u8,
    pub texture: String,
    pub visible_distance: f32,
    pub velocity: Vec3,
    pub velocity_variance: Vec3,
    pub box_base: Vec3,
    pub box_extent: Vec3,
    pub rotation_velocity: Vec3,
    pub rotation_velocity_variance: Vec3,
    pub color_extent: Vec4,
    pub emission_radius: Vec3,
    pub scale: f32,
    pub scale_variance: f32,
    pub scale_growth_rate: f32,
    pub life: f32,
    pub life_variance: f32,
    pub gravity: f32,
    pub emission_rate: f32,
    pub emission_rate_variance: f32,
    pub emission_duration: f32,
    pub drag: f32,
    pub max_particle_count: i16,
    pub fade_in_pct: i16,
    pub fade_out_pct: i16,
    pub unused_152: f32,
}

/// Executable constants, retail values by default (mods may override).
#[derive(Clone, Debug, PartialEq)]
pub struct Constants {
    pub wheel_speed_gate: f32,
    pub wheel_slip_gate: f32,
    pub waypoint_removal_factor: f32,
    pub max_effects_per_type: usize,
    pub percent_scale: f32,
    pub quad_half_size: f32,
    pub fluff_bounds: Vec4,
    /// Wheel surface id for no contact (material 143) and for an id missing from the surface map (8279A2D0).
    pub fallback_surface: u32,
    /// Base color C the spawn adds `t * color_extent` to (8232F900, research b1171).
    pub color_base: Vec4,
    /// The manager's LCG seed: 82FCA3AC (0x12345678) + 42, set by the ParticleManager constructor (b1171).
    pub rng_seed: u32,
}

impl Default for Constants {
    fn default() -> Self {
        Self {
            wheel_speed_gate: 1.0,
            wheel_slip_gate: 0.0,
            waypoint_removal_factor: 1.5,
            max_effects_per_type: 64,
            percent_scale: 0.01,
            quad_half_size: 0.5,
            fluff_bounds: [-360.0, 215.0, -1850.0, -2200.0],
            fallback_surface: 3,
            color_base: [1.0, 1.0, 1.0, 0.0],
            rng_seed: 0x1234_56A2,
        }
    }
}

/// The retail LCG (830C7240): `seed = seed * 69069 + 41`, t from the low 23 bits as a [0, 1) float.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lcg {
    pub seed: u32,
}

impl Lcg {
    pub const fn new(seed: u32) -> Self {
        Self { seed }
    }

    pub fn next_unit(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(69069).wrapping_add(41);
        f32::from_bits((self.seed & 0x7F_FFFF) | 0x3F80_0000) - 1.0
    }

    pub fn range(&mut self, base: f32, extent: f32) -> f32 {
        base + self.next_unit() * extent
    }

    /// 82D99DC0 draws z, then y, then x.
    pub fn range3(&mut self, base: Vec3, extent: Vec3) -> Vec3 {
        let z = self.range(base[2], extent[2]);
        let y = self.range(base[1], extent[1]);
        let x = self.range(base[0], extent[0]);
        [x, y, z]
    }

    pub fn range4(&mut self, base: Vec4, extent: Vec4) -> Vec4 {
        let mut out = [0.0; 4];
        for (lane, value) in out.iter_mut().enumerate() {
            *value = self.range(base[lane], extent[lane]);
        }
        out
    }
}

/// Effect placement: row vectors, `p' = origin + x * rows[0] + y * rows[1] + z * rows[2]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub rows: [Vec3; 3],
    pub origin: Vec3,
}

impl Default for Transform {
    fn default() -> Self {
        Self::at([0.0; 3])
    }
}

impl Transform {
    pub const fn at(origin: Vec3) -> Self {
        Self { rows: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], origin }
    }

    pub fn rotate(&self, v: Vec3) -> Vec3 {
        let mut out = [0.0; 3];
        for (axis, value) in out.iter_mut().enumerate() {
            *value = v[0] * self.rows[0][axis] + v[1] * self.rows[1][axis] + v[2] * self.rows[2][axis];
        }
        out
    }

    pub fn point(&self, v: Vec3) -> Vec3 {
        let r = self.rotate(v);
        [r[0] + self.origin[0], r[1] + self.origin[1], r[2] + self.origin[2]]
    }
}

/// Particle payload (node +16): color, position, velocity, three angles, spin, life, normalized age, size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Particle {
    pub color: Vec4,
    pub position: Vec3,
    pub velocity: Vec3,
    pub rotation: Vec3,
    pub spin: Vec3,
    pub life: f32,
    pub age: f32,
    pub size: f32,
}

/// Fade-in / fade-out alpha from the normalized age (82D9A2D8).
pub fn alpha(age: f32, fade_in_pct: i16, fade_out_pct: i16, percent_scale: f32) -> f32 {
    let fade_in = f32::from(fade_in_pct) * percent_scale;
    let fade_out_start = 1.0 - f32::from(fade_out_pct) * percent_scale;
    if age <= fade_in {
        age / fade_in
    } else if age >= fade_out_start {
        1.0 - (age - fade_out_start) / (1.0 - fade_out_start)
    } else {
        1.0
    }
}

impl Particle {
    /// One update (82D9A2D8); returns whether the particle stays alive.
    pub fn update(&mut self, def: &EmitterDef, constants: &Constants, dt: f32) -> bool {
        self.age += dt / self.life;
        let drag = def.drag * constants.percent_scale * dt;
        for axis in 0..3 {
            self.velocity[axis] -= self.velocity[axis] * drag;
            self.position[axis] += self.velocity[axis] * dt;
            self.rotation[axis] += self.spin[axis] * dt;
        }
        self.size += def.scale_growth_rate * dt;
        self.velocity[1] -= def.gravity * dt;
        let a = alpha(self.age, def.fade_in_pct, def.fade_out_pct, constants.percent_scale);
        self.color[3] = a;
        self.age < 1.0 && a > 0.0
    }
}

/// Emitter list state (effect +16): emitter time, next spawn time, live particles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Emitter {
    pub time: f32,
    pub next_spawn: f32,
    pub particles: Vec<Particle>,
}

impl Emitter {
    /// Emitter step (82D9A510): age the particles, then spawn at most one. Returns the live count.
    pub fn step(&mut self, def: &EmitterDef, constants: &Constants, transform: &Transform, dt: f32, emit: bool,
                rng: &mut Lcg) -> usize {
        self.step_capped(def, constants, transform, dt, emit, None, rng)
    }

    /// [`Emitter::step`] with our density cap (not retail): no spawn and no draw while the live count is at `cap`.
    #[allow(clippy::too_many_arguments)]
    pub fn step_capped(&mut self, def: &EmitterDef, constants: &Constants, transform: &Transform, dt: f32, emit: bool,
                       cap: Option<usize>, rng: &mut Lcg) -> usize {
        self.time += dt;
        self.particles.retain_mut(|p| p.update(def, constants, dt));
        let emitting = def.emission_duration == 0.0 || self.time <= def.emission_duration;
        let room = cap.is_none_or(|cap| self.particles.len() < cap);
        if emit && emitting && room && self.time > self.next_spawn {
            self.particles.push(spawn(def, constants, transform, rng));
            self.next_spawn = self.time + 1.0 / rng.range(def.emission_rate, def.emission_rate_variance);
        }
        self.particles.len()
    }
}

/// One new particle, draws in the order of 82D9A510.
pub fn spawn(def: &EmitterDef, constants: &Constants, transform: &Transform, rng: &mut Lcg) -> Particle {
    let position = transform.point(rng.range3(def.box_base, def.box_extent));
    let velocity = transform.rotate(rng.range3(def.velocity, def.velocity_variance));
    let spin = rng.range3(def.rotation_velocity, def.rotation_velocity_variance);
    let color = rng.range4(constants.color_base, def.color_extent);
    let life = rng.range(def.life, def.life_variance);
    let size = rng.range(def.scale, def.scale_variance);
    Particle { color, position, velocity, rotation: [0.0; 3], spin, life, age: 0.0, size }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EffectId(pub u32);

/// A live effect (0x80-byte object): its emitter row, placement, age and the controller bits.
#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    pub id: EffectId,
    pub def: usize,
    pub type_id: u8,
    pub transform: Transform,
    pub age: f32,
    /// Bit 0x400: the controller stopped emission this frame.
    pub stopped: bool,
    /// Bit 0x800: still held by its controller; clear = released.
    pub held: bool,
    pub count: usize,
    pub emitter: Emitter,
}

/// Particle Density (our setting, not retail; doc 51 "Particle density setting"): a percent of each row's
/// `max_particle_count`. 100 = no cap, retail's path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Density(pub u8);

impl Density {
    pub const FULL: Self = Self(100);
    pub const OFF: Self = Self(0);
    pub const MENU_STEPS: [u8; 5] = [100, 75, 50, 25, 0];

    /// The live count an emitter stops spawning at: `None` = no cap, `Some(0)` = nothing spawns.
    pub fn cap(self, max_particle_count: i16) -> Option<usize> {
        match self.0 {
            100.. => None,
            0 => Some(0),
            percent => {
                let scaled = (f32::from(max_particle_count.max(0)) * f32::from(percent) / 100.0).round();
                Some((scaled as usize).max(1))
            }
        }
    }
}

impl Default for Density {
    fn default() -> Self {
        Self::FULL
    }
}

/// ParticleManager state: one list per type, a shared LCG, stable ids.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParticleManager {
    pub lists: [Vec<Effect>; TYPE_COUNT],
    pub rng: Lcg,
    pub next_id: u32,
    /// Byte +6904: when false nothing ages, spawns or is created; effects still draw.
    pub simulate: bool,
    pub density: Density,
}

impl ParticleManager {
    pub fn new(seed: u32) -> Self {
        Self { rng: Lcg::new(seed), simulate: true, ..Self::default() }
    }

    /// 82D9B640: `None` for the invalid type, a full type list or a frozen manager.
    pub fn create(&mut self, defs: &[EmitterDef], def: usize, transform: Transform, constants: &Constants)
                  -> Option<EffectId> {
        let type_id = defs.get(def)?.type_id;
        let list = self.lists.get_mut(usize::from(type_id))?;
        if !self.simulate || type_id == INVALID_TYPE || list.len() >= constants.max_effects_per_type {
            return None;
        }
        let id = EffectId(self.next_id);
        self.next_id = self.next_id.wrapping_add(1);
        list.push(Effect { id, def, type_id, transform, age: 0.0, stopped: false, held: true, count: 0,
                           emitter: Emitter::default() });
        Some(id)
    }

    pub fn get_mut(&mut self, id: EffectId) -> Option<&mut Effect> {
        self.lists.iter_mut().flat_map(|l| l.iter_mut()).find(|e| e.id == id)
    }

    /// The controller's per-frame stop / keep protocol: `emit` false sets bit 0x400.
    pub fn set_emitting(&mut self, id: EffectId, emit: bool) {
        if let Some(effect) = self.get_mut(id) {
            effect.stopped = !emit;
        }
    }

    /// Clears bit 0x800: the effect is destroyed once its live count is 0.
    pub fn release(&mut self, id: EffectId) {
        if let Some(effect) = self.get_mut(id) {
            effect.held = false;
        }
    }

    /// Manager update (82D9C2A8 / 82D9B508 / 82D9AA00 simulate part).
    pub fn update(&mut self, defs: &[EmitterDef], constants: &Constants, dt: f32) {
        let simulate = self.simulate;
        let density = self.density;
        let rng = &mut self.rng;
        for list in &mut self.lists {
            for effect in list.iter_mut() {
                if !simulate {
                    continue;
                }
                effect.age += dt;
                if effect.held {
                    if let Some(def) = defs.get(effect.def) {
                        let cap = density.cap(def.max_particle_count);
                        effect.count = effect.emitter.step_capped(def, constants, &effect.transform, dt,
                                                                  !effect.stopped, cap, rng);
                    }
                }
            }
            list.retain(|e| e.held || e.count != 0);
        }
    }

    pub fn live_effects(&self, type_id: u8) -> usize {
        self.lists.get(usize::from(type_id)).map_or(0, Vec::len)
    }
}

/// World waypoint culling (82799B00): created inside `visible_distance`, removed beyond
/// `visible_distance^2 * waypoint_removal_factor` (squared distances).
pub fn waypoint_in_range(def: &EmitterDef, distance_sq: f32) -> bool {
    distance_sq < def.visible_distance * def.visible_distance
}

pub fn waypoint_out_of_range(def: &EmitterDef, constants: &Constants, distance_sq: f32) -> bool {
    distance_sq > def.visible_distance * def.visible_distance * constants.waypoint_removal_factor
}

#[cfg(test)]
mod tests;
