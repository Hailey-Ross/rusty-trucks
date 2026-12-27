//! Own the lot activities on retail's own leaf graphs of `freeskate_ol` (opt-in Graph Challenges; doc 42 "Own the lot
//! activities on the retail graph"). The pattern of challenge_graph_tutorials.rs: own the spot's natives table plus the
//! activity natives, the recorded calls translated to the hand port's `activity_run::Command`s so activity_host.rs
//! carries them out the same way either way.
use std::sync::{Arc, Mutex};

use skate_core::challenges::activity_run::{
    ActivityRun, Command, DpoFormat, DpoIcon, Event, HudComponent, Params, SequenceValues, TrickFilter, Variant,
};
use skate_core::challenges::graph_vm::runner::{Graph, Runner, INITIAL};
use skate_core::challenges::graph_vm::value::{Heap, UserdataKind, Value};
use skate_core::challenges::graph_vm::VmError;
use skate_core::challenges::timers::{TimerId, TICKS_PER_SECOND};
use skate_core::challenges::Completion;

use crate::challenge_graph_host::{GraphCommand, GraphHost, NativeCtx, NativeRegistry};
use crate::challenge_graph_ots::{last_bool, nums, register, register_table, show, strs, Answer, Answers, Kind, GROUP_HASH};
use crate::challenge_table::TableReader;

pub(crate) const GAP_TAG: &str = "freeskate_ol_gap_tag";
pub(crate) const ACCUMULATION: &str = "freeskate_ol_accumulation";
pub(crate) const TRICK_LIST: &str = "freeskate_ol_trick_list";
pub(crate) const SIMULTANEOUS_TRICK: &str = "freeskate_ol_simultaneous_trick";

/// The leaf graph a variant runs on.
pub(crate) fn graph_for(variant: Variant) -> Option<&'static str> {
    Some(match variant {
        Variant::GapTag => GAP_TAG,
        Variant::Accumulation => ACCUMULATION,
        Variant::TrickList => TRICK_LIST,
        Variant::SimultaneousTrick => SIMULTANEOUS_TRICK,
    })
}

/// setup_common builds SkaterData[i].ID = i - 1 and LocalPlayerIndex = LocalPlayerID + 1: the single player is 0.
pub(crate) const PLAYER: f32 = 0.0;

const NATIVES: &[(&str, Kind)] = &[
    ("AI.EnterAiBasedChallenge", Kind::Request),
    ("AI.PinAI", Kind::Request),
    ("AI.UnpinAI", Kind::Request),
    ("ChallengeManager.DisableAllTrickTypes", Kind::Request),
    ("ChallengeManager.EnableTrickType", Kind::Request),
    ("ChallengePresentation.AddSignupPresentationEventsToGroup", Kind::Request),
    ("ChallengeSpeech.PlayNPCSpeechUsingOverrideAttribute", Kind::Request),
    ("Effects.ResetEffect", Kind::Request),
    ("FrontEnd.OpenContinueRetryDialog", Kind::Request),
    ("FrontEnd.SetEndChallengeOption", Kind::Request),
    ("FrontEnd.Results_SetNumPlayers", Kind::Request),
    ("FrontEnd.Results_SetPlayerData", Kind::Request),
    ("FrontEnd.Results_SetPlayerTime", Kind::Request),
    ("FrontEnd.Results_SetSubHeaderDetailText", Kind::Request),
    ("HUD2.DPOSetHighlight", Kind::Request),
    ("HUD2.DPOSetIcon", Kind::Request),
    ("HUD2.DPOSetStatus", Kind::Request),
    ("HUD2.DPOSetTeamColour", Kind::Request),
    ("HUD2.ShowTeamCentralMessage", Kind::Request),
    ("HUD2.StartCountdown", Kind::StartTimerHud),
    ("Objectives.ForceObjectiveComplete", Kind::Request),
    ("Objectives.MakeObjectives", Kind::MakeObjectives),
    ("Online.GetSkaterName", Kind::Answer(Answer::GamerTag)),
    ("Online.GetTeam", Kind::Answer(Answer::Zero)),
    ("Online.IsOnline", Kind::Answer(Answer::False)),
    ("Online.IsPlayerDisconnected", Kind::Answer(Answer::False)),
    ("Online.IsTeamChallenge", Kind::Answer(Answer::False)),
    ("Online.LeaveGame", Kind::Request),
    ("Online.OnlineChallengeComplete", Kind::Request),
    ("Online.SetLeaderboardTime", Kind::Request),
    ("Progression.UnlockFromPresentation", Kind::Request),
    ("SessionMarker.SetSessionMarker", Kind::Request),
    ("Teams.GetName", Kind::Answer(Answer::Nil)),
];

/// What the activity queries answer: the parent lot's row and passes, the lot intro, the scoring count, highlights.
#[derive(Default)]
pub(crate) struct LotAnswers {
    pub(crate) parent: Option<u64>,
    pub(crate) passed: Vec<String>,
    pub(crate) lot_intro: bool,
    pub(crate) completed: f32,
    pub(crate) highlights: u32,
    /// The index AddHighlightUsingDefinition hands back next (the graph keeps it for RemoveHighlight).
    pub(crate) next_highlight: u32,
    /// Trick.GetCompleted*: the posted sequence's values.
    pub(crate) sequence: SequenceValues,
}

/// Challenge.GameMode.SinglePlayer (enums.json).
const SINGLE_PLAYER: f32 = 1.0;

fn register_activity(registry: &mut NativeRegistry, lot: &Arc<Mutex<LotAnswers>>) {
    let answer = |r: &mut NativeRegistry, name: &str, f: fn(&LotAnswers, &[Value]) -> Value| {
        let l = lot.clone();
        r.register(name, move |_: &mut NativeCtx, args: &[Value], _: &mut Heap| Ok(vec![f(&l.lock().unwrap(), args)]));
    };
    answer(registry, "Challenge.GetGameMode", |_, _| Value::Num(SINGLE_PLAYER));
    answer(registry, "ChallengeManager.GetSkaterCount", |_, _| Value::Num(1.0));
    answer(registry, "Entity.DoesSkaterExist", |_, _| Value::Bool(true));
    answer(registry, "ChallengePresentation.ActivityHasSignupPresentationEvents", |l, _| Value::Bool(l.lot_intro));
    answer(registry, "ChallengeStatus.IsChallengePassed", |l, args| {
        let name = args.first().and_then(Value::to_str);
        Value::Bool(name.is_some_and(|n| l.passed.iter().any(|p| **p == *n)))
    });
    answer(registry, "Objectives.GetNumCompletedObjectivesForScoring", |l, _| Value::Num(l.completed));
    answer(registry, "HighlightReel.GetNumberOfHighlights", |l, _| Value::Num(l.highlights as f32));
    let l = lot.clone();
    registry.register("OTL.GetOTLChallengeParent", move |_: &mut NativeCtx, _: &[Value], heap: &mut Heap| {
        Ok(vec![l.lock().unwrap().parent.map_or(Value::Nil, |p| heap.new_userdata(UserdataKind::DataProvider, p))])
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
        let l = lot.clone();
        registry.register(name, move |ctx: &mut NativeCtx, args: &[Value], _: &mut Heap| {
            ctx.request(args);
            let mut l = l.lock().unwrap();
            l.highlights = if delta == 0 { 0 } else { l.highlights.saturating_add_signed(delta) };
            if delta != 1 {
                return Ok(Vec::new());
            }
            l.next_highlight += 1;
            Ok(vec![Value::Num((l.next_highlight - 1) as f32)])
        });
    }
    let values: [(&str, fn(&SequenceValues) -> f32); 6] = [
        ("Trick.GetCompletedSequenceScore", |s| s.score),
        ("Trick.GetCompletedSequenceGrindDistance", |s| s.grind_distance),
        ("Trick.GetCompletedAirTime", |s| s.air_time),
        ("Trick.GetCompletedAirHorizontalDistance", |s| s.air_horizontal_distance),
        ("Trick.GetCompletedAirHeight", |s| s.air_height),
        ("Trick.GetHOMScore", |s| s.hom_score),
    ];
    for (name, f) in values {
        let l = lot.clone();
        registry.register(name, move |_: &mut NativeCtx, _: &[Value], _: &mut Heap| Ok(vec![Value::Num(f(&l.lock().unwrap().sequence))]));
    }
    // Recorded so sequencebegin's HighlightStart read shows up as the port's MarkHighlightStart.
    registry.register("ChallengeReplay.GetLastFrameNumberWritten", |ctx: &mut NativeCtx, args: &[Value], _: &mut Heap| {
        ctx.request(args);
        Ok(vec![Value::Num(0.0)])
    });
}

/// One step's commands: the port's twins, and the graph-only calls (as text).
#[derive(Default)]
pub(crate) struct Translated {
    pub(crate) twins: Vec<Command>,
    pub(crate) extras: Vec<String>,
}

/// Calls that fold into one port command: the results row, the end dialog's title and options.
#[derive(Default)]
pub(crate) struct Fold {
    score: f32,
    time: f32,
    title: String,
    options: Vec<i32>,
    dpo_format: Option<DpoFormat>,
    dpo: bool,
    tricks: Option<Vec<i32>>,
    /// The step handles objectivecomplete (its highlight replaces the kept one) / sequencebegin.
    replace: bool,
    sequence_begin: bool,
}

fn dpo_format(n: i32) -> Option<DpoFormat> {
    // HUD2.eDPOFormat (enums.json)
    Some(match n {
        0 => DpoFormat::Ints,
        1 => DpoFormat::Points,
        2 => DpoFormat::Time,
        3 => DpoFormat::Distance,
        _ => return None,
    })
}

fn dpo_icon(n: i32) -> Option<DpoIcon> {
    // HUD2.eDPOIcon (enums.json)
    match n {
        4 => Some(DpoIcon::Accumulation),
        6 => Some(DpoIcon::List),
        _ => None,
    }
}

/// Trick.eTrickType (enums.json) sets setup_challenge enables after DisableAllTrickTypes.
fn trick_filter(enabled: &[i32]) -> Option<TrickFilter> {
    let mut e = enabled.to_vec();
    e.sort_unstable();
    match e.as_slice() {
        [1, 2, 3, 4] => Some(TrickFilter::AirOnly),
        [5] => Some(TrickFilter::GrindOnly),
        _ => None,
    }
}

/// eSk8BEEndMissionOptions (enums.json).
const MORE_ACTIVITIES: i32 = 18;
const CHANGE_DIFFICULTY: i32 = 19;

fn hud(component: i32) -> Option<HudComponent> {
    // HUD2.eHUDComponent (enums.json)
    Some(match component {
        0 => HudComponent::Timer,
        4 => HudComponent::Countdown,
        5 => HudComponent::Objective,
        8 => HudComponent::TrickDisplay,
        15 => HudComponent::Dpo,
        24 => HudComponent::OwnedIt,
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

/// `result` = V.ChallengeCompleteResult after the step (the results row carries it in a table).
pub(crate) fn translate(cmds: &[GraphCommand], fold: &mut Fold, result: Option<Completion>) -> Translated {
    let mut t = Translated::default();
    for c in cmds {
        let n = nums(&c.args);
        let s = strs(&c.args);
        let twin = match c.native.as_str() {
            "AI.EnterAiBasedChallenge" => Some(Command::EnterAiChallenge),
            "HOM.EnableHOMVisuals" if last_bool(&c.args) == Some(false) => Some(Command::DisableHomVisuals),
            "HUD2.CreateGroup" => Some(Command::CreateHud),
            "HUD2.Show" => n.first().and_then(|x| hud(*x as i32)).zip(last_bool(&c.args)).map(|(h, on)| Command::ShowHud(h, on)),
            "AI.RepositionAI" => Some(Command::RepositionToLocation),
            "SessionMarker.SetSessionMarker" => Some(Command::SetSessionMarker),
            "Objectives.ResetObjectives" => Some(Command::ResetObjectives),
            "Objectives.SetEvaluationStatus" => last_bool(&c.args).map(Command::Evaluation),
            "HUD2.SetupObjectiveHUDData" => Some(Command::SetupObjectiveHud),
            "AI.PinAI" => Some(Command::PinPlayer(true)),
            "AI.UnpinAI" => Some(Command::PinPlayer(false)),
            "Challenge.CloseLoadingScreen" => Some(Command::CloseLoadingScreen),
            "HUD2.StartCountdown" => n.last().map(|x| Command::StartCountdownHud { ticks: *x as i32 }),
            "HUD2.StartTimer" => n.last().map(|x| Command::StartTimerHud { ticks: *x as i32 }),
            "HUD2.ShowCentralMessage" if s.first() == Some(&"ID_CHALLENGE_OTL_ACTIVITY_PROGRESS") => {
                let k = |i: usize| s.get(i).and_then(|x| x.parse::<u32>().ok());
                k(1).zip(k(2)).map(|(completed, count)| Command::LotProgress { completed, count })
            }
            // run_challenge.triggerexitcollision: C.CentralMessageHALIDReturnToChallengeArea.
            "HUD2.ShowCentralMessage" if n.is_empty() && s.len() == 1 && !s[0].starts_with("ID_CHALLENGE_FREESKATEACTIVITY") => {
                Some(Command::ReturnToChallengeArea)
            }
            // Effects.eChallengeEffect.OOB = 0
            "Effects.StartEffect" if n.first() == Some(&0.0) => Some(Command::OutOfBoundsEffect(true)),
            "Effects.ResetEffect" if n.first() == Some(&0.0) => Some(Command::OutOfBoundsEffect(false)),
            "ChallengeManager.DisableAllTrickTypes" => {
                fold.tricks = Some(Vec::new());
                continue;
            }
            "ChallengeManager.EnableTrickType" => {
                let Some(tricks) = fold.tricks.as_mut() else { continue };
                tricks.extend(n.first().map(|x| *x as i32));
                let Some(filter) = trick_filter(tricks) else { continue };
                fold.tricks = None;
                Some(Command::TrickFilter(filter))
            }
            "HUD2.DPOSetFormatType" => {
                fold.dpo_format = n.first().and_then(|x| dpo_format(*x as i32));
                continue;
            }
            "HUD2.DPOSetIcon" => {
                let setup = fold.dpo_format.zip(n.first().and_then(|x| dpo_icon(*x as i32)));
                fold.dpo |= setup.is_some();
                setup.map(|(format, icon)| Command::DpoSetup { format, icon })
            }
            "HUD2.DPOSetParams" if fold.dpo && n.len() == 2 => Some(Command::DpoParams { value: n[0], target: n[1] }),
            "HUD2.DPOSetStatus" if fold.dpo && n.len() == 1 && n[0] == 1.0 => Some(Command::DpoClose),
            "Objectives.MakeObjectives" if s.contains(&"ObjectivesSolo") => Some(Command::RemakeObjectivesSolo),
            "ChallengeReplay.GetLastFrameNumberWritten" if fold.sequence_begin => Some(Command::MarkHighlightStart),
            "ChallengeReplay.GetLastFrameNumberWritten" | "HighlightReel.RemoveHighlight" => continue,
            "HighlightReel.AddHighlightUsingDefinition" if fold.replace => Some(Command::ReplaceHighlight),
            "HighlightReel.AddHighlightUsingDefinition" => Some(Command::HighlightFromDefinition),
            "HighlightReel.PlayHighlightReel" => Some(Command::PlayHighlightReel),
            "HighlightReel.RemoveAllHighlights" => Some(Command::RemoveAllHighlights),
            "FrontEnd.Results_SetPlayerData" => {
                fold.score = n.get(2).copied().unwrap_or(0.0);
                continue;
            }
            "FrontEnd.Results_SetPlayerTime" => {
                fold.time = n.get(1).copied().unwrap_or(-1.0);
                continue;
            }
            "Online.OnlineChallengeComplete" => {
                result.map(|result| Command::Results { result, time: fold.time, score: fold.score })
            }
            "ChallengeStatus.SetHighScore" => n.first().map(|x| Command::SetHighScore(*x)),
            "Progression.LockForPresentation" => Some(Command::PresentationLock(true)),
            "Progression.UnlockFromPresentation" => Some(Command::PresentationLock(false)),
            "FrontEnd.Results_SetMainTitle" => {
                fold.title = s.first().map(|x| x.to_string()).unwrap_or_default();
                fold.options.clear();
                None
            }
            "FrontEnd.SetEndChallengeOption" => {
                fold.options.extend(n.get(1).map(|x| *x as i32));
                None
            }
            "FrontEnd.OpenContinueRetryDialog" => Some(Command::OpenEndDialog {
                passed: fold.title == "ID_MISSION_CHALLENGE_COMPLETE",
                more_activities: fold.options.contains(&MORE_ACTIVITIES),
                change_difficulty: fold.options.contains(&CHANGE_DIFFICULTY),
            }),
            "ChallengeSpeech.PlayNPCSpeechUsingOverrideAttribute" => Some(Command::QuitSpeech),
            "ChallengePresentation.StartPresentation" => Some(Command::LotIntroPresentation),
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

/// What a run starts from besides r0: the profile's best time, the parent lot and its passes, the lot intro.
#[derive(Clone, Debug, Default)]
pub(crate) struct Start {
    pub(crate) personal_best: f32,
    pub(crate) parent: Option<u64>,
    pub(crate) passed: Vec<String>,
    pub(crate) lot_intro: bool,
}

/// One activity run on the graph VM.
pub(crate) struct GraphActivity {
    graph: Arc<Graph>,
    pub(crate) runner: Runner,
    pub(crate) host: GraphHost<'static>,
    pub(crate) answers: Arc<Mutex<Answers>>,
    pub(crate) lot: Arc<Mutex<LotAnswers>>,
    fold: Fold,
}

impl GraphActivity {
    /// A run over a prepared runner (r0 already set): own the spot's natives and the activity natives go over `natives`.
    pub(crate) fn new(
        graph: Arc<Graph>,
        mut natives: NativeRegistry,
        mut runner: Runner,
        reader: Option<TableReader<'static>>,
        start: Start,
    ) -> Result<GraphActivity, VmError> {
        let answers = Arc::new(Mutex::new(Answers { personal_best: start.personal_best, ..Default::default() }));
        let lot = Arc::new(Mutex::new(LotAnswers {
            parent: start.parent,
            passed: start.passed,
            lot_intro: start.lot_intro,
            ..Default::default()
        }));
        register(&mut natives, &answers);
        register_table(&mut natives, &answers, NATIVES);
        register_activity(&mut natives, &lot);
        let mut host = GraphHost::new(natives, reader);
        host.state.local_player_id = PLAYER;
        host.state.asset_load_complete = true;
        host.install(&mut runner.heap)?;
        Ok(GraphActivity { graph, runner, host, answers, lot, fold: Fold::default() })
    }

    /// A run with r0 = the activity's provider row, the parent lot's provider row from `lot`.
    pub(crate) fn for_challenge(
        id: &str,
        lot: Option<&str>,
        data: &crate::challenge_graph_runtime::Loaded,
        mut start: Start,
    ) -> Result<GraphActivity, String> {
        let provider = data.table.provider(id).ok_or_else(|| format!("{id}: not in the challenge table"))?;
        if data.table.state_graph(provider) != Some(data.graph_key) {
            return Err(format!("{id}: its StateGraph is not the loaded graph"));
        }
        start.parent = lot.and_then(|l| data.table.provider(l));
        if start.parent.is_none() {
            return Err(format!("{id}: no parent lot in the challenge table"));
        }
        let runner = Runner::with_provider(provider).map_err(|e| format!("{id}: {e}"))?;
        let reader = TableReader::shared(data.table.clone());
        GraphActivity::new(data.graph.clone(), data.natives.clone(), runner, Some(reader), start)
            .map_err(|e| format!("{id}: {e}"))
    }

    pub(crate) fn state(&self) -> &str {
        self.runner.current.as_deref().unwrap_or("")
    }

    fn result(&self) -> Option<Completion> {
        let Value::Table(vars) = self.runner.vars.clone() else { return None };
        completion(self.runner.heap.get_field(vars, "ChallengeCompleteResult").ok().and_then(|v| v.to_number()))
    }

    fn post(&mut self, message: &str, fields: &[(&str, Value)], errors: &mut Vec<VmError>) {
        let id = self.graph.states.iter().flat_map(|s| &s.handlers).find(|h| h.name == message).map(|h| h.message_id);
        if let Some(id) = id {
            errors.extend(self.runner.post(&self.graph, &mut self.host, id, fields));
        }
    }

    /// V.FinalResults[1]'s score and time (OnlineChallengeComplete's row; simultaneous trick sets no Results_SetPlayer*).
    fn final_result(&self) -> Option<(f32, f32)> {
        let heap = &self.runner.heap;
        let Value::Table(vars) = self.runner.vars.clone() else { return None };
        let Ok(Value::Table(rows)) = heap.get_field(vars, "FinalResults") else { return None };
        let Ok(Value::Table(row)) = heap.get(rows, &Value::Num(1.0)) else { return None };
        let at = |i: f32| heap.get(row, &Value::Num(i)).ok().and_then(|v| v.to_number());
        at(3.0).zip(at(4.0))
    }

    fn finish(&mut self, errors: Vec<VmError>) -> Step {
        let raw = self.host.drain();
        let result = self.result();
        // Gap tag's Results_SetPlayerData / _SetPlayerTime later in the step set the same values.
        if let Some((score, time)) = self.final_result() {
            self.fold.score = score;
            self.fold.time = time;
        }
        let out = translate(&raw, &mut self.fold, result);
        self.fold.replace = false;
        self.fold.sequence_begin = false;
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

    pub(crate) fn handle(&mut self, event: Event) -> Step {
        let mut errors = Vec::new();
        let player = ("PlayerID", Value::Num(self.host.state.local_player_id));
        let group = ("ObjectiveGroup", self.answers.lock().unwrap().objective_group.clone());
        let volume = |s: &mut GraphActivity, v: u64| s.runner.heap.new_userdata(UserdataKind::UInt64, v);
        match event {
            Event::HudLoaded => self.post("hudloaded", &[("GroupHash", Value::Num(GROUP_HASH))], &mut errors),
            Event::TeleportFinished => self.post("skaterteleportcomplete", &[player], &mut errors),
            Event::ObjectiveComplete { index, completed, sequence } => {
                {
                    let mut l = self.lot.lock().unwrap();
                    l.completed = completed as f32;
                    l.sequence = sequence.unwrap_or_default();
                }
                self.fold.replace = true;
                self.post("objectivecomplete", &[group, ("ObjectiveIndex", Value::Num(index as f32))], &mut errors)
            }
            Event::AllObjectivesComplete { sequence_score } => {
                self.lot.lock().unwrap().sequence = SequenceValues { score: sequence_score, ..Default::default() };
                self.post("allobjectivecomplete", &[group], &mut errors)
            }
            Event::SequenceBegin => {
                self.fold.sequence_begin = true;
                self.post("sequencebegin", &[player], &mut errors)
            }
            Event::TriggerExit { volume: v } => {
                let vol = volume(self, v);
                self.post("triggerexitcollision", &[player, ("VolumeID", vol)], &mut errors)
            }
            Event::TriggerEnter { volume: v } => {
                let vol = volume(self, v);
                self.post("triggerentercollision", &[player, ("VolumeID", vol)], &mut errors)
            }
            Event::HighlightReelComplete => self.post("highlightreelcomplete", &[], &mut errors),
            Event::Continue => self.post("hudcontinue", &[], &mut errors),
            Event::Retry => self.post("hudretry", &[], &mut errors),
            Event::Restart => self.post("restartchallenge", &[], &mut errors),
            Event::Abandon => self.post("abandonchallenge", &[], &mut errors),
        }
        self.finish(errors)
    }
}

/// What activity_host.rs drives: the hand port, plus the graph while the opt-in is on (port alongside on the same
/// events, the graph's commands carried out, the port takes over on a VM error).
pub(crate) struct ActivityDriver {
    pub(crate) port: ActivityRun,
    graph: Option<Box<GraphActivity>>,
    id: String,
    diverged: bool,
}

impl ActivityDriver {
    pub(crate) fn port(id: &str, port: ActivityRun) -> ActivityDriver {
        ActivityDriver { port, graph: None, id: id.to_string(), diverged: false }
    }

    pub(crate) fn with_graph(id: &str, port: ActivityRun, graph: GraphActivity) -> ActivityDriver {
        ActivityDriver { port, graph: Some(Box::new(graph)), id: id.to_string(), diverged: false }
    }

    pub(crate) fn on_graph(&self) -> bool {
        self.graph.is_some()
    }

    pub(crate) fn params(&self) -> &Params {
        self.port.params()
    }

    pub(crate) fn time_left_ticks(&self) -> Option<i32> {
        self.port.time_left_ticks()
    }

    pub(crate) fn completed_lot(&self) -> bool {
        self.port.completed_lot()
    }

    pub(crate) fn start(&mut self) -> Vec<Command> {
        let port = self.port.start();
        self.pick(port, GraphActivity::start, "start")
    }

    pub(crate) fn handle(&mut self, event: Event) -> Vec<Command> {
        let port = self.port.handle(event);
        self.pick(port, |g| g.handle(event), "event")
    }

    pub(crate) fn tick(&mut self) -> Vec<Command> {
        let port = self.port.tick();
        self.pick(port, GraphActivity::tick, "tick")
    }

    fn pick(&mut self, port: Vec<Command>, step: impl FnOnce(&mut GraphActivity) -> Step, what: &str) -> Vec<Command> {
        let Some(g) = self.graph.as_mut() else { return port };
        let s = step(g);
        if let Some(e) = s.errors.first() {
            bevy::log::warn!(
                "SKATE_GRAPH_ACTIVITY {} stopped, back to the hand port: state {} {what}: {e} ({})",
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
                "SKATE_GRAPH_ACTIVITY {} {what} differs from the hand port (logged once): graph [{}] {:?}, port [{:?}] {:?}",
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
