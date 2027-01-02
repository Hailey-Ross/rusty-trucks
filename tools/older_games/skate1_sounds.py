"""The first Skate's menu and score display sounds, as the Splice bank and named records the later games keep.

Here a message of the menus (data/audio/fe.big, settings collection fe_sfx) names a bank and a sample of it. The
messages' names are only in the program (default.xex), which pairs each one with the function that sends it.
"""
import struct
from pathlib import Path

from tools.asset_pipeline import audio_export
from tools.asset_pipeline.audio_formats import name_id, snr_at

from .big import OlderBigArchive

ARCHIVE = 'fe.big'
BANK = audio_export.FE_BANK
MESSAGES, LEVELS = ('Hash_5831CB95F3E90598', 'fe_sfx', 'Hash_B453290E03476D7B'), ('Hash_9446103455BA357D', 'default')
# Bank, the numbers that play from it (0x822AC478), the number of its first entry and its entries' levels.
BANKS = (('FE.abk', range(1, 1000), 1, 'Hash_43749C2175753AE4'),
         ('PAUSE_MENU.abk', range(1000, 2000), 1000, 'Hash_502690DE7E58331C'),
         ('HUD.abk', range(2000, 3000), 2000, 'Hash_07394CD7811ED401'))
START_SCREEN = (0x25, 0x26)  # a held sound's start and stop, from another bank
SHUFFLED = {1004: range(1004, 1009)}  # one number that plays any of these
LOUDEST, NO_SAMPLE = 32767, 0xFFFF
XMA, XAS = 3, 4
# The program: where the names are registered, its two calls, and what a message is sent with.
REGISTER, HANDLER, NAMED, SEND = 0x82441860, 0x829591B8, 0x82974F60, 0x82467740
# The engine's names for what the program sends these messages for: the session marker's menu (0x8234BFA8, 0x8234C018)
# and the options menu.
SAME = {
    'cellphone_activate': 'PlayLeftBumperPopup', 'cellphone_place_marker': 'PlayLeftBumperSet',
    'cellphone_goto_marker': 'PlayLeftBumperGo', 'cellphone_marker_error': 'PlayLeftBumperSelect',
    'core_a_button': 'PlayAcceptSound', 'core_b_button': 'PlayOptionsMenuBack',
    'core_nav_left': 'PlayOptionsOffSound', 'core_nav_right': 'PlayOptionsOnSound',
    'core_music_volume_left': 'PlayMusicDown', 'core_music_volume_right': 'PlayMusicUp',
    'core_sfx_volume_left': 'PlaySFXDown', 'core_sfx_volume_right': 'PlaySFXUp',
    'core_speech_volume_left': 'PlaySpeechDown', 'core_speech_volume_right': 'PlaySpeechUp',
}


def _word(data, at):
    return struct.unpack_from('>I', data, at)[0]


def entries(name, data):
    """The sample of each entry of a bank's one player, None for an empty entry: its bytes and its seconds."""
    if data[:4] != b'ABKC' or struct.unpack_from('>H', data, 10)[0] != 1:
        raise ValueError(f'{name}: not a bank of one module')
    module, sounds = _word(data, 28), _word(data, 32)
    player = _word(data, module + 44) + _word(data, module + 60)
    table, slots = _word(data, player + 4), _word(data, sounds + 8)
    if data[sounds:sounds + 4] != b'S10A':
        raise ValueError(f'{name}: no samples')
    out = []
    for index in range(_word(data, table)):
        slot = struct.unpack_from('>H', data, table + 4 + 12 * index)[0]
        if slot == NO_SAMPLE:
            out.append(None)
            continue
        stream = snr_at(data, sounds + _word(data, sounds + 12 + 4 * slot), (XMA, XAS)) if slot < slots else None
        if stream is None:
            raise ValueError(f'{name}: entry {index} has no sample')
        out.append((data[stream.offset:stream.end], stream.seconds))
    return out


def splice_bank(samples, sounds):
    """A bank of `samples` (bytes, seconds) with one record per entry of `sounds`, each a list of samples to pick one of."""
    records = groups = b''
    for index, members in enumerate(sounds):
        records += struct.pack('>IHBB7f', 0, index, 0, 1, 1, 1, 0, 1, 0, 0, 0)
        groups += struct.pack('>2I2BH', 0, 0, len(members), 0, 0) + b''.join(struct.pack(
            '>H2B9f4B6fI', sample, 0, 0, 1, 1, 1, 0, 0, 0, samples[sample][1], *[0] * 11, 1, 0) for sample in members)
    offsets, at = [], 0
    for data, _ in samples:
        offsets.append(at)
        at += len(data)
    tree = records + groups
    return struct.pack('>4s6I32s', b'SPLC', 3, len(tree), len(sounds), 0, 0, len(samples), BANK.encode()) + tree + \
        struct.pack(f'>{len(offsets)}I', *offsets) + b''.join(data for data, _ in samples)


def message_names(image, base):
    """{message: name}, from the code that registers them."""
    def code(address):
        if not 0 <= address - base <= len(image) - 4:
            raise ValueError('the program has no sound names where they are expected')
        return _word(image, address - base)

    def call(address):
        word = code(address)
        offset = word & 0x3FFFFFC
        return address + (offset - 0x4000000 if offset & 0x2000000 else offset) if word >> 26 == 18 and word & 1 else None

    def message(handler):
        found = None
        for address in range(handler, handler + 32, 4):
            if code(address) >> 16 == 0x3860:
                found = code(address) & 0xFFFF
            if call(address) == SEND:
                return found
        return None

    registers, out, handler, address = {}, {}, None, REGISTER
    while (word := code(address)) != 0x4E800020:
        target, source, low = word >> 21 & 31, word >> 16 & 31, (word & 0xFFFF ^ 0x8000) - 0x8000
        called = call(address)
        if called == HANDLER:
            handler = registers.get(3)
        elif called == NAMED and handler is not None and registers.get(4) is not None:
            start, number = registers[4] - base, message(handler)
            if number is not None and 0 <= start < len(image):
                out[number] = image[start:image.index(b'\0', start)].decode('ascii')
            handler = None
        if called is not None:
            registers = {n: value for n, value in registers.items() if n > 12}
        elif word >> 26 == 15 and not source:
            registers[target] = low << 16 & 0xFFFFFFFF
        elif word >> 26 == 14 and source:
            known = registers.get(source)
            registers[target] = None if known is None else known + low & 0xFFFFFFFF
        elif word >> 26 == 31 and word >> 1 & 0x3FF == 444:
            registers[source] = registers.get(target)
        address += 4
    if not out:
        raise ValueError('the program names no sounds')
    return out


def _values(field, kind):
    if field is None:
        raise ValueError('the menu sounds are missing from the settings')
    return [struct.unpack('>' + kind, bytes.fromhex(''.join(item.split()))) for item in field['array']['items']]


def front_end(read, banks, names):
    """(the Splice bank, audio_export.frontend_sounds()). `read`: skate1_audio.lookup(), `banks`: {file name: bytes},
    `names`: message_names()."""
    samples, sounds, records, levels = [], [], {}, {}
    for name, _, first, field in BANKS:
        if name not in banks:
            continue
        gains = [value for value, in _values(read(*LEVELS, field), 'i')]
        for index, sample in enumerate(entries(name, banks[name])):
            if sample is None:
                continue
            records[first + index] = len(sounds) + 1
            levels[first + index] = min(max(gains[index] if index < len(gains) else LOUDEST, 0), LOUDEST) / LOUDEST
            sounds.append([len(samples)])
            samples.append(sample)
    if not samples:
        raise ValueError('the menu banks are missing')
    for number, picks in SHUFFLED.items():
        if all(pick in records for pick in picks):
            sounds[records[number] - 1] = [records[pick] - 1 for pick in picks]
    # The engine plays nothing for record 0.
    found, out = {}, {}
    for message, number in _values(read(*MESSAGES), '2I'):
        if message in names and number not in START_SCREEN:
            found.setdefault(names[message], number)
    for name, number in (*found.items(), *((ours, found[theirs]) for ours, theirs in SAME.items() if theirs in found)):
        out[f'{name_id(name):016X}'] = {'name': name, 'id': records.get(number, 0), 'level': levels.get(number, 0.0),
                                        'hom': 0, 'moment': 0, 'alt_bus': False}
    return splice_bank(samples, [[0], *sounds]), {'bank': BANK, 'sounds': out}


def load(game_root, read):
    """front_end() from the disc."""
    from .skate1_screens import program
    archive = OlderBigArchive(Path(game_root) / 'data/audio' / ARCHIVE)
    wanted = {name for name, *_ in BANKS}
    banks = {Path(entry.path).name: archive.read(entry) for entry in archive.entries
             if Path(entry.path).name in wanted and entry.stored_size}
    return front_end(read, banks, message_names(*program(Path(game_root) / 'default.xex')))
