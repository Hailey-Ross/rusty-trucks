"""Skate 2's own shading values for the skater, next to the rows character-lighting.json has for Skate 3.

Skate 2 stores eight rows per material and its pixel programs bind seven (the hair's, six), so they are not Skate 3's
nine. Each material gets a `skate2` object with the numbers its program reads, and the file `skate2_lights`. A field
whose meaning is not proven keeps the name it has in the settings (Hash_...).
"""
import json
import struct
from pathlib import Path

from tools.asset_pipeline.environment import Collections, floats, key_hash

# The game's programs by what they draw. `surface` is the one for shoes, eyes, trucks and wheels.
SHADERS = {'cacstamp_skin': 'skin', 'cacstamp_face': 'face', 'cacstamp_cloth': 'cloth', 'cacstamp_cloth_ropa': 'cloth',
           'defaultcharacter': 'surface', 'defaultcharacter_ropa': 'surface',
           'cac_hair': 'hair', 'cac_hair_ropa': 'hair'}
STORED_ROWS = 8
# Where each number is in m_params: row, first component, count. The rest of the rows is not read.
LIT = (('brightness', 0, 1, 1), ('rim_fresnel', 0, 2, 1), ('key_color', 1, 0, 3), ('key_fresnel', 1, 3, 1),
       ('key_spec_color', 2, 0, 3), ('key_spec_power', 2, 3, 1), ('rim_spec_color', 3, 0, 3),
       ('rim_spec_power', 3, 3, 1), ('ambient_scale', 5, 3, 1), ('rim_color', 6, 0, 3))
HAIR = (('spec_power', 2, 3, 1), ('ambient_scale', 5, 3, 1))

COLOR_ZONES, COLORS = 'cac_colour_zone', 'cac_colour'
ZONE_SLOT, ZONE_DEFAULT = 'Hash_97220B633B540525', 'Hash_74DF44D2C52AFC68'
COLOR_BASE, COLOR_HIGHLIGHT = 'Hash_97462E6ABC78A423', 'Hash_BC3B0D9B2DB64358'
# The character editor's color slots. Inferred: a new skater wears the slot's default color, the base as
# i_modulateColor1 and the highlight as i_modulateColor2.
TINTED = {'hair': 1, 'skin': 2, 'face': 2}

LOCATIONS = ('default', 'freeskate', 'Hash_EC763034105B866B')
DEFAULT_SH, SECOND_SH = 'default_sh_probe', 'Hash_CE03F027B7192459'
SWITCHES = ('use_world_sh_probes', 'use_worldpainter', 'Hash_9B497535FEAFC4B5', 'Hash_AA2F34032ACF5BFF')


def resolve(collections, kind, key):
    """The fields of a collection with the ones it inherits."""
    try:
        return collections.resolve(kind, key)[0]
    except KeyError as error:
        raise ValueError(f'The settings of Skate 2 have no {kind} {key}') from error


def value(fields, name, where):
    try:
        return fields[key_hash(name)]
    except KeyError as error:
        raise ValueError(f'{where} of Skate 2 has no {name}') from error


def rows(field, width):
    return [floats(item, width) for item in field['array']['items']]


def named(params, layout):
    return {name: params[row][at] if count == 1 else params[row][at:at + count] for name, row, at, count in layout}


def colors(collections):
    """The default color of every slot of the character editor."""
    found = {}
    for (kind, key), row in collections.rows.items():
        # The parent of the zones has no slot of its own.
        if kind != key_hash(COLOR_ZONES) or not row['parent']:
            continue
        zone = resolve(collections, COLOR_ZONES, key)
        slot, = struct.unpack('>i', bytes.fromhex(value(zone, ZONE_SLOT, 'A color zone')['data']))
        color, = struct.unpack_from('>Q', bytes.fromhex(value(zone, ZONE_DEFAULT, 'A color zone')['data']))
        fields = resolve(collections, COLORS, color)
        found[slot] = {name: floats(value(fields, field, 'A color')['data'], 4)[:3]
                       for name, field in (('base', COLOR_BASE), ('highlight', COLOR_HIGHLIGHT))}
    return found


def material(collections, tints, model):
    """`model`: the material name a skater model has, <family>.<collection>."""
    family, key = model.split('.', 1)
    fields = resolve(collections, f'material_{family}', key)
    effect = value(fields, 'effect', f'The material {model}')['data']
    if effect not in SHADERS:
        raise ValueError(f'The skater material {model} uses the unknown shader {effect}')
    params = rows(value(fields, 'm_params', f'The material {model}'), 4)
    if len(params) != STORED_ROWS:
        raise ValueError(f'The skater material {model} has {len(params)} rows instead of {STORED_ROWS}')
    shader = SHADERS[effect]
    found = {'shader': shader, 'effect': effect} | named(params, HAIR if shader == 'hair' else LIT)
    if shader in TINTED:
        if TINTED[shader] not in tints:
            raise ValueError(f'The settings of Skate 2 have no color for {shader}')
        found['color'] = tints[TINTED[shader]]
    return found


def location(collections, key):
    fields = resolve(collections, 'render_locations', key)
    where = f'The location {key}'
    found = {'sun_position': floats(value(fields, 'sun_position', where)['data'], 3),
             'default_sh': rows(value(fields, DEFAULT_SH, where), 3)}
    if len(found['default_sh']) != 9:
        raise ValueError(f'{where} of Skate 2 has {len(found["default_sh"])} ambient rows instead of 9')
    if key_hash(SECOND_SH) in fields:
        found[SECOND_SH] = rows(fields[key_hash(SECOND_SH)], 3)
    return found | {name: bool(int(value(fields, name, where)['data'], 16)) for name in SWITCHES}


def lights(collections):
    """`exposure` is what the disc holds; the programs read it from a constant shared by the whole frame."""
    fields = resolve(collections, 'material_charattributes', 'default')
    shared = rows(value(fields, 'g_charattributes', 'The character lighting'), 4)
    if len(shared) != 3:
        raise ValueError(f'The character lighting of Skate 2 has {len(shared)} rows instead of 3')
    return {'locations': {key: location(collections, key) for key in LOCATIONS},
            'shadow_bias': shared[0][0], 'shadow_radius': shared[0][2], 'exposure': shared[2][2]}


def add(lighting, converted):
    """Adds the values to the contents of character-lighting.json. `converted`: the game's settings (vlt.convert)."""
    collections = Collections(converted)
    tints = colors(collections)
    for entry in lighting['materials'].values():
        entry['skate2'] = material(collections, tints, entry['shader'])
    lighting['skate2_lights'] = lights(collections)
    return lighting


def update(path, converted):
    """add() for the file at `path`, as character_lighting.convert() wrote it."""
    path = Path(path)
    path.write_text(json.dumps(add(json.loads(path.read_text(encoding='utf-8')), converted), allow_nan=False),
                    encoding='utf-8')
