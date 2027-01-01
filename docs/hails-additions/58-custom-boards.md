# 58: Custom boards for mods

A mod can change how the local player's skateboard looks and feels while it runs. Mod feature of ours; the game has nothing
like it. The example is `mods/CustomBoardsExample` (off by default).

## Mods
Capability `board` = 1. `sdk.board.set(options)` replaces what this mod set before, `sdk.board.reset()` gives the player's own
board back, `sdk.board.read(key)` asks for the board as shown. Everything is optional; a field left out keeps the player's own.

```lua
sdk.board.set({
  deck = {
    tint = {0.9, 0.9, 1},
    grip = {picture = "art/grip.png"},
    graphic = {picture = "art/logo_sheet.png", columns = 4, rows = 4, frames = 14, fps = 15},
  },
  trucks = {metal = 1, roughness = 0.2},
  wheels = {model = "models/wheels.glb"},
  truck_tightness = 0.3,
})
```

| Field | For | Meaning |
|---|---|---|
| `model` | deck, trucks, wheels | a GLB drawn in place of the part |
| `picture`, `normal` | deck, trucks, wheels | PNGs in the part's own texture layout; normal maps with green up (OpenGL) |
| `tint` | deck, trucks, wheels | `{r, g, b}`, 0 to 1, multiplied with the picture |
| `metal`, `roughness` | deck, trucks, wheels | 0 to 1; either one moves the part from the game's board shading to the engine's |
| `grip`, `graphic`, `edge` | deck | a picture over the top, the bottom or the sides; `columns`, `rows` (1 to 64), `frames`, `fps` (12) make it move |
| `truck_tightness`, `wheel_hardness` | the board | as the player's sliders, clamped to 0 to 1 |

- PNGs: at most 4096 x 4096 pixels and 16 MiB; a sheet must divide into whole pixels. GLBs: at most 64 MiB and 64 meshes.
- `tint` on an area colors its picture. `cut` names a PNG that is white where the picture is cut away, the way griptape is
  cut with a knife: `gap` (a color), `gap_picture` (a picture such as bare wood) or both multiplied show there, and without
  them the deck does. One grit picture and a set of cut masks give every mix of pattern, tape color and gap color. The result is
  worked into one picture when the board is set, so it costs nothing while playing; a moving picture cannot be cut.
- An area picture's see-through pixels show the deck below. A part picture has no transparency.
- A part picture gets one fixed shine (`PICTURE_SHINE`), because the game keeps shine in its pictures' alpha. It also covers the
  player's own logo, and the player's deck color does not tint it.
- With several mods the first to set a field keeps it.
- Wrong options are a Lua error that names the field. A missing or wrong file stops the mod with the same kind of message, as
  for other commands; through `sdk.commands.request` it comes back as the result instead.
- A moving picture runs in real time, also while paused. Changing other fields does not restart it.

### Deck layout
Measured from both deck models in the customization library and by face normals (2026-12-31). u and v as in the GLB, v down.

| Area | u | v | Picture |
|---|---|---|---|
| Grip (faces up) | 0.008 to 0.898 | 0.012 to 0.486 | about 4:1, nose on the right |
| Graphic (faces down) | 0.006 to 0.883 | 0.512 to 0.993 | about 4:1, nose on the left |
| Edge | 0.921 to 0.973 | 0.012 to 0.979 | across: right side, then left side; down: tail to nose |

The numbers are constants in `customiser_stamp.wgsl`; `GRIP_IS_UPPER_HALF` swaps grip and graphic. The stock skater's deck
(`private/skater.glb`) has the same vertex count; its layout was not measured separately.

### Models
Meters, y up, nose toward +z, origin on the ground under the middle of the board. The stock deck spans x +-0.112, y 0.082 to
0.128, z +-0.45; the wheels are 64 mm high. Wheels turn around the game's
wheel bones, so center each one at y 0.0327 and z +0.2428 (front) or -0.2435 (back), and put the axles there too; the stock
wheels sit at x +-0.0975. A few millimeters off and the wheel wobbles around its axle. Export without a rig and without shape keys, with a UV map.

A mesh hangs on the bone its node, or the nearest node above it, is named after: `TRUCK_FRONT`, `TRUCK_BACK`,
`LEFT_WHEELFRONT`, `RIGHT_WHEELFRONT`, `LEFT_WHEELBACK`, `RIGHT_WHEELBACK` or `SKATEBOARD_ROOT` (any case, Blender's `.001`
endings ignored). Anything else moves with the deck. In a wheels model every mesh needs a wheel bone. The model's own materials
are used (color, normal, roughness and glow) under the light of the game's own board, unless `metal` or `roughness` is set; area pictures on a deck model need the layout above.

### The example
`mods/CustomBoardsExample` replaces every part: `deck.glb` with a night sky underneath, trucks, wheels, and a moving logo with
drifting stars (`logo_sheet.png`, 110 frames). The settings in the mod menu, which only choose files in `main.lua`:

| Setting | Choices |
|---|---|
| Deck graphic | Nebula, Deep space, Stardust (skies with the moving logo); Leopard, Camo, Fire, Graffiti, Monster mouth, Terminal, X-ray, Whale and squid |
| Griptape | Black, Gray, White, Red, Orange, Yellow, Green, Teal, Blue, Purple, Pink |
| Griptape cut | None, Lightning, Bricks, Shards, Spiderweb, Cross, Leaf, Slash, Pinstripe, Cracked glass, Corner web, Chain link, Map lines, Chevrons, Checkers, Barbed wire, Torn strips, Crossed slashes, Circuit, Dagger |
| Color in the cuts | Wood or any griptape color |
| Bearings | Standard, Red, Black, Bronze, Purple, Charcoal, Red on black, Blackout, Slime |
| Bolts | Standard, Gold star screws |

In the game:

| ![The underside of the board: a pink and purple sky with a round mountain logo](../images/screenshots/board-nebula.jpg) | ![The underside of the board: a mouth full of long teeth](../images/screenshots/board-monster-mouth.jpg) |
|---|---|
| Deck graphic Nebula, with the moving logo | Deck graphic Monster mouth, gold star screws, Slime bearings |

![Black griptape seen from above, with teal cracks spreading from one point](../images/screenshots/board-grip-cut.jpg)

Black griptape, cut Cracked glass, teal in the cuts.

| ![The board from the side with plain bearings](../images/screenshots/board-standard-bearings.jpg) | ![The board with green griptape and glowing green bearings](../images/screenshots/board-slime-bearings.jpg) |
|---|---|
| Standard bearings, griptape cut Cracked glass | Glowing Slime bearings, green griptape cut Barbed wire |

The [mod kit](64-mod-kit.md) turns a picture into deck art and a GIF into a moving picture, and starts a new mod.

## How it works
- The player's part stays as it is, hidden. A second mesh with its own material is drawn beside it, on the same joints, so the
  outfit code, the saved profile and the look sent to other players are not touched. Stopping removes the second mesh.
- A part is found by the material name its GLB keeps (`Retail_SkateBoard`, `Retail_SkateTruck`, `Retail_SkateWheel`), in the stock
  skater, created skaters and the game's other characters. An imported character without those names keeps its own board.
- A model's mesh is a child of the joint, placed with the stock inverse bind: joint x inverse bind x position is what a skinned
  vertex gets, so no rig is needed.
- The second material is built from the player's own each time that one changes (outfit, color, map lighting).
- Light and the placement fade reach it like any other mesh under the player; the replay moves the same joints.
- The board belongs to the player, so a map change keeps it, unlike most mod state.
- Moving pictures: one texture and a rectangle per area, changed only when the frame changes.
- While the character editor is open the player's own board shows.
- No mod uses it: one check per frame. The skater shader has three more texture slots, filled with a 1 x 1 picture.

| Part | File |
|---|---|
| Options, checks, frames, merging | `crates/skate-mods/src/board.rs` |
| Command, capability, Lua | `crates/skate-mods/src/vm.rs`, `api.lua` |
| Files of a mod, limits | `crates/skate-game/src/modding/board.rs` |
| Drawing, materials, models | `crates/skate-game/src/board_look.rs` |
| Shader | `customiser_stamp.wgsl`, `SkinStamp` in `customiser_material.rs` |
| Tightness and hardness | `customiser.rs` `preferences` |

## Tests
`cargo test -p skate-mods board`, `cargo test -p skate-game board`: options and their messages, clamping, frame order, merging, reset,
file checks, model bones, materials, and a part drawn and given back. `customiser_shader_compiles_offline` covers the shader when
`SKATE_CAC_TEST_BEVY_SOURCES` is set.

## Open
- Seen in the game: the deck, trucks, wheels and bearings, two deck graphics, the griptape cut and the bolts above. Not seen yet: the other
  choices, and the player's own board coming back when the mod is turned off.
- A changed GLB under the same name may need the mod off and on; pictures are read again on every reload.
- Pictures have no mipmaps, so fine detail can shimmer from afar.
- Other players do not see the board.
