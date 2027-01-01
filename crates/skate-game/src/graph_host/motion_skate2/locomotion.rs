//! Stage machine of Skate 2's off-board run: twelve authored stages (contact, pass, air; right foot, left foot; twice).
//! The body is moved by physics, so the clips follow its speed.

pub(super) const STAGES: u8 = 12;
const STAGES_PER_FOOT: u8 = 3;
const CONTACT_STAGE: u8 = 0;
pub(super) const AIR_STAGE: u8 = 2;
/// An entry action (dismount, landing, runout) owns this many stages before the plain run.
const ENTRY_STAGES: u8 = 6;
/// A landing plays its landing clips for the first half of them and its way out for the second.
const LAND_OUT_STAGES: u8 = 3;

/// Body speed to normalized locomotion speed (1 / 4.2 m/s).
const SPEED_SCALE: f32 = f32::from_bits(0x3e73_cf3e);
/// Normalized speed the run may be left at.
const QUIT_SPEED: f32 = 0.2;
const FOOT_DOWN_SECONDS: f32 = 0.1;
const SPRINT_MOUNT_LEVEL: f32 = 0.5;
/// The run cannot start again this soon after it was left.
const REENTRY_SECONDS: f32 = 0.5;
/// `kJumpCloseToLanding`.
pub(super) const CLOSE_TO_LANDING_SECONDS: f32 = f32::from_bits(0x3e99_999a);
/// Playback rate change per update.
const PACE_RISE: f32 = 0.2;
const PACE_FALL: f32 = 0.15;
/// Our own bounds on the playback rate; Skate 2 follows foot trajectories instead.
const PACE_MIN: f32 = 0.3;
const PACE_MAX: f32 = 1.5;
/// The next stage is queued this many updates before the current one ends.
const QUEUE_UPDATES: f32 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Entry {
    Dismount,
    Land,
    RunoutFront,
    RunoutBack,
}

/// Set by the graph's nodes and hook, consumed when the run begins.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Flags {
    pub dismounting: bool,
    pub landing: bool,
    pub runout_front: bool,
    pub runout_back: bool,
}
impl Flags {
    fn entry(self) -> Option<Entry> {
        if self.dismounting {
            Some(Entry::Dismount)
        } else if self.runout_front {
            Some(Entry::RunoutFront)
        } else if self.runout_back {
            Some(Entry::RunoutBack)
        } else if self.landing {
            Some(Entry::Land)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Input {
    pub dt: f32,
    /// Horizontal speed of the body, m/s.
    pub body_speed: f32,
    pub vertical_velocity: f32,
    pub in_air: bool,
    pub time_to_land: f32,
    pub sprint: bool,
    pub mount: bool,
    /// Sprint level gained and lost per update.
    pub sprint_steps: [f32; 2],
    /// Landing speed that takes both feet, m/s.
    pub two_foot_speed: f32,
}

/// The stage clip now playing.
#[derive(Clone, Copy, Debug)]
pub(super) struct Playing {
    pub time: f32,
    pub length: f32,
    /// Forward speed the clip was made for, m/s.
    pub authored_speed: Option<f32>,
}

/// How the caller starts the stage in `stage()` / `selector()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Start {
    /// When the current clip ends.
    Sequence,
    Blend,
}

#[derive(Clone, Debug)]
pub(super) struct Locomotion {
    pub flags: Flags,
    pub starting_foot: u8,
    pub active: bool,
    stage: u8,
    queued: bool,
    entry: Option<(Entry, u8)>,
    two_foot: bool,
    jumping: bool,
    air_seconds: f32,
    time_to_land: f32,
    /// Last vertical velocity seen in the air, m/s.
    air_velocity: f32,
    speed: f32,
    sprint: f32,
    pace: f32,
    stage_seconds: f32,
    mount_requested: bool,
    since_leaving: f32,
    /// (normalized speed, m/s) of the run clips, slowest first.
    curve: Vec<(f32, f32)>,
}
impl Default for Locomotion {
    fn default() -> Self {
        Self {
            flags: Flags::default(),
            starting_foot: 0,
            active: false,
            stage: 0,
            queued: false,
            entry: None,
            two_foot: false,
            jumping: false,
            air_seconds: 0.0,
            time_to_land: 0.0,
            air_velocity: 0.0,
            speed: 0.0,
            sprint: 0.0,
            pace: 1.0,
            stage_seconds: 0.0,
            mount_requested: false,
            since_leaving: f32::MAX,
            curve: Vec::new(),
        }
    }
}
impl Locomotion {
    /// Once per graph update, in or out of the run.
    pub fn tick(&mut self, dt: f32) {
        self.since_leaving += dt;
    }
    pub fn initialize(&mut self, flags: Flags, starting_foot: u8) {
        self.flags = flags;
        self.starting_foot = starting_foot % 2;
    }
    pub fn begin(&mut self, body_speed: f32, vertical_velocity: f32, two_foot: bool) {
        *self = Self {
            active: true,
            stage: self.starting_foot * STAGES_PER_FOOT,
            entry: self.flags.entry().map(|entry| (entry, ENTRY_STAGES)),
            two_foot,
            air_velocity: vertical_velocity,
            speed: (body_speed * SPEED_SCALE).clamp(0.0, 1.0),
            since_leaving: self.since_leaving,
            curve: std::mem::take(&mut self.curve),
            ..Self::default()
        };
    }
    pub fn end(&mut self) {
        *self = Self {
            since_leaving: 0.0,
            curve: std::mem::take(&mut self.curve),
            ..Self::default()
        };
    }

    pub fn step(&mut self, input: &Input, playing: Option<Playing>) -> Option<Start> {
        self.speed = (input.body_speed * SPEED_SCALE).clamp(0.0, 1.0);
        let [gain, loss] = input.sprint_steps;
        self.sprint = (self.sprint + if input.sprint { gain } else { -loss }).clamp(0.0, 1.0);
        self.time_to_land = input.time_to_land;
        if input.in_air {
            self.air_velocity = input.vertical_velocity;
        }
        if let Some(playing) = playing {
            // A queued clip's own time moves only once it has taken over.
            self.queued &= !(playing.time > 0.0);
            self.stage_seconds = if self.queued { 0.0 } else { playing.time };
        }
        if self.jumping {
            self.air_seconds += input.dt;
            self.mount_requested = input.mount;
            if !input.in_air {
                self.land(input.two_foot_speed);
                return Some(Start::Blend);
            }
            if let Some(playing) = playing {
                self.pace_to_land(playing);
            }
            return None;
        }
        self.mount_requested = false;
        if input.in_air && input.time_to_land > CLOSE_TO_LANDING_SECONDS {
            self.take_off();
            return Some(Start::Blend);
        }
        let playing = playing?;
        if self.queued {
            return None;
        }
        self.pace_to_body(input.body_speed, playing);
        if playing.length - playing.time > input.dt * QUEUE_UPDATES {
            return None;
        }
        self.next_stage();
        self.queued = true;
        Some(Start::Sequence)
    }

    fn next_stage(&mut self) {
        self.stage = (self.stage + 1) % STAGES;
        self.stage_seconds = 0.0;
        self.entry = self
            .entry
            .and_then(|(entry, left)| (left > 1).then(|| (entry, left - 1)));
    }
    fn take_off(&mut self) {
        self.stage = self.stage / STAGES_PER_FOOT * STAGES_PER_FOOT + AIR_STAGE;
        self.stage_seconds = 0.0;
        self.queued = false;
        self.entry = None;
        self.jumping = true;
        self.air_seconds = 0.0;
    }
    fn land(&mut self, two_foot_speed: f32) {
        self.next_stage();
        self.jumping = false;
        self.mount_requested = false;
        self.two_foot = self.air_velocity.abs() > two_foot_speed;
        self.entry = Some((Entry::Land, ENTRY_STAGES));
        self.pace = 1.0;
    }
    fn pace_to_body(&mut self, body_speed: f32, playing: Playing) {
        let Some(authored) = playing.authored_speed.filter(|speed| *speed > 0.0) else {
            return;
        };
        // Stepping off, landing and running out end by themselves: a body that stands still must not stretch them.
        let slowest = if self.entry.is_some() { 1.0 } else { PACE_MIN };
        let target = (body_speed / authored).clamp(slowest, PACE_MAX);
        self.pace = target.clamp(self.pace - PACE_FALL, self.pace + PACE_RISE);
    }
    fn pace_to_land(&mut self, playing: Playing) {
        if let Some(pace) = pace_to_end(playing, self.pace, self.time_to_land) {
            self.pace = pace.clamp(PACE_MIN, PACE_MAX);
        }
    }

    pub fn stage(&self) -> u8 {
        self.stage
    }
    pub fn queued(&self) -> bool {
        self.queued
    }
    pub fn pace(&self) -> f32 {
        self.pace
    }
    /// Key of the clip set the stage's authored selector picks.
    pub fn selector(&self, holding_board: bool) -> &'static [u8] {
        if self.jumping {
            return b"Jump";
        }
        match self.entry {
            Some((Entry::Dismount, _)) => b"Dismount",
            Some((Entry::RunoutFront, _)) => b"RunoutFront",
            Some((Entry::RunoutBack, _)) => b"RunoutBack",
            Some((Entry::Land, left)) if left <= LAND_OUT_STAGES => b"LandOut",
            Some((Entry::Land, _)) if self.two_foot => b"Land",
            Some((Entry::Land, _)) => b"Land1FT",
            None if holding_board => b"Run",
            None => b"RunNB",
        }
    }
    pub fn landing_velocity(&self) -> f32 {
        self.air_velocity
    }
    pub fn set_curve(&mut self, mut curve: Vec<(f32, f32)>) {
        curve.sort_by(|a, b| a.1.total_cmp(&b.1));
        self.curve = curve;
    }
    /// The run clips' blend value whose authored speed is the body's.
    pub fn blend_speed(&self, body_speed: f32) -> f32 {
        let (Some(first), Some(last)) = (self.curve.first(), self.curve.last()) else {
            return self.speed;
        };
        if body_speed <= first.1 {
            return first.0;
        }
        self.curve
            .windows(2)
            .find(|pair| body_speed < pair[1].1)
            .map_or(last.0, |pair| {
                let t = (body_speed - pair[0].1) / (pair[1].1 - pair[0].1);
                pair[0].0 + (pair[1].0 - pair[0].0) * t
            })
    }

    fn on_foot(&self, foot: u8, mirrored: bool) -> bool {
        (self.stage / STAGES_PER_FOOT + u8::from(mirrored)) % 2 == foot
    }
    pub fn foot_down(&self, foot: u8, mirrored: bool) -> bool {
        self.active
            && !self.queued
            && self.stage % STAGES_PER_FOOT == CONTACT_STAGE
            && self.stage_seconds < FOOT_DOWN_SECONDS
            && self.on_foot(foot, mirrored)
    }
    /// In a jump longer than `minimum_air` and not about to land.
    pub fn in_jump_air(&self, foot: u8, mirrored: bool, minimum_air: f32) -> bool {
        self.jumping
            && self.air_seconds + self.time_to_land > minimum_air
            && self.time_to_land >= CLOSE_TO_LANDING_SECONDS
            && self.on_foot(foot, mirrored)
    }
    pub fn jumping(&self) -> bool {
        self.jumping
    }
    pub fn air_mount_requested(&self) -> bool {
        self.mount_requested
    }
    pub fn sprint_mount(&self) -> bool {
        self.sprint >= SPRINT_MOUNT_LEVEL
    }
    pub fn quit_allowed(&self) -> bool {
        self.speed <= QUIT_SPEED && self.stage % STAGES_PER_FOOT != AIR_STAGE
    }
    pub fn may_start(&self) -> bool {
        self.since_leaving > REENTRY_SECONDS
    }
    fn entering(&self, entry: Entry) -> bool {
        self.entry.is_some_and(|(current, _)| current == entry)
    }
    pub fn dismounting(&self) -> bool {
        self.flags.dismounting || self.entering(Entry::Dismount)
    }
    pub fn landing(&self) -> bool {
        self.flags.landing || self.entering(Entry::Land)
    }
    pub fn running_out(&self) -> bool {
        self.flags.runout_front
            || self.flags.runout_back
            || self.entering(Entry::RunoutFront)
            || self.entering(Entry::RunoutBack)
    }
}

/// Playback rate that ends the clip in `seconds`; `pace` is the rate its length is given at.
pub(super) fn pace_to_end(playing: Playing, pace: f32, seconds: f32) -> Option<f32> {
    (seconds > 0.0 && playing.length > 0.0)
        .then(|| (playing.length - playing.time).max(0.0) * pace / seconds)
}
