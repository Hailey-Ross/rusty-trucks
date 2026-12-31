# 54. Cloth and hair (ROPA)

## Problem

Skate 3's shirts, hoodies, jackets, jerseys and some hair move with the body: retail runs a small cloth simulation
(EA's ROPA) on them. The disc ships 141 cloth files in `data/ropa2/`; our engine read none of them, so every garment
and haircut stays rigid.

## What the files are

Research b1207 and b1208 (`.local/research/b1207-ropa2.md`, `.local/research/b1208-ropa2-layout.md`).

- One `.r2b` per garment or hair part, named by the part's LOD 0 model id [data]. 99 of 141 ids appear as a part's
  `<lod idx="0">` in the exported customization XML: 60 create-a-skater parts, 39 pro skater recipes. The other 42
  appear in no exported XML (not checked: ped recipes, DLC). The shape name inside a file is not always the garment's
  name (`rob_dyrdek.xml`'s hoodie uses a file whose shape is `tshirt_hShape`).
- Layout [data, checked on all 141 files]: magic `ROPA2FILE_0.5` (16 bytes), ten little-endian counts at 0x10, the
  effect node block at 0x38 (`RopaEffectNode1`), then nine sections from 0x6C whose sizes add up to the exact file
  length: 0x74 records, section A (0x58), particles (0x58: rest position, mass at +0x54), drivers (0xF0: the shape
  name, index i at +0x40 and +0xEC), distance links (0x30), sections B and C (0x18), one 0x4C group (holds
  `gforce -9.8`), 0x78 groups. Count 3 is the total constraint count (particles + links).
- Links [data]: kind 0 keeps two particles at their rest distance (301,439 links, min == max == the measured
  distance); kind 1 ties a particle to its driver within a drift (145,893 links, 64,247 pinned with drift 0, 1,597
  more under 5e-7). Every particle has mass 1.
- Retail [code]: `guess_ROPA_CreateEffect` 82781DE0 (character presentation) makes at most 4 effects per character
  and loads each with `Ropa_LoadFromBuffer` 828189C0. It keeps the counts, the particles and the links; 82819568
  builds a driver table from the driver count (whether it copies anything from the 240-byte records is not checked).
  Each frame the solve runs the distance links, then the driver links (one iteration with retail values, below).

## How retail runs it

Research b1209 (`.local/research/b1209-ropa-drivers.md`; checked the items marked so).

- Driver targets [code, checked]: each cloth slot has a skinning job whose output stream is the buffer held at
  effect +0x1C0, stride 32 (82783128). Driver i is garment vertex i skinned with the mesh's own bone weights, so a
  particle is pulled toward where the rigid garment would be. The `.r2b` carries no bone data.
- Solver values, set every frame by 82817930 [code + data, checked]: +0x90 = 3.0, +0x94 = 0.01, +0x98 = 1.0,
  +0x9C = 2.0 (gravity is -2.0 on y; the file's `gforce -9.8` is unused), +0xA0 = 0.3075, +0xA4 (slack) = 0.057,
  +0xA8 = 0.375, +0xAC = 1.5, +0xB0 = 1 (iterations). Pinned particles get w = -1.0; minimum time step 1e-5.
- Not checked: the write-back (82818548) moves each render vertex to its mapped particle
  through a u16 map at +0x1AC, then 82783038 copies it into the vertex buffer; wind is a sine over a global clock with
  amplitudes from 8-point curves of skater speed in a per-character block; one integrate and one solve per frame on a
  dt averaged over 30 frames; the per-part flag bit in 82781DE0.

### One frame (research b1210, checked the offsets each function reads)

- dt: a 30-frame running average (ring at effect +0x00..+0x74); on reset the previous dt takes it.
- Integrate (828180F8), only particles with prev.w > 0 that have a render vertex: n = P + (P - Q) * dt / prevDt +
  gravity * dt^2, Q = P; then wind: each axis gets amplitude * sin(frequency * other axis + phase * t) when its
  byte at +0xF0..+0xF2 is set (t a global clock). No damping term.
- Distance links (8281AE28): a pair may compress by the slack 0.057 below its rest length but not stretch past it;
  the correction is split by inverse mass, skipped for pinned ends and for pairs closer than 1e-5.
- Driver links (8281B8E8, research b1213; loads checked: particles +0x1A0, targets +0x1C0, k = (+0x1B8) *
  (+0x1B4), 0.375 / 1.5 from +0xA8 / +0xAC, the max > 0 select, the pin test). Particle i pairs with target i, each
  target being a skinned position T and a direction V. The leash length is max (or min when max is 0, n = V; with
  max > 0, n = -V). The offset T - P is squashed (y divided by 0.375, its part along n divided by 1.5); past the
  leash the particle moves back onto it, mapped back through the same factors. Then a one-sided plane through T
  along n pushes it back if it crossed, and the result is blended from the target: T + (R - T) * k. Pinned
  particles take T. k is 1.0 * 1.0 (0x8231A844) at setup; 82782AE8 lowers +0x1B4 for a look slot (value not read).
  Every max-0 link on the disc (min is always 0) is a zero-length leash: the particle sits on its target.
- Write-back (82818548): each render vertex takes its particle's position. The particle index is the 4th int16
  (w) of the mesh's SHORT4 POSITION element (research b1211; checked on female_hair_bob: 1146 particles, w covers
  0..1145 exactly). 827829B8 builds the map and fails when a particle has no vertex or an index is out of range:
  of the 60 create-a-skater cloth parts, 57 match exactly; female_hair_bob_hat (835 of 840), vato_jacket_open_male
  and hoodie_hooddown_pullover (indices past the particle count) do not, so those three would get no cloth.
  Non-cloth meshes fill w too (a welded index): the `.r2b` file, not w, marks a part as cloth.

## Change

- `crates/skate-data/src/ropa2.rs`: `Ropa2::parse` / `Ropa2::load(asset_root, model_id)` read a cloth file into
  particles (rest position, mass, retail's inverse mass rule) and links (`Link::Pair`, `Link::Driver`). A file whose
  sections do not add up, whose link names a missing particle or has an unknown kind is refused. The other sections
  are skipped, as retail does.
- `crates/skate-core/src/cloth.rs`: the step itself, engine-independent: the 30-frame dt average, the Verlet
  integration with gravity and wind, the distance links (compress by the slack, never stretch) and the driver links,
  `iterations` times. Every retail value is a `ClothParams` default a mod can override.
- `crates/skate-game/src/cloth_runtime.rs` (`ClothPlugin`): a skinned mesh that names a cloth file (`extras.ropa`) or whose `extras.rx2` model maps to one
  through the customization set's `catalog.json` gets a `ClothPart` (at most `max_per_character`, retail: 4).
  Each frame after the transforms: particle i's target is the first vertex with `_ROPA_PARTICLE` i, skinned with
  the mesh's own weights (position, and the skinned normal as V); `Cloth::step` runs; every cloth vertex gets its
  particle's position mapped back through the inverse of its blended skin matrix, so the GPU skinning lands it there.
  A driver with min = max = 0 pins its particle. `ClothSettings` (resource) holds `enabled` and the `ClothParams`;
  `SKATE_CLOTH=0` starts with cloth off, and turning it off puts every garment back at rest. Normals are not
  recomputed. Local only, never networked.
- Export: `rx2_skeleton.py` keeps POSITION's 4th short as `position_w`; `character_glb.py` writes it as a u32
  `_ROPA_PARTICLE` vertex attribute (when every value is >= 0) and each primitive's source model in
  `extras.rx2`. The game registers `_ROPA_PARTICLE` with its glTF loader (`skate_world::ATTRIBUTE_ROPA_PARTICLE`).
  Changes the character, living world and customizer setup groups: the next Refresh Game Files rebuilds them. For create-a-skater parts the
  map from a part's model to its cloth file already ships: the customization set's `catalog.json` keeps, per LOD,
  `model_id` (the arenaid, the `.rx2` name that `extras.rx2` carries) and `arena_asset_id` (the XML id, the
  `.r2b` name). Marquee skaters' recipes carry both ids per LOD (`arenaid`, `id`): `native_roster.py` passes them
  as the recipe's `cloth_files` and `character_glb.py` writes the cloth file's id as `extras.ropa`, which the game
  takes before the catalog (a mod's model can name its cloth file the same way).

### Uploads

The cloth writes a private copy of the garment's mesh every frame. Bevy removes a changed mesh from the render world
and puts it back within the frame's upload budget (32 MB, `SKATE_RENDER_UPLOAD_MB`); when a loading map has used the
budget up, the garment would be missing for a frame. The garments also carry the live body shape morphs, and a morphed
mesh without its bind group made Bevy drop the rest of the render phase. Seen once per start (six
`MeshBindGroups resource wasn't set` errors in one frame, gone with `SKATE_CLOTH=0`). Now the cloth keeps its last
shape while the budget is full, and such a mesh skips only its own draw (`vendor/README.md`). The fix is not yet run
in game.

### Mods

`sdk.world.set_tuning("cloth", patch)` (capability `cloth` 1; `ClothPatch` in `crates/skate-mods/src/world_tuning.rs`)
puts a mod's values over `ClothSettings::default()`; `nil` or the mod stopping drops them. Unset fields keep the default,
the first mod to set a field wins, and an unknown field or a value out of range refuses the whole patch.
`sdk.world.tuning(key, "cloth")` reads the values in use.

| Field | Default | Range |
|---|---|---|
| `enabled` | true (`SKATE_CLOTH=0`: false) | |
| `max_per_character` | 4 | 0..16; counts for meshes that appear afterward, a garment that already has cloth keeps it |
| `gravity` | -2.0 | -100..100 |
| `slack` | 0.057 | 0..10 |
| `iterations` | 1 | 1..16 |
| `squash_y`, `squash_n` | 0.375, 1.5 | 0.01..100 |
| `driver_keep` | 1.0 | 0..1 (0: driven particles sit on the rigid garment) |
| `dt_frames` | 30 | 1..240 |
| `wind_phase`, `wind_frequency` | {0, 0, 0} | each -1000..1000 |
| `wind_amplitude` | {0, 0, 0} | each -1..1, meters per frame |
| `wind_axes` | {false, false, false} | |

The ranges are ours.

## Verification

- Mods: `cargo test -p skate-mods world_tuning` (ranges, unknown fields) and
  `cargo test -p skate-game --bin skate3rust -- modding::world_tuning::` (set, merge, read, disable).
- Refresh Game Files (2026-12-30): every character file in the customization sets carries `_ROPA_PARTICLE`
  (first 400 checked), and all 41 marquee characters name their cloth files in `extras.ropa`.
- `cargo test -p skate-game --bin skate3rust -- cloth_runtime::`: the catalog map, a named cloth file winning over
  the catalog, the skin matrix blend, and zero-leash drivers pinning their particles.
- `cargo test -p skate-data --lib -- --include-ignored ropa2::` with `SKATE3_ASSET_ROOT`: a synthetic file, refused
  broken files, and every installed file (141 files, 301,439 pair links within 1e-4 of their rest distance, 64,247
  pinned).
- `cargo test -p skate-core --lib -- cloth::`: free fall (Verlet keeps the velocity), pinned and vertex-less
  particles stay, the slack band, a pinned pair settles at its rest length, wind on switched axes only, the driver's
  squashed leash (b1213's worked example), the target plane, and pinned / zero-leash particles on their targets.

## Open questions

The simulation runs on the garment without its body shape morphs (`fat`, `thin`); the shader adds them afterward.
How retail combines the two is not read yet.

NOT RETAIL YET: V as the skinned normal and the pinned rule (zero-length driver) are ours until read in retail. Still to read in the retail code: what the target's direction V is (the
skinned normal?) and which way it points, the driver iteration count (job slot +8), the pass order within an
iteration, the look-slot value 82782AE8 feeds +0x1B4, the dt ring's starting content, and which characters get cloth (the part flag; peds not checked). Not seen in game yet.
