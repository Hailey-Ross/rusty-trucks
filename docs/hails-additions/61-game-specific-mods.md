# 61. Every mod is for one game

Status: on `world/challenges` (2026-12-31).

## Problem

A mod names things of the game it was made for: car types, props, challenge ids, sounds, map positions. Skate 2 and the
first skate. are planned next to Skate 3. Without a rule their mods would load into each other: the script starts, asks
for names that are not there, and changes tables it was never meant for.

## The rule

`mod.json` names exactly one game:

```json
{
  "id": "mymods.starter",
  "api": 2,
  "game": "skate3",
  ...
}
```

| `game` | Game |
|---|---|
| `skate` | skate. |
| `skate2` | Skate 2 |
| `skate3` | Skate 3 |

Only Skate 3 runs today. The other two ids are reserved, so a mod for them can already say so and stays off here.

| The mod says | What happens |
|---|---|
| this game | runs |
| another game | stays off. The mod menu says which game it is for |
| nothing | invalid, does not run. The mod menu says it is out of date, the log says what to add |
| an unknown game | invalid, the log lists the ids |

A mod made before this rule needs the one line `"game": "skate3"` and nothing else. Builds from before this rule refuse a
`mod.json` with a `game` line, so a mod with it needs a build that has the rule.

A mod for two games is two mods. They may share an id: each game has its own list and its own saved choices.

## How it works

- `Manager::scan` (`crates/skate-mods/src/lib.rs`) reads the game first, leniently, before the strict manifest. Another
  game's mod may use fields or an API this build does not know, and that is no error here.
- A mod that is not for this game is never read further: no script, no `audio.json`, no models. Every other mod system
  works from the manager's packages, so none of them sees it.
- `Manager::for_game` runs the mods of another game. Saved choices of games other than Skate 3 go in a folder named after
  the game, inside the mod settings folder. Skate 3 keeps its files where they are.
- `sdk.game` holds the id in Lua.
- A running mod whose `mod.json` is changed to another game is stopped like a removed one.

## Files

`crates/skate-mods/src/schema.rs` (`GAMES`, `Target`, `Manifest::game`), `lib.rs`, `vm.rs` (`sdk.game`),
`crates/skate-game/src/modding/menu.rs`, `sdk/skate.lua`, every `mod.json` in `mods/`, `sdk/examples/` and `tools/`.

## Verification

- `mods_stay_in_their_own_game`: this game, another game with the same id, a future manifest, no game, an unknown game,
  saved choices per game, a running mod that changes its game.
- `bundled_mods_name_their_game`: every mod in the repository, the SDK examples and the mod kit's starter.

## Open

- When Skate 2 or skate. is added, the host passes its id to `Manager::for_game`; today it uses the Skate 3 default.
- What a mod of those games can reach (`sdk.world` tables, challenge ids) is decided when their data loads.
