import json
import struct
import tempfile
import unittest
from pathlib import Path

from tools.asset_pipeline.vlt import hash64
from tools.older_games import skate2_shading as shading


def hashed(name):
    return name if name.startswith('Hash_') else f'Hash_{hash64(name):016X}'


def raw(form, *values):
    return struct.pack(f'>{form}', *values).hex()


def vector(*values):
    return {'type': 'Vector', 'data': raw(f'{len(values)}f', *values)}


def array(*items):
    return {'type': 'Vector', 'data': '', 'array': {'items': [raw(f'{len(i)}f', *i) for i in items]}}


def row(kind, key, parent='', **fields):
    return {'class': hashed(kind), 'key': key, 'parent': parent, 'fields': {hashed(k): v for k, v in fields.items()}}


def params(start=0, count=8):
    """Every number is its place in the rows plus `start`."""
    return array(*([start + 4 * r + c for c in range(4)] for r in range(count)))


def character(key, effect, parent='default', **fields):
    return row('material_character', key, parent, effect={'type': 'EA::Reflection::Text', 'data': effect}, **fields)


def zone(slot, color):
    return row('cac_colour_zone', f'zone_{color}', 'default', **{
        shading.ZONE_SLOT: {'type': 'Slot', 'data': raw('i', slot)},
        shading.ZONE_DEFAULT: {'type': 'Ref', 'data': raw('2Q', hash64(color), 0)}})


def color(key, base, highlight):
    return row('cac_colour', key, **{shading.COLOR_BASE: vector(*base, 0),
                                     shading.COLOR_HIGHLIGHT: vector(*highlight, 0)})


def settings(*extra, shared=3, ambient=9):
    flag = {'type': 'EA::Reflection::Bool', 'data': '01'}
    off = {'type': 'EA::Reflection::Bool', 'data': '00'}
    return {'collections': [
        character('default', 'defaultcharacter', '', m_params=params(100)),
        character('skin', 'cacstamp_skin', m_params=params()), character('face', 'cacstamp_face'),
        character('cloth', 'cacstamp_cloth'), character('shoe', 'defaultcharacter'), character('hair', 'cac_hair'),
        character('odd', 'vehicle'), character('short', 'cacstamp_cloth', m_params=params(count=7)),
        row('cac_colour_zone', 'default', **{shading.ZONE_SLOT: {'type': 'Slot', 'data': raw('i', -1)}}),
        zone(1, 'brown'), zone(2, 'pale'), color('brown', (1, 2, 3), (4, 5, 6)), color('pale', (7, 8, 9), (10, 11, 12)),
        row('render_locations', 'default', sun_position=vector(1, 2, 3),
            default_sh_probe=array(*[[i] * 3 for i in range(ambient)]),
            **{shading.SECOND_SH: array([5, 6, 7])}, **{name: off for name in shading.SWITCHES}),
        row('render_locations', 'freeskate', 'default', use_world_sh_probes=flag),
        row('render_locations', shading.LOCATIONS[2], 'default', sun_position=vector(4, 5, 6)),
        row('material_charattributes', 'default', g_charattributes=params(count=shared)), *extra]}


def lit(*materials):
    return {'materials': {f'Retail_{i}': {'shader': f'character.{m}', 'params': [[0] * 4] * 8}
                          for i, m in enumerate(materials)}, 'default_sh': []}


def added(name):
    return shading.add(lit(name), settings())['materials']['Retail_0']


class Materials(unittest.TestCase):
    def test_every_number_comes_from_its_place_in_the_rows(self):
        part = added('skin')
        self.assertEqual((part['shader'], len(part['params'])), ('character.skin', 8))
        self.assertEqual(part['skate2'], {
            'shader': 'skin', 'effect': 'cacstamp_skin', 'brightness': 1, 'rim_fresnel': 2, 'key_color': [4, 5, 6],
            'key_fresnel': 7, 'key_spec_color': [8, 9, 10], 'key_spec_power': 11, 'rim_spec_color': [12, 13, 14],
            'rim_spec_power': 15, 'ambient_scale': 23, 'rim_color': [24, 25, 26],
            'color': {'base': [7, 8, 9], 'highlight': [10, 11, 12]}})

    def test_hair_has_only_what_its_program_reads(self):
        self.assertEqual(added('hair')['skate2'], {
            'shader': 'hair', 'effect': 'cac_hair', 'spec_power': 111, 'ambient_scale': 123,
            'color': {'base': [1, 2, 3], 'highlight': [4, 5, 6]}})

    def test_the_program_names_the_shader_and_rows_are_inherited(self):
        found = {name: added(name)['skate2'] for name in ('face', 'cloth', 'shoe')}
        self.assertEqual([f['shader'] for f in found.values()], ['face', 'cloth', 'surface'])
        self.assertEqual({f['brightness'] for f in found.values()}, {101})
        self.assertEqual(['color' in f for f in found.values()], [True, False, False])

    def test_what_is_missing_or_unknown_is_an_error(self):
        for name, message in (('nothing', 'nothing'), ('odd', 'unknown shader vehicle'), ('short', '7 rows')):
            with self.subTest(name), self.assertRaisesRegex(ValueError, message):
                added(name)
        plain = settings()
        plain['collections'] = [r for r in plain['collections'] if r['key'] != 'zone_brown']
        with self.assertRaisesRegex(ValueError, 'no color for hair'):
            shading.add(lit('hair'), plain)


class Lights(unittest.TestCase):
    def test_locations_inherit_and_the_shared_numbers_are_named(self):
        found = shading.add(lit(), settings())['skate2_lights']
        self.assertEqual((found['shadow_bias'], found['shadow_radius'], found['exposure']), (0, 2, 10))
        self.assertEqual(list(found['locations']), list(shading.LOCATIONS))
        default, free, world = found['locations'].values()
        self.assertEqual([p['sun_position'] for p in (default, free, world)], [[1, 2, 3], [1, 2, 3], [4, 5, 6]])
        self.assertEqual(world['default_sh'], [[i] * 3 for i in range(9)])
        self.assertEqual(world[shading.SECOND_SH], [[5, 6, 7]])
        self.assertEqual([p['use_world_sh_probes'] for p in (default, free, world)], [False, True, False])

    def test_lights_of_another_size_are_an_error(self):
        for changed, message in (({'shared': 2}, '2 rows'), ({'ambient': 8}, '8 ambient rows')):
            with self.subTest(changed), self.assertRaisesRegex(ValueError, message):
                shading.add(lit(), settings(**changed))


class File(unittest.TestCase):
    def test_the_file_keeps_what_it_had(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / 'character-lighting.json'
            path.write_text(json.dumps(lit('cloth')), encoding='utf-8')
            shading.update(path, settings())
            found = json.loads(path.read_text(encoding='utf-8'))
        self.assertEqual(set(found), {'materials', 'default_sh', 'skate2_lights'})
        self.assertEqual(found['materials']['Retail_0']['params'], [[0] * 4] * 8)


if __name__ == '__main__':
    unittest.main()
