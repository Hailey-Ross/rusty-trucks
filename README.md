<h1 align="center">Rusty Trucks</h1>

<p align="center">
  <img src="docs/images/logo.png" alt="The Rusty Trucks logo: a skateboard with a pink and purple night sky under it" width="260">
</p>

<p align="center"><b>Play skate., Skate 2 and Skate 3 on your PC, with your own copies of the games.</b></p>

<p align="center">
  <a href="https://github.com/Hailey-Ross/rusty-trucks/actions/workflows/rusty-trucks-win.yml"><img src="https://github.com/Hailey-Ross/rusty-trucks/actions/workflows/rusty-trucks-win.yml/badge.svg" alt="Rusty Trucks Windows build"></a>
  <a href="https://github.com/Hailey-Ross/rusty-trucks/actions/workflows/rusty-trucks-linux.yml"><img src="https://github.com/Hailey-Ross/rusty-trucks/actions/workflows/rusty-trucks-linux.yml/badge.svg" alt="Rusty Trucks Linux build"></a>
  <a href="https://github.com/Hailey-Ross/rusty-trucks/actions/workflows/rusty-trucks-macos.yml"><img src="https://github.com/Hailey-Ross/rusty-trucks/actions/workflows/rusty-trucks-macos.yml/badge.svg" alt="Rusty Trucks macOS build"></a>
</p>

<h3 align="center"><a href="https://hailey-ross.github.io/rusty-trucks/">Want to play? Go to the Rusty Trucks website</a></h3>

<p align="center">It's the easiest place to start: <a href="https://hailey-ross.github.io/rusty-trucks/start.html">how to install and play</a> and <a href="https://hailey-ross.github.io/rusty-trucks/disc.html">how to copy your disc to your PC</a>, step by step.</p>

Rusty Trucks is one new engine for the whole skate. series, written in Rust with Bevy. It reads the game from your own disc, then runs it natively on your PC: each game with its own city, skater, sounds and menus. One launcher starts them all, and everything is built to be modded.

## The games

| | Game | How far it is |
|:---:|---|---|
| <img src="docs/images/screenshots/skate-heelflip.jpg" alt="A heelflip in San Vanelona in the first skate." width="300"> | **[skate.](docs/features.md#skate)**<br>Xbox 360 | **Very early.** Free skating in San Vanelona, with people on the streets. |
| <img src="docs/images/screenshots/skate2-gvr.jpg" alt="Rolling past a ramp in New San Vanelona in Skate 2" width="300"> | **[Skate 2](docs/features.md#skate-2)**<br>Xbox 360 | **Very early.** Free skating in New San Vanelona, with people and traffic. |
| <img src="docs/images/screenshots/skate3-downtown.jpg" alt="Skating downtown in Skate 3" width="300"> | **[Skate 3](docs/features.md#skate-3)**<br>Xbox 360 | **The furthest along.** Three districts, career and challenges, parks, replays and your DLC. |

You only need one of them. The PlayStation 3 versions of Skate 2 and Skate 3 come after these.

> **Heads up: this is an early alpha.** Things will break, in all three games, and I'd love to hear about it when they do. See [what to test](docs/what-to-test.md). No game files are included here: you bring your own disc.

## Play it

<p align="center">
  <img src="docs/images/screenshots/launcher-games.png" alt="The launcher's list of games: Skate 3 is ready, Skate 2 and skate. were found" width="560">
</p>

1. [Copy your disc to your PC](https://hailey-ross.github.io/rusty-trucks/disc.html), if you haven't yet.
2. Download `skate-launcher.zip` from the **[latest release](https://github.com/Hailey-Ross/rusty-trucks/releases/tag/hails-additions)** and extract it.
3. Start `INSTALL.bat` on Windows, `INSTALL.command` on macOS, or `sh install.sh` on Linux.
4. Show the launcher your game and press **START/STOP**. The first start gets the game ready from your disc.

You need Windows 10 or 11, Linux or an Apple Silicon Mac, and a controller. Plan about 15 GB of free space for Skate 3, and about 12 GB for each of the others. Every step with pictures is [on the website](https://hailey-ross.github.io/rusty-trucks/start.html); Steam, RecompLauncher and playing without the launcher are in [Installing: the details](docs/installing.md).

## What you get

**In every game**

| | |
|---|---|
| **[One launcher](docs/installing.md#more-about-the-launcher)** | Finds your games, gets them ready and keeps the engine up to date |
| **[Your disc's own game](docs/features.md#in-every-game)** | Its city, skater, riding, sounds, score display and menus |
| **[Mods](docs/features.md#mods)** | Every mod is made for one game, so they never get in each other's way |
| **[Windows, Linux and macOS](docs/features.md#every-os)** | The same engine on all three |

**In Skate 3, so far**

<p align="center">
  <img src="docs/images/screenshots/ramp-wave-grind.jpg" alt="Grinding along the top of a wave ramp from an example mod" width="400">
  <img src="docs/images/screenshots/ramp-giant-board-grind.jpg" alt="Grinding a giant skateboard from an example mod" width="400">
</p>

| | |
|---|---|
| **[A living world](docs/features.md#a-living-world)** | Other skaters, pedestrians, traffic you can skitch, props you can push and carry |
| **[Career and challenges](docs/features.md#career-mode-and-challenges)** | From the intro movie to your team: races, contests, films, photos, own the lot, Skate 101 |
| **[Instant replay](docs/features.md#instant-replay)** | The last 90 seconds of the whole world, the editor, and Save to PC |
| **[Create-a-Skater](docs/features.md#create-a-skater) and [skate.Park](docs/features.md#skatepark-building)** | Your skater and your own parks |
| **[Menus](docs/features.md#menus) in [six languages](docs/features.md#languages)** | Pause menu, Trick Guide, Challenge Map, Skate Profile |
| **[Sound and music](docs/features.md#audio)** | The soundtrack, your own songs, and a [stream-safe mode](docs/features.md#stream-safe-mode) |
| **[Your DLC](docs/features.md#your-dlc)** | The maps and parks from the packs you own |
| **Example mods** | [Eight ramps](docs/features.md#new-ramps-made-with-a-mod), [your own board](docs/features.md#your-own-board-made-with-a-mod) and [four new cars](docs/features.md#new-cars-made-with-a-mod) |

There's more in [the full list](docs/features.md).

## What I'm aiming for

- **Each game should feel like itself.** I work from each game's own code and data instead of guessing.
- **Your disc, your game.** Everything from the games comes from your own discs. None of it is in this repository.
- **Made to be modded.** Every system can be changed from Lua, and there are example mods to start from.
- **Show the work.** Every change has a [write-up](docs/hails-additions/README.md) with its evidence and tests.

[More about these goals](docs/goals.md), and where the name comes from.

## Help out

- **Test it:** [what to test](docs/what-to-test.md) has a list for each game and shows how to send a report.
- **See what's next:** [what I'm working on](docs/roadmap.md) is the plan, with what's done checked off.
- **Make a mod:** start with the examples in [`mods/`](mods) or the [mod kit](tools/mod-kit/README.md).
- **Change the code:** [building it yourself](docs/building.md) covers Windows, Linux and macOS.

## Credits

Rusty Trucks started from the [Skate 3 Rust Engine](https://github.com/SK8-ENGINE/skate-3-rust-engine) by dumbad and its contributors, and it wouldn't exist without their work. Before it, **dumbad** spent more than two years reverse engineering Skate 3. Reading the discs of skate. and Skate 2 builds on the [Skate 3 Remaster](https://github.com/daytryan/S3R) project. The whole story, everyone who built it, and how AI tools were used are in [History and credits](docs/history-and-credits.md).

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

This is an unofficial project, not affiliated with EA.
