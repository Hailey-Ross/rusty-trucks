<h1 align="center">Rusty Trucks</h1>

<p align="center">
  <img src="docs/images/rusty-trucks-board.svg" alt="The Rusty Trucks skateboard" width="560">
</p>

<p align="center">
  <a href="https://github.com/Hailey-Ross/rusty-trucks/actions/workflows/rusty-trucks-win.yml"><img src="https://github.com/Hailey-Ross/rusty-trucks/actions/workflows/rusty-trucks-win.yml/badge.svg" alt="Rusty Trucks Windows build"></a>
  <a href="https://github.com/Hailey-Ross/rusty-trucks/actions/workflows/rusty-trucks-linux.yml"><img src="https://github.com/Hailey-Ross/rusty-trucks/actions/workflows/rusty-trucks-linux.yml/badge.svg" alt="Rusty Trucks Linux build"></a>
  <a href="https://github.com/Hailey-Ross/rusty-trucks/actions/workflows/rusty-trucks-macos.yml"><img src="https://github.com/Hailey-Ross/rusty-trucks/actions/workflows/rusty-trucks-macos.yml/badge.svg" alt="Rusty Trucks macOS build"></a>
</p>

Rusty Trucks is a Rust and Bevy rewrite of Skate 3 that you play with your own copy of the game. It's where I build and try out new things: a living city to skate through, Skate 3's own menus, the instant replay, your DLC, and now career mode and challenges. The `hails-additions` branch is the rolling build, so whatever I'm working on lands here first.

It started from the [Skate 3 Rust Engine](https://github.com/SK8-ENGINE/skate-3-rust-engine) by dumbad and its contributors, and it wouldn't exist without their work. That project has been quiet since October 2026, so Rusty Trucks now carries on as its own project, under the same license and with full credit to everyone who built the engine ([History and credits](#history-and-credits)).

Why the name? It's written in Rust, and trucks are the bits that hold your wheels on. It felt right.

> **Heads up: this is an early alpha.** Things will break, and I'd love to hear about it when they do (see [What to test](#what-to-test)). You'll need your own Skate 3 Xbox 360 disc image; no game files are included here.

## What I'm aiming for

- **It should feel like Skate 3.** I port systems from Skate 3's own code (read through the [skate3recomp](https://github.com/mchughalex/skate3recomp) recompilation and Ghidra) instead of guessing how they work. Anything I haven't worked out yet is marked "NOT RETAIL YET" until I have.
- **Your disc, your game.** Every value, model, sound and menu movie comes from your own disc during setup. Nothing from the game lives in this repository.
- **Made to be modded.** Every system gets a Lua entry point (the mod SDK, API 2) from day one, and the disc's values are just defaults a mod can change. If you want to build something on top of it, I want that to be easy. An example mod, BetterCarsExample, comes with the game: it adds new cars to the traffic and its files show how to add your own. It is off until you turn it on in the mods list.
- **Ready for skating together.** New systems are written so they can be shared between players later (stable ids, events that can go over a network). There's no multiplayer yet, but I don't want to paint us into a corner.
- **Show the work.** Every change gets a write-up in [`docs/hails-additions/`](docs/hails-additions/README.md) with the evidence and the tests, so anyone can check it or build on it.

## Getting started

The easiest way in is the Skate launcher:

<p align="center">
  <img src="https://raw.githubusercontent.com/Hailey-Ross/rusty-trucks/pr-assets/launcher/01-camcorder-lcd-panel.gif" alt="The Skate launcher: a camcorder's LCD panel swings open, shows the HOME menu and folds shut" width="640">
</p>

1. Grab `skate-launcher.zip` from the **[hails-additions release](https://github.com/Hailey-Ross/rusty-trucks/releases/tag/hails-additions)** and extract it into a folder of its own.
2. Install it: on Windows double-click `INSTALL.bat`, on macOS `INSTALL.command`, and on Linux open a terminal in the folder and type `sh install.sh`. It downloads the Skate launcher for your computer and starts it.
3. Pick a game folder and your Skate 3 ISO (or an extracted folder with `default.xex`). Your first play downloads the newest build and converts your disc once, so give it a little while.
4. After that it keeps itself up to date and saves a session log for every game you play.

The launcher ([`tools/steam-launcher`](tools/steam-launcher/README.md)) is styled after the flip-out screen of a mid-2000s camcorder ([how it's made](docs/hails-additions/41-launcher-camcorder-viewfinder.md#change)). Add it to Steam as a non-Steam game and you can start everything from the couch with a controller. It can also run upstream `main`, open pull requests, the recomp and retail Skate 3 in RPCS3 side by side, which is handy when you want to compare.

Rather skip the launcher? On Windows, download `skate3rust-windows-x64.zip` from the same release, extract it and start `PLAY-WITH-LOG.bat`; Linux and macOS have their own packages there. The game doesn't update itself, so download the new ZIP when you want a newer build. The full setup guide is in the [release notes](https://github.com/Hailey-Ross/rusty-trucks/releases/tag/hails-additions).

Using RecompLauncher? Every package carries a `recomplauncher.json`, so it can install the game, convert your disc and start it for you ([details](docs/hails-additions/50-recomplauncher.md)).

You'll need Windows 10 or 11 (64-bit), Linux (64-bit) or macOS (Apple Silicon), a controller (Xbox, PlayStation, Switch or generic) and about 15 GB free. Linux and macOS are new and nobody has played them yet, so I'd love to hear how they go.

## What's in so far

Everything here is in the `hails-additions` build, and the [release notes](https://github.com/Hailey-Ross/rusty-trucks/releases/tag/hails-additions) go into detail on each one.

- **A living world:** NPC skaters riding Skate 3's recorded lines, pedestrians going about their day (benches, phone calls, warnings, chases) who stop to watch and cheer when you skate well, traffic you can skitch, and props you can push, carry and grab.
- **Skate 3's own menus:** the pause menu, Game Settings, the Trick Guide with its 3D demo, Extras with cheat codes, Skate Profile and the Challenge Map.
- **Free Play:** Spawn Skater (play as someone else, or call up to three skaters to ride with you), traffic and pedestrian density, and the HUD minimap.
- **The loading screen:** Skate 3's tips screen, with Coach Frank and your career stats, while a map loads.
- **Instant replay:** the last 90 seconds of the whole world with sound, the replay editor, and Save to PC.
- **Your DLC:** the DLC maps, Challenge Map folders, skate.Park layouts and teleporters from the packs you own.
- **World shading:** Skate 3's lightmaps and shaders for fences, signs, billboards, traffic lights and trees, and props that sit in a building's or bridge's shade the way they do in Skate 3. New and not play-tested yet: Skate 3's glow around bright spots, and shirts, jackets and hair that move as you skate.
- **Audio:** Skate 3's audio engine, ported natively, with audio modding.
- **Music:** Skate 3's soundtrack from your disc, the Music Player (Playlist Mode or Interactive Mode with the map's music zones and race music), and Custom Music to play your own songs.
- **Stream-safe mode:** for streaming and recording. In the launcher, go to **Tools** and press **Stream-safe mode**: it downloads free-to-use music (every artist credited), plays it instead of the soundtrack, and writes a `CREDITS.txt` you can paste into your stream or video description. The Music Player lists those songs so you can pick one or turn some off, and the Guide / F1 / Esc menu gets a **Skip Song** button while they play.
- **Career mode and challenges** (still being built, on by default; you can switch it off in the Opt-Ins): own the spot, races, contests, follow the leader, films, photo shoots, 1-Ups, Hall of Meat and all 12 Skate 101 tutorials, signed up for the Skate 3 way (D-pad Up, or Sign Up on the Challenge Map), with the career, your team and the Skate Profile page. A new career starts like Skate 3's: the intro movie, Press Start and the welcome (difficulty, camera, team name, Coach Frank, the preset skaters). Your career photos end up on the magazine page and on billboards around the city, and each lesson opens with Skate 3's demo scene, seen through its depth of field and fisheye lens. The challenge checklist works like Skate 3's: goals light up in Skate 3's order, ticks appear as you finish them, and counting goals show their count with Skate 3's tick sound. Hall of Meat challenges that ask for a points total now add up your bails toward it. **Own the lot** works the Skate 3 way: sign up for a lot and you get its list of activities (points, gaps, tag the spots, solo shots and trick lists), each with its goals. **Team contests and races** put you and the teammates you've gathered in your career against the other team, with team scores, team names and the team rows on the leaderboard. Team challenges open with Skate 3's team intro scene and end on its team results screen, contests have Skate 3's announcer, and leaving a contest's or activity's area fills the screen with static until you're put back. The Challenge Map lists each challenge's objectives the way Skate 3 does.
- **Controller rumble:** Skate 3's own riding rumble, from its rumble data: the wheels on each surface, the trucks and deck, powerslides, braking, landings, knocks to the body, pushing or holding a prop and off-board landings. It is off by default: turn on Vibration under **Game Settings** in the pause menu.
- **Create-a-Skater:** Skate 3's own screen, with the item grids, colors, face presets and shape sliders, tattoos, Edit Style (stance, style, posture, trucks and wheels) and your four gestures, which your skater shows as you pick them.
- **skate.Park building:** start a park empty or full, place and move its ramps, rails and ledges with the Object Dropper, and save your parks (new, not play-tested yet).
- **Characters:** faces that change expression, dirt after a bail, and the pros waiting at their challenges (new, not play-tested yet).
- **Languages:** menus and HUD in English, French, German, Italian, Spanish or Dutch, with French and German voices, from your own disc.
- **Every OS:** the game builds for Windows, Linux and macOS, and the Skate launcher is now one app for all three.
- **Opt-ins:** anything that's off by default or not quite Skate 3 lives in one place, the Opt-Ins section of the Guide / F1 / Esc menu.
- **Given back:** the audio engine, water, retail map spawns, trigger volumes, camera angles, SDL3 gamepads, grind bails at rail bends, see-through fences and the retail menus foundation started here and are also part of the original Skate 3 Rust Engine.

### New cars, made with a mod

The first cars that aren't from the disc are driving around the city. They come from **BetterCarsExample**, an example mod that's already in the download: a sedan, a wagon, a hatchback and an SUV, in 26 colors, some shiny and some matte. Turn it on in the mods list to see them in traffic, and open its files to see how to add your own.

<p align="center">
  <img src="docs/images/screenshots/bettercars-city-sedan.jpg" alt="The new white sedan driving around a bend in the city, another one behind it" width="400">
  <img src="docs/images/screenshots/bettercars-city-wagon.jpg" alt="The new red wagon on a city street" width="400">
  <img src="docs/images/screenshots/bettercars-city-hatchback.jpg" alt="The new blue hatchback driving downtown" width="400">
  <img src="docs/images/screenshots/bettercars-city-suv.jpg" alt="The new gray SUV coming around a corner downtown" width="400">
</p>

## What I'm working on

Right now the whole project is one push: **make the engine match Skate 3 as closely as possible.** Here's the plan:

- **Use everything on the disc.** I'm listing every file on the Skate 3 disc, checking which ones setup already converts, and closing the gaps. The biggest ones left:
  - [ ] Particle effects: landing dust, sliding dust, rolling pebbles and the deep water splash play now; steam, smoke and the rest of the world effects are next.
  - [x] Contest and challenge courses: setup exports them from your disc and they appear (with collision and rails) when their challenge or contest round starts.
  - [ ] Faces that move: skaters change expression as they ride, and in cutscenes (new, not play-tested yet)
  - [x] Menu and HUD text in French, German, Italian, Spanish and Dutch from your disc (pick one on the language screen at start, or in `data/settings/language.json`; [doc 52](docs/hails-additions/52-languages.md))
  - [x] The language screen at start, like Skate 3's
  - [ ] French and German speech (new, not play-tested yet)
  - [ ] The filmer's lines in film and photo challenges (new, not play-tested yet)
  - [ ] The color grading tables
- **Check what's already there.** I'm going back over everything built so far, mine and other people's, to find the parts that only look right: values somebody picked by eye, or logic that doesn't follow the game's own code. The living world (people, other skaters, cars), the skater's physics, and scoring and challenges come first; camera, audio, graphics, menus, replay, controls and props come after.
- **Career mode and challenges:** every challenge kind plays, and the career runs from Skate 3's intro to its photos and magazine. Next up:
  - [x] Own the lot activities get their real time limits (Rooftop Riot is 5 minutes). Setup was missing them for 145 challenges.
  - [x] Goals like "air over a dumpster"
  - [x] Team challenges: your teammates, team scores, the results screens and the team intro scenes
  - [x] The map tutorial screen, the magazine's text and team logo layers, and the challenge icons on the minimap
  - [ ] A full new career run from "Start your team!" through the first challenge
  - [x] The Challenge Map lists each challenge's objectives
  - [ ] Own the lot: the progress bar, and finishing a whole lot (new, not play-tested yet)
  - [ ] The short videos that open the replay editor and Hall of Meat the first time
  - [ ] The lesson demo camera starting where Skate 3's does
  - [ ] Challenges run Skate 3's own challenge scripts from your disc instead of rewritten copies. Setup already exports the 41 scripts, their data and their value tables, and the teleporters can already run on Skate 3's own teleport script (the Graph Teleporters opt-in, still in test); the other challenges come next.
- **NPC skaters:** finishing their landings, spins and grab releases.
- **Lower-end machines** (Steam Deck first, phones and Switch later; [doc 49](docs/hails-additions/49-lower-end-machines.md)): frame-time tests for the game and the launcher on the full PC and on 8 CPUs, and a new way to store textures.
  - [x] Frame-time tests and a first baseline
  - [x] The game sizes its worker threads to the CPUs Windows lets it use
  - [x] Keep map textures compressed the way Skate 3 did on the Xbox instead of unpacking them, on cards that support the newer texture path (DownTown about 88% less texture memory)
  - [x] No single huge texture upload in one frame at start-up
  - [ ] Check the newer texture path on unknown graphics cards before trusting it, and on the Steam Deck and Mac
  - [ ] Packed files for speech and menus, and loading character parts only when needed
- **Further out:** the rest of the Object Dropper (the other popups), and multiplayer.

Every change and its evidence is written up in [`docs/hails-additions/`](docs/hails-additions/README.md). Anything that doesn't match Skate 3 yet is marked "NOT RETAIL YET" there, so you can see exactly what's left.

## What to test

This is where you can help the most. A few things I'd love a second pair of eyes on:

- Map switches and Challenge Map teleports: does the loading screen show up and hand you back cleanly?
- Free Play's Spawn Skater and the minimap.
- The instant replay and its editor (Back / F6, then A). Does your replay look like what you actually did?
- DLC maps and teleporters, if you own the packs.
- Pedestrians and NPC skaters: anyone floating, getting stuck or riding backwards?
- Carrying and pushing props (hold RB next to a bench or bin). Does it feel like Skate 3?
- Skate 3's menus (press Start).
- Start a new career: does the intro and welcome feel like Skate 3's? Then ride up to any challenge and press D-pad Up: own the spot, a race, a contest, follow the leader, a film, a photo shoot or a Hall of Meat, and the Skate 101 tutorials. How close does it feel to the real thing?
- **New:** the Skate 101 lessons open with Skate 3's demo scene. Does it look like Skate 3's (the blur and the round, dark-cornered fisheye)?
- **New:** your career photos. Do they show up on the magazine page (with its text and team logo) and on the billboards?
- **New:** the challenge icons on the minimap. Do they match Skate 3's?
- **New:** the challenge checklist. Do the goals appear in the same order as Skate 3's, do the ticks show up when you finish one, and do counting goals ("3/5") count up with a tick sound?
- **New:** Hall of Meat challenges with a points total. Do your bails add up toward it, and does the challenge finish once you reach it? (Run **Refresh Game Files** in the launcher once first.)
- **New:** people and cars placed by Hall of Meat challenges. When one of these challenges starts, do its people (a reporter and camera crew, for example) appear and stand on their spots, do its cars drive their paths, and are they all gone after it ends? (Run **Refresh Game Files** once first.)
- **New:** the language screen when the game starts. Does it come up by itself on a black screen, before the logo video? Can you move through the languages and pick one, does the text change right away, and does it close by itself if you wait?
- **New:** the BetterCarsExample mod. Turn it on in the mods list and watch the traffic. Do the new cars show up in different colors, some shiny and some matte? Can you grab them, ride on them and grind them? Do they go away when you turn the mod off?
- **New:** NPC skaters reacting to your tricks. Do they react when you land a big trick, rather than all through a long line?
- **New:** Options > Music Player, and the soundtrack in Interactive Mode. Does the music feel like Skate 3's?
- **New:** Stream-safe mode (launcher > Tools). Do the songs and their names show up, can you pick and skip songs in the Music Player and with Skip Song, and does the soundtrack stay quiet everywhere (menus, replays, contests)?
- **New:** own the lot. Sign up for a lot on the Challenge Map: does its list of activities look like Skate 3's, and does each activity start with the right goals and clock? (Run **Refresh Game Files** in the launcher once first.)
- **New:** team contests and races, once your career has teammates. Do your teammates ride with you, and do the team scores and the leaderboard look like Skate 3's?
- **New:** team contests and races from start to end. Does the team intro scene play before the countdown, and do the team results screens show both teams the way Skate 3's do? (Run **Refresh Game Files** in the launcher once first.)
- **New:** the contest announcer and race speech. Does the announcer call the rounds, the new leader and the results, and does a racer say something when it passes you?
- **New:** leave a contest's area while it runs. Does the static grow over the screen and put you back inside, as in Skate 3?
- **New:** the newer map texture path. Do the maps look right, with sharp tree bark and nothing missing or flickering? If something looks wrong, set Graphics > Performance > Texture Path to Compatibility, see if it goes away, and tell me. (Run **Refresh Game Files** in the launcher once first.)
- **New:** props in shade. Push a bench or bin under a bridge or next to a tall building: does it darken like the ground around it?
- **New:** moving clothes and hair, and the glow around bright spots. Do shirts, jackets and hair swing naturally, and does the glow look like Skate 3's? (Run **Refresh Game Files** in the launcher once first.)
- **New:** the trick analyzer and the manual meter (pause menu, Learn > On Screen Help). Do they show the right thing for your tricks and manuals?
- **New:** the Hall of Meat score while you bail. For free skate, turn on Hall Of Meat Mode in Options > Game Settings first. Does it count up like Skate 3's?

**Found something?** Every game the launcher starts saves a session log (without the launcher, use `PLAY-WITH-LOG.bat`). Tell me which opt-ins were on and roughly when and where it happened, attach the log (and a short video if you can) to a [test report](https://github.com/Hailey-Ross/rusty-trucks/issues/new?title=Test%20report%3A%20), and I'll dig in. One problem per session makes it much easier to track down.

**Crash and usage reports:** the launcher can send a crash report for you. After a crash it shows you the report and asks first (**Send** or **Don't send**), and it takes out passwords, tokens and keys. Daily usage counts (game starts, minutes played, which maps load, setup runs, updates, crashes, mods on; no names, no files, no text) stay off unless you turn them on in **Tools > Crash and usage reports**, where you can also delete your report key. Nothing is sent from builds you make yourself.

## History and credits

Before this rewrite existed, **dumbad** spent more than two years reverse
engineering Skate 3 and building the tools needed to understand and work with
it. That meant countless hours digging through undocumented file formats,
animation data, and game interaction systems, then testing those discoveries
in the original game. Much of that work is collected in
[DumbadsSkate3ModdingTools](https://github.com/Ethanw05/DumbadsSkate3ModdingTools),
including tools for custom maps, meshes, collision, challenges, and DLC.

That research laid the groundwork for this project. Chasm later worked on a
recompilation and a custom renderer based on dumbad's earlier renderer work,
before moving into the Rust/Bevy rewrite. The rewrite's development time tells
only part of the story: the knowledge and tools it relies on took years of
work to establish.

The code of the original [Skate 3 Rust Engine](https://github.com/SK8-ENGINE/skate-3-rust-engine) comes from
[chasmlol](https://github.com/chasmlol), [Ethanw05](https://github.com/Ethanw05),
[dylan-gluck](https://github.com/dylan-gluck) and the other people in its
[contributor list](https://github.com/SK8-ENGINE/skate-3-rust-engine/graphs/contributors). Rusty Trucks keeps their
commits and copyright notices.

## AI usage

AI coding tools were used to develop this rewrite, but none of it would have
been possible without dumbad's extraordinary effort to reverse engineer the
original game. The AI had years of hard-earned research and working tools to
build on. Describing the project as simply “AI rewriting Skate 3” leaves out
the work that made it possible in the first place.

AI helped turn that knowledge into a new implementation; it does not replace
credit for discovering how the game works. This is still a work in progress,
and using original assets or showing working tricks does not mean every
system behaves exactly like the original.

## Build

On Windows, install Rust with the MSVC toolchain and LLVM in its default
location. Run `BUILD.bat` to build, then `PLAY.bat` to play. It opens your saved map; use the in-game menu to switch maps, or drag a `.skate` file onto `PLAY.bat`. An SDL3-compatible gamepad is required for gameplay;
Escape opens difficulty and graphics settings.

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
skate-setup path/to/Skate3.iso  # Once; also accepts an extracted default.xex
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

Development builds use a prepared asset set in `assets/private/` or the
installed asset directory. `scripts/Build-Release.ps1` builds the portable Windows
package and requires Python 3.13. GitHub Actions builds every push to
`hails-additions` and updates the release.

### Linux

Requires Rust, clang, cmake, patchelf, Python 3 with numpy and Pillow, and a
Vulkan driver. Run `./BUILD.sh` (`--dev` for the debug profile), then
`./SETUP.sh /path/to/skate3.iso` once (or pass `default.xex` from an extracted
game folder) to prepare the assets in `data/`, then `./PLAY.sh`. Setup runs
headless and downloads the Linux builds of the same pinned extract-xiso and
vgmstream releases (the release packages carry them, so a packaged setup
downloads nothing). The character importer and the Steam relay are Windows-only.

Custom animations and climbing support remain available, but no custom clips
are shipped. The included format-demo map is original procedural content.

Implementation notes are in [`docs/`](docs/). Patched Bevy dependencies and
their licenses are in [`vendor/`](vendor/). This is an unofficial project,
not affiliated with EA.

## Advanced diagnostics

Windows builds can record a performance timeline: run `TRACE_PLAY.bat`, or start the game with
`--trace <file.json>`.

## License

Copyright (c) 2026 dumbad and the Skate 3 Rust Engine contributors.
Unless otherwise noted, this project's original code is licensed under the
[GNU General Public License version 3 only](LICENSE) (`GPL-3.0-only`).
You may use, modify, and distribute it, including commercially. If you distribute
a modified version or a binary of the covered software, you must also make its
corresponding source available under GPLv3 and preserve the required notices.

Third-party code retains its existing licenses and copyright notices, including
the vendored Bevy crates and tooling under `tools/vendor/`. This license does
not grant rights to Electronic Arts' game code, data, assets, or trademarks,
or to content supplied by other map and mod authors.
