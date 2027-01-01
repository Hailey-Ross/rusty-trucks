//! Skate 2's pause menu, its quit question or its settings from supplied data, without game systems:
//! `hub_menu_data <assets/private> <draws.json> [popup|settings|letterbox|dimmer|tricks|map] [keys]`.
#[path = "../../skate-game/src/apt_display.rs"]
mod apt_display;
#[path = "../../skate-game/src/apt_movie.rs"]
mod apt_movie;
#[path = "../../skate-game/src/apt_imports.rs"]
mod apt_imports;
#[path = "../../skate-game/src/apt_scene.rs"]
mod apt_scene;
#[path = "../../skate-game/src/apt_text.rs"]
mod apt_text;
/// The audits read English text (the engine overlays the chosen language, doc 52).
mod language {
    pub(crate) fn overlay(_: &mut std::collections::BTreeMap<String, String>) {}
    pub(crate) fn overlay_mods(_: &mut std::collections::BTreeMap<String, String>) {}
    #[allow(dead_code)]
    pub(crate) fn revision() -> u64 {
        0
    }
    #[allow(dead_code)]
    pub(crate) fn name() -> &'static str {
        "English"
    }
    pub(crate) fn string(_: &str) -> Option<String> {
        None
    }
}
#[allow(dead_code)]
#[path = "../../skate-game/src/fe_language.rs"]
mod fe_language;
#[path = "../../skate-game/src/apt_vm.rs"]
mod apt_vm;
#[path = "../../skate-game/src/hub_map.rs"]
mod hub_map;
#[path = "../../skate-game/src/hub_menu.rs"]
mod hub_menu;
#[path = "../../skate-game/src/trick_guide_natives.rs"]
mod trick_guide_natives;
#[path = "../../skate-game/src/hud_imports.rs"]
mod hud_imports;
// apt_scene asks which retail button names have a prompt glyph; the HUD data has no button prompts.
mod prompt_glyphs {
    pub(crate) fn known(_retail: &str) -> bool {
        false
    }
}
// apt_scene clamps image slots to the renderer's count; this flow draws no images.
mod image_renderer_host {
    pub(crate) const SLOTS: usize = 0;
    pub(crate) const SLOT_TEXTURE_PREFIX: &str = "slot/";
    pub(crate) const SWATCH_SLOTS: usize = 0;
    pub(crate) const SWATCH_TEXTURE_PREFIX: &str = "swatch/";
}
// hud_imports logs through `bevy::log`; the crate itself stands in for it.
extern crate self as bevy;
mod log {
    macro_rules! warn_line {
        ($($t:tt)*) => { eprintln!($($t)*) };
    }
    pub(crate) use warn_line as warn;
}
mod retail_menu_movies {
    use serde_json::{Map, Value};
    pub(crate) fn merged(mut movie: Value, shared: &Map<String, Value>) -> Value {
        for (key, value) in shared {
            movie.as_object_mut().unwrap().entry(key.clone()).or_insert_with(|| value.clone());
        }
        movie
    }
}
fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = std::path::PathBuf::from(args.first().ok_or("Expected <assets/private>")?).join("menu-movies");
    let read = |path: std::path::PathBuf| -> Result<serde_json::Value, String> {
        serde_json::from_slice(&std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?).map_err(|e| e.to_string())
    };
    let shared = read(root.join("shared.json"))?;
    let asked = |name: &str| args.iter().any(|a| a == name);
    let popup = asked("popup");
    let audio = || hub_menu::Screen::Settings { title: "ID_GAMESETTINGS_AUDIO_SETTINGS".into() };
    let screen = match () {
        _ if popup => hub_menu::Screen::quit(),
        _ if asked("settings") => audio(),
        _ if asked("letterbox") => hub_menu::Screen::LetterBox,
        _ if asked("dimmer") => hub_menu::Screen::Dimmer,
        _ if asked("tricks") => hub_menu::Screen::TrickGuide,
        _ if asked("map") => hub_menu::Screen::Map,
        _ => hub_menu::Screen::Pause,
    };
    let json = retail_menu_movies::merged(read(root.join(format!("movies/{}.json", screen.movie())))?, shared.as_object().unwrap());
    let libraries = hud_imports::HudLibraries::load(&root, &[&json]);
    let rows = ["SKATE_REPLAY_EDITOR", "CHALLENGE_MAP", "TRICK_GUIDE", "GAME_SETTINGS", "QUIT_GAME"]
        .map(|text| hub_menu::Row::link(format!("ID_START_HUB_{text}"), text != "TRICK_GUIDE")).to_vec();
    let setting = |id: &str, kind| hub_menu::Row { text: format!("ID_GAMESETTINGS_{id}"), enabled: true, kind };
    let rows = match () {
        _ if popup => hub_menu::answers(),
        _ if asked("settings") => vec![
            setting("SFXVOLUME", hub_menu::Kind::Slider(10)), setting("DIALOGVOLUME", hub_menu::Kind::Slider(4)),
            setting("MUSICVOLUME", hub_menu::Kind::Slider(0)), setting("HUD_TOGGLE", hub_menu::Kind::Choice("ID_COMMON_ON".into())),
        ],
        _ => rows,
    };
    let guide = if asked("tricks") {
        let tables = std::fs::read_to_string(root.with_file_name("menu-tables.json")).map_err(|e| e.to_string())?;
        let tables = skate_data::menu_tables::MenuTables::from_json(&tables)?;
        let assets = std::path::Path::new(&args[0]).parent().ok_or("assets")?.to_path_buf();
        let collections = skate_data::collections::Collections::load(&assets).map_err(|e| format!("{e:?}"))?;
        let mut guide = trick_guide_natives::TrickGuideHost::new(std::sync::Arc::new(skate_data::trick_guide::load(&collections, &tables.trick_guide)));
        guide.open = true;
        guide
    } else {
        Default::default()
    };
    let mut hub = hub_menu::Runtime::load(&json, &[], &libraries, screen, rows, guide)?;
    if asked("map") {
        let data = hub_map::MapData::load(std::path::Path::new(&args[0]))?.ok_or("no map places")?;
        hub.open_map(hub_map::MapHost::new(data.into()))?;
    }
    if asked("dimmer") {
        hub.play("intro")?;
    }
    if asked("letterbox") {
        use apt_vm::Value;
        let text = |t: &str| Value::Text(t.into());
        let call = |name: &str, args| (name.to_owned(), args);
        hub.letterbox(vec![
            call("EnableLetterBox", vec![Value::Bool(true)]), call("EnableLetterBoxInfo", vec![Value::Bool(true)]),
            call("SetTitle", vec![text("ID_GAMESETTINGS_AUDIO_SETTINGS")]), call("ClearBottomMenu", vec![]),
            call("AddMenuItem", vec![text("ID_COMMON_BACK"), text("B")]), call("RefreshBottomMenu", vec![]),
        ])?;
    }
    for _ in 0..60 {
        hub.update()?;
    }
    eprintln!("intro {} failures {:?}", hub.bindings.intro_done, libraries.failures);
    let row = hub_menu::Runtime::selected;
    eprintln!("row {:?}", row(&hub));
    for key in args.iter().skip(2).filter(|a| a.parse::<i32>().is_ok()) {
        let key: i32 = key.parse().map_err(|_| "keys are numbers")?;
        if asked("map") && matches!(key, 2 | 3) {
            let map = &mut hub.bindings.map;
            let step = if key == 2 { map.select() } else { Some(map.back()) };
            eprintln!("step {step:?}");
            if step == Some(hub_map::Step::List) {
                hub.map_list()?;
            }
        } else {
            hub.input(key)?;
        }
        for _ in 0..10 {
            hub.update()?;
        }
        eprintln!("key {key} row {:?} {} {:?}", row(&hub), hub.bindings.guide.state.description(&hub.bindings.guide.guide), hub.bindings.guide.state.items(&hub.bindings.guide.guide));
    }
    eprintln!("map {:?} {:?} {:?}", hub.bindings.map.group, hub.bindings.map.highlight, hub.bindings.map.markers());
    eprintln!("letterbox {:?}", hub.bindings.letterbox);
    eprintln!("unhandled {:?}\nsounds {:?}", hub.bindings.unhandled, hub.bindings.sounds);
    let mut shapes: apt_scene::Shapes = serde_json::from_value(json["shapes"].clone()).map_err(|e| e.to_string())?;
    shapes.extend(libraries.imported_shapes(&hub.bindings.movie));
    let draws: Vec<_> = hub.bindings.map.draw(apt_scene::draw(&hub.bindings.movie, &hub.vm, &shapes)?).iter().map(|d| {
        let vertices: Vec<_> = d.vertices.iter().map(|v| [v.position[0], v.position[1], v.uv[0], v.uv[1]]).collect();
        serde_json::json!({"texture": d.texture, "vertices": vertices, "multiply": d.multiply, "add": d.add, "fill": format!("{:?}", d.fill)})
    }).collect();
    eprintln!("{} draws", draws.len());
    let sizes: std::collections::BTreeMap<_, _> = shapes.values().flatten().filter_map(|s| s.texture.as_ref()).map(|t| (t.rgba.clone(), [t.width, t.height]))
        .chain(hub.bindings.movie.text_assets.fonts.values().flat_map(|f| {
            std::iter::once((f.texture.clone(), f.size)).chain(f.foreground.as_ref().map(|g| (g.texture.clone(), g.size)))
        }))
        .chain(hub.bindings.map.data.textures.iter().cloned())
        .collect();
    std::fs::write(format!("{}.sizes", args[1]), serde_json::to_vec(&sizes).unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(args.get(1).ok_or("Expected <draws.json>")?, serde_json::to_vec(&draws).unwrap()).map_err(|e| e.to_string())
}
