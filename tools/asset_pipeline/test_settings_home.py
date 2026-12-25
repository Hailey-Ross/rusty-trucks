"""The settings folder move, the same cases as crates/skate-game/src/user_settings_tests.rs."""
import os
from pathlib import Path
import tempfile
import unittest
from tools.asset_pipeline import settings_home as home

ID='0123456789abcdef0123456789abcdef'


class SettingsHome(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory()
        self.base=Path(self.temp.name)/'data'
        self.install=self.base/'installations'/ID
        (self.install/'assets').mkdir(parents=True)
        self.legacy=self.install/'settings'
        self.fixed=self.base/'settings'

    def tearDown(self):
        self.temp.cleanup()

    def write(self,path,data):
        path.parent.mkdir(parents=True,exist_ok=True)
        path.write_bytes(data)

    def test_fresh_installation_has_nothing_to_copy(self):
        self.assertEqual(home.migrate(self.base,self.install),'nothing')
        self.assertEqual(home.migrate(self.base,None),'nothing')
        self.assertFalse(self.fixed.exists())
        self.assertEqual(home.fixed(self.base),Path(os.path.realpath(self.base/'installations')).parent/'settings')

    def test_copies_every_file_once(self):
        self.write(self.legacy/'graphics.json',b'{"fps":60}')
        self.write(self.legacy/'profiles/local/career-photos/30.png',bytes([0,1,2,255]))
        self.write(self.legacy/'mods/custom-music.json',b'{}')
        (self.legacy/'settings').mkdir()
        self.assertEqual(home.migrate(self.base,self.install),3)
        for name in ('graphics.json','profiles/local/career-photos/30.png','mods/custom-music.json'):
            self.assertEqual((self.fixed/name).read_bytes(),(self.legacy/name).read_bytes(),name)
        self.assertTrue((self.fixed/'settings').is_dir())
        self.assertTrue((self.legacy/'graphics.json').is_file())
        (self.fixed/'graphics.json').write_bytes(b'{"fps":30}')
        self.assertEqual(home.migrate(self.base,self.install),'moved')
        self.assertEqual((self.fixed/'graphics.json').read_bytes(),b'{"fps":30}')

    def test_a_copy_cut_short_is_redone(self):
        self.write(self.legacy/'player.json',b'"Player"')
        self.write(self.base/f'{home.TEMP_PREFIX}4242/half.json',b'partial')
        self.assertEqual(home.migrate(self.base,self.install),1)
        self.assertFalse((self.fixed/'half.json').exists())
        self.assertFalse((self.base/f'{home.TEMP_PREFIX}4242').exists())

    def test_existing_folder_wins_without_merging(self):
        self.write(self.legacy/'graphics.json',b'old')
        self.write(self.legacy/'camera.json',b'only old')
        self.write(self.fixed/'graphics.json',b'new')
        self.assertEqual(home.migrate(self.base,self.install),'moved')
        self.assertEqual((self.fixed/'graphics.json').read_bytes(),b'new')
        self.assertFalse((self.fixed/'camera.json').exists())
        self.assertEqual((self.legacy/'graphics.json').read_bytes(),b'old')

    def test_failures_say_why_and_change_nothing(self):
        self.write(self.legacy/'audio.json',b'{}')
        self.write(self.fixed,b'a file')
        with self.assertRaisesRegex(OSError,'is not a folder'):home.migrate(self.base,self.install)
        self.fixed.unlink()
        self.write(self.base/f'{home.TEMP_PREFIX}{os.getpid()}',b'blocker')
        with self.assertRaisesRegex(OSError,'^Could not copy the settings from'):home.migrate(self.base,self.install)
        self.assertFalse(self.fixed.exists())
        self.assertEqual((self.legacy/'audio.json').read_bytes(),b'{}')

    def test_older_builds_get_a_copy(self):
        self.write(self.fixed/'profiles/local/career.json',b'career')
        stage=self.base/'installations'/('b'*32)
        home.copy_for_older_builds(self.base,stage)
        self.assertEqual((stage/'settings/profiles/local/career.json').read_bytes(),b'career')


if __name__=='__main__':
    unittest.main()
