"""The first Skate's career: which challenges come when, and what they give (docs/hails-additions/65-other-skate-games.md)."""
import json
import re
import struct
from pathlib import Path

from .big import open_big

ENTRY = 'data/progression/progress.sp'
RECORD = 0x400
FILE = 'career.json'


def _text(data):
    return data.split(b'\0', 1)[0].decode('latin-1')


def parse(data):
    """Every record of `progress.sp`, in the disc's order."""
    count, size = struct.unpack_from('>2I', data)
    if size != RECORD or len(data) < 8 + count * size:
        raise ValueError('progress.sp: unknown layout')
    rows = []
    for i in range(count):
        r = data[8 + i * size:8 + (i + 1) * size]
        hero, anti, gives_hero, gives_anti, cash, *sponsor = struct.unpack_from('>10i', r, 0x3C8)
        rows.append({
            'id': _text(r[:0x20]),
            'any_of': [t for t in (_text(r[0x20:0x40]), _text(r[0x40:0x60])) if t],
            'and': _text(r[0x60:0x80]) or None,
            'needs': [hero, anti], 'gives': [gives_hero, gives_anti],
            'cash': cash, 'sponsor_cash': sponsor,
            'kind': struct.unpack_from('>i', r, 0x3F0)[0],
            'marks': [m.decode('latin-1') for m in re.findall(rb'[\x20-\x7e]{2,}', r[0x80:0x3C8])]})
    return rows


def convert(game_root, private):
    archive = open_big(Path(game_root) / 'data/big/miscgame.big')
    entry = next(e for e in archive.entries if e.path.lower() == ENTRY)
    rows = parse(archive.read(entry))
    (Path(private) / FILE).write_text(json.dumps({'version': 1, 'challenges': rows}, indent=1), encoding='utf-8')
    return f'career: {len(rows)} records'
