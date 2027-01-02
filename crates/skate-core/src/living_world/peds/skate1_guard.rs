//! The operations of the first Skate's `Security` state graph. Addresses are the first Skate's program. The game fills
//! [`Senses`] before each step; what a guard keeps between steps is in [`Guard`].

use super::super::Vec3;
use super::brain::{ChaseRequest, LookTarget, PedBrain, INVESTIGATE_TIMER, REST_TIMER};
use super::skate1_ops::{self as ops, speech_value, Ped};
use super::skater_contact::{ReactionDirection, ReactionKind, StoredReaction};
use super::takedown::TakedownChoice;
use std::sync::atomic::{AtomicU32, Ordering};

/// Timer ids (`82550110`).
pub mod timer {
    pub const NEXT_WARN: i32 = 0;
    pub const EXHAUSTION: i32 = 3;
    pub const OUT_OF_VIEW: i32 = 5;
    pub const LEAVE_BUFFER: i32 = 15;
    pub const TAKEDOWN_ATTEMPT: i32 = 16;
    pub const TAKEDOWN_SUCCESS: i32 = 17;
    pub const RETURN_IGNORE: i32 = 18;
    pub const START_CHASE: i32 = 22;
    pub const FORCE_WARN: i32 = 23;
}

/// Constants of the first Skate's program (m/s, seconds, meters).
pub mod retail {
    /// `82542b28`, `82543c28`.
    pub const GUARD_SPEED: f32 = 2.0;
    /// `82543f30`.
    pub const INVESTIGATE_SPEED: f32 = 3.0;
    pub const RADIO_CHANCE: f32 = 0.1;
    /// `82544858`.
    pub const INVESTIGATE_FADE: f32 = 0.4;
    /// `82544a18`, `82544c08`.
    pub const FOLLOW_WALK_DISTANCE: f32 = 10.0;
    pub const FOLLOW_MAX_SPEED: f32 = 8.0;
    pub const FOLLOW_WALK_SPEED: f32 = 2.0;
    /// `825431a0`: what a chaser runs faster than the skater.
    pub const CHASE_SPEED_MARGIN: f32 = 1.8;
    /// `82542e20`.
    pub const TARGET_AHEAD_RADIUS: f32 = 8.0;
    /// The cone ahead of the skater in which a chaser runs straight at them (`825431a0`).
    pub const AHEAD_ANGLE: f32 = 45.0;
    pub const AHEAD_DISTANCE: f32 = 500.0;
    pub const AHEAD_HEIGHT: f32 = 1.0;
    /// `82159700`: an exhausted guard rests only this near the skater.
    pub const EXHAUSTED_DISTANCE: f32 = 5.0;
    /// `82545c10`.
    pub const BUFFER_SPEED: f32 = 1.8;
    pub const BUFFER_SECONDS: f32 = 8.0;
    /// `82539d68`.
    pub const EDGE_SPEED: f32 = 3.0;
    /// `82546cc0`: a guard faster than this does not call to a skater it cannot reach.
    pub const UNREACHABLE_STAND_SPEED: f32 = 1.0;
    pub const UNREACHABLE_WARN_SECONDS: f32 = 10.0;
    /// `825415b0`.
    pub const UNREACHABLE_DISTANCE: f32 = 30.0;
    /// `8253b9f0`: degrees, unlike the other view angles.
    pub const FACING_TARGET_DEGREES: f32 = 22.5;
    /// `825044e8`: where a takedown from the front starts.
    pub const TAKEDOWN_FRONT_ANGLE: f32 = 90.0;
    pub const TAKEDOWN_FRONT_DISTANCE: f32 = 5.0;
    pub const TAKEDOWN_FRONT_HEIGHT: f32 = 1.0;
    /// `82191384`, squared.
    pub const TAKEDOWN_CATCH_ALL_DISTANCE: f32 = 1.5;
    /// `82504278`: the reach starts this far ahead of the guard and grows by as much.
    pub const TAKEDOWN_AHEAD: f32 = 0.2;
    /// `825332e0`, `82533c30`, `82547568`.
    pub const ATTEMPT_SECONDS: f32 = 5.0;
    pub const SUCCESS_SECONDS: f32 = 5.0;
    pub const RETURN_IGNORE_SECONDS: f32 = 10.0;
    /// `82533140`.
    pub const TRIP_CHANCE: f32 = 0.35;
    /// What guards hear (`824d4830`).
    pub const HEARING_RANGE: f32 = 75.0;
    pub const HEARING_FLOOR: f32 = 0.1;
    pub const HEARING_SLOPE: f32 = 0.4;
}

/// The operation that tells a graph is a guard's.
pub const MARKER: &str = "GuardArea";
/// The painted layer of the places guards protect, and how its names end.
pub const AREA_LAYER: &str = "livingworld_security_guard_areas";
pub const AREA_ENDINGS: [&str; 2] = ["Area", "Buffer"];

/// The guard's area of a painted name: `NoSkateZone_` for `NoSkateZone_Area` and `NoSkateZone_Buffer`.
pub fn area_of(painted: &str) -> Option<&str> {
    AREA_ENDINGS.iter().find_map(|e| painted.strip_suffix(e))
}

/// Ours: how near a guard comes to a point it walks to.
pub const ARRIVE: f32 = 0.5;
/// Ours: from this speed a guard is alerted out of its walk.
pub const WALKING_SPEED: f32 = 0.1;

pub const ALERT_IDLE: &str = "SGAlertFromIdle";
pub const ALERT_WALK: &str = "SGAlertFromWalk";
pub const WARN_FORWARD: &str = "WarnStandFwd";
pub const WARN_LEFT: &str = "WarnStandLeft";
pub const WARN_RIGHT: &str = "WarnStandRight";
pub const RADIO: &str = "SGRadioChannel";
pub const TAUNT: &str = "Taunt";
pub const DISAPPOINT: &str = "Disappoint";
/// The clip names the loader resolves for these operations.
pub const CLIPS: &[&str] = &[
    ALERT_IDLE, ALERT_WALK, WARN_FORWARD, WARN_LEFT, WARN_RIGHT, RADIO, TAUNT, DISAPPOINT,
    "TakedownFwd", "TakedownFwdSuccess", "TakedownFwdFail", "TakedownLeft", "TakedownLeftSuccess", "TakedownLeftFail",
    "TakedownRight", "TakedownRightSuccess", "TakedownRightFail", "TakedownCheckLeft", "TakedownCheckLeftSuccess",
    "TakedownCheckLeftFail", "TakedownCheckRight", "TakedownCheckRightSuccess", "TakedownCheckRightFail",
    "TakedownDiveFwd", "TakedownDiveFwdSuccess", "TakedownDiveFwdFail",
];

/// A guard's route. Ours: it is walked in the order of its points, round when its ends are as near as its points are, else
/// back and forth.
#[derive(Clone, Debug, PartialEq)]
pub struct Beat {
    points: Vec<Vec3>,
    round: bool,
}

impl Beat {
    pub fn new(points: Vec<Vec3>) -> Option<Beat> {
        let far = |a: Vec3, b: Vec3| dot(sub(a, b), sub(a, b));
        let widest = points.windows(2).map(|w| far(w[0], w[1])).fold(0.0, f32::max);
        let round = far(*points.first()?, *points.last()?) <= widest;
        Some(Beat { points, round })
    }

    /// Steps before the route starts over.
    fn period(&self) -> u32 {
        let n = self.points.len() as u32;
        if self.round { n } else { (2 * n).saturating_sub(2).max(1) }
    }

    pub fn wrap(&self, step: u32) -> u32 {
        step % self.period()
    }

    pub fn point(&self, step: u32) -> Vec3 {
        let (n, i) = (self.points.len() as u32, self.wrap(step));
        self.points[if i < n { i } else { 2 * n - 2 - i } as usize]
    }

    pub fn reached(&self, step: u32, at: Vec3) -> bool {
        ops::flat(self.point(step), at) <= ARRIVE * ARRIVE
    }

    /// From `at` to the nearest point.
    pub fn distance(&self, at: Vec3) -> f32 {
        self.points.iter().map(|p| ops::flat(*p, at)).fold(f32::INFINITY, f32::min).sqrt()
    }

    /// The step of the point farthest from every one of `from`.
    pub fn farthest(&self, from: &[Vec3]) -> u32 {
        let near = |i: &usize| from.iter().map(|f| ops::flat(self.points[*i], *f)).fold(f32::INFINITY, f32::min);
        (0..self.points.len()).max_by(|a, b| near(a).total_cmp(&near(b))).unwrap_or(0) as u32
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Front,
    Left,
    Right,
}

/// One way to take the skater down: it fits when the skater, `lead` seconds on, is within `reach`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TakedownEntry {
    pub side: Side,
    pub lead: f32,
    pub reach: f32,
    /// A miss may make the guard fall.
    pub trips: bool,
    /// The attempt, its success and its failure.
    pub clips: [&'static str; 3],
}

const fn entry(side: Side, lead: f32, reach: f32, trips: bool, clips: [&'static str; 3]) -> TakedownEntry {
    TakedownEntry { side, lead, reach, trips, clips }
}

/// The program's takedowns (`830a8530`). The last one is the catch-all for a skater right ahead; its clips are ours (the
/// motion graph names none for it).
pub static TAKEDOWNS: [TakedownEntry; 7] = [
    entry(Side::Front, 0.33, 0.95, false, ["TakedownFwd", "TakedownFwdSuccess", "TakedownFwdFail"]),
    entry(Side::Left, 0.33, 0.95, false, ["TakedownLeft", "TakedownLeftSuccess", "TakedownLeftFail"]),
    entry(Side::Right, 0.33, 1.22, false, ["TakedownRight", "TakedownRightSuccess", "TakedownRightFail"]),
    entry(Side::Left, 0.4, 1.1, false, ["TakedownCheckLeft", "TakedownCheckLeftSuccess", "TakedownCheckLeftFail"]),
    entry(Side::Right, 0.4, 1.13, false, ["TakedownCheckRight", "TakedownCheckRightSuccess", "TakedownCheckRightFail"]),
    entry(Side::Front, 0.23, 1.33, true, ["TakedownDiveFwd", "TakedownDiveFwdSuccess", "TakedownDiveFwdFail"]),
    entry(Side::Front, 0.23, 1.5, true, ["TakedownDiveFwd", "TakedownDiveFwdSuccess", "TakedownDiveFwdFail"]),
];
pub const CATCH_ALL: usize = 6;

/// A view cone. The program takes the cosine of `angle` in radians and drops its sign (`824cd328`), so the graph's 60
/// is a half angle of 17.7 degrees, 120 is 35.5 and 180 is 53.2.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cone {
    pub distance: f32,
    pub angle: f32,
    pub height: f32,
}

/// The distance a condition asks for; without a limit it is false.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limit {
    pub less: Option<f32>,
    pub greater: Option<f32>,
}

impl Limit {
    fn holds(&self, d: f32) -> bool {
        (self.less.is_some() || self.greater.is_some()) && self.less.is_none_or(|l| d < l) && self.greater.is_none_or(|g| d > g)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum GuardOp {
    /// `82542b28`, `82542ca0`.
    GuardArea,
    /// `82545f08`.
    Alert,
    /// `82544120`, `82544240`, `82544858`.
    Investigate { timeout: f32, speed: f32, radio: f32 },
    /// `82544ac0`, `82544c08`.
    Follow { walk_distance: f32, max_speed: f32 },
    /// `82545350`, `82545438`.
    IssueWarning { next: f32 },
    /// `82544f38`, `82544fd8`.
    WatchWarned,
    /// `825468d8`.
    StartForceWarnTimer { seconds: f32 },
    /// `82546590`.
    StartBeginChaseTimer { seconds: f32 },
    /// `82546738`.
    ClearBeginChaseTimer,
    /// `82542fa8`, `825431a0`.
    Chase { exhaust: f32, out_of_view: f32, lead: f32, ahead_radius: f32 },
    /// `825044e8`.
    PredictTakedown,
    /// `825332e0`, `82533548`.
    AttemptTakedown { trip_chance: f32 },
    /// `82533c30`, `82533d10`.
    TakedownSuccess,
    /// `825339b0`.
    TakedownFailure,
    /// `82547568`.
    CatchSkater,
    /// `82538390`.
    Disappoint,
    /// `82538080`.
    Taunt,
    /// `82546c20`, `82546cc0`, `825473c8`.
    TauntUnreachable { warn: f32 },
    /// `82539d68`.
    EdgeOfPath,
    /// `825438f8`.
    BreakOffChase,
    /// `82543c28`.
    ReturnToGuardArea,
    /// `8252bb40`.
    Rest { seconds: f32 },
    /// `82545b38`, `82545c10`.
    WaitForBuffer { timeout: f32 },
    /// `825461d0`.
    CollideState,
    /// `82539570`.
    IgnoreCollision,
    /// `82546a30`, `82546a98`.
    SetIsDangerous,
    /// `82546330`.
    RecordSkater,
    /// PauseChaseTimer (`825477f0`: a switch of the program's manager) and PrintText2D.
    Inert,

    /// `8253b068`.
    CanHear { distance: f32 },
    /// `8253b418`.
    CanSee { cone: Cone },
    /// `82548068`, `825482b0`, `82547d90`.
    SkaterIn(Zone),
    /// `825499c8`.
    HeightFromSkater(Limit),
    /// `825497e8`.
    DistanceFromSkater(Limit),
    /// A timer ran out: `825494b8`, `8253cb70`, `8253cf28`, `82548fb0`, `82549160`, `82549308`.
    TimedOut(i32),
    /// `825283a0`.
    SkaterCollision,
    /// `8253ba80`.
    IsFacingTarget { degrees: f32 },
    /// The clip ended or never started: `82548bf8`, `82549668`, `8253f478`.
    ClipComplete,
    /// `82547ca0`.
    IsHighAlert,
    /// `82548d78`.
    HasCollided,
    /// `82541908`.
    PathFailed,
    /// `825415b0`.
    Unreachable { distance: f32 },
    /// `82549b90`.
    StartChaseExpired,
    /// `82549d40`.
    ForceWarnExpired,
    /// `82541778`.
    SkaterOnMesh,
    /// `82527e08`, `82527f40`.
    IsTransitioning,
    IsTurning,
    /// `8253cce0`.
    IsExhausted,
    /// `8254a028`.
    SkaterWipedOut,
    /// `8253da98`.
    CanAttemptTakedown,
    /// `82548eb8`.
    BreakOffForced,
    /// `82548930`.
    OutOfView { time: f32, cone: Cone },
    /// `82549ef0`.
    IsChasing,
}

impl GuardOp {
    pub fn parse(name: &str, float: &dyn Fn(&str) -> Option<f32>) -> Option<GuardOp> {
        let or = |k: &str, d: f32| float(k).unwrap_or(d);
        let limit = || Limit { less: float("less"), greater: float("greater") };
        Some(match name {
            "GuardArea" => GuardOp::GuardArea,
            "SecurityGuardAlert" => GuardOp::Alert,
            "SecurityGuardInvestigate" => GuardOp::Investigate {
                timeout: or("timeout", 0.0),
                speed: or("speed", retail::INVESTIGATE_SPEED),
                radio: or("radio", retail::RADIO_CHANCE),
            },
            "SecurityGuardFollowSkater" => GuardOp::Follow {
                walk_distance: or("walkDistance", retail::FOLLOW_WALK_DISTANCE),
                max_speed: or("maxSpeed", retail::FOLLOW_MAX_SPEED),
            },
            "SecurityGuardIssueWarning" => GuardOp::IssueWarning { next: or("timebeforenextwarn", 0.0) },
            "SecurityWatchWarnedSkater" => GuardOp::WatchWarned,
            "StartForceWarnTimer" => GuardOp::StartForceWarnTimer { seconds: or("timebeforewarn", 0.0) },
            "StartBeginChaseTimer" => GuardOp::StartBeginChaseTimer { seconds: or("timebeforechase", 0.0) },
            "ClearBeginChaseTimer" => GuardOp::ClearBeginChaseTimer,
            "ChaseSkater" => GuardOp::Chase {
                exhaust: or("setexhausttimeoutseconds", 0.0),
                out_of_view: or("initialoutofviewtimeout", 0.0),
                lead: or("chasetargetleadtime", 0.0),
                ahead_radius: or("targetaheadradius", retail::TARGET_AHEAD_RADIUS),
            },
            "DoTakeDownPredictions" => GuardOp::PredictTakedown,
            "AttemptTakeDown" => GuardOp::AttemptTakedown { trip_chance: or("tripChance", retail::TRIP_CHANCE) },
            "TakeDownSuccess" => GuardOp::TakedownSuccess,
            "TakeDownFailure" => GuardOp::TakedownFailure,
            "CatchSkater" => GuardOp::CatchSkater,
            "Disappoint" => GuardOp::Disappoint,
            "TauntSkater" => GuardOp::Taunt,
            "TauntUnreachableSkater" => GuardOp::TauntUnreachable { warn: or("warnTimer", retail::UNREACHABLE_WARN_SECONDS) },
            "TargetEdgeOfPathBoundary" => GuardOp::EdgeOfPath,
            "BreakOffChase" => GuardOp::BreakOffChase,
            "ReturnToGuardArea" => GuardOp::ReturnToGuardArea,
            "RestFromChase" => GuardOp::Rest { seconds: or("setresttimeoutseconds", 0.0) },
            "SecurityWaitForSkaterToLeaveBuffer" => GuardOp::WaitForBuffer { timeout: or("timeout", retail::BUFFER_SECONDS) },
            "SecurityGuardCollideState" => GuardOp::CollideState,
            "IgnoreCollision" => GuardOp::IgnoreCollision,
            "SetIsDangerous" => GuardOp::SetIsDangerous,
            "RecordSkaterNoSkateZonePosition" => GuardOp::RecordSkater,
            "PauseChaseTimer" | "PrintText2D" => GuardOp::Inert,

            "CanHearSkater" => GuardOp::CanHear { distance: or("distance", 0.0) },
            "CanSeeSkater" => GuardOp::CanSee { cone: Cone { distance: or("distance", 0.0), angle: or("FOVAngle", 0.0), height: or("EyeHeight", 0.0) } },
            "SkaterInGuardArea" => GuardOp::SkaterIn(Zone::Area),
            "SkaterIsInGuardsGuardBuffer" => GuardOp::SkaterIn(Zone::Buffer),
            "SkaterIsOutsideGuardAreaAndBuffer" => GuardOp::SkaterIn(Zone::Outside),
            "YDistanceFromSkater" => GuardOp::HeightFromSkater(limit()),
            "DistanceFromSkater" => GuardOp::DistanceFromSkater(limit()),
            "ReturnToGuardAreaIgnoreTimeout" => GuardOp::TimedOut(timer::RETURN_IGNORE),
            "MinTimeAfterWarn" => GuardOp::TimedOut(timer::NEXT_WARN),
            "IsRested" => GuardOp::TimedOut(REST_TIMER),
            "LeaveNoSkaterBufferTimeout" => GuardOp::TimedOut(timer::LEAVE_BUFFER),
            "AttemptTakeDownTimeout" => GuardOp::TimedOut(timer::TAKEDOWN_ATTEMPT),
            "TakeDownSuccessTimeout" => GuardOp::TimedOut(timer::TAKEDOWN_SUCCESS),
            "IsCollisionWithLocalSkater" => GuardOp::SkaterCollision,
            "IsFacingInterimTarget" => GuardOp::IsFacingTarget { degrees: or("FOVAngle", retail::FACING_TARGET_DEGREES) },
            "SGAlertComplete" | "SGIntentPacketComplete" | "TakedownAnimComplete" => GuardOp::ClipComplete,
            "IsHighAlert" => GuardOp::IsHighAlert,
            "HasCollideWithSkater" => GuardOp::HasCollided,
            "PathingFailureLastSeek" => GuardOp::PathFailed,
            "AStarTargetUnreachable" => GuardOp::Unreachable { distance: or("distance", retail::UNREACHABLE_DISTANCE) },
            "StartChaseTimerExpired" => GuardOp::StartChaseExpired,
            "ForceFirstWarningHasExpired" => GuardOp::ForceWarnExpired,
            "SkaterIsOnNonZeroMeshCell" => GuardOp::SkaterOnMesh,
            "IsLocomotionTransitioning" => GuardOp::IsTransitioning,
            "IsLocomotionTurning" => GuardOp::IsTurning,
            "IsExhausted" => GuardOp::IsExhausted,
            "SkaterIsWipedOut" => GuardOp::SkaterWipedOut,
            "CanAttemptTakeDown" => GuardOp::CanAttemptTakedown,
            "IsBreakOffChaseForced" => GuardOp::BreakOffForced,
            "SkaterIsOutOfViewTimeout" => GuardOp::OutOfView {
                time: or("time", 0.0),
                cone: Cone { distance: or("distance", 0.0), angle: or("angle", 0.0), height: or("originheight", 0.0) },
            },
            "IsChasingSkater" => GuardOp::IsChasing,
            _ => return None,
        })
    }
}

/// Where the skater stands for a guard: in the place painted with its area's name, in the buffer around it, or in neither.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Zone {
    Area,
    Buffer,
    #[default]
    Outside,
}

/// The zone of a point painted with `volumes` for the guard of `area`: its name with "Area" or "Buffer" behind it
/// (`82548068`, `825061f0`).
pub fn zone<'a>(area: &str, volumes: impl IntoIterator<Item = &'a str>) -> Zone {
    let mut found = Zone::Outside;
    for v in volumes {
        match v.strip_prefix(area) {
            Some("Area") => return Zone::Area,
            Some("Buffer") => found = Zone::Buffer,
            _ => {}
        }
    }
    found
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skater {
    /// The takedown's target id.
    pub id: u64,
    pub position: Vec3,
    pub velocity: Vec3,
    pub zone: Zone,
    /// Nothing stands between the guard's eyes and the skater.
    pub clear: bool,
    pub wiped_out: bool,
}

/// What the game tells a guard before its graph runs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Senses {
    pub position: Vec3,
    pub heading: f32,
    pub skater: Option<Skater>,
    /// Where the guard heard the skater since the last step ([`hears`]), and whether that is inside its own area.
    pub heard: Option<Vec3>,
    pub heard_in_area: bool,
    /// Where the guard's own route sends it while it guards.
    pub post: Option<Vec3>,
    pub path_failed: bool,
    /// The skater cannot be walked to: what is left from the end of the way.
    pub unreachable: Option<f32>,
    /// The walkable point nearest to a skater who cannot be walked to.
    pub edge: Option<Vec3>,
    pub skater_off_mesh: bool,
    pub transitioning: bool,
    pub turning: bool,
    /// The guard's area is a high alert one (`82505ea8`).
    pub high_alert: bool,
    /// Its writer was not found in the program; a mod may set it.
    pub break_off: bool,
}

/// What [`GuardOp::OutOfView`] saw, for the next update: conditions read the brain only.
#[derive(Debug, Default)]
pub struct Seen(AtomicU32);

impl Seen {
    fn set(&self, seconds: f32) {
        self.0.store(seconds.to_bits(), Ordering::Relaxed);
    }
    fn take(&mut self) -> Option<f32> {
        let bits = std::mem::take(self.0.get_mut());
        (bits != 0).then(|| f32::from_bits(bits))
    }
}

impl Clone for Seen {
    fn clone(&self) -> Self {
        Seen(AtomicU32::new(self.0.load(Ordering::Relaxed)))
    }
}

impl PartialEq for Seen {
    fn eq(&self, other: &Self) -> bool {
        self.0.load(Ordering::Relaxed) == other.0.load(Ordering::Relaxed)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Guard {
    pub chasing: bool,
    /// The skater ran into the guard.
    pub collided: bool,
    pub chase_timer_started: bool,
    pub dangerous: bool,
    /// Where the guard investigates.
    pub goal: Option<Vec3>,
    /// The skater's last place inside the area; the program keeps one for all guards.
    pub last_in_area: Option<Vec3>,
    /// The guard caught the skater: for the game to read, then clear.
    pub caught: bool,
    pub seen: Seen,
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn forward(heading: f32) -> Vec3 {
    [heading.sin(), 0.0, heading.cos()]
}

/// `824cd328`, from `cone.height` above `origin`.
pub fn in_cone(point: Vec3, origin: Vec3, forward: Vec3, cone: &Cone) -> bool {
    let d = sub(point, [origin[0], origin[1] + cone.height, origin[2]]);
    let l = dot(d, d).sqrt();
    l <= cone.distance && l > 0.0 && dot(d, forward) / l > cone.angle.cos().abs()
}

/// Whether a guard hears the skater (`824d4830`). `loud`: what the program hears at any distance in range; `landing`:
/// how hard the wheels touched down this step, if they did.
pub fn hears(distance: f32, loud: bool, landing: Option<f32>) -> bool {
    distance <= retail::HEARING_RANGE
        && (loud || landing.is_some_and(|l| l > distance / retail::HEARING_RANGE * retail::HEARING_SLOPE + retail::HEARING_FLOOR))
}

/// Where a chasing guard runs (`825431a0`): at the skater when it is near or ahead of them, else at where they will be.
pub fn chase_aim(at: Vec3, skater: Vec3, velocity: Vec3, lead: f32, ahead_radius: f32) -> Vec3 {
    let speed = dot(velocity, velocity).sqrt();
    let flat = velocity[0].hypot(velocity[2]);
    if flat <= 1e-3 {
        return skater;
    }
    let along = [velocity[0] / flat, 0.0, velocity[2] / flat];
    let d = sub(at, skater);
    let distance = dot(d, d).sqrt();
    let ahead = Cone { distance: retail::AHEAD_DISTANCE, angle: retail::AHEAD_ANGLE, height: retail::AHEAD_HEIGHT };
    if distance < ahead_radius || in_cone(at, skater, along, &ahead) {
        return skater;
    }
    [0, 1, 2].map(|i| {
        let step = along[i] * speed * lead;
        skater[i] + if step == 0.0 { 0.0 } else { step * (distance / step).abs().min(1.0) }
    })
}

/// The takedowns that fit now (`825044e8`); the program picks one of them at random. A growing heading turns left.
pub fn takedowns(table: &[TakedownEntry], at: Vec3, heading: f32, skater: Vec3, velocity: Vec3) -> Vec<(usize, Vec3)> {
    let ahead = forward(heading);
    let front = Cone { distance: retail::TAKEDOWN_FRONT_DISTANCE, angle: retail::TAKEDOWN_FRONT_ANGLE, height: retail::TAKEDOWN_FRONT_HEIGHT };
    let in_front = in_cone(skater, at, ahead, &front);
    let to = sub(skater, at);
    let side = if to[0] * ahead[2] - to[2] * ahead[0] > 0.0 { Side::Left } else { Side::Right };
    let fits = |e: &TakedownEntry| {
        let p = [skater[0] + velocity[0] * e.lead, at[1], skater[2] + velocity[2] * e.lead];
        let d = [0, 1, 2].map(|i| p[i] - at[i] - ahead[i] * retail::TAKEDOWN_AHEAD);
        (dot(d, d).sqrt() < e.reach + retail::TAKEDOWN_AHEAD).then_some(p)
    };
    let mut found: Vec<(usize, Vec3)> = table
        .iter()
        .enumerate()
        .filter(|(_, e)| if e.side == Side::Front { in_front } else { e.side == side })
        .filter_map(|(i, e)| fits(e).map(|p| (i, p)))
        .collect();
    if found.is_empty() && in_front && dot(to, to) <= retail::TAKEDOWN_CATCH_ALL_DISTANCE.powi(2) && table.len() > CATCH_ALL {
        found.push((CATCH_ALL, skater));
    }
    found
}

fn senses(b: &PedBrain) -> &Senses {
    &b.first.view.guard
}

fn distance(b: &PedBrain) -> Option<f32> {
    let s = senses(b);
    s.skater.map(|k| {
        let d = sub(k.position, s.position);
        dot(d, d).sqrt()
    })
}

fn sees(b: &PedBrain, cone: &Cone) -> bool {
    let s = senses(b);
    s.skater.is_some_and(|k| in_cone(k.position, s.position, forward(s.heading), cone))
}

fn clip_done(b: &PedBrain) -> bool {
    !b.gesture_busy && b.first.channel_wait <= 0.0
}

pub fn evaluate(op: &GuardOp, b: &PedBrain) -> bool {
    let (s, g) = (senses(b), &b.first.guard);
    match op {
        GuardOp::CanHear { distance } => s.heard.is_some_and(|p| {
            let d = sub(p, s.position);
            dot(d, d) <= distance * distance
        }),
        GuardOp::CanSee { cone } => s.skater.is_some_and(|k| k.clear) && sees(b, cone),
        GuardOp::SkaterIn(zone) => s.skater.is_some_and(|k| k.zone == *zone),
        GuardOp::HeightFromSkater(limit) => s.skater.is_some_and(|k| limit.holds((k.position[1] - s.position[1]).abs())),
        GuardOp::DistanceFromSkater(limit) => distance(b).is_some_and(|d| limit.holds(d)),
        GuardOp::TimedOut(t) => b.timer(*t) <= 0.0,
        GuardOp::SkaterCollision => b.first.view.skater_contact,
        // Not checked: what the program answers without a target.
        GuardOp::IsFacingTarget { degrees } => s.post.filter(|p| ops::flat(*p, s.position) > ARRIVE * ARRIVE).is_none_or(|p| {
            let (d, f) = (sub(p, s.position), forward(s.heading));
            d[0] * f[0] + d[2] * f[2] > degrees.to_radians().cos() * d[0].hypot(d[2])
        }),
        GuardOp::ClipComplete => clip_done(b),
        GuardOp::IsHighAlert => s.high_alert,
        GuardOp::HasCollided => g.collided,
        GuardOp::PathFailed => s.path_failed,
        GuardOp::Unreachable { distance } => s.unreachable.is_some_and(|d| d <= *distance),
        GuardOp::StartChaseExpired => g.chase_timer_started && b.timer(timer::START_CHASE) <= 0.0,
        GuardOp::ForceWarnExpired => !g.chase_timer_started && b.timer(timer::FORCE_WARN) <= 0.0,
        GuardOp::SkaterOnMesh => !s.skater_off_mesh,
        GuardOp::IsTransitioning => s.transitioning,
        GuardOp::IsTurning => s.turning,
        GuardOp::IsExhausted => {
            b.timer(timer::EXHAUSTION) <= 0.0
                && s.skater.is_some_and(|k| ops::flat(k.position, s.position) < retail::EXHAUSTED_DISTANCE * retail::EXHAUSTED_DISTANCE)
        }
        GuardOp::SkaterWipedOut => s.skater.is_some_and(|k| k.wiped_out),
        GuardOp::CanAttemptTakedown => b.takedown_choice.is_some(),
        GuardOp::BreakOffForced => s.break_off,
        GuardOp::OutOfView { time, cone } => {
            if sees(b, cone) {
                g.seen.set(*time);
                return *time <= 0.0;
            }
            b.timer(timer::OUT_OF_VIEW) <= 0.0
        }
        GuardOp::IsChasing => g.chasing,
        _ => false,
    }
}

fn look(b: &mut PedBrain) {
    if !b.first.looking {
        ops::look(b, LookTarget::Player);
    }
}

/// Stands while a clip plays; [`release`] lets go.
fn hold(b: &mut PedBrain, dt: f32) {
    ops::wait_clip(b, dt);
    b.speed_suggestion = Some(0.0);
}

fn release(b: &mut PedBrain) {
    b.face = None;
    if b.speed_suggestion == Some(0.0) {
        b.speed_suggestion = None;
    }
}

fn face_skater(b: &mut PedBrain) {
    b.face = senses(b).skater.map(|k| k.position);
}

fn walk(b: &mut PedBrain, to: Option<Vec3>, speed: f32) {
    b.speed_suggestion = Some(speed);
    b.approach = to.map(|p| (p, speed));
}

fn near(b: &PedBrain, p: Vec3) -> bool {
    ops::flat(p, senses(b).position) <= ARRIVE * ARRIVE
}

/// The clip of the chosen takedown: 0 the attempt, 1 its success, 2 its failure.
fn takedown_clip(b: &mut PedBrain, stage: usize) {
    if let Some(e) = b.takedown_choice.and_then(|c| TAKEDOWNS.get(c.entry)) {
        ops::play(b, e.clips[stage]);
    }
}

fn say(b: &mut PedBrain, name: &str) {
    b.speech = speech_value(name);
}

pub fn begin(op: &GuardOp, b: &mut PedBrain, ped: &Ped) {
    match op {
        GuardOp::GuardArea => {
            b.first.warn_count = 0;
            b.set_timer(timer::NEXT_WARN, 0.0);
            b.first.guard.goal = None;
            ops::look_away(b);
        }
        GuardOp::Alert => {
            let v = b.first.view.velocity;
            ops::play(b, if v[0].hypot(v[2]) > WALKING_SPEED { ALERT_WALK } else { ALERT_IDLE });
        }
        GuardOp::Investigate { timeout, .. } => {
            b.set_timer(INVESTIGATE_TIMER, *timeout);
            let s = senses(b);
            b.first.guard.goal = Some(s.heard.filter(|_| s.heard_in_area).unwrap_or(ped.position));
        }
        GuardOp::Follow { .. } | GuardOp::WatchWarned => look(b),
        GuardOp::IssueWarning { next } => {
            b.first.warn_count += 1;
            b.set_timer(timer::NEXT_WARN, *next);
            let clip = match ops::warn_clip(ped.position, ped.heading, senses(b).skater.map(|k| k.position)) {
                ops::WARN_LEFT => WARN_LEFT,
                ops::WARN_RIGHT => WARN_RIGHT,
                _ => WARN_FORWARD,
            };
            ops::play(b, clip);
            look(b);
            let event = match b.first.warn_count {
                1 => "SecurityGuardIssueWarningOne",
                2 => "SecurityGuardIssueWarningTwo",
                _ => "SecurityGuardIssueWarning",
            };
            say(b, event);
        }
        GuardOp::StartForceWarnTimer { seconds } => b.set_timer(timer::FORCE_WARN, *seconds),
        GuardOp::StartBeginChaseTimer { seconds } => {
            if !std::mem::replace(&mut b.first.guard.chase_timer_started, true) {
                b.set_timer(timer::START_CHASE, *seconds);
            }
        }
        GuardOp::ClearBeginChaseTimer => {
            b.set_timer(timer::START_CHASE, 0.0);
            b.first.guard.chase_timer_started = false;
        }
        GuardOp::Chase { exhaust, out_of_view, .. } => {
            b.set_timer(timer::EXHAUSTION, *exhaust);
            b.set_timer(timer::OUT_OF_VIEW, *out_of_view);
            b.first.guard.seen.take();
            b.first.guard.chasing = true;
        }
        // Ours: a choice from an earlier chase does not count.
        GuardOp::PredictTakedown => b.takedown_choice = None,
        GuardOp::AttemptTakedown { .. } => {
            b.takedown_target = senses(b).skater.map(|k| k.id);
            b.takedown_active = true;
            b.takedown_result = None;
            b.takedown_contact = false;
            b.takedown_trips = b.takedown_choice.is_some_and(|c| c.trips);
            b.begin_colliding = false;
            b.pending_reaction = None;
            b.set_timer(timer::TAKEDOWN_ATTEMPT, retail::ATTEMPT_SECONDS);
            takedown_clip(b, 0);
            look(b);
        }
        GuardOp::TakedownSuccess => {
            b.set_timer(timer::TAKEDOWN_SUCCESS, retail::SUCCESS_SECONDS);
            takedown_clip(b, 1);
        }
        GuardOp::TakedownFailure => {
            takedown_clip(b, 2);
            look(b);
        }
        GuardOp::CatchSkater => {
            b.set_timer(timer::TAKEDOWN_SUCCESS, retail::SUCCESS_SECONDS);
            b.set_timer(timer::RETURN_IGNORE, retail::RETURN_IGNORE_SECONDS);
            b.first.guard.caught = true;
        }
        GuardOp::Disappoint => {
            ops::play(b, DISAPPOINT);
            look(b);
        }
        GuardOp::Taunt => {
            ops::play(b, TAUNT);
            look(b);
        }
        GuardOp::TauntUnreachable { .. } => {
            b.set_timer(timer::NEXT_WARN, 0.0);
            look(b);
        }
        GuardOp::ReturnToGuardArea => {
            b.first.guard.chasing = false;
            b.first.guard.collided = false;
            b.speed_suggestion = Some(retail::GUARD_SPEED);
        }
        GuardOp::Rest { seconds } => {
            b.set_timer(REST_TIMER, *seconds);
            b.chase_resting = true;
            look(b);
            say(b, "PedestrianRestFromChase");
        }
        GuardOp::WaitForBuffer { timeout } => b.set_timer(timer::LEAVE_BUFFER, *timeout),
        GuardOp::SetIsDangerous => b.first.guard.dangerous = true,
        _ => {}
    }
}

pub fn update(op: &GuardOp, b: &mut PedBrain, ped: &Ped) {
    match op {
        GuardOp::GuardArea => {
            say(b, "SecurityGuardArea");
            let post = senses(b).post.filter(|p| !near(b, *p));
            walk(b, post, retail::GUARD_SPEED);
            b.face = post;
        }
        GuardOp::Alert => hold(b, ped.dt),
        GuardOp::Investigate { speed, radio, .. } => {
            let s = *senses(b);
            if let Some(p) = s.heard.filter(|_| s.heard_in_area) {
                b.first.guard.goal = Some(p);
            }
            match b.first.guard.goal.filter(|p| !near(b, *p)) {
                Some(p) => walk(b, Some(p), *speed),
                None => b.speed_suggestion = Some(0.0),
            }
            ops::wait_clip(b, ped.dt);
            if clip_done(b) && b.rng().unit() < *radio {
                ops::play(b, RADIO);
            }
        }
        GuardOp::Follow { walk_distance, max_speed } => {
            let slow = distance(b).is_some_and(|d| d < *walk_distance);
            let to = senses(b).skater.map(|k| k.position);
            walk(b, to, if slow { retail::FOLLOW_WALK_SPEED } else { *max_speed });
        }
        GuardOp::WatchWarned => {
            b.speed_suggestion = Some(0.0);
            face_skater(b);
        }
        GuardOp::IssueWarning { .. } | GuardOp::Disappoint | GuardOp::Taunt | GuardOp::TakedownFailure => hold(b, ped.dt),
        GuardOp::TakedownSuccess => {
            hold(b, ped.dt);
            face_skater(b);
        }
        GuardOp::Chase { lead, ahead_radius, .. } => {
            see(b);
            if let Some(k) = senses(b).skater {
                let aim = chase_aim(ped.position, k.position, k.velocity, *lead, *ahead_radius);
                walk(b, Some(aim), dot(k.velocity, k.velocity).sqrt() + retail::CHASE_SPEED_MARGIN);
            }
        }
        GuardOp::PredictTakedown => {
            let Some(k) = senses(b).skater else {
                b.takedown_choice = None;
                return;
            };
            let found = takedowns(&TAKEDOWNS, ped.position, ped.heading, k.position, k.velocity);
            let pick = match found.len() {
                0 => None,
                1 => Some(0),
                n => Some(((b.rng().unit() * n as f32) as usize).min(n - 1)),
            };
            b.takedown_choice = pick.map(|i| found[i]).map(|(entry, predicted)| TakedownChoice { entry, mirrored: false, predicted, trips: TAKEDOWNS[entry].trips });
        }
        GuardOp::AttemptTakedown { trip_chance } => {
            hold(b, ped.dt);
            match b.takedown_result {
                None if clip_done(b) => {
                    b.takedown_result = Some(3);
                    if b.takedown_trips && b.rng().unit() <= *trip_chance {
                        b.begin_colliding = true;
                        b.colliding = true;
                        b.pending_reaction = Some(StoredReaction { kind: ReactionKind::Knockdown, direction: ReactionDirection::FromBack, closing: 0.0, toucher: None });
                    }
                }
                None if b.takedown_contact => {
                    b.takedown_result = Some(1);
                    b.begin_colliding = false;
                    if let Some(target) = b.takedown_target {
                        b.chase_requests.push(ChaseRequest::Takedown { target });
                    }
                }
                Some(1) if clip_done(b) => b.takedown_result = Some(2),
                _ => {}
            }
        }
        GuardOp::TauntUnreachable { warn } => {
            ops::wait_clip(b, ped.dt);
            let v = b.first.view.velocity;
            if dot(v, v).sqrt() < retail::UNREACHABLE_STAND_SPEED && b.timer(timer::NEXT_WARN) <= 0.0 && clip_done(b) {
                let clip = ops::warn_clip(ped.position, ped.heading, senses(b).skater.map(|k| k.position));
                ops::play(b, clip);
                b.set_timer(timer::NEXT_WARN, *warn);
            }
        }
        GuardOp::EdgeOfPath => {
            let s = *senses(b);
            match s.edge.or(s.skater.map(|k| k.position)).filter(|p| !near(b, *p)) {
                Some(p) => walk(b, Some(p), retail::EDGE_SPEED),
                None => {
                    b.speed_suggestion = Some(0.0);
                    face_skater(b);
                }
            }
        }
        GuardOp::BreakOffChase => b.speed_suggestion = Some(0.0),
        GuardOp::Rest { .. } => see(b),
        GuardOp::WaitForBuffer { timeout } => {
            if senses(b).skater.is_some_and(|k| k.zone == Zone::Buffer) {
                b.set_timer(timer::LEAVE_BUFFER, *timeout);
            }
            match b.first.guard.last_in_area.filter(|p| !near(b, *p)) {
                Some(p) => walk(b, Some(p), retail::BUFFER_SPEED),
                None => {
                    b.speed_suggestion = Some(0.0);
                    face_skater(b);
                }
            }
            say(b, "SecurityWaitingForSkaterToLeaveArea");
        }
        GuardOp::CollideState => b.first.guard.collided |= b.first.view.skater_contact,
        GuardOp::IgnoreCollision => b.begin_colliding = false,
        GuardOp::RecordSkater => {
            let s = senses(b);
            if let Some(k) = s.skater.filter(|k| k.zone == Zone::Area && !s.skater_off_mesh) {
                b.first.guard.last_in_area = Some(k.position);
            }
        }
        _ => {}
    }
}

/// Seeing the skater starts the out of view timer over.
fn see(b: &mut PedBrain) {
    if let Some(time) = b.first.guard.seen.take() {
        b.set_timer(timer::OUT_OF_VIEW, time);
    }
}

pub fn end(op: &GuardOp, b: &mut PedBrain) {
    match op {
        GuardOp::GuardArea | GuardOp::Alert | GuardOp::EdgeOfPath | GuardOp::BreakOffChase | GuardOp::WaitForBuffer { .. } => release(b),
        GuardOp::Investigate { .. } => {
            b.set_timer(INVESTIGATE_TIMER, 0.0);
            b.channel_stop = Some(retail::INVESTIGATE_FADE);
            b.first.guard.goal = None;
            release(b);
        }
        GuardOp::Follow { .. } => ops::look_away(b),
        GuardOp::WatchWarned | GuardOp::IssueWarning { .. } | GuardOp::TakedownSuccess | GuardOp::TakedownFailure | GuardOp::Disappoint | GuardOp::Taunt => {
            ops::look_away(b);
            release(b);
        }
        GuardOp::AttemptTakedown { .. } => {
            b.takedown_active = false;
            ops::look_away(b);
            release(b);
        }
        GuardOp::TauntUnreachable { .. } => {
            b.set_timer(timer::NEXT_WARN, 0.0);
            ops::look_away(b);
            b.channel_stop = Some(ops::retail::CHANNEL_FADE);
        }
        GuardOp::Rest { .. } => {
            b.chase_resting = false;
            ops::look_away(b);
        }
        GuardOp::SetIsDangerous => b.first.guard.dangerous = false,
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 30.0;

    fn op(name: &str, attributes: &[(&str, f32)]) -> GuardOp {
        GuardOp::parse(name, &|k| attributes.iter().find(|a| a.0 == k).map(|a| a.1)).unwrap()
    }

    fn nowhere(_: u64) -> Option<Vec3> {
        None
    }

    fn ped() -> Ped<'static> {
        Ped { position: [0.0; 3], heading: 0.0, skater: None, target: &nowhere, dt: DT }
    }

    fn skater(position: Vec3) -> Skater {
        Skater { id: 9, position, velocity: [0.0; 3], zone: Zone::Area, clear: true, wiped_out: false }
    }

    fn guard(position: Vec3) -> PedBrain {
        let mut b = PedBrain::default();
        b.first.view.guard.skater = Some(skater(position));
        b
    }

    fn clips(b: &PedBrain) -> Vec<&'static str> {
        b.chase_requests.iter().filter_map(|r| if let ChaseRequest::GestureClip { clip } = r { Some(*clip) } else { None }).collect()
    }

    /// Runs the clip that was asked for to its end.
    fn finish_clip(o: &GuardOp, b: &mut PedBrain) {
        b.gesture_busy = true;
        update(o, b, &ped());
        b.gesture_busy = false;
    }

    #[test]
    fn a_route_goes_round_or_back_and_forth() {
        let walk = |b: &Beat| (0..6).map(|s| b.point(s)[0] + b.point(s)[2]).collect::<Vec<_>>();
        let round = Beat::new(vec![[0.0; 3], [10.0, 0.0, 0.0], [10.0, 0.0, 10.0], [0.0, 0.0, 10.0]]).unwrap();
        assert_eq!(walk(&round), [0.0, 10.0, 20.0, 10.0, 0.0, 10.0]);
        let line = Beat::new(vec![[0.0; 3], [10.0, 0.0, 0.0], [20.0, 0.0, 0.0]]).unwrap();
        assert_eq!(walk(&line), [0.0, 10.0, 20.0, 10.0, 0.0, 10.0]);
        assert_eq!((line.farthest(&[[1.0, 0.0, 0.0]]), line.distance([20.0, 5.0, 3.0])), (2, 3.0));
        assert!(line.reached(1, [10.2, 3.0, 0.0]) && !line.reached(1, [11.0, 0.0, 0.0]));
        assert_eq!(Beat::new(vec![[1.0; 3]]).unwrap().point(7), [1.0; 3]);
        assert!(Beat::new(Vec::new()).is_none());
    }

    #[test]
    fn a_guards_area_comes_from_the_painted_name() {
        assert_eq!(area_of("NoSkateZone_Buffer"), Some("NoSkateZone_"));
        assert_eq!(area_of("SkateShop"), None);
        let at = |name| zone("NoSkateZone_", name);
        assert_eq!([at(Some("NoSkateZone_Area")), at(Some("NoSkateZone_Buffer")), at(Some("HighAlert_Area")), at(None)], [Zone::Area, Zone::Buffer, Zone::Outside, Zone::Outside]);
    }

    #[test]
    fn a_guard_sees_25_meters_ahead_in_a_narrow_cone() {
        let see = op("CanSeeSkater", &[("distance", 25.0), ("FOVAngle", 60.0), ("EyeHeight", 1.6)]);
        let at = |degrees: f32, d: f32| {
            let a = degrees.to_radians();
            guard([a.sin() * d, 1.6, a.cos() * d])
        };
        assert!(evaluate(&see, &at(0.0, 24.0)) && !evaluate(&see, &at(0.0, 26.0)));
        assert!(evaluate(&see, &at(17.0, 20.0)) && !evaluate(&see, &at(19.0, 20.0)) && !evaluate(&see, &at(180.0, 5.0)));
        let wide = op("CanSeeSkater", &[("distance", 40.0), ("FOVAngle", 180.0), ("EyeHeight", 1.6)]);
        assert!(evaluate(&wide, &at(52.0, 39.0)) && !evaluate(&wide, &at(55.0, 39.0)));
        let mut hidden = at(0.0, 10.0);
        hidden.first.view.guard.skater.as_mut().unwrap().clear = false;
        assert!(!evaluate(&see, &hidden) && !evaluate(&see, &PedBrain::default()));
    }

    #[test]
    fn a_guard_hears_within_its_distance() {
        let hear = op("CanHearSkater", &[("distance", 40.0)]);
        let mut b = PedBrain::default();
        assert!(!evaluate(&hear, &b));
        b.first.view.guard.heard = Some([0.0, 0.0, 40.0]);
        assert!(evaluate(&hear, &b));
        b.first.view.guard.heard = Some([0.0, 0.0, 41.0]);
        assert!(!evaluate(&hear, &b));
        assert!(hears(75.0, true, None) && !hears(76.0, true, None) && !hears(1.0, false, None));
        assert!(hears(37.5, false, Some(0.31)) && !hears(37.5, false, Some(0.29)));
    }

    #[test]
    fn zones_follow_the_guards_own_name() {
        assert_eq!(zone("Plaza", ["OtherArea", "PlazaBuffer"]), Zone::Buffer);
        assert_eq!(zone("Plaza", ["PlazaBuffer", "PlazaArea"]), Zone::Area);
        assert_eq!(zone("Plaza", ["OtherArea"]), Zone::Outside);
        let outside = op("SkaterIsOutsideGuardAreaAndBuffer", &[]);
        let mut b = guard([0.0; 3]);
        assert!(evaluate(&op("SkaterInGuardArea", &[]), &b) && !evaluate(&outside, &b));
        b.first.view.guard.skater.as_mut().unwrap().zone = Zone::Outside;
        assert!(evaluate(&outside, &b) && !evaluate(&outside, &PedBrain::default()));
    }

    #[test]
    fn distances_compare_with_less_and_greater() {
        let b = guard([3.0, 5.0, 4.0]);
        assert!(evaluate(&op("YDistanceFromSkater", &[("less", 6.0)]), &b) && !evaluate(&op("YDistanceFromSkater", &[("less", 5.0)]), &b));
        let far = |k, v| evaluate(&op("DistanceFromSkater", &[(k, v)]), &b);
        assert!(far("less", 7.1) && !far("less", 7.0) && far("greater", 7.0) && !far("greater", 7.1));
    }

    #[test]
    fn a_warned_skater_is_chased_when_the_timer_runs_out() {
        let (start, expired, force) = (op("StartBeginChaseTimer", &[("timebeforechase", 5.5)]), op("StartChaseTimerExpired", &[]), op("ForceFirstWarningHasExpired", &[]));
        let mut b = PedBrain::default();
        begin(&op("StartForceWarnTimer", &[("timebeforewarn", 5.0)]), &mut b, &ped());
        assert!(!evaluate(&expired, &b) && !evaluate(&force, &b));
        b.tick_timers(5.0);
        assert!(evaluate(&force, &b));
        begin(&start, &mut b, &ped());
        assert!(!evaluate(&force, &b));
        b.tick_timers(3.0);
        begin(&start, &mut b, &ped());
        b.tick_timers(2.6);
        assert!(evaluate(&expired, &b));
        begin(&op("ClearBeginChaseTimer", &[]), &mut b, &ped());
        assert!(!evaluate(&expired, &b));
    }

    #[test]
    fn warnings_count_up_and_wait_for_the_next() {
        let (warn, next, done) = (op("SecurityGuardIssueWarning", &[("timebeforenextwarn", 2.5)]), op("MinTimeAfterWarn", &[]), op("SGIntentPacketComplete", &[]));
        let mut b = guard([0.0, 0.0, 2.0]);
        let mut speech = Vec::new();
        for _ in 0..3 {
            begin(&warn, &mut b, &ped());
            speech.push(b.speech.unwrap());
            assert!(!evaluate(&next, &b) && !evaluate(&done, &b));
            finish_clip(&warn, &mut b);
            assert!(evaluate(&done, &b));
            end(&warn, &mut b);
            b.tick_timers(2.5);
            assert!(evaluate(&next, &b));
        }
        assert_eq!(speech, [23, 24, 22]);
        assert_eq!(clips(&b), [WARN_FORWARD; 3]);
        assert!(b.look_at.is_empty());
        begin(&op("GuardArea", &[]), &mut b, &ped());
        assert_eq!(b.first.warn_count, 0);
    }

    #[test]
    fn a_guard_investigates_what_it_heard_in_its_area() {
        let o = op("SecurityGuardInvestigate", &[("timeout", 10.0), ("speed", 3.0), ("radio", 0.0)]);
        let mut b = PedBrain::default();
        b.first.view.guard.heard = Some([0.0, 0.0, 9.0]);
        begin(&o, &mut b, &ped());
        update(&o, &mut b, &ped());
        assert_eq!((b.approach, b.speed_suggestion), (None, Some(0.0)));
        b.first.view.guard.heard_in_area = true;
        update(&o, &mut b, &ped());
        assert_eq!(b.approach, Some(([0.0, 0.0, 9.0], 3.0)));
        assert!(clips(&b).is_empty() && b.timer(INVESTIGATE_TIMER) == 10.0);
        end(&o, &mut b);
        assert_eq!((b.timer(INVESTIGATE_TIMER), b.channel_stop), (0.0, Some(0.4)));
    }

    #[test]
    fn a_following_guard_walks_when_near() {
        let o = op("SecurityGuardFollowSkater", &[("walkDistance", 5.0), ("maxSpeed", 8.0)]);
        let speed = |z: f32| {
            let mut b = guard([0.0, 0.0, z]);
            update(&o, &mut b, &ped());
            b.speed_suggestion
        };
        assert_eq!([speed(4.9), speed(5.1)], [Some(2.0), Some(8.0)]);
    }

    #[test]
    fn a_chaser_aims_ahead_of_the_skater() {
        // Behind the skater and out of the radius: one second ahead.
        assert_eq!(chase_aim([0.0; 3], [0.0, 0.0, 10.0], [0.0, 0.0, 6.0], 1.0, 8.0), [0.0, 0.0, 16.0]);
        // Never further ahead than the guard is away.
        assert_eq!(chase_aim([0.0; 3], [0.0, 0.0, 10.0], [0.0, 0.0, 20.0], 1.0, 8.0), [0.0, 0.0, 20.0]);
        // Near, in the skater's way, or the skater stands: at them.
        assert_eq!(chase_aim([0.0; 3], [0.0, 0.0, 7.0], [0.0, 0.0, 6.0], 1.0, 8.0), [0.0, 0.0, 7.0]);
        assert_eq!(chase_aim([0.0; 3], [0.0, 0.0, 30.0], [0.0, 0.0, -6.0], 1.0, 8.0), [0.0, 0.0, 30.0]);
        assert_eq!(chase_aim([0.0; 3], [0.0, 0.0, 30.0], [0.0; 3], 1.0, 8.0), [0.0, 0.0, 30.0]);
        let mut b = guard([0.0, 0.0, 10.0]);
        b.first.view.guard.skater.as_mut().unwrap().velocity = [0.0, 0.0, 6.0];
        update(&op("ChaseSkater", &[("chasetargetleadtime", 1.0)]), &mut b, &ped());
        assert_eq!(b.approach, Some(([0.0, 0.0, 16.0], 6.0 + retail::CHASE_SPEED_MARGIN)));
    }

    #[test]
    fn a_chaser_tires_after_20_seconds_near_the_skater_and_rests_7() {
        let (chase, tired) = (op("ChaseSkater", &[("setexhausttimeoutseconds", 20.0)]), op("IsExhausted", &[]));
        let mut b = guard([0.0, 9.0, 4.9]);
        begin(&chase, &mut b, &ped());
        assert!(evaluate(&op("IsChasingSkater", &[]), &b));
        b.tick_timers(19.9);
        assert!(!evaluate(&tired, &b));
        b.tick_timers(0.2);
        assert!(evaluate(&tired, &b));
        b.first.view.guard.skater = Some(skater([0.0, 0.0, 5.1]));
        assert!(!evaluate(&tired, &b));
        let (rest, rested) = (op("RestFromChase", &[("setresttimeoutseconds", 7.0)]), op("IsRested", &[]));
        begin(&rest, &mut b, &ped());
        assert!(b.chase_resting && b.speech == Some(35));
        b.tick_timers(6.9);
        assert!(!evaluate(&rested, &b));
        b.tick_timers(0.2);
        assert!(evaluate(&rested, &b));
        end(&rest, &mut b);
        assert!(!b.chase_resting && b.look_at.is_empty());
    }

    #[test]
    fn a_chaser_loses_a_skater_out_of_view_for_8_seconds() {
        let chase = op("ChaseSkater", &[("initialoutofviewtimeout", 8.0)]);
        let lost = op("SkaterIsOutOfViewTimeout", &[("time", 8.0), ("distance", 50.0), ("angle", 35.0), ("originheight", 1.8)]);
        let mut b = guard([0.0, 1.8, 20.0]);
        begin(&chase, &mut b, &ped());
        b.tick_timers(7.0);
        assert!(!evaluate(&lost, &b));
        update(&chase, &mut b, &ped());
        b.first.view.guard.skater = Some(skater([0.0, 1.8, -20.0]));
        b.tick_timers(7.9);
        assert!(!evaluate(&lost, &b));
        update(&chase, &mut b, &ped());
        b.tick_timers(0.2);
        assert!(evaluate(&lost, &b));
    }

    #[test]
    fn takedowns_fit_by_side_and_reach() {
        let found = |p: Vec3, v: Vec3| takedowns(&TAKEDOWNS, [0.0; 3], 0.0, p, v).iter().map(|f| f.0).collect::<Vec<_>>();
        assert!(found([0.0, 0.0, 4.0], [0.0; 3]).is_empty());
        // Where the skater will be counts: 4 m/s toward the guard.
        assert!(found([0.0, 0.0, 2.3], [0.0, 0.0, -4.0]).contains(&0));
        let (left, right) = (found([1.0, 0.0, 0.1], [0.0; 3]), found([-1.0, 0.0, 0.1], [0.0; 3]));
        assert_eq!((left, right), (vec![1, 3], vec![2, 4]));
        // Right ahead but soon gone: the catch-all.
        assert_eq!(found([0.0, 0.0, 1.4], [0.0, 0.0, 9.0]), [CATCH_ALL]);
    }

    #[test]
    fn a_touch_during_the_attempt_takes_the_skater_down() {
        let (predict, attempt) = (op("DoTakeDownPredictions", &[]), op("AttemptTakeDown", &[]));
        let mut b = guard([0.0, 0.0, 1.0]);
        begin(&predict, &mut b, &ped());
        assert!(!evaluate(&op("CanAttemptTakeDown", &[]), &b));
        update(&predict, &mut b, &ped());
        assert!(evaluate(&op("CanAttemptTakeDown", &[]), &b));
        begin(&attempt, &mut b, &ped());
        assert!(b.takedown_active && b.takedown_target == Some(9) && clips(&b).len() == 1);
        b.gesture_busy = true;
        b.takedown_contact = true;
        update(&attempt, &mut b, &ped());
        assert_eq!(b.takedown_result, Some(1));
        assert!(b.chase_requests.contains(&ChaseRequest::Takedown { target: 9 }));
        b.gesture_busy = false;
        update(&attempt, &mut b, &ped());
        assert_eq!(b.takedown_result, Some(2));
        end(&attempt, &mut b);
        assert!(!b.takedown_active);
    }

    #[test]
    fn a_missed_dive_may_trip_the_guard() {
        let run = |chance: f32| {
            let attempt = op("AttemptTakeDown", &[("tripChance", chance)]);
            let mut b = guard([0.0, 0.0, 1.0]);
            b.takedown_choice = Some(TakedownChoice { entry: 5, mirrored: false, predicted: [0.0; 3], trips: true });
            begin(&attempt, &mut b, &ped());
            finish_clip(&attempt, &mut b);
            update(&attempt, &mut b, &ped());
            (b.takedown_result, b.begin_colliding, b.pending_reaction.is_some())
        };
        assert_eq!((run(1.0), run(-1.0)), ((Some(3), true, true), (Some(3), false, false)));
    }

    #[test]
    fn a_guard_waits_where_the_skater_left_its_area() {
        let (wait, over) = (op("SecurityWaitForSkaterToLeaveBuffer", &[("timeout", 5.0)]), op("LeaveNoSkaterBufferTimeout", &[]));
        let mut b = guard([0.0, 0.0, 6.0]);
        update(&op("RecordSkaterNoSkateZonePosition", &[]), &mut b, &ped());
        begin(&wait, &mut b, &ped());
        let k = Skater { zone: Zone::Buffer, ..skater([0.0, 0.0, 12.0]) };
        b.first.view.guard.skater = Some(k);
        update(&op("RecordSkaterNoSkateZonePosition", &[]), &mut b, &ped());
        b.tick_timers(5.0);
        update(&wait, &mut b, &ped());
        assert_eq!(b.approach, Some(([0.0, 0.0, 6.0], retail::BUFFER_SPEED)));
        assert!(!evaluate(&over, &b));
        b.first.view.guard.skater = Some(Skater { zone: Zone::Outside, ..k });
        b.first.view.guard.position = [0.0, 0.0, 6.0];
        b.tick_timers(5.0);
        update(&wait, &mut b, &ped());
        assert_eq!((b.speed_suggestion, b.face), (Some(0.0), Some([0.0, 0.0, 12.0])));
        assert!(evaluate(&over, &b));
    }

    #[test]
    fn a_catch_is_told_and_the_skater_is_left_alone_for_10_seconds() {
        let free = op("ReturnToGuardAreaIgnoreTimeout", &[]);
        let mut b = PedBrain::default();
        assert!(evaluate(&free, &b));
        begin(&op("CatchSkater", &[]), &mut b, &ped());
        assert!(b.first.guard.caught && !evaluate(&free, &b));
        b.tick_timers(10.0);
        assert!(evaluate(&free, &b));
    }

    #[test]
    fn a_collision_is_remembered_until_the_guard_returns() {
        let hit = op("HasCollideWithSkater", &[]);
        let mut b = PedBrain::default();
        update(&op("SecurityGuardCollideState", &[]), &mut b, &ped());
        assert!(!evaluate(&hit, &b));
        b.first.view.skater_contact = true;
        update(&op("SecurityGuardCollideState", &[]), &mut b, &ped());
        b.first.view.skater_contact = false;
        assert!(evaluate(&hit, &b));
        begin(&op("ReturnToGuardArea", &[]), &mut b, &ped());
        assert!(!evaluate(&hit, &b));
    }

    #[test]
    fn a_guard_turns_to_its_post_before_it_walks() {
        let facing = op("IsFacingInterimTarget", &[]);
        let mut b = PedBrain::default();
        assert!(evaluate(&facing, &b));
        b.first.view.guard.post = Some([5.0, 0.0, 0.0]);
        assert!(!evaluate(&facing, &b));
        b.first.view.guard.heading = 70.0f32.to_radians();
        assert!(evaluate(&facing, &b));
        let o = op("GuardArea", &[]);
        update(&o, &mut b, &ped());
        assert_eq!((b.approach, b.speech), (Some(([5.0, 0.0, 0.0], retail::GUARD_SPEED)), Some(33)));
    }

    #[test]
    fn every_takedown_clip_is_loaded() {
        assert!(TAKEDOWNS.iter().flat_map(|e| e.clips).all(|c| CLIPS.contains(&c)));
    }
}
