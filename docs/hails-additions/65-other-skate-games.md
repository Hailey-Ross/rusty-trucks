# 65. Skate 2 and skate.

In progress (2027-01-01). The goal is every Skate game from the player's own disc, each playing like its own original: first
Skate 2 and skate. for Xbox 360, then the PlayStation 3 versions. Both Xbox 360 games start from the launcher and can be
skated around in; challenges, people and traffic are new and only partly tested, and music and speech are missing.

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
| Sound | Skate 2's own recordings and settings, [below](#sound). Speech, menu stings and music are not converted. |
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
  recording the disc does not have silences only its own sound: wind at speed, the board slide layer. Speech and music are not
  converted.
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

NOT RETAIL YET: San Vanelona has no traffic (its cars use an older recipe version), and people do not follow the sidewalks: the
games make those routes from the road edges and junction corners while they run.

### Skate 2's people and traffic

Skate 2's recipes, models and settings have Skate 3's formats, so `skate2_people.py` and `skate2_vehicles.py` wrap Skate 3's
converters: 38 people and 10 things they carry, 984 waypoint groups (benches, machines, patrols), the people of each district,
and 17 cars with their colors and the reflection cube. Painted areas carry numbers; the game's own table (0x820882B0 in its
program) gives their names. Areas it does not list stay empty.

A census entry names a family of cars (`vehicle_sedan`) where Skate 3 names each car, so each family is opened into its cars
(`sedan01/vehicle_sedan02`) and every entry keeps its share. NOT CHECKED: that the game picks a family's cars evenly.
NOT RETAIL YET: 28 operations of the people's behavior graph are unknown to the engine, and nobody carries anything visible.

Skate 2's `livingworld_stamp_defaultPS` lights people with the map's ambient (nine coefficients, floor 0.036 / 0.04 / 0.042)
times `m_params[5].w`, as its skater's shader does. Skate 3's multiplies one blue color instead, which with Skate 2's 1.0 in
place of 0.275 made skin gray. `Lighting::people_ambient` hands the ambient to `ped_material.wgsl` for Skate 2 only.
NOT RETAIL YET: it is the ambient around the player, not at each person.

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

### The first Skate's people

`skate1_people.py` and `skate1_people_models.py` write `private/living_world/` in the form the living world reads
([doc 26f](26f-living-world-peds.md)): 20 of the disc's 21 pedestrians with two detail levels, their 555 animations
(`pedestriansDB.abin`, codec word 1, laid out like the skater's bank), the behavior graphs, and the census painted on the city:
which people live where and how many at once. Records keep the disc's names, so a mod can change one.

NOT RETAIL YET: not seen in the game; 29 of the pedestrian graph's 44 operations and most of the guards' are unknown to the
engine; traffic has its tables but no cars. `Mike_Photographer` has no hair texture and is left out.

### Settings the first Skate does not have

`skate1_rows.py`. A value the disc has is never changed. A missing one comes from the disc's own field with the same meaning, or
is neutral: 1 for a multiplier, 0 for an added effect, a limit play never reaches. No value is taken from another game.

These are inferred and may feel different from the original: the body's spin in the air (the disc's top spin speed and input curve), and a bail's length (only the disc's
longest time ends it).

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
