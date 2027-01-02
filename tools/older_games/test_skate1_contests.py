"""py -3.13 -m unittest tools.older_games.test_skate1_contests"""
import json
import struct
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from tools.older_games import skate1_contests as contests
from tools.older_games.test_skate1_challenges import AREA, CITY, MATRIX, SCORE, SPOT, SPOT_2
from tools.older_games.test_skate1_death_races import RaceBank

KEY = 'ah_a1_jam99'
RUN, OTHER = '02010105634100000000000000000007', '02010105634200000000000000000007'


class ContestBank(RaceBank):
    """Made-up contests."""

    def __init__(self):
        super().__init__()
        for family in (contests.JAM, contests.BEST_TRICK):
            self.row(family, '', GlobalActivateRadius='40A00000', ChallengeType='0000000F')

    def listed(self, values):
        return {'data': '', 'array': {'items': list(values)}}

    def paths(self, *names):
        words = [self.text(name) for name in names]
        return struct.pack('>52I', *words, *[0] * (50 - len(names)), 0, 1).hex()

    def contest(self, key=KEY, family=contests.JAM, rounds=1, regions=((AREA,),), spots=(), runs=('ah_a1_jam99_A_7',), starts=None, **changes):
        at = f'{self.text(f"{key}_at"):08X}'
        names = {AREA: 'area', SCORE: 'score', SPOT: 'spot', SPOT_2: 'spot_2'}
        fields = dict(
            BestTrickRoundTimes=self.listed(['005A'] * rounds), BestTrickStartLocations=self.listed([at] * (rounds if starts is None else starts)),
            BestTrickRegions=self.listed(self.volume(names[v], v) for part in regions for v in part),
            BestTrickRegionNumber=self.listed(f'{len(part):04X}' for part in regions),
            BestTrickSpotVolumes=self.listed(self.volume(names[v], v) for part in spots for v in part),
            BestTrickRoundSpotCounts=self.listed(f'{len(part):04X}' for part in spots),
            RoundPaths=self.listed([self.paths(*runs)] * rounds), Location=at, Title=f'ID_{key}',
            Competitors=self.listed([self.rival('one')]))
        self.row(key, family, **{**fields, **changes})
        return self

    def read(self, key=KEY, runs=(RUN, OTHER)):
        return contests.contests(contests.spots.Vault(self.rows, bytes(self.binary)), {f'{key}_at': MATRIX}, {key: CITY}, {key: runs},
                                 'City', {f'ID_{key}': 'Bowl'})


class ContestTests(unittest.TestCase):
    def one(self, bank, **given):
        (row,), failed = bank.read(**given)
        self.assertEqual(failed, {})
        return row

    def test_a_jam_adds_up_every_line_in_its_areas(self):
        row = self.one(ContestBank().contest(rounds=2, regions=((AREA, SCORE), (AREA,))))
        self.assertEqual({k: row[k] for k in ('family', 'title', 'demo', 'district')},
                         dict(family='contests', title='Bowl', demo=False, district='DIST_A'))
        first, second = row['rounds']
        self.assertEqual((first['cumulative'], first['round_time'], first['start_matrix']), (True, 90, MATRIX))
        self.assertEqual([first['boundary_volume']['name'], *(v['name'] for v in first['more_boundaries'])], ['area', 'score'])
        self.assertEqual((second['boundary_volume']['name'], second['more_boundaries'], second['spot_volume_shapes']), ('area', [], []))

    def test_a_best_trick_round_keeps_the_best_line_on_its_own_spot(self):
        row = self.one(ContestBank().contest(family=contests.BEST_TRICK, rounds=2, regions=((AREA,), (AREA,)), spots=((SPOT,), (SPOT_2,))))
        self.assertEqual([(r['cumulative'], [v['name'] for v in r['spot_volume_shapes']]) for r in row['rounds']],
                         [(False, ['spot']), (False, ['spot_2'])])

    def test_a_round_names_the_runs_its_riders_take(self):
        row = self.one(ContestBank().contest(runs=('ah_a1_jam99_A_7', 'ah_a1_jam99_A_8')))
        self.assertEqual(row['rounds'][0]['ai_paths'], dict(names=[f'id:{RUN}'], all_paths=False, param=0))
        self.assertEqual(row['rounds'][0]['unknown_runs'], 1)
        self.assertTrue(self.one(ContestBank().contest(runs=()))['rounds'][0]['ai_paths']['all_paths'])
        plain = '02010105630000000000000000000003'
        self.assertEqual(contests.run_ids(['ah_a1_jam99_3', 'ah_a1_jam99_a_7'], [plain, RUN]), [f'id:{plain}', f'id:{RUN}'])

    def test_a_contest_that_does_not_decode_is_left_out_with_the_reason(self):
        for changes, why in ((dict(starts=0), '0 starts for 1 rounds'), (dict(regions=()), '0 of 1 rounds name their area'),
                             (dict(family=contests.BEST_TRICK, spots=((SPOT, SPOT_2),)), 'needs 2 spots')):
            with self.subTest(why):
                found, failed = ContestBank().contest(**changes).read()
                self.assertEqual(found, [])
                self.assertIn(why, failed[KEY])

    def test_the_contests_join_the_file(self):
        bank = ContestBank().contest()
        with tempfile.TemporaryDirectory() as folder:
            private = Path(folder) / 'private'
            (private / 'living_world/challenge_paths').mkdir(parents=True)
            (private / 'challenges.json').write_text('{"races": [1]}', encoding='utf-8')
            (private / 'living_world/challenge_paths/index.json').write_text(
                json.dumps({'districts': {f'ch_{KEY}': {'paths': {RUN: {}}}}}), encoding='utf-8')
            with mock.patch.multiple(contests.spots, read_challenges=lambda g: contests.spots.Vault(bank.rows, bytes(bank.binary)),
                                     read_locators=lambda g: {f'{KEY}_at': MATRIX}, read_volumes=lambda g: {}), \
                    mock.patch.object(contests, 'mission_volumes', lambda g, city: {KEY: CITY}):
                contests.convert(folder, folder, 'City', lambda line: None)
            data = json.loads((private / 'challenges.json').read_text(encoding='utf-8'))
        self.assertEqual((data['races'], [r['id'] for r in data['contests']]), ([1], [KEY]))


if __name__ == '__main__':
    unittest.main()
