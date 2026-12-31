//! Follow the leader on `objectives_shared` against the hand port (`film_run`, Kind::Follow): the scenarios of
//! challenge_graph_films_diff.rs's runner over the six disc rows, the live driver, the fallback and the online natives.
use std::fmt::Write as _;

use skate_core::challenges::film_run::{Command, Event, FilmRun, Kind, Params, State};
use skate_core::challenges::timers::Timers;

use crate::challenge_graph_films::{translate, Fold, RowTexts, FilmDriver, GRAPH};
use crate::challenge_graph_films_diff::{cat, disc, driver_step, graph_step, port_step, run_row, to_run, write_report, Disc, Scenario, Step};
use crate::challenge_graph_host::{Arg, GraphCommand};
use crate::ftl_host::FtlData;

fn owned_to_end(p: &Params) -> Vec<Step> {
    vec![Step::Ev(Event::ObjectiveComplete { killed: false, last: true }), Step::Ev(Event::AllObjectivesComplete { killed: false }),
        Step::Ticks(Timers::ticks(p.owned_pending) + 1), Step::Ticks(Timers::ticks(p.owned_display_time) + 1),
        Step::Ev(Event::HighlightReelComplete)]
}

/// The run again after a restart: from the asset wait on.
fn rerun(p: &Params) -> Vec<Step> {
    to_run(p).into_iter().skip_while(|s| !matches!(s, Step::Assets { .. })).collect()
}

fn scenarios(p: &Params) -> Vec<Scenario> {
    use Event::*;
    let ev = Step::Ev;
    let end = p.ftl_end_volume.unwrap_or(0);
    let sc = |name, steps| Scenario { name, steps };
    vec![
        sc("following_owned_then_continue", cat(vec![to_run(p), vec![Step::Ticks(60)], owned_to_end(p), vec![ev(Continue)]])),
        sc("leader_reaches_the_end_then_owned", cat(vec![to_run(p), vec![Step::Ticks(120), ev(TriggerEnter { volume: end, competitor: 1 }),
            Step::Ticks(60)], owned_to_end(p), vec![ev(Continue)]])),
        sc("leader_finishes_and_the_window_runs_out", cat(vec![to_run(p), vec![ev(TriggerEnter { volume: end, competitor: 1 }),
            Step::Ticks(Timers::ticks(p.ftl_window) + 1), Step::Ticks(Timers::ticks(p.central_message_delay) + 1), ev(Continue)]])),
        sc("losing_the_leader_fails_then_retry_and_quit", cat(vec![to_run(p), vec![ev(ObjectiveFailed { killed: false }),
            Step::Ticks(Timers::ticks(p.central_message_delay) + 1), ev(Retry)], rerun(p), vec![ev(Abandon)]])),
        sc("bail_rides_on_then_owned", cat(vec![to_run(p), vec![ev(Wipeout), Step::Ticks(Timers::ticks(p.wipeout_delay) + 1)],
            owned_to_end(p), vec![ev(Continue)]])),
        sc("player_or_second_leader_in_the_end_volume", cat(vec![to_run(p), vec![ev(TriggerEnter { volume: end, competitor: 0 }),
            ev(TriggerEnter { volume: end, competitor: 2 }), Step::Ticks(60), ev(Abandon)]])),
        sc("leaving_an_area_without_a_boundary", cat(vec![to_run(p), vec![ev(TriggerExit { volume: 0x1234 }),
            Step::Ticks(Timers::ticks(p.out_of_bounds_time) + 1), ev(Abandon)]])),
        sc("session_marker", cat(vec![to_run(p), vec![ev(UseMarker), Step::Ticks(Timers::ticks(p.marker_reset_delay) + 1),
            Step::Ticks(30), ev(Abandon)]])),
        sc("retry_after_owning_runs_again", cat(vec![to_run(p), owned_to_end(p), vec![ev(Retry)], rerun(p), owned_to_end(p), vec![ev(Continue)]])),
        sc("pause_menu_restart_mid_run", cat(vec![to_run(p), vec![Step::Ticks(90), ev(RestartChallenge)], rerun(p), vec![ev(Abandon)]])),
        sc("quitting_mid_run", cat(vec![to_run(p), vec![Step::Ticks(30), ev(Abandon)]])),
        // the pause menu opens in the countdown (countdown.stateenter@5): quitting is possible from its teleport on
        sc("quitting_in_the_countdown", cat(vec![to_run(p)[..to_run(p).len() - 2].to_vec(), vec![ev(Abandon)]])),
    ]
}

#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn retail_ftl_graph_matches_the_port_on_every_disc_row() {
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let rows = d.follows();
    assert_eq!(rows.len(), 6, "the disc's follow the leader rows");
    let (mut report, mut all, mut errors, mut compared) = (String::new(), Vec::new(), 0, 0);
    for row in rows {
        assert!(d.sides(row).is_some(), "{}: no graph run", row.id);
        let (m, e, c) = run_row(&d, row, scenarios, &mut report);
        all.extend(m);
        errors += e;
        compared += c;
    }
    let _ = writeln!(report, "\nport commands compared: {compared}, steps with a mismatch: {}, VM errors: {errors}", all.len());
    write_report(Kind::Follow, &report);
    assert_eq!(errors, 0, "the VM could not run the graph:\n{report}");
    assert!(compared > 1000, "too few port commands compared ({compared})");
    assert_eq!(all, pinned_rows(), "graph vs port parity changed:\n{report}");
}

/// A restart (end_options.hudretry, global restartchallenge) passes wait_for_assetload at once, as
/// IsChallengeAssetLoadComplete stays true, so the countdown's enter commands come in the restart's step; the port waits
/// for the host's AssetsLoaded (same frame in the host). The restart step and the asset step, one later with an intro.
fn pinned_rows() -> Vec<String> {
    let mut out = Vec::new();
    for (row, intro) in [("ftl_dwtn_01", 1), ("ftl_indu_01", 1), ("ftl_indu_02", 0), ("ftl_univ_01", 1), ("ftl_univ_02", 0), ("ftl_univ_03", 0)] {
        for (scenario, step) in [("losing_the_leader_fails_then_retry_and_quit", 8), ("retry_after_owning_runs_again", 11),
            ("pause_menu_restart_mid_run", 7)] {
            out.extend([step, step + 1].map(|s| format!("{row} {scenario} step {}", s + intro)));
        }
    }
    out
}

fn live_runs(p: &Params) -> Vec<(&'static str, Vec<Step>)> {
    let end = p.ftl_end_volume.unwrap_or(0);
    vec![
        ("owned", cat(vec![to_run(p), owned_to_end(p), vec![Step::Ev(Event::Continue)]])),
        ("window", cat(vec![to_run(p), vec![Step::Ev(Event::TriggerEnter { volume: end, competitor: 1 }),
            Step::Ticks(Timers::ticks(p.ftl_window) + 1), Step::Ticks(Timers::ticks(p.central_message_delay) + 1),
            Step::Ev(Event::Continue)]])),
    ]
}

/// The live path: each follow the leader row through the challenge table, the driver against the port from the same row.
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn live_driver_on_ftl_disc_rows_matches_the_port() {
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let (mut checked, mut mismatches, mut report) = (Vec::new(), Vec::new(), String::new());
    for row in d.follows() {
        assert_eq!(d.data.table.provider(&row.id).and_then(|h| d.data.table.state_graph(h)), Some(d.data.graph_key), "{} on {GRAPH}", row.id);
        for (name, steps) in live_runs(&crate::ftl_host::params(row)) {
            let (p, side) = d.sides(row).unwrap();
            let texts = side.texts.clone();
            let mut driver = FilmDriver::with_graph(&row.id, FilmRun::new(p.clone()), side);
            let mut port = FilmRun::new(p.clone());
            for (i, &step) in steps.iter().enumerate() {
                let ours = driver_step(&mut driver, step);
                let theirs = texts.audible(&port_step(&mut port, step));
                if ours != theirs {
                    mismatches.push(format!("{} {name} step {i}", row.id));
                    let _ = writeln!(report, "{} {name} step {i} {step:?}: graph {ours:?}, port {theirs:?}", row.id);
                }
                assert!(driver.on_graph(), "{} {name} step {i}: the graph stopped", row.id);
            }
            assert_eq!(port.state(), State::Complete, "{} {name}", row.id);
            assert_eq!(driver.state(), State::Complete, "{} {name}", row.id);
        }
        checked.push(row.id.clone());
    }
    println!("follow the leader rows on {GRAPH}: {checked:?}\n{report}");
    assert_eq!(checked.len(), 6);
    assert_eq!(mismatches, Vec::<String>::new(), "graph vs port on disc rows:\n{report}");
}

fn first(d: &Disc) -> &FtlData {
    d.follows().into_iter().next().expect("a follow the leader row")
}

/// A graph that fails mid-run (the distance updates' native gone) hands the run back to the port.
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn live_ftl_driver_falls_back_to_the_port_on_a_graph_error() {
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let row = first(&d);
    let (p, mut side) = d.sides(row).unwrap();
    assert!(side.host.natives.remove("FollowTheLeader.StartDistanceUpdates"));
    let mut driver = FilmDriver::with_graph("fallback", FilmRun::new(p.clone()), side);
    let mut port = FilmRun::new(p.clone());
    let mut stopped = false;
    for (_, steps) in live_runs(&p).into_iter().take(1) {
        for step in steps {
            let ours = driver_step(&mut driver, step);
            let theirs = port_step(&mut port, step);
            if !driver.on_graph() {
                assert_eq!(ours, theirs, "{step:?}");
            }
            stopped |= !driver.on_graph();
        }
    }
    assert!(stopped, "a missing native stops the graph");
    assert_eq!(port.state(), State::Complete);
}

/// Which online natives the offline follow the leader runs reach: each one removed in turn, a reached one stops the VM.
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn the_offline_ftl_run_reaches_these_online_natives() {
    let online = ["Online.GetLocalPlayerID", "Online.IsOnline", "SimulPlay.IsInSimulPlay", "SimulPlay.SimulPlayPlayerComplete",
        "SimulPlay.GetSimulPlayCompletionType", "SimulPlay.BeginSimulPlay", "SimulPlay.RegisterHUD", "FrontEnd.Results_SetNumPlayers"];
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let row = first(&d);
    let mut reached = Vec::new();
    for name in online {
        let (p, mut side) = d.sides(row).unwrap();
        if !side.host.natives.remove(name) {
            continue;
        }
        let (mut errors, mut log) = (Vec::new(), Vec::new());
        for (_, steps) in live_runs(&p) {
            for step in steps {
                graph_step(&mut side, step, &mut errors, &mut log);
            }
        }
        if !errors.is_empty() {
            reached.push(name);
        }
    }
    println!("{}: online natives reached offline: {reached:?}", row.id);
    assert_eq!(reached, vec!["Online.GetLocalPlayerID", "SimulPlay.IsInSimulPlay", "FrontEnd.Results_SetNumPlayers"]);
}

fn call(native: &str, args: Vec<Arg>) -> GraphCommand {
    GraphCommand { native: native.into(), args, handle: None }
}

/// The AI calls fold to the port's one command for every competitor: the first competitor (LocalPlayerID + 1) stands
/// for them all, the PinAI of a triggerentercollision is the leader at the end.
#[test]
fn ai_natives_fold_to_the_ports_competitor_commands() {
    let texts = RowTexts::default();
    let none = |_: u64| None;
    let fold = |trigger| Fold { player: 1.0, owned: None, killed: None, killed_result: false, completing_killed: false,
        failure_text: None, texts: &texts, light_field: &none, trigger, follow: true };
    let n = |x: f32| vec![Arg::Num(x)];
    let spawn = [call("AI.EnterAiBasedChallenge", vec![]), call("AI.SpawnAIAtLocation", n(2.0)), call("AI.SpawnAIAtLocation", n(3.0))];
    let t = translate(&spawn, &fold(false));
    assert_eq!(t.twins, vec![Command::SpawnAi]);
    assert_eq!(t.extras.len(), 2, "{:?}", t.extras);
    let t = translate(&[call("AI.SpawnAIAtLocation", n(2.0)), call("AI.RepositionAI", n(2.0))], &fold(false));
    assert_eq!(t.twins, vec![Command::RespawnAiAtStart, Command::RespawnAiAtStart]);
    let t = translate(&[call("AI.UnpinAI", n(1.0)), call("AI.UnpinAI", n(2.0)), call("AI.StartPath", n(2.0)), call("AI.UnpinAI", n(3.0)),
        call("AI.StartPath", n(3.0))], &fold(false));
    assert_eq!(t.twins, vec![Command::PinPlayer(false), Command::PinAi(false), Command::StartAiPaths]);
    assert_eq!(translate(&[call("AI.PinAI", n(2.0))], &fold(false)).twins, vec![Command::PinAi(true)]);
    assert_eq!(translate(&[call("AI.PinAI", n(2.0))], &fold(true)).twins, vec![Command::PinLeader]);
    let t = translate(&[call("AI.LoadPaths", vec![]), call("FollowTheLeader.StartDistanceUpdates", vec![Arg::Str("ftl".into())]),
        call("FollowTheLeader.StopDistanceUpdates", vec![])], &fold(false));
    assert_eq!(t.twins, vec![Command::LoadAiPaths, Command::DistanceUpdates(true), Command::DistanceUpdates(false)]);
    assert_eq!(translate(&[call("HUD2.CreateGroup", vec![])], &fold(false)).twins, vec![Command::CreateHud { distance_meter: true }]);
}
