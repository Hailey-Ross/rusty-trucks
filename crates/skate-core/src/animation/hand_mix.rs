//! Hand poses from the body's pose commands (research b1179, doc 53): every clip keys a pose of each hand's pose bank
//! over its time, and the body's blends mix those poses with the body's own weights.

use super::playback_tree::PoseCommand;

/// Pose frames of a hand bank and their weights.
pub type Mix = Vec<(usize, f32)>;

/// The two hands' pose mixes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HandMix {
    pub left: Mix,
    pub right: Mix,
}

/// A clip's hand poses at a source time (`None`: the clip keys no channel, retail pose 0).
pub trait HandSource {
    fn hands(&self, clip: &str, time: f32) -> Option<HandMix>;
}

fn combine(parts: &[(&Mix, f32)]) -> Mix {
    let mut out: Mix = Vec::new();
    for (mix, weight) in parts {
        for &(pose, w) in mix.iter() {
            let w = w * weight;
            if w == 0.0 {
                continue;
            }
            match out.iter_mut().find(|(p, _)| *p == pose) {
                Some(slot) => slot.1 += w,
                None => out.push((pose, w)),
            }
        }
    }
    out
}

fn pose_zero() -> HandMix {
    HandMix { left: vec![(0, 1.0)], right: vec![(0, 1.0)] }
}

/// Run the command list the body pose ran, over hand mixes instead of bone poses. Mirror swaps the hands; Add keeps
/// its motion side; blends use the body's weights. `None` when the list does not leave exactly one result.
pub fn evaluate(commands: &[PoseCommand], source: &impl HandSource) -> Option<HandMix> {
    let mut stack: Vec<HandMix> = Vec::new();
    for command in commands {
        match command {
            PoseCommand::Clip { name, time, .. } => stack.push(source.hands(name, *time).unwrap_or_else(pose_zero)),
            PoseCommand::Pose { name } => stack.push(source.hands(name, 0.0).unwrap_or_else(pose_zero)),
            PoseCommand::Blend { weight } | PoseCommand::ChannelBlend { weight, .. } => {
                let second = stack.pop()?;
                let first = stack.last_mut()?;
                *first = HandMix {
                    left: combine(&[(&first.left, 1.0 - weight), (&second.left, *weight)]),
                    right: combine(&[(&first.right, 1.0 - weight), (&second.right, *weight)]),
                };
            }
            PoseCommand::WeightedBlend { weights } => {
                let start = stack.len().checked_sub(weights.len())?;
                let parts = &stack[start..];
                let left = combine(&parts.iter().zip(weights).map(|(m, w)| (&m.left, *w)).collect::<Vec<_>>());
                let right = combine(&parts.iter().zip(weights).map(|(m, w)| (&m.right, *w)).collect::<Vec<_>>());
                stack.truncate(start);
                stack.push(HandMix { left, right });
            }
            PoseCommand::Add { motion_is_a } => {
                let second = stack.pop()?;
                let first = stack.last_mut()?;
                if !motion_is_a {
                    *first = second;
                }
            }
            PoseCommand::Mirror { .. } => {
                let top = stack.last_mut()?;
                std::mem::swap(&mut top.left, &mut top.right);
            }
        }
    }
    (stack.len() == 1).then(|| stack.pop().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Source;
    impl HandSource for Source {
        fn hands(&self, clip: &str, _time: f32) -> Option<HandMix> {
            match clip {
                "GRAB" => Some(HandMix { left: vec![(8, 1.0)], right: vec![(45, 1.0)] }),
                "WALK" => Some(HandMix { left: vec![(3, 0.5), (4, 0.5)], right: vec![(45, 1.0)] }),
                _ => None,
            }
        }
    }

    fn clip(name: &str) -> PoseCommand {
        PoseCommand::Clip { name: name.into(), previous_time: 0.0, time: 0.0, loops: 0 }
    }

    #[test]
    fn a_blend_mixes_both_hands_with_the_body_weight() {
        let mix = evaluate(&[clip("GRAB"), clip("WALK"), PoseCommand::Blend { weight: 0.25 }], &Source).unwrap();
        assert_eq!(mix.left, vec![(8, 0.75), (3, 0.125), (4, 0.125)]);
        assert_eq!(mix.right, vec![(45, 1.0)]);
    }

    #[test]
    fn mirror_swaps_hands_and_a_clip_without_channels_is_pose_zero() {
        let mix = evaluate(&[clip("GRAB"), PoseCommand::Mirror { trajectory_mode: 0 }], &Source).unwrap();
        assert_eq!((mix.left, mix.right), (vec![(45, 1.0)], vec![(8, 1.0)]));
        assert_eq!(evaluate(&[clip("NONE")], &Source).unwrap(), pose_zero());
    }

    #[test]
    fn weighted_blends_add_and_bad_lists() {
        let mix = evaluate(&[clip("GRAB"), clip("NONE"), PoseCommand::WeightedBlend { weights: vec![0.5, 0.5] }], &Source).unwrap();
        assert_eq!(mix.left, vec![(8, 0.5), (0, 0.5)]);
        let added = evaluate(&[clip("WALK"), clip("GRAB"), PoseCommand::Add { motion_is_a: true }], &Source).unwrap();
        assert_eq!(added.right, vec![(45, 1.0)]);
        assert_eq!(added.left, vec![(3, 0.5), (4, 0.5)]);
        assert!(evaluate(&[clip("GRAB"), clip("WALK")], &Source).is_none());
        assert!(evaluate(&[PoseCommand::Blend { weight: 0.5 }], &Source).is_none());
    }
}
