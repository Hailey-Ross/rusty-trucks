//! Challenge Map teleports (`teleport:<fe_locations key>` handler): request, planning and apply (b244d).
//! Retail and ours: docs/hails-additions/31-retail-menus.md#challenge-map-teleports
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use skate_core::challenge_map::{Card, ChoiceKind, ReplayTier};
use skate_core::challenges::Completion;
use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

/// One Challenge Map teleport (serializable: a host can send it to peers; multiplayer-ready, no transport here).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct TeleportRequest {
    /// The fe_locations key (`dist_downtown_aletown`).
    pub destination: String,
    /// The location's map name (`DownTown`).
    pub map: String,
    /// The locator matrix, rows as written by setup.
    pub transform: [[f32; 4]; 4],
    /// Retail IsOnBoard (0 for map teleports) and IsSessionMarkerTeleport (0).
    pub on_board: bool,
    pub session_marker: bool,
}

/// Why a teleport could not start.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Refused {
    UnknownLocation,
    MapNotInstalled,
    MultiplayerMapSwitch,
}

/// Plan a teleport to `key`: the request, and the map to load first when it is not the current one.
pub(crate) fn plan(
    key: &str,
    destinations: &[crate::teleport_menu::Destination],
    maps: &[crate::map_library::Entry],
    current: Option<&std::path::Path>,
    current_layout: Option<&str>,
    worlds: &std::collections::BTreeMap<String, crate::park_layout::WorldLayout>,
    multiplayer: bool,
) -> Result<(TeleportRequest, Option<crate::map_library::Entry>), Refused> {
    let d = destinations.iter().find(|d| d.id == key).ok_or(Refused::UnknownLocation)?;
    let transform = d.matrix.ok_or(Refused::UnknownLocation)?;
    let request = TeleportRequest { destination: d.id.clone(), map: d.map.clone(), transform, on_board: false, session_marker: false };
    // A skate.Park world places its layout on the stream (park_layout.rs): another layout on this map is a reload.
    let layout = crate::park_layout::layout_for(worlds, d.world.as_deref(), &d.map);
    if current.is_some_and(|p| crate::teleport_menu::same_map(p, &d.map)) && layout == current_layout {
        return Ok((request, None));
    }
    let entry = maps.iter().find(|m| m.path.as_deref().is_some_and(|p| crate::teleport_menu::same_map(p, &d.map))).ok_or(Refused::MapNotInstalled)?;
    if multiplayer {
        return Err(Refused::MultiplayerMapSwitch);
    }
    Ok((request, Some(crate::map_library::Entry { world: layout.and(d.world.clone()), ..entry.clone() })))
}

/// A challenge's option confirmed on its map page (`signup:<id>` handler).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MapSignUp {
    pub challenge: String,
    pub kind: ChoiceKind,
    pub replay: Option<ReplayTier>,
    pub teammates: Vec<String>,
}

/// Locations the map screen's teleport handler picked (queued by `retail_menu_stage`, planned by
/// [`start_requested`]) and the teleport waiting for its map (applied by [`finish_travel`]).
#[derive(Resource, Default)]
pub(crate) struct ChallengeMapTravel {
    pub requested: Vec<String>,
    /// The next request loads its map again even when it is the current one (New Park starts the park over).
    pub fresh: bool,
    pub pending: Option<(TeleportRequest, Option<PathBuf>)>,
    /// Challenges picked on the map, and the one that starts when its teleport lands.
    pub sign_ups: Vec<MapSignUp>,
    pub sign_up_after: Option<String>,
    /// The goals the player chose for a completed challenge's next start (830B7C2A and its type, 826498B0).
    pub replay: Option<(String, ReplayTier)>,
    /// The choice the last started challenge took from `replay`.
    pub replaying: Option<(String, ReplayTier)>,
    /// The map opened: its challenge pages are to be filled (`challenges::fill_map_cards`).
    pub cards_wanted: bool,
    pub cards: Arc<BTreeMap<String, Card>>,
}

impl ChallengeMapTravel {
    /// [`stored_result`] for a challenge that starts now; `replaying` keeps the choice for View Objectives.
    pub(crate) fn start_result(&mut self, challenge: &str, saved: Option<Completion>) -> Option<Completion> {
        self.replaying = self.replay.clone().filter(|r| r.0 == challenge);
        stored_result(&mut self.replay, challenge, saved)
    }
}

/// The replay question of a completed challenge (popup record 0x130: 82648C28, 826498B0). B cancels.
pub(crate) const REPLAY_POPUP: &str = "engine:challenge_map.replay";

pub(crate) fn replay_popup() -> skate_core::fe_popup::PopupRequest {
    skate_core::fe_popup::PopupRequest {
        title: "ID_COMMON_WARNING_TITLE".into(),
        description: "ID_OWN_OR_KILL_IT_REPLAY_ATTEMPT".into(),
        options: vec!["ID_TRY_OWNING_IT".into(), "ID_TRY_KILLING_IT".into()],
        cancelable: true,
        callback: REPLAY_POPUP.into(),
        ..Default::default()
    }
}

/// The saved result `challenge` starts from: a replay takes the chosen goals' (828386B8), once, else the record's.
pub(crate) fn stored_result(replay: &mut Option<(String, ReplayTier)>, challenge: &str, saved: Option<Completion>) -> Option<Completion> {
    match replay.take_if(|r| r.0 == challenge) {
        Some((_, ReplayTier::Own)) => None,
        Some((_, ReplayTier::Kill)) => Some(Completion::Owned),
        None => saved,
    }
}

/// AnywherePhoto 37 and AnywhereFilm 39 sign up in place, without a teleport (82649710, b911 §2).
const IN_PLACE_TYPES: [u32; 2] = [37, 39];

/// Own the spot starts even from its Teleport (82649958).
const TELEPORT_STARTS: [u32; 1] = [9];

/// What a Sign Up does for `item`: start in place, or teleport to its sign-up spot first.
pub(crate) fn plan_sign_up(item: &skate_data::challenge_map::ChallengeItem) -> Option<TeleportRequest> {
    if IN_PLACE_TYPES.contains(&item.challenge_type) {
        return None;
    }
    let location = item.location.as_ref()?;
    Some(TeleportRequest { destination: item.id.clone(), map: item.map.clone().unwrap_or_default(), transform: location.matrix,
        on_board: false, session_marker: false })
}

/// Start the challenges signed up from the map: in place, or after the teleport to their sign-up spot (another map
/// loads first). A challenge without a sign-up spot starts in place. A Teleport only goes there (82649600). NOT
/// RETAIL YET: a teleport goes to the linked object's spot (field 55B212BCEE52C04B) when the row has one.
pub(crate) fn start_sign_ups(
    mut travel: ResMut<ChallengeMapTravel>,
    leaves: Option<Res<crate::retail_menus::ChallengeLeaves>>,
    config: Res<crate::config::Config>,
    current: Res<crate::map_transition::CurrentMap>,
    net: Res<crate::multiplayer::Multiplayer>,
    mut transition: ResMut<crate::map_transition::MapTransition>,
    mut signed: MessageWriter<crate::challenges::ChallengeSignUp>,
    mut poster: Option<ResMut<crate::poster_host::PosterScreen>>,
) {
    let Some(MapSignUp { challenge: id, kind, replay, teammates }) = travel.sign_ups.pop() else { return };
    travel.sign_ups.clear();
    // The page's riders (82647830); none picked = the defaults (826471E4).
    if let Some(p) = poster.as_deref_mut() {
        p.selection = crate::poster_host::TeamSelection { challenge: id.clone(), characters: teammates };
    }
    travel.replay = None;
    let replay = replay.map(|tier| (id.clone(), tier));
    let Some(item) = leaves.as_deref().and_then(|l| l.items.iter().find(|i| i.id == id)) else {
        warn!("CHALLENGE_MAP_SIGNUP {id}: not a known challenge");
        return;
    };
    let starts = kind == ChoiceKind::SignUp || TELEPORT_STARTS.contains(&item.challenge_type);
    let Some(request) = plan_sign_up(item) else {
        if !starts {
            warn!("CHALLENGE_MAP_TELEPORT {id} has no spot to go to");
            return;
        }
        info!("CHALLENGE_MAP_SIGNUP {id} in place");
        travel.replay = replay;
        signed.write(crate::challenges::ChallengeSignUp { body: crate::trigger_volumes::PLAYER.into(), challenge: id });
        return;
    };
    let here = current.path.as_deref().is_some_and(|p| crate::teleport_menu::same_map(p, &request.map));
    let map = if here { None } else {
        let maps = crate::map_library::discover(&config.asset_root);
        match maps.iter().find(|m| m.path.as_deref().is_some_and(|p| crate::teleport_menu::same_map(p, &request.map))) {
            Some(_) if net.active() => {
                warn!("CHALLENGE_MAP_SIGNUP {id} refused: {:?}", Refused::MultiplayerMapSwitch);
                return;
            }
            Some(m) => Some(m.clone()),
            None => {
                warn!("CHALLENGE_MAP_SIGNUP {id} refused: {:?} ({})", Refused::MapNotInstalled, request.map);
                return;
            }
        }
    };
    info!("CHALLENGE_MAP_SIGNUP {id} teleport to its sign-up spot on {} starts={starts}", request.map);
    travel.sign_up_after = starts.then_some(id);
    travel.replay = replay;
    travel.start((request, map), current.path.clone(), &mut transition);
}

/// Plan and start the requested teleports (the destinations and installed maps read when one comes).
pub(crate) fn start_requested(
    mut travel: ResMut<ChallengeMapTravel>,
    config: Res<crate::config::Config>,
    current: Res<crate::map_transition::CurrentMap>,
    net: Res<crate::multiplayer::Multiplayer>,
    mut transition: ResMut<crate::map_transition::MapTransition>,
) {
    let Some(key) = travel.requested.pop() else { return };
    travel.requested.clear();
    let fresh = std::mem::take(&mut travel.fresh);
    let destinations = crate::teleport_menu::load_all(&config.asset_root).unwrap_or_default();
    let maps = crate::map_library::discover(&config.asset_root);
    let worlds = crate::park_layout::worlds(&config.asset_root);
    match plan(&key, &destinations, &maps, current.path.as_deref(), current.layout.as_deref(), &worlds, net.active()) {
        Ok((request, mut map)) => {
            if fresh && map.is_none() && !net.active() {
                let world = destinations.iter().find(|d| d.id == key).and_then(|d| d.world.clone());
                map = maps.iter().find(|m| m.path.as_deref().is_some_and(|p| crate::teleport_menu::same_map(p, &request.map)))
                    .map(|m| crate::map_library::Entry { world, ..m.clone() });
            }
            travel.start((request, map), current.path.clone(), &mut transition)
        }
        Err(refused) => warn!("CHALLENGE_MAP_TELEPORT {key} refused: {refused:?}"),
    }
}

impl ChallengeMapTravel {
    /// Start a planned teleport: queue it, and request the map transition when it is on another map.
    pub(crate) fn start(&mut self, planned: (TeleportRequest, Option<crate::map_library::Entry>), current: Option<PathBuf>, transition: &mut crate::map_transition::MapTransition) {
        let (request, map) = planned;
        let path = map.as_ref().map_or(current, |m| m.path.clone());
        info!("CHALLENGE_MAP_TELEPORT {} map={} load={}", request.destination, request.map, map.is_some());
        if let Some(entry) = map {
            transition.request(entry);
        }
        self.pending = Some((request, path));
    }
}

/// Apply the queued teleport once no map transition runs and the right map is current.
pub(crate) fn finish_travel(
    mut travel: ResMut<ChallengeMapTravel>,
    transition: Res<crate::map_transition::MapTransition>,
    current: Res<crate::map_transition::CurrentMap>,
    mut skater: ResMut<crate::physics::SkaterRuntime>,
    mut signed: MessageWriter<crate::challenges::ChallengeSignUp>,
) {
    if transition.busy() {
        return;
    }
    let Some((request, path)) = travel.pending.take() else { return };
    let sign_up = travel.sign_up_after.take();
    // A failed map transaction keeps the previous world: never apply another map's coordinates there.
    if current.path != path {
        warn!("CHALLENGE_MAP_TELEPORT {} dropped: the map did not load", request.destination);
        travel.replay = None;
        return;
    }
    if let Err(e) = skater.travel_ex(request.transform, None, request.on_board) {
        warn!("CHALLENGE_MAP_TELEPORT {} failed: {e}", request.destination);
        travel.replay = None;
        return;
    }
    // The global sign-up flag (830B7C29) the arrival reads: the challenge starts where the teleport landed.
    if let Some(id) = sign_up.filter(|id| *id == request.destination) {
        info!("CHALLENGE_MAP_SIGNUP {id} arrived: sign-up");
        signed.write(crate::challenges::ChallengeSignUp { body: crate::trigger_volumes::PLAYER.into(), challenge: id });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map_library::Entry;
    use crate::teleport_menu::Destination;

    fn destination(id: &str, map: &str) -> Destination {
        let mut m = [[0.0; 4]; 4];
        m[3] = [1.0, 2.0, 3.0, 1.0];
        Destination { id: id.into(), name: id.into(), map: map.into(), world: None, label_key: None, matrix: Some(m), source: None }
    }

    #[test]
    fn a_sign_up_starts_anywhere_types_in_place_and_teleports_the_others_to_their_spot() {
        use skate_data::challenge_map::{ChallengeItem, ItemLocation};
        let mut m = [[0.0; 4]; 4];
        m[3] = [5.0, 6.0, 7.0, 1.0];
        let anywhere = ChallengeItem { id: "film_anyw_01".into(), challenge_type: 39, ..Default::default() };
        assert!(plan_sign_up(&anywhere).is_none(), "an anywhere film starts where the player is");
        let photo = ChallengeItem { id: "photo_univ_05".into(), challenge_type: 38, map: Some("university".into()),
            location: Some(ItemLocation { matrix: m }), ..Default::default() };
        let request = plan_sign_up(&photo).unwrap();
        assert_eq!((request.destination.as_str(), request.map.as_str(), request.transform[3]), ("photo_univ_05", "university", [5.0, 6.0, 7.0, 1.0]));
    }

    #[test]
    fn a_replay_starts_on_the_chosen_goals_once() {
        let saved = Some(Completion::Killed);
        let mut replay = Some(("hom_a".to_owned(), ReplayTier::Kill));
        assert_eq!(stored_result(&mut replay, "hom_b", saved), saved, "another challenge");
        assert_eq!(stored_result(&mut replay, "hom_a", saved), Some(Completion::Owned));
        assert_eq!(stored_result(&mut replay, "hom_a", saved), saved, "only its next start");
        replay = Some(("hom_a".to_owned(), ReplayTier::Own));
        assert_eq!(stored_result(&mut replay, "hom_a", saved), None, "own it: a first attempt's goals");
    }

    #[test]
    fn a_teleport_is_instant_on_its_map_loads_another_and_is_refused_cleanly() {
        let destinations = [destination("dist_downtown_aletown", "DownTown"), destination("dist_university_x", "University")];
        let maps = [
            Entry { label: "DownTown".into(), path: Some(PathBuf::from("maps/DownTown.skate")), world: None },
            Entry { label: "University".into(), path: Some(PathBuf::from("maps/University.skate")), world: None },
        ];
        let here = PathBuf::from("maps/DownTown.skate");
        let (request, load) = plan("dist_downtown_aletown", &destinations, &maps, Some(&here), None, &Default::default(), false).unwrap();
        assert!(load.is_none(), "same map: no load");
        assert_eq!((request.on_board, request.session_marker, request.transform[3]), (false, false, [1.0, 2.0, 3.0, 1.0]), "off the board, the matrix as is");
        let (_, load) = plan("dist_university_x", &destinations, &maps, Some(&here), None, &Default::default(), false).unwrap();
        assert_eq!(load.and_then(|m| m.path), Some(PathBuf::from("maps/University.skate")));
        assert_eq!(plan("dist_university_x", &destinations, &maps, Some(&here), None, &Default::default(), true).unwrap_err(), Refused::MultiplayerMapSwitch);
        assert!(plan("dist_downtown_aletown", &destinations, &maps, Some(&here), None, &Default::default(), true).is_ok(), "same map is fine in multiplayer");
        assert_eq!(plan("nowhere", &destinations, &maps, Some(&here), None, &Default::default(), false).unwrap_err(), Refused::UnknownLocation);
        assert_eq!(plan("dist_university_x", &destinations, &maps[..1], Some(&here), None, &Default::default(), false).unwrap_err(), Refused::MapNotInstalled);
        // A skate.Park world on the current map with another layout reloads the map as that world.
        let mut park = destination("megapark_full", "MegaPark");
        park.world = Some("dist_megapark_full".into());
        let stadium = [Entry { label: "Stadium".into(), path: Some(PathBuf::from("maps/MegaPark.skate")), world: None }];
        let worlds = [("dist_megapark_full".to_string(), crate::park_layout::WorldLayout { layout: "MegaPark_Fullpark".into(), stream: "DIST_MegaPark".into() })].into();
        let at_stadium = PathBuf::from("maps/MegaPark.skate");
        let (_, load) = plan("megapark_full", &[park.clone()], &stadium, Some(&at_stadium), None, &worlds, false).unwrap();
        assert_eq!(load.and_then(|m| m.world), Some("dist_megapark_full".into()), "Empty to Full: reload with the world");
        assert!(plan("megapark_full", &[park], &stadium, Some(&at_stadium), Some("MegaPark_Fullpark"), &worlds, false).unwrap().1.is_none(), "same layout: no load");
        // The event survives serialization unchanged (what a host sends a peer).
        let json = serde_json::to_string(&request).unwrap();
        assert_eq!(serde_json::from_str::<TeleportRequest>(&json).unwrap(), request);
    }
}
