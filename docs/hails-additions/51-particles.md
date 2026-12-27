# 51. Particles (Sk8::ParticleSystem)

## Particles: steps 1 and 2 (2026-12-26)

The retail particle system is a port of Sk8::ParticleSystem (attrib class 492A). It does not use the `.lef` (Lion)
files: the executable has no loader for them, so they stay leftover data. This section covers the exporter and the
engine-independent simulation. Drawing, triggers and replacing `water_splash.rs` come later (steps 3 to 5).

### Problem

The engine's only particle effect is the water splash in `crates/skate-game/src/water_splash.rs`. Its constants were
tuned by eye and it has no data or mod hook. Retail has 16 emitter rows (dust, pebbles, grass, leaves, steam, smoke,
water, splash, fluff, camera flash) and trigger tables in the vault. None of that was exported in a readable form.

### Evidence (TU3 addresses)

- Emitter data block (class 492A layout, field names by FNV hash of the name; 6 fields have no known name and are
  named by role): `box_base` 47016E1B, `box_extent` 49C294CB, `color_extent` 70A7C708, `fade_out_pct` 85BEF2EE,
  `fade_in_pct` DBB7EADA, `unused_152` 72E21833.
- LCG 830C7240: `seed = seed * 69069 + 41`, `t = asfloat((seed & 0x7FFFFF) | 0x3F800000) - 1.0`. Each random value
  is `base + t * extent`. A vec3 (82D99DC0) draws z, then y, then x.
- Emitter step 82D9A510: emitter time += dt; every particle updates and dead ones are freed; then at most one spawn,
  only if emitting, `EmissionDuration == 0` or time <= `EmissionDuration`, and time > next spawn. The spawn draws
  position (effect transform * box), velocity (effect rotation * (Velocity + t * var)), spin, color (C + t *
  color_extent), life and size. After a spawn, next spawn = time + 1 / (EmissionRate + t * EmissionRateVariance).
- Particle update 82D9A2D8: age += dt / life; vel -= vel * Drag * 0.01 * dt; pos += vel * dt; rotation += spin * dt;
  size += ScaleGrowthRate * dt; vel.y -= Gravity * dt. Alpha fades in over `fade_in_pct`% of life and out over the
  last `fade_out_pct`%. A particle lives while age < 1 and alpha > 0.
- Constants: 820D71E8 = 0.01 (percent scale for the drag and fades), 8231A844 = 1.0 (wheel speed gate), 82165A10 = 0.0
  (slip gate), 822249B4 = 1.5 (waypoint removal factor), 822F9510..1C = -360, 215, -1850, -2200 (fluff bounds),
  8209975C = 0.5 (quad half size).
- ParticleManager (82D9B640 / 82D9B508 / 82D9C2A8): one list per type, at most 64 effects per type, type 15 creates
  nothing. Manager byte +6904 freezes the whole system: nothing is created, ages or spawns. An effect whose
  controller released it (bit 0x800 clear) is destroyed once its count is 0. Bit 0x400 stops emission.
- World waypoints (82799B00): an effect is created inside `visible_distance` (squared distance) and removed beyond
  `visible_distance^2 * 1.5`.

### Change

- `tools/asset_pipeline/particles.py` (environment group) also writes `assets/private/particles/effects.json` from
  core's converted skatercollections vault (`asset_exports.environment` passes it in):
  - `emitters`: the 16 class 492A rows, every field by readable name, and `id` (the collection name where its hash is
    known, otherwise the hex key);
  - `skater_surfaces`: the EAF8 `default` / `local` / `nonlocal` rows (surface id -> `land`, `slide`, `roll_rear`
    emitter ids), with inheritance applied;
  - `props`: class 854E DMO rows (`land` / `slide`, two unnamed floats kept by hash);
  - `world_locators`: class 913E locator types -> `particleeffect`;
  - `ambient`: class 2ED7, with `fluff` named;
  - `constants`: the executable constants above, as data.

  The module holds no game data. Its name lists only resolve hashes.
- `crates/skate-core/src/particles.rs`: `EmitterDef`, `Constants` (retail defaults), `Lcg`, `Transform`,
  `Particle::update`, `alpha`, `Emitter::step`, `spawn`, `ParticleManager` (per-type lists and cap, stable
  `EffectId`s, `simulate` freeze flag, `set_emitting` / `release`), `waypoint_in_range` / `waypoint_out_of_range`.
  All state is plain data (Clone + PartialEq). For a given seed, the run is deterministic.
- `crates/skate-data/src/particles.rs`: `EffectsFile::parse` (schema 1) reads effects.json into the core types.
  Constants missing from the file fall back to the retail defaults.

### Moddability

Every emitter value and constant is data. Emitters are addressed by stable ids (collection names), so a mod layer can
override a row or a constant by id. The mod-facing API (Lua and content layer) comes with step 5.

### Verification

- Python: `tools/asset_pipeline/test_particles.py` (synthetic vault rows). The exporter was also run, read-only, on the
  desktop's existing `skater-collections.json`. All 16 rows and every field name resolved, and the dustland values
  matched research b1157 (rate 10..13, life 0.3..0.4, size 0.2..0.4 growing 0.8/s, gravity -0.25).
- Rust: unit tests in `crates/skate-core/src/particles/tests.rs` (one per formula) and the parser tests in
  `skate-data`.

### NOT RETAIL YET / open

- Color base C (8232F900): read, (1, 1, 1, 0); see "Retail constants" below.
- Lane order of the vec4 draw (827AD060) has not been checked; the port uses x, y, z, w.
- The LCG seed and the emitter's next-spawn time: read; see "Retail constants" below.
- Released effects follow the literal reading of b1157 D: their emitter steps only while bit 0x800 is set, and they
  are destroyed when the count is 0. A released effect with live particles therefore waits for the draw's
  behind-camera cull to zero its count. Check this against 82D9B508 before the draw step relies on it.
- Waypoint compares use strict `<` (create) and `>` (remove). Their strictness has not been checked.
- The creation gate (`simulate` false skips creation) and the frozen manager still remove released effects whose
  count is 0. When 82D9B508 runs relative to +6904 has not been checked.
- The world locator positions are not in the vault. Class 913E rows hold only locator type -> effect. Where the
  positions come from (the waypoint KD-tree source, 8279AF88) has not been checked.
- `dmoslide` (the water prop's slide ref) has no class 492A row on the disc, so it resolves to no effect.
- DLC vaults are not merged into effects.json yet. Whether DLC adds particle rows has not been checked.
- `MaxParticleCount`, `EmissionRadius` and `unused_152` are exported but not used. Retail reads of them have not been
  found.
- A literal port detail: a particle updated with dt = 0 at age 0 has alpha 0 (or 0 / 0 when `fade_in_pct` is 0), so
  it dies. A dt = 0 frame with simulation on would therefore kill newborn particles. Whether retail ever steps with
  dt = 0 has not been checked.
- The console frame rate behind the one-spawn-per-frame cap has not been checked.

## Particles: step 3, draw and wheel landing dust (2026-12-26)

### Change

- `crates/skate-game/src/particles.rs` (`ParticlesPlugin`, added in `app.rs` next to `WaterSplashPlugin`):
  - Startup: reads `private/particles/effects.json` and one PNG per emitter `texture` from `private/particles/`.
    Missing file = particles off (one info line).
  - `Particles` resource: the defs, constants and the core `ParticleManager`, stepped in `FixedUpdate` after
    `game_audio::skate_events::observe` (particles.rs:29). The step order follows 827991A0: controllers first, then
    the manager update.
  - Draw (`draw`, PostUpdate after transform propagation): for each type 0..14, one mesh entity whose mesh is
    rebuilt each frame. The vertex buffers are reused, and a type with no particles is not touched. Each particle is a
    camera-facing quad with half size = size x `quad_half_size` (0.5), full 0..1 UVs, vertex color = the particle's
    rgba, and the texture of the type's first effect in front of the camera. An effect behind the camera
    (camera forward . (origin - eye) < 0) draws nothing and its count is set to 0 for the frame (82D9AA00).
    Particles are not depth-sorted.
- Wheel landing trigger (b1110 Q2, row 1; 8279A2D0): `WheelTrigger::landings` (particles.rs:71). Each of the 4 wheels
  has the conditioner's landed latch: `skate_audio::player::rolling::Landed`, made public and unchanged (set at a
  touchdown after more than 5 frames in the air). When the latch rises, the wheel's surface id picks the `land` slot
  of the EAF8 `local` row, and that emitter is created at the wheel's position. Inputs are the published audio state
  `Cues.raw.audio` (`wheel_contact`, `wheel_material`, `wheel_position`), built in
  `game_audio/skate_events.rs:632` (contact) and `:749` (material from the wheel lines).
  - Surface id (`WheelTrigger::surface_id`, particles.rs:60): AudioSurfaceMap word +0x2C =
    `player_tuning.surface_table[material][11]` (row 94 for higher materials), read from the audio `Library`
    (particles.rs:235). Material 143 (no contact), and an id that is not in the surface map, both use
    `constants.fallback_surface` = 3. This is retail per b1110 Q2 "Surface id per wheel" ([code] in 8279A2D0), and it
    is now a data value (core `Constants`, `ConstantsRow`, and the exporter's `CONSTANTS`).
  - The land slot has no speed or slip gate in the spec. Those gates (1.0, != 0.0) belong to the slide and rear-roll
    slots, which come later.
- `ParticleManager::simulate` (the +6904 freeze) is false while the instant replay plays. When the menu pause stops the
  fixed tick, the manager does not step, but effects are still drawn.

### How to see it

In free skate, on asphalt or concrete (surface 0: materials 0..4, 7, 52, 53, 64, 65 per b1110), ollie and land: a
short dust puff (`dustland`) comes off each wheel. On grass (material 9, surface 1) you get `grassland`. Wood and
metal (surface 3, `invalid`) show nothing.

### Moddability

Every value comes from effects.json: the emitter rows, the EAF8 surface rows, the constants (including
`fallback_surface`) and the surface ids (the audio `player_tuning.surface_table`, already mod-tunable through the
audio tuning domain). A mod API still needs these:
- an overlay for effects.json, merged by emitter id (define or override a row, rebind a surface's land / slide /
  roll_rear slot, change a constant), reloaded and removed when the mod is disabled;
- a way for Lua to spawn and stop an effect by id at a transform (`ParticleManager::create` / `set_emitting` /
  `release`);
- mod textures per emitter `texture` name;
- a particle cap for low-end machines: done as the Particle Density setting, see
  [Particle density setting (2026-12-26)](#particle-density-setting-2026-12-26).

### NOT RETAIL YET (step 3 choices)

- Blend mode: matches retail (research b1173, 2026-12-26). The ParticleManager setup (recomp `sub_82D9BC38`) stores
  a lionREC effect instance at +0xA6C (`bl 0x82ca6150`, `stw r3,2668(r30)`, main checked); its technique "default"
  (`sub_82CDE0F8`) picks blend entry 19 (table 0x8307DE80 +76, main checked), depth entry 17 and rasterizer 0, and
  every particle type draws with it. Values from the table builder 82CF5A10 [code]: color SRC_ALPHA / INV_SRC_ALPHA /
  ADD, alpha ONE / ONE / ADD, alpha test GREATEREQUAL 1/255, depth test LESSEQUAL with no depth write, cull none. Our
  `AlphaMode::Blend`, unlit, double sided, no depth write is the same look. Left: Bevy blends the target's alpha with
  ONE / ONE_MINUS_SRC_ALPHA (retail ONE / ONE), which matters only if a later pass reads that alpha (not checked).
- Corner rotation: retail's matrix in 82D9AA00 is Rz * Ry * Rx over the camera rows right, up, forward (b1171). The
  same function culls with the dot of its third row and the effect offset, so that row is camera forward [code, main
  read the decompile]; Bevy's camera Z points back, so the port uses Rz(rz) * Ry(-ry) * Rx(-rx) in camera space
  (`corner_spin`, test `corners_follow_the_retail_matrix_with_forward_flipped_to_bevy`). Two of the 16 disc emitters
  spin about x and y, so this changes how they look.
- Effect rotation: wheel effects use the identity rotation (world axes) for the spawn velocity. Which transform
  8279A2D0 passes has not been checked.
- Vertex color: used as linear rgba. The color scale is at 0x820BD264 (not 820AD264), value 255.0: a plain 8-bit
  conversion with no brightness scale and no clamp, packed A, R, G, B (b1171). The port keeps floats.
- Draw order between types: Bevy's transparent sort by entity distance. Each type's entity sits at its first visible
  effect's origin, so the order is not the retail type order 0..14.
- One-shot end: retail's removal of a one-shot land effect has not been found. The port releases it once its
  emission is over (time > `EmissionDuration` > 0) and its count is 0. An effect with `EmissionDuration` 0 stays until
  the 64-per-type cap.
- Freezing during the replay, and the LCG seed 0.
- The EAF8 `local` row is always used (record +152 bit 31). Bit 30, which skips all wheel effects, is not ported
  because its meaning has not been checked.
- Spawning runs at our fixed tick rate. The retail frame rate is open (see step 2).

## Particles: wheel slide and rear-wheel roll (2026-12-26)

The skater controller's two looping wheel slots (research b1108 part F) [code]:
- Rear roll (8279A774): wheels 2 and 3 only, landed latch set, board ground speed (`+208`, signed) > `wheel_speed_gate`
  (1.0, 8231A844): the surface row's `roll_rear` (surface 0: `pebble`; grass: none).
- Slide (8279A8A4): every wheel, latch set, speed over the gate and slip (`+232`) != `wheel_slip_gate` (0.0,
  82165A10): the row's `slide` (`dustslide` / `grassslide`).
- Lifetime: each frame the slot's effect is stopped (bit 0x400), then emits again while its condition holds, follows the
  wheel, is re-created when the surface's effect changes and released when the surface has none.

Change: `particles.rs` `WheelInput` (contact, material, position, ground speed, slip from the audio state) and
`Particles::loops`. Both gates and every effect come from effects.json.
NOT RETAIL YET: an effect whose condition stops holding is stopped but kept (not released) until its surface changes;
retail's removal point for a held looping slot was not traced. The latch is the audio conditioner's
(`skate_audio::player::rolling::Landed`), as for the landing dust.
Verification: `particles` tests `rolling_on_concrete_kicks_pebbles_from_the_rear_wheels_and_slides_dust_from_all`,
`slow_or_no_slip_stops_the_loops_and_a_surface_change_recreates_them`.

## Particles: the under-water splash (2026-12-26)

8279A2D0, before the wheel slots [code, recomp `sub_8279A2D0`]: the skater record's +172 bit 0x20000000 (audio state
`under_water`, +812) set and no splash held: create kind 9 (`li r5,9`, `splash`) at record +0 (the followed point,
audio `com_position`); held: the effect's position follows record +0 every frame; bit clear: released.
Change: `particles.rs` `SkaterInput` (was `WheelInput`) gains `skater` and `under_water`; `Particles::under_water`.
`water_splash.rs` (our footage-based stand-in) no longer spawns the skater's entry plume when effects.json has
`splash`; its board and prop puffs stay (no retail slot for them was found in the skater controller).
NOT RETAIL YET: the effect's orientation. Retail builds it from record +32 (recomp sub_8279A2D0, after the create):
z = normalize(record +32) with its y negated, x = cross(z, the constant vector at 0x82139A20 = (0, 1, 0, 0), world up, b1171), y =
cross(x, z); rows stored at effect +32 / +48 / +64, the position at +80 [code]. Record +32 (SystemReckoning +96) is
not mapped to an engine value yet, so the splash keeps the identity rotation.
Verification: `particles` test `a_splash_follows_the_skater_under_water_and_is_released_when_out`.

## Props: retail shows no prop dust (2026-12-26)

The particle singleton's prop (DMO) list (+8460 count, +8464 array, +8468 byte) is only ever written by its init
82798DA0, with zero (`li r26,0`; recomp `skate3_recomp.35.cpp` 12143 / 12147, checked by main), and only read by
827991A0, which hands it to 8279AB10; that loop is skipped at count 0 [code]. So the `props` rows of effects.json
(`dmodustland`, `dmodustslide`, `small_dmo`, `water`) are data no retail code spawns, and the engine spawns none
either. Not checked: indexed stores with computed offsets and code the recomp did not translate (no sign of either).
The entry layout (for a possible opt-in mod feature: position +0, row key +16, id +24, flags +28; slot A placed once
while the entry is not airborne, slot B following the entry while bit 30 is set) is in research b1161.

## Particles: retail constants (2026-12-26)

Research b1171 (Ghidra dumps and the generated recomp; main checked the seed code and the color scale address).

- Color base C (8232F900) = (1, 1, 1, 0) [data]. Alpha 0: the fade sets alpha on every update
  (`skate-core/src/particles.rs`, the fade step), so it only matters for a particle drawn before its first update.
  `Constants::color_base` now defaults to it.
- LCG seed [code + data]: the ParticleManager constructor loads 82FCA3AC, adds 42 and stores it to 830C7240 and back
  (recomp `sub_82D9BFE8`: `lwz r11,-23636(r10)`, `addi r11,r11,42`, `stw r11,29248(r9)`, main checked). 82FCA3AC
  starts as 0x12345678 [data, b1171 dump], so the first manager's seed is 0x123456A2. `Constants::rng_seed` holds it
  and the game's manager starts from it. Not checked: how many managers retail builds (each adds 42), and whether
  827B2A3C (PresCamera spline shot) and 827B2100 (VisualIndicator) draw from the same stream during play.
- The emitter's time and next-spawn start at [82165A10] = 0.0 (82D9A838) [code]; the port's 0 matches.
- Splash up vector 0x82139A20 = (0, 1, 0, 0) [data].
- Color scale 0x820BD264 = 255.0 [code + data]: the draw multiplies each lane by 255, truncates and packs A, R, G, B
  with no clamp.

### Moddability
`color_base` and `rng_seed` are fields of the `constants` row in `effects.json` (`skate-data` `ConstantsRow`), with
the retail values as defaults; setup does not write them yet, so a mod adds them to override.

### Verification
`skate-data` particles test `parses_rows_and_fills_retail_constant_defaults` checks both defaults; the particle tests
in skate-core and skate-game run with the new values.

### NOT RETAIL YET / open
- None left from b1171: the blend mode matches (b1173) and the corner order is ported (step 3 choices above).

## Particles: mod API, spawn and stop (2026-12-26)

Lua (API 2, capability `particles` = 1):
- `sdk.particles.spawn(key, effect, position)` starts the retail effect whose emitter id is `effect` (an `id` in
  effects.json, e.g. `dustland`) at a world position. The same key with the same effect moves it; another effect
  replaces it. An unknown id or a full type list is an error for the mod.
- `sdk.particles.stop(key)` releases it; its live particles finish.
- Every effect a mod started is released when the mod stops (`particles::clear_owner`, the same three places as the
  other mod state). Keys are per mod.

Files: `skate-mods/src/vm.rs` (`ParticleSpawn` / `ParticleStop`, validation), `skate-mods/src/api.lua`,
`skate-game/src/modding/mod.rs`, `skate-game/src/particles.rs` (`mod_spawn` / `mod_stop` / `mod_clear`).

Verification: `particles` test `mods_start_move_stop_and_lose_their_effects_when_they_stop`.

Still open from the moddability list above: an effects.json overlay merged by emitter id, mod textures per emitter
`texture`. The particle cap is done (next section).

## Particle density setting (2026-12-26)

Not retail. Retail has no particle cap setting and never reads an emitter row's `MaxParticleCount` (research b1108,
`.local/research/b1108-particle-effects.md`; the recomp particle functions have no read of row +184, main checked).
This is our own performance option for slower machines, the Steam Deck first.

What it does: Particle Density has the steps 100% (default), 75%, 50%, 25% and Off.
- 100%: no cap. The same code path as before, so the default is retail behavior (same spawns, same LCG draws).
- 75% / 50% / 25%: an emitter stops spawning while its live count is at or above
  `max(1, round(max_particle_count * density))`. A blocked spawn makes no LCG draw; once a particle dies the
  emitter spawns again at its normal rate.
- Off: no particles spawn. Effects are still created, emit-controlled and released as before, so wheel and
  splash controllers behave the same; they just hold no particles.

Where it lives:
- `skate-core/src/particles.rs`: `Density` (percent, `cap()`), `ParticleManager::density` (default 100%),
  `Emitter::step_capped` (`Emitter::step` is the uncapped call).
- `skate-game/src/graphics_menu.rs`: `GraphicsSettings::particle_density` (saved in `settings/graphics.json`,
  serde default 100, `validated()` keeps only the menu steps), the Graphics row "Particle Density" under
  Performance after Texture Path (row id 61; cycle, reset to default, saved at once, logged in
  `GRAPHICS_SETTINGS`), and `Menu::particle_density()`.
- `skate-game/src/particles.rs`: `tick` copies the menu's value into the manager every fixed step, so a change
  applies live.
- `tools/skate-launcher/src/settings.rs`: the same setting on the Tools > Opt-ins and settings page ("Settings"
  group), written to `graphics.json` field `particle_density`.

Mods: there is no mod path for graphics settings (resolution, render scale, framerate cap and the rest are not
reachable from Lua), so mods cannot read or set Particle Density yet. A mod can still lower an emitter's own
`max_particle_count` or emission rate through `sdk.particles.define`; the density cap uses the row's value.

Tests:
- `skate-core` `particles::tests`: `density_defaults_to_full_and_caps_by_percent_of_the_row`,
  `full_density_matches_the_uncapped_step_and_rng_sequence` (100% against a copy of the old step loop: same
  particles, same LCG seed), `half_density_stops_spawning_at_half_the_max_count`,
  `off_density_spawns_nothing_and_draws_nothing`.
- `skate-game` `particles::tests::density_off_keeps_the_effects_but_spawns_no_particles`;
  `graphics_menu::tests::particle_density_defaults_to_retail_and_keeps_menu_steps_only`, plus the row list tests
  `pages_put_headers_in_front_of_their_groups` and `sections_expose_only_real_rows_and_all_maps`.
- `skate-launcher` `settings::tests::particle_density_defaults_to_retail_and_steps_down`.

