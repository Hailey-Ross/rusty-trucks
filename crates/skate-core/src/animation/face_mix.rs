//! Face poses from the body's pose commands: docs/hails-additions/56-faces.md#engine
use super::playback_tree::PoseCommand;

/// Poses a face program can name (7-bit index, 82592C90).
pub const MAX_POSES: usize = 128;
/// NPC skaters one owner may override at once; past it the oldest entry goes (its skater may be long gone).
pub const MAX_NPC_OVERRIDES: usize = 64;
/// Deepest pose stack a command list may build.
const MAX_DEPTH: usize = 64;

/// Two poses of the face library and their weights (a weight of 0 is unused).
pub type FaceKeys = [(usize, f32); 2];
/// A clip without FACE keys, or past its last key.
pub const POSE_ZERO: FaceKeys = [(0, 1.0), (0, 0.0)];

/// The face poses a clip shows at a source time.
pub trait FaceSource {
    fn face(&self, clip: &str, time: f32) -> FaceKeys;
}

/// FACE keys `(time 0..8191 over the clip, pose)` at a clip phase 0..1, as 82D26010 reads them: the first key at or
/// past the time and the key before it; no such key is pose 0.
pub fn sample_keys(keys: &[(i16, i16)], phase: f32) -> FaceKeys {
    let time = phase.clamp(0.0, 1.0) * 8191.0;
    let pose = |p: i16| usize::try_from(p).unwrap_or(0);
    let Some(k) = keys.iter().position(|&(t, _)| f32::from(t) >= time) else { return POSE_ZERO };
    let (t1, p1) = keys[k];
    if k == 0 {
        return [(pose(p1), 1.0), (0, 0.0)];
    }
    let (t0, p0) = keys[k - 1];
    let span = f32::from(t1) - f32::from(t0);
    let w = if span > 0.0 { (time - f32::from(t0)) / span } else { 1.0 };
    [(pose(p0), 1.0 - w), (pose(p1), w)]
}

/// Weights over the poses of a face library.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceMix([f32; MAX_POSES]);

impl Default for FaceMix {
    fn default() -> Self {
        Self([0.0; MAX_POSES])
    }
}

impl FaceMix {
    /// Poses outside the 7-bit range and weights that are not positive numbers are left out.
    pub fn from_poses(poses: &[(usize, f32)]) -> Self {
        let mut mix = Self::default();
        for &(pose, weight) in poses {
            mix.add(pose, weight);
        }
        mix
    }

    fn add(&mut self, pose: usize, weight: f32) {
        if let Some(slot) = self.0.get_mut(pose).filter(|_| weight > 0.0 && weight.is_finite()) {
            *slot += weight;
        }
    }

    /// The poses with a weight, lowest index first.
    pub fn poses(&self) -> impl Iterator<Item = (usize, f32)> + Clone + '_ {
        self.0.iter().copied().enumerate().filter(|(_, w)| *w > 0.0)
    }
}

/// The face mix of the command list the body pose ran, with the body's weights. The list is walked backward, so each
/// clip is read once with its final weight. Mirror keeps the face (FACE pairs with itself), Add keeps its motion side.
/// `None` when the list does not leave exactly one result.
pub fn evaluate(commands: &[PoseCommand], source: &impl FaceSource) -> Option<FaceMix> {
    let mut stack = [0.0f32; MAX_DEPTH];
    stack[0] = 1.0;
    let mut depth = 1;
    let mut mix = FaceMix::default();
    for command in commands.iter().rev() {
        depth = usize::checked_sub(depth, 1)?;
        let weight = stack[depth];
        let mut push = |w: f32| {
            *stack.get_mut(depth)? = w;
            depth += 1;
            Some(())
        };
        match command {
            PoseCommand::Clip { name, time, .. } if weight != 0.0 => {
                for (pose, w) in source.face(name, *time) {
                    mix.add(pose, w * weight);
                }
            }
            PoseCommand::Clip { .. } => {}
            PoseCommand::Pose { .. } => mix.add(0, weight),
            PoseCommand::Blend { weight: w } | PoseCommand::ChannelBlend { weight: w, .. } => {
                push(weight * (1.0 - w))?;
                push(weight * w)?;
            }
            PoseCommand::WeightedBlend { weights } => {
                for w in weights {
                    push(weight * w)?;
                }
            }
            PoseCommand::Add { motion_is_a } => {
                push(if *motion_is_a { weight } else { 0.0 })?;
                push(if *motion_is_a { 0.0 } else { weight })?;
            }
            PoseCommand::Mirror { .. } => push(weight)?,
        }
    }
    (depth == 0).then_some(mix)
}

/// Whose face an override drives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceTarget {
    Everyone,
    Player,
    /// An NPC skater by its living world serial.
    Npc(u32),
}

/// Face mixes that replace the clips' own, each with an owner (a mod or an engine system). The newest entry that
/// covers a skater wins; clearing the owner gives the face back to the clips.
#[derive(Clone, Debug, Default)]
pub struct FaceOverrides(Vec<(String, FaceTarget, FaceMix)>);

impl FaceOverrides {
    /// Set (or with `None` remove) `owner`'s mix for `target`.
    pub fn set(&mut self, owner: &str, target: FaceTarget, mix: Option<FaceMix>) {
        self.0.retain(|(o, t, _)| o != owner || *t != target);
        if let Some(mix) = mix {
            self.0.push((owner.to_owned(), target, mix));
            let npc = |(o, t, _): &(String, FaceTarget, FaceMix)| o == owner && matches!(t, FaceTarget::Npc(_));
            if self.0.iter().filter(|e| npc(e)).count() > MAX_NPC_OVERRIDES
                && let Some(oldest) = self.0.iter().position(npc)
            {
                self.0.remove(oldest);
            }
        }
    }

    pub fn clear_owner(&mut self, owner: &str) {
        self.0.retain(|(o, _, _)| o != owner);
    }

    /// The mix for `target` (`Player` or `Npc`).
    pub fn get(&self, target: FaceTarget) -> Option<&FaceMix> {
        self.0.iter().rev().find(|(_, t, _)| *t == target || *t == FaceTarget::Everyone).map(|(_, _, mix)| mix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Source;
    impl FaceSource for Source {
        fn face(&self, clip: &str, _time: f32) -> FaceKeys {
            match clip {
                "GRAB" => [(19, 1.0), (0, 0.0)],
                "IDLE" => [(0, 0.5), (1, 0.5)],
                _ => POSE_ZERO,
            }
        }
    }

    fn clip(name: &str) -> PoseCommand {
        PoseCommand::Clip { name: name.into(), previous_time: 0.0, time: 0.0, loops: 0 }
    }

    fn mix(commands: &[PoseCommand]) -> Option<Vec<(usize, f32)>> {
        evaluate(commands, &Source).map(|m| m.poses().collect())
    }

    #[test]
    fn blends_use_the_body_weights() {
        assert_eq!(mix(&[clip("GRAB"), clip("IDLE"), PoseCommand::Blend { weight: 0.25 }]).unwrap(), vec![(0, 0.125), (1, 0.125), (19, 0.75)]);
        // Nested: (GRAB, (IDLE, NONE) at 0.5) at 0.5.
        let nested = [clip("GRAB"), clip("IDLE"), clip("NONE"), PoseCommand::Blend { weight: 0.5 }, PoseCommand::Blend { weight: 0.5 }];
        assert_eq!(mix(&nested).unwrap(), vec![(0, 0.375), (1, 0.125), (19, 0.5)]);
        let weighted = [clip("GRAB"), clip("IDLE"), clip("NONE"), PoseCommand::WeightedBlend { weights: vec![0.5, 0.25, 0.25] }];
        assert_eq!(mix(&weighted).unwrap(), vec![(0, 0.375), (1, 0.125), (19, 0.5)]);
    }

    #[test]
    fn mirror_keeps_the_face_and_add_keeps_the_motion() {
        assert_eq!(mix(&[clip("GRAB"), PoseCommand::Mirror { trajectory_mode: 0 }]).unwrap(), vec![(19, 1.0)]);
        let pose = || PoseCommand::Pose { name: "RIG_TPOSE".into() };
        assert_eq!(mix(&[clip("GRAB"), pose(), PoseCommand::Add { motion_is_a: true }]).unwrap(), vec![(19, 1.0)]);
        assert_eq!(mix(&[pose(), clip("GRAB"), PoseCommand::Add { motion_is_a: false }]).unwrap(), vec![(19, 1.0)]);
    }

    #[test]
    fn no_keys_is_pose_zero_and_a_bad_list_is_nothing() {
        assert_eq!(mix(&[clip("NONE")]).unwrap(), vec![(0, 1.0)]);
        assert!(mix(&[]).is_none());
        assert!(mix(&[clip("GRAB"), clip("IDLE")]).is_none());
        assert!(mix(&[PoseCommand::Blend { weight: 0.5 }]).is_none());
        let wide = PoseCommand::WeightedBlend { weights: vec![0.01; MAX_DEPTH + 1] };
        assert!(mix(&[wide]).is_none());
    }

    #[test]
    fn keys_interpolate_and_end_in_pose_zero() {
        let keys = [(0, 3), (3822, 2), (8191, 3)];
        assert_eq!(sample_keys(&keys, 0.0), [(3, 1.0), (0, 0.0)]);
        let [(a, wa), (b, wb)] = sample_keys(&keys, 1911.0 / 8191.0);
        assert_eq!((a, b), (3, 2));
        assert!((wa - 0.5).abs() < 1e-4 && (wb - 0.5).abs() < 1e-4);
        assert_eq!(sample_keys(&keys, 1.0), [(2, 0.0), (3, 1.0)]);
        assert_eq!(sample_keys(&[(0, 5), (4000, 5)], 0.75), POSE_ZERO);
        assert_eq!(sample_keys(&[], 0.5), POSE_ZERO);
    }

    #[test]
    fn the_newest_override_wins_and_its_owner_can_be_cleared() {
        let mut o = FaceOverrides::default();
        let smile = FaceMix::from_poses(&[(4, 1.0), (500, 1.0), (5, -1.0), (6, f32::NAN)]);
        assert_eq!(smile.poses().collect::<Vec<_>>(), vec![(4, 1.0)]);
        let frown = FaceMix::from_poses(&[(9, 1.0)]);
        o.set("mod.a", FaceTarget::Everyone, Some(smile.clone()));
        o.set("mod.b", FaceTarget::Npc(7), Some(frown.clone()));
        assert_eq!((o.get(FaceTarget::Player), o.get(FaceTarget::Npc(7))), (Some(&smile), Some(&frown)));
        o.clear_owner("mod.b");
        assert_eq!(o.get(FaceTarget::Npc(7)), Some(&smile));
        o.set("mod.a", FaceTarget::Everyone, None);
        assert_eq!(o.get(FaceTarget::Player), None);
    }

    #[test]
    fn an_owner_keeps_its_newest_npc_overrides() {
        let mut o = FaceOverrides::default();
        let mix = FaceMix::from_poses(&[(4, 1.0)]);
        o.set("mod.a", FaceTarget::Player, Some(mix.clone()));
        o.set("mod.b", FaceTarget::Npc(0), Some(mix.clone()));
        for serial in 1..=MAX_NPC_OVERRIDES as u32 + 1 {
            o.set("mod.a", FaceTarget::Npc(serial), Some(mix.clone()));
        }
        assert!(o.get(FaceTarget::Npc(1)).is_none());
        assert!([2, MAX_NPC_OVERRIDES as u32 + 1, 0].iter().all(|&s| o.get(FaceTarget::Npc(s)).is_some()));
        assert!(o.get(FaceTarget::Player).is_some());
    }
}
