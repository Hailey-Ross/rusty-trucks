"""The first Skate's people speaking. Its events, speaker types and speech values have their own numbers; the rules are
written with Skate 3's, which the engine asks for. The manifest's `world_tuning.speech_values` is the game's own table from
speech value to events."""
import re
import struct
from pathlib import Path

from . import older_speech
from .skate2_speech import word_first

SPEAKERS, PRO_FIELD = 'Hash_2AAAAB336154DF15', 'Hash_A03DD812EF0678D9'
FAR_FIELD = 'Hash_A27215A909135B62'
SYSTEM = 'Hash_B29C3B2C13D96482'
VOICES = {'livingworld': 'Hash_3D0768E11DCC5486', 'maincast': 'Hash_2FF5AA5D715E3824'}
TUNING_FIELD, TUNING_LIST = 'Hash_75E0969A8CEDB8EB', 'Hash_6921FD8EB71E5E8F'
TUNING = {'0': ('Hash_62BD79E5134EAD89', 'Hash_A4830AAFC03D0B5C'), '1': ('Hash_939145C7117673A2', 'Hash_A14B6CB341536B48')}

# The speaker types as Skate 3's bits. Photographers and pros have none there and keep theirs.
TEEN_MALE, TEEN_FEMALE, BUSINESS_MAN, BUSINESS_WOMAN = 0x20, 0x10, 0x1000, 0x2000
ADULT_MALE, ADULT_FEMALE, GRANNY, JOCK, GUARD = 0x1, 0x2, 0x4, 0x8, 0x40
PHOTOGRAPHER = 0x10000
KINDS = {0x1: TEEN_MALE, 0x2: TEEN_FEMALE, 0x4: BUSINESS_MAN, 0x8: BUSINESS_WOMAN, 0x10: ADULT_MALE, 0x20: ADULT_FEMALE,
         0x80: GRANNY, 0x200: JOCK, 0x1000: GUARD, PHOTOGRAPHER: PHOTOGRAPHER}
WOMEN = (TEEN_FEMALE, BUSINESS_WOMAN, ADULT_FEMALE, GRANNY)
FAMILIES = {'teenage_male': TEEN_MALE, 'teenage_female': TEEN_FEMALE, 'business_man': BUSINESS_MAN,
            'business_woman': BUSINESS_WOMAN, 'adult_male': ADULT_MALE, 'adult_female': ADULT_FEMALE, 'granny': GRANNY,
            'jock': JOCK, 'security_guard': GUARD, 'photographer': PHOTOGRAPHER}

# The clips of 38 are called Mike; the other photographer has 39.
NAMED = {'mike_photographer': 38, 'ip_mike1': 38, 'deran_chung': 39}

# The event of each name's number -> Skate 3's event of the same meaning.
EVENTS = {
    'livingworld': {'L101': 8202, 'L103': 8203, 'L104': 8204, 'L201': 8206, 'L202': 8207, 'L203': 8220, 'L204': 8208,
                    'L402': 8215, 'L405': 8216, 'L501': 8210, 'L603': 8194, 'L604': 8195, 'L605': 8196, 'L606': 8197,
                    'L607': 8198, 'L609': 8199, 'L805': 8211, 'L901': 8214, 'R101': 8277},
    'maincast': {'P101': 0, 'P104': 1, 'P202': 6, 'P210': 115, 'P308': 7, 'P309': 16, 'P310': 15, 'P312': 290, 'P313': 18,
                 'P314': 125, 'P315': 19, 'P316': 20}}
OTHERS = 0x0800                      # added to the numbers of the events Skate 3 does not have
WORD_FIRST = (0, 1)
PRO_EVENTS = ('L1004', 'L1007', 'L1008')  # said by pros: their word is the pro's bit, not a speaker type

# 822c3cb8 (and 822fc888's caller for 4, 5 and 7): a speech value's requests, each one of its events at even odds.
VALUES = (
    (1, 0, [['L204']]), (2, 0, [['L204']]), (4, 0, [['L201'], ['L202']]), (5, 0, [['L201']]), (6, 0, [['L202']]),
    (7, 0, [['L201']]), (8, GUARD, []), (8, 0, [['L501']]), (9, 0, [['L203']]), (10, 0, [['L102']]), (11, 0, [['L101']]),
    (12, 0, [['L104']]), (13, 0, [['L103']]), (14, 0, [['L901']]), (15, PHOTOGRAPHER, [['L1001']]), (16, 0, [['L1002']]),
    (17, 0, [['L201', 'L202']]), (18, 0, [['L1001']]), (20, 0, [['R101']]), (21, 0, [['R101']]), (22, 0, [['R101']]),
    (23, 0, [['L601']]), (24, 0, [['L602']]), (25, 0, [['L609']]), (26, GUARD, []), (26, 0, [['L501']]), (27, 0, [['L603']]),
    (28, 0, [['L604']]), (29, 0, [['L606']]), (30, 0, [['L605']]), (31, 0, [['L605']]), (32, 0, [['R101']]),
    (33, 0, [['R101']]), (34, 0, [['R101']]), (35, 0, [['L605']]), (36, 0, [['L801']]), (37, 0, [['L802', 'L804']]),
    (38, 0, [['L803']]), (39, 0, [['L403']]), (40, 0, [['L403', 'L405']]), (41, 0, [['L404']]), (42, 0, [['L401']]),
    (43, 0, [['L401']]), (44, 0, [['L401']]), (52, 0, [['L302']]), (53, 0, [['L303']]), (54, 0, [['L304']]),
    (55, 0, [['L305']]), (56, 0, [['L306']]), (57, 0, [['L307']]), (58, 0, [['L805']]), (59, 0, [['L402']]),
    (60, 0, [['L405']]), (65, 0, [['L201']]))

CLIP = re.compile(r'([A-Z])(\d+)_(\d+)_(.+)')
VOICE_NAME = re.compile(r'[A-Za-z]+\d')


def kinds(mask):
    """A mask of speaker types as Skate 3's bits."""
    return sum(KINDS.get(1 << bit, 1 << bit) for bit in range(32) if mask >> bit & 1)


def clip_name(stem):
    """`L501_51_Warn_Tenm1_eng` as the engine reads names, `501_51_tenm1_Warn_L`; other names stay."""
    found = CLIP.fullmatch(stem)
    if not found:
        return stem
    letter, event, voice, rest = found.groups()
    words = rest.split('_')
    if words[-1] == 'eng' and len(words) > 1:
        words.pop()
    name = next((w for w in reversed(words) if VOICE_NAME.fullmatch(w)), None)
    if name and len(words) > 1:
        words.remove(name)
        words.insert(0, name.lower())
    return '_'.join((str(int(event)), str(int(voice)), *words, letter))


def voice_rows(collections, prefix):
    """(speaker, type or pro bit, variant bit) of the game's voice table."""
    _, field = older_speech.resolver(collections, SYSTEM)
    items = (field('default', VOICES[prefix]) or {}).get('array', {}).get('items', [])
    return [struct.unpack('>3I', bytes.fromhex(item)[:12]) for item in items]


def speakers(collections):
    """As world_audio.ped_models()."""
    _, field = older_speech.resolver(collections, SPEAKERS)
    far = field('default', FAR_FIELD)
    common = {'shoe_class': 2, 'pitch': 1.0}
    if far:
        common['far'] = round(struct.unpack('>f', bytes.fromhex(far['data']))[0], 6)
    out = {}
    for voice, kind, variant in voice_rows(collections, 'livingworld'):
        kind = KINDS.get(kind, kind)
        out[str(voice)] = {'kind': kind, 'variant': variant, 'gender': 1 if kind in WOMEN else 2, **common}
    for voice, bit, variant in voice_rows(collections, 'maincast'):
        model = out.setdefault(str(voice), {'kind': 0, 'variant': 0, 'gender': 2, **common})
        model |= {'cast_bit': bit, 'cast_word': variant}
    return out


def model_voices(models, collections):
    """{model: speaker} for the people of livingworld_models ({name: parent}). The game gives a person the first free
    voice of the type; here the models of a type take its voices in turn. A pro has one voice."""
    living = {}
    for voice, kind, _ in voice_rows(collections, 'livingworld'):
        living.setdefault(KINDS.get(kind, kind), []).append(voice)
    records, field = older_speech.resolver(collections, SPEAKERS)
    pros = {bit: voice for voice, bit, variant in voice_rows(collections, 'maincast') if not variant}
    out, taken = {}, {}
    for model in sorted(models):
        voices = living.get(FAMILIES.get(models[model]))
        if model in NAMED:
            out[model] = NAMED[model]
        elif voices:
            at = taken.get(models[model], 0)
            taken[models[model]] = at + 1
            out[model] = voices[at % len(voices)]
        elif model in records:
            pro = field(model, PRO_FIELD)
            voice = pros.get(int(pro['data'], 16)) if pro else None
            if voice:
                out[model] = voice
    return out


def give_voices(tables, collections):
    """Writes each person's `voice` into living_world/tables.json's livingworld_models."""
    people = tables['classes']['livingworld_models']
    for model, voice in model_voices({name: row.get('parent') for name, row in people.items()}, collections).items():
        people[model]['fields']['voice'] = voice


def tuning_struct(raw):
    """t<bank>SpeechTuning, 40 bytes; only the probability at +24 was followed through the code (822c4100)."""
    delay, priority, probability = (struct.unpack_from(f'>{kind}', raw, at)[0] for kind, at in (('f', 0), ('i', 8), ('f', 24)))
    return {'unknown_0': round(delay, 6), 'flags_12': list(raw[4:8]), 'priority': priority,
            'probability': round(probability, 6), 'not_follow': [], 'challenges': []}


def number_of(event):
    return event['name'].split('_')[0]


def new_id(event, prefix):
    return EVENTS[prefix].get(number_of(event), event['id'] + OTHERS)


def tuning(collections, bank, events, prefix):
    """{event: settings} of one bank; the game reads the first row of an event, and `default` without one."""
    from tools.asset_pipeline.audio_formats import name_id
    lists, settings = TUNING[bank]
    _, listed = older_speech.resolver(collections, lists)
    records, tuned = older_speech.resolver(collections, settings)
    keys = {name_id(key) if not key.startswith('Hash_') else int(key[5:], 16): key for key in records}
    rows = {}
    for item in (listed('default', TUNING_LIST) or {}).get('array', {}).get('items', []):
        raw = bytes.fromhex(item)
        rows.setdefault(int.from_bytes(raw[:4], 'big'), keys.get(int.from_bytes(raw[16:24], 'big')))
    out = {}
    for event in events:
        found = tuned(rows.get(event['id']) or 'default', TUNING_FIELD)
        if found:
            out[str(new_id(event, prefix))] = tuning_struct(bytes.fromhex(found['data']))
    return out


def translated(index, prefix, models):
    """The bank's rules with Skate 3's event numbers and speaker bits."""
    voices, events = {clip['id']: clip['voice'] for clip in index['clips']}, []
    for event in index['rules']['events']:
        number, out = new_id(event, prefix), dict(event)
        out['id'] = number
        if prefix == 'livingworld' and number_of(event) not in PRO_EVENTS:
            out['records'] = [{**r, 'values': [*map(kinds, r['values'][:1]), *r['values'][1:]]} for r in event['records']]
        elif prefix == 'maincast' and (number in WORD_FIRST) != word_first(event, voices, models):
            out['fields'] = [{1: 2, 2: 1}.get(f, f) for f in event['fields']]
        events.append(out)
    return {**index['rules'], 'events': events}


def speech_values(events):
    """VALUES with the numbers of the living world's events."""
    ids = {number_of(event): new_id(event, 'livingworld') for event in events}
    return [{'value': value, 'kind': kind, 'requests': [[ids[n] for n in names if n in ids] for names in asks]}
            for value, kind, asks in VALUES]


def wanted(prefix):
    """The events the engine can ask for: a speech value's, and those with a Skate 3 number."""
    named = set(EVENTS[prefix])
    if prefix == 'livingworld':
        named |= {name for *_, asks in VALUES for names in asks for name in names}
    return lambda event: number_of(event) in named


def add(game_root, output, work, decoder, collections, manifest, report=print, log=None):
    """Writes output/speech and the speech parts of the audio manifest. The disc's only language is English."""
    models = speakers(collections)
    world = manifest.setdefault('world_tuning', {})
    world['ped_models'], world['speech_tuning'] = models, {}
    for bank, prefix in (('1', 'livingworld'), ('0', 'maincast')):
        name, title = older_speech.BANKS[prefix]
        archive = Path(game_root) / 'data/audio/english' / name
        if not archive.is_file():
            continue

        def translate(index, prefix=prefix, bank=bank):
            world['speech_tuning'][bank] = tuning(collections, bank, index['rules']['events'], prefix)
            if prefix == 'livingworld':
                world['speech_values'] = speech_values(index['rules']['events'])
            return translated(index, prefix, models)
        reader = older_speech.archive_reader(prefix, f'{prefix}Events.evt', clip_name)
        manifest.setdefault('speech', {})[prefix] = older_speech.bank(
            archive, prefix, reader, translate, wanted(prefix), output, work, decoder, report, log, title)
