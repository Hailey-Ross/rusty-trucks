"""py -3.13 -m unittest tools.older_games.test_skate2_screens"""
import struct
import tempfile
import unittest
from pathlib import Path

from tools.older_games import skate2_screens as screens


def big(files):
    names = [(name.encode() + b'\0', data) for name, data in files.items()]
    size = 16 + sum(8 + len(name) for name, _ in names)
    head, body = struct.pack('>4sIII', b'BIG4', 0, len(names), size), b''
    for name, data in names:
        head += struct.pack('>II', size + len(body), len(data)) + name
        body += data
    return head + body


def language_table(rows, tail=b''):
    """`rows`: (hash, bytes)."""
    records, pool = b'', b''
    for key, text in rows:
        records += struct.pack('<II', key, len(pool))
        pool += text + b'\0'
    start = 28 + len(records)
    return struct.pack('<7I', 0x39000, 0, len(rows), 28, start, 0, 0) + records + bytes(8) + pool + tail


def geo(*units):
    """One shape with `units` of (render type, points per primitive)."""
    head = struct.pack('>III', 0, 1, 12) + struct.pack('>II', 5, len(units))
    offset, offsets, body = len(head) + 4 * len(units), b'', b''
    for kind, points in units:
        offsets += struct.pack('>I', offset + len(body))
        body += struct.pack('>I4fI6fI', kind, 1, 1, 1, 1, 0, 1, 0, 0, 1, 0, 0, 1) + struct.pack(f'>{points * 2}f',
                                                                                            *range(points * 2))
    return head + offsets + body


class ScreensTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)

    def test_language_tables_get_skate_3s_file_names(self):
        path = 'data/fe/languages/english/LANGUAGE_English_Global_skate2ng.BIN'
        (self.root / 'a.big').write_bytes(big({path: b'text', 'data/fe/source/a_skate2ng.apt': b'movie'}))
        archive = screens.ScreensArchive(self.root / 'a.big')
        self.assertEqual([e.path for e in archive.entries],
                         [path.replace('skate2ng', 'skate3ng'), 'data/fe/source/a_skate2ng.apt'])
        self.assertEqual(archive.read(archive.entries[0]), b'text')

    def test_archives_kept_in_another_folder_are_found(self):
        (self.root / 'big').mkdir()
        (self.root / 'big/miscload.big').write_bytes(big({'a.txt': b'a'}))
        self.assertEqual(len(screens.ScreensArchive(self.root / 'miscload.big').entries), 1)

    def test_text_is_paired_by_hash_not_by_position(self):
        screens.exporters()
        labels, values = self.root / 'labels.bin', self.root / 'values.bin'
        labels.write_bytes(language_table([(1, b'ID_A'), (2, b'ID_B')]))
        values.write_bytes(language_table([(2, b'second'), (1, b'first')], b'\0\0'))
        pair = screens.language_pair(labels, values)
        self.assertEqual({e['label']: e['value'] for e in pair['entries']}, {'ID_A': 'first', 'ID_B': 'second'})

    def test_line_units_are_emptied_and_the_rest_is_kept(self):
        _, _, _, project = screens.exporters()
        path = self.root / 'a.geo'
        path.write_bytes(geo((1, 3), (0, 2)))
        with self.assertRaises(ValueError):
            project.parse_geo(path)
        units = screens.geometry(project.parse_geo)(path)['shapes'][0]['units']
        self.assertEqual([len(u['triangles']) for u in units], [1, 0])
        self.assertEqual(units[0]['triangles'][0], [[0, 1], [2, 3], [4, 5]])

    def test_an_empty_geo_passes(self):
        self.assertEqual(screens.without_lines(bytes(8)), bytes(8))

    def test_a_font_without_a_row_gets_the_first_real_one(self):
        class Cache:
            def font_asset(self, family):
                return {'family': family} if family in ('Debug', 'Body') else None
        rows = {'Debug': {'file_name': 'debug'}, 'Body': {'file_name': 'body'}}
        cache = Cache()
        mapped = screens.font_fallback(lambda *_: rows)(None, cache)
        self.assertEqual(cache.font_asset('Stroke'), {'family': 'Body'})
        self.assertEqual(mapped['Stroke'], {'file_name': 'body', 'fallback_of': 'Body'})

    def test_buttons_are_centered_on_their_placeholder(self):
        placeholder = [{'position': p} for p in ([10, 10], [30, 10], [30, 30])]
        quad = screens.button_quad(placeholder, 8, 4)
        self.assertEqual(quad[0], {'position': [16, 18], 'uv': [0, 0]})
        self.assertEqual(quad[2], {'position': [24, 22], 'uv': [1, 1]})
        self.assertEqual(len(quad), 6)

    def test_the_exporters_are_restored(self):
        _, menus, _, project = screens.exporters()
        before = project.CORE_ARCHIVES, project.BigArchive, menus.DYNAMIC_ROOTS, project.parse_geo
        with self.assertRaises(KeyError), screens.skate2_sources():
            self.assertEqual(project.CORE_ARCHIVES, screens.ARCHIVES)
            raise KeyError
        self.assertEqual((project.CORE_ARCHIVES, project.BigArchive, menus.DYNAMIC_ROOTS, project.parse_geo), before)


if __name__ == '__main__':
    unittest.main()
