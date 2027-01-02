# Building it yourself

[Back to the README](../README.md)

You only need this to change the code. To play, use the [website's guide](https://hailey-ross.github.io/rusty-trucks/start.html).

## Windows

On Windows, install Rust with the MSVC toolchain and LLVM in its default
location. Run `BUILD.bat` to build, then `PLAY.bat` to play. It opens your saved map; use the in-game menu to switch maps, or drag a `.skate` file onto `PLAY.bat`. An SDL3-compatible gamepad is required for gameplay;
Escape opens difficulty and graphics settings.

That is Skate 3. To play Skate 2 or the first Skate from your build, use the launcher, or start
`bin\skate3rust.exe --game skate2 --source <path to its default.xex>` (`--game skate` for the first one). The path is only
needed the first time. Each game's converted files go to their own folder under `data/`.

## macOS and Linux with Nix

On Apple Silicon macOS and on x86_64 or aarch64 Linux, `nix develop` (Nix with
flakes enabled) provides Rust, the C/C++ compiler and linker, CMake for SDL3,
Python with the setup packages, extract-xiso, vgmstream, and the runtime libraries.
`flake.lock` pins these dependencies. On macOS it also supplies the Apple SDK:
engine builds use Nix's Clang and Mach-O linker, not the system Command Line
Tools or whichever SDK `xcrun` happens to select. Xcode-only profiling tools
remain optional system tools; run them outside this shell.

```sh
nix develop
skate-build
skate-setup path/to/Skate3.iso  # Once; also accepts an Xbox 360 USB stick or an extracted default.xex
skate-run                     # Builds if needed, then launches installed assets
```

If assets are already installed, skip setup. `skate-setup` builds the engine
before conversion and refreshes an existing installation. `skate-assets` prints
the prepared asset directory: `SKATE3_ASSETS` takes precedence, then checkout
`assets/`, then the installation recorded in `data/installation.json`.
Relative overrides are resolved from the checkout root.
`skate-run` forwards game arguments, for example `skate-run --test-world`.
These commands also work from checkout subdirectories, or without entering an
interactive shell: `nix develop -c skate-run`.

Build and run inside the shell: the game needs its Vulkan libraries and dynamic
Rust/Bevy libraries. Linux still requires a working graphical session and GPU
driver on the host. On macOS the renderer runs Vulkan through MoltenVK with
non-bindless materials; the shell disables MoltenVK fast-math, which otherwise
corrupts customizer skaters. No devenv, direnv, or system SDK override is needed.

On Linux, `skate-install` (inside the shell) builds a release package and links
it as `skate-play` in the checkout. Run `./skate-play/bin/skate-play [args]` from
the checkout root without `nix develop`: it resolves assets like `skate-assets`
and keeps mods beside the installation's settings (`SKATE3_MODS` overrides).
The link is a Nix GC root, so garbage collection keeps the game and its runtime
libraries but not the build toolchain; the GPU driver comes from the host.
Rerun `skate-install` after pulling changes.

When switching from a different compiler, an existing SDL CMake cache may reject
the change. Run `cargo clean -p sdl3-sys` once inside the shell, then `skate-build`;
the rest of the Rust build cache can stay.

## Release packages

Development builds use a prepared asset set in `assets/private/` or the
installed asset directory. `scripts/Build-Release.ps1` builds the portable Windows
package and requires Python 3.13. GitHub Actions builds every push to
`hails-additions` and updates the release.

## Linux without Nix

Requires Rust, clang, cmake, patchelf, Python 3 with numpy and Pillow, and a
Vulkan driver. Run `./BUILD.sh` (`--dev` for the debug profile), then
`./SETUP.sh /path/to/skate3.iso` once (or pass `default.xex` from an extracted
game folder) to prepare the assets in `data/`, then `./PLAY.sh`. Setup runs
headless and downloads the Linux builds of the same pinned extract-xiso and
vgmstream releases (the release packages carry them, so a packaged setup
downloads nothing). The character importer and the Steam relay are Windows-only.

## Good to know

Custom animations and climbing support remain available, but no custom clips
are shipped. The included format-demo map is original procedural content.

Implementation notes are in [`docs/`](.). Patched Bevy dependencies and
their licenses are in [`vendor/`](../vendor/). The program is still called `skate3rust`, whichever game it plays. This is an unofficial project,
not affiliated with EA.

## Advanced diagnostics

Windows builds can record a performance timeline: run `TRACE_PLAY.bat`, or start the game with
`--trace <file.json>`.
