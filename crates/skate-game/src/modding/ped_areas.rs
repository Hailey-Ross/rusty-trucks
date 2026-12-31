//! `sdk.world.close_to_peds`: the areas each mod keeps closed to peds, gone with the mod and at a map change.
//! docs/hails-additions/26g-living-world-ped-interactions.md#plugin-prop-check
use crate::living_world::ped_plugins::PedClosedVolumes;
use bevy::prelude::*;
use skate_mods::ChallengeBox;

/// `areas` replaces the mod's last ones; empty opens them.
pub(super) fn set(world: &mut World, owner: &str, areas: &[ChallengeBox]) -> Result<(), String> {
    let mut closed = world.get_resource_mut::<PedClosedVolumes>().ok_or("the living world is not ready")?;
    if areas.is_empty() {
        closed.mods.remove(owner);
    } else {
        closed.mods.insert(owner.to_owned(), areas.iter().map(|b| super::challenges::shape(b).oriented_box()).collect());
    }
    Ok(())
}

/// The areas of one mod (`Some`) or of every mod (`None`).
pub(super) fn clear(world: &mut World, owner: Option<&str>) {
    if let Some(mut closed) = world.get_resource_mut::<PedClosedVolumes>() {
        match owner {
            Some(owner) => _ = closed.mods.remove(owner),
            None => closed.mods.clear(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mods_closed_areas_replace_each_other_and_end_with_the_mod() {
        let mut world = World::new();
        let area = |x: f32, yaw: f32| ChallengeBox { center: [x, 0.0, 0.0], size: [10.0, 4.0, 2.0], yaw };
        assert!(set(&mut world, "dev.a", &[area(0.0, 0.0)]).is_err(), "no living world");
        world.init_resource::<PedClosedVolumes>();
        let covers = |w: &World, p: [f32; 3]| w.resource::<PedClosedVolumes>().all().iter().any(|b| b.contains_point(p));
        set(&mut world, "dev.a", &[area(0.0, 0.0), area(50.0, std::f32::consts::FRAC_PI_2)]).unwrap();
        set(&mut world, "dev.b", &[area(100.0, 0.0)]).unwrap();
        assert!(covers(&world, [4.0, 0.0, 0.0]) && !covers(&world, [0.0, 0.0, 4.0]));
        assert!(covers(&world, [50.0, 0.0, 4.0]) && !covers(&world, [54.0, 0.0, 0.0]), "turned");
        set(&mut world, "dev.a", &[area(20.0, 0.0)]).unwrap();
        assert!(covers(&world, [20.0, 0.0, 0.0]) && !covers(&world, [0.0; 3]));
        set(&mut world, "dev.a", &[]).unwrap();
        assert_eq!(world.resource::<PedClosedVolumes>().all().len(), 1, "the other mod's stays");
        clear(&mut world, Some("dev.b"));
        assert!(world.resource::<PedClosedVolumes>().mods.is_empty());
        set(&mut world, "dev.a", &[area(0.0, 0.0)]).unwrap();
        clear(&mut world, None);
        assert!(world.resource::<PedClosedVolumes>().mods.is_empty());
    }
}
