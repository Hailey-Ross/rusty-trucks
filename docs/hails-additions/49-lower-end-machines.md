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
- [Native DXT export, step 1](#native-dxt-export-step-1-2026-12-25-b1141)
- [Native pages, steps 1-2](#native-pages-steps-1-2)
- [Page array safety](#page-array-safety)
- [Native pages, step 3](#native-pages-step-3)
- [Native store (setup)](#native-store-setup)
- [Native pages, step 5 (engine)](#native-pages-step-5-engine)
- [Packed small textures](#packed-small-textures)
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
- Not measured yet: Industrial, DownTownSkatePark. The low-shape trace-all split and a normal-priority rerun are under
  [Thread pools sized to the usable CPUs](#thread-pools-sized-to-the-usable-cpus).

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
  Remaining: worst frames of about 40 ms and 32-65 hitches per run.
- Recheck (2026-12-29, world/challenges with the 2026-12-25..29 work: ped fingers and faces, rumble sources, languages;
  same suite, low shape, game defaults, BelowNormal; settings identical after, 24 files hashed):

| Run | median ms | p90 | p99 | 1% low fps | worst ms | hitches |
|---|---|---|---|---|---|---|
| DownTown low 1 | 4.10 | 6.84 | 8.14 | 96 | 38.2 | 9 |
| DownTown low 2 | 4.27 | 6.66 | 8.08 | 92 | 38.7 | 9 |
| University low 1 | 5.60 | 7.67 | 9.31 | 81 | 37.9 | 13 |
| University low 2 | 4.14 | 6.45 | 7.83 | 80 | 39.1 | 12 |

  Against 2026-12-24 the median is 0.6 to 2.2 ms higher (main thread 3.3-4.5 ms), p99 and worst about the same, hitches
  9-13 instead of 32-65. Open: which change raised the median (not measured; a per-system split with trace-all is the
  next step). University low 1 against low 2 (5.60 / 4.14) shows the run-to-run spread on this shape.
- Split of those frames (2026-12-25, trace-all on 8 CPUs, DownTown and University, game defaults, BelowNormal priority
  as all suite runs; `perf-suite.ps1 -Repeats 0 -GpuPass -GpuShape low`):

  | Map | median ms | p99 | 1% low fps | worst ms | hitches |
  |---|---|---|---|---|---|
  | DownTown | 3.85 | 8.56 | 85 | 51.3 | 11 |
  | University | 4.65 | 8.96 | 102 | 16.5 (steady) | 4 |

  - The steady 25-51 ms frames are on the main thread (`main_ms` 28-51, render wait under 1.1 ms). The time does not
    belong to one system: in each such window a different, normally sub-millisecond Bevy system has the 25-33 ms worst
    time (`check_visibility`, `sync_simple_transforms`, `reset_view_visibility`, `propagate_parent_transforms`,
    `prepare_uinodes`), and one frame put 48.7 ms in the animation stage. That pattern fits the thread being off the CPU
    (preempted) rather than doing work.
  - Normal-priority rerun (same suite settings, the run printed `priority: Normal`): DownTown median 4.02 ms, p99 8.27,
    1% low 106 fps, worst 27.6 ms, 6 hitches; University 3.65 / 7.22 / 100 fps / 37.9 ms / 8 hitches. The 25-38 ms
    main-thread frames stay, so the process priority is not their cause. The low mask `0xFF` is the first 8 logical
    CPUs, which on this i7-14700KF are performance-core threads, so efficiency cores were not in play either.
  - In the 2 s timing windows the slow systems on different threads report the same length: University window 11 has
    `command_buffer_generation_tasks` 31.93 ms and `check_visibility` 31.94 ms; window 29 has
    `command_buffer_generation_tasks` 32.66 ms, `check_entities_needing_specialization<ColorMaterial>` 32.58 ms and
    `calculate_bounds` 32.24 ms. Several threads stopping for the same time fits a pause of the whole process (or a lock
    they all wait on) more than slow work in any one system; not checked.
  - WPR recording (2026-12-25, `wpr -start CPU`, one DownTown 8-CPU suite run: median 4.97 ms, worst 25.4 ms, 5 hitches;
    the 41.7 ms frame 1692 and 39 ms frame 647 examined with `xperf -a cswitch` and `-a dumper`):
    - Windows' audio engine (`audiodg.exe`) had four threads running nonstop (about 178 ms each in a 180 ms window),
      but 180 of their 181 switch-ins were on CPUs 11 and 16-27, outside the game's mask `0xFF`; not the cause.
    - No game thread was off the CPU for more than 8 ms against its will around the slow frame: every longer gap was
      a voluntary wait (`UserRequest`, `WrAlertByThreadId`, `Executive`), none over 18 ms.
    - The game ran on CPUs 1, 3, 5 and 6 (about 70% busy each); 2, 4 and 7 stayed over 90% idle (Windows keeps one
      thread per core when it can).
    - Sampled CPU time by module in a 55 ms window around frame 1692 matches a calm window of the same run (Bevy
      52.6 / 47.0 ms, kernel 33.5 / 31.9, ntdll 27.5 / 37.3, game 26.1 / 25.7). The window was placed from the first
      stderr timestamp, which is not an exact match to the trace clock (process start to first log line is not
      known), so it may miss the frame. An exact anchor needs the frame log to carry the same clock as the trace
      (QueryPerformanceCounter), then a second recording.
  - University, frames 71 and 171 (the first second after the game is shown): 454 ms in the fixed step, put on
    `trigger_volumes::update` (418 ms), and 198 ms in `npc_sim::simulate` (190 ms). University has 0 trigger volumes,
    so the 418 ms is not that system's own work; it overlaps the first DMO fill (19 spawned, 460 culled) and the
    background asset check (123 ms). The full-shape runs of the same map have no frame over 13.1 ms. Not checked further.
  - Start-up frame 2 (DownTown, 534 ms): the main thread took 44.8 ms and waited 489 ms on the render thread, whose
    prepare step took 454 ms while 776 meshes (219 MB) and 438 MB of images were handed over and 41 pipelines were
    queued (24 finished). The 32 MB upload budget is set (`map_render.rs:369-375`).
  - Chrome trace of the same start-up (`perf-suite.ps1 -TraceSeconds 8`, 8 CPUs; tracing slows every span, so the
    shares count, not the totals): the render frame took 235.6 ms, of which `allocate_and_free_meshes` took 155.9 ms;
    extraction on the main thread before it took 86.1 ms for images and 69.6 ms for meshes; the image uploads ran in the
    next frame (`prepare_assets<GpuImage>` 59.5 ms), so the budget does spread them. Bevy's mesh allocator puts every
    extracted mesh into its buffers in one frame with no budget (`bevy_render-0.18.1/src/mesh/allocator.rs`: no
    `RenderAssetBytesPerFrameLimiter` use), so the 776 map meshes (219 MB) are copied at once. The frame falls inside
    the start-up loading screen (`STARTUP_STEP game shown` comes about 1.4 s later), so it shows as a held loading
    animation, not a hitch in play. A fix would hand the map meshes to the render world in batches; not started.
- Next, from b1138: pin or prioritize the main and render threads on hybrid CPUs. Every pool thread can be set up in
  `TaskPoolOptions::on_thread_spawn` (`task_pool_plugin.rs:52-57`); the render thread is a plain `std::thread::spawn`
  (bevy_render `pipelined_rendering.rs:149`) and needs its own one-shot setup. The `windows` 0.58 dependency already
  has `SetThreadInformation` (ThreadPowerThrottling), `SetThreadPriority` and `SetThreadSelectedCpuSets` with the
  features we enable. The Steam Deck has no P / E split, so only the pool size matters there.

## Upload burst at start-up

- `RenderAssetBytesPerFrame` is set (32 MB by default, `map_transition.rs:121-122`), but Bevy always prepares at least
  one whole asset per frame whatever its size (bevy_render `render_asset.rs:370-379`).
- Our layer-by-layer writer only takes RGBA8 2D arrays with two or more layers (`layered_upload.rs:44-48`).
- So one large image could still go to the GPU in a single frame. Checked 2026-12-25 with a start-up log
  (`UPLOAD_WHOLE`, `layered_upload.rs`: every image added with more data than the budget): on DownTown and
  University (full desktop, game defaults) no such image was added, so no single texture goes up whole.
- The 438 MB is not a GPU upload: `image_kb` sums the images Bevy extracted to the render world that frame
  (`render_split.rs:71`, `ExtractedAssets<GpuImage>`), before the budget is applied at prepare time. Extraction
  moves an image's data when it is only used by the render world and clones it otherwise
  (bevy_render `render_asset.rs:302-318`). Whether that copy is what made frame 2 take 580 ms is not checked; a
  trace of that frame would show it.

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
  `.skate` at 4x to 8x their size, but nothing enlarges them (research b1139, measured on DownTown): each of these
  ids is on the disc twice, a small B5G6R5 / A8R8G8B8 copy in the district's `Pres` stream (1/8 the width and height)
  and a full-size copy, mostly DXT1 / DXT5, in its `Tex` stream. The export keeps the larger copy
  (vendored `prepare_hawaiian_dream.py:542-557`; the smaller goes to `variants`, which `map_writer.py` never writes)
  and stores it as RGBA8 with one level (`map_writer.py:33`). The census matched these ids to the `Pres` copy. On
  DownTown 985 of 2,792 ids have two sizes (860 B5G6R5 / DXT1, 93 A8R8G8B8 / DXT5 pairs); their `Tex` copies take
  66.4 MB with full mip chains, against 11.0 MB for the `Pres` copies; the first census used the
  `Pres` copies (corrected below, b1140). How retail uses the small `Pres` copies (far detail or
  streaming fallback) is not checked; they could serve as a low-memory tier.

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

Research notes b1137 and b1140 (corrected). Grouping each map's page textures by the disc copy the export keeps
(several ids are on the disc twice, a small copy in `Pres` and a full-size one, mostly DXT, in `Tex`; the export
keeps the larger, b1139) by (width, height, format, disc mip count); the first census used the small copy:

| Map | Page textures | Classes (DXT / uncompressed) | Today (MiB) | Native, disc mips (MiB) | Native, full chains (MiB) |
|---|---|---|---|---|---|
| University | 2,014 | 52 (43 / 9) | 948.7 | 119.3 | 134.9 |
| DownTown | 2,758 | 60 (45 / 15) | 1207.7 | 137.8 | 160.4 |
| Industrial | 1,600 | 47 (39 / 8) | 635.8 | 80.1 | 92.4 |
| DownTownSkatePark | 150 | 21 (14 / 7) | 117.7 | 13.4 | 15.4 |

- About 85-87% less than today. Grouping by (width, height, format) only: 56 / 48 / 43 / 18 classes. Check: with the
  small copy instead, the same script gives every b1137 number on all four maps; every page texture matched a disc id
  and the kept copy's size equals the size stored in the `.skate` [measured]. Full chains need generated levels for
  single-level disc textures (DownTown has 1,638 single-level DXT1), so a BC encoder at setup.
- Native = the DXT blocks as on the disc, the uncompressed formats at 4 bytes per texel, full mip chains, cubes not
  counted. All DXT classes are multiples of 4 (a wgpu requirement for BC textures).
- 21 to 59 arrays do not fit today's 8 bindings or the 16-sampled-texture floor. Recommended: one binding array of
  per-class arrays where the device has `TEXTURE_BINDING_ARRAY`, the non-uniform indexing feature and
  `TEXTURE_COMPRESSION_BC`; today's 8-class path stays as the fallback (and is what `WGPU_SETTINGS_PRIO=compatibility`
  gets). On Vulkan wgpu enables binding arrays only with full descriptor indexing (wgpu-hal 27.0.4
  `vulkan/adapter.rs:695-711`). Every start now logs the adapter's `GPU_CAPS` (`app.rs`, `log_gpu_caps`). The
  development desktop (2026-12-25): bc=yes astc=no etc2=no binding_array=yes non_uniform=yes partially_bound=yes,
  1,048,576 binding array elements and sampled textures per stage, 2,048 array layers, 32,768 max 2D size. The Steam
  Deck's and MoltenVK's lines are not checked yet (one start of the game on each).

## World pages built at setup

See doc 25, [World texture pages built at setup](25-perf-diagnostics.md#world-texture-pages-built-at-setup-2026-12-24):
the page images built by setup are byte-identical to the load-time build (tested on 4 maps). As RGBA8 the files are as
large as the pages, so setup does not write them; the format is the container for compressed pages.

## Modern techniques: what fits our stack

Research note b1138. Ranked by gain on the low shape for the build cost:
1. Pools sized to the usable CPUs, main and render threads favored (above).
2. Close the upload hole (above).
3. Compressed world textures (native DXT classes, or BC7 pages as decided in b1134): about 85-87% less texture memory (b1140).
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

## Native DXT export, step 1 (2026-12-25, b1141)

`tools/asset_pipeline/native_textures.py` turns a disc RX2 DXT1 / DXT5 texture into BC1 / BC3 levels the GPU reads
directly: untiled, little-endian, every mip level on the disc, packed mip tails included (addressing after Xenia and the
ReXGlue SDK texture layout code). Not wired into setup or the engine yet. Unit tests: `test_native_textures.py` (6,
synthetic). Checked on all four maps (scripts and results in `.local/research/b1141-native-dxt/`):

| Map | 2D DXT textures | Base pixels identical to today | Mip PSNR vs box downsample, min / median |
|---|---|---|---|
| DownTownSkatePark | 132 | 132 | 17.1 / 41.4 dB |
| University | 1,994 | 1,994 | 12.0 / 39.0 dB |
| Industrial | 1,553 | 1,551 | 12.4 / 38.8 dB |
| DownTown | 2,687 | 2,685 | 7.6 / 39.8 dB |

- The computed end of every chain equals the disc buffer size (6,366 of 6,366); 2,531 textures have a packed tail, none
  has data outside the computed level spots.
- The 2 differing ids (`F45A3FA9AE00D0F3` DXT1, `66047D3E1A7E9F17` DXT5, 16x256, on Industrial and DownTown) keep their
  base inside a packed tail; today's export reads it at the wrong spot and shows the packed small mips with black
  around them, the new module reads one whole image. A parity bug in today's export, fixed once setup uses the module.
- Low PSNR levels: 24 of the lowest were viewed; all show the right picture. The low scores come from DXT5 alpha-tested
  textures (0 / 255 alpha at every level against a gray box filter), authored alpha mips, fine stripes and 1x1 / 2x2
  levels.
- Not done yet: the 14 cube DXT1 textures (skipped), linear / 3D / stacked layouts (none on these maps), DLC parks and
  the DXT3 / ATI2 formats, a GPU upload of the levels, and the order of same-size one-block levels inside a tail (from
  Xenia's GetPackedMipOffset; the disc shows where the levels sit, not which is which).

## Native pages, steps 1-2

Steps 1 and 2 of the binding-array plan (research note b1142): the world material can bind its pages as one binding
array, still with the same 8 RGBA8 pages, so nothing drawn should change yet.

Change:
- `WorldMaterial` (`retail_render.rs`) is `{ shared: WorldShared, pages: [Handle<Image>; 8], class }` with a manual
  `AsBindGroup`. `WorldShared` (derived) holds storage 0..2, cubes 12, park 13, video feed 14 / 15. The fixed path
  takes bindings 3..10 and sampler 11 from a derived `EightPages` struct, so its layout entries and bindings are the
  ones the old derive made (entries sorted by binding).
- `native_pages(&RenderDevice)`, decided once per process: `TEXTURE_BINDING_ARRAY`,
  `SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING` and `TEXTURE_COMPRESSION_BC` on the device,
  `max_binding_array_elements_per_shader_stage >= 128`, and `SKATE_NATIVE_PAGES` not `0`. The log says
  `world pages: binding array` or `world pages: eight fixed bindings`.
- Array path: binding 3 is `binding_array<texture_2d_array<f32>, 128>` (slots past the 8 pages hold Bevy's 1-layer
  fallback array), built in `as_bind_group` through `CreateBindGroupDirectly`. `specialize` adds `WORLD_PAGE_ARRAY` to
  the vertex and fragment stages; the depth prepass goes through the same `specialize` (vendored
  `prepass/mod.rs:357`).
- wgpu rejects a bind group layout with both a binding array and a uniform buffer (wgpu-core 27.0.3
  `binding_model.rs` `validate_binding_arrays`; the first in-game run crashed on it). On the array path the park
  inputs (binding 13) are therefore a read-only storage buffer with the same bytes; the fixed path keeps the uniform.
- Shader (`retail_material_bindings.wgsl`): `#ifdef WORLD_PAGE_ARRAY` bodies in `sample_page`, `sample_page_level`,
  `load_page`, `page_dimensions` index the array at the sampling call and return today's default for a class at or
  past 128 (`ABSENT` included). The `#else` text is the old text.
- Vendored Bevy: the `CreateBindGroupDirectly` branch now frees the material's previous bind group slot
  (`vendor/README.md` "Direct bind group slot reuse").

Tests (`cargo test -p skate-game --release --bin skate3rust --locked`: 1291 passed, 0 failed, 261 ignored):
- `retail_render::page_tests`: the gate decision; the fixed layout equals the old derive's entries and the array
  layout differs only at 3..10 and 13 (on a Vulkan device); both layouts created on a device with the features.
- `retail_shader_tests`: world and depth shaders validate with `WORLD_PAGE_ARRAY` (binding 3 is a 128-element array of
  2D arrays, nothing at 4..10, binding 13 storage); the fallback declarations and page functions equal the stored copy
  `retail_material_bindings_fallback.txt`.

In game (DownTown, `--verify` at 12 s, living world off, fixed exposure, default settings, RTX 4080 SUPER Vulkan;
script `.local/research/b1142-page-path-compare.ps1`, runs fixed A, array, fixed B):
- Free camera: both paths start, draw and pass `GAME_VERIFY_OK` with the log line of their path. Fixed A vs B
  (noise): 372,450 of 1,024,000 pixels differ, 23,861 by 4 or more. Array vs A: 870,751 differ, 388,139 by 4 or more,
  along every geometry edge and on the skater (a sub-pixel camera / pose shift), flat textured areas and sky unchanged.
  Not a usable identity check.
- Fixed camera (dev mod `.local/poc-tests/mods-b1142/b1142-page-cam`: skater teleported behind a pinned camera, the
  mod's `sdk.log` line checked in every run): array vs fixed B identical, 0 of 1,024,000 pixels. Fixed A differs from
  both in 99 pixels, all inside the session timer digits at the top left (run A captured at another timer value);
  0 differing pixels anywhere in the world view.

## Page array safety

Options 1, 2 and 5 of research note b1143: a machine whose GPU claims the binding array features but rejects or
crashes on them still gets a working game.

Decision (`page_path.rs`, `PagePathPlugin::finish`): runs once, after Bevy's `RenderPlugin::finish` has put the render
device and `RenderAdapterInfo` into the main world and before `RenderStartup` creates any material layout or pipeline
(bevy_render 0.18.1 `lib.rs` `finish`, `initialize_render_app`). In order: `SKATE_NATIVE_PAGES=0`, the player's Texture
Path = Compatibility, a crash guard marker naming this GPU and driver, the device features and limit (as before), then
the trial. `native_pages` reads the result; without it (no plugin ran) it falls back to the features and the env var.
Log lines: `world pages: binding array (adapter <name> (<vendor>:<device>), driver <driver> <driver_info>)` or
`world pages: eight fixed bindings (<reason>)`.

1. Trial creation: Validation, Internal and OutOfMemory error scopes pushed on the device, then the real array layout,
   a small render pipeline whose fragment shader indexes `binding_array<texture_2d_array<f32>, 128>` with a per-pixel
   index (`textureDimensions` + `textureSampleLevel`, storage buffer at 13 as on the array path), and one bind group
   with 128 views of a 1x1 placeholder; scopes popped with `now_or_never` (wgpu 27.0.1 pops a ready future on native,
   `backend/wgpu_core.rs` `pop_error_scope`; Bevy does the same for shader modules, `pipeline_cache.rs`). Any error =
   fixed path, reason `trial failed: <first line of each error>`. It does not catch a driver that accepts everything and
   then draws wrong or crashes inside the driver; that is what the crash guard and a future pixel test are for.
2. Crash guard: the child prints `REPORT_PAGES array\t<graphics.json>\t<adapter>\t<driver>` (stderr, unbuffered) with
   the decision, and `REPORT_PAGES ok` plus `world pages: binding array ok (300 frames)` 300 frames after the first
   array bind group was created (`OK_FRAMES`: about 5 s at 60 fps, past the first world draws). The supervisor
   (`crash_report.rs`) keeps these lines out of the report; when the child exits unsuccessfully after `array` and before
   `ok`, it writes `page_array_fallback: {adapter, driver}` into that graphics.json (other fields kept; a file that is
   not a JSON object is left alone) and adds a line to the report. The next start on the same adapter and driver takes
   the fixed path; a driver update tries the array again. Exit code 0 (window close, Refresh Game Files restart) never
   marks. Runs with `SKATE_REPORT_CHILD` set have no supervisor (`crash_report::entry` returns at once), so test runs
   never write a marker; `--check-assets` / `--validate-maps` skip the supervisor too.
5. Player toggle: Graphics > Performance > Texture Path, Automatic / Compatibility (`texture_path` in graphics.json,
   default Automatic, unknown values read as Automatic). The row shows "Automatic (Compatibility after a crash)" while a
   marker is set and the current path and reason in its help text; any change or reset clears the marker; applies at
   the next start. The Skate launcher's settings list has the same row (`tools/skate-launcher/src/settings.rs`); stepping
   it removes the marker too. `SKATE_NATIVE_PAGES=0` still forces the fixed path. `tools/steam-launcher/launcher.ps1`'s
   own settings table was not changed.

Mods: the Lua SDK exposes no graphics settings (`crates/skate-mods/src/api.lua` has scene graphics calls only), so the
decision is not readable by mods yet; it is in the session log and the menu row.

Old files load (both fields have serde defaults); old builds ignore `texture_path` and `page_array_fallback`, but an old
build's Graphics menu save drops them (it writes only the fields it knows).

Tests (`cargo test -p skate-game --release --bin skate3rust --locked`: 1297 passed, 0 failed, 261 ignored;
`cargo test -p skate-launcher --release --locked`: 23 passed, 0 failed):
- `page_path::tests`: the choice from env + toggle + marker + features (marker matches only the same adapter and
  driver); the guard lines (marker only for a failed exit between `array` and `ok`); the marker write keeps other fields
  and leaves a broken file alone; the trial passes with the real layout on a Vulkan device and returns the uniform-at-13
  layout as `Validation Error: In Device::create_bind_group_layout, label = 'page array trial (world)': Bind groups may
  not contain both a binding array and a uniform buffer` instead of panicking, and the device works after it.
- `crash_report::tests::page_guard_lines_mark_a_crash_during_the_array_path`: guard lines stay out of the report, a
  clean exit writes nothing, a failed exit writes the marker and the report line, `ok` disarms it.
- `graphics_menu::tests::texture_path_and_marker_round_trip_and_clear` and the launcher's
  `texture_path_steps_and_clears_the_crash_guard`.

In game (DownTown, `--verify` at 30 s, RTX 4080 SUPER, driver NVIDIA 621.40; script
`.local/research/b1143-page-safety-check.ps1`): default settings logged `world pages: binding array (adapter NVIDIA
GeForce RTX 4080 SUPER (10de:2702), driver NVIDIA 621.40)` and 9.2 s later `world pages: binding array ok (300 frames)`;
Texture Path = Compatibility logged `world pages: eight fixed bindings (Texture Path is set to Compatibility)`. Both
exit 0 with `GAME_VERIFY_OK` and a textured DownTown capture; installation settings hash-identical afterward.
Not run in game: a real crash on the array path (the supervisor path is covered by the unit test above).

### Page array self-test

Option 3 of research note b1143: the only check for a driver that accepts the binding array and then draws wrong
(wgpu issue #10920: RADV, the Steam Deck's driver, returned one element's result for every invocation of a
non-uniform binding-array access that NVIDIA got right).

- When: in `PagePathPlugin::finish`, right after the trial passes, before any map layout or pipeline exists. Every
  start on the array path runs it (no cached verdict); `SKATE_NATIVE_PAGES=0`, Compatibility, a marker or missing
  features skip it with the array path.
- What (`page_path.rs`, `self_test`): five known elements in a 128-slot `binding_array<texture_2d_array<f32>, 128>`
  with the real layout's bindings 3, 11 and 13: RGBA8 2x2 with 3 layers at slot 0, BC1 4x4 with 2 layers at slot 1,
  BC3 8x4 (two blocks, alpha 60 and 200) at slot 37, RGBA8 4x2 at slot 127, and a 1x1 placeholder in every other slot
  (read at slot 64). A 16x8 pass: pixel (x, y) takes case `(x + 3y) % 5` from the storage buffer at 13, so the four
  pixels of every 2x2 quad read four different elements through a non-uniform index. Each pixel writes the
  `textureSampleLevel` color (given layer and texel) to an RGBA8 target and `textureDimensions`, `textureNumLayers` and
  the case to an `Rgba32Uint` target. Both are copied to one buffer, mapped and waited for (`device.poll` with a 5 s
  timeout), all inside the same three error scopes as the trial.
- Compare (`compare`): sizes, layers and case exact; RGBA8 colors exact; BC colors within 2 per channel. The BC colors
  are picked so the 565 decode by bit replication, by truncation and by float rounding all land within 2 (BC1
  (11, 40, 6) = 90, 162, 49; BC3 (3, 12, 10) = 24, 48, 82, alpha 200).
- Pass: `world pages: self-test ok (5 elements, <ms> ms; <ms> ms to the bind group)`, then the usual
  `world pages: binding array (...)`.
- Fail (a wrong pixel, a wgpu error, a map or wait failure): `world pages: eight fixed bindings (self-test failed:
  element <slot> (<format> <w>x<h>x<layers>) at pixel <x>,<y>: expected rgba [...] size ..., got rgba [...] size ...;
  <n> of 128 pixels wrong)`, and the child writes the crash guard's `page_array_fallback` marker for this adapter and
  driver into graphics.json itself, so the next start takes the fixed path without running anything; a driver update
  tries again. The marker's fixed reason now reads `crash guard: an earlier start on this GPU and driver crashed or
  failed the self-test on the binding array path`. The Graphics menu row still says "Compatibility after a crash".
- Not covered: the world shader's own codegen (the test uses its own small shader with the same binding shape), mip
  levels above 0, and RADV / lavapipe / MoltenVK, where it was not run.

Mods: nothing to reach; the result is in the session log and the menu row's help text (the path and its reason).

Tests (`cargo test -p skate-game --release --bin skate3rust --locked`: 1310 passed, 0 failed, 261 ignored):
- `page_path::tests::self_test_comparison_allows_bc_rounding_only_and_names_the_element`: the BC expectations, a pass,
  BC off by 2 passes and by 3 fails naming `element 37 (BC3 8x4x1) at pixel 2,0` and `1 of 128 pixels wrong`, RGBA8
  exact, and every element reporting one element's size (a collapsed index) fails at the first other element.
- `page_path::tests::self_test_passes_on_the_real_gpu` (Vulkan device with the array features, skipped without one):
  passed on the RTX 4080 SUPER in 110.4 ms (a fresh device in the test process).
- `page_path::tests::a_failed_self_test_takes_the_fixed_path_and_writes_the_marker`: one wrong RGBA8 expectation fails
  on the GPU naming `element 127 (RGBA8 4x2x1) at pixel 4,0`, `after_self_test` returns the fixed path with
  `self-test failed: ...`, the marker for that adapter and driver is in the settings file and `choose` then takes the
  fixed path; the next self-test on the same device passes.

In game (DownTown, `--verify` at 30 s, RTX 4080 SUPER, driver NVIDIA 621.40, script
`.local/research/b1143-page-safety-check.ps1` unchanged): Automatic logged
`world pages: self-test ok (5 elements, 16.9 ms; 15.8 ms to the bind group)`, then `world pages: binding array (adapter
NVIDIA GeForce RTX 4080 SUPER (10de:2702), driver NVIDIA 621.40)` and 4.9 s later `world pages: binding array ok (300
frames)`; Compatibility logged `world pages: eight fixed bindings (Texture Path is set to Compatibility)` with no
self-test. Both exit 0 with `GAME_VERIFY_OK` and a textured DownTown capture; installation settings hash-identical
afterward. Almost all of the 16.9 ms is creating the objects (shader, pipeline, textures, bind group); the draw and
readback take about 1 ms.

## Native pages, step 3

Step 3 of research note b1142: on the binding array path every page texture keeps its own size; the eight-binding path
is unchanged.

Change (`retail_render.rs`, `MaterialTable::build` and `Slab`):
- A texture's class is `PageClass { width, height, levels, format }`, a pure function of the texture itself (today
  RGBA8 with the levels `mip_chain` builds), so a texture a mod replaces later joins the class of its new size.
- `plan_classes`: classes by channel uses, most used first; each takes `ceil(textures / layer limit)` arrays while the
  128 slots (`PAGE_SLOTS`) last; a class that does not fit is resampled into the nearest class by area, as before, and
  counted. Layer limit = the device's `max_texture_array_layers` (stored by `PagePathPlugin`), capped at 2,048.
- A slab on the array path opens another page of the same size when one is full (a split) while slots are left, and
  seals only past the slots. `WorldMaterial::pages` holds up to 128 pages there (8 on the fixed path).
- The fixed path keeps the 8 most used sizes, the 2,048-layer seal and its warning. New log lines on both paths:
  `WORLD_PAGE_CLASSES path=<array|fixed> classes=<with a page> of <sizes> ... resampled=<distinct textures>` and
  `WORLD_PAGES slabs=<n> arrays=<non-empty pages> page_mib=<page bytes, all levels>`.
- Page file: no format change. Keys hash the page size, kind, every layer's signature and `retail_render.rs` itself,
  so older files miss. The bake (`--bake-map-pages`, no device) holds the fixed path's pages only; setup does not run
  it.
- Team brand: `texture_layers` records each placement's page, layer and page shape, so a brand swap still finds its
  layer (now at the texture's own size). Mods: no Lua call reaches the page plan; a texture replacement API would feed
  `PageClass::of` with the new texture's shape (b1142 step 7).

Tests (`cargo test -p skate-game --release --bin skate3rust --locked`: 1299 passed, 0 failed, 261 ignored):
- `retail_render::tests::page_classes_take_slots_by_use_split_at_the_layer_limit_and_count_overflow`: class key, no
  resampling while slots suffice, a 9-texture class at 4 layers takes 3 arrays, classes past the slots counted as
  resampled (and later smaller classes still take the slots left).
- `retail_render::tests::array_slabs_keep_every_planned_size_and_split_full_pages`: every planned texture lands in a
  page of its own size, a full page opens a second page of that size, an unplanned size goes to the nearest by area,
  the slab seals when the slots run out; the fixed layout still seals on a full page.
- The existing page, page path and shader tests pass unchanged (fallback shader text included).

In game (DownTown, `--verify` at 30 s, the pinned camera mod `.local/poc-tests/mods-b1142`, RTX 4080 SUPER, driver
NVIDIA 621.40; script `.local/research/b1144-page-classes-check.ps1`, runs the step 2 build with Texture Path =
Compatibility, this build with Compatibility, this build Automatic):
- Array path: `WORLD_PAGE_CLASSES path=array classes=29 of 29 arrays=29 slots=128 layer_limit=2048 resampled=0
  overflow_classes=0` and `WORLD_PAGES slabs=1 arrays=29 page_mib=1209.7` for the world table (backdrop 7 classes,
  3.3 MiB; props 11 classes, 32.8 MiB, none resampled); `world pages: binding array ok (300 frames)`.
- Fixed path: `WORLD_PAGE_CLASSES path=fixed classes=8 of 29 resampled=674` (674 distinct textures; the existing warning
  counts 3,551 channel uses) and `WORLD_PAGES slabs=1 arrays=8 page_mib=1201.7`. So exact sizes cost 8.0 MiB more on
  DownTown: the shrunk and enlarged textures nearly balance. No `UPLOAD_WHOLE` line on either path.
- Fixed path before vs after: 103 of 1,024,000 pixels differ, all inside the session timer digits (box 81,17 to 90,29;
  the runs captured different timer values), none in the world view.
- Array vs fixed (this build): 99,372 pixels differ (27,600 by 4 or more), on the tree trunks, the palm trees, a few
  leaf cards and one patch of pavement: the textures the fixed path resampled. The trunks show their full bark detail
  on the array path and a blurred bark on the fixed path; everything else is identical.

## Native pages, step 4

Step 4 of research note b1142: the page upload path takes a texture format. Nothing builds BC pages yet (step 5), so
every page is still `Rgba8Unorm` and the picture does not change.

- `layered_upload`: deferred uploads and `replace_layer` accept `Rgba8Unorm`, `Bc1RgbaUnorm` and `Bc3RgbaUnorm` (base
  size a multiple of the block size). Each level is copied the way wgpu's `create_texture_with_data` does it
  (`wgpu util/device.rs:118-157`): the level's physical size in whole blocks, `width_blocks * block_bytes` per row,
  `height_blocks` rows, so a 4x4 BC1 layer with 3 levels is 8 + 8 + 8 bytes. BC arrays above the frame budget go up a
  few layers per frame like RGBA8 ones.
- A queued write whose format differs from the GPU texture's is dropped with one warning per entry
  (`layered upload dropped: <w>x<h>x<layers> image is <format>, its <n> queued layers are <format>`), so a team brand
  RGBA8 swap never lands in a BC layer and a layer left blank is never silent.
- `retail_render::array_image` takes the format; every caller passes `Rgba8Unorm` today.
- RGBA8 copies are unchanged: same bytes, sizes, rows and copy extents (a test compares them with the old math).

Tests (`cargo test -p skate-game --release --bin skate3rust --locked`: 1302 passed, 0 failed,
261 ignored; the device test ran, not skipped, on the desktop's default Vulkan adapter):
- `layered_upload::tests::bc_layers_count_whole_blocks_down_to_one`: BC1 / BC3 layer sizes incl. levels under 4x4.
- `layered_upload::tests::rgba8_copies_match_the_old_math`.
- `layered_upload::tests::bc1_array_uploads_through_write_layer`: a 2-layer 8x8 BC1 array with 4 levels written
  through `write_layer` on a Vulkan device, inside a validation error scope, read back byte for byte (skipped without
  a Vulkan adapter with BC support).

## Native store (setup)

Step 5, setup half (research b1145 section 5). Setup now writes `maps/<label>.bctex` beside each `.skate`: the disc
BC1 / BC3 levels of the map's DXT textures, ready for the GPU, so the engine can build BC page classes without decoding
or compressing anything at load. The engine side: [Native pages, step 5 (engine)](#native-pages-step-5-engine).

- Writer: `tools/asset_pipeline/map_bctex.py`, called by `convert_map` right after the `.skate` is written and hashed.
  It loads the district streams again, takes the copy of each texture the `.skate` kept (the manifest's
  `stream_file`, `stream_asset_id`, `texture_index`), reads every disc level with `native_textures.extract_native_dxt`
  and flips it to rows bottom first with `native_textures.flip_rows`. The flip is lossless: block rows reversed, the
  texel rows inside each block reversed (BC1 and BC3 color indices, BC3 alpha indices as four 12-bit rows), endpoints
  untouched; levels 1, 2 or 3 rows high reverse only those rows.
- Left out (no entry, the texture stays RGBA8): non-DXT formats, cubes, textures whose RX2 decode warned, a level
  height above 4 that is not a multiple of 4, a shape that differs from the manifest.
- Errors are handled like `.triggers` / `.teambrand`: on failure the `.bctex` is deleted and
  `map-status/<label>-bctex-availability.json` explains why; a failed map also loses its `.bctex`. A map without the file
  draws exactly as before. Only the `maps` setup fingerprint changes (`native_textures.py` joined the maps list;
  `map_bctex.py` is covered by `map*.py`), so the next Refresh Game Files redoes the maps only.
- `native_textures._read_level` is vectorized with numpy (it was a Python loop per block); a test checks it against
  the old loop.

Layout, little endian:

| part | contents |
|---|---|
| header, 64 B | `SKBC`, version u32 = 1, entry count u32, flags u32 (bit 0 = rows bottom first, always set), `.skate` byte length u64, `.skate` sha256 (32 B), reserved u64 = 0 |
| index, count x 40 B, sorted by name hash | FNV-1a 64 of the `.skate` texture name (UTF-8) u64, format u32 (1 = BC1, 3 = BC3), width u32, height u32, levels u32, offset u64, length u64 |
| blobs | each at a 16-byte aligned offset, ordered by (format, width, height, levels, name); levels base first, level i = ceil(max(w >> i, 1) / 4) x ceil(max(h >> i, 1) / 4) blocks of 8 (BC1) or 16 (BC3) bytes, rows bottom first |

A reader checks the magic and version, the `.skate` length, each entry's length against its shape, the offsets and
the sorted unique hashes (`map_bctex.read`). Fixture for a second reader: `tools/asset_pipeline/testdata/map_bctex_v1.bctex`
(three textures; `test_map_bctex.py` rebuilds it and fails when the writer's bytes change).

Checked on real data (2026-12-25, research b1146; `prepare` run as `convert_map` runs it, the store written for the
dev install's `.skate` without touching it, then every entry read back): DownTownSkatePark 132 entries, 13,071,360 B;
DownTown 2,687 entries, 142,429,856 B, written in 9.6 s. On both, the `.skate` length and sha256 match, every entry's
name is a `.skate` texture with the same size, every level length is right, and the decoded base level equals the
`.skate` RGBA for 132 / 132 and 2,685 / 2,687. The 2 others are the 16x256 textures from assets `F45A3FA9AE00D0F3` and
`66047D3E1A7E9F17` that today's RGBA export misreads (see the step 1 section); the store has the correct image. Left
out as RGBA8: B5G6R5 (17 / 81), A8R8G8B8 (3 / 20), cubes (1 / 4).

Mods: the layout is fixed and documented here, so a mod tool can write a `.bctex` for its own map with
`map_bctex.write_store` (any BC1 / BC3 source; names are the map's `.skate` texture names). A mod map without one draws
through RGBA8. A mod texture that replaces a world texture by name is meant to win over the store entry (see the step 5 engine section).

## Native pages, step 5 (engine)

Step 5 of research note b1142, engine half (research b1145 section 5): on the binding array path, textures the map's
`.bctex` holds become BC1 / BC3 page classes built from the stored blobs; everything else stays RGBA8. The eight-binding
path does not read the store.

- `native_store.rs`: `register` runs beside `map_pages::register` (`config.rs` startup load, `map_transition.rs` map
  change) and reads only the header and index of `maps/<map>.bctex`: magic, version 1, flags bit 0 (rows bottom first),
  the `.skate` byte length (the staleness rule), each entry's format, shape, level count, blob length, 16-byte offset and
  bounds, and the index sorted by name hash. Two entries with one hash are both dropped; a base size that is not a
  multiple of 4 (wgpu's BC rule) is dropped. A missing, stale or damaged file is no store, with one log line
  (`NATIVE_STORE <map>: none (...)` or `... not used: <reason>`). It also reads the `.teambrand` texture ids, which stay
  RGBA8 because brand swaps write RGBA8 layers.
- `MaterialTable::build`, array path only: a page texture takes its store entry when the `.skate` texture of that name
  has the same width and height, its id is not a team brand id, and it is not a single-level entry that a non-lightmap
  channel binds (those keep today's box mips so a tiled texture does not shimmer; lightmaps are read at level 0 only).
  Its class is `PageClass { width, height, disc levels, Bc1RgbaUnorm | Bc3RgbaUnorm }`; RGBA8 textures keep
  `PageClass::rgba8`. The store file is read once per table build and dropped after it.
- A BC page is its members' blobs concatenated in layer order (no decode, no resample, no `mip_chain`), uploaded
  through `array_image` with the class format and deferred by `layered_upload` like RGBA8 pages. BC pages skip
  `.pages`: the store already is the baked form.
- A texture whose BC class did not get a slot goes to the RGBA8 class of its size, else the nearest RGBA8 class by
  area; a resample never targets a BC class.
- Shader: unchanged. The page binding array element is `texture_2d_array<f32>`, which BC formats sample as float; the
  explicit-level reads (`sample_lightmap` at level 0, `load_detail` at level 0) do not assume a full mip chain, and
  `textureSampleGrad` clamps to the levels a class has.
- Log lines: `WORLD_PAGE_CLASSES path=array ... bc_classes=<n>`, `WORLD_PAGES ... bc_arrays=<n> bc_mib=<x>` and
  `WORLD_NATIVE_STORE map=<name> entries=<n> used=<n> kept_rgba8=<n> bc_classes=<n> bc_mib=<x> rgba8_mib=<y>`
  (`used` counts BC placements over the slabs); on the fixed path `WORLD_NATIVE_STORE map=<name> unused: eight fixed bindings`.
- Fixed path: same classes, pages and bytes as before (all classes RGBA8, one per size).
- Reads: the index once per map at `register`; each table reads only its hits' blobs, as one whole-file read when they
  are more than half the file (the world table) or blob by blob otherwise (the backdrop's few), so a DownTown load
  reads about 142.4 MB + 0.5 MB. The backdrop and prop tables share the map's name and look the store up too.

Tests (`cargo test -p skate-game --release --bin skate3rust --locked`: 1307 passed, 0 failed, 261 ignored):
- `native_store::tests::reads_the_python_writers_fixture`: the checked-in `tools/asset_pipeline/testdata/map_bctex_v1.bctex`
  (read by path) gives the three entries, shapes, offsets and every level byte `test_map_bctex.py` wrote; a `.skate`
  of another length is refused.
- `native_store::tests::damaged_files_are_refused_and_shared_hashes_or_odd_sizes_dropped`: magic, version, flags,
  count, format, blob length / alignment / bounds, level count, sort order, a cut file; a shared hash drops both; a
  file replaced after `open` is not read.
- `native_store::tests::a_few_hits_read_only_their_blobs_and_most_hits_read_the_file_once`.
- `native_store::tests::register_takes_only_a_store_for_this_skate_and_reads_the_team_brand_ids`.
- `retail_render::tests::store_textures_get_bc_classes_and_pages_built_from_their_blobs`: BC classes by format and
  level count, a stale-size entry unused, the 1-level tiled rule, an unplanned BC class falling back to RGBA8 by area
  (never into a BC class), and a BC page equal to its members' blobs in layer order.

In game (DownTown, `--verify` at 30 s, the pinned camera mod, RTX 4080 SUPER, driver NVIDIA 621.40; script
`.local/research/b1145-native-store-check.ps1`; the store written by `map_bctex.write` into a scratch maps folder of
hard links to the dev install's map files, the install untouched):
- With the store: `WORLD_PAGE_CLASSES path=array classes=55 of 55 arrays=55 resampled=0 bc_classes=43`,
  `WORLD_PAGES slabs=1 arrays=55 page_mib=141.0 bc_arrays=43 bc_mib=134.2`,
  `WORLD_NATIVE_STORE map=DownTown entries=2687 used=2657 kept_rgba8=2 bc_classes=43 bc_mib=134.2 rgba8_mib=6.8`;
  backdrop 3.3 -> 0.8 MiB; `world pages: binding array ok (300 frames)`; no `UPLOAD_WHOLE`, dropped layer or wgpu error.
- Without it (file renamed): 29 classes, `page_mib=1209.7`, as in step 3. World pages: 1209.7 -> 141.0 MiB (88.3% less).
- The other maps, same store check on the refreshed install 62793de4 (world table): University `page_mib=123.1`
  (`bc_mib=117.1`, 1967 of 1994 entries used, 1 kept RGBA8); Industrial `page_mib=83.5` (`bc_mib=77.6`, 1539 of 1553,
  2 kept); DownTownSkatePark `page_mib=13.4` (`bc_mib=12.4`, 131 of 132). All reached `binding array ok`; the
  DownTown team brand test pattern run replaced its 9 team brand textures with no upload errors.
- Fixed path before (step 4 build) vs after, Compatibility: same log numbers (1201.7 MiB, 674 resampled), 0 of
  1,024,000 pixels differ.
- Store vs no store: mean max-channel difference 3.39; 27.4% of pixels differ by 4 or more, 1.9% by 16 or more, 0.48%
  by 32 or more, concentrated on one alpha-tested leaf card (its cutout edges move) and a slightly sharper, brighter
  hedge and distant palms; the pavement differs by small noise. Expected from disc mips vs box mips and the BC decode
  (endpoint rounding); not traced per texture.

Mods: a mod map gets BC classes from its own `<map>.bctex` in this layout (`map_bctex.write_store`); without one it draws
through RGBA8. No world texture override exists yet; when one does, the replaced id goes into the RGBA8 set the same way
as the team brand ids, so the mod texture is an RGBA8 member of the class of its own size.

## Packed small textures

(2026-12-25, research b1147, change b1148)
- Problem: an Xbox 360 texture with the packed-mips bit and a pow2 side of 16 or less keeps its whole chain in the
  packed tail at the base address, base included (retail D3D 82B81668 guess_D3DTexture_ComputeLevelOffsets via
  82B80F40). The vendored utt decoder read level 0 at tile (0,0), which holds the small mips and black.
- Change (setup, maps group only): `native_textures.packed_small_bases` wraps `rx2_parser.parse_rx2` around
  `prepare()` in `install.convert_map`. Packed small textures get level 0 from the packed-tail offset in every utt
  format; other textures decode byte-identically. `extract_from_fetch` takes the levels of a packed base from the
  tail (mip address = base address), so the two 16x256 DXT textures enter the native store with 9 levels, not 1.
- Effect on the 4 main maps: 5 / 160 / 172 / 296 textures read from the packed spot. B5G6R5 was already right (the map
  decoder `decode_b5g6r5` reads the packed spot) and does not change; A8R8G8B8 (34 / 41 / 48) and the DXT pair change.
  Every new base equals an independent reference exactly; tail level 1 vs a box of the new base: median 33 to 36 dB.
  Non-packed tiled B5G6R5 reads identically through utt and the Xenia offsets (1,575 textures).
- Open: RGBA8 formats still box their mips at load (disc tail levels not exported); what the hardware samples with
  mip address 0 is not settled; the DMO prop catalog was not checked for the same read.

## Open questions

- What the 25-38 ms frames on 8 CPUs wait on: several threads stop for the same time; not priority (a WPR recording).
- How retail uses the `Pres` low-detail copies.
- The Steam Deck's and MoltenVK's binding-array support and limits.
- The DXT packed mip tails (untiling per level): 129 of 150 DownTownSkatePark textures have `packed_mips` set.
- Whether Skate 3 fetches some textures with the 360's gamma conversion (piecewise-linear degamma), which could move
  colors more than the DXT rounding.
- Why the launcher does not close within 15 s on `CloseMainWindow`.

## Frame pacing (2026-12-26, research b1159)

Problem: the FPS cap (`graphics_menu.rs` `pace`, in `Last`) slept "period minus the time since the last sleep
ended", so time lost to oversleeping was never made up and the frame grid drifted; with the 60 Hz fixed step, a cap
that runs slightly slow gives some frames two steps and some none, which reads as stutter. Not measured yet.
Change: deadline pacing. `pace_schedule` keeps a grid of deadlines one period apart: a late wake shortens the next
wait; a frame later than one whole period starts a new grid from now (no burst of short frames). Gameplay is
unchanged (the fixed step does not depend on the cap); only when frames are presented moves.
Verification: unit test `pacing_makes_up_oversleep_and_resets_after_a_long_frame`. `perf-suite.ps1` gained `-Cap <fps>`
(writes `{"fps":N}` instead of `{}`, checks the game logged that cap) and two pacing numbers per run: `jitter` (mean
absolute change between consecutive frames, ms) and `uneven` (frames more than 25 % off the median).
Measured 2026-12-26, DownTown, full desktop (28 CPUs), 1280x800, cap 60, one 40 s run each (15 s skipped),
exclusive gate slot, Normal priority:

| build | median | p99 | worst | 1% low | avg | jitter | uneven |
|---|---|---|---|---|---|---|---|
| before (12-25, sleep from last wake) | 16.89 ms | 18.32 | 19.53 | 53 fps | 59 fps | 0.59 ms | 0 |
| after (deadline grid) | 16.68 ms | 17.49 | 18.33 | 56 fps | 60 fps | 0.47 ms | 0 |

The old cap ran slightly under 60 (median above 16.67 ms); the new one holds 60 with a tighter tail. One run each:
the size of the difference is not proven beyond run-to-run noise.

Next candidates from b1159, in order: split the fixed step's cost (trace-all, measurement only), then run
`advance_peds` per actor on the compute pool like `npc_sim` (`npc_sim.rs:859`); cull skinned actors with
padded bounds instead of `NoFrustumCulling` (11 places); write transforms only on change; batch start-up mesh
uploads (ask 778, parked); a 40 / 45 FPS cap for handhelds (the list today is 0, 30, 60, 90, 120, 144, 165, 240).

## Fixed step split (2026-12-26)

Measured with `SKATE_FIXED_TIMING=1` / `SKATE_SYSTEM_TIMING=1` through `perf-suite.ps1` (env set before the suite starts
the game), full desktop, uncapped, one 40 s run per map, exclusive gate slot, Normal priority. Per fixed step (60 per
second), mean / worst ms:

| system | DownTown | University |
|---|---|---|
| whole step | 3.87 / 4.80 | 2.86 / 4.23 |
| peds::advance_peds | 0.85 | 0.13 |
| physics::advance | 0.82 | 0.71 |
| npc_sim::simulate | 0.81 | 0.85 |
| scoring_hud::advance | 0.38 | 0.37 |
| peds::think_peds | 0.28 | 0.20 |

Uncapped, about 200 frames a second share 60 steps, so the frames that carry a step are about 4 ms longer (DownTown
median 4.1 ms, p90 7.6 ms): a smaller step narrows that gap directly.

Inside `advance_peds` (new sub-timers `advance_peds.steps` / `advance_peds.ground` in `living_world/timing.rs`,
printed on the `LIVING_TIMING` line, not added to its total), DownTown per frame: steps 0.219 ms of 0.232 (94 %), the
render ground queries 0.007 ms (3 %). So moving the ground queries to other threads gains nothing. The steps loop is
in-order on purpose: each ped's new position goes into `neighbours[k]` before the next ped steers (`peds.rs`, the
`neighbours[k].position` write), so a parallel version needs a split of that loop into an in-order steering part and
per-ped work that reads no neighbour (animation player, foot events); not measured yet which part costs.
Finer split (sub-timers `advance_peds.steer` round the navigation `match`, `advance_peds.anim` round
`body.player.step`), DownTown per frame: steer 0.212 ms of 0.237 (89 %), animation 0.002 ms, ground 0.007 ms. The cost
is the navigation step (`skate_core` `wander.rs` `step_avoiding`: `point_on` / `locate`, `clear_line` per corner,
`plan` / `repath`, then the neighbour avoidance), which is also the in-order part. Spreading peds over threads would
change who sees whose new position, so the next pass is a per-call cost of `step_avoiding` (a CPU profile) and a
cheaper but identical version of its hot call, not a parallel loop.
Third split (DownTown, per frame): `advance_peds.nav` (the `step_avoiding` call alone) 0.215 of the steer part's 0.218
ms, so all of it is inside `skate_core` `wander.rs`; the neighbour loop there is one square root per pair, so the cost
is the polygon lookups, corner checks and path planning (not split further yet).
Scoring HUD (`scoring_hud::advance`, same run, per frame): challenge HUD movies 0.084 ms, central message 0.013, scoring
HUD 0.014, minimap 0.001. In free skate no challenge HUD is shown, yet every loaded challenge movie runs its update each
step (timelines, queued actions, then the VM collector over all its objects). Next: time those three parts; if the
collector dominates, skip a collection when nothing changed since the last one (same graph, same free list, so the
same result), with the object list made private so the compiler finds every change.

### Challenge HUD collector skip (2026-12-26)

Split of the challenge HUD movies' update (DownTown free skate, per frame): timelines 0.028 ms, queued actions 0.000,
VM collector 0.063 ms of 0.106. Change (`apt_vm.rs`): the object list is an `Objects` type that marks itself changed
on every mutable access (`DerefMut`, `push`); `collect` returns the previous free list without a pass when nothing
changed and the roots and global are the ones of the last finished pass. Same graph, so the same free list and the same
later allocations: test `apt_vm::tests::a_skipped_collection_matches_a_full_one` (4000 seeded steps of
allocations, links, unlinks, root changes and collections, a skipping VM against a full-pass VM, free lists equal
after every collection). `hud_challenge.rs` `set_shared_global` compares before taking the mutable handle (it wrote
nothing on equal values already, but the handle alone marked the list changed).
Result (one run each, DownTown, the machine noisier in the second run, so parts compared, not totals): collector
0.063 -> 0.027 ms per frame (-57 %), challenge HUD 0.106 -> 0.067 ms (-37 %). The collections left are frames where a
movie really changed (a playing clip).

### Ped navigation: where the step's time went (2026-12-26)

New opt-in split of `step_avoiding` (`skate-core` `living_world/peds/nav_timing.rs`, on with `SKATE_FIXED_TIMING=1`,
printed as `PED_NAV_TIMING` with time and calls per frame). The living-world spans are now summed in nanoseconds:
per-ped spans last under a microsecond, and the old microsecond sum dropped them.

DownTown, full desktop, uncapped, 40 s, exclusive slot, Normal priority. Of 0.237 ms per frame, 0.235 was the
arrival plan's path request (`request_path`), 0.72 calls per frame, almost all from peds on routes; 41 % of those
requests fail. The failing ones went to `NavMesh::locate_nearest`, which scanned every polygon of the map (about
0.7 ms a call, 58 calls a second). A failed request ends the path and the ped asks again next tick (retail, b190), so
this cost was steady.

Changes, each with a test that compares it to the old code on generated meshes:
- `locate_nearest`: rings of grid cells outward from the point, stopping when a ring is farther than the best point
  so far (the same pattern as `locate_start_nearest`); same polygon and point, ties to the lowest index. Test
  `the_ring_search_finds_the_same_nearest_point_as_the_full_scan` (4,500 queries, islands, blocked squares, caps).
- The grid's occupied cell range is kept at build time (`grid_bounds`), so finding the last ring no longer walks
  every grid key on each call. Same value as before.
- The A* search reuses a per-thread scratch (stamped slots) instead of three mesh-sized arrays per call. Test
  `the_reused_search_scratch_finds_the_same_chains_as_fresh_arrays` (over 1,000 searches, area costs, a small
  expansion cap, two mesh sizes on one thread).

Results (one run each, so frame numbers carry run-to-run noise; the parts are the measure):

| | before | scratch | ring search | grid range |
|---|---|---|---|---|
| `locate_nearest` ms per frame | (in path) | 0.204 | 0.054 | 0.0014 |
| path requests ms per frame | 0.216 | 0.205 | 0.055 | 0.0021 |
| `advance_peds` ms per frame | 0.248 | 0.237 | 0.083 | 0.028 |
| frame median / p90 / p99 ms | 4.04 / 7.42 / 8.67 | 3.95 / 7.54 / 8.85 | 4.13 / 6.80 / 8.17 | 3.94 / 6.74 / 7.85 |
| average fps | 204 | 206 | 212 | 217 |

The ped update is about 89 % cheaper on DownTown. It still runs one ped at a time, which keeps the retail order of who
sees whose new position.

