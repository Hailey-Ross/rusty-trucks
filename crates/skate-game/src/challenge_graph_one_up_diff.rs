//! Differential check of the one up hand port (`skate_core::challenges::one_up_run`) against retail's `1up` from the
//! install, run on the challenge graph VM through the live runner's natives and translation
//! (`challenge_graph_one_up.rs`). The events follow the port's commands (a fade answers, a turn's run rides its line
//! and times out), so each scenario is a policy: what each runner scores, and what the player does at the end.
use std::fmt::Write as _;
use std::path::PathBuf;

use skate_core::challenges::one_up_run::{Command, Event, OneUpRun, State};

use crate::challenge_graph_one_up::{GraphOneUp, OneUpDriver, GRAPH};
use crate::challenge_graph_runtime::Loaded;
use crate::one_up_host::OneUpData;

#[derive(Clone, Debug)]
enum Step {
    Start,
    Ev(Event),
    Ticks(i32),
}

#[derive(Clone, Copy, PartialEq)]
enum Turn {
    Score(f32),
    Bail,
    Quit,
    QuitInCountdown,
    Restart,
}

struct Scenario {
    name: &'static str,
    /// What the runner does on the n-th run of the challenge (from 0).
    turn: fn(usize, usize) -> Turn,
    /// Retry at the first results, then Continue.
    retry: bool,
}

fn scenarios() -> Vec<Scenario> {
    vec![
        Scenario { name: "player_beats_the_leader", turn: |r, _| Turn::Score(if r == 0 { 5000.0 } else { 1000.0 }), retry: false },
        Scenario { name: "player_matches_the_leader", turn: |_, _| Turn::Score(1000.0), retry: false },
        Scenario { name: "player_misses_then_retry", turn: |r, _| Turn::Score(if r == 0 { 0.0 } else { 1000.0 }), retry: true },
        Scenario { name: "player_bails", turn: |r, _| if r == 0 { Turn::Bail } else { Turn::Score(1000.0) }, retry: false },
        Scenario { name: "quit_mid_run", turn: |r, _| if r == 0 { Turn::Quit } else { Turn::Score(1000.0) }, retry: false },
        Scenario { name: "quit_in_the_countdown", turn: |_, _| Turn::QuitInCountdown, retry: false },
        Scenario { name: "restart_then_beat", turn: |r, n| if n == 1 { Turn::Restart } else { Turn::Score(if r == 0 { 5000.0 } else { 1000.0 }) },
            retry: false },
    ]
}

/// The next steps for what the port just asked for.
fn answer(port: &[Command], sc: &Scenario, runs: &mut usize, retried: &mut bool, time_limit: f32) -> Vec<Step> {
    let mut out = Vec::new();
    for c in port {
        match c {
            Command::Intro => out.push(Step::Ev(Event::IntroFinished)),
            Command::FadeOut(_) => out.push(Step::Ev(Event::FadeOutDone)),
            Command::Place { .. } => out.push(Step::Ev(Event::Placed)),
            Command::FadeIn(_) => out.push(Step::Ev(Event::FadeInDone)),
            Command::StartCountdownHud { .. } if (sc.turn)(0, *runs) == Turn::QuitInCountdown => out.push(Step::Ev(Event::Abandon)),
            Command::RunStart { runner, .. } => {
                let n = *runs;
                *runs += 1;
                match (sc.turn)(*runner, n) {
                    Turn::Score(s) if s > 0.0 => {
                        out.push(Step::Ticks(30));
                        out.push(Step::Ev(Event::Sequence { competitor: *runner, score: s }));
                    }
                    Turn::Bail => out.push(Step::Ev(Event::Wipeout { competitor: *runner })),
                    Turn::Quit => out.push(Step::Ev(Event::Abandon)),
                    Turn::Restart => out.push(Step::Ev(Event::Restart)),
                    _ => {}
                }
                let _ = time_limit;
            }
            Command::PlayHighlightReel => out.push(Step::Ev(Event::ReelComplete)),
            Command::EndOptions { .. } => {
                if sc.retry && !*retried {
                    *retried = true;
                    out.push(Step::Ev(Event::Retry));
                } else {
                    out.push(Step::Ev(Event::Continue));
                }
            }
            _ => {}
        }
    }
    out
}

struct Disc {
    data: Loaded,
    rows: Vec<OneUpData>,
}

fn disc() -> Option<Disc> {
    let root = PathBuf::from(std::env::var_os("SKATE3_ASSET_ROOT")?);
    let dir = crate::challenge_graphs::GraphLibrary::retail_folder(&root);
    if !dir.join("index.json").is_file() {
        return None;
    }
    let data = crate::challenge_graph_runtime::load_graph(&root, GRAPH).unwrap();
    let rows = crate::one_up_host::load(&root);
    Some(Disc { data, rows })
}

impl Disc {
    fn sides(&self, row: &OneUpData) -> Result<(OneUpRun, GraphOneUp), String> {
        let p = crate::one_up_host::params(row);
        let g = GraphOneUp::for_challenge(&row.id, &self.data, row.competitors.len() as u32)?;
        Ok((OneUpRun::new(p), g))
    }
}

#[derive(Default)]
struct Outcome {
    mismatches: Vec<String>,
    vm_errors: usize,
    compared: usize,
    finished: bool,
}

fn run(port: &mut OneUpRun, graph: &mut GraphOneUp, sc: &Scenario, report: &mut String) -> Outcome {
    let mut o = Outcome::default();
    let (mut runs, mut retried) = (0, false);
    let mut queue = vec![Step::Start];
    let mut i = 0;
    while i < 40_000 && !port.finished() {
        let step = if queue.is_empty() { Step::Ticks(1) } else { queue.remove(0) };
        let ticks = if let Step::Ticks(n) = step { n } else { 1 };
        for _ in 0..ticks.max(1) {
            let (p, s) = match &step {
                Step::Start => (port.start(), graph.start()),
                Step::Ev(e) => (port.handle(e.clone()), graph.handle(e.clone())),
                Step::Ticks(_) => (port.tick(), graph.tick()),
            };
            o.vm_errors += s.errors.len();
            o.compared += p.len();
            if s.out.twins != p {
                o.mismatches.push(format!("{} port {:?} graph {}", sc.name, port.state(), graph.state()));
                let _ = writeln!(report, "- step {i} {step:?} MISMATCH\n  port  [{:?}] {p:?}\n  graph [{}] {:?}", port.state(), graph.state(), s.out.twins);
                if !s.out.extras.is_empty() {
                    let _ = writeln!(report, "  graph only: {}", s.out.extras.join("; "));
                }
            }
            for e in &s.errors {
                let _ = writeln!(report, "  VM ERROR [{}]: {e:?} log {:?}", graph.state(), s.log);
            }
            queue.extend(answer(&p, sc, &mut runs, &mut retried, 0.0));
            i += 1;
        }
    }
    o.finished = port.state() == State::Complete;
    o
}

fn write_report(name: &str, report: &str) {
    match std::env::var_os("SKATE_ONEUP_DIFF_REPORT") {
        Some(path) => std::fs::write(format!("{}.{name}", path.to_string_lossy()), report).unwrap(),
        None => eprintln!("{report}"),
    }
}

#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn retail_one_up_graph_against_the_port() {
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let row = d.rows.iter().find(|r| d.sides(r).is_ok()).expect("a disc one up row");
    let mut report = String::new();
    let (mut vm_errors, mut compared, mut mismatches) = (0, 0, Vec::new());
    for sc in scenarios() {
        let (mut port, mut graph) = d.sides(row).unwrap();
        let _ = writeln!(report, "## {} on {}", sc.name, row.id);
        let o = run(&mut port, &mut graph, &sc, &mut report);
        let _ = writeln!(report, "finished {} compared {} mismatching steps {} VM errors {}", o.finished, o.compared, o.mismatches.len(), o.vm_errors);
        vm_errors += o.vm_errors;
        compared += o.compared;
        assert!(o.finished, "{}", sc.name);
        mismatches.extend(o.mismatches);
    }
    let _ = writeln!(report, "\nport commands compared: {compared}, steps with a mismatch: {}, VM errors: {vm_errors}", mismatches.len());
    write_report("scenarios", &report);
    assert_eq!(vm_errors, 0, "the VM could not run the graph:\n{report}");
    assert!(compared > 800, "too few port commands compared ({compared})");
    // Pinned (doc 42 "One up on the retail graph"): none.
    let pinned: [&str; 0] = [];
    assert_eq!(mismatches, pinned, "graph vs port parity changed:\n{report}");
}

/// The live driver on every row the host runs (the 5 with a pro): it stays on the graph, hands the host exactly what
/// the hand port would, and the run completes.
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn live_one_up_driver_runs_every_hosted_row_on_the_graph() {
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let mut checked = Vec::new();
    for row in &d.rows {
        for sc in scenarios() {
            let (port, graph) = d.sides(row).unwrap();
            let mut reference = OneUpRun::new(crate::one_up_host::params(row));
            let mut driver = OneUpDriver::with_graph(&row.id, port, graph);
            let (mut runs, mut retried) = (0, false);
            let mut queue = vec![Step::Start];
            for _ in 0..40_000 {
                if reference.finished() {
                    break;
                }
                let step = if queue.is_empty() { Step::Ticks(1) } else { queue.remove(0) };
                let n = if let Step::Ticks(n) = step { n } else { 1 };
                for _ in 0..n.max(1) {
                    let (ours, theirs) = match &step {
                        Step::Start => (driver.start(), reference.start()),
                        Step::Ev(e) => (driver.handle(e.clone()), reference.handle(e.clone())),
                        Step::Ticks(_) => (driver.tick(), reference.tick()),
                    };
                    assert!(driver.on_graph(), "{} {}: the graph stopped", row.id, sc.name);
                    assert_eq!(ours, theirs, "{} {} {step:?}", row.id, sc.name);
                    queue.extend(answer(&ours, &sc, &mut runs, &mut retried, 0.0));
                }
            }
            assert_eq!(reference.state(), State::Complete, "{} {}", row.id, sc.name);
        }
        checked.push(row.id.clone());
    }
    assert_eq!(checked.len(), 5, "{checked:?}");
}

/// Every disc one up row through the challenge table: the graph runs the beat-the-leader scenario without a VM error.
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn every_disc_one_up_row_runs_on_the_graph() {
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let mut report = String::new();
    let (mut checked, mut skipped, mut vm_errors, mut mismatches) = (Vec::new(), Vec::new(), 0, Vec::new());
    let sc = &scenarios()[0];
    for row in &d.rows {
        let (mut port, mut graph) = match d.sides(row) {
            Ok(s) => s,
            Err(e) => {
                skipped.push(e);
                continue;
            }
        };
        let o = run(&mut port, &mut graph, sc, &mut report);
        let _ = writeln!(report, "{}: finished {} mismatching steps {} VM errors {}", row.id, o.finished, o.mismatches.len(), o.vm_errors);
        vm_errors += o.vm_errors;
        mismatches.extend(o.mismatches.into_iter().map(|m| format!("{} {m}", row.id)));
        checked.push(row.id.clone());
    }
    write_report("rows", &report);
    println!("one up rows on {GRAPH}: {} checked, skipped {skipped:?}", checked.len());
    assert!(skipped.is_empty(), "{skipped:?}");
    // one_up_host::load keeps the rows with a pro (5 of the 15); every disc row names 1up in the challenge table.
    assert_eq!(checked.len(), 5, "{checked:?}");
    let root = PathBuf::from(std::env::var_os("SKATE3_ASSET_ROOT").unwrap());
    let file: serde_json::Value = serde_json::from_slice(&std::fs::read(root.join("private/challenges.json")).unwrap()).unwrap();
    let ids: Vec<&str> = file["one_ups"].as_array().unwrap().iter().filter_map(|r| r["id"].as_str()).collect();
    assert_eq!(ids.len(), 15);
    for id in ids {
        assert_eq!(d.data.table.provider(id).and_then(|h| d.data.table.state_graph(h)), Some(d.data.graph_key), "{id}");
    }
    assert_eq!(vm_errors, 0, "{report}");
    let pinned: [&str; 0] = [];
    assert_eq!(mismatches, pinned, "graph vs port on disc rows:\n{report}");
}

/// A graph that fails mid-run hands the run back to the hand port, which saw the same events.
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn live_one_up_driver_falls_back_to_the_port_on_a_graph_error() {
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let row = d.rows.iter().find(|r| d.sides(r).is_ok()).expect("a disc one up row");
    let (port, mut graph) = d.sides(row).unwrap();
    assert!(graph.host.natives.remove("HUD2.StartTimer"));
    let mut reference = OneUpRun::new(crate::one_up_host::params(row));
    let mut driver = OneUpDriver::with_graph("fallback", port, graph);
    let sc = &scenarios()[0];
    let (mut runs, mut retried) = (0, false);
    let mut queue = vec![Step::Start];
    let mut stopped = false;
    for _ in 0..40_000 {
        if reference.finished() {
            break;
        }
        let step = if queue.is_empty() { Step::Ticks(1) } else { queue.remove(0) };
        let n = if let Step::Ticks(n) = step { n } else { 1 };
        for _ in 0..n.max(1) {
            let (ours, theirs) = match &step {
                Step::Start => (driver.start(), reference.start()),
                Step::Ev(e) => (driver.handle(e.clone()), reference.handle(e.clone())),
                Step::Ticks(_) => (driver.tick(), reference.tick()),
            };
            stopped |= !driver.on_graph();
            if stopped {
                assert_eq!(ours, theirs, "{step:?}");
            }
            queue.extend(answer(&theirs, sc, &mut runs, &mut retried, 0.0));
        }
    }
    assert!(stopped, "a missing native stops the graph");
    assert_eq!(reference.state(), State::Complete);
}

/// Which online natives the offline run reaches: each one removed in turn, a reached one stops the VM.
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn the_offline_one_up_run_reaches_these_online_natives() {
    let online = ["Online.GetLocalPlayerID", "Online.GetSkaterName", "Online.IsPlayerDisconnected", "Online.GetTeam",
        "Online.IsTeamChallenge", "Online.GetNumOnlineSkaters", "Online.SwitchCamera", "Online.OnlineChallengeComplete",
        "Online.LeaveGame", "Challenge.GetGameMode", "FrontEnd.Results_SetNumPlayers"];
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let row = d.rows.iter().find(|r| d.sides(r).is_ok()).unwrap();
    let mut reached = Vec::new();
    for name in online {
        let (mut port, mut graph) = d.sides(row).unwrap();
        if !graph.host.natives.remove(name) {
            continue;
        }
        let mut report = String::new();
        if run(&mut port, &mut graph, &scenarios()[0], &mut report).vm_errors > 0 {
            reached.push(name);
        }
    }
    println!("online natives reached offline: {reached:?}");
    assert_eq!(reached, ["Online.GetLocalPlayerID", "Online.GetSkaterName", "Online.IsPlayerDisconnected", "Online.GetTeam",
        "Online.SwitchCamera", "Challenge.GetGameMode", "FrontEnd.Results_SetNumPlayers"]);
}
