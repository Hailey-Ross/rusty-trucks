//! Removes credentials and secrets by value (doc 48 "Scrubbing"). Everything else stays: paths, device ids, stack
//! traces, map and content names.
use std::sync::OnceLock;

use regex::Regex;

pub const MARK: &str = "[redacted]";

struct Rule {
    re: Regex,
    /// The capture group that holds the secret (0 = the whole match).
    group: usize,
}

fn rules() -> &'static [Rule] {
    static RULES: OnceLock<Vec<Rule>> = OnceLock::new();
    RULES.get_or_init(|| {
        let r = |p: &str, group| Rule { re: Regex::new(p).expect("scrub rule"), group };
        vec![
            r(r"(?s)-----BEGIN [A-Z0-9 ]*PRIVATE KEY( BLOCK)?-----.*?(-----END [A-Z0-9 ]*PRIVATE KEY( BLOCK)?-----|\z)", 0),
            r(r"\b(gh[pousr]_[A-Za-z0-9]{16,}|github_pat_[A-Za-z0-9_]{20,})", 0),
            r(r"\bpt_[A-Za-z0-9_-]{16,}", 0),
            r(r"(?i)\bauthorization\b[ \t]*['\x22]?[ \t]*[:=][ \t]*['\x22]?([^\n\r'\x22]+)", 1),
            r(r"(?i)\bbearer[ \t]+([A-Za-z0-9\-._~+/]{8,}=*)", 1),
            r(r"\beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}", 0),
            r(r"\b(sk-[A-Za-z0-9_-]{20,}|AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z_-]{35}|xox[abprs]-[A-Za-z0-9-]{10,})", 0),
            r(r"(?i)(?:api[_-]?key|apikey|access[_-]?key|secret[_-]?key|client[_-]?secret|secret|password|passwd|passphrase|\bpwd|\btoken|access[_-]?token|refresh[_-]?token|auth[_-]?token|session[_-]?(?:id|token|key)|steamloginsecure|steam[_-]?(?:ticket|token|auth)|private[_-]?key|\bpin|pairing[_-]?code)['\x22]?[ \t]*[:=][ \t]*['\x22]?([^\s'\x22,;&]{4,})", 1),
            r(r"[?&](?:token|key|sig|signature|access_token|auth|code)=([^\s&#'\x22]{6,})", 1),
            r(r"://[^/\s:@]+:([^/\s@]+)@", 1),
            r(r"\b[0-9A-Fa-f]{128,}\b", 0),
        ]
    })
}

/// The text with every secret value replaced by `[redacted]`.
pub fn scrub(text: &str) -> String {
    let mut out = text.to_owned();
    for rule in rules() {
        let mut next = String::with_capacity(out.len());
        let mut last = 0;
        for caps in rule.re.captures_iter(&out) {
            let Some(m) = caps.get(rule.group) else { continue };
            if m.as_str().starts_with(MARK) { continue; }
            next.push_str(&out[last..m.start()]);
            next.push_str(MARK);
            last = m.end();
        }
        next.push_str(&out[last..]);
        out = next;
    }
    out
}

/// True when the text still holds a secret (the server refuses such a package; the sender checks first).
pub fn has_secret(text: &str) -> bool {
    scrub(text) != text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_secret_kind_is_removed() {
        let cases = [
            ("token ghp_ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 used", "ghp_"),
            ("gho_abcdefghijklmnopqrstu1234", "gho_"),
            ("github_pat_11ABCDEFG0123456789_abcdefghijklmnopqrstuvwxyz", "github_pat_"),
            ("Authorization: Basic dXNlcjpwYXNzd29yZA==", "dXNlcjpw"),
            ("header authorization=\"Bearer abc.def.ghi\"", "abc.def"),
            ("sent with Bearer eyAbCdEf0123456789xyz", "eyAbCdEf"),
            ("-----BEGIN EC PRIVATE KEY-----\nMHcCAQEEIBbbbb\n-----END EC PRIVATE KEY-----", "MHcCAQEE"),
            ("-----BEGIN PRIVATE KEY-----\nMIGHAgEAMBMG cut off", "MIGHAgEA"),
            ("site key pt_0123456789abcdefABCD", "pt_0123456789"),
            ("{\"api_key\":\"Zx81kfj20dkq\"}", "Zx81kfj20dkq"),
            ("client_secret=abcd1234efgh", "abcd1234efgh"),
            ("steamLoginSecure=7656119%7C%7CeyJhbGciOiJFZERTQSJ9", "7656119"),
            ("session_token: q8w7e6r5t4y3", "q8w7e6r5t4y3"),
            ("password = hunter22", "hunter22"),
            ("https://user:s3cretpass@example.com/repo.git", "s3cretpass"),
            ("GET /x?access_token=abcdef123456&y=1", "abcdef123456"),
            ("jwt eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.SflKxwRJSMeKKF2QT4fwpMeJf36", "SflKxwRJ"),
            ("AKIAABCDEFGHIJKLMNOP and sk-ABCDEFGHIJKLMNOPQRSTUVWX", "AKIAABCD"),
            (&format!("ticket blob {}", "a1".repeat(80)), "a1a1a1a1a1"),
            ("pairing_code: 482913", "482913"),
        ];
        for (input, secret) in cases {
            let out = scrub(input);
            assert!(!out.contains(secret), "{input:?} -> {out:?}");
            assert!(out.contains(MARK), "{input:?} -> {out:?}");
            assert!(has_secret(input) && !has_secret(&out), "{input:?} -> {out:?}");
        }
        assert!(scrub("x ghp_ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 y").starts_with("x [redacted] y"));
    }

    #[test]
    fn paths_names_ids_and_traces_stay() {
        let keep = [
            "Build: 0.1.0 revision=cf7190927f5b2b6b1a3c4d5e6f708192a3b4c5d6 dirty=false profile=release",
            "C:\\Users\\Hails\\AppData\\Local\\Skate3RustEngine\\CrashReports\\report-1.txt",
            "/home/deck/.local/share/skate/assets/maps/DownTownSkateParkNightDLC/level.glb",
            "+12.500s stderr: REPORT_PANIC at crates/skate-game/src/main.rs:12:5",
            "   3: skate_game::world::load_map::<MegaPark>",
            "gpu: NVIDIA GeForce RTX 4090 (driver 591.44) device 0x2684 adapter id 10de:2684",
            "map=MaloofMoneyCupDLC state=free_skate session=4 seconds",
            "sha256 9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
            "loaded SanitariumDLC (BackLotParkDLC, DLC_DW_MegaCompund) in 4.2 s",
            "thread 'main' panicked at crates/skate-core/src/lib.rs:5:9: index out of bounds: the len is 3 but the index is 7",
            "keyboard pin_layout=us",
        ];
        for line in keep {
            assert_eq!(scrub(line), line);
        }
    }
}
