//! Games of S.K.A.T.E. in play: a row of `private/challenges.json` `skate_games` runs through
//! `skate_core::challenges::skate_run`; the opponents ride their recorded runs (`ch_<id>`) on their turns. Start: the
//! sign-up prompt, the career, or `SKATE_GAME=<id>`. What is read and what is ours:
//! docs/hails-additions/65-other-skate-games.md#games-of-skate
use crate::challenges::{Start, Volume};
use crate::hud_central::CentralMessage;
use crate::hud_challenge::{ChallengeHudState, Component};
use crate::living_world::npc_skaters::NpcSkaterEvent;
use crate::scoring_runtime::FirstTrick;
use bevy::prelude::*;
use serde::Deserialize;
use skate_core::challenges::path_filter::RoundPaths;
use skate_core::challenges::skate_run::{Command, Event, Message, Params, SkateRun, State, Trick};
use skate_core::challenges::timers::TICKS_PER_SECOND;
use skate_core::challenges::Completion;

const LEFT_AREA: &str = "ID_COMMON_MISSION_LEFT_AREA_WARNING";
const WORD: [char; 5] = ['S', 'K', 'A', 'T', 'E'];

/// A start: the place itself and, where it has them, one place for each rider (the player's is the first).
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Places {
    #[serde(flatten)]
    pub at: Start,
    #[serde(default)]
    pub slots: Vec<[[f32; 4]; 4]>,
}

impl Places {
    fn of(&self, rider: usize) -> [[f32; 4]; 4] {
        self.slots.get(rider).copied().unwrap_or(self.at.matrix)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Round {
    pub names: Vec<String>,
    pub all_paths: bool,
    #[serde(default)]
    pub param: u32,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct SkateGameData {
    pub id: String,
    #[serde(default)]
    pub map: Option<String>,
    #[serde(default)]
    pub title_id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(flatten)]
    pub sign_up: crate::challenges::SignUpFields,
    pub competitors: Vec<crate::race_host::CompetitorRow>,
    pub start: Places,
    pub wait: Places,
    pub letters: u32,
    pub attempt: f32,
    pub out_of_bounds: f32,
    #[serde(default)]
    pub area: Option<Volume>,
    #[serde(default)]
    pub spots: Vec<Volume>,
    /// The set of recorded runs (`ch_<id>`), shared by games on the same spot.
    pub run_set: String,
    #[serde(default)]
    pub rounds: Vec<Round>,
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    skate_games: Vec<serde_json::Value>,
}

pub(crate) fn load(assets: &std::path::Path) -> Vec<SkateGameData> {
    let Some(file) = std::fs::read(assets.join("private/challenges.json")).ok().and_then(|b| serde_json::from_slice::<File>(&b).ok()) else {
        return Vec::new();
    };
    file.skate_games.into_iter().filter_map(|v| {
        let id = v.get("id").and_then(|i| i.as_str()).unwrap_or("?").to_owned();
        serde_json::from_value::<SkateGameData>(v).map_err(|e| warn!("SKATE_GAME row {id} not readable: {e}")).ok()
    }).filter(|r| !r.competitors.is_empty()).collect()
}

pub(crate) fn params(d: &SkateGameData) -> Params {
    Params { letters: d.letters, attempt: d.attempt, out_of_bounds: d.out_of_bounds, spots: d.spots.len(), ..Params::new(d.competitors.len() + 1) }
}

impl SkateGameData {
    fn runs_of(&self) -> &str {
        self.run_set.strip_prefix("ch_").unwrap_or(&self.run_set)
    }
}

pub(crate) struct SkateGameState {
    pub data: SkateGameData,
    pub run: SkateRun,
    ai: Option<crate::contest_ai_host::ContestAi>,
    names: Vec<String>,
    queued: Vec<Command>,
    carry: f32,
    course_wait: Option<f32>,
    was_bailing: bool,
    inside: bool,
    /// The seconds the return message shows.
    return_shown: Option<i32>,
    /// Turns an opponent has set, for the round whose runs it rides.
    sets: usize,
    seed: u64,
}

impl SkateGameState {
    pub(crate) fn menu_request(&mut self, restart: bool) {
        let commands = self.run.handle(if restart { Event::Restart } else { Event::Abandon });
        self.queued.extend(commands);
    }

    /// The player waits for their turn and stands still until it starts.
    pub(crate) fn player_pinned(&self) -> bool {
        self.run.state() == State::Ready || self.run.rider() != 0
    }
}

/// The run for an opponent's turn: one that begins with the trick to copy, or one of the round's with a trick that may
/// be set; every run of the round when none fits. None: the round names none of its own.
fn choose(runs: &[([u8; 16], Option<Trick>)], copy: Option<Trick>, used: &[Trick], roll: u32) -> Option<[u8; 16]> {
    let same = |a: Trick, b: Trick| a.id == b.id && a.half_turns.abs() == b.half_turns.abs();
    let fits: Vec<_> = runs.iter().filter(|(_, t)| t.is_some_and(|t| match copy {
        Some(c) => same(t, c),
        None => !used.iter().any(|u| same(t, *u)),
    })).collect();
    let from: Vec<_> = if fits.is_empty() { runs.iter().collect() } else { fits };
    (!from.is_empty()).then(|| from[roll as usize % from.len()].0)
}

/// What the first Skate says for it: the text id, whether it names the rider, and red.
fn said(rider: usize, message: Message) -> (&'static str, bool, bool) {
    match message {
        Message::SetTrick => ("ID_SKATE_IS_LEADER", true, false),
        Message::CopyTrick => ("ID_SKATE_COPY_TRICK", true, false),
        Message::TrickSet => ("ID_SKATE_TRICK_SET", false, false),
        Message::TrickNotSet => ("ID_SKATE_TRICK_NOT_SET", false, true),
        Message::Repeated => ("ID_SKATE_TRICK_ABD", false, true),
        Message::Copied => ("ID_SKATE_TRICK_COPIED", false, false),
        Message::Wrong => ("ID_SKATE_WRONG_TRICK", false, true),
        Message::NotCopied => ("ID_SKATE_TRICK_NOT_COPIED", false, true),
        Message::Bailed if rider == 0 => ("ID_SKATE_YOU_BAILED", false, true),
        Message::Bailed => ("ID_SKATE_PLAYER_BAILED", true, true),
        Message::OutOfTime => ("ID_SKATE_OUT_OF_TIME", false, true),
    }
}

/// Where `rider` waits while `active` rides: their own place, or the riding one's when theirs is the start itself.
fn waiting(data: &SkateGameData, rider: usize, active: usize) -> [[f32; 4]; 4] {
    let at = |m: &[[f32; 4]; 4]| Vec3::new(m[3][0], m[3][1], m[3][2]);
    let own = data.wait.of(rider);
    if at(&own).distance(at(&data.start.of(0))) < 1.5 { data.wait.of(active) } else { own }
}

fn letters_of(n: u32) -> String {
    WORD.iter().take(n as usize).map(|c| format!("{c}.")).collect()
}

fn landed(rider: usize, first: Option<FirstTrick>) -> Event {
    Event::Landed { rider, trick: first.map(|f| Trick { id: f.id, half_turns: f.half_turns }), regular: first.is_none_or(|f| !f.switch) }
}

#[allow(clippy::too_many_arguments)]
fn arm(mut ftl: ResMut<crate::ftl_host::FollowTheLeader>, config: Res<crate::config::Config>, map: Res<crate::map_transition::CurrentMap>,
    mut population: Option<ResMut<crate::living_world::PopulationState>>, mut signed: MessageReader<crate::challenges::ChallengeSignUp>,
    challenges: Option<Res<crate::challenges::Challenges>>, mut generation: Local<Option<u64>>) {
    let mut wanted = None;
    if *generation != Some(map.generation) {
        *generation = Some(map.generation);
        if ftl.skate_game_rows.is_empty() {
            ftl.skate_game_rows = load(&config.asset_root);
            info!("SKATE_GAME rows={}", ftl.skate_game_rows.len());
        }
        if let Some(mut run) = ftl.skate_game.take() {
            info!("SKATE_GAME {} dropped by the map change", run.data.id);
            if let (Some(ai), Some(pop)) = (run.ai.as_mut(), population.as_deref_mut()) {
                ai.remove(pop);
            }
        }
        wanted = std::env::var("SKATE_GAME").ok();
    }
    let busy = ftl.busy() || challenges.as_deref().is_some_and(|c| c.run.is_some() || c.tutorial.is_some());
    for s in signed.read().filter(|s| s.body == crate::trigger_volumes::PLAYER) {
        if !busy && ftl.skate_game_rows.iter().any(|r| r.id == s.challenge) {
            wanted.get_or_insert_with(|| s.challenge.clone());
        }
    }
    let Some(wanted) = wanted else { return };
    let Some(mut data) = ftl.skate_game_rows.iter().find(|r| r.id == wanted).cloned() else {
        info!("SKATE_GAME {wanted} not found");
        return;
    };
    if data.map.as_deref().is_some_and(|m| map.path.as_deref().is_some_and(|p| !crate::teleport_menu::same_map(p, m))) {
        info!("SKATE_GAME {wanted} is not on {}", map.name);
        return;
    }
    let seed = crate::race_ai_host::start_seed(map.generation);
    crate::race_host::pick_from_groups(&mut data.competitors, seed);
    let rows: Vec<String> = data.competitors.iter().map(|c| c.character.clone()).collect();
    let mut ai = crate::contest_ai_host::ContestAi::load_with(&config.asset_root, data.runs_of(), &rows, seed, false);
    ai.iter_mut().for_each(|ai| ai.recorded = true);
    let looks = crate::race_ai_host::looks(&config.asset_root);
    let mut names = vec![crate::multiplayer::local_player_name(&config.asset_root)];
    names.extend(rows.iter().map(|c| looks.get(c).map_or_else(|| format!("#{c}"), |l| l.name_id.clone())));
    let mut run = SkateRun::new(params(&data));
    info!("SKATE_GAME start {} against {rows:?} letters={} attempt={} spots={}", data.id, data.letters, data.attempt, data.spots.len());
    let queued = run.start();
    ftl.skate_game = Some(SkateGameState { data, run, ai, names, queued, carry: 0.0, course_wait: Some(0.0), was_bailing: false, inside: true,
        return_shown: None, sets: 0, seed });
}

#[allow(clippy::too_many_arguments)]
fn update(
    mut ftl: ResMut<crate::ftl_host::FollowTheLeader>,
    challenges: Option<Res<crate::challenges::Challenges>>,
    mut skater: ResMut<crate::physics::SkaterRuntime>,
    mut npc_events: MessageReader<NpcSkaterEvent>,
    mut central: MessageWriter<CentralMessage>,
    mut career: MessageWriter<crate::career::ChallengeResult>,
    mut hud: ResMut<ChallengeHudState>,
    time: Res<Time>,
    (mut population, index, mut clocks, mut commands_ecs): (
        Option<ResMut<crate::living_world::PopulationState>>,
        Option<Res<crate::living_world::npc_skaters::NpcSkaterIndex>>,
        Query<&mut crate::living_world::npc_skaters::NpcRaceClock>,
        Commands,
    ),
    courses: Option<Res<crate::course_hulls::CourseHulls>>,
    mut watch: ResMut<crate::camera::CameraWatch>,
) {
    let npc_list: Vec<NpcSkaterEvent> = npc_events.read().cloned().collect();
    let Some(state) = ftl.skate_game.as_mut() else { return };
    let id = state.data.id.clone();
    if crate::ftl_host::hold_for_course(&mut state.course_wait, courses.as_deref(), &id, time.delta_secs()) {
        return;
    }
    let mut commands = std::mem::take(&mut state.queued);
    let trying = state.run.state() == State::Attempt;
    let bailing = skater.physical_state_id() == 300;
    if trying && state.run.rider() == 0 {
        let points = crate::trigger_volumes::player_points(&skater);
        let inside = |v: &Volume| { let b = v.volume.shape.oriented_box(); points.iter().any(|p| b.contains_point(*p)) };
        for (n, _) in state.data.spots.iter().enumerate().filter(|(_, v)| inside(v)) {
            commands.extend(state.run.handle(Event::Spot(n)));
        }
        let now = state.data.area.as_ref().is_none_or(inside);
        if now != std::mem::replace(&mut state.inside, now) {
            info!("SKATE_GAME {id} player {} the area", if now { "entered" } else { "left" });
            commands.extend(state.run.handle(Event::Boundary { inside: now }));
        }
        for s in challenges.as_deref().map_or(&[][..], |c| &c.banked_this_frame[..]).iter().filter(|s| !s.wiped_out) {
            info!("SKATE_GAME {id} player landed {:?}", s.first);
            commands.extend(state.run.handle(landed(0, s.first)));
        }
        if bailing && !state.was_bailing {
            commands.extend(state.run.handle(Event::Wipeout { rider: 0 }));
        }
    } else {
        state.inside = true;
    }
    state.was_bailing = bailing;
    if trying {
        for e in &npc_list {
            let (npc, wiped_out, first) = match e {
                NpcSkaterEvent::SequenceComplete { id, wiped_out, first, .. } => (id, *wiped_out, *first),
                NpcSkaterEvent::Bail { id, .. } => (id, true, None),
                _ => continue,
            };
            let Some(rider) = state.ai.as_ref().and_then(|ai| ai.riders.iter().find(|r| r.npc == Some(*npc))).map(|r| r.id as usize) else { continue };
            info!("SKATE_GAME {id} rider {rider} {} {first:?}", if wiped_out { "bailed" } else { "landed" });
            commands.extend(state.run.handle(if wiped_out { Event::Wipeout { rider } } else { landed(rider, first) }));
        }
    }
    state.carry += time.delta_secs() * TICKS_PER_SECOND;
    while state.carry >= 1.0 {
        state.carry -= 1.0;
        commands.extend(state.run.tick());
    }
    let mut finished = None;
    for c in commands {
        match c {
            Command::Place { rider, regular } => place(state, rider, regular, &mut skater, population.as_deref_mut()),
            Command::Ride { rider, .. } => ride(state, rider, true),
            Command::Stop { rider } => ride(state, rider, false),
            Command::Clock(seconds) => hud.show(Component::Timer, seconds.is_some()),
            Command::Say { rider, message } => {
                let (text, named, red) = said(rider, message);
                info!("SKATE_GAME {id} rider {rider} {message:?}");
                let args = named.then(|| state.names.get(rider).cloned().unwrap_or_default());
                // NOT RETAIL YET: the original names the trick on its own panel (`hud_skate_challenge_overlay`).
                let below = state.run.trick().filter(|_| matches!(message, Message::CopyTrick | Message::TrickSet))
                    .map(|t| skater.scoring.trick_label(t.id, t.half_turns));
                central.write(CentralMessage { args, localize_args: true, style: i32::from(red), below, ..CentralMessage::new(text) });
            }
            Command::Show(trick) => info!("SKATE_GAME {id} trick {:?}", trick.map(|t| skater.scoring.trick_label(t.id, t.half_turns))),
            Command::Letters(letters) => {
                info!("SKATE_GAME {id} letters {letters:?}");
                let rider = state.run.rider();
                let n = letters.get(rider).copied().unwrap_or(0);
                if n > 0 && state.run.state() == State::Shown {
                    central.write(CentralMessage { style: i32::from(rider == 0), ..CentralMessage::new(letters_of(n)) });
                }
            }
            Command::Outside(seconds) => {
                if seconds.is_none() {
                    state.return_shown = None;
                }
            }
            Command::PutBack => {
                info!("SKATE_GAME {id} player put back");
                place(state, 0, None, &mut skater, None);
            }
            Command::Won(won) => {
                let text = if won { "ID_MISSION_CHALLENGE_COMPLETE" } else { "ID_MISSION_CHALLENGE_FAILED" };
                central.write(CentralMessage::new(text));
            }
            Command::Complete(c) => finished = Some(c),
        }
    }
    let left = state.run.outside_ticks().map(|t| (t as f32 / TICKS_PER_SECOND).ceil() as i32);
    if let Some(n) = left.filter(|_| left != state.return_shown) {
        central.write(CentralMessage { args: Some(n.to_string()), ..CentralMessage::new(LEFT_AREA) });
    }
    state.return_shown = left;
    if let Some(ticks) = state.run.clock_ticks() {
        (hud.timer_text, hud.timer_flag) = skate_core::challenges::timers::hud_text(ticks);
    }
    // NOT RETAIL YET: the original also picks the camera's angle at random.
    let watched = (state.run.rider() != 0).then(|| state.ai.as_ref().and_then(|ai| ai.riders.iter().find(|r| r.id as usize == state.run.rider()))
        .and_then(|r| r.npc)).flatten();
    if watch.0 != watched {
        watch.0 = watched;
    }
    if let (Some(ai), Some(index), Some(pop)) = (state.ai.as_mut(), index.as_deref(), population.as_deref()) {
        ai.step(pop.world.tick(), index, &mut clocks, &mut commands_ecs);
    }
    if let Some(completion) = finished {
        if let (Some(ai), Some(pop)) = (state.ai.as_mut(), population.as_deref_mut()) {
            ai.remove(pop);
        }
        info!("SKATE_GAME end {id} completion={completion:?} letters={:?}", state.run.letters());
        ftl.skate_game = None;
        watch.0 = None;
        hud.show(Component::Timer, false);
        if completion != Completion::Abandoned {
            career.write(crate::career::ChallengeResult { challenge: id, completion, reactivate: false });
        }
    }
}

/// `rider` to the start of the spot, the others to their own waiting place; an opponent on the run it will ride.
fn place(state: &mut SkateGameState, rider: usize, regular: Option<bool>, skater: &mut crate::physics::SkaterRuntime,
    population: Option<&mut crate::living_world::PopulationState>) {
    let data = &state.data;
    let at = if rider == 0 { data.start.of(0) } else { waiting(data, 0, rider) };
    if let Err(e) = skater.travel_ex(at, None, true) {
        warn!("SKATE_GAME teleport {e}");
    }
    // NOT RETAIL YET: a follower starts in the setter's stance in the original.
    info!("SKATE_GAME {} rider {rider} at the start (setter regular: {regular:?})", data.id);
    let (Some(ai), Some(pop)) = (state.ai.as_mut(), population) else { return };
    let setting = state.run.setting();
    let round = data.rounds.get(state.sets % data.rounds.len().max(1));
    let of = |r: &Round| RoundPaths { names: r.names.clone(), all_paths: r.all_paths, param: r.param };
    let paths = round.filter(|_| setting && rider != 0).map(of).unwrap_or_default();
    if setting && rider != 0 {
        state.sets += 1;
    }
    if ai.riders.iter().all(|r| r.npc.is_none()) {
        ai.place(&data.wait.at.matrix, &data.wait.slots, &Default::default(), pop);
    }
    let ids: Vec<u32> = ai.riders.iter().map(|r| r.id).collect();
    for c in ids {
        if c as usize != rider {
            ai.reposition(c, &data.wait.at.matrix, &data.wait.slots, &Default::default(), pop);
            continue;
        }
        let runs = ai.runs(&paths);
        let copy = if setting { None } else { state.run.trick() };
        let roll = skate_core::living_world::rng::derive(state.seed, &[pop.world.tick(), u64::from(c)]) as u32;
        let run = choose(&runs, copy, state.run.already_done(), roll);
        info!("SKATE_GAME {} rider {c} copies {copy:?} on run {:?} of {}", data.id,
            run.and_then(|id| runs.iter().find(|r| r.0 == id)).map(|r| r.1), runs.len());
        let own = run.map_or(paths.clone(), |id| RoundPaths { names: vec![format!("id:{}", id.iter().map(|b| format!("{b:02x}")).collect::<String>())], all_paths: false, param: 0 });
        ai.reposition(c, &data.start.at.matrix, &[], &own, pop);
    }
    ai.stop();
}

fn ride(state: &mut SkateGameState, rider: usize, moving: bool) {
    for r in state.ai.iter_mut().flat_map(|ai| &mut ai.riders).filter(|r| r.id as usize == rider) {
        r.moving = moving;
    }
}

pub(crate) fn register(app: &mut App) {
    app.add_systems(PreUpdate, arm.after(crate::map_transition::MapTransitionSet).run_if(crate::challenges::opted_in))
        .add_systems(Update, update.after(crate::challenges::CareerResultSet).run_if(crate::challenges::opted_in));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_opponent_copies_the_set_trick_and_sets_one_that_may_be_set() {
        let t = |id, half_turns| Some(Trick { id, half_turns });
        let runs = [([1; 16], t(95, 1)), ([2; 16], t(96, 0)), ([3; 16], None)];
        for roll in 0..8 {
            assert_eq!(choose(&runs, t(95, -1), &[], roll), Some([1; 16]), "either way round");
            assert_eq!(choose(&runs, None, &[t(95, 1).unwrap()], roll), Some([2; 16]), "not the one set before");
            assert!(choose(&runs, t(12, 0), &[], roll).is_some(), "it still rides when no run has the trick");
        }
        assert_eq!(choose(&[], None, &[], 0), None);
    }

    #[test]
    fn nobody_waits_on_the_start() {
        let at = |z: f32| serde_json::json!([[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, z, 1]]);
        let game = |wait: f32| serde_json::from_value::<SkateGameData>(serde_json::json!({"id": "x", "competitors": [{"character": "a"}],
            "start": {"locator": "s", "matrix": at(0.0)}, "wait": {"locator": "w", "matrix": at(wait), "slots": [at(wait), at(wait - 5.0)]},
            "run_set": "ch_x", "letters": 5, "attempt": 10.0, "out_of_bounds": 5.0})).unwrap();
        assert_eq!(waiting(&game(0.0), 0, 1)[3][2], -5.0);
        assert_eq!(waiting(&game(20.0), 0, 1)[3][2], 20.0);
        assert_eq!(waiting(&game(0.0), 1, 0)[3][2], -5.0);
    }

    #[test]
    fn letters_spell_the_word() {
        assert_eq!([0, 1, 5, 9].map(letters_of), ["", "S.", "S.K.A.T.E.", "S.K.A.T.E."]);
    }

    /// `SKATE1_ASSET_ROOT`: every exported game loads with its opponents and runs.
    #[test]
    fn the_first_skates_games_load() {
        let Some(root) = std::env::var_os("SKATE1_ASSET_ROOT").map(std::path::PathBuf::from) else { return };
        let rows = load(&root);
        assert_eq!(rows.len(), 18);
        for r in &rows {
            let who: Vec<String> = r.competitors.iter().map(|c| c.character.clone()).collect();
            let ai = crate::contest_ai_host::ContestAi::load_with(&root, r.runs_of(), &who, 1, false).unwrap_or_else(|| panic!("{} has no runs", r.id));
            let runs = ai.runs(&RoundPaths::default());
            assert!(runs.iter().any(|(_, t)| t.is_some()), "{} has a run with a trick", r.id);
            assert!(r.attempt > 0.0 && r.letters > 0, "{}", r.id);
        }
    }
}
