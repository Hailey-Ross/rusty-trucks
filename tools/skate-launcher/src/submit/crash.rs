//! The game's crash reports (crates/skate-game/src/crash_report.rs drops them) turned into scrubbed crash packages.
use std::path::{Path, PathBuf};

use super::{scrub, wire};

pub struct Prepared {
    pub summary: String,
    pub log: String,
    /// None = a dev build's report (never sent).
    pub version: Option<String>,
}

/// Where the game drops its reports: %LOCALAPPDATA% (else the temp folder), then the temp folder.
pub fn report_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for root in [std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir), std::env::temp_dir()] {
        let d = root.join("Skate3RustEngine").join("CrashReports");
        if !dirs.contains(&d) { dirs.push(d); }
    }
    dirs
}

/// Report files of the last 7 days, newest first: (file name, path).
pub fn recent_reports(dirs: &[PathBuf], now: std::time::SystemTime) -> Vec<(String, PathBuf)> {
    let mut found: Vec<(std::time::SystemTime, String, PathBuf)> = dirs.iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|rd| rd.flatten())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if !(name.starts_with("report-") && name.ends_with(".txt")) { return None; }
            let modified = e.metadata().ok()?.modified().ok()?;
            let age = now.duration_since(modified).unwrap_or_default();
            (age.as_secs() <= 7 * 86400).then(|| (modified, name, e.path()))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.dedup_by(|a, b| a.1 == b.1);
    found.into_iter().map(|(_, n, p)| (n, p)).collect()
}

/// A crash report's text as it would be sent. None = not a crash report (the game's other messages use the same
/// window and folder).
pub fn prepare(text: &str, local_now: u64) -> Option<Prepared> {
    let lines: Vec<&str> = text.lines().collect();
    if !lines.first().is_some_and(|l| l.contains("diagnostic report v1")) { return None; }
    let build = lines.iter().find_map(|l| l.strip_prefix("Build: "))?;
    let version = wire::game_version(build);
    let mut out = Vec::with_capacity(lines.len());
    let mut outcome = None;
    let mut first_panic = None;
    let mut in_first = false;
    for (i, line) in lines.iter().enumerate() {
        if let Some(t) = line.strip_prefix("UTC Unix seconds: ") {
            let ago = t.trim().parse::<u64>().ok().map(|t| local_now.saturating_sub(t) / 60);
            out.push(match ago { Some(m) => format!("Crashed about {m} minutes before this report was prepared"), None => "Crash time: unknown".into() });
            continue;
        }
        if i > 0 && lines[i - 1].starts_with("Runtime seconds: ") && outcome.is_none() {
            outcome = Some(*line);
        }
        if *line == "First panic (pinned)" {
            in_first = true;
        } else if in_first {
            if first_panic.is_none() && !line.is_empty() && *line != "Unavailable / not recorded" {
                first_panic = Some(*line);
            }
            if line.is_empty() { in_first = false; }
        }
        out.push((*line).to_owned());
    }
    let raw_summary = first_panic.map(panic_message).or(outcome).unwrap_or("crash");
    let mut summary = wire::summary_text(&scrub::scrub(raw_summary));
    if scrub::has_secret(&summary) { summary = "crash (summary withheld)".into(); }
    let log = wire::log_text(&scrub::scrub(&out.join("\n")));
    if scrub::has_secret(&log) { return None; }
    Some(Prepared { summary, log, version })
}

/// "+1.234s stderr: REPORT_PANIC <message>" -> "<message>".
fn panic_message(line: &str) -> &str {
    let rest = line.split_once(": ").map_or(line, |(_, r)| r);
    rest.strip_prefix("REPORT_PANIC ").unwrap_or(rest)
}

pub fn read(path: &Path) -> Option<String> {
    std::fs::read(path).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

#[cfg(test)]
pub const SAMPLE: &str = "Skate 3 Rust Engine diagnostic report v1\r\nBuild: 0.1.0 revision=cf7190927f5b2b6b1a3c4d5e6f708192a3b4c5d6 dirty=false build_unix_ns=1 target=x86_64-pc-windows-msvc profile=release dynamic=false compiler=rustc 1.92.0\r\nPlatform: windows / x86_64\r\nUTC Unix seconds: 1000\r\nRuntime seconds: 12.000\r\nProcess status: exit code: 101; exit code hex: 0x00000065.\r\n\r\nLatest metadata\r\n+1.000s stderr: REPORT_META stage=map MegaPark\r\n\r\nFirst panic (pinned)\r\n+11.900s stderr: REPORT_PANIC index out of bounds: \"the len is 3\" at C:\\src\\x.rs token=abcd1234efgh\r\n+11.900s stderr: REPORT_PANIC at crates/skate-game/src/main.rs:10:5\r\n\r\nRecent logs\r\n+2.000s stdout: loading DownTownSkateParkNightDLC from C:\\Users\\me\\skate\\assets\r\n+3.000s stderr: auth Authorization: Bearer abcdefghijklmnop\r\n+4.000s stderr: github ghp_ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789\r\n";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_becomes_a_scrubbed_summary_and_log() {
        let p = prepare(SAMPLE, 1000 + 600).unwrap();
        assert_eq!(p.version.as_deref(), Some("0.1.0 (cf719092)"));
        assert_eq!(p.summary, "index out of bounds: 'the len is 3' at C:/src/x.rs token=[redacted]");
        assert!(!p.log.contains('\r'));
        assert!(p.log.contains("Crashed about 10 minutes before") && !p.log.contains("UTC Unix seconds"));
        assert!(p.log.contains("DownTownSkateParkNightDLC from C:\\Users\\me\\skate\\assets"), "paths and map names stay");
        assert!(p.log.contains("REPORT_META stage=map MegaPark"));
        assert!(!p.log.contains("abcdefghijklmnop") && !p.log.contains("ghp_ABC") && !p.log.contains("abcd1234efgh"));
        let no_panic = SAMPLE.replace("First panic (pinned)\r\n+11.900s stderr: REPORT_PANIC index out of bounds: \"the len is 3\" at C:\\src\\x.rs token=abcd1234efgh\r\n+11.900s stderr: REPORT_PANIC at crates/skate-game/src/main.rs:10:5", "First panic (pinned)\r\nUnavailable / not recorded");
        assert_eq!(prepare(&no_panic, 1000).unwrap().summary, "Process status: exit code: 101; exit code hex: 0x00000065.");
        assert!(prepare("Skate 3 diagnostic UI preview\nSynthetic report only", 0).is_none(), "not a crash report");
        assert_eq!(prepare(&SAMPLE.replace("profile=release", "profile=debug"), 1000).unwrap().version, None);
    }

    #[test]
    fn recent_reports_newest_first_and_only_report_files() {
        let dir = std::env::temp_dir().join(format!("skate-launcher-crashes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("report-1-1.txt"), "a").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(dir.join("report-2-1.txt"), "b").unwrap();
        std::fs::write(dir.join("other.txt"), "c").unwrap();
        let names: Vec<String> = recent_reports(&[dir.clone()], std::time::SystemTime::now()).into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["report-2-1.txt", "report-1-1.txt"]);
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(8 * 86400);
        assert!(recent_reports(&[dir.clone()], later).is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }
}
