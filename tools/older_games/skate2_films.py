"""Skate 2's film and photo challenges: the `films` and `photos` of private/challenges.json, as Skate 3's exporter writes
them (asset_pipeline/challenges.py, docs/hails-additions/42-challenges.md). skate2_challenges writes the file first.

The type decides the family: 38 a photo at a spot, 39 a film anywhere, 40 a film at a spot. 41 is filmed with friends.
"""
import functools
import json
import struct
import sys
import tempfile
from pathlib import Path

from tools.asset_pipeline import challenges as shared
from tools.asset_pipeline.setup_state import atomic_json
from tools.asset_pipeline.teleporters import parse_trigger
from tools.asset_pipeline.teleports import cstring
from tools.asset_pipeline.vlt import hash64
from tools.older_games import skate2_challenges, skate2_places
from tools.older_games.big import open_big

PHOTO, ANYWHERE_FILM, FILM, FRIEND_FILM = 38, 39, 40, 41
FAMILIES = {PHOTO: ('photos', 'photos'), ANYWHERE_FILM: ('films', 'anywhere_films'), FILM: ('films', 'films')}
FRIEND_FAMILY = hash64('photo_friend_skate2')
# eTriggerActivationMode: this game has no Skate 3 mode 1, so each mode but 0 is one lower than the engine's.
ACTIVATION = {0: 0, 1: 2, 2: 3, 3: 4, 4: 5}
IN_VOLUME = (2, 3)

GOAL_VOLUME = 'Hash_FC7C6353408B885C'
FILM_SETUP = 'Hash_81B5D33810C5F882'     # UseFilmSetupTime
REWARD = 'Hash_32E098540A7EFCAD'         # name not known; an amount
STANDING = 'Hash_555C505A36C3353A'       # name not known; who stands at the spot: a character reference, then a locator
TRICK_GROUPS = hash64('challenge_trick_group')
CHARACTERS = 0x60D703C77CAB1631          # the class of that reference; name not known

# What the engine cannot do yet. Take an entry out once it can, and its challenges are converted.
MISSING = {
    'film_setup': 'the engine has no setup time before a film',
}
MISSING_CALLS = {
    'DidSpecificTrickSequence', 'IsSequenceCompletePoints', 'EnteredVolumesInOrder', 'ClearContextualData', 'DidAGesture',
    # Answered only for the park editor.
    'AddDMOVolumeTester', 'IsDMOTesterReady', 'IsDMOInVolume',
    # Known to the engine, but by Skate 3's object numbers; this game's are others.
    'DidAchievement', 'GetNumAchievements', 'DidAchievementOfGroup', 'GetNumAchievementsOfGroup',
}


def calls(condition):
    """Every call of a translated condition, in reading order."""
    if isinstance(condition, dict):
        if condition.get('api'):
            yield condition
        condition = list(condition.values())
    if isinstance(condition, list):
        for part in condition:
            yield from calls(part)


def problems(condition):
    """What a translated condition has that the engine cannot run."""
    found = set()
    if isinstance(condition, dict):
        found |= {f'{k} {condition[k]}' for k in ('missing', 'enum') if k in condition}
        if condition.get('api', '').rsplit('.', 1)[-1] in MISSING_CALLS:
            found.add(condition['api'])
        condition = list(condition.values())
    if isinstance(condition, list):
        for part in condition:
            found |= problems(part)
    return found


def reference(field):
    """The key a reference field holds, or 0."""
    raw = bytes.fromhex((field or {}).get('data') or '')
    return struct.unpack_from('>Q', raw, 8)[0] if len(raw) >= 16 else 0


def real(fields, name):
    raw = bytes.fromhex((fields.get(name) or {}).get('data') or '')
    return round(struct.unpack_from('>f', raw)[0], 6) if len(raw) >= 4 else None


def short(fields, name):
    raw = bytes.fromhex((fields.get(name) or {}).get('data') or '')
    return struct.unpack_from('>h', raw)[0] if len(raw) >= 2 else None


def flag(fields, name, default=False):
    value = shared._bool(fields.get(name))
    return default if value is None else bool(value)


def family_keys(data):
    """The challenges that are another challenge's parent."""
    return {shared.key_hash(row['parent']) for (cls, _), row in data.rows.items() if cls == shared.CHALLENGE and row['parent']}


def keys(data):
    """{id: type} of every film and photo challenge. A family row has children, or neither a place nor a goal."""
    families, found = family_keys(data), {}
    for (cls, key), row in data.rows.items():
        if cls != shared.CHALLENGE or key in families:
            continue
        world = data.fields(cls, row['key'])
        kind = shared._u32(world.get(shared.CHALLENGE_TYPE))
        if kind in (*FAMILIES, FRIEND_FILM) and (
                shared.location_field(world) or data.fields(shared.CHALLENGES_CLASS, row['key']).get(shared.OBJECTIVES)):
            found[row['key']] = kind
    return dict(sorted(found.items()))


def row_fields(data, key):
    """The values of a challenge over those of its families; the parameters first."""
    return {**data.fields(shared.CHALLENGES_CLASS, key), **data.fields(shared.PARAMS, key)}


def inline_failure_texts(data, ref):
    """The text ids of a goal's own failure conditions: the fourth word of each (Skate 3: the second)."""
    found = shared.inherited_field(data.rows, ref, shared.FAILURES_INLINE)
    for item in (((found[0] if found else {}).get('array') or {}).get('items') or []):
        raw = bytes.fromhex(item)
        offset = struct.unpack_from('>I', raw, 12)[0] if len(raw) >= 16 else 0
        yield (cstring(data.binary, offset).decode('utf-8') or None) if offset else None


def objectives(data, fields):
    """The goals, with `activation_volume` (an instance id) on those that count only inside a volume."""
    references = shared.refs(fields.get(shared.OBJECTIVES))
    rows = shared.objective_rows(data.rows, references, data.binary)
    for row, ref in zip(rows, references):
        if ref not in data.rows:
            raise ValueError(f"the goal {row['key']} is not on the disc")
        if row['activation'] not in ACTIVATION:
            raise ValueError(f"{row['key']}: activation mode {row['activation']} is not known")
        row['activation'] = ACTIVATION[row['activation']]
        for failure, text in zip(row['failures_inline'], inline_failure_texts(data, ref)):
            failure['text'] = text
        if row['activation'] in IN_VOLUME:
            volume = shared.inherited_field(data.rows, ref, GOAL_VOLUME)
            if not volume:
                raise ValueError(f"{row['key']} counts inside a volume but names none")
            row['activation_volume'] = '%016x' % parse_trigger(bytes.fromhex(volume[0]['data']), data.binary)[2]
    return rows


def name_volumes(rows, volumes, district):
    """Writes the volumes the goals test as the engine reads them (the id and `DISTRICT|name`) and returns them."""
    used = [int(row['activation_volume'], 16) for row in rows if 'activation_volume' in row]
    for call in calls(rows):
        if not call['api'].endswith(('.EnteredVolume', '.IsInVolume')):
            continue
        instance = int(call['args'][0]['lit'])
        if instance in volumes:
            call['args'] = [{'lit': str(instance)}, {'lit': f"{district}|{volumes[instance]['name']}"}]
        used.append(instance)
    for instance in used:
        if instance not in volumes:
            raise ValueError(f'the volume {instance:016x} is not in the mission package')
    return [dict(name=volumes[i]['name'], id='%016x' % i, volume=volumes[i]) for i in dict.fromkeys(used)]


def name_rails(rows):
    """Writes the rail ids as text: the scripts give bare numbers, too large for the engine's."""
    for call in calls(rows):
        if call['api'] in ('Grind.DidSpecificGrind', 'Grind.IsGrindingGUID') and 'lit' in call['args'][0]:
            call['args'][0] = {'lit': str(call['args'][0]['lit'])}


def riders(data, fields):
    items = ((fields.get(shared.COMPETITORS) or {}).get('array') or {}).get('items') or []
    return [cstring(data.binary, struct.unpack_from('>I', bytes.fromhex(item))[0]).decode('utf-8') for item in items]


def standing(data, fields, names):
    """Who stands at the spot (the photographer, mostly) and where; `names` gives a character key its name."""
    items = ((fields.get(STANDING) or {}).get('array') or {}).get('items') or []
    if not items:
        return None
    key, _, place = struct.unpack_from('>8xQQI', bytes.fromhex(items[0]))
    return dict(character=names.get(key, 'Hash_%016X' % key), locator=cstring(data.binary, place).decode('utf-8') or None) if key else None


def friends(data, key, kind):
    return kind == FRIEND_FILM or any(shared.key_hash(row['key']) == FRIEND_FAMILY for row in data.chain(shared.CHALLENGES_CLASS, key))


def leftover(fields, world):
    """Why the disc's own game never offers this challenge, or None."""
    if flag(world, shared.DEBUG_ONLY):
        return 'the disc marks it as debug only'
    title = (fields.get(shared.TITLE) or {}).get('data') or ''
    return None if title.startswith('ID_') else f'a leftover of development, its title is {title or "missing"}'


def missing(fields, rows):
    """The engine features and calls this challenge still needs, as reasons."""
    needs = []
    if (real(fields, shared.TOTAL_FILM_TIME) or 0) > 0:
        needs.append('film_timer')
    if any('activation_volume' in row for row in rows):
        needs.append('goal_volume')
    if flag(fields, FILM_SETUP):
        needs.append('film_setup')
    if any(call['api'] == 'Grind.DidSpecificGrind' for call in calls(rows)):
        needs.append('rail_ids')
    unknown = sorted(problems(rows))
    return [MISSING[n] for n in needs if n in MISSING] + ([f"the engine does not know {', '.join(unknown)}"] if unknown else [])


def challenge(data, key, kind, locators, package, map_name, texts, names):
    """One row. `package(name)` gives a mission package's ({instance id: volume}, {locator: (matrix, slots)}), or None."""
    fields, world = row_fields(data, key), data.fields(shared.CHALLENGE, key)
    why = leftover(fields, world)
    if why:
        raise ValueError(why)
    if friends(data, key, kind):
        raise ValueError('it is played with friends, and the engine has no goals per player')
    rows = objectives(data, fields)
    if not rows:
        raise ValueError('no goals')
    if shared._u32(fields.get(shared.POINTS)):
        raise ValueError('it needs a score, and this game has no row for that goal')
    for row in rows:
        # It only decides which points count toward a score, and no score is asked for here.
        if problems(row.get('points_valid')):
            del row['points_valid']
    name_rails(rows)
    reasons = missing(fields, rows)
    if reasons:
        raise ValueError('; '.join(reasons))

    anywhere = kind == ANYWHERE_FILM
    volumes, places, district, boundary, location, start = {}, {}, None, None, None, None
    if not anywhere:
        for hull in shared.required_hulls(fields, data.binary) or [key.casefold()]:
            found = package(hull)
            if found is None:
                raise ValueError(f'the mission package {hull} is not on the disc')
            volumes.update(found[0])
            places.update(found[1])

        def place(field, kind):
            name = data.text(field)
            if name in places:
                return dict(locator=name, matrix=places[name][0], slots=places[name][1])
            if name in locators:
                return dict(locator=name, matrix=locators[name], slots=[])
            raise ValueError(f'the {kind} locator {name or "(none)"} is not on the disc')

        location = {k: v for k, v in place(shared.location_field(world), 'sign-up').items() if k != 'slots'}
        start = place(fields.get(shared.START), 'start')
        if shared.CHALLENGE_BOUNDARY not in fields:
            raise ValueError('no challenge boundary')
        district, name, instance = parse_trigger(bytes.fromhex(fields[shared.CHALLENGE_BOUNDARY]['data']), data.binary)
        if instance not in volumes:
            raise ValueError(f'the boundary {name} is not in the mission package')
        boundary = dict(name=volumes[instance]['name'], id='%016x' % instance, volume=volumes[instance])

    tested = name_volumes(rows, volumes, district)
    title = fields[shared.TITLE]['data']
    flow = bytes.fromhex((fields.get(shared.OBJECTIVE_FLOW) or {}).get('data') or '')
    tracked = reference(fields.get(shared.TRACK_UNIQUE_TRICK_GROUP))
    highlight = (fields.get(shared.HIGHLIGHT) or {}).get('data')
    return dict(
        id=key, family=FAMILIES[kind][1], source='disc', map=map_name, district=district,
        title_id=title, title=texts.get(title), description_id=(fields.get(shared.DESCRIPTION) or {}).get('data') or None,
        challenge_type=kind, location=location, start=start, boundary=boundary,
        sign_up_radius=shared.radius(fields, shared.SIGN_UP_RADIUS), discovery_radius=shared.radius(fields, shared.DISCOVERY_RADIUS),
        # The setup timer runs for PrefilmTime as soon as the player stands at the start.
        countdown_delay=0.0, prefilm_time=0.0 if anywhere else real(fields, shared.PREFILM_TIME),
        film_timer=True, total_film_time=real(fields, shared.TOTAL_FILM_TIME), film_low_limit=short(fields, shared.FILM_LOW_LIMIT),
        out_of_bounds_time=out_of_bounds(fields), time_before_replay=real(fields, shared.TIME_BEFORE_REPLAY),
        allow_player_bail=flag(fields, shared.ALLOW_PLAYER_BAIL), allow_objective_failure=flag(fields, shared.ALLOW_OBJECTIVE_FAILURE),
        allow_session_markers=flag(fields, shared.ALLOW_SESSION_MARKERS), spawn_offboard=flag(fields, shared.SPAWN_OFFBOARD),
        reset_objectives_on_marker=flag(fields, shared.RESET_OBJECTIVES_ON_MARKER),
        # The pros who ride along are not converted; an unknown rider would stop the challenge.
        competitors=[], riders=riders(data, fields),
        reward=shared._u32(fields.get(REWARD)), standing=standing(data, fields, names), intro=[],
        track_unique_trick_group='%016x' % tracked if tracked else None,
        objective_flow=list(struct.unpack_from('>II', flow)) if len(flow) >= 8 else [0, 1], **shared.objective_listing(fields),
        owned_points=0, killed_points=0, objectives=dict(owned=rows, killed=[]), objective_volumes=tested,
        highlight=shared.highlight_definition(bytes.fromhex(highlight), data.binary) if highlight else None,
        central_messages={k: v for k, v in ((k, (fields.get(f) or {}).get('data')) for k, f in shared.CENTRAL_MESSAGES.items()) if v},
        **shared.manual_connector(world, fields, data.binary, volumes.get))


def out_of_bounds(fields):
    """Whole seconds or a float, by the field's type."""
    field = fields.get(shared.OUT_OF_BOUNDS_TIME)
    if not field:
        return None
    value = shared._u32(field)
    return float(value) if value < 0x10000 else real(fields, shared.OUT_OF_BOUNDS_TIME)


def challenges(data, locators, package, map_name, texts=None, names=None):
    """({'films': rows, 'photos': rows}, {id: why} of those left out)."""
    found, failed = {'films': [], 'photos': []}, {}
    for key, kind in keys(data).items():
        try:
            row = challenge(data, key, kind, locators, package, map_name, texts or {}, names or {})
            found[FAMILIES[kind][0]].append(row)
        except (ValueError, KeyError, struct.error) as error:
            failed[key] = str(error)
    return found, failed


def packages(game_root, work):
    """The reader `challenge` takes: a mission package's volumes by instance id and its locators by name."""
    if str(skate2_challenges.MAP_TOOLS) not in sys.path:
        sys.path.insert(0, str(skate2_challenges.MAP_TOOLS))
    from tools.asset_pipeline.map_volumes import stream_arenas
    from tools.asset_pipeline.teleports import location_records, locator_slots
    volumes = skate2_challenges.packages(game_root, work)
    missions = Path(work) / skate2_challenges.MISSIONS
    folders = {Path(e.path).parent.name.casefold(): Path(e.path).parent.name for e in
               open_big(Path(game_root) / 'data/content/missions.big').entries
               if e.path.lower().startswith(skate2_challenges.MISSIONS)}

    @functools.cache
    def read(name):
        found = volumes(name)
        if found is None:
            return None
        places = {}
        for _, _, arena in stream_arenas(missions / folders[name]):
            for record in location_records(arena):
                places[record['locator']] = record['matrix'], locator_slots(arena, record['locator']) or []
        return found, places
    return read


def add_trick_groups(data, collections):
    """The goals name trick groups that are only in ChallengeCore; the engine reads them from the skater's collections."""
    have = {shared.key_hash(row['key']) for row in collections if shared.key_hash(row['class']) == TRICK_GROUPS}
    rows = [row for (cls, key), row in data.rows.items() if shared.key_hash(cls) == TRICK_GROUPS and key not in have]
    collections += rows
    return len(rows)


def convert(game_root, assets, work, map_name, report=print):
    """Adds `films` and `photos` to private/challenges.json and the trick groups to private/stock/skater-collections.json."""
    private = Path(assets) / 'private'
    path, stock = private / 'challenges.json', private / 'stock/skater-collections.json'
    document, converted = (json.loads(p.read_text(encoding='utf-8')) for p in (path, stock))
    names = {shared.key_hash(row['key']): row['key'] for row in converted['collections'] if shared.key_hash(row['class']) == CHARACTERS}
    try:
        texts = json.loads((private / 'menu-movies/shared.json').read_text(encoding='utf-8'))['language']
    except (OSError, KeyError, ValueError):
        texts = {}
    Path(work).mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='films-', dir=work) as folder:
        folder = Path(folder)
        data = skate2_challenges.read_challenges(game_root, folder)
        found, failed = challenges(data, skate2_places.locators(game_root), packages(game_root, folder), map_name, texts, names)
    if add_trick_groups(data, converted['collections']):
        atomic_json(stock, converted)
    for key, why in failed.items():
        report(f'Challenge {key} is left out: {why}')
    atomic_json(path, {**document, **found})
    count = {name: len(rows) for name, rows in found.items()}
    report(f"{count['films']} film and {count['photos']} photo challenges converted, {len(failed)} left out")
    return found
