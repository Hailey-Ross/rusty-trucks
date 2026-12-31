# 59: Custom props for mods

A mod can add its own ramps and props to the Object Dropper's list. The player finds, places, moves, turns, copies, deletes, skates
and grinds them like the game's own. Mod feature of ours; the game has nothing like it.

## Mods
Capability `dropper_props` = 1.

```lua
sdk.dropper.add("wave", {
  name = "Wave",
  model = "models/wave.glb",
  collision = "models/wave_collision.glb",
  surface = "wood",
  scale = 0.9,
  grind_edges = {{{-3, 2.6, -1.99}, {0.5, 2.6, -1.99}, {3, 2.6, -1.99}}},
})
sdk.dropper.remove("wave")
```

| Field | Meaning |
|---|---|
| `name` | shown in the list, 1 to 40 characters |
| `model` | GLB in the mod's folder: meters, y up, the origin on the ground, at most 64 MiB |
| `collision` | GLB with the solid shape, at most 4096 triangles facing outward; absent: the model itself |
| `scale` | 0.25 to 4 (1): sizes the model, the solid shape and the grind edges together |
| `mass` | 0.5 to 20000 kg: a loose prop. Absent: the prop is fixed |
| `fixed` | true: never moves, whatever hits it (not with `mass`); false without `mass`: loose, 50 kg |
| `grind_edges` | up to 32 lines of 2 to 32 points a board can grind |
| `surface` | the sound: `"asphalt"`, `"concrete"` (default), `"wood"`, `"metal"` or an audio tag 0 to 127 |
| `like` | a catalog item whose hit sounds and surface it takes, and its weight when loose |
| `cost` | places in the object budget, 1 to 47 (1) |
| `category` | key of a sub-category in `object-dropper.json`; absent or unknown: Custom props |

- The full name is `<mod id>:<prop id>`; `sdk.world.drop_object` takes it too. Keep ids the same between versions: saved parks use them.
- 64 props per mod, 256 in all.
- Adding an id again replaces the prop, and placed ones change with it.
- The solid shape of a ramp needs no upright face where it meets the ground: even 2 mm stops the wheels like a curb (speed lost, or a
  bail at the edge). Leave that face out and let the slope start a few millimeters under the ground.
- Skaters, loose props and peds meet the solid triangles of a fixed prop, so curved and overhanging ramps work. A loose prop meets
  other props by its box ([27](27-dynamic-props.md)).

## Light

**Problem.** The first run in the city (2026-12-31) showed the ramps almost white in the sun and grainy from a distance. Their
GLB materials went through the engine's general material, which is much brighter than the light the game gives its own
props, and glTF pictures load without smaller sizes (mips).

**Change.** `custom_prop_material.rs` / `.wgsl` give each opaque or alpha-tested GLB material the retail loose prop shader
(`dynamicobject_defaultPS`, doc 27 "D9 port"): the map's sun and exposure, the `m_params` rows from the disc, the moving
shadow map and the shade of buildings. The pictures get their mips on a worker thread. Blended parts keep their glTF material.

| glTF | Use |
|---|---|
| base color, normal map | as in the retail shader |
| roughness | stands in for the retail specular map, which a GLB does not have (ours, not retail) |
| emissive | added on top, for parts that glow (ours, not retail) |
| metallic, occlusion | not used |

## When the mod stops or is missing
- Its rows leave the list, also while the dropper is open. A prop of it in hand is let go first.
- Placed ones are removed, with the copies other mods made of them.
- In a skate.PARK the park remembers where they stood: they come back when the mod runs again, and saving in between keeps them.
  Elsewhere nothing is saved, so they are gone until placed again.
- A saved park whose mod is missing loads without those props. The log says once per prop how many were left out and which mod they
  come from, and the next save still has them.

## Code
`crates/skate-mods/src/dropper.rs` (fields, checks), `crates/skate-game/src/modding/dropper.rs` (files),
`crates/skate-game/src/custom_props.rs` (the props, bodies, models), `object_dropper.rs` (`Catalog::set_custom`, `remove_named`,
`place_again`), `park_save.rs` (`keep_unknown`, `place_unknown`). The list is built when the dropper opens and when a mod adds or
removes a prop.

## Open
- Seen in the city and in the empty skate park: all eight ramps of CustomPropsExample stand flat on the ground and take the light like
  the stock props. Ridden in the empty park: no speed is lost at the edges, the skater goes over the trailer, car and volcano, comes
  back off the billboard, pool corner and wave (2.7 m up from 8 m/s, 4.3 m from 11 m/s, 5 m from 13 m/s), and gets onto the giant skateboard (0.75 m)
  and over the barrier with an ollie. The skater grinds an edge of every one. Not checked yet: slopes and
  the list entry.
- Not sent to other players.
- Models get no fog of their own; far ones stand out a little in hazy maps.
- The missing-mod message is only in the log.
