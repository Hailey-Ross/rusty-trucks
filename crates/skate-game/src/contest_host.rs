//! Contests in play (street / vert contests, demos), player first: a contest from `private/challenges.json` `contests`
//! runs through `skate_core::challenges::contest_run`. Start: the sign-up prompt at the contest's sign-up sphere
//! (challenges.rs), or `SKATE_CONTEST=<id>` on that contest's map. Details: docs/hails-additions/42-challenges.md#contests
use bevy::prelude::*;
use serde::Deserialize;
use crate::hud_challenge::{ChallengeHudState, Component, LeaderboardHud, LeaderboardRow, LEADERBOARD_NO_VARIANT,
    LEADERBOARD_RANK_NAME_FLOATSCORE, LEADERBOARD_RANK_NAME_SCORE};
use skate_core::challenges::contest_run::{Command, ContestRun, Event, Params, Round, RunType, State};
use skate_core::challenges::timers::TICKS_PER_SECOND;

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct ContestRound {
    #[serde(default)]
    pub run_type: i32,
    /// eContestType (the round's scorer: Sequence 0 .. Grind_Only 16).
    #[serde(default)]
    pub variant: i32,
    #[serde(default)]
    pub round_time: i32,
    #[serde(default = "one")]
    pub ai_adjustment: f32,
    #[serde(default)]
    pub cumulative: bool,
    #[serde(default)]
    pub cumulative_min: i32,
    #[serde(default = "one_i")]
    pub solo_runs: i32,
    #[serde(default)]
    pub solo_ai_min: i32,
    #[serde(default)]
    pub solo_ai_max: i32,
    #[serde(default)]
    pub demo_target: Option<i32>,
    #[serde(default)]
    pub start: Option<String>,
    #[serde(default)]
    pub start_matrix: Option<[[f32; 4]; 4]>,
    /// Competitor n's start (child n of the start locator; the player is 0): setup_round's
    /// AI.RepositionAI(id, StartLocation, id).
    #[serde(default)]
    pub start_slots: Vec<[[f32; 4]; 4]>,
    /// ResultsScreenHALIDCol1..3: the results tables' column titles.
    #[serde(default)]
    pub result_columns: Vec<String>,
    /// The round's `Paths` (AI.FilterPaths): which lines its riders may take.
    #[serde(default)]
    pub ai_paths: RoundPathsJson,
    /// RoundBoundary (inBoundary) and SpotVolumes (hitSpotVol), with their shapes.
    #[serde(default)]
    pub boundary_volume: Option<crate::challenges::Volume>,
    #[serde(default)]
    pub spot_volume_shapes: Vec<crate::challenges::Volume>,
}

/// `ai_paths` as exported: `{names, all_paths, param}`, or a bare name list (exports before 2026-11-11, which did not
/// keep the FilterDisabled flag; taken as filter on).
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum RoundPathsJson {
    Full {
        #[serde(default)]
        names: Vec<String>,
        #[serde(default = "yes")]
        all_paths: bool,
        #[serde(default)]
        param: u32,
    },
    Names(Vec<String>),
}

impl Default for RoundPathsJson {
    fn default() -> Self {
        Self::Names(Vec::new())
    }
}

fn yes() -> bool {
    true
}

impl RoundPathsJson {
    pub(crate) fn paths(&self) -> skate_core::challenges::path_filter::RoundPaths {
        use skate_core::challenges::path_filter::RoundPaths;
        match self {
            Self::Full { names, all_paths, param } => RoundPaths { names: names.clone(), all_paths: *all_paths, param: *param },
            Self::Names(names) => RoundPaths { names: names.clone(), all_paths: names.is_empty(), param: 0 },
        }
    }
}

fn one() -> f32 {
    1.0
}
fn one_i() -> i32 {
    1
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Contest {
    pub id: String,
    #[serde(default)]
    pub map: Option<String>,
    #[serde(default)]
    pub demo: bool,
    /// Mission.GetTitle on the results dialog: the localized title from setup, else its text id.
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub title_id: Option<String>,
    #[serde(default)]
    pub competitors: Vec<crate::race_host::CompetitorRow>,
    #[serde(default)]
    pub music_playlist: Option<String>,
    #[serde(flatten)]
    pub sign_up: crate::challenges::SignUpFields,
    pub rounds: Vec<ContestRound>,
    /// C.OutroNIS: the scene a single player win plays (research b1078).
    #[serde(default)]
    pub outro_nis: Option<crate::challenge_objectives::SceneJson>,
    #[serde(default)]
    pub teams: TeamsRow,
}

/// A team row's fields (Teams, IsGVR, TeamNames; research b1080 §6, b1092).
#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct TeamsRow {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub gvr: bool,
    #[serde(default)]
    pub names: Vec<String>,
    /// IsGVR rows: the riders for a regular player, and for a goofy one (RaceCompetitors_Get 8256D970 reads one of
    /// these instead of Competitors by the player's stance setting; doc 42 "Team contests").
    #[serde(default)]
    pub competitors_regular: Vec<crate::race_host::CompetitorRow>,
    #[serde(default)]
    pub competitors_goofy: Vec<crate::race_host::CompetitorRow>,
}

/// The AI riders' rows: on a team row the player's team first (the player plus `competitors - 1` teammates,
/// slots 1 .. N/2), then the listed competitors (8256D970 reads the selection, then Competitors). On a Goofy vs
/// Regular row the teammates are the player's own stance list shuffled; on other rows slot k is joined teammate k,
/// else `ambient_skater_0<k+1>` (8256D4F0's two name tables, at most two slots; doc 42 "Team contests").
/// 8256D4F0's second table (83043F2C): who rides a slot no joined teammate fills.
pub(crate) const FILL_INS: [&str; 2] = ["ambient_skater_01", "ambient_skater_02"];

pub(crate) fn rider_rows(contest: &Contest, teammates: &[String], regular: bool, seed: u32) -> Vec<String> {
    let gvr = if regular { &contest.teams.competitors_regular } else { &contest.teams.competitors_goofy };
    let rows = if contest.teams.gvr && !gvr.is_empty() { gvr } else { &contest.competitors };
    let listed = rows.iter().map(|c| c.character.clone());
    if contest.demo {
        return Vec::new();
    }
    if !contest.teams.enabled {
        return listed.collect();
    }
    let mates = contest.competitors.len().saturating_sub(1);
    let own = if regular { &contest.teams.competitors_goofy } else { &contest.teams.competitors_regular };
    if contest.teams.gvr && !own.is_empty() {
        let mut order: Vec<usize> = (0..own.len().min(8)).collect();
        let mut state = seed | 1;
        skate_core::career_stats::shuffle(&mut order, &mut || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state
        });
        return order.iter().take(mates).map(|&i| own[i].character.clone()).chain(listed).collect();
    }
    (0..mates.min(FILL_INS.len())).map(|k| teammates.get(k).cloned().unwrap_or_else(|| FILL_INS[k].to_owned())).chain(listed).collect()
}

/// The two team names as leaderboard names (text ids or #literals): teams::names with the player's team name.
pub(crate) fn team_display_names(row: &TeamsRow, regular: bool, player_team: Option<&str>, pick: usize) -> [String; 2] {
    use skate_core::challenges::teams::{names, NameTexts, TeamName};
    names(row.gvr, regular, &row.names, pick, &NameTexts::default()).map(|n| match n {
        TeamName::Text(id) => id,
        TeamName::PlayerTeam => format!("#{}", player_team.unwrap_or_default()),
        TeamName::Literal(s) => if s.starts_with('#') { s } else { format!("#{s}") },
    })
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    contests: Vec<Contest>,
}

pub(crate) fn load(assets: &std::path::Path) -> Result<Vec<Contest>, String> {
    let path = assets.join("private/challenges.json");
    let file: File = serde_json::from_slice(&std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(file.contests)
}

/// The contest's values for the run (eRunType 0 normal, 1 SoloRun, 3 TimedRunSingle; 4 TimedRunMulti and 5 run as
/// normal rounds: NOT RETAIL YET).
pub(crate) fn params(contest: &Contest, seed: u32, riders: usize) -> Params {
    let rounds = contest.rounds.iter().map(|r| Round {
        round_time: r.round_time.max(1) as f32,
        run_type: match r.run_type {
            1 => RunType::SoloRun { runs: r.solo_runs.max(1) as u32, ai_min: r.solo_ai_min as f32, ai_max: r.solo_ai_max as f32 },
            3 => RunType::TimedRunSingle,
            _ => RunType::Normal,
        },
        cumulative: r.cumulative,
        cumulative_min: r.cumulative_min as f32,
        ai_adjustment: r.ai_adjustment,
        demo_target: r.demo_target.map(|t| t as f32),
    }).collect();
    let mut p = Params::new(rounds, if contest.demo { 0 } else { riders });
    p.demo = contest.demo;
    p.teams = contest.teams.enabled && !contest.demo;
    p.seed = seed;
    p
}

/// setup_round's UseIntScore (contest_shared setup_round.stateenter@742-785): Sequence and its trick types (0..6),
/// Air_Spin 12, Best_Line 14, Air_Only 15, Grind_Only 16 score in whole points (layout RankNameScore); the distance,
/// height, time, length and speed variants in floats (RankNameFloatscore). Enum values by the image's string order
/// (b877; the same order gives eRunType's values).
pub(crate) fn uses_int_score(variant: i32) -> bool {
    matches!(variant, 0..=6 | 12 | 14..=16)
}

/// The leaderboard rows' places: round score descending, a tie keeps the place above (end_round's PointSorter).
fn round_ranks(scores: &[f32]) -> Vec<i32> {
    scores.iter().map(|s| 1 + scores.iter().filter(|o| *o > s).count() as i32).collect()
}

/// The AI competitors' scores until AI riders exist. NOT RETAIL (retail's AI riders land their own tricks, native
/// code not read; research b1009 §8): one second before a normal round ends each AI scores the player's round score
/// times a seeded factor in this range. A mod can replace the range.
#[derive(Resource, Clone, Copy, Debug)]
pub(crate) struct AiScoreStandIn {
    pub min: f32,
    pub max: f32,
}

impl Default for AiScoreStandIn {
    fn default() -> Self {
        Self { min: 0.7, max: 1.3 }
    }
}

pub(crate) struct ContestState {
    pub contest: Contest,
    pub run: ContestRun,
    /// A team row's two team names (teams::names; text ids or #literals).
    team_names: Option<[String; 2]>,
    carry: f32,
    rng: u32,
    ai_scored: bool,
    /// The leaderboard names: the player's, then each competitor's look name id.
    names: Vec<String>,
    go_shown: f32,
    /// The AI competitors riding the contest's lines (none for a demo or without exported lines).
    ai: Option<crate::contest_ai_host::ContestAi>,
    /// The round results dialog is open (the run waits for its Continue).
    dialog_open: bool,
    dialog_seconds: f32,
    /// The win's OutroNIS is playing (the run waits for its end, b1078).
    outro: bool,
    /// Per competitor (player 0): run_round's volume state, reset at setup_round.
    gates: Vec<skate_core::challenges::contest_run::Gates>,
    /// Per competitor: inside the round boundary, and which spot volumes hold it (bit per volume), last tick.
    inside: Vec<(bool, u64)>,
    wrong: skate_core::challenges::contest_run::WrongTricks,
    player_sequence: bool,
}

#[derive(Resource, Default)]
pub(crate) struct Contests {
    pub contests: Vec<Contest>,
    loaded: bool,
    generation: Option<u64>,
    pub run: Option<ContestState>,
    /// Mission music triggers with the contest's playlist key (`game_audio::music_zones`).
    pub music: Vec<(u8, Option<String>)>,
    /// The last finished contest's result line (tests, the autopilot).
    pub result: Option<String>,
    pending: Vec<Command>,
}

impl Contests {
    /// The contests and demos on `map` with a sign-up sphere, for the sign-up prompt (challenges.rs).
    pub(crate) fn offers<'a>(&'a self, map: Option<&'a std::path::Path>) -> impl Iterator<Item = crate::challenges::Offer> + 'a {
        self.contests.iter().filter_map(move |c| c.sign_up.offer(&c.id, if c.demo { "demos" } else { "contests" }, c.map.as_deref(),
            c.title_id.as_ref(), c.title.as_ref(), map).map(|mut o| {
                o.team_size = (c.teams.enabled && !c.demo).then_some(c.competitors.len());
                o
            }))
    }
}

/// A new map: read the contests once, drop a run from the old map, start `SKATE_CONTEST` if it is on this one; a
/// sign-up (the prompt at the contest's sign-up sphere) starts its contest when nothing else runs.
fn arm(mut contests: ResMut<Contests>, config: Res<crate::config::Config>, map: Res<crate::map_transition::CurrentMap>,
    mut population: Option<ResMut<crate::living_world::PopulationState>>,
    mut signed: MessageReader<crate::challenges::ChallengeSignUp>, challenges: Option<Res<crate::challenges::Challenges>>,
    career: Option<Res<crate::career::CareerState>>, skater: Option<Res<crate::physics::SkaterRuntime>>) {
    let mut wanted = None;
    if contests.generation != Some(map.generation) {
        contests.generation = Some(map.generation);
        if !contests.loaded {
            contests.loaded = true;
            contests.contests = load(&config.asset_root).unwrap_or_else(|e| {
                info!("SKATE_CONTESTS none ({e})");
                Vec::new()
            });
        }
        if let Some(mut run) = contests.run.take() {
            info!("SKATE_CONTEST {} dropped by the map change", run.contest.id);
            if let (Some(ai), Some(pop)) = (run.ai.as_mut(), population.as_deref_mut()) {
                ai.remove(pop);
            }
        }
        wanted = std::env::var("SKATE_CONTEST").ok();
    }
    let busy = contests.run.is_some() || challenges.as_deref().is_some_and(|c| c.run.is_some() || c.tutorial.is_some());
    for s in signed.read().filter(|s| s.body == crate::trigger_volumes::PLAYER && contests.contests.iter().any(|c| c.id == s.challenge)) {
        if busy {
            info!("SKATE_CONTEST sign-up {} ignored: a challenge is running", s.challenge);
        } else {
            info!("SKATE_CONTEST sign-up {}", s.challenge);
            wanted.get_or_insert_with(|| s.challenge.clone());
        }
    }
    let Some(wanted) = wanted else { return };
    let Some(contest) = contests.contests.iter().find(|c| c.id == wanted).cloned() else {
        info!("SKATE_CONTEST {wanted} not found");
        return;
    };
    if contest.map.as_deref().is_some_and(|m| map.path.as_deref().is_some_and(|p| !crate::teleport_menu::same_map(p, m))) {
        info!("SKATE_CONTEST {wanted} is not on {}", map.name);
        return;
    }
    let seed = (map.generation as u32).wrapping_mul(2_654_435_761) | 1;
    let teammates: Vec<String> = career.as_deref().map(|c| c.career.team.teammates.iter().filter(|t| t.joined).map(|t| t.character.clone()).collect())
        .unwrap_or_default();
    let rows = rider_rows(&contest, &teammates, skater.as_deref().is_some_and(|s| s.animation.regular_stance()), seed);
    let mut run = ContestRun::new(params(&contest, seed, rows.len()));
    info!("SKATE_CONTEST start {} rounds={} ai={} demo={} teams={} riders={rows:?}", contest.id, contest.rounds.len(), rows.len(), contest.demo,
        contest.teams.enabled);
    let commands = run.start();
    let looks = crate::race_ai_host::looks(&config.asset_root);
    let mut names = vec![format!("#{}", crate::multiplayer::local_player_name(&config.asset_root))];
    names.extend(rows.iter().map(|c| looks.get(c).map_or_else(|| format!("#{c}"), |l| l.name_id.clone())));
    let ai = if contest.demo { None } else {
        crate::contest_ai_host::ContestAi::load_with(&config.asset_root, &contest.id, &rows, crate::race_ai_host::start_seed(map.generation),
            !contest.teams.enabled)
    };
    let n = rows.len() + 1;
    let team_names = (contest.teams.enabled && !contest.demo).then(|| {
        team_display_names(&contest.teams, skater.as_deref().is_some_and(|s| s.animation.regular_stance()),
            career.as_deref().map(|c| c.career.team.name.as_str()), seed as usize)
    });
    contests.run = Some(ContestState { contest, run, team_names, carry: 0.0, rng: seed, ai_scored: false, names, go_shown: 0.0, ai, dialog_open: false, dialog_seconds: 0.0, outro: false,
        gates: vec![Default::default(); n], inside: vec![(true, 0); n], wrong: Default::default(), player_sequence: false });
    contests.pending = commands;
}

impl Contests {
    /// The player is pinned at its start slot: setup_round pins every competitor, run_round unpins them and end_round
    /// pins them again until the contest's cleanup (contest_shared, b877).
    pub(crate) fn player_pinned(&self) -> bool {
        self.run.as_ref().is_some_and(|r| !matches!(r.run.state(), State::RunRound | State::EndChallenge | State::EndOptions | State::Complete))
    }

    fn take_pending(&mut self) -> Vec<Command> {
        std::mem::take(&mut self.pending)
    }
}

fn update(
    mut contests: ResMut<Contests>,
    challenges: Res<crate::challenges::Challenges>,
    mut skater: ResMut<crate::physics::SkaterRuntime>,
    stand_in: Res<AiScoreStandIn>,
    (mut npc_events, npc_transforms, mut central): (
        MessageReader<crate::living_world::npc_skaters::NpcSkaterEvent>,
        Query<&Transform, With<crate::living_world::npc_skaters::NpcSkater>>,
        MessageWriter<crate::hud_central::CentralMessage>,
    ),
    mut hud: ResMut<ChallengeHudState>,
    mut end_dialog: Option<ResMut<crate::end_dialog_host::EndDialogScreen>>,
    mut autopilot: Option<ResMut<crate::autopilot::Autopilot>>,
    time: Res<Time>,
    (mut population, index, mut clocks, mut commands_ecs): (
        Option<ResMut<crate::living_world::PopulationState>>,
        Option<Res<crate::living_world::npc_skaters::NpcSkaterIndex>>,
        Query<&mut crate::living_world::npc_skaters::NpcRaceClock>,
        Commands,
    ),
    (mut career, presenter): (MessageWriter<crate::career::ChallengeResult>, Option<Res<crate::presentation_run::Presenter>>),
) {
    let mut commands = contests.take_pending();
    let Some(state) = contests.run.as_mut() else { return };
    // The outro's end (NISMan_Complete -> cMsgNISChallengeNotify, b1078 / b1084): played out or skipped alike, the
    // single player handler goes on to cleanup_challenge, so the contest completes without the end dialog.
    if state.outro {
        match presenter.as_deref().and_then(|p| p.nis.lock().ok().map(|h| h.finished)) {
            Some(false) => return,
            _ => {
                state.outro = false;
                info!("SKATE_CONTEST {} outro ended", state.contest.id);
                commands.extend(state.run.handle(Event::Continue));
            }
        }
    }
    if state.dialog_open {
        use skate_core::challenges::end_dialog::Action;
        state.dialog_seconds += time.delta_secs();
        // The autopilot has no pad: it continues for the player after a short look (ours, test runs).
        if autopilot.as_ref().is_some_and(|a| a.requested) && state.dialog_seconds > AUTOPILOT_DIALOG_SECONDS {
            if let Some(d) = end_dialog.as_deref_mut().filter(|d| d.choice.is_none() && d.open) {
                info!("SKATE_CONTEST {} round results: the autopilot continues", state.contest.id);
                d.choice = Some(Action::Continue);
                d.open = false;
            }
        }
        match end_dialog.as_deref_mut() {
            Some(d) => {
                let event = match d.choice.take() {
                    Some(Action::Continue) => Some(Event::Continue),
                    Some(Action::Retry { .. }) => Some(Event::Retry),
                    _ => None,
                };
                if let Some(event) = event {
                    (d.results, d.other) = (None, None);
                    state.dialog_open = false;
                    commands.extend(state.run.handle(event));
                }
            }
            None => state.dialog_open = false,
        }
    }
    // run_round's volume and sequence handlers, then sequencecomplete with its gates (b1009 §2): every competitor's
    // banked line (the player's from the scoring runtime, a rider's own NpcSkaterEvent) is gated, then
    // UpdateScore(CIndex, points) (the run applies AIScoreAdjustment). A bailed line scores nothing.
    use crate::living_world::npc_skaters::NpcSkaterEvent;
    use skate_core::challenges::contest_run::{air_contest, air_points, gate_line, grind_points, uses_sequence, variant as kind, wrong_type_modifier, Gate, LineFacts};
    let round = state.contest.rounds.get(state.run.round().saturating_sub(1));
    let variant = round.map_or(0, |r| r.variant);
    let running = state.run.state() == State::RunRound;
    let npc_list: Vec<NpcSkaterEvent> = npc_events.read().cloned().collect();
    let rider_of = |state: &ContestState, id| state.ai.as_ref().and_then(|ai| ai.riders.iter().find(|r| r.npc == Some(id))).map(|r| r.id as usize);
    // Positions (hips height; [inferred]: retail tests the skater's own trigger body): the player, then each rider.
    let mut points: Vec<Option<[f32; 3]>> = vec![None; state.gates.len()];
    if let Some(p) = points.get_mut(0) {
        *p = Some(crate::trigger_volumes::player_points(&skater)[2]);
    }
    if let (Some(ai), Some(index)) = (state.ai.as_ref(), index.as_deref()) {
        for r in &ai.riders {
            let at = r.npc.and_then(|id| index.0.get(&id)).and_then(|e| npc_transforms.get(*e).ok()).map(|t| t.translation);
            if let (Some(t), Some(p)) = (at, points.get_mut(r.id as usize)) {
                *p = Some([t.x, t.y + 1.0, t.z]);
            }
        }
    }
    if let (true, Some(round)) = (running, round) {
        let boundary = round.boundary_volume.as_ref().map(|v| v.volume.shape.oriented_box());
        let spots: Vec<_> = round.spot_volume_shapes.iter().map(|v| v.volume.shape.oriented_box()).collect();
        for (c, at) in points.iter().enumerate() {
            let Some(at) = *at else { continue };
            let (was_in, was_mask) = state.inside[c];
            if let Some(b) = &boundary {
                let now_in = b.contains_point(at);
                if now_in != was_in {
                    state.gates[c].boundary(now_in);
                    if c == 0 {
                        info!("SKATE_CONTEST player {} the round boundary", if now_in { "entered" } else { "left" });
                    }
                }
                state.inside[c].0 = now_in;
            }
            let mut mask = 0u64;
            for (i, s) in spots.iter().enumerate().take(64) {
                if s.contains_point(at) {
                    mask |= 1 << i;
                }
            }
            if variant != skate_core::challenges::contest_run::variant::BEST_LINE {
                for _ in 0..(mask & !was_mask).count_ones() {
                    state.gates[c].enter_spot();
                }
                for _ in 0..(was_mask & !mask).count_ones() {
                    state.gates[c].exit_spot();
                }
            }
            state.inside[c].1 = mask;
        }
    }
    // sequencebegin: the player's scoring runtime opening a sequence, a rider's SequenceBegin.
    let player_active = skater.scoring.sequence_active();
    if running && player_active && !state.player_sequence {
        state.gates[0].sequence_begin(variant);
    }
    state.player_sequence = player_active;
    // The lines: (competitor, points, tricks, flipped).
    for e in &npc_list {
        if let NpcSkaterEvent::SequenceBegin { id } = e
            && running
            && let Some(c) = rider_of(state, *id).filter(|c| *c < state.gates.len())
        {
            state.gates[c].sequence_begin(variant);
        }
    }
    let lines = frame_lines(&challenges.banked_this_frame, &npc_list, |id| rider_of(state, id));
    let spot_count = round.map_or(0, |r| r.spot_volume_shapes.len());
    // run_round.sequencecomplete scores lines only with UseSequence. NOT RETAIL YET: Speed (8) still scores lines (its
    // own handler is not ported).
    let lines: Vec<_> = if uses_sequence(variant) || variant == kind::SPEED { lines } else { Vec::new() };
    for (c, raw, tricks, flipped) in lines {
        let gates = state.gates.get(c).copied().unwrap_or_default();
        let gate = gate_line(variant, spot_count, &gates, LineFacts { tricks: &tricks[..], flipped });
        let points = if gate == Gate::Scored { raw } else { 0.0 };
        if c == 0 && running && state.wrong.line(gate, points) {
            info!("SKATE_CONTEST wrong trick type warning (ID_CONTEST_WRONG_TYPE, speech 307 modifier {})", wrong_type_modifier(variant));
            // The message takes the text id alone (default style, no format strings). NOT RETAIL YET: announcer line
            // 307 with the variant's modifier (PlayAnnouncerSpeech arg 2) is not played.
            central.write(crate::hud_central::CentralMessage::modified("ID_CONTEST_WRONG_TYPE"));
        }
        if c > 0 || gate != Gate::Scored {
            info!("SKATE_CONTEST competitor {c} line {raw} -> {points} ({gate:?})");
        }
        commands.extend(state.run.handle(Event::Score { competitor: c, points }));
    }
    // run_round.grindcompleted / aircompleted: every competitor's counted grinds (Grind_Length) and clean airs (the air
    // rounds) score by their measure after that competitor's gates: the player's, and each riding rider's own.
    let (grinds, airs) = frame_moves(skater.physical_state_id() != 300, &challenges.grinds_this_frame, &challenges.airs_this_frame,
        &npc_list, |id| rider_of(state, id));
    if variant == kind::GRIND_LENGTH {
        for (c, length) in grinds {
            let gates = state.gates.get(c).copied().unwrap_or_default();
            let (points, gate) = grind_points(&gates, length);
            info!("SKATE_CONTEST competitor {c} grind {length} -> {points} ({gate:?})");
            commands.extend(state.run.handle(Event::Score { competitor: c, points }));
        }
    }
    if air_contest(variant) {
        for (c, air) in airs {
            let gates = state.gates.get(c).copied().unwrap_or_default();
            let raw = air_points(variant, &air).unwrap_or(0.0);
            let gate = gate_line(variant, spot_count, &gates, LineFacts::default());
            let points = if gate == Gate::Scored { raw } else { 0.0 };
            info!("SKATE_CONTEST competitor {c} air {raw} -> {points} ({gate:?})");
            commands.extend(state.run.handle(Event::Score { competitor: c, points }));
        }
    }
    if state.run.state() == State::RunRound && !state.ai_scored && state.run.round_ticks().is_some_and(|t| t <= TICKS_PER_SECOND as i32) {
        state.ai_scored = true;
        let player = state.run.round_scores()[0];
        // The stand-in only for competitors without a riding rider (no exported line set, or not spawned).
        let riding: Vec<usize> = state.ai.as_ref().map_or_else(Vec::new, |ai| ai.riders.iter().filter(|r| r.npc.is_some()).map(|r| r.id as usize).collect());
        for c in (1..state.run.round_scores().len()).filter(|c| !riding.contains(c)) {
            state.rng ^= state.rng << 13;
            state.rng ^= state.rng >> 17;
            state.rng ^= state.rng << 5;
            let f = stand_in.min + (stand_in.max - stand_in.min) * (state.rng as f32 / u32::MAX as f32);
            commands.extend(state.run.handle(Event::Score { competitor: c, points: player * f }));
        }
    }
    state.carry += time.delta_secs() * TICKS_PER_SECOND;
    while state.carry >= 1.0 {
        state.carry -= 1.0;
        commands.extend(state.run.tick());
    }
    let id = state.contest.id.clone();
    let playlist = state.contest.music_playlist.clone();
    let mut music = Vec::new();
    let mut finished = None;
    let mut queue: std::collections::VecDeque<Command> = commands.into();
    while let Some(c) = queue.pop_front() {
        match c {
            Command::MusicTrigger(code) => music.push((code, playlist.clone())),
            Command::TeleportToStart { round } => {
                // setup_round @173-224: every competitor starts the round in bounds, in no spot volume.
                state.gates.iter_mut().for_each(|g| *g = Default::default());
                state.inside.iter_mut().for_each(|i| *i = (true, 0));
                if let Some(m) = state.contest.rounds.get(round.saturating_sub(1)).and_then(|r| r.start_matrix) {
                    let name = state.contest.rounds.get(round.saturating_sub(1)).and_then(|r| r.start.clone()).unwrap_or_default();
                    info!("SKATE_CONTEST {id} round {round} start {name} {:?}", &m[3][..3]);
                    let variant = state.contest.rounds.get(round.saturating_sub(1)).map_or(0, |r| r.variant);
                    let title = state.contest.title.as_ref().map(|t| format!("#{t}")).or_else(|| state.contest.title_id.clone()).unwrap_or_default();
                    leaderboard_setup(&mut hud, &state.names, variant, title);
                    if let Some(names) = state.team_names.clone() {
                        let top = (0..state.names.len() as u32).filter(|&c| state.run.team_of(c as usize) == 0).collect();
                        hud.leaderboard.teams = Some(crate::hud_challenge::TeamBoard { names, ranks: [2, 2], scores: [0.0; 2], highlight: [false; 2], top });
                    }
                    if let (Some(ai), Some(pop)) = (state.ai.as_mut(), population.as_deref_mut()) {
                        let r = state.contest.rounds.get(round.saturating_sub(1));
                        let paths = r.map(|r| r.ai_paths.paths()).unwrap_or_default();
                        ai.place(&m, r.map_or(&[][..], |r| &r.start_slots[..]), &paths, pop);
                    }
                    // RepositionAI(id, StartLocation, id) puts the player (competitor 0) on slot 0 of the locator, like the
                    // race heats (b992); the locator itself can sit under the ground (street_dwtn_01 round 2: 1.3 m
                    // below the plaza, the player fell through). The locator when the round has no slots.
                    let player = state.contest.rounds.get(round.saturating_sub(1)).and_then(|r| r.start_slots.first().copied()).unwrap_or(m);
                    info!("SKATE_CONTEST {id} round {round} player slot 0 {:?}", &player[3][..3]);
                    if let Err(e) = skater.travel_ex(player, None, true) {
                        warn!("SKATE_CONTEST teleport {e}");
                    }
                    if let Some(a) = autopilot.as_mut() {
                        a.host_teleported = true;
                    }
                }
            }
            Command::RoundStart { round, run, ticks } => {
                state.ai_scored = false;
                state.go_shown = 0.0;
                hud.show(Component::Timer, true);
                if let Some(ai) = state.ai.as_mut() {
                    ai.go();
                }
                info!("SKATE_CONTEST {id} round {round} run {run} start {} s", ticks as f32 / TICKS_PER_SECOND);
            }
            Command::Scores { round, total } => {
                info!("SKATE_CONTEST {id} scores round={round:?} total={total:?}");
                leaderboard_scores(&mut hud, &round);
                // UpdateScore with teams: LeaderboardHUDSetTeamScore / SetTeamRank (setup_code @64-86, @337-415).
                if state.run.teams() {
                    let (scores, leader) = (state.run.team_round_scores(), state.run.team_leader());
                    if let Some(t) = hud.leaderboard.teams.as_mut() {
                        t.scores = scores;
                        t.ranks = [0, 1].map(|k| if leader == Some(k) { 1 } else { 2 });
                    }
                }
            }
            Command::StartCountdownHud { .. } => {}
            // end_round: HUD off (setup_round shows the leaderboard again).
            Command::RoundStop => {
                hud.show(Component::Timer, false);
                hud.show(Component::Leaderboard, false);
                if let Some(ai) = state.ai.as_mut() {
                    ai.stop();
                }
            }
            // results_screen: the round results (Next) and the contest standings (Continue / Previous) in the end
            // dialog; without its movies the run continues at once.
            Command::RoundResults { round } => {
                info!("SKATE_CONTEST {id} round {round} results");
                match end_dialog.as_deref_mut().filter(|d| d.available) {
                    Some(d) => {
                        open_round_results(state, d, round);
                        state.dialog_open = true;
                        state.dialog_seconds = 0.0;
                    }
                    None => queue.extend(state.run.handle(Event::Continue)),
                }
            }
            // end_options: the final standings with Continue / Retry (Retry / Quit after a loss) in the end dialog.
            Command::EndOptions { won } => {
                info!("SKATE_CONTEST {id} end won={won}");
                if won && !state.contest.demo {
                    if let (Some(outro), Some(p)) = (state.contest.outro_nis.as_ref(), presenter.as_deref()) {
                        // Competitor ids in TotalStandings order (end_options.stateenter@659-733); the winner first.
                        let mut order: Vec<usize> = (0..state.run.totals().len()).collect();
                        let totals = state.run.totals().to_vec();
                        order.sort_by(|a, b| totals[*b].partial_cmp(&totals[*a]).unwrap_or(std::cmp::Ordering::Equal).then(a.cmp(b)));
                        let looks = (0..totals.len()).map(|c| state.ai.as_ref()
                            .and_then(|ai| ai.riders.iter().find(|r| r.id as usize == c && c > 0)).map(|r| r.look.clone())).collect();
                        if play_outro(p, outro, order.iter().map(|&c| c as i32).collect(), looks) {
                            info!("SKATE_CONTEST {id} outro {}", outro.scene);
                            state.outro = true;
                            continue;
                        }
                    }
                }
                match end_dialog.as_deref_mut().filter(|d| d.available) {
                    Some(d) => {
                        open_end_options(state, d, won);
                        state.dialog_open = true;
                        state.dialog_seconds = 0.0;
                    }
                    None => queue.extend(state.run.handle(Event::Continue)),
                }
            }
            Command::Complete(c) => finished = Some(c),
            other => info!("SKATE_CONTEST {id} {other:?}"),
        }
    }
    if let (Some(ai), Some(index), Some(pop)) = (state.ai.as_mut(), index.as_deref(), population.as_deref()) {
        ai.step(pop.world.tick(), index, &mut clocks, &mut commands_ecs);
    }
    contest_hud(state, &mut hud, time.delta_secs());
    let totals = state.run.totals().to_vec();
    contests.music.extend(music);
    if finished.is_some() {
        if let (Some(ai), Some(pop)) = (contests.run.as_mut().and_then(|r| r.ai.as_mut()), population.as_deref_mut()) {
            ai.remove(pop);
        }
    }
    if let Some(c) = finished {
        info!("SKATE_CONTEST end {id} completion={c:?} totals={totals:?}");
        contests.result = Some(format!("contest={id} completion={c:?} totals={totals:?}"));
        // complete.stateenter: Challenge.CompleteChallenge(C, result) reaches the career like every family's (it was
        // never sent, so contests could not pay or advance the career).
        career.write(crate::career::ChallengeResult { challenge: id.clone(), completion: c, reactivate: false });
        contests.music.push((12, playlist));
        contests.run = None;
        for c in [Component::Countdown, Component::Timer, Component::Leaderboard] {
            hud.show(c, false);
        }
    }
}

const AUTOPILOT_DIALOG_SECONDS: f32 = 3.0;

/// results_screen.stateenter@220-450 (single player, no elimination, no teams): block FinalResults = the standings by
/// total (title CONTEST_STANDINGS, Continue / Previous), block RoundResults = this round by round score (title
/// ROUND_RESULTS, Next; HighlightReel only with highlights, none recorded yet), shown first; layout by UseIntScore,
/// columns from the round row; OpenContinueRetryDialog(true).
fn open_round_results(state: &ContestState, d: &mut crate::end_dialog_host::EndDialogScreen, round: usize) {
    use skate_core::challenges::end_dialog::{CONTINUE, NEXT, NONE, PREVIOUS};
    use skate_core::challenges::results::{contest_results, ContestScore, MENU_FINAL_RESULTS, MENU_ROUND_RESULTS};
    let row = state.contest.rounds.get(round.saturating_sub(1));
    let int = uses_int_score(row.map_or(0, |r| r.variant));
    let columns = row.map(|r| r.result_columns.clone()).unwrap_or_default();
    let scores = |values: Vec<f32>| -> Vec<ContestScore> {
        values.into_iter().enumerate().map(|(i, score)| ContestScore { id: i as u32, name: state.names.get(i).cloned().unwrap_or_default(),
            local: i == 0, score }).collect()
    };
    let round_view = contest_results(&scores(state.run.round_scores().to_vec()), int, "ID_CHALLENGE_COMMON_ROUND_RESULTS", &columns, MENU_ROUND_RESULTS);
    let totals = state.run.totals().iter().map(|t| *t as f32).collect();
    let final_view = contest_results(&scores(totals), true, "ID_CHALLENGE_COMMON_CONTEST_STANDINGS", &columns, MENU_FINAL_RESULTS);
    d.dialog.passed = true;
    d.dialog.killed = false;
    d.dialog.slots = [NEXT, NONE, NONE, NONE];
    d.other = Some(([CONTINUE, PREVIOUS, NONE, NONE], final_view));
    d.results = Some(round_view);
    d.title = state.contest.title.as_ref().map(|t| format!("#{t}")).or_else(|| state.contest.title_id.clone());
    d.open = true;
    d.choice = None;
    // The dialog can still be open from the last pick (same movie, no reopen this frame): refill it (SetState 6).
    d.refill = true;
}

/// end_options.stateenter (single player, no elimination, no teams; contest_shared @0-80, 192-212, 399-440, 659-757,
/// read 2026-11-11): block FinalResults, slots Continue_Retry / Retry_Quit / ChangeDifficulty after a loss, title
/// CONTEST_STANDINGS, rows by total (BestTrickNonElimInt), the last round's columns, no rows for a demo;
/// OpenContinueRetryDialog(won). NOT RETAIL YET: a win plays the row's OutroNIS first (parameters field OutroNIS, Sk8::tNISPlaybackDefinition: scene index, flags 0x100, position, direction; set on all 24 disc contests and 9 of 10 races, checked 2026-12-03; not exported or played yet).
fn open_end_options(state: &ContestState, d: &mut crate::end_dialog_host::EndDialogScreen, won: bool) {
    use skate_core::challenges::end_dialog::{CHANGE_DIFFICULTY, CONTINUE_RETRY, NONE, RETRY_QUIT};
    use skate_core::challenges::results::{contest_results, ContestScore, MENU_FINAL_RESULTS};
    let columns = state.contest.rounds.last().map(|r| r.result_columns.clone()).unwrap_or_default();
    let scores: Vec<ContestScore> = if state.contest.demo { Vec::new() } else {
        state.run.totals().iter().enumerate().map(|(i, t)| ContestScore { id: i as u32,
            name: state.names.get(i).cloned().unwrap_or_default(), local: i == 0, score: *t as f32 }).collect()
    };
    d.dialog.passed = won;
    d.dialog.killed = false;
    d.dialog.slots = [CONTINUE_RETRY, RETRY_QUIT, if won { NONE } else { CHANGE_DIFFICULTY }, NONE];
    d.other = None;
    d.results = Some(contest_results(&scores, true, "ID_CHALLENGE_COMMON_CONTEST_STANDINGS", &columns, MENU_FINAL_RESULTS));
    d.title = state.contest.title.as_ref().map(|t| format!("#{t}")).or_else(|| state.contest.title_id.clone());
    d.open = true;
    d.choice = None;
    // The dialog can still be open from the last pick (same movie, no reopen this frame): refill it (SetState 6).
    d.refill = true;
}

/// EnterNISUsingDefinition (828490C8, b1078): the definition's scene, placed at its position and facing when located
/// (flags 0x100); false without a scene (retail then posts the end at once).
pub(crate) fn play_outro(presenter: &crate::presentation_run::Presenter, outro: &crate::challenge_objectives::SceneJson, cast: Vec<i32>,
    slot_looks: Vec<Option<String>>) -> bool {
    if outro.scene.is_empty() {
        return false;
    }
    let Ok(mut h) = presenter.nis.lock() else { return false };
    h.request = Some(outro.scene.clone());
    h.placement = outro.located.then_some((outro.position, outro.direction));
    h.cast = cast;
    h.slot_looks = slot_looks;
    h.stop = false;
    h.finished = false;
    true
}

/// setup_round's LeaderboardHUDReset + Init (layout by UseIntScore) with every round score 0 and rank 1.
fn leaderboard_setup(hud: &mut ChallengeHudState, names: &[String], variant: i32, title: String) {
    let int = uses_int_score(variant);
    let rows = names.iter().enumerate().map(|(i, n)| LeaderboardRow { id: i as u32, rank: 1, score: 0.0,
        score_text: score_text(int, 0.0), name: n.clone(), highlight: i == 0 }).collect();
    hud.leaderboard = LeaderboardHud { layout: if int { LEADERBOARD_RANK_NAME_SCORE } else { LEADERBOARD_RANK_NAME_FLOATSCORE },
        title, variant: LEADERBOARD_NO_VARIANT.into(), rows, teams: None };
    hud.show(Component::Leaderboard, true);
}

/// A row's score text as the data block 8265DFD8 writes it: an int score grouped (Text_FormatIntGrouped 8290E178,
/// `1,234`), a float score as `%.1f` of the score clamped at 0 (8265DF38), which the HUD puts into the distance text.
fn score_text(int: bool, score: f32) -> String {
    if int {
        crate::fe_language::NumberFormat::default().int(score as i64)
    } else {
        format!("{:.1}", score.max(0.0))
    }
}

/// LeaderboardHUDSetRank / SetInt / SetFloat after a score change.
fn leaderboard_scores(hud: &mut ChallengeHudState, round: &[f32]) {
    let int = hud.leaderboard.layout == LEADERBOARD_RANK_NAME_SCORE;
    let ranks = round_ranks(round);
    let mut rows = hud.leaderboard.rows.clone();
    for row in &mut rows {
        let i = row.id as usize;
        let (Some(score), Some(rank)) = (round.get(i), ranks.get(i)) else { continue };
        row.rank = *rank;
        row.score = *score;
        row.score_text = score_text(int, *score);
    }
    if rows != hud.leaderboard.rows {
        hud.leaderboard.rows = rows;
    }
}

/// The 3-2-1-GO (the countdown state's 3 s HUD countdown, GO for a second into the round) and the round timer.
fn contest_hud(state: &mut ContestState, hud: &mut ChallengeHudState, dt: f32) {
    let seconds = match state.run.countdown_hud_ticks() {
        Some(t) => Some((t.max(0) + TICKS_PER_SECOND as i32 - 1) / TICKS_PER_SECOND as i32),
        None if state.run.state() == State::RunRound && state.go_shown < skate_core::challenges::race_run::GO_DISPLAY_TIME && hud.is_shown(Component::Countdown) => {
            state.go_shown += dt;
            Some(0)
        }
        None => None,
    };
    match seconds {
        Some(s) => {
            if hud.countdown != s {
                hud.countdown = s;
            }
            if !hud.is_shown(Component::Countdown) {
                hud.show(Component::Countdown, true);
            }
        }
        None if hud.is_shown(Component::Countdown) => hud.show(Component::Countdown, false),
        None => {}
    }
    if hud.is_shown(Component::Timer) {
        let (text, flag) = skate_core::challenges::timers::hud_text(state.run.round_ticks().unwrap_or(0));
        if hud.timer_text != text || hud.timer_flag != flag {
            hud.timer_text = text;
            hud.timer_flag = flag;
        }
    }
}

/// One banked line: (competitor, raw points, tricks by category, flipped).
type Line = (usize, f32, [u16; crate::scoring_runtime::SEQUENCE_CATEGORIES], bool);

/// The frame's banked lines: the player's (competitor 0) and each riding rider's own cMsgSequenceComplete (82DF18B0 ->
/// 82DF0878 for every skater, b1009 0); a line that ended in a bail is not listed (UpdateScore gets nothing).
fn frame_lines(player: &[crate::scoring_runtime::BankedSequence], npc: &[crate::living_world::npc_skaters::NpcSkaterEvent],
    rider: impl Fn(skate_core::living_world::LivingWorldId) -> Option<usize>) -> Vec<Line> {
    let mut lines: Vec<Line> = player.iter().filter(|s| !s.wiped_out).map(|s| (0, s.score as f32, s.tricks, s.flipped)).collect();
    for e in npc {
        if let crate::living_world::npc_skaters::NpcSkaterEvent::SequenceComplete { id, score, wiped_out: false, tricks, flipped } = e
            && let Some(c) = rider(*id)
        {
            lines.push((c, *score as f32, *tricks, *flipped));
        }
    }
    lines
}

/// The frame's completed grinds and airs as (competitor, measure): the player's (competitor 0, not while wiping out)
/// and each riding rider's own (its scoring runtime's GrindCompleted / completed-air record).
fn frame_moves(player_ok: bool, grinds: &[f32], airs: &[skate_core::challenges::contest_run::CompletedAir],
    npc: &[crate::living_world::npc_skaters::NpcSkaterEvent], rider: impl Fn(skate_core::living_world::LivingWorldId) -> Option<usize>)
    -> (Vec<(usize, f32)>, Vec<(usize, skate_core::challenges::contest_run::CompletedAir)>) {
    use crate::living_world::npc_skaters::NpcSkaterEvent;
    let mut g: Vec<(usize, f32)> = if player_ok { grinds.iter().map(|l| (0, *l)).collect() } else { Vec::new() };
    let mut a: Vec<_> = if player_ok { airs.iter().map(|x| (0, *x)).collect() } else { Vec::new() };
    for e in npc {
        match e {
            NpcSkaterEvent::GrindCompleted { id, length } => g.extend(rider(*id).map(|c| (c, *length))),
            NpcSkaterEvent::AirCompleted { id, air } => a.extend(rider(*id).map(|c| (c, *air))),
            _ => {}
        }
    }
    (g, a)
}

pub(crate) fn register(app: &mut App) {
    app.init_resource::<Contests>()
        .init_resource::<AiScoreStandIn>()
        .add_systems(PreUpdate, arm.after(crate::map_transition::MapTransitionSet).run_if(crate::challenges::opted_in))
        .add_systems(Update, update.after(crate::challenges::CareerResultSet).run_if(crate::challenges::opted_in));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_score_is_a_grouped_int_or_one_decimal_for_the_distance_text() {
        assert_eq!(score_text(true, 12345.0), "12,345");
        assert_eq!(score_text(true, 0.0), "0");
        assert_eq!(score_text(false, 12.34), "12.3");
        assert_eq!(score_text(false, -2.0), "0.0");
    }

    #[test]
    fn a_riders_banked_line_scores_for_its_competitor_and_a_bailed_line_scores_nothing() {
        use skate_core::living_world::{Kind, LivingWorldId};
        let rider = LivingWorldId { kind: Kind::Skater, serial: 7 };
        let stranger = LivingWorldId { kind: Kind::Skater, serial: 9 };
        let done = |id, score, wiped_out| crate::living_world::npc_skaters::NpcSkaterEvent::SequenceComplete { id, score, wiped_out, tricks: [0; 14], flipped: false };
        let player = [crate::scoring_runtime::BankedSequence { score: 500, wiped_out: false, tricks: [0; 14], flipped: false },
            crate::scoring_runtime::BankedSequence { score: 900, wiped_out: true, tricks: [0; 14], flipped: false }];
        let npc = [done(rider, 1200, false), done(rider, 3000, true), done(stranger, 800, false)];
        let lines = frame_lines(&player, &npc, |id| (id == rider).then_some(2));
        let scored: Vec<(usize, f32)> = lines.iter().map(|l| (l.0, l.1)).collect();
        assert_eq!(scored, [(0, 500.0), (2, 1200.0)], "bailed lines and skaters that ride for no competitor drop");
    }

    #[test]
    fn riders_airs_and_grinds_score_for_their_competitor_and_the_players_wait_out_a_bail() {
        use crate::living_world::npc_skaters::NpcSkaterEvent;
        use skate_core::challenges::contest_run::CompletedAir;
        use skate_core::living_world::{Kind, LivingWorldId};
        let rider = LivingWorldId { kind: Kind::Skater, serial: 7 };
        let stranger = LivingWorldId { kind: Kind::Skater, serial: 9 };
        let air = |height| CompletedAir { height, ..Default::default() };
        let npc = [NpcSkaterEvent::GrindCompleted { id: rider, length: 6.0 }, NpcSkaterEvent::AirCompleted { id: rider, air: air(2.0) },
            NpcSkaterEvent::GrindCompleted { id: stranger, length: 9.0 }, NpcSkaterEvent::AirCompleted { id: stranger, air: air(5.0) }];
        let (grinds, airs) = frame_moves(true, &[4.0], &[air(1.5)], &npc, |id| (id == rider).then_some(3));
        assert_eq!(grinds, [(0, 4.0), (3, 6.0)]);
        assert_eq!(airs.iter().map(|(c, a)| (*c, a.height)).collect::<Vec<_>>(), [(0, 1.5), (3, 2.0)]);
        let (grinds, airs) = frame_moves(false, &[4.0], &[air(1.5)], &npc, |id| (id == rider).then_some(3));
        assert_eq!((grinds, airs.len()), (vec![(3, 6.0)], 1), "the player's wait while wiping out, the rider's still count");
    }

    #[test]
    fn int_score_variants_and_tied_places_follow_setup_round() {
        assert!([0, 3, 6, 12, 14, 15, 16].iter().all(|v| uses_int_score(*v)));
        assert!([7, 8, 9, 10, 11, 13].iter().all(|v| !uses_int_score(*v)));
        assert_eq!(round_ranks(&[500.0, 900.0, 500.0, 0.0]), [2, 1, 2, 4]);
    }

    #[test]
    fn a_win_outro_requests_its_scene_at_the_located_place() {
        use crate::challenge_objectives::SceneJson;
        let presenter = crate::presentation_run::Presenter::default();
        let row = |scene: &str, located| SceneJson { scene: scene.into(), located, position: [1.0, 2.0, 3.0], direction: [0.0, 0.0, 1.0] };
        assert!(!play_outro(&presenter, &row("", true), Vec::new(), Vec::new()), "no scene: the end follows at once");
        presenter.nis.lock().unwrap().finished = true;
        assert!(play_outro(&presenter, &row("Sk3_Win_Med_3_Stoked", true), vec![0, 2, 1], vec![None, Some("rob_dyrdek".into()), Some("danny_way".into())]));
        let h = presenter.nis.lock().unwrap();
        assert_eq!(h.request.as_deref(), Some("Sk3_Win_Med_3_Stoked"));
        assert_eq!(h.placement, Some(([1.0, 2.0, 3.0], [0.0, 0.0, 1.0])));
        assert_eq!(h.cast, vec![0, 2, 1]);
        assert_eq!(h.slot_looks[2].as_deref(), Some("danny_way"));
        assert!(!h.finished);
        drop(h);
        assert!(play_outro(&presenter, &row("Win_med_4", false), vec![0], vec![None]));
        assert_eq!(presenter.nis.lock().unwrap().placement, None, "unlocated: the record's own origin");
    }

    #[test]
    fn rows_become_params_with_solo_runs_and_timed_runs() {
        let row = |run_type, solo_runs| ContestRound { run_type, variant: 0, round_time: 90, ai_adjustment: 0.75, cumulative: true, cumulative_min: 0,
            solo_runs, solo_ai_min: 3500, solo_ai_max: 2000, demo_target: None, start: None, start_matrix: None, start_slots: Vec::new(), result_columns: Vec::new(), ai_paths: Default::default(), boundary_volume: None, spot_volume_shapes: Vec::new() };
        let c = Contest { id: "street_univ_01".into(), map: None, demo: false, competitors: vec![crate::race_host::CompetitorRow { character: "a".into(), kind: 0 }; 3],
            music_playlist: None, title: None, title_id: None, sign_up: Default::default(), rounds: vec![row(1, 1), row(3, 1), row(4, 1)], outro_nis: None,
            teams: Default::default() };
        let p = params(&c, 7, c.competitors.len());
        assert_eq!((p.ai, p.teams), (3, false));
        let mut t = c.clone();
        t.teams.enabled = true;
        let mates = ["teammate_01".to_string(), "teammate_02".into(), "teammate_03".into()];
        let rows = rider_rows(&t, &mates, true, 7);
        assert_eq!(rows, ["teammate_01", "teammate_02", "a", "a", "a"], "the player's team (player + 2 teammates), then the listed three");
        let p = params(&t, 7, rows.len());
        assert_eq!((p.ai, p.teams), (5, true));
        assert_eq!(rider_rows(&c, &mates, true, 7), ["a", "a", "a"]);
        assert_eq!(rider_rows(&t, &mates[..1], true, 7), ["teammate_01", "ambient_skater_02", "a", "a", "a"], "8256D4F0: a slot without a joined teammate");
        assert_eq!(rider_rows(&t, &[], true, 7)[..2], ["ambient_skater_01", "ambient_skater_02"]);
        // Goofy vs Regular (8256D970): the stance setting picks the list; regular the first, goofy the second.
        let rider = |n: &str| crate::race_host::CompetitorRow { character: n.into(), kind: 0 };
        let mut g = t.clone();
        g.teams.gvr = true;
        g.teams.competitors_regular = vec![rider("r1"), rider("r2"), rider("r3")];
        g.teams.competitors_goofy = vec![rider("g1"), rider("g2"), rider("g3")];
        // 8256D4F0: the player's team comes from the other list (their own stance's riders), shuffled.
        let r = rider_rows(&g, &mates, true, 7);
        assert_eq!(&r[2..], ["r1", "r2", "r3"]);
        assert!(r[..2].iter().all(|n| n.starts_with('g')) && r[0] != r[1], "two distinct goofy riders: {r:?}");
        let r = rider_rows(&g, &mates, false, 7);
        assert_eq!(&r[2..], ["g1", "g2", "g3"]);
        assert!(r[..2].iter().all(|n| n.starts_with('r')) && r[0] != r[1], "two distinct regular riders: {r:?}");
        assert_eq!(p.rounds[0].run_type, RunType::SoloRun { runs: 1, ai_min: 3500.0, ai_max: 2000.0 });
        assert_eq!((p.rounds[1].run_type, p.rounds[2].run_type), (RunType::TimedRunSingle, RunType::Normal));
        assert_eq!((p.rounds[0].round_time, p.rounds[0].ai_adjustment, p.rounds[0].cumulative), (90.0, 0.75, true));
    }
}
