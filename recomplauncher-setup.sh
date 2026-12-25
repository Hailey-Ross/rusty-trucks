#!/usr/bin/env bash
# Setup step for RecompLauncher (recomplauncher.json "prepare"): converts your Skate 3 disc into data/ without a window.
# Usage: ./recomplauncher-setup.sh --source=<Skate 3 ISO, default.xex or game folder>
set -uo pipefail
cd "$(dirname "$0")"
if [ ! -x bin/skate3rust ]; then
    echo "The game is missing from this folder (bin/skate3rust). Install the complete package again."
    exit 2
fi
if ! python3 -c 'import numpy, PIL' 2>/dev/null; then
    echo "Setup needs Python 3 with numpy and Pillow. Install them (on Arch: pacman -S python-numpy python-pillow), then press Set Up again."
    exit 2
fi
exec python3 tools/recomplauncher_prepare.py --base "$PWD/data" --game-exe "$PWD/bin/skate3rust" "$@"
