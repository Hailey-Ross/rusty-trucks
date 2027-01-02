//! The disc's PathFinder graphs (data-gated, never committed): `SKATE3_MPF_DIR=<disc>/data/audio/music`;
//! run with `cargo test -p skate-audio --test pathfinder -- --ignored`. Expected values: research b1016.
use skate_audio::music::pathfinder::format::{Graph, Kind};
use skate_audio::music::pathfinder::stream::Stream;

fn graph(name: &str) -> Graph {
    let dir = std::env::var_os("SKATE3_MPF_DIR").expect("set SKATE3_MPF_DIR");
    Graph::parse(&std::fs::read(std::path::Path::new(&dir).join(name)).unwrap()).unwrap()
}

#[test]
#[ignore = "requires the disc's music graphs"]
fn the_three_graphs_parse_with_their_counts() {
    for (name, nodes, events, vars, samples, slot) in
        [("game.mpf", 1210, 15, 8, 1074, 1), ("ipod.mpf", 2116, 3, 3, 1380, 2), ("world.mpf", 5873, 5, 2, 5725, 0)] {
        let g = graph(name);
        assert_eq!((g.nodes.len(), g.events.len(), g.vars.len(), g.durations.len(), g.slot), (nodes, events, vars, samples, slot), "{name}");
    }
    let ipod = graph("ipod.mpf");
    assert_eq!((ipod.entries(1).len(), ipod.entries(2).len()), (46, 46));
    assert!(ipod.events.iter().any(|e| e.id == 0x0416_D750 & 0xFF_FFFF));
}

#[test]
#[ignore = "requires the disc's music graphs"]
fn ipod_track_one_plays_segments_1_to_30_then_stops() {
    let g = graph("ipod.mpf");
    let mut s = Stream::new(&g, 1);
    assert!(s.set_var(&g, "ipod", 1));
    assert!(s.post(&g, 0x0416_D750));
    let walk: Vec<u32> = std::iter::from_fn(|| s.next_segment(&g)).take(100).collect();
    assert_eq!(walk, (0..30).collect::<Vec<_>>(), "bank segments 0..29 = subsongs 1..30");
    assert_eq!(s.callbacks, [(100, 1)]);
    // Track 2 starts at its own entry.
    let mut s = Stream::new(&g, 1);
    s.set_var(&g, "ipod", 2);
    s.post(&g, 0x16D750);
    assert_eq!(s.next_segment(&g), Some(30));
}

#[test]
#[ignore = "requires the disc's music graphs"]
fn chase_and_race_starts_pick_their_sections_for_every_seed() {
    let g = graph("game.mpf");
    let (chase, race) = (g.var("chasesection").unwrap(), g.var("racesection").unwrap());
    for seed in 1..200u32 {
        let mut s = Stream::new(&g, seed * 7919);
        assert!(s.post(&g, 0x1335A0));
        assert!((1..=4).contains(&s.vars[chase]), "chase section {} (seed {seed})", s.vars[chase]);
        let first = s.next_segment(&g).expect("chase music plays");
        let node = s.node.unwrap();
        assert!(matches!(g.nodes[node as usize].kind, Kind::Audio(_)) && g.nodes[node as usize].section == s.vars[chase] as u8, "seed {seed}: segment {first}");
        let mut s = Stream::new(&g, seed * 104_729);
        assert!(s.post(&g, 0x3BE42D));
        assert!((5..=12).contains(&s.vars[race]), "race section {} (seed {seed})", s.vars[race]);
        assert_eq!(s.control, 76);
        assert!(s.next_segment(&g).is_some(), "race music plays (seed {seed})");
    }
}

/// Research music-pathfinder-actions.md: of the wait / sync / ramp / pause / stop actions (types 2, 3, 5..7, 15..18)
/// only two waits occur on the disc: game.mpf's escape event 0xB9B8F8 and world.mpf's DJ end event 0x5B4DEF.
#[test]
#[ignore = "requires the disc's music graphs"]
fn only_two_waits_occur_and_no_sync_ramp_pause_or_stop() {
    use skate_audio::music::pathfinder::format::Action;
    for (name, waits) in [("game.mpf", vec![0xB9_B8F8u32]), ("ipod.mpf", vec![]), ("world.mpf", vec![0x5B_4DEF])] {
        let g = graph(name);
        let mut found = Vec::new();
        for e in &g.events {
            for a in &e.actions {
                match a {
                    Action::Wait(_) => found.push(e.id),
                    Action::WaitSync(_) => panic!("{name}: sync wait in {:#x}", e.id),
                    Action::Unknown { kind, .. } if matches!(kind, 5..=7 | 15..=18) => panic!("{name}: type {kind} in {:#x}", e.id),
                    _ => {}
                }
            }
        }
        assert_eq!(found, waits, "{name}");
    }
}

/// `SKATE1_MPF_DIR` / `SKATE2_MPF_DIR`: the same folder of the older games' discs.
#[test]
#[ignore = "requires the older discs' music graphs"]
fn the_older_games_soundtracks_play_on_the_same_graphs() {
    for (var, songs, segments) in [("SKATE1_MPF_DIR", 68, 1376), ("SKATE2_MPF_DIR", 52, 1040)] {
        let dir = std::path::PathBuf::from(std::env::var_os(var).unwrap_or_else(|| panic!("set {var}")));
        for name in ["game.mpf", "world.mpf"] {
            let g = Graph::parse(&std::fs::read(dir.join(name)).unwrap()).unwrap_or_else(|e| panic!("{var} {name}: {e}"));
            if name == "world.mpf" && var == "SKATE1_MPF_DIR" {
                // The garage band and the four DJ mixes play in San Vanelona's zones; no zone names a location song.
                for (piece, event, values, used) in [("gb", 0xE33E59, 0..=1, true), ("dj", 0xBAEADB, 1..=4, true), ("loc", 0x598071, 1..=36, false), ("quadpart", 0x724088, 1..=29, false)] {
                    let mut silent = Vec::new();
                    for value in values {
                        let mut s = Stream::new(&g, 1);
                        assert!(s.set_var(&g, piece, value) && s.post(&g, event), "{piece} {value}");
                        if s.next_segment(&g).is_none() {
                            silent.push(value);
                        }
                    }
                    eprintln!("SKATE1 {piece}: silent {silent:?}");
                    assert!(!used || silent.is_empty(), "{piece} {silent:?}");
                }
            }
            if name == "game.mpf" {
                // The chase, its two endings, the race and its two: the first Skate starts a chase with another event.
                let chase = if var == "SKATE1_MPF_DIR" { 0x37ED89 } else { 0x1335A0 };
                for event in [chase, 0x945272, 0xB9B8F8, 0x3BE42D, 0xC17631, 0x88B48E] {
                    let mut s = Stream::new(&g, 7);
                    s.set_var(&g, "numchasers", 1);
                    assert!(s.post(&g, event), "{var} {event:X}");
                    if event == chase || event == 0x3BE42D {
                        assert!(s.next_segment(&g).is_some(), "{var} {event:X} plays");
                    }
                }
                assert_eq!(g.events.iter().any(|e| e.id == 0x1335A0), var == "SKATE2_MPF_DIR");
            }
        }
        let g = Graph::parse(&std::fs::read(dir.join("ipod.mpf")).unwrap()).unwrap_or_else(|e| panic!("{var} ipod: {e}"));
        assert_eq!((g.entries(1).len(), g.durations.len()), (songs, segments), "{var}");
        let mut heard = std::collections::BTreeSet::new();
        for song in 1..=songs as i32 {
            let mut s = Stream::new(&g, 1);
            assert!(s.set_var(&g, "ipod", song) && s.post(&g, 0x16D750), "{var} song {song}");
            let walk: Vec<u32> = std::iter::from_fn(|| s.next_segment(&g)).take(200).collect();
            // Twenty pieces in order; the first Skate's song 8 then starts over (the game's sequencer ends it there).
            let first = (song as u32 - 1) * 20;
            assert!(walk[..20].iter().copied().eq(first..first + 20), "{var} song {song}: {walk:?}");
            assert_eq!(walk.len() > 20, (var, song) == ("SKATE1_MPF_DIR", 8), "{var} song {song}");
            assert!(heard.insert(walk[0]), "{var} song {song} starts like another");
        }
    }
}
