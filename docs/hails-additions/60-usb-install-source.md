# 60. Setup from a disc installed to an Xbox 360 USB stick

Status: on `world/challenges`, in progress (2026-12-31). Tested with packages built by the tests and with real disc data
laid out as a package. **A package made by a real console has not been tested**: none was available.

## Problem

Setup took an `.iso` or `default.xex` from an extracted disc. Both need an extra tool to copy the disc. An Xbox 360 can
copy its own disc: "install to a USB device" writes the whole disc image to a stick. Setup now reads that.

## How a player uses it

1. Format a USB stick to FAT32 on the PC (this erases it), plug it into the Xbox 360 and install the Skate 3 disc to it.
2. Put the stick in the PC and start the game. In the setup window press **Select Xbox 360 USB stick** and pick the
   stick (or its `Content` folder).
3. Setup copies the game files off the stick and converts them, as it does with an ISO. No other tool and no download
   of extract-xiso is needed for this source.

Picking the file itself also works (**Select ISO or default.xex**, file type "File from an Xbox 360 USB stick"):

```text
Content\0000000000000000\454108E6\<type>\<name>          the header file, no extension
Content\0000000000000000\454108E6\<type>\<name>.data\    Data0000, Data0001, ...
```

Both can be copied to the PC first; keep the file and its `.data` folder together. Without the window:
`python tools/setup.py --base data --game-exe <exe> --source <stick, folder or file>`. `SETUP.sh` passes its argument on
to the same option.

The recorded source is the header file. A later refresh reuses it while the stick is plugged in, and otherwise asks.

## Format

| Fact | Source |
| --- | --- |
| Header: magic `CON ` / `LIVE` / `PIRS`; content type at 0x344, title id at 0x360, volume descriptor at 0x379, data file count at 0x39D, descriptor type at 0x3A9 (0 = STFS, 1 = SVOD) | [Free60, STFS](https://free60.org/System-Software/Formats/STFS/) |
| Content types: 0x4000 installed game, 0x7000 Game on Demand | [Free60, STFS](https://free60.org/System-Software/Formats/STFS/) |
| SVOD descriptor: features at 0x18, data block count at 0x19, data block offset at 0x1C (little-endian 24 bit) | [Free60, STFS](https://free60.org/System-Software/Formats/STFS/), [Velocity, StfsDefinitions.cpp](https://github.com/hetelek/Velocity/blob/master/XboxInternals/Stfs/StfsDefinitions.cpp) |
| Feature bit 0x40: enhanced GDF layout | [Xenia Canary, stfs_xbox.h](https://github.com/xenia-canary/xenia-canary/blob/canary_experimental/src/xenia/vfs/devices/stfs_xbox.h) |
| The parts are in `<header name>.data` beside the header | [Velocity, Svod.cpp](https://github.com/hetelek/Velocity/blob/master/XboxInternals/Disc/Svod.cpp) |
| A part: one 0x1000 level 1 hash table, then 0xCB groups of one 0x1000 level 0 table and 0xCC data blocks of 0x1000. A full part is 0xA290000 bytes and holds 0x14388 disc sectors | [Xenia Canary, svod_container_device.cc](https://github.com/xenia-canary/xenia-canary/blob/canary_experimental/src/xenia/vfs/devices/xcontent_devices/svod_container_device.cc) (`BlockToOffset`) |
| Volume descriptor at 0x2000 of the first part with enhanced GDF, else at 0x12000 | [Velocity, Svod.cpp](https://github.com/hetelek/Velocity/blob/master/XboxInternals/Disc/Svod.cpp) |
| Without enhanced GDF it can also be at 0x2000 (Xenia: "multiple files") | Xenia Canary, same file (`SetNormalLayout`) |
| The disc file system itself (volume descriptor, folders) | [Free60, GDFX](https://free60.org/System-Software/Systems/GDFX/) |
| Older USB storage: files inside a hidden `Xbox360` folder that hold a FATX file system | [Free60, USB](https://github.com/Free60Project/wiki/blob/19e55957edbcc8b9b6b3e0c8fbbcbd2a6698672e/USB.md) |

Skate 3's title id is `454108E6` (`tools/asset_pipeline/stfs.py`, `SKATE3_TITLE`).

**Disc sector to stored byte.** Join the data blocks of all parts, hash tables left out. With `S` the disc sector and
`offset` the descriptor's data block offset:

- Enhanced GDF: the first block holds the volume descriptor; sector `S` is at `(S - 2 * offset + 2) * 0x800`.
- The others: sector `S` is at `(S - 2 * offset) * 0x800`.

Velocity and Xenia agree on this. Velocity's address code differs from it at some group borders, and its own comment
calls that function "not perfect"; the reader here follows the block structure instead. No code was copied.

**Credit.** The layout was learned from [Velocity](https://github.com/hetelek/Velocity) (GPL-3.0), Xenia (BSD) and the
Free60 wiki.

## Change

- `tools/asset_pipeline/svod.py` (new): `SvodPackage` checks the header, the title and the parts; `open()` returns the
  parts as one seekable, read-only disc image. The layout the header names is tried first, then the others; one is kept
  only when `default.xex` is found through it and starts with `XEX2`.
- `tools/asset_pipeline/disc_source.py` (new): finds the package from the stick, any folder on the way, the `.data`
  folder or a part; `install()` is what `setup.py` now calls for every source. An `.iso` or `default.xex` goes to the
  same functions as before.
- `tools/asset_pipeline/xiso.py`: takes an object with `open()` as well as a path; `files()` lists the disc.
- `tools/asset_pipeline/iso_refresh.py`: a refresh from a stick also reads only the checked files first.
- `tools/setup.py`: the stick button, the file type and the texts.
- `tools/skate-launcher/src/ui.rs`: the disc picker's file type and hint.

The converters read files from a folder, so the game files are still copied to a temporary folder (6.4 GB, deleted
afterward), as with an ISO. No disc image is written.

Search looks only in `Content` when the picked folder has one, and goes down only into folders named with 8 or 16 hex
digits, so picking a whole drive does not scan it.

## Messages

| Case | Message |
| --- | --- |
| Another game's file | This is a different game: (name) (title ...). Skate 3 is title 454108E6. |
| Stick without Skate 3 | Skate 3 is not installed in ... Found: (names) |
| Only add-ons, updates or saves | Only Skate 3 add-ons, updates or saves are in ..., not the game. |
| No `.data` folder, or no header file | The folder / file ... is missing. It belongs beside ... |
| Missing part | The installed game is incomplete: Data0003 is missing in ... |
| Part cut short | The installed game is incomplete: Data0003 ... (before anything is copied) |
| Older stick format | This stick uses the older Xbox 360 storage format (a hidden Xbox360 folder) ... |
| Installed twice | Skate 3 is installed here more than once. Pick the file of the one to use: ... |

## Converter versions

No player has to redo setup: `versions.fingerprints()`, `customiser_setup.fingerprint()` and `customiser_cache.versions()`
are the same as before the change. The new modules match no pattern in `versions.py`, and `customiser_setup.py`,
`setup_state.py` and `install.py` are untouched.

## Verification

- `python -m unittest tools.asset_pipeline.test_svod`: all three layouts round-trip a small disc, a file across two
  full-size parts, reads at any offset, every message above, and the whole / quick / ISO routes with the conversion
  replaced. The test places sectors with Xenia's formula, not with the reader's own, and fills hash tables with 0xEE.
- Real disc data: the Skate 3 image presented as 38 parts (made in memory, both the enhanced and the 0x12000 layout).
  The list of 103 files is equal; the start and end of every file and all 37 part borders match the image (172 MB
  compared for each layout).

## Open questions

- A package made by a real console: not tested. The layout it uses, its data block offset and whether its data file
  count matches the parts are not checked.
- The advice to use a FAT32 stick, so that the console writes a visible `Content` folder and not the older hidden
  `Xbox360` folder, comes from a search excerpt of
  [ConsoleMods](https://consolemods.org/wiki/Xbox_360:FATXplorer) (dashboard 17349 and later); the page itself could not
  be opened and no console was tried.
- The hash tables are skipped, not checked, so a damaged copy of the right size is not noticed.
- `tools/setup-dev-assets.ps1` (source checkouts on Windows) calls `customiser_setup.install` directly and does not take
  this source yet.
