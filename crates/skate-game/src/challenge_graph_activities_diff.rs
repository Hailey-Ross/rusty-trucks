//! Differential check of the activity hand port (`skate_core::challenges::activity_run`) against retail's own leaf
//! graphs of `freeskate_ol` from the install, run on the challenge graph VM (research b1088, b1175 section 2). Natives
//! and the call -> `Command` translation are the live runner's (`challenge_graph_activities.rs`); calls with no port
//! twin are listed, not compared.
use std::fmt::Write as _;
use std::path::PathBuf;

use skate_core::challenges::activity_run::{ActivityRun, Command, Event, Lot, Params, State, Variant};
use skate_core::challenges::timers::Timers;

use crate::activity_host::{self, LotRow};
use crate::challenge_graph_activities::{graph_for, ActivityDriver, GraphActivity, Start, Translated, GAP_TAG};
use crate::challenge_graph_runtime::Loaded;
use crate::ftl_host::FtlData;

#[derive(Clone, Copy, Debug)]
enum Step {
    Start,
    Ev(Event),
    Ticks(i32),
}

fn graph_step(side: &mut GraphActivity, step: Step, errors: &mut Vec<String>, log: &mut Vec<String>) -> Translated {
    let mut out = Translated::default();
    let mut take = |s: crate::challenge_graph_activities::Step| {
        out.twins.extend(s.out.twins);
        out.extras.extend(s.out.extras);
        errors.extend(s.errors.iter().map(|e| format!("{e:?}")));
        log.extend(s.log);
    };
    match step {
        Step::Start => take(side.start()),
        Step::Ev(ev) => take(side.handle(ev)),
        Step::Ticks(n) => (0..n).for_each(|_| take(side.tick())),
    }
    out
}

fn port_step(t: &mut ActivityRun, step: Step) -> Vec<Command> {
    match step {
        Step::Start => t.start(),
        Step::Ev(ev) => t.handle(ev),
        Step::Ticks(n) => (0..n).flat_map(|_| t.tick()).collect(),
    }
}

fn driver_step(d: &mut ActivityDriver, step: Step) -> Vec<Command> {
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

/// The lot's state at the start: nothing passed, only this activity left, or the lot passed.
#[derive(Clone, Copy, Debug, PartialEq)]
enum LotState {
    Fresh,
    Last,
    Passed,
}

struct Disc {
    data: Loaded,
    rows: Vec<FtlData>,
    lots: Vec<LotRow>,
}

fn disc(graph: &str) -> Option<Disc> {
    let root = PathBuf::from(std::env::var_os("SKATE3_ASSET_ROOT")?);
    let dir = crate::challenge_graphs::GraphLibrary::retail_folder(&root);
    if !dir.join("index.json").is_file() {
        return None;
    }
    let data = crate::challenge_graph_runtime::load_graph(&root, graph).unwrap();
    let (rows, lots) = activity_host::load(&root);
    Some(Disc { data, rows, lots })
}

impl Disc {
    fn variant_rows(&self, variant: Variant) -> Vec<&FtlData> {
        self.rows.iter().filter(|r| activity_host::variant(r.activity.as_ref().and_then(|a| a.kind)) == Some(variant)).collect()
    }

    fn lot_of(&self, id: &str) -> Option<&LotRow> {
        self.lots.iter().find(|l| l.children.iter().any(|c| c.id == id))
    }

    /// The port's params and the graph's start values for one row in one lot state.
    fn sides(&self, row: &FtlData, variant: Variant, state: LotState) -> Option<(Params, GraphActivity)> {
        let lot = self.lot_of(&row.id)?;
        let children: Vec<String> = lot.children.iter().map(|c| c.id.clone()).collect();
        let (passed, not_passed): (Vec<String>, Vec<String>) = match state {
            LotState::Fresh => (Vec::new(), children.clone()),
            LotState::Last => (children.iter().filter(|c| **c != row.id).cloned().collect(), vec![row.id.clone()]),
            LotState::Passed => (children.iter().cloned().chain([lot.id.clone()]).collect(), Vec::new()),
        };
        let port_lot = Lot { passed: state == LotState::Passed, count: children.len() as u32, not_passed };
        let acc = activity_host::accumulation(row.activity.as_ref().and_then(|a| a.accumulation_type))?;
        let p = activity_host::params(row, variant, acc, Some(port_lot), 0.0);
        let start = Start { passed, ..Default::default() };
        let g = GraphActivity::for_challenge(&row.id, Some(&lot.id), &self.data, start).ok()?;
        Some((p, g))
    }
}

fn to_run(p: &Params) -> Vec<Step> {
    vec![
        Step::Start,
        Step::Ev(Event::HudLoaded),
        Step::Ev(Event::TeleportFinished),
        Step::Ticks(Timers::ticks(p.reposition_delay) + 1),
        Step::Ticks(Timers::ticks(p.countdown_delay) + 1),
        Step::Ticks(Timers::ticks(p.hud_countdown) + 1),
    ]
}

fn owned(p: &Params) -> Vec<Step> {
    vec![
        Step::Ev(Event::ObjectiveComplete { index: 0, completed: 1, sequence: None }),
        Step::Ticks(30),
        Step::Ev(Event::AllObjectivesComplete { sequence_score: 0.0 }),
        Step::Ticks(Timers::ticks(p.end_delay) + 1),
        Step::Ev(Event::HighlightReelComplete),
    ]
}

/// The end of a run for a lot state, from the results to the end options.
fn lot_end(p: &Params, state: LotState) -> Vec<Step> {
    match state {
        LotState::Fresh => vec![Step::Ticks(Timers::ticks(p.progress_delay) + 1), Step::Ticks(Timers::ticks(p.progress_display_time) + 1)],
        LotState::Last => vec![Step::Ticks(Timers::ticks(p.owned_display_time) + 1)],
        LotState::Passed => Vec::new(),
    }
}

struct Scenario {
    name: &'static str,
    lot: LotState,
    steps: Vec<Step>,
}

fn cat(parts: Vec<Vec<Step>>) -> Vec<Step> {
    parts.concat()
}

/// Gap tag: start, the goals completing, the clock running out, leaving the area and coming back, the out of bounds
/// reposition, retry, the pause menu restart and quit, in each lot state.
fn gap_tag_scenarios(p: &Params) -> Vec<Scenario> {
    use Event::*;
    let ev = Step::Ev;
    let b = p.boundary.unwrap_or(0);
    let sc = |name, lot, steps| Scenario { name, lot, steps };
    let clock = Step::Ticks(Timers::ticks(p.time_limit) + 1);
    vec![
        sc("owned_shows_the_lot_progress_then_continue", LotState::Fresh,
            cat(vec![to_run(p), owned(p), lot_end(p, LotState::Fresh), vec![ev(Continue)]])),
        sc("owning_the_last_activity_owns_the_lot", LotState::Last,
            cat(vec![to_run(p), owned(p), lot_end(p, LotState::Last), vec![ev(Continue)]])),
        sc("a_passed_lot_goes_straight_to_the_end_options", LotState::Passed,
            cat(vec![to_run(p), owned(p), vec![ev(Continue)]])),
        sc("the_clock_runs_out_then_retry_and_quit", LotState::Fresh, cat(vec![to_run(p), vec![clock, ev(Retry)],
            to_run(p)[3..].to_vec(), vec![ev(Abandon)]])),
        sc("leaving_the_area_and_coming_back", LotState::Fresh, cat(vec![to_run(p), vec![
            ev(TriggerExit { volume: b }), Step::Ticks(60), ev(TriggerEnter { volume: b }),
            ev(TriggerExit { volume: b }), Step::Ticks(Timers::ticks(p.out_of_bounds_time) + 1), ev(TeleportFinished),
            ev(TriggerEnter { volume: b })], owned(p), lot_end(p, LotState::Fresh), vec![ev(Continue)]])),
        sc("retry_after_owning_runs_again", LotState::Fresh, cat(vec![to_run(p), owned(p), lot_end(p, LotState::Fresh),
            vec![ev(Retry)], to_run(p)[3..].to_vec(), owned(p), lot_end(p, LotState::Fresh), vec![ev(Continue)]])),
        sc("the_pause_menu_restart_mid_run", LotState::Fresh, cat(vec![to_run(p), vec![Step::Ticks(90), ev(Restart)],
            to_run(p)[3..].to_vec(), vec![ev(Abandon)]])),
        sc("quitting_mid_run", LotState::Fresh, cat(vec![to_run(p), vec![Step::Ticks(30), ev(Abandon)]])),
        sc("quitting_in_the_countdown", LotState::Fresh, cat(vec![to_run(p)[..4].to_vec(), vec![ev(Abandon)]])),
    ]
}

fn run_scenarios(graph: &str, variant: Variant, scenarios: fn(&Params) -> Vec<Scenario>, report: &mut String)
    -> (Vec<String>, usize, usize) {
    let Some(d) = disc(graph) else { return (Vec::new(), 0, 0) };
    let row = d
        .variant_rows(variant)
        .into_iter()
        .find(|r| r.boundary.is_some() && d.sides(r, variant, LotState::Fresh).is_some())
        .expect("a disc row with a boundary and a parent lot");
    let _ = writeln!(report, "# {graph} on {}", row.id);
    let (mut mismatches, mut vm_errors, mut compared) = (Vec::new(), 0, 0);
    let p0 = d.sides(row, variant, LotState::Fresh).unwrap().0;
    for sc in scenarios(&p0) {
        let (p, mut side) = d.sides(row, variant, sc.lot).unwrap();
        let mut port = ActivityRun::new(p);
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
                let _ = writeln!(report, "  VM ERROR: {e}");
            }
            for line in log {
                let _ = writeln!(report, "  print: {line}");
            }
        }
        assert!(port.finished() || sc.steps.is_empty(), "{}: the port did not finish", sc.name);
    }
    (mismatches, vm_errors, compared)
}

fn write_report(report: &str) {
    eprintln!("{report}");
    if let Some(path) = std::env::var_os("SKATE_ACTIVITY_DIFF_REPORT") {
        std::fs::write(path, report).unwrap();
    }
}

#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn retail_gap_tag_graph_matches_the_port() {
    if disc(GAP_TAG).is_none() {
        test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing");
    }
    let mut report = String::new();
    let (mismatches, vm_errors, compared) = run_scenarios(GAP_TAG, Variant::GapTag, gap_tag_scenarios, &mut report);
    let _ = writeln!(report, "\nport commands compared: {compared}, steps with a mismatch: {}, VM errors: {vm_errors}", mismatches.len());
    write_report(&report);
    assert_eq!(vm_errors, 0, "the VM could not run the graph:\n{report}");
    assert!(compared > 250, "too few port commands compared ({compared}):\n{report}");
    let pinned: [&str; 0] = [];
    assert_eq!(mismatches, pinned, "graph vs port parity changed:\n{report}");
}

/// The live path: every disc gap tag row through the challenge table (`GraphActivity::for_challenge`), the port from the
/// same row, an owned run to Continue through the driver gives the port's commands.
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn live_driver_on_gap_tag_disc_rows_matches_the_port() {
    let Some(d) = disc(GAP_TAG) else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let (mut checked, mut skipped, mut mismatches) = (Vec::new(), Vec::new(), Vec::new());
    let mut report = String::new();
    for row in d.variant_rows(Variant::GapTag) {
        if d.data.table.provider(&row.id).and_then(|h| d.data.table.state_graph(h)) != Some(d.data.graph_key) {
            skipped.push(format!("{} (not on {GAP_TAG})", row.id));
            continue;
        }
        let Some((p, graph)) = d.sides(row, Variant::GapTag, LotState::Fresh) else {
            skipped.push(format!("{} (no parent lot)", row.id));
            continue;
        };
        let steps = cat(vec![to_run(&p), owned(&p), lot_end(&p, LotState::Fresh), vec![Step::Ev(Event::Continue)]]);
        let mut driver = ActivityDriver::with_graph(&row.id, ActivityRun::new(p.clone()), graph);
        let mut port = ActivityRun::new(p);
        for (i, &step) in steps.iter().enumerate() {
            let ours = driver_step(&mut driver, step);
            let theirs = port_step(&mut port, step);
            if ours != theirs {
                mismatches.push(format!("{} step {i}", row.id));
                let _ = writeln!(report, "{} step {i} {step:?}: graph {ours:?}, port {theirs:?}", row.id);
            }
            assert!(driver.on_graph(), "{} step {i}: the graph stopped", row.id);
        }
        assert!(port.finished(), "{}", row.id);
        checked.push(row.id.clone());
    }
    println!("gap tag disc rows on {GAP_TAG}: {} checked, skipped {skipped:?}\n{report}", checked.len());
    assert_eq!(checked.len() + skipped.len(), d.variant_rows(Variant::GapTag).len());
    // In no lot's children list (OTL.GetOTLChallengeParent has no row to answer; cleanup_challenge reads the parent's
    // OnlineFreeSkateActivities), so the lot list never offers them: they stay on the hand port.
    let unlisted = ["otl_indu_01_gap_02", "otl_indu_02_gap_02", "otl_indu_02_tag_02", "otl_indu_02_tag_03", "otl_univ_01_gap_02",
        "otl_univ_01_gap_03", "otl_univ_01_gap_04", "otl_univ_02_tag_01", "otl_univ_03_tag_02"];
    let no_lot: Vec<String> = unlisted.iter().map(|id| format!("{id} (no parent lot)")).collect();
    assert_eq!(skipped, no_lot);
    assert_eq!(checked.len(), 57, "57 of the 66 gap tag rows run {GAP_TAG}");
    let pinned: [&str; 0] = [];
    assert_eq!(mismatches, pinned, "graph vs port on disc rows:\n{report}");
}

/// A graph that fails mid-run hands the run back to the hand port, which saw the same events.
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn live_driver_falls_back_to_the_port_on_a_graph_error() {
    let Some(d) = disc(GAP_TAG) else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let row = d.variant_rows(Variant::GapTag).into_iter().find(|r| d.sides(r, Variant::GapTag, LotState::Fresh).is_some()).unwrap();
    let (p, mut side) = d.sides(row, Variant::GapTag, LotState::Fresh).unwrap();
    assert!(side.host.natives.remove("AI.PinAI"));
    let mut driver = ActivityDriver::with_graph("fallback", ActivityRun::new(p.clone()), side);
    let mut port = ActivityRun::new(p.clone());
    let steps = to_run(&p);
    for &step in &steps[..3] {
        assert_eq!(driver_step(&mut driver, step), port_step(&mut port, step));
    }
    assert!(driver.on_graph());
    // The reposition delay's expiry enters countdown, which pins the player.
    assert_eq!(driver_step(&mut driver, steps[3]), port_step(&mut port, steps[3]));
    assert!(!driver.on_graph(), "a missing native stops the graph");
    for step in cat(vec![steps[4..].to_vec(), owned(&p), lot_end(&p, LotState::Fresh), vec![Step::Ev(Event::Continue)]]) {
        assert_eq!(driver_step(&mut driver, step), port_step(&mut port, step));
    }
    assert!(port.finished());
}

/// Which online / team natives the offline owned run reaches: each one removed in turn, a reached one stops the VM.
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn the_offline_run_reaches_these_online_natives() {
    let Some(d) = disc(GAP_TAG) else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let row = d.variant_rows(Variant::GapTag).into_iter().find(|r| d.sides(r, Variant::GapTag, LotState::Fresh).is_some()).unwrap();
    let online = ["Challenge.GetGameMode", "ChallengeManager.GetSkaterCount", "Online.GetSkaterName", "Online.GetTeam",
        "Online.IsOnline", "Online.IsPlayerDisconnected", "Online.IsTeamChallenge", "Online.LeaveGame",
        "Online.OnlineChallengeComplete", "Online.SetLeaderboardTime", "SimulPlay.IsInSimulPlay", "Teams.GetName",
        "HUD2.ShowTeamCentralMessage", "HUD2.DPOSetTeamColour", "HUD2.DPOSetHighlight", "HUD2.DPOSetIcon", "HUD2.DPOSetStatus"];
    let mut reached = Vec::new();
    for name in online {
        let (p, mut side) = d.sides(row, Variant::GapTag, LotState::Fresh).unwrap();
        assert!(side.host.natives.remove(name), "{name} is registered");
        let steps = cat(vec![to_run(&p), owned(&p), lot_end(&p, LotState::Fresh), vec![Step::Ev(Event::Continue)]]);
        let (mut errors, mut log) = (Vec::new(), Vec::new());
        for step in steps {
            graph_step(&mut side, step, &mut errors, &mut log);
        }
        if !errors.is_empty() {
            reached.push(name);
        }
    }
    println!("online natives reached offline: {reached:?}");
    assert_eq!(reached, ["Challenge.GetGameMode", "Online.GetSkaterName", "Online.GetTeam", "Online.IsOnline",
        "Online.IsPlayerDisconnected", "Online.OnlineChallengeComplete", "Online.SetLeaderboardTime", "SimulPlay.IsInSimulPlay"]);
}

#[test]
fn only_the_ported_leaves_have_a_graph() {
    assert_eq!(graph_for(Variant::GapTag), Some(GAP_TAG));
    assert_eq!(graph_for(Variant::Accumulation), None);
}
