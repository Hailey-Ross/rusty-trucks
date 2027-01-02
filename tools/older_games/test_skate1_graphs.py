import struct
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

from tools.older_games import skate1_graphs as graphs
from tools.owned_game.binary import FormatError


def strings(element):
    return [element[0], dict(element[1]), [strings(child) for child in element[2]]]


class Archive:
    path = 'made-up.big'

    def __init__(self, files):
        self.files = {f'data/state/{name}': text.encode() for name, text in files.items()}
        self.entries = [SimpleNamespace(path=path) for path in self.files]

    def read(self, entry):
        return self.files[entry.path]


class GraphTests(unittest.TestCase):
    def test_binary_layout(self):
        [root] = graphs.parse('<state name="A" on="true" n="-.5" odd="2x"><hook/></state>')
        self.assertEqual(graphs.encode(root), b''.join((
            b'state\0', struct.pack('>I', 4),
            b'name\0A\0', struct.pack('>fB', 0, 0), b'on\0true\0', struct.pack('>fB', 0, 1),
            b'n\0-.5\0', struct.pack('>fB', -0.5, 0), b'odd\x002x\0', struct.pack('>fB', 0, 0),
            struct.pack('>I', 1), b'hook\0', bytes(8))))

    def test_numbers_in_source_code_style(self):
        for text, number in (('2.0f', 2), ('10.f', 10), ('.5f', 0.5), ('-15.0f', -15), ('7', 7), ('f', 0), ('90Tail', 0)):
            [root] = graphs.parse(f'<hook v="{text}"/>')
            self.assertIn(b'v\0' + text.encode() + b'\0' + struct.pack('>fB', number, 0), graphs.encode(root), text)

    def test_includes_and_parameters(self):
        files = {
            'root.xml': '<state name="R"><!-- <x> $NONE$ --><include filename="sub\\a.xml" OP="less" N="7"/><hook/></state>',
            'sub\\a.xml': '<state name="$N$x"><condition $OP$="$N$"/></state><include filename="b.xml" M="$N$1"/>',
            'b.xml': '<state name="$M$"/>'}
        [root] = graphs.expand(files.__getitem__, 'root.xml')
        self.assertEqual(strings(root), ['state', {'name': 'R'}, [
            ['state', {'name': '7x'}, [['condition', {'less': '7'}, []]]],
            ['state', {'name': '71'}, []], ['hook', {}, []]]])
        with self.assertRaisesRegex(FormatError, r'no value for \$N\$'):
            graphs.expand(files.__getitem__, 'sub\\a.xml')

    def test_authoring_errors(self):
        [state] = graphs.parse('<state><condition mask="a" name="b" mask="a"/><behaviour name="c"></state>')
        self.assertEqual(state[2], [['condition', [('mask', 'a'), ('name', 'b')], []], ['behaviour', [('name', 'c')], []]])
        for text in ('<state><state></state>', '<state></hook></state>', '<state a="1" a="2"/>', '<state/>text',
                     '<state a=1/>', '<state>',
                     '<state><hook><state/></state>'):
            with self.subTest(text), self.assertRaises(FormatError):
                graphs.parse(text)

    def test_convert(self):
        files = {f'{name}.xml': '<state name="Root"/>' for name in graphs.GRAPHS}
        with tempfile.TemporaryDirectory() as folder:
            paths = graphs.convert(Archive(files), Path(folder, 'state'))
            self.assertEqual([path.name for path in paths], [f'{name}.stategraph' for name in graphs.GRAPHS])
            self.assertEqual(paths[0].read_bytes(), graphs.encode(['state', [('name', 'Root')], []]))
        files.popitem()
        with tempfile.TemporaryDirectory() as folder, self.assertRaisesRegex(FormatError, 'is missing'):
            graphs.convert(Archive(files), folder)


if __name__ == '__main__':
    unittest.main()
