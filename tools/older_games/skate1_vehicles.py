"""The first Skate's cars: private/living_world/{vehicles.json, vehicles/<recipe>.glb}.

living_world_vehicles.py writes them; here are the older recipe (version 4), mesh and collision forms, and the cars' own
shading, which comes from the game's shader sources (render.big, vehiclematerial.psh and the two beside it).

The engine's car shader adds light in squared space, the first Skate adds display colors. rows() turns the disc's values
into the engine's rows so that a surface facing the sun and one facing away come out the same. The disc's own values stay
beside them (`materials.<name>.skate1`, `models.<name>.disc_colours`).

A car keeps the disc's seven bones. Skate 3's Vehicle_Root is not made: the engine only looks for the wheels' names.
"""
import json
import shutil
import struct
import types
from pathlib import Path

import numpy as np

from tools.asset_pipeline import character_glb, dynamic_props, install as engine, living_world_vehicles as vehicles
from tools.asset_pipeline.environment import Collections
from tools.asset_pipeline.retail_character import RX2

from tools.older_games import skate1_character, skate1_people_models as models, skate1_shading as shading
from tools.older_games.big import open_big
from tools.older_games.skate1_map import clustered_mesh
from tools.older_games.skate2_core import swapped
from tools.older_games.skate2_vehicles import cube

RECIPES, CONTENT = vehicles.RECIPE_DIR, 'data/content/vehicle/'
ERRORS = (*models.ERRORS, StopIteration)
# The recipe's material type: (the engine's kind, the settings row the model names). The engine runs its body program for
# every kind that starts with vehicle_chassis.
BODY, LIGHTS, FAR = 'vehicle_chassis', 'vehicle_chassis_lights', 'vehicle_chassis_far'
MATERIALS = {'vehicleMaterialClass': (BODY, 'model_vehiclematerial'),
             'vehicleLightMaterialClass': (LIGHTS, 'model_vehiclelightmaterial'),
             'vehicleLOD01MaterialClass': (FAR, 'model_vehiclemateriallod01')}
ROW_OF = dict(MATERIALS.values())
# A texel with less green than .035 takes the paint (the shaders' own number). The lights have no paint.
UNPAINTED = 9
# The light preset the game uses when neither of its two special cases holds.
PRESET = shading.PRESETS[0]
# The ambient color the engine's car shader multiplies row 5's w with (vehicle_material.rs AMBIENT).
ENGINE_AMBIENT = np.array([.1, .175, .3])
LUMA = np.array([.2126, .7152, .0722])


def levels(recipe, kinds):
    """The recipe with its levels from near to far and each material's textures as the engine's shader reads them. A
    level without a material (the nearest of trafsemi_kit00_lod) is left out."""
    parts = []
    for part in recipe['parts']:
        lods = [{**lod, 'instances': [dressed(i, kinds) for i in lod.get('instances', [lod])]}
                for lod in sorted(part['lods'], key=lambda lod: lod['byte']) if lod['material']]
        if not lods:
            raise ValueError(f"{recipe['name']}/{part['slot']}: no level has a material")
        parts.append({**part, 'lods': lods})
    return {**recipe, 'parts': parts}


def dressed(instance, kinds):
    """`<diffuse>+<mask>`: the engine reads the reflection's mask from the diffuse alpha, the disc has it in the specular
    texture's green. NOT RETAIL YET: a far car reflects the sky on its top, and lamps have a second texture place for
    when they are on."""
    kind, disc = kinds.get(instance['material']), instance['textures']
    if kind is None:
        raise ValueError(f"material {instance['material']} has an unknown type")
    textures = {'diffuse': f"{disc['diffuse']}+{disc['specular'] if kind == BODY else kind}"}
    if 'normal' in disc:
        textures['normal'] = disc['normal']
    if kind == BODY and 'environment' in disc:
        textures['environment'] = disc['environment']
    return {'material': instance['material'], 'textures': textures}


def manifest(big):
    """vehicles.vehicle_manifest() for version 4."""
    paths = {e.path.lower(): e for e in big.entries}
    recipes, errors = {}, []
    for path, entry in sorted(paths.items()):
        if not path.startswith(RECIPES) or not path.endswith('.recipe'):
            continue
        stem = Path(entry.path).stem
        try:
            types_ = vehicles.material_types(big.read(paths[path.removesuffix('.recipe') + '.xml']))
            kinds = {name: MATERIALS[kind][0] for name, kind in types_.items() if kind in MATERIALS}
            recipe = levels(models.parse_recipe(big.read(entry)), kinds)
        except ERRORS as error:
            errors.append(f'{stem}: {error}')
            continue
        for part in recipe['parts']:
            for lod in part['lods']:
                lod['arena'] = f"{CONTENT}model/{recipe['name']}/{part['slot']}/0x{lod['model']}.rx2"
        recipes[stem] = {**recipe, 'kind': 'vehicle', 'xml': True, 'material_types': kinds}
    return {'version': vehicles.VERSION, 'archive': vehicles.ARCHIVE, 'recipes': recipes, 'errors': errors}


def half_positions(data, sections, base):
    """The positions (four half floats) of the mesh whose descriptor is at `base`."""
    u32 = lambda offset: struct.unpack_from('>I', data, base + offset)[0]
    layout = sections[u32(0x20)]
    layout = RX2._parse_vertex_descriptor(data, layout['file_offset'], layout['size'])
    place = next(e for e in layout['elements'] if e['usage_name'] == 'POSITION')
    if place['format'] != vehicles.FLOAT16_4:
        raise ValueError(f"unsupported position format {place['format']:#x}")
    raw, stride = sections[u32(0x2C) - 1], layout['stride']
    count = RX2._parse_vb_desc(data, sections[u32(0x2C)]['file_offset'])['byte_size'] // stride
    rows = np.frombuffer(data, np.uint8, count * stride, raw['file_offset']).reshape(count, stride)
    return rows[:, place['offset']:place['offset'] + 8].copy().view('>f2').astype(float)[:, :3]


def parse_model(path):
    """A model as vehicles.write_glb() reads it. The game's shader moves a vertex with its first bone alone."""
    parsed, data = RX2.parse_rx2(str(path)), Path(path).read_bytes()
    parsed['meshes'] = []
    for section in parsed['sections']:
        if section['type_code'] != skate1_character.MESH_DESCRIPTOR:
            continue
        base = section['file_offset']
        mesh = skate1_character.mesh(RX2, data, parsed['sections'], base, len(parsed['bones']))
        palette = mesh['used_bone_indices']
        mesh['positions'] = half_positions(data, parsed['sections'], base).tolist()
        mesh['skin_bones'] = [(palette[bones[0]], 0, 0, 0) for bones in mesh['skin_indices']]
        mesh['skin_weights'] = [(1., 0., 0., 0.)] * len(mesh['skin_bones'])
        parsed['meshes'].append(mesh)
    return parsed


class CarGlb(character_glb.Glb):
    """Scene 0 is the near car. The far levels (LOD1, LOD2) are in scene 1 with it: the engine draws a whole scene."""

    def save(self, path):
        doc = self.doc
        for material in doc['materials']:
            material['extras']['attrib_material'] = ROW_OF[material['extras']['kind']]
        root, = doc['scenes'][0]['nodes']
        lods = [i for i, node in enumerate(doc['nodes']) if 'mesh' in node]
        doc['nodes'][root]['children'] = [i for i in doc['nodes'][root]['children'] if i not in lods]
        doc['scenes'] = [{'name': 'near', 'nodes': [root, lods[0]]}, {'name': 'levels', 'nodes': [root, *lods]}]
        super().save(path)


def picture(name, decoded):
    """The image of a texture id of dressed(); `decoded` gives a disc texture as RGBA."""
    first, _, mask = name.partition('+')
    image = decoded(first).copy()
    if mask in (LIGHTS, FAR):
        image[..., 3] = 0
        if mask == LIGHTS:
            image[..., 1] = np.maximum(image[..., 1], UNPAINTED)
    elif mask:
        from PIL import Image
        # The cement truck's two textures differ in size.
        green = Image.fromarray(decoded(mask)[..., 1]).resize(image.shape[1::-1], Image.Resampling.BILINEAR)
        image[..., 3] = green
    else:
        # A constant alpha marks a normal map with its X in red.
        image[..., 3] = 255
    return image


def collision(recipe, read):
    decode = dynamic_props.decode_with_units
    with swapped(dynamic_props, 'decode_with_units', lambda data: decode(clustered_mesh(data))):
        return vehicles.recipe_collision(recipe, read)


def export(big, listed, output, work, report):
    """Writes the GLBs and the reflection cube: ({recipe: status}, {cube id: file}) of vehicles.export_models()."""
    from PIL import Image

    from tools.extract_default_skater import decode_texture, import_rx2_parser
    parser = import_rx2_parser(engine.TOOLS / 'vendor/utt')
    entries = {e.path.lower(): e for e in big.entries}
    work, output = Path(work), Path(output)
    for folder in (work, output):
        folder.mkdir(parents=True, exist_ok=True)

    def extract(path):
        if path.lower() not in entries:
            raise ValueError(f'{path} is not on the disc')
        target = work / Path(path).name
        if not target.exists():
            target.write_bytes(big.read(entries[path.lower()]))
        return target

    def decoded(name):
        target = work / f'{name}.disc.png'
        if not target.exists():
            decode_texture(parser, extract(f'{CONTENT}texture/0x{name}.rx2'), target)
        with Image.open(target) as image:
            return np.asarray(image.convert('RGBA'))

    def texture(name):
        target = work / f'{name}.png'
        if not target.exists():
            Image.fromarray(picture(name, decoded)).save(target)
        return target

    read = lambda path: extract(path).read_bytes()
    built, cubes = {}, {}
    for name, recipe in listed['recipes'].items():
        try:
            with swapped(character_glb, 'Glb', CarGlb):
                stats = vehicles.write_glb(recipe, lambda lod: extract(lod['arena']), texture, output / f'{name}.glb',
                                           types.SimpleNamespace(parse_rx2=parse_model))
        except ERRORS as error:
            built[name] = {'status': 'unavailable', 'error': str(error)}
            report(f'The car {name} is left out: {error}')
            continue
        used = {recipe['material_types'][i['material']] for p in recipe['parts'] for l in p['lods'] for i in l['instances']}
        stats['attrib_materials'] = {kind: [ROW_OF[kind]] for kind in sorted(used)}
        for cube_id in set(stats['environments']) - set(cubes):
            try:
                Image.fromarray(cube(parser, read(f'{CONTENT}texture/0x{cube_id}.rx2'))).save(output / f'env_{cube_id}.png')
                cubes[cube_id] = f'vehicles/env_{cube_id}.png'
            except ERRORS as error:
                report(f'The cars have no reflections ({cube_id}): {error}')
        try:
            solid = collision(recipe, read)
        except ERRORS as error:
            solid = None
            report(f'The car {name} collides as a box: {error}')
        # The disc's cars have no grab or grind lines of their own (Skate 3's sections for them are not there).
        built[name] = {'status': 'ready', 'file': f'vehicles/{name}.glb', **stats, 'grab_splines': [],
                       'grind_splines': [], 'collision': solid}
    return built, cubes


def rows(values, preset, lights, irradiance):
    """The engine's car rows (vehicle_material.wgsl) from a material's named values, the light preset and the light from
    all around. `lights`: the lamps' material, which takes two of the four lights and has neither highlight nor
    reflection. Row 9 is the color of the shade over row 5's w; an engine that does not read it uses ENGINE_AMBIENT.

    NOT RETAIL YET: the three weaker lights count with a quarter, their mean over all directions, and the highlight
    fades with the reflection."""
    vector = lambda name: np.array(values[name][:3]) * values[name][3]
    channels, bright = values['light_channels'], values['brightness_modulator']
    lamp = lambda name: np.array(preset[name]['sun_color'][:3]) * preset[name]['sun_intensity']
    weaker = ('sec_light',) if lights else ('sec_light', 'fill_light', 'rim_light')
    around = np.array(irradiance) * channels[2]
    tint = vector('diffuse_tint') * channels[1]
    shade = around + tint * sum(map(lamp, weaker)) / 4
    sunny = shade + tint * lamp('key_light')
    # The whole picture's factor carries the reflection's strength; the light is divided by it.
    gain = 1. if lights else bright[3] ** 2
    shade, sunny = shade ** 2 / gain, sunny ** 2 / gain
    gloss = np.zeros(3) if lights else ((vector('spec_tint') * bright[1] + vector('spec_tint2') * bright[2]) * channels[3]
        * np.array(preset['key_light']['sun_spec_color'][:3]) * preset['key_light']['sun_spec_intensity']) ** 2 / gain
    level = float(shade @ LUMA / (ENGINE_AMBIENT @ LUMA))
    out = np.zeros((10, 4))
    out[0, 1] = gain
    out[1] = *(sunny - shade), 2 * values['fresnel_exponent'][0]
    # A highlight around the half vector is as wide as one around the mirrored ray with a quarter of the power.
    out[2] = *gloss, values['spec_power'][0] / 4 * 2
    out[5, 3] = level
    out[9, :3] = shade / level
    return np.round(out, 5).tolist()


def materials(collections):
    table = Collections({'collections': collections})
    preset = shading.preset(table, PRESET)
    found = {}
    for kind, name in MATERIALS.values():
        values = shading.numbers(shading.resolve(table, shading.MATERIALS, name.removeprefix(shading.MODEL)))
        found[name] = {'params': rows(values, preset, kind == LIGHTS, skate1_character.DEFAULT_SH[0]), 'skate1': values}
    return found


def document(tables, listed, records, collections):
    doc = vehicles.vehicle_doc(tables, listed, records)
    doc['materials'] = materials(collections)
    doc['material_kinds'] = dict(ROW_OF)
    for model in doc['models'].values():
        model['disc_colours'] = {}
        for which in ('chassis', 'secondary'):
            colors = model[f'{which}_colours']
            model['disc_colours'][which] = colors
            model[f'{which}_colours'] = [[round(c * c, 6) for c in color[:3]] + color[3:] for color in colors]
    return doc


def convert(game_root, private, work, tables, rows, records, report):
    """`tables`: tables.json; `rows`: the game's settings; `records`: the painted vehicle census records. A car that fails
    is left out alone. Returns vehicles.json, or None without cars."""
    output, work = Path(private) / 'living_world', Path(work) / 'vehicles'
    try:
        report('Preparing the traffic')
        big = open_big(Path(game_root) / vehicles.ARCHIVE)
        listed = manifest(big)
        for error in listed['errors']:
            report(f'A car is left out: {error}')
        built, listed['environments'] = export(big, listed, output / 'vehicles', work, report)
        for name, state in built.items():
            listed['recipes'][name]['glb'] = state
        doc = document(tables, listed, records, rows)
    except ERRORS as error:
        report(f'The traffic is left out: {error}')
        return None
    finally:
        shutil.rmtree(work, ignore_errors=True)
    (output / 'vehicles.json').write_text(json.dumps(doc, indent=1), encoding='utf-8')
    for problem in vehicles.validate(tables, doc, output):
        report(f'Traffic: {problem}')
    return doc
