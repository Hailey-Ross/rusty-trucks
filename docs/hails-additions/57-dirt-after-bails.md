# 57: Dirt after bails

## What retail does
A bail leaves dirt on the skater's clothes, skin and face. It builds up while the skater tumbles and fades over almost
three minutes.

- [code] `82DAE230` runs once per update, in a bail and out of one. It folds the 25 bone injury levels (Hall of Meat, doc 42)
  into seven regions; a level higher than the region's last one starts a rise. Bones 0, 1, 14, 15, 18 and 19 leave no dirt.
- [code] `82DACB60` raises a region by 1 per update up to 100 (1.7 s), also after the bail ended. After that it loses the fade
  rate per update, 0 during a bail and `scoring_wipeouts` +0xC00 (`Hash_D6CB5A9288BE7AC1`, 0.01) outside. Below zero the
  region is clean again (about 166 s).
- [research b1242, b1245; not re-read] The character shader gets the highest region, as a byte over 255, for the whole outfit:
  `i_params.y` (cloth, face) and `.z` (skin). Cloth and skin programs blend toward `decal2`, the face toward `decal`, by the
  picture's alpha times that amount, after stamps and tattoos. `cacstamp_shift` (boards, some hats), hair and the plain
  character programs have no dirt.
- [research b1245, b1248] Create-a-Skater starts its session with a clean skater. A fresh tracker starts clean too.
- [research b1245, b1248; partly re-read] The tracker is per skater, with no player-only path found: AI skaters are built with
  the same update mask (1) as the player. Checked: the constructor call with mask 1 and the clear request's read. Not checked:
  the rest of the call chain, and whether every competition mode simulates its riders.

## Ours
| Part | File |
|---|---|
| The seven regions, rise and fade | `crates/skate-core/src/dirt.rs` |
| Fade rate from the disc | `physics/settings.rs` `load_dirt` |
| Fed from the local skater's injuries | `career_stats_host.rs` `track` |
| Amount onto the worn outfit, clean in Create-a-Skater | `crates/skate-game/src/dirt.rs` |
| NPC skaters in created looks: injuries and dirt | `dirt.rs` `track_npcs`, `show_npcs`; `BodyDirt` in `skate-core` |
| Their bail and impacts | `living_world/npc_sim.rs` `bail_impacts` |
| Their own materials | `living_world/npc_outfits.rs` `set_dirt` |
| Blend | `customiser_stamp.wgsl`, `SkinStamp::dirt` |
| Dirt pictures | `tools/asset_pipeline/customiser_lighting.py` (`lighting.dirt` per material) |

The rise and fade count console ticks (60 Hz), so they take the same time at any step rate. An install from before this change
has no dirt pictures and looks as it did; Refresh Game Files adds them.

### NPC skaters
A simulated NPC runs the player's own frame step (`advance_npc_skater` calls `frame::advance`), so its body has the same bail
state and bone impacts. `track_npcs` feeds them to the same injury levels and the same tracker. Only NPCs in a created look
(teammates from a save slot, doc 43) have the materials for it. The dirt belongs to the NPC, not to its body:

- An NPC on its recorded line has no body and cannot bail; its dirt keeps fading there.
- A body that did not step in a tick adds nothing, since it still holds its last contacts.
- The autopilot's NPC steps the player's body, so it gets no dirt of its own.
- A material is written only when the shown amount (1/255 steps) changed.

## Mods
World tuning domain `dirt` (capability `dirt` = 1), for the player and the NPCs. Unset fields keep the disc's value; the first
mod wins per field, and everything goes back when the mod stops.

| Field | Retail | Range | Meaning |
|---|---|---|---|
| `enabled` | true | | false: always clean |
| `rise` | 1 | 0.001 to 10000 | added per 1/60 s after a new injury |
| `full` | 100 | 1 to 10000 | the amount that covers everything |
| `fade` | 0.01 (disc) | 0 to 10000 | lost per 1/60 s outside a bail; 0 = it stays |

```lua
sdk.world.set_tuning("dirt", {rise = 5, fade = 0})
```

## NOT RETAIL YET
- Remote players do not get dirty, and NPC skaters in the pros' own looks do not: which of those materials have a dirt picture
  is not checked.
- What a respawn, a map change or a challenge start does to the dirt is open: no clear was found, none is confirmed absent. The
  player keeps it; a newly spawned NPC starts clean.

## Verification
- `skate-core` `dirt::tests`: rise, no fade in a bail, fade to clean, a rise that ends after the bail, repeat injuries, ignored
  bones, an NPC's body against the player's two steps, a lowered full amount.
- `skate-game` `dirt::tests`, `npc_outfits::tests`: NPC body steps, fading without a body, mod values, material writes.
- World tuning: `dirt_patches_the_disc_values_and_resets_on_disable` and the `skate-mods` validation cases.
- `tools.asset_pipeline.test_customiser_lighting`: which programs have which dirt channel.
- Not seen in game yet.
