# 50. RecompLauncher support (recomplauncher.json)

## Problem

Request: upstream issue SK8-ENGINE/skate-3-rust-engine#70 asked for RecompLauncher support. RecompLauncher (and Quiver, which reads the same file) installs a game from its GitHub release and sets it up from the player's disc, but only when the release carries a `recomplauncher.json` that says how.

## Change

- `recomplauncher.json` at the repo root, copied to the top of every release package next to the game (the guide's "Where the file goes": "at the top of your release zip, next to your executable"; "One folder on top is fine", so our packages keep their `skate3rust-<target>/` folder).
- Easy Setup asks for the game (`inputs`): an Xbox 360 `.iso` or the extracted game folder with `default.xex`, checked by the Xbox 360 title ID `454108E6` (`tools/asset_pipeline/stfs.py` `SKATE3_TITLE`, the title our DLC check reads from Skate 3's packages).
- Setup step (`prepare`): `recomplauncher-setup.cmd` (Windows) or `recomplauncher-setup.sh` (Linux, macOS) with `--source=<the picked copy>`. Both run `tools/recomplauncher_prepare.py`: on Windows through the packaged `support/skate3setup.exe --task`, elsewhere with `python3`. It converts into `data/` beside the game, the same place the game and the Skate launcher use (`crates/skate-game/src/setup.rs` `root.join("data")`), with the same conversion as headless setup (`customiser_setup.install`, a refresh when `data/installation.json` exists).
- It prints the launcher's protocol: `progress <0-1> <text>` for every setup message. Only the maps stage is counted (`install.py` `report.progress`), so the fraction follows it (scaled to 0.95), never goes back, and reaches 1 when setup is done. A copy that is not a Skate 3 ISO or game folder, or a different edition than the one this install was set up with, prints `wrong-input game <reason>` and exits 1; other failures print the reason last and exit 2.
- `done`: `{install}/data/installation.json`, which setup writes last (`install.py` `marker.replace`).
- Play (`start`): `skate3rust.exe` on Windows, `PLAY.sh` on Linux and macOS (it finds `data/` and passes `--assets`), `"opens": "game"`.
- `folders.logs` (`{install}/logs`: refresh logs, `setup.rs` `refresh_log`, and `PLAY.sh` session logs) and `folders.mods` (`{install}/mods`, `modding/mod.rs` beside the game) with an Open Mods Folder button.
- `system`: Windows 10 (README), Vulkan on Windows and Linux (`app.rs` `Backends::VULKAN`), a Windows processor with FMA3 (`Build-Release.ps1` `+fma`), 15 GB (README), and the Python need on Linux and macOS (`SETUP.sh`).

The Windows path through `--task` skips setup.py's long-paths UAC prompt (`enable_long_paths`), so the launcher's step never asks for administrator rights (the guide's "Not allowed" list). Deep install folders can then lose optional characters, as when the prompt is declined.

## Files

- `recomplauncher.json`, `recomplauncher-setup.cmd`, `recomplauncher-setup.sh`
- `tools/recomplauncher_prepare.py`, `tools/test_recomplauncher_prepare.py`
- `scripts/Build-Release.ps1` (copies the manifest and the `.cmd`, runs the test), `.github/workflows/rusty-trucks-unix-build.yml` (packs the manifest and the `.sh`, runs the test), `.gitattributes` (`*.cmd` CRLF)
- Launcher data folder: `crates/skate-game/src/user_settings.rs` (`launcher_data`), `crash_report.rs`, `custom_models.rs`, `multiplayer/appearance.rs`
- Bundled setup tools: `tools/bundle_setup_tools.py`, `tools/licenses/vgmstream-cli.txt`, `tools/asset_pipeline/install.py` (`bundled_tools`, `download`), `tools/asset_pipeline/test_dependency.py`

## Verification

- The manifest validates against the published schema (`https://recomplauncher.com/schema/recomplauncher.json`, draft 7) with `jsonschema` 4.26: 0 errors.
- `py -3.13 -m unittest tools.test_recomplauncher_prepare`: 6 tests (protocol lines, the fraction never going back or reaching 1 early, wrong-input for a missing copy, another file and a folder without the game content, the manifest's programs being in the repo).
- `tools/setup.py --task tools/recomplauncher_prepare.py ... --source=<missing .iso>` printed the `wrong-input game` line and exited 1, so the exit code passes through `--task`.
- `py -3.13 -m unittest tools.asset_pipeline.test_dependency`: 5 tests, two new (a bundled archive with the pinned SHA-256 is used with no download; one with another digest is ignored).
- skate-game tests `user_settings:: crash_report:: custom_models:: multiplayer::` (release): 27 passed, 0 failed, 4 ignored, including the new `launcher_data_needs_a_non_empty_value`.
- `tools/bundle_setup_tools.py` for Windows and Linux: fetched the four pinned archives (extract-xiso 23 KB / 22 KB, vgmstream 4.3 MB / 3.4 MB) and wrote both license files for each platform.
- Not run yet: a real setup from RecompLauncher, the `.cmd` and `.sh` wrappers inside a built package, Proton.

## Open questions

- **Saves.** Solved: settings and career saves now live in `data/settings` beside the installations folder, which survives Refresh Game Files (doc 08, "Settings folder that survives a refresh"), and the manifest lists it as `"saves": ["{install}/data/settings"]`.
- **Writes outside the game folder.** Solved for launcher starts: the launcher passes its data folder (`{install}/recompdata`) as `RECOMPLAUNCHER_DATA`, and when it is set crash reports go to `crash-reports`, imported characters to `custom-characters` and the online appearance cache to `cache` inside it (`user_settings::launcher_data`; `crash_report.rs`, `custom_models.rs`, `multiplayer/appearance.rs`). Started any other way, they stay in `%LOCALAPPDATA%\Skate3RustEngine` and the temp folder as before. The Skate launcher's crash report sender does not look in `recompdata`; under RecompLauncher the launcher's own crash report is the way to send one.
- **Tool downloads.** Solved: setup downloaded extract-xiso (ISO only) and vgmstream (every setup) from GitHub. The Windows and Linux packages now carry the same pinned archives in `bundled-tools` (Windows: `support/bundled-tools`, beside the setup exe) with their licenses in `licenses/` (`tools/bundle_setup_tools.py`, called by `scripts/Build-Release.ps1` and the Linux package step), and `install.py` `download` copies a bundled archive whose SHA-256 matches the pin instead of downloading. macOS keeps using Homebrew's tools. vgmstream's Linux archive has no license file, so its license is kept in `tools/licenses/vgmstream-cli.txt` (the COPYING of the same release's Windows archive).
- **One-time settings move.** The guide asks games that move their data not to copy old files over on first start. Ours (doc 08) copies `installations/<id>/settings` to `data/settings` once, inside the game folder; a fresh RecompLauncher install has no old folder, so nothing is copied there. Whether the reviewers accept the copy code as it is, or want it gone before listing, is not known.
- **Pre-release.** Solved (2026-12-25): `hails-additions` is now the early alpha's full release, marked latest (`tools/publish_branch.py` `FULL_RELEASES`); other branch builds and `hails-additions-patches` stay pre-releases, so the launcher's "latest full release" is always the hails-additions build.
- **Linux package.** The guide prefers one AppImage; a tarball is the fallback it accepts. Setup there needs the system's Python with numpy and Pillow.
- **Title ID for every region.** `454108E6` is read from our DLC code; whether every region's disc carries it is not checked.
- **Vulkan version.** The `1.0` in `system` is the lowest version the renderer library accepts (wgpu-hal 27, `adapter.rs`); the launcher only checks that a Vulkan driver is there.
- **Settings in the launcher.** Our settings files are JSON inside the changing installation folder, so `config` / `settings` wait for the same fixed folder as saves. Candidates then: window mode, resolution and frame rate from `settings/graphics.json`.
