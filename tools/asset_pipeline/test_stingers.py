"""The stinger export (post.big), checked on synthetic archives (never game data)."""
import struct
import tempfile
import unittest
import wave
from pathlib import Path
from unittest import mock

from tools.asset_pipeline import audio_export


def _align(n: int) -> int:
    return (n + 15) & ~15


def big(files: list[tuple[str, bytes]]) -> bytes:
    """A minimal EB BIG v3 archive (flat, uncompressed) as tools/owned_game/big.py reads it."""
    count, record = len(files), 64
    index_size = 48 + _align(16 * count) + _align(count)
    names_size = _align(record * count)
    at = index_size + names_size
    entries, names, data = b'', b'', b''
    for name, body in files:
        entries += struct.pack('>IIII', at + len(data), len(body), len(body), 0)
        names += struct.pack('>H', 0xFFFF) + name.encode().ljust(record - 2, b'\0')
        data += body
    head = struct.pack('>HHIHBxII', 0x4542, 3, count, 0, 0, index_size, names_size)
    head += bytes([record, 2]) + bytes(48 - len(head) - 2)
    meta = head + entries.ljust(_align(16 * count), b'\0') + bytes(_align(count))
    return meta + names.ljust(names_size, b'\0') + data


def post_big(path: Path) -> None:
    resident = big([('99_9105_dom_intro.snr', b'\x03\x14\xbb\x80\x40\x00\x00\x10'),
                    ('99_9100_TEST_PHIL_1.snr', b'\x03\x00\xbb\x80\x40\x00\x00\x08'),
                    ('99_9200_orphan.snr', b'\x03\x00\xbb\x80\x40\x00\x00\x08')])
    path.write_bytes(big([('99_9100_TEST_PHIL_1.sns', b'a' * 8), ('postresident.big', resident),
                          ('99_9105_dom_intro.sns', b'b' * 8)]))


class StingerIndex(unittest.TestCase):
    def test_headers_with_a_body_keyed_by_id_in_resident_order(self):
        with tempfile.TemporaryDirectory() as tmp:
            post_big(Path(tmp)/'post.big')
            index = audio_export.stinger_index(Path(tmp)/'post.big')
        self.assertEqual([(s['id'], s['name'], s['file']) for s in index],
                         [(9105, 'dom_intro', '99_9105_dom_intro'), (9100, 'TEST_PHIL_1', '99_9100_TEST_PHIL_1')])
        self.assertEqual(index[0]['snr'], '0314bb8040000010')


class Stingers(unittest.TestCase):
    def test_each_sting_is_decoded_and_downmixed_to_stereo(self):
        def fake_decode(vgmstream, directory, names, log):
            for name in names:
                channels = 6 if 'dom_intro' in name else 1
                with wave.open(str(directory/(name + '.wav')), 'wb') as w:
                    w.setnchannels(channels)
                    w.setsampwidth(2)
                    w.setframerate(48000)
                    w.writeframes(bytes(2 * channels * 4800))
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(audio_export, '_decode', fake_decode):
            root = Path(tmp)
            post_big(root/'post.big')
            out = audio_export.stingers(root/'post.big', root/'out'/'stingers', root/'work', Path('vgmstream'), None)
            self.assertEqual(list(out), ['9105', '9100'])
            self.assertEqual(out['9105'], {'name': 'dom_intro', 'file': 'stingers/99_9105_dom_intro.wav', 'channels': 2,
                                           'sample_rate': 48000, 'seconds': 0.1, 'source_channels': 6})
            self.assertEqual((out['9100']['channels'], out['9100']['source_channels']), (1, 1))
            self.assertTrue((root/'out'/out['9105']['file']).is_file())
            self.assertEqual(list((root/'work').glob('*.wav')), [])


if __name__ == '__main__':
    unittest.main()
