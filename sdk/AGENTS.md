# Agent guide: physics/graphics mods (API 2)

Use this when asked to make a mod. Deliver a validated package under `mods/` (folder or `.zip`).
Do **not** invent vehicle/wheel/suspension host APIs: assemble those in Lua from primitives.

## Read first

1. `sdk/ENGINE_API.md` and `sdk/GENERAL_API.md`: what the engine offers to mods
2. `sdk/skate.lua`: annotations
3. `sdk/examples/physics-sandbox/`: reference mod
4. Host: `crates/skate-game/src/modding/`, runtime `crates/skate-mods/`, dynamics `crates/skate-dynamics/`

## Workflow

```powershell
cargo run --locked -p skate-mods --example check_mod -- sdk/examples/your-mod
# copy/symlink into mods/
```

Manifest must use `"api": 2` and name the one game the mod is for: `"game": "skate3"` (or `"skate2"`, `"skate"`). A mod without `game` is invalid and does not run (doc 61). In Lua the game is `sdk.game`. Return a callback table from the entry Lua file. Optional `"enabled_by_default": false` keeps a dev / test mod off until the player enables it (or `SKATE3_MODS_ENABLE=<id>[,<id>]` for one run); a saved preference always wins.

## Building blocks

Physics bodies (box/sphere/capsule/convex/`mesh` from named GLB objects), extra
`add_collider` hulls, forces/joints(+motors)/sensors, graphics meshes/overlays,
player attach/detach, camera follow/set, `sdk.assets.objects`, `sdk.input.pad`,
settings/log/timers. No `sdk.vehicle`.
