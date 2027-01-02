<h1 align="center">Rusty Trucks</h1>

<p align="center">
  <img src="docs/images/logo.png" alt="The Rusty Trucks logo: a skateboard with a pink and purple night sky under it" width="260">
</p>

<p align="center">
  <a href="https://github.com/Hailey-Ross/rusty-trucks/actions/workflows/rusty-trucks-win.yml"><img src="https://github.com/Hailey-Ross/rusty-trucks/actions/workflows/rusty-trucks-win.yml/badge.svg" alt="Rusty Trucks Windows build"></a>
  <a href="https://github.com/Hailey-Ross/rusty-trucks/actions/workflows/rusty-trucks-linux.yml"><img src="https://github.com/Hailey-Ross/rusty-trucks/actions/workflows/rusty-trucks-linux.yml/badge.svg" alt="Rusty Trucks Linux build"></a>
  <a href="https://github.com/Hailey-Ross/rusty-trucks/actions/workflows/rusty-trucks-macos.yml"><img src="https://github.com/Hailey-Ross/rusty-trucks/actions/workflows/rusty-trucks-macos.yml/badge.svg" alt="Rusty Trucks macOS build"></a>
</p>

<h3 align="center"><a href="https://hailey-ross.github.io/rusty-trucks/">Want to play? Go to the Rusty Trucks website</a></h3>

<p align="center">It's the easiest place to start: <a href="https://hailey-ross.github.io/rusty-trucks/start.html">how to install and play</a> and <a href="https://hailey-ross.github.io/rusty-trucks/disc.html">how to copy your disc to your PC</a>, step by step. This page is for the details behind it.</p>

Rusty Trucks is a Rust and Bevy rewrite of Skate 3 that you play with your own copy of the game: a living city to skate through, Skate 3's own menus, the instant replay, your DLC, career mode and challenges. The `hails-additions` branch is the rolling build, so whatever I'm working on lands here first.

> **Heads up: this is an early alpha.** Things will break, and I'd love to hear about it when they do. See [what to test](docs/what-to-test.md). You'll need your own Skate 3 for Xbox 360, as a disc image or a folder copied from your disc; no game files are included here.

## Play it

<p align="center">
  <img src="docs/images/screenshots/launcher-home.png" alt="The Skate launcher, made to look like the screen of an old camcorder, showing Skate 3 ready to play" width="560">
</p>

1. [Copy your disc to your PC](https://hailey-ross.github.io/rusty-trucks/disc.html), if you haven't yet.
2. Download `skate-launcher.zip` from the **[hails-additions release](https://github.com/Hailey-Ross/rusty-trucks/releases/tag/hails-additions)** and extract it.
3. Start `INSTALL.bat` on Windows, `INSTALL.command` on macOS, or `sh install.sh` on Linux, and show it your game.

You need Windows 10 or 11, Linux or an Apple Silicon Mac, a controller, and about 15 GB free. Every step with pictures is [on the website](https://hailey-ross.github.io/rusty-trucks/start.html). Steam, RecompLauncher and playing without the launcher are in [Installing: the details](docs/installing.md).

## What's in it

<p align="center">
  <img src="docs/images/screenshots/ramp-wave-grind.jpg" alt="Grinding along the top of the wave ramp" width="400">
  <img src="docs/images/screenshots/ramp-giant-board-grind.jpg" alt="Grinding a giant skateboard" width="400">
</p>

| Feature | What it does |
|---|---|
| **[A living world](docs/features.md#a-living-world)** | NPC skaters, pedestrians, traffic you can skitch, props you can push and carry |
| **[Career and challenges](docs/features.md#career-mode-and-challenges)** | From the intro movie to your team: races, contests, films, photos, own the lot, Skate 101 |
| **[Skate 3's own menus](docs/features.md#skate-3s-own-menus)** | Pause menu, Trick Guide, Challenge Map, Skate Profile, in [six languages](docs/features.md#languages) |
| **[Create-a-Skater](docs/features.md#create-a-skater)** | Skate 3's own screen, with your style and gestures |
| **[skate.Park building](docs/features.md#skatepark-building)** | Build and save your own parks with the Object Dropper |
| **[Instant replay](docs/features.md#instant-replay)** | The last 90 seconds of the whole world, the editor, and Save to PC |
| **[Your DLC](docs/features.md#your-dlc)** | The maps and parks from the packs you own |
| **[Sound and music](docs/features.md#audio)** | Skate 3's audio engine and soundtrack, your own songs, and a [stream-safe mode](docs/features.md#stream-safe-mode) |
| **[New ramps](docs/features.md#new-ramps-made-with-a-mod) and [boards](docs/features.md#your-own-board-made-with-a-mod)** | Example mods with eight ramps to drop anywhere, and a board you can build your own way |
| **[New cars](docs/features.md#new-cars-made-with-a-mod)** | A sedan, a wagon, a hatchback and an SUV that aren't from the disc |
| **[Skate 2 and skate.](docs/features.md#skate-2-and-skate)** | The two older games from your own Xbox 360 discs. New and very early |

There's more in [the full list](docs/features.md), like controller rumble, free play and world shading.

## What I'm aiming for

- **It should feel like Skate 3.** I port systems from Skate 3's own code instead of guessing.
- **Your disc, your game.** Everything from the game comes from your own disc. None of it is in this repository.
- **Made to be modded.** Every system can be changed from Lua, and there are example mods to start from.
- **Show the work.** Every change has a [write-up](docs/hails-additions/README.md) with its evidence and tests.

[More about these goals](docs/goals.md), and where the name comes from.

## Help out

- **Test it:** [what to test](docs/what-to-test.md) has a list to pick from and shows how to send a report.
- **See what's next:** [what I'm working on](docs/roadmap.md) is the plan, with what's done checked off.
- **Make a mod:** start with the examples in [`mods/`](mods).
- **Change the code:** [building it yourself](docs/building.md) covers Windows, Linux and macOS.

## Credits

Rusty Trucks started from the [Skate 3 Rust Engine](https://github.com/SK8-ENGINE/skate-3-rust-engine) by dumbad and its contributors, and it wouldn't exist without their work. Before it, **dumbad** spent more than two years reverse engineering Skate 3. The whole story, everyone who built it, and how AI tools were used are in [History and credits](docs/history-and-credits.md).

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
