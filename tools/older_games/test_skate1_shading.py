import json
import struct
import unittest

from tools.asset_pipeline.vlt import hash64
from tools.older_games import skate1_shading as shading

STRINGS = b'\0characterskin\0characterspec\0odd\0'
VECTOR = 'rw::math::Vector4'


def hashed(name):
    return f'Hash_{hash64(name):016X}'


def vector(*values):
    return {'type': VECTOR, 'data': struct.pack('>4f', *values).hex()}


def techniques(*names):
    items = [(bytes(48) + struct.pack('>2I', STRINGS.index(n.encode() + b'\0'), 0)).hex() for n in names]
    return {'type': 'Sk8::Render::tTechniqueData', 'data': '', 'array': {'items': items}}


def row(kind, key, parent='', **fields):
    return {'class': kind, 'key': key, 'parent': parent, 'fields': fields}


def sun(scale=1, enabled=1):
    """Every number of the record is its offset times `scale`, except the two flags."""
    data = bytearray(struct.pack('>36f', *(scale * 4 * i for i in range(36))))
    struct.pack_into('>I4B', data, 0x7C, 1, enabled, 9, 9, 9)
    return {'type': 'Sk8::Render::cDirectionalLightData', 'data': data.hex()}


def light_rows():
    lamp = struct.pack('>12f', 1, 2, 3, .5, 4, 5, 6, 7, 0, 0, 0, 0).hex()
    lights = {'type': 'Sk8::Render::cSimpleLightData', 'data': '', 'array': {'items': [lamp, lamp]}}
    base = row(shading.LIGHTS, 'base', Hash_0000000000000ABC={'type': 'EA::Reflection::Float',
                                                             'data': struct.pack('>f', .25).hex()})
    fields = {hashed(n): sun(i + 1) for i, n in enumerate(shading.DIRECTIONAL)} | {
        hashed('lights'): lights, hashed('ambient'): vector(1, 2, 3, 4)}
    return [base, *(row(shading.LIGHTS, key, 'base', **fields) for key in shading.PRESETS)]


def settings(*extra):
    materials = [
        row(hashed('material_model'), 'default', **{hashed('fog_colour'): vector(9, 9, 9, 9),
                                                    hashed('spec_power'): vector(1, 1, 1, 1)}),
        row(hashed('material_model'), hashed('face'), 'default', **{
            hashed('spec_power'): vector(5, 6, 7, 8), 'Hash_0000000000000DEF': vector(1, 0, 0, 0),
            hashed('technique'): techniques('characterskin', 'odd')}),
        row(hashed('material_model'), hashed('board'), 'default', **{hashed('technique'): techniques('characterspec')}),
        row(hashed('material_model'), hashed('shoe'), 'board', **{}),
        row(hashed('material_model'), hashed('strange'), 'default', **{hashed('technique'): techniques('odd')})]
    return {'collections': [*materials, *light_rows(), *extra]}


def lit(**materials):
    return {'materials': {f'Retail_{slot}': {'shader': name, 'params': []} for slot, name in materials.items()},
            'default_sh': []}


class Materials(unittest.TestCase):
    def added(self, name):
        return shading.add(lit(Part=name), settings(), STRINGS)['materials']['Retail_Part']

    def test_own_values_win_over_inherited_ones_and_unknown_names_stay(self):
        part = self.added('model_face')
        self.assertEqual((part['shader'], part['params']), ('model_face', []))
        self.assertEqual(part['skate1'], {
            'shader': 'skin', 'technique': 'characterskin', 'spec_power': [5, 6, 7, 8], 'fog_colour': [9, 9, 9, 9],
            'Hash_0000000000000DEF': [1, 0, 0, 0]})

    def test_the_board_is_told_apart_from_cloth_with_the_same_shader(self):
        found = [self.added(f'model_{name}')['skate1'] for name in ('board', 'shoe')]
        self.assertEqual([(f['shader'], f['technique']) for f in found],
                         [('board', 'characterspec'), ('cloth', 'characterspec')])

    def test_a_missing_material_or_an_unknown_shader_is_an_error(self):
        with self.assertRaisesRegex(ValueError, 'nothing'):
            self.added('model_nothing')
        with self.assertRaisesRegex(ValueError, 'unknown shader odd'):
            self.added('model_strange')


class Lights(unittest.TestCase):
    def test_presets_have_every_field_at_its_offset(self):
        lights = shading.add(lit(), settings(), STRINGS)['skate1_lights']
        self.assertEqual(list(lights), list(shading.PRESETS))
        found = lights[shading.PRESETS[0]]
        self.assertEqual(found['key_light'], {
            'sun_color': [0, 4, 8, 12], 'sun_spec_color': [16, 20, 24, 28], 'shadow_color': [32, 36, 40, 44],
            'shadow_spec_color': [48, 52, 56, 60], 'direction': [64, 68, 72], 'sun_intensity': 76,
            'shadow_intensity': 80, 'spread': [84, 88], '5C': [92, 96, 100], '68': 104, 'sun_spec_intensity': 108,
            'shadow_spec_intensity': 112, '74': [116, 120], '7C': 1, 'enabled': True})
        self.assertEqual([found[n]['sun_intensity'] for n in shading.DIRECTIONAL], [76, 152, 228, 304])
        self.assertEqual((found['ambient'], found['Hash_0000000000000ABC']), ([1, 2, 3, 4], .25))
        self.assertEqual(found['lights'],
                         [{'00': [1, 2, 3], '0C': .5, 'color': [4, 5, 6, 7], '20': [0, 0, 0, 0]}] * 2)

    def test_a_light_that_is_off_or_has_another_size(self):
        self.assertFalse(shading.directional(sun(enabled=0)['data'])['enabled'])
        with self.assertRaisesRegex(ValueError, '143 bytes'):
            shading.directional(sun()['data'][2:])

    def test_the_result_can_be_written(self):
        json.dumps(shading.add(lit(Part='model_face'), settings(), STRINGS), allow_nan=False)


if __name__ == '__main__':
    unittest.main()
