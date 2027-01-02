import json
import struct
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from tools.asset_pipeline import world_audio
from tools.older_games import older_speech, skate1_speech, skate2_speech


def big4(files):
    head = 16 + sum(9 + len(name) for name in files)
    table, body = b'', b''
    for name, data in files.items():
        table += struct.pack('>II', head + len(body), len(data)) + name.encode() + b'\0'
        body += data
    return b'BIG4' + struct.pack('>III', 0, len(files), head) + table + body


def evt(events):
    """[(id, name, fields, [(values, clip)])] as an event table."""
    bodies = []
    for number, _, fields, records in events:
        start = 12 + world_audio._align4(2 * len(records)) + world_audio._align4(3 * len(fields))
        offsets, data = b'', b''
        for values, clip in records:
            offsets += struct.pack('>H', (start + len(data)) // 4)
            entry = 12 + 4 * len(values)
            data += bytes([1, 100, 1 << 2, 0, len(values), 0, 0, 0, entry // 4, 0, 0, 0])
            data += b''.join(struct.pack('>I', v) for v in values) + struct.pack('>H6x', clip)
        table = b''.join(bytes([255, f, 4]) for f in fields)
        bodies.append(struct.pack('>HHHBBBBBB', number, 100, 500, len(records), 0, len(fields) << 4, 100, 0, 0) +
                      offsets.ljust(world_audio._align4(len(offsets)), b'\0') + table.ljust(world_audio._align4(len(table)), b'\0') + data)
    at, offsets, blob = world_audio._align4(0x18 + 2 * len(events)), b'', b''
    for body in bodies:
        offsets += struct.pack('>H', (at + len(blob)) // 4)
        blob += body
    names, rows = b'', b''
    for _, name, *_ in events:
        rows += struct.pack('>I28x', len(names))
        names += name.encode() + b'\0'
    head = struct.pack('>HHIBB6xH6x', 0, 0, at + len(blob), 1, 0, len(events))
    return (head + offsets).ljust(at, b'\0') + blob + rows + names


def speech_big(prefix, events_name, events, clips):
    """clips: {stem: id}; each has two takes of 8 bytes."""
    row = struct.pack('>II', 3 << 24 | 44100, 100)
    return big4({events_name: evt(events),
                 f'{prefix}hdr.big': big4({f'{s}.hdr': struct.pack('>HBB4xB', n, 0, 2, 1) for s, n in clips.items()}),
                 f'{prefix}sth.big': big4({f'{s}.sth': struct.pack('>I', 0) + row + struct.pack('>I', 8) + row for s in clips}),
                 **{f'{s}.dat': bytes(16) for s in clips}})


def record(cls, key, fields, parent=''):
    return {'class': cls, 'key': key, 'parent': parent, 'fields': fields}


def value(*words, kind='>I'):
    return {'type': '', 'data': b''.join(struct.pack(kind, w) for w in words).hex()}


def array(*items):
    return {'type': '', 'array': {'items': [i.hex() for i in items]}}


def reference(event, group, key):
    return struct.pack('>IIQQQ', event, 0, group, key, 0)


def convert(module, language, files, collections):
    """(manifest, {bank: index}, the decoded clip folders) of `files` converted with a stand-in decoder."""
    def decode(_, folder, names, __):
        for name in names:
            (folder / f'{name}.wav').write_bytes((folder / name).read_bytes())
    with tempfile.TemporaryDirectory() as temporary, mock.patch.object(older_speech.audio_export, '_decode', decode), \
            mock.patch.object(older_speech.audio_export, 'cached', lambda *_: False), \
            mock.patch.dict('os.environ', {'SKATE_SETUP_SPEECH': '1', 'SKATE_SETUP_SPEECH_LANGUAGE': language}):
        root, output = Path(temporary) / 'disc', Path(temporary) / 'out'
        for name, data in files.items():
            (root / 'data/audio' / name).parent.mkdir(parents=True, exist_ok=True)
            (root / 'data/audio' / name).write_bytes(data)
        manifest = {}
        module.add(root, output, Path(temporary) / 'work', Path('decoder'), collections, manifest, lambda *_: None)
        found = {bank: json.loads((output / e['index']).read_text()) for bank, e in manifest['speech'].items()}
        takes = sorted(p.relative_to(output / 'speech').as_posix() for p in output.rglob('*.wav'))
        left = list((Path(temporary) / 'work').rglob('*')) if (Path(temporary) / 'work').exists() else []
    return manifest, found, takes, left


class Skate1(unittest.TestCase):
    COLLECTIONS = [
        record(skate1_speech.SYSTEM, 'default', {
            skate1_speech.VOICES['livingworld']: array(struct.pack('>5I', 63, 0x10, 1, 63, 0), struct.pack('>5I', 64, 0x10, 2, 64, 0)),
            skate1_speech.VOICES['maincast']: array(struct.pack('>5I', 7, 0x40, 0, 7, 0))}),
        record(skate1_speech.SPEAKERS, 'default', {skate1_speech.FAR_FIELD: value(15.0, kind='>f')}),
        record(skate1_speech.SPEAKERS, 'a_pro', {skate1_speech.PRO_FIELD: value(0x40)}, 'default'),
        record(skate1_speech.TUNING['1'][0], 'default', {skate1_speech.TUNING_LIST: array(
            reference(0x2013, 0, 0xAB), reference(0x2013, 0, 0xCD))}),
        record(skate1_speech.TUNING['1'][1], 'default', {skate1_speech.TUNING_FIELD: {'data': struct.pack('>f4Bi12xf12x', 0, 0, 1, 0, 0, 100, 100).hex()}}),
        record(skate1_speech.TUNING['1'][1], 'Hash_00000000000000AB', {skate1_speech.TUNING_FIELD: {
            'data': struct.pack('>f4Bi12xf12x', 0.5, 1, 0, 0, 0, 10, 40).hex()}})]

    def test_names(self):
        for old, new in {'L501_51_Warn_Tenm1_eng': '501_51_tenm1_Warn_L', 'C1001_45_Chal_Win': '1001_45_Chal_Win_C',
                         'M204_39_SUB_Land_Pho1': '204_39_pho1_SUB_Land_M', 'L1004_01_GenGreet_Ladd_eng': '1004_1_GenGreet_Ladd_L',
                         'Radio_Click_Ins': 'Radio_Click_Ins'}.items():
            self.assertEqual(skate1_speech.clip_name(old), new)

    def test_type_masks_translate_bit_by_bit(self):
        self.assertEqual(skate1_speech.kinds(0x280), skate1_speech.GRANNY | skate1_speech.JOCK)
        self.assertEqual(skate1_speech.kinds(0x10000), 0x10000)

    def test_bank(self):
        living = speech_big('livingworld', 'livingworldEvents.evt', [
            (0x2013, 'L501_Warn', [1, 2], [((0x10, 1), 5), ((0x10, 2), 6)]), (0x2001, 'L102_Very', [1, 2], [((0x10, 1), 7)]),
            (0x204C, 'L1004_Pro_Greet', [1], [((0x10,), 8)])],
            {'L501_63_Warn_Adtm1_eng': 5, 'L501_64_Warn_Adtm2_eng': 6, 'L102_63_Very_Adtm1_eng': 7, 'L1004_05_Greet_Dill_eng': 8})
        manifest, found, takes, left = convert(skate1_speech, 'english', {'english/livingworldspeech.big': living}, self.COLLECTIONS)
        rules = found['livingworld']['rules']
        self.assertEqual([e['id'] for e in rules['events']], [8210, 0x2801, 0x284C])
        self.assertEqual([r['values'] for r in rules['events'][0]['records']], [[1, 1], [1, 2]])
        self.assertEqual(rules['events'][2]['records'][0]['values'], [0x10])
        values = {(row['value'], row['kind']): row['requests'] for row in manifest['world_tuning']['speech_values']}
        self.assertEqual((values[8, 0], values[8, skate1_speech.GUARD], values[10, 0]), ([[8210]], [], [[0x2801]]))
        self.assertEqual(takes[:2], ['livingworld/102_63_adtm1_Very_L/00.wav', 'livingworld/102_63_adtm1_Very_L/01.wav'])
        self.assertEqual((len(takes), left), (6, []))  # not the pro's
        tuning = manifest['world_tuning']['speech_tuning']['1']
        self.assertEqual((tuning['8210']['probability'], tuning['8210']['priority'], tuning['10241']['probability']), (40, 10, 100))
        models = manifest['world_tuning']['ped_models']
        self.assertEqual((models['64']['kind'], models['64']['variant'], models['64']['far'], models['7']['cast_bit']), (1, 2, 15, 0x40))

    def test_models_take_the_voices_of_their_type_in_turn(self):
        tables = {'classes': {'livingworld_models': {
            name: {'parent': parent, 'fields': {}} for name, parent in (
                ('adult_male', 'x'), ('adult_male01', 'adult_male'), ('adult_male02', 'adult_male'),
                ('adult_male03', 'adult_male'), ('a_pro', 'marquee'), ('deran_chung', 'photographer'))}}}
        skate1_speech.give_voices(tables, self.COLLECTIONS)
        found = {name: row['fields'].get('voice') for name, row in tables['classes']['livingworld_models'].items()}
        self.assertEqual(found, {'adult_male': None, 'adult_male01': 63, 'adult_male02': 64, 'adult_male03': 63,
                                 'a_pro': 7, 'deran_chung': 39})

    def test_values_name_each_value_once_per_type(self):
        rows = [(value, kind) for value, kind, _ in skate1_speech.VALUES]
        self.assertEqual(len(rows), len(set(rows)))


class Skate2(unittest.TestCase):
    COLLECTIONS = [
        record(skate2_speech.SPEAKERS, 'one', {'Hash_EF9605D206F68DBD': value(41), 'Hash_492964E71634DA6D': value(1),
                                               'Hash_6BD295C16B243F93': value(1)}),
        record(skate2_speech.SPEAKERS, 'nobody', {'Hash_EF9605D206F68DBD': value(100)}),
        record(skate2_speech.SPEAKERS, 'pro', {'Hash_EF9605D206F68DBD': value(2), 'Hash_6F2933E977CF40DD': value(2)}),
        record(skate2_speech.SYSTEM, 'default', {skate2_speech.SYSTEM_GROUPS: array(
            *(struct.pack('>IIQQ', n, 0, 0, group) for n, group in ((1, 0xB), (41, 0xA), (42, 0xA))))}),
        record(skate2_speech.GROUPS, 'Hash_000000000000000A', {skate2_speech.GROUP_FIELDS['1']: array(reference(8210, 0, 0xCD))}),
        record(skate2_speech.GROUPS, 'Hash_000000000000000B', {skate2_speech.GROUP_FIELDS['1']: array(
            reference(8210, 0, 0xCE), reference(8202, 0, 0xCE))}),
        record(skate2_speech.TUNING, 'Hash_00000000000000CD', {skate2_speech.TUNING_FIELD: {
            'data': struct.pack('>f4Biff4x', 0.5, 0, 1, 1, 0, 100, 90, 8).hex()}}),
        record(skate2_speech.TUNING, 'Hash_00000000000000CE', {skate2_speech.TUNING_FIELD: {
            'data': struct.pack('>f4Biff4x', 0, 1, 0, 0, 0, 45, 10, 5).hex()}})]

    def files(self, language):
        return {f'{language}/livingworldspeech.big': speech_big('livingworld', 'livingworldOutput_Events.evt', [
                    (8210, '501_warn', [1, 2, 3], [((1, 1, 2), 5)]), (8203, '999_other', [1, 2], [((1, 1), 6)])],
                    {'501_41_adtm1_Warn_n': 5, '999_41_adtm1_Other': 6}),
                'english/maincastspeech.big': speech_big('maincast', 'maincastOutput_Events.evt', [
                    (0, 'O_101_pos', [1, 2, 3], [((0, 2, 1), 1)]), (6, 'O_202_impact_react', [1, 2], [((0, 2), 2)]),
                    (4, 'O_150_pro_pos', [1, 2, 3, 4], [((0, 0, 2, 4), 3)])],
                    {'101_02_pos_Dway': 1, '202_02_impact_Dway': 2, '150_02_pro_pos_Cole': 3})}

    def test_banks(self):
        manifest, found, takes, left = convert(skate2_speech, 'french', self.files('french'), self.COLLECTIONS)
        self.assertEqual([e['id'] for e in found['livingworld']['rules']['events']], [8210, 8203])
        cast = {e['id']: e['fields'] for e in found['maincast']['rules']['events']}
        self.assertEqual(cast, {0: [1, 2, 3], 6: [2, 1], 287: [1, 4, 2, 3]})
        self.assertEqual([t for t in takes if t.startswith('living')], [f'livingworld/501_41_adtm1_Warn_n/0{i}.wav' for i in (0, 1)])
        self.assertEqual((len(takes), left), (8, []))
        self.assertEqual(sorted(manifest['world_tuning']['ped_models']), ['2', '41'])

    def test_the_largest_group_decides(self):
        tuning = skate2_speech.tuning(self.COLLECTIONS)['1']
        self.assertEqual([(tuning[e]['priority'], tuning[e]['probability'], tuning[e]['repeat']) for e in ('8210', '8202')],
                         [(100, 90, 8), (45, 10, 5)])

    def test_without_decoding_the_index_is_written(self):
        with mock.patch.object(world_audio, 'speech_requested', lambda: False):
            manifest, _, takes, _ = convert(skate2_speech, 'english', self.files('english'), self.COLLECTIONS)
        self.assertEqual((manifest['speech']['livingworld']['audio'], takes), (None, []))


if __name__ == '__main__':
    unittest.main()
