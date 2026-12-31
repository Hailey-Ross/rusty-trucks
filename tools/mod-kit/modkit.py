"""Small helpers for making Rusty Trucks mods. Needs Python 3.11+ and Pillow (pip install pillow).

  modkit.py new   MyMod                               a starter mod folder
  modkit.py deck  art.png --area graphic              one upright picture -> the underside (or grip) of a board
  modkit.py sheet logo.gif --area graphic --size 0.8  a GIF or a folder of pictures -> a moving picture
"""
import argparse
import json
import math
import re
import sys
from pathlib import Path

from PIL import Image, ImageOps, ImageSequence

MAX_SIDE = 4096            # crates/skate-game/src/modding/board.rs
MAX_BYTES = 16 * 1024 * 1024
MAX_CELLS = 64             # crates/skate-mods/src/board.rs MAX_SHEET_SIDE
DECK = (0.224, 0.902)      # meters, width and length
TURN = {"graphic": Image.Transpose.ROTATE_90, "grip": Image.Transpose.ROTATE_270}  # nose up -> the deck's layout

STARTER = Path(__file__).resolve().parent / "starter"


class KitError(Exception):
    pass


def frames_of(source: Path, limit: int):
    """The pictures of a GIF or folder, evenly thinned to `limit`, and the seconds the whole loop takes."""
    if source.is_dir():
        files = sorted(p for p in source.iterdir() if p.suffix.lower() in {".png", ".jpg", ".jpeg", ".webp"})
        if not files:
            raise KitError(f"{source} has no pictures in it.")
        frames, seconds = [Image.open(p).convert("RGBA") for p in files], None
    else:
        with Image.open(source) as image:
            frames, seconds = [], 0.0
            for frame in ImageSequence.Iterator(image):
                frames.append(frame.convert("RGBA"))
                seconds += (frame.info.get("duration") or 100) / 1000
    if len({f.size for f in frames}) > 1:
        raise KitError("All pictures must have the same size.")
    if len(frames) > limit:
        frames = [frames[i * len(frames) // limit] for i in range(limit)]
    return frames, seconds


def grid(count: int, size: tuple[int, int], max_side: int):
    """Columns and rows that keep each frame largest, with its size in the sheet."""
    best = None
    for columns in range(1, min(count, MAX_CELLS) + 1):
        rows = math.ceil(count / columns)
        if rows > MAX_CELLS:
            continue
        scale = min(1.0, max_side / columns / size[0], max_side / rows / size[1])
        cell = (max(1, int(size[0] * scale)), max(1, int(size[1] * scale)))
        key = (cell[0] * cell[1], -(columns * rows))
        if best is None or key > best[0]:
            best = (key, columns, rows, cell)
    if best is None:
        raise KitError(f"{count} frames are too many for one sheet.")
    return best[1:]


def on_deck(picture: Image.Image, area: str, size: float, along: float, length: int):
    """Puts an upright picture on an empty deck area. `size` is its share of the deck's width, `along` 0 nose to 1 tail."""
    width = round(length * DECK[0] / DECK[1])
    art = ImageOps.contain(picture, (max(1, round(width * size)), length), Image.Resampling.LANCZOS)
    deck = Image.new("RGBA", (width, length))
    deck.alpha_composite(art, ((width - art.width) // 2, round((length - art.height) * along)))
    return deck.transpose(TURN[area])


def save(image: Image.Image, out: Path):
    out.parent.mkdir(parents=True, exist_ok=True)
    image.save(out, optimize=True)
    if out.stat().st_size > MAX_BYTES:
        size = out.stat().st_size / 1024 / 1024
        out.unlink()
        raise KitError(f"The picture came out at {size:.0f} MB and the game takes 16. Use --frames or --max-side to make it smaller.")


def make_sheet(source: Path, out: Path, area=None, size=0.8, along=0.5, limit=128, fps=None, max_side=MAX_SIDE):
    frames, seconds = frames_of(source, min(limit, MAX_CELLS * MAX_CELLS))
    if area:
        frames = [on_deck(f, area, size, along, 1024) for f in frames]
    columns, rows, cell = grid(len(frames), frames[0].size, min(max_side, MAX_SIDE))
    sheet = Image.new("RGBA", (columns * cell[0], rows * cell[1]))
    for i, frame in enumerate(frames):
        if frame.size != cell:
            frame = frame.convert("RGBa").resize(cell, Image.Resampling.LANCZOS).convert("RGBA")
        sheet.paste(frame, (i % columns * cell[0], i // columns * cell[1]))
    save(sheet, out)
    rate = fps or (len(frames) / seconds if seconds else 12)
    lua = f'{{ picture = "{out.name}", columns = {columns}, rows = {rows}, frames = {len(frames)}, fps = {round(min(rate, 120), 2):g} }}'
    return sheet.size, lua


def make_deck(source: Path, out: Path, area: str, length=2048):
    with Image.open(source) as image:
        art = ImageOps.exif_transpose(image).convert("RGBA")
    width = round(length * DECK[0] / DECK[1])
    art = ImageOps.fit(art, (width, length), Image.Resampling.LANCZOS)
    save(art.transpose(TURN[area]), out)
    return f'{{ picture = "{out.name}" }}'


def make_mod(folder: Path):
    if folder.exists():
        raise KitError(f"{folder} already exists. Pick another name.")
    name = folder.name
    slug = re.sub(r"[^a-z0-9]+", "", name.lower())
    if not slug or not slug[0].isalpha():
        raise KitError("Start the name with a letter from A to Z.")
    if re.search(r'["\\]', name):
        raise KitError("Leave quotes and backslashes out of the name.")
    folder.mkdir(parents=True)
    manifest = json.loads((STARTER / "mod.json").read_text(encoding="utf-8"))
    manifest.update(id=f"mymods.{slug}", name=name)
    (folder / "mod.json").write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    script = (STARTER / "main.lua").read_text(encoding="utf-8").replace("STARTER_NAME", name)
    (folder / "main.lua").write_text(script, encoding="utf-8")


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    new = commands.add_parser("new", help="make a starter mod folder")
    new.add_argument("folder", type=Path)
    deck = commands.add_parser("deck", help="turn an upright picture into board art")
    deck.add_argument("picture", type=Path)
    deck.add_argument("--area", choices=TURN, default="graphic", help="graphic = underneath, grip = the top")
    deck.add_argument("--out", type=Path)
    sheet = commands.add_parser("sheet", help="turn a GIF or a folder of pictures into a moving picture")
    sheet.add_argument("source", type=Path)
    sheet.add_argument("--area", choices=TURN, help="place it on a board; without this the frames stay as they are")
    sheet.add_argument("--size", type=float, default=0.8, help="width on the board, 0 to 1 (0.8)")
    sheet.add_argument("--along", type=float, default=0.5, help="where on the board, 0 = nose, 1 = tail (0.5)")
    sheet.add_argument("--frames", type=int, default=128, help="use at most this many frames (128)")
    sheet.add_argument("--fps", type=float, help="frames per second (the GIF's own speed)")
    sheet.add_argument("--max-side", type=int, default=MAX_SIDE)
    sheet.add_argument("--out", type=Path)
    a = parser.parse_args(argv)
    try:
        if a.command == "new":
            make_mod(a.folder)
            print(f"Made {a.folder}. Put the folder in the game's mods folder, then open main.lua.")
        elif a.command == "deck":
            out = a.out or a.picture.with_name(f"{a.picture.stem}_{a.area}.png")
            print(f"Made {out}. In main.lua, inside deck = {{ ... }}:\n  {a.area} = {make_deck(a.picture, out, a.area)},")
        else:
            if not (0 < a.size <= 1 and 0 <= a.along <= 1 and a.frames > 0 and a.max_side > 0 and (a.fps is None or 0 < a.fps <= 120)):
                raise KitError("--size and --along go from 0 to 1, --fps from above 0 to 120, and --frames and --max-side must be above 0.")
            out = a.out or a.source.with_name(f"{a.source.stem}_sheet.png")
            size, lua = make_sheet(a.source, out, a.area, a.size, a.along, a.frames, a.fps, a.max_side)
            print(f"Made {out} ({size[0]} x {size[1]}). In main.lua:\n  {a.area or 'graphic'} = {lua},")
    except (KitError, OSError) as error:
        print(f"Could not do that: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
