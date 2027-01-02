"""The first Skate's death races as Skate 3's `races` rows of private/challenges.json
(docs/hails-additions/65-other-skate-games.md, "Death races").

First past the finish wins. The clock starts with the first bonus and every gate passed adds its own; gates may be left
out, up to a number of them. A circuit ends each lap on the start line.
"""
import json
import re
import struct
from pathlib import Path

from tools.asset_pipeline import challenges as shared
from tools.asset_pipeline.teleporters import parse_trigger
from tools.asset_pipeline.vlt import hash64
from tools.older_games import skate1_challenges as spots
from tools.older_games.skate1_films import MESSAGES, items, leaves, mission_volumes, whole

field = shared._field
FAMILY = 'deathrace_singleplayer'
CHECKPOINTS, BONUSES = field('CheckPoints'), field('CheckPointBonusTime')
START_LINE, FINISH_LINE, START = field('StartLine'), field('FinishLine'), field('StartLocation')
LAPS, LOOPING, MISSES = field('NumLaps'), field('IsLooping'), field('MaxAllowedGateMissing')
COMPETITORS = field('Competitors')
GROUP_CLASS, MEMBERS = 'Hash_3C7C801BF770C11A', 'Hash_36F94F678BDA08A3'
NAMED, FROM_GROUP = 0, 1
# The makers' own test rows have no career name.
CAREER = re.compile(r'[a-z]{2}_[a-z]\d_')


def rivals(data, fields):
    """Named riders, and picks from a group of them."""
    names = {hash64(row['key']): row['key'] for (cls, _), row in data.rows.items() if not str(row['key']).startswith('Hash_')}
    found = []
    for raw in items(fields, COMPETITORS):
        name, kind = data.text({'data': raw[:8]}), int(raw[8:16], 16)
        if kind == NAMED:
            found.append(dict(character=name, kind=NAMED))
        elif kind == FROM_GROUP:
            members = [names.get(int(item[16:32], 16)) for item in items(data.fields(GROUP_CLASS, name), MEMBERS)]
            if not members or None in members:
                raise ValueError(f'the group {name} is not on the disc')
            found.append(dict(character=name, kind=FROM_GROUP, pool=members))
        else:
            raise ValueError(f'unknown rival of kind {kind}')
    return found


def race(data, key, locators, volumes, map_name, texts):
    fields = data.fields(shared.CHALLENGES_CLASS, key)
    district = None

    def gate(raw, name):
        nonlocal district
        area, label, instance = parse_trigger(bytes.fromhex(raw), data.binary)
        if instance not in volumes:
            raise ValueError(f'the {name} {label} is not in the city')
        district = district or area
        return dict(name=volumes[instance]['name'], id='%016x' % instance, volume=volumes[instance])

    def place(name, raw):
        locator = data.text(raw)
        if locator not in locators:
            raise ValueError(f'the {name} {locator or "(none)"} is not on the disc')
        matrix = spots.spawn(locators, locator) if name == 'start' else locators[locator]
        return dict(locator=locator, matrix=matrix)

    looping = bool(whole(fields, LOOPING))
    gates = [gate(raw, 'gate') for raw in items(fields, CHECKPOINTS)]
    line, name = (START_LINE, 'start line') if looping else (FINISH_LINE, 'finish line')
    if line not in fields:
        raise ValueError(f'no {name}')
    end = gate(fields[line]['data'], name)
    clock = [struct.unpack('>f', bytes.fromhex(raw))[0] for raw in items(fields, BONUSES)]
    if not gates or len(clock) != len(gates) + 1:
        raise ValueError(f'{len(clock)} times for {len(gates)} gates')
    laps = max(whole(fields, LAPS), 1)
    if laps > 1 and not looping:
        raise ValueError(f'{laps} laps of a course that does not close')
    against = rivals(data, fields)
    start = place('start', fields.get(START))
    start['slots'] = spots.places(locators, start['locator'], len(against) + 1)
    title = (fields.get(shared.TITLE) or {}).get('data')
    return dict(
        id=key, family='races', source='disc', map=map_name, district=district, title_id=title, title=texts.get(title),
        description_id=(fields.get(shared.DESCRIPTION) or {}).get('data') or None,
        challenge_type=shared._u32(fields.get(shared.CHALLENGE_TYPE)),
        location=place('location', shared.location_field(fields)), discovery_radius=None,
        sign_up_radius=shared.radius(fields, shared.SIGN_UP_RADIUS) or 3.0, competitors=against, central_messages=MESSAGES,
        heats=[dict(start=start, include_321=True, ai_paths=dict(names=[], all_paths=True, param=0),
                    gate_clock=dict(seconds=clock, max_missed=whole(fields, MISSES), looping=looping),
                    legs=[dict(splits=[*gates, end], gates=gates) for _ in range(laps)])])


def races(data, locators, volumes, map_name, texts=None):
    """(the rows that decode, {id: why} of the others). `volumes` is {challenge id: {instance id: volume}}."""
    found, failed = [], {}
    for key in leaves(data, FAMILY):
        if not CAREER.match(key):
            continue
        try:
            found.append(race(data, key, locators, volumes.get(key.lower(), {}), map_name, texts or {}))
        except (ValueError, KeyError) as error:
            failed[key] = str(error)
    return found, failed


def texts_of(private):
    """The game's texts by id, if the menus are converted."""
    try:
        return json.loads((private / 'menu-movies/shared.json').read_text(encoding='utf-8'))['language']
    except (OSError, KeyError, ValueError):
        return {}


def convert(game_root, assets, map_name, report=print):
    """Adds the races to the private/challenges.json that skate1_challenges.convert wrote."""
    private = Path(assets) / 'private'
    path = private / 'challenges.json'
    file = json.loads(path.read_text(encoding='utf-8'))
    found, failed = races(spots.read_challenges(game_root), spots.read_locators(game_root),
                          mission_volumes(game_root, spots.read_volumes(game_root)), map_name, texts_of(private))
    for key, why in failed.items():
        report(f'Death race {key} is left out: {why}')
    file['races'] = found
    path.write_text(json.dumps(file, indent=1), encoding='utf-8')
    report(f'{len(found)} of {len(found) + len(failed)} death races converted')
    return found
