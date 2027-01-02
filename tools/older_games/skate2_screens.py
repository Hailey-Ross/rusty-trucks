"""Skate 2's front-end movies, scoring HUD and session marker, in the layout of Skate 3's.

Skate 2 keeps them in data/fe/screens.big (movies and textures) and data/big/miscboot.big (fonts and text). The formats
are Skate 3's, so the exporters in tools/ do the work and only their archive reader is exchanged here.
`phone_list` is ported from Skate 3 Remaster's old_hud.py (MIT, docs/licenses/skate-3-remaster-MIT.txt, Copyright (c)
2026 Skate 3 Remaster contributors).
"""
import contextlib
import dataclasses
import itertools
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from tools.asset_pipeline import install as engine
from tools.asset_pipeline.optional_content import CONTENT_ERRORS, note

from .big import OlderBigArchive
from .skate2_core import swapped

# The disc files convert() opens.
FILES = ('data/fe/screens.big', 'data/fe/locations.big', 'data/big/miscboot.big', 'data/big/miscload.big')
ARCHIVES = ('fe/screens.big', 'big/miscboot.big')
PICTURES = 'fe/locations.big'
# Skate 3's exporter asks for these beside the others.
MOVED = {'miscload.big': 'big/miscload.big'}
IMAGES = ('data/fe/source/images/',)
# Screens the pause menu, popups and HUD start from; the exporter adds every other movie on the disc after them.
ROOTS = ('source/screens/main', 'source/screens/main/FE_root', 'source/helper/screenmanager',
         'source/helper/screentransitionmanager', 'source/screens/main/mainmenu', 'source/screens/main/main_options',
         'source/screens/options/options', 'source/screens/popup/sk8popup', 'source/screens/popup/small_popup')
TRICK_CATEGORY = 'Hash_8BD17173D2F48577'
PHONE_LIST = 'data/fe/source/screens/hud2/hudphonelist'
BUTTONS = 'data/fe/source/images/buttons/xbox360/buttons'

# The Game Settings screens of a free skate game (the program's gGameOptionsItems / gGameOptionsScreens, read as facts
# from S3R's port): the list, Audio Settings, Video Settings. The engine saves and steps the rows by these ids.
SETTINGS = (
    ('ID_GAMESETTINGS_TITLE', (('MUSICPLAYER', 'option'), ('AUDIO_SETTINGS', 'option'), ('VIDEO_SETTINGS', 'option'))),
    ('ID_GAMESETTINGS_AUDIO_SETTINGS', (('SFXVOLUME', 'slider'), ('DIALOGVOLUME', 'slider'), ('MUSICVOLUME', 'slider'))),
    ('ID_GAMESETTINGS_VIDEO_SETTINGS', tuple((f'{row}_TOGGLE', 'selector') for row in (
        'CAMERA_ANGLE', 'TRANSPARENCY', 'SUBTITLE', 'MINIMAP', 'HUD'))),
)


def settings_tables(settings=SETTINGS):
    """private/menu-tables.json with the settings rows only; the other tables are Skate 3's menus."""
    rows, screens = [], []
    for _, entries in settings:
        screens.append(list(range(len(rows), len(rows) + len(entries))))
        rows += [{'id': f'ID_GAMESETTINGS_{name}', 'widget': widget} for name, widget in entries]
    return {'schema': 1, 'source_sha256': '', 'settings_rows': rows, 'settings_screens': screens,
            'settings_titles': [title for title, _ in settings], 'categories': [], 'items': [], 'keys': [], 'modes': [], 'addresses': {}}


def tricks(game_exe, xex, assets, work, report):
    """The Trick Guide's order and names, read by the game program, added to private/menu-tables.json."""
    if game_exe is None:
        report('The Trick Guide is left out: no game program was given')
        return
    private, output = Path(assets) / 'private', Path(work) / 'tricks.json'
    output.parent.mkdir(parents=True, exist_ok=True)
    try:
        with engine.spawn([str(game_exe), '--extract-skate2-tricks', str(xex), str(output)],
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT) as process:
            text = process.stdout.read()
            code = process.wait()
        if code or 'SKATE2_TRICKS_READY' not in text:
            raise RuntimeError((text.strip().splitlines() or ['no output'])[-1])
        tables = json.loads(output.read_text(encoding='utf-8'))
        rows = json.loads((private / 'stock/skater-collections.json').read_text(encoding='utf-8'))['collections']
        known = {row['key'].removeprefix('Hash_').lower() for row in rows if row['class'] == TRICK_CATEGORY}
        tables['categories'] = list(itertools.takewhile(known.__contains__, tables['categories']))
        menus = json.loads((private / 'menu-tables.json').read_text(encoding='utf-8'))
        menus['trick_guide'] = tables
        (private / 'menu-tables.json').write_text(json.dumps(menus, indent=1), encoding='utf-8')
    except (OSError, RuntimeError, ValueError) as error:
        report(f'The Trick Guide is left out: {error}')


def skate3_name(path):
    """The exporters look language tables up by Skate 3's file names."""
    path = path.replace('\\', '/')
    return path.replace('_skate2ng.', '_skate3ng.') if path.lower().startswith('data/fe/languages/') else path


class ScreensArchive(OlderBigArchive):
    def __init__(self, path):
        path = Path(path)
        super().__init__(path.parent / MOVED.get(path.name, path.name))
        self.entries = [dataclasses.replace(e, path=skate3_name(e.path)) for e in self.entries]


def language_pair(labels, values, histogram=None):
    """pair_language_tables() through the tables' string hashes: Skate 2's English pool has an extra separator, so
    pairing by position shifts the text."""
    from vendor.skate3_ui import language
    histogram = Path(histogram).read_bytes() if histogram else None
    strings = language.language_by_label(Path(labels).read_bytes(), Path(values).read_bytes(), histogram)
    entries = [{'index': i, 'label': label, 'value': value} for i, (label, value) in enumerate(strings.items())]
    return {'format': 'skate3-language-pair', 'entries': entries, 'pool_entries': len(entries), 'duplicate_labels': [],
            'character_table': list(language.character_table(histogram)) if histogram else None}


def without_lines(data):
    """A .geo with its line units (render type 0: two points per primitive) emptied. Skate 3's reader takes every
    primitive for a triangle and the engine draws no lines."""
    data = bytearray(data)

    def word(offset):
        if offset + 4 > len(data):
            raise ValueError('GEO record outside the file')
        return int.from_bytes(data[offset:offset + 4], 'big')

    for shape in (word(8 + i * 4) for i in range(word(4))):
        for unit in (word(shape + 8 + i * 4) for i in range(word(shape + 4) if shape else 0)):
            if word(unit) == 0:
                data[unit + 0x30:unit + 0x34] = bytes(4)
    return bytes(data)


def geometry(parse):
    def read(path):
        path = Path(path)
        path.write_bytes(without_lines(path.read_bytes()))
        return parse(path)
    return read


def font_fallback(mapping):
    """font_mapping() plus the rule prepare_menu_movies.prepare() applies: a font name without a FontManager row
    (hudobjective2's) gets the first row that is not the debug font."""
    def mapped(collections, cache):
        rows = mapping(collections, cache)
        first = next(name for name, row in rows.items() if row['file_name'].lower() != 'debug')
        asset = cache.font_asset

        def font_asset(family):
            found = asset(family)
            if found is None:
                rows[family] = dict(rows[first], fallback_of=first)
                found = asset(first)
            return found
        cache.font_asset = font_asset
        return rows
    return mapped


def exporters():
    if str(engine.TOOLS) not in sys.path:
        sys.path.insert(0, str(engine.TOOLS))
    import prepare_hud
    import prepare_menu_movies
    from vendor.skate3_ui import big, project
    ScreensArchive._safe_relative = staticmethod(big.BigArchive._safe_relative)
    return prepare_hud, prepare_menu_movies, big, project


@contextlib.contextmanager
def skate2_sources():
    _, menus, big, project = exporters()
    with contextlib.ExitStack() as stack:
        for target, name, value in (
                (project, 'BigArchive', ScreensArchive), (big, 'BigArchive', ScreensArchive),
                (project, 'find_big_directory', lambda root: Path(root) / 'data'),
                (project, 'CORE_ARCHIVES', ARCHIVES), (project, 'DYNAMIC_ARCHIVE', PICTURES),
                (project, 'pair_language_tables', language_pair), (project, 'parse_geo', geometry(project.parse_geo)),
                (menus, 'DYNAMIC_ROOTS', ()), (menus, 'DYNAMIC_PREFIXES', ()),
                (menus, 'IMAGE_PREFIXES_DYNAMIC', IMAGES),
                # Skate 3 tables: one map picture per world, and the team logos.
                (menus, 'world_maps', lambda *_: {}), (menus, 'stance_logos', lambda *_: {})):
            stack.enter_context(swapped(target, name, value))
        yield


# Frames of the phone list's clips by character id, as it stands open: the root after `hudintro`, the page frame
# maximized, the page without the career's Contacts row (`main2`), both marker rows enabled.
PHONE_FRAMES = {0: 23, 76: 42, 75: 10, 47: 0, 48: 0}
PHONE_TEXT = {'/mcTextHeader/': 'ID_PHONELIST_TITLE', '/mTextHelp0/': 'ID_PHONELIST_GOTO_MARKER',
              '/mTextHelp1/': 'ID_PHONELIST_PLACE_MARKER'}
PHONE_BUTTONS = {'/depth_44/': 'button_L_Bumper.Texture', '/mButton0/': 'button_DPad_Up.Texture',
                 '/mButton1/': 'button_DPad_Down.Texture'}
PHONE_ROLES = {'/mButton0/': 'return', '/mTextHelp0/': 'return', '/mButton1/': 'place', '/mTextHelp1/': 'place'}
QUAD = (0, 1, 2, 0, 2, 3)


def match(table, path, default=None):
    return next((value for part, value in table.items() if part in path), default)


def phone_state(path, owner, character):
    if character['type_name'] == 'text':
        label = match(PHONE_TEXT, path)
        return {'text': label} if label else {}
    if character['type_name'] in ('sprite', 'animation'):
        if owner['key'] == PHONE_LIST and character['id'] in PHONE_FRAMES:
            return {'frame': PHONE_FRAMES[character['id']]}
        if character['movie']['frame_count'] <= 1:
            return {'frame': 0}
    return {}


def button_quad(vertices, width, height):
    """The whole button texture, centered on the placeholder's triangles."""
    xs, ys = ([v['position'][axis] for v in vertices] for axis in (0, 1))
    left, top = (min(xs) + max(xs) - width) / 2, (min(ys) + max(ys) - height) / 2
    corners = [(0, 0), (1, 0), (1, 1), (0, 1)]
    return [{'position': [left + corners[i][0] * width, top + corners[i][1] * height], 'uv': list(corners[i])}
            for i in QUAD]


def text_vertices(text, value):
    from vendor.skate3_ui.bitmap_font import measure_bitmap_text
    from vendor.skate3_ui.scene_graph import transform_point
    definition = text['font_asset']['definition']
    size = definition['textures'][0]
    glyphs = {g['glyph_index']: g for g in definition['glyphs']}
    metrics = measure_bitmap_text(definition, value, text['font_height'])
    scale, vertices = metrics['scale'], []
    for used in metrics['glyphs']:
        glyph = glyphs[used['glyph_index']]
        x = text['bounds'][0] + 2 + used['left']
        y = text['bounds'][1] + 2 + text['font_height'] - glyph['y_offset'] * scale
        w, h = glyph['width'] * scale, glyph['height'] * scale
        a, b, c, d = glyph['atlas_bounds']
        corners = [(x, y, a, b), (x + w, y, c, b), (x + w, y + h, c, d), (x, y + h, a, d)]
        for px, py, u, v in (corners[i] for i in QUAD):
            vertices.append({'position': transform_point(text['matrix'], [px, py]),
                             'uv': [u / size['width'], v / size['height']]})
    return vertices


def text_color(text):
    argb = int(text['color_argb'].lstrip('#'), 16)
    red, green, blue, alpha = ((argb >> n & 255) / 255 for n in (16, 8, 0, 24))
    return [red, green, blue, text['alpha'] * alpha]


def phone_list(cache, root, output):
    """The open phone list, flattened as extract_session_marker.py does Skate 3's."""
    from vendor.skate3_ui.scene_graph import SceneFlattener
    table = json.loads((root / 'metadata/languages/english_global.json').read_text(encoding='utf-8'))['entries']
    language = {row['label'].strip(): row['value'] for row in table}
    bank = Path('assets') / BUTTONS
    art = {t['name']: t for t in json.loads((root / bank / 'manifest.json').read_text(encoding='utf-8'))['textures']}
    output.mkdir(parents=True, exist_ok=True)
    textures, meshes, indices = [], [], {}

    def texture(path, width, height):
        path = str(path).replace('\\', '/')
        if path not in indices:
            data = (root / path).read_bytes()
            if len(data) != width * height * 4:
                raise ValueError(f'Invalid source RGBA texture: {path}')
            indices[path] = len(textures)
            textures.append({'file': f'texture-{len(textures)}.rgba', 'width': width, 'height': height, 'source': path})
            (output / textures[-1]['file']).write_bytes(data)
        return indices[path]

    def mesh(index, item, color, vertices):
        meshes.append({'texture': index, 'role': match(PHONE_ROLES, item['path'], 'art'), 'color': color,
                       'vertices': vertices, 'order': item['draw_order'], 'source': item['path']})

    flat = SceneFlattener(cache, phone_state).flatten(PHONE_LIST, 0)
    if flat['unresolved']:
        raise ValueError(f'Phone list: {flat["unresolved"]}')
    for item in flat['primitives']:
        vertices = [{'position': v['position'], 'uv': v.get('uv', [0, 0])} for t in item['triangles'] for v in t]
        if 'mButtonRender' in item['path']:
            name = match(PHONE_BUTTONS, item['path'])
            if name is None:
                continue
            button = art[name]
            width, height = button['width'], button['height']
            mesh(texture(bank / button['rgba_file'], width, height), item, [1, 1, 1, item['color'][3]],
                 button_quad(vertices, width, height))
        elif item.get('texture'):
            source = item['texture']
            mesh(texture(source['rgba'], source['width'], source['height']), item, item['color'], vertices)
    for item in flat['text']:
        value = language.get(item['value'], item['value'])
        if value.startswith('ID_'):
            raise ValueError(f'Missing text {value}')
        size = item['font_asset']['definition']['textures'][0]
        vertices = text_vertices(item, value)
        if vertices:
            mesh(texture(item['font_asset']['texture'], size['width'], size['height']), item, text_color(item),
                 vertices)
    missing = {'return', 'place'} - {m['role'] for m in meshes}
    if missing:
        raise ValueError(f'Phone list: no {", ".join(sorted(missing))} row')
    (output / 'hud.json').write_text(json.dumps({
        'version': 1, 'canvas': [1280, 720], 'textures': textures,
        'meshes': sorted(meshes, key=lambda m: m['order'])}, indent=1) + '\n', encoding='utf-8')


def marker(game_root, work, collections):
    import prepare_hud
    from vendor.skate3_ui.project import extract_project
    from vendor.skate3_ui.scene_graph import AssetCache
    root = work / 'source-cache'
    extract_project(game_root, root, update=True,
                    prefixes=(PHONE_LIST, 'data/fe/source/controls/button_item2', BUTTONS))
    cache = AssetCache(root)
    prepare_hud.font_mapping(collections, cache)
    phone_list(cache, root, work)


def convert(game_root, assets, report=print):
    """Writes assets/private/{hud,session-marker,menu-movies}; needs core()'s skater-collections.json there.
    Returns {file below assets: sha256}. A part that cannot be read leaves private/<part>-availability.json."""
    hud, menus, _, _ = exporters()
    from install_prepared_hud import install
    game_root, assets = Path(game_root).resolve(), Path(assets).resolve()
    private, files = assets / 'private', {}
    (private / 'menu-tables.json').write_text(json.dumps(settings_tables(), indent=1), encoding='utf-8')
    collections = private / 'stock/skater-collections.json'
    # The textures' names can pass Windows' path limit below an installation folder.
    with tempfile.TemporaryDirectory(prefix='sk8hud-') as temporary, skate2_sources():
        work = Path(temporary)

        def scoring():
            # Only here: the menu exporter applies the fallback itself.
            with swapped(hud, 'font_mapping', font_fallback(hud.font_mapping)):
                hud.prepare(game_root, work / 'hud', collections)
            return install(assets, work / 'hud', None, replace=True)

        def session_marker():
            marker(game_root, work / 'marker', collections)
            return install(assets, None, work / 'marker', replace=True)

        def movies():
            menus.prepare(game_root, work / 'menus', collections, roots=ROOTS)
            return menus.install(assets, work / 'menus/runtime')

        for name, text, action in (('hud', 'Preparing the scoring display', scoring),
                                   ('session-marker', 'Preparing the session marker display', session_marker),
                                   ('menu-movies', 'Preparing the menu screens', movies)):
            report(text)
            unavailable = private / f'{name}-availability.json'
            try:
                files.update(action())
                unavailable.unlink(missing_ok=True)
            except CONTENT_ERRORS as error:
                shutil.rmtree(private / name, ignore_errors=True)
                note(unavailable, name, error, report=report)
    return files
