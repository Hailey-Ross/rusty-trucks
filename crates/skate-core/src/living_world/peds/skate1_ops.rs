//! The operations of the first Skate's `Pedestrian` state graph that Skate 3's graph does not have, or has with
//! another meaning. Addresses are the first Skate's program. Pure: the game fills [`View`] before each step and
//! reads the outputs from [`State`] and the ped brain.

use super::super::Vec3;
use super::skate1_guard as guard;
use super::brain::{motion, ChaseRequest, LookTarget, PedBrain, PedOp, LOOK_AT_DEPTH};
use std::collections::BTreeMap;

/// Only the first Skate's graph has this operation: a graph with it is read with [`Op::parse`] first.
pub const MARKER: &str = "IsPedRequiredToBeginColliding";
/// Skate 2's graph has this operation and Skate 3's does not: it is read with [`Op::parse_second`] first.
pub const SECOND_MARKER: &str = "IsPatrolling";
/// The operations Skate 2's graph shares by name with the first Skate's. Not checked: that its program does the same.
pub const SECOND_OPS: &[&str] = &[
    "IsOnRoad", "IsOnIntersection", "IsEnteringCrossWalk", "WalkSignSaysGo", "IsPatrolling", "IsTargetingWaypoint", "Patrol", "UseCrossWalk",
    "WanderOnRoad",
];

/// Timer ids of the first Skate (`82550110`).
pub mod timer {
    pub const ALERT: i32 = 7;
    pub const AMBIENCE: i32 = 11;
    pub const PHONE: i32 = 12;
    pub const WANDER_WAIT: i32 = 14;
    pub const ALTERNATE_PATHING: i32 = 21;
}

/// Constants of the first Skate's program (m/s, seconds, meters).
pub mod retail {
    pub const WALK_SPEED: f32 = 2.0;
    pub const BRISK_SPEED: f32 = 4.0;
    pub const BRISK_CHANCE: f32 = 0.5;
    pub const SIDE_SPEED: f32 = 1.8;
    pub const PATROL_SPEED: f32 = 8.0;
    pub const CROSS_SPEED: f32 = 1.8;
    /// Skate 2's (`825b9030`).
    pub const SECOND_CROSS_SPEED: f32 = 2.0;
    /// Skate 2's way off the road (`825b7cb0`).
    pub const SECOND_SIDE_SPEED: f32 = 4.0;
    pub const CROSS_LATE_SPEED: f32 = 4.0;
    pub const FLEE_INITIAL: f32 = 4.0;
    pub const FLEE_FAST: f32 = 7.0;
    pub const ALERT_SECONDS: f32 = 4.0;
    pub const PHONE_SECONDS: f32 = 10.0;
    pub const PHONE_CHANCE: f32 = 50.0;
    pub const ALTERNATE_SECONDS: f32 = 60.0;
    pub const CHANNEL_FADE: f32 = 0.2;
    pub const LEAD_RADIUS: f32 = 3.0;
    pub const LEAD_PEDS: usize = 16;
    pub const LEAD_DOT: f32 = 0.9;
    pub const NEARBY_PEDS: usize = 10;
}

/// ChannelWarn's front cone (`8252c650`). The angle is in radians, see [`guard::Cone`]: a half angle of 58.3 degrees.
pub const WARN_FRONT: guard::Cone = guard::Cone { distance: 10.0, angle: 45.0, height: 0.0 };
/// Ours: how long a requested clip may take to show up on the channel.
pub const CHANNEL_START_SECONDS: f32 = 0.25;
/// Ours: how far past the road's edge WanderOnRoad aims.
pub const ROAD_EXIT_MARGIN: f32 = 1.5;
/// Ours: how far ahead a fleeing ped without a route aims.
pub const FLEE_AHEAD: f32 = 5.0;

pub const ALERT: &str = "Alert";
pub const AMBIENT: &str = "Ambient";
pub const WARN_FORWARD: &str = "WarnForward";
pub const WARN_LEFT: &str = "WarnLeft";
pub const WARN_RIGHT: &str = "WarnRight";
pub const PHONE_INTO: &str = "ConverseCellRightInto";
pub const PHONE_CYCLE: &str = "ConverseCellRightCyc";
pub const PHONE_OUT: &str = "ConverseCellRightOut";
/// The clip names the loader resolves for these operations.
pub const CLIPS: &[&str] = &[ALERT, AMBIENT, WARN_FORWARD, WARN_LEFT, WARN_RIGHT, PHONE_INTO, PHONE_CYCLE, PHONE_OUT];
/// The speeds an animation set may name (`velocityTag...`).
pub const SPEED_TAGS: &[&str] = &["FleeSpeedInitial", "FleeSpeedFast", "FwdWalkSpeed"];

/// `SendSpeechEvent`'s names in value order (constructor `827e0db0`). Skate 3 numbers them differently.
pub const SPEECH_EVENTS: &[&str] = &[
    "PedestrianWandering", "PedestrianAvoidJump", "PedestrianAvoidSkater", "PedestrianChooseAvoidancePath",
    "PedestrianCollisionKnockdown", "PedestrianCollisionStanding", "PedestrianRecoveringFromCollision",
    "PedestrianColliding", "PedestrianDoWarning", "PedestrianWitnessCollision", "PedestrianLongCheer",
    "PedestrianShortCheer", "PedestrianStopCheer", "PedestrianBored", "PedestrianShout", "GreetPlayer",
    "PictureTaking", "BumpedWhileTakingPictures", "PhotographerGreetsPlayer", "GreetingProcess",
    "SecurityInvestigating", "SecurityWatchWarnedSkater", "SecurityGuardIssueWarning", "SecurityGuardIssueWarningOne",
    "SecurityGuardIssueWarningTwo", "SecurityAttemptTakeDown", "PedestrianPissedOff", "SecurityChaseStarted",
    "SecurityAlmostCaught", "SecurityChaseCaught", "SecurityChaseEscape", "SecurityChaseResting",
    "SecurityReturnToGuardArea", "SecurityGuardArea", "SecurityWaitingForSkaterToLeaveArea", "PedestrianRestFromChase",
    "PedestrianConverseNeutral", "PedestrianConversePositive", "PedestrianConverseNegative",
    "PedestrianConverseNeutralBye", "PedestrianConversePositiveBye", "PedestrianConverseNegativeBye",
    "PedestrianConverseNeutralGreet", "PedestrianConversePositiveGreet", "PedestrianConverseNegativeGreet",
    "PedestrianStern", "PedestrianWarnDefault", "PedestrianRunMedDefault", "PedestrianRunDefault",
    "PedestrianFleeDefault", "PedestrianRunFromHonker", "PedestrianRunFastDefault", "RecognitionHeroOne",
    "RecognitionHeroTwo", "RecognitionHeroThree", "RecognitionAntiHeroOne", "RecognitionAntiHeroTwo",
    "RecognitionAntiHeroThree", "PedestrianOnCellPhone", "PedestrianCellHello", "PedestrianCellGoodBye",
    "PedestrianStopped", "PedestrianBriskWalk", "PedestrianIdle", "PedestrianWalk", "PedGrunt",
];

/// A speech event's value, `None` for a name the program does not list.
pub fn speech_value(name: &str) -> Option<i32> {
    SPEECH_EVENTS.iter().position(|n| *n == name).map(|i| i as i32)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compare {
    Less,
    Equal,
    Greater,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    /// `8252a950` / `8252aa88`.
    Wander { set_speed: bool, tag: Option<String> },
    /// `82539270`.
    NoRoadWander,
    /// `8252bfc8`: every update, so it wins over the behaviors before it.
    SuggestVelocity { linear: f32 },
    SendSpeech { value: i32 },
    /// `82528d38`.
    Colliding { warn_chance: f32, broadcast_radius: f32 },
    WanderAmbience { interval: f32, odds: f32, phone_seconds: f32 },
    PedestrianAlert,
    ScanForLeadPedestrian,
    AvoidSkater { initial_tag: String, fast_tag: String, time_to_fast: f32 },
    ChannelWarn,
    CollisionNearbyReaction,
    Patrol,
    /// The speed while the walk light allows it.
    UseCrossWalk { walk: f32 },
    WaitForCrossWalk,
    WanderFollow,
    WanderOnRoad { speed: f32 },
    WanderWait,
    IsOnRoad,
    IsOnIntersection,
    IsEnteringCrossWalk,
    HasCrossedCrossWalk,
    WalkSignSaysGo,
    AlertComplete,
    AlternatePathingTimedOut,
    HasLeadPedestrian,
    IsPatrolling,
    IsTargetingWaypoint,
    WanderWaitTimer,
    ColliderNearby,
    IsPedestrianChannelComplete,
    ShouldFlee { collisions: f32 },
    ShouldWarn,
    WarnCount { compare: Compare, value: f32 },
    /// Skate 2: the ped has a sidewalk route.
    HasRoadWanderTarget,
    /// Skate 2: looks for a sidewalk. The game does that before every step, so nothing is left to do here.
    CheckForRoadTarget,
    /// An operation of the security guards' graph.
    Guard(guard::GuardOp),
}

impl Op {
    /// `None`: not one of these; [`PedOp::parse`] reads it.
    pub fn parse(name: &str, text: &dyn Fn(&str) -> Option<String>, float: &dyn Fn(&str) -> Option<f32>) -> Option<Op> {
        Some(match name {
            "Wander" => Op::Wander {
                set_speed: text("setSpeed").is_none_or(|v| !matches!(v.to_ascii_lowercase().as_str(), "false" | "0")),
                tag: text("velocityTag"),
            },
            "NoRoadWander" => Op::NoRoadWander,
            "SuggestVelocity" => Op::SuggestVelocity { linear: float("linear").unwrap_or(0.0) },
            "SendSpeechEvent" => Op::SendSpeech { value: text("speechevent").and_then(|n| speech_value(&n))? },
            "PedestrianColliding" => Op::Colliding {
                warn_chance: float("warnChance").unwrap_or(0.7),
                broadcast_radius: float("broadcastradius").unwrap_or(20.0),
            },
            "WanderAmbience" => Op::WanderAmbience {
                interval: float("ambiencetestinterval").unwrap_or(0.0),
                odds: float("oddsofdoingambienceontest").unwrap_or(0.0),
                phone_seconds: float("cellphonelength").unwrap_or(retail::PHONE_SECONDS),
            },
            "PedestrianAlert" => Op::PedestrianAlert,
            "ScanForLeadPedestrian" => Op::ScanForLeadPedestrian,
            "AvoidSkater" => Op::AvoidSkater {
                initial_tag: text("velocityTagInitial").unwrap_or_default(),
                fast_tag: text("velocityTagFast").unwrap_or_default(),
                time_to_fast: float("timeToFast").unwrap_or(0.0),
            },
            "ChannelWarn" => Op::ChannelWarn,
            "CollisionNearbyReaction" => Op::CollisionNearbyReaction,
            "Patrol" => Op::Patrol,
            "UseCrossWalk" => Op::UseCrossWalk { walk: retail::CROSS_SPEED },
            "WaitForCrossWalk" => Op::WaitForCrossWalk,
            "WanderFollow" => Op::WanderFollow,
            "WanderOnRoad" => Op::WanderOnRoad { speed: retail::SIDE_SPEED },
            "WanderWait" => Op::WanderWait,
            "IsOnRoad" => Op::IsOnRoad,
            "IsOnIntersection" => Op::IsOnIntersection,
            "IsEnteringCrossWalk" => Op::IsEnteringCrossWalk,
            "HasCrossedCrossWalk" => Op::HasCrossedCrossWalk,
            "WalkSignSaysGo" => Op::WalkSignSaysGo,
            "AlertComplete" => Op::AlertComplete,
            "AlternatePathingTimedOut" => Op::AlternatePathingTimedOut,
            "HasLeadPedestrian" => Op::HasLeadPedestrian,
            "IsPatrolling" => Op::IsPatrolling,
            "IsTargetingWaypoint" => Op::IsTargetingWaypoint,
            "WanderWaitTimer" => Op::WanderWaitTimer,
            "ColliderNearby" => Op::ColliderNearby,
            "IsPedestrianChannelComplete" => Op::IsPedestrianChannelComplete,
            "ShouldFlee" => Op::ShouldFlee { collisions: float("collisions").unwrap_or(2.0) },
            "ShouldWarn" => Op::ShouldWarn,
            "WarnCount" => Op::WarnCount {
                compare: match text("op").unwrap_or_default().as_str() {
                    "gt" => Compare::Greater,
                    "eq" => Compare::Equal,
                    _ => Compare::Less,
                },
                value: float("value").unwrap_or(0.0),
            },
            _ => return guard::GuardOp::parse(name, float).map(Op::Guard),
        })
    }

    /// Skate 2's graph: `None` for everything it reads as Skate 3 does.
    pub fn parse_second(name: &str, text: &dyn Fn(&str) -> Option<String>, float: &dyn Fn(&str) -> Option<f32>) -> Option<Op> {
        match name {
            "HasRoadWanderTarget" => Some(Op::HasRoadWanderTarget),
            "CheckForRoadTarget" => Some(Op::CheckForRoadTarget),
            "UseCrossWalk" => Some(Op::UseCrossWalk { walk: retail::SECOND_CROSS_SPEED }),
            "WanderOnRoad" => Some(Op::WanderOnRoad { speed: retail::SECOND_SIDE_SPEED }),
            n if SECOND_OPS.contains(&n) => Op::parse(n, text, float),
            _ => None,
        }
    }

    /// The operation whose begin and end also run: what the ped body already follows.
    pub fn base(&self) -> Option<&'static PedOp> {
        match self {
            Op::Wander { .. } => Some(&PedOp::Wander),
            Op::NoRoadWander => Some(&PedOp::NoRoadWander),
            Op::Colliding { .. } => Some(&PedOp::PedestrianColliding),
            _ => None,
        }
    }
}

/// The crosswalk leg of a ped's route (`8251f540`, `8251f448`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crossing {
    /// The far curb is not reached yet, so the ped counts as entering (`8251f540`).
    pub near_side: bool,
    /// The walk light; `None` without a signal.
    pub walk: Option<bool>,
    /// The point the ped faces while it waits.
    pub toward: Vec3,
}

/// The leg of its sidewalk route a ped is on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Leg {
    /// No route.
    #[default]
    None,
    Path,
    Crosswalk(Crossing),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Neighbor {
    pub id: u64,
    pub position: Vec3,
    pub velocity: Vec3,
}

/// What the game tells a ped before its graph runs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub on_road: bool,
    pub on_intersection: bool,
    /// The point beside the road WanderOnRoad walks to.
    pub road_exit: Option<Vec3>,
    pub leg: Leg,
    pub velocity: Vec3,
    /// Where the ped is walking to.
    pub target: Option<Vec3>,
    /// The peds within [`retail::LEAD_RADIUS`], at most [`retail::LEAD_PEDS`].
    pub neighbors: Vec<Neighbor>,
    /// The last contact was with the skater.
    pub skater_contact: bool,
    pub knocked_down: bool,
    /// The ped may use a phone (`ped+0x1300`).
    pub phone: bool,
    /// What a security guard sees and hears.
    pub guard: guard::Senses,
}

/// What PedestrianColliding tells the peds around it (`82528c90`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Broadcast {
    pub radius: f32,
    pub knockdown: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub view: View,
    /// The speeds the ped's animation set names.
    pub speeds: BTreeMap<String, f32>,
    pub should_warn: bool,
    pub warn_count: u32,
    pub collision_count: u32,
    /// A collision near the ped: who was hit, and whether it was a knockdown.
    pub collider: Option<u64>,
    pub collider_knockdown: bool,
    pub reacting: bool,
    pub lead: Option<u64>,
    /// No part of the program that sets this was found; a mod may.
    pub patrolling: bool,
    pub phone_talk: bool,
    pub brisk: bool,
    pub fleeing: bool,
    /// AvoidSkater's time left at the initial speed.
    pub initial_left: f32,
    /// A look target of ours is on the stack.
    pub looking: bool,
    pub channel_wait: f32,
    /// What a security guard keeps.
    pub guard: guard::Guard,
    /// For the game to deliver, then clear.
    pub broadcast: Option<Broadcast>,
}

/// What the operations read of the ped.
#[derive(Clone, Copy)]
pub struct Ped<'a> {
    pub position: Vec3,
    pub heading: f32,
    pub skater: Option<Vec3>,
    pub target: &'a dyn Fn(u64) -> Option<Vec3>,
    pub dt: f32,
}

pub(super) fn play(b: &mut PedBrain, clip: &'static str) {
    b.chase_requests.push(ChaseRequest::GestureClip { clip });
    b.first.channel_wait = CHANNEL_START_SECONDS;
}

pub(super) fn look(b: &mut PedBrain, target: LookTarget) {
    if b.look_at.len() < LOOK_AT_DEPTH {
        b.look_at.push(target);
        b.first.looking = true;
    }
}

pub(super) fn look_away(b: &mut PedBrain) {
    if std::mem::take(&mut b.first.looking) {
        b.look_at.pop();
    }
}

/// Waits for the clip asked for to show up on the channel.
pub(super) fn wait_clip(b: &mut PedBrain, dt: f32) {
    b.first.channel_wait = if b.gesture_busy { 0.0 } else { b.first.channel_wait - dt };
}

pub(super) fn flat(a: Vec3, b: Vec3) -> f32 {
    (a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)
}

/// ScanForLeadPedestrian (`825366d0`): the first ped going the same way that is nearer to where this one is going.
pub fn pick_lead(position: Vec3, velocity: Vec3, target: Option<Vec3>, neighbors: &[Neighbor]) -> Option<u64> {
    let target = target?;
    let own = flat(position, target);
    neighbors
        .iter()
        .take(retail::LEAD_PEDS)
        .find(|n| {
            let dot: f32 = (0..3).map(|i| velocity[i] * n.velocity[i]).sum();
            dot > retail::LEAD_DOT && flat(n.position, target) < own
        })
        .map(|n| n.id)
}

/// ChannelWarn's clip (`8252c650`): ahead or behind, else the skater's side. A growing heading turns left.
pub fn warn_clip(position: Vec3, heading: f32, skater: Option<Vec3>) -> &'static str {
    let Some(s) = skater else { return WARN_FORWARD };
    let f = [heading.sin(), 0.0, heading.cos()];
    let to = [s[0] - position[0], s[2] - position[2]];
    if to[0] * f[0] + to[1] * f[2] <= 0.0 || guard::in_cone(s, position, f, &WARN_FRONT) {
        WARN_FORWARD
    } else if to[0] * f[2] - to[1] * f[0] > 0.0 {
        WARN_LEFT
    } else {
        WARN_RIGHT
    }
}

/// The point just off a road piece (`left`, `right`: its edges, start and end) on the side nearer to `at`. The program
/// (`82536a98`) takes the nearer of two points its road piece stores; ours follows the edge itself.
pub fn road_exit(left: [Vec3; 2], right: [Vec3; 2], at: Vec3) -> Vec3 {
    let nearest = |e: [Vec3; 2]| {
        let d = [e[1][0] - e[0][0], e[1][2] - e[0][2]];
        let l = d[0] * d[0] + d[1] * d[1];
        let t = if l > 1e-6 { (((at[0] - e[0][0]) * d[0] + (at[2] - e[0][2]) * d[1]) / l).clamp(0.0, 1.0) } else { 0.0 };
        [0, 1, 2].map(|i| e[0][i] + (e[1][i] - e[0][i]) * t)
    };
    let (l, r) = (nearest(left), nearest(right));
    let (edge, other) = if flat(l, at) <= flat(r, at) { (l, r) } else { (r, l) };
    let width = flat(edge, other).sqrt().max(1e-3);
    let out = |i: usize| edge[i] + (edge[i] - other[i]) / width * ROAD_EXIT_MARGIN;
    [out(0), edge[1], out(2)]
}

/// The peds a broadcast from `hit` reaches. Ours: the nearest ones first; the program's order is not checked.
pub fn nearby_peds(hit: u64, at: Vec3, radius: f32, peds: &[(u64, Vec3)]) -> Vec<u64> {
    let mut near: Vec<(f32, u64)> = peds
        .iter()
        .filter(|(id, _)| *id != hit)
        .map(|(id, p)| (flat(at, *p) + (at[1] - p[1]).powi(2), *id))
        .filter(|(d, _)| *d <= radius * radius)
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    near.into_iter().take(retail::NEARBY_PEDS).map(|(_, id)| id).collect()
}

impl PedBrain {
    /// A collision happened near the ped (`825025c8`).
    pub fn nearby_collision(&mut self, hit: u64, knockdown: bool) {
        self.first.collider = Some(hit);
        self.first.collider_knockdown = knockdown;
    }

    /// The ped left the walkable area (`825016e0`).
    pub fn start_alternate_pathing(&mut self) {
        self.set_timer(timer::ALTERNATE_PATHING, retail::ALTERNATE_SECONDS);
    }
}

/// Where a ped of this graph heads on a map without a navmesh: its goal, or away from the skater. Ours.
pub fn free_goal(b: &PedBrain, at: Vec3, skater: Option<Vec3>) -> Option<Vec3> {
    if let Some((p, _)) = b.approach {
        return Some(p);
    }
    let s = skater.filter(|_| b.first.fleeing)?;
    let (dx, dz) = (at[0] - s[0], at[2] - s[2]);
    let d = dx.hypot(dz);
    (d > 1e-3).then(|| [at[0] + dx / d * FLEE_AHEAD, at[1], at[2] + dz / d * FLEE_AHEAD])
}

pub fn evaluate(op: &Op, b: &PedBrain) -> bool {
    let s = &b.first;
    let entering = matches!(s.view.leg, Leg::Crosswalk(c) if c.near_side);
    match op {
        Op::IsOnRoad => s.view.on_road,
        Op::IsOnIntersection => s.view.on_intersection,
        Op::IsEnteringCrossWalk => entering,
        Op::HasCrossedCrossWalk => !entering,
        Op::WalkSignSaysGo => match s.view.leg {
            Leg::None => false,
            Leg::Path => true,
            Leg::Crosswalk(c) => !c.near_side || c.walk.unwrap_or(true),
        },
        Op::AlertComplete => b.timer(timer::ALERT) <= 0.0,
        Op::AlternatePathingTimedOut => b.timer(timer::ALTERNATE_PATHING) <= 0.0,
        Op::HasLeadPedestrian => s.lead.is_some(),
        Op::IsPatrolling => s.patrolling && b.waypoint.is_some(),
        Op::IsTargetingWaypoint => b.waypoint.is_some(),
        Op::WanderWaitTimer => b.timer(timer::WANDER_WAIT) > 0.0,
        Op::ColliderNearby => s.collider.is_some(),
        Op::IsPedestrianChannelComplete => !b.gesture_busy && s.channel_wait <= 0.0,
        Op::ShouldFlee { collisions } => s.collision_count as f32 >= *collisions,
        Op::ShouldWarn => s.should_warn,
        Op::HasRoadWanderTarget => s.view.leg != Leg::None,
        Op::WarnCount { compare, value } => {
            let n = s.warn_count as f32;
            match compare {
                Compare::Less => n < *value,
                Compare::Equal => n == *value,
                Compare::Greater => n > *value,
            }
        }
        Op::Guard(op) => guard::evaluate(op, b),
        _ => false,
    }
}

pub fn begin(op: &Op, b: &mut PedBrain, ped: &Ped) {
    match op {
        Op::Wander { .. } => {
            b.first.collider = None;
            b.first.brisk = b.rng().unit() < retail::BRISK_CHANCE;
        }
        Op::SendSpeech { value } => b.speech = Some(*value),
        Op::Colliding { warn_chance, broadcast_radius } => {
            if b.first.view.skater_contact {
                if b.rng().unit() <= *warn_chance {
                    b.first.should_warn = true;
                }
                b.first.collision_count += 1;
            }
            b.first.broadcast = Some(Broadcast { radius: *broadcast_radius, knockdown: b.first.view.knocked_down });
        }
        Op::WanderAmbience { interval, .. } => b.set_timer(timer::AMBIENCE, *interval),
        Op::PedestrianAlert => {
            play(b, ALERT);
            b.set_timer(timer::ALERT, retail::ALERT_SECONDS);
            let at = b.first.collider.filter(|_| b.first.reacting);
            look(b, at.map_or(LookTarget::Ahead, LookTarget::Entity));
        }
        Op::AvoidSkater { time_to_fast, .. } => {
            if b.gesture_busy {
                b.channel_stop = Some(retail::CHANNEL_FADE);
            }
            b.first.initial_left = *time_to_fast;
            b.first.collision_count = 0;
            b.first.fleeing = true;
            look(b, LookTarget::Player);
        }
        Op::ChannelWarn => {
            b.first.should_warn = false;
            b.first.warn_count += 1;
            play(b, warn_clip(ped.position, ped.heading, ped.skater));
        }
        Op::CollisionNearbyReaction => b.first.reacting = true,
        Op::UseCrossWalk { .. } | Op::WanderFollow => b.motion_intent = Some(motion::WANDER),
        Op::Guard(op) => guard::begin(op, b, ped),
        _ => {}
    }
}

pub fn update(op: &Op, b: &mut PedBrain, ped: &Ped) {
    match op {
        // The speed of `velocityTag` follows the plain walk in the program; the disc has no FwdWalkSpeed.
        Op::Wander { set_speed: true, tag } => {
            let tagged = tag.as_ref().and_then(|t| b.first.speeds.get(t)).copied();
            b.speed_suggestion = Some(if b.first.brisk { retail::BRISK_SPEED } else { tagged.unwrap_or(retail::WALK_SPEED) });
        }
        Op::NoRoadWander => b.speed_suggestion = Some(retail::SIDE_SPEED),
        Op::SuggestVelocity { linear } => {
            b.speed_suggestion = Some(*linear);
            if let Some(a) = b.approach.as_mut() {
                a.1 = *linear;
            }
        }
        Op::WanderAmbience { interval, odds, phone_seconds } => ambience(b, *interval, *odds, *phone_seconds),
        Op::PedestrianAlert => {
            if let Some(at) = b.first.collider.filter(|_| b.first.reacting).and_then(|c| (ped.target)(c)) {
                b.speed_suggestion = Some(0.0);
                b.face = Some(at);
            }
        }
        Op::ScanForLeadPedestrian => {
            let v = &b.first.view;
            b.first.lead = pick_lead(ped.position, v.velocity, v.target, &v.neighbors);
        }
        Op::AvoidSkater { initial_tag, fast_tag, .. } => {
            let initial = b.first.initial_left > 0.0;
            let (tag, default) = if initial { (initial_tag, retail::FLEE_INITIAL) } else { (fast_tag, retail::FLEE_FAST) };
            b.first.initial_left -= ped.dt;
            b.speed_suggestion = Some(b.first.speeds.get(tag).copied().unwrap_or(default));
        }
        Op::ChannelWarn => wait_clip(b, ped.dt),
        Op::CollisionNearbyReaction => {
            if b.first.collider_knockdown {
                b.speech = speech_value("PedestrianWitnessCollision");
            }
        }
        Op::Patrol => {
            b.speed_suggestion = Some(retail::PATROL_SPEED);
            b.approach = b.waypoint.map(|w| (w, retail::PATROL_SPEED));
        }
        Op::UseCrossWalk { walk: speed } => {
            // Not checked: the speed where no light stands. Ours walks.
            let walk = matches!(b.first.view.leg, Leg::Crosswalk(c) if c.walk.unwrap_or(true));
            b.speed_suggestion = Some(if walk { *speed } else { retail::CROSS_LATE_SPEED });
        }
        Op::WaitForCrossWalk => {
            if let Leg::Crosswalk(c) = b.first.view.leg {
                b.face = Some(c.toward);
            }
        }
        Op::WanderFollow => {
            let v = b.first.view.neighbors.iter().find(|n| Some(n.id) == b.first.lead).map(|n| n.velocity);
            if let Some(speed) = v.map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()).filter(|s| *s > 0.0) {
                b.speed_suggestion = Some(speed);
            }
        }
        Op::WanderOnRoad { speed } => {
            b.speed_suggestion = Some(*speed);
            b.approach = b.first.view.road_exit.map(|p| (p, *speed));
        }
        Op::WanderWait => b.speed_suggestion = Some(0.0),
        Op::Guard(op) => guard::update(op, b, ped),
        _ => {}
    }
}

pub fn end(op: &Op, b: &mut PedBrain) {
    match op {
        Op::SuggestVelocity { .. } => b.speed_suggestion = None,
        Op::WanderAmbience { .. } => {
            if std::mem::take(&mut b.first.phone_talk) {
                play(b, PHONE_OUT);
            }
        }
        Op::PedestrianAlert => {
            look_away(b);
            b.face = None;
            // The hold is ours: the next state sets its own speed.
            if b.speed_suggestion == Some(0.0) {
                b.speed_suggestion = None;
            }
        }
        Op::AvoidSkater { .. } => {
            look_away(b);
            b.first.fleeing = false;
        }
        Op::CollisionNearbyReaction => {
            b.first.collider = None;
            b.first.reacting = false;
        }
        Op::WaitForCrossWalk => b.face = None,
        Op::Guard(op) => guard::end(op, b),
        _ => {}
    }
}

/// WanderAmbience's update (`825340e8`).
fn ambience(b: &mut PedBrain, interval: f32, odds: f32, phone_seconds: f32) {
    if b.first.phone_talk {
        if b.timer(timer::PHONE) > 0.0 {
            // The program queues the cycle behind the first clip; the channel here holds one.
            if !b.gesture_busy {
                play(b, PHONE_CYCLE);
            }
            b.speech = speech_value("PedestrianOnCellPhone");
        } else {
            play(b, PHONE_OUT);
            b.first.phone_talk = false;
            b.speech = speech_value("PedestrianCellGoodBye");
            b.set_timer(timer::AMBIENCE, interval);
        }
        return;
    }
    if b.timer(timer::AMBIENCE) > 0.0 || b.gesture_busy {
        return;
    }
    b.set_timer(timer::AMBIENCE, interval);
    if odds < b.rng().unit() * 100.0 {
        return;
    }
    let kind = b.rng().unit() * 100.0;
    if !b.first.view.phone {
        play(b, AMBIENT);
    } else if kind < retail::PHONE_CHANCE {
        play(b, PHONE_INTO);
        b.set_timer(timer::PHONE, phone_seconds);
        b.first.phone_talk = true;
        b.speech = speech_value("PedestrianCellHello");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op(name: &str, attributes: &[(&str, &str)]) -> Op {
        let text = |k: &str| attributes.iter().find(|a| a.0 == k).map(|a| a.1.to_string());
        let float = |k: &str| text(k).and_then(|v| v.parse().ok());
        Op::parse(name, &text, &float).unwrap()
    }

    fn beside(_: u64) -> Option<Vec3> {
        Some([1.0, 0.0, 0.0])
    }

    fn ped(skater: Option<Vec3>) -> Ped<'static> {
        Ped { position: [0.0; 3], heading: 0.0, skater, target: &beside, dt: 1.0 / 30.0 }
    }

    fn clips(b: &PedBrain) -> Vec<&'static str> {
        b.chase_requests.iter().filter_map(|r| if let ChaseRequest::GestureClip { clip } = r { Some(*clip) } else { None }).collect()
    }

    #[test]
    fn speech_names_follow_the_programs_values() {
        let value = |n| speech_value(n).unwrap();
        assert_eq!([value("PedestrianWandering"), value("PedestrianWitnessCollision"), value("PedestrianOnCellPhone"), value("PedestrianCellHello"), value("PedestrianCellGoodBye")], [0, 9, 58, 59, 60]);
        assert_eq!(speech_value("Nothing"), None);
    }

    #[test]
    fn two_skater_collisions_make_a_ped_flee_and_fleeing_forgets_them() {
        let (colliding, flee) = (op("PedestrianColliding", &[("warnChance", "1.0")]), op("ShouldFlee", &[]));
        let mut b = PedBrain::default();
        begin(&colliding, &mut b, &ped(None));
        assert_eq!((b.first.collision_count, b.first.should_warn), (0, false));
        b.first.view.skater_contact = true;
        begin(&colliding, &mut b, &ped(None));
        assert!(b.first.should_warn && !evaluate(&flee, &b));
        begin(&colliding, &mut b, &ped(None));
        assert!(evaluate(&flee, &b));
        let avoid = op("AvoidSkater", &[("velocityTagInitial", "FleeSpeedInitial"), ("velocityTagFast", "FleeSpeedFast"), ("timeToFast", "0")]);
        begin(&avoid, &mut b, &ped(Some([0.0, 0.0, 2.0])));
        assert!(!evaluate(&flee, &b) && b.first.fleeing && b.look_at == vec![LookTarget::Player]);
        update(&avoid, &mut b, &ped(None));
        assert_eq!(b.speed_suggestion, Some(retail::FLEE_FAST));
        b.first.speeds.insert("FleeSpeedFast".into(), 12.0);
        update(&avoid, &mut b, &ped(None));
        assert_eq!(b.speed_suggestion, Some(12.0));
        update(&op("Wander", &[("setSpeed", "false")]), &mut b, &ped(None));
        assert_eq!(b.speed_suggestion, Some(12.0));
        end(&avoid, &mut b);
        assert!(b.look_at.is_empty() && !b.first.fleeing);
    }

    #[test]
    fn a_warning_plays_toward_the_skater_and_counts() {
        assert_eq!(warn_clip([0.0; 3], 0.0, Some([0.0, 0.0, 3.0])), WARN_FORWARD);
        assert_eq!(warn_clip([0.0; 3], 0.0, Some([3.0, 0.0, 0.5])), WARN_LEFT);
        assert_eq!(warn_clip([0.0; 3], 0.0, Some([-3.0, 0.0, 0.5])), WARN_RIGHT);
        assert_eq!(warn_clip([0.0; 3], 0.0, Some([1.0, 0.0, 12.0])), WARN_LEFT);
        assert_eq!(warn_clip([0.0; 3], 0.0, Some([1.0, 0.0, -3.0])), WARN_FORWARD);
        let (warn, fresh, done) = (op("ChannelWarn", &[]), op("WarnCount", &[("op", "lt"), ("value", "1")]), op("IsPedestrianChannelComplete", &[]));
        let mut b = PedBrain::default();
        assert!(evaluate(&fresh, &b));
        b.first.should_warn = true;
        begin(&warn, &mut b, &ped(Some([0.0, 0.0, 3.0])));
        assert_eq!(clips(&b), [WARN_FORWARD]);
        assert!(!b.first.should_warn && !evaluate(&fresh, &b) && !evaluate(&done, &b));
        b.gesture_busy = true;
        update(&warn, &mut b, &ped(None));
        assert!(!evaluate(&done, &b));
        b.gesture_busy = false;
        assert!(evaluate(&done, &b));
    }

    #[test]
    fn a_missing_warning_clip_does_not_hold_the_ped() {
        let (warn, done) = (op("ChannelWarn", &[]), op("IsPedestrianChannelComplete", &[]));
        let mut b = PedBrain::default();
        begin(&warn, &mut b, &ped(None));
        for _ in 0..10 {
            update(&warn, &mut b, &ped(None));
        }
        assert!(evaluate(&done, &b));
    }

    #[test]
    fn ambience_waits_for_its_interval_and_may_use_a_phone() {
        let o = op("WanderAmbience", &[("ambiencetestinterval", "10"), ("oddsofdoingambienceontest", "100")]);
        let mut b = PedBrain::default();
        begin(&o, &mut b, &ped(None));
        update(&o, &mut b, &ped(None));
        assert!(clips(&b).is_empty());
        b.tick_timers(10.0);
        update(&o, &mut b, &ped(None));
        assert_eq!(clips(&b), [AMBIENT]);
        b.first.view.phone = true;
        for _ in 0..64 {
            b.tick_timers(10.0);
            update(&o, &mut b, &ped(None));
            if b.first.phone_talk {
                break;
            }
        }
        assert!(b.first.phone_talk && b.speech == Some(59));
        assert_eq!(clips(&b).last(), Some(&PHONE_INTO));
        update(&o, &mut b, &ped(None));
        assert_eq!((clips(&b).last(), b.speech), (Some(&PHONE_CYCLE), Some(58)));
        b.tick_timers(10.0);
        update(&o, &mut b, &ped(None));
        assert_eq!((clips(&b).last(), b.speech, b.first.phone_talk), (Some(&PHONE_OUT), Some(60), false));
    }

    #[test]
    fn a_ped_follows_one_ahead_going_the_same_way() {
        let n = |id, z: f32, v: f32| Neighbor { id, position: [0.0, 0.0, z], velocity: [0.0, 0.0, v] };
        let (v, t) = ([0.0, 0.0, 2.0], Some([0.0, 0.0, 10.0]));
        assert_eq!(pick_lead([0.0; 3], v, t, &[n(1, -1.0, 2.0), n(2, 1.0, -2.0), n(3, 2.0, 1.5)]), Some(3));
        assert_eq!(pick_lead([0.0; 3], v, None, &[n(3, 2.0, 1.5)]), None);
        let mut b = PedBrain::default();
        b.first.view = View { velocity: v, target: t, neighbors: vec![n(3, 2.0, 1.5)], ..Default::default() };
        update(&op("ScanForLeadPedestrian", &[]), &mut b, &ped(None));
        assert!(evaluate(&op("HasLeadPedestrian", &[]), &b));
        update(&op("WanderFollow", &[]), &mut b, &ped(None));
        assert_eq!(b.speed_suggestion, Some(1.5));
    }

    #[test]
    fn crosswalks_read_the_leg_and_the_light() {
        let (entering, crossed, go) = (op("IsEnteringCrossWalk", &[]), op("HasCrossedCrossWalk", &[]), op("WalkSignSaysGo", &[]));
        let mut b = PedBrain::default();
        let mut read = |leg| {
            b.first.view.leg = leg;
            [evaluate(&entering, &b), evaluate(&crossed, &b), evaluate(&go, &b)]
        };
        let leg = |near_side, walk| Leg::Crosswalk(Crossing { near_side, walk, toward: [0.0; 3] });
        assert_eq!(read(Leg::None), [false, true, false]);
        assert_eq!(read(Leg::Path), [false, true, true]);
        assert_eq!(read(leg(true, Some(false))), [true, false, false]);
        assert_eq!(read(leg(true, Some(true))), [true, false, true]);
        assert_eq!(read(leg(true, None)), [true, false, true]);
        assert_eq!(read(leg(false, Some(false))), [false, true, true]);
    }

    #[test]
    fn skate_2_shares_only_the_named_operations() {
        let parse = |name: &str| PedOp::parse_second(name, &|_| None, &|_| None);
        for name in SECOND_OPS {
            assert!(matches!(parse(name), PedOp::First(_)), "{name}");
        }
        assert!(matches!(parse(SECOND_MARKER), PedOp::First(Op::IsPatrolling)));
        // These mean what they mean in Skate 3.
        for name in ["Wander", "NoRoadWander", "SuggestVelocity", "SendSpeechEvent", "PedestrianColliding"] {
            assert_eq!(parse(name), PedOp::parse(name, &|_| None, &|_| None));
        }
        let PedOp::First(has) = parse("HasRoadWanderTarget") else { panic!() };
        let mut b = PedBrain::default();
        assert!(!evaluate(&has, &b));
        b.first.view.leg = Leg::Path;
        assert!(evaluate(&has, &b));
    }

    #[test]
    fn a_ped_hurries_once_the_walk_light_is_out() {
        let cross = op("UseCrossWalk", &[]);
        let speed = |walk| {
            let mut b = PedBrain::default();
            b.first.view.leg = Leg::Crosswalk(Crossing { near_side: true, walk, toward: [0.0; 3] });
            update(&cross, &mut b, &ped(None));
            b.speed_suggestion
        };
        assert_eq!([speed(Some(true)), speed(None), speed(Some(false))], [Some(retail::CROSS_SPEED), Some(retail::CROSS_SPEED), Some(retail::CROSS_LATE_SPEED)]);
        let second = PedOp::parse_second("UseCrossWalk", &|_| None, &|_| None);
        assert_eq!(second, PedOp::First(Op::UseCrossWalk { walk: retail::SECOND_CROSS_SPEED }));
    }

    #[test]
    fn a_ped_on_the_road_heads_for_the_nearer_edge() {
        let (left, right) = ([[-4.0, 0.0, 0.0], [-4.0, 0.0, 20.0]], [[4.0, 0.0, 0.0], [4.0, 0.0, 20.0]]);
        assert_eq!(road_exit(left, right, [-1.0, 0.0, 5.0]), [-4.0 - ROAD_EXIT_MARGIN, 0.0, 5.0]);
        let mut b = PedBrain::default();
        b.first.view.road_exit = Some(road_exit(left, right, [1.0, 0.0, 5.0]));
        update(&op("WanderOnRoad", &[]), &mut b, &ped(None));
        update(&op("SuggestVelocity", &[("linear", "2.0")]), &mut b, &ped(None));
        assert_eq!(b.approach, Some(([4.0 + ROAD_EXIT_MARGIN, 0.0, 5.0], 2.0)));
        assert_eq!(b.speed_suggestion, Some(2.0));
    }

    #[test]
    fn a_nearby_knockdown_is_watched_until_the_reaction_ends() {
        assert_eq!(nearby_peds(1, [0.0; 3], 20.0, &[(1, [0.0; 3]), (2, [30.0, 0.0, 0.0]), (3, [9.0, 0.0, 0.0]), (4, [5.0, 0.0, 0.0])]), [4, 3]);
        let (alert, react) = (op("PedestrianAlert", &[]), op("CollisionNearbyReaction", &[]));
        let mut b = PedBrain::default();
        b.nearby_collision(7, true);
        assert!(evaluate(&op("ColliderNearby", &[]), &b));
        begin(&alert, &mut b, &ped(None));
        begin(&react, &mut b, &ped(None));
        update(&alert, &mut b, &ped(None));
        update(&react, &mut b, &ped(None));
        assert_eq!((b.face, b.speech, b.look_at.clone()), (Some([1.0, 0.0, 0.0]), Some(9), vec![LookTarget::Ahead]));
        assert!(!evaluate(&op("AlertComplete", &[]), &b));
        b.tick_timers(retail::ALERT_SECONDS);
        assert!(evaluate(&op("AlertComplete", &[]), &b));
        end(&alert, &mut b);
        end(&react, &mut b);
        assert!(b.face.is_none() && b.look_at.is_empty() && b.first.collider.is_none() && b.speed_suggestion.is_none());
    }

    #[test]
    fn alternate_pathing_runs_a_minute() {
        let done = op("AlternatePathingTimedOut", &[]);
        let mut b = PedBrain::default();
        assert!(evaluate(&done, &b));
        b.start_alternate_pathing();
        assert!(!evaluate(&done, &b));
        b.tick_timers(retail::ALTERNATE_SECONDS);
        assert!(evaluate(&done, &b));
    }
}
