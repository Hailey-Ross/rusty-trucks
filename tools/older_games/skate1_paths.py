"""The first Skate's recorded rider runs (aipaths.big), rewritten in Skate 3's record layout so one decoder plays both
(docs/hails-additions/65-other-skate-games.md#recorded-runs). One pack per challenge, as Skate 3's.
"""
import struct
from pathlib import Path

from tools.asset_pipeline import living_world_skaters as shared
from tools.older_games.big import OlderBigArchive

ARCHIVE = 'data/big/aipaths.big'
HEADER, NODE, EVENT = 0x50, 0x28, 0x38
NODES_AT = struct.Struct('>II')
START, END = 1, 2
FLIES, AIRBORNE = 1, 4   # an event's flag and a Skate 3 node's
# This game has no such fields: what nearly every line of Skate 3 holds (race, vert and street; any rider).
LINE_FLAGS, ANY_RIDER = 7, 0x3FFFFFFFFFFFFFFF


def event(raw):
    """A started trick in Skate 3's 40 bytes. The trick numbers are the same in both games."""
    yaw, _pitch, trick, _class, flies = struct.unpack_from('>hhhBB', raw, 0x30)
    return raw[:0x24] + struct.pack('>hbB', trick, round(yaw / 180), flies & FLIES)


def path(blob, at):
    """(the 0x60 byte header without offsets, nodes, events, branch groups) of one run."""
    first, count = NODES_AT.unpack_from(blob, at + 0x10)
    nodes, events, flying = [], [], False
    for start in range(at + first, at + first + count * NODE, NODE):
        frames, _, kind, flags = blob[start + 0x24:start + 0x28]
        offset, = struct.unpack_from('>I', blob, start + 0x20)
        index = None
        if kind == START and offset:
            raw = blob[start + offset:start + offset + EVENT]
            index, flying = len(events), bool(raw[0x37] & FLIES)
            events.append(event(raw))
        # This game does not mark the nodes in the air: they are those of a trick with a flight path.
        nodes.append((blob[start:start + 0x20], index, bytes((frames, 0, 0, kind, flags | (AIRBORNE if flying else 0), 0, 0, 0))))
        flying = flying and kind != END
    groups_at, groups = NODES_AT.unpack_from(blob, at + 0x44)
    branches = []
    for group in range(at + groups_at, at + groups_at + groups * shared.BRANCH_GROUP_STRIDE, shared.BRANCH_GROUP_STRIDE):
        offset, n, node = struct.unpack_from('>III', blob, group)
        branches.append((node, n, blob[group + offset:group + offset + n * shared.BRANCH_STRIDE]))
    return blob[at:at + 0x10], blob[at + 0x20:at + 0x40], nodes, events, branches


def convert(blob):
    """One AIPATHDATA object in Skate 3's layout."""
    count, first = struct.unpack_from('>II', blob, 0)
    if first < 8 or first + count * HEADER > len(blob):
        raise ValueError(f'{count} runs at {first:#x} in {len(blob)} bytes')
    headers, body, base = bytearray(), bytearray(), 16 + count * shared.PATH_STRIDE
    for i in range(count):
        key, box, nodes, events, branches = path(blob, first + i * HEADER)
        at, here = 16 + i * shared.PATH_STRIDE, base + len(body)
        events_at, groups_at = here + len(nodes) * shared.NODE_STRIDE, here + len(nodes) * shared.NODE_STRIDE + 40 * len(events)
        for n, (head, index, tail) in enumerate(nodes):
            offset = 0 if index is None else events_at + 40 * index - (here + n * shared.NODE_STRIDE)
            body += head + struct.pack('>I', offset) + tail
        body += b''.join(events)
        lines_at = groups_at + len(branches) * shared.BRANCH_GROUP_STRIDE
        for g, (node, n, raw) in enumerate(branches):
            body += struct.pack('>III', lines_at - (groups_at + g * shared.BRANCH_GROUP_STRIDE), n, node)
            lines_at += len(raw)
        body += b''.join(raw for _, _, raw in branches)
        headers += box + key + struct.pack('>6IQ4i', here - at, len(nodes), 0, groups_at - at if branches else 0,
                                           len(branches), LINE_FLAGS, ANY_RIDER, 0, 0, 0, 0)
    return struct.pack('>IIII', count, 16, 0, 0) + bytes(headers) + bytes(body)


def line_sets(game_root):
    """(ch_<challenge>, file stem, 0, runs) of every file."""
    archive = OlderBigArchive(Path(game_root) / ARCHIVE)
    for entry in sorted(archive.entries, key=lambda e: e.path):
        name = entry.path.replace('\\', '/')
        if name.startswith(shared.CHALLENGE_PATHS) and name.endswith('.rx2'):
            for blob in shared.arena_objects(archive.read(entry)):
                yield 'ch_' + name[len(shared.CHALLENGE_PATHS):-4].replace('followleader', 'follow'), Path(name).stem, 0, convert(blob)


def export(game_root, assets, report=print):
    index, warnings = shared.export_paths(line_sets(game_root), Path(assets) / 'private/living_world/challenge_paths')
    for warning in warnings:
        if ' has tag ' not in warning:   # Skate 3's city names
            report(f'Recorded runs: {warning}')
    report(f"{sum(len(d['paths']) for d in index['districts'].values())} recorded runs in {len(index['districts'])} sets")
    return index
