import unittest

from tools.asset_pipeline.customiser_lighting import dirt_channel


class DirtChannel(unittest.TestCase):
    def test_programs_with_a_dirt_picture(self):
        for effect in ('cac_cloth', 'cac_cloth_ropa', 'cacstamp_cloth', 'cacstamp_cloth_ropa', 'cacstamp_skin'):
            self.assertEqual(dirt_channel(effect), 'decal2')
        self.assertEqual(dirt_channel('cac_face'), 'decal')

    def test_programs_without_one(self):
        for effect in ('cacstamp_shift', 'cac_hair', 'cac_alpha', 'defaultcharacter', 'character_skin', None):
            self.assertIsNone(dirt_channel(effect))


if __name__ == '__main__':
    unittest.main()
