import hashlib
import json
import os
import struct
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

from . import map_bctex
from . import native_textures as nt
from .test_native_textures import DATA_BASE, INFO, _fetch, _rgba, _template

sys.path.insert(0, str(map_bctex.TOOLS/'vendor/utt'))
sys.path.insert(0, str(map_bctex.TOOLS/'vendor/university/tools/vanilla_map_extraction/tools'))
import rx2_parser
import skate3_streams

FIXTURE = Path(__file__).with_name('testdata')/'map_bctex_v1.bctex'
FIXTURE_TEXTURES = (('0x0000000000000001', 'bc1', 8, 8, 4), ('0xabc', 'bc3', 4, 4, 1), ('tex_wide', 'bc1', 16, 4, 2))


def fixture_textures():
    out = {}
    for n, (name, fmt, width, height, levels) in enumerate(FIXTURE_TEXTURES):
        sizes = map_bctex.level_lengths(map_bctex.FORMATS[fmt], width, height, levels)
        out[name] = (fmt, width, height, [bytes((n * 31 + i * 7 + k) & 0xFF for k in range(s)) for i, s in enumerate(sizes)])
    return out


def fixture_bytes(folder):
    path = Path(folder)/'fixture.bctex'
    map_bctex.write_store(path, fixture_textures(), 1234, hashlib.sha256(b'fixture').digest())
    return path.read_bytes()


def dxt5_rx2(width=512, levels=3):
    rx2 = bytearray(rx2_parser.encode_rx2_texture(_template(), width, width, _rgba(width, width, 1), min_mip=width >> (levels - 1)))
    rx2[INFO + 28:INFO + 52] = _fetch(20, width, width, levels, (width // 4) ** 2 * 16, 0)
    return bytes(rx2)


class StoreFormat(unittest.TestCase):
    def test_round_trip_header_index_alignment(self):
        textures = fixture_textures()
        with tempfile.TemporaryDirectory() as work:
            path = Path(work)/'m.bctex'
            size = map_bctex.write_store(path, textures, 99, b'\x11' * 32)
            self.assertEqual(size, path.stat().st_size)
            header, entries = map_bctex.read(path, skate_length=99)
            self.assertEqual(header, {'version': 1, 'count': 3, 'flags': 1, 'skate_length': 99, 'skate_sha256': '11' * 32})
            self.assertEqual([e['hash'] for e in entries], sorted(map_bctex.name_hash(n) for n in textures))
            by_hash = {e['hash']: e for e in entries}
            for name, (fmt, width, height, levels) in textures.items():
                e = by_hash[map_bctex.name_hash(name)]
                self.assertEqual((e['format'], e['width'], e['height'], e['levels']),
                                 (map_bctex.FORMATS[fmt], width, height, len(levels)))
                self.assertEqual(e['offset'] % 16, 0)
                self.assertEqual(map_bctex.split_levels(e), levels)
            order = sorted(entries, key=lambda e: e['offset'])
            self.assertEqual([(e['format'], e['width'], e['height']) for e in order], [(1, 8, 8), (1, 16, 4), (3, 4, 4)])
            self.assertEqual(order[0]['offset'], 192)
            with self.assertRaises(ValueError):
                map_bctex.read(path, skate_length=100)

    def test_fnv1a64_reference_values(self):
        self.assertEqual(map_bctex.name_hash(''), 0xcbf29ce484222325)
        self.assertEqual(map_bctex.name_hash('a'), 0xaf63dc4c8601ec8c)

    def test_rejects_bad_levels_and_collisions(self):
        with tempfile.TemporaryDirectory() as work:
            with self.assertRaises(ValueError):
                map_bctex.write_store(Path(work)/'a.bctex', {'x': ('bc1', 8, 8, [b'\0' * 24])}, 1, b'\0' * 32)
            levels = [b'\0' * 8]
            with mock.patch.object(map_bctex, 'name_hash', lambda name: 7):
                with self.assertRaises(ValueError):
                    map_bctex.write_store(Path(work)/'b.bctex', {'x': ('bc1', 4, 4, levels), 'y': ('bc1', 4, 4, levels)}, 1, b'\0' * 32)
            self.assertFalse(any(Path(work).iterdir()))

    def test_reader_rejects_damage(self):
        with tempfile.TemporaryDirectory() as work:
            good = fixture_bytes(work)
            path = Path(work)/'bad.bctex'
            for damaged in (b'XKBC' + good[4:], good[:100], good[:64 + 40 + 24] + struct.pack('<Q', 999) + good[64 + 40 + 32:]):
                path.write_bytes(damaged)
                with self.assertRaises(ValueError):
                    map_bctex.read(path)

    def test_checked_in_fixture_is_current(self):
        with tempfile.TemporaryDirectory() as work:
            data = fixture_bytes(work)
        if os.environ.get('SKATE_WRITE_BCTEX_FIXTURE') == '1':
            FIXTURE.parent.mkdir(exist_ok=True)
            FIXTURE.write_bytes(data)
        self.assertEqual(FIXTURE.read_bytes(), data)


class FromStreams(unittest.TestCase):
    def test_collect_keeps_dxt_and_skips_the_rest(self):
        rx2 = dxt5_rx2()
        asset = SimpleNamespace(source_path=Path('cPres_000.xsf'), record=SimpleNamespace(asset_id=0x10), data=rx2)
        base = {'stream_file': 'cPres_000.xsf', 'texture_index': 0, 'width': 512, 'height': 512, 'cube_faces': 1, 'warnings': []}
        manifest = {'district_name': 'DIST_Test', 'textures': {
            '0xkept': dict(base, stream_asset_id='0x0000000000000010', format='DXT5'),
            '0xcube': dict(base, stream_asset_id='0x0000000000000010', format='DXT1', cube_faces=6),
            '0xrgba': dict(base, stream_asset_id='0x0000000000000010', format='A8R8G8B8'),
            '0xgone': dict(base, stream_asset_id='0x0000000000000099', format='DXT1'),
            '0xshape': dict(base, stream_asset_id='0x0000000000000010', format='DXT5', width=256)}}
        with tempfile.TemporaryDirectory() as work:
            work = Path(work)
            (work/'manifest.json').write_text(json.dumps(manifest))
            (work/'map.skate').write_bytes(b'skate bytes')
            with mock.patch.object(skate3_streams, 'load_district_stream', lambda _s, name, _d: [asset] if name == 'Pres' else []):
                summary = map_bctex.write(work, work/'manifest.json', work/'map.bctex', work/'map.skate')
            self.assertEqual(summary['entries'], 1)
            self.assertEqual(summary['skipped'], {'cube': 1, 'format A8R8G8B8': 1, 'not in stream': 1,
                                                  'NativeTextureError: shape differs from the manifest': 1})
            header, entries = map_bctex.read(work/'map.bctex', skate_length=11)
            self.assertEqual(header['skate_sha256'], hashlib.sha256(b'skate bytes').hexdigest())
            (entry,) = entries
            self.assertEqual(entry['hash'], map_bctex.name_hash('0xkept'))
            fmt, w, h, levels = nt.extract_native_dxt(rx2)
            self.assertEqual(map_bctex.split_levels(entry), nt.flip_levels(fmt, w, h, levels))


if __name__ == '__main__':
    unittest.main()
