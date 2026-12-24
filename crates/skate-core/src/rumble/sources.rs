//! Per-frame gameplay rumble sources (TU3 list 8259D490, tick 8259E3D0, math 8259DFB0, skip 8258FCC0); every value
//! from the vault rows of class `rumble` / `rumble_surface`. Details: docs/hails-additions/23-input-controllers.md#gameplay-rumble-sources
use super::Rumble;
use crate::point_graph::PointGraph;
use std::collections::BTreeMap;

/// The 16 sources in retail's list order; the discriminant is the pad channel (`[source]+4`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Source {
    Skeleton,
    DeckImpact,
    Landing,
    Powerslide,
    SpeedWobble,
    Push,
    Wheel,
    Truck,
    Deck,
    FootBrake,
    DeckBrake,
    FootSteps,
    Pumping,
    Row17D814B0,
    Carving,
    OffboardLanding,
}

impl Source {
    pub const ALL: [Source; 16] = [
        Source::Skeleton,
        Source::DeckImpact,
        Source::Landing,
        Source::Powerslide,
        Source::SpeedWobble,
        Source::Push,
        Source::Wheel,
        Source::Truck,
        Source::Deck,
        Source::FootBrake,
        Source::DeckBrake,
        Source::FootSteps,
        Source::Pumping,
        Source::Row17D814B0,
        Source::Carving,
        Source::OffboardLanding,
    ];

    pub fn channel(self) -> u32 {
        self as u32
    }

    /// The stable id: the `rumble` row name (the one uncracked row keeps its hash).
    pub fn name(self) -> &'static str {
        match self {
            Source::Skeleton => "skeleton",
            Source::DeckImpact => "deck_impact",
            Source::Landing => "landing",
            Source::Powerslide => "powerslide",
            Source::SpeedWobble => "speed_wobble",
            Source::Push => "push",
            Source::Wheel => "wheel",
            Source::Truck => "truck",
            Source::Deck => "deck",
            Source::FootBrake => "foot_brake",
            Source::DeckBrake => "deck_brake",
            Source::FootSteps => "foot_steps",
            Source::Pumping => "pumping",
            Source::Row17D814B0 => "Hash_17D814B04362DC66",
            Source::Carving => "carving",
            Source::OffboardLanding => "offboard_landing",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.name().eq_ignore_ascii_case(name))
    }

    /// NOT RETAIL YET: the PhysOut field (or method) a source still lacks; it stays inactive until it is fed.
    pub fn missing(self) -> Option<&'static str> {
        const ON_BOARD: &str = "on board: the [PhysOut+0x3C] +4264 contact list (type 60 entries, 8259E3D0 ctx +14)";
        Some(match self {
            Source::Skeleton => "PhysOut_Audio +0x5C..+0x78 (input 8259C8A0)",
            Source::DeckImpact => "State +59 is mirrored, PhysOut_Audio +0x24 (input 8259C9A0) is not",
            Source::Landing => "[PhysOut+0x3C] +14635 / +14636 and PhysOut_Audio +0x34 / +0x44 / +0x58",
            Source::Powerslide => "Reckoning +0 vector (input 8259CB68); also the on-board contact list",
            Source::SpeedWobble => "base input 82A9BF88 only (no own methods); not mapped",
            Source::Push => "Motion +275 (active 8259CBD8)",
            Source::Wheel => "Collision +0xD70 / +0xD80 and class E9CC33557E9EAA02 eval 8258FDA8; also the on-board contact list",
            Source::Truck => "Collision +3473 / +3474 (active 8259CEA0); also the on-board contact list",
            Source::Deck => ON_BOARD,
            Source::FootBrake => "State +53 (active 8259CF70 reads +52 or +53; +53 has no writer in our port)",
            Source::FootSteps => "PhysOut_Audio +214 / +215 (active 8259CFF8)",
            Source::Pumping => "Ground +0x10C as a PhysOut field (input 8259D070) and Motion +277 (hook 8259D080)",
            Source::Row17D814B0 => "OffBoard +4 / +16 / +24 / +332 (input 8259D128)",
            Source::Carving => "Animation +152 and Motion +176 (active 8259D2D0); also the on-board contact list",
            Source::DeckBrake | Source::OffboardLanding => return None,
        })
    }
}

/// One `rumble` row: the layout record (schema offsets +0x0..+0x10) and the keyed fields 8259DFB0 reads.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceRow {
    /// `enabled` (+0x10).
    pub enabled: bool,
    /// 6601C6A073C82AB3 (+0x0): multiply by the source's surface vector (vtable +0x10).
    pub surface: bool,
    /// BFC317E55D999647 (+0x1): the low motor value goes through curve 933D7106FD055ADA, else it is t.
    pub low_curve: bool,
    /// 7EB32E0A819DBF81 (+0x2): the high motor value goes through curve D647B1613B2C1516, else it is t.
    pub high_curve: bool,
    /// BF82A9EB96EA1FD8 (+0x8) / 9865C7D2DF12EE20 (+0xC).
    pub input_min: f32,
    pub input_max: f32,
    /// 82894E59A97B8A0C.
    pub scale: f32,
    /// 3AEF41AC6A0594BE: add the source's second vector (vtable +0x14).
    pub second_vector: bool,
    /// 8DE15FF5C1D21917 (rate), D647B1613B2C1516 (high), 933D7106FD055ADA (low).
    pub decay: PointGraph<8>,
    pub high: PointGraph<8>,
    pub low: PointGraph<8>,
    /// Row-only floats a source's own method reads (A28E, B43F, 1501, F26E), by field key.
    pub extras: BTreeMap<String, f32>,
}

/// A `Sk8::PointNegGraphData8` record as words: a 4-word header, 8 x values, 8 y values.
pub fn curve_from_record(words: &[u32]) -> Option<PointGraph<8>> {
    if words.len() != 20 {
        return None;
    }
    let f = |i: usize| f32::from_bits(words[i]);
    Some(PointGraph { x: std::array::from_fn(|i| f(4 + i)), y: std::array::from_fn(|i| f(12 + i)) })
}

/// A mod's change to one row; `None` keeps the row's value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RowOverride {
    pub enabled: Option<bool>,
    pub surface: Option<bool>,
    pub low_curve: Option<bool>,
    pub high_curve: Option<bool>,
    pub second_vector: Option<bool>,
    pub input_min: Option<f32>,
    pub input_max: Option<f32>,
    pub scale: Option<f32>,
    pub decay: Option<PointGraph<8>>,
    pub high: Option<PointGraph<8>>,
    pub low: Option<PointGraph<8>>,
}

impl RowOverride {
    pub fn apply(&self, row: &SourceRow) -> SourceRow {
        let mut r = row.clone();
        macro_rules! set { ($($f:ident),*) => { $(if let Some(v) = self.$f.clone() { r.$f = v; })* } }
        set!(enabled, surface, low_curve, high_curve, second_vector, input_min, input_max, scale, decay, high, low);
        r
    }
}

/// 8259DFB0 for one source: `input` is None while the source's active test (vtable +4) fails. `surface` /
/// `second` are its vtable +0x10 / +0x14 vectors (zeros = base 8258FD90). Returns {high, low, rate}.
pub fn evaluate(row: &SourceRow, input: Option<f32>, surface: [f32; 3], second: [f32; 3]) -> [f32; 3] {
    let mut out = [0.0f32; 3];
    if let (true, Some(x)) = (row.enabled, input) {
        if x > row.input_min {
            let t = if x >= row.input_max { 1.0 } else { (x - row.input_min) / (row.input_max - row.input_min) };
            out[2] = row.decay.evaluate(t);
            out[0] = if row.high_curve { row.high.evaluate(t) } else { t };
            out[1] = if row.low_curve { row.low.evaluate(t) } else { t };
            if row.surface || row.second_vector {
                let a = if row.surface { [out[0] * surface[0], out[1] * surface[1], out[2]] } else { [0.0; 3] };
                out = if row.second_vector {
                    [out[0] * second[0] + a[0], out[1] * second[1] + a[1], a[2]]
                } else {
                    a
                };
            }
        }
    }
    out[0] *= row.scale;
    out[1] *= row.scale;
    out
}

/// 8258FCC0: a source posts only while a motor value's magnitude is above FLT_MIN (0x82224520).
pub fn posts(out: [f32; 3]) -> bool {
    out[0].abs() > f32::MIN_POSITIVE || out[1].abs() > f32::MIN_POSITIVE
}

/// cMsgRumbleChannel {msg+16 = out[1], msg+20 = out[0], msg+24 = rate}; 82694D38 stores msg+16 in the slot's first
/// motor, our `low`.
pub fn rumble(out: [f32; 3]) -> Rumble {
    Rumble { low: out[1], high: out[0], rate: out[2] }
}

/// Code constants the live source methods compare against.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SourceTuning {
    /// offboard_landing (8259D350): active while OffBoard +32 is inside (0x821408EC, 0x820849C8) = (FLT_EPSILON, 1/60).
    pub offboard_landing_window: [f32; 2],
}

impl SourceTuning {
    pub const RETAIL: Self = Self { offboard_landing_window: [f32::EPSILON, 1.0 / 60.0] };
}

impl Default for SourceTuning {
    fn default() -> Self {
        Self::RETAIL
    }
}

/// The PhysOut fields the live sources read, for one player.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    /// SkateboardMotion +164 (8259E3D0 ctx +16, read by 8259CFB0).
    pub board_speed: f32,
    /// State +54 (deck_brake active, 8259CFA0).
    pub state_54: bool,
    /// OffBoard +320, +32 and +64 (offboard_landing, 8259D350 / 8259D3A0).
    pub offboard_320: bool,
    pub offboard_32: f32,
    pub offboard_64: [f32; 3],
}

/// A source's vtable +4 (active) and +8 (input): None while inactive or not ported yet (`Source::missing`).
pub fn sample(source: Source, frame: &Frame, tuning: &SourceTuning) -> Option<f32> {
    match source {
        Source::DeckBrake => frame.state_54.then_some(frame.board_speed),
        Source::OffboardLanding => {
            let [lo, hi] = tuning.offboard_landing_window;
            let t = frame.offboard_32;
            (frame.offboard_320 || (t > lo && t < hi)).then(|| {
                let v = frame.offboard_64;
                v[0].mul_add(v[0], v[1].mul_add(v[1], v[2] * v[2])).sqrt()
            })
        }
        _ => None,
    }
}

/// Class `rumble_surface` vectors, selected by the source surface methods.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurfaceTables {
    /// Row `physics` by Collision +16 surface mode (8259E8F8).
    pub physics: BTreeMap<u32, [f32; 3]>,
    /// Row `grind` by audio surface class 0..14 (8259EAC8).
    pub grind: BTreeMap<u32, [f32; 3]>,
}

/// 8259E8F8's jump table (0x8259E940): surface mode -> `physics` field key; modes 8..12 and above 13 give zeros.
pub const PHYSICS_MODE_KEYS: [(u32, u64); 9] = [
    (0, 0xE981_DBBD_F67E_CAF3),
    (1, 0xBFE8_C265_A2A6_D17D),
    (2, 0x22B4_F2FC_54FE_B29B),
    (3, 0xA5EC_4468_351C_7BC5),
    (4, 0xFAE0_C518_7130_0C04),
    (5, 0x4F3A_DA04_CC30_A3C6),
    (6, 0x6027_1025_8D5C_8E9C),
    (7, 0xA7A0_F366_2068_AD7D),
    (13, 0x22B4_F2FC_54FE_B29B),
];

/// 8259EAC8's jump table (0x8259EB3C): audio surface class 0..14 -> `grind` field key.
pub const GRIND_CLASS_KEYS: [u64; 15] = [
    0x98E2_15BA_1887_238B,
    0xC907_4F3D_0B68_C324,
    0x6535_508B_9BBD_9567,
    0xDDF8_3883_AEA8_0D48,
    0x1772_3819_2805_D0A6,
    0x55F2_D345_6F0E_9A73,
    0xFBF8_AF1E_08EE_6371,
    0xB940_6169_7CE7_51A8,
    0x64B4_E771_B55F_B8B1,
    0x4657_7EB4_C476_3897,
    0x416D_21D9_CDFF_5761,
    0xB4F3_1371_32B4_F6EE,
    0x6EF6_9C4E_6C04_18EF,
    0x3F18_199E_444B_8785,
    0x63DC_E27A_F4C0_C3C1,
];

impl SurfaceTables {
    /// 8259CFB8 -> 8259E8F8.
    pub fn physics_mode(&self, mode: u32) -> [f32; 3] {
        self.physics.get(&mode).copied().unwrap_or_default()
    }

    /// 8259CF30 -> 8259EAC8, from the audio surface class (0x82494E18 of material - 1; material 0 gives zeros).
    pub fn grind_class(&self, class: Option<u32>) -> [f32; 3] {
        class.and_then(|c| self.grind.get(&c).copied()).unwrap_or_default()
    }
}

/// One player's per-tick pass (8259E3D0): every source in channel order, the posts to make. The live sources have
/// the base vectors (no surface or second vector method), so both are zeros here.
pub fn tick(rows: &BTreeMap<Source, SourceRow>, frame: &Frame, tuning: &SourceTuning) -> Vec<(Source, Rumble)> {
    let mut out_posts = Vec::new();
    for source in Source::ALL {
        let Some(row) = rows.get(&source) else { continue };
        let out = evaluate(row, sample(source, frame, tuning), [0.0; 3], [0.0; 3]);
        if posts(out) {
            out_posts.push((source, rumble(out)));
        }
    }
    out_posts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(hex: &str) -> Vec<u32> {
        (0..hex.len() / 8).map(|i| u32::from_str_radix(&hex[i * 8..i * 8 + 8], 16).unwrap()).collect()
    }

    fn curve(hex: &str) -> PointGraph<8> {
        curve_from_record(&words(hex)).unwrap()
    }

    /// Retail `rumble` row offboard_landing (Hash_C39B01DE7FBC5F9D), from the exported vault.
    fn offboard_landing() -> SourceRow {
        SourceRow {
            enabled: true,
            surface: false,
            low_curve: true,
            high_curve: true,
            input_min: f32::from_bits(0x4000_0000),
            input_max: f32::from_bits(0x4100_0000),
            scale: f32::from_bits(0x3F33_3333),
            second_vector: false,
            decay: curve("00000000404000003F80000041A00000000000003E1E6FBB3EB9F4543F0140353F1FAFF33F4AA1C73F67D14E3F80000041A0000041806DB6415CEA0C414C6666413324944123999A410B507540F3A83B"),
            high: curve("00000000000000003F8000003F800000000000003E0A6C643EB19D993EF0FD823F1EDA7A3F48215C3F697C3F3F8000003E57C57D3E5075053E36DB6C3E41D41C3E6666663E9D41D63EB8AF8B3EBC57C4"),
            low: curve("000000003DF5C28F3F8000003F800000000000003E8215B03EE6FBD63F0DC24B3F2586413F3C0A023F60500D3F7E550D3DF5C28F3EAFB06A3EE99E473F2B851F3F4BB3EF3F5255CB3F67A5383F800000"),
            extras: BTreeMap::new(),
        }
    }

    /// Retail row deck_brake (Hash_3492821DFA121A9C).
    fn deck_brake() -> SourceRow {
        SourceRow {
            enabled: true,
            surface: false,
            low_curve: true,
            high_curve: true,
            input_min: 0.5,
            input_max: 20.0,
            scale: f32::from_bits(0x3F33_3333),
            second_vector: false,
            decay: curve("00000000000000003F800000412000003B5578EA3E11182E3E7F2A893EC676673F00D5783F20F0283F500D583F8000004120000041200000412000004120000041200000412000004120000041200000"),
            high: curve("00000000000000003F8000003F800000000000003DF37DE93E8716853EC9CC4C3F06410B3F2EB2733F4536343F8000003F1249253F2000003F2CCCCD3F35F15F3F3B6DB83F4000003F4DD67C3F800000"),
            low: curve("00000000000000003F8000003F800000000000003DB773E93E79E79D3EEA28A43F1596593F3249253F5965963F8000003E5B6DB63E7C57C13E9229843EB3E4553EC1BAD03EC60DD63EC8A60E3ECCF913"),
            extras: BTreeMap::new(),
        }
    }

    #[test]
    fn channels_names_and_the_inactive_list() {
        for (i, s) in Source::ALL.into_iter().enumerate() {
            assert_eq!(s.channel(), i as u32);
            assert_eq!(Source::from_name(s.name()), Some(s));
        }
        let live: Vec<_> = Source::ALL.into_iter().filter(|s| s.missing().is_none()).collect();
        assert_eq!(live, [Source::DeckBrake, Source::OffboardLanding]);
    }

    #[test]
    fn input_clamps_to_the_row_window_and_runs_the_curves() {
        let row = offboard_landing();
        assert_eq!(evaluate(&row, Some(2.0), [0.0; 3], [0.0; 3]), [0.0; 3], "at input_min: nothing");
        assert_eq!(evaluate(&row, None, [0.0; 3], [0.0; 3]), [0.0; 3], "inactive: nothing");
        let top = evaluate(&row, Some(50.0), [0.0; 3], [0.0; 3]);
        assert_eq!(top, evaluate(&row, Some(8.0), [0.0; 3], [0.0; 3]), "t clamps to 1 from input_max on");
        let scale = f32::from_bits(0x3F33_3333);
        assert_eq!(top[0], f32::from_bits(0x3EBC_57C4) * scale);
        assert_eq!(top[1], 1.0 * scale);
        assert_eq!(top[2], f32::from_bits(0x40F3_A83B), "the rate is not scaled");
        // t = 0.5 inside the window: each curve's own linear piece.
        let mid = evaluate(&row, Some(5.0), [0.0; 3], [0.0; 3]);
        assert_eq!(mid[0], row.high.evaluate(0.5) * scale);
        assert_eq!(mid[1], row.low.evaluate(0.5) * scale);
        assert_eq!(mid[2], row.decay.evaluate(0.5));
    }

    #[test]
    fn flags_off_pass_t_and_the_surface_and_second_vectors_follow_8259dfb0() {
        let mut row = deck_brake();
        row.low_curve = false;
        row.high_curve = false;
        row.scale = 1.0;
        let x = 0.5 + 19.5 * 0.25;
        let out = evaluate(&row, Some(x), [0.0; 3], [0.0; 3]);
        assert_eq!([out[0], out[1]], [0.25, 0.25]);
        row.surface = true;
        let s = evaluate(&row, Some(x), [2.0, 0.5, 9.0], [0.0; 3]);
        assert_eq!([s[0], s[1], s[2]], [0.5, 0.125, out[2]], "surface multiplies the motors, keeps the rate");
        row.surface = false;
        row.second_vector = true;
        let w = evaluate(&row, Some(x), [2.0, 0.5, 9.0], [4.0, 2.0, 7.0]);
        assert_eq!(w, [1.0, 0.5, 0.0], "second vector alone: rate 0");
        row.surface = true;
        let both = evaluate(&row, Some(x), [2.0, 0.5, 9.0], [4.0, 2.0, 7.0]);
        assert_eq!(both, [1.5, 0.625, out[2]]);
    }

    #[test]
    fn skip_on_zero_and_the_message_order() {
        assert!(!posts([0.0, 0.0, 5.0]), "the rate alone does not post");
        assert!(!posts([f32::MIN_POSITIVE, -f32::MIN_POSITIVE, 0.0]));
        assert!(posts([0.0, 1e-30, 0.0]));
        assert_eq!(rumble([0.25, 0.75, 3.0]), Rumble { low: 0.75, high: 0.25, rate: 3.0 });
    }

    #[test]
    fn live_sources_read_their_physout_fields() {
        let t = SourceTuning::RETAIL;
        let mut rows = BTreeMap::new();
        rows.insert(Source::DeckBrake, deck_brake());
        rows.insert(Source::OffboardLanding, offboard_landing());
        let mut f = Frame { board_speed: 10.0, ..Frame::default() };
        assert!(tick(&rows, &f, &t).is_empty(), "no State +54: deck_brake inactive");
        f.state_54 = true;
        let posts = tick(&rows, &f, &t);
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].0, Source::DeckBrake);
        assert_eq!(posts[0].1, rumble(evaluate(&deck_brake(), Some(10.0), [0.0; 3], [0.0; 3])));
        f.board_speed = -10.0;
        assert!(tick(&rows, &f, &t).is_empty(), "rolling backward: below input_min");
        f = Frame { offboard_64: [3.0, 4.0, 0.0], ..Frame::default() };
        assert!(tick(&rows, &f, &t).is_empty(), "time to land 0 and not landed: inactive");
        f.offboard_32 = 0.01;
        assert_eq!(sample(Source::OffboardLanding, &f, &t), Some(5.0));
        f.offboard_32 = 0.5;
        assert_eq!(sample(Source::OffboardLanding, &f, &t), None);
        f.offboard_320 = true;
        assert_eq!(tick(&rows, &f, &t)[0].0, Source::OffboardLanding);
    }

    #[test]
    fn an_override_changes_only_its_source() {
        let base = offboard_landing();
        let o = RowOverride { enabled: Some(false), scale: Some(0.1), ..RowOverride::default() };
        let changed = o.apply(&base);
        assert!(!changed.enabled && changed.scale == 0.1);
        assert_eq!(changed.decay, base.decay);
        let mut rows = BTreeMap::new();
        rows.insert(Source::DeckBrake, deck_brake());
        rows.insert(Source::OffboardLanding, changed);
        let f = Frame { board_speed: 10.0, state_54: true, offboard_320: true, offboard_64: [5.0, 0.0, 0.0], ..Frame::default() };
        let posts = tick(&rows, &f, &SourceTuning::RETAIL);
        assert_eq!(posts.iter().map(|p| p.0).collect::<Vec<_>>(), [Source::DeckBrake]);
    }

    #[test]
    fn surface_tables_select_by_mode_and_class() {
        let mut s = SurfaceTables::default();
        s.physics.insert(2, [2.0, 0.5, 5.0]);
        s.grind.insert(1, [0.4, 0.4, 15.0]);
        assert_eq!(s.physics_mode(2), [2.0, 0.5, 5.0]);
        assert_eq!(s.physics_mode(9), [0.0; 3]);
        assert_eq!(s.grind_class(Some(1)), [0.4, 0.4, 15.0]);
        assert_eq!(s.grind_class(None), [0.0; 3]);
    }
}
