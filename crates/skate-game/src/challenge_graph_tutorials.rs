//! The Skate 101 tutorials on retail's own graph `tutorials` (opt-in Graph Challenges, `SKATE_GRAPH_CHALLENGES=1`; doc
//! 42 "Tutorials on the retail graph"). The pattern of challenge_graph_ots.rs: own the spot's natives table plus the 16
//! the tutorials add (research b1175 section 1), the recorded calls translated to the hand port's `tutorial::Command`s
//! so tutorial_run.rs carries them out the same way either way.
use std::sync::{Arc, Mutex};

use skate_core::challenges::graph_vm::runner::{Graph, Runner, INITIAL};
use skate_core::challenges::graph_vm::value::Value;
use skate_core::challenges::graph_vm::VmError;
use skate_core::challenges::tutorial::{Command, Event, Hud, Presentation, Tutorial};
use skate_core::challenges::Completion;

use crate::challenge_graph_host::{GraphCommand, GraphHost, NativeRegistry};
use crate::challenge_graph_ots::{last_bool, nums, register, register_table, show, Answer, Answers, Kind, GROUP_HASH};
use crate::challenge_table::TableReader;

pub(crate) const GRAPH: &str = "tutorials";

/// The natives `tutorials` calls that own the spot's table does not have (b1175 section 1).
const NATIVES: &[(&str, Kind)] = &[
    ("AI.SkaterDistanceFromLocation", Kind::Answer(Answer::Distance)),
    ("Challenge.OpenLoadingScreen", Kind::Request),
    ("ChallengeAsset.ActivateChallengeAssetLoadScreen", Kind::Request),
    ("ChallengeAsset.DeactivateChallengeAssetLoadScreen", Kind::Request),
    ("ChallengePresentation.RemoveAllPresentationGroups", Kind::Request),
    ("ChallengeSpeech.PlayNPCSpeechUsingAttribute", Kind::Request),
    ("FrontEnd.OpenContinueRetryDialog", Kind::Request),
    ("FrontEnd.SetEndChallengeOption", Kind::Request),
    ("FrontEnd.Results_SetNumPlayers", Kind::Request),
    ("HUD2.SetManualMeterEnabled", Kind::Request),
    ("HUD2.SetTrickAnalyzerEnabled", Kind::Request),
    ("Objectives.ActivateChallengeStartObjectives", Kind::Request),
    ("Objectives.MakeObjectives", Kind::MakeObjectives),
    ("Objectives.ResetObjective", Kind::Request),
    ("Progression.UnlockFromPresentation", Kind::Request),
    ("VisualIndicators.RemoveIndicator", Kind::Request),
];

/// One step's commands: the port's twins, and the graph-only calls (as text).
#[derive(Default)]
pub(crate) struct Translated {
    pub(crate) twins: Vec<Command>,
    pub(crate) extras: Vec<String>,
}

/// intro_pres creates the three groups in this order: outro, intro, restart (b858 section 1).
const GROUP_ORDER: [Presentation; 3] = [Presentation::Outro, Presentation::Intro, Presentation::Restart];

fn presentation(groups: &[u32], handle: f32) -> Option<Presentation> {
    groups.iter().position(|h| *h as f32 == handle).and_then(|i| GROUP_ORDER.get(i).copied())
}

pub(crate) fn translate(cmds: &[GraphCommand], groups: &mut Vec<u32>) -> Translated {
    let mut t = Translated::default();
    for c in cmds {
        let n = nums(&c.args);
        let twin = match c.native.as_str() {
            "Pause.DisablePauseMenuAndBackpack" => Some(Command::PauseMenu(false)),
            "Pause.EnablePauseMenuAndBackpack" => Some(Command::PauseMenu(true)),
            "HUD2.CreateGroup" => Some(Command::CreateHud),
            "Objectives.MakeObjectives" => Some(Command::MakeObjectives),
            "Objectives.SetEvaluationStatus" => last_bool(&c.args).map(Command::Evaluation),
            "ChallengePresentation.AddPresentationGroup" => {
                groups.extend(c.handle);
                None
            }
            "ChallengePresentation.StartPresentation" => {
                n.first().and_then(|h| presentation(groups, *h)).map(Command::StartPresentation)
            }
            "HOM.EnableHOMVisuals" => last_bool(&c.args).map(Command::HomVisuals),
            "ChallengeAsset.ActivateChallengeAssetLoadScreen" => Some(Command::LoadAssets),
            // Remove then add per indicator; the port has one command for the list.
            "VisualIndicators.AddIndicator" => {
                if t.twins.last() == Some(&Command::AddIndicators) {
                    continue;
                }
                Some(Command::AddIndicators)
            }
            "AI.RepositionAI" => Some(Command::Reposition { offboard: last_bool(&c.args).unwrap_or(false) }),
            "Challenge.CloseLoadingScreen" => Some(Command::CloseLoadingScreen),
            "Challenge.OpenLoadingScreen" => Some(Command::OpenLoadingScreen),
            "HUD2.Show" => {
                let hud = match n.first().map(|x| *x as i32) {
                    Some(5) => Some(Hud::Objective),
                    Some(24) => Some(Hud::OwnedIt),
                    _ => None,
                };
                hud.zip(last_bool(&c.args)).map(|(h, on)| Command::ShowHud(h, on))
            }
            "Objectives.ResetObjectives" => Some(Command::ResetObjectives),
            "Objectives.ActivateChallengeStartObjectives" => Some(Command::ActivateStartObjectives),
            // (group, index, true, false)
            "Objectives.ResetObjective" => n.get(1).map(|i| Command::ResetObjective(*i as usize)),
            "Effects.StartEffect" => n.last().map(|s| Command::FadeIn { seconds: *s }),
            "Challenge.NotifyChallengeRunning" => Some(Command::NotifyRunning),
            "Progression.LockForPresentation" => Some(Command::LockProgressionPresentation(true)),
            "Progression.UnlockFromPresentation" => Some(Command::LockProgressionPresentation(false)),
            "FrontEnd.OpenContinueRetryDialog" => Some(Command::OpenEndOptions),
            // complete: the rest of its cleanup calls (analyzer, meter, indicators, groups) are graph-only lines.
            "HUD2.DeleteGroup" => Some(Command::Cleanup),
            "Challenge.CompleteChallenge" => match n.first().map(|x| *x as i32) {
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

#[derive(Default)]
pub(crate) struct Step {
    pub(crate) out: Translated,
    pub(crate) errors: Vec<VmError>,
    pub(crate) log: Vec<String>,
}

/// One tutorial run on the graph VM.
pub(crate) struct GraphTutorial {
    graph: Arc<Graph>,
    pub(crate) runner: Runner,
    pub(crate) host: GraphHost<'static>,
    pub(crate) answers: Arc<Mutex<Answers>>,
    groups: Vec<u32>,
}

impl GraphTutorial {
    /// A run over a prepared runner (r0 already set): own the spot's natives and `NATIVES` go over `natives`.
    pub(crate) fn new(
        graph: Arc<Graph>,
        mut natives: NativeRegistry,
        mut runner: Runner,
        reader: Option<TableReader<'static>>,
        local_player: f32,
    ) -> Result<GraphTutorial, VmError> {
        let answers = Arc::new(Mutex::new(Answers::default()));
        register(&mut natives, &answers);
        register_table(&mut natives, &answers, NATIVES);
        let mut host = GraphHost::new(natives, reader);
        host.state.local_player_id = local_player;
        // Not loaded yet: asset_load opens the load screen (the port's LoadAssets), answered by AssetLoadComplete.
        host.state.asset_load_complete = false;
        host.install(&mut runner.heap)?;
        Ok(GraphTutorial { graph, runner, host, answers, groups: Vec::new() })
    }

    /// A run with r0 = the tutorial's provider row from the challenge table.
    pub(crate) fn for_challenge(id: &str, data: &crate::challenge_graph_runtime::Loaded) -> Result<GraphTutorial, String> {
        let provider = data.table.provider(id).ok_or_else(|| format!("{id}: not in the challenge table"))?;
        if data.table.state_graph(provider) != Some(data.graph_key) {
            return Err(format!("{id}: its StateGraph is not {GRAPH}"));
        }
        let runner = Runner::with_provider(provider).map_err(|e| format!("{id}: {e}"))?;
        let reader = TableReader::shared(data.table.clone());
        let local = crate::challenge_graph_runtime::LOCAL_PLAYER;
        GraphTutorial::new(data.graph.clone(), data.natives.clone(), runner, Some(reader), local)
            .map_err(|e| format!("{id}: {e}"))
    }

    pub(crate) fn state(&self) -> &str {
        self.runner.current.as_deref().unwrap_or("")
    }

    pub(crate) fn set_distance(&mut self, metres: f32) {
        self.answers.lock().unwrap().distance = metres;
    }

    fn post(&mut self, message: &str, fields: &[(&str, Value)], errors: &mut Vec<VmError>) {
        let id = self.graph.states.iter().flat_map(|s| &s.handlers).find(|h| h.name == message).map(|h| h.message_id);
        if let Some(id) = id {
            errors.extend(self.runner.post(&self.graph, &mut self.host, id, fields));
        }
    }

    fn finish(&mut self, errors: Vec<VmError>) -> Step {
        let raw = self.host.drain();
        Step { out: translate(&raw, &mut self.groups), errors, log: self.host.drain_log() }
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
        match event {
            Event::HudLoaded => self.post("hudloaded", &[("GroupHash", Value::Num(GROUP_HASH))], &mut errors),
            Event::PresentationFinished(p) => {
                let i = GROUP_ORDER.iter().position(|g| *g == p).unwrap_or(usize::MAX);
                let h = self.groups.get(i).map_or(Value::Nil, |h| Value::Num(*h as f32));
                self.post("presentationeventgroupfinished", &[("ChallengePresentationGroup", h)], &mut errors)
            }
            Event::AssetLoadComplete => self.post("challengeassetloadcomplete", &[], &mut errors),
            Event::TeleportFinished => self.post("teleporttransitionfinished", &[player], &mut errors),
            Event::AllObjectivesComplete => self.post("allobjectivecomplete", &[group], &mut errors),
            Event::ObjectiveFailed { objective, row } => {
                let fields = [group, ("ObjectiveIndex", Value::Num(objective as f32)), ("FailedIndex", Value::Num(row as f32))];
                self.post("objectivefailed", &fields, &mut errors)
            }
            Event::HudContinue => self.post("hudcontinue", &[], &mut errors),
            Event::HudRetry => self.post("hudretry", &[], &mut errors),
            Event::Abandon => self.post("abandonchallenge", &[], &mut errors),
            Event::RestartChallenge => self.post("restartchallenge", &[], &mut errors),
        }
        self.finish(errors)
    }
}

/// What tutorial_run.rs drives: the hand port, plus the graph while the opt-in is on (port alongside on the same
/// events, the graph's commands carried out, the port takes over on a VM error).
pub(crate) struct TutorialDriver {
    pub(crate) port: Tutorial,
    graph: Option<Box<GraphTutorial>>,
    id: String,
    diverged: bool,
}

impl TutorialDriver {
    pub(crate) fn port(id: &str, port: Tutorial) -> TutorialDriver {
        TutorialDriver { port, graph: None, id: id.to_string(), diverged: false }
    }

    pub(crate) fn with_graph(id: &str, port: Tutorial, graph: GraphTutorial) -> TutorialDriver {
        TutorialDriver { port, graph: Some(Box::new(graph)), id: id.to_string(), diverged: false }
    }

    pub(crate) fn on_graph(&self) -> bool {
        self.graph.is_some()
    }

    pub(crate) fn set_distance(&mut self, metres: f32) {
        self.port.set_distance(metres);
        if let Some(g) = self.graph.as_mut() {
            g.set_distance(metres);
        }
    }

    pub(crate) fn start(&mut self) -> Vec<Command> {
        let port = self.port.start();
        self.pick(port, GraphTutorial::start, "start")
    }

    pub(crate) fn handle(&mut self, event: Event) -> Vec<Command> {
        let port = self.port.handle(event);
        self.pick(port, |g| g.handle(event), "event")
    }

    pub(crate) fn tick(&mut self) -> Vec<Command> {
        let port = self.port.tick();
        self.pick(port, GraphTutorial::tick, "tick")
    }

    fn pick(&mut self, port: Vec<Command>, step: impl FnOnce(&mut GraphTutorial) -> Step, what: &str) -> Vec<Command> {
        let Some(g) = self.graph.as_mut() else { return port };
        let s = step(g);
        if let Some(e) = s.errors.first() {
            bevy::log::warn!(
                "SKATE_GRAPH_TUTORIAL {} stopped, back to the hand port: {GRAPH} state {} {what}: {e} ({})",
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
                "SKATE_GRAPH_TUTORIAL {} {what} differs from the hand port (logged once): graph [{}] {:?}, port [{:?}] {:?}",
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::challenge_graph_host::Arg;

    fn cmd(native: &str, args: Vec<Arg>, handle: Option<u32>) -> GraphCommand {
        GraphCommand { native: native.into(), args, handle }
    }

    #[test]
    fn calls_translate_to_the_port_commands() {
        let mut groups = Vec::new();
        let raw = vec![
            cmd("ChallengePresentation.AddPresentationGroup", vec![Arg::Table(1)], Some(4)),
            cmd("ChallengePresentation.AddPresentationGroup", vec![Arg::Table(1)], Some(5)),
            cmd("ChallengePresentation.AddPresentationGroup", vec![Arg::Table(1)], Some(6)),
            cmd("ChallengePresentation.StartPresentation", vec![Arg::Num(5.0)], None),
            cmd("VisualIndicators.RemoveIndicator", vec![Arg::Num(1.0), Arg::Table(2)], None),
            cmd("VisualIndicators.AddIndicator", vec![Arg::Num(1.0), Arg::Table(2)], None),
            cmd("VisualIndicators.RemoveIndicator", vec![Arg::Num(1.0), Arg::Table(3)], None),
            cmd("VisualIndicators.AddIndicator", vec![Arg::Num(1.0), Arg::Table(3)], None),
            cmd("HUD2.Show", vec![Arg::Str("tut".into()), Arg::Num(24.0), Arg::Bool(true)], None),
            cmd("Objectives.ResetObjective", vec![Arg::Num(7.0), Arg::Num(2.0), Arg::Bool(true), Arg::Bool(false)], None),
            cmd("Challenge.CompleteChallenge", vec![Arg::Table(1), Arg::Num(1.0), Arg::Bool(true)], None),
        ];
        let t = translate(&raw, &mut groups);
        assert_eq!(t.twins, [
            Command::StartPresentation(Presentation::Intro),
            Command::AddIndicators,
            Command::ShowHud(Hud::OwnedIt, true),
            Command::ResetObjective(2),
            Command::Complete(Completion::Owned),
        ]);
        assert_eq!(t.extras.len(), 5, "{:?}", t.extras);
    }
}
