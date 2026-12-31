"""Synthetic environment references, independent of owned game assets."""
import struct
import unittest
from .environment import Collections, field, key_hash, sky_parameters, world_environment, fog_parameters
from .render_parameters import exposure_parameters
from .retail_material import _retail_render_flags, _retail_shader_family


def raw(*values):
    return struct.pack('>'+'f'*len(values), *values).hex()


def row(cls, key, parent='', **fields):
    return {'class': cls, 'key': key, 'parent': parent,
            'fields': {k: {'type': 'fixture', 'data': v} for k, v in fields.items()}}


class EnvironmentTests(unittest.TestCase):
    def test_exposure_follows_location_reference_and_inheritance(self):
        rows = [row('render_locations', 'park', Hash_C345507C4B9B6F62=struct.pack('>2Q', key_hash('park_exposure'), 0).hex()),
                row('rendering', 'base', auto_exposure_target_luminance=raw(.25), auto_exposure_min=raw(.75), auto_exposure_max=raw(2.5), auto_exposure_damping=raw(.5)),
                row('rendering', 'park_exposure', 'base', auto_exposure_max=raw(1.5))]
        result = exposure_parameters(Collections({'collections': rows}), 'park')
        self.assertEqual(result['max'], 1.5)
        self.assertEqual(result['min'], .75)
        self.assertEqual(result['rendering_chain'], ['park_exposure', 'base'])
    def test_world_reference_and_inheritance_select_default_fog(self):
        rows = [
            row('world', 'base', Hash_C7A0A84F018E87BA='world/models/sky',
                Hash_2A0BF629355AFB15='world/models/sky_Textures',
                Hash_7E23D10785C43717=struct.pack('>2Q', key_hash('park'), 0).hex()),
            row('world', 'test', 'base'),
            row('render_locations', 'default', sun_position=raw(1, 0, 0),
                Hash_2E9AAECD1C29F81F=raw(150),
                material_fog=struct.pack('>3Q', key_hash('material_fog'), key_hash('default'), 0).hex()),
            row('render_locations', 'park', 'default', sun_position=raw(0, 3, 4)),
            row('material_fog', 'default', fog_near=raw(20), fog_far=raw(1000),
                fog_colour=raw(.1, .2, .3, 1), fog_power=raw(2), fog_max=raw(.5)),
            row('material_fog', 'fog_default', 'default', fog_far=raw(200)),
        ]
        env = world_environment(Collections({'collections': rows}), 'test')
        self.assertEqual(env['sun_direction'], [0, .6, .8])
        self.assertEqual(env['anchor_height'], 150)
        self.assertEqual(env['location_chain'], ['park', 'default'])
        self.assertEqual(env['fog']['fog_far'], [1000])
        self.assertEqual(env['sky_model'], 'world/models/sky')

    def test_native_fog_rows_and_distance_boundaries(self):
        fog = dict(fog_near=[100.], fog_far=[2000.], fog_power=[2.],
                   fog_max=[.5], fog_colour=[.1, .2, .3, 1.])
        frame = fog_parameters(fog)
        self.assertEqual(frame['colour'], [.05, .1, .15, -.5])
        def opacity(distance):
            x = max(0., min(1., distance * frame['ramp'][0] + frame['ramp'][1]))
            return .5 * x ** frame['ramp'][2]
        self.assertEqual(opacity(0.), 0.)
        self.assertAlmostEqual(opacity(100.), 0.)
        self.assertAlmostEqual(opacity(1050.), .125)
        self.assertAlmostEqual(opacity(2000.), .5)
        self.assertAlmostEqual(opacity(3000.), .5)
        fog['fog_far'] = [100.]
        with self.assertRaises(ValueError): fog_parameters(fog)

    def test_unnamed_hashes_and_cycle_rejection(self):
        cls = f'Hash_{key_hash("world"):016X}'
        c = Collections({'collections': [row(cls, 'a', 'b', value='child'),
                                         row(cls, 'b', value='parent')]})
        values, _ = c.resolve('world', 'a')
        self.assertEqual(field(values, 'value'), 'child')
        c.rows[key_hash('world'), key_hash('b')]['parent'] = 'a'
        with self.assertRaises(ValueError):
            c.resolve('world', 'a')

    def test_sky_requires_complete_array_and_shader_collection(self):
        r = row('material_sky', 'default')
        r['fields']['m_params'] = {'type': 'Attrib::Types::Vector4', 'data': 'header'}
        c = Collections({'collections': [r]})
        with self.assertRaises(ValueError):
            sky_parameters(c, 'sky.default')
        r['fields']['m_params']['array'] = {'items': [raw(.5, .25, 0, 0)]}
        self.assertEqual(sky_parameters(c, 'sky.default')['multiplier'], .25)
        with self.assertRaises(KeyError):
            sky_parameters(c, 'sky.missing')


class TransparentEnvironmentMaterialTests(unittest.TestCase):
    def test_transparent_environment_has_its_own_family(self):
        # transparentenvironment_defaultPS (chain-link fences), blended.
        self.assertEqual(_retail_shader_family('environment.transparent'), 16)
        self.assertEqual(_retail_render_flags('environment.transparent', 2) & 2, 2)
        self.assertEqual(_retail_shader_family('environment.reflective_trans'), 13)

    def test_advertisement_has_its_own_family(self):
        # advertisement_defaultPS (billboards), opaque.
        self.assertEqual(_retail_shader_family('advertisement.default'), 17)
        self.assertEqual(_retail_render_flags('advertisement.default', 0), 0)

    def test_incandescent_transparent_has_its_own_family(self):
        # transparentincandescent_defaultPS (lit signs).
        self.assertEqual(_retail_shader_family('incandescent.transparent'), 18)
        self.assertEqual(_retail_shader_family('incandescent.default'), 12)
        self.assertEqual(_retail_shader_family('incandescent.videoscreen'), 12)

    def test_animated_flag_has_its_own_family(self):
        self.assertEqual(_retail_shader_family('animated.flag'), 21)
        self.assertEqual(_retail_shader_family('animated.tree'), 10)

    def test_traffic_lights_have_their_own_families(self):
        self.assertEqual(_retail_shader_family('trafficlight.one'), 19)
        self.assertEqual(_retail_shader_family('trafficlight.two'), 20)


if __name__ == '__main__':
    unittest.main()


class DynamicObjectMaterialTests(unittest.TestCase):
    def test_props_classify_as_their_own_family(self):
        from .retail_material import _retail_shader_family, _retail_render_flags
        self.assertEqual(_retail_shader_family('dynamicobject.default'), 15)
        self.assertEqual(_retail_shader_family('dynamicobject.alphatest'), 15)
        self.assertEqual(_retail_render_flags('dynamicobject.alphatest', 1) & 5, 5)
        # Neighboring families are unchanged.
        self.assertEqual(_retail_shader_family('environment.default'), 1)
        self.assertEqual(_retail_shader_family('incandescent.backlituvscroll'), 14)
        self.assertEqual(_retail_shader_family('vehicle.default'), 0)

    def test_dynamicobject_m_params_are_exported_per_variant(self):
        import json
        from pathlib import Path
        from tempfile import TemporaryDirectory
        from .render_parameters import convert
        params = [raw(.4, 1., 0., 0.), raw(.04, .04, .04, 0.)]
        def material(key):
            r = row('material_dynamicobject', key)
            r['fields']['m_params'] = {'type': 'fixture', 'data': '', 'array': {'items': params}}
            return r
        exposure = row('Hash_1FFDC8E3ACA07C1F', 'auto_exposure', auto_exposure_target_luminance=raw(.25),
                       auto_exposure_min=raw(.75), auto_exposure_max=raw(2.5), auto_exposure_damping=raw(.5))
        data = {'collections': [material('default'), material('alphatest'), exposure]}
        with TemporaryDirectory() as tmp:
            self.assertEqual(convert(Path(tmp), data), 2)
            result = json.loads((Path(tmp) / 'private/render-parameters.json').read_text(encoding='utf-8'))
        for name in ('dynamicobject.default', 'dynamicobject.alphatest'):
            self.assertEqual([[round(v, 6) for v in r] for r in result[name]], [[.4, 1., 0., 0.], [.04, .04, .04, 0.]])

    def test_prop_world_shadow_values_come_from_cascade_shadowmap(self):
        import json
        from pathlib import Path
        from tempfile import TemporaryDirectory
        from .render_parameters import convert
        exposure = row('Hash_1FFDC8E3ACA07C1F', 'auto_exposure', auto_exposure_target_luminance=raw(.25),
                       auto_exposure_min=raw(.75), auto_exposure_max=raw(2.5), auto_exposure_damping=raw(.5))
        csm = row('rendering', 'cascade_shadowmap', Hash_025E617C7D1937D0=raw(.0025, .005, .012),
                  Hash_02064C6BA5928870=raw(.06), Hash_7CF59B3581056A13=raw(28.8), Hash_3DA30A653B340F2E=raw(1.8),
                  Hash_43068E047BC3FEDF=raw(7.2), Hash_519DAFE05B687030=raw(28.8), Hash_AED1DC9295489604=raw(12.0))
        with TemporaryDirectory() as tmp:
            convert(Path(tmp), {'collections': [exposure, csm]})
            result = json.loads((Path(tmp) / 'private/render-parameters.json').read_text(encoding='utf-8'))
        self.assertEqual([[round(v, 4) for v in r] for r in result['rendering.cascade_shadowmap']],
                         [[.0025, .005, .012, .06], [28.8, 12., 0., 0.]])
        self.assertEqual([[round(v, 4) for v in r] for r in result['rendering.cascade_splits']], [[1.8, 7.2, 28.8, 0.]])
        with TemporaryDirectory() as tmp:
            convert(Path(tmp), {'collections': [exposure]})
            result = json.loads((Path(tmp) / 'private/render-parameters.json').read_text(encoding='utf-8'))
        self.assertNotIn('rendering.cascade_shadowmap', result)
        self.assertNotIn('rendering.cascade_splits', result)

    def test_bloom_rows_are_exported_with_their_threshold_and_gains(self):
        import json
        from pathlib import Path
        from tempfile import TemporaryDirectory
        from .render_parameters import convert
        exposure = row('Hash_1FFDC8E3ACA07C1F', 'auto_exposure', auto_exposure_target_luminance=raw(.25),
                       auto_exposure_min=raw(.75), auto_exposure_max=raw(2.5), auto_exposure_damping=raw(.5))
        bloom = row('post_fx', 'bloom', Hash_2F9398CE56F39D91=raw(0.), Hash_C3018871C4701984=raw(0.),
                    Hash_1C226B5FDD1A430D=raw(.4), Hash_9EF7C9EADE67E97C=raw(0.), Hash_8E28805B5A916828=raw(3.),
                    Hash_F3DCD6B381BCE484=raw(.1), Hash_88EBAC70289B826D=raw(.5))
        with TemporaryDirectory() as tmp:
            convert(Path(tmp), {'collections': [exposure, bloom]})
            result = json.loads((Path(tmp) / 'private/render-parameters.json').read_text(encoding='utf-8'))
        self.assertEqual([[round(v, 4) for v in r] for r in result['post_fx.bloom']], [[0., 0., .4, 0.], [3., .1, .5, 0.]])
        self.assertNotIn('post_fx.bloom_failure', result)
        self.assertNotIn('post_fx.flare', result)

    def test_each_map_gets_the_bloom_row_its_environment_names(self):
        from .environment import Collections
        from .render_parameters import bloom_rows, map_locations
        park = row('post_fx', 'bloom_park', Hash_2F9398CE56F39D91=raw(0.), Hash_C3018871C4701984=raw(0.),
                   Hash_1C226B5FDD1A430D=raw(.5), Hash_9EF7C9EADE67E97C=raw(1.), Hash_8E28805B5A916828=raw(.5),
                   Hash_F3DCD6B381BCE484=raw(.6), Hash_88EBAC70289B826D=raw(1.))
        world = row('world', 'dist_park', WorldStream='DIST_Park', Hash_7E23D10785C43717=f'{0x1234:016X}' + '0' * 16)
        collections = Collections({'collections': [park, world]})
        self.assertEqual(list(map_locations(collections)), [('park', 0x1234)])
        self.assertEqual([[round(v, 4) for v in r] for r in bloom_rows(collections, 'bloom_park')],
                         [[0., 0., .5, 1.], [.5, .6, 1., 0.]])
        self.assertIsNone(bloom_rows(collections, 'missing'))

    def test_flare_ghosts_are_exported_as_color_and_scale(self):
        import json
        from pathlib import Path
        from tempfile import TemporaryDirectory
        from .render_parameters import convert
        exposure = row('Hash_1FFDC8E3ACA07C1F', 'auto_exposure', auto_exposure_target_luminance=raw(.25),
                       auto_exposure_min=raw(.75), auto_exposure_max=raw(2.5), auto_exposure_damping=raw(.5))
        flare = row('post_fx', 'flare', Hash_D595E1BCCCCAE498=raw(.8), Hash_8E41240EB411C3C9=raw(.2, 0., 0.),
                    Hash_BB540AF88A2DDBCC=raw(1.6), Hash_F4310B77CB1B0CFC=raw(.2, 0., 0.),
                    Hash_36602B304C3393A9=raw(1.75), Hash_A3F3CA8449FFC068=raw(0., .2, 0.),
                    Hash_24BCB3042B34060C=raw(2.), Hash_D8919CB47B54A839=raw(0., 0., .2),
                    Hash_CEBF3C18E9C518B5=raw(6.), Hash_0DB3D3533AE66235=raw(.2, 0., 0.),
                    Hash_8ADF46AF5D76969A=raw(0.), Hash_D2923D1320CE3600=raw(0., 0., 0.))
        with TemporaryDirectory() as tmp:
            convert(Path(tmp), {'collections': [exposure, flare]})
            result = json.loads((Path(tmp) / 'private/render-parameters.json').read_text(encoding='utf-8'))
        self.assertEqual([[round(v, 4) for v in r] for r in result['post_fx.flare']],
                         [[.2, 0., 0., .8], [.2, 0., 0., 1.6], [0., .2, 0., 1.75], [0., 0., .2, 2.], [.2, 0., 0., 6.], [0., 0., 0., 0.]])
