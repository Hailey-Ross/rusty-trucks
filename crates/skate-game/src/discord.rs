//! The player's Discord status while the game runs (not retail): docs/hails-additions/62-discord-status.md.
use bevy::prelude::*;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The Discord application, by its public id; its name shows after "Playing". Empty = no status.
const APPLICATION: &str = "1588267557901697198";
const IMAGE: &str = "rustytrucks";
const GITHUB: &str = "https://github.com/Hailey-Ross/rusty-trucks";
const RELEASES: &str = "https://github.com/Hailey-Ross/rusty-trucks/releases";
/// Between two tries to reach Discord, and between two updates (Discord drops faster ones).
const RETRY: Duration = Duration::from_secs(15);
/// An unchanged status is sent again this often, which also finds out that Discord was closed.
const REFRESH: Duration = Duration::from_secs(60);
const ANSWER: Duration = Duration::from_secs(5);
const LARGEST_FRAME: usize = 1 << 20;

/// The two lines under the game's name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Lines {
    pub details: String,
    pub state: String,
}

/// Discord refuses lines under 2 characters or over 128.
fn line(text: &str) -> Option<String> {
    let text: String = text.trim().chars().take(128).collect();
    (text.chars().count() >= 2).then_some(text)
}

fn activity(lines: Option<&Lines>, started: u64, nonce: u64) -> Value {
    let activity = lines.map(|l| {
        let mut a = json!({
            "timestamps": { "start": started },
            "assets": { "large_image": IMAGE, "large_text": "Rusty Trucks", "large_url": GITHUB },
            "buttons": [
                { "label": "GitHub", "url": GITHUB },
                { "label": "Download", "url": RELEASES },
            ],
        });
        for (key, text) in [("details", &l.details), ("state", &l.state)] {
            if let Some(text) = line(text) {
                a[key] = text.into();
            }
        }
        a
    });
    json!({ "cmd": "SET_ACTIVITY", "nonce": nonce.to_string(), "args": { "pid": std::process::id(), "activity": activity } })
}

fn frame(op: u32, body: &Value) -> Vec<u8> {
    let body = body.to_string();
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend(op.to_le_bytes());
    out.extend((body.len() as u32).to_le_bytes());
    out.extend(body.as_bytes());
    out
}

#[cfg(windows)]
mod pipe {
    use std::os::windows::io::AsRawHandle;
    pub type Pipe = std::fs::File;
    pub fn open() -> impl Iterator<Item = Pipe> {
        (0..10).filter_map(|i| std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{i}")).ok())
    }
    /// Bytes waiting to be read; an error = the other side is gone.
    pub fn waiting(pipe: &Pipe) -> std::io::Result<usize> {
        let mut bytes = 0;
        let handle = windows::Win32::Foundation::HANDLE(pipe.as_raw_handle());
        // SAFETY: the handle is the open pipe's and `bytes` outlives the call.
        unsafe { windows::Win32::System::Pipes::PeekNamedPipe(handle, None, 0, None, Some(&mut bytes), None) }
            .map_err(std::io::Error::other)?;
        Ok(bytes as usize)
    }
}
#[cfg(unix)]
mod pipe {
    pub type Pipe = std::os::unix::net::UnixStream;
    pub fn folders(env: impl Fn(&str) -> Option<String>) -> Vec<String> {
        let base = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"].into_iter().find_map(env).unwrap_or_else(|| "/tmp".into());
        let base = base.trim_end_matches('/').to_owned();
        // The plain package, then Flatpak's and Snap's own folders.
        ["", "/app/com.discordapp.Discord", "/snap.discord"].map(|sub| format!("{base}{sub}")).into()
    }
    pub fn open() -> impl Iterator<Item = Pipe> {
        folders(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
            .into_iter()
            .flat_map(|dir| (0..10).map(move |i| format!("{dir}/discord-ipc-{i}")))
            .filter_map(|path| {
                let pipe = Pipe::connect(path).ok()?;
                pipe.set_read_timeout(Some(super::ANSWER)).ok()?;
                pipe.set_write_timeout(Some(super::ANSWER)).ok()?;
                Some(pipe)
            })
    }
    pub fn waiting(_: &Pipe) -> std::io::Result<usize> {
        Ok(usize::MAX)
    }
}

fn read_exact(pipe: &mut pipe::Pipe, out: &mut [u8]) -> std::io::Result<()> {
    let since = Instant::now();
    while pipe::waiting(pipe)? < out.len() {
        if since.elapsed() > ANSWER {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    pipe.read_exact(out)
}

/// Sends one frame and reads its answer; `None` = Discord closed the connection or refused it.
fn exchange(pipe: &mut pipe::Pipe, op: u32, body: &Value) -> Option<Value> {
    pipe.write_all(&frame(op, body)).ok()?;
    loop {
        let mut head = [0; 8];
        read_exact(pipe, &mut head).ok()?;
        let answer = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
        let size = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        if size > LARGEST_FRAME {
            return None;
        }
        let mut bytes = vec![0; size];
        read_exact(pipe, &mut bytes).ok()?;
        let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        match answer {
            2 => {
                warn!("Discord status: Discord closed the connection: {value}");
                return None;
            }
            // Ping: answer it and keep waiting for ours.
            3 => pipe.write_all(&frame(4, &value)).ok()?,
            _ => return Some(value),
        }
    }
}

/// What the thread should do now.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    Wait,
    Connect,
    Send,
    Clear,
}

fn step(want: Option<&Lines>, sent: Option<&Lines>, connected: bool, tried: Option<Duration>, updated: Option<Duration>) -> Step {
    let waited = |since: Option<Duration>, pause| since.is_none_or(|s| s >= pause);
    match (want, connected) {
        (None, true) => Step::Clear,
        (None, false) => Step::Wait,
        (Some(_), false) if waited(tried, RETRY) => Step::Connect,
        (Some(_), false) => Step::Wait,
        (Some(_), true) if waited(updated, if want == sent { REFRESH } else { RETRY }) => Step::Send,
        (Some(_), true) => Step::Wait,
    }
}

type Shared = Arc<Mutex<Option<Lines>>>;

fn run(shared: std::sync::Weak<Mutex<Option<Lines>>>, started: u64) {
    let (mut pipe, mut sent, mut tried, mut updated, mut nonce) = (None::<pipe::Pipe>, None, None::<Instant>, None::<Instant>, 0u64);
    loop {
        let Some(want) = shared.upgrade().map(|s| s.lock().map(|w| w.clone()).unwrap_or_default()) else { return };
        match step(want.as_ref(), sent.as_ref(), pipe.is_some(), tried.map(|t| t.elapsed()), updated.map(|t| t.elapsed())) {
            Step::Wait => {}
            Step::Connect => {
                tried = Some(Instant::now());
                pipe = pipe::open().find_map(|mut p| {
                    exchange(&mut p, 0, &json!({ "v": 1, "client_id": APPLICATION })).map(|_| p)
                });
                (sent, updated) = (None, None);
                if pipe.is_some() {
                    info!("Discord status: connected");
                    continue;
                }
            }
            Step::Send | Step::Clear => {
                nonce += 1;
                let answer = pipe.as_mut().and_then(|p| exchange(p, 1, &activity(want.as_ref(), started, nonce)));
                if let Some(error) = answer.as_ref().filter(|a| a["evt"] == "ERROR") {
                    warn!("Discord status: refused: {}", error["data"]);
                }
                if answer.is_none() || want.is_none() {
                    (pipe, tried) = (None, Some(Instant::now()));
                }
                (sent, updated) = (want, Some(Instant::now()));
            }
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// Lines set by running mods, by mod id; the last mod id wins, line by line.
#[derive(Resource, Default)]
pub(crate) struct ModLines(std::collections::BTreeMap<String, [Option<String>; 2]>);

impl ModLines {
    fn over(&self, own: Lines) -> Lines {
        self.0.values().fold(own, |l, [details, state]| Lines {
            details: details.clone().unwrap_or(l.details),
            state: state.clone().unwrap_or(l.state),
        })
    }
}

pub(crate) fn set_for_mod(world: &mut World, owner: &str, details: Option<String>, state: Option<String>) {
    let lines = &mut world.get_resource_or_init::<ModLines>().0;
    if details.is_none() && state.is_none() {
        lines.remove(owner);
    } else {
        lines.insert(owner.to_owned(), [details, state]);
    }
}

/// The lines of one mod, or of every mod, are given back.
pub(crate) fn release(world: &mut World, owner: Option<&str>) {
    if let Some(mut lines) = world.get_resource_mut::<ModLines>() {
        match owner {
            Some(owner) => { lines.0.remove(owner); }
            None => lines.0.clear(),
        }
    }
}

#[derive(Resource)]
struct Presence {
    shared: Shared,
    /// The loaded map's name in Skate 3, by the map generation it was read for.
    place: Option<(u64, String)>,
    shown: Option<Lines>,
}

fn doing(world: &World) -> &'static str {
    if world.get_resource::<crate::race_host::Races>().is_some_and(|r| r.run.is_some()) {
        return "In a race";
    }
    if world.get_resource::<crate::contest_host::Contests>().is_some_and(|c| c.run.is_some()) {
        return "In a contest";
    }
    if let Some(f) = world.get_resource::<crate::ftl_host::FollowTheLeader>() {
        for (on, text) in [
            (f.hom.is_some(), "Hall of Meat"),
            (f.one_up.is_some(), "Playing 1-Up"),
            (f.skate_game.is_some(), "Playing S.K.A.T.E."),
            (f.activity.is_some(), "Owning the lot"),
            (f.run.is_some(), "Following the leader"),
        ] {
            if on {
                return text;
            }
        }
    }
    if let Some(c) = world.get_resource::<crate::challenges::Challenges>() {
        if c.tutorial.is_some() {
            return "Learning at Skate School";
        }
        if c.run.is_some() {
            return "Owning the spot";
        }
    }
    "Free skating"
}

fn update(world: &mut World) {
    let on = world.get_resource::<crate::graphics_menu::Menu>().is_none_or(|m| m.discord_status());
    let lines = on.then(|| {
        let (generation, name) = match world.get_resource::<crate::map_transition::CurrentMap>() {
            Some(m) => (m.generation, m.name.clone()),
            None => (0, String::new()),
        };
        let known = world.resource::<Presence>().place.as_ref().is_some_and(|(g, _)| *g == generation);
        if !known {
            let assets = &world.resource::<crate::config::Config>().asset_root;
            let path = world.get_resource::<crate::map_transition::CurrentMap>().and_then(|m| m.path.clone());
            let place = path.and_then(|p| crate::map_library::display_name(assets, &p)).unwrap_or_else(|| name.replace('_', " "));
            world.resource_mut::<Presence>().place = Some((generation, place));
        }
        let place = world.resource::<Presence>().place.as_ref().map(|(_, p)| p.clone()).unwrap_or_default();
        let own = Lines { details: doing(world).into(), state: place };
        match world.get_resource::<ModLines>() {
            Some(mods) => mods.over(own),
            None => own,
        }
    });
    let mut presence = world.resource_mut::<Presence>();
    if presence.shown != lines {
        if let Ok(mut want) = presence.shared.lock() {
            want.clone_from(&lines);
        }
        presence.shown = lines;
    }
}

/// No status in a muted run (test runs), or without an application id.
pub(crate) fn install(app: &mut App) {
    if APPLICATION.is_empty() || app.world().get_resource::<crate::config::Config>().is_none_or(|c| c.mute) {
        return;
    }
    let shared = Shared::default();
    let weak = Arc::downgrade(&shared);
    let started = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if let Err(e) = std::thread::Builder::new().name("discord-status".into()).spawn(move || run(weak, started)) {
        warn!("Discord status: {e}");
        return;
    }
    app.insert_resource(Presence { shared, place: None, shown: None });
    app.add_systems(Update, update.run_if(bevy::time::common_conditions::on_real_timer(Duration::from_secs(1))));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(details: &str, state: &str) -> Lines {
        Lines { details: details.into(), state: state.into() }
    }

    #[test]
    fn a_frame_is_op_length_and_json() {
        let bytes = frame(1, &json!({ "a": "é" }));
        assert_eq!(bytes[..8], [1, 0, 0, 0, 10, 0, 0, 0]);
        assert_eq!(&bytes[8..], "{\"a\":\"é\"}".as_bytes());
    }

    #[test]
    fn the_status_names_the_place_and_links_the_project() {
        let a = activity(Some(&lines("In a race", "Downtown")), 5, 1);
        assert_eq!(a["cmd"], "SET_ACTIVITY");
        let a = &a["args"]["activity"];
        assert_eq!((&a["details"], &a["state"], &a["timestamps"]["start"]), (&json!("In a race"), &json!("Downtown"), &json!(5)));
        let buttons = a["buttons"].as_array().unwrap();
        assert_eq!(buttons.len(), 2);
        assert!(buttons.iter().all(|b| b["label"].as_str().unwrap().len() <= 32));
        assert_eq!((&buttons[0]["url"], &a["assets"]["large_url"]), (&GITHUB.into(), &GITHUB.into()));
    }

    #[test]
    fn lines_discord_would_refuse_are_left_out_or_cut() {
        let a = activity(Some(&lines("x", &"y".repeat(200))), 5, 1);
        let a = &a["args"]["activity"];
        assert!(a.get("details").is_none());
        assert_eq!(a["state"].as_str().unwrap().len(), 128);
    }

    #[test]
    fn turning_it_off_clears_the_status() {
        assert!(activity(None, 5, 1)["args"]["activity"].is_null());
        let shown = lines("a", "b");
        assert_eq!(step(None, Some(&shown), true, None, Some(Duration::ZERO)), Step::Clear);
        assert_eq!(step(None, None, false, None, None), Step::Wait);
    }

    #[test]
    fn it_waits_between_tries_and_updates() {
        let (a, b) = (lines("aa", ""), lines("bb", ""));
        let s = |n| Some(Duration::from_secs(n));
        assert_eq!(step(Some(&a), None, false, None, None), Step::Connect);
        assert_eq!(step(Some(&a), None, false, s(14), None), Step::Wait);
        assert_eq!(step(Some(&a), None, false, s(15), None), Step::Connect);
        assert_eq!(step(Some(&a), None, true, None, None), Step::Send);
        assert_eq!(step(Some(&b), Some(&a), true, None, s(14)), Step::Wait);
        assert_eq!(step(Some(&b), Some(&a), true, None, s(15)), Step::Send);
        assert_eq!(step(Some(&a), Some(&a), true, None, s(59)), Step::Wait);
        assert_eq!(step(Some(&a), Some(&a), true, None, s(60)), Step::Send);
    }

    #[test]
    fn a_mods_lines_go_with_the_mod() {
        let mut w = World::new();
        set_for_mod(&mut w, "dev.a", Some("Skating the moon".into()), None);
        let own = lines("Free skating", "Downtown");
        assert_eq!(w.resource::<ModLines>().over(own.clone()), lines("Skating the moon", "Downtown"));
        release(&mut w, Some("dev.a"));
        assert_eq!(w.resource::<ModLines>().over(own.clone()), own);
    }

    #[cfg(unix)]
    #[test]
    fn flatpak_and_snap_folders_are_tried_too() {
        let dirs = pipe::folders(|k| (k == "XDG_RUNTIME_DIR").then(|| "/run/user/1/".to_owned()));
        assert_eq!(dirs, ["/run/user/1", "/run/user/1/app/com.discordapp.Discord", "/run/user/1/snap.discord"]);
    }
}
