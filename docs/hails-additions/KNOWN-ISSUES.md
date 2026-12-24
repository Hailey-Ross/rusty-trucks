# Known issues (hails-additions)

The current known issues of the `hails-additions` branch, kept in step with the rolling
[`hails-additions` release](https://github.com/Hailey-Ross/rusty-trucks/releases/tag/hails-additions) (its notes:
[RELEASE-NOTES.md](RELEASE-NOTES.md)). Fixed items move out of this list into the change's own document.

## Known issues

- **NPC skaters:** some spin round at a few line switches; landings, spins and grab releases are not finished, and
  grind balance holds one pose instead of easing.
- **Pedestrians:** a chaser can sometimes stand still on its way to you.
- **Cars** pop in and out instead of fading with distance.
- **Carrying props:** stepping up curbs while dragging is not Skate 3's yet.
- **NPC draw distance** (Guide / F1 / Esc > Opt-Ins) is a quality-of-life option, not retail; higher settings cost
  frame time.
- **Linux and macOS:** not play-tested yet, the Skate launcher on them included; the setup window is Windows-only for
  now.
- **Career:** a lesson's demo scene films from a different spot than Skate 3's.
- **Own the lot:** the progress bar, one gap goal (an air over a marked object) and finishing a whole lot are not in
  yet; activities with no time of their own in the game files run for 2 minutes until Skate 3's behavior is checked.
- **Team challenges:** the Pick Teammates page is not in yet, so the default teammates ride; the team intro scene
  starts at once, while Skate 3 first plays its intro overview and waits for the riders to load.

## Known missing features

- **Not ported yet:** the short videos that open the replay editor and Hall of Meat the first time, the pros at their
  spots, the Object Dropper editor.
- **Multiplayer for the living world:** built ready for it, no networking yet.
