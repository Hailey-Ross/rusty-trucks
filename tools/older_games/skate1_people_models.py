"""The first Skate's people: the version 4 recipes of livingworld.big as living_world/models/<recipe>.glb."""
import struct
import types
from pathlib import Path

from tools.asset_pipeline import install as engine, living_world, living_world_models
from tools.asset_pipeline.retail_character import RX2

from . import skate1_character
from .big import open_big

ARCHIVE = 'data/content/livingworld.big'
RECIPES, CONTENT = 'data/content/recipe/livingworld/', 'data/content/livingworld/'
VERSION = 4
# A texture id with this ending is the alpha of that texture as a gray image, which write_glb() reads alpha from.
HOLES = '-holes'
# What a missing or odd file raises. A full disk is not among them and stops setup.
ERRORS = (ValueError, KeyError, IndexError, RuntimeError, FileNotFoundError, struct.error)


def parse_recipe(data):
    """living_world.parse_recipe() for version 4: a LOD's byte comes before its id, and nothing pads the trailer."""
    at = 0

    def take(form):
        nonlocal at
        values = struct.unpack_from('>' + form, data, at)
        at += struct.calcsize('>' + form)
        return values if len(values) > 1 else values[0]

    def text():
        nonlocal at
        size = take('I')
        raw = data[at:at + size]
        if size > 128 or len(raw) != size or not raw.isascii():
            raise ValueError(f'no text at 0x{at - 4:X}')
        at += size
        return raw.decode()

    version = take('I')
    if version != VERSION:
        raise ValueError(f'recipe version {version} instead of {VERSION}')
    name, words, parts = text(), list(take('3I')), []
    for _ in range(take('I')):
        slot, word, slot_id, lods = text(), take('I'), take('Q'), []
        for _ in range(take('I')):
            byte, lod_id, model, count = take('BQQI')
            if not 1 <= count <= 8:
                raise ValueError(f'{name}/{slot}: {count} material instances in one LOD')
            instances = []
            for _ in range(count):
                materials = take('I')
                if materials > 1:
                    raise ValueError(f'{name}/{slot}: {materials} materials in one instance')
                material = f'{take("Q"):016x}' if materials else None
                textures = {}
                for _ in range(take('I') if materials else 0):
                    channel = text()
                    textures[channel] = f'{take("Q"):016x}'
                instances.append({'material': material, 'textures': textures})
            lods.append({'id': f'{lod_id:016x}', 'byte': byte, 'model': f'{model:016x}', 'word': count, **instances[0]})
            if count > 1:
                lods[-1]['instances'] = instances
        parts.append({'slot': slot, 'word': word, 'id': f'{slot_id:016x}', 'lods': lods})
    end = take('I')
    if end != at - 4 or at != len(data):
        raise ValueError(f'{name}: the recipe ends at 0x{at - 4:X}, not 0x{end:X}')
    return {'name': name, 'version': version, 'words': words, 'parts': parts}


def manifest(big):
    """models.json without the models: every person's recipe."""
    paths = {e.path.lower(): e for e in big.entries}
    recipes, errors = {}, {}
    for path, entry in sorted(paths.items()):
        if not path.startswith(RECIPES) or not path.endswith('.recipe'):
            continue
        stem = Path(entry.path).stem
        try:
            recipe = parse_recipe(big.read(entry))
        except ERRORS as error:
            errors[stem] = str(error)
            continue
        missing = []
        for part in recipe['parts']:
            for lod in part['lods']:
                lod['arena'] = f"{CONTENT}model/{recipe['name']}/{part['slot']}/0x{lod['model']}.rx2"
                needed = [lod['arena'], *(f'{CONTENT}texture/0x{name}.rx2' for name in lod['textures'].values())]
                missing += [name for name in needed if name.lower() not in paths]
        xml = paths.get(path.removesuffix('.recipe') + '.xml')
        recipes[stem] = {**recipe, 'kind': 'ped', 'xml': xml is not None, 'missing': sorted(set(missing)),
                         'shaders': living_world.recipe_shaders(big.read(xml)) if xml else {}}
    return {'version': living_world.VERSION, 'archive': ARCHIVE, 'recipes': recipes, 'errors': errors}


def parts(recipe):
    """The parts as write_glb() reads them. A LOD's byte is its level (0 near to 2 far) and the disc lists the levels
    out of order. write_glb() writes two levels; a part with one keeps it in both, or hair would vanish with distance."""
    out = []
    for part in recipe['parts']:
        lods = []
        for lod in sorted(part['lods'], key=lambda lod: lod['byte'])[:2]:
            textures = dict(lod['textures'])
            holes = textures.pop('transparency', None)
            if holes:
                textures['alpha'] = holes + HOLES
            lods.append({**lod, 'textures': textures})
        out.append({**part, 'lods': lods * 2 if len(lods) == 1 else lods})
    return out


def skinned(parsed, rig):
    """A parsed model with its skin on the file's own bones. Bones the animation rig lacks go (the loader turns a
    model with one away); a vertex on such a bone is an error."""
    names = [bone['name'] for bone in parsed['bones']]
    kept = [i for i, name in enumerate(names) if name.lower() in rig]
    place = {bone: i for i, bone in enumerate(kept)}
    for mesh in parsed['meshes']:
        palette, skin = mesh['used_bone_indices'], []
        for bones, weights in zip(mesh['skin_indices'], mesh['skin_weights']):
            row = []
            for bone, weight in zip(bones, weights):
                bone = palette[bone] if weight else None
                if weight and bone not in place:
                    raise ValueError(f'skinned to {names[bone]}, which the animations do not have')
                row.append(place.get(bone, 0))
            skin.append(tuple(row))
        mesh['skin_bones'] = skin
    bones = []
    for i in kept:
        bone = dict(parsed['bones'][i])
        if bone.get('parent', -1) >= 0:
            bone['parent'] = place.get(bone['parent'], -1)
        bones.append(bone)
    parsed['bones'] = bones
    return parsed


def write_glb(recipe, arena, texture, output, rig):
    reader = types.SimpleNamespace(parse_rx2=lambda path: skinned(skate1_character.parse_model(RX2, path), rig))
    return living_world_models.write_glb({**recipe, 'parts': parts(recipe)}, arena, texture, output, reader)


def convert(big, listed, output, work, rig, report):
    """Writes the GLBs. Returns {recipe: status} as living_world_models.export_models() does."""
    from PIL import Image

    from tools.extract_default_skater import decode_texture, import_rx2_parser
    entries = {e.path.lower(): e for e in big.entries}
    parser = import_rx2_parser(engine.TOOLS / 'vendor/utt')
    work = Path(work)
    work.mkdir(parents=True, exist_ok=True)

    def extract(path):
        if path.lower() not in entries:
            raise ValueError(f'{path} is not on the disc')
        target = work / Path(path).name
        target.write_bytes(big.read(entries[path.lower()]))
        return target

    def texture(name):
        target = work / f'{name}.png'
        if target.exists():
            return target
        if name.endswith(HOLES):
            with Image.open(texture(name.removesuffix(HOLES))) as image:
                image.convert('RGBA').getchannel('A').convert('RGB').save(target)
        else:
            decode_texture(parser, extract(f'{CONTENT}texture/0x{name}.rx2'), target)
        return target

    results = {}
    for name, recipe in listed['recipes'].items():
        try:
            stats = write_glb(recipe, lambda lod: extract(lod['arena']), texture, output / f'{name}.glb', rig)
            stats['attrib_materials'] = sorted(stats.get('attrib_materials', ()))
            results[name] = {'status': 'ready', 'file': f'models/{name}.glb', 'kind': recipe['kind'], **stats}
        except ERRORS as error:
            results[name] = {'status': 'unavailable', 'kind': recipe['kind'], 'error': str(error)}
            report(f'{name} is left out: {error}')
    return results
