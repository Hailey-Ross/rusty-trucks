use super::execute::{nearest_recovery, TWO_FOOT_IMPACT};
use super::locomotion::{pace_to_end, Entry, Input, Playing, Start, AIR_STAGE, STAGES};
use super::*;

const DT: f32 = 1.0 / 60.0;

fn input() -> Input {
    Input {
        dt: DT,
        body_speed: 3.0,
        vertical_velocity: 0.0,
        in_air: false,
        time_to_land: 0.0,
        sprint: false,
        mount: false,
        sprint_steps: [0.1, 0.1],
        two_foot_speed: 5.0,
    }
}
fn playing(time: f32) -> Option<Playing> {
    Some(Playing {
        time,
        length: 0.2,
        authored_speed: Some(3.0),
    })
}
fn flags(entry: Entry) -> Flags {
    Flags {
        dismounting: entry == Entry::Dismount,
        landing: entry == Entry::Land,
        runout_front: entry == Entry::RunoutFront,
        runout_back: entry == Entry::RunoutBack,
    }
}
/// Plays the current stage out and lets the next one take over.
fn finish_stage(run: &mut Locomotion) {
    assert_eq!(run.step(&input(), playing(0.19)), Some(Start::Sequence));
    assert_eq!(run.step(&input(), playing(0.0)), None);
    assert!(run.queued());
    assert_eq!(run.step(&input(), playing(DT)), None);
    assert!(!run.queued());
}

#[test]
fn stages_follow_each_other_once_and_wrap() {
    let mut run = Locomotion::default();
    run.begin(3.0, 0.0, false);
    assert_eq!(run.step(&input(), playing(0.05)), None);
    for stage in 1..=STAGES {
        finish_stage(&mut run);
        assert_eq!(run.stage(), stage % STAGES);
    }
}

#[test]
fn the_hook_picks_the_foot_and_the_entry_lasts_six_stages() {
    let mut run = Locomotion::default();
    run.initialize(flags(Entry::Dismount), 1);
    assert!(run.dismounting());
    run.begin(3.0, 0.0, false);
    assert_eq!(run.stage(), 3);
    for _ in 0..6 {
        assert!(run.dismounting());
        assert_eq!(run.selector(true), b"Dismount");
        finish_stage(&mut run);
    }
    assert!(!run.dismounting());
    assert_eq!(run.selector(true), b"Run");
    assert_eq!(run.selector(false), b"RunNB");
}

#[test]
fn a_landing_goes_from_the_landing_clips_to_the_way_out() {
    for (two_foot, first) in [(true, &b"Land"[..]), (false, &b"Land1FT"[..])] {
        let mut run = Locomotion::default();
        run.initialize(flags(Entry::Land), 0);
        run.begin(3.0, -4.0, two_foot);
        for _ in 0..3 {
            assert_eq!(run.selector(true), first);
            finish_stage(&mut run);
        }
        assert_eq!(run.selector(true), b"LandOut");
        assert!(run.landing());
    }
}

#[test]
fn a_foot_is_down_early_in_its_contact_stage_only() {
    let mut run = Locomotion::default();
    run.begin(3.0, 0.0, false);
    run.step(&input(), playing(0.02));
    assert!(run.foot_down(0, false) && !run.foot_down(1, false));
    assert!(run.foot_down(1, true) && !run.foot_down(0, true));
    run.step(&input(), playing(0.12));
    assert!(!run.foot_down(0, false));
    finish_stage(&mut run);
    assert!(!run.foot_down(0, false));
}

#[test]
fn a_jump_takes_the_air_stage_and_lands_on_the_other_foot() {
    let mut run = Locomotion::default();
    run.begin(3.0, 0.0, false);
    let mut air = Input {
        in_air: true,
        time_to_land: 0.6,
        vertical_velocity: 3.0,
        mount: true,
        ..input()
    };
    assert_eq!(run.step(&air, playing(0.05)), Some(Start::Blend));
    assert_eq!(run.stage(), AIR_STAGE);
    assert_eq!(run.selector(true), b"Jump");
    assert_eq!(run.step(&air, playing(0.0)), None);
    assert!(run.air_mount_requested());
    assert!(run.in_jump_air(0, false, 0.4) && !run.in_jump_air(1, false, 0.4));
    assert!(!run.in_jump_air(0, false, 0.7));
    assert!(!run.quit_allowed());
    air.time_to_land = 0.1;
    air.vertical_velocity = -6.0;
    run.step(&air, playing(0.1));
    assert!(!run.in_jump_air(0, false, 0.4));
    assert_eq!(run.step(&input(), playing(0.15)), Some(Start::Blend));
    assert_eq!(run.stage(), 3);
    assert_eq!(run.selector(true), b"Land");
    assert!(!run.jumping() && !run.air_mount_requested());
}

#[test]
fn a_short_hop_keeps_running() {
    let mut run = Locomotion::default();
    run.begin(3.0, 0.0, false);
    let hop = Input {
        in_air: true,
        time_to_land: 0.1,
        ..input()
    };
    assert_eq!(run.step(&hop, playing(0.05)), None);
    assert!(!run.jumping());
}

#[test]
fn leaving_needs_a_slow_body_and_starting_again_needs_time() {
    let mut run = Locomotion::default();
    assert!(run.may_start());
    run.begin(3.0, 0.0, false);
    assert!(!run.quit_allowed());
    run.step(
        &Input {
            body_speed: 0.5,
            ..input()
        },
        playing(0.05),
    );
    assert!(run.quit_allowed());
    run.end();
    assert!(!run.may_start());
    run.tick(0.4);
    assert!(!run.may_start());
    run.tick(0.2);
    assert!(run.may_start());
}

#[test]
fn sprint_level_builds_up_for_the_sprint_mount() {
    let mut run = Locomotion::default();
    run.begin(3.0, 0.0, false);
    let sprint = Input {
        sprint: true,
        ..input()
    };
    for _ in 0..6 {
        run.step(&sprint, playing(0.05));
    }
    assert!(run.sprint_mount());
    for _ in 0..3 {
        run.step(&input(), playing(0.05));
    }
    assert!(!run.sprint_mount());
}

#[test]
fn blend_speed_is_the_value_whose_clips_move_like_the_body() {
    let mut run = Locomotion::default();
    run.set_curve(vec![(1.0, 6.0), (0.3, 2.0), (0.8, 4.0)]);
    assert_eq!(run.blend_speed(1.0), 0.3);
    assert!((run.blend_speed(3.0) - 0.55).abs() < 1.0e-6);
    assert!((run.blend_speed(5.0) - 0.9).abs() < 1.0e-6);
    assert_eq!(run.blend_speed(9.0), 1.0);
}

#[test]
fn a_clip_is_paced_to_end_at_the_landing() {
    let half = Playing {
        time: 0.5,
        length: 1.0,
        authored_speed: None,
    };
    assert_eq!(pace_to_end(half, 1.0, 1.0), Some(0.5));
    // The same clip read at half rate is twice as long.
    let slowed = Playing {
        time: 1.0,
        length: 2.0,
        authored_speed: None,
    };
    assert_eq!(pace_to_end(slowed, 0.5, 1.0), Some(0.5));
    assert_eq!(pace_to_end(half, 1.0, 0.0), None);
}

#[test]
fn only_a_hard_landing_blends_to_two_feet() {
    let mut soft = LandingAir::begin(-3.0);
    let mut hard = LandingAir::begin(-7.0);
    for _ in 0..60 {
        soft.update(0.3);
        hard.update(0.3);
    }
    assert_eq!(soft.impact, 0.0);
    assert!(hard.impact >= TWO_FOOT_IMPACT);
    assert_eq!(hard.close, 0.0);
    hard.update(0.1);
    assert_eq!(hard.close, LAND_POSE_STEP);
}

#[test]
fn recovery_twist_wraps_and_the_first_of_equals_wins() {
    let points = [("a", [1.0, 3.0]), ("b", [1.0, 0.0]), ("c", [1.0, 0.0])];
    let nearest = |at| nearest_recovery(points.into_iter(), at);
    assert_eq!(nearest([1.0, -3.0]), Some("a"));
    assert_eq!(nearest([1.0, 0.1]), Some("b"));
    assert_eq!(nearest_recovery(std::iter::empty(), [0.0; 2]), None);
}

#[test]
fn a_landing_keeps_its_own_speed_when_the_body_stops() {
    let authored = Some(Playing { time: 0.05, length: 1.0, authored_speed: Some(3.0) });
    let still = Input { body_speed: 0.0, ..input() };
    let settle = |landing: bool| {
        let mut run = Locomotion::default();
        run.initialize(super::locomotion::Flags { landing, ..Default::default() }, 0);
        run.begin(0.0, 0.0, false);
        for _ in 0..10 {
            run.step(&still, authored);
        }
        run.pace()
    };
    assert_eq!(settle(true), 1.0);
    assert!((settle(false) - 0.3).abs() < 1.0e-6);
}
