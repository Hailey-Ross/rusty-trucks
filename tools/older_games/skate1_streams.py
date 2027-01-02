"""The first Skate's world stream: version 2 of the ATOC / SFIL files the shared reader knows as version 3.

One .xsf holds every streaming cell of the city, each with its own copy of the assets it needs.

Ported from Skate 3 Remaster's s1_streams.py (MIT, docs/licenses/skate-3-remaster-MIT.txt, Copyright (c) 2026
Skate 3 Remaster contributors).
"""
import bisect
import hashlib
import mmap
import struct
from contextlib import contextmanager
from pathlib import Path

TABLE_HEADER, RECORD, MAP_RECORD, CELL_RECORD = 24, 64, 40, 80


def _table(path, magic, header, size):
    """The bytes and record count of a version 2 table."""
    data = Path(path).read_bytes()
    if len(data) < TABLE_HEADER or data[:4] != magic or struct.unpack_from('>I', data, 4)[0] != 2:
        raise ValueError(f'{path} is not a version 2 {magic.decode()} table')
    count = struct.unpack_from('>I', data, 16)[0]
    if len(data) < header + count * size:
        raise ValueError(f'{path} is shorter than its {count} records')
    return data, count


def read_records(path):
    from skate3_streams import AssetRecord
    data, count = _table(path, b'ATOC', TABLE_HEADER, RECORD)
    records = []
    for at in range(TABLE_HEADER, TABLE_HEADER + count * RECORD, RECORD):
        raw = data[at:at + RECORD]
        asset, processor, total, header, alignment = struct.unpack_from('>Q4I', raw)
        records.append(AssetRecord(asset, processor, total, header, alignment, *struct.unpack_from('>2I', raw, 32), raw))
    return records


def copies(stream, path):
    """(offset, asset id, stored size, header size) of every asset copy, in file order."""
    if stream[:4] != b'SFIL':
        raise ValueError(f'{path} is not an SFIL stream')
    at, out = struct.unpack_from('>I', stream, 16)[0], []
    while at + 24 <= len(stream):
        asset, stored, header, stride = struct.unpack_from('>Q3I', stream, at)
        if not asset:
            if any(stream[at:]):
                raise ValueError(f'{path}: data after the padding at 0x{at:X}')
            break
        if stride < max(header + stored, 24) or at + stride > len(stream):
            raise ValueError(f'{path}: asset 0x{asset:016X} has an invalid stride 0x{stride:X}')
        out.append((at, asset, stored, header))
        at += stride
    return out


def low_detail(folder, name, found):
    """Ids of the assets only far, low-detail cells hold: the game draws a square's near cell or its far one."""
    spans, count = _table(Path(folder) / f'{name}.xsm', b'CMAP', 32, MAP_RECORD)
    cells, squares = _table(Path(folder) / f'{name}.xss', b'CSPA', TABLE_HEADER, CELL_RECORD)
    span = {}
    for at in range(32, 32 + count * MAP_RECORD, MAP_RECORD):
        collection, _, offset, size = struct.unpack_from('>2Q2I', spans, at)
        span[collection] = (offset, offset + size)
    low = sorted(span[struct.unpack_from('>Q', cells, at)[0]]
                 for at in range(TABLE_HEADER, TABLE_HEADER + squares * CELL_RECORD, CELL_RECORD) if cells[at + 8])
    starts = [start for start, _ in low]
    far, near = set(), set()
    for at, asset, *_ in found:
        cell = bisect.bisect_right(starts, at) - 1
        (far if cell >= 0 and at < low[cell][1] else near).add(asset)
    return far - near


def load(folder, name):
    """(assets of the near cells once each, unpacked and in table order; how many low-detail ones were left out)."""
    from skate3_streams import StreamAsset, decompress_refpack
    records = {r.asset_id: r for r in read_records(Path(folder) / f'{name}.xst')}
    path = Path(folder) / f'{name}.xsf'
    assets, digests = {}, {}
    with path.open('rb') as file, mmap.mmap(file.fileno(), 0, access=mmap.ACCESS_READ) as stream:
        found = copies(stream, path)
        missing = records.keys() ^ {asset for _, asset, *_ in found}
        if missing:
            raise ValueError(f'{path}: {len(missing)} assets are in the table or the stream only')
        skip = low_detail(folder, name, found)
        for at, asset, stored, header in found:
            if asset in skip:
                continue
            packed = stream[at + header:at + header + stored]
            digest = hashlib.blake2b(packed, digest_size=16).digest()
            if digests.setdefault(asset, digest) != digest:
                raise ValueError(f'{path}: asset 0x{asset:016X} has copies that differ')
            if asset not in assets:
                data = decompress_refpack(packed)
                if len(data) != records[asset].total_size:
                    raise ValueError(f'{path}: asset 0x{asset:016X} unpacked to {len(data)} bytes')
                assets[asset] = StreamAsset(records[asset], path, at, stored, data)
    return [assets[i] for i in records if i in assets], len(skip)


@contextmanager
def served(prep, streams):
    """`streams` ({'Pres': assets, 'Sim': assets}) in place of the files the preparer would read."""
    before = prep.load_district_stream
    prep.load_district_stream = lambda _folder, kind, _district: streams.get(kind, [])
    try:
        yield
    finally:
        prep.load_district_stream = before
