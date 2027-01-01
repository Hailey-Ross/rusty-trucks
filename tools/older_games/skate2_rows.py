"""The settings rows the engine asks for that Skate 2 keeps elsewhere or never had.

Skate 3 moved part of Skate 2's riding settings into `physics_mode`, one row per difficulty. Skate 2 has no difficulties,
so every row gets Skate 2's own values. docs/hails-additions/65-other-skate-games.md#settings-skate-2-does-not-have
"""
import math
import struct

from tools.asset_pipeline.environment import Collections, key_hash

MODES = ('easy', 'normal', 'hardcore', 'motorized', 'test')
FLOAT, BOOLEAN, CURVE = 'EA::Reflection::Float', 'EA::Reflection::Bool', 'Sk8::PointNegGraphData8'
# physics_mode field: the Skate 2 class and field holding its value.
MOVED = {
    'GrindLockDist': ('physics_trajectory', 'GrindLockToCentreDist'),
    'MaxPushDVStart': ('physics_push', 'Hash_76FEEE54A3AD2AF5'),
    'MaxPushDVEnd': ('physics_push', 'Hash_76FEEE54A3AD2AF5'),
    'PumpEffectFactor': ('physics_pumping', 'PumpEffectFactor'),
    'PumpEffectFactorAbsorption': ('physics_pumping', 'PumpEffectFactorAbsorption'),
    'UnintentionalPumpScalar': ('physics_pumping', 'UnintentionalPumpScalar'),
    'Hash_D77AFD320B6241C5': ('physics_pumping', 'Hash_CA49D85FA629F7E7'),
    'Hash_09D1AEE3D7D8A4A7': ('physics_pumping', 'Hash_CED79378356747BD'),
    'Hash_BE3F74F978D777E5': ('physics_jump', 'Hash_BB9E9BAFBA1B29E6'),
    'JumpMinHeight': ('physics_jump', 'Hash_BB9E9BAFBA1B29E6'),
    'JumpMaxHeight': ('physics_jump', 'Hash_0B2454C666410860'),
    'MaxAutoBodySpinSpeed': ('physics_airstates', 'MaxAutoBodySpinSpeed'),
    'Hash_77AFCE78FE1206CA': ('physics_speed_wobble', 'Hash_ED444C4E521926A0'),
    'Wipeout_GroundXZAcceleration': ('physics_wipeout', 'Wipeout_GroundXZAcceleration'),
}
# What Skate 2 always does or never does, as the engine's switch for it.
FIXED = {
    'EasyBodySpins': False,
    'Hash_F8CBC0F5FEF2240E': False,
    'Hash_84CB2F459F3FC811': 0.0,
    'Hash_5B57F2CCCCEEF430': 1.0,
    'Hash_CC890A3BDCF6290A': True,
    'Hash_2B913C786BEFF4CD': True,
    # Vertical speed out of a grind (m/s), one value where Skate 3 has a low and a high one.
    'Hash_3097A69281990652': 2.5,
    'Hash_FA4CDBAE0DFD1FAD': 2.5,
    'Hash_B2B1170AFFC8AC69': 2.61,
    'Hash_1B3E9F9C836D287D': 2.61,
    'Hash_703829BD711E54DE': 2.61,
    'Hash_0F2473E9125079F0': 2.61,
    'PerfectBodyFlips': False,
    'MotorEnabled': False,
    'MotorTopSpeed': 0.0,
    'AutoPushEnabled': False,
    'Hash_5548109D7B0CB70C': False,
    # Inferred: Skate 3's Normal equals Skate 2 in most values, and has these.
    'JumpHeightOverrideEnabled': True,
    'WipeoutCheckForBadLanding': True,
    'Hash_D978550D6DB4E6F7': 1.0,
}
# Single fields Skate 3 added to classes Skate 2 has. A list is a curve that is flat at its one value.
ADDED = {
    'physics_airstates': {'Hash_AA79C93673533C5B': [0.8]},
    'physics_push': {'Hash_501D5581043D7D3C': 0.0},
    # Skate 3's extra sideways push in a slide, by angle and speed: off.
    'physics_slide': {'Hash_DE162591FD9D91D7': [0.0], 'Hash_91282E2CC4252731': [0.0], 'Hash_2AD93E5ABA231D2': [0.0]},
    'rumble': {'Hash_82894E59A97B8A0C': 1.0},
    'physics_wipeout': {'Hash_472174920C68FBE3': 1.0},
    # The blend from a bail back to the animation; 0 calls turns it off.
    'physics_skeleton_drives': {f'Hash_{h}': 0.0 for h in (
        '138976EAF99DF926', 'C313093118C7A83F', '1E6BDF62043784FC', 'BD3E4F132848A588', 'D7652B4B19BB4747', 'C4B564DFD233CF04',
        '14A2DDDD0A35C267', '24D5AA7F214A901C', '6C6CCD16A0A438AD', '7379F8AB250BF611', '28446A9E25DCC04C', 'B59D493B3DB372C8',
        'E1B89BB09D725EEC')},
    # Skate 3's bonus for a clean landing (1.1).
    'Hash_546C36B656038E04': {'Hash_5A2D1476F08690EC': 1.0},
    # Inferred: Skate 2's own query offset and radius, height only.
    'physics_state_offboard_air': {'Hash_AB0D9EAEBFC584E9': 1.12},
}
# Skate 3's second distance tracker, which Skate 2 does not have: both are Skate 2's one.
TRACKERS = {
    'FastSpeedClamp': 'SpeedClamp',
    'Hash_E2D9D0FAAB8CB7F3': 'SmoothingConstant',
    'FastAccelerationClampMax': 'AccelerationClampMax',
}
# The tenth point a camera shot can follow; Skate 2 has nine.
TENTH_WEIGHT = 'Hash_D70C95EDC16A7DFC'
# Skate 3's second set of body spin curves, which Skate 2 does not have: both sets are Skate 2's one.
SPINS = {
    'Hash_BEA30B5DC6AFF26A': 'MaxDeltaVsTime',
    'Hash_3974F0228331EB22': 'DerivativeBodySpinVsTime',
    'Hash_D7C6855B7814D048': 'PropBodySpinVsTime',
}


def value(v):
    if isinstance(v, bool):
        return {'type': BOOLEAN, 'data': '01' if v else '00'}
    if isinstance(v, list):
        level, = v
        points = [0.0, level, 1.0, level, *(i / 7 for i in range(8)), *[level] * 8]
        return {'type': CURVE, 'data': struct.pack('>20f', *points).hex().upper()}
    return {'type': FLOAT, 'data': struct.pack('>f', v).hex().upper()}


def landing_angle(wipeout):
    """Skate 3's `physics_wipeout.Hash_4F08D9BAE6831524` (bail angle by speed along the ground, radians), from Skate 2's
    start and end speed, smallest angle and 0..1 curve between them."""
    number = lambda name: struct.unpack('>f', bytes.fromhex(wipeout[key_hash(name)]['data']))[0]
    start, end, least = map(number, ('Hash_CC33EF985FB17F0D', 'Hash_B1A0D1FF60753B23', 'Hash_7699AD57D67286AC'))
    curve = struct.unpack('>16f', bytes.fromhex(wipeout[key_hash('Hash_D00D6DCAF15848E2')]['data']))
    x = [start + v * (end - start) for v in curve[:8]]
    y = [least + v * (math.pi / 2 - least) for v in curve[8:]]
    return {'type': CURVE, 'data': struct.pack('>20f', x[0], min(y), x[-1], max(y), *x, *y).hex().upper()}


def graph(x, y, limits=None):
    """A curve of 4, 8 or 16 points."""
    low_x, low_y, high_x, high_y = limits or (x[0], min(y), x[-1], max(y))
    return {'type': f'Sk8::PointNegGraphData{len(x)}', 'data': struct.pack(f'>{4 + 2 * len(x)}f', low_x, low_y, high_x, high_y, *x, *y).hex().upper()}


def line(x, points):
    """The curve's value at x."""
    for (ax, ay), (bx, by) in zip(points, points[1:]):
        if x < bx:
            return ay + (by - ay) * max(x - ax, 0.0) / (bx - ax) if bx > ax else by
    return points[-1][1]


def fewer(points, count):
    """Drops the points that change the curve least."""
    points = list(points)
    while len(points) > count:
        points.pop(min(range(1, len(points) - 1), key=lambda i: abs(points[i][1] - line(points[i][0], points[:i] + points[i + 1:]))))
    return points


# Skate 2's top speed on foot (m/s) and how far it goes without the sprint button (share of the stick).
FOOT_SPEED, WALK_LIMIT, FOOT_START = 4.2, 0.85, 0.3
# Skate 2 turns 1.5 times its curve's degrees per second.
FOOT_TURN = 1.5


def on_foot(rows):
    """Skate 3's `physics_biped` and stick curves from Skate 2's own. Skate 2 moves the body with its walking clips, so the
    speeds here are its target speeds. docs/hails-additions/65-other-skate-games.md#walking"""
    def points(cls, name):
        field = rows.resolve(cls, 'default')[0][key_hash(name)]
        data = bytes.fromhex(field['data'])
        v = struct.unpack(f'>{len(data) // 4}f', data)[4 if 'Neg' in field['type'] else 0:]
        return list(zip(v[:len(v) // 2], v[len(v) // 2:]))
    speed = points('physics_state_offboard', 'Hash_9A266DA3B97D0018')
    turn = points('physics_state_offboard', 'Hash_E8C68CDBC3A35230')
    full = turn[-1][1]
    # Skate 2 counts the stick from 1 (back) to -1 (forward), Skate 3 from 0 to 1.
    stick = lambda name: [((1 - x) / 2, max(y, 0.0)) for x, y in reversed(points('inputlistener', name))]
    steer = [(x, line(y, turn) / full) for x, y in stick('Hash_CAC40CCB7D0E2C8C')]
    walk = [(0.0, 0.0), (FOOT_START, 0.0)] + [(x, FOOT_SPEED * line(x, speed)) for x in
            (FOOT_START, *(x for x, _ in speed if FOOT_START < x < WALK_LIMIT), WALK_LIMIT)]
    walk += [(1.0, walk[-1][1])] * (16 - len(walk))
    curve = lambda pairs, limits=None: graph(*zip(*pairs), limits)
    flat = lambda level: value([level])
    return {
        'physics_biped': {
            'SpeedVsInput': curve(walk),
            'Hash_7209DCFDF3015EBF': curve([(0.0, 0.0), (FOOT_START, 0.0), (FOOT_START, FOOT_SPEED), (1.0, FOOT_SPEED)]),
            # Three updates from walking to sprinting.
            'Hash_6B93C51256A30FB4': curve([(0.05 * i / 7, i / 7) for i in range(8)]),
            'TurnVsSpeed': flat(full * FOOT_TURN),
            'TurnDeltaVsSpeed': flat(full * FOOT_TURN),
            # Skate 2 changes its clip on a slope, not its speed.
            'Hash_31309236050A8F09': flat(1.0),
            'Hash_CE45C724B30F9134': flat(walk[-1][1]),
            # Not read from Skate 2 yet: sliding down steep ground stays off.
            'AutoTurnVsAngle': flat(0.0), 'SlideVsSlope': flat(0.0), 'SlideVsSpeed': flat(0.0),
            'JumpHeight': dict(rows.resolve('physics_state_offboard_air', 'default')[0][key_hash('Hash_45C5A49D09A5A3E3')]),
            # Inferred: a running jump keeps its speed.
            'JumpSpeedScalar': value(1.0),
        },
        'physics_state_offboard': {
            'Hash_DF759B46440F16E9': curve(fewer(stick('Hash_9B941C683F390916'), 8)),
            'TurnVsStickAngle': curve(fewer(steer, 8)),
        },
    }


# Rumble values that are curves in Skate 3.
RUMBLE_CURVES = ('Hash_8DE15FF5C1D21917', 'Hash_933D7106FD055ADA', 'Hash_D647B1613B2C1516')


def reshape(rows):
    """The same values in the form Skate 3 stores them in."""
    curves = set(map(key_hash, RUMBLE_CURVES))
    for (cls, _), row in rows.rows.items():
        if cls == key_hash('physics_skeleton_drives'):
            for field in row['fields'].values():
                # Skate 3 added a fifth value, 1.0 for every part.
                if field['type'] == 'Sk8::Physics::SkeletonDriveData' and len(field['data']) == 64:
                    field['data'] = field['data'][:32] + '3F800000' + field['data'][32:]
        elif cls == key_hash('rumble'):
            for name, field in row['fields'].items():
                v = [x for x, in struct.iter_unpack('>f', bytes.fromhex(field['data']))] if key_hash(name) in curves else []
                if len(v) == 1:
                    field.update(value(v))
                elif field['type'] == 'Sk8::PointGraphData8' and v:
                    field.update(graph(v[:8], v[8:]))


def fill(converted):
    """Adds the rows to Skate 2's converted settings in place. A value the disc has is never changed."""
    rows = Collections(converted)
    reshape(rows)
    found = lambda cls, name: dict(rows.resolve(cls, 'default')[0][key_hash(name)])
    fields = {name: found(*source) for name, source in MOVED.items()} | {n: value(v) for n, v in FIXED.items()}
    for mode in ('default', *MODES):
        if (key_hash('physics_mode'), key_hash(mode)) not in rows.rows:
            converted['collections'].append({'class': 'physics_mode', 'key': mode, 'parent': '' if mode == 'default' else 'default',
                                             'source': 'skate2_rows', 'sha256': '', 'fields': dict(fields)})
    added = {cls: {n: value(v) for n, v in fields.items()} for cls, fields in ADDED.items()}
    added['physics_bodyspin'] = {name: found('physics_bodyspin', source) for name, source in SPINS.items()}
    added['physics_manual'] = {'BrakeTiltAngle': found('physics_manual', 'MaxTiltAngle')}
    added['physics_wipeout']['Hash_4F08D9BAE6831524'] = landing_angle(rows.resolve('physics_wipeout', 'default')[0])
    foot = on_foot(rows)
    if (key_hash('physics_biped'), key_hash('default')) not in rows.rows:
        converted['collections'].append({'class': 'physics_biped', 'key': 'default', 'parent': '', 'source': 'skate2_rows', 'sha256': '',
                                         'fields': foot['physics_biped']})
    added['physics_state_offboard'] = foot['physics_state_offboard']
    add = [((key_hash(cls), key_hash('default')), extra) for cls, extra in added.items()]
    tracker = key_hash('camera_tracker'), key_hash('distance')
    add.append((tracker, {name: dict(rows.resolve(*tracker)[0][key_hash(source)]) for name, source in TRACKERS.items()}))
    add += [(at, {TENTH_WEIGHT: value(0.0)}) for at, row in rows.rows.items() if at[0] == key_hash('camera_shots') and not row['parent']]
    for at, extra in add:
        row = rows.rows[at]['fields']
        have = set(map(key_hash, row))
        row.update((n, v) for n, v in extra.items() if key_hash(n) not in have)
    return converted
