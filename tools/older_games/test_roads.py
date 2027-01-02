import json
import struct
import tempfile
import unittest
from pathlib import Path

from tools.older_games import roads


def arena(blob, kind=0x00EB0013):
    head = bytearray(0x40)
    struct.pack_into('>I', head, 0x20, 1)
    struct.pack_into('>I', head, 0x30, 0x40)
    return bytes(head) + struct.pack('>6I', 0x58, 0, len(blob), 0, 0, kind) + blob


def road(segment=7, stale=0xC6E2DD0E):
    """One object with a segment and no lanes; `segment` None: nothing in it, offsets from other memory."""
    head = struct.pack('>8f', 0, 0, 0, 1, 9, 9, 9, 1)
    if segment is None:
        return head + struct.pack('>6I', 0, 0, 0, stale, stale, stale) + bytes(8)
    row = struct.pack('>QQI4xQIffffII4x', segment, 1, 0, 2, 1, 50., 7., 7., 12.5, 2, 2)
    return head + struct.pack('>6I', 0, 0, 1, stale, stale, 0x40) + bytes(8) + row


class Roads(unittest.TestCase):
    def test_empty_tables_lose_their_stale_offsets(self):
        self.assertEqual(struct.unpack_from('>6I', roads.tidy(road()), 0x20), (0, 0, 1, 0, 0, 0x40))
        graph = roads.network([arena(road(None)), arena(road()), arena(b'x' * 64, 5)])
        self.assertEqual([s['speed_limit'] for s in graph['segments'].values()], [12.5])

    def test_the_graph_is_filed_under_the_map(self):
        with tempfile.TemporaryDirectory() as folder:
            said = []
            self.assertIsNotNone(roads.write([arena(road())], folder, 'Town', said.append))
            index = json.loads((Path(folder) / 'living_world/roads.json').read_text())
            self.assertEqual(index['districts']['Town']['segments'], 1)
            self.assertTrue((Path(folder) / 'living_world/roads.bin').read_bytes().startswith(b'LWROADS2'))

    def test_a_disc_without_roads_goes_on(self):
        with tempfile.TemporaryDirectory() as folder:
            said = []
            self.assertIsNone(roads.write([arena(b'x' * 8)], folder, 'Town', said.append))
            self.assertIsNone(roads.write([], folder, 'Town', said.append))
            self.assertEqual(len(said), 2)


if __name__ == '__main__':
    unittest.main()
