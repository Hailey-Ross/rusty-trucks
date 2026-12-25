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

## Verification

- The manifest validates against the published schema (`https://recomplauncher.com/schema/recomplauncher.json`, draft 7) with `jsonschema` 4.26: 0 errors.
- `py -3.13 -m unittest tools.test_recomplauncher_prepare`: 6 tests (protocol lines, the fraction never going back or reaching 1 early, wrong-input for a missing copy, another file and a folder without the game content, the manifest's programs being in the repo).
- `tools/setup.py --task tools/recomplauncher_prepare.py ... --source=<missing .iso>` printed the `wrong-input game` line and exited 1, so the exit code passes through `--task`.
- Not run yet: a real setup from RecompLauncher, the `.cmd` and `.sh` wrappers inside a built package, Proton.

## Open questions

- **Saves.** Settings and career saves live in `data/installations/<id>/settings`, and the id changes on every refresh (`install.py` `uuid.uuid4()`). The manifest's `saves` allows `*` only in the last part of a path, so they cannot be listed; without `saves` the launcher backs up nothing. Fix: keep settings in a fixed folder (or honor `RECOMPLAUNCHER_DATA`), then add `saves`.
- **Writes outside the game folder.** Crash reports (`crash_report.rs`) and imported characters (`custom_models.rs`) go to `%LOCALAPPDATA%\Skate3RustEngine`, which the guide does not allow.
- **ISO downloads.** Setup from an ISO downloads extract-xiso (`install.py` `XISO_URL`) on Windows; the guide wants everything in the release file.
- **Pre-release.** Our only release (`hails-additions`) is a pre-release; the guide treats pre-releases as betas and keeps normal players on the latest full release.
- **Linux package.** The guide prefers one AppImage; a tarball is the fallback it accepts. Setup there needs the system's Python with numpy and Pillow.
- **Title ID for every region.** `454108E6` is read from our DLC code; whether every region's disc carries it is not checked.
- **Vulkan version.** The `1.0` in `system` is the lowest version the renderer library accepts (wgpu-hal 27, `adapter.rs`); the launcher only checks that a Vulkan driver is there.
- **Settings in the launcher.** Our settings files are JSON inside the changing installation folder, so `config` / `settings` wait for the same fixed folder as saves. Candidates then: window mode, resolution and frame rate from `settings/graphics.json`.
