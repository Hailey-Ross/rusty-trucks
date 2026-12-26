# 23: Input: controller identity and gameplay action IDs (addition to PR #24)

Branch: `feature/input-controllers`, one commit on top of `input/sdl3-gamepad-backend` (upstream PR #24, the SDL3
gamepad backend). It extends #24 instead of opening another input PR. Todos: `controller-type-detection`,
`document-action-ids`.

## Problem

1. **Controller identity was lost.** SDL reports each pad's type (Xbox 360 / One, PlayStation 3/4/5, Switch Pro,
   Joy-Con, standard), its USB vendor/product, its paddles and the driver that owns it, but #24 only wrote that into
   one log line. `DevicePacket.subtype` is a constant for SDL pads and `ControllerInput` kept only `Ready`, so no
   engine system, mod or menu could tell an Elite Series 2 from a DualSense. The XInput fallback
   (`SKATE3_INPUT=xinput`, or SDL failing to start) reported nothing at all.
2. **Action IDs 64–81 were undocumented.** `sdk.input.override_action(id, value)` takes IDs 64–81, but nothing said
   which action each one is, so a mod could not drive the skater (found while scripting a footstep trace).

## What retail does

- Retail Skate 3 (Xbox 360) only ever sees Xbox 360 pads through XInput. It reads the capability subtype once per
  slot (`8296D480`: byte 13 set only for subtype 7, the alternate guitar) and converts the pad state in `8296D5F8`.
  Identity therefore changes **nothing** in gameplay: this work is metadata for troubleshooting, mods and future
  presentation.
- The gameplay actions are the eighteen `GP_*` expressions of the shipped `data/config/input.cfg` ("XBOX control
  scheme 1"), registered at cInputMap indices 64..81 by `82697740` in file order (`GP_LStickX` … `GP_BFace`). The
  setup already validates the installed `input.cfg` against these expressions (`skate-data` `input_config.rs`).
- Their meaning comes from the retail input listener (`ActionGraphInputListener::Fill`, `825999F0`) that turns the
  Raw/Derived controller words (`82598FE0` / `825992D8`) into intents: e.g. B → `Brake` / `Dismount`
  (`8259A9E4..AA54`), RB → `GrabWorld` (`8259A554` / `8259AF60`), Y → `ToggleOffBoardState` (`8259A604..A6C0`). These
  functions are already ported in `skate-core/src/input/*_intentions.rs`; this change reads them, it does not change
  them.
- Button-prompt glyphs: the engine loads only the retail trick-display HUD movie, which has no button prompts, and no
  other converted asset holds prompt art. So there is nothing to switch; `ControllerKind.prompt_style` /
  `face_labels` is the hook for a future prompt UI and for mods' own UI.

## Change

### Controller identity
- `input/controller_kind.rs` (new): `ControllerKind` = family (`xbox360`, `xbox_one`, `xbox_elite`,
  `xinput_gamepad`, `playstation3/4/5`, `switch_pro`, `joycon_left/right/pair`, `standard`, the XInput non-gamepad
  subtypes, `unknown`), name, vendor/product, backend (`sdl` / `xinput`), driver (SDL device path, e.g. `XInput#0`),
  XInput subtype + wireless flag, paddles reported vs. paddles the model has, touchpad, misc button, prompt style.
  - SDL: from `SDL_GamepadType`, vendor/product, `has_button(paddles / Misc1)`, touchpads, path; the model table only
    refines (Xbox One → Elite) or names a pad SDL calls standard/unknown.
  - XInput fallback (the user's decision: it must report identity too): `XInputGetCapabilities` subtype/flags, plus
    vendor/product from `XInputGetCapabilitiesEx` (xinput1_4 ordinal 108, undocumented, the call SDL makes) when it
    exists; else the coarse kind from the subtype. The subtype `xbox::convert` uses still comes from the documented
    call, unchanged.
  - Model table: public USB IDs for Xbox 360/One/Series/Elite, DualShock 3/4, DualSense (Edge), Switch Pro, Joy-Con.
    **Data-driven:** `settings/controller.json` `"models": [{"vendor": "2dc8", "product": "3106", "name": "...",
    "family": "xbox_one", "paddles": 2}]` entries are looked up first (add or rename pads without a rebuild).
- `platform.rs`: `DevicePacket.kind`; SDL slots publish their kind with each snapshot; the XInput capability cache
  (1 s refresh) now caches subtype + kind together.
- `controllers.rs`: `ControllerInput.kinds[slot]`, `kind(slot)`, `active_slot()` for engine systems; cleared with the
  slot on disconnect.
- Log: `Controller N: identified as <summary>` when a slot's identity changes (the existing SDL connect line stays).
- Esc menu: EXTRAS → a read-only "Controller" row listing every connected slot's summary, e.g.
  `0: Xbox One Elite 2 Controller [Xbox Elite] 045e:0b22, SDL via XInput#0, paddles 0 of 4`: the "paddles 0 of 4" is
  exactly the troubleshooting case in gotchas (SDL's XInput driver hides the Elite paddles).
- Mods (read-only): `sdk.input.controller(slot)` (default: the slot gameplay reads), `sdk.input.controllers()`,
  `sdk.engine.read('input').controllers`, snapshot field `controllers`; capability `controllers = 1`. JSON names are
  stable snake_case. No write path: identity is a fact about hardware; a mod that wants other prompts uses
  `face_labels` / its own UI.
- Nintendo layout stays positional (South = the A action), as decided 2026-09-30; only the printed labels differ.

### Action IDs
- `skate-core` `input::gameplay_map::ACTIONS`: one table (ID, retail name, expression, mod key, range). The setup's
  `input.cfg` check now reads it instead of its own copy (same 18 entries, moved).
- `sdk.input.action_ids` (`a = 80`, `left_stick_x = 64`, …; capability `action_ids = 1`); `override_action` and
  `action` accept the keys as well as the numbers.
- `sdk/GENERAL_API.md` "Gameplay action IDs": ID → key → retail action → expression → Xbox 360 binding → the
  listener intents it reaches; "Controller identity" section. `sdk/skate.lua`: per-ID annotation on
  `override_action`, `ControllerKind` class, `controllers` snapshot field.

## Files

- `crates/skate-core/src/input/gameplay_map.rs`, `gameplay_map_tests.rs` (new)
- `crates/skate-data/src/input_config.rs`, `tests/input_config.rs`
- `crates/skate-game/src/input.rs`, `input/controller_kind.rs` (new), `input/platform.rs`, `input/controllers.rs`,
  `input/tests/controller_kind.rs` (new), `input/tests/action_docs.rs` (new), `input/tests/controllers.rs`
- `crates/skate-game/src/graphics_menu.rs`, `crates/skate-game/src/modding/mod.rs`
- `crates/skate-mods/src/api.lua`, `vm.rs`, `tests/general_api.rs`
- `sdk/GENERAL_API.md`, `sdk/skate.lua`

## Verification

- Gameplay byte-identical: `controllers::tests::controller_identity_is_metadata_and_never_changes_gameplay_actions`
  feeds the same pad state with and without a kind through the production collect/publish path and compares every
  mapped action and the published tick input bit for bit. The subtype passed to `xbox::convert` is unchanged for both
  backends (SDL constant 1; XInput from `XInputGetCapabilities`).
- Kind mapping: `controller_kind::tests`: every `SDL_GamepadType`, every XInput subtype, the VID/PID table, user
  model overrides, Elite refinement, the XInput+Ex path, stable JSON names, settings id parsing.
- Action meanings: `skate-core` `gameplay_map::tests` drive each ID exactly as `override_actions` does
  (`values[id-64] = value`) through the retail Derived controller update and all listener producers (riding, trick,
  off-board, gestures, manual, grind, wipeout) and assert the intents in the table, including the combinations (bail
  = both stick clicks + both triggers full; LB over RB; bumpers block D-pad gestures; B blocks the off-board sprint).
- Docs: `input::action_docs` tests check the GENERAL_API.md table rows and both Lua `action_ids` tables against
  `ACTIONS`.
- Lua surface: `skate-mods` `general_api_tests::input_reads_controller_identity_and_accepts_action_keys`.
- XInput Ex: `platform::windows::capabilities_ex_resolves_and_agrees_with_documented_call` (ordinal 108 resolves;
  same connected slots, device type and subtype as `XInputGetCapabilities`). The ignored
  `xinput_identity_of_connected_pad` prints each slot's XInput identity; on 2026-10-04 no pad was connected, so the
  live vendor/product read is not yet confirmed.
- Suites (2026-10-04, `--locked --no-fail-fast`): skate-game 326 passed + the 2 known failures
  (`pipelines_accept_valid_group_outputs_when_fingerprint_changes`, `sky_shader_validates`); skate-core lib 624 + the 2
  known (`predictive_contacts_and_retention_match_full_scan_for_every_primitive`,
  `a_moving_group_8_body_reaches_native_impact_feedback_for_a_stationary_actor`), integration tests all pass;
  skate-mods 62 + the known skyline failure; skate-data all pass. No game launched.

## Open questions

- In-game check of the Esc menu row and the log line with the user's Elite 2 (needs a play session; no game was
  launched for this change).
- Should a mod be able to add model entries (like `settings/controller.json` `models`), e.g. through `mod.json`? Not
  done: identity is hardware fact, the settings file already covers unknown pads.
- `XInputGetCapabilitiesEx` is undocumented. It is optional (falls back to the subtype), but it was only exercised by
  the ignored hardware test on one machine.
- Keep `xbox::convert`'s subtype-7 (alternate guitar) path meaningful for SDL, or drop it? Unchanged here.
- The PS3 disc's front end has PlayStation prompt art; if the engine ever plays retail prompt movies, `prompt_style`
  is where to pick the set.

## Code reference: rumble.rs

Detail moved out of the code comments of `crates/skate-core/src/rumble.rs`; each comment there links its section here.

### Rumble

Controller rumble, ported from the TU3 rumble controller (a local research note, constants verified in the TU3 image): each pad keeps channels of {low, high, decay}; a start overwrites its channel (`sub_82694D38`); every tick (`sub_82695010`) sums the channels per motor, caps the sum at `max + (1 - max) * headroom`, then decays each channel and drops it below the threshold; the device curve (`sub_8296D480`) turns the level into a motor speed. Retail's values are [`RumbleTuning::RETAIL`]; a mod can replace them with the `rumble` world tuning domain (2026-12-25: `sdk.world.set_tuning('rumble', {rate_scale, drop_below, headroom, pad_low, pad_high, other_scale})`, each 0..100, first writer wins per field, nil or the mod's disable restores retail; `RumbleOutput::tuning`, `modding/world_tuning.rs`). Engine-independent and deterministic (plain f32, retail's order of operations).

### Rumble device curve

The device curve: a motor level (0..1) as a 16-bit motor speed. `wireless` = retail's test in `sub_8296D480`: capability type 1 and flags & 0x0002 (X_INPUT_CAPS_WIRELESS); every other pad takes the wired curve. Retail's order: curve, clamp to 0..1, exactly 0 stays 0, else trunc(v * 65535). So a wireless pad's motor 1 at level 0 is 0.05 * 65535 = 3276, as in retail.

### Rumble on pads

Controller rumble on the pads: the TU3 rumble controller (`skate_core::rumble`) ticked at retail's 60 Hz whatever the frame rate, gated by Game Settings > Control > Vibration (settings +163), sent through the pad backend (`input::platform::set_rumble`). Who starts a rumble: switching Vibration on plays retail's test rumble (0.5 / 0.5, rate 5.0, `sub_8260DF40`) on the active pad; mods start and stop channels (`sdk.input.rumble` / `sdk.input.stop_rumble`, capability `input_rumble`); the gameplay rumble sources below post on channels 0..15. NOT PORTED YET: the StateGraph behavior "Rumble" (`sub_82BB8CF0`, 0.5 / 0.5 / 1.2); no state that uses it was found in the exported graphs.

### Gameplay rumble sources

Problem: riding gave no controller rumble. Retail drives it from 16 data-driven sources, each on its own pad channel, re-posted every sim tick while live.

Retail evidence (TU3; [code] = asm / image read, [data] = exported vault; research b1124):
- [code] `8259E3D0` (called per skater from `825973D8`) builds a context (ctx +12 Collision +0 wheel count > 0, ctx +13 Skeleton +600 or +601, ctx +14 a type 60 entry with byte +112 in the list at [PhysOut+0x3C] +4264 (only when ctx +13 is 0), ctx +16 SkateboardMotion +164), then for each source of the list at mgr +0x34..+0x38 calls `8259DFB0`, skips it when `8258FCC0` finds both motor values at or below FLT_MIN (0x82224520), else posts cMsgRumbleChannel (F59B596F) {msg+16 = out[1], msg+20 = out[0], msg+24 = rate, channel = [source]+4}. `82694D38` stores msg+16 in the slot's first motor (our `low`).
- [code] `8259DFB0`: nothing unless `enabled` (layout +0x10) and the source's active test (vtable +4); x = input (vtable +8); x <= input_min gives zeros; t = 1 from input_max on, else (x - min) / (max - min); rate = curve 8DE15FF5C1D21917(t); out[0] = 7EB3 ? curve D647B1613B2C1516(t) : t; out[1] = BFC3 ? curve 933D7106FD055ADA(t) : t; with 6601: A = (out0 v0, out1 v1, rate) from the surface vector (vtable +0x10); with 3AEF: out = (out0 w0 + A0, out1 w1 + A1, A2) from the second vector (vtable +0x14, f1 = 1/60), else out = A; the hook (vtable +0xC); out[0], out[1] *= scale 82894E59A97B8A0C. Curves are `Sk8::PointNegGraphData8` (x at +16, y at +48) evaluated by `82481E10` (our `PointGraph`).
- [code, TU3 image] The 16 vtables at 0x82300334 + 0x18 n (base 0x82300AF0 for speed_wobble): deck_brake `8230040C` = active `8259CFA0` (State +54), input `8259CFB0` (ctx +16), empty hook `82B61BB8`, surface `8259CFB8`; offboard_landing `82300484` = active `8259D350` (OffBoard +320, or 0x821408EC (FLT_EPSILON) < OffBoard +32 < 0x820849C8 (1/60)), input `8259D3A0` (length of OffBoard +64, vrsqrte with two refinement steps), base vectors `8258FD90` (zeros).
- [code, TU3 image] Surface switches: `8259E8F8` jump table 0x8259E940 (physics mode 0..7 and 13 -> `physics` field key, 8..12 zeros); `8259EAC8` jump table 0x8259EB3C (audio surface class 0..14 -> `grind` field key). Keys in `PHYSICS_MODE_KEYS` / `GRIND_CLASS_KEYS`.
- [data] Class `rumble` (E34B3BACEEAF190B): 17 rows with `default` as parent; layout +0x0 bool 6601, +0x1 BFC3, +0x2 7EB3, +0x8 input_min BF82, +0xC input_max 9865, +0x10 enabled. Class `rumble_surface` (411498F11DA46A57): rows `physics`, `grind`, 9631416952242947 (rolling audio class), `Sk8::Input::tRumbleInfo` = 3 floats.

Change:
- `crates/skate-core/src/rumble/sources.rs`: the 16 sources (`Source`, channel = list order, stable name = the row name), `SourceRow`, `evaluate` (8259DFB0), `posts` (8258FCC0), `rumble` (message order), `sample` (active + input of the live sources), `SourceTuning::RETAIL` (the two code constants of offboard_landing), `SurfaceTables`, `RowOverride`, `tick` (one player's pass in channel order).
- `crates/skate-game/src/rumble/sources.rs`: loads every row through `Collections` (inheritance from `default`, nothing hard-coded), the surface tables, logs each inactive source once with its missing field, and once per sim tick (`GamePhysics.ticks`) posts the live sources on the active pad, before the rumble tick. Per-player state is a `Frame` of PhysOut fields, so more players only need one `Frame` and pad each.
- Mods (capability `input_rumble`): `sdk.input.rumble_source(name, {enabled, input_min, input_max, scale, surface, low_curve, high_curve, second_vector, decay / high / low = {x, y}})`, nil = back to the row; one mod per source; removed in `stop_owner` / `clear_mods`.

Live: deck_brake (channel 10), offboard_landing (channel 15). NOT RETAIL YET (inactive until fed; `Source::missing`):
- skeleton: PhysOut_Audio +0x5C..+0x78. deck_impact: PhysOut_Audio +0x24. landing: [PhysOut+0x3C] +14635 / +14636, PhysOut_Audio +0x34 / +0x44 / +0x58.
- powerslide, wheel, truck, deck, carving: "on board" is a foot in the deck box (Skeleton +600 / +601) or IsInCoffin, which reads the PhysOut_Scoring2 (+0x3C) trick records at +4264 for a valid coffin record (research b1127); we have no mirror of that list yet; also powerslide Reckoning +0, wheel Collision +0xD70 / +0xD80 and the E9CC33557E9EAA02 eval `8258FDA8`, truck Collision +3473 / +3474, carving Animation +152 and Motion +176.
- foot_brake: State +53 (no writer in our port). push: Motion +275. foot_steps: PhysOut_Audio +214 / +215. pumping: Ground +0x10C as a PhysOut field, Motion +277. 17D814B04362DC66: OffBoard +4 / +16 / +24 / +332. speed_wobble: base input `82A9BF88` only, not mapped.
- The rolling audio class table (`8259E660`) and the material -> class map `0x82494E18` are not ported (no live source uses them). The fallback record 0x820D0850 used when a field is missing is not read (the image holds other bytes there); ours gives zeros.

Verification: unit tests with the retail rows (`skate_core::rumble::sources` tests: curves, input window, surface / second vector, skip on zero, message order, live inputs, an override changes only its source; `skate-game` `rumble::sources` tests: the rows load by source name through their hashes with `default` inheritance, the physics surface keys, a mod override is per source and goes with the mod). Not checked in a running game or against a recomp trace.

## Mouse cursor hides by itself (2026-11-24, upstream issue 69)

- Problem: the mouse cursor stayed on top of the game window while playing with a pad or keyboard (upstream issue [#69](https://github.com/SK8-ENGINE/skate-3-rust-engine/issues/69)).
- Change: `crates/skate-game/src/cursor_autohide.rs` (`CursorAutoHidePlugin`, added in `app.rs`). The cursor hides over the focused game window after 2 seconds without mouse movement, clicks or wheel, and shows again on the next mouse input, so the graphics menu's mouse hover still works. An unfocused window leaves the cursor alone. It uses Bevy's window `CursorOptions`, so it behaves the same on every OS.
- Setting: `SKATE_CURSOR_HIDE_SECONDS` (seconds, `0` keeps the cursor shown). Ours, not retail: retail is a console game with no cursor.
- Verification: unit test `cursor_autohide::tests::the_cursor_hides_after_the_idle_seconds_and_shows_on_mouse_input`.
