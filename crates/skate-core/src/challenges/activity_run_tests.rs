use super::*;

const BOUNDARY: u64 = 0xB0;

fn ticks(run: &mut ActivityRun, n: usize) -> Vec<Command> {
    (0..n).flat_map(|_| run.tick()).collect()
}

/// Start, HUD loaded, teleport, the 1.0 s reposition delay, CountdownDelay 1.5 s and the 3.0 s HUD countdown.
fn running(params: Params) -> ActivityRun {
    let mut run = ActivityRun::new(params);
    run.start();
    assert_eq!(run.state(), State::SetupCommon);
    run.handle(Event::HudLoaded);
    run.handle(Event::TeleportFinished);
    ticks(&mut run, 61 + 91 + 181);
    assert_eq!(run.state(), State::RunChallenge);
    run
}

fn gap(lot: Option<Lot>) -> Params {
    Params { boundary: Some(BOUNDARY), lot, ..Params::retail("otl_a_gap_01", Variant::GapTag) }
}

fn lot(not_passed: &[&str]) -> Lot {
    Lot { passed: false, count: 6, not_passed: not_passed.iter().map(|s| s.to_string()).collect() }
}

#[test]
fn the_setup_waits_for_the_hud_and_the_teleport_then_counts_down() {
    let mut run = ActivityRun::new(gap(None));
    let out = run.start();
    assert!(out.contains(&Command::CreateHud) && out.contains(&Command::EnterAiChallenge));
    assert!(run.handle(Event::TeleportFinished).is_empty(), "no reposition delay before the HUD loaded");
    let out = run.handle(Event::HudLoaded);
    assert!(out.contains(&Command::RepositionToLocation));
    run.handle(Event::TeleportFinished);
    let out = ticks(&mut run, 61);
    assert!(out.contains(&Command::SetSessionMarker) && out.contains(&Command::PinPlayer(true)));
    assert_eq!(run.state(), State::Countdown);
    let out = ticks(&mut run, 91);
    assert!(out.contains(&Command::StartCountdownHud { ticks: 180 }));
    let out = ticks(&mut run, 181);
    assert!(out.contains(&Command::StartTimerHud { ticks: 7200 }) && out.contains(&Command::PinPlayer(false)));
    assert_eq!(run.state(), State::RunChallenge);
}

#[test]
fn a_finish_owns_it_after_the_end_delay_and_the_highlight() {
    let mut run = running(gap(None));
    ticks(&mut run, 600);
    let out = run.handle(Event::AllObjectivesComplete { sequence_score: 0.0 });
    assert!(out.contains(&Command::Evaluation(false)));
    assert!((run.competitor().time - 10.0).abs() < 0.05, "{}", run.competitor().time);
    let out = ticks(&mut run, 121);
    assert!(out.contains(&Command::HighlightFromDefinition) && out.contains(&Command::PlayHighlightReel));
    let out = run.handle(Event::HighlightReelComplete);
    assert!(out.iter().any(|c| matches!(c, Command::Results { result: Completion::Owned, .. })));
    assert!(out.contains(&Command::SetHighScore(run.competitor().time)));
    assert!(out.iter().any(|c| matches!(c, Command::OpenEndDialog { passed: true, change_difficulty: false, .. })));
    let out = run.handle(Event::Continue);
    assert_eq!(out.last(), Some(&Command::Complete(Completion::Owned)));
    assert!(run.finished());
}

#[test]
fn time_up_fails_without_a_highlight() {
    let mut run = running(gap(None));
    let out = ticks(&mut run, 7201);
    assert!(!out.contains(&Command::PlayHighlightReel));
    assert!(out.iter().any(|c| matches!(c, Command::Results { result: Completion::Abandoned, .. })));
    assert!(!out.iter().any(|c| matches!(c, Command::SetHighScore(_))));
    assert!(out.iter().any(|c| matches!(c, Command::OpenEndDialog { passed: false, change_difficulty: true, .. })));
    assert_eq!(run.competitor().finish, Some(Finish::TimeUp));
}

#[test]
fn abandon_skips_results_and_the_dialog() {
    let mut run = running(gap(None));
    let out = run.handle(Event::Abandon);
    assert_eq!(out, vec![Command::QuitSpeech, Command::PinPlayer(false), Command::Complete(Completion::Abandoned)]);
}

#[test]
fn leaving_the_area_repositions_after_the_out_of_bounds_time() {
    let mut run = running(gap(None));
    let out = run.handle(Event::TriggerExit { volume: BOUNDARY });
    assert!(out.contains(&Command::ReturnToChallengeArea));
    let out = ticks(&mut run, 301);
    assert!(out.contains(&Command::RepositionToLocation));
    assert_eq!(run.state(), State::RunChallenge);
    run.handle(Event::TriggerExit { volume: BOUNDARY });
    run.handle(Event::TriggerEnter { volume: BOUNDARY });
    assert!(!ticks(&mut run, 301).contains(&Command::RepositionToLocation));
}

#[test]
fn the_last_activity_of_a_lot_shows_owned_it_and_no_more_activities() {
    let mut run = running(gap(Some(lot(&["otl_a_gap_01"]))));
    run.handle(Event::AllObjectivesComplete { sequence_score: 0.0 });
    ticks(&mut run, 121);
    let out = run.handle(Event::HighlightReelComplete);
    assert!(out.contains(&Command::ShowHud(HudComponent::OwnedIt, true)));
    assert!(run.completed_lot());
    let out = ticks(&mut run, 181);
    assert!(out.contains(&Command::ShowHud(HudComponent::OwnedIt, false)));
    assert!(out.iter().any(|c| matches!(c, Command::OpenEndDialog { more_activities: false, .. })));
}

#[test]
fn another_activity_shows_the_lot_progress() {
    let mut run = running(gap(Some(lot(&["otl_a_gap_01", "otl_a_tag_01", "otl_a_accu_01"]))));
    run.handle(Event::AllObjectivesComplete { sequence_score: 0.0 });
    ticks(&mut run, 121);
    run.handle(Event::HighlightReelComplete);
    let out = ticks(&mut run, 61);
    assert!(out.contains(&Command::LotProgress { completed: 4, count: 6 }));
    let out = ticks(&mut run, 121);
    assert!(out.iter().any(|c| matches!(c, Command::OpenEndDialog { more_activities: true, .. })));
}

#[test]
fn retry_starts_the_challenge_again_with_a_fresh_clock() {
    let mut run = running(gap(None));
    ticks(&mut run, 7201);
    assert_eq!(run.state(), State::EndOptions);
    let out = run.handle(Event::Retry);
    assert!(out.contains(&Command::PresentationLock(false)) && out.contains(&Command::RepositionToLocation));
    assert!(out.contains(&Command::CloseLoadingScreen), "hudretry clears ClosedLoadingScreen");
    ticks(&mut run, 91 + 181);
    assert_eq!(run.state(), State::RunChallenge);
    assert_eq!(run.time_left_ticks(), Some(7200));
}

#[test]
fn the_pause_menu_restart_keeps_the_loading_screen_closed() {
    let mut run = running(gap(None));
    let out = run.handle(Event::Restart);
    assert_eq!(run.state(), State::Countdown);
    assert!(!out.contains(&Command::CloseLoadingScreen), "restartchallenge leaves ClosedLoadingScreen set");
}

#[test]
fn accumulation_counts_the_rows_value_until_the_target() {
    let params = Params { required_time: 3.0, accumulation: Accumulation::AirTime,
        ..Params::retail("otl_a_accu_01", Variant::Accumulation) };
    let mut run = ActivityRun::new(params);
    let mut out = run.start();
    out.extend(run.handle(Event::HudLoaded));
    run.handle(Event::TeleportFinished);
    out.extend(ticks(&mut run, 61));
    assert!(out.contains(&Command::DpoSetup { format: DpoFormat::Time, icon: DpoIcon::Accumulation }));
    assert!(out.contains(&Command::DpoParams { value: 0.0, target: 3.0 }));
    ticks(&mut run, 91 + 181);
    let air = |t: f32| Event::ObjectiveComplete { index: 0, completed: 1,
        sequence: Some(SequenceValues { air_time: t, score: 500.0, ..Default::default() }) };
    let out = run.handle(air(2.0));
    assert!(out.contains(&Command::ResetObjectives) && !out.contains(&Command::DpoClose));
    let out = run.handle(air(0.8));
    assert!(out.contains(&Command::DpoClose) && out.contains(&Command::ResetObjectives));
    assert!(!run.competitor().complete);
    let out = run.handle(air(0.5));
    assert!(out.contains(&Command::Evaluation(false)));
    assert_eq!(run.competitor().result, Completion::Owned);
}

#[test]
fn accumulation_resets_the_objectives_after_the_timer_starts() {
    let mut run = ActivityRun::new(Params::retail("otl_a_accu_01", Variant::Accumulation));
    run.start();
    run.handle(Event::HudLoaded);
    run.handle(Event::TeleportFinished);
    let out = ticks(&mut run, 61 + 91 + 181);
    assert_eq!(run.state(), State::RunChallenge);
    let start = out.iter().position(|c| *c == Command::PinPlayer(false)).unwrap();
    assert_eq!(out[start..], [Command::PinPlayer(false), Command::StartTimerHud { ticks: Timers::ticks(120.0) },
        Command::ResetObjectives]);
}

#[test]
fn air_only_accumulation_filters_the_trick_types() {
    let params = Params { accumulation: Accumulation::AirOnly, ..Params::retail("otl_a_accu_01", Variant::Accumulation) };
    let mut run = ActivityRun::new(params);
    run.start();
    run.handle(Event::HudLoaded);
    run.handle(Event::TeleportFinished);
    assert!(ticks(&mut run, 61).contains(&Command::TrickFilter(TrickFilter::AirOnly)));
}

#[test]
fn a_trick_list_counts_each_entry_once() {
    let params = Params { objective_count: 3, ..Params::retail("otl_a_list_01", Variant::TrickList) };
    let mut run = running(params);
    let done = |i| Event::ObjectiveComplete { index: i, completed: 0, sequence: None };
    assert!(run.handle(done(1)).contains(&Command::DpoParams { value: 1.0, target: 3.0 }));
    assert!(run.handle(done(1)).is_empty());
    assert!(run.handle(done(0)).contains(&Command::DpoParams { value: 2.0, target: 3.0 }));
    run.handle(Event::AllObjectivesComplete { sequence_score: 0.0 });
    assert_eq!(run.competitor().result, Completion::Owned);
}

#[test]
fn a_simultaneous_trick_uses_the_solo_list_and_its_own_highlight() {
    let params = Params::retail("otl_a_simul_01", Variant::SimultaneousTrick);
    let mut run = ActivityRun::new(params);
    run.start();
    run.handle(Event::HudLoaded);
    run.handle(Event::TeleportFinished);
    assert!(ticks(&mut run, 61).contains(&Command::RemakeObjectivesSolo));
    ticks(&mut run, 91 + 181);
    assert_eq!(run.handle(Event::SequenceBegin), vec![Command::MarkHighlightStart]);
    let out = run.handle(Event::AllObjectivesComplete { sequence_score: 1200.0 });
    assert!(out.contains(&Command::HighlightFromDefinition));
    let out = ticks(&mut run, 121);
    assert!(!out.contains(&Command::HighlightFromDefinition), "the highlight is the finish's");
    assert_eq!(run.competitor().score, 1200.0);
}

/// An owned run (finish after 10 s), Retry from the end options, the new run's clock running out: its Results row.
fn retry_after_owning_then_time_up(params: Params, finish: Event) -> (f32, Option<Command>) {
    let mut run = running(params);
    ticks(&mut run, 600);
    run.handle(finish);
    let first = run.competitor().time;
    ticks(&mut run, 121);
    run.handle(Event::HighlightReelComplete);
    assert_eq!(run.state(), State::EndOptions);
    run.handle(Event::Retry);
    ticks(&mut run, 91 + 181);
    assert_eq!(run.state(), State::RunChallenge);
    let out = ticks(&mut run, 7201);
    (first, out.into_iter().find(|c| matches!(c, Command::Results { .. })))
}

#[test]
fn accumulation_keeps_the_finish_time_across_a_retry() {
    // freeskate_ol_accumulation: only setup_common sets V.FinishTime = -1; setup_challenge leaves it.
    let params = Params { required_points: 100.0, ..Params::retail("otl_a_accu_01", Variant::Accumulation) };
    let done = Event::ObjectiveComplete { index: 0, completed: 1, sequence: Some(SequenceValues { score: 200.0, ..Default::default() }) };
    let (first, results) = retry_after_owning_then_time_up(params, done);
    assert!(first > 9.9);
    assert_eq!(results, Some(Command::Results { result: Completion::Abandoned, time: first, score: 0.0 }));
}

#[test]
fn a_trick_list_retried_after_owning_stays_owned_when_the_clock_runs_out() {
    // freeskate_ol_trick_list setup_challenge resets neither V.ChallengeCompleteResult nor V.FinishTime.
    let params = Params { objective_count: 1, ..Params::retail("otl_a_list_01", Variant::TrickList) };
    let (first, results) = retry_after_owning_then_time_up(params, Event::AllObjectivesComplete { sequence_score: 0.0 });
    assert_eq!(results, Some(Command::Results { result: Completion::Owned, time: first, score: 0.0 }));
}

#[test]
fn a_simultaneous_trick_time_up_reports_score_minus_one_and_keeps_the_finish_time() {
    // freeskate_ol_simultaneous_trick results.stateenter: SkaterData.Score = -1 unless FinishReason is
    // NORMAL_COMPLETION; V.FinishTime is set only in setup_common.
    let params = Params::retail("otl_a_simul_01", Variant::SimultaneousTrick);
    let (first, results) = retry_after_owning_then_time_up(params, Event::AllObjectivesComplete { sequence_score: 900.0 });
    assert_eq!(results, Some(Command::Results { result: Completion::Abandoned, time: first, score: -1.0 }));
}
