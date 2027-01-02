"""The first Skate's sky and color by area, on small made-up data."""
import struct
import unittest
from types import SimpleNamespace
from unittest import mock

import numpy as np

from tools.asset_pipeline.vlt import hash64
from tools.older_games import skate1_grading as grading, skate1_materials as materials, skate1_sky as sky, skate2_painter as painter
from tools.older_games.skate2_grading import cube


def row(**fields):
    return {hash64(name): {'data': struct.pack('>4f', *v).hex()} for name, v in fields.items()}


def mesh(vertices, uvs, faces):
    return SimpleNamespace(vertices=np.array(vertices, float), uvs=np.array(uvs, float), faces=np.array(faces))


SQUARE = [[0, 1, 2], [0, 2, 3]]


class Sky(unittest.TestCase):
    def test_light_shows_as_the_games_color(self):
        shown = np.linspace(0, 1, 9)
        np.testing.assert_allclose(np.sqrt(sky.light_of(shown)), shown, atol=1e-9)
        self.assertEqual(sky.light_of(3.), 1)

    def test_fog_matches_the_games_formula(self):
        for near, taper, most, power in ((70, .001, .45, .7), (-10, .01, .6, 2)):
            fog = sky.fog_frame(row(fog_near_taper_max=(near, taper, most, power), fog_colour=(0, 1, .5, 1)))
            scale, offset, shape, _ = fog['ramp']
            for far in (0, 50, 75, 200, 900):
                game = min(min(max((far - near) * taper, 0), 1) ** power, most)
                engine = -fog['colour'][3] * min(max(far * scale + offset, 0), 1) ** shape
                self.assertAlmostEqual(game, engine, places=5)
            self.assertAlmostEqual(fog['colour'][1], most, places=5)

    def test_directions_follow_the_dome(self):
        wall = mesh([[-1, 1, 1], [1, 1, 1], [1, -1, 1], [-1, -1, 1]], [[0, 0], [1, 0], [1, 1], [0, 1]], SQUARE)
        looks = sky.directions(wall, wall.uvs, 9, 9)
        np.testing.assert_allclose(looks[4, 4], (0, 0, 1), atol=1e-9)
        self.assertGreater(looks[4, 8][0], .6)
        self.assertGreater(looks[0, 4][1], .6)

    def test_card_shows_only_where_it_is(self):
        card = mesh([[-1, 1, 5], [1, 1, 5], [1, -1, 5], [-1, -1, 5]], [[0, 0], [1, 0], [1, 1], [0, 1]], SQUARE)
        picture = np.full((4, 4, 4), 255, np.uint8)
        picture[:, :2, 3] = 0
        looks = np.array([[[.1, 0, 1], [-.15, 0, 1], [.5, 0, 1], [-.1, 0, -1]]], float)
        np.testing.assert_allclose(sky.card(looks, card, picture)[0, :, 0], (1, 0, 0, 0), atol=1e-9)

    def test_picture_is_brighter_toward_the_sun(self):
        looks = np.array([[[0, 0, 1], [0, 0, -1]]], float)
        picture, scale = sky.panorama(np.full((1, 2, 4), 128, np.uint8), looks, np.array([0, 0, 1.]), (3, .6, 1, 0), 1,
                                      np.zeros((1, 2, 3)))
        light = (picture[0, :, 0] / 255) ** 2 * scale
        np.testing.assert_allclose(np.sqrt(light), (128 / 255 * 1.6, 128 / 255), atol=.01)


class Shadow(unittest.TestCase):
    def test_color_is_half_the_setting_through_the_ramp(self):
        row = {'class': materials.SHADER_CLASS, 'key': 'default', 'fields': {
            'shadow_color': {'data': struct.pack('>4f', .5, 1, 1, 1).hex()}}}
        ramp = np.stack([np.arange(256)] * 3, 1).astype(np.uint8)
        with mock.patch('tools.asset_pipeline.vlt.convert', return_value={'collections': [row]}), \
                mock.patch.object(materials, 'light_ramp', return_value=ramp):
            self.assertEqual(materials.shadow_color('skater.vlt'), [round((64 / 255) ** 2, 5)] * 3)


class Grading(unittest.TestCase):
    def test_tile_order_uses_every_cell_once(self):
        place = grading.cells()
        self.assertEqual(len(np.unique(place)), 32 ** 3)
        # The first texel is (0, 0, 0), which the game reads for green 0, red 1, blue 0.
        self.assertEqual(place[0], 31)
        self.assertEqual(place[1], 31 + 32)

    def test_cube_is_red_fastest(self):
        place = grading.cells()
        raw = np.stack([place & 31, place >> 5 & 31, place >> 10], 1).astype(np.uint8).tobytes()
        out = np.frombuffer(cube(raw, place), np.uint8).reshape(32, 32, 32, 4)
        self.assertEqual(out[3, 7, 21].tolist(), [21, 7, 3, 255])

    def test_zones_name_the_painted_cube_and_fill_the_rest(self):
        layers = {painter.CUBE: [((0, 0, 16, 8), [(0, 0, 8, 8, 0x89), (8, 0, 12, 4, 0x87)])]}
        grid, index = grading.zones(layers, ['cc_financial', 'cc_oldtown'])
        self.assertEqual((grid['x0'], grid['z0'], grid['width'], grid['height']), (0, 0, 4, 2))
        self.assertEqual(index[0].tolist(), [1, 1, 0, 0])
        with self.assertRaises(ValueError):
            grading.zones({painter.CUBE: [((0, 0, 4, 4), [(0, 0, 4, 4, 0x8a)])]}, ['cc_financial'])

    def test_fill_leaves_an_empty_layer_alone(self):
        self.assertFalse(grading.fill(np.zeros((3, 3), np.uint16)).any())


if __name__ == '__main__':
    unittest.main()
