"""The first Skate's people: private/living_world/{tables.json, census.json, <map>.census.bin, models.json, models/},
their animations and their behavior graphs, in the forms living_world.py writes for Skate 3.

Everything keeps the disc's own names (`district_park01_peds_census`, `Business_man_02`, `FEM_WNDR_WALK_N_0_CYC`), so a
mod can change one record. A name nobody knows stays `Hash_` and its key.
"""
import json
import shutil
import struct
import sys
from pathlib import Path

import numpy as np

from tools.asset_pipeline import install as engine, living_world, living_world_anim, vlt
from tools.asset_pipeline.retail_character import ABIN
from tools.asset_pipeline.setup_state import atomic_json

from . import roads, skate1_core, skate1_graphs, skate1_people_models as models, skate1_vehicles, skate2_painter as painter
from .big import open_big
from .skate2_core import swapped

ERRORS = models.ERRORS
ANIMATIONS, BANK = 'data/anim/pedestriansDB.abin', 'data/anim/PedestrianSkeletonPres.abin'
# The behavior graphs the entities name.
GRAPHS = ('livingworldentities/pedestrian/Pedestrian', 'Security')

# Names the vault only holds the hashes of.
NAMES = tuple("""
actortracker_spectator adult_female adult_female01 adult_female02 adult_male adult_male01 adult_male02
area_financial_library_peds_census area_financial_mainroad_vehicles area_suburbs_shingo_route business_female
business_female01 business_male business_male01 business_man business_man01 business_man02 business_man03
business_man04 business_woman business_woman01 business_woman02 business_woman03 business_woman04 commercial01
deran_chung district_financial01_peds district_financial01_peds_census district_financial01_vehicles
district_financial01_vehicles_census district_oldtown01_peds district_oldtown01_peds_census
district_oldtown01_vehicles district_oldtown01_vehicles_census district_outskirts01_peds
district_outskirts01_peds_census district_outskirts01_vehicles district_outskirts01_vehicles_census
district_park01_peds_census district_suburbs01_peds district_suburbs01_peds_census district_suburbs01_vehicles
district_suburbs01_vehicles_census district_urbanres01_peds district_urbanres01_peds_census
district_urbanres01_vehicles district_urbanres01_vehicles_census driver_fast driver_normal driver_reckless family01 family02
family03 family04 family05 gathering_01 granny granny01 ip_joel jock jock01 marquee mike_photographer no_peds
noheadtracking ped_class_adult ped_class_business ped_class_granny ped_class_jock ped_class_security
ped_class_teenager pedestrians photographer photographer2 photographer_mike prop_area_lock01 props regular
security01 security_guard security_guard01 sports01 sports02 suburbs_jam taxi_minivan01 taxi_sedan01 teen_female
teen_male teenage_female teenage_female01 teenage_female02 teenage_male teenage_male01 teenage_male02
test_high_density_peds_census test_low_density_peds_census test_med_density_peds_census test_zero_peds_census
trafficlights truck01 truck02 vehicle_class_commercial vehicle_class_family vehicle_class_sports
vehicle_class_taxi_minivan vehicle_class_taxi_sedan vehicle_class_truck vehicle_minivan vehicle_sedan01
vehicle_sedan02 vehicle_suv vehicle_taxi vehicle_taxi_minivan vehicles waypoint_lookat waypoint_particle_flashes_e
waypoint_particle_flashes_n waypoint_particle_flashes_s waypoint_particle_flashes_w waypoint_particle_leaves
vehicle_honda_fit vehicle_pickup vehicle_pizza_car vehicle_sedan03 vehicle_sports_car01 vehicle_sports_car02
waypoint_particle_steam waypoint_patrol waypoint_sit waypoint_spectator xgames_spectators young_female young_male
""".split())

# The names the game's own key table (default.xex) gives the region words of the two census layers.
LAYERS = {'livingworld_npc_census': 2, 'livingworld_vehicle_census': 3}
REGIONS = {
    0x05: 'district_financial01_peds_census', 0x1A: 'district_outskirts01_peds_census',
    0x1C: 'district_oldtown01_peds_census', 0x1E: 'district_suburbs01_peds_census',
    0x20: 'district_urbanres01_peds_census', 0x22: 'area_financial_library_peds_census',
    0x23: 'test_high_density_peds_census', 0x24: 'test_med_density_peds_census', 0x25: 'test_low_density_peds_census',
    0x26: 'test_zero_peds_census', 0x91: 'no_peds', 0x98: 'district_park01_peds_census',
    0x15: 'district_financial01_vehicles_census', 0x1B: 'district_outskirts01_vehicles_census',
    0x1D: 'district_oldtown01_vehicles_census', 0x1F: 'district_suburbs01_vehicles_census',
    0x21: 'district_urbanres01_vehicles_census'}

# The places security guards protect and the buffers around them: the painter's layer and its region words.
GUARD_LAYER, GUARD_INDEX = 'livingworld_security_guard_areas', 6
GUARD_REGIONS = {0x27: 'NoSkateZone_Area', 0x30: 'NoSkateZone_Buffer', 0x93: 'HighAlert_Area', 0x94: 'HighAlert_Buffer'}
GUARD_CELL = 2.0  # the painter's finest leaf

# A census record has an entry for people and one for vehicles; the engine reads one.
PEOPLE_ENTRY, VEHICLE_ENTRY = 'Hash_EE1FB7540BB13060', 'Hash_3107ABED83835EBF'
# How far from the player an entity appears (from, to) and goes.
DISTANCES = {'spawn_inner': 'Hash_961C45C1F1B46910', 'spawn_outer': 'Hash_9BDECB671F5D341E',
             'cull': 'Hash_D24A04C1DC39B37C'}
FIELD_NAMES = {**living_world.FIELD_NAMES, 'livingworld_entities': {
    **living_world.FIELD_NAMES['livingworld_entities'], 'Hash_7DFFA6187E2DE132': 'model'}}
STRUCTS = {
    **living_world.STRUCTS,
    'Sk8::LivingWorld::tLocomotionSpeedIntentMapping': (('threshold', 'f', 0), *((f'name_{i}', 'I', 4 + 4 * i)
                                                                               for i in range(6))),
    'Anim::tAnimClipBlock': (('into', 'I', 0), ('cycle', 'I', 4), ('out', 'I', 8)),
    'Anim::tAnimTransitionInfo': (('anim', 'I', 0), ('f32_4', 'f', 4), ('f32_8', 'f', 8), ('f32_12', 'f', 12)),
}
# The speed rows' states in the engine's words: (state, gait). It has one run between slow and fast.
STATES = {'Idle': ('Idle', None), 'Walk': ('Walk', None), 'BriskWalk': ('Walk', 'Brisk'), 'Flee': ('ChaseRun', None),
          'RunSlow': ('ChaseRun', 'Slow'), 'RunMed': ('ChaseRun', None), 'Run': ('ChaseRun', None),
          'RunFast': ('ChaseRun', 'Fast')}
TURNS = [f'{side}{angle}' for side in 'LR' for angle in (45, 90, 135, 180)]
# The engine's name of an animation: the first Skate's name for it.
RENAMED = {f'WalkTurn{turn}': f'WalkTurn{turn}Info' for turn in TURNS}
RUN = {'FwdChaseRunCyc': 'FwdRunCyc', 'FwdChaseRunSlowCyc': 'FwdRunSlowCyc', 'FwdChaseRunFastCyc': 'FwdRunFastCyc',
       **{f'ChaseRunTurn{turn}': f'RunTurn{turn}' for turn in TURNS}}
# People who flee have their own run, and rest from it in their own way.
FLEE = {'FwdChaseRunCyc': 'FwdFleeCyc', 'Stand2ChaseRun': 'FleeFromAlertIdle',
        **{f'ChaseRunTurn{turn}': f'FleeTurn{turn}' for turn in TURNS},
        **{f'ChaseTired{end}': f'FleeTired{end}' for end in ('Into', 'Cyc', 'Out')}}


def key(name):
    return f'Hash_{vlt.hash64(name):016X}'


def collections(game_root):
    names = (engine.TOOLS / 'asset_pipeline/names.txt').read_text(encoding='utf-8').splitlines()
    vault = Path(game_root) / 'data/db/skater'
    return vlt.convert(vault, vault, [*names, *skate1_core.NAMES, *NAMES, *living_world.TABLE_CLASSES,
                                      *STRUCTS])['collections']


def named(value, texts):
    """The clip names in place of the offsets of an animation struct."""
    if isinstance(value, list):
        return [named(item, texts) for item in value]
    if isinstance(value, dict):
        if 'anim' in value:
            name = living_world_anim.string_at(texts, value['anim'])
            return {**value, 'anim_name': name} if name else value
        if 'cycle' in value:
            return {part: living_world_anim.string_at(texts, at) for part, at in value.items()}
    return value


def speed_rows(rows, texts):
    out = []
    for row in rows:
        words = [living_world_anim.string_at(texts, row[f'name_{i}']) for i in range(6)]
        if words[0] not in STATES:
            raise ValueError(f'speed row with the state {words[0]!r}')
        state, tier = STATES[words[0]]
        out.append({'threshold': row['threshold'], 'state': state, 'tier': tier,
                    'turn_from': [word for word in words[1:] if word], 'disc_state': words[0]})
    return out


def animations(fields, texts):
    """One animation set with the names the engine looks up added."""
    fields = {name: named(value, texts) for name, value in fields.items()}
    if living_world_anim.SPEED_ROWS_FIELD in fields:
        fields['speed_rows'] = speed_rows(fields[living_world_anim.SPEED_ROWS_FIELD], texts)
    flees = any(row['disc_state'] == 'Flee' for row in fields.get('speed_rows', ()))
    added = {key(name): fields[key(disc)] for name, disc in {**RENAMED, **RUN, **(FLEE if flees else {})}.items()
             if key(disc) in fields}
    return {**fields, **added}


def tables(rows, texts, recipes):
    """tables.json. `recipes` are the recipes with a model; a person without one is never picked."""
    with swapped(living_world, 'STRUCTS', STRUCTS), swapped(living_world, 'FIELD_NAMES', FIELD_NAMES):
        doc = living_world.tables(rows)
    classes = doc['classes']
    for name, row in classes['livingworld_census'].items():
        vehicles = name == 'vehicles' or name.endswith('vehicles_census')
        entry = row['fields'].get(VEHICLE_ENTRY if vehicles else PEOPLE_ENTRY)
        if entry:
            row['fields']['entry'] = entry
    # The disc has no table of distances: each kind's entities hold them, and the speed changes nothing.
    for kind in ('pedestrians', 'vehicles'):
        fields = classes['livingworld_entities'].get(kind, {}).get('fields', {})
        if all(field in fields for field in DISTANCES.values()):
            circle = {name: fields[field] for name, field in DISTANCES.items()}
            circle |= {'forward_offset': 0.0, 'speed_kmh': 0.0}
            classes['livingworld_census_ranges'][kind] = {
                'parent': None, 'fields': {'circle_slow': circle, 'circle_fast': dict(circle)}}
    for row in classes['livingworld_entity_animation'].values():
        row['fields'] = animations(row['fields'], texts)
    ready, people = {name.lower(): name for name in recipes}, classes['livingworld_models']
    for name, row in people.items():
        recipe = row['fields'].get('recipe')
        if recipe and 'vehicles' not in ancestry(people, name):
            if recipe.lower() in ready:
                row['fields']['recipe'] = ready[recipe.lower()]
            else:
                row['fields']['missing_recipe'] = row['fields'].pop('recipe')
    return doc


def ancestry(records, name):
    seen = []
    while name in records and name not in seen:
        seen.append(name)
        name = records[name]['parent']
    return seen


def census(layers, records, report):
    """The painted areas as living_world.write_census_grid() takes them."""
    cell = living_world.CENSUS_CELL
    x0, z0, grids = painter.raster(layers, tuple(LAYERS.values()), cell)
    names, out = [], {}
    for layer, number in LAYERS.items():
        grid = grids[number]
        cells = np.zeros(grid.shape, '<u2')
        for word in np.unique(grid).tolist():
            name = REGIONS.get(word)
            if not word:
                continue
            if name not in records:
                report(f'Area {word:#x} of {layer} has no census record and stays empty')
                continue
            names.append(name)
            cells[grid == word] = len(names)
        out[layer] = cells.tobytes()
    height, width = grids[LAYERS['livingworld_npc_census']].shape
    return {'cell': cell, 'origin': [x0, z0], 'size': [width, height], 'names': names, 'layers': out}


def guard_areas(layers):
    """<map>.guards.bin, a census grid of the guards' places, or None where none are painted."""
    if not layers.get(GUARD_INDEX):
        return None
    x0, z0, grids = painter.raster(layers, (GUARD_INDEX,), GUARD_CELL)
    grid, names = grids[GUARD_INDEX], list(GUARD_REGIONS.values())
    cells = np.zeros(grid.shape, '<u2')
    for number, word in enumerate(GUARD_REGIONS, 1):
        cells[grid == word] = number
    with swapped(living_world, 'CENSUS_LAYERS', (GUARD_LAYER,)):
        return living_world.write_census_grid({
            'cell': GUARD_CELL, 'origin': [x0, z0], 'size': [grid.shape[1], grid.shape[0]], 'names': names,
            'layers': {GUARD_LAYER: cells.tobytes()}})


def guard_routes(stream):
    """<map>.guards.json: the points of every waypoint group the disc calls a guard's (`HP_SG01`), by its first name."""
    models_ = (data for data in stream if data[:7] == b'\x89RW4xb2')
    groups = [group for data in models_ for blob in living_world.arena_objects(data, living_world.WAYPOINTDATA)
              for group in living_world.parse_waypoints(blob, {})]
    routes = {g['waypoints'][0]['locator']: [w['position'] for w in g['waypoints']]
              for g in groups if g['waypoints'] and '_SG' in g['waypoints'][0]['locator']}
    return {'version': 1, 'routes': routes}


def arenas(game_root):
    """The data of the city's simulation stream."""
    from .skate2_map import MAP_TOOLS
    if str(MAP_TOOLS) not in sys.path:
        sys.path.insert(0, str(MAP_TOOLS))
    from . import skate1_grading
    return list(skate1_grading.arenas(game_root))


def bones(bank):
    """The names of an animation bank's bones."""
    rig = ABIN.AbinFile(bank).hierarchy
    at, count = rig.skel_base, len(rig.parents)
    at += 8 + 8 * count + 36 * len(rig.parts)
    return [''.join(ABIN._decode6(word) for word in struct.unpack_from('>5I', bank, at + 20 * i)).rstrip('\0')
            for i in range(count)]


def graphs(archive, stock, report):
    read = skate1_graphs.reader(archive)
    for name in GRAPHS:
        try:
            data = skate1_graphs.compile_graph(read, f'{name}.xml')
        except ERRORS as error:
            report(f'The state graph {name} is left out: {error}')
            continue
        target = stock / f'{skate1_graphs.ROOT}{name}.stategraph'
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)


def convert(game_root, assets, work, map_name, report):
    """Returns the problems living_world.validate() finds. A person the disc has no model for is left out; without the
    tables or the animations the city stays empty."""
    try:
        return _convert(game_root, assets, work, map_name, report)
    except ERRORS as error:
        report(f'The people are left out: {error}')
        return [str(error)]


def _convert(game_root, assets, work, map_name, report):
    game_root, work, private = Path(game_root), Path(work), Path(assets) / 'private'
    output, stock = private / 'living_world', private / 'stock'
    report('Preparing the people of the city')
    output.mkdir(parents=True, exist_ok=True)
    archive = open_big(game_root / 'data/big/anim.big')
    bank = archive.read({e.path.lower(): e for e in archive.entries}[ANIMATIONS.lower()])
    (stock / BANK).parent.mkdir(parents=True, exist_ok=True)
    (stock / BANK).write_bytes(bank)
    graphs(open_big(game_root / 'data/big/miscload.big'), stock, report)

    big = open_big(game_root / models.ARCHIVE)
    listed = models.manifest(big)
    for name, error in listed['errors'].items():
        report(f'{name} is left out: {error}')
    built = models.convert(big, listed, output / 'models', work / 'people', {b.lower() for b in bones(bank)}, report)
    for name, state in built.items():
        listed['recipes'][name]['glb'] = state
    atomic_json(output / 'models.json', listed)
    shutil.rmtree(work / 'people', ignore_errors=True)

    texts = (game_root / 'data/db/skater.bin').read_bytes()
    settings = collections(game_root)
    doc = tables(settings, texts, [name for name, state in built.items() if state['status'] == 'ready'])
    from . import skate1_speech
    skate1_speech.give_voices(doc, settings)
    atomic_json(output / 'tables.json', doc)

    stream = arenas(game_root)
    roads.write(stream, private, map_name, report)
    layers = painter.decode(stream)
    guarded = guard_areas(layers)
    if guarded:
        (output / f'{map_name}.guards.bin').write_bytes(guarded)
    atomic_json(output / f'{map_name}.guards.json', guard_routes(stream))
    grid = census(layers, doc['classes']['livingworld_census'], report)
    file = f'{map_name}.census.bin'
    (output / file).write_bytes(living_world.write_census_grid(grid))
    people = [name for name in grid['names'] if 'vehicles' not in name]
    atomic_json(output / 'census.json', {'version': living_world.VERSION, 'districts': {map_name: {
        'file': file, 'origin': grid['origin'], 'size': grid['size'], 'names': grid['names'], 'npc_records': people,
        'vehicle_records': [name for name in grid['names'] if name not in people]}}})
    skate1_vehicles.convert(game_root, private, work, doc, settings, [n for n in grid['names'] if n not in people], report)
    problems = living_world.validate(private)
    for problem in problems:
        report(f'People: {problem}')
    return problems
