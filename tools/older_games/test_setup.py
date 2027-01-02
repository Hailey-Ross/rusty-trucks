import json
import struct
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from tools.older_games import games, setup


def program(title):
    head = bytearray(64)
    head[:4] = b'XEX2'
    struct.pack_into('>I', head, 20, 1)
    struct.pack_into('>2I', head, 24, 0x00040006, 40)
    struct.pack_into('>I', head, 52, title)
    return bytes(head)


class Setup(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.disc, self.data = self.root / 'disc', self.root / 'data'
        self.disc.mkdir()
        self.put('skate2')
        # A Skate 3 installation the older games must leave alone.
        self.data.mkdir()
        (self.data / 'installation.json').write_text('{"version":1,"directory":"installations/three"}')

    def put(self, game):
        (self.disc / 'default.xex').write_bytes(program(games.by_id(game).title_id))

    def run_setup(self, text='first', fail=False):
        def convert(root, stage, work, report, game_exe=None):
            (stage / 'assets/private').mkdir(parents=True)
            (stage / 'assets/private/game.json').write_text(text)
            (work / 'scratch').write_text('x')
            if fail:
                raise RuntimeError('broken disc')
            return [{'name': 'City', 'path': 'maps/City.skate'}]
        with mock.patch.object(setup, 'convert_skate2', convert), \
                mock.patch.object(setup.skate1_setup, 'convert', convert):
            return setup.install(self.disc, self.data, lambda _: None)

    def tree(self, folder):
        return sorted(p.name for p in folder.iterdir())

    def test_each_game_has_its_own_folder_and_a_new_install_replaces_the_old(self):
        first = self.run_setup()
        base = self.data / 'skate2'
        self.assertEqual(first.parent, base / 'installations')
        second = self.run_setup('second')
        self.assertEqual(self.tree(base / 'installations'), [second.name])
        folder, marker = setup.installed(base)
        self.assertEqual((folder, marker['game']), (second, 'skate2'))
        self.assertEqual(self.tree(base / 'work'), [])
        self.assertEqual(json.loads((self.data / 'installation.json').read_text())['directory'], 'installations/three')

    def test_a_failed_setup_keeps_the_working_installation(self):
        first = self.run_setup()
        with self.assertRaises(RuntimeError):
            self.run_setup(fail=True)
        self.assertEqual(setup.installed(self.data / 'skate2')[0], first)
        self.assertEqual(self.tree(first.parent), [first.name])

    def test_the_players_map_choice_survives(self):
        self.run_setup()
        chosen = self.data / 'skate2/settings/default-map.json'
        chosen.write_text('"maps/Other.skate"')
        self.run_setup()
        self.assertEqual(chosen.read_text(), '"maps/Other.skate"')

    def test_other_games_are_refused_before_anything_is_written(self):
        self.put('skate3')
        with self.assertRaises(RuntimeError):
            self.run_setup()
        self.assertEqual(self.tree(self.data), ['installation.json'])

    def test_the_first_skate_gets_its_own_folder_and_converter(self):
        self.put('skate')
        ran = self.run_setup()
        self.assertEqual(ran.parent.parent, self.data / 'skate')
        marker = json.loads((self.data / 'skate/installation.json').read_text())
        self.assertEqual(marker['game'], 'skate')
        self.assertEqual(marker['pipelines']['older_games'], setup.fingerprint('skate'))

    def test_a_first_skate_converter_does_not_age_skate_2(self):
        here = self.root / 'converters'
        here.mkdir()
        for name in ('setup.py', 'skate1_map.py'):
            (here / name).write_text('1')
        with mock.patch.object(setup, 'HERE', here):
            before = setup.fingerprint('skate2'), setup.fingerprint('skate')
            (here / 'skate1_map.py').write_text('2')
            after = setup.fingerprint('skate2'), setup.fingerprint('skate')
        self.assertEqual(before[0], after[0])
        self.assertNotEqual(before[1], after[1])

    def test_an_incomplete_first_skate_disc_is_named(self):
        with self.assertRaisesRegex(RuntimeError, 'skater.vlt'):
            setup.skate1_setup.convert(self.disc, self.root, self.root, lambda _: None)

    def test_the_game_reads_progress_and_errors_from_the_progress_file(self):
        log = self.root / 'progress.jsonl'
        arguments = ['--game', 'skate2', '--source', str(self.disc), '--base', str(self.data), '--progress-file', str(log),
                     '--no-window']
        with mock.patch.object(setup, 'convert_skate2', side_effect=RuntimeError('broken disc')), mock.patch('builtins.print'):
            self.assertEqual(setup.main(arguments), 2)
        last = json.loads(log.read_text(encoding='utf-8').splitlines()[-1])
        self.assertEqual((last['kind'], last['text']), ('error', 'broken disc'))


if __name__ == '__main__':
    unittest.main()
