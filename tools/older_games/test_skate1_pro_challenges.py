"""py -3.13 -m unittest tools.older_games.test_skate1_pro_challenges"""
import json
import struct
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from tools.older_games import skate1_challenges as spots
from tools.older_games import skate1_pro_challenges as pros
from tools.older_games.test_skate1_challenges import CITY, MATRIX, SPOT, SPOT_2, Bank

THIRD = 0x15
AREAS = {**CITY, THIRD: dict(CITY[SPOT], id='%016x' % THIRD, instance_id='%016x' % THIRD, name='third')}


class ProBank(Bank):
    """Made-up pro challenges."""

    def __init__(self):
        super().__init__()
        self.row(pros.FAMILY, '', GlobalActivateRadius='40A00000', ChallengeType='0000001C')

    def pattern(self, *tricks):
        slots = [(self.text(name), kind) for name, kind in tricks] + [(0, 2)] * (pros.PATTERN_SLOTS - len(tricks))
        return struct.pack('>9I', *(at for at, _ in slots), len(tricks), *(kind for _, kind in slots)).hex()

    def pro(self, key, kind, tricks=(), **changes):
        fields = {pros.KIND: f'{kind - 1:08X}', pros.PATTERN: self.pattern(*tricks), 'PointRequirement': '00000000',
                  'OTSScoringBoundary': None, **changes}
        return self.spot(key, changes.pop('spots', (('spot', SPOT), ('spot_2', SPOT_2))), parent=pros.FAMILY,
                         **{k: v for k, v in fields.items() if k != 'spots'})

    def read(self, key='ride'):
        return pros.pro_challenges(pros.spots.Vault(self.rows, bytes(self.binary)), {f'{key}_at': MATRIX}, {key: AREAS}, 'City')


def calls(node):
    """Every game call of a translated condition as (name, its plain arguments)."""
    if isinstance(node, dict):
        if 'api' in node:
            yield node['api'], [a.get('lit') for a in node.get('args', ())]
        for part in node.values():
            yield from calls(part)
    elif isinstance(node, list):
        for part in node:
            yield from calls(part)


class ProChallengeTests(unittest.TestCase):
    def one(self, bank):
        (row,), failed = bank.read()
        self.assertEqual(failed, {})
        return row

    def test_a_pro_challenge_is_an_untimed_mission_offered_where_the_pro_stands(self):
        row = self.one(ProBank().pro('ride', pros.LINE, PointRequirement='000001F4'))
        self.assertEqual({k: row[k] for k in ('family', 'film_timer', 'sign_up_radius', 'owned_points', 'target_points',
                                              'allow_player_bail', 'manuals_connect')},
                         dict(family='pro_challenges', film_timer=False, sign_up_radius=5.0, owned_points=0, target_points=500,
                              allow_player_bail=False, manuals_connect=True))
        (goal,) = row['objectives']['owned']
        names = [name for name, _ in calls(goal['condition'])]
        self.assertEqual(names.count(spots.ENTERED), 2)
        self.assertIn('ObjectivePoints.GetFinishedSequenceScore', names)
        self.assertEqual([i for i, on in enumerate(goal['triggers']) if on], [spots.SEQUENCE_ENDS])

    def test_tricks_are_named_or_of_a_class_in_their_order(self):
        row = self.one(ProBank().pro('ride', pros.TRICKS, [('N_360FLIP', pros.EXACT), ('GRIND_CLASS', pros.CLASS)]))
        found = dict(calls(row['objectives']['owned'][0]['condition']))
        self.assertEqual(found['ObjectiveFilm.DidTricksInARow'], ['n_360flip', 'grind_class'])
        rows, failed = ProBank().pro('ride', pros.TRICKS, [('ODD_CLASS', pros.CLASS)]).read()
        self.assertEqual((rows, list(failed)), ([], ['ride']))

    def test_a_gap_lists_its_parts_and_needs_them_in_one_ride(self):
        row = self.one(ProBank().pro('ride', pros.GAP, spots=(('spot', SPOT), ('spot_2', SPOT_2), ('third', THIRD))))
        self.assertEqual([g['title_id'] for g in row['objectives']['owned']],
                         ['ID_OBJECTIVE_RIDEBLOCK', 'ID_OBJECTIVE_JUMPTHEGAP', 'ID_OBJECTIVE_LANDIT'])
        for goal in row['objectives']['owned']:
            self.assertEqual([name for name, _ in calls(goal['condition'])].count(spots.ENTERED), 3)

    def test_a_long_grind_asks_for_its_length(self):
        row = self.one(ProBank().pro('ride', pros.LONG_GRIND, ProGrindMeasurement='41880000'))
        self.assertIn('ObjectiveGrind.GetMaxGrindLengthInSequence', dict(calls(row['objectives']['owned'][0]['condition'])))

    def test_lines_under_one_timer_add_up_and_their_goal_stays_active(self):
        every = self.one(ProBank().pro('ride', pros.TIMED, PointRequirement='000001F4'))['objectives']['owned'][0]
        some = self.one(ProBank().pro('ride', pros.TIMED_SOME, ProTrickLineSpotRequirement=dict(type='EA::Reflection::Int8', data='01000000')))['objectives']['owned'][0]
        self.assertEqual((every['activation'], some['activation'], some['title_arg']), (0, 0, '1'))
        self.assertEqual([n for n, _ in calls(every['condition'])].count('ObjectiveTrigger.EnteredVolumeInLine'), 2)
        self.assertIn('ObjectiveTrigger.GetNumVolumesEnteredInLine', dict(calls(some['condition'])))

    def test_a_security_grind_needs_the_guard(self):
        goal = self.one(ProBank().pro('ride', pros.CHASED))['objectives']['owned'][0]
        self.assertIn('ObjectiveGameInfo.IsChased', dict(calls(goal['condition'])))

    def test_an_unused_kind_is_left_out_with_the_reason(self):
        self.assertEqual(ProBank().pro('ride', pros.TRICKS_ONLY).read(), ([], {'ride': 'unknown kind 7'}))

    def test_the_file_keeps_its_films_and_a_second_run_adds_nothing(self):
        bank = ProBank().pro('ride', pros.LINE)
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / 'private/challenges.json'
            path.parent.mkdir()
            path.write_text(json.dumps({'challenges': [], 'films': [{'id': 'film', 'family': 'films'}]}), encoding='utf-8')
            with mock.patch.multiple(spots, read_challenges=lambda _: spots.Vault(bank.rows, bytes(bank.binary)),
                                     read_locators=lambda _: {'ride_at': MATRIX}, read_volumes=lambda _: {}), \
                    mock.patch.object(pros, 'mission_volumes', lambda *_: {'ride': AREAS}):
                for _ in range(2):
                    pros.convert('', folder, 'City', lambda _: None)
            self.assertEqual([r['id'] for r in json.loads(path.read_text(encoding='utf-8'))['films']], ['film', 'ride'])


if __name__ == '__main__':
    unittest.main()
