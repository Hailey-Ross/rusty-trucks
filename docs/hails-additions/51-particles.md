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

- Color base C (8232F900) has not been read. `Constants::color_base` defaults to opaque white, which is NOT RETAIL
  YET. The color scale at 820AD264 is a draw matter (step 3).
- Lane order of the vec4 draw (827AD060) has not been checked; the port uses x, y, z, w.
- The initial seed of the global LCG and the emitter's initial next-spawn time (0 in the port) have not been read.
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
- a global particle cap setting for low-end machines.

### NOT RETAIL YET (step 3 choices)

- Blend mode: alpha blending (`AlphaMode::Blend`, unlit, double sided, no depth write). The retail technique
  0xA02D9166 has not been decoded.
- Corner rotation: the camera-space corners are rotated by `Quat::from_euler(XYZ, rx, ry, rz)`. The composition
  order in 82D9AA00 has not been decoded.
- Effect rotation: wheel effects use the identity rotation (world axes) for the spawn velocity. Which transform
  8279A2D0 passes has not been checked.
- Vertex color: used as linear rgba, and the color scale 820AD264 is not applied. Base color C stays white (step 2
  open item).
- Draw order between types: Bevy's transparent sort by entity distance. Each type's entity sits at its first visible
  effect's origin, so the order is not the retail type order 0..14.
- One-shot end: retail's removal of a one-shot land effect has not been found. The port releases it once its
  emission is over (time > `EmissionDuration` > 0) and its count is 0. An effect with `EmissionDuration` 0 stays until
  the 64-per-type cap.
- Freezing during the replay, and the LCG seed 0.
- The EAF8 `local` row is always used (record +152 bit 31). Bit 30, which skips all wheel effects, is not ported
  because its meaning has not been checked.
- Spawning runs at our fixed tick rate. The retail frame rate is open (see step 2).
