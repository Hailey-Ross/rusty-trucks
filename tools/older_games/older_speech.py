"""The people's speech of the first Skate and Skate 2, written as tools/asset_pipeline/world_audio.py writes Skate 3's.
Both games keep it in BIG4 archives with the same event, header and take tables."""
import contextlib
import json
import shutil
import tempfile
from dataclasses import replace
from pathlib import Path

from tools.asset_pipeline import audio_export, world_audio
from tools.owned_game import big

from .big import OlderBigArchive
from .skate2_core import swapped

BANKS = {'livingworld': ('livingworldspeech.big', 'world speech'), 'maincast': ('maincastspeech.big', 'main-cast speech')}


def archive_reader(prefix, events, rename=lambda stem: stem):
    """An archive class whose entries carry Skate 3's names. `events`: the disc's name of the event table."""
    def path_of(path):
        name = Path(path).name
        if name == events:
            return f'{prefix}_Events.evt'
        stem, dot, end = name.rpartition('.')
        return f'{rename(stem)}.{end}' if dot and end in ('dat', 'hdr', 'sth') else name

    class Archive(OlderBigArchive):
        def __init__(self, path):
            super().__init__(path)
            self.entries = [replace(e, path=path_of(e.path)) for e in self.entries]
            names = {e.path.lower() for e in self.entries}
            if len(names) != len(self.entries):
                raise big.FormatError(f'{self.path}: two entries share a name')
    return Archive


@contextlib.contextmanager
def reading(reader, work):
    """world_audio reading archives with `reader`; the archives inside archives are kept in a folder of `work`."""
    Path(work).mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=work) as folder:
        def nested(archive, path):
            target = Path(folder) / Path(path).name
            target.write_bytes(archive.read(next(e for e in archive.entries if e.path == path)))
            return reader(target)
        with swapped(big, 'BigArchive', reader), swapped(world_audio, '_nested', nested):
            yield


def spoken(index, wanted):
    """The index with only the clips that the events `wanted` accepts can play."""
    used = {clip for event in index['rules']['events'] if wanted(event) for r in event['records'] for clip in r['clips']}
    return {**index, 'clips': [clip for clip in index['clips'] if clip['id'] in used]}


def bank(archive, prefix, reader, translate, wanted, output, work, decoder, report, log, title):
    """Writes speech/<prefix>.json and the takes of the `wanted` events; returns the manifest's entry."""
    report(f'Indexing {title}')
    output = Path(output)
    work = Path(work) / prefix
    try:
        with reading(reader, work):
            index = world_audio.speech_index(archive, prefix)
            index['rules'] = translate(index)
            (output / 'speech').mkdir(parents=True, exist_ok=True)
            (output / 'speech' / f'{prefix}.json').write_text(json.dumps(index), encoding='utf-8')
            entry = {'index': f'speech/{prefix}.json', 'audio': None}
            if world_audio.speech_requested():
                report(f'Decoding {title}')
                chosen = spoken(index, wanted)
                world_audio.decode_speech(archive, chosen, output / 'speech' / prefix, work, decoder, audio_export._decode,
                                          log, {clip['event'] for clip in chosen['clips']})
                entry['audio'] = f'speech/{prefix}'
    finally:
        shutil.rmtree(work, ignore_errors=True)
    return entry


def resolver(collections, cls):
    """({key: record}, field(key, name)) of a settings class; a field comes from the record or its parents."""
    records = {c['key']: c for c in collections if c['class'] == cls}

    def field(key, name):
        seen = set()
        while key in records and key not in seen:
            if name in records[key]['fields']:
                return records[key]['fields'][name]
            seen.add(key)
            key = records[key].get('parent', '')
        return None
    return records, field
