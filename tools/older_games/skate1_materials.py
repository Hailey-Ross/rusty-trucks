"""The first Skate's materials and lightmaps for the map preparer.

Each material parameter is a 24-byte record with the id of the texture it names, and each texture arena exports its own
id. A lightmap page holds up to three grayscale lightmaps; the material's record picks red, green or blue, and the game
colors the brightness through a ramp from its settings. `bake_lightmaps` writes the colored page the engine reads.

Ported from Skate 3 Remaster's s1_materials.py and the ramp in its retail_world.wgsl (MIT,
docs/licenses/skate-3-remaster-MIT.txt, Copyright (c) 2026 Skate 3 Remaster contributors).
"""
import json
import re
import struct
from contextlib import contextmanager
from pathlib import Path

import numpy as np

from .skate2_materials import prune_missing  # noqa: F401 (the same rule for both games)

RENDER_MODEL, MATERIAL, TEXTURE_EXPORTS, SUBREFERENCES = 0x00EB0001, 0x00EB0005, 0x00EB000B, 0x00010007
SUBREFERENCE = 0x00800000
RAMP = 'Hash_1FFDC8E3ACA07C1F', 'Hash_2256FA0A67857D00'
RAMP_KNEES = 'Hash_FA4E22E73F1DC1A6', 'Hash_5A6FE6E59EBC58B7'
RAMP_COLORS = 'Hash_4C28A00FE91DA9C9', 'Hash_AFF6B00F436C0C89', 'Hash_D3FB2DBDBDBDB5AC', 'Hash_E20139F8B5F9A251'
RAMP_TEXELS = 32
EXPOSURE = 'Hash_1FFDC8E3ACA07C1F', 'Hash_8D222C04395B48CC'
EXPOSURE_FIELDS = {'target_luminance': 'Hash_418C16548A4A19D7', 'min': 'Hash_BB6A331328CD6322',
                   'max': 'Hash_9D2C1C81C9021AA1', 'damping': 'Hash_C6A7451BC264D690'}
SHADER_CLASS = 'Hash_D590F15C91FBB4A1'
# NOT RETAIL YET: the Skate 3 material each Skate 1 shader draws as (Skate 3 Remaster's choice); None is not drawn.
DRAWN_AS = {
    None: 'occlusion default',
    'tree.default': 'tree',
    'environmentsimple.diffuse': 'diffuse',
    'environmentsimple.default': (
        'lightmap specmap specnormalmap environmentmap environmentsimplemap d3s1n2uv3 detaillightmap detailspeclightmap '
        'detailnormallightmap terrain groundlayereddiffusemap layeredlightmap railmap watermap diffuseanimmap '
        'diffuseanim2map decalnormalmap'),
    'environment.decal': (
        'decalground decalspecmap decalterrain decallightmap decalenvironmentmap decalgroundlayereddiffuse decal2ground '
        'decaldetailspeclightmap decal2environmentmap decal2specmap'),
    'environment.transparent': (
        'transparentlightmap spectransmap specnormaltransmap environmenttransmap decalmap decalincandescentmap lightcone'),
    'incandescent.default': 'incandescent transparentincandescent glare trafficlight_1 trafficlight_2 diffusevideo',
}
SHADERS = {name: shader for shader, names in DRAWN_AS.items() for name in names.split()}
OVERLAYS = ('decalmap', 'decalincandescentmap')
# NOT RETAIL YET: meters an overlay is lifted off its wall; the game shifts its depth by 1/10000 instead.
LIFT = .004


def sections(data, kind):
    """(table index, offset) of every section of a type."""
    count, table = struct.unpack_from('>I', data, 0x20)[0], struct.unpack_from('>I', data, 0x30)[0]
    for i in range(count):
        offset, *_, found = struct.unpack_from('>6I', data, table + i * 24)
        if found == kind:
            yield i, offset


def texture_ids(data):
    """The ids a texture arena exports."""
    out = []
    for _, at in sections(data, TEXTURE_EXPORTS):
        count, start = struct.unpack_from('>2I', data, at)
        out += [struct.unpack_from('>Q', data, at + start + i * 24 + 8)[0] for i in range(count)]
    return out


def material_records(data):
    """Per material, {parameter: (texture id, last word)}; a lightmap's last word is its channel of the page."""
    (_, base), = sections(data, MATERIAL)
    count, _, table = struct.unpack_from('>3I', data, base)
    out = []
    for i in range(count):
        size, _, start = struct.unpack_from('>3I', data, base + table + i * 12)
        records = {}
        for at in range(base + start, base + start + size * 24, 24):
            name, _, guid, _, word = struct.unpack_from('>2IQ2I', data, at)
            name = data[base + name:data.index(b'\0', base + name)].decode('ascii')
            records.setdefault(name, (guid, word))
        out.append(records)
    return out


def material_slots(data):
    """{subreference: material index}; render models name their meshes' materials by subreference."""
    (index, base), = sections(data, MATERIAL)
    table = struct.unpack_from('>I', data, base + 8)[0]
    manifest = struct.unpack_from('>I', data, 0x34)[0]
    _, count, listing = struct.unpack_from('>3I', data, manifest)
    for offset in struct.unpack_from(f'>{count}I', data, manifest + listing):
        kind, size = struct.unpack_from('>2I', data, manifest + offset)
        if kind == SUBREFERENCES:
            start = struct.unpack_from('>I', data, manifest + offset + 20)[0]
            references = [struct.unpack_from('>2I', data, start + 8 * i) for i in range(size)]
            return {i: (at - table) // 12 for i, (section, at) in enumerate(references)
                    if section == index and at >= table and (at - table) % 12 == 0}
    raise ValueError('the arena has no subreferences')


def base_shader(name):
    """(the shader without its variant prefixes, whether it is alpha tested)."""
    name = (name or '').lower()
    if name == 'default_default':
        return 'default', False
    if not name.startswith('model_'):
        raise ValueError(f'not a Skate 1 shader: {name!r}')
    name = re.sub(r'^(xgames|p0[1-5])', '', name[6:])
    return name.removeprefix('stencil'), name.startswith('stencil')


def drawn_as(name):
    base, _ = base_shader(name)
    if base not in SHADERS:
        raise ValueError(f'unknown Skate 1 shader {name!r}')
    return SHADERS[base]


class Materials:
    """State of one map's conversion: each material group's texture ids."""

    def __init__(self, prep):
        self.prep, self.texture_id, self.metadata = prep, prep._texture_id, prep._material_metadata
        self.records = {}

    def name(self, data, asset_id):
        ids = texture_ids(data)
        return f'0x{ids[0]:016x}' if len(ids) == 1 else self.texture_id(data, asset_id)

    def bind_groups(self, data, groups, mesh_count, **_):
        """(groups in mesh order, one binding per mesh); parsed meshes come in table order."""
        meshes = {}
        for _, at in sections(data, RENDER_MODEL):
            listing = struct.unpack_from('>I', data, at + 0x24)[0]
            for i in range(struct.unpack_from('>H', data, at + 0x30)[0]):
                mesh, reference = struct.unpack_from('>2I', data, at + listing + i * 8)
                if meshes.setdefault(mesh, reference) != reference:
                    raise ValueError(f'mesh {mesh} has two materials')
        records = material_records(data)
        if (len(meshes), len(records)) != (mesh_count, len(groups)):
            raise ValueError(f'{len(meshes)} meshes and {len(records)} materials, parsed {mesh_count} and {len(groups)}')
        slots, bound, bindings = material_slots(data), [], []
        for _, reference in sorted(meshes.items()):
            index = slots.get(reference - SUBREFERENCE, len(groups))
            if index >= len(groups):
                raise ValueError(f'material reference 0x{reference:08X} with {len(groups)} materials')
            bound.append(groups[index])
            bindings.append({'group_index': index, 'material_guid': 0, 'external_reference_guid': 0,
                             'material_handle': reference, 'strategy': 'render_model_subreference'})
        # Keyed by identity: the preparer hands the same group objects to `describe` before it reads the next arena.
        self.records = {id(group): found for group, found in zip(groups, records)}
        return bound, bindings

    def describe(self, groups, index):
        group = groups[index] if index < len(groups) else {}
        original = (group.get('AttribulatorMaterialName') or [None])[0]
        shader, (base, stencil) = drawn_as(original), base_shader(original)
        meta = self.metadata([{**group, 'AttribulatorMaterialName': [shader] if shader else []}], 0)
        parameters, roles = meta['retail_parameters'], meta['retail_texture_ids']
        parameters['AttribulatorMaterialName'] = [original]
        if stencil and not meta['alpha_mode'] or base == 'transparentlightmap':
            meta['alpha_mode'] = 1
        records = self.records.get(id(group), {})
        for role, (guid, _) in records.items():
            if role in self.prep.RETAIL_TEXTURE_CHANNELS and guid:
                roles[role] = f'0x{guid:016x}'
        if 'lightmap' in records:
            parameters['lightmap_channel'] = [str(records['lightmap'][1])]
        if meta['texture_channel'] in roles:
            meta['texture_id'] = roles[meta['texture_channel']]
        return meta


def decal_uvs(data, *, attributes, **buffer):
    """A decal's picture uses the third set of texture coordinates, or the first (tiled) where a mesh has two."""
    import retail_lightmap_uv as uv
    sets = uv._texture_coordinates(attributes)
    if not sets:
        return None
    usage, _, attribute = sets[2] if len(sets) > 2 else sets[0]
    try:
        found = uv.decode_lightmap_uvs(data, attributes=[attribute, attribute], **buffer)  # reads the second it is given
    except ValueError as error:
        if 'non-finite' not in str(error):
            raise
        return None  # other data: no decal mesh has it
    return uv.DecalUvDecode(found.values, found.format_code, found.offset, usage)


def finish(manifest, root):
    """Leaves out what is not drawn here (occluders, far copies beside their near ones) and settles the decals."""
    for model in manifest['models']:
        model['meshes'] = [m for m in model['meshes'] if m.get('shader_name') and not m['name'].endswith('LowLOD')]
        lifted = []
        for mesh in model['meshes']:
            if mesh['shader_name'] == 'environment.decal':
                art = mesh.get('decal_uv') is not None
                mesh['shader_name'] = 'environment.decal_tileable' if art else 'environmentsimple.default'
                if not art:
                    mesh['retail_texture_ids'].pop('decal', None)
            if base_shader(mesh['retail_parameters']['AttribulatorMaterialName'][0])[0] in OVERLAYS:
                lifted.append(mesh['index'])
        if lifted:
            lift(Path(root) / model['npz'], lifted)


def lift(path, meshes):
    with np.load(path, allow_pickle=False) as archive:
        arrays = {name: archive[name] for name in archive.files}
    for i in meshes:
        corners = arrays[f'vertices_{i}'][arrays[f'faces_{i}']]
        normals = np.zeros_like(arrays[f'vertices_{i}'])
        faces = np.cross(corners[:, 1] - corners[:, 0], corners[:, 2] - corners[:, 0])
        for corner in range(3):
            np.add.at(normals, arrays[f'faces_{i}'][:, corner], faces)
        size = np.linalg.norm(normals, axis=1, keepdims=True)
        arrays[f'vertices_{i}'] = arrays[f'vertices_{i}'] + LIFT * normals / np.maximum(size, 1e-20)
    np.savez(path, **arrays)


def ramp_table(knees, colors):
    """The color of each of the 256 brightness values: four colors, linear between two knee texels of a 32-texel strip."""
    places, strip = [0, *knees, RAMP_TEXELS - 1], np.arange(RAMP_TEXELS)
    texels = [np.interp(strip, places, [int(255 * color[axis]) for color in colors]) for axis in range(3)]
    at = np.clip(np.arange(256) / 255 * RAMP_TEXELS - .5, 0, RAMP_TEXELS - 1)
    table = np.stack([np.interp(at, strip, values) for values in texels], 1)
    return np.round(table).astype(np.uint8)


def light_ramp(vault):
    """The game's own ramp, from its settings (`skater.vlt`)."""
    from tools.asset_pipeline.vlt import convert
    stem = Path(vault).with_suffix('')
    rows = convert(stem, stem, ())['collections']
    fields = next(row['fields'] for row in rows if (row['class'], row['key']) == RAMP)
    return ramp_table([int(fields[name]['data'], 16) for name in RAMP_KNEES],
                      [struct.unpack('>3f', bytes.fromhex(fields[name]['data'])[:12]) for name in RAMP_COLORS])


def shadow_color(vault):
    """What a full shadow leaves of the baked light, squared as the engine reads a page: the program caps a lightmap's
    brightness at half the setting before the ramp colors it. Every world shader inherits this one row."""
    from tools.asset_pipeline.vlt import convert
    stem = Path(vault).with_suffix('')
    row = next(row for row in convert(stem, stem, ('shadow_color',))['collections']
               if (row['class'], row['key']) == (SHADER_CLASS, 'default'))
    brightness = struct.unpack('>f', bytes.fromhex(row['fields']['shadow_color']['data'])[:4])[0] / 2
    return [round((int(c) / 255) ** 2, 5) for c in light_ramp(vault)[round(brightness * 255)]]


def render_parameters(vault, assets):
    """private/render-parameters.json: the rows the engine reads by name, and private/exposure.json."""
    path = Path(assets) / 'private/render-parameters.json'
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps({'rendering.blended_shadow': [[*shadow_color(vault), 0.0]],
                                'rendering.lit_scale': [[lit_scale(vault), 0.0, 0.0, 0.0]],
                                # Its trees take the baked light as it is: scale 1, no view term, no floor.
                                'rendering.default': [[1.0, 1.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0], [0.0] * 4]}), encoding='utf-8')
    path.with_name('exposure.json').write_text(json.dumps(exposure(vault)), encoding='utf-8')


def setting(vault, row, names, field):
    """The first number of one field of the game's settings."""
    from tools.asset_pipeline.vlt import convert
    stem = Path(vault).with_suffix('')
    found = next(r for r in convert(stem, stem, names)['collections'] if (r['class'], r['key']) == row)
    return struct.unpack('>f', bytes.fromhex(''.join(found['fields'][field]['data'].split()))[:4])[0]


def lit_scale(vault):
    """Every lit surface is its texture times its light times this, squared as the engine's light is."""
    return round(setting(vault, (SHADER_CLASS, 'default'), ('diffuse_scale',), 'diffuse_scale') ** 2, 5)


def exposure(vault):
    """The game's exposure loop (0x8273E7F0): once a frame, times 1 + damping * (target - what its bright pass shows)."""
    return {**{name: round(setting(vault, EXPOSURE, (), field), 5) for name, field in EXPOSURE_FIELDS.items()}, 'plain': True}


def bake_lightmaps(manifest, root, ramp):
    """Writes every (page, channel) a mesh uses through the ramp, then keeps only the textures still drawn."""
    textures, baked, used = manifest['textures'], {}, set()
    folder = Path('textures') / 'baked'
    (Path(root) / folder).mkdir(parents=True, exist_ok=True)
    for mesh in (m for model in manifest['models'] for m in model['meshes']):
        roles = mesh['retail_texture_ids']
        channel = (mesh['retail_parameters'].pop('lightmap_channel', None) or [None])[0]
        light = roles.get('lightmap')
        if light in textures and channel is not None:
            key = light, int(channel)
            if key not in baked:
                path = folder / f'{len(baked):06d}.rgba'
                page = np.frombuffer((Path(root) / textures[light]['rgba']).read_bytes(), np.uint8).reshape(-1, 4)
                (Path(root) / path).write_bytes(bake(page, key[1], ramp))
                baked[key] = f'{light}_C{channel}'
                textures[baked[key]] = {**textures[light], 'rgba': str(path), 'baked_from': light}
            roles['lightmap'] = baked[key]
        used.update((mesh.get('texture_id'), *roles.values()))
    manifest['textures'] = {name: entry for name, entry in textures.items() if name in used}
    return len(baked)


def bake(page, channel, ramp):
    out = np.full((len(page), 4), 255, np.uint8)
    out[:, :3] = ramp[page[:, channel]]
    return out.tobytes()


@contextmanager
def installed(prep):
    """Skate 1's material rules in place of Skate 3's for one `prepare` call."""
    materials = Materials(prep)
    rules = {'_texture_id': materials.name, '_bind_material_groups_by_guid': materials.bind_groups,
             '_material_metadata': materials.describe, 'decode_decal_uvs': decal_uvs}
    before = {name: getattr(prep, name) for name in rules}
    for name, rule in rules.items():
        setattr(prep, name, rule)
    try:
        yield materials
    finally:
        for name, value in before.items():
            setattr(prep, name, value)
