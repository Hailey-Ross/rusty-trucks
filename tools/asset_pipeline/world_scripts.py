"""Setup export of retail world scripts as data (doc 42, "World scripts"; research b1192). The disc's
`data/db/skatercollections` vault holds them as a second state graph system: `worldscripting_definition` rows (a
script such as `hom_indu_02`, its parent and its graphs), `worldscripting_stategraph` rows (`<definition>/<event>`,
plus `default`), states and handlers whose Lua 5.1 chunks sit in the vault's .bin. Each graph becomes
`<definition>/<event>.json` + `.chunks` (the challenge graph format, challenge_graphs.py), with `index.json` listing
graphs and definitions. Every handler's `h_<hex>` global must be hash64 of its row path. A definition's hull in
missions.big (same name) adds its places (research b1193): `instances` (0xEB0029 WORLDSCRIPTINSTANCEDATA, keyed by
the volume guid that WorldScriptCommand sends: box, transform, graphs, parameters), `locators` (0xEB0009, the names
Location.GetTransform looks up) and `splines` (0xEB0004, keyed by the record key a parameter holds; raw 0x90-byte
segments as 36 floats, their evaluator is not ported). Anything unexpected fails."""
import hashlib
import json
import shutil
import struct
from pathlib import Path

from .challenge_graphs import GraphError, _key_hash, _name, _refs, graph
from .vlt import hash64

INSTANCE, LOCATORS, SPLINE = 0xEB0029, 0xEB0009, 0xEB0004
SEGMENT = 0x90

FORMAT = 'skate3rust.world-scripts'
VERSION = 1
VAULT = 'data/db/skatercollections'
DEFINITION = 'Hash_412419E17BEE2E75'   # worldscripting_definition
# worldscripting_stategraph, _state, _handler, and the state's handler list field
CLASSES = ('Hash_647CCF0D15C6E30B', 'Hash_CEE2FDD53FEBFED8', 'Hash_9BBB506A777245F5', 'Hash_2CCC81EDC5EC2AAA')
# Definition rows carry no name field; their keys are matched by hash against these and the graphs' prefixes.
FOLDERS = ('default', 'challenges', 'hall_of_meats', 'main', 'tutorials', 'skate_school', 'test')
DEFINITION_GRAPHS = 'Hash_D2A97E4E6EC0B059'   # ClassRefSpec array of worldscripting_stategraph


def _handler_keys(by_hash, data):
    """The handler row keys of a graph's states, in the order graph() lists them."""
    graph_cls, state_cls, handler_cls, handler_field = CLASSES
    own = by_hash[(graph_cls, data['key'])]
    out = []
    for state_key in _refs(own['fields'].get('Hash_3CB7BA2AFC9BDE42'), state_cls, data['name']):
        state = by_hash[(state_cls, state_key)]
        out.extend(_refs(state['fields'].get(handler_field), handler_cls, data['name']))
    return out


def scripts(rows, binary):
    """({graph name: (json, chunks)}, {definition: {parent, graphs}}) from the converted skatercollections rows."""
    graph_cls = CLASSES[0]
    by_hash = {(r['class'], _key_hash(r['key'])): r for r in rows}
    names = {}
    for r in rows:
        if r['class'] == graph_cls:
            key = _key_hash(r['key'])
            names[key] = 'default' if key == hash64('default') else _name(r['fields'])
            if not names[key] or hash64(names[key]) != key:
                raise GraphError(f'graph {key:016X}: name {names[key]!r} does not hash to its key')
    known = {hash64(n): n for n in FOLDERS + tuple(n.split('/')[0] for n in names.values())}
    graphs = {}
    for key, name in sorted(names.items(), key=lambda kv: kv[1]):
        data, chunks = graph(name, rows, binary, CLASSES, by_hash)
        data['key'] = key
        data['parent'] = data['parent'] and known.get(_key_hash(data['parent']), data['parent'])
        keys = _handler_keys(by_hash, data)
        handlers = [h for s in data['states'] for h in s['handlers']]
        for key, h in zip(keys, handlers, strict=True):
            tag = b'h_%016X' % key
            chunk = chunks[h['offset']:h['offset'] + h['size']]
            if tag not in chunk and tag.lower() not in chunk:
                raise GraphError(f'{name}.{h["name"]}: chunk does not define h_{key:016X}')
            h['key'] = f'{key:016X}'
        del data['key']
        graphs[name] = (data, chunks)
    definitions = {}
    for r in rows:
        name = known.get(_key_hash(r['key']))
        if r['class'] != DEFINITION or name == 'default':
            continue
        if name is None:
            raise GraphError(f'definition {r["key"]}: unknown name')
        refs = _refs(r['fields'].get(DEFINITION_GRAPHS), graph_cls, name)
        missing = [f'{k:016X}' for k in refs if k not in names]
        if missing:
            raise GraphError(f'{r["key"]}: graphs {missing} not in the vault')
        parent = r.get('parent') or None
        definitions[name] = {'parent': parent and known.get(_key_hash(parent), parent), 'graphs': [names[k] for k in refs]}
    return graphs, definitions


def _cstring(raw, at, end):
    stop = raw.find(b'\0', at, end)
    if stop < 0:
        raise GraphError(f'unterminated name at {at:#x}')
    return raw[at:stop].decode('utf-8')


def places(arena, graph_keys, found):
    """Adds one hull arena's world script instances, locators and splines to `found`."""
    from .dynamic_props import matrix, sections
    from .teleports import location_records
    for base, _, size, _, _, kind in sections(arena):
        end = base + size
        if kind == SPLINE:
            # A container (b1206): u16 version, u16 spline count, u32 total segments, u32 entry table, u32 segment data;
            # each 32-byte entry: key, guid, a word, its first and last (inclusive) segment offsets, a word.
            splines = struct.unpack_from('>H', arena, base + 2)[0]
            total, table, start = struct.unpack_from('>III', arena, base + 4)
            if not splines or not total or table + splines * 32 > start or base + start + total * SEGMENT > end:
                raise GraphError(f'spline record at {base:#x}: {splines} splines, {total} segments at {start:#x} overrun {size:#x}')
            expect, counted = start, 0
            for e in range(splines):
                key, guid = struct.unpack_from('>QQ', arena, base + table + e * 32)
                first, last = struct.unpack_from('>II', arena, base + table + e * 32 + 20)
                if first != expect or last < first or (last - first) % SEGMENT:
                    raise GraphError(f'spline {key:016X}: segments {first:#x}..{last:#x} do not follow {expect:#x}')
                count = (last - first) // SEGMENT + 1
                segments = [list(struct.unpack_from('>36f', arena, base + first + i * SEGMENT)) for i in range(count)]
                found['splines'].setdefault(f'{key:016X}', {'guid': f'{guid:016X}', 'segments': segments})
                expect, counted = last + SEGMENT, counted + count
            if counted != total:
                raise GraphError(f'spline record at {base:#x}: entries cover {counted} of {total} segments')
        elif kind == INSTANCE:
            guid = struct.unpack_from('>Q', arena, base + 0xA8)[0]
            _, table, count, params, param_count, name = struct.unpack_from('>6I', arena, base + 0xB8)
            if base + max(table + count * 16, params + param_count * 12, name) > end:
                raise GraphError(f'instance {guid:016X}: tables overrun {size:#x}')
            graphs = {}
            for i in range(count):
                key, event = struct.unpack_from('>QQ', arena, base + table + i * 16)
                if key not in graph_keys:
                    raise GraphError(f'instance {guid:016X}: graph {key:016X} is not exported')
                graphs[graph_keys[key]] = f'{event:016X}'
            values = {}
            for i in range(param_count):
                label, at, items = struct.unpack_from('>III', arena, base + params + i * 12)
                group = values.setdefault(_cstring(arena, base + label, end), {})
                for j in range(items):
                    # flags = u16 type, s16 index (b1206): index 0xFFFF a scalar, else the element's slot of an array
                    # whose items share the name (82D00E28 builds a table with Count).
                    value, flags, field = struct.unpack_from('>QII', arena, base + at + j * 16)
                    field_name, item = _cstring(arena, base + field, end), {'value': f'{value:016X}', 'flags': flags}
                    if flags & 0xFFFF == 0xFFFF:
                        group[field_name] = item
                    elif isinstance(group.get(field_name), dict):
                        raise GraphError(f'instance {guid:016X}: {field_name} is both a field and an array')
                    else:
                        group.setdefault(field_name, []).append(item)
            full = _cstring(arena, base + name, end)
            found['instances'][f'{guid:016X}'] = {
                'name': full.split('_0x', 1)[0], 'transform': matrix(arena, base + 0x40).tolist(),
                'box': [list(struct.unpack_from('>3f', arena, base + 0x80)),
                        list(struct.unpack_from('>3f', arena, base + 0x90))],
                'graphs': graphs, 'parameters': values}
    for record in location_records(arena):
        found['locators'].setdefault(record['locator'], record['matrix'])


def write(graphs, definitions, output, report=print, found=None):
    for name, (data, _) in graphs.items():
        if data['parent'] is not None and data['parent'] not in graphs:
            raise GraphError(f'{name}: parent {data["parent"]} is not a graph')
    output = Path(output)
    if output.exists():
        shutil.rmtree(output)
    output.mkdir(parents=True)
    index = {}
    for name in sorted(graphs):
        data, chunks = graphs[name]
        path = output / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.with_name(path.name + '.chunks').write_bytes(chunks)
        path.with_name(path.name + '.json').write_text(json.dumps(data, indent=1), encoding='utf-8')
        index[name] = {'parent': data['parent'], 'json': f'{name}.json', 'chunks': f'{name}.chunks',
                       'sha256': hashlib.sha256(chunks).hexdigest()}
    found = found or {'instances': {}, 'locators': {}, 'splines': {}}
    (output / 'index.json').write_text(json.dumps({'format': FORMAT, 'version': VERSION, 'graphs': index,
                                                   'definitions': definitions, **found}, indent=1),
                                       encoding='utf-8')
    handlers = sum(len(s['handlers']) for data, _ in graphs.values() for s in data['states'])
    report(f'World scripts: {len(definitions)} definitions, {len(graphs)} graphs, {handlers} handler chunks, '
           f'{len(found["instances"])} instances, {len(found["locators"])} locators, {len(found["splines"])} splines')
    return index


def export(game_root, dlc_bigs, work, output, report=print):
    """Reads the disc's skatercollections vault and writes `output` (assets/private/world_scripts)."""
    from .teleporters import _sources
    from .vlt import convert
    work = Path(work)
    names_txt = (Path(__file__).resolve().parent / 'names.txt').read_text(encoding='utf-8').splitlines()
    disc = next(a for _, a in _sources(game_root, ()))
    wanted = {'data/db/skaterschema.bin', 'data/db/skaterschema.vlt', VAULT + '.bin', VAULT + '.vlt'}
    entries = [e for e in disc.entries if e.path.replace('\\', '/').lower() in wanted]
    if len(entries) != len(wanted):
        raise GraphError('skatercollections or skaterschema missing on the disc')
    disc.extract_entries(entries, work, overwrite=True)
    binary = (work / (VAULT + '.bin')).read_bytes()
    rows = convert(work / 'data/db/skaterschema', work / VAULT, names_txt)['collections']
    graphs, definitions = scripts(rows, binary)
    if not definitions:
        raise GraphError('no world script definitions')
    from .map_volumes import stream_arenas
    from .teleporters import MISSIONS
    graph_keys = {hash64(name): name for name in graphs}
    found = {'instances': {}, 'locators': {}, 'splines': {}}
    for source, archive in _sources(game_root, dlc_bigs):
        hulls = {}
        for e in archive.entries:
            path = e.path.replace('\\', '/').lower()
            hull = path.split('/')[3] if path.startswith(MISSIONS) and path.count('/') == 4 else ''
            # The park tutorials place scripted objects with no definition of their own.
            if hull in definitions or hull.startswith('tut_park_'):
                hulls.setdefault(hull, []).append(e)
        for hull, hull_entries in sorted(hulls.items()):
            archive.extract_entries(hull_entries, work / 'hulls', overwrite=True)
            for _, _, arena in stream_arenas(work / 'hulls' / MISSIONS / hull):
                places(arena, graph_keys, found)
    return write(graphs, definitions, output, report, found)
