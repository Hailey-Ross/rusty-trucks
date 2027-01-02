"""The first Skate's own shading values for the skater, next to the rows character-lighting.json has for Skate 3.

Each material gets a `skate1` object, and the file `skate1_lights`: the game's three light presets by key. A field whose
meaning is not proven keeps the name it has in the settings (Hash_...) or, inside a light, its offset in hexadecimal.
"""
import struct

from tools.asset_pipeline.environment import Collections, floats, key_hash
from tools.asset_pipeline.vlt import take

MATERIALS, LIGHTS = 'material_model', 'Hash_0E902F3F038A483C'
MODEL = 'model_'
# The settings only hold the hashes of these names; the game's shaders spell them out.
NAMES = ('ambient_color', 'anisotropy', 'anisotropy_roughness', 'brightness_modulator', 'desaturate', 'diffuse_scale',
         'diffuse_tint', 'exposure', 'fog_colour', 'fog_near_taper_max', 'fresnel_exponent', 'light_channels',
         'lightmap_level', 'LM_Hi_Col', 'LM_Lo_Col', 'luminance_color', 'mipmap_control', 'normal_map_brightness',
         'palette', 'rimLightSpread', 'rimLightSunCrank', 'rimLightTint', 'second_spec', 'shadow_bias', 'shadow_color',
         'spec_multiplier', 'spec_power', 'spec_shadow_mintapermax', 'spec_spread', 'spec_spread_sec', 'spec_tint',
         'spec_tint2', 'spec_tint_sheen', 'viewtransparency', 'vtx_offset', 'zbias')
BY_HASH = {key_hash(name): name for name in (*NAMES, 'ambient')}
TECHNIQUE, TECHNIQUE_NAME = 'technique', 48
# The board shares its shader with the shoes; only its material tells them apart.
BOARD = 'board'
SHADERS = {'characterskin': 'skin', 'characterspec': 'cloth', 'characterspecds': 'cloth_ds', 'hairnormalspec': 'hair'}

PRESETS = ('Hash_FC732252DE3F8E82', 'Hash_90443E3BE2A7E4DB', 'Hash_08673FA48BE00C18')
DIRECTIONAL = ('key_light', 'sec_light', 'fill_light', 'rim_light')
DIRECTIONAL_SIZE, ENABLED = 144, 0x80
DIRECTIONAL_FIELDS = (
    ('sun_color', 0x00, '4f'), ('sun_spec_color', 0x10, '4f'), ('shadow_color', 0x20, '4f'),
    ('shadow_spec_color', 0x30, '4f'), ('direction', 0x40, '3f'), ('sun_intensity', 0x4C, 'f'),
    ('shadow_intensity', 0x50, 'f'), ('spread', 0x54, '2f'), ('5C', 0x5C, '3f'), ('68', 0x68, 'f'),
    ('sun_spec_intensity', 0x6C, 'f'), ('shadow_spec_intensity', 0x70, 'f'), ('74', 0x74, '2f'), ('7C', 0x7C, 'I'))
SIMPLE, SIMPLE_SIZE = 'lights', 48
SIMPLE_FIELDS = (('00', 0x00, '3f'), ('0C', 0x0C, 'f'), ('color', 0x10, '4f'), ('20', 0x20, '4f'))


def record(raw, size, layout):
    data = bytes.fromhex(raw)
    if len(data) != size:
        raise ValueError(f'A light of the first Skate has {len(data)} bytes instead of {size}')
    found = {}
    for name, offset, form in layout:
        values = struct.unpack_from(f'>{form}', data, offset)
        found[name] = list(values) if len(values) > 1 else values[0]
    return found


def directional(raw):
    return record(raw, DIRECTIONAL_SIZE, DIRECTIONAL_FIELDS) | {'enabled': bytes.fromhex(raw)[ENABLED] != 0}


def resolve(collections, kind, key):
    """The fields of a collection with the ones it inherits."""
    try:
        return collections.resolve(kind, key)[0]
    except KeyError as error:
        raise ValueError(f'The settings of the first Skate have no {kind} {key}') from error


def numbers(fields):
    """The single numbers and vectors of a collection by name."""
    found = {}
    for key, field in fields.items():
        kind = field['type'].rsplit('::', 1)[-1]
        if 'array' not in field and kind in ('Vector4', 'Float'):
            values = floats(field['data'], 4 if kind == 'Vector4' else 1)
            found[BY_HASH.get(key, f'Hash_{key:016X}')] = values if kind == 'Vector4' else values[0]
    return found


def technique(fields, strings):
    """The name of the first technique, which draws the model; the others draw its shadow and its ghost."""
    first = bytes.fromhex(fields[key_hash(TECHNIQUE)]['array']['items'][0])
    start, = struct.unpack_from('>I', first, TECHNIQUE_NAME)
    take(strings, start, 1)
    return bytes(strings[start:strings.index(b'\0', start)]).decode('ascii')


def material(collections, strings, model):
    """`model`: the material name a skater model has, model_<collection>."""
    key = model.removeprefix(MODEL)
    fields = resolve(collections, MATERIALS, key)
    name = technique(fields, strings)
    if name not in SHADERS:
        raise ValueError(f'The skater material {key} uses the unknown shader {name}')
    return {'shader': BOARD if key == BOARD else SHADERS[name], 'technique': name} | numbers(fields)


def preset(collections, key):
    fields = resolve(collections, LIGHTS, key)
    return ({name: directional(fields[key_hash(name)]['data']) for name in DIRECTIONAL} | numbers(fields)
            | {SIMPLE: [record(item, SIMPLE_SIZE, SIMPLE_FIELDS)
                        for item in fields[key_hash(SIMPLE)]['array']['items']]})


def add(lighting, converted, strings):
    """Adds the values to the contents of character-lighting.json. `converted`: the game's settings (vlt.convert);
    `strings`: its skater.bin, which holds the names of the techniques."""
    collections = Collections(converted)
    for entry in lighting['materials'].values():
        entry['skate1'] = material(collections, strings, entry['shader'])
    lighting['skate1_lights'] = {key: preset(collections, key) for key in PRESETS}
    return lighting
