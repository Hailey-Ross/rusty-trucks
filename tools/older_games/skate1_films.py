"""The first Skate's film and photo challenges, added to private/challenges.json after skate1_challenges wrote it.

Each is one `challenges` row of skater.vlt; the scripts beside the rows are the same for every photo and every film.
A photo is one landed line that touched every spot volume and met the row's goals. A film is a clock over several lines:
each goal counts once it is met, and a bail or the end of the clock loses it.
"""
import json
import struct
from collections import ChainMap
from pathlib import Path

from tools.asset_pipeline import challenges as shared
from tools.asset_pipeline.objective_lua import translate
from tools.asset_pipeline.teleporters import parse_trigger
from tools.asset_pipeline.vlt import hash64
from tools.older_games import skate1_challenges as spots
from tools.older_games.big import open_big

PHOTOS, FILMS = 'photo', 'film'
# What the overlay movies of a mission (hud_film / hud_followme, SetState 4, 2 and 3) say in the middle of the screen.
MESSAGES = {'go': 'ID_MISSION_COUNTDOWN_GO', 'challenge_complete': 'ID_MISSION_CHALLENGE_COMPLETE',
            'challenge_failed': 'ID_MISSION_CHALLENGE_FAILED', 'return_to_area': 'ID_COMMON_MISSION_LEFT_AREA_WARNING'}
MISSIONS, MISSION = 'data/big/missions.big', 'data/content/missions/'   # one arena per challenge, <id>.rx2
field = shared._field
PHOTO_BOUNDARY, PHOTO_SCORING, PHOTO_SPOTS = (field(n) for n in (
    'PhotoChallengeBoundary', 'PhotoScoringBoundary', 'PhotoSpotVolumes'))
TRICK_TYPES, TRICK_COUNTS = field('RequiredTrickType'), 'Hash_769F1AAE200A496C'
ONE_MEASURE, TOTAL_MEASURE, PATTERN = (field(n) for n in (
    'SpecificMeasurementObjective', 'TotalMeasurementObjective', 'GeneralTrickObjective'))
JUMP, NO_SKATE_ZONE, BONES = field('JumpObjective'), field('InANoSkateZoneObjective'), field('BreakBonesCount')
TOTAL_FILM_TIME, PREFILM_TIME, REPLAY_WAIT, START = (field(n) for n in (
    'TotalFilmTime', 'PrefilmTime', 'TimeToWaitBeforeReplay', 'StartLocation'))
FILM_TIME_GOAL, GOAL_TEXT = 'Hash_3774A91CE72FE9BB', field('PhotoCustomObjective')
# Sk8::Score::ETrickType -> the scoring_trick row above its tricks, which also names the group written for it.
GROUPS = {2: 'flip_class', 4: 'grab_class', 5: 'grind_class', 8: 'manual_class'}
DISTANCE, SPIN, AIR_TIME = 1, 6, 8   # what tFilmMeasurementObjective measures
WORDS = {2: 'FLIP', 4: 'GRAB', 5: 'GRIND', 8: 'MANUAL'}   # ID_OBJECTIVE_TITLE_TRICK_<word>[S]
NO_SKATE_AREA = 'NoSkateZone_Area'   # skate1_people.GUARD_REGIONS
# What an air is measured by: (its records, unit). The game counts any clean air for both classes.
AIRS, AIR_CLASSES = {SPIN: ('Spin', 'deg'), AIR_TIME: ('AirTime', 's')}, ('flip_class', 'air_class')
# Message bytes that check a film goal: the end of a line, an air and a grind, and every tick.
FILM_CHECKS = (spots.SEQUENCE_ENDS, 9, 10, 12)
TRICK_GROUP, SCORING_TRICK = 'challenge_trick_group', 'scoring_trick'


def leaves(data, family):
    """The keys below `family` that no other row builds on."""
    top = hash64(family)
    parents = {shared.key_hash(row['parent']) for row in data.rows.values() if row['parent']}
    return sorted(row['key'] for (cls, key), row in data.rows.items()
                  if cls == shared.CHALLENGES_CLASS and key not in parents and key != top
                  and any(shared.key_hash(up['key']) == top for up in data.chain(cls, row['key'])))


def items(fields, name):
    return ((fields.get(name) or {}).get('array') or {}).get('items') or []


def measures(data, fields, name):
    """[(value, what is measured, class or trick name)]"""
    found = []
    for raw in items(fields, name):
        value, kind, text = struct.unpack('>III', bytes.fromhex(raw)[:12])
        if value:
            found.append((value, kind, data.text({'data': f'{text:08X}'}).lower()))
    return found


def whole(fields, name):
    """A whole number of any width."""
    value = (fields.get(name) or {}).get('data')
    kind = (fields.get(name) or {}).get('type', '')
    size = 2 if kind.endswith(('Int8', 'Bool')) else 4 if 'Int16' in kind else 8
    return int(value[:size], 16) if value else 0


def goal(data, key):
    """What wins the challenge. All of it must hold."""
    fields = data.fields(shared.CHALLENGES_CLASS, key)
    counts = [int(c, 16) for c in items(fields, TRICK_COUNTS)]
    types = [int(t, 16) for t in items(fields, TRICK_TYPES)]
    tricks = [(t, (counts[i] if i < len(counts) else 0) or 1) for i, t in enumerate(types) if t]
    patterns = [[data.text({'data': raw[i:i + 8]}).lower() for i in (0, 8, 16)] for raw in items(fields, PATTERN)]
    return dict(points=whole(fields, shared.POINTS), tricks=tricks, one=measures(data, fields, ONE_MEASURE),
                total=measures(data, fields, TOTAL_MEASURE), pattern=[p for p in patterns if any(p)],
                jump=whole(fields, JUMP), zone=shared._bool(fields.get(NO_SKATE_ZONE)), bones=whole(fields, BONES),
                film_time=shared._bool(fields.get(FILM_TIME_GOAL)))


def missing(goal, film):
    """What of a goal the engine cannot test."""
    lacks = []
    lacks += [f'tricks of type {kind}' for kind, _ in goal['tricks'] if kind not in GROUPS]
    for name, total in (('one', False), ('total', True)):
        for _, kind, what in goal[name]:
            if (kind, what) == (DISTANCE, 'grind_class') or film and (kind, what) == (DISTANCE, 'slide_class') or film and kind in AIRS and what in AIR_CLASSES:
                continue
            word = {DISTANCE: 'length', SPIN: 'spin', AIR_TIME: 'air time'}.get(kind, f'measure {kind}')
            lacks.append(f'{"the total" if total else "one"} {word} of {what}')
    for name, words in (('jump', 'the length of a jump'), ('pattern', 'three tricks in a given order'),
                        ('zone', 'staying in a no-skate zone'), ('bones', 'broken bones as the goal of a photo'),
                        ('film_time', 'the film time goal')):
        if goal[name] and not (film and name in ('film_time', 'jump', 'pattern', 'zone')):
            lacks.append(words)
    return lacks


def photo_rule(goal, district, volumes):
    """The one objective row's Lua: the line that just ended met every goal and touched every spot volume."""
    tests = []
    if goal['points']:
        tests.append(f'ObjectivePoints.GetFinishedSequenceScore() >= {goal["points"]}')
    tests += [f'ObjectiveTrick.GetNumTricksDoneInTrickGroup("{GROUPS[kind]}") >= {count}' for kind, count in goal['tricks']]
    # The game rounds a length to whole meters before it compares.
    tests += [f'ObjectiveGrind.GetMaxGrindLengthInSequence() >= {value - 0.5}' for value, _, _ in goal['one']]
    tests += [f'ObjectiveGrind.GetTotalGrindLengthInSequence() >= {value - 0.5}' for value, _, _ in goal['total']]
    for v in volumes:
        where = f'("{int(v["id"], 16)}", "{district}|{v["name"]}")'
        tests.append(f'({spots.ENTERED}{where} or {spots.INSIDE}{where})')
    return f'do return {" and ".join(tests)} end'


def photo(data, key, locators, volumes, map_name, texts):
    """One `photos` row (crates/skate-game/src/ftl_host.rs FtlData). `volumes` is {instance id: volume}."""
    fields = data.fields(shared.CHALLENGES_CLASS, key)
    if shared._bool(fields.get(shared.DEBUG_ONLY)):
        raise ValueError('the game keeps it for debugging')

    def volume(name, raw):
        if not raw or not int(raw[16:32] or '0', 16):
            raise ValueError(f'no {name}')
        district, label, instance = parse_trigger(bytes.fromhex(raw), data.binary)
        if instance not in volumes:
            raise ValueError(f'the {name} {label} is not on the disc')
        return district, dict(name=volumes[instance]['name'], id='%016x' % instance, volume=volumes[instance])

    def place(name, value):
        locator = data.text(value) if value else ''
        if not locator:
            raise ValueError(f'no {name}')
        if locator not in locators:
            raise ValueError(f'the {name} {locator} is not on the disc')
        matrix = spots.spawn(locators, locator) if name == 'start' else locators[locator]
        return dict(locator=locator, matrix=matrix)

    district, boundary = volume('challenge boundary', (fields.get(PHOTO_BOUNDARY) or {}).get('data'))
    touched = [volume('spot volume', raw)[1] for raw in items(fields, PHOTO_SPOTS)]
    if not touched:
        raise ValueError('no spot volume')
    wanted = goal(data, key)
    lacks = missing(wanted, film=False)
    if lacks:
        raise ValueError('the engine lacks ' + ', '.join(lacks))
    radius = shared.radius(fields, shared.SIGN_UP_RADIUS)
    if not radius:
        raise ValueError('no radius')

    def text(name):
        return (fields.get(name) or {}).get('data') or None

    title, goal_text = text(shared.TITLE), text(GOAL_TEXT)
    return dict(
        id=key, family='photos', source='disc', map=map_name, district=district, title_id=title, title=texts.get(title),
        description_id=text(shared.DESCRIPTION), challenge_type=shared._u32(fields.get(shared.CHALLENGE_TYPE)),
        location=place('location', shared.location_field(fields)), start=place('start', fields.get(shared.START)),
        sign_up_radius=radius, discovery_radius=radius, boundary=boundary,
        out_of_bounds_time=float(whole(fields, field('OutOfBoundsTime'))),
        # A bail or a line that falls short only costs the try.
        allow_player_bail=False, allow_objective_failure=False,
        # The score belongs to the line, so it is in the condition and there is no points objective.
        owned_points=0, killed_points=0, target_points=wanted['points'],
        objectives=dict(owned=[dict(
            key=f'{key}_0', condition=translate(photo_rule(wanted, district, touched)), activation=spots.SEQUENCE,
            triggers=[i == spots.SEQUENCE_ENDS for i in range(spots.TRIGGERS)],
            title_id=goal_text if goal_text in texts else None)], killed=[]),
        objective_volumes=touched, manuals_connect=False, connector_volumes=touched)


def photos(data, locators, volumes, map_name, texts=None):
    """(the rows that decode, {id: why} of the others). `volumes` is {challenge id: {instance id: volume}}."""
    found, failed = [], {}
    for key in leaves(data, PHOTOS):
        try:
            found.append(photo(data, key, locators, volumes.get(key.lower(), {}), map_name, texts or {}))
        except (ValueError, KeyError) as error:
            failed[key] = str(error)
    return found, failed


def film_goals(key, goal):
    """One objective row per goal. The points are the challenge's own target, not a row."""
    rows = []

    def add(rule, title, arg):
        rows.append(dict(key=f'{key}_{len(rows)}', condition=translate(f'do return {rule} end'), activation=0,
                         triggers=[i in FILM_CHECKS for i in range(spots.TRIGGERS)], title_id=title,
                         title_arg=None if arg is None else str(arg)))

    for kind, count in goal['tricks']:
        add(f'ObjectiveTrick.GetNumTricksDoneInTrickGroup("{GROUPS[kind]}") >= {count}',
            f'ID_OBJECTIVE_TITLE_TRICK_{WORDS[kind]}{"S" if count > 1 else ""}', count)
    # Every length, spin and air time is rounded to a whole number; a total adds those.
    for name, which, title in (('one', 'Last', 'DO'), ('total', 'Total', 'TOTAL')):
        for value, kind, what in goal[name]:
            measure, unit = AIRS.get(kind, ('Slide' if what == 'slide_class' else 'Grind', 'm'))
            word = what.split('_')[0].capitalize()
            add(f'ObjectiveFilm.Get{which}{measure}() >= {value}', f'ID_OBJECTIVE_TITLE_{title}_METRIC', f'{value}|{unit}|{word}')
    if goal['jump']:
        add(f'ObjectiveFilm.GetLastJumpDistance() > {goal["jump"]}', 'ID_OBJECTIVE_TITLE_TRICK_JUMP', goal['jump'])
    for tricks in goal['pattern']:
        add('ObjectiveFilm.DidTricksInARow("{}", "{}", "{}")'.format(*tricks), None, None)
    return rows


def film(data, key, locators, map_name, texts):
    """One `films` row (crates/skate-game/src/ftl_host.rs FtlData)."""
    fields = data.fields(shared.CHALLENGES_CLASS, key)
    wanted = goal(data, key)
    lacks = missing(wanted, film=True)
    if lacks:
        raise ValueError('the engine lacks ' + ', '.join(lacks))
    start = data.text(fields[START]) if START in fields else ''
    if start and start not in locators:
        raise ValueError(f'the start {start} is not on the disc')
    place = dict(locator=start, matrix=spots.spawn(locators, start)) if start else None

    def seconds(name):
        return struct.unpack('>f', bytes.fromhex(fields[name]['data'][:8]))[0]

    title = (fields.get(shared.TITLE) or {}).get('data') or None
    radius = shared.radius(fields, shared.SIGN_UP_RADIUS)
    return dict(
        id=key, family='films' if start else 'anywhere_films', source='disc', map=map_name, district=None, title_id=title,
        title=texts.get(title), description_id=(fields.get(shared.DESCRIPTION) or {}).get('data') or None,
        challenge_type=shared._u32(fields.get(shared.CHALLENGE_TYPE)), location=place, start=place, boundary=None,
        sign_up_radius=radius or 3.0, discovery_radius=radius or None, countdown_delay=0.0,
        prefilm_time=seconds(PREFILM_TIME), film_timer=True, total_film_time=seconds(TOTAL_FILM_TIME),
        time_before_replay=seconds(REPLAY_WAIT), full_time=bool(wanted['film_time']), ends_on_loss=True,
        stay_in_area=NO_SKATE_AREA if wanted['zone'] else None,
        allow_player_bail=False, allow_objective_failure=False, owned_points=wanted['points'], killed_points=0,
        objectives=dict(owned=film_goals(key, wanted), killed=[]), objective_volumes=[], central_messages=MESSAGES)


def films(data, locators=None, map_name=None, texts=None):
    """(the rows that decode, {id: why} of the others)"""
    found, failed = [], {}
    for key in leaves(data, FILMS):
        try:
            found.append(film(data, key, locators or {}, map_name, texts or {}))
        except (ValueError, KeyError) as error:
            failed[key] = str(error)
    return found, failed


def mission_volumes(game_root, city):
    """{challenge id: its own arena's volumes, then the city's}."""
    from tools.asset_pipeline.map_volumes import arena_volumes
    archive, found = open_big(Path(game_root) / MISSIONS), {}
    for entry in archive.entries:
        if entry.path.lower().startswith(MISSION) and entry.path.lower().endswith('.rx2'):
            own = {int(v['instance_id'], 16): v for v in arena_volumes(archive.read(entry), strict=False)}
            found[Path(entry.path).stem.lower()] = ChainMap(own, city)
    return found


def add_trick_groups(collections):
    """Gives the stock collections the trick groups the photo goals count by, from each trick's own TrickType. This game
    compares the type itself, so its disc has no such rows. Returns how many were added."""
    rows = collections['collections']
    wanted, group_class, trick_type = hash64(SCORING_TRICK), hash64(TRICK_GROUP), field('TrickType')
    have = {shared.key_hash(row['key']) for row in rows if shared.key_hash(row['class']) == group_class}
    tricks = {shared.key_hash(row['key']): row for row in rows if shared.key_hash(row['class']) == wanted}

    def type_of(row):
        seen = set()
        while row and row['key'] not in seen:
            seen.add(row['key'])
            value = row['fields'].get(trick_type) or row['fields'].get('TrickType')
            if value:
                return int(value['data'][:8], 16)
            row = tricks.get(shared.key_hash(row['parent'])) if row['parent'] else None
        return None

    added = []
    for kind, name in GROUPS.items():
        members = [key for key, row in tricks.items() if type_of(row) == kind]
        if hash64(name) in have or not members:
            continue
        source = tricks[members[0]]
        refs = [f'{wanted:016X}{key:016X}{0:016X}' for key in sorted(members)]
        added.append({'class': TRICK_GROUP, 'key': name, 'parent': '', 'source': source.get('source', ''),
                      'sha256': source.get('sha256', ''), 'fields': {field('ScoringTricks'): {
                          'type': 'Attrib::RefSpec', 'data': f'{len(refs):04X}{len(refs):04X}00180000',
                          'array': {'capacity': len(refs), 'element_size': 24, 'alignment': 8, 'items': refs}}}})
    rows.extend(added)
    return len(added)


def convert(game_root, assets, map_name, report=print):
    """Adds `photos` to the private/challenges.json that skate1_challenges.convert wrote."""
    private = Path(assets) / 'private'
    try:
        texts = json.loads((private / 'menu-movies/shared.json').read_text(encoding='utf-8'))['language']
    except (OSError, KeyError, ValueError):
        texts = {}
    data = spots.read_challenges(game_root)
    volumes = mission_volumes(game_root, spots.read_volumes(game_root))
    locators = spots.read_locators(game_root)
    found, failed = photos(data, locators, volumes, map_name, texts)
    filmed, left_out = films(data, locators, map_name, texts)
    for kind, reasons in (('Photo', failed), ('Film', left_out)):
        for key, why in reasons.items():
            report(f'{kind} challenge {key} is left out: {why}')
    path = private / 'challenges.json'
    file = json.loads(path.read_text(encoding='utf-8'))
    file['photos'], file['films'] = found, filmed
    path.write_text(json.dumps(file, indent=1), encoding='utf-8')
    report(f'{len(found)} of {len(found) + len(failed)} photo challenges converted, '
           f'{len(filmed)} of {len(filmed) + len(left_out)} film challenges')
    return found
