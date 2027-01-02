"""py -3.13 -m unittest tools.older_games.test_skate2_films"""
import json
import struct
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from tools.asset_pipeline import challenges as shared
from tools.asset_pipeline.vlt import hash64
from tools.older_games import skate2_films as films
from tools.older_games.test_skate2_challenges import MATRIX, OBJECTIVE, Bank

AREA, SPOT, RAIL = 0x11, 0x13, 450138407667463
AT, BEGIN = 'ledge_at', 'ledge_start'
VOLUMES = {i: dict(instance_id='%016x' % i, name=n, shape={'kind': 'box'}) for i, n in ((AREA, 'area'), (SPOT, 'spot'))}
PACKAGE = VOLUMES, {BEGIN: (MATRIX, [MATRIX])}
IN_SPOT = f'do return ObjectiveTrigger.EnteredVolume( {SPOT} ) == true end'


def items(*values):
    return {'array': {'items': [value.hex() for value in values]}}


def real(value):
    return struct.pack('>f', value).hex()


class FilmBank(Bank):
    def film(self, key='ledge', kind=films.FILM, scripts=(IN_SPOT,), goal=None, world=None, **changes):
        self.row(shared.CHALLENGE, key, ChallengeType=f'{kind:08X}', Location=struct.pack('>I', self.text(f'{key}_at')).hex(),
                 **(world or {}))
        fields = {shared.TITLE: f'ID_{key}', shared.START: struct.pack('>I', self.text(f'{key}_start')).hex(),
                  shared.CHALLENGE_BOUNDARY: self.volume('area', AREA), shared.PREFILM_TIME: real(3.0),
                  shared.OUT_OF_BOUNDS_TIME: '00000005',
                  shared.OBJECTIVES: items(*(struct.pack('>QQQ', int(OBJECTIVE[5:], 16), hash64(f'{key}_{i}'), 0)
                                             for i in range(len(scripts)))), **changes}
        self.row(shared.CHALLENGES_CLASS, key, **{k: v for k, v in fields.items() if v})
        for i, script in enumerate(scripts):
            self.row(OBJECTIVE, f'{key}_{i}', **{shared.DEFINITION: struct.pack('>5I', self.text(script), 0, 0, 0, 0).hex(),
                                                 shared.TRIGGERS: '0001' + '00' * 18, **(goal or {})})
        return self


def converted(data, packages=None, names=None):
    packages = {'ledge': PACKAGE} if packages is None else packages
    return films.challenges(data.vault(), {AT: MATRIX}, packages.get, 'City', {'ID_ledge': 'Ledge'}, names)


class FilmTests(unittest.TestCase):
    def one(self, data, kind='films', **options):
        found, failed = converted(data, **options)
        self.assertEqual(failed, {})
        row, = found[kind]
        return row

    def why(self, data, **options):
        found, failed = converted(data, **options)
        self.assertEqual(found, {'films': [], 'photos': []})
        return failed['ledge']

    def test_a_film_at_a_spot(self):
        row = self.one(FilmBank().film())
        self.assertEqual({k: row[k] for k in ('id', 'family', 'map', 'title', 'district', 'prefilm_time', 'out_of_bounds_time')},
                         dict(id='ledge', family='films', map='City', title='Ledge', district='DIST_A', prefilm_time=3.0,
                              out_of_bounds_time=5.0))
        self.assertEqual(row['location'], dict(locator=AT, matrix=MATRIX))
        self.assertEqual(row['start'], dict(locator=BEGIN, matrix=MATRIX, slots=[MATRIX]))
        self.assertEqual(row['boundary']['id'], '%016x' % AREA)
        self.assertEqual([v['name'] for v in row['objective_volumes']], ['spot'])
        call, = films.calls(row['objectives'])
        self.assertEqual(call['args'], [{'lit': str(SPOT)}, {'lit': 'DIST_A|spot'}])
        self.assertEqual(row['objectives']['killed'], [])

    def test_a_photo_is_listed_as_a_photo(self):
        self.assertEqual(self.one(FilmBank().film(kind=films.PHOTO), 'photos')['family'], 'photos')

    def test_an_anywhere_film_needs_no_place_and_no_package(self):
        data = FilmBank().film(kind=films.ANYWHERE_FILM, scripts=('do return ObjectiveAir.GetDegreesOfSpin() >= 720 end',))
        row = self.one(data, packages={})
        self.assertEqual((row['family'], row['location'], row['start'], row['prefilm_time']), ('anywhere_films', None, None, 0.0))

    def test_a_setup_time_leaves_only_that_challenge_out(self):
        data = FilmBank().film(**{films.FILM_SETUP: '01'})
        self.assertEqual(self.why(data), films.MISSING['film_setup'])
        with mock.patch.dict(films.MISSING, clear=True):
            self.one(data)

    def test_a_film_with_a_time_limit_says_so(self):
        row = self.one(FilmBank().film(**{shared.TOTAL_FILM_TIME: real(30.0)}))
        self.assertEqual((row['film_timer'], row['total_film_time']), (True, 30.0))

    def test_a_goal_inside_a_volume_keeps_it_in_the_engines_modes(self):
        for mode, expected in ((1, 2), (2, 3)):
            data = FilmBank()
            data.film(goal={shared.ACTIVATION_MODE: f'{mode:08X}', films.GOAL_VOLUME: data.volume('spot', SPOT)})
            goal, = self.one(data)['objectives']['owned']
            self.assertEqual((goal['activation'], goal['activation_volume']), (expected, '%016x' % SPOT))

    def test_a_named_rail_is_text(self):
        row = self.one(FilmBank().film(scripts=(f'do return Grind.DidSpecificGrind( {RAIL} ) end',)))
        call, = films.calls(row['objectives'])
        self.assertEqual(call['args'], [{'lit': str(RAIL)}])

    def test_rail_ids_are_text(self):
        row = self.one(FilmBank().film(scripts=(f'do return Grind.IsGrindingGUID( {RAIL} ) end',)))
        call, = films.calls(row['objectives'])
        self.assertEqual(call['args'], [{'lit': str(RAIL)}])

    def test_unknown_calls_are_named(self):
        data = FilmBank().film(scripts=('do return ObjectiveTrigger.EnteredVolumesInOrder( 1, 2 ) end',))
        self.assertIn('ObjectiveTrigger.EnteredVolumesInOrder', self.why(data))

    def test_an_unknown_point_rule_is_dropped(self):
        data = FilmBank()
        rule = struct.pack('>I', data.text('do return ObjectivePoints.IsSequenceCompletePoints() end')).hex()
        goal, = self.one(data.film(goal={shared.POINTS_VALID: rule}))['objectives']['owned']
        self.assertNotIn('points_valid', goal)

    def test_an_inline_failure_reads_its_text_from_the_fourth_word(self):
        data = FilmBank()
        failure = struct.pack('>5I', data.text('do return Wipeout.IsWipingOut() end'), 0, 0, data.text('ID_BAILED'), 0)
        goal, = self.one(data.film(goal={shared.FAILURES_INLINE: items(failure)}))['objectives']['owned']
        self.assertEqual([f['text'] for f in goal['failures_inline']], ['ID_BAILED'])

    def test_leftovers_friends_scores_and_missing_places(self):
        for expected, options in (('debug only', {'world': {shared.DEBUG_ONLY: '01'}}), ('leftover', {shared.TITLE: '#Test'}),
                                  ('friends', {'kind': films.FRIEND_FILM}), ('score', {shared.POINTS: '000002EE'}),
                                  ('no goals', {shared.OBJECTIVES: None}), ('start locator', {shared.START: None}),
                                  ('no challenge boundary', {shared.CHALLENGE_BOUNDARY: None})):
            with self.subTest(expected):
                self.assertIn(expected, self.why(FilmBank().film(**options)))
        self.assertIn('mission package ledge', self.why(FilmBank().film(), packages={}))
        self.assertIn('volume', self.why(FilmBank().film(), packages={'ledge': ({AREA: VOLUMES[AREA]}, PACKAGE[1])}))

    def test_families_are_not_challenges(self):
        data = FilmBank().film('family').film()
        data.rows[-3]['parent'] = 'family'
        self.assertEqual(films.keys(data.vault()), {'ledge': films.FILM})

    def test_riders_are_kept_for_mods_but_do_not_ride(self):
        data = FilmBank()
        standing = struct.pack('>QQQII', films.CHARACTERS, hash64('cameraman'), 0, data.text('by_the_ledge'), 0)
        row = self.one(data.film(**{shared.COMPETITORS: items(struct.pack('>II', data.text('a_pro'), 0)),
                                    films.STANDING: items(standing), films.REWARD: '000001F4'}),
                       names={hash64('cameraman'): 'cameraman'})
        self.assertEqual((row['competitors'], row['riders'], row['reward']), ([], ['a_pro'], 500))
        self.assertEqual(row['standing'], dict(character='cameraman', locator='by_the_ledge'))

    def test_convert_adds_to_the_challenges_and_the_trick_groups(self):
        data = FilmBank().film()
        data.row('challenge_trick_group', 'grabs', tricks=items(b'\0' * 24))
        with tempfile.TemporaryDirectory() as folder:
            stock = Path(folder) / 'private/stock/skater-collections.json'
            stock.parent.mkdir(parents=True)
            stock.write_text(json.dumps({'version': 1, 'collections': []}))
            path = Path(folder) / 'private/challenges.json'
            path.write_text(json.dumps({'format': 'f', 'challenges': [1]}))
            with (mock.patch.object(films.skate2_challenges, 'read_challenges', return_value=data.vault()),
                  mock.patch.object(films.skate2_places, 'locators', return_value={AT: MATRIX}),
                  mock.patch.object(films, 'packages', return_value={'ledge': PACKAGE}.get)):
                for _ in range(2):
                    films.convert(folder, folder, Path(folder) / 'work', 'City', lambda line: None)
            document = json.loads(path.read_text())
            self.assertEqual((document['challenges'], [r['id'] for r in document['films']], document['photos']), ([1], ['ledge'], []))
            self.assertEqual([r['key'] for r in json.loads(stock.read_text())['collections']], ['grabs'])


if __name__ == '__main__':
    unittest.main()
