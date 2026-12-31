//! Contests on retail's own graph `contest_shared` (< contest; opt-in Graph Challenges; doc 42 "Contests on the retail
//! graph"). The pattern of challenge_graph_one_up.rs: the shared natives tables plus the contest natives answered as
//! offline single player. The AI riders' riding (AI.StartPath, the path filters, respawns) stays the hand port's contest
//! AI (contest_ai_host.rs); their queries answer from `ContestAnswers`. Competitor ids: the player 0, the AI 1..
//! (setup_code@178-226 with Online.GetLocalPlayerID 0).
use std::sync::{Arc, Mutex};

use skate_core::challenges::contest_run::{Command, ContestRun, Event};
use skate_core::challenges::graph_vm::runner::{Graph, Runner, INITIAL};
use skate_core::challenges::graph_vm::value::{Heap, Value};
use skate_core::challenges::graph_vm::VmError;
use skate_core::challenges::timers::TimerId;
use skate_core::challenges::Completion;

use crate::challenge_graph_host::{GraphCommand, GraphHost, NativeCtx, NativeRegistry};
use crate::challenge_graph_ots::{nums, register, register_table, show, Answer, Answers, Kind as NativeKind, GROUP_HASH};
use crate::challenge_table::TableReader;

pub(crate) const GRAPH: &str = "contest_shared";

// enums.json
const SINGLE_PLAYER: f32 = 1.0;

/// The contest natives missing from the shared table (b1175: 132), each answered as offline single player.
pub(crate) const NATIVES: &[(&str, NativeKind)] = &[
    ("AI.ClearBehavior", NativeKind::Request),
    ("AI.ClearTeleports", NativeKind::Request),
    ("AI.FilterPaths", NativeKind::Request),
    ("AI.FilterReset", NativeKind::Request),
    ("AI.LoadPaths", NativeKind::Answer(Answer::Zero)),
    ("AI.PinAI", NativeKind::Request),
    ("AI.SelectCharacters", NativeKind::Request),
    ("AI.SetAIRespawnBehaviour", NativeKind::Request),
    ("AI.SpawnAIAtLocation", NativeKind::Request),
    ("AI.StartPath", NativeKind::Request),
    ("AI.UnloadPaths", NativeKind::Request),
    ("AI.UnpinAI", NativeKind::Request),
    ("AI.UnspawnAI", NativeKind::Request),
    ("Callouts.ClearCallouts", NativeKind::Request),
    ("Callouts.ClearTriggers", NativeKind::Request),
    ("Callouts.RegisterPlayer", NativeKind::Request),
    ("Callouts.SetPlayerLeading", NativeKind::Request),
    ("Callouts.SetupCalloutHUDData", NativeKind::Request),
    ("Callouts.StartTimers", NativeKind::Request),
    ("Callouts.StopTimers", NativeKind::Request),
    ("Callouts.TriggerCallout", NativeKind::Request),
    ("Callouts.UnregisterPlayer", NativeKind::Request),
    ("ChallengeAsset.ActivateChallengeAssetLoadScreen", NativeKind::Request),
    ("ChallengeAsset.LoadAdditionalChallengeHull", NativeKind::Request),
    ("ChallengeAsset.UnloadAdditionalChallengeHull", NativeKind::Request),
    ("ChallengeManager.DisableAllTrickTypes", NativeKind::Request),
    ("ChallengeManager.EnableTrickType", NativeKind::Request),
    ("ChallengeManager.ResetTrickTypeScoring", NativeKind::Request),
    ("ChallengeManager.SetManualsAreConnectors", NativeKind::Request),
    ("ChallengeMusic.PlayMusic", NativeKind::Request),
    ("ChallengePresentation.ActivityHasSignupPresentationEvents", NativeKind::Answer(Answer::False)),
    ("ChallengePresentation.AddSignupPresentationEventsToGroup", NativeKind::Request),
    ("ChallengeSFX.PlayChallengeSFX", NativeKind::Request),
    ("ChallengeSpeech.PlayAnnouncerSpeech", NativeKind::Request),
    ("ChallengeSpeech.PlayNPCSpeechUsingAttribute", NativeKind::Request),
    ("ChallengeSpeech.PlayNPCSpeechUsingAttributeAndSkaterIndex", NativeKind::Request),
    ("ChallengeSpeech.PlayNPCSpeechUsingOverrideAttribute", NativeKind::Request),
    ("ChallengeSpeech.SendContestPointsEarnedMsg", NativeKind::Request),
    ("ChallengeTimer.RemoveHUDCountdownTimer", NativeKind::RemoveCountdown),
    ("Crowd.LoadLargeCrowd", NativeKind::Request),
    ("Crowd.UnloadLargeCrowd", NativeKind::Request),
    ("DMO.RunDMOOperations", NativeKind::Request),
    ("Effects.ResetEffect", NativeKind::Request),
    ("FrontEnd.CloseOnlineContinueRetryDialog", NativeKind::Request),
    ("FrontEnd.OpenContinueRetryDialog", NativeKind::Request),
    ("FrontEnd.OpenOnlineContinueRetryDialog", NativeKind::Request),
    ("FrontEnd.OpenPhotoSelection", NativeKind::Request),
    ("FrontEnd.Results_SetIsFinalResults", NativeKind::Request),
    ("FrontEnd.Results_SetNumPlayers", NativeKind::Request),
    ("FrontEnd.Results_SetOnlineIsResultsForLastRound", NativeKind::Request),
    ("FrontEnd.Results_SetOnlineTimerID", NativeKind::Request),
    ("FrontEnd.Results_SetPlayerData", NativeKind::Request),
    ("FrontEnd.Results_SetPlayerStatus", NativeKind::Request),
    ("FrontEnd.Results_SetSecondLBColTitle", NativeKind::Request),
    ("FrontEnd.Results_SetSecondLBNumPlayers", NativeKind::Request),
    ("FrontEnd.Results_SetSecondLBPlayerData", NativeKind::Request),
    ("FrontEnd.SetEndChallengeOption", NativeKind::Request),
    ("GameMode.ContestAISkaterScoreCheat", NativeKind::Answer(Answer::False)),
    ("GameMode.ContestDebugAIScoreAdjustmentEnabled", NativeKind::Answer(Answer::False)),
    ("GameMode.ContestDebugAIScoreAdjustmentRatio", NativeKind::Answer(Answer::Zero)),
    ("GameMode.ContestLongRounds", NativeKind::Answer(Answer::False)),
    ("GameMode.ContestPlayerScoreCheat", NativeKind::Answer(Answer::False)),
    ("GameMode.ContestSpeedRounds", NativeKind::Answer(Answer::False)),
    ("HighlightReel.PlayHighlightReelWithSpecifiedOrder", NativeKind::Request),
    ("HighlightReel.RemoveHighlight", NativeKind::Request),
    ("HUD2.DPOSetIcon", NativeKind::Request),
    ("HUD2.DPOSetStatus", NativeKind::Request),
    ("HUD2.LeaderboardHUDInit", NativeKind::Request),
    ("HUD2.LeaderboardHUDReset", NativeKind::Request),
    ("HUD2.LeaderboardHUDSetFloat", NativeKind::Request),
    ("HUD2.LeaderboardHUDSetInt", NativeKind::Request),
    ("HUD2.LeaderboardHUDSetRank", NativeKind::Request),
    ("HUD2.LeaderboardHUDSetTeamRank", NativeKind::Request),
    ("HUD2.LeaderboardHUDSetTeamScore", NativeKind::Request),
    ("HUD2.LeaderboardHUDSetVariantString", NativeKind::Request),
    ("HUD2.LeaderboardHUDSetVariantType", NativeKind::Request),
    ("HUD2.ObjectiveSetModifiedPosition", NativeKind::Request),
    ("HUD2.ShowCustomCentralMessage", NativeKind::Request),
    ("HUD2.ShowGroup", NativeKind::Request),
    ("HUD2.ShowTeamCentralMessage", NativeKind::Request),
    ("HUD2.StartCountdown", NativeKind::StartTimerHud),
    ("LivingWorld.ActivateSpectatorWaypoint", NativeKind::Request),
    ("LivingWorld.DeactivateSpectatorWaypoint", NativeKind::Request),
    ("LivingWorld.ForceCullLivingWorld", NativeKind::Request),
    ("NIS.EnterNISUsingDefinition", NativeKind::Request),
    ("NIS.GetPhotoNISCountFromHighlightDefinition", NativeKind::Answer(Answer::Zero)),
    ("NIS.KillNIS", NativeKind::Request),
    ("NIS.ResetNISPlayerIndexes", NativeKind::Request),
    ("NIS.SubmitNISPlayerIndex", NativeKind::Request),
    ("Objectives.AddObjective", NativeKind::Request),
    ("Objectives.CreateObjectiveGroup", NativeKind::Create),
    ("Objectives.ForceObjectiveComplete", NativeKind::Request),
    ("Objectives.MakeObjectives", NativeKind::Create),
    ("Online.IsPlayerDisconnected", NativeKind::Answer(Answer::False)),
    ("Online.IsTeamChallenge", NativeKind::Answer(Answer::False)),
    ("Online.GetTeam", NativeKind::Answer(Answer::Zero)),
    ("Online.LeaveGame", NativeKind::Request),
    ("Online.OnlineChallengeComplete", NativeKind::Request),
    ("Online.OnlineChallengeRoundSyncPoint", NativeKind::Request),
    ("Online.SetTeam", NativeKind::Request),
    ("Online.UnpauseSim", NativeKind::Request),
    ("Pause.PauseSimulation", NativeKind::Request),
    ("Progression.UnlockFromPresentation", NativeKind::Request),
    ("Results.SetWinningTeam", NativeKind::Request),
    ("SequenceConnector.SetContestRound", NativeKind::Request),
    ("SessionMarker.SetSessionMarker", NativeKind::Request),
    ("Teams.SetName", NativeKind::Request),
    ("Telemetry.BeginNewRound", NativeKind::Request),
    ("Telemetry.RoundFinished", NativeKind::Request),
    ("VisualIndicators.ChangeIndicatorColour", NativeKind::Request),
    ("VisualIndicators.RemoveIndicator", NativeKind::Request),
];

/// What the contest queries answer from host state: the player's stance, the landed air / line / speed of the posted
/// event, the team names.
#[derive(Default)]
pub(crate) struct ContestAnswers {
    pub(crate) regular: bool,
    pub(crate) air: skate_core::challenges::contest_run::CompletedAir,
    /// Trick.GetNumTrickType by Trick.eTrickType value.
    pub(crate) trick_types: Vec<(i32, u32)>,
    pub(crate) in_sequence: bool,
    pub(crate) speed: f32,
    pub(crate) team_name: String,
    /// The host's team name pick (contest_host's seed).
    pub(crate) team_pick: usize,
    /// The port's SoloRun rolls (riders 1.. in order), answered to setup_round@865 in call order from `next_roll`.
    pub(crate) solo_rolls: Vec<f32>,
    pub(crate) next_roll: usize,
    /// The index AddHighlightUsingDefinition hands back next; UpdateScore@125 compares it with -1.
    pub(crate) next_highlight: u32,
}

/// Online.GetSkaterName: a stable tag the translation reads the competitor back from.
fn name_of(id: f32) -> String {
    format!("P{}", id as i32)
}

fn register_contest(registry: &mut NativeRegistry, a: &Arc<Mutex<ContestAnswers>>) {
    registry.register("Challenge.GetGameMode", |_: &mut NativeCtx, _: &[Value], _: &mut Heap| Ok(vec![Value::Num(SINGLE_PLAYER)]));
    registry.register("Online.GetNumOnlineSkaters", |_: &mut NativeCtx, _: &[Value], _: &mut Heap| Ok(vec![Value::Num(1.0)]));
    registry.register("Online.GetSkaterName", |_: &mut NativeCtx, args: &[Value], _: &mut Heap| {
        Ok(vec![Value::str(&name_of(args.first().and_then(Value::to_number).unwrap_or(0.0)))])
    });
    let l = a.clone();
    registry.register("AI.GetIfSkaterIsRegularStance", move |_: &mut NativeCtx, _: &[Value], _: &mut Heap| Ok(vec![Value::Bool(l.lock().unwrap().regular)]));
    for name in ["Progression.GetTeamName", "Teams.GetName"] {
        let l = a.clone();
        registry.register(name, move |_: &mut NativeCtx, _: &[Value], _: &mut Heap| Ok(vec![Value::str(&l.lock().unwrap().team_name)]));
    }
    // The AI's SoloRun roll (setup_round@865, riders in competitor order) is the host's (the authority's RNG): the
    // port's roll, else the low end; recorded.
    let l = a.clone();
    registry.register("Random.GetRandomNumberRange", move |ctx: &mut NativeCtx, args: &[Value], _: &mut Heap| {
        ctx.request(args);
        let mut a = l.lock().unwrap();
        let roll = a.solo_rolls.get(a.next_roll).copied();
        a.next_roll += 1;
        Ok(vec![roll.map_or_else(|| args.first().cloned().unwrap_or(Value::Num(0.0)), Value::Num)])
    });
    // setup_code@402-431 indexes TeamNames (from 1) with it: the host's pick, as contest_host::team_display_names
    // takes `pool[pick % len]`. Retail's own range is unverified.
    let l = a.clone();
    registry.register("Random.GetRandomNumber", move |_: &mut NativeCtx, args: &[Value], _: &mut Heap| {
        let n = args.first().and_then(Value::to_number).map_or(0, |n| n.max(0.0) as usize);
        Ok(vec![Value::Num(if n == 0 { 0.0 } else { (l.lock().unwrap().team_pick % n + 1) as f32 })])
    });
    let air: [(&str, fn(&skate_core::challenges::contest_run::CompletedAir) -> f32); 6] = [
        ("Trick.GetCompletedAirDegreesOfSpin", |a| a.degrees_of_spin()),
        ("Trick.GetCompletedAirGrabTime", |a| a.grab_time),
        ("Trick.GetCompletedAirHeight", |a| a.height),
        ("Trick.GetCompletedAirHorizontalDistance", |a| a.horizontal_distance),
        ("Trick.GetCompletedAirNumFlips", |a| a.flips as f32),
        ("Trick.GetCompletedAirTime", |a| a.time()),
    ];
    for (name, f) in air {
        let l = a.clone();
        registry.register(name, move |_: &mut NativeCtx, _: &[Value], _: &mut Heap| Ok(vec![Value::Num(f(&l.lock().unwrap().air))]));
    }
    let l = a.clone();
    registry.register("Trick.GetNumTrickType", move |_: &mut NativeCtx, args: &[Value], _: &mut Heap| {
        let t = args.get(1).and_then(Value::to_number).map_or(-1, |n| n as i32);
        let n = l.lock().unwrap().trick_types.iter().find(|(k, _)| *k == t).map_or(0, |(_, n)| *n);
        Ok(vec![Value::Num(n as f32)])
    });
    let l = a.clone();
    registry.register("Trick.IsInSequence", move |_: &mut NativeCtx, _: &[Value], _: &mut Heap| Ok(vec![Value::Bool(l.lock().unwrap().in_sequence)]));
    registry.register("Trick.GetHOMScore", |_: &mut NativeCtx, _: &[Value], _: &mut Heap| Ok(vec![Value::Num(0.0)]));
    let l = a.clone();
    registry.register("Entity.GetSpeed", move |_: &mut NativeCtx, _: &[Value], _: &mut Heap| Ok(vec![Value::Num(l.lock().unwrap().speed)]));
    registry.register("ChallengeTimer.AddHUDCountdownTimer", |ctx: &mut NativeCtx, args: &[Value], _: &mut Heap| {
        let seconds = args.first().and_then(Value::to_number).unwrap_or(0.0);
        Ok(vec![Value::Num(ctx.timers.add_countdown(seconds).0 as f32)])
    });
    registry.register("ChallengeTimer.GetCountdownTime", |ctx: &mut NativeCtx, args: &[Value], _: &mut Heap| {
        let left = args.first().and_then(Value::to_number).and_then(|n| ctx.timers.remaining(TimerId(n as u32))).unwrap_or(0);
        Ok(vec![Value::Num(left as f32 / skate_core::challenges::timers::TICKS_PER_SECOND)])
    });
    let l = a.clone();
    registry.register("HighlightReel.AddHighlightUsingDefinition", move |ctx: &mut NativeCtx, args: &[Value], _: &mut Heap| {
        ctx.request(args);
        let mut l = l.lock().unwrap();
        l.next_highlight += 1;
        Ok(vec![Value::Num((l.next_highlight - 1) as f32)])
    });
    for name in ["Debug.RemoveTextPermanent", "Debug.DebugTextPermanent", "Debug.Print"] {
        registry.register(name, |_: &mut NativeCtx, _: &[Value], _: &mut Heap| Ok(Vec::new()));
    }
}

/// One step's commands: the port's twins, and the graph-only calls (as text).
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
    /// ChallengePresentation.StartPresentation groups this step (the host answers presentationeventgroupfinished).
    pub(crate) presentations: Vec<Value>,
    /// Effects.StartEffect effects this step (the host answers effectfinished).
    pub(crate) effects: Vec<f32>,
}

/// What the translation carries between steps and reads from the graph's vars after a step.
#[derive(Default, Clone)]
pub(crate) struct Fold {
    /// A round runs (HUD2.StartTimer seen, no pin of the player since).
    running: bool,
    round: usize,
    run: u32,
    round_scores: Vec<f32>,
    totals: Vec<u32>,
    won: bool,
    outro: bool,
    /// What is left of TeamIntroductionTimerID (countdown.stateenter@25-29).
    team_intro_ticks: i32,
    /// The step answers the player's wipeoutover (its RepositionAI is a mid-run put back, @105-112 / @77-88).
    bail_over: bool,
}

impl Fold {
    /// The port's commands from one step's calls. RoundStop: the player's AI.PinAI while a round runs (run_round
    /// timerexpired@121/177, end_round@30); TeleportToStart: the player's AI.RepositionAI (setup_round@508,
    /// run_round timerexpired@427); Scores: after any leaderboard value call, from the graph's own Competitor scores.
    fn translate(&mut self, cmds: &[GraphCommand], state: &str) -> Translated {
        let mut t = Translated::default();
        let mut scores_at = None;
        for c in cmds {
            let n = nums(&c.args);
            let player = n.first() == Some(&0.0);
            let twin = match c.native.as_str() {
                "ChallengeMusic.PlayMusic" => n.last().map(|m| {
                    // end_challenge@83/94: Win 8 / Lose 9.
                    if *m == 8.0 || *m == 9.0 {
                        self.won = *m == 8.0;
                    }
                    Command::MusicTrigger(*m as u8)
                }),
                "HUD2.StartCountdown" => n.last().map(|x| Command::StartCountdownHud { ticks: *x as i32 }),
                // countdown.stateenter@6-29: a team row's round 1, then the TeamIntroductionDelay timer.
                "HUD2.ShowTeamCentralMessage" if state == "countdown" => Some(Command::TeamBanner { ticks: self.team_intro_ticks }),
                "HUD2.StartTimer" => {
                    self.running = true;
                    n.last().map(|x| Command::RoundStart { round: self.round, run: self.run, ticks: *x as i32 })
                }
                "AI.PinAI" if player && self.running => {
                    self.running = false;
                    Some(Command::RoundStop)
                }
                // run_round timerexpired@489-500, a competitor out of bounds too long: (id, StartLocation, id, false, 0.0);
                // the SoloRun next run (@419-427) passes three.
                "AI.RepositionAI" if state == "run_round" && player && self.bail_over => Some(Command::Reposition { competitor: 0 }),
                "AI.RepositionAI" if state == "run_round" && c.args.len() == 5 =>
                    n.first().map(|id| Command::Reposition { competitor: *id as usize }),
                "AI.RepositionAI" if player => Some(Command::TeleportToStart { round: self.round }),
                "HUD2.LeaderboardHUDSetInt" | "HUD2.LeaderboardHUDSetFloat" | "HUD2.LeaderboardHUDSetRank" => {
                    if scores_at.is_none() {
                        scores_at = Some(t.twins.len());
                    }
                    continue;
                }
                // results_screen.stateenter@835 (single player), else end_options.stateenter@749-757.
                "FrontEnd.OpenContinueRetryDialog" if state == "results_screen" =>
                    Some(Command::RoundResults { round: self.round }),
                // end_options.stateenter@660-733: a single player win with an OutroNIS plays it instead of the dialog;
                // the host plays the outro on EndOptions { won: true } and answers its end (nischallengenotify).
                "NIS.EnterNISUsingDefinition" if state == "end_options" => {
                    self.outro = true;
                    Some(Command::EndOptions { won: self.won })
                }
                "FrontEnd.OpenContinueRetryDialog" => Some(Command::EndOptions { won: self.won }),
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
        if let Some(at) = scores_at {
            t.twins.insert(at, Command::Scores { round: self.round_scores.clone(), total: self.totals.clone() });
        }
        t
    }
}

/// One contest run on the graph VM.
pub(crate) struct GraphContest {
    graph: Arc<Graph>,
    pub(crate) runner: Runner,
    pub(crate) host: GraphHost<'static>,
    pub(crate) contest: Arc<Mutex<ContestAnswers>>,
    fold: Fold,
    /// The state `waits` last answered the entry of.
    seen: String,
    /// Effects with a length still running (effect, ticks left).
    fading: Vec<(f32, i32)>,
}

impl GraphContest {
    pub(crate) fn new(graph: Arc<Graph>, mut natives: NativeRegistry, mut runner: Runner, reader: Option<TableReader<'static>>)
        -> Result<GraphContest, VmError> {
        let answers = Arc::new(Mutex::new(Answers::default()));
        let contest = Arc::new(Mutex::new(ContestAnswers { regular: true, ..Default::default() }));
        register(&mut natives, &answers);
        register_table(&mut natives, &answers, NATIVES);
        register_contest(&mut natives, &contest);
        let mut host = GraphHost::new(natives, reader);
        host.state.local_player_id = 0.0;
        host.state.asset_load_complete = true;
        host.install(&mut runner.heap)?;
        Ok(GraphContest { graph, runner, host, contest, fold: Fold::default(), seen: String::new(), fading: Vec::new() })
    }

    /// A run with r0 = the row's provider from the challenge table.
    pub(crate) fn for_challenge(id: &str, data: &crate::challenge_graph_runtime::Loaded) -> Result<GraphContest, String> {
        let provider = data.table.provider(id).ok_or_else(|| format!("{id}: not in the challenge table"))?;
        if data.table.state_graph(provider) != Some(data.graph_key) {
            return Err(format!("{id}: its StateGraph is not the loaded graph"));
        }
        let runner = Runner::with_provider(provider).map_err(|e| format!("{id}: {e}"))?;
        let reader = TableReader::shared(data.table.clone());
        GraphContest::new(data.graph.clone(), data.natives.clone(), runner, Some(reader)).map_err(|e| format!("{id}: {e}"))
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

    /// `vars[table][index]` (Lua arrays from 1).
    pub(crate) fn index(&self, table: &str, index: f32) -> Value {
        let Value::Table(t) = self.var(table) else { return Value::Nil };
        self.runner.heap.get(t, &Value::Num(index)).unwrap_or_default()
    }

    /// The port's SoloRun rolls for this step (it ran first on the same event; its setup_round rolled them).
    pub(crate) fn host_rolls(&self, port: &ContestRun) {
        let mut a = self.contest.lock().unwrap();
        a.solo_rolls = port.round_scores().iter().skip(1).copied().collect();
        a.next_roll = 0;
    }

    /// CurRound.SpotVolumes[index + 1] (the export keeps the row's SpotVolumes order).
    pub(crate) fn spot_volume(&mut self, index: usize) -> Option<Value> {
        let round = self.var("CurRound");
        let spots = self.lookup(round, Value::str("SpotVolumes"))?;
        self.lookup(spots, Value::Num(index as f32 + 1.0))
    }

    /// CurRound.RoundBoundary, unless it is one of CurRound.SpotVolumes.
    pub(crate) fn round_boundary(&mut self) -> Option<Value> {
        let round = self.var("CurRound");
        let boundary = self.lookup(round, Value::str("RoundBoundary"))?;
        let shared = (0..64).map_while(|i| self.spot_volume(i)).any(|s| s.lua_eq(&boundary));
        (!shared).then_some(boundary)
    }

    pub(crate) fn path_end_volume(&mut self) -> Option<Value> {
        let round = self.var("CurRound");
        self.lookup(round, Value::str("PathEndVolume"))
    }

    /// `v[key]` on a table or a challenge table row / list (the host's reader).
    fn lookup(&mut self, v: Value, key: Value) -> Option<Value> {
        use skate_core::challenges::graph_vm::interp::Host;
        let out = match v {
            Value::Table(t) => self.runner.heap.get(t, &key).ok()?,
            Value::Userdata(u) => self.host.index(u, &key, &mut self.runner.heap).ok()?,
            _ => return None,
        };
        (!matches!(out, Value::Nil)).then_some(out)
    }

    /// Competitors (setup_code@100-171: the row's Competitors + 1 offline).
    pub(crate) fn competitors(&self) -> usize {
        self.num("NumCompetitors").map_or(0, |n| n.max(0.0) as usize)
    }

    /// Posts `message` (a handler name of the graph) with `fields`.
    pub(crate) fn post(&mut self, message: &str, fields: &[(&str, Value)], errors: &mut Vec<VmError>) {
        let id = self.graph.states.iter().flat_map(|s| &s.handlers).find(|h| h.name == message).map(|h| h.message_id);
        if let Some(id) = id {
            errors.extend(self.runner.post(&self.graph, &mut self.host, id, fields));
        }
    }

    /// `Competitor[i].field` for every competitor.
    fn competitor_field(&self, field: &str) -> Vec<f32> {
        (1..=self.competitors()).map(|i| match self.index("Competitor", i as f32) {
            Value::Table(t) => self.runner.heap.get_field(t, field).ok().and_then(|v| v.to_number()).unwrap_or(0.0),
            _ => 0.0,
        }).collect()
    }

    fn finish(&mut self, errors: Vec<VmError>) -> Step {
        let state = self.state().to_string();
        let state = state.as_str();
        let raw = self.host.drain();
        let presentations = raw.iter().filter(|c| c.native == "ChallengePresentation.StartPresentation")
            .map(|c| nums(&c.args).first().map_or(Value::Nil, |n| Value::Num(*n))).collect();
        // An effect with a length (cleanup_round's FadeOut 0.3 s @164) finishes after it; the rest at once.
        let mut effects = Vec::new();
        for c in raw.iter().filter(|c| c.native == "Effects.StartEffect") {
            match nums(&c.args)[..] {
                [e, length, ..] if length > 0.0 => self.fading.push((e, skate_core::challenges::timers::Timers::ticks(length))),
                [e, ..] => effects.push(e),
                [] => {}
            }
        }
        self.fold.round = self.num("CurRoundNum").unwrap_or(0.0).max(0.0) as usize;
        // CurSoloRun is only reset by a SoloRun round's setup (setup_round@371-372).
        self.fold.run = if self.var("SoloRun").truthy() { self.num("CurSoloRun").map_or(1, |r| r.max(1.0) as u32) } else { 1 };
        self.fold.round_scores = self.competitor_field("roundScore");
        self.fold.totals = self.competitor_field("totalScore").into_iter().map(|t| t.max(0.0) as u32).collect();
        self.fold.team_intro_ticks = self.num("TeamIntroductionTimerID")
            .and_then(|id| self.host.timers.remaining(TimerId(id as u32))).unwrap_or(0);
        let out = self.fold.translate(&raw, state);
        Step { out, errors, log: self.host.drain_log(), presentations, effects }
    }

    /// initial, setup_code, then setup_code.hudloaded with the HUD loaded at once (the HUD group is ours).
    pub(crate) fn start(&mut self) -> Step {
        let mut errors = self.runner.start(&self.graph, &mut self.host, INITIAL);
        self.post("hudloaded", &[("GroupHash", Value::Num(GROUP_HASH))], &mut errors);
        self.finish(errors)
    }

    pub(crate) fn tick(&mut self) -> Step {
        let mut errors = Vec::new();
        for id in self.host.tick() {
            self.post("timerexpired", &[("TimerID", Value::Num(id.0 as f32))], &mut errors);
        }
        // After the timers: a timer the finished effect starts runs from the next update.
        for f in &mut self.fading {
            f.1 -= 1;
        }
        let done: Vec<f32> = self.fading.iter().filter(|f| f.1 <= 0).map(|f| f.0).collect();
        self.fading.retain(|f| f.1 > 0);
        for e in done {
            self.post("effectfinished", &[("Effect", Value::Num(e))], &mut errors);
        }
        self.finish(errors)
    }

    pub(crate) fn message(&mut self, message: &str, fields: &[(&str, Value)]) -> Step {
        let mut errors = Vec::new();
        self.post(message, fields, &mut errors);
        self.finish(errors)
    }

    /// The host's answers to what a step waits on: presentations, effects, and the waits of the state it entered
    /// (the asset load and every competitor created, the characters NIS, the round's hulls and teleports, the
    /// highlight reel and photo screens, which contests have no host step for).
    fn waits(&mut self, s: &Step, queue: &mut Vec<(&'static str, Vec<(&'static str, Value)>)>) {
        for p in &s.presentations {
            queue.push(("presentationeventgroupfinished", vec![("ChallengePresentationGroup", p.clone())]));
        }
        for e in &s.effects {
            queue.push(("effectfinished", vec![("Effect", Value::Num(*e))]));
        }
        // A SoloRun's next run (timerexpired@427): the host's TeleportToStart finishes at once.
        if self.state() == "run_round" && s.out.twins.iter().any(|c| matches!(c, Command::TeleportToStart { .. })) {
            queue.push(("teleporttransitionfinished", vec![("PlayerID", Value::Num(0.0))]));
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
            "nis_with_characters" => queue.push(("nischallengenotify", Vec::new())),
            "setup_round" => {
                for _ in 0..self.num("RoundHullsNeeded").unwrap_or(0.0) as usize {
                    queue.push(("additionalhullloadcomplete", vec![("ActivityKey", key.clone())]));
                }
                for id in 0..n {
                    queue.push(("skaterteleportcomplete", vec![("PlayerID", Value::Num(id as f32))]));
                }
            }
            "highlight" => queue.push(("highlightreelcomplete", Vec::new())),
            "photo" => queue.push(("hudcontinue", Vec::new())),
            _ => {}
        }
    }

    /// Runs the graph on to a state the port has (the countdown, a round, the results, the end options, complete),
    /// answering every wait and running the timers of the states between at once: the port has no step for the
    /// intro, the asset load, setup_challenge, setup_round's 0.5 s LoadDelay, the round intro or the 1.5 s PostNIS
    /// timer (the host's intro and course hold wait in front of the port's start).
    fn settle(&mut self, mut step: Step) -> Step {
        let mut queue = Vec::new();
        self.waits(&step, &mut queue);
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
            step.out.twins.extend(next.out.twins);
            step.out.extras.extend(next.out.extras);
            step.errors.extend(next.errors);
            step.log.extend(next.log);
        }
        step
    }

    /// The driver's steps: the port's start / events / updates, settled.
    pub(crate) fn run_start(&mut self) -> Step {
        let s = self.start();
        self.settle(s)
    }

    pub(crate) fn run_tick(&mut self) -> Step {
        let s = self.tick();
        self.settle(s)
    }

    pub(crate) fn handle(&mut self, event: Event) -> Step {
        let s = match event {
            // The host posts a line already through its gates (contest_run::gate_line): the graph's trick type and flip
            // gates (sequencecomplete@17-206) get a line that passes them.
            Event::Score { competitor, points } => {
                {
                    let mut a = self.contest.lock().unwrap();
                    a.trick_types = (0..64).map(|t| (t, 1)).collect();
                    a.air.flips = 1;
                    a.in_sequence = false;
                }
                self.message("sequencecomplete", &[("PlayerID", Value::Num(competitor as f32)),
                    ("SequenceScore", Value::Num(points)), ("Wipedout", Value::Bool(false)), ("UsedSessionMarker", Value::Bool(false))])
            }
            Event::Continue if self.state() == "end_options" && self.fold.outro => {
                self.fold.outro = false;
                self.message("nischallengenotify", &[])
            }
            Event::Continue => self.message("hudcontinue", &[]),
            Event::Retry => self.message("hudretry", &[]),
            Event::RestartChallenge => self.message("restartchallenge", &[]),
            Event::Abandon => self.message("abandonchallenge", &[]),
            // aircompleted@13-15 / grindcompleted@10-12 compare Wipedout with 0.0. The host gated the move; a gated one
            // reaches the graph as a zero measure (the graph sees no boundary volume).
            Event::Air { competitor, points, air } => {
                self.contest.lock().unwrap().air = if points > 0.0 { air } else { Default::default() };
                self.message("aircompleted", &[("PlayerID", Value::Num(competitor as f32)), ("Wipedout", Value::Num(0.0)),
                    ("UsedSessionMarker", Value::Bool(false))])
            }
            Event::Grind { competitor, points, .. } => self.message("grindcompleted", &[("PlayerID", Value::Num(competitor as f32)),
                ("Wipedout", Value::Num(0.0)), ("UsedSessionMarker", Value::Bool(false)), ("GrindLength", Value::Num(points))]),
            // run_round.triggerentercollision@195-366: the player in CurRound.PathEndVolume ends a TimedRunSingle round.
            Event::PathEnd => match self.path_end_volume() {
                Some(volume) => self.message("triggerentercollision", &[("PlayerID", Value::Num(0.0)), ("VolumeID", volume)]),
                None => Step::default(),
            },
            // run_round.triggerenter/exitcollision @60-133 / @50-112: the graph's own spot volume gates.
            Event::SpotVolume { competitor, index, inside } => match self.spot_volume(index) {
                Some(volume) => self.message(if inside { "triggerentercollision" } else { "triggerexitcollision" },
                    &[("PlayerID", Value::Num(competitor as f32)), ("VolumeID", volume)]),
                None => Step::default(),
            },
            Event::SequenceBegin { competitor } => self.message("sequencebegin", &[("PlayerID", Value::Num(competitor as f32))]),
            Event::Wipeout { competitor } => self.message("wipeout", &[("PlayerID", Value::Num(competitor as f32))]),
            Event::WipeoutOver { competitor } => {
                self.fold.bail_over = true;
                let s = self.message("wipeoutover", &[("PlayerID", Value::Num(competitor as f32))]);
                self.fold.bail_over = false;
                s
            }
            // run_round.triggerexit/entercollision@11-44 / @8-54 with CurRound.RoundBoundary. A boundary that is also one of
            // the round's spot volumes (vert_indu_03 round 2) reaches the graph with that SpotVolume event.
            Event::Boundary { competitor, inside } => match self.round_boundary() {
                Some(volume) => self.message(if inside { "triggerentercollision" } else { "triggerexitcollision" },
                    &[("PlayerID", Value::Num(competitor as f32)), ("VolumeID", volume)]),
                None => Step::default(),
            },
        };
        self.settle(s)
    }
}

/// The states the port has a step for; the graph's others are settled at once.
const LIVE: &[&str] = &["countdown", "run_round", "results_screen", "cleanup_round", "end_options", "complete"];

/// Why a contest stays on the hand port with Graph Challenges on: the driver posts the host's gated lines, airs and
/// grinds as sequencecomplete / aircompleted / grindcompleted (spot volumes, line starts and the path end as their
/// trigger / sequencebegin messages, SoloRun rolls from the port). Run type 5 has no eRunType name, and every RunType
/// test of the graph is an EQ with a named value, so it runs as a normal round. Not translated yet: SoloRunCycle (2) and
/// TimedRunMulti (4) rounds (the start locator cycle) and Speed rounds (its handler is not ported in the host). Team rows
/// run on the graph (single player teams: setup_code@432-478, the team banner and intro timer: countdown@0-30).
pub(crate) fn port_only(c: &crate::contest_host::Contest) -> Option<&'static str> {
    use skate_core::challenges::contest_run::{air_contest, uses_sequence, variant};
    // A TimedRunMulti round (4) without a PathEndVolume never cycles start slots (triggerentercollision@195), and its
    // bail put back lands the player on slot 0 (wipeoutover@73-88): a normal round for the port (street_dwtn_02).
    if c.rounds.iter().any(|r| !matches!(r.run_type, 0 | 1 | 3 | 5) && !(r.run_type == 4 && r.path_end_volume.is_none())) {
        Some("SoloRunCycle / TimedRunMulti round")
    } else if c.rounds.iter().any(|r| !(uses_sequence(r.variant) || air_contest(r.variant) || r.variant == variant::GRIND_LENGTH)) {
        Some("Speed (or unknown variant) round")
    } else if c.demo && !c.rounds.iter().any(|r| r.demo_sponsors) {
        Some("demo without sponsor riders (the graph spawns the row's riders, the host none)")
    } else {
        None
    }
}

/// What contest_host.rs drives: the hand port, plus the graph while the opt-in is on (port alongside on the same
/// events, the graph's commands carried out, the port takes over on a VM error).
pub(crate) struct ContestDriver {
    pub(crate) port: ContestRun,
    graph: Option<Box<GraphContest>>,
    id: String,
    diverged: bool,
}

/// The host's queries (round, scores, totals, teams) read the port, which saw the same events.
impl std::ops::Deref for ContestDriver {
    type Target = ContestRun;
    fn deref(&self) -> &ContestRun {
        &self.port
    }
}

impl ContestDriver {
    pub(crate) fn port(id: &str, port: ContestRun) -> ContestDriver {
        ContestDriver { port, graph: None, id: id.to_string(), diverged: false }
    }

    pub(crate) fn with_graph(id: &str, port: ContestRun, graph: GraphContest) -> ContestDriver {
        ContestDriver { port, graph: Some(Box::new(graph)), id: id.to_string(), diverged: false }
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

    pub(crate) fn start(&mut self) -> Vec<Command> {
        let port = self.port.start();
        self.pick(port, GraphContest::run_start, "start")
    }

    pub(crate) fn handle(&mut self, event: Event) -> Vec<Command> {
        let port = self.port.handle(event.clone());
        self.pick(port, |g| g.handle(event), "event")
    }

    pub(crate) fn tick(&mut self) -> Vec<Command> {
        let port = self.port.tick();
        self.pick(port, GraphContest::run_tick, "tick")
    }

    fn pick(&mut self, port: Vec<Command>, step: impl FnOnce(&mut GraphContest) -> Step, what: &str) -> Vec<Command> {
        let Some(g) = self.graph.as_mut() else { return port };
        g.host_rolls(&self.port);
        let s = step(g);
        if let Some(e) = s.errors.first() {
            bevy::log::warn!("SKATE_GRAPH_CONTEST {} stopped, back to the hand port: state {} {what}: {e} ({})", self.id, g.state(), s.log.join("; "));
            self.graph = None;
            return port;
        }
        if s.out.twins != port && !self.diverged {
            self.diverged = true;
            bevy::log::info!("SKATE_GRAPH_CONTEST {} {what} differs from the hand port (logged once): graph [{}] {:?}, port [{:?}] {:?}",
                self.id, g.state(), s.out.twins, self.port.state(), port);
        }
        s.out.twins
    }
}
