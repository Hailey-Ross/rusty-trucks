import json
import struct
import tempfile
import unittest
from pathlib import Path

from tools.asset_pipeline.challenges import (AUTO_HIGHLIGHT, CHALLENGE, DEFINITION, ENTERED, GROUP, KILLED_TIME, OBJECTIVES,
                                             OUT_OF_BOUNDS_TIME, OWNED_TIME, POINTS, RETURN_MESSAGE, activity_objectives, called_volumes, chain,
                                             group_points, highlight_definition, objective_programs, objective_titles, parameters, photo_edits, photo_effects, photo_layout, photo_layout_two_page, photo_layout_kind,
                                             REQUIRED_HULL, required_hulls, teleport_locators, SPEECH_INFO, speech_lines,
                                             AUDIO_CHARACTER_OVERRIDE, character_override, INCLUDE_321, _bool,
                                             LIVING_WORLD_OPERATIONS, living_world_operations)
from tools.asset_pipeline.retained import carry
from tools.asset_pipeline.vlt import hash64


def refspec(cls, key):
    raw = struct.pack('>QQQ', int(cls[5:], 16), key, 0)
    return {'type': 'Attrib::RefSpec', 'array': {'items': [raw.hex().upper()]}}


def points(value):
    return {'type': 'EA::Reflection::Int32', 'data': struct.pack('>i', value).hex().upper()}


def speech(character, line):
    return {'type': SPEECH_INFO, 'data': struct.pack('>IHH', character, line, 0).hex().upper()}


class ChallengeData(unittest.TestCase):
    def test_a_heats_include321_reads_its_bool_and_stays_unset_when_absent(self):
        self.assertEqual(INCLUDE_321, 'Hash_2A51CAADDA1E26F7')
        heat = {INCLUDE_321: {'type': 'EA::Reflection::Bool', 'data': '00'}}
        self.assertIs(_bool(heat.get(INCLUDE_321)), False)
        self.assertIs(_bool({'type': 'EA::Reflection::Bool', 'data': '01'}), True)
        self.assertIsNone(_bool({}.get(INCLUDE_321)))

    def test_objective_listing_reads_the_rows_masks_and_retails_defaults(self):
        from tools.asset_pipeline.challenges import (OBJECTIVE_KEEP_OPEN, OBJECTIVE_LINGER_STATES, OBJECTIVE_STATES,
                                                     objective_listing)
        u32 = lambda value: {'type': 'EA::Reflection::UInt32', 'data': '%08X' % value}
        row = {OBJECTIVE_STATES: u32(0x16), OBJECTIVE_LINGER_STATES: u32(0), OBJECTIVE_KEEP_OPEN: {'type': 'EA::Reflection::Bool', 'data': '01'}}
        self.assertEqual(objective_listing(row), dict(objective_states=0x16, objective_linger_states=0, objective_keep_open=True))
        self.assertEqual(objective_listing({}), dict(objective_states=0xFFFFFFFF, objective_linger_states=0xFFFFFFFF, objective_keep_open=False))

    def test_speech_lines_name_known_fields_keep_hashes_and_let_the_row_win(self):
        quit_key, replay_key = 'Hash_%016X' % hash64('AudioPlayerQuitChallenge'), 'Hash_%016X' % hash64('AudioBeginReplay')
        local = {quit_key: speech(40, 801), replay_key: speech(40, 0), 'Hash_681DDE8CCEAC357C': speech(40, 706),
                 'Other': {'type': 'EA::Reflection::Int32', 'data': '00000001'}}
        bank = {quit_key: speech(40, 999), replay_key: speech(40, 712), 'Hash_7FDD51505C384C8E': speech(40, 1703)}
        self.assertEqual(speech_lines(local, bank), {
            'AudioPlayerQuitChallenge': {'character': 40, 'id': 801},
            'Hash_681DDE8CCEAC357C': {'character': 40, 'id': 706},
            'Hash_7FDD51505C384C8E': {'character': 40, 'id': 1703}})
        self.assertEqual(speech_lines({}, None), {})

    def test_character_override_takes_the_first_source_and_keeps_104(self):
        def override(character):
            return {AUDIO_CHARACTER_OVERRIDE: {'type': 'Sk8::Audio::eSk8Characters', 'data': '%08X' % character}}
        self.assertEqual(AUDIO_CHARACTER_OVERRIDE, 'Hash_74DE76CC1D5056B0')
        self.assertEqual(character_override(override(40), override(38)), {'audio_character_override': 40})
        self.assertEqual(character_override({}, override(38)), {'audio_character_override': 38})
        self.assertEqual(character_override(override(104), override(40)), {'audio_character_override': 104})
        self.assertEqual(character_override({}, None), {})

    def test_chain_takes_own_fields_first_then_the_family(self):
        rows = {(CHALLENGE, 'ots_a'): ('own_the_spots', {'x': 1}),
                (CHALLENGE, 'own_the_spots'): ('main', {'x': 2, 'y': 3}),
                (CHALLENGE, 'main'): ('', {'z': 4})}
        fields, walked = chain(rows, CHALLENGE, 'OTS_A')
        self.assertEqual(fields, {'x': 1, 'y': 3, 'z': 4})
        self.assertEqual(walked, ['ots_a', 'own_the_spots', 'main'])

    def test_teleport_events_resolve_their_locators_once(self):
        def event(kind, a, b=None):
            return {'type': kind, 'args': [a, b], 'mask': 0}
        data = ({'intro': [event('Wait', '1'), event('TeleportLocalPlayer', 'start')], 'outro': 3},
                [{'failures': [{'events': [event('TeleportLocalPlayer', 'obj'), event('TeleportLocalPlayer', 'start')]}]}],
                [event('TeleportLocalPlayer', 'named', 'target'), event('TeleportLocalPlayer', 'missing')])
        looked = []

        def place(name):
            looked.append(name)
            if name == 'missing':
                raise ValueError('locator missing: 0 records')
            return {'locator': name, 'matrix': [[len(name)]]}
        self.assertEqual(teleport_locators('t', data, place), {'start': [[5]], 'obj': [[3]]})
        self.assertEqual(looked, ['start', 'obj', 'missing'], 'each name once; a named target (arg2) is not a locator')

    def test_a_highlight_definition_reads_both_halves(self):
        binary = b'\0' * 0x32 + b'highlight_film\0' + b'highlight_film_killed\0'
        raw = bytearray(0x90)
        struct.pack_into('>ff', raw, 0, 3.0, 0.5)
        struct.pack_into('>I', raw, 0x10, 0x32)
        raw[0x16] = 1
        struct.pack_into('>3f', raw, 0x20, 1.0, 2.0, 3.0)
        struct.pack_into('>3f', raw, 0x30, 0.0, 0.0, 1.0)
        struct.pack_into('>I', raw, 0x50, 0x32 + len('highlight_film') + 1)
        got = highlight_definition(bytes(raw), binary)
        self.assertEqual((got['pre'], got['post']), (3.0, 0.5))
        self.assertEqual(got['owned'], {'scene': 'highlight_film', 'located': True, 'position': [1.0, 2.0, 3.0], 'direction': [0.0, 0.0, 1.0]})
        self.assertEqual((got['killed']['scene'], got['killed']['located']), ('highlight_film_killed', False))
        self.assertIsNone(highlight_definition(b'\0' * 0x20, binary))

    def test_photo_edits_read_the_four_float_tables(self):
        floats = lambda *v: {'array': {'items': [struct.pack('>f', x).hex().upper() for x in v]}}
        own = {'Hash_43FA37C2C8D671C4': floats(-0.05, 0.0, 0.05), 'Hash_CE69A39D6B442E64': floats(0.0, 1.0),
               'Hash_B5CDB584810D2AF9': floats(-1.0, 0.0), 'Hash_F35B9698B1AD85CB': floats(0.0, 0.2)}
        rows = {('Hash_5CFA2765DFA23B43', 'hash_5cfa2765dfa23b43'): ('', own)}
        got = photo_edits(rows)
        self.assertEqual(got['brightness'][2], struct.unpack('>f', struct.pack('>f', 0.05))[0])
        self.assertEqual((got['contrast'], got['saturation']), ([0.0, 1.0], [-1.0, 0.0]))
        self.assertEqual(len(got['depth_of_field']), 2)
        self.assertIsNone(photo_edits({}))

    def test_photo_layout_follows_the_magazine_family(self):
        cls = 'Hash_60510D20032AEBE9'
        row = lambda key, parent: ((cls, hash64(key)), {'key': key, 'parent': parent, 'fields': {}})
        rows = dict([row('default', ''), row('magazine', 'default'), row('billboard', 'default'),
                     row('magazine_twopage', 'magazine'), row('magazine_twopage_sbm', 'magazine_twopage'),
                     row('magazine_singlepage_fullpage', 'magazine'), row('magazine_singlepage_fullpage_ads', 'magazine_singlepage_fullpage'),
                     row('photo_dwtn_01', 'magazine_twopage_sbm'), row('photo_univ_08', 'magazine_singlepage_fullpage_ads'),
                     row('board_shot', 'billboard')])
        ref = lambda key: {'data': '60510D20032AEBE9%016X0000000000000000' % hash64(key)}
        self.assertEqual(photo_layout(rows, ref('photo_dwtn_01')), 'photo_dwtn_01')
        self.assertTrue(photo_layout_two_page(rows, ref('photo_dwtn_01')))
        self.assertEqual(photo_layout(rows, ref('photo_univ_08')), 'photo_univ_08')
        self.assertFalse(photo_layout_two_page(rows, ref('photo_univ_08')))
        self.assertEqual((photo_layout_kind(rows, ref('photo_dwtn_01')), photo_layout_kind(rows, ref('photo_univ_08'))), (3, 0))
        self.assertEqual(photo_layout_kind(rows, ref('board_shot')), 5)
        self.assertIsNone(photo_layout_kind(rows, ref('default')))
        self.assertIsNone(photo_layout(rows, ref('default')), "8264EB48: 'default' is no magazine")
        self.assertIsNone(photo_layout(rows, ref('board_shot')), 'a billboard layout is no magazine')
        self.assertIsNone(photo_layout(rows, ref('nothing')))
        self.assertIsNone(photo_layout(rows, None))

    def test_photo_effects_take_the_nearest_rows_layers(self):
        cls = 'Hash_60510D20032AEBE9'
        binary = b'\0' * 16 + b'magazine_photo_univ_04\0'
        layer = lambda op, x, y, w, h, text=0, value=0.0: (struct.pack('>3I4x', op, 0, 0)
                                                          + struct.pack('>8f', x, y, w, h, 1, 1, 1, 1)
                                                          + struct.pack('>If8x', text, value)).hex().upper()
        items = [layer(1, 360, 0, 560, 720), layer(2, 360, 0, 1024, 1024, 16), layer(0, 0, 0, 0, 0),
                 layer(7, 835, 630, 50, 50, 0, 270.0)]
        field = {'Hash_0D381BFD790DB130': {'array': {'items': items}}}
        row = lambda key, parent, fields: ((cls, hash64(key)), {'class': cls, 'key': key, 'parent': parent, 'fields': fields})
        rows = dict([row('magazine', 'default', {}), row('photo_univ_04', 'magazine', field), row('child', 'photo_univ_04', {}),
                     row('default', '', {})])
        origin = {(cls, 'photo_univ_04'): ('disc', binary)}
        ref = lambda key: {'data': '60510D20032AEBE9%016X0000000000000000' % hash64(key)}
        got = photo_effects(rows, origin, ref('child'))
        self.assertEqual([l['op'] for l in got], ['crop', 'texture', 'brand_teammate'], '827E2020 skips op 0')
        self.assertEqual(got[0]['rect'], [360.0, 0.0, 560.0, 720.0])
        self.assertEqual(got[1]['texture'], 'magazine_photo_univ_04')
        self.assertEqual(got[2]['value'], 270.0)
        self.assertEqual(photo_effects(rows, origin, ref('default')), [])
        self.assertEqual(photo_effects(rows, origin, None), [])

    def test_required_hulls_name_the_hull_folders(self):
        binary = b'\0' * 8 + b'Otl_Dwtn_02_Simul_01\0'
        fields = {REQUIRED_HULL: {'array': {'items': [struct.pack('>I', 8).hex(), struct.pack('>I', 0).hex()]}}}
        self.assertEqual(required_hulls(fields, binary), ['otl_dwtn_02_simul_01'])
        self.assertEqual(required_hulls({}, binary), [])

    def test_chain_stops_on_a_parent_loop(self):
        rows = {(CHALLENGE, 'a'): ('b', {}), (CHALLENGE, 'b'): ('a', {})}
        self.assertEqual(chain(rows, CHALLENGE, 'a')[1], ['a', 'b'])

    def test_group_points_by_named_and_hashed_keys(self):
        named = {'key': 'ots_a_0', 'fields': {POINTS: points(1000)}}
        hashed = {'key': 'Hash_0D9EECD4FCD859B4', 'fields': {POINTS: points(1500)}}
        rows = {(GROUP, hash64('ots_a_0')): named, (GROUP, 0x0D9EECD4FCD859B4): hashed}
        self.assertEqual(group_points(rows, refspec(GROUP, hash64('ots_a_0'))), 1000)
        self.assertEqual(group_points(rows, refspec(GROUP, 0x0D9EECD4FCD859B4)), 1500)
        self.assertIsNone(group_points(rows, refspec(GROUP, 1)))
        self.assertIsNone(group_points(rows, None))

    def test_objective_conditions_export_as_programs(self):
        text = b'do return Lib.Done() end'
        binary = bytes(1) + text + bytes(1)
        objective = {'key': 'obj_a_0', 'fields': {DEFINITION: {'data': struct.pack('>II', 1, 0).hex().upper()}}}
        group = {'key': 'obj_a', 'fields': {OBJECTIVES: {'array': {'items': [
            struct.pack('>QQQ', int(GROUP[5:], 16), hash64('obj_a_0'), 0).hex().upper()]}}}}
        rows = {(GROUP, hash64('obj_a')): group, (GROUP, hash64('obj_a_0')): objective}
        out = objective_programs(rows, refspec(GROUP, hash64('obj_a')), binary)
        self.assertEqual(out, [{'key': 'obj_a_0', 'condition': {'locals': 0, 'body': [
            {'return': {'api': 'Lib.Done', 'args': []}}]}, 'title_id': None, 'title_arg': None, 'display_in_hud': True,
            'triggers': [False] * 14, 'activation': 0, 'fraction_total': 0,
            'failures': [], 'failures_inline': [], 'failure_first': False, 'completes_group': False, 'hints': [], 'auto_highlight_timing': False}])
        self.assertEqual(objective_programs(rows, None, binary), [])
        # AllowAutoHighlightTiming (objectivecomplete@240): a set bool byte exports as true.
        objective['fields'][AUTO_HIGHLIGHT] = {'data': '01'}
        self.assertTrue(objective_programs(rows, refspec(GROUP, hash64('obj_a')), binary)[0]['auto_highlight_timing'])
        # the HUD title: tObjectiveDefinition word 3 is the offset of its text id in the bank .bin (b947)
        titled = binary + b'ID_OBJ_A_0' + bytes(1)
        objective['fields'][DEFINITION]['data'] = struct.pack('>IIIII', 1, 0, 0, len(binary), 0).hex().upper()
        self.assertEqual(objective_programs(rows, refspec(GROUP, hash64('obj_a')), titled)[0]['title_id'], 'ID_OBJ_A_0')

    def test_an_activity_lists_its_objectives_on_its_own_row(self):
        binary = bytes(1) + b'do return Lib.Done() end' + bytes(1)
        objective = {'key': 'otl_a_tag_01_0', 'fields': {DEFINITION: {'data': struct.pack('>II', 1, 0).hex().upper()}}}
        rows = {(GROUP, hash64('otl_a_tag_01_0')): objective}
        own = {OBJECTIVES: {'array': {'items': [struct.pack('>QQQ', int(GROUP[5:], 16), hash64('otl_a_tag_01_0'), 0).hex().upper()]}}}
        out = activity_objectives(rows, own, binary)
        self.assertEqual([o['key'] for o in out], ['otl_a_tag_01_0'])
        self.assertEqual(out[0]['condition'], {'locals': 0, 'body': [{'return': {'api': 'Lib.Done', 'args': []}}]})
        self.assertEqual(activity_objectives(rows, {}, binary), [])

    def test_a_world_row_gives_its_stream_district_and_layout(self):
        from tools.asset_pipeline.challenges import LAYOUT_FIELD, WORLD_STREAM, world_place
        rows = {
            ('world', hash64('dist_park')): {'class': 'world', 'key': 'dist_park', 'parent': None, 'fields': {
                WORLD_STREAM: {'data': 'DIST_Park'}, LAYOUT_FIELD: {'data': 'skatepark\\Park_Empty.park'}}},
            ('world', hash64('dist_park_tutorial')): {'class': 'world', 'key': 'dist_park_tutorial', 'parent': 'dist_park',
                'fields': {LAYOUT_FIELD: {'data': 'skatepark\\park_tutorial.park'}}}}
        districts = {'dist_park', 'dist_school'}
        self.assertEqual(world_place(rows, hash64('dist_park_tutorial'), districts), ('dist_park', 'dist_park_tutorial', 'park_tutorial'))
        self.assertEqual(world_place(rows, hash64('dist_school'), districts), ('dist_school', None, None))
        with self.assertRaises(ValueError):
            world_place(rows, 1, districts)

    def test_objective_events_come_from_the_row_or_its_family(self):
        from tools.asset_pipeline.challenges import ACTIVATION_EVENTS, objective_events
        raw = struct.pack('>IIII', 0, 0, 0, 0).hex()
        field = {'array': {'items': [raw]}}
        rows = {('C', hash64('family')): {'key': 'family', 'parent': None, 'fields': {ACTIVATION_EVENTS: field}},
                ('C', hash64('own')): {'key': 'own', 'parent': 'family', 'fields': {}}}
        found = objective_events(rows, [('C', hash64('own')), ('C', 1)], bytes(16), lambda _row: None)
        self.assertEqual([len(f['activation']) for f in found], [1, 0])
        self.assertEqual([f['completion'] for f in found], [[], []])

    def test_a_park_scene_keeps_the_volumes_and_locators_its_scripts_name(self):
        from tools.asset_pipeline.challenges import park_scene
        scripts = [{'condition': {'body': [{'init_var': 'target', 'value': {'lit': '17'}},
                                           {'call': {'api': 'Terrain.Spawn', 'args': [{'var': 'm'}, {'lit': 'spawn'}]}}]}},
                   {'presentation': [{'type': 'ClearDMOsWithinVolume', 'args': ['18', None], 'mask': 0}]}]
        volumes = {17: {'name': 'b'}, 18: {'name': 'a'}, 19: {'name': 'c'}}
        found = park_scene(scripts, volumes, {'spawn': 'M', 'unused': 'N'})
        self.assertEqual([(v['name'], v['id']) for v in found['volumes']], [('a', '%016x' % 18), ('b', '%016x' % 17)])
        self.assertEqual(found['locators'], {'spawn': 'M'})

    def test_called_volumes_are_found_in_conditions_and_hints_and_left_out_without_a_shape(self):
        def call(api, instance, name):
            return {'api': api, 'args': [{'lit': instance}, {'lit': name}]}
        rows = [{'condition': {'body': [{'return': call('ObjectiveTrigger.IsInVolume', '18', 'DIST_A|b_vol')}]},
                 'hints': [{'condition': {'body': [{'if': [[{'not': call('ObjectiveTrigger.EnteredVolume', '17', 'DIST_A|a_vol')}, []]]},
                                                   {'return': call('ObjectiveTrigger.IsInVolume', '19', 'DIST_A|other_hull')}]}}]}]
        found = called_volumes(rows, {17: 'A', 18: 'B'}.get)
        self.assertEqual(found, [dict(name='a_vol', id='%016x' % 17, volume='A'), dict(name='b_vol', id='%016x' % 18, volume='B')])
        self.assertEqual(called_volumes([], {}.get), [])

    def test_manuals_connect_is_inherited_left_out_when_absent_and_lists_volumes_only_when_off(self):
        from tools.asset_pipeline.challenges import CONNECTOR_VOLUMES, MANUALS_CONNECT, manual_connector
        flag = lambda on: {MANUALS_CONNECT: {'type': 'EA::Reflection::Bool', 'data': '01000000' if on else '00000000'}}
        binary = bytes(1) + b'DIST_A|a_vol|11' + bytes(1) + b'DIST_A|b_vol|12' + bytes(1)
        item = lambda offset, instance: struct.pack('>IIQ', offset, 0, instance).hex().upper()
        params = {CONNECTOR_VOLUMES: {'array': {'items': [item(1, 0x11), item(17, 0x12), item(0, 0)]}}}
        shape = {0x11: 'A'}.get
        rows = {('c', 'photos'): ('', flag(False)), ('c', 'photo_a'): ('photos', {}), ('c', 'photo_b'): ('photos', flag(True)), ('c', 'other'): ('', {})}
        out = lambda key, p=params: manual_connector(chain(rows, 'c', key)[0], p, binary, shape)
        self.assertEqual(out('photo_a'), dict(manuals_connect=False, connector_volumes=[dict(name='a_vol', id='%016x' % 0x11, volume='A')]))
        self.assertEqual(out('photo_a', {}), dict(manuals_connect=False, connector_volumes=[]))
        self.assertEqual(out('photo_b'), dict(manuals_connect=True))
        self.assertEqual(out('other'), {})

    def test_living_world_operations_name_their_volumes_and_drop_missing_ones(self):
        def field(*items):
            return {LIVING_WORLD_OPERATIONS: {'type': 'Sk8::Challenge::tLivingWorldManagementOperation', 'array': {'items': list(items)}}}
        film = '000000020000000000000008000000002C70170600260360'
        shape = {'name': 'film_univ_05_challengeboundary_01', 'instance_id': '2c70170600260360'}
        asked = []

        def shape_of(instance):
            asked.append(instance)
            return shape if instance == 0x2C70170600260360 else None
        self.assertEqual(living_world_operations(field(film), shape_of), {'living_world_operations': [
            {'operation': 2, 'volume': {'name': shape['name'], 'id': '2c70170600260360', 'volume': shape}}]})
        everything = '00000000000000000000003C000000000000000000000000'
        missing = '000000010000000000000008000000002C701706003D0321'
        self.assertEqual(living_world_operations(field(everything, missing), shape_of), {'living_world_operations': [{'operation': 0}]})
        self.assertEqual(asked, [0x2C70170600260360, 0x2C701706003D0321])
        self.assertEqual(living_world_operations(field(), shape_of), {})
        self.assertEqual(living_world_operations({}, shape_of), {})

    def test_points_valid_is_inherited_and_read_from_the_parents_bank(self):
        from tools.asset_pipeline.challenges import POINTS_VALID
        own = bytes(1) + b'return true' + bytes(1)
        main = bytes(3) + b'return Lib.Newly()' + bytes(1)
        from tools.asset_pipeline.challenges import ACTIVATION_MODE, TRIGGERS
        family = {'key': 'family', 'class': GROUP, 'parent': '', 'fields': {
            POINTS_VALID: {'data': struct.pack('>I', 3).hex()}, ACTIVATION_MODE: {'data': struct.pack('>I', 5).hex()},
            TRIGGERS: {'data': (bytes([0, 1]) + bytes(18)).hex()}}}
        objective = {'key': 'obj_a_0', 'class': GROUP, 'parent': 'family',
                     'fields': {DEFINITION: {'data': struct.pack('>II', 1, 0).hex()}}}
        group = {'key': 'obj_a', 'class': GROUP, 'parent': '', 'fields': {OBJECTIVES: {'array': {'items': [
            struct.pack('>QQQ', int(GROUP[5:], 16), hash64('obj_a_0'), 0).hex().upper()]}}}}
        rows = {(GROUP, hash64('obj_a')): group, (GROUP, hash64('obj_a_0')): objective, (GROUP, hash64('family')): family}
        out = objective_programs(rows, refspec(GROUP, hash64('obj_a')), own, lambda row: main if row['key'] == 'family' else own)
        self.assertEqual(out[0]['points_valid'], {'locals': 0, 'body': [{'return': {'api': 'Lib.Newly', 'args': []}}]})
        self.assertEqual((out[0]['activation'], out[0]['triggers'][:3]), (5, [False, True, False]))
        self.assertNotIn('points_valid', objective_programs({(GROUP, hash64('obj_a')): group,
            (GROUP, hash64('obj_a_0')): dict(objective, parent='')}, refspec(GROUP, hash64('obj_a')), own)[0])

    def test_spot_condition_names_its_volume(self):
        text = ('do\n\treturn ObjectiveTrigger.EnteredVolume("2446202983646982", '
                '"DIST_DownTown|ots_a_spotvolume_01" );\nend;')
        match = ENTERED.search(text)
        self.assertEqual((match.group(1), match.group(2), match.group(3)),
                         ('2446202983646982', 'DIST_DownTown', 'ots_a_spotvolume_01'))
        self.assertEqual('%016x' % int(match.group(1)), '0008b0cf03e38706')

    def test_parameters_inherit_from_the_framework_family_then_default(self):
        text = lambda s: {'type': 'EA::Reflection::Text', 'data': s}
        floats = lambda v: {'type': 'EA::Reflection::Float', 'data': struct.pack('>f', v).hex().upper()}
        framework = {
            hash64('default'): ('', {RETURN_MESSAGE: text('ID_DEFAULT'), OWNED_TIME: floats(3.1), KILLED_TIME: floats(3.3),
                                     OUT_OF_BOUNDS_TIME: points(5)}),
            0xBF65AB4C87F0A118: ('default', {RETURN_MESSAGE: text('ID_OTS')}),
        }
        row = {'parent': 'Hash_BF65AB4C87F0A118', 'fields': {KILLED_TIME: floats(4.0)}}
        p = parameters(row, framework)
        self.assertEqual((p['out_of_bounds_time'], p['return_to_area_message']), (5, 'ID_OTS'))
        self.assertAlmostEqual(p['owned_display_time'], 3.1, places=5)
        self.assertAlmostEqual(p['killed_display_time'], 4.0, places=5)
        self.assertEqual(parameters({'parent': 'missing', 'fields': {}}, framework)['out_of_bounds_time'], None)

    def test_a_local_copy_of_a_family_row_is_walked_before_the_framework(self):
        from tools.asset_pipeline.challenges import PARAMS, local_params, merged_fields
        fw = {hash64('freeskate_activities'): ('', {'TimeLimit': 180.0, 'Warning': 10.0})}
        rows = [
            {'class': PARAMS, 'key': 'otl_dwtn_01_trick_02', 'parent': 'freeskate_activities_tricklist', 'fields': {}},
            {'class': PARAMS, 'key': 'freeskate_activities_tricklist', 'parent': 'freeskate_activities',
             'fields': {'TimeLimit': 300.0}},
            {'class': 'other', 'key': 'freeskate_activities_tricklist', 'parent': '', 'fields': {'TimeLimit': 1.0}},
        ]
        fields = merged_fields(rows[0], fw, local_params(rows))
        self.assertEqual((fields['TimeLimit'], fields['Warning']), (300.0, 10.0))
        self.assertNotIn('TimeLimit', merged_fields(rows[0], fw))

    def test_kept_dlc_map_keeps_its_challenges(self):
        with tempfile.TemporaryDirectory() as folder:
            old, new = Path(folder) / 'old', Path(folder) / 'new'
            old.mkdir()
            new.mkdir()
            rows = [{'id': 'ots_dwtn_01', 'map': 'DownTown'}, {'id': 'ots_dlc_01', 'map': 'DlcMap'}]
            (old / 'challenges.json').write_text(json.dumps({'format': 'skate3rust.challenges', 'version': 1,
                                                             'challenges': rows}), encoding='utf-8')
            (new / 'challenges.json').write_text(json.dumps({'format': 'skate3rust.challenges', 'version': 1,
                                                             'challenges': rows[:1]}), encoding='utf-8')
            counts = carry(old, new, {'DlcMap'})
            self.assertEqual(counts['challenges'], 1)
            ids = [c['id'] for c in json.loads((new / 'challenges.json').read_text(encoding='utf-8'))['challenges']]
            self.assertEqual(ids, ['ots_dwtn_01', 'ots_dlc_01'])

    def test_objective_titles_use_a_flat_list_as_the_owned_side(self):
        flat = [{'title_id': 'X'}, {'title_id': 'Hidden', 'display_in_hud': False}]
        self.assertEqual(objective_titles({'objectives': flat}), dict(owned=[dict(id='X', arg=None)], killed=[]))

    def test_objective_titles_follow_the_front_end_rules(self):
        film = dict(challenge_type=7, objectives=dict(owned=[
            dict(title_id='ID_A', title_arg='5'), dict(title_id='ID_HIDDEN', display_in_hud=False),
            dict(title_id='ID_MASTER', master=True)], killed=[]))
        self.assertEqual(objective_titles(film),
                         dict(owned=[dict(id='ID_A', arg='5')], killed=[]))
        spot = dict(challenge_type=9, owned_points=1000, killed_points=0,
                    objectives=dict(owned=[dict(title_id=None)], killed=[dict(title_id=None)]))
        self.assertEqual(objective_titles(spot),
                         dict(owned=[dict(id='ID_OBJECTIVE_BEAT_SCORE', arg='1000')], killed=[dict(id=None)]))
        race = dict(challenge_type=0x13, death_race_time=90.0)
        self.assertEqual(objective_titles(race)['killed'], [dict(id='ID_OBJECTIVE_DEATH_RACE_KILL', seconds=90.0)])
        self.assertEqual(objective_titles(dict(challenge_type=0x13))['killed'], [])

    def test_an_own_the_lot_row_keeps_its_sign_up_scene(self):
        from tools.asset_pipeline import challenges as c
        lot = {c.CHALLENGE_TYPE: {'data': '%08X' % c.LOT_TYPE}, c.LOT_CHILDREN: refspec(CHALLENGE, hash64('otl_a_gap')),
               c.SIGN_UP_EVENTS: {'array': {'items': ['00' * 16]}}}
        rows = {(CHALLENGE, 'otl_a'): ('', lot), (CHALLENGE, 'otl_b'): ('', {k: v for k, v in lot.items() if k != c.SIGN_UP_EVENTS}),
                (CHALLENGE, 'otl_a_gap'): ('', {})}
        by_hash = {(cls, hash64(key)): {'key': key} for cls, key in rows}
        lots = c.own_the_lots(rows, by_hash, {k: ('bank', None) for k in rows}, dict, {}, [])
        self.assertEqual([(r['id'], r['sign_up_events'], [x['id'] for x in r['children']]) for r in lots],
                         [('otl_a', 1, ['otl_a_gap']), ('otl_b', 0, ['otl_a_gap'])])


if __name__ == '__main__':
    unittest.main()
