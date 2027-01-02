"""py -3.13 -m unittest tools.older_games.test_skate1_death_races"""
import json
import struct
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from tools.asset_pipeline import challenges as shared
from tools.asset_pipeline.vlt import hash64
from tools.older_games import skate1_death_races as races
from tools.older_games.test_skate1_challenges import AREA, CITY, MATRIX, SCORE, SPOT, SPOT_2, Bank

KEY = 'ah_a1_deathrace99'


class RaceBank(Bank):
    """Made-up death races: two gates, a start and a finish line."""

    def __init__(self):
        super().__init__()
        self.row(races.FAMILY, '', GlobalActivateRadius='40A00000', ChallengeType='00000013', NumLaps='00000001',
                 MaxAllowedGateMissing='00000064')

    def rival(self, name, kind=races.NAMED):
        return struct.pack('>II', self.text(name), kind).hex()

    def race(self, key=KEY, rivals=(('one', races.NAMED),), clock=(20.0, 6.0, 4.5), **changes):
        at = f'{self.text(f"{key}_at"):08X}'
        fields = dict(
            CheckPoints={'data': '', 'array': {'items': [self.volume('spot', SPOT), self.volume('spot_2', SPOT_2)]}},
            CheckPointBonusTime={'data': '', 'array': {'items': [struct.pack('>f', s).hex() for s in clock]}},
            Competitors={'data': '', 'array': {'items': [self.rival(*r) for r in rivals]}},
            StartLine=self.volume('area', AREA), FinishLine=self.volume('score', SCORE), Location=at, StartLocation=at,
            Title=f'ID_{key}')
        self.row(key, races.FAMILY, **{k: v for k, v in {**fields, **changes}.items() if v is not None})
        return self

    def group(self, name, *members):
        self.rows.append({'class': races.GROUP_CLASS, 'key': name, 'parent': '', 'fields': {races.MEMBERS: {
            'type': '', 'data': '', 'array': {'items': [f'{0:016X}{hash64(m):016X}' + '0' * 16 for m in members]}}}})
        for member in members:
            self.rows.append({'class': 'ai_characters', 'key': member, 'parent': '', 'fields': {}})
        return self

    def read(self, key=KEY):
        return races.races(races.spots.Vault(self.rows, bytes(self.binary)), {f'{key}_at': MATRIX}, {key: CITY}, 'City',
                           {f'ID_{key}': 'Downhill'})


class DeathRaceTests(unittest.TestCase):
    def one(self, bank):
        (row,), failed = bank.read()
        self.assertEqual(failed, {})
        return row, row['heats'][0]

    def test_a_race_to_a_finish_line(self):
        row, heat = self.one(RaceBank().race())
        self.assertEqual({k: row[k] for k in ('family', 'map', 'district', 'title', 'challenge_type', 'sign_up_radius')},
                         dict(family='races', map='City', district='DIST_A', title='Downhill', challenge_type=19, sign_up_radius=5.0))
        self.assertEqual([[v['name'] for v in leg['splits']] for leg in heat['legs']], [['spot', 'spot_2', 'score']])
        self.assertEqual([v['name'] for v in heat['legs'][0]['gates']], ['spot', 'spot_2'])
        self.assertEqual(heat['gate_clock'], dict(seconds=[20.0, 6.0, 4.5], max_missed=100, looping=False))

    def test_every_lap_of_a_circuit_ends_on_the_start_line(self):
        _, heat = self.one(RaceBank().race(NumLaps='00000003', IsLooping='01000000', MaxAllowedGateMissing='00000003', FinishLine=None))
        self.assertEqual([[v['name'] for v in leg['splits']] for leg in heat['legs']], [['spot', 'spot_2', 'area']] * 3)
        self.assertEqual((heat['gate_clock']['max_missed'], heat['gate_clock']['looping']), (3, True))

    def test_rivals_are_named_or_picked_from_a_group_and_line_up_with_the_player(self):
        bank = RaceBank().group('pros', 'two', 'three').race(rivals=(('one', races.NAMED), ('pros', races.FROM_GROUP)))
        row, heat = self.one(bank)
        self.assertEqual(row['competitors'], [dict(character='one', kind=0), dict(character='pros', kind=1, pool=['two', 'three'])])
        self.assertEqual([slot[3][2] - MATRIX[3][2] for slot in heat['start']['slots']], [-races.spots.APART * n for n in range(len(heat['start']['slots']))])

    def test_a_race_that_does_not_decode_is_left_out_with_the_reason(self):
        for changes, why in (({'clock': (20.0,)}, '1 times for 2 gates'), ({'FinishLine': None}, 'no finish line'),
                             ({'NumLaps': '00000002'}, 'does not close'), ({'rivals': (('crew', races.FROM_GROUP),)}, 'crew'),
                             ({'rivals': (('one', 5),)}, 'kind 5'), ({'StartLocation': None}, 'start')):
            with self.subTest(why):
                found, failed = RaceBank().race(**changes).read()
                self.assertEqual(found, [])
                self.assertIn(why, failed[KEY])

    def test_the_makers_test_rows_are_not_offered(self):
        found, failed = RaceBank().race('jw_test_deathrace').read('jw_test_deathrace')
        self.assertEqual((found, failed), ([], {}))

    def test_the_races_join_the_file(self):
        bank = RaceBank().race()
        with tempfile.TemporaryDirectory() as folder:
            file = Path(folder) / 'private/challenges.json'
            file.parent.mkdir()
            file.write_text(json.dumps({'films': [1]}), encoding='utf-8')
            with mock.patch.multiple(races.spots, read_challenges=lambda g: races.spots.Vault(bank.rows, bytes(bank.binary)),
                                     read_locators=lambda g: {f'{KEY}_at': MATRIX}, read_volumes=lambda g: {}), \
                    mock.patch.object(races, 'mission_volumes', lambda g, city: {KEY: CITY}):
                races.convert(folder, folder, 'City', lambda line: None)
            data = json.loads(file.read_text(encoding='utf-8'))
        self.assertEqual((data['films'], [r['id'] for r in data['races']]), ([1], [KEY]))


if __name__ == '__main__':
    unittest.main()
