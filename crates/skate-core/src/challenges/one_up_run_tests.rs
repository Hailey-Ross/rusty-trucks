use super::*;

/// A host stand-in: answers the presentation commands at once and gives each run the next scripted score (None = the
/// runner bails before landing anything). Returns every command seen, in order, until the run finishes or the script
/// runs dry.
fn play(run: &mut OneUpRun, scores: &mut std::collections::VecDeque<Option<f32>>, limit: u32) -> Vec<Command> {
    let mut seen = Vec::new();
    let mut queue: std::collections::VecDeque<Command> = run.start().into();
    for _ in 0..limit {
        while let Some(c) = queue.pop_front() {
            let reply = match &c {
                Command::Intro => Some(Event::IntroFinished),
                Command::FadeOut(_) => Some(Event::FadeOutDone),
                Command::Place { .. } => Some(Event::Placed),
                Command::FadeIn(_) => Some(Event::FadeInDone),
                Command::PlayHighlightReel => Some(Event::ReelComplete),
                Command::EndOptions { .. } => Some(Event::Continue),
                Command::RunStart { runner, .. } => match scores.pop_front() {
                    Some(Some(score)) => Some(Event::Sequence { competitor: *runner, score }),
                    Some(None) => Some(Event::Wipeout { competitor: *runner }),
                    None => return seen,
                },
                _ => None,
            };
            seen.push(c);
            if let Some(e) = reply {
                queue.extend(run.handle(e));
            }
        }
        if run.finished() {
            return seen;
        }
        queue.extend(run.tick());
    }
    seen
}

fn one_up() -> OneUpRun {
    let mut p = Params::retail(2);
    p.thresholds = [350.0, 350.0, 800.0, 800.0];
    OneUpRun::new(p)
}

#[test]
fn the_pro_sets_the_score_first_a_beaten_run_takes_the_lead_and_a_missed_one_gets_a_letter() {
    let mut run = one_up();
    // round 1: the pro sets 500, the player 1-ups with 600, the pro misses (letter, round over: the player leads)
    let mut scores: std::collections::VecDeque<Option<f32>> = [Some(500.0), Some(600.0), Some(100.0)].into();
    let seen = play(&mut run, &mut scores, 20_000);
    let runs: Vec<usize> = seen.iter().filter_map(|c| match c { Command::RunStart { runner, .. } => Some(*runner), _ => None }).collect();
    assert_eq!(runs, [1, 0, 1], "the pro goes first, then the player, then the pro again");
    assert!(seen.contains(&Command::Banner(Banner::ScoreSet { runner: 1, score: 500.0, first: true })));
    assert!(seen.contains(&Command::Banner(Banner::OneUpped { runner: 0 })));
    assert!(seen.contains(&Command::Banner(Banner::ScoreSet { runner: 0, score: 600.0, first: false })));
    assert!(seen.contains(&Command::ShowLetters { runner: 1, letters: 1 }));
    assert!(seen.contains(&Command::Banner(Banner::RoundOver { leader: 0 })), "fewer than two runners left: the round ends");
    assert_eq!(run.letters(), [0, 1]);
    // round 2 starts with the round's leader, the player
    let runs_after: Vec<usize> = seen.iter().skip_while(|c| !matches!(c, Command::Banner(Banner::RoundOver { .. })))
        .filter_map(|c| match c { Command::RunStart { runner, .. } => Some(*runner), _ => None }).collect();
    assert!(runs_after.is_empty() || runs_after[0] == 0);
}

#[test]
fn three_letters_eliminate_the_pro_and_the_player_owns_the_challenge() {
    let mut run = one_up();
    // Every round: the first runner sets 500, the other misses with 100 or bails: the pro collects three letters.
    let mut scores: std::collections::VecDeque<Option<f32>> =
        [Some(500.0), Some(600.0), Some(100.0), Some(700.0), None, Some(300.0), Some(100.0)].into();
    let seen = play(&mut run, &mut scores, 60_000);
    assert!(run.finished(), "the challenge ends once one competitor is left");
    assert_eq!(run.letters(), [0, 3]);
    assert!(seen.contains(&Command::Banner(Banner::Eliminated { runner: 1 })));
    assert!(seen.contains(&Command::Banner(Banner::Wins { winner: 0 })));
    assert!(seen.contains(&Command::PlayHighlightReel), "a win plays the reel");
    // The player's lines 600, 700 and 300 each beat their round's HighlightBestSequenceScore (0 again every round);
    // the pro's lines never touch the highlight. The reel adds the fallback clip first (only used with none).
    assert_eq!(seen.iter().filter(|c| **c == Command::HighlightBestLine).count(), 3);
    let reel = seen.iter().position(|c| *c == Command::PlayHighlightReel).unwrap();
    assert_eq!(seen[reel - 1], Command::HighlightIfNone);
    assert!(seen.contains(&Command::Results(vec![(0, 1, 0), (1, 2, 3)])));
    assert_eq!(seen.last(), Some(&Command::Complete(Completion::Owned)), "the graph never sets Killed");
}

#[test]
fn losing_skips_the_reel_and_ends_abandoned() {
    let mut run = one_up();
    // the pro always sets a score the player never beats
    let mut scores: std::collections::VecDeque<Option<f32>> =
        [Some(900.0), Some(100.0), Some(900.0), Some(100.0), Some(900.0), Some(100.0)].into();
    let seen = play(&mut run, &mut scores, 60_000);
    assert!(run.finished());
    assert_eq!(run.letters(), [3, 0]);
    assert!(!seen.contains(&Command::PlayHighlightReel), "no reel on a loss");
    assert!(seen.contains(&Command::EndOptions { won: false }));
    assert_eq!(seen.last(), Some(&Command::Complete(Completion::Abandoned)));
}

#[test]
fn a_zero_run_without_a_leader_gets_no_letter_and_the_next_runner_sets_the_score() {
    let mut run = one_up();
    let mut scores: std::collections::VecDeque<Option<f32>> = [None, Some(400.0)].into();
    let seen = play(&mut run, &mut scores, 20_000);
    assert!(seen.contains(&Command::Banner(Banner::ScoreNotSet)));
    assert_eq!(run.letters(), [0, 0], "no letter before anyone set a score");
    assert!(seen.contains(&Command::Banner(Banner::ScoreSet { runner: 0, score: 400.0, first: true })));
}

#[test]
fn the_pro_difficulty_follows_each_run_score_and_only_easy_hard_and_extreme_are_reachable() {
    let p = one_up().params;
    assert_eq!((p.skill_for(200.0), p.skill_for(500.0), p.skill_for(900.0)), (Skill::Easy, Skill::Hard, Skill::Extreme));
    let mut run = one_up();
    let mut scores: std::collections::VecDeque<Option<f32>> = [Some(900.0)].into();
    let seen = play(&mut run, &mut scores, 20_000);
    assert!(seen.contains(&Command::AiDifficulty { skill: Skill::Hard, multiplier: 1.05 }), "the start level");
    assert!(seen.contains(&Command::AiDifficulty { skill: Skill::Extreme, multiplier: 1.15 }), "after a 900 run (also the pro's own)");
}

#[test]
fn the_turn_line_takes_the_last_set_difficulty_param() {
    // countdown.stateenter@153-160 passes SpeechDifficultyParam, set by the last SetAIDifficulty (end_run's refresh of
    // the pro's 500: Hard = 2), not a level from the new run's score (0).
    let mut run = one_up();
    let mut scores: std::collections::VecDeque<Option<f32>> = [Some(500.0)].into();
    let seen = play(&mut run, &mut scores, 20_000);
    assert!(seen.contains(&Command::Speech { event: 1226, param: 2 }), "{seen:?}");
}

#[test]
fn the_round_first_score_talks_and_the_letters_board_updates_when_the_banner_ends() {
    let mut run = one_up();
    let mut scores: std::collections::VecDeque<Option<f32>> = [Some(500.0), Some(100.0)].into();
    let seen = play(&mut run, &mut scores, 20_000);
    let set = seen.iter().position(|c| *c == Command::Banner(Banner::ScoreSet { runner: 1, score: 500.0, first: true })).unwrap();
    assert_eq!(seen[set + 1], Command::Speech { event: 1216, param: 2 }, "end_run.stateenter@266-288");
    let letter = seen.iter().position(|c| *c == Command::ShowLetters { runner: 0, letters: 1 }).unwrap();
    let board = seen.iter().position(|c| *c == Command::Letters(vec![1, 0])).unwrap();
    // end_run.timerexpired ShowLettersTimerID@154-158: the board follows the letters banner, not end_run's entry
    // (the 3 s between them: challenge_graph_one_up_diff.rs).
    assert!(board > letter, "{seen:?}");
    let mut timed = one_up();
    let mut scores: std::collections::VecDeque<Option<f32>> = [Some(500.0), Some(100.0)].into();
    let mut letters_at_entry = false;
    let mut queue: std::collections::VecDeque<Command> = timed.start().into();
    for _ in 0..20_000 {
        while let Some(c) = queue.pop_front() {
            let reply = match &c {
                Command::Intro => Some(Event::IntroFinished),
                Command::FadeOut(_) => Some(Event::FadeOutDone),
                Command::Place { .. } => Some(Event::Placed),
                Command::FadeIn(_) => Some(Event::FadeInDone),
                Command::RunStart { runner, .. } => scores.pop_front().flatten().map(|score| Event::Sequence { competitor: *runner, score }),
                _ => None,
            };
            if let Some(e) = reply {
                queue.extend(timed.handle(e));
            }
        }
        let step = timed.tick();
        letters_at_entry |= step.iter().any(|c| matches!(c, Command::ShowLetters { .. }))
            && step.iter().any(|c| matches!(c, Command::Letters(_)));
        queue.extend(step);
    }
    assert!(!letters_at_entry, "the letters banner and the board come on different ticks");
}

/// Ticks from the n-th letters banner to the leaderboard update (ShowLettersTimerID) and on to end_run's exit (the
/// next FadeOut of setup_run or end_round's DPO reset).
fn letters_waits(mut run: OneUpRun, scores: &[Option<f32>], nth: usize) -> (u32, u32) {
    let mut scores: std::collections::VecDeque<Option<f32>> = scores.iter().copied().collect();
    let (mut seen, mut letter, mut board, mut left) = (0, None, None, None);
    let mut queue: std::collections::VecDeque<Command> = run.start().into();
    for tick in 0..60_000u32 {
        while let Some(c) = queue.pop_front() {
            match &c {
                Command::ShowLetters { .. } => {
                    seen += 1;
                    if seen == nth {
                        letter = Some(tick);
                    }
                }
                Command::Letters(_) if letter.is_some() && board.is_none() => board = Some(tick),
                Command::FadeOut(_) | Command::Dpo { target: None, title: None, .. } if board.is_some() => left = left.or(Some(tick)),
                _ => {}
            }
            let reply = match &c {
                Command::Intro => Some(Event::IntroFinished),
                Command::FadeOut(_) => Some(Event::FadeOutDone),
                Command::Place { .. } => Some(Event::Placed),
                Command::FadeIn(_) => Some(Event::FadeInDone),
                Command::RunStart { runner, .. } => scores.pop_front().flatten().map(|score| Event::Sequence { competitor: *runner, score }),
                _ => None,
            };
            if let Some(e) = reply {
                queue.extend(run.handle(e));
            }
        }
        if left.is_some() {
            break;
        }
        queue.extend(run.tick());
    }
    let (letter, board, left) = (letter.unwrap(), board.unwrap(), left.unwrap());
    (board - letter, left - board)
}

#[test]
fn end_run_waits_one_second_after_the_letters_or_three_after_their_banner() {
    // end_run.timerexpired: ShowLettersTimerID is 3 s; EndRunTimerID = AddHUDCountdownTimer(r5), r5 = 1.0 (pc 4), 3.0
    // after the Eliminated (pc 109) or OutForRound (pc 136) banner.
    // round over (two riders, the missing one leaves the round): 1 s
    assert_eq!(letters_waits(one_up(), &[Some(500.0), Some(100.0)], 1), (181, 61));
    // eliminated: the player misses the pro's score three rounds running
    let lose = [Some(900.0), Some(100.0), Some(900.0), Some(100.0), Some(900.0), Some(100.0)];
    assert_eq!(letters_waits(one_up(), &lose, 3), (181, 181));
    // out for the round, two riders left in it: 3 s
    let mut p = Params::retail(3);
    p.thresholds = [350.0, 350.0, 800.0, 800.0];
    assert_eq!(letters_waits(OneUpRun::new(p), &[Some(500.0), Some(100.0)], 1), (181, 181));
}

#[test]
fn end_round_waits_three_seconds_after_round_over_and_one_when_the_challenge_is_over() {
    // end_round.stateenter: EndRoundTimerID = AddHUDCountdownTimer(r5), r5 = 1.0 (pc 4), 3.0 with the RoundOver banner (pc 11).
    let mut run = one_up();
    let mut scores: std::collections::VecDeque<Option<f32>> =
        [Some(900.0), Some(100.0), Some(900.0), Some(100.0), Some(900.0), Some(100.0)].into();
    let mut queue: std::collections::VecDeque<Command> = run.start().into();
    let (mut round_over, mut fade_after, mut entered, mut wins) = (None, None, None, None);
    for tick in 0..60_000u32 {
        while let Some(c) = queue.pop_front() {
            match &c {
                Command::Banner(Banner::RoundOver { .. }) => round_over = round_over.or(Some(tick)),
                Command::FadeOut(_) if round_over.is_some() => fade_after = fade_after.or(Some(tick)),
                Command::Dpo { target: None, title: None, .. } if run.state() == State::EndRound => entered = Some(tick),
                Command::Banner(Banner::Wins { .. }) => wins = Some(tick),
                _ => {}
            }
            let reply = match &c {
                Command::Intro => Some(Event::IntroFinished),
                Command::FadeOut(_) => Some(Event::FadeOutDone),
                Command::Place { .. } => Some(Event::Placed),
                Command::FadeIn(_) => Some(Event::FadeInDone),
                Command::RunStart { runner, .. } => scores.pop_front().flatten().map(|score| Event::Sequence { competitor: *runner, score }),
                _ => None,
            };
            if let Some(e) = reply {
                queue.extend(run.handle(e));
            }
        }
        if wins.is_some() {
            break;
        }
        queue.extend(run.tick());
    }
    assert_eq!(fade_after.unwrap() - round_over.unwrap(), 181, "after RoundOver");
    assert_eq!(wins.unwrap() - entered.unwrap(), 61, "challenge over");
}

#[test]
fn only_the_players_round_over_line_carries_the_one_letter_param() {
    // end_round.stateenter@174-211: PlaySkaterSpeech(1224) has no param; 1223 has the NumLetters == 1 one.
    let mut run = one_up();
    let mut scores: std::collections::VecDeque<Option<f32>> = [Some(500.0), Some(600.0), Some(100.0)].into();
    let seen = play(&mut run, &mut scores, 20_000);
    assert!(seen.contains(&Command::Speech { event: 1224, param: 0 }), "{seen:?}");
    let mut run = one_up();
    let mut scores: std::collections::VecDeque<Option<f32>> = [Some(500.0), Some(100.0)].into();
    let seen = play(&mut run, &mut scores, 20_000);
    assert!(seen.contains(&Command::Speech { event: 1223, param: 1 }), "{seen:?}");
}

#[test]
fn the_intro_waits_check_players_half_second() {
    let mut run = one_up();
    assert!(run.start().is_empty());
    for _ in 0..Timers::ticks(0.5) {
        assert!(run.tick().is_empty());
    }
    assert_eq!(run.tick(), [Command::Intro], "check_players.stateenter@17: WaitOnPresEntitiesTimerID 0.5 s");
}

#[test]
fn the_run_lasts_the_time_limit_and_a_bail_ends_it_three_seconds_later() {
    let mut run = one_up();
    let mut scores: std::collections::VecDeque<Option<f32>> = [Some(500.0)].into();
    let seen = play(&mut run, &mut scores, 20_000);
    assert!(seen.contains(&Command::RunStart { runner: 1, ticks: 1200 }), "20 s");
    let mut bail = one_up();
    let mut scores: std::collections::VecDeque<Option<f32>> = [None].into();
    let seen = play(&mut bail, &mut scores, 20_000);
    assert!(seen.contains(&Command::Banner(Banner::Bailed { runner: 1 })));
    assert!(seen.contains(&Command::Speech { event: 1210, param: 0 }), "the pro's bail line");
}
