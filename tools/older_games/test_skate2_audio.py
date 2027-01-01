"""py -3.13 -m unittest tools.older_games.test_skate2_audio"""
import json
import struct
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from tools.asset_pipeline import audio_export, world_audio
from tools.asset_pipeline.audio_formats import EMS_RECORD, NO_KEY, name_id
from tools.older_games import skate2_audio as audio
from tools.older_games.test_skate2_screens import big

INTS, FLOATS = 'EA::Reflection::Int32', 'EA::Reflection::Float'


def array(kind, values):
    code = '>i' if kind == INTS else '>f'
    return {'type': kind, 'array': {'items': [struct.pack(code, v).hex() for v in values]}}


def record(cls, key, **fields):
    return {'class': cls, 'key': key, 'parent': '', 'fields': fields}


def grind(count=audio.GRIND_SURFACES):
    """Layer n of surface s is n + s / 100."""
    names = [*audio_export.GRIND_V[:3], *audio_export.GRIND_F[:3]]
    return {name: array(FLOATS, [n + s / 100 for s in range(count)]) for n, name in enumerate(names)}


def settings():
    row = ''.join(struct.pack('>i', v).hex() for v in range(audio.SURFACE_WORDS))
    contacts = {}
    for _, first, count, gain in audio.CONTACTS.values():
        contacts.update({'Hash_' + first: array(INTS, [0, 2]), 'Hash_' + count: array(INTS, [2, 1]),
                         'Hash_' + gain: array(FLOATS, [0.5, 0.25])})
    contacts['Hash_85FDC8BF696BCA5C'] = {'type': 'eAudioMaterialTypes', 'data': '0000005D'}
    surfaces = {audio_export.SURFACE_MAP[2]: {'type': 'Sk8::AudioSurfaceMap', 'array': {
        'items': [row] * (audio.NO_SURFACE + 1)}}}
    return [record(audio_export.SURFACE_MAP[0], audio_export.SURFACE_MAP[1], **surfaces),
            record(audio_export.GRIND_CLASS, 'default', **grind()),
            record(audio_export.WHEEL_CLASS, 'default', **contacts),
            record(audio_export.MATERIAL_CLASS, 'default'),
            record(audio_export.ZONE_CLASS, 'Hash_%016X' % name_id('soho')),
            record(audio_export.REVERB_CLASS, 'Hash_%016X' % name_id('reverb01'))]


class AudioTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.sounds = self.root / 'data/audio'
        self.sounds.mkdir(parents=True)

    def disc(self, **archives):
        for name in audio.ARCHIVES:
            (self.sounds / name).write_bytes(big(archives.get(name.removesuffix('.big'), {})))
        for name in (*audio.EMITTERS, *audio.WHEELS):
            (self.sounds / name).write_bytes(name.encode())

    def test_the_split_archives_read_as_one(self):
        self.disc(rolling={'a.abk': b'ABKCone'}, emitters2={'empty.abk': b'', 'b.abk': b'ABKCtwo'})
        files = audio.archive(self.sounds / 'audiofiles.big')
        self.assertEqual({e.path: files.read(e) for e in files.entries}, {
            **{name: name.encode() for name in audio.EMITTERS}, 'a.abk': b'ABKCone', 'b.abk': b'ABKCtwo'})
        wheels = audio.archive(self.sounds / 'wheels.big')
        self.assertEqual([e.path for e in wheels.entries], list(audio.WHEELS))

    def test_surfaces_take_the_engines_numbers(self):
        rows = audio.widened(list(range(93)))
        self.assertEqual((len(rows), rows[91:]), (95, [91, 92, 92, 92]))
        with self.assertRaises(ValueError):
            audio.widened(list(range(95)))

    def test_grind_levels_are_by_surface(self):
        rows = audio.grind_levels(grind())
        self.assertEqual(len(rows), audio.GRIND_SURFACES)
        for got, want in zip(rows[7]['v'] + rows[7]['f'], (0.07, 1.07, 2.07, 3.07, 4.07, 5.07)):
            self.assertAlmostEqual(got, want, places=5)
        for bad in (grind(13), {}):
            with self.assertRaises(ValueError):
                audio.grind_levels(bad)

    def test_player_tuning(self):
        out = audio.player_tuning(audio_export.player_tuning)(settings())
        self.assertEqual({len(row) for row in out['surface_table']}, {audio.SURFACE_WORDS})
        self.assertEqual((len(out['surface_table']), len(out['grind'])), (95, 14))
        posters = out['collision']['posters']
        self.assertEqual(posters['landing_board'], 95)
        self.assertEqual(posters['pop_gain'], [0.5, 0.25])
        self.assertIn(['Skate_Collisions', 1098, 'SK8_Ollies_Cnc', 2, 1], out['splice_redirects'])
        self.assertIn(['Skate_Collisions', 522, 'Skate_Collisions', 622, 1], out['splice_redirects'])
        self.assertTrue(all(len(ids) == (3 if name.startswith('pop') else 13) for name, ids in audio.CONTACT_IDS.items()))
        self.assertEqual(audio.contact_sounds({}), {})

    def test_play_times_move_from_the_songs_to_the_pieces(self):
        read = lambda _: {'A': {'mode': 1, 'songs': [[7, 1.0, 0.5, 3]], 'pieces': [[8, 0.5, 2]]}, 'B': {'mode': 2}}
        self.assertEqual(audio.playlists(read)([]),
                         {'A': {'mode': 1, 'songs': [[7, 1.0, 3]], 'pieces': [[8, 0.5, 0.0, 2]]}, 'B': {'mode': 2}})

    def test_region_tiles_name_their_settings(self):
        known = {name: {name_id('soho')} for name in audio.LAYERS.values()}
        leaf = [NO_KEY] * 4
        # Keys: unpainted, a named region, a word without a name, a region without a settings row.
        layer = {'layer': '%016X' % (0xF << 32 | audio.LAYER_ID), 'box': [0, 0, 64, 64],
                 'keys': [0, 1 << 32 | 0x53, 0x5A, 0x64],
                 'nodes': [[1, 2, 3, 4, 0], *([*leaf, i] for i in range(4))]}
        name, tile = audio.region_tile(layer, known)
        self.assertEqual((name, tile['keys']), ('audio_ambience', ['%016X' % name_id('soho')]))
        self.assertEqual([n[4] for n in tile['nodes']], [0, NO_KEY, 0, NO_KEY, NO_KEY])
        self.assertEqual(tile['nodes'][0], [1, 2, 3, 4, 0])
        for other in ('%016X' % (0x13 << 32 | audio.LAYER_ID), '%016X' % (0xF << 32), 'audio_ambience'):
            self.assertIsNone(audio.region_tile({**layer, 'layer': other}, known))

    def test_sources_are_restored_and_only_banks_on_the_disc_are_asked_for(self):
        self.disc(skateboard={'GRINDS.abk': b'ABKC'}, splicerskateboard={'New.bnk': b'SPLC'},
                  vehicle={'Traffic_Horn.abk': b'ABKC'})
        before = {**vars(audio_export)}, {**vars(world_audio)}
        with self.assertRaises(KeyError), audio.skate2_sources(self.root, settings()) as lacking:
            self.assertEqual(audio_export.BANKS, ('GRINDS.abk', 'New.bnk'))
            self.assertEqual(world_audio.WORLD_BANKS, ('Traffic_Horn.abk',))
            self.assertEqual(world_audio.prop_banks([]), (set(), set()))
            self.assertIn('sk8_foley.bnk', lacking)
            self.assertNotIn('GRINDS.abk', lacking)
            raise KeyError('stop')
        self.assertEqual(before, (vars(audio_export), vars(world_audio)))

    def test_emitters_find_their_bank(self):
        self.disc(emitters={'dog.abk': b'ABKC'})
        values = (0, 0, *[1.0] * 10, name_id('dog'), *[1.0] * 4)
        (self.sounds / 'sfx.ems').write_bytes(struct.pack('>I', 1) + EMS_RECORD.pack(*values))
        for name in set(audio.EMITTERS) - {'sfx.ems'}:
            (self.sounds / name).write_bytes(bytes(4))
        with audio.skate2_sources(self.root, settings()):
            listed, placed = audio_export.emitters(audio_export.BigArchive(self.sounds / 'audiofiles.big'))
        self.assertEqual((listed['sfx'][0]['bank'], placed), ('dog', {'dog.abk'}))

    def converted(self, export):
        private = self.root / 'assets/private'
        (private / 'stock').mkdir(parents=True)
        (private / 'stock/skater-collections.json').write_text(json.dumps({'collections': settings()}))
        self.disc()
        with patch.object(audio.engine, 'dependency', return_value=Path('decoder')), \
                patch.object(audio_export, 'convert', export):
            return private, audio.convert(self.root, self.root / 'assets', self.root / 'work', lambda _: None)

    def test_convert_names_the_citys_emitters(self):
        def export(game, private, work, *_):
            (private / 'audio').mkdir()
            return {'version': 5}
        private, manifest = self.converted(export)
        self.assertEqual(manifest['mod_maps']['New_San_Vanelona']['ems'],
                         ['music', 'sfx', 'reverb', 'speakers', 'crowds'])
        self.assertEqual(json.loads((private / 'audio/audio_manifest.json').read_text()), manifest)
        self.assertFalse((private / 'audio-availability.json').exists())

    def test_a_failed_export_leaves_a_note_and_no_audio(self):
        def export(game, private, work, *_):
            (private / 'audio').mkdir()
            raise ValueError('bad bank')
        private, manifest = self.converted(export)
        self.assertIsNone(manifest)
        self.assertFalse((private / 'audio').exists())
        self.assertIn('bad bank', (private / 'audio-availability.json').read_text())


if __name__ == '__main__':
    unittest.main()
