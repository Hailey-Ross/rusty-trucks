# 56. Faces (skater face banks)

Status 2026-12-30, world/challenges: written, not built or seen in game yet. The character export keeps the face joints,
the clips' `FACE` keys are read, and the player and the NPC skaters blend their character's face poses each frame.
The actors of the in-engine cutscenes show the face of their scene clip, and a mod can set a skater's face.
Needs a Refresh Game Files (character models, customizer, pro roster). Research `b1109-facial-animation.md`,
`b1179-hand-pose-selection.md`, `b1239-face-port.md`. The mechanism is the one of the finger banks
([53](53-hand-poses.md)).

Labels: [data] read from the converted install with a scratch reader, [code] TU3 addresses read in the recompiled code,
[research] taken from the notes and not read again.

## Problem

Every skater had a rigid face: the export folded each face bone's weights into the head, and nothing read the clips' face
keys.

## The banks [data]

All under `private/stock/data/anim/`:

- `faces/<character>.abin`, 104 files: 31 bones, one RAW clip of 30 frames (`mark_gonzales` 59), the character's own pose
  and `IDENTITYPOSE`. Each frame is one expression, not a moment of an action. The frames are deltas over the
  character's pose: frame 0 is close to the identity (at most 5.7 mm and 17.5 degrees on a bone; for `jerry_hsu` only the tongue turns).
  `dem_bones` and `dem_bones_hom` store no part data: their face never moves.
- `facebinds/<character>.abin`, 103 files (no `dlc_test_cuz`): the 49-bone rig (`FACE`, 17 `OFFSET_*` bones, the 31
  animated ones) with the character's bind. Its 31 animated locals equal the pose stored in `faces/` for all 103. The
  characters differ by up to 6 cm from `rig_Tpose`, so one character's absolute pose does not fit another's head.
- Head models: the created skater's head equals `CAC_male` within 0.04 mm, the female one `CAC_female` within 0.03 mm (each is
  11.5 mm off the other), 35 of the 38 pro models with face bones equal their own bank within 0.05 mm (`joey_brezinski` 3.7,
  `dan_drehobl` 2.6, `andrew_reynolds` 1.5 mm off).
- The models do not keep the bank's hierarchy: they carry at most 33 of the 49 bones (`FACE`, `OFFSET_JAW`, the 31), the lower
  lip hangs on `FACE` or `HEAD` instead of `JAW`, most pro heads have no `FACE` bone, and eyes and glasses store their
  face bones without a parent.
- Every pro's recipe name is a face bank name (41 of 41); five keys differ from it (`reda` -> `giovanni_reda`, `deerman` ->
  `deerman_of_darkwoods`, `dr_pepper` -> `z_fresh_1`, `isaak` -> `z_legend`, `steak` -> `security_03`).
- Body clips: 2,632 of 2,672 `OnBoard` clips and all 652 `OffBoard` clips have a `FACE` channel (some of them empty); 1,958
  of them change the expression. Highest pose 29. Examples (time of 8191, pose): `GR_MELON_N_BS_0_CYC` (0, 3) (3822, 2) (8191, 3);
  `R_STAND_IDLE_MONGO_0_CYC` (0, 0) (2935, 1) (8191, 0); `TKDWN_350_SLAM` 1, 4, 9, 26, 4, 1.

## Retail

- [code] 82D26010 (clip leaf): for each pose channel, the first key whose time times the clip length is not below the
  current time, blended with the key before it by `1 - (t_k - now) / (t_k - t_k-1)`. A channel that is missing, empty or
  has no key at or after the time pushes pose 0.
- [code] 82592C90 replays the channel's program: a pose word is a 7-bit index, sampled at `index / (frames - 1)` or, without
  an evaluator, read from the pose table by index (828C8D10); then the blends. Hands add the result onto `rig_TPose`
  (828CCC08); with the add flag off nothing is added, and `IdentityPose` is played only when the program was empty.
- [research b1179] 82593318 calls it for the key `Face` with the add flag off, output actor +0x3A8C. So the face buffer
  holds deltas.
- [code] 82B97830 returns without any face setup when the character name is not in the name table: a still face. The file
  format string and the baking of every frame into the pose table are [research b1109].
- [research b1239] 8278B790 picks the bind for the drawn face: the named one, else `CAC_male` / `CAC_female` for a created
  skater, else `rig_Tpose`.
- [data] Cutscene clips store their actor's own face bind as the clip's pose, the same rule (all of them, see
  [Cutscenes](#cutscenes)).

## Export

`character_glb.py` `face_rig`, after `finger_rig`: each of the 33 face bones a part itself carries becomes a joint under its
own parent; a bone stored without a parent takes the parent another part gives it, else `HEAD`. Bones that stay out fold
into the next bone up, as before. An older install has no such joints and nothing changes for it.

## Data

- `ClipFrames::face_keys` next to `hand_keys` (`animation_frames/native.rs`).
- `skate_data::face_banks::FaceBank`: the pose library (a `HandBank`) over the 49-bone bind. A character without its own
  bind file gets `rig_Tpose`. `locals` writes the rig for a mix into a fixed array; a mix without a known pose is the
  bind.
- `HandBank::blend_into`: `blend` without its allocations (`blend` calls it, same arithmetic).

## Engine

- `skate_core::animation::face_mix::evaluate` walks the body's pose command list backward and gives each clip its final
  weight. Blends use the body's weights, Mirror keeps the face (the channel is paired with itself), Add keeps its motion side.
- `faces.rs` `Face::take` collects a skin's face joints when a skater is bound (`AnimationStatus`), before the body
  binding sees them. A ped head carries only a Jaw: it stays with the ped rig. The body bindings and the replay's
  joint list do not change.
- `attach_faces` gives a newly bound skater its bank once: the native character's recipe name (from the roster manifests), or
  for a created skater, a teammate and an import with retail face bones the `CAC` bank whose bind is closest to the head.
  Nothing is read from disk after that.
- The pose is composed in the bank's 49-bone rig, and each joint moves from **the head's own bind** (the skin's inverse
  binds) by the motion the bank bone makes from its rest. On a head that equals its bank this is the bank's pose; on
  any other head it keeps the head's proportions.
- It runs in `finger_transforms_into`, so with the same gates as the fingers: the player each frame, the simulated and the
  replay-puppet NPC skaters in `present_pose`.
- No bank: a still face, with one warning. No `FACE` keys: pose 0.

## Cutscenes

What the clips hold [data, read with a separate script over the install's `private/hud/scene`]:

| Folder | Files | With a face rig | Face moves |
|---|---|---|---|
| `anim/` (cutscenes) | 712 | 353 | 78 |
| `trickguide/` | 312 | 312 | 0 |

- Of the other 359 cutscene files, 253 are 50-bone ped rigs with a Jaw alone, 4 have 8 bones and no face, and 102 are empty
  64-byte files without records.
- "Moves": a face bone turns more than 1 degree or shifts more than 0.8 mm relative to HEAD against the first frame. The 275
  others stay within 0.06 degrees and 0.44 mm; the smallest of the 78 shifts 1.1 mm without a turn. Largest: 142 degrees (the tongue tip in
  `07_ProChall_Dyrdek1`) and 65 mm (`DMODW1`). In 72 of the 78 the left upper eyelid turns more than 10 degrees, in 61 the jaw more
  than 3.
- The 78 clips play in 38 scenes: the pro challenge intros, the story scenes (Reda, Coach Frank, the photographers,
  the film enders) and the attract scenes. In 29 cases it is the scene's first actor, in 50 a further one. The lesson demos (`tut_sksc_01`) and the Trick
  Guide have a still face.
- Example, `06_CoachIntro_Frank1`: the left upper eyelid is 4.7 degrees from its bind at frame 60, 29.7 at 66, 8.7 at 70,
  a blink; the jaw 4.6 degrees at 66.
- Every clip's stored pose is a face bind of `facebinds/` within 0.09 mm (bone positions; rotations not compared).
- The lips and mouth corners also scale (up to 0.51 off 1).
- The face hangs under HEAD (`FACE` > `OFFSET_*` > bone), so everything is read relative to HEAD.

Engine:

- `faces.rs` `ClipFace`: the clip's face bones and their bind relative to HEAD, from `SceneClip::parse_bind` of the same
  file. `load_scene_clip` reads both.
- `pose_scene` binds the scene's own `Face` (State `Scene`) once the skin's binds are loaded and moves each joint by the
  clip bone's `posed * rest^-1` from the head's own bind, the rule of the gameplay face. So the clip's actor may differ from the head
  that plays it. A clip without face bones rests the face.
- Callers: `nis_player.rs` (the actor on the player's rig and every further actor) and `trick_guide_scene.rs`. They run
  after the gameplay face, so the scene wins while it plays. At its end `Face::rebind` lets the gameplay face take over
  again in the next frame.
- Log: `FACE_SCENE joints=.. clip_bones=..` per bound actor.

## Mods

- A modded clip brings its own `FACE` keys, a modded install its own banks.
- Lua (capability `faces` 1, reference `sdk/ENGINE_API.md` "Faces"): `sdk.player.set_face(poses)`,
  `sdk.world.set_npc_face(id, poses)` (`id` of the living_world events) and `sdk.world.set_all_faces(poses)`, `poses` =
  `{{index, weight}, ...}` (at most 16, index 0..127, weight 0..1), nil gives the face back. A mod's faces end with it
  (`modding/faces.rs`).
- Behind it: `Faces` (resource, `FaceOverrides`), a face mix by owner for everyone, the player or one NPC skater. The newest wins.
  One owner keeps its newest 64 NPC skaters, so entries of skaters that are gone do not pile up.
- A cutscene shows its clip's face over any override. A mod changes it with its own scene clip.

## NOT RETAIL YET

- Distance and mode gates of 82593318 (`mode` 0, or the skater's own flag and `mode` below 4 [research]): every drawn skater
  gets its face.
- The created skater's bank is found by the head's shape; retail picks by skater type [research].
- The mix is one normalized linear blend; retail blends pairs in order.
- On the three pro heads that differ from their bank, retail may draw the bank's bind. The final step in retail (which
  code puts the deltas over the bind) was not found; the order here follows the data and the scene clips.
- A skater without a hand bank: NPC skaters then show no face poses either.
- Online skaters keep a still face. In a replay the face follows the live skater, like the fingers.
- Cutscenes: whether retail keeps the drawn head's own proportions when another character plays a clip was not checked.
- The marquee preview and the skater photo pose the body with a scene clip and keep the gameplay face.
- Speech does not move a skater's jaw.

## Files

`tools/asset_pipeline/character_glb.py`, `test_character_glb.py`; `crates/skate-core/src/animation/face_mix.rs`;
`crates/skate-data/src/face_banks.rs`, `hand_banks.rs`, `animation_frames.rs`, `animation_frames/native.rs`;
`crates/skate-game/src/faces.rs`, `animation.rs`, `animation_pose.rs`, `animation_pose/authored_clips.rs`, `nis_player.rs`,
`trick_guide_scene.rs`, `modding/faces.rs`, `modding/mod.rs`; `crates/skate-data/src/scene_clip.rs`;
`crates/skate-mods/src/vm.rs`, `api.lua`; `sdk/skate.lua`, `sdk/ENGINE_API.md`.

## Verification

- Export, old and new converter on `jerry_hsu`, `andrew_reynolds`, `attiba_jefferson` and `dem_bones`: the 69 earlier joints,
  their matrices and inverse binds identical; positions, normals, UVs and triangles identical; the face weights folded back
  to the head equal the old weights. 102, 100, 102 and 69 joints now.
- `test_character_glb` (8 tests) passes.
- Not run yet: `face_mix::tests`, `face_banks::tests`, `faces::tests`, and the data test `the_installed_face_banks_load`
  (`SKATE3_ASSET_ROOT`): all 104 banks, and `jerry_hsu` pose 9 against values decoded with the scratch reader.
- Not run yet, cutscenes and mods: `faces::tests::a_scene_clip_moves_another_head_from_its_own_bind`,
  `a_clip_without_face_bones_rests_the_face`, `modding::faces::tests`, `faces_validate_and_the_lua_calls_submit_them`
  (skate-mods), and the data test `the_installed_scene_clips_move_faces` (`SKATE3_ASSET_ROOT`): 353 clips, 78 moving, Coach Frank's blink.
- Open: a build, a data refresh, a close-up in game, a side-by-side with retail.
