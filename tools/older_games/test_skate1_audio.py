"""py -3.13 -m unittest tools.older_games.test_skate1_audio"""
import array as arrays
import json
import struct
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from tools.asset_pipeline import audio_export, world_audio
from tools.asset_pipeline.audio_formats import EMS_RECORD, NO_KEY, name_id, splc_patches
from tools.older_games import skate1_audio as audio, skate1_sounds
from tools.older_games.test_skate2_audio import FLOATS, INTS, array, grind, record
from tools.older_games.test_skate2_screens import big

LEVELS, NO_HARD = 'Hash_00000001000000AA', 'Hash_00000001000000BB'


def number(kind, value):
    return {'type': kind, 'data': struct.pack('>i' if kind == INTS else '>f', value).hex()}


def stream(codec=audio.XMA, samples=160, rate=16000, body=b'\1' * 8):
    return struct.pack('>4I', codec << 24 | rate, samples, 0x80000000 | len(body) + 8, samples) + body


def splice(layers=(2, 1), codec=audio.XAS):
    """A bank of a record per entry of `layers` and two samples."""
    records = b''.join(struct.pack('>IH2B4HI', 0, n, 0, count, 16384, 8192, 0, 0x7FFF, 0)
                       for n, count in enumerate(layers))
    members = b''.join(struct.pack('>5HbB4HhH', n % 2, 0, 8192, 4096, 250, -45, 0, 1500, 10, 1400, 3277, -410, 0)
                       for n in range(sum(layers)))
    sounds = [stream(codec), stream()]
    return struct.pack('>2I', len(records + members), len(layers)) + records + members + struct.pack(
        '>3I', 2, 0, len(sounds[0])) + b''.join(sounds)


def grain_bytes(chunks=3):
    sounds = [stream(samples=1600) for _ in range(chunks)]
    return struct.pack('>2f2I', 0.1, chunks / 10, chunks, 0x1C) + struct.pack(
        f'>{chunks}I', *(n * len(sounds[0]) for n in range(chunks))) + b''.join(sounds)


def sound_record(first, counts, levels):
    words = [first, *counts, 20000, 100, 0, 0, *struct.unpack('>2I', bytes.fromhex(levels[5:])), 0, 0]
    return {'type': 'made up', 'data': struct.pack('>16I', *words).hex()}


def settings():
    words = struct.pack(f'>{audio.SURFACE_WORDS}i', *range(audio.SURFACE_WORDS)).hex()
    wheels = {}
    for _, first, count, gain in audio.later.CONTACTS.values():
        wheels.update({'Hash_' + first: array(INTS, [0, 2]), 'Hash_' + count: array(INTS, [2, 1]),
                       'Hash_' + gain: array(FLOATS, [0.5, 0.25])})
    wheels.update({audio.HAND_FIRST: array(INTS, [0, 4, 6]), audio.HAND_COUNT: array(INTS, [4, 2, 3]),
                   audio.TAP_COUNT: array(INTS, [1, 2, 3, 1, 2, 3, 1, 1, 1]), audio.SCUFF_COUNT: array(INTS, [5, 6]),
                   audio.PLANT_COUNT: array(INTS, [4, 5, 5, 5, 5]), audio.LIFT_COUNT: array(INTS, [4, 4, 3, 2, 1])})
    sounds = {}
    for _, key, _, _, fields in audio.COLLISION_BANKS:
        for field in fields:
            hard = field != 'F512E3A5DFD6C51C'
            sounds.setdefault(key, {})[field if field in audio.NAMED else 'Hash_' + field] = sound_record(
                10, [1, 2, 3, 4, 5, 6, 7 if hard else 0], LEVELS if hard else NO_HARD)
    strengths = {'Hash_' + field: number(FLOATS, place) for fields in audio.IMPACTS.values()
                 for place, field in enumerate(fields)}
    levels = {name: number(INTS, 100 + n) for n, name in enumerate(audio_export.WINDOW_FIELDS)}
    return [
        record(*audio.SURFACES, **{audio_export.SURFACE_MAP[2]: {
            'type': 'made up', 'array': {'items': [words] * audio.MATERIALS}}}),
        record(audio_export.GRIND_CLASS, 'default', **grind()),
        record(audio_export.WHEEL_CLASS, 'default', **wheels),
        record(audio.IMPACT_CLASS, 'default', **strengths),
        *(record(audio_export.WINDOW_CLASS, key, **levels) for key in (LEVELS, NO_HARD)),
        *(record(audio.COLLISION_CLASS, key, **fields) for key, fields in sounds.items()),
        record(audio_export.ZONE_CLASS, 'Hash_%016X' % name_id('suburbs_1'), id=number(INTS, 1)),
        record(audio_export.REVERB_CLASS, 'Hash_%016X' % name_id('reverb01'))]


class SpliceTests(unittest.TestCase):
    def test_a_bank_reads_as_skate_3s(self):
        data = audio.splice_bank(splice(), 'made_up')
        tree = splc_patches(data)
        self.assertEqual(len(tree['records']), 2)
        self.assertEqual([s.codec for s in audio.streams('made_up.bnk', data)], [audio.XAS, audio.XMA])
        self.assertEqual(struct.unpack_from('>2f', data, 60 + 8), (0.5, 2.0))
        member = 60 + 2 * 36 + 12
        self.assertEqual(struct.unpack_from('>H2B', data, member), (0, 0, 0))
        values = struct.unpack_from('>9f', data, member + 4)
        for found, wanted in zip(values, (0.5, 1, 1, -45, 0.25, 0, 1.5, 0.01, 1.4)):
            self.assertAlmostEqual(found, wanted, places=5)
        for found, wanted in zip(struct.unpack_from('>2f', data, member + 44), (0.1, -0.1)):
            self.assertAlmostEqual(found, wanted, places=3)

    def test_a_bank_that_does_not_add_up_is_refused(self):
        for data in (splice()[:-4], splice() + b'more', splice(codec=5)):
            with self.assertRaises(ValueError):
                audio.splice_bank(data)


class GrainTests(unittest.TestCase):
    def test_chunks_are_joined(self):
        self.assertEqual(list(audio.joined([arrays.array('h', [1, 2, 3]), arrays.array('h', [7, 8, 9])], 4)),
                         [1, 2, 3, 5, 7, 8, 9])
        for chunks in ([[1, 2], [5]], [[1, 2, 3, 4, 5], [6]]):
            with self.assertRaises(ValueError):
                audio.joined([arrays.array('h', c) for c in chunks], 4)

    def test_chunks_fill_the_file(self):
        duration, found = audio.grain_chunks('a.grain', grain_bytes())
        self.assertAlmostEqual(duration, 0.3, places=6)
        self.assertEqual(len(found), 3)
        with self.assertRaises(ValueError):
            audio.grain_chunks('a.grain', grain_bytes() + b'more')

    def test_a_recording_reads_back(self):
        sound = audio.pcm_stream(b'\0\1' * 1600, 16000)
        found = audio.grain(audio.grain_file(0.1, sound))
        self.assertEqual((found.stream.offset, found.stream.samples, found.stream.codec), (16, 1600, audio.PCM))
        self.assertEqual(audio.first_stream(sound)[0].end, len(sound))
        with self.assertRaises(ValueError):
            audio.grain(audio.grain_file(0.5, sound))

    def test_written_files_keep_what_the_engine_reads(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / 'a.grain'
            path.write_bytes(audio.grain_file(0.1, audio.pcm_stream(b'\0\1' * 1600, 16000)))
            audio.without_samples(folder)
            self.assertEqual(path.stat().st_size, 32)


class SettingsTests(unittest.TestCase):
    def setUp(self):
        self.collections = audio.settings_as_later(settings())
        self.read = audio.lookup(self.collections)

    def test_values_follow_the_parents(self):
        child = {**record('a', 'child'), 'parent': 'default'}
        read, _ = audio.lookup([record('a', 'default', x=1), child])
        self.assertEqual((read('a', 'child', 'x'), read('a', 'child', 'y'), read('b', 'child', 'x')), (1, None, None))

    def test_surfaces_take_the_engines_count(self):
        rows = audio.widened(list(range(69)))
        self.assertEqual((len(rows), rows[68:70], rows[-1]), (95, [68, 0], 0))
        with self.assertRaises(ValueError):
            audio.widened(list(range(93)))

    def test_ranges(self):
        words = [10, 1, 2, 3, 4, 5, 6, 7]
        self.assertEqual(audio.ranges(words, False, False),
                         [[31, 7], [10, 1], [13, 3], [20, 5], [11, 2], [16, 4], [25, 6]])
        self.assertEqual(audio.ranges(words, True, False), [[31, 7], *[[10, 1]] * 3, *[[11, 2]] * 3])
        self.assertEqual(audio.ranges(words, True, True), [[10, 1]] * 7)

    def test_every_material_has_its_sounds_once(self):
        named = [m for *_, fields in audio.COLLISION_BANKS for materials in fields.values() for m in materials]
        self.assertEqual(sorted(named), sorted(set(range(82)) - {8, 75}))

    def test_collision_materials(self):
        rows, sounds = audio.collision_materials(*self.read)
        self.assertEqual(len(rows), audio.ENGINE_COUNT)
        self.assertEqual((rows[8]['kind'], rows[69]['kind'], rows[0]['kind']), (-1, -1, 0))
        self.assertIs(rows[95], rows[113])
        self.assertEqual([rows[m]['category'] for m in (0, 95, 96, 97)], [0, 1, 2, 0])
        self.assertEqual((rows[0]['landing'], rows[10]['landing']), (False, True))
        self.assertEqual((rows[0]['scale'], rows[0]['ids'][0]), (0.0, audio.RANGE_IDS))
        self.assertEqual((rows[95]['scale'], rows[95]['ids'][0], rows[95]['windows'][8:10]), (1.0, -1, [101, 101]))
        self.assertEqual(rows[0]['bands'], [0, 1, 2, 3])
        asked = [(bank, sound) for bank, sound, *_ in sounds]
        self.assertEqual(len(asked), len(set(asked)))
        self.assertIn([audio.COLLISIONS, audio.RANGE_IDS + 1, 'Skate_Cement', 10, 1], sounds)

    def test_missing_settings_are_refused(self):
        for cls in (audio.IMPACT_CLASS, audio.COLLISION_CLASS, audio_export.WINDOW_CLASS):
            with self.assertRaises(ValueError):
                audio.collision_materials(*audio.lookup([r for r in self.collections if r['class'] != cls]))

    def test_player_tuning(self):
        out = audio.player_tuning(audio_export.player_tuning)(self.collections)
        self.assertEqual((len(out['surface_table']), len(out['surface_table'][0])), (95, audio.SURFACE_WORDS))
        rows = {(bank, sound): rest for bank, sound, *rest in out['splice_redirects']}
        self.assertEqual(len(rows), len(out['splice_redirects']))
        self.assertEqual([rows[audio.COLLISIONS, n] for n in (1124, 1126, 1125)],
                         [['Splice_hands', 0, 4], ['Splice_hands', 4, 2], ['Splice_hands', 6, 3]])
        self.assertEqual(rows[audio.COLLISIONS, 1119], ['SK8_Foot_Catch', 1, 2])
        self.assertEqual(rows[audio.later.FOLEY, 94], ['Foot_Scrapes', 5, 6])
        self.assertEqual(rows[audio.COLLISIONS, 518], [audio.COLLISIONS, 0, 0])
        self.assertIn(10, out['landing_materials'])
        posters = out['collision']['posters']
        self.assertEqual([rows[audio.later.FOLEY, n] for n in (posters['plant_ids'][0], posters['plant_ids'][4],
                                                               posters['lift_ids'][1], posters['lift_ids'][4])],
                         [['SKATE_foot_pushes', 0, 4], ['Splice_grassfeet', 0, 5], ['Splice_Smoothconc', 5, 4],
                          ['Splice_grassfeet', 5, 1]])
        self.assertEqual(rows[audio.later.FOLEY, audio.PUSH], [audio.later.FOLEY, 0, 0])
        self.assertEqual(json.loads(json.dumps(out['rolling_patches']))['9'], 4)

    def test_zones_have_a_bed(self):
        zones, _ = audio_export.ambience_zones(self.collections, ['suburbs_1'], {1: '01_bed'})
        self.assertEqual([z['bed'] for z in zones.values()], ['01_bed'])

    def test_region_words_have_names(self):
        self.assertEqual((audio.REGIONS[0x36], audio.REGIONS[0x51], audio.REGIONS[0x6C], audio.REGIONS[0x86]),
                         ('entertainment', 'urbres_oldtown', 'warehouse_ratty_alt', 'reverb24'))


class MixerTests(unittest.TestCase):
    def test_objects_take_the_engines_numbers(self):
        player, physics = 2 << 29 | 1 << 16 | 8 << 4 | 2, 3 << 29 | 1 << 16 | 12
        board, other = 2 << 29 | 3 << 16, 1 << 29 | 7

        def table(*words, count=1):
            return struct.pack(f'>i3I{len(words)}I', count, 0, 0, 0, *words)
        parts = [table(physics, 1 << 16, other), None, table(1 << 16, 0, physics), table(1 << 16, 0, board, player),
                 struct.pack('>3I', 2, 6 << 26 | 5, 1 << 26 | 9), table(0, 1 << 16, player, 0, 0, 0, physics)]
        at, offsets, body = 28, [], b''
        for part in parts:
            offsets.append(-1 if part is None else at + len(body))
            body += part or b''
        data = struct.pack('>4I', 0, 2, 16, 0) + struct.pack('>2I', 24, 1 << 31) + struct.pack('>I6i', 0, *offsets) + body
        found = audio.mixer(data)
        words = struct.unpack(f'>{len(found) // 4}I', found)
        changed = [(a, b) for a, b in zip(struct.unpack(f'>{len(data) // 4}I', data), words) if a != b]
        there, here = 2 << 29 | 1 << 16 | 7 << 4 | 2, 3 << 29 | 1 << 16 | 10
        self.assertEqual(changed, [(physics, here), (physics, here), (player, there), (6 << 26 | 5, 3 << 26 | 5),
                                   (player, there), (physics, here)])


def sample_bank(slots):
    """A bank of one module whose player has an entry per slot, None for an empty one."""
    sounds = [stream(body=bytes([n]) * 8) for n in range(1 + max(s for s in slots if s is not None))]
    template, player = 128, 16
    table = template + player + 8
    entries = b''.join(struct.pack('>H10x', skate1_sounds.NO_SAMPLE if s is None else s) for s in slots)
    at = table + 4 + len(entries)
    head = bytearray(table)
    head[:4] = b'ABKC'
    struct.pack_into('>H', head, 10, 1)
    struct.pack_into('>2I', head, 28, 64, at)
    struct.pack_into('>I', head, 64 + 44, template)
    struct.pack_into('>I', head, 64 + 60, player)
    struct.pack_into('>I', head, template + player + 4, table)
    first = 12 + 4 * len(sounds)
    offsets = [first + n * len(sounds[0]) for n in range(len(sounds))]
    return bytes(head) + struct.pack('>I', len(slots)) + entries + b'S10A' + struct.pack(
        f'>2I{len(offsets)}I', 0, len(sounds), *offsets) + b''.join(sounds)


def program_image(named):
    """(image, base) of a program that registers {message: name}."""
    base, image = 0x82400000, bytearray(0x600000)

    def put(address, *words):
        struct.pack_into(f'>{len(words)}I', image, address - base, *words)

    def call(at, target):
        return 18 << 26 | target - at & 0x3FFFFFC | 1
    at = skate1_sounds.REGISTER
    for index, (number, name) in enumerate(named.items()):
        handler, text = 0x82500000 + 32 * index, 0x82508000 + 64 * index
        put(handler, 0x7D8802A6, 0x38600000 | number, call(handler + 8, skate1_sounds.SEND))
        image[text - base:text - base + len(name)] = name.encode()
        put(at, 0x3D608250, 0x386B0000 | handler & 0xFFFF, call(at + 8, skate1_sounds.HANDLER),
            0x3FC08251, 0x389E0000 | text - 0x82510000 & 0xFFFF, call(at + 20, skate1_sounds.NAMED))
        at += 24
    put(at, 0x4E800020)
    return bytes(image), base


class MenuTests(unittest.TestCase):
    NAMES = {0: 'PlayUpSound', 1: 'PlayMiscSound', 2: 'PlayAcceptSound', 3: 'PlayShuffled', 4: 'PlayLost', 5: 'PlayHud'}

    def read(self, messages=((0, 1), (0, 3), (1, 0), (2, 1000), (3, 1004), (4, 2), (5, 2001), (0x99, 1))):
        cls, key, field = skate1_sounds.MESSAGES
        rows = {'type': 'made up', 'array': {'items': [struct.pack('>2I', *row).hex() for row in messages]}}
        levels = {field: array(INTS, [32767, 16384, 100]) for *_, field in skate1_sounds.BANKS}
        return audio.lookup([record(cls, key, **{field: rows}), record(*skate1_sounds.LEVELS, **levels)])[0]

    def test_an_empty_entry_has_no_sample(self):
        data = sample_bank([1, None, 0])
        found = skate1_sounds.entries('a.abk', data)
        self.assertIsNone(found[1])
        self.assertEqual([found[0], found[2]],
                         [(stream(body=b'\1' * 8), 0.01), (stream(body=b'\0' * 8), 0.01)])
        with self.assertRaises(ValueError):
            skate1_sounds.entries('a.abk', b'ABKC' + bytes(200))

    def test_names_come_from_the_program(self):
        image, base = program_image(self.NAMES)
        self.assertEqual(skate1_sounds.message_names(image, base), self.NAMES)
        with self.assertRaises(ValueError):
            skate1_sounds.message_names(image[:64], base)
        with self.assertRaises(ValueError):
            skate1_sounds.message_names(program_image({})[0], base)

    def test_messages_play_their_bank(self):
        banks = {'FE.abk': sample_bank([0, None, 1]), 'PAUSE_MENU.abk': sample_bank(list(range(9))),
                 'HUD.abk': sample_bank([0, 1])}
        bank, table = skate1_sounds.front_end(self.read(), banks, self.NAMES)
        by_name = {sound['name']: sound for sound in table['sounds'].values()}
        self.assertEqual(table['bank'], 'sk8_menu')
        self.assertEqual(table['sounds']['%016X' % name_id('PlayUpSound')], by_name['PlayUpSound'])
        self.assertEqual({name: by_name[name]['id'] for name in self.NAMES.values()},
                         {'PlayUpSound': 1, 'PlayMiscSound': 0, 'PlayAcceptSound': 3, 'PlayShuffled': 7, 'PlayLost': 0,
                          'PlayHud': 13})
        self.assertAlmostEqual(by_name['PlayHud']['level'], 16384 / 32767)
        self.assertEqual(by_name['core_a_button']['id'], 3)
        self.assertNotIn('core_b_button', by_name)
        records = splc_patches(bank)['records']
        self.assertEqual([[m[0] for m in record[0]['members']] for record in records],
                         [[0], [0], [1], [2], [3], [4], [5], [6, 7, 8, 9, 10], *([n] for n in range(7, 13))])
        self.assertEqual(len(audio.streams('sk8_menu.bnk', bank)), 13)
        # Gain, pitch and seconds of the first record's layer: the engine ends a sound after its seconds.
        member = struct.unpack_from('>9f', bank, 60 + 36 * len(records) + 12 + 4)
        for found, wanted in zip(member, (1, 1, 1, 0, 0, 0, 0.01, 0, 0)):
            self.assertAlmostEqual(found, wanted)

    def test_a_missing_bank_silences_its_own_sounds(self):
        _, table = skate1_sounds.front_end(self.read(), {'FE.abk': sample_bank([0])}, self.NAMES)
        ids = {sound['name']: sound['id'] for sound in table['sounds'].values()}
        self.assertEqual((ids['PlayUpSound'], ids['PlayAcceptSound'], ids['PlayHud']), (1, 0, 0))
        with self.assertRaises(ValueError):
            skate1_sounds.front_end(self.read(), {}, self.NAMES)


class DiscTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.sounds = self.root / 'data/audio'
        self.sounds.mkdir(parents=True)

    def disc(self, **archives):
        for name in audio.ARCHIVES:
            (self.sounds / name).write_bytes(big(archives.get(name.removesuffix('.big'), {})))
        for name in audio.EMITTERS:
            (self.sounds / name).write_bytes(b'ems')

    def test_the_split_archives_read_as_one(self):
        self.disc(rolling={'a.abk': b'ABKC'}, skateboard={'WHEELS_FLIP.abk': b'ABKC'},
                  splicercollision={audio.BOARD_BANK + '.bnk': splice()})
        files = audio.archives({})(self.sounds / 'audiofiles.big')
        found = {e.path: files.read(e) for e in files.entries}
        self.assertEqual(set(found), {*audio.EMITTERS, 'a.abk', audio.COLLISIONS + '.bnk'})
        self.assertEqual(found[audio.COLLISIONS + '.bnk'], audio.splice_bank(splice(), audio.COLLISIONS))
        self.assertEqual(files.names['splicercollision.big'], [audio.COLLISIONS + '.bnk'])

    def test_recordings_are_split_into_wheels_and_grains(self):
        sound = audio.pcm_stream(b'\0\1' * 1600, 16000)
        archive = audio.archives({'Whls_spins_a.grain': (0.1, sound), 'road.grain': (0.1, sound)})
        wheels, grains = archive(self.sounds / 'wheels.big'), archive(self.sounds / audio.GRAINS)
        self.assertEqual({e.path: wheels.read(e) for e in wheels.entries}, {'Whls_spins_a.snr': sound})
        self.assertEqual([e.path for e in grains.entries], ['road.grain'])

    def test_emitter_records_have_no_flags_and_no_gains(self):
        size = EMS_RECORD.size - 16
        first = struct.pack('>I10fIQ', 7, *range(1, 11), 0x803F, 99)
        records = audio.emitter_records(struct.pack('>I', 2) + first + bytes(size))
        self.assertEqual(len(records), 2)
        self.assertEqual(records[0], {'index': 7, 'flags': 0, 'position': [1, 2, 3], 'extent': [4, 5, 6],
                                      'scalars': [7, 8, 9, 10], 'sound_id': 99, 'gains': [1, 1, 1, 1]})
        with self.assertRaises(ValueError):
            audio.emitter_records(struct.pack('>I', 2) + bytes(2 * EMS_RECORD.size))

    def test_sources_are_restored_and_only_banks_on_the_disc_are_asked_for(self):
        self.disc(splicercollision={'Skate_Cement.bnk': splice()})
        before = audio_export.BigArchive, audio_export.BANKS, audio_export.grain, world_audio.WORLD_BANKS
        said = []
        with audio.skate1_sources(self.root, settings(), {}, said.append) as lacking:
            self.assertEqual(audio_export.BANKS, ('Skate_Cement.bnk',))
            self.assertEqual((audio_export.frontend_sounds([]), len(said)), ({}, 1))
            self.assertIn('Skate_Collisions.bnk', lacking)
        self.assertEqual(before, (audio_export.BigArchive, audio_export.BANKS, audio_export.grain,
                                  world_audio.WORLD_BANKS))

    def test_menus_and_own_banks_are_asked_for(self):
        self.disc(pedestrian={'Footsteps.abk': b'ABKC'})
        with patch.object(skate1_sounds, 'load', return_value=(b'SPLC', {'bank': 'sk8_menu', 'sounds': {}})), \
                audio.skate1_sources(self.root, settings(), {}) as lacking:
            self.assertEqual(set(audio_export.BANKS), {'sk8_menu.bnk', 'Footsteps.abk'})
            self.assertEqual(audio_export.frontend_sounds([])['bank'], 'sk8_menu')
            self.assertNotIn('sk8_menu.bnk', lacking)

    def converted(self, export):
        self.disc()
        (self.sounds / audio.GRAINS).write_bytes(big({}))
        private = self.root / 'assets/private'
        (private / 'stock').mkdir(parents=True)
        (private / 'stock/skater-collections.json').write_text(json.dumps({'collections': settings()}), encoding='utf-8')
        with patch.object(audio.engine, 'dependency', return_value=Path('decoder')), \
                patch.object(audio_export, 'convert', export):
            return private, audio.convert(self.root, self.root / 'assets', self.root / 'work', lambda *_: None)

    def test_convert_names_the_citys_emitters(self):
        def export(_, private, *rest):
            (private / 'audio/grains').mkdir(parents=True)
            return {'version': 1, 'emitters': {'skate': [{'kind': 0}, {'kind': 4}, {}]}}
        private, manifest = self.converted(export)
        self.assertEqual(manifest['emitters'], {'skate': [{'kind': 1}, {'kind': 5}, {}]})
        self.assertEqual(manifest['mod_maps'], {audio.MAP: {'ems': ['skate']}})
        self.assertEqual(json.loads((private / 'audio/audio_manifest.json').read_text()), manifest)

    def test_a_failed_export_leaves_a_note_and_no_audio(self):
        def export(_, private, *rest):
            (private / 'audio').mkdir()
            raise ValueError('broken')
        private, manifest = self.converted(export)
        self.assertIsNone(manifest)
        self.assertFalse((private / 'audio').exists())
        self.assertTrue((private / 'audio-availability.json').is_file())


if __name__ == '__main__':
    unittest.main()
