//! Own the lot activities, re-implemented from the retail state graph `freeskate_ol` and its leaves
//! `freeskate_ol_gap_tag` / `_accumulation` / `_simultaneous_trick` / `_trick_list` (research b1088, b859; doc 42
//! "The activities"). Single player, one competitor kept in [`Competitor`] for an online authority. Same runner rules
//! as the other machines: deferred state changes, enter on flush. The host supplies the lot's state, the objective
//! group and the per-sequence values.

use super::timers::{TimerId, Timers, TICKS_PER_SECOND};
use super::Completion;

/// Which leaf graph runs the row (its sub-family).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Variant {
    GapTag,
    Accumulation,
    SimultaneousTrick,
    TrickList,
}

/// FreeskateAccumulationType: which value of a completed sequence counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Accumulation {
    Points,
    GrindOnly,
    AirOnly,
    GrindDistance,
    AirTime,
    AirHorizontalDistance,
    AirVerticalDistance,
    HallOfMeatPoints,
}

impl Accumulation {
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "Points" => Self::Points,
            "Grind_Only" => Self::GrindOnly,
            "Air_Only" => Self::AirOnly,
            "Grind_Distance" => Self::GrindDistance,
            "Air_Time" => Self::AirTime,
            "Air_Horizontal_Distance" => Self::AirHorizontalDistance,
            "Air_Vertical_Distance" => Self::AirVerticalDistance,
            "HallOfMeat_Points" => Self::HallOfMeatPoints,
            _ => return None,
        })
    }

    pub fn dpo_format(self) -> DpoFormat {
        match self {
            Self::Points | Self::AirOnly | Self::GrindOnly | Self::HallOfMeatPoints => DpoFormat::Points,
            Self::AirTime => DpoFormat::Time,
            Self::AirHorizontalDistance | Self::AirVerticalDistance | Self::GrindDistance => DpoFormat::Distance,
        }
    }

    fn value(self, s: &SequenceValues) -> f32 {
        match self {
            Self::Points | Self::GrindOnly | Self::AirOnly => s.score,
            Self::GrindDistance => s.grind_distance,
            Self::AirTime => s.air_time,
            Self::AirHorizontalDistance => s.air_horizontal_distance,
            Self::AirVerticalDistance => s.air_height,
            Self::HallOfMeatPoints => s.hom_score,
        }
    }

    pub fn trick_filter(self) -> Option<TrickFilter> {
        match self {
            Self::AirOnly => Some(TrickFilter::AirOnly),
            Self::GrindOnly => Some(TrickFilter::GrindOnly),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DpoFormat {
    Points,
    Time,
    Distance,
    Ints,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DpoIcon {
    Accumulation,
    List,
}

/// The trick types an accumulation row leaves on (DisableAllTrickTypes, then EnableTrickType).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrickFilter {
    /// Air, FingerFlip, Flip, Grab.
    AirOnly,
    GrindOnly,
}

/// A completed sequence's values (Trick.GetCompleted*): the host measures them, the row's type picks one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SequenceValues {
    pub score: f32,
    pub grind_distance: f32,
    pub air_time: f32,
    pub air_horizontal_distance: f32,
    pub air_height: f32,
    pub hom_score: f32,
}

/// The parent lot at the run's start (OTL.GetOTLChallengeParent, IsChallengePassed per child).
#[derive(Clone, Debug, PartialEq)]
pub struct Lot {
    pub passed: bool,
    pub count: u32,
    /// The children not passed yet; may include this activity (its pass is recorded after the run).
    pub not_passed: Vec<String>,
}

/// One row's values (setup export or a mod) and the graphs' constants as overridable defaults (b1088 §3).
#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    pub id: String,
    pub variant: Variant,
    pub time_limit: f32,
    pub countdown_delay: f32,
    pub boundary: Option<u64>,
    pub out_of_bounds_time: f32,
    pub disable_hom: bool,
    /// Offline, the lot has sign-up presentation events and its discovery status is not SeenIntro (show_nis).
    pub lot_intro: bool,
    pub lot: Option<Lot>,
    /// ChallengeStatus.GetHighScore: the best finish time so far (0 = none).
    pub personal_best: f32,
    pub accumulation: Accumulation,
    pub required_points: f32,
    pub required_time: f32,
    /// The trick list's entries (Objectives.Count).
    pub objective_count: u32,
    pub end_delay: f32,
    pub hud_countdown: f32,
    pub reposition_delay: f32,
    pub owned_display_time: f32,
    pub progress_delay: f32,
    pub progress_display_time: f32,
    pub close_ratio: f32,
}

impl Params {
    pub fn retail(id: &str, variant: Variant) -> Self {
        Self {
            id: id.to_owned(),
            variant,
            time_limit: 120.0,
            countdown_delay: 1.5,
            boundary: None,
            out_of_bounds_time: 5.0,
            disable_hom: false,
            lot_intro: false,
            lot: None,
            personal_best: 0.0,
            accumulation: Accumulation::Points,
            required_points: 0.0,
            required_time: 0.0,
            objective_count: 0,
            end_delay: 2.0,
            hud_countdown: 3.0,
            reposition_delay: 1.0,
            owned_display_time: 3.0,
            progress_delay: 1.0,
            progress_display_time: 2.0,
            close_ratio: 0.9,
        }
    }

    /// The accumulation target: FreeskateRequiredTime for a time format, else FreeskateRequiredPoints.
    pub fn target(&self) -> f32 {
        if self.accumulation.dpo_format() == DpoFormat::Time { self.required_time } else { self.required_points }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    Initial,
    ShowNis,
    SetupCommon,
    SetupChallenge,
    WaitForLoad,
    Countdown,
    RunChallenge,
    Highlight,
    Results,
    CleanupChallenge,
    EndOptions,
    Complete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HudComponent {
    Countdown,
    Dpo,
    Objective,
    Timer,
    TrickDisplay,
    OwnedIt,
}

/// Why the competitor finished (FinishReason).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Finish {
    Normal,
    TimeUp,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// HUD2: this challenge's HUD group loaded.
    HudLoaded,
    TeleportFinished,
    /// An objective of the group completed: its index in the list and, for a sequence objective, the sequence's
    /// values; `completed` = GetNumCompletedObjectivesForScoring.
    ObjectiveComplete { index: usize, completed: i32, sequence: Option<SequenceValues> },
    /// Every objective of the group completed; `sequence_score` = the completed sequence's score.
    AllObjectivesComplete { sequence_score: f32 },
    /// A trick sequence began (message D76179B3, simultaneous trick).
    SequenceBegin,
    TriggerExit { volume: u64 },
    TriggerEnter { volume: u64 },
    HighlightReelComplete,
    Continue,
    Retry,
    Restart,
    Abandon,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// The lot's sign-up presentation (once per lot; the graph does not wait for it).
    LotIntroPresentation,
    EnterAiChallenge,
    DisableHomVisuals,
    /// HUD2.CreateGroup, the highlight and indicator groups, the objective group from the row's Objectives.
    CreateHud,
    ShowHud(HudComponent, bool),
    /// RepositionAI(player, C.Location).
    RepositionToLocation,
    SetSessionMarker,
    ResetObjectives,
    Evaluation(bool),
    /// The objective group remade from the row's ObjectivesSolo list (simultaneous trick, single player).
    RemakeObjectivesSolo,
    SetupObjectiveHud,
    DpoSetup { format: DpoFormat, icon: DpoIcon },
    DpoParams { value: f32, target: f32 },
    /// DPO status 1: within the close ratio of the target.
    DpoClose,
    TrickFilter(TrickFilter),
    PinPlayer(bool),
    CloseLoadingScreen,
    StartCountdownHud { ticks: i32 },
    StartTimerHud { ticks: i32 },
    ReturnToChallengeArea,
    OutOfBoundsEffect(bool),
    /// No highlight yet: one from C.HighlightDefinition at the last frame written.
    HighlightFromDefinition,
    /// Keep one highlight: the previous one removed, a new one at the last frame written.
    ReplaceHighlight,
    /// The highlight starts where the trick sequence began (simultaneous trick).
    MarkHighlightStart,
    PlayHighlightReel,
    RemoveAllHighlights,
    Results { result: Completion, time: f32, score: f32 },
    SetHighScore(f32),
    /// The green ID_CHALLENGE_OTL_ACTIVITY_PROGRESS message: n of m.
    LotProgress { completed: u32, count: u32 },
    PresentationLock(bool),
    OpenEndDialog { passed: bool, more_activities: bool, change_difficulty: bool },
    /// C.AudioPlayerQuitChallenge.
    QuitSpeech,
    Complete(Completion),
}

/// The graph's per-competitor values (SkaterData[i]).
#[derive(Clone, Debug, PartialEq)]
pub struct Competitor {
    pub complete: bool,
    pub result: Completion,
    /// Seconds from the run's start to the finish; -1 until finished.
    pub time: f32,
    pub score: f32,
    pub finish: Option<Finish>,
    pub total: f32,
    highlight_score: f32,
    has_highlight: bool,
    done: Vec<bool>,
}

impl Competitor {
    fn fresh(count: u32) -> Self {
        Self { complete: false, result: Completion::Abandoned, time: -1.0, score: 0.0, finish: None, total: 0.0,
            highlight_score: 0.0, has_highlight: false, done: vec![false; count as usize] }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Ids {
    reposition: Option<TimerId>,
    countdown_delay: Option<TimerId>,
    countdown: Option<TimerId>,
    challenge: Option<TimerId>,
    delay: Option<TimerId>,
    out_of_bounds: Option<TimerId>,
    complete: Option<TimerId>,
    progress: Option<TimerId>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ActivityRun {
    params: Params,
    state: State,
    pending: Vec<State>,
    timers: Timers,
    ids: Ids,
    competitor: Competitor,
    result: Completion,
    hud_loaded: bool,
    closed_loading: bool,
    personal_best: f32,
    triggered_lot: bool,
    progress: (u32, u32),
}

impl ActivityRun {
    pub fn params(&self) -> &Params {
        &self.params
    }

    pub fn new(params: Params) -> Self {
        let personal_best = params.personal_best;
        let competitor = Competitor::fresh(params.objective_count);
        Self { params, state: State::Initial, pending: Vec::new(), timers: Timers::default(), ids: Ids::default(),
            competitor, result: Completion::Abandoned, hud_loaded: false, closed_loading: false, personal_best,
            triggered_lot: false, progress: (0, 0) }
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn competitor(&self) -> &Competitor {
        &self.competitor
    }

    /// ChallengeCompleteResult: Owned or Abandoned (no leaf sets Killed).
    pub fn result(&self) -> Completion {
        self.result
    }

    pub fn personal_best(&self) -> f32 {
        self.personal_best
    }

    /// This run completed the lot (cleanup_challenge's TriggeredOTLCompletion).
    pub fn completed_lot(&self) -> bool {
        self.triggered_lot
    }

    pub fn finished(&self) -> bool {
        self.state == State::Complete
    }

    pub fn time_left_ticks(&self) -> Option<i32> {
        self.ids.challenge.and_then(|id| self.timers.remaining(id))
    }

    pub fn start(&mut self) -> Vec<Command> {
        let mut out = Vec::new();
        self.state = State::Initial;
        self.enter(&mut out);
        self.flush(&mut out);
        out
    }

    pub fn handle(&mut self, event: Event) -> Vec<Command> {
        let mut out = Vec::new();
        if !self.finished() {
            self.on_event(event, &mut out);
            self.flush(&mut out);
        }
        out
    }

    /// One 60 Hz tick of the challenge timers.
    pub fn tick(&mut self) -> Vec<Command> {
        let mut out = Vec::new();
        for id in self.timers.tick() {
            if self.finished() {
                break;
            }
            self.on_timer(id, &mut out);
            self.flush(&mut out);
        }
        out
    }

    fn change(&mut self, state: State) {
        self.pending.push(state);
    }

    fn flush(&mut self, out: &mut Vec<Command>) {
        while !self.pending.is_empty() {
            let next = self.pending.remove(0);
            if next == self.state {
                continue;
            }
            self.state = next;
            self.enter(out);
        }
    }

    fn add(&mut self, seconds: f32) -> Option<TimerId> {
        Some(self.timers.add_countdown(seconds))
    }

    fn remove(&mut self, id: Option<TimerId>) {
        if let Some(id) = id {
            self.timers.remove(id);
        }
    }

    /// TimeLimit minus the challenge clock's remaining time.
    fn elapsed(&self) -> f32 {
        let left = self.time_left_ticks().unwrap_or(0) as f32 / TICKS_PER_SECOND;
        self.params.time_limit - left
    }

    fn enter(&mut self, out: &mut Vec<Command>) {
        match self.state {
            State::Initial => self.change(State::ShowNis),
            State::ShowNis => {
                if self.params.lot_intro {
                    out.push(Command::LotIntroPresentation);
                }
                self.change(State::SetupCommon);
            }
            State::SetupCommon => {
                out.push(Command::EnterAiChallenge);
                self.closed_loading = false;
                if self.params.disable_hom {
                    out.push(Command::DisableHomVisuals);
                }
                self.result = Completion::Abandoned;
                out.push(Command::CreateHud);
            }
            State::SetupChallenge => self.setup_challenge(out),
            // Single player: the local skater exists, so the 0.5 s retry never runs.
            State::WaitForLoad => self.change(State::Countdown),
            State::Countdown => {
                out.push(Command::PinPlayer(true));
                if !self.closed_loading {
                    self.closed_loading = true;
                    out.push(Command::CloseLoadingScreen);
                }
                self.ids.countdown_delay = self.add(self.params.countdown_delay);
            }
            State::RunChallenge => {
                out.push(Command::PinPlayer(false));
                self.ids.challenge = self.add(self.params.time_limit);
                out.push(Command::StartTimerHud { ticks: Timers::ticks(self.params.time_limit) });
                // freeskate_ol_accumulation run_challenge.stateenter resets after HUD2.StartTimer.
                if self.params.variant == Variant::Accumulation {
                    out.push(Command::ResetObjectives);
                }
            }
            State::Highlight => {
                if !self.competitor.has_highlight {
                    self.competitor.has_highlight = true;
                    out.push(Command::HighlightFromDefinition);
                }
                out.push(Command::PlayHighlightReel);
            }
            State::Results => {
                self.result = self.competitor.result;
                out.push(Command::Results { result: self.result, time: self.competitor.time, score: self.competitor.score });
                self.change(State::CleanupChallenge);
            }
            State::CleanupChallenge => self.cleanup(out),
            State::EndOptions => {
                let passed = self.result != Completion::Abandoned;
                let lot_passed = self.params.lot.as_ref().is_none_or(|l| l.passed);
                out.extend([Command::PresentationLock(true), Command::OpenEndDialog { passed,
                    more_activities: !lot_passed && !self.triggered_lot, change_difficulty: !passed }]);
            }
            State::Complete => {
                out.extend([Command::PinPlayer(false), Command::Complete(self.result)]);
            }
        }
    }

    /// Only gap tag's setup_challenge resets the finish time (SkaterData.Time); the other leaves keep V.FinishTime from
    /// the last run (setup_common sets -1). Trick list's keeps V.ChallengeCompleteResult too.
    fn setup_challenge(&mut self, out: &mut Vec<Command>) {
        let last = std::mem::replace(&mut self.competitor, Competitor::fresh(self.params.objective_count));
        if self.params.variant != Variant::GapTag {
            self.competitor.time = last.time;
        }
        if self.params.variant == Variant::TrickList {
            self.competitor.result = last.result;
        } else {
            self.result = Completion::Abandoned;
        }
        match self.params.variant {
            Variant::GapTag => {
                out.extend([Command::ResetObjectives, Command::Evaluation(true), Command::SetupObjectiveHud,
                    Command::ShowHud(HudComponent::Objective, true), Command::ShowHud(HudComponent::Dpo, false)]);
            }
            Variant::Accumulation => {
                if let Some(filter) = self.params.accumulation.trick_filter() {
                    out.push(Command::TrickFilter(filter));
                }
                out.extend([Command::ResetObjectives, Command::Evaluation(true), Command::SetupObjectiveHud,
                    Command::ShowHud(HudComponent::Objective, true),
                    Command::DpoSetup { format: self.params.accumulation.dpo_format(), icon: DpoIcon::Accumulation },
                    Command::DpoParams { value: 0.0, target: self.params.target() },
                    Command::ShowHud(HudComponent::Dpo, true)]);
            }
            Variant::SimultaneousTrick => {
                out.extend([Command::RemakeObjectivesSolo, Command::ResetObjectives, Command::Evaluation(true),
                    Command::SetupObjectiveHud, Command::ShowHud(HudComponent::Objective, true)]);
            }
            Variant::TrickList => {
                out.extend([Command::ResetObjectives, Command::Evaluation(true), Command::SetupObjectiveHud,
                    Command::ShowHud(HudComponent::Objective, true),
                    Command::DpoSetup { format: DpoFormat::Ints, icon: DpoIcon::List },
                    Command::DpoParams { value: 0.0, target: self.params.objective_count as f32 },
                    Command::ShowHud(HudComponent::Dpo, true)]);
            }
        }
        self.change(State::WaitForLoad);
    }

    fn cleanup(&mut self, out: &mut Vec<Command>) {
        let time = self.competitor.time;
        let best = self.personal_best;
        if (time < best || best < 1.0) && time > 0.0 && self.result != Completion::Abandoned {
            self.personal_best = time;
            out.push(Command::SetHighScore(time));
        }
        self.triggered_lot = false;
        let Some(lot) = self.params.lot.clone().filter(|l| !l.passed && self.result != Completion::Abandoned) else {
            self.change(State::EndOptions);
            return;
        };
        let this = lot.not_passed.iter().any(|c| *c == self.params.id);
        let completed = lot.count.saturating_sub(lot.not_passed.len() as u32) + u32::from(this);
        self.progress = (completed, lot.count);
        if lot.not_passed.len() == 1 && this {
            self.triggered_lot = true;
            self.ids.complete = self.add(self.params.owned_display_time);
            out.push(Command::ShowHud(HudComponent::OwnedIt, true));
        } else {
            self.ids.progress = self.add(self.params.progress_delay);
        }
    }

    fn on_event(&mut self, event: Event, out: &mut Vec<Command>) {
        match event {
            Event::Abandon => {
                self.result = Completion::Abandoned;
                out.push(Command::QuitSpeech);
                self.change(State::Complete);
                return;
            }
            Event::Restart => {
                self.restart(out);
                return;
            }
            _ => {}
        }
        match (self.state, event) {
            (State::SetupCommon, Event::HudLoaded) => {
                self.hud_loaded = true;
                out.extend([Command::ShowHud(HudComponent::TrickDisplay, true), Command::RepositionToLocation]);
            }
            (State::SetupCommon, Event::TeleportFinished) if self.hud_loaded => {
                self.ids.reposition = self.add(self.params.reposition_delay);
            }
            (State::RunChallenge, e) => self.running(e, out),
            (State::Highlight, Event::HighlightReelComplete) => self.change(State::Results),
            (State::EndOptions, Event::Continue) => self.change(State::Complete),
            (State::EndOptions, Event::Retry) => {
                out.push(Command::PresentationLock(false));
                self.closed_loading = false;
                self.restart(out);
            }
            _ => {}
        }
    }

    /// restartchallenge / hudretry: back to setup_challenge at the start. The graph removes no timers here
    /// (b1088 open item 3); ours clears the run's timers so an old clock cannot end the new run. Only hudretry clears
    /// ClosedLoadingScreen (doc 42 "Own the lot activities on the retail graph").
    fn restart(&mut self, out: &mut Vec<Command>) {
        self.clear_timers();
        out.extend([Command::RemoveAllHighlights, Command::RepositionToLocation, Command::ShowHud(HudComponent::Timer, false)]);
        self.change(State::SetupChallenge);
    }

    fn running(&mut self, event: Event, out: &mut Vec<Command>) {
        if self.competitor.complete && !matches!(event, Event::TriggerExit { .. } | Event::TriggerEnter { .. }) {
            return;
        }
        match (self.params.variant, event) {
            (Variant::Accumulation, Event::ObjectiveComplete { sequence: Some(s), .. }) => {
                let points = self.params.accumulation.value(&s);
                let target = self.params.target();
                let c = &mut self.competitor;
                c.score += points;
                c.total += points;
                out.push(Command::DpoParams { value: c.total, target });
                if c.total >= target * self.params.close_ratio {
                    out.push(Command::DpoClose);
                }
                if points > c.highlight_score {
                    c.highlight_score = points;
                    c.has_highlight = true;
                    out.push(Command::ReplaceHighlight);
                }
                if self.competitor.total >= target {
                    self.finish(out);
                } else {
                    out.push(Command::ResetObjectives);
                }
            }
            (Variant::TrickList, Event::ObjectiveComplete { index, .. }) => {
                let c = &mut self.competitor;
                if c.done.get(index).is_some_and(|d| !d) {
                    c.done[index] = true;
                    c.score += 1.0;
                    let n = c.done.iter().filter(|d| **d).count() as f32;
                    c.has_highlight = true;
                    out.extend([Command::DpoParams { value: n, target: self.params.objective_count as f32 },
                        Command::ReplaceHighlight]);
                }
            }
            (Variant::GapTag, Event::ObjectiveComplete { completed, .. }) => self.competitor.score = completed as f32,
            (Variant::SimultaneousTrick, Event::SequenceBegin) => out.push(Command::MarkHighlightStart),
            (Variant::SimultaneousTrick, Event::AllObjectivesComplete { sequence_score }) => {
                self.competitor.score = sequence_score;
                self.competitor.has_highlight = true;
                out.push(Command::HighlightFromDefinition);
                self.finish(out);
            }
            (Variant::GapTag | Variant::TrickList, Event::AllObjectivesComplete { .. }) => self.finish(out),
            (_, Event::TriggerExit { volume }) if Some(volume) == self.params.boundary => {
                if self.ids.out_of_bounds.is_none() {
                    self.ids.out_of_bounds = self.add(self.params.out_of_bounds_time);
                    out.extend([Command::ReturnToChallengeArea, Command::OutOfBoundsEffect(true)]);
                }
            }
            (_, Event::TriggerEnter { volume }) if Some(volume) == self.params.boundary => {
                let id = self.ids.out_of_bounds.take();
                self.remove(id);
                out.push(Command::OutOfBoundsEffect(false));
            }
            _ => {}
        }
    }

    /// The finish: NORMAL_COMPLETION, the time from the clock, Owned, EndDelay, evaluation off.
    fn finish(&mut self, out: &mut Vec<Command>) {
        let time = self.elapsed();
        let c = &mut self.competitor;
        c.complete = true;
        c.finish = Some(Finish::Normal);
        c.time = time;
        c.result = Completion::Owned;
        self.ids.delay = self.add(self.params.end_delay);
        out.push(Command::Evaluation(false));
    }

    fn clear_timers(&mut self) {
        let ids = std::mem::take(&mut self.ids);
        for id in [ids.reposition, ids.countdown_delay, ids.countdown, ids.challenge, ids.delay, ids.out_of_bounds,
            ids.complete, ids.progress] {
            self.remove(id);
        }
    }

    fn on_timer(&mut self, id: TimerId, out: &mut Vec<Command>) {
        let is = |slot: Option<TimerId>| slot == Some(id);
        if is(self.ids.reposition) {
            self.ids.reposition = None;
            out.push(Command::SetSessionMarker);
            self.change(State::SetupChallenge);
        } else if is(self.ids.countdown_delay) {
            self.ids.countdown_delay = None;
            out.push(Command::StartCountdownHud { ticks: Timers::ticks(self.params.hud_countdown) });
            self.ids.countdown = self.add(self.params.hud_countdown);
        } else if is(self.ids.countdown) {
            self.ids.countdown = None;
            out.push(Command::SetSessionMarker);
            self.change(State::RunChallenge);
        } else if is(self.ids.delay) {
            self.ids.delay = None;
            out.push(Command::ShowHud(HudComponent::Timer, false));
            self.change(State::Highlight);
        } else if is(self.ids.out_of_bounds) {
            self.ids.out_of_bounds = None;
            out.push(Command::RepositionToLocation);
        } else if is(self.ids.challenge) {
            self.ids.challenge = None;
            if !self.competitor.complete {
                self.competitor.finish = Some(Finish::TimeUp);
                // freeskate_ol_simultaneous_trick results.stateenter: Score = -1 unless NORMAL_COMPLETION.
                if self.params.variant == Variant::SimultaneousTrick {
                    self.competitor.score = -1.0;
                }
                out.push(Command::ShowHud(HudComponent::Timer, false));
                self.change(State::Results);
            }
        } else if is(self.ids.progress) {
            self.ids.progress = None;
            let (completed, count) = self.progress;
            out.push(Command::LotProgress { completed, count });
            self.ids.complete = self.add(self.params.progress_display_time);
        } else if is(self.ids.complete) {
            self.ids.complete = None;
            if self.triggered_lot {
                out.push(Command::ShowHud(HudComponent::OwnedIt, false));
            }
            self.change(State::EndOptions);
        }
    }
}

#[cfg(test)]
#[path = "activity_run_tests.rs"]
mod tests;
