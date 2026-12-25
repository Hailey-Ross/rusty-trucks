import contextlib,io,json,tempfile,unittest
from pathlib import Path

from tools.recomplauncher_prepare import LauncherProgress, main

REPO=Path(__file__).resolve().parents[1]


class LauncherProgressTest(unittest.TestCase):
    def lines(self,steps):
        out=io.StringIO();report=LauncherProgress(out)
        for step in steps:step(report)
        return out.getvalue().splitlines()

    def test_steps_and_counted_maps_become_protocol_lines(self):
        lines=self.lines([lambda r:r('Extracting your ISO'),
                          lambda r:r.progress(3,12,'Converted 3/12 maps: The Park'),
                          lambda r:r('Converting audio\nbanks'),
                          lambda r:r.progress(1,12,'Converted 1/12 maps: again'),
                          lambda r:r.finish('Ready')])
        self.assertEqual(lines,['progress 0.000 Extracting your ISO',
                                'progress 0.237 Converted 3/12 maps: The Park',
                                'progress 0.237 Converting audio banks',
                                'progress 0.237 Converted 1/12 maps: again',
                                'progress 1.000 Ready'])

    def test_counted_work_stays_below_one_until_setup_finishes(self):
        lines=self.lines([lambda r:r.progress(12,12,'Converted 12/12 maps'),lambda r:r.progress(5,0,'no total')])
        self.assertEqual(lines,['progress 0.950 Converted 12/12 maps','progress 0.950 no total'])


class WrongInputTest(unittest.TestCase):
    def run_main(self,source):
        with tempfile.TemporaryDirectory() as temp:
            out=io.StringIO()
            with contextlib.redirect_stdout(out):
                code=main(['--base',str(Path(temp)/'data'),'--game-exe',str(Path(temp)/'skate3rust.exe'),'--source',str(source(Path(temp)))])
            return code,out.getvalue().splitlines()

    def test_missing_copy_is_a_wrong_input(self):
        code,lines=self.run_main(lambda t:t/'gone.iso')
        self.assertEqual(code,1)
        self.assertTrue(lines[-1].startswith('wrong-input game '),lines)

    def test_other_file_is_a_wrong_input(self):
        def source(t):
            (t/'notes.txt').write_text('x');return t/'notes.txt'
        code,lines=self.run_main(source)
        self.assertEqual(code,1)
        self.assertTrue(lines[-1].startswith('wrong-input game Pick your Skate 3'),lines)

    def test_folder_without_the_game_content_is_a_wrong_input(self):
        def source(t):
            (t/'disc').mkdir();(t/'disc/default.xex').write_bytes(b'XEX2');return t/'disc'
        code,lines=self.run_main(source)
        self.assertEqual(code,1)
        self.assertIn('missing data/big/miscload.big',lines[-1])


class ManifestTest(unittest.TestCase):
    def test_manifest_names_programs_the_packages_carry(self):
        manifest=json.loads((REPO/'recomplauncher.json').read_text(encoding='utf-8'))
        self.assertEqual(manifest['format'],1)
        for program in manifest['prepare']['program']+['PLAY.sh']:
            self.assertTrue((REPO/program).is_file(),program)
        self.assertEqual(manifest['prepare']['done'],['{install}/data/installation.json'])
        self.assertTrue(all('{input:game}' in a and ' ' not in a for a in manifest['prepare']['args'] if 'input' in a))


if __name__=='__main__':unittest.main()
