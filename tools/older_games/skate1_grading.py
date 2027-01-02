"""The first Skate's color by area: private/color-grading/<map>.{json,cubes,zones}, in skate2_grading.py's layout.

The game has nine color cubes and a painted layer that says where each holds. It has no painted fog, sky, exposure or
bloom, so a zone is a cube; zone 0 is cc_financial.

Ported from Skate 3 Remaster's old_grading.py and world_painter.py (MIT, docs/licenses/skate-3-remaster-MIT.txt,
Copyright (c) 2026 Skate 3 Remaster contributors).
"""
import json
import mmap
import sys
from pathlib import Path

import numpy as np

from . import skate1_streams as streams, skate2_painter as painter
from .big import open_big
from .skate2_grading import cube
from .skate2_map import MAP_TOOLS

CELL = 4.0  # the smallest painted square
# The names the game's own key table (default.xex) gives the layer's region words.
REGIONS = {0x87: 'cc_financial', 0x88: 'cc_suburbs', 0x89: 'cc_oldtown', 0x8a: 'cc_park', 0x8b: 'cc_urbanrez',
           0x8c: 'cc_danny', 0x96: 'cc_xgames', 0x97: 'cc_planb', 0x99: 'cc_outskirts'}
# The Xbox 360's order of a 32 x 32 x 32 texture: the bits of a texel's place that make up each bit of x, y and z.
TILED = (((0,), (1,), (3,), (4,), (5, 9)), ((2,), (6,), (7,), (9, 12), (11,)), ((8,), (10,), (12,), (13,), (14,)))


def cells():
    """File texel -> grid cell. The game looks its cubes up at (green, 1 - red, blue)."""
    place = np.arange(32 ** 3)
    x, y, z = (sum(np.bitwise_xor.reduce([place >> b & 1 for b in bits]) << i for i, bits in enumerate(axis))
               for axis in TILED)
    return (31 - y) + 32 * x + 1024 * z


def raw_cubes(game):
    big = open_big(next(Path(game).rglob('miscboot.big')))
    return {Path(e.path).stem: big.read(e) for e in big.entries if '/colourcubes/' in e.path.replace('\\', '/').lower()}


def simulation(stream, path, records):
    """The world stream's simulation arenas, once each."""
    from skate3_streams import ASSET_TYPE_SIMULATION, decompress_refpack
    wanted = {r.asset_id for r in records if r.asset_type == ASSET_TYPE_SIMULATION}
    for at, asset, stored, header in streams.copies(stream, path):
        if asset in wanted:
            wanted.remove(asset)
            yield decompress_refpack(stream[at + header:at + header + stored])


def arenas(game):
    path = next(Path(game).rglob('BAM.xsf'))
    records = streams.read_records(path.with_suffix('.xst'))
    with path.open('rb') as file, mmap.mmap(file.fileno(), 0, access=mmap.ACCESS_READ) as stream:
        yield from simulation(stream, path, records)


def painted(game):
    return painter.decode(arenas(game))


def fill(grid):
    """Unpainted cells take their nearest painted neighbor's word, ring by ring."""
    grid = grid.copy()
    while grid.any() and not grid.all():
        ring = np.pad(grid, 1)
        for near in (ring[:-2, 1:-1], ring[2:, 1:-1], ring[1:-1, :-2], ring[1:-1, 2:]):
            grid = np.where(grid == 0, near, grid)
    return grid


def zones(layers, names):
    """(grid description, each cell's index into `names`)."""
    x0, z0, grids = painter.raster(layers, (painter.CUBE,), CELL)
    # NOT RETAIL YET: what the game does where nothing is painted is not known.
    words = fill(grids[painter.CUBE])
    index = np.zeros(words.shape, np.uint8)
    for word in np.unique(words).tolist():
        if REGIONS.get(word) not in names:
            raise ValueError(f'the color layer names region {word:#x}, which has no cube')
        index[words == word] = names.index(REGIONS[word])
    height, width = index.shape
    return {'x0': x0, 'z0': z0, 'cell': CELL, 'width': width, 'height': height}, index


def xgames_fog(collections):
    """The X Games park's materials have fog of their own."""
    from tools.asset_pipeline.environment import Collections
    from .skate1_sky import MATERIALS, fog_frame
    return fog_frame(Collections(collections).resolve(MATERIALS, 'xgames')[0])


def convert(game, collections, assets, name='San_Vanelona'):
    """`collections`: the first Skate's settings (vlt.convert). Returns what it wrote to the .json."""
    if str(MAP_TOOLS) not in sys.path:
        sys.path.insert(0, str(MAP_TOOLS))
    raw, place = raw_cubes(game), cells()
    names = [n for n in REGIONS.values() if n in raw]
    grid, index = zones(painted(game), names)
    # NOT RETAIL YET: exposure and bloom stay the engine's. The game's bloom takes its strength from an alpha that world
    # shaders set to brightness / 8 and the sky sets higher. Its X Games fog is by material, here it is by area.
    out = [{'name': n, 'cube': i, 'bloom': None, 'exposure': None, 'fog': xgames_fog(collections) if n == 'cc_xgames' else None}
           for i, n in enumerate(names)]
    meta = {'cubes': names, 'lookup': {'scale': 1.0, 'offset': 0.0}, 'bloom': False, 'zones': out, 'grid': grid}
    folder = Path(assets) / 'private/color-grading'
    folder.mkdir(parents=True, exist_ok=True)
    (folder / (name + '.cubes')).write_bytes(b''.join(cube(raw[n], place) for n in names))
    (folder / (name + '.zones')).write_bytes(index.tobytes())
    (folder / (name + '.json')).write_text(json.dumps(meta, indent=1), encoding='utf-8')
    return meta
