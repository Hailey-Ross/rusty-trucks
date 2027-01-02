# History and credits

[Back to the README](../README.md)

Rusty Trucks plays skate., Skate 2 and Skate 3. It began as a rewrite of Skate 3 alone, and that's where this story starts.

## The Skate 3 Rust Engine

Before this rewrite existed, **dumbad** spent more than two years reverse
engineering Skate 3 and building the tools needed to understand and work with
it. That meant countless hours digging through undocumented file formats,
animation data, and game interaction systems, then testing those discoveries
in the original game. Much of that work is collected in
[DumbadsSkate3ModdingTools](https://github.com/Ethanw05/DumbadsSkate3ModdingTools),
including tools for custom maps, meshes, collision, challenges, and DLC.

That research laid the groundwork for this project. Chasm later worked on a
recompilation and a custom renderer based on dumbad's earlier renderer work,
before moving into the Rust/Bevy rewrite. The rewrite's development time tells
only part of the story: the knowledge and tools it relies on took years of
work to establish.

The code of the original [Skate 3 Rust Engine](https://github.com/SK8-ENGINE/skate-3-rust-engine) comes from
[chasmlol](https://github.com/chasmlol), [Ethanw05](https://github.com/Ethanw05),
[dylan-gluck](https://github.com/dylan-gluck) and the other people in its
[contributor list](https://github.com/SK8-ENGINE/skate-3-rust-engine/graphs/contributors). Rusty Trucks keeps their
commits and copyright notices.

## Skate 2 and skate.

The other two games build on two more projects. The disc reading tools and the way Skate 2 and skate. light their worlds
come from the [Skate 3 Remaster](https://github.com/daytryan/S3R) project's work
([MIT](licenses/skate-3-remaster-MIT.txt)), and the code that unpacks the game's program follows
[libmspack](https://www.cabextract.org.uk/libmspack/) ([LGPL 2.1](licenses/libmspack-LGPL-2.1.txt)).

## AI usage

AI coding tools were used to develop this rewrite, but none of it would have
been possible without dumbad's extraordinary effort to reverse engineer the
original game. The AI had years of hard-earned research and working tools to
build on. Describing the project as simply “AI rewriting Skate 3” leaves out
the work that made it possible in the first place.

AI helped turn that knowledge into a new implementation; it does not replace
credit for discovering how the game works. This is still a work in progress,
and using original assets or showing working tricks does not mean every
system behaves exactly like the original.
