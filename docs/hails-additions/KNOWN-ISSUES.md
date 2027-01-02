# Known issues (hails-additions)

The current known issues of the `hails-additions` branch, kept in step with the rolling
[`hails-additions` release](https://github.com/Hailey-Ross/rusty-trucks/releases/tag/hails-additions) (its notes:
[RELEASE-NOTES.md](RELEASE-NOTES.md)). Fixed items move out of this list into the change's own document.

## Every game

- **Linux and macOS:** not play-tested yet, the Skate launcher on them included; the setup window is Windows-only for
  now.
- **macOS updates can lag behind:** GitHub is short on Apple Silicon build machines, so some macOS builds get canceled before they start. The macOS package then stays on an older build (now the RecompLauncher update, without the settings folder change) until a later build gets a machine. Windows and Linux are not affected.

## skate. and Skate 2

Both are very early.

- **Challenges:** Skate 2's are not tested. Of the first Skate's missions only one or two of each kind have been started, and none won yet,
  nothing is locked yet, and the X Games contests and sponsorships are missing. In S.K.A.T.E. the trick's name stands under
  the message instead of on its own panel, and you copy a trick from your own stance.
- Skate 2's **cars** can drive through people.
- Both were only started from extracted folders on Windows so far, not from a disc image.

## Skate 3

- **NPC skaters:** some spin round at a few line switches; landings, spins and grab releases are not finished, and
  grind balance holds one pose instead of easing.
- **Pedestrians:** a chaser can sometimes stand still on its way to you.
- **Cars** pop in and out instead of fading with distance.
- **Carrying props:** stepping up curbs while dragging is not Skate 3's yet.
- **NPC draw distance** (Guide / F1 / Esc > Opt-Ins) is a quality-of-life option, not retail; higher settings cost
  frame time.
- **Career:** a lesson's demo scene films from a different spot than Skate 3's.
- **Own the lot:** the progress bar is not in yet, and finishing a whole lot is not play-tested yet.
- **Controller rumble:** not play-tested yet; carving, pumping and speed wobble (switched off in Skate 3's own data)
  are not ported.

## Skate 3: missing features

- **Not ported yet:** the short videos that open the replay editor and Hall of Meat the first time, the Object
  Dropper's other popups.
- **Multiplayer:** new systems are built ready for it, no networking yet.
