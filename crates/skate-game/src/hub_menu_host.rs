//! Opens, drives and draws the older games' pause menus: docs/hails-additions/65-other-skate-games.md#pause-menu
use crate::hub_map::{MapData, MapHost, Step};
use crate::hub_menu::{answers, options_state, Kind, Row, Runtime, Screen};
use crate::game_audio::{AudioSettings, RetailVolume};
use crate::retail_menus::RetailMenus;
use crate::trick_guide_host::{TrickGuideData, TrickGuideHost, TrickGuideMods};
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use skate_core::menu_values::{Direction, Display};
use skate_core::menus::{EntryRef, MenuAction, Widget};
use std::collections::BTreeMap;

/// Above the HUD, as the Skate 3 menus.
const MENU_Z: f32 = 50.0;
/// The movie's frame time (30 frames a second).
const FRAME: f32 = 1.0 / 30.0;
/// An outro that never reports back closes the menu anyway.
const OUTRO_LIMIT: f32 = 1.0;

/// What a row does. The rows keep the game's own order; one without an action here is shown but does nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Replay,
    /// The settings, in place of the pause menu.
    Settings,
    /// The Trick Guide. Grayed out without its lists.
    TrickGuide,
    /// The Challenge Map; the PC menu's map page stands in without its places.
    Map,
    /// To the place picked on the map.
    Travel,
    /// Back to the pause menu.
    Pause,
    /// Asks before leaving the game.
    Quit,
    Exit,
    None,
}

/// The free skate menu's rows, in the game's order.
const ROWS: [(&str, Action); 5] = [
    ("ID_START_HUB_SKATE_REPLAY_EDITOR", Action::Replay),
    ("ID_START_HUB_CHALLENGE_MAP", Action::Map),
    ("ID_START_HUB_TRICK_GUIDE", Action::TrickGuide),
    ("ID_START_HUB_GAME_SETTINGS", Action::Settings),
    ("ID_START_HUB_QUIT_GAME", Action::Quit),
];

/// The first Skate's rows in free skate, from its program.
const FIRST_ROWS: [(&str, Action); 4] = [
    ("ID_PAUSEMENU_RESUME", Action::None),
    ("ID_PAUSEMENU_REPLAY", Action::Replay),
    ("ID_PAUSEMENU_SETTING", Action::Settings),
    ("ID_PAUSEMENU_QUIT", Action::Quit),
];
/// Its settings rows (text, the setting a switch steps). NOT RETAIL YET: the online page, brightness and visual effects
/// do nothing.
const FIRST_SETTINGS: [(&str, Option<&str>); 4] = [
    ("ID_SETTINGS_AUDIO", None),
    ("ID_SETTINGS_DISPLAY", None),
    ("ID_SETTINGS_ONLINE_SETTINGS", None),
    ("HASH_41649DE2", Some("ID_GAMESETTINGS_VIBRATION_TOGGLE")),
];
const FIRST_DISPLAY: [(&str, Option<&str>); 6] = [
    ("ID_SETTINGS_SCREENBRIGHTNESS", None),
    ("HASH_00E11227", Some("ID_GAMESETTINGS_SUBTITLE_TOGGLE")),
    ("HASH_906392DC", Some("ID_GAMESETTINGS_HUD_TOGGLE")),
    ("HASH_D12D3606", Some("ID_GAMESETTINGS_MINIMAP_TOGGLE")),
    ("HASH_51A0FD2D", None),
    ("HASH_9CDCF27B", Some("ID_GAMESETTINGS_UNITS_TOGGLE")),
];
const FIRST_VOLUMES: [RetailVolume; 3] = [RetailVolume::Music, RetailVolume::Sfx, RetailVolume::Dialog];

/// The setting behind a row of the first Skate's settings pages.
fn first_setting(state: usize, row: usize) -> Option<&'static str> {
    match state {
        options_state::SETTINGS => FIRST_SETTINGS.get(row)?.1,
        options_state::DISPLAY => FIRST_DISPLAY.get(row)?.1,
        _ => None,
    }
}

fn first_rows(state: usize, audio: Option<&AudioSettings>, menus: Option<&RetailMenus>) -> Vec<Row> {
    let switches = |rows: &[(&str, Option<&str>)]| rows.iter().map(|(text, setting)| {
        let on = setting.and_then(|id| crate::retail_menus::setting(menus?, id)).is_some_and(|v| skate_core::menu_values::number(&v) != 0.0);
        let value = match *text {
            "HASH_51A0FD2D" => "ID_COMMON_ON",
            "HASH_9CDCF27B" if on => "ID_SETTINGS_FEET",
            "HASH_9CDCF27B" => "ID_SETTINGS_METERS",
            _ if on => "ID_COMMON_ON",
            _ => "ID_COMMON_OFF",
        };
        let kind = if text.starts_with("HASH_") { Kind::Choice(value.into()) } else { Kind::Link };
        Row { text: (*text).into(), enabled: true, kind }
    }).collect();
    match state {
        options_state::SETTINGS => switches(&FIRST_SETTINGS),
        options_state::DISPLAY => switches(&FIRST_DISPLAY),
        options_state::AUDIO => FIRST_VOLUMES.map(|volume| Row {
            text: String::new(),
            enabled: true,
            kind: Kind::Slider(audio.map_or(0, |a| (a.retail_volume(volume) * 10.0).round() as i64)),
        }).to_vec(),
        _ => FIRST_ROWS.map(|(text, _)| Row::link(text, true)).to_vec(),
    }
}

/// Positions in `HubMenu::pages`.
const PAUSE: usize = 0;
const QUESTION: usize = 1;
const SETTINGS: usize = 2;
const LETTERBOX: usize = 3;
const DIMMER: usize = 4;
const TRICKS: usize = 5;
const MAP: usize = 6;

/// The settings pages in `private/menu-tables.json`: the list, then the ones its rows open.
const LINKS: [(&str, usize); 2] = [("ID_GAMESETTINGS_AUDIO_SETTINGS", 1), ("ID_GAMESETTINGS_VIDEO_SETTINGS", 2)];

fn settings_rows(menus: &RetailMenus, screen: usize) -> Vec<Row> {
    menus.registry.screen_rows(screen, &menus.context).into_iter().filter_map(|row| {
        let setting = menus.registry.data().setting(&row.id)?;
        let display = menus.registry.display(&EntryRef::setting(&row.id));
        let kind = match (setting.widget, display) {
            (Widget::Slider, Some(Display::Bars(bars))) => Kind::Slider(bars),
            (Widget::Slider, _) => Kind::Slider(0),
            (Widget::Selector, Some(Display::Label(text))) => Kind::Choice(text),
            (Widget::Selector, _) => Kind::Choice(String::new()),
            (Widget::Option, _) => Kind::Link,
        };
        let enabled = row.enabled || LINKS.iter().any(|(id, _)| *id == row.id);
        Some(Row { text: setting.label.clone(), enabled, kind })
    }).collect()
}

/// A screen's movie, read once.
struct Page {
    screen: Screen,
    json: serde_json::Value,
    shapes: crate::apt_scene::Shapes,
}

struct Open {
    page: usize,
    /// The settings page shown.
    settings: usize,
    runtime: Runtime,
    clock: f32,
    /// Closing since (seconds), and what happens then.
    closing: Option<(f32, Action)>,
}

/// Present when the install has the movie; Skate 3 does not have it.
#[derive(Resource)]
pub(crate) struct HubMenu {
    /// By `PAUSE`, `QUESTION`, `SETTINGS`, `LETTERBOX`, `DIMMER`, `TRICKS` and `MAP`.
    pages: Vec<Page>,
    libraries: crate::hud_imports::HudLibraries,
    sounds: Vec<String>,
    /// The open screens; the last one takes the buttons.
    open: Vec<Open>,
    /// The frame around the settings.
    letterbox: Option<Runtime>,
    /// Behind everything; fades out after the settings closed.
    dimmer: Option<Runtime>,
    titles: Vec<String>,
    map: Option<std::sync::Arc<MapData>>,
    /// The place picked on the map.
    travel: Option<String>,
    guide: Option<std::sync::Arc<skate_core::trick_guide::TrickGuide>>,
    failed: bool,
    textures: BTreeMap<String, Handle<Image>>,
    sizes: BTreeMap<String, [u32; 2]>,
    slots: Vec<crate::scoring_hud::Slot>,
    root: std::path::PathBuf,
    /// Test runs: `SKATE_HUB_KEYS`, pad bits (hex) at seconds since the start, `20:10,22:2,23:1000`.
    script: Vec<(f32, u16)>,
}

fn script(text: &str) -> Vec<(f32, u16)> {
    text.split(',').filter_map(|step| {
        let (at, bits) = step.split_once(':')?;
        Some((at.trim().parse().ok()?, u16::from_str_radix(bits.trim(), 16).ok()?))
    }).collect()
}

pub(crate) struct HubMenuPlugin;

impl Plugin for HubMenuPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostStartup, setup)
            .add_systems(PreUpdate, drive.after(crate::customiser::navigation).before(crate::graphics_menu::MenuInput)
                .run_if(resource_exists::<HubMenu>))
            .add_systems(Update, render.run_if(resource_exists::<HubMenu>));
    }
}

/// The settings pages' titles (setup's menu tables).
fn settings_titles(assets: &std::path::Path) -> Vec<String> {
    std::fs::read_to_string(assets.join("private/menu-tables.json")).ok()
        .and_then(|text| skate_data::menu_tables::MenuTables::from_json(&text).ok())
        .map(|tables| tables.settings_titles).unwrap_or_default()
}

fn setup(mut commands: Commands, config: Res<crate::config::Config>) {
    let root = crate::retail_menu_movies::set_root(&config);
    let file = |screen: &Screen| root.join("movies").join(format!("{}.json", screen.movie()));
    let first = Screen::Options { state: options_state::PAUSE, hint: 1 };
    let screens = if file(&Screen::Pause).is_file() {
        vec![Screen::Pause, Screen::quit(), Screen::Settings { title: String::new() }, Screen::LetterBox, Screen::Dimmer, Screen::TrickGuide, Screen::Map]
    } else if file(&first).is_file() && file(&Screen::quit()).is_file() {
        // Free skate has nothing to lose, so its question says less.
        vec![first, Screen::Popup { title: "ID_COMMON_WARNING_TITLE".into(), text: "ID_QUIT_GAME_MESSAGE_NO_DATA_LOSS".into() }]
    } else {
        return;
    };
    let read = |path: &std::path::Path| -> Result<serde_json::Value, String> {
        serde_json::from_slice(&std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?).map_err(|e| e.to_string())
    };
    let loaded = (|| -> Result<HubMenu, String> {
        let shared = read(&root.join("shared.json"))?;
        let shared = shared.as_object().ok_or("shared.json")?;
        let jsons = screens.into_iter()
            .map(|screen| Ok((crate::retail_menu_movies::merged(read(&file(&screen))?, shared), screen)))
            .collect::<Result<Vec<_>, String>>()?;
        let libraries = crate::hud_imports::HudLibraries::load(&root, &jsons.iter().map(|(json, _)| json).collect::<Vec<_>>());
        let sounds = crate::scoring_hud::frontend_sounds(&config.asset_root);
        let (mut pages, mut sizes) = (Vec::new(), BTreeMap::new());
        for (json, screen) in jsons {
            let movie = Runtime::build(&json, &sounds, &libraries, screen.clone(), Vec::new(), default())?.bindings.movie;
            let mut shapes: crate::apt_scene::Shapes = serde_json::from_value(json["shapes"].clone()).map_err(|e| e.to_string())?;
            shapes.extend(libraries.imported_shapes(&movie));
            sizes.extend(shapes.values().flatten().filter_map(|s| s.texture.as_ref()).map(|t| (t.rgba.clone(), [t.width, t.height])));
            for font in movie.text_assets.fonts.values() {
                sizes.insert(font.texture.clone(), font.size);
                if let Some(fg) = &font.foreground {
                    sizes.insert(fg.texture.clone(), fg.size);
                }
            }
            pages.push(Page { screen, json, shapes });
        }
        let map = MapData::load(&config.asset_root.join("private")).unwrap_or_else(|e| {
            warn!("HUB_MENU: no Challenge Map: {e}");
            None
        }).map(std::sync::Arc::new);
        sizes.extend(map.iter().flat_map(|map| map.textures.iter().cloned()));
        Ok(HubMenu {
            pages, libraries, sounds, open: Vec::new(), letterbox: None, dimmer: None, titles: settings_titles(&config.asset_root), map, travel: None, guide: None, failed: false, textures: BTreeMap::new(), sizes, slots: Vec::new(), root: root.clone(),
            script: script(&std::env::var("SKATE_HUB_KEYS").unwrap_or_default()),
        })
    })();
    match loaded {
        Ok(menu) => {
            info!("HUB_MENU ready: {}", menu.pages[PAUSE].screen.movie());
            commands.insert_resource(menu);
        }
        Err(e) => error!("HUB_MENU: {e}; Start opens the PC menu"),
    }
}

/// The menu button for a pad press, in the order the front end asks.
fn key(pressed: u16) -> Option<i32> {
    [(0x1000, 2), (0x2000, 3), (0x0001, 12), (0x0002, 13), (0x0004, 14), (0x0008, 15)]
        .into_iter().find(|(bit, _)| pressed & bit != 0).map(|(_, key)| key)
}

impl HubMenu {
    fn load(&self, page: usize, screen: Screen, rows: Vec<Row>) -> Result<Runtime, String> {
        let mut guide = self.guide.clone().filter(|_| page == TRICKS).map(TrickGuideHost::new).unwrap_or_default();
        guide.open = page == TRICKS;
        Runtime::load(&self.pages[page].json, &self.sounds, &self.libraries, screen, rows, guide)
    }

    fn show(&mut self, page: usize, rows: Vec<Row>) -> Result<(), String> {
        let mut screen = self.pages[page].screen.clone();
        if let Screen::Settings { title } = &mut screen {
            *title = self.titles.first().cloned().unwrap_or_default();
        }
        if matches!(page, SETTINGS | TRICKS | MAP) {
            self.dimmer = Some(self.load(DIMMER, Screen::Dimmer, Vec::new())?);
            self.letterbox = Some(self.load(LETTERBOX, Screen::LetterBox, Vec::new())?);
        }
        let mut runtime = self.load(page, screen, rows)?;
        if let Some(map) = self.map.clone().filter(|_| page == MAP) {
            runtime.open_map(MapHost::new(map))?;
        }
        self.open.push(Open { page, settings: 0, runtime, clock: 0.0, closing: None });
        Ok(())
    }

    fn show_pause(&mut self) -> Result<(), String> {
        if let Screen::Options { state, .. } = self.pages[PAUSE].screen {
            self.show(PAUSE, first_rows(state, None, None))?;
            return Ok(());
        }
        let tricks = self.guide.is_some();
        self.show(PAUSE, ROWS.map(|(text, action)| Row::link(text, action != Action::TrickGuide || tricks)).to_vec())
    }
}

fn drive(
    mut hub: ResMut<HubMenu>,
    mut menu: ResMut<crate::graphics_menu::Menu>,
    mut pause: ResMut<crate::retail_menu_stage::RetailPause>,
    nav: Res<crate::customiser::Navigation>,
    keys: Res<ButtonInput<KeyCode>>,
    mut replay: ResMut<crate::replay::Replay>,
    mut sounds: MessageWriter<crate::ui_audio::FrontendSound>,
    mut exit: MessageWriter<AppExit>,
    mut menus: ResMut<RetailMenus>,
    (tricks, trick_mods, mut travel, mut audio): (Option<Res<TrickGuideData>>, Res<TrickGuideMods>, ResMut<crate::challenge_map::ChallengeMapTravel>, Option<ResMut<AudioSettings>>),
    time: Res<Time<Real>>,
) {
    let hub = &mut *hub;
    pause.set_if_neq(crate::retail_menu_stage::RetailPause(!hub.failed));
    if hub.failed {
        return;
    }
    let mut pressed = nav.pressed;
    if hub.script.first().is_some_and(|(at, _)| time.elapsed_secs() >= *at) {
        pressed |= hub.script.remove(0).1;
    }
    let start = pressed & 0x0010 != 0;
    let Some(open) = hub.open.last_mut() else {
        if start && !menu.open && !menu.fe_suspended && !replay.active {
            hub.guide = tricks.as_deref().map(|data| std::sync::Arc::new(trick_mods.apply(&data.0)));
            if let Screen::Options { hint, .. } = &mut hub.pages[PAUSE].screen {
                *hint = 1 + (time.elapsed_secs_f64() * 1000.0) as u32 % crate::hub_menu::HINTS;
            }
            match hub.show_pause() {
                Ok(()) => {
                    menu.fe_suspended = true;
                    info!("HUB_MENU open");
                }
                Err(e) => {
                    error!("HUB_MENU: {e}");
                    hub.failed = true;
                }
            }
        }
        return;
    };
    let question = open.page == QUESTION;
    let letterbox = &mut hub.letterbox;
    let dimmer = &mut hub.dimmer;
    let titles = &hub.titles;
    let picked = &mut hub.travel;
    let result = (|| -> Result<Option<Action>, String> {
        open.clock = (open.clock + time.delta_secs()).min(4.0 * FRAME);
        while open.clock >= FRAME {
            open.clock -= FRAME;
            open.runtime.update()?;
            if let Some(frame) = letterbox.as_mut() {
                frame.letterbox(std::mem::take(&mut open.runtime.bindings.letterbox))?;
                frame.update()?;
            }
            if let Some(dark) = dimmer.as_mut() {
                if let Some(on) = open.runtime.bindings.dimmer.take() {
                    dark.play(if on { "intro" } else { "outro" })?;
                }
                dark.update()?;
            }
        }
        if let Some((seconds, action)) = &mut open.closing {
            *seconds += time.delta_secs();
            return Ok((open.runtime.bindings.outro_done || *seconds > OUTRO_LIMIT).then_some(*action));
        }
        if !open.runtime.bindings.intro_done {
            return Ok(None);
        }
        let mut action = None;
        if let Screen::Options { state, .. } = open.runtime.bindings.screen {
            let back = pressed & 0x2000 != 0 || keys.just_pressed(KeyCode::Backspace);
            let row = open.runtime.selected();
            let select = pressed & 0x1000 != 0;
            let to = match state {
                options_state::PAUSE if back || start => Err(Action::None),
                options_state::PAUSE if select => match FIRST_ROWS.get(row).map_or(Action::None, |r| r.1) {
                    Action::Settings => Ok(Some(options_state::SETTINGS)),
                    other => Err(other),
                },
                options_state::SETTINGS if back => Ok(Some(options_state::PAUSE)),
                options_state::SETTINGS if select && row == 0 => Ok(Some(options_state::AUDIO)),
                options_state::SETTINGS if select && row == 1 => Ok(Some(options_state::DISPLAY)),
                options_state::AUDIO | options_state::DISPLAY if back => Ok(Some(options_state::SETTINGS)),
                _ => Ok(None),
            };
            match to {
                Err(Action::Quit) => return Ok(Some(Action::Quit)),
                Err(action) => {
                    open.closing = Some((0.0, action));
                    open.runtime.close()?;
                }
                Ok(Some(state)) => open.runtime.options(state, first_rows(state, audio.as_deref(), Some(&*menus)))?,
                Ok(None) => {
                    let step = if pressed & 0x0004 != 0 { -0.1 } else if pressed & 0x0008 != 0 { 0.1 } else { 0.0 };
                    if state == options_state::AUDIO && step != 0.0 {
                        if let (Some(volume), Some(audio)) = (FIRST_VOLUMES.get(row), audio.as_deref_mut()) {
                            let value = audio.retail_volume(*volume) + step;
                            audio.set_retail_volume(*volume, value);
                        }
                        open.runtime.bindings.rows = first_rows(state, audio.as_deref(), None);
                    }
                    if let Some(id) = first_setting(state, row).filter(|_| step != 0.0) {
                        let direction = if step < 0.0 { Direction::Left } else { Direction::Right };
                        menus.act(MenuAction::Step { entry: EntryRef::setting(id), direction });
                        open.runtime.options(state, first_rows(state, None, Some(&*menus)))?;
                        return Ok(None);
                    }
                    // The movie reads the volume after the step.
                    if let Some(key) = key(pressed).filter(|key| *key >= 12) {
                        open.runtime.input(key)?;
                    }
                }
            }
            return Ok(None);
        }
        if open.page == SETTINGS {
            let back = pressed & 0x2000 != 0 || keys.just_pressed(KeyCode::Backspace);
            let row = open.runtime.selected();
            let id = menus.registry.screen_rows(open.settings, &menus.context).get(row).map(|r| r.id.clone()).unwrap_or_default();
            if back && open.settings == 0 {
                open.closing = Some((0.0, Action::Pause));
                open.runtime.bindings.dimmer = Some(false);
                open.runtime.bindings.sounds.push("core_b_button".into());
                return open.runtime.close().map(|()| None);
            }
            let link = LINKS.iter().find(|(link, _)| *link == id && open.settings == 0 && pressed & 0x1000 != 0);
            if let Some(page) = if back { Some(0) } else { link.map(|(_, page)| *page) } {
                open.settings = page;
                open.runtime.bindings.sounds.push(if back { "core_b_button" } else { "core_a_button" }.into());
                open.runtime.show(Some(titles.get(page).cloned().unwrap_or_default()), settings_rows(&menus, page))?;
            } else if pressed & 0x000C != 0 {
                let left = pressed & 0x0004 != 0;
                let widget = menus.registry.data().setting(&id).map(|s| s.widget);
                if let Some(widget) = widget.filter(|w| *w != Widget::Option) {
                    menus.act(MenuAction::Step { entry: EntryRef::setting(&id), direction: if left { Direction::Left } else { Direction::Right } });
                    open.runtime.bindings.sounds.extend(crate::settings_host::step_sound(&id, widget, left).map(str::to_owned));
                    open.runtime.show(None, settings_rows(&menus, open.settings))?;
                }
            } else if let Some(key @ (12 | 13)) = key(pressed) {
                open.runtime.input(key)?;
            }
            return Ok(None);
        }
        if open.page == TRICKS {
            let guide = &open.runtime.bindings.guide;
            if pressed & 0x2000 != 0 || keys.just_pressed(KeyCode::Backspace) {
                open.runtime.bindings.sounds.push("core_b_button".into());
                if !open.runtime.guide_back()? {
                    open.closing = Some((0.0, Action::Pause));
                    return open.runtime.close().map(|()| None);
                }
            } else if let Some(key) = key(pressed).filter(|k| *k != 2 || !guide.state.consumes_select(&guide.guide)) {
                open.runtime.input(key)?;
            }
            return Ok(None);
        }
        if open.page == MAP {
            let back = pressed & 0x2000 != 0 || keys.just_pressed(KeyCode::Backspace);
            if !back && pressed & 0x1000 == 0 {
                return key(pressed).map_or(Ok(()), |key| open.runtime.input(key)).map(|()| None);
            }
            let map = &mut open.runtime.bindings.map;
            let Some(step) = (if back { Some(map.back()) } else { map.select() }) else { return Ok(None) };
            open.runtime.bindings.sounds.push(if back { "core_b_button" } else { "core_a_button" }.into());
            let action = match step {
                Step::List => return open.runtime.map_list().map(|()| None),
                Step::Close => Action::Pause,
                Step::Travel(place) => {
                    *picked = Some(place);
                    Action::Travel
                }
            };
            open.closing = Some((0.0, action));
            return open.runtime.close().map(|()| None);
        }
        if !question && (start || pressed & 0x2000 != 0 || keys.just_pressed(KeyCode::Backspace)) {
            action = Some(Action::None);
        } else if let Some(key) = key(pressed) {
            open.runtime.input(key)?;
            if key == 2 {
                let row = open.runtime.selected();
                action = if question {
                    Some(if row == 1 { Action::Exit } else { Action::None })
                } else {
                    ROWS.get(row).map(|r| r.1).filter(|a| *a != Action::None)
                };
            }
        }
        if action == Some(Action::Quit) {
            return Ok(action);
        }
        if let Some(action) = action {
            open.closing = Some((0.0, action));
            open.runtime.close()?;
        }
        Ok(None)
    })();
    for name in open.runtime.bindings.sounds.drain(..) {
        sounds.write(crate::ui_audio::FrontendSound::named(&name));
    }
    let done = match result {
        Ok(None) => return,
        Ok(Some(action)) => action,
        Err(e) => {
            error!("HUB_MENU stopped: {e}; gameplay resumed");
            hub.failed = true;
            Action::None
        }
    };
    if done == Action::Quit {
        if let Err(e) = hub.show(QUESTION, answers()) {
            error!("HUB_MENU: {e}");
        }
        return;
    }
    if hub.failed {
        hub.open.clear();
    }
    hub.open.pop();
    hub.letterbox = None;
    info!("HUB_MENU closed: {done:?}");
    if done == Action::Exit {
        exit.write(AppExit::Success);
    }
    let next = match done {
        Action::Settings => hub.show(SETTINGS, settings_rows(&menus, 0)),
        Action::TrickGuide => hub.show(TRICKS, Vec::new()),
        Action::Map if hub.map.is_some() => hub.show(MAP, Vec::new()),
        Action::Pause => hub.show_pause(),
        _ => Ok(()),
    };
    if let Err(e) = next {
        error!("HUB_MENU: {e}");
    }
    if !hub.open.is_empty() {
        return;
    }
    hub.dimmer = None;
    menu.fe_suspended = false;
    match done {
        Action::Replay => replay.enter(),
        Action::Map => {
            menu.open_section("MAPS");
        }
        Action::Travel => travel.requested.extend(hub.travel.take()),
        _ => {}
    }
}

fn render(
    mut hub: ResMut<HubMenu>,
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<crate::scoring_hud::HudMaterial>>,
) {
    let hub = &mut *hub;
    if hub.open.is_empty() && hub.slots.is_empty() {
        return;
    }
    let shown = hub.dimmer.iter().map(|dark| (DIMMER, dark)).chain(hub.letterbox.iter().map(|frame| (LETTERBOX, frame))).chain(hub.open.iter().map(|open| (open.page, &open.runtime)));
    let draws: Vec<_> = shown.flat_map(|(page, runtime)| {
        let draws = crate::apt_scene::draw(&runtime.bindings.movie, &runtime.vm, &hub.pages[page].shapes).unwrap_or_else(|e| { error_once!("HUB_MENU: a page is not drawn: {e}"); Vec::new() });
        if page == MAP { runtime.bindings.map.draw(draws) } else { draws }
    }).collect();
    for draw in &draws {
        if hub.textures.contains_key(&draw.texture) {
            continue;
        }
        let file = draw.texture.strip_prefix("../menu-movies/").unwrap_or(&draw.texture);
        let (size, bytes) = if draw.texture.is_empty() {
            ([1, 1], vec![255; 4])
        } else {
            let size = hub.sizes.get(&draw.texture).copied().unwrap_or_default();
            (size, std::fs::read(hub.root.join(file)).unwrap_or_default())
        };
        if bytes.is_empty() || bytes.len() != size[0] as usize * size[1] as usize * 4 {
            continue;
        }
        hub.textures.insert(draw.texture.clone(), images.add(Image::new(
            Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            TextureDimension::D2, bytes, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD,
        )));
    }
    let textures = &hub.textures;
    crate::scoring_hud::render_draws(&mut commands, &mut meshes, &mut materials, &mut hub.slots, &draws,
        |t| textures.get(t).cloned(), MENU_Z, true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pad_presses_become_the_menus_keys() {
        assert_eq!([0x1000, 0x2000, 1, 2, 4, 8, 0x10, 0].map(key), [Some(2), Some(3), Some(12), Some(13), Some(14), Some(15), None, None]);
        assert_eq!(script("20:10, 22.5:1000,x"), vec![(20.0, 0x10), (22.5, 0x1000)]);
    }
}
