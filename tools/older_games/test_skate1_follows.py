import json
import unittest

from tools.older_games import skate1_follows as s1
from tools.older_games.skate1_challenges import TRIGGERS


class Follows(unittest.TestCase):
    def test_the_goal_is_the_destination_and_losing_the_leader_fails_it(self):
        goal = s1.goal('m', 'DIST_A', dict(id='00000000000000ff', name='m_destination'), 60, 'ID_GO')
        self.assertEqual(goal['condition']['body'], [{'return': {'api': 'ObjectiveTrigger.EnteredVolume',
                                                                 'args': [{'lit': '255'}, {'lit': 'DIST_A|m_destination'}]}}])
        fail, = goal['failures_inline']
        self.assertIn('Leader.GetDistanceToNearestAISkater', json.dumps(fail['condition']))
        self.assertIn('60', json.dumps(fail['condition']))
        self.assertTrue(goal['failure_first'])
        self.assertEqual((len(goal['triggers']), goal['triggers'].index(True)), (TRIGGERS, 12))


if __name__ == '__main__':
    unittest.main()
