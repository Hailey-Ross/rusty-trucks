"""BIG4 / BIGF archives, used by the first Skate and Skate 2 (Skate 3 uses EB BIG v3, tools/owned_game/big.py).
Kept out of owned_game/, whose text is part of the customizer's converter version."""
from pathlib import Path

from tools.owned_game.big import BigArchive, BigEntry
from tools.owned_game.binary import FormatError

MAGICS = (b'BIG4', b'BIGF')


def refpack_size(head):
    """The unpacked size a RefPack header states, or None for bytes that are not RefPack."""
    if len(head) < 5 or head[1] != 0xFB or head[0] & 0x3E != 0x10:
        return None
    wide, skip = (4 if head[0] & 0x80 else 3), 2
    if head[0] & 1:
        skip += wide
    return int.from_bytes(head[skip:skip + wide], 'big') if len(head) >= skip + wide else None


class OlderBigArchive(BigArchive):
    def __init__(self, path):
        self.path = Path(path).resolve()
        self.file_size = self.path.stat().st_size
        with self.path.open('rb') as stream:
            head = stream.read(16)
            if len(head) != 16 or head[:4] not in MAGICS:
                raise FormatError(f'{self.path}: not a BIG4 or BIGF archive')
            count, size = (int.from_bytes(head[i:i + 4], 'big') for i in (8, 12))
            if not 16 <= size <= self.file_size or count * 9 > size:
                raise FormatError(f'{self.path}: invalid BIG directory')
            self.metadata = head + stream.read(size - 16)
            self.entries = self._list(stream, count)

    def _list(self, stream, count):
        data, cursor, entries = self.metadata, 16, []
        for index in range(count):
            end = data.find(b'\0', cursor + 8)
            if end < 0:
                raise FormatError(f'{self.path}: truncated BIG directory')
            offset, stored = (int.from_bytes(data[cursor + i:cursor + i + 4], 'big') for i in (0, 4))
            path = data[cursor + 8:end].decode('utf-8', errors='replace').replace('\\', '/')
            if offset + stored > self.file_size:
                raise FormatError(f'{path}: payload exceeds BIG archive')
            stream.seek(offset)
            unpacked = refpack_size(stream.read(min(stored, 10)))
            entries.append(BigEntry(index, path, offset, stored, stored if unpacked is None else unpacked,
                                    0 if unpacked is None else 1))
            cursor = end + 1
        return entries


def open_big(path):
    """The archive at `path`, whichever Skate game it is from."""
    with Path(path).open('rb') as stream:
        magic = stream.read(4)
    return OlderBigArchive(path) if magic in MAGICS else BigArchive(path)
