"""Installs an older Skate game from the player's disc into its own data folder (`data/skate2`, `data/skate`).

usage: py -3.13 -m tools.older_games.setup --source <iso, default.xex or folder> --base <data folder>
Skate 3's installation in <data folder> is never read or written. docs/hails-additions/65-other-skate-games.md
"""
import argparse
import hashlib
import json
import shutil
import sys
import traceback
import uuid
from pathlib import Path

from tools.asset_pipeline.setup_progress import ProgressWriter
from tools.asset_pipeline.setup_state import atomic_json, setup_lock

from . import skate1_setup
from .skate1_audio import OPTIONAL as SKATE1_OPTIONAL
from .games import identify
from .skate2_audio import FILES as AUDIO_FILES

HERE = Path(__file__).resolve().parent
# The disc files Skate 2's converters open.
SKATE2_FILES = ('default.xex', 'data/db/db.big', 'data/big/miscload.big', 'data/big/miscboot.big', 'data/big/anim.big',
                'data/big/colourcubes.big', 'data/big/globallocators.big', 'data/content/createacharacter.big', 'data/content/missions.big', 'data/fe/screens.big',
                'data/fe/locations.big', *AUDIO_FILES)
SUPPORTED = ('skate2', 'skate')
SPEECH = ('livingworldspeech.big', 'maincastspeech.big')


def fingerprint(game):
    """Changes when a converter `game` uses changes; tests do not count. The first Skate also uses Skate 2's."""
    digest = hashlib.sha256()
    for path in sorted(HERE.glob('*.py')):
        if not path.name.startswith('test_') and (game == 'skate' or not path.name.startswith('skate1_')):
            digest.update(path.name.encode() + b'\0' + path.read_bytes().replace(b'\r\n', b'\n') + b'\0')
    return digest.hexdigest()


def installed(base):
    """(folder, marker) of the finished installation in `base`, or None."""
    try:
        marker = json.loads((base / 'installation.json').read_text(encoding='utf-8'))
        folder = base / marker['directory']
    except (OSError, ValueError, KeyError):
        return None
    return (folder, marker) if (folder / 'assets/private/game.json').is_file() else None


def large_sound(path):
    """Whether a disc file belongs to the music or the speech. A disc without them only stays quieter."""
    path = path.replace('\\', '/').lower()
    return path.startswith('data/audio/music/') or path.startswith('data/audio/') and path.rsplit('/', 1)[-1] in SPEECH


def disc_folder(source, work, report, game):
    """The folder of an extracted disc; an .iso has the needed files copied out below `work` first."""
    if source.suffix.lower() != '.iso':
        return source if source.is_dir() else source.parent
    from tools.asset_pipeline.xiso import Xiso
    disc = Xiso(source)
    files = (*skate1_setup.FILES, *SKATE1_OPTIONAL)
    if game == 'skate2':
        files = (*SKATE2_FILES, 'data/content/livingworld.big', *(path for path, _, _ in disc.files() if path.lower().endswith('/worldbam.big')))
    report('Reading the disc')
    disc.extract((*files, *(path for path, _, _ in disc.files() if large_sound(path))), work / 'disc')
    return work / 'disc'


def waves(game_exe, game_root, assets, report):
    """The water's wave table, read by the game program. Without it the sea keeps a plain surface."""
    from tools.asset_pipeline import ocean_pca
    if game_exe is None:
        report('The water keeps a plain surface: no game program was given')
        return
    try:
        ocean_pca.convert(game_exe, game_root / 'default.xex', assets)
    except (OSError, RuntimeError, ValueError) as error:
        report(f'The water keeps a plain surface: {error}')


def convert_skate2(game_root, stage, work, report, game_exe=None):
    from tools.asset_pipeline import render_parameters
    from . import (older_music, skate2_audio, skate2_challenges, skate2_core, skate2_films, skate2_grading, skate2_map, skate2_people, skate2_places,
                   skate2_rows, skate2_screens, skate2_sky)
    missing = [name for name in SKATE2_FILES if not (game_root / name).is_file()]
    if missing or not any(game_root.rglob('worldbam.big')):
        raise RuntimeError('This copy of Skate 2 is not complete; missing ' + ', '.join(missing or ['worldbam.big']))
    report('Reading the game settings and animations')
    converted = skate2_core.core(game_root, stage, movies=False, report=report)
    skate2_rows.fill(converted)
    atomic_json(stage / 'assets/private/stock/skater-collections.json', converted)
    skate2_core.character(game_root, stage, converted, report)
    report('Preparing the sky and the colors of each area')
    skate2_sky.convert(game_root, converted, stage / 'assets', skate2_map.MAP)
    skate2_grading.convert(game_root, converted, stage / 'assets', skate2_map.MAP)
    render_parameters.convert(stage / 'assets', converted)
    report('Converting the score display and menus')
    skate2_screens.convert(game_root, stage / 'assets', report)
    skate2_screens.tricks(game_exe, game_root / 'default.xex', stage / 'assets', work, report)
    skate2_places.convert(game_root, stage / 'assets', converted, skate2_map.MAP, report)
    skate2_challenges.convert(game_root, stage / 'assets', work, skate2_map.MAP, report)
    skate2_films.convert(game_root, stage / 'assets', work, skate2_map.MAP, report)
    waves(game_exe, game_root, stage / 'assets', report)
    skate2_people.convert(game_root, stage / 'assets', work, skate2_map.MAP, report)
    skate2_audio.convert(game_root, stage / 'assets', work / 'audio', report, tools=work.parent.parent / 'tools')
    older_music.convert(game_exe, game_root, stage / 'assets', work / 'audio', report, tools=work.parent.parent / 'tools')
    report('Building New San Vanelona')
    skate2_map.convert(game_root, work / 'map', stage / f'maps/{skate2_map.MAP}.skate', report)
    catalog = [{'name': skate2_map.MAP, 'path': f'maps/{skate2_map.MAP}.skate', 'display': 'New San Vanelona'}]
    (stage / 'maps.json').write_text(json.dumps(catalog, indent=2), encoding='utf-8')
    return catalog


def install(source, data, report=print, game_exe=None, wanted=None):
    """Converts `source` and makes it the installation of its game; returns the installation folder. `wanted`: the only
    game to accept."""
    source, data = Path(source).resolve(), Path(data).resolve()
    game = identify(source)
    if game is None or game.id not in SUPPORTED:
        raise RuntimeError(f'{game.name} cannot be set up yet' if game else 'This is not a disc or folder of Skate or Skate 2')
    if wanted and game.id != wanted:
        raise RuntimeError(f'This is {game.name}, another game was asked for')
    base = data / game.folder
    with setup_lock(base):
        previous, install_id = installed(base), uuid.uuid4().hex
        stage, work = base / 'installations' / install_id, base / 'work' / install_id
        work.mkdir(parents=True)
        try:
            stage.mkdir(parents=True)
            convert = convert_skate2 if game.id == 'skate2' else skate1_setup.convert
            catalog = convert(disc_folder(source, work, report, game.id), stage, work, report, game_exe)
            settings = base / 'settings'
            settings.mkdir(exist_ok=True)
            if not (settings / 'default-map.json').is_file():
                atomic_json(settings / 'default-map.json', catalog[0]['path'])
        except BaseException:
            shutil.rmtree(stage, ignore_errors=True)
            raise
        finally:
            shutil.rmtree(work, ignore_errors=True)
        atomic_json(base / 'installation.json', {
            'version': 1, 'game': game.id, 'directory': f'installations/{install_id}', 'source': str(source),
            'pipelines': {'older_games': fingerprint(game.id)}})
        if previous:
            shutil.rmtree(previous[0], ignore_errors=True)
    report(f'{game.name} is ready')
    return stage


def main(arguments=None):
    arguments = sys.argv[1:] if arguments is None else arguments
    if arguments == ['--fingerprint']:
        print(json.dumps({game: fingerprint(game) for game in SUPPORTED}))
        return 0
    parser = argparse.ArgumentParser()
    parser.add_argument('--game', choices=SUPPORTED, help='refuse a disc of another game')
    parser.add_argument('--source', type=Path, required=True)
    parser.add_argument('--base', type=Path, required=True)
    parser.add_argument('--game-exe', type=Path)
    parser.add_argument('--progress-file', type=Path, help='also write progress as JSON lines here (setup_progress.py)')
    parser.add_argument('--no-window', action='store_true', help='accepted for the game: this setup never has a window')
    args = parser.parse_args(arguments)
    report = say = lambda text: print(text, flush=True)
    progress = None
    if args.progress_file:
        progress = report = ProgressWriter(args.progress_file, echo=say)
    try:
        folder = install(args.source, args.base, report, args.game_exe, args.game)
        if progress:
            progress.write('done', warnings=0, report=str(folder))
    except Exception as error:
        args.base.mkdir(parents=True, exist_ok=True)
        log = args.base / 'older-games-error.log'
        log.write_text(traceback.format_exc(), encoding='utf-8')
        say(f'Setup could not finish: {error}. Details: {log}')
        if progress:
            progress.write('error', text=str(error), log=str(log))
        return 2
    finally:
        if progress:
            progress.close()
    return 0


if __name__ == '__main__':
    sys.exit(main())
