"""The first Skate's whole conversion, in the order setup.py runs it. docs/hails-additions/65-other-skate-games.md"""
import json

from tools.asset_pipeline.setup_state import atomic_json

from .skate1_audio import FILES as AUDIO_FILES
from .skate1_screens import FILES as SCREEN_FILES

STREAM, MODELS = 'data/content/world/stream/', 'data/content/world/models/'
# The disc files the converters open.
FILES = tuple(dict.fromkeys((
    'default.xex', 'data/db/skater.vlt', 'data/db/skater.bin', 'data/big/miscload.big', 'data/big/miscboot.big',
    'data/big/miscgame.big', 'data/big/anim.big', 'data/content/createacharacter.big', 'data/content/livingworld.big',
    'data/content/marquee.big', 'data/big/aipaths.big', 'data/big/missions.big',
    *(f'{STREAM}BAM.{end}' for end in ('loc', 'xsf', 'xst', 'xsm', 'xss')),
    f'{MODELS}DIST_skybox.rx2', f'{MODELS}DIST_skybox_Textures.rx2', *AUDIO_FILES, *SCREEN_FILES)))


def convert(game_root, stage, work, report, game_exe=None):
    from . import (older_music, skate1_audio, skate1_career, skate1_challenges, skate1_character, skate1_contests, skate1_core,
                   skate1_death_races, skate1_films, skate1_follows, skate1_grading, skate1_lessons, skate1_map, skate1_materials, skate1_paths,
                   skate1_people, skate1_pro_challenges, skate1_pros, skate1_riders, skate1_rows, skate1_screens, skate1_skate_games,
                   skate1_sky)
    from .setup import waves
    missing = [name for name in FILES if not (game_root / name).is_file()]
    if missing:
        raise RuntimeError('This copy of Skate is not complete; missing ' + ', '.join(missing))
    assets = stage / 'assets'
    report('Reading the game settings and animations')
    converted = skate1_rows.fill(skate1_core.core(game_root, stage, report))
    skate1_films.add_trick_groups(converted)
    atomic_json(assets / 'private/stock/skater-collections.json', converted)
    report('Preparing the skater model and textures')
    skate1_character.character(game_root, stage, converted, report)
    report('Preparing the sky and the colors of each area')
    skate1_sky.convert(game_root, converted, assets, skate1_map.MAP)
    skate1_grading.convert(game_root, converted, assets, skate1_map.MAP)
    skate1_materials.render_parameters(game_root / 'data/db/skater.vlt', assets)
    waves(game_exe, game_root, assets, report)
    skate1_audio.convert(game_root, assets, work / 'audio', report, tools=work.parent.parent / 'tools')
    older_music.convert(game_exe, game_root, assets, work / 'audio', report, tools=work.parent.parent / 'tools')
    skate1_screens.convert(game_root, assets, report)
    skate1_challenges.convert(game_root, assets, work / 'challenges', skate1_map.MAP, report)
    skate1_films.convert(game_root, assets, skate1_map.MAP, report)
    skate1_pro_challenges.convert(game_root, assets, skate1_map.MAP, report)
    skate1_death_races.convert(game_root, assets, skate1_map.MAP, report)
    skate1_lessons.convert(game_root, assets, skate1_map.MAP, report)
    skate1_follows.convert(game_root, assets, skate1_map.MAP, report)
    skate1_paths.export(game_root, assets, report)
    skate1_contests.convert(game_root, assets, skate1_map.MAP, report)
    skate1_riders.export(game_root, assets, skate1_map.MAP, report)
    skate1_pros.export(game_root, assets, report=report)
    report(skate1_career.convert(game_root, assets / 'private'))
    skate1_skate_games.convert(game_root, assets, skate1_map.MAP, report)
    skate1_people.convert(game_root, assets, work, skate1_map.MAP, report)
    report('Building San Vanelona')
    path = f'maps/{skate1_map.MAP}.skate'
    skate1_map.convert(game_root, work / 'map', stage / path, report)
    catalog = [{'name': skate1_map.MAP, 'path': path, 'display': 'San Vanelona'}]
    (stage / 'maps.json').write_text(json.dumps(catalog, indent=2), encoding='utf-8')
    return catalog
