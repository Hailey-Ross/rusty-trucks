import struct
import unittest

from tools.older_games.skate1_career import RECORD, parse


def record(name, any_of=('', ''), and_='', numbers=(0,) * 10, marks=()):
    r = bytearray(RECORD)
    for at, text in ((0, name), (0x20, any_of[0]), (0x40, any_of[1]), (0x60, and_)):
        r[at:at + len(text)] = text.encode()
    for i, text in enumerate(marks):
        r[0x80 + i * 0x20:0x80 + i * 0x20 + len(text)] = text.encode()
    struct.pack_into('>10i4i', r, 0x3C8, *numbers, -1, -1, -1, -1)
    return bytes(r)


class CareerTest(unittest.TestCase):
    def test_a_record_gives_its_rules_and_rewards(self):
        data = struct.pack('>2I', 2, RECORD) + record('first') + record(
            'second', ('first', 'other'), 'third', (5, 1, 10, 2, 250, 100, 200, 50, 25, 20), ('u=unlock', 'c=caller'))
        first, second = parse(data)
        self.assertEqual((first['id'], first['any_of'], first['and'], first['needs']), ('first', [], None, [0, 0]))
        self.assertEqual((second['any_of'], second['and']), (['first', 'other'], 'third'))
        self.assertEqual((second['needs'], second['gives'], second['cash']), ([5, 1], [10, 2], 250))
        self.assertEqual(second['sponsor_cash'], [100, 200, 50, 25, 20])
        self.assertEqual((second['kind'], second['marks']), (-1, ['u=unlock', 'c=caller']))

    def test_a_cut_file_is_refused(self):
        with self.assertRaises(ValueError):
            parse(struct.pack('>2I', 2, RECORD) + record('only'))


if __name__ == '__main__':
    unittest.main()
