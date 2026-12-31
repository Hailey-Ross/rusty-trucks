"""The disc installed to an Xbox 360 USB stick as a setup source (svod.py, disc_source.py). The packages here are built by
`package()`; none comes from a console."""
import struct
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from tools.asset_pipeline import disc_source, svod
from tools.asset_pipeline.svod import SvodError, SvodImage, SvodPackage
from tools.asset_pipeline.test_xiso import directory
from tools.asset_pipeline.xiso import DIRECTORY, MAGIC, SECTOR, Xiso

NAME = '4B1D0C0A5E7F00112233'
NEEDED = ('default.xex', 'data/big/miscload.big', 'data/big/miscboot.big', 'data/big/db.big',
          'data/content/createacharacter.big')
# Layout name: (enhanced GDF flag, first data block, stored offset of the volume descriptor, sectors added in front).
LAYOUTS = {'enhanced': (0x40, 17, 0, 2), 'shifted': (0, 0, 0x10000, 0), 'plain': (0, 16, 0, 0)}


def place(sector, first_block, added):
    """(part, offset) of a disc sector as Xenia's SvodContainerDevice::BlockToOffset gives it, not svod.py's math."""
    true = sector - first_block * 2 + added
    part, inside = divmod(true, 0x14388)
    return part, inside * 0x800 + (inside // 0x198 + 1) * 0x1000 + 0x1000


def disc(first_file=40):
    """({sector: 2048 bytes}, {path: contents}): a small disc whose db.big is longer than two hash groups."""
    files = {name: b'XEX2' + bytes(range(200)) if name == 'default.xex' else name.encode() * 40 for name in NEEDED}
    files['data/big/db.big'] = b''.join(struct.pack('<I', i) for i in range(450000))
    sectors, at, where = {}, first_file, {}
    for name, data in files.items():
        where[name] = (name.rsplit('/', 1)[-1], at, len(data), 0x80)
        for offset in range(0, len(data), SECTOR):
            sectors[at] = data[offset:offset + SECTOR].ljust(SECTOR, b'\0')
            at += 1
    folder = lambda name, sector: (name, sector, SECTOR, DIRECTORY)  # noqa: E731
    sectors[32] = (MAGIC + struct.pack('<II', 34, SECTOR)).ljust(SECTOR, b'\0')
    sectors[34] = directory([where['default.xex'], folder('data', 35)])
    sectors[35] = directory([folder('big', 36), folder('content', 37)])
    sectors[36] = directory([where[n] for n in NEEDED if '/big/' in n])
    sectors[37] = directory([where['data/content/createacharacter.big']])
    return sectors, files


def header(title=0x454108E6, content=0x4000, svod_type=1, flags=0, first=0, parts=1, name='Skate 3'):
    head = bytearray(0xB000)
    head[:4] = b'CON '
    for offset, value in ((0x340, 0xAD0E), (0x344, content), (0x360, title), (0x39D, parts), (0x3A9, svod_type)):
        head[offset:offset + 4] = value.to_bytes(4, 'big')
    head[0x379] = 0x24
    head[0x379 + 0x18] = flags
    head[0x379 + 0x1C:0x379 + 0x1F] = first.to_bytes(3, 'little')
    text = name.encode('utf-16-be')
    head[0x411:0x411 + len(text)] = text
    return bytes(head)


def package(folder, sectors, layout='enhanced', **fields):
    """Writes `<NAME>` and `<NAME>.data` for the disc `sectors`; hash tables are filled with 0xEE, so a read that lands
    in one shows. Returns the header's path."""
    flags, first, volume, added = LAYOUTS[layout]
    placed = {}
    for sector, data in sectors.items():
        part, offset = place(sector, first, added)
        if sector == 32:
            part, offset = 0, volume + 0x2000
        placed.setdefault(part, {})[offset] = data
    data_folder = folder/(NAME + '.data')
    data_folder.mkdir(parents=True)
    count = max(placed) + 1
    for part in range(count):
        chunks = placed.get(part, {})
        size = svod.PART_SIZE if part < count - 1 else (max(chunks) + 0x1000) & ~0xFFF
        for table in [0, *range(0x1000, size, 0xCD000)]:
            chunks[table] = b'\xEE' * 0x1000
        with (data_folder/f'Data{part:04}').open('wb') as out:
            for offset in sorted(chunks):
                out.seek(offset)
                out.write(chunks[offset])
            out.truncate(size)
    path = folder/NAME
    path.write_bytes(header(flags=flags, first=first, **{'parts': count, **fields}))
    return path


class Temp(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)


class SvodTest(Temp):
    def test_every_layout_round_trips_all_files(self):
        sectors, files = disc()
        for layout in LAYOUTS:
            with self.subTest(layout):
                opened = SvodPackage(package(self.root/layout, sectors, layout))
                out = self.root/layout/'out'
                disc_source.extract(opened, out, lambda _: None)
                found = {p.relative_to(out).as_posix(): p.read_bytes() for p in out.rglob('*') if p.is_file()}
                self.assertEqual(found, files)

    def test_the_image_equals_the_disc_at_any_offset(self):
        sectors, _ = disc()
        whole = b''.join(sectors.get(s, b'\0' * SECTOR) for s in range(max(sectors) + 1))
        for layout in LAYOUTS:
            opened = SvodPackage(package(self.root/layout, sectors, layout))
            with opened.open('rb') as image:
                self.assertEqual(image.read(len(whole)), whole, layout)
                for at in (0, 0xFFFF, 0x10001, 0x10800, 0xDC7FF, 0xDCFFF, 0x1A8FFF, len(whole) - 5):
                    image.seek(at)
                    self.assertEqual(image.read(9000), (whole[at:] + b'\0' * 9000)[:9000][:image.tell() - at])
                    self.assertGreaterEqual(image.tell(), min(at + 9000, len(whole)))

    def test_a_file_across_two_parts(self):
        last = 0x14388 + 34 - 2  # the first sector of Data0001 in the enhanced layout
        xex, big = b'XEX2' + bytes(2044), bytes(range(256)) * 32
        sectors = {32: (MAGIC + struct.pack('<II', 34, SECTOR)).ljust(SECTOR, b'\0'),
                   34: directory([('default.xex', 40, SECTOR, 0x80), ('big', last - 2, len(big), 0x80)]), 40: xex}
        sectors.update({last - 2 + i: big[i * SECTOR:(i + 1) * SECTOR] for i in range(4)})
        opened = SvodPackage(package(self.root, sectors))
        self.assertEqual([p.stat().st_size for p in opened.parts], [0xA290000, 0x3000])
        Xiso(opened).extract(['big'], self.root/'out')
        self.assertEqual((self.root/'out/big').read_bytes(), big)

    def test_problems_are_named(self):
        sectors, _ = disc()
        cases = {'different game: Fight Night': dict(title=0x45410800, name='Fight Night'),
                 'Data0001 and 1 more is missing': dict(parts=3)}
        for index, (message, fields) in enumerate(cases.items()):
            with self.subTest(message), self.assertRaisesRegex(SvodError, message):
                SvodPackage(package(self.root/str(index), sectors, **fields))
        path = package(self.root/'moved', sectors)
        data = path.with_name(NAME + '.data')
        data.rename(self.root/'elsewhere')
        with self.assertRaisesRegex(SvodError, f'folder {NAME}.data is missing'):
            SvodPackage(path)
        data.mkdir()
        with self.assertRaisesRegex(SvodError, 'Data0000'):
            SvodPackage(path)
        (data/'Data0000').write_bytes(b'\0' * 0x20000)
        with self.assertRaisesRegex(SvodError, 'could not be read'):
            SvodPackage(path)

    def test_a_short_part_is_refused_before_anything_is_copied(self):
        path = package(self.root, disc()[0])
        part = path.with_name(NAME + '.data')/'Data0000'
        with part.open('r+b') as out:
            out.truncate(0x100000)
        with self.assertRaisesRegex(SvodError, 'Data0000 is cut short'):
            disc_source.extract(SvodPackage(path), self.root/'out', lambda _: None)
        self.assertFalse((self.root/'out').exists())


class DiscSourceTest(Temp):
    def stick(self, **fields):
        return package(self.root/'Content/0000000000000000/454108E6/00004000', disc()[0], **fields)

    def test_the_stick_any_folder_on_the_way_or_a_part_finds_the_game(self):
        path = self.stick()
        data = path.with_name(NAME + '.data')
        for picked in (path, data, data/'Data0000', *path.parents[:5]):
            self.assertEqual(disc_source.find(picked).path, path, picked)

    def test_other_sources_are_left_to_setup(self):
        (self.root/'default.xex').write_bytes(b'XEX2')
        (self.root/'a.iso').write_bytes(b'')
        for picked in (self.root, self.root/'default.xex', self.root/'a.iso', self.root/'gone'):
            self.assertIsNone(disc_source.find(picked))

    def test_what_is_on_the_stick_is_named(self):
        with self.assertRaisesRegex(SvodError, 'No Skate 3 found'):
            disc_source.find(self.root)
        self.stick(title=0x45410800, name='Fight Night')
        with self.assertRaisesRegex(SvodError, 'not installed.*Fight Night'):
            disc_source.find(self.root)
        addon = self.root/'Content/0000000000000000/454108E6/00000002/PACK'
        addon.parent.mkdir()
        addon.write_bytes(header(content=2, svod_type=0))
        with self.assertRaisesRegex(SvodError, 'Only Skate 3 add-ons'):
            disc_source.find(self.root)
        with self.assertRaisesRegex(SvodError, 'add-on, update or save'):
            disc_source.find(addon)
        (self.root/'other/Xbox360').mkdir(parents=True)
        with self.assertRaisesRegex(SvodError, 'older Xbox 360 storage'):
            disc_source.find(self.root/'other')

    def test_a_header_without_its_file_and_two_installs(self):
        path = self.stick()
        package(path.parent.with_name('00007000'), disc()[0], content=0x7000)
        with self.assertRaisesRegex(SvodError, 'more than once'):
            disc_source.find(self.root)
        path.unlink()
        with self.assertRaisesRegex(SvodError, f'file {NAME} is missing'):
            disc_source.find(path.with_name(NAME + '.data'))

    def run_install(self, picked, **options):
        """disc_source.install with the conversion replaced; returns its calls as (source, files it was given)."""
        calls = []

        def convert(iso, base, game_exe, report, game_root=None, refresh=False, finalize=None):
            calls.append((iso, sorted(p.relative_to(game_root).as_posix() for p in game_root.rglob('*') if p.is_file())))
            if (game_root/'.partial-source').is_file() and options.get('stale'):
                from tools.asset_pipeline.iso_refresh import NeedsFullSource
                raise NeedsFullSource('maps')
            return base/'stage'
        with patch('tools.asset_pipeline.install._install', convert):
            stage = disc_source.install(picked, self.root/'game/data', Path('unused.exe'), lambda _: None,
                                        refresh=options.get('refresh', False), quick=True)
        self.assertEqual(stage, self.root/'game/data/stage')
        self.assertEqual([p.name for p in (self.root/'game').iterdir()], ['data'], 'the copied disc is removed')
        return calls

    def test_setup_gets_the_whole_disc_and_records_the_header_file(self):
        path = self.stick()
        self.assertEqual(self.run_install(self.root/'Content'), [(path, sorted(NEEDED))])

    def test_a_refresh_reads_only_the_checked_files_until_a_group_is_stale(self):
        path = self.stick()
        checked = ('default.xex', 'data/content/createacharacter.big', 'data/big/db.big')
        with patch('tools.asset_pipeline.iso_refresh.CHECKED', checked):
            partial = (path.resolve(), sorted([*checked, '.partial-source']))
            self.assertEqual(self.run_install(path, refresh=True), [partial])
            self.assertEqual(self.run_install(path, refresh=True, stale=True), [partial, (path, sorted(NEEDED))])

    def test_an_iso_and_an_extracted_disc_go_where_they_went_before(self):
        seen = []
        with patch('tools.asset_pipeline.iso_refresh.install', lambda *a, **k: seen.append('quick')), \
                patch('tools.asset_pipeline.customiser_setup.install', lambda *a, **k: seen.append(('whole', k))):
            iso = self.root/'a.iso'
            iso.write_bytes(b'')
            for picked, refresh, quick in ((iso, True, True), (iso, False, True), (iso, True, False),
                                           (self.root/'default.xex', True, True)):
                disc_source.install(picked, self.root, None, None, refresh=refresh, quick=quick)
        self.assertEqual(seen, ['quick', ('whole', {'refresh': False}), ('whole', {'refresh': True}),
                                ('whole', {'refresh': True})])


if __name__ == '__main__':
    unittest.main()
