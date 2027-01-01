"""Skate 2's color grading: private/color-grading/<map>.{json,cubes,zones}.

.cubes: 32^3 RGBA8 cubes back to back, red fastest, then green, then blue. .zones: one byte per 2 m cell, rows along z.
Zone 0 is the collections' defaults: it holds outside the painted tiles, and a channel nothing paints takes its default.

Ported from Skate 3 Remaster's old_grading.py (MIT, docs/licenses/skate-3-remaster-MIT.txt, Copyright (c) 2026 Skate 3
Remaster contributors).
"""
import json
import struct
import sys
import tempfile
from pathlib import Path

import numpy as np

from tools.asset_pipeline.environment import Collections, field, floats, fog_parameters, sky_parameters
from tools.asset_pipeline.vlt import hash64

from . import skate2_painter as wp
from .big import open_big

TOOLS = Path(__file__).resolve().parents[1]
CELL = 2.0
EXPOSURE, BLOOM = 'Hash_1FFDC8E3ACA07C1F', 'Hash_C57D67ABB410B966'
DISTRICT = 0x8B82A26453CFE8E2
LAYERS = (wp.FOG, wp.CUBE, wp.SKY, wp.EXPOSURE, wp.BLOOM, wp.DISTRICT)
DEFAULTS = {wp.FOG: 'default', wp.SKY: 'default', wp.EXPOSURE: 'auto_exposure', wp.BLOOM: 'bloom', wp.CUBE: 'cc_financial'}


def raw_cubes(game):
    big = open_big(game/'data/big/colourcubes.big')
    return {Path(e.path).stem: big.read(e) for e in big.entries}


def untile(neutral):
    """File texel -> grid cell, from the identity cube."""
    q = np.rint(np.frombuffer(neutral, np.uint8).reshape(-1, 3).astype(int)*31/255).astype(int)
    cell = q[:, 0] + 32*q[:, 1] + 1024*q[:, 2]
    if len(np.unique(cell)) != 32**3:
        raise ValueError('cc_neutral is not a permutation of the grid')
    return cell


def cube(raw, cell):
    out = np.full((32**3, 4), 255, np.uint8)
    out[cell, :3] = np.frombuffer(raw, np.uint8).reshape(-1, 3)
    return out.tobytes()


def number(fields, name):
    return struct.unpack('>f', bytes.fromhex(fields[hash64(name)]['data']))[0]


def bloom(rows, key):
    f, _ = rows.resolve(BLOOM, key)
    t, b1, b2, s = (number(f, n) for n in ('bloom_threshold', 'bloom_1', 'bloom_2', 'bloom_saturation'))
    return {'threshold': t, 'scale': 1/(1 - t), 'level0': b1, 'level1': b2, 'saturation': 1 + s}


def exposure(rows, key):
    """Target luminance, min, max, damping."""
    f = {**rows.resolve(EXPOSURE, 'auto_exposure')[0], **rows.resolve(EXPOSURE, key)[0]}
    return [number(f, 'auto_exposure_' + n) for n in ('target_luminance', 'min', 'max', 'damping')]


def fog(rows, key):
    f, _ = rows.resolve('material_fog', key)
    return fog_parameters({n: floats(field(f, n), 4 if n == 'fog_colour' else 1)
                           for n in ('fog_near', 'fog_far', 'fog_colour', 'fog_power', 'fog_max')})


def sky(rows, key):
    """Sun scale, and the multiplier relative to 'default', which the map's sky dome is built with."""
    s, base = sky_parameters(rows, 'sky.' + key), sky_parameters(rows, 'sky.default')
    return [s['sun_scale'], s['multiplier']/base['multiplier']]


def district(rows, key):
    f, _ = rows.resolve(DISTRICT, key)
    label = next(v['data'] for v in f.values() if v.get('type') == 'EA::Reflection::Text')
    # district_xgames names ID_DISTRICT_XGAMES, which S3R reports missing from the string table.
    return {'ID_DISTRICT_XGAMES': 'ID_DISTRICT_X_GAMES'}.get(label, label)


READ = {wp.FOG: fog, wp.SKY: sky, wp.EXPOSURE: exposure, wp.BLOOM: bloom, wp.DISTRICT: district}


def vignette(game):
    """Row 0 of the 512x2 lens vignette gradient."""
    import rx2_parser
    boot = open_big(game/'data/big/miscboot.big')
    entry = next(e for e in boot.entries if e.path.lower().endswith('textures/globaltextures.rx2'))
    tex, = [t for t in rx2_parser.parse_rx2(boot.read(entry)).textures if (t.width, t.height) == (512, 2)]
    return np.frombuffer(bytes(tex.rgba), np.uint8).reshape(2, 512, 4)[0, :, :3].tobytes()


def painted_layers(game):
    world = open_big(next(game.rglob('worldbam.big')))
    with tempfile.TemporaryDirectory(prefix='skate2-sim-') as work:
        for e in world.entries:
            p = Path(e.path)
            if 'world/stream/bam/' in e.path.lower() and (p.name == 'BAM_Sim.xst' or p.name.startswith('cSim_')):
                (Path(work)/p.name).write_bytes(world.read(e))
        return wp.load(work)


def zones(rows, raw, layers):
    x0, z0, grids = wp.raster(layers, LAYERS, CELL)
    report = []
    for layer, g in grids.items():
        words, counts = np.unique(g, return_counts=True)
        for word, cells in zip(words.tolist(), counts.tolist()):
            if not word:
                continue
            name, why = wp.REGIONS.get(word), None
            if name is None:
                why = 'unknown region word'
            elif layer == wp.CUBE:
                why = None if name in raw else 'no cube'
            else:
                try:
                    READ[layer](rows, name)
                except KeyError:
                    why = 'no settings row'
            report.append((layer, hex(word), name, cells, why))
            if why:
                g[g == word] = 0
    tuples, index = wp.combos([grids[l] for l in LAYERS])
    names = [[wp.REGIONS[w] if w else DEFAULTS.get(l) for l, w in zip(LAYERS, t)] for t in tuples.tolist()]
    order = list(dict.fromkeys(['cc_financial', *(n[1] for n in names)]))
    out = [{'name': '/'.join((c, e, b)), 'cube': order.index(c), 'bloom': bloom(rows, b), 'district': district(rows, d) if d else None,
            'exposure': exposure(rows, e), 'fog': fog(rows, f), 'sky': sky(rows, s), 'rows': {'fog': f, 'sky': s, 'exposure': e, 'bloom': b}}
           for f, c, s, e, b, d in names]
    h, w = index.shape
    return order, out, {'x0': x0, 'z0': z0, 'cell': CELL, 'width': w, 'height': h}, index, report


def convert(game, collections, assets, name='New_San_Vanelona'):
    """`collections`: Skate 2's settings (vlt.convert). Returns what it wrote to the .json."""
    for path in (TOOLS / 'vendor/utt', TOOLS / 'vendor/university/tools/vanilla_map_extraction/tools'):
        if str(path) not in sys.path:
            sys.path.insert(0, str(path))
    game = Path(game)
    raw = raw_cubes(game)
    cell = untile(raw['cc_neutral'])
    order, out, grid, index, _ = zones(Collections(collections), raw, painted_layers(game))
    order += sorted(set(raw) - set(order))  # the rest, for mods
    meta = {'cubes': order, 'lookup': {'scale': 31/32, 'offset': 0.5/32}, 'bloom': True, 'zones': out, 'grid': grid,
            'lens': {'warp': [0.9, 0.72], 'vignette': vignette(game).hex()}, 'film': None}
    folder = Path(assets) / 'private/color-grading'
    folder.mkdir(parents=True, exist_ok=True)
    (folder / (name + '.cubes')).write_bytes(b''.join(cube(raw[n], cell) for n in order))
    (folder / (name + '.zones')).write_bytes(index.tobytes())
    (folder / (name + '.json')).write_text(json.dumps(meta, indent=1), encoding='utf-8')
    return meta
