//! The in-game music host (docs/hails-additions/11-audio.md#music-banks): a queue of tracks played through the
//! runtime's music stream ([`skate_audio::music::player`]). A retail track plays through its set's PathFinder graph
//! (research b1016: track k = `ipod` = k, then the play event); a player's own track (a music bank's track table,
//! from a playlist) plays its segments in order. The next segment decodes on a worker thread, a few seconds ahead.
//! Default queue: the disc soundtrack (every `ipod` track, shuffled) in Playlist Mode; the Interactive Mode (a new
//! profile's) plays the zones and some FE screens' playlists (doc 11 "Free skate music by mode"). NOT RETAIL YET: the
//! stream gain (the Music option volume directly; the MixMap output
//! that scales retail's music is open). Test aids: `SKATE_MUSIC=0` (off), `SKATE_MUSIC_PLAYLIST=<playlist.json>`.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use skate_audio::mixer::Pcm;
use skate_audio::music::bank::Bank;
use skate_audio::music::pathfinder::format::Graph;
use skate_audio::music::pathfinder::stream::Stream;

use super::native::Native;

/// The stream's level under the Music option without a MixMap in the install.
pub(crate) const MUSIC_LEVEL: f32 = 0.35;
/// The soundtrack set and its play event (the id the game posts for a track, b1016 §3; data-driven names).
pub(crate) const SOUNDTRACK_SET: &str = "ipod";
const SOUNDTRACK_VAR: &str = "ipod";
const SOUNDTRACK_PLAY: u32 = 0x16D750;
/// The soundtrack's replay section (ipod.mpf `ipodsection` = 2, entry `$replay`: a shorter excerpt of the same song),
/// posted while a replay runs (retail `8249F718`, research b1015 / b1016).
const SOUNDTRACK_REPLAY: u32 = 0x37F4CB;

/// The music object's MixMap output (`keys::MUSIC` level) each kind of music plays at (824A02E0, 824D17F0).
pub(crate) mod output {
    pub(crate) const CHASE: u32 = 0;
    pub(crate) const RACE: u32 = 1;
    pub(crate) const DJ_ZONE: u32 = 3;
    /// The chase's sting (8249F130 reads the level cached at +0x28; the race's reads +0x20, output 1).
    pub(crate) const CHASE_STING: u32 = 3;
    pub(crate) const SONG_ZONE: u32 = 25;
    pub(crate) const MENU: u32 = 4;
    pub(crate) const MUSIC_PLAYER: u32 = 5;
    pub(crate) const CHALLENGE: u32 = 18;
}

/// How loud a graph track plays: its MixMap output and its own gain in the playlist (824A0118).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TrackMix {
    pub output: u32,
    pub gain: f32,
}

/// One track of the queue.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Track {
    /// A retail graph track: entry `track` (1-based) of the set's soundtrack section.
    Retail { set: String, track: u32 },
    /// A player's own track: `count` segments from `first` in a music bank.
    Bank { bank: PathBuf, first: u32, count: u32, name: String, artist: String },
    /// A retail graph piece started by a variable and an event (id24): a DJ world music piece (`world`, `dj` = the
    /// DJINTERACTIVE value, event 0x15EEFA7) or a licensed location song (`ipod`, retail 8249D070).
    Graph { set: String, var: String, value: i32, play: u32, mix: TrackMix },
}

/// What plays now.
enum Playing {
    Retail { set: String, stream: Box<Stream> },
    Bank { bank: PathBuf, next: u32, end: u32 },
}

/// The queue and the playing track; pure (graphs given), so tests drive it without files.
pub(crate) struct Sequencer {
    pub tracks: Vec<Track>,
    pub shuffle: bool,
    order: Vec<usize>,
    at: usize,
    playing: Option<Playing>,
    rng: u32,
    /// The track that started last (logs, sdk).
    pub current: Option<Track>,
    /// A replay runs: soundtrack tracks play their replay section.
    replay: bool,
    /// The queue plays once and stops (a DJ world music piece); otherwise it starts over.
    pub once: bool,
    /// Queue indices the player turned off in the Music Player (skipped while at least one stays on).
    pub off: Vec<usize>,
    /// The playing song's first segment.
    opening: Option<u32>,
}

/// The first Skate's soundtrack has no replay section: its songs play on.
fn replay_section(graph: &Graph) -> bool {
    graph.events.iter().any(|e| e.id == SOUNDTRACK_REPLAY)
}

impl Track {
    /// A Music Player song takes its gain from the every-song playlist (8249C8D0); a player's own track plays at 1.
    fn mix(&self, song_gain: impl Fn(i32) -> f32) -> TrackMix {
        match self {
            Track::Graph { mix, .. } => *mix,
            Track::Retail { track, .. } => TrackMix { output: output::MUSIC_PLAYER, gain: song_gain(*track as i32) },
            Track::Bank { .. } => TrackMix { output: output::MUSIC_PLAYER, gain: 1.0 },
        }
    }
}

impl Sequencer {
    pub(crate) fn new(tracks: Vec<Track>, shuffle: bool, seed: u32) -> Self {
        let mut s = Self { order: (0..tracks.len()).collect(), tracks, shuffle, at: 0, playing: None, rng: seed.max(1), current: None, replay: false, once: false, off: Vec::new(), opening: None };
        s.reorder();
        s
    }

    fn random(&mut self) -> u32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng
    }

    fn reorder(&mut self) {
        self.order = (0..self.tracks.len()).collect();
        if self.shuffle {
            for i in (1..self.order.len()).rev() {
                let j = self.random() as usize % (i + 1);
                self.order.swap(i, j);
            }
        }
        self.at = 0;
    }

    fn start(&mut self, track: Track, graphs: &HashMap<String, Arc<Graph>>) -> bool {
        let playing = match &track {
            Track::Retail { set, track: k } => {
                let Some(g) = graphs.get(set) else { return false };
                let mut stream = Stream::new(g, self.random());
                let play = if self.replay && set == SOUNDTRACK_SET && replay_section(g) { SOUNDTRACK_REPLAY } else { SOUNDTRACK_PLAY };
                if !stream.set_var(g, SOUNDTRACK_VAR, *k as i32) || !stream.post(g, play) {
                    return false;
                }
                Playing::Retail { set: set.clone(), stream: Box::new(stream) }
            }
            Track::Bank { bank, first, count, .. } => Playing::Bank { bank: bank.clone(), next: *first, end: first + count },
            Track::Graph { set, var, value, play, .. } => {
                let Some(g) = graphs.get(set) else { return false };
                let mut stream = Stream::new(g, self.random());
                // A variable that only switches something off (-1) may be missing: the older games have no race overlay.
                if (!stream.set_var(g, var, *value) && *value >= 0) || !stream.post(g, super::music_zones::start_event(g, *play)) {
                    return false;
                }
                Playing::Retail { set: set.clone(), stream: Box::new(stream) }
            }
        };
        self.playing = Some(playing);
        self.opening = None;
        self.current = Some(track);
        true
    }

    /// The next segment to queue: (set name or bank file, 0-based segment). Moves on to the next track when one ends;
    /// `None` when the queue is empty.
    pub(crate) fn next(&mut self, graphs: &HashMap<String, Arc<Graph>>) -> Option<(Source, u32)> {
        for _ in 0..=self.tracks.len() * 3 + 2 {
            match self.playing.as_mut() {
                Some(Playing::Retail { set, stream }) => {
                    if let Some(g) = graphs.get(set.as_str()) {
                        // One song of the first Skate leads back to its own start instead of stopping.
                        let song = matches!(self.current, Some(Track::Retail { .. })) && !self.replay;
                        if let Some(seg) = stream.next_segment(g).filter(|seg| !song || self.opening != Some(*seg)) {
                            self.opening.get_or_insert(seg);
                            return Some((Source::Set(set.clone()), seg));
                        }
                    }
                }
                Some(Playing::Bank { bank, next, end }) => {
                    if *next < *end {
                        *next += 1;
                        return Some((Source::File(bank.clone()), *next - 1));
                    }
                }
                None => {}
            }
            self.playing = None;
            if self.tracks.is_empty() {
                return None;
            }
            if self.at >= self.order.len() {
                if self.once {
                    return None;
                }
                self.reorder();
            }
            let index = self.order[self.at];
            self.at += 1;
            if self.off.contains(&index) && self.off.len() < self.tracks.len() {
                continue;
            }
            let track = self.tracks[index].clone();
            self.start(track, graphs);
        }
        None
    }

    /// Beats of the graph segment [`Self::next`] returned last.
    fn beats(&self, graphs: &HashMap<String, Arc<Graph>>) -> Option<u32> {
        let Some(Playing::Retail { set, stream }) = &self.playing else { return None };
        Some(graphs.get(set.as_str())?.nodes.get(stream.node? as usize)?.beats)
    }

    /// Ends the playing track: the next call starts the following one.
    pub(crate) fn skip(&mut self) {
        self.playing = None;
    }

    /// Puts back the last `n` started tracks (decoded ahead but not heard yet), so they start again.
    pub(crate) fn back(&mut self, n: usize) {
        self.at = self.at.saturating_sub(n);
    }

    /// Adds tracks after the queue's last.
    pub(crate) fn append(&mut self, tracks: Vec<Track>) {
        let start = self.tracks.len();
        self.tracks.extend(tracks);
        self.order.extend(start..self.tracks.len());
    }

    /// Plays `track` now (the queue goes on after it).
    pub(crate) fn play_now(&mut self, track: Track, graphs: &HashMap<String, Arc<Graph>>) -> bool {
        self.start(track, graphs)
    }

    /// A replay starts or ends (retail `8249F718`): the playing soundtrack track moves to its replay section or back
    /// to the song (its entry again, as retail's 0x416D750). A music bank's track has no sections and plays on.
    pub(crate) fn set_replay(&mut self, graphs: &HashMap<String, Arc<Graph>>, on: bool) {
        if self.replay == on { return; }
        self.replay = on;
        if let Some(Playing::Retail { set, stream }) = self.playing.as_mut() {
            if set == SOUNDTRACK_SET {
                if let Some(g) = graphs.get(set.as_str()).filter(|g| replay_section(g)) {
                    stream.post(g, if on { SOUNDTRACK_REPLAY } else { SOUNDTRACK_PLAY });
                    self.opening = None;
                }
            }
        }
    }

    /// Sets a variable of the playing graph stream (by name); false without one.
    pub(crate) fn set_var(&mut self, graphs: &HashMap<String, Arc<Graph>>, name: &str, value: i32) -> bool {
        match self.playing.as_mut() {
            Some(Playing::Retail { set, stream }) => graphs.get(set.as_str()).is_some_and(|g| stream.set_var(g, name, value)),
            _ => false,
        }
    }

    /// Sets the playing graph stream's branch control value (property 1, 0..127; retail sub_82955758).
    pub(crate) fn set_control(&mut self, value: i32) {
        if let Some(Playing::Retail { stream, .. }) = self.playing.as_mut() {
            stream.control = value.clamp(0, 127);
        }
    }

    /// Posts an event (id24) to the playing graph stream; false without one or without that event.
    pub(crate) fn post(&mut self, graphs: &HashMap<String, Arc<Graph>>, event: u32) -> bool {
        match self.playing.as_mut() {
            Some(Playing::Retail { set, stream }) => graphs.get(set.as_str()).is_some_and(|g| stream.post(g, event)),
            _ => false,
        }
    }
}

/// A change to the music: the one way in for engine systems and mods (`sdk.music`). `owner` is a mod id: a mod's
/// queue and volume end with the mod (`ClearOwner`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MusicRequest {
    /// A playlist file (its banks relative to it), replacing the queue or added to it.
    /// `soundtrack`: also every disc soundtrack track; `shuffle`: overrides the playlist's.
    Playlist { owner: Option<String>, path: PathBuf, queue: bool, soundtrack: bool, shuffle: Option<bool> },
    /// The disc soundtrack: one track now (1-based) then the rest shuffled, or all shuffled.
    Soundtrack { owner: Option<String>, track: Option<u32> },
    Stop { owner: Option<String> },
    Skip,
    /// 0..2 on the engine's level; None: the engine's.
    Volume { owner: Option<String>, level: Option<f32> },
    Var { name: String, value: i32 },
    Post { event: u32 },
    ClearOwner(String),
    /// The music zones' queue (Interactive Mode, `music_zones::environment`): replaces the engine's queue, in order;
    /// `once` stops after it.
    Queue { tracks: Vec<Track>, once: bool },
    /// The playing graph's branch control value (the DJ world music's intensity).
    Control(i32),
    /// The engine's music fades to silence over the seconds (8295A4F0, curve 2 of 8295A380); the next start is at full
    /// volume again.
    FadeOut(f32),
    /// A one-shot sting over the music (a decoded overlay WAV) at its gain and the level its MixMap output has when it starts
    /// (8249F130). `sync`: it waits for the song's next beat ([`beat_delay`]).
    Overlay { file: PathBuf, mix: TrackMix, sync: bool },
    /// Plays the queue's track `index` (0-based) now; the queue goes on after it (the Music Player on a mod's queue).
    PlayIndex(usize),
    /// The queue tracks the player turned off (0-based; the Music Player on a mod's queue).
    SetOff(Vec<usize>),
    /// An FE screen's playlist over the Interactive Mode's zones (ask 677): `key` Some puts it in place of the queue
    /// (kept aside), None brings the kept queue back. Each playlist keeps its cursor and played history between visits
    /// and picks again on every entry (82499B68 with first-pick 1).
    MenuPlaylist { key: Option<String>, tracks: Vec<Track>, shuffle: bool },
}

/// Where a segment comes from: a retail set's bank, or a player's bank file.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Source {
    Set(String),
    File(PathBuf),
}

type Decoded = Arc<Mutex<Option<Result<Pcm, String>>>>;

/// The music under a menu that silences the game (82D15320 requests 3 and 4: linear, setup field 3265D5585CC4B8E5).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MenuFade {
    pub seconds: f32,
    left: f32,
}

impl Default for MenuFade {
    fn default() -> Self {
        Self { seconds: 0.6, left: 1.0 }
    }
}

impl MenuFade {
    /// False once the music is out.
    pub(crate) fn step(&mut self, out: bool, seconds: f32) -> bool {
        let by = if self.seconds > 0.0 { seconds / self.seconds } else { 1.0 };
        self.left = (self.left + if out { -by } else { by }).clamp(0.0, 1.0);
        !out || self.left > 0.0
    }

    pub(crate) fn gain(&self) -> f32 {
        self.left
    }
}

#[derive(Resource, Default)]
pub(crate) struct Music {
    /// Retail set -> its bank file.
    sets: HashMap<String, PathBuf>,
    graphs: HashMap<String, Arc<Graph>>,
    /// Bank file -> index (opened on first use).
    banks: HashMap<PathBuf, Arc<Bank>>,
    loaded: bool,
    pub(crate) sequencer: Option<Sequencer>,
    decoding: Option<(Source, u32, Decoded)>,
    /// Segments queued into the stream (diagnostics, tests).
    pub(crate) queued: u32,
    /// The stream id of the next queued segment, and the first segment of each track (announced when it plays).
    next_id: u32,
    decoding_track: Option<Track>,
    /// A track was started on request (picked in the Music Player): its first segment is announced even though the
    /// queue's current track was already set.
    announce: bool,
    marks: HashMap<u32, Track>,
    /// The mix of the track being decoded, the first segment of each queued mix, and the one heard now.
    decoding_mix: Option<TrackMix>,
    mixes: HashMap<u32, TrackMix>,
    heard_mix: Option<TrackMix>,
    /// Beats of the segment being decoded and of the queued ones (graph segments only).
    decoding_beats: Option<u32>,
    beats: HashMap<u32, u32>,
    /// Song ids by track number (menu tables), for the songs' gains.
    song_ids: Option<super::music_zones::EnumIds>,
    /// Requests to apply on the next frame (engine systems and mods).
    pub(crate) requests: Vec<MusicRequest>,
    /// The mod that set the queue (None: the engine's default).
    pub(crate) owner: Option<String>,
    /// A volume a mod set: (mod, 0..2).
    pub(crate) volume: Option<(String, f32)>,
    /// [`MusicRequest::FadeOut`]: seconds run and its length.
    fade: Option<(f32, f32)>,
    pub(crate) menu_fade: MenuFade,
    /// The track heard now.
    pub(crate) playing: Option<MusicTrackStarted>,
    /// `music_track_started` events for the mods (newest 64).
    pub(crate) events: Vec<serde_json::Value>,
    seed: u32,
    /// The Music Player's playlist (soundtrack track numbers; None = every track) and whether its mode plays the
    /// soundtrack at all (Ambient does not). docs/hails-additions/11-audio.md#music-player-screen
    pub(crate) soundtrack_playlist: Option<Vec<u32>>,
    pub(crate) soundtrack_off: bool,
    /// How near the place is whose music plays (the first Skate's zones).
    pub(crate) place_gain: Option<f32>,
    /// Overlay stings to start this frame.
    overlays: Vec<(PathBuf, TrackMix, bool)>,
    /// The FE screen playlist playing now (`MenuPlaylist`), the queue it replaced, and each playlist's queue between
    /// visits.
    menu_key: Option<String>,
    menu_saved: Option<Sequencer>,
    menu_queues: HashMap<String, Sequencer>,
}

/// A track became audible (its first segment started playing): the caption, mods' `sdk.music` events.
#[derive(Message, Clone, Debug)]
pub(crate) struct MusicTrackStarted {
    pub title: String,
    pub artist: String,
    /// A player's own bank (the caption shows only these).
    pub custom: bool,
}

/// A playlist's tracks resolved against its banks (missing ones skipped, logged).
pub(crate) fn playlist_tracks(path: &Path) -> Result<(Vec<Track>, bool), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let list: crate::music_playlist::Playlist = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut tracks = Vec::new();
    for entry in &list.tracks {
        if let Some(k) = entry.soundtrack {
            tracks.push(Track::Retail { set: SOUNDTRACK_SET.into(), track: k });
            continue;
        }
        let file = path.parent().unwrap_or(Path::new("")).join(&entry.bank);
        let bank = match crate::music_playlist::read_bank(&file) {
            Ok(b) => b,
            Err(e) => {
                warn!("AUDIO_MUSIC playlist {}: {e}", list.name);
                continue;
            }
        };
        match crate::music_playlist::resolve(path, entry, &bank).and_then(|(f, i)| bank.tracks.get(i).map(|t| (f, t.clone()))) {
            Some((f, t)) => tracks.push(Track::Bank { bank: f, first: t.first, count: t.count, name: t.name, artist: t.artist }),
            None => warn!("AUDIO_MUSIC playlist {}: track {:?} not in {}", list.name, entry.name, file.display()),
        }
    }
    Ok((tracks, list.shuffle))
}

impl Music {
    fn load(&mut self, library: &super::Library) {
        self.loaded = true;
        if std::env::var("SKATE_MUSIC").is_ok_and(|v| v == "0") {
            info!("AUDIO_MUSIC off (SKATE_MUSIC=0)");
            return;
        }
        for set in library.music_sets() {
            if let Some(bank) = library.music_bank(&set) {
                self.sets.insert(set.clone(), bank);
            }
            if let Some(path) = library.music_graph(&set) {
                match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| Graph::parse(&b)) {
                    Ok(g) => {
                        self.graphs.insert(set.clone(), Arc::new(g));
                    }
                    Err(e) => warn!("AUDIO_MUSIC graph {set}: {e}"),
                }
            }
        }
        self.seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u32);
        if let Some(path) = std::env::var_os("SKATE_MUSIC_PLAYLIST") {
            self.requests.insert(0, MusicRequest::Playlist { owner: None, path: path.into(), queue: false, soundtrack: false, shuffle: None });
            return;
        }
        self.sequencer = self.soundtrack();
    }

    /// Every disc soundtrack track (none without the soundtrack graph).
    fn soundtrack_tracks(&self) -> Vec<Track> {
        let count = self.soundtrack_count();
        (1..=count)
            .filter(|k| self.soundtrack_playlist.as_ref().is_none_or(|list| list.contains(k)))
            .map(|k| Track::Retail { set: SOUNDTRACK_SET.into(), track: k })
            .collect()
    }

    /// The disc soundtrack's track count (0 before the music loads or without the soundtrack graph).
    pub(crate) fn soundtrack_count(&self) -> u32 {
        self.graphs.get(SOUNDTRACK_SET).map_or(0, |g| g.entries(1).len() as u32)
    }

    /// The soundtrack track that started last (the Music Player's playing song).
    pub(crate) fn soundtrack_playing(&self) -> Option<u32> {
        match self.sequencer.as_ref()?.current.as_ref()? {
            Track::Retail { set, track } if set == SOUNDTRACK_SET => Some(*track),
            _ => None,
        }
    }

    /// A mod's queue (it set the music): [artist, title, where it is from] per queue track, the Music Player's rows.
    pub(crate) fn mod_songs(&self) -> Option<Vec<[String; 3]>> {
        let owner = self.owner.as_ref()?;
        let seq = self.sequencer.as_ref()?;
        Some(seq.tracks.iter().map(|t| match t {
            Track::Bank { name, artist, .. } => [artist.clone(), name.clone(), owner.clone()],
            Track::Retail { track, .. } => [String::new(), format!("Soundtrack song {track}"), "Skate 3".into()],
            Track::Graph { var, value, .. } => [String::new(), format!("{var} {value}"), "Skate 3".into()],
        }).collect())
    }

    /// The mod queue's playing track (1-based) and the ones the player turned off (1-based).
    pub(crate) fn mod_state(&self) -> (Option<u32>, Vec<u32>) {
        let Some(seq) = self.sequencer.as_ref().filter(|_| self.owner.is_some()) else { return (None, Vec::new()) };
        let playing = seq.current.as_ref().and_then(|c| seq.tracks.iter().position(|t| t == c)).map(|i| i as u32 + 1);
        (playing, seq.off.iter().map(|i| *i as u32 + 1).collect())
    }

    /// An FE screen's playlist plays over the zones (the menu's music stays audible while the game is paused).
    pub(crate) fn menu_playing(&self) -> bool {
        self.menu_key.is_some()
    }

    pub(crate) fn is_loaded(&self) -> bool {
        self.loaded
    }

    /// A play-once queue (a DJ piece) has played out, or nothing is queued.
    pub(crate) fn queue_done(&self) -> bool {
        self.sequencer.as_ref().is_none_or(|s| s.once && s.playing.is_none() && s.at >= s.order.len())
    }

    /// The engine's default queue: every soundtrack track, shuffled (None without the soundtrack graph).
    fn soundtrack(&mut self) -> Option<Sequencer> {
        if self.soundtrack_off || !self.graphs.contains_key(SOUNDTRACK_SET) {
            return None;
        }
        let tracks = self.soundtrack_tracks();
        let count = tracks.len();
        self.seed = self.seed.wrapping_mul(747_796_405).wrapping_add(1);
        info!("AUDIO_MUSIC soundtrack: {count} tracks, shuffled");
        Some(Sequencer::new(tracks, true, self.seed))
    }

    /// The fade's gain after `seconds` more; a restart ends it.
    fn fade_gain(&mut self, restart: bool, seconds: f32) -> f32 {
        if restart {
            self.fade = None;
        }
        self.fade.as_mut().map_or(1.0, |(at, length)| {
            *at += seconds;
            let t = if *length > 0.0 { (*at / *length).min(1.0) } else { 1.0 };
            1.0 - t * t
        })
    }

    /// Applies the queued requests; true when the stream must start over (a new queue, a skip, a stop).
    fn apply(&mut self) -> bool {
        let mut restart = false;
        for request in std::mem::take(&mut self.requests) {
            // Anything else that sets the queue ends an FE screen's playlist without bringing the kept queue back.
            if matches!(request, MusicRequest::Playlist { queue: false, .. } | MusicRequest::Soundtrack { .. } | MusicRequest::Stop { .. } | MusicRequest::Queue { .. }) {
                self.menu_key = None;
                self.menu_saved = None;
            }
            match request {
                MusicRequest::Playlist { owner, path, queue, soundtrack, shuffle: shuffle_override } => match playlist_tracks(&path) {
                    Ok((mut tracks, shuffle)) => {
                        let shuffle = shuffle_override.unwrap_or(shuffle);
                        if soundtrack {
                            tracks.extend(self.soundtrack_tracks());
                        }
                        info!("AUDIO_MUSIC playlist {}: {} tracks{}", path.display(), tracks.len(), if queue { " queued" } else { "" });
                        match (queue, self.sequencer.as_mut()) {
                            (true, Some(seq)) => seq.append(tracks),
                            _ => {
                                self.seed = self.seed.wrapping_add(1);
                                self.sequencer = Some(Sequencer::new(tracks, shuffle, self.seed));
                                restart = true;
                            }
                        }
                        self.owner = owner;
                    }
                    Err(e) => warn!("AUDIO_MUSIC {e}"),
                },
                MusicRequest::Soundtrack { owner, track } => {
                    let graphs = self.graphs.clone();
                    self.sequencer = self.soundtrack();
                    if let (Some(k), Some(seq)) = (track, self.sequencer.as_mut()) {
                        seq.play_now(Track::Retail { set: SOUNDTRACK_SET.into(), track: k }, &graphs);
                        self.announce = true;
                    }
                    self.owner = owner;
                    restart = true;
                }
                MusicRequest::Stop { owner } => {
                    self.sequencer = None;
                    self.owner = owner;
                    restart = true;
                }
                MusicRequest::Skip => {
                    // Tracks already decoded ahead are not heard yet: the skip goes to the one after the heard track.
                    let unheard = self.marks.len() + usize::from(self.decoding_track.is_some());
                    let unheard = if self.playing.is_none() { unheard.saturating_sub(1) } else { unheard };
                    if let Some(seq) = self.sequencer.as_mut() {
                        seq.back(unheard);
                        seq.skip();
                    }
                    restart = true;
                }
                MusicRequest::Volume { owner, level } => {
                    self.volume = owner.zip(level);
                }
                MusicRequest::Var { name, value } => {
                    let graphs = self.graphs.clone();
                    if !self.sequencer.as_mut().is_some_and(|s| s.set_var(&graphs, &name, value)) {
                        warn!("AUDIO_MUSIC no playing graph has variable {name:?}");
                    }
                }
                MusicRequest::Post { event } => {
                    let graphs = self.graphs.clone();
                    if !self.sequencer.as_mut().is_some_and(|s| s.post(&graphs, event)) {
                        warn!("AUDIO_MUSIC no playing graph has event {event:#x}");
                    }
                }
                MusicRequest::Queue { tracks, once } => {
                    self.seed = self.seed.wrapping_add(1);
                    let mut seq = Sequencer::new(tracks, false, self.seed);
                    seq.once = once;
                    self.sequencer = Some(seq);
                    self.owner = None;
                    restart = true;
                }
                MusicRequest::Overlay { file, mix, sync } => self.overlays.push((file, mix, sync)),
                MusicRequest::PlayIndex(index) => {
                    let graphs = self.graphs.clone();
                    let started = self.sequencer.as_mut().and_then(|seq| {
                        let track = seq.tracks.get(index).cloned()?;
                        seq.play_now(track, &graphs).then_some(())
                    });
                    info!("AUDIO_MUSIC play queue track {} now: {}", index + 1, if started.is_some() { "started" } else { "not found" });
                    if started.is_some() {
                        self.announce = true;
                        restart = true;
                    }
                }
                MusicRequest::SetOff(off) => {
                    if let Some(seq) = self.sequencer.as_mut() {
                        seq.off = off;
                    }
                }
                MusicRequest::MenuPlaylist { key, tracks, shuffle } => {
                    // The playlist being left keeps its cursor and history; the queue it replaced comes back.
                    if let Some(active) = self.menu_key.take() {
                        if let Some(seq) = self.sequencer.take() {
                            self.menu_queues.insert(active, seq);
                        }
                        self.sequencer = self.menu_saved.take();
                    }
                    if let Some(key) = key {
                        self.menu_saved = self.sequencer.take();
                        let mut seq = match self.menu_queues.remove(&key) {
                            Some(seq) => seq,
                            None => {
                                self.seed = self.seed.wrapping_add(1);
                                Sequencer::new(tracks, shuffle, self.seed)
                            }
                        };
                        // Every entry picks a song again (retail's first pick), continuing the playlist's cycle.
                        seq.skip();
                        self.sequencer = Some(seq);
                        self.menu_key = Some(key);
                    }
                    restart = true;
                }
                MusicRequest::Control(value) => {
                    if let Some(seq) = self.sequencer.as_mut() {
                        seq.set_control(value);
                    }
                }
                MusicRequest::FadeOut(seconds) => {
                    if self.owner.is_none() {
                        self.fade = Some((0.0, seconds));
                    }
                }
                MusicRequest::ClearOwner(id) => {
                    if self.owner.as_deref() == Some(id.as_str()) {
                        self.owner = None;
                        self.sequencer = self.soundtrack();
                        restart = true;
                    }
                    if self.volume.as_ref().is_some_and(|(o, _)| *o == id) {
                        self.volume = None;
                    }
                }
            }
        }
        if restart {
            self.decoding = None;
            self.decoding_track = None;
            self.marks.clear();
            self.mixes.clear();
            self.beats.clear();
            self.playing = None;
        }
        restart
    }

    fn bank(&mut self, source: &Source) -> Option<(PathBuf, Arc<Bank>)> {
        let path = match source {
            Source::Set(s) => self.sets.get(s)?.clone(),
            Source::File(p) => p.clone(),
        };
        if let Some(b) = self.banks.get(&path) {
            return Some((path, b.clone()));
        }
        match crate::music_playlist::read_bank(&path) {
            Ok(b) => {
                let b = Arc::new(b);
                self.banks.insert(path.clone(), b.clone());
                Some((path, b))
            }
            Err(e) => {
                warn!("AUDIO_MUSIC {e}");
                None
            }
        }
    }

    fn start_decode(&mut self, song_gain: impl Fn(i32) -> f32) {
        let graphs = self.graphs.clone();
        let before = self.sequencer.as_ref().and_then(|s| s.current.clone());
        let Some((source, index)) = self.sequencer.as_mut().and_then(|s| s.next(&graphs)) else { return };
        let now = self.sequencer.as_ref().and_then(|s| s.current.clone());
        self.decoding_beats = self.sequencer.as_ref().and_then(|s| s.beats(&graphs));
        self.decoding_mix = now.as_ref().map(|t| t.mix(song_gain));
        // A track that just started: its first segment is this one.
        self.decoding_track = if now != before || std::mem::take(&mut self.announce) { now } else { None };
        let Some((path, bank)) = self.bank(&source) else { return };
        let cell: Decoded = Arc::new(Mutex::new(None));
        let result = cell.clone();
        let spawned = std::thread::Builder::new().name("music-decode".into()).spawn(move || {
            let pcm = std::fs::File::open(&path).map_err(|e| e.to_string()).and_then(|mut f| bank.decode(&mut f, index as usize));
            if let Ok(mut r) = result.lock() {
                *r = Some(pcm);
            }
        });
        if spawned.is_ok() {
            self.decoding = Some((source, index, cell));
        }
    }
}

/// How long a race sting waits, in ms: until the song's next beat, or the segment's end when it gives no beats; at once
/// when that is 2 seconds or more (8295DFD0, 8249F130).
fn beat_delay(length: u32, left: u32, beats: u32) -> u32 {
    let beat = length / beats.max(1);
    if beat == 0 { return 0; }
    Some((left + 1) % beat).filter(|ms| *ms < 2000).unwrap_or(0)
}

pub(super) fn frame(mut music: ResMut<Music>, native: Option<Res<Native>>, library: Option<Res<super::Library>>,
                    settings: Option<Res<super::AudioSettings>>, mut started: MessageWriter<MusicTrackStarted>,
                    replay: Option<Res<crate::replay::Replay>>, config: Res<crate::config::Config>, time: Res<Time>) {
    let (Some(native), Some(library)) = (native, library) else { return };
    let in_replay = replay.is_some_and(|r| r.active);
    if music.sequencer.as_ref().is_some_and(|s| s.replay != in_replay) {
        let graphs = music.graphs.clone();
        if let Some(s) = music.sequencer.as_mut() { s.set_replay(&graphs, in_replay); }
    }
    if !music.loaded {
        music.load(&library);
    }
    let restart = music.apply();
    let fade = music.fade_gain(restart, time.delta_secs()) * music.menu_fade.gain() * music.place_gain.unwrap_or(1.0);
    let ready = music.decoding.as_ref().and_then(|(_, _, cell)| cell.lock().ok().and_then(|mut c| c.take()));
    let Ok(mut rt) = super::timing::lock(&native.shared, &super::timing::GAME_LOCK) else { return };
    if restart {
        rt.music.clear();
    }
    let level_of = |mix: Option<TrackMix>| match (&native.mixmap, mix) {
        (Some(m), Some(mix)) => m.level(skate_audio::mixmap::keys::MUSIC, mix.output as usize) as f32 / 32767.0,
        _ => MUSIC_LEVEL * settings.as_ref().map_or(1.0, |s| s.retail_volume(super::RetailVolume::Music)),
    };
    let to_beat = rt.music.heard().and_then(|(id, length, left)| Some(beat_delay(length, left, *music.beats.get(&id)?)));
    for (file, mix, sync) in std::mem::take(&mut music.overlays) {
        match std::fs::read(&file).map_err(|e| e.to_string()).and_then(|b| skate_audio::music::bank::wav16(&b)) {
            Ok(seg) => {
                let channels = seg.channels.max(1) as usize;
                let planar = (0..channels)
                    .map(|c| seg.samples.iter().skip(c).step_by(channels).map(|&s| f32::from(s) / 32768.0).collect())
                    .collect();
                rt.music.overlay(Pcm { rate: seg.rate, channels: planar }, mix.gain * level_of(Some(mix)).max(0.0), to_beat.filter(|_| sync).unwrap_or(0));
            }
            Err(e) => warn!("AUDIO_MUSIC overlay {}: {e}", file.display()),
        }
    }
    let mod_volume = music.volume.as_ref().map_or(1.0, |v| v.1);
    // 824A0118, 824A0040: the MixMap output of the music heard (the Music option and the ducks are in it).
    let level = level_of(music.heard_mix);
    rt.music.gain = (level * mod_volume * fade).max(0.0);
    rt.music.sting_gain = (mod_volume * fade).max(0.0);
    if let Some(result) = ready {
        let (source, index, _) = music.decoding.take().expect("ready implies decoding");
        let id = music.next_id;
        music.next_id = music.next_id.wrapping_add(1);
        let mix = music.decoding_mix.take();
        if let Some(beats) = music.decoding_beats.take() {
            music.beats.insert(id, beats);
        }
        let gain = mix.map_or(1.0, |m| m.gain);
        let scaled = result.map(|mut pcm| {
            if gain != 1.0 {
                pcm.channels.iter_mut().flatten().for_each(|s| *s *= gain);
            }
            pcm
        });
        match scaled.and_then(|pcm| rt.music.push(id, pcm)) {
            Ok(()) => {
                music.queued += 1;
                if let Some(mix) = mix {
                    music.mixes.insert(id, mix);
                    if music.heard_mix.is_none() {
                        music.heard_mix = Some(mix);
                    }
                }
                if let Some(track) = music.decoding_track.take() {
                    music.marks.insert(id, track);
                }
            }
            Err(e) => warn!("AUDIO_MUSIC {source:?} segment {index}: {e}"),
        }
    }
    for id in rt.music.take_started() {
        music.beats.retain(|&k, _| k >= id);
        if let Some(mix) = music.mixes.remove(&id) {
            music.heard_mix = Some(mix);
        }
        if let Some(track) = music.marks.remove(&id) {
            let (title, artist, custom) = match &track {
                Track::Bank { name, artist, .. } => (name.clone(), artist.clone(), true),
                Track::Retail { set, track } => (format!("{set} {track}"), String::new(), false),
                Track::Graph { set, var, value, .. } => (format!("{set} {var}={value}"), String::new(), false),
            };
            info!("AUDIO_MUSIC playing {title:?} by {artist:?}");
            if music.events.len() >= 64 {
                music.events.remove(0);
            }
            music.events.push(serde_json::json!({"name": "music_track_started", "title": title, "artist": artist, "custom": custom}));
            let event = MusicTrackStarted { title, artist, custom };
            music.playing = Some(event.clone());
            started.write(event);
        }
    }
    let ahead = rt.music.queued_seconds();
    drop(rt);
    let game = matches!(music.sequencer.as_ref().and_then(|s| s.current.as_ref()), Some(Track::Graph { set, .. }) if set == super::music_zones::GAME_SET);
    if music.decoding.is_none() && ahead < library.music_lookahead(game) && music.sequencer.is_some() {
        let ids = music.song_ids.get_or_insert_with(|| super::music_zones::enum_ids(&config.asset_root)).clone();
        music.start_decode(|k| library.music_zones().song_gain(&ids, k));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_of_track_has_its_output_and_gain() {
        let gain = |k: i32| if k == 2 { 0.7 } else { 1.0 };
        let retail = |k| Track::Retail { set: SOUNDTRACK_SET.into(), track: k };
        assert_eq!(retail(2).mix(gain), TrackMix { output: output::MUSIC_PLAYER, gain: 0.7 });
        assert_eq!(bank("a", 0).mix(gain), TrackMix { output: output::MUSIC_PLAYER, gain: 1.0 });
        let mix = TrackMix { output: output::DJ_ZONE, gain: 1.8 };
        assert_eq!(Track::Graph { set: "world".into(), var: "dj".into(), value: 2, play: 1, mix }.mix(gain), mix);
    }
    use skate_audio::music::pathfinder::format::{Action, Branch, Event, Kind, Node, Operand};

    fn bank(name: &str, first: u32) -> Track {
        Track::Bank { bank: PathBuf::from("mine.bank"), first, count: 1, name: name.into(), artist: "Band".into() }
    }

    #[test]
    fn a_race_sting_waits_for_the_next_beat() {
        assert_eq!(beat_delay(1600, 1000, 4), 201, "400 ms beats");
        assert_eq!(beat_delay(1600, 1599, 4), 0, "on the beat");
        assert_eq!(beat_delay(1600, 700, 0), 701, "no beats: the segment's end");
        assert_eq!(beat_delay(9504, 9000, 0), 0, "too far off: at once");
        assert_eq!(beat_delay(0, 0, 4), 0);
    }

    /// Ask 677: an FE screen's playlist replaces the zones' queue, the zones' queue comes back after, and the playlist
    /// continues its cycle on the next visit; a stop ends it without bringing a queue back.
    #[test]
    fn an_fe_screen_playlist_plays_over_the_zones_and_gives_them_back() {
        let graphs = HashMap::new();
        let mut m = Music { loaded: true, ..Default::default() };
        m.sequencer = Some(Sequencer::new(vec![bank("zone", 0)], false, 1));
        m.requests.push(MusicRequest::MenuPlaylist { key: Some("E7".into()), tracks: vec![bank("A", 0), bank("B", 1)], shuffle: true });
        assert!(m.apply());
        assert!(m.menu_playing());
        let first = m.sequencer.as_mut().unwrap().next(&graphs);
        m.requests.push(MusicRequest::MenuPlaylist { key: None, tracks: Vec::new(), shuffle: false });
        assert!(m.apply());
        assert!(!m.menu_playing());
        assert_eq!(m.sequencer.as_ref().unwrap().tracks, vec![bank("zone", 0)], "the zones' queue is back");
        m.requests.push(MusicRequest::MenuPlaylist { key: Some("E7".into()), tracks: Vec::new(), shuffle: true });
        m.apply();
        assert_eq!(m.sequencer.as_ref().unwrap().tracks.len(), 2, "the playlist is kept between visits");
        assert_ne!(m.sequencer.as_mut().unwrap().next(&graphs), first, "a new pick, the cycle continues");
        m.requests.push(MusicRequest::Stop { owner: None });
        m.apply();
        assert!(!m.menu_playing() && m.sequencer.is_none(), "a stop ends it without bringing a queue back");
    }

    /// Ask 675: songs the player turned off in the Music Player are skipped while one stays on; a pick plays at once.
    #[test]
    fn turned_off_songs_are_skipped_and_a_picked_song_plays_now() {
        let graphs = HashMap::new();
        let mut seq = Sequencer::new(vec![bank("A", 0), bank("B", 1), bank("C", 2)], false, 1);
        seq.off = vec![1];
        let heard: Vec<u32> = (0..6).filter_map(|_| seq.next(&graphs).map(|(_, s)| s)).collect();
        assert_eq!(heard, vec![0, 2, 0, 2, 0, 2]);
        seq.off = vec![0, 1, 2];
        assert!(seq.next(&graphs).is_some(), "with every song off the queue still plays");
        let mut music = Music { owner: Some("stream-safe-music".into()), sequencer: Some(Sequencer::new(vec![bank("A", 0), bank("B", 1)], false, 1)), ..Default::default() };
        let songs = music.mod_songs().unwrap();
        assert_eq!(songs[1], ["Band".to_string(), "B".to_string(), "stream-safe-music".to_string()]);
        music.requests.push(MusicRequest::PlayIndex(1));
        music.requests.push(MusicRequest::SetOff(vec![0]));
        assert!(music.apply());
        assert_eq!(music.mod_state(), (Some(2), vec![1]));
        music.owner = None;
        assert!(music.mod_songs().is_none(), "the soundtrack is not a mod queue");
    }

    /// A soundtrack graph of two tracks (entry -> two segments -> stop), its play event as the disc's.
    fn soundtrack() -> HashMap<String, Arc<Graph>> {
        let node = |kind, target| Node { kind, section: 1, loops: 0, random: false, beats: 0, owner: 0,
            branches: vec![Branch { lo: 0, hi: 127, target }] };
        let g = Graph {
            slot: 2,
            nodes: vec![node(Kind::Entry, Some(1)), node(Kind::Audio(1), Some(2)), node(Kind::Audio(2), None),
                node(Kind::Entry, Some(4)), node(Kind::Audio(3), Some(5)), node(Kind::Audio(4), None)],
            events: vec![Event { id: SOUNDTRACK_PLAY, actions: vec![
                Action::Goto { node: Operand::Var(0), section: Some(Operand::Const(1)), cut: false }] }],
            vars: vec![(SOUNDTRACK_VAR.into(), 0)],
            durations: vec![9500; 4],
        };
        HashMap::from([(SOUNDTRACK_SET.to_owned(), Arc::new(g))])
    }

    /// Retail `8249F718`: a replay moves the playing soundtrack track to its replay section, the end of the replay
    /// back to the song; a track that starts during a replay starts in the replay section.
    #[test]
    fn a_replay_plays_the_soundtracks_replay_section_and_back() {
        let mut graphs = soundtrack();
        let g = Arc::get_mut(graphs.get_mut(SOUNDTRACK_SET).expect("set")).expect("one owner");
        let n = g.nodes.len();
        g.nodes.push(Node { kind: Kind::Entry, section: 2, loops: 0, random: false, beats: 0, owner: 0, branches: vec![Branch { lo: 0, hi: 127, target: Some((n + 1) as _) }] });
        g.nodes.push(Node { kind: Kind::Audio(7), section: 2, loops: 0, random: false, beats: 0, owner: 0, branches: vec![Branch { lo: 0, hi: 127, target: None }] });
        g.events.push(Event { id: SOUNDTRACK_REPLAY, actions: vec![Action::Goto { node: Operand::Var(0), section: Some(Operand::Const(2)), cut: false }] });
        let set = |seg| Some((Source::Set(SOUNDTRACK_SET.into()), seg));
        let mut s = Sequencer::new(vec![Track::Retail { set: SOUNDTRACK_SET.into(), track: 1 }], false, 1);
        let song = s.next(&graphs);
        s.set_replay(&graphs, true);
        assert_eq!(s.next(&graphs), set(6), "replay section");
        s.set_replay(&graphs, false);
        assert_eq!(s.next(&graphs), song, "back to the song");
        let mut s = Sequencer::new(vec![Track::Retail { set: SOUNDTRACK_SET.into(), track: 1 }], false, 1);
        s.set_replay(&graphs, true);
        assert_eq!(s.next(&graphs), set(6), "started during a replay");
    }

    #[test]
    fn a_song_that_leads_back_to_its_start_ends_there_and_plays_on_in_a_replay() {
        let mut graphs = soundtrack();
        // The first song's last segment goes back to its first.
        Arc::get_mut(graphs.get_mut(SOUNDTRACK_SET).expect("set")).expect("one owner").nodes[2].branches[0].target = Some(1);
        let tracks = [1, 2].map(|track| Track::Retail { set: SOUNDTRACK_SET.into(), track }).to_vec();
        let mut s = Sequencer::new(tracks, false, 1);
        let mut heard: Vec<u32> = (0..2).filter_map(|_| s.next(&graphs)).map(|(_, seg)| seg).collect();
        s.set_replay(&graphs, true);
        s.set_replay(&graphs, false);
        heard.extend((0..3).filter_map(|_| s.next(&graphs)).map(|(_, seg)| seg));
        assert_eq!(heard, [0, 1, 2, 3, 0]);
    }

    #[test]
    fn retail_and_bank_tracks_play_in_queue_order_and_the_queue_repeats() {
        let graphs = soundtrack();
        let tracks = vec![
            Track::Retail { set: SOUNDTRACK_SET.into(), track: 2 },
            Track::Bank { bank: "mine.bank".into(), first: 3, count: 2, name: "Mine".into(), artist: String::new() },
        ];
        let mut s = Sequencer::new(tracks, false, 1);
        let set = |seg| Some((Source::Set(SOUNDTRACK_SET.into()), seg));
        let file = |seg| Some((Source::File("mine.bank".into()), seg));
        let walk: Vec<_> = (0..6).map(|_| s.next(&graphs)).collect();
        assert_eq!(walk, [set(2), set(3), file(3), file(4), set(2), set(3)]);
    }

    #[test]
    fn a_menu_fades_the_music_out_and_back_in() {
        let mut f = MenuFade::default();
        assert!(f.step(true, 0.3), "still heard");
        assert!((f.gain() - 0.5).abs() < 1e-6);
        assert!(f.step(false, 0.15), "closed halfway: it comes back from there");
        assert!((f.gain() - 0.75).abs() < 1e-6);
        assert!(!f.step(true, 5.0));
        assert_eq!(f.gain(), 0.0);
        assert!(f.step(false, 0.6));
        assert_eq!(f.gain(), 1.0);
        let mut f = MenuFade { seconds: 0.0, ..Default::default() };
        assert!(!f.step(true, 0.0), "no time: cut");
    }

    #[test]
    fn a_fade_out_ends_silent_and_the_next_start_is_at_full_volume() {
        let mut m = Music { graphs: soundtrack(), loaded: true, ..Default::default() };
        m.requests.push(MusicRequest::FadeOut(3.0));
        let restart = m.apply();
        assert!(!restart);
        assert_eq!(m.fade_gain(restart, 1.5), 0.75);
        assert_eq!(m.fade_gain(false, 2.0), 0.0);
        assert_eq!(m.fade_gain(false, 60.0), 0.0, "stays silent");
        m.requests.push(MusicRequest::Stop { owner: None });
        let restart = m.apply();
        assert_eq!(m.fade_gain(restart, 0.1), 1.0);
        m.owner = Some("mod_a".into());
        m.requests.push(MusicRequest::FadeOut(3.0));
        let restart = m.apply();
        assert_eq!(m.fade_gain(restart, 3.0), 1.0, "a mod's music is its own");
    }

    #[test]
    fn requests_replace_the_queue_and_a_mods_queue_and_volume_end_with_it() {
        let mut m = Music { graphs: soundtrack(), loaded: true, ..Default::default() };
        m.sequencer = m.soundtrack();
        let dir = std::env::temp_dir().join(format!("skate-music-req-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let tracks = [skate_audio::music::bank::Track { first: 0, count: 1, name: "Mine".into(), artist: "Me".into() }];
        let mut f = std::io::BufWriter::new(std::fs::File::create(dir.join("mine.bank")).unwrap());
        skate_audio::music::bank::write_bank(&mut f, 1, [Ok(skate_audio::music::bank::Segment { rate: 8000, channels: 1, samples: vec![0; 800] })], &tracks).unwrap();
        drop(f);
        let mut list = crate::music_playlist::from_banks(&dir.join("p.json"), "P", false, &[dir.join("mine.bank")]).unwrap();
        list.tracks.push(crate::music_playlist::Entry { bank: String::new(), soundtrack: Some(2), track: 0, name: String::new(), artist: String::new() });
        std::fs::write(dir.join("p.json"), serde_json::to_string(&list).unwrap()).unwrap();
        m.requests.push(MusicRequest::Playlist { owner: Some("mod_a".into()), path: dir.join("p.json"), queue: false, soundtrack: false, shuffle: None });
        m.requests.push(MusicRequest::Volume { owner: Some("mod_a".into()), level: Some(0.5) });
        assert!(m.apply(), "a new queue restarts the stream");
        assert_eq!((m.owner.as_deref(), m.volume.clone()), (Some("mod_a"), Some(("mod_a".into(), 0.5))));
        let graphs = m.graphs.clone();
        assert_eq!(m.sequencer.as_ref().unwrap().tracks[1], Track::Retail { set: SOUNDTRACK_SET.into(), track: 2 }, "a soundtrack entry mixes in");
        assert!(matches!(m.sequencer.as_mut().unwrap().next(&graphs), Some((Source::File(_), 0))));
        m.requests.push(MusicRequest::ClearOwner("mod_b".into()));
        assert!(!m.apply() && m.owner.is_some(), "another mod's end changes nothing");
        m.requests.push(MusicRequest::ClearOwner("mod_a".into()));
        assert!(m.apply());
        assert_eq!((m.owner.clone(), m.volume.clone()), (None, None));
        assert!(matches!(m.sequencer.as_mut().unwrap().next(&graphs), Some((Source::Set(_), _))), "back to the soundtrack");
        m.requests.push(MusicRequest::Stop { owner: Some("mod_a".into()) });
        m.apply();
        assert!(m.sequencer.is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_playlist_can_add_the_soundtrack_and_override_its_shuffle() {
        let mut m = Music { graphs: soundtrack(), loaded: true, ..Default::default() };
        let dir = std::env::temp_dir().join(format!("skate-music-mix-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let list = crate::music_playlist::Playlist { schema: 1, name: "P".into(), shuffle: false, tracks: Vec::new() };
        std::fs::write(dir.join("p.json"), serde_json::to_string(&list).unwrap()).unwrap();
        m.requests.push(MusicRequest::Playlist { owner: Some("mod_a".into()), path: dir.join("p.json"), queue: false, soundtrack: true, shuffle: Some(true) });
        assert!(m.apply());
        let seq = m.sequencer.as_ref().unwrap();
        assert_eq!((seq.tracks.len(), seq.shuffle), (2, true), "both soundtrack tracks, shuffled by the override");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_skip_goes_to_the_track_after_the_heard_one_not_after_the_one_decoded_ahead() {
        let graphs = soundtrack();
        let tracks: Vec<Track> = (0..3).map(|i| Track::Bank { bank: format!("{i}.bank").into(), first: 0, count: 1, name: String::new(), artist: String::new() }).collect();
        let mut m = Music { graphs: graphs.clone(), loaded: true, ..Default::default() };
        m.sequencer = Some(Sequencer::new(tracks, false, 1));
        let seq = m.sequencer.as_mut().unwrap();
        assert_eq!(seq.next(&graphs), Some((Source::File("0.bank".into()), 0)));
        assert_eq!(seq.next(&graphs), Some((Source::File("1.bank".into()), 0)), "track 1 decoded ahead");
        m.playing = Some(MusicTrackStarted { title: "0".into(), artist: String::new(), custom: true });
        m.marks.insert(7, m.sequencer.as_ref().unwrap().current.clone().unwrap());
        m.requests.push(MusicRequest::Skip);
        assert!(m.apply());
        assert_eq!(m.sequencer.as_mut().unwrap().next(&graphs), Some((Source::File("1.bank".into()), 0)));
    }

    #[test]
    fn shuffle_plays_every_track_once_per_pass_and_skip_moves_on() {
        let graphs = soundtrack();
        let tracks: Vec<Track> = (0..5).map(|i| Track::Bank { bank: format!("{i}.bank").into(), first: 0, count: 1, name: String::new(), artist: String::new() }).collect();
        let mut s = Sequencer::new(tracks, true, 7);
        let mut pass: Vec<_> = (0..5).filter_map(|_| s.next(&graphs)).map(|(src, _)| src).collect();
        pass.sort_by_key(|p| format!("{p:?}"));
        pass.dedup();
        assert_eq!(pass.len(), 5, "each track once");
        let mut s = Sequencer::new(vec![Track::Retail { set: SOUNDTRACK_SET.into(), track: 1 }], false, 1);
        assert_eq!(s.next(&graphs).map(|x| x.1), Some(0));
        s.skip();
        assert_eq!(s.next(&graphs).map(|x| x.1), Some(0), "restarts the only track");
        assert!(Sequencer::new(Vec::new(), true, 1).next(&graphs).is_none());
    }
}
