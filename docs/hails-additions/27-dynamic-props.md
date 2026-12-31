# 27. Dynamic props (movable DMOs) from upstream PR #15

Status: cherry-picked onto `world/dynamic-props` (from `world/living-world` 5127ae6), builds and tests green on
Windows in both link configurations; not yet checked in game. Planned to ride with the living world (upstream
#52) as its dynamic-object part; the retail DMO system is planned in a research note (the DMO plan).

## Credit

All prop gameplay here is **laaledesiempre's** work: upstream PR
[#15](https://github.com/SK8-ENGINE/skate-3-rust-engine/pull/15) "[Feature] Dynamic props: collide, grab/drag,
place (retail ObjectMove)" (draft, issue #13). Their 12 commits are cherry-picked with `git cherry-pick -x`, so each
keeps their authorship and records the original hash. #15 is based on their Linux/macOS port (#9); none of #9 is
brought in. The upstream DMO placement exporter (`tools/asset_pipeline/dynamic_props.py`) that #15 extends is
upstream's.

## Problem

Retail districts are full of movable objects (benches, trash bins, dumpsters, ramps, vending machines; 226
placements in DownTown). Upstream main exports their placements but, since `e2b85b6` replaced the renderer, no
longer loads `private/native-props` at all: props are neither drawn nor collidable. #15 makes them live instances
that collide, can be pushed, grabbed, dragged and placed, with layouts saved per map.

## What #15 implements (their phases)

- **Phase 0, live instances:** the exporter writes template geometry once per DMO template and one MOBJ schema 4
  record per placement (schema 3 fields plus a 12-float row-vector affine). Parser and validation in
  `skate-data::skate_map` (`StaticObject.transform`, later `ObjectPhysics`).
- **Phase 1, collision:** each instance's render triangles, baked to world space, form a second `BoardWorld`
  (`skate_world::build_prop_layer`, `GamePhysics::prop_world`), queried beside the map world by board, skeleton
  and wheel queries. Surface tags use the same `audio | physics<<7 | pattern<<12` mapping as the map.
- **Phase 2, rigid bodies** (`physics/prop_dynamics.rs`): TU3 (title update 3) integrator, retail rounded-box mass properties,
  GP pair queries for box vs world / box / skater volumes, a compact impulse pass; moved instances rebake their
  triangle range (`BoardWorld::replace_triangles`, new in skate-core).
- **Phase 3, grab and carry** (`physics/prop_carry.rs`): A on foot toggles grab of the nearest prop
  (#15; since 2026-10-05 a held RB, the retail GrabWorld button, because A is retail sprint, see doc 26 "Props
  pulled toward the player").
- **Phase 4, placement and layouts** (`prop_carry.rs`, `prop_layout.rs`): B while carrying
  enters placement (right stick distance / yaw, DPad height; now releasing RB confirms); poses persist to
  `settings/prop-layouts/<map>.json` and reload on map load. The placeholder HUD diamond (`prop_carry_hud.rs`,
  white = prop in reach, cyan = carrying, yellow = placing) was removed 2026-10-15: retail has no such marker.
- **Later commits:** authored MOBJ physics (density, friction, restitution, damping, sleep flags), Skate 3 style
  drag carry, surface-distance and omnidirectional grab, momentum-style skater push, body-bump speed cap
  (1.2 m/s), retail MovingObject presentation (grab flag, OffBoardPushing 502, MovingObjectNew subtree with the
  MVOBJ_* animations), MovingObjectNew condition leaves, walking from the ObjectMv stick.

Their own design notes (phases 0 to 4) were in `docs/dynamic-props-and-grime.md` on their branch; upstream no
longer tracks `docs/*.md`, so the key points are summarized here.

## Adaptations to current main (our commits and conflict notes)

1. **Renderer (our commit "Props: adapt #15 to main's renderer").** Phase 0's runtime half (the
   `retail_backdrop.rs` loader, `skate_world::spawn_instances` on the material-batched renderer,
   `SceneEntity::spawn_child`) targets code upstream replaced in `e2b85b6`. Re-implemented on the current renderer:
   `skate_world::load_prop_package` (the old loader's render-only checks), `spawn_instances` (one root entity per
   MOBJ record with `PropInstance { id, template, name }` and the record's affine; the template range is merged per
   (render class, slab) in template space with the props package's own `MaterialTable`, shared by every instance of
   that range), `SceneCommands::spawn_with_children` (only the root carries `MapEntity`, children go with it), and
   `PreparedScene::prepare` spawning props for retail districts as before.
2. **Phase 1:** upstream moved the portable collision tests out of `skate_world.rs`; their prop collision test now
   sits at the end of the current test module with its own `material()` helper.
3. **Phase 2:** `BoardWorld::replace_triangles` is kept next to main's water surface queries.
4. **Phases 3 and 4:** main's `solve::advance` wraps `advance_inner` (mod part physics); `grab_rising`, later
   `carry_tick`, is passed through the wrapper. Main's water board drag call before the solve stays.
5. **Old packages (our follow-up commit):** a props package written before MOBJ schema 4 has no placements; the
   loader now says so ("re-run setup (maps)") instead of silently drawing nothing. A test covers the instance spawn
   (two placements of one template: one mesh, two placed roots, children sharing it, only roots marked).

No other changes to their code.

## Setup impact

`tools/asset_pipeline/dynamic_props.py` and `map_writer.py` change, so the **`maps` and `environment` setup
fingerprints change**: existing installs re-run those two groups once (the customizer and other groups are not
affected). Until then the old props package has no placements and the game logs the hint above; nothing else
changes.

## Verification (2026-10-05)

- Builds: dev (`cargo build -p skate-game --bin skate3rust --release --locked`) and release / CI static
  (`+crt-static`, `--no-default-features`, `--target x86_64-pc-windows-msvc`).
- skate-game: 422 pass (incl. the new instance spawn test), 1 known failure `pipelines_accept_valid_group_outputs_when_fingerprint_changes`.
  skate-core 622 pass, 2 known failures. skate-data `--lib --tests` green. skate-mods green except the Skyline
  GLB test (gitignored model). Python: 177 setup tests OK (2 skipped).
- Not yet: in-game checks (see open questions); `--validate-maps` needs installed assets and a refreshed setup.

## Grabbing spins the player; dragging does not work (2026-10-05)

**Problem.** The user reported that when grabbing objects the player spun and could not drag them around as
they should. Video `2026-10-05 11-43-41.mp4`: 0:06 to 0:11.5 the skater holds a shopping cart (HUD
diamond cyan), bent over it in the MovingObjectNew pose, and skater and cart circle round each other on the spot
while the camera swings round; 0:43 to 1:14 the same with a bin.

**Root cause [code].** In state 502 (OffBoardPushing) with a held prop, `biped_ground::update` rotated the carried
OB_ObjectMv stick by the skater's current ground frame into a world direction and fed it to the walking
controller (`ground_input::calculate`). That controller only walks forward and turns toward its stick
(TurnVsStickAngle). A stick that is not straight ahead therefore always sits at the same angle from the facing:
the skater turns, the target turns with them, and the turn never ends. Pulling back asks for a 180 degree turn
every tick. #15's prop follow kept the prop on a world bearing, so the prop slid round the turning skater.

**Retail [code][data].** The object-move inputs come from 8259C4B0, called by Fill825999F0 with the current
RawControllerInput (raw left stick X/Y, right stick X):
- angle a = atan2(x, -y) wrapped to (-pi, pi], curve key |a| / pi (constant 822F8610 = 1/pi);
- OB_ObjectMvX = x * curve 1A1A7AC37A72DF87, OB_ObjectMvZ = y * curve 05BA8B52C23B3481 (inputlistener,
  PointNegGraphData8; X gain is 1 everywhere, Z dips to about 0.54 on diagonals);
- OB_ObjectMvRot = clamp(right X + sign(a) * curve 9ADFC2E222938C1E (16 points) * s, -1, 1) (clamp constants
  8216DEE0 = -1, 8231A844 = 1). Every Y value of 9ADFC2E222938C1E is 0, so the left stick never turns the
  skater and object; only the right stick does. The scale s (caller f21) is not resolved; it only multiplies
  that zero curve.
The stock MovingObjectNew graph picks MVOBJ push / pull / left / right clips from the OB_ObjectMv angle.
Retail's physics state 502 (string `PhysState_OffBoardPushing`, 0x82080660) is not decoded, so how far retail
moves the pair per second (likely the MVOBJ clips' root motion) is not known.

**Change.**
- `skate-core` `produce_object_move` ports 8259C4B0 with the three shipped curves (`ObjectMoveCurves`, loaded by
  `PhysicsSettings` from the inputlistener collection) and publishes OB_ObjectMvRot from the right stick (was 0).
- `biped_ground::update` (502 with a held prop): the walking stick stays idle (no turn toward the stick). The
  pair's planar velocity comes from `prop_carry::object_move_motion` (left stick, skater frame: push, pull, side
  step) through the controller's velocity override, so contacts and obstacle rejection still apply; the pair
  turns only by OB_ObjectMvRot.
- `PropCarry::follow`: the prop keeps its grab offset fixed in the carrier's frame (pulled in to 0.9 m) and turns
  at the carrier's yaw rate (`PropDynamics::set_yaw_rate`), so it stays in front of the skater while turning.
- Speeds are engine values until state 502 is decoded: push 1.4 m/s, pull 1.0 m/s, side 0.8 m/s, turn 1.6 rad/s
  (`CarryLocomotion`). Mods: `sdk.world.set_tuning('carry', {push_speed, pull_speed, side_speed, turn_rate})`
  next to `grab_bit`, `placement_bit`, `grab_range`; mod disable restores the defaults. All values are per tick
  and deterministic (no wall clock, no randomness), ready for a later network authority.

**Files.** `crates/skate-core/src/input/offboard_intentions.rs` (+ tests), `crates/skate-game/src/physics/`
`biped_ground.rs`, `prop_carry.rs`, `prop_dynamics.rs` (set_yaw_rate, tests), `settings.rs`,
`offboard/settings.rs`, `animation_phase.rs`; `crates/skate-game/src/modding/world_tuning.rs`,
`crates/skate-mods/src/world_tuning.rs`, `crates/skate-mods/src/api.lua`, `sdk/skate.lua`, `sdk/GENERAL_API.md`.

**Verification.**
- `move_object_left_stick_never_turns_the_pair`: 16 left-stick directions for 240 ticks each, yaw rate exactly 0
  and travel on a straight line in the stick's direction; right stick turn bounded by `turn_rate`.
- `dragged_prop_follows_a_straight_push`: 180 ticks of a straight push, the prop stays within 5 cm of the push line
  and 0.9 m ahead.
- `turning_carrier_swings_the_held_prop_with_it`: a 90 degree turn leaves the prop in front (bearing 90 +/- 10
  degrees); #15's world-bearing follow kept the prop at its old bearing (0 degrees).
- `object_move_maps_left_stick_and_right_stick_rotation`, `object_move_z_gain_follows_the_stick_angle_curve`
  (skate-core), `carry_move_object_speeds_set_and_reset` (Lua path and reset) and the skate-mods carry validation.
- `cargo test --locked -p skate-game --bin skate3rust`: 482 pass, 1 known failure
  (`pipelines_accept_valid_group_outputs_when_fingerprint_changes`). The asset-backed
  `raw_x_offboard_jump_connects_input_ground_launch_air_and_landing` passes with the stock data (loads the new
  curves; on-foot walking unchanged).
- Not yet checked in game: hold RB next to the cart or a bin, push, pull, side step with the left stick, turn with
  the right stick.

**Open.** Decode state 502 (PhysState_OffBoardPushing) and the MVOBJ clip root motion to replace the engine
speeds; the prop's retail grip point (hands on the handle) and whether heavy DMOs move slower.

## D9 research: the props' retail shader (2026-10-07; ported 2026-10-08, see D9 port below)

**Problem.** Props look flat next to retail: the recomp shows dents, corrosion and grime highlights on dumpsters and
trash bins that ours lack (user's comparison video, 2026-10-07). Our log says why: "40 of 40 world materials use an
unsupported shader family and render as family 1: dynamicobject.alphatest 2, dynamicobject.default 38". The
converter (`tools/asset_pipeline/retail_material.py` `_retail_shader_family`) has no entry for `dynamicobject.*`, so
it stores family 0 and `MaterialTable::build` (`retail_render.rs`) falls back to family 1. The fallback has no
lightmap for props (`lightmap_uv` is zero in `prop_dynamics.rs`) and its normal / detail / specular reads stay off.

**What the prop materials carry [data].** Read from the converted `native-props/*.skate` material definitions (114
unique prop materials over BlackBoxPark, DownTown, Industrial, MaloofMoneyCup, University):
- Bindings `diffuse`, `normal`, `specular`, `detail` (+ `transparent` for `alphatest`), parameter
  `detailNormalUVScale` (3 or 8 mostly; 4, 5, 10, 12, 15 a few).
- 95 of 114 have their own normal map, all 114 their own specular map. The `detail` slot is a tiled detail NORMAL
  map: `default_normal` (flat) on 100, `detail_normal_corroded` on 12, `detail_normal_grain` and
  `detail_normal_pitted` on one each. So the "dents" are mostly the per-object normal maps plus specular, with the
  corroded / pitted detail normals on some objects.

**What the retail shader does [code, shader microcode].** `shaders_final.big` holds `dynamicobject_defaultPS` /
`defaultVS` plus `simplePS` / `simpleVS`, `skateparkPS`, `foregroundPS`, `highlightPS`, `ghostPS`,
`ghostSkateparkPS`, `heatmapPS`, `shadowPS`. `dynamicobject_defaultPS` (2428 bytes, ps_3_0) read with
`eb_big_extract.py` + `xenos_disasm.py`:
- Samplers `i_diffuse`, `i_normal`, `i_detail`, `i_specular`; constants `g_vLightDir`, `g_vViewPos`,
  `g_envattributes`, `m_params`, `g_CSMSelfBias`, `CSM_Mat_Row0..2`, `WorldShadow_MatRow`; textures
  `shadowAtlasDepth`, `shadowWorld`. VS: `g_matVP`, `i_detailNormalUVScale`, `i_partArray`, `g_FogColour`, `g_FogK1`.
- Same lighting model as our ported `environment.default` (family 1 in `retail_world.wgsl`): the same literals
  (tangent weights 0.58 / 0.62 / 0.39, scale 2.3956, specular color 2.1 / 1.8 / 1.5, power 10 + 290 x spec.g),
  detail normal added as `normal.xy*2 + detail.xy*2 - 2`, output `sqrt` (gamma 2). Differences: no lightmap (light
  comes from `g_vLightDir` / `g_envattributes` constants instead), and two 4-tap shadow lookups: the cascaded shadow
  map (`CSM_Mat_*`, `shadowAtlasDepth`) and a world shadow map (`WorldShadow_MatRow`, `shadowWorld`, 256 texel
  steps), so a prop in a building's shade is darkened like the world.
- `i_partArray` in the VS: props are drawn as parts with per-part transforms (check how our converter merges them).

**Plan for D9 (retail port, no approximation).**
1. Converter: classify `dynamicobject.default` / `.alphatest` (and the other variants if any map uses them) as their
   own family; keep the bindings and `detailNormalUVScale`.
2. Renderer: a `dynamicobject` branch that reuses family 1's normal / detail / specular code, with lighting from the
   retail constants instead of the lightmap. Open: where the CPU fills `g_envattributes` and `m_params` (find the
   parameter handles by name like fix18 did for the ped colors), and how `shadowWorld` is built (static world shadow
   atlas) versus our layer-28 dynamic shadow map (also see the bridge car shadow item: the world casts nothing there).
3. `highlightPS` is likely the Move Object highlight and `ghostPS` the placement ghost: check against the object
   move state when D6 / placement work starts.
4. Moddability: the family and its parameters stay data (per material), so a mod prop with the same bindings gets
   the same look; mod graphics keep their own path.
5. Tests: a converter test that the 114 materials classify as `dynamicobject`, a shader test like the existing
   `retail_shader_tests.rs` ones; the user compares against the recomp in game.

## D9 port: dynamicobject_defaultPS as family 15 (2026-10-08)

**Problem.** See "D9 research" above: props rendered as family 1 with no lightmap (the absent lightmap reads as
white), so every face was evenly lit and the normal maps only moved the small kd term. Retail lights props with the
sun, so the relief of the per-object normal maps, the corroded / pitted detail normals and the specular maps reads as
dents and grime, and faces turned from the sun drop close to black (recomp video 2026-10-07: the dumpster side in
its own shade is very dark, the lit edge bright).

**Retail evidence.**
- [code, shader microcode] `dynamicobject_defaultPS.fpo` (2428 bytes) and `dynamicobject_defaultVS.vpo` (1140
  bytes) from `shaders_final.big`. Constant table (D3D CTAB at 0x94 in the PS): c0..c2 `CSM_Mat_Row0`, c3
  `CSM_Mat_Row1`, c4 `CSM_Mat_Row2`, c5..c7 `WorldShadow_MatRow`, c8 `g_CSMSelfBias`, c9 `g_vLightDir`, c10
  `g_vViewPos`, c11..c13 `g_envattributes`, c14..c15 `m_params`; samplers s0 `shadowAtlasDepth`, s1 `shadowWorld`,
  s3 `i_detail`, s4 `i_diffuse`, s5 `i_specular`, s6 `i_normal`. VS: c0..c3 `g_matVP`, c4 `g_vViewPos`, c5
  `g_FogK1`, c6 `g_FogColour`, c7 `i_detailNormalUVScale`, c8 onward `i_partArray`.
- [code] Instruction numbers are ALU slots of the PS. 10..14: detail fetched at uv x `detailNormalUVScale` (passed by
  the VS in interpolator 6). 20..24: raw normal = (2 n.xy + 2 detail.xy - 2, 2 n.z - 1); 25..28 normalized (vnd);
  29..34: world normal from the interpolated frame. 35..37: N.L with c9 and the step N.L >= 0. 58..60, 72..81: signs
  of the light in the unperturbed tangent frame times (0.58, 0.62). 86..88, 96: kd = (vnd . (0.58 sx, 0.62 sy,
  0.39)) x 2.3956 (same literals as `environment.default`).
- [code] Shadow: 53..56 four CSM (cascaded shadow map) depth taps at texel offsets (+-1, +-1), 66, 70..82 depth compare and bilinear
  weights; 49..52 four `shadowWorld` taps, 65, 67, 69..82 the same for the world map; 84..85
  S = min(step(N.L) x csm, max(world, `g_CSMSelfBias.w`)).
- [code] Light: 57, 64, 68, 88: a counter light, saturate(N . (-L.x, L.y, -L.z)) x `m_params[1].w`; 92..95, 97:
  light = saturate(N.L) x S + counter + `m_params[1].rgb`; color = kd x light x diffuse^2 (diffuse squared at 34..36).
- [code] Specular: 61..63, 70, 81, 83 view direction in the tangent frame; 89..91 the pseudo light (0.58 sx, 0.62 sy,
  0.39) reflected about vnd; 66, 71, 92..95 power 10 + 290 x specular.g; 96, 98..100 x (2.1, 1.8, 1.5) x S x
  specular.r. Unlike `environment.default` (world-space light (-0.14, 0.5, 0.9) times lightmap.g) this one is
  tangent-space and shadowed.
- [code] 98, 101: the result is scaled by `m_params[0].y` x the VS fog alpha (1 + `g_FogColour.w` x f), 102 adds the
  fog color, 103..112 the retail tone curve with `g_envattributes[2].x` and `sqrt`, identical to the tail of
  `defaultenvironment_defaultPS` (70..79), so the engine's tone pass covers it as for the world. c11 and c12 are not
  read.
- [data] `m_params` is authored in the attribulator class `material_dynamicobject` (keys `default` and `alphatest`,
  no parent): row 0 (0.4, 1.0, 0, 0), row 1 (0.04, 0.04, 0.04, 0.0). So the ambient is 0.04 and the counter light is
  off in retail.
- [code] There is no `dynamicobject_alphatestPS`: alpha-tested props use the same pixel shader with the alpha test.
- [code] `shadowWorld` is drawn at runtime by `WorldShadow_defaultVS/PS` ("World Shadow generation",
  "DrawWorldShadowCasterInstances", doc 26 car-shadow section). `g_CSMSelfBias` is set by the engine; its value was
  not traced (the name exists only inside the shader objects; `material_envattributes` at 0x821A0390 is the
  attribulator class behind `g_envattributes`).
- Disassembly notes for the next reader: the scalar ops take operand a from swizzle slot 3 and b from slot 0
  (checked on the bilinear lerps 70/71 and 79/80), scalar ops with an empty write mask still set the previous-scalar
  register (27, 83, 89, 99), and fetch source swizzles are absolute, not relative.

**Change.**
- Converter: `_retail_shader_family` classifies `dynamicobject.*` as family 15; `render_parameters.py` exports the
  `material_dynamicobject` `m_params` rows as `dynamicobject.default` / `dynamicobject.alphatest` into
  `private/render-parameters.json` (other rows unchanged, checked against the stock collections).
- Renderer: `Definition::parse` upgrades packages that stored 0 for `dynamicobject.*` (no map re-export needed);
  `supported()` accepts family 15 only when both `m_params` rows are present, otherwise the existing family 1
  fallback and log line stay (no invented constants). The rows land in `WorldParams.water[0..1]` like the other
  families' `m_params`. `retail_world.wgsl` has a `fam==15u` branch with the expressions above; `g_vLightDir` is the
  authored sun direction (`sun_direction`, as for the character); the CSM is the engine's dynamic shadow map read
  with the same caster light as the world receivers (`fetch_directional_shadow`, flags & 5), gated by
  `frame_state.shadow.w`. Normal maps are now sampled for family 15. The world shadow floor (0.05, 0.09, 0.13) is a
  lightmapped-receiver rule and is not applied: dynamicobject has its own `max(world, g_CSMSelfBias.w)` term.
- Other families: only the normal-map sampling condition gained `|| fam == 15u` and the fog multiplier a new
  `fam == 15u` line; no other family's expressions changed.

**Moddability.** The family and both `m_params` rows are data per material shader (setup data in
`private/render-parameters.json`, read at map load); a mod prop with the same shader name and bindings gets the same
look. There is no mod content layer for world / prop materials yet. Entry point to add: a mod-supplied overlay over
the `MaterialTuning` rows (keyed by shader name) and per-material texture overrides applied in `MaterialTable::build`
before page packing, with the stock rows restored when the mod is disabled.

**Files.** `tools/asset_pipeline/retail_material.py`, `tools/asset_pipeline/render_parameters.py`,
`tools/asset_pipeline/test_environment.py`, `crates/skate-game/src/retail_render.rs` (`DYNAMIC_OBJECT_FAMILY`,
parse upgrade, `supported`, tests), `crates/skate-game/src/retail_world.wgsl`.

**Verification.**
- Python: `test_props_classify_as_their_own_family`, `test_dynamicobject_m_params_are_exported_per_variant`; the
  existing environment, map writer and versions tests pass.
- Rust: `dynamic_object_materials_take_their_own_family`, `dynamic_object_needs_the_retail_m_params_rows`,
  `dynamic_object_request_carries_m_params_and_detail_scale`, `dynamic_object_branch_reads_its_data_not_literals`;
  shader validation (`retail_shader_tests.rs`) and the world shadow floor tests pass unchanged.
- To playtest (needs a setup refresh first so `render-parameters.json` has the two rows; the log line "40 of 40 world
  materials use an unsupported shader family" must be gone): the dumpsters and trash bins in DownTown (recomp video
  2026-10-07, 0 to 58 s). Expect sun-facing sides lit with visible dents and corrosion from the normal / detail maps,
  sides away from the sun much darker (ambient 0.04), specular glints on metal, the player's shadow on props.

## D9b: the props' world shadow and props as shadow casters (2026-11-14, ask 670)

**Problem.** Props in a building's or bridge's shade were lit as if in full sun, so they stood out bright (user,
2026-11-14: "some props are bright and stand out"). Props also cast into no shadow map.

**Retail evidence (research b1022).** `shadowWorld` is not a static map: a 512 x 512 depth target (RenderMan+0xE94,
created in 0x827F7CA8; the CSM atlas is 1536 x 512) redrawn every frame by `guess_ScenePipeMain_Render` 0x827F82F8
from a sun-aligned view (SceneRenderPipe RenderMan+0x19940, `WorldShadow_defaultVS/PS`, depth only) [code]. Its
window is `rendering/cascade_shadowmap` field 0x7CF59B3581056A13 = 28.8 (50 in `csm_park_edit`) [code + data].
`g_CSMSelfBias` is written each tick by 0x827FFFB0 into RenderMan+0x34650 (`addis r27,r28,3; addi r27,r27,18000`;
.w = field 0x02064C6BA5928870 = 0.06, .xyz = 0x025E617C7D1937D0 = (0.0025, 0.005, 0.012)) [code, recomp asm checked;
data checked in the exported collections]. Which instance types draw into the map, its exact center and depth bias
are still open.

**Retail evidence, the view (research b1023, 2026-11-15).** The map is a height map, not a sun depth map [code, recomp
asm checked]:
- Center: BuildFrustum 0x827FB200: camera position + camera forward x E x offset; offset (field 0x0FB8D6F785615EBE)
  is (0, 0, 0), so the box is centered on the camera.
- Box: orthographic, half-width E = 28.8 (1/E from 0x8231A844), so 57.6 m square, 0.1125 m per texel. Basis
  D = -light direction, F = D x up, U = D x F.
- Snap: clip x/y translation x 256, floor (0x82F4DE80), x 1/256 (constants 0x822F8A44 / 0x822F8A48), in BuildFrustum
  and again in ComputeViewBlock 0x827FB608.
- Depth: ComputeViewBlock replaces the depth column so depth = (f - y_world) / (f - n). BuildCullList 0x827FCD28 takes
  n / f from the culled casters' Y range, padded by 15% of it (0x820994B4 = 0.15), stored to pipe+0x4EC0 / +0x4EC4.
- Casters: only the world presentation manager 0x82790FA0 adds the world shadow pipe (offset 0x19940 occurs at 7
  code sites), so world sections only; props and characters do not draw into it.
- Receiver: 2x2 bilinear compare on the 512 grid, lit when stored >= depth, no receiver bias.

**Change.**
- Setup: `render_parameters.py` exports `rendering.cascade_shadowmap` ([self bias xyz, floor], [window]).
- Engine: `PropWorldShadow` (retail_render.rs) from those rows, written to the new frame row `prop_world_shadow`
  (x floor, y window, w on); without the rows the term stays lit (no invented constants). Log `PROP_WORLD_SHADOW`.
- Shader (`fam==15u`): `shade = min(step(N.L) * csm, max(world, 0.06))` as retail. The world term (2026-11-15, ask
  671) reads a dedicated world shadow map: a light (`WorldShadowLight`, layer 26 = the world sections, tagged
  `WorldShadowCaster`) whose `ShadowMapOverride` (vendor patch, `vendor/README.md` "Per-light shadow map override")
  draws retail's 512 grid with retail's view from `world_shadow_view` (camera-centered box, texel snap, height depth
  padded 15%, reverse depth so the highest caster stays). Hardware 2x2 compare, lit outside the box. The frame row is
  now x floor, y map texels (512), w on. Before 2026-11-15 the term read the all-caster sun map within a view-depth
  window, so props and characters shaded other props.
- Prop parts join render layer 28, so props cast into the dynamic shadow map (the CSM term) and onto the baked world.
- Mods: `sdk.world.set_tuning('shadows', {prop_floor, prop_window})`; disabling the mod restores the disc's values.
- Debug: `SKATE_DEBUG_PROP_SHADOW=1` draws props green where the world term is lit, red where shaded.

**Verification.** Python `test_prop_world_shadow_values_come_from_cascade_shadowmap`; Rust
`prop_world_shadow_takes_mod_values_and_restores_the_disc` and the skate-mods patch validation; render / shader tests
pass. Desktop debug capture (DownTown Aletown): the rails read the map (green, their shaded undersides red). A prop in
a building's shade was not on screen at the five teleport spots checked; that case waits for play.
2026-11-15 (the dedicated 512 height map): Rust `world_shadow_view_is_retails_camera_centered_height_map`, the
light-setup test and the three shader validation tests pass (skate-game 1101 passed, 0 failed). Desktop debug captures
(DownTown Aletown, Core Plaza; settings restored and hash-checked): no render errors, the Aletown rails in open sun read
lit, their undersides no longer shaded by props; a prop in a building's shade still waits for play.

**Open questions.**
- After b1023: the basis signs (only flip u/v), the exact tap offsets, whether the skybox casts, a raster depth bias
  in the caster pass, the park-edit gate (R+0x34786 skips the pass; what props read then), sampling outside the box
  (ours: lit).
- The retail CSM is a 4-tap atlas (three cascades in 1/6 atlas columns); ours uses Bevy's cascade lookup, as for the
  world receivers.
- The `transparent` binding of `dynamicobject.alphatest` is not read by the shader; the alpha test uses the diffuse
  alpha (as before). Check the 2 alpha-tested materials in game.
- Changing `retail_material.py` marks the maps setup step stale, so the next refresh also re-exports maps; the load
  time upgrade means that re-export is not required for this change.

## D9c: the sun's cascade splits (2026-12-29)

**Problem.** The sun's shadow map (characters, props and mod graphics) used Bevy's default 4 cascades over 10 / 100 m,
values with no retail source (rendering parity audit b1118, row 2).

**Evidence.** `rendering/cascade_shadowmap` holds three far splits: 0x3DA30A653B340F2E = 1.8, 0x43068E047BC3FEDF =
7.2, 0x519DAFE05B687030 = 28.8 m, a x4 series the override branch also writes (v, 4v, 16v) [code + data, research
`menus-m6/trick-guide-csm-fields.md` section 2]. Retail picks `cascade_shadowmap` in play (`csm_park_edit` in the
park editor, `csm_trickguide` in the Trick Guide; 0x82800014..0x8280009C).

**Change.** The setup exports the three splits as `render-parameters.json` `rendering.cascade_splits`
(`render_parameters.py`, needs a Refresh Game Files); `retail_render::cascade_bounds` reads them (positive,
increasing) and `retail_character::spawn_shadow_sources` gives the sun exactly those bounds. Without the row the old
defaults stay, with a warning. A content override of the row sets any series (a mod may add a cascade).

**Verification.** `test_environment` (the export), `retail_render::tests::cascade_bounds_come_from_the_split_row`,
`retail_character::tests::the_sun_uses_the_retail_cascade_bounds`.

**NOT RETAIL YET.** The park editor and Trick Guide records are not switched in. Retail's cascades are camera-centered
boxes with these values as half-widths (827FBDC8 passes them to 827FB200), and the character shader takes the smallest
box that holds the pixel (|x| and |y| below 0.99) without a blend; ours are Bevy's view-depth slices with its default
overlap. Not seen in game yet. The per-cascade self bias is D9d.

## D9d: the sun's self-shadow bias per cascade (2026-12-30)

**Problem.** Bevy has one depth bias per light (0.02 m toward the light, plus a normal bias of 1.8 texels) for every
cascade of the sun map. Retail has one bias per cascade.

**Retail evidence** (TU3 recomp for the code; credit: skate3recomp, rexglue / Xenia based static recompilation):
- [shader] `defaultcharacter_defaultPS`: c31 is `g_CSMSelfBias` (constant table). Three predicated branches, one per
  cascade, compute `reference = depth - bias` with bias .x for the first tile of the atlas (near), .y for the second,
  .z for the third (far) (slots 49 / 46 / 43, negate bit set), saturate it (slot 63), and light a texel when
  `stored >= reference` (slot 71). No normal bias. The depth comes from one row for all cascades (`CSM_Mat_Row2`).
  `vehicle_defaultPS` and `vehicle_glass_defaultPS` list the same cascade rows and bias (their code was not decoded).
- [code] 827FFFB0 fills it from Vector3 field 0x025E617C7D1937D0 of `rendering/cascade_shadowmap`.
- [code] The unit: 827FC4D0 builds each cascade's draw matrix with 827FB608, whose depth is the world height,
  `(f - y) / (f - n)`, the same as the props' world shadow map (D9b). 827F82F8 copies that matrix to `CSM_Mat_Row*`.
  `f` / `n` = the middle height of one flagged entity's box (list at [0x83083C38]; which entity is not checked) +- 0.5 x
  field 0xAED1DC9295489604, so the range is that field. With the record's Bool 0xFAABDFDD8BC4A547 set, `n` / `f` are
  0x6B114AB816CAE7E0 / 0xF4754B764F978624 directly; without a flagged entity (827FC368), the casters' heights padded by
  5% (0x82165A00), then by the same half field.
- [data] Bias (0.0025, 0.005, 0.012), range 12.0 m, Bool 0: heights of 0.03 / 0.06 / 0.144 m. `csm_park_edit` has
  the same range and no bias field of its own.

**Change.** A receiver is lit when it lies at most `bias x range` in height below the caster on its sun ray. Moving it
toward the light by `height / to_light.y` is the same test on our map, so `retail_render::SunSelfBias` holds the
heights and `advance_sun_self_bias` puts them on the sun as `CascadeDepthBias` (a vendored bevy_pbr patch, see
`vendor/README.md`) with the normal bias at 0. Characters, peds and cars read the sun map, and so do mod graphics with
Bevy's own materials. The bias is in the export already; the range needs row 2 lane y of `rendering.cascade_shadowmap`.
Without it (older exports) the bias stays as before.

**Verification.** `retail_render::tests`: `sun_self_bias_is_the_disc_fraction_of_the_light_depth_range`,
`only_the_sun_takes_the_self_bias_and_gets_the_engine_bias_back`, `the_shadow_lookup_reads_the_bias_of_its_cascade`.
In game: the `SUN_SELF_BIAS` log line.

**NOT RETAIL YET.** Props and the baked world read the single-cascade receiver map and keep its 0.002 m bias. The range
without a flagged entity (it then follows the casters' heights) and retail's clamp to the height range are not
ported. Whether retail's caster pass sets a raster depth bias is not checked. Not seen in game yet.

## Contact material blocks, held and free (2026-10-08)

**Problem.** The held prop's `{0.03, 0.02}` block was ported as "replace the combined contact friction with 0.03"
(doc 26, Move Object item 3), labeled NOT RETAIL YET because its reader was not found. The free block was the
authored MOBJ material, the upright / tipped choice retail makes was missing, and prop-vs-prop pairs combined the
authored materials only.

**Retail evidence** (TU3 recomp, re-read 2026-10-08; credit: skate3recomp, rexglue / Xenia based static
recompilation, for the readable PPC):
- 82C53EF8, on the tick the commanded bit changes: DMO+4465 bit 0x02 set -> f1 = 0.03 (0x8208EA80), f2 = 0.02
  (0x821E9580); else bits 0x10 and 0x08 both set -> DMO data (DMO+4380 -> +4) +316 / +324; else +320 / +328. Then
  82C550A8.
- 82C550A8 stores f1, f2 and DMO data +272 to the physics component +48 / +52 / +56 and points every body's +80
  (96-byte body records) at that block.
- 82DC3A68, 82DC4158, 82DC4588 (collision-object builders) copy body +80 words 0 / 4 / 8 to the collision object
  +116 / +120 / +124 (+212..+220 relative to the 82DC3A68 base).
- aaCollision 8277A508 calls 82763078(out, CO_a +116, CO_b +116): out+0 = max (static friction), out+4 = max
  (dynamic friction), out+8 = min (restitution). This is skate-core `combine_contact_materials`.
- 82C54B00: DMO+4465 bit 0x08 = (current transform row 1 y > 0.65, 0x820BB0EC) AND (the passed pose's row 1 y >
  0.65). DMO+4465 bit 0x10 comes from DMO data byte +312 bit 0 (ctor 82C51E28, from the parity review).
- The ground side the game already uses for prop contacts is `PhysicsSettings::floor_material` = {0, 0, 1}
  (agCollision 8277C5D8 context 83034F34 / 38 / 3C), so the max / max / min combine keeps the prop's own block.

**Change.** `MoveCommandRules::body_material` builds the body's own block before the combine: commanded = {held
pair (retail 0.03, 0.02), type restitution}; free = the type's free pair, or its upright pair while the type flag is
set and the body's up axis y > `upright_cos` (0.65). `contact_material` is now only
`combine_contact_materials(body block, other side)`; prop-vs-prop pairs combine both bodies' blocks. The path that
replaced the combined friction is deleted. Pure function of the commanded bit, the template and the up axis
(deterministic, no clock).

Moddability: `carry` gains `upright_cos` and per template `material_free_upright`, `upright_pair`, `restitution`
next to `material_held` / `material_free` / `commanded_material`; validated (pairs finite and non-negative,
`upright_cos` in -1..1, restitution finite and non-negative), read back by `world_tuning:carry`, reset on mod disable
(`carry_move_command_rules_set_and_reset`).

In game the effect is small: against the {0, 0, 1} floor the held prop's dynamic friction goes from 0.03 to 0.02
(retail's second float); a held prop touching another prop now gets max(0.03, the other prop's friction) instead of
a flat 0.03.

**NOT RETAIL YET (updated 2026-10-08, see "Per-type DMO data" below).** The per-type values are now retail data.
Still open: the second upright condition (the passed pose in 82C54B00) is not modeled; we test the current pose
only. A prop whose type data is missing (setup older than the type map) keeps the authored MOBJ material.

### Per-type DMO data (2026-10-08)

**Problem.** The restitution, upright flag and free friction pairs of every prop type were stand-ins (authored MOBJ
friction 0.55 for both, restitution 0.05, flag off), marked NOT RETAIL YET above; record+272 per type was off.

**Root cause / retail source.**
- [code] The DMO constructor 82C51E28 looks the type up through the manager at 0x830854B0 (vtable slot 2, key =
  create params +24) and stores result +204 at DMO+4380; DMO+4380 -> +4 is the type's data block. It reads data
  +312 bit 0 into DMO+4465 bit 0x10 and data +237 into DMO+4466 bit 0x80; 82C4A130 reads data +208 as a 64-bit id.
- [data] That block is the layout of the type's vault record of class `livingworld_dynamicobject_characteristics`
  (skaterschema layout size 352). The schema's field offsets match every read: +208 `Priority` (16-byte ref, the
  id 82C4A130 loads), +237 bool, +272 float (restitution, default 0.5), +312 bool (upright flag), +316 / +324
  floats (upright pair, default 0 / 0), +320 / +328 floats (default pair, default 0.8 / 0.6), +308 `LinearDrag`,
  +336 `AngularDrag`.
- [data] Which record a prop type uses: the template record (RX2 EB000D, 160 bytes, in the `worlddmo.big` model
  assets) holds the template id at +104, the vault class's `default` collection id at +112 and the record key at
  +120. All 136 templates on the disc resolve (0 missing); 40 DownTown, 28 Industrial and 42 University templates
  are placed.
- [code] 82C4B960 sets the Move Object record +272 (stored by 82585F58) to 0 when data +312 is clear, else 1 or 2
  (data +236 set / clear): record+272 non-zero is the same flag as the upright pair.

Values (examples, from the disc): `default` / benches / bins: restitution 0.5, pair 0.8 / 0.6, flag off;
`dumpster_wheeled` 0.3, upright pair 0.2 / 0.1, default pair 0.6 / 0.5, flag on; `shopping_cart_wheeled` 0.5,
upright 0.2 / 0.175, default 0.35 / 0.25, flag on; `basketball` 0.85, 0.85 / 0.8; `us_mailbox` 0.2, 0.7 / 0.6;
`dt_ballstainlesssteel` 0.15, 0.8 / 0.3. Only the two wheeled types carry the upright flag.

**Change.**
- Setup (`tools/asset_pipeline/dynamic_props.py`): the DMO catalog keeps each template's record key
  (`characteristics_key`, EB000D +120) and the props export writes `types` {template id -> record key} into
  `private/native-props/<map>.json`. Only the key is exported; the values stay in the installation's stock vault.
- Engine: `skate_world::load_dmo_types` resolves each key in `private/stock/skater-collections.json`
  (`prop_dynamics::dmo_type_blocks`, parents included) at map load and `PropDynamics::set_type_data` attaches
  `DmoType {key, blocks}` to every body by its template id. The body's free block, upright pair, restitution and
  record+272 come from it; the held pair stays the retail constant {0.03, 0.02}. Log `SKATE_PROP_TYPES: <map>
  types=N props_with_type_data=M/T`; HELD_PROP gains `type=<record name>`.
- Mods: `set_tuning('carry', {by_template = {...}})` entries are keyed by the MOBJ template name or by the type's
  record name (e.g. `dt_garbagebin`); the template name entry wins; each field overrides the retail value, unset
  fields keep it; mod disable restores the retail values (the rules reset, the type data stays on the body).
- Multiplayer: the type data is a pure function of the installation's data and the template id (stable keys,
  plain values); no runtime state.

**Files.** `tools/asset_pipeline/dynamic_props.py`, `tools/asset_pipeline/test_dynamic_props.py`,
`crates/skate-game/src/physics/prop_dynamics.rs`, `crates/skate-game/src/skate_world.rs`,
`crates/skate-mods/src/world_tuning.rs` (docs), `sdk/skate.lua` (docs).

**Verification.**
- Pipeline: `test_characteristics_key_is_the_record_at_120`; `test_every_disc_dmo_type_has_vault_type_data`
  (`SKATE3_DISC`, `SKATE3_ASSET_ROOT`): every disc template has a record with all six fields. 8 / 8 pass.
- skate-game: `dmo_type_blocks_read_the_characteristics_record_with_parents`,
  `retail_type_data_is_the_default_and_mods_override_it` (type data drives the upright pair and record+272; a
  record-name mod entry overrides one field, a template-name entry wins, reset restores retail); full bin 579 pass,
  1 known (`setup::pipelines_accept_valid_group_outputs_when_fingerprint_changes`).
- Asset-backed (`--ignored`): `installed_map_props_resolve_retail_type_data` passes on DownTown (40), Industrial
  (28) and University (42) with a type map built from the disc; `downtown_dragged_props_rest_on_the_floor` passes
  with and without the type data (all six props rest at gap 0.000 and sleep).
- Not run: in game. The installed assets need setup group `maps` re-run to get the type map; until then props
  keep the authored material.

**Open questions.**
- `LinearDrag` (+308) / `AngularDrag` (+336): wired, see "Per-type drag" below. Mass +304, maximum velocities
  +292 / +296 and the inertia scale / offset vectors +16 / +32 (same reader, 82C4E568): wired, see "Per-type mass,
  inertia and velocity caps" below. +228 / +232 are not read.
- Data +237 (DMO+4466 bit 0x80) and +236 (record+272 = 1 vs 2) meanings are not decoded; record+272 is used as a
  flag (any non-zero doubles the target speed, 82D45318). +236 also selects one of two stacked vectors in
  82C54BF0 (at 82C54DA4) and is read by 827A3FD8 (a caller outside the DMO block); what it means is still open.

### Per-type drag (2026-10-08)

**Problem.** Prop bodies used the authored MOBJ damping (0.05 linear / 0.15 angular per second in the project
defaults), labeled NOT RETAIL YET, although the type record carries `LinearDrag` and `AngularDrag`.

**Retail mechanism.**
- [code] 82C4E568 (called twice by the DMO physics component builder 82C4DA40, once per body build, guarded by a
  -1 / -2 "set once" word) reads the type block through component +208 and writes the body's `rw::physics::Inertia`
  (component +88 -> +0 -> +16): +16 = 1 / data +304 (inverse mass), +24 = data +292 and +28 = data +296 (maximum
  linear / angular velocity), +32 = data +308 (`LinearDrag`), +36 = data +336 (`AngularDrag`), then the box inertia
  from the AABB half extents x data +16 + data +32 (82C47FC8). The same function copies the default friction pair
  (data +320 / +328) and restitution (+272) into the material block. The values are stored as they are: no
  multiply by the simulation frequency (unlike the deck's `DeckAngularDrag` x 60 and the ragdoll's
  `AngularDrag` x 60).
- [code] None of the DMO functions that load the type block (the 13 readers of DMO+4380, incl. the commanded /
  free switch 82C53EF8 / 82C54BF0 -> 82C550A8) write Inertia +32 / +36; the switch swaps only the friction block
  (a full write scan of the image was not done). Held, thrown and free props use the same drag; a sleeping
  prop is not integrated at all.
- [code] The integrator RigidBody::DynamicUpdate 82AE6590 (already ported, `dynamic_update_packed`) rebuilds the
  velocity from the step displacement: `v = (v dt) x max(frequency - drag, 0)`, so `v *= 1 - drag dt` per fixed
  step, drag in 1/s, clamped so 60 or more stops the body. The DMO simulation steps at the fixed 60 Hz
  (dt 0x3C888889); ours runs the prop step in FixedUpdate with the same `RetailSimulationStep`, so render fps does
  not change it and the per-second unit is retail's own normalization.
- [data] Values (stock vault, parents included): most types 0 / 0; `lw_props` and its children (bottles, cans,
  bags, phones, papers) 0.1 / 0.35 (purse 0.5, popcan 0.4, taser_gun 0 / 0.35); `garbagebag` 0 / 0.5; barrels and
  spools (`metal_keg`, `oildrum`, `cable_spool`) 0 / 0.25; `pylon` 0 / 0.2, `drum_pylon` 0.4 / 0.35;
  `concrete_pipe` 0.5 / 0.5; `pj_garbagebin` 0.2 / 0.2; several bins 0 / 0.5..0.6; balls 0 / 0.107..0.15.

**Change.** `PropMaterialBlocks` gains `linear_drag` / `angular_drag` (`dmo_type_blocks` reads `LinearDrag` /
`AngularDrag`); `PropDynamics::body_inertia` gives the integrator the body's mass properties with the type drag, a
mod's `carry.by_template` drag over it (field-wise, by MOBJ template name or type record name, reset on mod
disable), else the authored damping (only props without type data). Pure function of type data, mod rules and
template id. Mod fields `linear_drag` / `angular_drag` (finite, >= 0) in skate-mods `CarryMaterialPatch`,
`sdk/skate.lua` and `api.lua`.

**Files.** `crates/skate-game/src/physics/prop_dynamics.rs`, `crates/skate-game/src/modding/world_tuning.rs`,
`crates/skate-game/src/skate_world.rs` (asset test), `crates/skate-mods/src/world_tuning.rs`,
`crates/skate-mods/src/api.lua`, `sdk/skate.lua`.

**Verification.** `type_drag_is_the_body_drag_and_mods_override_it` (type drag reaches the Inertia, one integrator
step scales v and w by (60 - drag) / 60, mod override per field, reset), `dmo_type_blocks_read_the_characteristics_record_with_parents`
(drag inherits per field), `carry_move_command_rules_set_and_reset` (mod `angular_drag`). skate-game 580 pass, 1
known failure (setup fingerprint); skate-mods unit tests pass (the asset-gated `skyline_physics` test needs the
Skyline package). `downtown_dragged_props_rest_on_the_floor` (assets) passes; the installed assets have no type map
yet (setup group `maps` not re-run), so it ran with the authored fallback and `installed_map_props_resolve_retail_type_data`
stops at "type map". Not run in game.
- Move Object grab splines (DMO physics assembly definition +136) are a separate structure, not this record; not
  ported.

**Verification.** Tests assert the retail math, not measured output: `commanded_block_switches_with_the_command_and_zero_commands_wake`
(held block {0.03, 0.02, type restitution}; combine against a low side keeps the block, against the 0.8 / 0.6
side takes the max; block restored when commands stop; per template overrides), `free_block_follows_the_upright_test`
(flag off ignores the pose; flag on: upright pair above 0.65, default pair at exactly 0.65 and below; held ignores
the pose; threshold as data; bit-identical repeat), `carry_move_command_rules_set_and_reset`, skate-mods
`valid_patch` cases.

The prop test fixture's static world used a 0.8 / 0.6 / 0 material, not the game's floor. With the combine in
place that made a held prop's friction 0.6 and six Move Object tests failed (push speed 1.83 vs retail math 2.95 m/s,
yaw rate 0.001 vs 1.97 rad/s, a straight push tipping the cube to up_y 0.984, the bin falling 43.7 m). The fixture
world now uses the game's floor material {0, 0, 1}; no assert was changed. Under it two tests fail, with the old code
as well as the new one (old code measured by putting the baseline file back with the same fixture):

| Test | Old code, 0.8 / 0.6 floor | Old code, game floor | New code, game floor |
|---|---|---|---|
| `dragged_props_rest_on_the_floor_after_release` | pass (bench -0.025, bin -0.043, vending -0.078, rail -0.053 m) | FAIL: bench sinks 37.1 m (bin -0.040, vending -0.078, rail -0.053) | FAIL: vending -0.082 m (limit -0.08; bench -0.024, bin -0.045, rail -0.049) |
| `placement_adjust_confirm_and_sleep` | pass | FAIL: placed prop never sleeps | FAIL: placed prop never sleeps |
| `downtown_dragged_props_rest_on_the_floor` (ignored, assets) | FAIL: 5 props sank | FAIL: same 5 props | FAIL: same 5 props |

Causes measured so far (new code, floor variants): the placement failure needs both the prop's own restitution
(0.05) and its own friction (0.55) to survive the combine: floor {0, 0, 1} fails, {0, 0, 0} and {0.8, 0.6, 1}
pass. After release the placed box
settles into a rocking contact cycle at y 0.428 with v.y about -0.8 m/s after every step and kinetic energy about
0.6, above our rest snap's 0.49 (0.7 m/s), so it never snaps or sleeps in 300 steps. The vending machine's 8 cm
overlap is the known solver gap (parity review item 5: our single impulse pass with shared impulses, 40 %
positional correction and the 5 cm per tick cap versus retail's 25-iteration row solver 82AE27D0); it moves between
-0.078 and -0.082 m with the floor material and is not changed by the block. The 37 m bench sink with the old code
is most likely the same solver gap (inference, not traced): a box whose center passes the one-sided floor face is
pushed further down; it is sensitive to small changes (gone with the 0.02 dynamic friction). Neither is a
small retail fix: the retail answers are the row solver (item 5) and the retail sleep rule (item 4, no rest snap).
The game uses this floor material and the same prop step, so the in-game builds up to 1e61fe0 most likely show the
same behavior (placed props can keep rocking without sleeping; a dragged prop can sink); not checked in a game
run.

### Per-type mass, inertia and velocity caps (2026-10-08)

**Problem.** Prop bodies took their mass from the authored MOBJ density x box volume, their inertia from that box,
and had no velocity caps (NOT RETAIL YET), although the same reader that sets the type drag fills the whole
`rw::physics::Inertia` from the type record.

**Retail mechanism.**
- [code] 82C4E568 (DMO physics component, run once per body build by 82C4DA40 for single-part assemblies): with
  r30 = Inertia (component +88 -> +0 -> +16) and the type block at component +208:
  - if any lane of the current inverse tensor is +inf (0x82FB4D70) it is first reset to (1, 1, 1) by 82AE6A00;
  - 82C4E448 writes the body's center-of-mass frame from data +48 (negated translation, see open items);
  - Inertia +16 = 1.0 / data +304 (`fdivs`, inverse mass); +32 / +36 = data +308 / +336 (drag, section above);
    +24 = data +292 (maximum linear velocity), +28 = data +296 (maximum angular velocity); friction pair +320 /
    +328 and restitution +272 into the material block;
  - box: `h = 0.5 (aabb_max - aabb_min) * data[+16] + data[+32]` per lane (`vmaddfp`, fused), the AABB being the
    component's +48 / +64 vectors (filled in 82C4DA40 from the physics assembly definition's bounds, definition
    +128); if not all of h.x, h.y, h.z are > 0 (the 0x830BDB40 permute mask, set to 00 04 08 08 by 82F83450, ANDs
    the three lane results) h = (1000, 1000, 1000) (0x82256FE8);
  - 82C47FC8(Inertia, h): `k = (1/3) / inverse mass` (0x822F87B8 = 1/3), inverse tensor = reciprocal (vrefp plus two
    Newton steps) of `k (h.y^2 + h.z^2, h.x^2 + h.z^2, h.x^2 + h.y^2)` (the 0x822FB890 permute plus `vrlimi`), and
    Inertia +20 = 1 / the smallest inverse moment (ordered compares, as in ComputeMassProperties).
  So h is the half extent of the box (a solid box of half extents h has I = m/3 (h.y^2 + h.z^2)); the type scales
  the AABB by +16 (default 1.2) and adds +32.
- [code] The caps are applied by the integrator RigidBody::DynamicUpdate 82AE6590 after the drag: angular velocity
  `|w|^2 > (Inertia +28)^2` -> `w *= sqrt(cap^2 / |w|^2)` (vrsqrtefp plus two Newton steps), then linear velocity the
  same with Inertia +24; the capped squared speeds also feed the sleep energy. This is already ported
  (`dynamic_update_packed`, `cap`), so wiring the values is enough; the fixed 60 Hz step keeps it fps-independent.
- [data] Schema layout (skaterschema class `livingworld_dynamicobject_characteristics`, layout 352): +16
  `Hash_F4D1C84C36A854AC` and +32 `Hash_D3CDE380DBB3ADC0` (Vector3), +48 `Hash_D266C6ACE12C4C87` (Vector3), +292
  `Hash_4890392C91829954`, +296 `Hash_BAA01E2BA1237455`, +304 `Hash_E5778CDD4576D890` (floats). Default record:
  mass 100, caps 100 / 100, scale 1.2, offset 0. Across the 230 records: mass 100 (71), 300 (17), 200 (15), 150
  (14), 125 (11), 20, 10, 15, 50, 4, 0.5 ...; caps 100 / 100 on 222 records, 10000 on 5, a few 10..150; scale 1.2
  on 224; offset 0 on 218 (a few lift y by 0.2 or 0.5); +48 non-zero on 76 records (y -0.1 .. -1.5).

**Change.** skate-core `mass::dmo_body_inertia(half_extents, DmoBodyData)` is the 82C4E568 / 82C47FC8 fill (pure,
deterministic). `PropMaterialBlocks` gains `mass`, `maximum_linear_velocity`, `maximum_angular_velocity`,
`inertia_scale`, `inertia_offset`, read by `dmo_type_blocks` (parents included). `PropDynamics::body_inertia`
builds the Inertia from the type data and a mod's `carry.by_template` fields over it; fields neither sets keep the
authored values (a mod mass on a prop without type data uses the class default scale 1.2 / offset 0). The result
is stored per body (`refresh_inertia`, with the world inverse inertia) whenever the type data or the mod rules
change, so contacts, carry and the integrator all use the same mass; mod disable restores retail via
`MoveCommandRules::default()`. The box is the body's authored AABB (`authored_half_extents`), so a mod
`collision_box` override does not change the mass properties. Mod fields (skate-mods `CarryMaterialPatch`):
`mass` (> 0), `maximum_linear_velocity` / `maximum_angular_velocity` (>= 0), `inertia_scale` / `inertia_offset`
({x, y, z}, finite); `sdk/skate.lua`, `api.lua` and the read-back list them. Multiplayer: a pure function of the
type record, the mod rules and the authored box, applied on every peer the same way.

**Files.** `crates/skate-core/src/physics/mass.rs`, `crates/skate-game/src/physics/prop_dynamics.rs`,
`crates/skate-game/src/modding/world_tuning.rs`, `crates/skate-game/src/skate_world.rs` (asset test),
`crates/skate-mods/src/world_tuning.rs`, `crates/skate-mods/src/api.lua`, `sdk/skate.lua`.

**Verification.** skate-core `dmo_body_inertia_is_the_scaled_box_and_falls_back_to_1000` (inverse mass,
moments of the scaled box, +20 = the largest moment, the 1000 fallback); skate-game
`type_body_data_sets_mass_inertia_and_caps`, `dmo_type_blocks_read_the_characteristics_record_with_parents` (mass,
caps and both vectors inherit per field), `carry_move_command_rules_set_and_reset`; skate-mods unit tests (102 pass).
skate-game 581 pass, 1 known failure (setup fingerprint); skate-core 783 pass, 2 failures in code this change does not
touch (`predictive_contacts_and_retention_match_full_scan_for_every_primitive`,
`a_moving_group_8_body_reaches_native_impact_feedback_for_a_stationary_actor`). Asset tests on a copy of the
installed assets whose prop sidecars got the type map from the disc's `worlddmo.big` (the pipeline's own
`template_meshes`; setup group `maps` not re-run): `installed_map_props_resolve_retail_type_data` passes on DownTown
(40 templates), Industrial (28) and University (42), all with mass > 0 and caps > 0;
`downtown_dragged_props_rest_on_the_floor` passes with the type data (benches 100 kg, bin 20 kg, newspaper boxes
15 kg, worst gap -0.001 m; two of the eight ids grab a neighboring prop, as before). Not run in game.

**Still NOT RETAIL YET.**
- Center-of-mass offset data +48 (82C4E448 writes it into the body's mass frame): not ported; our body center is
  the box center.
- The AABB: retail uses the physics assembly definition's bounds (definition +128); ours is the AABB of the prop's
  collision instance points. Expected to be the same box for single-box props, not checked per template.
- Multi-part assemblies (82C4DA40's part loop) do not go through 82C4E568; we build every prop as one box.
- Props without type data (older setup without the type map) keep the authored density mass and no caps.

## Retail contact solver and sleep rule for props (2026-10-08)

**Problem.** With the game's real floor material {0, 0, 1} (previous section) three prop tests failed: a placed prop
rocked forever and never slept, the dragged vending machine sank 8.2 cm into the street, and six DownTown props sank
15 to 21 cm after a drag. Root cause (measured): our own contact pass (one impulse pass with shared impulses, 40 %
positional correction, 5 mm slop, 5 cm per tick cap) leaves resting jitter and overlap, and our own rest snap and
30-step cool-down hid part of that. Neither exists in retail (parity review items 4 and 5).

**Retail evidence** [code, recomp TU3]:
- Sleep rule. Integrator 82AE6590 (already ported as skate-core `integrate_body_rates` / `dynamic_update_packed`):
  after damping and the speed caps, E = |v|^2 + s * m^-1 * |w|^2; the counter (body +172) resets to 0 when
  E >= island +172, otherwise it counts up only if E did not rise, capped at island +168. Sleep pass 82DC3130
  (re-read): every active body with counter >= sim +204 moves to the sleeping list, its counter set to island +168,
  at most 100 bodies per call. No rest snap anywhere.
- DMO island values: the DMO simulation ctor 82DC2840 (re-read) copies its parameter block +16 -> island +176
  (solver iterations), +32 -> island +172 (sleep energy), +36 -> island +168; the block from 8275DCC8 holds 25,
  1e-5 (0x8219B100) and 2 (parity review item 4, code + data).
- Solver. The contact stage 82DC30A8 runs 82AE27D0 with island +176 iterations (25 for DMOs) over rows built by
  ContactBatchBuild 82AE10C8, whose targets are displacements (predicted separation v dt + separation + a dt^2,
  restitution -v dt e); position error has its own position-only lane, so an overlap is removed without creating
  velocity. This is the same skate-core path the board already uses (`build_contact_jacobian` with the native
  `vrefp` reciprocal, then `solve_constraints`), so props reuse it unchanged.

**Change** (`crates/skate-game/src/physics/prop_dynamics.rs`):
- Every awake prop's contacts go into one shared row solve per step: one row per manifold point (A = the prop,
  B = the static triangle, another prop, or an asleep prop as an immovable support), built with
  `generate_contact` + `build_contact_jacobian` and solved with `solve_constraints` for `iterations` passes; then
  every awake body integrates with its correction buffers (BatchIntegrator order). Pairs of awake props are built
  once, from the lower index. Body order is the iteration order (deterministic).
- Sleep: the integrator's own counter with the DMO values (energy 1e-5, cap 2) and the sleep pass (counter >= 2,
  at most 100 per step). The rest snap and our 0.5 / 30 values are gone from the default path.
- New `PropSolverSettings` (in `PropTuningTable`, resource `PropTuningSettings`): `row_solver` (true),
  `iterations` (25), `sleep_energy` (1e-5), `sleep_frames` (2), `max_sleeps_per_step` (100), `rest_snap` (false).
  Mods set them with `sdk.world.set_tuning('props', {solver = {...}})` (skate-mods `PropSolverPatch`: validated,
  iterations 1..=256, sleep_frames 1..=10000, sleep_energy 0..=100000, max_sleeps_per_step >= 1, unknown keys
  rejected), read back with `world_tuning:props`, reset on mod disable. `row_solver = false` keeps the engine's older
  impulse pass (with its slop / fraction / cap knobs), `rest_snap = true` its snap.

**Verification** (unit tests, no game run; asserts unchanged):

| Test | Before (72bf058) | Step A only (retail sleep, old contact pass) | Step A + B (this change) |
|---|---|---|---|
| `dragged_props_rest_on_the_floor_after_release` | FAIL: vending -0.082 m | FAIL: vending -0.082 m (bench -0.036, bin -0.058, rail -0.049), none asleep | pass: worst gap 0.000 m for bench, bin, vending, rail; all asleep |
| `placement_adjust_confirm_and_sleep` | FAIL: never slept | FAIL: never slept | pass |
| `downtown_dragged_props_rest_on_the_floor` (ignored, assets) | FAIL: 5 props sank | FAIL: 6 props sank 0.146 to 0.212 m, none asleep | pass: 6 props measured, worst gap 0.000 m, all asleep (2 of the 8 ids grab a neighboring prop and are skipped) |

Step A alone answers the question "does the rocking remain": yes. Without the snap, the old pass's resting jitter
keeps every prop above E = 1e-5, so nothing sleeps (it also broke four sleep tests); the sleep rule needs the row
solver. Behavior changes in other tests: `depenetration_is_bounded_per_tick` tested a knob of the old pass and now
runs with `row_solver = false`; the new `retail_rows_push_a_deep_box_out_and_it_settles` shows the retail result:
a box 0.4 m deep in the floor is moved out in one step with zero vertical velocity (position-only lane) and sleeps
on step 2. All other prop tests pass unchanged (push speed caps, no tipping on flat ground, curb tip, yaw rate,
Move Object, NPC pushes, layout); `prop_solver_settings_set_validate_and_reset` covers the mod knobs. skate-game
549 pass, 1 known failure (`setup::pipelines_accept...`); skate-mods 102 pass.

**NOT RETAIL YET.** An asleep prop touched by an awake one is an immovable support and wakes only on a hit closing
faster than 1 m/s (ours; retail merges touching bodies into the island). Contacts are not passed through the
agCollision retention buffer the board uses (8277C23C duplicate removal). Skater mesh contacts are solver rows since
2026-10-25 (see "Skater contacts as solver rows"); the box fallback still uses our impulse transfer. Held placement (`carry_to`) still bypasses sleep.

**Open questions.** Whether retail wakes a sleeping DMO on any contact (island merge rule not read); per-row slop or
cap inside 82AE27D0 (none found in the board port, the review's item 5 note); an in-game check that placed props now
sleep and dragged props stay on the street.

**Regression and fix: Move Object carry (2026-10-08).** With this change the two asset carry tests
(`carry_direction_tests`: `move_object_follows_the_left_stick_in_the_skater_frame`, `move_object_with_the_board_hidden`)
failed with "state flipped 2 times while holding RB": the skater grabbed, then dropped on hold tick 19. The prop was
not the cause: it stayed awake (commanded, sleep counter cleared), on the floor, still to 1e-9 m/s. The cause was a
gate in `biped_ground` that applied the Move Object velocity override only when the follow step exceeded 1e-4 m/s.
The row solver holds the resting prop perfectly still, so once the follow point (+416) reached its target the step
was exactly 0. The gate then handed the root back to the walking approach, which walked the skater 0.04 to 0.07 m per
tick into the prop (root x -254.86 to -255.42 m, grip edge at -255.50 m) until the hold rule (82E08EE8 via
`still_holds`) failed. Under the old impulse pass the resting jitter (about 1e-5 m per tick of follow motion) kept
the step above the gate by chance. Evidence: the same test passes with `row_solver = false`, also with the retail
sleep values, and fails with the row solver and the old 0.5 / 30 sleep values. Fix (`crates/skate-game/src/physics/biped_ground.rs`): the override runs on every
held tick, a zero step included. Retail moves the character to the follow point every tick (82D44A10 -> 82BDF268),
so a skater already at the point stays there (82BDF268 itself is still NOT RETAIL YET, see doc 26). No asserts or
constants changed. After the fix: both carry tests and `downtown_dragged_props_rest_on_the_floor` pass, and all
prop tests (ignored included) pass. The only failure under that name filter is `player_voice_properties`, an audio
test that needs private data the setup does not have. skate-game 549 pass + 1 known failure
(`setup::pipelines_accept...`), skate-mods 102 pass.

## Object Dropper and reset moved objects (2026-10-08, research milestone + reset port)

**Problem.** The LB phone menu (session marker, `crates/skate-game/src/session_marker/`) draws the Object Dropper row
at 0.3 opacity and does nothing with it; retail also lets the player put moved objects back. The user asked to add to the living
world todo: the object spawner in the LB menu (the option is there but not linked to anything yet), and
retail's option to reset moved objects once they have been moved, which we want too.

**Evidence** (TU3 recomp generated code and the TU3 image; reference only, credit skate3recomp / rexglue / Xenia).
[code] = read in the recomp, [data] = image strings / descriptors.

- Cellphone UI `sub_826682B0` (object ctor `sub_82666A20`, vtable 0x82305B70, state at +52): state 2 + FE input 4 =
  open (`cellphone_activate`), state 3 = open menu. In state 3: FE input 8 closes; **FE input 256 = the Object Dropper
  row**: gate `sub_826691D0`, then the fe sound `FF7F0396F338B735`, close the phone (`sub_82668998`), then the
  manager at global 0x830854A8 vfunc +8 and its result's vfunc +20 (enter the dropper). FE 64 cycles the online
  player list (only with >= 2 players, `sub_82669090`); FE 32768 / 16384 set bytes +1669 / +1670 of the object at
  0x830CFDE4 with their own fe sounds (rows not identified). [code] That 256 is the B row comes from the row text
  order and the recomp scripted-runs note (Object Dropper = LB + B), not from the FE code table. [inferred]
- Dropper gate `sub_826691D0`: `sub_82511168(+48)` true, byte +323 of the game-mode object at 0x830B7AE8 clear, and
  its mode (+0) NOT 4 or 5. [code, corrected 2026-12-27 (research b1170, checked in the recomp code: `addic r9,r11,-1`
  / `subfe` turn mode 4 or 5 into 0, ANDed with the other two)] Which modes 4 / 5 are is not decoded. Port spec:
  `.local/research/b1170-object-dropper.md`.
- The dropper itself is a full editor, not a spawn list: APT movies `objectdropper/objectdropper.swf` and
  `objectdropper/objectquickmenu.swf`, screen modes FreeCam, Catalog, Manipulate, Next / Previous Category,
  SubCategory, Item, Type, SnapObject, MoveOnLockedAxis, RotateObject, GroupSelect, Hide / ShowSelection, Delete,
  RefreshFengShui, Duplicate, FineTune, Size, Info; quick menu Color, Branding, Style, Options (Snap, Collision,
  Invert X / Y, Cursor speed), Copy, Paste, Undo, Redo; natives EnableObjectDropper, DisableObjectDropper,
  Show / HideObjectDropperUI, HideObjectDropperCursor, object dropper input filters, IsObjectDropperEnabled,
  IsInDropper, IsInCatalogMode, IsInQuickMenu, SetCatalogFilter, getCatalogMap, item record `ObjectDropperItemInfo`.
  [data] Its catalog source, placement, limits and removal are not decoded (next step: the 0x830854A8 manager's
  vfuncs and the catalog map).
- Per-object phone actions, handler `sub_82666430` (vtable slot next to the cellphone's, context +12 = mode,
  +48 = the DMO id): in mode 1, FE input 1 = **Upright** (`cMsgUprightDMO` 0x905C8249, gate `sub_82666748`),
  FE input 2 = **Reset** (`cMsgResetDMO` 0x31806EF2, gate `sub_826666A8`), 16384 = `cMsgAddDMOToSessionMarker`
  (0x573CEC45), 32768 = `cMsgRemoveDMOFromSessionMarker` (0x9E9C95A1); mode 2, input 1 = `cMsgTeleporterSignUp`.
  Each plays its own fe sound (keys 7CA2E1082BDE9C0A, 36ABD583773962FD, 9CEBB54BBC07C945, 84F5799EF7C02DF1; names
  not recovered). The reset gate reads a per-DMO record word (offline: manager 0x830854A8 vfunc +28 with the id;
  online: table [[0x830CFD94]+260]+0x8720, record id x 96, word -20 == 0), i.e. the option exists only for an object
  whose record says it can be reset. [code]
- PlayerUI's constructor `sub_82897828` subscribes to cMsgResetDMO, cMsgUprightDMO, cMsgAdd / RemoveDMOToSessionMarker,
  cMsgSetSessionMarker, cMsgClearSessionMarker, cMsgTeleport and the ownership messages (cMsgOwnershipRequest /
  Release): the reset is handled next to the session marker, and moved objects can be attached to the marker. [code]
- **The reset itself** [code]: PlayerUI's cMsgResetDMO handler `sub_8289A048` (online: sends net packet type 22
  {player, DMO id, extra}; offline: the DMO manager at [[0x830CFD94]+212]+22416, vtable 0x82323254 (ctor
  `sub_82C48C88`), slot +36 with (id, 0)). Manager reset `sub_82C4B5F0`: gathers the object's reset set
  (`sub_82C4A788`: the object, skipping one whose spawn record has flag 0x02 unless asked; it then walks further DMOs
  from the record's transform, recursion not fully read), tests the set's spawn volumes against the blocker lists
  at +26512 / +26576 (`sub_82E0A8E0`) and, when something blocks, calls a player-side vfunc +124 (undecoded), then
  runs the worker `sub_82C4B780`: per object, look up its spawn record by the object's 64-bit key (manager vfunc +8,
  table vfunc +12); with a record, the table's vfunc +28 puts the object on the record's transform (record+64) in
  one call (no fade or timer in this path); **without a record (an object that was not spawned from the world
  data, e.g. a dropped one) the object's vfunc +12(0) is called, i.e. it is removed.** The phone gate
  `sub_826666A8` -> manager slot +28 (`sub_82C4B000`) runs the same gather and blocker test and offers Reset only
  when nothing blocks; it does **not** test "moved".
- **Upright** [code]: handler `sub_8289A158` (online packet type 23; offline manager slot +40, `sub_82C4B8C0`): sets
  flag 0x40 at +4464 and float +4376 = 0.0 (0x82165A10) when the DMO's slot 28 test returns 0; the righting runs in
  the DMO update. Decoded and ported in "Upright (self-righting)" below.
- The DMO network sync loop `sub_82588380` posts cMsgResetDMO itself for an owned DMO whose sampled height is below a
  constant (0x822272E0), then waits 46 ticks (+76): retail auto-resets objects that fell out of the world. [code]
- Lua natives table at 0x823132F8: ResetMode, SerializeDMOs, DeserializeAndSaveState, RestoreFromSavedState,
  ClearDMOs, Lock / UnlockDMOs, **ResetChallengeDMOs** (`sub_8283BA78`: online it posts one cMsgResetDMO, offline it
  walks the challenge's DMO groups and calls the DMO manager's vfunc +32 per entry id), SetDMOOwnershipByGrabbing,
  Request / ReleaseOwnershipOfAllDMOs. [code]
- APT getters `GetPhoneListCanShowObjectDropperOption`, `GetPhoneListCanResetAllObjectsOption`,
  `GetPhoneListCanShowPhotographerOption`, `GetPhoneListCanShowMusicOption` exist as strings (0x821F472C..) but no
  direct pointer or lis/addi reference was found, so the "Reset All Objects" row's native handler is not located. [data]

**Change (ported).** The per-object reset, deterministic, one authority:
- `PropDynamics` keeps every body's authored spawn pose (our stand-in for retail's spawn record); `spawn_pose(id)`,
  `reset_to_spawn(id)` (back to the spawn pose in one step, at rest, asleep), `moved_ids()` (id order).
- `GamePhysics::reset_prop(id)` (decoded: instant re-place on the spawn transform) is the one authority: rebakes the
  collision at the spawn pose, drops the id from the layout sidecar (`PropCarry::forget_layout`), logs
  `SKATE_PROP_RESET id=..`. Ids are the stable map prop ids (multiplayer-ready payload).
- `GamePhysics::reset_moved_props()`: mod convenience, `reset_prop` for every moved or placed prop. **Ours, NOT
  RETAIL YET** (no retail reset-all code found).
- Mod entry points: `sdk.world.reset_prop(id)` (`world_reset_prop`) and `sdk.world.reset_moved_props()`
  (`world_reset_moved_props`). A reset is a one-shot world action that leaves nothing behind, so there is nothing to
  clean up on mod disable.

**NOT RETAIL YET.** The Object Dropper editor has since been ported (below, and doc 31 "Object Dropper quick menu"). Decoded vs ours for the reset: the instant
re-place on the spawn transform is decoded; ours are the authored map pose as the spawn record, refusing the held
object (retail unknown), no blocker test (retail refuses / acts when the spawn spot is blocked), no reset set
gathering (retail may reset further DMOs with the object), no removal of record-less objects (we have none: no
dropper). "Moved" (pose differs from spawn by more than 1e-4) only feeds the reset-all convenience. No phone row for
the per-object actions (the phone context's object source and row art are missing); Upright and Add / Remove to
session marker are not ported (Upright is, see below).

**Files.** `crates/skate-game/src/physics/prop_dynamics.rs`, `crates/skate-game/src/physics.rs`,
`crates/skate-game/src/physics/prop_carry.rs`, `crates/skate-game/src/modding/mod.rs`, `crates/skate-mods/src/vm.rs`,
`crates/skate-mods/src/api.lua`. Research helpers: a local data folder (message-name lookup,
lookup8 name guesser).

**Verification.** `reset_to_spawn_returns_moved_body` (moved list, pose, rest, sleep, unknown id);
`world_tuning_commands_deserialize_and_validate` extended with both reset commands and their Lua wrappers.

**Open questions.** The dropper catalog source and limits (manager 0x830854A8, `getCatalogMap`); what game modes
4 / 5 are; where the per-object phone context comes from (nearest or held DMO); retail's reset transition; the
"Reset All Objects" row handler; the fe sound names.

### Object Dropper catalog export (2026-12-27)

**Source.** Research `.local/research/b1170-object-dropper.md` section 1.2. [data]
- Tabs: vault class `fe_park_categories` (skatercollections.vlt), 23 rows. Three top-level rows (24F106C93466A143
  set): `dmo1` props, `terrain1` terrain, `terrain2` miscterrain. A sub-category's row parent is its tab
  (`dmo_barriers` -> `dmo1`, `plaza` -> `terrain1`), which settles how a sub-category is tied to its tab. Fields:
  551FA5F0841F22A9 name, 4FA8A96EDB870444 icon, E110094B3121CE36 the recipe comp, EBF090FD5D04A1C6 an Int32 that
  orders the DMO sub-categories 100..700 in the recipe's comp order (Barriers, Bins, Misc, Boxes, Rails, Ramps, Tables)
  and the tabs 10 / 20 / 30; read as the sort order, its reader not checked.
- Props: the dynamic recipe's 7 comps, 119 mods (Barriers 18, Bins 22, Misc 27, Boxes 8, Rails 22, Ramps 16, Tables 6),
  every one with a model; FPSCost 11000 on the six balls and pylons; Unlock on the T-Mobile manual pad
  (`skatepark_unlock_tmobile_1`) and the Dr Pepper machine (`skatepark_unlock_drpepper_3`).

**Change.** `tools/asset_pipeline/object_dropper.py` (maps fingerprint group) writes `assets/private/object-dropper/`:
`object-dropper.json` (categories with key, parent, name, icon, top_level, comp, order; items with piece, name, comp,
arena, fps_cost, unlock) and `object-dropper.props.skate` / `.props.json`, the DMO package writer's output with one
instance per prop (sidecar `library: true`): the templates the engine copies dropped objects from. `park_layout.recipe`
now keeps each row's comp. Setup runs it after the park layouts; a failure leaves a map-status note.

Terrain pieces: [doc 31](31-retail-menus.md#terrain-in-skatepark-worlds).

**Verification.** `tools/asset_pipeline/test_object_dropper.py` (comps per row, cost and unlock, tabs by parent). A
run on the disc: 23 categories, 119 props, 0 without a model, 5.7 s, package 17 MB plus a 23 MB sidecar. Engine:
`object_dropper::tests` (tabs, sub-categories and items in order). In game (DownTown, a dev mod dropping four catalog
props beside the skater 5 s in): the library loads 119 props, all four drops spawn a body and a model, no errors; the
pylon stands on the ground in the 10 s capture.

**Engine.** `crates/skate-game/src/object_dropper.rs`. With a map, `GamePhysics` loads the package as a library: its own
collision layer and bodies, never stepped (`skate_world::load_library_layer`), keyed by prop name. The map loader spawns
the same props hidden (`InstanceKind::Library`, a `DropperTemplate` root each). A drop copies the library body's spec
(physics, type data, collision triangles, surface) into `spawn_runtime_prop` and clones the hidden template's meshes
under a `PropInstance` with the new body id, so a dropped object is a normal runtime prop: it collides, simulates,
records in the replay and is picked up like any other. `drop_object` / `remove_object` are the game-side entry points.
Mods: `sdk.world.drop_object(key, name, {position, yaw, velocity, spin})` (the `world_spawn_prop` command with a
`catalog` name), with the same per-mod keys, limits and cleanup on disable as `spawn_prop`.

**Rails (2026-12-31).** A dropped prop only ground when the map had rails for the same template: the package's own
`grind_splines` stayed in the library's store, and the grind query asks the live one by template (`PropDynamics::rails_of`).
The drop's spec now carries the library's rails (`RuntimeProp::rails`), and a body's own rails come before the map's for
its template. Copies of map props (`sdk.world.spawn_prop`) take theirs along the same way, with the source's scale. Map props are
unchanged. Tests: `a_copy_brings_its_rails_to_another_store`, `copied_rails_carry_the_scale_of_the_source`.

**Fixed props (2026-12-31).** `RuntimeProp::fixed` makes a prop that never moves by itself (ours, for mods' ramps and rails): it
stays asleep with no inverse mass, is not pushed, grabbed, carried or righted, and only a placement (`teleport`) moves it.
Skaters meet its triangles as before. Loose props meet the same triangles through the map's contact path, with its contact
reduction (`fixed_triangles`), so a crate lies on a ramp's slope instead of on its bounding box. A ped's body A meets the
triangle it is deepest in and is the only side that gives way. Peds and cars still plan their way around the box. Without
fixed props both passes get an empty list. Tests: `a_fixed_prop_is_not_moved_grabbed_or_righted`,
`loose_props_land_on_a_fixed_ramps_slope`, `a_ped_gives_way_to_a_fixed_ramps_triangles_only`.

**Editor.** `object_dropper::Editor` holds the screen state retail keeps at screen +0x44 (free cam, catalog,
manipulate) and the button handling of its handlers (research b1171, [code] 825CBB18 / 825CAC18 / 825CA178): Start or B
leave from free cam, X opens the catalog and X / B close it, RB / RT held lock the axis / rotate (modes 13 / 14), B
places (mode 19 RefreshFengShui), Y deletes a held object (mode 18). `SCREEN_MODES` / `QUICK_MENU_MODES` are the two
mode tables the host registers for the movies, value = index (retail tables 0x8302C440 / 0x8302C4B8, both checked in
the recomp: `lis r11,-31997` with `addi -15296` count 30 and `addi -15176` count 26).

**Cursor and cap.** `object_dropper::Cursor` (research b1172, retail editor update 8288C310 and move 828883D8):
left-stick moves along the camera's flat forward and side axes at the objectdropper move speed, D-pad up / down at the
elevate speed times a ramp (0.3, +0.15 per update, up to 3.0, reset on release), clamped to a cylinder around an
anchor (radius 9.0, height 7.0) only when the editor opens with one: the open-world dropper (825C79E0) passes the
anchor flag 0, so its cursor is not clamped (research b1173; FE screen 53 also does not suspend gameplay, menu-tables
`suspends_gameplay` false, while the quick menu 54 does, with blur). `Tuning` holds these and the smackable meter caps 47 / 48
(8288EA18 / 8288EB40, matching b495): a game drop is refused once max(n/47, n/48) would pass 1.0, so 47 objects; the
meter warns past 0.75. Checked against the export (skater-collections): move speeds 0.5 / 0.3 / 0.35 and elevate
speeds 0.15 / 0.1 / 0.1 (default / free_cam / object_spawner), the clamp switch on and the 7.0 height
(0B2454C666410860 = 40E00000). The radius field 893DA1B966231D76 (read in 828883D8, recomp: lis -30403 / ori
41401 with lis 26147 / ori 7542) comes from the record's parent: through inheritance the vault gives 9.0.
`object_dropper.py` `tuning` writes move / elevate speed, radius and height into `object-dropper.json` (`tuning`), and
`Tuning::from_catalog` lays them over the defaults; a run on the disc's vault gives 0.35 / 0.1 / 9.0 / 7.0. Tests:
`object_dropper::tests` (7 passed).

**Open and close.** The phone's LB + B (the row's Object Dropper face, no photographer armed) or
`sdk.world.object_dropper(open)` sets `object_dropper::Session.requested`; the next update opens it (research b1173,
825C79E0): the camera at a free place around the skater looking at the skater + (0, 1, 0) (doc 31 "Start camera, walls and refused spots"), the cursor with it, no clamp anchor, the tuning from the catalog, the skater's pad input
blocked (`input::publish_actions`, as the replay does), gameplay not suspended (FE screen record `suspends_gameplay`
false), and NPC skaters, peds and cars despawn and stop spawning until close (`LivingWorldSettings.editor_off`, applied
each population tick; it leaves the player's own NPC setting and mod overrides alone). The camera stands at the cursor, or orbits the object in hand (828863A0 / 82886CC8), and the right stick turns it (doc 31 "Object Dropper quick menu", Camera). A in
the catalog puts the item in hand in front of the camera and holds it there (`GamePhysics::place_prop` each update, retail
moves the real object with the cursor); A places it, B cancels it (corrected 2026-12-30, doc 31 "Object Dropper quick menu"), Y deletes it. A over a placed object takes it in hand again, LB + A copies it, Y deletes it (doc 31 "Copying and moving placed objects"); holding A collects a group (doc 31 "Group select"). Start or B in free cam close (825CB440 / 825C8278):
the skater is placed at the cursor facing the camera (`travel_fit`), a new object still in hand is removed, a taken one goes back. In game
(DownTown, a dev mod opening it 5 s in): `SKATE_DROPPER open` at the skater, the skater is hidden while it is open (their
roots' visibility, restored on close; physics keeps running because dropped props step in the player's solve). A
second run closing it at 12 s: `SKATE_DROPPER close` at the cursor, the 10 s capture shows the dropper camera with no
skater, the 16 s capture the skater back on the board with the normal camera. With the population switch (run of 2026-12-28): 18 despawns with
reason Disabled after the open, the 10 s capture shows the square empty of the peds earlier runs had.

**Catalog (research b1174, 825CAC18).** One movie (objectdropper) draws free cam, catalog and manipulate and only
reads the host's cursor (GetCurrentSuperCategoryIndex / SubCategory / Item, IsSelectingSubCategory). Our editor keeps
that cursor (`Editor` tab / sub / item / in_items, `Catalog::shape` / `selected`): RT / LT step tabs (modes 4 / 5)
and focus the sub-category list, Up / Down (D-pad or stick) step the focused list (6 / 7 sub-category, 8 / 9 item), A
opens a sub-category's items (29 GotoItems) or takes the item (Manipulate, the item spawns at the cursor), B backs
out from the item list (28) or to free cam, X re-sizes in the item list (24). Lists with one entry do not step. Event
numbers are the Apt key table order (menu-tables.json `keys`), so rebinding works; the 5..13 jump table was checked
in the recomp (skate3_recomp.20.cpp ~8884). The placement cursor holds still while the catalog has focus (not checked
against retail).

A on an item first runs retail's gate (825CAC18, b1174): an item with an unlock name needs UnlockMgr kind 7
(82882060, FNV-1 of the name; our career unlock store, kind SKATEPARK_SET, which answers unlocked while unlock_all
is on), then the budget must take one more object (8288EE08; ours: the smackable cap). Refused, the editor stays in
the item list. [code]

A locked item raises an FE popup (825CAC18, read the checks in the recomp code 2026-12-29). Retail picks one of three by the item name's FNV-1 hash: when 82881F40 holds (the item's unlock name against the Name field of class 0xB61E4BF443B270A5 row `skatepark_unlock_drpepper_3` = key 0xDC7C9081FBACB65D, research b1201) popup 0xC2 (ID_ERROR_SKATE_PARK / ID_SKATEPARK_DRPEPPERLOCKEDASSET, OK); else when 82881D90 holds (825041F8(7, hash): {7, hash} in a `dlc_mapping` row's array 0xC90D657030918FDB, rows whose parent chain reaches `default`; the field's name is not decoded) no popup, only the fe sound 0x47F720222F2CAED4 = `core_error`; else when 82881E68 finds a DLC offer row (UnlockMgr_FindDlcRow 82503E10: class `dlc_mapping`, array 0x2BDFE21A12094B1D holding {7, hash}) popup 0xC1 (ID_SKATEPARK_ASSET_DLC_LOCKED, Yes / No); else 0xC0 (ID_SKATEPARK_ASSET_PROGRESSION_LOCKED, Yes / No). Kind 0, not cancelable (popup table 0x83028050, stride 0x38). [code] The disc's `dlc_mapping` has only its empty default row [data], so 0xC1 cannot show on a disc-only install. With the DLC packs' rows the dev install gives: the Dr Pepper vending machine 0xC2, the creator pack's 17 items and the play pack's item 0xC1, the other three unlock names 0xC0, none the sound [data, checked the hashes 2026-12-29]. Ours ports all four (`object_dropper::LockRules` built from the collections when the dropper opens, so DLC and mod rows add to them; `locked_item_popup(reason)`; the sound path plays `core_error`); the editor takes no buttons until a popup is answered. Yes on 0xC0 / 0xC1 (825CAB20 / 825CAA30, read 2026-12-29 [code + dump]): each allocates a 68-byte message that 825C5980 fills (type 95 at +8, a text argument, a 16-byte tag at +48) and posts it to the object at (global+15308)+156 (824FCAD8); 0xC0 passes the product id `CCF0003` (0x82301A48) with tag `ed_prg`, 0xC1 the item's DLC product (82882228 from the item fields) with tag `ed_dlc`. Product ids are the DLC offers (doc 38, doc 31 "Open questions"), so Yes asks for that pack [inferred: message 95's receiver is not read]. Ours: Yes closes the popup (no store on PC). NOT RETAIL YET: message 95's receiver.

With the player's DLC packages installed the catalog grows: 141 items on the dev install (2026-12-28), 4 of them
without a model (Danny Way ConcreteElbowPipe / ConcreteFullPipe, DMO_DLC_TEST BrokenBench / ConstructionSignBase):
the packs' recipes list them, but their RX2 is in no archive the export reads (disc plus installed packs). A on one of those is refused (reason no model); retail builds missing items with another
creator (IsItemMissing 82882378 sets the preview's creator index, b1175), what it shows is not checked.

X in the item list is a size filter, not a per-item variant (research b1175, cycle 825D1948 checked in the
recomp code): it works only when the selected item's name has a size token (8287EBA8: third '_' field, sm / sml 1,
md / med 2, lg / lrg 3), then steps the list's size 1, 2, 3, 1 (start 1, 8287FB38) and rebuilds the list, keeping
items whose size matches or that have none (828803D8). None of the 141 exported DMO items has a size token (main
checked the export), so X does nothing on them, as in retail. Catalog items take an optional size field (mod items set
it directly instead of through the name). [code]

Closing also sets the session marker at the respawn matrix, on board: 825CB440 posts cMsgSetSessionMarker
(0x9A96B5F7, b422) with the spawn matrix built after the spawn ray check and the on-board byte = 1 (outside a
challenge; inside one it uses the challenge locator, which the dropper never reaches since it refuses to open). [code]

Menu movie (research b1176; template and SetScreenState checked). While the dropper is open the retail menu
stage shows FE 53, template `ObjectDropper` (`objectdropper/objectdropper.swf`), registers the 30
`FEObjectDropperScreenMode_*` names as their table index, and posts every mode the editor raises through
`ScreenManager.SetScreenState`, which reaches the movie's `SetState`. The movie draws from the `SkatePark` natives
(`crates/skate-game/src/object_dropper_host.rs`), answered from a view `object_dropper.rs` builds each update: the
three cursor indices, tab ids `ID_SKATEPARK_CATEGORY_<FIELD>` (not localized), sub-category rows localized as
`"%s (%d)"` with the unlocked item count, item ids `ID_SKATEPARK_OBJECT_<text after the last '_'>` (82881860; other
names raw with `#`), unlocked / newly unlocked flags (UnlockMgr kind 7), `GetSize`, `GetUnlockString` (`ID_` + unlock
name), `IsItemSelected`. Keys do not go to the movie: the dropper reads the pad itself, as retail's C++ handlers do.
[code]

**NOT RETAIL YET.** The skater is hidden, not unspawned (retail posts cMsgUnspawnPlayer 0x9A249E13 at open); NPCs leave through
the normal despawn (reason Disabled), retail's exact removal order is not checked; the
marker set on close keeps our default foot stance (retail's marker payload has no stance); the camera's start pitch and distance are ours (doc 31); the
the movie's other natives answer fixed values (IsUIEnabled / IsCursorVisible / IsSpawnerPresent true; world spawner, duplicate, fine tune, feng shui and terrain false; GetStyle "invalid"; GetColour / GetCurrentItemSizeInfo not answered); a pick over the
budget only logs SKATE_DROPPER pick refused, without retail's too-many-objects popup (a locked item gets its popup or sound, above); the visual
type filter (list +0xF8) is not ported (it never changes during X); Back in the item list
does not open the quick menu (825C9F88). The ramp, caps and warning are still code defaults (retail constants in the image); the cylinder clamp
only matters for the skate.Park editor path; the editor updates once per 1/60 s world step (doc 31). A in the catalog entering manipulate with the picked item: the catalog's event pairing (events
6..12, 825CAC18) is not decoded yet. Not built: the SkatePark host natives for the two movies, LB + B, the placement
cursor, the object cap and the FPS budget (b1170 sections 2 and 3, b1171 sections 3 and 4). Terrain tabs (skate.Park pieces) are listed but their items are not exported.
Open: the total object cap, the screen-mode constant values, cursor range (b1170 section 5).

## Upright (self-righting) (2026-10-08)

**Problem.** The phone's per-object Upright (cMsgUprightDMO) was decoded only as far as the flag it sets; the
righting itself, its limits and its effect on Move Object commands were unknown, and the engine had no Upright.

**Evidence** [code] (TU3 recomp generated code and image constants; reference only, credit skate3recomp / rexglue /
Xenia):
- Start: DMO manager slot +40 `sub_82C4B8C0` resolves the object to its DMO (slot 6) and, when the DMO's slot 28
  (`sub_82C564D8`: physics component -> body, returns body field +28) is 0, sets DMO+4464 |= 0x40 and timer
  DMO+4376 = 0.0. The phone gate `sub_82666748` (offline: manager slot +32 `sub_82C4B578`) offers Upright on the same
  slot 28 test; online it reads the DMO record word -12. It does not test the tilt.
- Window: DMO update `sub_82C56780`, while 0x40: timer += 1/60 (0x820849C8); timer > 2.0 (0x82060C50) clears 0x40
  (that update still runs). Then, with a dynamic body, `sub_82C573D0(body, pose, out)`.
- Righting `sub_82C573D0`: angle between the pose's up row and world up (0, 1, 0) (0x82139A20, `sub_8296EBB0`), in
  degrees (x 57.2958, 0x82084620). Under 10 deg (0x821963E4) it returns 0 and the update clears 0x40 and the timer.
  Otherwise: axis = normalize(up x world up); if that is degenerate (every component <= 1.19e-7, 0x820BA9C0) or the
  tilt is above 120 deg (0x82256FE0), the axis is the body's own X (0x82139A10) when A.x > A.z, else its Z
  (0x82139A30), A = the vector at the physics state block +72. Capped tilt = min(tilt, 70 deg) (**the constant 70**
  at 0x820BB1E0 x 0.0174533 at 0x8206D110: a 70 degree cap). Gain = lerp(3 (0x82063B08), 5 (0x821F1790), t),
  t = clamp(|A| - 0.1 (0x820641A8) - 1.0 (0x8231A844), 0, 1). Target spin = axis x gain x max(capped - 5 deg
  (0x820BB1D8), 0). Command = (target - w_axis - 0.1 w_perp) x 60 (0x821FF080), w = body angular velocity (state
  block +76, +48) split along / across the axis.
- The command goes through the DMO's own angular slot 37 `sub_82C52EE0` (skipped while the slot 27 lock is set or the
  body has no dynamics) -> `sub_82D9CCF0`: wake (82ADF7B8), write the angular accumulator +160; DMO+4465 |= 0x02
  (commanded, so the commanded material block applies).
- Move Object: the yaw sink `sub_82C52E68` refuses the angular command while 0x40 is set; the linear sink
  `sub_82C52DC0` is not gated.

**Change.**
- `PropUprightSettings` (props tuning domain, `sdk.world.set_tuning('props', {upright = {...}})`): window_seconds 2.0,
  tick_seconds 1/60, stop_angle_deg 10, max_angle_deg 70, dead_band_deg 5, gain_min 3, gain_max 5,
  gain_blend_start 1.1, off_axis_spin 0.1, command_rate 60, fallback_angle_deg 120, block_yaw true; validated (finite,
  >= 0, window and tick > 0), reset on mod disable with the rest of the domain.
- `upright_command(basis, w, a, settings)`: the 82C573D0 arithmetic as a pure function.
- `PropDynamics::upright(id)` opens the window (per-body plain-data timer, `Option<f32>`); the prop step runs the
  82C56780 pass first (before the skater pushes and the retail row solve), for sleeping bodies too: timer, timeout,
  stop under 10 deg, else wake, mark commanded, replace the angular accumulator and integrate `w += C dt` like the
  Move Object yaw command. `apply_move_command` drops the yaw part while the window is open.
- `GamePhysics::upright_prop(id)` is the one authority (logs `SKATE_PROP_UPRIGHT id=..`); mod entry
  `sdk.world.upright_prop(id)` (`world_upright_prop`). One-shot action; the window ends by itself within 2 s.

**NOT RETAIL YET.** The slot 28 gate (body field +28) is not decoded: ours refuses only an unknown id or a body without
dynamics. The vector A at state block +72 is not identified: ours uses the body-space inverse inertia diagonal (it
picks the fallback axis and the gain blend). The angle helper `sub_8296EBB0` is read as acos of the normalized dot.
The phone row is not wired (same as Reset).

**Files.** `crates/skate-game/src/physics/prop_dynamics.rs`, `crates/skate-game/src/physics.rs`,
`crates/skate-game/src/modding/mod.rs`, `crates/skate-game/src/modding/world_tuning.rs`,
`crates/skate-mods/src/world_tuning.rs`, `crates/skate-mods/src/vm.rs`, `crates/skate-mods/src/api.lua`.

**Verification.** `upright_command_matches_retail_constants` (10 deg stop, 70 deg cap, 5 deg dead band, gains 3 / 5,
x 60, 0.1 off-axis, X / Z fallback above 120 deg); `upright_rights_a_tipped_box_within_the_window` (a cube on its
side rights and the window closes under 10 deg before 2 s, still upright 4 s later);
`upright_window_times_out_at_two_seconds` (gains 0: closes after the retail number of 1/60 updates);
`upright_blocks_move_object_yaw_during_the_window` (yaw refused, linear applied, `block_yaw` knob, yaw back after
the window); `prop_upright_settings_set_validate_and_reset`; `world_tuning_commands_deserialize_and_validate`
extended. Existing prop tests unchanged.

**Open questions.** Body field +28 (Upright gate) and the state block +72 vector; whether the integrator scales the
+160 accumulator by inverse inertia (our port treats it as an angular acceleration, as for the Move Object yaw).

## Props created mid-game (2026-10-10)

**Problem.** Prop physics only had bodies for the props the map places at load (`PropDynamics::new` over the MOBJ
records, one fixed collision `BoardWorld` from `build_prop_layer`). Retail creates DMOs while the game runs: a ped's
hand prop (vending can, newspaper) becomes a physics DMO when it is thrown at a bin or dropped, and is removed
later (doc 26g "Ped hand props"; `ThrowHandPropAtTrashBin`, `DropHandProp`). The throw port needs a body for the can.

**Change** (engine path only; the throw itself is the next step):
- `skate-core` `BoardWorld::append_triangles`: appends triangles after the existing ones; existing indices, order
  and query meshes stay as they were, the new range gets its own 64-triangle query meshes (the portable world's
  grouping), the packed surface list grows with it.
- `PropCollisionLayer::empty` / `add_instance` / `retire_instance`: an instance from template-space triangles at a
  pose (edge features from its own triangles through `welded_edge_features`, the welding and edge pairing moved out
  of `portable_world` unchanged); retiring parks the triangles at `HELD_PARK` and keeps the slot, the next instance
  with the same triangle count reuses it, so repeated cans do not grow the world.
- `PropDynamics::build_body` (the body construction moved out of `new` unchanged), `spawn_body` (awake, with the
  spec's linear and angular velocity, the prop type's tuning and type data like a map prop), `remove_body`,
  `next_runtime_id` (ids from `RUNTIME_PROP_ID_BASE` = `0x2000_0000`, below the grab-scene tags; deterministic in
  creation order so a host can hand them to peers), `copy_spec`. Runtime bodies are never "moved" (no authored
  pose: no reset, no layout entry); map props are never removed by this path.
- `GamePhysics::spawn_runtime_prop` / `remove_runtime_prop`: the single authority; creates the layer and dynamics
  on maps without placed props. A render entity with `PropInstance { id }` follows the body
  (`sync_prop_transforms`). Logs `SKATE_PROP_SPAWN id=.. template=.. instance=..` / `SKATE_PROP_REMOVE id=..`.
- Mod entry: `sdk.world.spawn_prop(key, from, {position, yaw, velocity, spin})` (`world_spawn_prop`) copies map
  prop `from` (model, collision, physics block, type data) and throws it; `sdk.world.remove_prop(key)`
  (`world_remove_prop`); a mod's props are removed on disable (`modding/world_props.rs`, 64 per mod, 256 total).

**Retail parity.** Retail's released hand prop is an ordinary physics DMO, so it gets the same box body, contact
solver, sleep rule, type data and skater pushes as a map prop. Ours: the id range (retail addresses DMOs by
manager slot) and the slot reuse. Not decoded yet: the released DMO's physics block and type record for each hand
prop template, its removal timing.

**Verification.** `skate-core` `appended_triangles_are_queried_and_existing_ones_kept`; `skate-game`
`runtime_prop_is_thrown_lands_and_is_removed` (empty map: flies with its velocity, lands, sleeps, collides, is
removed and the slot reused) and `runtime_spawn_keeps_map_props` (map prop body and triangles unchanged, map props
refuse removal); `skate-mods` command validation and the Lua calls. The map load path is the same code moved into
`build_body` / `welded_edge_features`; all existing prop tests pass. Not checked in game yet.

## DMO streaming: the census core (2026-10-10, D3 step 1)

**Problem.** Every placed prop exists from map load to the end of the session; retail streams DMOs with the living
world census: they spawn near the player and go beyond the cull radius, within a 49-object pool.

**Evidence** (research b97; verified: the cull's horizontal distance (`826BAD98`: the height lane is swapped out by
the perm at `0x822FB890` before `vmsum3fp`), the pool test `subfic 49`, the five weights and the range records in the
export, the priority records):
- Census pass `sub_826B7980` [code]: circle from the `dynamicobjects` range record (`livingworld_census_ranges`:
  0 / 90 / 100 m; `skatepark_dynamicobjects` 150 / 200, `extended_challenge_dynamicobjects` 100 / 130 [data]); retail
  DMO records have no speed keys and no forward offset.
- Cull `sub_826BAD98` [code]: horizontal distance beyond the cull radius, cullable objects only, the whole linked group
  (`sub_82C52600`); then at most one eviction per pass while the pool holds 49 or more.
- Spawn `sub_826B9D58` [code]: placements within the outer radius (max 256), touching neighbors within 20 m join so
  clusters come together, 49 spawns per pass (100 in fill mode); with the pool full a placement must outscore the
  eviction front, which then goes.
- Score `sub_82C4A130` / `sub_82C55160` [code]: `s1 = 250 x priority x k_flag` (keepalways or flag 0x10: 2^31; a LIVE
  object always 2^31, see "Live props evict farthest first"),
  `s2 = 300 x -n x k_flag`, `s3 = 450 x -distance / (k_flag x k_view^2)`, compared as `(s1 + s2 + s3) x k_view`;
  `k_view` 2.5 in front of the camera, `k_flag` 2.0 with flag 0x10 [data `livingworld.dynamicobjects`]. Type
  priorities (`livingworld_dynamicobject_priority`, referenced by each characteristics record's `Priority`): of 230
  types, 98 `mediumpriority` (200), 84 `highpriority` (450), 47 `lowpriority` (1), 1 `keepalways` [data].

**Change.** skate-core `living_world/dmo.rs`: `DmoStreamSettings` (range, weights, cap 49, budgets 49 / 100, group
radius 20; retail defaults, data-driven), `DmoPlacement`, `DmoView`, `score` / `score_value`, `DmoStream::step`
(cull with groups, one eviction, spawn with group expansion and evict-if-better; held ids exempt), `set_position`
(keep where left). Decisions are serializable (`Spawn` / `Cull` / `Evict` with the map prop id) for a host.

**NOT RETAIL YET / open.** Wired into the game in step 2 below. The score's count `n` (`sub_82C503F0`) is 1; the overlap blocker is not modeled; touching is bounding spheres (the
retail test's factor 0.5 is not decoded); the eviction queue order is the live score; the safety layer
(`livingworld_dmo_safety`) is not found; multiple observers are ours.

**Verification.** skate-core `placements_spawn_inside_90_and_cull_beyond_100_horizontally`,
`touching_props_spawn_and_cull_as_a_group`, `the_score_follows_the_retail_weights`,
`the_pool_cap_evicts_the_lowest_score_once_per_pass`, `the_spawn_budget_is_49_per_pass_and_100_when_filling`,
`streaming_is_deterministic`.

## DMO streaming in the game (2026-10-10, D3 step 2)

**Change.** On by default, as retail (`SKATE_DMO_STREAM=0` turns it off; `LivingWorldSettings.dmo_stream`):
`living_world::dmo_stream::stream_dmos` runs the census core on the map's placed props (census slot 2 of 4, the first pass
after a map load fills from nothing with budget 100, every prop it does not pick goes dormant). A culled or evicted prop
goes **dormant** (`GamePhysics::stream_prop` -> `PropDynamics::set_dormant`): body asleep and still, collision parked at
`HELD_PARK`, model hidden (`sync_prop_transforms`), out of the obstacle list, grab search, upright, box-vs-box contact
and grab scene; a spawn brings it back asleep at its **authored pose** (`respawn_authored`, retail). Ped plugins skip
dormant props and a ped using one lets go (plugin id low 32 bits = DMO body id). The held prop and props in the
player's saved placement layouts (#15, not retail) are never streamed. Range and weights come from the export
(`tables.json`), type priorities from each characteristics record's `Priority` RefSpec (`dmo_type_priority`).
Logs: `DMO_STREAM fill=.. spawned=.. culled=.. evicted=.. live=..`, `DMO_STREAM_CHANGE` (debug).

**Evidence, the pose** (research b98): retail spawns a culled DMO from its placement record +0, and nothing writes the live
pose there (the only writer after creation, `sub_82C50EE8`, writes authored matrices); the live pose goes into a
separate moved-pose map (table+0x9090, 512 entries, `sub_82C50950` per tick for records with flag 0x40) that only
rebuilds a record at a chunk reload [code; end-to-end medium]. So a knocked-over prop is back in place when the player
returns. The safety layer is census painter layer 14, read by `sub_82C55A50` (max of the `livingworld_dynamicobject_safety`
values at the center and four points, any forbidden = 0); it never resets an object, it only stops a moved pose from
being remembered and weighs the moved-pose priority [code / data].

**NOT RETAIL YET / open.** The moved-pose map and chunk reloads are not modeled (so "keep where left" never happens);
the skatepark / extended challenge range records (150 / 200, 100 / 130) are not selected (how retail picks them is
open), all maps use `dynamicobjects`; retail's 49 pool also counts hand props (ours: separate pools); the safety layer
is not exported. Not seen in game yet.

**Verification.** skate-game data-gated `dmo_streaming_keeps_49_live_props_round_the_spawn` (DownTown: 786 placed props,
29 live within 90 m of the spawn after the fill, 757 dormant and out of the obstacle list; 300 m away 29 culled and 8
spawned; a prop moved 2 m comes back at its authored pose).

## Census camera and hand prop release from the tick (2026-10-22)

- **Problem:** two fixed-step systems read poses drawn in `Update` (interpolated with the overstep, propagated in
  `PostUpdate`), so their result depended on the frame sequence (research b531 section 5.3):
  `dmo_stream::stream_dmos` took the census camera from any `Camera3d`'s `GlobalTransform`;
  `ped_hand_props::sync_hand_props` took the throw release test position and the released body's start pose from the
  held prop's `GlobalTransform` (the hand as drawn, one frame behind when a frame runs two steps).
- **Root cause:** retail runs the census, the ped hands and the camera in the same 30 Hz frame, so both read that
  tick's state. Ours split simulation (fixed) and drawing (frame).
- **Change:** the census view uses the tick's camera, `CameraRuntime::presentation_frame()` (position and `At`, the
  same frame `presentation::capture` stores; manual cam applied). The hand prop pose is the ped's tick `Transform`
  times the hand bone from `ped_globals(.., ahead = 0, ..)` times the record offset, the pose `present_ped_pose` draws
  at zero overstep. The drawn model is used only for the collision shape relative to its own root, which does not
  depend on the pose.
- **Files:** `crates/skate-game/src/living_world/dmo_stream.rs`, `ped_hand_props.rs`, `peds.rs` (`PedPuppet.followers`
  visible to the crate).
- **Effect:** a census pass or a throw differs from before by at most one frame of camera or hand motion; the result
  is now the same for any frame rate (the prerequisite for the fixed-step identity test, b531 section 6).
- **Verification:** `cargo test -p skate-game` 906 passed, 0 failed (assets installed, dc2813f3); not seen in game yet.

## DMO streaming: one collision rebuild per pass (2026-10-13)

- **Problem:** the first streaming pass on DownTown took 412 ms (`FRAME_HITCH ... dmo_stream:412.4`; research
  research b111). Every streamed prop rebaked its collision with
  `BoardWorld::replace_triangles`, which rebuilds the whole query index; the fill pass streams ~790 props.
- **Change** (research b114, verified the index build):
  `BoardWorld::replace_triangles_batch` applies all edits in order and rebuilds the mesh bounds and the index once;
  `replace_triangles` is a batch of one. `PropCollisionLayer::rebake_many`, `GamePhysics::stream_props` and
  `stream_dmos` collect a whole pass (and the streaming-off restore) into one call. The streaming decisions and their
  order are unchanged (they match retail; b111).
- **Why identical:** `QueryIndex::new` depends only on the final mesh bounds (build order restarts at 0..n, ties by
  index, query results sorted); a rebake never moves a triangle range, and a later edit of the same prop wins in both
  versions. Nothing reads prop collision between the props of a pass. The one difference: a batch checks every edit
  first, so a failure changes nothing (the single call could leave a stale index after copying triangles).
- **Verification:** skate-core `board_world::broadphase_tests::batched_replacements_match_one_call_per_edit` (63
  edits over meshes that straddle props, repeated and unchanged props, far parks: triangles, bounds, meshes and index
  identical to one call per edit and to a fresh build, same line query hits) and
  `a_failed_batch_changes_nothing_and_an_empty_batch_is_a_no_op`. Muted DownTown run: first pass 412 ms -> 35.5 ms.
- Not changed (same API possible later, each with its own proof): the per-tick rebake of moving props
  (`prop_dynamics.rs`) and the layout load.

## DMO streaming: a moved prop is kept, not evicted (2026-10-17)

**Problem.** User (laptop session game-20261017-143646): props reset their position far too easily; in retail they
only reset when the player gets far away or presses the reset button. The log: 21,037 evictions against 353 distance culls in 13
minutes of DownTown; every eviction respawns the prop at its authored pose, so a knocked prop snapped back.

**Retail [code] (research b184).** The census evicts the eviction
queue's front once per tick while the pool is full (`sub_826BAD98`), as ours does. The queue is a min-heap on the live
score (`sub_82C49C80` insert from attach `sub_82C52718`, re-scored every manager tick `sub_82C49DB0`), and the live
score `sub_82C55160` scores an object as kept when its own state says so (`sub_82C485C0`: DMO+0x1170 bit 0x20;
`sub_82C56AE8`: state word DMO+0x112C == 1; or record flag 0x10), so a disturbed prop never becomes the front. Only
untouched props go, and they come back where they already were.

**Change.** `DmoStream::step_kept` takes the live objects' keep state and scores a kept live object like a keep
placement (s1 = 2^31, the keep weight) when picking the front; `step` passes none. `dmo_stream` keeps every prop
moved off its authored spawn pose (`PropDynamics::moved_ids`). NOT RETAIL YET: "moved" is our reading of retail's
state 1 until a trace settles it; the overlap blocker (`sub_82C49EB0`) and the current-position score are not ported.

**Verification.** skate-core `a_kept_live_object_is_never_evicted_while_others_can_go` and the 7 other dmo tests;
muted DownTown run: no errors (29 live at the spawn, under the cap, so no evictions while standing). Not play-tested.

## What wakes a resting prop: the bail kick (research, 2026-10-17)

**Question.** Retail's DMO contact callback `sub_82C54618` calls the velocity kick `sub_82C530F0` only for some
touchers; which, and is a resting prop static to the skater otherwise (the saved stage A patch
a local, unlanded patch, stage-a-resting-props-static, assumed so)?

**Retail [code] (`sub_82C54618`, Ghidra + generated code).** The touching collidable is `[event+0x4C]`, its owner
`[collidable+0x20]`. The owner is looked up for the interface whose type id is `sub_82586478` (returns the name
"IActor", 0x823000F0) through `sub_82965630`, a search of the owner's sorted (type, interface) pairs. Only an IActor
toucher can kick, and only when the collidable's kind `[[collidable+0x18]+0x18]` is 3 or 5 (or 4 with byte
`[[actor->vfn14()+0x48]+0x137]` set) and byte `[[actor->vfn14()+0x1C]+0x4C]` is set; other touchers go into the
prop's contact list instead.

**Trace (laptop session recomp-all-20261017-175036, 9.2 min).** 1910 PROPHIT, 465 of them the player's board or
body against a prop, and only 17 kicked: one burst at 271717 to 271754 ms, 50 ms after a ped collision (PEDCOLL ped
47BA3950 at 271667 ms). The hook's v1 kind / flag fields read the owner instead of the collidable and the IActor call,
so they say nothing about the gate; v2 (recomp research hooks, PROPHIT `actor` / `actor_vfn14`) logs the real inputs.

**User (2026-10-17).** About the moment at 271.7 s: a hit, then a bail as a result. About rolling into props:
it depends on the object; large dumpsters move less, smaller props move more easily, vending machines are heavy.

**Reading.** Rolling into a resting prop moves it by mass (ordinary contact physics, as ours already does through
the reduced mass of the pair in `push_from_skater`; since 2026-10-25 a contact row in the shared solve, see "Skater contacts as solver rows"); the kick is an extra impulse while the skater bails. So the stage
A patch (resting prop static to the skater) is wrong and stays unapplied.

**The "kick" is a clamp [code] (research b206, read from the generated
code because Ghidra garbles the multiply).** `sub_82C530F0` does not add an impulse: with w = the motion record's
+0x7C (read as inverse mass, not decoded) and d = the DMO's vtable slot 6 vector (`82C48230`, a velocity; the
callback records a contact only when |d| >= 0.25): s = 5w and the spin is clamped to 15w when the mass (1/w) is
under 200, else s = 0 and the spin is zeroed; n = d / |d|, mag = 0.5 * (max(s, |d|) + s); the linear velocity is
pulled into the ball of radius mag around n * mag. Both setters wake the body. [trace] All 17 calls hit one prop with
mag = 5.0. So a bail contact caps a prop's speed (and spin) rather than throwing it; the contact solve does the
pushing. Constants [data]: 5.0 (0x821F1790), 15.0, 200.0, 0.5, 0.25.

**Open:** which actor state the gate byte `[[IActor vfn14()+0x1C]+0x4C]` is (bail / ragdoll from the timing and the
user's account, not decoded; the PROPHIT v2 hook logs the IActor and its vfn14 for one bail-into-prop session);
collidable kinds 3 / 4 / 5 (b206: maybe our skeleton part groups; we drop group 4 from world volumes,
`physics/skeleton_colliders.rs:31-34`); then the port: after `push_from_skater` (`prop_dynamics.rs` actor loop),
when the pushing actor bails, apply the clamp and wake the prop, values data-driven with these defaults.

## The bail clamp, ported (2026-10-17)

- **Retail [code] (b206, b209, b210):** w is the body's inverse mass (the motion record AddForce `82D9CA30` also
  scales by; written from 1 / the type mass, `82C4E568`); d is the prop's own velocity as its transform tracker
  measures it (`[dmo+0xA4]+0x90` = last update's displacement / dt, `82E0C578`), about 0 for a resting prop. So for a
  resting prop the cap is 5 / mass m/s (20 kg: 0.25 m/s) and 15 / mass rad/s, and from 200 kg on the prop is stopped.
  Verified in the callback decompile that the |d| >= 0.25 test guards only the non-actor contact record: the actor
  branch calls `82C530F0` and returns before it.
- **Change:** `prop_dynamics::bail_clamp` (pure, the formula above) runs once per prop per tick when a bailing pusher's
  volume touched it this tick, with d = the prop's velocity before this tick's pushes, then wakes it.
  `PropDynamics::set_bailing` takes the bailing pushers; `GamePhysics::step_props` passes the local skater while
  `board_wiping_out` is set (our gate: retail's actor byte is not decoded). Values in `PropSolverSettings`
  (`bail_clamp`, `bail_linear_factor` 5, `bail_angular_factor` 15, `bail_heavy_mass` 200, `bail_blend` 0.5), mod keys
  in `set_tuning('props', {solver = {...}})` with validation, read back by `get_tuning`, reset on mod disable.
- **Tests:** `bail_clamp_caps_light_props_and_stops_heavy_ones`, `a_bailing_pusher_does_not_throw_a_bin`; prop and
  tuning tests pass (82). Not play-tested.
- **NOT RETAIL YET:** NPC skaters do not report a bail to the prop step (replay NPCs have no bail state, simulated
  NPCs do not push props); the gate is our wipeout state, not retail's byte; d is the solver velocity, not the
  tracker's displacement.

## Open questions

- Retail parity: every DMO is dynamic and box-approximated; retail drives DMOs through `LWDynamicObjectMan` with
  per-type characteristics (230 `livingworld_dynamicobject_characteristics` records), priorities, census spawn /
  cull rings and safety areas. Planned as milestones D0 onward (dmo-plan).
- Grind probes see only the static world (props not grindable yet), multiplayer is host-local (#15 known
  limitations); memory on DownTown is heavy (#15 notes).
- Board stuck inside a prop (bench near the Aletown spawn, frame drop): #15's push nudged a prop every tick while a
  skater volume sat inside its render-AABB box, so a bench never slept and rebaked (and rebuilt the prop layer's
  query index) every tick. Fixed 2026-10-05 with a bounded, data-driven push and depenetration (`PropTuning`,
  per prop type overrides, resource `PropTuningSettings`); see doc 26 "Board stuck inside a prop". Still open: the
  render-AABB box is solid under seats where the mesh is open; retail's collision for these DMOs is not recovered.
- Grab button: A (#15's choice) was the retail sprint button and grabbed props while running; it is now a held RB
  (GrabWorld, the gate of retail 82D324B0), release drops. Placement (B) is still #15's choice. See doc 26.
- Move Object speeds (push / pull / side / turn) are engine values until retail state 502 is decoded; see
  "Grabbing spins the player" above.

## Code reference: prop_dynamics.rs

Detail moved out of the code comments of `crates/skate-game/src/physics/prop_dynamics.rs`; each comment there links its section here.

### Prop body model

Dynamic rigid bodies for DMO prop instances (Phase 2a).  Every spawned prop gets a box body built on the TU3 rigid-body integrator (`integrate_body_rates`): gravity and cool-down/sleep come from the retail simulation step; the mass properties are the retail rounded-box finalize path (`primitive_mass_properties`) with the instance's scaled template AABB. Density is the authored MOBJ per-object value (`ObjectPhysics`, schema 3+); friction, restitution and linear / angular drag come from the prop type's retail DMO data ([`PropDynamics::set_type_data`]), with the authored MOBJ values (project defaults friction 0.55, restitution 0.05, damping 0.05/0.15) only for props whose type data is missing.  Narrowphase uses the recovered GP pair query (`primitive_pair_contacts`): box vs static-world triangles, box vs box for other props, and box vs the skater's board/skeleton volumes for pushes. Contact response is the retail row solver the board uses (ContactBatchBuild 82AE10C8 rows, 25 iterations of 82AE27D0, `PropSolverSettings`); the engine's older impulse pass stays selectable as a mod option. Sleep is the retail counter (integrator 82AE6590, sleep pass 82DC3130) with the DMO island values.  Props start asleep and cost one AABB test per skater volume per tick. A skater contact or a moving prop wakes them. Moved instances re-bake their triangle range in the prop collision layer so skater queries stay exact. The held (carried) prop is exempt from both skater pushes and the rebake: while carried it is velocity-driven and its layer triangles are parked far below the world so they cannot push the carrier.

### Prop tuning

One value set is the default for all props; `PropTuningTable` can replace it per prop type (the MOBJ template name, the stable id a mod uses). The defaults are #15's constants plus the caps from doc 26 "Board stuck inside a prop"; no retail values for DMO contact response are recovered yet.

### Upright window

Retail DMO self-righting ("Upright", doc 27 "Upright"). The phone's per-object Upright posts cMsgUprightDMO; the DMO manager slot +40 82C4B8C0 sets DMO+4464 bit 0x40 and zeroes the timer DMO+4376. While the bit is set the DMO update 82C56780 adds `tick_seconds` to the timer and clears the bit once it exceeds `window_seconds`, then (same update) 82C573D0 measures the angle between the body's up row and world up: below `stop_angle_deg` the bit and timer are cleared; otherwise it builds an angular command that the DMO's own angular slot 37 (82C52EE0 -> 82D9CCF0) writes into the body's angular accumulator (+160), waking the body and marking it commanded. External yaw commands (82C52E68) are refused while the bit is set; the linear Move Object command (82C52DC0) is not gated. The defaults are the retail constants; every field is a mod knob (`sdk.world.set_tuning('props', {upright = {...}})`), reset on mod disable.

### DMO island settings

Island settings of the DMO simulation. Retail 8275DCC8 passes a 52-byte block to the simulation ctor 82DC2840, which copies +16 -> island +176 (solver iterations), +32 -> island +172 (sleep energy) and +36 -> island +168 (sleep counter cap; also the sleep pass threshold sim +204). The defaults are those retail values; every field is a mod knob (`sdk.world.set_tuning('props', {solver = {...}})`), reset on mod disable.

### Bail clamp 82C530F0

Retail's bail clamp `82C530F0` on one prop: `w` = inverse mass (motion record +0x7C, b209), `d` = the prop's own velocity as its transform tracker measures it (`[dmo+0xA4]+0x90`, last tick's displacement / dt, written by `82E0C578` from the DMO update, b210); ours: the prop's velocity before this tick's skater pushes. The linear velocity is pulled into the ball of radius `mag` around `n * mag` (n = d / |d|, mag = blend x (max(cap, |d|) + cap), cap = factor x w); the spin is capped at the angular factor x w, or zeroed for a heavy prop (and the linear cap is 0). Returns (linear, angular); `None` for a static body (w = 0).

### Contact material block

Friction pair `[static, dynamic]` of a retail body contact material block. The block is three floats at physics component +48 / +52 / +56 = {static friction, dynamic friction, restitution (DMO data +272)}, written by 82C550A8 and pointed at by every body's +80; the collision-object builders 82DC3A68 / 82DC4158 / 82DC4588 copy it to CO +116..+124 and aaCollision 8277A508 combines two objects' blocks with 82763078 (static max, dynamic max, restitution min = [`combine_contact_materials`]).

### Per type material data

Per prop type material data. Retail reads these from the DMO type data (DMO+4380 -> +4, ctor 82C51E28): the layout of the type's vault record of class `livingworld_dynamicobject_characteristics` (see [`dmo_type_blocks`]). Each body carries the retail values of its type (resolved at map load from the installation's stock vault); a mod's `carry.by_template` entry overrides them field by field. A `None` left after both falls back to the authored MOBJ material (only props whose type record is missing, e.g. an older setup without the type map: NOT RETAIL YET there).

### Box inertia shape

Box inertia shape (DMO data +16 scale, +32 offset): 82C4E568 takes the body's AABB half extents x scale + offset as the box 82C47FC8 fills the inverse tensor from. `None` = the class default record's [`DMO_DEFAULT_INERTIA_SCALE`] / zero when another body field is set, else the authored box inertia.

### DMO type record layout

Retail values of one DMO type, read from its record of [`DMO_TYPE_CLASS`] (parents included). The DMO constructor 82C51E28 keeps the record's layout at DMO+4380 -> +4; schema layout offsets (skaterschema): +272 restitution (`Hash_5CCD5998E03C299B`), +312 upright flag (`Hash_C4D8A03586A31915`, -> DMO+4465 bit 0x10 and 82C4B960's record+272), +316 / +324 upright pair (`Hash_E0101A9DFD63DEE9` / `Hash_CDA7A31C5EDBEB6E`), +320 / +328 default pair (`Hash_6E0BB4F5881A4841` / `Hash_086956BCA2187458`), read by 82C53EF8 / 82C550A8; +308 `LinearDrag` and +336 `AngularDrag`, read by 82C4E568 into the body's Inertia (+32 / +36), with +304 mass (`Hash_E5778CDD4576D890`), +292 / +296 velocity caps (`Hash_4890392C91829954` / `Hash_BAA01E2BA1237455`) and the +16 / +32 inertia box scale / offset vectors (`Hash_F4D1C84C36A854AC` / `Hash_D3CDE380DBB3ADC0`). The held pair is the retail constant (`commanded_material`), not type data.

### Body material choice

The body's own contact material block (82C53EF8 / 82C54BF0 -> 82C550A8): while commanded {held pair, restitution}; otherwise the free pair, which for a type with the upright flag (data +312 bit 0) is the upright pair while `up_y > upright_cos` (82C54B00) and the default pair when tipped. Pure function of the commanded bit and the up axis.

### Body inertia 82C4E568

Body `index`'s Inertia (82C4E568, filled once when retail builds the body and never switched by the commanded block): with type data, mass (data +304), velocity caps (+292 / +296), drag (+308 / +336) and the box inertia of the AABB half extents x +16 + +32 ([`dmo_body_inertia`]); a mod's `carry.by_template` fields over it. Fields neither sets keep the authored MOBJ values (density mass, box inertia, damping, no caps: NOT RETAIL YET, only without type data). Pure function of the type data, the mod rules and the authored box, so every peer gets the same.

### Prop grab objects

Every prop with grab splines as a grab-scene object of the world-object provider (scene `+4084`, query mode bit 0x04; single-player worlds use it, not the DMO provider, b54): template origin and basis as the frame, points scaled like the body, linear velocity as the record vector, type-2 records. Ids: object `PROP_GRAB_TAG | grab slot`, spline / geometry `PROP_GRAB_TAG | grab slot << 6 | index` ([`Self::prop_of_grab_key`] maps a key back to the prop id). NOT RETAIL YET: the assembly is a stand-in with the object id (the `+172` object is not identified).

### Prop grab assembly 82585F58

82585F58 (b227): the part (assembly+8) is the prop's one body, its rates (part+0x4C) the body's rigid body: words 56..65 = its Inertia (inverse tensor, inverse mass, spherical, max linear / angular velocity, drags; the tensor's w lane is not read), +144 = angular velocity, +160 = center of mass. Move Object reads +216 only as a null gate (82D442D0 / 82D44A10), so the stable prop id serves as part and rates identity.

### Prop world query

Prop volume against static world triangles: the physics/world query (TU3 8277B720 via triangle dispatch 8277BC58), NOT the GP volume-pair query 82AD43A8. The world query forwards the query context's object byte (+61) into triangle fixup (82AD3130), which for objects accepts a contact across a welded flat edge (cosine 1, no convex bit) while the normal stays within convexity_epsilon of the face (acos(1 - 0.01) = 8.1 deg) and does not reject disabled vertices. The pair query passes false and drops every such contact: a box lying a few degrees tilted on a tiled floor lost all floor manifolds and fell through (docs 26, "contact gap"). Limit = the body's own padding, the same gap the static resolver accepts (`gap > contact_padding` is skipped there); no velocity prediction, as the prop solver has no speculative rows.

### Move Object command slot 9

Move Object command for the held prop, as retail interface slot 9 applies it (spec section 7: 8275FF00 queue -> flush 827601F0 -> DMO handler 82C4C370 / 82C4C3E0 -> sinks 82D9CC78 / 82D9CCF0), once per 60 Hz physics step, before this step's contact solve: - skipped for an unknown, locked or non-dynamic body (retail gates DMO+4464 bit 0x08 and component+36; props have no lock state yet); - wakes the body and clears its sleep counter on EVERY command (82ADF7B8), zero or not; - linear: an acceleration with no mass factor at the center of mass (`v += L dt`, no torque; the accumulator +144 already holds gravity, which our integrator adds for every prop); the vertical argument is dropped (82C4C370 forwards only &linear); - angular: the yaw command replaces the angular accumulator (+160 = (0, Y, 0), no inertia factor): any torque queued on the body is discarded and `w += (0, Y, 0) dt`; contacts still change pitch and roll in the solve; - marks the body commanded, so its parameter block switches to the commanded block on its next step (82C53EF8).  The command lasts one step: the carry re-sends it every tick and our prop step runs once per tick (no substeps). `grip` is used only when a mod turns `apply_at_com` off. Returns false if the id is unknown.

### Upright start

Start the self-righting window of one body (retail cMsgUprightDMO -> DMO manager slot +40 82C4B8C0: DMO+4464 |= 0x40, timer DMO+4376 = 0). Retail sets it only when the DMO's slot 28 test (82C564D8, physics body field +28) returns 0, the same test that offers Upright on the phone (82666748 -> 82C4B578); that field is not decoded, so ours refuses only an unknown id or a body without dynamics (NOT RETAIL YET). Restarting an open window zeroes the timer, as retail does. Returns false if refused.

### Upright pass 82C56780

The DMO update's righting pass (82C56780), once per step before the contact solve, for every body with an open window (asleep or not): the timer advances and closes the window past `window_seconds` (that update still sends its command); a tilt under `stop_angle_deg` closes it and zeroes the timer; otherwise the command goes through the DMO's angular slot 37 (82C52EE0): skipped for a body without dynamics, else wake, mark commanded (DMO+4465 0x02) and replace the angular accumulator (82D9CCF0 writes +160), integrated like the Move Object yaw command (`w += C dt`).

### Prop contact rows

Retail contact solve for every awake prop at once: one row per manifold point (A = the prop, B = the triangle or the other prop, normal from B toward A as the pair queries return it), built by the retail ContactBatchBuild (82AE10C8: targets in displacement units, predicted separation v dt + separation + a dt^2, restitution -v dt e) and iterated `iterations` times by 82AE27D0 (contacts only). Returns the per-body correction buffers, indexed by body (the integrator turns the +0 / +32 pair into velocity, +16 / +48 into position only). No slop, no correction fraction, no per-tick cap (retail has none).

### Move Object yaw rate PID

A held right stick turns the prop at the retail yaw-rate target and no faster. 82D45318 [code, 0x82D45BC8..0x82D45CD0]: yaw error = w - 60 x (facing change since the previous tick, +384), PID 20 / 0 / 40 with the output accumulating (integral action) and clamped to 6 rad/s^2. The retail math on a free yaw body (`yaw_rate_feedback_settles_at_the_target_rate` in skate-core) spins up at 0.1 rad/s per tick, peaks 0.6 % over |w| and settles at |w| with zero steady error; the expectation here is |w| from the command itself (curve BFB3BEF0BB2661C0(|lever|) x rot x gain +1160).

### Upright command values 82C573D0

82C573D0 values: stop under 10 deg, axis up x world-up, speed 3 x (min(tilt, 70 deg) - 5 deg) for |A| <= 1.1, command (target - w_axis - 0.1 w_perp) x 60, fallback to the body's X / Z axis above 120 deg.

### Held prop as ped obstacle

Retail [code]: the hold sets only DMO+4464 bit 0x20; the obstacle-off gate is a different word (+144+4252), so a held prop stays a NavPower obstacle (cut when slower than 0.4 m/s, moving avoider when faster). Ours: cut, or solid for the ped's step while moving. The test's control is the rule "held = ignored": the ped then walks into the prop.

## Code reference: prop_carry.rs

Detail moved out of the code comments of `crates/skate-game/src/physics/prop_carry.rs`; each comment there links its section here.

### Prop carry model

Buttons (raw controller flag bits, see `CarryButtons`): holding the retail GrabWorld button (RB) grabs the nearest prop in reach and keeps it while held; releasing drops it. B toggles placement mode while carrying, and releasing the grab button in placement mode confirms the ghost pose.

A is the retail sprint button: the derived controller's held timer for action 80 (slot 20) publishes `OB_Sprint` (8259AA8C, `offboard_intentions.rs`), so it must never grab. Retail gates the offboard grab-object decision (82D324B0, `biped_ground/grab.rs`) on Processed2476 bit 22, GrabWorld, which the input listener emits while raw flag bit 28 (action 73, RB) is held (8259AF68): a held button, not a toggle.

Carry is retail Move Object (state 502, research note move-object-retail.md): the held prop stays a normal dynamic body (gravity, contacts, tipping) and every fixed tick receives one bounded command, a horizontal linear term plus a yaw term from two velocity-tracking controllers (82D45318, `skate_core::player::offboard::move_object`), through `PropDynamics::apply_move_command`. The prop leads and the skater follows its grab edge (82D45D30): `PropCarry::skater_target` is read by `biped_ground`. The held prop neither receives skater pushes nor pushes the skater back: `PropDynamics::set_held` exempts it from volume pushes and its collision-layer triangles stay parked at `HELD_PARK` until the drop rebakes them.

Placement mode (Phase 4): the prop keeps following a target pose relative to the carrier, frozen mid-air by the per-tick velocity overwrite, while the right stick adjusts distance (Y) and yaw (X) and DPad up/down adjusts height. Releasing the grab button confirms: the prop is dropped at the ghost pose and the layout sidecar is rewritten. B cancels back to plain carry. Yaw applies a direct orientation snap; position still moves by velocity so contacts and the rebaked triangle layer keep working.

Layout persistence (`prop_layout.rs`): confirming a placement records `id -> (origin, basis)` and saves `settings/prop-layouts/<map>.json` next to the asset root (same convention as `settings/gameplay.json`). Loading a map teleports saved bodies to their stored poses before the first sync.

Restrictions: grabbing requires `BipedGround`; a single prop at a time; the grab is kept while the held grab record qualifies (retail 82D44A10 -> CanGrabSpline 82E08EE8 at the grip, see `still_holds`), and dropped when it stops qualifying or when leaving the on-foot states (`BipedGround` / `OffBoardPushing`; never saves). While held, the retail grab-object byte (`OffBoard304`, published in `player_state/publication.rs`) keeps the selector in `OffBoardPushing` and the MotionGraph in MovingObjectNew, so carrying must not treat state 502 as leaving the ground. Drop keeps the current velocity, so releasing while moving throws gently; re-sleep is the natural cool-down.

Locomotion while holding: retail's producer 8259C4B0 turns the raw left stick into OB_ObjectMvX/Z and the right stick X into OB_ObjectMvRot. The command reads them in the prop's latched grab-edge frame: Z pushes / pulls along the edge normal, X slides along the edge, an off-center push turns the prop through the lever-arm curves, the right stick turns it.

Multiplayer: a `PropCarry` is one player slot's state; its Move Object controller is plain data (`controller_snapshot`), the command is a pure function per fixed tick. Prop bodies and layouts are host-local; a host would replicate held id, body poses / velocities and layout writes. No transport is implemented.

### Interim grab record

The interim grab record of a held prop: which vertical box face is held (local axis index and side) and the grip position along its edge, both in the prop's own frame so the grip turns with the prop. NOT RETAIL YET: the stand-in for props without authored grab splines (and for every prop while `SKATE_PROP_GRAB` is off); props with splines carry by their authored record ([`PropCarry::frame_for`]). The face toward the skater at grab time is the grab edge.

### Carry buttons

Which raw controller flag bits drive carrying. The bits index the packed button word of `DerivedControllerInput` (word 6 previous, word 13 current; bit = 101 - action for actions 74..81, bits 28..31 for actions 73..66). Defaults are the retail buttons; a host setting or mod may rebind them.

### Ground grab decision

The Ground grab decision this tick (82D324B0, `biped_ground::grab`): `Some(Some(descriptor))` when a validated record qualified (state +144, descriptor +152 / +156), `Some(None)` when none did or in another state. The game always passes one: a carry then starts only from the Move Object enter's bind of the published record (`bind_published`, b233). `None` (host tests, the HUD) has no decision and keeps the interim pick (nearest prop within `grab_range`, its nearest record).

### Grab frame per tick

The grab frame and record of prop `id` this tick. Props with authored grab splines (with `SKATE_PROP_GRAB=1`): the records are rebuilt from the body's current pose (82D44A10 path A); without a binding (`bound` `None`) the best record from the skater position (82D4D150 mode 0) is bound with a new grip (82D444A0 full), with one the record of the same descriptor keeps its grip (82D444A0 continue); the frame is the record at the grip (82D45D30). Other props: the interim box edge `edge` (the face toward the skater when `None`). Bindings are updated in place.

### Regrab path B

Path B of 82D44A10: the prop's best other record from the skater reference (82D4D150 mode 1 without the held descriptor) that passes 82E08DB8, bound with a new grip (82D444A0 full). NOT RETAIL YET: the candidates are the held prop's own records (retail asks the owner's validated records), owner flag 0x40 and the held record's +196 / +216 are taken as set.

### Carry weight and orbit logs

CARRY_WEIGHT once per grab (b284: a held prop's weight is only these two curve outputs, set at the grab; a light dumpster means a light mass or yaw inertia here). CARRY_ORBIT while turning: retail turns the prop about its center and the skater walks round it, so the skater's angle round the center should follow the prop's heading.

### Follow step

Follow step after the command (this tick's latch): +416 steps toward the edge and that step is the displacement handed to the character move (82D44A10 -> 82BDF268). NOT RETAIL YET: 82BDF268 itself (sweep, step-up, weight +1124); here the skater root is moved by the same step (the walking job's velocity override in biped_ground), so the live body offset never feeds back.

## Code reference: skate-core move_object.rs

Detail moved out of the code comments of `crates/skate-core/src/player/offboard/move_object.rs`; each comment there links its section here.

### Move Object mechanism

Move Object (off-board grab and push, physics state 502): the per-tick command retail 82D45318 sends to the held dynamic object, as a pure function over plain data (no ECS, no I/O).

Retail mechanism [code, TU3 recomp]: every 60 Hz tick the held object gets a bounded command, a horizontal linear term plus a yaw term only, from two velocity-tracking controllers (PhysicsControllerData, update 82D4E118). It is never position- or velocity-forced, and there is no pitch, roll or vertical term (lift gain FDE807D9B85A6AC2 = 0), so gravity, contacts and tipping stay with the normal rigid-body simulation. The skater follows the object's grab edge (82D45D30), not the other way round.

Every tuning value is data: attribute collection class `3EDA5B140604613D`, key `default` (loaded by skate-game); the [`MoveObjectTuning::default`] values are the stock values for tests and a missing collection. Image constants (slew 4.0 per tick 0x82257308, filter 0.9 / 0.1, blocked decay 0.95 and gain 0.5, lever coupling -0.25 0x8208ED00) are fields too, so a mod can reach every number.

Multiplayer: [`MoveObjectController`] is the whole per-carrier state, plain `Copy` data with a flat `to_array` / `from_array` form; the command is a deterministic function of (tuning, state, input), run once per fixed tick.

### PhysicsControllerData

`Sk8::Physics::PhysicsControllerData`: four floats. 82D4E118 [code]: `filtered = (1 - filter) * filtered + filter * error`; `output += proportional * error + filtered_gain * filtered + derivative * (error - previous)`. The output accumulates; the clamp is not inside the controller, but the caller writes the bounded command back into the output (anti-windup, see [`command`] steps 8 and 10).

### Hold qualification

Hold qualification while grabbing (82D44A10 -> 82E08EE8 at the grip distance +1128), from physics_state_offboard `default` [data]: grab box half extents GrabBoxSizeGrabbing (+0), its offset GrabBoxOffset (+32), GrabSplineAngleLimitGrabbing (+452, degrees, approach angle) and GrabSplineMaxAngleToHorizontalGrabbing (+436, degrees, edge slope).

### Skater follow

Skater follow (82D44A10 before 82BDF268) [code]: the follow point (+416) steps toward the target frame's edge point (+192) moved `follow_reach` (0.65, image 0x820BB0EC) along the latched frame toward the skater, at the skater root height plus `follow_height` (0.72, 0x8220E144). The step is the anchor velocity (+624) x `tick` plus the rest clamped to `follow_step` m (0.1, 0x820641A8; 82BD41B0).

### Anchor velocity

Anchor velocity (+624, 82D46610) [code + data]: the anchor is the grip point moved `anchor_reach` toward the skater (96ECC98838ECCC11 = 0.7, this collection), y dropped; v = keep x v + new x (anchor change / tick) with keep 0.85 (0x822250F8) and new 0.15 (0x820994B4).

### Hand IK while holding

Hand IK of the held update (82D46610 sets +1200 bit 0x40, 82D45008 steps the weight +1132) [code + data]: on once `hand_ik_enter` (+1180, 5E35DB02BE697A58 = 0.7216) > 0, the state time is at most `hand_ik_window` (the larger x end of curves 1348E9A1F213B42D / 702F25BA3A5AAA56, 1.0) and 1 - `hand_ik_curve` (702F25BA3A5AAA56) at the state time exceeds `hand_ik_threshold` (0.1, 0x820641A8). The weight moves `hand_ik_rate` (0.2, 0x82099280) per tick; the targets are clamped to `hand_ik_reach` (0.65, 0x820BB0EC) around the animated hands (82BD9728 / 82BD97D0).

### Command 82D45318

Port of 82D45318 steps 1 to 10, signs as in the code: lever = dot(-edge, center - grip), rot = min(1, sign(lever) curve(|lever|) MvZ + MvRot), w = -(curve(|lever|) rot gain), fwd += 0.25 lever w, yaw command sent as (0, out, 0) about +Y (slot 9 angular sink, right-handed like our world). The yaw error is the target minus the measured yaw rate (the facing change since the previous tick x 60, same rotation sense: +Y turns +Z toward +X), so the feedback is negative. Edge direction: retail builds +320 from the hand points (82D45D30, sense not traced); taking it as `side_of(forward)` is the only choice for which an off-center push turns the object the way the push torque does (r x F about +Y). With it a positive OB_ObjectMvRot gives a negative yaw rate (clockwise seen from above, a right turn for the skater). NOT RETAIL YET: the edge sense.

### Heading latch

Heading latch [code, 0x82D455E0..0x82D4573C]: turning (|w| >= 0.1, 0x820641A8) stores the latch every tick (0x82D45714). Otherwise the wrapped angle between the facing and +368 (8296EBB0) is the drift; above the re-latch threshold (557FA142008FD7CE) the latch is stored, below it the store is skipped (0x82D4570C). The drift does not enter the yaw error. The latched side row is +400 = -(+144) [code, b240 / b241]: +144 = Y x forward = `side`, so the stick's x moves the pair to the skater's right, (-f.z, 0, f.x).

### Yaw controller

9. Vertical: lift gain x height error; stock 0 and not applied. 10. Yaw controller [code, 0x82D45BC8..0x82D45CD0]: 8296EC98(+384, now, axis (0, 1, 0) at 0x82139A20) = acos(dot) of the normalized facings, 2 pi - acos when cross(+384, now) . axis < 0 (2 pi at 0x821647F0), 0 for a vector shorter than 1e-2 (|v|^2 vs 1e-4 at 0x8209BE90); wrapped to [-pi, pi) with 1 / 2 pi (0x82139A60) and 2 pi (0x82139A50); then +384 = now (every tick, both latch branches). Rate = wrapped x 60 (0x822F860C); error = w - rate. For an upright object the signed angle about +Y is the heading change, which is what the port measures.

### Board on grab

Board part of the Move Object enter 82D442D0 (0x82D44304..0x82D44364) [code, TU3 recomp]: a switch on SkateboardController+448 (`cmplwi 5`, above 5 skips). 0 (stopped), 1 (held) and 5 (on the ground at the feet) let go and become 2; 4 (being retrieved) hides and becomes 3; 2 (free) and 3 (hidden) are kept. +444 is zeroed before either call, the new state is written after it. So grabbing an object drops a carried board where it is.

### Still holds

Held re-qualification of 82D44A10 [code]: CanGrabSpline 82E08EE8 on the held record (state+720) at the grip distance (+1128) along it, from the skater reference point (+272, bone 23), with the grab box placed on the skater frame (Player+192) by 82D2E250 from GrabBoxSizeGrabbing / GrabBoxOffset and the *Grabbing angle limits in degrees (x 0x3C8EFA35). False = retail stops holding (flag 0x20 clears, no command is sent). `skater_frame` rows: right, up, forward, position.

## Code reference: living_world/dmo.rs

Detail moved out of the code comments of `crates/skate-core/src/living_world/dmo.rs`; each comment there links its section here.

### DMO streaming core

Dynamic objects (DMOs: benches, bins, cones, ...) streamed by the living-world census, as retail does (research b97; doc 27 "DMO streaming").

Per census pass (`sub_826B7980`) [code]: 1. the circle from the `dynamicobjects` range record (same lerp as peds; retail data has no speed keys and no forward offset for DMOs); 2. cull (`sub_826BAD98`): a live, cullable DMO whose HORIZONTAL distance to the center exceeds the cull radius goes, with its whole linked group (`sub_82C52600`); then, once per pass, when the pool holds `cap` (49) or more live objects, the front of the eviction queue goes; 3. spawn (`sub_826B9D58`): placements within the outer radius, expanded by touching neighbors within 20 m so clusters come together, up to `budget` (49, 100 in fill mode) per pass; with the pool full a placement spawns only when its score beats the eviction front's, which is evicted for it.

The score (`sub_82C4A130` placements / `sub_82C55160` live) weighs priority, a count and the distance, with the five `livingworld.dynamicobjects` values (2.5 in front of the camera, 2.0 for the keep flag, 250, 300, 450).

NOT RETAIL YET: the score's count `n` (`sub_82C503F0`, meaning open) is 1; the overlap blocker (a live DMO in the placement's volume) is not modeled; touching (`factor 0.5`) is bounding spheres; the eviction queue is ordered by the live score (its insert point is not read); multiple observers are ours (retail runs this for one player).

### DMO keep state

[`Self::step`] with the live objects' keep state: a live object for which `kept` is true is scored as kept (retail's live score `sub_82C55160` sets the keep flag from the object's own state, research b184), so it is never the eviction queue's front while unkept objects are live. Retail still evicts the front every pass; only untouched props go, and they come back where they already were.

## Code reference: player/offboard/move_object/held_update.rs

Detail moved out of the code comments of `crates/skate-core/src/player/offboard/move_object/held_update.rs`; each comment there links its section here.

### Held update rebind

The rebind block of Move Object's held update 82D44A10, the hand points of 82D45D30 and the frame blend 82D46218 / 82D463D8 (research b64 [code, TU3 recomp]; verified the 0.5 hand factor and 82D43B20):
- every tick: the push latch (+1200 bit 0x02, set once |Player+736|^2 > 0.04) and the collision timer +1176 (+1/60 while Player+2484 bit 26 is set, else 0);
- the block runs only with the hand flag (Player+2476 bit 21), the timer at most 0.4 s and the latch clear; path A (a published best record and CanGrabSpline 82E08EE8 on the held record at the grip) refreshes the record (grip kept, no blend); path B (owner flag 0x40, 82D4D150 mode 1 without the held descriptor, 82E08DB8, the held record's +196 / +216 non-zero) re-grabs with a new grip, zeroes the anchor velocity and starts a frame blend only when it already held last tick; anything else loses the hold (+1200 bit 0x20 clears);
- 82D45D30: the hand points sit at grip +/- 0.5 x |hand bone 3 - hand bone 7| along the record, clamped to [0, length];
- 82D46218: the blend runs only when the jump D = |target - current| reaches T = threshold x 60, at rate -T / D per tick; else the frame snaps.

Multiplayer: [`RebindState`] and [`FrameBlend`] are plain per-skater data.

### Held hand IK

The hand IK of the held update: +1200 bit 0x40 (`enabled`) and the weight +1132. 82D46610 (82D469C8..82D46C9C) sets the bit during the grab's enter window ([`super::MoveObjectTuning`] `hand_ik_*`); only 82D444A0 full (a grab or a path B re-grab) clears it, so a re-grab after the window leaves the hands without IK, as in retail. 82D45008 moves the weight toward 1 while on, toward 0 while off. Plain per-skater data.

## Code reference: player/offboard/move_object/held_record.rs

Detail moved out of the code comments of `crates/skate-core/src/player/offboard/move_object/held_record.rs`; each comment there links its section here.

### Held record and grip

The held grab record of Move Object (state +720) and the grip along it (+1128), research b62 [code, TU3 recomp]:
- 82D444A0(state, full): `full` (enter 82D442D0 and the path B re-grab) copies the record's reversed bit (rec+200 bit 0x20) into +1200 bit 0x04 and places the grip at the nearest arc distance (82D2CFE8) of the skater reference (+272, bone 23), clamped to [h, length - h] with h = min(GrabSplineEndExclusion, length / 2). Always: the side test c = cross(rec+80 - ref, rec+64 - ref).y; c < 0 swaps the ends, negates the edge direction (+112) and toggles the reversed bit; when the record's bit then differs from +1200 bit 0x04 the grip is mirrored (length - grip) and the bit copied, so it stays on the same physical point of the edge.
- Path A of the held update 82D44A10 refreshes the record from the object's current pose every tick and runs 82D444A0 without `full`.
- 82D45D30 evaluates the record at the grip (82D2D2B0, arc distance).

Multiplayer: [`HeldGrip`] is the whole per-skater state (plain `Copy` data); the record itself is rebuilt from the object every tick.

## Code reference: physics/grab_view.rs

Detail moved out of the code comments of `crates/skate-game/src/physics/grab_view.rs`; each comment there links its section here.

### Grab visualizer

The grab visualizer (opt-in "Visualize Grabs", `SKATE_VISUALIZE_GRABS=1`): what the player can grab, drawn in the world from the same records the game decides with, and logged.
- Every record in grab range (the grab owner's validated set: the props near you on foot, the car spots near you on board) is an amber line along its spline chord, with a dot at each end.
- The one a grab would take now is green: a thick line, a ring pulsing around its middle and an arrow pointing down at it. On foot that is the record the Ground grab decision qualified (82D324B0); on board the car spot the skitch latch holds (82D39D98).
- `GRAB_VIEW` (when the state, the ready record or the records in range change): each record with its owner (prop id and template, or car spot), distance and height, and the nearest prop with grab splines when nothing is in range.

A viewer aid only: it reads the decision, never feeds it, so play is the same with it on or off.

## Code reference: living_world/dmo_stream.rs

Detail moved out of the code comments of `crates/skate-game/src/living_world/dmo_stream.rs`; each comment there links its section here.

### DMO streaming game side

DMO streaming in the game (doc 27 "DMO streaming"): the map's placed props run through the retail DMO census (`skate_core::living_world::dmo`, census slot 2 of 4) and a culled or evicted prop goes dormant (`GamePhysics::stream_prop`: body asleep and still, collision parked, model hidden); a spawn brings it back at its authored pose, as retail respawns a culled DMO from its placement record (research b98: nothing writes the live pose into the record; the moved-pose map only rebuilds records at a chunk reload, not modeled). Props in the player's saved placement layouts (#15, not retail) are never streamed, so layouts survive.

On by default, as retail streams its DMOs; `SKATE_DMO_STREAM=0` (or a mod) turns it off, and then every placed prop exists all the time. Logs `DMO_STREAM` (counts per change) and `DMO_STREAM_CHANGE` per decision.

## Code reference: physics/prop_layout.rs

Detail moved out of the code comments of `crates/skate-game/src/physics/prop_layout.rs`; each comment there links its section here.

### Prop layout sidecar

Sidecar persistence for placed prop layouts (Phase 4).

One versioned JSON file per map at `settings/prop-layouts/<map>.json` beside the asset root, the same user-data convention as `settings/gameplay.json`. Only confirmed placements are recorded; the map package itself is never modified. A missing, corrupt or foreign-map file leaves the authored poses untouched rather than failing the load.

## Code reference: grind_world/props.rs

Detail moved out of the code comments of `crates/skate-game/src/grind_world/props.rs`; each comment there links its section here.

### Prop grind rails

Grind rails carried by dynamic props (DMOs), retail provider 82C4C4E0. Each DMO part keeps its rails in its own model space (setup 82C535C0 fills the rail map at DMO+1796 from the part's EB001B list); every query re-places them with the prop's current matrix, so a moved or knocked prop takes its rails along and no grind state is attached to the prop.

## Code reference: modding/world_props.rs

Detail moved out of the code comments of `crates/skate-game/src/modding/world_props.rs`; each comment there links its section here.

### Mod world props

Mod-created dynamic props (doc 27 "Props created mid-game"): `sdk.world.spawn_prop` copies a map prop (model, collision, physics block, type data) through the engine's runtime prop path (`GamePhysics::spawn_runtime_prop`, the same path a released hand prop takes) and `sdk.world.remove_prop` / mod disable remove it again.

## Code reference: physics/biped_ground.rs (fork additions)

Detail moved out of the fork-added code comments of `crates/skate-game/src/physics/biped_ground.rs`; each comment there links its section here.

### Prop walk-over log

Diagnostics for walking onto props (bench walk-over bumps): which prop the walker's contact target or edge is on, the step height above the feet, and whether the step was taken or why not. Written when the prop or the outcome changes. Outcomes: `step` (target contact on the prop, rise over 5 cm: the contact classifier's step threshold 82D837C8), `flat` (target on the prop, no rise), `no-candidate` (packet flag 1024: no candidate before the forward limit), `obstacle` (contact correction pushes the walker back), `no-target`.

### Move Object skater follow

Move Object (502): the stock graph swaps OBGround's locomotion AttachIntents for MovingObjectNew's OB_ObjectMv set, and retail moves the OBJECT from them (82D45318, prop_carry) while the skater follows the object's grab edge: 82D45D30 builds the skater's target frame from the grab record, 82D46218 / 82D463D8 blend toward it, 82BDF268 moves the character there. The frame blend is a snap at retail data (it only blends when the frame jumps >= 60 m per tick: physics_state_offboard +448 = 1.0 x 60, 82D46218). The root yaw is NOT that frame: 82D46610 writes +1124 = wrapped angle to the edge frame x curve 023D73966B8669A5 at the time held, and 82BE1058 (from 82BDF268) turns the character by it, so the facing eases in over the first 0.5 s of a grab (0.18 of the angle at the grab) and turns the whole angle from then on (b243 / b245). The skater target is the root moved by the step of the retail follow point +416 published by prop_carry (the step is bounded there, 82BD41B0), one tick behind the prop. NOT RETAIL YET: 82BDF268's translation (the +288 hands step, then a pull toward +416 of at most 0.3 m); the walking job's velocity override moves the root onto the target each tick. The walking stick stays idle.

### Follow move contact bit

NOT RETAIL YET (part of the follow move above): the walking controller's approach (82D7F458..FDD0) steps toward the contact target projected onto the FACING line, so following a prop that slides along its edge would come out as a forward step. Retail 502 never runs that job (82D4E2F8 is only submitted from BipedGround 82D30D30); it moves the character with 82BDF268, not decoded. Until it is, the follow move drops the target-contact bit (2) for this job only (support contact bit 1 still keeps the feet on the ground; no 0.3 m step-up).

## Code reference: physics.rs (fork additions)

Detail moved out of the fork-added code comments of `crates/skate-game/src/physics.rs`; each comment there links its section here.

### Reset one prop

Reset ONE object (retail cMsgResetDMO, doc 27 "Object Dropper and reset"): the phone's per-object Reset posts it, PlayerUI's handler 8289A048 calls the DMO manager's reset (vtable 0x82323254 slot +36, 82C4B5F0), whose worker 82C4B780 looks up the object's spawn record and puts the object back on the record's transform in one step (no fade or tween in that path). Ours: the authored pose, at rest and asleep, collision rebaked, the saved layout entry dropped. Refused (false) for an unknown id and for the held object (NOT RETAIL YET: retail's held case is undecoded). The single authority for resets.

### Spawn push acceleration

An AI spawn push: [`Self::set_context_velocity`], and the acceleration sampler's previous velocities take the pushed value, so the push itself reads as no acceleration. Outcome-matched: retail's spawn-placed skaters ride off and do their recorded tricks; with the one-step velocity jump read as acceleration, every placed NPC played the non-interruptible `RidingIdle.Bumped` clip for ~0.6 s and a recorded trick inside it never played (b194).

## Code reference: physics/mass.rs (fork additions)

Detail moved out of the fork-added code comments of `crates/skate-core/src/physics/mass.rs`; each comment there links its section here.

### DMO body inertia fill

TU3 82C4E568 Inertia fill for a DMO body from its local AABB half extents: inverse mass = 1 / mass (+16), caps and drag copied as is (+24 / +28 / +32 / +36), and the box inertia of 82C47FC8 on `h = half_extents * inertia_scale + inertia_offset` (vmaddfp, fused). When any of h.x, h.y, h.z is not > 0 (NaN included) retail uses (1000, 1000, 1000) instead (0x82256FE8). 82C47FC8: k = (1/3) / inverse mass, inverse tensor = 1 / (k (h.y^2 + h.z^2), k (h.x^2 + h.z^2), k (h.x^2 + h.y^2)) with two Newton steps on the estimate, +20 = 1 / the smallest inverse moment.

## Code reference: input/offboard_intentions.rs (fork additions)

Detail moved out of the fork-added code comments of `crates/skate-core/src/input/offboard_intentions.rs`; each comment there links its section here.

### Object move inputs

Object-move inputs while carrying a prop (retail Move Object mode), 8259C4B0 called from Fill825999F0 with the current RawControllerInput (derived words 7..13). The stock OffBoard AG forwards all three to the MG, where MovingObjectNew attaches them to the same-named skeleton-input channels:
- OB_ObjectMvX = raw left X * x_gain(|a|/pi);
- OB_ObjectMvZ = raw left Y * z_gain(|a|/pi);
- OB_ObjectMvRot = clamp(raw right X + sign(a) * rotation(|a|/pi) * s, -1, 1).

`a` is atan2(x, -y) wrapped to (-pi, pi]. The scale `s` (caller f21) is not resolved; it only multiplies the rotation curve, which is all zero in the shipped data, so the left-stick term is left out.

## Code reference: player/offboard/grab_scene/qualify/polyline.rs (fork additions)

Detail moved out of the fork-added code comments of `crates/skate-core/src/player/offboard/grab_scene/qualify/polyline.rs`; each comment there links its section here.

### Spline point at along

82D2D550: the spline point at a signed position `t` along the record, from the middle of its ends (the skitch frame step 82D48148 and hand targets 82D4A378; research b148). At or past +-half (`+180`) the ends (+64 / +80); otherwise u = t + half (reverse bit `+200` 0x20: half - t), and the points are walked first to last, each segment counting its length projected onto the first -> last direction (floored at 1e-4, 0x8209BE90); the first segment that takes the total past u holds the point, stepped back inside it, to world by the record frame. Unlike 82D2D2B0 (`at_distance`) the order never reverses and lengths are projected.

## Skater vs prop mesh

2026-10-22, living world todo `living-world-ramp-prop-ride.md` (USER-ASKS 255), research b501
(research b501).

- **Problem (laptop session 2026-10-22, Black Box park):** "Trying to skate one of the ramp props didn't work at all,
  the prop moved and my character fell inside of it." (DMO_Glbl_mediumQuarterPipe_1002, vault quarterpipe_medium,
  250 kg; ridden at 16:41:01, wipeout reason 1, the body sank into it.)
- **Cause [code, verified]:** the skater push collided the skater's volumes with the prop's box (the AABB of its
  collision triangles). On a ramp the box includes the air above the slope, so a board on the slope was "inside" and
  shoved the prop along the box normal with the full closing speed every tick (under the PROP_SHOVE log threshold);
  once the prop slid away, its one-sided triangles never pushed the skater back out.
- **Retail [code from b484 / b485 / b234, inferred for the outcome]:** the skater meets a DMO through its own mesh
  (ClusteredMesh, one-sided, edge codes), never a box; the DMO callback 82C54618 adds no actor impulse.
- **Change:** `prop_dynamics.rs` `skater_mesh_manifold`: a skater volume tests the prop's posed triangles in the prop
  layer with the world triangle test (`primitive_triangle_world_contacts`, the same one-sided test the skater's ground
  uses); the deepest contact drives the push. The box stays as the cheap bounds reject and as the fallback for a prop
  with no triangles. Mesh contacts get no overlap nudge (the nudge is ours).
- **Still ours (NOT RETAIL YET), replaced 2026-10-25 by the rows below:** the push itself was the impulse model above
  (share of the closing speed through the reduced mass), not skater rows in the prop solve.
- **Test:** `riding_up_a_ramp_prop_does_not_shove_it` (a wheel gliding up a wedge prop's slope leaves it in place).

### Skater contacts as solver rows (2026-10-25, USER-ASKS 357, research b617)

- **Problem (desktop session game-20261025-200102, Black Box park, DMO_Glbl_mediumQuarterPipe_1003, 250 kg):** "ramp
  prop on blackbox map still moves when I skate into it." "I tried to ride into it in its original position and it
  didn't work. and then i moved it and tried again and it moved worse." Log: rides at the spawn pose 02:09:11 to
  02:09:25 (the board reaches the wood about 0.9 m up, then goes airborne), carried 02:09:28 to 02:09:34 (set down at
  [-4.57, 1.03, 9.17], asleep), rides 02:09:36 to 02:09:40. No line logged the prop's pose outside carrying.
- **Cause [code, verified]:** the mesh change above still pushed with our impulse: closing speed x reduced mass
  (75 kg pusher) x `push_transfer` 0.5, capped at `board_push_speed` 6 m/s (`prop_dynamics.rs` defaults), applied
  before and outside the prop solve, and to resting (asleep) props too. The old test glided along the face (no closing
  speed), so it never saw a board driving into the slope.
- **Retail [code, b617; builds on p20, b182, b230, b231, b234]:** board parts, skeleton bodies and DMOs are bodies of
  one `rw::physics` simulation; a skater-vs-DMO pair is an ordinary two-body contact row (8277A508 -> 82AD43A8 ->
  rows 82AE10C8 / 82AE1778 / 82AE1AE8 -> solve 82AE27D0; materials 82763078). No push mass, transfer share or speed
  cap. 82AE1AE8 fills each side's mass terms only under its own `state & 4` (re-checked in Ghidra): a sleeping DMO is
  an immovable support. Nothing in the physics core wakes a body on contact (only 82ADF7B8, no contact caller).
- **Change:** with `props.solver.skater_rows` (default on) a skater volume's mesh contacts are rows in the prop's row
  solve (`row_corrections`), solved in the same iterations as its floor rows: the volume is a body with its own
  velocity, its own reaction slot and mass `board_row_mass` (8 kg, our board solver's `board_mass`) for board volumes,
  the actor's push mass (75 kg default, peds 10) for body volumes; only the prop's correction is used. A closing touch
  wakes a resting prop (OURS: retail's wake source is not found; the user's account is that props move by mass); 2026-10-28, asked whether riding into a resting cone or trash can without bailing moves it in retail, the user said yes, so research b619's bail-only reading is incomplete and is not ported). A
  bailing actor's contacts add no rows (the bail clamp handles them). The box fallback (props with no mesh) and
  `skater_rows = false` keep the impulse push. Mod keys `set_tuning('props', {solver = {skater_rows, board_row_mass}})`,
  validated (mass 0..=1000), read back, reset on mod disable.
- **Diagnostics:** `PROP_PUSHED prop= moved <m> by <n> skater pushes (...) from [..] to [..]` when a skater-touched
  prop falls asleep again.
- **Test:** `a_board_driving_into_a_heavy_ramp_does_not_slide_it` (a board at 6 m/s driving into a 250 kg wedge's
  slope for 30 ticks: under 2 cm as rows); prop tests pass, data-gated `downtown_dragged_props_rest_on_the_floor`,
  `dmo_streaming_keeps_49_live_props_round_the_spawn` and `installed_map_props_resolve_retail_type_data` pass.
- **Open:** retail's wake source for a resting DMO (BODYWAKE hook on 82ADF7B8, spec b231); whether the skeleton is
  dynamic or keyframed while riding (body volume mass); the retail slide distance of a ridden 250 kg ramp (no trace);
  why the first ride at the spawn pose went airborne at 0.9 m (needs the new log).

### Skater push mass: each body's own mass (2026-12-26, research b617)

- **Problem:** skater body (skeleton) volumes pushed props with one 75 kg stand-in (`PropTuning::skater_push_mass`),
  in the rows and in the impulse push; board volumes used 75 kg in the impulse push too.
- **Retail [code]:** 82AE1AE8 (recomp `skate3_recomp.64.cpp`) fills each side of a row from that body only: state word
  +0x8C (`lwz r11,140(r29)` / `lwz r9,140(r28)`) `& 4`, then the body's inverse inertia rows from +0x70
  (`addi r11,r29,112`) and its inverse mass from +0x7C (`li r10,124`, `lvlx128 v40,r29,r10`, splat `vspltw128 v38`,
  added by `vaddfp128 v56,v44,v38` into the effective mass term; body B: `lvlx128 v36,r28,r10`). There is no
  skater-wide mass: a touching skeleton part pushes with its own mass. Our `inertia.inverse_mass` is that word
  (`rigid_body.rs`, `words[31]`).
- **Data [data]:** the skeleton part masses come from the export: `physics_skeleton_bones` (mass / ragdoll mass factors
  per part), `physics_skeleton` `MassOfSkeleton` and `physics_wipeout` `RagdollInvMassFactor`
  (`physics/skeleton_body.rs`, `SkeletonBodyDefinition::new`); the body carries the animated or ragdoll value by
  collision mode. No exporter change.
- **Change [code]:** `PropDynamics::pusher_mass` picks the pair mass for the rows and the impulse push: board volumes
  `board_row_mass` (8 kg); body volumes a ped's body A mass, else a mod's `skater_push_mass`, else the touching
  skeleton part's own mass, fed each tick from `skater.skeleton.bodies()` (`set_skater_body_masses`, `solve.rs`), else
  `FALLBACK_BODY_PUSH_MASS` (ours, 75 kg: the earlier stand-in, so a body with no known mass behaves as before; retail
  has no such case, every body has a mass). The fallback is not reached in game: the local skater's parts always have
  masses, peds pass their body A mass, NPC replay proxies are board volumes. `skater_push_mass` is now unset by default
  (`None`, reads back as null); a mod value overrides body volumes only and is reset on mod disable.
- **Behavior:** a skater's body bumps push with the touching part's mass instead of 75 kg. Board volumes on meshless
  props (box fallback impulse) and NPC replay proxies' impulse pushes now use 8 kg instead of 75 kg, so they push
  those props less. Rows for board volumes and peds are unchanged.
- **Tests:** `skater_volumes_push_with_their_own_body_mass`, `a_heavier_skeleton_part_pushes_a_prop_further`,
  `skater_push_mass_is_the_body_mass_unless_a_mod_sets_it`.
- **Open:** whether the skeleton parts are dynamic (state bit 4) while riding (b617 open item); if they are keyframed
  in retail, their side of the row has zero inverse mass (an immovable pusher), which this change does not model.

## Prop watch line

(2026-10-22, for the recomp comparison in research b509)

- `SKATE_PROP_WATCH="x y z r"` (spaces or commas): the first tick a prop's center is within `r` m of the point, the
  nearest one is armed (`PROP_WATCH_ARM id= template= distance= tick=`); from then on it writes
  `PROP_WATCH tick= id= pos=[] v=[] w=[] up=[] contacts= asleep=` every physics tick, held or not.
- `contacts` counts the prop's static triangle manifolds plus prop pairs this tick (not contact points).
- The recomp counterpart is the `DMOROWS` line (b509): compare time to sleep, final pose, slide distance and peak
  speed after a wake.

## Ground contact reduction

(2026-10-22, research b508 to b510, b512, b517 to b520)

- **Retail [code; a recomp trace settled which sets a prop gets]:** a prop's contacts with the ground set (the map's
  static collision and the fused skate.Park pieces) go through `82779EB0` before the rigid body sim solves them: records
  of one body pair are grouped by normal (dot at least 0.999, `820ED800`) and plane (the nearer of the two point pairs
  within 0.01 m of the head's plane, `820D71E8`), tested against the group's first record; a group of more than four
  keeps four points chosen by `827798F8` (the deepest point, the farthest from it, the widest triangle, the point
  farthest outside it; ties keep the lowest index); kept records keep their order. The job buffer holds 50 records; a
  full buffer is reduced and emitted and the next record starts a new one (nothing is dropped, b520). The terrain set
  (our props-only IgnoreFuser pieces) is not reduced. Trace (b509 run 4, the Stadium - Full construction barrier on a
  fused piece): 4 to 6 ground rows per step, none from the terrain set.
- **Ours before:** every triangle's contact points became solver rows.
- **Change:** `skate_core::physics::contact_reduction` (`reduce`, `reduce_chunk`), used by the row solver
  (`prop_dynamics.rs` `row_corrections`): per prop body, the contacts with the step's world in our fixed candidate order
  (mesh index, then triangle, then point), in chunks of 50, then the props-only pieces' rows unreduced (rows keep the
  old ground-then-terrain order). The older impulse pass (`row_solver = false`, not retail) is unchanged.
- **Differences kept:** retail's record order follows the collision KD tree's leaves (b519), ours the mesh / triangle
  order: identical on flat ground apart from equal ties, can differ on nearly coplanar curved surfaces; retail can share
  a 50-record chunk between up to five props of one job, ours chunks per prop; float order is plain, not fused.
- **Moddable:** `props.solver.ground_reduction` (on), `reduction_normal_dot` (0.999), `reduction_plane_distance` (0.01),
  `reduction_chunk` (50).
- **Tests:** `contact_reduction` unit tests (a coplanar grid keeps four with the deepest point, small groups and other
  planes stay whole, chunks, determinism); the prop suites and the asset-gated Downtown prop tests pass with it on.
  Not play-tested.
## Prop sounds
User report (2026-10-26, RPCS3 clip of a dumpster pushed through DownTown): props made no sound at all: no rolling,
no thumps going down stairs, no hits on other things. Retail has two sound objects per prop on MixMap slot 8
("Dynamic", 5 instances) fed by an audio-side table the physics fills every frame. Research: b625 (first pass,
re-checked), the m-props findings, b628 (loop packets), b629 (loop banks), b630 (pushed prop object). Credit:
the retail behavior was read from the TU3 code with skate3recomp (rexglue, Xenia) and Ghidra + Xenon360.

### What retail does [code]
- Audio table entry per prop and frame (sub_827A3FD8 / sub_827A8AD8): linear and angular velocity, the template's
  characteristics key, and the frame's strongest contact: |relative velocity . normal| per contact point (the DMO
  collision callback 82C54618) and that contact's surface (tag & 0x7F, minus one; 143 = none).
- Impact = the largest of the last three frames' strongest contacts (sub_82489848, a ring per prop).
- The manager sub_824F4108 gives at most 5 props a sound object: the pushed prop, the hardest hit, the fastest, then
  table order; dropped props release theirs.
- Each prop's record: the characteristics' RefSpec at 0x88 (a type that rolls, bool 0x154) or 0xB8 (sliding) names
  a prop SFX record (class B05F7C74C63ACFB8, 141 records on the disc, e.g. dumpstergrunge, mailbox, staircase):
  material, secondary material, impact min / max (m/s), cooldown (frames), two optional attenuations.
- Impact post (sub_824E3BE0): after the cooldown and above the record's floor, t = clamp((impact - min) / (max -
  min), 0, 5); material A against the contact's surface through the collision manager (sub_82486EF0), with the
  materials' ALTERNATE band and window records (the poster's flag 1 + material byte +0x39; our export's `alt`); a
  tier-2 side posts again as tier 1 scaled by the window record's +40; the secondary material posts against none
  above 0.1 km/h. The message's +40 byte is 1.
- Held loops (part B, not yet ported): c_dynamic_rolling_objects / c_dynamic_sliding_objects (34-word packets,
  patch word w9 = record 0x13C; banks Dynamics_Objects_Roll / Slide_A (patches up to 15) / Slide_B (18 and up)).
  Pushed prop loops (part C, not yet ported): the moveable object sub_824E48D0 with per-prop streamed banks.

### Ours (part A, 2026-10-26: impacts)
- Physics (`physics/prop_dynamics.rs`): `note_audio_contact` keeps each body's strongest |closing speed| and the
  other surface's tag between audio reads (both solvers); `take_audio_samples` hands the awake props to the audio;
  `dmo_type_audio` resolves each type's record from the stock vault when the types load.
- Audio (`skate_audio::world::props`): `ContactPeak` (the ring), `pick` (the manager), `ImpactPoster` (the post) and
  `PropSfxRecord`; `collision.rs` gains the flagged band / window / scale lookups (`*_flagged`, `Records`).
- Game (`game_audio/prop_sounds.rs`): once per console evaluation, after the NPC skaters' process: rings, pick,
  posts into the local player's collision manager (`PlayerAudio::post_collisions`, retail has one manager). Log line
  `PROP_IMPACT prop=<id> impact <m/s> (min max) materials tiers levels posts`. `SKATE_PROP_SOUNDS=0` turns it off.
- Setup (`audio_export.py` `collision_tuning`): each material's `alt` window / band records when it sets the flag.
  Installs set up before this have none: the poster then reads the default records (no error); re-export audio to
  get them.

### Ours (part B, 2026-10-26: rolling / sliding loops)
- `skate_audio::world::props::PropLoop`: sub_824E2790's start / release (above 0.2 m/s, in contact, the same record
  as the last evaluation; a sliding loop only with a non-zero speed word), the 34-word packets (`loop_packet`: patch
  w9 = record 0x13C, w13..w34 from the record's words (sliding) or its 22 optional attributes (rolling); research
  b628) and the update's rewrites from the Dynamic owner's MixMap outputs (sub_824E2AF8 / sub_824E2E80: pan, pitch with
  the record's 0xB0 scale, levels 1 / 5 or 8 / 9, the filters).
- `game_audio/prop_sounds.rs`: the five slot-8 instances, each with the owner record's state (sub_824B5558: moved
  state, the moved loop speed rising by record 0x130, "in contact" held 15 evaluations over the game time scale),
  the position block ctl(8,0,g) and DynamicObjectPhysics in0 (the moved prop's spin); a moved prop plays its +0x88
  record (none for the dumpster: its pushed sound is the moveable object, part C). Log line `PROP_LOOP prop=<id>
  start <class> patch <w9> speed word <w4>`.
- Banks `Dynamics_Objects_Roll` / `Slide_A` / `Slide_B` (export `world_audio.WORLD_BANKS`), loaded at the first loop.

### Ours (part C, 2026-10-26: the pushed prop)
Retail [code, research b630, b632, b639, b640, b641]: while the player moves a prop (owner moved state + contact) the
moveable object (process sub_824E48D0, update sub_824E5F18, MixMap slot 8 object Moving) starts a short start loop
(c_sliding_start / c_rolling_start, bank DMO_Starts) on the first moved frame, streams the prop's own main bank (the
record's 0x48, e.g. Moveable_Metal_Box_Large_2 for the dumpster) and then holds a main loop (c_moveable_sliding_objects
50 words / c_moveable_rolling_objects 54 words, patch w9 = record 0x13C, the record's two 37-field sets) and plays
random one-shots from a Splice bank (record 0x18 -> class 74F2, e.g. SK82_Dumpster_Randoms). The dynamic-object
manager (CSTATEMGR_DynamicObject, the same one that picks the five SFX objects) adds a random pitch judder
(sub_824F5EB8) and owns two bus graphs `Sub0 -> Gai0 -> FSS0 -> PI20 -> PI20 -> Pn21 -> Sen0 (SFX Master)` that the
banks' templates route the main loops (codes 2048 / 512) and the sliding start loop into: random gains by speed, a
push / pull frequency shift (record 0xA4 / 0xA8), an LFO peaking EQ and a jittered second EQ (record class DCD364 via
0x30); retail quirks kept (graph B's second EQ center is never written; its jitter reads graph A's base gain; the
second center's timer runs twice per tick).
- `skate_audio::world::moveable`: packets (incl. the cross-set words), the start / main updates from the Moving
  outputs, `Judder`, `EqManager`, the one-shot interval; `bus/dynamic.rs`: the two graphs (dsp gain / fss / peaking /
  pan), `Output::Dynamic`, the mixer routes codes 2048 / 512 mono into them.
- `physics/prop_dynamics.rs` `moving_type`: the record sets, banks, one-shot and manager records; setup exports every
  bank the records name (`world_audio.prop_banks`: 27 AEMS banks + 9 Splice banks).
- `game_audio/prop_sounds.rs`: the start loop, the main bank through the prefetch worker then the main loop, the
  judder and EQ ticks, the one-shots (Splice host). Log lines `PROP_MOVE prop=<id> start|main ...`.
- Inferred, not traced: push vs pull = the sign of the prop's velocity against the local skater's (retail: against
  a player vector at +0x10); the Pn21 pan = the main loop's azimuth (retail: the last routed voice's).

### Prop sound banks
Problem (2026-10-29 session, DownTown, pushing a bench with peds seated on it): the first push froze the game for
1.85 s and the first sliding loop 2 s later for 4.84 s. The hitch lines put both in `prop_sounds::frame_pre`,
`audio_parts=[bank_load]`: the start bank (`DMO_Starts`) and the three loop banks (`Dynamics_Objects_Roll`,
`_Slide_A`, `_Slide_B`) were read and their WAVs decoded on the game thread at first use (cold HDD, a trace session
writing to the same drive). The prop's own main bank already went through the prefetch worker and did not stall.

Change: `prefetch_shared_banks` queues those four banks on the prefetch worker ([doc 11, "Emitter bank prefetch"](11-audio.md#emitter-bank-prefetch-2026-10-03-follow-up))
from a map's first frame, again after every prefetch clear (map change, content change). `Native::ensure_bank` at the
first push / loop then takes the decoded data, so only `load_bank` runs on the game thread and the runtime sees the
same calls in the same order. A bank still queued when the push comes loads on the game thread as before.
Test: `shared_prop_banks_are_prefetched_and_load_without_decoding` (data-gated).

### Not modeled / open
- Prop-on-prop contacts post against "no material" (143): retail's other-body surface for a DMO pair is not traced.
- The two runtime terms of the sliding choice (characteristics bool 0x14C with entry +0x4C; entry +0x4E with +0x4F)
  need DMO flags we do not have; the type's rolls flag alone decides.
- "Pushed" (entry +0x20, writer not traced) = the local player holds the prop with Move Object or last pushed it.
- The whoosh-by (sub_824E3FA0) is one shared mechanism for props, peds, skaters and vehicles (b634) and follows separately; the tipped splash (sub_824E43A8, b633) too.

### Mods
World tuning domain `prop_sounds` ([doc 26a](26a-living-world-overview.md#world-tuning-domains)): `enabled` and per prop type key the record fields over the retail record (a type without one starts silent, so a mod can give a prop a sound); restored when the mod stops. Multiplayer: the posts are decided from fixed-step samples keyed by the stable prop instance id, so peers and the replay regenerate the same sounds.

## Carried props keep their moveable sound (2026-10-28, USER-ASKS 389)
- Problem (user, 2026-10-27): "dragging the blue dumpster on wheels did not sound correct", "dragging the yellow metal
  dumpster sounded almost right, its a little off".
- Root cause (session game-20261027-073605): the moveable object (start + main loop on the prop's own bank) runs only
  while the audio entry says "moved by the player" (+0x20). Ours read `commanded`, which the physics step clears every
  step, before the audio pass reads it. A carried prop counted as pushed only on reads that landed before a step.
  Result: DMO_DT_DumpsterMedium_1000 was carried 7 times and got 1 start and no main loop; DMO_DT_DumpsterSmallYellow_1014
  was carried 4 times and got nothing; the shopping cart's loop restarted about once a second. The dumpsters played only
  the generic dynamic sliding loop.
- Checked and not the cause: rolling vs sliding. The disc data (livingworld_dynamicobject_characteristics bool
  Hash_7E9838A590602713) marks every dumpster and cart as sliding, wheeled ones included; only round props (globe,
  pipes, cans, boulders) roll.
- Change: `take_audio_samples` marks the held prop, and any prop commanded in the last step, as pushed
  (`prop_dynamics.rs`). Test `audio_samples_mark_the_carried_prop_pushed_for_the_whole_carry`.
- Umbrella table "keeps its drag / roll sound in water": the table rested on the canal floor (0.88 m deep) and kept
  jiggling under the buoyancy samples, so it fired floor impacts and restarted its sliding loop. Same cause as the
  sunk benches (USER-ASKS 390); fixed with that item, not here. Not play-checked.

## Sunk props come to rest; moved props cull where they are (2026-10-28, USER-ASKS 390, 394, research b651)
- Problem (user, 2026-10-27): the water bob may be too much; a metal bench pushed into the water bobbed
  oddly, and the benches pushed into the water were never cleaned up, though the dumpster was.
- Jiggle, root cause (ours, Better Water): every buoyancy / drag sample went through `apply_impulse`, which wakes the
  body and resets its sleep counter; and a sunk prop resting on the canal floor got a fresh small velocity from the
  samples every step (about 0.004 m/s), so the integrator's energy test never counted toward sleep. Bench
  2079070948 logged 588 loop starts and dozens of small impacts in that state; the umbrella table's "sound in the
  water" (ask 389) was the same.
- Change: water impulses use `add_impulse` (no wake); a prop denser than the water that touched the floor last step and
  moves slower than `prop_settle_speed` (Better Water setting, 0.2 m/s, mod key in the water look patch, 0..5) gets no
  water forces, so it rests and sleeps like on land. Test `a_prop_sunk_in_shallow_water_comes_to_rest`.
- Cleanup, retail [code, b651]: retail has no water reset. The census culls a live DMO by its CURRENT position
  (`826BAD98`, vfunc +16, 100 m) and respawns it at its placement. Ours culled by the authored placement, so the
  dumpster (placed ~95 m away) was culled and respawned while the benches (placed near the canal) stayed.
- Change: `DmoStream::live_at` (skate-core `living_world/dmo.rs`) holds moved objects' current origins, set by the host
  each pass (`living_world/dmo_stream.rs`, `PropDynamics::origin_of`); the cull and the live score read it, a spawn
  keeps the placement. Log line `DMO_STREAM_MOVED <decision> at [x, y, z]` for a moved prop that goes away. Test
  `a_moved_object_culls_by_its_current_position`.
- Open: retail groups the cull by the live object's linked group (`sub_82C4A5C0`), ours by authored touching
  clusters; whether a push breaks retail's link is not read. A `dmo_stream` world tuning domain (cull 100, spawn 90,
  pool 49) for mods is not added yet. Not play-checked.

## Live props evict farthest first (2026-10-29, ask 401, research b657)
- Problem (follow-up of the 2026-10-14 churn report, local todo: living world follow-ups): which prop a full pool
  (49) evicts. Ours scored live non-keep props with `s1 = 250 x placement priority`, so the eviction front was ranked by
  priority and could be a near, in-view prop.
- Retail [code, b657]: the live score `82C55160` gives every queued (live) object
  `s1 = 2^31`; the placement priority only ranks spawn candidates (`82C4A130`). So the front is the lowest
  `((2^31 + s2) + s3) x k_view`: props behind the camera before props in front, and among them the farthest from the
  reference. One front kill per cull call while live >= 49 - reserved.
- Change: `skate-core` `dmo::live_score` (s1 = 2^31) for the eviction front and the spawn-victim test; a non-keep
  candidate no longer outscores a live prop, so a full pool turns over only through the per-pass eviction. Weights,
  cap, ring and cull stay mod data (`dmo_stream`). Test: `the_pool_cap_evicts_the_lowest_score_once_per_pass`
  (updated: the farthest unheld prop goes first despite a higher priority). Not play-checked.
- `n` (`DMO+0x1124`) is the prop's safety cost, not a part count (research b658, 2026-10-29; offsets and record values
  verified in Ghidra and the converted collections). Attach `82C52718` calls `82C55858` (secondary interface
  DMO+0x24, vtable 0x82322DE8 slot 0xD4) before the queue insert, so a queued prop is never unset. That re-scores the
  safety cost `DMO+0x1120` (`82C55A50`: painter layer 14 at the prop and 4 sample points, class
  `livingworld_dynamicobject_safety`, unsigned max from 1, any 0 gives 0) and sets `n = 0` if the cost or `cfg` is 0,
  else `max(cost, cfg)`, `cfg` = 5 (`roadnetwork`) when `DMO+0x74` is set, else 1. Records: default 1, lowcostarea 2,
  mediumcostarea 3, highcostarea 4, roadnetwork 5, extremecostarea 0xFFFFFFFF (reads as -1: evicted first),
  forbiddenarea 0. Ours keeps `n = 1` (the default area) until layer 14 is exported. Open: what sets `DMO+0x74`;
  camera vs player as the distance reference.

## Primitive volumes
2026-12-26, parity tracker item "prop primitive collision volumes in the exporter". Exporter only; the engine does not
read them yet.

- Retail tree [data, census of all 136 DMO templates in the `Pres` streams of `worlddmo.big`, read from the disc]: 130
  templates have a root aggregate (0x00080001 type 6) whose array (0x00080002) holds two members, a type 6 volume ->
  the ClusteredMesh (0x00080006) and a type 6 volume -> a second array of primitive volumes. 5 templates have only the
  ClusteredMesh, 1 (`0001F52403E38707`) links to an 0xEB0005 section and has no collision. No template has primitives
  without a mesh.
- Volume layout [data + known repo]: the 96 B `rw::collision::Volume` of b5-decomp
  `src/vendor/renderware/collision/CollisionVolume.hpp` (DWARF `volumedata.h`): +0 four 16 B frame rows (rotation rows,
  then position), +64 type, +68 type data (box: half extents +68/+72/+76; capsule: half height +68), +80 radius
  (sphere and capsule radius, box rounding), +84 group, +88 surface, +92 flags (bit 0 enabled). Capsule axis = frame
  row 2.
- Array count [data]: the count is the word at +40, not +36 (+36 differs in 103 of 260 arrays and points past
  the section end in 21; b437 found the same on the park pieces). Check: with +40, the union of the decoded entries'
  bounds equals the array's own stored bounds (+0 min, +16 max) within 1 mm in 90 of the 130 all-primitive arrays,
  covering boxes, spheres and capsules; with +36 only 41 match.
- Cylinders: decoded 2026-12-26, see "Prop body compound" below (the 40 arrays that missed here all contain a
  cylinder; the array bounds use a different rule for them).
- Change [code]: `dynamic_props.py` `template_primitives` / `primitives_from_volume` / `volume_primitive` (both link
  forms of `template_collision`; aggregate frames composed, row vectors), written per template id to the placement
  sidecar's new `primitives` map (`private/native-props/<map>.json`, park layouts too), and by `patch-collision`.
  Each entry: `type`, `rotation` (3 rows), `center`, `radius`, `group`, `surface`, plus `half_extents` (box),
  `half_height` (capsule) or `words` + `decoded: false` (cylinder). Model space, same frame as `collision`.
  Plain data keyed by template id like `collision`; the engine-side reader and its mod override come with the engine
  change.
- Counts [data, unit-level scan of the disc data, not an exporter run on the install]: 130 of 136 templates gain
  primitives, 1011 in all (818 boxes, 112 cylinders, 63 capsules, 18 spheres); 21 templates have one primitive, 11 of
  them a single box; 600 primitives have a rotation other than identity up to axis signs.
- Engine today [code]: the static prop layer uses the ClusteredMesh (`skate_world.rs` `posed_collision`); the moving
  body is one box from the AABB of the same triangles (`prop_dynamics.rs` `build_body`, `box_primitive`) for every
  prop. Which aggregate member retail's body, board and pair tests visit (mesh, primitives or both) is not decoded
  (research dmo-physics-collision.md open item 1), so the engine was left unchanged.
- Open: that child-selection read; the cylinder dimension words; `collision_from_volume` still reads the count at +36
  (it finds the same 135 meshes; switching it changes the walk on 21 arrays and was left for a checked change).
- Tests: `PrimitiveVolumeTests` in `tools/asset_pipeline/test_dynamic_props.py` (count word +40 with +36 ignored,
  disabled volume skipped, aggregate frame composition, box / capsule bounds by axis rows, cylinder left undecoded).
  Fingerprint: only the `maps` asset group changes (outputs change: new sidecar key); customizer unchanged.

## Prop body compound
2026-12-26, research b1152 (`.local/research/b1152-dmo-collision-members.md`).

- Which member retail tests [code, b1152]: DMO vs map, DMO vs DMO, DMO vs ped and DMO vs vehicle use only the
  primitive records; skater (board, skeleton) vs DMO and the skater's queries use only the ClusteredMesh record.
- Cylinder layout [code, b1152 section 3]: +68 half height, +72 radius, +80 fatness, axis = frame row 2.
  [data] Check against the disc: an array's stored bounds put a cylinder in the cube of its circumscribing sphere,
  half size sqrt((hh + fat)^2 + (r + fat)^2), not the tight GetBBox extent. With that rule all 130 all-primitive
  arrays match within 1e-6 m (40 of 40 with cylinders; the tight rule alone: 0 of 40). The exporter writes cylinder
  `half_height`, `radius`, `fatness`; `primitive_aabb` gives the tight GetBBox bounds.
- Record cap [code, recomp 92.cpp:30407-30410, 30545]: `82DC3A68` skips every member once 26 records exist (no
  record, the walk goes on), the mesh record counted. [data] Every primitive template's root array is
  [mesh, primitive array], mesh first; no disabled entries, no nested aggregates. So `2C701707001102D3` (29 boxes)
  keeps its first 25 boxes in array order. The exporter counts the mesh and every primitive (disabled too) against
  the cap (`RECORD_CAP`). After: 1007 primitives (814 boxes, 112 cylinders, 63 capsules, 18 spheres), max 25.
- Engine [code]: `prop_dynamics.rs` `parse_template_primitives`, `PropDynamics::set_primitives`,
  `PropBody::set_shapes` / `contact_primitives`; `skate_world.rs` `load_primitives` reads the sidecar `primitives`.
  The moving body meets the world (both solver paths) and other props as the compound (frames composed as exported,
  placement basis, uniform scale folded in); bounds cover the primitives. The skater push path keeps the posed mesh.
  No `primitives` key (older installs) = the box from the mesh bounds, as before.
- Kept on the box [code + data]: bodies with non-uniform placement scale, mid-game
  bodies (`spawn`), and any body with a mod `collision_box` (that override wins; removing it restores the compound).
- Mass and inertia: unchanged (density x mesh box); retail's source is still open (b1152 section 5).
- Tests: `body_compound_is_built_from_the_exported_primitives`, `cylinder_templates_use_the_compound`,
  `prop_rests_on_its_primitives_and_a_mod_box_overrides_them` (prop_dynamics); Python
  `test_cylinder_is_half_height_radius_fatness_on_axis_row_2`, `test_record_cap_counts_the_mesh_and_drops_later_primitives`.
- Open: peds and cars, see [Peds meet the prop compound](#peds-meet-the-prop-compound); a mod-facing primitive list override (only `collision_box`
  today); mid-game bodies; disabled primitives in the ground job (b1152 section 5); the part count of multi-part
  assemblies (the exporter reads one part).

## Cylinder contact primitive
2026-12-26. The 40 templates with a cylinder now use their compound like the other 90.

- GP image [code, recomp 64.cpp `sub_82ADB780`, the cylinder's query-shape slot]: frame row 2 (the axis) at +0x10
  and +0x40, row 1 at +0x20, row 0 at +0x30, position +0x00, half height (+68) and radius (+72) at +0x70, fatness
  (+80) at +0x80, one face normal and one edge direction (+0x8C / +0x8D = 1), type 5. Ours: `ContactPrimitive::Cylinder`
  (basis columns = the frame rows, axis = column 2) packed the same way in `primitive_geometry.rs`.
- Methods [decomp, b5-decomp `GPCylinder.cpp`; TU3 table 82FD58BC holds feature 82ADA958 and intervals
  82ADB4B0 / 82ADB608, names tsv]: interval = center +- (hh |a.d| + r sqrt|1 - (a.d)^2|); maximum feature = the cap
  octagon (8 edges) when |a.d| > 0.9998, the side line (1 edge) when |a.d| <= 0.02, else the rim point. Fatness is
  applied by the pair code like every other GP radius.
- Separating direction [decomp, b5-decomp `SeparatingDirection.cpp` FindBestSepDirWithCylinder, its candidate builder
  and evaluator, RimToEdge, RimToRim, AddRimToRimCandidates, AddAxisToEdgeCandidate; dispatch table in
  `GPRegistration.cpp`]: the cylinder row of the 6 x 6 table uses the search as is, the cylinder column swaps the
  operands and negates the direction; cylinder vs cylinder takes the row. Candidates: the axis, the other volume's face
  normals, then per other type: sphere one radial direction; cylinder its two rims vs our axis segment plus up to four
  rim-to-rim directions; capsule-like (one edge, cylinders too) both rims vs its segment plus axis vs segment; box both
  rims vs the three edges at the supporting corner plus six axis vs edge; triangle both rims vs the three edges plus
  three axis vs edge. Retail quirks kept: the rim radial direction scales by 1/len^2, the clamped axis-to-edge end
  point is used without subtracting the axis point, and the triangle arm walks edge i from vertex i with the GP edge
  directions (v2 - v0, v1 - v2, v0 - v1).
- Wired [code]: `world_contact/cylinder.rs`; `primitive_pair.rs` (prop vs prop, prop vs any volume), the world query
  `primitive_triangle_world_contacts` (prop vs ground and map triangles), `broadphase.rs` bounds (GetBBox extent,
  `cylinder_extent`), `network.rs` transform / bounds, `solid_contacts.rs` (Parry round cylinder for the Rapier
  boundary; skater volumes are never cylinders today), `prop_dynamics.rs` (`ShapeKind::Cylinder` from the sidecar
  `half_height`, `radius`, `fatness`; reach and bounds by the GetBBox extent).
- Pairs: cylinder vs triangle, rounded box, sphere, capsule and cylinder all go through the ported search and the shared
  feature clip; none were left on the box.
- Not checked: the TU3 bodies (82ADA958, 82ADB4B0, the TU3 FindBestSepDirWithCylinder) were not compared instruction by
  instruction with the b5 build; constants (0.9998, 0.02, cos 45, 1e-7, FLT_MIN) are the b5 values. Bit-level parity of
  the estimate / refine pipelines is approximate (our usual rsqrt estimate plus refines).
- Tests [code]: `primitive_cylinder.rs` in skate-core (cap on the ground with and without fatness: 8 octagon contacts;
  side on the ground: 2; tilted: rim point; sphere both orders; capsule clipped to the cap; box under the cap both
  orders; rotated box edge; stacked and crossed cylinders, separated case); prop_dynamics
  `cylinder_templates_use_the_compound`, `cylinder_prop_rests_on_its_cap_and_on_its_side`.
- Face-face cap [code]: two nearly coincident cylinder caps (stacked equal cylinders) gave more than 16 prism
  candidates in the general convex-face branch (`face_face.rs`, TU3 82ACE3D8: touching vertices count as inside points
  and as crossings); the port asserted. No count compare was found in recomp 63.cpp:20910-21500 after
  `loc_82ACE3D8` (not the whole branch, not checked further); ours now keeps the first 16 and drops the rest.
- Open: the TU3 instruction comparison above; what retail does past 16 face-face candidates; mass and inertia still
  come from the mesh box.

## Peds meet the prop compound
2026-12-26, research b1152 (`.local/research/b1152-dmo-collision-members.md`).

- Retail [decomp, b1152 section 2]: DMO x Ped (world +0x55B8) and DMO x Vehicle (+0x55BC) go through aaCollision
  `8277AB70` and the pair cull `8277A508`, which skips every pair with a type 6 (ClusteredMesh) record: a ped or a car
  only ever meets a prop's primitive records. The skater (board, skeleton) meets only the mesh (sdCollision).
- Where peds and cars meet a moving prop in our code:

  | place [code] | kind | before | now | retail |
  |---|---|---|---|---|
  | `prop_dynamics.rs` `step_with_actors`, a ped's body A (`physics.rs` `step_props`, `ped_prop_volumes`) | physical (contact rows, shove) | posed mesh; the box while carried | primitive compound (box fallback), carried too | primitives [decomp, b1152] |
  | same loop, NPC skaters and the local skater | physical | mesh / box | unchanged | mesh (sdCollision) [decomp, b1152] |
  | `peds.rs` `prop_obstacle_inputs` / `obstacle_boxes` (navmesh cut, step refusal, object flee) | navigation | box | unchanged | the collision body's box (vfunc 160 half extents), doc 26f "Dynamic objects as navigation obstacles" [code] |
  | `vehicles.rs` `look_ahead`, props from `PedObstacles` | navigation (car brakes) | box footprint | unchanged | not checked |
  | car body vs prop | physical | none: no car vs prop contact exists (car proxies are only in the skater's solve) | none | none: the car's one record is its mesh and the pair drops mesh records (b1153); cars stop short of props through the look-ahead (doc 26h [Props in the look-ahead](26h-living-world-traffic.md#props-in-the-look-ahead)) |

- Change [code]: actors with a push mass (`set_actor_push_mass`, peds' body A) are retail's ped pipeline:
  `ped_compound_manifolds` pairs the body A volume with each of `contact_primitives()` (the compound, or the box when
  the template has no primitives, the placement scale is non-uniform or a mod `collision_box` is set). The contacts
  are retail rows (no overlap nudge). In the row solve, every manifold of one ped on one prop shares one body A slot
  (one mass, one reaction), so a prop of several primitives does not count the ped several times; skater volumes keep
  a slot each.
- Behavior: a ped bumps a prop where its primitives are (a cylinder's round side, for example), not at
  the mesh's outline; a ped walking into a template with no primitives meets its box instead of its mesh.
- Tests [code]: prop_dynamics `a_ped_meets_the_prop_compound_not_the_mesh` (body A inside the mesh box but clear of a
  thin cylinder primitive touches nothing; at the cylinder it touches; with no primitives the box is met),
  `a_compound_bin_shoves_a_ped_through_one_body_a` (a bin of two stacked boxes slides into a ped like the same bin as
  one box); the existing ped tests `a_carried_bin_shoves_a_ped_instead_of_passing_through`,
  `a_sliding_bin_shoves_a_ped_whose_body_a_follows`.
- Car vs prop contact: none in retail either (b1153), so none is added. Open: the 21 x 21 group table of `8277A508` on part groups
  (12 / 13 / 14 for props) is not in our code, so the group gate between body A (group 9) and the prop is not applied
  (every pair passes) (the car look-ahead's prop gates: doc 26h, 2026-12-26).

## Piece snapping

**Retail.** A building piece carries snap points, the type 8 hotpoints of its model (`82865230`; 112-byte records in `parkassets.big`: x, y, z axes and position, type at +96, group key at +100, z facing out of the piece). All 542 static pieces have them, 9,393 points. Points with the same key form one face, and a face counts only its first four; key 0 stands alone. A face's corners are rounded to a 0.75 m grid in the frame of its first point and it reaches 0.005 m past them (`8286E720`, `82871330`).

While the held piece moves and the dropper's snap option is on (`8288DCAC`, `8288C148`), `8288A5E0` gathers the pieces around it (its box plus 0.75 m) and `8286F2E0` tries every point and face of the held piece against every one of theirs. Two match when they face each other within 45 degrees (`8286F258`) and end up less than 1.5 m apart. The lowest squared distance wins and the first of equal ones stays; a pair whose pieces have the same recipe flag `AdvanceSnap` (180 of 542, mostly rails) counts 0.025 of its distance (`8286E880`), so rails find rails. Unlike pieces let go at about 1.22 m. A level rail end takes no face of a plain piece (`8286E7F8`). Faces meet at their corners (`8286EA48`, `8286F018`); two cases use the whole 0.75 m grid instead: LT is held, or one of the two pieces has `AdvanceSnap`. A held piece with `AdvanceSnap` does not snap at all while LT is held (`8288A5E0`). LT is input action 210, `GodHand_AdvancedModifier`.

Only points inside the search box and faces whose world box touches it count (`82864EC0`, `82871B90`), so a piece that is more than 0.75 m past the held piece's box is not found, even inside the 1.5 m reach.

When a search runs (`8288C148`):
- Only in the editor modes other than 0 and 2 (turning with RT), and only while side, forward and up / down input add up to more than 0.0001. Without input the last match stays.
- Every such update searches again from the free pose, so moving on lets the piece go.
- Pressing LT makes the shown pose the free one and drops the match first (`8288AB50`). RT and RB do the same when they are pressed (`8288B4E0`).
- A group snaps as one: the points of all its members count against the pieces around it, with one box for the group (`8287AF80`, `8287B320`), and all members move together (`8287B588`). For LT it counts as `AdvanceSnap` only when every member has the flag (`8287B898`). Loose props have no points (`8274CA90`).
- Placing puts the object at the shown pose, and the next catalog item starts with that turn (`828897E8`). The left stick press only resets the free pose (`82888DA8`).

The held piece then turns so the two points look at each other, with its y axis on the target's nearest x or y, and moves onto the point (`82870208`, `828710B8`). The cursor itself keeps moving freely; only the shown pose snaps. A match on a refused spot is dropped, and the free pose shows (`82889F58`, `82889940`): [Refused spots](#refused-spots-for-park-pieces).

**Change.** `object_dropper.py` writes `object-dropper.snaps.json` (`points` per piece: group, position, three axes; `advance`: pieces with the flag). `skate-core/src/park_snap.rs`: `SnapShape`, `find`, `snapped`, and `SnapTuning` with the retail values. `crates/skate-game/src/park_snapping.rs` reads the export when the dropper opens in a park (without the file nothing snaps) and builds each piece's `SnapShape` once. The boxes and poses of the pieces around the hand are kept until the hand or a placed piece changes (`park_edit::stamp`). `object_dropper.rs` keeps the free pose in the cursor and `Session::hand_basis`, the shown one in `Session::snapped`. The switch is the quick menu's snap option (doc 31).

**Mods.** The catalog's `tuning` table takes `snap_reach`, `snap_grid`, `snap_edge`, `snap_gather` (meters), `snap_facing` (degrees), `snap_alike` and `snap_level`. They are read each time the dropper opens.

**Verification.** Unit tests with made-up pieces in `park_snap.rs` and `park_snapping.rs`: snap and let go, option off, no export, LT, `AdvanceSnap`, a group, place, undo and redo. Not tried in the game, and not with exported points.

**NOT RETAIL YET.**
- Without a match on a piece, retail casts rays from the held points against the world and snaps to what they hit (`82870388`, `828709E8`). Ours snaps to pieces only.
- A face's reach test uses its world box; retail's box follows the piece's own axes.
- Not checked: whether retail's box of the held item is the same as the box of its render mesh, which ours uses; and whether retail's camera follows the free or the shown pose. Ours follows the free one.

## Refused spots for park pieces

**Problem.** Ours placed a building piece anywhere: outside the park, inside another piece, under one.

**Retail.** The test for terrain is `8287CF00` (vtable `82315808` +0x38): build `8287C400`, run the queries, judge `8287CAC8`, and with the Collision option off the contact graph `8287DB88` / `828784A0`. A group (`82879838`) passes when every member passes. All of it is read in the generated code.

| Step | Rule |
|---|---|
| Park limits (`82885C90`) | The middle of the piece's box must be in one of the park's volumes, 0.03 m of slack (`0x8208EA80`). No volumes: everywhere. Loose props use the same volumes without the slack (`82882E68`). |
| The volumes (`825C79E0`, `8288B708`, `82885B30`) | World row field `95C47ACE54C98A6D`: trigger volume ids. Field `A9AD0071A6ADCC33` names the `missions.big` hull that has them. |
| Loose props | A piece at full size may not touch one, with the option on or off. |
| Other pieces, option on | The piece is tested at 0.97 of its size (`0x8208F68C`), so neighbors may touch. Touching counts as a hit (margin 0). |
| `AllowCollision` (`828662B8`) | A piece with this recipe flag goes through pieces without it and the other way round, but not through others with it. The special pieces (teleporters, spawner) go through nothing and are also tested against the ground. |
| Rays, option on | 20 m up from the middle, radius 0.05 m, against the pieces: refused when the inner side of a surface comes first (slack 1e-6). That finds a piece fully inside another one, where no surfaces meet. |
| Option off | Pieces may cut into each other (not into special ones). Refused: more than 50 contacts (`827721D0`), or more than 3 pieces that all touch each other (`82878698`). |

- The pieces in hand are not among the targets, so a group's members never block each other.
- Ordinary pieces are not tested against the map itself.
- `82887568` runs the test on every update and gives the piece look 5 (refused) instead of 2: [Highlighted pieces](31-retail-menus.md#highlighted-pieces).
- A first ends a turn or step on its way (`82888CE0`, `82888890`), then tests. Refused: `sp_invalid_placement`, no popup, the piece stays in hand ([doc 31](31-retail-menus.md#start-camera-walls-and-refused-spots)).

**Change.**
- `skate-core/src/park_placement.rs`: `verdict`, `in_bounds`, `Cover`, `crowded`, `touches`, and `PlacementTuning` with the retail values.
- `crates/skate-game/src/park_placement.rs`: `check` tests the hand at a pose without moving anything. The last four answers are kept until the hand, a placed piece or the option changes; A always tests afresh, because loose props move on their own.
- The piece in hand gets a red outline: [Highlighted pieces](31-retail-menus.md#highlighted-pieces).
- `object_dropper.py` writes `object-dropper.bounds.json`: per layout the volume ids and their boxes from the hull. A volume without a box is taken from the map's own trigger volumes by id (`82DD85D8` reads the same shape).

**Mods.** Tuning keys: `placement_test` (0 allows every spot), `placement_margin` (loose props), `placement_ray`, `placement_ray_radius`, `placement_bounds_margin`, `placement_shrink`, `placement_touch`, `placement_stack`, `placement_contacts`, `placement_refused_red`, `_green`, `_blue`.

**Verification.** Unit tests in both `park_placement.rs` files and `test_object_dropper.py`. The export was run on the disc's files: all listed volumes of the 12 disc layouts have a box, and seen from above 238 of 238 pieces of the downtown layout and 448 of 450 of the megapark stand inside. The Rust code is not compiled and not tried in the game.

**Setup.** Park limits need a refresh of the game files. Without the file there are none, and a piece whose top is under the ground is refused instead (not retail).

**NOT RETAIL YET.**
- Loose props count as boxes against a piece; retail uses their shapes.
- The spawner has six more rays down to the ground (radius 0.4 m, surface classes 6 and 9 refuse). Not ported.
- With the option off the 50 contacts are counted as pieces, one each. How retail counts them for one pair is not checked.
- Inferred: ray modes 1 and 2 are front and back faces.
- Not checked: whether the middle is the one of the collision or of the render mesh (ours: render mesh), and how the DLC parks' volumes are found when no hull has them.
