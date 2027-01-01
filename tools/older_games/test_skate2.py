import struct
import sys
import unittest

import numpy as np

from tools.older_games import games, skate2_grading, skate2_map, skate2_materials, skate2_places, skate2_rows, skate2_sky

for path in (skate2_map.TOOLS / 'vendor/utt', skate2_map.MAP_TOOLS):
    sys.path.insert(0, str(path))


class Skate2(unittest.TestCase):
    def test_a_light_page_holds_what_the_shader_squares(self):
        page, color = bytes([64, 128, 255, 255]), bytes([85, 85, 85, 255])
        for layer, value in ((0, 64), (1, 128), (2, 255)):
            self.assertEqual(skate2_materials.bake((1, 1, page), (1, 1, color), layer)[0], value)
            # Without a color page the layer stays as it is.
            self.assertEqual(skate2_materials.bake((1, 1, page), None, layer)[0], value)
        bright = skate2_materials.bake((1, 1, page), (1, 1, bytes([255, 0, 0, 255])), 1)
        self.assertEqual(bright[:3], bytes([round(128 * 3 ** .5), 0, 0]))

    def test_only_meshes_of_trigger_volumes_are_dropped(self):
        mesh = 0x80006
        rows = [(0, 0xEB000A), (20, 0xEB000A), (40, 0x80001), (160, 0x80001), (0, mesh), (0, mesh), (0, mesh)]
        body = bytearray(400)
        struct.pack_into('>4I', body, 0, 0, 0, 0, 2)    # the world owns mesh 4
        struct.pack_into('>4I', body, 20, 9, 0, 0, 3)   # a trigger owns mesh 5; nothing owns 6
        struct.pack_into('>2I', body, 40 + 0x40, 6, 4)
        struct.pack_into('>2I', body, 160 + 0x40, 6, 5)
        head = bytearray(0x34)
        struct.pack_into('>I', head, 0x20, len(rows))
        struct.pack_into('>I', head, 0x30, 0x34 + len(body))
        table = b''.join(struct.pack('>6I', 0x34 + at, 0, 0, 0, 0, kind) for at, kind in rows)
        self.assertEqual(skate2_map.triggers(bytes(head + body) + table, mesh), {1})

    def test_collision_offsets_are_unsigned_only_while_skate2_converts(self):
        import retail_collision_mesh as rcm
        cluster = bytes(rcm.CLUSTER_HEADER_SIZE) + struct.pack('>3i3H', 10, 20, 30, 40000, 1, 2)
        read = lambda: rcm._decode_vertices(cluster, 1, 1, 1.0, len(cluster))[0]
        self.assertLess(read()[0], 0)
        with skate2_map.skate2_collision():
            self.assertEqual(read(), (40010.0, 21.0, 32.0))
        self.assertLess(read()[0], 0)

    def test_the_citys_pieces_follow_its_own_stream(self):
        prep = type('Prep', (), {})()
        load = prep.load_district_stream = lambda directory, kind, district: [(kind, district)]
        with skate2_map.with_pieces(prep, [skate2_map.Path('work/pieces/GVR')]):
            self.assertEqual(prep.load_district_stream('city', 'Sim', 'BAM'), [('Sim', 'BAM'), ('Sim', 'GVR')])
        self.assertIs(prep.load_district_stream, load)

    def test_places_come_from_the_games_own_lists(self):
        hexed = lambda name: f'{skate2_places.key_hash(name):016X}'
        text = lambda data: {'type': 'text', 'data': data}
        refs = lambda *names: {'type': 'refs', 'data': '', 'array': {'items': ['0' * 16 + hexed(n) + '0' * 16 for n in names]}}
        info = lambda *v: text(struct.pack('>7i', *v).hex())
        binary = b'map512\0spot\0lost\0'
        place = lambda key, label, at, **more: {'class': 'fe_locations', 'key': key, 'parent': 'default', 'fields': {
            skate2_places.LABEL: text(label), skate2_places.LOCATOR: text(f'{at:08X}'), **more}}
        rows = [
            {'class': 'fe_locations', 'key': 'default', 'parent': '', 'fields': {
                skate2_places.WORLD: text('BAM'), skate2_places.MAP_INFO: info(0, 10, -10, 20, -20, 30, 60)}},
            place('yard', 'ID_YARD', 7), place('gone', 'ID_YARD', 12), place('nameless', 'ID_NONE', 7),
            place('indoors', 'ID_YARD', 7, **{skate2_places.WORLD: text('DIST_Other')}), place('unlisted', 'ID_YARD', 7),
            {'class': 'fe_location_group', 'key': 'map', 'parent': '', 'fields': {}},
            {'class': 'fe_location_group', 'key': 'Hash_17577AB7DEC354E2', 'parent': 'map', 'fields': {
                skate2_places.LOCATIONS: refs('yard', 'gone', 'nameless', 'indoors')}},
            {'class': 'fe_location_group', 'key': 'freeskate', 'parent': '', 'fields': {skate2_places.LOCATIONS: refs('yard')}},
        ]
        found = skate2_places.places(rows, binary, {'ID_YARD': 'The Yard'}, {'spot': [[1]]}, 'City')
        self.assertEqual([(p['id'], p['name'], p['map'], p['matrix']) for p in found['destinations']],
                         [('yard', 'The Yard', 'City', [[1]])])
        self.assertEqual(found['map'], {'picture': 'map512', 'bounds': [10, -10, 20, -20, 30, 60]})
        self.assertEqual((found['map_groups'], found['free_skate']), ([{'label': 'ID_STUFFMENU_CATEGORY_LANDMARK_PARKS', 'places': ['yard']}], ['yard']))

    def test_the_sky_adds_detail_around_its_middle(self):
        gradient = np.full((2, 4, 4), 102, np.uint8)
        picture, scale = skate2_sky.panorama(gradient, np.full((2, 4, 4), 153, np.uint8), 1., (1., 1., 1.))
        self.assertEqual((scale, tuple(picture[0, 0])), (1., (128, 128, 128, 255)))

    def test_the_identity_cube_stays_exact(self):
        grid = np.arange(32 ** 3)
        rgb = np.stack([grid % 32, grid // 32 % 32, grid // 1024], -1) * 255 // 31
        shuffled = np.random.default_rng(1).permutation(rgb).astype(np.uint8).tobytes()
        cell = skate2_grading.untile(shuffled)
        out = np.frombuffer(skate2_grading.cube(shuffled, cell), np.uint8).reshape(-1, 4)
        self.assertTrue((out[:, :3] == rgb).all() and (out[:, 3] == 255).all())

    def test_missing_settings_come_from_skate2_and_the_discs_own_stay(self):
        classes = {}
        for i, (cls, field) in enumerate(dict.fromkeys(skate2_rows.MOVED.values())):
            classes.setdefault(cls, {})[field] = skate2_rows.value(float(i))
        classes['physics_bodyspin'] = {n: skate2_rows.value(5.0) for n in skate2_rows.SPINS.values()}
        classes['physics_manual'] = {'MaxTiltAngle': skate2_rows.value(24.0)}
        for cls in skate2_rows.ADDED:
            classes.setdefault(cls, {})
        classes['physics_slide']['Hash_DE162591FD9D91D7'] = 'own'
        ramp = [i / 7 for i in range(8)]
        classes['physics_wipeout'].update({
            'Hash_CC33EF985FB17F0D': skate2_rows.value(10.0), 'Hash_B1A0D1FF60753B23': skate2_rows.value(24.0),
            'Hash_7699AD57D67286AC': skate2_rows.value(0.0),
            'Hash_D00D6DCAF15848E2': {'data': struct.pack('>16f', *ramp, *reversed(ramp)).hex()}})
        # Back (1) to forward (-1): no movement behind, full in front; steering only to the side.
        behind = [-1 + i * 2 / 15 for i in range(16)]
        classes['inputlistener'] = {
            'Hash_9B941C683F390916': skate2_rows.graph(behind, [1.0 if x < 0 else -0.01 for x in behind]),
            'Hash_CAC40CCB7D0E2C8C': skate2_rows.graph(behind, [1.0 if abs(x) < 0.3 else 0.0 for x in behind])}
        classes['physics_state_offboard'] = {
            'Hash_9A266DA3B97D0018': {'type': 'Sk8::PointGraphData8', 'data': struct.pack('>16f', *ramp, *ramp).hex()},
            'Hash_E8C68CDBC3A35230': skate2_rows.graph(ramp, [80 * x for x in ramp])}
        classes['physics_state_offboard_air']['Hash_45C5A49D09A5A3E3'] = skate2_rows.value(0.7)
        disc = {'collections': [{'class': c, 'key': 'default', 'parent': '', 'fields': f} for c, f in classes.items()]}
        disc['collections'].append({'class': 'physics_mode', 'key': 'easy', 'parent': '', 'fields': {'own': 1}})
        disc['collections'] += [
            {'class': 'camera_tracker', 'key': 'distance', 'parent': '', 'fields': {
                n: skate2_rows.value(float(i)) for i, n in enumerate(skate2_rows.TRACKERS.values())}},
            {'class': 'camera_shots', 'key': 'low', 'parent': '', 'fields': {}},
            {'class': 'camera_shots', 'key': 'shots', 'parent': 'low', 'fields': {}}]
        skate2_rows.fill(disc)
        rows = {(r['class'], r['key']): r['fields'] for r in disc['collections']}
        self.assertEqual(rows['physics_mode', 'easy'], {'own': 1})
        normal = rows['physics_mode', 'normal']
        self.assertEqual(normal['GrindLockDist'], classes['physics_trajectory']['GrindLockToCentreDist'])
        self.assertEqual(normal['JumpMinHeight'], normal['Hash_BE3F74F978D777E5'])
        self.assertEqual(normal['EasyBodySpins'], {'type': skate2_rows.BOOLEAN, 'data': '00'})
        self.assertEqual(rows['physics_bodyspin', 'default']['Hash_BEA30B5DC6AFF26A'], skate2_rows.value(5.0))
        self.assertEqual(rows['physics_slide', 'default']['Hash_DE162591FD9D91D7'], 'own')
        self.assertEqual(rows['physics_manual', 'default']['BrakeTiltAngle'], skate2_rows.value(24.0))
        curve = rows['physics_airstates', 'default']['Hash_AA79C93673533C5B']['data']
        self.assertEqual({round(y, 6) for y in struct.unpack('>20f', bytes.fromhex(curve))[12:]}, {0.8})
        landing = struct.unpack('>20f', bytes.fromhex(rows['physics_wipeout', 'default']['Hash_4F08D9BAE6831524']['data']))
        self.assertEqual([round(v, 4) for v in (landing[4], landing[5], landing[11], landing[12], landing[19])],
                         [10.0, 12.0, 24.0, 1.5708, 0.0])
        foot, off = rows['physics_biped', 'default'], rows['physics_state_offboard', 'default']
        floats = lambda field: struct.unpack(f">{len(field['data']) // 8}f", bytes.fromhex(field['data']))
        walk, move, turn = floats(foot['SpeedVsInput']), floats(off['Hash_DF759B46440F16E9']), floats(off['TurnVsStickAngle'])
        self.assertEqual((walk[20], round(walk[-1], 2)), (0.0, 3.57))
        self.assertEqual((move[12], move[-1]), (0.0, 1.0), 'forward walks, back does not')
        self.assertEqual((turn[12], max(turn[12:]), turn[-1]), (0.0, 1.0, 0.0))
        self.assertEqual(floats(foot['TurnVsSpeed'])[-1], 120.0)
        self.assertEqual(foot['JumpHeight'], skate2_rows.value(0.7))
        tracker = rows['camera_tracker', 'distance']
        self.assertEqual(tracker['FastSpeedClamp'], tracker['SpeedClamp'])
        self.assertEqual(rows['camera_shots', 'low'], {skate2_rows.TENTH_WEIGHT: skate2_rows.value(0.0)})
        self.assertEqual(rows['camera_shots', 'shots'], {})
        before = len(disc['collections'])
        self.assertEqual(len(skate2_rows.fill(disc)['collections']), before)

    def test_values_stored_in_another_form_keep_their_numbers(self):
        floats = lambda *v: struct.pack(f'>{len(v)}f', *v).hex().upper()
        rate, low = skate2_rows.RUMBLE_CURVES[:2]
        rising = [i / 7 for i in range(8)]
        part = {'type': 'Sk8::Physics::SkeletonDriveData', 'data': floats(.2, .3, .1, .4, .5, .25) + '01000000' + floats(2)}
        converted = {'collections': [
            {'class': 'physics_skeleton_drives', 'key': 'default', 'parent': '', 'fields': {'PART_HIPS': part}},
            {'class': 'rumble', 'key': 'push', 'parent': '', 'fields': {
                rate: {'type': skate2_rows.FLOAT, 'data': floats(3)},
                low: {'type': 'Sk8::PointGraphData8', 'data': floats(*rising, *[2 * v for v in rising])}}}]}
        rows = skate2_rows.Collections(converted)
        for _ in range(2):
            skate2_rows.reshape(rows)
            self.assertEqual(part['data'], floats(.2, .3, .1, .4, 1, .5, .25) + '01000000' + floats(2))
            fields = converted['collections'][1]['fields']
            self.assertEqual(fields[rate], skate2_rows.value([3.0]))
            self.assertEqual(fields[low], skate2_rows.graph(rising, [2 * v for v in rising]))

    def test_games_are_known_by_title(self):
        head = bytearray(64)
        head[:4] = b'XEX2'
        struct.pack_into('>I', head, 20, 1)
        struct.pack_into('>2I', head, 24, 0x00040006, 40)
        for game in games.GAMES:
            struct.pack_into('>I', head, 52, game.title_id)
            self.assertEqual(games.by_title(games.xex_title(bytes(head))), game)
        self.assertIsNone(games.xex_title(b'MZ'))


if __name__ == '__main__':
    unittest.main()
