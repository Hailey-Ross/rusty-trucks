//! Differential check of the own the spot hand port (`skate_core::challenges::ots`) against retail's own graph
//! `ownthespot_shared_mlui` from the install, run on the challenge graph VM (research b1169 section 3, b1170).
//! Every OTS native is registered by name from `NATIVES` as a recorder; the recorded calls are translated into the
//! port's `Command`s and compared step by step. Calls with no port twin are listed, not compared.
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use skate_core::challenges::graph_vm::runner::{Graph, Runner, INITIAL};
use skate_core::challenges::graph_vm::value::{Heap, UserdataKind, Value};
use skate_core::challenges::graph_vm::VmError;
use skate_core::challenges::ots::{Command, Event, HudComponent, Ots, Params, State, TargetText};
use skate_core::challenges::timers::{TimerId, Timers};
use skate_core::challenges::Completion;

use crate::challenge_graph_host::{Arg, GraphCommand, GraphHost, NativeCtx, NativeRegistry};
use crate::challenge_graphs::GraphLibrary;

const GRAPH: &str = "ownthespot_shared_mlui";
const BOUNDARY: u64 = 0x0008_B0CD_03E3_8706;
const SCORING_BOUNDARY: u64 = BOUNDARY + 1;
const PLAYER: f32 = 1.0;
const GROUP_HASH: f32 = 77.0;
const COUNTUP_BASE: f32 = 1000.0;

fn params() -> Params {
    Params {
        boundary: BOUNDARY,
        owned_points: 1000,
        killed_points: 1500,
        out_of_bounds_time: 10.0,
        owned_display_time: 3.0,
        killed_display_time: 5.0,
    }
}

/// What the test profile answers: the port's `Ots::new` inputs and the event's points.
#[derive(Default)]
struct Answers {
    personal_best: f32,
    intro_seen: bool,
    points: f32,
    objective_group: Value,
}

#[derive(Clone, Copy)]
enum Kind {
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
enum Answer {
    False,
    Nil,
    Zero,
    GamerTag,
    PersonalBest,
    DiscoveryStatus,
    Points,
    GroupHash,
    FirstArg,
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

fn register(registry: &mut NativeRegistry, answers: &Arc<Mutex<Answers>>) {
    for &(name, kind) in NATIVES {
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
                    let left = first_num().and_then(|n| ctx.timers.remaining(TimerId(n as u32))).unwrap_or(-1);
                    let mut with = args.to_vec();
                    with.push(Value::Num(left as f32));
                    ctx.request(&with);
                    Vec::new()
                }
            })
        });
    }
}

fn nums(args: &[Arg]) -> Vec<f32> {
    args.iter().filter_map(|a| if let Arg::Num(n) = a { Some(*n) } else { None }).collect()
}

fn strs(args: &[Arg]) -> Vec<&str> {
    args.iter().filter_map(|a| if let Arg::Str(s) = a { Some(s.as_str()) } else { None }).collect()
}

fn last_bool(args: &[Arg]) -> Option<bool> {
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
struct HudFold {
    score: Option<f32>,
    target: Option<f32>,
    personal_best: Option<f32>,
    title: Option<String>,
    objective_text: Option<String>,
}

#[derive(Default)]
struct Translated {
    twins: Vec<Command>,
    extras: Vec<String>,
}

fn show(args: &[Arg]) -> String {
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

fn translate(cmds: &[GraphCommand], fold: &mut HudFold) -> Translated {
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

#[derive(Clone, Copy, Debug)]
enum Step {
    Start,
    Ev(Event),
    Ticks(i32),
}

struct Side {
    graph: Graph,
    runner: Runner,
    host: GraphHost<'static>,
    answers: Arc<Mutex<Answers>>,
    fold: HudFold,
}

impl Side {
    fn new(graph: Graph, root: &PathBuf, personal_best: i32, intro_seen: bool) -> Side {
        let answers =
            Arc::new(Mutex::new(Answers { personal_best: personal_best as f32, intro_seen, ..Default::default() }));
        let mut registry = NativeRegistry::retail();
        assert_eq!(registry.load_enums(&[GraphLibrary::retail_folder(root)]), Ok(1), "the install's enums.json");
        register(&mut registry, &answers);
        let mut runner = Runner::new().unwrap();
        let mut host = GraphHost::new(registry, None);
        host.state.local_player_id = PLAYER;
        host.install(&mut runner.heap).unwrap();
        let Value::Table(c) = runner.challenge.clone() else { panic!("table r0") };
        let h = &mut runner.heap;
        let objectives = |h: &mut Heap, points: f32| {
            let list = h.new_table(0, 0);
            let row = h.new_table(0, 0);
            let objs = h.new_table(0, 0);
            let obj = h.new_table(0, 0);
            h.set_field(obj, "HighlightDefinition", Value::str("highlight")).unwrap();
            h.set(objs, &Value::Num(1.0), Value::Table(obj)).unwrap();
            h.set_field(objs, "Count", Value::Num(1.0)).unwrap();
            h.set_field(row, "PointRequirement", Value::Num(points)).unwrap();
            h.set_field(row, "Objectives", Value::Table(objs)).unwrap();
            h.set(list, &Value::Num(1.0), Value::Table(row)).unwrap();
            h.set_field(list, "Count", Value::Num(1.0)).unwrap();
            Value::Table(list)
        };
        let p = params();
        let owned = objectives(h, p.owned_points as f32);
        let killed = objectives(h, p.killed_points as f32);
        let empty = |h: &mut Heap| {
            let t = h.new_table(0, 0);
            h.set_field(t, "Count", Value::Num(0.0)).unwrap();
            Value::Table(t)
        };
        let intro = empty(h);
        let indicators = empty(h);
        let trigger = h.new_userdata(UserdataKind::UInt64, BOUNDARY);
        let scoring = h.new_userdata(UserdataKind::UInt64, SCORING_BOUNDARY);
        for (k, v) in [
            ("Name", Value::str("ots_test")),
            ("Title", Value::str("ID_OTS_TEST_TITLE")),
            ("StartLocation", Value::str("start")),
            ("OTSTriggerBoundary", trigger),
            ("OTSScoringBoundary", scoring),
            ("ObjectivesOwned", owned),
            ("ObjectivesKilledIt", killed),
            ("IntroPresentationEvents", intro),
            ("VisualIndicators", indicators),
            ("CentralMessageHALIDReturnToChallengeArea", Value::str("ID_RETURN")),
            ("OutOfBoundsTime", Value::Num(p.out_of_bounds_time)),
            ("OwnedItHUDDisplayTime", Value::Num(p.owned_display_time)),
            ("KilledItHUDDisplayTime", Value::Num(p.killed_display_time)),
        ] {
            runner.heap.set_field(c, k, v).unwrap();
        }
        Side { graph, runner, host, answers, fold: HudFold::default() }
    }

    fn id(&self, message: &str) -> u32 {
        self.graph
            .states
            .iter()
            .flat_map(|s| &s.handlers)
            .find(|h| h.name == message)
            .map(|h| h.message_id)
            .unwrap_or_else(|| panic!("no handler for {message} in {GRAPH}"))
    }

    fn post(&mut self, message: &str, fields: &[(&str, Value)], errors: &mut Vec<VmError>) {
        let id = self.id(message);
        errors.extend(self.runner.post(&self.graph, &mut self.host, id, fields));
    }

    fn step(&mut self, step: Step, errors: &mut Vec<VmError>) -> Vec<GraphCommand> {
        let player = ("PlayerID", Value::Num(PLAYER));
        match step {
            Step::Start => errors.extend(self.runner.start(&self.graph, &mut self.host, INITIAL)),
            Step::Ticks(n) => {
                for _ in 0..n {
                    for id in self.host.tick() {
                        self.post("timerexpired", &[("TimerID", Value::Num(id.0 as f32))], errors);
                    }
                }
            }
            Step::Ev(ev) => {
                let group = self.answers.lock().unwrap().objective_group.clone();
                let volume = |side: &mut Side, v: u64| side.runner.heap.new_userdata(UserdataKind::UInt64, v);
                match ev {
                    Event::HudLoaded => self.post("hudloaded", &[("GroupHash", Value::Num(GROUP_HASH))], errors),
                    Event::TriggerEnter { volume: v } => {
                        let vol = volume(self, v);
                        self.post("triggerentercollision", &[player, ("VolumeID", vol)], errors)
                    }
                    Event::TriggerExit { volume: v } => {
                        let vol = volume(self, v);
                        self.post("triggerexitcollision", &[player, ("VolumeID", vol)], errors)
                    }
                    Event::AllObjectivesComplete { points } => {
                        self.answers.lock().unwrap().points = points as f32;
                        self.post("allobjectivecomplete", &[("ObjectiveGroup", group)], errors)
                    }
                    Event::NotEnoughPoints { points } => {
                        self.answers.lock().unwrap().points = points as f32;
                        self.post("didnotgetenoughpoints", &[player, ("ObjectiveGroup", group)], errors)
                    }
                    Event::Wipeout => {
                        self.post("wipeout", &[player, ("IsAPhysicsTeleport", Value::Bool(false))], errors)
                    }
                    Event::WipeoutOver => self.post("wipeoutover", &[player], errors),
                    Event::ExitDiscovery => self.post("exitdiscoveryvolume", &[], errors),
                    Event::HighlightReelComplete => self.post("highlightreelcomplete", &[], errors),
                    Event::Abandon => self.post("abandonchallenge", &[], errors),
                    Event::Terminate => self.post("terminatechallenge", &[], errors),
                    Event::RestartChallenge => self.post("restartchallenge", &[], errors),
                }
            }
        }
        self.host.drain()
    }
}

fn port_step(ots: &mut Ots, step: Step) -> Vec<Command> {
    match step {
        Step::Start => ots.start(),
        Step::Ev(ev) => ots.handle(ev),
        Step::Ticks(n) => (0..n).flat_map(|_| ots.tick()).collect(),
    }
}

fn snake(state: State) -> String {
    let mut out = String::new();
    for (i, ch) in format!("{state:?}").chars().enumerate() {
        if ch.is_ascii_uppercase() && i > 0 {
            out.push('_');
        }
        out.push(ch.to_ascii_lowercase());
    }
    out
}

struct Scenario {
    name: &'static str,
    personal_best: i32,
    intro_seen: bool,
    steps: Vec<Step>,
}

fn ticks(seconds: f32) -> Step {
    Step::Ticks(Timers::ticks(seconds))
}

fn expire(seconds: f32) -> Step {
    Step::Ticks(Timers::ticks(seconds) + 1)
}

/// The 11 scenarios of `skate-core/src/challenges/ots/tests.rs`, as event sequences (`running(pb)` = start, HudLoaded).
fn scenarios() -> Vec<Scenario> {
    use Event::*;
    let running = |name, pb, rest: Vec<Step>| {
        let mut steps = vec![Step::Start, Step::Ev(HudLoaded)];
        steps.extend(rest);
        Scenario { name, personal_best: pb, intro_seen: true, steps }
    };
    let ev = Step::Ev;
    vec![
        running("first_target_is_the_owned_score", 0, vec![ev(NotEnoughPoints { points: 10 })]),
        running(
            "owning_it_completes_as_owned_after_the_reel",
            0,
            vec![ev(AllObjectivesComplete { points: 1200 }), ticks(2.9), ticks(0.2), ev(HighlightReelComplete)],
        ),
        running(
            "killing_it_completes_as_killed_and_reads_the_display_times_crossed",
            0,
            vec![ev(AllObjectivesComplete { points: 1500 }), expire(3.0), ticks(2.0), ev(HighlightReelComplete)],
        ),
        running(
            "a_win_at_the_same_tier_loops_back_instead_of_completing",
            1600,
            vec![ev(AllObjectivesComplete { points: 1700 }), ticks(5.0), ev(HighlightReelComplete)],
        ),
        running("out_of_bounds_expiry_abandons", 0, vec![ev(TriggerExit { volume: BOUNDARY }), expire(10.0)]),
        running(
            "coming_back_in_time_cancels_the_countdown",
            0,
            vec![ev(TriggerExit { volume: BOUNDARY }), ticks(5.0), ev(TriggerEnter { volume: BOUNDARY }), ticks(10.0)],
        ),
        running("other_volumes_are_ignored", 0, vec![ev(TriggerExit { volume: 1 })]),
        running(
            "not_enough_points_freezes_scoring_half_a_second",
            0,
            vec![ev(NotEnoughPoints { points: 400 }), ticks(0.5), Step::Ticks(1)],
        ),
        running(
            "a_bail_pauses_and_resets",
            0,
            vec![ev(Wipeout), ev(AllObjectivesComplete { points: 2000 }), ev(WipeoutOver)],
        ),
        running("quitting_abandons", 0, vec![ev(Abandon), ev(RestartChallenge)]),
        Scenario {
            name: "the_intro_is_marked_seen_once",
            personal_best: 0,
            intro_seen: false,
            steps: vec![Step::Start, ev(HudLoaded), ev(RestartChallenge)],
        },
    ]
}

fn list(cmds: &[Command]) -> String {
    format!("{cmds:?}")
}

#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn retail_ots_graph_matches_the_port() {
    let Some(root) = std::env::var_os("SKATE3_ASSET_ROOT").map(PathBuf::from) else {
        test_skip!("SKATE3_ASSET_ROOT missing")
    };
    let dir = GraphLibrary::retail_folder(&root);
    if !dir.join("index.json").is_file() {
        test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing");
    }
    let graph = GraphLibrary::load(&[dir]).unwrap().graph(GRAPH).unwrap();
    let mut report = String::new();
    let (mut mismatches, mut vm_errors, mut compared) = (Vec::new(), 0, 0);
    for sc in scenarios() {
        let mut side = Side::new(graph.clone(), &root, sc.personal_best, sc.intro_seen);
        let mut ots = Ots::new(params(), sc.personal_best, sc.intro_seen);
        let _ = writeln!(report, "## {}", sc.name);
        for (i, &step) in sc.steps.iter().enumerate() {
            let mut errors = Vec::new();
            let raw = side.step(step, &mut errors);
            let t = translate(&raw, &mut side.fold);
            let port = port_step(&mut ots, step);
            let (gs, ps) = (side.runner.current.as_deref().unwrap_or("").to_string(), snake(ots.state()));
            let same = t.twins == port && gs == ps;
            compared += port.len();
            if !same {
                mismatches.push(format!("{} step {i}", sc.name));
            }
            vm_errors += errors.len();
            let _ = writeln!(report, "- step {i} {step:?}: {}", if same { "same" } else { "MISMATCH" });
            if same && !port.is_empty() {
                let _ = writeln!(report, "  both  [{ps}] {}", list(&port));
            }
            if !same {
                let _ = writeln!(report, "  port  [{ps}] {}", list(&port));
                let _ = writeln!(report, "  graph [{gs}] {}", list(&t.twins));
            }
            if !t.extras.is_empty() {
                let _ = writeln!(report, "  graph only: {}", t.extras.join("; "));
            }
            for e in &errors {
                let _ = writeln!(report, "  VM ERROR: {e:?}");
            }
            for line in side.host.drain_log() {
                let _ = writeln!(report, "  print: {line}");
            }
        }
    }
    let _ = writeln!(
        report,
        "\nport commands compared: {compared}, steps with a mismatch: {}, VM errors: {vm_errors}",
        mismatches.len()
    );
    eprintln!("{report}");
    if let Some(path) = std::env::var_os("SKATE_OTS_DIFF_REPORT") {
        std::fs::write(path, &report).unwrap();
    }
    assert_eq!(vm_errors, 0, "the VM could not run the graph:\n{report}");
    assert!(compared > 100, "too few port commands compared ({compared}):\n{report}");
    // b1170: the graph's global restartchallenge still runs after complete; the port drops events once finished.
    assert_eq!(mismatches, ["quitting_abandons step 3"], "graph vs port parity changed:\n{report}");
}
