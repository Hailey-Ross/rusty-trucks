"""Skate 2's materials and lightmaps for the map preparer.

Textures are bound by the GUID each texture arena exports, because several lightmap pages share one name. Skate 2 keeps
up to three grayscale lightmaps in one layer page and the color in a second page; the engine reads one page holding
sqrt(3 L^2 C), which `bake_lightmaps` writes.

Ported from Skate 3 Remaster's s2_materials.py and old_room.py (MIT, docs/licenses/skate-3-remaster-MIT.txt,
Copyright (c) 2026 Skate 3 Remaster contributors).
"""
import hashlib
import struct
from collections import Counter
from contextlib import contextmanager
from pathlib import Path

import numpy as np

TEXTURE_EXPORTS, MATERIAL = 0x00EB000B, 0x00EB0005
SCALARS = ('diffuse2UVScale', 'glareScale', 'floorCount', 'floorHeightMeters')
CHANNELS = ('diffuse2', 'specular2', *SCALARS)
# The layer a material's lightmap record picks; 3 is their mean.
LAYERS = np.array([(1, 0, 0), (0, 1, 0), (0, 0, 1), (.33, .34, .33)])


def bake(page, chroma, layer):
    """(width, height, rgba) of the one page the engine reads; `page` and `chroma` are (width, height, rgba)."""
    from PIL import Image
    width, height, rgba = page
    light = np.frombuffer(rgba, np.uint8).reshape(height, width, 4)[..., :3] / 255 @ LAYERS[layer]
    if chroma:
        color = Image.fromarray(np.frombuffer(chroma[2], np.uint8).reshape(chroma[1], chroma[0], 4)[..., :3])
        color = np.asarray(color.resize((width, height), Image.BILINEAR), np.float64) / 255
    else:
        color = np.full((height, width, 3), 1 / 3)
    out = np.full((height, width, 4), 255, np.uint8)
    out[..., :3] = np.round(np.clip(light[..., None] * np.sqrt(3 * color), 0, 1) * 255)
    return out.tobytes()


def scalar(guid):
    """A number (`SCALARS`) is a float stored in the first word of its GUID."""
    return repr(struct.unpack('>f', (guid >> 32).to_bytes(4, 'big'))[0])


class Materials:
    """State of one map's conversion: which texture each GUID names, and each material group's GUIDs and layer."""

    def __init__(self, prep):
        self.prep = prep
        self.texture_id, self.bind, self.metadata = prep._texture_id, prep._bind_material_groups_by_guid, prep._material_metadata
        self.pending, self.by_guid, self.unique = [], {}, {}
        self.guids, self.layers = {}, {}

    def remember(self, assets):
        self.pending += [a for a in assets if a.record.asset_type == 0x1000]

    def _index(self):
        pending, self.pending = self.pending, []
        names = {}
        for a in pending:
            key = self.texture_id(a.data, a.record.asset_id)
            names.setdefault(key, {}).setdefault(hashlib.sha256(a.data).digest(), []).append(a.record.asset_id)
        for name, versions in names.items():
            if len(versions) > 1:  # one name, different pixels: keep each
                for ids in versions.values():
                    self.unique.update((i, f'{name}_{ids[0]:016x}') for i in ids)
        for a in pending:
            table = self._table(a.data)
            for entry in table.entries:
                if entry.type_id == TEXTURE_EXPORTS:
                    count, start = struct.unpack_from('>2I', a.data, entry.f0)
                    for i in range(count):
                        high, low = struct.unpack_from('>2I', a.data, entry.f0 + start + i * 24 + 8)
                        self.by_guid[high << 32 | low] = self.name(a.data, a.record.asset_id)

    @staticmethod
    def _table(data):
        import rx2_parser
        table = rx2_parser.RX2File(data)
        table.parse()
        return table

    def name(self, data, asset_id):
        if self.pending:
            self._index()
        return self.unique.get(asset_id) or self.texture_id(data, asset_id)

    def bind_groups(self, data, groups, mesh_count, **options):
        from tools.asset_pipeline.backdrop import texture_groups
        bound, bindings = self.bind(data, groups, mesh_count, **options)
        table = self._table(data)
        channels = texture_groups(data, table, self.prep.RETAIL_TEXTURE_CHANNELS + CHANNELS)
        layers = lightmap_layers(data, table)
        # Keyed by identity: the preparer hands the same group objects to `describe` before it reads the next arena.
        self.guids = {id(g): channels[b['group_index']] for g, b in zip(bound, bindings)}
        self.layers = {id(g): layers[b['group_index']] for g, b in zip(bound, bindings)}
        return bound, bindings

    def describe(self, groups, index):
        meta = self.metadata(groups, index)
        key = id(groups[index]) if index < len(groups) else None
        guids = self.guids.get(key) or {}
        for role, guid in guids.items():
            if role in SCALARS:
                meta['retail_parameters'][role] = [scalar(guid)]
            elif guid in self.by_guid:
                meta['retail_texture_ids'][role] = self.by_guid[guid]
        main = guids.get(meta['texture_channel'])
        if main in self.by_guid:
            meta['texture_id'] = self.by_guid[main]
        if self.layers.get(key) is not None:
            meta['retail_parameters']['lightmap_layer'] = [str(self.layers[key])]
        return meta


def lightmap_layers(data, table):
    """Per material, the layer its lightmap record selects, or None without a lightmap."""
    out = []
    for section in table.entries:
        if section.type_id != MATERIAL:
            continue
        base = section.f0
        header = struct.unpack_from('>8I', data, base)
        for j in range(header[1]):
            at = base + header[3] + j * 32
            name = base + struct.unpack_from('>I', data, at)[0]
            kind = data[name:data.index(b'\0', name)]
            if kind == b'Name':
                out.append(None)
            elif kind == b'lightmap' and out:
                out[-1] = struct.unpack_from('>H', data, at + 6)[0] & 3
    return out


def prune_missing(manifest):
    """Drops references to textures the disc does not ship; returns how many of each role."""
    textures, dropped = manifest['textures'], Counter()
    for mesh in (m for model in manifest['models'] for m in model['meshes']):
        roles = mesh.get('retail_texture_ids') or {}
        for role in [r for r, t in roles.items() if t and t not in textures]:
            del roles[role]
            dropped[role] += 1
        if mesh.get('texture_id') and mesh['texture_id'] not in textures:
            mesh['texture_id'] = None
            dropped['whole mesh'] += 1
    return dict(dropped)


def bake_lightmaps(manifest, root):
    """Bakes every (layer page, layer, color page) a mesh uses, then keeps only the textures still drawn."""
    textures, baked, folder = manifest['textures'], {}, Path('textures') / 'baked'
    (root / folder).mkdir(parents=True, exist_ok=True)
    page = lambda key: (textures[key]['width'], textures[key]['height'], (root / textures[key]['rgba']).read_bytes())
    used = set()
    for mesh in (m for model in manifest['models'] for m in model['meshes']):
        roles = mesh.get('retail_texture_ids') or {}
        layer = ((mesh.get('retail_parameters') or {}).pop('lightmap_layer', None) or [None])[0]
        chroma = roles.pop('chromaticity', None)
        light = roles.get('lightmap')
        if light in textures and layer is not None:
            key = (light, int(layer), chroma if chroma in textures else None)
            if key not in baked:
                name = f'{light}_L{layer}' + (f'_{hashlib.sha1(key[2].encode()).hexdigest()[:12]}' if key[2] else '')
                path = folder / f'{len(baked):06d}.rgba'
                (root / path).write_bytes(bake(page(light), page(key[2]) if key[2] else None, key[1]))
                textures[name] = {**textures[light], 'rgba': str(path), 'cube_faces': 1, 'baked_from': [light, key[2]]}
                baked[key] = name
            roles['lightmap'] = baked[key]
        used.update((mesh.get('texture_id'), *roles.values()))
    manifest['textures'] = {name: entry for name, entry in textures.items() if name in used}
    return len(baked)


@contextmanager
def installed(prep):
    """Skate 2's material rules in place of Skate 3's for one `prepare` call."""
    names = ('_texture_id', '_bind_material_groups_by_guid', '_material_metadata', 'load_district_stream',
             'RETAIL_WORLD_FRAME_SHADER_PREFIXES')
    before = {n: getattr(prep, n) for n in names}
    materials = Materials(prep)

    def load(directory, kind, district):
        assets = before['load_district_stream'](directory, kind, district)
        materials.remember(assets)
        return assets
    prep._texture_id, prep._bind_material_groups_by_guid = materials.name, materials.bind_groups
    prep._material_metadata, prep.load_district_stream = materials.describe, load
    prep.RETAIL_WORLD_FRAME_SHADER_PREFIXES = before['RETAIL_WORLD_FRAME_SHADER_PREFIXES'] + ('terrain.',)
    try:
        yield materials
    finally:
        for name, value in before.items():
            setattr(prep, name, value)
