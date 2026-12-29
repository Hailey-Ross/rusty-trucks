"""The Object Dropper catalog: its category tabs (vault class fe_park_categories) and the droppable props of the dynamic
recipe's comps, with one model package holding every prop for the engine to copy from.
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


# The dropper's tuning (research b1172): class objectdropper (record object_spawner, the dropper's own) and
# editor_cursor record objectdropper. Each entry: output key, class, record, field.
TUNING = (
    ('move_speed', 'objectdropper', 'object_spawner', 0xBF2D64741246823F),
    ('elevate_speed', 'objectdropper', 'object_spawner', 0x23E188CB1C0B3760),
    ('radius', 'editor_cursor', 'objectdropper', 0x893DA1B966231D76),
    ('height', 'editor_cursor', 'objectdropper', 0x0B2454C666410860),
)


def tuning(collections):
    """{key: float} for the TUNING fields the vault has (with record inheritance); missing fields are left out."""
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
    catalog = dict(version=1, categories=categories(collections), tuning=tuning(collections), items=rows, missing=missing)
    (output/'object-dropper.json').write_text(json.dumps(catalog, indent=1), encoding='utf-8')
    report(f'Object Dropper: {len(catalog["categories"])} categories, {len(rows)} props, {len(missing)} without a model')
    return catalog
