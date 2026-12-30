//! Ped finger poses from the ped hand bank: docs/hails-additions/53-hand-poses.md#pedestrians

use bevy::prelude::*;
use skate_core::animation::hand_mix::{self, HandMix, HandSource};
use skate_core::animation::output::Sqt;
use skate_core::living_world::peds::anim::{PedAnimPlayer, PedClips, PedRig};
use skate_data::hand_banks::HandBank;

/// The bank retail binds to both ped hands (827BDEC8, record 83011650). A mod can point it elsewhere.
pub(crate) const PED_HAND_BANK: &str = "PedestrianLeftHandRegular";

/// The reflection across the hand's z plane (right finger rest locals = left ones with z flipped, doc 53).
const MIRROR: Mat4 = Mat4::from_cols(Vec4::X, Vec4::Y, Vec4::NEG_Z, Vec4::W);

/// One bank bone: its rig index per hand, the bank index of its bank parent (None = the hand), and the right
/// finger's frame fix from the rest poses.
#[derive(Clone, Debug)]
pub(crate) struct HandBone {
    left: usize,
    right: usize,
    parent: Option<usize>,
    fix: Mat4,
}

/// The loaded bank and its bones (bank index, bone); bank bones the rig lacks are left out.
pub(crate) struct PedHands {
    bank: HandBank,
    bones: Vec<(usize, HandBone)>,
    hands: [usize; 2],
}

/// Loaded on first use; `Some(None)` = unavailable (one warning).
#[derive(Resource, Default)]
pub(crate) struct PedHandBank(Option<Option<PedHands>>);

impl PedHandBank {
    pub(crate) fn get(&mut self, root: &std::path::Path, rig: &PedRig) -> Option<&PedHands> {
        self.0
            .get_or_insert_with(|| match HandBank::load(root, PED_HAND_BANK).and_then(|bank| PedHands::new(bank, rig)) {
                Ok(hands) => {
                    info!("PED_HANDS bank={PED_HAND_BANK} bones={} poses={}", hands.bones.len(), hands.bank.poses.len());
                    Some(hands)
                }
                Err(e) => {
                    warn!("Ped hand bank unavailable: {e}");
                    None
                }
            })
            .as_ref()
    }
}

fn matrix(s: Sqt) -> Mat4 {
    crate::animation::native_matrix(skate_core::animation::output::sqt_to_matrix(s))
}

impl PedHands {
    pub(crate) fn new(bank: HandBank, rig: &PedRig) -> Result<Self, String> {
        let find = |name: &str| rig.names.iter().position(|r| r.eq_ignore_ascii_case(name));
        let hands = [find("LEFTHAND").ok_or("ped rig has no LeftHand")?, find("RIGHTHAND").ok_or("ped rig has no RightHand")?];
        let mut bones: Vec<(usize, HandBone)> = Vec::new();
        for (k, name) in bank.names.iter().enumerate() {
            let (Some(left), Some(right)) = (find(name), find(&right_name(name))) else { continue };
            let parent_rig = rig.parents.get(left).and_then(|p| usize::try_from(*p).ok());
            let parent = if parent_rig == Some(hands[0]) {
                None
            } else {
                Some(bones.iter().find(|(_, b)| Some(b.left) == parent_rig).map(|(i, _)| *i).ok_or_else(|| format!("{name}: parent is neither the hand nor a bank bone"))?)
            };
            bones.push((k, HandBone { left, right, parent, fix: Mat4::IDENTITY }));
        }
        let mut this = Self { bank, bones, hands };
        let left = this.relative(&this.bones.iter().map(|(_, b)| rig.reference[b.left]).collect::<Vec<_>>());
        let right = this.relative(&this.bones.iter().map(|(_, b)| rig.reference[b.right]).collect::<Vec<_>>());
        for ((_, bone), (l, r)) in this.bones.iter_mut().zip(left.iter().zip(&right)) {
            bone.fix = (MIRROR * *l * MIRROR).inverse() * *r;
        }
        Ok(this)
    }

    /// Rig indices of the finger bones the hand poses drive, both hands.
    pub(crate) fn driven(&self) -> impl Iterator<Item = usize> + '_ {
        self.bones.iter().flat_map(|(_, b)| [b.left, b.right])
    }

    /// Hand-relative matrices of the bank bones for their locals (in `self.bones` order).
    fn relative(&self, locals: &[Sqt]) -> Vec<Mat4> {
        let mut out: Vec<Mat4> = Vec::with_capacity(locals.len());
        for ((_, bone), local) in self.bones.iter().zip(locals) {
            let parent = bone.parent.and_then(|k| self.bones.iter().position(|(i, _)| *i == k)).map_or(Mat4::IDENTITY, |p| out[p]);
            out.push(parent * matrix(*local));
        }
        out
    }

    /// Hand-relative right finger matrices for a left-hand bank pose: mirrored across the hand plane, then each
    /// finger's frame fix (so the rest pose lands on the right finger rest pose).
    fn right(&self, left: &[Mat4]) -> Vec<Mat4> {
        self.bones.iter().zip(left).map(|((_, b), l)| MIRROR * *l * MIRROR * b.fix).collect()
    }

    fn pick(&self, pose: &[Sqt]) -> Vec<Sqt> {
        self.bones.iter().map(|(k, _)| pose.get(*k).copied().unwrap_or(skate_core::living_world::peds::anim::IDENTITY)).collect()
    }

    /// Finger globals for the player's current hand mix, written over `globals`.
    pub(crate) fn pose(&self, player: &PedAnimPlayer, clips: &dyn PedClips, ahead: f32, globals: &mut [Mat4]) {
        let mix = hand_mix::evaluate(&player.hand_commands(clips, ahead), &Source(clips)).unwrap_or_else(|| HandMix { left: vec![(0, 1.0)], right: vec![(0, 1.0)] });
        if let (Some(pose), Some(&hand)) = (self.bank.blend(&mix.left), globals.get(self.hands[0])) {
            for ((_, b), m) in self.bones.iter().zip(self.relative(&self.pick(&pose))) {
                if let Some(g) = globals.get_mut(b.left) {
                    *g = hand * m;
                }
            }
        }
        if let (Some(pose), Some(&hand)) = (self.bank.blend(&mix.right), globals.get(self.hands[1])) {
            for ((_, b), m) in self.bones.iter().zip(self.right(&self.relative(&self.pick(&pose)))) {
                if let Some(g) = globals.get_mut(b.right) {
                    *g = hand * m;
                }
            }
        }
    }
}

/// The right hand's bone for a bank bone (the bank is the left hand's).
fn right_name(name: &str) -> String {
    match name.get(..4) {
        Some(p) if p.eq_ignore_ascii_case("LEFT") => format!("RIGHT{}", &name[4..]),
        _ => name.to_string(),
    }
}

struct Source<'a>(&'a dyn PedClips);

impl HandSource for Source<'_> {
    fn hands(&self, clip: &str, time: f32) -> Option<HandMix> {
        let clip = self.0.clip(clip)?;
        if clip.hand_keys.iter().all(Vec::is_empty) {
            return None;
        }
        let length = clip.length();
        let phase = if length > 0.0 { time / length } else { 0.0 };
        let side = |keys: &[(i16, i16)]| match skate_data::abin::sample_keys(keys, phase) {
            mix if mix.is_empty() => vec![(0, 1.0)],
            mix => mix,
        };
        Some(HandMix { left: side(&clip.hand_keys[0]), right: side(&clip.hand_keys[1]) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Data-gated: the ped hand bank fits the ped rig; pose 0 lands on both hands' finger rest poses, and every right
    /// finger frame fix is near a rotation with no reflection left over (the rest poses differ by up to 0.7% scale).
    #[test]
    fn the_ped_hand_bank_poses_both_hands_at_rest() {
        let Some(root) = std::env::var_os("SKATE3_ASSET_ROOT").map(std::path::PathBuf::from).filter(|r| r.join(skate_data::ped_anim::PED_BANK).exists()) else {
            eprintln!("skipped: set SKATE3_ASSET_ROOT to the converted assets");
            return;
        };
        let rig = skate_data::ped_anim::PedBank::load(&root).expect("ped bank").rig;
        let hands = PedHands::new(HandBank::load(&root, PED_HAND_BANK).expect("ped hand bank"), &rig).expect("fits the rig");
        assert_eq!(hands.bones.len(), 5);
        let left = hands.relative(&hands.pick(&hands.bank.poses[0]));
        let right = hands.right(&left);
        let left_rest = hands.relative(&hands.bones.iter().map(|(_, b)| rig.reference[b.left]).collect::<Vec<_>>());
        let right_rest = hands.relative(&hands.bones.iter().map(|(_, b)| rig.reference[b.right]).collect::<Vec<_>>());
        let near = |a: &Mat4, b: &Mat4| a.to_cols_array().iter().zip(b.to_cols_array()).all(|(x, y)| (x - y).abs() < 0.01);
        for (i, (_, b)) in hands.bones.iter().enumerate() {
            assert!(near(&left[i], &left_rest[i]), "left {i}: {:?} vs {:?}", left[i], left_rest[i]);
            assert!(near(&right[i], &right_rest[i]), "right {i}: {:?} vs {:?}", right[i], right_rest[i]);
            let r = Mat3::from_mat4(b.fix);
            assert!(r.determinant() > 0.0 && (r * r.transpose()).abs_diff_eq(Mat3::IDENTITY, 0.02), "fix {i}: {r:?}");
        }
    }
}
