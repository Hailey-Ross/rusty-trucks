"""San Vanelona: the first Skate's city (the BAM stream) as an engine map.

usage: py -3.13 -m tools.older_games.skate1_map <Skate 1 folder> <work folder> <out .skate>
Parts ported from Skate 3 Remaster's convert_s1.py and s1_sim.py (MIT, docs/licenses/skate-3-remaster-MIT.txt,
Copyright (c) 2026 Skate 3 Remaster contributors).
"""
import json
import struct
import sys
import time
from dataclasses import replace
from pathlib import Path

import numpy as np

from . import skate2_map

DISTRICT, MAP = 'BAM', 'San_Vanelona'
# Where the first lesson starts: fp_u2_tutorial01 is the one entry of tutorial_progress.sp that needs no other.
START = 'suburbs_fp_u2_tutorial_01_SPAWN'
MESH, SPLINES = 0x00080006, 0x00EB0004
HEADER, TREE = 96, 48


def _need(condition, message):
    if not condition:
        raise ValueError(f'Skate 1 collision mesh: {message}')


def _cluster(data, start, end):
    """(one cluster in Skate 3's layout, its unit bytes): Skate 3 has the cluster's size at +8.

    16-bit offsets are unsigned; a cluster with one above 0x7FFF gets 32-bit vertices, which every reader agrees on.
    """
    _need(start + 16 <= end, 'cluster header beyond its span')
    units, unit_bytes, unit_start, normal_start = struct.unpack_from('>4H', data, start)
    count, normals, compression = data[start + 8:start + 11]
    vertex_end = start + 16 + unit_start * 16
    _need(not normals and normal_start == unit_start and vertex_end + unit_bytes <= end, 'invalid cluster spans')
    vertices = data[start + 16:vertex_end]
    if compression == 1:
        _need(12 + count * 6 <= len(vertices), 'vertices run into the units')
        base, offsets = struct.unpack_from('>3i', vertices), struct.unpack_from(f'>{3 * count}H', vertices, 12)
        if max(offsets, default=0) > 0x7FFF:
            compression = 2
            vertices = struct.pack(f'>{3 * count}i', *(base[i % 3] + v for i, v in enumerate(offsets)))
            unit_start = -(-len(vertices) // 16)
            vertices = vertices.ljust(unit_start * 16, b'\0')
    size = -(-(16 + len(vertices) + unit_bytes) // 16) * 16
    _need(size <= 0xFFFF, 'cluster too large for Skate 3')
    head = struct.pack('>5H3B3x', units, unit_bytes, unit_start, unit_start, size, count, 0, compression)
    return (head + vertices + data[vertex_end:vertex_end + unit_bytes]).ljust(size, b'\0'), unit_bytes


def _solid(cluster, unit_bytes, scale, widths):
    """(the cluster without its triangles that have no area, its unit bytes, how many went).

    The disc has a few (42 in the city). The engine refuses them: they have no normal, and nothing can touch them.
    """
    units, _, unit_start = struct.unpack_from('>3H', cluster)
    count, compression = cluster[10], cluster[12]
    if compression == 0:
        points = np.frombuffer(cluster, '>f4', count * 4, 16).reshape(-1, 4)[:, :3].astype(np.float32)
    else:
        if compression == 1:
            whole = np.frombuffer(cluster, '>i4', 3, 16) + np.frombuffer(cluster, '>u2', count * 3, 28).reshape(-1, 3).astype(np.int64)
        else:
            whole = np.frombuffer(cluster, '>i4', count * 3, 16).reshape(-1, 3)
        points = whole.astype(np.float32) * np.float32(scale)
    first = at = 16 + unit_start * 16
    spans = []
    for _ in range(units):
        flags = cluster[at]
        _need(flags & 15 == 1, 'a unit that is not a triangle')
        size = 4 + 3 * (flags >> 5 & 1) + widths[0] * (flags >> 6 & 1) + widths[1] * (flags >> 7)
        spans.append((at, at + size))
        at += size
    _need(at == first + unit_bytes, 'invalid unit stream')
    a, b, c = (points[[cluster[start + i] for start, _ in spans]] for i in (1, 2, 3))
    area = np.cross(b - a, c - a).any(1)
    if area.all():
        return cluster, unit_bytes, 0
    kept = b''.join(cluster[start:end] for (start, end), solid in zip(spans, area) if solid)
    _need(kept, 'a cluster without a solid triangle')
    size = -(-(first + len(kept)) // 16) * 16
    head = struct.pack('>5H', int(area.sum()), len(kept), unit_start, unit_start, size)
    return (head + cluster[10:first] + kept).ljust(size, b'\0'), len(kept), int((~area).sum())


def clustered_mesh(data):
    """A Skate 1 collision mesh in Skate 3's layout. The tree stays as it is: the engine builds its own."""
    _need(len(data) >= HEADER + TREE, 'too small')
    # Pointers count from the arena; the tree sits right behind the header.
    origin = struct.unpack_from('>I', data, 0x30)[0] - HEADER
    table = struct.unpack_from('>I', data, 0x34)[0] - origin
    count, most, units, most_units = struct.unpack_from('>4I', data, 0x38)
    size, branches = struct.unpack_from('>I', data, 0x4C)[0], struct.unpack_from('>I', data, HEADER + 4)[0]
    _need(count and HEADER + TREE + branches * 32 <= table and table + 4 * count <= size <= len(data), 'invalid header')
    offsets = [*struct.unpack_from(f'>{count}I', data, table), size]
    _need(offsets[0] >= table + 4 * count and all(a < b for a, b in zip(offsets, offsets[1:])), 'invalid cluster table')
    scale = struct.unpack_from('>f', data, 0x48)[0]
    clusters, flat = [], 0
    for a, b in zip(offsets, offsets[1:]):
        *cluster, gone = _solid(*_cluster(data, a, b), scale, data[0x57:0x59])
        clusters.append(cluster)
        flat += gone
    tree = bytearray(data[HEADER:table])
    struct.pack_into('>I', tree, 0, HEADER + TREE if branches else 0)
    starts = [-(-(table + 4 * count) // 16) * 16]
    for cluster, _ in clusters:
        starts.append(starts[-1] + len(cluster))
    head = bytearray(data[:0x20]) + bytes(HEADER - 0x20)
    struct.pack_into('>I', head, 0x24, max(b for _, b in clusters).bit_length() + 1 + count.bit_length())
    struct.pack_into('>I', head, 0x28, struct.unpack_from('>I', data, 0x28)[0] - flat)
    struct.pack_into('>2I4s2s2s4I', head, 0x30, HEADER, table, data[0x48:0x4C], data[0x50:0x52], data[0x57:0x59],
                     count, most, units - flat, most_units)
    struct.pack_into('>I4x2I', head, 0x50, starts[-1], 0x80000000, count.bit_length())
    listing = struct.pack(f'>{count}I', *starts[:-1])
    return (bytes(head + tree) + listing).ljust(starts[0], b'\0') + b''.join(c for c, _ in clusters)


def simulation(data):
    """(an arena with this one's solid collision and grind splines, or None; how many trigger volumes it leaves out)."""
    count, table = struct.unpack_from('>I', data, 0x20)[0], struct.unpack_from('>I', data, 0x30)[0]
    sections = [struct.unpack_from('>6I', data, table + 24 * i) for i in range(count)]
    dropped = skate2_map.triggers(data, MESH)
    kept, mesh = [], 0
    for offset, _, size, _, _, kind in sections:
        body = bytes(data[offset:offset + size])
        if kind == MESH:
            if mesh not in dropped:
                kept.append((kind, clustered_mesh(body)))
            mesh += 1
        elif kind == SPLINES:
            kept.append((kind, body))
    if not kept:
        return None, len(dropped)
    out, records = bytearray(b'\x89RW4xb2'.ljust(0x40, b'\0')), b''
    for kind, body in kept:
        records += struct.pack('>6I', len(out), 0, len(body), 0, 0, kind)
        out += body.ljust(-(-len(body) // 16) * 16, b'\0')
    struct.pack_into('>I', out, 0x20, len(kept))
    struct.pack_into('>I', out, 0x30, len(out))
    return bytes(out) + records, len(dropped)


def split(assets):
    """({'Pres': models and textures, 'Sim': collision and rails}, trigger volumes left out).

    Most of the city's collision and all of its rails sit in the model arenas.
    """
    from skate3_streams import ASSET_TYPE_MODEL, ASSET_TYPE_SIMULATION
    drawn, solid, dropped = [], [], 0
    for asset in assets:
        kind = asset.record.asset_type
        if kind != ASSET_TYPE_SIMULATION:
            drawn.append(asset)
        if kind in (ASSET_TYPE_SIMULATION, ASSET_TYPE_MODEL):
            data, triggers = simulation(asset.data)
            dropped += triggers
            if data:
                solid.append(replace(asset, record=replace(asset.record, asset_type=ASSET_TYPE_SIMULATION), data=data))
    return {'Pres': drawn, 'Sim': solid}, dropped


def start_of(folder):
    """The authored start: (position, heading)."""
    from tools.asset_pipeline.dlc import sim_locations
    from tools.asset_pipeline.map_starts import heading
    matrix = dict(sim_locations((Path(folder) / f'{DISTRICT}.loc').read_bytes()))[START]
    return tuple(matrix[3][:3]), heading(matrix[2])


def convert(game, work, output, report=print):
    """Writes the map to `output`; `work` must not exist yet and is left for the caller to remove."""
    started = time.perf_counter()
    step = lambda text: report(f'{MAP}: {text} ({time.perf_counter() - started:.0f} s)')
    for path in (skate2_map.TOOLS / 'vendor/utt', skate2_map.MAP_TOOLS):
        if str(path) not in sys.path:
            sys.path.insert(0, str(path))
    import build_retail_collision_archive as archive
    import prepare_hawaiian_dream as prep
    from tools.asset_pipeline.map_writer import write
    from . import skate1_materials as materials, skate1_streams as streams
    work, output = Path(work), Path(output)
    folder = next(Path(game).rglob(f'{DISTRICT}.xsf')).parent
    ramp = materials.light_ramp(next(Path(game).rglob('skater.vlt')))
    start, heading = start_of(folder)
    work.mkdir(parents=True)
    assets, far = streams.load(folder, DISTRICT)
    kinds, dropped = split(assets)
    del assets
    step(f'read the disc, {far} low-detail assets and {dropped} trigger volumes left out')
    with materials.installed(prep), streams.served(prep, kinds):
        path = prep.prepare(
            stream_directory=folder, output_root=work / 'intermediate', utt_root=skate2_map.TOOLS / 'vendor/utt',
            district_name=DISTRICT, map_name=MAP, package_name='Skate owned disc', cache_format='skate3-rust-map-v1',
            raw_texture_cache=True, write_render_sources=False)
    kinds.clear()
    step('prepared')
    manifest = json.loads(path.read_text(encoding='utf-8'))
    missing = materials.prune_missing(manifest)
    materials.finish(manifest, path.parent)
    pages = materials.bake_lightmaps(manifest, path.parent, ramp)
    path.write_text(json.dumps(manifest), encoding='utf-8')
    del manifest
    step(f'{pages} light pages, textures not on the disc: {missing}')
    solid = archive.build_archive(path, work / 'collision.rwcmset')
    step(f"{solid['meshes']} collision meshes, {solid['triangles']} triangles")
    output.parent.mkdir(parents=True, exist_ok=True)
    write(path, output, work / 'collision.rwcmset', lambda _: None, prepared_spawn=start, prepared_heading=heading)
    step(f'wrote {output.stat().st_size} bytes')


if __name__ == '__main__':
    convert(*map(Path, sys.argv[1:4]))
