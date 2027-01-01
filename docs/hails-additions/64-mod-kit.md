# 64. The mod kit: an app for people who make mods

Problem: making a mod meant writing `mod.json` by hand, laying board pictures out in an image editor and finding mistakes one by
one in the game's log. The first helper was a Python script, which needed Python and a terminal.

Change: `tools/mod-kit` is now a Rust program, `skate-mod-kit`, for Windows, Linux and macOS. Started plain it opens a window;
given a command it runs in the terminal. Both use the same code.

| File | What it holds |
|---|---|
| `src/main.rs` | Window or command. On Windows it closes the console that a double click opens, and keeps a terminal's. |
| `src/app.rs` | The window, in the launcher's look ([doc 63](63-launcher-games.md)). Work runs on its own thread. |
| `src/cli.rs` | The commands. |
| `src/check.rs` | The checker. |
| `src/art.rs` | Board pictures and sheets of frames ([doc 58](58-custom-boards.md)). |
| `src/starter.rs`, `starter/` | A new mod. |

## The checker uses the game's rules

`mod.json`, the script's syntax and `audio.json` go through `skate_mods::validate_package_content_at`, the function the game
loads mods with, and models to ride on through `skate_mods::model::read_geometry_file`. A rule that changes in the game changes
in the kit with it. On top of that it looks at each file in the folder:

- GLB: opens, under 64 MB, needs no other file.
- PNG and JPEG: really that format, at most 4096 pixels a side and 16 MB.
- `<name>_solid.glb`, the shape a skater rides on ([doc 59](59-custom-props.md)): can be cooked, has a believable size, and has no
  upright front edge of 2 to 60 mm where a slope meets the ground. Such an edge stops the wheels. It only counts when its top edge is
  shared with a slope, so the plain side walls of a ramp do not trigger it.
- File names in scripts: each one is in the folder, with the same capital letters. A name built from pieces cannot be checked.

What stops a mod is a "Fix", what may be meant that way is a "Look at".

## Verification

`cargo test --release -p skate-mod-kit`: a new mod and the three example mods have nothing to report; each kind of mistake is
found; a GIF's frames land in order; the nose of a picture ends up at the nose on both sides of the board; clear edges do not darken.
`skate-mod-kit --snapshot <out.png> <new|check|deck|sheet> [file]` takes a picture of a page.
