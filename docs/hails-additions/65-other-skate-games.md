# 65. Skate 2 and skate.

In progress (2027-01-01). The goal is every Skate game from the player's own disc, each playing like its own original: first
Skate 2 and skate. for Xbox 360, then the PlayStation 3 versions. Both Xbox 360 games start from the launcher and can be
skated around in; challenges, people, traffic, music and speech are new and only partly tested.

## How it fits

- Each game gets its own converted folder, so a player can have one game or several, and Skate 3 stays as it is.
- Mods already name the game they are for ([doc 61](61-game-specific-mods.md)).
- The launcher already recognizes each game ([doc 63](63-launcher-games.md)).

## State

| Part | Skate 2 |
|---|---|
| Setup | `py -3.13 -m tools.older_games.setup --source <disc> --base <data folder>` converts the disc into its own `skate2` folder, apart from Skate 3's. The launcher runs it on the first start. |
| City (New San Vanelona) | Loads and plays from a converted map: 8.2 million triangles drawn, 4.6 million in the collision. |
| Surfaces | Skate 2's own world shading, below. |
| Sky, color by area | The disc's dome, colors and sun; each neighborhood's own look, below. |
| Riding and walking values | The disc's own, [below](#settings-skate-2-does-not-have). The game starts and rides on Skate 2's files alone: pushing, turning, stepping off and jumping are checked, and so are an ollie, a kickflip and a heelflip. Grinds are not. |
| Sound | Skate 2's own recordings and settings, [below](#sound). [Music](#music) and [speech](#speech) too; menu stings are not converted. |
| Score display, session marker | Skate 2's own movies. |
| Pause menu | Skate 2's own, with its own Challenge Map, Game Settings and Trick Guide, [below](#pause-menu). The map lists places only, no challenges. |
| City pieces | The GvR course and the outside of the Training Facility are mission packages on the disc (missions.big); setup draws them into the city (`skate2_map.PIECES`). The disc's other packages for spots that change with the story are their locks, gates and building sites; the city here is the unlocked one. |
| Places | The 37 city places the game lists on its Challenge Map and in free skate, from the vault and globallocators.big (`tools/older_games/skate2_places.py`); the Training Facility is its own world and is not converted. |
| Skater | The disc's own default skater, clothes and board. His shading is his own programs' (`skate2_character.wgsl`). |

## Starting it

The launcher's game picker has a Play row for Skate 2 and skate.; the first start gets the game ready from the player's disc.
It starts the engine itself (`rust-game <id>`, `tools/skate-launcher/src/play.rs`), because the play scripts always name
Skate 3's files. By hand: `skate3rust --game skate2 [--source <disc image or folder>]`, or `--game skate`.

- `crates/skate-game/src/setup/older.rs` converts the disc into `data/skate2` or `data/skate`, with the progress on the start
  screen. Later starts need no `--source`. In a checkout and in the Linux and macOS packages that folder is beside `bin/`, whose
  content updates replace.
- `release.json` carries each game's converter version (`older_games`, by game id). Files from an older version still play, and
  the PC menu offers Refresh Game Files. A change to the first Skate's converters does not age Skate 2's files. The launcher
  reads the same field to know which games a version can play.
- An installation the engine would refuse is not shown as ready, and the next start sets it up again.
- `tools/setup.py --game skate2` runs the same conversion by hand and refuses a disc of another game.

Measured on the development PC: Skate 2's first start 10 minutes, later starts 20 seconds to the city.

## Skate 2 world shading

`retail_render.rs`, `retail_world.wgsl`.

A material counts as Skate 2's when it binds a brightness page (`layerpage_`) together with a color page (`chromo_`).
No other game does that, so the map's name does not matter. Such a material gets `mode.y` bit 14, and its variant:

| Shader | Drawn as | Bit |
|---|---|---|
| `environment.transparent` | family 1, vertex normal, output alpha = diffuse alpha squared, tested at 16/255 | 11 |
| `decal.default` | family 1 without decal, overlay, detail or cube, over what it lies on | 12 |
| `incandescent.backlitzbias` | family 12, tests its lightmap, over what it lies on | 13 |
| `incandescent.backlit`, `.videoscreen`, `.incandescentzbias` | family 12 | |
| `terrain.default`, `terrain.decal` | family 1 / 3 with a second set of maps blended in by slope | 15 |
| `godray.spotlight` | family 22, added to the frame | |

- The light is 4.5 x brightness squared x color; the packed page stores 3 x brightness squared x color, squared again.
- The player's shadow turns the light to (0.07, 0.09, 0.1), only on what faces the sun and only where the lightmap is
  not dark already. Skate 3 takes the darker of the two instead.
- The numbers per class (brightness, lightmap share, slope blend) are the `m_params` rows of Skate 2's own settings.
- The second ground texture is a ninth texture slot of the material.

The shader math was worked out by the Skate 3 Remaster project ([MIT](../licenses/skate-3-remaster-MIT.txt), Copyright (c) 2026 Skate 3 Remaster contributors).
Ours averages four lightmap samples on every lightmapped surface as Skate 3's programs do; whether Skate 2's do on the
plain ones is not checked.

### Lamp glare and glass buildings

- `glare.default`: every 1 m square of the mesh is a sprite that turns to the camera, `glareScale` meters wide, drawn as if half
  its size nearer. Its picture is added (ONE / ONE, no depth write, no fog). Family 23. 177 materials in the city.
- `building.default`: the picture's alpha is glass. Where it is clear, the ceiling of each floor shows (`diffuse2`), placed from
  the view's angle with `floorCount` floors per picture and `floorHeightMeters`. 375 materials in the city.

## Color by area

`area_grading.rs`, `retail_tone.wgsl`, `retail_exposure.rs`, `retail_bloom.rs`, `retail_world.wgsl`. Seen in game
in six places of the city.

Skate 2 paints its city with areas. Each one names a color cube, an exposure row, a fog and a bloom; the camera's place
picks the area. Skate 3 has one look per map, so none of this runs there.

The data is `private/color-grading/<map>.json`, `.cubes` (32 x 32 x 32 RGBA, 131,072 bytes each, red fastest) and `.zones`
(one byte per 2 m cell, rows along z). New San Vanelona has 23 cubes, 143 combinations and a 2688 x 2304 grid. Zone 0 is
the game's defaults and holds outside the grid. A file with a wrong size or value is refused with a log line
(`AREA_GRADING`), and the map draws as it does without one.

| Part | What the area does | Blend |
|---|---|---|
| Color cube | Looked up with the finished picture, bloom included, before the water vignette and the replay tint | 1.8 s |
| Exposure | Takes the place of the map's target, range and damping | at once |
| Fog | Takes the place of every world material's ramp and color | 5 s |
| Bloom | Threshold (0.25 s), two levels and saturation (2 s), and Skate 2's five lens ghosts | |

- The times and the values' meaning are from the Skate 3 Remaster project, as above; not checked against Skate 2's code.
- The first area after a map load applies at once. A change during a blend starts from what is on screen, except for the
  cubes: they blend as one pair, so a second change starts from the cube the first was heading for.
- Exposure follows our meter inside the area's range (`hold = "meter"`). That project holds it at the area's max
  (`"max"`), read from captures of an emulator where the meter's input may be missing; in the game that washes out the
  old town at sunset, whose range goes up to 2.0.
- Our bloom multiplies its second level twice, as Skate 3 does; an area's is multiplied once (`level2_blur_gain`).
- A cutscene's own exposure and bloom win over the area, and so does what a mod sets in `bloom`.
- `SKATE_FIXED_EXPOSURE=1` and `SKATE_BLOOM=0` hold here too.
- The videoscreens' feed takes no cube of its own, since the screens in the world get it with the rest of the picture.

What a map without the file keeps: the same tone pipeline, layout and buffers (the cube code sits behind `AREA_CUBE`), the
same exposure rows and bloom uniforms. The frame state has two more rows, zero, and the world shader one more branch.

Mods: `sdk.world.set_tuning("area_grading", {enabled, strength, cube, hold, cube_seconds, exposure_seconds, fog_seconds,
bloom_threshold_seconds, bloom_seconds})`. `cube` is one of the map's 23 by name, used in every area. Everything goes back
when the mod stops.

Tests: `area_grading::`, `retail_bloom::`, `retail_exposure::`, `modding::world_tuning::` and the frame state size test in
`retail_render.rs`; in `skate-mods`, `world_tuning::`.

## Settings Skate 2 does not have

`tools/older_games/skate2_rows.py`. The engine reads some settings that Skate 3 moved or added. They are filled from Skate
2's own values; a value the disc has is never changed.

| Skate 3 | Skate 2 |
|---|---|
| `physics_mode`, one row per difficulty | No difficulties: every row gets Skate 2's values. Of 14 moved values 11 equal Skate 3's Normal. |
| Bail angle by speed along the ground | Computed from Skate 2's start and end speed, smallest angle and curve. |
| Shadow distances (`rendering/cascade_shadowmap`) | Not on the disc; the engine's own. Water, tree sway, lamps and light direction are Skate 2's (`render_parameters.py` reads them unchanged). |
| Second set of body spin curves | The same as the first. |
| `physics_wipeout_control` | Absent: a bail is steered by Skate 2's own air control (`control_air`). |
| Blend from a bail back to the animation | Off (0 calls): the bones go straight back to their animation drives. |
| `physics_biped` | Below. |
| Body part drives: nine values per part | Eight: the same without the fifth, which is 1.0 for every part in Skate 3. |
| Rumble rate, high and low curves | The rate is one number (a flat curve here); the curves have no range in front. |
| Score bonus for a clean landing (1.1) | None (1.0). The other 61 score settings are the disc's. |
| Extra sideways push in a slide, by angle and speed | Off. |
| Second camera distance tracker | The same as the first. |
| Tenth point a camera shot can follow | Weight 0: Skate 2 has nine. |
| Rumble strength per source | 1.0. |
| Posture poses (stiff, slouch, buff) | Skate 2 has none: the normal posture. |

### Tricks

Skate 2 scores 250 tricks, all of them in Skate 3 under the same number and with the same points. Skate 3 added 64
(dark slides, dark catches, underflips).

### Walking

Skate 2 picks a speed from the stick and lets its walking clips move the body; Skate 3 moves the body by speed. The engine
keeps Skate 3's way, with Skate 2's numbers:

| Value | From |
|---|---|
| Walk up to 3.57 m/s, sprint 4.2 m/s, in 3 updates | The disc's speed curve (`9A266DA3`) up to 0.85 of the stick, times 4.2. That 4.2 m/s is a full stick is how Skate 2 reads the speed on entry; taken as the speed throughout (inferred). |
| Starts at 0.3 of the stick | Skate 2's locomotion condition. |
| Turn up to 120 degrees per second | 1.5 times the disc's turn curve (`E8C68CDB`). |
| Movement and turn by stick direction | The disc's left stick curves (`9B941C68`, `CAC40CCB`), 16 points reduced to 8. Skate 2 counts from 1 (back) to -1 (forward), Skate 3 from 0 to 1. |
| Jump 0.7 m | The disc (`45C5A49D`). A running jump keeps its speed (inferred). |

### Walking animations

`crates/skate-game/src/graph_host/motion_skate2*`. Skate 2's motion and action graphs use nodes, conditions and a hook that
Skate 3 no longer has; they read under their own names, so Skate 3's graphs never reach them.

- **Run**: twelve stages (contact, pass, air for each foot, twice). Stepping off, landing and running out own the first six
  stages, then the plain run. The stage and the clip set are picked inside the disc's own animation tree (tree types 9 and 10,
  read by `animation_metadata/native.rs`).
- **Steering**: Skate 3 walks toward a world direction (`OB_BipedWorldX` / `OB_BipedWorldZ`); Skate 2 takes a turn and a
  strength from the sticks as they are (`OB_Steer`, `OB_Mag`, `OBL_Steer`, `OBL_Mag`, `OB_MagHeld`), by `inputlistener` curves
  Skate 3's disc still carries unused. `input/offboard_intentions.rs` `produce_stage_run`; only the run moves the body.
- **Jump**: the air stage is paced to end at the landing; a landing faster than 5 m/s takes both feet.
- **Getting up**: the recovery clip nearest to how the body lies (lean and twist).

Different from Skate 2: no foot placement, so feet can slide; stairs and slopes use the flat clips; stages follow each other
without Skate 2's short blend. Inferred: the clip speed follows the body (0.3 to 1.5 times; stepping off, landing and running
out never below their own speed), and when a mount in the air is allowed.

## Sound

`tools/older_games/skate2_audio.py`. The banks, patches, mixer and ambience are in Skate 3's formats, so Skate 3's exporter
reads them. The engine asks for Skate 3's sound numbers, and Skate 2 sorts its sounds differently. Setup writes two tables into
`player_tuning`, both open to a mod's live tuning:

- `splice_redirects`: `[bank, sound, to bank, first, count]`. The engine plays one of `count` sounds from `first` in the other
  bank; a count of 0 is silence. Read by `SplicePlayer::resolve` (`crates/skate-audio/src/splice/mod.rs`).
- `step_ids`: the footstep sounds per surface.

| Sound | From | Sure? |
|---|---|---|
| Pops and landings | One bank per kind of surface, a range per strength; the ranges cover each bank exactly | yes |
| Foot taps, hands | `SK8_Foot_Catch`, `Splice_hands` | the banks are; the order of the surfaces in them is inferred |
| Footsteps | Concrete, wood, metal, dirt and grass groups | which group is a walk or a run is inferred |
| Pushes, scuffs | `SKATE_foot_pushes`, `Foot_Scrapes` | inferred |

Skate 2 keeps the play time with its songs, Skate 3 with its DJ pieces; `playlists()` moves it. Not on the disc: pitch jitter,
equalizer buses, ambience crossfade records, separate sounds for getting on and off a rail, jump thresholds.

## Challenges

The first Skate's missions have sections of their own below; this one is about the Own the Spot challenges of both games.

`tools/older_games/skate2_challenges.py` writes `private/challenges.json` in Skate 3's form, so the same runner and mods read
it. Skate 2: 22 of its 24 offline Own the Spot challenges, with their own scores, places, volumes and objective scripts
(`ChallengeCore`, `missions.big`). Two have no place on the disc. Online spot battles are not listed.

`tools/older_games/skate1_challenges.py` does the same for the first Skate: its 20 single-player spots. Riding into the boundary
starts one where the skater is (`starts_in_boundary`), there is one score (`killed_points` 0) and it must be beaten, not met
(`beat_points`). A line counts when it ends inside the scoring boundary and touched every spot of the challenge; 8 of the 20
have two to four.

Inferred: a Skate 2 objective's activation mode is one lower than Skate 3's (4 is "during a line", Skate 3's 5).

NOT RETAIL YET: not seen in the game; in the first Skate, leaving the boundary starts Skate 3's 5 second timer where the
original waits, and the challenge screens are missing; the banner times are Skate 3's.

## Pause menu

`hub_menu.rs` runs the disc's own movie (`screens/starthub/starthubmenu`), `hub_menu_host.rs` opens, drives and draws it. It is
there when an install has that movie; Skate 3's disc does not. The rows are the free skate ones, in the game's order:

| Row | Does |
|---|---|
| Replay Editor | Opens the replay |
| Challenge Map | Opens the [Challenge Map](#challenge-map) |
| Trick Guide | The disc's own (`screens/tricks/trickguide`), [below](#trick-guide) |
| Game Settings | The disc's own (`screens/options/options`), [below](#game-settings) |
| Quit Game | Asks in the disc's own popup (`screens/popup/sk8popup`); No is the default, B does not close it |

The movie asks for its row texts (`StartHub.GetOptionText`) and whether a row can be chosen (`Game.OnMenuGetItemEnabled`), and
reports when its opening and closing are done. If it fails, Start opens the PC menu again. The career's longer list (Profile,
Blog, Edit Skater) and the challenge variant are not in yet, and a mod cannot add a row.

`cargo run -p skate-data --example hub_menu_data -- <install>/assets/private <out.json> [popup|settings|letterbox|dimmer|tricks] [keys]` runs a
screen without the game.

### Challenge Map
`screens/map/challengemap` with `hub_map.rs` answering it. The list is the game's four place groups (Landmarks, Plazas, Skateparks,
Spawn Points) from `private/teleports.json`, where setup writes them with the city picture's name and world limits
(`tools/older_games/skate2_places.py`). A opens a group, then travels to the place; B goes back.

The movie leaves an empty `MapRenderComponent` for the map. The host draws `map512` there at its own size (512 x 512) and the
crosshair picture on the highlighted place. World x / z become map pixels the same way as in Skate 3 (`MapMarker::projected`,
99% and 95%). NOT RETAIL YET: the crosshair's size, icons for the other places, zooming and panning, and the locks on places
that are not discovered yet (all are open here). The news box shows the movie's own text for no news.

A mod or another install changes the list, names and positions by changing `teleports.json`.

### Game Settings

Three pages: the list, Audio Settings and Video Settings. Setup writes the rows into `private/menu-tables.json`, the table Skate
3's settings screen uses too, so the values are stored, stepped and changed by mods in the same place for both games. Left and Right
change a row; the movie reads the new value. Music Player and Grind-Vision are grayed out: the engine has neither for Skate 2.

The title bar and the button help are a second movie (`screens/main/letterbox`) and the dark background a third
(`screens/main/dimmer`); the settings movie says when to show them.

### Trick Guide

The movie asks for the same things as Skate 3's, so the same code answers it (`trick_guide_natives.rs`) and a mod's
`sdk.menus.trick_guide` changes apply. The tricks, texts and stick moves are the disc's vault records; the order of the seven
categories and the names of the stick moves and buttons are read from the disc's program (`--extract-skate2-tricks`, at setup).
The skater showing the trick is missing.

## The first Skate

It sets up from its own disc alone (`skate1_setup.py`, a few minutes).

- **City** (`skate1_map.py`, `skate1_streams.py`, `skate1_materials.py`): San Vanelona is one stream, `BAM`. Assets that
  only far, low-detail cells hold are left out, and so are 298 trigger volumes and 42 collision triangles without area.
  Its lightmaps are grayscale, three to a page; the converter colors them with the game's own ramp.
- **Sky** (`skate1_sky.py`): one cloud picture shown twice around, brightened toward the sun, with the sun's card added. The
  formulas are from the shader source in the disc's `render.big`.
- **Color by area** (`skate1_grading.py`): nine cubes and a painted layer, in Skate 2's layer format.
- **Ground shadows** (`retail_world.wgsl`, the blended floor): the shadow blends each channel of the lightmap toward half of the
  game's `shadow_color`, where Skate 3 takes the darker of the two. The original blends before its light ramp, ours after it.
  The fade with distance is not ported.
- **State graphs** (`skate1_graphs.py`): the disc has the graphs as XML text; setup compiles them to the form the engine reads.
- **Cameras** (`skate1_core.py`): 110 shots from the disc's camera script. One camera state asks for the height above the
  take-off, which the engine does not have; that state is left out.
- **Skater** (`skate1_character.py`): the disc's default skater, clothes and board.
- **Sound** (`skate1_audio.py`): the disc's own recordings, mixer and settings. The 439 placed sounds have 56-byte records
  without the later games' flags word, and number their kinds from 0 where the later games count from 1. A bank or rolling
  recording the disc does not have silences only its own sound: wind at speed, the board slide layer. [Music](#music)
  and [speech](#speech) have their own sections.
  - Menus and score display (`skate1_sounds.py`): `fe.big` has three banks. A message of the menus names a number, and the
    number a bank and sample (1 to 999 `FE`, 1000 to 1999 `PAUSE_MENU`, 2000 to 2999 `HUD`; settings collection `fe_sfx`). They
    become the bank `sk8_menu` with the disc's own names and levels, so a mod can play or replace `PlayAcceptSound`. Without
    `fe.big` only the menus are silent.
  - The pushing foot's plant and lift, by kind of ground.
  - Metal plays a patch (`player_tuning.rolling_patches`, the program's table at 0x822ED33C), not a grain recording.
- **Screens** (`skate1_screens.py`): its own movies, fonts and text, for the score display, the session marker and the menus.
  Two of the fonts' tables are in the game's program, which setup reads (LZX unpacking after libmspack,
  [license](../licenses/libmspack-LGPL-2.1.txt)). Text is kept by the label the game uses; seven settings rows are only known by
  number and are kept as `HASH_<number>`.

### The first Skate's score display

`hud_runtime.rs` (`framed`). The movie refreshes itself every frame; the game only tells it about a new trick, a landing, a
stance and a closed line. The bar shows the line's points against the line's maximum, and momentum while the line is empty. At
x1.5 it stops at 27 percent until the line has less than 50 points. The stops of x2 and x3 (50 and 75 percent) start at 450 and
800 points, which a line of at most 400 never has. The three numbers are the disc's multiplier levels (program 0x8231E9A8).

Its movies use masks (`Movie::masks`, `apt_scene.rs`): a clip-depth shape cuts the clips above it to its own form, like the strip
behind the bar. Skate 3's player draws such shapes as plain ones, so this is on for the first Skate only.

NOT RETAIL YET: momentum is taken to be the combo timer's points, and the moments the events are sent are the later games'.

### The first Skate's skater shading

`skate1_shading.py` writes the named values of each material and the three light presets into `character-lighting.json`;
`skate1_character.rs` and `.wgsl` draw them: key, secondary and fill light, two highlights each, a rim light, and Ward highlights
for hair. The sums are made on display values, as the original's. `Skate1Look` holds the choices a mod can change (preset, sun,
camera lights).

NOT RETAIL YET: the second cloth program is missing and drawn as cloth; sun and shade are mixed by our shadow map, not by the
original's sunlight texture; the axes of the lights that turn with the camera are inferred.

### The first Skate's pause menu

A script that writes undefined to a clip's place, size, alpha or rotation leaves the clip as it was (setter 0x82969B58: each
of these needs a defined value). The lists rely on it: `menupicker` writes the arrow's `_x` from `mMenuArrowStartX` before its
constructor has filled that in, then reads the arrow's own `_x` into it. `apt_vm.rs` `leaves_clip`, all games; `_visible` follows
the same rule in the program and is not changed here. A page that cannot be drawn is logged once (`HUB_MENU: a page is not drawn`).

`hub_menu.rs` (`Screen::Options`), `hub_menu_host.rs`. One movie (`screens/options/pause_options`) shows every page by state: 0
pause, 1 settings, 2 audio, 3 display, 4 online, 5 brightness. The rows and their order are from the program (tables 0x830A5380
and 0x830A5780): Resume, Replay, Settings, Quit in free skate. A volume step is a tenth, B goes one page up, and quitting asks
the question without lost progress. The switches use the same setting ids as Skate 3's Game Settings, so mods change them the
same way (`menu-tables.json`). Every clip's `onEnterFrame` runs: the lists slide in by it.

NOT RETAIL YET: the online page, brightness and visual effects do nothing; the autosave row and event menus are missing.

### Skate 2's film and photo challenges

`skate2_films.py` adds them to `challenges.json` after the Own the Spot challenges. The disc lists 104: 75 real ones and 29
leftovers of development, which are left out. 44 convert (29 films, 15 photos). Compared with Skate 3, three things are new to
the engine: a film's time limit also counts when playing alone (`film_timer`), a goal can count only inside a volume
(`activation_volume`), and a goal's rail is named by an id too long for a plain number, so it is written as text.

Left out for now, each with its reason in the setup log: goals that want volumes in a set order, goals tied to an object or a
ramp, films with friends, one score goal and two scripts the converter cannot read. NOT RETAIL YET: the pros who ride along,
the person at the spot, intro scenes and the magazine page. NOT CHECKED: how the game offers the films that can be shot
anywhere; they start only from a mod or a test.

### Roads

Both older games store the same road objects as Skate 3 (type 0x00EB0013: segments, lanes, junctions, turn curves), in the
simulation stream of their world. `roads.py` merges them into `living_world/roads.bin` with Skate 3's own converter: 341
segments and 125 junctions (86 with lights) for San Vanelona, 231 and 88 (65 with lights) for New San Vanelona. Two objects of
the first Skate hold a junction without a road and leftover memory for the offsets; those are cleared first.

San Vanelona's cars come from its own version 4 car recipes (`tools/older_games/skate1_vehicles.py`): models, colors, drivers
and the painted traffic areas. Their shade color is the game's own, kept as a tenth row of the car material. They drive in play. One large truck is left out, because its far model has no material.

Skate 2's car and car glass shaders take the map's ambient light with a floor, as its people do, where Skate 3's use one fixed
blue (`vehicle_material.wgsl`, `map_ambient`). NOT RETAIL YET: the light is the one around the player, not around each car.

### Walking on the sidewalks

Neither game has a navmesh. The first Skate makes a walking route from road edges and junction corners while it runs, and
`skate-core`'s `living_world/peds/sidewalk.rs` does the same for both games. Skate 3 keeps its navmesh and its own code path.

`Sidewalks` holds a line 1 m outside the right edge of every road (past the 4 m parking strip where the road has one, the
segment's second width in `roads.bin`), a crossing wherever a road both arrives at and leaves the same
side of a junction, and a corner to the nearest curb of another road. `Walker` is one person's place on it: to the end of the
road, then any way but the one they came by, each as likely. Someone pushed 12 m off takes the nearest sidewalk again. Census
people start on the nearest sidewalk within 40 m. `peds.rs` fills the graph's `View` from it: the leg, the target, the junction
flag and the walk light.

At a crossing with lights a person waits for green; the warning after it already means stop. Someone on the way over when it
changes hurries on.

From the first Skate's program: the 1 m (0x8251F788), the equal choice at a junction (0x8251E778), the random first direction
(0x8251E138), "entering the crosswalk" until the far curb is reached (0x8251F540) and green only (0x8251F448).

Checked on both discs' roads: no sampled point of a walking line lies on a road and no corner cuts through a crosswalk. New San
Vanelona is one connected network, San Vanelona four (478, 192, 8 and 4 points).

The light of a crossing is the one of the next road end, which stops the crossed road's cars; the first Skate's program picks the
same.

Skate 2's graph shares nine road, crosswalk and patrol operations by name with the first Skate's. Its program differs in three
of them: nobody starts to cross with 3 s or less left on the walk light (0x82C084F8), and the crossing speed is 2.0 m/s instead
of 1.8, 4.0 in both games once the light is out (0x825B9030). They also leave the road at 4.0 m/s (0x825B7CB0) instead of 1.8. `HasRoadWanderTarget` answers whether the person has a route;
Skate 2's program looks for a new one every 15 s (0x82317368), ours right away.

Each person waits at a place of their own and crosses to one they keep on the far curb: 0.5 m from both roads, 1.4 m apart
(0x8251F788). With either curb full they take another way. The first Skate has 4 rows of 4 and drops those off its navigation
geometry; ours has 2 rows (`spot_rows`), since nothing says where the sidewalk ends.

#### Walking around each other

A walking person looks along seven headings from their own: 0, 11, 55 and 125 degrees to either side, up to 20 m
(`walk_around.rs`; first Skate 0x8255EFF0, 0x8255E898). Other people are circles of 1 m, or 0.5 m when the first is not met.
A heading is open when it is clear for the way walked in one second.

1. The wanted way is open: they take it. With the goal more than 160 degrees behind, half the clear way is enough.
2. Otherwise the heading nearest to it, then the first open one within 60 degrees, then any open one.
3. No heading clear for more than 2.7 m: they stand (0x82559BC0). At 1.4 m/s or slower they walk straight on.
4. The heading taken is the mean of the last 20 updates (0x82559A28).

The original also looks for the edges of its navigation geometry. Our maps have none for these games, so along a road the curb
is the edge. Skate 2 uses the first Skate's rules; its own were not read. Mods: `living_world` tuning, `ped_brain.walk_around`
and `walk_around_range`, `_look_ahead`, `_min_speed`, `_stop`, `_radius`.

NOT RETAIL YET: walking around things in the way, the speed at a crossing without lights, and Skate 2's
people running away (they have no route for it). The turning speed, the distances at which a point counts as reached and the
12, 25 and 40 m limits are ours (`SidewalkRules`).

### Skate 2's people and traffic

Skate 2's recipes, models and settings have Skate 3's formats, so `skate2_people.py` and `skate2_vehicles.py` wrap Skate 3's
converters: 38 people and 10 things they carry, 984 waypoint groups (benches, machines, patrols), the people of each district,
and 17 cars with their colors and the reflection cube. Painted areas carry numbers; the game's own table (0x820882B0 in its
program) gives their names. Areas it does not list stay empty.

A census entry names a family of cars (`vehicle_sedan`) where Skate 3 names each car, so each family is opened into its cars
(`sedan01/vehicle_sedan02`) and every entry keeps its share. NOT CHECKED: that the game picks a family's cars evenly.
NOT RETAIL YET: some operations of the people's behavior graph are unknown to the engine (the ones about roads and crosswalks
work, see [walking on the sidewalks](#walking-on-the-sidewalks)), and nobody carries anything visible.

Skate 2's `livingworld_stamp_defaultPS` lights people with the map's ambient (nine coefficients, floor 0.036 / 0.04 / 0.042)
times `m_params[5].w`, as its skater's shader does. Skate 3's multiplies one blue color instead, which with Skate 2's 1.0 in
place of 0.275 made skin gray. `Lighting::people_ambient` hands the ambient to `ped_material.wgsl` for Skate 2 only.
NOT RETAIL YET: it is the ambient around the player, not at each person.

### Music

`older_music.py` packs the two games' three music sets (`ipod` the soundtrack, `world`, `game`) as it does Skate 3's. The same
player runs them. Sixteen pieces of the first Skate's soundtrack, which no song uses,
cannot be decoded and are written as silence. Its world music has six channels, heard here as two.

| | the first Skate | Skate 2 |
|---|---|---|
| Soundtrack | 68 songs | 52 songs |
| Replay section of a song | none | as in Skate 3 |
| A chase starts with event | 0x37ED89 | 0x1335A0, as in Skate 3 |

A zone's playlist names its songs by id, and a table in the game's program turns an id into a number. `skate3rust
--extract-music-ids` reads the tables of all three games (`menu_tables::music_ids`). Setup writes them to `music_zones.ids`.

**Zones of the first Skate** (program 0x822BAA98): a zone's music starts as soon as you reach it. Its playlist's type says what
starts, in the manifest's `music_zones.starts`:

| Type | Variable | Event | What it is | Zones in San Vanelona |
|---|---|---|---|---|
| 3 | `quadpart` | 0x724088 | a song for the big open places | none of their own |
| 5 | `gb` | 0xE33E59 | the garage band | 1 |
| 6 | `loc` | 0x598071 | a song at one place; silent in a test of the graph alone | none |
| 7 | `dj` | 0xBAEADB | one of four DJ mixes | 47 |
| 8 | `ipod` | 0x16D750 | songs of the soundtrack | 12 |

It is as loud as you are near and goes on unheard outside (0x822B5DC8), so it has moved on when you return. A new profile starts
in this mode (0x8231D360), like ours.

**Zones of Skate 2** follow Skate 3's rule: of New San Vanelona's 80 zones the 54 with DJ pieces (type 3) start a piece while you
ride; the 26 with soundtrack songs (type 4) stay quiet in free skate. Not checked: that Skate 2's own program keeps them quiet.

NOT RETAIL YET: the exact curve from distance to loudness (ours is linear between the zone's core and its edge); two further
playlists of type 3 that the program picks inside certain areas without a zone (0x822B6858); a DJ mix heard before continues at
a random part; the 3-channel and 6-channel pieces come from places in the world in the original.

### Speech

`older_speech.py`, `skate1_speech.py` and `skate2_speech.py` write `audio/speech/` and the manifest's speech settings in Skate 3's
form, so `skate-audio`'s speech manager runs all three games. Switching Ped Speech off leaves the takes out, as in Skate 3.

- **Skate 2** numbers its events and speakers as Skate 3 does. Its settings have other names and are kept per group of
  speakers, where the engine has one per event: the group with the most speakers decides. French voices are used in French.
- **The first Skate** has its own event numbers, speaker types, clip names and speech values. Setup translates the first three.
  Its table from speech value to events (program 0x822C3CB8 and 0x822FC228) goes into the manifest as
  `world_tuning.speech_values`: rows of `value`, `kind` (a speaker type, 0 for anyone) and `requests`, each one request for one
  of its events at even odds. A knocked down person asks twice, a grunt and then a line. With rows present the engine does not
  apply Skate 3's own meanings of values 4 to 8, 29 and 49. A mod changes them by row number in the audio tuning domain `world`.
- A greeting (`806_cls_interact`, `807_cls_react`) is chosen by who it is for as well: its records carry a bit per type of
  person, the same in Skate 2 and Skate 3, read from the clip names (`kind::partner`). A mod names the other person's voice
  with `to` in `sdk.world_audio.event(key, 'speech', {value=, to=})`.
- Each person of the first Skate gets a voice of their type in turn. The original takes the first free one when the person
  appears.

NOT RETAIL YET: the filmer's, announcer's and film scenes' lines; the footstep settings that depend on a collision or a jump
in the first Skate; the start delay, priority and interrupt flags of its events (only the probability was followed through the
program, 0x822C4100).

### The first Skate's picture

Its programs write display colors, not light: texture x baked light x 1.7 (`diffuse_scale`) x exposure, cut at white. There is
no tone curve after it. The combine program (0x82115550) screens the bloom over the picture (`picture + bloom * (1 - picture)`),
grades and darkens it; the last one (0x82114F40) adds the lens, the color cube and a final matrix. Both were read from the
game's own shader code.

The engine keeps light as the square of those colors, so for this game `retail_tone.wgsl` takes the square root and skips Skate
3's curve, and `retail_exposure.wgsl` measures what the game measures. `private/exposure.json` holds the game's loop (0x8273E7F0:
target 0.3, damping 0.2, range 0.89 to 1.31, `plain` true) and `render-parameters.json` the 1.7 squared (`rendering.lit_scale`).
Other games have neither and draw as before. What the bright pass measures, and how the last passes fit together, comes from
Skate 3 Remaster ([MIT](../licenses/skate-3-remaster-MIT.txt), Copyright (c) 2026 Skate 3 Remaster contributors).

NOT RETAIL YET: the bloom itself, the two grade sets, lens warp, vignette, grunge, depth of field and motion blur; trees keep
Skate 3's light.

### Films

`skate1_films.py` adds the first Skate's 32 filming missions to `challenges.json` (family `anywhere_films`; `he_u1_film01`, the
only one with a place, is in `films`). Checked in the program and the challenge script:

- 30 seconds (Rolling Rehab 15), three seconds before it starts, two before the replay. Goals latch one by one, in any order;
  points add up over every line landed. All goals met wins at once, except in Rolling Rehab, which runs its whole clock
  (`full_time`). A bail or the end of the clock loses (`ends_on_loss`).
- A measured goal rounds each value to a whole number. "One" compares that number, "total" adds those above zero.
  Lengths are in meters and air time in seconds. A jump must be longer than its goal, not equal to it.
- Three tricks in order must follow each other directly within a line [the reset between lines is inferred].
- Six films have to stay in a no-skate zone: `stay_in_area` names the painted area of `<map>.guards.bin`, and leaving it loses.
  The script's rule is read; that it uses this same painted layer is inferred. With the living world off there are no painted
  areas and the rule is not checked.

**The film menu** (`skate1_films.rs`): RB shows the first film still to do with its goals, RB again the next one, and Y films it
where the skater is. It closes 5 seconds after the last press (0x82369128; `FilmMenu::seconds`). The original offers only the
films the story has open; here those come first and the other unfinished ones follow, since parts of the story are missing.
The goal list and the clock are the game's own movies (`objectivehud` with its class in `hudobjective`, and `timerhud`), driven
by the calls its film overlay makes. The shop sign by side of the story (`he_`, `ah_`) is inferred.

NOT RETAIL YET: the camera frame around the replay, the messages for a win or a loss, and the sounds of the menu.

### Lessons

`skate1_lessons.py` adds the four lessons (Flickit!, Pushing & Timing, Air & Grabs, Grinds) as `tutorials` rows, so Skate 3's
lesson runner plays them one goal at a time. Checked in the challenge script:

- Flickit!: three pushes, an ollie, an ollie higher than 0.6 m, a flick to each side and a shuvit to each side. Which trick a
  side asks for depends on the lead foot: a flick to the right is a heelflip for regular and a kickflip for goofy [that the
  script's reversed flag is the lead foot is inferred].
- Pushing & Timing: land on one of the two ledges, which are in the lesson's own mission file.
- Air & Grabs: more than 0.75 s in the air, a grab held for more than 0.1 s, more than 178 degrees of spin, a tweaked grab.
- Grinds: two grinds longer than the disc's 0.1 m.

NOT RETAIL YET: the controller picture, the filmer's words, leaving the lesson's area or standing idle.

A lesson is offered at its own place with D-pad Up (`offered` in its row), like every other challenge.

### Recorded runs

`skate1_paths.py` rewrites the 1,531 runs of `aipaths.big` (64 sets: races, jams, S.K.A.T.E., follow missions) into Skate 3's
record layout under `living_world/challenge_paths`, so the riders' own decoder plays them. Checked against the disc and the
program: both games record 60 steps a second, and trick numbers 0 to 138 mean the same trick in both. The original keeps a
trick's turn in degrees, Skate 3 in half turns. A tweaked grab in the lessons is the right stick past the disc's 0.25.

NOT RETAIL YET: a recorded flip of the body is not carried over (the sign of its angle is not known).

### Riders

`skate1_riders.py` writes the 120 AI skaters with their 104 profiles (tricks they like, how often they land) as
`skater_profiles.json`, and the city's 3,350 free skating runs as `skater_paths`. The profiles use the same fields as Skate 3's.
This game has no list of which kinds of run a rider may take, so every rider may take all of them.

`skate1_pros.py` builds the riders' 39 models from `marquee.big` as `private/riders/<model>.glb`, on the default skater's rig;
`index.json` lists their parts and materials. `NpcSkaterLooks` gives each rider its model; a mod's look comes first. Each model
file says which material a mesh uses. Hair with a separate mask is cut out at half its opacity, lower for faint lashes (our choice).

NOT RETAIL YET: in the game the riders still draw with the plain material, not this game's character shading. Three of its
programs (`characterskineye`, `ropanormalspeccloth`, `hairspec`) are not ported and will use their nearest ported one.

**Free skating** [code `822433C8`, `8223F930`, `8223F6C0`]: three riders skate the city at once. One comes in 60 to 90 meters
from the camera, at least 15 meters from any other, and goes past 120 meters. The game picks a random rider who is not out yet,
then a run nearby; no rider is tied to a kind of run. Eleven of the twelve locals, Eric, Fabio and Shingo are there from the
start. The other 21 come once the career has brought them: a challenge's `u=c:<model>` mark in `career.json` names who it brings
(Danny Way after a jam, Mark Gonzales after following him). `skater_profiles.json` holds them as `city_<name>` with `unlock`,
`start_distance` holds the 15 meters, and `sdk.career.get().story.riders` lists who has been brought.

NOT RETAIL YET: a rider the player has picked as their own skater is left out of the city in the original.

### Follow missions

`skate1_follows.py` adds the three follow missions (Shingo to the school, Freeway to Slappy's, Mark Gonzales) as
`follow_the_leaders` rows for Skate 3's runner. Checked in the script and the disc: the leader and the skater stand on their own
spots for a second, a three second countdown runs, the mission is won by riding into the destination (the leader does not have
to be there first) and lost when the leader is more than 60, 70 or 80 meters away. No trick has to be copied.

NOT RETAIL YET: the second line of the goal list (stay within N meters), the spoken warnings when the leader gets away, the scene before the mission. A bail does not lose the mission
[the script has no rule for it].

### Pro challenges

`skate1_pro_challenges.py` adds the 17 pro challenges [script; data] to the `films` list as `pro_challenges`: missions with goals
and a boundary but no clock, which Skate 3's film runner already plays. Each has a kind in its row
(`Hash_DD99E1D18AB9CF2B` plus one) and all share one set of scripts. Its volumes are in its own arena in `missions.big`.

| Kind | A line wins it when | Challenges |
|---|---|---|
| 1 | it touched every spot volume and scored the points | Chalmers, TK, Hsu, Gallant |
| 2 | it touched every spot and held one grind of the given length (`ProGrindMeasurement`) | Duffy |
| 3 | it rode the block, jumped the gap and landed (three spot volumes, listed as three goals) | Busenitz, Cole |
| 4 | as 1, with the row's tricks in a row (`Hash_E2A0955F2FDD33B4`: four names, each a trick or a class) | Rattray, Dyrdek, P-Rod, Dill, Haslam, McKay, PJ |
| 5 | as 1, while a guard chases the skater | Smith |
| 6, 8 | several landed lines under one line timer touched all, or `ProTrickLineSpotRequirement`, of the spots | Ali, Carroll |

Kinds 5, 6 and 8 use checks of ours next to Skate 3's: `ObjectiveGameInfo.IsChased`, `ObjectivePoints.GetLineTimerScore`,
`ObjectiveTrigger.EnteredVolumeInLine` and `GetNumVolumesEnteredInLine`. A landed line joins the running line timer
[code `827ABCB0`: the timer runs while its time is above zero]; its end drops the score and the spots. A bail only
costs the line. Manuals hold a line together everywhere. Five seconds outside the boundary start the challenge again. The goal
text is not in the row: the game picks it by the challenge's name [code `8233F668`]. The row's own scoring boundary is never asked for, and
Cole's names one that is not on the disc.

NOT RETAIL YET: the pro does not stand at the sign-up place, the talk before the start is missing, and kind 3's goals tick off
together at the end of the ride instead of one by one.

### Death races

`skate1_death_races.py` writes the seven career races [script; data] as `races` rows, so Skate 3's race runner, its rivals and
their recorded runs play them. The rules of their own are in `gate_clock` (`race_run.rs` `GateClock`):

- The clock starts with the first `CheckPointBonusTime`, and every gate passed adds its own. An empty clock loses.
- First past the finish wins. Nobody else completes the race.
- Gates may be left out. They are counted over the whole race, and one more than `MaxAllowedGateMissing` loses.
- "DIY Slam" is a circuit of three laps. Each lap ends on the start line, which gives the first time again, and a rider may cut
  from the end of one lap into the next.

| Race | Rivals | Gates | Laps | Clock at the start | Gates to leave out |
|---|---:|---:|---:|---:|---:|
| Race to Slappy's | 3 | 20 | 1 | 20 s | 100 |
| Hell's Bowels | 4 | 13 | 1 | 15 s | 100 |
| Dead End Bomb | 4 | 22 | 1 | 15 s | 100 |
| Miss The Bus | 4 | 19 | 1 | 10 s | 100 |
| The Burbs to the Zen | 4 | 24 | 1 | 20 s | 30 |
| Old Town Massacre | 3 | 35 | 1 | 30 s | 100 |
| DIY Slam | 2 | 8 | 3 | 15 s | 3 |

A rival is a named rider or a pick from a group (`competitors` kind 1 with a `pool`); nobody is picked twice. The makers' own
test rows are left out.

NOT RETAIL YET: the rivals line up 1.2 m apart beside the player (the disc names one start only), the messages for a passed and a
missed gate are missing, and `TimeLimit`, which three rows have next to the clock, is not used.

### Games of S.K.A.T.E.

`tools/older_games/skate1_skate_games.py` writes `skate_games` rows; `skate_core::challenges::skate_run` holds the rules and `skate_game_host.rs` plays them. All 18 games convert.

| Rule | Where it is from |
| --- | --- |
| The opponent sets first and keeps setting until a set fails; a missed copy costs a letter, five lose | the disc's game script |
| Only a line that begins with a flip or an air counts | the disc's game script |
| A copy needs the same trick and the same number of half turns, either way round | the disc's game script |
| A set may not repeat one of the last three, unless its spin differs | 827AB400 -> 82343270 (three entries of trick and half turns) |
| The player's trick has to touch every spot volume of the game | the disc's game script |
| Attempt time, time outside the area, letters, places | the game's row |

Opponents ride the recorded runs of their game (`ch_<id>`). A setter takes a run of the current round whose first trick may be set, a follower one that begins with the trick to copy. Whether they land it is the landing roll they already have from their rider profile (8223E7F0 in this game: the trick's difficulty and the spin lower the chance).

NOT RETAIL YET: the trick panel (`hud_skate_challenge_overlay`), so the trick is named under the message; the follower starting in the setter's stance (`AI.SpawnSkaterRegular` before the placement); the camera angle of an opponent's turn, which the script picks at random (`Camera.SetGameplayCamera`).

The view follows the opponent on its turn and returns to the player for theirs (`ChallengeManager.SwitchCamera`). In the first game against Shingo the waiting place is the start itself, so whoever waits takes the riding one's waiting place instead. Riders are named by the game's own texts (`skate1_riders.name_id`).

Test run: `SKATE_GAME=he_u1_skate01`.

### Starting places

A start locator in the city stream's location table (section kind 0xEB0009) can list places, one for each rider; the player takes the first. Without a list, or past its end, rider n stands 5 m x n behind the locator (827C09A0, 827C0B90, 823D8DF0). Every mission converter reads its start through `spots.spawn` / `spots.places`; the sign-up marker stays at the locator itself. The seven death races have no list, so their rivals line up 5, 10 and 15 m back.

### Jams and best trick

`skate1_contests.py` writes the five jams and four best trick contests [script; data] as `contests` rows for Skate 3's contest
runner. A jam round adds up every line of each rider. A best trick round keeps the best line that touched the round's spot; each
round has its own spot, area and start. First place gives one point less than there are riders, each place below one less, a tie
the same. The points of all rounds decide, and a tie for first wins.

| Contest | Kind | Rounds | Riders |
|---|---|---|---:|
| Bowl Control | jam | 2 of 105 s | 3 |
| Boom Slang! | jam | 2 of 60 s | 3 |
| Clean da Pipes | jam | 1 of 120 s | 4 |
| Poolside Chill | jam | 1 of 120 s | 3 |
| Jubba Jingle Jam | jam | 1 of 120 s | 4 |
| Rail Fest | best trick | 3 of 90 s | 4 |
| Preparation B | best trick | 3 of 120 s | 3 |
| Matrix Madness | best trick | 3 of 90 s | 4 |
| Community Spirit! | best trick | 3 of 90 s | 4 |

A round names the recorded runs its rivals may take (`RoundPaths`). This game's run names follow other rules than Skate 3's, so
setup writes the runs' own ids (`id:<32 hex digits>`). "Boom Slang!" has nine areas that count as one (`more_boundaries`).

NOT RETAIL YET: the announcer and the tricks he calls for cash are missing, the time outside the area is Skate 3's, and the X
Games contests (`fp_pe_...`) have rules of their own and are left out.

### Messages, clock and distance

`centralhud` shows "Go!", "CHALLENGE COMPLETE!" and a red "CHALLENGE FAILED!" for six seconds (`central_messages` of the row).
The film clock counts down as `:30` and turns red near the end. Follow missions show the distance to the leader in the clock's
place, in feet or meters by the player's setting, red from 0.6 of the allowed distance [code `8243B818`, `8243B5A0`].

Outside the boundary the message counts "Return to Challenge Area: 5" down (`return_to_area`) and goes once the skater is back.
Inferred: the text is the disc's (`ID_COMMON_MISSION_LEFT_AREA_WARNING`), the code that picks it is not read.

### Trick names

[code `824725E8` on, `scoring_runtime/display.rs` `compose_first`] The first Skate writes its own cab words: a fakie half turn is
"FS HALF-CAB" or "BS HALF-CAB", more is "FS CAB 360". Degrees follow only air and its trick types 1, 2 and 4, spins are named the
same for both stances, and there is no Miracle Whip. The score under the name goes back to 0 once the line is over.

### Career

`skate1_career.py` writes `private/career.json` from `data/progression/progress.sp`: for each of its 167 records what has to be
finished first, the points needed and given for both sides of the story, and the cash. A challenge opens when **(A or B) and
C** are finished and both point counts are reached; a name without a record of its own asks for nothing. Points count on the
first win only, cash on every win. `skate1_career.rs` keeps the progress in `profiles/local/story.json`, and mods read it as
`sdk.career.get().story`.

It locks nothing yet: games of S.K.A.T.E., races and jams between the others are missing, so locking would hide much of the city. Sponsor cash is not paid yet.

### The first Skate's people

`skate1_people.py` and `skate1_people_models.py` write `private/living_world/` in the form the living world reads
([doc 26f](26f-living-world-peds.md)): 20 of the disc's 21 pedestrians with two detail levels, their 555 animations
(`pedestriansDB.abin`, codec word 1, laid out like the skater's bank), the behavior graphs, and the census painted on the city:
which people live where and how many at once. Records keep the disc's names, so a mod can change one.

Its cars are described [above](#walking-on-the-sidewalks). `Mike_Photographer` has no hair texture and is left out.

### The first Skate's security guards

Guards run the disc's own `Security` state graph (`skate1_guard.rs`, one operation per name in the graph, each with its address in
the program). A guard stands at its post, looks for you, warns you, and chases you when you stay.

- **The place it guards** is painted on the city: layer `livingworld_security_guard_areas`, written to
  `private/living_world/<map>.guards.bin` (a census grid with 2 m cells). `NoSkateZone_Area` and `HighAlert_Area` are the places,
  `..._Buffer` the strip around them. A guard takes the name painted where it stands (program 0x82505ea8). In a `HighAlert_` place
  it chases without a warning.
- **Its route**: the disc has nine lists of guard points (`HP_SG01`, ...), all in guarded places; setup writes them to
  `<map>.guards.json` and one guard walks each (`guard_posts.rs`). Mods: `living_world` tuning, `ped_brain.guards`, `guards_near`
  (90 m), `guards_far` (130 m).
- **Sight**: 25 m within a half angle of 17.7 degrees. The graph says 60, which the program reads as radians without the sign
  (0x824CD328); 120 is 35.5 degrees and 180 is 53.2. A wall between the guard's eyes and you hides you.
- **Hearing**: points you make, up to 75 m away (0x824D4830); the graph's own limit of 40 m decides whether it reacts.
- **Chase**: 1.8 m/s faster than you. It gives up when it has not seen you for 8 s or you left the place and its buffer. After
  20 s it is tired once you are within 5 m (0x8253CCE0), and rests 7 s.
- **Takedown**: seven moves (program table 0x830A8530), picked at random among those that reach you; a missed dive may make it fall.
  A dive hits when any part of the guard's posed body touches you (`ped_body::touches`), as the original's contact does.
- **Music**: the chase music (event 0x37ED89) starts with the first guard after you; being caught plays 0x945272, getting away
  0xB9B8F8 (program 0x822BB3C8).

NOT RETAIL YET: how the program brings guards into the city was not found (no crowd record lists them), so one guard per route, the
distances, and walking the points in their order, round or back and forth, are ours; in the original a hard landing is heard too. What sets a
forced end of a chase is not known. The clips of the last resort takedown are ours, as is the 0.5 m at which a guard has reached a
point. The chase music follows the number of guards after you, not the graph's own request (`SuggestMusicState`).

Seen in the game at two places: a guard walks its route, warns twice, chases, takes the skater down, taunts and goes back; in the
high alert place it chases at once. Not seen: getting away from one.

### Settings the first Skate does not have

`skate1_rows.py`. A value the disc has is never changed. A missing one comes from the disc's own field with the same meaning, or
is neutral: 1 for a multiplier, 0 for an added effect, a limit play never reaches. No value is taken from another game.

These are inferred and may feel different from the original: the body's spin in the air (the disc's top spin speed and input curve), and a bail's length (only the disc's
longest time ends it).

**Grind friction on surface 13:** the first Skate's program has no case for it (0x8268F2D0) [code], so it gets the common friction, 1.3.
Skate 3 uses 1.7. Setup writes `Material13Friction` into `physics_grinds`; a game without the setting keeps 1.7. Skate 2 is not checked yet.

### The first Skate's animations

`animationDB.abin` has one bank where Skate 2 and 3 have two (`OnBoard`, `OffBoard`). The skeleton is the same 36 bones in
the same order; the reference pose differs. Its records carry codec word 3 (`Codec::Masked`, `RawDecoder::masked`). A part:

| At | What |
|---|---|
| +0x00 | three 64-bit masks, low word first: which bones store a scale, a rotation, a translation |
| +0x18 | bit 31 rotations are floats, bit 30 translations are shorts, bits 7 to 24 bytes per frame, bits 1 to 6 bones less one |
| +0x1C | offset of the frames from the part |
| +0x20 | one weight per bone, only in channel clips |

Every frame is stored whole: scale as three floats, rotation packed in 32 bits (as in
[raw clips](31-retail-menus.md#raw-packed-rotation)), translation as three shorts over 8191. The trajectory keeps float
translations.

Checked on the disc: all 1,430 clips (44,056 frames) decode, every rotation has length 1, and every part's frame size
equals what its masks ask for (`crates/skate-data/tests/skate1_animation.rs`, with `SKATE1_ASSETS` set).

## Open

- Color by area: the sky's brightness and sun size per area; a mod's own cube files; a mod's changes to single rows
  (cube, fog, exposure, bloom); a cube on a map without a grading file.
- Color by area, to compare with the real game: the exposure hold, and the bloom's strength (that project halves the two
  levels as too bright; ours are the disc's).

- The glare's brightness over a bright background (retail adds it to the finished picture, the engine before the tone curve).
- Walking: the speeds are Skate 2's targets, not measured from its clips; sliding down steep ground is off.
- Walking animations: foot placement, stairs, slopes and the spot turn are missing.
- Menus: the Challenge Map's challenges, place icons, zoom and crosshair size; the Trick Guide's skater, which button help each settings page names.
- The Skate 2 skater's shading (`skate2_shading.py`, `skate2_character.rs`): decals, dirt, fog and the map that bends the sun's
  direction are missing, and his hair is also shadowed by himself.
