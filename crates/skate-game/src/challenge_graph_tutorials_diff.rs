//! Differential check of the tutorial hand port (`skate_core::challenges::tutorial`) against retail's own graph
//! `tutorials` from the install, run on the challenge graph VM (research b858, b1175 section 1). Natives and the call ->
//! `Command` translation are the live runner's (`challenge_graph_tutorials.rs`); calls with no port twin are listed,
//! not compared.
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Arc;

use skate_core::challenges::graph_vm::runner::{Graph, Runner};
use skate_core::challenges::graph_vm::value::{Heap, Value};
use skate_core::challenges::graph_vm::VmError;
use skate_core::challenges::timers::Timers;
use skate_core::challenges::tutorial::{Command, Event, Params, Presentation, State, Tutorial, RESULTS_SECONDS};

use crate::challenge_graph_host::NativeRegistry;
use crate::challenge_graph_tutorials::{GraphTutorial, Translated, TutorialDriver, GRAPH};
use crate::challenge_graphs::GraphLibrary;

const PLAYER: f32 = 1.0;

#[derive(Clone, Copy, Debug)]
enum Step {
    Start,
    Ev(Event),
    Ticks(i32),
}

/// The graph side with r0 = a table holding the port's params and `indicators` visual indicators (not a disc row).
fn graph_side(graph: Graph, root: &PathBuf, p: &Params, indicators: usize, distance: f32) -> GraphTutorial {
    let mut registry = NativeRegistry::retail();
    assert_eq!(registry.load_enums(&[GraphLibrary::retail_folder(root)]), Ok(1), "the install's enums.json");
    let mut runner = Runner::new().unwrap();
    let Value::Table(c) = runner.challenge.clone() else { panic!("table r0") };
    let h = &mut runner.heap;
    let list = |h: &mut Heap, n: usize, tag: &str| {
        let t = h.new_table(0, 0);
        for i in 0..n {
            h.set(t, &Value::Num(i as f32 + 1.0), Value::str(&format!("{tag}{i}"))).unwrap();
        }
        h.set_field(t, "Count", Value::Num(n as f32)).unwrap();
        Value::Table(t)
    };
    let intro = list(h, if p.intro { 2 } else { 0 }, "intro");
    let outro = list(h, if p.outro { 1 } else { 0 }, "outro");
    let restart = list(h, if p.restart { 3 } else { 0 }, "restart");
    let vis = list(h, indicators, "indicator");
    let ignore = p.ignore_initial_reposition.map_or(Value::Nil, Value::Bool);
    for (k, v) in [
        ("Name", Value::str("tut_test")),
        ("StartLocation", Value::str("tut_test_startlocator_01")),
        ("SpawnOffboard", Value::Bool(p.spawn_offboard)),
        ("IgnoreInitialTutorialReposition", ignore),
        ("IntroPresentationEvents", intro),
        ("OutroPresentationEvents", outro),
        ("RestartPresentationEvents", restart),
        ("VisualIndicators", vis),
    ] {
        runner.heap.set_field(c, k, v).unwrap();
    }
    let mut side = GraphTutorial::new(Arc::new(graph), registry, runner, None, PLAYER).unwrap();
    side.set_distance(distance);
    side
}

fn graph_step(side: &mut GraphTutorial, step: Step, errors: &mut Vec<VmError>, log: &mut Vec<String>) -> Translated {
    let mut out = Translated::default();
    let mut take = |s: crate::challenge_graph_tutorials::Step| {
        out.twins.extend(s.out.twins);
        out.extras.extend(s.out.extras);
        errors.extend(s.errors);
        log.extend(s.log);
    };
    match step {
        Step::Start => take(side.start()),
        Step::Ev(ev) => take(side.handle(ev)),
        Step::Ticks(n) => (0..n).for_each(|_| take(side.tick())),
    }
    out
}

fn port_step(t: &mut Tutorial, step: Step) -> Vec<Command> {
    match step {
        Step::Start => t.start(),
        Step::Ev(ev) => t.handle(ev),
        Step::Ticks(n) => (0..n).flat_map(|_| t.tick()).collect(),
    }
}

fn driver_step(d: &mut TutorialDriver, step: Step) -> Vec<Command> {
    match step {
        Step::Start => d.start(),
        Step::Ev(ev) => d.handle(ev),
        Step::Ticks(n) => (0..n).flat_map(|_| d.tick()).collect(),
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
    params: Params,
    indicators: usize,
    distance: f32,
    steps: Vec<Step>,
}

fn results() -> Step {
    Step::Ticks(Timers::ticks(RESULTS_SECONDS) + 1)
}

/// Every flow of the tutorial graph: start (teleport or in place), objectives, failures, results, outro, the end
/// options (continue / retry), the pause-menu restart and quit.
fn scenarios() -> Vec<Scenario> {
    use Event::*;
    let ev = Step::Ev;
    let school = Params { intro: true, outro: false, restart: true, ignore_initial_reposition: None, spawn_offboard: false };
    let bare = Params::default();
    let sc = |name, params: &Params, indicators, distance, steps| Scenario { name, params: params.clone(), indicators, distance, steps };
    let far_start = vec![Step::Start, ev(HudLoaded), ev(PresentationFinished(Presentation::Intro)), ev(AssetLoadComplete)];
    let with = |mut a: Vec<Step>, b: Vec<Step>| {
        a.extend(b);
        a
    };
    vec![
        sc("far_start_teleports_runs_and_completes_owned_on_continue", &school, 2, 25.0, with(far_start.clone(), vec![
            ev(TeleportFinished), ev(ObjectiveFailed { objective: 2, row: 1 }), ev(AllObjectivesComplete), ev(HudContinue), results(),
            ev(HudContinue),
        ])),
        sc("near_start_runs_in_place_and_retry_resets_the_objectives", &bare, 1, 4.0, vec![
            Step::Start, ev(HudLoaded), ev(AssetLoadComplete), ev(AllObjectivesComplete), results(), ev(HudRetry),
            ev(AssetLoadComplete), ev(AllObjectivesComplete), results(), ev(HudContinue),
        ]),
        sc("retry_plays_the_restart_events_then_teleports_again", &school, 1, 25.0, with(far_start.clone(), vec![
            ev(TeleportFinished), ev(AllObjectivesComplete), results(), ev(HudRetry),
            ev(PresentationFinished(Presentation::Restart)), ev(AssetLoadComplete), ev(TeleportFinished), ev(Abandon),
        ])),
        sc("an_explicit_false_always_repositions_offboard", &Params { ignore_initial_reposition: Some(false), spawn_offboard: true, ..bare.clone() },
            1, 0.0, vec![Step::Start, ev(HudLoaded), ev(AssetLoadComplete), ev(TeleportFinished)]),
        sc("an_explicit_true_near_the_start_runs_in_place", &Params { ignore_initial_reposition: Some(true), ..bare.clone() },
            1, 4.0, vec![Step::Start, ev(HudLoaded), ev(AssetLoadComplete), ev(ObjectiveFailed { objective: 0, row: 0 })]),
        sc("a_failure_before_the_arrival_is_ignored", &school, 1, 25.0, with(far_start.clone(), vec![
            ev(ObjectiveFailed { objective: 1, row: 2 }), ev(TeleportFinished), ev(ObjectiveFailed { objective: 1, row: 2 }),
        ])),
        sc("the_outro_plays_before_the_end_options", &Params { outro: true, ..school.clone() }, 1, 25.0, with(far_start.clone(), vec![
            ev(TeleportFinished), ev(AllObjectivesComplete), results(), ev(HudContinue),
            ev(PresentationFinished(Presentation::Outro)), ev(HudContinue),
        ])),
        sc("the_pause_menu_restart_goes_back_to_setup", &bare, 1, 25.0, vec![
            Step::Start, ev(HudLoaded), ev(AssetLoadComplete), ev(TeleportFinished), ev(RestartChallenge),
            ev(AssetLoadComplete), ev(TeleportFinished),
        ]),
        sc("quitting_mid_run_completes_abandoned", &school, 1, 25.0, with(far_start.clone(), vec![
            ev(TeleportFinished), ev(Abandon),
        ])),
        sc("quitting_in_the_results_keeps_owned", &bare, 1, 4.0, vec![
            Step::Start, ev(HudLoaded), ev(AssetLoadComplete), ev(AllObjectivesComplete), ev(Abandon),
        ]),
        sc("a_row_without_indicators", &bare, 0, 4.0, vec![Step::Start, ev(HudLoaded), ev(AssetLoadComplete)]),
    ]
}

fn retail_graph() -> Option<(PathBuf, Graph)> {
    let root = PathBuf::from(std::env::var_os("SKATE3_ASSET_ROOT")?);
    let dir = GraphLibrary::retail_folder(&root);
    if !dir.join("index.json").is_file() {
        return None;
    }
    let graph = GraphLibrary::load(&[dir]).unwrap().graph(GRAPH).unwrap();
    Some((root, graph))
}

#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn retail_tutorials_graph_matches_the_port() {
    let Some((root, graph)) = retail_graph() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let mut report = String::new();
    let (mut mismatches, mut vm_errors, mut compared) = (Vec::new(), 0, 0);
    for sc in scenarios() {
        let mut side = graph_side(graph.clone(), &root, &sc.params, sc.indicators, sc.distance);
        let mut port = Tutorial::new(sc.params.clone());
        port.set_distance(sc.distance);
        let _ = writeln!(report, "## {}", sc.name);
        for (i, &step) in sc.steps.iter().enumerate() {
            let (mut errors, mut log) = (Vec::new(), Vec::new());
            let t = graph_step(&mut side, step, &mut errors, &mut log);
            let p = port_step(&mut port, step);
            let (gs, ps) = (side.state().to_string(), snake(port.state()));
            let same = t.twins == p && gs == ps;
            compared += p.len();
            if !same {
                mismatches.push(format!("{} step {i}", sc.name));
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
                let _ = writeln!(report, "  VM ERROR: {e:?}");
            }
            for line in log {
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
    if let Some(path) = std::env::var_os("SKATE_TUTORIAL_DIFF_REPORT") {
        std::fs::write(path, &report).unwrap();
    }
    assert_eq!(vm_errors, 0, "the VM could not run the graph:\n{report}");
    assert!(compared > 100, "too few port commands compared ({compared}):\n{report}");
    // The port adds indicators for a row with none; retail's loop makes no call (no effect in play: tutorial_run.rs
    // only logs AddIndicators).
    let pinned = ["a_row_without_indicators step 2"];
    assert_eq!(mismatches, pinned, "graph vs port parity changed:\n{report}");
}

/// The live path: r0 = each disc tutorial row through the challenge table (`GraphTutorial::for_challenge`), the port
/// from the same row in challenges.json, a far start run to Continue through the driver gives the port's commands.
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn live_driver_on_disc_rows_matches_the_port() {
    let Some((root, _)) = retail_graph() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let data = crate::challenge_graph_runtime::load_graph(&root, GRAPH).unwrap();
    let rows = crate::tutorial_run::load(&root);
    let (mut checked, mut no_indicators, mut mismatches) = (Vec::new(), Vec::new(), Vec::new());
    let mut report = String::new();
    for row in &rows {
        if data.table.provider(&row.id).and_then(|h| data.table.state_graph(h)) != Some(data.graph_key) {
            continue;
        }
        let p = crate::tutorial_run::params(row);
        // The intro finish goes to every row, as tutorial_run.rs answers an intro with no events at once; the port
        // ignores it outside intro_pres.
        let mut steps = vec![Step::Start, Step::Ev(Event::HudLoaded), Step::Ev(Event::PresentationFinished(Presentation::Intro))];
        steps.extend([Step::Ev(Event::AssetLoadComplete), Step::Ev(Event::TeleportFinished),
            Step::Ev(Event::AllObjectivesComplete), results()]);
        if p.outro {
            steps.push(Step::Ev(Event::PresentationFinished(Presentation::Outro)));
        }
        steps.push(Step::Ev(Event::HudContinue));
        let graph = GraphTutorial::for_challenge(&row.id, &data).unwrap();
        let mut driver = TutorialDriver::with_graph(&row.id, Tutorial::new(p.clone()), graph);
        driver.set_distance(25.0);
        let mut port = Tutorial::new(p.clone());
        port.set_distance(25.0);
        for (i, &step) in steps.iter().enumerate() {
            let ours = driver_step(&mut driver, step);
            let theirs = port_step(&mut port, step);
            let without: Vec<Command> = theirs.iter().filter(|c| **c != Command::AddIndicators).cloned().collect();
            if ours != theirs && ours == without {
                no_indicators.push(row.id.clone());
            } else if ours != theirs {
                mismatches.push(format!("{} step {i}", row.id));
                let _ = writeln!(report, "{} step {i} {step:?}: graph {ours:?}, port {theirs:?}", row.id);
            }
            assert!(driver.on_graph(), "{} step {i}: the graph stopped", row.id);
        }
        assert!(port.finished(), "{}", row.id);
        checked.push(row.id.clone());
    }
    println!("tutorial disc rows on {GRAPH}: {} {checked:?}\n{report}", checked.len());
    assert_eq!(checked.len(), 12, "the 12 tutorial rows run {GRAPH}");
    // Rows with no VisualIndicators: the port's AddIndicators has no retail call (the graph loops over none).
    let bare = ["tut_sksc_01", "tut_sksc_03", "tut_sksc_05", "tut_sksc_06", "tut_sksc_08", "tut_sksc_09", "tut_sksc_10",
        "tut_sksc_11", "tut_sksc_12"];
    assert_eq!(no_indicators, bare, "rows without indicators changed:\n{report}");
    // tut_sksc_09: the export has no intro events, r0's IntroPresentationEvents has one (tut_sksc_08's NIS, b858), so
    // the graph plays an intro the port skips and catches up when it finishes.
    assert_eq!(mismatches, ["tut_sksc_09 step 1", "tut_sksc_09 step 2"], "graph vs port on disc rows:\n{report}");
}

/// A graph that fails mid-run hands the run back to the hand port, which saw the same events.
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn live_driver_falls_back_to_the_port_on_a_graph_error() {
    let Some((root, graph)) = retail_graph() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let p = Params::default();
    let mut side = graph_side(graph, &root, &p, 1, 4.0);
    assert!(side.host.natives.remove("Objectives.ActivateChallengeStartObjectives"));
    let mut driver = TutorialDriver::with_graph("fallback", Tutorial::new(p.clone()), side);
    driver.set_distance(4.0);
    let mut port = Tutorial::new(p);
    port.set_distance(4.0);
    for step in [Step::Start, Step::Ev(Event::HudLoaded)] {
        assert_eq!(driver_step(&mut driver, step), port_step(&mut port, step));
    }
    assert!(driver.on_graph());
    assert_eq!(driver.handle(Event::AssetLoadComplete), port.handle(Event::AssetLoadComplete));
    assert!(!driver.on_graph(), "a missing native stops the graph");
    for step in [Step::Ev(Event::AllObjectivesComplete), results(), Step::Ev(Event::HudContinue)] {
        assert_eq!(driver_step(&mut driver, step), port_step(&mut port, step));
    }
    assert!(port.finished());
}
