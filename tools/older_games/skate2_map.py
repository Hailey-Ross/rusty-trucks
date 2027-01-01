"""New San Vanelona: Skate 2's city (the BAM district of worldbam.big) as an engine map.

usage: py -3.13 -m tools.older_games.skate2_map <Skate 2 folder> <work folder> <out .skate>
Parts ported from Skate 3 Remaster's convert_s2.py (MIT, docs/licenses/skate-3-remaster-MIT.txt, Copyright (c) 2026
Skate 3 Remaster contributors).
"""
import json
import struct
import sys
import time
from contextlib import contextmanager
from pathlib import Path

from .big import open_big

TOOLS = Path(__file__).resolve().parents[1]
MAP_TOOLS = TOOLS / 'vendor/university/tools/vanilla_map_extraction/tools'
DISTRICT, MAP, START = 'BAM', 'New_San_Vanelona', 'J_Gamestart'
# World pieces the disc keeps as mission packages, drawn into the city (the choice is Skate 3 Remaster's, stages.py):
# the GvR course and the Training Facility's outside.
PIECES = ('GVR', 'TrainingFacilityExteriorNew_10')
COLLISION_OBJECT, VOLUME, CLUSTERED_MESH = 0x00EB000A, 0x00080001, 6


def triggers(rx2, mesh_type):
    """Indices of the collision meshes only trigger volumes own; Skate 2's skaters ride through those."""
    count, table = struct.unpack_from('>I', rx2, 0x20)[0], struct.unpack_from('>I', rx2, 0x30)[0]
    records = [struct.unpack_from('>6I', rx2, table + i * 24) for i in range(count)]
    owners = {}
    for offset, *_, kind in records:
        if kind != COLLISION_OBJECT:
            continue
        owner, _, _, volume = struct.unpack_from('>4I', rx2, offset)
        if volume >= count or records[volume][5] != VOLUME:
            continue
        shape, mesh = struct.unpack_from('>2I', rx2, records[volume][0] + 0x40)
        if shape == CLUSTERED_MESH and mesh < count and records[mesh][5] == mesh_type:
            owners.setdefault(mesh, set()).add(owner != 0)
    return {i for i, r in enumerate(r for r in range(count) if records[r][5] == mesh_type) if owners.get(r) == {True}}


@contextmanager
def skate2_collision():
    """16-bit vertex offsets are unsigned in Skate 2's collision; the shared decoder reads them signed."""
    import retail_collision_mesh as rcm
    before = rcm._decode_vertices

    def decode(cluster, count, compression, granularity, end):
        if compression != 1:
            return before(cluster, count, compression, granularity, end)
        at = rcm.CLUSTER_HEADER_SIZE
        if at + 12 + count * 6 > end:
            raise ValueError('16-bit compressed vertex extends into the unit stream')
        base = struct.unpack_from('>3i', cluster, at)
        values = struct.unpack_from(f'>{count * 3}H', cluster, at + 12)
        return [tuple(rcm._f32((base[a] + values[i + a]) * granularity) for a in range(3)) for i in range(0, count * 3, 3)]
    rcm._decode_vertices = decode
    try:
        yield
    finally:
        rcm._decode_vertices = before


def drop_triggers(manifest, root, mesh_type):
    """Takes the trigger volumes out of the manifest and returns the archive builder's section filter."""
    import build_retail_collision_archive as archive
    skip, every = {}, archive.collision_sections
    for asset in manifest['simulation_assets']:
        if asset.get('collision_meshes'):
            rx2 = (root / asset['rx2'].replace('\\', '/')).read_bytes()
            found = triggers(rx2, mesh_type)
            if found:
                skip[rx2] = found
                asset['collision_meshes'] = [m for i, m in enumerate(asset['collision_meshes']) if i not in found]
    return (lambda rx2: [s for i, s in enumerate(every(rx2)) if i not in skip.get(rx2, ())]), sum(map(len, skip.values()))


def read_stream(big, folder, out):
    """Writes a stream folder's files from an archive into `out`."""
    prefix, found = f'{folder}/'.lower(), False
    out.mkdir(parents=True)
    for entry in big.entries:
        if entry.path.replace('\\', '/').lower().startswith(prefix):
            (out / Path(entry.path).name).write_bytes(big.read(entry))
            found = True
    if not found:
        raise RuntimeError(f'This copy of Skate 2 has no {folder}')


@contextmanager
def with_pieces(prep, folders):
    """The city's streams followed by those of the packages in `folders`."""
    before = prep.load_district_stream
    prep.load_district_stream = lambda directory, kind, district: [
        *before(directory, kind, district), *(asset for folder in folders for asset in before(folder, kind, folder.name))]
    try:
        yield
    finally:
        prep.load_district_stream = before


def start_of(stream):
    """The authored start: (position, heading) of where a Skate 2 career starts (its front end location `gamestart`, by Slappy's)."""
    from tools.asset_pipeline.dlc import sim_locations
    from tools.asset_pipeline.map_starts import heading
    matrix = dict(sim_locations((stream / f'{DISTRICT}_Sim.loc').read_bytes()))[START]
    return tuple(float(v) for v in matrix[3][:3]), heading(matrix[2])


def convert(game, work, output, report=print):
    """Writes the map to `output`; `work` must not exist yet and is left for the caller to remove."""
    started = time.perf_counter()
    step = lambda text: report(f'{MAP}: {text} ({time.perf_counter() - started:.0f} s)')
    for path in (TOOLS / 'vendor/utt', MAP_TOOLS):
        if str(path) not in sys.path:
            sys.path.insert(0, str(path))
    import build_retail_collision_archive as archive
    import prepare_hawaiian_dream as prep
    from tools.asset_pipeline.map_writer import write
    from . import skate2_materials as materials
    big = open_big(next(Path(game).rglob('worldbam.big')))
    stream = Path(work) / 'stream' / DISTRICT
    read_stream(big, f'data/content/world/stream/{DISTRICT}', stream)
    missions = open_big(next(Path(game).rglob('missions.big')))
    pieces = [Path(work) / 'pieces' / name for name in PIECES]
    for piece in pieces:
        read_stream(missions, f'data/content/missions/{piece.name}', piece)
    start, heading = start_of(stream)
    step('read the disc')
    with materials.installed(prep), with_pieces(prep, pieces), skate2_collision():
        path = prep.prepare(
            stream_directory=stream, output_root=Path(work) / 'intermediate', utt_root=TOOLS / 'vendor/utt',
            district_name=DISTRICT, map_name=MAP, package_name='Skate 2 owned disc', cache_format='skate3-rust-map-v1',
            allow_material_import_order_fallback=True, raw_texture_cache=True, write_render_sources=False,
            texture_stream_names=('Tex',) if any(stream.glob('cTex_*.xsf')) else ())
    step('prepared')
    manifest = json.loads(path.read_text(encoding='utf-8'))
    missing = materials.prune_missing(manifest)
    pages = materials.bake_lightmaps(manifest, path.parent)
    sections, dropped = drop_triggers(manifest, path.parent, archive.RX2_COLLISION_TYPE)
    path.write_text(json.dumps(manifest), encoding='utf-8')
    del manifest
    step(f'{pages} light pages, {dropped} trigger volumes left out, textures not on the disc: {missing}')
    every, archive.collision_sections = archive.collision_sections, sections
    try:
        solid = archive.build_archive(path, Path(work) / 'collision.rwcmset')
    finally:
        archive.collision_sections = every
    step(f"{solid['meshes']} collision meshes, {solid['triangles']} triangles")
    Path(output).parent.mkdir(parents=True, exist_ok=True)
    write(path, Path(output), Path(work) / 'collision.rwcmset', lambda _: None, prepared_spawn=start, prepared_heading=heading)
    step(f'wrote {Path(output).stat().st_size} bytes')


if __name__ == '__main__':
    convert(*map(Path, sys.argv[1:4]))
