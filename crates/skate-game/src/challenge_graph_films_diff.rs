//! Differential check of the film hand port (`skate_core::challenges::film_run`) against retail's `objectives_shared`
//! from the install, run on the challenge graph VM (b1175 section 2.3). Natives and the call -> `Command` translation are
//! the live runner's (`challenge_graph_films.rs`); calls with no port twin are listed, not compared.
use std::fmt::Write as _;
use std::path::PathBuf;

use skate_core::challenges::film_run::{Command, Event, FilmRun, Kind, Params, State};
use skate_core::challenges::timers::Timers;
use skate_core::challenges::Completion;

use crate::challenge_graph_films::{on_graph, FilmDriver, GraphFilm, Translated, GRAPH};
use crate::challenge_graph_runtime::Loaded;
use crate::ftl_host::FtlData;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Step {
    Start,
    Ev(Event),
    Ticks(i32),
    /// AssetsLoaded, then with competitors the host's AiExist(true): the graph's check_ai asks DoesSkaterExist in the
    /// same step, the port waits for the host's answer.
    Assets { competitors: bool },
}

fn assets(competitors: bool) -> Vec<Event> {
    if competitors { vec![Event::AssetsLoaded, Event::AiExist(true)] } else { vec![Event::AssetsLoaded] }
}

pub(crate) fn graph_step(side: &mut GraphFilm, step: Step, errors: &mut Vec<String>, log: &mut Vec<String>) -> Translated {
    let mut out = Translated::default();
    let mut take = |s: crate::challenge_graph_films::Step| {
        out.twins.extend(s.out.twins);
        out.extras.extend(s.out.extras);
        errors.extend(s.errors.iter().map(|e| format!("{e:?}")));
        log.extend(s.log);
    };
    match step {
        Step::Start => take(side.start()),
        Step::Ev(ev) => take(side.handle(ev)),
        Step::Ticks(n) => (0..n).for_each(|_| take(side.tick())),
        Step::Assets { competitors } => assets(competitors).into_iter().for_each(|ev| take(side.handle(ev))),
    }
    out
}

pub(crate) fn port_step(t: &mut FilmRun, step: Step) -> Vec<Command> {
    match step {
        Step::Start => t.start(),
        Step::Ev(ev) => t.handle(ev),
        Step::Ticks(n) => (0..n).flat_map(|_| t.tick()).collect(),
        Step::Assets { competitors } => assets(competitors).into_iter().flat_map(|ev| t.handle(ev)).collect(),
    }
}

pub(crate) fn driver_step(d: &mut FilmDriver, step: Step) -> Vec<Command> {
    match step {
        Step::Start => d.start(),
        Step::Ev(ev) => d.handle(ev),
        Step::Ticks(n) => (0..n).flat_map(|_| d.tick()).collect(),
        Step::Assets { competitors } => assets(competitors).into_iter().flat_map(|ev| d.handle(ev)).collect(),
    }
}

pub(crate) fn snake(state: State) -> String {
    let mut out = String::new();
    for (i, ch) in format!("{state:?}").chars().enumerate() {
        if ch.is_ascii_uppercase() && i > 0 {
            out.push('_');
        }
        out.push(ch.to_ascii_lowercase());
    }
    match out.as_str() {
        "wait_for_asset_load" => "wait_for_assetload".into(),
        _ => out,
    }
}

pub(crate) struct Disc {
    pub(crate) data: Loaded,
    rows: Vec<FtlData>,
}

pub(crate) fn disc() -> Option<Disc> {
    let root = PathBuf::from(std::env::var_os("SKATE3_ASSET_ROOT")?);
    let dir = crate::challenge_graphs::GraphLibrary::retail_folder(&root);
    if !dir.join("index.json").is_file() {
        return None;
    }
    let data = crate::challenge_graph_runtime::load_graph(&root, GRAPH).unwrap();
    let rows = crate::ftl_host::load(&root);
    Some(Disc { data, rows })
}

impl Disc {
    fn films(&self) -> Vec<&FtlData> {
        self.rows.iter().filter(|r| on_graph(crate::ftl_host::kind(r)) && crate::ftl_host::kind(r) != Kind::Follow).collect()
    }

    pub(crate) fn follows(&self) -> Vec<&FtlData> {
        self.rows.iter().filter(|r| crate::ftl_host::kind(r) == Kind::Follow).collect()
    }

    pub(crate) fn sides(&self, row: &FtlData) -> Option<(Params, GraphFilm)> {
        let p = crate::ftl_host::params(row);
        // An objective with its own failure text, so objectivefailed shows it (the port always shows one).
        let start = crate::challenge_graph_films::Start { failure_text: Some("ID_FILM_DIFF_FAILURE".into()),
            ..crate::challenge_graph_films::start_for(row, &p) };
        let g = GraphFilm::for_challenge(&row.id, &self.data, start, crate::challenge_graph_films::texts(row)).ok()?;
        Some((p, g))
    }
}

pub(crate) fn to_run(p: &Params) -> Vec<Step> {
    let mut steps = vec![Step::Start, Step::Ev(Event::HudLoaded)];
    if p.intro_events {
        steps.push(Step::Ev(Event::PresentationFinished));
    }
    steps.push(Step::Assets { competitors: p.competitors > 0 });
    if p.kind != Kind::AnywhereFilm {
        steps.push(Step::Ev(Event::TeleportFinished));
        steps.push(Step::Ticks(Timers::ticks(p.countdown_delay) + 1));
    }
    steps.push(Step::Ticks(Timers::ticks(p.prefilm_time) + 1));
    steps
}

fn owned() -> Vec<Step> {
    vec![Step::Ev(Event::ObjectiveComplete { killed: false, last: false }), Step::Ticks(30),
        Step::Ev(Event::ObjectiveComplete { killed: false, last: true }), Step::Ev(Event::AllObjectivesComplete { killed: false })]
}

fn owned_to_end(p: &Params) -> Vec<Step> {
    cat(vec![owned(), vec![Step::Ticks(Timers::ticks(p.owned_pending) + 1), Step::Ticks(Timers::ticks(p.owned_display_time) + 1),
        Step::Ev(Event::HighlightReelComplete)]])
}

pub(crate) fn cat(parts: Vec<Vec<Step>>) -> Vec<Step> {
    parts.concat()
}

pub(crate) struct Scenario {
    pub(crate) name: &'static str,
    pub(crate) steps: Vec<Step>,
}

fn scenarios(p: &Params) -> Vec<Scenario> {
    use Event::*;
    let ev = Step::Ev;
    let b = p.boundary.unwrap_or(0);
    let sc = |name, steps| Scenario { name, steps };
    let rerun = to_run(p)[2..].to_vec();
    vec![
        sc("owned_then_continue", cat(vec![to_run(p), owned_to_end(p), vec![ev(Continue)]])),
        sc("killed_it_then_continue", cat(vec![to_run(p), vec![ev(ObjectiveComplete { killed: true, last: true }),
            ev(AllObjectivesComplete { killed: true }), Step::Ticks(Timers::ticks(p.killed_display_time) + 1),
            ev(HighlightReelComplete), ev(Continue)]])),
        sc("wipeout_repairs_then_owned", cat(vec![to_run(p), vec![ev(Wipeout), Step::Ticks(Timers::ticks(p.wipeout_delay) + 1)],
            owned_to_end(p), vec![ev(Continue)]])),
        sc("objective_failed_then_retry_and_quit", cat(vec![to_run(p), vec![ev(ObjectiveFailed { killed: false }),
            Step::Ticks(Timers::ticks(p.central_message_delay) + 1), ev(Retry)], rerun.clone(), vec![ev(Abandon)]])),
        sc("leaving_the_area_out_of_bounds", cat(vec![to_run(p), vec![ev(TriggerExit { volume: b }), Step::Ticks(60),
            ev(TriggerEnter { volume: b, competitor: 0 }), ev(TriggerExit { volume: b }),
            Step::Ticks(Timers::ticks(p.out_of_bounds_time) + 1)], owned_to_end(p), vec![ev(Continue)]])),
        sc("not_enough_points", cat(vec![to_run(p), vec![ev(NotEnoughPoints), Step::Ticks(2)], owned_to_end(p), vec![ev(Continue)]])),
        sc("session_marker_resets", cat(vec![to_run(p), vec![ev(ObjectiveComplete { killed: false, last: false }), ev(UseMarker),
            Step::Ticks(Timers::ticks(p.marker_reset_delay) + 1)], owned_to_end(p), vec![ev(Continue)]])),
        sc("retry_after_owning_runs_again", cat(vec![to_run(p), owned_to_end(p), vec![ev(Retry)], rerun.clone(),
            owned_to_end(p), vec![ev(Continue)]])),
        sc("pause_menu_restart_mid_run", cat(vec![to_run(p), vec![Step::Ticks(90), ev(RestartChallenge)], rerun, vec![ev(Abandon)]])),
        sc("quitting_mid_run", cat(vec![to_run(p), vec![Step::Ticks(30), ev(Abandon)]])),
        sc("quitting_in_the_countdown", cat(vec![to_run(p)[..2].to_vec(), vec![ev(Abandon)]])),
    ]
}

pub(crate) fn run_row(d: &Disc, row: &FtlData, scenarios: fn(&Params) -> Vec<Scenario>, report: &mut String) -> (Vec<String>, usize, usize) {
    let (mut mismatches, mut vm_errors, mut compared) = (Vec::new(), 0, 0);
    let p0 = d.sides(row).unwrap().0;
    let _ = writeln!(report, "# {GRAPH} on {} ({:?})", row.id, p0.kind);
    for sc in scenarios(&p0) {
        if sc.name == "killed_it_then_continue" && row.objectives.killed.is_empty() {
            continue;
        }
        let (p, mut side) = d.sides(row).unwrap();
        let mut port = FilmRun::new(p);
        let _ = writeln!(report, "## {}", sc.name);
        for (i, &step) in sc.steps.iter().enumerate() {
            let (mut errors, mut log) = (Vec::new(), Vec::new());
            let t = graph_step(&mut side, step, &mut errors, &mut log);
            let p = side.texts.audible(&port_step(&mut port, step));
            let (gs, ps) = (side.state().to_string(), snake(port.state()));
            let same = t.twins == p && gs == ps;
            compared += p.len();
            if !same {
                mismatches.push(format!("{} {} step {i}", row.id, sc.name));
            }
            vm_errors += errors.len();
            let _ = writeln!(report, "- step {i} {step:?}: {}", if same { "same" } else { "MISMATCH" });
            if same && !p.is_empty() {
                let _ = writeln!(report, "  both  [{ps}] {p:?}");
            }
            if !same {
                let _ = writeln!(report, "  port  [{ps}] {p:?}");
                let _ = writeln!(report, "  graph [{gs}] {:?}", t.twins);
            }
            if !t.extras.is_empty() {
                let _ = writeln!(report, "  graph only: {}", t.extras.join("; "));
            }
            for e in &errors {
                let _ = writeln!(report, "  VM ERROR: {e}");
            }
            for line in log {
                let _ = writeln!(report, "  print: {line}");
            }
        }
    }
    (mismatches, vm_errors, compared)
}

pub(crate) fn write_report(kind: Kind, report: &str) {
    eprintln!("{report}");
    if let Some(path) = std::env::var_os("SKATE_FILM_DIFF_REPORT") {
        std::fs::write(format!("{}.{kind:?}", path.to_string_lossy()), report).unwrap();
    }
}

fn graph_matches_the_port(kind: Kind, min_compared: usize, pinned: &[&str]) {
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let row = d.films().into_iter().find(|r| crate::ftl_host::kind(r) == kind && (kind == Kind::AnywhereFilm || r.boundary.is_some())
        && d.sides(r).is_some()).expect("a disc film row");
    let mut report = String::new();
    let (mismatches, vm_errors, compared) = run_row(&d, row, scenarios, &mut report);
    let _ = writeln!(report, "\nport commands compared: {compared}, steps with a mismatch: {}, VM errors: {vm_errors}", mismatches.len());
    write_report(kind, &report);
    assert_eq!(vm_errors, 0, "the VM could not run the graph:\n{report}");
    assert!(compared > min_compared, "too few port commands compared ({compared}):\n{report}");
    assert_eq!(mismatches, pinned, "graph vs port parity changed:\n{report}");
}

#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn retail_film_graph_matches_the_port() {
    // A restart passes wait_for_assetload at once (IsChallengeAssetLoadComplete stays true); the port waits for the
    // host's AssetsLoaded, which the host answers in the same frame.
    graph_matches_the_port(Kind::Film, 150, &["film_dwtn_01 retry_after_owning_runs_again step 14",
        "film_dwtn_01 retry_after_owning_runs_again step 15", "film_dwtn_01 retry_after_owning_runs_again step 16",
        "film_dwtn_01 pause_menu_restart_mid_run step 8", "film_dwtn_01 pause_menu_restart_mid_run step 9",
        "film_dwtn_01 pause_menu_restart_mid_run step 10"]);
}

#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn retail_anywhere_film_graph_matches_the_port() {
    // objectivefailed@94-106 shows the objective's own failure text whatever C.AllowObjectiveFailure; the port shows
    // nothing on an anywhere film. The restart as for films.
    graph_matches_the_port(Kind::AnywhereFilm, 150, &["film_anyw_01 objective_failed_then_retry_and_quit step 4",
        "film_anyw_01 retry_after_owning_runs_again step 11", "film_anyw_01 retry_after_owning_runs_again step 12",
        "film_anyw_01 pause_menu_restart_mid_run step 5", "film_anyw_01 pause_menu_restart_mid_run step 6"]);
}

fn first_row(d: &Disc) -> &FtlData {
    d.films().into_iter().find(|r| d.sides(r).is_some()).expect("a disc film row")
}

fn owned_run(p: &Params) -> Vec<Step> {
    cat(vec![to_run(p), owned_to_end(p), vec![Step::Ev(Event::Continue)]])
}

/// The live path: every disc film row through the challenge table, the port from the same row, an owned run to
/// Continue through the driver gives the port's commands.
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn live_driver_on_film_disc_rows_matches_the_port() {
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let (mut checked, mut skipped, mut mismatches) = (Vec::new(), Vec::new(), Vec::new());
    let mut report = String::new();
    for row in d.films() {
        if d.data.table.provider(&row.id).and_then(|h| d.data.table.state_graph(h)) != Some(d.data.graph_key) {
            skipped.push(format!("{} (not on {GRAPH})", row.id));
            continue;
        }
        let Some((p, side)) = d.sides(row) else {
            skipped.push(format!("{} (no graph run)", row.id));
            continue;
        };
        let texts = side.texts.clone();
        let (_, mut probe) = d.sides(row).unwrap();
        let (mut errors, mut log) = (Vec::new(), Vec::new());
        for step in owned_run(&p) {
            graph_step(&mut probe, step, &mut errors, &mut log);
        }
        if let Some(e) = errors.first() {
            mismatches.push(format!("{} VM error", row.id));
            let _ = writeln!(report, "{} VM error in [{}]: {e} ({})", row.id, probe.state(), log.join("; "));
            continue;
        }
        let mut driver = FilmDriver::with_graph(&row.id, FilmRun::new(p.clone()), side);
        let mut port = FilmRun::new(p.clone());
        for (i, &step) in owned_run(&p).iter().enumerate() {
            let ours = driver_step(&mut driver, step);
            let theirs = texts.audible(&port_step(&mut port, step));
            if ours != theirs {
                mismatches.push(format!("{} step {i}", row.id));
                let _ = writeln!(report, "{} step {i} {step:?}: graph {ours:?}, port {theirs:?}", row.id);
            }
            assert!(driver.on_graph(), "{} step {i}: the graph stopped", row.id);
        }
        assert_eq!(port.state(), State::Complete, "{}", row.id);
        checked.push(row.id.clone());
    }
    println!("film disc rows on {GRAPH}: {} checked, skipped {skipped:?}\n{report}", checked.len());
    assert_eq!(checked.len() + skipped.len(), d.films().len());
    // the six rows with competitors (film_dwtn_05, film_dwtn_06, film_indu_02, film_indu_03, film_indu_05,
    // film_univ_03) run on the graph too, their AI natives answered as for follow the leader
    assert!(skipped.is_empty(), "{skipped:?}");
    assert_eq!(checked.len(), 33, "{checked:?}");
    // setup@125-129 enables setting the session marker only when C.AllowSessionMarkersToBeSet; these rows leave it
    // off, the export does not carry the field and the port uses the family default.
    let pinned = ["film_indu_01 step 2", "film_indu_02 step 2", "film_indu_03 step 2", "film_indu_04 step 2", "film_indu_05 step 2",
        "film_indu_06 step 2"];
    assert_eq!(mismatches, pinned, "graph vs port on disc rows:\n{report}");
}

/// A graph that fails mid-run hands the run back to the hand port, which saw the same events.
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn live_driver_falls_back_to_the_port_on_a_graph_error() {
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let row = first_row(&d);
    let (p, mut side) = d.sides(row).unwrap();
    assert!(side.host.natives.remove("AI.PinAI"));
    let mut driver = FilmDriver::with_graph("fallback", FilmRun::new(p.clone()), side);
    let mut port = FilmRun::new(p.clone());
    let mut stopped = false;
    for step in owned_run(&p) {
        assert_eq!(driver_step(&mut driver, step), port_step(&mut port, step), "{step:?}");
        stopped |= !driver.on_graph();
    }
    assert!(stopped, "a missing native stops the graph");
    assert_eq!(port.state(), State::Complete);
}

/// Which online natives the offline owned run reaches: each one removed in turn, a reached one stops the VM.
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn the_offline_film_run_reaches_these_online_natives() {
    let online = ["Online.GetLocalPlayerID", "Online.IsOnline", "SimulPlay.IsInSimulPlay", "SimulPlay.SimulPlayPlayerComplete",
        "SimulPlay.GetSimulPlayCompletionType", "SimulPlay.BeginSimulPlay", "SimulPlay.RegisterHUD", "FrontEnd.Results_SetNumPlayers"];
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    for kind in [Kind::Film, Kind::AnywhereFilm] {
        let row = d.films().into_iter().find(|r| crate::ftl_host::kind(r) == kind && d.sides(r).is_some()).unwrap();
        let mut reached = Vec::new();
        for name in online {
            let (p, mut side) = d.sides(row).unwrap();
            if !side.host.natives.remove(name) {
                continue;
            }
            let (mut errors, mut log) = (Vec::new(), Vec::new());
            for step in owned_run(&p) {
                graph_step(&mut side, step, &mut errors, &mut log);
            }
            if !errors.is_empty() {
                reached.push(name);
            }
        }
        println!("{kind:?}: online natives reached offline: {reached:?}");
        // pin_player's LocalPlayerID / SimulPlay, end_options' results count.
        let expected = vec!["Online.GetLocalPlayerID", "SimulPlay.IsInSimulPlay", "FrontEnd.Results_SetNumPlayers"];
        assert_eq!(reached, expected, "{kind:?}");
    }
}

#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn retail_graph_judges_a_replay_on_its_killed_it_goals() {
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let row = d.films().into_iter().find(|r| crate::ftl_host::kind(r) == Kind::Film && !r.objectives.killed.is_empty() && d.sides(r).is_some())
        .expect("a disc film with kill goals");
    let p = Params { stored: Completion::Owned, killed_group: true, ..crate::ftl_host::params(row) };
    let start = crate::challenge_graph_films::start_for(row, &p);
    let mut side = GraphFilm::for_challenge(&row.id, &d.data, start, crate::challenge_graph_films::texts(row)).unwrap();
    let mut port = FilmRun::new(p.clone());
    let (mut errors, mut log) = (Vec::new(), Vec::new());
    let mut steps = to_run(&p);
    steps.extend([Step::Ev(Event::ObjectiveFailed { killed: false }), Step::Ev(Event::AllObjectivesComplete { killed: false }), Step::Ticks(60)]);
    for step in steps {
        graph_step(&mut side, step, &mut errors, &mut log);
        port_step(&mut port, step);
        assert_eq!(side.state(), snake(port.state()), "{step:?}");
    }
    assert_eq!(side.state(), "challenge_running", "the own goals neither fail nor end the replay");
    for step in [Step::Ev(Event::AllObjectivesComplete { killed: true }), Step::Ticks(1)] {
        graph_step(&mut side, step, &mut errors, &mut log);
        port_step(&mut port, step);
    }
    assert_eq!((side.state(), errors.len()), (snake(port.state()).as_str(), 0));
    assert_ne!(side.state(), "challenge_running");
}
