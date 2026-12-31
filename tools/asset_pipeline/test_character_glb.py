import struct
import unittest

from tools.asset_pipeline.character_glb import FACE, FINGERS, REPARENTED, face_rig, finger_rig
from tools.asset_pipeline.retail_character import ABIN, RX2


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


class FaceRigTest(unittest.TestCase):
    body = [-1] + [0] * 35

    @staticmethod
    def part(*bones):
        index = {name: i for i, (name, _) in enumerate(bones)}
        return ('Slot', 'part.rx2', [{'index': i, 'name': name, 'parent': index.get(parent, -1)}
                                     for i, (name, parent) in enumerate(bones)], [])

    def rig(self, *parts, bind=None):
        skeleton = Skeleton(bind or [name.upper() for p in parts for name in (b['name'] for b in p[2])], {})
        skeleton.models = list(parts)
        return face_rig(skeleton, *finger_rig(skeleton, self.body))

    def test_parts_without_a_face_keep_the_rig(self):
        names, parents = self.rig(self.part(('Head', None)), bind=['HEAD', 'JAW'])
        self.assertEqual((names, parents), finger_rig(Skeleton([], {}), self.body))

    def test_face_bones_follow_their_own_parents(self):
        names, parents = self.rig(
            self.part(('LeftEye', None), ('LeftCheek', None)),
            self.part(('Head', None), ('Face', 'Head'), ('Jaw', 'Face'), ('LeftEye', 'Face'), ('Hat', 'Face')))
        self.assertEqual(names[36:], ['FACE', 'JAW', 'LEFTCHEEK', 'LEFTEYE'])
        self.assertEqual([names[p] for p in parents[36:]], ['HEAD', 'FACE', 'HEAD', 'FACE'])

    def test_a_bone_without_a_bind_or_a_known_parent_is_left_out(self):
        names, _ = self.rig(self.part(('Head', None), ('Hat', 'Head'), ('Jaw', 'Hat'), ('Chin', 'Head')), bind=['HEAD', 'JAW'])
        self.assertEqual(len(names), 36)

    def test_the_face_list_is_parents_first_and_unique(self):
        self.assertEqual((len(FACE), len(set(FACE))), (33, 33))
        self.assertLess(FACE.index('OFFSET_CHIN'), FACE.index('CHIN'))


if __name__ == '__main__':
    unittest.main()


class ParticleIndexTest(unittest.TestCase):
    def test_the_position_w_is_kept_as_the_cloth_particle(self):
        element = {'usage_name': 'POSITION', 'usage_index': 0, 'format_name': 'SHORT4', 'offset': 0}
        data = struct.pack('>4h', 1, 2, 3, 7) + struct.pack('>4h', 4, 5, 6, 0)
        out = RX2._decode_vertices(data, 0, 2, {'stride': 8, 'elements': [element]})
        self.assertEqual(out['position_w'], [7, 0])
        self.assertEqual(len(out['positions']), 2)
