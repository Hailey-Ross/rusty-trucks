"""Native BC store `maps/<label>.bctex`: the disc BC1 / BC3 levels of a map's DXT textures, beside its .skate.

Layout (little endian; docs/hails-additions/49-lower-end-machines.md, "Native store (setup)"):
header 64 B: b'SKBC', version u32, entry count u32, flags u32 (bit 0 = rows bottom first), .skate length u64,
.skate sha256 32 B, reserved u64. Index: count x 40 B sorted by name hash: FNV-1a 64 of the .skate texture name
u64, format u32 (1 = BC1, 3 = BC3), width u32, height u32, levels u32, offset u64, length u64. Blobs: 16-byte
aligned, ordered by (format, width, height, levels, name); each holds its levels base first, rows bottom first.
"""
import hashlib
import json
import os
import struct
import sys
from collections import Counter
from pathlib import Path

from . import native_textures as nt

MAGIC = b'SKBC'
VERSION = 1
BOTTOM_FIRST = 1
HEADER = struct.Struct('<4sIIIQ32sQ')
ENTRY = struct.Struct('<QIIIIQQ')
FORMATS = {'bc1': 1, 'bc3': 3}
BLOCK_BYTES = {1: 8, 3: 16}
ALIGN = 16
DXT_NAMES = ('DXT1', 'DXT5')
TOOLS = Path(__file__).resolve().parents[1]


def name_hash(name):
    h = 0xcbf29ce484222325
    for b in name.encode('utf-8'):
        h = ((h ^ b) * 0x100000001b3) & 0xFFFFFFFFFFFFFFFF
    return h


def level_lengths(code, width, height, levels):
    return [((max(width >> i, 1) + 3) // 4) * ((max(height >> i, 1) + 3) // 4) * BLOCK_BYTES[code]
            for i in range(levels)]


def _align(v):
    return (v + ALIGN - 1) // ALIGN * ALIGN


def write_store(path, textures, skate_length, skate_sha256):
    """`textures`: {name: (format 'bc1' | 'bc3', width, height, [levels base first, rows bottom first])}."""
    path = Path(path)
    if len(skate_sha256) != 32:
        raise ValueError('.skate sha256 must be 32 bytes')
    rows = []
    for name, (fmt, width, height, levels) in textures.items():
        code = FORMATS.get(fmt)
        if code is None or not levels or width < 1 or height < 1:
            raise ValueError('Invalid native texture ' + name)
        if [len(level) for level in levels] != level_lengths(code, width, height, len(levels)):
            raise ValueError('Native texture level sizes do not match its shape: ' + name)
        rows.append((code, width, height, len(levels), name))
    hashes = Counter(name_hash(row[4]) for row in rows)
    clashes = sorted(row[4] for row in rows if hashes[name_hash(row[4])] > 1)
    if clashes:
        raise ValueError('Texture name hash collision: ' + ', '.join(clashes))
    rows.sort()
    offset = _align(HEADER.size + ENTRY.size * len(rows))
    index = []
    for code, width, height, count, name in rows:
        length = sum(level_lengths(code, width, height, count))
        index.append((name_hash(name), code, width, height, count, offset, length))
        offset = _align(offset + length)
    index.sort()
    temporary = path.with_name(path.name + '.tmp')
    path.parent.mkdir(parents=True, exist_ok=True)
    try:
        with temporary.open('wb') as f:
            f.write(HEADER.pack(MAGIC, VERSION, len(rows), BOTTOM_FIRST, skate_length, skate_sha256, 0))
            for row in index:
                f.write(ENTRY.pack(*row))
            for code, width, height, count, name in rows:
                f.write(b'\0' * (_align(f.tell()) - f.tell()))
                for level in textures[name][3]:
                    f.write(level)
            size = f.tell()
        os.replace(temporary, path)
    finally:
        temporary.unlink(missing_ok=True)
    return size


def read(path, skate_length=None):
    """(header dict, [entry dicts with 'blob' bytes]) after the format checks; ValueError on any failure."""
    data = Path(path).read_bytes()
    if len(data) < HEADER.size:
        raise ValueError('Truncated .bctex header')
    magic, version, count, flags, length, sha, _ = HEADER.unpack_from(data)
    if magic != MAGIC or version != VERSION:
        raise ValueError('Not a version %d .bctex' % VERSION)
    if skate_length is not None and length != skate_length:
        raise ValueError('.bctex was written for a different .skate')
    if HEADER.size + ENTRY.size * count > len(data):
        raise ValueError('Truncated .bctex index')
    entries = []
    for i in range(count):
        h, code, width, height, levels, offset, size = ENTRY.unpack_from(data, HEADER.size + ENTRY.size * i)
        if code not in BLOCK_BYTES or levels < 1 or width < 1 or height < 1:
            raise ValueError('Invalid .bctex entry %d' % i)
        if size != sum(level_lengths(code, width, height, levels)) or offset % ALIGN or offset + size > len(data):
            raise ValueError('Invalid .bctex blob for entry %d' % i)
        if entries and h <= entries[-1]['hash']:
            raise ValueError('.bctex index is not sorted by unique name hash')
        entries.append({'hash': h, 'format': code, 'width': width, 'height': height, 'levels': levels,
                        'offset': offset, 'length': size, 'blob': data[offset:offset + size]})
    return {'version': version, 'count': count, 'flags': flags, 'skate_length': length, 'skate_sha256': sha.hex()}, entries


def split_levels(entry):
    out, at = [], 0
    for size in level_lengths(entry['format'], entry['width'], entry['height'], entry['levels']):
        out.append(entry['blob'][at:at + size])
        at += size
    return out


def collect(stream, manifest_path):
    """The kept DXT textures of a prepared map manifest, read again from the district streams.

    Returns ({name: (format, width, height, flipped levels)}, Counter of skip reasons)."""
    sys.path.insert(0, str(TOOLS/'vendor/utt'))
    sys.path.insert(0, str(TOOLS/'vendor/university/tools/vanilla_map_extraction/tools'))
    import rx2_parser
    from skate3_streams import load_district_stream
    stream = Path(stream)
    manifest = json.loads(Path(manifest_path).read_text())
    skipped = Counter()
    wanted = {}
    for name, entry in manifest['textures'].items():
        if entry.get('format') not in DXT_NAMES:
            skipped['format ' + str(entry.get('format'))] += 1
        elif entry.get('cube_faces') == 6:
            skipped['cube'] += 1
        elif entry.get('warnings'):
            skipped['rx2 warnings'] += 1
        else:
            wanted.setdefault((entry['stream_file'], int(entry['stream_asset_id'], 16)), []).append((name, entry))
    textures = {}
    names = ['Pres'] + (['Tex'] if any(stream.glob('cTex_*.xsf')) else [])
    for stream_name in names:
        assets = load_district_stream(stream, stream_name, manifest['district_name'])
        for asset in assets:
            jobs = wanted.pop((asset.source_path.name, asset.record.asset_id), None)
            if not jobs:
                continue
            entries = [e for e in rx2_parser.RX2File(asset.data).parse().entries if e.is_texture]
            for name, entry in jobs:
                try:
                    fmt, width, height, levels = nt.extract_native_dxt(asset.data, entries[entry['texture_index']])
                    if (width, height) != (entry['width'], entry['height']):
                        raise nt.NativeTextureError('shape differs from the manifest')
                    textures[name] = (fmt, width, height, nt.flip_levels(fmt, width, height, levels))
                except (nt.NativeTextureError, IndexError) as error:
                    skipped[type(error).__name__ + ': ' + str(error)] += 1
        del assets
    missing = sum(len(jobs) for jobs in wanted.values())
    if missing:
        skipped['not in stream'] = missing
    return textures, skipped


def write(stream, manifest_path, out_path, skate_path, skate_sha256=None):
    """Write `out_path` for the map `skate_path` built from `manifest_path`; returns a summary."""
    skate_path = Path(skate_path)
    if skate_sha256 is None:
        with skate_path.open('rb') as f:
            skate_sha256 = hashlib.file_digest(f, 'sha256').hexdigest()
    textures, skipped = collect(stream, manifest_path)
    size = write_store(out_path, textures, skate_path.stat().st_size, bytes.fromhex(skate_sha256))
    return {'entries': len(textures), 'bytes': size, 'skipped': dict(skipped)}
