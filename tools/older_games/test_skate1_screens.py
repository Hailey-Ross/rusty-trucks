"""py -3.13 -m unittest tools.older_games.test_skate1_screens"""
import json
import struct
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

from tools.older_games import skate1_screens as screens
from tools.older_games.test_skate2_screens import big, language_table

ROW = {'file_name': 'body', 'edge': 0.5,
       'native_layout': {'ScaleX': 0.1, 'ScaleY': 0.2, 'OffsetX': 1.0, 'OffsetY': -2.0, 'LineSpacing': 1.0}}


def gfn(glyphs, kind, width, height, pixels):
    """`glyphs`: (code, width, height, x, y, advance, left, top)."""
    records = b''.join(struct.pack('>HBBHHbbbx', *glyph) for glyph in glyphs)
    picture = 0x80 + len(records)
    head = bytearray(0x80)
    head[:4] = b'FntG'
    struct.pack_into('>H', head, 10, len(glyphs))
    struct.pack_into('>I', head, 0x1C, picture)
    return bytes(head) + records + struct.pack('>B3xHH8x', kind, width, height) + pixels


def font_program(rows, base):
    """A program image with the font table. `rows`: (file, name, values)."""
    table, strings = b'', b''
    start = 64 + 32 * len(rows)
    for file, name, values in rows:
        offsets = []
        for text in (file, name):
            offsets.append(base + start + len(strings))
            strings += text.encode() + b'\0'
        table += struct.pack('>II6f', *offsets, *values)
    return bytes(64) + table + strings + bytes(64)


class ScreensTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)

    def test_aes_matches_the_published_example(self):
        key = bytes(range(16))
        data = bytes.fromhex('69c4e0d86a7b0430d8cdb78070b4c55a')
        self.assertEqual(screens.aes_decrypt(key, data).hex(), '00112233445566778899aabbccddeeff')
        self.assertEqual(screens.aes_decrypt(key, data * 2)[16:],
                         bytes(a ^ b for a, b in zip(bytes.fromhex('00112233445566778899aabbccddeeff'), data)))

    def test_lzx_reads_uncompressed_blocks(self):
        # No call translation, block type 3, size 5, padding to a word, three repeat offsets, the bytes.
        bits = f'{0:01b}{3:03b}{5:024b}'.ljust(32, '0')
        words = b''.join(struct.pack('<H', int(bits[i:i + 16], 2)) for i in (0, 16))
        data = words + struct.pack('<3I', 1, 1, 1) + b'skate' + b'\0'
        self.assertEqual(bytes(screens.lzx(data, 1 << 15, 5)), b'skate')

    def test_the_font_table_is_found_by_its_file_names(self):
        base = 0x82000000
        image = font_program([('body', 'Body', (.1, .2, 1, -2, 1, .5)), ('thin', 'Thin One', (.3, .4, 0, 0, 1, .5))],
                             base)
        rows = screens.font_rows(image, base, {'body': b'', 'thin': b''})
        self.assertEqual(list(rows), ['Body', 'Thin One'])
        self.assertEqual(rows['Thin One']['file_name'], 'thin')
        self.assertAlmostEqual(rows['Body']['native_layout']['ScaleY'], .2, 5)
        self.assertAlmostEqual(rows['Body']['native_layout']['OffsetY'], -2)

    def test_font_pictures(self):
        alpha = bytes(range(32)) + bytes(32)
        rgba, width, height = screens.font_atlas(gfn([], 0x19, 16, 4, alpha))
        self.assertEqual((width, height), (16, 4))
        self.assertEqual([rgba[i * 4 + 3] for i in (0, 7, 8, 16)], [0, 14, 0, 16])
        self.assertEqual(rgba[4:8], b'\xff\xff\xff\x02')
        color = struct.pack('>16H', 0x8000 | 31 << 10, 0x7F00, 0x00F0, *[0] * 13)
        rgba, _, _ = screens.font_atlas(gfn([], 0x15, 4, 4, color))
        self.assertEqual([tuple(rgba[i:i + 4]) for i in (0, 4, 8)],
                         [(248, 0, 0, 255), (240, 0, 0, 112), (0, 240, 0, 0)])
        with self.assertRaises(ValueError):
            screens.font_atlas(gfn([], 0x33, 4, 4, color))

    def test_text_stands_on_the_programs_base_line(self):
        data = gfn([(65, 4, 6, 2, 1, 5, 1, -6)], 0x19, 16, 4, bytes(64))
        definition, _ = screens.font(data, ROW)
        self.assertEqual(definition['glyphs'][0]['atlas_bounds'], [1.5, .5, 6.5, 7.5])
        item = {'font_asset': {'definition': definition}, 'font_height': 10, 'bounds': [3, 4, 99, 99],
                'matrix': [1, 0, 0, 1, 100, 0]}
        vertices = screens.text_vertices(item, 'AA', ROW['native_layout'])
        self.assertEqual(len(vertices), 12)
        # x: field + offset + bearing; y: field + height + offset - bearing, both by their own scale.
        self.assertEqual(vertices[0]['position'], [100 + 3 + 1 + 1, 4 + 10 - 2 - 12])
        self.assertEqual(vertices[6]['position'][0] - vertices[0]['position'][0], 5)
        self.assertEqual(vertices[0]['uv'], [1.5 / 16, .5 / 4])
        with self.assertRaises(ValueError):
            screens.text_vertices(item, 'B', ROW['native_layout'])

    def test_labels_are_found_by_their_hash(self):
        wanted = {screens.label_hash(name) for name in ('ID_ONE', 'ID_ROW_07', 'ID_NOWHERE')}
        found = screens.labels([b'\0id_one\0\x01ID_ROW_%02d\0ID_OTHER\0'], wanted)
        self.assertEqual({name.upper() for name in found.values()}, {'ID_ONE', 'ID_ROW_07'})

    def test_the_settings_switches_are_on_their_two_pages(self):
        tables = screens.skate2.settings_tables(screens.SETTING_PAGES)
        rows = [[tables['settings_rows'][i]['id'] for i in page] for page in tables['settings_screens']]
        self.assertEqual(rows[0], ['ID_GAMESETTINGS_VIBRATION_TOGGLE'])
        self.assertEqual(rows[1][1], 'ID_GAMESETTINGS_HUD_TOGGLE')
        self.assertEqual(len(tables['settings_titles']), 2)

    def test_text_is_written_for_every_language_on_the_disc(self):
        screens.skate2.exporters()
        key = screens.label_hash('ID_ONE')
        for name, text in (('english', b'one'), ('german', b'eins')):
            path = self.root / f'data/big/{name}.big'
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(big({f'LANGUAGE_{name}_Global.BIN': language_table([(key, text), (screens.NUMBERED_TEXTS[0], b'row'), (7, b'unnamed')])}))
        texts = screens.Texts(self.root, [b'\0ID_ONE\0'])
        texts.write(self.root)
        folder = self.root / 'metadata/languages'
        english = json.loads((folder / 'english_global.json').read_text(encoding='utf-8'))
        self.assertEqual([(e['label'], e['value']) for e in english['entries']], [('ID_ONE', 'one'), (f'HASH_{screens.NUMBERED_TEXTS[0]:08X}', 'row')])
        german = json.loads((folder / 'german_global.json').read_text(encoding='utf-8'))
        self.assertEqual(german['strings'], {'ID_ONE': 'eins', f'HASH_{screens.NUMBERED_TEXTS[0]:08X}': 'row'})

    def test_a_disc_without_text_is_refused(self):
        screens.skate2.exporters()
        with self.assertRaises(FileNotFoundError):
            screens.Texts(self.root, [])

    def test_a_font_name_without_a_row_gets_the_first_one(self):
        rows = {'Body': dict(ROW), 'Thin': dict(ROW, file_name='thin')}
        fonts = screens.Fonts.__new__(screens.Fonts)
        fonts.rows = rows
        fonts.data = {name: gfn([(65, 1, 1, 0, 0, 1, 0, 0)], 0x19, 8, 4, bytes(32)) for name in ('body', 'thin')}
        cache = SimpleNamespace(root=self.root)
        mapped = fonts.mapping(None, cache)
        self.assertEqual(cache.font_asset('THIN')['definition']['family'], 'thin')
        self.assertEqual(cache.font_asset('Unknown')['definition']['family'], 'body')
        self.assertEqual(mapped['Unknown']['fallback_of'], 'Body')
        self.assertNotIn('edge', mapped['Body'])
        self.assertEqual((self.root / cache.font_asset('Body')['texture']).stat().st_size, 8 * 4 * 4)

    def test_nameless_textures_take_their_bitmaps_numbers_in_text_order(self):
        characters = [{'type_name': 'bitmap', 'bitmap': {'texture_id': n}} for n in (2, 10)] + [{'type_name': 'shape'}]
        for name, data in (('manifest.json', {'bundles': [{'textures': {'manifest': 't.json'},
                                                           'timeline': {'metadata': 'm.json'}}]}),
                           ('t.json', {'textures': [{'name': ''}, {'name': ''}]}),
                           ('m.json', {'characters': characters})):
            (self.root / name).write_text(json.dumps(data), encoding='utf-8')
        screens.name_textures(self.root)
        textures = json.loads((self.root / 't.json').read_text(encoding='utf-8'))['textures']
        self.assertEqual([t['name'] for t in textures], ['10.Texture', '2.Texture'])

    def test_picture_movies_and_another_consoles_are_left_out(self):
        source = 'data/fe/source/'
        kept = [f'{source}screens/a.apt', f'{source}images/trick_gestures/b.apt', 'data/fonts/c.gfn']
        left = [f'{source}images/loading/d.apt', f'{source}screens/magazines/e.apt', f'{source}screens/a_ps3.apt']
        (self.root / 'a.big').write_bytes(big({name: b'x' for name in kept + left}))
        self.assertEqual([e.path for e in screens.ScreensArchive(self.root / 'a.big').entries], kept)

    def test_a_disc_that_cannot_be_read_leaves_a_note_for_each_part(self):
        (self.root / 'private').mkdir()
        files = screens.convert(self.root, self.root, lambda *_: None)
        self.assertEqual(files, {})
        self.assertEqual(sorted(p.name for p in (self.root / 'private').iterdir()),
                         ['hud-availability.json', 'menu-movies-availability.json', 'menu-tables.json', 'session-marker-availability.json'])


if __name__ == '__main__':
    unittest.main()
