"""The settings rows the engine asks for that the first Skate keeps elsewhere or never had.

Each value comes from the disc's own equivalent field, or is neutral: 1 for a multiplier, 0 for an added effect, a limit
that is never reached. docs/hails-additions/65-other-skate-games.md
"""
import math
import struct

from tools.asset_pipeline.environment import Collections, key_hash

from .skate2_rows import MODES, MOVED, SPINS, graph, landing_angle, value

DRIVE = 'Sk8::Physics::SkeletonDriveData'
# A limit in m/s, rad/s or degrees/s that play never reaches, and a time that never passes.
LIMIT, NEVER = 10000.0, struct.unpack('>f', b'\x7f\x7f\xff\xff')[0]
OFF, ONE = [0.0], [1.0]


def same(count, top):
    """A curve that returns its input from 0 to top."""
    points = [top * i / (count - 1) for i in range(count)]
    return graph(points, points)


def flat(count, level):
    return graph([i / (count - 1) for i in range(count)], [level] * count)


def vector(*v):
    return {'type': 'Math::Vector3', 'data': struct.pack('>4f', *v, 0.0).hex().upper()}


def integer(v, kind='Int32'):
    return {'type': f'EA::Reflection::{kind}', 'data': f'{v:08X}'}


# The physics_mode switches: what the first Skate always or never does.
SWITCHES = {
    'EasyBodySpins': False, 'PerfectBodyFlips': False,
    'MotorEnabled': False, 'MotorTopSpeed': 0.0, 'AutoPushEnabled': False, 'Hash_5548109D7B0CB70C': False,
    # No extra push to straighten a manual; the speed wobble at its own strength.
    'Hash_F8CBC0F5FEF2240E': False, 'Hash_84CB2F459F3FC811': 0.0, 'Hash_5B57F2CCCCEEF430': 1.0,
    # Inferred: the disc has the limits these checks use.
    'Hash_CC890A3BDCF6290A': True, 'WipeoutCheckForBadLanding': True, 'Hash_2B913C786BEFF4CD': True,
    'JumpHeightOverrideEnabled': True, 'Hash_D978550D6DB4E6F7': 1.0,
}
# Upward speed out of a grind: numbers in the game's program (0x8211E074, 0x8211E198, scaled by 0x8211DDD0), not in its
# settings; one for 50-50, 5-0 and backslash, one for boardslide and tipslide.
GRIND_SPEEDS = (2.5 * 1.03,) * 2 + (2.61 * 1.03,) * 4
GRIND_POPS = ('Hash_3097A69281990652', 'Hash_FA4CDBAE0DFD1FAD', 'Hash_B2B1170AFFC8AC69', 'Hash_1B3E9F9C836D287D',
              'Hash_703829BD711E54DE', 'Hash_0F2473E9125079F0')

# (class, row): {field: the disc's class, row and field with the same meaning}.
SAME = {
    ('anim_motion', 'inair_disttocog'): {
        'landingondeck_disttocog': ('anim_motion', 'inair_disttocog', 'preland_final_disttocom')},
    ('camera', 'dynamics'): {
        'AvoidanceHeadingSmoothing': ('camera', 'dynamics', 'AvoidanceSmoothing'),
        'AvoidanceElevationSmoothing': ('camera', 'dynamics', 'AvoidanceSmoothing')},
    ('camera_positioner', 'default'): {
        'AvoidanceCollisionOffset': ('camera_positioner', 'default', 'CollisionOffset')},
    # Inferred: a hit's sum is divided by this and held to 1, which is what a largest score is for.
    ('physics_collision', 'default'): {'Hash_06C10E1F5E1B4730': ('physics_collision', 'default', 'ScoreMax')},
    # How fast the spin may change by time in the air, and the part of the way to the wanted speed per step.
    ('physics_bodyspin', 'default'): {
        'MaxDeltaVsTime': ('physics_reckoning', 'default', 'Hash_F6B06FB0BE1D30AE'),
        'MaxDeltaForAutoVsTime': ('physics_reckoning', 'default', 'Hash_F6B06FB0BE1D30AE'),
        'SpeedShare': ('physics_reckoning', 'default', 'Hash_0439588624D34D38')},
    ('physics_jump', 'default'): {
        'HippyJumpMinHeight': ('physics_jump', 'default', 'Hash_BB9E9BAFBA1B29E6'),
        'HippyJumpMaxHeight': ('physics_jump', 'default', 'Hash_0B2454C666410860')},
    ('physics_manual', 'default'): {'BrakeTiltAngle': ('physics_manual', 'default', 'MaxTiltAngle')},
    ('physics_skeletonik', 'default'): {
        **{name: ('physics_skeleton', 'default', name) for name in (
            'FeetIKMaxBlendDelta', 'FootOnDeckPadding', 'IKOffPadding', 'IKOnPadding', 'PostIKPadding',
            'WipeoutFeetOffset')},
        'FeetIKMaxBlendDeltaOut': ('physics_skeleton', 'default', 'FeetIKMaxBlendDelta'),
        'IKBoneOnDeckBBox': ('Hash_7637312A658719D3', 'Hash_3D6F0C434383DCA1', 'IKBoneOnDeckBBox')},
    ('physics_state_offboard_air', 'default'): {
        'TrajectorySphereRadius': ('physics_reckoning', 'default', 'TrajectoryRadius')},
    ('physics_state_skitching', 'default'): {
        name: ('physics_airstates', 'default', name)
        for name in ('NaturalAirMaxDist', 'NaturalAirMinDist', 'NaturalAirTime')},
    # Grinds, holding on to a car and walking: the limits of a rider on the ground or in the air.
    ('physics_wipeout', 'default'): {
        'Wipeout_GrindXZDeck': ('physics_wipeout', 'default', 'Wipeout_GroundXZAcceleration'),
        'Wipeout_GroundSkitchingContact': ('physics_wipeout', 'default', 'Wipeout_GroundSkeletonMaxContact'),
        'Wipeout_OB_VehicleContact': ('physics_wipeout', 'default', 'Wipeout_GroundVehicleContact'),
        'Wipeout_OB_MaxSquash': ('physics_wipeout', 'default', 'Wipeout_GroundMaxSquash'),
        'Wipeout_OB_SkeletonMaxDisp': ('physics_wipeout', 'default', 'Wipeout_GroundSkeletonMaxDisp'),
        'Wipeout_OB_SkeletonMaxContact': ('physics_wipeout', 'default', 'Wipeout_GroundSkeletonMaxContact'),
        'Wipeout_OB_SkeletonMaxContactArms': ('physics_wipeout', 'default', 'Wipeout_GroundSkeletonMaxContactArms'),
        'Wipeout_OB_Air_SkelMaxDisp': ('physics_wipeout', 'default', 'Wipeout_AirSkeletonMaxDisp'),
        'Wipeout_OB_Air_SkelMaxContact': ('physics_wipeout', 'default', 'Wipeout_AirSkeletonMaxContact')},
}

NEUTRAL = {
    # The stick turns the rider as it is pushed: no scale, no turn of its direction.
    ('anim_carving', 'default'): {
        'quickMagMap': flat(16, 1.0), 'slowMagMap': flat(16, 1.0), 'quickAngleMap': same(16, math.pi),
        'slowAngleMap': same(16, math.pi), 'quickAngleOffset': 0.0, 'slowAngleOffset': 0.0},
    # Finger flips and hippy jumps came later.
    ('anim_motion', 'Hash_41DB0C4F82003A15'): {'Hash_E0C1407B688858AD': OFF},
    ('anim_motion', 'hippy_flip'): {'antic_length_to_hippy_height': OFF},
    ('anim_motion', 'inair_disttocog'): {'offboard_preland_disttocom_vel_multiplier': 1.0},
    # The disc's graphs never hold on to a car.
    ('anim_skitching', 'default'): {'LongSkitchIntoReachTime': 0.0},
    # A bail's pose follows the body at once, and the stick never steers it.
    ('anim_wipeout', 'default'): {
        'controlled_drives_thresh': 2.0, 'clamp_twist_vel': LIMIT, 'clamp_twist_acc': LIMIT, 'clamp_lean_vel': LIMIT,
        'blend_twist': 1.0, 'blend_lean': 1.0, 'blend_gesture_y': 1.0, 'blend_gesture_x': 1.0},
    ('anim_handplant', 'default'): dict.fromkeys(
        ('Hash_B9012B86EB5258FE', 'Hash_512342FB1D4A7D57', 'Hash_673F3B1BD056C39E'), 0.0),
    # 90 degrees: no cap on how far the camera looks up.
    ('camera', 'dynamics'): {'MaxPitch': 90.0},
    ('camera', 'freecam'): dict.fromkeys(
        ('FreeCamHeadingOffset', 'FreeCamHeadingSpeed', 'FreeCamElevationOffset', 'FreeCamElevationSpeed'), 0.0),
    # None of the first Skate's shots looks for a drop ahead.
    ('camera_droppredictor', 'default'): dict.fromkeys(
        ('MinTestDistance', 'TotalTestTime', 'Hash_FB5A1024D47298A1', 'MaxDropDistance'), 0.0),
    # The camera takes a shot's distance at once; the shots themselves blend.
    ('camera_tracker', 'distance'): {
        'SpeedClamp': LIMIT, 'AccelerationClampMax': LIMIT, 'SmoothingConstant': 0.0,
        'FastSpeedClamp': LIMIT, 'FastAccelerationClampMax': LIMIT, 'Hash_E2D9D0FAAB8CB7F3': 0.0},
    ('inputlistener', 'default'): {
        'StickMagnitudeMinToCountHeld': 0.0,
        # Moving objects by hand.
        'Hash_1A1A7AC37A72DF87': ONE, 'Hash_05BA8B52C23B3481': ONE, 'Hash_9ADFC2E222938C1E': flat(16, 0.0),
        # Walking.
        'Hash_CD28E026C7A45F98': OFF, 'Hash_EBCA2E67F2C3AC51': OFF, 'Hash_2D55EB3B4B38E247': OFF,
        'Hash_CAC40CCB7D0E2C8C': flat(16, 0.0), 'Hash_8BAB9BEF5C8DAA02': flat(16, 0.0),
        'Hash_9B941C683F390916': flat(16, 0.0), 'Hash_3099C9CC4360A049': 0.0},
    # One truck on the ground does not weaken a manual's correction (0x8265D568).
    ('physics_manual', 'default'): {'OneContactScale': 1.0},
    # The program has no case for surface 13, so it takes the common friction (0x8268F2D0).
    ('physics_grinds', 'default'): {'Material13Friction': 1.3},
    ('physics_animation', 'default'): {
        'ScaleQuicknessAtSpeed': ONE, 'HookSoftDmp': 0.0, 'LandingOnDeckBLendVsTime': OFF},
    ('physics_biped', 'default'): {
        'SpeedVsInput': flat(16, 0.0), 'Hash_7209DCFDF3015EBF': flat(4, 0.0), 'Hash_6B93C51256A30FB4': OFF,
        'TurnVsSpeed': OFF, 'TurnDeltaVsSpeed': OFF, 'Hash_31309236050A8F09': ONE, 'Hash_CE45C724B30F9134': OFF,
        'AutoTurnVsAngle': OFF, 'SlideVsSlope': OFF, 'SlideVsSpeed': OFF, 'JumpHeight': 0.0, 'JumpSpeedScalar': 1.0},
    # The spin comes from the disc (see spin()): no extra for a fast push of the stick or against the other way.
    ('physics_bodyspin', 'default'): {
        'MinDerivativeScalar': 1.0, 'MaxDeltaOppositeDirection': LIMIT, 'DerivativeBodySpinVsTime': OFF},
    ('physics_deck_wobble', 'default'): {
        'TiltVsTimeTakeOff': OFF, 'TiltVsTimeLanding': OFF, 'SquishVsTimeTakeOff': OFF, 'SquishVsTimeLanding': OFF,
        'MaxTime': 0.0},
    ('physics_feet', 'default'): {
        'AbsorptionFootForceScalar': 0.0, 'AbsorptionFootForceRearScalar': 1.0, 'LandingOnDeckEffectScalar': 0.0,
        'LandingOnDeckOffset': 0.0},
    # Foot plants, hand plants and bonelesses came later. A top speed of 0 and a smallest speed out of reach keep the
    # first two from starting.
    ('physics_footplantmanager', 'default'): {
        'DeckBB': vector(0.0, 0.0, 0.0), 'Hash_8A8887218466ED15': ONE, **dict.fromkeys((
            'MaxLegAngleError', 'LegLengthOnLanding', 'FootVolumeYOffset', 'DeckBBYOffset', 'Hash_149A5D0D4768D2B1',
            'Hash_52436D9F4FE56BCB', 'Hash_C5F92168DFAFD0B8', 'Hash_628C228DCC7B6ED5', 'Hash_4F45DA86685CF029',
            'Hash_0DE0027B9913C5D5', 'Hash_5C4341EF35F4B2B0', 'Hash_D6224B710A36D643', 'Hash_68C05A7FCC6BB718'), 0.0)},
    ('physics_handplantmanager', 'default'): {
        'Hash_63303CA6C611DC79': LIMIT, 'Hash_DDE5BFBCB6A1AFD5': integer(0), 'Hash_5494E3F9BE572D6B': flat(4, 0.0),
        **dict.fromkeys(('Hash_F551DF3289124FB0', 'Hash_8FC9A4F9002CF9E0', 'Hash_F61B0FB73C39311B',
                         'Hash_D4EF764AF4D5F1CA'), OFF),
        **dict.fromkeys(('Hash_2460D6544C3B64B7', 'Hash_CCD7A82CE1BBFFF2', 'Hash_E0895C189D77CE16',
                         'Hash_01EB855A0ACBD84C', 'Hash_9C02B9E6998D1321', 'Hash_D1622917F6DD215F',
                         'Hash_D595A32C5F02178F', 'Hash_B5EC5A0941B407A4', 'Hash_49C91803479B9BED',
                         'Hash_7C8B87F7435221C4', 'Hash_A046D0516C0BD62B', 'Hash_90CDD541098AB4B5'), 0.0)},
    ('Hash_55B5940075F78842', 'default'): {
        **dict.fromkeys(('Hash_FF0DE8A42210E8C0', 'Hash_B90C78786ED04A7D', 'Hash_DC7947C6DD03CDAA',
                         'Hash_0ACB7AAE2662FBB2', 'Hash_CF7F668AB995380D', 'Hash_8348DA199CC87B7A',
                         'Hash_F27F622CAE33BD50'), flat(4, 0.0)),
        'Hash_3D9138A04C6D43F6': 0.0, 'Hash_A046D0516C0BD62B': 0.0},
    # A boneless adds no height and keeps the speed.
    ('Hash_CCB95A83C78B4FF9', 'default'): {
        'Hash_6D781EFAF01E707D': OFF, 'Hash_C9112CCD0BCB1850': ONE, 'Hash_88D0CDEFA38A36D6': ONE,
        'Hash_9228B7F18C223F9C': OFF},
    # A deck is never upright enough (2 of 1) to be landed on from a walk.
    ('physics_landingondeck', 'default'): {
        'DeckMinUprightness': 2.0, **dict.fromkeys((
            'ApproxCOMHeightOnLanding', 'MinAngleToAutoTurn', 'BodySpinSpeedAuto', 'BodySpinSpeed',
            'BodySpinDeltaInput', 'BodySpinDeltaAuto'), 0.0)},
    ('physics_pumping', 'default'): {'PumpVsTime': ONE, 'PumpVsVel': ONE},
    ('physics_push', 'default'): {'Hash_501D5581043D7D3C': 0.0},
    ('physics_skatecontroller', 'default'): {
        'MaxDistance': LIMIT, 'RetrievalTimeVsDist': OFF, 'RetrievalSpeedCurve': ONE, 'ThrownSkateboardVelocity': OFF,
        **dict.fromkeys(('DistanceToHideSkateboard', 'DistanceForBoardReturn', 'DistanceForMountedReturn',
                         'MinTimeToRetrieveBoardWhileMounting', 'ThrownSkateboardLaunchPitch',
                         'ThrownSkateboardPitchTarget', 'ThrownSkateboardPitchScalar', 'ThrownSkateboardRollScalar',
                         'ThrownSkateboardYawScalar'), 0.0)},
    # The capsule stands for the rider on foot and never touches anything on the board, but needs a size.
    ('physics_skeleton', 'default'): {
        'SkateRootCapsuleLength': 0.25, 'SkateRootCapsuleRadius': 0.25, 'SkateRootYOffset': 0.0,
        'SmallObjectMassThreshold': 0.0, 'TruckTiltWobbleScalar': 0.0},
    # Softer drives after a hit, and the blend from a bail back to the animation: off.
    ('physics_skeleton_drives', 'default'): {
        **dict.fromkeys(('CollisionSoftDisp', 'CollisionSoftStrength', 'RagdollSoftDisp', 'RagdollSoftStrength'), 0.0),
        **dict.fromkeys(('root_drive_start_scalar', 'root_drive_scalar', 'root_drive_controlled_scalar',
                         'root_drive_end_scalar'), 1.0),
        **{f'Hash_{h}': 0.0 for h in (
            '138976EAF99DF926', 'C313093118C7A83F', '1E6BDF62043784FC', 'BD3E4F132848A588', 'D7652B4B19BB4747',
            'C4B564DFD233CF04', '14A2DDDD0A35C267', '24D5AA7F214A901C', '6C6CCD16A0A438AD', '7379F8AB250BF611',
            '28446A9E25DCC04C', 'B59D493B3DB372C8', 'E1B89BB09D725EEC')}},
    ('physics_slide', 'default'): dict.fromkeys(
        ('Hash_DE162591FD9D91D7', 'Hash_91282E2CC4252731', 'Hash_2AD93E5ABA231D2'), OFF),
    ('physics_state_offboard', 'default'): {
        'GrabBoxSize': vector(0.0, 0.0, 0.0), 'GrabBoxSizeGrabbing': vector(0.0, 0.0, 0.0),
        'GrabBoxOffset': vector(0.0, 0.0, 0.0), 'Hash_DF759B46440F16E9': OFF, 'TurnVsStickAngle': OFF,
        **dict.fromkeys(('GrabSplineAngleLimit', 'GrabSplineAngleLimitGrabbing', 'GrabSplineEndExclusion',
                         'GrabSplineMaxAngleToHorizontal', 'GrabSplineMaxAngleToHorizontalGrabbing'), 0.0)},
    ('physics_state_offboard_air', 'default'): {
        'Hash_AB0D9EAEBFC584E9': 0.0, 'TrajectoryStartIndex': integer(0, 'UInt32'), 'TrajBlendAmountVsTime': ONE},
    # Height does not count against a grind; only the disc's longest time ends a prediction, not a drop.
    ('physics_trajectory', 'default'): {'RequiredAngleVsHeight': OFF, 'TrajectoryMaxDrop': LIMIT},
    # A bail ends at the disc's TeleportMaxTime only, whatever the body still does (0x8268E368).
    ('physics_wipeout', 'default'): {
        'TeleportMaxTimeAlone': 1.0,
        **dict.fromkeys(('TeleportMinTimeForAutoReset', 'TeleportMinTimeAfterSettlingForAutoReset'), NEVER),
        **dict.fromkeys(('TeleportAutoResetFadeOutTime', 'DynamicDriveWeightVelCollision',
                         'DynamicDriveWeightVelControlled', 'LinearDrag', 'Wipeout_OB_MinSpeed',
                         'Wipeout_OB_Air_MinSpeed'), 0.0),
        **dict.fromkeys(('Wipeout_GroundVehicleScalar', 'Wipeout_GroundSkitchingScalar',
                         'Wipeout_GroundSkitchingScalarArms', 'DeckAccSkitchScalar', 'WipeoutAirLightDMOScalar',
                         'WipeoutGroundLightDMOScalar', 'Wipeout_OB_VehicleScalar', 'Hash_472174920C68FBE3'), 1.0),
        'MaxSpeedLandingOnBoard': LIMIT},
    # Points for what the first Skate does not count: none, and no multiplier on the rest.
    ('Hash_546C36B656038E04', 'default'): {
        **dict.fromkeys(('Hash_9C9EFF9DB25BF70A', 'Hash_004A238881254FB5', 'Hash_7E17CC5298BBA36E',
                         'Hash_2D52116C69E3E1BE', 'Hash_1F647002596E4157', 'Hash_91529F3BD9F4DD25'), OFF),
        **dict.fromkeys(('Hash_5A2D1476F08690EC', 'Hash_2BE55EDC393F3D9B', 'Hash_3BD67FAE1E671F26',
                         'Hash_16CB3F5D3D560676', 'Hash_BA0B9725B1F7ABA7', 'Hash_04A1775CB52A8E4D',
                         'Hash_AD14550EFF3920DE'), 1.0),
        **dict.fromkeys(('Hash_3A444577C4D4661E', 'Hash_B26A66F7634E760E', 'Hash_1CA631042D292121',
                         'Hash_F1F451420D10D2C5', 'Hash_F577378023AADAA2', 'Hash_67EBCA6DBB3EE9F1',
                         'Hash_C5BEC05471041171', 'Hash_E5897F067B3C4F77', 'Hash_2B55A2C725912CBF',
                         'Hash_092D5E5FDE988D1B', 'Hash_44746535286E1613', 'Hash_0BA6F149F1462EB0'), 0.0)},
}


def numbers(field):
    return [v for v, in struct.iter_unpack('>f', bytes.fromhex(field['data']))]


def reshape(rows):
    """The same values in the form the later games store them in."""
    for row in rows.rows.values():
        for name, field in row['fields'].items():
            if field['type'] == DRIVE and len(field['data']) == 48:
                # Two strengths where the later games have five.
                hit, normal, *rest = numbers(field)
                field['data'] = struct.pack('>9f', normal, hit, hit, normal, 1.0, *rest).hex().upper()
            elif name == 'auto_pump_max_crouch' and field['type'].endswith('Float'):
                field.update(flat(4, numbers(field)[0]))


def spin(speed, curve):
    """The body's spin in rad/s by seconds in the air. The game reads the disc's curve at twice the time."""
    points = numbers(curve)[-16:]
    return graph([x / 2 for x in points[:8]], [math.radians(speed) * y for y in points[8:]])


def fill(converted):
    """Adds the rows to the first Skate's converted settings in place. A value the disc has is never changed."""
    rows = Collections(converted)
    reshape(rows)

    def found(cls, key, name):
        field = dict(rows.resolve(cls, key)[0][key_hash(name)])
        return field | {'type': field['type'].replace('rw::math::', 'Math::')}

    def own(cls, name):
        return numbers(found(cls, 'default', name))[0]

    added = {at: {n: v if isinstance(v, dict) else value(v) for n, v in fields.items()}
             for at, fields in NEUTRAL.items()}
    for at, fields in SAME.items():
        added.setdefault(at, {}).update((name, found(*source)) for name, source in fields.items())
    air = added.setdefault(('physics_airstates', 'default'), {})
    air['MaxHeadingAdjustVsUpY'] = value([own('physics_airstates', 'Hash_6577844BE17714F5')])
    # A body flip starts only with more time than this left to the landing (field offset 0x150, 0x8268A720).
    air['Hash_AA79C93673533C5B'] = value([own('physics_airstates', 'Hash_79996A9AF37CFD74')])
    added['physics_wipeout', 'default']['Hash_4F08D9BAE6831524'] = landing_angle(
        rows.resolve('physics_wipeout', 'default')[0])
    body = added['physics_bodyspin', 'default']
    body['PropBodySpinVsTime'] = spin(own('physics_airstates', 'MaxSpinSpeed'),
                                      found('physics_airstates', 'default', 'BodySpinInputFilter'))
    body.update((name, body[source]) for name, source in SPINS.items())
    mode = {n: value(v) for n, v in SWITCHES.items()} | {n: value(v) for n, v in zip(GRIND_POPS, GRIND_SPEEDS)}
    for name, (cls, source) in MOVED.items():
        have = key_hash(source) in rows.resolve(cls, 'default')[0]
        mode[name] = found(cls, 'default', source) if have else value(1.0)
    added.update(((('physics_mode', key), mode) for key in ('default', *MODES)))
    for (cls, key), fields in added.items():
        at = key_hash(cls), key_hash(key)
        if at not in rows.rows:
            row = {'class': cls, 'key': key, 'parent': '', 'source': 'skate1_rows', 'sha256': '', 'fields': {}}
            converted['collections'].append(row)
            have = set()
        else:
            row, have = rows.rows[at], set(rows.resolve(cls, key)[0])
        row['fields'].update((n, dict(v)) for n, v in fields.items() if key_hash(n) not in have)
    return converted
