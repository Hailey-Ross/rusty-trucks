//! RB in the Object Dropper: the object in hand moves in steps along its own axes.
//! docs/hails-additions/31-retail-menus.md#moving-on-locked-axes
use super::{dot, sub};
use skate_core::fe_input::{Edges, FeInput, RepeatRule};

type V3 = [f32; 3];

/// Retail values (8288C310, 828883D8); a mod may change them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct StepRules {
    /// Meters per step (0x821814A0), and once the stick stayed down for `far_after` steps (0x822F911C).
    pub step: f32,
    pub far: f32,
    pub far_after: u32,
    /// Share of a step per update (0x820641A8).
    pub speed: f32,
}

impl Default for StepRules {
    fn default() -> Self {
        Self { step: 0.75, far: 2.25, far_after: 3, speed: 0.1 }
    }
}

/// The left stick's and the D-pad's repeating presses.
#[derive(Debug, Default)]
pub(crate) struct Repeats(FeInput);

impl Repeats {
    /// New presses and repeats: right, up on the stick, up on the D-pad, each with its sign.
    pub(crate) fn update(&mut self, raw: &crate::input::RawInput, seconds: f32) -> V3 {
        let mut values = [0.0; 24];
        let [x, y] = raw.left;
        let pad = |bit: u16| f32::from(raw.buttons & bit != 0);
        values[..6].copy_from_slice(&[x, -x, y, -y, pad(1), pad(2)]);
        let Edges { repeat, .. } = self.0.update(&values, seconds, &RepeatRule::RETAIL);
        [0, 2, 4].map(|i| f32::from(repeat[i]) - f32::from(repeat[i + 1]))
    }
}

#[derive(Debug, Default)]
pub(crate) struct Steps {
    /// The object's axes nearest to the camera's forward and left, while RB is held.
    axes: Option<[V3; 2]>,
    count: u32,
    /// The step on its way.
    along: V3,
    left: f32,
    speed: f32,
}

/// 82887FA8.
fn nearest(frame: &[V3; 3], way: V3) -> V3 {
    let axis = frame.iter().max_by(|a, b| dot(**a, way).abs().total_cmp(&dot(**b, way).abs())).unwrap_or(&frame[0]);
    let sign = if dot(*axis, way) < 0.0 { -1.0 } else { 1.0 };
    axis.map(|v| v * sign)
}

fn sum(a: V3, b: V3, scale: f32) -> V3 {
    std::array::from_fn(|i| a[i] + b[i] * scale)
}

/// The weaker stick axis does not count.
fn stronger([x, y]: [f32; 2]) -> [f32; 2] {
    if x.abs() > y.abs() { [x, 0.0] } else { [0.0, y] }
}

impl Steps {
    pub(crate) fn on(&self) -> bool {
        self.axes.is_some()
    }

    /// 828882A8.
    pub(crate) fn start(&mut self, frame: &[V3; 3], yaw: f32) {
        let forward = nearest(frame, [yaw.sin(), 0.0, yaw.cos()]);
        let left = [yaw.cos(), 0.0, -yaw.sin()];
        let left = sum(left, forward, -dot(left, forward));
        *self = Self { axes: Some([forward, nearest(frame, left)]), ..Self::default() };
    }

    /// The rest of the step on its way, at once.
    pub(crate) fn finish(&mut self) -> V3 {
        let rest = self.along.map(|v| v * self.left);
        self.left = 0.0;
        rest
    }

    pub(crate) fn stop(&mut self) -> V3 {
        let rest = self.finish();
        *self = Self::default();
        rest
    }

    fn way(&self, [x, y]: [f32; 2]) -> V3 {
        let [forward, left] = self.axes.unwrap_or_default();
        sum(forward.map(|v| v * y), left, -x)
    }

    /// LT held: the stick moves the object freely, on the stronger axis only.
    pub(crate) fn slide(&mut self, stick: [f32; 2], speed: f32) -> V3 {
        self.count = 0;
        let rest = self.finish();
        sum(rest, self.way(stronger(stick)), speed)
    }

    /// One update: `presses` from [`Repeats`], `idle` = stick and D-pad are let go.
    pub(crate) fn step(&mut self, presses: V3, idle: bool, rules: &StepRules, frames: f32) -> V3 {
        let length = if self.count >= rules.far_after { rules.far } else { rules.step };
        if idle {
            self.count = 0;
        }
        let mut moved = [0.0; 3];
        if presses != [0.0; 3] {
            self.count += 1;
            let mut way = self.way(stronger([presses[0], presses[1]]));
            way[1] += presses[2];
            let size = dot(way, way).sqrt();
            if size > 0.0 {
                let (along, length) = (way.map(|v| v / size), size * length);
                if self.left > 0.0 && dot(sub(along, self.along), sub(along, self.along)) > 1e-6 {
                    moved = self.finish();
                }
                self.along = along;
                self.left += length;
                self.speed = length * rules.speed;
            }
        }
        let now = self.left.min(self.speed * frames);
        self.left -= now;
        sum(moved, self.along, now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: V3, b: V3) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4)
    }

    #[test]
    fn steps_follow_the_objects_own_axes() {
        let rules = StepRules::default();
        let (s, c) = 0.3_f32.sin_cos();
        let frame = [[c, 0.0, -s], [0.0, 1.0, 0.0], [s, 0.0, c]];
        let mut steps = Steps::default();
        steps.start(&frame, 0.0);
        let run = |steps: &mut Steps, presses: V3, updates: usize| (0..updates)
            .fold([0.0; 3], |at, i| sum(at, steps.step(if i == 0 { presses } else { [0.0; 3] }, false, &rules, 1.0), 1.0));
        assert!(close(run(&mut steps, [0.0, 1.0, 0.0], 5), [s * 0.375, 0.0, c * 0.375]), "half way after 5 updates");
        assert!(close(run(&mut steps, [0.0; 3], 10), [s * 0.375, 0.0, c * 0.375]));
        assert!(close(run(&mut steps, [1.0, 0.0, 0.0], 12), [-c * 0.75, 0.0, s * 0.75]), "right");
        assert!(close(run(&mut steps, [0.0, 0.0, -1.0], 12), [0.0, -0.75, 0.0]));
        assert!(close(run(&mut steps, [0.0, 1.0, 0.0], 12), [s * 2.25, 0.0, c * 2.25]), "the fourth step in a row is longer");
        steps.step([0.0; 3], true, &rules, 1.0);
        assert!(close(run(&mut steps, [0.0, 1.0, 0.0], 12), [s * 0.75, 0.0, c * 0.75]));
        steps.step([0.0, 1.0, 0.0], false, &rules, 1.0);
        assert!(close(steps.stop(), [s * 0.675, 0.0, c * 0.675]) && !steps.on());
    }

    #[test]
    fn a_held_stick_repeats() {
        let mut repeats = Repeats::default();
        let raw = crate::input::RawInput { left: [0.0, 1.0], ..Default::default() };
        let mut up = 0.0;
        for _ in 0..40 {
            up += repeats.update(&raw, 1.0 / 30.0)[1];
        }
        assert_eq!(up, 3.0, "at once, after 24 ticks, 12 later");
    }
}
