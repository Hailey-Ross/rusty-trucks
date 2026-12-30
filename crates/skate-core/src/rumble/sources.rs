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
    MoveObject,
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
        Source::MoveObject,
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
            Source::MoveObject => "move_object",
            Source::Carving => "carving",
            Source::OffboardLanding => "offboard_landing",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.name().eq_ignore_ascii_case(name))
    }

    /// NOT RETAIL YET: the PhysOut field (or method) a source still lacks; it stays inactive until it is fed.
    pub fn missing(self) -> Option<&'static str> {
        Some(match self {
            Source::SpeedWobble => "base input 82A9BF88 only (no own methods); not mapped",
            Source::Pumping => "Ground +0x10C as a PhysOut field (input 8259D070) and Motion +277 (hook 8259D080)",
            Source::Carving => "Animation +152 and Motion +176 (active 8259D2D0)",
            Source::Landing | Source::DeckBrake | Source::OffboardLanding | Source::DeckImpact | Source::FootSteps | Source::Skeleton | Source::Push | Source::Powerslide | Source::FootBrake | Source::Truck | Source::Deck | Source::Wheel | Source::MoveObject => return None,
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
    /// move_object's BB393AC554168CDB (`Sk8::PointGraphData8`), the mass curve of 8259D128.
    pub mass_curve: Option<PointGraph<8>>,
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
    evaluate_hooked(row, input, surface, second, 1.0)
}

/// Field A28EE2F8DF85F6D8 of the skeleton row (the hook's factor).
pub const SKELETON_HOOK_FIELD: &str = "Hash_A28EE2F8DF85F6D8";

/// A source's vtable +0xC hook as a factor on the two motor values (82B61BB8 = none). Skeleton (8259C8E8): the row's
/// A28E unless PhysOut_Filtered +0 is 4 or State +65 is set. A row without the field keeps 1.0 (NOT RETAIL YET:
/// retail falls back to the record at 0x830D0850, not read).
pub fn hook(source: Source, frame: &Frame, row: &SourceRow) -> f32 {
    match source {
        Source::Skeleton if frame.filtered_state_0 != 4 && !frame.state_65 => row.extras.get(SKELETON_HOOK_FIELD).copied().unwrap_or(1.0),
        _ => 1.0,
    }
}

/// A source's vtable +0x10 surface vector (base 8258FD90 = zeros).
pub fn surface(source: Source, frame: &Frame) -> [f32; 3] {
    match source {
        Source::Powerslide | Source::FootBrake | Source::DeckBrake => frame.physics_surface,
        Source::Truck | Source::Deck => frame.grind_surface,
        Source::Wheel => frame.rolling_surface,
        _ => [0.0; 3],
    }
}

/// [`evaluate`] with the hook (8259DFB0 calls it after building the vector, before the row's scale).
pub fn evaluate_hooked(row: &SourceRow, input: Option<f32>, surface: [f32; 3], second: [f32; 3], hook: f32) -> [f32; 3] {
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
    out[0] *= hook;
    out[1] *= hook;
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
    /// powerslide (8259CB68): the sideways deck speed scale (0x820641A8 = 0.1, b1188), capped at 1.
    pub powerslide_scale: f32,
    /// move_object (8259D128): the yaw rate weight (0x8209975C = 0.5), the mass scale (0x820D71E8 = 0.01) and the
    /// heavy prop scale (0.5 again, when OffBoard +332).
    pub move_object_yaw_weight: f32,
    pub move_object_mass_scale: f32,
    pub move_object_heavy_scale: f32,
    /// landing (82772FD8): the touchdown speed divisor, attrib 0x3D399FE04952B425 of `aud_contacts` (9.0 on the
    /// disc); the host loads it from the data.
    pub landing_divisor: f32,
}

impl SourceTuning {
    pub const RETAIL: Self = Self {
        offboard_landing_window: [f32::EPSILON, 1.0 / 60.0],
        landing_divisor: 9.0,
        powerslide_scale: 0.1,
        move_object_yaw_weight: 0.5,
        move_object_mass_scale: 0.01,
        move_object_heavy_scale: 0.5,
    };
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
    /// ctx +12: Collision +0 wheel count > 0.
    pub wheels_down: bool,
    /// ctx +13 / +14: a foot in the deck box (Skeleton +600 / +601) or IsInCoffin (82C67010, a logged coffin record).
    pub on_board: bool,
    /// State +59 (deck_impact inactive while set, 8259C988).
    pub state_59: bool,
    /// PhysOut_Audio +0x24 (8259C9A0): the audio conditioner's max of the last 4 Collision +24 (82772748).
    pub deck_impact: f32,
    /// OffBoard +304.
    pub offboard_304: bool,
    /// PhysOut_Audio +214 / +215: rising edges of OffBoard +306 / +307 (827729B8).
    pub foot_edges: [bool; 2],
    /// SystemReckoning +20: the COM velocity's y.
    pub reckoning_20: f32,
    /// PhysOut_Audio +0x5C..+0x78 summed (8259C8A0): each Collision +0x50 region word's max over the last 4 ticks
    /// (the audio conditioner, 82773298).
    pub skeleton: f32,
    /// PhysOut_Filtered +0 and State +65 (the skeleton hook 8259C8E8 leaves the output alone when 4 or set).
    pub filtered_state_0: u32,
    pub state_65: bool,
    /// SkateboardMotion +275 (push active 8259CBD8; ProcessOutput 82DB6EC0 copies Processed +2468 bit 25, b1188) and
    /// the length of Motion +128 (push input 8259CBE8).
    pub pushing: bool,
    pub motion_128_length: f32,
    /// SkateboardReckoning +0 (the deck part's world X axis, 82C02A80 via 82585CB0) and SkateboardMotion +80, for
    /// powerslide's input 8259CB68 (b1188).
    pub deck_x: [f32; 3],
    pub motion_80: [f32; 3],
    /// The physics mode surface vector (8259CFB8 -> 8259E8F8 with Collision +16).
    pub physics_surface: [f32; 3],
    /// State +52 / +53 (foot_brake active 8259CF70). +53 comes only from skitching's reaction pull (82D4C078, skitch
    /// +1345 bit 0x08, b1188); NOT RETAIL YET: our skitch port does not keep that bit, so it stays false.
    pub state_52: bool,
    pub state_53: bool,
    /// Collision +3473 / +3474 (front / back truck contact) and +3475 (deck contact), for truck 8259CEA0 / deck
    /// 8259CEF0 (b1187).
    pub trucks: [bool; 2],
    pub deck: bool,
    /// The grind class surface vector (8259CF30 -> 8259EAC8 with Grinds +216, b1189).
    pub grind_surface: [f32; 3],
    /// The rolling class surface vector (8259CD38 -> 8259E660 with Collision +0xD70, wheel 0's audio tag).
    pub rolling_surface: [f32; 3],
    /// Move Object (OffBoardPushing_WriteOutputs 82D46FD0, b1191) while a prop is held (OffBoard +304).
    pub move_object: Option<MoveObjectFrame>,
    /// Scoring2 +14635 / +14636 (82DAB5E8 / 82DA9A18, b1190): the Ground or Air collector is current this pass.
    pub collector_latches: [bool; 2],
    /// PhysOut_Audio +0x34..+0x58 (82772FD8).
    pub touchdowns: WheelTouchdowns,
}

/// OffBoard +0 / +4 (the held anchor's velocity on the grab frame's into and side axes), +16 (|measured yaw rate|),
/// +24 (the prop's mass, 1 / record +240) and +332 (record +272).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MoveObjectFrame {
    pub velocity_axes: [f32; 2],
    pub yaw_rate: f32,
    pub mass: f32,
    pub heavy: bool,
}

/// 8259D128: curve((mass x 0.01 - 1501) / (F26E - 1501)) x max(|+0|, |+4|, |+16| x 0.5), x 0.5 more when heavy.
pub fn move_object_input(frame: &MoveObjectFrame, row: &SourceRow, tuning: &SourceTuning) -> f32 {
    let low = row.extras.get("Hash_1501B71336331431").copied().unwrap_or(0.0);
    let high = row.extras.get("Hash_F26E9D3D8984DE4F").copied().unwrap_or(0.0);
    let reach = frame.velocity_axes[1].abs().max(frame.velocity_axes[0].abs()).max(frame.yaw_rate.abs() * tuning.move_object_yaw_weight);
    let t = (frame.mass * tuning.move_object_mass_scale - low) / (high - low);
    let out = row.mass_curve.map_or(0.0, |c| c.evaluate(t)) * reach;
    if frame.heavy { out * tuning.move_object_heavy_scale } else { out }
}

/// A source's vtable +4 (active) and +8 (input): None while inactive or not ported yet (`Source::missing`).
/// The audio conditioner's per-wheel touchdowns (82772FD8, b1186 / b1187): a wheel that comes down after more than 5
/// ticks off the ground latches and gets a level from how hard it hit (its contact normal against last tick's wheel
/// velocity, over [`SourceTuning::landing_divisor`], capped at 1). The latch clears once the wheel is off the
/// ground for more than 5 ticks.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelTouchdowns {
    prev_contact: [bool; 4],
    air_ticks: [u32; 4],
    last_velocity: [[f32; 3]; 4],
    pub level: [f32; 4],
    pub latch: [bool; 4],
    pub last_latch: [bool; 4],
}

impl WheelTouchdowns {
    pub fn update(&mut self, contact: [bool; 4], normal: [[f32; 3]; 4], velocity: [[f32; 3]; 4], divisor: f32) {
        self.last_latch = self.latch;
        for i in 0..4 {
            let after_air = !self.prev_contact[i] && self.air_ticks[i] > 5;
            if after_air {
                self.latch[i] = false;
            }
            if contact[i] && after_air {
                let (n, v) = (normal[i], self.last_velocity[i]);
                let hit = -(n[0] * v[0] + n[1] * v[1] + n[2] * v[2]);
                self.level[i] = (hit.max(0.0) / divisor).min(1.0);
                self.latch[i] = true;
            }
            self.prev_contact[i] = contact[i];
            self.last_velocity[i] = velocity[i];
            self.air_ticks[i] = if contact[i] { 0 } else { self.air_ticks[i].saturating_add(1) };
        }
    }

    /// 8259C9B0 / 8259CA60: the levels of the wheels that latched this tick, if any did.
    pub fn landed(&self) -> Option<f32> {
        let mut any = false;
        let mut sum = 0.0;
        for i in 0..4 {
            if self.latch[i] && !self.last_latch[i] {
                any = true;
                sum += self.level[i];
            }
        }
        any.then_some(sum)
    }
}

pub fn sample(source: Source, frame: &Frame, tuning: &SourceTuning) -> Option<f32> {
    match source {
        Source::Landing => frame.touchdowns.landed().filter(|_| frame.collector_latches.iter().any(|&l| l)),
        Source::DeckBrake => frame.state_54.then_some(frame.board_speed),
        Source::DeckImpact => (!frame.state_59).then_some(frame.deck_impact),
        // Active 8281DD70 is the shared always-true method.
        Source::Skeleton => Some(frame.skeleton),
        Source::Push => frame.pushing.then_some(frame.motion_128_length),
        Source::FootBrake => (frame.state_52 || frame.state_53).then_some(frame.board_speed),
        Source::Truck => (frame.on_board && (frame.trucks[0] || frame.trucks[1])).then_some(frame.board_speed),
        Source::Wheel => (frame.on_board && frame.wheels_down).then_some(frame.board_speed),
        Source::Deck => (frame.on_board && frame.deck).then_some(frame.board_speed),
        // Active 8259CB30: on board and a wheel down; the input is 0 with no wheel down, else the capped sideways speed.
        Source::Powerslide => (frame.on_board && frame.wheels_down).then(|| {
            let d = frame.deck_x[0] * frame.motion_80[0] + frame.deck_x[1] * frame.motion_80[1] + frame.deck_x[2] * frame.motion_80[2];
            (d * tuning.powerslide_scale).abs().min(1.0)
        }),
        // 8259CFF8 / 8259D040: the downward COM speed on a foot's touchdown, off the grab object.
        Source::FootSteps => (!frame.offboard_304 && (frame.foot_edges[0] || frame.foot_edges[1])).then(|| (-frame.reckoning_20).max(0.0)),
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
    /// Row `audio` by rolling class 0..12 (8259E660).
    pub rolling: BTreeMap<u32, [f32; 3]>,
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

/// 8259E660's jump table: AudioSurfaceMap word 1 rolling class 0..12 -> `audio` field key (all 13 checked against
/// the exported row).
pub const ROLLING_CLASS_KEYS: [u64; 13] = [
    0x5DEC_62F9_E5E5_32B6,
    0x448B_4190_EB67_753C,
    0x11B3_0179_2AA3_27D2,
    0x66A8_B24B_61FD_7894,
    0xEE74_DBD9_0352_604C,
    0xEBA3_C725_94D3_EF76,
    0x949B_9058_C735_828C,
    0xE2CA_9346_FBF5_538D,
    0x33B0_7FFA_F42E_4D48,
    0x67BF_6E8B_BAE7_7B7E,
    0x383B_4361_0B3E_7C36,
    0xF57A_CDC7_FF10_5337,
    0x9D81_A321_9935_1A39,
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

    /// 8259EAC8 from the grind tag (Grinds +216, `& 0x7F`): tag 0 -> zeros; else the AudioSurfaceMap entry
    /// `min(tag - 1, 94)` +16 (`classes`, entry order) picks the class, above 14 -> zeros (b1189).
    pub fn grind_tag(&self, tag: u32, classes: &[i32]) -> [f32; 3] {
        Self::class_of(tag, classes, 14).and_then(|c| self.grind.get(&c).copied()).unwrap_or_default()
    }

    /// 8259E660 from a wheel's audio tag: the same lookup through AudioSurfaceMap word 1 (+4, 82494CD8), above 12
    /// -> zeros.
    pub fn rolling_tag(&self, tag: u32, classes: &[i32]) -> [f32; 3] {
        Self::class_of(tag, classes, 12).and_then(|c| self.rolling.get(&c).copied()).unwrap_or_default()
    }

    fn class_of(tag: u32, classes: &[i32], max: u32) -> Option<u32> {
        if tag == 0 {
            return None;
        }
        let class = classes.get(((tag - 1) as usize).min(94)).or(classes.last()).copied()?;
        u32::try_from(class).ok().filter(|c| *c <= max)
    }
}

/// One player's per-tick pass (8259E3D0): every source in channel order, the posts to make. The live sources have
/// the base vectors (no surface or second vector method), so both are zeros here.
pub fn tick(rows: &BTreeMap<Source, SourceRow>, frame: &Frame, tuning: &SourceTuning) -> Vec<(Source, Rumble)> {
    let mut out_posts = Vec::new();
    for source in Source::ALL {
        let Some(row) = rows.get(&source) else { continue };
        let input = match (source, frame.move_object) {
            (Source::MoveObject, Some(m)) => Some(move_object_input(&m, row, tuning)),
            _ => sample(source, frame, tuning),
        };
        let out = evaluate_hooked(row, input, surface(source, frame), [0.0; 3], hook(source, frame, row));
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
            mass_curve: None,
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
            mass_curve: None,
        }
    }

    #[test]
    fn channels_names_and_the_inactive_list() {
        for (i, s) in Source::ALL.into_iter().enumerate() {
            assert_eq!(s.channel(), i as u32);
            assert_eq!(Source::from_name(s.name()), Some(s));
        }
        let live: Vec<_> = Source::ALL.into_iter().filter(|s| s.missing().is_none()).collect();
        assert_eq!(live, [Source::Skeleton, Source::DeckImpact, Source::Landing, Source::Powerslide, Source::Push, Source::Wheel, Source::Truck, Source::Deck, Source::FootBrake, Source::DeckBrake, Source::FootSteps, Source::MoveObject, Source::OffboardLanding]);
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
    fn move_object_scales_the_held_motion_by_the_mass_curve() {
        let mut row = deck_brake();
        row.extras.insert("Hash_1501B71336331431".into(), 0.01);
        row.extras.insert("Hash_F26E9D3D8984DE4F".into(), 4.0);
        row.mass_curve = Some(PointGraph { x: std::array::from_fn(|i| i as f32 / 7.0), y: std::array::from_fn(|i| i as f32 / 7.0) });
        let t = SourceTuning::RETAIL;
        let m = MoveObjectFrame { velocity_axes: [0.5, -2.0], yaw_rate: 3.0, mass: 200.5, heavy: false };
        let curve = (200.5 * 0.01 - 0.01) / (4.0 - 0.01);
        assert!((move_object_input(&m, &row, &t) - curve * 2.0).abs() < 1e-5, "largest of |+0|, |+4|, |+16| x 0.5");
        let m = MoveObjectFrame { yaw_rate: 6.0, heavy: true, ..m };
        assert!((move_object_input(&m, &row, &t) - curve * 3.0 * 0.5).abs() < 1e-5, "yaw x 0.5 wins, heavy halves");
        assert_eq!(move_object_input(&m, &SourceRow { mass_curve: None, ..row }, &t), 0.0, "no curve");
    }

    #[test]
    fn landing_sums_the_wheels_that_touch_down_this_tick() {
        let up = [[0.0, 1.0, 0.0]; 4];
        let fall = [[0.0, -4.5, 0.0]; 4];
        let mut w = WheelTouchdowns::default();
        for _ in 0..7 {
            w.update([false; 4], up, fall, 9.0);
        }
        assert_eq!(w.landed(), None);
        w.update([true, true, false, false], up, [[0.0; 3]; 4], 9.0);
        assert_eq!(w.landed(), Some(1.0), "two wheels at 4.5 / 9 each");
        let mut frame = Frame { touchdowns: w, ..Frame::default() };
        let t = SourceTuning::RETAIL;
        assert_eq!(sample(Source::Landing, &frame, &t), None, "no collector latch");
        frame.collector_latches = [false, true];
        assert_eq!(sample(Source::Landing, &frame, &t), Some(1.0));
        w.update([true, true, true, true], up, [[0.0; 3]; 4], 9.0);
        assert_eq!(w.landed(), Some(0.0), "back wheels land after 8 ticks off; last tick they did not move");
        w.update([true; 4], up, [[0.0; 3]; 4], 9.0);
        assert_eq!(w.landed(), None, "held latch is not a new touchdown");
        for _ in 0..7 {
            w.update([false; 4], up, [[0.0, -20.0, 0.0]; 4], 9.0);
        }
        w.update([true; 4], up, [[0.0; 3]; 4], 9.0);
        assert_eq!(w.landed(), Some(4.0), "each level caps at 1");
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
        f = Frame { deck_impact: 0.4, ..Frame::default() };
        assert_eq!(sample(Source::DeckImpact, &f, &t), Some(0.4));
        f.state_59 = true;
        assert_eq!(sample(Source::DeckImpact, &f, &t), None, "State +59 set: deck_impact inactive");
        f = Frame { reckoning_20: -3.0, ..Frame::default() };
        assert_eq!(sample(Source::FootSteps, &f, &t), None, "no touchdown edge");
        f.foot_edges = [false, true];
        assert_eq!(sample(Source::FootSteps, &f, &t), Some(3.0), "downward COM speed on a touchdown");
        f.reckoning_20 = 2.0;
        assert_eq!(sample(Source::FootSteps, &f, &t), Some(0.0), "rising: clamped at 0");
        f.offboard_304 = true;
        assert_eq!(sample(Source::FootSteps, &f, &t), None, "OffBoard +304: inactive");
        f = Frame { skeleton: 0.7, ..Frame::default() };
        assert_eq!(sample(Source::Skeleton, &f, &t), Some(0.7), "always active");
        let mut row = deck_brake();
        row.extras.insert(SKELETON_HOOK_FIELD.into(), 0.5);
        assert_eq!(hook(Source::Skeleton, &f, &row), 0.5);
        f.state_65 = true;
        assert_eq!(hook(Source::Skeleton, &f, &row), 1.0, "State +65: no factor");
        f = Frame { filtered_state_0: 4, ..f };
        f.state_65 = false;
        assert_eq!(hook(Source::Skeleton, &f, &row), 1.0, "filtered state 4: no factor");
        assert_eq!(hook(Source::DeckBrake, &Frame::default(), &row), 1.0, "other sources have no hook");
        let f = Frame { motion_128_length: 3.0, ..Frame::default() };
        assert_eq!(sample(Source::Push, &f, &t), None, "Motion +275 clear: inactive");
        assert_eq!(sample(Source::Push, &Frame { pushing: true, ..f }, &t), Some(3.0));
        let f = Frame { deck_x: [1.0, 0.0, 0.0], motion_80: [-4.0, 9.0, 0.0], ..Frame::default() };
        assert_eq!(sample(Source::Powerslide, &f, &t), None, "off board: inactive");
        let f = Frame { on_board: true, wheels_down: true, ..f };
        assert!((sample(Source::Powerslide, &f, &t).unwrap() - 0.4).abs() < 1e-6, "|-4 x 0.1|");
        let fast = Frame { motion_80: [30.0, 0.0, 0.0], ..f };
        assert_eq!(sample(Source::Powerslide, &fast, &t), Some(1.0), "capped at 1");
        assert_eq!(surface(Source::Powerslide, &Frame { physics_surface: [1.0, 2.0, 3.0], ..f }), [1.0, 2.0, 3.0]);
        let f = Frame { board_speed: 5.0, trucks: [false, true], ..Frame::default() };
        assert_eq!(sample(Source::Truck, &f, &t), None, "off board: inactive");
        assert_eq!(sample(Source::Truck, &Frame { on_board: true, ..f }, &t), Some(5.0));
        assert_eq!(sample(Source::Deck, &Frame { on_board: true, ..f }, &t), None, "deck contact clear");
        assert_eq!(sample(Source::Deck, &Frame { on_board: true, deck: true, ..f }, &t), Some(5.0));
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
        let mut classes = vec![4; 95];
        classes[2] = 1;
        classes[94] = 15;
        assert_eq!(s.grind_tag(0, &classes), [0.0; 3], "tag 0: no surface");
        assert_eq!(s.grind_tag(3, &classes), [0.4, 0.4, 15.0], "tag 3 -> entry 2 -> class 1");
        assert_eq!(s.grind_tag(120, &classes), [0.0; 3], "past the table: entry 94, class 15 > 14");
        assert_eq!(s.grind_tag(3, &[]), [0.0; 3], "no table");
        s.rolling.insert(12, [0.2, 0.3, 4.0]);
        let mut rolling = vec![0; 95];
        rolling[6] = 12;
        rolling[7] = 13;
        assert_eq!(s.rolling_tag(7, &rolling), [0.2, 0.3, 4.0], "tag 7 -> entry 6 -> class 12");
        assert_eq!(s.rolling_tag(8, &rolling), [0.0; 3], "class 13 > 12");
    }
}
