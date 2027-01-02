"""The first Skate's follow missions as Skate 3's `follow_the_leaders` rows of private/challenges.json
(docs/hails-additions/65-other-skate-games.md#follow-missions): stay near the leader and ride into the destination.
"""
import json
from pathlib import Path

from tools.asset_pipeline import challenges as shared
from tools.asset_pipeline.objective_lua import translate
from tools.asset_pipeline.teleporters import parse_trigger
from tools.older_games import skate1_challenges as spots
from tools.older_games.skate1_films import MESSAGES, items, mission_volumes

field = shared._field
FOLLOW = 0x17
DESTINATION, TOO_FAR = field('FollowTheLeaderDestinationBoundary'), field('FollowTheLeaderFailureDistance')
PLAYER_START, LEADER_START = field('FollowerSpawnLocation'), field('LeaderSpawnLocation')
GOAL = 'Hash_B1175B0D6C12C680'
COMPETITORS = 'Competitors'
# The script holds both riders this long before the three second countdown (seconds).
HELD, EVERY_TICK = 1.0, 12
TEST_MISSIONS = ('jw_', 'follow_template')   # left on the disc by its makers


def goal(key, district, destination, limit, title):
    """Ride into the destination; the leader farther away than `limit` meters fails it."""
    enter = f'ObjectiveTrigger.EnteredVolume("{int(destination["id"], 16)}", "{district}|{destination["name"]}")'
    always = translate('do return true end')
    return dict(
        key=f'{key}_0', condition=translate(f'do return {enter} end'), title_id=title, title_arg=None, display_in_hud=True,
        activation=0, triggers=[i == EVERY_TICK for i in range(spots.TRIGGERS)], points_valid=always, failure_first=True,
        failures_inline=[dict(condition=translate(f'do return Leader.GetDistanceToNearestAISkater() > {limit} end'), text=None)])


def mission(data, key, locators, volumes, map_name, texts):
    fields = data.fields(shared.CHALLENGES_CLASS, key)

    def place(name, raw):
        locator = data.text(raw)
        if locator not in locators:
            raise ValueError(f'the {name} {locator or "(none)"} is not on the disc')
        matrix = spots.spawn(locators, locator) if name == 'start' else locators[locator]
        return dict(locator=locator, matrix=matrix)

    district, label, instance = parse_trigger(bytes.fromhex(fields[DESTINATION]['data']), data.binary)
    if instance not in volumes:
        raise ValueError(f'the destination {label} is not in the city')
    destination = dict(name=volumes[instance]['name'], id='%016x' % instance, volume=volumes[instance])
    leaders = [data.text(dict(data=raw[:8])) for raw in items(fields, field(COMPETITORS))]
    if not leaders or not leaders[0]:
        raise ValueError('no leader')
    start, title = place('start', fields.get(PLAYER_START)), (fields.get(shared.TITLE) or {}).get('data')
    start['slots'] = [start['matrix'], place('leader start', fields.get(LEADER_START))['matrix']]
    limit = shared._u32(fields.get(TOO_FAR))
    text = lambda name: (fields.get(name) or {}).get('data') or None
    return dict(
        id=key, family='follow_the_leaders', source='disc', map=map_name, district=district, title_id=title,
        title=texts.get(title), description_id=text(shared.DESCRIPTION), challenge_type=FOLLOW,
        location=place('location', shared.location_field(fields)), discovery_radius=None,
        sign_up_radius=shared.radius(fields, shared.SIGN_UP_RADIUS) or 3.0, start=start,
        max_follow_distance=float(limit), countdown_delay=HELD, allow_player_bail=True, reset_ai_on_bail=False,
        competitors=[dict(character=leaders[0], kind=0)], ai_paths=dict(names=[], all_paths=True, param=0),
        objective_volumes=[destination],
        objectives=dict(owned=[goal(key, district, destination, limit, text(GOAL))], killed=[]), central_messages=MESSAGES)


def follows(data):
    """The missions that name their own destination; the disc also holds templates that only inherit one."""
    return sorted(row['key'] for (cls, _), row in data.rows.items()
                  if cls == shared.CHALLENGES_CLASS and DESTINATION in row['fields']
                  and shared._u32(data.fields(cls, row['key']).get(shared.CHALLENGE_TYPE)) == FOLLOW
                  and not row['key'].startswith(TEST_MISSIONS))


def convert(game_root, assets, map_name, report=print):
    """Adds `follow_the_leaders` to the private/challenges.json that skate1_challenges.convert wrote."""
    private = Path(assets) / 'private'
    try:
        texts = json.loads((private / 'menu-movies/shared.json').read_text(encoding='utf-8'))['language']
    except (OSError, KeyError, ValueError):
        texts = {}
    data, locators = spots.read_challenges(game_root), spots.read_locators(game_root)
    volumes, found = mission_volumes(game_root, spots.read_volumes(game_root)), []
    wanted = follows(data)
    for key in wanted:
        try:
            found.append(mission(data, key, locators, volumes.get(key, {}), map_name, texts))
        except (ValueError, KeyError, TypeError) as error:
            report(f'Follow mission {key} is left out: {error}')
    path = private / 'challenges.json'
    file = json.loads(path.read_text(encoding='utf-8'))
    file['follow_the_leaders'] = found
    path.write_text(json.dumps(file, indent=1), encoding='utf-8')
    report(f'{len(found)} of {len(wanted)} follow missions converted')
    return found
