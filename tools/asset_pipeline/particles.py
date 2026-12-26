"""Particle sprites and emitter data from the owned disc.

Writes assets/private/particles/<name>.png (steam, dust, pebble, grass, leaf,
fluff, cameraflash, water) from data/big/miscboot.big particletextures.rx2,
and assets/private/particles/effects.json from the skatercollections vault
(Sk8::ParticleSystem rows and their trigger tables, doc 51). Texture names
follow the `<name>.Texture` strings in the resource, which appear in texture
order. No game content is embedded in this tool: the names below only resolve
vault hashes.
"""
import json
import re
import struct
import sys
from pathlib import Path

from tools.owned_game.big import BigArchive

from .vlt import hash64

SOURCE = 'data/content/textures/particletextures.rx2'
NAME_PATTERN = re.compile(rb'([A-Za-z0-9_]+)\.Texture')

PARTICLE_CLASS = 0x492ACCE7FBC7CFDF
SURFACE_CLASS = 0xEAF8CDDB5291D77F
PROP_CLASS = 0x854ED497C4CB2963
LOCATOR_CLASS = 0x913E8216B8C088DA
AMBIENT_CLASS = 0x2ED78B7B06A00E35
FLUFF_FIELD = 0x138BA0C311B204F8

EFFECT_NAMES = ('smoke', 'steam', 'leaf', 'dustland', 'dustslide', 'pebble', 'grassland', 'grassslide', 'water',
                'splash', 'small_dmo', 'dmodustland', 'dmodustslide', 'fluff', 'camera_flash', 'invalid', 'dmoslide')
ROW_NAMES = ('default', 'local', 'nonlocal', 'dust', 'small_dust', 'water', 'invalid')
FIELD_NAMES = {
    'VelocityVariance': 'velocity_variance', 'Velocity': 'velocity', 'RotationVelocityVariance': 'rotation_velocity_variance',
    'RotationVelocity': 'rotation_velocity', 'EmissionRadius': 'emission_radius', 'Texture': 'texture',
    'visible_distance': 'visible_distance', 'type': 'type', 'ScaleVariance': 'scale_variance',
    'ScaleGrowthRate': 'scale_growth_rate', 'Scale': 'scale', 'LifeVariance': 'life_variance', 'Life': 'life',
    'Gravity': 'gravity', 'EmissionRateVariance': 'emission_rate_variance', 'EmissionRate': 'emission_rate',
    'EmissionDuration': 'emission_duration', 'Drag': 'drag', 'MaxParticleCount': 'max_particle_count',
}
UNNAMED_FIELDS = {
    0x49C294CB63FA9670: 'box_extent', 0x47016E1B7F41A83E: 'box_base', 0x70A7C7086077B650: 'color_extent',
    0x72E218331837D3E3: 'unused_152', 0x85BEF2EE68B5ED79: 'fade_out_pct', 0xDBB7EADAC94144C2: 'fade_in_pct',
}
# Executable constants (research b1157 part B); exported as data so mods can tune them.
CONSTANTS = {
    'wheel_speed_gate': 1.0,
    'wheel_slip_gate': 0.0,
    'waypoint_removal_factor': 1.5,
    'max_effects_per_type': 64,
    'percent_scale': 0.01,
    'quad_half_size': 0.5,
    'fluff_bounds': [-360.0, 215.0, -1850.0, -2200.0],
    'fallback_surface': 3,
}


def texture_names(raw):
    """`<name>.Texture` strings in file order, one per texture."""
    return [m.group(1).decode('ascii').lower() for m in NAME_PATTERN.finditer(raw)]


def _known(names):
    return {f'Hash_{hash64(n):016X}': n for n in names}


def _key_hex(label):
    return int(label[5:], 16) if label.startswith('Hash_') else hash64(label)


def _effect_id(key, effect_names):
    return effect_names.get(f'Hash_{key:016X}', f'{key:016X}')


def _value(field):
    kind, data = field['type'], field['data']
    if kind == 'EA::Reflection::Text':
        return data
    raw = bytes.fromhex(data)
    if kind == 'EA::Reflection::Float':
        return struct.unpack('>f', raw[:4])[0]
    if kind == 'Math::Vector3':
        return list(struct.unpack('>3f', raw[:12]))
    if kind == 'Attrib::Types::Vector4':
        return list(struct.unpack('>4f', raw[:16]))
    if kind == 'EA::Reflection::Int16':
        return struct.unpack('>h', raw[:2])[0]
    if kind == 'Attrib::RefSpec':
        return struct.unpack('>QQ', raw[:16])
    return int.from_bytes(raw[:4], 'big')


def _rows(converted, cls):
    label = f'Hash_{cls:016X}'
    return [r for r in converted['collections'] if r['class'] == label]


def _resolved(rows, row):
    """A row's fields with its parents' fields under them (vault inheritance)."""
    by_key = {r['key']: r for r in rows}
    chain, seen = [], set()
    while row is not None and row['key'] not in seen:
        seen.add(row['key'])
        chain.append(row)
        row = by_key.get(row['parent']) if row['parent'] else None
    fields = {}
    for item in reversed(chain):
        fields.update(item['fields'])
    return fields


def _field_name(label, names):
    if label in names:
        return names[label]
    key = _key_hex(label)
    return UNNAMED_FIELDS.get(key, label if not label.startswith('Hash_') else f'{key:016X}')


def effects(converted):
    """The effects.json document from a converted skatercollections vault."""
    effect_names = _known(EFFECT_NAMES)
    row_names = _known(ROW_NAMES)
    field_names = {f'Hash_{hash64(k):016X}': v for k, v in FIELD_NAMES.items()} | FIELD_NAMES
    other_names = _known(('land', 'slide', 'effects', 'particleeffect'))

    def row_id(row):
        return row_names.get(row['key'], effect_names.get(row['key'], row['key'].removeprefix('Hash_')))

    def ref(value):
        return _effect_id(value[1], effect_names) if value[0] == PARTICLE_CLASS else None

    rows = _rows(converted, PARTICLE_CLASS)
    emitters = []
    for row in rows:
        out = {'id': row_id(row), 'key': f'{_key_hex(row["key"]):016X}'}
        for label, field in _resolved(rows, row).items():
            name = _field_name(label, field_names)
            value = _value(field)
            if name == 'texture':
                value = value.removesuffix('.Texture').lower()
            out[name] = value
        emitters.append(out)
    emitters.sort(key=lambda e: (e.get('type', 0), e['id']))

    surfaces = {}
    rows = _rows(converted, SURFACE_CLASS)
    for row in rows:
        fields = _resolved(rows, row)
        table = next((f for label, f in fields.items()
                      if other_names.get(label, label) == 'effects' and 'array' in f), None)
        entries = []
        for item in (table['array']['items'] if table else []):
            raw = bytes.fromhex(item)
            surface, = struct.unpack_from('>I', raw, 0)
            slots = [ref(struct.unpack_from('>QQ', raw, at)) for at in (8, 32, 56)]
            entries.append({'surface': surface, 'land': slots[0], 'slide': slots[1], 'roll_rear': slots[2]})
        surfaces[row_id(row)] = entries

    def refs_and_values(cls):
        rows = _rows(converted, cls)
        result = []
        for row in rows:
            out = {'id': row_id(row)}
            for label, field in _resolved(rows, row).items():
                name = other_names.get(label, label if not label.startswith('Hash_') else label[5:])
                value = _value(field)
                out[name] = ref(value) if field['type'] == 'Attrib::RefSpec' else value
            result.append(out)
        return result

    ambient = refs_and_values(AMBIENT_CLASS)
    fluff_label = f'{FLUFF_FIELD:016X}'
    for row in ambient:
        if fluff_label in row:
            row['fluff'] = row.pop(fluff_label)
    return {
        'version': 1,
        'constants': CONSTANTS,
        'emitters': emitters,
        'skater_surfaces': surfaces,
        'props': refs_and_values(PROP_CLASS),
        'world_locators': refs_and_values(LOCATOR_CLASS),
        'ambient': ambient,
    }


def convert(game_root, assets, converted=None):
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
        raise ValueError(f'Particle texture names do not match textures: {names} vs {len(parsed.textures)}')
    output = Path(assets) / 'private/particles'
    output.mkdir(parents=True, exist_ok=True)
    for name, texture in zip(names, parsed.textures):
        if not texture.rgba:
            raise ValueError(f'Particle texture {name} did not decode')
        Image.frombytes('RGBA', (texture.width, texture.height), texture.rgba).save(output / f'{name}.png')
    if converted is not None:
        (output / 'effects.json').write_text(json.dumps(effects(converted), indent=1), encoding='utf-8')
    return names
