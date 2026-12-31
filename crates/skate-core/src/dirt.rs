//! Dirt on clothes and skin after a bail: docs/hails-additions/57-dirt-after-bails.md
use crate::hall_of_meat::{self, Injuries, BONES};

pub const REGIONS: usize = 7;

/// The region of each bone (82DAE230); the others leave no dirt.
const REGION: [Option<usize>; BONES] = [
    None, None, Some(0), Some(0), Some(0), Some(2), Some(1), Some(1), Some(1), Some(2), Some(2), Some(2), Some(3), Some(3),
    None, None, Some(4), Some(4), None, None, Some(5), Some(5), Some(3), Some(6), Some(3),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    /// Per console tick while a new injury shows (0x8231A844).
    pub rise: f32,
    /// 0x820ED57C.
    pub full: f32,
    /// Per console tick outside a bail (`scoring_wipeouts` `Hash_D6CB5A9288BE7AC1`).
    pub fade: f32,
}

impl Default for Tuning {
    fn default() -> Self {
        Self { rise: 1.0, full: 100.0, fade: 0.01 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Region {
    level: i8,
    intensity: f32,
    rising: bool,
}

/// One skater's dirt.
#[derive(Clone, Debug, PartialEq)]
pub struct Dirt([Region; REGIONS]);

impl Default for Dirt {
    fn default() -> Self {
        Self([Region { level: -1, intensity: 0.0, rising: false }; REGIONS])
    }
}

impl Dirt {
    /// One step of `ticks` console ticks (82DAE230, 82DACB60); `injuries`: the bone levels of a running bail.
    pub fn tick(&mut self, injuries: Option<&[i8; BONES]>, tuning: &Tuning, ticks: f32) {
        for (bone, &level) in injuries.into_iter().flatten().enumerate() {
            if let Some(region) = REGION[bone].map(|r| &mut self.0[r]).filter(|r| level > r.level) {
                region.level = level;
                region.rising = true;
            }
        }
        let fade = if injuries.is_some() { 0.0 } else { tuning.fade * ticks };
        for r in &mut self.0 {
            // Only a full amount lowered mid-way gets here.
            r.intensity = r.intensity.min(tuning.full);
            if r.rising {
                r.intensity += tuning.rise * ticks;
                if r.intensity >= tuning.full {
                    r.intensity = tuning.full;
                    r.rising = false;
                }
            } else if r.intensity > 0.0 {
                r.intensity -= fade;
                if r.intensity < 0.0 {
                    *r = Region { level: -1, intensity: 0.0, rising: false };
                }
            }
        }
    }

    /// How dirty the skater looks, 0 to 1: the dirtiest region covers the whole outfit (8278D5A0).
    pub fn amount(&self, tuning: &Tuning) -> f32 {
        let top = self.0.iter().filter(|r| r.level >= 0).fold(0.0f32, |m, r| m.max(r.intensity));
        if tuning.full > 0.0 { (top.min(tuning.full) / tuning.full * 255.0).floor() / 255.0 } else { 0.0 }
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// A skater with no bail record of its own (an NPC): the running bail's injuries and the dirt they leave.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BodyDirt {
    injuries: Option<Injuries>,
    pub dirt: Dirt,
}

impl BodyDirt {
    /// One step; `impacts`: `hall_of_meat::part_impacts` while in the bail, None outside one.
    pub fn tick(&mut self, impacts: Option<&[f32; BONES]>, bones: Option<&hall_of_meat::Tuning>, tuning: &Tuning, ticks: f32) {
        let Some(impacts) = impacts else {
            self.injuries = None;
            return self.dirt.tick(None, tuning, ticks);
        };
        let injuries = self.injuries.get_or_insert_default();
        if let Some(bones) = bones {
            injuries.tick(bones, impacts, ticks);
        }
        self.dirt.tick(Some(&injuries.level), tuning, ticks);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bones() -> hall_of_meat::Tuning {
        let mut bone = hall_of_meat::Bone::default();
        bone.levels[0].1 = 5.0;
        bone.levels[1].1 = 50.0;
        hall_of_meat::Tuning { bones: [bone; BONES], impact_scale: 0.5, floor: 1.0, decay: 0.5 }
    }

    #[test]
    fn a_body_gets_dirty_from_its_impacts_and_each_bail_starts_uninjured() {
        let (t, b) = (Tuning::default(), bones());
        let mut hit = [0.0; BONES];
        hit[6] = 4.0;
        let mut body = BodyDirt::default();
        body.tick(Some(&hit), Some(&b), &t, 1.0);
        assert_eq!(body.dirt, Dirt::default(), "below the first threshold");
        hit[6] = 10.0;
        let (mut injuries, mut dirt) = (Injuries::default(), Dirt::default());
        body = BodyDirt::default();
        for _ in 0..150 {
            body.tick(Some(&hit), Some(&b), &t, 1.0);
            injuries.tick(&b, &hit, 1.0);
            dirt.tick(Some(&injuries.level), &t, 1.0);
        }
        assert_eq!(body.dirt, dirt, "the same as the player's two steps");
        assert_eq!(body.dirt.amount(&t), 1.0);
        body.tick(None, Some(&b), &t, 1.0);
        assert_eq!(body.injuries, None);
        assert!(body.dirt.amount(&t) < 1.0);
        body.tick(Some(&[0.0; BONES]), Some(&b), &t, 1.0);
        assert_eq!(body.injuries, Some(Injuries::default()));
    }

    #[test]
    fn a_lowered_full_amount_never_covers_more_than_everything() {
        let t = Tuning::default();
        let mut d = Dirt::default();
        d.tick(Some(&hurt(6, 0)), &t, 80.0);
        let low = Tuning { full: 40.0, ..t };
        assert_eq!(d.amount(&low), 1.0);
        d.tick(None, &low, 1.0);
        d.tick(None, &low, 1000.0);
        assert!((d.amount(&low) - 0.75).abs() < 0.01, "fades from the new full amount");
    }

    fn hurt(bone: usize, level: i8) -> [i8; BONES] {
        let mut l = [-1; BONES];
        l[bone] = level;
        l
    }

    #[test]
    fn an_injury_dirties_in_a_hundred_ticks_and_fades_after_the_bail() {
        let t = Tuning::default();
        let mut d = Dirt::default();
        for _ in 0..50 {
            d.tick(Some(&hurt(6, 0)), &t, 1.0);
        }
        assert!((d.amount(&t) - 127.0 / 255.0).abs() < 1e-6);
        for _ in 0..500 {
            d.tick(Some(&hurt(6, 0)), &t, 1.0);
        }
        assert_eq!(d.amount(&t), 1.0, "no fade during the bail");
        for _ in 0..5000 {
            d.tick(None, &t, 1.0);
        }
        assert!((d.amount(&t) - 0.5).abs() < 0.01);
        for _ in 0..5100 {
            d.tick(None, &t, 1.0);
        }
        assert_eq!(d, Dirt::default());
    }

    #[test]
    fn a_rise_finishes_after_the_bail_and_only_a_worse_injury_starts_another() {
        let t = Tuning::default();
        let mut d = Dirt::default();
        d.tick(Some(&hurt(23, 2)), &t, 1.0);
        for _ in 0..99 {
            d.tick(None, &t, 1.0);
        }
        assert_eq!(d.amount(&t), 1.0);
        for _ in 0..1000 {
            d.tick(None, &t, 1.0);
        }
        d.tick(Some(&hurt(23, 2)), &t, 1.0);
        let same = d.amount(&t);
        d.tick(Some(&hurt(23, 2)), &t, 1.0);
        assert_eq!(d.amount(&t), same);
        d.tick(Some(&hurt(23, 3)), &t, 20.0);
        assert_eq!(d.amount(&t), 1.0);
    }

    #[test]
    fn the_ignored_bones_leave_no_dirt_and_a_clear_is_clean() {
        let t = Tuning::default();
        let mut d = Dirt::default();
        for bone in [0, 1, 14, 15, 18, 19] {
            d.tick(Some(&hurt(bone, 5)), &t, 10.0);
        }
        assert_eq!(d.amount(&t), 0.0);
        d.tick(Some(&hurt(2, 1)), &t, 10.0);
        assert!(d.amount(&t) > 0.0);
        d.clear();
        assert_eq!(d.amount(&t), 0.0);
    }
}
