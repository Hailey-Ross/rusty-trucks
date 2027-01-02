import copy
import json
import math
import struct
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

from tools.asset_pipeline.environment import Collections, key_hash
from tools.asset_pipeline.vlt import hash64
from tools.older_games import skate1_core as core, skate1_graphs, skate1_rows as rows
from tools.older_games.skate2_rows import MODES, MOVED, graph, value
from tools.owned_game.binary import FormatError

TEXT = {'name': 'Ride', 'BlendShot1': 'Near', 'BlendShot2': '', 'BlendShot3': 'Gone'}


def shot(**changes):
    entries = {**dict.fromkeys(core.NUMBERS, 0.5), **dict.fromkeys(core.ANGLES, 0.0),
               **dict.fromkeys(core.SWITCHES, 'false'), **dict.fromkeys(core.CHOICES, 1), **TEXT, **changes}
    return 'Shot{ ' + ', '.join(f'{k}="{v}"' if k in TEXT else f'{k}={v}' for k, v in entries.items()) + ' }\n'


def number(field):
    return struct.unpack('>f', bytes.fromhex(field['data']))[0]


def points(field):
    return rows.numbers(field)[4:]


def disc():
    """Made-up settings with every field fill() takes from the disc."""
    made = {}

    def put(cls, key, name, field):
        made.setdefault((cls, key), {})[name] = field

    for fields in rows.SAME.values():
        for cls, key, name in fields.values():
            put(cls, key, name, value(len(made) + 2.0))
    for cls, name in MOVED.values():
        put(cls, 'default', name, value(3.0))
    del made['physics_pumping', 'default']['UnintentionalPumpScalar']
    put('physics_airstates', 'default', 'Hash_6577844BE17714F5', value(77.0))
    put('physics_airstates', 'default', 'Hash_79996A9AF37CFD74', value(0.7))
    put('physics_airstates', 'default', 'MaxSpinSpeed', value(180.0))
    put('physics_airstates', 'default', 'BodySpinInputFilter', graph([i / 7 for i in range(8)], [0.5] * 8))
    put('physics_feet', 'default', 'WallRideAutoJumpHeight', value(0.4))
    return {'version': 1, 'collections': [
        {'class': cls, 'key': key, 'parent': '', 'source': '', 'sha256': '', 'fields': fields}
        for (cls, key), fields in made.items()]}


def filled(converted):
    with mock.patch.object(rows, 'landing_angle', lambda fields: value(0.25)):
        return rows.fill(converted)


class CameraTests(unittest.TestCase):
    def test_shots(self):
        made = core.camera_shots('-- Shot{ name="Old" }\n'
                                 + shot(Heading=math.pi, ArmLength=2.5, MirrorForStance='true')
                                 + shot(name='Near', BlendShot1=''))
        ride, near = (row['fields'] for row in made)
        self.assertEqual([row['key'] for row in made], ['ride', 'near'])
        self.assertEqual(number(ride['PositionDistance']), 2.5)
        self.assertAlmostEqual(number(ride['PositionHeading']), 180.0, 4)
        self.assertEqual(ride['OptionMirrorForStance']['data'], '01')
        self.assertEqual(ride['ShotType'], {'type': 'Iris::ShotTypeID', 'data': '00000001'})
        known = f"{hash64('camera_shots'):016X}{hash64('near'):016X}{'0' * 16}"
        self.assertEqual(ride['BlendShot1']['data'], known)
        # An empty and an undefined child are both no shot.
        self.assertEqual(ride['BlendShot2']['data'], ride['BlendShot3']['data'])
        self.assertEqual(ride['BlendShot2']['data'][16:], '0' * 32)
        self.assertEqual(set(ride), set(near))

    def test_alias_for_a_shot_the_graph_misnames(self):
        self.assertEqual([r['key'] for r in core.camera_shots(shot(name='LowAir'))], ['lowair', 'low_air'])

    def test_bad_scripts(self):
        for script in ('', shot() + shot(name='RIDE'), shot(ArmLength='wide'), 'Shot{ name="Ride" }'):
            with self.subTest(script=script[:40]), self.assertRaises(FormatError):
                core.camera_shots(script)

    def test_graph(self):
        xml = '''<state name="Root"><!-- <state name="No"> -->
            <state name="Gone"><enter><condition name="HeightRelativeToTakeoff" value="1"/></enter></state>
            <state name="Kept"><state name="Inner"><enter><condition name="HeightRelativeToTakeoff"/></enter></state>
            <enter><condition name="SkaterIsBeingChased"/></enter></state>'''
        made = core.camera_graph(lambda name: xml)
        self.assertIn(b'SkaterIsUnderThreat', made)
        self.assertIn(b'Kept', made)
        for name in (b'SkaterIsBeingChased', b'Gone', b'Inner', b'HeightRelativeToTakeoff'):
            self.assertNotIn(name, made)
        # A file that is complete compiles to the same graph.
        self.assertEqual(core.camera_graph(lambda name: xml + '</state>'), made)


class CoreTests(unittest.TestCase):
    def test_files(self):
        archives = {
            'miscload.big': {f'data/state/{name}.pat': b'pattern' for name in core.STICKS},
            'miscboot.big': {'data/config/input.cfg': b'input', 'data/config/other.cfg': b'other'},
            'miscgame.big': {'data/camera/1.shk': b'shake', 'data/other': b'other'},
            'anim.big': {'data/anim/animationDB.abin': b'animations'}}

        def extract(archive, destination, entries=None):
            for path, data in archives[Path(archive).name].items():
                if entries is None or entries(SimpleNamespace(path=path)):
                    target = Path(destination, path)
                    target.parent.mkdir(parents=True, exist_ok=True)
                    target.write_bytes(data)
            return None

        def read(name):
            return shot() if name == core.CAMERA_SHOTS else '<state name="Root"/>'

        scripts = Path(core.SCRIPTS)
        with tempfile.TemporaryDirectory() as folder, mock.patch.multiple(
                core, extract=extract,
                vlt=SimpleNamespace(convert=lambda schema, vault, names: {'version': 1, 'collections': []},
                                    hash64=hash64),
                physics_skeleton=SimpleNamespace(convert=lambda path: {'read': path.read_bytes().decode()}),
                skate1_graphs=SimpleNamespace(
                    ROOT=skate1_graphs.ROOT, convert=lambda *a: None, reader=lambda *a: read,
                    expand=skate1_graphs.expand, encode=skate1_graphs.encode)):
            stock = Path(folder, 'assets/private/stock')
            (stock / scripts).mkdir(parents=True)
            converted = core.core(Path(folder, 'disc'), folder, report=lambda text: None)
            self.assertEqual([r['key'] for r in converted['collections']], ['ride'])
            self.assertEqual(json.loads((stock / 'skater-collections.json').read_text()), converted)
            self.assertEqual(json.loads((stock / 'physics-skeletons.json').read_text()), {'read': 'animations'})
            self.assertFalse((stock / core.ANIMATIONS[0]).exists())
            self.assertEqual((stock / 'data/camera/1.shk').read_bytes(), b'shake')
            self.assertFalse((stock / 'data/config/other.cfg').exists())
            self.assertTrue((stock / scripts / 'Default_cameragraph.stategraph').is_file())
            self.assertEqual({p.stem for p in (stock / 'data/joystick').iterdir()}, {*core.STICKS, *core.NO_STICKS})


class RowTests(unittest.TestCase):
    def test_every_row_is_there_once(self):
        made = filled(disc())
        ids = [(key_hash(r['class']), key_hash(r['key'])) for r in made['collections']]
        self.assertEqual(len(ids), len(set(ids)))
        found = Collections(made)
        for (cls, key), fields in [*rows.NEUTRAL.items(), *rows.SAME.items()]:
            self.assertLessEqual({key_hash(name) for name in fields}, set(found.resolve(cls, key)[0]), (cls, key))
        for row in made['collections']:
            names = [key_hash(name) for name in row['fields']]
            self.assertEqual(len(names), len(set(names)), row['class'])

    def test_disc_values_stay(self):
        source = disc()
        source['collections'].append({'class': 'physics_landingondeck', 'key': 'default', 'parent': '', 'source': '',
                                      'sha256': '', 'fields': {'DeckMinUprightness': value(0.3)}})
        before = copy.deepcopy(source['collections'])
        for old, new in zip(before, filled(source)['collections']):
            self.assertEqual(old['fields'], {name: new['fields'][name] for name in old['fields']})

    def test_twice_changes_nothing(self):
        once = filled(disc())
        self.assertEqual(filled(copy.deepcopy(once)), once)

    def test_later_storage_forms(self):
        drive = {'type': rows.DRIVE, 'data': struct.pack('>6f', 1, 2, 3, 4, 5, 6).hex().upper()}
        made = {'version': 1, 'collections': [{'class': 'a', 'key': 'b', 'parent': '', 'fields': {
            'drive': drive, 'auto_pump_max_crouch': value(0.5)}}]}
        for _ in range(2):
            rows.reshape(Collections(made))
            fields = made['collections'][0]['fields']
            self.assertEqual(rows.numbers(fields['drive']), [2, 1, 1, 2, 1, 3, 4, 5, 6])
            self.assertEqual(points(fields['auto_pump_max_crouch'])[4:], [0.5] * 4)

    def test_values_from_the_disc(self):
        found = Collections(filled(disc()))
        for key in ('default', *MODES):
            mode = found.resolve('physics_mode', key)[0]
            self.assertAlmostEqual(number(mode[key_hash(rows.GRIND_POPS[0])]), 2.575, 5)
            self.assertAlmostEqual(number(mode[key_hash(rows.GRIND_POPS[5])]), 2.6883, 5)
            self.assertEqual(number(mode[key_hash('UnintentionalPumpScalar')]), 1.0)
        spin = points(found.resolve('physics_bodyspin', 'default')[0][key_hash('PropBodySpinVsTime')])
        self.assertAlmostEqual(spin[7], 0.5, 6)
        self.assertAlmostEqual(spin[8], math.pi / 2, 5)
        heading = found.resolve('physics_airstates', 'default')[0][key_hash('MaxHeadingAdjustVsUpY')]
        self.assertEqual(points(heading)[8:], [77.0] * 8)
        flip = found.resolve('physics_airstates', 'default')[0][key_hash('Hash_AA79C93673533C5B')]
        for height in points(flip)[8:]:
            self.assertAlmostEqual(height, 0.7, 5)
        self.assertEqual(number(found.resolve('physics_wipeout', 'default')[0][key_hash('TeleportMaxTimeAlone')]), 1.0)
        self.assertEqual(number(found.resolve('physics_manual', 'default')[0][key_hash('OneContactScale')]), 1.0)
        self.assertAlmostEqual(number(found.resolve('physics_grinds', 'default')[0][key_hash('Material13Friction')]), 1.3, 5)


if __name__ == '__main__':
    unittest.main()
