//! Lua faces: docs/hails-additions/56-faces.md#mods
use crate::faces::Faces;
use bevy::prelude::*;
use skate_core::animation::face_mix::{FaceMix, FaceOverrides, FaceTarget};

/// `Command::FaceSet` (validated): `poses` over the clips' face, `None` gives it back.
pub(super) fn set(world: &mut World, owner: &str, target: &str, npc: Option<u32>, poses: Option<&[(u32, f32)]>) {
    let target = match npc {
        Some(serial) => FaceTarget::Npc(serial),
        None if target == "everyone" => FaceTarget::Everyone,
        None => FaceTarget::Player,
    };
    let mix = poses.map(|p| FaceMix::from_poses(&p.iter().map(|&(pose, weight)| (pose as usize, weight)).collect::<Vec<_>>()));
    if let Some(mut faces) = world.get_resource_mut::<Faces>() {
        faces.0.set(owner, target, mix);
    }
}

/// The faces of one mod (`Some`) or of every mod (`None`).
pub(super) fn clear(world: &mut World, owner: Option<&str>) {
    if let Some(mut faces) = world.get_resource_mut::<Faces>() {
        match owner {
            Some(owner) => faces.0.clear_owner(owner),
            None => faces.0 = FaceOverrides::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mods_faces_reach_their_skaters_and_end_with_the_mod() {
        let mut world = World::new();
        set(&mut world, "dev.a", "player", None, Some(&[(9, 1.0)]));
        world.init_resource::<Faces>();
        let shown = |w: &World, target| w.resource::<Faces>().0.get(target).map(|m| m.poses().collect::<Vec<_>>());
        set(&mut world, "dev.a", "everyone", None, Some(&[(26, 1.0)]));
        set(&mut world, "dev.b", "npc", Some(7), Some(&[(4, 0.5), (0, 0.5)]));
        set(&mut world, "dev.a", "player", None, Some(&[(9, 1.0)]));
        assert_eq!(shown(&world, FaceTarget::Player), Some(vec![(9, 1.0)]));
        assert_eq!(shown(&world, FaceTarget::Npc(7)), Some(vec![(0, 0.5), (4, 0.5)]));
        assert_eq!(shown(&world, FaceTarget::Npc(8)), Some(vec![(26, 1.0)]));
        set(&mut world, "dev.a", "player", None, None);
        assert_eq!(shown(&world, FaceTarget::Player), Some(vec![(26, 1.0)]), "the call for everyone still covers the player");
        clear(&mut world, Some("dev.a"));
        assert_eq!(shown(&world, FaceTarget::Player), None);
        assert!(shown(&world, FaceTarget::Npc(7)).is_some(), "the other mod's stays");
        clear(&mut world, None);
        assert_eq!(shown(&world, FaceTarget::Npc(7)), None);
    }
}
