# What I'm aiming for

[Back to the README](../README.md)

## What it is

Rusty Trucks is one new engine for the skate. series: skate., Skate 2 and Skate 3, on your PC, from your own copies of the games. It's written from scratch in Rust with Bevy. Skate 3 is the furthest along, with its career, challenges, parks and replays. Skate 2 and the first Skate are new and very early. The `hails-additions` branch is the rolling build, so whatever I'm working on lands here first.

## The goals

- **Each game should feel like itself.** The first Skate should ride, look and sound like the first Skate, and not like Skate 3 in an older city. I port systems from each game's own code and data instead of guessing how they work (Skate 3's is read through the [skate3recomp](https://github.com/mchughalex/skate3recomp) recompilation and Ghidra). Anything I haven't worked out yet is marked "NOT RETAIL YET" until I have.
- **Your disc, your game.** The values, models, sounds and menu movies come from your own disc during setup. Nothing from the games lives in this repository. Each game keeps its own files, so you can have one of them or all three.
- **Made to be modded.** Every system gets a Lua entry point (the mod SDK, API 2) from day one, and the disc's values are just defaults a mod can change. Every mod says which game it's for, so a mod for one game never breaks another. The example mods that come with the game are for Skate 3 today: new cars, your own board and new ramps. They're off until you turn them on.
- **On as many machines as possible.** Windows, Linux and macOS today, and lower-end machines over time, starting with the Steam Deck.
- **Ready for skating together.** New systems are written so they can be shared between players later. There's no multiplayer yet, but I don't want to paint us into a corner.
- **Show the work.** Every change gets a write-up in [`docs/hails-additions/`](hails-additions/README.md) with the evidence and the tests, so anyone can check it or build on it.

## Where it comes from

It started from the [Skate 3 Rust Engine](https://github.com/SK8-ENGINE/skate-3-rust-engine) by dumbad and its contributors, and it wouldn't exist without their work. That project has been quiet since October 2026, so Rusty Trucks now carries on as its own project, under the same license and with full credit to everyone who built the engine ([History and credits](history-and-credits.md)). The engine was made for Skate 3 alone; since the end of 2026 it's being opened up to the whole series.

## Why the name?

It's written in Rust, and trucks are the bits that hold your wheels on. It felt right.
