"""The first Skate's sky: native-skies/<map>.{json,rgba,sun.rgba}, the files sky.py writes for Skate 3's maps.

The game's shader (sky.psh, its source is in render.big) brightens one cloud panorama toward the sun; the sun itself is a
picture on a card, added on top. Both go into the one picture the engine squares. The game draws display colors, so they
pass through the inverse of the engine's tone curve.

Ported from Skate 3 Remaster's old_skies.py (MIT, docs/licenses/skate-3-remaster-MIT.txt, Copyright (c) 2026 Skate 3
Remaster contributors).
"""
import hashlib
import json
import sys
from pathlib import Path

import numpy as np

from .skate2_sky import floats, image, materials_of, sample

TOOLS = Path(__file__).resolve().parents[1]
MODEL = 'content/world/models/DIST_skybox'
MATERIALS = 'material_model'
# NOT RETAIL YET: the engine keeps the dome at one height; this is a camera at the map's start.
CAMERA = 1.7


def light_of(display):
    """What retail_tone.wgsl shows as `display` for this game: it takes the square root and has no curve."""
    return np.clip(display, 0, 1) ** 2


def values(fields, name):
    from tools.asset_pipeline.environment import field
    return floats(field(fields, name))


def fog_frame(fields):
    """The engine's fog for a material row: the game's min(saturate((d - near) * taper)^power, max).

    NOT RETAIL YET: the engine mixes the fog in as light, the game mixes display colors.
    """
    near, taper, most, power = values(fields, 'fog_near_taper_max')
    color = light_of(np.array(values(fields, 'fog_colour')[:3]))
    scale = taper / most ** (1 / power)
    return {'ramp': [scale, -near * scale, power, 0], 'colour': [*(color * most).tolist(), -most]}


def directions(dome, uvs, width, height):
    """The direction behind every texel; straight up where the dome shows none."""
    out = np.zeros((height, width, 3))
    out[..., 1] = 1
    px = uvs * (width, height) - .5
    for face in dome.faces:
        (ax, ay), (bx, by), (cx, cy) = px[face]
        area = (by - cy) * (ax - cx) + (cx - bx) * (ay - cy)
        if abs(area) < 1e-9:
            continue
        low = np.maximum(np.floor(px[face].min(0)), 0).astype(int)
        high = np.minimum(np.ceil(px[face].max(0)), (width - 1, height - 1)).astype(int)
        x, y = np.meshgrid(np.arange(low[0], high[0] + 1), np.arange(low[1], high[1] + 1))
        a = ((by - cy) * (x - cx) + (cx - bx) * (y - cy)) / area
        b = ((cy - ay) * (x - cx) + (ax - cx) * (y - cy)) / area
        weights = np.stack([a, b, 1 - a - b], -1)
        inside = (weights >= -1e-6).all(-1)
        at = weights[inside] @ dome.vertices[face]
        out[y[inside], x[inside]] = at / np.linalg.norm(at, axis=1, keepdims=True)
    return out


def card(looks, mesh, picture):
    """The color a card adds along each direction: color times alpha (transparentincandescent.psh, blended one to one)."""
    rays, out = looks.reshape(-1, 3), np.zeros((looks.shape[0] * looks.shape[1], 3))
    for face in mesh.faces:
        a, b, c = np.asarray(mesh.vertices[face], float)
        # a + s (b - a) + r (c - a) = t ray
        across, turned = np.cross(rays, c - a), np.cross(-a, b - a)
        with np.errstate(divide='ignore', invalid='ignore'):
            scale = 1 / (across @ (b - a))
            s, r, t = across @ -a * scale, rays @ turned * scale, turned @ (c - a) * scale
            inside = (t > 0) & (s >= 0) & (r >= 0) & (s + r <= 1)
        s, r = s[inside, None], r[inside, None]
        u, v = ((1 - s - r) * mesh.uvs[face[0]] + s * mesh.uvs[face[1]] + r * mesh.uvs[face[2]]).T
        texel = sample(picture / 255, u, v)
        out[inside] = texel[:, :3] * texel[:, 3:]
    return out.reshape(looks.shape)


def panorama(clouds, looks, toward, brighten, exposure, sun):
    """(rgba, scale): the square root of the engine's light; `scale` is what the brightest texel was divided by."""
    power, more, base = brighten[:3]
    glow = np.maximum(looks @ toward, 0) ** power * more + base
    light = light_of(clouds[..., :3] / 255 * glow[..., None] * exposure + sun)
    scale = light.max()
    out = np.full((*light.shape[:2], 4), 255, np.uint8)
    out[..., :3] = np.round(np.sqrt(light / scale) * 255)
    return out, scale


def anchor(stream):
    """The middle height of the city's named places."""
    from tools.asset_pipeline.dlc import sim_locations
    return float(np.median([m[3][1] for _, m in sim_locations((stream / 'BAM.loc').read_bytes())])) + CAMERA


def convert(game, collections, assets, name='San_Vanelona'):
    """`collections`: the first Skate's settings (vlt.convert). Returns the environment it wrote."""
    if str(TOOLS / 'vendor/utt') not in sys.path:
        sys.path.insert(0, str(TOOLS / 'vendor/utt'))
    import mdl_parser
    import rx2_parser
    from tools.asset_pipeline.environment import Collections
    file = next(Path(game).rglob('DIST_skybox.rx2'))
    packed = file.with_name('DIST_skybox_Textures.rx2').read_bytes()
    model = mdl_parser.parse_rx2(file.read_bytes())
    pictures = materials_of(model, rx2_parser.parse_rx2(packed))
    sun_card, dome = sorted(model.meshes, key=lambda m: np.abs(m.vertices).max())
    rows = Collections(collections)
    sky, chain = rows.resolve(MATERIALS, 'sky')
    world, world_chain = rows.resolve(MATERIALS, 'default')
    clouds = image(pictures['model_sky']['diffuse'])
    # The dome shows the picture twice around; the sun is on one side only.
    clouds = np.concatenate([clouds, clouds], 1)
    height, width = clouds.shape[:2]
    uvs = np.array(dome.uvs, float)
    uvs[:, 0] = (uvs[:, 0] + 1) / 2
    if uvs[:, 0].min() < -.001 or uvs[:, 0].max() > 1.001:
        raise ValueError('the sky dome does not show its picture twice')
    looks = directions(dome, uvs, width, height)
    # NOT RETAIL YET: toward the card; where the game keeps its light direction is not known.
    toward = np.asarray(sun_card.vertices, float).mean(0)
    toward /= np.linalg.norm(toward)
    sun = card(looks, sun_card, image(pictures['model_transparentincandescent']['diffuse']))
    picture, scale = panorama(clouds, looks, toward, values(sky, 'sky_bloom_power_multiplier_base'),
                              values(sky, 'exposure')[0], sun)
    environment = {
        'world_chain': ['skate1_san_vanelona'], 'location_chain': world_chain, 'sun_direction': toward.tolist(),
        'anchor_height': anchor(next(Path(game).rglob('BAM.loc')).parent), 'sky_model': MODEL,
        'sky_textures': MODEL + '_Textures', 'material_chain': chain, 'sun_scale': 1.0,
        'multiplier': float(scale), 'fog_frame': fog_frame(world)}
    folder = Path(assets) / 'private/native-skies'
    folder.mkdir(parents=True, exist_ok=True)
    # The sun is in the picture already, so the engine's own stays black.
    black = np.zeros((16, 16, 4), np.uint8)
    black[..., 3] = 255
    (folder / (name + '.rgba')).write_bytes(picture.tobytes())
    (folder / (name + '.sun.rgba')).write_bytes(black.tobytes())
    (folder / (name + '.json')).write_text(json.dumps({
        'width': width, 'height': height, 'positions': dome.vertices.tolist(), 'uvs': uvs.tolist(),
        'indices': dome.faces.reshape(-1).tolist(), 'environment': environment, 'sun_width': 16, 'sun_height': 16,
        'source_sha256': hashlib.sha256(packed).hexdigest(),
    }, separators=(',', ':')), encoding='utf-8')
    return environment
