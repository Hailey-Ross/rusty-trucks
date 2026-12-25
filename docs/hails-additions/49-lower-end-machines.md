# 49. Lower-end machines: frame time, threads, texture storage

Goal: the game runs well on lower-end machines, Steam Deck first, phones and Switch later, without changing what is
drawn or how it plays. This doc collects the measurements and findings of 2026-12-24 and the plan they lead to. The
working research notes (local, not tracked) are named per section.

## Contents
- [Frame-time baseline](#frame-time-baseline)
- [Thread pools sized to the usable CPUs](#thread-pools-sized-to-the-usable-cpus)
- [Upload burst at start-up](#upload-burst-at-start-up)
- [Launcher](#launcher)
- [How retail stores and finds assets](#how-retail-stores-and-finds-assets)
- [Textures today](#textures-today)
- [Texture decode and the Xbox 360](#texture-decode-and-the-xbox-360)
- [Native DXT texture classes](#native-dxt-texture-classes)
- [World pages built at setup](#world-pages-built-at-setup)
- [Modern techniques: what fits our stack](#modern-techniques-what-fits-our-stack)
- [Decisions](#decisions)
- [Plan](#plan)
- [Open questions](#open-questions)

## Frame-time baseline

Suite: `tools/dev-bench/perf-suite.ps1` (game) and `tools/dev-bench/launcher-perf.ps1` (launcher, on hails-additions).
Research note b1130.

Method:
- Game defaults: each run writes `{}` as the install's `graphics.json` (every field defaults, `graphics_menu.rs:40`,
  `:80-103`, `:709`), checks the `GRAPHICS_SETTINGS` line, then restores the settings folder and hash-checks it (24
  files, identical after every run). The game reads settings from the real install because `--assets` is
  canonicalized (`config.rs:110-113`), so a work folder's settings are never read. `traceall-gpu-bench.ps1` and
  `water-look-bench.ps1` have the same flaw: their numbers used the user's own settings.
- 40 s runs, stats from frame 15 s on, offscreen window, `--verify` capture checked for a real frame.
- Shapes: full = the whole desktop (Intel i7-14700KF, 8 P-cores + 12 E-cores, 28 threads); low = process affinity
  0xFF (8 logical CPUs). In the low shape Bevy still sized its pools for 28 threads (`available_parallelism` = 28 under
  `start /affinity FF`, measured), so it overstated what a real 8-thread machine sees (fixed below).
- Runs were BelowNormal priority and unfocused. Windows lowers the QoS level of such threads, which on a hybrid CPU can
  move them to E-cores (Microsoft "Quality of Service" docs); the size of that effect on a desktop on AC power is not
  measured.
- Exe: `.local/wt-challenges/bin/skate3rust.exe` built 2026-12-24 14:41.

| Run | median ms | p90 | p99 | 1% low fps | worst ms | hitches |
|---|---|---|---|---|---|---|
| DownTown full 1 | 3.83 | 7.77 | 9.33 | 91 | 23.1 | 26 |
| DownTown full 2 | 3.60 | 7.14 | 8.51 | 110 | 11.5 | 13 |
| DownTown low 1 | 5.47 | 9.65 | 14.10 | 28 | 193.3 | 33 |
| DownTown low 2 | 4.10 | 7.86 | 38.19 | 17 | 228.6 | 94 |
| University full 1 | 3.35 | 5.74 | 7.11 | 128 | 13.7 | 12 |
| University full 2 | 3.17 | 5.63 | 7.04 | 131 | 14.2 | 10 |
| University low 1 | 3.96 | 6.88 | 38.80 | 16 | 384.1 | 116 |
| University low 2 | 4.01 | 6.42 | 38.49 | 17 | 276.8 | 124 |

Findings:
- The GPU is not the limit on the desktop: the main opaque pass is 0.67 ms (DownTown) / 0.51 ms (University), the
  light shadow cascades about 0.26 ms.
- The low shape's tail: the hitches of 20 ms and more are `post_render` frames whose render prepare takes 27-41 ms on
  average (worst seen: 101.8 ms of a 104.2 ms frame); the fixed step stays under 5 ms, no new pipelines. The full shape
  has no hitch of 20 ms or more. Why prepare stalls is not proven; the oversized pools are the first suspect (next
  section).
- Per system (SYSTEM_TIMING, DownTown): `run_main` 4.27 ms per frame, `render_system` 2.07, fixed schedule 1.13,
  command buffer generation 0.57, `npc_sim` 0.24, `advance_peds` 0.24, `physics::advance` 0.23,
  `propagate_parent_transforms` 0.21 (spikes to 3.5).
- The fixed physics step costs about 3.6 ms per 60 Hz step and runs on one thread by default (`graphics_menu.rs:72-77`;
  the option only switches Bevy's scheduler, `app.rs:28-34`, `:186-190`).
- Start-up: frame 1 takes 509-808 ms; in one low run frame 2 took 580 ms while moving 438 MB of images to the render
  world.
- Not measured yet: Industrial, DownTownSkatePark, a low-shape trace-all split of render prepare, a run at normal
  priority.

## Thread pools sized to the usable CPUs

- Bevy sizes its task pools from `std::thread::available_parallelism` (bevy_app 0.18.1 `task_pool_plugin.rs:161`):
  IO 25% (max 4), async compute 25% (max 4), compute the rest. On Windows that count ignores the process affinity mask,
  so a process limited to 8 CPUs ran 28 pool threads plus the main and render threads.
- Change (uncommitted, `crates/skate-game/src/cpu_threads.rs`, used in `app.rs`): the pools are sized to the CPUs in
  the process affinity mask (`GetProcessAffinityMask`); `SKATE_POOL_THREADS=<n>` overrides it; the start-up log prints
  `TASK_POOLS threads=<n> logical=<m>`. On the full desktop the count stays 28 with the same split, so nothing changes
  there. Linux's `available_parallelism` already honors the affinity mask and cgroup limits.
- Gameplay is unaffected by the pool size: the fixed schedules run single-threaded, and `npc_sim` merges its parallel
  results in NPC id order (`npc_sim.rs:859-884`).
- Verification (2026-12-24 21:30, exe built 21:06, game defaults, same suite and shape; every run logged
  `TASK_POOLS threads=8 logical=28`; settings identical after, 24 files hashed):

| Run | median ms | p90 | p99 | 1% low fps | worst ms | hitches | before: p99 / 1% low / worst |
|---|---|---|---|---|---|---|---|
| DownTown low 1 | 3.57 | 6.48 | 8.46 | 83 | 40.1 | 43 | 14.10 / 28 / 193.3 |
| DownTown low 2 | 3.52 | 6.58 | 8.79 | 78 | 38.8 | 65 | 38.19 / 17 / 228.6 |
| University low 1 | 3.43 | 5.47 | 7.69 | 83 | 41.1 | 60 | 38.80 / 16 / 384.1 |
| University low 2 | 3.45 | 5.81 | 7.65 | 96 | 39.1 | 32 | 38.49 / 17 / 276.8 |

  On 8 CPUs the p99 drops from about 38 ms to about 8 ms, the 1% low rises from 16-28 fps to 78-96 fps and the worst
  frame from 193-384 ms to about 40 ms; the median also improves (3.96-5.47 to 3.43-3.57 ms). The oversized pools
  caused most of the stalls in this test shape. Scope: on a real 8-thread PC `available_parallelism` already returns 8,
  so the earlier low-shape table overstated what such a PC sees; the fix helps when Windows limits the process to fewer
  CPUs than the PC has (an affinity mask set by the player, a tool or a job object), and it makes the low shape a fair
  stand-in for an 8-thread machine. The low shape is now close to the full desktop (p99 7.0-9.3 ms, 1% low 91-131 fps).
  Remaining: worst frames of about 40 ms and 32-65 hitches per run, not split yet.
- Next, from b1138: pin or prioritize the main and render threads on hybrid CPUs. Every pool thread can be set up in
  `TaskPoolOptions::on_thread_spawn` (`task_pool_plugin.rs:52-57`); the render thread is a plain `std::thread::spawn`
  (bevy_render `pipelined_rendering.rs:149`) and needs its own one-shot setup. The `windows` 0.58 dependency already
  has `SetThreadInformation` (ThreadPowerThrottling), `SetThreadPriority` and `SetThreadSelectedCpuSets` with the
  features we enable. The Steam Deck has no P / E split, so only the pool size matters there.

## Upload burst at start-up

- `RenderAssetBytesPerFrame` is set (32 MB by default, `map_transition.rs:121-122`), but Bevy always prepares at least
  one whole asset per frame whatever its size (bevy_render `render_asset.rs:370-379`).
- Our layer-by-layer writer only takes RGBA8 2D arrays with two or more layers (`layered_upload.rs:44-48`).
- So one large image can still go to the GPU in a single frame. Which image the 438 MB start-up frame held is not
  checked (the frame log's `image_kb` counts bytes moved to the render world, not GPU writes). Next: log every
  over-budget image the writer passes over.

## Launcher

- The launcher redraws its whole camcorder panel 10 times a second, also when idle (`ui.rs:1479`). Its CPU cost is not
  measured yet.
- Closing plays the power-off animation first and closes only after `OFF_TIME` (`ui.rs:1505-1518`). In both test runs
  a `CloseMainWindow` did not close the launcher within 15 s (force-closed). The cause is not checked; it may affect
  players closing it from the taskbar.
- `Start-Process -WindowStyle Minimized` did not give a minimized window, so the launcher run stopped before measuring.

## How retail stores and finds assets

Research note b1133.
- Retail streams the world in 100 m cells (`c{Sim,Pres,Tex}_x_z_high.xsf`) with tables keyed by 64-bit asset ids and
  the `data/stream/*.xml` lists; sound banks, state graphs and speech are found by name hash.
- We load whole maps, all 480 create-a-skater part models are queued at start-up (`customiser_parts.rs:640-660`), and
  the 20,978 speech lines are loose files.
- Plan: one packed archive format with an index keyed by the retail ids, loose mod files still overriding entries (the
  way the audio banks already work).

## Textures today

Research notes b1134, b1137.
- The disc's textures are DXT1, DXT5, B5G6R5 and A8R8G8B8 only (census of 23,394 textures). Maps are 83-100% DXT1 by
  texel count.
- Setup decodes every texture to RGBA8 and keeps only the base level (`tools/vendor/utt/rx2_parser.py:262-264`); the
  disc's own mips are dropped. Every map load then rebuilds the mip chains with a box filter (`retail_render.rs`
  `mip_chain`).
- The world material table resizes every texture into one of 8 page sizes (the most common ones) so the shader can
  bind 8 texture arrays (`retail_material_bindings.wgsl:41-58`). On University 397 page textures are shrunk into a
  smaller page (for example 64x64 into 16x16) and 79 are enlarged; DownTown 599 / 75, Industrial 413 / 55.
- 669 / 965 / 575 of the B5G6R5 / A8R8G8B8 page textures on University / DownTown / Industrial are stored in the
  `.skate` at 4x to 8x their size on the disc (for example 64x64 stored as 256x256). The export code that enlarges
  them is not found yet.

## Texture decode and the Xbox 360

Research note b1135.
- Our decoder (the code that runs is `tools/vendor/utt/rx2_fast.py:41-63`) expands the 565 endpoint colors by
  truncation (`v*255//31`), blends with `(2a+b+1)//3`, uses a floor half in DXT1's 3-color mode and floors DXT5 alpha.
  Its comment says it was matched to Noesis, a PC tool.
- The Direct3D 11.3 spec requires bit-replicated endpoints; truncation is 1 lower on 15 of 32 five-bit and 30 of 64
  six-bit values.
- No public source documents how the Xbox 360 GPU (Xenos) decodes DXT: not Xenia, rexglue (both pass the blocks to the
  host GPU), AMD's R5xx / R6xx register guides (the R5xx guide lists the DXT formats as "Reserved"), the Adreno a2xx
  register database, nor any forum found. The only developer statement is Crytek's SIGGRAPH 2010 CryEngine 3 talk: the
  360 interpolates 3Dc (DXN) values at 16-bit precision.
- Only a point-sampled readback on real 360 hardware would settle it; the user has none.
- Format byte 0x7C (`rx2_parser.py:69`, decoded as "DXT1 normal") is Xenos CTX1 by its low 6 bits; no texture on this
  disc uses it.
- Decision: keep today's decode for now; switch to bit-replicated endpoints together with the native DXT pass-through
  step, where GPU decoding and our reference must agree.

## Native DXT texture classes

Research note b1137. Grouping each map's page textures by their real (width, height, format, disc mip count):

| Map | Page textures | Classes | DXT classes | B5G6R5 / A8R8G8B8 classes | Today (MiB) | Native (MiB, arithmetic) |
|---|---|---|---|---|---|---|
| University | 2,014 | 59 | 21 | 34 | 948.7 | 79.6 |
| DownTown | 2,758 | 55 | 14 | 37 | 1207.7 | 108.6 |
| Industrial | 1,600 | 53 | 20 | 29 | 635.8 | 62.7 |
| DownTownSkatePark | 150 | 21 | 11 | 7 | 117.7 | 15.4 |

- Native = the DXT blocks as on the disc, the uncompressed formats at 4 bytes per texel, full mip chains, cubes not
  counted. All DXT classes are multiples of 4 (a wgpu requirement for BC textures).
- 21 to 59 arrays do not fit today's 8 bindings or the 16-sampled-texture floor. Recommended: one binding array of
  per-class arrays where the device has `TEXTURE_BINDING_ARRAY`, the non-uniform indexing feature and
  `TEXTURE_COMPRESSION_BC`; today's 8-class path stays as the fallback (and is what `WGPU_SETTINGS_PRIO=compatibility`
  gets). On Vulkan wgpu enables binding arrays only with full descriptor indexing (wgpu-hal 27.0.4
  `vulkan/adapter.rs:695-711`). The Steam Deck's and MoltenVK's limits are not checked: one start-up log line of the
  adapter's features and limits settles it.

## World pages built at setup

See doc 25, [World texture pages built at setup](25-perf-diagnostics.md#world-texture-pages-built-at-setup-2026-12-24):
the page images built by setup are byte-identical to the load-time build (tested on 4 maps). As RGBA8 the files are as
large as the pages, so setup does not write them; the format is the container for compressed pages.

## Modern techniques: what fits our stack

Research note b1138. Ranked by gain on the low shape for the build cost:
1. Pools sized to the usable CPUs, main and render threads favored (above).
2. Close the upload hole (above).
3. Compressed world textures (native DXT classes, or BC7 pages as decided in b1134): about 90% less texture memory.
4. More per-actor fixed-step work in parallel with a fixed merge order, as `npc_sim` already does. Rapier's `parallel`
   feature is off (no rayon in `Cargo.lock`).
5. Memory-mapped packed files instead of `read_exact` into a Vec (`map_pages.rs`), saving one full copy at load.

Available in our stack: TaskPoolOptions and its thread hooks, the Windows QoS and priority calls, the per-frame upload
budget, Bevy's GPU preprocessing (our world material is a Bevy Material), binding arrays on DX12 / Vulkan / Metal,
zstd (already used by skate-data), Bevy's experimental occlusion culling (needs a depth prepass; Bevy warns it can
rarely hide visible meshes; not used).

Not available or not worth it now: sparse / virtual texturing (no wgpu 27 feature), GPU decompression such as GDeflate
(not in wgpu), meshlets (need 64-bit texture atomics and carry a large base cost for small geometry, bevy_pbr
`meshlet/mod.rs:103`, `:134-141`), large pages (need SeLockMemoryPrivilege). mimalloc is a cheap A/B with no published
Bevy number. Peds, NPCs, vehicles and the player carry `NoFrustumCulling` (`animation.rs`, `living_world/*`), so they
are drawn even off screen.

## Decisions

The user, 2026-12-24:
- Compressed textures should match retail; BC7 first for the map pages; the quality budget: mean PSNR at least 45 dB
  per map, no texture under 40 dB, 99.9th percentile error at most 8/255, at most 0.1% of texels crossing the alpha
  cutoff, normals under 1 degree mean / 5 maximum; anything outside falls back to uncompressed.
- Packed archives replace loose files in place; the map fingerprint may change once; Steam Deck first, phones and Switch
  later.
- Store and read textures the way the Xbox did (compressed, no decode or resize), using what newer hardware offers.

## Plan

1. Measure the pool change (low shape) and a trace-all split of render prepare; a normal-priority run.
2. Log and close the upload hole.
3. Log the adapter features and limits at start-up on Windows, the Steam Deck and macOS.
4. Native DXT export: keep the disc blocks and mips per texture; a binding-array world shader with today's path as the
   fallback; bit-replicated endpoints for the RGBA8 fallback decode.
5. Packed archives for speech and UI; character models on demand; cell streaming.

## Open questions

- What the remaining 40 ms worst frames on 8 CPUs are (a trace-all split).
- Which image is the 438 MB start-up upload.
- Where the export enlarges B5G6R5 / A8R8G8B8 textures.
- The Steam Deck's and MoltenVK's binding-array support and limits.
- The DXT packed mip tails (untiling per level): 129 of 150 DownTownSkatePark textures have `packed_mips` set.
- Whether Skate 3 fetches some textures with the 360's gamma conversion (piecewise-linear degamma), which could move
  colors more than the DXT rounding.
- Why the launcher does not close within 15 s on `CloseMainWindow`.
