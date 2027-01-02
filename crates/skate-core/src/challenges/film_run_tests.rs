use super::*;

const END: u64 = 0xE0D;
const BOUNDARY: u64 = 0xB0;

fn ftl() -> FilmRun {
    FilmRun::new(Params { ftl_end_volume: Some(END), ..Params::retail(Kind::Follow) })
}

fn film() -> FilmRun {
    FilmRun::new(Params { boundary: Some(BOUNDARY), ..Params::retail(Kind::Film) })
}

#[test]
fn every_speech_hook_names_its_own_row_field() {
    use Speech::*;
    let all = [Setup, Restart, LoseTimerExpired, TimeLimitLow, NotEnoughPoints, Wipeout, LineTimerExpired, LeftChallenge,
        CompleteAnObjective, Succeed, ReinforceOnFail, BeginReplay, Won, FailedAttemptOneObjective, Failed, Bailed, Quit];
    let fields: std::collections::BTreeSet<_> = all.iter().map(|s| s.field()).collect();
    assert_eq!(fields.len(), all.len());
    assert!(fields.iter().all(|f| f.starts_with("Audio")));
    assert_eq!((Quit.field(), Setup.field()), ("AudioPlayerQuitChallenge", "AudioPhotographerSetupPlayerSpeech"));
    assert_eq!(EndLoseTimerExpired.field(), LoseTimerExpired.field());
    let plain: Vec<_> = all.iter().copied().filter(|s| s.call() == SpeechCall::Plain).collect();
    assert_eq!(plain, [Won, FailedAttemptOneObjective, Failed, Bailed], "end_options' lines take the plain call");
    assert_eq!((EndLoseTimerExpired.call(), LoseTimerExpired.call(), Quit.call()),
        (SpeechCall::Plain, SpeechCall::Override, SpeechCall::Override));
}

#[test]
fn make_objectives_pins_the_player_again() {
    let out = film().start();
    assert_eq!(out.iter().filter(|c| **c == Command::PinPlayer(true)).count(), 2, "pin_player and make_objectives: {out:?}");
    assert_eq!(out[3..5], [Command::PinPlayer(true), Command::Evaluation(false)]);
}

#[test]
fn a_film_with_intro_events_waits_for_its_presentation() {
    let mut run = FilmRun::new(Params { intro_events: true, ..Params::retail(Kind::Film) });
    run.start();
    assert_eq!(run.handle(Event::HudLoaded), [Command::StartPresentation]);
    assert_eq!(run.state(), State::NisOverview);
    run.handle(Event::PresentationFinished);
    assert_eq!(run.state(), State::WaitForAssetLoad);
}

/// Ticks until the state changes (at most `limit`), all commands on the way.
fn tick_until(run: &mut FilmRun, state: State, limit: u32) -> Vec<Command> {
    let mut out = Vec::new();
    for _ in 0..limit {
        out.extend(run.tick());
        if run.state() == state {
            return out;
        }
    }
    panic!("not in {state:?} after {limit} ticks (in {:?})", run.state());
}

/// start -> hud -> assets -> AI -> teleport -> countdown done: the run is on.
fn to_running(run: &mut FilmRun) -> Vec<Command> {
    let mut out = run.start();
    assert_eq!(run.state(), State::PrefilmDisplay);
    out.extend(run.handle(Event::HudLoaded));
    assert_eq!(run.state(), State::WaitForAssetLoad, "no intro events: straight to setup");
    out.extend(run.handle(Event::AssetsLoaded));
    if run.state() == State::CheckAi {
        out.extend(run.handle(Event::AiExist(true)));
    }
    assert_eq!(run.state(), State::Countdown);
    out.extend(run.handle(Event::TeleportFinished));
    out.extend(tick_until(run, State::ChallengeRunning, 200));
    out
}

#[test]
fn the_teleport_turns_evaluation_on_and_scoring_low_locks_a_film_out() {
    let mut run = film();
    run.start();
    run.handle(Event::HudLoaded);
    run.handle(Event::AssetsLoaded);
    assert_eq!(run.state(), State::Countdown);
    assert_eq!(run.handle(Event::TeleportFinished).last(), Some(&Command::Evaluation(true)));
    tick_until(&mut run, State::ChallengeRunning, 400);
    run.handle(Event::NotEnoughPoints);
    let out = run.tick();
    assert!(out.ends_with(&[Command::ResetObjectives, Command::Evaluation(false)]), "{out:?}");
    assert!(run.handle(Event::ObjectiveComplete { killed: false, last: true }).is_empty(), "still locked out");
}

#[test]
fn the_reel_hides_only_the_results_banner() {
    let mut run = film();
    to_running(&mut run);
    run.handle(Event::ObjectiveComplete { killed: true, last: true });
    run.handle(Event::AllObjectivesComplete { killed: true });
    let out = tick_until(&mut run, State::HighlightReel, 1000);
    let at = out.iter().position(|c| *c == Command::KilledItEffect(false)).expect("effect stops");
    assert_eq!(out[at + 1], Command::ShowHud(HudComponent::KilledIt, false));
    assert!(!out.contains(&Command::ShowHud(HudComponent::OwnedIt, false)));
    assert!(out.ends_with(&[Command::Speech(Speech::BeginReplay), Command::PrepareReel { killed: true }, Command::PlayHighlightReel]));
}

#[test]
fn follow_the_leader_wins_when_the_owned_objective_completes_and_waits_half_a_second_for_a_kill() {
    let mut run = ftl();
    let out = to_running(&mut run);
    for c in [Command::PinPlayer(true), Command::SpawnAi, Command::PinAi(true), Command::RepositionPlayer, Command::ShowHud(HudComponent::DistanceMeter, true),
              Command::DistanceUpdates(true), Command::PinPlayer(false), Command::PinAi(false), Command::StartAiPaths, Command::ActivateStartObjectives] {
        assert!(out.contains(&c), "{c:?} missing");
    }
    assert!(!out.iter().any(|c| matches!(c, Command::StartTimerHud { .. })), "follow the leader has no film timer");
    // The leader reaches the end: it stops, the meter hides, a 10 s window opens.
    let out = run.handle(Event::TriggerEnter { volume: END, competitor: 1 });
    assert!(out.contains(&Command::PinLeader) && out.contains(&Command::StartTimerHud { ticks: 600 }));
    assert_eq!(run.ftl_ticks(), Some(600));
    // The player reaches the end volume: the owned objective completes; the owned banner waits 0.5 s.
    run.handle(Event::AllObjectivesComplete { killed: false });
    assert_eq!(run.result(), Flow::Win);
    let out = tick_until(&mut run, State::KilledIt, 40);
    assert!(out.contains(&Command::ShowHud(HudComponent::OwnedIt, true)));
    tick_until(&mut run, State::HighlightReel, 200);
    run.handle(Event::HighlightReelComplete);
    assert_eq!(run.state(), State::EndOptions);
    let out = run.handle(Event::Continue);
    assert_eq!(out.last(), Some(&Command::Complete(Completion::Owned)));
}

#[test]
fn follow_the_leader_ends_abandoned_when_the_ten_second_window_runs_out_and_a_bail_changes_nothing() {
    let mut run = ftl();
    to_running(&mut run);
    assert!(run.handle(Event::Wipeout).is_empty(), "AllowPlayerBail: the run goes on");
    assert_eq!(run.state(), State::ChallengeRunning);
    run.handle(Event::TriggerEnter { volume: END, competitor: 0 });
    assert_eq!(run.ftl_ticks(), None, "only the leader's entry opens the window");
    run.handle(Event::TriggerEnter { volume: END, competitor: 1 });
    tick_until(&mut run, State::KilledIt, 602);
    assert_eq!(run.result(), Flow::Lose);
    tick_until(&mut run, State::EndOptions, 100);
    assert_eq!(run.handle(Event::Continue).last(), Some(&Command::Complete(Completion::Abandoned)));
}

#[test]
fn follow_the_leader_too_far_behind_fails_the_objective_and_ends_the_run() {
    let mut run = ftl();
    to_running(&mut run);
    let out = run.handle(Event::ObjectiveFailed { killed: false });
    assert!(out.contains(&Command::FailAllObjectives) && out.contains(&Command::CentralMessage(Message::ObjectiveFailure)));
    assert_eq!(run.state(), State::KilledIt, "cleanup ran and went on");
    let out = tick_until(&mut run, State::EndOptions, 100);
    // killed_it.timerexpired@8-36: a loss has no banner to hide, and no reel.
    assert!(!out.iter().any(|c| matches!(c, Command::ShowHud(HudComponent::KilledIt | HudComponent::OwnedIt, false) | Command::PlayHighlightReel)),
        "{out:?}");
    let out = run.handle(Event::Retry);
    assert_eq!(run.state(), State::WaitForAssetLoad, "restarted -> setup -> asset wait");
    assert!(out.contains(&Command::ResetObjectives));
    run.handle(Event::AssetsLoaded);
    assert_eq!(run.state(), State::Countdown, "the leader exists already: no new spawn on a restart");
}

#[test]
fn a_loss_disables_the_pause_menu_twice_and_a_failed_objective_picks_the_end_speech() {
    let mut run = ftl();
    to_running(&mut run);
    let out = run.handle(Event::ObjectiveFailed { killed: false });
    // killed_it.stateenter@2 and @15
    assert!(out.ends_with(&[Command::PauseMenu(false), Command::PinPlayer(true), Command::PauseMenu(false)]), "{out:?}");
    let out = tick_until(&mut run, State::EndOptions, 100);
    // end_options.stateenter@163-178: ObjectiveFail without a completed objective is the failed line.
    assert!(out.contains(&Command::Speech(Speech::Failed)), "{out:?}");
    let mut run = ftl();
    to_running(&mut run);
    run.handle(Event::ObjectiveComplete { killed: false, last: false });
    run.handle(Event::ObjectiveFailed { killed: false });
    let out = tick_until(&mut run, State::EndOptions, 100);
    assert!(out.contains(&Command::Speech(Speech::FailedAttemptOneObjective)), "{out:?}");
}

#[test]
fn a_session_marker_restarts_follow_the_leaders_paths_after_a_second_but_not_a_films() {
    let mut run = ftl();
    to_running(&mut run);
    assert_eq!(run.handle(Event::UseMarker), [Command::RespawnAiAtStart]);
    // usemarker@47-48: RestartAIPathTimerID = 1 s for the types that are not films
    assert!((60..=61).contains(&tick_until_command(&mut run, Command::StartAiPaths, 61)));
    let mut run = FilmRun::new(Params { competitors: 1, reset_objectives_on_marker: false, ..Params::retail(Kind::Film) });
    to_running(&mut run);
    assert_eq!(run.handle(Event::UseMarker), [Command::RespawnAiAtStart]);
    assert!((0..120).all(|_| !run.tick().contains(&Command::StartAiPaths)), "a film's riders restart only on the marker reset");
}

/// Ticks until `cmd` comes out; the tick count.
fn tick_until_command(run: &mut FilmRun, cmd: Command, limit: u32) -> u32 {
    for n in 1..=limit {
        if run.tick().contains(&cmd) {
            return n;
        }
    }
    panic!("{cmd:?} not out after {limit} ticks");
}

#[test]
fn an_offline_film_has_no_time_limit_but_keeps_the_low_time_speech() {
    let mut run = film();
    let out = to_running(&mut run);
    assert!(!out.iter().any(|c| matches!(c, Command::StartTimerHud { .. })), "no film clock offline (b999 §0.1)");
    assert_eq!(run.film_ticks(), None);
    let out: Vec<Command> = (0..181 * 60).flat_map(|_| run.tick()).collect();
    assert!(out.contains(&Command::Speech(Speech::TimeLimitLow)), "the warning timer still runs (b999 §0.2)");
    assert!(!out.contains(&Command::CentralMessage(Message::TimeUp)));
    assert_eq!(run.state(), State::ChallengeRunning, "past 180 s the film goes on");
    let mut anywhere = FilmRun::new(Params::retail(Kind::AnywhereFilm));
    let out = to_running(&mut anywhere);
    let out: Vec<Command> = out.into_iter().chain((0..31 * 60).flat_map(|_| anywhere.tick())).collect();
    assert!(!out.contains(&Command::Speech(Speech::TimeLimitLow)) && anywhere.state() == State::ChallengeRunning,
        "anywhere films: no FilmTimerLowLimit, no warning, no time limit (b1003 §4)");
}

#[test]
fn a_film_in_simul_play_runs_out_of_time_and_a_wipeout_rearms_instead_of_ending() {
    let mut run = FilmRun::new(Params { boundary: Some(BOUNDARY), simul_play: true, ..Params::retail(Kind::Film) });
    let out = to_running(&mut run);
    assert!(out.contains(&Command::StartTimerHud { ticks: 180 * 60 }));
    assert_eq!(run.film_ticks(), Some(180 * 60));
    let out = run.handle(Event::Wipeout);
    assert!(out.contains(&Command::FailAllObjectives) && out.contains(&Command::Speech(Speech::Wipeout)));
    let out: Vec<Command> = (0..95).flat_map(|_| run.tick()).collect();
    assert_eq!(run.state(), State::ChallengeRunning);
    assert!(out.contains(&Command::RepositionPlayer) && out.contains(&Command::ResetObjectives), "1.5 s later: back to the start, objectives re-armed");
    // The low-time speech at 5 s left, then time up.
    let out = tick_until(&mut run, State::KilledIt, 180 * 60 + 2);
    assert!(out.contains(&Command::Speech(Speech::TimeLimitLow)) && out.contains(&Command::CentralMessage(Message::TimeUp)));
}

#[test]
fn leaving_a_films_boundary_counts_down_and_coming_back_cancels_it() {
    let mut run = film();
    to_running(&mut run);
    let out = run.handle(Event::TriggerExit { volume: BOUNDARY });
    assert!(out.contains(&Command::CentralMessage(Message::ReturnToArea)));
    run.handle(Event::TriggerEnter { volume: BOUNDARY, competitor: 0 });
    for _ in 0..400 {
        assert!(!run.tick().contains(&Command::CentralMessage(Message::OutOfBounds)));
    }
    run.handle(Event::TriggerExit { volume: BOUNDARY });
    let out: Vec<Command> = (0..303).flat_map(|_| run.tick()).collect();
    assert!(out.contains(&Command::CentralMessage(Message::OutOfBounds)) && out.contains(&Command::RepositionPlayer), "a film repairs: back to the start");
    assert_eq!(out.iter().filter(|c| **c == Command::RepositionPlayer).count(), 1,
        "once: the selector runs before the out-of-bounds flag is set (b999 §2)");
    assert_eq!(run.state(), State::ChallengeRunning);
}

#[test]
fn a_kill_beats_a_pending_owned_and_the_retail_values_are_data() {
    let mut run = film();
    to_running(&mut run);
    run.handle(Event::AllObjectivesComplete { killed: false });
    let out = run.handle(Event::AllObjectivesComplete { killed: true });
    assert!(out.contains(&Command::KilledItEffect(true)));
    assert_eq!((run.state(), run.result()), (State::KilledIt, Flow::Kill));
    let p = Params::retail(Kind::AnywhereFilm);
    assert_eq!((p.total_film_time, p.prefilm_time, p.rules.no_boundary, p.allow_objective_failure), (30.0, 1.0, true, true));
    assert_eq!((Params::retail(Kind::Follow).ftl_window, Params::retail(Kind::Follow).competitors), (10.0, 1));
}

/// b1056: while tracking unique tricks, an accepted objective completion commits the group's candidate; once locked
/// out (all complete) a later completion commits nothing.
#[test]
fn a_tracking_film_commits_the_unique_trick_on_each_accepted_completion() {
    let mut run = FilmRun::new(Params { boundary: Some(BOUNDARY), track_unique: true, ..Params::retail(Kind::Film) });
    let start = to_running(&mut run);
    let clear = start.iter().position(|c| *c == Command::AbdClearList).expect("the countdown clears the ABD list");
    assert_eq!(start.get(clear + 1), Some(&Command::ShowHud(HudComponent::Abd, true)), "{start:?}");
    let out = run.handle(Event::ObjectiveComplete { killed: true, last: false });
    assert!(out.contains(&Command::AddLastUniqueTrick { killed: true }), "{out:?}");
    run.handle(Event::AllObjectivesComplete { killed: true });
    assert!(run.handle(Event::ObjectiveComplete { killed: true, last: false }).is_empty(), "locked out");
}

#[test]
fn a_completed_objective_adds_its_highlight_and_the_reel_keeps_the_results_tier() {
    let mut run = film();
    to_running(&mut run);
    let out = run.handle(Event::ObjectiveComplete { killed: false, last: false });
    assert!(out.contains(&Command::AddHighlight { killed: false }), "{out:?}");
    assert!(!out.iter().any(|c| matches!(c, Command::AddLastUniqueTrick { .. })), "not tracking unique tricks");
    assert!(!to_running(&mut film()).contains(&Command::AbdClearList), "no ABD list without tracking");
    run.handle(Event::AllObjectivesComplete { killed: true });
    let out = tick_until(&mut run, State::HighlightReel, 400);
    let prepare = out.iter().position(|c| *c == Command::PrepareReel { killed: true });
    let play = out.iter().position(|c| *c == Command::PlayHighlightReel);
    assert!(prepare.is_some() && prepare < play, "the reel keeps the killed tier before it plays: {out:?}");
}
fn photo() -> FilmRun {
    FilmRun::new(Params { boundary: Some(BOUNDARY), ..Params::retail(Kind::Photo) })
}

#[test]
fn a_photo_shows_its_shot_lets_the_player_pick_and_then_offers_continue() {
    let mut run = photo();
    to_running(&mut run);
    let out = run.handle(Event::ObjectiveComplete { killed: false, last: true });
    let clear = out.iter().position(|c| *c == Command::RemoveAllHighlights);
    let add = out.iter().position(|c| *c == Command::AddHighlight { killed: false });
    assert!(clear.is_some() && clear < add, "a photo keeps only the newest shot: {out:?}");
    run.handle(Event::AllObjectivesComplete { killed: false });
    tick_until(&mut run, State::DisplayPhoto, 60);
    assert!(!matches!(run.state(), State::KilledIt | State::HighlightReel));
    let mut out = Vec::new();
    for _ in 0..400 {
        out.extend(run.tick());
        if out.contains(&Command::PlayHighlightReel) {
            break;
        }
    }
    assert!(out.contains(&Command::PauseSimulation(true)) && out.contains(&Command::PlayHighlightReel), "the photo NIS after the banner: {out:?}");
    assert_eq!(run.state(), State::DisplayPhoto);
    // display_photo.nischallengenotify@44-56 goes on to end_options, whose enter has no speech or dialog for a photo
    // (@132-139); the picker's close (cMsgNISComplete) finds nothing to do there.
    assert_eq!(run.handle(Event::NisChallengeNotify), vec![Command::OpenPhotoSelection, Command::PauseMenu(true)]);
    assert_eq!(run.state(), State::EndOptions);
    assert!(run.handle(Event::NisComplete).is_empty());
    run.handle(Event::Continue);
    assert!(run.finished());
}

#[test]
fn photo_cleanup_and_display_photo_follow_photo_skate2() {
    for killed in [false, true] {
        let mut run = photo();
        to_running(&mut run);
        run.handle(Event::ObjectiveComplete { killed, last: true });
        let mut out = run.handle(Event::AllObjectivesComplete { killed });
        for _ in 0..60 {
            if run.state() == State::DisplayPhoto {
                break;
            }
            out.extend(run.tick());
        }
        assert_eq!(run.state(), State::DisplayPhoto);
        // challenge_cleanup.stateenter has no SetEvaluationStatus; display_photo.stateenter@13-17 pins the player and
        // plays AudioPlayerSucceedChallenge, the pause menu left alone.
        assert!(!out.contains(&Command::Evaluation(false)), "{out:?}");
        let enter = out.iter().position(|c| *c == Command::SessionMarkerSet(false)).unwrap();
        assert_eq!(out[enter + 1..], [Command::PinPlayer(true), Command::Speech(Speech::Succeed)], "{out:?}");
        let mut out = Vec::new();
        for _ in 0..400 {
            out.extend(run.tick());
            if out.contains(&Command::PlayHighlightReel) {
                break;
            }
        }
        // display_photo.timerexpired ReplayWait@11-100: only the result's banner, no timer HUD outside SimulPlay.
        let banner = if killed { vec![Command::KilledItEffect(false), Command::ShowHud(HudComponent::KilledIt, false)] }
            else { vec![Command::ShowHud(HudComponent::OwnedIt, false)] };
        let expected = [banner, vec![Command::ShowHud(HudComponent::Objective, false), Command::PauseSimulation(true),
            Command::PrepareReel { killed }, Command::PlayHighlightReel]].concat();
        assert_eq!(out, expected);
    }
}

#[test]
fn a_photo_rearms_after_a_bail_or_a_failed_objective_and_fails_outside_its_scoring_boundary() {
    let mut run = photo();
    to_running(&mut run);
    let out = run.handle(Event::Wipeout);
    assert!(!out.contains(&Command::Speech(Speech::Wipeout)), "no film wipeout line for a photo");
    let mut out = Vec::new();
    for _ in 0..100 {
        out.extend(run.tick());
    }
    assert!(out.contains(&Command::ResetObjectives) && !out.contains(&Command::RepositionPlayer), "re-armed in place: {out:?}");
    assert_eq!(run.state(), State::ChallengeRunning);
    run.handle(Event::ObjectiveFailed { killed: false });
    assert_eq!(run.state(), State::ChallengeRunning, "a failed photo objective re-arms");
    let mut out = Vec::new();
    for _ in 0..100 {
        out.extend(run.tick());
    }
    assert!(out.contains(&Command::ResetObjectives));
    run.handle(Event::LeftScoringBoundary { killed: false });
    assert_eq!(run.result(), Flow::Lose);
    assert_eq!(run.state(), State::ChallengeRunning, "the selector resumes until every objective is done");
    let p = Params::retail(Kind::AnywherePhoto);
    assert!(p.allow_player_bail && p.allow_objective_failure && p.rules.no_boundary && !p.reset_objectives_on_marker);
}

#[test]
fn a_replay_is_judged_on_its_killed_it_goals() {
    let run = |stored, killed_group| {
        let mut r = FilmRun::new(Params { stored, killed_group, ..Params::retail(Kind::Film) });
        to_running(&mut r);
        r
    };
    let own = Event::AllObjectivesComplete { killed: false };
    let mut first = run(Completion::Abandoned, true);
    assert!(first.handle(Event::ObjectiveFailed { killed: true }).is_empty(), "a first attempt ignores a failed kill goal");
    first.handle(own.clone());
    assert_eq!(first.result(), Flow::Win);
    let mut again = run(Completion::Owned, true);
    assert!(again.handle(own.clone()).is_empty() && again.handle(Event::ObjectiveFailed { killed: false }).is_empty());
    again.handle(Event::AllObjectivesComplete { killed: true });
    assert_eq!(again.result(), Flow::Kill);
    let mut plain = run(Completion::Owned, false);
    plain.handle(own);
    assert_eq!(plain.result(), Flow::Win, "a row without kill goals is owned again");
}

#[test]
fn the_first_skates_films_end_on_a_bail_and_its_first_one_lasts_the_whole_clock() {
    let own = |full_time| FilmRun::new(Params { simul_play: true, total_film_time: 2.0, ends_on_loss: true, full_time,
        allow_player_bail: false, ..Params::retail(Kind::Film) });
    let mut run = own(false);
    to_running(&mut run);
    run.handle(Event::Wipeout);
    tick_until(&mut run, State::EndOptions, 600);

    let mut run = own(true);
    to_running(&mut run);
    let clock = run.clock_ticks().expect("a film has a clock");
    for _ in 0..30 {
        run.tick();
    }
    assert_eq!(run.clock_ticks(), Some(clock - 30), "the HUD clock counts down");
    run.handle(Event::AllObjectivesComplete { killed: false });
    for _ in 0..30 {
        run.tick();
    }
    assert_eq!(run.state(), State::ChallengeRunning, "the goals are met, the clock is not out");
    let mut out = Vec::new();
    for _ in 0..600 {
        out.extend(run.tick());
    }
    assert_ne!(run.state(), State::ChallengeRunning);
    assert!(out.contains(&Command::Speech(Speech::Succeed)) && !out.contains(&Command::CentralMessage(Message::TimeUp)));
}

#[test]
fn leaving_the_area_a_film_has_to_stay_in_loses_it() {
    let mut run = FilmRun::new(Params { ends_on_loss: true, ..Params::retail(Kind::Film) });
    to_running(&mut run);
    assert!(run.handle(Event::LeftArea).contains(&Command::CentralMessage(Message::ChallengeFailed)));
    assert_ne!(run.state(), State::ChallengeRunning);
}
