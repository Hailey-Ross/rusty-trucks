//! Crash and usage reports to submit.hails.app (protocol v2; doc 48). Crash reports are sent only after the user said
//! yes (or turned on "Always send crash logs"); usage counters only while the user has them on.
pub mod crash;
pub mod key;
pub mod scrub;
pub mod usage;
pub mod wire;

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::{Deserialize, Serialize};

pub const BASE_URL: &str = "https://submit.hails.app";
pub const URL_ENV: &str = "SKATE_SUBMIT_URL";
pub const CRASH_PER_DAY: u32 = 10;
pub const USAGE_PER_DAY: u32 = 2;

#[derive(Serialize, Deserialize, Default, Debug, Clone)]
#[serde(default)]
pub struct State {
    pub crash_always: bool,
    pub usage_on: bool,
    pub usage_since: u64,
    pub counts: BTreeMap<String, u64>,
    /// Crash report file name -> pending / sent / skipped / dev.
    pub crashes: BTreeMap<String, String>,
    pub day: String,
    pub sent_crash: u32,
    pub sent_usage: u32,
    pub last_usage: u64,
}

pub fn dir(state_dir: &Path) -> PathBuf {
    state_dir.join("reports")
}

pub fn local_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn today() -> String {
    jiff::Zoned::now().strftime("%Y%m%d").to_string()
}

impl State {
    pub fn load(state_dir: &Path) -> State {
        std::fs::read_to_string(dir(state_dir).join("state.json")).ok()
            .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()).unwrap_or_default()
    }

    pub fn save(&self, state_dir: &Path) {
        let d = dir(state_dir);
        let _ = std::fs::create_dir_all(&d);
        let tmp = d.join("state.json.tmp");
        if std::fs::write(&tmp, serde_json::to_string_pretty(self).unwrap_or_default()).is_ok() {
            let _ = std::fs::rename(&tmp, d.join("state.json"));
        }
    }

    fn roll_day(&mut self, day: &str) {
        if self.day != day {
            self.day = day.to_owned();
            self.sent_crash = 0;
            self.sent_usage = 0;
        }
    }

    /// The daily limit (a local count; the server enforces its own).
    pub fn may_send(&mut self, kind: &str, day: &str) -> bool {
        self.roll_day(day);
        match kind {
            "crash" => self.sent_crash < CRASH_PER_DAY,
            _ => self.sent_usage < USAGE_PER_DAY,
        }
    }

    pub fn note_sent(&mut self, kind: &str, day: &str) {
        self.roll_day(day);
        if kind == "crash" { self.sent_crash += 1 } else { self.sent_usage += 1 }
    }
}

/// Where to send, or why nothing is sent: never from a test run, CI or a dev build. `SKATE_SUBMIT_URL` points at a
/// local test server only (loopback addresses); any other value is ignored.
pub fn base_url(launcher_build: Option<&str>, env_url: Option<&str>, ci: bool, testing: bool, debug: bool) -> Result<String, &'static str> {
    if let Some(u) = env_url.filter(|u| !u.is_empty()) {
        let local = ["http://127.0.0.1:", "http://localhost:", "http://[::1]:"].iter().any(|p| u.starts_with(p));
        return if local { Ok(u.trim_end_matches('/').to_owned()) } else { Err("SKATE_SUBMIT_URL must be a local test address") };
    }
    if testing { return Err("not sent from a test run"); }
    if ci { return Err("not sent from CI"); }
    if debug || wire::launcher_version(launcher_build).is_none() { return Err("not sent from a dev build"); }
    Ok(BASE_URL.to_owned())
}

pub fn launcher_build() -> Option<&'static str> {
    option_env!("SKATE_BUILD_ID")
}

fn is_ci() -> bool {
    ["CI", "GITHUB_ACTIONS", "TF_BUILD", "BUILDKITE", "GITLAB_CI"].iter().any(|v| std::env::var_os(v).is_some_and(|x| !x.is_empty()))
}

pub fn current_base() -> Result<String, &'static str> {
    base_url(launcher_build(), std::env::var(URL_ENV).ok().as_deref(), is_ci(), cfg!(test), cfg!(debug_assertions))
}

/// A POST through curl (as the launcher's downloads): (HTTP status, response body).
fn post(url: &str, content_type: &str, headers: &[(&str, &str)], body: &[u8]) -> Result<(u16, String), String> {
    let mut c = crate::proc::cmd("curl");
    c.args(["-sS", "--max-time", "60", "-A", "rusty-trucks-launcher", "-H", "Expect:", "-H"]).arg(format!("Content-Type: {content_type}"));
    for (k, v) in headers {
        c.arg("-H").arg(format!("{k}: {v}"));
    }
    c.args(["--data-binary", "@-", "-w", "\n%{http_code}", url]);
    let mut child = c.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped())
        .spawn().map_err(|e| format!("curl could not start: {e}"))?;
    child.stdin.take().ok_or("curl stdin")?.write_all(body).map_err(|e| e.to_string())?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let (resp, code) = text.rsplit_once('\n').unwrap_or(("", text.as_str()));
    let code: u16 = code.trim().parse().unwrap_or(0);
    if code == 0 {
        return Err(format!("no answer ({})", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok((code, resp.to_owned()))
}

#[derive(Deserialize)]
struct Challenge {
    nonce: String,
    now: u64,
}

fn plain_b64(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b))
}

/// One package: challenge, build, sign, send. Ok = the server's receipt.
pub fn submit(base: &str, key: &key::InstallKey, kind: &str, version: &str, body: impl FnOnce(u64) -> String) -> Result<String, String> {
    let public = key.public_b64();
    let asked = Instant::now();
    let (code, text) = post(&format!("{base}/v1/challenge"), "application/json", &[], format!(r#"{{"key":"{public}"}}"#).as_bytes())?;
    if code != 200 {
        return Err(format!("the server refused the challenge (HTTP {code})"));
    }
    let ch: Challenge = serde_json::from_str(&text).map_err(|_| "the challenge answer was not understood".to_owned())?;
    if !plain_b64(&ch.nonce) {
        return Err("the challenge answer was not understood".into());
    }
    let created = ch.now + asked.elapsed().as_secs();
    let package = wire::package(kind, version, &public, &ch.nonce, created, &body(created));
    let (min, max) = if kind == "crash" { (wire::CRASH_MIN, wire::CRASH_MAX) } else { (1, wire::USAGE_MAX) };
    if package.len() < min || package.len() > max {
        return Err(format!("the report is {} bytes, outside {min} to {max}", package.len()));
    }
    let sig = key.sign_b64(package.as_bytes());
    let (code, text) = post(&format!("{base}/v2/submit/{kind}"), "application/vnd.hails.package+json", &[("X-NM-Signature", sig.as_str())], package.as_bytes())?;
    if code != 202 {
        return Err(format!("the server refused the report (HTTP {code})"));
    }
    let receipt = serde_json::from_str::<serde_json::Value>(&text).ok()
        .and_then(|v| v.get("receipt").and_then(|r| r.as_str()).map(str::to_owned)).unwrap_or_default();
    Ok(receipt)
}

/// New crash reports found and noted (each counts once as game.crash); the pending ones, newest first.
pub fn scan(state_dir: &Path, st: &mut State, dirs: &[PathBuf]) -> Vec<(String, PathBuf)> {
    let recent = crash::recent_reports(dirs, std::time::SystemTime::now());
    for (name, path) in &recent {
        if st.crashes.contains_key(name) { continue; }
        let prepared = crash::read(path).and_then(|t| crash::prepare(&t, local_now()));
        let status = match &prepared {
            None => "not-a-crash",
            Some(p) if p.version.is_none() => "dev",
            Some(_) => "pending",
        };
        if prepared.is_some() && st.usage_on {
            *st.counts.entry("game.crash".into()).or_default() += 1;
        }
        st.crashes.insert(name.clone(), status.into());
    }
    let live: Vec<&String> = recent.iter().map(|(n, _)| n).collect();
    st.crashes.retain(|n, _| live.contains(&n));
    let _ = state_dir;
    recent.into_iter().filter(|(n, _)| st.crashes.get(n).is_some_and(|s| s == "pending")).collect()
}

/// Sends one crash report (the user said yes, or "always send" is on). The line to show.
pub fn send_crash(state_dir: &Path, st: &mut State, base: &str, name: &str, path: &Path) -> String {
    let Some(p) = crash::read(path).and_then(|t| crash::prepare(&t, local_now())) else { return "This report can't be sent.".into() };
    let Some(version) = p.version else { return "Not sent: reports from test builds stay on this PC.".into() };
    let day = today();
    if !st.may_send("crash", &day) {
        return "Not sent: 10 crash reports were already sent today. It will be offered again tomorrow.".into();
    }
    let key = match key::load_or_create(&dir(state_dir)) {
        Ok(k) => k,
        Err(e) => return format!("Not sent: {e}"),
    };
    let os = wire::os_name();
    match submit(base, &key, "crash", &version, |_| wire::crash_body(&os, &p.summary, &p.log)) {
        Ok(receipt) => {
            st.note_sent("crash", &day);
            st.crashes.insert(name.to_owned(), "sent".into());
            format!("Sent. Thank you! Receipt: {receipt}")
        }
        Err(e) => format!("Not sent: {e}. It will be offered again at the next start."),
    }
}

/// Sends the usage counts when usage is on and a day has passed since the last send. The line to show ("" = nothing
/// due).
pub fn send_usage(state_dir: &Path, st: &mut State, base: &str, names: &usage::Names) -> String {
    let now = local_now();
    if !st.usage_on || now < st.usage_since + 86400 || now < st.last_usage + 86400 {
        return String::new();
    }
    let counts = usage::counts_for_send(&st.counts, names);
    if counts.is_empty() {
        return String::new();
    }
    let day = today();
    if !st.may_send("usage", &day) {
        return String::new();
    }
    let Some(version) = wire::launcher_version(launcher_build()).or_else(|| cfg!(test).then(|| "0.1.0 (test)".to_owned())) else { return String::new() };
    let key = match key::load_or_create(&dir(state_dir)) {
        Ok(k) => k,
        Err(e) => return format!("Usage not sent: {e}"),
    };
    let os = wire::os_name();
    let since = st.usage_since;
    match submit(base, &key, "usage", &version, |created| {
        let (from, to) = usage::window(created, now, since);
        wire::usage_body(&os, from, to, &counts)
    }) {
        Ok(_) => {
            st.note_sent("usage", &day);
            st.counts.clear();
            st.usage_since = now;
            st.last_usage = now;
            "Usage counts sent.".into()
        }
        Err(e) => format!("Usage not sent: {e}"),
    }
}

/// Adds to a usage counter while usage is on (no-op otherwise).
pub fn count(state_dir: &Path, name: &str, n: u64) {
    if n == 0 { return; }
    let mut st = State::load(state_dir);
    if !st.usage_on { return; }
    let c = st.counts.entry(name.to_owned()).or_default();
    *c = c.saturating_add(n);
    st.save(state_dir);
}

/// A map load, by the map's file name (the slug table turns it into its counter; unknown maps are not counted).
pub fn count_map(state_dir: &Path, here: &Path, file_name: &str) {
    if let Some(name) = usage::Names::load(here).map_counter(file_name) {
        count(state_dir, &name, 1);
    }
}

/// The file the game lists its map loads in (`SKATE_MAP_LOADS`, one map file name per line).
pub fn map_loads_file(state_dir: &Path) -> PathBuf {
    state_dir.join("map-loads.txt")
}

/// Counts the map loads the game listed during the run, then deletes the list.
pub fn count_map_loads(state_dir: &Path, here: &Path) {
    let file = map_loads_file(state_dir);
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    let _ = std::fs::remove_file(&file);
    for name in text.lines().map(str::trim).filter(|n| !n.is_empty()) {
        count_map(state_dir, here, name);
    }
}

// ---------- the text commands the window runs ----------

fn toggle(v: &str, cur: bool) -> bool {
    match v { "on" => true, "off" => false, _ => !cur }
}

/// `reports <sub> [args]`.
pub fn cli(l: &crate::state::Launcher, args: &[String]) -> Vec<String> {
    let sd = &l.state_dir;
    let arg = |n: usize| args.get(n).map_or("", String::as_str);
    let mut st = State::load(sd);
    let dirs = crash::report_dirs();
    let out = match arg(0) {
        "status" => {
            let pending = scan(sd, &mut st, &dirs).len();
            vec![
                format!("crash_always\t{}", u8::from(st.crash_always)),
                format!("usage\t{}", u8::from(st.usage_on)),
                format!("pending\t{pending}"),
                format!("can_send\t{}", current_base().err().unwrap_or("1")),
            ]
        }
        "pending" => scan(sd, &mut st, &dirs).iter()
            .filter_map(|(n, p)| crash::read(p).and_then(|t| crash::prepare(&t, local_now())).map(|x| format!("{n}\t{}", x.summary)))
            .collect(),
        // The summary line, then the log, exactly as they would be sent; also kept in reports/preview.txt to read whole.
        "show" => {
            let found = scan(sd, &mut st, &dirs).into_iter().find(|(n, _)| n == arg(1));
            match found.and_then(|(_, p)| crash::read(&p)).and_then(|t| crash::prepare(&t, local_now())) {
                Some(p) => {
                    let preview = dir(sd).join("preview.txt");
                    let _ = std::fs::create_dir_all(dir(sd));
                    let _ = std::fs::write(&preview, format!("Summary: {}\n\n{}", p.summary, p.log));
                    std::iter::once(p.summary).chain(p.log.lines().map(str::to_owned)).collect()
                }
                None => vec!["This report is gone.".into()],
            }
        }
        "send" => {
            let found = scan(sd, &mut st, &dirs).into_iter().find(|(n, _)| n == arg(1));
            match (found, current_base()) {
                (Some((n, p)), Ok(base)) => vec![send_crash(sd, &mut st, &base, &n, &p)],
                (None, _) => vec!["This report was already handled.".into()],
                (_, Err(why)) => vec![format!("Not sent: {why}.")],
            }
        }
        "skip" => {
            if st.crashes.contains_key(arg(1)) { st.crashes.insert(arg(1).to_owned(), "skipped".into()); }
            vec!["Not sent. The report stays on this PC.".into()]
        }
        "crash-always" => {
            st.crash_always = toggle(arg(1), st.crash_always);
            vec![format!("Always send crash logs: {}", if st.crash_always { "ON" } else { "OFF" })]
        }
        "usage" => {
            let on = toggle(arg(1), st.usage_on);
            if on && !st.usage_on {
                st.usage_since = local_now();
                st.counts.clear();
            }
            if !on { st.counts.clear(); }
            st.usage_on = on;
            vec![format!("Usage counts: {}", if on { "ON" } else { "OFF" })]
        }
        // At every window start: "always send" crash reports and the daily usage counts, when due.
        "auto" => {
            let mut lines = Vec::new();
            if let Ok(base) = current_base() {
                let pending = scan(sd, &mut st, &dirs);
                if st.crash_always {
                    for (n, p) in pending.iter().rev() {
                        lines.push(send_crash(sd, &mut st, &base, n, p));
                    }
                }
                let u = send_usage(sd, &mut st, &base, &usage::Names::load(&l.here));
                if !u.is_empty() { lines.push(u); }
            }
            lines
        }
        // Turns everything off and deletes the install key and the counts.
        "forget" => {
            st = State { crashes: st.crashes, ..State::default() };
            key::forget(&dir(sd));
            vec!["Reports are off; the install key and the counts are deleted.".into()]
        }
        other => vec![format!("reports: unknown command {other:?}")],
    };
    st.save(sd);
    out
}

#[cfg(test)]
mod tests;
