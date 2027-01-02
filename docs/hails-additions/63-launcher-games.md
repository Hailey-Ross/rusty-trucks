# 63. Launcher: a new screen that knows your games

Status: in `hails-additions` (2026-12-31); Skate 2 and skate. start from it since 2027-01-01.

<p align="center"><img src="../images/screenshots/launcher-home.png" alt="The launcher's start screen: Skate 3, ready to play, with a tab for Xbox 360 and a tab for PlayStation 3" width="640"></p>

## Problem

The launcher knew one game, Skate 3 for Xbox 360, and never named it. With skate., Skate 2 and
the PlayStation 3 versions coming, it has to tell the games and consoles apart. Its screen was also crowded: colored
tabs, pills and badges in the style of an older camcorder.

## Change

- **The start screen shows one game at a time**, like a paused recording: its name, whether it is ready, and a tab for each
  console. Left and right change the game, LB and RB (or Tab) change the console.
- **Every other page uses the same plain look**: a list on the left, details on the right, over a blurred picture.
- **Your games** lists what was found for each console. **Add a game** takes a disc image, `default.xex` or `EBOOT.BIN`.
- **START/STOP plays at once** from the start screen and the menu. Before, it only opened the Play page.
- The three Xbox 360 games can be played ([doc 65](65-other-skate-games.md#starting-it)), if the chosen version can run them. The PlayStation 3
  games are listed and say that they can't be played yet.
- The camcorder's body, wear, stickers, buttons and its swing open and shut are unchanged ([doc 41](41-launcher-camcorder-viewfinder.md)).

<p align="center"><img src="../images/screenshots/launcher-menu.png" alt="The menu: a list on the left and details about the selected version on the right" width="420"> <img src="../images/screenshots/launcher-games.png" alt="Your games: Skate 3 is ready, Skate 2 and skate. are found" width="420"></p>

## How a game is recognized

`games.rs` reads a few small parts of a file and never copies or changes it.

| Console | Read from | Matched by |
| --- | --- | --- |
| Xbox 360 | the header of `default.xex`, in a folder or in a disc image (four known partition offsets) | title id: `45410813` skate., `4541087F` Skate 2, `454108E6` Skate 3 |
| PlayStation 3 | `PARAM.SFO`, in a folder or in a disc image; the disc's id if that file cannot be read | title, then id: `BLUS30253` Skate 2, `BLES00760` and `BLUS30464` Skate 3 |

Updates, add-ons and saves carry the game's title too, so only the categories `DG` and `HG` count.

The launcher looks at three places, never at whole drives: the converted game (then it is **ready**), the games added by
hand (`games.json` in the launcher's state folder), and the files and folders next to the disc used for setup.

## Files

- `tools/skate-launcher/src/games.rs`: recognizing, listing and remembering games; the text commands `games` and
  `games-add <path>`.
- `tools/skate-launcher/src/playback.rs`: everything on the screen, laid out in an 878 x 494 space.
- `tools/skate-launcher/src/camcorder.rs`: the body around it. The old screen's drawing code is gone.
- `tools/skate-launcher/src/ui.rs`: the start screen, Your games, and what each button does.
- `tools/skate-launcher/assets/`: the typeface Barlow (SIL Open Font License, `Barlow-OFL.txt`) and three pictures taken in
  Rusty Trucks. The pictures behind skate. and Skate 2 are placeholders from Skate 3's maps.

## Verification

- Unit tests: headers, disc images and `PARAM.SFO` files built in memory, damaged files, the merged list, turning
  through games and consoles, and which page a game opens.
- Real files: skate. and Skate 2 (Xbox 360 folders), Skate 3 (Xbox 360 image; PlayStation 3 folders and image) and Skate 2
  (PlayStation 3 folder) all gave the right game and console.
- `--snapshot <out.png> <screen>` for the start screen, `menu`, `games`, `found`, `ps3`, `versions`, `tools`, `optins`,
  `setup`, `build`, `failed`, `fetching` and `checking`.

## Open

- skate. for PlayStation 3 is matched by its title only; no copy was available to read its id.
- An Xbox 360 game installed to a USB stick is not recognized here yet, though setup accepts one ([doc 60](60-usb-install-source.md)).
- A game that sits one folder deeper than the one looked at is not found; add it by hand.
