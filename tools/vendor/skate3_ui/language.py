from __future__ import annotations

import struct
from dataclasses import dataclass
from pathlib import Path

from .binary import FormatError


@dataclass(frozen=True)
class LanguageTable:
    source: str
    declared_count: int
    pool_offset: int
    strings: tuple[str, ...]


def character_table(histogram: bytes) -> tuple[int, ...]:
    """The FE language character table (LANGUAGE_<lang>_Histogram.bin): a 12-byte header (magic 0x39001, payload
    length, entry count), then one little-endian UTF-16 code per entry. Entry 0 = no mapping."""
    if len(histogram) < 12:
        raise FormatError("language histogram is shorter than its header")
    magic, _, count = struct.unpack_from("<III", histogram, 0)
    if magic != 0x39001 or 12 + count * 2 > len(histogram):
        raise FormatError("unsupported language histogram")
    return struct.unpack_from(f"<{count}H", histogram, 12)


def decode_text(raw: bytes, table: tuple[int, ...] | None) -> str:
    """Language bytes to text. A byte maps to table[byte]; 0x80 then n maps to table[0x100 + n - 0x80] (the keyboard
    rows: "Tt" F7 80 80 = T t T-caron t-caron). No table, or no entry: the byte as Latin-1."""
    if not table:
        return raw.decode("latin-1")
    out = []
    i = 0
    while i < len(raw):
        b = raw[i]
        code = 0
        if b == 0x80 and i + 1 < len(raw) and raw[i + 1] >= 0x80:
            index = 0x100 + raw[i + 1] - 0x80
            code = table[index] if index < len(table) else 0
            if code:
                i += 1
        elif b < len(table):
            code = table[b]
        out.append(chr(code) if code else chr(b))
        i += 1
    return "".join(out)


def parse_language_table(path: Path, table: tuple[int, ...] | None = None) -> LanguageTable:
    path = Path(path)
    data = path.read_bytes()
    if len(data) < 28:
        raise FormatError(f"{path}: language table is shorter than its header")
    declared_count = struct.unpack_from("<I", data, 8)[0]
    header_size = struct.unpack_from("<I", data, 12)[0]
    pool_offset = struct.unpack_from("<I", data, 16)[0]
    if header_size != 28:
        raise FormatError(f"{path}: unsupported language header size {header_size}")
    # The pool descriptor occupies eight bytes at pool_offset. The actual
    # null-separated byte strings follow it.
    strings_offset = pool_offset + 8
    if strings_offset > len(data):
        raise FormatError(f"{path}: string pool lies outside the file")
    raw_strings = data[strings_offset:].split(b"\0")
    # Bytes 0x80+ go through the language's character table (the fonts carry
    # the Unicode codes: U+2019 for byte 0x81); without one, Latin-1.
    strings = tuple(decode_text(value, table) for value in raw_strings)
    expected = declared_count + 2
    if len(strings) != expected:
        raise FormatError(
            f"{path}: expected {expected} pool strings, found {len(strings)}"
        )
    return LanguageTable(str(path), declared_count, pool_offset, strings)


def language_records(data: bytes, table: tuple[int, ...] | None = None) -> dict[int, str]:
    """String hash -> text through the `{hash, offset}` records after the 28-byte header (count at +8, pool at +16;
    offsets count from the pool's strings, 8 bytes past the pool start). Unlike the pool split this holds for every
    language table: some carry extra separators inside their pool."""
    if len(data) < 28:
        raise FormatError("language table is shorter than its header")
    count = struct.unpack_from("<I", data, 8)[0]
    pool = struct.unpack_from("<I", data, 16)[0] + 8
    if 28 + count * 8 > len(data) or pool > len(data):
        raise FormatError("language records lie outside the table")
    out = {}
    for i in range(count):
        key, offset = struct.unpack_from("<II", data, 28 + i * 8)
        start = pool + offset
        end = data.find(b"\0", start)
        if start > len(data) or end < 0:
            raise FormatError(f"language record {i} points outside the pool")
        out[key] = decode_text(data[start:end], table)
    return out


def language_by_label(labels: bytes, values: bytes, histogram: bytes | None = None) -> dict[str, str]:
    """Label -> text of one language, paired by string hash; a later duplicate label wins, as the English map does."""
    table = character_table(histogram) if histogram else None
    names = language_records(labels)
    texts = language_records(values, table)
    out = {}
    for key, name in names.items():
        label = name.strip()
        if label and key in texts:
            out[label] = texts[key]
    return out


def pair_language_tables(labels_path: Path, values_path: Path, histogram_path: Path | None = None) -> dict:
    table = character_table(Path(histogram_path).read_bytes()) if histogram_path else None
    labels = parse_language_table(labels_path)
    values = parse_language_table(values_path, table)
    if len(labels.strings) != len(values.strings):
        raise FormatError(
            "language label/value pools have different numbers of strings"
        )

    entries = []
    seen: dict[str, int] = {}
    duplicate_labels = []
    for index, (label, value) in enumerate(zip(labels.strings, values.strings)):
        if label:
            if label in seen:
                duplicate_labels.append(
                    {"label": label, "first_index": seen[label], "index": index}
                )
            else:
                seen[label] = index
        entries.append({"index": index, "label": label, "value": value})

    return {
        "format": "skate3-language-pair",
        "encoding": "histogram-table" if table else "iso-8859-1-byte-preserving",
        "character_table": list(table) if table else None,
        "labels_source": labels.source,
        "values_source": values.source,
        "declared_count": labels.declared_count,
        "pool_entries": len(entries),
        "entries": entries,
        "duplicate_labels": duplicate_labels,
    }
