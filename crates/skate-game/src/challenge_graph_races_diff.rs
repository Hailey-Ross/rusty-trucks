//! Retail's `race_shared` from the install on the challenge graph VM (`challenge_graph_races.rs`) against the hand port
//! (`race_run.rs`), step by step: every hosted disc race row, a win, a loss behind an AI racer, a time up, retry and
//! abandon.
use std::fmt::Write as _;
use std::path::PathBuf;

use skate_core::challenges::race_run::{Command, Event, RaceRun, State};

use crate::challenge_graph_races::{port_only, GraphRace, RaceDriver, Step, GRAPH};
use crate::challenge_graph_runtime::Loaded;

struct Disc {
    data: Loaded,
    rows: Vec<crate::race_host::Race>,
}

fn disc() -> Option<Disc> {
    let root = PathBuf::from(std::env::var_os("SKATE3_ASSET_ROOT")?);
    let dir = crate::challenge_graphs::GraphLibrary::retail_folder(&root);
    if !dir.join("index.json").is_file() {
        return None;
    }
    let data = crate::challenge_graph_runtime::load_graph(&root, GRAPH).unwrap();
    let rows = crate::race_host::load(&root).unwrap();
    Some(Disc { data, rows })
}

#[derive(Clone, Copy, Debug)]
enum Policy {
    Win,
    BehindAi,
    TimeUp,
    LossThenRetry,
    AbandonMidRun,
}

/// One step of both: the port's commands and the graph's twins.
fn pair(port: &mut RaceRun, g: &mut GraphRace, e: Option<Event>, report: &mut String, diffs: &mut Vec<String>, tag: &str) {
    let splits = port.params().splits.clone();
    let (p, s): (Vec<Command>, Step) = match e {
        Some(e) => (port.handle(e), g.handle(e, &splits)),
        None => (port.tick(), g.run_tick()),
    };
    for err in &s.errors {
        diffs.push(format!("{tag} VM error [{}] {err:?} {:?}", g.state(), s.log));
    }
    if p != s.out.twins {
        diffs.push(format!("{tag} {e:?} [{}] port {p:?} graph {:?}", g.state(), s.out.twins));
    }
    if !p.is_empty() || !s.out.twins.is_empty() {
        let _ = writeln!(report, "  {e:?} [{}] {:?}", g.state(), s.out.twins);
    }
}

fn scenario(row: &crate::race_host::Race, data: &Loaded, policy: Policy, report: &mut String) -> Vec<String> {
    let mut p = crate::race_host::params(row).unwrap();
    let mut g = GraphRace::for_challenge(&row.id, data, 0.0).unwrap();
    let s = g.run_start();
    // setup_code@91-102: Competitors.Count + 1, a team row Count * 2 (the host's joined teammates and listed racers).
    p.competitors = g.competitors() as u32;
    assert_eq!(p.competitors, row.competitors.iter().filter(|c| c.kind == 0).count() as u32 * if row.teams { 2 } else { 1 } + u32::from(!row.teams));
    // The heat's Include321 as the graph reads it from the table (an install exported before the field keeps true).
    p.include_321 = g.include_321().expect("CurrentHeatData.Include321");
    let mut port = RaceRun::new(p, 0.0);
    let tag = format!("{} {policy:?}", row.id);
    let _ = writeln!(report, "## {tag}");
    let mut diffs = Vec::new();
    let pc = port.start();
    for err in &s.errors {
        diffs.push(format!("{tag} start VM error [{}] {err:?}", g.state()));
    }
    if pc != s.out.twins {
        diffs.push(format!("{tag} start [{}] port {pc:?} graph {:?}", g.state(), s.out.twins));
    }
    let n = port.params().competitors;
    g.set_etas((0..n).map(|c| (c, 30.0 + c as f32)).collect());
    let splits: Vec<u64> = port.params().splits.iter().flatten().copied().collect();
    let mut retried = false;
    for t in 0..60 * 60 * 10 {
        if port.state() == State::Complete || !diffs.is_empty() && diffs.len() > 4 {
            break;
        }
        let racing = port.state() == State::RunHeat && g.state() == "run_heat";
        let behind = matches!(policy, Policy::BehindAi) || matches!(policy, Policy::LossThenRetry) && !retried;
        match policy {
            Policy::Win | Policy::LossThenRetry if racing && port.elapsed() >= 20.0 && !behind => {
                for v in &splits {
                    pair(&mut port, &mut g, Some(Event::TriggerEnter { volume: *v }), report, &mut diffs, &tag);
                }
                continue;
            }
            Policy::BehindAi | Policy::LossThenRetry if racing && port.elapsed() >= 20.0 => {
                pair(&mut port, &mut g, Some(Event::OpponentFinished { competitor: 1 }), report, &mut diffs, &tag);
                for v in &splits {
                    pair(&mut port, &mut g, Some(Event::TriggerEnter { volume: *v }), report, &mut diffs, &tag);
                }
                continue;
            }
            Policy::AbandonMidRun if racing && port.elapsed() >= 5.0 => {
                pair(&mut port, &mut g, Some(Event::Abandon), report, &mut diffs, &tag);
                continue;
            }
            _ => {}
        }
        if port.state() == State::Results {
            let e = if matches!(policy, Policy::LossThenRetry) && !retried { retried = true; Event::Retry } else { Event::Continue };
            pair(&mut port, &mut g, Some(e), report, &mut diffs, &tag);
            continue;
        }
        let _ = t;
        pair(&mut port, &mut g, None, report, &mut diffs, &tag);
    }
    if port.state() != State::Complete || g.state() != "complete" {
        diffs.push(format!("{tag} ended port {:?} graph {}", port.state(), g.state()));
    }
    diffs
}

/// Every hosted race row (single player, normal race type, one heat) runs on the graph against the port.
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn retail_race_graph_against_the_port_step_by_step() {
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let mut report = String::new();
    let mut diffs = Vec::new();
    let mut hosted = Vec::new();
    let mut skipped = Vec::new();
    for row in &d.rows {
        if let Some(why) = port_only(row) {
            skipped.push(format!("{}: {why}", row.id));
            continue;
        }
        if GraphRace::for_challenge(&row.id, &d.data, 0.0).is_err() {
            skipped.push(format!("{}: not in the challenge table", row.id));
            continue;
        }
        hosted.push(row.id.clone());
        for policy in [Policy::Win, Policy::BehindAi, Policy::TimeUp, Policy::LossThenRetry, Policy::AbandonMidRun] {
            diffs.extend(scenario(row, &d.data, policy, &mut report));
        }
    }
    if let Some(path) = std::env::var_os("SKATE_RACE_DIFF_REPORT") {
        std::fs::write(path, format!("hosted {hosted:?}\nskipped {skipped:?}\n{}\n{report}", diffs.join("\n"))).unwrap();
    }
    println!("race rows on {GRAPH}: hosted {hosted:?} skipped {skipped:?}");
    assert_eq!(hosted, ["race_dwtn_01", "race_dwtn_02", "race_dwtn_03", "race_indu_01", "race_indu_02", "race_indu_03",
        "race_univ_01", "race_univ_02", "race_univ_03", "race_univ_04"], "{skipped:?}");
    assert!(diffs.is_empty(), "{}", diffs.join("\n"));
}

/// The live driver: a VM error hands the run to the port (Race.StartRaceStats removed).
#[test]
#[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
fn live_race_driver_falls_back_to_the_port_on_a_graph_error() {
    let Some(d) = disc() else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
    let Some(row) = d.rows.iter().find(|r| port_only(r).is_none()).cloned() else { panic!("no hosted row") };
    let p = crate::race_host::params(&row).unwrap();
    let mut g = GraphRace::for_challenge(&row.id, &d.data, 0.0).unwrap();
    assert!(g.host.natives.remove("Race.StartRaceStats"));
    let mut driver = RaceDriver::with_graph(&row.id, RaceRun::new(p, 0.0), g);
    driver.start();
    for _ in 0..60 * 6 {
        driver.tick();
    }
    assert!(!driver.on_graph(), "the missing native stopped the graph");
    assert_eq!(driver.state(), State::RunHeat);
}
