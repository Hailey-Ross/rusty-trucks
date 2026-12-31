//! The hand pose banks (miscload `data/anim/*Hand*.abin`, research b1178): a finger rig and one clip whose every frame
//! is a hand shape. Retail 82858810 bakes each frame of "Poses" into a pose table per hand; a hand shows a blend of
//! those shapes. Doc 53.
use skate_core::animation::output::Sqt;
use std::path::Path;

/// Banks under an asset root, by hand (`private/stock/data/anim/<name>.abin`): retail loads these names (8218CC74).
pub const SKATER_LEFT: &str = "SkaterLeftHand";
pub const SKATER_RIGHT: &str = "SkaterRightHand";
pub const PED_LEFT: &str = "PedestrianLeftHandRegular";

/// One hand bank: its bones and every pose of its pose clip (frame i = pose i).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HandBank {
    pub names: Vec<String>,
    pub parents: Vec<i32>,
    /// The pose clip's name ("POSES" for the skater, "POSE" for peds).
    pub clip: String,
    /// The pose clip's frame rate (a cycle bank plays its poses as frames).
    pub fps: f32,
    /// Per pose, one local transform per bone (bones a part does not carry stay identity).
    pub poses: Vec<Vec<Sqt>>,
}

impl HandBank {
    pub fn load(asset_root: &Path, name: &str) -> Result<Self, String> {
        Self::load_clip(asset_root, name, None)
    }

    /// A bank whose pose library is not its first clip (the ped face bank keeps a mouth cycle before "POSE").
    pub fn load_clip(asset_root: &Path, name: &str, clip: Option<&str>) -> Result<Self, String> {
        let path = asset_root.join(format!("private/stock/data/anim/{name}.abin"));
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse_clip(bytes, clip).map_err(|e| format!("{name}: {e}"))
    }

    /// The bank's clip is its pose library, decoded like the other RAW banks (`SceneClip`: the clip over the bank's
    /// reference pose).
    pub fn parse(bytes: Vec<u8>) -> Result<Self, String> {
        Self::parse_clip(bytes, None)
    }

    pub fn parse_clip(bytes: Vec<u8>, name: Option<&str>) -> Result<Self, String> {
        let clip = crate::scene_clip::SceneClip::parse_named(bytes, name)?;
        let sqt = |w: crate::animation_frames::SampleWords| {
            let [sx, sy, sz, x, y, z, w, tx, ty, tz] = w.map(f32::from_bits);
            Sqt { scale: [sx, sy, sz, 1.0], rotation: [x, y, z, w], translation: [tx, ty, tz, 1.0] }
        };
        let poses = clip.frames.iter().map(|f| f.iter().map(|w| sqt(*w)).collect()).collect();
        Ok(Self { names: clip.bone_names, parents: clip.parents, clip: clip.name, fps: clip.fps, poses })
    }

    /// The blend of poses `(index, weight)` (weights normalized; unknown indices skipped): translations and scales mix
    /// linearly, rotations by a sign-aligned normalized sum.
    pub fn blend(&self, weights: &[(usize, f32)]) -> Option<Vec<Sqt>> {
        let zero = Sqt { scale: [0.0; 4], rotation: [0.0; 4], translation: [0.0; 4] };
        let mut out = vec![zero; self.poses.first()?.len()];
        self.blend_into(weights.iter().copied(), &mut out).then_some(out)
    }

    /// [`Self::blend`] into `out` (one entry per bone); false, with `out` untouched, when no known pose has a weight.
    pub fn blend_into(&self, weights: impl Iterator<Item = (usize, f32)> + Clone, out: &mut [Sqt]) -> bool {
        let used = weights.filter_map(|(i, w)| self.poses.get(i).filter(|_| w > 0.0).map(|p| (p, w)));
        let total: f32 = used.clone().map(|(_, w)| w).sum();
        let Some((first, _)) = used.clone().next().filter(|_| total > 0.0) else { return false };
        for (b, slot) in out.iter_mut().enumerate().take(first.len()) {
            let mut out = Sqt { scale: [0.0; 4], rotation: [0.0; 4], translation: [0.0; 4] };
            let reference = first[b].rotation;
            for (pose, w) in used.clone() {
                let s = &pose[b];
                let w = w / total;
                let dot: f32 = (0..4).map(|k| s.rotation[k] * reference[k]).sum();
                let sign = if dot < 0.0 { -1.0 } else { 1.0 };
                for k in 0..4 {
                    out.scale[k] += s.scale[k] * w;
                    out.translation[k] += s.translation[k] * w;
                    out.rotation[k] += s.rotation[k] * w * sign;
                }
            }
            let len = out.rotation.iter().map(|v| v * v).sum::<f32>().sqrt();
            if len > 0.0 {
                out.rotation = out.rotation.map(|v| v / len);
            }
            *slot = out;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pose(angle: f32, x: f32) -> Vec<Sqt> {
        let (s, c) = (angle / 2.0).sin_cos();
        vec![Sqt { scale: [1.0, 1.0, 1.0, 1.0], rotation: [0.0, 0.0, s, c], translation: [x, 0.0, 0.0, 1.0] }]
    }

    #[test]
    fn a_blend_mixes_the_chosen_poses() {
        let bank = HandBank { names: vec!["INDEX1".into()], parents: vec![-1], clip: "POSES".into(), fps: 60.0,
            poses: vec![pose(0.0, 0.0), pose(1.0, 2.0)] };
        assert_eq!(bank.blend(&[(1, 1.0)]).unwrap(), bank.poses[1]);
        let half = bank.blend(&[(0, 1.0), (1, 1.0), (9, 5.0)]).unwrap();
        assert!((half[0].translation[0] - 1.0).abs() < 1e-6);
        let (s, c) = (0.25f32).sin_cos();
        assert!((half[0].rotation[2] - s).abs() < 1e-4 && (half[0].rotation[3] - c).abs() < 1e-4);
        assert!(bank.blend(&[(7, 1.0)]).is_none());
    }

    #[test]
    fn a_channel_samples_its_neighboring_keys() {
        let channel = crate::abin::PoseChannel { key: "LEFTHAND".into(), pair: "RIGHTHAND".into(), keys: vec![(-7019, 8), (4095, 8), (8191, 12)] };
        assert_eq!(channel.sample(0.0), vec![(8, 1.0)], "same pose on both sides folds to one");
        let mid = channel.sample(0.75);
        assert_eq!((mid[0].0, mid[1].0), (8, 12));
        assert!((mid[1].1 - (0.75 * 8191.0 - 4095.0) / 4096.0).abs() < 1e-4 && (mid[0].1 + mid[1].1 - 1.0).abs() < 1e-6);
        assert_eq!(channel.sample(1.0), vec![(8, 0.0), (12, 1.0)]);
        let none = crate::abin::PoseChannel { key: "FACE".into(), pair: "FACE".into(), keys: Vec::new() };
        assert!(none.sample(0.5).is_empty());
    }

    /// SKATE3_ASSET_ROOT=<install>\assets: the body clips key the hand poses (b1179): every hand key names a frame of
    /// the 62-pose banks.
    #[test]
    #[ignore]
    fn the_installed_body_clips_key_hand_poses() {
        let root = std::path::PathBuf::from(std::env::var("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT"));
        for bank in ["OnBoard", "OffBoard"] {
            let bank_data = crate::abin::Bank::load(&root.join(format!("private/stock/data/anim/{bank}.abin"))).unwrap();
            let (mut clips, mut full, mut top) = (0, 0, 0);
            for r in bank_data.records() {
                let crate::abin::RecordData::Clip(c) = &r.data else { continue };
                clips += 1;
                let keys: Vec<&str> = c.pose_channels.iter().map(|p| p.key.as_str()).collect();
                if keys.len() == 3 && ["LEFTHAND", "RIGHTHAND", "FACE"].iter().all(|k| keys.contains(k)) {
                    full += 1;
                }
                for channel in c.pose_channels.iter().filter(|p| p.key.ends_with("HAND")) {
                    // Times run to 8191 (clip end); a lead key may sit before the start (INVERT_HANDPLANT_FS_1FTBACK_INTO_FC -7019).
                    assert!(channel.keys.windows(2).all(|w| w[0].0 <= w[1].0) && channel.keys.iter().all(|&(t, _)| t <= 8191), "{} {} {:?}", r.header.name, channel.key, channel.keys);
                    top = top.max(channel.keys.iter().map(|&(_, p)| p).max().unwrap_or(0));
                }
            }
            println!("{bank}: {clips} clips, {full} with LEFTHAND / RIGHTHAND / FACE, top hand pose {top}");
            assert!(full > 0 && top < 62, "{bank}");
        }
    }

    /// SKATE3_ASSET_ROOT=<install>\assets: the retail banks (b1178: 17 finger bones and 62 poses per skater hand, 5 bones
    /// and 13 poses for the ped hand).
    #[test]
    #[ignore]
    fn the_installed_hand_banks_load() {
        let root = std::path::PathBuf::from(std::env::var("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT"));
        for (name, bones, poses) in [(SKATER_LEFT, 17, 62), (SKATER_RIGHT, 17, 62), (PED_LEFT, 5, 13)] {
            let bank = HandBank::load(&root, name).unwrap();
            assert_eq!((bank.names.len(), bank.poses.len()), (bones, poses), "{name}: {:?} clip {}", bank.names, bank.clip);
            assert!(bank.poses.iter().flatten().all(|s| s.rotation.iter().all(|v| v.is_finite())), "{name}");
            println!("{name}: {:?} parents {:?}", bank.names, bank.parents);
            for (i, s) in bank.poses[0].iter().enumerate().take(6) {
                println!("  pose0 {} t {:?} r {:?}", bank.names[i], &s.translation[..3], s.rotation);
            }
        }
    }
}
