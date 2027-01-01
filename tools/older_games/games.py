"""Which Skate game a source is. Later code asks for a `Game` here instead of testing for Skate 3."""
from dataclasses import dataclass
from pathlib import Path


@dataclass(frozen=True)
class Game:
    id: str
    name: str
    title_id: int
    # `data/<id>` of a game's own installs, saves and mods; Skate 3 keeps the folders it always had.
    folder: str


GAMES = (
    Game('skate3', 'Skate 3', 0x454108E6, ''),
    Game('skate2', 'Skate 2', 0x4541087F, 'skate2'),
    Game('skate1', 'Skate', 0x45410813, 'skate1'),
)


def by_title(title_id):
    return next((g for g in GAMES if g.title_id == title_id), None)


def by_id(name):
    return next(g for g in GAMES if g.id == name)


def xex_title(data):
    """The title id in an Xbox 360 executable's header (execution info, optional header 0x00040006)."""
    if data[:4] != b'XEX2':
        return None
    word = lambda at: int.from_bytes(data[at:at + 4], 'big') if at + 4 <= len(data) else 0
    for i in range(min(word(20), 256)):
        if word(24 + i * 8) == 0x00040006:
            return word(word(28 + i * 8) + 12) or None
    return None


def identify(selected):
    """The game of an .iso, a default.xex or an extracted folder; None for anything else."""
    selected = Path(selected)
    if selected.suffix.lower() == '.iso' and selected.is_file():
        from tools.asset_pipeline.xiso import Xiso
        disc = Xiso(selected)
        sector, _ = disc.locate('default.xex')
        with selected.open('rb') as stream:
            stream.seek(disc.base + sector * 2048)
            return by_title(xex_title(stream.read(0x10000)))
    program = selected / 'default.xex' if selected.is_dir() else selected
    if program.name.lower() != 'default.xex' or not program.is_file():
        return None
    with program.open('rb') as stream:
        return by_title(xex_title(stream.read(0x10000)))
