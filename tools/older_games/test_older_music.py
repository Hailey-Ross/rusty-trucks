import json
import tempfile
import unittest
import wave
from pathlib import Path
from unittest import mock

from tools.asset_pipeline import install as engine, music_export
from tools.older_games import older_music


class OlderMusic(unittest.TestCase):
    def spawned(self, ids, code=0):
        def spawn(arguments, **_):
            if not code:
                Path(arguments[-1]).write_text(json.dumps(ids), encoding='utf-8')
            process = mock.MagicMock()
            process.__enter__.return_value = process
            process.stdout.read.return_value, process.wait.return_value = 'no tables', code
            return process
        return mock.patch.object(engine, 'spawn', spawn)

    def run_convert(self, export, game_exe='game.exe', ids=None):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / 'disc/data/audio/music').mkdir(parents=True)
            audio = root / 'assets/private/audio'
            audio.mkdir(parents=True)
            (audio / 'audio_manifest.json').write_text(json.dumps({'kept': 1, 'music_zones': {'playlists': {}}}), encoding='utf-8')
            with mock.patch.object(engine, 'dependency', return_value=Path('decoder')), \
                    mock.patch.object(music_export, 'export', export), self.spawned(ids or {'ipod': [7]}):
                found = older_music.convert(game_exe, root / 'disc', root / 'assets', root / 'work', lambda *_: None)
            return (found, json.loads((audio / 'audio_manifest.json').read_text(encoding='utf-8')),
                    (audio / 'music').exists(), (root / 'assets/private/music-availability.json').exists())

    def test_the_manifest_names_the_banks(self):
        entry = {'ipod': {'bank': 'music/ipod.bank', 'segments': 2}}
        self.assertEqual(self.run_convert(lambda *_: entry), (
            entry, {'kept': 1, 'music': entry, 'music_zones': {'playlists': {}, 'ids': {'ipod': [7]}}}, False, False))

    def test_the_first_skates_places_say_what_they_start(self):
        zones = self.run_convert(lambda *_: {}, ids={'ipod': [7], 'quadpart': [9]})[1]['music_zones']
        self.assertEqual(zones['starts']['7'], {'set': 'world', 'var': 'dj', 'event': 0xBAEADB})
        self.assertEqual(set(zones['starts']), {'3', '5', '6', '7', '8'})

    def test_a_program_without_the_numbers_leaves_the_sound_in_place(self):
        with tempfile.TemporaryDirectory() as folder, self.spawned({}, code=1):
            self.assertRaises(ValueError, older_music.zone_music, 'game.exe', folder, folder)

    def test_a_failure_leaves_the_sound_in_place(self):
        def fail(_exe, _decoder, _source, output, *_):
            (output / 'music').mkdir()
            raise RuntimeError('no')
        self.assertEqual(self.run_convert(fail), (None, {'kept': 1, 'music_zones': {'playlists': {}}}, False, True))

    def test_without_the_game_there_is_no_music(self):
        self.assertEqual(self.run_convert(None, game_exe=None), (None, {'kept': 1, 'music_zones': {'playlists': {}}}, False, False))

    def test_few_missing_pieces_become_silence(self):
        with tempfile.TemporaryDirectory() as folder:
            for number in range(1, 40):
                (Path(folder) / f'{number}.wav').write_bytes(b'x')
            older_music.fill_gaps(folder, 40, lambda *_: None)
            with wave.open(str(Path(folder) / '40.wav')) as piece:
                self.assertEqual((piece.getnchannels(), piece.getframerate(), piece.getnframes()), (2, 48000, older_music.SILENCE))
            self.assertRaises(RuntimeError, older_music.fill_gaps, folder, 50)


if __name__ == '__main__':
    unittest.main()
