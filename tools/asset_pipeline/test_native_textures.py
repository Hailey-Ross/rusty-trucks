import random
import struct
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'vendor' / 'utt'))
sys.path.insert(0, str(Path(__file__).resolve().parent))
import rx2_parser
import native_textures as nt

INFO = 0x90
DATA_BASE = 0x100


def _template():
    data = bytearray(DATA_BASE)
    data[0:7] = rx2_parser.MAGIC_X360
    struct.pack_into('>I', data, 0x20, 2)
    struct.pack_into('>I', data, 0x30, 0x60)
    struct.pack_into('>I', data, 0x44, DATA_BASE)
    struct.pack_into('>5iI', data, 0x60, 0, 0, 0, 0, 0, 0)
    struct.pack_into('>5iI', data, 0x78, INFO, 0, 0, 0, 0, rx2_parser.TOC_TEXTURE_SKATE)
    return bytes(data)


def _fetch(fmt, width, height, mip_count, mip_address, packed):
    d0 = (1 << 31) | ((_pow2_pitch(width) >> 5) << 22)
    d1 = fmt | (1 << 6)
    d2 = (width - 1) | ((height - 1) << 13)
    d4 = (mip_count - 1) << 6
    d5 = (mip_address >> 12 << 12) | (packed << 11) | (1 << 9)
    return struct.pack('>6I', d0, d1, d2, 0, d4, d5)


def _pow2_pitch(width):
    return max(32, (width + 31) // 32 * 32)


def _rgba(width, height, seed):
    rng = random.Random(seed)
    return bytes(rng.randrange(256) for _ in range(width * height * 4))


class TiledChainRoundTrip(unittest.TestCase):
    def test_encoded_dxt5_chain(self):
        width = 512
        rgba = _rgba(width, width, 1)
        rx2 = bytearray(rx2_parser.encode_rx2_texture(_template(), width, width, rgba, min_mip=128))
        levels = 3
        base_bytes = (width // 4) ** 2 * 16
        rx2[INFO + 28:INFO + 52] = _fetch(20, width, width, levels, base_bytes, 0)
        fmt, w, h, native = nt.extract_native_dxt(bytes(rx2))
        self.assertEqual((fmt, w, h, len(native)), ('bc3', width, width, levels))
        chain = bytes(rx2[DATA_BASE:])
        offset = 0
        for level, blocks in enumerate(native):
            lw = width >> level
            size = (lw // 4) ** 2 * 16
            self.assertEqual(len(blocks), size)
            expected = rx2_parser.decode_dxt5(chain[offset:offset + size], lw, lw, tiled=True)
            got = rx2_parser.decode_dxt5(nt._swap16(blocks), lw, lw, tiled=False)
            self.assertEqual(got, expected, 'level %d' % level)
            offset += size

    def test_base_matches_vendored_untile_small_and_wide(self):
        for width, height in ((64, 64), (128, 32), (32, 128), (256, 64)):
            bw, bh = width // 4, height // 4
            pitch = max(32, bw)
            rows = max(32, bh)
            linear = bytearray(pitch * rows * 8)
            rng = random.Random(width * 7 + height)
            for by in range(bh):
                for bx in range(bw):
                    o = (by * pitch + bx) * 8
                    linear[o:o + 8] = bytes(rng.randrange(256) for _ in range(8))
            tiled = rx2_parser._tile360(bytes(linear), pitch, 8)
            fetch = _fetch(18, width, height, 1, 0, 0)
            _, _, _, native = nt.extract_from_fetch(fetch, tiled)
            want = b''.join(bytes(linear[(by * pitch) * 8:(by * pitch + bw) * 8]) for by in range(bh))
            self.assertEqual(native[0], nt._swap16(want), '%dx%d' % (width, height))


class PackedTail(unittest.TestCase):
    def test_square_64_dxt1_tail_from_documented_positions(self):
        # 64x64 DXT1, packed tail at level 2. Positions in texels from the Xenia GetPackedMipOffset diagram
        # (square: 16x16 at x 16, 8x8 at x 8, 4x4 at x 4, 2x2 at y 8, 1x1 at y 4), tiled with the vendored tiler.
        width = 64
        base = bytearray(32 * 32 * 8)
        rng = random.Random(5)
        expected = []
        for by in range(16):
            for bx in range(16):
                o = (by * 32 + bx) * 8
                base[o:o + 8] = bytes(rng.randrange(256) for _ in range(8))
        expected.append(b''.join(bytes(base[by * 256:by * 256 + 128]) for by in range(16)))
        level1 = bytearray(32 * 32 * 8)
        for by in range(8):
            for bx in range(8):
                o = (by * 32 + bx) * 8
                level1[o:o + 8] = bytes(rng.randrange(256) for _ in range(8))
        expected.append(b''.join(bytes(level1[by * 256:by * 256 + 64]) for by in range(8)))
        tail = bytearray(32 * 32 * 8)
        positions = {2: (16, 0, 16), 3: (8, 0, 8), 4: (4, 0, 4), 5: (0, 8, 2), 6: (0, 4, 1)}
        for level in range(2, 7):
            x, y, size = positions[level]
            n = max(size // 4, 1)
            rows = []
            for by in range(n):
                row = b''
                for bx in range(n):
                    blk = bytes(rng.randrange(256) for _ in range(8))
                    o = ((y // 4 + by) * 32 + x // 4 + bx) * 8
                    tail[o:o + 8] = blk
                    row += blk
                rows.append(row)
            expected.append(b''.join(rows))
        payload = (rx2_parser._tile360(bytes(base), 32, 8) + rx2_parser._tile360(bytes(level1), 32, 8)
                   + rx2_parser._tile360(bytes(tail), 32, 8))
        fetch = _fetch(18, width, width, 7, len(base), 1)
        fmt, w, h, native = nt.extract_from_fetch(fetch, payload)
        self.assertEqual((fmt, w, h, len(native)), ('bc1', 64, 64, 7))
        for level, (got, want) in enumerate(zip(native, expected)):
            self.assertEqual(got, nt._swap16(want), 'level %d' % level)

    def test_packed_offsets_match_reference_table(self):
        self.assertEqual(nt.packed_mip_offset(64, 64, 1), None)
        self.assertEqual([nt.packed_mip_offset(64, 64, l) for l in range(2, 7)],
                         [(4, 0), (2, 0), (1, 0), (0, 2), (0, 1)])
        self.assertEqual(nt.packed_mip_level(128, 256), 3)
        self.assertEqual(nt.packed_mip_level(16, 16), 0)


def _read_level_scalar(payload, address, pitch, ox, oy, bw, bh, bpb_log2):
    size = 1 << bpb_log2
    out = bytearray(bw * bh * size)
    for by in range(bh):
        for bx in range(bw):
            src = address + nt.tiled_offset_2d(ox + bx, oy + by, pitch, bpb_log2)
            dst = (by * bw + bx) * size
            out[dst:dst + size] = payload[src:src + size]
    return nt._swap16(bytes(out))


def _decode(fmt, width, height, level):
    if fmt == 'bc1':
        return rx2_parser._decode_blocks(nt._swap16(level), width, height, 8, lambda b: rx2_parser._dxt1_block(b, True))
    return rx2_parser._decode_blocks(nt._swap16(level), width, height, 16, rx2_parser._dxt5_block)


def _flip_rgba(rgba, width, height):
    row = width * 4
    return b''.join(rgba[(height - 1 - y) * row:(height - y) * row] for y in range(height))


class VectorReader(unittest.TestCase):
    def test_matches_scalar_reader(self):
        rng = random.Random(9)
        payload = bytes(rng.randrange(256) for _ in range(3 * 32 * 32 * 16))
        for args in ((0, 32, 0, 0, 16, 16, 3), (8192, 32, 4, 0, 4, 4, 3), (0, 64, 0, 2, 32, 8, 4),
                     (16384, 32, 0, 8, 1, 1, 4)):
            self.assertEqual(nt._read_level(payload, *args), _read_level_scalar(payload, *args), str(args))

    def test_rejects_short_payload(self):
        with self.assertRaises(nt.NativeTextureError):
            nt._read_level(b'\0' * 64, 0, 32, 0, 0, 16, 16, 3)


class FlipRows(unittest.TestCase):
    SIZES = ((4, 4), (16, 8), (8, 16), (12, 4), (4, 2), (8, 1), (2, 2), (1, 1), (4, 3))

    def test_decode_of_flip_is_flipped_decode(self):
        rng = random.Random(3)
        for fmt, size in (('bc1', 8), ('bc3', 16)):
            for width, height in self.SIZES:
                count = ((width + 3) // 4) * ((height + 3) // 4)
                level = bytes(rng.randrange(256) for _ in range(count * size))
                flipped = nt.flip_rows(fmt, width, height, level)
                self.assertEqual(_decode(fmt, width, height, flipped),
                                 _flip_rgba(_decode(fmt, width, height, level), width, height),
                                 '%s %dx%d' % (fmt, width, height))
                self.assertEqual(nt.flip_rows(fmt, width, height, flipped), level, '%s %dx%d twice' % (fmt, width, height))

    def test_chain_from_disc_layout(self):
        width = 512
        rgba = _rgba(width, width, 4)
        rx2 = bytearray(rx2_parser.encode_rx2_texture(_template(), width, width, rgba, min_mip=128))
        rx2[INFO + 28:INFO + 52] = _fetch(20, width, width, 3, (width // 4) ** 2 * 16, 0)
        fmt, w, h, levels = nt.extract_native_dxt(bytes(rx2))
        flipped = nt.flip_levels(fmt, w, h, levels)
        self.assertEqual(nt.flip_levels(fmt, w, h, flipped), levels)
        self.assertEqual(_decode(fmt, 128, 128, flipped[2]), _flip_rgba(_decode(fmt, 128, 128, levels[2]), 128, 128))

    def test_rejects_partial_block_rows(self):
        with self.assertRaises(nt.NativeTextureError):
            nt.flip_rows('bc1', 4, 6, b'\0' * 16)
        with self.assertRaises(nt.NativeTextureError):
            nt.flip_rows('bc3', 4, 4, b'\0' * 8)


class Conversion(unittest.TestCase):
    def test_swap16_gives_little_endian_bc1(self):
        disc = bytes([0xF8, 0x00, 0x00, 0x1F, 0x11, 0x00, 0x33, 0x22])
        self.assertEqual(nt._swap16(disc), bytes([0x00, 0xF8, 0x1F, 0x00, 0x00, 0x11, 0x22, 0x33]))

    def test_rejects_non_dxt(self):
        with self.assertRaises(nt.NativeTextureError):
            nt.extract_from_fetch(_fetch(4, 64, 64, 1, 0, 0), b'\0' * 8192)


UTT = Path(__file__).resolve().parents[1] / 'vendor' / 'utt'
# utt format byte, texels per unit side, bytes per unit
SMALL_FORMATS = ((0x86, 1, 4), (0x44, 1, 2), (0x02, 1, 1), (0x52, 4, 8), (0x53, 4, 16), (0x54, 4, 16),
                 (0x71, 4, 16), (0x7C, 4, 8))
TAIL_16 = {0: (16, 0, 16), 1: (8, 0, 8), 2: (4, 0, 4), 3: (0, 8, 2), 4: (0, 4, 1)}


def _small_fetch(fmt_byte, width, height, mip_count, packed):
    d0 = (1 << 31) | (1 << 22)
    d2 = (width - 1) | ((height - 1) << 13)
    d5 = (packed << 11) | (1 << 9)
    return struct.pack('>6I', d0, fmt_byte, d2, 0, (mip_count - 1) << 6, d5)


def _tile_with(rects, size, rng):
    """32x32-unit tile; `rects` = [(unit x, unit y, units w, units h)]. Returns (tiled bytes, [linear bytes per rect])."""
    linear = bytearray(32 * 32 * size)
    parts = []
    for x, y, w, h in rects:
        part = b''
        for uy in range(h):
            row = bytes(rng.randrange(256) for _ in range(w * size))
            o = ((y + uy) * 32 + x) * size
            linear[o:o + w * size] = row
            part += row
        parts.append(part)
    return _tile(linear, size), parts


def _tile(linear, size):
    log = size.bit_length() - 1
    out = bytearray(len(linear))
    for y in range(32):
        for x in range(32):
            o = nt.tiled_offset_2d(x, y, 32, log)
            out[o:o + size] = linear[(y * 32 + x) * size:(y * 32 + x + 1) * size]
    return bytes(out)


def _rx2(fetch, payload):
    data = bytearray(_template())
    struct.pack_into('>I', data, 0x68, len(payload))
    data[INFO + 28:INFO + 52] = fetch
    return bytes(data) + payload


class PackedSmallBases(unittest.TestCase):
    def _case(self, fmt_byte, texels, size, packed=1, width=16, height=16, seed=1):
        rng = random.Random(seed * 1000 + fmt_byte)
        units = lambda v: max(v // texels, 1)
        rects = [(x // texels, y // texels, units(s), units(s)) for x, y, s in TAIL_16.values()] if width == 16 else \
            [(0, 0, units(width), units(height))]
        tiled, parts = _tile_with(rects, size, rng)
        if texels == 1:
            decode = {0x86: rx2_parser._decode_raw_a8r8g8b8, 0x44: rx2_parser._decode_raw_b5g6r5,
                      0x02: rx2_parser._decode_raw_a8}[fmt_byte]
            want = decode(parts[0], width, height)
        else:
            origin = bytearray(32 * 32 * size)
            for uy in range(units(height)):
                origin[uy * 32 * size:(uy * 32 + units(width)) * size] = parts[0][uy * units(width) * size:(uy + 1) * units(width) * size]
            want = rx2_parser._decode_texture_data(_tile(origin, size), width, height, fmt_byte, 0x80)
        return _rx2(_small_fetch(fmt_byte, width, height, 5, packed), tiled), want

    def test_b5g6r5_matches_map_decoder(self):
        sys.path.insert(0, str(UTT.parent / 'university' / 'tools' / 'vanilla_map_extraction' / 'tools'))
        from retail_texture_decode import decode_b5g6r5
        rx2, want = self._case(0x44, 1, 2)
        parsed = rx2_parser.RX2File(rx2).parse()
        parsed.decode_textures()
        tex = parsed.textures[0]
        self.assertEqual(decode_b5g6r5(parsed.data[tex.data_offset:tex.data_offset + tex.buffer_size], 16, 16), want)

    def test_base_read_from_packed_tail_every_format(self):
        for fmt_byte, texels, size in SMALL_FORMATS:
            rx2, want = self._case(fmt_byte, texels, size)
            plain = rx2_parser.parse_rx2(rx2).textures[0].rgba
            with nt.packed_small_bases(UTT):
                fixed = rx2_parser.parse_rx2(rx2).textures[0].rgba
            self.assertEqual(fixed, want, hex(fmt_byte))
            self.assertNotEqual(plain, want, hex(fmt_byte))
            self.assertEqual(rx2_parser.parse_rx2(rx2).textures[0].rgba, plain, 'outside the scope ' + hex(fmt_byte))

    def test_unpacked_and_large_textures_decode_as_before(self):
        for fmt_byte, texels, size in SMALL_FORMATS:
            for rx2, _ in (self._case(fmt_byte, texels, size, packed=0), self._case(fmt_byte, texels, size, width=64, height=64)):
                plain = rx2_parser.RX2File(rx2).parse()
                plain.decode_textures()
                with nt.packed_small_bases(UTT):
                    fixed = rx2_parser.parse_rx2(rx2)
                self.assertEqual(fixed.textures[0].rgba, plain.textures[0].rgba, hex(fmt_byte))

    def test_native_levels_of_packed_16_with_mip_address_0(self):
        rng = random.Random(11)
        tiled, parts = _tile_with([(x // 4, y // 4, max(s // 4, 1), max(s // 4, 1)) for x, y, s in TAIL_16.values()], 8, rng)
        fmt, w, h, levels = nt.extract_from_fetch(_fetch(18, 16, 16, 5, 0, 1), tiled)
        self.assertEqual((fmt, w, h, len(levels)), ('bc1', 16, 16, 5))
        for level, (got, want) in enumerate(zip(levels, parts)):
            self.assertEqual(got, nt._swap16(want), 'level %d' % level)

    def test_unpacked_mip_address_0_keeps_one_level(self):
        tiled, _ = _tile_with([(0, 0, 4, 4)], 8, random.Random(2))
        self.assertEqual(len(nt.extract_from_fetch(_fetch(18, 16, 16, 5, 0, 0), tiled)[3]), 1)


if __name__ == '__main__':
    unittest.main()
