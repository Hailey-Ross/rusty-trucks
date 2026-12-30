//! Ped face poses from the ped face bank: docs/hails-additions/53-hand-poses.md#pedestrian-faces

use bevy::prelude::*;
use skate_core::animation::hand_mix::{self, HandMix, HandSource};
use skate_core::animation::output::Sqt;
use skate_core::living_world::peds::anim::{PedAnimPlayer, PedClips, PedRig};
use skate_data::hand_banks::HandBank;

/// The regular ped face bank (`PedestrianHandACS4BoneHands6BoneFace`, b1109 / b1183) and its pose library clip.
pub(crate) const PED_FACE_BANK: &str = "PedestrianFaceRegular";
pub(crate) const PED_FACE_POSES: &str = "POSE";
/// The mouth cycle a talking ped's jaw plays (827BE488 rig record), the jaw bone it drives and retail's step clamp
/// (827BE6D8: dt clamped to [0, 0.8] at 82165A10 / 8208824C); research b1184.
pub(crate) const PED_MOUTH_CLIP: &str = "NPC_FACE_MOUTH_N_0_CYC";
pub(crate) const PED_MOUTH_BONE: &str = "JAW";
pub(crate) const MOUTH_STEP_MAX: f32 = 0.8;
/// Talking peds at once: one per living-world speech stream (827BE6D8 slots A / B).
pub(crate) const MAX_TALKERS: usize = 2;

/// The loaded bank and its bones (bank index, rig index, rig parent), parents before children.
pub(crate) struct PedFace {
    bank: HandBank,
    bones: Vec<(usize, usize, Option<usize>)>,
    /// The mouth cycle and its jaw (bank index, rig index, rig parent); None without the clip or the bone.
    mouth: Option<(HandBank, usize, usize, Option<usize>)>,
    /// The cycle's shared time (one buffer for every talker, as in retail).
    mouth_time: f32,
}

/// Loaded on first use; `Some(None)` = unavailable (one warning).
#[derive(Resource, Default)]
pub(crate) struct PedFaceBank(Option<Option<PedFace>>);

impl PedFaceBank {
    pub(crate) fn get(&mut self, root: &std::path::Path, rig: &PedRig) -> Option<&mut PedFace> {
        self.0
            .get_or_insert_with(|| match HandBank::load_clip(root, PED_FACE_BANK, Some(PED_FACE_POSES)).and_then(|bank| PedFace::new(bank, rig)) {
                Ok(mut face) => {
                    match HandBank::load_clip(root, PED_FACE_BANK, Some(PED_MOUTH_CLIP)) {
                        Ok(clip) => face.set_mouth(clip, rig),
                        Err(e) => warn!("Ped mouth cycle unavailable: {e}"),
                    }
                    info!("PED_FACE bank={PED_FACE_BANK} bones={} poses={} mouth={}", face.bones.len(), face.bank.poses.len(), face.mouth.is_some());
                    Some(face)
                }
                Err(e) => {
                    warn!("Ped face bank unavailable: {e}");
                    None
                }
            })
            .as_mut()
    }
}

fn matrix(s: Sqt) -> Mat4 {
    crate::animation::native_matrix(skate_core::animation::output::sqt_to_matrix(s))
}

impl PedFace {
    pub(crate) fn new(bank: HandBank, rig: &PedRig) -> Result<Self, String> {
        let mut bones: Vec<(usize, usize, Option<usize>)> = bank.names.iter().enumerate().filter_map(|(k, name)| {
            let r = rig.names.iter().position(|n| n.eq_ignore_ascii_case(name))?;
            Some((k, r, rig.parents.get(r).and_then(|p| usize::try_from(*p).ok())))
        }).collect();
        if bones.is_empty() {
            return Err("no face bank bone is in the ped rig".into());
        }
        bones.sort_by_key(|(_, r, _)| *r);
        Ok(Self { bank, bones, mouth: None, mouth_time: 0.0 })
    }

    fn set_mouth(&mut self, clip: HandBank, rig: &PedRig) {
        let bank = clip.names.iter().position(|n| n.eq_ignore_ascii_case(PED_MOUTH_BONE));
        let r = rig.names.iter().position(|n| n.eq_ignore_ascii_case(PED_MOUTH_BONE));
        if let (Some(k), Some(r)) = (bank, r) {
            if !clip.poses.is_empty() && clip.fps > 0.0 {
                self.mouth = Some((clip, k, r, rig.parents.get(r).and_then(|p| usize::try_from(*p).ok())));
            }
        }
    }

    /// Advances the shared mouth cycle while anyone talks (827BE6D8: by dt clamped to [0, 0.8], wrapping).
    pub(crate) fn step_mouth(&mut self, dt: f32, talking: bool) {
        let Some((clip, ..)) = &self.mouth else { return };
        if talking {
            let length = clip.poses.len() as f32 / clip.fps;
            self.mouth_time = (self.mouth_time + dt.clamp(0.0, MOUTH_STEP_MAX)).rem_euclid(length);
        }
    }

    /// A talking ped's jaw from the mouth cycle, over its face pose (827BEB78 copies the jaw only, weight 1).
    pub(crate) fn talk(&self, globals: &mut [Mat4]) {
        let Some((clip, k, r, Some(parent))) = &self.mouth else { return };
        let frame = self.mouth_time * clip.fps;
        let (i, f) = (frame.floor() as usize % clip.poses.len(), frame.fract());
        let j = (i + 1) % clip.poses.len();
        let (Some(pose), Some(&p)) = (clip.blend(&[(i, 1.0 - f), (j, f)]), globals.get(*parent)) else { return };
        if let (Some(local), Some(g)) = (pose.get(*k), globals.get_mut(*r)) {
            *g = p * matrix(*local);
        }
    }

    /// Rig indices of the face bones the poses drive.
    pub(crate) fn driven(&self) -> impl Iterator<Item = usize> + '_ {
        self.bones.iter().map(|(_, r, _)| *r)
    }

    /// The face mix (pose, weight) for the player's current clips; pose 0 without keys.
    pub(crate) fn mix(player: &PedAnimPlayer, clips: &dyn PedClips, ahead: f32) -> Vec<(usize, f32)> {
        hand_mix::evaluate(&player.hand_commands(clips, ahead), &Source(clips)).map_or_else(|| vec![(0, 1.0)], |m| m.left)
    }

    /// Face globals for the player's current face mix (pose 0 without keys), written over `globals`.
    pub(crate) fn pose(&self, player: &PedAnimPlayer, clips: &dyn PedClips, ahead: f32, globals: &mut [Mat4]) {
        let Some(pose) = self.bank.blend(&Self::mix(player, clips, ahead)) else { return };
        for &(k, r, parent) in &self.bones {
            let (Some(local), Some(parent)) = (pose.get(k), parent.and_then(|p| globals.get(p).copied())) else { continue };
            if let Some(g) = globals.get_mut(r) {
                *g = parent * matrix(*local);
            }
        }
    }
}

/// The clips' FACE channel as the mix's first side.
struct Source<'a>(&'a dyn PedClips);

impl HandSource for Source<'_> {
    fn hands(&self, clip: &str, time: f32) -> Option<HandMix> {
        let clip = self.0.clip(clip)?;
        if clip.face_keys.is_empty() {
            return None;
        }
        let length = clip.length();
        let phase = if length > 0.0 { time / length } else { 0.0 };
        let face = match skate_data::abin::sample_keys(&clip.face_keys, phase) {
            mix if mix.is_empty() => vec![(0, 1.0)],
            mix => mix,
        };
        Some(HandMix { left: face, right: Vec::new() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sqt(angle: f32) -> Sqt {
        let (s, c) = (angle / 2.0).sin_cos();
        Sqt { scale: [1.0; 4], rotation: [0.0, 0.0, s, c], translation: [0.0, 0.0, 0.0, 1.0] }
    }

    /// The mouth cycle runs only while someone talks, steps by at most 0.8 s, wraps, and sets the jaw only.
    #[test]
    fn the_mouth_cycle_drives_the_jaw_of_a_talker() {
        let bank = HandBank { names: vec!["JAW".into()], parents: vec![-1], clip: "POSE".into(), fps: 1.0, poses: vec![vec![sqt(0.0)]] };
        let mut face = PedFace { bank, bones: vec![(0, 1, Some(0))], mouth: None, mouth_time: 0.0 };
        let cycle = HandBank { names: vec!["JAW".into()], parents: vec![-1], clip: PED_MOUTH_CLIP.into(), fps: 2.0, poses: (0..4).map(|i| vec![sqt(i as f32 * 0.1)]).collect() };
        face.mouth = Some((cycle, 0, 1, Some(0)));
        face.step_mouth(0.5, false);
        assert_eq!(face.mouth_time, 0.0, "no talker, no step");
        face.step_mouth(5.0, true);
        assert!((face.mouth_time - 0.8).abs() < 1e-6, "a long frame steps 0.8 s");
        face.step_mouth(0.8, true);
        face.step_mouth(0.7, true);
        assert!((face.mouth_time - 0.3).abs() < 1e-5, "wraps over the 2 s cycle: {}", face.mouth_time);
        let mut globals = vec![Mat4::from_translation(Vec3::Y), Mat4::IDENTITY, Mat4::from_scale(Vec3::splat(3.0))];
        face.mouth_time = 1.0;
        face.talk(&mut globals);
        let want = Mat4::from_translation(Vec3::Y) * matrix(sqt(0.2));
        assert!(globals[1].abs_diff_eq(want, 1e-5), "{:?}", globals[1]);
        assert_eq!(globals[2], Mat4::from_scale(Vec3::splat(3.0)), "other bones untouched");
    }

    /// Data-gated: the face bank's pose library has 13 poses, its bones are in the ped rig, and pose 0 sits on the
    /// rig's rest locals.
    #[test]
    fn the_ped_face_bank_rests_on_the_ped_rig() {
        let Some(root) = std::env::var_os("SKATE3_ASSET_ROOT").map(std::path::PathBuf::from).filter(|r| r.join(skate_data::ped_anim::PED_BANK).exists()) else {
            eprintln!("skipped: set SKATE3_ASSET_ROOT to the converted assets");
            return;
        };
        let rig = skate_data::ped_anim::PedBank::load(&root).expect("ped bank").rig;
        let face = PedFace::new(HandBank::load_clip(&root, PED_FACE_BANK, Some(PED_FACE_POSES)).expect("ped face bank"), &rig).expect("fits the rig");
        assert_eq!((face.bones.len(), face.bank.poses.len()), (5, 13));
        for &(k, r, _) in &face.bones {
            let (a, b) = (matrix(face.bank.poses[0][k]), matrix(rig.reference[r]));
            assert!(a.to_cols_array().iter().zip(b.to_cols_array()).all(|(x, y)| (x - y).abs() < 0.01), "{}: {a:?} vs {b:?}", face.bank.names[k]);
        }
    }
}
