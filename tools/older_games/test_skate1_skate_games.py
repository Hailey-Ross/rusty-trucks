"""py -3.13 -m unittest tools.older_games.test_skate1_skate_games"""
import json
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from tools.older_games import skate1_skate_games as games
from tools.older_games.test_skate1_challenges import AREA, CITY, MATRIX, SPOT, SPOT_2
from tools.older_games.test_skate1_contests import ContestBank

KEY, LADDER = 'he_p1_skate99', 'fp_p1_skate98'
RUN, OTHER = '01000101000000000000000000000000', '01000101000000000000000000000001'
AT = f'{KEY}_at'


class GameBank(ContestBank):
    """Made-up games."""

    def __init__(self):
        super().__init__()
        self.row(games.FAMILY, '', GlobalActivateRadius='40A00000', ChallengeType='00000006')

    def game(self, key=KEY, runs=((f'{KEY}_0',), (f'{KEY}_1',)), area=AREA, **changes):
        at = f'{self.text(AT):08X}'
        fields = dict(
            Location=at, SkateAttemptSpawnPoint=at, SkateWaitingLocation=at, ScoringBoundary=self.volume('area', area),
            SpotVolumes=self.listed([self.volume('spot', SPOT), self.volume('spot_2', SPOT_2)]), NumLettersBeforeLosing='00050000',
            UserAttemptTimeOut='41200000', OutOfBoundsTime='00000005', SkateChallengeType='00000000',
            OnFollowDoOnlyTricksInRecordedPaths='00000000', RoundPaths=self.listed([self.paths(*names) for names in runs]),
            Title=f'ID_{key}', Competitors=self.listed([self.rival('one')]))
        self.row(key, games.FAMILY, **{**fields, **changes})
        return self

    def vault(self):
        return games.spots.Vault(self.rows, bytes(self.binary))

    def read(self, opened=(KEY, LADDER)):
        return games.games(self.vault(), set(opened), {AT: MATRIX}, {KEY: CITY}, {KEY: [RUN, OTHER]}, 'City', {f'ID_{KEY}': 'Library'})


class GameTests(unittest.TestCase):
    def one(self, bank, **given):
        (row,), failed = bank.read(**given)
        self.assertEqual(failed, {})
        return row

    def test_a_game_names_its_letters_its_clock_its_places_and_its_spots(self):
        row = self.one(GameBank().game())
        self.assertEqual({k: row[k] for k in ('family', 'title', 'letters', 'attempt', 'out_of_bounds', 'recorded_only')},
                         dict(family='skate_games', title='Library', letters=5, attempt=10.0, out_of_bounds=5, recorded_only=False))
        self.assertEqual((row['start']['matrix'], row['wait']['slots'][0]), (MATRIX, MATRIX))
        self.assertEqual(row['wait']['slots'][1][3][2], MATRIX[3][2] - games.spots.APART)
        self.assertEqual((row['area']['name'], [s['name'] for s in row['spots']]), ('area', ['spot', 'spot_2']))

    def test_the_ladder_plays_on_the_first_pros_spot_with_the_runs_made_for_it(self):
        row = self.one(GameBank().game(key=LADDER))
        self.assertEqual((row['run_set'], [r['names'] for r in row['rounds']]), (f'ch_{KEY}', [[f'id:{RUN}'], [f'id:{OTHER}']]))

    def test_a_round_without_names_takes_any_run(self):
        row = self.one(GameBank().game(runs=((),)))
        self.assertEqual(row['rounds'], [dict(names=[], all_paths=True, param=0)])

    def test_an_area_the_disc_lacks_is_no_area(self):
        self.assertIsNone(self.one(GameBank().game(area=0x77))['area'])

    def test_only_the_games_the_career_opens_are_taken(self):
        self.assertEqual(GameBank().game().read(opened=()), ([], {}))

    def test_a_game_that_does_not_decode_is_left_out_with_the_reason(self):
        for changes, why in ((dict(SkateChallengeType='00000001'), 'exact trick'), (dict(Competitors=None), 'no opponent'),
                             (dict(SkateAttemptSpawnPoint='00000000'), 'the start')):
            with self.subTest(why):
                found, failed = GameBank().game(**changes).read()
                self.assertEqual(found, [])
                self.assertIn(why, failed[KEY])

    def test_the_games_join_the_file(self):
        bank = GameBank().game()
        with tempfile.TemporaryDirectory() as folder:
            private = Path(folder) / 'private'
            (private / 'living_world/challenge_paths').mkdir(parents=True)
            for name, data in (('challenges.json', {'races': [1]}), ('career.json', {'challenges': [{'id': KEY}]}),
                               ('living_world/challenge_paths/index.json', {'districts': {f'ch_{KEY}': {'paths': {RUN: {}}}}})):
                (private / name).write_text(json.dumps(data), encoding='utf-8')
            with mock.patch.multiple(games.spots, read_challenges=lambda g: bank.vault(), read_locators=lambda g: {AT: MATRIX},
                                     read_volumes=lambda g: {}), \
                    mock.patch.object(games, 'mission_volumes', lambda g, city: {KEY: CITY}):
                games.convert(folder, folder, 'City', lambda line: None)
            data = json.loads((private / 'challenges.json').read_text(encoding='utf-8'))
        self.assertEqual((data['races'], [r['id'] for r in data['skate_games']]), ([1], [KEY]))


if __name__ == '__main__':
    unittest.main()
