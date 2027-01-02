//! Decodes the first Skate's whole animation bank. Needs `SKATE1_ASSETS`, a folder with
//! private/stock/data/anim/OnBoard.abin from its disc; passes without it.
use skate_data::{animation_banks::AnimationBanks, animation_frames::AnimationFrames};
use std::path::PathBuf;

#[test]
fn every_clip_and_pose_of_the_first_skate_decodes() {
    let Some(root) = std::env::var_os("SKATE1_ASSETS").map(PathBuf::from) else { return };
    let banks = AnimationBanks::load(&root).unwrap();
    assert_eq!(banks.banks.len(), 1);
    banks.metadata().unwrap();
    let frames = AnimationFrames::from_banks(&banks).unwrap();
    let names: Vec<_> = frames.clip_names().map(str::to_owned).collect();
    let mut total = 0;
    for name in &names {
        let clip = frames.clip(name).unwrap();
        for frame in &clip.frames {
            for sample in frame {
                let n: f32 = sample[3..7].iter().map(|w| f32::from_bits(*w).powi(2)).sum();
                assert!((n - 1.0).abs() < 1e-4, "{name}: rotation length {n}");
            }
        }
        total += clip.frames.len();
    }
    println!("SKATE1_CLIPS {} frames {total}", names.len());
    assert_eq!((names.len(), total), (1430, 44056));
}

#[test]
fn every_clip_of_its_people_decodes() {
    let Some(root) = std::env::var_os("SKATE1_ASSETS").map(PathBuf::from) else { return };
    let bank = skate_data::ped_anim::PedBank::load(&root).unwrap();
    assert_eq!(bank.rig.names.len(), 48);
    let names = bank.clip_names();
    for name in &names {
        for frame in bank.clip(name).unwrap().frames {
            for bone in frame {
                let n: f32 = bone.rotation.iter().map(|v| v * v).sum();
                assert!((n - 1.0).abs() < 1e-3, "{name}: rotation length {n}");
            }
        }
    }
    assert_eq!(names.len(), 555);
}
