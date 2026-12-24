//! The skater's per-tick scoring context set and its air collector (Score_GlobalMetrics_Update 82DA7888, research
//! b1100): docs/hails-additions/42-challenges.md#didachievement
use skate_core::challenges::context_set::{self, ContextSet, ObjectBox, Tuning, GROUP_WORLD_OBJECTS};

use skate_core::physics::board::BodyId;

use super::{GamePhysics, SkaterRuntime};

/// One tick: this tick's set, then the air collector (takeoff copy, union, commit at the air's end).
pub(super) fn update(physics: &GamePhysics, skater: &mut SkaterRuntime, teleported: bool) {
    if teleported {
        skater.air_context.reset();
    }
    let set = world_objects(physics, skater);
    let in_air = crate::challenge_objectives::in_air_state(skater.physical_state_id());
    skater.air_context.step(&set, in_air);
}

/// The skater's two test points: A1 the body (the filtered center of mass), A2 the board (the deck body).
/// [inferred: retail X+0xC0 / X+0x90 traced about 0.9 m apart, body over board level, b1100_airpts]
fn points(physics: &GamePhysics, skater: &SkaterRuntime) -> [[f32; 3]; 2] {
    let com = skater.centre_of_mass_output.position;
    let deck = physics.board.bodies()[BodyId::Deck.index()].rates.position;
    [[com[0], com[1], com[2]], [deck.x, deck.y, deck.z]]
}

/// Group 3 (82DA6F58): the dynamic props with an EEntityType that pass the over test from either point.
fn world_objects(physics: &GamePhysics, skater: &SkaterRuntime) -> ContextSet {
    let mut set = ContextSet::default();
    let Some(props) = physics.prop_dynamics.as_deref() else { return set };
    let Some(types) = physics.settings.hall_of_meat_scoring.as_ref().map(|s| &s.entity_types) else { return set };
    let tuning = skater.context_tuning;
    let points = points(physics, skater);
    let arrival = super::player_input::ArrivalSolids {
        props: physics.prop_layer.as_ref().map(crate::skate_world::PropCollisionLayer::world),
        proxies: &physics.network_proxies.solids,
    };
    let fit = skate_core::physics::teleport_ground_fit::GroundFit { props: true, vehicles: true, ..Default::default() };
    let mut grounds: [Option<Option<[f32; 3]>>; 2] = [None; 2];
    for (id, center, basis, half, row) in props.context_boxes() {
        let Some(&entity) = types.get(row).filter(|&&e| e != skate_core::hall_of_meat::NO_ENTITY_TYPE) else { continue };
        let object = object_box(center, basis, half);
        let over = (0..2).any(|i| {
            let a = points[i];
            let Some(hit_y) = context_set::exit_height(&tuning, a, &object) else { return false };
            let b = *grounds[i].get_or_insert_with(|| ground_under(physics, arrival, fit, &tuning, a));
            b.is_some_and(|b| context_set::above(&tuning, b, hit_y))
        });
        if over {
            set.add(GROUP_WORLD_OBJECTS as usize, id, entity);
        }
    }
    set
}

/// B: the ground straight under A over the world, the props and the cars. [inferred from the b1105 trace: B followed
/// the dumpster's own height; retail's probe itself is not read]
fn ground_under(
    physics: &GamePhysics,
    arrival: super::player_input::ArrivalSolids<'_>,
    fit: skate_core::physics::teleport_ground_fit::GroundFit,
    tuning: &Tuning,
    a: [f32; 3],
) -> Option<[f32; 3]> {
    super::player_input::arrival_hit(&physics.world, arrival, fit, a, [a[0], a[1] - tuning.probe, a[2]])
}

pub(crate) fn object_box(center: skate_core::math::Vector3, basis: skate_core::math::Basis3, half: skate_core::math::Vector3) -> ObjectBox {
    ObjectBox { center: [center.x, center.y, center.z], basis: basis.columns, half: [half.x, half.y, half.z] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turned_prop_pose_tests_in_its_own_frame() {
        // Basis3 columns are the local axes in world space (prop_dynamics.rs: world = sum of columns[i] * v_i).
        let (s, c) = (0.5f32.sin(), 0.5f32.cos());
        let basis = skate_core::math::Basis3 { columns: [[c, 0.0, -s], [0.0, 1.0, 0.0], [s, 0.0, c]] };
        let center = skate_core::math::Vector3 { x: 10.0, y: 7.295, z: -4.0 };
        let half = skate_core::math::Vector3 { x: 1.0, y: 0.885, z: 0.3 };
        let object = object_box(center, basis, half);
        let tuning = Tuning::default();
        // Along the local x axis 0.9 m from the center: inside the long side.
        let on_x = [10.0 + 0.9 * c, 9.5, -4.0 - 0.9 * s];
        assert!(context_set::over(&tuning, on_x, [on_x[0], 8.18, on_x[2]], &object));
        // Along the local z axis 0.9 m: outside the 0.3 m short side.
        let on_z = [10.0 + 0.9 * s, 9.5, -4.0 + 0.9 * c];
        assert!(!context_set::over(&tuning, on_z, [on_z[0], 8.18, on_z[2]], &object));
    }
}
