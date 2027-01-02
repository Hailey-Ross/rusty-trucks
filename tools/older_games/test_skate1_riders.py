import unittest

from tools.asset_pipeline.vlt import hash64
from tools.older_games import skate1_riders as s1


def row(cls, key, parent='', **fields):
    return {'class': cls, 'key': key, 'parent': parent, 'fields': fields}


class Riders(unittest.TestCase):
    def test_a_rider_takes_its_parents_look_and_its_own_profile(self):
        ref = {'type': 'Attrib::RefSpec', 'data': f'{hash64(s1.PROFILES):016X}{hash64("pro_a"):016X}'}
        hashed = f'Hash_{hash64(s1.CHARACTERS):016X}'
        doc = s1.profiles([
            row(hashed, 'ip_a', **{s1.MODEL: {'type': 'tModelInfo', 'data': '0000000700000000'}}),
            row(hashed, 'a_follow', 'ip_a', **{s1.PROFILE: ref}),
            row(s1.PROFILES, 'pro_a')], lambda field: {'00000007': 'IP_a'}[field['data']])
        self.assertEqual(doc['ai_characters']['a_follow'], dict(parent='ip_a', profile='pro_a', look='a_follow', model='IP_a'))
        self.assertIsNone(doc['ai_characters']['ip_a']['profile'])
        self.assertEqual(doc['characters']['a_follow']['aiprofile'], 'pro_a')
        self.assertTrue(all(doc['ai_skater_profiles']['pro_a']['fields'][name] for name in s1.CAPABILITIES))


    def test_the_city_takes_locals_at_once_and_pros_when_the_career_brings_them(self):
        actor = lambda key, model: dict(look=key, model=model)
        riders = s1.free_riders({a['look']: a for a in (
            actor('ryan_gallant', 'rhyan_gallant'), actor('shingo', 'IP_shingo'), actor('ambient_skater01', 'Local_05'),
            actor('ambient_skater08', 'Local_08'), actor('danny_way', None))},
            {'ryan_gallant', 'shingo', 'street_medium', 'racing_easy', 'danny_way'})
        self.assertEqual(riders, {
            'city_ryan_gallant': dict(recipe='rhyan_gallant', aiprofile='ryan_gallant', voice=None, pro_index=19, unlock='rhyan_gallant'),
            'city_shingo': dict(recipe='IP_shingo', aiprofile='shingo', voice=None, pro_index=29),
            'city_ambient_skater01': dict(recipe='Local_05', aiprofile='street_medium', voice=None, pro_index=32)})


class NameTests(unittest.TestCase):
    def test_a_rider_is_called_what_the_games_texts_call_it(self):
        texts = {'ID_MARQUEE_SHINGO': 'SHINGO', 'ID_CHEAT_PROSKATER15': 'COLIN MCKAY', 'ID_CHEAT_PROSKATER15_SHORT': 'MCKAY'}
        names = [s1.name_id(r, texts) for r in ('shingo_skate', 'colin_mackay_skate', 'colin_mackay', 'ambient_skater01')]
        self.assertEqual(names, ['ID_MARQUEE_SHINGO', 'ID_CHEAT_PROSKATER15', 'ID_CHEAT_PROSKATER15', None])


if __name__ == '__main__':
    unittest.main()
