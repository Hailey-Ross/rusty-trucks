"""The first Skate's default skater and board: character(game_root, out) writes the files below out/assets/private that
skate2_core.character() writes for Skate 2.

The mesh descriptor reader: Ported from Skate 3 Remaster's s1mesh.py (MIT,
docs/licenses/skate-3-remaster-MIT.txt, Copyright (c) 2026 Skate 3 Remaster contributors). The pose reader is from
its s1abin.py under the same license.
"""
import json
import math
import shutil
import struct
from pathlib import Path

from tools.asset_pipeline import install as engine

from . import skate1_shading
from .big import open_big
from .skate2_core import authored, bare

CONTENT = 'data/content/createacharacter'
CATALOG = 'data/content/recipe/createacharacter/big_cac.xml'
DEFAULT_GROUP = 'male'
SLOTS = ('Feet', 'Hair', 'OuterTorso', 'Pants', 'Rostral', 'SkateBoard', 'SkateTruck', 'SkateWheel')
# The slot of the skin a piece of clothing leaves bare; the clothing names the model (skinModel1).
SKIN_UNDER = {'OuterTorso': 'Arm', 'Pants': 'Leg'}
MASKED = {'Hair'}
MESH_DESCRIPTOR = 0x00EB0000
REFERENCE_POSE, POSE_BLOCK, MASKED_CODEC = 'RIG_TPOSE', 3, 3
# Our choice: flat gray. The first game's settings hold no light table in the form the engine reads.
DEFAULT_SH = [[.3] * 3] + [[0.] * 3] * 8


def default_components(root):
    """The parts whose material the catalog marks for the male default group, and the skin they leave bare."""
    materials = {bare(m.get('id')): m for m in root.findall('mat')}
    parts = {c.get('n'): [m for m in c.findall('mod') if m.find('lod') is not None] for c in root.findall('comp')}

    def component(slot, part, wanted):
        lods = {int(l.get('idx')): l for l in part.findall('lod')}
        high, low = lods[min(lods)], lods[max(lods)]
        for variant in high.iter('matvar'):
            material = materials[bare(variant.get('id'))]
            if wanted(authored(material)):
                break
        else:
            return None
        textures = {s.get('chn'): bare(s.get('id')) for s in material.findall('sp')}
        cutout = textures.pop('transparency', None)
        if cutout not in (None, textures['diffuse']):
            textures['alpha'] = cutout
        result = {'slot': slot, 'asset_id': bare(part.get('id')), 'part_name': part.get('n'),
                  'model_id': bare(high.get('arenaid')), 'model_arena_id': bare(high.get('id')),
                  'low_model_id': bare(low.get('arenaid')), 'low_model_arena_id': bare(low.get('id')),
                  'material_id': bare(variant.get('id')), 'shader': material.get('type'), 'tint': [1.0, 1.0, 1.0],
                  'alpha_mode': 'MASK' if slot in MASKED else 'OPAQUE', 'textures': textures}
        if slot in MASKED:
            result['alpha_cutoff'] = 0.5
        return result

    found, tone = {}, None
    for slot in SLOTS:
        for part in parts.get(slot, ()):
            # An inner part is the version worn under a hat.
            if authored(part).get('IsInner') == '1':
                continue
            found[slot] = component(slot, part, lambda m: m.get('defaultGroup') == DEFAULT_GROUP)
            if found[slot]:
                break
        else:
            raise ValueError(f'No default {slot} part in the catalog of the first Skate')
        if slot == 'Rostral':
            tone = authored(materials[found[slot]['material_id']])['skintone']
    for clothing, slot in SKIN_UNDER.items():
        worn = next(p for p in parts[clothing] if bare(p.get('id')) == found[clothing]['asset_id'])
        name = authored(worn).get('skinModel1')
        if name:
            skin = next((p for p in parts[slot] if p.get('n') == name), None)
            found[slot] = skin is not None and component(slot, skin, lambda m: m.get('skintone') == tone)
            if not found[slot]:
                raise ValueError(f'No {name} skin for {found[clothing]["part_name"]}')
    return [found[slot] for slot in sorted(found)]


def mesh(rx2, data, sections, base, bone_count):
    """The mesh of a 0x00EB0000 descriptor, as rx2_skeleton gives a 0x00EB0023 one."""
    u32 = lambda offset: struct.unpack_from('>I', data, base + offset)[0]

    def section(index, kind):
        if not 0 <= index < len(sections) or sections[index]['type_code'] != kind:
            raise ValueError(f'Mesh at 0x{base:X}: section {index} is not a 0x{kind:08X}')
        return sections[index]

    def buffer(index, size):
        raw = section(index - 1, rx2.TYPE_RAW_BUFFER)
        if raw['size'] < size:
            raise ValueError(f'Mesh at 0x{base:X}: buffer {index - 1} is too short')
        return raw['file_offset']

    count = u32(0x40)
    section(u32(0x38), rx2.TYPE_IB_DESC)
    palette = list(struct.unpack_from(f'>{count}H', data, buffer(u32(0x38), count * 2)))
    if any(bone >= bone_count for bone in palette):
        raise ValueError(f'Mesh at 0x{base:X}: the palette names a missing bone')
    layout = section(u32(0x20), rx2.TYPE_VTX_DESC)
    layout = rx2._parse_vertex_descriptor(data, layout['file_offset'], layout['size'])
    indices = rx2._parse_ib_desc(data, section(u32(0x28), rx2.TYPE_IB_DESC)['file_offset'])
    vertices = rx2._parse_vb_desc(data, section(u32(0x2C), rx2.TYPE_VB_DESC)['file_offset'])
    total = vertices['byte_size'] // layout['stride']
    result = {'bbox_min': rx2._f32v(data, base, 3), 'bbox_max': rx2._f32v(data, base + 0x10, 3),
              'used_bone_count': count, 'used_bone_indices': palette}
    result.update(rx2._decode_vertices(data, buffer(u32(0x2C), vertices['byte_size']), total, layout))
    faces = struct.unpack_from(f'>{indices["index_count"]}H', data, buffer(u32(0x28), indices['index_count'] * 2))
    if max(faces) >= total or max(max(result['skin_indices'][i]) for i in set(faces)) >= count:
        raise ValueError(f'Mesh at 0x{base:X}: an index is out of range')
    result.update(vertex_count=total, indices=list(faces))
    return result


def parse_model(rx2, path, single=True):
    parsed = rx2.parse_rx2(str(path))
    data = Path(path).read_bytes()
    parsed['meshes'] = [mesh(rx2, data, parsed['sections'], s['file_offset'], len(parsed['bones']))
                        for s in parsed['sections'] if s['type_code'] == MESH_DESCRIPTOR]
    if single and len(parsed['meshes']) != 1:
        raise ValueError(f'{path}: {len(parsed["meshes"])} meshes instead of one')
    return parsed


def rotation(packed):
    """Azimuth, elevation and the sine of half the angle, in 11, 10 and 11 bits."""
    around = (packed >> 21) * (2 * math.pi / 2047) - math.pi
    up = (packed >> 11 & 0x3FF) * (math.pi / 1023) - math.pi / 2
    sine = (packed & 0x7FF) / 2047
    return (sine * math.cos(up) * math.cos(around), sine * math.cos(up) * math.sin(around), sine * math.sin(up),
            math.sqrt(1 - sine * sine))


def masked_part(data, at, trajectory):
    """The single frame of a masked pose part: (scale, rotation, translation) per bone."""
    *masks, flags, start = struct.unpack_from('>8I', data, at)
    scales, rotations, translations = (masks[i] | masks[i + 1] << 32 for i in (0, 2, 4))
    size, count, first = flags >> 7 & 0x3FFFF, (flags >> 1 & 63) + 1, at + start
    cursor, out = first, []

    def take(form):
        nonlocal cursor
        values = struct.unpack_from(form, data, cursor)
        cursor += struct.calcsize(form)
        return values

    for bone in range(count):
        scale, turn, move = (1.0, 1.0, 1.0), (0.0, 0.0, 0.0, 1.0), (0.0, 0.0, 0.0)
        if scales >> bone & 1:
            scale = take('>3f')
        if rotations >> bone & 1:
            turn = take('>4f') if flags >> 31 else rotation(*take('>I'))
        if translations >> bone & 1:
            floats = not flags >> 30 & 1 or trajectory and bone == 0
            move = take('>3f') if floats else tuple(v / 8191 for v in take('>3h'))
        out.append((scale, turn, move))
    if cursor - first != size:
        raise ValueError(f'Pose part at 0x{at:X}: {cursor - first} bytes instead of {size}')
    return out


def reference_pose(abin, data, hierarchy):
    """{bone: SQT} of the bank's reference pose, whose bones the models are bound to."""
    at, found = 0x30, None
    while at + 0x30 <= len(data):
        size, kind, codec = struct.unpack_from('>3I', data, at)
        if not size or size > len(data) - at:
            break
        if (kind, codec) == (POSE_BLOCK, MASKED_CODEC) and abin._decode_name36(data, at + 0x10) == REFERENCE_POSE:
            found = (at + 0x37) & ~0xF
        at += size
    if found is None:
        raise ValueError(f'No {REFERENCE_POSE} in the animations of the first Skate')
    count, pose = struct.unpack_from('>I', data, found)[0], {}
    if count != len(hierarchy.parts):
        raise ValueError(f'{REFERENCE_POSE} has {count} parts, the skeleton {len(hierarchy.parts)}')
    for index, part in enumerate(hierarchy.parts):
        relative = struct.unpack_from('>I', data, found + 4 + 4 * index)[0] & 0xFFFFFF
        bones = masked_part(data, found + relative, part.sqt_offset == 0)
        if len(bones) != part.total_bone_count:
            raise ValueError(f'{REFERENCE_POSE} part {index} has {len(bones)} bones instead of {part.total_bone_count}')
        pose.update({part.sqt_offset + i: abin.SQT(*bone) for i, bone in enumerate(bones)})
    return pose


def decode_texture(skater, parser, source, destination, channel, slot):
    """A PNG as build_composite_images() expects it: a normal's X in alpha, no holes in an opaque color."""
    from PIL import Image
    skater.decode_texture(parser, source, destination)
    if channel == 'normal' or channel == 'diffuse' and slot not in MASKED:
        with Image.open(destination) as image:
            image = image.convert('RGBA')
        image.putalpha(image.getchannel('R') if channel == 'normal' else 255)
        image.save(destination)


def shader_name(model):
    names = {p.value for p in model.materials if p.kind == 'AttribulatorMaterialName'}
    if len(names) != 1:
        raise ValueError(f'A skater model names {len(names)} shaders instead of one')
    return names.pop()


def lighting(shaders):
    """NOT RETAIL YET: the first game's shaders take named values instead of the rows the engine's character shader
    reads. Without rows the engine draws the glb's own materials. skate1_shading adds the named values."""
    return {'materials': {f'Retail_{slot}': {'shader': name, 'params': []} for slot, name in sorted(shaders.items())},
            'default_sh': DEFAULT_SH}


def animation_bank(game_root, work):
    from tools.asset_pipeline.retail_character import ABIN, AnimSource

    class Bank(AnimSource):
        def _load_ref_pose(self):
            return reference_pose(ABIN, self.data, self.hier)

    animations = open_big(Path(game_root) / 'data/big/anim.big')
    bank = work / 'animations.abin'
    bank.write_bytes(animations.read(next(e for e in animations.entries
                                          if Path(e.path).name.lower() == 'animationdb.abin')))
    return Bank(bank)


def character(game_root, out, converted=None, report=print):
    """`converted`: the game's settings, read from the files core() wrote when they are not given."""
    import xml.etree.ElementTree as ElementTree
    from tools import extract_default_skater as skater
    from tools.asset_pipeline import character_glb
    from tools.asset_pipeline.retail_character import RX2

    game_root, out = Path(game_root), Path(out)
    private, work = out / 'assets/private', out / 'work-character'
    if converted is None:
        converted = json.loads((private / 'stock/skater-collections.json').read_text(encoding='utf-8'))
    report('Preparing the skater model and textures')
    archive = open_big(game_root / f'{CONTENT}.big')
    entries = {e.path.lower(): e for e in archive.entries}
    components = default_components(ElementTree.fromstring(archive.read(entries[CATALOG])))
    parser = skater.import_rx2_parser(engine.TOOLS / 'vendor/utt')
    from tools.vendor.utt import mdl_parser
    models, decoded = work / 'models', private / 'default_skater/textures/decoded'
    parsed, shaders, done = {}, {}, set()
    for c in components:
        name = f"0x{c['model_id']}.rx2"
        path = models / c['slot'] / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(archive.read(entries[f"{CONTENT}/model/big_cac/{c['slot']}/{name}".lower()]))
        parsed[str(path)] = parse_model(RX2, path)
        shaders[c['slot']] = shader_name(mdl_parser.parse_rx2(path.read_bytes()))
        for channel, texture in c['textures'].items():
            if texture in done:
                continue
            done.add(texture)
            raw = work / 'textures' / f'0x{texture}.rx2'
            raw.parent.mkdir(parents=True, exist_ok=True)
            raw.write_bytes(archive.read(entries[f'{CONTENT}/texture/{raw.name}'.lower()]))
            decode_texture(skater, parser, raw, decoded / f'{texture}.png', channel, c['slot'])
    # The models' body and face shapes stay at rest: no default weights for them are known.
    manifest = {'components': components,
                'preset': {'body_mods': {'fatness': 0.0, 'skinniness': 0.0, 'face_fields': 0.0}},
                'morph_assembly': {'expected_targets': {c['slot']: [] for c in components}, 'face_targets': []}}
    skater.build_composite_images(manifest, decoded, private / 'default_skater/textures/materials')
    report('Building the skater model and rig')
    character_glb.convert(models, private, manifest, source=animation_bank(game_root, work), parsed_models=parsed,
                          decoded_morphs={path: [] for path in parsed})
    strings = (game_root / 'data/db/skater.bin').read_bytes()
    lit = skate1_shading.add(lighting(shaders), converted, strings)
    (private / 'character-lighting.json').write_text(json.dumps(lit), encoding='utf-8')
    (private / 'game.json').write_text(json.dumps({
        'version': 1, 'character_scene': 'private/skater.glb', 'initial_animation': 'R_IDLE_HCOM_000',
        'action_graph': 'private/stock/data/state/ActionGraph_OnBoard.stategraph',
        'motion_graph': 'private/stock/data/state/MotionGraph_OnBoard.stategraph'}), encoding='utf-8')
    shutil.rmtree(work)
    return manifest
