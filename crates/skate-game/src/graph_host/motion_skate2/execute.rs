//! Runs Skate 2's MotionGraph nodes on the MotionHost.
use super::{
    locomotion::{pace_to_end, Input, Playing, Start},
    LandingAir, Operation, TWO_FOOT_LANDING_SPEED,
};
use crate::graph_host::motion::{MotionAnimation, MotionHost};
use skate_core::{
    animation::{
        output::attributes::{AttributeName, MotionGraphAttribute},
        playback::{PlaybackRequest, PlaybackService, TransitionSettings},
        playback_parameters::{AttributeSink, ParameterInputs, SettableAttribute},
        playback_tree::PlaybackTree,
        skeleton_input::name::encode,
    },
    graph::controller::Frame,
};

const GRAVITY: f32 = 9.81;
/// `kTwoFootLandingImpactThreshold`.
pub(super) const TWO_FOOT_IMPACT: f32 = f32::from_bits(0x3f66_6666);
const DESCENT_PACE: [f32; 2] = [0.2, 1.0];
/// Blend into and out of a jump during the run, the graph's own blend into `RunSequence`.
const JUMP_BLEND_SECONDS: f32 = 0.1;
/// The recovery clips Skate 2 chooses from by the body's lean and twist.
const RECOVERY_CLIPS: [&str; 9] = [
    "W_RECOVERY_ONBACKFACE_N_0_N",
    "W_RECOVERY_ONBACKLGUT_N_0_N",
    "W_RECOVERY_ONBACKLSPRAWL_N_0_N",
    "W_RECOVERY_ONBACKRFACE_N_0_N",
    "W_RECOVERY_ONBACKRSPRAWL_N_0_N",
    "W_RECOVERY_ONBACKSPRAWL_N_0_N",
    "W_RECOVERY_ONFRONT_N_0_N",
    "W_RECOVERY_ONLEFT_N_0_N",
    "W_RECOVERY_ONRIGHT_N_0_N",
];
const START_SEQUENCE: &[u8] = b"StartSequenceID";
const START_SELECTED: &[u8] = b"StartSelected";
const NORMALIZED_SPEED: &[u8] = b"NormalizedSpeed";
const AUTHORED_SPEED: &[u8] = b"ZSpeed";

#[derive(Clone, Copy)]
struct Body {
    speed: f32,
    vertical_velocity: f32,
    in_air: bool,
    time_to_land: f32,
    height_gain: f32,
}

impl MotionHost {
    pub(in crate::graph_host) fn execute_skate2(
        &mut self,
        operation: Operation,
        frame: &Frame,
        phase: u8,
    ) -> Result<(), String> {
        let (begin, update, end) = (phase == 0, phase == 1, phase == 2);
        match operation {
            Operation::Dismount if !update => self.skate2.locomotion.flags.dismounting = begin,
            Operation::ObAir if !update => self.skate2.locomotion.flags.landing = begin,
            Operation::RunoutFront if !update => self.skate2.locomotion.flags.runout_front = begin,
            Operation::Locomotion if begin => self.begin_locomotion()?,
            Operation::Locomotion if update => self.update_locomotion(frame.dt)?,
            Operation::Locomotion => {
                self.skate2.locomotion.end();
                forget(&mut self.animation, START_SEQUENCE);
                forget(&mut self.animation, START_SELECTED);
            }
            Operation::LandingOffBoardAir if !end => {
                let body = self.skate2_body()?;
                let air = &mut self.skate2.landing_air;
                if begin {
                    *air = LandingAir::begin(
                        body.vertical_velocity - GRAVITY * body.time_to_land.max(0.0),
                    );
                } else {
                    air.update(body.time_to_land);
                    let air = *air;
                    publish(&mut self.animation, b"Impact", air.impact, true);
                    publish(&mut self.animation, b"CloseToLand", air.close, true);
                }
            }
            Operation::StandingJumpDescent if begin => self.skate2.descent_pace = 1.0,
            Operation::StandingJumpDescent if update => {
                let playing = Playing {
                    time: self.animation.current_time()?,
                    length: self.animation.current_length()?,
                    authored_speed: None,
                };
                let seconds = self.skate2_body()?.time_to_land;
                if let Some(pace) = pace_to_end(playing, self.skate2.descent_pace, seconds) {
                    let pace = pace.clamp(DESCENT_PACE[0], DESCENT_PACE[1]);
                    self.skate2.descent_pace = pace;
                    self.animation.set_current_speed(pace);
                }
            }
            Operation::StandingJumpLandingCog if begin => {
                let gain = self.skate2_body()?.height_gain;
                let height = self
                    .skate2
                    .landing_height
                    .as_ref()
                    .map_err(Clone::clone)?
                    .at(gain);
                publish(&mut self.animation, b"DistToCogOnLanding", height, false);
            }
            Operation::SteppingBoardNoBoard if begin => {
                let key: &[u8] = if self.holds_board()? { b"Board" } else { b"NoBoard" };
                self.animation
                    .set_construction_value(encode(START_SELECTED), encode(key));
            }
            Operation::SteppingBoardNoBoard if end => {
                forget(&mut self.animation, START_SELECTED);
            }
            Operation::PlayWipeoutRecoverAnim { seconds } if begin => self.play_recovery(seconds)?,
            _ => {}
        }
        Ok(())
    }

    fn holds_board(&self) -> Result<bool, String> {
        Ok(self
            .toggle_board_physical
            .ok_or("Skate 2 off-board clips require the physical board state")?
            .holding_board)
    }

    fn skate2_body(&self) -> Result<Body, String> {
        let physical = self
            .gameplay_conditions
            .ok_or("Skate 2 off-board motion requires physical condition publication")?;
        let velocity = self
            .runout_physical
            .ok_or("Skate 2 off-board motion requires the body velocity")?
            .reckoning_velocity_16;
        Ok(Body {
            speed: velocity[0].hypot(velocity[2]),
            vertical_velocity: velocity[1],
            in_air: physical.in_biped_air,
            time_to_land: physical.offboard_time_to_land,
            height_gain: physical.offboard_air_translation[1],
        })
    }

    fn begin_locomotion(&mut self) -> Result<(), String> {
        let body = self.skate2_body()?;
        let impact = scalar(&self.animation, b"Impact").unwrap_or(0.0);
        self.skate2.locomotion.begin(
            body.speed,
            body.vertical_velocity,
            impact > TWO_FOOT_IMPACT,
        );
        // The graph's own PlayAnimation builds this stage later in the same pass.
        self.select_stage()?;
        self.publish_stage(body);
        Ok(())
    }

    fn update_locomotion(&mut self, dt: f32) -> Result<(), String> {
        let body = self.skate2_body()?;
        let input = Input {
            dt,
            body_speed: body.speed,
            vertical_velocity: body.vertical_velocity,
            in_air: body.in_air,
            time_to_land: body.time_to_land,
            sprint: self.animation.motion_intent("OB_Sprint").is_some(),
            mount: self.animation.motion_intent("OB_Mount").is_some(),
            sprint_steps: self.skate2.settings()?.sprint_steps,
            two_foot_speed: TWO_FOOT_LANDING_SPEED,
        };
        let playing = match (self.animation.current_time(), self.animation.current_length()) {
            (Ok(time), Ok(length)) => Some(Playing {
                time,
                length,
                authored_speed: scalar(&self.animation, AUTHORED_SPEED),
            }),
            _ => None,
        };
        match self.skate2.locomotion.step(&input, playing) {
            Some(start) => self.play_stage(start)?,
            None if !self.skate2.locomotion.queued() => {
                let pace = self.skate2.locomotion.pace();
                self.animation.set_current_speed(pace);
            }
            None => {}
        }
        self.publish_stage(body);
        Ok(())
    }

    fn select_stage(&mut self) -> Result<(), String> {
        let holding = self.holds_board()?;
        let run = &self.skate2.locomotion;
        let stage = run.stage().to_string();
        let selector = encode(run.selector(holding));
        self.animation
            .set_construction_value(encode(START_SEQUENCE), encode(stage.as_bytes()));
        self.animation
            .set_construction_value(encode(START_SELECTED), selector);
        Ok(())
    }

    /// Plays the graph's own tree again, built at the stage now selected.
    fn play_stage(&mut self, start: Start) -> Result<(), String> {
        self.select_stage()?;
        let animation = self
            .animation
            .current_name
            .clone()
            .ok_or("Locomotion requires the graph's run animation")?;
        if let Some(curve) = speed_curve(&self.animation.build_tree(&animation)?) {
            self.skate2.locomotion.set_curve(curve);
        }
        // The posture latch is spent by every play.
        self.animation.set_posture_enabled(true);
        let transition = match start {
            Start::Sequence => TransitionSettings {
                kind: 4,
                seconds: 0.0,
                under: 1,
                matching: 0,
                use_channels_from_weights: false,
            },
            Start::Blend => blend(JUMP_BLEND_SECONDS),
        };
        self.animation.play(PlaybackRequest {
            animation,
            speed: self.skate2.locomotion.pace(),
            start_time: 0.0,
            transition,
        })?;
        Ok(())
    }

    fn publish_stage(&mut self, body: Body) {
        let run = &self.skate2.locomotion;
        let speed = run.blend_speed(body.speed);
        let landing = run.landing_velocity();
        let rise = if run.jumping() { body.height_gain } else { 0.0 };
        let values: [(&[u8], f32); 5] = [
            (NORMALIZED_SPEED, speed),
            (b"YNextStride", rise),
            (b"YPrevStride", 0.0),
            (b"YSpeed", landing),
            (AUTHORED_SPEED, body.speed),
        ];
        for (name, value) in values {
            publish(&mut self.animation, name, value, false);
        }
    }

    fn play_recovery(&mut self, seconds: f32) -> Result<(), String> {
        let physical = self
            .wipeout_physical
            .ok_or("PlayWipeoutRecoverAnim requires the physical wipeout state")?;
        let mirrored = self
            .playback_context
            .is_mirrored
            .ok_or("PlayWipeoutRecoverAnim requires skater mirror state")?;
        let lean = physical.hips_right_angle_496;
        let twist = if mirrored {
            -physical.hips_up_angle_500
        } else {
            physical.hips_up_angle_500
        };
        let points = RECOVERY_CLIPS.iter().filter_map(|&name| {
            let clip = self.animation.metadata().clip(name).ok()?;
            let value = |key: &str| {
                clip.attributes
                    .iter()
                    .rev()
                    .find(|a| a.name.eq_ignore_ascii_case(key))
                    .and_then(|a| a.payload_words.first())
                    .map_or(0.0, |word| f32::from_bits(*word))
            };
            Some((name, [value("Lean"), value("Twist")]))
        });
        let clip = nearest_recovery(points, [lean, twist]);
        self.playback_context.transition_override = None;
        self.animation.play(PlaybackRequest {
            animation: clip.unwrap_or("KeepDefaultAnim").into(),
            speed: 1.0,
            start_time: 0.0,
            transition: blend(seconds),
        })?;
        Ok(())
    }
}

/// The clip nearest in (lean, twist), twist taken around the circle; the first of equals.
pub(super) fn nearest_recovery<'a>(
    points: impl Iterator<Item = (&'a str, [f32; 2])>,
    at: [f32; 2],
) -> Option<&'a str> {
    let mut best: Option<(&str, f32)> = None;
    for (name, [lean, twist]) in points {
        let around = (twist - at[1]).abs() % std::f32::consts::TAU;
        let around = around.min(std::f32::consts::TAU - around);
        let distance = (lean - at[0]).powi(2) + around.powi(2);
        if best.is_none_or(|(_, nearest)| distance < nearest) {
            best = Some((name, distance));
        }
    }
    best.map(|(name, _)| name)
}

fn blend(seconds: f32) -> TransitionSettings {
    TransitionSettings {
        kind: 2,
        seconds,
        under: 0,
        matching: 0,
        use_channels_from_weights: false,
    }
}

fn publish(animation: &mut MotionAnimation, name: &[u8], value: f32, normalized: bool) {
    AttributeSink::set_attribute(
        animation,
        SettableAttribute {
            name: encode(name),
            value,
            normalized,
            sequence_id: -1,
        },
    );
}

fn forget(animation: &mut MotionAnimation, name: &[u8]) {
    let name = encode(name);
    animation.construction_values.retain(|entry| entry.0 != name);
}

fn scalar(animation: &MotionAnimation, name: &[u8]) -> Option<f32> {
    let name = encode(name);
    animation
        .tree_attributes()
        .iter()
        .find(|a| a.name == name)
        .and_then(|a| a.payload.0[0])
        .map(f32::from_bits)
}

/// (blend value, authored m/s) of each clip a stage blends by speed.
fn speed_curve(tree: &PlaybackTree) -> Option<Vec<(f32, f32)>> {
    let blend = match tree {
        PlaybackTree::BindPose { motion, .. } => return speed_curve(motion),
        PlaybackTree::PhaseBlend(blend) if blend.parameter == encode(NORMALIZED_SPEED) => blend,
        _ => return None,
    };
    blend
        .children
        .iter()
        .map(|child| {
            Some((
                authored(child, encode(NORMALIZED_SPEED))?,
                authored(child, encode(AUTHORED_SPEED))?,
            ))
        })
        .collect()
}

fn authored(tree: &PlaybackTree, name: AttributeName) -> Option<f32> {
    let mut value = MotionGraphAttribute { name, value: 0.0 }.to_animation();
    tree.query_attribute(name, 31, &mut value)
        .ok()?
        .then(|| value.payload.0[0].map(f32::from_bits))?
}
