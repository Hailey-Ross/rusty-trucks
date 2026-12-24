import hashlib
import json
import os
import struct
import tempfile
import unittest
from pathlib import Path

from tools.asset_pipeline.challenge_graphs import (GRAPH_CLASS, GRAPH_STATES, HANDLER_BLOB, HANDLER_CLASS, LUA_HEADER,
                                                   MESSAGE_ID, NAME_HASHED, STATE_CLASS, STATE_HANDLERS, GraphError,
                                                   graph, write)
from tools.asset_pipeline.challenges import CHALLENGES_CLASS, STATE_GRAPH, STATE_GRAPH_CLASS, state_graph
from tools.asset_pipeline.vlt import hash64


def row(cls, key, fields, parent=''):
    return {'class': cls, 'key': key, 'parent': parent, 'fields': fields}


def refs(cls, *keys):
    return {'type': 'Attrib::RefSpec',
            'array': {'items': [struct.pack('>QQQ', int(cls[5:], 16), hash64(k), 0).hex().upper() for k in keys]}}


def handler(key, name, message_id, offset, size, hashed_name=False):
    return row(HANDLER_CLASS, key, {
        NAME_HASHED if hashed_name else 'Name': {'type': 'EA::Reflection::Text', 'data': name},
        MESSAGE_ID: {'type': 'EA::Reflection::UInt32', 'data': '%08X' % message_id},
        HANDLER_BLOB: {'type': 'Attrib::Blob', 'data': struct.pack('>II', size, offset).hex().upper()}})


def chunk(tag):
    return LUA_HEADER + tag


class Graph(unittest.TestCase):
    def setUp(self):
        self.a, self.b, self.c = chunk(b'first'), chunk(b'second!'), chunk(b'x')
        self.binary = b'\0' * 8 + self.c + self.a + b'\0' * 3 + self.b
        at_c, at_a = 8, 8 + len(self.c)
        at_b = at_a + len(self.a) + 3
        self.rows = [
            row(GRAPH_CLASS, 'default', {}),
            row(GRAPH_CLASS, 'leaf', {GRAPH_STATES: refs(STATE_CLASS, 'leaf_global', 'leaf_initial')}, parent='default'),
            row(STATE_CLASS, 'leaf_initial', {'Name': {'type': 'EA::Reflection::Text', 'data': 'initial'},
                                              STATE_HANDLERS: refs(HANDLER_CLASS, 'h_enter', 'h_timer')}),
            row(STATE_CLASS, 'leaf_global', {NAME_HASHED: {'type': 'EA::Reflection::Text', 'data': 'global'},
                                             STATE_HANDLERS: refs(HANDLER_CLASS, 'h_odd')}),
            handler('h_enter', 'stateenter', 0xF0D714B1, at_a, len(self.a)),
            handler('h_timer', 'timerexpired', 0x69572ED6, at_b, len(self.b), hashed_name=True),
            handler('h_odd', 'somethingnew', 0x12345678, at_c, len(self.c)),
        ]

    def test_layout_order_and_offsets(self):
        data, chunks = graph('leaf', self.rows, self.binary)
        self.assertEqual(data['parent'], 'default')
        self.assertEqual([s['name'] for s in data['states']], ['global', 'initial'])
        handlers = [h for s in data['states'] for h in s['handlers']]
        self.assertEqual([(h['name'], h['message'], h['message_id']) for h in handlers],
                         [('somethingnew', None, 0x12345678), ('stateenter', 'stateenter', 0xF0D714B1),
                          ('timerexpired', 'timerexpired', 0x69572ED6)])
        self.assertEqual(chunks, self.c + self.a + self.b)
        for h, original in zip(handlers, (self.c, self.a, self.b)):
            self.assertEqual(chunks[h['offset']:h['offset'] + h['size']], original)

    def test_empty_parent(self):
        data, chunks = graph('default', self.rows, self.binary)
        self.assertEqual(data, {'name': 'default', 'parent': None, 'states': []})
        self.assertEqual(chunks, b'')

    def test_header_mismatch_fails(self):
        bad = bytearray(self.binary)
        bad[8 + len(self.c) + 9] ^= 1  # the instruction size byte of the stateenter chunk
        with self.assertRaisesRegex(GraphError, 'initial.stateenter: chunk header'):
            graph('leaf', self.rows, bytes(bad))

    def test_chunk_outside_bin_fails(self):
        with self.assertRaisesRegex(GraphError, 'outside'):
            graph('leaf', self.rows, self.binary[:-1])

    def test_known_id_with_other_name_fails(self):
        self.rows[-1] = handler('h_odd', 'stateexit', 0xF0D714B1, 8, len(self.c))
        with self.assertRaisesRegex(GraphError, 'message id F0D714B1'):
            graph('leaf', self.rows, self.binary)

    def test_write_index_and_parent_check(self):
        graphs = {n: graph(n, self.rows, self.binary) for n in ('default', 'leaf')}
        with tempfile.TemporaryDirectory() as temp:
            out = Path(temp) / 'challenge_graphs'
            write(graphs, out, report=lambda _: None)
            index = json.loads((out / 'index.json').read_text(encoding='utf-8'))
            self.assertEqual(index['format'], 'skate3rust.challenge-graphs')
            self.assertEqual(index['graphs']['leaf']['parent'], 'default')
            self.assertEqual(index['graphs']['leaf']['sha256'],
                             hashlib.sha256((out / 'leaf.chunks').read_bytes()).hexdigest())
            self.assertEqual(json.loads((out / 'leaf.json').read_text(encoding='utf-8')), graphs['leaf'][0])
            with self.assertRaisesRegex(GraphError, 'parent default is not a graph'):
                write({'leaf': graphs['leaf']}, Path(temp) / 'other', report=lambda _: None)


class StateGraphField(unittest.TestCase):
    def test_inherited_through_parents(self):
        value = {'type': 'AttribSysUtils::tVaultedRefSpec',
                 'data': struct.pack('>QQQQ', STATE_GRAPH_CLASS, hash64('race_shared'), 0, 0).hex().upper()}
        rows = {(CHALLENGES_CLASS, 'races'): ('main', {STATE_GRAPH: value}),
                (CHALLENGES_CLASS, 'race_a'): ('races', {}),
                (CHALLENGES_CLASS, 'main'): ('', {})}
        names = {hash64('race_shared'): 'race_shared'}
        self.assertEqual(state_graph(rows, 'race_a', names), 'race_shared')
        self.assertIsNone(state_graph(rows, 'main', names))
        bad = []
        self.assertIsNone(state_graph(rows, 'race_a', {}, bad), 'an unknown graph is listed, not fatal')
        self.assertEqual(len(bad), 1)
        self.assertTrue(bad[0].startswith('race_a ('))


@unittest.skipUnless(os.environ.get('SKATE3_DISC'), 'set SKATE3_DISC to an extracted disc to check the real graphs')
class Disc(unittest.TestCase):
    def test_export(self):
        from tools.asset_pipeline.challenge_graphs import export
        with tempfile.TemporaryDirectory() as temp:
            index = export(os.environ['SKATE3_DISC'], (), Path(temp) / 'work', Path(temp) / 'out',
                           report=lambda _: None)
            self.assertEqual(len(index), 41)
            graphs = [json.loads((Path(temp) / 'out' / e['json']).read_text(encoding='utf-8')) for e in index.values()]
            handlers = [h for g in graphs for s in g['states'] for h in s['handlers']]
            self.assertEqual(len(handlers), 955)
            self.assertEqual(sum(1 for g in graphs if any(s['handlers'] for s in g['states'])), 31)
            self.assertTrue(all(h['message'] for h in handlers))


if __name__ == '__main__':
    unittest.main()
