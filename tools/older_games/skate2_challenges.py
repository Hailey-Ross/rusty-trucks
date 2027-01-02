"""Skate 2's Own the Spot challenges: private/challenges.json in the form Skate 3's exporter writes
(asset_pipeline/challenges.py, docs/hails-additions/42-challenges.md).

Skate 2 keeps every challenge in one vault, ChallengeCore. A challenge is three rows of one name: `challenges` (the
scores, boundaries and texts), `challenge_global_data` (the type and the sign-up locator) and the parameters. Its volumes
are in the mission package the row names, else in the one with the challenge's own name.
"""
import functools
import json
import sys
import tempfile
from pathlib import Path

from tools.asset_pipeline import challenges as shared
from tools.asset_pipeline.teleporters import parse_trigger
from tools.asset_pipeline.teleports import cstring
from tools.asset_pipeline.vlt import convert as read_vault, hash64, vault

from . import skate2_places
from .big import open_big
from .skate2_map import MAP_TOOLS

FAMILY = 'ownthespot_shared_mlui'   # the offline ones; the online `spot_battle` rows take turns between players
SCHEMA, CHALLENGES = 'data/db/skater', 'data/db/ChallengeCore'
MISSIONS = 'data/content/missions/'
OWNED, KILLED = shared.POINTS, 'Hash_%016X' % hash64('KilledItScore')
ENTERED = 'ObjectiveTrigger.EnteredVolume'
# eTriggerActivationMode: this game's wipeout and sequence are one lower than Skate 3's, which the engine reads.
ACTIVATION = {0: 0, 3: 4, 4: 5}


class Vault:
    """The rows of ChallengeCore by (class, key hash), with every field under its hash."""

    def __init__(self, rows, binary):
        self.rows, self.binary = {}, binary
        for row in rows:
            fields = {'Hash_%016X' % shared.key_hash(name): value for name, value in row['fields'].items()}
            self.rows.setdefault((row['class'], shared.key_hash(row['key'])), {**row, 'fields': fields})

    def chain(self, cls, key):
        seen, ref = set(), (cls, shared.key_hash(key))
        while ref in self.rows and ref not in seen:
            seen.add(ref)
            yield self.rows[ref]
            parent = self.rows[ref]['parent']
            ref = (cls, shared.key_hash(parent) if parent else None)

    def fields(self, cls, key):
        """The row's fields, then its parents'."""
        merged = {}
        for row in self.chain(cls, key):
            for name, value in row['fields'].items():
                merged.setdefault(name, value)
        return merged

    def text(self, field):
        return cstring(self.binary, int(field['data'][:8], 16)).decode('utf-8') if field else ''

    def own_the_spots(self):
        family = hash64(FAMILY)
        return [row['key'] for (cls, key), row in self.rows.items() if cls == shared.CHALLENGE and key != family
                and any(shared.key_hash(parent['key']) == family for parent in self.chain(cls, row['key']))]


def entered_volumes(condition):
    """The EnteredVolume calls of a translated condition, in reading order."""
    if isinstance(condition, dict):
        if condition.get('api') == ENTERED:
            yield condition
        condition = list(condition.values())
    if isinstance(condition, list):
        for part in condition:
            yield from entered_volumes(part)


def objectives(data, fields, volumes, district):
    """(the objective rows, the instance ids of the volumes that complete them). This game's scripts name a volume by its id,
    mostly as a bare number; the engine finds it by the `DISTRICT|name` beside the id, so both are written as text."""
    rows, spots = shared.objective_rows(data.rows, shared.refs(fields.get(shared.OBJECTIVES)), data.binary), []
    for row in rows:
        if row['activation'] not in ACTIVATION:
            raise ValueError(f"{row['key']}: activation mode {row['activation']} is not known")
        row['activation'] = ACTIVATION[row['activation']]
        for call in entered_volumes(row['condition']):
            instance = int(call['args'][0]['lit'])
            if instance not in volumes:
                raise ValueError(f'the spot volume {instance:016x} is not in the mission package')
            call['args'] = [{'lit': str(instance)}, {'lit': f"{district}|{volumes[instance]['name']}"}]
            if instance not in spots:
                spots.append(instance)
    if not spots:
        raise ValueError('no objective names a spot volume')
    return rows, spots


def challenge(data, key, locators, package, map_name, texts):
    """One challenges.json row. `package(name)` gives a mission package's {instance id: volume}, or None."""
    fields, world, params = (data.fields(cls, key) for cls in (shared.CHALLENGES_CLASS, shared.CHALLENGE, shared.PARAMS))

    def place(field):
        name = data.text(field)
        if name not in locators:
            raise ValueError(f'the locator {name or "(none)"} is not on the disc')
        return dict(locator=name, matrix=locators[name])

    def volume(instance, name=None):
        if instance not in volumes:
            raise ValueError(f'the volume {name or "%016x" % instance} is not in the mission package')
        return dict(name=volumes[instance]['name'], id='%016x' % instance, volume=volumes[instance])

    def required(name, value):
        if value is None:
            raise ValueError(f'no {name}')
        return value

    location = place(shared.location_field(world))
    hulls, volumes = shared.required_hulls(fields, data.binary) or [key.casefold()], {}
    for hull in hulls:
        found = package(hull)
        if found is None:
            raise ValueError(f'the mission package {hull} is not on the disc')
        volumes.update(found)
    (district, *boundary), (_, *scoring) = (
        parse_trigger(bytes.fromhex(required(name, fields.get(field))['data']), data.binary)
        for name, field in (('challenge boundary', shared.TRIGGER_BOUNDARY), ('scoring boundary', shared.SCORING_BOUNDARY)))
    rows, spots = objectives(data, fields, volumes, district)
    title = (fields.get(shared.TITLE) or {}).get('data') or None
    found = dict(
        id=key, family='own_the_spots', source='disc', map=map_name, district=district, title_id=title, title=texts.get(title),
        description_id=(fields.get(shared.DESCRIPTION) or {}).get('data') or None,
        objectives_enabled=bool(shared._bool(params.get(shared.OBJECTIVES_ENABLED))),
        boundary=volume(*reversed(boundary)), scoring=volume(*reversed(scoring)), spot=volume(spots[0]),
        start=place(fields[shared.START]) if shared.START in fields else location, location=location,
        sign_up_radius=required('sign-up radius', shared.radius(fields, shared.SIGN_UP_RADIUS)),
        discovery_radius=required('discovery radius', shared.radius(fields, shared.DISCOVERY_RADIUS)),
        owned_points=required('owned score', shared._u32(fields.get(OWNED))),
        killed_points=required('killed score', shared._u32(fields.get(KILLED))),
        challenge_type=shared._u32(world.get(shared.CHALLENGE_TYPE)),
        out_of_bounds_time=shared._u32(fields.get(shared.OUT_OF_BOUNDS_TIME)),
        return_to_area_message=(fields.get(shared.RETURN_MESSAGE) or {}).get('data') or None,
        # One list on the disc serves both scores.
        objectives=dict(owned=rows, killed=rows),
        **shared.manual_connector(world, params, data.binary, volumes.get))
    if spots[1:]:
        found['other_spots'] = [volume(instance) for instance in spots[1:]]
    return found


def challenges(data, locators, package, map_name, texts=None):
    """(the rows that decode, {id: why} of the others)."""
    found, failed = [], {}
    for key in sorted(data.own_the_spots()):
        try:
            found.append(challenge(data, key, locators, package, map_name, texts or {}))
        except (ValueError, KeyError) as error:
            failed[key] = str(error)
    return found, failed


def read_challenges(game_root, work):
    archive = open_big(Path(game_root) / 'data/db/db.big')
    wanted = {f'{stem}{suffix}'.lower() for stem in (SCHEMA, CHALLENGES) for suffix in ('.vlt', '.bin')}
    archive.extract_entries([e for e in archive.entries if e.path.lower() in wanted], work)
    return Vault(read_vault(work / SCHEMA, work / CHALLENGES, ())['collections'], bytes(vault(work / CHALLENGES)[1]))


def packages(game_root, work):
    """The reader `challenge` takes: a mission package's volumes by instance id."""
    if str(MAP_TOOLS) not in sys.path:
        sys.path.insert(0, str(MAP_TOOLS))
    from tools.asset_pipeline.map_volumes import district_volumes
    archive, folders = open_big(Path(game_root) / 'data/content/missions.big'), {}
    for entry in archive.entries:
        if entry.path.lower().startswith(MISSIONS):
            folders.setdefault(entry.path[len(MISSIONS):].split('/')[0].casefold(), []).append(entry)

    @functools.cache
    def read(name):
        # Only the simulation stream holds volumes.
        entries = [e for e in folders.get(name, ()) if Path(e.path).name.startswith('cSim_') or e.path.endswith('_Sim.xst')]
        if not entries:
            return None
        archive.extract_entries(entries, work)
        return {int(v['instance_id'], 16): v for v in district_volumes((work / entries[0].path).parent, strict=False)}
    return read


def convert(game_root, assets, work, map_name, report=print):
    """Writes private/challenges.json; the titles need skate2_screens' output in the same `assets`."""
    private = Path(assets) / 'private'
    try:
        texts = json.loads((private / 'menu-movies/shared.json').read_text(encoding='utf-8'))['language']
    except (OSError, KeyError, ValueError):
        texts = {}
    Path(work).mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='challenges-', dir=work) as folder:
        folder = Path(folder)
        found, failed = challenges(read_challenges(game_root, folder), skate2_places.locators(game_root),
                                   packages(game_root, folder), map_name, texts)
    for key, why in failed.items():
        report(f'Challenge {key} is left out: {why}')
    private.mkdir(parents=True, exist_ok=True)
    (private / 'challenges.json').write_text(json.dumps(
        dict(format=shared.FORMAT, version=shared.VERSION, challenges=found), indent=1), encoding='utf-8')
    report(f'{len(found)} of {len(found) + len(failed)} Own the Spot challenges converted')
    return found
