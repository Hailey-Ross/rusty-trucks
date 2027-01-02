"""The older games' music. Their PathFinder sets have Skate 3's format (docs/hails-additions/11-audio.md#music-banks)."""
import io
import json
import shutil
import subprocess
import wave
from pathlib import Path

from tools.asset_pipeline import audio_export, install as engine, music_export
from tools.asset_pipeline.optional_content import CONTENT_ERRORS, note

from .skate2_core import swapped

SILENCE = 4800  # samples


def fill_gaps(folder, count, report=print):
    """Silence for the pieces the decoder cannot read: 16 at the end of the first Skate's songs, which no song uses."""
    missing = [n for n in range(1, count + 1) if not (Path(folder) / f'{n}.wav').is_file()]
    if len(missing) * 20 > count:
        raise RuntimeError(f'{len(missing)} of {count} music pieces could not be decoded')
    for number in missing:
        with wave.open(str(Path(folder) / f'{number}.wav'), 'wb') as out:
            out.setparams((2, 2, 48000, 0, 'NONE', ''))
            out.writeframes(bytes(4 * SILENCE))
    if missing:
        report(f'{len(missing)} music pieces are silent')


def packing(pack, report):
    def filled(game_exe, folder, count, bank, log):
        fill_gaps(folder, count, report)
        return pack(game_exe, folder, count, bank, log)
    return filled


# The first Skate's playlist types and what each starts (program 0x822BAA98); the event's low 24 bits.
STARTS = {3: ('world', 'quadpart', 0x724088), 5: ('world', 'gb', 0xE33E59), 6: ('world', 'loc', 0x598071),
          7: ('world', 'dj', 0xBAEADB), 8: ('ipod', 'ipod', 0x16D750)}


def zone_music(game_exe, game_root, work):
    """What the manifest's music zones need besides their playlists: the program's song numbers, and the starts."""
    output = Path(work) / 'music-ids.json'
    output.parent.mkdir(parents=True, exist_ok=True)
    with engine.spawn([str(game_exe), '--extract-music-ids', str(Path(game_root) / 'default.xex'), str(output)],
                      stdout=subprocess.PIPE, stderr=subprocess.STDOUT) as process:
        text, code = process.stdout.read(), process.wait()
    if code:
        raise ValueError('The song numbers were not found: ' + (text.strip().splitlines() or ['no output'])[-1])
    ids = json.loads(output.read_text(encoding='utf-8'))
    output.unlink()
    first = 'quadpart' in ids
    return {'ids': ids, **({'starts': {kind: dict(zip(('set', 'var', 'event'), row)) for kind, row in STARTS.items()}} if first else {})}


def convert(game_exe, game_root, assets, work, report=print, tools=None):
    """Writes private/audio/music and names it in the audio manifest; the game's sound stays without it."""
    source, audio, work = Path(game_root) / 'data/audio/music', Path(assets) / 'private/audio', Path(work)
    manifest_path, unavailable = audio / 'audio_manifest.json', Path(assets) / 'private/music-availability.json'
    if not (game_exe and music_export.music_requested() and source.is_dir() and manifest_path.is_file()):
        return None
    try:
        decoder = engine.dependency(Path(tools or work / 'tools'), 'vgmstream-cli', audio_export.VGMSTREAM_URL,
                                    audio_export.VGMSTREAM_SHA, report)
        with swapped(music_export, 'pack', packing(music_export.pack, report)):
            music = music_export.export(game_exe, decoder, source, audio, work / 'music', io.StringIO(), report)
        manifest = json.loads(manifest_path.read_text(encoding='utf-8'))
        zones = {**(manifest.get('music_zones') or {}), **zone_music(game_exe, game_root, work)}
        manifest_path.write_text(json.dumps({**manifest, 'music': music, 'music_zones': zones}, indent=1), encoding='utf-8')
    except (*CONTENT_ERRORS, OSError) as error:
        shutil.rmtree(audio / 'music', ignore_errors=True)
        note(unavailable, 'Music', error, report=report)
        return None
    finally:
        shutil.rmtree(work / 'music', ignore_errors=True)
    unavailable.unlink(missing_ok=True)
    return music
