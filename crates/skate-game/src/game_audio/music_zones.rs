//! The music zones' music: what the Music Player's Interactive Mode plays (docs/hails-additions/11-audio.md#music-zones;
//! research .local/research/music-zones-dj.md). The winning zone (`emitters::music_zones`) names a playlist: a licensed
//! location playlist (eChannelMapPreset 4) plays its soundtrack songs in order at once; a DJ playlist (3) starts a
//! world music piece once the skater has been fast inside the zone for a few checks, the piece runs for its play time
//! and the score multiplier sets its intensity (the graph's branch control). Retail: chooser 8249C9E8,
//! UpdateEnvironmentState 8249D070, the DJ control 8249D578. Every value comes from setup data (`aud_playlists`,
//! `aud_interactive`) and a content overlay can change it.
use std::collections::BTreeMap;

use bevy::prelude::*;
use serde::Deserialize;

use super::emitters::MusicZone;
use super::music::{output, Music, MusicRequest, Track, TrackMix};

/// The world music graph and its DJ variable and events (id24 of retail's 0x15EEFA7 start, 0x15B4DEF end,
/// 0x162EA22 the x3 stinger).
const WORLD_SET: &str = "world";
const DJ_VAR: &str = "dj";
const DJ_START: u32 = 0x5E_EFA7;
const DJ_END: u32 = 0x5B_4DEF;
const DJ_STINGER: u32 = 0x62_EA22;
/// The licensed location songs play on the soundtrack graph: `ipod` = k, event 0x416D750.
const IPOD_SET: &str = "ipod";
const IPOD_VAR: &str = "ipod";
const IPOD_PLAY: u32 = 0x16_D750;
/// The race music on game.mpf (research music-challenges.md): start race 0x3BE42D picks one of the 8 race pieces
/// (sections 5..12) and sets `raceoverlay` to -1; Win posts 0xC17631, Lose 0x88B48E (UpdateRaceState 8249E680
/// sub-states 6 / 7); after the end the music holds 250 console frames (`default.59BE3547112AAC36`) and the graph's
/// end before free roam (here the zones) returns.
pub(super) const GAME_SET: &str = "game";
const RACE_VAR: &str = "raceoverlay";
const RACE_START: u32 = 0x3B_E42D;
const RACE_WIN: u32 = 0xC1_7631;
const RACE_LOSE: u32 = 0x88_B48E;
const RACE_END_FRAMES: f32 = 250.0;
const ALMOST_OVER_FADE_SECONDS: f32 = 3.0;
const CHASE_VAR: &str = "numchasers";
const CHASE_START: u32 = 0x13_35A0;
/// The first Skate's (822BB3C8).
const CHASE_START_FIRST: u32 = 0x37_ED89;
const CHASE_CAUGHT: u32 = 0x94_5272;
const CHASE_ESCAPE: u32 = 0xB9_B8F8;
/// A chase's ending owns the music at least this long (822F95E8).
const CHASE_END_SECONDS: f32 = 14.0;

/// The event that starts a piece in this game's graph.
pub(super) fn start_event(graph: &skate_audio::music::pathfinder::format::Graph, play: u32) -> u32 {
    if play == CHASE_START && !graph.events.iter().any(|e| e.id == play) { CHASE_START_FIRST } else { play }
}

/// Ten replay frames (82C8CDB8), taken at the console's rate.
const CHASE_COOLDOWN: f32 = 10.0 / CONSOLE_FPS;
/// Retail's frame clock for its music counters (the 360's ~30 fps, memory console-cadence).
const CONSOLE_FPS: f32 = 30.0;
/// eChannelMapPreset values.
const PRESET_DJ: i32 = 3;
const PRESET_LICENSED: i32 = 4;
/// Ours: the playing piece came from `MusicZonesData::starts`.
const PRESET_START: i32 = -1;
/// The skater's speed unit for the gate: m/s x 3.6 (822F8628).
const KMH: f32 = 3.6;

/// `aud_playlists` (audio manifest `music_zones.playlists`, key = record key in hex).
#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct Playlist {
    /// ePlayListMode (consumer not read yet).
    #[serde(default)]
    #[allow(dead_code)]
    pub mode: i32,
    #[serde(default)]
    pub preset: i32,
    /// [id, gain, extra] per licensed song.
    #[serde(default)]
    pub songs: Vec<(u32, f32, i32)>,
    /// [id, gain, play seconds, extra] per DJ piece.
    #[serde(default)]
    pub pieces: Vec<(u32, f32, f32, i32)>,
}

/// One `aud_interactive` record (the defaults and the score multiplier tiers).
#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub(crate) struct Interactive {
    pub speed_gate: Option<f32>,
    pub speed_checks: Option<i32>,
    pub cooldown_short: Option<f32>,
    pub cooldown: Option<f32>,
    pub override_a: Option<i32>,
    #[allow(dead_code)]
    pub override_b: Option<i32>,
    pub override_hold: Option<f32>,
    pub value_min: Option<i32>,
    pub value_max: Option<i32>,
    pub hold: Option<f32>,
    pub burst_threshold: Option<i32>,
    pub burst_min: Option<i32>,
    pub burst_max: Option<i32>,
    pub burst_time: Option<f32>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct MusicZonesData {
    #[serde(default)]
    pub playlists: BTreeMap<String, Playlist>,
    #[serde(default)]
    pub interactive: BTreeMap<String, Interactive>,
    /// The music state each FE screen posts when it comes on top (`fe_hudstate` eMusicFEStates), by screen key in hex;
    /// screens with state 0 are not listed (research b1024).
    #[serde(default)]
    pub fe_music_states: BTreeMap<String, i32>,
    /// The playlist preset a zone needs to be heard; none = retail's DJ preset.
    #[serde(default)]
    pub zone_preset: Option<i32>,
    /// The id tables by variable, where the install has no menu tables (the first Skate, Skate 2): value = position + 1.
    #[serde(default)]
    pub ids: BTreeMap<String, Vec<u32>>,
    /// The first Skate: what each playlist preset starts as soon as its zone is reached (822BAA98). With rows, the zones
    /// of these presets are heard and no others, and the music is as loud as the zone is near.
    #[serde(default)]
    pub starts: BTreeMap<i32, ZoneStart>,
}

/// A piece's start: the graph's set, the variable that takes the piece's value and the event.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct ZoneStart {
    pub set: String,
    pub var: String,
    pub event: u32,
}

impl MusicZonesData {
    /// A Music Player song's gain: its entry in the every-song playlist, else 1 (8249C8D0).
    pub(crate) fn song_gain(&self, ids: &EnumIds, track: i32) -> f32 {
        let id = usize::try_from(track - 1).ok().and_then(|i| ids.ipod.get(i));
        self.playlists.get(FE_PLAYLIST_MENUS)
            .and_then(|l| l.songs.iter().find(|s| Some(&s.0) == id)).map_or(1.0, |s| s.1)
    }

    /// Whether a zone with this playlist can win (824A2330): its preset is the music manager's (+0x648). A playlist
    /// that is not in the data has no preset.
    pub(crate) fn zone_heard(&self, playlist: u64) -> bool {
        self.playlists.get(&format!("{playlist:016X}")).is_some_and(|l| {
            if self.starts.is_empty() { l.preset == self.zone_preset.unwrap_or(PRESET_DJ) } else { self.starts.contains_key(&l.preset) }
        })
    }
}

/// UpdateMode 82499468 in the Interactive Mode: music state 2 sets this playlist (no TU3 screen posts 2) ...
const FE_PLAYLIST_STATE_2: &str = "DE63C26DA486B5C0";
/// ... and states 3 / 4 (Create-a-Skater, credits, the trick tutorial, the web screen) this one: every soundtrack song.
const FE_PLAYLIST_MENUS: &str = "E7CC11BB107155EC";

/// The playlist a top screen's music state plays in the Interactive Mode, if any.
pub(crate) fn fe_playlist(state: i32) -> Option<&'static str> {
    match state {
        2 => Some(FE_PLAYLIST_STATE_2),
        3 | 4 => Some(FE_PLAYLIST_MENUS),
        _ => None,
    }
}

/// The top FE screen's music state: 0 (the row sets none) leaves the music as it is (82499468); no screen is state 1,
/// the zones.
fn fe_state(top: Option<&str>, data: &MusicZonesData) -> i32 {
    top.map_or(1, |k| data.fe_music_states.get(k).copied().unwrap_or(0))
}

/// A race's music tuning (class 4ADAC090BCE2A930; UpdateRaceState's control 8249E9B8).
#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct RaceTuning {
    #[serde(default)]
    pub delay: f32,
    #[serde(default)]
    pub start: f32,
    #[serde(default)]
    pub mode: i32,
    #[serde(default)]
    pub speed_scale: f32,
    #[serde(default)]
    pub rise: f32,
    #[serde(default)]
    pub fall: f32,
    #[serde(default)]
    pub curve_x: Vec<f32>,
    #[serde(default)]
    pub curve_y: Vec<f32>,
}

/// 82481E10: the 8-point curve, clamped piecewise-linear (a missing curve gives 0, as retail's zero fallback).
pub(crate) fn curve(xs: &[f32], ys: &[f32], x: f32) -> f32 {
    let n = xs.len().min(ys.len());
    if n == 0 {
        return 0.0;
    }
    if x < xs[0] {
        return ys[0];
    }
    if x >= xs[n - 1] {
        return ys[n - 1];
    }
    let i = (1..n).find(|&i| x < xs[i]).unwrap_or(n - 1);
    let dx = xs[i] - xs[i - 1];
    if dx <= 0.0 { ys[i] } else { ys[i - 1] + (ys[i] - ys[i - 1]) * (x - xs[i - 1]) / dx }
}

/// Retail's race control steps per call; NOT RETAIL YET: the call rate is assumed 60 per second (its delay counter steps
/// 1/60, 0x820849C8).
const RACE_CALLS_PER_SECOND: f32 = 60.0;

/// The song and piece id tables (menu-tables `ipod_ids`, `dj_ids`): an id's value is its position + 1.
#[derive(Clone, Debug, Default)]
pub(crate) struct EnumIds {
    pub ipod: Vec<u32>,
    pub dj: Vec<u32>,
}

impl EnumIds {
    fn value(list: &[u32], id: u32) -> Option<i32> {
        list.iter().position(|&v| v == id).map(|i| i as i32 + 1)
    }
}

/// The score multiplier tier record for a multiplier (8249D578: bits 13..15 of the score object).
fn tier(multiplier: f32) -> &'static str {
    if multiplier >= 3.0 {
        "times3"
    } else if multiplier >= 2.0 {
        "times2"
    } else if multiplier >= 1.5 {
        "times15"
    } else {
        "nomultiplier"
    }
}

/// The chase music's sting and its control values for one chaser / for more.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ChaseMusic {
    pub overlay: Option<(std::path::PathBuf, f32)>,
    pub controls: [i32; 2],
}

impl Default for ChaseMusic {
    fn default() -> Self {
        Self { overlay: None, controls: [26, 76] }
    }
}

/// What plays and the chooser's timers (the manager's environment block).
#[derive(Default, Debug)]
pub(crate) struct Environment {
    /// The playing playlist key and its preset.
    pub playing: Option<(u64, i32)>,
    /// Fast checks inside a DJ zone (`+0x67C`).
    counter: i32,
    /// The DJ piece's play time left (`+0x630`) and the cooldown before the next piece (`+0x634`).
    piece_left: f32,
    cooldown: f32,
    /// The x3 stinger: once per x3 phase (`+0x638`), after its cooldown (`+0x63C`).
    stinger_latch: bool,
    stinger_cooldown: f32,
    /// The DJ control: the tier, value and hold time, the burst window, the score at the tier's entry.
    control_tier: Option<&'static str>,
    control: i32,
    control_hold: f32,
    burst_left: f32,
    score_at_entry: f32,
    sent_control: Option<i32>,
    rng: u32,
    /// Per DJ playlist, the pieces played since all of them were (82499B68).
    played: BTreeMap<u64, u64>,
    /// The race music runs (state 6): `Some(ended)`, with the end hold left once the race ended.
    race: Option<bool>,
    race_hold: f32,
    /// The race's tuning, its control (+0x458) and delay counter (+0x588), the control last sent.
    race_tuning: Option<RaceTuning>,
    race_control: f32,
    race_counter: f32,
    /// A contest's playlist owns the music (8249E1E8, state 9).
    contest: bool,
    /// A chase owns the music (state 5): `Some(None)` while it runs, the ending's time once it ended.
    chase: Option<Option<f32>>,
    chase_cooldown: f32,
}

impl Environment {
    fn random(&mut self, lo: i32, hi: i32) -> i32 {
        self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        if hi <= lo { lo } else { lo + (self.rng >> 8) as i32 % (hi - lo + 1) }
    }

    /// How loud a zone's music from [`MusicZonesData::starts`] is now; `None` for any other music.
    pub(crate) fn place_gain(&self, zone: Option<&super::emitters::MusicZoneWinner>) -> Option<f32> {
        let (key, _) = self.playing.filter(|p| p.1 == PRESET_START)?;
        Some(zone.filter(|w| w.playlist == key).map_or(0.0, |w| (1.0 - w.distance).clamp(0.0, 1.0)))
    }

    /// The tracks a zone of the first Skate plays, its songs in a new order each time (ePlayListMode 2).
    fn zone_tracks(&mut self, start: &ZoneStart, list: &Playlist, ids: &[u32]) -> Vec<Track> {
        let songs = list.songs.iter().map(|s| (s.0, s.1)).chain(list.pieces.iter().map(|p| (p.0, p.1)));
        let mut rows: Vec<(i32, f32)> = songs.filter_map(|(id, gain)| Some((EnumIds::value(ids, id)?, gain))).collect();
        if list.songs.is_empty() && list.pieces.is_empty() {
            rows.push((0, 1.0));
        }
        if list.mode != 0 {
            for i in (1..rows.len()).rev() {
                let j = self.random(0, i as i32) as usize;
                rows.swap(i, j);
            }
        }
        rows.into_iter()
            .map(|(value, gain)| Track::Graph { set: start.set.clone(), var: start.var.clone(), value, play: start.event, mix: TrackMix { output: output::SONG_ZONE, gain } })
            .collect()
    }

    /// A random piece of `count` not played yet; once all are, the round starts over (82499B68).
    fn next_piece(&mut self, playlist: u64, count: usize) -> usize {
        let count = count.min(64);
        let mut played = self.played.get(&playlist).copied().unwrap_or(0);
        let mut open: Vec<usize> = (0..count).filter(|i| played & (1 << i) == 0).collect();
        if open.is_empty() {
            played = 0;
            open = (0..count).collect();
        }
        let pick = open[self.random(0, open.len() as i32 - 1) as usize];
        self.played.insert(playlist, played | 1 << pick);
        pick
    }

    /// A mission music trigger (eSk8MissionMusicTrigger) for a race (8248B258 -> 8249E498): 0 Countdown / 1 Start start
    /// the race music (Start only when nothing plays), 8 Win / 9 Lose post the ending, 12 StopChallengeMusic stops it
    /// (NOT RETAIL YET: 8249BB00 not read). HalfWay / ThreeQuarters / StraightAway (2..4) are not ported (their
    /// sub-states 3..5 are not read).
    pub(crate) fn race_trigger(&mut self, code: u8, nothing_playing: bool, overlay: Option<(std::path::PathBuf, f32)>, tuning: Option<RaceTuning>) -> Vec<MusicRequest> {
        if self.chase.is_some() && matches!(code, 0 | 1) {
            return Vec::new();
        }
        let starting = matches!(code, 0 | 1) && (self.race.is_none() || code == 1 && nothing_playing && self.race == Some(false));
        let mut out = self.race_trigger_inner(code, nothing_playing, overlay);
        if starting && !out.is_empty() {
            self.race_tuning = None;
        }
        if let Some(tuning) = tuning.filter(|_| starting && !out.is_empty()) {
            // 8249E8E8: the tuning record, the starting control (an install without the record keeps the graph's own).
            self.race_control = tuning.start;
            self.race_counter = 0.0;
            self.sent_control = Some(tuning.start as i32);
            out.push(MusicRequest::Control(tuning.start as i32));
            self.race_tuning = Some(tuning);
        }
        out
    }

    /// A mission music trigger for a contest / demo (the playlist branch of 8248B258 -> 8249E1E8): 0 Countdown stops
    /// the music (request 1), 1 Start plays the challenge's playlist (request 2, licensed songs on the soundtrack graph,
    /// UpdateChallengeState 8249FCF0), 6 AlmostOver fades it to silence over 3000 ms (request 10, 8249E320), 12
    /// StopChallengeMusic gives the music back to the zones. NOT RETAIL YET: 7 Over (state 3) is not read further.
    pub(crate) fn contest_trigger(&mut self, code: u8, playlist: Option<&Playlist>, ids: &EnumIds) -> Vec<MusicRequest> {
        match code {
            0 | 1 if self.chase.is_some() => Vec::new(),
            0 => {
                self.contest = true;
                self.playing = None;
                vec![MusicRequest::Stop { owner: None }]
            }
            1 => {
                self.contest = true;
                let tracks: Vec<Track> = playlist.map(|l| l.songs.iter()
                    .filter_map(|s| Some((EnumIds::value(&ids.ipod, s.0)?, s.1)))
                    .map(|(value, gain)| Track::Graph { set: IPOD_SET.into(), var: IPOD_VAR.into(), value, play: IPOD_PLAY, mix: TrackMix { output: output::CHALLENGE, gain } })
                    .collect()).unwrap_or_default();
                if tracks.is_empty() { Vec::new() } else { vec![MusicRequest::Queue { tracks, once: false }] }
            }
            6 if self.contest => vec![MusicRequest::FadeOut(ALMOST_OVER_FADE_SECONDS)],
            12 if self.contest => {
                self.contest = false;
                self.playing = None;
                vec![MusicRequest::Stop { owner: None }]
            }
            _ => Vec::new(),
        }
    }

    fn race_trigger_inner(&mut self, code: u8, nothing_playing: bool, overlay: Option<(std::path::PathBuf, f32)>) -> Vec<MusicRequest> {
        let start = || MusicRequest::Queue {
            tracks: vec![Track::Graph { set: GAME_SET.into(), var: RACE_VAR.into(), value: -1, play: RACE_START, mix: TrackMix { output: output::RACE, gain: 1.0 } }],
            once: true,
        };
        match code {
            0 if self.race.is_none() => {
                self.race = Some(false);
                vec![start()]
            }
            1 if self.race.is_none() || nothing_playing && self.race == Some(false) => {
                self.race = Some(false);
                vec![start()]
            }
            8 | 9 if self.race == Some(false) => {
                self.race = Some(true);
                self.race_hold = RACE_END_FRAMES / CONSOLE_FPS;
                // UpdateRaceState sub-states 6 / 7: the race overlay (8249F130) on the song's next beat,
                // then the ending.
                let mut out: Vec<MusicRequest> = overlay.map(|(file, gain)| MusicRequest::Overlay { file, mix: TrackMix { output: output::RACE, gain }, sync: true }).into_iter().collect();
                out.push(MusicRequest::Post { event: if code == 8 { RACE_WIN } else { RACE_LOSE } });
                out
            }
            12 if self.race == Some(false) => {
                self.race = None;
                self.race_tuning = None;
                self.playing = None;
                vec![MusicRequest::Stop { owner: None }]
            }
            _ => Vec::new(),
        }
    }

    /// One frame of the chase music (8249DC60, 8249DE98): `chasers` after the player, `caught` this frame, `blocked` while a
    /// challenge runs. docs/hails-additions/11-audio.md "The chase music".
    pub(crate) fn chase(&mut self, chasers: usize, caught: bool, blocked: bool, music: &ChaseMusic, piece_done: bool, dt: f32) -> Vec<MusicRequest> {
        let mut out = Vec::new();
        self.chase_cooldown = (self.chase_cooldown - dt).max(0.0);
        match &mut self.chase {
            None => {
                if chasers == 0 || blocked || self.race.is_some() || self.contest || self.chase_cooldown > 0.0 {
                    return out;
                }
                self.chase = Some(None);
                self.playing = None;
                self.sent_control = None;
                out.push(MusicRequest::Queue {
                    tracks: vec![Track::Graph { set: GAME_SET.into(), var: CHASE_VAR.into(), value: 1, play: CHASE_START, mix: TrackMix { output: output::CHASE, gain: 1.0 } }],
                    once: true,
                });
                out.extend(music.overlay.clone().map(|(file, gain)| MusicRequest::Overlay { file, mix: TrackMix { output: output::CHASE_STING, gain }, sync: false }));
            }
            // A challenge holds the ending back (8249DC60 returns at 8279E180 before it looks at the chasers).
            Some(ending @ None) if !blocked && (caught || chasers == 0) => {
                *ending = Some(0.0);
                out.push(MusicRequest::Post { event: if caught { CHASE_CAUGHT } else { CHASE_ESCAPE } });
            }
            Some(Some(time)) => {
                *time += dt;
                if *time > CHASE_END_SECONDS && piece_done {
                    self.chase = None;
                    self.sent_control = None;
                    self.chase_cooldown = CHASE_COOLDOWN;
                    return out;
                }
            }
            Some(None) => {}
        }
        let control = music.controls[usize::from(chasers > 1)];
        if self.sent_control != Some(control) {
            self.sent_control = Some(control);
            out.push(MusicRequest::Control(control));
        }
        out
    }

    /// One frame: the requests for the music (empty when nothing changes).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn frame(&mut self, data: &MusicZonesData, ids: &EnumIds, zone: Option<&super::emitters::MusicZoneWinner>, speed: f32,
        unridden: bool, multiplier: f32, score: f32, piece_done: bool, dt: f32) -> Vec<MusicRequest> {
        let mut out = Vec::new();
        if self.contest || self.chase.is_some() {
            return out;
        }
        if let Some(ended) = self.race {
            // The race owns the music; its control follows the speed curve (8249E9B8, mode 0). NOT RETAIL YET: mode 1
            // (the control from the place) is not ported; no disc race uses it.
            if let Some(t) = self.race_tuning.clone().filter(|t| t.mode == 0) {
                if self.race_counter < t.delay {
                    self.race_counter += dt;
                } else {
                    let x = if t.speed_scale > 0.0 { (speed.abs() * KMH / t.speed_scale).clamp(0.0, 1.0) } else { 0.0 };
                    let target = curve(&t.curve_x, &t.curve_y, x) * 127.0;
                    let calls = dt * RACE_CALLS_PER_SECOND;
                    let delta = target - self.race_control;
                    self.race_control += if delta > 0.0 { delta.min(t.rise * calls) } else { delta.max(-t.fall * calls) };
                }
                if unridden && !ended {
                    self.race_control = 0.0;
                }
                let value = self.race_control as i32;
                if self.sent_control != Some(value) {
                    self.sent_control = Some(value);
                    out.push(MusicRequest::Control(value));
                }
            }
            if ended {
                self.race_hold -= dt;
                if self.race_hold <= 0.0 && piece_done {
                    self.race = None;
                    self.race_tuning = None;
                    self.playing = None;
                    self.sent_control = None;
                }
            }
            return out;
        }
        let default = data.interactive.get("default").copied().unwrap_or_default();
        // 8249C9E8: only while no track plays.
        if self.playing.is_none() {
            self.cooldown = (self.cooldown - dt).max(0.0);
        }
        self.stinger_cooldown = (self.stinger_cooldown - dt).max(0.0);
        let dj_playing = matches!(self.playing, Some((_, PRESET_DJ))) && !piece_done;
        if let Some((key, PRESET_DJ)) = self.playing {
            if piece_done {
                self.playing = None;
            } else if self.piece_left > 0.0 {
                self.piece_left -= dt;
                if self.piece_left <= 0.0 {
                    // The piece's time is up: its end section plays out, then the cooldown (824984A0).
                    out.push(MusicRequest::Post { event: DJ_END });
                    self.cooldown = default.cooldown_short.unwrap_or(2.5);
                    let _ = key;
                }
            }
        }
        if let Some(w) = zone {
            let key = format!("{:016X}", w.playlist);
            if let Some(list) = data.playlists.get(&key) {
                match list.preset {
                    preset if data.starts.contains_key(&preset) => {
                        if self.playing.map(|p| p.0) != Some(w.playlist) {
                            let start = &data.starts[&preset];
                            let tracks = self.zone_tracks(start, list, data.ids.get(&start.var).map_or(&[], Vec::as_slice));
                            if !tracks.is_empty() {
                                out.push(MusicRequest::Queue { tracks, once: false });
                                self.playing = Some((w.playlist, PRESET_START));
                            }
                        }
                    }
                    PRESET_LICENSED if self.playing.map(|p| p.0) != Some(w.playlist) => {
                        let tracks: Vec<Track> = list.songs.iter()
                            .filter_map(|s| Some((EnumIds::value(&ids.ipod, s.0)?, s.1)))
                            .map(|(value, gain)| Track::Graph { set: IPOD_SET.into(), var: IPOD_VAR.into(), value, play: IPOD_PLAY, mix: TrackMix { output: output::SONG_ZONE, gain } })
                            .collect();
                        if !tracks.is_empty() {
                            out.push(MusicRequest::Queue { tracks, once: false });
                            self.playing = Some((w.playlist, PRESET_LICENSED));
                        }
                    }
                    PRESET_DJ if !dj_playing && self.cooldown <= 0.0 && w.distance <= 0.0 => {
                        let fast = !unridden && speed.abs() * KMH >= default.speed_gate.unwrap_or(30.0);
                        self.counter = if fast { self.counter + 1 } else { 0 };
                        if self.counter > default.speed_checks.unwrap_or(5) && !list.pieces.is_empty() {
                            self.counter = 0;
                            let pick = self.next_piece(w.playlist, list.pieces.len());
                            let piece = list.pieces[pick];
                            if let Some(value) = EnumIds::value(&ids.dj, piece.0) {
                                out.push(MusicRequest::Queue { tracks: vec![Track::Graph { set: WORLD_SET.into(), var: DJ_VAR.into(), value, play: DJ_START, mix: TrackMix { output: output::DJ_ZONE, gain: piece.1 } }], once: true });
                                self.playing = Some((w.playlist, PRESET_DJ));
                                self.piece_left = piece.2;
                                self.control_tier = None;
                                self.sent_control = None;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        if matches!(self.playing, Some((_, PRESET_DJ))) {
            self.control(data, &default, unridden, multiplier, score, dt);
            if self.sent_control != Some(self.control) {
                self.sent_control = Some(self.control);
                out.push(MusicRequest::Control(self.control));
            }
            if multiplier >= 3.0 {
                if !self.stinger_latch && self.stinger_cooldown <= 0.0 {
                    self.stinger_latch = true;
                    out.push(MusicRequest::Post { event: DJ_STINGER });
                    self.stinger_cooldown = data.interactive.get("times3").and_then(|t| t.cooldown).unwrap_or(10.0);
                }
            } else {
                self.stinger_latch = false;
            }
        }
        out
    }

    /// 8249D578: the tier's value (random in its range) held for its hold time; a score burst switches to the burst
    /// value; off the board the override value. NOT RETAIL YET: the two skater flags are both read as "unridden".
    fn control(&mut self, data: &MusicZonesData, default: &Interactive, unridden: bool, multiplier: f32, score: f32, dt: f32) {
        if unridden {
            self.control = default.override_a.unwrap_or(21);
            self.control_hold = default.override_hold.unwrap_or(3.0);
            self.control_tier = None;
            return;
        }
        let name = tier(multiplier);
        let record = data.interactive.get(name).copied().unwrap_or_default();
        self.control_hold -= dt;
        self.burst_left -= dt;
        if self.control_tier != Some(name) || self.control_hold <= 0.0 && self.burst_left <= 0.0 {
            if self.control_tier != Some(name) {
                self.score_at_entry = score;
            }
            self.control_tier = Some(name);
            self.control = self.random(record.value_min.unwrap_or(0), record.value_max.unwrap_or(0));
            self.control_hold = record.hold.unwrap_or(3.0);
        }
        let threshold = record.burst_threshold.unwrap_or(-1);
        if threshold > 0 && self.burst_left <= 0.0 && score - self.score_at_entry >= threshold as f32 {
            self.control = self.random(record.burst_min.unwrap_or(0), record.burst_max.unwrap_or(0));
            self.burst_left = record.burst_time.unwrap_or(0.0);
            self.score_at_entry = score;
        }
    }
}

/// Loads the id tables once from the install's menu tables.
pub(crate) fn enum_ids(asset_root: &std::path::Path) -> EnumIds {
    std::fs::read_to_string(asset_root.join(crate::retail_menus::TABLES))
        .ok()
        .and_then(|t| skate_data::menu_tables::MenuTables::from_json(&t).ok())
        .map(|t| EnumIds { ipod: t.ipod_ids, dj: t.dj_ids })
        .unwrap_or_default()
}

#[derive(Default)]
pub(crate) struct EnvironmentHost {
    env: Environment,
    ids: Option<EnumIds>,
    active: bool,
    /// The FE screen playlist playing over the zones (its key), ask 677.
    menu: Option<&'static str>,
}

/// The queue for an FE screen's playlist: its licensed songs on the soundtrack graph; ePlayListMode 0 plays them in
/// order, the others pick at random without repeats (82499B68; research b1024).
fn fe_playlist_request(key: Option<&'static str>, data: &MusicZonesData, ids: &EnumIds) -> MusicRequest {
    let list = key.and_then(|k| data.playlists.get(k));
    let tracks = list.map(|l| l.songs.iter()
        .filter_map(|s| Some((EnumIds::value(&ids.ipod, s.0)?, s.1)))
        .map(|(value, gain)| Track::Graph { set: IPOD_SET.into(), var: IPOD_VAR.into(), value, play: IPOD_PLAY, mix: TrackMix { output: output::MENU, gain } })
        .collect()).unwrap_or_default();
    MusicRequest::MenuPlaylist { key: key.map(str::to_owned), tracks, shuffle: list.is_none_or(|l| l.mode != 0) }
}

/// Per frame in the Interactive Mode (the Music Player's mode 1): the zones choose the music. Nothing while a mod owns
/// the queue or another mode plays the soundtrack.
pub(crate) fn environment(
    mut host: Local<EnvironmentHost>,
    zone: Res<MusicZone>,
    library: Option<Res<super::Library>>,
    mut music: ResMut<Music>,
    mut races: Option<ResMut<crate::race_host::Races>>,
    mut contests: Option<ResMut<crate::contest_host::Contests>>,
    cues: Res<super::skate_events::Cues>,
    skater: Option<Res<crate::physics::SkaterRuntime>>,
    config: Res<crate::config::Config>,
    time: Res<Time>,
    backdrop: Option<Res<crate::fe_backdrop::FeBackdrop>>,
    groups: Option<Res<crate::living_world::peds::PedChaseGroups>>,
    mut peds: MessageReader<crate::living_world::peds::PedEvent>,
    challenges: Option<Res<crate::challenges::Challenges>>,
    ftl: Option<Res<crate::ftl_host::FollowTheLeader>>,
    minds: Query<&crate::living_world::peds::PedMind>,
) {
    use crate::living_world::peds::{PedEvent, PLAYER_TARGET_BASE};
    let caught = peds.read().filter(|e| matches!(**e, PedEvent::Taze { target, .. } | PedEvent::Takedown { target, success: true, .. }
        | PedEvent::ChaseCaught { target } if target == PLAYER_TARGET_BASE)).count() > 0;
    let Some(library) = library else { return };
    let interactive = music.soundtrack_off && music.owner.is_none();
    let triggers = races.as_mut().map(|r| std::mem::take(&mut r.music)).unwrap_or_default();
    let contest_triggers = contests.as_mut().map(|c| std::mem::take(&mut c.music)).unwrap_or_default();
    if !interactive {
        if host.active {
            host.active = false;
            music.place_gain = None;
            host.env = Environment::default();
            host.menu = None;
        }
        return;
    }
    if !host.active {
        host.active = true;
        host.env.rng = time.elapsed().as_nanos() as u32 | 1;
    }
    let ids = host.ids.get_or_insert_with(|| {
        let ids = enum_ids(&config.asset_root);
        let given = |var: &str| library.music_zones().ids.get(var).cloned().unwrap_or_default();
        EnumIds { ipod: if ids.ipod.is_empty() { given(IPOD_VAR) } else { ids.ipod }, dj: if ids.dj.is_empty() { given(DJ_VAR) } else { ids.dj } }
    }).clone();
    // The top FE screen's music state (ask 677): Create-a-Skater, the credits, the trick tutorial and the web screen
    // play every soundtrack song at random over the zones; leaving brings the zones' music back where it was.
    let state = fe_state(backdrop.as_ref().and_then(|b| b.top_key()), library.music_zones());
    let want = if state == 0 { host.menu } else { fe_playlist(state) };
    if want != host.menu {
        let request = fe_playlist_request(want, library.music_zones(), &ids);
        info!("AUDIO_MUSIC FE music state {state}: {}", want.map_or("back to the zones".to_owned(), |k| format!("playlist {k}")));
        music.requests.push(request);
        host.menu = want;
    }
    if host.menu.is_some() {
        return;
    }
    let (multiplier, score) = skater.as_ref().map_or((1.0, 0.0), |s| (s.scoring.session.combo.multiplier, s.scoring.session.combo.timer.points));
    let done = music.queue_done();
    for code in triggers {
        // NOT RETAIL YET: the slot is the race piece's `raceoverlay` (0..7); every slot names the same sting on the disc.
        let requests = host.env.race_trigger(code, done, library.race_overlay(0), library.race_tuning(None));
        for r in &requests {
            info!("AUDIO_MUSIC race trigger {code}: {r:?}");
        }
        music.requests.extend(requests);
    }
    for (code, key) in contest_triggers {
        let playlist = key.as_deref().and_then(|k| library.music_zones().playlists.get(k));
        let requests = host.env.contest_trigger(code, playlist, &ids);
        for r in &requests {
            info!("AUDIO_MUSIC contest trigger {code}: {r:?}");
        }
        music.requests.extend(requests);
    }
    let chasers = groups.as_ref().and_then(|g| g.0.get(&PLAYER_TARGET_BASE)).map_or(0, |g| g.chasers.len())
        + minds.iter().filter(|m| m.brain.first.guard.chasing).count();
    let challenge = challenges.is_some_and(|c| c.run.is_some() || c.tutorial.is_some())
        || ftl.is_some_and(|f| f.run.is_some() || f.hom.is_some() || f.one_up.is_some() || f.activity.is_some())
        || contests.is_some_and(|c| c.run.is_some()) || races.is_some_and(|r| r.run.is_some());
    if chasers > 0 || host.env.chase.is_some() || host.env.chase_cooldown > 0.0 {
        let requests = host.env.chase(chasers, caught, challenge, &library.chase_music(), done, time.delta_secs());
        for r in requests.iter().filter(|r| !matches!(r, MusicRequest::Control(_))) {
            info!("AUDIO_MUSIC chase chasers={chasers} caught={caught}: {r:?}");
        }
        music.requests.extend(requests);
    }
    let requests = host.env.frame(library.music_zones(), &ids, zone.winner.as_ref(), cues.riding.speed, cues.riding.unridden, multiplier, score, done, time.delta_secs());
    for r in &requests {
        if !matches!(r, MusicRequest::Control(_)) {
            info!("AUDIO_MUSIC zone {:?}: {r:?}", zone.winner.as_ref().map(|w| format!("{:016X}", w.playlist)));
        }
    }
    music.requests.extend(requests);
    music.place_gain = host.env.place_gain(zone.winner.as_ref());
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::emitters::MusicZoneWinner;

    fn data() -> MusicZonesData {
        let mut d = MusicZonesData::default();
        d.playlists.insert("00000000000000AA".into(), Playlist { mode: 1, preset: 3, songs: vec![], pieces: vec![(0xD1, 1.8, 2.0, 0)] });
        d.playlists.insert("00000000000000BB".into(), Playlist { mode: 1, preset: 4, songs: vec![(0x11, 1.0, 0), (0x99, 1.0, 0), (0x22, 1.0, 0)], pieces: vec![] });
        d.interactive.insert("default".into(), Interactive { speed_gate: Some(30.0), speed_checks: Some(5), cooldown_short: Some(2.5), override_a: Some(21), ..Default::default() });
        d.interactive.insert("nomultiplier".into(), Interactive { value_min: Some(15), value_max: Some(15), hold: Some(3.0), ..Default::default() });
        d.interactive.insert("times2".into(), Interactive { value_min: Some(112), value_max: Some(112), hold: Some(10.0), ..Default::default() });
        d
    }

    fn ids() -> EnumIds {
        EnumIds { ipod: vec![0x11, 0x22], dj: vec![0xC0, 0xD1] }
    }

    fn zone(playlist: u64) -> MusicZoneWinner {
        MusicZoneWinner { record: 1, attribute: 2, playlist, distance: 0.0, level: 0.17 }
    }

    #[test]
    fn a_chase_owns_the_music_until_its_ending_has_played() {
        let music = ChaseMusic { overlay: Some(("scratch.wav".into(), 1.75)), ..Default::default() };
        let mut env = Environment::default();
        assert!(env.chase(1, false, true, &music, true, 0.1).is_empty(), "a challenge keeps its own music");
        let start = env.chase(1, false, false, &music, true, 0.1);
        assert!(matches!(&start[0], MusicRequest::Queue { tracks, once: true } if matches!(&tracks[0], Track::Graph { play: CHASE_START, .. })));
        assert!(matches!(start[1], MusicRequest::Overlay { mix: TrackMix { output: 3, gain: 1.75 }, .. }) && start[2] == MusicRequest::Control(26));
        assert_eq!(env.chase(3, false, false, &music, false, 0.1), [MusicRequest::Control(76)]);
        assert!(env.race_trigger(0, true, None, None).is_empty(), "a race start is refused during a chase");
        assert!(env.frame(&data(), &ids(), Some(&zone(0xBB)), 0.0, false, 1.0, 0.0, true, 0.1).is_empty());
        assert!(env.chase(3, true, true, &music, false, 0.1).is_empty(), "a challenge holds the ending back");
        assert_eq!(env.chase(3, true, false, &music, false, 0.1), [MusicRequest::Post { event: CHASE_CAUGHT }]);
        assert_eq!(env.chase(0, false, false, &music, true, 13.0), [MusicRequest::Control(26)]);
        assert!(env.chase.is_some(), "the ending owns the music for 14 seconds");
        env.chase(0, false, false, &music, false, 2.0);
        assert!(env.chase.is_some(), "and until its piece stops");
        env.chase(0, false, false, &music, true, 0.1);
        assert!(env.chase.is_none());
        assert!(env.chase(1, false, false, &music, true, 0.2).is_empty(), "the cooldown");
        assert!(!env.chase(1, false, false, &music, true, 0.2).is_empty());
        assert_eq!(env.chase(0, false, false, &music, false, 0.1), [MusicRequest::Post { event: CHASE_ESCAPE }]);
    }

    #[test]
    fn a_dj_zone_plays_every_piece_before_one_repeats() {
        let mut env = Environment { rng: 7, ..Default::default() };
        for _ in 0..3 {
            let mut round: Vec<usize> = (0..5).map(|_| env.next_piece(1, 5)).collect();
            round.sort();
            assert_eq!(round, [0, 1, 2, 3, 4]);
        }
        assert_eq!(env.next_piece(2, 1), 0);
        assert_eq!(env.next_piece(2, 1), 0, "a single piece plays again");
    }

    #[test]
    fn a_screen_without_a_music_state_changes_nothing() {
        let data = MusicZonesData { fe_music_states: [("a".to_owned(), 3), ("b".to_owned(), 1)].into(), ..Default::default() };
        assert_eq!([Some("a"), Some("b"), Some("other"), None].map(|k| fe_state(k, &data)), [3, 1, 0, 1]);
    }

    #[test]
    fn free_skate_hears_the_dj_zones_only() {
        let mut d = data();
        assert_eq!([0xAA, 0xBB, 0xCC].map(|p| d.zone_heard(p)), [true, false, false]);
        d.zone_preset = Some(PRESET_LICENSED);
        assert_eq!([0xAA, 0xBB, 0xCC].map(|p| d.zone_heard(p)), [false, true, false]);
    }

    #[test]
    fn the_pause_between_pieces_waits_for_the_track_to_end() {
        let (d, ids) = (data(), ids());
        let mut e = Environment { playing: Some((0xAA, PRESET_DJ)), cooldown: 2.5, ..Default::default() };
        e.frame(&d, &ids, None, 0.0, false, 1.0, 0.0, false, 1.0);
        assert_eq!(e.cooldown, 2.5, "the end section still plays");
        e.frame(&d, &ids, None, 0.0, false, 1.0, 0.0, true, 1.0);
        e.frame(&d, &ids, None, 0.0, false, 1.0, 0.0, true, 1.0);
        assert!(e.cooldown < 2.5);
    }

    #[test]
    fn the_first_skates_zones_start_at_once_and_fade_with_the_distance() {
        let mut d = MusicZonesData::default();
        d.playlists.insert("00000000000000AA".into(), Playlist { mode: 0, preset: 7, songs: vec![], pieces: vec![(0xD2, 1.0, 0.0, 0)] });
        d.playlists.insert("00000000000000BB".into(), Playlist { mode: 2, preset: 8, songs: vec![(0x11, 1.0, 0), (0x22, 0.9, 0)], pieces: vec![] });
        d.playlists.insert("00000000000000CC".into(), Playlist { mode: 0, preset: 5, songs: vec![], pieces: vec![] });
        d.playlists.insert("00000000000000DD".into(), Playlist { mode: 0, preset: 3, songs: vec![], pieces: vec![] });
        d.ids.insert("dj".into(), vec![0xD1, 0xD2]);
        d.ids.insert("ipod".into(), vec![0x11, 0x22]);
        for (preset, set, var, event) in [(7, "world", "dj", 1), (8, "ipod", "ipod", 2), (5, "world", "gb", 3)] {
            d.starts.insert(preset, ZoneStart { set: set.into(), var: var.into(), event });
        }
        assert!(d.zone_heard(0xAA) && d.zone_heard(0xBB) && d.zone_heard(0xCC) && !d.zone_heard(0xDD));
        let mut env = Environment::default();
        let play = |env: &mut Environment, z: Option<&MusicZoneWinner>| env.frame(&d, &EnumIds::default(), z, 0.0, false, 1.0, 0.0, false, 0.1);
        let values = |r: &[MusicRequest]| match r {
            [MusicRequest::Queue { tracks, once: false }] => tracks.iter().map(|t| match t { Track::Graph { var, value, .. } => (var.clone(), *value), _ => panic!() }).collect::<Vec<_>>(),
            _ => panic!("{r:?}"),
        };
        assert_eq!(env.place_gain(None), None);
        assert_eq!(values(&play(&mut env, Some(&zone(0xAA)))), [("dj".to_owned(), 2)]);
        assert!(play(&mut env, Some(&zone(0xAA))).is_empty(), "it goes on");
        assert_eq!(env.place_gain(Some(&MusicZoneWinner { distance: 0.25, ..zone(0xAA) })), Some(0.75));
        assert!(play(&mut env, None).is_empty());
        assert_eq!(env.place_gain(None), Some(0.0), "silent outside, not stopped");
        let mut songs = values(&play(&mut env, Some(&zone(0xBB))));
        songs.sort();
        assert_eq!(songs, [("ipod".to_owned(), 1), ("ipod".to_owned(), 2)]);
        assert_eq!(values(&play(&mut env, Some(&zone(0xCC)))), [("gb".to_owned(), 0)]);
    }

    #[test]
    fn a_licensed_zone_queues_its_known_songs_at_once() {
        let mut e = Environment::default();
        let out = e.frame(&data(), &ids(), Some(&zone(0xBB)), 0.0, false, 1.0, 0.0, false, 0.1);
        assert_eq!(out.len(), 1);
        let MusicRequest::Queue { tracks, once } = &out[0] else { panic!("{out:?}") };
        assert!(!once);
        assert_eq!(tracks.iter().map(|t| match t { Track::Graph { value, .. } => *value, _ => 0 }).collect::<Vec<_>>(), [1, 2]);
        assert!(e.frame(&data(), &ids(), Some(&zone(0xBB)), 0.0, false, 1.0, 0.0, false, 0.1).is_empty(), "the same zone keeps playing");
    }

    #[test]
    fn a_dj_piece_needs_speed_for_more_than_the_checks_then_ends_by_its_time() {
        let (d, ids) = (data(), ids());
        let mut e = Environment::default();
        let fast = 10.0;
        for _ in 0..5 {
            assert!(e.frame(&d, &ids, Some(&zone(0xAA)), fast, false, 1.0, 0.0, false, 0.1).is_empty());
        }
        assert!(e.frame(&d, &ids, Some(&zone(0xAA)), 2.0, false, 1.0, 0.0, false, 0.1).is_empty(), "slow resets the count");
        let mut started = Vec::new();
        for _ in 0..6 {
            started = e.frame(&d, &ids, Some(&zone(0xAA)), fast, false, 1.0, 0.0, false, 0.1);
        }
        assert!(matches!(&started[0], MusicRequest::Queue { tracks, once: true } if tracks[0] == Track::Graph { set: "world".into(), var: "dj".into(), value: 2, play: DJ_START, mix: TrackMix { output: output::DJ_ZONE, gain: 1.8 } }), "{started:?}");
        assert_eq!(started[1], MusicRequest::Control(15));
        let doubled = e.frame(&d, &ids, None, fast, false, 2.0, 0.0, false, 0.1);
        assert_eq!(doubled, [MusicRequest::Control(112)], "leaving the zone does not cut the piece; x2 lifts the control");
        let mut ended = Vec::new();
        for _ in 0..20 {
            ended.extend(e.frame(&d, &ids, None, fast, false, 2.0, 0.0, false, 0.1));
        }
        assert!(ended.contains(&MusicRequest::Post { event: DJ_END }), "{ended:?}");
    }

    #[test]
    fn a_race_owns_the_music_from_the_countdown_to_its_end_hold() {
        let (d, ids) = (data(), ids());
        let mut e = Environment::default();
        let start = e.race_trigger(0, true, None, None);
        assert!(matches!(&start[0], MusicRequest::Queue { tracks, once: true } if tracks[0] == Track::Graph { set: "game".into(), var: "raceoverlay".into(), value: -1, play: RACE_START, mix: TrackMix { output: output::RACE, gain: 1.0 } }));
        assert!(e.race_trigger(1, false, None, None).is_empty(), "Start while the countdown's piece plays changes nothing");
        assert!(e.frame(&d, &ids, Some(&zone(0xBB)), 0.0, false, 1.0, 0.0, false, 0.1).is_empty(), "zones wait during the race");
        let cymbal = (std::path::PathBuf::from("music_overlays/Cymbal_Overlay.wav"), 1.2);
        assert_eq!(e.race_trigger(8, false, Some(cymbal.clone()), None), [MusicRequest::Overlay { file: cymbal.0, mix: TrackMix { output: output::RACE, gain: 1.2 }, sync: true }, MusicRequest::Post { event: RACE_WIN }]);
        e.frame(&d, &ids, None, 0.0, false, 1.0, 0.0, true, 9.0);
        assert!(e.race.is_none(), "after 250 console frames and the graph's end the race lets go");
        assert_eq!(e.frame(&d, &ids, Some(&zone(0xBB)), 0.0, false, 1.0, 0.0, false, 0.1).len(), 1, "the zones choose again");
    }

    #[test]
    fn the_race_control_starts_at_the_tuning_then_follows_the_speed_curve_after_the_delay() {
        let tuning = RaceTuning { delay: 1.0, start: 77.0, mode: 0, speed_scale: 75.0, rise: 1.0, fall: 1.7,
            curve_x: vec![0.0, 1.0], curve_y: vec![0.0, 1.0] };
        let (d, ids) = (data(), ids());
        let mut e = Environment::default();
        let start = e.race_trigger(0, true, None, Some(tuning));
        assert_eq!(start.last(), Some(&MusicRequest::Control(77)));
        assert!(e.frame(&d, &ids, None, 20.0, false, 1.0, 0.0, false, 0.5).is_empty(), "the delay holds the control");
        e.frame(&d, &ids, None, 20.0, false, 1.0, 0.0, false, 0.6);
        // 72 km/h of 75 -> target 0.96 x 127 = 121.9; one 1/60 s call may rise 1.
        let out = e.frame(&d, &ids, None, 20.0, false, 1.0, 0.0, false, 1.0 / 60.0);
        assert_eq!(out, [MusicRequest::Control(78)]);
        assert_eq!(e.frame(&d, &ids, None, 20.0, true, 1.0, 0.0, false, 1.0 / 60.0), [MusicRequest::Control(0)], "a bail drops it");
    }

    #[test]
    fn a_contest_stops_the_music_plays_its_playlist_and_gives_it_back() {
        let (d, ids) = (data(), ids());
        let mut e = Environment::default();
        assert_eq!(e.contest_trigger(0, None, &ids), [MusicRequest::Stop { owner: None }]);
        let out = e.contest_trigger(1, d.playlists.get("00000000000000BB"), &ids);
        assert!(matches!(&out[0], MusicRequest::Queue { tracks, once: false } if tracks.len() == 2));
        assert!(e.frame(&d, &ids, Some(&zone(0xBB)), 0.0, false, 1.0, 0.0, false, 0.1).is_empty(), "zones wait");
        assert_eq!(e.contest_trigger(6, None, &ids), [MusicRequest::FadeOut(3.0)]);
        assert_eq!(e.contest_trigger(12, None, &ids), [MusicRequest::Stop { owner: None }]);
        assert_eq!(e.frame(&d, &ids, Some(&zone(0xBB)), 0.0, false, 1.0, 0.0, false, 0.1).len(), 1, "the zones choose again");
    }

    #[test]
    fn the_curve_is_clamped_piecewise_linear() {
        let (xs, ys) = ([0.0, 0.5, 1.0], [0.0, 1.0, 0.5]);
        assert_eq!((curve(&xs, &ys, -1.0), curve(&xs, &ys, 0.25), curve(&xs, &ys, 0.75), curve(&xs, &ys, 2.0)), (0.0, 0.5, 0.75, 0.5));
        assert_eq!(curve(&[], &[], 0.5), 0.0);
    }

    #[test]
    fn off_the_board_the_control_drops_to_the_override() {
        let mut e = Environment { playing: Some((0xAA, PRESET_DJ)), piece_left: 100.0, ..Default::default() };
        assert_eq!(e.frame(&data(), &ids(), None, 0.0, true, 2.0, 0.0, false, 0.1), [MusicRequest::Control(21)]);
    }
}
