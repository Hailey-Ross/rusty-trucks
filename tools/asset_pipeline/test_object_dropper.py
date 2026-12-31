import json
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from .environment import Collections
from .object_dropper import categories, export_bounds, export_terrain, items, park_bounds, snap_points, terrain_items, tuning
from .park_layout import recipe

RECIPE = b'''<?xml version="1.0" standalone="yes" ?>
<compositeasset n="dynamic_db" type="Dynamic">
    <comp n="DMO_Barriers">
        <mod id="0x10" n="am_DMO_Glbl_safetyBarrierLong"><lod arenaid="0xA0" /></mod>
    </comp>
    <comp n="DMO_Misc">
        <mod id="0x20" n="ab_DMO_GLBL_Pylon"><cap.FPSCost value="11000" /><lod arenaid="0xB0" /></mod>
        <mod id="0x30" n="gb_DMO_GLBL_TMobileManualPad"><cap.Unlock value="skatepark_unlock_tmobile_1" /><lod arenaid="0xC0" /></mod>
    </comp>
</compositeasset>'''

STATIC = b'''<?xml version="1.0" standalone="yes" ?>
<compositeasset n="static_db" type="Static">
    <comp n="Plaza">
        <mod id="0x40" n="ba_bigstairs_lrg_Downtown"><cap.Unlock value="skatepark_unlock_plaza" /><cap.AdvanceSnap value="True" /><lod arenaid="0xD0" /></mod>
    </comp>
    <comp n="Teleports"><mod id="0x50" n="qa_SkateParkTeleportStart1"><lod arenaid="0xE0" /></mod></comp>
    <comp n="Spawner"><mod id="0x60" n="SkatePark_Spawner"><lod arenaid="0xF0" /></mod></comp>
</compositeasset>'''


def row(key, parent, name, top, comp=None, order=None):
    fields = {'Hash_551FA5F0841F22A9': {'type': 'EA::Reflection::Text', 'data': name},
              'Hash_4FA8A96EDB870444': {'type': 'EA::Reflection::Text', 'data': name},
              'Hash_24F106C93466A143': {'type': 'EA::Reflection::Bool', 'data': '01000000' if top else '00000000'}}
    if comp:
        fields['Hash_E110094B3121CE36'] = {'type': 'EA::Reflection::Text', 'data': comp}
    if order is not None:
        fields['Hash_EBF090FD5D04A1C6'] = {'type': 'EA::Reflection::Int32', 'data': f'{order:08X}'}
    return dict(**{'class': 'fe_park_categories'}, key=key, parent=parent, fields=fields)


class Sources:
    def __init__(self):
        self.dynamic = recipe(RECIPE)


class ObjectDropperCatalog(unittest.TestCase):
    def test_recipe_rows_keep_their_comp(self):
        rows = recipe(RECIPE)
        self.assertEqual({r['name']: r['comp'] for r in rows.values()},
                         {'am_DMO_Glbl_safetyBarrierLong': 'DMO_Barriers', 'ab_DMO_GLBL_Pylon': 'DMO_Misc',
                          'gb_DMO_GLBL_TMobileManualPad': 'DMO_Misc'})

    def test_items_carry_cost_and_unlock(self):
        listed = {i['name']: i for i in items(Sources())}
        self.assertEqual(listed['ab_DMO_GLBL_Pylon']['fps_cost'], 11000)
        self.assertIsNone(listed['ab_DMO_GLBL_Pylon']['unlock'])
        self.assertEqual(listed['gb_DMO_GLBL_TMobileManualPad']['unlock'], 'skatepark_unlock_tmobile_1')
        self.assertEqual(listed['am_DMO_Glbl_safetyBarrierLong']['arena'], '00000000000000A0')

    def test_categories_tie_sub_categories_to_their_tab_by_parent(self):
        c = Collections(dict(collections=[row('dmo1', '', 'props', True, order=0x1E),
                                          row('dmo_barriers', 'dmo1', 'barriers', False, 'dmo_barriers', 100)]))
        got = {x['key']: x for x in categories(c)}
        self.assertEqual(got['dmo1']['top_level'], True)
        self.assertIsNone(got['dmo1']['parent'])
        self.assertEqual((got['dmo_barriers']['parent'], got['dmo_barriers']['comp'], got['dmo_barriers']['order'],
                          got['dmo_barriers']['top_level']), ('dmo1', 'dmo_barriers', 100, False))

    def test_the_highlight_colors_are_exported_per_channel(self):
        def record(cls, key, **fields):
            return {'class': cls, 'key': key, 'parent': '', 'fields': {name: dict(type='', data=data) for name, data in fields.items()}}
        vault = Collections({'collections': [
            record('skatepark_presentation', 'selection', Hash_D6FCB5BC06496E85='3E8000003F0000003F8000003F800000', Hash_89ED956F70FD3D33='00'),
            record('post_fx', 'edgedetect', Hash_E5E6683FC59F2177='40000000')]})
        self.assertEqual(tuning(vault), dict(look_outline=2.0, look_held_red=0.25, look_held_green=0.5, look_held_blue=1.0))

    def test_terrain_comes_from_the_static_comps_a_category_names(self):
        sources = Sources()
        self.assertEqual(terrain_items(sources, [dict(comp='plaza')]), [], 'no static recipe')
        sources.static = recipe(STATIC)
        found = terrain_items(sources, [dict(comp='plaza'), dict(comp='teleports'), dict(comp=None)])
        self.assertEqual([(i['name'], i['comp'], i['unlock']) for i in found],
                         [('ba_bigstairs_lrg_Downtown', 'Plaza', 'skatepark_unlock_plaza'), ('qa_SkateParkTeleportStart1', 'Teleports', None)])

    def test_a_piece_costs_its_collision_triangles_and_one_without_a_model_is_missing(self):
        sources = Sources()
        sources.static = recipe(STATIC)
        rows = terrain_items(sources, [dict(comp='plaza'), dict(comp='teleports')])
        template = dict(meshes=[dict(retail_texture_ids=dict(diffuse='a', lightmap='b'))], collision=dict(triangles=[0, 1, 2]))

        def decode(_, piece, __):
            if piece.endswith('50'):
                raise ValueError('no model')
            return template, {}
        with mock.patch('tools.asset_pipeline.park_layout.piece_template', decode), \
                mock.patch('tools.asset_pipeline.dynamic_props.write_placements', return_value={}) as write, \
                mock.patch('tools.asset_pipeline.object_dropper.snap_points', return_value=[[1] + [0.0] * 12]), \
                mock.patch.multiple(sources, create=True, models={}, read=lambda *_: b''), \
                mock.patch.object(Path, 'write_text') as text:
            missing = export_terrain(sources, rows, Path('out'), Path('work'), lambda _: None)
        self.assertEqual(missing, ['0000000000000050'])
        self.assertEqual((rows[0]['cost'], 'cost' in rows[1]), (3, False))
        _, _, placements, templates, _, package = write.call_args.args
        self.assertEqual([p['template_id'] for p in placements], ['0000000000000040'])
        self.assertEqual(templates['0000000000000040']['meshes'][0]['retail_texture_ids'], dict(diffuse='a'), 'the park binds its own lightmap')
        self.assertEqual(package.name, 'object-dropper.terrain.skate')
        snaps = json.loads(text.call_args.args[0])
        self.assertEqual((snaps['points'], snaps['advance']), ({'0000000000000040': [[1] + [0.0] * 12]}, ['0000000000000040']))

    def worlds(self):
        def world(key, parent, **fields):
            return {'class': 'world', 'key': key, 'parent': parent, 'fields': fields}
        ids = lambda *values: dict(array=dict(items=['00022829' + '0' * 8 + v for v in values]))
        text = lambda value: dict(data=value)
        return Collections(dict(collections=[
            world('parks', '', WorldStream=text('dist'), Hash_95C47ACE54C98A6D=ids()),
            world('mega', 'parks', Hash_79B248E8469DC5DA=text('skatepark\\Mega_Full.park'), Hash_A9AD0071A6ADCC33=text('Mega_Volumes'),
                  Hash_95C47ACE54C98A6D=ids('2C70170600250BAD', '2C70170600250BAE')),
            world('mega_night', 'parks', Hash_79B248E8469DC5DA=text('skatepark\\mega_full.park')),
            world('open', 'parks', Hash_79B248E8469DC5DA=text('skatepark\\Open.park'))]))

    def test_a_layout_takes_the_volumes_of_its_world_row(self):
        self.assertEqual(park_bounds(self.worlds()),
                         {'mega_full': (['2c70170600250bad', '2c70170600250bae'], 'Mega_Volumes'), 'open': ([], None)})

    def test_the_boxes_come_from_the_hull(self):
        shape = dict(center=[1.0, 2.0, 3.0], axes=[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], half_extents=[4.0, 5.0, 6.0], fatness=0.0)
        entry = mock.Mock(path='data\\content\\missions\\Mega_Volumes\\cSim_Global.xsf')
        other = mock.Mock(path='data\\content\\missions\\Mega_Volumes2\\cSim_Global.xsf')
        missions = mock.Mock(entries=[entry, other])
        missions.extract_entries.side_effect = lambda entries, folder: [folder/'hull'/'cSim_Global.xsf' for _ in entries]
        with tempfile.TemporaryDirectory() as folder, \
                mock.patch('tools.asset_pipeline.map_volumes.district_volumes',
                           return_value=[dict(instance_id='2c70170600250bad', shape=shape), dict(instance_id='1', shape=shape)]):
            export_bounds(self.worlds(), missions, Path(folder), Path(folder)/'work', lambda _: None)
            written = json.loads((Path(folder)/'object-dropper.bounds.json').read_text(encoding='utf-8'))['layouts']
        self.assertEqual(missions.extract_entries.call_args.args[0], [entry])
        self.assertEqual(written['mega_full']['volumes'], ['2c70170600250bad', '2c70170600250bae'])
        self.assertEqual(list(written['mega_full']['boxes']), ['2c70170600250bad'], 'the other one is left to the map')
        self.assertEqual(written['mega_full']['boxes']['2c70170600250bad']['half_extents'], [4.0, 5.0, 6.0])
        self.assertEqual(written['open'], dict(volumes=[], boxes={}))

    def test_snap_points_are_the_type_8_hotpoints_only(self):
        axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
        points = [dict(type=8, extra=2, position=[1.0, 2.0, 3.0], axes=axes), dict(type=0, extra=0, position=[0.0] * 3, axes=axes)]
        with mock.patch('tools.asset_pipeline.hotpoint_data.rx2_hotpoints', return_value={'A': points}):
            self.assertEqual(snap_points(b''), [[2, 1.0, 2.0, 3.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]])


if __name__ == '__main__':
    unittest.main()
