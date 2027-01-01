"""Skate 2's sky: native-skies/<map>.{json,rgba,sun.rgba}, the files sky.py writes for Skate 3's maps.

The dome's color is gradient + detail - 0.5, squared by the shader, so one picture holds both. The formula is Skate 3
Remaster's (old_skies.py, MIT, docs/licenses/skate-3-remaster-MIT.txt, Copyright (c) 2026 Skate 3 Remaster contributors).
"""
import hashlib
import json
import struct
import sys
from pathlib import Path

import numpy as np

from .big import open_big

TOOLS = Path(__file__).resolve().parents[1]
MODEL = 'data/content/world/models/DIST_skybox'
# Skate 2 centers the dome on the camera; the engine anchors it at one height.
ANCHOR = 49.7 + 1.7


def floats(raw):
    raw = bytes.fromhex(raw)
    return list(struct.unpack('>%df' % (len(raw) // 4), raw[:len(raw) // 4 * 4]))


def image(texture):
    return np.frombuffer(bytes(texture.rgba), np.uint8).reshape(texture.height, texture.width, 4)


def sample(img, u, v):
    """Bilinear, wrapped in u and clamped in v."""
    h, w = img.shape[:2]
    x, y = u * w - .5, np.clip(v * h - .5, 0, h - 1)
    x0, y0 = np.floor(x).astype(int), np.floor(y).astype(int)
    fx, fy = (x - x0)[..., None], (y - y0)[..., None]
    y1 = np.minimum(y0 + 1, h - 1)
    row = lambda r: img[r, x0 % w] * (1 - fx) + img[r, (x0 + 1) % w] * fx
    return row(y0) * (1 - fy) + row(y1) * fy


def panorama(gradient, detail, saturation, tint):
    """(rgba, scale): the dome's square-rooted color; `scale` is what the brightest texel was divided by."""
    h, w = detail.shape[:2]
    u, v = np.meshgrid((np.arange(w) + .5) / w, (np.arange(h) + .5) / h)
    color = sample(gradient[..., :3] / 255, u, v)
    luma = (color @ np.array([.3, .59, .11]))[..., None]
    color = np.abs((luma + (color - luma) * saturation) * np.array(tint) + detail[..., :3] / 255 - .5)
    scale = max(1., color.max())
    out = np.full((h, w, 4), 255, np.uint8)
    out[..., :3] = np.clip(np.round(color / scale * 255), 0, 255)
    return out, scale


def materials_of(model, table):
    """{shader: {role: texture}} by the GUIDs each material names."""
    guid, out, current = {}, {}, None
    for s in table.entries:
        if s.type_id == 0x00eb000b:
            count, start = struct.unpack_from('>2I', table.data, s.f0)
            for i in range(count):
                _, _, high, low, _, index = struct.unpack_from('>6I', table.data, s.f0 + start + i * 24)
                guid[high << 32 | low] = next(t for t in table.textures if t.index == index)
    for p in model.materials:
        if p.kind == 'AttribulatorMaterialName':
            current = out.setdefault(p.value, {})
        elif current is not None and p.kind != 'Name' and '_0x' in p.value:
            current[p.kind] = guid[int(p.value.rsplit('_0x', 1)[1], 16)]
    return out


def convert(game, collections, assets, name='New_San_Vanelona'):
    """`collections`: Skate 2's settings (vlt.convert). Returns the environment it wrote."""
    sys.path[:0] = [str(TOOLS / 'vendor/utt')]
    import mdl_parser
    import rx2_parser
    from tools.asset_pipeline.environment import Collections, fog_parameters
    from tools.asset_pipeline.vlt import hash64
    big = open_big(next(Path(game).rglob('miscboot.big')))
    entries = {e.path.replace('\\', '/').lower(): e for e in big.entries}
    raw, packed = (big.read(entries[(MODEL + s).lower()]) for s in ('.rx2', '_Textures.rx2'))
    model = mdl_parser.parse_rx2(raw)
    sky = materials_of(model, rx2_parser.parse_rx2(packed))['sky.default']
    dome = max(model.meshes, key=lambda m: np.abs(m.vertices).max())
    rows = Collections(collections)
    place, chain = rows.resolve('render_locations', 'default')

    def follow(field):
        cls, key, _ = struct.unpack('>3Q', bytes.fromhex(place[hash64(field)]['data']))
        return rows.resolve(cls, key)
    material, material_chain = follow('material_sky')
    level, tint = (floats(i) for i in material[hash64('m_params')]['array']['items'][:2])
    row, fog_chain = follow('material_fog')
    fog = {'chain': fog_chain} | {
        n: floats(row[hash64(n)]['data'])[:4 if n == 'fog_colour' else 1]
        for n in ('fog_near', 'fog_far', 'fog_colour', 'fog_power', 'fog_max')}
    picture, scale = panorama(image(sky['diffuse']), image(sky['detail']), tint[3], tint[:3])
    sun = image(sky['specular'])
    if sun.shape[0] != 16:
        raise ValueError(f'unexpected sun gradient {sun.shape}')
    toward = np.array(floats(place[hash64('sun_position')]['data'])[:3])
    environment = {
        'world_chain': ['skate2_san_vanelona'], 'location_chain': chain,
        'sun_direction': (toward / np.linalg.norm(toward)).tolist(), 'anchor_height': ANCHOR,
        'sky_model': MODEL, 'sky_textures': MODEL + '_Textures', 'fog': fog, 'material_chain': material_chain,
        'sun_scale': level[0], 'multiplier': level[1] * scale * scale, 'fog_frame': fog_parameters(fog)}
    folder = Path(assets) / 'private/native-skies'
    folder.mkdir(parents=True, exist_ok=True)
    (folder / (name + '.rgba')).write_bytes(picture.tobytes())
    (folder / (name + '.sun.rgba')).write_bytes(sun.tobytes())
    (folder / (name + '.json')).write_text(json.dumps({
        'width': picture.shape[1], 'height': picture.shape[0], 'positions': dome.vertices.tolist(),
        'uvs': dome.uvs.tolist(), 'indices': dome.faces.reshape(-1).tolist(), 'environment': environment,
        'sun_width': sun.shape[1], 'sun_height': 16, 'source_sha256': hashlib.sha256(packed).hexdigest(),
    }, separators=(',', ':')), encoding='utf-8')
    return environment
