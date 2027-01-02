"""py -3.13 -m unittest tools.older_games.test_skate1_challenges"""
import json
import struct
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

from tools.asset_pipeline import challenges as shared
from tools.older_games import skate1_challenges as s1
from tools.older_games.skate2_challenges import entered_volumes

AREA, SCORE, SPOT, SPOT_2 = 0x11, 0x12, 0x13, 0x14
MATRIX = [[1.0, 0, 0, 0], [0, 1.0, 0, 0], [0, 0, 1.0, 0], [5.0, 6.0, 7.0, 1.0]]
CITY = {i: dict(id='%016x' % i, instance_id='%016x' % i, name=n, shape={'kind': 'box'}) for i, n in
        ((AREA, 'area'), (SCORE, 'score'), (SPOT, 'spot'), (SPOT_2, 'spot_2'))}


class Bank:
    """Made-up `challenges` rows with their texts."""

    def __init__(self):
        self.binary, self.rows = bytearray(b'\0' * 4), []
        self.row(s1.FAMILY, '', GlobalActivateRadius='42960000', ChallengeType='00000009')
        self.row('dist_a', s1.FAMILY, PointRequirement='0000012C')

    def text(self, value):
        at = len(self.binary)
        self.binary += value.encode() + b'\0'
        return at

    def volume(self, name, instance):
        return struct.pack('>IIQ', self.text(f'DIST_A|{name}|0x{instance:016x}'), 0, instance).hex()

    def row(self, key, parent, **fields):
        self.rows.append({'class': shared.CHALLENGES_CLASS, 'key': key, 'parent': parent, 'fields': {
            name: value if isinstance(value, dict) else {'type': '', 'data': value} for name, value in fields.items()}})

    def spot(self, key, spots=(('spot', SPOT),), parent='dist_a', **changes):
        at = f'{self.text(f"{key}_at"):08X}'
        fields = dict(OTSTriggerBoundary=self.volume('area', AREA), OTSScoringBoundary=self.volume('score', SCORE),
                      OTSSpotVolumes={'data': '', 'array': {'items': [self.volume(*spot) for spot in spots]}},
                      Location=at, StartLocation=at, Title=f'ID_{key}', PointRequirement='00000190')
        self.row(key, parent, **{k: v for k, v in {**fields, **changes}.items() if v is not None})
        return self

    def converted(self, volumes=CITY, places=('ledge_at', 'bad_at')):
        return s1.challenges(s1.Vault(self.rows, bytes(self.binary)), dict.fromkeys(places, MATRIX), volumes, 'City',
                             {'ID_ledge': 'Ledge'})


def holds(node, entered, inside):
    """Whether a translated condition is true with these volume ids touched in the line, and ridden in at its end."""
    if 'body' in node:
        return holds(node['body'][0]['return'], entered, inside)
    for word, join in (('and', all), ('or', any)):
        if word in node:
            return join(holds(part, entered, inside) for part in node[word])
    return int(node['args'][0]['lit']) in {s1.ENTERED: entered, s1.INSIDE: inside}[node['api']]


class ChallengeTests(unittest.TestCase):
    def test_a_row_takes_its_own_values_then_its_familys(self):
        (row,), failed = Bank().spot('ledge').converted()
        self.assertEqual(failed, {})
        self.assertEqual({k: row[k] for k in ('id', 'family', 'map', 'district', 'title', 'owned_points', 'killed_points',
                                              'sign_up_radius', 'discovery_radius', 'challenge_type')},
                         dict(id='ledge', family='own_the_spots', map='City', district='DIST_A', title='Ledge', owned_points=400,
                              killed_points=0, sign_up_radius=75.0, discovery_radius=75.0, challenge_type=9))
        self.assertEqual([(row[k]['name'], row[k]['id']) for k in ('boundary', 'scoring', 'spot')],
                         [('area', '%016x' % AREA), ('score', '%016x' % SCORE), ('spot', '%016x' % SPOT)])
        self.assertEqual((row['start'], row['location']), (dict(locator='ledge_at', matrix=MATRIX),) * 2)
        self.assertNotIn('other_spots', row)
        (row,), _ = Bank().spot('ledge', PointRequirement=None).converted()
        self.assertEqual(row['owned_points'], 300)

    def test_every_spot_volume_is_needed_in_one_line_that_ends_in_the_scoring_boundary(self):
        (row,), _ = Bank().spot('ledge', (('spot', SPOT), ('spot_2', SPOT_2))).converted()
        objective, = row['objectives']['owned']
        self.assertEqual(row['objectives']['killed'], [])
        for entered, inside, won in (({SPOT, SPOT_2}, {SCORE}, True), ({SPOT}, {SCORE, SPOT_2}, True), ({SPOT}, {SCORE}, False),
                                     ({SPOT, SPOT_2}, set(), False), (set(), {SCORE}, False)):
            with self.subTest(entered=entered, inside=inside):
                self.assertEqual(holds(objective['condition'], entered, inside), won)
        self.assertEqual([call['args'] for call in entered_volumes(objective['condition'])],
                         [[{'lit': str(SPOT)}, {'lit': 'DIST_A|spot'}], [{'lit': str(SPOT_2)}, {'lit': 'DIST_A|spot_2'}]])
        self.assertEqual((objective['activation'], len(objective['triggers']), objective['triggers'].index(True),
                          sum(objective['triggers'])), (5, 14, 1, 1))
        self.assertNotIn('syntax_error', {**objective['condition'], **objective['points_valid']})
        self.assertEqual([v['name'] for v in row['other_spots']], ['spot_2'])

    def test_manuals_hold_a_line_inside_the_spots_only(self):
        (row,), _ = Bank().spot('ledge', (('spot', SPOT), ('spot_2', SPOT_2))).converted()
        self.assertEqual((row['manuals_connect'], [v['name'] for v in row['connector_volumes']]), (False, ['spot', 'spot_2']))

    def test_a_row_that_does_not_decode_is_left_out_with_the_reason(self):
        for changes, given, why in (
                ({'OTSTriggerBoundary': None}, {}, 'no challenge boundary'), ({'OTSSpotVolumes': None}, {}, 'no spot volume'),
                ({}, {'places': ('ledge_at',)}, 'start bad_at is not'), ({'StartLocation': None}, {}, 'no start'),
                ({'spots': (('gone', 0x99),)}, {}, 'spot volume gone is not'), ({shared.DEBUG_ONLY: '01000000'}, {}, 'debugging')):
            with self.subTest(why):
                found, failed = Bank().spot('ledge').spot('bad', **changes).converted(**given)
                self.assertEqual([row['id'] for row in found], ['ledge'])
                self.assertIn(why, failed['bad'])

    def test_only_single_player_spots_are_listed(self):
        bank = Bank().spot('ledge')
        bank.row('ownthespot_multi', '')
        bank.spot('mp_ledge', parent='ownthespot_multi')
        self.assertEqual(s1.own_the_spots(s1.Vault(bank.rows, bytes(bank.binary))), ['ledge'])

    def test_volumes_are_kept_by_instance_with_their_arena(self):
        from tools.asset_pipeline import map_volumes
        asset = SimpleNamespace(data=b'arena', record=SimpleNamespace(asset_id=0xAB))
        with mock.patch.object(map_volumes, 'arena_volumes', lambda data, strict: [dict(CITY[SPOT])]):
            self.assertEqual(s1.city_volumes([asset]), {SPOT: {**CITY[SPOT], 'arena': '%016x' % 0xAB}})

    def test_the_file_is_what_the_engine_reads(self):
        bank = Bank().spot('ledge')
        with tempfile.TemporaryDirectory() as folder:
            assets = Path(folder) / 'assets'
            with mock.patch.multiple(s1, read_challenges=lambda _: s1.Vault(bank.rows, bytes(bank.binary)),
                                     read_locators=lambda _: {'ledge_at': MATRIX}, read_volumes=lambda _: CITY):
                s1.convert('disc', assets, Path(folder) / 'work', 'City', lambda _: None)
            written = json.loads((assets / 'private/challenges.json').read_text(encoding='utf-8'))
        self.assertEqual((written['format'], written['version'], [row['id'] for row in written['challenges']]),
                         ('skate3rust.challenges', 1, ['ledge']))
        self.assertIsNone(written['challenges'][0]['title'])


class PlaceTests(unittest.TestCase):
    """Made-up location tables."""

    def table(self, name, *grid):
        rows = lambda x: struct.pack('>16f', 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, x, 0, 0, 1)
        children = b''.join(rows(x).ljust(0x70, b'\0') for x in grid)
        record = rows(1.).ljust(96, b'\0') + struct.pack('>3I', len(grid), 160, 160 + len(children))
        raw = struct.pack('>5I', 1, 0, 0, 32, 160).ljust(32, b'\0') + record.ljust(128, b'\0') + children + name.encode() + b'\0'
        return raw + bytes(4)

    def test_a_mission_starts_on_the_first_place_of_its_locator_not_on_the_marker(self):
        raw = self.table('ledge_at', 30., 40.)
        from tools.asset_pipeline import teleports
        with mock.patch.object(teleports, 'sections', lambda data: [(0, 0, len(data), 0, 0, s1.LOCATIONS)]):
            found = s1.grids([raw, self.table('plain_at')])
        self.assertEqual({name: [place[3][0] for place in grid] for name, grid in found.items()}, {'ledge_at': [30., 40.]})
        locators = s1.Locators(ledge_at=MATRIX, plain_at=MATRIX)
        locators.grids = found
        self.assertEqual(s1.spawn(locators, 'ledge_at')[3][0], 30.)
        self.assertEqual(s1.spawn(locators, 'plain_at'), MATRIX)
        third = s1.places(locators, 'ledge_at', 3)[2]
        self.assertEqual(third[3][:3], [30., 0., -2 * s1.APART])


if __name__ == '__main__':
    unittest.main()
