"""The first Skate's AI skaters: their profiles as living_world/skater_profiles.json and the runs they ride freely as
living_world/skater_paths (docs/hails-additions/65-other-skate-games.md#riders).
"""
import json
from pathlib import Path

from tools.asset_pipeline import living_world_skaters as shared
from tools.asset_pipeline.vlt import hash64
from tools.older_games import skate1_paths, skate1_streams
from tools.older_games.skate1_challenges import CITY, STREAM, read_challenges
from tools.older_games.skate1_death_races import texts_of

PROFILE, MODEL = shared.AI_CHARACTER_PROFILE, 'Hash_AE4FDF3D3F5AFCB2'
CHARACTERS, PROFILES = 'ai_characters', 'ai_skater_profiles'
# This game's profiles do not limit which lines a rider may take (Skate 3's capability bytes).
CAPABILITIES = ('Hash_E01079D1A094B0C0', 'Hash_AACEBDA7CA734319', 'Hash_C36E34B4C619E868')


# Who the city sends out (ids 1..43 of 82243100 with the profile it gives each; 3, 4, 9, 26, 27, 30, 31 and 39 never
# ride freely, 8223F6C0). The locals are always there, the others once the career has brought them.
PROS = {1: 'alex_chalmers', 2: 'ali_boulala', 5: 'chris_cole', 6: 'chris_haslam', 7: 'colin_mackay', 8: 'danny_way',
        10: 'dennis_busenitz', 11: 'jason_dill', 12: 'jerry_hsu', 13: 'john_rattray', 14: 'mark_gonzales', 15: 'mike_carroll',
        16: 'pat_duffy', 17: 'paul_rodriguez', 18: 'pj_ladd', 19: 'ryan_gallant', 20: 'rob_dyrdek', 21: 'ryan_smith',
        22: 'terry_kennedy', 23: 'eric', 24: 'fabio', 25: 'freeway', 28: 'sammy', 29: 'shingo'}
LOCALS = {32: 'street_medium', 33: 'street_medium', 34: 'street_easy', 35: 'vert_medium', 36: 'vert_easy',
          37: 'racing_medium', 38: 'vert_medium', 40: 'street_easy', 41: 'racing_easy', 42: 'racing_medium', 43: 'vert_medium'}
FIRST_LOCAL = 32
# A new game has these already.
FROM_THE_START = ('ip_eric', 'ip_fabio', 'ip_shingo')
# What follows a rider's name in the rows of its missions, and a name this game's texts spell another way.
ROLES = ('_skate', '_amateur', '_unknown', '_pro', '_follow')
SPELLED = {'mackay': 'mckay'}
# Starts this close to another skater are not used (meters, 82190D1C squared).
APART = 15.0


def name_id(rider, texts):
    """The text that names a rider: a friend's own, or the pro's from the roster; None when the disc has none."""
    base = next((rider[:-len(r)] for r in ROLES if rider.endswith(r)), rider)
    own, last = f'ID_MARQUEE_{base.upper()}', base.rsplit('_', 1)[-1]
    if own in texts:
        return own
    last = SPELLED.get(last, last)
    return next((k for k, v in sorted(texts.items())
                 if k.startswith('ID_CHEAT_PROSKATER') and k[18:].isdigit() and v.lower().split()[-1:] == [last]), None)


def free_riders(actors, records):
    """The city's riders by key, as `characters` entries; `unlock` is what the career calls them."""
    out = {}
    for number, name in {**PROS, **LOCALS}.items():
        local = number >= FIRST_LOCAL
        actor = actors.get(f'ambient_skater{number - FIRST_LOCAL + 1:02}' if local else name)
        if not actor or not actor['model'] or name not in records:
            continue
        unlock = actor['model'].lower()
        entry = dict(recipe=actor['model'], aiprofile=name, voice=None, pro_index=number)
        if not local and unlock not in FROM_THE_START:
            entry['unlock'] = unlock
        out[f'city_{actor["look"]}'] = entry
    return out


def tables(collections):
    hashed = {f'Hash_{hash64(name):016X}': name for name in (CHARACTERS, PROFILES)}
    rows = [{**r, 'class': hashed.get(r['class'], r['class'])} for r in collections]
    refs = {hash64(name): (name, {hash64(r['key']): r['key'] for r in rows if r['class'] == name}) for name in (CHARACTERS, PROFILES)}
    return [shared.resolve_class(rows, name, refs) for name in (CHARACTERS, PROFILES)]


def profiles(collections, text=lambda field: None, texts=None):
    """skater_profiles.json; `text` reads a model field's name, `texts` are the language texts by id."""
    characters, records = tables(collections)
    for record in records.values():
        for name in CAPABILITIES:
            record['fields'].setdefault(name, True)
    actors = {}
    for key, row in sorted(characters.items()):
        profile = row['fields'].get(PROFILE)
        profile = profile['key'] if isinstance(profile, dict) else None
        model = row['raw'].get(MODEL)
        actors[key] = dict(parent=row['parent'], profile=profile if profile in records else None, look=key,
                           model=text(dict(data=model['data'][:8])) if model else None)
    riders = free_riders(actors, records)
    return dict(
        version=shared.VERSION,
        ai_skater_profiles={k: dict(parent=v['parent'], fields=v['fields']) for k, v in sorted(records.items())},
        characters={k: dict(recipe=a['model'], aiprofile=a['profile'], voice=None, pro_index=None, name_id=name_id(k, texts or {})) for k, a in actors.items()} | riders,
        free_roam_pool=list(riders), start_distance=APART, ai_characters=actors)


def city_lines(game_root, city):
    """(city, tile, asset id, runs) of every run in the city's streams."""
    for asset in skate1_streams.load(Path(game_root) / STREAM, CITY)[0]:
        for blob in shared.arena_objects(asset.data):
            yield city, '%016X' % asset.record.asset_id, asset.record.asset_id, skate1_paths.convert(blob)


def export(game_root, assets, city, report=print):
    private = Path(assets) / 'private'
    folder = private / 'living_world'
    index, warnings = shared.export_paths(city_lines(game_root, city), folder / 'skater_paths')
    for warning in warnings:
        if ' has tag ' not in warning:
            report(f'Free skating runs: {warning}')
    collections = json.loads((private / 'stock/skater-collections.json').read_text(encoding='utf-8'))
    doc = profiles(collections['collections'] if isinstance(collections, dict) else collections,
                   read_challenges(game_root).text, texts_of(private))
    (folder / 'skater_profiles.json').write_text(json.dumps(doc, indent=1), encoding='utf-8')
    report(f"{sum(len(d['paths']) for d in index['districts'].values())} free skating runs, {len(doc['ai_characters'])} riders, {len(doc['free_roam_pool'])} of them in the city, "
           f"{len(doc['ai_skater_profiles'])} profiles")
    return index, doc
