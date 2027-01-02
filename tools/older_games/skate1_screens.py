"""The first Skate's front-end movies, scoring HUD and session marker, in the layout of Skate 3's.

The movies are in data/fe/screens.big, the fonts in data/big/miscboot.big, the text in data/big/<language>.big. The
movie formats are Skate 3's, so the exporters in tools/ do that work, as in skate2_screens.py. The fonts (.gfn) are
decoded here the way the program does it, and the program (default.xex) has the table of their sizes. The text is keyed
by a hash of its label: a label is known when something on the disc names it.
"""
import contextlib
import json
import re
import shutil
import struct
import tempfile
from pathlib import Path

import numpy as np

from tools.asset_pipeline.optional_content import CONTENT_ERRORS, note

from . import skate2_screens as skate2
from .big import OlderBigArchive, open_big
from .skate2_core import swapped

PROGRAM, SETTINGS = 'default.xex', 'data/db/skater.bin'
SCREENS, FONTS = 'data/fe/screens.big', 'data/big/miscboot.big'
# The disc files convert() opens.
FILES = (PROGRAM, SCREENS, FONTS, SETTINGS, 'data/big/english.big')
ARCHIVES = ('fe/screens.big', 'big/miscboot.big')
CREDITS = 'big/miscboot.big', 'data/fe/credits/credits.txt'
IMAGES = ('data/fe/source/images/',)
ICONS = ('data/maps/minimap',)
SCREEN = 'data/fe/source/screens/'
LEFT_OUT = re.compile(r'data/fe/source/(images/(?!trick_gestures|challenge_icons)|screens/magazines/|.*ps3)', re.I)
# Skate 3's file name of each HUD movie the engine can play.
HUD = ((f'{SCREEN}hudComponents/trickdisplay', 'trickdisplay.json'), (f'{SCREEN}hudComponents/timerhud', 'timerhud.json'),
       (f'{SCREEN}hudComponents/objectivehud', 'objectivehud.json'), (f'{SCREEN}hud/hudobjective', 'hudobjective.json'),
       (f'{SCREEN}hudComponents/centralhud', 'hudcentral.json'))
# Screens the pause menu starts from; the exporter adds every other movie on the disc after them.
ROOTS = ('source/screens/main', 'source/screens/core', 'source/helper/screenmanager',
         'source/helper/screentransitionmanager', 'source/screens/options/pause_options',
         'source/screens/main/main_options', 'source/screens/popup/sk8popup')

# The published Xbox 360 key that opens the key of a program file.
RETAIL_KEY = bytes.fromhex('20b185a59d28fdc340583fbb0896bf91')
FILE_FORMAT, IMAGE_BASE = 0x3FF, 0x10201


def substitution():
    """The AES substitution table."""
    box, p, q = [0x63] * 256, 1, 1
    for _ in range(255):
        p = (p ^ p << 1 ^ (0x11B if p & 0x80 else 0)) & 0xFF
        for shift in (1, 2, 4):
            q ^= q << shift & 0xFF
        q ^= 9 if q & 0x80 else 0
        turned = q * 0x101
        box[p] = (q ^ turned >> 7 ^ turned >> 6 ^ turned >> 5 ^ turned >> 4) & 0xFF ^ 0x63
    return box


def round_keys(key, box):
    words, rcon = [list(key[i:i + 4]) for i in range(0, 16, 4)], 1
    for i in range(4, 44):
        word = list(words[-1])
        if i % 4 == 0:
            word = [box[b] for b in word[1:] + word[:1]]
            word[0] ^= rcon
            rcon = (rcon << 1 ^ (0x11B if rcon & 0x80 else 0)) & 0xFF
        words.append([a ^ b for a, b in zip(words[i - 4], word)])
    return np.array(words, np.uint8).reshape(11, 16)


def aes_decrypt(key, data):
    """AES-128 CBC with a zero start vector."""
    box = substitution()
    inverse = np.zeros(256, np.uint8)
    inverse[box] = np.arange(256, dtype=np.uint8)
    keys = round_keys(key, box)

    def times(n):
        out, value = np.zeros(256, np.uint16), np.arange(256, dtype=np.uint16)
        while n:
            if n & 1:
                out ^= value
            value = (value << 1) ^ np.where(value & 0x80, 0x11B, 0).astype(np.uint16)
            n >>= 1
        return out.astype(np.uint8)
    nine, eleven, thirteen, fourteen = map(times, (9, 11, 13, 14))
    order = [(i - 4 * (i % 4)) % 16 for i in range(16)]
    blocks = np.frombuffer(data, np.uint8).reshape(-1, 16)
    state = blocks ^ keys[10]
    for turn in range(9, -1, -1):
        state = inverse[state[:, order]] ^ keys[turn]
        if turn:
            a = state.reshape(-1, 4, 4)
            b, c, d = (np.roll(a, -n, axis=2) for n in (1, 2, 3))
            state = (fourteen[a] ^ eleven[b] ^ thirteen[c] ^ nine[d]).reshape(-1, 16)
    state[1:] ^= blocks[:-1]
    return state.tobytes()


def prefix_table(lengths):
    """16 bit prefix -> symbol * 32 + code length."""
    table = []
    for length, symbol in sorted((n, s) for s, n in enumerate(lengths) if n):
        table += [symbol << 5 | length] * (1 << 16 - length)
    if len(table) not in (0, 1 << 16):
        raise ValueError('LZX: bad code lengths')
    return table


def lzx(data, window, size):
    """LZX as XEX files use it: one stream, 32 KB frames, no call translation. After lzxd.c of libmspack,
    (C) 2003-2023 Stuart Caie, LGPL 2.1 (docs/licenses/libmspack-LGPL-2.1.txt)."""
    data += bytes(-len(data) % 2 + 64)
    words = np.frombuffer(data, '<u2').astype('>u2').tobytes()   # first bit first
    at = acc = left = 0   # `at`: bytes of `words` in `acc`, whose lowest `left` bits are still to be read

    def read(count):
        nonlocal at, acc, left
        if left < count:
            acc = (acc & (1 << left) - 1) << 64 | int.from_bytes(words[at:at + 8].ljust(8, b'\0'), 'big')
            at += 8
            left += 64
        left -= count
        return acc >> left & (1 << count) - 1

    def symbol(table):
        entry = table[read(16)]
        nonlocal left
        left += 16 - (entry & 31)
        return entry >> 5

    def read_lengths(lengths, first, last):
        pre, x = prefix_table([read(4) for _ in range(20)]), first
        while x < last:
            code = symbol(pre)
            if code in (17, 18):
                run, value = (read(4) + 4, 0) if code == 17 else (read(5) + 20, 0)
            elif code == 19:
                run = read(1) + 4
                value = (lengths[x] - symbol(pre)) % 17
            else:
                run, value = 1, (lengths[x] - code) % 17
            if x + run > last:
                raise ValueError('LZX: code lengths overflow')
            lengths[x:x + run] = [value] * run
            x += run

    slots = {20: 42, 21: 50}.get(window.bit_length() - 1, (window.bit_length() - 1) * 2)
    extra = [0, 0, *(min(i // 2 - 1, 17) for i in range(2, 51))]
    base = [sum(1 << n for n in extra[:i]) - 2 for i in range(51)]
    main, long, out = [0] * (256 + slots * 8), [0] * 249, bytearray()
    main_symbols = long_symbols = aligned = ()
    recent = [1, 1, 1]
    kind = rest = length = 0
    if read(1):
        raise ValueError('LZX: call translation is not supported')
    while len(out) < size:
        frame = min(len(out) + 32768, size)
        while len(out) < frame:
            if not rest:
                if kind == 3 and length & 1:
                    at += 1
                kind, length = read(3), read(24)
                rest = length
                if kind in (1, 2):
                    if kind == 2:
                        aligned = prefix_table([read(3) for _ in range(8)])
                    read_lengths(main, 0, 256)
                    read_lengths(main, 256, len(main))
                    main_symbols = prefix_table(main)
                    read_lengths(long, 0, 249)
                    long_symbols = prefix_table(long)
                elif kind == 3:
                    start = ((at * 8 - left) // 16 + 1) * 2
                    recent = list(struct.unpack_from('<3I', data, start))
                    at, acc, left = start + 12, 0, 0
                if kind not in (1, 2, 3) or not rest:
                    raise ValueError('LZX: bad block')
            target = min(len(out) + rest, frame)
            begin = len(out)
            if kind == 3:
                start = at - left // 8
                out += data[start:start + target - begin]
                at, acc, left = start + target - begin, 0, 0
                rest -= target - begin
                continue
            while len(out) < target:
                if left < 16:
                    acc = (acc & (1 << left) - 1) << 64 | int.from_bytes(words[at:at + 8].ljust(8, b'\0'), 'big')
                    at += 8
                    left += 64
                entry = main_symbols[acc >> left - 16 & 0xFFFF]
                left -= entry & 31
                code = entry >> 5
                if code < 256:
                    out.append(code)
                    continue
                code -= 256
                count, slot = (code & 7) + 2, code >> 3
                if count == 9:
                    count += symbol(long_symbols)
                if slot > 2:
                    bits = extra[slot]
                    if kind == 2 and bits >= 3:
                        offset = base[slot] + (read(bits - 3) << 3)
                        offset += symbol(aligned)
                    else:
                        offset = base[slot] + read(bits)
                    recent = [offset, recent[0], recent[1]]
                else:
                    recent[0], recent[slot] = recent[slot], recent[0]
                    offset = recent[0]
                start = len(out) - offset
                if start < 0 or not offset:
                    raise ValueError('LZX: a match before the start')
                if offset >= count:
                    out += out[start:start + count]
                else:
                    out += (out[start:] * (count // offset + 1))[:count]
            rest -= len(out) - begin
        if kind != 3:
            read((left - at * 8) % 16)
    return bytes(out)


def program(path):
    """The bytes of a XEX2 program as the console loads them, and the address of the first one."""
    data = Path(path).read_bytes()

    def word(offset):
        return struct.unpack_from('>I', data, offset)[0]
    if data[:4] != b'XEX2':
        raise ValueError('The program is not an XEX2 file')
    headers, security = {word(24 + i * 8): word(28 + i * 8) for i in range(word(20))}, word(16)
    layout, size = headers[FILE_FORMAT], word(security + 4)
    encryption, compression = struct.unpack_from('>HH', data, layout + 4)
    payload = data[word(8):]
    if encryption:
        key = aes_decrypt(RETAIL_KEY, data[security + 0x150:security + 0x160])
        payload = aes_decrypt(key, payload[:len(payload) & ~15])
    image, at = bytearray(), 0
    if compression == 1:
        for offset in range(layout + 8, layout + word(layout), 8):
            stored = word(offset)
            image += payload[at:at + stored] + bytes(word(offset + 4))
            at += stored
    elif compression == 2:
        block = word(layout + 12)
        while block:
            following, cursor = struct.unpack_from('>I', payload, at)[0], at + 24
            while chunk := struct.unpack_from('>H', payload, cursor)[0]:
                image += payload[cursor + 2:cursor + 2 + chunk]
                cursor += 2 + chunk
            at, block = at + block, following
        image = lzx(bytes(image), word(layout + 8), size)
    else:
        raise ValueError(f'Unsupported program compression {compression}')
    if image[:2] != b'MZ':
        raise ValueError('The program could not be opened')
    return bytes(image), headers.get(IMAGE_BASE, word(security + 0x110))


def font_rows(image, base, files):
    """The program's font table in its order: per APT font name the file, the glyph scale, the offset in pixels, the
    line spacing and how far a glyph's edges reach past it in the atlas. `files`: the font files' names."""
    names = {}
    for name in files:
        text, at = b'\0' + name.encode() + b'\0', -1
        while (at := image.find(text, at + 1)) >= 0:
            names[base + at + 1] = name
    words = np.frombuffer(image, '>u4', len(image) // 4)
    found = np.flatnonzero(np.isin(words, np.array(list(names), np.uint32))).tolist()
    known, best = set(found), []
    for at in found:
        if at - 8 not in known:
            run = [at]
            while run[-1] + 8 in known:
                run.append(run[-1] + 8)
            best = max(best, run, key=len)
    rows = {}
    for at in best:
        pointer = int(words[at + 1]) - base
        end = image.find(b'\0', pointer) if 0 < pointer < len(image) else -1
        if end < 0:
            raise ValueError('The font table has a name outside the program')
        scale_x, scale_y, x, y, spacing, edge = struct.unpack_from('>6f', image, at * 4 + 8)
        rows[image[pointer:end].decode('ascii')] = {'file_name': names[int(words[at])], 'edge': edge, 'native_layout': {
            'ScaleX': scale_x, 'ScaleY': scale_y, 'OffsetX': x, 'OffsetY': y, 'LineSpacing': spacing}}
    if {row['file_name'] for row in rows.values()} != set(files):
        raise ValueError('The program has no table of the fonts')
    return rows


def font_atlas(data):
    """The RGBA atlas of a .gfn (program 0x827524D8, 0x82752688): blocks of 8x4 half alpha values, or of 4x4 colors that
    are either 5 bits a channel or 3 bits alpha and 4 bits a channel."""
    start = struct.unpack_from('>I', data, 0x1C)[0]
    width, height = struct.unpack_from('>HH', data, start + 4)
    kind, across = data[start], 8 if data[start] == 0x19 else 4
    if kind not in (0x15, 0x19) or width % across or height % 4:
        raise ValueError(f'Unsupported font picture {kind:#x}')
    pixels = np.frombuffer(data, '>u2' if kind == 0x15 else np.uint8, width * height, start + 16).astype(np.uint16)
    pixels = pixels.reshape(height // 4, width // across, 4, across).transpose(0, 2, 1, 3).reshape(height, width)
    if kind == 0x19:
        channels = [np.full_like(pixels, 255)] * 3 + [pixels * 2 & 0xFF]
    else:
        solid = pixels >= 0x8000
        channels = [np.where(solid, (pixels >> five & 31) << 3, (pixels >> four & 15) << 4)
                    for five, four in ((10, 8), (5, 4), (0, 0))]
        channels.append(np.where(solid, 255, pixels >> 8 & 0x70))
    return np.stack(channels, -1).astype(np.uint8).tobytes(), width, height


def font(data, row):
    """(definition, RGBA) of a .gfn in the exporters' bitmap font layout."""
    if data[:4] != b'FntG':
        raise ValueError('Not a FntG font')
    rgba, width, height = font_atlas(data)
    edge, name, lowest = row['edge'], row['file_name'], 0
    glyphs, characters = [], []
    for index in range(struct.unpack_from('>H', data, 10)[0]):
        code, w, h, x, y, advance, left, top = struct.unpack_from('>HBBHHbbb', data, 0x80 + index * 12)
        lowest = max(lowest, top + h)
        glyphs.append({'glyph_index': index, 'texture_index': 0, 'x': x, 'y': y, 'width': w + 2 * edge,
                       'height': h + 2 * edge, 'x_offset': left, 'y_offset': -top, 'x_advance': advance,
                       'atlas_bounds': [x - edge, y - edge, x + w + edge, y + h + edge]})
        characters.append({'codepoint': code, 'glyph_index': index})
    # The program puts the first line one field height below the top and the next ones `lowest` font units further.
    metrics = {'Ascent': 1 / row['native_layout']['ScaleY'], 'LineHeight': lowest}
    return {'format': 'skate3-bitmap-font', 'source': f'{name}.gfn', 'full_name': name, 'family': name, 'style': '',
            'smooth': True, 'fixed_pitch': False, 'metrics': metrics, 'glyphs': glyphs, 'characters': characters,
            'textures': [{'index': 0, 'bytes': len(rgba), 'width': width, 'height': height, 'name': name}]}, rgba


def label_hash(label):
    value = 0xFFFFFFFF
    for byte in label.upper().encode('latin-1', 'replace'):
        value = value * 33 + byte & 0xFFFFFFFF
    return value


PRINTED, NUMBERED = re.compile(rb'[\x20-\x7e]{3,}'), re.compile(r'%0?\d?d')


def labels(sources, wanted):
    """{hash: label} for the `wanted` hashes some text in `sources` (bytes) has; `%02d` in one counts to 99."""
    found = {}
    for source in sources:
        for text in {m.decode().strip() for m in PRINTED.findall(source)}:
            names = [text]
            if text.startswith('ID_') and NUMBERED.search(text):
                names = [NUMBERED.sub(lambda m: m[0] % n, text) for n in range(100)]
            for name in names:
                key = label_hash(name)
                if key in wanted:
                    found.setdefault(key, name)
    return found


# The settings rows the program asks for by number (823635D0): autosave, vibration, subtitles, HUD, mini-map, visual
# effects and units. Without a name they are kept as HASH_<number>.
NUMBERED_TEXTS = (0x8DE7A763, 0x41649DE2, 0x00E11227, 0x906392DC, 0xD12D3606, 0x51A0FD2D, 0x9CDCF27B)

# The switches of its Game Settings and Display pages (823635D0) under the ids the engine saves and steps them by. The
# pages' other rows and the volumes are in the engine's menu. NOT RETAIL YET: brightness, visual effects, autosave.
SETTING_PAGES = (
    ('ID_PAUSEMENU_SETTING', (('VIBRATION_TOGGLE', 'selector'),)),
    ('ID_SETTINGS_DISPLAY', tuple((f'{row}_TOGGLE', 'selector') for row in ('SUBTITLE', 'HUD', 'MINIMAP', 'UNITS'))),
)


class Texts:
    """The disc's text by label, per language."""

    def __init__(self, game_root, sources):
        from vendor.skate3_ui import language, project
        self.languages, self.characters = {}, None
        for name in ('english', *project.PLAYABLE_LANGUAGES):
            path = Path(game_root) / f'data/big/{name}.big'
            if not path.is_file():
                continue
            archive = open_big(path)
            files = {Path(e.path).stem.lower().rsplit('_', 1)[-1]: archive.read(e) for e in archive.entries}
            table = language.character_table(files['histogram']) if 'histogram' in files else None
            strings = {}
            for part in ('global', 'ingame', 'frontend'):
                if part in files:
                    strings = language.language_records(files[part], table) | strings
            self.languages[name] = strings
            self.characters = self.characters or table
        if not self.languages:
            raise FileNotFoundError('No text on this disc')
        wanted = set().union(*self.languages.values())
        self.labels = {key: f'HASH_{key:08X}' for key in NUMBERED_TEXTS if key in wanted} | labels(sources, wanted)

    def strings(self, name):
        table = self.languages[name]
        return {label: table[key] for key, label in sorted(self.labels.items()) if key in table}

    def write(self, root):
        """The files extract_project() makes of Skate 3's language tables."""
        folder = Path(root) / 'metadata/languages'
        folder.mkdir(parents=True, exist_ok=True)
        for name in self.languages:
            strings = self.strings(name)
            if name == 'english':
                data = {'format': 'skate3-language-pair', 'pool_entries': len(strings), 'duplicate_labels': [],
                        'entries': [{'index': i, 'label': k, 'value': v} for i, (k, v) in enumerate(strings.items())],
                        'character_table': list(self.characters) if self.characters else None}
            else:
                data = {'format': 'skate3rust.language', 'version': 1, 'language': name, 'strings': strings}
            (folder / f'{name}_global.json').write_text(json.dumps(data), encoding='utf-8')


class Fonts:
    def __init__(self, archive, image, base):
        self.data = {Path(e.path).stem.lower(): archive.read(e) for e in archive.entries
                     if e.path.lower().endswith('.gfn')}
        self.rows = font_rows(image, base, self.data)

    def mapping(self, _, cache):
        """prepare_hud.font_mapping() for this disc: names are compared without case, and a name without a row gets the
        first one (program 0x827535B8)."""
        rows = {name: {k: v for k, v in row.items() if k != 'edge'} for name, row in self.rows.items()}
        first, assets = next(iter(self.rows)), {}

        def font_asset(family):
            name = next((n for n in self.rows if n.lower() == family.lower()), first)
            if family not in rows:
                rows[family] = dict(rows[name], fallback_of=name)
            if name not in assets:
                definition, rgba = font(self.data[rows[name]['file_name']], self.rows[name])
                texture = f'assets/data/fonts/{definition["family"]}.rgba'
                path = cache.root / texture
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(rgba)
                assets[name] = {'bundle': f'data/fonts/{definition["family"]}', 'texture': texture,
                                'definition': definition}
            return assets[name]
        cache.font_asset = font_asset
        return rows


def name_textures(root):
    """Some movies' textures have no names. They are in the order of their bitmaps' numbers, sorted as text (found by
    Skate 3 Remaster, docs/licenses/skate-3-remaster-MIT.txt)."""
    for record in json.loads((root / 'manifest.json').read_text(encoding='utf-8'))['bundles']:
        if 'textures' not in record or 'timeline' not in record:
            continue
        path = root / record['textures']['manifest']
        manifest = json.loads(path.read_text(encoding='utf-8'))
        if not manifest['textures'] or any(t['name'] for t in manifest['textures']):
            continue
        characters = json.loads((root / record['timeline']['metadata']).read_text(encoding='utf-8'))['characters']
        numbers = sorted(str(c['bitmap']['texture_id']) for c in characters if c['type_name'] == 'bitmap')
        if len(numbers) == len(manifest['textures']):
            for texture, number in zip(manifest['textures'], numbers):
                texture['name'] = f'{number}.Texture'
            path.write_text(json.dumps(manifest), encoding='utf-8')


class ScreensArchive(OlderBigArchive):
    """The disc has more movies than the engine's limit: left out are the ones that only hold a picture, and another
    console's."""

    def __init__(self, path):
        super().__init__(path)
        self.entries = [e for e in self.entries if not LEFT_OUT.match(e.path)]


@contextlib.contextmanager
def skate1_sources(game_root):
    """The exporters reading this disc."""
    hud, menus, big, project = skate2.exporters()
    ScreensArchive._safe_relative = staticmethod(big.BigArchive._safe_relative)
    game_root = Path(game_root)
    image, base = program(game_root / PROGRAM)
    screens = open_big(game_root / SCREENS)
    movies = [screens.read(e) for e in screens.entries if e.path.lower().endswith(('.apt', '.const'))]
    texts = Texts(game_root, [image, (game_root / SETTINGS).read_bytes(), *movies])
    fonts = Fonts(open_big(game_root / FONTS), image, base)
    extract_project = project.extract_project

    def extract(game, output, **options):
        manifest = extract_project(game, output, **options)
        texts.write(output)
        name_textures(Path(output))
        return manifest

    with contextlib.ExitStack() as stack:
        for target, name, value in (
                (project, 'BigArchive', ScreensArchive), (big, 'BigArchive', ScreensArchive),
                (project, 'find_big_directory', lambda root: Path(root) / 'data'),
                (project, 'CORE_ARCHIVES', ARCHIVES), (project, 'DYNAMIC_ARCHIVE', ARCHIVES[0]),
                (project, 'parse_geo', skate2.geometry(project.parse_geo)), (project, 'extract_project', extract),
                (hud, 'extract_project', extract), (menus, 'extract_project', extract),
                (hud, 'font_mapping', fonts.mapping), (hud, 'MOVIES', HUD),
                (menus, 'DYNAMIC_ROOTS', ()), (menus, 'DYNAMIC_PREFIXES', ()),
                (menus, 'IMAGE_PREFIXES_DYNAMIC', IMAGES), (menus, 'TEXTURE_PACKS_DYNAMIC', ICONS),
                (menus, 'CREDITS_ARCHIVE', CREDITS[0]), (menus, 'CREDITS_ENTRY', CREDITS[1]),
                # Skate 3 tables: one map picture per world, and the team logos.
                (menus, 'world_maps', lambda *_: {}), (menus, 'stance_logos', lambda *_: {})):
            stack.enter_context(swapped(target, name, value))
        yield texts


OVERLAY, BUTTONS = f'{SCREEN}hudComponents/actionoverlay', 'data/fe/source/controls/button_item'
# The overlay movie as it shows the marker panel: the panel at its frame `two`, the challenge sign hidden.
PANEL_FRAMES, SIGN = {40: 0, 22: 1}, 39
PANEL_BUTTONS = {'up': 'Xbox_DPad_Up', 'down': 'Xbox_DPad_Down'}
PANEL_ROLES = {'/up/': 'return', '/topText/': 'return', '/down/': 'place', '/bottomText/': 'place'}


def text_vertices(item, value, layout):
    """One line of text where the program puts it (0x8242F410): the base line one field height below the field's top."""
    from vendor.skate3_ui.scene_graph import transform_point
    definition, height = item['font_asset']['definition'], item['font_height']
    codes = {c['codepoint']: c['glyph_index'] for c in definition['characters']}
    glyphs = {g['glyph_index']: g for g in definition['glyphs']}
    size = definition['textures'][0]
    wide, high = layout['ScaleX'] * height, layout['ScaleY'] * height
    pen, base = item['bounds'][0] + layout['OffsetX'], item['bounds'][1] + height + layout['OffsetY']
    vertices = []
    for character in value:
        if ord(character) not in codes:
            raise ValueError(f'No glyph for U+{ord(character):04X} in {definition["family"]}')
        glyph = glyphs[codes[ord(character)]]
        x, y = pen + glyph['x_offset'] * wide, base - glyph['y_offset'] * high
        right, bottom = x + glyph['width'] * wide, y + glyph['height'] * high
        a, b, c, d = glyph['atlas_bounds']
        corners = [(x, y, a, b), (right, y, c, b), (right, bottom, c, d), (x, bottom, a, d)]
        vertices += [{'position': transform_point(item['matrix'], corners[i][:2]),
                      'uv': [corners[i][2] / size['width'], corners[i][3] / size['height']]} for i in skate2.QUAD]
        pen += glyph['x_advance'] * wide
    return vertices


def marker_panel(cache, rows, texts, output):
    """The marker panel of the overlay movie, flattened into the session marker display's hud.json."""
    from vendor.skate3_ui.scene_graph import SceneFlattener
    buttons = {part: (BUTTONS, cache.load_bundle(BUTTONS)['exports'][name]) for part, name in PANEL_BUTTONS.items()}

    class Panel(SceneFlattener):
        def _visit(self, bundle, character, path, *rest):
            # The button item's script puts the picture it is told to at its own origin.
            super()._visit(*buttons.get(path.rsplit('/', 1)[-1], (bundle, character)), path, *rest)

    def state(path, owner, character):
        if character['type_name'] not in ('sprite', 'animation'):
            return {}
        if owner['key'] != OVERLAY.lower():
            return {'frame': 0}
        return {'visible': False} if character['id'] == SIGN else {'frame': PANEL_FRAMES.get(character['id'], 0)}

    flat = Panel(cache, state).flatten(OVERLAY, 0)
    if flat['unresolved']:
        raise ValueError(f'Marker panel: {flat["unresolved"]}')
    output.mkdir(parents=True, exist_ok=True)
    textures, meshes, indices = [], [], {}

    def mesh(path, size, item, color, vertices):
        if path not in indices:
            indices[path] = len(textures)
            textures.append({'file': f'texture-{len(textures)}.rgba', 'width': size['width'], 'height': size['height'],
                             'source': path})
            shutil.copyfile(cache.root / path, output / textures[-1]['file'])
        meshes.append({'texture': indices[path], 'role': skate2.match(PANEL_ROLES, item['path'] + '/', 'art'),
                       'color': color, 'vertices': vertices, 'order': item['draw_order'], 'source': item['path']})

    for item in flat['primitives']:
        if item.get('texture'):
            mesh(item['texture']['rgba'], item['texture'], item, item['color'],
                 [{'position': v['position'], 'uv': v['uv']} for t in item['triangles'] for v in t])
    for item in flat['text']:
        if item['value'] not in texts:
            raise ValueError(f'Missing text {item["value"]}')
        font_asset = item['font_asset']
        row = next(r for r in rows.values() if r['file_name'] == font_asset['definition']['family'])
        mesh(font_asset['texture'], font_asset['definition']['textures'][0], item, skate2.text_color(item),
             text_vertices(item, texts[item['value']], row['native_layout']))
    missing = {'return', 'place'} - {m['role'] for m in meshes}
    if missing:
        raise ValueError(f'Marker panel: no {", ".join(sorted(missing))} row')
    (output / 'hud.json').write_text(json.dumps({
        'version': 1, 'canvas': [1280, 720], 'textures': textures,
        'meshes': sorted(meshes, key=lambda m: m['order'])}, indent=1) + '\n', encoding='utf-8')


def marker(game_root, work, collections, texts):
    import prepare_hud
    from vendor.skate3_ui.project import extract_project
    from vendor.skate3_ui.scene_graph import AssetCache
    root = work / 'source-cache'
    extract_project(game_root, root, update=True, prefixes=(OVERLAY, BUTTONS))
    cache = AssetCache(root)
    rows = prepare_hud.font_mapping(collections, cache)
    marker_panel(cache, rows, texts.strings('english'), work)


def convert(game_root, assets, report=print):
    """Writes assets/private/{hud,session-marker,menu-movies}; needs skate1_core's skater-collections.json there.
    Returns {file below assets: sha256}. A part that cannot be read leaves private/<part>-availability.json."""
    hud, menus, _, _ = skate2.exporters()
    import install_prepared_hud
    install = install_prepared_hud.install
    game_root, assets = Path(game_root).resolve(), Path(assets).resolve()
    private, files = assets / 'private', {}
    (private / 'menu-tables.json').write_text(json.dumps(skate2.settings_tables(SETTING_PAGES), indent=1), encoding='utf-8')
    collections = private / 'stock/skater-collections.json'

    def scoring(work):
        hud.prepare(game_root, work / 'hud', collections)
        with swapped(install_prepared_hud, 'OPTIONAL_MOVIES', tuple(file for _, file in HUD[1:])):
            return install(assets, work / 'hud', None, replace=True)

    def session_marker(work):
        marker(game_root, work / 'marker', collections, texts)
        return install(assets, None, work / 'marker', replace=True)

    def movies(work):
        menus.prepare(game_root, work / 'menus', collections, roots=ROOTS)
        return menus.install(assets, work / 'menus/runtime')

    parts = (('hud', 'Preparing the scoring display', scoring),
             ('session-marker', 'Preparing the session marker display', session_marker),
             ('menu-movies', 'Preparing the menu screens', movies))

    def unavailable(name, error):
        shutil.rmtree(private / name, ignore_errors=True)
        note(private / f'{name}-availability.json', name, error, report=report)

    # The textures' names can pass Windows' path limit below an installation folder.
    with tempfile.TemporaryDirectory(prefix='sk8hud-') as temporary, contextlib.ExitStack() as stack:
        report('Reading the fonts and the text')
        try:
            texts = stack.enter_context(skate1_sources(game_root))
        except CONTENT_ERRORS as error:
            for name, _, _ in parts:
                unavailable(name, error)
            return files
        for name, text, action in parts:
            report(text)
            try:
                files.update(action(Path(temporary)))
                (private / f'{name}-availability.json').unlink(missing_ok=True)
            except CONTENT_ERRORS as error:
                unavailable(name, error)
    return files
