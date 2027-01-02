import struct
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

from tools.asset_pipeline import living_world, living_world_models
from tools.asset_pipeline.vlt import hash64
from tools.older_games import skate1_people as people, skate1_people_models as models

IDENTITY = [[float(i == j) for j in range(4)] for i in range(4)]


def text(value):
    return struct.pack('>I', len(value)) + value.encode()


def recipe(name='Man_01', levels=((0, 10), (2, 12), (1, 11)), textures=(('diffuse', 5),), version=4):
    data = struct.pack('>I', version) + text(name) + struct.pack('>4I', 1, 15, 0, 1)
    data += text('Rostral') + struct.pack('>IQI', 1, 7, len(levels))
    for level, model in levels:
        data += struct.pack('>BQQIIQI', level, 100 + level, model, 1, 1, 0xA0, len(textures))
        data += b''.join(text(channel) + struct.pack('>Q', ident) for channel, ident in textures)
    return data + struct.pack('>I', len(data))


def parsed(names=('HIPS', 'SKELETON'), weights=(1.0, 0.0, 0.0, 0.0), indices=(0, 1, 1, 1)):
    return {'bones': [{'name': n, 'parent': i - 1, 'parent_name': names[i - 1] if i else None, 'bind_matrix': IDENTITY}
                      for i, n in enumerate(names)],
            'meshes': [{'positions': [(0, 0, 0), (1, 0, 0), (0, 1, 0)], 'normals': [(0, 0, 1)] * 3, 'uvs': [(0, 0)] * 3,
                        'indices': [0, 1, 2], 'used_bone_indices': [0, 1], 'skin_indices': [indices] * 3,
                        'skin_weights': [weights] * 3}]}


class Big:
    def __init__(self, files):
        self.files, self.entries = files, [SimpleNamespace(path=path) for path in files]

    def read(self, entry):
        return self.files[entry.path]


class Recipes(unittest.TestCase):
    def test_version_4_puts_the_level_before_the_id(self):
        part, = models.parse_recipe(recipe())['parts']
        self.assertEqual([(lod['byte'], lod['id'], lod['model']) for lod in part['lods']],
                         [(0, f'{100:016x}', f'{10:016x}'), (2, f'{102:016x}', f'{12:016x}'),
                          (1, f'{101:016x}', f'{11:016x}')])
        self.assertEqual(part['lods'][0]['textures'], {'diffuse': f'{5:016x}'})

    def test_a_recipe_of_another_shape_is_an_error(self):
        for data in (recipe(version=7), recipe()[:-4], recipe() + b'\0' * 4, recipe()[:30]):
            with self.assertRaises(models.ERRORS):
                models.parse_recipe(data)

    def test_levels_are_sorted_and_hair_keeps_its_only_one(self):
        body, = models.parts(models.parse_recipe(recipe()))
        self.assertEqual([lod['model'] for lod in body['lods']], [f'{10:016x}', f'{11:016x}'])
        hair, = models.parts(models.parse_recipe(recipe(levels=((0, 10),), textures=(('diffuse', 5), ('transparency', 5)))))
        self.assertEqual([lod['model'] for lod in hair['lods']], [f'{10:016x}'] * 2)
        self.assertEqual(hair['lods'][0]['textures'], {'diffuse': f'{5:016x}', 'alpha': f'{5:016x}' + models.HOLES})

    def test_a_broken_recipe_and_a_missing_model_are_listed(self):
        listed = models.manifest(Big({f'{models.RECIPES}Man_01.recipe': recipe(), f'{models.RECIPES}Bad.recipe': b'\0' * 8,
                                      f'{models.RECIPES}Man_01.xml': b'<mat id="0xA0" type="cloth">'}))
        self.assertEqual((list(listed['recipes']), list(listed['errors'])), (['Man_01'], ['Bad']))
        self.assertEqual(listed['recipes']['Man_01']['shaders'], {f'{0xA0:016x}': 'cloth'})
        self.assertEqual(len(listed['recipes']['Man_01']['missing']), 4)


class Models(unittest.TestCase):
    def test_bones_without_an_animation_go_unless_they_carry_skin(self):
        model = models.skinned(parsed(), {'hips'})
        self.assertEqual(([b['name'] for b in model['bones']], model['meshes'][0]['skin_bones'][0]), (['HIPS'], (0, 0, 0, 0)))
        with self.assertRaises(ValueError):
            models.skinned(parsed(weights=(0.5, 0.5, 0, 0)), {'hips'})

    def test_a_person_without_a_model_is_left_out_alone(self):
        from PIL import Image

        def decode(parser, source, target):
            Image.new('RGBA', (4, 4), (255, 0, 0, 255)).save(target)
        files = {f'{models.RECIPES}{name}.recipe': recipe(name) for name in ('Here', 'Gone')}
        files |= {f'{models.CONTENT}model/Here/Rostral/0x{i:016x}.rx2': b'' for i in (10, 11)}
        files[f'{models.CONTENT}texture/0x{5:016x}.rx2'] = b''
        big, said = Big(files), []
        with tempfile.TemporaryDirectory() as folder, \
                mock.patch.object(models.skate1_character, 'parse_model', lambda rx2, path: parsed()), \
                mock.patch.object(living_world_models, '_attrib_name', lambda path: None), \
                mock.patch('tools.extract_default_skater.import_rx2_parser', lambda path: None), \
                mock.patch('tools.extract_default_skater.decode_texture', decode):
            built = models.convert(big, models.manifest(big), Path(folder) / 'out', Path(folder) / 'work', {'hips'}, said.append)
            glb = living_world_models.read_glb(Path(folder) / 'out/Here.glb')
        self.assertEqual({name: state['status'] for name, state in built.items()}, {'Here': 'ready', 'Gone': 'unavailable'})
        self.assertEqual(len(said), 1)
        self.assertEqual([node['name'] for node in glb['nodes']], ['HIPS', 'LOD0', 'LOD1', 'Here'])


def ref(kind, name):
    return {'type': 'Attrib::RefSpec', 'data': (struct.pack('>QQ', hash64(kind), hash64(name)) + bytes(8)).hex()}


def struct_list(kind, *items):
    return {'type': kind, 'array': {'items': [item.hex() for item in items]}}


def number(value):
    return {'type': 'EA::Reflection::Float', 'data': struct.pack('>f', value).hex()}


def words(value):
    return {'type': 'EA::Reflection::Text', 'data': value}


def row(kind, name, parent='', **fields):
    return {'class': kind, 'key': name, 'parent': parent, 'fields': fields}


def entry(group, most):
    return {'type': 'Sk8::LivingWorld::tLWCensusEntry',
            'data': (bytes.fromhex(ref('livingworld_categorygroups', group)['data']) + struct.pack('>II', most, 0)).hex()}


TEXTS = b'\0' * 8 + b'\0Idle\0Flee\0Run\0TURN_R\0'
IDLE, FLEES, RUNS, TURN = (TEXTS.index(name) for name in (b'Idle', b'Flee', b'Run\0', b'TURN_R'))


def animation_set(name, last):
    speed = [struct.pack('>f6I', at, state, IDLE, 8, 8, 8, 8) for at, state in ((0, IDLE), (12, last))]
    return row('livingworld_entity_animation', name, **{
        people.living_world_anim.SPEED_ROWS_FIELD: struct_list('Sk8::LivingWorld::tLocomotionSpeedIntentMapping', *speed),
        people.key('FwdRunCyc'): words('RUN'), people.key('FwdFleeCyc'): words('FLEE'),
        people.key('WalkTurnR45Info'): {'type': 'Anim::tAnimTransitionInfo',
                                        'data': struct.pack('>I3f', TURN, 0, 0.5, 1).hex()}})


class Tables(unittest.TestCase):
    def setUp(self):
        recipe_field = next(k for k, v in living_world.FIELD_NAMES['livingworld_models'].items() if v == 'recipe')
        distances = {field: number(10.0 * i) for i, field in enumerate(people.DISTANCES.values(), 1)}
        self.doc = people.tables([
            row('livingworld_census', 'park_peds_census', **{people.PEOPLE_ENTRY: entry('park', 15),
                                                            people.VEHICLE_ENTRY: entry('cars', 3)}),
            row('livingworld_census', 'park_vehicles_census', **{people.PEOPLE_ENTRY: entry('park', 15),
                                                                people.VEHICLE_ENTRY: entry('cars', 3)}),
            row('livingworld_categorygroups', 'park'), row('livingworld_categorygroups', 'cars'),
            row('livingworld_entities', 'pedestrians', **distances),
            row('livingworld_entities', 'man', 'pedestrians',
                Hash_7DFFA6187E2DE132=ref('livingworld_models', 'man01')),
            row('livingworld_models', 'vehicles'), row('livingworld_models', 'man01', **{recipe_field: words('man_01')}),
            row('livingworld_models', 'man02', **{recipe_field: words('Man_02')}),
            row('livingworld_models', 'car', 'vehicles', **{recipe_field: words('car_lod')}),
            animation_set('default', FLEES), animation_set('guard', RUNS)], TEXTS, ['Man_01'])['classes']

    def test_each_census_record_has_the_entry_of_its_kind(self):
        census = self.doc['livingworld_census']
        self.assertEqual([(r['fields']['entry']['group']['key'], r['fields']['entry']['max_population'])
                          for r in (census['park_peds_census'], census['park_vehicles_census'])], [('park', 15), ('cars', 3)])

    def test_distances_become_a_range(self):
        ranges = self.doc['livingworld_census_ranges']
        self.assertEqual(list(ranges), ['pedestrians'])
        self.assertEqual(ranges['pedestrians']['fields']['circle_fast'], {
            'spawn_inner': 10.0, 'spawn_outer': 20.0, 'cull': 30.0, 'forward_offset': 0.0, 'speed_kmh': 0.0})

    def test_people_without_a_model_have_no_recipe(self):
        fields = {name: r['fields'] for name, r in self.doc['livingworld_models'].items()}
        self.assertEqual(fields['man01'], {'recipe': 'Man_01'})
        self.assertEqual(fields['man02'], {'missing_recipe': 'Man_02'})
        self.assertEqual(fields['car'], {'recipe': 'car_lod'})
        self.assertEqual(self.doc['livingworld_entities']['man']['fields']['model']['key'], 'man01')

    def test_animations_get_the_names_the_engine_uses(self):
        sets = {name: r['fields'] for name, r in self.doc['livingworld_entity_animation'].items()}
        self.assertEqual([sets[name][people.key('FwdChaseRunCyc')] for name in ('default', 'guard')], ['FLEE', 'RUN'])
        self.assertEqual(sets['default'][people.key('WalkTurnR45')]['anim_name'], 'TURN_R')
        self.assertEqual([(r['threshold'], r['state'], r['turn_from']) for r in sets['default']['speed_rows']],
                         [(0.0, 'Idle', ['Idle']), (12.0, 'ChaseRun', ['Idle'])])


class Census(unittest.TestCase):
    def test_painted_areas_become_a_grid(self):
        tile, said = (0, 0, 16, 8), []
        layers = {2: [(tile, [(0, 0, 8, 8, 0x98), (8, 0, 12, 4, 0x91), (12, 0, 16, 4, 0x77)])],
                  3: [(tile, [(0, 0, 16, 8, 0x15)])]}
        records = {'district_park01_peds_census', 'no_peds', 'district_financial01_vehicles_census'}
        grid = living_world.read_census_grid(living_world.write_census_grid(people.census(layers, records, said.append)))
        at = lambda layer, x, z: living_world.census_at(grid, layer, x, z)
        self.assertEqual([at('livingworld_npc_census', x, 1) for x in (1, 9, 13)], ['district_park01_peds_census', 'no_peds', None])
        self.assertEqual(at('livingworld_vehicle_census', 15, 7), 'district_financial01_vehicles_census')
        self.assertEqual(len(said), 1)


class Guards(unittest.TestCase):
    def test_the_guarded_places_become_a_grid(self):
        layers = {6: [((0, 0, 8, 4), [(0, 0, 4, 4, 0x27), (4, 0, 6, 4, 0x30), (6, 0, 8, 2, 0x94), (6, 2, 8, 4, 0x28)])]}
        grid = living_world.read_census_grid(people.guard_areas(layers))
        at = lambda x, z: living_world.census_at(grid, people.GUARD_LAYER, x, z)
        self.assertEqual([at(1, 1), at(5, 3), at(7, 1), at(7, 3)], ['NoSkateZone_Area', 'NoSkateZone_Buffer', 'HighAlert_Buffer', None])
        self.assertIsNone(people.guard_areas({2: []}))


    def test_only_guard_waypoints_are_routes(self):
        group = lambda name, *points: {'waypoints': [{'locator': name, 'position': list(p)} for p in points]}
        groups = [group('HP_SG01', (1, 2, 3), (4, 5, 6)), group('Leaves01', (0, 0, 0)), {'waypoints': []}]
        with mock.patch.object(living_world, 'arena_objects', return_value=[b'']), \
                mock.patch.object(living_world, 'parse_waypoints', return_value=groups):
            self.assertEqual(people.guard_routes([b'\x89RW4xb2', b'text'])['routes'], {'HP_SG01': [[1, 2, 3], [4, 5, 6]]})


class Convert(unittest.TestCase):
    def test_a_disc_without_the_people_does_not_stop_setup(self):
        said = []
        with tempfile.TemporaryDirectory() as folder:
            self.assertTrue(people.convert(Path(folder), Path(folder) / 'assets', Path(folder) / 'work', 'City', said.append))
        self.assertIn('left out', said[-1])


if __name__ == '__main__':
    unittest.main()
