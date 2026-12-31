//! The running challenge row's "manuals are connectors" flag, for the kinds whose graph does not set it (own the spot,
//! films, photos, follow the leader, activities, 1-Up, Hall of Meat). Contests and races decide on their own in
//! `contest_host::score_gate`. docs/hails-additions/42-challenges.md "Manuals as connectors".
use crate::challenges::Volume;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

/// `SetManualAndWalkAsConnector` and its volume list, flattened into every challenge row. No value = unchanged (on).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct ConnectorRow {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manuals_connect: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub connector_volumes: Vec<Volume>,
    /// Field 2E5DDC8A3CBEFE6E, what the challenge does to peds and cars: docs/hails-additions/26g-living-world-ped-interactions.md#plugin-prop-check
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub living_world_operations: Vec<LivingWorldOperation>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct LivingWorldOperation {
    pub operation: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<Volume>,
}

impl ConnectorRow {
    /// The volumes that stay closed to peds while the challenge runs (82561450, operation 2).
    fn closed_to_peds(&self) -> Vec<skate_core::triggers::OrientedBox> {
        self.living_world_operations.iter().filter(|o| o.operation == 2).filter_map(|o| Some(o.volume.as_ref()?.volume.shape.oriented_box())).collect()
    }
}

/// The row's operations at the challenge's start, in order (82561398): 0 clears every ambient ped and car, 1 and 2 those
/// in the entry's volume; an entry without its volume is skipped. Returns how many went.
fn clear_living_world(row: &ConnectorRow, population: &mut crate::living_world::PopulationState, ped: &crate::living_world::ped_body::PedProxy) -> usize {
    row.living_world_operations.iter().map(|o| match (o.operation, &o.volume) {
        (0, _) => population.clear_ambient(None, ped),
        (1 | 2, Some(v)) => population.clear_ambient(Some(&v.volume.shape.oriented_box()), ped),
        _ => 0,
    }).sum()
}

/// The row's value, or on while the skater is inside a connector volume (8256C840, 8256CB60).
pub(crate) fn connects(row: &ConnectorRow, in_volume: bool) -> bool {
    row.manuals_connect.unwrap_or(true) || in_volume
}

/// The running challenge and its row; the default (nothing running) is free skate: on.
#[derive(Resource, Default)]
pub(crate) struct ManualConnector {
    running: Option<String>,
    row: ConnectorRow,
}

impl ManualConnector {
    /// Takes the running challenge's row once at its start; None puts the flag back on (8256CAB0). True at a start.
    fn follow(&mut self, running: Option<(&str, &ConnectorRow)>) -> bool {
        if self.running.as_deref() == running.map(|(id, _)| id) {
            return false;
        }
        self.running = running.map(|(id, _)| id.to_owned());
        self.row = running.map(|(_, row)| row.clone()).unwrap_or_default();
        if let Some(id) = &self.running {
            info!("SKATE_CHALLENGE {id} manuals connect={:?} volumes={}", self.row.manuals_connect, self.row.connector_volumes.len());
        }
        self.running.is_some()
    }

    pub(crate) fn connects_at(&self, point: [f32; 3]) -> bool {
        connects(&self.row, self.row.connector_volumes.iter().any(|v| v.volume.shape.oriented_box().contains_point(point)))
    }
}

/// Follows the hosts' run state, so every end (complete, fail, abort, map change, opt-in off) clears the flag.
pub(crate) fn sync(
    mut connector: ResMut<ManualConnector>,
    challenges: Option<Res<crate::challenges::Challenges>>,
    ftl: Option<Res<crate::ftl_host::FollowTheLeader>>,
    living: Option<Res<crate::living_world::LivingWorldSettings>>,
    mut closed: Option<ResMut<crate::living_world::ped_plugins::PedClosedVolumes>>,
    population: Option<ResMut<crate::living_world::PopulationState>>,
) {
    let ped = living.as_deref().and_then(|l| l.ped_body.proxy).unwrap_or_default();
    // A client mirrors the host's records and decides nothing.
    let decides = living.as_deref().is_none_or(|l| l.net_role != crate::living_world::NetRole::Client);
    let mut running = challenges.as_deref().and_then(|c| c.run.as_ref()).map(|r| (r.challenge.id.as_str(), &r.challenge.connector));
    if let (None, Some(f)) = (running, ftl.as_deref()) {
        let shared = f.run.as_ref().map(|r| &r.data)
            .or(f.hom.as_ref().map(|h| &h.data))
            .or(f.activity.as_ref().map(|a| &a.data));
        running = shared.map(|d| (d.id.as_str(), &d.connector))
            .or(f.one_up.as_ref().map(|o| (o.data.id.as_str(), &o.data.connector)));
    }
    if connector.follow(running) && decides && !connector.row.living_world_operations.is_empty() {
        if let Some(mut population) = population {
            let cleared = clear_living_world(&connector.row, &mut population, &ped);
            info!("SKATE_CHALLENGE start cleared {cleared} peds and cars");
        }
    }
    if let Some(closed) = closed.as_mut() {
        let now = connector.row.closed_to_peds();
        if closed.challenge != now {
            closed.challenge = now;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(on: Option<bool>, volumes: usize) -> ConnectorRow {
        let volume = serde_json::json!({"name": "v", "id": "1", "volume": {"id": "1", "name": "v",
            "shape": {"kind": "box", "center": [10., 0., 0.], "half_extents": [2., 2., 2.]}}});
        let mut v = serde_json::json!({"connector_volumes": vec![volume; volumes]});
        if let Some(on) = on {
            v["manuals_connect"] = on.into();
        }
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn manual_connector_takes_the_row_value_or_the_volume() {
        assert!(connects(&ConnectorRow::default(), false), "no field: unchanged");
        assert!(connects(&row(Some(true), 0), false));
        assert!(!connects(&row(Some(false), 0), false));
        assert!(connects(&row(Some(false), 1), true));
    }

    #[test]
    fn manual_connector_follows_the_run_and_clears_at_its_end() {
        let (off, spot) = (row(Some(false), 0), row(Some(false), 1));
        let (inside, outside) = ([10., 1., 0.], [0., 0., 0.]);
        let mut c = ManualConnector::default();
        assert!(c.connects_at(outside), "free skate");
        c.follow(Some(("photo", &off)));
        assert!(!c.connects_at(inside));
        c.follow(Some(("spot", &spot)));
        assert!(c.connects_at(inside) && !c.connects_at(outside));
        c.follow(None);
        assert!(c.connects_at(outside));
    }

    #[test]
    fn manual_connector_rows_without_the_fields_still_read() {
        assert_eq!(serde_json::from_str::<ConnectorRow>("{}").unwrap(), ConnectorRow::default());
        let mut closing = row(None, 1);
        let volume = closing.connector_volumes[0].clone();
        closing.living_world_operations = [(0, None), (1, Some(volume.clone())), (2, Some(volume))].map(|(operation, volume)| LivingWorldOperation { operation, volume }).into();
        assert_eq!(closing.closed_to_peds().len(), 1, "only operation 2 keeps its volume closed");
    }

    #[test]
    fn challenge_operations_clear_everywhere_or_in_their_volume() {
        use skate_core::living_world::{Decision, Kind, LivingWorldId, SpawnChoice, SpawnRecord};
        let volume = row(None, 1).connector_volumes[0].clone();
        let cleared = |operation: u32, volume: Option<Volume>| {
            let mut population = crate::living_world::PopulationState::default();
            for (serial, kind, x) in [(1, Kind::Pedestrian, 10.0), (2, Kind::Pedestrian, 30.0), (1, Kind::Vehicle, 10.0), (2, Kind::Vehicle, 30.0), (1, Kind::Skater, 10.0)] {
                let choice = SpawnChoice::Census { record: String::new(), category: String::new() };
                population.world.apply(&Decision::Spawn(SpawnRecord { id: LivingWorldId { kind, serial }, tick: 0, position: [x, 0.0, 0.0], heading: 0.0, seed: 0, initial: false, choice }));
            }
            let row = ConnectorRow { living_world_operations: vec![LivingWorldOperation { operation, volume }], ..Default::default() };
            let count = clear_living_world(&row, &mut population, &Default::default());
            assert_eq!(population.world.count(Kind::Skater), 1, "NPC skaters stay");
            assert_eq!(population.world.count(Kind::Pedestrian) + population.world.count(Kind::Vehicle), 4 - count);
            count
        };
        assert_eq!(cleared(0, None), 4);
        assert_eq!(cleared(1, Some(volume.clone())), 2);
        assert_eq!(cleared(2, Some(volume.clone())), 2);
        assert_eq!(cleared(1, None), 0, "a missing volume is skipped");
        assert_eq!(cleared(3, Some(volume)), 0);
    }

    #[test]
    fn a_start_is_reported_once() {
        let off = row(Some(false), 0);
        let mut c = ManualConnector::default();
        assert!(!c.follow(None));
        assert!(c.follow(Some(("a", &off))) && !c.follow(Some(("a", &off))));
        assert!(c.follow(Some(("b", &off))), "straight from one challenge into the next");
        assert!(!c.follow(None));
    }
}
