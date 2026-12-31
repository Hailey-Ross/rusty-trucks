//! A contest run (street / vert contests, demos), re-implemented from the retail graph `contest_shared`, single player
//! (research b1009, b877). Rounds rank the competitors by their round score and give place points (N - i, a tie keeps
//! the higher points); the player wins with the top total (ties win). Team rows (research b1092): two teams, the
//! round's leading team gets a point, team 1 wins with strictly more. Details:
//! docs/hails-additions/42-challenges.md#contests
use super::timers::{TimerId, Timers};
use super::Completion;

/// How a round is run (eRunType; b877 / b1009).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RunType {
    /// Everyone skates the round at once; the round score comes from the score events.
    Normal,
    /// The player has `runs` runs, the best counts; each AI rolls one score in `ai_min..=ai_max` at the round's setup
    /// (no adjustment).
    SoloRun { runs: u32, ai_min: f32, ai_max: f32 },
    /// One timed run to the path end: the round timer running out scores the player 0.
    TimedRunSingle,
}

/// One round's values (ContestRounds rows; setup export or a mod).
#[derive(Clone, Debug, PartialEq)]
pub struct Round {
    pub round_time: f32,
    pub run_type: RunType,
    /// CumulativeScoring: scores add up (each at least `cumulative_min`); else the best single score counts.
    pub cumulative: bool,
    pub cumulative_min: f32,
    /// AIScoreAdjustment: every AI score in a normal round is multiplied by it (single player).
    pub ai_adjustment: f32,
    /// A demo round's target (DemoTargetScore): below it the demo fails.
    pub demo_target: Option<f32>,
    /// A competitor out of the round boundary this long goes back to the start (AudioOutOfBoundsWarningTime + 3,
    /// run_round.triggerexitcollision@20-26, timerexpired@481-500).
    pub out_of_bounds_reposition: Option<f32>,
    /// The player goes back to the start after every bail (setup_round@209-218: restartAtStart when the round has a
    /// RestartLastChanceVolume; the player's slot 0 reads none of them, so nothing clears it; wipeoutover@48-122).
    pub restart_on_bail: bool,
}

/// One contest's values; graph constants as defaults (a mod can replace any of them).
#[derive(Clone, Debug, PartialEq)]
pub struct Params {
    pub rounds: Vec<Round>,
    /// AI competitors (NumCompetitors = ai + 1).
    pub ai: usize,
    pub demo: bool,
    /// TeamsEnabled: competitors 0 .. n/2 are team 0 (the player's), the rest team 1.
    pub teams: bool,
    pub countdown_time: f32,
    /// TeamIntroductionDelay (3 s on the disc, framework row D7EDBD362D7D2152): a team row's first countdown shows the
    /// team banner and waits this long before the HUD countdown (countdown.stateenter@0-30, timerexpired@0-13).
    pub team_intro_delay: f32,
    /// Seconds before the round's end when the music's AlmostOver fades it (AudioRoundEndTimerID = RoundTime - 3).
    pub audio_end_time: f32,
    pub solo_pause: f32,
    pub demo_pause: f32,
    /// cleanup_round to the next setup_round: the FadeOut effect (0.3 s, stateenter@164), then FadeOutTimerID (0.2 s,
    /// effectfinished@9).
    pub cleanup_fade: f32,
    /// The RNG seed for the SoloRun rolls (the authority's).
    pub seed: u32,
}

impl Params {
    pub fn new(rounds: Vec<Round>, ai: usize) -> Self {
        Self { rounds, ai, demo: false, teams: false, countdown_time: 3.0, team_intro_delay: 3.0, audio_end_time: 3.0, solo_pause: 2.0, demo_pause: 2.0, cleanup_fade: 0.5, seed: 1 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    SetupRound,
    Countdown,
    RunRound,
    EndRound,
    Results,
    CleanupRound,
    EndChallenge,
    EndOptions,
    Complete,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A competitor's score (0 = the player, 1.. = AI) after the trick-type gates (run_round.sequencecomplete).
    Score { competitor: usize, points: f32 },
    /// A clean air in an air round (run_round.aircompleted): `points` after the host's gates (scored as Score), `air`
    /// the landed air the retail graph measures itself.
    Air { competitor: usize, points: f32, air: CompletedAir },
    /// A counted grind in a Grind_Length round (run_round.grindcompleted): `points` after the boundary gate.
    Grind { competitor: usize, points: f32, length: f32 },
    /// The player reached the path end (TimedRunSingle).
    PathEnd,
    /// Competitor `c` entered / left the round's spot volume `index` (run_round.triggerenter/exitcollision). The host
    /// keeps the line gates ([`Gates`]); the run itself ignores it (the retail graph gates its own lines with it).
    SpotVolume { competitor: usize, index: usize, inside: bool },
    /// Competitor `c` began a line (run_round.sequencebegin); as SpotVolume, for the graph.
    SequenceBegin { competitor: usize },
    /// Competitor `c` left / entered the round boundary (run_round.triggerexit/entercollision with RoundBoundary).
    Boundary { competitor: usize, inside: bool },
    /// Competitor `c` bailed (run_round.wipeout) / its bail ended (run_round.wipeoutover).
    Wipeout { competitor: usize },
    WipeoutOver { competitor: usize },
    /// Continue on the round results / the end options.
    Continue,
    Retry,
    /// The pause menu's Restart (contest_shared.restartchallenge).
    RestartChallenge,
    Abandon,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// The audio's mission music trigger (eSk8MissionMusicTrigger: 0 Countdown, 1 Start, 6 AlmostOver, 7 Over, 8 Win,
    /// 9 Lose, 5 Abort).
    MusicTrigger(u8),
    StartCountdownHud { ticks: i32 },
    /// A team row's first countdown: the player's team banner (HUD2.ShowTeamCentralMessage), the HUD countdown waits
    /// `ticks` (TeamIntroductionDelay).
    TeamBanner { ticks: i32 },
    /// Put the player at the round's start (setup_round; SoloRun: before each run) and pin the AI there.
    TeleportToStart { round: usize },
    /// The round runs: scoring on, AI unpinned, the round timer (ticks) on the HUD; `run` counts SoloRun runs from 1.
    RoundStart { round: usize, run: u32, ticks: i32 },
    /// Scoring off, AI pinned.
    RoundStop,
    /// Put competitor `c` back at the round's start mid-run (out of bounds too long; timerexpired@500).
    Reposition { competitor: usize },
    /// Each competitor's round and total score after a change.
    Scores { round: Vec<f32>, total: Vec<u32> },
    /// The round's results (place points given): show them, then Continue.
    RoundResults { round: usize },
    /// The end options (Continue / Retry / Quit).
    EndOptions { won: bool },
    Complete(Completion),
}

#[derive(Clone, Debug)]
pub struct ContestRun {
    params: Params,
    state: State,
    timers: Timers,
    round: usize,
    run: u32,
    round_scores: Vec<f32>,
    best_run: f32,
    totals: Vec<u32>,
    team_totals: [u32; 2],
    won: bool,
    demo_failed: bool,
    rng: u32,
    round_timer: Option<TimerId>,
    audio_end: Option<TimerId>,
    countdown: Option<TimerId>,
    team_intro: Option<TimerId>,
    pause: Option<TimerId>,
    fade: Option<TimerId>,
    /// Per competitor, its out of bounds timer (Competitor.outOfBoundsTimerID).
    out_of_bounds: Vec<Option<TimerId>>,
}

impl ContestRun {
    pub fn new(params: Params) -> Self {
        let n = params.ai + 1;
        Self {
            rng: params.seed.max(1),
            params,
            state: State::SetupRound,
            timers: Timers::default(),
            round: 0,
            run: 0,
            round_scores: vec![0.0; n],
            best_run: 0.0,
            totals: vec![0; n],
            team_totals: [0; 2],
            won: false,
            demo_failed: false,
            round_timer: None,
            audio_end: None,
            countdown: None,
            team_intro: None,
            pause: None,
            fade: None,
            out_of_bounds: vec![None; n],
        }
    }

    pub fn state(&self) -> State {
        self.state
    }
    pub fn round(&self) -> usize {
        self.round
    }
    /// The SoloRun attempt within the round, from 1.
    pub fn attempt(&self) -> u32 {
        self.run as u32
    }
    pub fn round_scores(&self) -> &[f32] {
        &self.round_scores
    }
    pub fn totals(&self) -> &[u32] {
        &self.totals
    }
    pub fn teams(&self) -> bool {
        self.params.teams
    }
    /// Competitor `c`'s team (0 = the player's): Competitor[1 .. N/2].team = 1, the rest 2 (setup_code @432-478).
    pub fn team_of(&self, c: usize) -> usize {
        usize::from(c >= self.round_scores.len() / 2)
    }
    /// Each team's round score: the sum of its members' (UpdateScore adds each rise; setup_round adds SoloRun rolls).
    pub fn team_round_scores(&self) -> [f32; 2] {
        let mut out = [0.0; 2];
        for (c, s) in self.round_scores.iter().enumerate() {
            out[self.team_of(c)] += s;
        }
        out
    }
    /// Rounds won per team (end_round @142-218).
    pub fn team_totals(&self) -> [u32; 2] {
        self.team_totals
    }
    /// The team at rank 1: only when strictly ahead; a tie leaves both at rank 2 (setup_code @337-415).
    pub fn team_leader(&self) -> Option<usize> {
        let [a, b] = self.team_round_scores();
        if a > b {
            Some(0)
        } else if b > a {
            Some(1)
        } else {
            None
        }
    }
    /// Ticks left on the round's 3 s HUD countdown (countdown state); `None` outside it.
    pub fn countdown_hud_ticks(&self) -> Option<i32> {
        if self.state != State::Countdown {
            return None;
        }
        self.countdown.and_then(|id| self.timers.remaining(id))
    }

    pub fn round_ticks(&self) -> Option<i32> {
        self.round_timer.and_then(|id| self.timers.remaining(id))
    }

    pub fn start(&mut self) -> Vec<Command> {
        let mut out = Vec::new();
        self.round = 0;
        self.totals = vec![0; self.params.ai + 1];
        self.team_totals = [0; 2];
        self.enter(State::SetupRound, &mut out);
        out
    }

    fn current(&self) -> &Round {
        &self.params.rounds[self.round.saturating_sub(1).min(self.params.rounds.len().saturating_sub(1))]
    }

    fn random(&mut self) -> u32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng
    }

    pub fn handle(&mut self, event: Event) -> Vec<Command> {
        let mut out = Vec::new();
        match event {
            Event::Score { competitor, points } | Event::Air { competitor, points, .. } | Event::Grind { competitor, points, .. }
                if self.state == State::RunRound && competitor < self.round_scores.len() => {
                // UpdateScore sets the leaderboard only when the score changed (setup_code closure 1 @50-100, @160-210).
                if self.update_score(competitor, points) {
                    out.push(self.scores());
                }
            }
            // triggerexitcollision@11-26 arms the competitor's timer (a second exit replaces it), triggerentercollision@13-29
            // removes it.
            Event::Boundary { competitor, inside } if self.state == State::RunRound && competitor < self.out_of_bounds.len() => {
                if let Some(id) = self.out_of_bounds[competitor].take() {
                    self.timers.remove(id);
                }
                if let (false, Some(t)) = (inside, self.current().out_of_bounds_reposition) {
                    self.out_of_bounds[competitor] = Some(self.timers.add_countdown(t));
                }
            }
            Event::WipeoutOver { competitor: 0 } if self.state == State::RunRound && self.current().restart_on_bail => {
                out.push(Command::Reposition { competitor: 0 });
            }
            Event::PathEnd if self.state == State::RunRound && self.current().run_type == RunType::TimedRunSingle => {
                self.enter(State::EndRound, &mut out);
            }
            Event::Continue if self.state == State::Results => self.enter(State::CleanupRound, &mut out),
            Event::Continue if self.state == State::EndOptions => {
                self.state = State::Complete;
                out.push(Command::Complete(if self.won { Completion::Owned } else { Completion::Abandoned }));
            }
            Event::Retry if self.state == State::EndOptions => out.extend(self.start()),
            Event::RestartChallenge if self.state != State::Complete => {
                out.push(Command::RoundStop);
                out.extend(self.start());
            }
            Event::Abandon if self.state != State::Complete => {
                out.push(Command::MusicTrigger(5));
                out.push(Command::RoundStop);
                self.state = State::Complete;
                out.push(Command::Complete(Completion::Abandoned));
            }
            _ => {}
        }
        out
    }

    /// One 60 Hz update: the countdown timers.
    pub fn tick(&mut self) -> Vec<Command> {
        let mut out = Vec::new();
        for id in self.timers.tick() {
            if self.state == State::Complete {
                break;
            }
            self.expired(id, &mut out);
        }
        out
    }

    /// UpdateScore (setup_code closure 1): AI scores take the round's adjustment; cumulative rounds add scores of at
    /// least the minimum, others keep the best.
    fn update_score(&mut self, competitor: usize, points: f32) -> bool {
        let round = self.current().clone();
        let points = if competitor == 0 { points } else { points * round.ai_adjustment };
        let score = &mut self.round_scores[competitor];
        if round.cumulative {
            if round.cumulative_min <= points {
                *score += points;
                return true;
            }
        } else if *score < points {
            *score = points;
            return true;
        }
        false
    }

    fn scores(&self) -> Command {
        Command::Scores { round: self.round_scores.clone(), total: self.totals.clone() }
    }

    fn enter(&mut self, state: State, out: &mut Vec<Command>) {
        self.state = state;
        match state {
            State::SetupRound => {
                self.round += 1;
                self.run = 1;
                self.best_run = 0.0;
                self.round_scores = vec![0.0; self.params.ai + 1];
                if let RunType::SoloRun { ai_min, ai_max, .. } = self.current().run_type {
                    if !self.params.demo {
                        for c in 1..self.round_scores.len() {
                            let r = self.random() as f32 / u32::MAX as f32;
                            self.round_scores[c] = ai_min + (ai_max - ai_min) * r;
                        }
                    }
                }
                // setup_round.stateenter: the player's RepositionAI @508, then the leaderboard @789-876.
                out.push(Command::TeleportToStart { round: self.round });
                out.push(self.scores());
                self.enter(State::Countdown, out);
            }
            // countdown.stateenter: HUD2.StartCountdown @102, then PlayMusic(Countdown) @187; a team row's round 1 shows
            // the team banner @24 and starts TeamIntroductionTimerID @28 instead, whose end starts the HUD countdown
            // (timerexpired@0-13).
            State::Countdown if self.params.teams && self.round == 1 => {
                let delay = self.params.team_intro_delay;
                out.push(Command::TeamBanner { ticks: Timers::ticks(delay) });
                out.push(Command::MusicTrigger(0));
                self.team_intro = Some(self.timers.add_countdown(delay));
            }
            State::Countdown => {
                out.push(Command::StartCountdownHud { ticks: Timers::ticks(self.params.countdown_time) });
                out.push(Command::MusicTrigger(0));
                self.countdown = Some(self.timers.add_countdown(self.params.countdown_time));
            }
            State::RunRound => {
                out.push(Command::MusicTrigger(1));
                let time = self.current().round_time;
                self.round_timer = Some(self.timers.add_countdown(time));
                if time > self.params.audio_end_time {
                    self.audio_end = Some(self.timers.add_countdown(time - self.params.audio_end_time));
                }
                out.push(Command::RoundStart { round: self.round, run: self.run, ticks: Timers::ticks(time) });
            }
            State::EndRound => {
                self.clear_round_timers();
                // A SoloRun round's player was pinned at its last run's end (timerexpired@121).
                if !matches!(self.current().run_type, RunType::SoloRun { .. }) {
                    out.push(Command::RoundStop);
                }
                out.push(Command::MusicTrigger(7));
                if self.params.teams {
                    if let Some(t) = self.team_leader() {
                        self.team_totals[t] += 1;
                    }
                } else {
                    self.give_place_points();
                }
                out.push(self.scores());
                self.state = State::Results;
                out.push(Command::RoundResults { round: self.round });
            }
            State::Results => {}
            State::CleanupRound => {
                let round = self.current().clone();
                self.demo_failed = self.params.demo && round.demo_target.is_some_and(|t| self.round_scores[0] < t);
                if self.demo_failed || self.round >= self.params.rounds.len() {
                    self.enter(State::EndChallenge, out);
                } else {
                    self.fade = Some(self.timers.add_countdown(self.params.cleanup_fade));
                }
            }
            State::EndChallenge => {
                // end_challenge.stateenter: a demo wins unless it failed; otherwise the top total wins (ties win).
                let top = self.totals.iter().copied().max().unwrap_or(0);
                self.won = if self.params.demo {
                    !self.demo_failed
                } else if self.params.teams {
                    // end_challenge @39-54: strictly more rounds won; a tie loses.
                    self.team_totals[0] > self.team_totals[1]
                } else {
                    self.totals[0] == top
                };
                // end_challenge.stateenter@83/94: no central message.
                out.push(Command::MusicTrigger(if self.won { 8 } else { 9 }));
                self.state = State::EndOptions;
                out.push(Command::EndOptions { won: self.won });
            }
            State::EndOptions | State::Complete => {}
        }
    }

    /// end_round: rank by round score, place points N - i into the totals; a tie with the place above keeps its points.
    fn give_place_points(&mut self) {
        let n = self.round_scores.len();
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|&a, &b| self.round_scores[b].total_cmp(&self.round_scores[a]));
        let mut points = 0u32;
        for (place, &c) in order.iter().enumerate() {
            let tied = place > 0 && self.round_scores[c] == self.round_scores[order[place - 1]];
            if !tied {
                points = (n - 1 - place) as u32;
            }
            self.totals[c] += points;
        }
    }

    fn clear_round_timers(&mut self) {
        let oob: Vec<Option<TimerId>> = self.out_of_bounds.iter_mut().map(Option::take).collect();
        for id in [self.round_timer.take(), self.audio_end.take(), self.pause.take()].into_iter().chain(oob).flatten() {
            self.timers.remove(id);
        }
    }

    fn expired(&mut self, id: TimerId, out: &mut Vec<Command>) {
        if Some(id) == self.team_intro {
            self.team_intro = None;
            out.push(Command::StartCountdownHud { ticks: Timers::ticks(self.params.countdown_time) });
            self.countdown = Some(self.timers.add_countdown(self.params.countdown_time));
        } else if Some(id) == self.countdown {
            self.countdown = None;
            self.enter(State::RunRound, out);
        } else if Some(id) == self.audio_end {
            self.audio_end = None;
            out.push(Command::MusicTrigger(6));
        } else if Some(id) == self.round_timer {
            self.round_timer = None;
            let round = self.current().clone();
            match round.run_type {
                // timerexpired@116-127: every run, the last too, ends with the 2 s SoloRunPauseTimerID.
                RunType::SoloRun { .. } => {
                    self.best_run = self.best_run.max(self.round_scores[0]);
                    out.push(Command::RoundStop);
                    self.pause = Some(self.timers.add_countdown(self.params.solo_pause));
                }
                RunType::TimedRunSingle => {
                    self.round_scores[0] = 0.0;
                    self.enter(State::EndRound, out);
                }
                RunType::Normal if self.params.demo => {
                    out.push(Command::RoundStop);
                    self.pause = Some(self.timers.add_countdown(self.params.demo_pause));
                }
                RunType::Normal => self.enter(State::EndRound, out),
            }
        } else if Some(id) == self.pause {
            self.pause = None;
            if let RunType::SoloRun { runs, .. } = self.current().run_type {
                // @360-373: past the last run the best run is the round score.
                if self.run >= runs {
                    self.round_scores[0] = self.best_run;
                    self.enter(State::EndRound, out);
                    return;
                }
                // The next run starts at 0 (the best so far is kept); run_round timerexpired@356-427 moves the player
                // to the start, teleporttransitionfinished@1-10 goes back to the countdown.
                self.run += 1;
                self.round_scores[0] = 0.0;
                out.push(self.scores());
                out.push(Command::TeleportToStart { round: self.round });
                self.enter(State::Countdown, out);
            } else {
                self.enter(State::EndRound, out);
            }
        } else if Some(id) == self.fade {
            self.fade = None;
            self.enter(State::SetupRound, out);
        } else if let Some(c) = self.out_of_bounds.iter().position(|t| *t == Some(id)) {
            self.out_of_bounds[c] = None;
            out.push(Command::Reposition { competitor: c });
        }
    }
}

/// `Contest.eContestType` values, from its enum builder 8284C8A8 (each name followed by its number).
pub mod variant {
    pub const SEQUENCE: i32 = 0;
    pub const SEQUENCE_GRAB: i32 = 1;
    pub const SEQUENCE_GRIND: i32 = 2;
    pub const SEQUENCE_FLIP: i32 = 3;
    pub const SEQUENCE_FOOTPLANT: i32 = 4;
    pub const SEQUENCE_HANDPLANT: i32 = 5;
    pub const SEQUENCE_HIPPYJUMP: i32 = 6;
    pub const GRIND_LENGTH: i32 = 7;
    pub const SPEED: i32 = 8;
    pub const AIR_DISTANCE: i32 = 9;
    pub const AIR_GRAB_TIME: i32 = 10;
    pub const AIR_HEIGHT: i32 = 11;
    pub const AIR_SPIN: i32 = 12;
    pub const AIR_TIME: i32 = 13;
    pub const BEST_LINE: i32 = 14;
    pub const AIR_ONLY: i32 = 15;
    pub const GRIND_ONLY: i32 = 16;
}

/// One competitor's volume state in a round (contest_shared Competitor fields; setup_round @173-224 starts them
/// in bounds, in no spot volume).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gates {
    pub in_boundary: bool,
    pub in_spot_volumes: u32,
    pub hit_spot: bool,
}

impl Default for Gates {
    fn default() -> Self {
        Self { in_boundary: true, in_spot_volumes: 0, hit_spot: false }
    }
}

impl Gates {
    /// run_round.sequencebegin: outside Best_Line, the line counts as started in a spot volume when one holds the skater.
    pub fn sequence_begin(&mut self, variant: i32) {
        if variant != variant::BEST_LINE {
            self.hit_spot = self.in_spot_volumes > 0;
        }
    }

    /// triggerentercollision / triggerexitcollision of the round boundary.
    pub fn boundary(&mut self, inside: bool) {
        self.in_boundary = inside;
    }

    /// triggerentercollision of a spot volume (outside Best_Line): one more volume holds the skater, the line hit one.
    pub fn enter_spot(&mut self) {
        self.in_spot_volumes += 1;
        self.hit_spot = true;
    }

    /// triggerexitcollision of a spot volume.
    pub fn exit_spot(&mut self) {
        self.in_spot_volumes = self.in_spot_volumes.saturating_sub(1);
    }
}

/// What a banked line held, for the trick type gate.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LineFacts<'a> {
    /// Completed tricks by catalog category (`Trick.GetNumTrickType`).
    pub tricks: &'a [u16],
    /// An air of the line landed with body flips (`didFlip`, `Trick.GetCompletedAirNumFlips`).
    pub flipped: bool,
}

/// Why a line scored nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    Scored,
    OutOfBounds,
    NoSpotVolume,
    WrongTrickType,
}

/// The catalog category a trick type variant asks for (`Trick.eTrickType` Grab / Grind / Footplant / Handplant /
/// Hippyjump, matched to the catalog categories by name).
pub fn variant_category(v: i32) -> Option<usize> {
    match v {
        variant::SEQUENCE_GRAB => Some(4),
        variant::SEQUENCE_GRIND => Some(5),
        variant::SEQUENCE_FOOTPLANT => Some(13),
        variant::SEQUENCE_HANDPLANT => Some(6),
        variant::SEQUENCE_HIPPYJUMP => Some(10),
        _ => None,
    }
}

/// run_round.sequencecomplete @17-206: the first failing gate zeroes the line (out of the boundary; a round with spot
/// volumes and a line that hit none; the variant's trick type missing, or a flip round without a flip).
pub fn gate_line(variant: i32, spot_volumes: usize, gates: &Gates, line: LineFacts) -> Gate {
    if !gates.in_boundary {
        Gate::OutOfBounds
    } else if spot_volumes > 0 && !gates.hit_spot {
        Gate::NoSpotVolume
    } else if variant_category(variant).is_some_and(|c| line.tricks.get(c).copied().unwrap_or(0) == 0)
        || variant == variant::SEQUENCE_FLIP && !line.flipped
    {
        Gate::WrongTrickType
    } else {
        Gate::Scored
    }
}

/// setup_round `UseSequence` (@651-686): the rounds whose banked lines score. Grind_Length and Speed score their own
/// completion messages, the air rounds ([`air_contest`]) each landed air.
pub fn uses_sequence(v: i32) -> bool {
    matches!(v, variant::SEQUENCE | variant::BEST_LINE | variant::SEQUENCE_FLIP | variant::AIR_ONLY | variant::GRIND_ONLY)
        || variant_category(v).is_some()
}

/// setup_round `AirContest` (@566-605): Air_Distance .. Air_Time score every clean air (run_round.aircompleted).
pub fn air_contest(v: i32) -> bool {
    (variant::AIR_DISTANCE..=variant::AIR_TIME).contains(&v)
}

/// The last landed air: the score state's completed-air record (P+0x2648..0x2674, valid at P+0x3932), the air
/// collector's measurements snapshotted by 82DA8360 when the air ends.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CompletedAir {
    /// Air collector updates (+0x930, one per unsuspended update).
    pub ticks: u32,
    /// Takeoff to landing with the height left out (+0x318).
    pub horizontal_distance: f32,
    /// Peak height above the takeoff (+0x31C).
    pub height: f32,
    /// Seconds with a grab as the current trick (+0x328).
    pub grab_time: f32,
    /// Signed half turns of spin (+0x928).
    pub spin_half_turns: i32,
    /// Signed body flips (+0x92C).
    pub flips: i32,
    /// Height over the takeoff at the end, below 0 for a drop (+0x320).
    pub rise: f32,
    /// Distance flown over grass and over stairs (+0xD0, +0x100).
    pub grass_gap: f32,
    pub stair_gap: f32,
}

impl CompletedAir {
    /// GetCompletedAirTime (8283D0D0): ticks times 1/60 (0x820849C8).
    pub fn time(&self) -> f32 {
        self.ticks as f32 * f32::from_bits(0x3C88_8889)
    }

    /// GetCompletedAirDegreesOfSpin (8283CF28).
    pub fn degrees_of_spin(&self) -> f32 {
        (self.spin_half_turns * 180) as f32
    }
}

/// run_round.aircompleted: the points of one clean air in an air round, by variant (None outside the air rounds).
pub fn air_points(v: i32, air: &CompletedAir) -> Option<f32> {
    match v {
        variant::AIR_DISTANCE => Some(air.horizontal_distance),
        variant::AIR_GRAB_TIME => Some(air.grab_time),
        variant::AIR_HEIGHT => Some(air.height),
        variant::AIR_SPIN => Some(air.degrees_of_spin().abs()),
        variant::AIR_TIME => Some(air.time()),
        _ => None,
    }
}

/// run_round.grindcompleted: a Grind_Length round scores each counted grind's length (`M.GrindLength`), zeroed out of
/// the boundary (no spot volume gate).
pub fn grind_points(gates: &Gates, length: f32) -> (f32, Gate) {
    if gates.in_boundary { (length, Gate::Scored) } else { (0.0, Gate::OutOfBounds) }
}

/// The wrong-type warning's announcer modifier per variant (@233-289, PlayAnnouncerSpeech(307, n)): 2 for the air
/// rounds, 3 grab, 4 grind, 5 spin, else 1.
pub fn wrong_type_modifier(v: i32) -> u32 {
    match v {
        variant::AIR_DISTANCE | variant::AIR_GRAB_TIME | variant::AIR_ONLY | variant::AIR_TIME => 2,
        variant::SEQUENCE_GRAB => 3,
        variant::SEQUENCE_GRIND => 4,
        variant::AIR_SPIN => 5,
        _ => 1,
    }
}

/// The local player's wrong trick counter (@215-299; NumWrongTricksToWarn 3 from setup_code).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WrongTricks {
    pub count: u32,
    pub warn_at: u32,
}

impl Default for WrongTricks {
    fn default() -> Self {
        Self { count: 0, warn_at: 3 }
    }
}

impl WrongTricks {
    /// After the player's line: true when the warning shows now (central message + speech line 307).
    pub fn line(&mut self, gate: Gate, points: f32) -> bool {
        if gate == Gate::WrongTrickType {
            self.count += 1;
            if self.count >= self.warn_at {
                self.count = 0;
                return true;
            }
        } else if points > 0.0 {
            self.count = 0;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn air_rounds_score_each_air_by_their_measure_and_skip_lines() {
        let air = CompletedAir { ticks: 90, horizontal_distance: 7.5, height: 2.25, grab_time: 0.8, spin_half_turns: -3, flips: 1, ..Default::default() };
        assert_eq!(air_points(variant::AIR_DISTANCE, &air), Some(7.5));
        assert_eq!(air_points(variant::AIR_GRAB_TIME, &air), Some(0.8));
        assert_eq!(air_points(variant::AIR_HEIGHT, &air), Some(2.25));
        assert_eq!(air_points(variant::AIR_SPIN, &air), Some(540.0));
        assert!((air_points(variant::AIR_TIME, &air).unwrap() - 1.5).abs() < 1e-5);
        assert_eq!(air_points(variant::AIR_ONLY, &air), None);
        assert!((9..=13).all(air_contest) && !air_contest(variant::AIR_ONLY) && !air_contest(variant::SEQUENCE));
        assert!([0, 1, 2, 3, 4, 5, 6, 14, 15, 16].into_iter().all(uses_sequence));
        assert!(!(7..=13).any(uses_sequence));
    }

    #[test]
    fn a_grind_length_round_scores_the_grind_inside_the_boundary_only() {
        let mut g = Gates { hit_spot: false, ..Gates::default() };
        assert_eq!(grind_points(&g, 12.5), (12.5, Gate::Scored), "no spot volume gate");
        g.boundary(false);
        assert_eq!(grind_points(&g, 12.5), (0.0, Gate::OutOfBounds));
    }

    #[test]
    fn line_gates_follow_the_contest_graph() {
        let mut g = Gates::default();
        let mut tricks = [0u16; 14];
        fn line(t: &[u16; 14], flipped: bool) -> LineFacts<'_> {
            LineFacts { tricks: &t[..], flipped }
        }
        assert_eq!(gate_line(variant::SEQUENCE, 0, &g, line(&tricks, false)), Gate::Scored);
        // A round with spot volumes: the line must start in one or enter one.
        assert_eq!(gate_line(variant::SEQUENCE, 1, &g, line(&tricks, false)), Gate::NoSpotVolume);
        g.enter_spot();
        g.exit_spot();
        assert_eq!(gate_line(variant::SEQUENCE, 1, &g, line(&tricks, false)), Gate::Scored, "entered during the line");
        g.sequence_begin(variant::SEQUENCE);
        assert_eq!(gate_line(variant::SEQUENCE, 1, &g, line(&tricks, false)), Gate::NoSpotVolume, "next line began outside");
        g.enter_spot();
        g.sequence_begin(variant::SEQUENCE);
        assert!(g.hit_spot, "began inside");
        // Trick type rounds.
        assert_eq!(gate_line(variant::SEQUENCE_GRAB, 1, &g, line(&tricks, false)), Gate::WrongTrickType);
        tricks[4] = 1;
        assert_eq!(gate_line(variant::SEQUENCE_GRAB, 1, &g, line(&tricks, false)), Gate::Scored);
        assert_eq!(gate_line(variant::SEQUENCE_FLIP, 1, &g, line(&tricks, false)), Gate::WrongTrickType);
        assert_eq!(gate_line(variant::SEQUENCE_FLIP, 1, &g, line(&tricks, true)), Gate::Scored);
        // Out of bounds wins over every other gate.
        g.boundary(false);
        assert_eq!(gate_line(variant::SEQUENCE_FLIP, 1, &g, line(&tricks, false)), Gate::OutOfBounds);
    }

    #[test]
    fn three_wrong_lines_warn_and_a_scoring_line_resets() {
        let mut w = WrongTricks::default();
        assert!(!w.line(Gate::WrongTrickType, 0.0));
        assert!(!w.line(Gate::Scored, 120.0), "a scoring line resets the count");
        assert!(!w.line(Gate::WrongTrickType, 0.0));
        assert!(!w.line(Gate::WrongTrickType, 0.0));
        assert!(w.line(Gate::WrongTrickType, 0.0), "the third in a row warns");
        assert_eq!(w.count, 0);
        assert!(!w.line(Gate::OutOfBounds, 0.0) && w.count == 0, "other gates leave the count");
        assert_eq!((wrong_type_modifier(variant::SEQUENCE_GRAB), wrong_type_modifier(variant::AIR_TIME), wrong_type_modifier(variant::SEQUENCE)), (3, 2, 1));
    }

    fn round(run_type: RunType) -> Round {
        Round { round_time: 2.0, run_type, cumulative: false, cumulative_min: 0.0, ai_adjustment: 1.0, demo_target: None, out_of_bounds_reposition: None, restart_on_bail: false }
    }

    fn run_until(run: &mut ContestRun, state: State) -> Vec<Command> {
        let mut out = Vec::new();
        for _ in 0..10_000 {
            if run.state() == state {
                return out;
            }
            out.extend(run.tick());
        }
        panic!("never reached {state:?}");
    }

    #[test]
    fn place_points_give_n_minus_i_and_ties_keep_the_higher_points() {
        let mut run = ContestRun::new(Params::new(vec![round(RunType::Normal)], 3));
        run.start();
        run_until(&mut run, State::RunRound);
        for (c, p) in [(0, 500.0), (1, 900.0), (2, 500.0), (3, 100.0)] {
            run.handle(Event::Score { competitor: c, points: p });
        }
        run_until(&mut run, State::Results);
        assert_eq!(run.totals(), [2, 3, 2, 0]);
    }

    fn play_team_round(run: &mut ContestRun, scores: &[(usize, f32)]) {
        run_until(run, State::RunRound);
        for &(c, p) in scores {
            run.handle(Event::Score { competitor: c, points: p });
        }
        run_until(run, State::Results);
        run.handle(Event::Continue);
    }

    #[test]
    fn team_rows_score_by_team_give_the_leading_team_a_point_and_win_only_when_ahead() {
        let mut p = Params::new(vec![round(RunType::Normal); 3], 3);
        p.teams = true;
        let mut run = ContestRun::new(p);
        run.start();
        assert_eq!((0..4).map(|c| run.team_of(c)).collect::<Vec<_>>(), [0, 0, 1, 1]);
        run_until(&mut run, State::RunRound);
        run.handle(Event::Score { competitor: 0, points: 300.0 });
        run.handle(Event::Score { competitor: 2, points: 400.0 });
        assert_eq!((run.team_round_scores(), run.team_leader()), ([300.0, 400.0], Some(1)));
        run.handle(Event::Score { competitor: 1, points: 100.0 });
        assert_eq!(run.team_leader(), None, "level teams: nobody leads");
        run_until(&mut run, State::Results);
        assert_eq!((run.team_totals(), run.totals()), ([0, 0], &[0u32; 4][..]), "a tied round gives no point, no place points");
        run.handle(Event::Continue);
        play_team_round(&mut run, &[(1, 500.0), (3, 200.0)]);
        play_team_round(&mut run, &[(2, 50.0)]);
        assert_eq!(run.team_totals(), [1, 1]);
        assert_eq!(run.state(), State::EndOptions);
        assert!(matches!(run.handle(Event::Continue).last(), Some(Command::Complete(Completion::Abandoned))), "a tie loses");
    }

    /// contest_shared countdown.stateenter@0-30: a team row's round 1 shows the team banner and starts
    /// TeamIntroductionTimerID, skipping HUD2.StartCountdown (goto 103); the Countdown music still plays @187;
    /// timerexpired@0-13 then starts the HUD countdown. Later rounds count down at once.
    #[test]
    fn a_team_rows_first_countdown_waits_for_the_team_banner() {
        let mut p = Params::new(vec![round(RunType::Normal); 2], 3);
        p.teams = true;
        let mut run = ContestRun::new(p);
        let banner = Timers::ticks(3.0);
        assert_eq!(run.start()[2..], [Command::TeamBanner { ticks: banner }, Command::MusicTrigger(0)]);
        assert_eq!(run.countdown_hud_ticks(), None);
        let mut out = Vec::new();
        for _ in 0..=banner {
            out.extend(run.tick());
        }
        assert_eq!(out, [Command::StartCountdownHud { ticks: Timers::ticks(3.0) }]);
        assert_eq!(run.state(), State::Countdown);
        play_team_round(&mut run, &[(0, 10.0)]);
        let next = run_until(&mut run, State::Countdown);
        assert!(next.contains(&Command::StartCountdownHud { ticks: Timers::ticks(3.0) }), "{next:?}");
        assert!(!next.iter().any(|c| matches!(c, Command::TeamBanner { .. })));
    }

    #[test]
    fn the_best_score_counts_unless_cumulative_and_ai_scores_take_the_adjustment() {
        let mut r = round(RunType::Normal);
        r.ai_adjustment = 0.5;
        let mut run = ContestRun::new(Params::new(vec![r], 1));
        run.start();
        run_until(&mut run, State::RunRound);
        run.handle(Event::Score { competitor: 0, points: 300.0 });
        run.handle(Event::Score { competitor: 0, points: 200.0 });
        run.handle(Event::Score { competitor: 1, points: 800.0 });
        assert_eq!(run.round_scores(), [300.0, 400.0]);
        let mut r = round(RunType::Normal);
        (r.cumulative, r.cumulative_min) = (true, 100.0);
        let mut run = ContestRun::new(Params::new(vec![r], 1));
        run.start();
        run_until(&mut run, State::RunRound);
        for p in [300.0, 50.0, 200.0] {
            run.handle(Event::Score { competitor: 0, points: p });
        }
        assert_eq!(run.round_scores()[0], 500.0);
    }

    #[test]
    fn a_tie_for_the_top_total_wins_and_the_music_follows_the_rounds() {
        let mut run = ContestRun::new(Params::new(vec![round(RunType::Normal), round(RunType::Normal)], 1));
        let mut music = Vec::new();
        let take = |cmds: Vec<Command>, music: &mut Vec<u8>| {
            music.extend(cmds.into_iter().filter_map(|c| if let Command::MusicTrigger(m) = c { Some(m) } else { None }));
        };
        take(run.start(), &mut music);
        for (player, ai) in [(900.0, 100.0), (100.0, 900.0)] {
            take(run_until(&mut run, State::RunRound), &mut music);
            run.handle(Event::Score { competitor: 0, points: player });
            run.handle(Event::Score { competitor: 1, points: ai });
            take(run_until(&mut run, State::Results), &mut music);
            take(run.handle(Event::Continue), &mut music);
        }
        assert_eq!(run.totals(), [1, 1]);
        assert_eq!(run.state(), State::EndOptions);
        assert_eq!(music, [0, 1, 7, 0, 1, 7, 8], "the round timer (2 s) is shorter than the audio end lead (3 s)");
        assert_eq!(run.handle(Event::Continue), [Command::Complete(Completion::Owned)]);
    }

    /// contest_shared setup_round@508 teleports before the leaderboard @789; countdown@102 starts the HUD countdown
    /// before the Countdown music @187; end_challenge plays Win / Lose with no central message.
    #[test]
    fn setup_teleports_before_the_scores_the_countdown_hud_leads_the_music_and_the_end_has_no_banner() {
        let mut run = ContestRun::new(Params::new(vec![round(RunType::Normal)], 1));
        assert_eq!(run.start(), [Command::TeleportToStart { round: 1 }, Command::Scores { round: vec![0.0; 2], total: vec![0; 2] },
            Command::StartCountdownHud { ticks: Timers::ticks(3.0) }, Command::MusicTrigger(0)]);
        run_until(&mut run, State::RunRound);
        run.handle(Event::Score { competitor: 0, points: 10.0 });
        run_until(&mut run, State::Results);
        assert_eq!(run.handle(Event::Continue), [Command::MusicTrigger(8), Command::EndOptions { won: true }]);
    }

    #[test]
    fn solo_runs_keep_the_best_run_and_ai_roll_once() {
        let mut p = Params::new(vec![round(RunType::SoloRun { runs: 2, ai_min: 100.0, ai_max: 100.0 })], 1);
        p.seed = 7;
        let mut run = ContestRun::new(p);
        run.start();
        assert_eq!(run.round_scores(), [0.0, 100.0]);
        run_until(&mut run, State::RunRound);
        run.handle(Event::Score { competitor: 0, points: 300.0 });
        run.tick();
        let mut runs = 1;
        for _ in 0..10_000 {
            if run.state() == State::Results {
                break;
            }
            for c in run.tick() {
                if let Command::RoundStart { run: r, .. } = c {
                    runs = r;
                    assert_eq!(run.round_scores()[0], 0.0, "each run starts at 0");
                    run.handle(Event::Score { competitor: 0, points: 50.0 });
                }
            }
        }
        assert_eq!((runs, run.round_scores()[0], run.totals()), (2, 300.0, &[1, 0][..]));
    }

    #[test]
    fn a_timed_run_scores_zero_when_time_runs_out_and_a_demo_below_target_fails() {
        let mut run = ContestRun::new(Params::new(vec![round(RunType::TimedRunSingle)], 0));
        run.start();
        run_until(&mut run, State::RunRound);
        run.handle(Event::Score { competitor: 0, points: 500.0 });
        run_until(&mut run, State::Results);
        assert_eq!(run.round_scores(), [0.0]);
        let mut r = round(RunType::Normal);
        r.demo_target = Some(1000.0);
        let mut p = Params::new(vec![r, round(RunType::Normal)], 0);
        p.demo = true;
        let mut run = ContestRun::new(p);
        run.start();
        run_until(&mut run, State::RunRound);
        run.handle(Event::Score { competitor: 0, points: 400.0 });
        run_until(&mut run, State::Results);
        let out = run.handle(Event::Continue);
        assert!(out.contains(&Command::MusicTrigger(9)) && out.contains(&Command::EndOptions { won: false }), "{out:?}");
    }

    /// A SoloRun run ends with the 2 s pause (the last too), the next run goes through the countdown again, and the
    /// round ends with no second RoundStop.
    #[test]
    fn solo_runs_pause_after_every_run_and_count_down_again() {
        let mut run = ContestRun::new(Params::new(vec![round(RunType::SoloRun { runs: 2, ai_min: 0.0, ai_max: 0.0 })], 0));
        run.start();
        let mut log = Vec::new();
        for _ in 0..20_000 {
            if run.state() == State::Results {
                break;
            }
            log.extend(run.tick());
        }
        let kinds: Vec<&str> = log.iter().filter_map(|c| match c {
            Command::RoundStart { .. } => Some("start"),
            Command::RoundStop => Some("stop"),
            Command::StartCountdownHud { .. } => Some("countdown"),
            Command::TeleportToStart { .. } => Some("teleport"),
            Command::RoundResults { .. } => Some("results"),
            _ => None,
        }).collect();
        assert_eq!(kinds, ["start", "stop", "teleport", "countdown", "start", "stop", "results"]);
    }

    /// A line that does not raise a best-score round leaves the leaderboard alone.
    #[test]
    fn a_line_below_the_best_sends_no_scores() {
        let mut run = ContestRun::new(Params::new(vec![round(RunType::Normal)], 0));
        run.start();
        run_until(&mut run, State::RunRound);
        assert_eq!(run.handle(Event::Score { competitor: 0, points: 300.0 }).len(), 1);
        assert!(run.handle(Event::Score { competitor: 0, points: 200.0 }).is_empty());
    }

    /// cleanup_round waits the FadeOut effect (0.3 s) and FadeOutTimerID (0.2 s) before the next setup_round.
    #[test]
    fn the_next_round_sets_up_half_a_second_after_the_results() {
        let wait = |fade: Option<f32>| {
            let mut p = Params::new(vec![round(RunType::Normal), round(RunType::Normal)], 0);
            if let Some(f) = fade {
                p.cleanup_fade = f;
            }
            let mut run = ContestRun::new(p);
            run.start();
            run_until(&mut run, State::Results);
            run.handle(Event::Continue);
            let mut ticks = 0;
            while !run.tick().contains(&Command::TeleportToStart { round: 2 }) {
                ticks += 1;
                assert!(ticks < 1000);
            }
            ticks
        };
        assert_eq!(wait(None) - wait(Some(0.3)), Timers::ticks(0.2), "the 0.2 s timer after the 0.3 s fade");
    }

    /// Spot volumes and line starts are the host's gates (and the graph's messages): the run sends nothing for them.
    #[test]
    fn spot_volume_and_sequence_begin_events_leave_the_run_alone() {
        let mut run = ContestRun::new(Params::new(vec![round(RunType::Normal)], 1));
        run.start();
        run_until(&mut run, State::RunRound);
        let before = run.clone();
        assert!(run.handle(Event::SpotVolume { competitor: 0, index: 0, inside: true }).is_empty());
        assert!(run.handle(Event::SequenceBegin { competitor: 1 }).is_empty());
        assert_eq!((run.state(), run.round_scores()), (before.state(), before.round_scores()));
    }

    /// aircompleted / grindcompleted end in UpdateScore (@141 / @49) with the gated measure: the same as a line's score,
    /// a lower one later sends no Scores.
    #[test]
    fn airs_and_grinds_score_their_gated_points() {
        let mut run = ContestRun::new(Params::new(vec![round(RunType::Normal)], 1));
        run.start();
        run_until(&mut run, State::RunRound);
        let air = CompletedAir { height: 2.5, ..Default::default() };
        assert_eq!(run.handle(Event::Air { competitor: 0, points: 2.5, air }), vec![Command::Scores { round: vec![2.5, 0.0], total: vec![0, 0] }]);
        assert!(run.handle(Event::Air { competitor: 0, points: 1.0, air }).is_empty());
        assert_eq!(run.handle(Event::Grind { competitor: 1, points: 4.0, length: 4.0 }), vec![Command::Scores { round: vec![2.5, 4.0], total: vec![0, 0] }]);
    }

    /// triggerexitcollision@11-26 with RoundBoundary arms Competitor.outOfBoundsTimerID (AudioOutOfBoundsWarningTime + 3);
    /// at its end timerexpired@481-500 repositions that competitor; coming back in first removes it (@13-29). Graph
    /// state run_round: vert_indu_03 round 2, whose spot volume is its round boundary, showed it.
    #[test]
    fn a_competitor_out_of_bounds_too_long_goes_back_to_the_start() {
        let mut r = round(RunType::Normal);
        r.round_time = 30.0;
        r.out_of_bounds_reposition = Some(4.0);
        let mut run = ContestRun::new(Params::new(vec![r], 1));
        run.start();
        run_until(&mut run, State::RunRound);
        assert!(run.handle(Event::Boundary { competitor: 1, inside: false }).is_empty());
        for _ in 0..Timers::ticks(2.0) {
            assert!(run.tick().is_empty());
        }
        run.handle(Event::Boundary { competitor: 1, inside: true });
        run.handle(Event::Boundary { competitor: 0, inside: false });
        let mut ticks = 0;
        let out = loop {
            ticks += 1;
            let out = run.tick();
            if !out.is_empty() {
                break out;
            }
        };
        assert_eq!(out, vec![Command::Reposition { competitor: 0 }]);
        assert!((Timers::ticks(4.0) - 1..=Timers::ticks(4.0) + 1).contains(&ticks), "{ticks}");
        assert_eq!(run.state(), State::RunRound);
        // Once: nothing more while the player stays out past the 5 s OOB static (warning time 1 s + 5 s).
        for _ in 0..Timers::ticks(3.0) {
            assert!(run.tick().is_empty());
        }
    }

    /// wipeoutover@48-122: in a round with RestartLastChanceVolume the player goes back to the start after every bail
    /// (setup_round@209-218); elsewhere a bail leaves them where they are.
    #[test]
    fn a_bail_puts_the_player_back_at_the_start_only_in_restart_rounds() {
        let mut r = round(RunType::Normal);
        r.round_time = 30.0;
        r.restart_on_bail = true;
        let mut run = ContestRun::new(Params::new(vec![r.clone()], 1));
        assert!(run.handle(Event::WipeoutOver { competitor: 0 }).is_empty(), "not while the round is not running");
        run.start();
        run_until(&mut run, State::RunRound);
        assert!(run.handle(Event::Wipeout { competitor: 0 }).is_empty());
        assert_eq!(run.handle(Event::WipeoutOver { competitor: 0 }), vec![Command::Reposition { competitor: 0 }]);
        assert_eq!(run.handle(Event::WipeoutOver { competitor: 0 }), vec![Command::Reposition { competitor: 0 }], "every bail");
        assert!(run.handle(Event::WipeoutOver { competitor: 1 }).is_empty(), "riders respawn through the AI");
        r.restart_on_bail = false;
        let mut run = ContestRun::new(Params::new(vec![r], 1));
        run.start();
        run_until(&mut run, State::RunRound);
        assert!(run.handle(Event::WipeoutOver { competitor: 0 }).is_empty());
    }
    #[test]
    fn the_pause_menus_restart_begins_the_contest_again() {
        let mut run = ContestRun::new(Params::new(vec![round(RunType::Normal), round(RunType::Normal)], 1));
        let first = run.start();
        run_until(&mut run, State::RunRound);
        run.handle(Event::Score { competitor: 0, points: 500.0 });
        let out = run.handle(Event::RestartChallenge);
        assert_eq!(out[0], Command::RoundStop);
        assert_eq!(out[1..], first[..]);
        run.handle(Event::Abandon);
        assert!(run.handle(Event::RestartChallenge).is_empty(), "nothing left to restart");
    }
}
