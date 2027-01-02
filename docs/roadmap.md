# What I'm working on

[Back to the README](../README.md)

Right now the whole project is one push: **make the engine match Skate 3 as closely as possible.** Here's the plan:

- **Use everything on the disc.** I'm listing every file on the Skate 3 disc, checking which ones setup already converts, and closing the gaps. The biggest ones left:
  - [ ] Particle effects: landing dust, sliding dust, rolling pebbles and the deep water splash play now; steam, smoke and the rest of the world effects are next.
  - [x] Contest and challenge courses: setup exports them from your disc and they appear (with collision and rails) when their challenge or contest round starts.
  - [ ] Faces that move: skaters change expression as they ride, and in cutscenes (new, not play-tested yet)
  - [x] Menu and HUD text in French, German, Italian, Spanish and Dutch from your disc (pick one on the language screen at start, or in `data/settings/language.json`; [doc 52](hails-additions/52-languages.md))
  - [x] The language screen at start, like Skate 3's
  - [ ] French and German speech (new, not play-tested yet)
  - [ ] The filmer's lines in film and photo challenges (new, not play-tested yet)
  - [ ] The color grading tables
- **Check what's already there.** I'm going back over everything built so far, mine and other people's, to find the parts that only look right: values somebody picked by eye, or logic that doesn't follow the game's own code. The living world (people, other skaters, cars), the skater's physics, and scoring and challenges come first; camera, audio, graphics, menus, replay, controls and props come after.
- **Career mode and challenges:** every challenge kind plays, and the career runs from Skate 3's intro to its photos and magazine. Next up:
  - [x] Own the lot activities get their real time limits (Rooftop Riot is 5 minutes). Setup was missing them for 145 challenges.
  - [x] Goals like "air over a dumpster"
  - [x] Team challenges: your teammates, team scores, the results screens and the team intro scenes
  - [x] The map tutorial screen, the magazine's text and team logo layers, and the challenge icons on the minimap
  - [ ] A full new career run from "Start your team!" through the first challenge
  - [x] The Challenge Map lists each challenge's objectives
  - [ ] Own the lot: the progress bar, and finishing a whole lot (new, not play-tested yet)
  - [ ] The short videos that open the replay editor and Hall of Meat the first time
  - [ ] The lesson demo camera starting where Skate 3's does
  - [ ] Challenges run Skate 3's own challenge scripts from your disc instead of rewritten copies. Setup already exports the 41 scripts, their data and their value tables, and two opt-ins that are still in test use them: Graph Teleporters, and Graph Challenges for the challenges themselves.
- **NPC skaters:** finishing their landings, spins and grab releases.
- **Lower-end machines** (Steam Deck first, phones and Switch later; [doc 49](hails-additions/49-lower-end-machines.md)): frame-time tests for the game and the launcher on the full PC and on 8 CPUs, and a new way to store textures.
  - [x] Frame-time tests and a first baseline
  - [x] The game sizes its worker threads to the CPUs Windows lets it use
  - [x] Keep map textures compressed the way Skate 3 did on the Xbox instead of unpacking them, on cards that support the newer texture path (DownTown about 88% less texture memory)
  - [x] No single huge texture upload in one frame at start-up
  - [ ] Check the newer texture path on unknown graphics cards before trusting it, and on the Steam Deck and Mac
  - [ ] Packed files for speech and menus, and loading character parts only when needed
- **The other Skate games** ([doc 65](hails-additions/65-other-skate-games.md)): playing skate. and Skate 2 from your own disc, Xbox 360 first, then the PlayStation 3 versions.
  - [x] The launcher starts both Xbox 360 games and gets them ready from your disc (new and very early)
  - [ ] Skate 2: its city, riding, walking, sound, menus, people and traffic are in; sidewalks for the people, music and speech are next, and challenges need testing
  - [ ] skate.: its city, riding, sound, menus and people are in; sidewalks for them, traffic, music and speech are next, and challenges need testing
  - [ ] Skate 3 and Skate 2 on PlayStation 3
- **Further out:** the rest of the Object Dropper (the other popups), and multiplayer.

Every change and its evidence is written up in [`docs/hails-additions/`](hails-additions/README.md). Anything that doesn't match Skate 3 yet is marked "NOT RETAIL YET" there, so you can see exactly what's left.
