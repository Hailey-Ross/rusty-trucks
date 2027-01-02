//! The objective API the translated conditions call (research b840, b841, b864), for one objective's evaluation.
//! Functions are matched by their last name segment (the data mixes `ObjectivePoints.X` and bare `X`). Functions not
//! ported yet return an error, so the condition gives its default, as a failing call does in retail.
use super::objectives::{Activation, Context, Objective, State};
use super::predicate::{Api, Error, Value};

pub struct ObjectiveApi<'a> {
    /// The interned API names (index = the program's function index).
    pub names: &'a [String],
    pub objective: &'a Objective,
    pub ctx: Context,
    /// A volume's id from its `DISTRICT|name` string (the game's trigger volumes).
    pub volume: &'a dyn Fn(&str) -> Option<u64>,
    /// The volumes the player is in now (IsInVolume).
    pub inside: &'a [u64],
    /// Every objective's state when the message arrived (Flow.GetObjectiveStatus, GetTotalNumCompletedObjectives).
    pub statuses: &'a [State],
    /// Flow changes the condition asked for, applied to the group after the message's passes [inferred timing].
    pub flow: &'a mut Vec<FlowCommand>,
    pub skater: SkaterFacts,
    /// Tricks completed (landed, announced) this frame (the ThisFrame variants; retail's ended list, b865 §1), as
    /// trick keys.
    pub tricks_this_frame: &'a [u64],
    /// Tricks announced this frame (BeganTrick / BeganTrickGroup; retail's began list, b865 §2).
    pub tricks_began: &'a [u64],
    /// Trick group key -> member trick keys (descendants joined, b863).
    pub trick_groups: &'a std::collections::BTreeMap<u64, std::collections::BTreeSet<u64>>,
    /// A trick or group name to its key (the Attrib hash the data uses).
    pub key: &'a dyn Fn(&str) -> u64,
    /// The world scripts as the objectives see them this frame.
    pub world: &'a WorldSnapshot,
}

/// What WorldScripting.GetSharedVars and Pedestrian.GetState read (research b1205): per instance guid a copy of its
/// shared vars table (82D03240 serializes the world script's table into the caller's state, so every call gets a
/// fresh copy and writes never reach the script), and per world script spawn handle its state (0 Idle, 1 KnockDown).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorldSnapshot {
    pub shared_vars: std::collections::BTreeMap<u64, Value>,
    pub ped_states: std::collections::BTreeMap<u64, i32>,
}

pub static NO_WORLD: WorldSnapshot =
    WorldSnapshot { shared_vars: std::collections::BTreeMap::new(), ped_states: std::collections::BTreeMap::new() };

/// Natives matched by their full name (another table has a function of the same last name: DMOs.CreateGuid).
pub const PORTED_FULL: &[&str] = &["WorldScripting.CreateGuid", "WorldScripting.GetSharedVars", "Pedestrian.GetState"];

/// The skater flags ObjectiveLocomotion / Wipeout read this frame (b864 §2.2 / §2.3), from the engine's state, and
/// the player's raw pad values (Input.*: 82C637B8, 82C63310 / 82C63430).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkaterFacts {
    pub in_air: bool,
    pub right_stick_y: f32,
    /// Left, right trigger, 0..1.
    pub triggers: [f32; 2],
    /// The manual held now: (tail, seconds) (Manual.*: 82C646B0 reads the time while the manual flag is set).
    pub manual: Option<(bool, f32)>,
    /// The pump controller's acceleration and whether the last pump was the player's (GetPumpingAcceleration
    /// 82C69588 reads objective +0x4C4, IsLastPumpUserControlled 82C695F0 the scoring state's +0x20+0x144).
    pub pump_acceleration: f32,
    pub last_pump_user: bool,
    /// The rail being ground now: its [spline id, type signature] (Grind.IsGrindingGUID 82C65D88 compares the
    /// argument with grind +0x40 / +0x48).
    pub grind_rail: Option<[u64; 2]>,
    pub in_sequence: bool,
    /// A sequence ended this frame with a clean landing (a banked, not wiped out line).
    pub sequence_completed: bool,
    pub wiping_out: bool,
    /// Wipeout.IsWipeoutOver (82C64890, b967 §1.2): in the bail and the pose output's over flag (+599) set, or the
    /// wipeout's auto-reset started (+0x44 / +0x45, b1026); the game side computes it (`challenge_objectives::wipeout_over`).
    pub wipeout_over: bool,
    /// The body tweak pose the last bail closed in (Hall of Meat P+0x3540; ObjectiveHOM.DidSpecificBodyTweakThisFrame
    /// 82C68880 compares its argument with it).
    pub bail_pose: Option<usize>,
    /// The last closed bail's Hall of Meat total (ObjectiveHOM.GetScore reads the record's P+0x34DC).
    pub bail_score: u32,
    /// The last closed bail's record for the other ObjectiveHOM getters.
    pub bail: crate::hall_of_meat::BailSummary,
    pub off_board: bool,
    pub went_off_board: bool,
    pub went_on_board: bool,
    /// In a grind or slide state (Grind.IsGrinding).
    pub grinding: bool,
    pub on_board: bool,
    /// Wheels on the ground (ground states, not air / grind / on foot).
    pub on_ground: bool,
    /// An air ended this frame without a wipeout (ObjectiveAir.AirCompleted; also the group's AirCompleted message).
    pub air_completed: bool,
    /// ObjectiveAir.GetTimeToGrind (82C65E70, b1013): while a grind is predicted on the center trajectory (air output
    /// +0x1BB), predicted contact time minus time in the air (+0xB4 - +0xB0), else [`NO_GRIND_TIME`].
    pub time_to_grind: f32,
    /// The board adjust now (82BE1AE8 copies the animation attribute packet's value: 1 left, 2 right, 3 up, 4 down,
    /// [`BOARD_ADJUST_UP`] ...), 0 for none (ObjectiveAir.IsDoingSpecificBoardAdjust 82C65FD0).
    pub board_adjust: u32,
    /// Follow the leader (b1006): the player's distance to each AI competitor (competitor 1 first), m; None = not there.
    pub competitor_distances: [Option<f32>; 4],
    /// Half turns of spin so far in this air (score state +0x3018; GetCurrentDegreesOfSpin 82C662E0, b894 §3).
    pub spin_half_turns: u32,
    /// Riding fakie now (Stance.IsFakie 82C63CB0 reads sk.T+0x9B, b894 §6).
    pub fakie: bool,
    /// Riding switch (Stance.IsSwitch, live sk.T+0x9D).
    pub switch: bool,
    /// The skater's stance setting is regular (Stance.IsRegular; IsGoofy is its opposite).
    pub regular: bool,
    /// An online session (ObjectiveGameInfo.IsOnlineGame); false in single player.
    pub online_game: bool,
    /// Left, right bumper held (Input.IsLeft / RightBumperHeld 82C63550 / 82C63628).
    pub bumpers: [bool; 2],
    /// Left, right stick deflection 0..1 (Input.IsLeft / RightStickHeld 82C639E0 / 82C63B48 compare it with the
    /// argument) and the raw right stick X (GetRawRightStickXValue 82C63700).
    pub sticks: [f32; 2],
    pub right_stick_x: f32,
    /// The skater's speed, m/s (ObjectiveLocomotion.GetSpeed) [inferred: the center of mass speed].
    pub speed: f32,
    /// The current manual's distance, m (Manual.ManualDistance 82C64368 reads sk.P+0x3C) [inferred: ours integrates
    /// the speed while the manual is held].
    pub manual_distance: f32,
    /// The running line's score (sk.P+0x6C) and the line that ended clean this frame, 0 otherwise
    /// (GetFinishedSequenceScore 82C65060 reads +0x6C while the SequenceCompleted flag is set).
    pub sequence_score: i32,
    pub finished_sequence_score: i32,
    /// AnywherePhoto.HasUserPlacedPhotographer / GetDistanceToPhotographer (82C61C58 / 82C61CC0, b1057): placed, and
    /// the player's root distance to the spot ([`super::photographer::NOT_PLACED`] when not placed).
    pub photographer_placed: bool,
    pub photographer_distance: f32,
    /// ObjectiveHOM.DidPushOffThisFrame / GetPushOffScore (82C68F60 / 82C68FF0, b1059): a push-off this evaluation
    /// (pose output +605) and its score (+588, read live).
    pub push_off: bool,
    pub push_off_score: f32,
    /// Gesture.IsGesturing (hom_indu_03): the skater record's gesture index (+0xBC) is not 37, "none" (doc 42).
    pub gesturing: bool,
    /// A security guard runs after the skater (the first Skate).
    pub chased: bool,
}

impl Default for SkaterFacts {
    fn default() -> Self {
        Self {
            in_air: false, right_stick_y: 0.0, triggers: [0.0; 2], manual: None, pump_acceleration: 0.0, last_pump_user: false,
            grind_rail: None, in_sequence: false, sequence_completed: false, wiping_out: false, wipeout_over: false, bail_pose: None, bail_score: 0, bail: crate::hall_of_meat::BailSummary::default(), off_board: false,
            went_off_board: false, went_on_board: false, grinding: false, on_board: false, on_ground: false,
            air_completed: false, time_to_grind: NO_GRIND_TIME, board_adjust: 0, competitor_distances: [None; 4],
            spin_half_turns: 0, fakie: false, switch: false, regular: true, online_game: false, bumpers: [false; 2], sticks: [0.0; 2], right_stick_x: 0.0, speed: 0.0,
            manual_distance: 0.0, sequence_score: 0, finished_sequence_score: 0, photographer_placed: false,
            photographer_distance: super::photographer::NOT_PLACED, push_off: false, push_off_score: 0.0,
            gesturing: false, chased: false,
        }
    }
}

/// GetTimeToGrind without a predicted grind (DAT_8206D108 = FLT_MAX, b1013 / b277).
pub const NO_GRIND_TIME: f32 = f32::MAX;
pub const BOARD_ADJUST_LEFT: u32 = 1;
pub const BOARD_ADJUST_RIGHT: u32 = 2;
pub const BOARD_ADJUST_UP: u32 = 3;
pub const BOARD_ADJUST_DOWN: u32 = 4;

/// Flow.ActivateObjective / DeactivateObjective / ResetObjective by 0-based objective index (b864 §2.5).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FlowCommand {
    Activate(usize),
    Deactivate(usize),
    Reset(usize),
    /// Reset.ResetAllObjectives (82C63FC0 -> 82C6F430): every objective fully reset and inactive.
    ResetAll,
    /// Reset.FailAllObjectives (82C64030, b864): every objective not inactive becomes failed (0x10).
    FailAll,
    /// ObjectivePoints.AwardSequencePointsImmediately (82C653D0 sets obj+0xF88): after the evaluation the objective
    /// gains the running line's score once (82C752A8, b894 §4).
    AwardImmediately { score: i32 },
    /// ObjectiveGameInfo.SetFractionValue (82C69418): the current objective's HUD counter (+0x508), one argument rounded
    /// to an int (default 0); the total is the objective's FractionTotal.
    Fraction(i32),
    /// Leader.AddFollowIndicator / RemoveFollowIndicator: the trail over the leader (b1006 / b566 style trail_follow).
    /// Retail adds {competitor, kind 0, active} to the indicator manager's actor list (82D4F470 via 82C6CC00), which the
    /// render side draws as a `trail_skatewith` ribbon (82D4FAD0, 827AEC80).
    FollowIndicator { competitor: u32, on: bool },
}

/// The functions this API answers (last name segment). A group whose programs call anything else does not run:
/// an unported call errors, and an erroring completion condition defaults to true (retail), so it would complete
/// at once.
pub const PORTED: &[&str] = &["IsGesturing", "GetBoneState", "DidPushOffThisFrame", "GetPushOffScore", "HasUserPlacedPhotographer", "GetDistanceToPhotographer", "NumUniqueTrickDone", "GetCurrentDegreesOfSpin", "GetDegreesOfSpin", "IsFakie", "GetNumBodyFlips", "IsSwitch", "IsRegular", "IsGoofy", "IsOnlineGame", "FailAllObjectives", "IsLeftBumperHeld", "IsRightBumperHeld", "IsLeftStickHeld", "IsRightStickHeld", "GetRawRightStickXValue", "GetSpeed", "ManualDistance", "GetSequencePoints", "GetFinishedSequenceScore", "AwardSequencePointsImmediately", "print", "GetNumDMOsHit", "IsWipeoutOver", "ResetAllObjectives", "DidSpecificBodyTweakThisFrame", "GetScore", "GetWipeoutDuration", "GetNumVehiclesHit", "GetNumPedestriansHit", "GetNumBonesAtDamageLevel", "GetNumBonesGTOEDamageLevel", "GetDistanceToNearestAISkater", "GetDistanceToSkater", "AddFollowIndicator", "RemoveFollowIndicator","BeganTrick", "BeganTrickGroup", "GetTimeToGrind", "IsDoingSpecificBoardAdjust", "EnteredVolume", "IsInVolume", "IsSequenceNewlyCompletePoints", "GetGroupAccumulatedPoints",
    "GetGroupPointsRequirement", "GetAccumulatedPoints", "ActivateObjective", "DeactivateObjective", "ResetObjective",
    "GetObjectiveStatus", "GetTotalNumCompletedObjectives", "IsInSequence", "SequenceCompleted", "IsWipingOut",
    "IsOffBoard", "WentOffBoard", "WentOnBoard", "JustUsedSessionMarker", "JustSetSessionMarker", "SetFractionValue",
    "DidSpecificTrick", "DidSpecificTrickGroup", "DidSpecificTrickThisFrame", "DidSpecificTrickGroupThisFrame",
    "GetNumTricksDoneInTrickGroup", "IsGrinding", "IsOnBoard", "IsOnGround", "AirCompleted", "IsInAir",
    "GetRawRightStickYValue", "IsLeftTriggerHeld", "IsRightTriggerHeld", "TailManualTime", "NoseManualTime",
    "ManualTime", "IsManualing", "IsNoseManualing", "IsTailManualing", "GetNumPushes", "DidAchievement", "GetNumAchievements", "DidAchievementOfGroup", "GetNumAchievementsOfGroup", "GetPumpingAcceleration", "IsLastPumpUserControlled", "IsGrindingGUID",
    "GetLastGrindLength", "GetTotalGrindLength", "GetMaxGrindLengthInSequence", "GetTotalGrindLengthInSequence", "DidSpecificGrind",
    "GetLastGrind", "GetTotalGrind", "GetLastSpin", "GetTotalSpin", "GetLastAirTime", "GetTotalAirTime", "GetLastJumpDistance", "GetLastSlide", "GetTotalSlide",
    "GetLastAirHeight", "GetLastAirSeconds", "GetLastGrabSeconds", "GetLastSpinDegrees", "GetLastTweak", "GetNumGrindsOver",
    "DidTricksInARow", "GetLineTimerScore", "EnteredVolumeInLine", "GetNumVolumesEnteredInLine", "IsChased"];

fn name_arg(args: &[Value]) -> Result<&str, Error> {
    match args.first() {
        Some(Value::Str(s)) => Ok(s.as_ref()),
        _ => Err(Error::Type("a trick or group name")),
    }
}

fn index(args: &[Value]) -> Result<usize, Error> {
    match args.first() {
        Some(Value::Num(n)) if *n >= 0.0 => Ok(*n as usize),
        _ => Err(Error::Type("an objective index")),
    }
}

pub fn ported(name: &str) -> bool {
    PORTED_FULL.contains(&name) || super::park::NATIVES.contains(&name) || PORTED.contains(&name.rsplit('.').next().unwrap_or(name))
}

fn num(n: i32) -> Value {
    Value::Num(n as f32)
}

fn num_f(n: f32) -> Value {
    Value::Num(n)
}

impl Api for ObjectiveApi<'_> {
    fn call(&mut self, func: u16, args: &[Value]) -> Result<Value, Error> {
        let name = self.names.get(func as usize).map(String::as_str).unwrap_or("");
        let short = name.rsplit('.').next().unwrap_or(name);
        match name {
            // CreateGuid 82C64F98: arg 1 as a signed 64-bit decimal string, as a uint64 userdata.
            "WorldScripting.CreateGuid" => {
                let text = match args.first() {
                    Some(Value::Str(s)) => s.to_string(),
                    Some(Value::Num(n)) => format!("{}", *n as i64),
                    _ => return Err(Error::Type("CreateGuid needs a guid string")),
                };
                return text.trim().parse::<i64>().map(|g| Value::Handle(g as u64)).map_err(|_| Error::Type("CreateGuid: not a number"));
            }
            // GetSharedVars 82D03FF0: nil for an unknown instance, else a copy of its table.
            "WorldScripting.GetSharedVars" => {
                let Some(Value::Handle(g)) = args.first() else { return Err(Error::Type("GetSharedVars needs a guid")) };
                return Ok(self.world.shared_vars.get(g).cloned().unwrap_or(Value::Nil));
            }
            // GetState 828A9B18: 1 (KnockDown) for a knocked down world script ped, else 0.
            "Pedestrian.GetState" => {
                let Some(Value::Handle(h)) = args.first() else { return Ok(num(0)) };
                return Ok(num(self.world.ped_states.get(h).copied().unwrap_or(0)));
            }
            _ => {}
        }
        Ok(match short {
            // EnteredVolume(world id, "DISTRICT|name"): entered while active; a per-sequence objective (mode 5)
            // reads this sequence's list (b841 §2).
            "EnteredVolume" => {
                let Some(Value::Str(volume)) = args.get(1) else { return Err(Error::Type("EnteredVolume needs a volume name")) };
                let Some(id) = (self.volume)(volume) else { return Ok(Value::Bool(false)) };
                let list = if self.objective.definition.activation == Activation::Sequence {
                    &self.objective.records.entered_in_sequence
                } else {
                    &self.objective.records.entered
                };
                Value::Bool(list.contains(&id))
            }
            // IsInVolume(world id, "DISTRICT|name"): the player is in it now (b864 §4).
            "IsInVolume" => {
                let Some(Value::Str(volume)) = args.get(1) else { return Err(Error::Type("IsInVolume needs a volume name")) };
                Value::Bool((self.volume)(volume).is_some_and(|id| self.inside.contains(&id)))
            }
            // 82C652A0: context +8 and +9.
            "IsSequenceNewlyCompletePoints" => Value::Bool(self.ctx.sequence && self.ctx.newly_complete),
            "GetGroupAccumulatedPoints" => num(self.ctx.group_points),
            // 82C69DE8 (b953): the group's committed unique tricks plus the last clean line's candidate.
            "NumUniqueTrickDone" => num(self.ctx.unique_tricks),
            // 82C68560 (b1059): the bone's damage level (-1 none, 0..5 EDamageLevel) of the bail record; ours: the last
            // closed bail's levels [inferred: retail reads the record live]. An index outside the 25 bones reads -1.
            "GetBoneState" => num(index(args).ok().and_then(|i| self.skater.bail.levels.get(i)).map_or(-1, |l| i32::from(*l))),
            "DidPushOffThisFrame" => Value::Bool(self.skater.push_off),
            "IsGesturing" => Value::Bool(self.skater.gesturing),
            "GetPushOffScore" => Value::Num(self.skater.push_off_score),
            "HasUserPlacedPhotographer" => Value::Bool(self.skater.photographer_placed),
            "GetDistanceToPhotographer" => Value::Num(if self.skater.photographer_placed { self.skater.photographer_distance } else { super::photographer::NOT_PLACED }),
            "GetGroupPointsRequirement" => num(self.ctx.requirement),
            "GetAccumulatedPoints" => num(self.objective.points),
            // 82C630A0: true for an inactive, armed or active objective (an inactive one activates).
            "ActivateObjective" => {
                let i = index(args)?;
                let ok = matches!(self.statuses.get(i), Some(State::Inactive | State::Armed | State::Active));
                if ok {
                    self.flow.push(FlowCommand::Activate(i));
                }
                Value::Bool(ok)
            }
            "DeactivateObjective" => {
                self.flow.push(FlowCommand::Deactivate(index(args)?));
                Value::Nil
            }
            "ResetObjective" => {
                self.flow.push(FlowCommand::Reset(index(args)?));
                Value::Nil
            }
            "ResetAllObjectives" => {
                self.flow.push(FlowCommand::ResetAll);
                Value::Nil
            }
            "FailAllObjectives" => {
                self.flow.push(FlowCommand::FailAll);
                Value::Nil
            }
            "IsWipeoutOver" => Value::Bool(self.skater.wipeout_over),
            "DidSpecificBodyTweakThisFrame" => Value::Bool(self.skater.bail_pose == Some(index(args)?)),
            "GetScore" if name.starts_with("ObjectiveHOM.") => num(self.skater.bail_score as i32),
            // the ObjectiveHOM record getters of the last closed bail (b880 §3)
            "GetWipeoutDuration" => Value::Num(self.skater.bail.duration),
            "GetNumVehiclesHit" => num(self.skater.bail.vehicles as i32),
            "GetNumPedestriansHit" => num(self.skater.bail.peds as i32),
            "GetNumDMOsHit" => num(self.skater.bail.objects as i32),
            "GetNumBonesAtDamageLevel" => num(self.skater.bail.bones_at(index(args)? as i8) as i32),
            "GetNumBonesGTOEDamageLevel" => num(self.skater.bail.bones_at_least(index(args)? as i8) as i32),
            "GetObjectiveStatus" => self.statuses.get(index(args)?).map_or(Value::Nil, |s| num(*s as i32)),
            "GetTotalNumCompletedObjectives" => num(self.statuses.iter().filter(|s| **s == State::Complete).count() as i32),
            "IsInSequence" => Value::Bool(self.skater.in_sequence),
            "SequenceCompleted" => Value::Bool(self.skater.sequence_completed),
            "IsWipingOut" => Value::Bool(self.skater.wiping_out),
            "IsOffBoard" => Value::Bool(self.skater.off_board),
            "WentOffBoard" => Value::Bool(self.skater.went_off_board),
            "WentOnBoard" => Value::Bool(self.skater.went_on_board),
            "IsGrinding" => Value::Bool(self.skater.grinding),
            "IsOnBoard" => Value::Bool(self.skater.on_board),
            "IsOnGround" => Value::Bool(self.skater.on_ground),
            "AirCompleted" => Value::Bool(self.skater.air_completed),
            "IsInAir" => Value::Bool(self.skater.in_air),
            // The raw value as our pad reports it (up positive); retail's sign is in 8255E010, not read [inferred].
            "GetRawRightStickYValue" => Value::Num(self.skater.right_stick_y),
            // Seconds the current manual of that kind has been held, 0 otherwise [inferred: retail's per-trick time].
            "TailManualTime" => num_f(self.skater.manual.filter(|m| m.0).map_or(0.0, |m| m.1)),
            "NoseManualTime" => num_f(self.skater.manual.filter(|m| !m.0).map_or(0.0, |m| m.1)),
            "ManualTime" => num_f(self.skater.manual.map_or(0.0, |m| m.1)),
            // 82C64230 / 82C643F0 / 82C645F0 (research b894, b953): the manual distance is above 0, the nose / tail bit
            // picks the side. Ours measures the manual's time, so the first held tick differs [inferred].
            "IsManualing" => Value::Bool(self.skater.manual.is_some_and(|m| m.1 > 0.0)),
            "IsNoseManualing" => Value::Bool(self.skater.manual.is_some_and(|m| !m.0 && m.1 > 0.0)),
            "IsTailManualing" => Value::Bool(self.skater.manual.is_some_and(|m| m.0 && m.1 > 0.0)),
            "GetNumPushes" => num(self.objective.records.pushes as i32),
            // ObjectiveContextual (b1100): DidAchievement / GetNumAchievements(entity, type) match rec+0 and rec+12
            // (82C6C780 / 82C6C900), the OfGroup pair (group, type) match rec+0 and rec+4 (82C6C6C0 / 82C6C840).
            "DidAchievement" | "GetNumAchievements" | "DidAchievementOfGroup" | "GetNumAchievementsOfGroup" => {
                let arg = |i: usize| match args.get(i) {
                    Some(Value::Num(n)) => Ok(n.round() as i64 as u32),
                    _ => Err(Error::Type("a number")),
                };
                let (key, kind) = (arg(0)?, arg(1)?);
                let of_group = short.ends_with("OfGroup");
                let n = self.objective.records.contextual.iter()
                    .filter(|r| r.achievement == kind && if of_group { r.group == key } else { r.entity == key }).count();
                if short.starts_with("Did") { Value::Bool(n > 0) } else { num(n as i32) }
            }
            // The current pump controller values [inferred: retail keeps the last pump's per objective].
            "GetPumpingAcceleration" => num_f(self.skater.pump_acceleration),
            "IsLastPumpUserControlled" => Value::Bool(self.skater.last_pump_user),
            // The argument is a decimal retail id string (parsed by 82AE8F78, as the volume ids are).
            "IsGrindingGUID" => {
                let id = name_arg(args)?.trim().parse::<u64>().map_err(|_| Error::Type("a rail id"))?;
                Value::Bool(self.skater.grind_rail.is_some_and(|g| g.contains(&id)))
            }
            // 82C65A68: the argument as a number (anything else 0), compared with each ground id as a double.
            "DidSpecificGrind" => {
                // A rail id written as text keeps all its digits.
                let id = match args.first() {
                    Some(Value::Num(n)) => *n as f64,
                    Some(Value::Str(s)) => s.trim().parse().unwrap_or(0.0),
                    _ => 0.0,
                };
                Value::Bool(self.objective.records.grinded.iter().any(|&g| g as f64 == id))
            }
            "IsLeftTriggerHeld" | "IsRightTriggerHeld" => {
                let threshold = match args.first() { Some(Value::Num(t)) => *t, _ => 0.0 };
                let value = self.skater.triggers[usize::from(short == "IsRightTriggerHeld")];
                Value::Bool(threshold <= value)
            }
            // obj +0x48C / +0x48D: the marker used / set since the last group tick (b894).
            "JustUsedSessionMarker" => Value::Bool(self.objective.records.used_marker),
            "JustSetSessionMarker" => Value::Bool(self.objective.records.set_marker),
            // b863 §2: the objective's tricks since it activated / was reset (82C66810 / 82C668F0), or this frame's
            // records (82C66DB0 / 82C66ED0); a group matches through its members (an unknown group matches nothing).
            "DidSpecificTrick" => Value::Bool(self.objective.records.tricks.contains(&(self.key)(name_arg(args)?))),
            "DidSpecificTrickThisFrame" => Value::Bool(self.tricks_this_frame.contains(&(self.key)(name_arg(args)?))),
            "GetTimeToGrind" => num_f(self.skater.time_to_grind),
            // 82C65FD0: a number argument equal to the board adjust now (a non-number compares a default and is false).
            "IsDoingSpecificBoardAdjust" => match args.first() {
                Some(Value::Num(n)) => Value::Bool(*n == self.skater.board_adjust as f32),
                _ => Value::Bool(false),
            },
            // 82C670D8 / 82C671D8: this frame's began records (the announce edge), exact key or group member.
            "BeganTrick" => Value::Bool(self.tricks_began.contains(&(self.key)(name_arg(args)?))),
            "BeganTrickGroup" => {
                let key = (self.key)(name_arg(args)?);
                Value::Bool(self.trick_groups.get(&key).is_some_and(|m| self.tricks_began.iter().any(|t| m.contains(t))))
            }
            "DidSpecificTrickGroup" | "DidSpecificTrickGroupThisFrame" | "GetNumTricksDoneInTrickGroup" => {
                let empty = std::collections::BTreeSet::new();
                let members = self.trick_groups.get(&(self.key)(name_arg(args)?)).unwrap_or(&empty);
                let count = if short == "DidSpecificTrickGroupThisFrame" {
                    self.tricks_this_frame.iter().filter(|t| members.contains(t)).count()
                } else {
                    self.objective.records.tricks.iter().filter(|t| members.contains(t)).count()
                };
                if short == "GetNumTricksDoneInTrickGroup" { num(count as i32) } else { Value::Bool(count > 0) }
            }
            // Follow the leader (b1006): the nearest AI competitor's distance (FTL rows fail at their max follow
            // distance), or competitor n's (ftl_indu_02 asks for 1). No competitor: 0 [ours: never a failure].
            "GetDistanceToNearestAISkater" => {
                num_f(self.skater.competitor_distances.iter().flatten().copied().reduce(f32::min).unwrap_or(0.0))
            }
            "GetDistanceToSkater" => {
                let n = match args.first() { Some(Value::Num(n)) if *n >= 1.0 => *n as usize, _ => return Err(Error::Type("a competitor number")) };
                num_f(self.skater.competitor_distances.get(n - 1).copied().flatten().unwrap_or(0.0))
            }
            "AddFollowIndicator" | "RemoveFollowIndicator" => {
                let competitor = match args.first() { Some(Value::Num(n)) if *n >= 0.0 => *n as u32, _ => 0 };
                self.flow.push(FlowCommand::FollowIndicator { competitor, on: short == "AddFollowIndicator" });
                Value::Nil
            }
            "SetFractionValue" => {
                let count = match args.first() { Some(Value::Num(v)) => v.round() as i32, _ => 0 };
                self.flow.push(FlowCommand::Fraction(count));
                Value::Nil
            }
            // b894 §3: the live half turns as degrees; the last clean air's spin while active (obj+0x470).
            "GetCurrentDegreesOfSpin" => num((self.skater.spin_half_turns * 180) as i32),
            "GetDegreesOfSpin" => num(self.objective.records.air_spin_degrees as i32),
            "IsFakie" => Value::Bool(self.skater.fakie),
            // b894 §3 / §6: the last clean air's body flips (obj+0x474); riding switch (live sk.T+0x9D); the stance setting
            // (IsRegular / IsGoofy 82C63DD0 / 82C63EA0), not the riding stance.
            "GetNumBodyFlips" => num(self.objective.records.air_body_flips as i32),
            "IsSwitch" => Value::Bool(self.skater.switch),
            "IsRegular" => Value::Bool(self.skater.regular),
            "IsGoofy" => Value::Bool(!self.skater.regular),
            // ObjectiveGameInfo.IsOnlineGame (82C69390): the session's online flag.
            "IsOnlineGame" => Value::Bool(self.skater.online_game),
            "IsLeftBumperHeld" | "IsRightBumperHeld" => Value::Bool(self.skater.bumpers[usize::from(short == "IsRightBumperHeld")]),
            "IsLeftStickHeld" | "IsRightStickHeld" => {
                let threshold = match args.first() { Some(Value::Num(t)) => *t, _ => 0.0 };
                Value::Bool(self.skater.sticks[usize::from(short == "IsRightStickHeld")] >= threshold)
            }
            "GetRawRightStickXValue" => num_f(self.skater.right_stick_x),
            "GetSpeed" => num_f(self.skater.speed),
            "ManualDistance" => num_f(self.skater.manual.map_or(0.0, |_| self.skater.manual_distance)),
            // obj+0x2B8: the last clean line's score while active, 0 from the next line's begin (82C64FE0).
            "GetSequencePoints" => num(self.objective.records.sequence_points),
            "GetLastGrindLength" => num_f(self.objective.records.last_grind_length),
            "GetTotalGrindLength" => num_f(self.objective.records.total_grind_length),
            "GetMaxGrindLengthInSequence" => num_f(self.objective.records.max_grind_in_sequence),
            "GetTotalGrindLengthInSequence" => num_f(self.objective.records.total_grind_in_sequence),
            // The first Skate's film goals (ObjectiveFilm.*, written by tools/older_games/skate1_films.py).
            "GetLastGrind" => num(self.objective.records.film.grind.last),
            "GetTotalGrind" => num(self.objective.records.film.grind.total),
            "GetLastSpin" => num(self.objective.records.film.spin.last),
            "GetTotalSpin" => num(self.objective.records.film.spin.total),
            "GetLastAirTime" => num(self.objective.records.film.air_time.last),
            "GetTotalAirTime" => num(self.objective.records.film.air_time.total),
            "GetLastSlide" => num(self.objective.records.film.slide.last),
            "GetTotalSlide" => num(self.objective.records.film.slide.total),
            "GetLastJumpDistance" => num_f(self.objective.records.film.jump),
            // The first Skate's lessons (tools/older_games/skate1_lessons.py).
            "GetLastAirHeight" => num_f(self.objective.records.film.height),
            "GetLastAirSeconds" => num_f(self.objective.records.film.seconds),
            "GetLastGrabSeconds" => num_f(self.objective.records.film.grab),
            "GetLastSpinDegrees" => num(self.objective.records.film.degrees as i32),
            "GetLastTweak" => num_f(self.objective.records.film.tweak),
            "GetNumGrindsOver" => {
                let Some(Value::Num(length)) = args.first() else { return Err(Error::Type("GetNumGrindsOver needs a length")) };
                num(self.objective.records.film.grinds.iter().filter(|g| f64::from(**g) > f64::from(*length)).count() as i32)
            }
            "DidTricksInARow" => {
                let mut wanted = Vec::new();
                for i in 0..args.len() {
                    wanted.push((self.key)(name_arg(&args[i..])?));
                }
                let is = |want: &u64, done: &u64| want == done || self.trick_groups.get(want).is_some_and(|m| m.contains(done));
                let line: Vec<u64> = self.objective.records.tricks_in_sequence.iter().copied().collect();
                Value::Bool(!wanted.is_empty() && line.windows(wanted.len()).any(|w| wanted.iter().zip(w).all(|(a, b)| is(a, b))))
            }
            "GetFinishedSequenceScore" => num(self.skater.finished_sequence_score),
            "IsChased" => Value::Bool(self.skater.chased),
            "GetLineTimerScore" => num(self.objective.records.line_points),
            // (world id, "DISTRICT|name"), once or several times.
            "EnteredVolumeInLine" | "GetNumVolumesEnteredInLine" => {
                let mut count = 0;
                for pair in args.chunks(2) {
                    let Some(Value::Str(volume)) = pair.get(1) else { return Err(Error::Type("a volume name after each id")) };
                    count += i32::from((self.volume)(volume).is_some_and(|id| self.objective.records.entered_in_line.contains(&id)));
                }
                if short == "EnteredVolumeInLine" { Value::Bool(count > 0) } else { num(count) }
            }
            // 82C653D0: obj+0xF88 = OptBoolean(1, false); the next evaluation adds the score once (82C753E4).
            "AwardSequencePointsImmediately" => {
                if matches!(args.first(), Some(Value::Bool(true))) {
                    self.flow.push(FlowCommand::AwardImmediately { score: self.skater.sequence_score });
                }
                Value::Nil
            }
            // Lua print: a debug line in the data, no effect.
            "print" => Value::Nil,
            _ => return Err(Error::Api(format!("{name} is not ported"))),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::challenges::objectives::{Definition, Records, MASK_BYTES};
    use crate::challenges::predicate::{condition, ArithOp, CmpOp, Expr, Program, Stmt};

    fn spot(entered: &[u64]) -> Objective {
        let records = Records { entered_in_sequence: entered.iter().copied().collect(), ..Default::default() };
        Objective { definition: Definition { activation: Activation::Sequence, mask: [false; MASK_BYTES], failure_first: false, completes_group: false },
            state: State::Active, records, points: 0, linger: 0 }
    }

    #[test]
    fn the_ots_conditions_read_volumes_and_points() {
        let names = ["ObjectiveTrigger.EnteredVolume".to_owned(), "ObjectivePoints.IsSequenceNewlyCompletePoints".to_owned(),
            "GetGroupAccumulatedPoints".to_owned(), "GetGroupPointsRequirement".to_owned()];
        let volume = |n: &str| (n == "DIST_DownTown|ots_a_spotvolume_01").then_some(5u64);
        let entered = Program { locals: 0, body: vec![Stmt::Return(Expr::Api { func: 0, args: vec![
            Expr::Lit(Value::Str("1".into())), Expr::Lit(Value::Str("DIST_DownTown|ots_a_spotvolume_01".into()))] })] };
        let points = Program { locals: 0, body: vec![Stmt::Return(Expr::Cmp(CmpOp::Ge,
            Box::new(Expr::Api { func: 2, args: vec![] }), Box::new(Expr::Api { func: 3, args: vec![] })))] };
        let newly = Program { locals: 0, body: vec![Stmt::Return(Expr::Api { func: 1, args: vec![] })] };
        let ctx = Context { sequence: true, newly_complete: true, group_points: 1200, requirement: 1000, unique_tricks: 0 };
        let run = |p: &Program, o: &Objective, ctx: Context| {
            condition(p, &mut ObjectiveApi { world: &NO_WORLD, names: &names, objective: o, ctx, volume: &volume, inside: &[], statuses: &[],
                flow: &mut Vec::new(), skater: SkaterFacts::default(), tricks_this_frame: &[], tricks_began: &[], trick_groups: &Default::default(),
                key: &|_: &str| 0u64 }, &mut [], &mut [], false)
        };
        assert!(run(&entered, &spot(&[5]), ctx) && !run(&entered, &spot(&[4]), ctx));
        assert!(run(&points, &spot(&[]), ctx));
        assert!(!run(&points, &spot(&[]), Context { group_points: 900, ..ctx }));
        assert!(run(&newly, &spot(&[]), ctx) && !run(&newly, &spot(&[]), Context { newly_complete: false, ..ctx }));
        assert!(ported("ObjectiveTrigger.IsInVolume") && !ported("Tricks.DidSpecificTrickgroup"), "retail's typo stays unported");
    }

    #[test]
    fn trick_calls_match_keys_and_group_members() {
        let names = ["Tricks.DidSpecificTrick".to_owned(), "Tricks.DidSpecificTrickGroup".to_owned(),
            "Tricks.DidSpecificTrickGroupThisFrame".to_owned()];
        let key = |n: &str| -> u64 { match n { "kickflip" => 1, "fliptricks" => 10, "grabs" => 20, _ => 99 } };
        let groups = std::collections::BTreeMap::from([(10u64, [1u64, 2].into()), (20u64, [5u64].into())]);
        let mut o = spot(&[]);
        o.records.tricks.push_back(1);
        let call = |func: u16, arg: &str, o: &Objective, frame: &[u64]| {
            let p = Program { locals: 0, body: vec![Stmt::Return(Expr::Api { func, args: vec![Expr::Lit(Value::Str(arg.into()))] })] };
            condition(&p, &mut ObjectiveApi { world: &NO_WORLD, names: &names, objective: o, ctx: Context::default(), volume: &|_: &str| None, inside: &[],
                statuses: &[], flow: &mut Vec::new(), skater: SkaterFacts::default(), tricks_this_frame: frame, tricks_began: &[],
                trick_groups: &groups, key: &key }, &mut [], &mut [], false)
        };
        assert!(call(0, "kickflip", &o, &[]) && !call(0, "heelflip", &o, &[]));
        assert!(call(1, "fliptricks", &o, &[]) && !call(1, "grabs", &o, &[]));
        assert!(call(2, "grabs", &o, &[5]) && !call(2, "fliptricks", &o, &[5]));
    }

    #[test]
    fn hom_peds_count_knocked_down_world_script_peds_from_the_shared_vars_copy() {
        use std::collections::BTreeMap;
        use std::sync::Arc;
        let names = ["WorldScripting.CreateGuid".to_owned(), "WorldScripting.GetSharedVars".to_owned(), "Pedestrian.GetState".to_owned()];
        let o = spot(&[]);
        let s = |x: &str| Expr::Lit(Value::Str(x.into()));
        let n = |x: f32| Expr::Lit(Value::Num(x));
        let idx = |t: Expr, k: Expr| Expr::Index(Box::new(t), Box::new(k));
        // hom_indu_02: for i = 1, vars.numpeds do if GetState(vars.pedHandles[i]) == 1 then count = count + 1 end end
        let p = Program { locals: 4, body: vec![
            Stmt::SetLocal(0, Expr::Api { func: 0, args: vec![s("3202084649600091164")] }),
            Stmt::SetLocal(1, Expr::Api { func: 1, args: vec![Expr::Local(0)] }),
            Stmt::SetLocal(3, n(0.0)),
            Stmt::For { local: 2, start: n(1.0), limit: idx(Expr::Local(1), s("numpeds")), step: n(1.0), body: vec![
                Stmt::If { arms: vec![(Expr::Cmp(CmpOp::Eq, Box::new(Expr::Api { func: 2, args: vec![idx(idx(Expr::Local(1), s("pedHandles")), Expr::Local(2))] }), Box::new(n(1.0))),
                    vec![Stmt::SetLocal(3, Expr::Arith(ArithOp::Add, Box::new(Expr::Local(3)), Box::new(n(1.0))))])], otherwise: vec![] },
            ] },
            Stmt::Return(Expr::Cmp(CmpOp::Ge, Box::new(Expr::Local(3)), Box::new(n(2.0)))),
        ] };
        let guid = 0x2C70_1706_0025_041C_u64;
        let vars = |handles: &[u64]| Value::Record(Arc::new(BTreeMap::from([
            (Arc::from("numpeds"), Value::Num(handles.len() as f32)),
            (Arc::from("pedHandles"), Value::List(handles.iter().map(|h| Value::Handle(*h)).collect::<Vec<_>>().into())),
        ])));
        let run = |world: &WorldSnapshot| {
            let mut flow = Vec::new();
            condition(&p, &mut ObjectiveApi { world, names: &names, objective: &o, ctx: Context::default(), volume: &|_: &str| None,
                inside: &[], statuses: &[], flow: &mut flow, skater: SkaterFacts::default(), tricks_this_frame: &[], tricks_began: &[],
                trick_groups: &Default::default(), key: &|_: &str| 0u64 }, &mut [], &mut [], false)
        };
        let mut world = WorldSnapshot { shared_vars: BTreeMap::from([(guid, vars(&[3, 4, 5]))]), ped_states: BTreeMap::from([(3, 1), (4, 0), (5, 1)]) };
        assert!(run(&world), "two of three peds knocked down");
        world.ped_states.insert(5, 0);
        assert!(!run(&world), "one is not enough");
        world.shared_vars.clear();
        assert!(!run(&world), "unknown instance: nil vars, the loop errors and the condition takes its default");
        assert!(ported("WorldScripting.CreateGuid") && ported("Pedestrian.GetState") && !ported("DMOs.CreateGuid"));
        assert!(ported("Terrain.Spawn") && ported("ObjectDropper.IsInDropper") && !ported("Terrain.SetTransparent"));
    }

    #[test]
    fn leader_calls_read_competitor_distances_and_push_the_indicator() {
        let names = ["Leader.GetDistanceToNearestAISkater".to_owned(), "Leader.GetDistanceToSkater".to_owned(),
            "Leader.AddFollowIndicator".to_owned(), "Leader.RemoveFollowIndicator".to_owned()];
        let o = spot(&[]);
        let far = |func: u16, args: Vec<Expr>, limit: f32, d: [Option<f32>; 4], flow: &mut Vec<FlowCommand>| {
            let p = Program { locals: 0, body: vec![Stmt::Return(Expr::Cmp(CmpOp::Ge,
                Box::new(Expr::Api { func, args }), Box::new(Expr::Lit(Value::Num(limit)))))] };
            condition(&p, &mut ObjectiveApi { world: &NO_WORLD, names: &names, objective: &o, ctx: Context::default(), volume: &|_: &str| None,
                inside: &[], statuses: &[], flow, skater: SkaterFacts { competitor_distances: d, ..Default::default() },
                tricks_this_frame: &[], tricks_began: &[], trick_groups: &Default::default(), key: &|_: &str| 0u64 },
                &mut [], &mut [], false)
        };
        let mut flow = Vec::new();
        let d = [Some(60.0), Some(30.0), None, None];
        assert!(!far(0, vec![], 40.0, d, &mut flow), "nearest competitor is 30 m away");
        assert!(far(0, vec![], 40.0, [Some(60.0), None, None, None], &mut flow));
        assert!(far(1, vec![Expr::Lit(Value::Num(1.0))], 50.0, d, &mut flow) && !far(1, vec![Expr::Lit(Value::Num(2.0))], 50.0, d, &mut flow));
        assert!(!far(0, vec![], 40.0, [None; 4], &mut flow), "no competitor never fails");
        let call = |func: u16, flow: &mut Vec<FlowCommand>| {
            let p = Program { locals: 0, body: vec![Stmt::Call(Expr::Api { func, args: vec![Expr::Lit(Value::Num(1.0))] }), Stmt::Return(Expr::Lit(Value::Bool(true)))] };
            condition(&p, &mut ObjectiveApi { world: &NO_WORLD, names: &names, objective: &o, ctx: Context::default(), volume: &|_: &str| None,
                inside: &[], statuses: &[], flow, skater: SkaterFacts::default(), tricks_this_frame: &[], tricks_began: &[],
                trick_groups: &Default::default(), key: &|_: &str| 0u64 }, &mut [], &mut [], false)
        };
        call(2, &mut flow);
        call(3, &mut flow);
        assert_eq!(flow, vec![FlowCommand::FollowIndicator { competitor: 1, on: true }, FlowCommand::FollowIndicator { competitor: 1, on: false }]);
    }

    #[test]
    fn contextual_achievements_match_entity_or_group_and_type() {
        use super::super::objectives::{Contextual, ACHIEVEMENT_AIR_OVER, ACHIEVEMENT_GRIND};
        let names: Vec<String> = ["ObjectiveContextual.DidAchievement", "ObjectiveContextual.GetNumAchievements",
            "ObjectiveContextual.DidAchievementOfGroup", "ObjectiveContextual.GetNumAchievementsOfGroup"]
            .iter().map(|n| n.to_string()).collect();
        let mut o = spot(&[]);
        o.records.contextual = vec![Contextual { achievement: ACHIEVEMENT_AIR_OVER, group: 3, id: 7, entity: 25 },
            Contextual { achievement: ACHIEVEMENT_AIR_OVER, group: 3, id: 8, entity: 25 },
            Contextual { achievement: ACHIEVEMENT_GRIND, group: 3, id: 9, entity: 35 }];
        let mut flow = Vec::new();
        let mut api = ObjectiveApi { world: &NO_WORLD, names: &names, objective: &o, ctx: Context::default(), volume: &|_: &str| None, inside: &[],
            statuses: &[], flow: &mut flow, skater: SkaterFacts::default(), tricks_this_frame: &[], tricks_began: &[],
            trick_groups: &Default::default(), key: &|_: &str| 0u64 };
        let n = |v: f32| Value::Num(v);
        assert_eq!(api.call(0, &[n(25.0), n(2.0)]).unwrap(), Value::Bool(true));
        assert_eq!(api.call(0, &[n(25.0), n(3.0)]).unwrap(), Value::Bool(false));
        assert_eq!(api.call(1, &[n(25.0), n(2.0)]).unwrap(), n(2.0));
        assert_eq!(api.call(2, &[n(3.0), n(3.0)]).unwrap(), Value::Bool(true));
        assert_eq!(api.call(3, &[n(3.0), n(2.0)]).unwrap(), n(2.0));
        assert_eq!(api.call(3, &[n(0.0), n(2.0)]).unwrap(), n(0.0));
    }

    #[test]
    fn the_spin_stance_input_and_line_score_calls_read_the_live_facts_and_records() {
        let names: Vec<String> = ["ObjectiveAir.GetCurrentDegreesOfSpin", "ObjectiveAir.GetDegreesOfSpin", "Stance.IsFakie",
            "Input.IsRightBumperHeld", "Input.IsLeftStickHeld", "ObjectivePoints.GetSequencePoints",
            "ObjectivePoints.GetFinishedSequenceScore", "ObjectivePoints.AwardSequencePointsImmediately", "print"]
            .iter().map(|n| n.to_string()).collect();
        let mut o = spot(&[]);
        o.records.air_spin_degrees = 540;
        o.records.sequence_points = 2500;
        let skater = SkaterFacts { spin_half_turns: 2, fakie: true, bumpers: [false, true], sticks: [0.5, 0.0],
            sequence_score: 700, finished_sequence_score: 1800, ..Default::default() };
        let mut flow = Vec::new();
        let mut api = ObjectiveApi { world: &NO_WORLD, names: &names, objective: &o, ctx: Context::default(), volume: &|_: &str| None, inside: &[],
            statuses: &[], flow: &mut flow, skater, tricks_this_frame: &[], tricks_began: &[], trick_groups: &Default::default(),
            key: &|_: &str| 0u64 };
        assert_eq!(api.call(0, &[]).unwrap(), Value::Num(360.0));
        assert_eq!(api.call(1, &[]).unwrap(), Value::Num(540.0));
        assert_eq!(api.call(2, &[]).unwrap(), Value::Bool(true));
        assert_eq!(api.call(3, &[]).unwrap(), Value::Bool(true));
        assert_eq!(api.call(4, &[Value::Num(0.2)]).unwrap(), Value::Bool(true));
        assert_eq!(api.call(4, &[Value::Num(0.9)]).unwrap(), Value::Bool(false));
        assert_eq!(api.call(5, &[]).unwrap(), Value::Num(2500.0));
        assert_eq!(api.call(6, &[]).unwrap(), Value::Num(1800.0));
        assert_eq!(api.call(7, &[Value::Bool(true)]).unwrap(), Value::Nil);
        assert_eq!(api.call(7, &[]).unwrap(), Value::Nil, "no argument = false (82C653D0): no award");
        assert_eq!(api.call(8, &[Value::Str("debug".into())]).unwrap(), Value::Nil);
        assert_eq!(flow, vec![FlowCommand::AwardImmediately { score: 700 }]);
        assert!(names.iter().all(|n| ported(n)));
    }

    /// b894 §3 / §6, b864: body flips of the last clean air, the switch and stance calls, the online flag, and
    /// FailAllObjectives as a flow command.
    #[test]
    fn flips_stance_online_and_fail_all_answer_from_the_facts() {
        let names: Vec<String> = ["ObjectiveAir.GetNumBodyFlips", "Stance.IsSwitch", "Stance.IsRegular", "Stance.IsGoofy",
            "ObjectiveGameInfo.IsOnlineGame", "Reset.FailAllObjectives"].iter().map(|n| n.to_string()).collect();
        let mut o = spot(&[]);
        o.records.air_body_flips = 2;
        let skater = SkaterFacts { switch: true, regular: false, ..Default::default() };
        let mut flow = Vec::new();
        let mut api = ObjectiveApi { world: &NO_WORLD, names: &names, objective: &o, ctx: Context::default(), volume: &|_: &str| None, inside: &[],
            statuses: &[], flow: &mut flow, skater, tricks_this_frame: &[], tricks_began: &[], trick_groups: &Default::default(),
            key: &|_: &str| 0u64 };
        assert_eq!(api.call(0, &[]).unwrap(), Value::Num(2.0));
        assert_eq!(api.call(1, &[]).unwrap(), Value::Bool(true));
        assert_eq!(api.call(2, &[]).unwrap(), Value::Bool(false));
        assert_eq!(api.call(3, &[]).unwrap(), Value::Bool(true), "goofy is the stance setting's other value");
        assert_eq!(api.call(4, &[]).unwrap(), Value::Bool(false), "single player");
        assert_eq!(api.call(5, &[]).unwrap(), Value::Nil);
        assert_eq!(flow, vec![FlowCommand::FailAll]);
        assert!(names.iter().all(|n| ported(n)));
        assert!(SkaterFacts::default().regular, "the profile default is regular");
    }

    /// b1059 / b1057: the bone damage level by EBoneIndex, the push-off pair, the photographer pair.
    #[test]
    fn the_bone_push_off_and_photographer_calls_read_their_facts() {
        let names: Vec<String> = ["ObjectiveHOM.GetBoneState", "ObjectiveHOM.DidPushOffThisFrame", "ObjectiveHOM.GetPushOffScore",
            "AnywherePhoto.HasUserPlacedPhotographer", "AnywherePhoto.GetDistanceToPhotographer"].iter().map(|n| n.to_string()).collect();
        let o = spot(&[]);
        let mut bail = crate::hall_of_meat::BailSummary::default();
        bail.levels = [-1; crate::hall_of_meat::BONES];
        bail.levels[16] = 4;
        let skater = SkaterFacts { bail, push_off: true, push_off_score: 0.55, photographer_placed: true, photographer_distance: 3.5,
            ..Default::default() };
        let mut flow = Vec::new();
        let mut api = ObjectiveApi { world: &NO_WORLD, names: &names, objective: &o, ctx: Context::default(), volume: &|_: &str| None, inside: &[],
            statuses: &[], flow: &mut flow, skater, tricks_this_frame: &[], tricks_began: &[], trick_groups: &Default::default(),
            key: &|_: &str| 0u64 };
        assert_eq!(api.call(0, &[Value::Num(16.0)]).unwrap(), Value::Num(4.0), "LEFTLEG at BreakPart");
        assert_eq!(api.call(0, &[Value::Num(0.0)]).unwrap(), Value::Num(-1.0));
        assert_eq!(api.call(0, &[Value::Num(99.0)]).unwrap(), Value::Num(-1.0), "outside the 25 bones");
        assert_eq!((api.call(1, &[]).unwrap(), api.call(2, &[]).unwrap()), (Value::Bool(true), Value::Num(0.55)));
        assert_eq!((api.call(3, &[]).unwrap(), api.call(4, &[]).unwrap()), (Value::Bool(true), Value::Num(3.5)));
        api.skater.photographer_placed = false;
        assert_eq!(api.call(4, &[]).unwrap(), Value::Num(crate::challenges::photographer::NOT_PLACED));
        assert!(names.iter().all(|n| ported(n)));
    }

    /// hom_indu_03: Gesture.IsGesturing reads whether a gesture plays (record +0xBC != 37).
    #[test]
    fn is_gesturing_reads_the_skaters_gesture() {
        let names = vec!["Gesture.IsGesturing".to_string()];
        let o = spot(&[]);
        let mut flow = Vec::new();
        let mut api = ObjectiveApi { world: &NO_WORLD, names: &names, objective: &o, ctx: Context::default(), volume: &|_: &str| None, inside: &[],
            statuses: &[], flow: &mut flow, skater: SkaterFacts::default(), tricks_this_frame: &[], tricks_began: &[],
            trick_groups: &Default::default(), key: &|_: &str| 0u64 };
        assert_eq!(api.call(0, &[]).unwrap(), Value::Bool(false));
        api.skater.gesturing = true;
        assert_eq!(api.call(0, &[]).unwrap(), Value::Bool(true));
        assert!(ported("Gesture.IsGesturing"));
    }
}
