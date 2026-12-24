# 48. Crash and usage reports

Status: live in `hails-additions` (5fb6810d). submit.hails.app runs protocol v2 since 2026-12-24; a live test
from a stamped build sent one crash report and one usage package, and the server accepted both (every check
passed). The usage counter names match the server's list; usage stays off unless a player turns it on.

## Problem

When the game crashes on a player's PC, the game writes a crash report into
`%LOCALAPPDATA%\Skate3RustEngine\CrashReports` (the temp folder on Linux and macOS) and shows it, but nobody ever
sees it unless the player copies it somewhere by hand. There was also no way to learn which features and maps are
used.

## Change

The Skate launcher sends these reports to submit.hails.app, where only the game's author reads them. The game itself
is unchanged: it only drops the crash file, as before.

### What is sent and when

- **Crash report.** At every launcher start, the launcher looks for crash reports from the last 7 days it has not
  handled yet. For the newest one it shows a page with the four choices **Send**, **Don't send**, **Read the whole report**
  (opens the exact text) and **Always send crash logs**; the side panel explains the selected choice and shows the
  report's one-line summary. With **Always send crash logs**
  ON (off by default) it sends them without asking. Each report is offered once; "Don't send" keeps it on the PC.
  Package body: `{"os":..,"summary":..,"log":..}`.
  - `summary`: the first panic message of the report (else the game's exit line), printable ASCII only: a backslash
    becomes `/`, a double quote becomes `'`, the rest outside 0x20 to 0x7E is dropped, at most 200 characters.
  - `log`: the whole crash report as UTF-8 with `\n` line endings, base64, at most 256 KB. The crash's clock time
    is replaced by "Crashed about N minutes before this report was prepared".
- **Usage counts.** Only when the player turns **Usage counts** ON. Numbers only, once a day at most, for these
  names: `game.launch`, `game.minutes`, `game.crash`, `setup.run`, `setup.fail`, `launcher.update`,
  `mods.enabled`, `map.<slug>.load`. Counting starts when usage is turned on; turning it off clears the counts.
  The map table turns a map's file name into its slug (for example `DownTownSkateParkNightDLC` to
  `downtown_skatepark_night_dlc`), so no map file name is sent.

Where the launcher counts:

| Counter | When |
|---|---|
| `game.launch`, `game.minutes` | An engine game session ends (minutes rounded) |
| `mods.enabled` | A session started with the dev mods entry |
| `game.crash` | A new crash report is found |
| `setup.run`, `setup.fail` | Tools > First-time setup, Refresh game files, and the first disc conversion |
| `launcher.update` | The launcher updated its files or its program |
| `map.<slug>.load` | Each map the game loads: the launcher sets `SKATE_MAP_LOADS` to `map-loads.txt` in its state folder, the game adds the map's file name per load (startup and map switches, `map_transition.rs` `note_map_load`), and after the run the launcher counts the listed maps through the slug table and deletes the file. Maps not in the table (mod maps without a `reports-names.json` entry) are not counted |

### Limits

At most 10 crash reports and 2 usage packages a day per install (a local count; the server checks its own). A crash
package is 512 bytes to 360 KB; a usage package at most 32 KB with 1 to 200 counters, rising by name, no repeats, a
window (`from` to `to`) of at most 31 days.

### Never from a dev build, a test or CI

The launcher sends only when it is a release build with a real build id: CI builds it with `SKATE_BUILD_ID=build
<run number>` (rusty-trucks-win.yml, rusty-trucks-unix-build.yml). A debug build, a build without that id, a
`cargo test` run and any run with `CI` / `GITHUB_ACTIONS` set send nothing. A crash report from a game built in
the debug profile, with the dev-dynamic link or without a git revision is never offered. `SKATE_SUBMIT_URL`
points the launcher at a local test server (127.0.0.1, localhost or [::1] only); any other value is ignored.

### Scrubbing

Before anything is shown or sent, secrets are removed by value across the summary and the whole log, wherever
they appear: GitHub tokens (`ghp_`, `gho_`, `ghu_`, `ghs_`, `ghr_`, `github_pat_`), `Authorization` header values
and `Bearer` tokens, private key blocks, JSON web tokens, well-known API key shapes (AWS, Google, Slack, OpenAI
style), values after names like api_key, secret, password, token, session_token, steamLoginSecure, pin or
pairing_code, secret query parameters, passwords in URLs, and long hex blobs (128 characters or more, such as a
Steam auth ticket). Each becomes `[redacted]`. Everything else stays so bugs can be fixed: file paths, device ids,
stack traces, map and content names. A report that still looks like it holds a secret after scrubbing is not
sent. The crash report never holds save, picture or sound bytes.

### The install key

At the first send, the launcher makes one ECDSA P-256 key for this install. It is never
in the program. Windows keeps it encrypted for the user with DPAPI (`reports\install-key.dpapi` in the launcher's
state folder); Linux and macOS keep it in `reports/install-key` with mode 600. Each package is signed with it
(`X-NM-Signature`, r||s over SHA-256 of the exact bytes); the server knows the install only by the key's id.

### How to turn it off

Tools > Crash and usage reports: **Always send crash logs** OFF (the launcher then asks every time), **Usage
counts** OFF, or **Delete my report key** (both off, key and counts deleted). "Don't send" on the crash page sends
nothing.

### Files

- `tools/skate-launcher/src/submit/`: `wire.rs` (byte-exact package, charsets), `key.rs` (key, DPAPI / mode 600,
  signing), `scrub.rs`, `crash.rs` (finding and preparing crash reports), `usage.rs` (counter names, map table),
  `mod.rs` (state, limits, the challenge and send through curl, the `reports` text commands), `tests.rs`.
- `tools/skate-launcher/src/ui.rs`: the crash page at start, Tools > Crash and usage reports.
- `tools/skate-launcher/src/play.rs`, `selfupdate.rs`: the counters.
- `crates/skate-game/src/map_transition.rs`: `note_map_load`, the game's map-load list for the launcher.
- State: `reports/state.json` in the launcher's state folder (settings, counts, which reports were handled, the
  daily counts).

### Modding

The counter list and the map table are data: a `reports-names.json` next to the launcher
(`{"counters": [...], "maps": {"FileName": "slug"}}`) replaces the built-in ones. The server still refuses names
not on its own list, so a new name needs the server list updated too.

## Verification

Unit tests and two end-to-end tests against a small local server started inside the test (nothing reaches the
real site): `cargo test -p skate-launcher --locked` (40 passed, 0 failed, 2026-12-24). See the tests in `submit/`
for what each proves.

Pages checked on screen with `--snapshot <png> reports` and `--snapshot <png> crash` (2026-12-24): a dev build
(the switches say it sends nothing) and a build stamped `SKATE_BUILD_ID=build 9999` with a sample report in a
scratch `LOCALAPPDATA` and `SKATE_SUBMIT_URL` on a dead local port (nothing sent): the crash page shows all four
choices with the scrubbed summary, the reports page shows the waiting report.

## Open questions

- The usage names were approved on the server's list (protocol v2 section 11, 2026-12-24).
