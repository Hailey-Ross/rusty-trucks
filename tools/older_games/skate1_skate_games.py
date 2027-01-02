"""The first Skate's games of S.K.A.T.E. as the `skate_games` rows of private/challenges.json
(docs/hails-additions/65-other-skate-games.md, "Games of S.K.A.T.E.").

Only the games the career opens: the disc has a second row for most pros that nothing unlocks. Needs career.json and the
recorded runs, because the setter rides one of the runs its round names.
"""
import json
import struct
from pathlib import Path

from tools.asset_pipeline import challenges as shared
from tools.asset_pipeline.teleporters import parse_trigger
from tools.older_games import skate1_challenges as spots
from tools.older_games.skate1_contests import PATHS, run_ids, run_names
from tools.older_games.skate1_death_races import rivals, texts_of
from tools.older_games.skate1_films import items, leaves, mission_volumes

field = shared._field
FAMILY = 's_k_a_t_e'
LETTERS, ATTEMPT, OUTSIDE = field('NumLettersBeforeLosing'), field('UserAttemptTimeOut'), field('OutOfBoundsTime')
SPAWN, WAITING = field('SkateAttemptSpawnPoint'), field('SkateWaitingLocation')
AREA, SPOTS, KIND = field('ScoringBoundary'), field('SpotVolumes'), field('SkateChallengeType')
RECORDED_ONLY = field('OnFollowDoOnlyTricksInRecordedPaths')
EXACT_TRICK = 0


def game(data, key, locators, volumes, runs, map_name, texts):
    fields = data.fields(shared.CHALLENGES_CLASS, key)
    # The ladder's pros all play on the first one's spot, with the runs made for it.
    rounds = [run_names(data, item) for item in items(fields, PATHS)]
    named = [name.lower() for names in rounds for name in names]
    spot = next((s for s in sorted(runs, key=len, reverse=True) if any(name.startswith(s + '_') for name in named)), key.lower())
    city = {**volumes.get(spot, {}), **volumes.get(key.lower(), {})}
    raw = lambda name: (fields.get(name) or {}).get('data') or ''

    def place(name, value, riders=0):
        locator = data.text(value) if value else ''
        if locator not in locators:
            raise ValueError(f'the {name} {locator or "(none)"} is not on the disc')
        at = spots.places(locators, locator, riders) if riders else []
        return dict(locator=locator, matrix=at[0] if at else locators[locator], slots=at)

    def volume(name, value):
        _, label, instance = parse_trigger(bytes.fromhex(value), data.binary)
        if instance not in city:
            raise ValueError(f'the {name} {label} is not in the city')
        return dict(name=city[instance]['name'], id='%016x' % instance, volume=city[instance])

    if int(raw(KIND) or '0', 16) != EXACT_TRICK:
        raise ValueError('the engine only has games that copy the exact trick')
    # Two spots name an area that is not on the disc: nobody can leave it there.
    district, _, instance = parse_trigger(bytes.fromhex(raw(AREA)), data.binary)
    area = volume('area', raw(AREA)) if instance in city else None
    against = rivals(data, fields)
    if not against:
        raise ValueError('no opponent')
    title = raw(shared.TITLE) or None
    return dict(
        id=key, family='skate_games', source='disc', map=map_name, district=district, title_id=title, title=texts.get(title),
        description_id=raw(shared.DESCRIPTION) or None, challenge_type=shared._u32(fields.get(shared.CHALLENGE_TYPE)),
        location=place('location', shared.location_field(fields)), discovery_radius=None,
        sign_up_radius=shared.radius(fields, shared.SIGN_UP_RADIUS) or 3.0, competitors=against,
        start=place('start', fields.get(SPAWN), 1), wait=place('waiting place', fields.get(WAITING), len(against) + 1),
        letters=int(raw(LETTERS)[:4], 16), attempt=struct.unpack('>f', bytes.fromhex(raw(ATTEMPT)))[0],
        out_of_bounds=int(raw(OUTSIDE) or '0', 16), area=area, spots=[volume('spot', s) for s in items(fields, SPOTS)],
        run_set=f'ch_{spot}', recorded_only=int(raw(RECORDED_ONLY)[:2] or '0', 16) != 0,
        rounds=[dict(names=ids, all_paths=not ids, param=0) for ids in (run_ids(names, runs.get(spot, ())) for names in rounds)])


def games(data, opened, locators, volumes, runs, map_name, texts=None):
    """(the rows that decode, {id: why} of the others). `runs` is {challenge id: its recorded runs' ids}."""
    found, failed = [], {}
    for key in leaves(data, FAMILY):
        if key not in opened:
            continue
        try:
            found.append(game(data, key, locators, volumes, runs, map_name, texts or {}))
        except (ValueError, KeyError) as error:
            failed[key] = str(error)
    return found, failed


def convert(game_root, assets, map_name, report=print):
    """Adds the games to the private/challenges.json that skate1_challenges.convert wrote."""
    private = Path(assets) / 'private'
    load = lambda name: json.loads((private / name).read_text(encoding='utf-8'))
    index = load('living_world/challenge_paths/index.json')['districts']
    file, opened = load('challenges.json'), {row['id'] for row in load('career.json')['challenges']}
    found, failed = games(spots.read_challenges(game_root), opened, spots.read_locators(game_root),
                          mission_volumes(game_root, spots.read_volumes(game_root)),
                          {name[3:]: list(row['paths']) for name, row in index.items()}, map_name, texts_of(private))
    for key, why in failed.items():
        report(f'Game of S.K.A.T.E. {key} is left out: {why}')
    file['skate_games'] = found
    (private / 'challenges.json').write_text(json.dumps(file, indent=1), encoding='utf-8')
    report(f'{len(found)} of {len(found) + len(failed)} games of S.K.A.T.E. converted')
    return found
