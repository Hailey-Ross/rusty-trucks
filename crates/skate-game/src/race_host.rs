//! Races in play, player first: a race from `private/challenges.json` `races` runs through
//! `skate_core::challenges::race_run` with the race tracker and its AI racers (`race_ai_host`). Start:
//! the sign-up prompt at the race's sign-up sphere (challenges.rs), or `SKATE_RACE=<id>` on that race's map. No race HUD
//! movies yet. Details: docs/hails-additions/42-challenges.md#change-races-in-play-race_hostrs
use crate::challenges::{Start, Volume};
use crate::hud_challenge::{ChallengeHudState, Component, DpoSlot, DpoValue, LeaderboardHud, LeaderboardRow, LEADERBOARD_RANK_NAME_TIME};
use skate_core::challenges::dpo::{self, DpoFormat};
use crate::challenge_objectives::{DataObjectives, FeedInput, ObjectiveFeed};
use bevy::prelude::*;
use serde::Deserialize;
use skate_core::challenges::objectives::Event as GroupEvent;
use skate_core::challenges::race::{Course, RaceTracker, RaceTuning};
use skate_core::challenges::race_run::{Banner, Command, Event, Params, RaceRun, State};
use skate_core::challenges::timers::TICKS_PER_SECOND;

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct StartSlots {
    #[serde(flatten)]
    pub start: Start,
    /// Competitor n's start (the player is 0; research b989 / b992).
    #[serde(default)]
    pub slots: Vec<[[f32; 4]; 4]>,
}

impl StartSlots {
    pub(crate) fn slot(&self, n: usize) -> [[f32; 4]; 4] {
        self.slots.get(n).copied().unwrap_or(self.start.matrix)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Leg {
    #[serde(default)]
    pub end_time_bonus: i32,
    pub splits: Vec<Volume>,
    /// The leg's gates in course order (minimap icons, ribbons; not splits).
    #[serde(default)]
    pub gates: Vec<Gate>,
}

/// A race gate: its trigger volume, and its ribbon (`ribbon_indicator` + `ribbon_spline_colour` row names, or
/// `Hash_<16 hex>`) as exported (research race-gate-indicators.md).
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Gate {
    #[serde(flatten)]
    pub volume: Volume,
    #[serde(default)]
    pub ribbon: Option<GateRibbon>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct GateRibbon {
    pub indicator: String,
    #[serde(default)]
    pub colour: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Heat {
    pub start: StartSlots,
    pub time_limit: Option<i32>,
    pub time_limit_warning: Option<i32>,
    pub killed_it_time: Option<f32>,
    pub legs: Vec<Leg>,
    /// The heat's AIPaths (AI.FilterPaths): which lines its racers may take.
    #[serde(default)]
    pub ai_paths: crate::contest_host::RoundPathsJson,
    /// The heat's NISOutroDefinition: the scene a single player win plays (research b1078).
    #[serde(default)]
    pub outro_nis: Option<crate::challenge_objectives::SceneJson>,
    /// RaceSpeechAIPassCode / RaceSpeechAIPassDelay (Int32; 908 and 1 on every disc heat): the pass speech id and
    /// its delay in seconds.
    #[serde(default)]
    pub race_speech_ai_pass_code: i32,
    #[serde(default)]
    pub race_speech_ai_pass_delay: i32,
    /// Include321 (Bool; false on every disc heat): the 3-2-1 countdown (race_shared countdown.stateenter@396).
    /// Absent: the countdown runs.
    #[serde(default)]
    pub include_321: Option<bool>,
    /// The first Skate's gate clock (doc 65 "Death races").
    #[serde(default)]
    pub gate_clock: Option<GateClockRow>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct GateClockRow {
    pub seconds: Vec<f32>,
    pub max_missed: u32,
    #[serde(default)]
    pub looping: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Race {
    pub id: String,
    /// The race's title text id (the end dialog's Mission.GetTitle).
    #[serde(default)]
    pub title_id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(flatten)]
    pub sign_up: crate::challenges::SignUpFields,
    pub map: String,
    pub heats: Vec<Heat>,
    /// The single player competitors (b987): ai_characters rows; kind 1 (a random pick from a pool) is not used by
    /// any disc race and is skipped.
    #[serde(default)]
    pub competitors: Vec<CompetitorRow>,
    /// Race.eRaceType (RaceType; 0 on every disc row, TrickForTime 1).
    #[serde(default)]
    pub race_type: i32,
    /// TeamIntroductionDelay (framework default; race_shared countdown@398-405), else the run's 3 s.
    #[serde(default)]
    pub team_intro_delay: Option<f32>,
    /// The row's Teams flag (its map item's `teams`): single player TeamsEnabled (race_shared setup_code).
    #[serde(skip)]
    pub teams: bool,
    /// The row's team fields (IsGVR, TeamNames) for the team names.
    #[serde(default, rename = "teams")]
    pub team_row: crate::contest_host::TeamsRow,
    /// C.IntroNIS: the scene a team race plays before setup_challenge (dynamic_character_nis, research b1080).
    #[serde(default)]
    pub intro_nis: Option<crate::challenge_objectives::SceneJson>,
    /// C.IntroPresentationEvents: the group nis_overview plays first (b1080 section 1).
    #[serde(default)]
    pub intro: crate::challenge_objectives::EventList,
    /// C.Objectives: the completion row and its respawn hints (four disc races; doc 42 "Race objectives").
    #[serde(default)]
    pub objectives: Vec<crate::challenge_objectives::ObjectiveData>,
    #[serde(default = "crate::challenge_objectives::default_flow")]
    pub objective_flow: [u32; 2],
    /// The volumes the rows test, from the race's own hull.
    #[serde(default)]
    pub objective_volumes: Vec<Volume>,
    /// The hints' TeleportLocalPlayer locators by name.
    #[serde(default)]
    pub locators: std::collections::HashMap<String, [[f32; 4]; 4]>,
}

/// The race's objective group (race_shared UseObjectives; doc 42 "Race objectives"): evaluated from run_heat to the
/// player's finish.
struct RaceObjectives {
    group: DataObjectives,
    feed: ObjectiveFeed,
    evaluating: bool,
    /// The volume changes since the last evaluation (IsInVolume is a live query, so a volume entered before counts).
    entered: Vec<u64>,
    exited: Vec<u64>,
    carry: f32,
}

impl RaceObjectives {
    fn new(race: &Race, trick_groups: crate::challenge_objectives::TrickGroups) -> Option<Self> {
        // Only the race's own hull is loaded: a name from another hull stays unresolved.
        let volumes = race.objective_volumes.iter().filter_map(|v| Some((v.name.clone(), split_id(v)?))).collect();
        let mut group = DataObjectives::new(&race.id, &race.objectives, volumes, trick_groups)?;
        group.set_flow(race.objective_flow);
        group.activate_flow();
        Some(Self { group, feed: ObjectiveFeed::default(), evaluating: false, entered: Vec::new(), exited: Vec::new(), carry: 0.0 })
    }

    fn step(&mut self, input: &FeedInput, world_steps: bool) -> Vec<GroupEvent> {
        for &v in input.exited {
            self.entered.retain(|&e| e != v);
            self.exited.push(v);
        }
        for &v in input.entered {
            self.exited.retain(|&e| e != v);
            self.entered.push(v);
        }
        let evaluate = self.evaluating && world_steps;
        let (entered, exited) = if evaluate { (std::mem::take(&mut self.entered), std::mem::take(&mut self.exited)) } else { Default::default() };
        let events = self.feed.step(&mut [&mut self.group], &FeedInput { entered: &entered, exited: &exited, ..*input }, evaluate);
        events.into_iter().map(|(_, e)| e).collect()
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct CompetitorRow {
    pub character: String,
    #[serde(default)]
    pub kind: u32,
    /// Kind 1: who the pick is from.
    #[serde(default)]
    pub pool: Vec<String>,
}

/// Names a rider for every pick from a group, nobody twice.
pub(crate) fn pick_from_groups(rows: &mut [CompetitorRow], seed: u64) {
    let mut rng = skate_core::living_world::rng::Rng::new(seed);
    let mut taken: Vec<String> = rows.iter().filter(|c| c.kind == 0).map(|c| c.character.clone()).collect();
    for c in rows.iter_mut().filter(|c| c.kind == 1) {
        let free: Vec<&String> = c.pool.iter().filter(|n| !taken.contains(n)).collect();
        if free.is_empty() {
            continue;
        }
        let name = free[rng.next_u32() as usize % free.len()].clone();
        taken.push(name.clone());
        (c.character, c.kind) = (name, 0);
    }
}

#[derive(Deserialize)]
struct File {
    #[serde(default)]
    races: Vec<Race>,
    #[serde(default)]
    map_items: Vec<TeamsFlag>,
}

#[derive(Deserialize)]
struct TeamsFlag {
    id: String,
    #[serde(default)]
    teams: bool,
}

pub(crate) fn load(assets: &std::path::Path) -> Result<Vec<Race>, String> {
    let path = assets.join("private/challenges.json");
    let file: File = serde_json::from_slice(&std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let mut races = file.races;
    for race in &mut races {
        race.teams = file.map_items.iter().any(|i| i.id == race.id && i.teams);
    }
    Ok(races)
}

fn centre(v: &Volume) -> [f32; 3] {
    v.volume.shape.oriented_box().center
}

fn split_id(v: &Volume) -> Option<u64> {
    u64::from_str_radix(&v.id, 16).ok()
}

/// The race's first heat as run parameters (the disc races have one heat each).
pub(crate) fn params(race: &Race) -> Result<Params, String> {
    let heat = race.heats.first().ok_or("no heat")?;
    let splits: Vec<Vec<u64>> = heat.legs.iter().map(|l| l.splits.iter().filter_map(split_id).collect()).collect();
    if splits.is_empty() || splits.iter().any(|s| s.is_empty()) {
        return Err(format!("{}: a leg without split triggers", race.id));
    }
    let mut p = Params::new(splits, heat.time_limit.unwrap_or(0) as f32, heat.time_limit_warning.unwrap_or(0) as f32,
        heat.killed_it_time.unwrap_or(0.0));
    p.end_time_bonus = heat.legs.iter().map(|l| l.end_time_bonus as f32).collect();
    // The AI competitors (kind 0, as `start` spawns them) and the player.
    p.competitors = race.competitors.iter().filter(|c| c.kind == 0).count() as u32 + 1;
    p.teams = race.teams;
    p.include_321 = heat.include_321.unwrap_or(true);
    p.gates = heat.gate_clock.as_ref().map(|g| skate_core::challenges::race_run::GateClock {
        seconds: g.seconds.clone(), max_missed: g.max_missed, looping: g.looping });
    if let Some(d) = race.team_intro_delay {
        p.team_intro_delay = d;
    }
    Ok(p)
}

pub(crate) struct RaceState {
    pub race: Race,
    /// A team row's two team names (race_shared setup_code @303-341).
    team_names: Option<[String; 2]>,
    /// The teams' logo textures (`contest_host::team_logo_assets`).
    team_logos: [String; 2],
    /// The hand port, and retail's race_shared while Graph Challenges is on (the port answers the queries).
    pub run: crate::challenge_graph_races::RaceDriver,
    pub tracker: RaceTracker,
    pub ai: Option<crate::race_ai_host::RaceAi>,
    tick_carry: f32,
    /// The local player's leaderboard name (`settings/player.json`).
    player_name: String,
    /// Seconds since the leaderboard rows were last refreshed.
    leaderboard_age: f32,
    /// The results screen's time and place, for the autopilot's result line.
    results: String,
    /// run_heat's pass speech, the seconds left on its delay, and each competitor's voice (None = the player or no
    /// voice).
    pass: skate_core::challenges::race_run::PassSpeech,
    pass_delay: Option<f32>,
    /// PlaySkaterSpeech lines queued for the presenter's cast table: (voice, speech id).
    speech: Vec<(u32, u32)>,
    voices: Vec<Option<u32>>,
    /// The leg whose gates show (ShowGates .. RemoveGates), how many of its gates lie behind the player, and whether
    /// the minimap group needs a refresh.
    gate_leg: Option<usize>,
    gates_passed: usize,
    gates_dirty: bool,
    /// The end dialog's results (build_results) and its pass flag (ShowWinHUD), waiting for `update` to open it; and
    /// whether the dialog is open for this race (its choice comes back as a race event).
    end_results: Option<(skate_core::challenges::results::ResultsView, bool)>,
    /// The player finished first: outro_nis plays the heat's NISOutroDefinition (b1078).
    first: bool,
    /// The outro is playing; the end dialog's results wait for its end.
    outro: Option<(skate_core::challenges::results::ResultsView, bool)>,
    /// Its scene goes on behind the end dialog.
    scene_behind: bool,
    dialog_open: bool,
    /// Seconds the dialog has been open (the autopilot answers it after `AUTOPILOT_DIALOG_SECONDS`).
    dialog_seconds: f32,
    killed: bool,
    /// The team intro plays: the start commands wait for its end (dynamic_character_nis.nischallengenotify).
    intro: Option<Vec<Command>>,
    /// nis_overview's intro group plays: its id and the held start commands.
    overview: Option<(String, Vec<Command>)>,
    /// Seconds the start has waited for the race's course (None = not waiting).
    course_wait: Option<f32>,
    objectives: Option<RaceObjectives>,
    /// The pause menu's Restart or Quit, for the next update.
    menu_request: Option<crate::challenge_menu::Request>,
}

#[derive(Resource, Default)]
pub(crate) struct Races {
    pub races: Vec<Race>,
    loaded: bool,
    generation: Option<u64>,
    pub run: Option<RaceState>,
    /// For the player autopilot (`autopilot.rs`): starts placed (TeleportToStart), the heat running (RaceStart to
    /// RaceStop), and the last finished race's result line.
    pub placements: u32,
    pub started: bool,
    /// Mission music triggers for the audio (eSk8MissionMusicTrigger codes, `game_audio::music_zones`).
    pub music: Vec<u8>,
    pub result: Option<String>,
    /// A hint's TeleportLocalPlayer is moving the player.
    hint_teleport: bool,
    graph: crate::challenge_graph_runtime::GraphCache,
    /// The fe_map_icons records (read at the first race start) and the gate icon rules (retail defaults).
    map_icons: Option<std::collections::BTreeMap<String, skate_data::challenge_map::MapIcon>>,
    gate_icons: skate_core::challenges::race::GateIcons,
}

impl RaceState {
    pub(crate) fn menu_request(&mut self, request: crate::challenge_menu::Request) {
        self.menu_request = Some(request);
    }

    /// The team that won, once the outro plays.
    pub(crate) fn winning_team(&self) -> Option<usize> {
        self.team_names.as_ref().filter(|_| self.outro.is_some() || self.scene_behind).map(|_| crate::nis_overlays::race_winner(self.run.team_points().1))
    }
}

impl Races {
    /// The races on `map` with a sign-up sphere, for the sign-up prompt (challenges.rs).
    pub(crate) fn offers<'a>(&'a self, map: Option<&'a std::path::Path>) -> impl Iterator<Item = crate::challenges::Offer> + 'a {
        self.races.iter().filter_map(move |r| r.sign_up.offer(&r.id, "races", Some(&r.map), r.title_id.as_ref(), r.title.as_ref(), map).map(|mut o| {
            o.team_size = r.teams.then(|| r.competitors.iter().filter(|c| c.kind == 0).count());
            o.team_gvr = r.team_row.gvr;
            o
        }))
    }
}

/// The AI riders' rows: the listed kind 0 competitors; on a team row the player's team first (Count - 1 slots, a joined
/// career teammate else a fill-in), as contests do (8256D4F0 runs for every row with the Teams flag, races too;
/// contest_host::rider_rows; doc 42 "Team contests").
pub(crate) fn rider_rows(race: &Race, teammates: &[String]) -> Vec<String> {
    let listed: Vec<String> = race.competitors.iter().filter(|c| c.kind == 0).map(|c| c.character.clone()).collect();
    if !race.teams {
        return listed;
    }
    let fill = crate::contest_host::FILL_INS;
    (0..listed.len().saturating_sub(1).min(fill.len())).map(|k| teammates.get(k).cloned().unwrap_or_else(|| fill[k].to_owned()))
        .chain(listed).collect()
}

const PLAYER: u32 = 0;
const RACE_FINISHED: &str = "ID_RACE_FINISHED";
const CHALLENGE_FAILED: &str = "ID_MISSION_CHALLENGE_FAILED";

fn tracker_for(heat: &Heat, tuning: RaceTuning) -> RaceTracker {
    let start = heat.start.slot(0)[3];
    let course = Course::new([start[0], start[1], start[2]], &heat.legs.iter().map(|l| l.splits.iter().map(centre).collect()).collect::<Vec<_>>());
    let mut tracker = RaceTracker::new(course, tuning);
    tracker.add_racer(PLAYER, None);
    tracker
}

#[allow(clippy::too_many_arguments)]
fn start(races: &mut Races, volumes: &mut crate::trigger_volumes::TriggerVolumes, best: f32, race: Race, assets: &std::path::Path, seed: u64, teammates: &[String],
    team_names: Option<[String; 2]>, graph: (Option<&std::path::Path>, Option<&crate::challenges::Challenges>))
    -> Vec<Command> {
    let mut race = race;
    pick_from_groups(&mut race.competitors, seed);
    let names = rider_rows(&race, teammates);
    let mut p = match params(&race) {
        Ok(p) => p,
        Err(e) => {
            warn!("SKATE_RACE {e}");
            return Vec::new();
        }
    };
    if races.map_icons.is_none() {
        races.map_icons = Some(skate_data::collections::Collections::load(assets).map(|c| skate_data::challenge_map::map_icons(&c)).unwrap_or_default());
    }
    for v in race.heats.iter().flat_map(|h| h.legs.iter()).flat_map(|l| l.splits.iter().chain(l.gates.iter().map(|g| &g.volume)))
        .chain(&race.objective_volumes) {
        if volumes.get(&v.id).is_none() {
            volumes.map.push(crate::trigger_volumes::TriggerVolume::from_record(&v.volume));
        }
    }
    info!("SKATE_RACE start {} splits={:?} limit={} killed_it={} best={best}", race.id,
        p.splits.iter().map(Vec::len).collect::<Vec<_>>(), p.time_limit, p.killed_it_time);
    let tracker = tracker_for(&race.heats[0], RaceTuning::default());
    p.competitors = names.len() as u32 + 1;
    info!("SKATE_RACE riders teams={} {names:?}", race.teams);
    let ai = crate::race_ai_host::RaceAi::load(assets, &race.id, &names, seed, !race.teams);
    let port = RaceRun::new(p, best);
    let mut run = match race_graph_run(&mut races.graph, graph.0, graph.1, &race, names.len(), best) {
        Some(g) => crate::challenge_graph_races::RaceDriver::with_graph(&race.id, port, g),
        None => crate::challenge_graph_races::RaceDriver::port(&race.id, port),
    };
    info!("SKATE_RACE {} graph={}", race.id, run.on_graph());
    let commands = run.start();
    let player_name = crate::multiplayer::local_player_name(assets);
    let looks = crate::race_ai_host::looks(assets);
    let profiles = std::fs::read(assets.join("private/living_world/skater_profiles.json"))
        .map(|b| crate::living_world::npc_voices(&b)).unwrap_or_default();
    let voices = std::iter::once(None).chain(names.iter().map(|r| looks.get(r).and_then(|l| profiles.get(&l.look).copied()))).collect();
    let objectives = (!race.objectives.is_empty()).then(|| RaceObjectives::new(&race, crate::challenge_objectives::trick_groups(assets))).flatten();
    races.run = Some(RaceState { menu_request: None, objectives, race, team_names, pass: Default::default(), pass_delay: None, speech: Vec::new(), voices, team_logos: Default::default(), run, tracker, ai, tick_carry: 0.0, player_name, leaderboard_age: 0.0, results: String::new(), gate_leg: None, gates_passed: 0, gates_dirty: false, end_results: None, first: false, outro: None, scene_behind: false, dialog_open: false, dialog_seconds: 0.0, killed: false, intro: None, overview: None, course_wait: None });
    commands
}

/// Graph Challenges for a race: the run on `race_shared`, or None (opt-in off, data missing, a mod changed the row, a
/// row the translation does not cover, the graph setting up another competitor count than the host); every reason but
/// the opt-in is logged.
fn race_graph_run(cache: &mut crate::challenge_graph_runtime::GraphCache, graph_assets: Option<&std::path::Path>,
    challenges: Option<&crate::challenges::Challenges>, race: &Race, ai: usize, best: f32) -> Option<crate::challenge_graph_races::GraphRace> {
    use crate::challenge_graph_races::{port_only, GraphRace, GRAPH};
    let assets = graph_assets?;
    let id = &race.id;
    if challenges.is_some_and(|c| c.mods.overrides.keys().any(|(_, o)| o == id)) {
        info!("SKATE_GRAPH_RACE {id}: a mod overrides its values, the hand port runs it");
        return None;
    }
    if let Some(why) = port_only(race) {
        info!("SKATE_GRAPH_RACE {id}: {why}, the hand port runs it");
        return None;
    }
    let loaded = crate::challenges::graph_data(cache, assets, GRAPH, "SKATE_GRAPH_RACE")?;
    let mut probe = GraphRace::for_challenge(id, loaded, best).map_err(|e| warn!("SKATE_GRAPH_RACE {e}; the hand port runs it")).ok()?;
    probe.start();
    if probe.competitors() != ai + 1 {
        info!("SKATE_GRAPH_RACE {id}: the graph sets up {} competitors, the host {}; the hand port runs it", probe.competitors(), ai + 1);
        return None;
    }
    GraphRace::for_challenge(id, loaded, best).map_err(|e| warn!("SKATE_GRAPH_RACE {e}; the hand port runs it")).ok()
}

/// dynamic_character_nis.stateenter (b1080 section 1): a team race plays its IntroNIS with team 1 in slots 1..3 and
/// team 2 after them (slots: the player 0, AI racer k at k + 1).
fn play_intro(state: &RaceState, presenter: &crate::presentation_run::Presenter) -> bool {
    let Some(intro) = state.race.intro_nis.as_ref().filter(|_| state.race.teams) else { return false };
    let racers = state.ai.as_ref().map_or(&[][..], |ai| &ai.racers[..]);
    let teams: Vec<usize> = std::iter::once(state.run.team_of(PLAYER)).chain(racers.iter().map(|r| state.run.team_of(r.ai.id))).collect();
    let mut looks = vec![None];
    looks.extend(racers.iter().map(|r| Some(r.look.clone())));
    crate::contest_host::play_outro(presenter, intro, skate_core::challenges::teams::intro_cast(&teams, 0), looks)
}

/// A new map: read the races once, drop a run from the old map, start `SKATE_RACE` if it is on this one; a sign-up
/// (the prompt at the race's sign-up sphere) starts its race when nothing else runs.
#[allow(clippy::too_many_arguments)]
fn arm(
    mut races: ResMut<Races>,
    mut challenges: ResMut<crate::challenges::Challenges>,
    config: Res<crate::config::Config>,
    map: Res<crate::map_transition::CurrentMap>,
    mut volumes: ResMut<crate::trigger_volumes::TriggerVolumes>,
    mut hud: ResMut<ChallengeHudState>,
    mut skater: ResMut<crate::physics::SkaterRuntime>,
    mut population: Option<ResMut<crate::living_world::PopulationState>>,
    mut signed: MessageReader<crate::challenges::ChallengeSignUp>,
    career: Option<Res<crate::career::CareerState>>,
    mut presenter: Option<ResMut<crate::presentation_run::Presenter>>,
    courses: Option<Res<crate::course_hulls::CourseHulls>>,
    living: Option<Res<crate::living_world::LivingWorldSettings>>,
    poster: Option<Res<crate::poster_host::PosterScreen>>,
) {
    let mut wanted = None;
    if races.generation != Some(map.generation) {
        races.generation = Some(map.generation);
        if !races.loaded {
            races.loaded = true;
            races.races = load(&config.asset_root).unwrap_or_else(|e| {
                info!("SKATE_RACES none ({e})");
                Vec::new()
            });
        }
        if let Some(run) = races.run.take() {
            info!("SKATE_RACE {} dropped by the map change", run.race.id);
            crate::contest_host::stop_intro(run.intro.is_some() || run.outro.is_some() || run.scene_behind, presenter.as_deref());
            if let Some(p) = presenter.as_deref_mut().filter(|_| run.overview.is_some() || run.objectives.is_some()) {
                p.manager.remove_owner(&run.race.id, &mut p.handlers);
            }
            *hud = ChallengeHudState::default();
        }
        let count = races.races.iter().filter(|r| map.path.as_deref().is_some_and(|p| crate::teleport_menu::same_map(p, &r.map))).count();
        info!("SKATE_RACES map={} races={count}", map.name);
        wanted = std::env::var("SKATE_RACE").ok();
    }
    let busy = races.run.is_some() || challenges.run.is_some() || challenges.tutorial.is_some();
    for s in signed.read().filter(|s| s.body == crate::trigger_volumes::PLAYER && races.races.iter().any(|r| r.id == s.challenge)) {
        if busy {
            info!("SKATE_RACE sign-up {} ignored: a challenge is running", s.challenge);
        } else {
            info!("SKATE_RACE sign-up {}", s.challenge);
            wanted.get_or_insert_with(|| s.challenge.clone());
        }
    }
    let Some(wanted) = wanted else { return };
    let on_map: Vec<Race> = races.races.iter()
        .filter(|r| map.path.as_deref().is_some_and(|p| crate::teleport_menu::same_map(p, &r.map))).cloned().collect();
    let Some(race) = on_map.into_iter().find(|r| r.id == wanted) else {
        info!("SKATE_RACE {wanted} is not on {}", map.name);
        return;
    };
    let best = challenges.records.get(&race.id).best_time.unwrap_or(0.0);
    // The line-up shuffle (which character stands on which start slot) is rolled new at every start; one authority
    // picks it (b987 §3).
    let seed = crate::race_ai_host::start_seed(map.generation);
    let joined = career.as_deref().map(|c| crate::poster_host::joined(&c.career.team)).unwrap_or_default();
    let teammates = match poster.as_deref() {
        Some(p) => p.riders(&race.id, joined),
        None => joined,
    };
    // setup_code @303-341: a single player race names team 1 after the player's team and team 2 from TeamNames; it
    // has no IsGVR branch.
    let team_names = race.teams.then(|| crate::contest_host::team_display_names(&crate::contest_host::TeamsRow { gvr: false, ..race.team_row.clone() },
        skater.animation.regular_stance(), career.as_deref().map(|c| c.career.team.name.as_str()), seed as usize));
    let graph = (crate::challenges::graph_assets(living.as_deref(), &config), Some(&*challenges));
    let commands = start(&mut races, &mut volumes, best, race, &config.asset_root, seed, &teammates, team_names, graph);
    if let Some(r) = races.run.as_mut().filter(|r| r.race.teams) {
        r.team_logos = crate::contest_host::team_logo_assets(&r.race.team_row, career.as_deref().and_then(|c| c.career.team.logo.as_deref()),
            !skater.animation.regular_stance());
    }
    if let Some(state) = races.run.as_mut() {
        let id = state.race.id.clone();
        if let Some(group) = crate::challenge_objectives::start_presentation(presenter.as_deref_mut(), &id, "intro", &state.race.intro) {
            info!("SKATE_RACE {id} intro presentation {group}");
            state.overview = Some((group, commands));
            return;
        }
    }
    if let (Some(state), Some(p)) = (races.run.as_mut(), presenter.as_deref()) {
        if play_intro(state, p) {
            info!("SKATE_RACE {} intro {}", state.race.id, state.race.intro_nis.as_ref().map_or("", |s| s.scene.as_str()));
            state.intro = Some(commands);
            state.course_wait = Some(0.0);
            return;
        }
    }
    // The race's course (its own hulls) must be in before anyone is placed, as for the contests (doc 42).
    if let Some(state) = races.run.as_mut().filter(|s| courses.as_deref().is_some_and(|c| !c.ready_for(&s.race.id, &[]))) {
        info!("SKATE_COURSE {}: waiting for the course before the start", state.race.id);
        state.intro = Some(commands);
        state.course_wait = Some(0.0);
        return;
    }
    apply(&mut races, &mut challenges, &mut skater, &mut hud, None, population.as_deref_mut(), commands);
}

fn update(
    mut races: ResMut<Races>,
    mut challenges: ResMut<crate::challenges::Challenges>,
    mut skater: ResMut<crate::physics::SkaterRuntime>,
    mut hud: ResMut<ChallengeHudState>,
    mut central: MessageWriter<crate::hud_central::CentralMessage>,
    mut entered: MessageReader<crate::trigger_volumes::TriggerEntered>,
    mut career: MessageWriter<crate::career::ChallengeResult>,
    time: Res<Time>,
    (mut population, index, transforms, mut clocks, volumes, mut commands_ecs): (
        Option<ResMut<crate::living_world::PopulationState>>,
        Option<Res<crate::living_world::npc_skaters::NpcSkaterIndex>>,
        Query<(&Transform, Option<&crate::living_world::npc_sim::NpcSim>)>,
        Query<&mut crate::living_world::npc_skaters::NpcRaceClock>,
        Res<crate::trigger_volumes::TriggerVolumes>,
        Commands,
    ),
    mut minimap: Option<ResMut<crate::hud_minimap::MinimapIcons>>,
    mut ribbons: Option<ResMut<crate::visual_indicators::RaceIndicators>>,
    mut end_dialog: Option<ResMut<crate::end_dialog_host::EndDialogScreen>>,
    (autopilot, mut presenter, courses, mut scene_dialog): (Option<Res<crate::autopilot::Autopilot>>, Option<ResMut<crate::presentation_run::Presenter>>,
        Option<Res<crate::course_hulls::CourseHulls>>, Option<ResMut<crate::nis_player::SceneEndDialog>>),
) {
    let entered: Vec<u64> = entered.read().filter(|e| e.body == crate::trigger_volumes::PLAYER)
        .filter_map(|e| u64::from_str_radix(&e.volume, 16).ok()).collect();
    let Some(state) = races.run.as_mut() else { return };
    if hud.team_logos != state.team_logos {
        hud.team_logos.clone_from(&state.team_logos);
    }
    let names = state.team_names.clone().unwrap_or_default();
    if hud.team_names != names {
        hud.team_names = names;
    }
    let mut held = Vec::new();
    // nis_overview.presentationeventgroupfinished -> wait_for_assetload -> the team intro or the course wait.
    if let Some((group, _)) = state.overview.as_ref() {
        if !presenter.as_deref_mut().is_none_or(|p| p.take_finished(group)) {
            return;
        }
        let Some((_, commands)) = state.overview.take() else { return };
        info!("SKATE_RACE {} intro presentation ended", state.race.id);
        if presenter.as_deref().is_some_and(|p| play_intro(state, p)) {
            info!("SKATE_RACE {} intro {}", state.race.id, state.race.intro_nis.as_ref().map_or("", |s| s.scene.as_str()));
        }
        state.intro = Some(commands);
        state.course_wait = Some(0.0);
        return;
    }
    if let Some(waited) = state.course_wait {
        let ready = courses.as_deref().is_none_or(|c| c.ready_for(&state.race.id, &[]));
        if !ready && waited < crate::contest_host::COURSE_WAIT_SECONDS {
            state.course_wait = Some(waited + time.delta_secs());
            return;
        }
        if !ready {
            warn!("SKATE_COURSE {}: course not ready after {} s, starting without it", state.race.id, crate::contest_host::COURSE_WAIT_SECONDS);
        }
        state.course_wait = None;
    }
    if state.intro.is_some() {
        if presenter.as_deref().and_then(|p| p.nis.lock().ok().map(|h| h.finished)) == Some(false) {
            return;
        }
        info!("SKATE_RACE {} intro ended", state.race.id);
        held = state.intro.take().unwrap_or_default();
    }
    // Gate hits: the furthest gate of the shown leg the player entered (a skipped gate counts as passed).
    if let Some(gates) = state.gate_leg.and_then(|l| state.race.heats[0].legs.get(l)).map(|l| &l.gates) {
        for volume in &entered {
            if let Some(i) = gates.iter().position(|g| split_id(&g.volume) == Some(*volume)) {
                if i + 1 > state.gates_passed {
                    state.gates_passed = i + 1;
                    state.gates_dirty = true;
                }
            }
        }
    }
    let mut commands = held;
    if let Some(request) = state.menu_request.take() {
        commands.extend(state.run.handle(match request {
            crate::challenge_menu::Request::Restart => Event::RestartChallenge,
            crate::challenge_menu::Request::Quit => Event::Abandon,
        }));
    }
    for volume in entered {
        commands.extend(state.run.handle(Event::TriggerEnter { volume }));
    }
    state.tick_carry += time.delta_secs() * TICKS_PER_SECOND;
    // run_heat.timerexpired @374-381: the PlayerPassedDelayID timer clears the way for the next pass line.
    if let Some(left) = state.pass_delay.as_mut() {
        *left -= time.delta_secs();
        if *left <= 0.0 {
            state.pass_delay = None;
            state.pass.delay_ok = true;
        }
    }
    let mut ticked = false;
    while state.tick_carry >= 1.0 {
        state.tick_carry -= 1.0;
        commands.extend(state.run.tick());
        ticked = true;
    }
    if ticked {
        let feet = crate::trigger_volumes::player_points(&skater)[0];
        let elapsed = state.run.elapsed();
        let mut positions = match (state.ai.as_ref(), index.as_deref()) {
            (Some(ai), Some(index)) => ai.positions(index, &transforms),
            _ => Default::default(),
        };
        positions.insert(PLAYER, feet);
        state.tracker.update(|id| positions.get(&id).copied(), |_| elapsed);
        state.run.set_etas(|| state.tracker.racers.iter().map(|r| (r.id, r.eta)).collect());
        if state.run.state() == State::RunHeat {
            race_stats_dpos(state.tracker.rank(PLAYER), state.tracker.racers.len(), elapsed, state.run.params().killed_it_time, &mut hud);
        }
        if let (Some(ai), Some(index), Some(pop)) = (state.ai.as_mut(), index.as_deref(), population.as_deref()) {
            let finished = ai.step(&state.race.heats[0], &volumes, &positions, &mut state.tracker, PLAYER, elapsed, pop.world.tick(), index,
                &mut clocks, &mut commands_ecs);
            for competitor in finished {
                commands.extend(state.run.handle(Event::OpponentFinished { competitor }));
            }
        }
    }
    // outro_nis.stateenter@0-57 (b1078): first place plays the heat's outro; its end (played out or skipped alike,
    // b1084) goes on to cleanup (Continue). A win scene opens the end dialog first and goes on behind it (doc 43 "Win
    // scenes and the photo flash").
    if let Some(state) = races.run.as_mut() {
        if state.end_results.is_some() && state.first && state.outro.is_none() {
            let outro = state.race.heats.first().and_then(|h| h.outro_nis.clone());
            if let (Some(outro), Some(p)) = (outro, presenter.as_deref()) {
                // RoundStandings[i].Player - 1 in finish order (outro_nis.stateenter@19-57, b1078).
                // Slots: the player 0, AI racer k at k + 1 (the start slot order).
                let mut rows = standings(state);
                rows.sort_by(|a, b| a.finish.unwrap_or(f32::MAX).total_cmp(&b.finish.unwrap_or(f32::MAX)).then(a.id.cmp(&b.id)));
                let slot = |id: u32| if id == PLAYER { 0 } else {
                    state.ai.as_ref().and_then(|ai| ai.racers.iter().position(|r| r.ai.id == id)).map_or(-1, |k| k as i32 + 1)
                };
                let cast = rows.iter().map(|r| slot(r.id)).collect();
                let mut looks = vec![None];
                looks.extend(state.ai.iter().flat_map(|ai| ai.racers.iter().map(|r| Some(r.look.clone()))));
                if crate::contest_host::play_outro(p, &outro, cast, looks) {
                    info!("SKATE_RACE {} outro {}", state.race.id, outro.scene);
                    if let Some(s) = scene_dialog.as_deref_mut().filter(|_| end_dialog.as_deref().is_some_and(|d| d.available)) {
                        s.host(&outro.scene);
                    }
                    state.outro = state.end_results.take();
                }
            }
        }
        if state.outro.is_some() {
            if scene_dialog.as_deref_mut().is_some_and(|s| s.take_due()) {
                state.end_results = state.outro.take();
                (state.first, state.scene_behind) = (false, true);
                state.run.outro_dialog();
            } else if presenter.as_deref().and_then(|p| p.nis.lock().ok().map(|h| h.finished)) != Some(false) {
                info!("SKATE_RACE {} outro ended", state.race.id);
                state.outro = None;
                state.first = false;
                commands.extend(state.run.handle(Event::Continue));
            }
        }
    }
    // The end dialog: open it with the results, or continue at once without its movies; the player's choice comes back.
    if let Some(state) = races.run.as_mut() {
        if let Some((view, passed)) = state.end_results.take() {
            match end_dialog.as_deref_mut().filter(|d| d.available) {
                Some(d) => {
                    use skate_core::challenges::end_dialog::{CHANGE_DIFFICULTY, CONTINUE_RETRY, NONE, RETRY_QUIT};
                    d.dialog.passed = passed;
                    d.dialog.killed = state.killed;
                    // Slots: Continue_Retry, Retry_Quit, ChangeDifficulty after a loss (build_results@446-467).
                    d.dialog.slots = [CONTINUE_RETRY, RETRY_QUIT, if passed { NONE } else { CHANGE_DIFFICULTY }, NONE];
                    d.title = state.race.title_id.clone();
                    d.results = Some(view);
                    d.team_results = team_race_results(state);
                    d.open = true;
                    d.choice = None;
                    state.dialog_open = true;
                    state.dialog_seconds = 0.0;
                    info!("SKATE_RACE {} end dialog {:?}", state.race.id, d.movie());
                }
                None => commands.extend(state.run.handle(Event::Continue)),
            }
        } else if state.dialog_open {
            use skate_core::challenges::end_dialog::Action;
            // The autopilot has no pad: it continues for the player after a short look at the dialog (ours, test runs).
            state.dialog_seconds += time.delta_secs();
            if autopilot.as_ref().is_some_and(|a| a.requested) && state.dialog_seconds > AUTOPILOT_DIALOG_SECONDS {
                if let Some(d) = end_dialog.as_deref_mut().filter(|d| d.choice.is_none()) {
                    info!("SKATE_RACE {} end dialog: the autopilot continues", state.race.id);
                    d.choice = Some(Action::Continue);
                    d.open = false;
                }
            }
            match end_dialog.as_deref_mut().and_then(|d| d.choice.take()) {
                Some(Action::Continue) => {
                    state.dialog_open = false;
                    commands.extend(state.run.handle(Event::Continue));
                }
                Some(Action::Retry { .. }) => {
                    state.dialog_open = false;
                    commands.extend(state.run.handle(Event::Retry));
                }
                _ => {}
            }
            if !state.dialog_open {
                crate::contest_host::stop_intro(std::mem::take(&mut state.scene_behind), presenter.as_deref());
                if let Some(d) = end_dialog.as_deref_mut() {
                    d.results = None;
                }
            }
        }
    }
    let messages = apply(&mut races, &mut challenges, &mut skater, &mut hud, Some(&mut career), population.as_deref_mut(), commands);
    // PlaySkaterSpeech (82843C58 -> cMsgPlayMissionSpeech): the queued lines on their racers' voices.
    if let Some(state) = races.run.as_mut().filter(|s| !s.speech.is_empty()) {
        for (character, id) in std::mem::take(&mut state.speech) {
            if presenter.as_deref().and_then(|p| p.cast_line(character, id, -1)).is_none() {
                info!("SKATE_RACE pass speech {id} by {character}: no main-cast event");
            }
        }
    }
    if races.run.as_ref().is_some_and(|s| s.gates_dirty) || races.run.is_none() {
        if let Some(ribbons) = ribbons.as_deref_mut() {
            gate_ribbons(&races, ribbons);
        }
    }
    if let Some(minimap) = minimap.as_deref_mut() {
        gate_icons(&mut races, minimap);
    }
    for m in messages {
        central.write(m);
    }
    if let Some(state) = races.run.as_ref() {
        if hud.is_shown(Component::Timer) {
            let (text, flag) = skate_core::challenges::timers::hud_text(state.run.limit_ticks().unwrap_or(0));
            if hud.timer_text != text || hud.timer_flag != flag {
                hud.timer_text = text;
                hud.timer_flag = flag;
            }
        }
        countdown_hud(&state.run, &mut hud);
    }
    if let Some(state) = races.run.as_mut() {
        state.leaderboard_age += time.delta_secs();
        if hud.is_shown(Component::Leaderboard) && state.leaderboard_age >= state.tracker.tuning.hud_refresh_seconds {
            state.leaderboard_age = 0.0;
            leaderboard_rows(&state.tracker, state.run.elapsed(), &mut hud);
        }
    }
}

/// The race's gate ribbons (`VisualIndicators.AddTriggerIndicator` at the countdown, research
/// race-gate-ribbon-anchor.md): every gate of the shown leg with its own ribbon, fitted to the gate box; the finish with
/// the final ribbon (one leg: red) or the leg finish one (green), replacing a gate on the same volume (keyed by volume,
/// the last add wins). Passed gates keep theirs (their Time_Bonus is 0). Cleared with the gates and at the race end.
fn gate_ribbons(races: &Races, ribbons: &mut crate::visual_indicators::RaceIndicators) {
    const GATE_INDICATOR: &str = "Hash_624E29026A97C02E";
    let leg = races.run.as_ref().and_then(|s| Some((s, s.gate_leg?))).and_then(|(s, l)| Some((s, l, s.race.heats[0].legs.get(l)?)));
    let Some((state, leg_index, leg)) = leg else {
        if !ribbons.0.is_empty() {
            ribbons.0.clear();
        }
        return;
    };
    let placement = |v: &Volume, key: &str, colour: Option<String>| {
        let b = v.volume.shape.oriented_box();
        let a = b.axes;
        crate::visual_indicators::Placement { key: key.to_owned(), locator: String::new(),
            matrix: [[a[0][0], a[0][1], a[0][2], 0.0], [a[1][0], a[1][1], a[1][2], 0.0], [a[2][0], a[2][1], a[2][2], 0.0],
                [b.center[0], b.center[1], b.center[2], 1.0]],
            style: None, colour, always: true, fit: Some(b.half_extents) }
    };
    let mut by_volume: Vec<(String, crate::visual_indicators::Placement)> = leg.gates.iter()
        .filter_map(|g| g.ribbon.as_ref().map(|r| (g.volume.id.clone(), placement(&g.volume, &r.indicator, r.colour.clone()))))
        .collect();
    if let Some(finish) = leg.splits.last() {
        let last_leg = leg_index + 1 >= state.race.heats[0].legs.len();
        let key = leg.gates.iter().find_map(|g| g.ribbon.as_ref()).map_or(GATE_INDICATOR.to_owned(), |r| r.indicator.clone());
        by_volume.retain(|(id, _)| *id != finish.id);
        by_volume.push((finish.id.clone(), placement(finish, &key, Some(if last_leg { "red" } else { "green" }.to_owned()))));
    }
    ribbons.0 = by_volume.into_iter().map(|(_, p)| p).collect();
    info!("RACE_RIBBONS leg {leg_index}: {} ribbons", ribbons.0.len());
}

/// The race's minimap group (`race`, retail's MiniMapManager group C): the next gates of the shown leg and the finish
/// (`skate_core::challenges::race::visible_gates`); gone when the gates are removed or the race ends.
fn gate_icons(races: &mut Races, minimap: &mut crate::hud_minimap::MinimapIcons) {
    const GROUP: &str = "race";
    let Some(state) = races.run.as_mut() else {
        minimap.remove(GROUP);
        return;
    };
    if !std::mem::take(&mut state.gates_dirty) {
        return;
    }
    let Some(leg) = state.gate_leg.and_then(|l| state.race.heats[0].legs.get(l)) else {
        minimap.remove(GROUP);
        return;
    };
    let records = races.map_icons.as_ref();
    let rules = &races.gate_icons;
    let icon = |id: String, record: &str, v: &Volume| {
        let r = records.and_then(|m| skate_data::challenge_map::map_icon(m, record))?;
        let c = centre(v);
        Some(skate_core::minimap::Icon { id, texture: r.texture.clone(), position: [c[0], c[2]], angle: 0.0, scale: 1.0, fade: true,
            max_distance: r.max_distance, colour: [1.0; 4] })
    };
    let (window, finish) = skate_core::challenges::race::visible_gates(state.gates_passed, leg.gates.len(), rules.max_icons);
    let mut icons: Vec<_> = window.filter_map(|i| icon(format!("{GROUP}:gate{i}"), &rules.gate, &leg.gates[i].volume)).collect();
    if finish {
        icons.extend(leg.splits.last().and_then(|v| icon(format!("{GROUP}:finish"), &rules.checkpoint, v)));
    }
    info!("RACE_MINIMAP gates passed {} of {}: {} icons (records {})", state.gates_passed, leg.gates.len(), icons.len(), records.map_or(0, |m| m.len()));
    minimap.set(GROUP, icons);
}

/// How long the end dialog shows before the autopilot continues (ours).
const AUTOPILOT_DIALOG_SECONDS: f32 = 3.0;

/// C.PlaceHigherToWin: the places that win the race (retail 1; end_heat@213-244).
const PLACE_TO_WIN: u32 = 1;

/// The place that wins: retail 1; `SKATE_RACE_PLACE_TO_WIN=<n>` (a test switch) lets any place up to n win, so the won
/// end dialog and its results table can be checked without a won race.
fn place_to_win() -> u32 {
    static PLACE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *PLACE.get_or_init(|| std::env::var("SKATE_RACE_PLACE_TO_WIN").ok().and_then(|v| v.trim().parse().ok()).filter(|n| *n >= 1).unwrap_or(PLACE_TO_WIN))
}

/// end_heat's RoundStandings input: the player and every AI racer, with finish times and estimates (names: the
/// player's leaderboard name, the racers' name ids).
fn standings(state: &RaceState) -> Vec<skate_core::challenges::results::Standing> {
    let entry = |id: u32, name: String, local: bool| {
        let r = state.tracker.racer(id);
        skate_core::challenges::results::Standing { id, name, local, finish: r.and_then(|r| r.finish_time), eta: r.map_or(0.0, |r| r.eta) }
    };
    let mut out = vec![entry(PLAYER, format!("#{}", state.player_name), true)];
    if let Some(ai) = state.ai.as_ref() {
        out.extend(ai.racers.iter().map(|r| entry(r.ai.id, r.name_id.clone(), false)));
    }
    out
}

/// build_results with teams (race_shared build_results.stateenter @3-414, read by main 2026-12-19; b1093 2.3): team
/// rows ranked by TeamData (the heat's points), the round tables (PlaceNameScoreTime) list each team's racers in
/// HeatTimeSorter order (finishers by time, then the rest) with their race points.
fn team_race_results(state: &RaceState) -> Option<skate_core::challenges::results::TeamResultsView> {
    use skate_core::challenges::results::{TeamHeader, TeamResultsView, TeamRow, LAYOUT_PLACE_NAME_SCORE_TIME};
    let names = state.team_names.as_ref()?;
    let (points, leader) = state.run.team_points();
    // end_heat @486-539: no leader (a tie with no finisher) = both teams rank 2.
    let rank = |t: usize| if leader == Some(t) { 1 } else { 2 };
    let teams = [0, 1].map(|t| TeamHeader { name: names[t].clone(), place: rank(t), score: points[t] as i32, rounds_won: 0 });
    let heat = state.run.heat_points();
    let tables = [0, 1].map(|t| {
        let mut rows: Vec<(Option<f32>, TeamRow)> = standings(state).into_iter().filter(|s| state.run.team_of(s.id) == t)
            .map(|s| {
                let score = heat.iter().find(|(c, _)| *c == s.id).map_or(0, |(_, p)| *p) as i32;
                (s.finish, TeamRow { name: s.name, score, value: 0.0, local: s.local, time: Some(s.finish.unwrap_or(-1.0)) })
            })
            .collect();
        rows.sort_by(|a, b| match (a.0, b.0) {
            (Some(x), Some(y)) => x.total_cmp(&y),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        });
        rows.into_iter().map(|(_, r)| r).collect()
    });
    Some(TeamResultsView { title: "ID_CHALLENGE_COMMON_ROUND_RESULTS".into(), final_results: false,
        local_team: state.run.team_of(PLAYER), layout: LAYOUT_PLACE_NAME_SCORE_TIME, teams, tables, logos: state.team_logos.clone() })
}

/// RaceStats_Tick's DPO writes (82560468, b1101, recomp trace b1101_team_race): only with the TeamsEnabled position
/// DPO; a single player race writes (place, racers) into slot 1 and (elapsed, max(KilledItTime - elapsed, 0)) into
/// slot 0 every tick.
/// setup_code @611-629: LeaderboardHUDSetVariantString with TrickForTime's line, else the downhill one.
fn race_variant(race_type: i32) -> &'static str {
    if race_type == RACE_TYPE_TRICK_FOR_TIME { "ID_RACE_VARIANT_TRICKFORTIME" } else { "ID_RACE_VARIANT_DOWNHILL" }
}

/// Race.eRaceType.TrickForTime (82855BC8).
const RACE_TYPE_TRICK_FOR_TIME: i32 = 1;

fn race_stats_dpos(place: i32, racers: usize, elapsed: f32, killed_it_time: f32, hud: &mut ChallengeHudState) {
    if !hud.dpo.iter().any(|d| d.title == "ID_DPO_POSITION") {
        return;
    }
    let mut write = |slot: usize, numerator: f32, denominator: f32| {
        if let Some(v) = hud.dpo[slot].value.as_mut() {
            if (v.numerator, v.denominator) != (numerator, denominator) {
                (v.numerator, v.denominator) = (numerator, denominator);
            }
        }
    };
    if place > 0 {
        write(1, place as f32, racers as f32);
    }
    write(0, elapsed, (killed_it_time - elapsed).max(0.0));
}

/// A row's time: a finished racer's finish time, the leader's running race time, everyone else's gap behind the leader
/// (retail as the user describes it, 2026-11-09).
fn row_time(rank: i32, finish_time: Option<f32>, gap: f32, elapsed: f32) -> f32 {
    finish_time.unwrap_or(if rank == 1 { elapsed } else { gap })
}

/// A row's time text: a gap gets a leading `+` (retail's row text forces the sign for unfinished non-leader rows,
/// `8265DFD8` -> `sub_8265DDF8` flag 1); the leader's race time and finish times have none. A zero time is the leader
/// text (8265DDF8: |t| <= FLT_EPSILON reads `ID_RACE_LEADER`, b1083).
fn row_text(rank: i32, finished: bool, time: f32) -> String {
    if time.abs() <= f32::EPSILON {
        return "ID_RACE_LEADER".into();
    }
    let text = skate_core::challenges::dpo::time_text(time);
    if finished || rank == 1 { text } else { format!("+{text}") }
}

/// The tracker's standings into the leaderboard rows: rank and [`row_time`] (82560170 pushes rank and gap, b973 §6).
/// NOT RETAIL YET: the row's time text (data-block native 8265E510's sprintf) is not decoded; it uses the DPO time
/// text (b997 §4).
fn leaderboard_rows(tracker: &RaceTracker, elapsed: f32, hud: &mut ChallengeHudState) {
    let mut next = hud.leaderboard.rows.clone();
    for row in &mut next {
        let Some(r) = tracker.racer(row.id) else { continue };
        if r.rank > 0 {
            row.rank = r.rank;
        }
        let score = row_time(r.rank, r.finish_time, r.gap, elapsed);
        row.score = score;
        row.score_text = row_text(r.rank, r.finish_time.is_some(), score);
    }
    if next != hud.leaderboard.rows {
        hud.leaderboard.rows = next;
    }
}

/// The 3-2-1-GO (b995 item 4): the whole seconds left on the run's HUD countdown, GO (0) from the start until
/// `go_display_time` into the race, then hidden. Writes only on a change.
fn countdown_hud(run: &RaceRun, hud: &mut ChallengeHudState) {
    let seconds = match run.countdown_hud_ticks() {
        Some(ticks) => Some((ticks.max(0) + TICKS_PER_SECOND as i32 - 1) / TICKS_PER_SECOND as i32),
        None if hud.is_shown(Component::Countdown) && run.state() == State::RunHeat && run.elapsed() < run.params().go_display_time => Some(0),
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
}

/// Carries out the run's commands; returns the central messages to show.
fn apply(
    races: &mut Races,
    challenges: &mut crate::challenges::Challenges,
    skater: &mut crate::physics::SkaterRuntime,
    hud: &mut ChallengeHudState,
    mut career: Option<&mut MessageWriter<crate::career::ChallengeResult>>,
    mut population: Option<&mut crate::living_world::PopulationState>,
    commands: Vec<Command>,
) -> Vec<crate::hud_central::CentralMessage> {
    let mut messages = Vec::new();
    let Some(state) = races.run.as_mut() else { return messages };
    let (mut finished, mut changed) = (None, false);
    let mut i = 0;
    while i < commands.len() {
        let command = commands[i].clone();
        i += 1;
        let id = state.race.id.clone();
        match command {
            Command::TeleportToStart => {
                let slot = state.race.heats[0].start.slot(PLAYER as usize);
                info!("SKATE_RACE {id} teleport to slot 0 {:?}", &slot[3][..3]);
                if let Err(e) = skater.travel_ex(slot, None, true) {
                    warn!("SKATE_RACE teleport {e}");
                }
                races.placements += 1;
                if let (Some(ai), Some(pop)) = (state.ai.as_mut(), population.as_deref_mut()) {
                    ai.place(&state.race.heats[0], pop);
                }
            }
            Command::RaceReset => {
                state.tracker = tracker_for(&state.race.heats[0], state.tracker.tuning);
                if let Some(ai) = state.ai.as_ref() {
                    ai.add_to(&mut state.tracker);
                }
                // outro_nis.hudretry@65-72 ResetObjectives; the first heat's group is fresh anyway.
                if let Some(o) = state.objectives.as_mut() {
                    o.group.reset_only();
                }
            }
            Command::MusicTrigger(code) => races.music.push(code),
            Command::RaceStart => {
                races.started = true;
                if let Some(ai) = state.ai.as_mut() {
                    ai.go();
                }
                if let Some(o) = state.objectives.as_mut() {
                    // run_heat.stateenter@199-207 SetEvaluationStatus(true).
                    o.evaluating = true;
                }
            }
            Command::RaceStop => {
                races.started = false;
                if let Some(ai) = state.ai.as_mut() {
                    ai.stop();
                }
            }
            Command::RaceSetProgress { leg, split } => {
                info!("SKATE_RACE {id} split leg={leg} split={split}");
                state.tracker.set_progress(PLAYER, leg, split);
            }
            Command::RaceFinishPlayer { time } => {
                info!("SKATE_RACE {id} finish time={time:.2} rank={}", state.tracker.rank(PLAYER));
                state.tracker.finish(PLAYER, time);
                if let Some(o) = state.objectives.as_mut() {
                    // The objective tick runs before the trigger update in a step and this message is handled before
                    // the next tick: the finish crossing itself is never evaluated (doc 42 "Race objectives").
                    o.evaluating = false;
                }
            }
            Command::StartTimerHud { .. } => hud.show(Component::Timer, true),
            // setup_heat's DPOs (b995 items 2a / 2b): the KilledIt time when the heat has one; the position with TeamsEnabled.
            Command::DpoKilledItTime(t) => {
                hud.dpo[0] = DpoSlot { title: "ID_CHALLENGE_RACE_KILLED_IT_TIME".into(), icon: dpo::icon::KILLED_IT,
                    value: Some(DpoValue { format: DpoFormat::Time.value(), numerator: 0.0, denominator: t }), ..Default::default() };
                hud.two_dpos = false;
                hud.show(Component::Dpo, true);
            }
            Command::DpoPosition { of, second } => {
                hud.two_dpos = second;
                let slot = usize::from(second);
                hud.dpo[slot] = DpoSlot { title: "ID_DPO_POSITION".into(), icon: dpo::icon::CHALLENGE,
                    value: Some(DpoValue { format: DpoFormat::Ints.value(), numerator: 1.0, denominator: of as f32 }), ..Default::default() };
                hud.show(Component::Dpo, true);
            }
            // The pass timer only plays the pass speech; the DPOs move in `race_stats_dpos` (b1101).
            Command::RacePassTimerUpdate => {
                let mut order: Vec<u32> = state.tracker.racers.iter().map(|r| r.id).collect();
                order.sort_by_key(|&c| state.tracker.rank(c));
                // Without teams every racer is on team 0 (828463D8: slot +0x70 = -1, plus 1), so a passed racer says 911.
                let teams = state.race.teams;
                let order: Vec<(u32, usize)> = order.into_iter().map(|c| (c, if teams { state.run.team_of(c) } else { 0 })).collect();
                let heat = &state.race.heats[0];
                if let Some((who, speech)) = state.pass.check(&order, PLAYER, heat.race_speech_ai_pass_code) {
                    state.pass_delay = Some(heat.race_speech_ai_pass_delay as f32);
                    let voice = state.voices.get(who as usize).copied().flatten();
                    match voice {
                        Some(character) => state.speech.push((character, speech as u32)),
                        None => info!("SKATE_RACE {} pass speech {speech} by {who}: no voice", state.race.id),
                    }
                }
            }
            Command::DpoHide => {
                hud.show(Component::Dpo, false);
                hud.two_dpos = false;
            }
            // NOT RETAIL YET: the race rows' CentralMessageHALIDTeamIndication is not exported, so no banner shows.
            Command::TeamBanner => info!("SKATE_RACE {id} team banner (team {})", state.run.team_of(PLAYER)),
            Command::RaceFinishedMessage => messages.push(crate::hud_central::CentralMessage::new(RACE_FINISHED)),
            Command::TimeUpMessage => messages.push(crate::hud_central::CentralMessage::new(CHALLENGE_FAILED)),
            Command::Banner(Banner::OwnedIt, shown) => hud.show(Component::OwnedIt, shown),
            Command::Banner(Banner::KilledIt, shown) => {
                state.killed |= shown;
                hud.show(Component::KilledIt, shown);
            }
            Command::Banner(Banner::Failed, _) => {}
            Command::RemoveGates => {
                hud.show(Component::Timer, false);
                (state.gate_leg, state.gates_dirty) = (None, true);
            }
            Command::ShowGates { leg } => (state.gate_leg, state.gates_passed, state.gates_dirty) = (Some(leg), 0, true),
            Command::Leaderboard(false) => {
                hud.show(Component::Timer, false);
                hud.show(Component::Leaderboard, false);
            }
            // setup_heat: the standings, one row per racer, shown until cleanup_heat (b995 item 1).
            Command::Leaderboard(true) => {
                let mut rows = vec![LeaderboardRow { id: PLAYER, rank: 1, score: -1.0, name: format!("#{}", state.player_name), highlight: true,
                    ..Default::default() }];
                if let Some(ai) = state.ai.as_ref() {
                    rows.extend(ai.racers.iter().map(|r| LeaderboardRow { id: r.ai.id, rank: r.ai.id as i32 + 1, score: -1.0,
                        name: r.name_id.clone(), ..Default::default() }));
                }
                // Mission.GetTitle answers the running challenge's title, as on the end dialog.
                hud.leaderboard = LeaderboardHud { layout: LEADERBOARD_RANK_NAME_TIME, title: state.race.title_id.clone().unwrap_or_default(),
                    variant: race_variant(state.race.race_type).into(), rows, teams: None };
                // Team rows: names, the player's team highlighted (setup_heat @361-378 SetTeamHighlight); the race
                // layout hides team scores.
                if let Some(names) = state.team_names.clone() {
                    let top = hud.leaderboard.rows.iter().map(|r| r.id).filter(|&id| state.run.team_of(id) == 0).collect();
                    hud.leaderboard.teams = Some(crate::hud_challenge::TeamBoard { names, ranks: [2, 2], scores: [0.0; 2], highlight: [true, false], top });
                }
                hud.show(Component::Leaderboard, true);
                state.leaderboard_age = 0.0;
            }
            Command::SetBestTime(t) => {
                info!("SKATE_RACE {id} best time {t:.2}");
                changed |= challenges.records.update(&id, |s| s.best_time = Some(t));
            }
            // The results screen is not ported: Continue at once (as the end dialog does without its movie).
            Command::Results { time, place } => {
                info!("SKATE_RACE {id} results time={time:?} place={place:?}: continue");
                // The record's completion is 0 for a lost race as well as an abandoned one (retail has no "lost" value).
                let outcome = match (time, place) {
                    (None, _) => "time up",
                    (Some(_), Some(1)) => "won",
                    _ => "lost",
                };
                state.results = format!("outcome={outcome} time={} place={}", time.map_or("none".into(), |t| format!("{t:.2}")), place.map_or("none".into(), |p| p.to_string()));
                // build_results (research race-results-rows.md): every racer, finish order, then the end dialog
                // (opened by `update`; without the dialog movies the run continues at once).
                let standings = standings(state);
                let view = skate_core::challenges::results::race_results(&standings, state.run.elapsed(), false, place_to_win(),
                    &skate_core::challenges::results::ResultsRules::default());
                let passed = place.is_some_and(|p| p <= place_to_win()) && time.is_some();
                info!("SKATE_RACE {id} results table: {} rows, self rank {}, passed {passed}", view.rows.len(), view.self_rank());
                for r in &state.tracker.racers {
                    let located = r.id == PLAYER || state.ai.as_ref().is_some_and(|ai| ai.racers.iter().any(|a| a.ai.id == r.id && a.npc.is_some()));
                    info!("SKATE_RACE {id} standing racer {} leg {} split {} eta {:.2} finish {:?} rank {} npc {located}", r.id, r.leg, r.split, r.eta, r.finish_time, r.rank);
                }
                state.end_results = Some((view, passed));
                state.first = place == Some(1) && time.is_some();
            }
            Command::Complete(c) => {
                // StopChallengeMusic (12). NOT RETAIL YET: its exact moment (825F12E8 / 82616EC0 not read).
                races.music.push(12);
                finished = Some(c);
            }
            other => info!("SKATE_RACE {id} {other:?}"),
        }
    }
    if let Some(completion) = finished {
        let id = state.race.id.clone();
        changed |= challenges.records.update(&id, |s| {
            let mut r = s.record();
            r.complete(completion);
            s.set_record(r);
        });
        info!("SKATE_RACE end {id} completion={completion:?} best_time={:?}", challenges.records.get(&id).best_time);
        races.started = false;
        races.result = Some(format!("race={id} completion={} {}", crate::challenges::completion_name(completion),
            races.run.as_ref().map_or(String::new(), |r| r.results.clone())));
        challenges.mods.event(serde_json::json!({"name": "challenge_ended", "challenge": id,
            "completion": crate::challenges::completion_name(completion)}));
        if let Some(career) = career.as_mut() {
            career.write(crate::career::ChallengeResult { challenge: id, completion, reactivate: false });
        }
        *hud = ChallengeHudState::default();
        if let (Some(mut run), Some(pop)) = (races.run.take(), population.as_deref_mut()) {
            if let Some(ai) = run.ai.as_mut() {
                ai.remove(pop);
            }
        }
        races.run = None;
    }
    if changed {
        challenges.records.save_in_background();
    }
    messages
}

/// The race's objective group each frame, after `update` and the presentation tick: evaluation, the success look, the
/// hint rows' presentations and their respawn teleports (doc 42 "Race objectives").
#[allow(clippy::too_many_arguments)]
fn objectives(
    mut races: ResMut<Races>,
    mut skater: ResMut<crate::physics::SkaterRuntime>,
    challenges: Res<crate::challenges::Challenges>,
    mut entered: MessageReader<crate::trigger_volumes::TriggerEntered>,
    mut exited: MessageReader<crate::trigger_volumes::TriggerExited>,
    time: Res<Time>,
    pad: Option<Res<crate::input::ControllerInput>>,
    physics: Option<Res<crate::physics::GamePhysics>>,
    mut presenter: ResMut<crate::presentation_run::Presenter>,
    mut looks: Option<ResMut<crate::screen_looks::ScreenLooks>>,
) {
    let id_of = |v: &str| u64::from_str_radix(v, 16).ok();
    let entered: Vec<u64> = entered.read().filter(|e| e.body == crate::trigger_volumes::PLAYER).filter_map(|e| id_of(&e.volume)).collect();
    let exited: Vec<u64> = exited.read().filter(|e| e.body == crate::trigger_volumes::PLAYER).filter_map(|e| id_of(&e.volume)).collect();
    // The move ends its event even when the race is over by then.
    if races.hint_teleport && !skater.teleport_pending() {
        races.hint_teleport = false;
        if let Ok(mut t) = presenter.teleport.lock() {
            t.finished = true;
        }
    }
    let races = &mut *races;
    let Some(state) = races.run.as_mut() else { return };
    let Some(o) = state.objectives.as_mut() else { return };
    let id = state.race.id.as_str();
    o.carry += time.delta_secs() * TICKS_PER_SECOND;
    let ticks = o.carry as u32;
    o.carry -= ticks as f32;
    let state_id = skater.physical_state_id();
    let raw = pad.as_ref().map(|p| p.raw_input()).unwrap_or_default();
    let banked: Vec<(i32, bool)> = challenges.banked_this_frame.iter().map(|s| (s.score, s.wiped_out)).collect();
    let input = FeedInput {
        entered: &entered, exited: &exited, banked: &banked, awarded: &challenges.awarded_this_frame, ticks, state_id,
        in_sequence: skater.scoring.sequence_active() || crate::challenge_objectives::force_line(),
        markers: &challenges.markers_this_frame, tricks: &challenges.tricks_done_this_frame, began: &challenges.tricks_began_this_frame,
        right_stick_y: raw.right[1], triggers: raw.triggers, manual: skater.scoring.manual(), pushes: challenges.pushes_this_frame,
        grinds: &challenges.grinds_this_frame, pump_acceleration: skater.ground.pumping.pump_acceleration,
        pump_user: skater.ground.pumping.intentional_pumping != 0,
        grind_rail: (400..=405).contains(&state_id).then_some(skater.player_input.grind.rail_owner).flatten()
            .and_then(|owner| physics.as_ref().and_then(|p| p.rail_guids(owner))),
        time_to_grind: {
            let air = &skater.player_input.physical.air;
            if air.flag_443 != 0 { air.collision_time_180 - air.time_in_state_176 } else { skate_core::challenges::api::NO_GRIND_TIME }
        },
        board_adjust: skater.animation_input.fields.board_adjust,
        wipeout_over: crate::challenge_objectives::wipeout_over(&skater),
        physics_teleport: crate::challenge_objectives::physics_teleport(&skater),
        bail_reset: crate::challenge_objectives::bail_reset(&skater),
        bail_pose: challenges.last_bail_pose,
        bail_score: challenges.last_bail_score.map_or(0, |s| s.total),
        bail: challenges.last_bail,
        live: crate::challenge_objectives::live_facts(&skater, &raw),
        ..Default::default()
    };
    for event in o.step(&input, presenter.objectives_evaluate()) {
        match event {
            GroupEvent::Completed(i) => {
                info!("SKATE_RACE {id} objective {i} complete {}", state.race.objectives.get(i).map_or("", |r| r.key.as_str()));
                crate::screen_looks::post(looks.as_deref_mut(), crate::screen_looks::Look::ObjectiveComplete);
            }
            // race_shared has no objective message handlers: a hint only plays its presentation (82C755B8).
            GroupEvent::Hint { objective, row } => {
                let Some(hint) = state.race.objectives.get(objective).and_then(|r| r.hints.get(row)) else { continue };
                info!("SKATE_RACE {id} objective {objective} hint row {row} {}", hint.key);
                crate::challenge_objectives::start_presentation(Some(&mut *presenter), id, &format!("obj{objective}/hint{row}"), &hint.presentation);
            }
            _ => {}
        }
    }
    let ours = presenter.manager.playing().and_then(|g| g.strip_prefix(id)).is_some_and(|g| g.starts_with("/obj"));
    if ours {
        if let Ok(mut t) = presenter.teleport.lock() {
            if let Some(name) = t.request.take() {
                match state.race.locators.get(&name) {
                    Some(m) => {
                        info!("SKATE_RACE {id} respawn at {name} {:?}", &m[3][..3]);
                        if let Err(e) = skater.travel_ex(*m, None, true) {
                            warn!("SKATE_RACE {id} respawn {e}");
                        }
                        races.hint_teleport = true;
                    }
                    None => {
                        warn!("SKATE_RACE {id} respawn: no locator {name} in the export");
                        t.finished = true;
                    }
                }
            }
        }
    }
}

pub(crate) fn install(app: &mut App) {
    app.init_resource::<Races>()
        .add_systems(PreUpdate, arm.after(crate::map_transition::MapTransitionSet).run_if(crate::challenges::opted_in))
        .add_systems(Update, update.after(crate::trigger_volumes::TriggerSet).in_set(crate::challenges::CareerResultSet)
            .run_if(crate::challenges::opted_in))
        // After the tick that starts the presentation events, before play_sfx drops an untaken teleport.
        .add_systems(Update, objectives.after(crate::presentation_run::tick).before(crate::presentation_run::play_sfx)
            .run_if(crate::challenges::opted_in));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_variant_line_follows_the_race_type() {
        assert_eq!(race_variant(0), "ID_RACE_VARIANT_DOWNHILL");
        assert_eq!(race_variant(1), "ID_RACE_VARIANT_TRICKFORTIME");
        assert_eq!(race_variant(4), "ID_RACE_VARIANT_DOWNHILL", "RandomLegs");
    }

    /// Recomp trace b1101_team_race (Deadly Ditch, KilledItTime 75, six racers): slot 1 = (place, 6), slot 0 =
    /// (elapsed, 75 - elapsed) down to 0, every tick; a race without the position DPO keeps its DPOs.
    #[test]
    fn race_stats_move_the_place_and_the_killed_it_clock() {
        let value = |n, d, f: DpoFormat| Some(DpoValue { format: f.value(), numerator: n, denominator: d });
        let mut hud = ChallengeHudState::default();
        hud.dpo[0] = DpoSlot { title: "ID_CHALLENGE_RACE_KILLED_IT_TIME".into(), value: value(0.0, 75.0, DpoFormat::Time), ..Default::default() };
        hud.dpo[1] = DpoSlot { title: "ID_DPO_POSITION".into(), value: value(1.0, 6.0, DpoFormat::Ints), ..Default::default() };
        race_stats_dpos(5, 6, 0.5, 75.0, &mut hud);
        assert_eq!(hud.dpo[1].value, value(5.0, 6.0, DpoFormat::Ints));
        assert_eq!(hud.dpo[0].value, value(0.5, 74.5, DpoFormat::Time));
        race_stats_dpos(6, 6, 100.0, 75.0, &mut hud);
        assert_eq!(hud.dpo[0].value, value(100.0, 0.0, DpoFormat::Time), "past the KilledIt time: 0 left");
        let mut solo = ChallengeHudState::default();
        solo.dpo[0] = DpoSlot { title: "ID_CHALLENGE_RACE_KILLED_IT_TIME".into(), value: value(0.0, 75.0, DpoFormat::Time), ..Default::default() };
        race_stats_dpos(2, 6, 10.0, 75.0, &mut solo);
        assert_eq!(solo.dpo[0].value, value(0.0, 75.0, DpoFormat::Time), "no TeamsEnabled position DPO, no writes");
    }

    #[test]
    fn a_disc_shaped_race_row_loads_and_gives_run_params() {
        let json = r#"{"races": [{"id": "race_x", "map": "university", "heats": [{
            "start": {"locator": "s", "matrix": [[1,0,0,0],[0,1,0,0],[0,0,1,0],[5,0,0,1]],
                      "slots": [[[1,0,0,0],[0,1,0,0],[0,0,1,0],[6,0,0,1]]]},
            "time_limit": 180, "time_limit_warning": 30, "killed_it_time": 90.0,
            "legs": [{"end_time_bonus": 0, "splits": [{"name": "fin", "id": "00000000000000ab", "volume": {
                "id": "00000000000000ab", "name": "fin", "group": "challenge",
                "shape": {"kind": "box", "center": [10, 0, 0], "half_extents": [1, 1, 1]}}}]}]}]}]}"#;
        let file: File = serde_json::from_str(json).unwrap();
        let race = &file.races[0];
        let p = params(race).unwrap();
        assert_eq!(p.splits, vec![vec![0xab]]);
        assert_eq!((p.time_limit, p.time_limit_warning, p.killed_it_time), (180.0, 30.0, 90.0));
        assert_eq!(race.heats[0].start.slot(0)[3], [6.0, 0.0, 0.0, 1.0]);
        assert_eq!(race.heats[0].start.slot(3)[3], [5.0, 0.0, 0.0, 1.0], "past the slots: the locator");
        let tracker = tracker_for(&race.heats[0], RaceTuning::default());
        assert_eq!(tracker.course.legs[0].points, vec![[6.0, 0.0, 0.0], [10.0, 0.0, 0.0]]);
        assert!(p.include_321, "no Include321 in the row: the 3-2-1 runs");
        let off: File = serde_json::from_str(&json.replace(r#""time_limit": 180,"#, r#""time_limit": 180, "include_321": false,"#)).unwrap();
        assert!(!params(&off.races[0]).unwrap().include_321, "the disc heats' Include321 false");
        assert_eq!(p.team_intro_delay, 3.0, "no TeamIntroductionDelay: the run's 3 s");
        let delay: File = serde_json::from_str(&json.replace(r#""map": "university","#, r#""map": "university", "team_intro_delay": 4.5,"#)).unwrap();
        assert_eq!(params(&delay.races[0]).unwrap().team_intro_delay, 4.5);
    }

    /// A race shaped like race_indu_01's rows: complete inside volume 8 (also a split), a respawn hint on being on foot
    /// inside barrier volume 9.
    fn objective_race() -> Race {
        let volume = |name: &str, id: u64| serde_json::json!({"name": name, "id": format!("{id:016x}"), "volume": {
            "id": format!("{id:016x}"), "name": name, "group": "challenge", "shape": {"kind": "box", "center": [0, 0, 0], "half_extents": [1, 1, 1]}}});
        let inside = |name: &str| serde_json::json!({"api": "ObjectiveTrigger.IsInVolume", "args": [{"lit": "1"}, {"lit": format!("DIST_Industrial|{name}")}]});
        let mut triggers = vec![false; 14];
        triggers[12] = true;
        serde_json::from_value(serde_json::json!({"id": "race_o", "map": "industrial", "heats": [],
            "objective_volumes": [volume("spot", 8), volume("barrier", 9)],
            "locators": {"spawn": [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [3, 0, 0, 1]]},
            "objectives": [{"key": "race_o_0", "triggers": triggers, "condition": {"locals": 0, "body": [{"return": inside("spot")}]},
                "hints": [{"key": "race_o_0_0", "condition": {"locals": 0, "body": [
                    {"return": {"and": [inside("barrier"), {"api": "ObjectiveLocomotion.IsOffBoard", "args": []}]}}]},
                    "presentation": [{"type": "TeleportLocalPlayer", "args": ["spawn", null], "mask": 0}]}]}]})).unwrap()
    }

    fn frame(entered: &[u64], state_id: u32) -> FeedInput<'_> {
        FeedInput { entered, ticks: 1, state_id, ..Default::default() }
    }

    #[test]
    fn a_pick_from_a_group_names_somebody_who_is_not_in_the_race_yet() {
        let row = serde_json::json!({"id": "race_g", "map": "city", "heats": [], "competitors": [{"character": "a", "kind": 0},
            {"character": "pros", "kind": 1, "pool": ["a", "b", "c"]}, {"character": "pros", "kind": 1, "pool": ["a", "b", "c"]}]});
        let mut firsts = std::collections::BTreeSet::new();
        for seed in 0..20 {
            let mut race: Race = serde_json::from_value(row.clone()).unwrap();
            pick_from_groups(&mut race.competitors, seed);
            let mut names = rider_rows(&race, &[]);
            firsts.insert(names[1].clone());
            names.sort();
            assert_eq!(names, ["a", "b", "c"]);
        }
        assert_eq!(firsts.len(), 2, "either one");
    }

    #[test]
    fn a_race_objective_runs_only_in_the_heat_and_completes_once() {
        let race = objective_race();
        assert_eq!(race.objective_flow, [0, 1]);
        let mut o = RaceObjectives::new(&race, Default::default()).unwrap();
        assert!(o.step(&frame(&[8], 100), true).is_empty(), "evaluation off before run_heat");
        o.evaluating = true;
        assert!(o.step(&frame(&[], 100), false).is_empty(), "the world is paused");
        let done = o.step(&frame(&[], 100), true);
        assert!(done.contains(&GroupEvent::Completed(0)), "still inside from before the heat: {done:?}");
        assert!(!o.step(&frame(&[8], 100), true).iter().any(|e| matches!(e, GroupEvent::Completed(_))), "once");
        o.group.reset_only();
        assert!(o.step(&frame(&[], 100), true).contains(&GroupEvent::Completed(0)), "a retry starts over");
    }

    /// race_indu_01: the row's volume is also the finish. The finish turns evaluation off before the volume is tested,
    /// so only riding through it earlier in the heat completes the row.
    #[test]
    fn the_finish_crossing_does_not_complete_the_row() {
        let mut o = RaceObjectives::new(&objective_race(), Default::default()).unwrap();
        o.evaluating = true;
        assert!(o.step(&frame(&[], 100), true).is_empty());
        o.evaluating = false;
        assert!(o.step(&frame(&[8], 100), true).is_empty());
        assert!(o.step(&frame(&[], 100), true).is_empty());
    }

    /// race_indu_03: the volume is only in race_indu_01's hull, so the export has no shape for it.
    #[test]
    fn a_volume_from_another_hull_never_completes_the_row() {
        let mut race = objective_race();
        race.objective_volumes.retain(|v| v.name != "spot");
        let mut o = RaceObjectives::new(&race, Default::default()).unwrap();
        o.evaluating = true;
        assert!(o.step(&frame(&[8], 100), true).is_empty());
    }

    #[test]
    fn a_respawn_hint_fires_in_its_barrier_until_the_row_is_complete() {
        let race = objective_race();
        let mut o = RaceObjectives::new(&race, Default::default()).unwrap();
        o.evaluating = true;
        assert!(o.step(&frame(&[9], 100), true).is_empty(), "on the board");
        assert_eq!(o.step(&frame(&[], 500), true), [GroupEvent::Hint { objective: 0, row: 0 }]);
        let events = race.objectives[0].hints[0].presentation.events();
        assert_eq!(events[0].args[0].as_deref().and_then(|n| race.locators.get(n)).map(|m| m[3][0]), Some(3.0));
        o.step(&frame(&[8], 500), true);
        assert!(o.step(&frame(&[], 500), true).is_empty(), "complete: no more hints");
    }

    #[test]
    fn an_older_export_has_no_race_objectives() {
        let race: Race = serde_json::from_str(r#"{"id": "race_y", "map": "industrial", "heats": []}"#).unwrap();
        assert!(race.objectives.is_empty() && RaceObjectives::new(&race, Default::default()).is_none());
    }

    /// 8256D4F0 fills the player's team slots on every row with the Teams flag (races too): a joined career
    /// teammate, else ambient_skater_01 / _02 (table 83043F2C).
    #[test]
    fn a_team_race_fills_empty_team_slots_with_the_ambient_skaters() {
        let json = r#"{"races": [{"id": "race_t", "map": "university", "competitors": [{"character": "a", "kind": 0}, {"character": "b", "kind": 0},
            {"character": "c", "kind": 0}], "heats": []}]}"#;
        let file: File = serde_json::from_str(json).unwrap();
        let mut race = file.races[0].clone();
        assert_eq!(rider_rows(&race, &["teammate_01".into()]), ["a", "b", "c"], "no Teams flag: the listed riders");
        race.teams = true;
        assert_eq!(rider_rows(&race, &["teammate_01".into()]), ["teammate_01", "ambient_skater_02", "a", "b", "c"]);
        assert_eq!(rider_rows(&race, &[])[..2], ["ambient_skater_01", "ambient_skater_02"]);
    }

    /// The countdown HUD shows 3, 2, 1 while the run's HUD countdown runs, GO (0) from the start for the GO display time,
    /// then hides; nothing during the countdown delay.
    #[test]
    fn the_leader_row_shows_the_race_time_the_others_their_gap() {
        assert_eq!(row_time(1, None, 0.0, 42.5), 42.5);
        assert_eq!(row_time(2, None, 8.47, 42.5), 8.47);
        assert_eq!(row_time(1, Some(70.38), 0.0, 75.0), 70.38);
        assert_eq!(row_time(3, Some(81.0), 5.0, 90.0), 81.0);
        assert!(row_text(2, false, 8.47).starts_with('+'));
        assert!(!row_text(1, false, 42.5).starts_with('+'));
        assert!(!row_text(2, true, 81.0).starts_with('+'));
        assert_eq!(row_text(2, false, 0.0), "ID_RACE_LEADER");
        assert_eq!(row_text(2, false, 8.5), "+08.50");
    }

    #[test]
    fn the_countdown_hud_counts_three_two_one_go_then_hides() {
        let mut run = RaceRun::new(Params::new(vec![vec![1]], 120.0, 30.0, 0.0), 0.0);
        run.start();
        let mut hud = ChallengeHudState::default();
        let mut seen = Vec::new();
        for _ in 0..(60 * 7) {
            run.tick();
            countdown_hud(&run, &mut hud);
            let now = hud.is_shown(Component::Countdown).then_some(hud.countdown);
            if seen.last() != Some(&now) {
                seen.push(now);
            }
        }
        assert_eq!(seen, vec![None, Some(3), Some(2), Some(1), Some(0), None]);
    }
}
