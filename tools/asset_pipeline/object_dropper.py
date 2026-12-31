"""The Object Dropper catalog: its category tabs (vault class fe_park_categories), the droppable props of the dynamic
recipe's comps and the terrain pieces of the static recipe's, each with one model package for the engine to copy from.
docs/hails-additions/27-dynamic-props.md#object-dropper, research b1170."""
import json
import struct
from pathlib import Path

CATEGORY_CLASS = 'fe_park_categories'
NAME_FIELD = 0x551FA5F0841F22A9
ICON_FIELD = 0x4FA8A96EDB870444
TOP_LEVEL_FIELD = 0x24F106C93466A143
COMP_FIELD = 0xE110094B3121CE36
ORDER_FIELD = 0xEBF090FD5D04A1C6
IDENTITY = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]


def _text(fields, key):
    value = fields.get(key)
    return value.get('data') if value else None


def categories(collections):
    """[{key, parent, name, icon, top_level, comp, order}] in vault order; a sub-category's parent row is its tab."""
    from .environment import key_hash
    cls = key_hash(CATEGORY_CLASS)
    result = []
    for (row_cls, row_key), row in collections.rows.items():
        if row_cls != cls:
            continue
        fields, _ = collections.resolve(cls, row_key)
        top = _text(fields, TOP_LEVEL_FIELD)
        order = _text(fields, ORDER_FIELD)
        result.append(dict(key=row['key'], parent=row['parent'] or None, name=_text(fields, NAME_FIELD), icon=_text(fields, ICON_FIELD),
                           top_level=bool(top and int(top[:2], 16)), comp=_text(fields, COMP_FIELD),
                           order=struct.unpack('>i', bytes.fromhex(order))[0] if order else None))
    return result


# The dropper's tuning (research b1172): class objectdropper (records free_cam and manipulate), editor_camera and
# editor_cursor (record objectdropper). Each entry: output key, class, record, field.
SPEEDS = (('cursor_speed', 0xBF2D64741246823F), ('elevate_speed', 0x23E188CB1C0B3760), ('view_speed', 0x0756B823F352DA22),
          ('yaw_speed', 0xD5ABC2A4567B072F), ('pitch_speed', 0xE2A0591E7E13858C), ('zoom_speed', 0x5A1E29986CA4DCFC))
TUNING = (
    *((f'{mode}_{key}', 'objectdropper', record, field)
      for mode, record in (('free', 'free_cam'), ('held', 'manipulate')) for key, field in SPEEDS),
    ('camera_pitch_free_min', 'editor_camera', 'objectdropper', 0x0F3107CDC2702A9E),
    ('camera_pitch_free_max', 'editor_camera', 'objectdropper', 0xD506436BE5C56398),
    ('camera_pitch_held_min', 'editor_camera', 'objectdropper', 0x2355E78BA27DE039),
    ('camera_pitch_held_max', 'editor_camera', 'objectdropper', 0x42414237536F3CDF),
    ('camera_zoom_min', 'editor_camera', 'objectdropper', 0x7F9E4FD28E069D0B),
    ('camera_zoom_max', 'editor_camera', 'objectdropper', 0xC1D41A1A66112171),
    ('camera_zoom_ease', 'editor_camera', 'objectdropper', 0xF648C92478E50280),
    ('radius', 'editor_cursor', 'objectdropper', 0x893DA1B966231D76),
    ('height', 'editor_cursor', 'objectdropper', 0x0B2454C666410860),
    ('look_outline', 'post_fx', 'edgedetect', 0xE5E6683FC59F2177),
)
# The highlight colors: one entry per channel (`<key>_red`, `_green`, `_blue`).
COLORS = (
    ('look_hover', 'skatepark_presentation', 'selection', 0x89ED956F70FD3D33),
    ('look_held', 'skatepark_presentation', 'selection', 0xD6FCB5BC06496E85),
    ('placement_refused', 'skatepark_presentation', 'selection', 0x911768CAC046237A),
)


def tuning(collections):
    """{key: float} for the TUNING and COLORS fields the vault has (with record inheritance); missing fields are left out."""
    from .environment import key_hash
    result = {}
    for key, cls, record, field in TUNING:
        try:
            fields, _ = collections.resolve(key_hash(cls), key_hash(record))
        except (KeyError, LookupError):
            continue
        value = _text(fields, field)
        if value and len(value) == 8:
            result[key] = struct.unpack('>f', bytes.fromhex(value))[0]
    for key, cls, record, field in COLORS:
        try:
            fields, _ = collections.resolve(key_hash(cls), key_hash(record))
        except (KeyError, LookupError):
            continue
        value = _text(fields, field)
        if value and len(value) == 32:
            for channel, number in zip(('red', 'green', 'blue'), struct.unpack('>4f', bytes.fromhex(value))):
                result[f'{key}_{channel}'] = number
    return result


def items(sources):
    """[{piece, name, comp, arena, fps_cost, unlock}] of the dynamic recipe's comps, in recipe order."""
    result = []
    for piece, row in sources.dynamic.items():
        if not row.get('comp'):
            continue
        caps = row.get('caps', {})
        cost = caps.get('FPSCost')
        result.append(dict(piece=piece, name=row['name'], comp=row['comp'], arena=row['arena'],
                           fps_cost=int(cost) if cost and cost.lstrip('-').isdigit() else None,
                           unlock=caps.get('Unlock') or None))
    return result


def terrain_items(sources, rows):
    """The static recipe's pieces in the comps the category rows name, in recipe order: the items of a skate.PARK world."""
    comps = {row['comp'].lower() for row in rows if row.get('comp')}
    return [dict(piece=piece, name=row['name'], comp=row['comp'], arena=row['arena'], fps_cost=None,
                 unlock=row.get('caps', {}).get('Unlock') or None)
            for piece, row in getattr(sources, 'static', {}).items() if row.get('comp') and row['comp'].lower() in comps]


def snap_points(raw):
    """A terrain piece's snap points in its model frame (82865230: the type 8 hotpoints), each a flat row
    [group, position 3, x axis 3, y axis 3, z axis 3]; z faces out of the piece, group 0 stands alone."""
    from .hotpoint_data import rx2_hotpoints
    return [[h['extra'], *(round(v, 6) for part in (h['position'], *h['axes']) for v in part)]
            for points in rx2_hotpoints(raw).values() for h in points if h['type'] == 8]


def export_terrain(sources, rows, output, work, report=print):
    """Write `object-dropper.terrain.skate` / `.json`, one instance per terrain piece keyed by its recipe id, and give each
    item its budget cost (82865698: the triangles of its collision meshes). Returns the pieces without a model."""
    from .dynamic_props import write_placements
    from .park_layout import instance_id, piece_template
    templates, textures, placements, missing, snaps = {}, {}, [], [], {}
    for item in rows:
        piece = item['piece']
        try:
            found = piece_template(sources, piece, work)
            points = snap_points(sources.read(sources.models, item['arena'])) if found is not None else []
        except (ValueError, KeyError, IndexError, struct.error) as error:
            report(f'Object Dropper terrain {item["name"]}: {error}')
            found = None
        if found is None:
            missing.append(piece)
            continue
        template, more = found
        # The engine binds the park's own projected lightmap.
        meshes = [dict(mesh, retail_texture_ids={k: v for k, v in mesh['retail_texture_ids'].items() if k != 'lightmap'})
                  for mesh in template['meshes']]
        templates[piece] = dict(template, meshes=meshes)
        if points:
            snaps[piece] = points
        textures.update(more)
        item['cost'] = len((template.get('collision') or {}).get('triangles', ()))
        placements.append(dict(instance_id=instance_id('object_dropper', 's', piece), template_id=piece, matrix=IDENTITY,
                               name=item['name'], caps=sources.static[piece].get('caps', {})))
    if placements:
        package = output/'object-dropper.terrain.skate'
        sidecar = write_placements('object_dropper', 'object_dropper', placements, templates, textures, package, library=True,
                                   pieces=[dict(template_id=p['template_id'], name=p['name'],
                                                comp=sources.static[p['template_id']]['comp']) for p in placements])
        package.with_suffix('.json').write_text(json.dumps(sidecar, separators=(',', ':')), encoding='utf-8')
        # The recipe's AdvanceSnap (82BF4090): connections of the same kind win, rails mostly.
        advance = [piece for piece in snaps if sources.static[piece].get('caps', {}).get('AdvanceSnap') == 'True']
        (output/'object-dropper.snaps.json').write_text(json.dumps(dict(version=1, points=snaps, advance=advance), separators=(',', ':')), encoding='utf-8')
    return missing


# The world row's volumes a park is built in (825C79E0) and the missions.big hull that has them.
BOUNDS_FIELD, HULL_FIELD = 0x95C47ACE54C98A6D, 0xA9AD0071A6ADCC33


def park_bounds(collections):
    """{layout file stem, lower case: (volume instance ids, hull or None)} of every world row with a layout."""
    from .environment import key_hash
    from .park_layout import world_layouts
    result = {}
    for world, (layout, *_) in world_layouts(collections).items():
        fields, _ = collections.resolve('world', world)
        listed = ((fields.get(BOUNDS_FIELD) or {}).get('array') or {}).get('items', ())
        stem = Path(layout.replace('\\', '/')).stem.lower()
        # Item: name pointer, padding, u64 instance id.
        found = [item[16:32].lower() for item in listed]
        if found or stem not in result:
            result[stem] = (found, _text(fields, HULL_FIELD) or None)
    return result


def missions_archive(sources):
    """The disc's missions.big beside the park archives, or None."""
    from tools.owned_game.big import BigArchive
    for folder in {Path(archive.path).parent for archive, _ in sources.layouts.values()}:
        for path in (folder/'missions.big', folder.parent/'content'/'missions.big'):
            if path.is_file():
                return BigArchive(path)
    return None


def export_bounds(collections, missions, output, work, report=print):
    """Write `object-dropper.bounds.json`: per layout the volumes a piece must stand in. A volume no hull has comes from
    the map's own trigger volumes in game."""
    import sys
    from .map_volumes import district_volumes
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]/'vendor/university/tools/vanilla_map_extraction/tools'))
    layouts = {}
    for layout, (volumes, hull) in sorted(park_bounds(collections).items()):
        boxes = {}
        if volumes and hull and missions is not None:
            prefix = f'data/content/missions/{hull}/'.lower()
            entries = [e for e in missions.entries if e.path.replace('\\', '/').lower().startswith(prefix)]
            if entries:
                folder = missions.extract_entries(entries, Path(work)/layout)[0].parent
                shapes = {v['instance_id']: v['shape'] for v in district_volumes(folder, strict=False)}
                boxes = {i: {k: shapes[i][k] for k in ('center', 'axes', 'half_extents')} for i in volumes if i in shapes}
        layouts[layout] = dict(volumes=volumes, boxes=boxes)
        report(f'Object Dropper park volumes {layout}: {len(boxes)} of {len(volumes)} from {hull or "no hull"}')
    (output/'object-dropper.bounds.json').write_text(json.dumps(dict(version=1, layouts=layouts), separators=(',', ':')), encoding='utf-8')
    return layouts


def export(sources, collections, output, report=print):
    """Write `object-dropper.json` and the `object-dropper.props.skate` package (one instance per prop, a library the
    engine copies dropped objects from) into `output`."""
    import tempfile
    from .dynamic_props import write_placements
    from .park_layout import instance_id, piece_template
    output = Path(output)
    output.mkdir(parents=True, exist_ok=True)
    rows = items(sources)
    templates, textures, placements, missing = {}, {}, [], []
    with tempfile.TemporaryDirectory(prefix='skate-dropper-') as work:
        for item in rows:
            arena = item['arena']
            if arena not in templates:
                try:
                    found = piece_template(sources, item['piece'], Path(work), sources.dynamic)
                except (ValueError, KeyError, IndexError, struct.error) as error:
                    report(f'Object Dropper prop {item["name"]}: {error}')
                    found = None
                if found is None:
                    missing.append(item['piece'])
                    continue
                templates[arena], more = found
                textures.update(more)
            placements.append(dict(instance_id=instance_id('object_dropper', 'd', item['piece']), template_id=arena, matrix=IDENTITY,
                                   name=item['name']))
        if placements:
            write_placements('object_dropper', 'object_dropper', placements, templates, textures,
                             output/'object-dropper.props.skate', library=True)
        listed = categories(collections)
        terrain = terrain_items(sources, listed)
        try:
            missing += export_terrain(sources, terrain, output, Path(work), report)
        except (ValueError, KeyError, IndexError, OSError, struct.error) as error:
            # Without its package the dropper offers loose props only.
            report(f'Object Dropper terrain: {error}')
            for name in ('object-dropper.terrain.skate', 'object-dropper.terrain.json', 'object-dropper.snaps.json'):
                (output/name).unlink(missing_ok=True)
            terrain = []
        try:
            export_bounds(collections, missions_archive(sources), output, Path(work)/'bounds', report)
        except (ValueError, KeyError, IndexError, OSError, struct.error) as error:
            report(f'Object Dropper park volumes: {error}')
            (output/'object-dropper.bounds.json').unlink(missing_ok=True)
    catalog = dict(version=1, categories=listed, tuning=tuning(collections), items=rows, terrain=terrain, missing=missing)
    (output/'object-dropper.json').write_text(json.dumps(catalog, indent=1), encoding='utf-8')
    report(f'Object Dropper: {len(listed)} categories, {len(rows)} props, {len(terrain)} terrain pieces, {len(missing)} without a model')
    return catalog
