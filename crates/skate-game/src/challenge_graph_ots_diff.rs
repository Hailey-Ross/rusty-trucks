//! Differential check of the own the spot hand port (`skate_core::challenges::ots`) against retail's own graph
//! `ownthespot_shared_mlui` from the install, run on the challenge graph VM (research b1169 section 3, b1170).
//! The natives and the call -> `Command` translation are the live runner's (`challenge_graph_ots.rs`); the recorded
//! calls are compared with the port step by step. Calls with no port twin are listed, not compared.
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Arc;

use skate_core::challenges::graph_vm::runner::{Graph, Runner};
use skate_core::challenges::graph_vm::value::{Heap, UserdataKind, Value};
use skate_core::challenges::graph_vm::VmError;
use skate_core::challenges::ots::{Command, Event, Ots, Params, State};
use skate_core::challenges::timers::Timers;

use crate::challenge_graph_host::NativeRegistry;
use crate::challenge_graph_ots::{GraphOts, OtsDriver, Translated, GRAPH};
use crate::challenge_graphs::GraphLibrary;

const BOUNDARY: u64 = 0x0008_B0CD_03E3_8706;
const SCORING_BOUNDARY: u64 = BOUNDARY + 1;
const PLAYER: f32 = 1.0;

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

#[derive(Clone, Copy, Debug)]
enum Step {
    Start,
    Ev(Event),
    Ticks(i32),
}

/// The graph side with r0 = a table holding the port's params (not a disc row).
fn graph_side(graph: Graph, root: &PathBuf, personal_best: i32, intro_seen: bool) -> GraphOts {
    let mut registry = NativeRegistry::retail();
    assert_eq!(registry.load_enums(&[GraphLibrary::retail_folder(root)]), Ok(1), "the install's enums.json");
    let mut runner = Runner::new().unwrap();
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
    GraphOts::new(Arc::new(graph), registry, runner, None, PLAYER, personal_best, intro_seen).unwrap()
}

fn graph_step(side: &mut GraphOts, step: Step, errors: &mut Vec<VmError>, log: &mut Vec<String>) -> Translated {
    let mut out = Translated::default();
    let mut take = |s: crate::challenge_graph_ots::Step| {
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
fn retail_ots_graph_matches_the_port() {
    let Some((root, graph)) = retail_graph() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let mut report = String::new();
    let (mut mismatches, mut vm_errors, mut compared) = (Vec::new(), 0, 0);
    for sc in scenarios() {
        let mut side = graph_side(graph.clone(), &root, sc.personal_best, sc.intro_seen);
        let mut ots = Ots::new(params(), sc.personal_best, sc.intro_seen);
        let _ = writeln!(report, "## {}", sc.name);
        for (i, &step) in sc.steps.iter().enumerate() {
            let (mut errors, mut log) = (Vec::new(), Vec::new());
            let t = graph_step(&mut side, step, &mut errors, &mut log);
            let port = port_step(&mut ots, step);
            let (gs, ps) = (side.state().to_string(), snake(ots.state()));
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
    if let Some(path) = std::env::var_os("SKATE_OTS_DIFF_REPORT") {
        std::fs::write(path, &report).unwrap();
    }
    assert_eq!(vm_errors, 0, "the VM could not run the graph:\n{report}");
    assert!(compared > 100, "too few port commands compared ({compared}):\n{report}");
    // b1170: the graph's global restartchallenge still runs after complete; the port drops events once finished.
    assert_eq!(mismatches, ["quitting_abandons step 3"], "graph vs port parity changed:\n{report}");
}

/// The live driver in graph mode (what challenges.rs runs with Graph Own The Spot on) hands out the same commands as
/// the hand port, and stays on the graph.
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn live_driver_on_the_graph_matches_the_port() {
    let Some((root, graph)) = retail_graph() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let picked = ["owning_it_completes_as_owned_after_the_reel", "out_of_bounds_expiry_abandons",
        "killing_it_completes_as_killed_and_reads_the_display_times_crossed", "a_bail_pauses_and_resets"];
    for sc in scenarios().into_iter().filter(|s| picked.contains(&s.name)) {
        let side = graph_side(graph.clone(), &root, sc.personal_best, sc.intro_seen);
        let mut driver = OtsDriver::with_graph(sc.name, Ots::new(params(), sc.personal_best, sc.intro_seen), side);
        let mut port = Ots::new(params(), sc.personal_best, sc.intro_seen);
        for (i, &step) in sc.steps.iter().enumerate() {
            let ours = match step {
                Step::Start => driver.start(),
                Step::Ev(ev) => driver.handle(ev),
                Step::Ticks(n) => (0..n).flat_map(|_| driver.tick()).collect(),
            };
            assert_eq!(ours, port_step(&mut port, step), "{} step {i}", sc.name);
            assert!(driver.on_graph(), "{} step {i}: the graph stopped", sc.name);
            assert_eq!(driver.personal_best(), port.personal_best(), "{} step {i}", sc.name);
            assert_eq!(driver.out_of_bounds_ticks(), port.out_of_bounds_ticks(), "{} step {i}", sc.name);
        }
        assert_eq!(port.finished(), sc.name != "a_bail_pauses_and_resets", "{}", sc.name);
    }
}

/// The live path: r0 = each disc own the spot row through the challenge table (`GraphOts::for_challenge`), the port
/// from the same row in challenges.json; an owned win and an out-of-bounds abandon give the same commands.
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn live_driver_on_disc_rows_matches_the_port() {
    let Some((root, _)) = retail_graph() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let data = crate::challenge_graph_runtime::load_graph(&root, GRAPH).unwrap();
    let rows: Vec<_> = crate::challenges::load(&root).unwrap().into_iter()
        .filter(|c| data.table.provider(&c.id).and_then(|h| data.table.state_graph(h)) == Some(data.graph_key))
        .collect();
    assert!(!rows.is_empty(), "no challenge row runs {GRAPH}");
    let mut checked = 0;
    for c in &rows {
        let p = crate::challenges::params(c).unwrap();
        let (oob, owned) = (p.out_of_bounds_time, p.owned_points);
        let scenarios: [Vec<Step>; 2] = [
            vec![Step::Start, Step::Ev(Event::HudLoaded), Step::Ev(Event::AllObjectivesComplete { points: owned }),
                ticks(5.0), Step::Ev(Event::HighlightReelComplete)],
            vec![Step::Start, Step::Ev(Event::HudLoaded), Step::Ev(Event::TriggerExit { volume: p.boundary }), expire(oob)],
        ];
        for steps in scenarios {
            let graph = GraphOts::for_challenge(&c.id, &data, 0, true).unwrap();
            let mut driver = OtsDriver::with_graph(&c.id, Ots::new(p.clone(), 0, true), graph);
            let mut port = Ots::new(p.clone(), 0, true);
            for (i, &step) in steps.iter().enumerate() {
                let ours = match step {
                    Step::Start => driver.start(),
                    Step::Ev(ev) => driver.handle(ev),
                    Step::Ticks(n) => (0..n).flat_map(|_| driver.tick()).collect(),
                };
                assert_eq!(ours, port_step(&mut port, step), "{} step {i} {step:?}", c.id);
                assert!(driver.on_graph(), "{} step {i}: the graph stopped", c.id);
            }
            assert!(port.finished(), "{}", c.id);
        }
        checked += 1;
    }
    println!("own the spot disc rows on {GRAPH}: {checked}");
}

/// A graph that fails mid-run hands the run back to the hand port, which saw the same events.
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn live_driver_falls_back_to_the_port_on_a_graph_error() {
    let Some((root, graph)) = retail_graph() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let mut side = graph_side(graph, &root, 0, true);
    assert!(side.host.natives.remove("Objectives.GetAccumulatedPoints"));
    let mut driver = OtsDriver::with_graph("fallback", Ots::new(params(), 0, true), side);
    let mut port = Ots::new(params(), 0, true);
    assert_eq!(driver.start(), port.start());
    assert_eq!(driver.handle(Event::HudLoaded), port.handle(Event::HudLoaded));
    assert!(driver.on_graph());
    let win = Event::AllObjectivesComplete { points: 1200 };
    assert_eq!(driver.handle(win), port.handle(win));
    assert!(!driver.on_graph(), "a missing native stops the graph");
    for _ in 0..Timers::ticks(3.5) {
        assert_eq!(driver.tick(), port.tick());
    }
}
