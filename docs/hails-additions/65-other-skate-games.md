# 65. Skate 2 and skate.

In progress. The goal is every Skate game from the player's own disc, each playing like its own original: first
Skate 2 and skate. for Xbox 360, then the PlayStation 3 versions. Free skate comes first.

## How it fits

- Each game gets its own converted folder, so a player can have one game or several, and Skate 3 stays as it is.
- Mods already name the game they are for ([doc 61](61-game-specific-mods.md)).
- The launcher already recognizes each game ([doc 63](63-launcher-games.md)).

## State

| Part | Skate 2 |
|---|---|
| Setup | `py -3.13 -m tools.older_games.setup --source <disc> --base <data folder>` converts the disc into its own `skate2` folder, apart from Skate 3's. The launcher does not start it yet. |
| City (New San Vanelona) | Loads and plays from a converted map: 8.2 million triangles drawn, 4.6 million in the collision. |
| Surfaces | Skate 2's own world shading, below. |
| Sky, color by area | The disc's dome, colors and sun; each neighborhood's own look, below. |
| Riding and walking values | The disc's own, [below](#settings-skate-2-does-not-have). The game starts and rides on Skate 2's files alone: pushing, turning, stepping off and jumping are checked, and so are an ollie, a kickflip and a heelflip. Grinds are not. |
| Sound | Skate 2's own recordings and settings, [below](#sound). Speech, menu stings and music are not converted. |
| Score display, session marker | Skate 2's own movies. |
| Pause menu | Skate 2's own, with its own Challenge Map, Game Settings and Trick Guide, [below](#pause-menu). The map lists places only, no challenges. |
| City pieces | The GvR course and the outside of the Training Facility are mission packages on the disc (missions.big); setup draws them into the city (`skate2_map.PIECES`). The disc's other packages for spots that change with the story are their locks, gates and building sites; the city here is the unlocked one. |
| Places | The 37 city places the game lists on its Challenge Map and in free skate, from the vault and globallocators.big (`tools/older_games/skate2_places.py`); the Training Facility is its own world and is not converted. |
| Skater | Still Skate 3's. |

## Starting it

`skate3rust --game skate2 [--source <disc image or folder>]` (`crates/skate-game/src/setup/older.rs`). The first start converts the
disc into `data/skate2`, with the progress on the start screen; later starts need no `--source`. `release.json` carries the
converters' version (`older_games`): files from an older version still play, and the PC menu offers Refresh Game Files.
`tools/setup.py --game skate2` runs the same conversion by hand and refuses a disc of another game. The launcher lists Skate 2
and does not start it yet.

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

## Open

- Color by area: the sky's brightness and sun size per area; a mod's own cube files; a mod's changes to single rows
  (cube, fog, exposure, bloom); a cube on a map without a grading file.
- Color by area, to compare with the real game: the exposure hold, and the bloom's strength (that project halves the two
  levels as too bright; ours are the disc's).

- The glare's brightness over a bright background (retail adds it to the finished picture, the engine before the tone curve).
- Walking: the speeds are Skate 2's targets, not measured from its clips; sliding down steep ground is off.
- Walking animations: foot placement, stairs, slopes and the spot turn are missing.
- Menus: the Challenge Map's challenges, place icons, zoom and crosshair size; the Trick Guide's skater, which button help each settings page names.
- Everything listed as Skate 3's in the table.
