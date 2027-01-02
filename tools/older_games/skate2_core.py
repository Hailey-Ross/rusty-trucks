"""Skate 2 (Xbox 360) versions of asset_exports.core() and character(), wrapped around the same functions.

core(game_root, out) and character(game_root, out) write below out/assets/private."""
import contextlib
import json
import shutil
from pathlib import Path

from tools.asset_pipeline import asset_exports, install as engine

from . import skate2_shading
from .big import open_big

SCHEMA_FILES = ('skaterschema', 'skatercollections')


@contextlib.contextmanager
def swapped(target, name, value):
    old = getattr(target, name)
    setattr(target, name, value)
    try:
        yield
    finally:
        setattr(target, name, old)


def extract(archive, destination, entries=None):
    data = open_big(archive)
    data.extract_entries(data.entries if entries is None else [e for e in data.entries if entries(e)], destination)
    return data


def core(game_root, out, movies=True, report=print):
    """`movies` False leaves out the disc's movies (about 1.6 GB when they cannot be hard linked)."""
    game_root, out = Path(game_root), Path(out)
    work = out / 'work'
    absent = work / 'absent'
    source = game_root if movies else absent

    def from_disc(archive, destination, entries=None):
        archive = Path(archive)
        if not movies:
            archive = game_root / archive.relative_to(absent)
        if archive.name == 'db.big':
            archive = game_root / 'data/db/db.big'
            # One vault holds both the class schema and the collections.
            extract(archive, destination, lambda e: Path(e.path).stem.lower() == 'skater')
            for name in SCHEMA_FILES:
                for suffix in ('.vlt', '.bin'):
                    shutil.copy2(destination / f'data/db/skater{suffix}', destination / f'data/db/{name}{suffix}')
            return
        extract(archive, destination, entries)
        if archive.name == 'miscload.big':
            extract(game_root / 'data/big/anim.big', destination)

    with swapped(engine, 'extract', from_disc):
        converted = asset_exports.core(source, out, work, report, None)
    shutil.rmtree(work)
    return converted


CATALOG = 'data/content/recipe/createacharacter/cas_db_000.xml'
CONTENT = 'data/content/createacharacter'
# The Skate 2 male parts whose material the disc marks cas.IsDefault, in the slots Skate 3's default skater has.
# The hoodie is our choice over its hood-up twin; of the two default truck materials the first is taken.
DEFAULTS = {'Feet': None, 'Hair': None, 'Organ': None, 'OuterTorso': 'hoodie_baggy_pullover_male', 'Pants': None,
            'Rostral': None, 'SkateBoard': None, 'SkateTruck': None, 'SkateWheel': None}
SKIN = 'light'
# Skate 3's default skater uses the same gray hair and light skin textures with these tints.
TINTS = {'Arm': [0.72, 0.57, 0.49], 'Rostral': [0.72, 0.57, 0.49], 'Hair': [0.02, 0.01, 0.01]}
MASKED = {'Hair'}


def bare(value):
    return value.lower().removeprefix('0x')


def authored(node):
    return {c.tag.split('.')[-1]: c.get('value') for u in node.findall('ud') for c in u if c.get('value')}


def default_components(root):
    materials = {bare(m.get('id')): m for m in root.findall('mat')}
    parts = {c.get('n'): [m for m in c.findall('mod') if m.find('lod') is not None] for c in root.findall('comp')}

    def component(slot, part, wanted):
        lods = {int(l.get('idx')): l for l in part.findall('lod')}
        high, low = lods[min(lods)], lods[max(lods)]
        for variant in high.find('matinst').findall('matvar'):
            material = materials[bare(variant.get('id'))]
            if wanted(authored(material)):
                break
        else:
            return None
        result = {'slot': slot, 'asset_id': bare(part.get('id')), 'part_name': part.get('n'),
                  'model_id': bare(high.get('arenaid')), 'model_arena_id': bare(high.get('id')),
                  'low_model_id': bare(low.get('arenaid')), 'low_model_arena_id': bare(low.get('id')),
                  'material_id': bare(variant.get('id')), 'shader': material.get('type'),
                  'tint': TINTS.get(slot, [1.0, 1.0, 1.0]), 'alpha_mode': 'MASK' if slot in MASKED else 'OPAQUE',
                  'textures': {s.get('chn'): bare(s.get('id')) for s in material.findall('sp')}}
        if slot in MASKED:
            result['alpha_cutoff'] = 0.5
        return result

    found, torso = {}, None
    for slot, name in DEFAULTS.items():
        for part in parts[slot]:
            flags = authored(part)
            if flags.get('Gender') == 'female' or name not in (None, part.get('n')):
                continue
            found[slot] = component(slot, part, lambda m: 'IsDefault' in m)
            if found[slot]:
                torso = flags if slot == 'OuterTorso' else torso
                break
        else:
            raise ValueError(f'No default {slot} part in the Skate 2 catalog')
    arm = next(p for p in parts['Arm'] if authored(p).get('Gender') == 'male'
               and authored(p).get('ArmModelType') == torso['ArmModelRequired'])
    found['Arm'] = component('Arm', arm, lambda m: m.get('SkinTone') == SKIN and m.get('SkinNormal') == 'average')
    return [found[slot] for slot in sorted(found)]


def character(game_root, out, converted=None, report=print):
    """Needs core()'s output in the same `out`."""
    import xml.etree.ElementTree as ElementTree
    from types import SimpleNamespace
    from tools import extract_default_skater as skater
    from tools.asset_pipeline import character_glb, character_lighting
    from tools.asset_pipeline.retail_character import RX2, decode_dense_morphs

    game_root, out = Path(game_root), Path(out)
    private, work = out / 'assets/private', out / 'work-character'
    report('Preparing the skater model and textures')
    archive = open_big(game_root / f'{CONTENT}.big')
    entries = {e.path.lower(): e for e in archive.entries}
    components = default_components(ElementTree.fromstring(archive.read(entries[CATALOG])))
    models = work / 'models'
    parser = skater.import_rx2_parser(engine.TOOLS / 'vendor/utt')
    decoded = private / 'default_skater/textures/decoded'
    targets = {}
    for c in components:
        name = f"0x{c['model_id']}.rx2"
        path = models / c['slot'] / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(archive.read(entries[f"{CONTENT}/model/cas_db/{c['slot']}/{name}".lower()]))
        parsed = RX2.parse_rx2(str(path))
        count = max(len(m.get('positions') or ()) for m in parsed['meshes'])
        targets[c['slot']] = [m['name'] for m in decode_dense_morphs(path, parsed, count, RX2)]
        for texture in c['textures'].values():
            raw = work / 'textures' / f'0x{texture}.rx2'
            if not raw.is_file():
                raw.parent.mkdir(parents=True, exist_ok=True)
                raw.write_bytes(archive.read(entries[f'{CONTENT}/texture/{raw.name}'.lower()]))
                skater.decode_texture(parser, raw, decoded / f'{texture}.png')
    face = sorted({t for names in targets.values() for t in names if not t.startswith(('fat', 'thin'))})
    manifest = {'components': components,
                'preset': {'body_mods': {'fatness': 0.0, 'skinniness': 0.0, 'face_fields': 0.25}},
                'morph_assembly': {'expected_targets': targets, 'face_targets': face}}
    skater.build_composite_images(manifest, decoded, private / 'default_skater/textures/materials')
    report('Building the skater model and rig')
    character_glb.convert(models, private, manifest)
    if converted is None:
        converted = json.loads((private / 'stock/skater-collections.json').read_text(encoding='utf-8'))
    # character_lighting reads Skate 3's manifest from the repo: hand it this one instead.
    with swapped(character_lighting, 'json', SimpleNamespace(loads=lambda _: manifest, dumps=json.dumps)):
        character_lighting.convert(models, private, converted)
    skate2_shading.update(private / 'character-lighting.json', converted)
    (private / 'game.json').write_text(json.dumps({
        'version': 1, 'character_scene': 'private/skater.glb', 'initial_animation': 'R_IDLE_HCOM_000',
        'action_graph': 'private/stock/data/state/ActionGraph_OnBoard.stategraph',
        'motion_graph': 'private/stock/data/state/MotionGraph_OnBoard.stategraph'}), encoding='utf-8')
    shutil.rmtree(work)
    return manifest
