//! Films on retail's own graph `objectives_shared` (opt-in Graph Challenges; doc 42 "Films on the retail graph"). The
//! pattern of challenge_graph_activities.rs: own the spot's natives table plus the film natives, the recorded calls
//! translated to the hand port's `film_run::Command`s so ftl_host.rs carries them out the same way either way. Follow
//! the leader and the films with competitors share the AI natives, answered from the host (doc 42 "Follow the leader on
//! the retail graph"); the leader's riding stays the host's. Photos run `photo_skate2` (objectives_shared with its own
//! challenge_cleanup and display_photo; doc 42 "Photos on the retail graph").
use std::sync::{Arc, Mutex};

use skate_core::challenges::film_run::{Command, Event, FilmRun, HudComponent, Kind, Message, Speech, SpeechCall, State};
use skate_core::challenges::graph_vm::runner::{Graph, Runner, INITIAL};
use skate_core::challenges::graph_vm::value::{Heap, UserdataKind, Value};
use skate_core::challenges::graph_vm::VmError;
use skate_core::challenges::timers::{TimerId, TICKS_PER_SECOND};
use skate_core::challenges::{Completion, Flow};

use crate::challenge_graph_host::{Arg, GraphCommand, GraphHost, NativeCtx, NativeRegistry};
use crate::challenge_graph_ots::{last_bool, nums, register, register_table, show, strs, Answers, Kind as NativeKind, GROUP_HASH};
use crate::challenge_table::TableReader;

pub(crate) const GRAPH: &str = "objectives_shared";
pub(crate) const PHOTO_GRAPH: &str = "photo_skate2";
/// Challenge.eChallengeTypes.Follow (enums.json).
const FOLLOW: f32 = 23.0;

/// Whether a row's family runs on objectives_shared (films, anywhere films, follow the leader).
pub(crate) fn on_graph(kind: Kind) -> bool {
    matches!(kind, Kind::Film | Kind::SpotFilm | Kind::AnywhereFilm | Kind::Follow)
}

/// The graph a row's family runs on, None for the hand port only.
pub(crate) fn graph_of(kind: Kind) -> Option<&'static str> {
    if on_graph(kind) {
        Some(GRAPH)
    } else if kind.photo() {
        Some(PHOTO_GRAPH)
    } else {
        None
    }
}

const NATIVES: &[(&str, NativeKind)] = &[
    ("AI.EnterAiBasedChallenge", NativeKind::Request),
    ("AI.PinAI", NativeKind::Request),
    ("AI.UnpinAI", NativeKind::Request),
    ("AI.FilterReset", NativeKind::Request),
    ("AI.UnloadPaths", NativeKind::Request),
    ("AI.SpawnAIAtLocation", NativeKind::Request),
    ("AI.StartPath", NativeKind::Request),
    ("AI.UnspawnAI", NativeKind::Request),
    ("FollowTheLeader.SetActorIDs", NativeKind::Request),
    ("FollowTheLeader.StartDistanceUpdates", NativeKind::Request),
    ("FollowTheLeader.StopDistanceUpdates", NativeKind::Request),
    ("HUD2.SetupDistanceHUDData", NativeKind::Request),
    ("ChallengeAsset.ActivateChallengeAssetLoadScreen", NativeKind::Request),
    ("ChallengeAsset.DeactivateChallengeAssetLoadScreen", NativeKind::Request),
    ("ChallengePresentation.RemoveAllPresentationGroups", NativeKind::Request),
    ("ChallengeSpeech.PlayNPCSpeechUsingAttribute", NativeKind::Request),
    ("ChallengeSpeech.PlayNPCSpeechUsingOverrideAttribute", NativeKind::Request),
    ("ChallengeTimer.ResetCountdownTimer", NativeKind::Request),
    ("Effects.StartKilledItEffect", NativeKind::Request),
    ("Effects.StopKilledItEffect", NativeKind::Request),
    ("FrontEnd.OpenContinueRetryDialog", NativeKind::Request),
    ("FrontEnd.OpenPhotoSelection", NativeKind::Request),
    ("FrontEnd.SetEndChallengeOption", NativeKind::Request),
    ("FrontEnd.Results_SetNumPlayers", NativeKind::Request),
    ("HUD2.ABDHUDClearList", NativeKind::Request),
    ("HUD2.ABDHUDRefreshFilmTrickList", NativeKind::Request),
    ("HUD2.CreatePreFilmSetupHUD", NativeKind::Request),
    ("HUD2.DeletePreFilmSetupHUD", NativeKind::Request),
    ("HUD2.DPOSetIcon", NativeKind::Request),
    ("HUD2.SetABDGestureVisible", NativeKind::Request),
    ("HUD2.ShowCentralMessage", NativeKind::Request),
    ("HUD2.ShowCustomCentralMessage", NativeKind::Request),
    ("HUD2.ShowTrickDisplayContext", NativeKind::Request),
    ("HUD2.StartCountdown", NativeKind::StartTimerHud),
    ("NIS.KillNIS", NativeKind::Request),
    ("Objectives.ActivateChallengeStartObjectives", NativeKind::Request),
    ("Objectives.AddLastUniqueTrickToList", NativeKind::Request),
    ("Objectives.FailAllObjectiveStatus", NativeKind::Request),
    ("Pause.PauseSimulation", NativeKind::Request),
    ("Progression.UnlockFromPresentation", NativeKind::Request),
    ("SessionMarker.DisableUseSessionMarker", NativeKind::Request),
    ("SessionMarker.EnableUseSessionMarker", NativeKind::Request),
    ("SessionMarker.SetSessionMarker", NativeKind::Request),
    ("SimulPlay.SimulPlayPlayerComplete", NativeKind::Request),
    ("Teleport.TeleportLocalPlayerToSessionMarker", NativeKind::Request),
    ("VisualIndicators.CreateGroup", NativeKind::Create),
];

/// What the film queries answer: the run's two objective groups, the completing group's counts, unique tricks, the
/// objective's failure text.
#[derive(Default)]
pub(crate) struct FilmAnswers {
    pub(crate) owned: Option<f32>,
    pub(crate) killed: Option<f32>,
    pub(crate) completed: f32,
    pub(crate) total: f32,
    pub(crate) track_unique: bool,
    /// Challenge.EActivityCompletionType the run starts from.
    pub(crate) stored: f32,
    pub(crate) failure_text: Option<String>,
    pub(crate) highlights: u32,
    pub(crate) completing_killed: bool,
    /// The row's ChallengeType (Challenge.eChallengeTypes), what GetChallengeType answers.
    pub(crate) challenge_type: Option<f32>,
    /// The photo NIS's shots (NIS.GetPhotoNISCount over the objective's playback definition).
    pub(crate) photo_shots: u32,
    /// Whether the competitors can ride (Entity.DoesSkaterExist in check_ai): the host loaded its riders.
    pub(crate) ai_exist: bool,
    /// The player's distance to the leader (FollowTheLeader.GetDistance).
    pub(crate) distance: f32,
}

fn register_film(registry: &mut NativeRegistry, film: &Arc<Mutex<FilmAnswers>>) {
    let answer = |r: &mut NativeRegistry, name: &str, f: fn(&FilmAnswers) -> Value| {
        let l = film.clone();
        r.register(name, move |_: &mut NativeCtx, _: &[Value], _: &mut Heap| Ok(vec![f(&l.lock().unwrap())]));
    };
    answer(registry, "Challenge.IsReplayingChallenge", |_| Value::Bool(false));
    // Challenge.EActivityCompletionType: `stored` already is a picked replay's type (challenge_map::stored_result).
    answer(registry, "Progression.GetChallengeCompletionType", |f| Value::Num(f.stored));
    answer(registry, "Progression.GetDesiredReplayType", |f| Value::Num(f.stored));
    answer(registry, "SimulPlay.GetSimulPlayCompletionType", |_| Value::Num(0.0));
    answer(registry, "Entity.DoesSkaterExist", |f| Value::Bool(f.ai_exist));
    answer(registry, "FollowTheLeader.GetDistance", |f| Value::Num(f.distance));
    // setup@35-38 adds the count to NumAiPathLoaded, read only by a print; the host loads the row's lines itself.
    registry.register("AI.LoadPaths", |ctx: &mut NativeCtx, args: &[Value], _: &mut Heap| {
        ctx.request(args);
        Ok(vec![Value::Num(1.0)])
    });
    answer(registry, "Challenge.GetChallengeType", |f| f.challenge_type.map_or(Value::Nil, Value::Num));
    answer(registry, "Objectives.IsTrackedUniqueTrickGroup", |f| Value::Bool(f.track_unique));
    answer(registry, "Objectives.GetTotalNumObjectives", |f| Value::Num(f.total));
    answer(registry, "Objectives.GetCurrentNumCompletedObjectives", |f| Value::Num(f.completed));
    answer(registry, "Objectives.GetNumObjectivesRequiresHighlight", |f| Value::Num(f.total));
    answer(registry, "Objectives.GetObjectiveFailureHALText", |f| f.failure_text.as_deref().map_or(Value::Nil, Value::str));
    answer(registry, "HighlightReel.GetNumberOfHighlights", |f| Value::Num(f.highlights as f32));
    answer(registry, "Objectives.GetObjectiveNISPlaybackDefinition", |f| f.owned.map_or(Value::Nil, Value::Num));
    answer(registry, "NIS.GetPhotoNISCount", |f| Value::Num(f.photo_shots as f32));
    for name in ["Debug.DebugTextTimed", "Debug.Print", "Debug.RemoveTextPermanent"] {
        registry.register(name, |_: &mut NativeCtx, _: &[Value], _: &mut Heap| Ok(Vec::new()));
    }
    let f = film.clone();
    registry.register("Objectives.MakeObjectivesFromGroup", move |ctx: &mut NativeCtx, args: &[Value], _: &mut Heap| {
        let h = ctx.create(args);
        let killed = args.iter().any(|a| a.to_str().is_some_and(|s| &*s == "ObjectivesKilledIt"));
        let mut f = f.lock().unwrap();
        let slot = if killed { &mut f.killed } else { &mut f.owned };
        *slot = h.to_number();
        Ok(vec![h])
    });
    registry.register("ChallengeTimer.AddHUDCountdownTimer", |ctx: &mut NativeCtx, args: &[Value], _: &mut Heap| {
        let seconds = args.first().and_then(Value::to_number).unwrap_or(0.0);
        ctx.request(args);
        Ok(vec![Value::Num(ctx.timers.add_countdown(seconds).0 as f32)])
    });
    registry.register("ChallengeTimer.GetCountdownTime", |ctx: &mut NativeCtx, args: &[Value], _: &mut Heap| {
        let id = args.first().and_then(Value::to_number).map(|n| TimerId(n as u32));
        let left = id.and_then(|id| ctx.timers.remaining(id)).unwrap_or(0);
        Ok(vec![Value::Num(left as f32 / TICKS_PER_SECOND)])
    });
    for (name, delta) in [("HighlightReel.AddHighlightUsingDefinition", 1), ("HighlightReel.RemoveHighlight", -1),
        ("HighlightReel.RemoveAllHighlights", 0)] {
        let l = film.clone();
        registry.register(name, move |ctx: &mut NativeCtx, args: &[Value], _: &mut Heap| {
            ctx.request(args);
            let mut l = l.lock().unwrap();
            l.highlights = if delta == 0 { 0 } else { l.highlights.saturating_add_signed(delta) };
            Ok(if delta == 1 { vec![Value::Num(l.highlights as f32)] } else { Vec::new() })
        });
    }
}

fn hud(component: i32) -> Option<HudComponent> {
    // HUD2.eHUDComponent (enums.json)
    Some(match component {
        0 => HudComponent::Timer,
        3 => HudComponent::DistanceMeter,
        4 => HudComponent::Countdown,
        5 => HudComponent::Objective,
        14 => HudComponent::Abd,
        24 => HudComponent::OwnedIt,
        25 => HudComponent::KilledIt,
        _ => return None,
    })
}

fn completion(n: Option<f32>) -> Option<Completion> {
    match n.map(|x| x as i32) {
        Some(0) => Some(Completion::Abandoned),
        Some(1) => Some(Completion::Owned),
        Some(2) => Some(Completion::Killed),
        _ => None,
    }
}

/// The row's central texts as the graph passes them (strings read through the challenge table), so a recorded call
/// names its message.
#[derive(Default, Clone)]
pub(crate) struct RowTexts {
    pub(crate) messages: Vec<(String, Message)>,
    /// The hooks whose field the challenge table leaves unset: the graph passes nil and nothing plays.
    pub(crate) silent: Vec<Speech>,
}

impl RowTexts {
    /// The port's commands as they show: speech on an unset field and a row message with no text id dropped (the
    /// graph passes nil; the port's host plays / shows nothing for them).
    pub(crate) fn audible(&self, port: &[Command]) -> Vec<Command> {
        let shown = |m: &Message| matches!(m, Message::ObjectiveFailure | Message::ReturnToArea) || self.messages.iter().any(|(_, x)| x == m);
        port.iter().filter(|c| match c {
            Command::Speech(s) => !self.silent.contains(s),
            Command::CentralMessage(m) => shown(m),
            _ => true,
        }).cloned().collect()
    }
}

const SPEECH: [Speech; 18] = [Speech::Setup, Speech::Restart, Speech::LoseTimerExpired, Speech::EndLoseTimerExpired,
    Speech::TimeLimitLow, Speech::NotEnoughPoints, Speech::Wipeout, Speech::LineTimerExpired, Speech::LeftChallenge,
    Speech::CompleteAnObjective, Speech::Succeed, Speech::ReinforceOnFail, Speech::BeginReplay, Speech::Won,
    Speech::FailedAttemptOneObjective, Speech::Failed, Speech::Bailed, Speech::Quit];

/// The hook a ChallengeSpeech call plays: the r0 field its tSpeechInfo was read from, and the binding.
fn speech_hook(field: u64, call: SpeechCall) -> Option<Speech> {
    SPEECH.into_iter().find(|s| s.call() == call && skate_data::attrib_hash::hash(s.field()) == field)
}

pub(crate) fn texts(row: &crate::ftl_host::FtlData) -> RowTexts {
    let messages = [("return_to_area", Message::ReturnToArea), ("challenge_failed", Message::ChallengeFailed),
        ("line_timer_expired", Message::LineTimerExpired), ("out_of_bounds", Message::OutOfBounds),
        ("scored_low", Message::ScoredLow), ("time_up", Message::TimeUp)];
    RowTexts {
        silent: Vec::new(),
        messages: messages.iter().filter_map(|(k, m)| row.central_messages.get(*k).map(|t| (t.clone(), *m))).collect(),
    }
}

pub(crate) fn start_for(row: &crate::ftl_host::FtlData, p: &skate_core::challenges::film_run::Params) -> Start {
    Start { track_unique: p.track_unique, stored: p.stored as i32 as f32, failure_text: None, objectives: row.objectives.owned.len().max(1) as u32 }
}

/// One step's commands: the port's twins, and the graph-only calls (as text).
#[derive(Default)]
pub(crate) struct Translated {
    pub(crate) twins: Vec<Command>,
    pub(crate) extras: Vec<String>,
}

/// Context one step's translation needs: the group handles, the player, the state the step ran in.
pub(crate) struct Fold<'a> {
    pub(crate) player: f32,
    pub(crate) owned: Option<f32>,
    pub(crate) killed: Option<f32>,
    pub(crate) killed_result: bool,
    /// The group of the objective that completed last (objectivecomplete's M.ObjectiveGroup).
    pub(crate) completing_killed: bool,
    /// What GetObjectiveFailureHALText answered: objectivefailed shows it as the objective's failure message.
    pub(crate) failure_text: Option<&'a str>,
    pub(crate) texts: &'a RowTexts,
    /// The r0 field hash behind a Light userdata handle (the challenge table reader).
    pub(crate) light_field: &'a dyn Fn(u64) -> Option<u64>,
    /// The step was a triggerentercollision: its AI.PinAI is the leader that reached the end volume.
    pub(crate) trigger: bool,
    /// V.ChallengeType is Follow: prefilm_display@25-33 adds the DistanceMeter to the group's components.
    pub(crate) follow: bool,
}

fn group_of(args: &[Arg]) -> Option<f32> {
    args.iter().find_map(|a| if let Arg::Num(n) = a { Some(*n) } else { None })
}

pub(crate) fn translate(cmds: &[GraphCommand], fold: &Fold) -> Translated {
    let mut t = Translated::default();
    let speech_of = |args: &[Arg], call| match args.first() {
        Some(Arg::Userdata { handle, .. }) => (fold.light_field)(*handle).and_then(|f| speech_hook(f, call)),
        _ => None,
    };
    let message_of = |args: &[Arg]| strs(args).first().and_then(|s| fold.texts.messages.iter().find(|(k, _)| k == s)).map(|(_, v)| *v);
    // spawn_player's spawn follows AI.EnterAiBasedChallenge; every later SpawnAIAtLocation puts the riders back.
    let mut entering = false;
    for c in cmds {
        let n = nums(&c.args);
        let player = n.first() == Some(&fold.player);
        // FilmAIID[1] = LocalPlayerID + 1 (setup@26-31): the port's AI commands cover every competitor at once.
        let leader = n.first() == Some(&(fold.player + 1.0));
        // The group loops run per group (owned, then killed); the port has one command for both.
        let owned_group = fold.owned.is_none() || group_of(&c.args) == fold.owned;
        let killed_group = fold.killed.is_some() && group_of(&c.args) == fold.killed;
        let twin = match c.native.as_str() {
            "AI.PinAI" if player => Some(Command::PinPlayer(true)),
            "AI.UnpinAI" if player => Some(Command::PinPlayer(false)),
            "AI.PinAI" if leader && fold.trigger => Some(Command::PinLeader),
            "AI.PinAI" if leader => Some(Command::PinAi(true)),
            "AI.UnpinAI" if leader => Some(Command::PinAi(false)),
            "AI.StartPath" if leader => Some(Command::StartAiPaths),
            "AI.RepositionAI" if leader => Some(Command::RespawnAiAtStart),
            "AI.SpawnAIAtLocation" if leader => Some(if entering { Command::SpawnAi } else { Command::RespawnAiAtStart }),
            "AI.LoadPaths" => Some(Command::LoadAiPaths),
            "AI.EnterAiBasedChallenge" => {
                entering = true;
                None
            }
            "FollowTheLeader.StartDistanceUpdates" => Some(Command::DistanceUpdates(true)),
            "FollowTheLeader.StopDistanceUpdates" => Some(Command::DistanceUpdates(false)),
            "Pause.DisablePauseMenuAndBackpack" => Some(Command::PauseMenu(false)),
            "Pause.EnablePauseMenuAndBackpack" => Some(Command::PauseMenu(true)),
            "SessionMarker.DisableUseSessionMarker" => Some(Command::SessionMarkerUse(false)),
            "SessionMarker.EnableUseSessionMarker" => Some(Command::SessionMarkerUse(true)),
            "SessionMarker.EnableSetSessionMarker" => Some(Command::SessionMarkerSet(true)),
            "SessionMarker.DisableSetSessionMarker" => Some(Command::SessionMarkerSet(false)),
            "SessionMarker.SetSessionMarker" => Some(Command::SetSessionMarkerHere),
            "Teleport.TeleportLocalPlayerToSessionMarker" => Some(Command::TeleportToSessionMarker),
            "HUD2.CreateGroup" => Some(Command::CreateHud { distance_meter: fold.follow }),
            "HUD2.Show" => n.first().and_then(|x| hud(*x as i32)).zip(last_bool(&c.args)).map(|(h, on)| Command::ShowHud(h, on)),
            "ChallengePresentation.StartPresentation" => Some(Command::StartPresentation),
            "AI.RepositionAI" if player => Some(Command::RepositionPlayer),
            "Challenge.CloseLoadingScreen" => Some(Command::CloseLoadingScreen),
            "HUD2.StartCountdown" => n.last().map(|x| Command::StartCountdownHud { ticks: *x as i32 }),
            "HUD2.StartTimer" => n.last().map(|x| Command::StartTimerHud { ticks: *x as i32 }),
            "Objectives.SetEvaluationStatus" if owned_group => last_bool(&c.args).map(Command::Evaluation),
            "Objectives.ActivateChallengeStartObjectives" if owned_group => Some(Command::ActivateStartObjectives),
            "Objectives.ResetObjectives" if owned_group => Some(Command::ResetObjectives),
            "Objectives.FailAllObjectiveStatus" if owned_group || !killed_group => Some(Command::FailAllObjectives),
            "Objectives.SetEvaluationStatus" | "Objectives.ActivateChallengeStartObjectives" | "Objectives.ResetObjectives"
            | "Objectives.FailAllObjectiveStatus" => continue,
            "Objectives.AddLastUniqueTrickToList" => Some(Command::AddLastUniqueTrick { killed: killed_group }),
            "HUD2.ABDHUDClearList" => Some(Command::AbdClearList),
            "HighlightReel.RemoveAllHighlights" => Some(Command::RemoveAllHighlights),
            "HighlightReel.AddHighlightUsingDefinition" => Some(Command::AddHighlight { killed: fold.completing_killed }),
            "HighlightReel.PlayHighlightReel" => {
                t.twins.push(Command::PrepareReel { killed: fold.killed_result });
                Some(Command::PlayHighlightReel)
            }
            "HUD2.ShowCentralMessage" | "HUD2.ShowModifiedCentralMessage" => message_of(&c.args).or_else(|| {
                let failure = strs(&c.args).first().is_some_and(|s| fold.failure_text == Some(&**s));
                failure.then_some(Message::ObjectiveFailure)
            }).map(Command::CentralMessage),
            "ChallengeSpeech.PlayNPCSpeechUsingOverrideAttribute" => speech_of(&c.args, SpeechCall::Override).map(Command::Speech),
            "ChallengeSpeech.PlayNPCSpeechUsingAttribute" => speech_of(&c.args, SpeechCall::Plain).map(Command::Speech),
            "Effects.StartKilledItEffect" => Some(Command::KilledItEffect(true)),
            "Effects.StopKilledItEffect" => Some(Command::KilledItEffect(false)),
            "Pause.PauseSimulation" => Some(Command::PauseSimulation(true)),
            "Pause.UnpauseSimulation" => Some(Command::PauseSimulation(false)),
            "FrontEnd.OpenContinueRetryDialog" => Some(Command::OpenContinueRetry),
            "FrontEnd.OpenPhotoSelection" => Some(Command::OpenPhotoSelection),
            "Challenge.NotifyChallengeRunning" => Some(Command::NotifyRunning),
            "Challenge.CompleteChallenge" => completion(n.last().copied()).map(Command::Complete),
            _ => None,
        };
        match twin {
            Some(cmd) => t.twins.push(cmd),
            None => t.extras.push(format!("{}({})", c.native, show(&c.args))),
        }
    }
    t
}

#[derive(Default)]
pub(crate) struct Step {
    pub(crate) out: Translated,
    pub(crate) errors: Vec<VmError>,
    pub(crate) log: Vec<String>,
}

/// What a run starts from besides r0.
#[derive(Clone, Debug, Default)]
pub(crate) struct Start {
    pub(crate) track_unique: bool,
    pub(crate) stored: f32,
    pub(crate) failure_text: Option<String>,
    /// The objective count per group (GetTotalNumObjectives).
    pub(crate) objectives: u32,
}

/// One film run on the graph VM.
pub(crate) struct GraphFilm {
    graph: Arc<Graph>,
    pub(crate) runner: Runner,
    pub(crate) host: GraphHost<'static>,
    pub(crate) film: Arc<Mutex<FilmAnswers>>,
    pub(crate) texts: RowTexts,
    trigger: bool,
}

impl GraphFilm {
    pub(crate) fn new(
        graph: Arc<Graph>,
        mut natives: NativeRegistry,
        mut runner: Runner,
        reader: Option<TableReader<'static>>,
        start: Start,
        texts: RowTexts,
    ) -> Result<GraphFilm, VmError> {
        let answers = Arc::new(Mutex::new(Answers::default()));
        let film = Arc::new(Mutex::new(FilmAnswers {
            track_unique: start.track_unique,
            stored: start.stored,
            failure_text: start.failure_text,
            total: start.objectives.max(1) as f32,
            photo_shots: 1,
            ai_exist: true,
            ..Default::default()
        }));
        register(&mut natives, &answers);
        register_table(&mut natives, &answers, NATIVES);
        register_film(&mut natives, &film);
        let mut host = GraphHost::new(natives, reader);
        host.state.local_player_id = crate::challenge_graph_runtime::LOCAL_PLAYER;
        host.state.asset_load_complete = false;
        host.install(&mut runner.heap)?;
        Ok(GraphFilm { graph, runner, host, film, texts, trigger: false })
    }

    /// A run with r0 = the film's provider row from the challenge table.
    pub(crate) fn for_challenge(
        id: &str,
        data: &crate::challenge_graph_runtime::Loaded,
        start: Start,
        texts: RowTexts,
    ) -> Result<GraphFilm, String> {
        let provider = data.table.provider(id).ok_or_else(|| format!("{id}: not in the challenge table"))?;
        if data.table.state_graph(provider) != Some(data.graph_key) {
            return Err(format!("{id}: its StateGraph is not the loaded graph"));
        }
        let runner = Runner::with_provider(provider).map_err(|e| format!("{id}: {e}"))?;
        let mut reader = TableReader::shared(data.table.clone());
        let mut heap = Heap::new();
        let Value::Userdata(r0) = heap.new_userdata(UserdataKind::DataProvider, provider) else { unreachable!() };
        let mut read = |field: &str| reader.read_index(r0, &Value::str(field), &mut heap).unwrap_or(Value::Nil);
        let challenge_type = read("ChallengeType").to_number();
        let silent = SPEECH.into_iter().filter(|s| read(s.field()) == Value::Nil).collect();
        let texts = RowTexts { silent, ..texts };
        let g = GraphFilm::new(data.graph.clone(), data.natives.clone(), runner, Some(reader), start, texts).map_err(|e| format!("{id}: {e}"))?;
        g.film.lock().unwrap().challenge_type = challenge_type;
        Ok(g)
    }

    pub(crate) fn state(&self) -> &str {
        self.runner.current.as_deref().unwrap_or("")
    }

    fn var(&self, name: &str) -> Option<f32> {
        let Value::Table(vars) = self.runner.vars.clone() else { return None };
        self.runner.heap.get_field(vars, name).ok().and_then(|v| v.to_number())
    }

    fn post(&mut self, message: &str, fields: &[(&str, Value)], errors: &mut Vec<VmError>) {
        let id = self.graph.states.iter().flat_map(|s| &s.handlers).find(|h| h.name == message).map(|h| h.message_id);
        if let Some(id) = id {
            errors.extend(self.runner.post(&self.graph, &mut self.host, id, fields));
        }
    }

    fn finish(&mut self, errors: Vec<VmError>) -> Step {
        let raw = self.host.drain();
        let trigger = std::mem::take(&mut self.trigger);
        let film = self.film.clone();
        let f = film.lock().unwrap();
        // Challenge.eChallengeFlow.Kill (enums.json)
        let killed_result = self.var("ChallengeResult") == Some(4.0);
        let reader = self.host.reader();
        let light_field = |h: u64| reader.and_then(|r| r.light_field(h));
        let fold = Fold { player: self.host.state.local_player_id, owned: f.owned, killed: f.killed, killed_result,
            completing_killed: f.completing_killed, failure_text: f.failure_text.as_deref(), texts: &self.texts, light_field: &light_field,
            trigger, follow: f.challenge_type == Some(FOLLOW) };
        let out = translate(&raw, &fold);
        drop(f);
        Step { out, errors, log: self.host.drain_log() }
    }

    pub(crate) fn start(&mut self) -> Step {
        let errors = self.runner.start(&self.graph, &mut self.host, INITIAL);
        self.finish(errors)
    }

    pub(crate) fn tick(&mut self) -> Step {
        let mut errors = Vec::new();
        for id in self.host.tick() {
            self.post("timerexpired", &[("TimerID", Value::Num(id.0 as f32))], &mut errors);
        }
        self.finish(errors)
    }

    fn group(&self, killed: bool) -> Value {
        let f = self.film.lock().unwrap();
        (if killed { f.killed } else { f.owned }).map_or(Value::Nil, Value::Num)
    }

    pub(crate) fn handle(&mut self, event: Event) -> Step {
        let mut errors = Vec::new();
        let player = ("PlayerID", Value::Num(self.host.state.local_player_id));
        let volume = |s: &mut GraphFilm, v: u64| s.runner.heap.new_userdata(UserdataKind::UInt64, v);
        match event {
            Event::HudLoaded => self.post("hudloaded", &[("GroupHash", Value::Num(GROUP_HASH))], &mut errors),
            Event::PresentationFinished => {
                let group = self.runner.vars.clone();
                let pres = match group {
                    Value::Table(v) => self.runner.heap.get_field(v, "PresGroup").unwrap_or_default(),
                    _ => Value::Nil,
                };
                self.post("presentationeventgroupfinished", &[("ChallengePresentationGroup", pres)], &mut errors)
            }
            Event::AssetsLoaded => {
                self.host.state.asset_load_complete = true;
                self.post("challengeassetloadcomplete", &[], &mut errors)
            }
            Event::AiExist(_) => {}
            Event::TeleportFinished => self.post("teleporttransitionfinished", &[player], &mut errors),
            Event::TriggerEnter { volume: v, competitor } => {
                let vol = volume(self, v);
                let id = self.host.state.local_player_id + competitor as f32;
                self.trigger = true;
                self.post("triggerentercollision", &[("PlayerID", Value::Num(id)), ("VolumeID", vol)], &mut errors)
            }
            Event::TriggerExit { volume: v } => {
                let vol = volume(self, v);
                self.post("triggerexitcollision", &[player, ("VolumeID", vol)], &mut errors)
            }
            Event::ObjectiveComplete { killed, last } => {
                {
                    let mut f = self.film.lock().unwrap();
                    f.completed = if last { f.total } else { (f.total - 1.0).max(0.0) };
                    f.completing_killed = killed;
                }
                let g = self.group(killed);
                self.post("objectivecomplete", &[("ObjectiveGroup", g), ("ObjectiveIndex", Value::Num(0.0)),
                    ("RequiresHighlight", Value::Bool(true)), ("IsPointObjective", Value::Bool(false))], &mut errors)
            }
            Event::AllObjectivesComplete { killed } => {
                let g = self.group(killed);
                self.post("allobjectivecomplete", &[("ObjectiveGroup", g)], &mut errors)
            }
            Event::ObjectiveFailed { killed } => {
                let g = self.group(killed);
                self.post("objectivefailed", &[("ObjectiveGroup", g), ("ObjectiveIndex", Value::Num(0.0)), ("FailedIndex", Value::Num(0.0))], &mut errors)
            }
            Event::NotEnoughPoints => {
                let g = self.group(false);
                self.post("didnotgetenoughpoints", &[player, ("ObjectiveGroup", g)], &mut errors)
            }
            Event::Wipeout => self.post("wipeout", &[player], &mut errors),
            Event::LineTimerStarted => self.post("linetimerstarted", &[player], &mut errors),
            Event::LeftArea => {}
            Event::LineTimerExpired => self.post("linetimerexpired", &[player, ("OnWipeOut", Value::Bool(false))], &mut errors),
            Event::UseMarker => self.post("usemarker", &[player], &mut errors),
            Event::LeftScoringBoundary { killed } => {
                let g = self.group(killed);
                self.post("leftobjectivescoringboundary", &[player, ("ObjectiveGroup", g)], &mut errors)
            }
            Event::NisChallengeNotify => self.post("nischallengenotify", &[], &mut errors),
            Event::NisComplete => self.post("niscomplete", &[], &mut errors),
            Event::HighlightReelComplete => self.post("highlightreelcomplete", &[], &mut errors),
            Event::Continue => self.post("hudcontinue", &[], &mut errors),
            Event::Retry => self.post("hudretry", &[], &mut errors),
            Event::RestartChallenge => self.post("restartchallenge", &[], &mut errors),
            Event::Abandon => self.post("abandonchallenge", &[], &mut errors),
        }
        self.finish(errors)
    }
}

/// What ftl_host.rs drives: the hand port, plus the graph while the opt-in is on for a film row (port alongside on the
/// same events, the graph's commands carried out, the port takes over on a VM error).
pub(crate) struct FilmDriver {
    pub(crate) port: FilmRun,
    graph: Option<Box<GraphFilm>>,
    id: String,
    diverged: bool,
}

impl FilmDriver {
    pub(crate) fn port(id: &str, port: FilmRun) -> FilmDriver {
        FilmDriver { port, graph: None, id: id.to_string(), diverged: false }
    }

    pub(crate) fn with_graph(id: &str, port: FilmRun, graph: GraphFilm) -> FilmDriver {
        FilmDriver { port, graph: Some(Box::new(graph)), id: id.to_string(), diverged: false }
    }

    pub(crate) fn on_graph(&self) -> bool {
        self.graph.is_some()
    }

    pub(crate) fn state(&self) -> State {
        self.port.state()
    }

    pub(crate) fn result(&self) -> Flow {
        self.port.result()
    }

    pub(crate) fn clock_ticks(&self) -> Option<i32> {
        self.port.clock_ticks()
    }

    pub(crate) fn return_seconds(&self) -> Option<i32> {
        self.port.return_seconds()
    }

    /// The failing objective's own text, what GetObjectiveFailureHALText answers before objectivefailed.
    pub(crate) fn set_failure_text(&mut self, text: Option<String>) {
        if let Some(g) = &self.graph {
            g.film.lock().unwrap().failure_text = text;
        }
    }

    /// The held photo NIS's shot count, what GetPhotoNISCount answers at the pick point.
    pub(crate) fn set_photo_shots(&mut self, shots: u32) {
        if let Some(g) = &self.graph {
            g.film.lock().unwrap().photo_shots = shots;
        }
    }

    /// Whether the host's competitors can ride, what check_ai's DoesSkaterExist answers.
    pub(crate) fn set_ai_exist(&mut self, exist: bool) {
        if let Some(g) = &self.graph {
            g.film.lock().unwrap().ai_exist = exist;
        }
    }

    /// The player's distance to the leader, what FollowTheLeader.GetDistance answers.
    pub(crate) fn set_distance(&mut self, distance: f32) {
        if let Some(g) = &self.graph {
            g.film.lock().unwrap().distance = distance;
        }
    }

    pub(crate) fn start(&mut self) -> Vec<Command> {
        let port = self.port.start();
        self.pick(port, GraphFilm::start, "start")
    }

    pub(crate) fn handle(&mut self, event: Event) -> Vec<Command> {
        let port = self.port.handle(event);
        self.pick(port, |g| g.handle(event), "event")
    }

    pub(crate) fn tick(&mut self) -> Vec<Command> {
        let port = self.port.tick();
        self.pick(port, GraphFilm::tick, "tick")
    }

    fn pick(&mut self, port: Vec<Command>, step: impl FnOnce(&mut GraphFilm) -> Step, what: &str) -> Vec<Command> {
        let Some(g) = self.graph.as_mut() else { return port };
        let s = step(g);
        if let Some(e) = s.errors.first() {
            bevy::log::warn!("SKATE_GRAPH_FILM {} stopped, back to the hand port: state {} {what}: {e} ({})", self.id, g.state(), s.log.join("; "));
            self.graph = None;
            return port;
        }
        if s.out.twins != g.texts.audible(&port) && !self.diverged {
            self.diverged = true;
            bevy::log::info!("SKATE_GRAPH_FILM {} {what} differs from the hand port (logged once): graph [{}] {:?}, port [{:?}] {:?}",
                self.id, g.state(), s.out.twins, self.port.state(), port);
        }
        s.out.twins
    }
}
