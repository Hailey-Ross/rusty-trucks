# 55. Bloom

## Problem

Retail Skate 3 adds a soft glow around bright areas (bloom) and faint lens ghosts. Our tone pass added none: the
fast_uber pass's bloom texture (tf3) was missing, so bright skies, lights and white surfaces had no glow.

## Root cause and evidence

Research b1212 (`.local/research/b1212-bloom.md`) and b1214 (`.local/research/b1214-bloom-blur-combine.md`); checked
the parts marked so in each file's "checks" section.

- Values [data, checked]: post_fx `bloom` (bound at mgr+2704 by 827EB510): threshold 0.4, saturation offset 0, gains
  (3.0, 0.1, 0.5). `bloom_failure` / `bloom_hall_of_meat` / `bloom_success` hold the same values on the disc. post_fx
  `flare` holds the six ghosts (scales 0.8 / 1.6 / 1.75 / 2.0 / 6.0 / 0, colors (0.2, 0, 0) x2, (0, 0.2, 0), (0, 0, 0.2),
  (0.2, 0, 0), (0, 0, 0)).
- Per district [code + data, checked]: 82800FF8 rebinds the bloom record with the district's environment
  (`render_locations` field FCA631C5B7DE4BE2; its base + 2960 is mgr+2704, the manager sits at base + 256). The skate
  parks (megapark / spacepark, startpark, downtownpark, industrialpark) name rows with threshold 0.5, saturation offset
  1.0 and gains (0.5, 0.6, 1.0); the cities, SkateSchool, BlackBoxPark and MaloofMoneyCup use the plain row; the character
  editor names `bloom_femain` (threshold 1.0, saturation 0.2, gains (3.0, 2.0, 1.0)). Research b1217.
- Chain (827EFD98) [code]: threshold to W/4 (technique "default"), downsample to W/16 ("bloom_alpha") and 32 x 16, a
  horizontal Gaussian blur of the quarter level (gain 1.0), a horizontal (gain 0.1) and vertical (gain 1.0) blur of the
  1/16 level, the combine (vertical blur of the quarter level times 3.0 plus 0.1 times the 1/16 level, center-box alpha),
  then bloom_ghost. fast_uber adds the result to the scene: `scene * 1.41 + tf3`.
- Threshold (bloom_dof_tap4_minusthresholdPS): 4 box taps of the gamma scene (each bilinear over the 8-bit sqrt(tm / 2) values; ours builds those per texel from the HDR scene and filters them by hand), squared back to tm / 2, mean m,
  `sat((m - t) * c4.z) + c4.x`, then 827EF1F0's saturation matrix (identity at offset 0); alpha = luma (0.3, 0.4, 0.3).
- Blur (bloom_dof_tap9PS): 9 bilinear taps of a sigma 3 Gaussian (827E91A0, weights sum 0.9956). 827F6DC0 divides the
  offsets by the source width, also for vertical passes; the combine divides by the height.
- Ghosts (bloom_ghost): `tex(uv) + sat(sum dot(t_i.rgb, 0.33) * t_i.a * G_i)`, `t_i` sampled at `(uv - 0.5) * -s_i + 0.5`.

## Change

- Export (`tools/asset_pipeline/render_parameters.py`): `post_fx.bloom` / `_failure` / `_hall_of_meat` / `_success`
  (two rows: the first four fields, then the three gains) and `post_fx.flare` (six rows: rgb, scale) in
  `render-parameters.json`, plus `post_fx.bloom@<map>` (the row the map's environment names) and `post_fx.bloom_femain`.
  Changes the environment setup group.
- `crates/skate-game/src/retail_bloom.rs` + `retail_bloom.wgsl`: `BloomSettings` (resource; loaded from the export at
  startup and on every map change: the map's row, else the plain one; off without them, `SKATE_BLOOM=0` turns it off) and the seven passes into two quarter and two 1/16 targets
  (Rgba16Float), recorded by the exposure node before the tone pass. `retail_tone.wgsl` adds the result to the curve.
- Success and failure looks (827F5450, `screen_looks.rs`): cMsgObjectiveComplete, cMsgChallengeSuccess and cMsgChallengeFailed
  each restart a timer (827A9C70 / 80 / 90); 827AAC58 / 827AADF8 read the amount from record F332E7155560FC55 `default`
  (1 s for an objective, 3 s for a challenge) and send it to the look code. Success takes the larger of its two amounts and
  goes before failure. Threshold and saturation lerp to `bloom_success` / `bloom_failure` by `functions_success` /
  `functions_failure`; the gains are the look row's at once. On the disc all three amount curves are 0 throughout, so only
  the gains change, and only where the map's row differs from `bloom` (the skate parks). Gains a mod set stay. The color
  matrices use the same amounts. Who starts them (doc 42 "Screen looks"): the objective timer starts on every completed
  objective row (posters 82C6E4B0 and 82C6F8C0). No poster of cMsgChallengeSuccess /
  cMsgChallengeFailed was found in the code, the challenge graphs or the world scripts, so the engine never
  starts those two; a mod can start any of the three with `sdk.world.play_look`. A scan of every unpacked entry of the disc's .big archives (2026-12-30; the world district, proxy, create-a-character, marquee and park asset archives left out, audio\music\overlays.big not readable) finds neither id nor name, while the same scan finds cMsgObjectiveComplete in 16 challenge graphs of db.big.
- The presentation fade (cMsgFadeAmount) does not drive these looks: it lands in its own field (827F5450 at 827F68B8) with a
  black color and the amount as alpha. An earlier reading (b1081) missed that the decoder writes at block + 0x10.
- Mods: `sdk.world.set_tuning("bloom", {enabled, threshold, saturation, gains, ghosts, radial_blur})` (skate-mods `BloomPatch`;
  `ghosts` = the `flare` row's six {r, g, b, scale}, `radial_blur` = C, which a camera scene replaces); unset fields keep
  the disc row (`BloomBase`), and a disabled mod's patch is dropped.
- Camera takes (research b1216, b1228; `take_bloom` in `skate-data/src/ice_camera.rs`, `NisBloom` / `in_scene` in
  `retail_bloom.rs`, fed by `nis_player.rs`):
  - The start of a camera scene raises the override gate (render globals +0x7E00, 8282A8F8; the scene flag +0xA5 is on by
    default, 82827060) and its end clears it (8282B348). While it is up, 827F3D20 runs 827F5450 (row and looks) first and
    then replaces the result: threshold = T * 0.5, saturation offset 1.0, gains (4 I, 4 (1 - C) I, 0) and C = R, with
    T = BLOOM_THRESHOLD, I = BLOOM_INTENSITY, R = RADIALBLUR. So a scene hides the map's row and the success / failure
    looks for its whole length, not only while a take keys bloom.
  - A segment with BLOOM_OVERRIDE on takes T and I from its keys (82678780), one with RADIALBLUR_OVERRIDE on takes R
    (8267C9A0). Without the switch each value goes back at once to the base block, which 827A73C8 fills with T 1.4, I 0.5,
    R 0 (threshold 0.7, gains (2, 2, 0)). Most keyed takes rest at T 1.4, I 1 and flash by dropping T
    to about -0.7..0.3 (six end at T -1.42 with a low I).
  - Keys: a float element has its own scale below and above its default (82C8E860, 82C8EA70). Threshold 8 bits, default
    1.4 in -2..2; intensity 8 bits, 1 in 0..1; radial blur 8 bits, 0 in 0..1; tangents 6 bits, 1 in 0..8. A segment
    blends linearly, or by the camera keys' Hermite when its CUBIC switch is set (828F0990, 828F0BB0), so the values go
    through `CameraTrack`. Nothing clamps the result.
  - The values clear when the scene ends, is skipped, stopped or replaced, and on a map change. `NIS_BLOOM` in the log
    marks where a take leaves and returns to the base values.
  - Radial blur needed no shader work: the blur, combine and ghost passes already read C.
- Mods in a camera scene: a threshold, saturation or gains a mod set stays, as gains do under the looks, so a mod's choice
  holds everywhere (a mod that sets the threshold also stops the flashes). Fields it left alone follow the scene.
  `enabled = false` turns bloom off in scenes too.
- The 32 x 16 level is not built: its reader is the exposure meter (827F0D00 locks it, 827F0B78 sums its alpha; b1215),
  not the picture. Our meter samples the HDR scene instead (doc 09).

## Verification

- `cargo test -p skate-game --bin skate3rust -- retail_bloom::`: the Gaussian table against 827E91A0's values, the
  threshold constants for plain play, the settings from the rows, the uniform size, a scene over the row and the looks, a
  mod's values in a scene, the clear after it.
- `cargo test -p skate-data --lib -- bloom_tests`: key decode at both ends and the default, linear against cubic, no value
  without the switch. With `SKATE3_ASSET_ROOT` and `--ignored`: the disc's scenes key bloom in 72 takes, radial blur in 2
  and the fisheye in 47 (a separate script over the same file counts the same).
- `cargo test -p skate-game --bin skate3rust -- nis_player::`: a take without keys shows the base block's values.
- `exposure_and_tone_shaders_validate`: the bloom shader validates with naga.
- `py -3.13 -m unittest tools.asset_pipeline.test_environment`: the bloom and flare rows export.

## Open questions

NOT RETAIL YET: which program "bloom_alpha" uses is inferred (b1215: 4 taps one source texel out, saturated rgba mean,
as ours); the switch is per loaded map, retail's follows the camera's district; the character editor's `bloom_femain` row is
exported but not used; the ghost
pass samples the combine output, so its `t_i.a` is the combine's center-box alpha (b1214 calls it the threshold
alpha: not checked); the center tap under C != 0 (b1214 reads it as uv' = uv, but its own table puts entry 4 at 7.30 texels; ours follows the shader's off4 literally); the ghosts' alpha does not fade with C (the tone pass reads rgb only). Not yet ported (b1216): the Hall of Meat branch (its
row equals the plain row, but not the parks' rows, so it would show in a park). Camera scenes, NOT RETAIL YET: only scenes
the NIS player runs get the scene values (the replay reel's, the Trick Guide's and the front end's camera scenes do not);
the scene start skips the gate when a counter (`*(*0x83035508) + 0x2C00`) is above 0, meaning unknown; which scenes clear
the +0xA5 flag is not known, so all are taken as set; a timed blend of the threshold (+0x7C9C..0x7CB0, 827A7298) exists in
the code but nothing that starts it was found; the reel transition's `-2 x` on the threshold is left out in scenes as in
play. A mod has no value of its own for scenes: that needs a field in the `bloom` tuning. The `rendering_bloom` region layer has no known consumer (b1217).
Not seen in game yet.
