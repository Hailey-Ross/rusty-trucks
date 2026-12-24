"""graph_enums.convert through the real setup spawn(), with a stand-in game exe."""
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from . import graph_enums, install

# Mimics `skate3rust --extract-graph-enums <xex> <out>` (made-up names only).
FAKE_GAME = '''
import json, sys
mode, xex, out = sys.argv[1:4]
assert mode == '--extract-graph-enums'
if open(xex, 'rb').read(4) != b'XEX2':
    print('Graph enum extraction failed: Not an XEX2 executable', file=sys.stderr)
    sys.exit(1)
libraries = {} if open(xex, 'rb').read(5)[4:] == b'E' else {'Lib': {'eKind': {'A': 0, 'B': 1}, 'eOther': {'C': 0}}}
open(out, 'w').write(json.dumps({'format': 'skate3rust.challenge-graph-enums', 'version': 1, 'libraries': libraries, 'constants': {}}))
print('GRAPH_ENUMS_READY')
'''


class ConvertTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.root = Path(self.temporary.name)

    def tearDown(self):
        self.temporary.cleanup()

    def run_convert(self, xex_bytes):
        script = self.root / 'fake_game.py'
        script.write_text(FAKE_GAME)
        xex = self.root / 'default.xex'
        xex.write_bytes(xex_bytes)
        real_spawn = install.spawn
        with mock.patch.object(install, 'spawn',
                               lambda args, **kw: real_spawn([sys.executable, script, *args[1:]], **kw)):
            return graph_enums.convert(self.root / 'skate3rust.exe', xex, self.root / 'challenge_graphs')

    def test_writes_enums_into_the_graph_folder(self):
        self.assertEqual(self.run_convert(b'XEX2' + bytes(16)), 2)
        data = json.loads((self.root / 'challenge_graphs' / graph_enums.NAME).read_text())
        self.assertEqual(data['libraries']['Lib']['eKind']['B'], 1)

    def test_failure_leaves_no_file(self):
        with self.assertRaises(RuntimeError) as raised:
            self.run_convert(b'NOPE')
        self.assertIn('Not an XEX2 executable', str(raised.exception))
        self.assertFalse((self.root / 'challenge_graphs' / graph_enums.NAME).exists())

    def test_empty_tables_leave_no_file(self):
        with self.assertRaises(ValueError):
            self.run_convert(b'XEX2E')
        self.assertFalse((self.root / 'challenge_graphs' / graph_enums.NAME).exists())


if __name__ == '__main__':
    unittest.main()
