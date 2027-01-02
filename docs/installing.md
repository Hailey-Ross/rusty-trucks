# Installing: the details

[Back to the README](../README.md)

The [guide on the website](https://hailey-ross.github.io/rusty-trucks/start.html) is the easy way. This page is for what goes beyond it.

## With the Skate launcher

1. Grab `skate-launcher.zip` from the **[hails-additions release](https://github.com/Hailey-Ross/rusty-trucks/releases/tag/hails-additions)** and extract it into a folder of its own.
2. Install it: on Windows double-click `INSTALL.bat`, on macOS `INSTALL.command`, and on Linux open a terminal in the folder and type `sh install.sh`. It downloads the Skate launcher for your computer and starts it.
3. Pick a game folder and your Skate 3 ISO, a USB stick you installed the disc to on an Xbox 360, or an extracted folder with `default.xex`. Your first play downloads the newest build and converts your disc once, so give it a little while.
4. After that it keeps itself up to date and saves a session log for every game you play.

## More about the launcher

The launcher ([`tools/steam-launcher`](../tools/steam-launcher/README.md)) is styled after the flip-out screen of a mid-2000s camcorder ([how it's made](hails-additions/41-launcher-camcorder-viewfinder.md#change)). It starts on your game, with a tab for each console: left and right change the game, LB and RB the console, START/STOP plays and A opens the menu. It also finds the other Skate games on your PC: Skate 2 and skate. for Xbox 360 [can be tried](#skate-2-and-skate), and the PlayStation 3 versions are only listed for now ([more](hails-additions/63-launcher-games.md)).

<p align="center">
  <img src="images/screenshots/launcher-menu.png" alt="The launcher's menu, with the details of the selected version beside it" width="400">
  <img src="images/screenshots/launcher-games.png" alt="Your games: Skate 3 is ready, Skate 2 and skate. were found" width="400">
</p>

Add it to Steam as a non-Steam game and you can start everything from the couch with a controller. It can also run upstream `main`, open pull requests, the recomp and retail Skate 3 in RPCS3 side by side, which is handy when you want to compare.

## Skate 2 and skate.

This is new and very early, so expect rough edges. You need your own Xbox 360 copy of the game, [copied to your PC](https://hailey-ross.github.io/rusty-trucks/disc.html) the same way as Skate 3.

1. In the launcher, press A for the menu, open **Your games** and choose **Add a game**. Pick the game's `default.xex`.
2. Back on the start screen, press left or right until you see the game, then press START/STOP.
3. The first start gets the game ready from your disc. That took about 10 minutes for Skate 2 on my PC. Later starts are much quicker.

A disc image (`.iso`) of these two games hasn't been tried yet, and neither has Linux, Steam Deck or Mac. Skate 3's files, settings and saves are not touched. If you turn mods on, only mods made for that game run.

## Without the launcher

Rather skip the launcher? On Windows, download `skate3rust-windows-x64.zip` from the same release, extract it and start `PLAY-WITH-LOG.bat`; Linux and macOS have their own packages there. The game doesn't update itself, so download the new ZIP when you want a newer build. The full setup guide is in the [release notes](https://github.com/Hailey-Ross/rusty-trucks/releases/tag/hails-additions).

## With RecompLauncher

Using RecompLauncher? Every package carries a `recomplauncher.json`, so it can install the game, convert your disc and start it for you ([details](hails-additions/50-recomplauncher.md)).

## What you need

You'll need Windows 10 or 11 (64-bit), Linux (64-bit) or macOS (Apple Silicon), a controller (Xbox, PlayStation, Switch or generic) and about 15 GB free. Linux and macOS are new and nobody has played them yet, so I'd love to hear how they go.
