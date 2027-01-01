//! MotionGraph and ActionGraph operations only Skate 2's graphs use: its off-board run, jumps, landings and wipeout recovery.
#[path = "motion_skate2/locomotion.rs"]
mod locomotion;
#[path = "motion_skate2/execute.rs"]
mod execute;

use super::{action::ActionHost, motion::MotionHost, motion_nodes::MotionOperation};
use locomotion::{Flags, Locomotion};
use skate_core::{animation::skeleton_input::name::encode, graph::conditions::NumericCondition};
use skate_data::{collections::Collections, state_graph::attributes::Attributes};

/// Skate 2's graph step.
const UPDATE_SECONDS: f32 = 1.0 / 60.0;
/// `ChooseRandomSketchyLanding` picks one of this many.
const SKETCHY_LANDINGS: i32 = 5;
/// `kLandingVelocityTwoFootThreshold`.
const TWO_FOOT_LANDING_SPEED: f32 = 5.0;
/// `kLandingImpactMinBlendDelta` and `kLandingImpactMaxBlendDelta`.
const IMPACT_STEP: [f32; 2] = [f32::from_bits(0x3ca3_d70a), f32::from_bits(0x3d4c_cccd)];
/// `kLandingTimeToWaitToBlendToTwoFoot`.
const IMPACT_WAIT_SECONDS: f32 = 0.5;
/// `kLandingTimeToBlendToTwoFoot`.
const IMPACT_BLEND_SECONDS: f32 = 0.5;
/// `kLandingTimeToBlendToLandPose`.
const LAND_POSE_SECONDS: f32 = f32::from_bits(0x3e4c_cccd);
/// `kLandingLandPoseBlendDelta`.
const LAND_POSE_STEP: f32 = f32::from_bits(0x3d23_d70a);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Operation {
    Locomotion,
    Dismount,
    ObAir,
    LandingOffBoardAir,
    RunoutFront,
    StandingJumpDescent,
    StandingJumpLandingCog,
    SteppingBoardNoBoard,
    PlayWipeoutRecoverAnim { seconds: f32 },
}

pub fn operation(a: &Attributes<'_>) -> Option<MotionOperation> {
    Some(MotionOperation::Skate2(match name(a) {
        "Locomotion" => Operation::Locomotion,
        "Dismount" => Operation::Dismount,
        "OBAir" => Operation::ObAir,
        "LandingOffBoardAir" => Operation::LandingOffBoardAir,
        "RunoutFront" => Operation::RunoutFront,
        "StandingJumpDescent" => Operation::StandingJumpDescent,
        "StandingJumpLandingCOG" => Operation::StandingJumpLandingCog,
        "SteppingBoardNoBoard" => Operation::SteppingBoardNoBoard,
        "PlayWipeoutRecoverAnim" => Operation::PlayWipeoutRecoverAnim {
            seconds: f32::from_bits(a.float_bits("transTime", 0)),
        },
        "ChooseRandomSketchyLanding" => {
            return Some(MotionOperation::Landing(
                super::motion_landing::Operation::ChooseRandomLanding {
                    count: SKETCHY_LANDINGS,
                },
            ))
        }
        _ => return None,
    }))
}

fn name<'a>(a: &'a Attributes<'_>) -> &'a str {
    a.text("name")
        .unwrap_or("")
        .trim_matches(|c: char| c.is_whitespace() || c == '\0')
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InitializeLocomotion {
    flags: Flags,
    starting_foot: u8,
}
impl InitializeLocomotion {
    pub fn parse(a: &Attributes<'_>) -> Self {
        let flag = |name| a.boolean_byte(name, 0) != 0;
        Self {
            flags: Flags {
                dismounting: flag("isDismounting"),
                landing: flag("isLanding"),
                runout_front: flag("isRunningOutFront"),
                runout_back: flag("isRunningOutBack"),
            },
            starting_foot: f32::from_bits(a.float_bits("startingFoot", 0)) as u8,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Condition {
    DoSprintMount,
    IsAirMountRequested,
    IsDismounting,
    IsInJumpAir { foot: u8 },
    IsLanding,
    IsLocomotionFootDown { foot: u8 },
    IsLocomotionQuitNotAllowed,
    IsPastLocomotionApex,
    IsRunningOut,
    IsTransitioning,
    LocomotionValid,
}
impl Condition {
    pub fn parse(a: &Attributes<'_>) -> Result<Option<Self>, String> {
        let foot = || match a.text("foot").unwrap_or("") {
            foot if foot.eq_ignore_ascii_case("right") => Ok(0),
            foot if foot.eq_ignore_ascii_case("left") => Ok(1),
            other => Err(format!("Unknown locomotion foot `{other}`")),
        };
        Ok(Some(match name(a) {
            "DoSprintMount" => Self::DoSprintMount,
            "IsAirMountRequested" => Self::IsAirMountRequested,
            "IsDismounting" => Self::IsDismounting,
            "IsInJumpAir" => Self::IsInJumpAir { foot: foot()? },
            "IsLanding" => Self::IsLanding,
            "IsLocomotionFootDown" => Self::IsLocomotionFootDown { foot: foot()? },
            "IsLocomotionQuitNotAllowed" => Self::IsLocomotionQuitNotAllowed,
            "IsPastLocomotionApex" => Self::IsPastLocomotionApex,
            "IsRunningOut" => Self::IsRunningOut,
            "IsTransitioning" => Self::IsTransitioning,
            "LocomotionValid" => Self::LocomotionValid,
            _ => return Ok(None),
        }))
    }
    pub fn evaluate(&self, host: &MotionHost) -> Result<bool, String> {
        let state = &host.skate2;
        let run = &state.locomotion;
        let mirrored = || {
            host.playback_context
                .is_mirrored
                .ok_or("Locomotion requires skater mirror state")
        };
        Ok(match self {
            Self::DoSprintMount => run.sprint_mount(),
            Self::IsAirMountRequested => run.air_mount_requested(),
            Self::IsDismounting => run.dismounting(),
            Self::IsInJumpAir { foot } => {
                run.in_jump_air(*foot, mirrored()?, state.settings()?.minimum_jump_air)
            }
            Self::IsLanding => run.landing(),
            Self::IsLocomotionFootDown { foot } => run.foot_down(*foot, mirrored()?),
            Self::IsLocomotionQuitNotAllowed => run.active && !run.quit_allowed(),
            Self::IsPastLocomotionApex => {
                run.jumping()
                    && host
                        .gameplay_conditions
                        .ok_or("IsPastLocomotionApex requires physical condition publication")?
                        .reached_apex
            }
            Self::IsRunningOut => run.running_out(),
            Self::IsTransitioning => host.animation.in_transition(),
            Self::LocomotionValid => {
                run.may_start()
                    && !host
                        .gameplay_conditions
                        .ok_or("LocomotionValid requires physical condition publication")?
                        .physics_wiping
            }
        })
    }
}

/// ActionGraph conditions.
#[derive(Clone, Debug, PartialEq)]
pub enum ActionGraphCondition {
    IsDismounting,
    IsDoneAirDismount,
    ObTimeToLand(NumericCondition),
}
impl ActionGraphCondition {
    pub fn parse(a: &Attributes<'_>) -> Option<Self> {
        Some(match name(a) {
            "IsDismounting" => Self::IsDismounting,
            "IsDoneAirDismount" => Self::IsDoneAirDismount,
            "OBTimeToLand" => Self::ObTimeToLand(super::condition_nodes::numeric(a)),
            _ => return None,
        })
    }
    pub fn evaluate(&self, host: &ActionHost) -> Result<bool, String> {
        Ok(match self {
            Self::IsDismounting => host
                .is_dismounting
                .ok_or("IsDismounting requires the MotionGraph dismount flag")?,
            Self::IsDoneAirDismount => {
                let dismounting = encode(b"OB_AirDismounting");
                !host.animation_attributes.iter().any(|a| a.name == dismounting)
            }
            Self::ObTimeToLand(numeric) => numeric.matches(
                host.gameplay_conditions
                    .ok_or("OBTimeToLand requires physical condition publication")?
                    .offboard_time_to_land,
            ),
        })
    }
}

/// Skate 2's vault values; a disc without them leaves the operations that need them reporting an error.
#[derive(Clone, Copy, Debug)]
struct Settings {
    /// `physics_state_offboard`: a shorter jump is no jump to mount from.
    minimum_jump_air: f32,
    /// `anim_motion`: sprint level gained and lost per update.
    sprint_steps: [f32; 2],
}
impl Settings {
    fn load(data: &Collections) -> Result<Self, String> {
        const MOTION: &str = "Hash_6C431580A70F4281";
        Ok(Self {
            minimum_jump_air: data.float(
                "physics_state_offboard",
                "default",
                "Hash_971E130C27193D76",
            )?,
            sprint_steps: [
                data.float("anim_motion", MOTION, "Hash_320F3450E99AB013")?,
                data.float("anim_motion", MOTION, "Hash_F2CDCA4243861327")?,
            ],
        })
    }
}

/// `physics_state_offboard_jump`: height of the body over the feet when a standing jump lands, by the height landed at.
#[derive(Clone, Copy, Debug)]
struct LandingHeight {
    x: [f32; 8],
    y: [f32; 8],
}
impl LandingHeight {
    fn load(data: &Collections) -> Result<Self, String> {
        // A four word header, then eight x and eight y.
        let words = data.words::<20>(
            "Hash_118B9162E0262FBF",
            "default",
            "Hash_0DBBA2EA14ABE028",
        )?;
        Ok(Self {
            x: std::array::from_fn(|i| f32::from_bits(words[4 + i])),
            y: std::array::from_fn(|i| f32::from_bits(words[12 + i])),
        })
    }
    fn at(&self, x: f32) -> f32 {
        let Some(upper) = self.x.iter().position(|v| *v > x) else {
            return self.y[7];
        };
        if upper == 0 {
            return self.y[0];
        }
        let t = (x - self.x[upper - 1]) / (self.x[upper] - self.x[upper - 1]);
        self.y[upper - 1] + (self.y[upper] - self.y[upper - 1]) * t
    }
}

/// `LandingOffBoardAir`: blends the air pose to a two foot landing and then to the landing pose.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct LandingAir {
    impact: f32,
    target: f32,
    close: f32,
    seconds: f32,
}
impl LandingAir {
    fn begin(landing_speed: f32) -> Self {
        Self {
            target: f32::from(u8::from(landing_speed.abs() > TWO_FOOT_LANDING_SPEED)),
            ..Self::default()
        }
    }
    fn update(&mut self, time_to_land: f32) {
        self.seconds += UPDATE_SECONDS;
        let span = self.target - self.impact;
        if (self.seconds > IMPACT_WAIT_SECONDS || time_to_land < IMPACT_BLEND_SECONDS)
            && self.impact < 1.0
            && span > 0.0
        {
            self.impact += (time_to_land / span).clamp(IMPACT_STEP[0], IMPACT_STEP[1]);
        }
        if time_to_land < LAND_POSE_SECONDS && self.close < 1.0 {
            self.close += LAND_POSE_STEP;
        }
    }
}

/// Owned by the MotionHost.
pub struct State {
    locomotion: Locomotion,
    /// `OBL_Mag` of this update; `None` where the graphs walk by a world direction.
    pub run_input: Option<f32>,
    landing_air: LandingAir,
    descent_pace: f32,
    settings: Result<Settings, String>,
    landing_height: Result<LandingHeight, String>,
}
impl State {
    pub fn load(data: &Collections) -> Self {
        Self {
            locomotion: Locomotion::default(),
            run_input: None,
            landing_air: LandingAir::default(),
            descent_pace: 1.0,
            settings: Settings::load(data),
            landing_height: LandingHeight::load(data),
        }
    }
    /// Once per graph update, before the graph runs.
    pub fn tick(&mut self) {
        self.locomotion.tick(UPDATE_SECONDS);
    }
    pub fn initialize(&mut self, hook: InitializeLocomotion) {
        self.locomotion.initialize(hook.flags, hook.starting_foot);
    }
    /// How hard the body is driven on the ground, 0 to 1: only the run moves it.
    pub fn ground_strength(&self) -> Option<f32> {
        self.run_input.map(|input| if self.locomotion.active { input.max(0.0) } else { 0.0 })
    }
    pub fn is_dismounting(&self) -> bool {
        self.locomotion.dismounting()
    }
    fn settings(&self) -> Result<&Settings, String> {
        self.settings.as_ref().map_err(Clone::clone)
    }
}

#[cfg(test)]
#[path = "motion_skate2_tests.rs"]
mod tests;
