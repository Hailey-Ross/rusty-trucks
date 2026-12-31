//! The timed success / failure screen looks (827A96F8's object; docs/hails-additions/55-bloom.md "Success and failure").
use bevy::prelude::*;
use skate_core::point_graph::PointGraph;
use skate_data::collections::Collections;

const CLASS: &str = "Hash_F332E7155560FC55";
const RECORD: &str = "default";
/// The amount curves of 827AAC58 (objective, challenge) and 827AADF8 (failed).
const CURVES: [&str; 3] = ["Hash_4F36D46878B3A902", "Hash_3470740ACC176507", "Hash_978A5A9DCE1CE26E"];

/// Nothing in retail was found posting the last two (doc 55); mods can (`sdk.world.play_look`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Look {
    ObjectiveComplete = 0,
    ChallengeSuccess = 1,
    ChallengeFailed = 2,
}

#[derive(Clone, Debug)]
struct Timed {
    graph: PointGraph<16>,
    duration: f32,
    elapsed: Option<f32>,
    amount: Option<f32>,
}

/// The three timers. `success` / `failure` are this frame's amounts, None while no timer runs.
#[derive(Resource, Clone, Debug, Default)]
pub(crate) struct ScreenLooks([Option<Timed>; 3]);

impl ScreenLooks {
    /// cMsgObjectiveComplete / cMsgChallengeSuccess / cMsgChallengeFailed (827A9C70 / 80 / 90): the timer restarts at 0.
    pub fn start(&mut self, look: Look) {
        if let Some(t) = self.0[look as usize].as_mut() {
            t.elapsed = Some(0.0);
        }
    }

    pub fn success(&self) -> Option<f32> {
        let [a, b] = [0, 1].map(|i| self.0[i].as_ref().and_then(|t| t.amount));
        a.into_iter().chain(b).reduce(f32::max)
    }

    pub fn failure(&self) -> Option<f32> {
        self.0[2].as_ref().and_then(|t| t.amount)
    }

    /// The amount is read before the timer moves; past the curve's range the timer stops.
    fn step(&mut self, dt: f32) {
        for t in self.0.iter_mut().flatten() {
            t.amount = t.elapsed.map(|e| t.graph.evaluate(e));
            t.elapsed = t.elapsed.map(|e| e + dt).filter(|e| *e <= t.duration);
        }
    }
}

/// One retail post of a look's message, from a challenge host.
pub(crate) fn post(looks: Option<&mut ScreenLooks>, look: Look) {
    if let Some(l) = looks {
        l.start(look);
    }
}

fn timed(c: &Collections, field: &str) -> Result<Timed, String> {
    let w = c.words::<36>(CLASS, RECORD, field)?.map(f32::from_bits);
    if !w.iter().all(|v| v.is_finite()) {
        return Err(format!("Non-finite {CLASS}/{RECORD}/{field}"));
    }
    let graph = PointGraph { x: w[4..20].try_into().unwrap(), y: w[20..36].try_into().unwrap() };
    Ok(Timed { graph, duration: w[2], elapsed: None, amount: None })
}

pub(crate) fn load(config: Option<Res<crate::config::Config>>, mut looks: ResMut<ScreenLooks>) {
    let Some(config) = config else { return };
    match Collections::load(&config.asset_root) {
        Ok(c) => looks.0 = CURVES.map(|f| timed(&c, f).map_err(|e| warn!("SCREEN_LOOKS {f}: {e}")).ok()),
        Err(e) => warn!("SCREEN_LOOKS: stock collections: {e}"),
    }
}

pub(crate) fn step(time: Res<Time>, mut looks: ResMut<ScreenLooks>) {
    looks.step(time.delta_secs());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn looks() -> ScreenLooks {
        let ramp = |d: f32| {
            let x: [f32; 16] = std::array::from_fn(|i| d * i as f32 / 15.0);
            Some(Timed { graph: PointGraph { x, y: x }, duration: d, elapsed: None, amount: None })
        };
        ScreenLooks([ramp(1.0), ramp(3.0), ramp(3.0)])
    }

    #[test]
    fn a_look_runs_for_its_curve_and_success_takes_the_larger_amount() {
        let mut l = looks();
        l.step(0.25);
        assert_eq!((l.success(), l.failure()), (None, None));
        l.start(Look::ObjectiveComplete);
        l.step(0.5);
        assert_eq!(l.success(), Some(0.0), "the first frame reads time 0");
        l.start(Look::ChallengeSuccess);
        l.step(0.5);
        assert!((l.success().unwrap() - 0.5).abs() < 1e-5);
        assert_eq!(l.failure(), None);
        l.step(0.5);
        l.step(0.5);
        assert!((l.success().unwrap() - 1.0).abs() < 1e-5, "the objective timer ended, the challenge timer goes on");
        for _ in 0..8 {
            l.step(0.5);
        }
        assert_eq!(l.success(), None);
    }

    #[test]
    fn a_post_without_the_resource_is_ignored_and_a_second_post_restarts() {
        post(None, Look::ObjectiveComplete);
        let mut l = looks();
        post(Some(&mut l), Look::ObjectiveComplete);
        l.step(0.5);
        l.step(0.1);
        assert!((l.success().unwrap() - 0.5).abs() < 1e-5);
        post(Some(&mut l), Look::ObjectiveComplete);
        l.step(0.1);
        assert_eq!(l.success(), Some(0.0));
    }

    #[test]
    fn a_failure_is_its_own_timer() {
        let mut l = looks();
        l.start(Look::ChallengeFailed);
        l.step(0.1);
        assert_eq!((l.success(), l.failure()), (None, Some(0.0)));
    }
}
