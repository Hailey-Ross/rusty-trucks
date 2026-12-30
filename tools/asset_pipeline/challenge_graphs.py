"""Setup export of retail challenge state graphs as data (doc 42, "Challenge state graphs as data"; research b830,
b1114). Each graph vault `data/db/challenge_stategraph/<graph>` becomes `<graph>.json` (states and handlers in disc
order) and `<graph>.chunks` (the handlers' compiled Lua 5.1 chunks, byte-identical to the disc), plus `index.json`.
Anything unexpected fails the export."""
import hashlib
import json
import shutil
import struct
from pathlib import Path

from .vlt import hash64

FORMAT = 'skate3rust.challenge-graphs'
VERSION = 1
FOLDER = 'data/db/challenge_stategraph/'

GRAPH_CLASS = 'Hash_3EACD8F6F7B31F63'     # challenge_stategraph
STATE_CLASS = 'Hash_2DEE2B54D25C86C4'     # challenge_states
HANDLER_CLASS = 'Hash_038FA43A118377A5'   # challenge_messagehandlers
GRAPH_STATES = 'Hash_3CB7BA2AFC9BDE42'
STATE_HANDLERS = 'Hash_810394ECEFE7E48B'
MESSAGE_ID = 'Hash_6931057318D2132E'
HANDLER_BLOB = 'Hash_C3CD4B4183274819'    # (u32 size, u32 offset into the graph .bin)
NAME_HASHED = 'Hash_942AB8AEE4B414ED'

LUA_HEADER = b'\x1bLuaQ\x00\x01\x04\x04\x04\x04\x00'

# Message ids seen on the disc, named from tools/ghidra/skate3-tu3 (cMsg<Name>, lowercased); each matches its handlers' Name.
MESSAGES = {
    0x0181120D: 'additionalhullloadcomplete', 0x03561D20: 'hudloaded', 0x04F30678: 'createaspotnexthighscore',
    0x112AD959: 'terminatechallenge', 0x11474FFA: 'skaterpushed', 0x13A63736: 'skateroffboard',
    0x157EF735: 'speechended', 0x1900A023: 'skaterteleportcomplete', 0x1CFE4364: 'restartchallenge',
    0x1E053B88: 'hudcontinue', 0x1E32BC46: 'bonesbroken', 0x1E67A70F: 'leftobjectivescoringboundary',
    0x236A2BD8: 'challengeassetloadcomplete', 0x23836CA7: 'presentationeventgroupfinished',
    0x23B59DD1: 'teleportersignup', 0x276BD7E6: 'localchasestart', 0x2DB67C46: 'objectivefailed',
    0x2F20384B: 'hudgotohighlightreel', 0x2FA1E82C: 'usemarker', 0x33B34DCC: 'aircompleted',
    0x3AFB7BB6: 'hudcomplete', 0x3B6D3FD6: 'securityexitnoskate', 0x421335B9: 'hudpopupoption',
    0x43B8EC96: 'reevaluateserviceprereqs', 0x49F84DD6: 'linetimerstarted', 0x4DDC96D7: 'votingcomplete',
    0x4E787322: 'skatermoving', 0x4EDC56C2: 'hudno', 0x524CEAAC: 'allobjectivecomplete', 0x57C8B663: 'wipeoutover',
    0x5EAD1B62: 'triggerentercollision', 0x62730BA6: 'highlightreelcomplete', 0x67D6355C: 'stateexit',
    0x69572ED6: 'timerexpired', 0x698FBDBD: 'localchaseend', 0x77D22733: 'playerradiusexit',
    0x781C092D: 'sequencecomplete', 0x7BC66040: 'wipeout', 0x82B365C4: 'serviceended',
    0x85DA01E5: 'abandonchallenge', 0x85DBB90D: 'objectivepointsadded', 0x87C41BFA: 'linetimerexpired',
    0x88097030: 'teleporttransitionfinished', 0x95C091D3: 'nischallengenotify', 0x95DDC337: 'hudgotocaseditor',
    0xA496070A: 'simulplaycomplete', 0xAAA4133B: 'wipeoutalmostover', 0xABE4B475: 'grindcompleted',
    0xACAEBECE: 'fmvfinishedplaying', 0xAE2B908E: 'playerdisconnected', 0xB17FDD0C: 'hudretry',
    0xB4E53017: 'transitionendcomplete', 0xBACCD82A: 'serviceabouttoend', 0xBB20F85F: 'gotonlinescore',
    0xBEBF72F8: 'securityenternoskate', 0xC075F1A5: 'objectivecomplete', 0xC2D14440: 'niscomplete',
    0xC764066A: 'servicerequested', 0xCBDF9226: 'onlinesynccomplete', 0xD70D9C19: 'worldpainterservicenotification',
    0xD76179B3: 'sequencebegin', 0xDDE14F6B: 'worldpainterleftservicenotification',
    0xDEFDE948: 'exitdiscoveryvolume', 0xE018139F: 'additionalhullunloadcomplete',
    0xE3DF06AE: 'didnotgetenoughpoints', 0xE4A8382F: 'hudyes', 0xE5A257C2: 'effectfinished',
    0xE63BD84D: 'skateronboard', 0xE83EF4D2: 'updatesimulplayscore', 0xE84A37DE: 'playerradiusenter',
    0xE961529A: 'triggerexitcollision', 0xEBBB2403: 'skatercreated', 0xF0D714B1: 'stateenter',
    0xF84E02F8: 'boundarytriggered', 0xF90E4922: 'setmarker',
}


class GraphError(ValueError):
    pass


def _key_hash(key):
    return int(key[5:], 16) if key.startswith('Hash_') else hash64(key)


def _name(fields):
    value = fields.get('Name') or fields.get(NAME_HASHED)
    return (value or {}).get('data') or None


def _refs(field, cls, where):
    """Keys of an Attrib::RefSpec array whose items are (class u64, key u64, ...); every item must be of `cls`."""
    if field is None:
        return []
    out = []
    if (field.get('type') or '').startswith('Attrib::Gen::ClassRefSpec_'):
        # The class is the type's: each item is (key u64, 0).
        return [struct.unpack_from('>Q', bytes.fromhex(item), 0)[0] for item in (field.get('array') or {}).get('items') or []]
    for item in (field.get('array') or {}).get('items') or []:
        item_cls, key = struct.unpack_from('>QQ', bytes.fromhex(item), 0)
        if item_cls != _key_hash(cls):
            raise GraphError(f'{where}: reference to class {item_cls:016X}')
        out.append(key)
    return out


def graph(name, rows, binary, classes=(GRAPH_CLASS, STATE_CLASS, HANDLER_CLASS, STATE_HANDLERS), by_hash=None):
    """(graph json, chunks bytes) of graph `name` from its vault's converted rows and the raw .bin bytes. `classes` =
    (graph, state, handler class names, the state's handler list field); world_scripts.py passes the worldscripting ones."""
    GRAPH_CLASS, STATE_CLASS, HANDLER_CLASS, STATE_HANDLERS = classes
    if by_hash is None:
        by_hash = {(r['class'], _key_hash(r['key'])): r for r in rows}
    own = by_hash.get((GRAPH_CLASS, hash64(name)))
    if own is None:
        raise GraphError(f'{name}: no graph row')
    chunks = bytearray()
    states = []
    for state_key in _refs(own['fields'].get(GRAPH_STATES), STATE_CLASS, name):
        state = by_hash.get((STATE_CLASS, state_key))
        if state is None:
            raise GraphError(f'{name}: state {state_key:016X} not in the vault')
        state_name = _name(state['fields'])
        if not state_name:
            raise GraphError(f'{name}: state {state_key:016X} without a name')
        where = f'{name}.{state_name}'
        handlers = []
        for handler_key in _refs(state['fields'].get(STATE_HANDLERS), HANDLER_CLASS, where):
            handler = by_hash.get((HANDLER_CLASS, handler_key))
            if handler is None:
                raise GraphError(f'{where}: handler {handler_key:016X} not in the vault')
            fields = handler['fields']
            handler_name = _name(fields)
            message_id = int(((fields.get(MESSAGE_ID) or {}).get('data') or '')[:8] or '0', 16)
            message = MESSAGES.get(message_id)
            if message is not None and (handler_name or '').casefold() != message:
                raise GraphError(f'{where}: handler {handler_name} has message id {message_id:08X} ({message})')
            blob = (fields.get(HANDLER_BLOB) or {}).get('data') or ''
            if len(blob) < 16:
                raise GraphError(f'{where}.{handler_name}: no chunk')
            size, offset = struct.unpack_from('>II', bytes.fromhex(blob), 0)
            chunk = binary[offset:offset + size]
            if size < len(LUA_HEADER) or len(chunk) != size:
                raise GraphError(f'{where}.{handler_name}: chunk {offset:#x}+{size} outside the .bin')
            if chunk[:len(LUA_HEADER)] != LUA_HEADER:
                raise GraphError(f'{where}.{handler_name}: chunk header {chunk[:len(LUA_HEADER)].hex()}')
            handlers.append({'message': message, 'message_id': message_id, 'name': handler_name,
                             'offset': len(chunks), 'size': size})
            chunks += chunk
        states.append({'name': state_name, 'handlers': handlers})
    return {'name': name, 'parent': own.get('parent') or None, 'states': states}, bytes(chunks)


def write(graphs, output, report=print):
    """Writes `output` (the challenge_graphs folder) from {name: (graph json, chunks)}; every parent must be a graph."""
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
        (output / f'{name}.chunks').write_bytes(chunks)
        (output / f'{name}.json').write_text(json.dumps(data, indent=1), encoding='utf-8')
        index[name] = {'parent': data['parent'], 'json': f'{name}.json', 'chunks': f'{name}.chunks',
                       'sha256': hashlib.sha256(chunks).hexdigest()}
    (output / 'index.json').write_text(json.dumps({'format': FORMAT, 'version': VERSION, 'graphs': index}, indent=1),
                                       encoding='utf-8')
    handlers = sum(len(s['handlers']) for data, _ in graphs.values() for s in data['states'])
    with_handlers = sum(1 for data, _ in graphs.values() if any(s['handlers'] for s in data['states']))
    unnamed = sum(1 for data, _ in graphs.values() for s in data['states'] for h in s['handlers'] if h['message'] is None)
    report(f'Challenge graphs: {len(graphs)} graphs, {with_handlers} with handlers, {handlers} handler chunks'
           + (f', {unnamed} with an unknown message id' if unnamed else ''))
    return index


def export(game_root, dlc_bigs, work, output, report=print):
    """Reads every challenge_stategraph vault (the disc's db.big first, then the packs; the first copy of a graph is
    kept) and writes `output`."""
    from .teleporters import _sources
    from .vlt import convert
    work = Path(work)
    names_txt = (Path(__file__).resolve().parent / 'names.txt').read_text(encoding='utf-8').splitlines()
    schema = work / 'schema'
    if not (schema / 'data/db/skaterschema.vlt').is_file():
        disc = next(a for _, a in _sources(game_root, ()))
        disc.extract_entries([e for e in disc.entries
                              if Path(e.path).name.lower() in {'skaterschema.bin', 'skaterschema.vlt'}], schema)
    graphs, origin = {}, {}
    for source, archive in _sources(game_root, dlc_bigs):
        entries = {e.path.replace('\\', '/').lower(): e for e in archive.entries}
        for path in sorted(p for p in entries if p.startswith(FOLDER) and p.endswith('.vlt')):
            name = path[len(FOLDER):-4]
            if name in graphs or '/' in name or path[:-4] + '.bin' not in entries:
                continue
            stem = work / 'graphs' / name
            stem.parent.mkdir(parents=True, exist_ok=True)
            stem.with_suffix('.vlt').write_bytes(archive.read(entries[path]))
            binary = archive.read(entries[path[:-4] + '.bin'])
            stem.with_suffix('.bin').write_bytes(binary)
            rows = convert(schema / 'data/db/skaterschema', stem, names_txt)['collections']
            graphs[name] = graph(name, rows, binary)
            origin[name] = source
    if not graphs:
        raise GraphError('no challenge state graphs')
    packs = sorted(n for n, s in origin.items() if s != 'disc')
    if packs:
        report(f"Challenge graphs from packs: {', '.join(packs)}")
    return write(graphs, output, report)
