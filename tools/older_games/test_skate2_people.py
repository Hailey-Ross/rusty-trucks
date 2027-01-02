import json
import struct
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

from tools.asset_pipeline import living_world, living_world_anim
from tools.asset_pipeline.vlt import hash64
from tools.older_games import skate2_people as people
from tools.older_games.skate2_people_names import NAMES


def words(value):
    return {'type': 'EA::Reflection::Text', 'data': value}


def number(value):
    return {'type': 'EA::Reflection::Int32', 'data': struct.pack('>i', value).hex()}


def ref(kind, name):
    return {'type': 'Attrib::RefSpec', 'data': (struct.pack('>QQ', hash64(kind), hash64(name)) + bytes(8)).hex()}


def row(kind, name, parent='', **fields):
    return {'class': kind, 'key': name, 'parent': parent, 'fields': fields}


def field(kind, readable):
    return next(k for k, v in living_world.FIELD_NAMES[kind].items() if v == readable)


TEXTS = b'\0' * 8 + b'\0Idle\0WALK_N\0'
IDLE, WALK = TEXTS.index(b'Idle'), TEXTS.index(b'WALK_N')


class Names(unittest.TestCase):
    def test_no_name_is_listed_twice_or_is_a_known_field(self):
        self.assertEqual(len(NAMES), len(set(NAMES)))
        fields = {hashed for names in living_world.FIELD_NAMES.values() for hashed in names}
        self.assertEqual([name for name in NAMES if name in fields or f'Hash_{hash64(name):016X}' in fields], [])

    def test_every_painted_area_but_two_has_a_record_name(self):
        self.assertEqual(sorted(set(people.REGIONS.values()) - set(NAMES)),
                         ['district_park01_vehicles_census', 'district_svmountain02_peds_census'])


class Tables(unittest.TestCase):
    def setUp(self):
        recipe, category = (field('livingworld_models', name) for name in ('recipe', 'category'))
        speed = struct.pack('>f7I', 2.0, IDLE, 8, IDLE, 8, 8, 8, 8)
        self.classes = people.tables([
            row('livingworld_entities', 'man', Model=ref('livingworld_models', 'man01')),
            row('livingworld_models', 'man01', **{recipe: words('man_1')}),
            row('livingworld_models', 'man02', **{recipe: words('man_2'), category: number(0)}),
            row('livingworld_models', 'car', **{recipe: words('car'), category: number(3)}),
            row('livingworld_entity_animation', 'default', Hash_4AA12E0083F10739={
                'type': 'Anim::tAnimAttributes', 'data': (struct.pack('>I', WALK) + bytes(52)).hex()}, **{
                    living_world_anim.SPEED_ROWS_FIELD: {'type': 'Sk8::LivingWorld::tLocomotionSpeedIntentMapping',
                                                         'array': {'items': [speed.hex()]}}})], TEXTS, {'man_1'})['classes']

    def test_a_person_without_a_model_has_no_recipe(self):
        fields = {name: r['fields'] for name, r in self.classes['livingworld_models'].items()}
        self.assertEqual(fields['man01'], {'recipe': 'man_1'})
        self.assertEqual(fields['man02'], {'missing_recipe': 'man_2', 'category': 0})
        self.assertEqual(fields['car'], {'recipe': 'car', 'category': 3})
        self.assertEqual(self.classes['livingworld_entities']['man']['fields']['model']['key'], 'man01')

    def test_animations_are_named_from_the_vaults_texts(self):
        fields = self.classes['livingworld_entity_animation']['default']['fields']
        self.assertEqual(fields['Hash_4AA12E0083F10739']['anim_name'], 'WALK_N')
        self.assertEqual(fields['speed_rows'], [{'threshold': 2.0, 'state': 'Idle', 'tier': None, 'turn_from': ['Idle']}])


class Census(unittest.TestCase):
    def setUp(self):
        tile, self.said = (0, 0, 16, 8), []
        layers = {2: [(tile, [(0, 0, 8, 8, 5), (8, 0, 12, 4, 6), (12, 0, 16, 4, 7), (8, 4, 12, 8, 9)])], 3: [(tile, [(0, 0, 16, 8, 8)])]}
        regions = {5: 'park_peds', 6: 'gone_peds', 8: 'park_cars', 9: 'park_peds'}
        self.grid = people.census(layers, {'park_peds', 'park_cars'}, regions, self.said.append)

    def test_painted_areas_become_a_grid(self):
        grid = living_world.read_census_grid(living_world.write_census_grid(self.grid))
        at = [living_world.census_at(grid, 'livingworld_npc_census', x, z) for x, z in ((1, 1), (9, 1), (13, 1), (9, 5))]
        self.assertEqual(at, ['park_peds', None, None, 'park_peds'])
        self.assertEqual(living_world.census_at(grid, 'livingworld_vehicle_census', 15, 7), 'park_cars')
        self.assertEqual(['gone_peds' in self.said[0], '0x7' in self.said[1], len(self.said)], [True, True, 2])

    def test_the_index_lists_people_and_vehicles_apart(self):
        with tempfile.TemporaryDirectory() as folder:
            people.write_census(self.grid, Path(folder), 'City')
            city = json.loads((Path(folder) / 'census.json').read_text(encoding='utf-8'))['districts']['City']
            self.assertTrue((Path(folder) / city['file']).is_file())
        self.assertEqual((city['npc_records'], city['vehicle_records']), (['park_peds'], ['park_cars']))


def waypoint_arena(type_name, ident=7):
    text = 0x20 + 0x60 + 0x30
    group = struct.pack('>12f4Q4I', *[0.0] * 12, ident, 1, 2, hash64(type_name), 1, 0x80, text, text)
    point = struct.pack('>8f4I', 1, 2, 3, 1, 0, 0, 1, 0, 0, 0x20, text, text)
    blob = struct.pack('>6I8x', 1, 1, 3, 0x20, 0x80, text) + group + point + b'spot\0'
    header = bytearray(0x34)
    struct.pack_into('>I', header, 0x20, 1)
    struct.pack_into('>I', header, 0x30, 0x34)
    return bytes(header) + struct.pack('>6I', 0x34 + 24, 0, len(blob), 0, 0, living_world.WAYPOINTDATA) + blob


class Waypoints(unittest.TestCase):
    def test_types_are_named_and_an_odd_asset_goes_alone(self):
        said = []
        bench, leaves, odd = waypoint_arena('waypoint_sit'), waypoint_arena('waypoint_particle_leaves', 8), waypoint_arena('x')[:-60]
        found = people.waypoints([(1, bench), (2, bench), (3, leaves), (4, odd)], said.append)
        self.assertEqual([(g['type'], g['waypoints'][0]['position']) for g in found],
                         [('waypoint_sit', [1.0, 2.0, 3.0]), ('waypoint_particle_leaves', [1.0, 2.0, 3.0])])
        self.assertEqual(len(said), 1)


class Convert(unittest.TestCase):
    def test_only_missing_stock_files_are_extracted(self):
        taken = []
        entries = [SimpleNamespace(path=path) for path in (
            'data/anim/PedestrianSkeletonPres.abin', 'data/anim/OnBoard.abin',
            'data/state/livingworldentities/pedestrian/Pedestrian.stategraph')]
        big = SimpleNamespace(entries=entries, extract_entries=lambda items, _: taken.extend(e.path for e in items))
        with tempfile.TemporaryDirectory() as folder, mock.patch.object(people, 'open_big', lambda path: big):
            (Path(folder) / 'data/anim').mkdir(parents=True)
            (Path(folder) / entries[0].path).write_bytes(b'')
            people.stock_files(Path(folder), Path(folder))
        self.assertEqual(taken, [entries[2].path])

    def test_a_disc_without_the_people_does_not_stop_setup(self):
        said = []
        with tempfile.TemporaryDirectory() as folder:
            self.assertTrue(people.convert(Path(folder), Path(folder) / 'assets', Path(folder) / 'work', 'City', said.append))
            self.assertFalse((Path(folder) / 'work/people').exists())
        self.assertIn('left out', said[-1])

    def test_a_broken_world_stream_keeps_the_tables(self):
        said, listed = [], {'recipes': {}}
        with tempfile.TemporaryDirectory() as folder, mock.patch.multiple(
                people, stock_files=mock.DEFAULT, vault=lambda *_: ([], TEXTS), models=lambda *_: listed,
                simulation=mock.Mock(side_effect=ValueError('odd stream'))):
            problems = people.convert(Path(folder), Path(folder) / 'assets', Path(folder) / 'work', 'City', said.append)
            self.assertTrue((Path(folder) / 'assets/private/living_world/tables.json').is_file())
        self.assertIn('No area of the city has people: odd stream', said)
        self.assertTrue(problems)


if __name__ == '__main__':
    unittest.main()
