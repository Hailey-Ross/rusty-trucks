"""The first Skate (2007, Xbox 360) version of skate2_core.core(): settings, animations, state graphs and cameras.

core(game_root, out) writes below out/assets/private. The camera shots: Ported from Skate 3 Remaster's old_cameras.py
(MIT, docs/licenses/skate-3-remaster-MIT.txt, Copyright (c) 2026 Skate 3 Remaster contributors).
"""
import json
import math
import re
import struct
from pathlib import Path

from tools.asset_pipeline import install as engine, physics_skeleton, vlt
from tools.owned_game.binary import FormatError

from . import skate1_graphs
from .big import open_big
from .skate2_core import extract
from .skate2_rows import TENTH_WEIGHT, value

# Names the vault only holds the hashes of, besides the pipeline's list.
NAMES = ('fe_sfx', 'big_black', 'female', 'pipes', 'colin_mckay', 'tricks', 'replay', 'debug', 'megapark', 'transition')
ANIMATIONS = ('data/anim/animationDB.abin', 'data/anim/OnBoard.abin')
STICKS = ('skater', 'skater90', 'skaterN90', 'skater_air', 'skaterls')
# Finger flips and steps on foot came later: files without a pattern.
NO_STICKS = ('skater_fingerflip', 'skaterstep')
NO_PATTERNS = 'global_tolerance_dist 0\n'

SCRIPTS = 'data/script/camera/'
CAMERA_GRAPH, CAMERA_SHOTS = 'Default_cameragraph', 'Default_definitions.lua'
SHOT = re.compile(r'^[ \t]*Shot[ \t]*\{(.*?)\}', re.M | re.S)
ENTRY = re.compile(r'(\w+)\s*=\s*("[^"]*"|[^\s,}]+)')
REFERENCE, NO_REFERENCE = 'Attrib::RefSpec', '0' * 16
NUMBERS = {
    'ArmLength': 'PositionDistance', 'LensLength': 'FramingLensLength', 'DirectionSmoothing': 'SmoothingDirection',
    'ElevationSmoothing': 'SmoothingElevation', 'PanSmoothing': 'SmoothingYaw', 'TiltSmoothing': 'SmoothingPitch',
    'HeadWeight': 'ReferenceWeightHead', 'HipsWeight': 'ReferenceWeightHips', 'GrindWeight': 'ReferenceWeightGrind',
    'COMWeight': 'ReferenceWeightCOM', 'BoardWeight': 'ReferenceWeightBoard',
    'TrajectoryWeight': 'ReferenceWeightTrajectory', 'AnchorWeight': 'ReferenceWeightAnchor',
    'ShotBlur': 'FXBlurShot', 'TransitionBlur': 'FXBlurTransition', 'Opacity': 'FXSubjectOpacity',
    'TransitionTime': 'TransitionTime', 'BlendPoint1': 'BlendPoint1', 'BlendPoint2': 'BlendPoint2',
    'BlendPoint3': 'BlendPoint3', 'BlendValue': 'BlendValue', 'BlendSmoothing': 'SmoothingBlendValue',
}
# Radians in the script, degrees in the settings.
ANGLES = {'Heading': 'PositionHeading', 'Elevation': 'PositionElevation', 'FixedDutch': 'FramingRoll',
          'FramingX': 'FramingYaw', 'FramingY': 'FramingPitch', 'WorldHeading': 'WorldHeading'}
SWITCHES = {name: f'Option{name}' for name in (
    'FollowSubjectInAir', 'MirrorForStance', 'SnapToReferencePoint', 'UsePreviousShot')}
CHOICES = {'ShotType': ('ShotType', 'Iris::ShotTypeID'), 'Collision': ('OptionCollisionType', 'Iris::CollisionHint'),
           'Anchor': ('OptionAnchor', 'Iris::AnchorID'), 'CompassNorth': ('OptionCompassNorth', 'Iris::CompassNorthID'),
           'BlendType': ('BlendType', 'Iris::BlendTypeID')}
# What the later cameras can do and the first Skate's cannot.
LATER = {**{name: value(0.0) for name in ('ReferenceWeightFeet', 'ReferenceWeightDampedCOM', TENTH_WEIGHT,
                                          'ReferenceBoardOffset')},
         'OptionUseDropPredictor': value(False), 'OptionUseFreeCamStick': value(False),
         'TransitionTimeUnits': {'type': 'Iris::TransitionTimeType', 'data': '00000000'}}
# Shots the graph asks for by a name the script does not define.
ALIASES = {'low_air': 'lowair'}
# Conditions the engine has under a later name. NOT RETAIL YET: PreviousHeading is the last shot's heading.
CONDITIONS = {'SkaterIsBeingChased': 'SkaterIsUnderThreat', 'PreviousHeading': 'FrontsideAngle'}
# NOT RETAIL YET: a state with a condition the engine does not have is left out.
UNKNOWN_CONDITIONS = ('HeightRelativeToTakeoff',)


def camera_shots(script):
    """The `camera_shots` rows for the shots of Default_definitions.lua."""
    script = re.sub(r'--[^\n]*', '', script)
    shots = {}
    for match in SHOT.finditer(script):
        shot = {name: text.strip('"') for name, text in ENTRY.findall(match[1])}
        name = shot.get('name', '').lower()
        if not name or name in shots:
            raise FormatError(f'Camera shot {name!r} has no name or is defined twice')
        shots[name] = shot
    if not shots:
        raise FormatError('The camera script defines no shots')
    shots |= {alias: shots[name] for alias, name in ALIASES.items() if alias not in shots and name in shots}
    shot_class = f"{vlt.hash64('camera_shots'):016X}"
    rows = []
    for key, shot in shots.items():
        try:
            fields = {name: value(float(shot[source])) for source, name in NUMBERS.items()}
            fields |= {name: value(math.degrees(float(shot[source]))) for source, name in ANGLES.items()}
            fields |= {name: value({'true': True, 'false': False}[shot[source]]) for source, name in SWITCHES.items()}
            fields |= {name: {'type': kind, 'data': f'{int(float(shot[source])):08X}'}
                       for source, (name, kind) in CHOICES.items()}
        except (KeyError, ValueError) as error:
            raise FormatError(f'Camera shot {key}: {error}') from error
        for i in (1, 2, 3):
            child = shot.get(f'BlendShot{i}', '').lower()
            # BL_MegaParkRunIn names shots the script never defines; the graph never picks it.
            target = f'{vlt.hash64(child):016X}' if child in shots else NO_REFERENCE
            fields[f'BlendShot{i}'] = {'type': REFERENCE, 'data': shot_class + target + NO_REFERENCE}
        fields['CollectionName'] = {'type': 'EA::Reflection::Text', 'data': key}
        rows.append({'class': 'camera_shots', 'key': key, 'parent': '', 'source': CAMERA_SHOTS, 'sha256': '',
                     'fields': fields | {name: dict(v) for name, v in LATER.items()}})
    return rows


def _conditions(element):
    tag, attributes, children = element
    if tag == 'condition':
        yield dict(attributes)['name']
    elif tag != 'state':
        for child in children:
            yield from _conditions(child)


def _known(element):
    """The element with the engine's condition names, without the states it cannot decide."""
    tag, attributes, children = element
    if tag == 'condition':
        attributes = [(n, CONDITIONS.get(v, v) if n == 'name' else v) for n, v in attributes]
    kept = [child for child in children if child[0] != 'state'
            or not any(name in UNKNOWN_CONDITIONS for part in child[2] for name in _conditions(part))]
    return [tag, attributes, list(map(_known, kept))]


def camera_graph(read):
    """Default_cameragraph.xml compiled. The disc's file ends without its last closing tag."""
    def closed(name):
        text = re.sub(r'<!--.*?-->', '', read(name), flags=re.S)
        opened = len(re.findall(r'<state\b(?:[^<>"]|"[^"]*")*(?<!/)>', text))
        return text + '</state>' * (opened - text.count('</state>'))

    roots = skate1_graphs.expand(closed, f'{CAMERA_GRAPH}.xml')
    if len(roots) != 1 or roots[0][0] != 'state':
        raise FormatError(f'{CAMERA_GRAPH}: a graph needs one root state')
    return skate1_graphs.encode(_known(roots[0]))


def core(game_root, out, report=print):
    """Returns the converted settings; skate1_rows.fill() adds what the first Skate does not have."""
    big, private = Path(game_root) / 'data/big', Path(out) / 'assets/private'
    stock = private / 'stock'
    report('Extracting animation banks, graphs and gameplay inputs')
    scripts = extract(big / 'miscload.big', stock)
    extract(big / 'miscboot.big', stock, lambda e: e.path.lower() == 'data/config/input.cfg')
    extract(big / 'miscgame.big', stock, lambda e: e.path.lower().startswith('data/camera/'))
    extract(big / 'anim.big', stock)
    (stock / ANIMATIONS[0]).replace(stock / ANIMATIONS[1])
    skate1_graphs.convert(scripts, stock / skate1_graphs.ROOT)
    sticks = stock / 'data/joystick'
    sticks.mkdir(parents=True, exist_ok=True)
    for name in STICKS:
        (sticks / f'{name}.pat').write_bytes((stock / f'data/state/{name}.pat').read_bytes())
    for name in NO_STICKS:
        (sticks / f'{name}.pat').write_text(NO_PATTERNS, encoding='ascii')
    read = skate1_graphs.reader(scripts, SCRIPTS)
    (stock / f'{SCRIPTS}{CAMERA_GRAPH}.stategraph').write_bytes(camera_graph(read))
    report('Converting physics settings')
    names = (engine.TOOLS / 'asset_pipeline/names.txt').read_text(encoding='utf-8').splitlines()
    vault = Path(game_root) / 'data/db/skater'
    converted = vlt.convert(vault, vault, [*names, *NAMES])
    converted['collections'] += camera_shots(read(CAMERA_SHOTS))
    (stock / 'skater-collections.json').write_text(json.dumps(converted), encoding='utf-8')
    skeleton = physics_skeleton.convert(stock / ANIMATIONS[1])
    (stock / 'physics-skeletons.json').write_text(json.dumps(skeleton), encoding='utf-8')
    return converted
