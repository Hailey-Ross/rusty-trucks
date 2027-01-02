import json
import struct
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

import numpy as np

from tools.asset_pipeline import living_world_vehicles as vehicles
from tools.older_games import skate1_vehicles as cars

BODY, LAMPS, FAR = '000000000000000a', '000000000000000b', '000000000000000c'
KINDS = {BODY: cars.BODY, LAMPS: cars.LIGHTS, FAR: cars.FAR}
XML = (b'<mat id="0xA" type="vehicleMaterialClass"/><mat id="0xB" type="vehicleLightMaterialClass"/>'
       b'<mat id="0xC" type="vehicleLOD01MaterialClass"/>')


def text(value):
    return struct.pack('>I', len(value)) + value.encode()


def instance(material, **textures):
    return (struct.pack('>IQI', 1, int(material, 16), len(textures))
            + b''.join(text(channel) + struct.pack('>Q', name) for channel, name in textures.items()))


def recipe(name='car'):
    near = instance(BODY, diffuse=1, transparency=1, environment=5, normal=2, specular=3, detail=3)
    lamps = instance(LAMPS, diffuse=1, diffuse2=1, lookup=4, environment=6, normal=2, specular=3)
    far = instance(FAR, diffuse=1, environment=5)
    data = struct.pack('>I', 4) + text(name) + struct.pack('>4I', 2, 15, 0, 1) + text('Accessory')
    data += struct.pack('>IQI', 1, 9, 3)
    for level, parts in ((0, (near, lamps)), (2, (far,)), (1, (far,))):
        data += struct.pack('>BQQI', level, level, 0x10 + level, len(parts)) + b''.join(parts)
    return data + struct.pack('>I', len(data))


class Disc:
    def __init__(self, files):
        self.files = files
        self.entries = [SimpleNamespace(path=path) for path in files]

    def read(self, entry):
        return self.files[entry.path]


class Recipes(unittest.TestCase):
    def listed(self, **files):
        found = {f'{cars.RECIPES}{name}'.replace('__', '.'): data for name, data in files.items()}
        return cars.manifest(Disc(found))

    def test_levels_come_near_to_far_with_the_engines_kinds(self):
        listed = self.listed(car__recipe=recipe(), car__xml=XML)
        part, = listed['recipes']['car']['parts']
        self.assertEqual([lod['byte'] for lod in part['lods']], [0, 1, 2])
        self.assertEqual(part['lods'][0]['arena'], 'data/content/vehicle/model/car/Accessory/0x0000000000000010.rx2')
        self.assertEqual(listed['recipes']['car']['material_types'], KINDS)

    def test_each_material_gets_the_mask_its_shader_uses(self):
        body, lamps = self.listed(car__recipe=recipe(), car__xml=XML)['recipes']['car']['parts'][0]['lods'][0]['instances']
        one, three = f'{1:016x}', f'{3:016x}'
        self.assertEqual(body['textures'], {'diffuse': f'{one}+{three}', 'normal': f'{2:016x}', 'environment': f'{5:016x}'})
        self.assertEqual(lamps['textures'], {'diffuse': f'{one}+{cars.LIGHTS}', 'normal': f'{2:016x}'})

    def test_an_odd_recipe_is_left_out_alone(self):
        listed = self.listed(car__recipe=recipe(), car__xml=XML, odd__recipe=recipe('odd')[:-9], odd__xml=XML,
                             other__recipe=recipe('other'), other__xml=XML.replace(b'vehicleMaterialClass', b'new'))
        self.assertEqual(list(listed['recipes']), ['car'])
        self.assertEqual([error.split(':')[0] for error in listed['errors']], ['odd', 'other'])

    def test_a_level_without_a_material_is_left_out(self):
        lods = [{'byte': 0, 'material': None, 'textures': {}}, {'byte': 2, 'material': FAR, 'textures': {'diffuse': 'a'}},
                {'byte': 1, 'material': FAR, 'textures': {'diffuse': 'b'}}]
        found = cars.levels({'name': 'semi', 'parts': [{'slot': 'Accessory', 'lods': lods}]}, KINDS)['parts'][0]['lods']
        self.assertEqual([lod['instances'][0]['textures']['diffuse'] for lod in found], [f'b+{cars.FAR}', f'a+{cars.FAR}'])
        with self.assertRaisesRegex(ValueError, 'no level'):
            cars.levels({'name': 'semi', 'parts': [{'slot': 'Accessory', 'lods': lods[:1]}]}, KINDS)


class Pictures(unittest.TestCase):
    def setUp(self):
        self.disc = {'paint': np.full((2, 2, 4), (200, 0, 10, 255), np.uint8), 'shine': np.full((2, 2, 4), (9, 70, 0, 255), np.uint8),
                     'small': np.full((1, 1, 4), 40, np.uint8)}

    def pixel(self, name):
        return cars.picture(name, self.disc.__getitem__)[0, 0].tolist()

    def test_the_masks(self):
        self.assertEqual(self.pixel('paint+shine'), [200, 0, 10, 70])
        self.assertEqual(self.pixel(f'paint+{cars.FAR}'), [200, 0, 10, 0])
        self.assertEqual(self.pixel('shine'), [9, 70, 0, 255])
        self.assertEqual(self.disc['paint'][0, 0].tolist(), [200, 0, 10, 255])

    def test_a_red_lamp_never_takes_the_paint(self):
        green = self.pixel(f'paint+{cars.LIGHTS}')[1] / 255
        self.assertGreater(green, .035)

    def test_a_smaller_mask_is_stretched(self):
        self.assertEqual(self.pixel('paint+small'), [200, 0, 10, 40])


def arena():
    """(data, sections, descriptor offset): two vertices of 12 bytes, half floats then a bone."""
    layout = struct.pack('>8xH6x', 1) + struct.pack('>2HI4BI', 0, 4, vehicles.FLOAT16_4, 0, 0, 0, 0, 0) + bytes([12])
    points = b''.join(bytes(4) + struct.pack('>4e', *point, 1) for point in ((1, -2, .5), (0, 3, 4)))
    buffer = struct.pack('>32xI', len(points))
    data, sections = b'', []
    for code, body in ((cars.RX2.TYPE_RAW_BUFFER, points), (cars.RX2.TYPE_VB_DESC, buffer),
                       (cars.RX2.TYPE_VTX_DESC, layout)):
        sections.append({'type_code': code, 'file_offset': len(data), 'size': len(body)})
        data += body
    return data + struct.pack('>32xI8xI', 2, 1), sections, len(data)


class Models(unittest.TestCase):
    def test_positions_are_half_floats(self):
        self.assertEqual(cars.half_positions(*arena()).tolist(), [[1, -2, .5], [0, 3, 4]])

    def test_a_vertex_follows_its_first_bone(self):
        mesh = {'used_bone_indices': [3, 5], 'skin_indices': [(1, 0, 0, 0), (0, 1, 0, 0)]}
        parsed = {'sections': [{'type_code': 0xEB0000, 'file_offset': 0}, {'type_code': 1, 'file_offset': 0}], 'bones': [0] * 6}
        with tempfile.TemporaryDirectory() as folder, mock.patch.object(cars.RX2, 'parse_rx2', return_value=parsed), \
                mock.patch.object(cars.skate1_character, 'mesh', return_value=mesh), \
                mock.patch.object(cars, 'half_positions', return_value=np.zeros((2, 3))):
            path = Path(folder) / 'car.rx2'
            path.write_bytes(b'')
            found, = cars.parse_model(path)['meshes']
        self.assertEqual(found['skin_bones'], [(5, 0, 0, 0), (3, 0, 0, 0)])
        self.assertEqual(found['skin_weights'], [(1., 0., 0., 0.)] * 2)

    def test_the_first_scene_has_the_near_car_alone(self):
        glb = cars.CarGlb()
        glb.doc.update(nodes=[{'name': 'Chassis'}, {'name': 'LOD0', 'mesh': 0}, {'name': 'LOD1', 'mesh': 1},
                              {'name': 'car', 'children': [0, 1, 2]}], scenes=[{'nodes': [3]}], scene=0,
                       materials=[{'extras': {'kind': cars.LIGHTS, 'attrib_material': None}}])
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / 'car.glb'
            glb.save(path)
            data = path.read_bytes()
        doc = json.loads(data[20:20 + struct.unpack_from('<I', data, 12)[0]])
        self.assertEqual([scene['nodes'] for scene in doc['scenes']], [[3, 1], [3, 1, 2]])
        self.assertEqual(doc['nodes'][3]['children'], [0])
        self.assertEqual(doc['materials'][0]['extras']['attrib_material'], 'model_vehiclelightmaterial')


def light(color, strength=1.):
    return {'sun_color': [color] * 3 + [1], 'sun_intensity': strength, 'sun_spec_color': [1, 1, 1, 1], 'sun_spec_intensity': 1}


class Shading(unittest.TestCase):
    values = {'light_channels': [1, 2, 1, 1], 'diffuse_tint': [.5, .5, .5, 1], 'brightness_modulator': [0, 1, 1, 2],
              'spec_tint': [.25, .25, .25, 1], 'spec_tint2': [.25, .25, .25, 1], 'spec_power': [100, 1, 1, 1],
              'fresnel_exponent': [.75, 0, 0, 0]}
    preset = {'key_light': light(.3, 2), 'sec_light': light(.4), 'fill_light': light(.2), 'rim_light': light(.2)}

    def shown(self, rows, sun):
        """The display color of a white surface, as vehicle_material.wgsl adds it."""
        rows = np.array(rows)
        return np.sqrt((rows[9, :3] * rows[5, 3] + rows[1, :3] * sun) * rows[0, 1])

    def test_sun_and_shade_come_out_as_the_first_skate_adds_them(self):
        rows = cars.rows(self.values, self.preset, False, [.3] * 3)
        np.testing.assert_allclose(self.shown(rows, 0), [.3 + .8 / 4] * 3, atol=1e-4)
        np.testing.assert_allclose(self.shown(rows, 1), [.3 + .8 / 4 + .6] * 3, atol=1e-4)
        self.assertEqual((rows[0][1], rows[1][3], rows[2][3]), (4., 1.5, 50.))
        self.assertAlmostEqual(rows[2][0] * rows[0][1], .5 ** 2)

    def test_lamps_take_two_lights_and_do_not_shine(self):
        rows = cars.rows(self.values, self.preset, True, [.3] * 3)
        np.testing.assert_allclose(self.shown(rows, 1), [.3 + .4 / 4 + .6] * 3, atol=1e-4)
        self.assertEqual(rows[2][:3], [0, 0, 0])


class Documents(unittest.TestCase):
    def test_colors_are_squared_and_the_discs_stay(self):
        doc = {'models': {'sedan': {'chassis_colours': [[0., 0., 1., 1.]], 'secondary_colours': [[.5, .1, 0., .5]]}}}
        with mock.patch.object(vehicles, 'vehicle_doc', return_value=doc), mock.patch.object(cars, 'materials', return_value={}):
            model = cars.document({}, {}, [], [])['models']['sedan']
        self.assertEqual(model['secondary_colours'], [[.25, .01, 0., .5]])
        self.assertEqual(model['disc_colours'], {'chassis': [[0., 0., 1., 1.]], 'secondary': [[.5, .1, 0., .5]]})

    def test_without_the_archive_the_streets_stay_empty(self):
        said = []
        with tempfile.TemporaryDirectory() as folder:
            self.assertIsNone(cars.convert(folder, folder, folder, {}, [], [], said.append))
        self.assertIn('left out', said[-1])


if __name__ == '__main__':
    unittest.main()
