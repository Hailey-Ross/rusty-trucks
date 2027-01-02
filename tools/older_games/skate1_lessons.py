"""The first Skate's four lessons as `tutorials` rows of private/challenges.json, one goal per step in the order the game
asks for them (docs/hails-additions/65-other-skate-games.md#lessons). Its script holds the checks; the disc the places,
the volumes and the numbers that differ by lesson.
"""
import json
import struct
from pathlib import Path

from tools.asset_pipeline import challenges as shared
from tools.asset_pipeline.objective_lua import translate
from tools.asset_pipeline.teleporters import parse_trigger
from tools.older_games import skate1_challenges as spots
from tools.older_games.skate1_films import FILM_CHECKS, items, mission_volumes

field = shared._field
LESSONS = ('fp_u2_tutorial01', 'fp_u2_tutorial02', 'fp_u2_tutorial04', 'fp_u2_tutorial05')
SPOTS, GRIND_LENGTH = 'OTSSpotVolumes', field('ProGrindMeasurement')
IN_ORDER = [1, 1]   # ObjectiveFlow: one goal at a time
TEXT = 'ID_CAMERAMAN_TUTORIAL_'
# The program's own numbers: meters, seconds and degrees a landed air must be above.
HIGH_OLLIE, AIR, GRAB, SPIN = 0.6, 0.75, 0.1, 178
TWEAK = 0.25   # TweakThreshold of the air collector's row

LANDED = 'ObjectiveAir.AirCompleted()'


def did(trick):
    return f'ObjectiveTrick.DidSpecificTrickThisFrame("{trick}")'


def either_foot(regular, goofy):
    """A flick to one side is another trick for each lead foot."""
    return (f'((ObjectiveSkater.IsRegular() and {did(regular)}) or (ObjectiveSkater.IsGoofy() and {did(goofy)}))')


def above(call, value):
    return f'{LANDED} and ObjectiveAir.{call}() > {value}'


def steps(key, pushes, ledges, grind):
    """[(objective text, its value, check)]"""
    return {
        LESSONS[0]: lambda: [
            ('01_OBJ1', None, f'ObjectiveSkater.GetNumPushes() >= {pushes}'),
            ('01_OBJ8', None, did('ollie')),
            ('01_OBJ2', None, f'{did("ollie")} and {above("GetLastAirHeight", HIGH_OLLIE)}'),
            ('01_OBJ3', None, either_foot('heelflip', 'kickflip')),
            ('01_OBJ6', None, either_foot('kickflip', 'heelflip')),
            ('01_OBJ4', None, either_foot('fspopshuvit', 'popshuvit')),
            ('01_OBJ7', None, either_foot('popshuvit', 'fspopshuvit'))],
        LESSONS[1]: lambda: [('02_OBJ1', None, f'{LANDED} and ({" or ".join(ledges)})')],
        LESSONS[2]: lambda: [
            ('04_OBJ1', None, above('GetLastAirSeconds', AIR)),
            ('04_OBJ2', None, above('GetLastGrabSeconds', GRAB)),
            ('04_OBJ3', None, above('GetLastSpinDegrees', SPIN)),
            ('04_OBJ4', None, f'{above("GetLastTweak", TWEAK)} and ObjectiveAir.GetLastGrabSeconds() > 0')],
        LESSONS[3]: lambda: [('05_OBJ2', 2, f'ObjectiveGrind.GetNumGrindsOver({grind}) >= 2')],
    }[key]()


def lesson(data, key, locators, volumes, map_name, texts):
    fields = data.fields(shared.CHALLENGES_CLASS, key)
    locator = data.text(shared.location_field(fields))
    if locator not in locators:
        raise ValueError(f'the location {locator or "(none)"} is not on the disc')
    ledges = []
    # The other lessons list spots too, which their checks never ask for.
    for raw in items(fields, field(SPOTS)) if key == LESSONS[1] else ():
        district, label, instance = parse_trigger(bytes.fromhex(raw), data.binary)
        if instance not in volumes:
            raise ValueError(f'the spot {label} is not in the city')
        ledges.append(f'ObjectiveTrigger.IsInVolume("{instance}", "{district}|{volumes[instance]["name"]}")')
    grind = fields.get(GRIND_LENGTH)
    goals = steps(key, shared._u32(fields.get(shared.POINTS)), ledges,
                  round(struct.unpack('>f', bytes.fromhex(grind['data'][:8]))[0], 4) if grind else 0)
    place, title = dict(locator=locator, matrix=spots.spawn(locators, locator)), (fields.get(shared.TITLE) or {}).get('data')
    return dict(
        id=key, family='tutorial', source='disc', map=map_name, district=None, title_id=title, title=texts.get(title),
        description_id=(fields.get(shared.DESCRIPTION) or {}).get('data') or None, start=place, location=place,
        sign_up_radius=shared.radius(fields, shared.SIGN_UP_RADIUS) or 3.0, discovery_radius=None, offered=True, persistent=True,
        objective_flow=IN_ORDER,
        objectives=[dict(key=f'{key}_{n}', condition=translate(f'do return {check} end'), title_id=TEXT + text,
                         title_arg=None if value is None else str(value), display_in_hud=True, activation=0,
                         triggers=[i in FILM_CHECKS for i in range(spots.TRIGGERS)])
                    for n, (text, value, check) in enumerate(goals)])


def convert(game_root, assets, map_name, report=print):
    """Adds `tutorials` to the private/challenges.json that skate1_challenges.convert wrote."""
    private = Path(assets) / 'private'
    try:
        texts = json.loads((private / 'menu-movies/shared.json').read_text(encoding='utf-8'))['language']
    except (OSError, KeyError, ValueError):
        texts = {}
    data, locators = spots.read_challenges(game_root), spots.read_locators(game_root)
    volumes = mission_volumes(game_root, spots.read_volumes(game_root))
    found = []
    for key in LESSONS:
        try:
            found.append(lesson(data, key, locators, volumes.get(key, {}), map_name, texts))
        except (ValueError, KeyError) as error:
            report(f'Lesson {key} is left out: {error}')
    path = private / 'challenges.json'
    file = json.loads(path.read_text(encoding='utf-8'))
    file['tutorials'] = found
    path.write_text(json.dumps(file, indent=1), encoding='utf-8')
    report(f'{len(found)} of {len(LESSONS)} lessons converted')
    return found
