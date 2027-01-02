"""Skate 2's people: private/living_world/{tables.json, census.json, <map>.census.bin, models.json, models/, waypoints.json},
their animations and their behavior graphs.

Recipes, models, tables, animations and graphs have Skate 3's formats, so living_world.py and its siblings do the work.
Exchanged here: the archives, the one vault, and the painted areas, which carry numbers instead of names. Everything
keeps the disc's own names (`district_soho01_peds_census`, `male_bum_1`), so a mod can change one record.
"""
import shutil
import struct
import sys
import tempfile
from pathlib import Path

import numpy as np

from tools.asset_pipeline import install as engine, living_world, living_world_anim, living_world_models, vlt
from tools.asset_pipeline.setup_state import atomic_json
from tools.owned_game import big as owned_big

from tools.older_games import roads, skate2_painter as painter, skate2_vehicles
from tools.older_games.big import open_big
from tools.older_games.skate2_core import swapped
from tools.older_games.skate2_people_names import NAMES

MODELS, VAULT = 'data/content/livingworld.big', 'data/db/db.big'
# The archives with the animations and the behavior graphs, and what the people use of each.
STOCK = (('data/big/anim.big', ('data/anim/pedestrian',)),
         ('data/big/miscload.big', ('data/state/livingworldentities/', 'data/livingworld/plugindescriptor/')))
# What a missing or odd file raises. A full disk is not among them and stops setup.
ERRORS = (ValueError, KeyError, IndexError, RuntimeError, FileNotFoundError, StopIteration, struct.error)

# The two census layers, and the names the game's own table (0x820882B0 in the disc's program) gives their region words.
# `district_park01_vehicles_census` has no record in the vault, which has `district_parks01_vehicles_census`.
LAYERS = {'livingworld_npc_census': 2, 'livingworld_vehicle_census': 3}
REGIONS = {
    0x05: 'district_waterfront01_peds_census', 0x1C: 'district_oldtown01_peds_census',
    0x20: 'district_urbanres01_peds_census', 0x9E: 'district_artdeco01_peds_census',
    0x9F: 'district_soho01_peds_census', 0xA0: 'district_projects01_peds_census',
    0xA1: 'district_svmountain01_peds_census', 0xA5: 'district_park01_peds_census',
    0xF8: 'district_alleys01_peds_census', 0x161: 'district_school01_peds_census',
    0x162: 'district_svmountain02_peds_census',
    0xA8: 'district_artdeco01_vehicles_census', 0xA9: 'district_svmountain01_vehicles_census',
    0xCD: 'district_soho01_vehicles_census', 0xCE: 'district_projects01_vehicles_census',
    0xCF: 'district_park01_vehicles_census', 0xD0: 'district_waterfront01_vehicles_census',
    0xF5: 'district_oldtown02_vehicles_census', 0xF7: 'district_urbanres01_vehicles_census'}


def vault(game_root, work):
    """(the collections, the texts their animation names point into)."""
    archive = open_big(Path(game_root) / VAULT)
    archive.extract_entries([e for e in archive.entries if Path(e.path).stem.lower() == 'skater'], work)
    stem = Path(work) / 'data/db/skater'
    names = (engine.TOOLS / 'asset_pipeline/names.txt').read_text(encoding='utf-8').splitlines()
    # `Model` is a field: living_world.py knows it by its name.
    rows = vlt.convert(stem, stem, [*names, 'Model', *NAMES, *living_world.TABLE_CLASSES, *living_world.STRUCTS])['collections']
    return rows, stem.with_suffix('.bin').read_bytes()


def stock_files(game_root, stock):
    """The animation banks and behavior graphs the game settings step has not written already."""
    for name, folders in STOCK:
        archive = open_big(Path(game_root) / name)
        archive.extract_entries([e for e in archive.entries if e.path.lower().startswith(folders)
                                 and not (stock / e.path).is_file()], stock)


def models(game_root, output, work, collections, report):
    """models.json and a GLB per person and prop; one that fails is left out alone."""
    with swapped(owned_big, 'BigArchive', open_big):
        listed = living_world.model_manifest(Path(game_root))
        for error in listed['errors']:
            report(f'A person is left out: {error}')
        built = living_world_models.export_models(Path(game_root), listed, output / 'models', work, report, collections)
    for name, state in built.items():
        listed['recipes'][name]['glb'] = state
    return listed


def tables(rows, texts, ready):
    """tables.json. `ready`: the recipes with a model; a person without one is never picked."""
    doc = living_world.tables(rows)
    living_world_anim.resolve_anim_names(doc, texts)
    for name, row in doc['classes']['livingworld_models'].items():
        recipe = row['fields'].get('recipe')
        # Other categories' models are not in the people's list.
        if recipe and not row['fields'].get('category') and recipe not in ready:
            row['fields']['missing_recipe'] = row['fields'].pop('recipe')
    return doc


def simulation(game_root, work):
    """The assets of the city's Sim stream."""
    from tools.older_games.skate2_map import DISTRICT, MAP_TOOLS
    if str(MAP_TOOLS) not in sys.path:
        sys.path.insert(0, str(MAP_TOOLS))
    from skate3_streams import load_district_stream
    world = open_big(next(Path(game_root).rglob('worldbam.big')))
    with tempfile.TemporaryDirectory(prefix='sim-', dir=work) as folder:
        for entry in world.entries:
            name = Path(entry.path).name
            if name == f'{DISTRICT}_Sim.xst' or name.startswith('cSim_'):
                (Path(folder) / name).write_bytes(world.read(entry))
        return [(asset.record.asset_id, asset.data) for asset in load_district_stream(Path(folder), 'Sim', DISTRICT)]


def census(layers, records, regions, report):
    """The painted areas as living_world.write_census_grid() takes them. `regions`: region word to census record."""
    x0, z0, grids = painter.raster(layers, tuple(LAYERS.values()), living_world.CENSUS_CELL)
    names, out = [], {}
    for layer, number in LAYERS.items():
        cells = np.zeros(grids[number].shape, '<u2')
        for word in filter(None, np.unique(grids[number]).tolist()):
            name = regions.get(word)
            if name not in records:
                report(f'Area {name or hex(word)} of {layer} has no census record and stays empty')
                continue
            if name not in names:
                names.append(name)
            cells[grids[number] == word] = names.index(name) + 1
        out[layer] = cells.tobytes()
    height, width = grids[number].shape
    return {'cell': living_world.CENSUS_CELL, 'origin': [x0, z0], 'size': [width, height], 'names': names, 'layers': out}


def write_census(grid, output, map_name):
    """<map>.census.bin and census.json."""
    file = f'{map_name}.census.bin'
    (output / file).write_bytes(living_world.write_census_grid(grid))
    painted = {layer: [grid['names'][i - 1] for i in np.unique(np.frombuffer(cells, '<u2')).tolist() if i]
               for layer, cells in grid['layers'].items()}
    people, vehicles = (painted[layer] for layer in LAYERS)
    atomic_json(output / 'census.json', {
        'version': living_world.VERSION, 'cell': grid['cell'], 'layers': list(LAYERS), 'districts': {map_name: {
            'file': file, 'origin': grid['origin'], 'size': grid['size'], 'names': grid['names'],
            'npc_records': people, 'vehicle_records': vehicles}}})


def waypoints(assets, report):
    """The placed benches, machines and gathering spots, as waypoints.json lists them for one map."""
    types = {vlt.hash64(name): name for name in (*living_world.WAYPOINT_TYPES, 'waypoint_particle_leaves', *NAMES)
             if name.startswith('waypoint_')}
    found = {}
    for asset_id, data in assets:
        try:
            for blob in living_world.arena_objects(data, living_world.WAYPOINTDATA):
                for group in living_world.parse_waypoints(blob, types):
                    found.setdefault(group['id'], {'tile': f'{asset_id:016X}', **group})
        except ERRORS as error:
            report(f'The waypoints of {asset_id:016X} are left out: {error}')
    return list(found.values())


def convert(game_root, assets, work, map_name, report):
    """Returns the problems living_world.validate() finds. Without the tables the city stays empty."""
    try:
        return _convert(Path(game_root), Path(assets) / 'private', Path(work) / 'people', map_name, report)
    except ERRORS as error:
        report(f'The people are left out: {error}')
        return [str(error)]
    finally:
        shutil.rmtree(Path(work) / 'people', ignore_errors=True)


def _convert(game_root, private, work, map_name, report):
    report('Preparing the people of the city')
    output = private / 'living_world'
    output.mkdir(parents=True, exist_ok=True)
    work.mkdir(parents=True, exist_ok=True)
    stock_files(game_root, private / 'stock')
    rows, texts = vault(game_root, work)
    listed = models(game_root, output, work / 'models', rows, report)
    atomic_json(output / 'models.json', listed)
    doc = tables(rows, texts, {name for name, recipe in listed['recipes'].items() if recipe['glb']['status'] == 'ready'})
    atomic_json(output / 'tables.json', doc)
    try:
        stream = simulation(game_root, work)
        atomic_json(output / 'waypoints.json', {'version': living_world.VERSION,
                                               'districts': {map_name: waypoints(stream, report)}})
        roads.write([data for _, data in stream], private, map_name, report)
        layers = painter.decode(data for _, data in stream)
        grid = census(layers, doc['classes']['livingworld_census'], REGIONS, report)
        write_census(grid, output, map_name)
        skate2_vehicles.convert(game_root, private, work, doc, rows, [n for n in grid['names'] if 'vehicles' in n], report)
    except ERRORS as error:
        report(f'No area of the city has people: {error}')
    problems = living_world.validate(private)
    for problem in problems:
        report(f'People: {problem}')
    return problems
