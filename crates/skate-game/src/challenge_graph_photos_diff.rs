//! Differential check of the photo hand port (`skate_core::challenges::film_run`, photo kinds) against retail's
//! `photo_skate2` from the install (objectives_shared with its own challenge_cleanup and display_photo), run on the
//! challenge graph VM through the live runner's natives and translation (`challenge_graph_films.rs`).
use std::fmt::Write as _;
use std::path::PathBuf;

use skate_core::challenges::film_run::{Command, Event, FilmRun, Kind, Params, State};
use skate_core::challenges::timers::Timers;

use crate::challenge_graph_films::{FilmDriver, GraphFilm, Translated, PHOTO_GRAPH};
use crate::challenge_graph_runtime::Loaded;
use crate::ftl_host::FtlData;

#[derive(Clone, Copy, Debug)]
enum Step {
    Start,
    Ev(Event),
    Ticks(i32),
}

fn graph_step(side: &mut GraphFilm, step: Step, errors: &mut Vec<String>, log: &mut Vec<String>) -> Translated {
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
    }
    out
}

fn port_step(t: &mut FilmRun, step: Step) -> Vec<Command> {
    match step {
        Step::Start => t.start(),
        Step::Ev(ev) => t.handle(ev),
        Step::Ticks(n) => (0..n).flat_map(|_| t.tick()).collect(),
    }
}

fn driver_step(d: &mut FilmDriver, step: Step) -> Vec<Command> {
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
    match out.as_str() {
        "wait_for_asset_load" => "wait_for_assetload".into(),
        _ => out,
    }
}

struct Disc {
    data: Loaded,
    rows: Vec<FtlData>,
}

fn disc() -> Option<Disc> {
    let root = PathBuf::from(std::env::var_os("SKATE3_ASSET_ROOT")?);
    let dir = crate::challenge_graphs::GraphLibrary::retail_folder(&root);
    if !dir.join("index.json").is_file() {
        return None;
    }
    let data = crate::challenge_graph_runtime::load_graph(&root, PHOTO_GRAPH).unwrap();
    let rows = crate::ftl_host::load(&root);
    Some(Disc { data, rows })
}

impl Disc {
    fn photos(&self) -> Vec<&FtlData> {
        self.rows.iter().filter(|r| crate::ftl_host::kind(r).photo()).collect()
    }

    fn sides(&self, row: &FtlData) -> Option<(Params, GraphFilm)> {
        let p = crate::ftl_host::params(row);
        let start = crate::challenge_graph_films::Start { failure_text: Some("ID_PHOTO_DIFF_FAILURE".into()),
            ..crate::challenge_graph_films::start_for(row, &p) };
        let g = GraphFilm::for_challenge(&row.id, &self.data, start, crate::challenge_graph_films::texts(row)).ok()?;
        Some((p, g))
    }
}

fn to_run(p: &Params) -> Vec<Step> {
    let mut steps = vec![Step::Start, Step::Ev(Event::HudLoaded)];
    if p.intro_events {
        steps.push(Step::Ev(Event::PresentationFinished));
    }
    steps.push(Step::Ev(Event::AssetsLoaded));
    if p.kind != Kind::AnywherePhoto {
        steps.push(Step::Ev(Event::TeleportFinished));
        steps.push(Step::Ticks(Timers::ticks(p.countdown_delay) + 1));
    }
    steps.push(Step::Ticks(Timers::ticks(p.prefilm_time) + 1));
    steps
}

fn cat(parts: Vec<Vec<Step>>) -> Vec<Step> {
    parts.concat()
}

/// The shot meets the goal, the banner, the photo NIS to its pick point, the pick made.
fn shot_to_end(p: &Params) -> Vec<Step> {
    vec![Step::Ev(Event::ObjectiveComplete { killed: false, last: true }), Step::Ev(Event::AllObjectivesComplete { killed: false }),
        Step::Ticks(Timers::ticks(p.owned_pending) + 1), Step::Ticks(Timers::ticks(p.owned_display_time) + 1),
        Step::Ev(Event::NisChallengeNotify), Step::Ev(Event::NisComplete)]
}

struct Scenario {
    name: &'static str,
    steps: Vec<Step>,
}

fn scenarios(p: &Params) -> Vec<Scenario> {
    use Event::*;
    let ev = Step::Ev;
    let b = p.boundary.unwrap_or(0);
    let sc = |name, steps| Scenario { name, steps };
    let rerun = to_run(p)[2..].to_vec();
    let failed_to_end = vec![Step::Ticks(Timers::ticks(p.central_message_delay) + 1)];
    let mut out = vec![
        sc("shot_meets_the_goal_then_continue", cat(vec![to_run(p), shot_to_end(p), vec![ev(Continue)]])),
        sc("killed_it_shot_then_continue", cat(vec![to_run(p), vec![ev(ObjectiveComplete { killed: true, last: true }),
            ev(AllObjectivesComplete { killed: true }), Step::Ticks(Timers::ticks(p.killed_display_time) + 1),
            ev(NisChallengeNotify), ev(NisComplete), ev(Continue)]])),
        sc("shot_misses_then_meets", cat(vec![to_run(p), vec![ev(ObjectiveFailed { killed: false }),
            Step::Ticks(Timers::ticks(p.objective_failed_delay) + 1)], shot_to_end(p), vec![ev(Continue)]])),
        sc("scored_too_low_rearms_then_meets", cat(vec![to_run(p), vec![ev(NotEnoughPoints), Step::Ticks(2)], shot_to_end(p),
            vec![ev(Continue)]])),
        sc("left_the_photo_boundary_fails_then_retry_and_quit", cat(vec![to_run(p), vec![ev(LeftScoringBoundary { killed: false })], failed_to_end.clone(),
            vec![ev(Retry)], rerun.clone(), vec![ev(Abandon)]])),
        sc("time_out_fails", cat(vec![to_run(p), vec![Step::Ticks(Timers::ticks(p.total_film_time) + 1)], failed_to_end.clone(),
            vec![ev(Continue)]])),
        sc("wipeout_then_meets", cat(vec![to_run(p), vec![ev(Wipeout), Step::Ticks(Timers::ticks(p.wipeout_delay) + 1)],
            shot_to_end(p), vec![ev(Continue)]])),
        sc("session_marker_resets", cat(vec![to_run(p), vec![ev(ObjectiveComplete { killed: false, last: false }), ev(UseMarker),
            Step::Ticks(Timers::ticks(p.marker_reset_delay) + 1)], shot_to_end(p), vec![ev(Continue)]])),
        sc("retry_after_the_shot_runs_again", cat(vec![to_run(p), shot_to_end(p), vec![ev(Retry)], rerun.clone(), shot_to_end(p),
            vec![ev(Continue)]])),
        sc("pause_menu_restart_mid_run", cat(vec![to_run(p), vec![Step::Ticks(90), ev(RestartChallenge)], rerun, vec![ev(Abandon)]])),
        sc("quitting_mid_run", cat(vec![to_run(p), vec![Step::Ticks(30), ev(Abandon)]])),
        sc("quitting_in_the_countdown", cat(vec![to_run(p)[..2].to_vec(), vec![ev(Abandon)]])),
    ];
    if p.boundary.is_some() {
        out.push(sc("leaving_the_area_out_of_bounds", cat(vec![to_run(p), vec![ev(TriggerExit { volume: b }), Step::Ticks(60),
            ev(TriggerEnter { volume: b, competitor: 0 }), ev(TriggerExit { volume: b }),
            Step::Ticks(Timers::ticks(p.out_of_bounds_time) + 1)], shot_to_end(p), vec![ev(Continue)]])));
    }
    out
}

fn run_row(d: &Disc, row: &FtlData, report: &mut String) -> (Vec<String>, usize, usize) {
    let (mut mismatches, mut vm_errors, mut compared) = (Vec::new(), 0, 0);
    let p0 = d.sides(row).unwrap().0;
    let _ = writeln!(report, "# {PHOTO_GRAPH} on {} ({:?})", row.id, p0.kind);
    for sc in scenarios(&p0) {
        if sc.name == "killed_it_shot_then_continue" && row.objectives.killed.is_empty() {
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

fn write_report(kind: Kind, report: &str) {
    if let Some(path) = std::env::var_os("SKATE_PHOTO_DIFF_REPORT") {
        std::fs::write(format!("{}.{kind:?}", path.to_string_lossy()), report).unwrap();
    } else {
        eprintln!("{report}");
    }
}

fn graph_matches_the_port(kind: Kind, min_compared: usize, pinned: &[&str]) {
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let row = d.photos().into_iter().find(|r| crate::ftl_host::kind(r) == kind && (kind == Kind::AnywherePhoto || r.boundary.is_some())
        && (kind == Kind::AnywherePhoto || !r.objectives.killed.is_empty()) && d.sides(r).is_some()).expect("a disc photo row");
    let mut report = String::new();
    let (mismatches, vm_errors, compared) = run_row(&d, row, &mut report);
    let _ = writeln!(report, "\nport commands compared: {compared}, steps with a mismatch: {}, VM errors: {vm_errors}", mismatches.len());
    write_report(kind, &report);
    assert_eq!(vm_errors, 0, "the VM could not run the graph:\n{report}");
    assert!(compared > min_compared, "too few port commands compared ({compared}):\n{report}");
    assert_eq!(mismatches, pinned, "graph vs port parity changed:\n{report}");
}

#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn retail_photo_graph_matches_the_port() {
    // challenge_running.leftobjectivescoringboundary@11-18 returns for SpotPhoto / AnywherePhoto; the port fails the
    // shot. A restart passes wait_for_assetload at once, as for films.
    graph_matches_the_port(Kind::Photo, 150, &["photo_dwtn_01 left_the_photo_boundary_fails_then_retry_and_quit step 7",
        "photo_dwtn_01 retry_after_the_shot_runs_again step 13", "photo_dwtn_01 retry_after_the_shot_runs_again step 14",
        "photo_dwtn_01 retry_after_the_shot_runs_again step 15", "photo_dwtn_01 pause_menu_restart_mid_run step 8",
        "photo_dwtn_01 pause_menu_restart_mid_run step 9", "photo_dwtn_01 pause_menu_restart_mid_run step 10"]);
}

#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn retail_anywhere_photo_graph_matches_the_port() {
    // objectivefailed shows the objective's failure text and the photo branch re-arms (ResetObjectives after
    // ObjectiveFailedTimerID) whatever C.AllowObjectiveFailure; the port does neither for an anywhere photo. The
    // boundary and the restart as for spot photos.
    graph_matches_the_port(Kind::AnywherePhoto, 100, &["photo_anyw_01 shot_misses_then_meets step 4",
        "photo_anyw_01 shot_misses_then_meets step 5", "photo_anyw_01 left_the_photo_boundary_fails_then_retry_and_quit step 4",
        "photo_anyw_01 retry_after_the_shot_runs_again step 10", "photo_anyw_01 retry_after_the_shot_runs_again step 11",
        "photo_anyw_01 pause_menu_restart_mid_run step 5", "photo_anyw_01 pause_menu_restart_mid_run step 6"]);
}

fn owned_run(p: &Params) -> Vec<Step> {
    cat(vec![to_run(p), shot_to_end(p), vec![Step::Ev(Event::Continue)]])
}

/// The live path: every disc photo row through the challenge table, the port from the same row, a shot to Continue
/// through the driver gives the port's commands.
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn live_driver_on_photo_disc_rows_matches_the_port() {
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let (mut checked, mut skipped, mut mismatches) = (Vec::new(), Vec::new(), Vec::new());
    let mut report = String::new();
    for row in d.photos() {
        if d.data.table.provider(&row.id).and_then(|h| d.data.table.state_graph(h)) != Some(d.data.graph_key) {
            skipped.push(format!("{} (not on {PHOTO_GRAPH})", row.id));
            continue;
        }
        let Some((p, side)) = d.sides(row) else {
            skipped.push(format!("{} (no graph run)", row.id));
            continue;
        };
        if p.competitors > 0 {
            skipped.push(format!("{} (competitors)", row.id));
            continue;
        }
        let texts = side.texts.clone();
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
    println!("photo disc rows on {PHOTO_GRAPH}: {} checked, skipped {skipped:?}\n{report}", checked.len());
    assert_eq!(checked.len() + skipped.len(), d.photos().len());
    assert!(skipped.is_empty(), "{skipped:?}");
    assert_eq!(checked.len(), 32, "{checked:?}");
    let pinned: [&str; 0] = [];
    assert_eq!(mismatches, pinned, "graph vs port on disc rows:\n{report}");
}

/// A graph that fails mid-run hands the run back to the hand port, which saw the same events.
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn live_photo_driver_falls_back_to_the_port_on_a_graph_error() {
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let row = d.photos().into_iter().find(|r| d.sides(r).is_some()).expect("a disc photo row");
    let (p, mut side) = d.sides(row).unwrap();
    assert!(side.host.natives.remove("FrontEnd.OpenPhotoSelection"));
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

/// Which online natives the offline photo run reaches: each one removed in turn, a reached one stops the VM.
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn the_offline_photo_run_reaches_these_online_natives() {
    let online = ["Online.GetLocalPlayerID", "Online.IsOnline", "SimulPlay.IsInSimulPlay", "SimulPlay.SimulPlayPlayerComplete",
        "SimulPlay.GetSimulPlayCompletionType", "SimulPlay.BeginSimulPlay", "SimulPlay.RegisterHUD", "FrontEnd.Results_SetNumPlayers"];
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    for kind in [Kind::Photo, Kind::AnywherePhoto] {
        let row = d.photos().into_iter().find(|r| crate::ftl_host::kind(r) == kind && d.sides(r).is_some()).unwrap();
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
        let expected = vec!["Online.GetLocalPlayerID", "SimulPlay.IsInSimulPlay", "FrontEnd.Results_SetNumPlayers"];
        assert_eq!(reached, expected, "{kind:?}");
    }
}
