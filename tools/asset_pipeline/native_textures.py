"""Disc RX2 DXT1 / DXT5 textures to GPU-ready BC1 / BC3 levels (untiled, little-endian, every disc mip).

Level addressing (base / mip address, mip strides, packed mip tail offsets, 2D tiled offsets) follows the Xenos
texture layout as documented in Xenia and the ReXGlue SDK (texture_util GetGuestTextureLayout, GetPackedMipOffset,
GetTiledOffset2D).
"""

import struct

import numpy as np

FORMATS = {0x52: ('bc1', 3), 0x54: ('bc3', 4)}
FETCH_OFFSET = 28
PAGE = 4096


class NativeTextureError(Exception):
    pass


def _log2_ceil(v):
    return max(v - 1, 0).bit_length()


def _next_pow2(v):
    return 1 << _log2_ceil(v)


def _align(v, a):
    return (v + a - 1) // a * a


def tiled_offset_2d(x, y, pitch_blocks, bpb_log2):
    pitch = _align(pitch_blocks, 32)
    macro = ((x >> 5) + (y >> 5) * (pitch >> 5)) << (bpb_log2 + 7)
    micro = ((x & 7) + ((y & 0xE) << 2)) << bpb_log2
    offset = macro + ((micro & ~0xF) << 1) + (micro & 0xF) + ((y & 1) << 4)
    return (((offset & ~0x1FF) << 3) + ((y & 16) << 7) + ((offset & 0x1C0) << 2)
            + (((((y & 8) >> 2) + (x >> 3)) & 3) << 6) + (offset & 0x3F))


def packed_mip_offset(width, height, level):
    """Block offset of `level` inside the packed mip tail, or None when the level is not packed (4x4 blocks)."""
    log2_w = _log2_ceil(width)
    log2_h = _log2_ceil(height)
    log2_size = min(log2_w, log2_h)
    if log2_size > 4 + level:
        return None
    base = log2_size - 4 if log2_size > 4 else 0
    packed = level - base
    if packed < 3:
        if log2_w > log2_h:
            x, y = 0, 16 >> packed
        else:
            x, y = 16 >> packed, 0
    else:
        if log2_w > log2_h:
            x, y = (1 << (log2_w - base)) >> (packed - 2), 0
        else:
            x, y = 0, (1 << (log2_h - base)) >> (packed - 2)
    return x // 4, y // 4


def packed_mip_level(width, height):
    log2_size = _log2_ceil(min(width, height))
    return log2_size - 4 if log2_size > 4 else 0


def parse_fetch(fetch):
    d = struct.unpack('>6I', bytes(fetch[:24]))
    return {
        'tiled': d[0] >> 31,
        'pitch_texels': ((d[0] >> 22) & 0x1FF) << 5,
        'format': d[1] & 0x3F,
        'endian': (d[1] >> 6) & 3,
        'base_address': (d[1] >> 12) << 12,
        'width': (d[2] & 0x1FFF) + 1,
        'height': ((d[2] >> 13) & 0x1FFF) + 1,
        'mip_min_level': (d[4] >> 2) & 0xF,
        'mip_max_level': (d[4] >> 6) & 0xF,
        'dimension': (d[5] >> 9) & 3,
        'packed_mips': (d[5] >> 11) & 1,
        'mip_address': (d[5] >> 12) << 12,
    }


def level_layout(width, height, base_pitch_texels, mip_count, packed_mips, base_address, mip_address, bpb_log2):
    """Per level: (byte address of its storage, pitch in blocks, block offset x, block offset y, blocks w, blocks h)."""
    packed_level = packed_mip_level(width, height) if packed_mips else None
    out = []
    mip_cursor = mip_address
    tail_address = None
    for level in range(mip_count):
        bw = (max(width >> level, 1) + 3) // 4
        bh = (max(height >> level, 1) + 3) // 4
        in_tail = packed_level is not None and level >= packed_level
        if level == 0:
            pitch = _align(_align(base_pitch_texels, 4) // 4, 32)
            address = base_address
        else:
            storage_level = min(level, packed_level) if packed_level is not None else level
            pitch = _align(_align(max(_next_pow2(width) >> storage_level, 1), 4) // 4, 32)
            rows = _align(_align(max(_next_pow2(height) >> storage_level, 1), 4) // 4, 32)
            if in_tail:
                if tail_address is None:
                    tail_address = mip_cursor
                address = tail_address
            else:
                address = mip_cursor
                mip_cursor += _align(pitch * rows << bpb_log2, PAGE)
        ox, oy = packed_mip_offset(width, height, level) if in_tail else (0, 0)
        out.append((address, pitch, ox, oy, bw, bh))
    return out


def _swap16(blocks):
    b = bytearray(blocks)
    b[0::2], b[1::2] = blocks[1::2], blocks[0::2]
    return bytes(b)


def _read_level(payload, address, pitch, ox, oy, bw, bh, bpb_log2):
    size = 1 << bpb_log2
    ys, xs = np.mgrid[oy:oy + bh, ox:ox + bw].astype(np.int64)
    src = address + tiled_offset_2d(xs, ys, pitch, bpb_log2)
    past = src + size > len(payload)
    if past.any():
        raise NativeTextureError('level block at 0x%X runs past the texture data (%d bytes)'
                                 % (int(src[past].flat[0]), len(payload)))
    data = np.frombuffer(payload, np.uint8)
    blocks = data[src[..., None] + np.arange(size)]
    return blocks.reshape(-1, 2)[:, ::-1].tobytes()


def flip_rows(fmt, width, height, level):
    """One BC1 / BC3 level flipped vertically without re-encoding (rows bottom first, the .skate row order)."""
    size = 8 if fmt == 'bc1' else 16
    bw, bh = (width + 3) // 4, (height + 3) // 4
    if len(level) != bw * bh * size:
        raise NativeTextureError('%s level %dx%d is %d bytes' % (fmt, width, height, len(level)))
    if height > 4 and height % 4:
        raise NativeTextureError('height %d is not a whole number of block rows' % height)
    rows = min(height, 4)
    order = list(range(rows))[::-1] + list(range(rows, 4))
    a = np.frombuffer(level, np.uint8).reshape(bh, bw, size)[::-1].copy()
    a[..., size - 4:] = a[..., size - 4:][..., order]
    if size == 16:
        bits = np.zeros(a.shape[:2], np.uint64)
        for k in range(6):
            bits |= a[..., 2 + k].astype(np.uint64) << np.uint64(8 * k)
        out = np.zeros_like(bits)
        for i, j in enumerate(order):
            out |= ((bits >> np.uint64(12 * j)) & np.uint64(0xFFF)) << np.uint64(12 * i)
        for k in range(6):
            a[..., 2 + k] = (out >> np.uint64(8 * k)) & np.uint64(0xFF)
    return a.tobytes()


def flip_levels(fmt, width, height, levels):
    return [flip_rows(fmt, max(width >> i, 1), max(height >> i, 1), level) for i, level in enumerate(levels)]


def extract_from_fetch(fetch, payload):
    """`fetch` = the 24-byte big-endian Xenos fetch constant, `payload` = the texture data it addresses (base at 0)."""
    f = parse_fetch(fetch)
    hw_format = {18: 0x52, 20: 0x54}.get(f['format'])
    if hw_format is None:
        raise NativeTextureError('not a DXT1 / DXT5 fetch constant (format %d)' % f['format'])
    if f['dimension'] != 1:
        raise NativeTextureError('only 2D textures are handled (dimension %d)' % f['dimension'])
    if not f['tiled']:
        raise NativeTextureError('linear textures are not handled')
    if f['endian'] != 1:
        raise NativeTextureError('unexpected endian mode %d' % f['endian'])
    if f['mip_min_level']:
        raise NativeTextureError('mip_min_level %d is not handled' % f['mip_min_level'])
    name, bpb_log2 = FORMATS[hw_format]
    width, height = f['width'], f['height']
    max_level = min(f['mip_max_level'], max(width, height).bit_length() - 1) if f['mip_address'] else 0
    layout = level_layout(width, height, f['pitch_texels'], max_level + 1, f['packed_mips'],
                          f['base_address'], f['mip_address'], bpb_log2)
    return name, width, height, [_read_level(payload, *entry, bpb_log2) for entry in layout]


def extract_native_dxt(rx2_data, entry=None):
    """RX2 bytes (and optionally one of its parsed texture TOC entries) -> (format, width, height, [levels])."""
    import sys
    from pathlib import Path
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'vendor' / 'utt'))
    import rx2_parser
    rx2 = rx2_parser.RX2File(bytes(rx2_data)).parse()
    if entry is None:
        entry = next((e for e in rx2.entries if e.is_texture), None)
        if entry is None:
            raise NativeTextureError('no texture entry')
    p = entry.info_offset + FETCH_OFFSET
    fetch = rx2.data[p:p + 24]
    if len(fetch) < 24:
        raise NativeTextureError('texture info block is truncated')
    start = rx2.data_base + entry.data_offset
    return extract_from_fetch(fetch, rx2.data[start:start + (entry.buffer_size or 0)])
