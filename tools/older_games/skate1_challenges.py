"""The first Skate's Own the Spot challenges: private/challenges.json in the form Skate 3's exporter writes
(asset_pipeline/challenges.py, docs/hails-additions/42-challenges.md).

A challenge is one `challenges` row of skater.vlt. Its places are in BAM.loc, its volumes in the city's own arenas, and
what wins it is Lua beside the row (`entered_trick_boundary` / `sequencecomplete`), the same for every spot.
"""
import functools
import json
import struct
import sys
from pathlib import Path

from tools.asset_pipeline import challenges as shared
from tools.asset_pipeline.objective_lua import translate
from tools.asset_pipeline.teleporters import parse_trigger
from tools.asset_pipeline.vlt import convert as read_vault, hash64, vault

from . import skate1_streams
from .skate2_challenges import Vault
from .skate2_map import MAP_TOOLS, TOOLS

# The single-player ones; `ownthespot_multi` holds the same spots for players who take turns.
FAMILY = 'ownthespot_single'
SETTINGS, STREAM, CITY = 'data/db/skater', 'data/content/world/stream', 'BAM'
ENTERED, INSIDE = 'ObjectiveTrigger.EnteredVolume', 'ObjectiveTrigger.IsInVolume'
SPOT_VOLUMES = 'Hash_%016X' % hash64('OTSSpotVolumes')
LOCATIONS = 0xEB0009
# Riders without a place of their own line up this far apart, along the world's Z (meters).
APART = 5.0
SEQUENCE, SEQUENCE_ENDS, TRIGGERS = 5, 1, 14   # eTriggerActivationMode, and the message byte that checks the row


def own_the_spots(data):
    family = hash64(FAMILY)
    parents = {shared.key_hash(row['parent']) for row in data.rows.values() if row['parent']}
    return [row['key'] for (cls, key), row in data.rows.items() if cls == shared.CHALLENGES_CLASS and key not in parents
            and any(shared.key_hash(parent['key']) == family for parent in data.chain(cls, row['key']))]


def objective(key, district, scoring, spots):
    """The script's rule as one objective row: a line that ends inside the scoring boundary and touched every spot volume."""
    def call(api, volume):
        return f"{api}(\"{int(volume['id'], 16)}\", \"{district}|{volume['name']}\")"

    touched = ' and '.join(f'({call(ENTERED, v)} or {call(INSIDE, v)})' for v in spots)
    return dict(
        key=f'{key}_0', condition=translate(f'do return {call(INSIDE, scoring)} and {touched} end'),
        points_valid=translate('do return ObjectivePoints.IsSequenceNewlyCompletePoints() end'),
        activation=SEQUENCE, triggers=[i == SEQUENCE_ENDS for i in range(TRIGGERS)])


def challenge(data, key, locators, volumes, map_name, texts, scored=True):
    """One challenges.json row. `volumes` is {instance id: volume} of the city. Without `scored` the boundary scores: the
    script of such a challenge never asks for the row's own scoring boundary, and some name one that is not there."""
    fields = data.fields(shared.CHALLENGES_CLASS, key)

    def required(name, value):
        if value is None:
            raise ValueError(f'no {name}')
        return value

    def place(name, field):
        locator = data.text(required(name, field))
        if locator not in locators:
            raise ValueError(f'the {name} {locator or "(none)"} is not on the disc')
        matrix = spawn(locators, locator) if name == 'start' else locators[locator]
        return dict(locator=locator, matrix=matrix)

    def volume(name, raw):
        district, label, instance = parse_trigger(bytes.fromhex(raw), data.binary)
        if instance not in volumes:
            raise ValueError(f'the {name} {label} is not in the city')
        return district, dict(name=volumes[instance]['name'], id='%016x' % instance, volume=volumes[instance])

    if shared._bool(fields.get(shared.DEBUG_ONLY)):
        raise ValueError('the game keeps it for debugging')
    district, boundary = volume('challenge boundary', required('challenge boundary', fields.get(shared.TRIGGER_BOUNDARY))['data'])
    _, scoring = (volume('scoring boundary', required('scoring boundary', fields.get(shared.SCORING_BOUNDARY))['data'])
                  if scored else (district, boundary))
    items = ((fields.get(SPOT_VOLUMES) or {}).get('array') or {}).get('items') or []
    spots = [volume('spot volume', item)[1] for item in items]
    if not spots:
        raise ValueError('no spot volume')
    # Inside this distance of its location the challenge runs; leaving ends it (823d10a8, a box of this half size).
    reach = required('radius', shared.radius(fields, shared.SIGN_UP_RADIUS))
    title = (fields.get(shared.TITLE) or {}).get('data') or None
    found = dict(
        id=key, family='own_the_spots', source='disc', map=map_name, district=district, title_id=title, title=texts.get(title),
        description_id=(fields.get(shared.DESCRIPTION) or {}).get('data') or None,
        boundary=boundary, scoring=scoring, spot=spots[0],
        start=place('start', fields.get(shared.START)), location=place('location', shared.location_field(fields)),
        sign_up_radius=reach, discovery_radius=reach,
        owned_points=required('score', shared._u32(fields.get(shared.POINTS))),
        killed_points=0,   # this game has one score
        # Its script: riding into the boundary starts it, and a score must be above the target, not equal to it.
        starts_in_boundary=True, beat_points=True,
        challenge_type=shared._u32(fields.get(shared.CHALLENGE_TYPE)),
        objectives=dict(owned=[objective(key, district, scoring, spots)], killed=[]),
        # Manuals hold a line together inside the spot volumes only.
        manuals_connect=False, connector_volumes=spots)
    if spots[1:]:
        found['other_spots'] = spots[1:]
    return found


def challenges(data, locators, volumes, map_name, texts=None):
    """(the rows that decode, {id: why} of the others)."""
    found, failed = [], {}
    for key in sorted(own_the_spots(data)):
        try:
            found.append(challenge(data, key, locators, volumes, map_name, texts or {}))
        except (ValueError, KeyError) as error:
            failed[key] = str(error)
    return found, failed


def read_challenges(game_root):
    settings = Path(game_root) / SETTINGS
    return Vault(read_vault(settings, settings, ())['collections'], bytes(vault(settings)[1]))


class Locators(dict):
    """{name: matrix}; `grids` has the places riders start from, of the locators that list them."""
    grids = {}


def places(locators, name, riders):
    """Where the riders who start at a locator stand, the player first."""
    grid, at = getattr(locators, 'grids', {}).get(name) or (), locators[name]
    first = grid[0] if grid else at
    return [grid[n] if n < len(grid) else [*first[:3], [first[3][0], first[3][1], first[3][2] - APART * n, *first[3][3:]]]
            for n in range(riders)]


def spawn(locators, name):
    return places(locators, name, 1)[0]


def grids(assets):
    """{locator: its places} from the location tables of the city's stream; the layout is Skate 3's."""
    from tools.asset_pipeline.teleports import location_records, matrix, sections
    found = {}
    for raw in assets:
        for base, _, _, _, _, kind in sections(raw):
            if kind != LOCATIONS:
                continue
            count, _, _, start, _ = struct.unpack_from('>5I', raw, base)
            names = {row['source_offset']: row['locator'] for row in location_records(raw)}
            for at in range(base + start, base + start + count * 128, 128):
                many, table = struct.unpack_from('>2I', raw, at + 96)
                if many:
                    found[names[at]] = [matrix(raw, base + table + n * 0x70).tolist() for n in range(many)]
    return found


@functools.lru_cache(maxsize=1)
def read_locators(game_root):
    from tools.asset_pipeline.dlc import sim_locations
    found = Locators(sim_locations((Path(game_root) / STREAM / f'{CITY}.loc').read_bytes()))
    found.grids = grids(asset.data for asset in city(game_root))
    return found


def city(game_root):
    for path in (TOOLS / 'vendor/utt', MAP_TOOLS):
        if str(path) not in sys.path:
            sys.path.insert(0, str(path))
    return skate1_streams.load(Path(game_root) / STREAM, CITY)[0]


def city_volumes(assets):
    """{instance id: volume} of every named trigger volume in the stream `assets`; the layout is Skate 3's."""
    from tools.asset_pipeline.map_volumes import arena_volumes
    return {int(volume['instance_id'], 16): {**volume, 'arena': '%016x' % asset.record.asset_id}
            for asset in assets for volume in arena_volumes(asset.data, strict=False)}


def read_volumes(game_root):
    return city_volumes(city(game_root))


def convert(game_root, assets, work, map_name, report=print):
    """Writes private/challenges.json; the titles need skate1_screens' output in the same `assets`."""
    private = Path(assets) / 'private'
    try:
        texts = json.loads((private / 'menu-movies/shared.json').read_text(encoding='utf-8'))['language']
    except (OSError, KeyError, ValueError):
        texts = {}
    found, failed = challenges(read_challenges(game_root), read_locators(game_root), read_volumes(game_root), map_name, texts)
    for key, why in failed.items():
        report(f'Challenge {key} is left out: {why}')
    private.mkdir(parents=True, exist_ok=True)
    (private / 'challenges.json').write_text(json.dumps(
        dict(format=shared.FORMAT, version=shared.VERSION, challenges=found), indent=1), encoding='utf-8')
    report(f'{len(found)} of {len(found) + len(failed)} Own the Spot challenges converted')
    return found
