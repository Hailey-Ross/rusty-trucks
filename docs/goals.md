# What I'm aiming for

[Back to the README](../README.md)

- **It should feel like Skate 3.** I port systems from Skate 3's own code (read through the [skate3recomp](https://github.com/mchughalex/skate3recomp) recompilation and Ghidra) instead of guessing how they work. Anything I haven't worked out yet is marked "NOT RETAIL YET" until I have.
- **Your disc, your game.** Every value, model, sound and menu movie comes from your own disc during setup. Nothing from the game lives in this repository.
- **Made to be modded.** Every system gets a Lua entry point (the mod SDK, API 2) from day one, and the disc's values are just defaults a mod can change. If you want to build something on top of it, I want that to be easy. An example mod, BetterCarsExample, comes with the game: it adds new cars to the traffic and its files show how to add your own. It is off until you turn it on in the mods list.
- **Ready for skating together.** New systems are written so they can be shared between players later (stable ids, events that can go over a network). There's no multiplayer yet, but I don't want to paint us into a corner.
- **Show the work.** Every change gets a write-up in [`docs/hails-additions/`](hails-additions/README.md) with the evidence and the tests, so anyone can check it or build on it.

## Where it comes from

It started from the [Skate 3 Rust Engine](https://github.com/SK8-ENGINE/skate-3-rust-engine) by dumbad and its contributors, and it wouldn't exist without their work. That project has been quiet since October 2026, so Rusty Trucks now carries on as its own project, under the same license and with full credit to everyone who built the engine ([History and credits](history-and-credits.md)).

## Why the name?

It's written in Rust, and trucks are the bits that hold your wheels on. It felt right.

## What it is

Rusty Trucks is a Rust and Bevy rewrite of Skate 3 that you play with your own copy of the game. It's where I build and try out new things: a living city to skate through, Skate 3's own menus, the instant replay, your DLC, and now career mode and challenges. The `hails-additions` branch is the rolling build, so whatever I'm working on lands here first.
