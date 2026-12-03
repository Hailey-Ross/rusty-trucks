"""Screen effect textures from the owned disc (data/big/miscboot.big globaltextures.rx2).

Writes assets/private/render/<name>.png for the textures the engine's screen passes sample:
vignette_gradient (512 x 2, the NIS fisheye pass's vignette, crates/skate-game/src/nis_fisheye.rs).
Texture names follow the `<name>.Texture` strings in the resource, in texture order (see particles.py).
No game content is embedded in this tool.
"""
import sys
from pathlib import Path

from tools.owned_game.big import BigArchive

from .particles import texture_names

SOURCE = 'data/content/textures/globaltextures.rx2'
WANTED = ('vignette_gradient',)


def convert(game_root, assets):
    vendor = Path(__file__).resolve().parents[1] / 'vendor'
    sys.path.insert(0, str(vendor / 'utt'))
    import rx2_parser
    from PIL import Image

    archive = BigArchive(Path(game_root) / 'data/big/miscboot.big')
    entry = next((e for e in archive.entries if e.path == SOURCE), None)
    if entry is None:
        raise FileNotFoundError(SOURCE)
    raw = archive.read(entry)
    parsed = rx2_parser.parse_rx2(raw)
    names = texture_names(raw)
    if len(names) != len(parsed.textures) or len(set(names)) != len(names):
        raise ValueError(f'Global texture names do not match textures: {names} vs {len(parsed.textures)}')
    output = Path(assets) / 'private/render'
    output.mkdir(parents=True, exist_ok=True)
    written = []
    for name, texture in zip(names, parsed.textures):
        if name not in WANTED:
            continue
        if not texture.rgba:
            raise ValueError(f'Global texture {name} did not decode')
        Image.frombytes('RGBA', (texture.width, texture.height), texture.rgba).save(output / f'{name}.png')
        written.append(name)
    missing = sorted(set(WANTED) - set(written))
    if missing:
        raise ValueError(f'Global textures not found: {missing}')
    return written
