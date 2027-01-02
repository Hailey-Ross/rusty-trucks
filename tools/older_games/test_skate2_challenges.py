"""py -3.13 -m unittest tools.older_games.test_skate2_challenges"""
import json
import struct
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from tools.asset_pipeline import challenges as shared
from tools.asset_pipeline.vlt import hash64
from tools.older_games import skate2_challenges as s2

OBJECTIVE = 'Hash_59A34A6C5074F88A'
AREA, SCORE, SPOT, SPOT_2 = 0x11, 0x12, 0x13, 0x14
MATRIX = [[1.0, 0, 0, 0], [0, 1.0, 0, 0], [0, 0, 1.0, 0], [5.0, 6.0, 7.0, 1.0]]
PACKAGE = {i: dict(id='%016x' % i, instance_id='%016x' % i, name=n, shape={'kind': 'box'}) for i, n in
           ((AREA, 'area'), (SCORE, 'score'), (SPOT, 'spot'), (SPOT_2, 'spot_2'))}


class Bank:
    """Made-up ChallengeCore rows with their texts."""

    def __init__(self):
        self.binary, self.rows = bytearray(b'\0' * 4), []

    def text(self, value):
        at = len(self.binary)
        self.binary += value.encode() + b'\0'
        return at

    def volume(self, name, instance):
        return struct.pack('>IIQ', self.text(f'DIST_A|{name}|0x{instance:016x}'), 0, instance).hex()

    def row(self, cls, key, parent='', **fields):
        self.rows.append({'class': cls, 'key': key, 'parent': parent, 'fields': {
            name: value if isinstance(value, dict) else {'type': '', 'data': value} for name, value in fields.items()}})

    def spot(self, key, script, mode=None, points=450, **changes):
        fields = dict(OTSTriggerBoundary=self.volume('area', AREA), OTSScoringBoundary=self.volume('score', SCORE),
                      PointRequirement=f'{points:08X}', KilledItScore='000003E8', Title=f'ID_{key}', Objectives={
                          'array': {'items': [struct.pack('>QQQ', int(OBJECTIVE[5:], 16), hash64(f'{key}_0'), 0).hex()]}})
        self.row(shared.CHALLENGES_CLASS, key, s2.FAMILY, **{k: v for k, v in {**fields, **changes}.items() if v})
        self.row(shared.CHALLENGE, key, s2.FAMILY, Location=struct.pack('>I', self.text(f'{key}_at')).hex())
        self.row(OBJECTIVE, f'{key}_0', s2.FAMILY, **{
            shared.DEFINITION: struct.pack('>5I', self.text(script), 0, 0, 0, 0).hex(),
            **({} if mode is None else {shared.ACTIVATION_MODE: f'{mode:08X}'})})

    def vault(self):
        return s2.Vault(self.rows, bytes(self.binary))


def bank():
    data = Bank()
    data.row(shared.CHALLENGES_CLASS, s2.FAMILY, GlobalActivateRadius='41200000', DiscoveryActivateRadius='42C80000',
             OutOfBoundsTime='0000000A')
    data.row(shared.CHALLENGE, s2.FAMILY, ChallengeType='00000009', **{shared.MANUALS_CONNECT: '00000000'})
    data.row(OBJECTIVE, s2.FAMILY, **{shared.ACTIVATION_MODE: '00000004', shared.TRIGGERS: '0001' + '00' * 18})
    data.spot('ledge', f'do return ObjectiveTrigger.EnteredVolume( {SPOT} ) == true end')
    return data


def converted(data, packages=None, places=('ledge_at',)):
    packages = {'ledge': PACKAGE} if packages is None else packages
    return s2.challenges(data.vault(), dict.fromkeys(places, MATRIX), packages.get, 'City', {'ID_ledge': 'Ledge'})


class ChallengeTests(unittest.TestCase):
    def test_a_row_takes_its_own_values_then_its_familys(self):
        (row,), failed = converted(bank())
        self.assertEqual(failed, {})
        self.assertEqual({k: row[k] for k in ('id', 'map', 'title', 'owned_points', 'killed_points', 'sign_up_radius',
                                              'discovery_radius', 'challenge_type', 'out_of_bounds_time', 'manuals_connect')},
                         dict(id='ledge', map='City', title='Ledge', owned_points=450, killed_points=1000, sign_up_radius=10.0,
                              discovery_radius=100.0, challenge_type=9, out_of_bounds_time=10, manuals_connect=False))
        self.assertEqual([(row[k]['name'], row[k]['id']) for k in ('boundary', 'scoring', 'spot')],
                         [('area', '%016x' % AREA), ('score', '%016x' % SCORE), ('spot', '%016x' % SPOT)])
        self.assertEqual(row['location'], dict(locator='ledge_at', matrix=MATRIX))
        self.assertEqual(row['start'], row['location'])
        self.assertNotIn('other_spots', row)

    def test_a_spot_is_named_for_the_engine_and_active_during_a_line(self):
        (row,), _ = converted(bank())
        objective, = row['objectives']['owned']
        call, = s2.entered_volumes(objective['condition'])
        self.assertEqual(call['args'], [{'lit': str(SPOT)}, {'lit': 'DIST_A|spot'}])
        self.assertEqual((objective['activation'], objective['triggers'][:3]), (5, [False, True, False]))

    def test_every_spot_of_a_condition_is_kept_once(self):
        data = bank()
        call = 'ObjectiveTrigger.EnteredVolume({}, "DIST_A|old_name")'
        data.spot('two', f'do return {call.format(SPOT)} or {call.format(SPOT_2)} or {call.format(SPOT)} end')
        (row,), _ = converted(data, {'two': PACKAGE}, ('two_at',))
        self.assertEqual((row['spot']['name'], [v['name'] for v in row['other_spots']]), ('spot', ['spot_2']))

    def test_a_row_that_does_not_decode_is_left_out_with_the_reason(self):
        script = f'do return ObjectiveTrigger.EnteredVolume({SPOT}) end'
        for name, changes, packages, places, why in (
                ('no place', {}, None, (), 'locator'), ('no package', {}, {}, None, 'mission package bad is not'),
                ('no spot', {}, {'bad': {AREA: PACKAGE[AREA], SCORE: PACKAGE[SCORE]}}, None, 'spot volume'),
                ('no boundary', {'OTSTriggerBoundary': None}, None, None, 'no challenge boundary'),
                ('mode', {'mode': 2}, None, None, 'activation mode 2')):
            with self.subTest(name):
                data = bank()
                data.spot('bad', script, **changes)
                packages = {'bad': PACKAGE} if packages is None else packages
                found, failed = converted(data, {'ledge': PACKAGE, **packages},
                                          ('ledge_at', 'bad_at') if places is None else ('ledge_at',))
                self.assertEqual([row['id'] for row in found], ['ledge'])
                self.assertIn(why, failed['bad'])

    def test_a_named_mission_package_replaces_the_challenges_own(self):
        data = bank()
        name = struct.pack('>I', data.text('Other_Package')).hex()
        data.spot('renamed', f'do return ObjectiveTrigger.EnteredVolume({SPOT}) end',
                  RequiredChallengeHull={'array': {'items': [name]}})
        found, _ = converted(data, {'other_package': PACKAGE}, ('renamed_at',))
        self.assertEqual([row['id'] for row in found], ['renamed'])

    def test_online_spot_battles_are_not_listed(self):
        data = bank()
        data.row(shared.CHALLENGE, 'spot_battle', ChallengeType='00000009')
        data.row(shared.CHALLENGE, 'ledge_online', 'spot_battle')
        self.assertEqual(data.vault().own_the_spots(), ['ledge'])

    def test_the_file_is_what_the_engine_reads(self):
        with tempfile.TemporaryDirectory() as folder:
            assets, work = Path(folder) / 'assets', Path(folder) / 'work'
            with mock.patch.multiple(s2, read_challenges=lambda *_: bank().vault(), packages=lambda *_: {'ledge': PACKAGE}.get), \
                    mock.patch.object(s2.skate2_places, 'locators', lambda _: {'ledge_at': MATRIX}):
                s2.convert('disc', assets, work, 'City', lambda _: None)
            written = json.loads((assets / 'private/challenges.json').read_text(encoding='utf-8'))
            self.assertEqual((written['format'], written['version'], [row['id'] for row in written['challenges']]),
                             ('skate3rust.challenges', 1, ['ledge']))
            self.assertIsNone(written['challenges'][0]['title'])
            self.assertEqual(list(work.iterdir()), [])


if __name__ == '__main__':
    unittest.main()
