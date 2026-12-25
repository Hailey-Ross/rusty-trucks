"""The player's settings and saves folder that survives a refresh: `<data>/settings` beside the real installations
folder (doc 08 "Settings folder that survives a refresh"). Same rules as the game's crates/skate-game/src/user_settings.rs:
copy (never move) an installation's `settings` once, through a temporary folder renamed into place; an existing folder
wins and nothing is merged into it."""
import os
import shutil
from pathlib import Path

TEMP_PREFIX = 'settings.migrating-'


def fixed(base):
    return Path(os.path.realpath(Path(base)/'installations')).parent/'settings'


def _remove_temps(parent):
    if parent.is_dir():
        for entry in parent.iterdir():
            if entry.name.startswith(TEMP_PREFIX):
                shutil.rmtree(entry, ignore_errors=True)


def migrate(base, install):
    """'moved' (already there), 'nothing' (no old folder) or the number of files copied; raises OSError with both paths."""
    home = fixed(base)
    legacy = Path(install)/'settings' if install is not None else None
    if home.is_dir():
        _remove_temps(home.parent)
        return 'moved'
    if home.exists():
        raise OSError(f'{home} exists but is not a folder; settings stay in {legacy}')
    if legacy is None or not legacy.is_dir():
        return 'nothing'
    _remove_temps(home.parent)
    temp = home.parent/f'{TEMP_PREFIX}{os.getpid()}'
    try:
        shutil.copytree(legacy, temp, copy_function=shutil.copyfile)
        copied = sum(len(files) for _, _, files in os.walk(temp))
        os.rename(temp, home)
        return copied
    except OSError as e:
        shutil.rmtree(temp, ignore_errors=True)
        if home.is_dir():
            return 'moved'
        raise OSError(f'Could not copy the settings from {legacy} to {home}: {e}') from e


def copy_for_older_builds(base, stage):
    """Older game builds read `installations/<id>/settings`: give the new installation a copy of the current folder."""
    home = fixed(base)
    if home.is_dir():
        shutil.copytree(home, Path(stage)/'settings', dirs_exist_ok=True, copy_function=shutil.copyfile)
