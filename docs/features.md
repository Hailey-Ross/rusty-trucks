# What's in Rusty Trucks

[Back to the README](../README.md)

Rusty Trucks plays three games on one engine: [skate.](#skate), [Skate 2](#skate-2) and [Skate 3](#skate-3), each from your own Xbox 360 disc. This page shows what works in each one.

Everything here is in the `hails-additions` build, and the [release notes](https://github.com/Hailey-Ross/rusty-trucks/releases/tag/hails-additions) go into detail. The links under each part go to the full write-up: how the original game does it, how it was found, and what's still missing.

## At a glance

| | skate. | Skate 2 | Skate 3 |
|---|:---:|:---:|:---:|
| Skating around its city | Yes | Yes | Yes |
| Its own skater, riding and sounds | Yes | Yes | Yes |
| Its own score display and menus | Yes | Yes | Yes |
| People on the streets | Early | Early | Yes |
| Traffic | Early | Early | Yes |
| Career and challenges | Early | Not tested | Yes, still growing |
| Music and speech | Early | Early | Yes |
| DLC | Not yet | Not yet | Yes |
| Example mods | Not yet | Not yet | Yes |

## In every game

- **It's that game.** The city, the skater, the riding, the sounds, the score display and the menus come from the disc you put in. Each game keeps its own converted files, settings and saves.
- **One launcher.** It finds your games, gets them ready, starts them and keeps the engine up to date.
- **Mods and the overlay** (Guide / F1 / Esc) are part of the engine, so they're there whichever game you start.

More: [installing](installing.md), [the launcher](hails-additions/63-launcher-games.md)

## skate.

<p align="center">
  <img src="images/screenshots/skate-heelflip.jpg" alt="A heelflip in San Vanelona, with the first Skate's score display" width="500">
</p>

**Very early.** Skate around San Vanelona as the first game's skater, with its light, sounds, score display and menus. People walk the sidewalks and cross at the crosswalks, cars drive on the roads, and security guards patrol the places where you're not supposed to skate: they warn you, then they chase you. The soundtrack plays, and so do the DJs and the garage band around the city. The story has started: 32 films (press **RB**, then **Y**), lessons, follow missions, pro challenges, death races, jams, best trick contests and games of S.K.A.T.E. against Shingo, Eric and the pros. Local skaters ride around the city too. All of this is fresh and barely played. Some things will look or feel wrong.

How to start it: [Installing: the details](installing.md#skate-2-and-skate). More: [how it works and what's missing](hails-additions/65-other-skate-games.md)

## Skate 2

<p align="center">
  <img src="images/screenshots/skate2-gvr.jpg" alt="Rolling past a ramp in New San Vanelona" width="500">
</p>

**Very early.** Skate and walk around New San Vanelona with Skate 2's skater, sounds, score display and menus. People walk the sidewalks and talk to each other, and cars drive on the roads, though they can still drive through people. The soundtrack plays, and DJ music plays at its places in the city. The challenges are in but not tested. Some things will look or feel wrong.

How to start it: [Installing: the details](installing.md#skate-2-and-skate). More: [how it works and what's missing](hails-additions/65-other-skate-games.md)

## Skate 3

<p align="center">
  <img src="images/screenshots/skate3-downtown.jpg" alt="Skating downtown in Skate 3" width="500">
</p>

**The furthest along.** University, Downtown, Industrial and the parks, with the parts below.

### A living world

NPC skaters riding Skate 3's recorded lines, pedestrians going about their day (benches, phone calls, warnings, chases) who stop to watch and cheer when you skate well, traffic you can skitch, and props you can push, carry and grab.

More: [overview](hails-additions/26a-living-world-overview.md), [NPC skaters](hails-additions/26c-living-world-npc-skaters.md), [pedestrians](hails-additions/26f-living-world-peds.md), [traffic](hails-additions/26h-living-world-traffic.md), [props](hails-additions/26i-living-world-props.md)

### Menus

The pause menu, Game Settings, the Trick Guide with its 3D demo, Extras with cheat codes, Skate Profile and the Challenge Map.

More: [menus](hails-additions/31-retail-menus.md)

### Free Play

Spawn Skater (play as someone else, or call up to three skaters to ride with you), traffic and pedestrian density, and the HUD minimap.

More: [menus](hails-additions/31-retail-menus.md), [living world population](hails-additions/26b-living-world-population.md)

### The loading screen

Skate 3's tips screen, with Coach Frank and your career stats, while a map loads.

More: [menus](hails-additions/31-retail-menus.md)

### Instant replay

The last 90 seconds of the whole world with sound, the replay editor, and Save to PC.

More: [replay](hails-additions/37-instant-replay.md)

### Your DLC

The DLC maps, Challenge Map folders, skate.Park layouts and teleporters from the packs you own.

More: [DLC](hails-additions/38-dlc-support.md), [skate.Park layouts](hails-additions/39-skatepark-layouts.md)

### World shading

Skate 3's lightmaps and shaders for fences, signs, billboards, traffic lights and trees, and props that sit in a building's or bridge's shade the way they do in Skate 3. New and not play-tested yet: Skate 3's glow around bright spots, and shirts, jackets and hair that move as you skate.

More: [world shading](hails-additions/35-world-shading-parity.md), [fences](hails-additions/32-transparent-fences.md), [glow](hails-additions/55-bloom.md), [clothes and hair](hails-additions/54-cloth.md)

### Audio

Skate 3's audio engine, ported natively, with audio modding.

More: [audio](hails-additions/11-audio.md), [world audio](hails-additions/15-world-audio.md), [audio modding](hails-additions/16-audio-modding.md)

### Music

Skate 3's soundtrack from your disc, the Music Player (Playlist Mode or Interactive Mode with the map's music zones and race music), and Custom Music to play your own songs.

More: [audio](hails-additions/11-audio.md), [menus](hails-additions/31-retail-menus.md)

### Stream-safe mode

- For streaming and recording.
- In the launcher, go to **Tools** and press **Stream-safe mode**: it downloads free-to-use music (every artist credited), plays it instead of the soundtrack, and writes a `CREDITS.txt` you can paste into your stream or video description.
- The Music Player lists those songs so you can pick one or turn some off, and the Guide / F1 / Esc menu gets a **Skip Song** button while they play.

More: [stream-safe music](hails-additions/46-stream-safe-music.md)

### Career mode and challenges

Still being built, and on by default. You can switch it off in the Opt-Ins.

- **What you can play:** own the spot, races, contests, follow the leader, films, photo shoots, 1-Ups, Hall of Meat and all 12 Skate 101 tutorials, signed up for the Skate 3 way (D-pad Up, or Sign Up on the Challenge Map), with the career, your team and the Skate Profile page.
- A new career starts like Skate 3's: the intro movie, Press Start and the welcome (difficulty, camera, team name, Coach Frank, the preset skaters).
- Your career photos end up on the magazine page and on billboards around the city, and each lesson opens with Skate 3's demo scene, seen through its depth of field and fisheye lens.

#### Goals and points

- The challenge checklist works like Skate 3's: goals light up in Skate 3's order, ticks appear as you finish them, and counting goals show their count with Skate 3's tick sound.
- Hall of Meat challenges that ask for a points total now add up your bails toward it.

#### Own the lot

- It works the Skate 3 way: sign up for a lot and you get its list of activities (points, gaps, tag the spots, solo shots and trick lists), each with its goals.

#### Team contests and races

- They put you and the teammates you've gathered in your career against the other team, with team scores, team names and the team rows on the leaderboard.

#### Contests and the map

- Team challenges open with Skate 3's team intro scene and end on its team results screen, contests have Skate 3's announcer, and leaving a contest's or activity's area fills the screen with static until you're put back.
- The Challenge Map lists each challenge's objectives the way Skate 3 does.

More: [challenges](hails-additions/42-challenges.md), [career](hails-additions/43-career.md)

### Controller rumble

- Skate 3's own riding rumble, from its rumble data: the wheels on each surface, the trucks and deck, powerslides, braking, landings, knocks to the body, pushing or holding a prop and off-board landings.
- It is off by default: turn on Vibration under **Game Settings** in the pause menu.

More: [controllers](hails-additions/23-input-controllers.md)

### Create-a-Skater

Skate 3's own screen, with the item grids, colors, face presets and shape sliders, tattoos, Edit Style (stance, style, posture, trucks and wheels) and your four gestures, which your skater shows as you pick them.

More: [menus](hails-additions/31-retail-menus.md), [hands](hails-additions/53-hand-poses.md)

### skate.Park building

Start a park empty or full, place and move its ramps, rails and ledges with the Object Dropper, and save your parks (new, not play-tested yet).

More: [skate.Park layouts](hails-additions/39-skatepark-layouts.md), [props](hails-additions/27-dynamic-props.md)

### Characters

Faces that change expression, dirt after a bail, and the pros waiting at their challenges (new, not play-tested yet).

More: [faces](hails-additions/56-faces.md), [dirt after bails](hails-additions/57-dirt-after-bails.md)

### Languages

Menus and HUD in English, French, German, Italian, Spanish or Dutch, with French and German voices, from your own disc.

More: [languages](hails-additions/52-languages.md)

### Opt-ins

Anything that's off by default or not quite Skate 3 lives in one place, the Opt-Ins section of the Guide / F1 / Esc menu.

More: [all write-ups](hails-additions/README.md)

### Given back

The audio engine, water, retail map spawns, trigger volumes, camera angles, SDL3 gamepads, grind bails at rail bends, see-through fences and the retail menus foundation started here and are also part of the original Skate 3 Rust Engine.

More: [all write-ups](hails-additions/README.md)

## Mods

Everything in the engine can be changed from Lua, and every mod is made for one game. The example mods below are for Skate 3. They come with the game and are off until you turn them on in the mods list. The [mod kit](../tools/mod-kit/README.md) starts a new mod for you and checks it for mistakes.

More: [one game per mod](hails-additions/61-game-specific-mods.md), [mod kit](hails-additions/64-mod-kit.md)

### New ramps, made with a mod

**CustomPropsExample** adds eight ramps to the Object Dropper: a wave, a giant skateboard, a ramp on a wrecked car, a volcano, a billboard, a trailer, a barrier and a slice of a pool corner. You can ride, ollie and grind all of them. Turn it on in the mods list, open the Object Dropper and look under **Custom props**. Its files show how to add your own.

<p align="center">
  <img src="images/screenshots/ramp-wave-grind.jpg" alt="Grinding along the top of the wave ramp" width="400">
  <img src="images/screenshots/ramp-giant-board-grind.jpg" alt="Grinding a giant skateboard" width="400">
  <img src="images/screenshots/ramp-car.jpg" alt="Riding over the ramp built on a wrecked car" width="400">
</p>

More: [custom props](hails-additions/59-custom-props.md)

### Your own board, made with a mod

**CustomBoardsExample** changes your skateboard: the deck, its graphic, the griptape and its cuts, the trucks, the wheels and the bearings. Turn it on in the mods list and pick the parts in its settings.

<p align="center">
  <img src="images/screenshots/board-nebula.jpg" alt="The Nebula deck graphic with its moving logo" width="400">
  <img src="images/screenshots/board-monster-mouth.jpg" alt="The Monster mouth deck graphic with gold star screws" width="400">
  <img src="images/screenshots/board-grip-cut.jpg" alt="Black griptape with the Cracked glass cut, teal in the cuts" width="400">
  <img src="images/screenshots/board-standard-bearings.jpg" alt="The board from the side with standard bearings" width="400">
  <img src="images/screenshots/board-slime-bearings.jpg" alt="Green griptape with the Barbed wire cut and the glowing Slime bearings" width="400">
</p>

More: [custom boards](hails-additions/58-custom-boards.md)

### New cars, made with a mod

The first cars that aren't from the disc are driving around the city. They come from **BetterCarsExample**, an example mod that's already in the download: a sedan, a wagon, a hatchback and an SUV, in 26 colors, some shiny and some matte. Turn it on in the mods list to see them in traffic, and open its files to see how to add your own.

<p align="center">
  <img src="images/screenshots/bettercars-city-sedan.jpg" alt="The new blue sedan driving away in the shade of the palms" width="400">
  <img src="images/screenshots/bettercars-city-wagon.jpg" alt="The new dark red wagon coming around a corner, a white SUV behind it" width="400">
  <img src="images/screenshots/bettercars-city-hatchback.jpg" alt="The new dark teal hatchback downtown" width="400">
  <img src="images/screenshots/bettercars-city-suv.jpg" alt="The new blue-gray SUV with matte paint in the sun" width="400">
</p>

## Every OS

Rusty Trucks builds for Windows, Linux and macOS, and the Skate launcher is now one app for all three.

More: [every OS](hails-additions/44-every-os.md)

## Discord status

While you play, your Discord profile says you're playing Rusty Trucks: what you're doing, the map, and for how long, with links to this project. It works through the Discord app on your PC and does nothing when Discord isn't open. Don't want it? Turn off **Discord Status** in the overlay (F1).

More: [Discord status](hails-additions/62-discord-status.md)

## Given back

The audio engine, water, retail map spawns, trigger volumes, camera angles, SDL3 gamepads, grind bails at rail bends, see-through fences and the retail menus foundation started here and are also part of the original Skate 3 Rust Engine.

More: [all write-ups](hails-additions/README.md)
