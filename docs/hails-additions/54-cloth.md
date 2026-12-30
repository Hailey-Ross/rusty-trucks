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

Research b1209 (`.local/research/b1209-ropa-drivers.md`; main checked the items marked so).

- Driver targets [code, checked]: each cloth slot has a skinning job whose output stream is the buffer held at
  effect +0x1C0, stride 32 (82783128). Driver i is garment vertex i skinned with the mesh's own bone weights, so a
  particle is pulled toward where the rigid garment would be. The `.r2b` carries no bone data.
- Solver values, set every frame by 82817930 [code + data, checked]: +0x90 = 3.0, +0x94 = 0.01, +0x98 = 1.0,
  +0x9C = 2.0 (gravity is -2.0 on y; the file's `gforce -9.8` is unused), +0xA0 = 0.3075, +0xA4 (slack) = 0.057,
  +0xA8 = 0.375, +0xAC = 1.5, +0xB0 = 1 (iterations). Pinned particles get w = -1.0; minimum time step 1e-5.
- From the agent, not checked by main: the write-back (82818548) moves each render vertex to its mapped particle
  through a u16 map at +0x1AC, then 82783038 copies it into the vertex buffer; wind is a sine over a global clock with
  amplitudes from 8-point curves of skater speed in a per-character block; one integrate and one solve per frame on a
  dt averaged over 30 frames; the per-part flag bit in 82781DE0.

### One frame (research b1210, main checked the offsets each function reads)

- dt: a 30-frame running average (ring at effect +0x00..+0x74); on reset the previous dt takes it.
- Integrate (828180F8), only particles with prev.w > 0 that have a render vertex: n = P + (P - Q) * dt / prevDt +
  gravity * dt^2, Q = P; then wind: each axis gets amplitude * sin(frequency * other axis + phase * t) when its
  byte at +0xF0..+0xF2 is set (t a global clock). No damping term.
- Distance links (8281AE28): a pair may compress by the slack 0.057 below its rest length but not stretch past it;
  the correction is split by inverse mass, skipped for pinned ends and for pairs closer than 1e-5.
- Driver links (8281B8E8): an ellipsoid leash toward the skinned target (factors 0.375 and 1.5), then a blend;
  read in outline only.
- Write-back (82818548): each render vertex takes its particle's position. The garment mesh carries the particle
  index in a vertex attribute's w (827829B8 builds the map; it fails when a particle has no vertex).

## Change

- `crates/skate-data/src/ropa2.rs`: `Ropa2::parse` / `Ropa2::load(asset_root, model_id)` read a cloth file into
  particles (rest position, mass, retail's inverse mass rule) and links (`Link::Pair`, `Link::Driver`). A file whose
  sections do not add up, whose link names a missing particle or has an unknown kind is refused. The other sections
  are skipped, as retail does.
- Nothing simulates cloth yet.

## Verification

- `cargo test -p skate-data --lib -- --include-ignored ropa2::` with `SKATE3_ASSET_ROOT`: a synthetic file, refused
  broken files, and every installed file (141 files, 301,439 pair links within 1e-4 of their rest distance, 64,247
  pinned).

## Open questions

NOT RETAIL YET: no cloth runs. Still to read in the retail code: the driver pass's register roles (8281B8E8, its
target's second vector and +0x1B4 / +0x1B8), which characters get cloth (the part flag; peds not checked), and whether
our garment mesh export keeps the vertex attribute that carries the particle index. Then a bone-driven cloth system that keeps the
part-to-file map, gravity, stiffness, iterations, the 4-effect cap and wind data-driven and mod-overridable, with a
global on / off. Cloth is cosmetic: it runs locally and is never sent over the network.
