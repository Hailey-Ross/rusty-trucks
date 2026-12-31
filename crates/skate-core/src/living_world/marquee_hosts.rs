//! The pros standing at challenge spots (retail's challenge CharacterManager, 82553DD0 / 82554AA8): which host stands
//! where. Evidence: docs/hails-additions/26g-living-world-ped-interactions.md#standing-pros-the-host-controller-2026-12-30

use super::{CensusRange, Vec3};
use std::collections::BTreeMap;

/// Challenge id and element index: stable, one per host (one pro hosts many challenges).
pub type HostId = (String, u32);

/// Row-vector locator matrix: row 2 = forward, row 3 = position.
pub type Matrix = [[f32; 4]; 4];

#[derive(Clone, Debug, PartialEq)]
pub struct Host {
    /// `livingworld_entities` record.
    pub entity: String,
    pub map: String,
    /// Element `+28`, read only while the host's own challenge runs: 0 leaves, 2 moves to `challenge_spot`, else stays.
    pub flag: u32,
    pub spot: Matrix,
    /// Element `+32`'s locator (`None`: no such locator, so a flag 2 host leaves).
    pub challenge_spot: Option<Matrix>,
}

/// The host box and the player box. Defaults are retail's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HostRules {
    /// Added to the ped census cull distance for models of `far_category` (`0x821963E4`; category 1 = marquee).
    pub far_extra: f32,
    pub far_category: u32,
    /// 82DD7F68: the player's half width (`0x822F8BA0`) and height (`0x8207904C`).
    pub player_half: f32,
    pub player_height: f32,
}

impl Default for HostRules {
    fn default() -> Self {
        Self { far_extra: 10.0, far_category: 1, player_half: 0.29, player_height: 1.74 }
    }
}

impl HostRules {
    /// Half size of the box around a host (82554698), from the `pedestrians` census ranges.
    pub fn reach(&self, range: &CensusRange, model_category: Option<u32>) -> f32 {
        let (a, b) = (range.slow, range.fast);
        let cull = if a.speed_kmh < b.speed_kmh { a.cull.max(b.cull) } else { a.cull };
        cull + if model_category == Some(self.far_category) { self.far_extra } else { 0.0 }
    }

    /// The host's box touches the player's. The same test spawns and releases (82554C68): no hysteresis.
    pub fn near(&self, reach: f32, spot: &Matrix, player: Vec3) -> bool {
        let low = [player[0] - self.player_half, player[1], player[2] - self.player_half];
        let high = [player[0] + self.player_half, player[1] + self.player_height, player[2] + self.player_half];
        (0..3).all(|i| spot[3][i] - reach <= high[i] && spot[3][i] + reach >= low[i])
    }
}

/// Yaw of a locator: its forward row, with forward = (sin, cos) on x / z.
pub fn heading(spot: &Matrix) -> f32 {
    spot[2][0].atan2(spot[2][2])
}

pub fn position(spot: &Matrix) -> Vec3 {
    [spot[3][0], spot[3][1], spot[3][2]]
}

/// Where a host stands now.
#[derive(Clone, Debug, PartialEq)]
pub struct Standing {
    pub entity: String,
    pub spot: Matrix,
}

/// The place of one host while `running` runs (82556A68, 825563A0); `None`: it is away.
fn place<'a>(id: &HostId, host: &'a Host, running: Option<&str>) -> Option<&'a Matrix> {
    if running != Some(id.0.as_str()) {
        return Some(&host.spot);
    }
    match host.flag {
        0 => None,
        2 => host.challenge_spot.as_ref(),
        _ => Some(&host.spot),
    }
}

/// What the hosts are decided from.
pub struct HostView<'a> {
    pub map: &'a str,
    pub players: &'a [Vec3],
    pub running: Option<&'a str>,
    pub available: &'a dyn Fn(&str) -> bool,
    pub reach: &'a dyn Fn(&Host) -> f32,
}

/// The hosts that should stand, in id order. The same person at the same spot for two challenges stands once (ours).
pub fn wanted(hosts: &BTreeMap<HostId, Host>, rules: &HostRules, view: &HostView) -> BTreeMap<HostId, Standing> {
    let mut out: BTreeMap<HostId, Standing> = BTreeMap::new();
    for (id, host) in hosts {
        if !host.map.eq_ignore_ascii_case(view.map) || !(view.available)(&id.0) {
            continue;
        }
        let Some(spot) = place(id, host, view.running) else { continue };
        let reach = (view.reach)(host);
        if !view.players.iter().any(|p| rules.near(reach, spot, *p)) {
            continue;
        }
        let standing = Standing { entity: host.entity.clone(), spot: *spot };
        if !out.values().any(|s| *s == standing) {
            out.insert(id.clone(), standing);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::living_world::CensusCircle;

    fn at(x: f32, z: f32) -> Matrix {
        [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [x, 0.0, z, 1.0]]
    }

    fn host(entity: &str, flag: u32, x: f32) -> Host {
        Host { entity: entity.into(), map: "Town".into(), flag, spot: at(x, 0.0), challenge_spot: None }
    }

    fn ids(hosts: &BTreeMap<HostId, Host>, map: &str, player: Vec3, running: Option<&str>, open: &[&str]) -> Vec<String> {
        let view = HostView { map, players: &[player], running, available: &|id| open.contains(&id), reach: &|_| 20.0 };
        wanted(hosts, &HostRules::default(), &view).into_keys().map(|(c, e)| format!("{c}#{e}")).collect()
    }

    #[test]
    fn hosts_stand_only_for_available_challenges_of_the_map() {
        let hosts = BTreeMap::from([(("a".into(), 0), host("p", 0, 0.0)), (("b".into(), 0), host("q", 0, 5.0)), (("b".into(), 1), host("r", 0, 6.0))]);
        assert_eq!(ids(&hosts, "town", [0.0; 3], None, &["a", "b"]), ["a#0", "b#0", "b#1"]);
        assert_eq!(ids(&hosts, "Town", [0.0; 3], None, &["b"]), ["b#0", "b#1"], "a completed challenge's host goes");
        assert!(ids(&hosts, "Other", [0.0; 3], None, &["a", "b"]).is_empty());
    }

    #[test]
    fn the_flag_decides_while_the_own_challenge_runs() {
        let mut photo = host("q", 2, 5.0);
        photo.challenge_spot = Some(at(9.0, 0.0));
        let hosts = BTreeMap::from([(("a".into(), 0), host("p", 0, 0.0)), (("a".into(), 1), host("s", 1, 1.0)), (("a".into(), 2), photo), (("a".into(), 3), host("t", 2, 2.0)), (("b".into(), 0), host("r", 0, 6.0))]);
        assert_eq!(ids(&hosts, "Town", [0.0; 3], Some("a"), &["a", "b"]), ["a#1", "a#2", "b#0"], "0 leaves, a flag 2 without a second spot too");
        let view = HostView { map: "Town", players: &[[0.0; 3]], running: Some("a"), available: &|_| true, reach: &|_| 20.0 };
        let standing = wanted(&hosts, &HostRules::default(), &view);
        assert_eq!(position(&standing[&("a".to_string(), 2)].spot), [9.0, 0.0, 0.0]);
    }

    #[test]
    fn the_box_test_is_the_same_in_and_out() {
        let r = HostRules::default();
        let circle = |cull, speed_kmh| CensusCircle { cull, speed_kmh, ..Default::default() };
        let range = CensusRange { slow: circle(30.0, 10.0), fast: circle(40.0, 20.0) };
        assert_eq!((r.reach(&range, Some(1)), r.reach(&range, None)), (50.0, 40.0));
        assert_eq!(r.reach(&CensusRange { slow: circle(30.0, 20.0), fast: circle(40.0, 20.0) }, None), 30.0);
        assert!(r.near(20.0, &at(0.0, 0.0), [20.2, 0.0, 20.2]), "a box, not a circle; the player's half width counts");
        assert!(!r.near(20.0, &at(0.0, 0.0), [20.3, 0.0, 0.0]));
        assert!(r.near(20.0, &at(0.0, 0.0), [0.0, -21.7, 0.0]) && !r.near(20.0, &at(0.0, 0.0), [0.0, 20.1, 0.0]));
        assert!(!r.near(20.0, &at(0.0, 0.0), [0.0, -21.8, 0.0]));
    }

    #[test]
    fn the_forward_row_gives_the_heading() {
        let mut m = at(0.0, 0.0);
        assert_eq!(heading(&m), 0.0);
        (m[0], m[2]) = ([0.0, 0.0, -1.0, 0.0], [1.0, 0.0, 0.0, 0.0]);
        assert!((heading(&m) - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
    }

    #[test]
    fn one_person_never_stands_twice_on_one_spot() {
        let hosts = BTreeMap::from([(("a".into(), 0), host("p", 0, 0.0)), (("b".into(), 0), host("p", 0, 0.0)), (("c".into(), 0), host("p", 0, 3.0))]);
        assert_eq!(ids(&hosts, "Town", [0.0; 3], None, &["a", "b", "c"]), ["a#0", "c#0"]);
        assert_eq!(ids(&hosts, "Town", [0.0; 3], None, &["b", "c"]), ["b#0", "c#0"]);
    }
}
