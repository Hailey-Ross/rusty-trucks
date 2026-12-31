"""Read-only reader for a disc game installed to Xbox 360 storage (an SVOD package), docs/hails-additions/60-usb-install-source.md.

A package is a header file (CON / LIVE / PIRS) plus a folder `<header name>.data` with Data0000, Data0001 ...: the disc
image in 4 KiB blocks with hash tables between them. `SvodPackage.open()` returns those parts as one seekable disc image,
so xiso.py reads it like an .iso. Layout facts: Free60 (STFS page), Velocity (GPL-3.0) and Xenia; links in the document.
"""
from __future__ import annotations

import io
import re
from pathlib import Path

from .stfs import MAGICS, SKATE3_TITLE

BLOCK = 0x1000
SECTOR = 0x800
GROUP_DATA = 0xCC * BLOCK            # data blocks behind one level 0 hash table
GROUP = GROUP_DATA + BLOCK
PART_DATA = 0xCB * GROUP_DATA        # data in one full part
PART_SIZE = BLOCK + 0xCB * GROUP     # 0xA290000: the level 1 hash table, then 0xCB groups
VOLUME_SECTOR = 32
VOLUME_MAGIC = b'MICROSOFT*XBOX*MEDIA'
INSTALLED_GAME, GAME_ON_DEMAND = 0x4000, 0x7000
ENHANCED_GDF = 0x40
HEADER_BYTES = 0x491
PART_NAME = re.compile(r'data(\d{4})', re.IGNORECASE)


class SvodError(ValueError):
    pass


class SvodHeader:
    """The fields of a content package header that tell what it is; None from `read` when the file is no package."""

    def __init__(self, path, head):
        be = lambda o: int.from_bytes(head[o:o + 4], 'big')  # noqa: E731
        self.path = path
        self.content_type = be(0x344)
        self.title_id = be(0x360)
        self.descriptor = head[0x379:0x379 + 0x24]
        self.part_count = be(0x39D)
        self.is_svod = be(0x3A9) == 1 and self.descriptor[0] == 0x24
        self.name = head[0x411:0x491].decode('utf-16-be', 'ignore').split('\0', 1)[0]

    @classmethod
    def read(cls, path):
        with Path(path).open('rb') as stream:
            head = stream.read(HEADER_BYTES)
        return cls(Path(path), head) if len(head) == HEADER_BYTES and head[:4] in MAGICS else None

    @property
    def is_skate3_disc(self):
        return self.is_svod and self.title_id == SKATE3_TITLE and self.content_type in (INSTALLED_GAME, GAME_ON_DEMAND)


def stored_size(size):
    """Data bytes in a part file of `size` bytes, without its hash tables."""
    groups, rest = divmod(max(0, size - BLOCK), GROUP)
    return groups * GROUP_DATA + max(0, rest - BLOCK)


class SvodImage(io.RawIOBase):
    """The parts as one disc image: byte `sector * 2048` of the image is that disc sector.

    `first`: the disc offset of the first stored byte; `volume`: where the volume descriptor (disc sector 32) is
    stored. Disc offsets that are not stored read as zeros."""

    def __init__(self, parts, first, volume):
        super().__init__()
        self._parts, self._first, self._volume = parts, first, volume
        self._stored = (len(parts) - 1) * PART_DATA + stored_size(parts[-1].stat().st_size)
        self.size = first + self._stored
        self._position = 0
        self._open = None

    def readable(self):
        return True

    def seekable(self):
        return True

    def tell(self):
        return self._position

    def seek(self, offset, whence=io.SEEK_SET):
        position = offset + {io.SEEK_SET: 0, io.SEEK_CUR: self._position, io.SEEK_END: self.size}[whence]
        if position < 0:
            raise ValueError('negative seek position')
        self._position = position
        return position

    def close(self):
        if self._open:
            self._open[1].close()
            self._open = None
        super().close()

    def _run(self, position):
        """(stored offset or None for zeros, bytes that follow it in one piece up to the next special place)."""
        volume = VOLUME_SECTOR * SECTOR
        if volume <= position < volume + SECTOR:
            return self._volume + position - volume, volume + SECTOR - position
        if position < self._first:
            return None, (volume if position < volume < self._first else self._first) - position
        end = volume if position < volume else self.size
        return position - self._first, end - position

    def _read_stored(self, stored, view):
        part, within = divmod(stored, PART_DATA)
        group, within = divmod(within, GROUP_DATA)
        view = view[:min(len(view), GROUP_DATA - within, self._stored - stored)]
        if not self._open or self._open[0] != part:
            if self._open:
                self._open[1].close()
                self._open = None
            self._open = part, self._parts[part].open('rb')
        stream = self._open[1]
        stream.seek(BLOCK + group * GROUP + BLOCK + within)
        return stream.readinto(view)

    def readinto(self, buffer):
        view = memoryview(buffer).cast('B')
        done = 0
        while done < len(view) and self._position < self.size:
            stored, run = self._run(self._position)
            piece = view[done:done + run]
            if stored is None:
                piece[:] = bytes(len(piece))
                count = len(piece)
            else:
                count = self._read_stored(stored, piece)
            if not count:
                break
            done += count
            self._position += count
        return done


class SvodPackage:
    """A Skate 3 disc installed to Xbox 360 storage, opened from its header file. Has `open('rb')` like a Path."""

    def __init__(self, path):
        self.path = Path(path)
        self.header = SvodHeader.read(self.path)
        if self.header is None or not self.header.is_svod:
            raise SvodError(f'{self.path} is not a game installed on an Xbox 360')
        if not self.header.is_skate3_disc:
            name = self.header.name or 'an unnamed game'
            raise SvodError(f'This is a different game: {name} (title {self.header.title_id:08X}). '
                            f'Skate 3 is title {SKATE3_TITLE:08X}.')
        self.parts = self._find_parts()
        self._layout = self._find_layout()

    def __str__(self):
        return str(self.path)

    def open(self, mode='rb'):
        if mode != 'rb':
            raise SvodError('A console package is only ever read')
        return SvodImage(self.parts, *self._layout)

    def _find_parts(self):
        folder = self.path.with_name(self.path.name + '.data')
        if not folder.is_dir():
            raise SvodError(f'The folder {folder.name} is missing. It belongs beside the file {self.path.name}: '
                            'copy both from the USB stick, or pick the stick itself.')
        found = {}
        for item in folder.iterdir():
            match = PART_NAME.fullmatch(item.name)
            if match and item.is_file():
                found[int(match[1])] = item
        count = self.header.part_count or max(found, default=-1) + 1
        missing = [index for index in range(max(count, 1)) if index not in found]
        if missing:
            more = f' and {len(missing) - 1} more' if len(missing) > 1 else ''
            raise SvodError(f'The installed game is incomplete: Data{missing[0]:04}{more} is missing in {folder}. '
                            'Copy the folder again, or install the disc to the stick again.')
        parts = [found[index] for index in range(count)]
        for part in parts[:-1]:
            if part.stat().st_size != PART_SIZE:
                raise SvodError(f'The installed game is incomplete: {part.name} in {folder} has {part.stat().st_size} '
                                f'bytes instead of {PART_SIZE}. Copy the folder again.')
        return parts

    def _find_layout(self):
        """(first, volume) for SvodImage: the layout the header names first, kept only when default.xex reads."""
        from .xiso import Xiso
        descriptor = self.header.descriptor
        first = int.from_bytes(descriptor[0x1C:0x1F], 'little') * BLOCK
        # Enhanced GDF: one block with the volume descriptor comes before the data. The others: the descriptor sits at
        # its disc place, 0x10000 bytes in, or is the first thing stored.
        front, shifted, plain = (first - BLOCK, 0), (first, VOLUME_SECTOR * SECTOR), (first, 0)
        order = [front, shifted, plain] if descriptor[0x18] & ENHANCED_GDF else [shifted, plain, front]
        for layout in order:
            image = SvodImage(self.parts, *layout)
            with image:
                image.seek(VOLUME_SECTOR * SECTOR)
                if image.read(len(VOLUME_MAGIC)) != VOLUME_MAGIC:
                    continue
                self._layout = layout
                where = Xiso(self).locate('default.xex')
                if where:
                    image.seek(where[0] * SECTOR)
                    if image.read(4) == b'XEX2':
                        return layout
        raise SvodError(f'The disc inside {self.path.name} could not be read (damaged copy or an unknown layout). '
                        'Install the disc to the stick again.')
