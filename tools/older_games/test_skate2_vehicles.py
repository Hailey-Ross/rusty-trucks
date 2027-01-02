import tempfile
import unittest
from collections import Counter
from pathlib import Path
from types import SimpleNamespace

from tools.older_games import skate2_vehicles as cars


def model(parent, built=True, recipe='car'):
    return {'parent': parent, 'recipe': recipe, 'glb': 'vehicles/car.glb' if built else None}


class Families(unittest.TestCase):
    def setUp(self):
        self.doc = {
            'models': {'vehicle_sedan01': model('vehicle_sedan'), 'vehicle_sedan02': model('vehicle_sedan'),
                       'vehicle_sedan03': model('vehicle_sedan', built=False), 'vehicle_van01': model('vehicle_van')},
            'entities': {'sedan': {'parent': 'vehicles', 'model': 'vehicle_sedan', 'recipe': None, 'spec': 'family'},
                         'van': {'parent': 'vehicles', 'model': 'vehicle_van', 'recipe': None, 'spec': 'van'},
                         'one': {'parent': 'vehicles', 'model': 'vehicle_van01', 'recipe': 'car', 'spec': 'van'}},
            'census': {'town': {'categories': [{'category': 'all', 'weight': 1., 'entities': ['sedan', 'van', 'one']}]}}}

    def test_a_family_opens_into_its_built_cars(self):
        doc = cars.families(self.doc)
        self.assertEqual(doc['entities']['sedan/vehicle_sedan02'],
                         {'parent': 'sedan', 'model': 'vehicle_sedan02', 'recipe': 'car', 'spec': 'family'})
        self.assertNotIn('sedan/vehicle_sedan03', doc['entities'])

    def test_every_entity_keeps_its_share(self):
        listed = cars.families(self.doc)['census']['town']['categories'][0]['entities']
        self.assertEqual(Counter(name.split('/')[0] for name in listed), {'sedan': 2, 'van': 2, 'one': 2})

    def test_the_cube_comes_back_as_a_strip(self):
        picture = SimpleNamespace(cube_faces=6, rgba=bytes(6 * 4 * 4), width=2, height=12)
        parser = SimpleNamespace(RX2File=lambda data: SimpleNamespace(parse=lambda: None, decode_textures=lambda: [picture]))
        self.assertEqual(cars.cube(parser, b'').shape, (12, 2, 4))

    def test_a_disc_without_cars_goes_on(self):
        with tempfile.TemporaryDirectory() as folder:
            said = []
            self.assertIsNone(cars.convert(folder, folder, folder, {}, [], [], said.append))
            self.assertIn('The traffic is left out', said[-1])


if __name__ == '__main__':
    unittest.main()
