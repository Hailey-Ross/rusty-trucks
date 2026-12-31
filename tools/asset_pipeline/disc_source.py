"""Where setup's game comes from: an .iso, an extracted default.xex, or the disc installed to an Xbox 360 USB stick
(docs/hails-additions/60-usb-install-source.md). Kept out of customiser_setup.py and setup_state.py, whose text is part
of a converter version."""
import re
import tempfile
from pathlib import Path

from .stfs import SKATE3_TITLE
from .svod import SvodError, SvodHeader, SvodPackage

# Content\<profile>\<title id>\<content type>: the only folders a search goes down into.
CONTENT_FOLDER = re.compile(r'[0-9A-Fa-f]{8}|[0-9A-Fa-f]{16}')


def _headers(folder, depth=3):
    for item in sorted(folder.iterdir()):
        try:
            if item.is_file():
                header = SvodHeader.read(item)
                if header:
                    yield header
            elif depth and CONTENT_FOLDER.fullmatch(item.name):
                yield from _headers(item, depth - 1)
        except PermissionError:
            continue


def _search(folder):
    content = folder/'Content'
    root = content if content.is_dir() else folder
    headers = list(_headers(root))
    games = [h for h in headers if h.is_skate3_disc]
    if len(games) > 1:
        raise SvodError('Skate 3 is installed here more than once. Pick the file of the one to use: '
                        + ', '.join(str(h.path) for h in games))
    if games:
        return games[0].path
    if (folder/'Xbox360').is_dir():
        raise SvodError('This stick uses the older Xbox 360 storage format (a hidden Xbox360 folder), which setup cannot '
                        'read. Format it to FAT32 on the PC (this erases it), then install the disc to it again.')
    if any(h.title_id == SKATE3_TITLE for h in headers):
        raise SvodError(f'Only Skate 3 add-ons, updates or saves are in {folder}, not the game. '
                        'Install the disc to the stick on the Xbox 360 first.')
    others = sorted({h.name or f'{h.title_id:08X}' for h in headers if h.is_svod})
    if others:
        raise SvodError(f'Skate 3 is not installed in {folder}. Found: ' + ', '.join(others))
    raise SvodError(f'No Skate 3 found in {folder}. Pick the USB stick, its Content folder, an Xbox 360 ISO, or '
                    'default.xex in an extracted game folder.')


def find(selected):
    """The installed game `selected` means (its header file, its .data folder or a part in it, or a folder that holds
    it), or None for an .iso, a .xex or an extracted game folder."""
    selected = Path(selected)
    if selected.suffix.lower() in ('.iso', '.xex') or not selected.exists() or (selected/'default.xex').is_file():
        return None
    if selected.is_file() and selected.parent.suffix.lower() == '.data':
        selected = selected.parent
    if selected.is_dir():
        if selected.suffix.lower() != '.data':
            return SvodPackage(_search(selected))
        header = selected.with_suffix('')
        if not header.is_file():
            raise SvodError(f'The file {header.name} is missing. It belongs beside the folder {selected.name}: '
                            'copy both from the USB stick.')
        selected = header
    header = SvodHeader.read(selected)
    if header and header.title_id == SKATE3_TITLE and not header.is_skate3_disc:
        raise SvodError(f'{selected.name} is a Skate 3 add-on, update or save, not the game.')
    return SvodPackage(selected)


def extract(package, destination, report):
    """Copies every file of the installed disc to `destination`, as extract-xiso does for an .iso."""
    from .setup_progress import counted
    from .xiso import Xiso
    disc = Xiso(package)
    files = disc.files()
    with package.open() as image:
        if any(disc.base + sector*2048 + size > image.size for _, sector, size in files):
            raise SvodError(f'The installed game is incomplete: {package.parts[-1].name} is cut short. '
                            'Copy the folder again, or install the disc to the stick again.')
    total, done, shown = sum(size for _, _, size in files), 0, 0
    for name, _, size in files:
        disc.extract([name], destination)
        done += size
        percent = done*100//max(total, 1)
        if percent >= shown + 5:
            shown = percent
            counted(report, percent, 100, f'Copying your game from the Xbox 360 install: {percent}%')


def install(selected, base, game_exe, report, refresh=False, quick=False):
    """customiser_setup.install for every kind of source. `quick`: a refresh from a disc image first reads only the
    files it checks (iso_refresh.py)."""
    from . import iso_refresh
    package = find(selected)
    if package is None:
        if refresh and quick and Path(selected).suffix.lower() == '.iso':
            return iso_refresh.install(Path(selected), base, game_exe, report)
        from .customiser_setup import install as whole
        return whole(selected, base, game_exe, report, refresh=refresh)
    report(f'Found your installed Skate 3: {package.path}')
    if refresh and quick:
        return iso_refresh.install(package.path, base, game_exe, report, disc=package, whole=_install_package)
    return _install_package(package.path, base, game_exe, report, refresh=refresh)


def _install_package(path, base, game_exe, report, refresh=False):
    from . import install as core
    from .customiser_setup import prepare
    from .setup_state import setup_lock, source_directory
    package = SvodPackage(path)
    base.parent.mkdir(parents=True, exist_ok=True)
    with setup_lock(base), tempfile.TemporaryDirectory(prefix='character-source-', dir=base.parent) as temp:
        source = Path(temp)/'disc'
        report('Copying your game from the Xbox 360 install')
        extract(package, source, report)
        source_directory(source, require_core=not refresh)
        return core._install(package.path, base, game_exe, report, game_root=source, refresh=refresh,
                             finalize=lambda stage: prepare(source, stage/'assets', report))
