"""Put setup's pinned tool archives (extract-xiso, vgmstream-cli) into a release package, so setup never downloads
them (doc 50, RecompLauncher forbids downloads). Usage: bundle_setup_tools.py --platform windows|linux --out <dir>
--licenses <dir>. Setup looks in the package's bundled-tools folder first (install.py `bundled_tools`)."""
from pathlib import Path
import argparse, sys, zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from tools.asset_pipeline import install
from tools.asset_pipeline.audio_export import VGMSTREAM_SHA, VGMSTREAM_URL


def pins(platform):
    if platform == 'windows':
        return {'extract-xiso': (install.XISO_URL, install.XISO_SHA), 'vgmstream-cli': (VGMSTREAM_URL, VGMSTREAM_SHA)}
    return dict(install.PLATFORM_TOOLS[platform])


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--platform', required=True, choices=['windows', 'linux'])
    parser.add_argument('--out', required=True, type=Path)
    parser.add_argument('--licenses', required=True, type=Path)
    args = parser.parse_args()
    args.licenses.mkdir(parents=True, exist_ok=True)
    for name, (url, sha) in pins(args.platform).items():
        archive = install.download(url, sha, args.out, print, bundled=None)
        with zipfile.ZipFile(archive) as z:
            notice = next((n for n in z.namelist() if Path(n).name.upper() in ('LICENSE.TXT', 'LICENSE', 'COPYING')), None)
            text = z.read(notice) if notice else None
        if text is None:
            # vgmstream's Linux archive carries only the program; its license is the same release's COPYING.
            kept = Path(__file__).resolve().parent / 'licenses' / f'{name}.txt'
            if not kept.is_file():
                raise SystemExit(f'{archive.name} has no license file')
            text = kept.read_bytes()
        (args.licenses / f'{name}.txt').write_bytes(text)
        print(f'{name}: {archive.name}')


if __name__ == '__main__':
    main()
