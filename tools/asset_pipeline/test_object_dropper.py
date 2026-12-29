import unittest

from .environment import Collections
from .object_dropper import categories, items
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


if __name__ == '__main__':
    unittest.main()
