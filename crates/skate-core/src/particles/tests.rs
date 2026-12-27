use super::*;

fn dustland() -> EmitterDef {
    EmitterDef {
        id: "dustland".into(),
        type_id: 3,
        texture: "dust".into(),
        visible_distance: 18.0,
        velocity: [-0.4, 0.0, 0.0],
        velocity_variance: [0.8, 0.0, 0.0],
        rotation_velocity: [0.0, 0.0, -4.0],
        rotation_velocity_variance: [0.0, 0.0, 8.0],
        scale: 0.2,
        scale_variance: 0.2,
        scale_growth_rate: 0.8,
        life: 0.3,
        life_variance: 0.1,
        gravity: -0.25,
        emission_rate: 10.0,
        emission_rate_variance: 3.0,
        emission_duration: 0.1,
        max_particle_count: 100,
        fade_in_pct: 10,
        fade_out_pct: 50,
        ..EmitterDef::default()
    }
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-5
}

#[test]
fn lcg_matches_the_retail_recurrence_and_mantissa() {
    let mut rng = Lcg::new(1);
    let t = rng.next_unit();
    assert_eq!(rng.seed, 69069 + 41);
    assert_eq!(t, f32::from_bits(((69069 + 41) & 0x7F_FFFF) | 0x3F80_0000) - 1.0);
    let mut rng = Lcg::new(0xFFFF_FFFF);
    rng.next_unit();
    assert_eq!(rng.seed, 0xFFFF_FFFFu32.wrapping_mul(69069).wrapping_add(41));
    for _ in 0..1000 {
        let t = rng.next_unit();
        assert!((0.0..1.0).contains(&t));
    }
}

#[test]
fn vec3_draws_z_then_y_then_x() {
    let mut a = Lcg::new(7);
    let v = a.range3([0.0; 3], [1.0; 3]);
    let mut b = Lcg::new(7);
    let (z, y, x) = (b.next_unit(), b.next_unit(), b.next_unit());
    assert_eq!(v, [x, y, z]);
}

#[test]
fn alpha_fades_in_and_out_by_percent() {
    assert!(close(alpha(0.05, 10, 50, 0.01), 0.5));
    assert!(close(alpha(0.3, 10, 50, 0.01), 1.0));
    assert!(close(alpha(0.75, 10, 50, 0.01), 0.5));
    assert!(close(alpha(1.0, 10, 50, 0.01), 0.0));
}

#[test]
fn particle_update_follows_the_retail_order() {
    let mut def = dustland();
    def.drag = 50.0;
    def.gravity = 2.0;
    let c = Constants::default();
    let mut p = Particle { velocity: [1.0, 1.0, 0.0], spin: [0.0, 0.0, 2.0], life: 0.5, size: 0.2,
                           color: [1.0; 4], ..Particle::default() };
    assert!(p.update(&def, &c, 0.1));
    assert!(close(p.age, 0.2));
    // Drag first (1 - 50 * 0.01 * 0.1 = 0.95), then position, then gravity on the velocity only.
    assert!(close(p.position[0], 0.095));
    assert!(close(p.position[1], 0.095));
    assert!(close(p.velocity[0], 0.95));
    assert!(close(p.velocity[1], 0.95 - 0.2));
    assert!(close(p.rotation[2], 0.2));
    assert!(close(p.size, 0.2 + 0.08));
    assert!(close(p.color[3], 1.0));
}

#[test]
fn particle_dies_at_the_end_of_its_life_or_at_zero_alpha() {
    let def = dustland();
    let c = Constants::default();
    let mut p = Particle { life: 0.3, ..Particle::default() };
    assert!(!p.update(&def, &c, 0.3));
    let mut def = dustland();
    def.fade_out_pct = 100;
    def.fade_in_pct = 0;
    let mut p = Particle { life: 1.0, ..Particle::default() };
    assert!(!p.update(&def, &c, 0.0));
}

#[test]
fn emitter_spawns_one_per_frame_at_the_drawn_rate_within_duration() {
    let def = dustland();
    let c = Constants::default();
    let mut e = Emitter::default();
    let mut rng = Lcg::new(1);
    assert_eq!(e.step(&def, &c, &Transform::default(), 1.0 / 60.0, true, &mut rng), 1);
    let gap = e.next_spawn - e.time;
    assert!(gap > 1.0 / 13.0 - 1e-6 && gap <= 1.0 / 10.0 + 1e-6);
    // A huge rate still spawns at most one per frame.
    let mut fast = dustland();
    fast.emission_rate = 10_000.0;
    let mut e = Emitter::default();
    for _ in 0..3 {
        e.step(&fast, &c, &Transform::default(), 1.0 / 60.0, true, &mut rng);
    }
    assert_eq!(e.particles.len(), 3);
    // Past EmissionDuration (0.1 s) nothing new spawns.
    e.time = 0.2;
    let before = e.particles.len();
    e.step(&fast, &c, &Transform::default(), 1.0 / 60.0, true, &mut rng);
    assert_eq!(e.particles.len(), before);
}

#[test]
fn zero_duration_emits_forever_and_stop_blocks_spawns() {
    let mut def = dustland();
    def.emission_duration = 0.0;
    def.emission_rate = 1000.0;
    let c = Constants::default();
    let mut rng = Lcg::new(3);
    let mut e = Emitter { time: 100.0, ..Emitter::default() };
    assert_eq!(e.step(&def, &c, &Transform::default(), 0.001, true, &mut rng), 1);
    let mut e = Emitter::default();
    assert_eq!(e.step(&def, &c, &Transform::default(), 0.001, false, &mut rng), 0);
}

#[test]
fn spawn_draws_from_base_plus_extent_and_places_by_transform() {
    let mut def = dustland();
    def.box_base = [-3.0, 0.0, -3.0];
    def.box_extent = [6.0, 0.0, 6.0];
    let c = Constants::default();
    let transform = Transform::at([10.0, 5.0, 0.0]);
    let mut rng = Lcg::new(99);
    for _ in 0..50 {
        let p = spawn(&def, &c, &transform, &mut rng);
        assert!((7.0..13.0).contains(&p.position[0]) && p.position[1] == 5.0);
        assert!((-0.4..0.4).contains(&p.velocity[0]));
        assert!((0.3..0.4).contains(&p.life) && (0.2..0.4).contains(&p.size));
        assert!((-4.0..4.0).contains(&p.spin[2]));
        assert_eq!((p.age, p.rotation), (0.0, [0.0; 3]));
    }
}

#[test]
fn transform_rotates_velocity_without_translation() {
    let t = Transform { rows: [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]], origin: [5.0, 0.0, 0.0] };
    assert_eq!(t.rotate([1.0, 0.0, 0.0]), [0.0, 0.0, -1.0]);
    assert_eq!(t.point([1.0, 0.0, 0.0]), [5.0, 0.0, -1.0]);
}

#[test]
fn manager_caps_each_type_and_skips_invalid_and_frozen() {
    let defs = vec![dustland(), EmitterDef { type_id: INVALID_TYPE, ..EmitterDef::default() }];
    let c = Constants { max_effects_per_type: 2, ..Constants::default() };
    let mut m = ParticleManager::new(1);
    assert!(m.create(&defs, 0, Transform::default(), &c).is_some());
    assert!(m.create(&defs, 0, Transform::default(), &c).is_some());
    assert!(m.create(&defs, 0, Transform::default(), &c).is_none());
    assert!(m.create(&defs, 1, Transform::default(), &c).is_none());
    assert_eq!(m.live_effects(3), 2);
    assert_eq!(Constants::default().max_effects_per_type, 64);
    m.simulate = false;
    m.lists[3].clear();
    assert!(m.create(&defs, 0, Transform::default(), &c).is_none());
}

#[test]
fn ids_are_stable_and_increasing() {
    let defs = vec![dustland()];
    let c = Constants::default();
    let mut m = ParticleManager::new(1);
    let a = m.create(&defs, 0, Transform::default(), &c).unwrap();
    let b = m.create(&defs, 0, Transform::default(), &c).unwrap();
    assert_eq!((a, b), (EffectId(0), EffectId(1)));
}

#[test]
fn frozen_manager_does_not_age_or_spawn() {
    let defs = vec![dustland()];
    let c = Constants::default();
    let mut m = ParticleManager::new(1);
    let id = m.create(&defs, 0, Transform::default(), &c).unwrap();
    m.simulate = false;
    m.update(&defs, &c, 0.1);
    let e = m.get_mut(id).unwrap();
    assert_eq!((e.age, e.emitter.particles.len()), (0.0, 0));
}

#[test]
fn released_effect_is_destroyed_once_its_count_is_zero() {
    let defs = vec![dustland()];
    let c = Constants::default();
    let mut m = ParticleManager::new(1);
    let id = m.create(&defs, 0, Transform::default(), &c).unwrap();
    m.update(&defs, &c, 1.0 / 60.0);
    assert_eq!(m.get_mut(id).unwrap().count, 1);
    m.release(id);
    m.update(&defs, &c, 1.0 / 60.0);
    assert!(m.get_mut(id).is_some(), "count was 1 when released");
    m.get_mut(id).unwrap().count = 0;
    m.update(&defs, &c, 1.0 / 60.0);
    assert!(m.get_mut(id).is_none());
}

#[test]
fn run_is_deterministic_for_a_seed() {
    let defs = vec![dustland()];
    let c = Constants::default();
    let run = || {
        let mut m = ParticleManager::new(42);
        m.create(&defs, 0, Transform::default(), &c);
        for _ in 0..30 {
            m.update(&defs, &c, 1.0 / 60.0);
        }
        m
    };
    assert_eq!(run(), run());
}

fn endless() -> EmitterDef {
    EmitterDef { emission_duration: 0.0, emission_rate: 10_000.0, max_particle_count: 10, ..dustland() }
}

fn run_density(density: Density, frames: usize) -> ParticleManager {
    let defs = vec![endless()];
    let c = Constants::default();
    let mut m = ParticleManager::new(42);
    m.density = density;
    m.create(&defs, 0, Transform::default(), &c);
    for _ in 0..frames {
        m.update(&defs, &c, 1.0 / 60.0);
    }
    m
}

#[test]
fn density_defaults_to_full_and_caps_by_percent_of_the_row() {
    assert_eq!(ParticleManager::new(1).density, Density::FULL);
    assert_eq!(ParticleManager::default().density, Density::FULL);
    assert_eq!(Density::FULL.cap(10), None);
    assert_eq!(Density(75).cap(10), Some(8));
    assert_eq!(Density(50).cap(10), Some(5));
    assert_eq!(Density(50).cap(3), Some(2));
    assert_eq!(Density(25).cap(1), Some(1));
    assert_eq!(Density(25).cap(0), Some(1));
    assert_eq!(Density::OFF.cap(100), Some(0));
}

#[test]
fn full_density_matches_the_uncapped_step_and_rng_sequence() {
    let def = endless();
    let c = Constants::default();
    let t = Transform::default();
    let dt = 1.0 / 60.0;
    let mut rng = Lcg::new(42);
    let mut reference = Emitter::default();
    for _ in 0..40 {
        reference.time += dt;
        reference.particles.retain_mut(|p| p.update(&def, &c, dt));
        if reference.time > reference.next_spawn {
            reference.particles.push(spawn(&def, &c, &t, &mut rng));
            reference.next_spawn = reference.time + 1.0 / rng.range(def.emission_rate, def.emission_rate_variance);
        }
    }
    let m = run_density(Density::FULL, 40);
    let effect = &m.lists[usize::from(def.type_id)][0];
    assert_eq!(effect.emitter, reference);
    assert_eq!(m.rng, rng);
    assert!(effect.count > 10, "100% has no cap: {} live", effect.count);
}

#[test]
fn half_density_stops_spawning_at_half_the_max_count() {
    let counts: Vec<usize> = (1..60).map(|frames| run_density(Density(50), frames).lists[3][0].count).collect();
    assert!(counts.iter().all(|&n| n <= 5), "{counts:?}");
    assert_eq!(counts[4], 5);
    assert_eq!(counts.iter().max(), Some(&5));
    assert!(run_density(Density::FULL, 40).lists[3][0].count > 5);
}

#[test]
fn off_density_spawns_nothing_and_draws_nothing() {
    let m = run_density(Density::OFF, 40);
    assert_eq!(m.lists[3][0].count, 0);
    assert_eq!(m.rng, Lcg::new(42));
}

#[test]
fn waypoint_culling_uses_squared_distance_and_the_removal_factor() {
    let def = dustland();
    let c = Constants::default();
    assert!(waypoint_in_range(&def, 17.9 * 17.9));
    assert!(!waypoint_in_range(&def, 18.1 * 18.1));
    assert!(!waypoint_out_of_range(&def, &c, 18.0 * 18.0 * 1.5));
    assert!(waypoint_out_of_range(&def, &c, 18.0 * 18.0 * 1.5 + 1.0));
}
