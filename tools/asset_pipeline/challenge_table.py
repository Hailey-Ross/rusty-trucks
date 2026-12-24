"""Setup export of the challenge state graphs' r0 data (doc 42, "Challenge state graphs as data"; research b1115).

A handler's r0 reads vault fields by hashed name from three provider rows per challenge (the `challenges` row, its
GlobalData row, its LocalData row): the first provider whose CLASS defines the field answers, from its row, then the
parent chain, then the row's layout. This writes `challenge_graphs/data.json`: the classes' field definitions, every
row reachable from the providers (parents, RefSpec targets) with raw field bytes, and per challenge its providers;
plus `challenge_graphs/vaults.bin`, the fixed-up .bin of every vault a row comes from (pointers inside field bytes are
offsets into the row's vault .bin). Struct semantics are not decoded here.
"""
import hashlib
import json
import re
import struct
from pathlib import Path

from .vlt import array_items, hash64, take, unpack, vault

FORMAT = 'skate3rust.challenge-table'
VERSION = 1
DATA = 'data.json'
BINS = 'vaults.bin'

CLASS_KIND = 0x2A7895AC4A876152
ROW_KIND = 0xAD303B8F42B3307E
CHALLENGES = hash64('challenges')
GLOBAL_DATA = 0x24491BF00316AA45   # Attrib::RefSpec -> challenge_global_data
LOCAL_DATA = 0xD7BB2B160CAF8ED6    # AttribSysUtils::tVaultedRefSpec -> challenge_local_data
WORLD = hash64('world')
GRAPH_CLASS = hash64('challenge_stategraph')
TEXT = 'EA::Reflection::Text'
# Types whose value starts with (class u64, key u64) and that r0 pushes as a RefSpec (b1115 section 3).
REF_TYPES = {'Attrib::RefSpec', 'AttribSysUtils::tVaultedRefSpec'} | {
    'Sk8::Challenge::' + t for t in ('tRaceHeatDefinition', 'tRaceLegDefinition', 'tRaceBranchDefinition',
                                     'tRaceGroupDefinition', 'tRaceGateDefinition', 'tRaceMusicPaceDefinition',
                                     'tContestRoundDefinition', 'tOneUpObjectSelectorDefinition')}
KEY_REF_TYPES = {'Attrib::Gen::ClassRefSpec_world': WORLD, 'Attrib::Gen::ClassRefSpec_challenges': CHALLENGES}

LOCAL = 'data/db/challenge_local_data/'
BANKS = 'data/db/challengebanks/'
FRAMEWORK = 'data/db/challenge_local_data_framework'
SKATER_COLLECTIONS = 'data/db/skatercollections'


class TableError(ValueError):
    pass


def _hex(value):
    return f'{value:016X}'


def _names(binary, names):
    strings = set(names)
    strings.update(s[:-1].decode('ascii') for s in re.findall(rb'[A-Za-z_][A-Za-z0-9_:./ -]{1,180}\x00', bytes(binary)))
    return {hash64(s): s for s in strings}


def read_schema(stem, names):
    """{class hash: {'fields': {field hash: definition}, 'layout_size', 'static'}} with every type named."""
    sv, sb, exports = vault(Path(stem))
    lookup = _names(sb, names)
    classes = {}
    for _, kind, _, at in exports:
        if kind != CLASS_KIND:
            continue
        key, _, count, defs, static_size, static, layout = unpack('QIIIIII', sv, at)
        fields = {}
        for i in range(count):
            fkey, typ, offset, size, maximum, flags, alignment = unpack('QQHHHBB', sb, defs + i * 24)
            if typ not in lookup:
                raise TableError(f'class {_hex(key)} field {_hex(fkey)}: type {_hex(typ)} has no name')
            fields[fkey] = {'type': lookup[typ], 'array': bool(flags & 1), 'size': size, 'max': maximum,
                            'flags': flags, 'offset': offset, 'alignment': alignment}
        classes[key] = {'fields': fields, 'layout_size': layout,
                        'static': take(sb, static, static_size).hex().upper() if static_size else None}
    return classes


def _cstring(binary, ptr):
    if not ptr:
        return ''
    end = binary.find(b'\0', ptr)
    if end < 0:
        raise TableError(f'unterminated text at {ptr:#x}')
    return bytes(binary[ptr:end]).decode('utf-8')


def _value(definition, data, pos, binary, inline):
    if definition['array']:
        array = array_items(data, pos, definition['size'], definition['alignment'])
        out = {'type': definition['type'], 'items': array['items']}
        if definition['type'] == TEXT:
            out['text_items'] = [_cstring(binary, struct.unpack_from('>I', bytes.fromhex(i))[0]) for i in array['items']]
        return out
    raw = take(data, pos, min(definition['size'], 4) if inline else definition['size'])
    out = {'type': definition['type'], 'hex': bytes(raw).hex().upper()}
    if definition['type'] == TEXT:
        out['text'] = _cstring(binary, struct.unpack_from('>I', raw)[0])
    return out


def read_rows(stem, classes):
    """(rows, fixed-up .bin) of a collections vault: [(class, key, parent, fields, layout)] keyed by hash."""
    cv, cb, exports = vault(Path(stem))
    rows = []
    for _, kind, _, at in exports:
        if kind != ROW_KIND:
            continue
        key, cls, parent, _, _, count, _, typeslen, layout, _ = unpack('QQQIIIHHII', cv, at)
        if cls not in classes:
            raise TableError(f'row {_hex(key)}: class {_hex(cls)} not in the schema')
        defs = classes[cls]['fields']
        fields, layout_values = {}, {}
        if layout:
            for fkey, d in defs.items():
                if d['flags'] & 2:
                    layout_values[fkey] = _value(d, cb, layout + d['offset'], cb, False)
        entries = at + 48 + typeslen * 8
        for i in range(count):
            pos = entries + i * 16
            fkey, ptr = unpack('QI', cv, pos)
            if fkey not in defs:
                raise TableError(f'row {_hex(cls)}/{_hex(key)}: field {_hex(fkey)} not defined by its class')
            d = defs[fkey]
            if d['size'] <= 4 and not d['array']:
                fields[fkey] = _value(d, cv, pos + 8, cb, True)
            else:
                fields[fkey] = _value(d, cb, ptr, cb, False)
        rows.append((cls, key, parent, fields, layout_values))
    return rows, bytes(cb)


def references(value):
    """(class, key) of each reference a field value holds; null references are skipped."""
    out = []
    raws = value.get('items') if 'items' in value else [value['hex']]
    for raw in raws:
        b = bytes.fromhex(raw)
        if value['type'] in REF_TYPES and len(b) >= 16:
            cls, key = struct.unpack_from('>QQ', b)
        elif value['type'] in KEY_REF_TYPES and len(b) >= 8:
            cls, key = KEY_REF_TYPES[value['type']], struct.unpack_from('>Q', b)[0]
        else:
            continue
        if cls and key:
            out.append((cls, key))
    return out


class Store:
    """Rows by (class, key): `local` (one challenge's vault), then the vault of the row that refers to it (`near`),
    then `shared`, then the local vault named by the key (another challenge's own row, e.g. a lot's params row its
    gaps inherit from). Each row knows its vault index."""

    def __init__(self, shared, local=None, owners=None):
        self.shared, self.local, self.owners = shared, local or {}, owners or {}
        self.by_vault = {r['vault']: rows for rows in self.owners.values() for r in list(rows.values())[:1]}

    def get(self, cls, key, near=None):
        return (self.local.get((cls, key)) or self.by_vault.get(near, {}).get((cls, key))
                or self.shared.get((cls, key)) or self.owners.get(key, {}).get((cls, key)))

    def field(self, cls, key, fkey):
        seen = set()
        while key and (cls, key) not in seen:
            seen.add((cls, key))
            row = self.get(cls, key)
            if row is None:
                return None
            if fkey in row['fields']:
                return row['fields'][fkey]
            key = row['parent']
        return None


def _same(a, b):
    """True / False whether two copies of a row hold the same values; Text compares by its string (offsets differ
    between vaults)."""
    def plain(row):
        return row['parent'], {k: {n: v for n, v in f.items() if not (n == 'hex' and 'text' in f)}
                               for part in ('fields', 'layout') for k, f in row[part].items()}
    return a is b or plain(a) == plain(b)


def _row_json(row):
    out = {'parent': _hex(row['parent']) if row['parent'] else None, 'vault': row['vault'],
           'fields': {_hex(k): row['fields'][k] for k in sorted(row['fields'])}}
    if row['layout']:
        out['layout'] = {_hex(k): row['layout'][k] for k in sorted(row['layout'])}
    return out


def build(classes, shared, locals_by_hash, challenge_keys, names=None):
    """The data.json document and the report lines. `shared`: (class, key) -> row; `locals_by_hash`: hash of a
    local vault's name -> its rows dict; `challenge_keys`: the `challenges` row keys to export."""
    names = names or {}
    used_shared, missing, skipped, challenges, graphs, conflicts = {}, set(), [], {}, set(), set()
    for key in sorted(challenge_keys):
        store = Store(shared, locals_by_hash.get(key), locals_by_hash)
        label = names.get(key, _hex(key))
        providers = [(CHALLENGES, key)]
        if store.get(CHALLENGES, key) is None:
            skipped.append(f'{label}: no challenges row')
            continue
        for fkey, kind in ((GLOBAL_DATA, 'GlobalData'), (LOCAL_DATA, 'LocalData')):
            value = store.field(CHALLENGES, key, fkey)
            refs = references(value) if value else []
            if not refs or store.get(*refs[0]) is None:
                skipped.append(f'{label}: {kind} ' + (f'{_hex(refs[0][0])}/{_hex(refs[0][1])} not found' if refs
                                                         else 'not set'))
                break
            providers.append(refs[0])
        else:
            local_used = set()
            todo, seen = [(ref, None) for ref in providers], set()
            while todo:
                ref, near = todo.pop()
                if ref in seen:
                    continue
                seen.add(ref)
                if ref[0] == GRAPH_CLASS:
                    graphs.add(ref)
                    continue
                row = store.get(*ref, near)
                if row is None:
                    missing.add(ref)
                    continue
                if ref in store.local:
                    local_used.add(ref)
                elif _same(used_shared.setdefault(ref, row), row) is False:
                    conflicts.add(ref)
                if row['parent']:
                    todo.append(((ref[0], row['parent']), row['vault']))
                for value in list(row['fields'].values()) + list(row['layout'].values()):
                    todo.extend((r, row['vault']) for r in references(value))
            rows = {}
            for cls, k in sorted(local_used):
                rows.setdefault(_hex(cls), {})[_hex(k)] = _row_json(store.local[cls, k])
            challenges[_hex(key)] = {'name': names.get(key), 'providers': [[_hex(c), _hex(k)] for c, k in providers],
                                     'rows': rows}
    rows = {}
    for cls, k in sorted(used_shared):
        rows.setdefault(_hex(cls), {})[_hex(k)] = _row_json(used_shared[cls, k])
    used_classes = {CHALLENGES} | {int(c, 16) for c in rows} | {
        int(c, 16) for ch in challenges.values() for c in ch['rows']} | {
        int(p[0], 16) for ch in challenges.values() for p in ch['providers']}
    out_classes = {}
    for cls in sorted(used_classes):
        c = classes[cls]
        fields = {}
        for fkey in sorted(c['fields']):
            d = c['fields'][fkey]
            fields[_hex(fkey)] = {'type': d['type'], 'array': d['array'], 'size': d['size'], 'flags': d['flags']}
            if d['flags'] & 2:
                fields[_hex(fkey)]['layout_offset'] = d['offset']
        out_classes[_hex(cls)] = {'layout_size': c['layout_size'], 'static': c['static'], 'fields': fields}
    doc = {'format': FORMAT, 'version': VERSION, 'classes': out_classes, 'rows': rows,
           'challenges': challenges, 'missing': [[_hex(c), _hex(k)] for c, k in sorted(missing)]}
    local_rows = sum(len(r) for ch in challenges.values() for r in ch['rows'].values())
    report = [f'Challenge table: {len(challenges)} challenges with all three providers, '
              f'{len(used_shared)} shared rows + {local_rows} local rows, {len(out_classes)} classes'
              + (f', {len(graphs)} state graph references (in the graph export)' if graphs else '')
              + (f', {len(missing)} references to rows not in the vaults' if missing else '')
              + (f', {len(conflicts)} rows reached in two vaults (first kept: '
                 + ', '.join(f'{_hex(c)}/{_hex(k)}' for c, k in sorted(conflicts)[:5]) + ')' if conflicts else '')]
    if skipped:
        report.append(f'Challenge table: {len(skipped)} challenges skipped: ' + '; '.join(skipped[:10])
                      + (' ...' if len(skipped) > 10 else ''))
    return doc, report


def write(doc, vault_bins, output, report=print):
    """Writes data.json and vaults.bin into `output` (the challenge_graphs folder, made by challenge_graphs.write).
    `vault_bins`: [(name, bytes)] in vault index order; only vaults some row uses are written."""
    output = Path(output)
    output.mkdir(parents=True, exist_ok=True)
    used = sorted({r['vault'] for cls in doc['rows'].values() for r in cls.values()} | {
        r['vault'] for ch in doc['challenges'].values() for cls in ch['rows'].values() for r in cls.values()})
    remap, vaults, blob = {}, [], bytearray()
    for old in used:
        name, data = vault_bins[old]
        remap[old] = len(vaults)
        vaults.append({'name': name, 'offset': len(blob), 'size': len(data),
                       'sha256': hashlib.sha256(data).hexdigest()})
        blob += data
    for table in [doc['rows']] + [ch['rows'] for ch in doc['challenges'].values()]:
        for cls in table.values():
            for r in cls.values():
                r['vault'] = remap[r['vault']]
    doc = dict(doc, vaults=vaults, bins=BINS)
    (output / BINS).write_bytes(bytes(blob))
    text = json.dumps(doc, separators=(',', ':'), sort_keys=False)
    (output / DATA).write_text(text, encoding='utf-8')
    report(f'Challenge table: {DATA} {len(text) // 1024} KiB, {BINS} {len(blob) // 1024} KiB from {len(vaults)} vaults')
    return doc


def export(game_root, dlc_bigs, work, output, report=print):
    """Reads the challenge banks, the framework, skatercollections and every challenge's local data vault (disc
    first, then the packs; the first copy of a row or vault is kept) and writes `output`."""
    from .teleporters import _sources
    work = Path(work)
    names_txt = (Path(__file__).resolve().parent / 'names.txt').read_text(encoding='utf-8').splitlines()
    schema = work / 'schema'
    if not (schema / 'data/db/skaterschema.vlt').is_file():
        disc = next(a for _, a in _sources(game_root, ()))
        disc.extract_entries([e for e in disc.entries
                              if Path(e.path).name.lower() in {'skaterschema.bin', 'skaterschema.vlt'}], schema)
    classes = read_schema(schema / 'data/db/skaterschema', names_txt)
    if CHALLENGES not in classes:
        raise TableError('no challenges class in the schema')

    shared_paths, local_paths = [], {}
    sources = list(_sources(game_root, dlc_bigs))
    for source, archive in sources:
        entries = {e.path.replace('\\', '/').lower(): e for e in archive.entries}
        for path in sorted(entries):
            if not path.endswith('.vlt') or path[:-4] + '.bin' not in entries:
                continue
            stem = path[:-4]
            if stem.startswith(BANKS) or stem == FRAMEWORK:
                shared_paths.append((source, archive, entries, stem))
            elif stem.startswith(LOCAL) and '/' not in stem[len(LOCAL):]:
                local_paths.setdefault(hash64(stem[len(LOCAL):]), (source, archive, entries, stem))
    shared_paths.sort(key=lambda p: (p[3] == FRAMEWORK))
    for source, archive in sources[:1]:
        entries = {e.path.replace('\\', '/').lower(): e for e in archive.entries}
        if SKATER_COLLECTIONS + '.vlt' in entries and SKATER_COLLECTIONS + '.bin' in entries:
            shared_paths.append((source, archive, entries, SKATER_COLLECTIONS))

    vault_bins = []

    def load(source, archive, entries, stem, folder):
        target = work / folder / f'{len(vault_bins)}'
        target.parent.mkdir(parents=True, exist_ok=True)
        target.with_suffix('.vlt').write_bytes(archive.read(entries[stem + '.vlt']))
        target.with_suffix('.bin').write_bytes(archive.read(entries[stem + '.bin']))
        rows, binary = read_rows(target, classes)
        index = len(vault_bins)
        name = stem[len('data/db/'):] + ('' if source == 'disc' else f' ({source})')
        vault_bins.append((name, binary))
        return {(c, k): {'parent': p, 'fields': f, 'layout': lay, 'vault': index} for c, k, p, f, lay in rows}

    shared = {}
    for source, archive, entries, stem in shared_paths:
        for ref, row in load(source, archive, entries, stem, 'shared').items():
            shared.setdefault(ref, row)
    locals_by_hash = {h: load(*p, 'local') for h, p in local_paths.items()}
    keys = sorted(k for c, k in shared if c == CHALLENGES)
    lookup = {hash64(n): n for n in names_txt if n}
    lookup.update({hash64(p[3][len(LOCAL):]): p[3][len(LOCAL):] for p in local_paths.values()})
    doc, lines = build(classes, shared, locals_by_hash, keys, lookup)
    for line in lines:
        report(line)
    return write(doc, vault_bins, output, report)
