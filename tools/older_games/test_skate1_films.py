"""py -3.13 -m unittest tools.older_games.test_skate1_films"""
import json
import struct
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

from tools.asset_pipeline import challenges as shared
from tools.older_games import skate1_challenges as spots
from tools.older_games import skate1_films as s1
from tools.older_games import skate1_people as people

AREA, SPOT, SPOT_2 = 0x21, 0x22, 0x23
MATRIX = [[1.0, 0, 0, 0], [0, 1.0, 0, 0], [0, 0, 1.0, 0], [5.0, 6.0, 7.0, 1.0]]
CITY = {i: dict(id='%016x' % i, instance_id='%016x' % i, name=n, shape={'kind': 'box'})
        for i, n in ((AREA, 'area'), (SPOT, 'spot'), (SPOT_2, 'spot_2'))}


class Bank:
    def __init__(self):
        self.binary, self.rows = bytearray(b'\0' * 4), []
        self.row(s1.PHOTOS, '', GlobalActivateRadius='40A00000', ChallengeType='00000006', OutOfBoundsTime='00000003')
        self.row(s1.FILMS, '', ChallengeType='00000007')

    def text(self, value):
        at = len(self.binary)
        self.binary += value.encode() + b'\0'
        return at

    def volume(self, name, instance):
        return struct.pack('>IIQ', self.text(f'DIST_A|{name}|0x{instance:016x}'), 0, instance).hex()

    def measure(self, value, kind, name):
        return struct.pack('>III', value, kind, self.text(name)).hex() + '00' * 32

    def row(self, key, parent, **fields):
        self.rows.append({'class': shared.CHALLENGES_CLASS, 'key': key, 'parent': parent, 'fields': {
            name if name.startswith('Hash_') else shared._field(name):
                {'type': '', 'data': '', 'array': {'items': value}} if isinstance(value, list) else
                {'type': '', 'data': value} for name, value in fields.items()}})

    def photo(self, key='shot', **changes):
        at = f'{self.text("shot_at"):08X}'
        fields = dict(PhotoChallengeBoundary=self.volume('area', AREA), PhotoSpotVolumes=[
            self.volume('spot', SPOT), self.volume('spot_2', SPOT_2)], Location=at, StartLocation=at, Title='ID_SHOT')
        self.row(key, s1.PHOTOS, **{k: v for k, v in {**fields, **changes}.items() if v is not None})
        return self

    def vault(self):
        return spots.Vault(self.rows, bytes(self.binary))

    def converted(self):
        return s1.photos(self.vault(), {'shot_at': MATRIX}, dict.fromkeys(('shot', 'good', 'odd'), CITY), 'City', {'ID_SHOT': 'Shot'})


def holds(node, facts):
    """A translated condition under made-up answers: {api name or (api name, argument): value}."""
    if 'body' in node:
        return holds(node['body'][0]['return'], facts)
    for word, join in (('and', all), ('or', any)):
        if word in node:
            return join(holds(part, facts) for part in node[word])
    if 'api' in node:
        args = node.get('args') or []
        return facts.get((node['api'], args[0]['lit']) if args else node['api'], 0)
    if 'lit' in node:
        return node['lit']
    left, right = (holds(part, facts) for part in node['args'])
    return {'ge': left >= right, 'gt': left > right, 'le': left <= right}[node['cmp']]


class Photos(unittest.TestCase):
    def setUp(self):
        self.bank = Bank()

    def reason(self, **changes):
        found, failed = self.bank.photo(**changes).converted()
        self.assertEqual(found, [])
        return failed['shot']

    def test_a_photo_needs_the_score_the_tricks_and_every_spot_in_one_line(self):
        found, failed = self.bank.photo(PointRequirement='0000015E', RequiredTrickType=['00000002', '00000005'],
                                        Hash_769F1AAE200A496C=['00000002']).converted()
        self.assertEqual(failed, {})
        row = found[0]
        self.assertEqual((row['id'], row['family'], row['title'], row['map'], row['district']),
                         ('shot', 'photos', 'Shot', 'City', 'DIST_A'))
        self.assertEqual((row['sign_up_radius'], row['out_of_bounds_time'], row['owned_points']), (5.0, 3.0, 0))
        self.assertEqual([v['name'] for v in row['objective_volumes']], ['spot', 'spot_2'])
        rule, = row['objectives']['owned']
        self.assertEqual((rule['activation'], [i for i, on in enumerate(rule['triggers']) if on]), (5, [1]))
        tricks = 'ObjectiveTrick.GetNumTricksDoneInTrickGroup'
        won = {'ObjectivePoints.GetFinishedSequenceScore': 350, (tricks, 'flip_class'): 2, (tricks, 'grind_class'): 1,
               (spots.ENTERED, str(SPOT)): True, (spots.INSIDE, str(SPOT_2)): True}
        self.assertTrue(holds(rule['condition'], won), 'the score may equal the goal')
        for short in ({'ObjectivePoints.GetFinishedSequenceScore': 349}, {(tricks, 'flip_class'): 1},
                      {(tricks, 'grind_class'): 0}, {(spots.ENTERED, str(SPOT)): False}):
            self.assertFalse(holds(rule['condition'], {**won, **short}), short)

    def test_a_grind_length_is_rounded_to_whole_meters(self):
        found, _ = self.bank.photo(PhotoSpotVolumes=[self.bank.volume('spot', SPOT)],
                                   SpecificMeasurementObjective=[self.bank.measure(2, 1, 'GRIND_CLASS')]).converted()
        rule = found[0]['objectives']['owned'][0]['condition']
        for length, won in ((1.5, True), (1.4, False)):
            self.assertEqual(holds(rule, {'ObjectiveGrind.GetMaxGrindLengthInSequence': length,
                                          (spots.ENTERED, str(SPOT)): True}), won)

    def test_an_odd_photo_is_left_out_alone_with_its_reason(self):
        self.bank.photo('good').row('odd', s1.PHOTOS)
        found, failed = self.bank.converted()
        self.assertEqual(([row['id'] for row in found], failed), (['good'], {'odd': 'no challenge boundary'}))

    def test_reasons(self):
        for why, changes in (('debugging', dict(DebugOnly='01000000')), ('no start', dict(StartLocation=None)),
                             ('no spot volume', dict(PhotoSpotVolumes=[])), ('broken bones', dict(BreakBonesCount='00000004')),
                             ('not on the disc', dict(PhotoChallengeBoundary=self.bank.volume('gone', 0x99))),
                             ('type 6', dict(RequiredTrickType=['00000006']))):
            with self.subTest(why):
                self.bank = Bank()
                if 'PhotoChallengeBoundary' in changes:
                    changes = dict(PhotoChallengeBoundary=self.bank.volume('gone', 0x99))
                self.assertIn(why, self.reason(**changes))


class Films(unittest.TestCase):
    def test_a_film_has_a_clock_its_points_and_a_row_per_goal(self):
        bank = Bank()
        at = f'{bank.text("film_at"):08X}'
        bank.row('reel', s1.FILMS, PointRequirement='000005DC', JumpObjective='0000000A', TotalFilmTime='41F00000',
                 PrefilmTime='40400000', TimeToWaitBeforeReplay='40000000', RequiredTrickType=['00000005'],
                 Hash_769F1AAE200A496C=['00000003'], SpecificMeasurementObjective=[bank.measure(720, 6, 'AIR_CLASS')],
                 TotalMeasurementObjective=[bank.measure(10, 1, 'GRIND_CLASS'), bank.measure(8, 8, 'FLIP_CLASS')],
                 GeneralTrickObjective=[''.join(f'{bank.text(n):08X}' for n in ('MANUAL_CLASS', 'FLIP_CLASS', 'NOSEMANUAL'))])
        bank.row('first', s1.FILMS, StartLocation=at, TotalFilmTime='41700000', PrefilmTime='40400000',
                 InANoSkateZoneObjective='01000000', TimeToWaitBeforeReplay='40000000', Hash_3774A91CE72FE9BB='01000000')
        found, failed = s1.films(bank.vault(), {'film_at': MATRIX}, 'City')
        self.assertEqual(failed, {})
        first, reel = sorted(found, key=lambda row: row['id'])
        self.assertEqual((reel['family'], reel['start'], reel['total_film_time'], reel['prefilm_time'], reel['owned_points']),
                         ('anywhere_films', None, 30.0, 3.0, 1500))
        self.assertEqual((first['family'], first['start']['locator'], first['full_time'], reel['full_time']),
                         ('films', 'film_at', True, False))
        self.assertEqual((first['stay_in_area'], reel['stay_in_area']), (people.GUARD_REGIONS[0x27], None))
        rules = [row['condition'] for row in reel['objectives']['owned']]
        facts = {('ObjectiveTrick.GetNumTricksDoneInTrickGroup', 'grind_class'): 3, 'ObjectiveFilm.GetLastSpin': 720,
                 'ObjectiveFilm.GetTotalGrind': 10, 'ObjectiveFilm.GetTotalAirTime': 8, 'ObjectiveFilm.GetLastJumpDistance': 10.1}
        self.assertEqual(len(rules), 6)
        self.assertTrue(all(holds(rule, facts) for rule in rules[:5]))
        self.assertFalse(any(holds(rule, {}) for rule in rules[:5]))
        self.assertEqual([a['lit'] for a in rules[5]['body'][0]['return']['args']], ['manual_class', 'flip_class', 'nosemanual'])

    def test_a_film_names_everything_it_needs(self):
        bank = Bank()
        bank.row('reel', s1.FILMS, PointRequirement='000005DC', JumpObjective='0000000A',
                 RequiredTrickType=['00000006'],
                 SpecificMeasurementObjective=[bank.measure(5, 1, 'FLIP_CLASS')])
        self.assertEqual(s1.films(bank.vault()), ([], {'reel': 'the engine lacks tricks of type 6, one length of flip_class'}))


class Groups(unittest.TestCase):
    def test_tricks_join_the_group_of_their_own_or_inherited_type(self):
        def trick(key, parent='', kind=None):
            return {'class': s1.SCORING_TRICK, 'key': key, 'parent': parent, 'source': 's', 'sha256': 'h',
                    'fields': {'TrickType': {'type': '', 'data': f'{kind:08X}'}} if kind else {}}

        stock = {'collections': [trick('flip_class', kind=2), trick('kickflip', 'flip_class'), trick('grind_class', kind=5),
                                 trick('other')]}
        self.assertEqual(s1.add_trick_groups(stock), 2)
        flips, grinds = stock['collections'][4:]
        self.assertEqual((flips['class'], flips['key'], grinds['key']), (s1.TRICK_GROUP, 'flip_class', 'grind_class'))
        members = flips['fields'][shared._field('ScoringTricks')]['array']['items']
        self.assertEqual({int(ref[16:32], 16) for ref in members}, {s1.hash64('flip_class'), s1.hash64('kickflip')})
        self.assertEqual(s1.add_trick_groups(stock), 0, 'a second pass adds nothing')


class Convert(unittest.TestCase):
    def test_a_challenge_finds_its_own_volumes_and_the_citys(self):
        entries = [SimpleNamespace(path=f'data/content/missions/{n}') for n in ('Shot.rx2', 'notes.txt')]
        archive = SimpleNamespace(entries=entries, read=lambda entry: entry.path)
        with mock.patch.object(s1, 'open_big', lambda _: archive), \
                mock.patch('tools.asset_pipeline.map_volumes.arena_volumes', lambda raw, strict: [CITY[SPOT]]):
            found = s1.mission_volumes('disc', {AREA: CITY[AREA]})
        self.assertEqual({key: set(volumes) for key, volumes in found.items()}, {'shot': {SPOT, AREA}})

    def test_the_photos_join_the_file_beside_own_the_spot(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / 'private/challenges.json'
            path.parent.mkdir()
            path.write_text(json.dumps({'format': 'x', 'challenges': [{'id': 'spot'}]}), encoding='utf-8')
            lines = []
            with mock.patch.object(spots, 'read_challenges', lambda _: Bank().photo().vault()), \
                    mock.patch.object(spots, 'read_locators', lambda _: {'shot_at': MATRIX}), \
                    mock.patch.object(spots, 'read_volumes', lambda _: {AREA: CITY[AREA]}), \
                    mock.patch.object(s1, 'mission_volumes', lambda _, city: {'shot': {**CITY, **city}}):
                s1.convert('disc', folder, 'City', lines.append)
            file = json.loads(path.read_text(encoding='utf-8'))
        self.assertEqual(([c['id'] for c in file['challenges']], [p['id'] for p in file['photos']]), (['spot'], ['shot']))
        self.assertEqual(lines, ['1 of 1 photo challenges converted, 0 of 0 film challenges'])


if __name__ == '__main__':
    unittest.main()
