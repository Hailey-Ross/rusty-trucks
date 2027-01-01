# Mod kit

An app for making your own Rusty Trucks mods, for Windows, Linux and macOS. It never changes the files you give it: it makes new
ones beside them.

Start it, pick a tool on the left, and choose a file or drop it on the window.

| Tool | What it does |
|---|---|
| **New mod** | Makes a folder with everything a mod needs. Put it in the game's `mods` folder, open `main.lua` and change it. In the game's mod menu, **Reload from disk** shows your changes. |
| **Check a mod** | Reads a mod the way the game does and tells you what to fix: a wrong line in `mod.json`, a script that does not run, a picture that is too big, a model that needs another file. It also points out what is worth a look, such as a file name with the wrong capital letters or a ramp with an edge that would stop the wheels. |
| **Board picture** | Turns an upright picture, nose at the top, into art for the underside or the top of your board. |
| **Moving picture** | Turns a GIF or a folder of numbered pictures into art that moves. |

The two picture tools show the result and give you the line to paste into `main.lua`.

A whole board to look at: [`mods/CustomBoardsExample`](../../mods/CustomBoardsExample). Ramps:
[`mods/CustomPropsExample`](../../mods/CustomPropsExample). Cars: [`mods/BetterCarsExample`](../../mods/BetterCarsExample).

## In a terminal

The same tools work as commands. `skate-mod-kit help` lists them all.

```
skate-mod-kit new "My first mod" --in mods --author "Your name"
skate-mod-kit check mods/MyFirstMod
skate-mod-kit deck art.png --area graphic
skate-mod-kit sheet logo.gif --size 0.8 --along 0.5 --frames 60
```

`check` ends with 0 when there is nothing to fix and 1 when there is, so a script can use it.

## Build it yourself

`cargo run --release -p skate-mod-kit` in the main folder. How it works: [doc 64](../../docs/hails-additions/64-mod-kit.md).
