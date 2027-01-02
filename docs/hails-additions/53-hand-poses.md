# 53. Hand poses (finger banks)

Status: in `hails-additions` (2026-12-29): the banks are read and blended (`crates/skate-data/src/hand_banks.rs`); the
player, the replay-puppet NPC skaters and the pedestrians pose their fingers each frame; physics NPC skaters and
online skaters do not yet. Research `.local/research/b1178-hand-banks.md` (banks, loader, engine touch points),
`b1179-hand-pose-selection.md` (run-time selection) and `b1183-ped-hand-poses.md` (pedestrians).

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
same banks (`HandBanks`, loaded by the player's system). Physics-simulated NPC skaters (`NpcSim`) run the player's
`SkaterAnimation` step, which keeps its pose commands in `hand_commands`; `present_pose` adds their fingers the same
way after the body bones (`NpcSim::animation`), not blended with the previous tick like the body. Tests pass (85
animation / NPC / custom model). Not checked: an NPC skater close-up, a side-by-side with retail hands. Online skaters
still use the bind pose; pedestrians: below.

**NOT RETAIL YET.** Nothing samples the channels at run time yet; retail's own blend of the pose table is not checked (ours is a normalized linear mix); our character export
folds the Arm rx2 finger bones into the hand bone (`tools/asset_pipeline/character_glb.py`, `retail_character.py`),
and `animation.rs` `bind` rejects skin joints the 36-bone rig lacks, so fingers stay rigid until both change.

### Pedestrians

- [data] 444 of the 462 clips in `PedestrianSkeletonPres` key LEFTHAND / RIGHTHAND pose channels, the same way the
  skater clips do. The ped models already carry the bank's finger bones on both hands (LeftHandIndex1-2,
  LeftHandRing1-2, LeftHandThumb and the Right ones; 39 skin joints). They are not animated by the clips and followed
  their hand rigidly until now.
- [data] `PedestrianLeftHandRegular` (5 bones, 13 poses): pose 0 equals the ped rig's left finger rest locals
  (`PEDESTRIAN_RIG_TPOSE`). The right finger bones sit in mirrored frames, in the rig and in the ped models' skin binds
  alike: hand-relative, Index1 / Ring1 / Thumb have z flipped and Index2 / Ring2 are fully negated (the second joints'
  frames are also turned 180 degrees). The rig's mirror table (`pose_mirror::mirror`) does not map pose 0 onto them
  (tried, the test failed).
- Retail [code] (research `b1183-ped-hand-poses.md`): record 83011650 (`PedestrianHandACS4BoneHands6BoneFace`)
  names PedestrianLeftHandRegular for both hands; 827BDEC8 loads it twice. Per ped, 827BF090 reads the body's
  "LeftHand" / "RightHand" / "Face" channel programs (entry at ped+0x470); 827BE0D0 replays each hand's program over the
  POSE frames (827BEC80, rejected by 827BED98 when a pose index or weight is out of range) and copies the result with
  CopyFrameData 828C8E00 into the ped's pose buffer at the sqt_offset of the hierarchy part "LeftHand" / "RightHand".
  That copy is a plain memcpy; no mirror or fix-up was found between the replay and the copy. At most 10 peds per call.
  Record 83011678 (`PedestrianHandACS17BoneHands48BoneFace`, the skater banks) goes with the marquee skeleton.
- Ours: `PedAnimPlayer::hand_commands` writes the steps `PedAnimPlayer::pose` takes (the previous layer blended into
  the current one, mirrored layers mirrored, the channel clip over it) as pose commands; `hand_mix::evaluate` runs
  them over each clip's hand keys (`PedClip::hand_keys`); `living_world/ped_hands.rs` blends the bank poses and sets
  the finger globals after the body in `present_ped_pose`. The right hand: the left result mirrored across the hand's
  z plane, then a per-finger frame fix computed once from the two rest poses, so pose 0 lands exactly on the right
  rest pose and a mod rig gets its own fix. The bank name is `ped_hands::PED_HAND_BANK`; a missing bank leaves the
  fingers following the hand, with one warning. Tests `ped_anim::tests::ped_hand_bank_fits_the_ped_rig` (skate-data),
  `ped_hands::tests::the_ped_hand_bank_poses_both_hands_at_rest`, `peds::tests::hand_commands_follow_the_pose_layers`.
- **NOT RETAIL YET:** the right hand. A verbatim copy, as retail's path reads, would put the right knuckles on the
  wrong side of the hand in our rig, so retail must compensate somewhere not found yet (CopyFrameData's deferred copy
  executor, the 4-vs-5-bone count in the record name, a mirrored clip swapping the hand channels: all not checked). Also
  not checked: the channel clip takes both hands at its channel weight; the 10-peds-per-call cap is not ported (every
  drawn ped gets hands).
- Checked 2026-12-29: offline renders (`render_glb.py --focus-joint LeftHand|RightHand` on `male_adult_1` from the
  ped pose dump, which now poses the fingers) at rest, mid-walk and mid-idle: both hands curl naturally, the right hand
  mirrors the left with the knuckles on the right side, walk and idle differ. A DownTown game run: `PED_HANDS
  bank=PedestrianLeftHandRegular bones=5 poses=13`, no errors, frame time as before (4.66 ms). No ped was near the
  camera, so a ped close-up in game is not checked yet.

### Pedestrian faces

- Data [data, 2026-12-29]: 390 of the 462 ped clips key a `FACE` pose channel (same key format as the hands).
  `PedestrianFaceRegular.abin` holds the face rig (HEADEND, JAW, EYEBROW, EYELIDS, MOUTH), a mouth cycle
  `NPC_FACE_MOUTH_N_0_CYC` (151 frames) as its first clip and the pose library `POSE` (13 poses). The five bones are
  ped rig bones 37 to 41, and pose 0 matches their rest locals. The ped models weight vertices to Jaw (about 100 to 400
  per model), Eyelids and Eyebrow (a few to 80); none to HeadEnd or Mouth (`big_black_lw`, `female_adult_1..3`
  checked).
- Retail [code, b1109 / b1183]: record 83011650 (`PedestrianHandACS4BoneHands6BoneFace`) carries the ped's face
  program next to the hands (`Face` key, entry +8), replayed by 827BE6D8 with the gum-flapping struct (talking peds
  blend the mouth cycle over it, b1109).
- Ours: `living_world/ped_face.rs` loads the bank's `POSE` clip (`HandBank::load_clip`), mixes the clips' face keys with
  the same pose commands as the hands (`PedClip::face_keys`, `hand_mix::evaluate`) and sets each face bone's local
  under its rig parent in `present_ped_pose`, before the fingers. Mod reach: the face keys come from the clips, so a
  modded ped clip brings its own face poses; the bank name is a constant (`PED_FACE_BANK`).
- Talking (gum flapping) [code, research b1184; checked the 830CFDDC / +0x426 reads and the 48-byte jaw copy
  in the recomp code]: `827BE6D8` (PedHandFace_ReplayFaceAndGumFlap) takes at most two talking peds, the speakers of
  the speech system's living-world streams while that stream's playing byte is set (set when a line's take starts,
  82C5DC80; cleared when it ends or stops). While there is one, one shared mouth cycle (`NPC_FACE_MOUTH_N_0_CYC`,
  regular peds) advances by dt clamped to [0, 0.8]. `827BEB78` (PedHandFace_ApplyGumFlapJaw) then copies the cycle's
  Jaw over each talker's Jaw, weight 1, no ramp; every other face bone keeps its face pose. Ours:
  `SpeechPlayer::talking` (streams with an open voice), `WorldSpeech::talking(2)`, `PedFace::step_mouth` / `talk` in
  `present_ped_pose` (the speaker id is the ped entity). Constants `PED_MOUTH_CLIP`, `PED_MOUTH_BONE`,
  `MOUTH_STEP_MAX`, `MAX_TALKERS` in `ped_face.rs`.
- NOT RETAIL YET / not checked: whether the mouth clip wraps in retail (ours wraps); full-face peds
  (`SkaterRig_FACE_MOUTH_N_0_CYC` in `PedestrianFaceFull`) are not used by our peds.
- Blinks: none for peds [data, b1109 Blinking]: both mouth cycles keep the eyelids still and no blink code was found, so a
  ped's eyelids move only where its clips key the face. Not checked: a gameplay blink for skaters (the reader of the
  30-pose face table).
- Checked: tests (`the_ped_face_bank_rests_on_the_ped_rig` with the data, `the_mouth_cycle_drives_the_jaw_of_a_talker`, ped core / game tests). The ped pose dump
  (now with each capture's face mix and the clip's face keys) shows the wander walk / idle / turn clips key pose 0 or no
  face at all, so wandering peds keep the rest face; the face changes in action clips (for example the bum attacks key
  poses 3 and 4). Not looked at in game yet.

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
