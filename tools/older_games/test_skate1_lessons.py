import json
import unittest

from tools.asset_pipeline.objective_lua import translate
from tools.older_games import skate1_lessons as s1


class Lessons(unittest.TestCase):
    def test_the_steps_come_in_the_games_order_and_every_check_translates(self):
        steps = {key: s1.steps(key, 3, ['ObjectiveTrigger.IsInVolume("1", "A|b")'], 0.1) for key in s1.LESSONS}
        self.assertEqual([[text for text, _, _ in steps[key]] for key in s1.LESSONS], [
            ['01_OBJ1', '01_OBJ8', '01_OBJ2', '01_OBJ3', '01_OBJ6', '01_OBJ4', '01_OBJ7'], ['02_OBJ1'],
            ['04_OBJ1', '04_OBJ2', '04_OBJ3', '04_OBJ4'], ['05_OBJ2']])
        for lesson in steps.values():
            for _, _, check in lesson:
                self.assertIn('return', json.dumps(translate(f'do return {check} end')))

    def test_a_flick_to_the_right_is_a_heelflip_for_regular_and_a_kickflip_for_goofy(self):
        check = s1.steps(s1.LESSONS[0], 3, [], 0)[3][2]
        self.assertLess(check.index('IsRegular'), check.index('"heelflip"'))
        self.assertLess(check.index('"heelflip"'), check.index('IsGoofy'))
        self.assertLess(check.index('IsGoofy'), check.index('"kickflip"'))


if __name__ == '__main__':
    unittest.main()
