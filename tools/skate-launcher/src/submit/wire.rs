//! The byte-exact package layout of protocol v2 (doc 48).
use base64::Engine;

pub const APP: &str = "rusty-trucks";
pub const CRASH_MIN: usize = 512;
pub const CRASH_MAX: usize = 360 * 1024;
pub const USAGE_MAX: usize = 32 * 1024;
pub const LOG_MAX: usize = 256 * 1000;
pub const SUMMARY_MAX: usize = 200;
pub const COUNT_MAX: u64 = 10_000_000;

pub fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn b64_decode(text: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD.decode(text).ok()
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// `version`: 1 to 80 of `A-Z a-z 0-9 space . , ( ) + -`; the rest is dropped.
pub fn version_text(raw: &str) -> String {
    let kept: String = raw.chars().filter(|c| c.is_ascii_alphanumeric() || " .,()+-".contains(*c)).collect();
    let squeezed = kept.split(' ').filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ");
    let cut: String = squeezed.chars().take(80).collect();
    let cut = cut.trim().to_owned();
    if cut.is_empty() { "0.0.0".into() } else { cut }
}

/// The game's `SKATE_BUILD_ID` ("0.1.0 revision=<sha> dirty=false ... profile=release dynamic=false ...") as
/// "0.1.0 (cf719092)", or None for a dev build (no revision, not the release profile, the dev-dynamic link).
pub fn game_version(build_id: &str) -> Option<String> {
    let mut parts = build_id.split_whitespace();
    let semver = parts.next()?;
    let field = |name: &str| build_id.split_whitespace().find_map(|p| p.strip_prefix(name).and_then(|r| r.strip_prefix('=')));
    let revision = field("revision")?;
    if revision.len() < 8 || !revision.chars().all(|c| c.is_ascii_hexdigit()) { return None; }
    if field("profile") != Some("release") || field("dynamic") == Some("true") { return None; }
    let dirty = if field("dirty") == Some("true") { " dirty" } else { "" };
    Some(version_text(&format!("{semver} ({}){dirty}", &revision[..8])))
}

/// The launcher's own version: its compile-time `SKATE_BUILD_ID` (CI sets "build N"); None = a dev build.
pub fn launcher_version(build_id: Option<&str>) -> Option<String> {
    let id = build_id?.trim();
    if id.is_empty() || id.eq_ignore_ascii_case("dev") || id == "0" || id.eq_ignore_ascii_case("build 0") { return None; }
    Some(version_text(&format!("{} ({id})", env!("CARGO_PKG_VERSION"))))
}

/// `summary`: printable ASCII without `"` and backslash, one line, 1 to 200 characters.
pub fn summary_text(raw: &str) -> String {
    let mapped: String = raw.chars().filter_map(|c| match c {
        '\\' => Some('/'),
        '"' => Some('\''),
        '\t' | '\n' | '\r' => Some(' '),
        ' '..='~' => Some(c),
        _ => None,
    }).collect();
    let squeezed = mapped.split(' ').filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ");
    let cut: String = squeezed.chars().take(SUMMARY_MAX).collect();
    let cut = cut.trim().to_owned();
    if cut.is_empty() { "crash".into() } else { cut }
}

/// `log`: UTF-8 with `\n` line endings, printable characters and line breaks only, at most 256 KB.
pub fn log_text(raw: &str) -> String {
    let unified = raw.replace("\r\n", "\n").replace('\r', "\n");
    let mut out: String = unified.chars().filter_map(|c| match c {
        '\n' => Some('\n'),
        '\t' => Some(' '),
        c if c.is_control() || c == '\u{feff}' => None,
        c => Some(c),
    }).collect();
    if out.len() > LOG_MAX {
        const CUT: &str = "\n[the rest of the report was cut: it was longer than 256 KB]\n";
        let mut end = LOG_MAX - CUT.len();
        while !out.is_char_boundary(end) { end -= 1; }
        out.truncate(end);
        out.push_str(CUT);
    }
    out
}

pub fn crash_body(os: &str, summary: &str, log: &str) -> String {
    format!(r#"{{"os":"{os}","summary":"{summary}","log":"{}"}}"#, b64(log.as_bytes()))
}

/// `counts` must already be sorted rising by name with no repeats (usage::counts_for_send).
pub fn usage_body(os: &str, from: u64, to: u64, counts: &[(String, u64)]) -> String {
    let pairs: Vec<String> = counts.iter().map(|(n, c)| format!(r#"["{n}",{c}]"#)).collect();
    format!(r#"{{"os":"{os}","from":{from},"to":{to},"counts":[{}]}}"#, pairs.join(","))
}

pub fn package(kind: &str, version: &str, key: &str, nonce: &str, created: u64, body: &str) -> String {
    format!(r#"{{"v":2,"kind":"{kind}","app":"{APP}","version":"{version}","key":"{key}","nonce":"{nonce}","created":{created},"body":{body}}}"#)
}

/// The OS name the server accepts: windows-10 / windows-11 (build 22000 and up), linux, steamos, macos.
pub fn os_name() -> String {
    if cfg!(windows) {
        let build: u32 = sysinfo::System::kernel_version().and_then(|k| k.split('.').next_back().and_then(|b| b.trim().parse().ok())).unwrap_or(0);
        if build >= 22000 { "windows-11".into() } else { "windows-10".into() }
    } else if cfg!(target_os = "macos") {
        "macos".into()
    } else if sysinfo::System::distribution_id().eq_ignore_ascii_case("steamos") {
        "steamos".into()
    } else {
        "linux".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_layout_is_byte_exact() {
        let body = crash_body("windows-11", "boom at crates/x.rs:1:2", "line 1\nline 2\n");
        let p = package("crash", "0.1.0 (cf719092)", "BASE64KEY==", "NONCE=", 1_800_000_000, &body);
        assert_eq!(p, r#"{"v":2,"kind":"crash","app":"rusty-trucks","version":"0.1.0 (cf719092)","key":"BASE64KEY==","nonce":"NONCE=","created":1800000000,"body":{"os":"windows-11","summary":"boom at crates/x.rs:1:2","log":"bGluZSAxCmxpbmUgMgo="}}"#);
        assert!(!p.ends_with('\n') && !p.contains(": ") && !p.contains(", ") && !p.contains('\\'));
        let u = usage_body("linux", 10, 20, &[("game.launch".into(), 3), ("game.minutes".into(), 41)]);
        assert_eq!(u, r#"{"os":"linux","from":10,"to":20,"counts":[["game.launch",3],["game.minutes",41]]}"#);
    }

    #[test]
    fn version_and_summary_charsets() {
        assert_eq!(version_text("0.1.0 (build_57) =x: \"y\" \\z"), "0.1.0 (build57) x y z");
        assert_eq!(version_text(&"9".repeat(100)).len(), 80);
        assert_eq!(version_text("___"), "0.0.0");
        let id = "0.1.0 revision=cf7190927f5b2b6b1a3c4d5e6f708192a3b4c5d6 dirty=false build_unix_ns=1 target=x86_64-pc-windows-msvc profile=release dynamic=false compiler=rustc 1.92.0";
        assert_eq!(game_version(id).as_deref(), Some("0.1.0 (cf719092)"));
        assert_eq!(game_version(&id.replace("dirty=false", "dirty=true")).as_deref(), Some("0.1.0 (cf719092) dirty"));
        assert_eq!(game_version(&id.replace("profile=release", "profile=debug")), None);
        assert_eq!(game_version(&id.replace("dynamic=false", "dynamic=true")), None);
        assert_eq!(game_version("0.1.0 revision=revision-unavailable dirty=false profile=release"), None);
        assert_eq!(launcher_version(None), None);
        assert_eq!(launcher_version(Some("dev")), None);
        assert_eq!(launcher_version(Some("0")), None);
        assert_eq!(launcher_version(Some("build 57")).as_deref(), Some(concat!(env!("CARGO_PKG_VERSION"), " (build 57)")));
        let s = summary_text("panicked at C:\\x\\y.rs: \"bad\"\tvalue \u{e9}\u{1}`<T>::f{}`=!#_\nnext");
        assert_eq!(s, "panicked at C:/x/y.rs: 'bad' value `<T>::f{}`=!#_ next");
        assert!(s.bytes().all(|b| (0x20..=0x7e).contains(&b) && b != b'"' && b != b'\\'));
        assert_eq!(summary_text(&"a".repeat(500)).len(), 200);
        assert_eq!(summary_text("\u{1}\u{2}"), "crash");
    }

    #[test]
    fn log_is_lf_only_printable_and_bounded() {
        assert_eq!(log_text("a\r\nb\rc\n\u{7}d\te \u{e9}"), "a\nb\nc\nd e \u{e9}");
        let big = log_text(&"x\u{e9}".repeat(200_000));
        assert!(big.len() <= LOG_MAX && big.ends_with("256 KB]\n"));
        assert_eq!(b64_decode(&b64(big.as_bytes())).unwrap(), big.as_bytes());
        assert_eq!(b64(b"\x00\xff\x10"), "AP8Q");
        assert_eq!(hex(&[0, 0xab, 0x10]), "00ab10");
    }

    #[test]
    fn os_name_is_one_the_server_accepts() {
        let os = os_name();
        assert!(["windows-10", "windows-11", "linux", "steamos", "macos"].contains(&os.as_str()), "{os}");
        if cfg!(windows) {
            println!("os_name on this PC: {os} (kernel {:?})", sysinfo::System::kernel_version());
        }
    }
}
