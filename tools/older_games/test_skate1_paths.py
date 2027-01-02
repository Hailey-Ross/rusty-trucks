import struct
import unittest

from tools.asset_pipeline import living_world_skaters as shared
from tools.older_games import skate1_paths as s1

KEY, TARGET = bytes(range(16)), bytes(range(16, 32))


def run():
    """Three nodes, a kickflip with a full turn from the second to the third, and one junction."""
    def node(x, offset, frames, kind, flags):
        return struct.pack('>6f8sIBBBB', x, 0, 0, 1, 0, 0, bytes(8), offset, frames, 0, kind, flags)
    nodes = node(0, 0, 0, 0, 1) + node(1, 2 * s1.NODE, 30, s1.START, 0) + node(2, 0, 30, s1.END, 0)
    event = struct.pack('>12fhhhBB', *range(12), -358, 0, 96, 2, 1)
    junction = struct.pack('>III', 12, 1, 2) + TARGET + struct.pack('>If', 5, 1.0)
    body = nodes + event
    header = KEY + struct.pack('>III', s1.HEADER, 3, 0) + bytes(4) + struct.pack('>8f', *range(8))
    header += struct.pack('>III', 0, s1.HEADER + len(body), 1) + bytes(4)
    return struct.pack('>IIII', 1, 16, 0, 0) + header + body + junction


class Paths(unittest.TestCase):
    def test_a_run_reads_the_same_in_skate_3s_layout(self):
        blob = s1.convert(run())
        line, = shared.paths_in(blob)
        self.assertEqual((line['id'], line['nodes'], line['bbox'], line['length']), (KEY.hex(), 3, [[0, 1, 2], [4, 5, 6]], 2.0))
        self.assertEqual(line['branches'], [(2, TARGET.hex(), 5)])

        nodes = 16 + shared.PATH_STRIDE
        tails = [blob[nodes + n * shared.NODE_STRIDE + 0x24:][:5] for n in range(3)]
        self.assertEqual(tails, [bytes((0, 0, 0, 0, 1)), bytes((30, 0, 0, 1, 4)), bytes((30, 0, 0, 2, 4))])
        second = nodes + shared.NODE_STRIDE
        event = second + struct.unpack_from('>I', blob, second + 0x20)[0]
        self.assertEqual(struct.unpack_from('>9fhbB', blob, event), (*range(9), 96, -2, 1))


if __name__ == '__main__':
    unittest.main()
