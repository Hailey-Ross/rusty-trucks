"""The first Skate's pro skaters and the other riders of marquee.big as private/riders/<model name>.glb, on the rig of the
default skater, and private/riders/index.json with their materials (docs/hails-additions/65-other-skate-games.md#riders).
"""
import json
import shutil
import struct
import tempfile
from pathlib import Path

from tools.asset_pipeline import install as engine
from tools.asset_pipeline.environment import Collections

from . import skate1_character, skate1_shading
from .big import open_big
from .skate2_core import bare

ARCHIVE, CONTENT, RECIPES = 'data/content/marquee.big', 'data/content/marquee', 'data/content/recipe/marquee'
PROFILES, FOLDER, VERSION = 'private/living_world/skater_profiles.json', 'private/riders', 1
MODEL, MATERIALS = 0x00EB0001, 0x00EB0005
SUBREFERENCES, MATERIAL_SIZE = 0x00010007, 12
BOARD_SLOT, BOARD_ROOT = 'SkateBoard', 'skateboard_root'
CUTOFF = 0.5
# NOT RETAIL YET: these programs are not ported; the one named here reads the same values.
STAND_INS = {'characterskineye': 'skin', 'ropanormalspeccloth': 'cloth', 'hairspec': 'hair'}
ERRORS = (ValueError, KeyError, IndexError, RuntimeError, FileNotFoundError, struct.error)


def wanted(assets):
    """The models the game's riders name."""
    riders = json.loads((Path(assets) / PROFILES).read_text(encoding='utf-8'))['ai_characters'].values()
    return sorted({r['model'] for r in riders if r['model']}, key=str.lower)


def recipe(root):
    """(part slot, part name, near model id) of every part and the textures of every material."""
    parts = []
    for component in root.findall('comp'):
        for part in component.findall('mod'):
            lods = sorted(part.findall('lod'), key=lambda lod: int(lod.get('idx')))
            if lods:
                parts.append((component.get('n'), part.get('n'), bare(lods[0].get('arenaid'))))
    return parts, {bare(m.get('id')): {s.get('chn'): bare(s.get('id')) for s in m.findall('sp')}
                   for m in root.findall('mat')}


def material_places(data, sections):
    """{mesh section: its material's place in the file's material list}."""
    u32 = lambda offset: struct.unpack_from('>I', data, offset)[0]

    def one(kind):
        found = [(i, s['file_offset']) for i, s in enumerate(sections) if s['type_code'] == kind]
        if len(found) != 1:
            raise ValueError(f'{len(found)} sections of kind 0x{kind:08X} instead of one')
        return found[0]

    manifest = u32(0x34)
    heads = [manifest + u32(manifest + u32(manifest + 8) + 4 * i) for i in range(u32(manifest + 4))]
    head = next((h for h in heads if u32(h) == SUBREFERENCES), None)
    if head is None:
        raise ValueError('no table of inner references')
    (listed, materials), model = one(MATERIALS), one(MODEL)[1]
    first, count, places = u32(materials + 8), u32(materials), {}
    for index in range(sum(s['type_code'] == skate1_character.MESH_DESCRIPTOR for s in sections)):
        mesh, reference = struct.unpack_from('>2I', data, model + u32(model + 0x24) + 8 * index)
        if reference >> 16 != 0x80 or reference & 0xFFFF >= u32(head + 4):
            raise ValueError(f'mesh {index} names the unknown material 0x{reference:X}')
        section, offset = struct.unpack_from('>2I', data, u32(head + 20) + 8 * (reference & 0xFFFF))
        place, rest = divmod(offset - first, MATERIAL_SIZE)
        if section != listed or rest or not 0 <= place < count:
            raise ValueError(f'mesh {index} names no material of its file')
        places[mesh] = place
    return places


def material_names(model):
    """(material id, shading name) of every material in the file's order."""
    found = []
    for item in model.materials:
        if item.kind == 'Name':
            found.append([bare(item.value.rpartition('_')[2]), None])
        elif item.kind == 'AttribulatorMaterialName':
            found[-1][1] = item.value
    return found


def compact(mesh):
    """The mesh without the vertices its triangles leave out: two meshes can share one vertex buffer."""
    used, total = sorted(set(mesh['indices'])), mesh['vertex_count']
    place = {old: new for new, old in enumerate(used)}
    rows = {k: [v[i] for i in used] for k, v in mesh.items()
            if k not in ('indices', 'used_bone_indices') and isinstance(v, (list, tuple)) and len(v) == total}
    return {**mesh, **rows, 'vertex_count': len(used), 'indices': [place[i] for i in mesh['indices']]}


def split(rx2, parser, path):
    """(parsed model with one mesh, material id, shading name) for every mesh of a model file."""
    parsed, data = skate1_character.parse_model(rx2, path, single=False), Path(path).read_bytes()
    sections = [i for i, s in enumerate(parsed['sections']) if s['type_code'] == skate1_character.MESH_DESCRIPTOR]
    places, names = material_places(data, parsed['sections']), material_names(parser.parse_rx2(data))
    return [({**parsed, 'meshes': [compact(mesh)]}, *names[places[section]])
            for section, mesh in zip(sections, parsed['meshes'], strict=True)]


def shading(collections, strings, name):
    """The material as character-lighting.json has it; without `skate1` the engine keeps the plain material."""
    fields = skate1_shading.resolve(collections, skate1_shading.MATERIALS, name.removeprefix(skate1_shading.MODEL))
    technique = skate1_shading.technique(fields, strings)
    entry = {'shader': name, 'params': [], 'technique': technique}
    if technique in skate1_shading.SHADERS:
        entry['skate1'] = skate1_shading.material(collections, strings, name)
    elif technique in STAND_INS:
        entry['skate1'] = {'shader': STAND_INS[technique], 'technique': technique} | skate1_shading.numbers(fields)
        entry['stand_in'] = True
    return entry


def holes(image, mask):
    """`image` with the alpha of `mask`, and the cutoff; faint hair would vanish at the usual one (our choice)."""
    alpha = mask.convert('RGBA').getchannel('A')
    image = image.convert('RGBA')
    image.putalpha(alpha if alpha.size == image.size else alpha.resize(image.size))
    return image, min(CUTOFF, alpha.getextrema()[1] / 510)


class Pros:
    def __init__(self, game_root, assets, work):
        from tools.asset_pipeline.retail_character import RX2
        from tools import extract_default_skater
        self.skater, self.rx2, self.work = extract_default_skater, RX2, Path(work)
        self.pictures = self.skater.import_rx2_parser(engine.TOOLS / 'vendor/utt')
        from tools.vendor.utt import mdl_parser
        self.parser = mdl_parser
        self.archive = open_big(Path(game_root) / ARCHIVE)
        self.entries = {e.path.lower(): e for e in self.archive.entries}
        self.source = skate1_character.animation_bank(game_root, self.work)
        self.strings = (Path(game_root) / 'data/db/skater.bin').read_bytes()
        self.collections = Collections(json.loads(
            (Path(assets) / 'private/stock/skater-collections.json').read_text(encoding='utf-8')))

    def read(self, path):
        if path.lower() not in self.entries:
            raise ValueError(f'{path} is not on the disc')
        return self.archive.read(self.entries[path.lower()])

    def picture(self, name, folder, channel):
        from PIL import Image
        raw, target = folder / f'{name}.rx2', folder / f'{name}-{channel}.png'
        raw.write_bytes(self.read(f'{CONTENT}/texture/0x{name}.rx2'))
        skate1_character.decode_texture(self.skater, self.pictures, raw, target, channel, 'Hair')
        with Image.open(target) as image:
            return image.copy()

    def component(self, slot, textures, folder):
        """The part as build_composite_images() and character_glb.convert() read it."""
        mask = textures.get('transparency')
        color = self.picture(textures.get('diffuse') or mask, folder, 'diffuse')
        found = {'slot': slot, 'tint': [1.0] * 3, 'alpha_mode': 'OPAQUE', 'textures': {'diffuse': f'{slot}-diffuse'}}
        if mask:
            color, cutoff = holes(color, self.picture(mask, folder, 'transparency'))
            found |= {'alpha_mode': 'MASK', 'alpha_cutoff': cutoff}
        else:
            color.putalpha(255)
        color.save(folder / f'{slot}-diffuse.png')
        for channel in ('normal', 'specular'):
            if channel in textures:
                self.picture(textures[channel], folder, channel).save(folder / f'{slot}-{channel}.png')
                found['textures'][channel] = f'{slot}-{channel}'
        return found

    def convert(self, model, output):
        """Writes one GLB and returns its index entry."""
        import xml.etree.ElementTree as ElementTree
        from tools.asset_pipeline import character_glb
        parts, textures = recipe(ElementTree.fromstring(self.read(f'{RECIPES}/{model}.xml')))
        work = self.work / 'model'
        shutil.rmtree(work, ignore_errors=True)
        pictures, models = work / 'pictures', work / 'models'
        pictures.mkdir(parents=True)
        parsed, components, slots, materials = {}, [], {}, {}
        for part_slot, part_name, file in parts:
            raw = work / f'0x{file}.rx2'
            raw.write_bytes(self.read(f'{CONTENT}/model/{model}/{part_slot}/{raw.name}'))
            for mesh, material, name in split(self.rx2, self.parser, raw):
                board = mesh['bones'][0]['name'].lower() == BOARD_ROOT
                base = BOARD_SLOT if board else part_slot
                slot = next(s for s in (base, *(f'{base}{i}' for i in range(2, 99))) if s not in slots)
                path = models / slot / raw.name
                path.parent.mkdir(parents=True)
                path.touch()
                parsed[str(path)] = mesh
                components.append(self.component(slot, textures[material], pictures))
                slots[slot] = {'part': part_name, 'slot': part_slot, 'textures': textures[material]}
                materials[f'Retail_{slot}'] = shading(self.collections, self.strings, name)
        manifest = {'components': components, 'morph_assembly': {
            'expected_targets': {slot: [] for slot in slots}, 'face_targets': []}}
        self.skater.build_composite_images(manifest, pictures, work / 'materials')
        name = f'{model.lower()}.glb'
        character_glb.convert(models, work, manifest, output=output / name, materials=work / 'materials',
                              source=self.source, parsed_models=parsed, decoded_morphs={path: [] for path in parsed})
        return {'file': f'{FOLDER}/{name}', 'slots': slots,
                'shaders': {s: materials[f'Retail_{s}']['technique'] for s in slots}, 'materials': materials}


def export(game_root, assets, models=None, report=print):
    """Writes the GLBs and index.json. A model that fails is reported and left out."""
    output, index = Path(assets) / FOLDER, {}
    models = wanted(assets) if models is None else models
    output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output) as work:
        pros = Pros(game_root, assets, work)
        for model in models:
            try:
                index[model] = pros.convert(model, output)
            except ERRORS as error:
                report(f'Rider {model} is left out: {error}')
    entries = [m for entry in index.values() for m in entry['materials'].values()]
    for note, techniques in (('drawn with another shader', {m['technique'] for m in entries if 'stand_in' in m}),
                             ('drawn plain', {m['technique'] for m in entries if 'skate1' not in m})):
        if techniques:
            report(f"Rider materials {note}: {', '.join(sorted(techniques))}")
    (output / 'index.json').write_text(json.dumps({'version': VERSION, 'models': index}, indent=1), encoding='utf-8')
    report(f'{len(index)} of {len(models)} rider models')
    return index
