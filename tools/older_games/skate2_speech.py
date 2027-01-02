"""Skate 2's people speaking: its events and speakers have Skate 3's numbers, its settings have other names."""
import struct
from pathlib import Path

from tools.asset_pipeline import world_audio
from tools.asset_pipeline.audio_formats import name_id

from . import older_speech

SPEAKERS = 'Hash_2AAAAB336154DF15'   # Skate 3's aud_characteristics
TUNING, TUNING_FIELD = 'Hash_816B9DBED74EFCDF', 'Hash_75E0969A8CEDB8EB'
GROUPS = 'Hash_2278258FAE6031C1'     # the events a kind of speaker has settings for
GROUP_FIELDS = {'0': 'Hash_355D04659873929C', '1': 'Hash_C3E2421FFA830BB6'}
SYSTEM, SYSTEM_GROUPS = 'Hash_B29C3B2C13D96482', 'Hash_60CA5F2E959EC361'
NOBODY = '100'                       # eSk8Characters: no speaker

# The pro on pro lines have other numbers, and name speaker word, other word, speaker bit, other bit in this order.
PRO_ON_PRO = {4: 287, 5: 288}
PRO_ON_PRO_WORDS = {1: 1, 2: 4, 3: 2, 4: 3}
WORD_FIRST = (0, 1)                  # events the engine asks for with the speaker's word before the bit


def speakers(collections):
    """world_audio.ped_models() of Skate 2's settings."""
    later = f'Hash_{name_id(world_audio.PED_CLASS):016X}'
    models = world_audio.ped_models([{**c, 'class': later} for c in collections if c['class'] == SPEAKERS])
    models.pop(NOBODY, None)
    return models


def tuning_struct(raw):
    """tSpeechTuning, 24 bytes: Skate 3's without the two gaps and what follows the repeat time."""
    delay, priority, probability, repeat = (struct.unpack_from(f'>{kind}', raw, at)[0]
                                            for kind, at in (('f', 0), ('i', 8), ('f', 12), ('f', 16)))
    return {'unknown_0': round(delay, 6), 'flags_12': list(raw[4:8]), 'priority': priority,
            'probability': round(probability, 6), 'repeat': round(repeat, 6), 'not_follow': [], 'challenges': []}


def tuning(collections):
    """As world_audio.speech_tuning(). Skate 2 has settings per group of speakers and the engine one per event: the
    group with the most speakers decides."""
    records = {name_id(c['key']) if not c['key'].startswith('Hash_') else int(c['key'][5:], 16): c['key']
               for c in collections if c['class'] in (TUNING, GROUPS)}
    _, tuned = older_speech.resolver(collections, TUNING)
    _, listed = older_speech.resolver(collections, GROUPS)
    _, system = older_speech.resolver(collections, SYSTEM)
    members = {}
    for item in (system('default', SYSTEM_GROUPS) or {}).get('array', {}).get('items', []):
        group = int.from_bytes(bytes.fromhex(item)[16:24], 'big')
        members[group] = members.get(group, 0) + 1
    out = {}
    for number, field in GROUP_FIELDS.items():
        for group in sorted(members, key=lambda g: -members[g]):
            for item in (listed(records.get(group, ''), field) or {}).get('array', {}).get('items', []):
                raw = bytes.fromhex(item)
                event, key = int.from_bytes(raw[:4], 'big'), records.get(int.from_bytes(raw[16:24], 'big'), '')
                found = tuned(key, TUNING_FIELD)
                if found:
                    out.setdefault(number, {}).setdefault(str(event), tuning_struct(bytes.fromhex(found['data'])))
    return out


def word_first(event, voices, models):
    """Whether the event names the speaker's word before the bit: what most of its records say."""
    bit_then_word = word_then_bit = 0
    for record in event['records']:
        values = dict(zip(event['fields'], record['values']))
        for model in filter(None, (models.get(str(voices.get(clip))) for clip in record['clips'])):
            bit, word = model.get('cast_bit') or None, model.get('cast_word') or None
            bit_then_word += (bit is not None and values.get(1) == bit) + (word is not None and values.get(2) == word)
            word_then_bit += (bit is not None and values.get(2) == bit) + (word is not None and values.get(1) == word)
    return word_then_bit > bit_then_word


def main_cast(index, models):
    """The main cast's rules with the words where the engine puts them."""
    voices = {clip['id']: clip['voice'] for clip in index['clips']}
    events = []
    for event in index['rules']['events']:
        number, words = PRO_ON_PRO.get(event['id'], event['id']), {}
        if event['id'] in PRO_ON_PRO:
            words = PRO_ON_PRO_WORDS
        elif event['id'] not in WORD_FIRST and word_first(event, voices, models):
            words = {1: 2, 2: 1}
        events.append({**event, 'id': number, 'fields': [words.get(f, f) for f in event['fields']]})
    return {**index['rules'], 'events': events}


def wanted(numbers):
    """Accepts the events whose clips Skate 3's setup decodes, by the number in their name (`O_101_pos`)."""
    def check(event):
        number = next((part for part in event['name'].split('_') if part.isdigit() and part != '0'), '')
        return number.isdigit() and int(number) in numbers
    return check


def add(game_root, output, work, decoder, collections, manifest, report=print, log=None):
    """Writes output/speech and the speech parts of the audio manifest."""
    models = speakers(collections)
    world = manifest.setdefault('world_tuning', {})
    world['ped_models'], world['speech_tuning'] = models, tuning(collections)
    root = Path(game_root) / 'data/audio'
    for prefix, (name, title) in older_speech.BANKS.items():
        archive = world_audio.speech_archive(root, name)
        if not archive.is_file():
            continue
        reader = older_speech.archive_reader(prefix, f'{prefix}Output_Events.evt')
        cast = prefix == 'maincast'
        numbers = world_audio.MAIN_CAST_EVENTS if cast else world_audio.FREE_ROAM_EVENTS
        manifest.setdefault('speech', {})[prefix] = older_speech.bank(
            archive, prefix, reader, (lambda index: main_cast(index, models)) if cast else (lambda index: index['rules']),
            wanted(numbers), output, work, decoder, report, log, title)
