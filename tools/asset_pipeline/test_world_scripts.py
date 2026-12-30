import json
import struct
import tempfile
import unittest
from pathlib import Path

from tools.asset_pipeline.challenge_graphs import HANDLER_BLOB, LUA_HEADER, MESSAGE_ID, NAME_HASHED, GraphError
from tools.asset_pipeline.vlt import hash64
from tools.asset_pipeline.world_scripts import CLASSES, DEFINITION, DEFINITION_GRAPHS, places, scripts, write

GRAPH, STATE, HANDLER, HANDLERS = CLASSES
STATES = 'Hash_3CB7BA2AFC9BDE42'


def key(name):
    return 'Hash_%016X' % hash64(name)


def class_refs(cls, *names):
    return {'type': 'Attrib::Gen::ClassRefSpec_' + cls,
            'array': {'items': [struct.pack('>QQ', hash64(n), 0).hex().upper() for n in names]}}


def row(cls, name, fields, parent=''):
    return {'class': cls, 'key': key(name), 'parent': parent, 'fields': fields}


def text(value):
    return {'type': 'EA::Reflection::Text', 'data': value}


class WorldScripts(unittest.TestCase):
    def setUp(self):
        self.binary = bytearray(b'\0' * 16)
        self.rows = [row(GRAPH, 'default', {STATES: class_refs('s', 'default/initial')}),
                     row(STATE, 'default/initial', {NAME_HASHED: text('initial'),
                                                    HANDLERS: class_refs('h', 'default/initial/stateenter')}),
                     self.handler('default/initial/stateenter'),
                     row(GRAPH, 'hom_x/oncommand_start', {NAME_HASHED: text('hom_x/oncommand_start'),
                                                         STATES: class_refs('s', 'hom_x/oncommand_start/execute',
                                                                            'default/initial')}, key('default')),
                     row(STATE, 'hom_x/oncommand_start/execute', {
                         NAME_HASHED: text('execute'),
                         HANDLERS: class_refs('h', 'hom_x/oncommand_start/execute/stateenter')}),
                     self.handler('hom_x/oncommand_start/execute/stateenter'),
                     row(DEFINITION, 'hall_of_meats', {}),
                     row(DEFINITION, 'hom_x', {DEFINITION_GRAPHS: class_refs('g', 'hom_x/oncommand_start')},
                         key('hall_of_meats'))]

    def handler(self, path, tag=None):
        chunk = LUA_HEADER + b'h_%016X' % hash64(tag or path)
        offset = len(self.binary)
        self.binary += chunk
        return row(HANDLER, path, {NAME_HASHED: text('stateenter'),
                                   MESSAGE_ID: {'type': 'EA::Reflection::UInt32', 'data': 'F0D714B1'},
                                   HANDLER_BLOB: {'type': 'Attrib::Blob',
                                                  'data': struct.pack('>II', len(chunk), offset).hex().upper()}})

    def test_graphs_definitions_and_names(self):
        graphs, definitions = scripts(self.rows, bytes(self.binary))
        self.assertEqual(sorted(graphs), ['default', 'hom_x/oncommand_start'])
        data, chunks = graphs['hom_x/oncommand_start']
        self.assertEqual(data['parent'], 'default')
        self.assertEqual([s['name'] for s in data['states']], ['execute', 'initial'])
        first = data['states'][0]['handlers'][0]
        self.assertEqual(first['key'], '%016X' % hash64('hom_x/oncommand_start/execute/stateenter'))
        self.assertTrue(chunks[first['offset']:].startswith(LUA_HEADER))
        self.assertEqual(definitions, {'hall_of_meats': {'parent': None, 'graphs': []},
                                       'hom_x': {'parent': 'hall_of_meats', 'graphs': ['hom_x/oncommand_start']}})
        with tempfile.TemporaryDirectory() as out:
            write(graphs, definitions, out, report=lambda _: None)
            index = json.loads((Path(out) / 'index.json').read_text(encoding='utf-8'))
            self.assertEqual(index['definitions']['hom_x']['graphs'], ['hom_x/oncommand_start'])
            self.assertTrue((Path(out) / 'hom_x' / 'oncommand_start.chunks').is_file())

    def test_chunk_must_define_its_row_global(self):
        self.rows[5] = self.handler('hom_x/oncommand_start/execute/stateenter', tag='other')
        with self.assertRaises(GraphError):
            scripts(self.rows, bytes(self.binary))

    def test_definition_with_unknown_graph_fails(self):
        self.rows[7]['fields'][DEFINITION_GRAPHS] = class_refs('g', 'hom_x/missing')
        with self.assertRaises(GraphError):
            scripts(self.rows, bytes(self.binary))



def arena(start_graph, value_key):
    """An RX2 arena with one 0xEB0004 spline (2 segments) and one 0xEB0029 instance (layouts of research b1193)."""
    raw = bytearray(0x400)
    raw[:7] = b'\x89RW4xb2'
    struct.pack_into('>I', raw, 32, 2)
    struct.pack_into('>I', raw, 48, 64)
    struct.pack_into('>6I', raw, 64, 0x80, 0, 0x150, 0, 0, 0xEB0004)
    struct.pack_into('>6I', raw, 88, 0x200, 0, 0x200, 0, 0, 0xEB0029)
    struct.pack_into('>IIII', raw, 0x80, 0x00010001, 2, 0x10, 0x30)
    struct.pack_into('>QQ', raw, 0x90, 0x0B921A4580006B1E, 0x2C7017070025010C)
    struct.pack_into('>II', raw, 0x90 + 20, 0x30, 0xC0)
    struct.pack_into('>3f', raw, 0x80 + 0x30 + 0x30, -119.5, 0.25, -197.5)
    base = 0x200
    struct.pack_into('>16f', raw, base + 0x40, *[1.0 if i % 5 == 0 else 0.0 for i in range(16)])
    struct.pack_into('>3f', raw, base + 0x80, -1, -2, -3)
    struct.pack_into('>3f', raw, base + 0x90, 1, 2, 3)
    struct.pack_into('>Q', raw, base + 0xA8, 0x2C7017060025041C)
    struct.pack_into('>6I', raw, base + 0xB8, 0x15, 0xD0, 1, 0xF0, 1, 0x180)
    struct.pack_into('>QQ', raw, base + 0xD0, start_graph, 0x04F69D494C66E1F7)
    struct.pack_into('>III', raw, base + 0xF0, 0x160, 0x100, 1)
    struct.pack_into('>QII', raw, base + 0x100, value_key, 0x20001, 0x170)
    raw[base + 0x160:base + 0x166] = b'Model\0'
    raw[base + 0x170:base + 0x177] = b'Spline\0'
    raw[base + 0x180:base + 0x199] = b'hom_x_ws_ped_01_0x1:0x2\0'
    return bytes(raw)


class Places(unittest.TestCase):
    def test_instance_spline_and_graph_names(self):
        found = {'instances': {}, 'locators': {}, 'splines': {}}
        places(arena(hash64('hom_x/oncommand_start'), 0x0B921A4580006B1E), {hash64('hom_x/oncommand_start'): 'hom_x/oncommand_start'}, found)
        instance = found['instances']['2C7017060025041C']
        self.assertEqual(instance['name'], 'hom_x_ws_ped_01')
        self.assertEqual(instance['graphs'], {'hom_x/oncommand_start': '04F69D494C66E1F7'})
        self.assertEqual(instance['parameters'], {'Model': {'Spline': [{'value': '0B921A4580006B1E', 'flags': 0x20001}]}})
        self.assertEqual(instance['box'], [[-1, -2, -3], [1, 2, 3]])
        spline = found['splines']['0B921A4580006B1E']
        self.assertEqual(spline['guid'], '2C7017070025010C')
        self.assertEqual(len(spline['segments']), 2)
        self.assertEqual(spline['segments'][0][12:15], [-119.5, 0.25, -197.5])

    def test_a_spline_container_splits_into_its_entries_and_array_items_keep_their_slots(self):
        raw = bytearray(arena(hash64('hom_x/oncommand_start'), 0x0B921A4580006B1E))
        struct.pack_into('>IIII', raw, 0x80, 0x00010002, 2, 0x10, 0x50)
        struct.pack_into('>I', raw, 64 + 8, 0x170)
        struct.pack_into('>QQ', raw, 0x90, 0xA, 0xB)
        struct.pack_into('>II', raw, 0x90 + 20, 0x50, 0x50)
        struct.pack_into('>QQ', raw, 0xB0, 0xC, 0xD)
        struct.pack_into('>II', raw, 0xB0 + 20, 0xE0, 0xE0)
        base = 0x200
        struct.pack_into('>III', raw, base + 0xF0, 0x160, 0x100, 3)
        struct.pack_into('>QII', raw, base + 0x100, 0xA, 0x20001, 0x170)
        struct.pack_into('>QII', raw, base + 0x110, 0xC, 0x20002, 0x170)
        struct.pack_into('>QII', raw, base + 0x120, 1, 0x0FFFF, 0x1A0)
        raw[base + 0x1A0:base + 0x1A5] = b'Flag\0'
        found = {'instances': {}, 'locators': {}, 'splines': {}}
        places(bytes(raw), {hash64('hom_x/oncommand_start'): 'hom_x/oncommand_start'}, found)
        self.assertEqual(sorted(found['splines']), ['000000000000000A', '000000000000000C'])
        self.assertEqual([len(s['segments']) for s in found['splines'].values()], [1, 1])
        params = found['instances']['2C7017060025041C']['parameters']['Model']
        self.assertEqual(params['Spline'], [{'value': '000000000000000A', 'flags': 0x20001}, {'value': '000000000000000C', 'flags': 0x20002}])
        self.assertEqual(params['Flag'], {'value': '0000000000000001', 'flags': 0xFFFF})
        struct.pack_into('>II', raw, 0xB0 + 20, 0xE0, 0x170)
        with self.assertRaises(GraphError):
            places(bytes(raw), {hash64('hom_x/oncommand_start'): 'hom_x/oncommand_start'}, {'instances': {}, 'locators': {}, 'splines': {}})

    def test_instance_naming_an_unknown_graph_fails(self):
        with self.assertRaises(GraphError):
            places(arena(hash64('hom_x/other'), 1), {}, {'instances': {}, 'locators': {}, 'splines': {}})

if __name__ == '__main__':
    unittest.main()
