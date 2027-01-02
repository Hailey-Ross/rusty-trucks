import json
import struct
import tempfile
import unittest
import xml.etree.ElementTree as ElementTree
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

from PIL import Image

from tools.older_games import skate1_pros as pros, skate1_shading
from tools.older_games.skate1_character import MESH_DESCRIPTOR


def model_file(references=(1, 0), offsets=(0x14, 0x20), section=0):
    """(data, sections) of two meshes whose materials go through the file's table of inner references."""
    data = bytearray(0x200)
    put = lambda offset, *values: struct.pack_into(f'>{len(values)}I', data, offset, *values)
    put(0x34, 0x40)
    put(0x40, 0x10004, 2, 12, 0x20, 0x40)
    put(0x60, 0x10005)
    put(0x80, pros.SUBREFERENCES, 2, 0, 0, 0, 0xC0, 2)
    put(0xC0, section, offsets[0], section, offsets[1])
    put(0x100, 2, 4, 0x14)
    put(0x140 + 0x24, 0x40)
    put(0x180, 1, 0x800000 | references[0], 2, 0x800000 | references[1])
    sections = [{'type_code': kind, 'file_offset': at} for kind, at in
                ((pros.MATERIALS, 0x100), (MESH_DESCRIPTOR, 0), (MESH_DESCRIPTOR, 0), (pros.MODEL, 0x140))]
    return bytes(data), sections


class Recipe(unittest.TestCase):
    def test_takes_the_near_model_of_every_part(self):
        root = ElementTree.fromstring(
            '<compositeasset><mat id="0x0A"><sp id="0x0B" chn="diffuse"/></mat><comp n="Hair">'
            '<mod n="cap"><lod idx="2" arenaid="0x03"/><lod idx="0" arenaid="0x01"/></mod>'
            '<mod n="lashes"><lod idx="0" arenaid="0x02"/></mod><mod n="none"/></comp></compositeasset>')
        self.assertEqual(pros.recipe(root), ([('Hair', 'cap', '01'), ('Hair', 'lashes', '02')], {'0a': {'diffuse': '0b'}}))


class Materials(unittest.TestCase):
    def test_each_mesh_finds_its_material(self):
        self.assertEqual(pros.material_places(*model_file()), {1: 1, 2: 0})
        self.assertEqual(pros.material_places(*model_file((0, 0))), {1: 0, 2: 0})

    def test_refuses_references_outside_the_material_list(self):
        for case in (dict(references=(2, 0)), dict(offsets=(0x14, 0x2C)), dict(offsets=(0x14, 0x21)), dict(section=3)):
            with self.subTest(case), self.assertRaises(ValueError):
                pros.material_places(*model_file(**case))

    def test_names_come_in_the_files_order(self):
        item = lambda kind, value: SimpleNamespace(kind=kind, value=value)
        model = SimpleNamespace(materials=[item('Name', 'a_b_0x0C'), item('AttribulatorMaterialName', 'model_x'),
                                           item('diffuse', 'd_0x01'), item('Name', 'c_0x0D'),
                                           item('AttribulatorMaterialName', 'model_y')])
        self.assertEqual(pros.material_names(model), [['0c', 'model_x'], ['0d', 'model_y']])

    def shading(self, technique):
        with mock.patch.multiple(skate1_shading, resolve=mock.Mock(return_value={}), numbers=lambda fields: {'exposure': 1.},
                                 technique=lambda fields, strings: technique):
            return pros.shading(None, b'', 'model_x')

    def test_a_shader_that_is_not_ported_is_marked(self):
        self.assertEqual(self.shading('characterspec')['skate1']['shader'], 'cloth')
        self.assertNotIn('stand_in', self.shading('characterspec'))
        eyes = self.shading('characterskineye')
        self.assertEqual((eyes['skate1'], eyes['stand_in']),
                         ({'shader': 'skin', 'technique': 'characterskineye', 'exposure': 1.}, True))
        self.assertNotIn('skate1', self.shading('hair'))


class Pictures(unittest.TestCase):
    def test_drops_vertices_of_the_other_mesh(self):
        mesh = {'vertex_count': 4, 'positions': [0, 1, 2, 3], 'uvs': list('abcd'), 'indices': [3, 1, 3],
                'used_bone_indices': [5, 6, 7, 8], 'bbox_min': (0., 0., 0.)}
        self.assertEqual(pros.compact(mesh), {**mesh, 'vertex_count': 2, 'positions': [1, 3], 'uvs': ['b', 'd'],
                                              'indices': [1, 0, 1]})

    def test_faint_hair_gets_a_lower_cutoff(self):
        for alpha, cutoff in ((255, .5), (102, .2)):
            image, found = pros.holes(Image.new('RGB', (4, 4), (9, 8, 7)), Image.new('RGBA', (2, 2), (0, 0, 0, alpha)))
            self.assertEqual((image.getpixel((0, 0)), round(found, 3)), ((9, 8, 7, alpha), cutoff))


class Export(unittest.TestCase):
    def test_one_bad_model_does_not_stop_the_rest(self):
        entry = {'materials': {'Retail_Leg': {'technique': 'hair'}}}

        class Fake:
            def __init__(self, *_):
                pass

            def convert(self, model, output):
                if model == 'bad':
                    raise ValueError('no such file')
                return entry

        with tempfile.TemporaryDirectory() as folder, mock.patch.object(pros, 'Pros', Fake):
            path, said = Path(folder) / pros.PROFILES, []
            path.parent.mkdir(parents=True)
            path.write_text(json.dumps({'ai_characters': {k: {'model': v} for k, v in
                                                          (('a', 'good'), ('b', 'bad'), ('c', None), ('d', 'good'))}}))
            self.assertEqual(pros.export('disc', folder, report=said.append), {'good': entry})
            written = json.loads((Path(folder) / pros.FOLDER / 'index.json').read_text())
        self.assertEqual(written, {'version': pros.VERSION, 'models': {'good': entry}})
        self.assertEqual(said, ['Rider bad is left out: no such file', 'Rider materials drawn plain: hair',
                                '1 of 2 rider models'])


if __name__ == '__main__':
    unittest.main()
