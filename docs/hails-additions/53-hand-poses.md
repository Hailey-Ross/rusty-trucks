# 53. Hand poses (finger banks)

Status 2026-12-28, world/challenges: the banks are read and blended (`crates/skate-data/src/hand_banks.rs`); nothing
poses fingers in game yet. Research `.local/research/b1178-hand-banks.md` (banks, loader, engine touch points) and
`b1179-hand-pose-selection.md` (run-time selection, in progress).

## The banks [data]

miscload ships five hand banks, extracted whole by setup to `private/stock/data/anim/`:

| Bank | Bones | Clip | Poses |
|---|---|---|---|
| `SkaterLeftHand`, `SkaterRightHand` | 17 finger bones (THUMB1-3, INDEX1-3, MIDDLE1-3, INHANDRING + RING1-3, INHANDPINKY + PINKY1-3) | `POSES`, 60 fps | 62 |
| `SkaterLeftHandPres`, `SkaterRightHandPres` | finger rig, reference pose only | none | 0 |
| `PedestrianLeftHandRegular` | 5 | `POSE` | 13 |

The clip is a pose library: each frame is one hand shape, not an action.

## Retail [code]

- 82858810 (recomp `skate3_recomp.42.cpp:7173-7183`) loads `data\anim/SkaterLeftHand.abin` as "SkaterLeftHandDB"
  (AnimDB_LoadFromFile 82D19BD0), builds a "BlendPoseTree" node keyed "SkaterLeftHand" and bakes every frame of
  "Poses" into a pose table; the right hand follows at `:7916`. A hand shows a blend of those table poses.
- SkaterActor_Ctor gives each skater one finger buffer per hand (actor +0x3A78 left, key 830BFAF8 right;
  `skate3_recomp.18.cpp:19589-19640`).
- The skater reset 825973D8 finds the "SkaterLeftHand" / "SkaterRightHand" nodes and calls 828D1B80 on their
  playback (`skate3_recomp.18.cpp:34142-34207`; what that call does is not checked).
- What picks the pose (research `b1179-hand-pose-selection.md`): no game state does. Every body clip keys its own
  pose channels LEFTHAND, RIGHTHAND and FACE [data]: count in bits 13..17 of the clip flags (payload +0x34), offsets
  table at payload +0x30, each channel a key, a paired key and `(i16 time 0..8191 over the clip, i16 pose frame)`
  keys. The clip node 82D26010 writes the pose at the clip time (two neighboring keys and their weight); the body's
  blend nodes push the body's own weights into the channels (82D21E28); after the anim update 82596DB8 calls
  82593318, which replays each hand's steps through 82592C90 (sample POSES frames, blend, add onto `rig_TPose`) into
  the actor's finger buffers (+0x3A7C left, +0x3A84 right). A clip without channels writes pose 0.
- Peds: PedHandFace_BindHandBones 827BDEC8 loads PedestrianLeftHandRegular for both hands (records at 83011650); a
  record at 83011678 points one ped class at the skater banks.

## Ours

`HandBank::load(asset_root, name)` reads a bank's rig and decodes every pose of its clip: the parts are RAW like the
scene clips (codec word RD, 32-byte part header, not VBR), so it decodes through `SceneClip`, the clip composed over
the bank's reference pose [the same rule as the scene clips; for the hand banks not compared with retail]; `HandBank::blend` mixes chosen poses (normalized weights; rotations sign-aligned and
renormalized). Bank names are constants a mod can point elsewhere. The clip reader keeps each clip's pose channels
(`abin::Clip::pose_channels`, `PoseChannel { key, pair, keys }`; a table that does not read leaves the clip without
channels so a bad table never stops a bank from loading). `PoseChannel::sample(phase)` gives the poses at a clip phase:
the first key at or past the time and the key before it, linearly weighted (one pose when both match). Which way
retail's weight runs (EvalA) is not checked.
`skate_core::animation::hand_mix::evaluate` runs the body's pose command list over hand mixes, like retail's channel
steps (b1179): a clip pushes its sampled LEFTHAND / RIGHTHAND keys (pose 0 when it keys none), blends and weighted
blends mix with the body's weights, Mirror swaps the hands. **NOT RETAIL YET:** Add keeps its motion side (retail's
add for the hand channels is not checked). Probe [data]: the decoded bank poses are absolute finger locals: pose 0's
translations equal the Arm rig's finger bind locals (LEFTHANDTHUMB1 0.0228 / -0.0083 / 0.0311 both; INDEX1 0.0897 /
0.0359 / 0.0203 both), so a blended pose goes straight onto the finger nodes.

**E2 / E3 in the engine:** `animation.rs` keeps the 34 finger joints it skips at bind (log `GAME_CHARACTER_FINGERS
joints=34`) and `pose_fingers` sets them each frame after the body: the skater's last pose commands
(`SkaterAnimation::hand_commands`) through `hand_mix::evaluate`, each clip's hand keys (`ClipFrames::hand_keys`,
filled from the abin pose channels) sampled at time / clip length, `HandBank::blend` of the chosen poses, and the
skin basis like the body bones. Missing banks leave the fingers in their bind pose with one warning. Checked
2026-12-28: DownTown close-up (dev mod hand-cam), fingers curled in a relaxed pose, 350 body bones as before, no
errors. NPC skaters (E4, replay puppets): `for_scene` keeps their finger joints and `present_pose` adds
`AnimationStatus::finger_transforms_into` from the puppet's own pose commands (`PoseScratch::commands`), with the
same banks (`HandBanks`, loaded by the player's system). Tests pass (85 animation / NPC / custom model). Not checked:
an NPC skater close-up, a side-by-side with retail hands; physics-simulated NPCs (`NpcSim`), pedestrians and online
skaters still use the bind pose.

**NOT RETAIL YET.** Nothing samples the channels at run time yet; retail's own blend of the pose table is not checked (ours is a normalized linear mix); our character export
folds the Arm rx2 finger bones into the hand bone (`tools/asset_pipeline/character_glb.py`, `retail_character.py`),
and `animation.rs` `bind` rejects skin joints the 36-bone rig lacks, so fingers stay rigid until both change.

### Finger bones in the characters (plan, research `b1180-finger-bone-export.md`)

- Every skater character goes through `character_glb.convert` (skater.glb, pros and marquee actors, CAS parts, the
  customizer's assembled character). `retail_character.py` `renderable_meshes` (`resolve`, :202-225) walks each
  rx2 bone up to the first ancestor in the 36-bone map, so finger weights land on LEFTHAND / RIGHTHAND.
- The CAS Arm parts carry and weight all 34 finger bones (9 of 9 Arm parts, 10 of 10 Accessory, 2 of 97 OuterTorso, 1 of
  22 WristItem; [data]); the Arm rig has the same 17 bones per hand as the banks (different order, so map by name).
- Engine: `animation.rs` `bind` and `for_scene` fail on a joint outside the rig (checked), so finger joints must
  be skipped or given rig slots first; the plan is a render rig of the 36 body bones plus 34 fingers after them,
  finger locals written after the body pose so the first 36 matrices stay identical.
- Bank bone names [data]: LEFTHANDTHUMB1..3, LEFTHANDINDEX1..3, LEFTHANDMIDDLE1..3, LEFTINHANDRING, LEFTHANDRING1..3,
  LEFTINHANDPINKY, LEFTHANDPINKY1..3 (RIGHT the same); roots THUMB1, INDEX1, MIDDLE1 and the two INHAND bones hang off the
  hand. Ped bank: LEFTHANDINDEX1-2, LEFTHANDRING1-2, LEFTHANDTHUMB.
- Steps: (E1, DONE 2026-12-28) `animation.rs` `hand_child`: bind and `for_scene` skip a joint outside the rig whose
  nearest rig ancestor is LEFTHAND / RIGHTHAND (it follows the hand rigidly); any other unknown joint still fails; (S1, DONE 2026-12-28) `character_glb.py` `finger_rig`: the
  body rig plus each finger bone of the bank list (`FINGERS`) the parts bind under a bone already in it, so finger
  weights stay on their own joints; a Refresh Game Files (groups character and livingworld, the customizer); (E2) the bank rest pose on the fingers; (E3) the
  clips' pose channels; (E4) online and NPC characters. A character without fingers (mods, mixamo imports) keeps
  loading as today.
- The research also said the 36-name list passed to the converter holds finger names at 32..35; checked: `character_glb.py`
  replaces names 32..35 with the `_REPARENTED` bones and their reference worlds (:46-47), so the GLB is right.

## Verification

- Finger export, old vs new converter on the disc's default skater (scratch script, not in the repo): body joint order,
  node matrices and inverse binds identical; 34 finger joints added (35 to 69); positions, normals and UVs identical;
  finger weights folded back to the hand equal the old weights within 1.2e-7 (10 primitives); every finger inverse bind
  inverts its node world. `tools/asset_pipeline/test_character_glb.py` (3 tests) and the setup suites: 45 tests OK.
- After Refresh Game Files (groups character and livingworld, the customizer; 2026-12-28) a DownTown run binds
  GAME_CHARACTER_READY bones=350, the same as before the change, with no bind errors; the screenshot shows the skater,
  hands and NPC skaters as before.

`hand_banks::tests::a_blend_mixes_the_chosen_poses`, `a_channel_samples_its_neighboring_keys`, `animation::custom_model_binding_tests::finger_joints_under_a_hand_are_skipped_and_other_unknown_joints_still_fail`; data-gated `the_installed_hand_banks_load`
(`SKATE3_ASSET_ROOT=<install>\assets`, 17 / 62, 17 / 62, 5 / 13). Data-gated `the_installed_body_clips_key_hand_poses`: OnBoard 2,672 clips, 2,630 with all three channels,
top hand pose 58; OffBoard 652 / 652, top 51 (all inside the 62 POSES frames); keys in time order, ending by 8191
(one lead key before the start: INVERT_HANDPLANT_FS_1FTBACK_INTO_FC at -7019).
