"""Export complete authored parameter rows for additional presentation shaders."""
import json
import struct
from .environment import Collections, key_hash


def exposure_parameters(collections, location):
    fields, chain = collections.resolve('render_locations', location)
    key = int(fields[key_hash('Hash_C345507C4B9B6F62')]['data'][:16], 16)
    rendering, rendering_chain = collections.resolve('rendering', key)
    values = {n: struct.unpack('>f', bytes.fromhex(rendering[key_hash('auto_exposure_'+n)]['data']))[0]
              for n in ('target_luminance', 'min', 'max', 'damping')}
    return dict(values, location_chain=chain, rendering_chain=rendering_chain)


def bloom_rows(collections, key):
    """A post_fx bloom record as two rows: the first four fields (?, ?, threshold, saturation offset), then the gains."""
    try:
        fields, _ = collections.resolve('post_fx', key)
    except KeyError:
        return None
    values = [fields.get(key_hash(h), {}).get('data', '') for h in (
        'Hash_2F9398CE56F39D91', 'Hash_C3018871C4701984', 'Hash_1C226B5FDD1A430D', 'Hash_9EF7C9EADE67E97C',
        'Hash_8E28805B5A916828', 'Hash_F3DCD6B381BCE484', 'Hash_88EBAC70289B826D')]
    if any(len(v) < 8 for v in values):
        return None
    floats = [struct.unpack('>f', bytes.fromhex(v[:8]))[0] for v in values]
    return [floats[:4], floats[4:] + [0.0]]


def map_locations(collections):
    """(map name in lower case, its render_locations key) of every world record with its own district stream."""
    for (cls, key), row in collections.rows.items():
        if cls != key_hash('world'):
            continue
        own_stream = next((v['data'] for k, v in row['fields'].items() if key_hash(k) == key_hash('WorldStream')), None)
        if not own_stream or not own_stream.startswith('DIST_'):
            continue
        world, _ = collections.resolve(cls, key)
        yield own_stream.removeprefix('DIST_').casefold(), int(world[key_hash('Hash_7E23D10785C43717')]['data'][:16], 16)


def convert(assets, converted):
    collections = Collections(converted)
    result = {}
    aliases = ('default', 'reflection', 'backlituvscroll', 'transparent',
               'flowing', 'flowingalpha', 'alpha', 'skatepark', 'videoscreen', 'alphatest', 'flag', 'diffuse', 'decal')
    for (cls, key), row in collections.rows.items():
        # dynamicobject: the props' m_params (dynamicobject_defaultPS c14..c15).
        # advertisement: m_params.y = 0.35 scales billboards (advertisement_defaultPS slot 34).
        # animated.flag: the cloth sway amplitudes, frequencies and phases (vertexanimate_defaultVS c8..c10).
        # environmentpark: the skate.Park pieces' c18 (.y the fog scale; alphatest row 1 its ambient, research b443).
        for family in ('water', 'ocean', 'incandescent', 'dynamicobject', 'advertisement', 'animated', 'environmentpark'):
            if cls != key_hash('material_' + family):
                continue
            fields, _ = collections.resolve(cls, key)
            raw = fields.get(key_hash('m_params'), {}).get('array', {}).get('items', [])
            if not raw:
                continue
            name = next((n for n in aliases if key_hash(n) == key), row['key'])
            result[family + '.' + name] = [struct.unpack('>4f', bytes.fromhex(r)) for r in raw]
    # g_ViewDotLight inputs (sub_828012D0): light direction, (bias, scale), (tree floor, light floor). Every disc has
    # the record; without it (partial or synthetic data) the game keeps the retail values (`ViewDotLightParams`).
    try:
        fields, _ = collections.resolve('rendering', 'default')
    except KeyError:
        fields = {}
    rows = []
    for name, count in (('Hash_D900AEF7EA4D75A2', 4), ('Hash_222CBA2D46EA6839', 4),
                        ('Hash_9CDB53D164E5DA30', 1), ('Hash_0279CCE002B46BC4', 1)):
        field = fields.get(key_hash(name), {})
        data = (field.get('array', {}).get('items') or [field.get('data', '')])[0]
        rows.append(list(struct.unpack('>%df' % count, bytes.fromhex(data[:8 * count]))) if data else None)
    if all(rows):
        result['rendering.default'] = [rows[0], rows[1], rows[2] + rows[3] + [0.0, 0.0]]
    # The props' world shadow (research b1022, sub_827FFFB0): g_CSMSelfBias xyz / w (w floors the world shadow term of
    # dynamicobject_defaultPS) and the world shadow window, from rendering/cascade_shadowmap. Without the record the
    # game leaves the term lit.
    try:
        csm, _ = collections.resolve('rendering', 'cascade_shadowmap')
    except KeyError:
        csm = {}
    bias = csm.get(key_hash('Hash_025E617C7D1937D0'), {}).get('data', '')
    floor = csm.get(key_hash('Hash_02064C6BA5928870'), {}).get('data', '')
    window = csm.get(key_hash('Hash_7CF59B3581056A13'), {}).get('data', '')
    # The height range (m) the self bias is a fraction of: doc 27 D9d. 0 without it (the engine's one bias stays).
    depth_range = csm.get(key_hash('Hash_AED1DC9295489604'), {}).get('data', '')
    depth_range = struct.unpack('>f', bytes.fromhex(depth_range[:8]))[0] if len(depth_range) >= 8 else 0.0
    if len(bias) >= 24 and len(floor) >= 8 and len(window) >= 8:
        xyz = list(struct.unpack('>3f', bytes.fromhex(bias[:24])))
        result['rendering.cascade_shadowmap'] = [
            xyz + [struct.unpack('>f', bytes.fromhex(floor[:8]))[0]],
            [struct.unpack('>f', bytes.fromhex(window[:8]))[0], depth_range, 0.0, 0.0],
        ]
    # The sun's cascade far splits (CSM field note, research menus-m6/trick-guide-csm-fields.md section 2): three
    # increasing distances in meters, one cascade each.
    splits = [csm.get(key_hash(name), {}).get('data', '') for name in
              ('Hash_3DA30A653B340F2E', 'Hash_43068E047BC3FEDF', 'Hash_519DAFE05B687030')]
    if all(len(s) >= 8 for s in splits):
        result['rendering.cascade_splits'] = [[struct.unpack('>f', bytes.fromhex(s[:8]))[0] for s in splits] + [0.0]]
    # The bloom rows retail binds (827EB510; research b1212): layout +0..+24 = (?, ?, threshold, saturation offset,
    # gain x / y / z); y and z are the level 2 / 3 blur gains.
    for name in ('bloom', 'bloom_failure', 'bloom_hall_of_meat', 'bloom_success', 'bloom_femain'):
        if rows := bloom_rows(collections, name):
            result['post_fx.' + name] = rows
    # The row each map's environment names (82800FF8 rebinds it with the district; research b1217).
    for map_name, location in map_locations(collections):
        reference = collections.resolve('render_locations', location)[0].get(key_hash('Hash_FCA631C5B7DE4BE2'), {}).get('data', '')
        if len(reference) >= 16 and (rows := bloom_rows(collections, int(reference[:16], 16))):
            result['post_fx.bloom@' + map_name] = rows
    # bloom_ghost's six ghosts (827EF1F0, post_fx `flare`; research b1214): one row each, (r, g, b, scale); the shader
    # samples at (uv - 0.5) * -scale + 0.5.
    try:
        flare, _ = collections.resolve('post_fx', 'flare')
    except KeyError:
        flare = {}
    ghosts = []
    for scale, color in (('Hash_D595E1BCCCCAE498', 'Hash_8E41240EB411C3C9'), ('Hash_BB540AF88A2DDBCC', 'Hash_F4310B77CB1B0CFC'),
                         ('Hash_36602B304C3393A9', 'Hash_A3F3CA8449FFC068'), ('Hash_24BCB3042B34060C', 'Hash_D8919CB47B54A839'),
                         ('Hash_CEBF3C18E9C518B5', 'Hash_0DB3D3533AE66235'), ('Hash_8ADF46AF5D76969A', 'Hash_D2923D1320CE3600')):
        s = flare.get(key_hash(scale), {}).get('data', '')
        c = flare.get(key_hash(color), {}).get('data', '')
        if len(s) >= 8 and len(c) >= 24:
            ghosts.append(list(struct.unpack('>3f', bytes.fromhex(c[:24]))) + [struct.unpack('>f', bytes.fromhex(s[:8]))[0]])
    if len(ghosts) == 6:
        result['post_fx.flare'] = ghosts
    path = assets / 'private/render-parameters.json'
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(result), encoding='utf-8')
    fields, _ = collections.resolve('Hash_1FFDC8E3ACA07C1F', 'auto_exposure')
    exposure = {n: struct.unpack('>f', bytes.fromhex(fields[key_hash('auto_exposure_'+n)]['data']))[0]
                for n in ('target_luminance', 'min', 'max', 'damping')}
    (assets / 'private/exposure.json').write_text(json.dumps(exposure), encoding='utf-8')
    profiles = {name: exposure_parameters(collections, location) for name, location in map_locations(collections)}
    (assets / 'private/exposure-profiles.json').write_text(json.dumps(profiles, indent=2), encoding='utf-8')
    return len(result)
