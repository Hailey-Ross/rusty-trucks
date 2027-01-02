import struct
import sys
import tempfile
import unittest
from pathlib import Path

import numpy as np

from tools.older_games import skate1_map, skate1_materials, skate1_streams, skate2_map

for path in (skate2_map.TOOLS / 'vendor/utt', skate2_map.MAP_TOOLS):
    sys.path.insert(0, str(path))


def packed(data):
    """RefPack with literals only."""
    return b'\x10\xfb' + len(data).to_bytes(3, 'big') + bytes([0xE0 + len(data) // 4 - 1]) + data + b'\xfc'


def collision(offsets):
    """A Skate 1 mesh at arena offset 0x200: one triangle on 16-bit offsets, no branches."""
    vertices = struct.pack('>3i9H', 100, 0, 0, *offsets).ljust(32, b'\0')
    units = bytes([0x81, 0, 1, 2, 7])
    cluster = (struct.pack('>4H3B5x', 1, len(units), 2, 2, 3, 0, 1) + vertices + units).ljust(64, b'\0')
    points = [[(base + offset) * .5 for base, offset in zip((100, 0, 0), offsets[i:i + 3])] for i in (0, 3, 6)]
    table = skate1_map.HEADER + skate1_map.TREE
    head = bytearray(table)
    struct.pack_into('>3f', head, 0, *map(min, zip(*points)))
    struct.pack_into('>3f', head, 16, *map(max, zip(*points)))
    struct.pack_into('>I', head, 0x28, 1)
    struct.pack_into('>6If', head, 0x30, 0x200 + 96, 0x200 + table, 1, 1, 1, 1, .5)
    struct.pack_into('>I', head, 0x4C, table + 16 + len(cluster))
    head[0x57:0x59] = b'\x01\x01'
    return bytes(head) + struct.pack('>I12x', table + 16) + cluster, points


def arena(parts):
    """An arena of (kind, data) sections, the first at 0x200."""
    out, records = bytearray(b'\x89RW4xb2'.ljust(0x200, b'\0')), b''
    for kind, data in parts:
        records += struct.pack('>6I', len(out), 0, len(data), 0, 0, kind)
        out += data.ljust(-(-len(data) // 16) * 16, b'\0')
    struct.pack_into('>I', out, 0x20, len(parts))
    struct.pack_into('>I', out, 0x30, len(out))
    return bytes(out) + records


class Streams(unittest.TestCase):
    def city(self, folder, second=b'near data 12'):
        """Asset 1 in a near cell, asset 2 in the far one, asset 3 in both."""
        data = {1: b'near data 12', 2: b'far data 123', 3: b'both of them'}
        copies = [(1, second if second != data[1] else data[1]), (1, data[1]), (3, data[3]), (2, data[2]), (3, data[3])]
        stream = bytearray(b'SFIL'.ljust(128, b'\0'))
        struct.pack_into('>I', stream, 16, 128)
        for asset, content in copies:
            blob = packed(content)
            stream += (struct.pack('>Q3I', asset, len(blob), 128, 256).ljust(128, b'\0') + blob).ljust(256, b'\0')
        stream += bytes(64)
        head = lambda magic, count: struct.pack('>4s2I4x2I', magic, 2, 0, count, 0)
        table = head(b'ATOC', 3) + b''.join(
            struct.pack('>Q4I8x2I', i, 0, 12, 0, 16, 0, 4).ljust(64, b'\0') for i in (3, 1, 2))
        spans = (head(b'CMAP', 2)).ljust(32, b'\0') + b''.join(
            struct.pack('>2Q2I', cell, 0, at, size).ljust(40, b'\0') for cell, at, size in ((10, 128, 768), (11, 896, 512)))
        cells = head(b'CSPA', 2) + b''.join(struct.pack('>QB', c, level).ljust(80, b'\0') for c, level in ((10, 0), (11, 1)))
        for ending, content in (('xsf', stream), ('xst', table), ('xsm', spans), ('xss', cells)):
            (Path(folder) / f'city.{ending}').write_bytes(content)

    def test_near_cells_load_once_and_far_only_assets_stay_out(self):
        with tempfile.TemporaryDirectory() as folder:
            self.city(folder)
            assets, far = skate1_streams.load(folder, 'city')
            self.assertEqual([(a.record.asset_id, a.data) for a in assets], [(3, b'both of them'), (1, b'near data 12')])
            self.assertEqual(far, 1)

    def test_copies_that_differ_are_refused(self):
        with tempfile.TemporaryDirectory() as folder:
            self.city(folder, second=b'other bytes!')
            with self.assertRaisesRegex(ValueError, 'copies that differ'):
                skate1_streams.load(folder, 'city')

    def test_a_version_3_table_is_refused(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / 'city.xst'
            path.write_bytes(struct.pack('>4s5I', b'ATOC', 3, 0, 0, 0, 0))
            with self.assertRaises(ValueError):
                skate1_streams.read_records(path)

    def test_the_preparers_reader_comes_back(self):
        prep = type('Prep', (), {})()
        load = prep.load_district_stream = lambda *_: ['disc']
        with skate1_streams.served(prep, {'Pres': [1]}):
            self.assertEqual([prep.load_district_stream('', kind, '') for kind in ('Pres', 'Sim')], [[1], []])
        self.assertIs(prep.load_district_stream, load)


class Collision(unittest.TestCase):
    def check(self, offsets):
        from retail_collision_mesh import decode_clustered_mesh
        data, points = collision(offsets)
        mesh = decode_clustered_mesh(skate1_map.clustered_mesh(data))
        (triangle,) = mesh.triangles
        self.assertEqual([list(p) for p in (triangle.a, triangle.b, triangle.c)], points)
        self.assertEqual((triangle.surface, mesh.bounds_max), (7, tuple(map(max, zip(*points)))))
        return mesh.compression_counts

    def test_offsets_are_unsigned(self):
        self.assertEqual(self.check([0, 0, 0, 40000, 0, 0, 0, 0, 65535]), ((2, 1),))

    def test_small_offsets_stay_as_they_are(self):
        self.assertEqual(self.check([0, 0, 0, 9, 0, 0, 0, 0, 9]), ((1, 1),))

    def test_triangles_without_area_go(self):
        from retail_collision_mesh import decode_clustered_mesh
        data, points = collision((0, 0, 0, 10, 0, 0, 0, 0, 10))
        at = skate1_map.HEADER + skate1_map.TREE + 16
        flat = bytearray(data)
        flat[at:at + 4] = struct.pack('>2H', 2, 10)
        flat[at + 16 + 32 + 5:at + 16 + 32 + 10] = bytes([0x81, 0, 1, 1, 7])
        struct.pack_into('>I', flat, 0x28, 2)
        struct.pack_into('>I', flat, 0x40, 2)
        mesh = decode_clustered_mesh(skate1_map.clustered_mesh(bytes(flat)))
        (triangle,) = mesh.triangles
        self.assertEqual([list(p) for p in (triangle.a, triangle.b, triangle.c)], points)

    def test_trigger_volumes_are_left_out_and_rails_stay(self):
        from build_retail_collision_archive import collision_sections
        mesh, _ = collision([0, 0, 0, 9, 0, 0, 0, 0, 9])
        volume = bytes(0x40) + struct.pack('>2I', 6, 0)
        owned = lambda owner: arena([(0x80006, mesh), (0x80001, volume), (0xEB000A, struct.pack('>4I', owner, 1, 12, 1)),
                                     (0xEB0004, b'rails')])
        solid, dropped = skate1_map.simulation(owned(0))
        self.assertEqual((len(collision_sections(solid)), dropped), (1, 0))
        rails, dropped = skate1_map.simulation(owned(1))
        self.assertEqual((collision_sections(rails), dropped, b'rails' in rails), ([], 1, True))
        self.assertEqual(skate1_map.simulation(arena([(1, b'x')])), (None, 0))


class Materials(unittest.TestCase):
    def test_a_material_record_gives_ids_and_the_light_channel(self):
        names = b'Name\0diffuse\0lightmap\0'
        body = struct.pack('>3I', 1, 0, 12) + struct.pack('>3I', 2, 0, 24)
        text = 24 + 48
        body += struct.pack('>2IQ2I', text + 5, 0, 0xAB00000001, 0, 0)
        body += struct.pack('>2IQ2I', text + 13, 0, 0xCD00000002, 0, 2)
        self.assertEqual(skate1_materials.material_records(arena([(skate1_materials.MATERIAL, body + names)])),
                         [{'diffuse': (0xAB00000001, 0), 'lightmap': (0xCD00000002, 2)}])

    def test_shader_variants_share_their_base(self):
        self.assertEqual(skate1_materials.base_shader('model_xgamesstencillightmap'), ('lightmap', True))
        self.assertEqual(skate1_materials.drawn_as('model_p03environmentmap'), 'environmentsimple.default')
        self.assertIsNone(skate1_materials.drawn_as('default_default'))
        for name in ('model_surprise', 'environment.default'):
            with self.assertRaises(ValueError):
                skate1_materials.drawn_as(name)

    def test_the_ramp_runs_through_its_knees(self):
        table = skate1_materials.ramp_table([8, 16], [(0, 0, 0), (.2, .4, .6), (.8, .8, .8), (1, 1, 1)])
        self.assertEqual((table[0].tolist(), table[255].tolist()), ([0, 0, 0], [255, 255, 255]))
        self.assertTrue((np.diff(table.astype(int), axis=0) >= 0).all())
        knee = table[round((8 + .5) / 32 * 255)].astype(int)
        self.assertTrue((abs(knee - [51, 102, 153]) <= 3).all())

    def test_each_channel_gets_its_own_page_and_unused_pages_go(self):
        ramp = np.stack([np.arange(256)] * 3, 1).astype(np.uint8)
        with tempfile.TemporaryDirectory() as folder:
            (Path(folder) / 'textures').mkdir()
            (Path(folder) / 'textures/page.rgba').write_bytes(bytes([10, 20, 30, 0]))
            mesh = lambda channel: {'texture_id': 'wall', 'retail_texture_ids': {'lightmap': 'page'},
                                    'retail_parameters': {'lightmap_channel': [channel]}}
            entry = {'width': 1, 'height': 1, 'rgba': 'textures/page.rgba'}
            manifest = {'models': [{'meshes': [mesh('0'), mesh('2'), mesh('2')]}],
                        'textures': {'page': entry, 'wall': entry, 'unused': entry}}
            self.assertEqual(skate1_materials.bake_lightmaps(manifest, folder, ramp), 2)
            self.assertEqual(set(manifest['textures']), {'wall', 'page_C0', 'page_C2'})
            for name, value in (('page_C0', 10), ('page_C2', 30)):
                page = (Path(folder) / manifest['textures'][name]['rgba']).read_bytes()
                self.assertEqual(page, bytes([value] * 3 + [255]))

    def test_far_copies_and_occluders_go_and_overlays_rise(self):
        mesh = lambda index, name, shader, original: {
            'index': index, 'name': name, 'shader_name': shader, 'retail_texture_ids': {},
            'retail_parameters': {'AttribulatorMaterialName': [original]}}
        with tempfile.TemporaryDirectory() as folder:
            corners = np.array([(0, 0, 0), (0, 0, 1), (1, 0, 0)], np.float32)
            np.savez(Path(folder) / 'm.npz', vertices_0=corners, faces_0=np.array([(0, 1, 2)], np.uint32))
            manifest = {'models': [{'npz': 'm.npz', 'meshes': [
                mesh(0, 'sign', 'environment.transparent', 'model_decalmap'),
                mesh(1, 'wall_LowLOD', 'environmentsimple.default', 'model_lightmap'),
                mesh(2, 'block', None, 'model_occlusion'),
                mesh(3, 'road', 'environment.decal', 'model_decalground')]}]}
            skate1_materials.finish(manifest, folder)
            self.assertEqual([(m['index'], m['shader_name']) for m in manifest['models'][0]['meshes']],
                             [(0, 'environment.transparent'), (3, 'environmentsimple.default')])
            with np.load(Path(folder) / 'm.npz') as archive:
                self.assertTrue(np.allclose(archive['vertices_0'][:, 1], skate1_materials.LIFT))

    def test_skate3s_rules_come_back(self):
        names = ('_texture_id', '_bind_material_groups_by_guid', '_material_metadata', 'decode_decal_uvs')
        prep = type('Prep', (), {})()
        for name in names:
            setattr(prep, name, name)
        with self.assertRaises(KeyError):
            with skate1_materials.installed(prep):
                self.assertTrue(all(callable(getattr(prep, name)) for name in names))
                raise KeyError
        self.assertEqual([getattr(prep, name) for name in names], list(names))


if __name__ == '__main__':
    unittest.main()
