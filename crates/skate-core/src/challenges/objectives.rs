//! A challenge's objective group, engine independent: objective states, activation modes, the per-objective
//! records the conditions read (entered volumes, tricks, session marker flags), which messages evaluate an
//! objective, and the Flow / Reset controls. The condition itself is a callback here; setup translates retail's
//! predicates into data for it (docs/hails-additions/42-challenges.md "Decision: objectives as data, not Lua").
//! Retail behavior: research b841, b860, b863, b864, b865.
use std::collections::VecDeque;

/// Retail objective states (`obj+0x4F8`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    Inactive = 1,
    Armed = 2,
    Active = 4,
    Complete = 8,
    Failed = 0x10,
}

/// How an objective becomes active (row `ActivationMode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activation {
    /// 0: active at once.
    Immediate,
    /// 2 / 3: active inside a volume; leaving it fails the objective when `fail_on_exit`, else re-arms it.
    Volume { volume: u64, fail_on_exit: bool },
    /// 4: active from a wipeout, reset when the wipeout is over.
    Wipeout,
    /// 5: active from a sequence's begin, reset when it completes.
    Sequence,
}

/// The messages an objective group listens to. `mask_byte` is the `ObjectiveTriggers` byte that makes an active
/// objective evaluate on it (b864); messages without one only update records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Message {
    /// The bail ended, with its Hall of Meat score (82C6D890 adds it when the group's `wipeout_points` is set).
    WipeoutOver { score: i32 },
    /// A finished sequence (cMsgSequenceComplete, b841): its score, and `clean` = not wiped out and no session
    /// marker used. Only a clean one is evaluated and scored; every one resets the per-sequence objectives.
    SequenceComplete { score: i32, clean: bool },
    TriggerEnter { volume: u64 },
    TriggerExit { volume: u64 },
    ChallengeComplete,
    MarkerUsed,
    MarkerSet,
    SkaterPushed,
    /// Off board, on board or grabbing an object.
    Board,
    ManualPumped,
    AirCompleted,
    GrindCompleted,
    /// The group's own tick (byte 12; byte 13 for the gated tick).
    Tick { gated: bool },
    Wipeout,
    SequenceBegin,
    /// The first Skate's line timer starts or ends (ours): several landed lines under one timer count together.
    LineTimer { on: bool },
    /// A landed, announced trick (message 0x92CC9BBD; b865), keyed by hash64 of its scoring_trick name.
    TrickDone { key: u64 },
    /// A score step's banked points (cMsgPointsAwarded 0x071DE273, 82C71ED8): scored through PointsValid with
    /// sequence 0, no evaluation.
    PointsAwarded { score: i32 },
}

impl Message {
    pub fn mask_byte(self) -> Option<usize> {
        Some(match self {
            Message::WipeoutOver { .. } => 0,
            Message::SequenceComplete { clean: true, .. } => 1,
            Message::SequenceComplete { clean: false, .. } => return None,
            Message::TriggerEnter { .. } => 2,
            Message::ChallengeComplete => 3,
            Message::MarkerUsed | Message::MarkerSet => 5,
            Message::SkaterPushed => 6,
            Message::Board => 7,
            Message::ManualPumped => 8,
            Message::AirCompleted => 9,
            Message::GrindCompleted => 10,
            Message::Tick { gated: false } => 12,
            Message::Tick { gated: true } => 13,
            Message::TriggerExit { .. } | Message::Wipeout | Message::SequenceBegin | Message::TrickDone { .. }
            | Message::PointsAwarded { .. } | Message::LineTimer { .. } => return None,
        })
    }
}

/// Mask byte 4: a second pass, run only when the first pass completed an objective.
pub const SECOND_PASS: usize = 4;
pub const MASK_BYTES: usize = 14;
/// Entries kept in each per-objective list; the oldest drops first.
pub const LIST_MAX: usize = 32;

/// Which objectives a list shows (82C6D5E8; docs/hails-additions/42-challenges.md "Which goals are listed"). The masks
/// hold [`State`] bits. The default is the disc's default parameter row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listing {
    /// Group +104: the states listed.
    pub states: u32,
    /// Group +108: the states listed while the objective's change lingers.
    pub linger_states: u32,
    /// Group +112: armed and active objectives stay listed while another one lingers.
    pub keep_open: bool,
    /// Group updates (60 per second) a state change lingers for (82C73FC8).
    pub linger_updates: u32,
}

impl Default for Listing {
    fn default() -> Self {
        Self { states: u32::MAX, linger_states: 0, keep_open: true, linger_updates: 60 }
    }
}

/// What the list rule reads of one objective.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListRow {
    pub state: State,
    pub linger: u32,
    /// DisplayInHUD.
    pub displayed: bool,
    pub master: bool,
}

impl Listing {
    /// The indices of the listed rows, in row order (82C6D5E8).
    pub fn listed(&self, rows: &[ListRow]) -> Vec<usize> {
        let lingers = |r: &ListRow| self.linger_states & r.state as u32 != 0 && r.linger != 0;
        let hide_open = !self.keep_open && rows.iter().any(|r| r.displayed && lingers(r));
        rows.iter().enumerate()
            .filter(|(_, r)| r.displayed && !r.master
                && !(hide_open && matches!(r.state, State::Armed | State::Active))
                && (self.states & r.state as u32 != 0 || lingers(r)))
            .map(|(i, _)| i)
            .collect()
    }
}

/// One objective's row data.
#[derive(Clone, Debug, PartialEq)]
pub struct Definition {
    pub activation: Activation,
    pub mask: [bool; MASK_BYTES],
    /// EvaluateFailureBeforeCompletionObjectives (82C752A8, research b940): failures are checked before completion.
    pub failure_first: bool,
    /// Row +0x104 (attrib 0xBC7D59ECBB20868D, Objective_Ctor 82C73908): completing this row completes every other row
    /// of the group (82C6E5A8).
    pub completes_group: bool,
}

/// What a condition may read about its objective.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Records {
    /// Volumes entered while active (refilled with the ones the player is in on activation).
    pub entered: VecDeque<u64>,
    /// Volumes entered in the current sequence.
    pub entered_in_sequence: VecDeque<u64>,
    /// Tricks done while active.
    pub tricks: VecDeque<u64>,
    /// Session marker used / set while active; cleared by the next group tick (b894).
    pub used_marker: bool,
    pub set_marker: bool,
    /// Pushes while active (objective +0x4C0, GetNumPushes 82C69508).
    pub pushes: u32,
    /// The last clean air's spin while active, degrees (obj+0x470, GetDegreesOfSpin; b894 §3).
    pub air_spin_degrees: u32,
    /// The last clean air's body flips while active (obj+0x474, GetNumBodyFlips; b894 §3).
    pub air_body_flips: u32,
    /// The last clean line's score while active, 0 from the next line's begin (obj+0x2B8, GetSequencePoints).
    pub sequence_points: i32,
    /// Grind lengths (b894 §1, 82C74528): the last completed grind (obj+0x47C), the clean lines' sum (obj+0x480),
    /// and this line's longest (obj+0x484) and sum (obj+0x488), both 0 from the next line's begin.
    pub last_grind_length: f32,
    pub total_grind_length: f32,
    pub max_grind_in_sequence: f32,
    pub total_grind_in_sequence: f32,
    /// The rails ground while active, each id once (obj+0xB10; DidSpecificGrind 82C65A68).
    pub grinded: VecDeque<u64>,
    /// Under the running line timer: the landed lines' score, and the volumes entered since the first of them began.
    pub line_points: i32,
    pub entered_in_line: VecDeque<u64>,
    /// The running line's tricks in order, for the first Skate's three in a row.
    pub tricks_in_sequence: VecDeque<u64>,
    /// The first Skate's film measures.
    pub film: FilmRecords,
    /// ObjectiveContextual records (obj+0x350, b1100): unique, at most [`CONTEXTUAL_CAPACITY`], kept until a full reset.
    pub contextual: Vec<Contextual>,
}

/// What the first Skate's film goals measure: each grind, spin and air time as a whole number, the last one and the sum
/// (docs/hails-additions/65-other-skate-games.md "Films").
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FilmRecords {
    /// Meters.
    pub grind: Whole,
    /// Degrees.
    pub spin: Whole,
    /// Seconds.
    pub air_time: Whole,
    /// Meters of powerslide.
    pub slide: Whole,
    /// The last landed air's length, height left out (m).
    pub jump: f32,
    /// The last landed air for the lessons: height (m), seconds, seconds with a grab, degrees of spin.
    pub height: f32,
    pub seconds: f32,
    pub grab: f32,
    pub degrees: u32,
    /// How far the right stick went in the last landed air while a trigger was held (0 to 1).
    pub tweak: f32,
    /// Every clean grind's length (m), the newest `GRINDS`.
    pub grinds: [f32; GRINDS],
    pub grinds_done: usize,
}

const GRINDS: usize = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Whole {
    pub last: i32,
    pub total: i32,
}

impl Whole {
    fn add(&mut self, value: f32) {
        self.last = value.round() as i32;
        self.total += self.last.max(0);
    }
}

/// One ObjectiveContextual record {achievement, group, object id, entity type} (writer 82C74CA8, b1100).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Contextual {
    /// eContextualAchievementType: AirOnto 0, AirOff 1, AirOver 2, Grind 3.
    pub achievement: u32,
    /// Context group: 0 peds, 1 vehicles, 2 skaters, 3 world objects, 4 other.
    pub group: u32,
    pub id: u32,
    /// EEntityType (Dumpster 25); u32::MAX for none.
    pub entity: u32,
}

pub const CONTEXTUAL_CAPACITY: usize = 16;
pub const ACHIEVEMENT_AIR_ONTO: u32 = 0;
pub const ACHIEVEMENT_AIR_OFF: u32 = 1;
pub const ACHIEVEMENT_AIR_OVER: u32 = 2;
pub const ACHIEVEMENT_GRIND: u32 = 3;

#[derive(Clone, Debug, PartialEq)]
pub struct Objective {
    pub definition: Definition,
    pub state: State,
    pub records: Records,
    /// Points this objective accumulated (`+0x2BC`; GetAccumulatedPoints).
    pub points: i32,
    /// Group updates left of the last state change's linger (`+0x4FC`).
    pub linger: u32,
}

impl Objective {
    /// 82C73FC8: a new state starts the linger, the same state leaves it.
    fn set_state(&mut self, state: State, linger_updates: u32) {
        if self.state != state {
            self.linger = linger_updates;
        }
        self.state = state;
    }
}

/// What a condition sees besides its objective (the evaluation context block, b841 §1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Context {
    /// Context +8: evaluated for a clean sequence's points.
    pub sequence: bool,
    /// Context +9: the objective completed in this sequence's first pass.
    pub newly_complete: bool,
    /// GetGroupAccumulatedPoints: the sum of every objective's points.
    pub group_points: i32,
    /// GetGroupPointsRequirement (group `+0x4C`).
    pub requirement: i32,
    /// ObjectiveInfo.NumUniqueTrickDone (82C69DE8): the group's committed unique tricks plus its candidate.
    pub unique_tricks: i32,
}

/// The objective's two predicates: completion (tObjectiveDefinition) and PointsValid (default false).
pub trait Conditions {
    fn completion(&mut self, i: usize, objective: &Objective, ctx: Context) -> bool;
    fn points_valid(&mut self, _i: usize, _objective: &Objective, _ctx: Context) -> bool {
        false
    }
    /// The objective's failure rows (FailureObjectivesWithEvents, 82C75490): the first row whose predicate holds.
    fn failure(&mut self, _i: usize, _objective: &Objective, _ctx: Context) -> Option<usize> {
        None
    }
    /// The objective's hint rows (HintObjectives, 82C755B8): the first row whose predicate holds (research b942).
    fn hint(&mut self, _i: usize, _objective: &Objective, _ctx: Context) -> Option<usize> {
        None
    }
}

struct Completion<'a>(&'a mut dyn FnMut(usize, &Objective) -> bool);

impl Conditions for Completion<'_> {
    fn completion(&mut self, i: usize, objective: &Objective, _ctx: Context) -> bool {
        (self.0)(i, objective)
    }
}

/// What the group reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Activated(usize),
    Completed(usize),
    Failed(usize),
    /// A failure row held on an active objective (objectivefailed with its row index, 82C6E4B0); the objective stays
    /// active (research b940).
    FailureCondition { objective: usize, row: usize },
    /// A hint row held on an active objective that did not complete: its presentation plays, nothing else changes
    /// (82C755B8, research b942).
    Hint { objective: usize, row: usize },
    LeftScoringBoundary(usize),
    AllComplete,
}

fn push(list: &mut VecDeque<u64>, value: u64) {
    if list.len() == LIST_MAX {
        list.pop_front();
    }
    list.push_back(value);
}

/// One player's objective group. `inside` follows the trigger messages so an activation can refill `entered`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    pub objectives: Vec<Objective>,
    /// The points requirement (group `+0x4C`: the challenge's owned or killed points).
    pub requirement: i32,
    /// Hint rows run (group `+0x219`; MakeObjectives and CreateObjectiveGroup set it, research b942).
    pub hints: bool,
    /// The tracked unique trick group (group `+0x78`, research b953 / b1056).
    pub unique: UniqueTricks,
    /// ObjectiveFlow (mode, window) of the activate pass (group `+0x60` / `+0x64`).
    pub flow: [u32; 2],
    /// The master (points) objective (group `+0x48`): outside the flow window, activated after the rows.
    pub master: Option<usize>,
    /// WipeoutOver adds the bail's score (group `+0x218`: the challenge's playlist field 0x02B828CCDB4785E4 == 0x1F).
    pub wipeout_points: bool,
    pub listing: Listing,
    line_timer: bool,
    inside: Vec<u64>,
    all_reported: bool,
}

/// A group's unique trick tracking (research b953, b1056): the challenge's TrackUniqueTrickGroup members (`+0x78`),
/// the committed tricks (`+0x80`, at most [`UNIQUE_MAX`]), the candidate of the last clean line (`+0x210`) and this
/// line's tricks (`+0x198`). Plain trick keys, so it serializes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UniqueTricks {
    /// None = the challenge tracks no trick group.
    pub members: Option<std::collections::BTreeSet<u64>>,
    pub committed: Vec<u64>,
    pub candidate: Option<u64>,
    line: Vec<u64>,
}

/// The committed list's cap at the candidate pick (82C6DB50: fewer than 32).
pub const UNIQUE_MAX: usize = 32;

impl UniqueTricks {
    /// NumUniqueTrickDone (82C69DE8).
    pub fn count(&self) -> usize {
        self.committed.len() + self.candidate.is_some() as usize
    }

    /// A clean line (82C6DB50): the candidate becomes the line's first member trick not committed yet.
    fn pick(&mut self) {
        let Some(members) = &self.members else { return };
        self.candidate = None;
        if self.committed.len() < UNIQUE_MAX {
            self.candidate = self.line.iter().copied().find(|t| members.contains(t) && !self.committed.contains(t));
        }
    }

    /// Objectives.AddLastUniqueTrickToList (82C61900; the challenge graph's objectivecomplete): the candidate is
    /// committed and cleared; returns the committed count.
    pub fn add_last(&mut self) -> usize {
        if let Some(t) = self.candidate.take() {
            self.committed.push(t);
        }
        self.committed.len()
    }
}

impl Group {
    pub fn new(definitions: impl IntoIterator<Item = Definition>) -> Self {
        let objectives = definitions.into_iter()
            .map(|definition| Objective { definition, state: State::Inactive, records: Records::default(), points: 0, linger: 0 }).collect();
        Self { objectives, requirement: 0, hints: true, unique: UniqueTricks::default(), flow: [0, 1], master: None, wipeout_points: false, listing: Listing::default(), line_timer: false, inside: Vec::new(), all_reported: false }
    }

    /// GetGroupAccumulatedPoints (82C65188).
    pub fn accumulated(&self) -> i32 {
        self.objectives.iter().map(|o| o.points).sum()
    }

    fn context(&self, sequence: bool, newly_complete: bool) -> Context {
        Context { sequence, newly_complete, group_points: self.accumulated(), requirement: self.requirement, unique_tricks: self.unique.count() as i32 }
    }

    /// Flow.ActivateObjective: inactive -> active, or armed when the row waits for something to activate it.
    pub fn activate(&mut self, i: usize, out: &mut Vec<Event>) {
        let Some(o) = self.objectives.get_mut(i) else { return };
        if o.state != State::Inactive {
            return;
        }
        match o.definition.activation {
            Activation::Immediate => self.make_active(i, out),
            Activation::Volume { volume, .. } if self.inside.contains(&volume) => self.make_active(i, out),
            _ => o.set_state(State::Armed, self.listing.linger_updates),
        }
    }

    /// ActivateChallengeStartObjectives (82C61158, b934): the row goes straight to active, whatever its state.
    pub fn start_active(&mut self, i: usize) {
        if i < self.objectives.len() {
            self.make_active(i, &mut Vec::new());
        }
    }

    /// Activates every objective (the start of a run).
    pub fn activate_all(&mut self, out: &mut Vec<Event>) {
        for i in 0..self.objectives.len() {
            self.activate(i, out);
        }
    }

    /// The group's activate pass (82C6D168, b934) in flow `mode` with window `count` (min 1). Mode 0: every row.
    /// Mode 1: the first `count` rows the activation accepts (a complete or failed one does not use up the window);
    /// every later armed or active row goes back to inactive. Mode 2: the first `count` rows in list order are tried
    /// (each uses up the window), the rest stay as they are.
    pub fn activate_flow(&mut self, mode: u32, count: u32, out: &mut Vec<Event>) {
        let window = count.max(1) as usize;
        let master = self.master;
        match mode {
            1 => {
                let mut taken = 0;
                for i in (0..self.objectives.len()).filter(|&i| Some(i) != master) {
                    if taken < window {
                        if !matches!(self.objectives[i].state, State::Complete | State::Failed) {
                            self.activate(i, out);
                            taken += 1;
                        }
                    } else {
                        self.deactivate(i);
                    }
                }
            }
            2 => {
                for i in (0..self.objectives.len()).filter(|&i| Some(i) != master).take(window) {
                    self.activate(i, out);
                }
            }
            _ => self.activate_all(out),
        }
        if let Some(m) = master {
            self.activate(m, out);
        }
    }

    fn make_active(&mut self, i: usize, out: &mut Vec<Event>) {
        let inside = self.inside.clone();
        let o = &mut self.objectives[i];
        o.set_state(State::Active, self.listing.linger_updates);
        o.records.entered.clear();
        for v in inside {
            push(&mut o.records.entered, v);
        }
        out.push(Event::Activated(i));
    }

    /// Flow.DeactivateObjective: armed or active -> inactive.
    pub fn deactivate(&mut self, i: usize) {
        if let Some(o) = self.objectives.get_mut(i).filter(|o| matches!(o.state, State::Armed | State::Active)) {
            o.set_state(State::Inactive, self.listing.linger_updates);
        }
    }

    /// The countdown each group update ends with (82C75D30), `updates` of them.
    pub fn advance_linger(&mut self, updates: u32) {
        for o in &mut self.objectives {
            o.linger = o.linger.saturating_sub(updates);
        }
    }

    /// ResetObjective (82C6F4D0 -> 82C73EB8; research b936): every record cleared. With `reactivate` (the binding's
    /// 4th argument; Flow.ResetObjective 82C63200 passes it) an active or finished objective goes back to waiting for
    /// its activation (82C75740); without it (the tutorial graph's objectivefailed) the state is kept.
    pub fn reset(&mut self, i: usize, reactivate: bool) {
        let Some(o) = self.objectives.get_mut(i) else { return };
        o.records = Records::default();
        o.points = 0;
        if reactivate && o.state != State::Inactive {
            let state = if o.definition.activation == Activation::Immediate { State::Active } else { State::Armed };
            o.set_state(state, self.listing.linger_updates);
        }
        self.all_reported = false;
    }

    /// Reset.ResetAllObjectives: full reset of every objective, then all inactive. A tracking group's committed unique
    /// tricks are emptied; the candidate stays (82C6F430, b953).
    pub fn reset_all(&mut self) {
        if self.unique.members.is_some() {
            self.unique.committed.clear();
        }
        for o in &mut self.objectives {
            o.records = Records::default();
            o.set_state(State::Inactive, self.listing.linger_updates);
            o.points = 0;
        }
        self.all_reported = false;
    }

    /// A completed grind's length into every active objective (82C74528), before the GrindCompleted evaluation.
    pub fn record_grind(&mut self, length: f32, rail: Option<[u64; 2]>) {
        for o in self.objectives.iter_mut().filter(|o| o.state == State::Active) {
            let r = &mut o.records;
            for id in rail.into_iter().flatten() {
                if !r.grinded.contains(&id) {
                    push(&mut r.grinded, id);
                }
            }
            r.last_grind_length = length;
            r.film.grind.add(length);
            r.film.grinds[r.film.grinds_done % GRINDS] = length;
            r.film.grinds_done += 1;
            r.total_grind_in_sequence += length;
            r.max_grind_in_sequence = r.max_grind_in_sequence.max(length);
        }
    }

    pub fn record_tweak(&mut self, stick: f32) {
        for o in self.objectives.iter_mut().filter(|o| o.state == State::Active) {
            o.records.film.tweak = stick;
        }
    }

    pub fn record_powerslide(&mut self, length: f32) {
        for o in self.objectives.iter_mut().filter(|o| o.state == State::Active) {
            o.records.film.slide.add(length);
        }
    }

    /// A landed air into every active objective's film measures.
    pub fn record_landed_air(&mut self, air: &super::contest_run::CompletedAir) {
        for o in self.objectives.iter_mut().filter(|o| o.state == State::Active) {
            let film = &mut o.records.film;
            film.spin.add((air.spin_half_turns.unsigned_abs() * 180) as f32);
            film.air_time.add(air.ticks as f32 / 60.0);
            film.jump = air.horizontal_distance;
            (film.height, film.seconds, film.grab) = (air.height, air.time(), air.grab_time);
            film.degrees = air.spin_half_turns.unsigned_abs() * 180;
        }
    }

    /// An air's or grind's contextual records into every active objective (82C74C40 -> 82C74CA8): a record is added
    /// once, and only while the list has room (16, a full list drops new ones).
    pub fn record_contextual(&mut self, records: &[Contextual]) {
        for o in self.objectives.iter_mut().filter(|o| o.state == State::Active) {
            for r in records {
                if o.records.contextual.len() < CONTEXTUAL_CAPACITY && !o.records.contextual.contains(r) {
                    o.records.contextual.push(*r);
                }
            }
        }
    }

    /// Reset.FailAllObjectives.
    pub fn fail_all(&mut self, out: &mut Vec<Event>) {
        for (i, o) in self.objectives.iter_mut().enumerate() {
            if o.state != State::Inactive && o.state != State::Failed {
                o.state = State::Failed;
                out.push(Event::Failed(i));
            }
        }
    }

    pub fn status(&self, i: usize) -> Option<State> {
        self.objectives.get(i).map(|o| o.state)
    }

    /// One message: records first, then the evaluation pass for the message's mask byte (and the second pass when
    /// it completed something), then the activation-mode resets. `condition` is the objective's predicate.
    pub fn handle(&mut self, message: Message, condition: &mut dyn FnMut(usize, &Objective) -> bool) -> Vec<Event> {
        self.handle_with(message, &mut Completion(condition))
    }

    /// `handle` with both predicates. A clean SequenceComplete runs (82C6DB50, b841 §1): the first pass; PointsValid
    /// for every active objective and every one that just completed, adding the sequence score on true; the second
    /// pass when something completed; then the per-sequence reset.
    pub fn handle_with(&mut self, message: Message, conditions: &mut dyn Conditions) -> Vec<Event> {
        let mut out = Vec::new();
        match message {
            Message::TriggerEnter { volume } => {
                if !self.inside.contains(&volume) {
                    self.inside.push(volume);
                }
                for o in self.objectives.iter_mut().filter(|o| o.state == State::Active) {
                    push(&mut o.records.entered, volume);
                    push(&mut o.records.entered_in_sequence, volume);
                    push(&mut o.records.entered_in_line, volume);
                }
                let armed: Vec<usize> = (0..self.objectives.len())
                    .filter(|&i| self.objectives[i].state == State::Armed
                        && matches!(self.objectives[i].definition.activation, Activation::Volume { volume: v, .. } if v == volume))
                    .collect();
                for i in armed {
                    self.make_active(i, &mut out);
                }
            }
            Message::TriggerExit { volume } => {
                self.inside.retain(|&v| v != volume);
                for (i, o) in self.objectives.iter_mut().enumerate() {
                    if let (State::Active, Activation::Volume { volume: v, fail_on_exit }) = (o.state, o.definition.activation) {
                        if v == volume {
                            if fail_on_exit {
                                o.set_state(State::Failed, self.listing.linger_updates);
                                out.push(Event::LeftScoringBoundary(i));
                                out.push(Event::Failed(i));
                            } else {
                                o.records = Records::default();
                                o.set_state(State::Armed, self.listing.linger_updates);
                            }
                        }
                    }
                }
            }
            Message::MarkerUsed | Message::MarkerSet => {
                for o in self.objectives.iter_mut().filter(|o| o.state == State::Active) {
                    if message == Message::MarkerUsed { o.records.used_marker = true } else { o.records.set_marker = true }
                }
            }
            Message::SkaterPushed => {
                for o in self.objectives.iter_mut().filter(|o| o.state == State::Active) {
                    o.records.pushes = o.records.pushes.saturating_add(1);
                }
            }
            Message::TrickDone { key } => {
                self.unique.line.push(key);
                for o in self.objectives.iter_mut().filter(|o| o.state == State::Active) {
                    push(&mut o.records.tricks, key);
                    push(&mut o.records.tricks_in_sequence, key);
                }
            }
            Message::SequenceBegin => {
                for o in &mut self.objectives {
                    o.records.entered_in_sequence.clear();
                    if o.records.line_points == 0 {
                        o.records.entered_in_line.clear();
                    }
                    o.records.tricks_in_sequence.clear();
                    o.records.sequence_points = 0;
                    o.records.max_grind_in_sequence = 0.0;
                    o.records.total_grind_in_sequence = 0.0;
                }
                self.activate_mode(Activation::Sequence, &mut out);
            }
            Message::LineTimer { on } => {
                self.line_timer = on;
                if !on {
                    for o in &mut self.objectives {
                        o.records.line_points = 0;
                        o.records.entered_in_line.clear();
                    }
                }
            }
            Message::Wipeout => self.activate_mode(Activation::Wipeout, &mut out),
            // 82C6DB50: a clean line's score is copied to every active objective before its evaluation.
            Message::SequenceComplete { score, clean: true } => {
                for o in self.objectives.iter_mut().filter(|o| o.state == State::Active) {
                    o.records.sequence_points = score;
                    if self.line_timer {
                        o.records.line_points = o.records.line_points.saturating_add(score);
                    }
                    o.records.total_grind_length += o.records.total_grind_in_sequence;
                }
                self.unique.pick();
            }
            _ => {}
        }
        // 82C6D890: a Hall of Meat group adds the bail's score through PointsValid, then evaluates.
        if let Message::WipeoutOver { score } = message {
            if self.wipeout_points {
                self.award(score, false, &[], conditions);
            }
        }
        // 82C71ED8: every live group scores the step's points (no evaluation).
        if let Message::PointsAwarded { score } = message {
            self.award(score, false, &[], conditions);
        }
        if let Some(byte) = message.mask_byte() {
            let completed = self.evaluate(byte, conditions, &mut out);
            if let Message::SequenceComplete { score, clean: true } = message {
                self.award(score, true, &completed, conditions);
            }
            if !completed.is_empty() {
                self.evaluate(SECOND_PASS, conditions, &mut out);
            }
        }
        match message {
            Message::SequenceComplete { .. } => {
                self.mode_reset(Activation::Sequence);
                self.unique.line.clear();
            }
            Message::WipeoutOver { .. } => self.mode_reset(Activation::Wipeout),
            // The group tick clears the session marker flags after its evaluation pass (82C73FB8, research b894):
            // "just used / set the marker" holds until the end of the next tick.
            Message::Tick { .. } => {
                for o in &mut self.objectives {
                    o.records.used_marker = false;
                    o.records.set_marker = false;
                }
                if message == (Message::Tick { gated: false }) {
                    self.advance_linger(1);
                }
            }
            _ => {}
        }
        if !self.all_reported && !self.objectives.is_empty() && self.objectives.iter().all(|o| o.state == State::Complete) {
            self.all_reported = true;
            out.push(Event::AllComplete);
        }
        // PostMsg_AllObjectiveComplete (82C6F7D8): when a row completed, the activate pass runs again (82C6F8AC), so a
        // flow window moves on; a failure alone does not.
        if out.iter().any(|e| matches!(e, Event::Completed(_))) {
            let [mode, count] = self.flow;
            self.activate_flow(mode, count, &mut out);
        }
        out
    }

    fn activate_mode(&mut self, mode: Activation, out: &mut Vec<Event>) {
        let armed: Vec<usize> = (0..self.objectives.len())
            .filter(|&i| self.objectives[i].state == State::Armed && self.objectives[i].definition.activation == mode)
            .collect();
        for i in armed {
            self.make_active(i, out);
        }
    }

    /// The per-sequence / per-wipeout reset (82C6DB50): an unfinished objective of that mode clears its tricks and
    /// waits for the next begin; its marker flags stay (only the full reset clears them).
    fn mode_reset(&mut self, mode: Activation) {
        for o in self.objectives.iter_mut().filter(|o| o.definition.activation == mode && o.state == State::Active) {
            o.records.tricks.clear();
            o.set_state(State::Armed, self.listing.linger_updates);
        }
    }

    /// One evaluation pass; returns the objectives it completed.
    fn evaluate(&mut self, byte: usize, conditions: &mut dyn Conditions, out: &mut Vec<Event>) -> Vec<usize> {
        let mut completed = Vec::new();
        for i in 0..self.objectives.len() {
            let ctx = self.context(false, false);
            let o = &self.objectives[i];
            if o.state != State::Active || !o.definition.mask[byte] {
                continue;
            }
            // 82C752A8: completion first unless the row asks for failures first; hints, then failures, run only when
            // the objective did not complete; a fired failure ends the pass for this objective (research b940, b942).
            if o.definition.failure_first {
                self.hint(i, ctx, conditions, out);
                if let Some(row) = conditions.failure(i, &self.objectives[i], ctx) {
                    out.push(Event::FailureCondition { objective: i, row });
                    continue;
                }
            }
            let o = &self.objectives[i];
            if conditions.completion(i, o, ctx) {
                // 82C6E5A8..604: a row with +0x104 first forces every other row not yet complete to complete.
                if o.definition.completes_group {
                    for j in (0..self.objectives.len()).filter(|&j| j != i) {
                        if self.objectives[j].state != State::Complete {
                            self.objectives[j].set_state(State::Complete, self.listing.linger_updates);
                            out.push(Event::Completed(j));
                            completed.push(j);
                        }
                    }
                }
                self.objectives[i].set_state(State::Complete, self.listing.linger_updates);
                out.push(Event::Completed(i));
                completed.push(i);
            } else if !o.definition.failure_first {
                self.hint(i, ctx, conditions, out);
                if let Some(row) = conditions.failure(i, &self.objectives[i], ctx) {
                    out.push(Event::FailureCondition { objective: i, row });
                }
            }
        }
        completed
    }

    fn hint(&self, i: usize, ctx: Context, conditions: &mut dyn Conditions, out: &mut Vec<Event>) {
        if self.hints {
            if let Some(row) = conditions.hint(i, &self.objectives[i], ctx) {
                out.push(Event::Hint { objective: i, row });
            }
        }
    }

    /// The points step of a clean sequence (82C6F2B8 / 82C75690): objective points += the sequence score when its
    /// PointsValid holds.
    /// `sequence` = AddSequencePoints' third argument: 1 from SequenceComplete, 0 from WipeoutOver / PointsAwarded.
    fn award(&mut self, score: i32, sequence: bool, completed: &[usize], conditions: &mut dyn Conditions) {
        for i in 0..self.objectives.len() {
            let newly = completed.contains(&i);
            if self.objectives[i].state != State::Active && !newly {
                continue;
            }
            let ctx = self.context(sequence, newly);
            if conditions.points_valid(i, &self.objectives[i], ctx) {
                self.objectives[i].points += score;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(activation: Activation, bytes: &[usize]) -> Definition {
        let mut mask = [false; MASK_BYTES];
        for &b in bytes {
            mask[b] = true;
        }
        Definition { activation, mask, failure_first: false, completes_group: false }
    }

    fn list_row(state: State, linger: u32) -> ListRow {
        ListRow { state, linger, displayed: true, master: false }
    }

    #[test]
    fn a_list_shows_its_states_and_what_lingers() {
        use State::*;
        let rows = [list_row(Inactive, 0), list_row(Armed, 5), list_row(Active, 0), list_row(Complete, 5), list_row(Complete, 0), list_row(Failed, 0)];
        assert_eq!(Listing::default().listed(&rows), [0, 1, 2, 3, 4, 5]);
        let drops_done = Listing { states: 0x16, linger_states: 0x1E, ..Default::default() };
        assert_eq!(drops_done.listed(&rows), [1, 2, 3, 5], "Hall of Meat: a finished goal stays only while it lingers");
        let mut left_out = rows;
        left_out[2].displayed = false;
        left_out[3].master = true;
        assert_eq!(drops_done.listed(&left_out), [1, 5]);
    }

    #[test]
    fn a_lingering_goal_hides_the_open_ones_unless_they_are_kept() {
        use State::*;
        let lesson = Listing { states: 0x6, linger_states: 0xE, keep_open: false, ..Default::default() };
        let rows = |linger| [list_row(Armed, 0), list_row(Active, 0), list_row(Complete, linger)];
        assert_eq!(lesson.listed(&rows(1)), [2]);
        assert_eq!(lesson.listed(&rows(0)), [0, 1]);
        assert_eq!(Listing { keep_open: true, ..lesson }.listed(&rows(1)), [0, 1, 2]);
        assert_eq!(lesson.listed(&[list_row(Active, 60), list_row(Armed, 0)]), Vec::<usize>::new(), "a goal that just opened hides itself too");
        let mut hidden = rows(1);
        hidden[2].displayed = false;
        assert_eq!(lesson.listed(&hidden), [0, 1], "a row off the HUD does not linger");
        let mut master = rows(1);
        master[2].master = true;
        assert_eq!(lesson.listed(&master), Vec::<usize>::new(), "the first pass counts the master row");
    }

    #[test]
    fn a_state_change_lingers_for_60_group_updates() {
        let mut g = Group::new([def(Activation::Immediate, &[12]), def(Activation::Immediate, &[])]);
        assert_eq!(g.objectives[0].linger, 0);
        g.activate_all(&mut Vec::new());
        g.advance_linger(60);
        assert_eq!((g.objectives[0].linger, g.objectives[1].linger), (0, 0));
        g.handle(Message::Tick { gated: false }, &mut |_, _| true);
        assert_eq!((g.objectives[0].state, g.objectives[0].linger), (State::Complete, 59), "the update it completes in counts");
        assert_eq!(g.objectives[1].linger, 0);
        g.handle(Message::Tick { gated: true }, &mut |_, _| false);
        assert_eq!(g.objectives[0].linger, 59, "one countdown per update");
        for _ in 0..59 {
            g.handle(Message::Tick { gated: false }, &mut |_, _| false);
        }
        assert_eq!(g.objectives[0].linger, 0);
        g.start_active(1);
        assert_eq!(g.objectives[1].linger, 0, "the same state again does not linger");
        g.listing.linger_updates = 10;
        g.reset_all();
        assert_eq!(g.objectives[0].linger, 10);
    }

    /// 82C6D168 (b934): mode 1 keeps a window of rows the activation accepts (finished rows do not use it up) and
    /// turns later ones off; mode 2 tries the first `count` rows and leaves the rest alone.
    #[test]
    fn the_flow_pass_windows_modes_1_and_2() {
        let rows = || (0..4).map(|_| def(Activation::Immediate, &[12]));
        let mut g = Group::new(rows());
        g.objectives[0].state = State::Complete;
        g.objectives[3].state = State::Active;
        g.activate_flow(1, 2, &mut Vec::new());
        let states: Vec<State> = g.objectives.iter().map(|o| o.state).collect();
        assert_eq!(states, [State::Complete, State::Active, State::Active, State::Inactive]);
        let mut g = Group::new(rows());
        g.objectives[0].state = State::Complete;
        g.objectives[3].state = State::Active;
        g.activate_flow(2, 2, &mut Vec::new());
        let states: Vec<State> = g.objectives.iter().map(|o| o.state).collect();
        assert_eq!(states, [State::Complete, State::Active, State::Inactive, State::Active]);
        let mut g = Group::new(rows());
        g.activate_flow(1, 0, &mut Vec::new());
        assert_eq!(g.objectives.iter().filter(|o| o.state == State::Active).count(), 1, "count 0 = a window of 1");
    }

    /// 82C6D168: the master (points) objective takes no window slot and is activated after the rows.
    #[test]
    fn the_master_objective_sits_outside_the_window() {
        let mut g = Group::new((0..3).map(|_| def(Activation::Immediate, &[12])));
        g.master = Some(2);
        g.activate_flow(1, 1, &mut Vec::new());
        let states: Vec<State> = g.objectives.iter().map(|o| o.state).collect();
        assert_eq!(states, [State::Active, State::Inactive, State::Active]);
        let mut out = Vec::new();
        let mut g2 = Group::new((0..3).map(|_| def(Activation::Immediate, &[12])));
        g2.master = Some(2);
        g2.activate_flow(2, 1, &mut out);
        assert_eq!(out, [Event::Activated(0), Event::Activated(2)], "the master last");
    }

    /// 82C6F7D8: a completion runs the activate pass again, so a window of 1 moves to the next row.
    #[test]
    fn a_completion_moves_the_flow_window_on() {
        let mut g = Group::new((0..3).map(|_| def(Activation::Immediate, &[12])));
        g.flow = [1, 1];
        g.activate_flow(1, 1, &mut Vec::new());
        let mut first = |i: usize, _: &Objective| i == 0;
        let out = g.handle(Message::Tick { gated: false }, &mut first);
        assert_eq!(out, [Event::Completed(0), Event::Activated(1)]);
        let states: Vec<State> = g.objectives.iter().map(|o| o.state).collect();
        assert_eq!(states, [State::Complete, State::Active, State::Inactive]);
    }

    /// Own the spot as retail's rows build it (b840 / b841): a spot objective (mode 5, byte 1, completion = spot
    /// entered this sequence, PointsValid = IsSequenceNewlyCompletePoints) and the points objective (bytes 1 and 4,
    /// completion = group points >= requirement, PointsValid false).
    struct Ots;
    impl Conditions for Ots {
        fn completion(&mut self, i: usize, o: &Objective, ctx: Context) -> bool {
            if i == 0 { o.records.entered_in_sequence.contains(&5) } else { ctx.group_points >= ctx.requirement }
        }
        fn points_valid(&mut self, i: usize, _o: &Objective, ctx: Context) -> bool {
            i == 0 && ctx.sequence && ctx.newly_complete
        }
    }

    #[test]
    fn own_the_spot_scores_the_line_that_lands_in_the_spot() {
        let mut g = Group::new([def(Activation::Sequence, &[1]), def(Activation::Immediate, &[1, SECOND_PASS])]);
        g.requirement = 1000;
        g.activate_all(&mut Vec::new());
        g.handle_with(Message::SequenceBegin, &mut Ots);
        assert!(g.handle_with(Message::SequenceComplete { score: 2000, clean: true }, &mut Ots).is_empty(), "spot not entered");
        assert_eq!(g.accumulated(), 0);
        g.handle_with(Message::SequenceBegin, &mut Ots);
        g.handle_with(Message::TriggerEnter { volume: 5 }, &mut Ots);
        assert!(g.handle_with(Message::SequenceComplete { score: 800, clean: false }, &mut Ots).is_empty(), "a bail scores nothing");
        g.handle_with(Message::SequenceBegin, &mut Ots);
        g.handle_with(Message::TriggerEnter { volume: 5 }, &mut Ots);
        let out = g.handle_with(Message::SequenceComplete { score: 1200, clean: true }, &mut Ots);
        assert_eq!(out, [Event::Completed(0), Event::Completed(1), Event::AllComplete]);
        assert_eq!((g.objectives[0].points, g.accumulated()), (1200, 1200));
    }

    /// A Hall of Meat row: completion = its points >= the requirement, PointsValid true.
    struct Hom;
    impl Conditions for Hom {
        fn completion(&mut self, _i: usize, o: &Objective, ctx: Context) -> bool {
            o.points >= ctx.requirement
        }
        fn points_valid(&mut self, _i: usize, _o: &Objective, ctx: Context) -> bool {
            assert!(!ctx.sequence, "82C6D890 passes 0: not a sequence");
            true
        }
    }

    /// 82C6D890: WipeoutOver adds the bail's score through PointsValid before the evaluation, only in a group whose
    /// `+0x218` is set; a bail line never scores through SequenceComplete (Wipedout).
    #[test]
    fn a_hall_of_meat_group_banks_each_bail_score_at_wipeout_over() {
        let mut g = Group::new([def(Activation::Immediate, &[0])]);
        g.requirement = 1000;
        g.activate_all(&mut Vec::new());
        assert!(g.handle_with(Message::WipeoutOver { score: 600 }, &mut Hom).is_empty(), "no flag: no points");
        assert_eq!(g.accumulated(), 0);
        g.wipeout_points = true;
        assert!(g.handle_with(Message::WipeoutOver { score: 600 }, &mut Hom).is_empty());
        assert!(g.handle_with(Message::SequenceComplete { score: 5000, clean: false }, &mut Hom).is_empty());
        let out = g.handle_with(Message::WipeoutOver { score: 600 }, &mut Hom);
        assert_eq!(out, [Event::Completed(0), Event::AllComplete], "scored before the evaluation");
        assert_eq!(g.accumulated(), 1200);
    }

    /// 82C71ED8: a step's awarded points reach every live group through PointsValid without an evaluation; the next
    /// evaluation (here the tick) completes the row.
    #[test]
    fn points_awarded_scores_without_evaluating() {
        let mut g = Group::new([def(Activation::Immediate, &[12])]);
        g.requirement = 500;
        g.activate_all(&mut Vec::new());
        assert!(g.handle_with(Message::PointsAwarded { score: 300 }, &mut Hom).is_empty());
        assert!(g.handle_with(Message::PointsAwarded { score: 300 }, &mut Hom).is_empty(), "no evaluation");
        assert_eq!(g.accumulated(), 600);
        let out = g.handle_with(Message::Tick { gated: false }, &mut Hom);
        assert_eq!(out, [Event::Completed(0), Event::AllComplete]);
    }

    /// 82C6E5A8: a completing row with +0x104 forces the group's other rows (any state but complete) to complete
    /// first; they count as completed in this evaluation.
    #[test]
    fn a_completes_group_row_completes_the_rest_of_its_group() {
        let mut rows = vec![def(Activation::Immediate, &[12]), def(Activation::Immediate, &[12]), def(Activation::Sequence, &[12])];
        rows[1].completes_group = true;
        let mut g = Group::new(rows);
        g.activate_all(&mut Vec::new());
        let mut second = |i: usize, _: &Objective| i == 1;
        let out = g.handle(Message::Tick { gated: false }, &mut second);
        assert_eq!(out, [Event::Completed(0), Event::Completed(2), Event::Completed(1), Event::AllComplete]);
        assert!(g.objectives.iter().all(|o| o.state == State::Complete));
    }

    /// Completion, failure and hint answers per call, for the order tests.
    #[derive(Default)]
    struct Fails {
        complete: bool,
        fail: Option<usize>,
        failure_checks: usize,
        hint: Option<usize>,
    }

    impl Conditions for Fails {
        fn completion(&mut self, _i: usize, _o: &Objective, _ctx: Context) -> bool {
            self.complete
        }
        fn failure(&mut self, _i: usize, _o: &Objective, _ctx: Context) -> Option<usize> {
            self.failure_checks += 1;
            self.fail
        }
        fn hint(&mut self, _i: usize, _o: &Objective, _ctx: Context) -> Option<usize> {
            self.hint
        }
    }

    #[test]
    fn hint_rows_play_before_failures_and_only_while_not_complete() {
        let mut g = Group::new([def(Activation::Immediate, &[2])]);
        g.activate_all(&mut Vec::new());
        let enter = Message::TriggerEnter { volume: 1 };
        let mut c = Fails { hint: Some(2), fail: Some(0), ..Fails::default() };
        assert_eq!(g.handle_with(enter.clone(), &mut c), [Event::Hint { objective: 0, row: 2 }, Event::FailureCondition { objective: 0, row: 0 }]);
        assert_eq!(g.status(0), Some(State::Active), "a hint changes no state");
        g.hints = false;
        let mut c = Fails { hint: Some(2), ..Fails::default() };
        assert!(g.handle_with(enter.clone(), &mut c).is_empty(), "group +0x219 off: no hints");
        g.hints = true;
        let mut c = Fails { complete: true, hint: Some(1), ..Fails::default() };
        assert_eq!(g.handle_with(enter, &mut c), [Event::Completed(0), Event::AllComplete], "no hint on the completing pass");
    }

    #[test]
    fn failure_rows_fire_on_active_objectives_in_retail_order() {
        let mut g = Group::new([def(Activation::Immediate, &[2])]);
        g.activate_all(&mut Vec::new());
        let enter = Message::TriggerEnter { volume: 1 };
        let mut c = Fails { complete: false, fail: Some(1), ..Fails::default() };
        assert_eq!(g.handle_with(enter.clone(), &mut c), [Event::FailureCondition { objective: 0, row: 1 }]);
        assert_eq!(g.status(0), Some(State::Active), "a failure row keeps the objective active");
        let mut c = Fails { complete: true, fail: Some(0), ..Fails::default() };
        assert_eq!(g.handle_with(Message::TriggerEnter { volume: 2 }, &mut c), [Event::Completed(0), Event::AllComplete]);
        assert_eq!(c.failure_checks, 0, "completion first: a completed objective is not checked for failures");

        let mut first = def(Activation::Immediate, &[2]);
        first.failure_first = true;
        let mut g = Group::new([first]);
        g.activate_all(&mut Vec::new());
        let mut c = Fails { complete: true, fail: Some(0), ..Fails::default() };
        assert_eq!(g.handle_with(enter, &mut c), [Event::FailureCondition { objective: 0, row: 0 }]);
        assert_eq!(g.status(0), Some(State::Active), "failure first: a fired failure skips completion");
    }

    #[test]
    fn a_trigger_objective_completes_on_entering_its_volume() {
        let mut g = Group::new([def(Activation::Immediate, &[2])]);
        let mut out = Vec::new();
        g.activate_all(&mut out);
        assert_eq!(out, [Event::Activated(0)]);
        let mut cond = |_: usize, o: &Objective| o.records.entered.contains(&7);
        assert!(g.handle(Message::TriggerEnter { volume: 3 }, &mut cond).is_empty());
        assert_eq!(g.handle(Message::TriggerEnter { volume: 7 }, &mut cond), [Event::Completed(0), Event::AllComplete]);
        assert!(g.handle(Message::TriggerEnter { volume: 7 }, &mut cond).is_empty(), "reported once");
    }

    #[test]
    fn a_per_sequence_objective_sees_only_this_lines_tricks() {
        let mut g = Group::new([def(Activation::Sequence, &[1])]);
        let mut out = Vec::new();
        g.activate_all(&mut out);
        assert_eq!(g.status(0), Some(State::Armed));
        let mut two = |_: usize, o: &Objective| o.records.tricks.len() >= 2;
        g.handle(Message::TrickDone { key: 1 }, &mut two);
        assert!(g.objectives[0].records.tricks.is_empty(), "not active outside a line");
        g.handle(Message::SequenceBegin, &mut two);
        g.handle(Message::TrickDone { key: 1 }, &mut two);
        assert!(g.handle(Message::SequenceComplete { score: 0, clean: true },&mut two).is_empty());
        assert_eq!(g.status(0), Some(State::Armed));
        assert!(g.objectives[0].records.tricks.is_empty(), "reset at the line's end");
        g.handle(Message::SequenceBegin, &mut two);
        g.handle(Message::TrickDone { key: 1 }, &mut two);
        g.handle(Message::TrickDone { key: 2 }, &mut two);
        assert_eq!(g.handle(Message::SequenceComplete { score: 0, clean: true },&mut two), [Event::Completed(0), Event::AllComplete]);
    }

    #[test]
    fn records_keep_the_newest_32_and_marker_flags_last_until_the_next_tick() {
        let mut g = Group::new([def(Activation::Sequence, &[])]);
        let mut out = Vec::new();
        g.activate_all(&mut out);
        let mut never = |_: usize, _: &Objective| false;
        g.handle(Message::SequenceBegin, &mut never);
        for k in 0..40 {
            g.handle(Message::TrickDone { key: k }, &mut never);
        }
        assert_eq!((g.objectives[0].records.tricks.len(), g.objectives[0].records.tricks[0]), (32, 8));
        g.handle(Message::MarkerUsed, &mut never);
        g.handle(Message::SequenceComplete { score: 0, clean: true },&mut never);
        assert!(g.objectives[0].records.used_marker, "a sequence end keeps it");
        g.handle(Message::Tick { gated: false }, &mut never);
        assert!(!g.objectives[0].records.used_marker, "the tick clears it after its evaluation pass");
    }

    #[test]
    fn a_volume_activation_refills_entered_and_leaving_fails_or_rearms() {
        let mut g = Group::new([
            def(Activation::Volume { volume: 5, fail_on_exit: true }, &[]),
            def(Activation::Volume { volume: 5, fail_on_exit: false }, &[]),
        ]);
        let mut out = Vec::new();
        let mut never = |_: usize, _: &Objective| false;
        g.handle(Message::TriggerEnter { volume: 9 }, &mut never);
        g.activate_all(&mut out);
        assert_eq!(g.status(0), Some(State::Armed));
        assert_eq!(g.handle(Message::TriggerEnter { volume: 5 }, &mut never), [Event::Activated(0), Event::Activated(1)]);
        assert_eq!(g.objectives[0].records.entered, [9, 5], "already inside 9, then 5");
        assert_eq!(g.handle(Message::TriggerExit { volume: 5 }, &mut never), [Event::LeftScoringBoundary(0), Event::Failed(0)]);
        assert_eq!((g.status(0), g.status(1)), (Some(State::Failed), Some(State::Armed)));
    }

    #[test]
    fn the_second_pass_runs_only_after_a_completion() {
        let mut g = Group::new([def(Activation::Immediate, &[9]), def(Activation::Immediate, &[SECOND_PASS])]);
        let mut out = Vec::new();
        g.activate_all(&mut out);
        let mut cond = |_: usize, _: &Objective| true;
        assert!(g.handle(Message::GrindCompleted, &mut cond).is_empty(), "byte 10 is not in either mask");
        assert_eq!(g.handle(Message::AirCompleted, &mut cond), [Event::Completed(0), Event::Completed(1), Event::AllComplete]);
    }

    #[test]
    fn a_lesson_reads_the_last_air_and_counts_every_grind() {
        let mut g = Group::new([def(Activation::Immediate, &[])]);
        g.activate_all(&mut Vec::new());
        for length in [0.05, 0.4, 2.0] {
            g.record_grind(length, None);
        }
        let air = |height, turns| crate::challenges::contest_run::CompletedAir {
            ticks: 60, height, grab_time: 0.2, spin_half_turns: turns, ..Default::default()
        };
        g.record_landed_air(&air(2.0, 0));
        g.record_landed_air(&air(0.7, -1));
        g.record_tweak(0.9);
        let film = g.objectives[0].records.film;
        assert_eq!((film.height, film.grab, film.degrees, film.tweak), (0.7, 0.2, 180, 0.9), "the newest air");
        assert!((film.seconds - 1.0).abs() < 1e-5);
        assert_eq!(film.grinds.iter().filter(|g| **g > 0.1).count(), 2);
    }

    /// b894 §1: a grind sets last, adds to the line's sum and max; a clean line moves its sum into the total, a dirty
    /// one drops it; the next line's begin clears the line's values.
    #[test]
    fn grind_lengths_fill_last_line_and_clean_total() {
        let mut g = Group::new([def(Activation::Immediate, &[])]);
        g.activate_all(&mut Vec::new());
        let mut never = |_: usize, _: &Objective| false;
        let r = |g: &Group| { let r = &g.objectives[0].records; (r.last_grind_length, r.max_grind_in_sequence, r.total_grind_in_sequence, r.total_grind_length) };
        g.record_grind(4.0, Some([7, 8]));
        g.record_grind(9.0, None);
        g.record_grind(2.0, Some([8, 11]));
        assert_eq!(r(&g), (2.0, 9.0, 15.0, 0.0));
        assert_eq!(g.objectives[0].records.grinded, [7, 8, 11], "each rail id once");
        g.handle(Message::SequenceComplete { score: 10, clean: true }, &mut never);
        g.handle(Message::SequenceBegin, &mut never);
        assert_eq!(r(&g), (2.0, 0.0, 0.0, 15.0));
        g.record_grind(6.0, None);
        g.handle(Message::SequenceComplete { score: 10, clean: false }, &mut never);
        g.handle(Message::SequenceBegin, &mut never);
        assert_eq!(r(&g), (6.0, 0.0, 0.0, 15.0), "a dirty line never reaches the total");
        g.reset_all();
        g.record_grind(3.0, Some([5, 6]));
        assert_eq!(r(&g), (0.0, 0.0, 0.0, 0.0), "inactive objectives record nothing");
        assert!(g.objectives[0].records.grinded.is_empty());
    }

    /// b953 / b1056: a clean line picks its first tracked trick not committed yet, the count already includes it in
    /// that line's evaluation, an objective completion commits it, an unclean line keeps it, ResetAll empties the
    /// committed list only.
    #[test]
    fn unique_tricks_pick_count_commit_and_reset() {
        let mut g = Group::new([def(Activation::Immediate, &[1])]);
        g.unique.members = Some([2, 3].into());
        let mut out = Vec::new();
        g.activate_all(&mut out);
        let seen = std::cell::Cell::new(0);
        let line = |g: &mut Group, tricks: &[u64], clean: bool| {
            g.handle(Message::SequenceBegin, &mut |_: usize, _: &Objective| false);
            for &key in tricks {
                g.handle(Message::TrickDone { key }, &mut |_: usize, _: &Objective| false);
            }
            let mut c = Completion2(&seen);
            g.handle_with(Message::SequenceComplete { score: 100, clean }, &mut c);
        };
        line(&mut g, &[1, 2, 3], true);
        assert_eq!((g.unique.candidate, seen.get()), (Some(2), 1), "first member, counted in this line's pass");
        assert_eq!(g.unique.add_last(), 1);
        line(&mut g, &[2], true);
        assert_eq!((g.unique.candidate, g.unique.count()), (None, 1), "already committed");
        line(&mut g, &[3], true);
        line(&mut g, &[1], false);
        assert_eq!((g.unique.candidate, g.unique.count()), (Some(3), 2), "an unclean line keeps the candidate");
        g.reset_all();
        assert_eq!((g.unique.committed.len(), g.unique.count()), (0, 1));
        let mut plain = Group::new([def(Activation::Immediate, &[1])]);
        plain.handle(Message::TrickDone { key: 2 }, &mut |_: usize, _: &Objective| false);
        plain.handle(Message::SequenceComplete { score: 0, clean: true }, &mut |_: usize, _: &Objective| false);
        assert_eq!(plain.unique.count(), 0, "no tracked group");
    }

    struct Completion2<'a>(&'a std::cell::Cell<i32>);
    impl Conditions for Completion2<'_> {
        fn completion(&mut self, _i: usize, _o: &Objective, ctx: Context) -> bool {
            self.0.set(ctx.unique_tricks);
            false
        }
    }

    #[test]
    fn film_measures_add_whole_numbers() {
        let mut w = Whole::default();
        for value in [1.5, 0.4, 2.6] {
            w.add(value);
        }
        assert_eq!(w, Whole { last: 3, total: 5 });
    }

    #[test]
    fn landed_lines_under_one_line_timer_add_up_until_it_ends() {
        let mut g = Group::new([def(Activation::Immediate, &[])]);
        g.activate_all(&mut Vec::new());
        let line = |g: &mut Group, volume: u64, score: i32, clean: bool| {
            for m in [Message::TriggerEnter { volume }, Message::SequenceComplete { score, clean }, Message::SequenceBegin] {
                g.handle(m, &mut |_, _| false);
            }
            let r = &g.objectives[0].records;
            (r.line_points, r.entered_in_line.len())
        };
        assert_eq!(line(&mut g, 1, 100, true), (0, 0), "no timer, nothing is kept");
        g.handle(Message::LineTimer { on: true }, &mut |_, _| false);
        assert_eq!(line(&mut g, 2, 200, true), (200, 1));
        assert_eq!(line(&mut g, 3, 50, false), (200, 2), "a line that does not count adds no points");
        assert_eq!(line(&mut g, 4, 300, true), (500, 3));
        g.handle(Message::LineTimer { on: false }, &mut |_, _| false);
        assert_eq!((g.objectives[0].records.line_points, g.objectives[0].records.entered_in_line.len()), (0, 0));
    }
}
