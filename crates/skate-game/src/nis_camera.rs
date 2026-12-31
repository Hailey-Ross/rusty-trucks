//! The camera takes' lens, time scale, shake, exposure and roll channels, for cutscenes and the Trick Guide demo
//! (doc 43 "Cutscene camera channels", "Exposure and picture roll", "Highlight reel and Trick Guide takes", "Win scenes and the photo flash").
use bevy::prelude::*;
use skate_core::replay_edit::shake::{ShakeClips, ShakeLevel, sample, to_view, view_gain};
use skate_data::ice_camera::{ColourAt, FreezePoint, LaneKeys, PHOTO_FREEZE, TakeLens, TakeScanline, TakeShake, TakeTimeScale, take_lens, take_scanline, take_shake,
    take_time_scale, take_tonemap};

/// CLIPPING_NEAR's default: the near clip of a take without a Lens group.
pub(crate) const TAKE_NEAR: f32 = 0.05;
/// FREEZE_CMD values that set the scene time (8267F168): to FREEZE_TIME / 30 s, and to 0.
const SEEK: u32 = 7;
const REWIND: u32 = 9;

/// Retail's constants as defaults (a mod may change them).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub(crate) struct NisCameraTuning {
    /// The scene clock's slowest and fastest rate (828F1B38: 0.01 and 1).
    pub slowest: f32,
    pub fastest: f32,
    /// The view angle whose half has the sine the shake's strength is measured against (828F2410: 60 degrees).
    pub shake_view_degrees: f32,
}

impl Default for NisCameraTuning {
    fn default() -> Self {
        Self { slowest: 0.01, fastest: 1.0, shake_view_degrees: 60.0 }
    }
}

/// What the running scene's take does to the whole picture; the default (nothing) outside scenes.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct NisPicture {
    /// The exposure, in place of the metered one (827F0D00).
    pub exposure: Option<f32>,
    /// How far the picture is rolled up, 0..1 of its height (`postfx_uberPS`).
    pub roll: f32,
}

impl NisPicture {
    pub(crate) fn show(self, world: &mut World) {
        if let Some(mut now) = world.get_resource_mut::<Self>() {
            if *now != self {
                if (now.exposure.is_some(), now.roll != 0.0) != (self.exposure.is_some(), self.roll != 0.0) {
                    info!("NIS_PICTURE {self:?}");
                }
                *now = self;
            }
        }
    }
}

/// Puts a take's near clip on the camera, keeping the camera's own in `rest`; None puts that one back.
pub(crate) fn hold_near(camera: &mut PerspectiveProjection, take: Option<f32>, rest: &mut Option<f32>) {
    match take {
        Some(near) => {
            rest.get_or_insert(camera.near);
            camera.near = near;
        }
        None => {
            if let Some(near) = rest.take() {
                camera.near = near;
            }
        }
    }
}

/// The scene time (seconds) a take's points set as the take goes from `before` to `after` (fractions of its length).
pub(crate) fn seek(points: &[FreezePoint], before: f32, after: f32) -> Option<f32> {
    points.iter().filter(|p| before < p.at && p.at <= after).find_map(|p| match p.command {
        SEEK => Some(p.frames as f32 / 30.0),
        REWIND => Some(0.0),
        _ => None,
    })
}

/// The points a take passes from `from` to `to` (seconds of its `length`).
pub(crate) fn passed(points: &[FreezePoint], length: f32, from: f32, to: f32) -> impl Iterator<Item = &FreezePoint> {
    points.iter().filter(move |p| from < p.at * length && p.at * length <= to)
}

/// How one value of a flash goes: to `to` in `rise` seconds, `hold`, then back in `fall`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FlashRamp {
    pub to: f32,
    pub rise: f32,
    pub hold: f32,
    pub fall: f32,
}

impl FlashRamp {
    /// The value `t` seconds after the flash (827A71D8), None once it is over. Retail measures the way back from the
    /// end of the rise, not of the hold, so a held value skips part of it and runs past `from`.
    fn at(&self, from: f32, t: f32) -> Option<f32> {
        if t < self.rise {
            Some(from + (self.to - from) * t / self.rise)
        } else if t < self.rise + self.hold {
            Some(self.to)
        } else if t < self.rise + self.hold + self.fall {
            Some(self.to + (from - self.to) * (t - self.rise) / self.fall)
        } else {
            None
        }
    }
}

/// A flash's brightness, contrast and saturation.
pub(crate) type FlashLook = [FlashRamp; 3];

/// The two flashes, retail's as defaults (a mod may change them).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub(crate) struct NisFlashTuning {
    /// At a photo shot (8267F778).
    pub photo: FlashLook,
    /// When a take starts over (8267F860).
    pub restart: FlashLook,
}

impl Default for NisFlashTuning {
    fn default() -> Self {
        let ramp = |to, hold, fall| FlashRamp { to, rise: 0.0, hold, fall };
        Self {
            photo: [ramp(1.0, 0.0, 0.2), ramp(2.0, 0.0, 0.4), ramp(-1.0, 0.5, 1.0)],
            restart: [ramp(0.5, 0.0, 0.2), ramp(1.2, 0.0, 0.4), ramp(-1.0, 0.3, 1.0)],
        }
    }
}

impl NisFlashTuning {
    /// The flash of a FREEZE_CMD value.
    pub(crate) fn of(&self, command: u32) -> Option<FlashLook> {
        match command {
            PHOTO_FREEZE => Some(self.photo),
            REWIND => Some(self.restart),
            _ => None,
        }
    }
}

/// Brightness, contrast and saturation where no lane sets them, and the contrast midpoint (827A73C8).
const REST: [f32; 3] = [0.0, 1.0, 0.0];
const REST_MIDPOINT: f32 = 0.5;

/// The running flash: per value its ramp, where it started from and its seconds.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct NisFlash([Option<(FlashRamp, f32, f32)>; 3]);

impl NisFlash {
    pub(crate) fn active(&self) -> bool {
        *self != Self::default()
    }

    /// Starts a flash over the colors shown now; a value still in a flash goes back to where that one began.
    pub(crate) fn fire(&mut self, look: &FlashLook, now: &ColourAt) {
        let shown = [now.brightness.map(|b| b[0]), now.contrast.map(|c| c.0[0]), now.saturation];
        for (i, running) in self.0.iter_mut().enumerate() {
            let from = running.map_or(shown[i].unwrap_or(REST[i]), |r| r.1);
            *running = Some((look[i], from, 0.0));
        }
    }

    pub(crate) fn advance(&mut self, dt: f32) {
        for running in &mut self.0 {
            if let Some((ramp, from, t)) = running {
                *t += dt;
                if ramp.at(*from, *t).is_none() {
                    *running = None;
                }
            }
        }
    }

    /// The take's colors with the running ramps in their place, both bands alike (827A7298, 82678F88).
    pub(crate) fn over(&self, mut colour: ColourAt) -> ColourAt {
        let [brightness, contrast, saturation] = self.0.map(|r| r.and_then(|(ramp, from, t)| ramp.at(from, t)));
        if let Some(v) = brightness {
            colour.brightness = Some([v; 2]);
        }
        if let Some(v) = contrast {
            colour.contrast = Some(([v; 2], colour.contrast.map_or([REST_MIDPOINT; 2], |c| c.1)));
        }
        if saturation.is_some() {
            colour.saturation = saturation;
        }
        colour
    }
}

/// The flash runs on real time, held scene or not (8279E350).
pub(crate) fn run_flash(time: Res<Time>, mut flash: ResMut<NisFlash>) {
    if flash.active() {
        flash.advance(time.delta_secs());
    }
}

/// Per take of the running scene.
#[derive(Default)]
pub(crate) struct Channels {
    lens: Vec<Option<TakeLens>>,
    time_scale: Vec<Option<TakeTimeScale>>,
    shake: Vec<Option<TakeShake>>,
    tonemap: Vec<Option<LaneKeys>>,
    scanline: Vec<Option<TakeScanline>>,
}

pub(crate) fn of<T>(takes: &[Option<T>], take: usize) -> Option<&T> {
    takes.get(take)?.as_ref()
}

impl Channels {
    pub(crate) fn read(ice: &[u8], scene: u32) -> Self {
        Self {
            lens: take_lens(ice, scene).unwrap_or_default(),
            time_scale: take_time_scale(ice, scene).unwrap_or_default(),
            shake: take_shake(ice, scene).unwrap_or_default(),
            tonemap: take_tonemap(ice, scene).unwrap_or_default(),
            scanline: take_scanline(ice, scene).unwrap_or_default(),
        }
    }

    /// The lens (mm) that replaces the take's own at take time `t`.
    pub(crate) fn lens_mm(&self, take: usize, t: f32) -> Option<f32> {
        of(&self.lens, take)?.lens_mm(t)
    }

    /// The near clip distance (None: the take has no Lens group).
    pub(crate) fn near(&self, take: usize, t: f32) -> Option<f32> {
        of(&self.lens, take)?.near(t)
    }

    /// The exposure and the roll at take time `t`; an exposure of 0 leaves the metered one (827F0D00).
    pub(crate) fn picture(&self, take: usize, t: f32) -> NisPicture {
        NisPicture {
            exposure: of(&self.tonemap, take).and_then(|k| k.at(t)).map(|[v]| v).filter(|v| *v > 0.0),
            roll: of(&self.scanline, take).and_then(|s| s.roll(t)).unwrap_or(0.0),
        }
    }

    /// The scene clock's rate at take time `t` (1 without keys).
    pub(crate) fn rate(&self, take: usize, t: f32, tuning: &NisCameraTuning) -> f32 {
        of(&self.time_scale, take).and_then(|s| s.percent(t)).map_or(1.0, |p| (p * 0.01).max(tuning.slowest).min(tuning.fastest))
    }

    /// The shake at take time `t`, multiplied into the camera as the replay's; `fov` is the angle of the take's own
    /// lens.
    pub(crate) fn shake(&self, take: usize, t: f32, fov: f32, clips: &ShakeClips, tuning: &NisCameraTuning) -> Option<Transform> {
        let (clip, amplitude, frequency) = of(&self.shake, take)?.at(t)?;
        let gain = view_gain(fov, tuning.shake_view_degrees.to_radians());
        let level = ShakeLevel { clip: clip as usize, amplitude: amplitude * gain, frequency };
        let (q, p) = to_view(sample(clips, Some(level), f64::from(t))?);
        Some(Transform::from_translation(Vec3::from_array(p)).with_rotation(Quat::from_array(q).normalize()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skate_core::camera_track::{CameraKey, CameraSegment, CameraTrack};
    use skate_data::ice_camera::OverrideKeys;

    fn keys(a: f32, b: f32) -> OverrideKeys {
        let key = CameraKey { eye: [a, 0.0, 0.0], look: [b, 0.0, 0.0], ..Default::default() };
        let flat = CameraSegment { cubic_eye: false, cubic_look: false, ..Default::default() };
        OverrideKeys { on: vec![true], keys: CameraTrack { length: 10.0, keys: vec![key; 2], segments: vec![flat],
            bounds: vec![0.0, 10.0], records: vec![0] } }
    }

    #[test]
    fn a_take_without_the_groups_changes_nothing() {
        let (c, tuning) = (Channels { lens: vec![None], time_scale: vec![None], shake: vec![None], tonemap: vec![None], scanline: vec![None] }, NisCameraTuning::default());
        for take in [0, 7] {
            assert_eq!((c.lens_mm(take, 1.0), c.near(take, 1.0), c.rate(take, 1.0, &tuning)), (None, None, 1.0));
            assert!(c.shake(take, 1.0, 1.0, &ShakeClips::default(), &tuning).is_none());
            assert_eq!(c.picture(take, 1.0), NisPicture::default());
        }
    }

    #[test]
    fn a_take_sets_the_exposure_above_zero_and_rolls_the_picture() {
        let lane = |on, a: f32, b: f32| vec![Some(LaneKeys::linear(&[0.0, 10.0], &[0], &[on], vec![vec![a, b]]))];
        let c = Channels { tonemap: lane(1, 0.0, 2.0), scanline: vec![Some(TakeScanline { keys: keys(1.25, 0.0) })], ..Default::default() };
        assert_eq!(c.picture(0, 0.0), NisPicture { exposure: None, roll: 0.25 });
        assert!((c.picture(0, 5.0).exposure.unwrap() - 1.0).abs() < 1e-5);
        assert_eq!(Channels { tonemap: lane(0, 1.0, 1.0), ..Default::default() }.picture(0, 5.0), NisPicture::default());
    }

    #[test]
    fn the_picture_goes_back_with_the_scene() {
        let mut world = World::new();
        NisPicture { exposure: Some(1.0), roll: 0.5 }.show(&mut world);
        assert!(world.get_resource::<NisPicture>().is_none());
        world.init_resource::<NisPicture>();
        NisPicture { exposure: Some(1.0), roll: 0.5 }.show(&mut world);
        assert_eq!(world.resource::<NisPicture>().exposure, Some(1.0));
        NisPicture::default().show(&mut world);
        assert_eq!(*world.resource::<NisPicture>(), NisPicture::default());
    }

    #[test]
    fn a_takes_near_clip_goes_back() {
        let (mut p, mut rest) = (PerspectiveProjection { near: 0.1, ..Default::default() }, None);
        hold_near(&mut p, None, &mut rest);
        assert_eq!((p.near, rest), (0.1, None));
        hold_near(&mut p, Some(TAKE_NEAR), &mut rest);
        hold_near(&mut p, Some(2.0), &mut rest);
        assert_eq!((p.near, rest), (2.0, Some(0.1)));
        hold_near(&mut p, None, &mut rest);
        assert_eq!((p.near, rest), (0.1, None));
    }

    #[test]
    fn a_passed_point_sets_the_scene_time() {
        let point = |at, command, frames| FreezePoint { at, command, frames };
        let points = [point(0.5, 8, 0), point(0.75, SEEK, 15), point(0.9, REWIND, 0)];
        assert_eq!(seek(&points, 0.0, 0.6), None, "8 does not move the time");
        assert_eq!(seek(&points, 0.6, 0.75), Some(0.5));
        assert_eq!(seek(&points, 0.75, 0.95), Some(0.0));
        assert_eq!(seek(&points, 0.9, 1.0), None);
    }

    #[test]
    fn points_are_passed_once_in_seconds() {
        let points = [0.0, 0.5, 1.0].map(|at| FreezePoint { at, command: 3, frames: 30 });
        let at = |from, to| passed(&points, 10.0, from, to).map(|p| p.at).collect::<Vec<_>>();
        assert_eq!(at(-1.0, 0.1), [0.0]);
        assert_eq!(at(0.1, 5.0), [0.5]);
        assert_eq!(at(5.0, 5.0), [0.0; 0], "held on the point");
        assert_eq!(at(4.0, 11.0), [0.5, 1.0]);
    }

    #[test]
    fn a_photo_flash_is_white_and_gray_and_fades_back() {
        let tuning = NisFlashTuning::default();
        let mut flash = NisFlash::default();
        let plain = ColourAt::default();
        assert_eq!(flash.over(plain), plain);
        flash.fire(&tuning.of(PHOTO_FREEZE).unwrap(), &plain);
        let c = flash.over(plain);
        assert_eq!((c.brightness, c.contrast, c.saturation), (Some([1.0; 2]), Some(([2.0; 2], [0.5; 2])), Some(-1.0)));
        flash.advance(0.1);
        let c = flash.over(plain);
        assert!((c.brightness.unwrap()[0] - 0.5).abs() < 1e-5 && (c.contrast.unwrap().0[0] - 1.75).abs() < 1e-5);
        assert_eq!(c.saturation, Some(-1.0), "held");
        flash.advance(0.15);
        assert_eq!(flash.over(plain).brightness, None);
        flash.advance(0.5);
        assert!((flash.over(plain).saturation.unwrap() + 0.25).abs() < 1e-5, "0.75 of the way back");
        flash.advance(0.5);
        assert!((flash.over(plain).saturation.unwrap() - 0.25).abs() < 1e-5, "past the start");
        flash.advance(0.3);
        assert_eq!((flash, flash.over(plain)), (NisFlash::default(), plain));
    }

    #[test]
    fn a_second_flash_goes_back_to_the_colors_before_the_first() {
        let tuning = NisFlashTuning::default();
        let lanes = ColourAt { brightness: Some([0.2, 0.3]), contrast: Some(([1.1, 1.1], [0.4, 0.6])), saturation: Some(0.1), tint: None };
        let mut flash = NisFlash::default();
        flash.fire(&tuning.photo, &lanes);
        assert_eq!(flash.over(lanes).contrast, Some(([2.0; 2], [0.4, 0.6])), "the midpoint stays the take's");
        flash.advance(0.1);
        flash.fire(&tuning.of(REWIND).unwrap(), &flash.over(lanes));
        assert_eq!(flash.0.map(|r| r.unwrap().1), [0.2, 1.1, 0.1]);
        assert_eq!(flash.over(lanes).brightness, Some([0.5; 2]));
        assert_eq!(tuning.of(SEEK), None);
    }

    #[test]
    fn the_scene_clock_keeps_to_its_range() {
        let tuning = NisCameraTuning::default();
        for (percent, rate) in [(0.0, 0.01), (30.0, 0.3), (100.0, 1.0), (120.0, 1.0)] {
            let c = Channels { time_scale: vec![Some(TakeTimeScale { keys: keys(percent, 0.0) })], ..Default::default() };
            assert!((c.rate(0, 2.0, &tuning) - rate).abs() < 1e-6, "{percent}");
        }
    }

    #[test]
    fn a_shake_moves_in_the_cameras_axes_and_grows_with_the_view_angle() {
        let c = Channels { shake: vec![Some(TakeShake { kinds: vec![1], keys: keys(1.0, 1.0) })], ..Default::default() };
        let clip = |k: [f32; 6]| ShakeClips { key_rate: 30.0, clips: vec![Vec::new(), vec![k; 2]] };
        let at = |k, fov: f32| c.shake(0, 0.0, fov.to_radians(), &clip(k), &NisCameraTuning::default()).unwrap();
        let t = at([0.0, 0.0, 0.0, 0.1, 0.2, 0.3], 60.0);
        assert!((t.translation - Vec3::new(0.1, 0.2, 0.3)).length() < 1e-5, "{t:?}");
        assert!((at([0.0, 0.0, 0.0, 0.1, 0.0, 0.0], 180.0).translation.x - 0.2).abs() < 1e-5);
        for (axis, key) in [(Vec3::X, 0), (Vec3::Y, 1), (Vec3::Z, 2)] {
            let mut k = [0.0; 6];
            k[key] = 0.05;
            let r = at(k, 60.0).rotation.to_scaled_axis();
            assert!(r.dot(axis) < -0.09 && r.reject_from(axis).length() < 1e-5, "{key}: {r:?}");
        }
    }
}
