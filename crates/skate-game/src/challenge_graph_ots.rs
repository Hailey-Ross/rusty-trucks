//! Own the spot on retail's own graph `ownthespot_shared_mlui` (opt-in Graph Challenges, `SKATE_GRAPH_CHALLENGES=1`;
//! doc 42 "Own the spot on the retail graph in play"). The graph's other natives are registered by name from `NATIVES`
//! (requests are recorded, queries answer from the run, offline and single player, b1169 section 2); the recorded calls
//! translate to the hand port's `ots::Command`s, so challenges.rs carries them out the same way either way.
use std::sync::{Arc, Mutex};

use skate_core::challenges::graph_vm::runner::{Graph, Runner, INITIAL};
use skate_core::challenges::graph_vm::value::{Heap, UserdataKind, Value};
use skate_core::challenges::graph_vm::VmError;
use skate_core::challenges::ots::{Command, Event, HudComponent, TargetText};
use skate_core::challenges::timers::TimerId;
use skate_core::challenges::Completion;

use crate::challenge_graph_host::{Arg, GraphCommand, GraphHost, NativeCtx, NativeRegistry};
use crate::challenge_table::TableReader;

pub(crate) const GRAPH: &str = "ownthespot_shared_mlui";
/// HUD2.GetGroupHash and the `hudloaded` GroupHash: any stable number (the HUD group is ours).
pub(crate) const GROUP_HASH: f32 = 77.0;
/// ChallengeTimer.AddCountupTimer's id (the countup is never read back on the paths ported).
const COUNTUP_BASE: f32 = 1000.0;

/// What the queries answer: the profile's best and intro flag, the event's points, the objective group handle.
#[derive(Default)]
pub(crate) struct Answers {
    pub(crate) personal_best: f32,
    pub(crate) intro_seen: bool,
    pub(crate) points: f32,
    pub(crate) objective_group: Value,
    /// The countdown the graph last showed on the HUD timer (HUD2.StartTimer's id).
    pub(crate) hud_timer: Option<TimerId>,
    /// AI.SkaterDistanceFromLocation: the player's distance from the row's StartLocation (tutorials).
    pub(crate) distance: f32,
}

#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Request,
    Create,
    Answer(Answer),
    SetHighScore,
    SetDiscoveryStatus,
    MakeObjectives,
    RemoveCountdown,
    AddCountup,
    StartTimerHud,
}

/// Offline, single player answers (b1169 section 2).
#[derive(Clone, Copy)]
pub(crate) enum Answer {
    False,
    Nil,
    Zero,
    GamerTag,
    PersonalBest,
    DiscoveryStatus,
    Points,
    GroupHash,
    FirstArg,
    Distance,
}

/// Every native the graph calls besides the VM's own library and the retail registry's real timer / player id.
const NATIVES: &[(&str, Kind)] = &[
    ("AI.RepositionAI", Kind::Request),
    ("Challenge.CloseLoadingScreen", Kind::Request),
    ("Challenge.CompleteChallenge", Kind::Request),
    ("Challenge.NotifyChallengeRunning", Kind::Request),
    ("ChallengeManager.SetResetScoring", Kind::Request),
    ("ChallengePresentation.AddPresentationGroup", Kind::Create),
    ("ChallengePresentation.AddPresentationEvent", Kind::Request),
    ("ChallengePresentation.StartPresentation", Kind::Request),
    ("ChallengeReplay.GetLastFrameNumberWritten", Kind::Answer(Answer::Zero)),
    ("ChallengeStatus.GetHighScore", Kind::Answer(Answer::PersonalBest)),
    ("ChallengeStatus.SetHighScore", Kind::SetHighScore),
    ("ChallengeStatus.ActivateChallenge", Kind::Request),
    ("ChallengeTimer.RemoveCountdownTimer", Kind::RemoveCountdown),
    ("ChallengeTimer.AddCountupTimer", Kind::AddCountup),
    ("ChallengeTimer.GetCountupTime", Kind::Answer(Answer::Zero)),
    ("ChallengeTimer.RemoveCountupTimer", Kind::Request),
    ("Discovery.GetDiscoveryStatus", Kind::Answer(Answer::DiscoveryStatus)),
    ("Discovery.SetDiscoveryStatus", Kind::SetDiscoveryStatus),
    ("FrontEnd.Results_SetActiveResultsMenu", Kind::Request),
    ("FrontEnd.Results_SetMainTitle", Kind::Request),
    ("FrontEnd.Results_SetUseSubHeader", Kind::Request),
    ("FrontEnd.Results_SetOverallCompletion", Kind::Request),
    ("FrontEnd.Results_SetSubHeaderResultsText", Kind::Request),
    ("FrontEnd.Results_SetSubHeaderDetailTime", Kind::Request),
    ("FrontEnd.Results_SetColTitle", Kind::Request),
    ("FrontEnd.Results_SetResultsMenuType", Kind::Request),
    ("HighlightReel.CreateHighlightGroup", Kind::Create),
    ("HighlightReel.DestroyHighlightGroup", Kind::Request),
    ("HighlightReel.AddHighlightUsingDefinition", Kind::Request),
    ("HighlightReel.RemoveAllHighlights", Kind::Request),
    ("HighlightReel.PlayHighlightReel", Kind::Request),
    ("HOM.EnableHOMVisuals", Kind::Request),
    ("HUD2.Show", Kind::Request),
    ("HUD2.CreateGroup", Kind::Request),
    ("HUD2.SetupObjectiveHUDData", Kind::Request),
    ("HUD2.DPOUseSecondDPO", Kind::Request),
    ("HUD2.StartTimer", Kind::StartTimerHud),
    ("HUD2.DPOSetParams", Kind::Request),
    ("HUD2.DPOSetTitle", Kind::Request),
    ("HUD2.DPOSetFormatType", Kind::Request),
    ("HUD2.ShowModifiedCentralMessage", Kind::Request),
    ("HUD2.SetActiveGroup", Kind::Request),
    ("HUD2.GetGroupHash", Kind::Answer(Answer::GroupHash)),
    ("HUD2.DeleteGroup", Kind::Request),
    ("Localize.ConvertText", Kind::Answer(Answer::FirstArg)),
    ("Localize.ConvertTextNoHash", Kind::Answer(Answer::FirstArg)),
    ("Objectives.MakeObjectivesFromGroup", Kind::MakeObjectives),
    ("Objectives.SetEvaluationStatus", Kind::Request),
    ("Objectives.ChangeObjectivePointsRequirement", Kind::Request),
    ("Objectives.ChangeObjectiveText", Kind::Request),
    ("Objectives.ResetObjectives", Kind::Request),
    ("Objectives.GetAccumulatedPoints", Kind::Answer(Answer::Points)),
    ("Objectives.DeleteObjectiveGroup", Kind::Request),
    ("Online.IsConnectedReady", Kind::Answer(Answer::False)),
    ("Online.GetLocalPlayerGamerTag", Kind::Answer(Answer::GamerTag)),
    ("Online.GetTopFriendScore", Kind::Answer(Answer::Zero)),
    ("Online.GetTopFriendName", Kind::Answer(Answer::Nil)),
    ("Online.SetLeaderboardScore", Kind::Request),
    ("Pause.DisablePauseMenuAndBackpack", Kind::Request),
    ("Pause.EnablePauseMenuAndBackpack", Kind::Request),
    ("Pause.UnpauseSimulation", Kind::Request),
    ("Progression.LockForPresentation", Kind::Request),
    ("SessionMarker.EnableSetSessionMarker", Kind::Request),
    ("SessionMarker.DisableSetSessionMarker", Kind::Request),
    ("SimulPlay.IsInSimulPlay", Kind::Answer(Answer::False)),
    ("SimulPlay.BeginSimulPlay", Kind::Request),
    ("SimulPlay.RegisterHUD", Kind::Request),
    ("SimulPlay.UpdateSimulPlayScore", Kind::Request),
    ("SimulPlay.GetBestSimulPlayScore", Kind::Answer(Answer::Zero)),
    ("SimulPlay.GetBestSimulPlayScoreOwner", Kind::Answer(Answer::Nil)),
    ("SimulPlay.IsBestSimulPlayScoreOwner", Kind::Answer(Answer::False)),
    ("VisualIndicators.ClearAllIndicators", Kind::Request),
    ("VisualIndicators.AddIndicator", Kind::Request),
    ("VisualIndicators.DeleteGroup", Kind::Request),
    ("cMsgEnterRealTime", Kind::Request),
];

/// Registers every native of `NATIVES` over `registry` (a mod's own registration of the same name is replaced).
pub(crate) fn register(registry: &mut NativeRegistry, answers: &Arc<Mutex<Answers>>) {
    register_table(registry, answers, NATIVES);
}

/// Registers `table`'s natives over `registry`, answering from `answers` (shared with challenge_graph_tutorials.rs).
pub(crate) fn register_table(registry: &mut NativeRegistry, answers: &Arc<Mutex<Answers>>, table: &[(&str, Kind)]) {
    for &(name, kind) in table {
        let a = answers.clone();
        registry.register(name, move |ctx: &mut NativeCtx, args: &[Value], _: &mut Heap| {
            let mut a = a.lock().unwrap();
            let first_num = || args.iter().find_map(Value::to_number);
            Ok(match kind {
                Kind::Request => {
                    ctx.request(args);
                    Vec::new()
                }
                Kind::Create => vec![ctx.create(args)],
                Kind::Answer(answer) => vec![match answer {
                    Answer::False => Value::Bool(false),
                    Answer::Nil => Value::Nil,
                    Answer::Zero => Value::Num(0.0),
                    Answer::GamerTag => Value::str("Player"),
                    Answer::PersonalBest => Value::Num(a.personal_best),
                    Answer::DiscoveryStatus => Value::Num(if a.intro_seen { 2.0 } else { 0.0 }),
                    Answer::Points => Value::Num(a.points),
                    Answer::GroupHash => Value::Num(GROUP_HASH),
                    Answer::FirstArg => args.first().cloned().unwrap_or_default(),
                    Answer::Distance => Value::Num(a.distance),
                }],
                Kind::SetHighScore => {
                    ctx.request(args);
                    if let Some(n) = first_num() {
                        a.personal_best = n;
                    }
                    Vec::new()
                }
                Kind::SetDiscoveryStatus => {
                    ctx.request(args);
                    a.intro_seen = true;
                    Vec::new()
                }
                Kind::MakeObjectives => {
                    let h = ctx.create(args);
                    a.objective_group = h.clone();
                    vec![h]
                }
                Kind::RemoveCountdown => {
                    ctx.request(args);
                    if let Some(n) = first_num() {
                        ctx.timers.remove(TimerId(n as u32));
                    }
                    Vec::new()
                }
                Kind::AddCountup => {
                    ctx.request(args);
                    vec![Value::Num(COUNTUP_BASE)]
                }
                // The recorder appends the started countdown's remaining ticks (the port's StartTimerHud value).
                Kind::StartTimerHud => {
                    let id = first_num().map(|n| TimerId(n as u32));
                    a.hud_timer = id;
                    let left = id.and_then(|id| ctx.timers.remaining(id)).unwrap_or(-1);
                    let mut with = args.to_vec();
                    with.push(Value::Num(left as f32));
                    ctx.request(&with);
                    Vec::new()
                }
            })
        });
    }
}

pub(crate) fn nums(args: &[Arg]) -> Vec<f32> {
    args.iter().filter_map(|a| if let Arg::Num(n) = a { Some(*n) } else { None }).collect()
}

pub(crate) fn strs(args: &[Arg]) -> Vec<&str> {
    args.iter().filter_map(|a| if let Arg::Str(s) = a { Some(s.as_str()) } else { None }).collect()
}

pub(crate) fn last_bool(args: &[Arg]) -> Option<bool> {
    args.iter().rev().find_map(|a| if let Arg::Bool(b) = a { Some(*b) } else { None })
}

fn target_text(s: &str) -> Option<TargetText> {
    [
        ("BEAT_OWNSPOT", TargetText::BeatOwnSpot),
        ("BEAT_KILLSPOT", TargetText::BeatKillSpot),
        ("BEAT_PERSONALSCORE", TargetText::BeatPersonalScore),
    ]
    .into_iter()
    .find_map(|(k, t)| s.contains(k).then_some(t))
}

/// The six UpdateHud closure calls fold into one `Command::UpdateHud`, flushed on `DPOSetFormatType`.
#[derive(Default)]
pub(crate) struct HudFold {
    score: Option<f32>,
    target: Option<f32>,
    personal_best: Option<f32>,
    title: Option<String>,
    objective_text: Option<String>,
}

/// One step's commands: the port's twins, and the graph-only calls (as text).
#[derive(Default)]
pub(crate) struct Translated {
    pub(crate) twins: Vec<Command>,
    pub(crate) extras: Vec<String>,
}

pub(crate) fn show(args: &[Arg]) -> String {
    let parts: Vec<String> = args
        .iter()
        .map(|a| match a {
            Arg::Nil => "nil".into(),
            Arg::Bool(b) => b.to_string(),
            Arg::Num(n) => n.to_string(),
            Arg::Str(s) => format!("'{s}'"),
            Arg::Userdata { handle, .. } => format!("ud:{handle:X}"),
            Arg::Table(_) => "table".into(),
            Arg::Function => "fn".into(),
        })
        .collect();
    parts.join(", ")
}

pub(crate) fn translate(cmds: &[GraphCommand], fold: &mut HudFold) -> Translated {
    let mut t = Translated::default();
    for c in cmds {
        let n = nums(&c.args);
        let s = strs(&c.args);
        let twin = match c.native.as_str() {
            "HUD2.Show" => {
                let component = match n.first().map(|x| *x as i32) {
                    Some(0) => Some(HudComponent::Timer),
                    Some(5) => Some(HudComponent::Objective),
                    Some(15) => Some(HudComponent::Dpo),
                    Some(24) => Some(HudComponent::OwnedIt),
                    Some(25) => Some(HudComponent::KilledIt),
                    _ => None,
                };
                component.zip(last_bool(&c.args)).map(|(h, on)| Command::ShowHud(h, on))
            }
            "HUD2.CreateGroup" => Some(Command::CreateHud),
            "HUD2.StartTimer" => n.last().map(|x| Command::StartTimerHud { ticks: *x as i32 }),
            "HUD2.DPOSetParams" => {
                if n.get(2) == Some(&0.0) {
                    (fold.score, fold.target) = (n.first().copied(), n.get(1).copied());
                } else {
                    fold.personal_best = n.get(1).copied();
                }
                continue;
            }
            "HUD2.DPOSetTitle" => {
                if n.last() == Some(&0.0) {
                    fold.title = s.get(1).map(|x| x.to_string());
                }
                continue;
            }
            "Objectives.ChangeObjectiveText" => {
                fold.objective_text = s.last().map(|x| x.to_string());
                continue;
            }
            "HUD2.DPOSetFormatType" => {
                let f = std::mem::take(fold);
                let raw = f.objective_text.clone().or(f.title.clone()).unwrap_or_default();
                match (f.score, f.target, f.personal_best, target_text(&raw)) {
                    (Some(score), Some(target), Some(pb), Some(text)) => Some(Command::UpdateHud {
                        score: score as i32,
                        target: target as i32,
                        personal_best: pb as i32,
                        text,
                    }),
                    _ => {
                        t.extras.push(format!(
                            "UpdateHud not folded: score {:?} target {:?} pb {:?} title {:?} text {:?}",
                            f.score, f.target, f.personal_best, f.title, f.objective_text
                        ));
                        None
                    }
                }
            }
            "HUD2.ShowModifiedCentralMessage" => Some(Command::ReturnToAreaMessage),
            "HUD2.ShowCentralMessage" if s.contains(&"ID_LEADERBOARD_NEW_PERSONAL_BEST") => {
                Some(Command::NewPersonalBestMessage)
            }
            // The graph re-arms both boundaries (trigger, scoring); the port has one command for the pair.
            "Trigger.ResetTriggerVolumeState" => {
                if t.twins.last() == Some(&Command::ResetTriggerVolumes) {
                    continue;
                }
                Some(Command::ResetTriggerVolumes)
            }
            "Pause.EnablePauseMenuAndBackpack" => Some(Command::PauseMenu(true)),
            "Pause.DisablePauseMenuAndBackpack" => Some(Command::PauseMenu(false)),
            "AI.RepositionAI" => Some(Command::Teleport),
            "Objectives.ResetObjectives" => Some(Command::ResetObjectives),
            "Objectives.SetEvaluationStatus" => last_bool(&c.args).map(Command::Evaluation),
            "Objectives.ChangeObjectivePointsRequirement" => n.last().map(|x| Command::SetPointRequirement(*x as i32)),
            "ChallengeStatus.SetHighScore" => n.first().map(|x| Command::SetHighScore(*x as i32)),
            "Discovery.SetDiscoveryStatus" => Some(Command::MarkIntroSeen),
            "HighlightReel.AddHighlightUsingDefinition" => Some(Command::AddHighlight),
            "HighlightReel.RemoveAllHighlights" => Some(Command::RemoveAllHighlights),
            "HighlightReel.PlayHighlightReel" => Some(Command::PlayHighlightReel),
            "Challenge.CompleteChallenge" => match n.last().map(|x| *x as i32) {
                Some(0) => Some(Command::Complete(Completion::Abandoned)),
                Some(1) => Some(Command::Complete(Completion::Owned)),
                Some(2) => Some(Command::Complete(Completion::Killed)),
                _ => None,
            },
            _ => None,
        };
        match twin {
            Some(cmd) => t.twins.push(cmd),
            None => t.extras.push(format!("{}({})", c.native, show(&c.args))),
        }
    }
    t
}

/// One step of the graph: the translated commands, VM errors and the graph's `print` lines.
#[derive(Default)]
pub(crate) struct Step {
    pub(crate) out: Translated,
    pub(crate) errors: Vec<VmError>,
    pub(crate) log: Vec<String>,
}

/// One own the spot run on the graph VM.
pub(crate) struct GraphOts {
    graph: Arc<Graph>,
    pub(crate) runner: Runner,
    pub(crate) host: GraphHost<'static>,
    pub(crate) answers: Arc<Mutex<Answers>>,
    fold: HudFold,
}

impl GraphOts {
    /// A run over a prepared runner (r0 already set): the `NATIVES` go over `natives`.
    pub(crate) fn new(
        graph: Arc<Graph>,
        mut natives: NativeRegistry,
        mut runner: Runner,
        reader: Option<TableReader<'static>>,
        local_player: f32,
        personal_best: i32,
        intro_seen: bool,
    ) -> Result<GraphOts, VmError> {
        let answers =
            Arc::new(Mutex::new(Answers { personal_best: personal_best as f32, intro_seen, ..Default::default() }));
        register(&mut natives, &answers);
        let mut host = GraphHost::new(natives, reader);
        host.state.local_player_id = local_player;
        host.state.asset_load_complete = true;
        host.install(&mut runner.heap)?;
        Ok(GraphOts { graph, runner, host, answers, fold: HudFold::default() })
    }

    /// A run with r0 = the challenge's provider row from the table (the path the teleport runtime uses).
    pub(crate) fn for_challenge(
        id: &str,
        data: &crate::challenge_graph_runtime::Loaded,
        personal_best: i32,
        intro_seen: bool,
    ) -> Result<GraphOts, String> {
        let provider = data.table.provider(id).ok_or_else(|| format!("{id}: not in the challenge table"))?;
        if data.table.state_graph(provider) != Some(data.graph_key) {
            return Err(format!("{id}: its StateGraph is not {GRAPH}"));
        }
        let runner = Runner::with_provider(provider).map_err(|e| format!("{id}: {e}"))?;
        let reader = TableReader::shared(data.table.clone());
        let local = crate::challenge_graph_runtime::LOCAL_PLAYER;
        GraphOts::new(data.graph.clone(), data.natives.clone(), runner, Some(reader), local, personal_best, intro_seen)
            .map_err(|e| format!("{id}: {e}"))
    }

    pub(crate) fn state(&self) -> &str {
        self.runner.current.as_deref().unwrap_or("")
    }

    pub(crate) fn personal_best(&self) -> i32 {
        self.answers.lock().unwrap().personal_best as i32
    }

    /// The HUD timer's countdown remaining ticks while it runs (the port's `out_of_bounds_ticks`).
    pub(crate) fn out_of_bounds_ticks(&self) -> Option<i32> {
        let id = self.answers.lock().unwrap().hud_timer?;
        self.host.timers.remaining(id)
    }

    fn message_id(&self, message: &str) -> Option<u32> {
        self.graph.states.iter().flat_map(|s| &s.handlers).find(|h| h.name == message).map(|h| h.message_id)
    }

    fn post(&mut self, message: &str, fields: &[(&str, Value)], errors: &mut Vec<VmError>) {
        if let Some(id) = self.message_id(message) {
            errors.extend(self.runner.post(&self.graph, &mut self.host, id, fields));
        }
    }

    fn finish(&mut self, errors: Vec<VmError>) -> Step {
        let raw = self.host.drain();
        Step { out: translate(&raw, &mut self.fold), errors, log: self.host.drain_log() }
    }

    pub(crate) fn start(&mut self) -> Step {
        let errors = self.runner.start(&self.graph, &mut self.host, INITIAL);
        self.finish(errors)
    }

    /// One 60 Hz tick of the challenge timers; each expiry is a `timerexpired` message.
    pub(crate) fn tick(&mut self) -> Step {
        let mut errors = Vec::new();
        for id in self.host.tick() {
            self.post("timerexpired", &[("TimerID", Value::Num(id.0 as f32))], &mut errors);
        }
        self.finish(errors)
    }

    pub(crate) fn handle(&mut self, event: Event) -> Step {
        let mut errors = Vec::new();
        let player = ("PlayerID", Value::Num(self.host.state.local_player_id));
        let group = self.answers.lock().unwrap().objective_group.clone();
        let volume = |s: &mut GraphOts, v: u64| s.runner.heap.new_userdata(UserdataKind::UInt64, v);
        match event {
            Event::HudLoaded => self.post("hudloaded", &[("GroupHash", Value::Num(GROUP_HASH))], &mut errors),
            Event::TriggerEnter { volume: v } => {
                let vol = volume(self, v);
                self.post("triggerentercollision", &[player, ("VolumeID", vol)], &mut errors)
            }
            Event::TriggerExit { volume: v } => {
                let vol = volume(self, v);
                self.post("triggerexitcollision", &[player, ("VolumeID", vol)], &mut errors)
            }
            Event::AllObjectivesComplete { points } => {
                self.answers.lock().unwrap().points = points as f32;
                self.post("allobjectivecomplete", &[("ObjectiveGroup", group)], &mut errors)
            }
            Event::NotEnoughPoints { points } => {
                self.answers.lock().unwrap().points = points as f32;
                self.post("didnotgetenoughpoints", &[player, ("ObjectiveGroup", group)], &mut errors)
            }
            Event::Wipeout => {
                self.post("wipeout", &[player, ("IsAPhysicsTeleport", Value::Bool(false))], &mut errors)
            }
            Event::WipeoutOver => self.post("wipeoutover", &[player], &mut errors),
            Event::ExitDiscovery => self.post("exitdiscoveryvolume", &[], &mut errors),
            Event::HighlightReelComplete => self.post("highlightreelcomplete", &[], &mut errors),
            Event::Abandon => self.post("abandonchallenge", &[], &mut errors),
            Event::Terminate => self.post("terminatechallenge", &[], &mut errors),
            Event::RestartChallenge => self.post("restartchallenge", &[], &mut errors),
        }
        self.finish(errors)
    }
}

/// What challenges.rs drives: the hand port, plus the graph while the opt-in is on. The port runs alongside on the same
/// events so a graph error can hand the run back to it mid-run; while the graph drives, its commands are the ones
/// carried out.
pub(crate) struct OtsDriver {
    pub(crate) port: skate_core::challenges::ots::Ots,
    graph: Option<Box<GraphOts>>,
    id: String,
    diverged: bool,
}

impl OtsDriver {
    pub(crate) fn port(id: &str, port: skate_core::challenges::ots::Ots) -> OtsDriver {
        OtsDriver { port, graph: None, id: id.to_string(), diverged: false }
    }

    pub(crate) fn with_graph(id: &str, port: skate_core::challenges::ots::Ots, graph: GraphOts) -> OtsDriver {
        OtsDriver { port, graph: Some(Box::new(graph)), id: id.to_string(), diverged: false }
    }

    pub(crate) fn on_graph(&self) -> bool {
        self.graph.is_some()
    }

    pub(crate) fn personal_best(&self) -> i32 {
        self.graph.as_ref().map_or(self.port.personal_best(), |g| g.personal_best())
    }

    pub(crate) fn out_of_bounds_ticks(&self) -> Option<i32> {
        match &self.graph {
            Some(g) => g.out_of_bounds_ticks(),
            None => self.port.out_of_bounds_ticks(),
        }
    }

    pub(crate) fn start(&mut self) -> Vec<Command> {
        let port = self.port.start();
        self.pick(port, GraphOts::start, "start")
    }

    pub(crate) fn handle(&mut self, event: Event) -> Vec<Command> {
        let port = self.port.handle(event);
        self.pick(port, |g| g.handle(event), "event")
    }

    pub(crate) fn tick(&mut self) -> Vec<Command> {
        let port = self.port.tick();
        self.pick(port, GraphOts::tick, "tick")
    }

    fn pick(&mut self, port: Vec<Command>, step: impl FnOnce(&mut GraphOts) -> Step, what: &str) -> Vec<Command> {
        let Some(g) = self.graph.as_mut() else { return port };
        let s = step(g);
        if let Some(e) = s.errors.first() {
            bevy::log::warn!(
                "SKATE_GRAPH_OTS {} stopped, back to the hand port: {GRAPH} state {} {what}: {e} ({})",
                self.id,
                g.state(),
                s.log.join("; ")
            );
            self.graph = None;
            return port;
        }
        if s.out.twins != port && !self.diverged {
            self.diverged = true;
            bevy::log::info!(
                "SKATE_GRAPH_OTS {} {what} differs from the hand port (logged once): graph [{}] {:?}, port [{:?}] {:?}",
                self.id,
                g.state(),
                s.out.twins,
                self.port.state(),
                port
            );
        }
        s.out.twins
    }
}
