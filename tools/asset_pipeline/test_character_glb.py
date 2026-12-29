import unittest

from tools.asset_pipeline.character_glb import FINGERS, REPARENTED, finger_rig
from tools.asset_pipeline.retail_character import ABIN


class Skeleton:
    def __init__(self, bind, parents):
        self.bind = dict.fromkeys(bind)
        self.parents = parents

    def _rx2_parent_names(self):
        return self.parents


class FingerRigTest(unittest.TestCase):
    body = [-1] + [0] * 35

    def test_without_fingers_the_rig_is_the_body(self):
        names, parents = finger_rig(Skeleton([], {}), self.body)
        self.assertEqual(parents, self.body)
        self.assertEqual(names[:32], list(ABIN.BONE_NAMES[:32]))
        self.assertEqual({i: names[i] for i in REPARENTED}, REPARENTED)

    def test_bound_fingers_follow_their_rx2_parents(self):
        rx2 = {'LEFTHANDTHUMB1': 'LEFTHAND', 'LEFTHANDTHUMB2': 'LEFTHANDTHUMB1', 'LEFTINHANDRING': 'LEFTHAND',
               'LEFTHANDRING1': 'LEFTINHANDRING', 'RIGHTHANDINDEX1': 'RIGHTHAND'}
        names, parents = finger_rig(Skeleton(['LEFTHANDTHUMB1', 'LEFTHANDTHUMB2', 'LEFTHANDRING1', 'RIGHTHANDINDEX1'], rx2), self.body)
        self.assertEqual(names[36:], ['LEFTHANDTHUMB1', 'LEFTHANDTHUMB2', 'RIGHTHANDINDEX1'])
        self.assertEqual(parents[36:], [names.index('LEFTHAND'), 36, names.index('RIGHTHAND')])

    def test_the_finger_list_is_the_banks_rig(self):
        self.assertEqual(len(FINGERS), 34)
        self.assertEqual(FINGERS[:3], ('LEFTHANDTHUMB1', 'LEFTHANDTHUMB2', 'LEFTHANDTHUMB3'))
        self.assertEqual(FINGERS[-1], 'RIGHTHANDPINKY3')


if __name__ == '__main__':
    unittest.main()
