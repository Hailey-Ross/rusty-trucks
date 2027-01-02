//! Races on retail's own graph `race_shared` (< race_based, which has no states; opt-in Graph Challenges; doc 42
//! "Races on the retail graph"). The pattern of challenge_graph_contests.rs: the shared natives tables, the contest
//! table, plus the race natives answered as offline single player. The racers' riding stays the hand port's race AI
//! (race_ai_host.rs); their ETAs answer Race.GetEstimatedTimeToFinish. Competitor ids: the player 0, the AI 1..
//! (setup_code@359-371 with Online.GetLocalPlayerID 0).
use std::sync::{Arc, Mutex};

use skate_core::challenges::graph_vm::runner::{Graph, Runner, INITIAL};
use skate_core::challenges::graph_vm::value::{Heap, Value};
use skate_core::challenges::graph_vm::VmError;
use skate_core::challenges::race_run::{Banner, Command, Event, RaceRun};
use skate_core::challenges::timers::{TimerId, TICKS_PER_SECOND};
use skate_core::challenges::Completion;

use crate::challenge_graph_host::{GraphCommand, GraphHost, NativeCtx, NativeRegistry};
use crate::challenge_graph_ots::{nums, register, register_table, show, strs, Answer, Answers, Kind as NativeKind, GROUP_HASH};
use crate::challenge_table::TableReader;

pub(crate) const GRAPH: &str = "race_shared";

// enums.json
const SINGLE_PLAYER: f32 = 1.0;
const HUD_LEADERBOARD: f32 = 10.0;
const HUD_DPO: f32 = 15.0;
const HUD_OWNED_IT: f32 = 24.0;
const HUD_KILLED_IT: f32 = 25.0;

/// The race natives in neither shared table, each answered as offline single player.
const NATIVES: &[(&str, NativeKind)] = &[
    ("AI.GetPathCount", NativeKind::Answer(Answer::Zero)),
    ("AI.LoadRaceHeatPaths", NativeKind::Answer(Answer::Zero)),
    ("AI.StartLapPaths", NativeKind::Request),
    ("ChallengeAsset.IsChallengeAssetLoadComplete", NativeKind::Answer(Answer::False)),
    ("ChallengeManager.SwitchChallengeCamera", NativeKind::Request),
    ("ChallengeMusic.UpdateLapRaceMusic", NativeKind::Answer(Answer::Zero)),
    ("ChallengeReplay.ResetReplayBuffer", NativeKind::Request),
    ("ChallengeSpeech.PlayFollowMeWarningSpeech", NativeKind::Request),
    ("ChallengeSpeech.PlayNPCSpeech", NativeKind::Request),
    ("ChallengeSpeech.PlaySkaterSpeech", NativeKind::Request),
    ("ChallengeTimer.RemoveCountdownTimer", NativeKind::RemoveCountdown),
    ("Debug.DebugTextTimed", NativeKind::Request),
    ("Effects.StartKilledItEffect", NativeKind::Request),
    ("Effects.StopKilledItEffect", NativeKind::Request),
    ("FollowTheLeader.GetDistance", NativeKind::Answer(Answer::Zero)),
    ("FollowTheLeader.GetMaxDistance", NativeKind::Answer(Answer::Zero)),
    ("FollowTheLeader.GetMinDistance", NativeKind::Answer(Answer::Zero)),
    ("FollowTheLeader.GetRecoveryCharacter", NativeKind::Answer(Answer::Zero)),
    ("FollowTheLeader.GetRecoverySpeechID", NativeKind::Answer(Answer::Zero)),
    ("FollowTheLeader.GetRepeatTime", NativeKind::Answer(Answer::Zero)),
    ("FollowTheLeader.GetTimeBeforeWarningPlayed", NativeKind::Answer(Answer::Zero)),
    ("FollowTheLeader.GetWarningCharacter", NativeKind::Answer(Answer::Zero)),
    ("FollowTheLeader.GetWarningFollowee", NativeKind::Answer(Answer::Zero)),
    ("FollowTheLeader.GetWarningSpeechID", NativeKind::Answer(Answer::Zero)),
    ("FollowTheLeader.RegisterDistanceCallback", NativeKind::Answer(Answer::Zero)),
    ("FollowTheLeader.SetActorIDs", NativeKind::Request),
    ("FollowTheLeader.SetWarningInfo", NativeKind::Request),
    ("FollowTheLeader.StartDistanceUpdates", NativeKind::Request),
    ("FollowTheLeader.StopDistanceUpdates", NativeKind::Request),
    ("FollowTheLeader.UnregisterDistanceCallback", NativeKind::Request),
    ("FrontEnd.Results_SetPlayerTime", NativeKind::Request),
    ("FrontEnd.Results_SetSecondLBPlayerTime", NativeKind::Request),
    ("HUD2.DPOSetTeamColour", NativeKind::Request),
    ("HUD2.LeaderboardHUDSetShowPlayers", NativeKind::Request),
    ("HUD2.LeaderboardHUDSetTeamHighlight", NativeKind::Request),
    ("HUD2.SetupDistanceHUDData", NativeKind::Request),
    ("HUD2.ShowCentralMessage", NativeKind::Request),
    ("HUD2.ShowChallengeFailedMessage", NativeKind::Request),
    ("Icon.SetVisibility", NativeKind::Request),
    ("Map.AddRaceCheckPoint", NativeKind::Create),
    ("Map.AddRaceFinish", NativeKind::Create),
    ("Map.AddRaceGate", NativeKind::Create),
    ("Map.RemoveRaceObject", NativeKind::Request),
    ("NIS.ClearPreloadedNIS", NativeKind::Request),
    ("NIS.EnterOnlineNISUsingDefinition", NativeKind::Request),
    ("NIS.PreloadNIS", NativeKind::Request),
    ("Objectives.FailAllObjectiveStatus", NativeKind::Request),
    ("Online.SetLeaderboardTime", NativeKind::Request),
    ("Race.AddPlayerToRace", NativeKind::Request),
    ("Race.FinishPlayer", NativeKind::Request),
    ("Race.GetRank", NativeKind::Answer(Answer::Zero)),
    ("Race.PlayerDisconnected", NativeKind::Request),
    ("Race.RegisterPlayerTimer", NativeKind::Request),
    ("Race.ResetRaceStats", NativeKind::Request),
    ("Race.SetPlayerProgress", NativeKind::Request),
    ("Race.StartRaceStats", NativeKind::Request),
    ("Race.StopRaceStats", NativeKind::Request),
    ("Telemetry.SendAttempt", NativeKind::Request),
    ("Time.GetVisualGameTick", NativeKind::Answer(Answer::Zero)),
    ("Trick.IsDoingTrick", NativeKind::Answer(Answer::False)),
    ("Trick.IsSkaterInAir", NativeKind::Answer(Answer::False)),
    ("VisualIndicators.AddFollowIndicator", NativeKind::Request),
    ("VisualIndicators.AddTriggerIndicator", NativeKind::Request),
    ("VisualIndicators.CreateGroup", NativeKind::Create),
    ("VisualIndicators.RemoveByType", NativeKind::Request),
    ("VisualIndicators.RemoveFollowIndicator", NativeKind::Request),
    ("VisualIndicators.RemoveTriggerIndicator", NativeKind::Request),
];

/// What the race queries answer from host state: each competitor's ETA (the tracker's, race.rs) and the count-up
/// heat timers (ChallengeTimer.AddCountupTimer: the race time, one per competitor, run_heat.stateenter@71).
#[derive(Default)]
pub(crate) struct RaceAnswers {
    pub(crate) etas: Vec<(u32, f32)>,
    /// (id, ticks, running).
    countups: Vec<(u32, i64, bool)>,
    next_countup: u32,
}

const COUNTUP_IDS: u32 = 1 << 20;

fn register_race(registry: &mut NativeRegistry, a: &Arc<Mutex<RaceAnswers>>) {
    registry.register("Challenge.GetGameMode", |_: &mut NativeCtx, _: &[Value], _: &mut Heap| Ok(vec![Value::Num(SINGLE_PLAYER)]));
    registry.register("Online.GetNumOnlineSkaters", |_: &mut NativeCtx, _: &[Value], _: &mut Heap| Ok(vec![Value::Num(1.0)]));
    registry.register("Online.GetSkaterName", |_: &mut NativeCtx, args: &[Value], _: &mut Heap| {
        Ok(vec![Value::str(&format!("P{}", args.first().and_then(Value::to_number).unwrap_or(0.0) as i32))])
    });
    registry.register("Random.GetRandomNumber", |_: &mut NativeCtx, _: &[Value], _: &mut Heap| Ok(vec![Value::Num(1.0)]));
    for name in ["Progression.GetTeamName", "Teams.GetName"] {
        registry.register(name, |_: &mut NativeCtx, _: &[Value], _: &mut Heap| Ok(vec![Value::str("")]));
    }
    let l = a.clone();
    registry.register("Race.GetEstimatedTimeToFinish", move |_: &mut NativeCtx, args: &[Value], _: &mut Heap| {
        let id = args.first().and_then(Value::to_number).unwrap_or(-1.0) as i64;
        let eta = l.lock().unwrap().etas.iter().find(|(c, _)| i64::from(*c) == id).map_or(0.0, |(_, e)| *e);
        Ok(vec![Value::Num(eta)])
    });
    let l = a.clone();
    registry.register("ChallengeTimer.AddCountupTimer", move |ctx: &mut NativeCtx, args: &[Value], _: &mut Heap| {
        ctx.request(args);
        let mut a = l.lock().unwrap();
        a.next_countup += 1;
        let id = COUNTUP_IDS + a.next_countup;
        a.countups.push((id, 0, true));
        Ok(vec![Value::Num(id as f32)])
    });
    let l = a.clone();
    registry.register("ChallengeTimer.GetCountupTime", move |_: &mut NativeCtx, args: &[Value], _: &mut Heap| {
        let id = args.first().and_then(Value::to_number).map_or(0, |n| n as u32);
        let t = l.lock().unwrap().countups.iter().find(|c| c.0 == id).map_or(0, |c| c.1);
        Ok(vec![Value::Num(t as f32 / TICKS_PER_SECOND)])
    });
    for (name, remove) in [("ChallengeTimer.PauseTimer", false), ("ChallengeTimer.RemoveCountupTimer", true)] {
        let l = a.clone();
        registry.register(name, move |ctx: &mut NativeCtx, args: &[Value], _: &mut Heap| {
            ctx.request(args);
            let id = args.first().and_then(Value::to_number).map_or(0, |n| n as u32);
            let mut a = l.lock().unwrap();
            if remove {
                a.countups.retain(|c| c.0 != id);
            } else if let Some(c) = a.countups.iter_mut().find(|c| c.0 == id) {
                c.2 = false;
            }
            Ok(Vec::new())
        });
    }
    registry.register("ChallengeTimer.AddHUDCountdownTimer", |ctx: &mut NativeCtx, args: &[Value], _: &mut Heap| {
        let seconds = args.first().and_then(Value::to_number).unwrap_or(0.0);
        Ok(vec![Value::Num(ctx.timers.add_countdown(seconds).0 as f32)])
    });
    registry.register("ChallengeTimer.GetCountdownTime", |ctx: &mut NativeCtx, args: &[Value], _: &mut Heap| {
        let left = args.first().and_then(Value::to_number).and_then(|n| ctx.timers.remaining(TimerId(n as u32))).unwrap_or(0);
        Ok(vec![Value::Num(left as f32 / TICKS_PER_SECOND)])
    });
    for name in ["Debug.RemoveTextPermanent", "Debug.DebugTextPermanent", "Debug.Print"] {
        registry.register(name, |_: &mut NativeCtx, _: &[Value], _: &mut Heap| Ok(Vec::new()));
    }
}

#[derive(Default, Debug)]
pub(crate) struct Translated {
    pub(crate) twins: Vec<Command>,
    pub(crate) extras: Vec<String>,
}

#[derive(Default)]
pub(crate) struct Step {
    pub(crate) out: Translated,
    pub(crate) errors: Vec<VmError>,
    pub(crate) log: Vec<String>,
    pub(crate) presentations: Vec<Value>,
    pub(crate) effects: Vec<f32>,
}

/// What the translation reads from the graph's vars after a step.
#[derive(Default, Clone)]
pub(crate) struct Fold {
    /// The player's leg (Competitor[1].CurrentLeg - 1).
    leg: usize,
    /// The player's HeatTotalTime when above 0, and place (CurrentHeatPosition, finish @174).
    time: Option<f32>,
    place: Option<u32>,
    second_dpo: bool,
    /// RacePassTimerUpdate's timer id (run_heat.timerexpired@389-390 re-arms it).
    pass: Option<f32>,
    outro: bool,
}

impl Fold {
    /// The port's commands from one step's calls (`state`: the graph's state after the step).
    fn translate(&mut self, cmds: &[GraphCommand], state: &str) -> Translated {
        let mut t = Translated::default();
        let mut removed = false;
        for c in cmds {
            let n = nums(&c.args);
            let player = n.first() == Some(&0.0);
            let show = |what: f32| (n.first() == Some(&what)).then(|| crate::challenge_graph_ots::last_bool(&c.args).unwrap_or(false));
            let twin = match c.native.as_str() {
                "AI.RepositionAI" if player => Some(Command::TeleportToStart),
                // setup_heat.timerexpired@50; cleanup_challenge@15 resets for the next challenge (graph only).
                "Race.ResetRaceStats" if state != "complete" => Some(Command::RaceReset),
                "Race.StartRaceStats" => Some(Command::RaceStart),
                "Race.StopRaceStats" => Some(Command::RaceStop),
                "Race.SetPlayerProgress" if player && n.len() >= 3 => Some(Command::RaceSetProgress { leg: n[1] as usize, split: n[2] as usize }),
                "Race.FinishPlayer" if player => n.get(1).map(|&time| Command::RaceFinishPlayer { time }),
                "HUD2.ShowCentralMessage" => match strs(&c.args).first().copied() {
                    Some("ID_RACE_FINISHED") => Some(Command::RaceFinishedMessage),
                    Some("ID_MISSION_CHALLENGE_FAILED") => Some(Command::TimeUpMessage),
                    _ => None,
                },
                "HUD2.StartCountdown" => n.last().map(|x| Command::StartCountdownHud { ticks: *x as i32 }),
                // countdown.stateenter@373-393, its only call (without Include321 the step ends in run_heat).
                "HUD2.ShowTeamCentralMessage" => Some(Command::TeamBanner),
                "HUD2.StartTimer" => n.last().map(|x| Command::StartTimerHud { ticks: *x as i32 }),
                "ChallengeMusic.PlayMusic" => n.last().map(|m| Command::MusicTrigger(*m as u8)),
                "HUD2.DPOUseSecondDPO" => {
                    self.second_dpo = true;
                    None
                }
                "HUD2.DPOSetParams" => match n[..] {
                    [0.0, t] => Some(Command::DpoKilledItTime(t)),
                    [_, of, 1.0] => Some(Command::DpoPosition { of: of as u32, second: self.second_dpo }),
                    _ => None,
                },
                "HUD2.Show" => match (show(HUD_LEADERBOARD), show(HUD_DPO), show(HUD_OWNED_IT), show(HUD_KILLED_IT)) {
                    (Some(on), ..) => Some(Command::Leaderboard(on)),
                    (_, Some(false), ..) => Some(Command::DpoHide),
                    (_, _, Some(on), _) => Some(Command::Banner(Banner::OwnedIt, on)),
                    (_, _, _, Some(on)) => Some(Command::Banner(Banner::KilledIt, on)),
                    _ => None,
                },
                // countdown.stateenter@326 / run_heat.triggerentercollision@1088-1114: one leg finish icon per leg.
                "Map.AddRaceCheckPoint" | "Map.AddRaceFinish" => Some(Command::ShowGates { leg: self.leg }),
                "VisualIndicators.RemoveByType" if state == "cleanup_heat" && !removed => {
                    removed = true;
                    Some(Command::RemoveGates)
                }
                "Effects.StartKilledItEffect" => Some(Command::KilledItEffect(true)),
                "Effects.StopKilledItEffect" => Some(Command::KilledItEffect(false)),
                "HUD2.ShowChallengeFailedMessage" => Some(Command::Banner(Banner::Failed, true)),
                "ChallengeStatus.SetHighScore" => n.last().map(|t| Command::SetBestTime(*t)),
                "Pause.DisablePauseMenuAndBackpack" => Some(Command::PauseMenu(true)),
                "Pause.EnablePauseMenuAndBackpack" => Some(Command::PauseMenu(false)),
                // outro_nis.stateenter@48: a single player first place plays the heat's NISOutroDefinition; the host
                // plays its outro on the results and answers its end (nischallengenotify).
                "NIS.EnterNISUsingDefinition" if state == "outro_nis" => {
                    self.outro = true;
                    Some(Command::Results { time: self.time, place: self.place })
                }
                "FrontEnd.OpenContinueRetryDialog" => Some(Command::Results { time: self.time, place: self.place }),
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
                None => t.extras.push(format!("{}({})", c.native, show_args(&c.args))),
            }
        }
        t
    }
}

fn show_args(args: &[crate::challenge_graph_host::Arg]) -> String {
    show(args)
}

/// One race run on the graph VM.
pub(crate) struct GraphRace {
    graph: Arc<Graph>,
    pub(crate) runner: Runner,
    pub(crate) host: GraphHost<'static>,
    pub(crate) answers: Arc<Mutex<Answers>>,
    pub(crate) race: Arc<Mutex<RaceAnswers>>,
    fold: Fold,
    seen: String,
}

impl GraphRace {
    pub(crate) fn new(graph: Arc<Graph>, mut natives: NativeRegistry, mut runner: Runner, reader: Option<TableReader<'static>>, best: f32)
        -> Result<GraphRace, VmError> {
        let answers = Arc::new(Mutex::new(Answers::default()));
        answers.lock().unwrap().personal_best = best;
        let race = Arc::new(Mutex::new(RaceAnswers::default()));
        register(&mut natives, &answers);
        register_table(&mut natives, &answers, crate::challenge_graph_contests::NATIVES);
        register_table(&mut natives, &answers, NATIVES);
        register_race(&mut natives, &race);
        let mut host = GraphHost::new(natives, reader);
        host.state.local_player_id = 0.0;
        host.state.asset_load_complete = true;
        host.install(&mut runner.heap)?;
        Ok(GraphRace { graph, runner, host, answers, race, fold: Fold::default(), seen: String::new() })
    }

    pub(crate) fn for_challenge(id: &str, data: &crate::challenge_graph_runtime::Loaded, best: f32) -> Result<GraphRace, String> {
        let provider = data.table.provider(id).ok_or_else(|| format!("{id}: not in the challenge table"))?;
        if data.table.state_graph(provider) != Some(data.graph_key) {
            return Err(format!("{id}: its StateGraph is not the loaded graph"));
        }
        let runner = Runner::with_provider(provider).map_err(|e| format!("{id}: {e}"))?;
        let reader = TableReader::shared(data.table.clone());
        GraphRace::new(data.graph.clone(), data.natives.clone(), runner, Some(reader), best).map_err(|e| format!("{id}: {e}"))
    }

    pub(crate) fn state(&self) -> &str {
        self.runner.current.as_deref().unwrap_or("")
    }

    pub(crate) fn var(&self, name: &str) -> Value {
        let Value::Table(vars) = self.runner.vars.clone() else { return Value::Nil };
        self.runner.heap.get_field(vars, name).unwrap_or_default()
    }

    pub(crate) fn num(&self, name: &str) -> Option<f32> {
        self.var(name).to_number()
    }

    fn lookup(&mut self, v: Value, key: Value) -> Option<Value> {
        use skate_core::challenges::graph_vm::interp::Host;
        let out = match v {
            Value::Table(t) => self.runner.heap.get(t, &key).ok()?,
            Value::Userdata(u) => self.host.index(u, &key, &mut self.runner.heap).ok()?,
            _ => return None,
        };
        (!matches!(out, Value::Nil)).then_some(out)
    }

    pub(crate) fn competitors(&self) -> usize {
        self.num("NumCompetitors").map_or(0, |n| n.max(0.0) as usize)
    }

    /// `Competitor[c + 1].field` (competitor id c).
    pub(crate) fn competitor(&self, c: u32, field: &str) -> Value {
        let Value::Table(list) = self.var("Competitor") else { return Value::Nil };
        match self.runner.heap.get(list, &Value::Num(c as f32 + 1.0)) {
            Ok(Value::Table(t)) => self.runner.heap.get_field(t, field).unwrap_or_default(),
            _ => Value::Nil,
        }
    }

    /// CurrentHeatData.Legs[leg + 1].SplitTimeTriggers[split + 1].
    pub(crate) fn split_volume(&mut self, leg: usize, split: usize) -> Option<Value> {
        let heat = self.var("CurrentHeatData");
        let legs = self.lookup(heat, Value::str("Legs"))?;
        let leg = self.lookup(legs, Value::Num(leg as f32 + 1.0))?;
        let splits = self.lookup(leg, Value::str("SplitTimeTriggers"))?;
        self.lookup(splits, Value::Num(split as f32 + 1.0))
    }

    /// CurrentHeatData.Include321 (countdown.stateenter@396).
    pub(crate) fn include_321(&mut self) -> Option<bool> {
        let heat = self.var("CurrentHeatData");
        match self.lookup(heat, Value::str("Include321")) {
            Some(Value::Bool(b)) => Some(b),
            _ => None,
        }
    }

    pub(crate) fn split_count(&mut self, leg: usize) -> usize {
        let heat = self.var("CurrentHeatData");
        let count = self.lookup(heat, Value::str("Legs")).and_then(|l| self.lookup(l, Value::Num(leg as f32 + 1.0)))
            .and_then(|l| self.lookup(l, Value::str("SplitTimeTriggers"))).and_then(|s| self.lookup(s, Value::str("Count")));
        count.and_then(|c| c.to_number()).map_or(0, |c| c.max(0.0) as usize)
    }

    pub(crate) fn post(&mut self, message: &str, fields: &[(&str, Value)], errors: &mut Vec<VmError>) {
        let id = self.graph.states.iter().flat_map(|s| &s.handlers).find(|h| h.name == message).map(|h| h.message_id);
        if let Some(id) = id {
            errors.extend(self.runner.post(&self.graph, &mut self.host, id, fields));
        }
    }

    fn finish(&mut self, errors: Vec<VmError>) -> Step {
        let state = self.state().to_string();
        let raw = self.host.drain();
        let presentations = raw.iter().filter(|c| c.native == "ChallengePresentation.StartPresentation")
            .map(|c| nums(&c.args).first().map_or(Value::Nil, |n| Value::Num(*n))).collect();
        let effects = raw.iter().filter(|c| c.native == "Effects.StartEffect").filter_map(|c| nums(&c.args).first().copied()).collect();
        self.fold.leg = self.competitor(0, "CurrentLeg").to_number().map_or(0, |l| (l - 1.0).max(0.0) as usize);
        self.fold.time = self.competitor(0, "HeatTotalTime").to_number().filter(|t| *t > 0.0);
        self.fold.place = self.competitor(0, "CurrentHeatPosition").to_number().filter(|p| *p > 0.0).map(|p| p as u32);
        if state == "setup_heat" || state == "countdown" {
            self.fold.second_dpo = false;
        }
        let mut out = self.fold.translate(&raw, &state);
        let pass = self.num("RacePassTimerUpdate");
        if state == "run_heat" && pass.is_some() && self.fold.pass.is_some() && pass != self.fold.pass {
            out.twins.push(Command::RacePassTimerUpdate);
        }
        self.fold.pass = if state == "run_heat" { pass } else { None };
        Step { out, errors, log: self.host.drain_log(), presentations, effects }
    }

    pub(crate) fn start(&mut self) -> Step {
        let mut errors = self.runner.start(&self.graph, &mut self.host, INITIAL);
        self.post("hudloaded", &[("GroupHash", Value::Num(GROUP_HASH))], &mut errors);
        self.finish(errors)
    }

    pub(crate) fn tick(&mut self) -> Step {
        for c in self.race.lock().unwrap().countups.iter_mut().filter(|c| c.2) {
            c.1 += 1;
        }
        let mut errors = Vec::new();
        for id in self.host.tick() {
            self.post("timerexpired", &[("TimerID", Value::Num(id.0 as f32))], &mut errors);
        }
        self.finish(errors)
    }

    pub(crate) fn message(&mut self, message: &str, fields: &[(&str, Value)]) -> Step {
        let mut errors = Vec::new();
        self.post(message, fields, &mut errors);
        self.finish(errors)
    }

    fn waits(&mut self, s: &Step, queue: &mut Vec<(&'static str, Vec<(&'static str, Value)>)>) {
        for p in &s.presentations {
            queue.push(("presentationeventgroupfinished", vec![("ChallengePresentationGroup", p.clone())]));
        }
        for e in &s.effects {
            queue.push(("effectfinished", vec![("Effect", Value::Num(*e))]));
        }
        if self.seen == self.state() {
            return;
        }
        self.seen = self.state().to_string();
        let key = self.var("kActivityID");
        let n = self.competitors();
        match self.state() {
            "wait_for_assetload" => {
                queue.push(("challengeassetloadcomplete", vec![("ActivityKey", key)]));
                for id in 0..n {
                    queue.push(("skatercreated", vec![("PlayerID", Value::Num(id as f32))]));
                }
            }
            "dynamic_character_nis" => queue.push(("nischallengenotify", Vec::new())),
            _ => {}
        }
    }

    /// setup_heat's teleports (every competitor, setup_heat.timerexpired@24) and its heat NIS are answered at once.
    fn heat_waits(&mut self, s: &Step, queue: &mut Vec<(&'static str, Vec<(&'static str, Value)>)>) {
        if self.state() != "setup_heat" {
            return;
        }
        let teleports = s.out.extras.iter().filter(|x| x.starts_with("AI.RepositionAI")).count()
            + s.out.twins.iter().filter(|c| **c == Command::TeleportToStart).count();
        for id in 0..teleports.min(self.competitors()) {
            queue.push(("skaterteleportcomplete", vec![("PlayerID", Value::Num(id as f32))]));
        }
        if s.out.extras.iter().any(|x| x.starts_with("NIS.EnterNISUsingDefinition")) {
            queue.push(("nischallengenotify", Vec::new()));
        }
    }

    /// Runs the graph on to a state the port has a step for (countdown, run_heat, killed_it, cleanup_heat,
    /// outro_nis, complete), answering every wait and running the timers of the states between at once: the port
    /// goes from start() straight to the countdown (the host's course hold waits in front of it).
    fn settle(&mut self, mut step: Step) -> Step {
        let mut queue = Vec::new();
        self.waits(&step, &mut queue);
        self.heat_waits(&step, &mut queue);
        for _ in 0..60 * 60 {
            if !step.errors.is_empty() {
                break;
            }
            let next = if !queue.is_empty() {
                let (m, f) = queue.remove(0);
                self.message(m, &f)
            } else if LIVE.contains(&self.state()) {
                break;
            } else {
                self.tick()
            };
            self.waits(&next, &mut queue);
            self.heat_waits(&next, &mut queue);
            step.out.twins.extend(next.out.twins);
            step.out.extras.extend(next.out.extras);
            step.errors.extend(next.errors);
            step.log.extend(next.log);
        }
        step
    }

    pub(crate) fn run_start(&mut self) -> Step {
        let s = self.start();
        self.settle(s)
    }

    pub(crate) fn run_tick(&mut self) -> Step {
        let s = self.tick();
        self.settle(s)
    }

    /// The player's split: the graph's own trigger of the player's leg at the port's index.
    fn player_trigger(&mut self, volume: u64, splits: &[Vec<u64>]) -> Step {
        let leg = self.fold.leg;
        let Some(i) = splits.get(leg).and_then(|s| s.iter().rposition(|&v| v == volume)) else { return Step::default() };
        match self.split_volume(leg, i) {
            Some(v) => self.message("triggerentercollision", &[("PlayerID", Value::Num(0.0)), ("VolumeID", v)]),
            None => Step::default(),
        }
    }

    /// An opponent's finish: its remaining splits in order (run_heat.triggerentercollision@56-120, the last split
    /// of its last leg @134-375), until the graph sets it inactive.
    fn opponent_finished(&mut self, c: u32) -> Step {
        let mut step = Step::default();
        for _ in 0..256 {
            if !self.competitor(c, "CompetitorActive").truthy() || self.state() != "run_heat" {
                break;
            }
            let leg = self.competitor(c, "CurrentLeg").to_number().map_or(0, |l| (l - 1.0).max(0.0) as usize);
            let next = self.competitor(c, "LastLapGateIndex").to_number().map_or(0, |i| i.max(0.0) as usize);
            let count = self.split_count(leg);
            let Some(v) = (next < count).then(|| self.split_volume(leg, next)).flatten() else { break };
            let s = self.message("triggerentercollision", &[("PlayerID", Value::Num(c as f32)), ("VolumeID", v)]);
            step.out.twins.extend(s.out.twins);
            step.out.extras.extend(s.out.extras);
            step.errors.extend(s.errors);
            step.log.extend(s.log);
            if !step.errors.is_empty() {
                break;
            }
        }
        step
    }

    pub(crate) fn handle(&mut self, event: Event, splits: &[Vec<u64>]) -> Step {
        let s = match event {
            Event::TriggerEnter { volume } => self.player_trigger(volume, splits),
            Event::OpponentFinished { competitor } => self.opponent_finished(competitor),
            Event::Continue if self.state() == "outro_nis" && self.fold.outro => {
                self.fold.outro = false;
                self.message("nischallengenotify", &[])
            }
            Event::Continue => self.message("hudcontinue", &[]),
            Event::Retry => self.message("hudretry", &[]),
            Event::RestartChallenge => self.message("restartchallenge", &[]),
            Event::Abandon => self.message("abandonchallenge", &[]),
        };
        self.settle(s)
    }

    pub(crate) fn set_etas(&self, etas: Vec<(u32, f32)>) {
        self.race.lock().unwrap().etas = etas;
    }
}

const LIVE: &[&str] = &["countdown", "run_heat", "killed_it", "cleanup_heat", "outro_nis", "complete"];

/// Why a race stays on the hand port with Graph Challenges on.
pub(crate) fn port_only(r: &crate::race_host::Race) -> Option<&'static str> {
    if r.race_type != 0 {
        Some("race type other than a normal race (FollowMe / TrickForTime paths are not translated)")
    } else if r.heats.iter().any(|h| h.gate_clock.is_some()) {
        Some("a gate clock (the first Skate's rule)")
    } else if r.heats.len() != 1 {
        Some("more than one heat (the port runs the first heat only)")
    } else {
        None
    }
}

/// What race_host.rs drives: the hand port, plus the graph while the opt-in is on.
pub(crate) struct RaceDriver {
    pub(crate) port: RaceRun,
    graph: Option<Box<GraphRace>>,
    id: String,
    diverged: bool,
}

impl std::ops::Deref for RaceDriver {
    type Target = RaceRun;
    fn deref(&self) -> &RaceRun {
        &self.port
    }
}

impl RaceDriver {
    pub(crate) fn port(id: &str, port: RaceRun) -> RaceDriver {
        RaceDriver { port, graph: None, id: id.to_string(), diverged: false }
    }

    pub(crate) fn with_graph(id: &str, port: RaceRun, graph: GraphRace) -> RaceDriver {
        RaceDriver { port, graph: Some(Box::new(graph)), id: id.to_string(), diverged: false }
    }

    /// The end dialog is up over the outro: the choice reaches the script as hudcontinue / hudretry.
    pub(crate) fn outro_dialog(&mut self) {
        if let Some(g) = self.graph.as_deref_mut() {
            g.fold.outro = false;
        }
    }

    pub(crate) fn on_graph(&self) -> bool {
        self.graph.is_some()
    }

    pub(crate) fn set_etas(&self, etas: impl FnOnce() -> Vec<(u32, f32)>) {
        if let Some(g) = self.graph.as_ref() {
            g.set_etas(etas());
        }
    }

    pub(crate) fn start(&mut self) -> Vec<Command> {
        let port = self.port.start();
        self.pick(port, GraphRace::run_start, "start")
    }

    pub(crate) fn handle(&mut self, event: Event) -> Vec<Command> {
        let port = self.port.handle(event);
        let splits = self.port.params().splits.clone();
        self.pick(port, |g| g.handle(event, &splits), "event")
    }

    pub(crate) fn tick(&mut self) -> Vec<Command> {
        let port = self.port.tick();
        self.pick(port, GraphRace::run_tick, "tick")
    }

    fn pick(&mut self, port: Vec<Command>, step: impl FnOnce(&mut GraphRace) -> Step, what: &str) -> Vec<Command> {
        let Some(g) = self.graph.as_mut() else { return port };
        let s = step(g);
        if let Some(e) = s.errors.first() {
            bevy::log::warn!("SKATE_GRAPH_RACE {} stopped, back to the hand port: state {} {what}: {e} ({})", self.id, g.state(), s.log.join("; "));
            self.graph = None;
            return port;
        }
        if s.out.twins != port && !self.diverged {
            self.diverged = true;
            bevy::log::info!("SKATE_GRAPH_RACE {} {what} differs from the hand port (logged once): graph [{}] {:?}, port [{:?}] {:?}",
                self.id, g.state(), s.out.twins, self.port.state(), port);
        }
        s.out.twins
    }
}
