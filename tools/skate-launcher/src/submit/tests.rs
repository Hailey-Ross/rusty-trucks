use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use super::*;

#[derive(Debug, Clone)]
struct Request {
    line: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

const NONCE: &str = "q83vASNFZ4mrze8BI0VniavN7wEjRWeJq83vASNFZ4k=";
const SERVER_NOW: u64 = 1_800_000_000;

/// A tiny local stand-in for submit.hails.app: answers the challenge, takes packages with 202, records everything.
fn fake_server(answers: usize) -> (String, Arc<Mutex<Vec<Request>>>, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let handle = std::thread::spawn(move || {
        for _ in 0..answers {
            let Ok((stream, _)) = listener.accept() else { return };
            stream.set_read_timeout(Some(std::time::Duration::from_secs(20))).ok();
            let mut r = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            let mut headers = Vec::new();
            loop {
                let mut h = String::new();
                r.read_line(&mut h).unwrap();
                let h = h.trim_end_matches(['\r', '\n']).to_owned();
                if h.is_empty() { break; }
                let (k, v) = h.split_once(':').unwrap();
                headers.push((k.trim().to_owned(), v.trim().to_owned()));
            }
            let len: usize = headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("content-length")).map(|(_, v)| v.parse().unwrap()).unwrap_or(0);
            let mut body = vec![0; len];
            r.read_exact(&mut body).unwrap();
            let line = line.trim_end().to_owned();
            let (status, answer) = if line.starts_with("POST /v1/challenge ") {
                ("200 OK", format!(r#"{{"expires":{},"nonce":"{NONCE}","now":{SERVER_NOW}}}"#, SERVER_NOW + 300))
            } else if line.starts_with("POST /v2/submit/") {
                ("202 Accepted", r#"{"receipt":"20261224-0123456789abcdef"}"#.to_owned())
            } else {
                ("404 Not Found", "{}".to_owned())
            };
            log.lock().unwrap().push(Request { line, headers, body });
            let mut s = stream;
            let _ = write!(s, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len());
            let _ = s.flush();
        }
    });
    (base, seen, handle)
}

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("skate-launcher-submit-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn check_challenge(r: &Request, public: &str) {
    assert_eq!(r.line, "POST /v1/challenge HTTP/1.1");
    assert_eq!(r.header("Content-Type"), Some("application/json"));
    assert_eq!(r.body, format!(r#"{{"key":"{public}"}}"#).as_bytes());
}

fn check_package(r: &Request, kind: &str, public: &str) -> String {
    assert_eq!(r.line, format!("POST /v2/submit/{kind} HTTP/1.1"), "no query string");
    assert_eq!(r.header("Content-Type"), Some("application/vnd.hails.package+json"));
    assert_eq!(r.header("Content-Length").map(|v| v.parse::<usize>().unwrap()), Some(r.body.len()));
    assert!(r.header("Transfer-Encoding").is_none() && r.header("Expect").is_none());
    let sig = r.header("X-NM-Signature").unwrap();
    assert!(key::verify(public, &r.body, sig), "the signature verifies over the exact bytes");
    let text = String::from_utf8(r.body.clone()).unwrap();
    assert!(!text.ends_with('\n') && !text.contains('\\'));
    text
}

#[test]
fn crash_report_end_to_end_against_a_local_server() {
    let sd = temp("crash");
    let crashes = sd.join("CrashReports");
    std::fs::create_dir_all(&crashes).unwrap();
    std::fs::write(crashes.join("report-5-1.txt"), crash::SAMPLE).unwrap();
    let mut st = State::default();
    let pending = scan(&sd, &mut st, std::slice::from_ref(&crashes));
    assert_eq!(pending.len(), 1);
    let (base, seen, server) = fake_server(2);
    let line = send_crash(&sd, &mut st, &base, &pending[0].0, &pending[0].1);
    server.join().unwrap();
    assert_eq!(line, "Sent. Thank you! Receipt: 20261224-0123456789abcdef");
    assert_eq!(st.crashes.get("report-5-1.txt").map(String::as_str), Some("sent"));
    assert_eq!(st.sent_crash, 1);
    assert!(scan(&sd, &mut st, std::slice::from_ref(&crashes)).is_empty(), "a sent report is not offered again");

    let key = key::load(&dir(&sd)).expect("the key was made at the first send");
    let public = key.public_b64();
    let reqs = seen.lock().unwrap().clone();
    assert_eq!(reqs.len(), 2);
    check_challenge(&reqs[0], &public);
    let text = check_package(&reqs[1], "crash", &public);

    let created: u64 = text.split(r#""created":"#).nth(1).unwrap().split(',').next().unwrap().parse().unwrap();
    assert!((SERVER_NOW..=SERVER_NOW + 5).contains(&created), "created comes from the server's now: {created}");
    let p = crash::prepare(&crash::read(&pending[0].1).unwrap(), local_now()).unwrap();
    let body = wire::crash_body(&wire::os_name(), &p.summary, &p.log);
    assert_eq!(text, wire::package("crash", "0.1.0 (cf719092)", &public, NONCE, created, &body), "byte-exact package");
    assert!((wire::CRASH_MIN..=wire::CRASH_MAX).contains(&text.len()));
    let log_b64 = text.split(r#""log":""#).nth(1).unwrap().trim_end_matches(r#""}}"#);
    let log = String::from_utf8(wire::b64_decode(log_b64).unwrap()).unwrap();
    assert!(!log.contains('\r') && log.contains("DownTownSkateParkNightDLC") && !log.contains("ghp_ABC"));
    std::fs::remove_dir_all(&sd).ok();
}

#[test]
fn usage_end_to_end_against_a_local_server() {
    let sd = temp("usage");
    let mut st = State { usage_on: true, usage_since: local_now() - 2 * 86400, ..State::default() };
    st.counts.insert("game.minutes".into(), 95);
    st.counts.insert("game.launch".into(), 4);
    st.counts.insert("map.zen.load".into(), 2);
    st.counts.insert("not.on.the.list".into(), 9);
    let names = usage::Names::defaults();
    let (base, seen, server) = fake_server(2);
    let line = send_usage(&sd, &mut st, &base, &names);
    server.join().unwrap();
    assert_eq!(line, "Usage counts sent.");
    assert!(st.counts.is_empty() && st.sent_usage == 1);
    let public = key::load(&dir(&sd)).unwrap().public_b64();
    let reqs = seen.lock().unwrap().clone();
    check_challenge(&reqs[0], &public);
    let text = check_package(&reqs[1], "usage", &public);
    assert!(text.len() <= wire::USAGE_MAX);
    let body = text.split(r#""body":"#).nth(1).unwrap();
    assert!(body.ends_with(r#""counts":[["game.launch",4],["game.minutes",95],["map.zen.load",2]]}}"#), "{body}");
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    let (from, to, created) = (v["body"]["from"].as_u64().unwrap(), v["body"]["to"].as_u64().unwrap(), v["created"].as_u64().unwrap());
    assert!(from < to && to <= created && to - from <= 31 * 86400 && (2 * 86400 - 5..=2 * 86400 + 5).contains(&(to - from)));
    assert_eq!(send_usage(&sd, &mut st, &base, &names), "", "not due again within a day; no request is made");
    std::fs::remove_dir_all(&sd).ok();
}

#[test]
fn usage_stays_off_until_turned_on() {
    let sd = temp("usage-off");
    count(&sd, "game.launch", 1);
    assert!(State::load(&sd).counts.is_empty(), "nothing counted while off");
    let mut st = State::load(&sd);
    st.usage_on = true;
    st.save(&sd);
    count(&sd, "game.launch", 2);
    count_map(&sd, &sd, "MegaPark");
    count_map(&sd, &sd, "NotAMap");
    let st = State::load(&sd);
    assert_eq!(st.counts.get("game.launch"), Some(&2));
    assert_eq!(st.counts.get("map.mega_park.load"), Some(&1));
    assert_eq!(st.counts.len(), 2);
    assert!(!State::default().usage_on && !State::default().crash_always, "both off by default");
    std::fs::remove_dir_all(&sd).ok();
}

#[test]
fn map_loads_from_the_game_are_counted_once() {
    let sd = temp("map-loads");
    let mut st = State::load(&sd);
    st.usage_on = true;
    st.save(&sd);
    std::fs::write(map_loads_file(&sd), "DownTown\nUniversity\n\nDownTown\nMyOwnMap\n").unwrap();
    count_map_loads(&sd, &sd);
    let st = State::load(&sd);
    assert_eq!(st.counts.get("map.downtown.load"), Some(&2));
    assert_eq!(st.counts.get("map.university.load"), Some(&1));
    assert_eq!(st.counts.len(), 2, "maps the table does not know are not counted");
    assert!(!map_loads_file(&sd).exists(), "the list is deleted after counting");
    count_map_loads(&sd, &sd);
    assert_eq!(State::load(&sd).counts.get("map.downtown.load"), Some(&2), "no list, nothing counted");
    std::fs::remove_dir_all(&sd).ok();
}

#[test]
fn daily_limits() {
    let mut st = State::default();
    for _ in 0..CRASH_PER_DAY {
        assert!(st.may_send("crash", "20261224"));
        st.note_sent("crash", "20261224");
    }
    assert!(!st.may_send("crash", "20261224"));
    assert!(st.may_send("usage", "20261224"));
    st.note_sent("usage", "20261224");
    st.note_sent("usage", "20261224");
    assert!(!st.may_send("usage", "20261224"));
    assert!(st.may_send("crash", "20261225") && st.may_send("usage", "20261225"), "a new day starts over");

    let sd = temp("limit");
    let crashes = sd.join("CrashReports");
    std::fs::create_dir_all(&crashes).unwrap();
    std::fs::write(crashes.join("report-6-1.txt"), crash::SAMPLE).unwrap();
    let mut st = State::default();
    let p = scan(&sd, &mut st, std::slice::from_ref(&crashes));
    st.day = jiff::Zoned::now().strftime("%Y%m%d").to_string();
    st.sent_crash = CRASH_PER_DAY;
    let line = send_crash(&sd, &mut st, "http://127.0.0.1:9", &p[0].0, &p[0].1);
    assert!(line.starts_with("Not sent: 10 crash reports"), "{line}");
    assert!(key::load(&dir(&sd)).is_none(), "no key, no request when over the limit");
    std::fs::remove_dir_all(&sd).ok();
}

#[test]
fn dev_builds_tests_and_ci_never_send() {
    assert_eq!(base_url(Some("build 57"), None, false, false, false), Ok(BASE_URL.to_owned()));
    assert!(base_url(Some("build 57"), None, false, true, false).is_err(), "test run");
    assert!(base_url(Some("build 57"), None, true, false, false).is_err(), "CI");
    assert!(base_url(Some("build 57"), None, false, false, true).is_err(), "debug build");
    assert!(base_url(None, None, false, false, false).is_err(), "no build id");
    assert!(base_url(Some("dev"), None, false, false, false).is_err());
    assert!(base_url(Some("0"), None, false, false, false).is_err());
    assert_eq!(base_url(None, Some("http://127.0.0.1:8080/"), false, true, true), Ok("http://127.0.0.1:8080".to_owned()));
    assert!(base_url(Some("build 57"), Some("https://submit.hails.app.evil.example"), false, false, false).is_err());
    assert!(base_url(Some("build 57"), Some("https://submit.hails.app"), false, false, false).is_err(), "the override is for local tests only");
    assert!(current_base().is_err() || std::env::var(URL_ENV).is_ok(), "this test run itself cannot reach the real site");

    let sd = temp("dev");
    let crashes = sd.join("CrashReports");
    std::fs::create_dir_all(&crashes).unwrap();
    std::fs::write(crashes.join("report-7-1.txt"), crash::SAMPLE.replace("profile=release", "profile=debug")).unwrap();
    let mut st = State::default();
    assert!(scan(&sd, &mut st, std::slice::from_ref(&crashes)).is_empty(), "a dev build's crash is never offered");
    assert_eq!(st.crashes.get("report-7-1.txt").map(String::as_str), Some("dev"));
    std::fs::remove_dir_all(&sd).ok();
}
