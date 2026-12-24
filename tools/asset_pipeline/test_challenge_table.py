import json
import os
import struct
import tempfile
import unittest
from pathlib import Path

from tools.asset_pipeline.challenge_table import (CHALLENGES, GLOBAL_DATA, LOCAL_DATA, TableError, build, read_rows,
                                                  read_schema, write)
from tools.asset_pipeline.vlt import hash64

GLOBAL_CLASS = hash64('challenge_global_data')
LOCAL_CLASS = hash64('challenge_local_data')
HEAT_CLASS = 0xE933655B7553D1DE
TITLE, UNSET, HEATS, TIME = (hash64(n) for n in ('Title', 'NeverSet', 'RaceHeats', 'KilledItTime'))
CLASS_KIND, ROW_KIND = 0x2A7895AC4A876152, 0xAD303B8F42B3307E


def ref(cls, key, size=24):
    return struct.pack('>QQ', cls, key).ljust(size, b'\0').hex().upper()


def value(type_name, raw):
    return {'type': type_name, 'hex': raw}


def row(parent, fields, vault=0, layout=None):
    return {'parent': parent, 'fields': fields, 'layout': layout or {}, 'vault': vault}


def definition(type_name, size, array=False):
    return {'type': type_name, 'array': array, 'size': size, 'max': 0, 'flags': 4 | int(array), 'offset': 0,
            'alignment': 2}


CLASSES = {
    CHALLENGES: {'fields': {GLOBAL_DATA: definition('Attrib::RefSpec', 24),
                            LOCAL_DATA: definition('AttribSysUtils::tVaultedRefSpec', 32)},
                 'layout_size': 0, 'static': None},
    GLOBAL_CLASS: {'fields': {TITLE: definition('EA::Reflection::Text', 4), UNSET: definition('EA::Reflection::Float', 4)},
                   'layout_size': 0, 'static': None},
    LOCAL_CLASS: {'fields': {HEATS: definition('Sk8::Challenge::tRaceHeatDefinition', 24, array=True)},
                  'layout_size': 0, 'static': None},
    HEAT_CLASS: {'fields': {TIME: definition('EA::Reflection::Float', 4)}, 'layout_size': 0, 'static': None},
}


def challenge_rows(key):
    return {(CHALLENGES, key): row(hash64('races'), {}),
            (GLOBAL_CLASS, key): row(hash64('races'), {TITLE: dict(value('EA::Reflection::Text', '00000010'),
                                                                   text='t')})}


class Build(unittest.TestCase):
    def setUp(self):
        a, b = hash64('race_a'), hash64('race_b')
        self.a, self.b = a, b
        self.shared = {
            (CHALLENGES, hash64('races')): row(0, {
                GLOBAL_DATA: value('Attrib::RefSpec', ref(GLOBAL_CLASS, hash64('races'))),
                LOCAL_DATA: value('AttribSysUtils::tVaultedRefSpec', ref(LOCAL_CLASS, hash64('races'), 32))}),
            (GLOBAL_CLASS, hash64('races')): row(0, {}),
            (LOCAL_CLASS, hash64('races')): row(0, {}, vault=1),
            (CHALLENGES, hash64('unrelated')): row(0, {}),
        }
        for key in (a, b):
            self.shared.update(challenge_rows(key))
            self.shared[CHALLENGES, key]['fields'] = {
                GLOBAL_DATA: value('Attrib::RefSpec', ref(GLOBAL_CLASS, key)),
                LOCAL_DATA: value('AttribSysUtils::tVaultedRefSpec', ref(LOCAL_CLASS, key, 32))}
        heats = {'type': 'Sk8::Challenge::tRaceHeatDefinition',
                 'items': [ref(HEAT_CLASS, hash64('heat_1')), ref(HEAT_CLASS, hash64('heat_gone'))]}
        self.locals = {
            a: {(LOCAL_CLASS, a): row(hash64('races'), {HEATS: heats}, vault=2),
                (HEAT_CLASS, hash64('heat_1')): row(0, {TIME: value('EA::Reflection::Float', '42C80000')}, vault=2),
                (HEAT_CLASS, hash64('never_reached')): row(0, {}, vault=2)},
            b: {(LOCAL_CLASS, b): row(hash64('race_a'), {}, vault=3)},
        }

    def run_build(self, keys=None):
        return build(CLASSES, self.shared, self.locals, keys or [self.a, self.b], {self.a: 'race_a', self.b: 'race_b'})

    def test_providers_parents_and_references(self):
        doc, report = self.run_build()
        a = doc['challenges']['%016X' % self.a]
        self.assertEqual(a['name'], 'race_a')
        self.assertEqual(a['providers'], [['%016X' % c, '%016X' % k] for c, k in
                                          ((CHALLENGES, self.a), (GLOBAL_CLASS, self.a), (LOCAL_CLASS, self.a))])
        local = a['rows']['%016X' % HEAT_CLASS]
        self.assertIn('%016X' % hash64('heat_1'), local, 'a RefSpec array element is followed')
        self.assertNotIn('%016X' % hash64('never_reached'), local)
        self.assertEqual(local['%016X' % hash64('heat_1')]['fields']['%016X' % TIME]['hex'], '42C80000')
        self.assertIn('%016X' % hash64('races'), doc['rows']['%016X' % LOCAL_CLASS], 'parent chain into shared rows')
        self.assertNotIn('%016X' % hash64('unrelated'), doc['rows']['%016X' % CHALLENGES])
        self.assertEqual(doc['missing'], [['%016X' % HEAT_CLASS, '%016X' % hash64('heat_gone')]])
        self.assertIn('1 references to rows not in the vaults', report[0])
        # race_b's local row inherits from race_a's: found in race_a's own vault, exported as a shared row.
        self.assertIn('%016X' % self.a, doc['rows']['%016X' % LOCAL_CLASS])
        self.assertEqual(doc['rows']['%016X' % LOCAL_CLASS]['%016X' % self.a]['vault'], 2)

    def test_class_defines_unset_field_and_array_items(self):
        doc, _ = self.run_build()
        fields = doc['classes']['%016X' % GLOBAL_CLASS]['fields']
        self.assertEqual(fields['%016X' % UNSET], {'type': 'EA::Reflection::Float', 'array': False, 'size': 4, 'flags': 4})
        heats = doc['challenges']['%016X' % self.a]['rows']['%016X' % LOCAL_CLASS]['%016X' % self.a]['fields']
        self.assertEqual(len(heats['%016X' % HEATS]['items']), 2)
        self.assertTrue(doc['classes']['%016X' % LOCAL_CLASS]['fields']['%016X' % HEATS]['array'])

    def test_missing_provider_skips_the_challenge(self):
        del self.locals[self.b][LOCAL_CLASS, self.b]
        doc, report = self.run_build()
        self.assertEqual(list(doc['challenges']), ['%016X' % self.a])
        self.assertIn('race_b: LocalData', report[1])

    def test_deterministic(self):
        first = json.dumps(self.run_build()[0])
        self.shared = dict(reversed(list(self.shared.items())))
        self.assertEqual(first, json.dumps(self.run_build([self.b, self.a])[0]))

    def test_write_remaps_vaults(self):
        doc, _ = self.run_build()
        with tempfile.TemporaryDirectory() as temp:
            out = write(doc, [('banks', b'B'), ('framework', b'FF'), ('local/race_a', b'AAA'), ('local/race_b', b'C')],
                        Path(temp), report=lambda _: None)
            self.assertEqual([v['name'] for v in out['vaults']], ['banks', 'framework', 'local/race_a', 'local/race_b'])
            self.assertEqual((Path(temp) / 'vaults.bin').read_bytes(), b'BFFAAAC')
            self.assertEqual(json.loads((Path(temp) / 'data.json').read_text(encoding='utf-8'))['vaults'][2]['offset'], 3)


def _vault(stem, records, binary):
    """A minimal vault pair: an export chunk listing `records` [(kind, bytes)], their data chunk, the end chunk."""
    header = 8 + 8 + 24 * len(records)
    at = header + 8
    exports, data = b'', b''
    for kind, raw in records:
        exports += struct.pack('>QQII', 0, kind, len(raw), at + len(data))
        data += raw
    vlt = (struct.pack('>II', 0x4578704E, header) + struct.pack('>Q', len(records)) + exports
           + struct.pack('>II', 0x44617441, 8 + len(data)) + data + struct.pack('>II', 0x456E6443, 8))
    Path(stem).with_suffix('.vlt').write_bytes(vlt)
    Path(stem).with_suffix('.bin').write_bytes(binary)


class Vaults(unittest.TestCase):
    def schema(self, temp, type_name):
        name = type_name.encode() + b'\0'
        defs = (struct.pack('>QQHHHBB', TITLE, hash64(type_name), 0, 4, 0, 4, 2)
                + struct.pack('>QQHHHBB', HEATS, hash64('EA::Reflection::Float'), 0, 4, 4, 5, 2))
        _vault(Path(temp) / 'schema', [(CLASS_KIND, struct.pack('>QIIIIII', GLOBAL_CLASS, 0, 2, 0, 0, 0, 0))],
               defs + b'EA::Reflection::Float\0' + name)
        return read_schema(Path(temp) / 'schema', [])

    def test_schema_and_rows(self):
        with tempfile.TemporaryDirectory() as temp:
            classes = self.schema(temp, 'EA::Reflection::Int32')
            self.assertEqual(classes[GLOBAL_CLASS]['fields'][TITLE]['type'], 'EA::Reflection::Int32')
            # one row: an inline Int32 and a Float array of two (header capacity 2, count 2, stride 4) in the .bin
            entries = struct.pack('>QIHBB', TITLE, 7, 0, 0, 0) + struct.pack('>QIHBB', HEATS, 4, 0, 0, 0)
            record = struct.pack('>QQQIIIHHII', hash64('race_a'), GLOBAL_CLASS, hash64('races'), 0, 0, 2, 0, 0, 0, 0)
            _vault(Path(temp) / 'rows', [(ROW_KIND, record + entries)],
                   b'\0' * 4 + struct.pack('>4H', 2, 2, 4, 0) + bytes.fromhex('3F80000040000000'))
            rows, binary = read_rows(Path(temp) / 'rows', classes)
            cls, key, parent, fields, layout = rows[0]
            self.assertEqual((cls, key, parent, layout), (GLOBAL_CLASS, hash64('race_a'), hash64('races'), {}))
            self.assertEqual(fields[TITLE], {'type': 'EA::Reflection::Int32', 'hex': '00000007'})
            self.assertEqual(fields[HEATS]['items'], ['3F800000', '40000000'])

    def test_unnamed_type_fails(self):
        with tempfile.TemporaryDirectory() as temp:
            with self.assertRaisesRegex(TableError, 'has no name'):
                self.schema(temp, 'Sk8::Challenge::tSomethingUnlisted\x01')


@unittest.skipUnless(os.environ.get('SKATE3_DISC'), 'set SKATE3_DISC to an extracted disc to check the real table')
class Disc(unittest.TestCase):
    def test_export(self):
        from tools.asset_pipeline.challenge_table import export
        with tempfile.TemporaryDirectory() as temp:
            doc = export(os.environ['SKATE3_DISC'], (), Path(temp) / 'work', Path(temp) / 'out', report=lambda _: None)
            self.assertEqual(len(doc['challenges']), 493)
            self.assertEqual(len(doc['classes']), 26)
            self.assertEqual(sum(len(r) for r in doc['rows'].values()), 3602)
            self.assertEqual(sum(len(r) for c in doc['challenges'].values() for r in c['rows'].values()), 1123)
            self.assertEqual(len(doc['missing']), 9)
            race = next(c for c in doc['challenges'].values() if c['name'] == 'race_dwtn_01')
            self.assertEqual(race['providers'][1][0], '%016X' % GLOBAL_CLASS)
            self.assertEqual(race['providers'][2][0], '%016X' % LOCAL_CLASS)
            for name in ('ServiceType', 'ServiceDynamicHullUnlockValue', 'kActivityID'):
                self.assertFalse(any('%016X' % hash64(name) in c['fields'] for c in doc['classes'].values()))


if __name__ == '__main__':
    unittest.main()
