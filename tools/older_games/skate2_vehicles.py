"""Skate 2's cars: private/living_world/{vehicles.json, vehicles/<recipe>.glb}.

Recipes, models and settings have Skate 3's formats, so living_world_vehicles.py does the work. Two things differ: an entity
names a family of models (`vehicle_sedan`) whose children are the cars, and the reflection cube is DXT1.
"""
import json
import struct
from math import lcm
from pathlib import Path

import numpy as np

from tools.asset_pipeline import living_world_vehicles as vehicles
from tools.owned_game import big as owned_big

from tools.older_games.big import open_big
from tools.older_games.skate2_core import swapped

ERRORS = (ValueError, KeyError, IndexError, RuntimeError, FileNotFoundError, StopIteration, struct.error)


def cube(parser, data):
    """The six faces as one strip, like living_world_vehicles.decode_cube()."""
    rx2 = parser.RX2File(data)
    rx2.parse()
    picture = next((t for t in rx2.decode_textures() if t.cube_faces == 6), None)
    if picture is None:
        raise ValueError('no cube in the texture')
    return np.frombuffer(picture.rgba, np.uint8).reshape(picture.height, picture.width, 4)


def families(doc):
    """Opens each entity whose model is a family into one entity per car (`sedan01/vehicle_sedan02`), in place. Every entity
    of a census category keeps its share. NOT CHECKED: that the game picks a family's cars evenly."""
    cars, members = doc['models'], {}
    for name, entity in list(doc['entities'].items()):
        own = [key for key, model in cars.items() if model['parent'] == entity['model'] and model['glb']]
        if not own:
            continue
        members[name] = [f'{name}/{key}' for key in own]
        for key, member in zip(own, members[name]):
            doc['entities'][member] = {**entity, 'parent': name, 'model': key, 'recipe': cars[key]['recipe']}
    for record in doc['census'].values():
        for category in record['categories']:
            groups = [members.get(name, [name]) for name in category['entities']]
            each = lcm(*map(len, groups)) if groups else 1
            category['entities'] = [name for group in groups for name in group * (each // len(group))]
    return doc


def convert(game_root, private, work, tables, rows, records, report):
    """`tables`: tables.json; `records`: the painted vehicle census records. A car that fails is left out alone. Returns
    vehicles.json, or None without cars."""
    output = Path(private) / 'living_world'
    try:
        report('Preparing the traffic')
        with swapped(owned_big, 'BigArchive', open_big), swapped(vehicles, 'decode_cube', cube):
            listed = vehicles.vehicle_manifest(Path(game_root))
            built = vehicles.export_models(Path(game_root), listed, output / 'vehicles', Path(work) / 'vehicles', report)
        listed['environments'] = built.pop('__environments__', {})
        for error in listed['errors']:
            report(f'A car is left out: {error}')
        for name, state in built.items():
            listed['recipes'][name]['glb'] = state
        doc = families(vehicles.vehicle_doc(tables, listed, records, rows))
    except ERRORS as error:
        report(f'The traffic is left out: {error}')
        return None
    (output / 'vehicles.json').write_text(json.dumps(doc, indent=1), encoding='utf-8')
    for problem in vehicles.validate(tables, doc, output):
        report(f'Traffic: {problem}')
    return doc
