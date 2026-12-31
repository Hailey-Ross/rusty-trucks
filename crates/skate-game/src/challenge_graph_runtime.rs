//! The retail `teleport` state graph driving the teleporters in play (opt-in Graph Teleporters, `SKATE_GRAPH_TELEPORT=1`;
//! doc 42 "Challenge state graphs as data"). One runner per teleporter on the map whose challenge row names the graph;
//! game events go in as graph messages, the graph's engine requests come out as `Action`s. teleporters.rs keeps
//! drawing the prompt and placing the skater, so the arrival (near / far) is the same code either way.
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use skate_core::challenges::graph_vm::runner::{Graph, Runner, INITIAL};
use skate_core::challenges::graph_vm::value::{UserdataKind, Value};
use skate_data::attrib_hash::hash;

use crate::challenge_graph_host::{
    Arg, GraphCommand, GraphHost, NativeRegistry, ASSET_LOAD_COMPLETE, HUD_NO, HUD_POPUP_OPTION, HUD_YES,
    TELEPORTER_SIGNUP, TIMER_EXPIRED, TRIGGER_ENTER, TRIGGER_EXIT,
};
use crate::challenge_graphs::GraphLibrary;
use crate::challenge_table::{ChallengeTable, TableReader};
use crate::teleporters::{Teleporter, TeleporterUsed, Teleporters};

pub(crate) const GRAPH: &str = "teleport";
/// The popup callback id of a graph teleporter's confirm.
pub(crate) const POPUP_CALLBACK: &str = "engine:teleporter-graph";
/// `Online.GetLocalPlayerID` offline: the one local skater (ours; retail's offline value not checked).
pub(crate) const LOCAL_PLAYER: f32 = 1.0;
/// Messages one step may chain (a re-armed volume posting enter again, an auto-answered popup).
const MAX_CHAIN: usize = 16;

/// A game event for one runner (serializable: the authority posts, peers replay).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Input {
    /// One challenge timer tick (the fixed step).
    Tick,
    Enter,
    Exit,
    SignUp,
    AssetsLoaded,
    Yes,
    No,
    Option(i32),
}

/// What a graph command asks of the game.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Action {
    Prompt(bool),
    /// Popup.ShowYesNoPopup (`list` false) or FrontEnd.ShowGenericAttributePopup (`list` true).
    Confirm { list: bool },
    /// Teleport.ToWorldFileLocation: the exit's index in TeleportExitLocation and its locator name.
    Teleport { exit: usize, locator: Option<String> },
    /// Trigger.ResetTriggerVolumeState: a skater still inside gets a fresh enter.
    RearmVolume,
    /// Requests the game already covers without the graph (the indicator from visual_indicators.rs, the prompt HUD
    /// from teleporters.rs): logged, nothing else.
    Covered(String),
    Unhandled(String),
}

/// One graph command as an action; `reader` resolves the exit userdata.
pub(crate) fn map_command(cmd: &GraphCommand, reader: Option<&TableReader>) -> Action {
    match cmd.native.as_str() {
        "HUD2.ShowTeleportHUD" => Action::Prompt(cmd.args.get(1) == Some(&Arg::Bool(true))),
        "Popup.ShowYesNoPopup" => Action::Confirm { list: false },
        "FrontEnd.ShowGenericAttributePopup" => Action::Confirm { list: true },
        "Teleport.ToWorldFileLocation" => {
            let exit = match cmd.args.get(1) {
                Some(Arg::Userdata { kind, handle }) if *kind == UserdataKind::Light as u8 => reader
                    .and_then(|r| r.light_index(*handle).map(|i| (i, r.world_location(*handle).and_then(|(_, n)| n)))),
                _ => None,
            };
            match exit {
                Some((exit, locator)) => Action::Teleport { exit, locator },
                None => Action::Unhandled(format!("{} {:?}", cmd.native, cmd.args)),
            }
        }
        "Trigger.ResetTriggerVolumeState" => Action::RearmVolume,
        "VisualIndicators.CreateGroup" | "VisualIndicators.AddLocationIndicator" | "HUD2.SetupTeleportHUD" => {
            Action::Covered(cmd.native.clone())
        }
        other => Action::Unhandled(other.to_string()),
    }
}

/// A popup choice as the graph's answer, read like teleporters.rs `chosen_exit`: one exit = No / Yes (index 1 =
/// Yes), several = the option; cancel or an option past the exits = No.
pub(crate) fn answer(exits: usize, choice: i32) -> Input {
    match (exits, choice) {
        (1, 1) => Input::Yes,
        (n, i) if n > 1 && usize::try_from(i).is_ok_and(|i| i < n) => Input::Option(i),
        _ => Input::No,
    }
}

/// One teleporter's runner.
pub(crate) struct TeleportRun {
    pub(crate) id: String,
    graph: Arc<Graph>,
    runner: Runner,
    host: GraphHost<'static>,
    trigger: u64,
    pub(crate) inside: bool,
    /// The confirm popup is up (`Some(list)`).
    pub(crate) confirm: Option<bool>,
}

impl TeleportRun {
    /// Starts the graph (`initial`) with r0 = the challenge's provider row and `vars.kActivityID` = the challenge id
    /// (the key teleporters.rs uses), then posts this activity's asset load (the teleporters are armed with the map).
    pub(crate) fn start(
        id: &str,
        graph: Arc<Graph>,
        natives: NativeRegistry,
        table: Arc<ChallengeTable>,
        trigger: u64,
        inside: bool,
        stage_ready: bool,
    ) -> Result<(TeleportRun, Vec<Action>), String> {
        let provider = table.provider(id).ok_or_else(|| format!("{id}: not in the challenge table"))?;
        let mut runner = Runner::with_provider(provider).map_err(|e| format!("{id}: {e}"))?;
        let mut host = GraphHost::new(natives, Some(TableReader::shared(table)));
        host.state.local_player_id = LOCAL_PLAYER;
        host.state.asset_load_complete = true;
        host.install(&mut runner.heap).map_err(|e| format!("{id}: {e}"))?;
        let Value::Table(vars) = runner.vars.clone() else { return Err(format!("{id}: vars is not a table")) };
        runner.heap.set_field(vars, "kActivityID", Value::str(id)).map_err(|e| format!("{id}: {e}"))?;
        let mut run = TeleportRun { id: id.to_string(), graph, runner, host, trigger, inside, confirm: None };
        let errors = run.runner.start(&run.graph, &mut run.host, INITIAL);
        let mut actions = run.finish(errors)?;
        actions.extend(run.step(Input::AssetsLoaded, stage_ready)?);
        Ok((run, actions))
    }

    pub(crate) fn state(&self) -> &str {
        self.runner.current.as_deref().unwrap_or("")
    }

    /// Posts `input` and what it chains; Err = a VM error (graph, state, handler), the runner should stop.
    pub(crate) fn step(&mut self, input: Input, stage_ready: bool) -> Result<Vec<Action>, String> {
        let mut out = Vec::new();
        let mut queue = vec![input];
        for _ in 0..MAX_CHAIN {
            let Some(input) = queue.pop() else { return Ok(out) };
            let actions = self.post(&input)?;
            for a in &actions {
                match a {
                    Action::RearmVolume if self.inside => queue.push(Input::Enter),
                    Action::Confirm { list } if !stage_ready => queue.push(if *list { Input::Option(0) } else { Input::Yes }),
                    Action::Confirm { list } => self.confirm = Some(*list),
                    _ => {}
                }
            }
            out.extend(actions);
        }
        Err(format!("{} {GRAPH}/{}: more than {MAX_CHAIN} chained messages", self.id, self.state()))
    }

    fn post(&mut self, input: &Input) -> Result<Vec<Action>, String> {
        let key = Value::str(&self.id);
        let (id, fields): (u32, Vec<(&str, Value)>) = match input {
            Input::Tick => {
                let mut errors = Vec::new();
                for timer in self.host.tick() {
                    let fields = [("TimerID", Value::Num(timer.0 as f32))];
                    errors.extend(self.runner.post(&self.graph, &mut self.host, TIMER_EXPIRED, &fields));
                }
                return self.finish(errors);
            }
            Input::Enter | Input::Exit => {
                let volume = self.runner.heap.new_userdata(UserdataKind::UInt64, self.trigger);
                let id = if *input == Input::Enter { TRIGGER_ENTER } else { TRIGGER_EXIT };
                (id, vec![("PlayerID", Value::Num(LOCAL_PLAYER)), ("VolumeID", volume)])
            }
            Input::SignUp => (TELEPORTER_SIGNUP, vec![("ActivityKey", key)]),
            Input::AssetsLoaded => (ASSET_LOAD_COMPLETE, vec![("ActivityKey", key)]),
            Input::Yes => (HUD_YES, Vec::new()),
            Input::No => (HUD_NO, Vec::new()),
            Input::Option(i) => (HUD_POPUP_OPTION, vec![("OptionIndex", Value::Num(*i as f32))]),
        };
        let errors = self.runner.post(&self.graph, &mut self.host, id, &fields);
        self.finish(errors)
    }

    fn finish(&mut self, errors: Vec<skate_core::challenges::graph_vm::VmError>) -> Result<Vec<Action>, String> {
        let log = self.host.drain_log();
        if let Some(e) = errors.first() {
            return Err(format!("{} {GRAPH} state {}: {e} ({})", self.id, self.state(), log.join("; ")));
        }
        let commands = self.host.drain();
        let reader = self.host.reader();
        Ok(commands.iter().map(|c| map_command(c, reader)).collect())
    }
}

/// The loaded graph data (once per install; a failed load is logged once).
pub(crate) struct Loaded {
    pub(crate) graph: Arc<Graph>,
    pub(crate) graph_key: u64,
    pub(crate) natives: NativeRegistry,
    pub(crate) table: Arc<ChallengeTable>,
}

/// The running mods' `challenge_graphs` folders in mod id order, and a count that moves with every change.
static MOD_FOLDERS: std::sync::RwLock<(Vec<PathBuf>, u64)> = std::sync::RwLock::new((Vec::new(), 0));

/// The mods or their content changed: runs already started keep their graph, the next ones load again.
pub(crate) fn set_mod_folders(folders: Vec<PathBuf>) {
    let mut m = MOD_FOLDERS.write().unwrap_or_else(|e| e.into_inner());
    if m.0.is_empty() && folders.is_empty() {
        return;
    }
    *m = (folders, m.1 + 1);
}

fn mod_folders() -> (Vec<PathBuf>, u64) {
    MOD_FOLDERS.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// One graph's data for the mods it was loaded with.
#[derive(Default)]
pub(crate) struct GraphCache(Option<(u64, Result<Loaded, String>)>);

impl GraphCache {
    pub(crate) fn get(&mut self, assets: &std::path::Path, graph: &str, tag: &str) -> Option<&Loaded> {
        let revision = mod_folders().1;
        if self.0.as_ref().is_none_or(|(r, _)| *r != revision) {
            let loaded = load_graph(assets, graph);
            if let Err(e) = &loaded {
                warn!("{tag} off, the graph data did not load: {e}");
            }
            self.0 = Some((revision, loaded));
        }
        self.0.as_ref()?.1.as_ref().ok()
    }
}

/// One graph with the challenge table and the retail natives and enums: the disc's, with each mod folder that loads
/// laid over it.
pub(crate) fn load_graph(assets: &std::path::Path, name: &str) -> Result<Loaded, String> {
    let mut folders = vec![GraphLibrary::retail_folder(assets)];
    let mut loaded = load_folders(&folders, name)?;
    for folder in mod_folders().0 {
        folders.push(folder);
        match load_folders(&folders, name) {
            Ok(l) => loaded = l,
            Err(e) => {
                warn!("SKATE_GRAPH mod challenge graphs skipped: {e}");
                folders.pop();
            }
        }
    }
    Ok(loaded)
}

fn load_folders(folders: &[PathBuf], name: &str) -> Result<Loaded, String> {
    let has = |file: &str| folders.iter().filter(|f| f.join(file).is_file()).cloned().collect::<Vec<_>>();
    // A mod may bring graphs, challenge data or both; the disc's folder must have both.
    let retail = folders.first().ok_or("no challenge graph folder")?;
    let (graphs, tables) = (has("index.json"), has(crate::challenge_table::DATA));
    if graphs.first() != Some(retail) || tables.first() != Some(retail) {
        return Err(format!("{}: index.json or {} is missing (Refresh Game Files)", retail.display(), crate::challenge_table::DATA));
    }
    let graph = Arc::new(GraphLibrary::load(&graphs)?.graph(name)?);
    let table = Arc::new(ChallengeTable::load(&tables)?);
    let mut natives = NativeRegistry::retail();
    natives.load_enums(folders)?;
    Ok(Loaded { graph, graph_key: hash(name), natives, table })
}

#[derive(Resource, Default)]
pub(crate) struct GraphTeleporters {
    /// Map generation, opt-in, mod folders' revision.
    key: Option<(u64, bool, u64)>,
    loaded: GraphCache,
    pub(crate) runs: Vec<TeleportRun>,
    /// Trigger volumes the local skater is inside (kept while the opt-in is off, to seed runs started mid-play).
    inside: BTreeSet<String>,
    ticks: u32,
    warned: BTreeSet<String>,
}

pub(crate) fn install(app: &mut App) {
    app.init_resource::<GraphTeleporters>()
        .add_systems(FixedUpdate, count_ticks)
        .add_systems(Update, run.before(crate::teleporters::prompt));
}

fn count_ticks(mut s: ResMut<GraphTeleporters>) {
    if !s.runs.is_empty() {
        s.ticks += 1;
    }
}

/// The teleporters a graph runs on this map: retail rows (a mod's replacement stays hand-ported) whose challenge
/// row's StateGraph is `teleport`.
fn graph_rows<'t>(teleporters: &'t Teleporters, map: Option<&std::path::Path>, data: &Loaded) -> Vec<&'t Teleporter> {
    teleporters.armed(map).into_iter()
        .filter(|t| !teleporters.mods.values().any(|m| m.id == t.id))
        .filter(|t| data.table.provider(&t.id).and_then(|h| data.table.state_graph(h)) == Some(data.graph_key))
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn run(
    mut s: ResMut<GraphTeleporters>,
    mut teleporters: ResMut<Teleporters>,
    settings: Res<crate::living_world::LivingWorldSettings>,
    config: Res<crate::config::Config>,
    map: Res<crate::map_transition::CurrentMap>,
    mut entered: MessageReader<crate::trigger_volumes::TriggerEntered>,
    mut exited: MessageReader<crate::trigger_volumes::TriggerExited>,
    mut popups: ResMut<crate::popup_host::PopupMods>,
    mut used: MessageWriter<TeleporterUsed>,
) {
    let s = &mut *s;
    let enabled = crate::living_world::opt_ins::in_effect(&settings).graph_teleporters;
    let path = map.path.clone();
    let mut events: Vec<(String, Input)> = Vec::new();
    for e in exited.read().filter(|e| e.body == crate::trigger_volumes::PLAYER) {
        s.inside.remove(&e.volume);
        events.push((e.volume.clone(), Input::Exit));
    }
    for e in entered.read().filter(|e| e.body == crate::trigger_volumes::PLAYER) {
        s.inside.insert(e.volume.clone());
        events.push((e.volume.clone(), Input::Enter));
    }
    let key = Some((map.generation, enabled, mod_folders().1));
    if s.key != key {
        let was_on = s.key.is_some_and(|(_, on, _)| on);
        s.key = key;
        s.runs.clear();
        s.ticks = 0;
        teleporters.graph_driven.clear();
        teleporters.graph_shown = None;
        teleporters.graph_signups.clear();
        if was_on && !enabled {
            // Back to the hand port: it learns the volume the skater is in from here.
            let inside = teleporters.armed(path.as_deref()).into_iter().find(|t| s.inside.contains(&t.volume_id)).map(|t| t.id.clone());
            teleporters.inside = inside;
        }
        if enabled {
            start_runs(s, &mut teleporters, &config.asset_root, path.as_deref(), &mut popups, &mut used);
        }
        events.retain(|(v, _)| !s.runs.iter().any(|r| teleporters.get(path.as_deref(), &r.id).is_some_and(|t| t.volume_id == *v)));
    }
    if s.runs.is_empty() {
        return;
    }
    let stage_ready = popups.stage_ready;
    let ticks = std::mem::take(&mut s.ticks);
    let choices: Vec<i32> = popups.engine_choices.iter().filter(|(c, _)| c == POPUP_CALLBACK).map(|&(_, i)| i).collect();
    popups.engine_choices.retain(|(c, _)| c != POPUP_CALLBACK);
    let signups = std::mem::take(&mut teleporters.graph_signups);
    let mut stopped = Vec::new();
    for i in 0..s.runs.len() {
        let Some(t) = teleporters.get(path.as_deref(), &s.runs[i].id).cloned() else { continue };
        let mut inputs: Vec<Input> = (0..ticks).map(|_| Input::Tick).collect();
        for (volume, input) in &events {
            if *volume == t.volume_id {
                s.runs[i].inside = *input == Input::Enter;
                inputs.push(input.clone());
            }
        }
        inputs.extend(signups.iter().filter(|id| **id == t.id).map(|_| Input::SignUp));
        if let (Some(_), Some(&choice)) = (s.runs[i].confirm, choices.last()) {
            s.runs[i].confirm = None;
            inputs.push(answer(t.exits.len(), choice));
        }
        for input in inputs {
            match s.runs[i].step(input, stage_ready) {
                Ok(actions) => apply(&t, &actions, &mut teleporters, &mut popups, &mut s.warned, &mut |u| {
                    used.write(u);
                }),
                Err(e) => {
                    warn!("SKATE_GRAPH_TELEPORT stopped, back to the hand port: {e}");
                    stopped.push(i);
                    break;
                }
            }
        }
    }
    for i in stopped.into_iter().rev() {
        let run = s.runs.remove(i);
        teleporters.graph_driven.remove(&run.id);
        if teleporters.graph_shown.as_deref() == Some(run.id.as_str()) {
            teleporters.graph_shown = None;
        }
        if run.inside {
            teleporters.inside = Some(run.id);
        }
    }
}

fn start_runs(
    s: &mut GraphTeleporters,
    teleporters: &mut Teleporters,
    assets: &std::path::Path,
    path: Option<&std::path::Path>,
    popups: &mut crate::popup_host::PopupMods,
    used: &mut MessageWriter<TeleporterUsed>,
) {
    let Some(data) = s.loaded.get(assets, GRAPH, "SKATE_GRAPH_TELEPORT") else { return };
    let rows: Vec<Teleporter> = graph_rows(teleporters, path, data).into_iter().cloned().collect();
    for t in rows {
        let Ok(trigger) = u64::from_str_radix(&t.volume_id, 16) else {
            warn!("SKATE_GRAPH_TELEPORT {}: volume id {} is not hex", t.id, t.volume_id);
            continue;
        };
        let inside = s.inside.contains(&t.volume_id);
        let started = TeleportRun::start(&t.id, data.graph.clone(), data.natives.clone(), data.table.clone(), trigger, inside, popups.stage_ready);
        match started {
            Ok((mut run, mut actions)) => {
                if inside {
                    match run.step(Input::Enter, popups.stage_ready) {
                        Ok(a) => actions.extend(a),
                        Err(e) => {
                            warn!("SKATE_GRAPH_TELEPORT stopped, back to the hand port: {e}");
                            continue;
                        }
                    }
                }
                teleporters.graph_driven.insert(t.id.clone());
                if teleporters.inside.as_deref() == Some(t.id.as_str()) {
                    teleporters.inside = None;
                }
                apply(&t, &actions, teleporters, popups, &mut s.warned, &mut |u| {
                    used.write(u);
                });
                s.runs.push(run);
            }
            Err(e) => warn!("SKATE_GRAPH_TELEPORT stopped, back to the hand port: {e}"),
        }
    }
    info!("SKATE_GRAPH_TELEPORT runs={} {:?}", s.runs.len(), s.runs.iter().map(|r| r.id.as_str()).collect::<Vec<_>>());
}

/// Carries out one runner's actions: the prompt flag teleporters.rs draws, the confirm popup teleporters.rs builds
/// for the same row, and the exit through teleporters.rs `apply` (TeleporterUsed).
pub(crate) fn apply(
    t: &Teleporter,
    actions: &[Action],
    teleporters: &mut Teleporters,
    popups: &mut crate::popup_host::PopupMods,
    warned: &mut BTreeSet<String>,
    used: &mut dyn FnMut(TeleporterUsed),
) {
    for a in actions {
        match a {
            Action::Prompt(true) => teleporters.graph_shown = Some(t.id.clone()),
            Action::Prompt(false) => {
                if teleporters.graph_shown.as_deref() == Some(t.id.as_str()) {
                    teleporters.graph_shown = None;
                }
            }
            Action::Confirm { .. } if popups.stage_ready => {
                let mut popup = crate::teleporters::confirm_popup(t);
                popup.callback = POPUP_CALLBACK.into();
                popups.engine_requests.push(popup);
            }
            Action::Confirm { .. } | Action::RearmVolume => {}
            Action::Teleport { exit, locator } => {
                let ours = t.exits.get(*exit).map(|e| e.locator.as_str());
                if locator.is_some() && locator.as_deref() != ours {
                    warn!("SKATE_GRAPH_TELEPORT {} exit {exit}: graph locator {locator:?}, teleporters.json {ours:?}", t.id);
                }
                info!("SKATE_GRAPH_TELEPORT {} exit={exit} locator={locator:?}", t.id);
                used(TeleporterUsed { body: crate::trigger_volumes::PLAYER.into(), teleporter: t.id.clone(), exit: *exit });
            }
            Action::Covered(native) => {
                if warned.insert(format!("covered {native}")) {
                    info!("SKATE_GRAPH_TELEPORT {native}: no-op (the engine already shows it)");
                }
            }
            Action::Unhandled(what) => {
                if warned.insert(format!("{} {what}", t.id)) {
                    warn!("SKATE_GRAPH_TELEPORT {}: unhandled {what}", t.id);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::teleporters::Exit;

    fn cmd(native: &str, args: Vec<Arg>) -> GraphCommand {
        GraphCommand { native: native.into(), args, handle: None }
    }

    fn teleporter(exits: usize) -> Teleporter {
        let mut m = [[0.0; 4]; 4];
        m[3] = [1.0, 2.0, 3.0, 1.0];
        Teleporter { id: "tele_a".into(), map: "University".into(), volume_id: "2c701706002605aa".into(), volume: None,
            title_id: Some("ID_TELE_A".into()), title: Some("Tele A".into()),
            exits: (0..exits).map(|i| Exit { map: "MegaPark".into(), locator: format!("dest_{i}"), matrix: m, world: None }).collect(),
            layout: None, indicator: None }
    }

    #[test]
    fn a_mods_index_names_files_in_its_own_folder_only() {
        let dir = std::path::Path::new("mod");
        assert_eq!(crate::challenge_graphs::inside(dir, "teleport.json"), Ok(dir.join("teleport.json")));
        for file in ["", "../teleport.json", "/teleport.json", "a/../../b.json"] {
            assert!(crate::challenge_graphs::inside(dir, file).is_err(), "{file}");
        }
    }

    /// SKATE3_ASSET_ROOT=<install>\assets: a mod's graph replaces the disc's, a broken folder is skipped, and both leave
    /// with their mod.
    #[test]
    #[ignore]
    fn a_mod_folder_lays_its_graphs_over_the_installed_ones() {
        let assets = PathBuf::from(std::env::var("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT"));
        let retail = GraphLibrary::retail_folder(&assets);
        let root = std::env::temp_dir().join(format!("skate-mod-graphs-{}", std::process::id()));
        let (good, broken) = (root.join("good"), root.join("broken"));
        std::fs::create_dir_all(&good).unwrap();
        std::fs::create_dir_all(&broken).unwrap();
        std::fs::write(broken.join("index.json"), "{").unwrap();
        // The disc's teleport graph with one state renamed.
        let index: serde_json::Value = serde_json::from_slice(&std::fs::read(retail.join("index.json")).unwrap()).unwrap();
        let entry = index["graphs"][GRAPH].clone();
        let mut own = index.clone();
        own["graphs"] = serde_json::json!({ GRAPH: entry.clone() });
        std::fs::write(good.join("index.json"), own.to_string()).unwrap();
        let (json, chunks) = (entry["json"].as_str().unwrap(), entry["chunks"].as_str().unwrap());
        let mut graph: serde_json::Value = serde_json::from_slice(&std::fs::read(retail.join(json)).unwrap()).unwrap();
        graph["states"][0]["name"] = "mod_state".into();
        std::fs::write(good.join(json), graph.to_string()).unwrap();
        std::fs::copy(retail.join(chunks), good.join(chunks)).unwrap();
        let folders = |mods: &[&PathBuf]| std::iter::once(retail.clone()).chain(mods.iter().map(|m| (*m).clone())).collect::<Vec<_>>();
        assert!(load_folders(&folders(&[&good]), GRAPH).is_ok());
        assert!(load_folders(&folders(&[&broken]), GRAPH).is_err());
        let mut cache = GraphCache::default();
        assert!(cache.get(&assets, GRAPH, "TEST").is_some());
        let first = cache.0.as_ref().unwrap().0;
        set_mod_folders(vec![broken.clone(), good.clone()]);
        assert!(cache.get(&assets, GRAPH, "TEST").is_some(), "the broken folder is skipped");
        assert!(cache.0.as_ref().unwrap().0 > first, "loaded again");
        set_mod_folders(Vec::new());
        assert!(cache.get(&assets, GRAPH, "TEST").is_some());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn commands_map_to_actions() {
        assert_eq!(map_command(&cmd("HUD2.ShowTeleportHUD", vec![Arg::Num(2.0), Arg::Bool(true)]), None), Action::Prompt(true));
        assert_eq!(map_command(&cmd("HUD2.ShowTeleportHUD", vec![Arg::Num(2.0), Arg::Bool(false)]), None), Action::Prompt(false));
        assert_eq!(map_command(&cmd("Popup.ShowYesNoPopup", vec![]), None), Action::Confirm { list: false });
        assert_eq!(map_command(&cmd("FrontEnd.ShowGenericAttributePopup", vec![]), None), Action::Confirm { list: true });
        assert_eq!(map_command(&cmd("Trigger.ResetTriggerVolumeState", vec![]), None), Action::RearmVolume);
        assert_eq!(map_command(&cmd("HUD2.SetupTeleportHUD", vec![]), None), Action::Covered("HUD2.SetupTeleportHUD".into()));
        let exit = Arg::Userdata { kind: UserdataKind::Light as u8, handle: 1 };
        assert!(matches!(map_command(&cmd("Teleport.ToWorldFileLocation", vec![Arg::Num(1.0), exit]), None), Action::Unhandled(_)),
            "an exit no table resolves is not guessed");
        assert_eq!(map_command(&cmd("Effects.StartEffect", vec![]), None), Action::Unhandled("Effects.StartEffect".into()));
    }

    #[test]
    fn popup_choices_answer_like_the_hand_port() {
        let cancel = skate_core::fe_popup::CHOICE_CANCEL;
        for exits in [1, 3] {
            let t = teleporter(exits);
            for choice in [-1, 0, 1, 2, 3, cancel] {
                let ours = crate::teleporters::chosen_exit(&t, choice);
                let expected = match ours {
                    None => Input::No,
                    Some(_) if exits == 1 => Input::Yes,
                    Some(i) => Input::Option(i as i32),
                };
                assert_eq!(answer(exits, choice), expected, "{exits} exits, choice {choice}");
            }
        }
    }

    #[test]
    fn inputs_and_actions_round_trip_through_json() {
        for i in [Input::Tick, Input::Enter, Input::SignUp, Input::Option(3)] {
            assert_eq!(serde_json::from_str::<Input>(&serde_json::to_string(&i).unwrap()).unwrap(), i);
        }
        let a = Action::Teleport { exit: 1, locator: Some("dest".into()) };
        assert_eq!(serde_json::from_str::<Action>(&serde_json::to_string(&a).unwrap()).unwrap(), a);
    }

    #[test]
    fn actions_drive_the_prompt_popup_and_exit() {
        let t = teleporter(2);
        let mut all = Teleporters::default();
        let mut popups = crate::popup_host::PopupMods { stage_ready: true, ..Default::default() };
        let mut warned = BTreeSet::new();
        let mut out = Vec::new();
        apply(&t, &[Action::Prompt(true)], &mut all, &mut popups, &mut warned, &mut |u| out.push(u));
        assert_eq!(all.graph_shown.as_deref(), Some("tele_a"));
        apply(&t, &[Action::Prompt(false), Action::Confirm { list: true }], &mut all, &mut popups, &mut warned, &mut |u| out.push(u));
        assert_eq!(all.graph_shown, None);
        let mut expected = crate::teleporters::confirm_popup(&t);
        expected.callback = POPUP_CALLBACK.into();
        assert_eq!(popups.engine_requests, vec![expected], "the same popup the hand port shows");
        apply(&t, &[Action::Teleport { exit: 1, locator: Some("dest_1".into()) }], &mut all, &mut popups, &mut warned, &mut |u| out.push(u));
        assert_eq!(out, vec![TeleporterUsed { body: crate::trigger_volumes::PLAYER.into(), teleporter: "tele_a".into(), exit: 1 }]);
        popups.stage_ready = false;
        apply(&t, &[Action::Confirm { list: false }, Action::Unhandled("X".into()), Action::Unhandled("X".into())], &mut all, &mut popups, &mut warned, &mut |u| out.push(u));
        assert_eq!(popups.engine_requests.len(), 1, "no stage: no popup (the runner answers itself)");
        assert_eq!(warned.len(), 1, "an unhandled request is logged once");
    }

    #[test]
    fn the_opt_in_is_off_by_default() {
        assert!(!crate::living_world::opt_ins::OptIns::default().graph_teleporters);
        assert_eq!(crate::living_world::opt_ins::OptIn::GraphTeleporters.env(), "SKATE_GRAPH_TELEPORT");
    }

    /// Every retail teleporter on the install runs the retail graph from the challenge table: prompt in its volume,
    /// sign-up, confirm, yes, and the exit is the one teleporters.rs places for the same choice.
    #[test]
    #[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
    fn retail_teleporters_run_prompt_confirm_and_teleport() {
        let Some(root) = std::env::var_os("SKATE3_ASSET_ROOT") else { test_skip!("SKATE3_ASSET_ROOT not set") };
        let assets = std::path::PathBuf::from(root);
        let data = load_graph(&assets, GRAPH).unwrap();
        let all = crate::teleporters::load(&assets).unwrap();
        assert!(!all.is_empty());
        let mut checked = 0;
        let mut park = 0;
        for t in &all {
            let Some(handle) = data.table.provider(&t.id) else {
                assert!(t.layout.is_some(), "{} not in the table", t.id);
                park += 1;
                continue;
            };
            assert_eq!(data.table.state_graph(handle), Some(data.graph_key), "{}: StateGraph is {GRAPH}", t.id);
            let trigger = u64::from_str_radix(&t.volume_id, 16).unwrap();
            let (mut run, actions) =
                TeleportRun::start(&t.id, data.graph.clone(), data.natives.clone(), data.table.clone(), trigger, false, true).unwrap();
            assert_eq!(run.state(), "wait_for_teleport_volume", "{}: {actions:?}", t.id);
            assert!(actions.iter().all(|a| matches!(a, Action::Covered(_) | Action::RearmVolume)), "{}: {actions:?}", t.id);
            run.inside = true;
            assert_eq!(run.step(Input::Enter, true).unwrap(), vec![Action::Prompt(true)], "{}", t.id);
            let list = t.exits.len() > 1;
            assert_eq!(run.step(Input::SignUp, true).unwrap(), vec![Action::Prompt(false), Action::Confirm { list }], "{}", t.id);
            assert_eq!(run.state(), "wait_for_confirmation");
            assert_eq!(run.confirm, Some(list));
            // No, while still inside: the volume re-arms and the prompt comes back (teleporters.rs: Waiting, inside).
            assert_eq!(run.step(answer(t.exits.len(), skate_core::fe_popup::CHOICE_CANCEL), true).unwrap(), vec![Action::RearmVolume, Action::Prompt(true)], "{}", t.id);
            run.step(Input::SignUp, true).unwrap();
            let choice = if list { 0 } else { 1 };
            let actions = run.step(answer(t.exits.len(), choice), true).unwrap();
            let ours = crate::teleporters::chosen_exit(t, choice).unwrap();
            let Some(Action::Teleport { exit, locator }) = actions.first().cloned() else { panic!("{}: {actions:?}", t.id) };
            assert_eq!(exit, ours, "{}", t.id);
            assert_eq!(locator.as_deref(), Some(t.exits[ours].locator.as_str()), "{}", t.id);
            assert_eq!(t.exits[exit].matrix, t.exits[ours].matrix);
            assert_eq!(&actions[1..], &[Action::RearmVolume, Action::Prompt(true)], "{}", t.id);
            assert_eq!(run.state(), "wait_for_teleport_volume");
            assert_eq!(run.step(Input::Exit, true).unwrap(), vec![Action::Prompt(false)]);
            // No stage: the runner answers Yes / the first option itself, as teleporters.rs takes exit 0.
            run.inside = false;
            assert_eq!(run.step(Input::Enter, false).unwrap(), vec![Action::Prompt(true)]);
            let actions = run.step(Input::SignUp, false).unwrap();
            assert!(actions.contains(&Action::Teleport { exit: 0, locator: Some(t.exits[0].locator.clone()) }), "{}: {actions:?}", t.id);
            checked += 1;
        }
        println!("graph teleporters checked: {checked} of {}; skate.Park layout teleporters (hand-ported): {park}", all.len());
    }
}
