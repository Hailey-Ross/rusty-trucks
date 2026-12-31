# Mod kit

Small helpers for making your own Rusty Trucks mods. They only touch the files you name.

You need [Python](https://www.python.org/downloads/) 3.11 or newer and one add-on. Open a terminal in this folder and type
this once:

```
pip install pillow
```

## Start a mod

```
python modkit.py new MyMod
```

Makes a folder `MyMod` with a `mod.json` (name, author, the game it is for, settings) and a `main.lua` you can change. Move the folder into the
game's `mods` folder and turn the mod on in the game's mod menu. After a change, pick **Reload from disk** there.

## Put a picture on your board

```
python modkit.py deck art.png --area graphic
```

Use an upright picture with the nose of the board at the top. `graphic` is the underside, `grip` is the top. It gets cropped to
the board's shape, about four times as tall as wide. The tool prints the line to paste into your `main.lua`.

## Make it move

```
python modkit.py sheet logo.gif --area graphic --size 0.8 --along 0.5
```

Turns a GIF, or a folder of numbered pictures, into one big picture with all the frames in it, and prints the line to paste.
`--size` is how much of the board's width it fills. `--along` is where it sits: 0 at the nose, 1 at the tail. Clear parts show
the deck underneath. Leave out `--area` for a plain sheet to use somewhere else.

Is the file too big? Use fewer frames with `--frames 60`, or a smaller picture with `--max-side 2048`.

A whole board to look at: [`mods/CustomBoardsExample`](../../mods/CustomBoardsExample). All board options:
[doc 58](../../docs/hails-additions/58-custom-boards.md).

## Tests

`python -m unittest test_modkit` in this folder.
