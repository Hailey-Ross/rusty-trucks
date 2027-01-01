"""Skate 2's places: private/teleports.json, the list the game's travel menus read.

The places are the vault's `fe_locations` rows. The game shows the ones its `fe_location_group` rows name: the groups below
`map` on the Challenge Map, `freeskate` in the free skate menu. Each row names a locator, whose position is in
globallocators.big, and the map picture with the world limits it covers (`tMapInfo`).
"""
import json
import struct
from pathlib import Path

from tools.asset_pipeline.environment import key_hash
from tools.asset_pipeline.teleports import cstring, location_records

from .big import OlderBigArchive

LABEL, LOCATOR, MAP_INFO, WORLD, LOCATIONS = ('Hash_174B301910A902C9', 'Hash_61422BD0D7AC4BF6', 'Hash_20BBC594CD2FAEF8',
                                              'Hash_116CA24449C4CE44', 'Hash_F1C6D5FA4A23951E')
CITY = 'BAM'
# The Challenge Map's location groups with the text of their category, in the list's order.
CATEGORIES = ((0x0229D7022A15E01E, 'ID_STUFFMENU_CATEGORY_LANDMARKS'), (0x10B16DC9C4FE004F, 'ID_STUFFMENU_CATEGORY_LANDMARK_PLAZAS'),
              (0x17577AB7DEC354E2, 'ID_STUFFMENU_CATEGORY_LANDMARK_PARKS'), (0xB632AFAE7D120E40, 'ID_STUFFMENU_CATEGORY_SPAWNPOINTS'))


def locators(game_root):
    """{locator name: 4 x 4 matrix} of the disc's global locators."""
    archive, found = OlderBigArchive(Path(game_root) / 'data/big/globallocators.big'), {}
    for entry in archive.entries:
        if entry.path.lower().endswith('.rx2'):
            for record in location_records(archive.read(entry)):
                found.setdefault(record['locator'], record['matrix'])
    return found


def value(rows, row, field):
    """A field of a row or of the rows it is based on."""
    while row is not None:
        if field in row['fields']:
            return row['fields'][field]['data']
        row = rows.get(key_hash(row['parent'])) if row['parent'] else None
    return None


def groups(rows):
    """([(category text, place keys)] of the Challenge Map, the free skate list's place keys)."""
    def members(row):
        field = row['fields'].get(LOCATIONS)
        if not field:
            return []
        items = (field.get('array') or {}).get('items') or []
        return [int(item[16:32], 16) for item in items if int(item[16:32], 16)]
    listed = [row for row in rows if key_hash(row['class']) == key_hash('fe_location_group')]
    # A group's row can stand twice, once empty.
    on_map = {key: members(row) for key, _ in CATEGORIES for row in listed if key_hash(row['key']) == key and members(row)}
    free = [members(row) for row in listed if key_hash(row['key']) == key_hash('freeskate')]
    return [(label, on_map[key]) for key, label in CATEGORIES if key in on_map], free[0] if free else []


def places(rows, binary, texts, positions, map_name):
    """The teleports.json content. A place without a name, a position or a place in the city is left out."""
    table = {key_hash(row['key']): row for row in rows if key_hash(row['class']) == key_hash('fe_locations')}
    on_map, free = groups(rows)
    found, picture = {}, None
    for key in dict.fromkeys(key for group in [*(keys for _, keys in on_map), free] for key in group):
        row = table.get(key)
        if row is None or value(table, row, WORLD) != CITY:
            continue
        label = value(table, row, LABEL)
        locator = cstring(binary, int(value(table, row, LOCATOR), 16)).decode('utf-8')
        if label not in texts or locator not in positions:
            continue
        info = bytes.fromhex(value(table, row, MAP_INFO))
        name, *limits = struct.unpack('>7i', info)
        if picture is None:
            picture = {'picture': cstring(binary, name).decode('utf-8'), 'bounds': limits}
        found[key] = {'id': row['key'], 'name': texts[label].strip(), 'map': map_name, 'label_key': label, 'locator': locator,
                      'matrix': positions[locator], 'source': 'globallocators.big'}
    ids = lambda group: [found[key]['id'] for key in group if key in found]
    return {'version': 1, 'destinations': sorted(found.values(), key=lambda place: place['name'].casefold()),
            'map': picture, 'map_groups': [{'label': label, 'places': ids(group)} for label, group in on_map], 'free_skate': ids(free)}


def convert(game_root, assets, converted, map_name, report=print):
    private = Path(assets) / 'private'
    database = OlderBigArchive(Path(game_root) / 'data/db/db.big')
    binary = database.read(next(e for e in database.entries if e.path.lower() == 'data/db/skater.bin'))
    try:
        texts = json.loads((private / 'menu-movies/shared.json').read_text(encoding='utf-8'))['language']
    except (OSError, KeyError, ValueError):
        report('The list of places is left out: the menu texts are missing')
        return None
    content = places(converted['collections'], binary, texts, locators(game_root), map_name)
    (private / 'teleports.json').write_text(json.dumps(content, indent=1), encoding='utf-8')
    return content
