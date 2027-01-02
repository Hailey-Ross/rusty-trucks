"""The first Skate's sounds: private/audio, in the layout of Skate 3's.

The sample banks, streams, ambience and settings fields are the ones skate2_audio.py reads. This game keeps its Splice
banks, .grain recordings and .ems records in an older layout: those are rewritten to Skate 3's while they are read. Its
per-material tables and the mixer's object numbers are in the disc's program (default.xex, addresses given below).
"""
import array
import contextlib
import io
import json
import shutil
import struct
import sys
import wave
from pathlib import Path
from types import SimpleNamespace

from tools.asset_pipeline import audio_export, install as engine, world_audio
from tools.asset_pipeline.audio_formats import (EMS_RECORD, Grain, SnrStream, ems_emitters, name_id, region_layers,
                                                scan_snr, snr_at, standalone)
from tools.asset_pipeline.optional_content import CONTENT_ERRORS, note

from . import skate1_sounds, skate2_audio as later
from .big import OlderBigArchive
from .skate1_map import DISTRICT, MAP
from .skate2_core import swapped

ARCHIVES = ('pedestrian.big', 'emitters2.big', 'emitters.big', 'rolling.big', 'crowds.big', 'vehicle.big',
            'skateboard.big', 'splicerskateboard.big', 'splicercollision.big')
EMITTERS, GRAINS = ('skate.ems',), 'grains.big'
# The street mixer. MixMapCOMPETITION.mxb is not converted: the engine loads one.
MIXER = 'MixMapSTREET.mxb'
# The disc files convert() opens, besides the world stream.
FILES = tuple(f'data/audio/{name}' for name in (
    'ambience.big', 'ambienceresident.big', GRAINS, MIXER, *ARCHIVES, *EMITTERS))
# Read when the disc has it: without it only the menus are silent.
OPTIONAL = (f'data/audio/{skate1_sounds.ARCHIVE}',)
# Banks the later games do not have: people's steps, loose clothes, the board tumbling on its own.
OWN_BANKS = ('Footsteps.abk', 'Clothflap.abk', 'board_tumbl_slid_bnk.abk')
EMPTY = ('WHEELS_FLIP.abk',)  # no samples in it
WHEELS = 'Whls_spins_'  # the wheel recordings among the .grain files
XMA, XAS, PCM = 3, 4, 2

# The engine plays pops, landings and the board only with a bank of this name; here it is the board's own.
BOARD_BANK, COLLISIONS = 'Skate_Collisions_SkateBoard', later.COLLISIONS

# AudioSurfaceMap: 69 materials, no row for none.
SURFACE_WORDS, MATERIALS = 10, 69
# Single records of the class Skate 2 keeps one record each of in its tuning class.
SURFACES = ('Hash_1D03DAB67062B474', 'default')
BEDS = ('id', 'Hash_4042D2F96C4E4B8C')  # the bed number of a zone: here, later

# Collision sounds. The program's material table (0x830A60C8, 24 bytes each) names the bank and the collection, its
# lookup (0x822A9E10) the field; a material's own number here is its audio material, 69 the board, 70 a truck, 71 and up
# the body. (bank, collection, one range for every material hit, one range for every strength, {field: materials})
COLLISION_CLASS = 'Hash_8F8328E6F8C55F8C'
METAL_RAILS = 'Hash_1C9C52CC0E1CD4CF'
COLLISION_BANKS = (
    ('Skate_Cement', 'Hash_5D01E0FF4F3A217C', False, False, {
        'E72FCF176F40B3D7': (0, 1, 2, 3, 4, 52, 64, 65), '5D01E0FF4F3A217C': (53, 62, 63)}),
    ('Skate_Collisions_Wood', 'Hash_E9F82B0E558F4E89', False, False, {
        '1E5DD15CD3A26F70': (5, 6, 42), '487CB57EE553D1A0': (40, 41), 'A291AEFC72CDA50B': (43, 44),
        '002D442ED88B18F7': (45,)}),
    ('Skate_Collision_Foliage', 'Hash_EA88176FFA352662', True, False, {
        'dirt': (7,), 'grass': (9,), 'F002CCA1F7FD6978': (54,), '947A2EEC879CF0C4': (55,)}),
    ('Skate_Collision_Metal_Rails', METAL_RAILS, False, False, {
        'E1F22E6476477C4B': (10, 11), '5166FA014AEB8B02': (12,), '6F26D58CE706C7A4': (13,), '1219F700E6A97A23': (14,),
        'D4EE24B8805776E5': (15, 17), 'CBBE1BF52F483C56': (16,), '8AD04921666501BE': (18, 20),
        'A4A9CD59D1A2D524': (19, 66, 67, 68), '094AF3355F3A8C81': (21,), '9F54D7161F677F11': (22,),
        'C39543FA86FCBA90': (23,), '2FF9496A64781768': (24,), '0AEAEE90BBD305CA': (25,), '7272BB1150D06316': (26,),
        '6F33DBEB4437B2FA': (27,), '1FE7FE650E9A17EB': (28,), 'AF0C18B208EE0428': (29,), '421497CC9E325462': (30,),
        '40013079CC699413': (31, 34, 35), '65EC1A7393594FB5': (32,), '28D982F053C4F664': (33,),
        '2AB975A3AF89A0D3': (36,), 'B8BFE64262717C53': (37,), 'C5E5BA5ED5028C2B': (38,), 'CFE8EA396B8A69F6': (39,)}),
    ('Skate_Collision_Plastic', 'Hash_2060D5B1AD4AEECF', False, False, {
        'E5615EDEC4FDFC60': (46,), 'DC0812B3C5C1DF89': (47,), 'D770DCEC5AEDD1DD': (48,), '962F9E4CE777EE90': (49,)}),
    ('Skate_Collision_Glass', 'Hash_A180850C6843FB20', False, False, {
        '4CC498927145FA98': (50,), 'DF29F0618431AB7C': (51,)}),
    ('Skate_Collision_Misc', 'Hash_48A96B888309D71D', False, False, {
        'C5C3FCD994414A11': (56, 61), '03745EEB6C08A0B7': (58,)}),
    ('Skate_Collision_Misc', 'Hash_48A96B888309D71D', True, True, {
        '45EF058BC984C7E8': (57,), 'A040D648507ABBDA': (59,), 'EE63147016BB6F27': (60,)}),
    (COLLISIONS, 'default', False, False, {'F512E3A5DFD6C51C': (69,), '27CDE290C32867A9': (70,)}),
    ('Skate_Collisions_bodyfalls', 'default', True, False, {
        'head': (71,), 'torso': (72,), 'AB73644DAB95C51A': (73,), '65AF5100E77A2982': (74,),
        'D2E3F99A952DC96B': (76,), '66153E29A9E4F5F0': (77,), 'B025A0D5D09BAD53': (78,), '7410CAC4852F5168': (81,)}),
    ('Skate_Collisions_bodyfalls', 'default', True, True, {'C54DB3B091215CA0': (79,), 'F2E9CB8F28FAED2D': (80,)}),
)
NAMED = ('dirt', 'grass', 'head', 'torso')  # the fields above the converted settings have a name for
# The engine's numbers for the ones that are no surface, from the order both programs post a body hit in (here
# 0x822E0CF4: per body region its material, cloth and pad). Off the board the engine's board is 113, here it stays 69.
ENGINE_MATERIALS = {69: (95, 113), 70: (96,), 71: (97,), 72: (98,), 73: (99,), 74: (100,), 76: (107,), 77: (108,),
                    78: (109,), 79: (110,), 80: (111,), 81: (112,)}
ENGINE_COUNT, BODY, TORSO = 143, range(71, 83), 72
# Inferred: the table's third flag is the landing flag; it is set on the materials Skate 2's field is set on.
LANDING = (*range(7, 40), *range(46, 50), 54, 55, 66, 67, 68)
# The strengths an impact starts a soft, medium and hard sound at and the one where hard is loudest (one set for every
# material here, read at 0x822E0400 and 0x822E0548), in the engine's order: hard from, hard to, medium from, soft from.
IMPACT_CLASS = 'Hash_6EBA5BCD3E38A98A'
IMPACTS = {
    'board': ('C6418B356234E6AD', 'AD5DF7AC9A395928', '1ACF37168F1FB572', '006F5A2955BAEF92'),
    'torso': ('C78BDDDF1CD5C1E6', 'E449A872806D337B', '0478E9009A6802B9', 'B0572681DEC12F7F'),
    'body': ('50C989C31D197EA3', 'EDED2A96596E39CA', '4E89D3D9ED471875', '36A2C373748B8F3D'),
}
RANGE_IDS = 3000  # with redirects() only: no Skate 3 or Skate 2 id

# Hands and feet on the deck, pushes and scuffs: a number of sounds (and for the hands a first one) per kind.
# Inferred: a range of a bank is used for what Skate 2 uses the same range of the same bank for.
HAND_FIRST, HAND_COUNT, HANDS = 'Hash_B90E1C4F138DE882', 'Hash_7D5CFC7A4CD3A9B1', (1124, 1126, 1125)
TAP_COUNT, TAPS = 'Hash_0DA8504E15477456', (1118, 1119, 1120, 1112, 1113, 1114, 1115, 1116, 1117)
SCUFF_COUNT, SCUFFS = 'Hash_384BCDC232D3EE23', (95, 94)
PUSH = 73  # a push's own sound in the later games; here it is the foot's
# The pushing foot set down and lifted (0x822E02F8): per kind of ground (0x822DF318, AudioSurfaceMap word 5) a bank and a
# number of sounds each, the lifts after the plants.
FOOT_BANKS = ('SKATE_foot_pushes', 'Splice_Smoothconc', 'Splice_woodfoot', 'Splice_dirtfeet', 'Splice_grassfeet')
PLANT_COUNT, LIFT_COUNT = 'Hash_651A76D66C0D2D5E', 'Hash_10028FB689314248'
PLANTS, LIFTS = tuple(range(2100, 2105)), tuple(range(2110, 2115))  # with redirects() only: no Skate 3 or Skate 2 id
NO_BUS = 8  # past the engine's equalizer buses: these sounds go to none here
# The patch of Class_rolling per rolling surface (0x822ED33C); the others have none. 9 is metal.
ROLLING_PATCHES = {7: 1, 8: 2, 9: 4, 10: 10, 11: 12, 12: 11, 13: 9}

# The world painter's words (the program's table at 0x820C4640, 24 bytes each).
ZONES = ('art_gallery', 'finance_downtown', 'finance_downtown_alt', 'finance_riverbay', 'finance_riverbay_alt',
         'finance_waterfront', 'finance_waterfront_alt', 'oldtown_industrial', 'oldtown_industrial_alt',
         'oldtown_waterfront', 'oldtown_waterfront_alt', 'outskirts_1', 'outskirts_1_alt', 'outskirts_2',
         'outskirts_2_alt', 'suburbs_1', 'suburbs_1_alt', 'suburbs_2', 'suburbs_2_alt', 'urbres_main',
         'urbres_main_alt', 'urbres_skids', 'urbres_skids_alt', 'warehouse_clean', 'warehouse_clean_alt',
         'warehouse_ratty', 'warehouse_ratty_alt')
PLACES = ('entertainment', 'entertainment_waterfront', 'finacial', 'financial', 'financial_alley',
          'financial_collisium', 'financial_entertainment', 'financial_library_ext', 'financial_library_int',
          'financial_parkade', 'industrial', 'industrial_waterfront', 'megapark', 'old_town_financial',
          'old_town_waterfront', 'oldtown_indust', 'spillway', 'spillway_waterfront', 'suburb_north', 'suburb_urbres',
          'suburbs', 'suburbs_parkade', 'subway', 'subway_hallway', 'urb_artgal', 'urb_tunnel', 'urbres_north',
          'urbres_oldtown')
REGIONS = {0x31: 'old_town', 0x32: 'urban_res', **dict(enumerate(PLACES, 0x36)), **dict(enumerate(ZONES, 0x52)),
           **{0x6E + n: f'reverb{n:02}' for n in range(1, 25)}}

# The mixer's objects by (slot, number), this game's (factory table, 0x830A5D98) to the engine's: no test object before
# the global ones, and the player's speech no longer among the player's. NOWHERE: no such object in the engine.
NOWHERE = 0x7F
OBJECTS = {(0, 0): NOWHERE, **{(0, n): n - 1 for n in range(1, 10)}, (1, 7): NOWHERE, (1, 8): 7}
# The player physics inputs, by what is written to them (0x822D5E98). 3 and 4 are not in the engine; no record reads them.
PHYSICS = {0: 0, 1: 1, 2: 2, 5: 3, 6: 4, 7: 5, 8: 6, 9: 7, 10: 8, 11: 9, 12: 10, 13: 11, 14: 12, 3: 15, 4: 15}
# Outputs: a collision's level and reverb send (read at 0x822F4110) are 2 and 6 for two surfaces, 4 and 7 with the board,
# 5 and 8 with a truck; the engine has one pair per material category (CATEGORIES). The board's 8 is a pitch there.
UNREAD = 29
OUTPUTS = {(3, 0): {0: 0, 1: 1, 2: 13, 6: 3, 4: 14, 7: 4, 5: 15, 8: 5, 3: UNREAD}, (1, 0): {8: UNREAD}}
CATEGORIES = {69: 1, 70: 2}


def _unpack(code, data, at=0):
    return struct.unpack_from('>' + code, data, at)


def splice_bank(data, name=''):
    """An older Splice bank as the SPLC bank Skate 3 has: every layer is a group of one member."""
    size, records = _unpack('2I', data)
    first, end = 8 + 20 * records, 8 + size
    count = _unpack('I', data, end)[0]
    base = end + 4 + 4 * count
    offsets = _unpack(f'{count}I', data, end + 4)
    tree, member, layers = b'', first, b''
    for index in range(records):
        zero, number, _, groups, gain, pitch = _unpack('IH2B2H', data, 8 + 20 * index)
        if zero or number != index:
            raise ValueError(f'{name}: unexpected Splice record {index}')
        tree += struct.pack('>IHBB7f', 0, index, 0, groups, gain / 32768, pitch / 4096, 0, 1, 0, 0, 0)
        for _ in range(groups):
            sample, _, gain, pitch, delay, pan, _, length, fade_in, fade_out, spread = _unpack('5HbB4H', data, member)
            if member + 24 > end or sample >= count:
                raise ValueError(f'{name}: Splice record {index} leaves the bank')
            layers += struct.pack('>2I2BH', 0, 0, 1, 1, 0) + struct.pack(
                '>H2B9f4B6fI', sample, 0, 0, gain / 16384, pitch / 4096, 1, pan, delay / 1000, 0, length / 1000,
                fade_in / 1000, fade_out / 1000, 0, 0, 0, 0, spread / 32768, _unpack('h', data, member + 20)[0] / 4096,
                0, 0, 0, 1, 0)
            member += 24
    if member != end:
        raise ValueError(f'{name}: the Splice layers end at {member:#x}, not {end:#x}')
    at = base
    for offset in offsets:
        stream = snr_at(data, base + offset, (XMA, XAS))
        if base + offset != at or stream is None:
            raise ValueError(f'{name}: no Splice sample at {base + offset:#x}')
        at = stream.end
    if at != len(data):
        raise ValueError(f'{name}: the Splice samples end at {at:#x}')
    tree += layers
    header = struct.pack('>4s6I32s', b'SPLC', 3, len(tree), records, 0, 0, count, name.encode()[:31])
    return header + tree + data[end + 4:]


def streams(name, data):
    """audio_export._streams(), also for the banks with XAS samples."""
    if data[:4] != b'SPLC':
        found = scan_snr(data)
    else:
        size, count = _unpack('I', data, 8)[0], _unpack('I', data, 24)[0]
        base = 60 + size + 4 * count
        found = [snr_at(data, base + offset, (XMA, XAS)) for offset in _unpack(f'{count}I', data, 60 + size)]
    if not found or None in found:
        raise ValueError(f'{name} contains no decodable streams')
    return found


def pcm_stream(samples, rate):
    """Mono big-endian PCM16 as one SNR stream of one block."""
    count = len(samples) // 2
    return struct.pack('>4I', PCM << 24 | rate, count, 0x80000000 | len(samples) + 8, count) + samples


def joined(chunks, step):
    """The recording of decoded `chunks`, each `step` samples after the last. Inferred: where one is a sample short, the
    missing sample is halfway between its neighbors."""
    out = array.array('h')
    for index, chunk in enumerate(chunks):
        short = index * step - len(out)
        if not 0 <= short <= 1:
            raise ValueError(f'grain chunk {index} starts {short} samples after the one before it ends')
        if short:
            out.append((out[-1] + chunk[0]) // 2)
        out.extend(chunk)
    return out


def _samples(path):
    with wave.open(str(path)) as reader:
        if (reader.getsampwidth(), reader.getnchannels()) != (2, 1):
            raise ValueError(f'{path.name}: expected mono PCM16')
        samples = array.array('h', reader.readframes(reader.getnframes()))
    if sys.byteorder == 'big':
        samples.byteswap()
    return samples


def grain_chunks(name, data):
    """(duration, [SnrStream]) of an older .grain file: a stream per tenth of a second."""
    seconds, duration, count, start = _unpack('2f2I', data)
    if start != 0x1C or abs(seconds - 0.1) > 1e-6:
        raise ValueError(f'{name}: unexpected grain header')
    base, at, out = 16 + 4 * count, 16 + 4 * count, []
    for offset in _unpack(f'{count}I', data, 16):
        stream = snr_at(data, base + offset)
        if base + offset != at or stream is None:
            raise ValueError(f'{name}: no grain chunk at {base + offset:#x}')
        out.append(stream)
        at = stream.end
    if not out or at != len(data) or len({(s.sample_rate, s.channels) for s in out}) != 1:
        raise ValueError(f'{name}: the grain chunks do not fill the file')
    return duration, out


def grains(path, work, decoder, log):
    """{file name: (duration, stream)} of the disc's .grain files, each one recording again."""
    archive, out = OlderBigArchive(path), {}
    for entry in archive.entries:
        name, data = Path(entry.path).name, archive.read(entry)
        duration, found = grain_chunks(name, data)
        folder = Path(work) / Path(name).stem
        folder.mkdir(parents=True)
        files = [f'{index:04}.snr' for index in range(len(found))]
        for file, stream in zip(files, found):
            (folder / file).write_bytes(standalone(data, stream))
        audio_export._decode(decoder, folder, files, log)
        rate = found[0].sample_rate
        samples = joined([_samples(folder / f'{file}.wav') for file in files], round(rate / 10))
        shutil.rmtree(folder)
        if sys.byteorder == 'little':
            samples.byteswap()
        out[name] = duration, pcm_stream(samples.tobytes(), rate)
    return out


def grain_file(duration, stream):
    """A .grain file in Skate 3's layout. The seek table has no entries: the engine plays the decoded recording."""
    return struct.pack('>IfII', 16, duration, 0x00100000, 0) + stream


def grain(data):
    """audio_formats.grain() for grain_file()."""
    start, duration = _unpack('If', data)
    stream = snr_at(data, start, (PCM,))
    if stream is None or abs(stream.seconds - duration) > 0.01:
        raise ValueError('the grain chunks do not add up to the stored duration')
    return Grain(duration, stream)


def first_stream(data):
    """audio_export's scan_snr() for the wheel recordings, the only ones left to it."""
    return [stream for stream in [snr_at(data, 0, (PCM,))] if stream]


class Files(later.Files):
    """The split archives as one, Splice banks in Skate 3's layout, and `made` ({name: bytes}) beside them."""

    def __init__(self, root, loose=(), archives=(), made=None):
        super().__init__(root, loose, archives)
        self.made = {}
        self.entries = [self._named(entry) for entry in self.entries if Path(entry.path).name not in EMPTY]
        self.names = {big: [self._name(name) for name in names if name not in EMPTY] for big, names in self.names.items()}
        for name, data in (made or {}).items():
            entry = SimpleNamespace(path=name)
            self.entries.append(entry)
            self.made[id(entry)] = data

    @staticmethod
    def _name(name):
        return f'{COLLISIONS}.bnk' if name == f'{BOARD_BANK}.bnk' else name

    def _named(self, entry):
        name = self._name(Path(entry.path).name)
        if name == Path(entry.path).name:
            return entry
        alias = SimpleNamespace(path=name)
        self.owners[id(alias)] = SimpleNamespace(read=lambda _, owner=self.owners[id(entry)]: owner.read(entry))
        return alias

    def read(self, entry):
        if id(entry) in self.made:
            return self.made[id(entry)]
        data = super().read(entry)
        return splice_bank(data, Path(entry.path).stem) if entry.path.lower().endswith('.bnk') else data


def archives(recordings, made=None):
    """What stands in for BigArchive in audio_export. `recordings`: grains(), `made`: more files of audiofiles.big."""
    def archive(path):
        path = Path(path)
        if path.name == 'audiofiles.big':
            return Files(path.parent, EMITTERS, ARCHIVES, made)
        if path.name == 'wheels.big':
            return Files(path.parent, made={Path(name).stem + '.snr': stream for name, (_, stream) in recordings.items()
                                            if name.startswith(WHEELS)})
        if path.name == GRAINS:
            return Files(path.parent, made={name: grain_file(*found) for name, found in recordings.items()
                                            if not name.startswith(WHEELS)})
        return OlderBigArchive(path)
    return archive


def emitter_records(data):
    """audio_formats.ems_emitters(): this game's records have no flags word and no gains (read as 1, not applied); an
    unused word, the same in every record, stands before the sound's id."""
    count, size = _unpack('I', data)[0], EMS_RECORD.size - 16
    if len(data) != 4 + count * size:
        raise ValueError(f'.ems: {count} records do not fill {len(data)} bytes')
    gains = struct.pack('>4f', 1, 1, 1, 1)
    return ems_emitters(data[:4] + b''.join(
        data[at:at + 4] + bytes(4) + data[at + 4:at + 44] + data[at + 48:at + size] + gains
        for at in range(4, len(data), size)))


def later_kinds(emitters):
    """This game counts eVolumeType from 0 (loops, .., music zones, echo zones), the later games from 1."""
    for record in (record for records in emitters.values() for record in records):
        if 'kind' in record:
            record['kind'] += 1
    return emitters


def settings_as_later(collections):
    """The collections with the surface map and the zones' bed numbers where the exporter looks for them."""
    out = []
    for record in collections:
        here, there = BEDS
        if record['class'] == audio_export.ZONE_CLASS and here in record['fields']:
            record = {**record, 'fields': {**record['fields'], there: record['fields'][here]}}
        out.append(record)
        if (record['class'], record['key']) == SURFACES:
            out.append({**record, 'class': audio_export.SURFACE_MAP[0], 'key': audio_export.SURFACE_MAP[1]})
    return out


def lookup(collections):
    """(read(class, key, field) following parents, {class: {key: record}})."""
    by_class = {}
    for record in collections:
        by_class.setdefault(record['class'], {})[record['key']] = record

    def read(cls, key, field):
        records, seen = by_class.get(cls, {}), 0
        while key in records and seen < 32:
            if field in records[key]['fields']:
                return records[key]['fields'][field]
            key, seen = records[key].get('parent', ''), seen + 1
        return None
    return read, by_class


def widened(rows):
    """A table by surface up to the engine's count. Inferred: nothing and the numbers this game lacks are its first
    surface (Skate 2's row for nothing has the same rolling sound)."""
    if len(rows) != MATERIALS:
        raise ValueError(f'the first Skate has {MATERIALS} sound surfaces, this disc {len(rows)}')
    return rows + [rows[0]] * (later.SURFACES - MATERIALS)


def ranges(words, one_class, one_strength):
    """[first, count] of a collision record in the engine's order: hard, then soft and medium each against class 0, 1, 2.
    Here (0x822A99F8) a soft and a medium count per class and the hard one follow each other; 0 is no sound."""
    first, *counts = words[:8]
    spans = [[first + sum(counts[:i]), count] for i, count in enumerate(counts)]

    def span(cls, strength):
        return spans[6 if strength == 2 and not one_strength else
                     2 * (0 if one_class else cls) + (0 if one_strength else strength)]
    return [span(0, 2), *(span(cls, strength) for strength in (0, 1) for cls in range(3))]


def impact_bands(read):
    out = {}
    for name, fields in IMPACTS.items():
        found = [read(IMPACT_CLASS, 'default', 'Hash_' + field) for field in fields]
        if None in found:
            raise ValueError('the impact strengths are missing from the settings')
        out[name] = [audio_export._exact(field) for field in found]
    return out


def collision_materials(read, by_class):
    """(the engine's material rows, the redirects their sounds need)."""
    rows, sounds = [{'kind': -1, 'missing': True} for _ in range(ENGINE_COUNT)], []
    bands = impact_bands(read)
    windows = {name_id(key) if not key.startswith('Hash_') else int(key[5:], 16): key
               for key in by_class.get(audio_export.WINDOW_CLASS, {})}
    for bank, collection, one_class, one_strength, fields in COLLISION_BANKS:
        for field, materials in fields.items():
            value = read(COLLISION_CLASS, collection, field if field in NAMED else 'Hash_' + field)
            if value is None:
                raise ValueError(f'collision material {materials[0]} is missing from the settings')
            data = bytes.fromhex(''.join(value['data'].split()))
            if len(data) != 64:
                raise ValueError(f'collision material {materials[0]} has {len(data)} bytes, not 64')
            words = _unpack('16i', data)
            spans, key = ranges(words, one_class, one_strength), windows.get(_unpack('Q', data, 48)[0])
            if key is None:
                raise ValueError(f'collision material {materials[0]} names unknown levels')
            levels = [audio_export._words(level)[0] if (level := read(audio_export.WINDOW_CLASS, key, name)) else 0
                      for name in (*audio_export.WINDOW_FIELDS, *audio_export.WINDOW_FIELDS_2)]
            # Without a hard range (0x822AA300) a hard impact plays the medium one at its loudest. The engine posts a
            # medium sound after every hard one, at the hard level times `scale`: used for that, else off.
            hard = spans[0][1] > 0 and not one_strength
            if not hard:
                spans[0] = [0, 0]
                levels[8:10] = [levels[1]] * 2
            for material in materials:
                base = RANGE_IDS + 7 * material
                sounds += [[COLLISIONS, base + i, bank, *(span if span[1] else (0, 0))] for i, span in enumerate(spans)]
                row = {'kind': 0, 'ids': [base + i if span[1] else -1 for i, span in enumerate(spans)],
                       'gain': max(0, min(words[8], 32767)), 'pitch': words[9], 'pitch_flag': False,
                       'category': CATEGORIES.get(material, 0), 'landing': material in LANDING, 'footsteps': False,
                       'windows': levels, 'scale': 0.0 if hard else 1.0,
                       'bands': bands['torso' if material == TORSO else 'body' if material in BODY else 'board']}
                for number in ENGINE_MATERIALS.get(material, (material,)):
                    rows[number] = row
    return rows, sounds


def posters(read, by_class):
    """audio_export's poster values; the foot taps' are with the wheels' here."""
    def found(cls, key, field):
        value = read(cls, key, field)
        return read(audio_export.WHEEL_CLASS, 'default', field) if value is None and cls == later.FOOT_CLASS else value
    out = audio_export.collision_tuning(found, by_class)['posters']
    if 'landing_board' in out:
        out['landing_board'] = ENGINE_MATERIALS.get(out['landing_board'], (out['landing_board'],))[0]
    return out


def contact_redirects(fields, contacts):
    """later.redirects() with this game's hands, taps, pushes and scuffs. It has no walking."""
    def values(name):
        return audio_export._exact(fields[name]) if name in fields else []

    def in_order(counts):
        return [[sum(counts[:i]), count] for i, count in enumerate(counts)]
    out = []
    for name, numbers in later.CONTACT_IDS.items():
        if name in contacts:
            out += [[COLLISIONS, number, contacts[name]['bank'], *span]
                    for number, span in zip(numbers, contacts[name]['ranges'])]
    out += [[COLLISIONS, number, 'Splice_hands', *span]
            for number, span in zip(HANDS, zip(values(HAND_FIRST), values(HAND_COUNT)))]
    out += [[COLLISIONS, number, 'SK8_Foot_Catch', *span] for number, span in zip(TAPS, in_order(values(TAP_COUNT)))]
    out += [[later.FOLEY, number, 'Foot_Scrapes', *span] for number, span in zip(SCUFFS, in_order(values(SCUFF_COUNT)))]
    for numbers, name, before in ((PLANTS, PLANT_COUNT, None), (LIFTS, LIFT_COUNT, PLANT_COUNT)):
        firsts = values(before) if before else [0] * len(numbers)
        out += [[later.FOLEY, number, bank, first, count]
                for number, bank, first, count in zip(numbers, FOOT_BANKS, firsts, values(name))]
    out.append([later.FOLEY, PUSH, later.FOLEY, 0, 0])
    # The other numbers the engine asks for have no sound here (a number past a bank's end would play its last one).
    asked = {(row[0], row[1]) for row in out}
    numbers = {*later.SAME_SOUNDS, *later.SILENT[COLLISIONS], *(n for ids in later.CONTACT_IDS.values() for n in ids),
               *HANDS, *TAPS}
    out += [[COLLISIONS, number, COLLISIONS, 0, 0] for number in sorted(numbers) if (COLLISIONS, number) not in asked]
    return out + [[later.METAL, number, later.METAL, 0, 0] for number in later.SILENT[later.METAL]]


def player_tuning(read):
    def tuning(collections):
        out = read(collections)
        # Without words 12 and up the engine sends the contact sounds to no equalizer bus; zeros would name bus 0.
        out['surface_table'] = widened([row[:SURFACE_WORDS] for row in out['surface_table']])
        out['grind'] = later.grind_levels(later.default_record(collections, audio_export.GRIND_CLASS))
        value, by_class = lookup(collections)
        materials, sounds = collision_materials(value, by_class)
        wheels = later.default_record(collections, audio_export.WHEEL_CLASS)
        contacts = later.contact_sounds(wheels)
        out['collision'] = {'materials': materials, 'posters': {
            **posters(value, by_class), **{f'{name}_gain': found['gain'] for name, found in contacts.items()},
            'plant_ids': [*PLANTS], 'lift_ids': [*LIFTS], 'plant_eq': NO_BUS}}
        out['landing_materials'] = [m for m, row in enumerate(materials) if row.get('landing')]
        out['splice_redirects'] = contact_redirects(wheels, contacts) + sounds
        out['step_ids'] = later.step_ids()  # no redirect: silent
        out['rolling_patches'] = ROLLING_PATCHES
        return out
    return tuning


def grain_tuning(read):
    def tuning(collections):
        out = read(collections)
        out['surface_map'] = widened(out['surface_map'])
        return out
    return tuning


def mixer(data):
    """A mixer file with the engine's object, input and output numbers."""
    out = bytearray(data)

    def word(at):
        return _unpack('I', data, at)[0]

    def key(at):
        value = word(at)
        kind, slot, number = value >> 29, value >> 16 & 0xFF, value >> 4 & 0x7F
        if kind == 2 and (slot, number) in OBJECTS:
            value = value & ~0x7F0 | OBJECTS[slot, number] << 4
        elif kind == 3 and (slot, number) == (1, 0):
            value = value & ~0xF | PHYSICS.get(value & 0xF, 15)
        struct.pack_into('>I', out, at, value)

    def records(start):
        return start + 16, _unpack('i', data, start)[0]

    for slot in range(word(4)):
        section = word(word(8) + 4 * slot)
        if section >> 31:
            continue
        products, _, sums, outputs, lists, envelopes = (
            None if offset < 0 else section + offset for offset in _unpack('6i', data, section + 4))
        for start, head, shift, mask, keys in ((products, 2, 4, 0x1F, (0,)), (sums, 2, 0, 0xFF, ()),
                                               (outputs, 3, 0, 0xFF, (8,)), (envelopes, 6, 4, 0xF, (8,))):
            if start is None:
                continue
            at, count = records(start)
            for _ in range(count):
                references = word(at + shift) >> 16 & mask
                for offset in (*keys, *(4 * (head + n) for n in range(references))):
                    key(at + offset)
                if start == outputs and lists is not None:
                    owner = word(at + 8)
                    numbers = OUTPUTS.get((owner >> 16 & 0xFF, owner >> 4 & 0x7F), {})
                    for n in range(word(lists) & 0x1F):
                        value = word(lists + 4 + 4 * n)
                        number = numbers.get(value >> 26 & 0x1F, value >> 26 & 0x1F)
                        struct.pack_into('>I', out, lists + 4 + 4 * n, value & ~(0x1F << 26) | number << 26)
                    lists += 4 + 4 * (word(lists) & 0x1F)
                at += 4 * (head + references)
    return bytes(out)


def mixmap_file(root, output):
    name = audio_export.MIXMAP_FILE
    (Path(output) / 'aems').mkdir(parents=True, exist_ok=True)
    (Path(output) / 'aems' / name).write_bytes(mixer((Path(root) / MIXER).read_bytes()))
    return f'aems/{name}'


def regions(game_root, known):
    """{map: {layer: tiles}} as audio_export.regions(). `known`: the ids with a settings row, by layer."""
    path = str(later.TOOLS / 'vendor/university/tools/vanilla_map_extraction/tools')
    if path not in sys.path:
        sys.path.insert(0, path)
    from .skate1_streams import load
    layers = {}
    with swapped(later, 'REGIONS', REGIONS):
        for asset in load(Path(game_root) / 'data/content/world/stream', DISTRICT)[0]:
            for tile in filter(None, (later.region_tile(layer, known) for layer in region_layers(asset.data))):
                layers.setdefault(tile[0], []).append(tile[1])
    return {MAP: layers}


def front_end(game_root, collections, report):
    """(the bank's file by name, audio_export.frontend_sounds()); nothing, with a line in the report, without them."""
    try:
        bank, sounds = skate1_sounds.load(game_root, lookup(collections)[0])
    except CONTENT_ERRORS as error:
        report(f'The menus have no sounds: {error}')
        return {}, {}
    return {f'{skate1_sounds.BANK}.bnk': bank}, sounds


@contextlib.contextmanager
def skate1_sources(game_root, collections, recordings, report=print):
    """audio_export and world_audio reading the first Skate's disc. Yields the names of the Skate 3 banks it lacks."""
    menus, menu_sounds = front_end(game_root, collections, report)
    archive, collections = archives(recordings, menus), settings_as_later(collections)
    files = archive(Path(game_root) / 'data/audio/audiofiles.big')
    there = {Path(e.path).name for e in files.entries}
    extra = [name for big in later.WHOLE for name in files.names[big] if name.lower().endswith(('.abk', '.bnk'))]
    banks = tuple(dict.fromkeys([b for b in audio_export.BANKS if b in there] + extra +
                                [b for b in OWN_BANKS if b in there]))
    props = world_audio.prop_banks

    def prop_banks(rows):
        return tuple({name for name in names if name in there} for names in props(rows))

    known = {layer: set(audio_export._resolved(collections, cls, {})) for layer, cls in later.REGION_CLASSES.items()}
    lacking = [b for b in (*audio_export.BANKS, *audio_export.AEMS_EXTRA_BANKS, *world_audio.WORLD_BANKS,
                           *sorted(set().union(*props(collections)))) if b not in there]
    with contextlib.ExitStack() as stack:
        for target, name, value in (
                (audio_export, 'BigArchive', archive), (audio_export, 'BANKS', banks),
                (audio_export, 'CROSSFADE_BANKS', tuple(b for b in (later.CROSSFADES,) if b in there)),
                (audio_export, 'SOUND_EMITTERS', tuple(Path(name).stem for name in EMITTERS)),
                (audio_export, '_collections', lambda *_: (collections, list(REGIONS.values()))),
                (audio_export, '_streams', streams), (audio_export, 'scan_snr', first_stream),
                (audio_export, 'grain', grain), (audio_export, 'ems_emitters', emitter_records),
                (audio_export, 'mixmap_file', mixmap_file),
                (audio_export, 'regions', lambda *_: regions(game_root, known)),
                (audio_export, 'player_tuning', player_tuning(audio_export.player_tuning)),
                (audio_export, 'grain_tuning', grain_tuning(audio_export.grain_tuning)),
                (audio_export, 'frontend_sounds', lambda *_: menu_sounds),
                (audio_export, 'music_playlists', later.playlists(audio_export.music_playlists)),
                # Not converted yet: the challenge stings. The speech follows in convert().
                (audio_export, 'stingers', lambda *_: {}),
                (world_audio, 'speech_archive', lambda root, name: Path(root) / 'not-converted' / name),
                (world_audio, 'WORLD_BANKS', tuple(b for b in world_audio.WORLD_BANKS if b in there)),
                (world_audio, 'prop_banks', prop_banks)):
            stack.enter_context(swapped(target, name, value))
        yield lacking


def without_samples(folder):
    """Cuts the .grain files to what the engine reads of them; the recordings are the .wav files beside them."""
    for path in sorted(Path(folder).glob('*.grain')):
        data = path.read_bytes()
        path.write_bytes(data[:_unpack('I', data)[0] + 16])


def convert(game_root, assets, work, report=print, tools=None):
    """As skate2_audio.convert(): writes assets/private/audio from the disc and stock/skater-collections.json."""
    game_root, private, work = Path(game_root).resolve(), Path(assets).resolve() / 'private', Path(work).resolve()
    unavailable, log = private / 'audio-availability.json', io.StringIO()
    chunks = work / 'grain-chunks'
    report('Preparing game audio')
    try:
        try:
            decoder = engine.dependency(Path(tools or work / 'tools'), 'vgmstream-cli', audio_export.VGMSTREAM_URL,
                                        audio_export.VGMSTREAM_SHA, report)
        except OSError as error:
            raise RuntimeError(f'Could not download the audio decoder: {error}') from error
        settings = json.loads((private / 'stock/skater-collections.json').read_text(encoding='utf-8'))['collections']
        shutil.rmtree(chunks, ignore_errors=True)
        recordings = grains(game_root / 'data/audio' / GRAINS, chunks, decoder, log)
        with skate1_sources(game_root, settings, recordings, report) as lacking:
            manifest = audio_export.convert(game_root, private, work / 'audio', decoder, report, log)
        without_samples(private / 'audio/grains')
        later_kinds(manifest.get('emitters', {}))
        from . import skate1_speech
        skate1_speech.add(game_root, private / 'audio', work / 'audio/speech', decoder, settings, manifest, report, log)
        manifest['mod_maps'] = {MAP: {'ems': [Path(name).stem for name in EMITTERS]}}
        (private / 'audio/audio_manifest.json').write_text(json.dumps(manifest, indent=1), encoding='utf-8')
    except CONTENT_ERRORS as error:
        shutil.rmtree(private / 'audio', ignore_errors=True)
        note(unavailable, 'Game audio', error, report=report)
        return None
    finally:
        for folder in (chunks, work / 'audio'):
            shutil.rmtree(folder, ignore_errors=True)
    unavailable.unlink(missing_ok=True)
    if lacking:
        report('Sounds only Skate 3 has: ' + ', '.join(lacking))
    return manifest
