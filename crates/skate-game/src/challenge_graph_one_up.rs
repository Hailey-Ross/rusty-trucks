//! One ups on retail's own graph `1up` (< turn_based_leader; opt-in Graph Challenges; doc 42 "One up on the retail
//! graph"). The pattern of challenge_graph_films.rs: the shared natives tables plus the one up natives answered as
//! offline single player, the recorded calls translated to the hand port's `one_up_run::Command`s. The pro's riding
//! (AI.StartPath, the skill level and score bias) stays the hand port's contest AI; only the challenge flow is
//! translated. Competitor ids: the player 0, the pros 1.. (Online.GetLocalPlayerID answers 0 here).
use std::sync::{Arc, Mutex};

use skate_core::challenges::graph_vm::runner::{Graph, Runner, INITIAL};
use skate_core::challenges::graph_vm::value::{Heap, Value};
use skate_core::challenges::graph_vm::VmError;
use skate_core::challenges::one_up_run::{Banner, Command, Event, OneUpRun, Skill};
use skate_core::challenges::Completion;

use crate::challenge_graph_host::{GraphCommand, GraphHost, NativeCtx, NativeRegistry};
use crate::challenge_graph_ots::{last_bool, nums, register, register_table, show, strs, Answer, Answers, Kind as NativeKind, GROUP_HASH};
use crate::challenge_table::TableReader;

pub(crate) const GRAPH: &str = "1up";

// enums.json
const SINGLE_PLAYER: f32 = 1.0;
const EFFECT_FADE_IN: f32 = 1.0;
const EFFECT_FADE_OUT: f32 = 2.0;
const HUD_LEADERBOARD: i32 = 10;
const HUD_DPO: i32 = 15;

const NATIVES: &[(&str, NativeKind)] = &[
    ("AI.FilterReset", NativeKind::Request),
    ("AI.LoadPaths", NativeKind::Answer(Answer::Zero)),
    ("AI.PinAI", NativeKind::Request),
    ("AI.SelectCharacters", NativeKind::Request),
    ("AI.SetPreferredAIPathSkillLevel", NativeKind::Request),
    ("AI.SetScoreBiasMultiplier", NativeKind::Request),
    ("AI.SpawnAIAtLocation", NativeKind::Request),
    ("AI.StartPath", NativeKind::Request),
    ("AI.UnloadPaths", NativeKind::Request),
    ("AI.UnpinAI", NativeKind::Request),
    ("AI.UnspawnAI", NativeKind::Request),
    ("ChallengeAsset.ActivateChallengeAssetLoadScreen", NativeKind::Request),
    ("ChallengeAsset.DeactivateChallengeAssetLoadScreen", NativeKind::Request),
    ("ChallengeManager.SwitchCamera", NativeKind::Request),
    ("ChallengeManager.SwitchChallengeCamera", NativeKind::Request),
    ("ChallengeSpeech.PlayNPCSpeechUsingOverrideAttribute", NativeKind::Request),
    ("ChallengeSpeech.PlaySkaterSpeech", NativeKind::Request),
    ("ChallengeTimer.RemoveHUDCountdownTimer", NativeKind::RemoveCountdown),
    ("Debug.IsDebugEnabled", NativeKind::Answer(Answer::False)),
    ("Effects.ResetEffect", NativeKind::Request),
    ("FrontEnd.OpenContinueRetryDialog", NativeKind::Request),
    ("FrontEnd.Results_SetNumPlayers", NativeKind::Request),
    ("FrontEnd.Results_SetPlayerData", NativeKind::Request),
    ("FrontEnd.SetEndChallengeOption", NativeKind::Request),
    ("GameMode.OneUpSpeedRounds", NativeKind::Answer(Answer::False)),
    ("HighlightReel.RemoveHighlight", NativeKind::Request),
    ("HUD2.ClearModifiedCentralMessage", NativeKind::Request),
    ("HUD2.LeaderboardHUDInit", NativeKind::Request),
    ("HUD2.LeaderboardHUDReset", NativeKind::Request),
    ("HUD2.LeaderboardHUDSetInt", NativeKind::Request),
    ("HUD2.LeaderboardHUDSetRank", NativeKind::Request),
    ("HUD2.LeaderboardSetTurn", NativeKind::Request),
    ("HUD2.ShowCustomCentralMessage", NativeKind::Request),
    ("HUD2.ShowSkateMessage", NativeKind::Request),
    ("HUD2.StartCountdown", NativeKind::StartTimerHud),
    ("Objectives.MakeObjectives", NativeKind::Create),
    ("Objectives.ResetObjective", NativeKind::Request),
    ("Online.IsPlayerDisconnected", NativeKind::Answer(Answer::False)),
    ("Online.IsTeamChallenge", NativeKind::Answer(Answer::False)),
    ("Online.GetTeam", NativeKind::Answer(Answer::Zero)),
    ("Online.SwitchCamera", NativeKind::Request),
    ("Progression.UnlockFromPresentation", NativeKind::Request),
    ("SessionMarker.ClearSessionMarker", NativeKind::Request),
    ("SessionMarker.SetSessionMarker", NativeKind::Request),
    ("Telemetry.BeginNewRound", NativeKind::Request),
    ("Telemetry.RoundFinished", NativeKind::Request),
    ("Telemetry.SendAttempt", NativeKind::Request),
    ("VisualIndicators.RemoveIndicator", NativeKind::Request),
    ("VisualIndicators.SetObjectiveVisualIndicator", NativeKind::Request),
];

/// What the one up queries answer: the pros on the row, the landed sequence's score, the reel's highlights.
#[derive(Default)]
pub(crate) struct OneUpAnswers {
    pub(crate) pros: u32,
    pub(crate) sequence_score: f32,
    pub(crate) highlights: u32,
    /// Objectives.MakeObjectives handles in competitor order.
    pub(crate) groups: Vec<f32>,
}

/// Online.GetSkaterName: a stable tag the translation reads the competitor back from.
fn name_of(id: f32) -> String {
    format!("P{}", id as i32)
}

fn competitor_in(s: &str) -> Option<usize> {
    let at = s.find('P')?;
    let digits: String = s[at + 1..].chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn register_one_up(registry: &mut NativeRegistry, a: &Arc<Mutex<OneUpAnswers>>) {
    let l = a.clone();
    registry.register("AI.GetNumCompetitors", move |_: &mut NativeCtx, _: &[Value], _: &mut Heap| Ok(vec![Value::Num(l.lock().unwrap().pros as f32)]));
    registry.register("Challenge.GetGameMode", |_: &mut NativeCtx, _: &[Value], _: &mut Heap| Ok(vec![Value::Num(SINGLE_PLAYER)]));
    registry.register("Online.GetLocalPlayerID", |_: &mut NativeCtx, _: &[Value], _: &mut Heap| Ok(vec![Value::Num(0.0)]));
    registry.register("Online.GetSkaterName", |_: &mut NativeCtx, args: &[Value], _: &mut Heap| {
        Ok(vec![Value::str(&name_of(args.first().and_then(Value::to_number).unwrap_or(0.0)))])
    });
    let l = a.clone();
    registry.register("Trick.GetCompletedSequenceScore", move |_: &mut NativeCtx, _: &[Value], _: &mut Heap| {
        Ok(vec![Value::Num(l.lock().unwrap().sequence_score)])
    });
    let l = a.clone();
    registry.register("Objectives.MakeObjectives", move |ctx: &mut NativeCtx, args: &[Value], _: &mut Heap| {
        let h = ctx.create(args);
        l.lock().unwrap().groups.extend(h.to_number());
        Ok(vec![h])
    });
    let l = a.clone();
    registry.register("HighlightReel.GetNumberOfHighlights", move |_: &mut NativeCtx, _: &[Value], _: &mut Heap| {
        Ok(vec![Value::Num(l.lock().unwrap().highlights as f32)])
    });
    for (name, delta) in [("HighlightReel.AddHighlightUsingDefinition", 1), ("HighlightReel.RemoveHighlight", -1),
        ("HighlightReel.RemoveAllHighlights", 0)] {
        let l = a.clone();
        registry.register(name, move |ctx: &mut NativeCtx, args: &[Value], _: &mut Heap| {
            ctx.request(args);
            let mut l = l.lock().unwrap();
            l.highlights = if delta == 0 { 0 } else { l.highlights.saturating_add_signed(delta) };
            Ok(if delta == 1 { vec![Value::Num(l.highlights as f32)] } else { Vec::new() })
        });
    }
    registry.register("ChallengeTimer.AddHUDCountdownTimer", |ctx: &mut NativeCtx, args: &[Value], _: &mut Heap| {
        let seconds = args.first().and_then(Value::to_number).unwrap_or(0.0);
        Ok(vec![Value::Num(ctx.timers.add_countdown(seconds).0 as f32)])
    });
    for name in ["Debug.DebugTextPermanent", "Debug.RemoveTextPermanent", "Debug.Print"] {
        registry.register(name, |_: &mut NativeCtx, _: &[Value], _: &mut Heap| Ok(Vec::new()));
    }
}

fn skill(n: f32) -> Option<Skill> {
    // AI.eSkillLevel (enums.json)
    Some(match n as i32 {
        0 => Skill::Easy,
        1 => Skill::Medium,
        2 => Skill::Hard,
        3 => Skill::VeryHard,
        4 => Skill::Extreme,
        _ => return None,
    })
}

/// One step's commands: the port's twins, and the graph-only calls (as text).
#[derive(Default, Debug)]
pub(crate) struct Translated {
    pub(crate) twins: Vec<Command>,
    pub(crate) extras: Vec<String>,
}

/// What the translation carries between steps and reads from the graph's vars after a step.
#[derive(Default, Clone)]
pub(crate) struct Fold {
    competitors: usize,
    letters: Vec<u32>,
    results: Vec<(usize, u32, u32)>,
    skill: Option<Skill>,
    dpo_title: Option<usize>,
    /// vars after the step: CurrentCompetitorIndex - 1, RoundLeaderPlayerIndex - 1, RoundHasLeader,
    /// ChallengeCompleteResult, CurrentStartIndex.
    runner: usize,
    leader: Option<usize>,
    has_leader: bool,
    result: f32,
    rotation: usize,
}

impl Fold {
    fn translate(&mut self, cmds: &[GraphCommand], state: &str) -> Translated {
        let mut t = Translated::default();
        let mut placed = false;
        for (i, c) in cmds.iter().enumerate() {
            let cleanup = cmds.get(i + 1).is_some_and(|x| x.native == "SessionMarker.ClearSessionMarker");
            let n = nums(&c.args);
            let s = strs(&c.args);
            let id = n.first().map(|x| *x as usize);
            let text = s.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",");
            let who = s.iter().skip(1).find_map(|x| competitor_in(x)).or_else(|| s.first().and_then(|x| competitor_in(x)));
            let twin = match c.native.as_str() {
                "ChallengePresentation.StartPresentation" => Some(Command::Intro),
                "AI.PinAI" if state != "setup_code" && state != "spawn_players" => id.map(|c| Command::Pin { competitor: c, on: true }),
                // cleanup_challenge@10-13 releases the player (UnpinAI then ClearSessionMarker): no port twin.
                "AI.UnpinAI" if !cleanup => id.map(|c| Command::Pin { competitor: c, on: false }),
                "AI.SetPreferredAIPathSkillLevel" => {
                    self.skill = n.get(1).and_then(|x| skill(*x));
                    continue;
                }
                "AI.SetScoreBiasMultiplier" => match (self.skill, n.get(1)) {
                    (Some(skill), Some(m)) if !matches!(t.twins.last(), Some(Command::AiDifficulty { .. })) =>
                        Some(Command::AiDifficulty { skill, multiplier: *m }),
                    _ => continue,
                },
                "HUD2.LeaderboardHUDSetInt" => {
                    let (Some(c), Some(v)) = (n.first(), n.get(1)) else { continue };
                    let c = *c as usize;
                    if self.letters.len() < self.competitors {
                        self.letters.resize(self.competitors, 0);
                    }
                    if let Some(slot) = self.letters.get_mut(c) {
                        *slot = *v as u32;
                    }
                    if c + 1 == self.competitors { Some(Command::Letters(self.letters.clone())) } else { continue }
                }
                "HUD2.LeaderboardHUDSetRank" => continue,
                "HUD2.Show" => match (n.first().map(|x| *x as i32), last_bool(&c.args)) {
                    (Some(HUD_LEADERBOARD), Some(true)) => Some(Command::ShowLeaderboard),
                    (Some(HUD_DPO), Some(false)) => {
                        self.dpo_title = None;
                        Some(Command::Dpo { score: 0.0, target: None, title: None })
                    }
                    _ => None,
                },
                "HUD2.LeaderboardSetTurn" => id.map(|r| Command::Turn { runner: r }),
                "Effects.StartEffect" if n.first() == Some(&EFFECT_FADE_OUT) => n.get(1).map(|s| Command::FadeOut(*s)),
                "Effects.StartEffect" if n.first() == Some(&EFFECT_FADE_IN) => n.get(1).map(|s| Command::FadeIn(*s)),
                "AI.RepositionAI" if state == "setup_run" => {
                    if placed {
                        continue;
                    }
                    placed = true;
                    Some(Command::Place { runner: self.runner, rotation: self.rotation })
                }
                "HUD2.DPOSetTitle" => {
                    self.dpo_title = who;
                    if let Some(Command::Dpo { title, .. }) = t.twins.last_mut() {
                        *title = who;
                    }
                    continue;
                }
                "HUD2.DPOSetParams" => Some(Command::Dpo { score: n.first().copied().unwrap_or(0.0), target: n.get(1).copied(), title: self.dpo_title }),
                "HUD2.StartCountdown" => n.last().map(|x| Command::StartCountdownHud { ticks: *x as i32 }),
                "HUD2.StartTimer" => n.last().map(|x| Command::RunStart { runner: self.runner, ticks: *x as i32 }),
                "SessionMarker.SetSessionMarker" => Some(Command::SetSessionMarker),
                "Objectives.SetEvaluationStatus" if state == "perform_run" && last_bool(&c.args) == Some(false) =>
                    Some(Command::RunStop { runner: self.runner }),
                "HUD2.ShowSkateMessage" => n.first().map(|l| Command::ShowLetters { runner: self.runner, letters: *l as u32 }),
                "ChallengeSpeech.PlaySkaterSpeech" => n.get(1).map(|e| Command::Speech { event: *e as u32, param: n.get(2).map_or(0, |p| *p as u32) }),
                "HighlightReel.AddHighlightUsingDefinition" if state == "perform_run" => Some(Command::HighlightBestLine),
                // highlight_reel.stateenter@30-50 adds the fallback clip only with no highlight: the port's HighlightIfNone.
                "HighlightReel.AddHighlightUsingDefinition" => continue,
                "HighlightReel.RemoveAllHighlights" => Some(Command::RemoveAllHighlights),
                "HighlightReel.PlayHighlightReel" => {
                    t.twins.push(Command::HighlightIfNone);
                    Some(Command::PlayHighlightReel)
                }
                "FrontEnd.Results_SetPlayerData" => {
                    if let (Some(c), Some(place), Some(l)) = (n.first(), n.get(1), n.get(2)) {
                        self.results.push((*c as usize, *place as u32, *l as u32));
                    }
                    if self.results.len() == self.competitors { Some(Command::Results(std::mem::take(&mut self.results))) } else { continue }
                }
                "FrontEnd.OpenContinueRetryDialog" => Some(Command::EndOptions { won: self.result != 0.0 }),
                "Challenge.CompleteChallenge" => match n.last().map(|x| *x as i32) {
                    Some(0) => Some(Command::Complete(Completion::Abandoned)),
                    Some(1) => Some(Command::Complete(Completion::Owned)),
                    Some(2) => Some(Command::Complete(Completion::Killed)),
                    _ => None,
                },
                "HUD2.ShowCentralMessage" | "HUD2.ShowModifiedCentralMessage" | "HUD2.ShowCustomCentralMessage" => {
                    let has = |k: &str| text.contains(k);
                    let banner = if has("ISLEADING") {
                        let score = text.rsplit(',').next().and_then(|x| x.parse().ok()).unwrap_or(0.0);
                        Some(Banner::IsLeading { leader: who.or(self.leader).unwrap_or(0), score })
                    } else if has("OTHERSTURN") || has("SETYOURSCORE") || has("YOURTURN") {
                        Some(Banner::Turn { runner: self.runner, setting: !self.has_leader })
                    } else if has("ONEUPPED") {
                        Some(Banner::OneUpped { runner: self.runner })
                    } else if has("BAIL") {
                        Some(Banner::Bailed { runner: self.runner })
                    } else if has("ELIMINATED") {
                        Some(Banner::Eliminated { runner: who.unwrap_or(self.runner) })
                    } else if has("SCORENOTSET") {
                        Some(Banner::ScoreNotSet)
                    } else if has("SCORESET") {
                        Some(Banner::ScoreSet { runner: self.runner, score: s.get(1).and_then(|x| x.parse().ok()).unwrap_or(0.0),
                            first: !has("NEWSCORESET") })
                    } else if has("OUTFORROUND") || has("SCOREDLOW") {
                        Some(Banner::OutForRound { runner: who.unwrap_or(self.runner) })
                    } else if has("ROUNDOVER") {
                        who.map(|l| Banner::RoundOver { leader: l })
                    } else if has("_WINS") {
                        who.map(|w| Banner::Wins { winner: w })
                    } else {
                        None
                    };
                    // The port shows the turn banner before LeaderboardSetTurn; the graph after it, in the same step.
                    if let Some(b @ Banner::Turn { .. }) = banner {
                        let at = t.twins.iter().rposition(|x| matches!(x, Command::Turn { .. })).unwrap_or(t.twins.len());
                        t.twins.insert(at, Command::Banner(b));
                        continue;
                    }
                    banner.map(Command::Banner)
                }
                _ => None,
            };
            match twin {
                Some(cmd) => t.twins.push(cmd),
                None => t.extras.push(format!("{}({})", c.native, show(&c.args))),
            }
        }
        t
    }
}

#[derive(Default)]
pub(crate) struct Step {
    pub(crate) out: Translated,
    pub(crate) errors: Vec<VmError>,
    pub(crate) log: Vec<String>,
}

/// One one up run on the graph VM.
pub(crate) struct GraphOneUp {
    graph: Arc<Graph>,
    pub(crate) runner: Runner,
    pub(crate) host: GraphHost<'static>,
    pub(crate) one_up: Arc<Mutex<OneUpAnswers>>,
    fold: Fold,
}

impl GraphOneUp {
    pub(crate) fn new(graph: Arc<Graph>, mut natives: NativeRegistry, mut runner: Runner, reader: Option<TableReader<'static>>,
        pros: u32) -> Result<GraphOneUp, VmError> {
        let answers = Arc::new(Mutex::new(Answers::default()));
        let one_up = Arc::new(Mutex::new(OneUpAnswers { pros, ..Default::default() }));
        register(&mut natives, &answers);
        register_table(&mut natives, &answers, NATIVES);
        register_one_up(&mut natives, &one_up);
        let mut host = GraphHost::new(natives, reader);
        host.state.local_player_id = 0.0;
        host.state.asset_load_complete = true;
        host.install(&mut runner.heap)?;
        let fold = Fold { competitors: pros as usize + 1, ..Default::default() };
        Ok(GraphOneUp { graph, runner, host, one_up, fold })
    }

    /// A run with r0 = the row's provider from the challenge table.
    pub(crate) fn for_challenge(id: &str, data: &crate::challenge_graph_runtime::Loaded, pros: u32) -> Result<GraphOneUp, String> {
        let provider = data.table.provider(id).ok_or_else(|| format!("{id}: not in the challenge table"))?;
        if data.table.state_graph(provider) != Some(data.graph_key) {
            return Err(format!("{id}: its StateGraph is not the loaded graph"));
        }
        let runner = Runner::with_provider(provider).map_err(|e| format!("{id}: {e}"))?;
        let reader = TableReader::shared(data.table.clone());
        GraphOneUp::new(data.graph.clone(), data.natives.clone(), runner, Some(reader), pros).map_err(|e| format!("{id}: {e}"))
    }

    pub(crate) fn state(&self) -> &str {
        self.runner.current.as_deref().unwrap_or("")
    }

    fn var(&self, name: &str) -> Value {
        let Value::Table(vars) = self.runner.vars.clone() else { return Value::Nil };
        self.runner.heap.get_field(vars, name).unwrap_or_default()
    }

    fn num(&self, name: &str) -> Option<f32> {
        self.var(name).to_number()
    }

    fn post(&mut self, message: &str, fields: &[(&str, Value)], errors: &mut Vec<VmError>) {
        let id = self.graph.states.iter().flat_map(|s| &s.handlers).find(|h| h.name == message).map(|h| h.message_id);
        if let Some(id) = id {
            errors.extend(self.runner.post(&self.graph, &mut self.host, id, fields));
        }
    }

    fn finish(&mut self, errors: Vec<VmError>, state: String) -> Step {
        let raw = self.host.drain();
        self.fold.runner = self.num("CurrentCompetitorIndex").map_or(0, |i| (i - 1.0).max(0.0) as usize);
        self.fold.leader = self.num("RoundLeaderPlayerIndex").filter(|i| *i >= 1.0).map(|i| (i - 1.0) as usize);
        self.fold.has_leader = self.var("RoundHasLeader") == Value::Bool(true);
        self.fold.result = self.num("ChallengeCompleteResult").unwrap_or(0.0);
        self.fold.rotation = self.num("CurrentStartIndex").unwrap_or(0.0) as usize;
        let out = self.fold.translate(&raw, &state);
        Step { out, errors, log: self.host.drain_log() }
    }

    /// The graph's states before the port's first command: setup_code with the HUD loaded at once (the HUD group is
    /// ours), asset_load with the assets loaded, spawn_players, check_players (its 0.5 s WaitOnPresEntities timer runs
    /// in `tick`).
    pub(crate) fn start(&mut self) -> Step {
        let mut errors = self.runner.start(&self.graph, &mut self.host, INITIAL);
        self.post("hudloaded", &[("GroupHash", Value::Num(GROUP_HASH))], &mut errors);
        self.finish(errors, "setup_code".into())
    }

    pub(crate) fn tick(&mut self) -> Step {
        let mut errors = Vec::new();
        let state = self.state().to_string();
        let run_timer = self.num("ChallengeTimerID");
        let mut timed_out = false;
        for id in self.host.tick() {
            timed_out |= state == "perform_run" && run_timer == Some(id.0 as f32);
            self.post("timerexpired", &[("TimerID", Value::Num(id.0 as f32))], &mut errors);
        }
        let mut step = self.finish(errors, state);
        // perform_run.timerexpired@2-6 only changes state: the run's HUD countdown ran out. RunStop is the host's own
        // step (it hides the timer), not an objectives change; a bail's RunStop comes from its SetEvaluationStatus(false).
        if timed_out {
            step.out.twins.insert(0, Command::RunStop { runner: self.fold.runner });
        }
        step
    }

    pub(crate) fn handle(&mut self, event: Event) -> Step {
        let mut errors = Vec::new();
        let state = self.state().to_string();
        match event {
            Event::IntroFinished => {
                let group = self.var("ChallengeIntroPresentationGroup");
                self.post("presentationeventgroupfinished", &[("ChallengePresentationGroup", group)], &mut errors)
            }
            Event::FadeOutDone => self.post("effectfinished", &[("Effect", Value::Num(EFFECT_FADE_OUT))], &mut errors),
            Event::FadeInDone => self.post("effectfinished", &[("Effect", Value::Num(EFFECT_FADE_IN))], &mut errors),
            Event::Placed => {
                for id in 0..self.fold.competitors {
                    self.post("skaterteleportcomplete", &[("PlayerID", Value::Num(id as f32))], &mut errors);
                }
            }
            Event::Sequence { competitor, score } => {
                let group = {
                    let mut a = self.one_up.lock().unwrap();
                    a.sequence_score = score;
                    a.groups.get(competitor).copied()
                };
                let g = group.map_or(Value::Nil, Value::Num);
                self.post("objectivecomplete", &[("ObjectiveGroup", g), ("ObjectiveIndex", Value::Num(0.0))], &mut errors)
            }
            Event::Wipeout { competitor } => self.post("wipeout", &[("PlayerID", Value::Num(competitor as f32))], &mut errors),
            Event::ReelComplete => self.post("highlightreelcomplete", &[], &mut errors),
            Event::Continue => self.post("hudcontinue", &[], &mut errors),
            Event::Retry => self.post("hudretry", &[], &mut errors),
            Event::Restart => self.post("restartchallenge", &[], &mut errors),
            Event::Abandon => self.post("abandonchallenge", &[], &mut errors),
        }
        self.finish(errors, state)
    }
}

/// What one_up_host.rs drives: the hand port, plus the graph while the opt-in is on (port alongside on the same
/// events, the graph's commands carried out, the port takes over on a VM error).
pub(crate) struct OneUpDriver {
    pub(crate) port: OneUpRun,
    graph: Option<Box<GraphOneUp>>,
    id: String,
    diverged: bool,
}

impl OneUpDriver {
    pub(crate) fn port(id: &str, port: OneUpRun) -> OneUpDriver {
        OneUpDriver { port, graph: None, id: id.to_string(), diverged: false }
    }

    pub(crate) fn with_graph(id: &str, port: OneUpRun, graph: GraphOneUp) -> OneUpDriver {
        OneUpDriver { port, graph: Some(Box::new(graph)), id: id.to_string(), diverged: false }
    }

    pub(crate) fn on_graph(&self) -> bool {
        self.graph.is_some()
    }

    pub(crate) fn start(&mut self) -> Vec<Command> {
        let port = self.port.start();
        self.pick(port, GraphOneUp::start, "start")
    }

    pub(crate) fn handle(&mut self, event: Event) -> Vec<Command> {
        let port = self.port.handle(event.clone());
        self.pick(port, |g| g.handle(event), "event")
    }

    pub(crate) fn tick(&mut self) -> Vec<Command> {
        let port = self.port.tick();
        self.pick(port, GraphOneUp::tick, "tick")
    }

    fn pick(&mut self, port: Vec<Command>, step: impl FnOnce(&mut GraphOneUp) -> Step, what: &str) -> Vec<Command> {
        let Some(g) = self.graph.as_mut() else { return port };
        let s = step(g);
        if let Some(e) = s.errors.first() {
            bevy::log::warn!("SKATE_GRAPH_ONEUP {} stopped, back to the hand port: state {} {what}: {e} ({})", self.id, g.state(), s.log.join("; "));
            self.graph = None;
            return port;
        }
        if s.out.twins != port && !self.diverged {
            self.diverged = true;
            bevy::log::info!("SKATE_GRAPH_ONEUP {} {what} differs from the hand port (logged once): graph [{}] {:?}, port [{:?}] {:?}",
                self.id, g.state(), s.out.twins, self.port.state(), port);
        }
        s.out.twins
    }
}
