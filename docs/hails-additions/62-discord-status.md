# Discord status

While the game runs, the player's Discord profile shows Rusty Trucks as the game being played: what they are doing, the map by its Skate 3 name, a timer since the game started, and two buttons (GitHub, and Download for the releases page; Discord shows them to other people, not on your own profile), and a picture that opens the GitHub page. Not in Skate 3 itself.

## How it works

- `crates/skate-game/src/discord.rs` talks to the Discord app on the same PC through its local pipe (`\\.\pipe\discord-ipc-0` to `9`; a socket on Linux and macOS, also in the Flatpak and Snap folders). Each message is a kind, a length and JSON: a handshake with the application id, then `SET_ACTIVITY`.
- It runs on its own thread, so a slow or missing Discord never holds up a frame. The game only hands it two lines of text, checked once a second.
- Discord closed or started later: it tries again every 15 seconds. The timer keeps the game's own start time.
- Changes are sent at most every 15 seconds, which stays within what Discord accepts.
- Closing the game closes the pipe, and Discord clears the status.
- Nothing else is sent: no account, no save data, no file names.

## Settings

"Discord Status" in the PC overlay (F1), on by default, saved as `discord_status` in `settings/graphics.json`. Off clears the status right away. A muted run (`--mute`) never shows one.

## Mods

`sdk.discord.set_status(details, state)` sets the two lines, 2 to 128 characters each (`sdk.capabilities.discord_status >= 1`). A line left out stays the game's own, and calling it without lines gives both back. They go when the mod stops, and never show while the player has Discord Status off.

## The application

The name after "Playing" and the picture (`rustytrucks`) belong to an application registered with Discord. Its id is public and stands in `discord.rs`; no secret is used.

## Verification

Unit tests in `discord.rs`: the message bytes, the text and buttons, lines Discord would refuse, turning it off, and the waiting times.
