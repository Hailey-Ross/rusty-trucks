"""Skate 2's sounds: private/audio, in the layout of Skate 3's.

The sample, patch and settings formats are Skate 3's, so audio_export.py does the work. Skate 2 splits Skate 3's
audiofiles.big into one archive per subject, keeps its emitter files and wheel recordings loose, has one vault and one
city. Only those sources, and the tables whose layout differs, are exchanged here.
"""
import contextlib
import io
import json
import shutil
import struct
import sys
import tempfile
from pathlib import Path
from types import SimpleNamespace

from tools.asset_pipeline import audio_export, install as engine, world_audio
from tools.asset_pipeline.audio_formats import NO_KEY, name_id, region_layers
from tools.asset_pipeline.optional_content import CONTENT_ERRORS, note

from .big import OlderBigArchive
from .skate2_core import swapped
from .skate2_map import DISTRICT, MAP

TOOLS = Path(__file__).resolve().parents[1]
# In the order Skate 3's audiofiles.big lists the same Csis projects, which is the order they are installed in.
ARCHIVES = ('pedestrian.big', 'moments.big', 'emitters2.big', 'emitters.big', 'rolling.big', 'crowds.big',
            'dynamicobject.big', 'vehicle.big', 'skateboard.big', 'splicerskateboard.big', 'splicercollision.big',
            'splicerdmo.big', 'splicerfe.big')
EMITTERS = ('music.ems', 'sfx.ems', 'reverb.ems', 'speakers.ems', 'crowds.ems')
WHEELS = ('Whls_spins_Jump_1.snr', 'Whls_spins_Man_1.snr')
# The disc files convert() opens, besides worldbam.big.
FILES = tuple(f'data/audio/{name}' for name in (
    'ambience.big', 'ambienceresident.big', 'grains.big', audio_export.MIXMAP_FILE, *ARCHIVES, *EMITTERS, *WHEELS))
# Banks no setting names, by archive.
WHOLE = ('splicerskateboard.big', 'splicercollision.big', 'crowds.big')
CROSSFADES = 'Main_Ambience_Crossfade.abk'

# AudioSurfaceMap: words per row, and the rows the engine indexes. Skate 2 numbers the audio materials like Skate 3 up
# to 91; its 92 (none) is Skate 3's 94, and everything after is two lower. Every table here uses Skate 3's numbers.
SURFACE_WORDS, SURFACES, NO_SURFACE = 12, 95, 92
GRIND_SURFACES = 14

# The pops and landings: one Splice bank per surface type, a range of its sounds (first, count) per strength.
# name: (bank, first field, count field, level field).
CONTACTS = {
    'pop': ('SK8_Ollies_Cnc', 'ED545C04F769119A', '7090B84BA88DF603', '8BF3668CF7994CD4'),
    'pop_hollow': ('Sk8_Ollies_Wood', '69BB3D4F601B3351', 'B26E6C62342FABF1', '212B6F75D11AA39B'),
    'touch_0': ('Sk8_Lands_Hrd_Cnc', 'ACA9CBE6329E9F18', '542AED428D1E8B2C', 'CEA5AFA8BA170B07'),
    'touch_1': ('Sk8_Lands_Sft_Cnc', '40A6D5D99F670CA6', '5BE5F4E4D3438174', '951AD53718030327'),
    'touch_2': ('Sk8_Lands_Hrd_Wd', '0B0C35D6E2D3E23A', 'E23506E80C1BD14E', '068C8C5EBEC1B45F'),
    'touch_3': ('Sk8_Lands_Sft_Wd', '31FB10F58114CAEE', '35F1F322D970272C', '6823F4910A1882AD'),
}
# The engine asks for Skate 3's sounds by number. What those are here: CONTACTS for the pops and landings, by the set of
# numbers they are in Skate 3, and the footsteps whose recordings are the same in both games.
CONTACT_IDS = {
    'pop': (1097, 1098, 1099), 'pop_hollow': (1103, 1104, 1105),
    'touch_0': (*range(1051, 1062), 1127, 1050), 'touch_1': (*range(1073, 1083), 1128, 1129, 1130),
    'touch_2': (*range(1062, 1072), 1131, 1132, 1072), 'touch_3': (*range(1084, 1094), 1133, 1134, 1094),
}
SAME_SOUNDS = {522: 622, 523: 623, 963: 622, 964: 623, 961: 618, 962: 619}
COLLISIONS, METAL, FOLEY = 'Skate_Collisions', 'Skate_Metal', 'sk8_foley'
# Foot taps and hands on the deck: the class, record and field with (kind, [first, count] ...) rows and their bank, and
# what each kind is in Skate 3 (that the kinds have Skate 3's order is not proven).
FOOT_CLASS = 'Hash_923CCB46EF5BF5BA'
MAPPED = (
    ('Hash_F1647BFB782BE97F', 'Hash_19FAE35258317C7C', 'SK8_Foot_Catch',
     ((1112, 1113, 1114), (1115, 1116, 1117), (1118, 1119, 1120))),
    ('Hash_E0C3B44AB44F7B90', 'Hash_8B588915A2A96EA0', 'Splice_hands', ((1124,), (1125,), (1126,))),
)
# Footsteps by footstep surface 1..7 (concrete, concrete, wood, wood, metal, dirt, grass), walking and running: the two
# groups of each ground's bank. NOT RETAIL YET: which group is which, and metal's own sounds, are not proven.
STEP_BANKS = {'concrete': ('Splice_Smoothconc', (0, 5), (5, 4)), 'wood': ('Splice_woodfoot', (0, 5), (5, 5)),
              'dirt': ('Splice_dirtfeet', (0, 5), (5, 5)), 'grass': ('Splice_grassfeet', (0, 5), (5, 5))}
STEP_SURFACES = ('concrete', 'concrete', 'wood', 'wood', 'concrete', 'dirt', 'grass')
STEP_IDS = 2000  # no Skate 3 id
# One push (both layers), the two scuffs (17 sounds each). Inferred from the banks.
FOLEY_SOUNDS = {73: ('SKATE_foot_pushes', 8, 1), 95: ('Foot_Scrapes', 0, 17), 94: ('Foot_Scrapes', 17, 17)}
# Asked for by fixed number, and here another sound or none (a number past the bank's end plays its last sound).
SILENT = {
    COLLISIONS: (518, 519, 959, 960, 965, 1095, 1096, 1111, 1121, 1122, 1123, *range(1159, 1168), 1176, 1177, 1178,
                 1187, 1197, 1198),
    METAL: (323, 324, *range(455, 461), 464),
}

# Painted layers by the high word of their id, and the region words on them (the game's own table, 0x820882B0 in the
# disc's program). A word without a settings row plays nothing.
LAYERS = {0xF: 'audio_ambience', 0x10: 'audio_emitters', 0x12: 'audio_reverb'}
LAYER_ID = 0x03E387C2
REGIONS = {
    0x52: 'back_alley_pete', 0x53: 'soho', 0x55: 'dt_courtyard', 0x56: 'soho_alley', 0x58: 'dt_interiors',
    0x59: 'spillway', 0x5C: 'svm_north', 0x5E: 'dt_matrix', 0x5F: 'svm_south', 0x61: 'dt_parks', 0x62: 'urban_res',
    0x64: 'old_town', 0x65: 'wf_main', 0x68: 'wf_shore', 0x6A: 'projects_main', 0x6B: 'x_games', 0xDE: 'soho_classic',
    0xDF: 'wf_main2', 0xE2: 'dt_main', 0xE3: 'projects_below', 0xE6: 'ot_courtyard',
    0x32: 'e_back_alley_pete', 0x37: 'e_dt_interiors', 0x46: 'e_spillway', 0x5B: 'e_dt_main', 0x67: 'e_projects_below',
    0xD2: 'e_urban_res', 0xD3: 'e_dt_courtyard', 0xD4: 'e_svm_north', 0xD5: 'e_svm_south', 0xD6: 'e_wf_main',
    0xD7: 'e_wf_shore', 0xD8: 'e_x_games', 0xD9: 'e_soho', 0xDA: 'e_soho_alley', 0xDB: 'e_dt_parks',
    0xDC: 'e_old_town', 0xDD: 'e_ot_courtyard', 0xE0: 'e_wf_main2', 0xE1: 'e_soho_classic', 0xE4: 'e_dt_matrix',
    0xE5: 'e_projects_main', 0xE7: 't_dt_soho', 0xE8: 't_dt_parks', 0xE9: 't_dt_matrix', 0xEA: 't_dt_wf',
    0xEB: 't_dt_projects', 0xEC: 't_wf_ot', 0xED: 't_ot_projects', 0xEE: 't_projects_soho', 0xEF: 't_ur_bap',
    0xF0: 't_ur_svm_n', 0xF1: 't_soho_svm_s', 0xF2: 'e_wf_skatepark', 0xF3: 'e_svm_vistas', 0xF4: 't_projects_ur',
    0x121: 't_ur_soho', **{0x6E + n: f'reverb{n:02}' for n in range(1, 25)}}
REGION_CLASSES = {'audio_ambience': audio_export.ZONE_CLASS, 'audio_emitters': audio_export.RANDOM_SET_CLASS,
                  'audio_reverb': audio_export.REVERB_CLASS}


class Files:
    """Loose files and the entries of several archives as one archive. Empty entries are left out."""

    def __init__(self, root, loose=(), archives=()):
        self.entries, self.owners, self.names = [], {}, {}
        for name in loose:
            self._add(SimpleNamespace(path=name, file=Path(root) / name), None)
        for name in archives:
            archive = OlderBigArchive(Path(root) / name)
            entries = [entry for entry in archive.entries if entry.stored_size]
            self.names[name] = [Path(entry.path).name for entry in entries]
            for entry in entries:
                self._add(entry, archive)

    def _add(self, entry, archive):
        self.entries.append(entry)
        self.owners[id(entry)] = archive

    def read(self, entry):
        archive = self.owners[id(entry)]
        return archive.read(entry) if archive else entry.file.read_bytes()


def archive(path):
    """What stands in for BigArchive in audio_export: Skate 3's archive names to Skate 2's files."""
    path = Path(path)
    if path.name == 'audiofiles.big':
        return Files(path.parent, EMITTERS, ARCHIVES)
    if path.name == 'wheels.big':
        return Files(path.parent, WHEELS)
    return OlderBigArchive(path)


def widened(rows):
    """A table by surface, with Skate 2's `none` row (its last) also at the numbers only Skate 3 has."""
    if len(rows) != NO_SURFACE + 1:
        raise ValueError(f'Skate 2 has {NO_SURFACE + 1} sound surfaces, this disc {len(rows)}')
    return rows + [rows[-1]] * (SURFACES - len(rows))


def grind_levels(fields):
    """Per grind surface what audio_export reads from one record each: Skate 2 has one array by surface per layer."""
    def layers(names):
        arrays = [audio_export._exact(fields[name]) for name in names if name in fields]
        if not arrays or any(len(a) != GRIND_SURFACES for a in arrays):
            raise ValueError('unexpected grind level tables')
        return [list(values) for values in zip(*arrays)]
    return [{'v': v, 'f': f} for v, f in zip(layers(audio_export.GRIND_V), layers(audio_export.GRIND_F))]


def contact_sounds(fields):
    """{name: {bank, ranges: [[first sound, count]], gain}} for CONTACTS."""
    out = {}
    for name, (bank, *wanted) in CONTACTS.items():
        found = [fields.get('Hash_' + field) for field in wanted]
        if all(found):
            first, count, gain = map(audio_export._exact, found)
            out[name] = {'bank': bank, 'ranges': [list(pair) for pair in zip(first, count)], 'gain': gain}
    return out


def step_ids():
    """The engine's [walk, run][even, uneven][surface] table with numbers only redirects() knows."""
    return [[[STEP_IDS + 7 * run + surface for surface in range(7)]] * 2 for run in range(2)]


def redirects(contacts, mapped):
    """[bank, sound] as the engine asks for it, then the bank, first sound and count that play here."""
    out = [[COLLISIONS, sound, COLLISIONS, same, 1] for sound, same in SAME_SOUNDS.items()]
    for name, sounds in CONTACT_IDS.items():
        if name in contacts:
            out += [[COLLISIONS, sound, contacts[name]['bank'], *span]
                    for sound, span in zip(sounds, contacts[name]['ranges'])]
    for _, field, bank, kinds in MAPPED:
        for row in mapped.get(field, ()):
            kind, *spans = struct.unpack(f'>{len(row) // 4}I', row)
            out += [[COLLISIONS, sound, bank, *span]
                    for sound, span in zip(kinds[kind], zip(spans[::2], spans[1::2]))]
    out += [[FOLEY, sound, *span] for sound, span in FOLEY_SOUNDS.items()]
    for surface, ground in enumerate(STEP_SURFACES):
        bank, *spans = STEP_BANKS[ground]
        out += [[FOLEY, STEP_IDS + 7 * run + surface, bank, *span] for run, span in enumerate(spans)]
    return out + [[bank, sound, bank, 0, 0] for bank, sounds in SILENT.items() for sound in sounds]


def mapped_rows(collections):
    """{field: [row bytes]} of MAPPED."""
    records = {(c['class'], c['key']): c['fields'] for c in collections}
    return {field: [bytes.fromhex(row) for row in records[FOOT_CLASS, key][field]['array']['items']]
            for key, field, *_ in MAPPED if field in records.get((FOOT_CLASS, key), {})}


def playlists(read):
    """Skate 2 keeps the play time with its songs, Skate 3 with its DJ pieces: rows as the engine reads them, songs
    [id, gain, extra] and pieces [id, gain, seconds, extra]."""
    def tuned(collections):
        out = read(collections)
        for record in out.values():
            if 'songs' in record:
                record['songs'] = [[song, gain, rest[-1]] for song, gain, *rest in record['songs']]
            if 'pieces' in record:
                record['pieces'] = [[piece, gain, rest[0] if len(rest) > 1 else 0.0, rest[-1]]
                                    for piece, gain, *rest in record['pieces']]
        return out
    return tuned


def default_record(collections, cls):
    return next((c['fields'] for c in collections if c['class'] == cls and c['key'] == 'default'), {})


def player_tuning(read):
    def tuning(collections):
        out = read(collections)
        # Without words 12 and up the engine sends the contact sounds to no equalizer bus; zeros would name bus 0.
        out['surface_table'] = widened([row[:SURFACE_WORDS] for row in out['surface_table']])
        out['grind'] = grind_levels(default_record(collections, audio_export.GRIND_CLASS))
        posters = out['collision']['posters']
        if posters.get('landing_board', 0) >= NO_SURFACE:
            posters['landing_board'] += SURFACES - 1 - NO_SURFACE
        contacts = contact_sounds(default_record(collections, audio_export.WHEEL_CLASS))
        posters.update({f'{name}_gain': found['gain'] for name, found in contacts.items()})
        out['splice_redirects'] = redirects(contacts, mapped_rows(collections))
        out['step_ids'] = step_ids()
        return out
    return tuning


def grain_tuning(read):
    def tuning(collections):
        out = read(collections)
        out['surface_map'] = widened(out['surface_map'])
        return out
    return tuning


def region_tile(layer, known):
    """A region_layers() layer with its region words replaced by the names' ids, or None for another layer."""
    number = int(layer['layer'], 16) if len(layer['layer']) == 16 else 0
    name = LAYERS.get(number >> 32) if number & 0xFFFFFFFF == LAYER_ID else None
    if name is None:
        return None
    ids = [name_id(REGIONS[word]) if (word := key & 0xFFFFFFFF) in REGIONS else None for key in layer['keys']]
    keys = [key for key in dict.fromkeys(ids) if key in known[name]]
    place = {index: keys.index(key) for index, key in enumerate(ids) if key in keys}
    nodes = [node if node[0] != NO_KEY else [*node[:4], place.get(node[4], NO_KEY)] for node in layer['nodes']]
    return name, {'box': layer['box'], 'nodes': nodes, 'keys': [f'{key:016X}' for key in keys]}


def regions(game_root, known):
    """{map: {layer: tiles}} as audio_export.regions(). `known`: the ids with a settings row, by layer."""
    path = str(TOOLS / 'vendor/university/tools/vanilla_map_extraction/tools')
    if path not in sys.path:
        sys.path.insert(0, path)
    from skate3_streams import load_district_stream
    world, layers = OlderBigArchive(next(Path(game_root).rglob('worldbam.big'))), {}
    with tempfile.TemporaryDirectory(prefix='skate2-sim-') as work:
        for entry in world.entries:
            name = Path(entry.path).name
            if name == f'{DISTRICT}_Sim.xst' or name.startswith('cSim_'):
                (Path(work) / name).write_bytes(world.read(entry))
        for asset in load_district_stream(Path(work), 'Sim', DISTRICT):
            if asset.record.processor_id == audio_export.REGION_PROCESSOR:
                for tile in filter(None, (region_tile(layer, known) for layer in region_layers(asset.data))):
                    layers.setdefault(tile[0], []).append(tile[1])
    return {MAP: layers}


@contextlib.contextmanager
def skate2_sources(game_root, collections):
    """audio_export and world_audio reading Skate 2's disc. Yields the names of the Skate 3 banks it lacks."""
    files = archive(Path(game_root) / 'data/audio/audiofiles.big')
    there = {Path(e.path).name for e in files.entries}
    extra = [name for big in WHOLE for name in files.names[big] if name.lower().endswith(('.abk', '.bnk'))]
    banks = tuple(dict.fromkeys([b for b in audio_export.BANKS if b in there] + extra))
    world = tuple(b for b in world_audio.WORLD_BANKS if b in there)
    props = world_audio.prop_banks

    def prop_banks(rows):
        return tuple({name for name in names if name in there} for names in props(rows))

    known = {layer: set(audio_export._resolved(collections, cls, {})) for layer, cls in REGION_CLASSES.items()}
    lacking = [b for b in (*audio_export.BANKS, *audio_export.AEMS_EXTRA_BANKS, *world_audio.WORLD_BANKS,
                           *sorted(set().union(*props(collections)))) if b not in there]
    with contextlib.ExitStack() as stack:
        for target, name, value in (
                (audio_export, 'BigArchive', archive), (audio_export, 'BANKS', banks),
                (audio_export, 'CROSSFADE_BANKS', (CROSSFADES,)), (audio_export, 'SOUND_EMITTERS', ('sfx',)),
                (audio_export, '_collections', lambda *_: (collections, list(REGIONS.values()))),
                (audio_export, 'regions', lambda *_: regions(game_root, known)),
                (audio_export, 'player_tuning', player_tuning(audio_export.player_tuning)),
                (audio_export, 'grain_tuning', grain_tuning(audio_export.grain_tuning)),
                (audio_export, 'music_playlists', playlists(audio_export.music_playlists)),
                # Not converted yet: the challenge stings. The speech follows in convert().
                (audio_export, 'stingers', lambda *_: {}),
                (world_audio, 'speech_archive', lambda root, name: Path(root) / 'not-converted' / name),
                (world_audio, 'WORLD_BANKS', world), (world_audio, 'prop_banks', prop_banks)):
            stack.enter_context(swapped(target, name, value))
        yield lacking


def convert(game_root, assets, work, report=print, tools=None):
    """Writes assets/private/audio; needs core()'s skater-collections.json there. `tools`: the folder the audio decoder
    is kept in (below `work` without one). Returns the manifest, or None after leaving audio-availability.json."""
    game_root, private, work = Path(game_root).resolve(), Path(assets).resolve() / 'private', Path(work).resolve()
    unavailable, log = private / 'audio-availability.json', io.StringIO()
    report('Preparing game audio')
    try:
        try:
            decoder = engine.dependency(Path(tools or work / 'tools'), 'vgmstream-cli', audio_export.VGMSTREAM_URL,
                                        audio_export.VGMSTREAM_SHA, report)
        except OSError as error:
            raise RuntimeError(f'Could not download the audio decoder: {error}') from error
        settings = json.loads((private / 'stock/skater-collections.json').read_text(encoding='utf-8'))['collections']
        with skate2_sources(game_root, settings) as lacking:
            manifest = audio_export.convert(game_root, private, work / 'audio', decoder, report, log)
        from . import skate2_speech
        skate2_speech.add(game_root, private / 'audio', work / 'audio/speech', decoder, settings, manifest, report, log)
        manifest['mod_maps'] = {MAP: {'ems': [Path(name).stem for name in EMITTERS]}}
        (private / 'audio/audio_manifest.json').write_text(json.dumps(manifest, indent=1), encoding='utf-8')
    except CONTENT_ERRORS as error:
        shutil.rmtree(private / 'audio', ignore_errors=True)
        note(unavailable, 'Game audio', error, report=report)
        return None
    finally:
        shutil.rmtree(work / 'audio', ignore_errors=True)
    unavailable.unlink(missing_ok=True)
    if lacking:
        report('Sounds only Skate 3 has: ' + ', '.join(lacking))
    return manifest
