//! ICE camera tracks from the disc (scene.big `ice_%03d.bin`, 82827EB0), little-endian.
//! Layout and gaps: docs/hails-additions/31-retail-menus.md#ice-camera-file
use skate_core::camera_track::{CameraKey, CameraSegment, CameraSpace, CameraTrack};

/// The Trick Guide's ViewScene scene hash (miscboot.big scene_000.bin record #254).
pub const VIEW_SCENE: u32 = 0x7F29_8808;
const GROUPS: usize = 37;
const VALUES: usize = 168;

/// The ICE element table in id order (sub_82903840): (name, key group, one value per segment instead of per key,
/// bits). It fixes where every element's values sit in a record, so the whole table is needed to reach ids 87+.
pub const ELEMENTS: [(&str, u8, bool, u32); 148] = [
    ("EYE_X", 0, false, 32), ("EYE_Y", 0, false, 32), ("EYE_Z", 0, false, 32), ("LOOK_X", 0, false, 32),
    ("LOOK_Y", 0, false, 32), ("LOOK_Z", 0, false, 32), ("DUTCH", 0, false, 10), ("TANGENT_EYE", 0, false, 6),
    ("TANGENT_LOOK", 0, false, 6), ("LENS_LENGTH", 0, false, 9), ("LENS_LENGTH_AUX", 1, false, 9),
    ("NEAR_CLIP", 1, false, 12), ("TANGENT_LENS", 1, false, 6), ("CLIPPING_FAR", 1, false, 12),
    ("CLIPPING_NEAR", 1, false, 12), ("FOCAL_DISTANCE", 2, false, 16), ("APERTURE", 2, false, 6),
    ("TANGENT_FOCUS", 2, false, 6), ("NEAR_FOCUS", 3, false, 16), ("FAR_FOCUS", 3, false, 16),
    ("BLUR_FALLOFF", 3, false, 7), ("BLUR_INTENSITY", 3, false, 7), ("TANGENT_RAWFOCUS", 3, false, 6),
    ("SHAKE_AMPLITUDE", 4, false, 7), ("SHAKE_FREQUENCY", 4, false, 7), ("TIME_SCALE", 5, false, 7),
    ("LETTERBOX", 8, false, 7), ("FADE", 9, false, 7), ("LIGHT_RIG_DIR_U", 10, false, 8),
    ("LIGHT_RIG_DIR_V", 10, false, 8), ("LIGHT_RIG_KEY_INTENSITY", 10, false, 8),
    ("LIGHT_RIG_SEC_INTENSITY", 10, false, 8), ("LIGHT_RIG_FILL_INTENSITY", 10, false, 8),
    ("LIGHT_RIG_RIM_INTENSITY", 10, false, 8), ("TONEMAP_VALUE", 11, false, 16), ("MOTION_BLUR_VALUE", 12, false, 8),
    ("BLOOM_INTENSITY", 13, false, 8), ("BLOOM_THRESHOLD", 13, false, 8), ("TANGENT_BLOOM_INTENSITY", 13, false, 6),
    ("TANGENT_BLOOM_THRESHOLD", 13, false, 6), ("NOISE_INTENSITY", 14, false, 8), ("NOISE_SCALEX", 14, false, 8),
    ("NOISE_SCALEY", 14, false, 8), ("NOISE_SCROLLRATE", 14, false, 8), ("NOISE_SCROLLX", 14, false, 8),
    ("NOISE_SCROLLY", 14, false, 8), ("FISHEYE_HORIZONTAL", 15, false, 8), ("FISHEYE_MULTIPLIER", 15, false, 8),
    ("FISHEYE_VERTICAL", 15, false, 8), ("INTERPOLATION_FAR", 16, false, 32), ("INTERPOLATION_NEAR", 16, false, 32),
    ("BRIGHTNESS_FAR", 17, false, 8), ("BRIGHTNESS_NEAR", 17, false, 8), ("CONTRAST_FAR", 18, false, 16),
    ("CONTRAST_FAR_MIDPOINT", 18, false, 8), ("CONTRAST_NEAR", 18, false, 16),
    ("CONTRAST_NEAR_MIDPOINT", 18, false, 8), ("SATURATE_FAR", 19, false, 8), ("SATURATE_NEAR", 19, false, 8),
    ("TINT_NEAR_COLOR_X", 20, false, 8), ("TINT_NEAR_COLOR_Y", 20, false, 8), ("TINT_NEAR_COLOR_Z", 20, false, 8),
    ("TINT_FAR_COLOR_X", 20, false, 8), ("TINT_FAR_COLOR_Y", 20, false, 8), ("TINT_FAR_COLOR_Z", 20, false, 8),
    ("CHARACTER_EFFECT_MASK_VALUE", 21, false, 8), ("FXMODE_VALUE", 22, false, 8),
    ("SCREEN_WIPE_VALUE", 23, false, 8), ("SHADOW_SCALE", 24, false, 16), ("SHADOW_Y_OFFSET", 24, false, 16),
    ("SHADOW_Z_OFFSET", 24, false, 16), ("SHADOW_X_OFFSET", 24, false, 16), ("SHADOW_BIAS", 25, false, 32),
    ("SHADOW_PRECISION", 26, false, 32), ("SCANLINE_Y_OFFSET", 27, false, 16), ("TANGENT_SCANLINE", 27, false, 6),
    ("RADIALBLUR", 28, false, 8), ("TANGENT_RADIALBLUR", 28, false, 6), ("SUN_DIRECTION_X", 29, false, 16),
    ("SUN_DIRECTION_Y", 29, false, 16), ("SUN_DIRECTION_Z", 29, false, 16), ("SHAKE_QUAT_X", 36, false, 16),
    ("SHAKE_QUAT_Y", 36, false, 16), ("SHAKE_QUAT_Z", 36, false, 16), ("SHAKE_POS_X", 36, false, 16),
    ("SHAKE_POS_Y", 36, false, 16), ("SHAKE_POS_Z", 36, false, 16), ("CUBIC_EYE", 0, true, 1),
    ("CUBIC_LOOK", 0, true, 1), ("SPACE_EYE", 0, true, 3), ("SPACE_LOOK", 0, true, 3), ("AVATAR_EYE", 0, true, 5),
    ("AVATAR_LOOK", 0, true, 5), ("AVATAR_ORBIT", 0, true, 5), ("AVOID_DYNAMIC_OBJECTS", 0, true, 1),
    ("AVOID_STATIC_OBJECTS", 0, true, 1), ("PLAYER_SPACE_LOCK_TO_RENDER_OBJECT", 0, true, 1),
    ("PLAYER_SPACE_NOROLL", 0, true, 1), ("PLAYER_SPACE_LAG", 0, true, 1), ("PLAYER_SPACE_BUNGEE", 0, true, 1),
    ("CUBIC_LENS", 1, true, 1), ("LENS_OVERRIDE", 1, true, 1), ("LENS_USE_DYNAMIC", 1, true, 1),
    ("CUBIC_FOCUS", 2, true, 1), ("CUBIC_RAWFOCUS", 3, true, 1), ("RAWFOCUS_OVERRIDE", 3, true, 1),
    ("RAWFOCUS_RELATIVE", 3, true, 1), ("SHAKE_TYPE", 4, true, 5), ("EVENT_TAG", 6, true, 32),
    ("OVERLAY", 7, true, 16), ("FADE_TO_COLOR", 9, true, 3), ("TONEMAP_OVERRIDE", 11, true, 1),
    ("MOTION_BLUR_OVERRIDE", 12, true, 1), ("MOTION_BLUR_OBJECTAPPLY", 12, true, 1), ("BLOOM_OVERRIDE", 13, true, 1),
    ("CUBIC_BLOOM_INTENSITY", 13, true, 1), ("CUBIC_BLOOM_THRESHOLD", 13, true, 1), ("FISHEYE_OVERRIDE", 15, true, 1),
    ("NEAR_FAR_OVERRIDE", 16, true, 1), ("BRIGHTNESS_OVERRIDE", 17, true, 1), ("CONTRAST_OVERRIDE", 18, true, 1),
    ("SATURATE_OVERRIDE", 19, true, 1), ("TINT_NEAR_NEGATIVE", 20, true, 1), ("TINT_FAR_NEGATIVE", 20, true, 1),
    ("TINT_OVERRIDE", 20, true, 1), ("CHARACTER_EFFECT_MASK_OVERRIDE", 21, true, 1), ("FXMODE", 22, true, 4),
    ("SHADOW_OVERRIDE", 24, true, 1), ("SHADOW_PRECISION_OVERRIDE", 26, true, 1), ("SCANLINE_OVERRIDE", 27, true, 1),
    ("CUBIC_SCANLINE", 27, true, 1), ("RADIALBLUR_OVERRIDE", 28, true, 1), ("CUBIC_RADIALBLUR", 28, true, 1),
    ("SUN_DIRECTION_OVERRIDE", 29, true, 1), ("AUDIO_EFFECT_CMD", 30, true, 2), ("AUDIO_EFFECT_ID", 30, true, 32),
    ("AUDIO_MUSIC_CMD", 31, true, 2), ("AUDIO_MUSIC_ID", 31, true, 32), ("AUDIO_SPEECH_CMD", 32, true, 2),
    ("AUDIO_SPEECH_ID", 32, true, 32), ("AUDIO_SPEECH_CHARACTER", 32, true, 8), ("AUDIO_POST_CMD", 33, true, 2),
    ("AUDIO_POST_ID", 33, true, 32), ("FREEZE_CMD", 34, true, 4), ("FREEZE_TIME", 34, true, 16),
    ("TAKE_START", 35, true, 16), ("TAKE_NUMBER", 35, true, 6), ("CONTAINS_SUBTAKE", 35, true, 1),
];

/// Element ids read here.
const DUTCH: usize = 6;
const CUBIC_EYE: usize = 87;
/// DUTCH, TANGENT_EYE, TANGENT_LOOK, LENS_LENGTH (ids 6..9).
const QUANTISED: [Range; 4] = [(0.0, -0.25, 0.25), (1.0, 0.0, 8.0), (1.0, 0.0, 8.0), (24.0, 10.0, 500.0)];

fn u16_at(b: &[u8], at: usize) -> Result<u16, String> {
    b.get(at..at + 2).map(|s| u16::from_le_bytes([s[0], s[1]])).ok_or_else(|| format!("truncated at {at:#x}"))
}
fn u32_at(b: &[u8], at: usize) -> Result<u32, String> {
    b.get(at..at + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])).ok_or_else(|| format!("truncated at {at:#x}"))
}
fn f32_at(b: &[u8], at: usize) -> Result<f32, String> {
    u32_at(b, at).map(f32::from_bits)
}

/// `count` values of `bits` each, MSB first.
fn bit_values(b: &[u8], at: usize, bits: u32, count: usize) -> Result<Vec<u32>, String> {
    (0..count).map(|i| {
        let mut v = 0u32;
        for bit in 0..bits as usize {
            let n = i * bits as usize + bit;
            let byte = *b.get(at + n / 8).ok_or_else(|| format!("truncated bit stream at {at:#x}"))?;
            v = (v << 1) | u32::from(byte >> (7 - n % 8) & 1);
        }
        Ok(v)
    }).collect()
}

/// The record at `s` and the offset just past its values.
fn track(b: &[u8], s: usize) -> Result<(CameraTrack, usize), String> {
    let length = f32_at(b, s + 12)?;
    let pairs: Vec<(usize, usize)> = (0..GROUPS)
        .map(|k| Ok((u16_at(b, s + 20 + 4 * k)? as usize, u16_at(b, s + 22 + 4 * k)? as usize)))
        .collect::<Result<_, String>>()?;
    let n2: usize = pairs.iter().map(|(seg, _)| seg.saturating_sub(2)).sum();
    let n1: usize = pairs.iter().map(|(seg, _)| seg.saturating_sub(1)).sum();
    let times_at = s + ((2 * n2 + VALUES + 1) & !1);
    let values_at = s + ((times_at - s + 2 * n1 + 3) & !3);
    // Where each element's values start.
    let mut offsets = [0usize; ELEMENTS.len()];
    let mut end = values_at;
    for (id, &(_, group, per_segment, bits)) in ELEMENTS.iter().enumerate() {
        offsets[id] = end;
        let (segments, keys) = pairs[group as usize];
        end += ((bits as usize * if per_segment { segments } else { keys } + 31) >> 3) & !3;
    }
    let (segments, keys) = pairs[0];
    if keys == 0 {
        return Ok((CameraTrack { length, ..Default::default() }, end));
    }
    // Research b404: segment k spans KeyTime(k)..KeyTime(k + 1) (82C87B28: 0 at k = 0, 1 at k >= segments, else
    // the interior u16 k - 1, fractions of the length); it blends records map(k), map(k) + 1 (82C87AD8: segment 0
    // -> record 0, the last -> keys - 2, else the u16 map entry k - 1 right after the header). Group 0 comes first in
    // both lists.
    let mut bounds = vec![0.0];
    for i in 0..segments.saturating_sub(1) {
        bounds.push(u16_at(b, times_at + 2 * i)? as f32 / 65535.0 * length);
    }
    bounds.push(length);
    let mut records = Vec::with_capacity(segments);
    for k in 0..segments {
        records.push(match k {
            0 => 0,
            _ if k + 1 == segments => keys.saturating_sub(2),
            _ => u16_at(b, s + VALUES + 2 * (k - 1))? as usize,
        });
    }
    // Each record's time: the start of the first segment that blends from it, else the end of the one blending to it.
    let mut times = vec![length; keys];
    for (k, &r) in records.iter().enumerate().rev() {
        if r + 1 < keys {
            times[r + 1] = times[r + 1].min(bounds[k + 1]);
            times[r] = times[r].min(bounds[k]);
        }
    }
    let channel = |c: usize, k: usize| f32_at(b, offsets[c] + 4 * k);
    let quantised = |q: usize| -> Result<Vec<f32>, String> {
        let bits = ELEMENTS[DUTCH + q].3;
        Ok(bit_values(b, offsets[DUTCH + q], bits, keys)?.iter()
            .map(|&r| decode_key(r, bits, QUANTISED[q])).collect())
    };
    let [dutch, tangent_eye, tangent_look, lens] = [0, 1, 2, 3].map(quantised);
    let (dutch, tangent_eye, tangent_look, lens) = (dutch?, tangent_eye?, tangent_look?, lens?);
    // Group 0's per-segment ints, ids 87..92 (min 0, so the raw value).
    let per_segment = |id: usize| bit_values(b, offsets[id], ELEMENTS[id].3, segments);
    let [cubic_eye, cubic_look, space_eye, space_look, avatar_eye, avatar_look] =
        [0, 1, 2, 3, 4, 5].map(|i| per_segment(CUBIC_EYE + i));
    let (cubic_eye, cubic_look, space_eye, space_look, avatar_eye, avatar_look) =
        (cubic_eye?, cubic_look?, space_eye?, space_look?, avatar_eye?, avatar_look?);
    let bungee = per_segment(CUBIC_EYE + 12)?;
    let mut out = Vec::with_capacity(keys);
    for k in 0..keys {
        out.push(CameraKey {
            time: times[k],
            eye: [channel(0, k)?, channel(1, k)?, channel(2, k)?],
            look: [channel(3, k)?, channel(4, k)?, channel(5, k)?],
            dutch: dutch[k],
            tangent_eye: tangent_eye[k],
            tangent_look: tangent_look[k],
            lens_mm: lens[k],
        });
    }
    let segments: Vec<CameraSegment> = (0..segments).map(|i| CameraSegment {
        cubic_eye: cubic_eye[i] != 0,
        cubic_look: cubic_look[i] != 0,
        eye_space: CameraSpace { mode: space_eye[i] as u8, avatar: avatar_eye[i] as u8 },
        look_space: CameraSpace { mode: space_look[i] as u8, avatar: avatar_look[i] as u8 },
        bungee: bungee[i] != 0,
    }).collect();
    let valid = segments.len() == records.len() && records.iter().all(|&r| r + 1 < keys)
        && bounds.windows(2).all(|w| w[0] <= w[1]);
    let (bounds, records) = if valid { (bounds, records) } else { (Vec::new(), Vec::new()) };
    Ok((CameraTrack { length, keys: out, segments, bounds, records }, end))
}

/// A scene's camera cuts (doc 43 "NIS scenes"): the track whose group 35 holds TAKE_START / TAKE_NUMBER (a track
/// without camera keys) lists, per segment, the scene time (TAKE_START / 65535 * length) at which the camera
/// switches to take (track) TAKE_NUMBER [data; meaning inferred from the takes' own keys]. The last segment is
/// empty (0, 0). Sorted by time; empty when the scene has no cut list.
pub fn scene_cuts(b: &[u8], scene_hash: u32) -> Result<Vec<(f32, usize)>, String> {
    let tracks = scene_tracks(b, scene_hash)?;
    let starts = raw_element(b, scene_hash, "TAKE_START")?;
    let numbers = raw_element(b, scene_hash, "TAKE_NUMBER")?;
    let Some(i) = starts.iter().position(|(_, _, v)| !v.is_empty()) else { return Ok(Vec::new()) };
    let length = tracks[i].length;
    let mut cuts: Vec<(f32, usize)> = starts[i].2.iter().zip(&numbers[i].2)
        .filter(|&(&s, &n)| s != 0 || n != 0)
        .map(|(&s, &n)| (s as f32 / 65535.0 * length, n as usize)).collect();
    cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(cuts)
}

/// One shot of a scene's edit: from edit time `start`, take `take` and the actors play from scene time `source`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub start: f32,
    pub source: f32,
    pub take: usize,
}

/// A scene's edit (doc 43 "NIS scenes"): the cut track's segments, each at its own key time, show take TAKE_NUMBER
/// from scene time TAKE_START; the empty last segment (0, 0) ends the edit. Matches the retail tut_sksc_01 intro
/// (RPCS3 footage, five shots in ~11.4 s of a 22.3 s scene). None: no cut track (the scene plays straight through).
pub fn scene_edit(b: &[u8], scene_hash: u32) -> Result<Option<(Vec<Shot>, f32)>, String> {
    let tracks = scene_tracks(b, scene_hash)?;
    let starts = raw_element(b, scene_hash, "TAKE_START")?;
    let numbers = raw_element(b, scene_hash, "TAKE_NUMBER")?;
    let Some(i) = starts.iter().position(|(_, _, v)| !v.is_empty()) else { return Ok(None) };
    let length = tracks[i].length;
    let ((segments, _), times, values) = &starts[i];
    let bound = |k: usize| match k {
        0 => 0.0,
        _ if k >= *segments => length,
        _ => times.get(k - 1).map_or(length, |&t| t as f32 / 65535.0 * length),
    };
    let mut shots = Vec::new();
    let mut end = length;
    for (k, (&s, &n)) in values.iter().zip(&numbers[i].2).enumerate() {
        if k + 1 == values.len() && s == 0 && n == 0 {
            end = bound(k);
            break;
        }
        shots.push(Shot { start: bound(k), source: s as f32 / 65535.0 * length, take: n as usize });
    }
    Ok((!shots.is_empty()).then_some((shots, end)))
}

/// The shot at edit time `t` and the scene time it shows.
pub fn edit_at(shots: &[Shot], t: f32) -> Option<(usize, f32)> {
    let s = shots.iter().rev().find(|s| s.start <= t).or(shots.first())?;
    Some((s.take, s.source + (t - s.start).max(0.0)))
}

/// The take shown at scene time `t`: the last cut at or before `t`, the first cut's take before it.
pub fn take_at(cuts: &[(f32, usize)], t: f32) -> Option<usize> {
    cuts.iter().rev().find(|c| c.0 <= t).or(cuts.first()).map(|c| c.1)
}

/// FREEZE_CMD value of a photo shot: NISMan_GetPhotoNISCount (8285F220) counts a take's points with it (research
/// b1061; the `_seq` photo scenes use 5, which it does not count).
pub const PHOTO_FREEZE: u32 = 4;

/// The keyed lanes of a group whose elements have no CUBIC / TANGENT partner (linear between keys), behind one override
/// switch per segment (doc 43 "Cutscene look channels and speech").
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LaneKeys(Vec<OverrideKeys>);

impl LaneKeys {
    /// `lanes`: per lane its value per key.
    pub fn linear(bounds: &[f32], records: &[usize], on: &[u32], lanes: Vec<Vec<f32>>) -> Self {
        Self(lanes.into_iter()
            .map(|v| OverrideKeys::from_curves(bounds.to_vec(), records.to_vec(), on, Curve::linear(v), Curve::default())).collect())
    }

    /// The lanes at take time `t` while the override is on.
    pub fn at<const N: usize>(&self, t: f32) -> Option<[f32; N]> {
        if self.0.len() != N {
            return None;
        }
        let mut out = [0.0; N];
        for (v, lane) in out.iter_mut().zip(&self.0) {
            *v = lane.sample(t)?[0];
        }
        Some(out)
    }
}

/// Per take, the group switched by `names[0]` with the lanes `names[1..]` (`ranges` in the same order).
fn linear_lanes<const N: usize>(b: &[u8], scene_hash: u32, names: [&str; N], ranges: &[Range]) -> Result<Vec<Option<LaneKeys>>, String> {
    let bits = |name: &str| ELEMENTS.iter().find(|e| e.0 == name).map_or(8, |e| e.3);
    Ok(group_keys(b, scene_hash, names)?.into_iter().map(|g| g.map(|GroupKeys { bounds, records, raw }| {
        let lanes = (1..N).zip(ranges).map(|(i, &range)| raw[i].iter().map(|&v| decode_key(v, bits(names[i]), range)).collect()).collect();
        LaneKeys::linear(&bounds, &records, &raw[0], lanes)
    })).collect())
}

/// A take's screen color keys (82678F88 brightness, 82679D70 contrast, 8267A250 saturation, 8267A840 tint; research
/// b1063 / b1064 / b1232), read over take time with [`Self::at`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TakeColour {
    /// BRIGHTNESS near, far.
    pub brightness: Option<LaneKeys>,
    /// CONTRAST near, far, then the midpoints near, far.
    pub contrast: Option<LaneKeys>,
    /// SATURATE_NEAR.
    pub saturation: Option<LaneKeys>,
    /// TINT near x, y, z, then far x, y, z.
    pub tint: Option<LaneKeys>,
}

/// A take's screen colors at one time. Each is Some only while its override switch is on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ColourAt {
    /// BRIGHTNESS (near, far): added to each band's rgb.
    pub brightness: Option<[f32; 2]>,
    /// CONTRAST (near, far) and CONTRAST_*_MIDPOINT (near, far).
    pub contrast: Option<([f32; 2], [f32; 2])>,
    /// SATURATE_NEAR (retail neutral 0; the renderer uses the near value for both bands, b380).
    pub saturation: Option<f32>,
    /// The tint (near, far) as rgb: multiplies each band's output.
    pub tint: Option<[[f32; 3]; 2]>,
}

impl TakeColour {
    pub fn at(&self, t: f32) -> ColourAt {
        ColourAt {
            brightness: self.brightness.as_ref().and_then(|k| k.at(t)),
            contrast: self.contrast.as_ref().and_then(|k| k.at(t)).map(|[near, far, mid_near, mid_far]| ([near, far], [mid_near, mid_far])),
            saturation: self.saturation.as_ref().and_then(|k| k.at(t)).map(|[s]| s),
            tint: self.tint.as_ref().and_then(|k| k.at(t)).map(|[a, b, c, d, e, f]| [tint_rgb([a, b, c]), tint_rgb([d, e, f])]),
        }
    }
}

/// A TINT color's rgb (828ED5C0, 82C872B8): (x, y) is a point on the color wheel, hue its angle from +y toward +x and
/// saturation its length up to 1; z is the HSV value.
pub fn tint_rgb([x, y, z]: [f32; 3]) -> [f32; 3] {
    let h = x.atan2(y).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU * 6.0;
    let s = x.hypot(y).min(1.0);
    let f = h - h.floor();
    let (p, q, t) = (z * (1.0 - s), z * (1.0 - f * s), z * (1.0 - (1.0 - f) * s));
    match h as u32 % 6 {
        0 => [z, t, p],
        1 => [q, z, p],
        2 => [p, z, t],
        3 => [p, q, z],
        4 => [t, p, z],
        _ => [z, p, q],
    }
}

/// (default, min, max) of an element as `sub_82903840` registers it (82C8E7C0).
type Range = (f32, f32, f32);

/// The disc's photo takes hold brightness 127, contrast 1311 and saturation 23 raw: each its default (research b1064).
const COLOUR_RANGES: [(&str, Range); 4] = [("BRIGHTNESS", (0.0, -1.0, 1.0)), ("CONTRAST", (1.0, 0.0, 50.0)),
    ("MIDPOINT", (0.5, 0.0, 1.0)), ("SATURATE", (0.0, -1.0, 10.0))];
const TINT_XY: Range = (0.0, -1.0, 1.0);
const TINT_Z: Range = (1.0, 0.0, 1.0);

/// Per take of a scene block, its color keys ([`TakeColour`]).
pub fn take_colours(b: &[u8], scene_hash: u32) -> Result<Vec<TakeColour>, String> {
    let [brightness, contrast, midpoint, saturate] = COLOUR_RANGES.map(|(_, range)| range);
    let bright = linear_lanes(b, scene_hash, ["BRIGHTNESS_OVERRIDE", "BRIGHTNESS_NEAR", "BRIGHTNESS_FAR"], &[brightness; 2])?;
    let contrasts = linear_lanes(b, scene_hash, ["CONTRAST_OVERRIDE", "CONTRAST_NEAR", "CONTRAST_FAR", "CONTRAST_NEAR_MIDPOINT",
        "CONTRAST_FAR_MIDPOINT"], &[contrast, contrast, midpoint, midpoint])?;
    let saturations = linear_lanes(b, scene_hash, ["SATURATE_OVERRIDE", "SATURATE_NEAR"], &[saturate])?;
    let tints = linear_lanes(b, scene_hash, ["TINT_OVERRIDE", "TINT_NEAR_COLOR_X", "TINT_NEAR_COLOR_Y", "TINT_NEAR_COLOR_Z",
        "TINT_FAR_COLOR_X", "TINT_FAR_COLOR_Y", "TINT_FAR_COLOR_Z"], &[TINT_XY, TINT_XY, TINT_Z, TINT_XY, TINT_XY, TINT_Z])?;
    Ok(bright.into_iter().zip(contrasts).zip(saturations).zip(tints)
        .map(|(((brightness, contrast), saturation), tint)| TakeColour { brightness, contrast, saturation, tint }).collect())
}

const SUN_XY: Range = (0.0, 0.0, 180.0);
const SUN_Z: Range = (90.0, 0.0, 180.0);
const SHADOW_SCALE: Range = (2.0, 0.1, 5.0);
const SHADOW_OFFSET: Range = (1.0, -100.0, 100.0);

/// Per take, its SUN_DIRECTION keys x, y, z in degrees (8267CD88).
pub fn take_sun(b: &[u8], scene_hash: u32) -> Result<Vec<Option<LaneKeys>>, String> {
    linear_lanes(b, scene_hash, ["SUN_DIRECTION_OVERRIDE", "SUN_DIRECTION_X", "SUN_DIRECTION_Y", "SUN_DIRECTION_Z"], &[SUN_XY, SUN_XY, SUN_Z])
}

/// Per take, its shadow keys: SHADOW_SCALE, then the offset x, y, z (8267BAA8).
pub fn take_shadow(b: &[u8], scene_hash: u32) -> Result<Vec<Option<LaneKeys>>, String> {
    linear_lanes(b, scene_hash, ["SHADOW_OVERRIDE", "SHADOW_SCALE", "SHADOW_X_OFFSET", "SHADOW_Y_OFFSET", "SHADOW_Z_OFFSET"],
        &[SHADOW_SCALE, SHADOW_OFFSET, SHADOW_OFFSET, SHADOW_OFFSET])
}

/// TONEMAP_VALUE, linear between keys.
const TONEMAP: Range = (0.0, 0.0, 4.0);

/// Per take, its TONEMAP_VALUE keys: the exposure itself while above 0 (82677F18, 827F0D00).
pub fn take_tonemap(b: &[u8], scene_hash: u32) -> Result<Vec<Option<LaneKeys>>, String> {
    linear_lanes(b, scene_hash, ["TONEMAP_OVERRIDE", "TONEMAP_VALUE"], &[TONEMAP])
}

/// SCANLINE_Y_OFFSET, in picture heights.
const SCANLINE: Range = (0.0, 0.0, 100.0);

/// A take's Scanline group (8267C628; doc 43 "Exposure and picture roll").
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TakeScanline {
    pub keys: OverrideKeys,
}

impl TakeScanline {
    /// How far the picture is rolled at take time `t` (0..1 of its height) while SCANLINE_OVERRIDE is on.
    pub fn roll(&self, t: f32) -> Option<f32> {
        self.keys.sample(t).map(|[offset, _]| offset.fract())
    }
}

/// Per take (track) of a scene block, its scanline keys when the group has any.
pub fn take_scanline(b: &[u8], scene_hash: u32) -> Result<Vec<Option<TakeScanline>>, String> {
    let takes = group_keys(b, scene_hash, ["SCANLINE_OVERRIDE", "SCANLINE_Y_OFFSET", "TANGENT_SCANLINE", "CUBIC_SCANLINE"])?;
    Ok(takes.into_iter().map(|g| g.map(|GroupKeys { bounds, records, raw: [on, offset, tangent, cubic] }| {
        let offset = Curve {
            values: offset.into_iter().map(|v| decode_key(v, 16, SCANLINE)).collect(),
            tangents: tangent.into_iter().map(|v| decode_key(v, 6, TANGENT)).collect(),
            cubic: cubic.into_iter().map(|v| v != 0).collect(),
        };
        TakeScanline { keys: OverrideKeys::from_curves(bounds, records, &on, offset, Curve::default()) }
    })).collect())
}

/// A take's Fade group (82677318).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TakeFade {
    /// FADE_TO_COLOR per segment.
    pub colours: Vec<u32>,
    /// FADE, whole percent.
    pub keys: OverrideKeys,
}

impl TakeFade {
    pub fn new(bounds: Vec<f32>, records: Vec<usize>, colours: Vec<u32>, percent: Vec<f32>) -> Self {
        let on = vec![1; colours.len()];
        Self { colours, keys: OverrideKeys::from_curves(bounds, records, &on, Curve::linear(percent), Curve::default()) }
    }

    /// (percent, FADE_TO_COLOR) at take time `t`; rounded half up as every integer element (828F0BB0).
    pub fn at(&self, t: f32) -> Option<(f32, u32)> {
        let [percent, _] = self.keys.values(t)?;
        Some(((percent + 0.5).floor(), *self.colours.get(self.keys.segment(t)?)?))
    }
}

/// Per take (track) of a scene block, its fade keys when the Fade group has any.
pub fn take_fade(b: &[u8], scene_hash: u32) -> Result<Vec<Option<TakeFade>>, String> {
    let takes = group_keys(b, scene_hash, ["FADE", "FADE_TO_COLOR"])?;
    Ok(takes.into_iter().map(|g| g.map(|GroupKeys { bounds, records, raw: [percent, colours] }|
        TakeFade::new(bounds, records, colours, percent.into_iter().map(|v| v as f32).collect()))).collect())
}

/// AUDIO_SPEECH_CMD's play command (1 only preloads the line).
pub const SPEECH_PLAY: u32 = 2;

/// One segment of a take's Speech group (8267DF58).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpeechPoint {
    /// Where the segment starts, in normalized take time 0..1.
    pub at: f32,
    pub command: u32,
    pub character: u32,
    pub id: u32,
}

/// Per take, its speech segments, those without a command included.
pub fn speech_points(b: &[u8], scene_hash: u32) -> Result<Vec<Vec<SpeechPoint>>, String> {
    let ids = raw_element(b, scene_hash, "AUDIO_SPEECH_ID")?;
    let characters = raw_element(b, scene_hash, "AUDIO_SPEECH_CHARACTER")?;
    Ok(raw_element(b, scene_hash, "AUDIO_SPEECH_CMD")?.into_iter().zip(ids).zip(characters).map(|(((_, times, commands), (_, _, ids)), (_, _, characters))| {
        commands.iter().zip(ids).zip(characters).enumerate().map(|(i, ((&command, id), character))| {
            let at = if i == 0 { 0.0 } else { f32::from(times.get(i - 1).copied().unwrap_or(u16::MAX)) / 65535.0 };
            SpeechPoint { at, command, character, id }
        }).collect()
    }).collect())
}

/// A take's depth of field at one time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TakeFocus {
    /// NEAR_FOCUS / FAR_FOCUS, 0..10000 (16 bits): the in-focus band.
    pub near: f32,
    pub far: f32,
    /// BLUR_FALLOFF / BLUR_INTENSITY, 0..1 (7 bits).
    pub falloff: f32,
    pub intensity: f32,
    /// RAWFOCUS_RELATIVE: the focus is the camera's look point instead of the band's middle.
    pub relative: bool,
}

/// NEAR_FOCUS / FAR_FOCUS and BLUR_FALLOFF / BLUR_INTENSITY.
const FOCUS: Range = (0.0, 0.0, 10000.0);
const BLUR: Range = (0.0, 0.0, 1.0);

/// A take's depth of field keys (826765C0, doc 43 "Moving focus"), read over take time with [`Self::at`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TakeFocusKeys {
    /// NEAR_FOCUS, FAR_FOCUS and BLUR_FALLOFF, BLUR_INTENSITY, switched by RAWFOCUS_OVERRIDE.
    band: OverrideKeys,
    blur: OverrideKeys,
    /// RAWFOCUS_RELATIVE per segment.
    relative: Vec<bool>,
}

impl TakeFocusKeys {
    pub fn at(&self, t: f32) -> Option<TakeFocus> {
        let ([near, far], [falloff, intensity]) = (self.band.sample(t)?, self.blur.sample(t)?);
        let relative = self.band.segment(t).and_then(|k| self.relative.get(k)).copied().unwrap_or(false);
        Some(TakeFocus { near, far, falloff, intensity, relative })
    }
}

/// The distance from the camera to its look point, when both keys sit in one space (NOT RETAIL YET: mixed spaces).
pub fn look_distance(track: &CameraTrack, t: f32) -> Option<f32> {
    let s = track.sample(t).filter(|s| s.eye_space == s.look_space)?;
    Some((0..3).map(|i| (s.eye[i] - s.look[i]).powi(2)).sum::<f32>().sqrt())
}

/// Per take of a scene block, its depth of field keys: the band blends with TANGENT / CUBIC_RAWFOCUS, the blur is linear.
pub fn take_focus(b: &[u8], scene_hash: u32) -> Result<Vec<Option<TakeFocusKeys>>, String> {
    let takes = group_keys(b, scene_hash, ["RAWFOCUS_OVERRIDE", "RAWFOCUS_RELATIVE", "NEAR_FOCUS", "FAR_FOCUS",
        "BLUR_FALLOFF", "BLUR_INTENSITY", "TANGENT_RAWFOCUS", "CUBIC_RAWFOCUS"])?;
    Ok(takes.into_iter().map(|g| g.map(|GroupKeys { bounds, records, raw: [on, relative, near, far, falloff, intensity, tangent, cubic] }| {
        let values = |raw: &[u32], bits: u32, range: Range| raw.iter().map(|&v| decode_key(v, bits, range)).collect::<Vec<_>>();
        let focus = |raw: &[u32]| Curve {
            values: values(raw, 16, FOCUS),
            tangents: tangent.iter().map(|&v| decode_key(v, 6, TANGENT)).collect(),
            cubic: cubic.iter().map(|&v| v != 0).collect(),
        };
        TakeFocusKeys {
            band: OverrideKeys::from_curves(bounds.clone(), records.clone(), &on, focus(&near), focus(&far)),
            blur: OverrideKeys::from_curves(bounds, records, &on, Curve::linear(values(&falloff, 7, BLUR)), Curve::linear(values(&intensity, 7, BLUR))),
            relative: relative.iter().map(|&v| v != 0).collect(),
        }
    })).collect())
}

/// A take's fisheye keys (research b1077): FISHEYE_OVERRIDE per segment and FISHEYE_MULTIPLIER per key of the FishEye
/// group, laid out like the camera keys (segment bounds, record map). FISHEYE_HORIZONTAL / VERTICAL are not read by
/// the post FX update (827F3D20), and every keyed scene on the disc holds them at full.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TakeFisheye {
    /// Segment k spans `bounds[k]..bounds[k + 1]` seconds of the take and blends records `records[k]`, `+ 1`.
    pub bounds: Vec<f32>,
    pub records: Vec<usize>,
    /// FISHEYE_OVERRIDE per segment.
    pub on: Vec<bool>,
    /// FISHEYE_MULTIPLIER per key, 0..1 (8 bits).
    pub multiplier: Vec<f32>,
}

/// The FishEye channel's scale of FISHEYE_MULTIPLIER into the render globals' lens strength (82679430 reads
/// 0x822F9270, 1 / 0.21): a multiplier of 0.21 is the resting strength 1.
pub const FISHEYE_MULTIPLIER_SCALE: f32 = 4.761_904_7;

impl TakeFisheye {
    /// The lens strength at take time `t` while the segment's override is on, else `None` (the resting strength 1).
    /// Between a segment's two records the multiplier blends linearly, as retail's Hermite with slope tangents
    /// (the fisheye group has no CUBIC element; research b1077).
    pub fn strength(&self, t: f32) -> Option<f32> {
        let segments = self.records.len();
        if segments == 0 || self.bounds.len() != segments + 1 {
            return None;
        }
        let k = (0..segments).find(|&k| t < self.bounds[k + 1]).unwrap_or(segments - 1);
        if !self.on.get(k).copied().unwrap_or(false) {
            return None;
        }
        let (r, span) = (self.records[k], self.bounds[k + 1] - self.bounds[k]);
        let u = if span > 1e-6 { ((t - self.bounds[k]) / span).clamp(0.0, 1.0) } else { 0.0 };
        let a = self.multiplier.get(r).copied()?;
        let b = self.multiplier.get(r + 1).copied().unwrap_or(a);
        Some((a + (b - a) * u) * FISHEYE_MULTIPLIER_SCALE)
    }
}

/// One key group of a take: its segments, laid out like the camera keys', and the raw values of the elements asked for.
struct GroupKeys<const N: usize> {
    bounds: Vec<f32>,
    records: Vec<usize>,
    raw: [Vec<u32>; N],
}

/// Per take (track) of a scene block, the group of `names` (elements of one group) when it has any keys.
fn group_keys<const N: usize>(b: &[u8], scene_hash: u32, names: [&str; N]) -> Result<Vec<Option<GroupKeys<N>>>, String> {
    let mut ids = [0usize; N];
    for (id, name) in ids.iter_mut().zip(names) {
        *id = ELEMENTS.iter().position(|e| e.0 == name).ok_or_else(|| format!("no element {name}"))?;
    }
    let group = ELEMENTS[ids[0]].1 as usize;
    let block = (0..b.len().saturating_sub(16)).step_by(4)
        .find(|&o| u32_at(b, o) == Ok(1) && u32_at(b, o + 8) == Ok(scene_hash))
        .ok_or_else(|| format!("no ICE scene block {scene_hash:#010x}"))?;
    let count = u32_at(b, block + 12)? as usize;
    let mut at = block + 16;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let s = at;
        let length = f32_at(b, s + 12)?;
        let pairs: Vec<(usize, usize)> = (0..GROUPS)
            .map(|k| Ok((u16_at(b, s + 20 + 4 * k)? as usize, u16_at(b, s + 22 + 4 * k)? as usize)))
            .collect::<Result<_, String>>()?;
        let n2: usize = pairs.iter().map(|(seg, _)| seg.saturating_sub(2)).sum();
        let n1: usize = pairs.iter().map(|(seg, _)| seg.saturating_sub(1)).sum();
        let times_at = s + ((2 * n2 + VALUES + 1) & !1);
        let values_at = s + ((times_at - s + 2 * n1 + 3) & !3);
        let (segments, keys) = pairs[group];
        if segments == 0 || keys < 2 {
            out.push(None);
            at = track(b, s)?.1;
            continue;
        }
        // Both lists run group by group: the interior key times (segments - 1 each) and the record map (segments - 2).
        let before1: usize = pairs[..group].iter().map(|(seg, _)| seg.saturating_sub(1)).sum();
        let before2: usize = pairs[..group].iter().map(|(seg, _)| seg.saturating_sub(2)).sum();
        let mut bounds = vec![0.0];
        for i in 0..segments - 1 {
            bounds.push(u16_at(b, times_at + 2 * (before1 + i))? as f32 / 65535.0 * length);
        }
        bounds.push(length);
        let records = (0..segments).map(|k| Ok(match k {
            0 => 0,
            _ if k + 1 == segments => keys - 2,
            _ => u16_at(b, s + VALUES + 2 * (before2 + k - 1))? as usize,
        })).collect::<Result<Vec<_>, String>>()?;
        let mut offset = values_at;
        let mut raw: [Vec<u32>; N] = std::array::from_fn(|_| Vec::new());
        for (i, &(_, g, per_seg, bits)) in ELEMENTS.iter().enumerate() {
            let (seg, key) = pairs[g as usize];
            let n = if per_seg { seg } else { key };
            if let Some(slot) = ids.iter().position(|&id| id == i) {
                raw[slot] = bit_values(b, offset, bits, n)?;
            }
            offset += ((bits as usize * n + 31) >> 3) & !3;
        }
        let valid = records.iter().all(|&r| r + 1 < keys) && bounds.windows(2).all(|w| w[0] <= w[1]);
        out.push(valid.then_some(GroupKeys { bounds, records, raw }));
        at = track(b, s)?.1;
    }
    Ok(out)
}

/// Per take (track) of a scene block, its fisheye keys when the FishEye group has any.
pub fn take_fisheye(b: &[u8], scene_hash: u32) -> Result<Vec<Option<TakeFisheye>>, String> {
    let takes = group_keys(b, scene_hash, ["FISHEYE_OVERRIDE", "FISHEYE_MULTIPLIER"])?;
    Ok(takes.into_iter().map(|g| g.map(|GroupKeys { bounds, records, raw: [on, multiplier] }| TakeFisheye {
        bounds,
        records,
        on: on.into_iter().map(|v| v == 1).collect(),
        multiplier: multiplier.into_iter().map(|v| decode_key(v, 8, FISHEYE_MULTIPLIER)).collect(),
    })).collect())
}

const FISHEYE_MULTIPLIER: Range = (1.0, 0.0, 1.0);
const BLOOM_THRESHOLD: Range = (1.4, -2.0, 2.0);
const BLOOM_INTENSITY: Range = (1.0, 0.0, 1.0);
const RADIALBLUR: Range = (0.0, 0.0, 1.0);
/// Every TANGENT_* element.
const TANGENT: Range = (1.0, 0.0, 8.0);
const LENS_LENGTH_AUX: Range = QUANTISED[3];
const CLIPPING_NEAR: Range = (0.05, 0.05, 100.0);
/// SHAKE_AMPLITUDE and SHAKE_FREQUENCY.
const SHAKE_LEVEL: Range = (0.0, 0.0, 1.0);

/// A float key (82C8E860, 82C8EA70): one raw step is the default exactly, with its own scale on each side.
fn decode_key(raw: u32, bits: u32, (default, min, max): Range) -> f32 {
    let q = ((1u32 << bits) - 1) as f32;
    let above = ((max - default) * q / (max - min) + 0.5).floor();
    let below = q - above;
    let d = raw as f32 - below;
    if d < 0.0 && below > 0.0 {
        default + (default - min) * d / below
    } else if d > 0.0 && above > 0.0 {
        default + (max - default) * d / above
    } else {
        default
    }
}

/// One or two keyed values and their override switch per segment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OverrideKeys {
    pub on: Vec<bool>,
    /// The values as eye x and look x of a camera track: every ICE group blends with the same Hermite (828F0990,
    /// 828F0BB0).
    pub keys: CameraTrack,
}

/// An 8 bit value's raw keys, its range, its raw tangents and its CUBIC switch per segment.
type Lane<'a> = (&'a [u32], Range, &'a [u32], &'a [u32]);

/// Decoded values per key, their tangents per key (missing: 0) and their CUBIC switch per segment (missing: linear).
#[derive(Default)]
struct Curve {
    values: Vec<f32>,
    tangents: Vec<f32>,
    cubic: Vec<bool>,
}

impl Curve {
    /// An element registered without a CUBIC / TANGENT element (65535).
    fn linear(values: Vec<f32>) -> Self {
        Self { values, ..Default::default() }
    }
}

impl OverrideKeys {
    fn new(bounds: Vec<f32>, records: Vec<usize>, on: &[u32], a: Lane, b: Lane) -> Self {
        let curve = |(raw, range, tangents, cubic): Lane| Curve {
            values: raw.iter().map(|&v| decode_key(v, 8, range)).collect(),
            tangents: tangents.iter().map(|&v| decode_key(v, 6, TANGENT)).collect(),
            cubic: cubic.iter().map(|&v| v != 0).collect(),
        };
        Self::from_curves(bounds, records, on, curve(a), curve(b))
    }

    fn from_curves(bounds: Vec<f32>, records: Vec<usize>, on: &[u32], a: Curve, b: Curve) -> Self {
        let at = |v: &[f32], k: usize| v.get(k).copied().unwrap_or(0.0);
        let keys = (0..a.values.len()).map(|k| CameraKey {
            eye: [a.values[k], 0.0, 0.0],
            look: [at(&b.values, k), 0.0, 0.0],
            tangent_eye: at(&a.tangents, k),
            tangent_look: at(&b.tangents, k),
            ..Default::default()
        }).collect();
        let segments = (0..on.len()).map(|k| CameraSegment {
            cubic_eye: a.cubic.get(k).copied().unwrap_or(false),
            cubic_look: b.cubic.get(k).copied().unwrap_or(false),
            ..Default::default()
        }).collect();
        let length = bounds.last().copied().unwrap_or(0.0);
        Self { on: on.iter().map(|&v| v != 0).collect(), keys: CameraTrack { length, keys, segments, bounds, records } }
    }

    fn segment(&self, t: f32) -> Option<usize> {
        let last = self.on.len().checked_sub(1)?;
        Some(self.keys.bounds.iter().skip(1).position(|&end| t < end).unwrap_or(last))
    }

    /// The two values at take time `t`, whatever the switch says.
    fn values(&self, t: f32) -> Option<[f32; 2]> {
        self.keys.sample(t).map(|s| [s.eye[0], s.look[0]])
    }

    fn sample(&self, t: f32) -> Option<[f32; 2]> {
        let k = self.segment(t)?;
        self.on.get(k).copied().unwrap_or(false).then(|| self.values(t)).flatten()
    }
}

/// A take's bloom and radial blur keys (doc 55 "Camera takes"; handlers 82678780 and 8267C9A0).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TakeBloom {
    pub bloom: Option<OverrideKeys>,
    pub radial: Option<OverrideKeys>,
}

impl TakeBloom {
    /// (BLOOM_THRESHOLD, BLOOM_INTENSITY) at take time `t` while BLOOM_OVERRIDE is on.
    pub fn bloom_at(&self, t: f32) -> Option<(f32, f32)> {
        self.bloom.as_ref()?.sample(t).map(|[threshold, intensity]| (threshold, intensity))
    }

    /// RADIALBLUR at take time `t` while RADIALBLUR_OVERRIDE is on.
    pub fn radial_at(&self, t: f32) -> Option<f32> {
        self.radial.as_ref()?.sample(t).map(|[amount, _]| amount)
    }
}

/// Per take (track) of a scene block, its bloom and radial blur keys.
pub fn take_bloom(b: &[u8], scene_hash: u32) -> Result<Vec<TakeBloom>, String> {
    let bloom = group_keys(b, scene_hash, ["BLOOM_OVERRIDE", "BLOOM_THRESHOLD", "TANGENT_BLOOM_THRESHOLD",
        "CUBIC_BLOOM_THRESHOLD", "BLOOM_INTENSITY", "TANGENT_BLOOM_INTENSITY", "CUBIC_BLOOM_INTENSITY"])?;
    let radial = group_keys(b, scene_hash, ["RADIALBLUR_OVERRIDE", "RADIALBLUR", "TANGENT_RADIALBLUR", "CUBIC_RADIALBLUR"])?;
    Ok(bloom.into_iter().zip(radial).map(|(bloom, radial)| TakeBloom {
        bloom: bloom.map(|GroupKeys { bounds, records, raw: [on, threshold, t_tangent, t_cubic, intensity, i_tangent, i_cubic] }| {
            OverrideKeys::new(bounds, records, &on, (&threshold, BLOOM_THRESHOLD, &t_tangent, &t_cubic),
                (&intensity, BLOOM_INTENSITY, &i_tangent, &i_cubic))
        }),
        radial: radial.map(|GroupKeys { bounds, records, raw: [on, amount, tangent, cubic] }| {
            let lane: Lane = (&amount, RADIALBLUR, &tangent, &cubic);
            OverrideKeys::new(bounds, records, &on, lane, lane)
        }),
    }).collect())
}

/// A take's Lens group (doc 43 "Cutscene camera channels"; handler 82676D48).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TakeLens {
    /// LENS_LENGTH_AUX and CLIPPING_NEAR, switched by LENS_OVERRIDE.
    pub keys: OverrideKeys,
}

impl TakeLens {
    /// The lens (mm) that replaces LENS_LENGTH at take time `t`, while LENS_OVERRIDE is on.
    pub fn lens_mm(&self, t: f32) -> Option<f32> {
        self.keys.sample(t).map(|[mm, _]| mm)
    }

    /// The near clip distance at take time `t`; LENS_OVERRIDE does not switch it.
    pub fn near(&self, t: f32) -> Option<f32> {
        self.keys.values(t).map(|[_, near]| near)
    }
}

/// Per take (track) of a scene block, its lens keys when the Lens group has any.
pub fn take_lens(b: &[u8], scene_hash: u32) -> Result<Vec<Option<TakeLens>>, String> {
    let takes = group_keys(b, scene_hash, ["LENS_OVERRIDE", "LENS_LENGTH_AUX", "TANGENT_LENS", "CUBIC_LENS", "CLIPPING_NEAR"])?;
    Ok(takes.into_iter().map(|g| g.map(|GroupKeys { bounds, records, raw: [on, aux, tangent, cubic, near] }| {
        let aux = Curve {
            values: aux.into_iter().map(|v| decode_key(v, 9, LENS_LENGTH_AUX)).collect(),
            tangents: tangent.into_iter().map(|v| decode_key(v, 6, TANGENT)).collect(),
            cubic: cubic.into_iter().map(|v| v != 0).collect(),
        };
        let near = Curve::linear(near.into_iter().map(|v| decode_key(v, 12, CLIPPING_NEAR)).collect());
        TakeLens { keys: OverrideKeys::from_curves(bounds, records, &on, aux, near) }
    })).collect())
}

/// A take's TIME_SCALE keys, whole percent (doc 43 "Cutscene camera channels"; 828F1B38).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TakeTimeScale {
    pub keys: OverrideKeys,
}

impl TakeTimeScale {
    /// The percent at take time `t`: linear between keys, rounded half up as every integer element (828F0BB0).
    pub fn percent(&self, t: f32) -> Option<f32> {
        self.keys.values(t).map(|[percent, _]| (percent + 0.5).floor())
    }
}

/// Per take (track) of a scene block, its time scale keys when the group has any.
pub fn take_time_scale(b: &[u8], scene_hash: u32) -> Result<Vec<Option<TakeTimeScale>>, String> {
    let takes = group_keys(b, scene_hash, ["TIME_SCALE"])?;
    Ok(takes.into_iter().map(|g| g.map(|GroupKeys { bounds, records, raw: [percent] }| {
        let on = vec![1; records.len()];
        let percent = Curve::linear(percent.into_iter().map(|v| v as f32).collect());
        TakeTimeScale { keys: OverrideKeys::from_curves(bounds, records, &on, percent, Curve::default()) }
    })).collect())
}

/// A take's Shake group (doc 43 "Cutscene camera channels"; 828F2410).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TakeShake {
    /// SHAKE_TYPE per segment: the shake clip, 0 for retail's noise shake.
    pub kinds: Vec<u32>,
    /// SHAKE_AMPLITUDE and SHAKE_FREQUENCY; on where the segment names a clip.
    pub keys: OverrideKeys,
}

impl TakeShake {
    /// (clip, amplitude, frequency) at take time `t`. NOT RETAIL YET: type 0 gives None (no take on the disc gives it
    /// an amplitude).
    pub fn at(&self, t: f32) -> Option<(u32, f32, f32)> {
        let [amplitude, frequency] = self.keys.sample(t)?;
        Some((*self.kinds.get(self.keys.segment(t)?)?, amplitude, frequency))
    }
}

/// Per take (track) of a scene block, its shake keys when the Shake group has any.
pub fn take_shake(b: &[u8], scene_hash: u32) -> Result<Vec<Option<TakeShake>>, String> {
    let takes = group_keys(b, scene_hash, ["SHAKE_TYPE", "SHAKE_AMPLITUDE", "SHAKE_FREQUENCY"])?;
    let level = |raw: Vec<u32>| Curve::linear(raw.into_iter().map(|v| decode_key(v, 7, SHAKE_LEVEL)).collect());
    Ok(takes.into_iter().map(|g| g.map(|GroupKeys { bounds, records, raw: [kinds, amplitude, frequency] }| TakeShake {
        keys: OverrideKeys::from_curves(bounds, records, &kinds, level(amplitude), level(frequency)),
        kinds,
    })).collect())
}

/// The camera's DOF inputs from a take (826765C0, recomp skate3_recomp.25.cpp:35017): focus = (near + far) * 0.5,
/// range = far - near, falloff * 2, clamp(intensity + photo edit, 0, 1) * 3. The scales are retail's constants.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraFocus {
    pub focus: f32,
    pub range: f32,
    pub falloff: f32,
    pub blur: f32,
}

impl TakeFocus {
    /// 82676778: a relative band is centered on the look point, `distance` from the camera.
    pub fn looking(self, distance: f32) -> Self {
        if !self.relative {
            return self;
        }
        let half = (self.far - self.near).max(0.0) * 0.5;
        Self { near: distance - half, far: distance + half, ..self }
    }

    pub fn camera(&self, photo_edit: f32) -> CameraFocus {
        CameraFocus { focus: ((self.near + self.far) * 0.5).max(0.0), range: (self.far - self.near).max(0.0), falloff: self.falloff * 2.0,
            blur: (self.intensity + photo_edit).clamp(0.0, 1.0) * 3.0 }
    }
}

/// One FREEZE_CMD point of a take (research b1061): `NIS_ApplyFreezeCmd` (8267F168) holds the NIS clock `frames` / 30 s
/// for commands 1, 3 and 4 (4 = a photo shot, which also tells the front end), stops it for 2.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FreezePoint {
    /// Normalized take time, 0..1.
    pub at: f32,
    pub command: u32,
    /// FREEZE_TIME, in 30ths of a second (float 8232BA4C).
    pub frames: u32,
}

impl FreezePoint {
    /// Seconds the NIS clock holds at this point (None: no hold).
    pub fn hold_seconds(&self) -> Option<f32> {
        matches!(self.command, 1 | 3 | PHOTO_FREEZE).then(|| self.frames as f32 / 30.0).filter(|s| *s > 0.0)
    }
}

/// Per take of a scene block, its FREEZE_CMD points with a command (0 = none). Point 0 is the take's start, the last
/// its end, the rest the group's interior times [inferred from the layout: one value per point, interior times /
/// 65535 like the camera keys].
pub fn freeze_points(b: &[u8], scene_hash: u32) -> Result<Vec<Vec<FreezePoint>>, String> {
    let frames = raw_element(b, scene_hash, "FREEZE_TIME")?;
    Ok(raw_element(b, scene_hash, "FREEZE_CMD")?.into_iter().zip(frames).map(|(((points, _), times, values), (_, _, time))| {
        values.iter().enumerate().filter(|&(_, &v)| v != 0).map(|(i, &command)| {
            let at = if i == 0 { 0.0 } else if i >= points { 1.0 } else { f32::from(times.get(i - 1).copied().unwrap_or(0)) / 65535.0 };
            FreezePoint { at, command, frames: time.get(i).copied().unwrap_or(0) }
        }).collect()
    }).collect())
}

/// One AUDIO_POST_CMD point of a take (research b1177): 8267E688 cues (1) or plays (2) the AudioSystem's SFXPost line
/// (character 99) AUDIO_POST_ID: the stingers (99_91xx) and the story NIS posts (99_6xxx).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PostEvent {
    /// Normalized take time, 0..1.
    pub at: f32,
    pub command: u32,
    pub id: u32,
}

/// Per take, its AUDIO_POST_CMD points with a command (same point layout as [`freeze_points`]).
pub fn post_events(b: &[u8], scene_hash: u32) -> Result<Vec<Vec<PostEvent>>, String> {
    let ids = raw_element(b, scene_hash, "AUDIO_POST_ID")?;
    Ok(raw_element(b, scene_hash, "AUDIO_POST_CMD")?.into_iter().zip(ids).map(|(((points, _), times, values), (_, _, id))| {
        values.iter().enumerate().filter(|&(_, &v)| v != 0).map(|(i, &command)| {
            let at = if i == 0 { 0.0 } else if i >= points { 1.0 } else { f32::from(times.get(i - 1).copied().unwrap_or(0)) / 65535.0 };
            PostEvent { at, command, id: id.get(i).copied().unwrap_or(0) }
        }).collect()
    }).collect())
}

/// One OVERLAY point of a take (82675B68, research b1224): the overlay shown from here on, 0 for none.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayPoint {
    /// Normalized take time, 0..1.
    pub at: f32,
    pub id: u32,
}

/// Overlay numbers from here on are ignored.
pub const OVERLAY_COUNT: u32 = 49;

/// Per take, its OVERLAY points (same point layout as [`freeze_points`]).
pub fn overlay_points(b: &[u8], scene_hash: u32) -> Result<Vec<Vec<OverlayPoint>>, String> {
    Ok(raw_element(b, scene_hash, "OVERLAY")?.into_iter().map(|((points, _), times, values)| {
        values.iter().enumerate().map(|(i, &id)| {
            let at = if i == 0 { 0.0 } else if i >= points { 1.0 } else { f32::from(times.get(i - 1).copied().unwrap_or(0)) / 65535.0 };
            OverlayPoint { at, id }
        }).collect()
    }).collect())
}

/// The overlay a take shows at normalized time `at`.
pub fn overlay_at(points: &[OverlayPoint], at: f32) -> u32 {
    points.iter().take_while(|p| p.at <= at).filter(|p| p.id < OVERLAY_COUNT).last().map_or(0, |p| p.id)
}

#[test]
fn an_overlay_stays_until_the_next_point() {
    let points = [(0.0, 0), (0.25, 20), (0.5, 0), (0.6, 21), (0.7, 60), (1.0, 0)].map(|(at, id)| OverlayPoint { at, id });
    assert_eq!([0.0, 0.25, 0.4, 0.5, 0.65, 0.8, 1.0].map(|t| overlay_at(&points, t)), [0, 20, 20, 0, 21, 21, 0]);
    assert_eq!(overlay_at(&[], 0.5), 0);
}

/// Per take, the times (seconds of a `length`-second scene) of its photo shots: the points NISMan_GetPhotoNISCount
/// counts ([`PHOTO_FREEZE`]).
pub fn photo_shots(b: &[u8], scene_hash: u32, length: f32) -> Result<Vec<Vec<f32>>, String> {
    Ok(freeze_points(b, scene_hash)?.into_iter()
        .map(|take| take.iter().filter(|p| p.command == PHOTO_FREEZE).map(|p| p.at * length).collect())
        .collect())
}

/// Raw values of one element per track of a scene block (research aid): per track the element's group
/// (segments, keys) pair, the group's interior time words (u16) and the element's raw bit values.
pub fn raw_element(b: &[u8], scene_hash: u32, name: &str) -> Result<Vec<((usize, usize), Vec<u16>, Vec<u32>)>, String> {
    let id = ELEMENTS.iter().position(|e| e.0 == name).ok_or_else(|| format!("no element {name}"))?;
    let (_, group, per_segment, bits) = ELEMENTS[id];
    let block = (0..b.len().saturating_sub(16)).step_by(4)
        .find(|&o| u32_at(b, o) == Ok(1) && u32_at(b, o + 8) == Ok(scene_hash))
        .ok_or_else(|| format!("no ICE scene block {scene_hash:#010x}"))?;
    let count = u32_at(b, block + 12)? as usize;
    let mut at = block + 16;
    let mut out = Vec::new();
    for _ in 0..count {
        let s = at;
        let pairs: Vec<(usize, usize)> = (0..GROUPS)
            .map(|k| Ok((u16_at(b, s + 20 + 4 * k)? as usize, u16_at(b, s + 22 + 4 * k)? as usize)))
            .collect::<Result<_, String>>()?;
        let n2: usize = pairs.iter().map(|(seg, _)| seg.saturating_sub(2)).sum();
        let n1: usize = pairs.iter().map(|(seg, _)| seg.saturating_sub(1)).sum();
        let times_at = s + ((2 * n2 + VALUES + 1) & !1);
        let values_at = s + ((times_at - s + 2 * n1 + 3) & !3);
        let before: usize = pairs[..group as usize].iter().map(|(seg, _)| seg.saturating_sub(1)).sum();
        let (seg, _) = pairs[group as usize];
        let times = (0..seg.saturating_sub(1)).map(|i| u16_at(b, times_at + 2 * (before + i))).collect::<Result<_, _>>()?;
        let mut offset = values_at;
        let mut values = Vec::new();
        for (i, &(_, g, per_seg, n)) in ELEMENTS.iter().enumerate() {
            let (segments, keys) = pairs[g as usize];
            if i == id {
                values = bit_values(b, offset, bits, if per_segment { segments } else { keys })?;
            }
            offset += ((n as usize * if per_seg { segments } else { keys } + 31) >> 3) & !3;
        }
        out.push((pairs[group as usize], times, values));
        at = track(b, s)?.1;
    }
    Ok(out)
}

/// The tracks of the scene block with `scene_hash`, in file order (track index = position).
pub fn scene_tracks(b: &[u8], scene_hash: u32) -> Result<Vec<CameraTrack>, String> {
    let block = (0..b.len().saturating_sub(16)).step_by(4)
        .find(|&o| u32_at(b, o) == Ok(1) && u32_at(b, o + 8) == Ok(scene_hash))
        .ok_or_else(|| format!("no ICE scene block {scene_hash:#010x}"))?;
    let count = u32_at(b, block + 12)? as usize;
    let mut tracks = Vec::with_capacity(count);
    let mut at = block + 16;
    // Records sit back to back: the next one starts where the element table says this one's values end.
    for _ in 0..count {
        let (track, end) = track(b, at)?;
        tracks.push(track);
        at = end;
    }
    if at > b.len() {
        return Err(format!("ICE scene block {scene_hash:#010x} runs past the file ({at:#x})"));
    }
    Ok(tracks)
}

#[cfg(test)]
mod bloom_tests {
    use super::*;

    #[test]
    fn a_key_decodes_from_its_default_out() {
        let near = |raw, bits, range, want: f32| {
            let got = decode_key(raw, bits, range);
            assert!((got - want).abs() < 1e-5, "raw {raw}: {got}, not {want}");
        };
        near(0, 8, BLOOM_THRESHOLD, -2.0);
        near(217, 8, BLOOM_THRESHOLD, 1.4);
        near(255, 8, BLOOM_THRESHOLD, 2.0);
        near(216, 8, BLOOM_THRESHOLD, 1.4 - 3.4 / 217.0);
        near(218, 8, BLOOM_THRESHOLD, 1.4 + 0.6 / 38.0);
        near(0, 8, BLOOM_INTENSITY, 0.0);
        near(255, 8, BLOOM_INTENSITY, 1.0);
        near(0, 8, RADIALBLUR, 0.0);
        near(255, 8, RADIALBLUR, 1.0);
        near(0, 6, TANGENT, 0.0);
        near(8, 6, TANGENT, 1.0);
        near(63, 6, TANGENT, 8.0);
        near(511, 10, QUANTISED[0], 0.0);
        near(15, 9, QUANTISED[3], 24.0);
        near(127, 8, COLOUR_RANGES[0].1, 0.0);
        near(1311, 16, COLOUR_RANGES[1].1, 1.0);
        near(23, 8, COLOUR_RANGES[3].1, 0.0);
        near(255, 8, FISHEYE_MULTIPLIER, 1.0);
        near(0, 8, FISHEYE_MULTIPLIER, 0.0);
        near(65535, 16, FOCUS, 10000.0);
    }

    /// Threshold 1.4 -> -2 and intensity 0 -> 1 over the first second, held for the next.
    fn take(on: [u32; 2], cubic: u32) -> TakeBloom {
        let (flat, cubic) = ([0; 3], [cubic; 2]);
        let keys = OverrideKeys::new(vec![0.0, 1.0, 2.0], vec![0, 1], &on, (&[217, 0, 0], BLOOM_THRESHOLD, &flat, &cubic),
            (&[0, 255, 255], BLOOM_INTENSITY, &flat, &cubic));
        TakeBloom { bloom: Some(keys), radial: None }
    }

    #[test]
    fn a_take_blends_linearly_or_eases_by_its_tangents() {
        let at = |cubic, t| take([1, 1], cubic).bloom_at(t).unwrap();
        let near = |(threshold, intensity): (f32, f32), u: f32| {
            assert!((threshold - (1.4 - 3.4 * u)).abs() < 1e-5 && (intensity - u).abs() < 1e-5, "{threshold} {intensity}, u {u}");
        };
        near(at(0, 0.25), 0.25);
        // Zero tangents: u * u * (3 - 2 u).
        near(at(1, 0.25), 0.15625);
        for cubic in [0, 1] {
            near(at(cubic, 0.0), 0.0);
            near(at(cubic, 1.0), 1.0);
            near(at(cubic, 9.0), 1.0);
        }
    }

    #[test]
    fn a_segment_without_the_override_has_no_value() {
        let t = take([1, 0], 0);
        assert!(t.bloom_at(0.99).is_some());
        assert_eq!(t.bloom_at(1.0), None);
        assert_eq!(t.bloom_at(5.0), None);
        assert_eq!(t.radial_at(0.5), None);
        assert_eq!(TakeBloom::default().bloom_at(0.0), None);
    }

    /// SKATE3_ASSET_ROOT=<install>\assets.
    #[test]
    #[ignore]
    fn the_installed_scenes_key_bloom_in_72_takes() {
        let root = std::path::PathBuf::from(std::env::var("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT")).join("private/hud/scene");
        let ice = std::fs::read(root.join("ice_000.bin")).unwrap();
        let scenes = crate::scene_table::parse(&std::fs::read(root.join("scene_000.bin")).unwrap()).unwrap();
        let hashes: std::collections::BTreeSet<u32> = scenes.iter().map(|s| s.hash).collect();
        let (mut bloom, mut radial, mut fisheye, mut low, mut blur) = (0, 0, 0, f32::MAX, 0.0f32);
        for hash in hashes {
            for take in take_bloom(&ice, hash).unwrap_or_default() {
                bloom += usize::from(take.bloom.as_ref().is_some_and(|k| k.on.contains(&true)));
                radial += usize::from(take.radial.as_ref().is_some_and(|k| k.on.contains(&true)));
                let length = take.bloom.as_ref().map_or(0.0, |k| k.keys.length);
                for i in 0..=200 {
                    let t = length * i as f32 / 200.0;
                    if let Some((threshold, intensity)) = take.bloom_at(t) {
                        assert!(threshold.is_finite() && intensity.is_finite(), "{hash:#010x}");
                        low = low.min(threshold);
                    }
                    blur = blur.max(take.radial_at(t).unwrap_or(0.0));
                }
            }
            fisheye += take_fisheye(&ice, hash).unwrap_or_default().iter().flatten().filter(|f| f.on.contains(&true)).count();
        }
        assert_eq!((bloom, radial, fisheye), (72, 2, 47));
        assert!(low < 0.0 && blur > 0.9, "lowest threshold {low}, strongest blur {blur}");
    }
}

#[cfg(test)]
mod channel_tests {
    use super::*;

    fn near(got: Option<f32>, want: f32) {
        assert!(got.is_some_and(|v| (v - want).abs() < 1e-3), "{got:?}, not {want}");
    }

    /// 20 to 60 mm and near 0.1 to 0.3 over the first second, held for the next.
    fn lens(on: [u32; 2], cubic: bool) -> TakeLens {
        let aux = Curve { values: vec![20.0, 60.0, 60.0], tangents: vec![0.0; 3], cubic: vec![cubic; 2] };
        TakeLens { keys: OverrideKeys::from_curves(vec![0.0, 1.0, 2.0], vec![0, 1], &on, aux, Curve::linear(vec![0.1, 0.3, 0.3])) }
    }

    #[test]
    fn the_second_lens_shows_only_while_its_override_is_on() {
        let l = lens([1, 0], false);
        near(l.lens_mm(0.25), 30.0);
        assert_eq!(l.lens_mm(1.0), None);
        near(lens([1, 1], true).lens_mm(0.25), 26.25);
    }

    #[test]
    fn the_near_clip_is_linear_and_ignores_the_lens_override() {
        for on in [[0, 0], [1, 1]] {
            near(lens(on, true).near(0.25), 0.15);
            near(lens(on, true).near(9.0), 0.3);
        }
        near(Some(decode_key(0, 12, CLIPPING_NEAR)), 0.05);
        near(Some(decode_key(4095, 12, CLIPPING_NEAR)), 100.0);
        near(Some(decode_key(15, 9, LENS_LENGTH_AUX)), 24.0);
    }

    #[test]
    fn a_time_scale_ramps_in_whole_percent_and_cuts_at_a_hard_key() {
        let keys = OverrideKeys::from_curves(vec![0.0, 1.0, 2.0], vec![0, 2], &[1, 1], Curve::linear(vec![100.0, 30.0, 10.0, 10.0]), Curve::default());
        let scale = TakeTimeScale { keys };
        assert_eq!([0.0, 0.25, 0.5, 1.0, 5.0].map(|t| scale.percent(t).unwrap()), [100.0, 83.0, 65.0, 10.0, 10.0]);
    }

    #[test]
    fn a_shake_steps_its_clip_and_ramps_its_level() {
        let kinds = vec![2, 0];
        let level = || Curve::linear(vec![0.0, 1.0, 1.0]);
        let shake = TakeShake { keys: OverrideKeys::from_curves(vec![0.0, 1.0, 2.0], vec![0, 1], &kinds, level(), level()), kinds };
        assert_eq!(shake.at(0.5), Some((2, 0.5, 0.5)));
        assert_eq!(shake.at(1.5), None);
        assert_eq!(TakeShake::default().at(0.0), None);
    }

    /// SKATE3_ASSET_ROOT=<install>\assets.
    #[test]
    #[ignore]
    fn the_installed_takes_key_lens_time_scale_and_shake() {
        let root = std::path::PathBuf::from(std::env::var("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT")).join("private/hud/scene");
        let ice = std::fs::read(root.join("ice_000.bin")).unwrap();
        // Every scene block in the file (some, as the Trick Guide's, are in no scene table row).
        let (mut hashes, mut o) = (std::collections::BTreeSet::new(), 0);
        while o + 16 <= ice.len() {
            let size = u32_at(&ice, o + 4).unwrap() as usize;
            if u32_at(&ice, o) == Ok(1) && size > 8 && o + 8 + size <= ice.len() {
                hashes.insert(u32_at(&ice, o + 8).unwrap());
                o += 8 + size;
            } else {
                o += 4;
            }
        }
        let (mut lens, mut segments, mut on, mut time, mut shake, mut noise) = (0, 0, 0, 0, 0, 0);
        for hash in hashes {
            for take in take_lens(&ice, hash).unwrap_or_default().iter().flatten() {
                lens += 1;
                segments += take.keys.on.len();
                on += take.keys.on.iter().filter(|&&v| v).count();
                assert!((0..=20).all(|i| take.near(take.keys.keys.length * i as f32 / 20.0).is_some_and(|n| (0.049..3.0).contains(&n))));
            }
            for take in take_time_scale(&ice, hash).unwrap_or_default().iter().flatten() {
                time += 1;
                assert!((0..=20).all(|i| take.percent(take.keys.keys.length * i as f32 / 20.0).is_some_and(|p| (4.0..=100.0).contains(&p))));
            }
            for take in take_shake(&ice, hash).unwrap_or_default().iter().flatten() {
                shake += 1;
                assert!(take.kinds.iter().all(|&k| k < 14), "{hash:#010x}");
                let keys = &take.keys.keys;
                noise += take.kinds.iter().enumerate().filter(|&(k, &kind)| kind == 0
                    && (keys.keys[keys.records[k]].eye[0] > 0.0 || keys.keys[keys.records[k] + 1].eye[0] > 0.0)).count();
            }
        }
        assert_eq!((lens, segments, on, time, shake, noise), (347, 619, 342, 69, 65, 0));
    }
}

#[cfg(test)]
mod look_tests {
    use super::*;

    const BOUNDS: [f32; 3] = [0.0, 1.0, 2.0];

    /// Each lane goes from its first to its second value over the first second and holds for the next.
    fn lanes(on: [u32; 2], values: &[(f32, f32)]) -> Option<LaneKeys> {
        Some(LaneKeys::linear(&BOUNDS, &[0, 1], &on, values.iter().map(|&(a, b)| vec![a, b, b]).collect()))
    }

    fn close(a: [f32; 3], b: [f32; 3]) {
        assert!(a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4), "{a:?}, not {b:?}");
    }

    #[test]
    fn colors_move_between_keys_and_stop_with_their_override() {
        let c = TakeColour {
            brightness: lanes([1, 0], &[(0.0, 0.4), (0.0, -0.4)]),
            contrast: lanes([1, 1], &[(1.0, 2.0), (1.0, 3.0), (0.5, 0.7), (0.5, 0.3)]),
            saturation: lanes([0, 1], &[(0.0, -1.0)]),
            tint: None,
        };
        let a = c.at(0.5);
        let near = |got: f32, want: f32| assert!((got - want).abs() < 1e-5, "{got}, not {want}");
        let [n, f] = a.brightness.unwrap();
        near(n, 0.2);
        near(f, -0.2);
        let ([n, f], [mn, mf]) = a.contrast.unwrap();
        near(n, 1.5);
        near(f, 2.0);
        near(mn, 0.6);
        near(mf, 0.4);
        assert_eq!((a.saturation, a.tint), (None, None));
        let late = c.at(1.5);
        assert_eq!((late.brightness, late.saturation), (None, Some(-1.0)));
        assert_eq!(TakeColour::default().at(0.5), ColourAt::default());
    }

    #[test]
    fn a_picture_roll_is_the_offset_without_its_whole_heights() {
        let curve = Curve { values: vec![2.5, 0.5, 0.5], ..Default::default() };
        let keys = OverrideKeys::from_curves(BOUNDS.to_vec(), vec![0, 1], &[1, 0], curve, Curve::default());
        let s = TakeScanline { keys };
        for (t, roll) in [(0.0, 0.5), (0.25, 0.0), (0.5, 0.5), (0.75, 0.0)] {
            assert!((s.roll(t).unwrap() - roll).abs() < 1e-5, "{t}");
        }
        assert_eq!(s.roll(1.5), None, "the override is off");
    }

    /// SKATE3_ICE=<ice_000.bin>: the takes that key an exposure and a picture roll.
    #[test]
    #[ignore]
    fn the_installed_takes_key_exposure_and_roll() {
        let b = std::fs::read(std::env::var("SKATE3_ICE").expect("SKATE3_ICE")).unwrap();
        let hash = crate::scene_table::scene_hash;
        let start = take_tonemap(&b, hash("Sk3_RaceStarts_1")).unwrap();
        let [v] = start[0].as_ref().unwrap().at(1.0).unwrap();
        assert!((v - 19073.0 * 4.0 / 65535.0).abs() < 1e-4, "{v}");
        let ramp = take_tonemap(&b, hash("tutorial_m_1a_goto_slappys")).unwrap();
        assert_eq!(ramp[1].as_ref().unwrap().at(0.0), Some([0.0]));
        for name in ["photo_killed_m_08_01_team_shot_1", "photo_killed_m_1a_05_photo_rail"] {
            let s = take_scanline(&b, hash(name)).unwrap();
            let s = s[0].as_ref().unwrap();
            assert!((s.roll(0.0).unwrap() - 0.9964).abs() < 1e-3, "{name}");
            assert_eq!(s.roll(5.0), Some(0.0), "{name}");
        }
    }

    #[test]
    fn a_tint_reads_its_point_on_the_color_wheel() {
        close(tint_rgb([0.0, 0.0, 1.0]), [1.0; 3]);
        close(tint_rgb([0.0, 0.0, 0.25]), [0.25; 3]);
        close(tint_rgb([0.0, 1.0, 1.0]), [1.0, 0.0, 0.0]);
        close(tint_rgb([1.0, 0.0, 1.0]), [0.5, 1.0, 0.0]);
        close(tint_rgb([0.0, -1.0, 1.0]), [0.0, 1.0, 1.0]);
        close(tint_rgb([-1.0, 0.0, 1.0]), [0.5, 0.0, 1.0]);
        close(tint_rgb([0.0, 0.5, 1.0]), [1.0, 0.5, 0.5]);
        close(tint_rgb([0.0, 7.0, 0.5]), [0.5, 0.0, 0.0]);
    }

    #[test]
    fn look_keys_decode_around_their_defaults() {
        for (raw, bits, range, want) in [(127, 8, TINT_XY, 0.0), (255, 8, TINT_Z, 1.0), (0, 8, TINT_Z, 0.0), (0, 16, SUN_XY, 0.0),
            (65535, 16, SUN_XY, 180.0), (0, 16, SUN_Z, 0.0), (65535, 16, SUN_Z, 180.0), (25412, 16, SHADOW_SCALE, 2.0),
            (0, 16, SHADOW_SCALE, 0.1), (65535, 16, SHADOW_SCALE, 5.0), (33095, 16, SHADOW_OFFSET, 1.0), (0, 16, SHADOW_OFFSET, -100.0)] {
            let got = decode_key(raw, bits, range);
            assert!((got - want).abs() < 1e-3, "raw {raw}: {got}, not {want}");
        }
    }

    #[test]
    fn a_fade_is_whole_percent_with_its_segments_color() {
        let f = TakeFade::new(BOUNDS.to_vec(), vec![0, 1], vec![0, 2], vec![100.0, 0.0, 50.0]);
        assert_eq!([0.0, 0.254, 1.0, 1.5, 9.0].map(|t| f.at(t).unwrap()), [(100.0, 0), (75.0, 0), (0.0, 2), (25.0, 2), (50.0, 2)]);
        assert_eq!(TakeFade::default().at(0.0), None);
    }

    /// SKATE3_ASSET_ROOT=<install>\assets.
    #[test]
    #[ignore]
    fn the_installed_takes_key_speech_colors_sun_shadow_and_fade() {
        let root = std::path::PathBuf::from(std::env::var("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT")).join("private/hud/scene");
        let ice = std::fs::read(root.join("ice_000.bin")).unwrap();
        let (mut hashes, mut o) = (std::collections::BTreeSet::new(), 0);
        while o + 16 <= ice.len() {
            let size = u32_at(&ice, o + 4).unwrap() as usize;
            if u32_at(&ice, o) == Ok(1) && size > 8 && o + 8 + size <= ice.len() {
                hashes.insert(u32_at(&ice, o + 8).unwrap());
                o += 8 + size;
            } else {
                o += 4;
            }
        }
        let count = |keys: &Option<LaneKeys>| keys.as_ref().map_or([0; 2], |k| [1, usize::from(k.0[0].on.contains(&true))]);
        let mut totals = [[0usize; 2]; 6];
        let (mut speech, mut nis, mut low, mut fades) = (0, 0, 0, 0);
        for hash in hashes {
            let mut add = |i: usize, [keyed, on]: [usize; 2]| {
                totals[i][0] += keyed;
                totals[i][1] += on;
            };
            for c in take_colours(&ice, hash).unwrap() {
                for (i, keys) in [&c.brightness, &c.contrast, &c.saturation, &c.tint].into_iter().enumerate() {
                    add(i, count(keys));
                }
            }
            for keys in take_sun(&ice, hash).unwrap() {
                add(4, count(&keys));
            }
            for keys in take_shadow(&ice, hash).unwrap() {
                add(5, count(&keys));
                let length = keys.as_ref().map_or(0.0, |k| k.0[0].keys.length);
                for i in 0..=20 {
                    let at = keys.as_ref().and_then(|k| k.at::<4>(length * i as f32 / 20.0));
                    assert!(at.is_none_or(|[scale, ..]| (0.44..=5.001).contains(&scale)), "{hash:#010x} {at:?}");
                }
            }
            fades += take_fade(&ice, hash).unwrap().iter().flatten().inspect(|f| assert!(f.colours.iter().all(|&c| c == 0))).count();
            for take in speech_points(&ice, hash).unwrap().iter().filter(|t| !t.is_empty()) {
                speech += 1;
                assert!(take.windows(2).all(|w| w[0].at <= w[1].at) && take.iter().all(|p| p.command != 1));
                let plays = take.iter().filter(|p| p.command == SPEECH_PLAY);
                nis += plays.clone().filter(|p| p.id >= 5000).count();
                low += plays.filter(|p| p.id < 5000).count();
            }
        }
        // Keyed takes and those with the override on: brightness, contrast, saturation, tint, sun, shadow.
        assert_eq!(totals, [[11, 11], [67, 42], [76, 76], [40, 34], [34, 34], [94, 94]]);
        assert_eq!((speech, nis, low, fades), (149, 119, 61, 2));
    }
}
