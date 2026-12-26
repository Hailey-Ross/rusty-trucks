import unittest

from tools.asset_pipeline.challenge_hulls import key_textures


class KeyTextures(unittest.TestCase):
    def test_ids_map_to_the_hulls_bit_63_keys_and_unknown_ids_are_dropped(self):
        manifest = dict(textures={'0x8000673003e3870a': {}, '0xb4ae44e5e312a459': {}}, models=[dict(meshes=[
            dict(texture_id='0x0000673003e3870a', retail_texture_ids={'diffuse': '0x0000673003e3870a',
                                                                      'normal': '0x0000000000000001'}),
            dict(texture_id='0xb4ae44e5e312a459', retail_texture_ids={}),
            dict(texture_id='0x0000000000000002'),
        ])])
        used, missing = key_textures(manifest)
        meshes = manifest['models'][0]['meshes']
        self.assertEqual(len(used), 4)
        self.assertEqual(missing, ['0x0000000000000001', '0x0000000000000002'])
        self.assertEqual(meshes[0], dict(texture_id='0x8000673003e3870a',
                                         retail_texture_ids={'diffuse': '0x8000673003e3870a'}))
        self.assertEqual(meshes[1]['texture_id'], '0xb4ae44e5e312a459')
        self.assertIsNone(meshes[2]['texture_id'])


if __name__ == '__main__':
    unittest.main()
