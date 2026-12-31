# Installing: the details

[Back to the README](../README.md)

The [guide on the website](https://hailey-ross.github.io/rusty-trucks/start.html) is the easy way. This page is for what goes beyond it.

## With the Skate launcher

1. Grab `skate-launcher.zip` from the **[hails-additions release](https://github.com/Hailey-Ross/rusty-trucks/releases/tag/hails-additions)** and extract it into a folder of its own.
2. Install it: on Windows double-click `INSTALL.bat`, on macOS `INSTALL.command`, and on Linux open a terminal in the folder and type `sh install.sh`. It downloads the Skate launcher for your computer and starts it.
3. Pick a game folder and your Skate 3 ISO, a USB stick you installed the disc to on an Xbox 360, or an extracted folder with `default.xex`. Your first play downloads the newest build and converts your disc once, so give it a little while.
4. After that it keeps itself up to date and saves a session log for every game you play.

## More about the launcher

The launcher ([`tools/steam-launcher`](../tools/steam-launcher/README.md)) is styled after the flip-out screen of a mid-2000s camcorder ([how it's made](hails-additions/41-launcher-camcorder-viewfinder.md#change)). Add it to Steam as a non-Steam game and you can start everything from the couch with a controller. It can also run upstream `main`, open pull requests, the recomp and retail Skate 3 in RPCS3 side by side, which is handy when you want to compare.

## Without the launcher

Rather skip the launcher? On Windows, download `skate3rust-windows-x64.zip` from the same release, extract it and start `PLAY-WITH-LOG.bat`; Linux and macOS have their own packages there. The game doesn't update itself, so download the new ZIP when you want a newer build. The full setup guide is in the [release notes](https://github.com/Hailey-Ross/rusty-trucks/releases/tag/hails-additions).

## With RecompLauncher

Using RecompLauncher? Every package carries a `recomplauncher.json`, so it can install the game, convert your disc and start it for you ([details](hails-additions/50-recomplauncher.md)).

## What you need

You'll need Windows 10 or 11 (64-bit), Linux (64-bit) or macOS (Apple Silicon), a controller (Xbox, PlayStation, Switch or generic) and about 15 GB free. Linux and macOS are new and nobody has played them yet, so I'd love to hear how they go.
