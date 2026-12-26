"""Particle sprite names and emitter export, independent of owned game assets."""
import struct
import unittest

from .particles import effects, texture_names
from .vlt import hash64


def label(name):
    return f'Hash_{hash64(name):016X}'


def f32(value):
    return {'type': 'EA::Reflection::Float', 'data': struct.pack('>f', value).hex().upper()}


def vec3(x, y, z):
    return {'type': 'Math::Vector3', 'data': struct.pack('>4f', x, y, z, 0).hex().upper()}


def ref(key):
    return {'type': 'Attrib::RefSpec', 'data': struct.pack('>QQQ', 0x492ACCE7FBC7CFDF, hash64(key), 0).hex().upper()}


def surface_row(surface, land, slide, roll):
    raw = struct.pack('>II', surface, 0)
    for key in (land, slide, roll):
        raw += struct.pack('>QQQ', 0x492ACCE7FBC7CFDF, hash64(key), 0)
    return raw.hex().upper()


def synthetic():
    emitter = {
        label('Life'): f32(0.5), label('LifeVariance'): f32(0.25), 'Gravity': f32(-0.5),
        label('Velocity'): vec3(1, 2, 3), label('Texture'): {'type': 'EA::Reflection::Text', 'data': 'Dust.Texture'},
        'type': {'type': 'Sk8::ParticleSystem::eParticleEffectTypeId', 'data': '00000003'},
        'Hash_85BEF2EE68B5ED79': {'type': 'EA::Reflection::Int16', 'data': '0032'},
        'Hash_DBB7EADAC94144C2': {'type': 'EA::Reflection::Int16', 'data': '000A'},
        'Hash_47016E1B7F41A83E': vec3(-1, 0, -1),
        'Hash_70A7C7086077B650': {'type': 'Attrib::Types::Vector4', 'data': struct.pack('>4f', 0, 0, 0, 1).hex()},
    }
    effects_field = {'type': 'Sk8::Particle::tSkaterParticleEffect', 'data': '',
                     'array': {'items': [surface_row(0, 'dustland', 'dustslide', 'pebble'),
                                         surface_row(3, 'invalid', 'invalid', 'invalid')]}}
    return {'collections': [
        {'class': 'Hash_492ACCE7FBC7CFDF', 'key': label('dustland'), 'parent': '', 'fields': emitter},
        {'class': 'Hash_492ACCE7FBC7CFDF', 'key': 'Hash_00000000000000AB', 'parent': '', 'fields': {}},
        {'class': 'Hash_EAF8CDDB5291D77F', 'key': 'default', 'parent': '', 'fields': {label('effects'): effects_field}},
        {'class': 'Hash_EAF8CDDB5291D77F', 'key': 'local', 'parent': 'default', 'fields': {}},
        {'class': 'Hash_854ED497C4CB2963', 'key': 'default', 'parent': '',
         'fields': {label('land'): ref('dmodustland'), 'slide': ref('dmodustslide'), 'Hash_39BAAD2377B23CC8': f32(0.25)}},
        {'class': 'Hash_854ED497C4CB2963', 'key': 'water', 'parent': 'default', 'fields': {label('land'): ref('water')}},
        {'class': 'Hash_913E8216B8C088DA', 'key': 'Hash_161FB009EADB15F2', 'parent': '',
         'fields': {label('particleeffect'): ref('steam')}},
        {'class': 'Hash_2ED78B7B06A00E35', 'key': 'default', 'parent': '', 'fields': {'Hash_138BA0C311B204F8': ref('fluff')}},
        {'class': 'Hash_00000000000000FF', 'key': 'other', 'parent': '', 'fields': {}},
    ]}


class TextureNameTests(unittest.TestCase):
    def test_names_follow_file_order_and_are_lowercased(self):
        raw = b'\x00steam.Texture\x00junk\x00Dust.Texture\x00water.Texture\x00'
        self.assertEqual(texture_names(raw), ['steam', 'dust', 'water'])

    def test_no_names(self):
        self.assertEqual(texture_names(b'RW4xb2 no names here'), [])


class EffectsExportTests(unittest.TestCase):
    def setUp(self):
        self.doc = effects(synthetic())

    def test_emitter_fields_get_readable_names_and_values(self):
        dust = next(e for e in self.doc['emitters'] if e['id'] == 'dustland')
        self.assertEqual(dust['type'], 3)
        self.assertEqual(dust['texture'], 'dust')
        self.assertEqual(dust['life'], 0.5)
        self.assertEqual(dust['life_variance'], 0.25)
        self.assertEqual(dust['gravity'], -0.5)
        self.assertEqual(dust['velocity'], [1.0, 2.0, 3.0])
        self.assertEqual(dust['fade_out_pct'], 50)
        self.assertEqual(dust['fade_in_pct'], 10)
        self.assertEqual(dust['box_base'], [-1.0, 0.0, -1.0])
        self.assertEqual(dust['color_extent'], [0.0, 0.0, 0.0, 1.0])
        self.assertEqual(dust['key'], f'{hash64("dustland"):016X}')

    def test_unknown_keys_keep_their_hash(self):
        self.assertIn('00000000000000AB', [e['id'] for e in self.doc['emitters']])

    def test_surface_rows_inherit_and_map_slots(self):
        local = self.doc['skater_surfaces']['local']
        self.assertEqual(local, self.doc['skater_surfaces']['default'])
        self.assertEqual(local[0], {'surface': 0, 'land': 'dustland', 'slide': 'dustslide', 'roll_rear': 'pebble'})
        self.assertEqual(local[1]['land'], 'invalid')

    def test_prop_rows_inherit_and_override(self):
        props = {p['id']: p for p in self.doc['props']}
        self.assertEqual(props['default']['land'], 'dmodustland')
        self.assertEqual(props['water']['land'], 'water')
        self.assertEqual(props['water']['slide'], 'dmodustslide')
        self.assertEqual(props['water']['39BAAD2377B23CC8'], 0.25)

    def test_locators_and_fluff(self):
        self.assertEqual(self.doc['world_locators'], [{'id': '161FB009EADB15F2', 'particleeffect': 'steam'}])
        self.assertEqual(self.doc['ambient'][0]['fluff'], 'fluff')

    def test_constants_are_data(self):
        constants = self.doc['constants']
        self.assertEqual(constants['max_effects_per_type'], 64)
        self.assertEqual(constants['waypoint_removal_factor'], 1.5)
        self.assertEqual(constants['wheel_speed_gate'], 1.0)


if __name__ == '__main__':
    unittest.main()
