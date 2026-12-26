"""Challenge hulls (missions.big `<hull>/cPres_Global.xsf` + `cSim_Global.xsf`): the contest and challenge courses as
small maps with render data, collision and grind rails, written as `hulls/<hull>.skate`. Research b1160; doc 42
"Challenge hulls". Hulls with no mesh (most of the 114 on the disc) are skipped."""
import json
import shutil
import sys
import tempfile
from pathlib import Path

TOOLS = Path(__file__).resolve().parents[1]


def _stream_folder(raw: Path, hull: str) -> Path | None:
    """The extracted hull's files in one folder named after the hull (prepare reads `<name>_Pres.xst` etc. by name)."""
    found = [p for p in raw.rglob('*') if p.is_file() and p.parent.name.lower() == hull.lower()]
    return found[0].parent if found else None


def key_textures(manifest: dict) -> tuple[set, list]:
    """Points each mesh at the hull's own texture keys and drops ids the hull does not carry; returns (used, missing).
    A hull keys its textures by the material's binary id, the string id with bit 63 set (research b1162)."""
    have = set(manifest.get('textures', {}))
    used = {name for model in manifest['models'] for mesh in model['meshes']
            for name in [mesh.get('texture_id'), *mesh.get('retail_texture_ids', {}).values()] if name}
    rename = {n: f'0x{int(n, 16) | (1 << 63):016x}' for n in used - have}
    rename = {n: g for n, g in rename.items() if g in have}
    missing = sorted(used - have - set(rename))
    gone = set(missing)
    for model in manifest['models']:
        for mesh in model['meshes']:
            tid = mesh.get('texture_id')
            mesh['texture_id'] = None if tid in gone else rename.get(tid, tid)
            roles = mesh.get('retail_texture_ids', {})
            mesh['retail_texture_ids'] = {r: rename.get(n, n) for r, n in roles.items() if n not in gone}
    return used, missing


def convert(folder: Path, hull: str, target: Path, work: Path, report=print) -> dict | None:
    """One hull folder to `target` (.skate). None when the hull draws nothing."""
    sys.path.insert(0, str(TOOLS / 'vendor/university/tools/vanilla_map_extraction/tools'))
    from prepare_hawaiian_dream import prepare
    from build_retail_collision_archive import build_archive
    from .map_writer import write as write_map
    intermediate = work / 'intermediate'
    manifest_path = prepare(stream_directory=folder, output_root=intermediate, utt_root=TOOLS / 'vendor/utt',
        district_name=hull, map_name=hull, package_name='Skate 3 owned disc', cache_format='skate3-rust-map-v1',
        texture_stream_names=(), raw_texture_cache=True, write_render_sources=False)
    manifest = json.loads(Path(manifest_path).read_text(encoding='utf-8'))
    if not manifest.get('models'):
        return None
    used, missing = key_textures(manifest)
    if missing:
        report(f'hull {hull}: {len(missing)} of {len(used)} textures not in the hull')
    Path(manifest_path).write_text(json.dumps(manifest), encoding='utf-8')
    collision = work / 'collision.rwcmset'
    build_archive(manifest_path, collision)
    target.parent.mkdir(parents=True, exist_ok=True)
    write_map(manifest_path, target, collision, report, prepared_spawn=(0.0, 0.0, 0.0), prepared_heading=0.0)
    return dict(models=len(manifest['models']), textures=len(manifest.get('textures', {})),
                grind_splines=len(manifest.get('grind_splines', [])), unresolved_textures=missing)


def export(hulls: dict, work: Path, output: Path, report=print) -> dict:
    """`hulls`: name -> (archive, entries) from the challenge export. Writes `output/<hull>.skate` per drawn hull and
    returns name -> counts."""
    from .optional_content import CONTENT_ERRORS
    written = {}
    work.mkdir(parents=True, exist_ok=True)
    for name in sorted(hulls):
        archive, entries = hulls[name]
        with tempfile.TemporaryDirectory(prefix='skate-hull-', dir=work) as temporary:
            root = Path(temporary)
            archive.extract_entries(entries, root / 'raw')
            folder = _stream_folder(root / 'raw', name)
            if folder is None:
                continue
            try:
                counts = convert(folder, name, output / (name + '.skate'), root, report)
            except CONTENT_ERRORS as error:
                report(f'hull {name}: skipped ({error})')
                continue
            if counts:
                written[name] = counts
                report(f"hull {name}: {counts['models']} models, {counts['textures']} textures, "
                       f"{counts['grind_splines']} grind splines")
    return written
