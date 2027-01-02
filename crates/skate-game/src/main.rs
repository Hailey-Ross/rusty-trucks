mod brand;
/// A data-gated test whose private inputs are missing prints one `TEST_SKIPPED` line (also appended to the file in
/// `SKATE_TEST_SKIPS` when set) and returns (docs/hails-additions/36-known-test-failures.md#skipped-without-private-inputs).
#[cfg(test)]
macro_rules! test_skip {
    ($($why:tt)*) => {{
        let line = format!("TEST_SKIPPED {}: {}", module_path!(), format_args!($($why)*));
        eprintln!("{line}");
        if let Some(path) = std::env::var_os("SKATE_TEST_SKIPS") {
            use std::io::Write as _;
            // One write per line, so parallel tests do not interleave inside a line.
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                let _ = f.write_all(format!("{line}\n").as_bytes());
            }
        }
        return;
    }};
}
mod autopilot;
mod frame_timing;
mod system_timing;
mod animation;
mod faces;
mod crash_report;
mod crash_context;
mod multiplayer;
mod apt_vm;
mod apt_display;
mod apt_movie;
mod apt_stage;
mod crossbar_host;
mod fe_language;
mod apt_text;
mod apt_scene;
mod apt_imports;
mod hud_challenge;
mod hub_map;
mod hub_menu;
mod hub_menu_host;
mod hud_imports;
mod music_pack;
mod music_playlist;
mod ui_fonts;
mod hud_central;
mod hud_runtime;
mod language;
mod language_select;
mod scoring_runtime;
mod scoring_hud;
mod hud_analyser;
mod hud_manual;
mod manual_connector;
mod hud_hom;
mod animation_pose;
mod app;
mod assets;
mod camera;
mod config;
mod setup;
mod user_settings;
mod map_library;
mod layered_upload;
mod map_render;
mod map_pages;
mod native_store;
mod cpu_threads;
mod map_transition;
mod map_read_ahead;
mod difficulty;
mod custom_difficulty;
mod graph_host;
mod graph_runtime;
mod input;
mod session_marker;
mod physics;
mod skater_animation;
mod verification;
mod performance;
mod profiling;
mod graphics_menu;
mod fe_backdrop;
mod trick_guide_scene;
mod nis_overlays;
mod nis_player;
mod pause_man;
mod cas_host;
mod marquee_preview;
mod retail_menus;
mod prompt_glyphs;
mod popup_host;
mod settings_host;
mod trick_guide_host;
mod trick_guide_natives;
mod replay_menu_host;
mod challenge_map_host;
mod offline_profile_host;
mod reward_summary_host;
mod end_dialog_host;
mod poster_host;
mod objective_titles;
mod welcome_host;
mod extras_host;
mod spawn_skater_host;
mod music_player_host;
mod skater_photo;
mod team_management_host;
mod tips_loader_host;
mod career_stats_host;
mod free_skate_options_host;
mod hud_minimap;
mod text_entry_ui;
mod image_renderer_host;
mod retail_menu_movies;
mod retail_menu_stage;
mod save_tag;
mod rumble;
mod asset_check;
mod startup_loading;
#[cfg(windows)]
mod splash;
/// The splash is a Win32 window (splash.rs); other platforms draw none (or their own, behind these calls).
#[cfg(not(windows))]
mod splash {
    pub(crate) fn show() {}
    pub(crate) fn close() {}
    pub(crate) fn stage(_label: &str) {}
    pub(crate) fn detail(_text: String) {}
    pub(crate) fn warning(_text: String) {}
    pub(crate) fn active() -> bool { false }
    pub(crate) fn refresh_mode(_groups: &[String]) {}
    pub(crate) fn progress(_fraction: Option<f32>) {}
    pub(crate) fn fail(_text: &str) {}
    pub(crate) fn end_refresh() {}
    pub(crate) fn cancel_requested() -> bool { false }
}
mod modding;
mod customiser;
mod board_look;
mod custom_prop_material;
mod custom_props;
mod customiser_parts;
mod dirt;
mod customiser_material;
mod custom_models;
mod teleport_menu;
mod teleporters;
mod career;
mod skate1_career;
mod skate1_films;
mod challenge_objectives;
mod tutorial_run;
mod challenge_records;
mod challenges;
mod challenge_graph_runtime;
#[cfg_attr(not(test), allow(dead_code))]
mod challenge_graph_ots;
#[cfg_attr(not(test), allow(dead_code))]
mod challenge_graph_host;
#[cfg(test)]
mod challenge_graph_ots_diff;
#[cfg_attr(not(test), allow(dead_code))]
mod challenge_graph_tutorials;
#[cfg(test)]
mod challenge_graph_tutorials_diff;
#[cfg_attr(not(test), allow(dead_code))]
mod challenge_graph_activities;
#[cfg(test)]
mod challenge_graph_activities_diff;
#[cfg_attr(not(test), allow(dead_code))]
mod challenge_graph_films;
#[cfg(test)]
mod challenge_graph_films_diff;
#[cfg(test)]
mod challenge_graph_ftl_diff;
#[cfg(test)]
mod challenge_graph_photos_diff;
#[cfg_attr(not(test), allow(dead_code))]
mod challenge_graph_one_up;
#[cfg(test)]
mod challenge_graph_one_up_diff;
#[cfg_attr(not(test), allow(dead_code))]
mod challenge_graph_contests;
#[cfg(test)]
mod challenge_graph_contests_diff;
mod challenge_graph_races;
#[cfg(test)]
mod challenge_graph_races_diff;
#[cfg_attr(not(test), allow(dead_code))]
mod challenge_graphs;
#[cfg_attr(not(test), allow(dead_code))]
mod challenge_table;
mod race_ai_host;
mod race_host;
mod contest_ai_host;
mod contest_host;
mod course_hulls;
mod ftl_host;
mod lesson_card;
mod map_tutorial;
mod photo_compose;
mod photo_picker;
mod cursor_autohide;
mod team_brand;
mod nis_camera;
mod nis_dof;
mod nis_fisheye;
mod nis_looks;
mod nis_take_speech;
mod one_up_host;
mod skate_game_host;
mod activity_host;
mod oob_static;
mod hom_host;
mod visual_indicators;
mod challenge_map;
mod challenge_menu;
mod challenge_objectives_screen;
mod render_capacity;
mod retail_backdrop;
mod retail_render;
mod page_path;
mod video_screens;
mod movie_player;
mod retail_character;
mod skate1_character;
mod skate2_character;
mod retail_exposure;
mod retail_bloom;
mod area_grading;
mod screen_looks;
mod colour_matrix;
mod retail_irradiance;
mod retail_sky;
mod skater_ghost;
mod presentation;
mod presentation_run;
mod debug_cam;
mod replay;
mod world;
mod world_script_runtime;
mod grind_world;
mod park_layout;
mod my_parks_host;
mod park_setup;
mod discord;
mod dropper_preview;
mod object_dropper;
mod object_dropper_host;
mod piece_look;
mod skate_world;
mod cloth_runtime;
mod map_validation;
mod water_splash;
mod particles;
mod water_bodies;
pub(crate) mod water_look;
mod game_audio;
pub(crate) mod world_audio;
pub(crate) mod ui_audio;
mod living_world;
mod trigger_volumes;
mod trace_all;

fn main() -> bevy::app::AppExit {
    startup_loading::start_clock();
    // The build uses hardware FMA (`.cargo/config.toml`): say so on an older CPU instead of an illegal-instruction crash.
    #[cfg(target_arch = "x86_64")]
    if !std::arch::is_x86_feature_detected!("fma") {
        let text = format!("{} needs a CPU with FMA3 support (Intel Haswell / AMD Piledriver, 2013, or newer).", brand::NAME);
        let text = text.as_str();
        eprintln!("{text}");
        crash_report::present_message(text);
        return bevy::app::AppExit::error();
    }
    // Setup tool mode: `--extract-ocean-pca <default.xex> <ocean-pca.json>`.
    // Before the crash supervisor, whose report window would block setup on
    // a failed (non-zero) extraction.
    if let Some(code) = extract_ocean_pca() { std::process::exit(code); }
    // Setup tool mode: `--extract-menu-tables <default.xex> <menu-tables.json>`.
    if let Some(code) = extract_menu_tables() { std::process::exit(code); }
    // Setup tool mode: `--extract-skate2-tricks <default.xex> <tables.json>`.
    if let Some(code) = extract_skate2_tricks() { std::process::exit(code); }
    // Setup tool mode: `--extract-music-ids <default.xex> <ids.json>`.
    if let Some(code) = extract_music_ids() { std::process::exit(code); }
    // Setup tool mode: `--extract-graph-enums <default.xex> <enums.json>`.
    if let Some(code) = extract_graph_enums() { std::process::exit(code); }
    // The display name for every window this process starts (setup, updater, crash report child): still one thread.
    // SAFETY: no other thread exists yet, so nothing reads the environment concurrently.
    unsafe { std::env::set_var("SKATE_BRAND", brand::NAME) };
    // Setup tool mode: `--bake-map-pages <assets root> <map.skate>...` (map_pages.rs).
    if let Some(code) = map_pages::cli() { std::process::exit(code); }
    if let Some(code) = pack_music() { std::process::exit(code); }
    if let Some(code) = pack_music_folder() { std::process::exit(code); }
    if let Some(code) = music_tools() { std::process::exit(code); }
    // Launcher mode: `--update-game-files [--assets <dir>]` checks the game files and refreshes them if needed.
    if let Some(code) = setup::update_game_files() { std::process::exit(code); }
    if let Some(code) = crash_report::entry() { std::process::exit(code); }
    // Before any thread and the log subscriber: `SKATE_TRACE_ALL=1` turns every diagnostic on.
    trace_all::apply();
    // The splash, before anything slow (not for the windowless check modes).
    if !std::env::args().any(|a| a == "--validate-maps" || a == "--check-assets") {
        splash::show();
    }
    let _trace = match profiling::init() {
        Ok(guard) => guard,
        Err(error) => { eprintln!("{error}"); return bevy::app::AppExit::error(); }
    };
    trace_all::announce();
    let _startup = bevy::log::info_span!("startup").entered();
    startup_loading::stage_meta("configuration_and_installation");
    splash::stage("Reading the settings and the map");
    let config = match bevy::log::info_span!("load_configuration_and_map").in_scope(config::Config::from_env) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("{error}");
            return bevy::app::AppExit::error();
        }
    };
    profiling::map_metadata(&config);
    // Before the menu set's early load: its movies' text takes the language's strings (doc 52).
    language::init(&config.asset_root);
    skate_mods::text::install(language::string, language::id);
    if !config.validate_maps && !config.check_assets {
        game_audio::native::begin_early(&config);
        retail_menu_movies::begin_early(&config);
    }
    // Features that stay off until Refresh Game Files go on the splash at once (the full check runs after loading).
    let quick = asset_check::quick_check(&config.asset_root);
    asset_check::publish(&quick);
    if let Some(text) = asset_check::splash_warning(&quick) {
        bevy::log::warn!("ASSET_CHECK start-up: {text}");
        splash::warning(text);
    }
    eprintln!("REPORT_META startup=map_fingerprint:{:016x} difficulty:{} multiplayer_requested:{} custom_appearance:{} renderer:Vulkan", config.map_fingerprint, config.difficulty.key(), config.multiplayer.host.is_some() || config.multiplayer.direct.is_some(), config.multiplayer.appearance.is_some());
    startup_loading::stage_meta("gameplay_configuration");
    if let Err(error) = skate_data::input_config::StockGameplayConfig::load(&config.asset_root) {
        eprintln!("{error}");
        return bevy::app::AppExit::error();
    }
    startup_loading::stage_meta("asset_manifest");
    splash::stage("Reading the game file list");
    let manifest = match bevy::log::info_span!("load_manifest").in_scope(|| skate_data::GameAssets::load(&config.asset_root)) {
        Ok(manifest) => manifest,
        Err(error) => {
            eprintln!("{error}");
            return bevy::app::AppExit::error();
        }
    };
    startup_loading::stage_meta("stock_graphs");
    splash::stage("Loading animation graphs");
    let graphs = match bevy::log::info_span!("load_graphs").in_scope(|| graph_runtime::StockGraphs::load(&config.asset_root, &manifest)) {
        Ok(graphs) => graphs,
        Err(error) => {
            eprintln!("{error}");
            return bevy::app::AppExit::error();
        }
    };
    if config.validate_maps {
        return match map_validation::run(&config, &graphs) {
            Ok(()) => bevy::app::AppExit::Success,
            Err(error) => {
                eprintln!("{error}");
                bevy::app::AppExit::error()
            }
        };
    }
    startup_loading::stage_meta("map_validation");
    splash::stage("Checking the map");
    if let Some(map) = &config.map {
        if let Err(error) = skate_world::validate_runtime(map) {
            eprintln!("{error}");
            return bevy::app::AppExit::error();
        }
    }
    eprintln!("SKATE_DIFFICULTY mode={} native_index={}", config.difficulty.key(), config.difficulty as u32);
    startup_loading::stage_meta("physics_initialization");
    splash::stage("Loading physics");
    let mut physics = match bevy::log::info_span!("load_physics").in_scope(|| physics::GamePhysics::load_with_difficulty(&config.asset_root, config.map.as_ref(), config.difficulty)) {
        Ok(physics) => physics,
        Err(error) => {
            eprintln!("{error}");
            return bevy::app::AppExit::error();
        }
    };
    if config.multiplayer.spawn_offset != 0.0 {
        let mut spawn = physics.board.part_transforms()[skate_core::physics::board::BodyId::Deck.index()];
        spawn.translation.x += config.multiplayer.spawn_offset;
        physics.board.set_transform(spawn);
    }
    // Test aid for screenshot runs: SKATE_SPAWN_AT=x,y,z[,heading degrees] starts the board there.
    if let Some(at) = std::env::var("SKATE_SPAWN_AT").ok()
        .map(|v| v.split(',').filter_map(|n| n.trim().parse::<f32>().ok()).collect::<Vec<_>>()).filter(|v| v.len() >= 3) {
        let mut spawn = physics.board.part_transforms()[skate_core::physics::board::BodyId::Deck.index()];
        (spawn.translation.x, spawn.translation.y, spawn.translation.z) = (at[0], at[1], at[2]);
        if let Some(&heading) = at.get(3) {
            let (sin, cos) = heading.to_radians().sin_cos();
            spawn.basis.columns = [[cos, 0.0, -sin], [0.0, 1.0, 0.0], [sin, 0.0, cos]];
        }
        physics.board.set_transform(spawn);
        eprintln!("SKATE_SPAWN_AT {at:?}");
    }
    startup_loading::stage_meta("skater_initialization");
    splash::stage("Loading the skater");
    let skater = match bevy::log::info_span!("load_skater").in_scope(|| physics::SkaterRuntime::load(&config.asset_root, &graphs, &physics, config.difficulty.profile_key())) {
        Ok(skater) => skater,
        Err(error) => {
            eprintln!("{error}");
            return bevy::app::AppExit::error();
        }
    };
    startup_loading::stage_meta("controls_initialization");
    let controls = match physics::PlayerControls::load(&config.asset_root) {
        Ok(controls) => controls,
        Err(error) => { eprintln!("{error}"); return bevy::app::AppExit::error(); }
    };
    if config.check_assets {
        if let Err(error) = camera::CameraRuntime::load(&config.asset_root) {
            eprintln!("{error}");
            return bevy::app::AppExit::error();
        }
        match trigger_volumes::check(config.map_path.as_deref(), config.map.as_ref()) {
            Ok(count) => eprintln!("SKATE_TRIGGERS_READY volumes={count}"),
            Err(error) => {
                eprintln!("{error}");
                return bevy::app::AppExit::error();
            }
        }
        // The same file check the game runs after loading (laptop 2026-10-19: this printed READY with v9 menus while the
        // game reads v10, so the launch restarted into Refresh Game Files). A finding that forces that refresh fails the
        // check; the others (features that stay off until a refresh) are listed and the check still passes.
        let findings = asset_check::check(&config.asset_root);
        for f in &findings {
            eprintln!("SKATE_ASSETS_STALE group={} reason={}", f.group, f.reason);
        }
        if findings.iter().any(asset_check::forces_refresh) {
            eprintln!("SKATE_ASSETS_REFRESH_NEEDED (the game would restart into Refresh Game Files)");
            return bevy::app::AppExit::error();
        }
        eprintln!("SKATE_ASSETS_READY");
        return bevy::app::AppExit::Success;
    }
    startup_loading::stage_meta("renderer_and_app_initialization");
    splash::stage("Starting the renderer");
    let mut app = app::build(config, manifest, graphs, physics, skater);
    app.insert_resource(controls);
    startup_loading::stage_meta("app_run");
    splash::stage("Building the world, menus and HUD");
    drop(_startup);
    let exit = app.run();
    // Window close, quit and Ctrl+C all end here: leave no pad rumbling.
    input::platform::stop_rumble_on_exit();
    exit
}

#[cfg(test)]
#[path = "tests/action_host.rs"]
mod action_host_tests;

/// Writes the retail water/ocean animation table for setup (see
/// skate_data::ocean_pca). Runs before any game initialization.
fn extract_ocean_pca() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != "--extract-ocean-pca" {
        return None;
    }
    let (Some(xex), Some(out), None) = (args.next(), args.next(), args.next()) else {
        eprintln!("Usage: skate3rust --extract-ocean-pca <default.xex> <ocean-pca.json>");
        return Some(2);
    };
    let result = std::fs::read(&xex)
        .map_err(|e| format!("{}: {e}", std::path::Path::new(&xex).display()))
        .and_then(|bytes| skate_data::ocean_pca::json_from_xex(&bytes))
        .and_then(|json| std::fs::write(&out, json).map_err(|e| format!("{}: {e}", std::path::Path::new(&out).display())));
    match result {
        Ok(()) => {
            println!("OCEAN_PCA_READY");
            Some(0)
        }
        Err(error) => {
            eprintln!("Ocean PCA extraction failed: {error}");
            Some(1)
        }
    }
}

/// Packs setup's decoded music segments (`<dir>/1.wav` .. `<dir>/<count>.wav`, vgmstream's subsong order) into a
/// FLAC music bank (skate_audio::music::bank; doc 11 "Music banks"). Runs before any game initialization.
fn pack_music() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != "--pack-music" {
        return None;
    }
    let (Some(dir), Some(count), Some(out), None) = (args.next(), args.next(), args.next(), args.next()) else {
        eprintln!("Usage: skate3rust --pack-music <segment dir> <count> <out.bank>");
        return Some(2);
    };
    let Some(count) = count.to_str().and_then(|c| c.parse::<u32>().ok()) else {
        eprintln!("Music pack: the count must be a number");
        return Some(2);
    };
    let dir = std::path::PathBuf::from(dir);
    let segments = (1..=count).map(|i| {
        let path = dir.join(format!("{i}.wav"));
        std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
            .and_then(|b| skate_audio::music::bank::wav16(&b).map_err(|e| format!("{}: {e}", path.display())))
    });
    let result = std::fs::File::create(&out).map_err(|e| e.to_string()).and_then(|f| {
        let mut f = std::io::BufWriter::new(f);
        skate_audio::music::bank::write_bank(&mut f, count, segments, &[])
    });
    match result {
        Ok(entries) => {
            let seconds: f32 = entries.iter().map(|e| e.seconds()).sum();
            println!("MUSIC_BANK_READY {} segments {:.0} s", entries.len(), seconds);
            Some(0)
        }
        Err(error) => {
            let _ = std::fs::remove_file(&out);
            eprintln!("Music pack failed: {error}");
            Some(1)
        }
    }
}

/// Packs a folder of the player's own music (most formats: MP3, AAC / M4A, ALAC, Ogg Vorbis, FLAC, WAV, AIFF; one
/// track per file, sorted by name; names from the tags, else `Artist - Title.ext`) into a music bank with its track
/// table, each track cut into 10 s segments (doc 11 "Music banks", mod music). Runs before any game initialization.
fn pack_music_folder() -> Option<i32> {
    use skate_audio::music::bank::{write_bank, Track};
    let mut args = std::env::args_os().skip(1);
    if args.next()? != "--pack-music-folder" {
        return None;
    }
    let (Some(dir), Some(out), None) = (args.next(), args.next(), args.next()) else {
        eprintln!("Usage: skate3rust --pack-music-folder <folder of music files> <out.bank>");
        return Some(2);
    };
    println!("{}", music_pack::NOTICE);
    let mut files: Vec<std::path::PathBuf> = match std::fs::read_dir(&dir) {
        Ok(entries) => entries.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| music_pack::is_music_file(p)).collect(),
        Err(e) => {
            eprintln!("Music pack: {}: {e}", std::path::Path::new(&dir).display());
            return Some(1);
        }
    };
    files.sort();
    // Optional names.json next to the music ({"file.mp3": {"title", "artist"}}): exact credits over the files' tags
    // (the launcher's Stream-safe mode writes it).
    let names: serde_json::Map<String, serde_json::Value> = std::fs::read_to_string(std::path::Path::new(&dir).join("names.json")).ok()
        .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()).unwrap_or_default();
    let named = |path: &std::path::Path, field: &str| path.file_name().and_then(|f| names.get(f.to_str()?))
        .and_then(|n| n.get(field)?.as_str()).filter(|s| !s.trim().is_empty()).map(str::to_owned);
    // First pass: each file's segment count and names (the bank's index comes first); unreadable files are skipped.
    let mut tracks = Vec::new();
    let mut readable = Vec::new();
    let mut first = 0u32;
    for path in &files {
        let mut count = 0u32;
        match music_pack::decode(path, |_| { count += 1; Ok(()) }) {
            Ok(info) if count > 0 => {
                let (name, artist) = (named(path, "title").unwrap_or(info.title), named(path, "artist").unwrap_or(info.artist));
                tracks.push(Track { first, count, name, artist });
                readable.push(path.clone());
                first += count;
            }
            Ok(_) => eprintln!("skipped {}: no audio", path.display()),
            Err(e) => eprintln!("skipped {}: {e}", path.display()),
        }
    }
    if tracks.is_empty() {
        eprintln!("Music pack: no readable music files in {}", std::path::Path::new(&dir).display());
        return Some(1);
    }
    // Second pass: decode on a thread, segments through a small channel into the bank writer.
    let (tx, rx) = std::sync::mpsc::sync_channel::<Result<skate_audio::music::bank::Segment, String>>(4);
    let decoder = std::thread::spawn(move || {
        for path in readable {
            let send = |s| tx.send(Ok(s)).map_err(|_| "stopped".to_string());
            if let Err(e) = music_pack::decode(&path, send) {
                let _ = tx.send(Err(format!("{}: {e}", path.display())));
                return;
            }
        }
    });
    let result = std::fs::File::create(&out).map_err(|e| e.to_string())
        .and_then(|f| write_bank(&mut std::io::BufWriter::new(f), first, rx, &tracks));
    let _ = decoder.join();
    match result {
        Ok(entries) => {
            let seconds: f32 = entries.iter().map(|e| e.seconds()).sum();
            for t in &tracks {
                println!("track {:?} by {:?}: {} segments", t.name, t.artist, t.count);
            }
            println!("MUSIC_BANK_READY {} tracks {} segments {:.0} s", tracks.len(), entries.len(), seconds);
            Some(0)
        }
        Err(error) => {
            let _ = std::fs::remove_file(&out);
            eprintln!("Music pack failed: {error}");
            Some(1)
        }
    }
}

/// The music bank and playlist tools (doc 11 "Music banks"): `--music-bank-info <bank>` lists a bank's tracks;
/// `--music-playlist <out.json> <name> [--shuffle] <bank>...` writes a playlist of every track of the banks.
fn music_tools() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    let command = args.next()?;
    if command == "--music-bank-info" {
        let (Some(path), None) = (args.next(), args.next()) else {
            eprintln!("Usage: skate3rust --music-bank-info <bank>");
            return Some(2);
        };
        return Some(match music_playlist::read_bank(std::path::Path::new(&path)) {
            Ok(bank) => {
                let seconds: f32 = bank.entries.iter().map(|e| e.seconds()).sum();
                println!("{}: {} tracks, {} segments, {:.0} s", std::path::Path::new(&path).display(), bank.tracks.len(), bank.entries.len(), seconds);
                for line in music_playlist::describe(&bank) {
                    println!("{line}");
                }
                0
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        });
    }
    if command != "--music-playlist" {
        return None;
    }
    let rest: Vec<std::ffi::OsString> = args.collect();
    let shuffle = rest.iter().any(|a| a == "--shuffle");
    let rest: Vec<&std::ffi::OsString> = rest.iter().filter(|a| *a != "--shuffle").collect();
    let [out, name, banks @ ..] = rest.as_slice() else {
        eprintln!("Usage: skate3rust --music-playlist <out.json> <name> [--shuffle] <bank>...");
        return Some(2);
    };
    if banks.is_empty() {
        eprintln!("Usage: skate3rust --music-playlist <out.json> <name> [--shuffle] <bank>...");
        return Some(2);
    }
    let out = std::path::PathBuf::from(out);
    let banks: Vec<std::path::PathBuf> = banks.iter().map(std::path::PathBuf::from).collect();
    let result = music_playlist::from_banks(&out, &name.to_string_lossy(), shuffle, &banks)
        .and_then(|p| serde_json::to_string_pretty(&p).map_err(|e| e.to_string()).map(|j| (p, j)))
        .and_then(|(p, j)| std::fs::write(&out, j).map_err(|e| e.to_string()).map(|()| p));
    Some(match result {
        Ok(p) => {
            println!("MUSIC_PLAYLIST_READY {} tracks -> {}", p.tracks.len(), out.display());
            0
        }
        Err(e) => {
            eprintln!("Music playlist failed: {e}");
            1
        }
    })
}

/// Writes the retail front-end menu tables for setup (see
/// skate_data::menu_tables). Runs before any game initialization.
fn extract_menu_tables() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != "--extract-menu-tables" {
        return None;
    }
    let (Some(xex), Some(out), None) = (args.next(), args.next(), args.next()) else {
        eprintln!("Usage: skate3rust --extract-menu-tables <default.xex> <menu-tables.json>");
        return Some(2);
    };
    let result = std::fs::read(&xex)
        .map_err(|e| format!("{}: {e}", std::path::Path::new(&xex).display()))
        .and_then(|bytes| skate_data::menu_tables::json_from_xex(&bytes))
        .and_then(|json| std::fs::write(&out, json).map_err(|e| format!("{}: {e}", std::path::Path::new(&out).display())));
    match result {
        Ok(()) => {
            println!("MENU_TABLES_READY");
            Some(0)
        }
        Err(error) => {
            eprintln!("Menu table extraction failed: {error}");
            Some(1)
        }
    }
}

/// Writes a game's music id tables for setup (tools/older_games/older_music.py).
fn extract_music_ids() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != "--extract-music-ids" {
        return None;
    }
    let (Some(xex), Some(out), None) = (args.next(), args.next(), args.next()) else {
        eprintln!("Usage: skate3rust --extract-music-ids <default.xex> <ids.json>");
        return Some(2);
    };
    let result = std::fs::read(&xex).map_err(|e| e.to_string())
        .and_then(|bytes| skate_data::menu_tables::music_ids(&bytes))
        .and_then(|ids| serde_json::to_vec(&ids).map_err(|e| e.to_string()))
        .and_then(|json| std::fs::write(&out, json).map_err(|e| e.to_string()));
    Some(match result {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("Music id extraction failed: {error}");
            1
        }
    })
}

/// Writes Skate 2's Trick Guide name tables for setup (tools/older_games/skate2_screens.py).
fn extract_skate2_tricks() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != "--extract-skate2-tricks" {
        return None;
    }
    let (Some(xex), Some(out), None) = (args.next(), args.next(), args.next()) else {
        eprintln!("Usage: skate3rust --extract-skate2-tricks <default.xex> <tables.json>");
        return Some(2);
    };
    let result = std::fs::read(&xex).map_err(|e| e.to_string())
        .and_then(|bytes| skate_data::menu_tables::skate2_trick_guide(&bytes))
        .and_then(|tables| serde_json::to_vec(&tables).map_err(|e| e.to_string()))
        .and_then(|json| std::fs::write(&out, json).map_err(|e| e.to_string()));
    match result {
        Ok(()) => {
            println!("SKATE2_TRICKS_READY");
            Some(0)
        }
        Err(error) => {
            eprintln!("Trick Guide extraction failed: {error}");
            Some(1)
        }
    }
}

/// Writes the enum tables the challenge state graphs read for setup (see skate_data::graph_enums).
fn extract_graph_enums() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != "--extract-graph-enums" {
        return None;
    }
    let (Some(xex), Some(out), None) = (args.next(), args.next(), args.next()) else {
        eprintln!("Usage: skate3rust --extract-graph-enums <default.xex> <enums.json>");
        return Some(2);
    };
    let result = std::fs::read(&xex)
        .map_err(|e| format!("{}: {e}", std::path::Path::new(&xex).display()))
        .and_then(|bytes| skate_data::graph_enums::json_from_xex(&bytes))
        .and_then(|json| std::fs::write(&out, json).map_err(|e| format!("{}: {e}", std::path::Path::new(&out).display())));
    match result {
        Ok(()) => {
            println!("GRAPH_ENUMS_READY");
            Some(0)
        }
        Err(error) => {
            eprintln!("Graph enum extraction failed: {error}");
            Some(1)
        }
    }
}
