//! A skater's face pose library (`data/anim/faces/<name>.abin`) over the character's face bind
//! (`data/anim/facebinds/<name>.abin`): docs/hails-additions/56-faces.md#the-banks-data
use crate::{hand_banks::HandBank, scene_clip::{SceneClip, sqt}};
use skate_core::animation::output::Sqt;
use std::path::Path;

/// The created skater's banks, and the bind of a character without its own (82787EA8, 8278B790).
pub const CREATED_MALE: &str = "CAC_male";
pub const CREATED_FEMALE: &str = "CAC_female";
pub const FALLBACK_BIND: &str = "rig_Tpose";
/// More bones than any face rig (retail: 49).
pub const MAX_BONES: usize = 64;

/// One character's face: the rig and its bind locals (the root bone hangs on HEAD), and the poses of the bones the
/// library moves.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FaceBank {
    pub names: Vec<String>,
    /// Parents first; -1 is HEAD.
    pub parents: Vec<i32>,
    pub bind: Vec<Sqt>,
    /// The pose library: absolute locals per library bone.
    library: HandBank,
    /// Per library bone, its rig index.
    driven: Vec<usize>,
}

impl FaceBank {
    pub fn load(asset_root: &Path, name: &str) -> Result<Self, String> {
        let read = |folder: &str, name: &str| {
            let path = asset_root.join(format!("private/stock/data/anim/{folder}/{name}.abin"));
            std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
        };
        let poses = read("faces", name)?;
        let bind = read("facebinds", name).or_else(|_| read("facebinds", FALLBACK_BIND))?;
        Self::parse(poses, bind).map_err(|e| format!("{name}: {e}"))
    }

    pub fn parse(poses: Vec<u8>, bind: Vec<u8>) -> Result<Self, String> {
        let own = SceneClip::parse_bind(poses.clone())?;
        Self::new(HandBank::parse(poses)?, &own.frames[0].iter().map(|w| sqt(*w)).collect::<Vec<_>>(), SceneClip::parse_bind(bind)?)
    }

    /// `own` is the library's reference pose: it replaces the bind's locals, so pose 0 rests on the bind whichever
    /// character's bind it is laid over.
    pub fn new(library: HandBank, own: &[Sqt], rig: SceneClip) -> Result<Self, String> {
        let mut bind: Vec<Sqt> = rig.frames.first().ok_or("face bind has no pose")?.iter().map(|w| sqt(*w)).collect();
        let driven = library.names.iter()
            .map(|n| rig.bone_names.iter().position(|r| r == n).ok_or_else(|| format!("face bone {n} is not in the bind's rig")))
            .collect::<Result<Vec<_>, _>>()?;
        let ordered = rig.parents.iter().enumerate().all(|(i, &p)| p < i as i32);
        if bind.len() > MAX_BONES || bind.len() != rig.bone_names.len() || rig.parents.len() != bind.len() || own.len() != driven.len() || !ordered {
            return Err("unsupported face rig".into());
        }
        for (&bone, pose) in driven.iter().zip(own) {
            bind[bone] = *pose;
        }
        Ok(Self { names: rig.bone_names, parents: rig.parents, bind, library, driven })
    }

    pub fn pose_count(&self) -> usize {
        self.library.poses.len()
    }

    pub fn driven_names(&self) -> &[String] {
        &self.library.names
    }

    /// The rig's locals for a mix of library poses, written to the first `names.len()` entries of `out`. Weights are
    /// normalized and unknown poses skipped; a mix without a known pose is the bind.
    pub fn locals(&self, mix: impl Iterator<Item = (usize, f32)> + Clone, out: &mut [Sqt; MAX_BONES]) {
        out[..self.bind.len()].copy_from_slice(&self.bind);
        let mut mixed = *out;
        if self.library.blend_into(mix, &mut mixed) {
            for (&bone, local) in self.driven.iter().zip(&mixed) {
                out[bone] = *local;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EMPTY: Sqt = Sqt { scale: [1.0; 4], rotation: [0.0, 0.0, 0.0, 1.0], translation: [0.0, 0.0, 0.0, 1.0] };

    fn at(x: f32) -> Sqt {
        Sqt { translation: [x, 0.0, 0.0, 1.0], ..EMPTY }
    }
    fn words(x: f32) -> crate::animation_frames::SampleWords {
        [1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0, x, 0.0, 0.0].map(f32::to_bits)
    }
    fn rig(names: &[&str], parents: &[i32]) -> SceneClip {
        SceneClip { name: "BIND".into(), bone_names: names.iter().map(|n| n.to_string()).collect(), parents: parents.to_vec(), fps: 30.0,
            frames: vec![(0..names.len()).map(|i| words(i as f32)).collect()] }
    }
    fn library() -> HandBank {
        HandBank { names: vec!["JAW".into()], parents: vec![-1], clip: "A".into(), fps: 60.0, poses: vec![vec![at(5.0)], vec![at(7.0)]] }
    }

    #[test]
    fn a_mix_moves_only_the_library_bones_over_the_characters_own_bind() {
        let bank = FaceBank::new(library(), &[at(5.0)], rig(&["FACE", "OFFSET_JAW", "JAW"], &[-1, 0, 1])).unwrap();
        let mut out = [EMPTY; MAX_BONES];
        let x = |out: &[Sqt; MAX_BONES]| [out[0].translation[0], out[1].translation[0], out[2].translation[0]];
        bank.locals([(0, 1.0)].into_iter(), &mut out);
        assert_eq!(x(&out), [0.0, 1.0, 5.0]);
        bank.locals([(0, 0.5), (1, 0.5), (99, 1.0)].into_iter(), &mut out);
        assert_eq!(x(&out), [0.0, 1.0, 6.0]);
        bank.locals([(99, 1.0)].into_iter(), &mut out);
        assert_eq!(x(&out), [0.0, 1.0, 5.0], "no known pose: the bind");
    }

    #[test]
    fn a_rig_that_does_not_fit_is_an_error() {
        assert!(FaceBank::new(library(), &[at(5.0)], rig(&["FACE"], &[-1])).is_err());
        assert!(FaceBank::new(library(), &[at(5.0)], rig(&["JAW", "FACE"], &[1, -1])).is_err());
        assert!(FaceBank::parse(vec![0; 16], vec![0; 16]).is_err());
        assert!(FaceBank::load(Path::new("no-such-install"), "nobody").is_err());
    }

    /// SKATE3_ASSET_ROOT=<install>\assets: every face library loads over its bind, and one character's poses hold the
    /// values decoded from the files with a separate reader (doc 56).
    #[test]
    #[ignore]
    fn the_installed_face_banks_load() {
        let root = std::path::PathBuf::from(std::env::var("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT"));
        let mut count = 0;
        for file in std::fs::read_dir(root.join("private/stock/data/anim/faces")).unwrap().flatten() {
            let name = file.path().file_stem().unwrap().to_string_lossy().into_owned();
            let bank = FaceBank::load(&root, &name).unwrap();
            assert_eq!((bank.names.len(), bank.driven.len()), (49, 31), "{name}");
            assert_eq!(bank.pose_count(), if name.eq_ignore_ascii_case("mark_gonzales") { 59 } else { 30 }, "{name}");
            count += 1;
        }
        assert_eq!(count, 104);

        let bank = FaceBank::load(&root, "jerry_hsu").unwrap();
        let bone = |n: &str| bank.names.iter().position(|b| b == n).unwrap();
        let near = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 2e-4);
        let mut out = [EMPTY; MAX_BONES];
        bank.locals([(0, 1.0)].into_iter(), &mut out);
        for (i, name) in bank.names.iter().enumerate().filter(|(_, n)| !n.starts_with("TONGUE")) {
            assert!(near(&out[i].translation, &bank.bind[i].translation) && near(&out[i].rotation, &bank.bind[i].rotation), "pose 0 {name}");
        }
        assert!(near(&bank.bind[bone("JAW")].rotation, &[0.0, 0.0, 0.8114, 0.5844]));
        // Pose 9 opens the jaw and lowers the left upper eyelid.
        bank.locals([(9, 1.0)].into_iter(), &mut out);
        assert!(near(&out[bone("JAW")].translation, &[0.0068, 0.0116, 0.0]));
        assert!(near(&out[bone("JAW")].rotation, &[0.00118, -0.00056, 0.88627, 0.46316]), "{:?}", out[bone("JAW")]);
        assert!(near(&out[bone("LEFTUPEYELID")].rotation, &[0.0, 0.0, 0.17389, 0.98477]), "{:?}", out[bone("LEFTUPEYELID")]);
        assert_eq!(out[bone("OFFSET_JAW")], bank.bind[bone("OFFSET_JAW")]);
    }
}
