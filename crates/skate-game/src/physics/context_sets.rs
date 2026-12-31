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
    let mut set = world_objects(physics, skater);
    // 82761460 looks for them offline only.
    if !physics.network_active {
        let category = skater.player_input.physical.filtered_state_0;
        let [hx, hy, hz, _] = skater.skeleton.record.pose[23][3];
        let deck = physics.board.bodies()[BodyId::Deck.index()].rates.position;
        for p in physics.passing.iter().filter(|p| p.passed(&skater.context_tuning, category, [hx, hy, hz], [deck.x, deck.y, deck.z])) {
            set.add(p.group, p.id, p.entity);
        }
    }
    let in_air = crate::challenge_objectives::in_air_state(skater.physical_state_id());
    skater.air_context.step(&set, in_air);
}

/// The skater's two test points: the hips (X+0xC0, part 23 of the pose: 82DB63C0, 82DB6EC0) and the deck (X+0x90).
fn points(physics: &GamePhysics, skater: &SkaterRuntime) -> [[f32; 3]; 2] {
    let hips = skater.skeleton.record.pose[23][3];
    let deck = physics.board.bodies()[BodyId::Deck.index()].rates.position;
    [[hips[0], hips[1], hips[2]], [deck.x, deck.y, deck.z]]
}

/// Group 3 (82DA6F58): the dynamic props with an EEntityType that pass the over test from the state's points.
pub(crate) fn world_objects(physics: &GamePhysics, skater: &SkaterRuntime) -> ContextSet {
    let mut set = ContextSet::default();
    let Some(props) = physics.prop_dynamics.as_deref() else { return set };
    let Some(types) = physics.settings.hall_of_meat_scoring.as_ref().map(|s| &s.entity_types) else { return set };
    let tuning = skater.context_tuning;
    let points = points(physics, skater);
    let tested = context_set::over_points(skater.player_input.physical.filtered_state_0);
    let arrival = super::player_input::ArrivalSolids {
        props: physics.prop_layer.as_ref().map(crate::skate_world::PropCollisionLayer::world),
        proxies: &physics.network_proxies.solids,
    };
    let fit = skate_core::physics::teleport_ground_fit::GroundFit { props: true, vehicles: true, ..Default::default() };
    let mut grounds: [Option<Option<[f32; 3]>>; 2] = [None; 2];
    let slid = slid_prop(skater.physical_state_id(), skater.player_input.grind.rail_owner);
    for (id, center, basis, half, row) in props.context_boxes() {
        let Some(&entity) = types.get(row).filter(|&&e| e != skate_core::hall_of_meat::NO_ENTITY_TYPE) else { continue };
        let object = object_box(center, basis, half);
        let over = slid == Some(id) || tested.iter().any(|&i| {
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

/// The prop under a boardslide counts without the over test (entry flag +0x3D: 82761100 sets it in state 400 only,
/// 82DA6F58 lists it).
fn slid_prop(state: u32, rail_owner: Option<u64>) -> Option<u32> {
    rail_owner.filter(|_| state == skate_core::player::state::PhysicalStateId::GrindBoardslide as u32).and_then(crate::grind_world::props::prop_of_owner)
}

/// B: the ground straight under A over the world, the props and the cars. Retail sweeps a small ball (hips 0.03 m, deck
/// 0.15 m) down 100 m (82DB63C0, 82C07788).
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
    fn only_a_boardslide_counts_its_prop() {
        use crate::grind_world::props::{car_owner, prop_owner};
        assert_eq!(slid_prop(400, Some(prop_owner(7, 2))), Some(7));
        assert_eq!(slid_prop(401, Some(prop_owner(7, 2))), None);
        assert_eq!(slid_prop(400, Some(car_owner(7, 2))), None);
        assert_eq!(slid_prop(400, None), None);
    }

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
