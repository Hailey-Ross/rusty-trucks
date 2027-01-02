"""The first Skate's jams and best trick contests as Skate 3's `contests` rows of private/challenges.json
(docs/hails-additions/65-other-skate-games.md, "Jams and best trick").

A jam round adds up every line, a best trick round keeps the best line that touched the round's spot. Needs the recorded
runs that skate1_paths wrote, because a round names the ones its riders may take.
"""
import json
import re
import struct
from pathlib import Path

from tools.asset_pipeline import challenges as shared
from tools.asset_pipeline.teleporters import parse_trigger
from tools.older_games import skate1_challenges as spots
from tools.older_games.skate1_death_races import CAREER, rivals, texts_of
from tools.older_games.skate1_films import items, leaves, mission_volumes, whole

field = shared._field
JAM, BEST_TRICK = 'jam_single', 'best_trick_single'
SECONDS, STARTS, PATHS = field('BestTrickRoundTimes'), field('BestTrickStartLocations'), field('RoundPaths')
REGIONS, REGION_COUNTS = field('BestTrickRegions'), field('BestTrickRegionNumber')
SPOTS, SPOT_COUNTS = field('BestTrickSpotVolumes'), field('BestTrickRoundSpotCounts')
PATH_NAMES = 50
# Skate 3's value: three seconds later the rider is put back.
WARNING = 2
RUN_NAME = re.compile(r'(?:_(?P<tag>[A-Za-z]+))?_(?P<index>\d+)$')


def run_ids(names, runs):
    """The ids of the named runs. A run's id ends in its group's letters and its number."""
    by_tail, found = {}, []
    for run in runs:
        tag = bytes.fromhex(run[10:28]).rstrip(b'\0').decode('latin-1')
        by_tail[tag, int(run[28:], 16)] = run
        by_tail.setdefault((tag.lower(), int(run[28:], 16)), run)
    for name in names:
        tail = RUN_NAME.search(name)
        if tail:
            tag, number = tail['tag'] or '', int(tail['index'])
            run = by_tail.get((tag, number)) or by_tail.get((tag.lower(), number))
            found += [f'id:{run}'] if run else []
    return found


def run_names(data, item):
    """The names in one `RoundPaths` item."""
    return [name for name in (data.text({'data': item[i:i + 8]}) for i in range(0, PATH_NAMES * 8, 8)) if name]


def rounds(data, fields, volumes, locators, runs, riders, best):
    def named(raw, what):
        _, label, instance = parse_trigger(bytes.fromhex(raw), data.binary)
        if instance not in volumes:
            raise ValueError(f'the {what} {label} is not in the city')
        return dict(name=volumes[instance]['name'], id='%016x' % instance, volume=volumes[instance])

    def shared_out(name, counts, total, what):
        """Each round's part of a list that holds all rounds one after the other."""
        every, parts = items(fields, name), []
        for count in (int(c, 16) for c in items(fields, counts)):
            parts.append([named(raw, what) for raw in every[:count]])
            every = every[count:]
        if len(parts) < total:
            raise ValueError(f'{len(parts)} of {total} rounds name their {what}')
        return parts

    times = [int(t, 16) for t in items(fields, SECONDS)]
    places = [data.text({'data': raw[:8]}) for raw in items(fields, STARTS)]
    if not times or len(places) < len(times):
        raise ValueError(f'{len(places)} starts for {len(times)} rounds')
    regions = shared_out(REGIONS, REGION_COUNTS, len(times), 'area')
    touched = shared_out(SPOTS, SPOT_COUNTS, len(times), 'spot') if best else [[] for _ in times]
    out = []
    for n, (seconds, place) in enumerate(zip(times, places)):
        if place not in locators:
            raise ValueError(f'the start {place or "(none)"} is not on the disc')
        if len(touched[n]) > 1:
            raise ValueError(f'round {n + 1} needs {len(touched[n])} spots in one line')
        raw = items(fields, PATHS)
        wanted = run_names(data, raw[n]) if n < len(raw) else []
        ids = run_ids(wanted, runs)
        places_at = spots.places(locators, place, riders + 1)
        out.append(dict(
            key=f'round_{n + 1}', variant=0, run_type=0, round_time=seconds, cumulative=not best, start=place, start_matrix=places_at[0],
            start_slots=places_at, spot_volume_shapes=touched[n],
            boundary_volume=regions[n][0] if regions[n] else None, more_boundaries=regions[n][1:],
            speech=dict(out_of_bounds_warning_time=WARNING),
            ai_paths=dict(names=ids, all_paths=not ids, param=0), unknown_runs=len(wanted) - len(ids)))
    return out


def contest(data, key, locators, volumes, runs, map_name, texts):
    fields = data.fields(shared.CHALLENGES_CLASS, key)
    against = rivals(data, fields)
    best = BEST_TRICK in [up['key'] for up in data.chain(shared.CHALLENGES_CLASS, key)]
    found = rounds(data, fields, volumes, locators, runs, len(against), best)
    area, _, _ = parse_trigger(bytes.fromhex(items(fields, REGIONS)[0]), data.binary)
    where = data.text(shared.location_field(fields))
    if where not in locators:
        raise ValueError(f'the location {where or "(none)"} is not on the disc')
    title = (fields.get(shared.TITLE) or {}).get('data')
    return dict(
        id=key, family='contests', source='disc', map=map_name, district=area, title_id=title, title=texts.get(title),
        description_id=(fields.get(shared.DESCRIPTION) or {}).get('data') or None,
        challenge_type=shared._u32(fields.get(shared.CHALLENGE_TYPE)), location=dict(locator=where, matrix=locators[where]),
        discovery_radius=None, sign_up_radius=shared.radius(fields, shared.SIGN_UP_RADIUS) or 3.0, demo=False,
        competitors=against, rounds=found, return_to_area='ID_COMMON_MISSION_LEFT_AREA_WARNING')


def contests(data, locators, volumes, runs, map_name, texts=None):
    """(the rows that decode, {id: why} of the others). `runs` is {challenge id: its recorded runs' ids}."""
    found, failed = [], {}
    for key in [*leaves(data, JAM), *leaves(data, BEST_TRICK)]:
        if not CAREER.match(key):
            continue
        try:
            found.append(contest(data, key, locators, volumes.get(key.lower(), {}), runs.get(key.lower(), ()), map_name, texts or {}))
        except (ValueError, KeyError) as error:
            failed[key] = str(error)
    return found, failed


def convert(game_root, assets, map_name, report=print):
    """Adds the contests to the private/challenges.json that skate1_challenges.convert wrote."""
    private = Path(assets) / 'private'
    index = json.loads((private / 'living_world/challenge_paths/index.json').read_text(encoding='utf-8'))['districts']
    path = private / 'challenges.json'
    file = json.loads(path.read_text(encoding='utf-8'))
    found, failed = contests(spots.read_challenges(game_root), spots.read_locators(game_root),
                             mission_volumes(game_root, spots.read_volumes(game_root)),
                             {name[3:]: list(row['paths']) for name, row in index.items()}, map_name, texts_of(private))
    for key, why in failed.items():
        report(f'Contest {key} is left out: {why}')
    for row in found:
        lost = sum(r['unknown_runs'] for r in row['rounds'])
        if lost:
            report(f"Contest {row['id']}: {lost} of its recorded runs are not on the disc")
    file['contests'] = found
    path.write_text(json.dumps(file, indent=1), encoding='utf-8')
    report(f'{len(found)} of {len(found) + len(failed)} contests converted')
    return found
