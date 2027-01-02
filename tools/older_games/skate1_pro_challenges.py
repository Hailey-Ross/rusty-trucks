"""The first Skate's pro challenges, added to private/challenges.json after skate1_films wrote it
(docs/hails-additions/65-other-skate-games.md, "Pro challenges").

Each is one `challenges` row of skater.vlt with its own kind (a field of the row) and one set of scripts for all of them.
Most are won by one line; two add up the lines landed under one line timer.
"""
import json
import struct
from pathlib import Path

from tools.asset_pipeline import challenges as shared
from tools.asset_pipeline.objective_lua import translate
from tools.older_games import skate1_challenges as spots
from tools.older_games.skate1_films import GROUPS, MESSAGES, leaves, mission_volumes, whole

FAMILY, ROWS = 'pro', 'pro_challenges'
OUT_OF_BOUNDS_SECONDS = 5.0
KIND, PATTERN, GRIND = 'Hash_DD99E1D18AB9CF2B', 'Hash_E2A0955F2FDD33B4', shared._field('ProGrindMeasurement')
SPOTS_NEEDED = shared._field('ProTrickLineSpotRequirement')
LINE, LONG_GRIND, GAP, TRICKS, CHASED, TIMED, TRICKS_ONLY, TIMED_SOME = range(1, 9)
EXACT, CLASS = 1, 2
PATTERN_SLOTS = 4
TEXT = 'ID_OBJECTIVE_'
# The goal the list shows. The game picks it by the challenge's name in code (8233F668), so it is no field of the row.
GOALS = {
    'ah_a4_prochallenge01': 'DIVINGBOARD', 'fp_a2_prochallenge05': 'MAKEIT', 'fp_a2_prochallenge02': 'RIDEHUBBA',
    'fp_a2_prochallenge09': 'SKATEKINK', 'fp_a2_prochallenge10': 'BUMPBAR', 'ah_p3_prochallenge01': 'WINDOW',
    'he_a4_prochallenge02': 'STEPITUP', 'he_a4_prochallenge01': 'BOWCOPING', 'ah_p5_prochallenge01': 'GRINDTHERAIL',
    'fp_a2_prochallenge01': 'GRINDTHERAIL', 'fp_a2_prochallenge08': 'ONTHEBOOK', 'he_p3_prochallenge01': 'ONBENCH',
    'ah_p5_prochallenge02': 'ONBENCH', 'fp_a2_prochallenge06': 'GRINDTHERAIL'}
GAP_GOALS = ('RIDEBLOCK', 'JUMPTHEGAP', 'LANDIT')
ANY_GOAL, SOME_SPOTS = 'TITLE_DO_ENTEROBSTACLE', 'BENCHES'


def pattern(data, raw):
    """The trick ids of a tTrickSequenceInfo: text offsets, their count, then what each one names."""
    words = struct.unpack(f'>{2 * PATTERN_SLOTS + 1}I', bytes.fromhex(raw)[:4 * (2 * PATTERN_SLOTS + 1)])
    count, kinds = words[PATTERN_SLOTS], words[PATTERN_SLOTS + 1:]
    found = []
    for offset, kind in zip(words[:min(count, PATTERN_SLOTS)], kinds):
        name = data.text({'data': f'{offset:08X}'}).lower()
        if kind not in (EXACT, CLASS) or not name or kind == CLASS and name not in GROUPS.values():
            raise ValueError(f'unknown trick {name or offset} of kind {kind}')
        found.append(name)
    return found


def rows(key, kind, district, touched, points, tricks, grind, needed):
    """The goals as objective rows. A line counts when it ends without a bail."""
    def named(volume):
        return f'"{int(volume["id"], 16)}", "{district}|{volume["name"]}"'

    def reached(volume, entered=spots.ENTERED):
        return f'({entered}({named(volume)}) or {spots.INSIDE}({named(volume)}))'

    def row(n, tests, text, arg=None, activation=spots.SEQUENCE):
        return dict(key=f'{key}_{n}', condition=translate(f'do return {" and ".join(tests)} end'), activation=activation,
                    triggers=[i == spots.SEQUENCE_ENDS for i in range(spots.TRIGGERS)], title_id=TEXT + text, title_arg=arg)

    if kind in (TIMED, TIMED_SOME):
        # Every landed line while the line timer runs counts, so the goal stays active between them.
        tests = [f'ObjectivePoints.GetLineTimerScore() >= {points}']
        if kind == TIMED:
            tests += [reached(volume, 'ObjectiveTrigger.EnteredVolumeInLine') for volume in touched]
            return [row(0, tests, GOALS.get(key.lower(), ANY_GOAL), activation=0)]
        tests.append(f'ObjectiveTrigger.GetNumVolumesEnteredInLine({", ".join(map(named, touched))}) >= {needed}')
        return [row(0, tests, SOME_SPOTS, str(needed), activation=0)]

    tests = [reached(volume) for volume in touched]
    if kind == GAP:
        # The list shows its three parts, but the script forgets them once the skater rolls outside the spots: one ride.
        if len(touched) != len(GAP_GOALS):
            raise ValueError(f'{len(touched)} spots for a gap')
        return [row(n, tests, text) for n, text in enumerate(GAP_GOALS)]
    if points:
        tests.insert(0, f'ObjectivePoints.GetFinishedSequenceScore() {">" if kind == CHASED else ">="} {points}')
    if kind == CHASED:
        tests.append('ObjectiveGameInfo.IsChased()')
    if kind == LONG_GRIND:
        tests.append(f'ObjectiveGrind.GetMaxGrindLengthInSequence() >= {grind}')
    if kind == TRICKS:
        tests.append('ObjectiveFilm.DidTricksInARow({})'.format(', '.join(f'"{t}"' for t in tricks)))
    return [row(0, tests, GOALS.get(key.lower(), ANY_GOAL))]


def pro_challenge(data, key, locators, volumes, map_name, texts):
    fields = data.fields(shared.CHALLENGES_CLASS, key)
    kind = (shared._u32(fields.get(KIND)) or 0) + 1
    if kind == TRICKS_ONLY or not LINE <= kind <= TIMED_SOME:
        raise ValueError(f'unknown kind {kind}')
    found = spots.challenge(data, key, locators, volumes, map_name, texts, scored=False)
    touched = [found['spot'], *found.get('other_spots', [])]
    tricks = pattern(data, fields[PATTERN]['data']) if kind == TRICKS else []
    if kind == TRICKS and not tricks:
        raise ValueError('no tricks')
    grind = struct.unpack('>f', bytes.fromhex(fields[GRIND]['data'][:8]))[0] if kind == LONG_GRIND else 0
    points, needed = whole(fields, shared.POINTS), whole(fields, SPOTS_NEEDED)
    if kind == TIMED_SOME and not 0 < needed <= len(touched):
        raise ValueError(f'{needed} of {len(touched)} spots')
    return dict(
        {name: found[name] for name in ('id', 'source', 'map', 'district', 'title_id', 'title', 'description_id', 'boundary',
                                        'location', 'start', 'sign_up_radius', 'discovery_radius', 'challenge_type')},
        family=ROWS, countdown_delay=0.0, film_timer=False, out_of_bounds_time=OUT_OF_BOUNDS_SECONDS,
        # A bail or a line that falls short only costs the try.
        allow_player_bail=False, allow_objective_failure=False,
        # The score belongs to the line, so it is in the condition and there is no points objective.
        owned_points=0, killed_points=0, target_points=points,
        objectives=dict(owned=rows(key, kind, found['district'], touched, points, tricks, round(grind, 4),
                                   needed), killed=[]),
        objective_volumes=touched, manuals_connect=True, connector_volumes=[], central_messages=MESSAGES)


def pro_challenges(data, locators, volumes, map_name, texts=None):
    """(the rows that decode, {id: why} of the others). `volumes` is {challenge id: {instance id: volume}}."""
    found, failed = [], {}
    for key in leaves(data, FAMILY):
        try:
            found.append(pro_challenge(data, key, locators, volumes.get(key.lower(), {}), map_name, texts or {}))
        except (ValueError, KeyError) as error:
            failed[key] = str(error)
    return found, failed


def convert(game_root, assets, map_name, report=print):
    """Adds the pro challenges to the private/challenges.json that skate1_films.convert wrote."""
    private = Path(assets) / 'private'
    try:
        texts = json.loads((private / 'menu-movies/shared.json').read_text(encoding='utf-8'))['language']
    except (OSError, KeyError, ValueError):
        texts = {}
    path = private / 'challenges.json'
    file = json.loads(path.read_text(encoding='utf-8'))
    found, failed = pro_challenges(spots.read_challenges(game_root), spots.read_locators(game_root),
                                   mission_volumes(game_root, spots.read_volumes(game_root)), map_name, texts)
    for key, why in failed.items():
        report(f'Pro challenge {key} is left out: {why}')
    file['films'] = [row for row in file.get('films', []) if row['family'] != ROWS] + found
    path.write_text(json.dumps(file, indent=1), encoding='utf-8')
    report(f'{len(found)} of {len(found) + len(failed)} pro challenges converted')
    return found
