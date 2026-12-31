//! Retail's `contest_shared` from the install on the challenge graph VM (`challenge_graph_contests.rs`): every disc
//! contest row from the start to its first round's run, with the messages the host answers (intro and round intro
//! presentations, the asset load, every competitor created and teleported, the round's courses loaded).
use std::fmt::Write as _;
use std::path::PathBuf;

use skate_core::challenges::contest_run::{Command, ContestRun, Event, State};
use skate_core::challenges::graph_vm::value::Value;

use crate::challenge_graph_contests::{ContestDriver, GraphContest, Step, GRAPH};
use crate::challenge_graph_runtime::Loaded;

struct Disc {
    data: Loaded,
    rows: Vec<crate::contest_host::Contest>,
    root: PathBuf,
}

fn disc() -> Option<Disc> {
    let root = PathBuf::from(std::env::var_os("SKATE3_ASSET_ROOT")?);
    let dir = crate::challenge_graphs::GraphLibrary::retail_folder(&root);
    if !dir.join("index.json").is_file() {
        return None;
    }
    let data = crate::challenge_graph_runtime::load_graph(&root, GRAPH).unwrap();
    let rows = crate::contest_host::load(&root).unwrap();
    Some(Disc { data, rows, root })
}

#[derive(Default)]
struct Trace {
    states: Vec<String>,
    twins: Vec<Command>,
    extras: Vec<String>,
    errors: Vec<String>,
    logs: Vec<String>,
}

impl Trace {
    fn take(&mut self, g: &GraphContest, s: &Step, queue: &mut Vec<(&'static str, Vec<(&'static str, Value)>)>) {
        for e in &s.errors {
            self.errors.push(format!("[{}] {e:?} log {:?}", g.state(), s.log));
        }
        self.twins.extend(s.out.twins.iter().cloned());
        self.extras.extend(s.out.extras.iter().cloned());
        for p in &s.presentations {
            queue.push(("presentationeventgroupfinished", vec![("ChallengePresentationGroup", p.clone())]));
        }
        if self.states.last().map(String::as_str) != Some(g.state()) {
            self.states.push(g.state().to_string());
            let key = g.var("kActivityID");
            let n = g.competitors();
            match g.state() {
                "wait_for_assetload" => {
                    queue.push(("challengeassetloadcomplete", vec![("ActivityKey", key)]));
                    for id in 0..n {
                        queue.push(("skatercreated", vec![("PlayerID", Value::Num(id as f32))]));
                    }
                }
                "nis_with_characters" => queue.push(("nischallengenotify", Vec::new())),
                "setup_round" => {
                    let hulls = g.num("RoundHullsNeeded").unwrap_or(0.0) as usize;
                    for _ in 0..hulls {
                        queue.push(("additionalhullloadcomplete", vec![("ActivityKey", key.clone())]));
                    }
                    for id in 0..n {
                        queue.push(("skaterteleportcomplete", vec![("PlayerID", Value::Num(id as f32))]));
                    }
                }
                _ => {}
            }
        }
    }
}

/// Start to the first round's run_round, the host answering every wait; at most `ticks` 60 Hz updates.
fn to_first_round(g: &mut GraphContest, ticks: usize) -> Trace {
    let mut t = Trace::default();
    let mut queue = Vec::new();
    let s = g.start();
    t.take(g, &s, &mut queue);
    let mut left = ticks;
    while g.state() != "run_round" && t.errors.is_empty() && left > 0 {
        let s = if queue.is_empty() {
            left -= 1;
            g.tick()
        } else {
            let (m, f) = queue.remove(0);
            g.message(m, &f)
        };
        t.take(g, &s, &mut queue);
    }
    t
}

/// Every disc contest row with a graph reaches its first round's run with no VM error (street_dtwn_01 has no
/// StateGraph, b1175).
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn every_disc_contest_row_runs_on_the_graph_to_its_first_round() {
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let mut report = String::new();
    let (mut checked, mut skipped, mut stuck, mut errors) = (Vec::new(), Vec::new(), Vec::new(), 0);
    for row in &d.rows {
        let mut g = match GraphContest::for_challenge(&row.id, &d.data) {
            Ok(g) => g,
            Err(e) => {
                skipped.push(e);
                continue;
            }
        };
        let t = to_first_round(&mut g, 60 * 60);
        let _ = writeln!(report, "## {} states {:?}\n  twins {:?}\n  errors {:?}", row.id, t.states, t.twins, t.errors);
        if row.id == d.rows[0].id {
            let _ = writeln!(report, "  graph only: {}", t.extras.join("; "));
        }
        errors += t.errors.len();
        if g.state() != "run_round" {
            stuck.push(format!("{} in {}", row.id, g.state()));
        }
        if !row.rounds[0].spot_volume_shapes.is_empty() && g.spot_volume(0).is_none() {
            stuck.push(format!("{}: no CurRound.SpotVolumes[1]", row.id));
        }
        checked.push(row.id.clone());
    }
    match std::env::var_os("SKATE_CONTEST_DIFF_REPORT") {
        Some(path) => std::fs::write(path, &report).unwrap(),
        None => eprintln!("{report}"),
    }
    println!("contest rows on {GRAPH}: {} checked, skipped {skipped:?}", checked.len());
    assert_eq!(errors, 0, "{report}");
    assert!(stuck.is_empty(), "{stuck:?}\n{report}");
    assert_eq!(checked.len(), 25, "{checked:?} skipped {skipped:?}");
}

/// A whole contest on the graph, the host answering every wait; in each round's run competitor c lands one line of
/// `score(round, c)` points; Continue on every results screen and the end options.
fn full_contest(g: &mut GraphContest, score: fn(usize, usize) -> f32) -> Trace {
    let mut t = Trace::default();
    let mut queue = Vec::new();
    let s = g.start();
    t.take(g, &s, &mut queue);
    let mut left = 60 * 60 * 30;
    let mut seen = t.states.len();
    while g.state() != "complete" && t.errors.is_empty() && left > 0 {
        let s = if queue.is_empty() {
            left -= 1;
            g.tick()
        } else {
            let (m, f) = queue.remove(0);
            g.message(m, &f)
        };
        for e in &s.effects {
            queue.push(("effectfinished", vec![("Effect", Value::Num(*e))]));
        }
        if s.out.extras.iter().any(|x| x.starts_with("NIS.EnterNISUsingDefinition")) && g.state() != "nis_with_characters" {
            queue.push(("nischallengenotify", Vec::new()));
        }
        if s.out.twins.iter().any(|c| matches!(c, Command::RoundResults { .. } | Command::EndOptions { .. })) {
            queue.push(("hudcontinue", Vec::new()));
        }
        t.logs.extend(s.log.iter().filter(|l| l.contains("scored") || l.contains("earned")).cloned());
        t.take(g, &s, &mut queue);
        if t.states.len() > seen {
            seen = t.states.len();
            let round = g.num("CurRoundNum").unwrap_or(0.0) as usize;
            match g.state() {
                "run_round" => {
                    for c in 0..g.competitors() {
                        queue.push(("sequencecomplete", vec![("PlayerID", Value::Num(c as f32)),
                            ("SequenceScore", Value::Num(score(round, c))), ("Wipedout", Value::Bool(false)),
                            ("UsedSessionMarker", Value::Bool(false))]));
                    }
                }
                "highlight" => queue.push(("highlightreelcomplete", Vec::new())),
                "photo" => queue.push(("hudcontinue", Vec::new())),
                _ => {}
            }
        }
    }
    t
}

/// The hand port on the same policy.
fn port_contest(port: &mut ContestRun, score: fn(usize, usize) -> f32) -> Vec<Command> {
    let mut out = port.start();
    for _ in 0..60 * 60 * 30 {
        match port.state() {
            State::Complete => break,
            State::Results | State::EndOptions => out.extend(port.handle(Event::Continue)),
            State::RunRound if !out.iter().rev().take_while(|c| !matches!(c, Command::RoundStart { .. })).any(|c| matches!(c, Command::Scores { .. })) => {
                for c in 0..port.round_scores().len() {
                    out.extend(port.handle(Event::Score { competitor: c, points: score(port.round(), c) }));
                }
            }
            _ => out.extend(port.tick()),
        }
    }
    out
}

/// A full street contest (normal Sequence rounds, no teams) on the graph and on the port: the graph runs to complete
/// with no VM error; the two command streams are written to the report (the per-step diff is the handoff).
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn a_full_contest_runs_on_the_graph_and_streams_against_the_port() {
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let plain = |r: &&crate::contest_host::Contest, spots: bool| !r.demo && !r.teams.enabled
        && r.rounds.iter().all(|x| x.run_type == 0 && x.variant == 0 && (spots || x.spot_volume_shapes.is_empty()))
        && GraphContest::for_challenge(&r.id, &d.data).is_ok();
    let row = d.rows.iter().find(|r| plain(r, false)).or_else(|| d.rows.iter().find(|r| plain(r, true)))
        .expect("a plain street contest row");
    let mut report = String::new();
    for (name, score) in [("player_wins", (|_, c| if c == 0 { 9000.0 } else { 1000.0 * c as f32 }) as fn(usize, usize) -> f32),
        ("player_loses", |_, c| if c == 0 { 100.0 } else { 1000.0 * c as f32 })] {
        let mut g = GraphContest::for_challenge(&row.id, &d.data).unwrap();
        g.contest.lock().unwrap().regular = true;
        let t = full_contest(&mut g, score);
        let _ = writeln!(report, "  gate log {:?}", t.logs);
        let mut port = ContestRun::new(crate::contest_host::params(row, 1, g.competitors().saturating_sub(1)));
        let p = port_contest(&mut port, score);
        let _ = writeln!(report, "## {name} on {} states {:?}\n  graph {:?}\n  port  {:?}\n  errors {:?}", row.id, t.states, t.twins, p, t.errors);
        assert!(t.errors.is_empty(), "{report}");
        assert_eq!(g.state(), "complete", "{report}");
        assert_eq!(port.state(), State::Complete, "{report}");
    }
    match std::env::var_os("SKATE_CONTEST_DIFF_REPORT") {
        Some(path) => std::fs::write(format!("{}.full", path.to_string_lossy()), &report).unwrap(),
        None => eprintln!("{report}"),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Policy {
    Win,
    Lose,
    QuitMidRun,
    QuitInCountdown,
    LoseThenRetry,
}

/// One round's ContestVariant, RunType and volumes (the row's).
#[derive(Clone, Copy, Default)]
struct RoundKind {
    variant: i32,
    run_type: i32,
    boundary: bool,
    /// The first spot volume is the round boundary (vert_indu_03 round 2): crossing it is a boundary crossing too.
    spot_is_boundary: bool,
}

/// The move a competitor scores with in a round of this variant: an air (aircompleted) in the air rounds, a grind
/// (grindcompleted) in Grind_Length, else a banked line.
fn scoring_event(variant: i32, competitor: usize, points: f32) -> Event {
    use skate_core::challenges::contest_run::{air_contest, variant as kind, CompletedAir};
    if air_contest(variant) {
        let air = CompletedAir { ticks: (points * 60.0) as u32, horizontal_distance: points, height: points, grab_time: points,
            spin_half_turns: (points / 180.0) as i32, flips: 0, ..Default::default() };
        Event::Air { competitor, points: skate_core::challenges::contest_run::air_points(variant, &air).unwrap_or(0.0), air }
    } else if variant == kind::GRIND_LENGTH {
        Event::Grind { competitor, points, length: points }
    } else {
        Event::Score { competitor, points }
    }
}

/// The events for what the port just asked for: each competitor scores one move a second into a round (the player
/// 9000 on a win, 100 on a loss, after one worth half that; competitor c 1000 c; the air and grind rounds a hundredth
/// of that), Continue on the results and the end options; on a win the player then reaches a TimedRunSingle round's
/// path end (a loss runs out of time). On a loss with a round boundary of its own, rider 1 then leaves it (the out
/// of bounds reposition; back in 5 s later) and the player leaves it and comes back 2 s later.
fn respond(cmds: &[Command], p: Policy, retried: &mut bool, out: &mut Vec<(usize, Event)>, competitors: usize, rounds: &[RoundKind]) {
    for c in cmds {
        match c {
            Command::StartCountdownHud { .. } if p == Policy::QuitInCountdown => out.push((0, Event::Abandon)),
            Command::RoundStart { .. } if p == Policy::QuitMidRun => out.push((30, Event::Abandon)),
            Command::RoundStart { round, .. } => {
                let k = rounds.get(round.saturating_sub(1)).copied().unwrap_or_default();
                let (variant, run_type) = (k.variant, k.run_type);
                let scale = if skate_core::challenges::contest_run::uses_sequence(variant) { 1.0 } else { 0.01 };
                let spot = |out: &mut Vec<(usize, Event)>, wait: usize, competitor: usize, inside: bool| {
                    if k.spot_is_boundary {
                        out.push((wait, Event::Boundary { competitor, inside }));
                        out.push((0, Event::SpotVolume { competitor, index: 0, inside }));
                    } else {
                        out.push((wait, Event::SpotVolume { competitor, index: 0, inside }));
                    }
                };
                for c in 0..competitors {
                    let points = scale * match (c, p) {
                        // Above the other team's sum on a team row (competitors 1000 c each).
                        (0, Policy::Win) => 9000.0 + 1000.0 * (competitors * competitors) as f32,
                        (0, _) => 100.0,
                        _ => 1000.0 * c as f32,
                    };
                    // The line starts in the round's first spot volume (no message where the round has none).
                    spot(out, if c == 0 { 60 } else { 0 }, c, true);
                    // The player scores a lower move first: the better second one runs UpdateScore's highlight swap.
                    if c == 0 {
                        out.push((0, Event::SequenceBegin { competitor: c }));
                        out.push((0, scoring_event(variant, c, points * 0.5)));
                    }
                    out.push((0, Event::SequenceBegin { competitor: c }));
                    out.push((0, scoring_event(variant, c, points)));
                    spot(out, 0, c, false);
                }
                if k.boundary && !k.spot_is_boundary && matches!(p, Policy::Lose | Policy::LoseThenRetry) {
                    if competitors > 1 {
                        out.push((0, Event::Boundary { competitor: 1, inside: false }));
                    }
                    out.push((0, Event::Boundary { competitor: 0, inside: false }));
                    out.push((120, Event::Boundary { competitor: 0, inside: true }));
                    // Back at the start after the reposition: in bounds again for the next SoloRun run.
                    if competitors > 1 {
                        out.push((180, Event::Boundary { competitor: 1, inside: true }));
                    }
                }
                // On a loss the player bails once (wipeout, then wipeoutover: back at the start in a restart round).
                if p == Policy::Lose {
                    out.push((30, Event::Wipeout { competitor: 0 }));
                    out.push((60, Event::WipeoutOver { competitor: 0 }));
                }
                if run_type == 3 && p == Policy::Win {
                    out.push((60, Event::PathEnd));
                }
            }
            Command::RoundResults { .. } => out.push((0, Event::Continue)),
            Command::EndOptions { .. } if p == Policy::LoseThenRetry && !*retried => {
                *retried = true;
                out.push((0, Event::Retry));
            }
            Command::EndOptions { .. } => out.push((0, Event::Continue)),
            _ => {}
        }
    }
}

/// Drives `side` (the port, the graph, or the driver against a reference port) step by step on one policy; `cmp`
/// gets each step's port and graph commands.
fn drive(port: &mut ContestRun, graph: &mut dyn FnMut(Option<&Event>, &ContestRun) -> (Vec<Command>, String, usize), p: Policy,
    rounds: &[RoundKind], mut cmp: impl FnMut(&str, &[Command], &[Command], &str)) -> bool {
    let n = port.round_scores().len();
    let mut retried = false;
    let mut queue: Vec<(usize, Event)> = Vec::new();
    let (mut pc, mut steps) = (port.start(), 0);
    let (g, gs, _) = graph(None, port);
    cmp("start", &pc, &g, &gs);
    respond(&pc, p, &mut retried, &mut queue, n, rounds);
    while port.state() != State::Complete && steps < 60 * 60 * 20 {
        steps += 1;
        let (name, event) = match queue.first_mut() {
            Some((0, _)) => {
                let (_, e) = queue.remove(0);
                (format!("{e:?}"), Some(e))
            }
            Some((wait, _)) => {
                *wait -= 1;
                ("tick".to_string(), None)
            }
            None => ("tick".to_string(), None),
        };
        pc = match &event {
            Some(e) => port.handle(e.clone()),
            None => port.tick(),
        };
        let (g, gs, _) = graph(event.as_ref(), port);
        cmp(&name, &pc, &g, &gs);
        respond(&pc, p, &mut retried, &mut queue, n, rounds);
    }
    port.state() == State::Complete
}

const POLICIES: [(&str, Policy); 5] = [("win", Policy::Win), ("lose", Policy::Lose), ("quit_mid_run", Policy::QuitMidRun),
    ("quit_in_countdown", Policy::QuitInCountdown), ("lose_then_retry", Policy::LoseThenRetry)];

fn kinds(row: &crate::contest_host::Contest) -> Vec<RoundKind> {
    row.rounds.iter().map(|r| RoundKind { variant: r.variant, run_type: r.run_type, boundary: r.boundary_volume.is_some(),
        spot_is_boundary: r.boundary_volume.as_ref().zip(r.spot_volume_shapes.first()).is_some_and(|(b, s)| b.id == s.id) }).collect()
}

/// The AI competitors the graph sets up for the row (NumCompetitors - 1, setup_code@100-171).
fn ai_count(d: &Disc, row: &crate::contest_host::Contest) -> usize {
    let mut g = GraphContest::for_challenge(&row.id, &d.data).unwrap();
    g.start();
    g.competitors().saturating_sub(1)
}

/// The rows the live driver runs on the graph: `port_only` none and riders that load (a row without exported lines
/// stays on the port, as vert_ind_01 and street_dwtn_04).
fn hosted(d: &Disc) -> Vec<&crate::contest_host::Contest> {
    let lines = |id: &str| d.root.join(format!("private/living_world/challenge_paths/ch_{id}.bin")).is_file();
    d.rows.iter().filter(|r| crate::challenge_graph_contests::port_only(r).is_none()
        && GraphContest::for_challenge(&r.id, &d.data).is_ok() && lines(&r.id)).collect()
}

/// Per step, the graph against the port on every hosted row and policy. Pinned by step: end_round's Scores (the graph
/// gives the place points @378-438 with no leaderboard call; the host's Scores sets the leader the results lines read).
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn retail_contest_graph_against_the_port_step_by_step() {
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let rows = hosted(&d);
    let mut report = String::new();
    let (mut mismatches, mut errors, mut compared) = (Vec::new(), 0, 0);
    for row in &rows {
        for (name, p) in POLICIES {
            let mut g = GraphContest::for_challenge(&row.id, &d.data).unwrap();
            let mut port = ContestRun::new(crate::contest_host::params(row, 1, ai_count(&d, row)));
            let mut vm_report = String::new();
            let mut side = |e: Option<&Event>, port: &ContestRun| {
                g.host_rolls(port);
                let s = match e {
                    None if g.state().is_empty() => g.run_start(),
                    None => g.run_tick(),
                    Some(e) => g.handle(e.clone()),
                };
                errors += s.errors.len();
                for e in &s.errors {
                    let _ = writeln!(vm_report, "  VM ERROR [{}] {e:?} log {:?}", g.state(), s.log);
                }
                (s.out.twins, g.state().to_string(), 0)
            };
            let mut local = Vec::new();
            let done = drive(&mut port, &mut side, p, &kinds(row), |step, pc, gc, gs| {
                compared += pc.len();
                if pc != gc {
                    local.push(format!("{} {name} {step} [{gs}]", row.id));
                    let _ = writeln!(report, "- {} {name} {step} [{gs}]\n  port  {pc:?}\n  graph {gc:?}", row.id);
                }
            });
            report.push_str(&vm_report);
            assert!(done, "{} {name}: the port did not complete\n{report}", row.id);
            mismatches.extend(local);
        }
    }
    match std::env::var_os("SKATE_CONTEST_DIFF_REPORT") {
        Some(path) => std::fs::write(format!("{}.steps", path.to_string_lossy()), &report).unwrap(),
        None => eprintln!("{report}"),
    }
    println!("contest rows on the graph driver: {} {:?}, port commands compared {compared}", rows.len(), rows.iter().map(|r| &r.id).collect::<Vec<_>>());
    assert_eq!(errors, 0, "{report}");
    assert_eq!(rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["demo_indu_01", "street_dwtn_01", "street_dwtn_02", "street_dwtn_03", "street_indu_01",
        "street_indu_02", "street_indu_03", "street_mmcp_01", "street_univ_01", "street_univ_02", "street_univ_03", "vert_dwtn_01",
        "vert_dwtn_02", "vert_dwtn_03", "vert_indu_01", "vert_indu_02", "vert_indu_03", "vert_mmcp_01", "vert_skp5_01",
        "vert_univ_01", "vert_univ_02", "vert_univ_03", "vert_univ_04"]);
    // Pinned: "tick [results_screen]" and "PathEnd [results_screen]" (a TimedRunSingle path end) are end_round's Scores (see above); "Abandon [complete]": abandonchallenge has no
    // AI.PinAI of the player, so no RoundStop; the host's Complete hides the HUD and removes the riders as RoundStop does.
    let unpinned: Vec<&String> = mismatches.iter().filter(|m| !m.ends_with("tick [results_screen]") && !m.ends_with("PathEnd [results_screen]") && !m.ends_with("Abandon [complete]"))
        .collect();
    assert!(unpinned.is_empty(), "graph vs port parity changed: {unpinned:?}\n{report}");
}

/// The live driver on every hosted row and policy: it stays on the graph and the run completes.
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn live_contest_driver_runs_every_hosted_row_on_the_graph() {
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let mut checked = Vec::new();
    for row in hosted(&d) {
        for (name, p) in POLICIES {
            let g = GraphContest::for_challenge(&row.id, &d.data).unwrap();
            let params = crate::contest_host::params(row, 1, ai_count(&d, row));
            let mut driver = ContestDriver::with_graph(&row.id, ContestRun::new(params.clone()), g);
            let mut reference = ContestRun::new(params);
            let mut first = true;
            let mut side = |e: Option<&Event>, _: &ContestRun| {
                let out = match e {
                    None if std::mem::take(&mut first) => driver.start(),
                    None => driver.tick(),
                    Some(e) => driver.handle(e.clone()),
                };
                assert!(driver.on_graph(), "{} {name}: the graph stopped", row.id);
                (out, String::new(), 0)
            };
            let mut completions = Vec::new();
            drive(&mut reference, &mut side, p, &kinds(row), |_, _, gc, _| {
                completions.extend(gc.iter().filter(|c| matches!(c, Command::Complete(_))).cloned());
            });
            assert_eq!(completions.len(), 1, "{} {name}: {completions:?}", row.id);
        }
        checked.push(row.id.clone());
    }
    println!("live contest driver rows: {checked:?}");
    assert!(!checked.is_empty());
}

/// A graph that fails mid-run (a native removed) hands the run to the port, which saw the same events.
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn live_contest_driver_falls_back_to_the_port_on_a_graph_error() {
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let row = hosted(&d)[0];
    let mut g = GraphContest::for_challenge(&row.id, &d.data).unwrap();
    assert!(g.host.natives.remove("HUD2.StartTimer"));
    let params = crate::contest_host::params(row, 1, ai_count(&d, row));
    let mut driver = ContestDriver::with_graph("fallback", ContestRun::new(params.clone()), g);
    let mut reference = ContestRun::new(params);
    let stopped = std::cell::Cell::new(false);
    let (mut first, mut checked) = (true, 0);
    let mut side = |e: Option<&Event>, _: &ContestRun| {
        let out = match e {
            None if std::mem::take(&mut first) => driver.start(),
            None => driver.tick(),
            Some(e) => driver.handle(e.clone()),
        };
        stopped.set(stopped.get() || !driver.on_graph());
        (out, String::new(), 0)
    };
    assert!(drive(&mut reference, &mut side, Policy::Win, &kinds(row), |step, pc, gc, _| {
        if stopped.get() {
            assert_eq!(pc, gc, "{step}");
            checked += pc.len();
        }
    }));
    assert!(stopped.get(), "a missing native stops the graph");
    assert!(checked > 0);
}

/// Which online natives the offline start to the first round reaches, on a row without and a row with the team name
/// path (setup_code@402-448): each one
/// removed in turn, a reached one stops the VM.
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn the_offline_contest_start_reaches_these_online_natives() {
    let online = ["Online.GetLocalPlayerID", "Online.GetSkaterName", "Online.IsPlayerDisconnected", "Online.GetTeam",
        "Online.IsTeamChallenge", "Online.GetNumOnlineSkaters", "Online.SetTeam", "Online.UnpauseSim",
        "Online.OnlineChallengeRoundSyncPoint", "Online.OnlineChallengeComplete", "Online.LeaveGame", "Challenge.GetGameMode",
        "SimulPlay.IsInSimulPlay"];
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let mut reached = Vec::new();
    for id in ["street_dwtn_01", "street_dwtn_02"] {
        for name in online {
            let mut g = GraphContest::for_challenge(id, &d.data).unwrap();
            if !g.host.natives.remove(name) {
                continue;
            }
            if !to_first_round(&mut g, 60 * 60).errors.is_empty() {
                reached.push(format!("{id} {name}"));
            }
        }
    }
    println!("online natives reached offline: {reached:?}");
    assert_eq!(reached, ["street_dwtn_01 Online.GetLocalPlayerID", "street_dwtn_01 Online.GetSkaterName",
        "street_dwtn_01 Challenge.GetGameMode", "street_dwtn_01 SimulPlay.IsInSimulPlay", "street_dwtn_02 Online.GetLocalPlayerID",
        "street_dwtn_02 Online.GetSkaterName", "street_dwtn_02 Online.SetTeam", "street_dwtn_02 Challenge.GetGameMode",
        "street_dwtn_02 SimulPlay.IsInSimulPlay"]);
}
