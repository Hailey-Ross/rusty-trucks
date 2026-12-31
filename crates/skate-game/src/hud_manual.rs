//! The manual balance meter HUD (`source/screens/hud2/manualmeter`). Rules: `skate_core::manual_meter`; details:
//! docs/hails-additions/31-retail-menus.md#manual-meter
use crate::{
    apt_scene::Draw,
    apt_stage::StageNatives,
    apt_vm::{Value, Vm},
    hud_analyser::{HudMovie, HudMovieView, Meter},
    physics::SkaterRuntime,
    presentation_run::Presenter,
    retail_menu_movies::RetailMenuMovies,
    scoring_hud::HudMaterial,
};
use bevy::prelude::*;
use skate_core::{
    manual_meter::{Cue, Input, ManualMeter, Mode},
    physics::filtered_state::FilteredCategory,
};

const MOVIE: &str = "source/screens/hud2/manualmeter";
const STATE_HIDE: i32 = 6;
const STATE_SHOW: i32 = 7;
/// Beside the trick analyzer, below the central messages.
const Z: f32 = 29.6;

/// The movie asks the engine nothing; it only reports that it loaded.
#[derive(Default)]
pub(crate) struct NoNatives;

impl StageNatives for NoNatives {
    fn objects(&self) -> Vec<String> {
        vec!["ScreenManager".into()]
    }
    fn call(&mut self, _vm: &mut Vm, _object: &str, _method: &str, _args: Vec<Value>) -> Result<Value, String> {
        Ok(Value::Undefined)
    }
}

/// What the HUD component tells the movie (8266A310, 8266A220 / 8266A278).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Component {
    active: bool,
    mode: Mode,
    sent: i32,
}

impl Component {
    fn set_enabled(&mut self, on: bool) -> Option<i32> {
        (std::mem::replace(&mut self.active, on) != on).then_some(if on { STATE_SHOW } else { STATE_HIDE })
    }
    /// The side is chosen as the mode changes, not as the arrow crosses the middle; the same state is not sent twice.
    fn mode_state(&mut self, meter: &ManualMeter) -> Option<i32> {
        if std::mem::replace(&mut self.mode, meter.mode) == meter.mode {
            return None;
        }
        let state = meter.movie_state();
        (std::mem::replace(&mut self.sent, state) != state).then_some(state)
    }
}

#[derive(Resource, Default)]
pub(crate) struct ManualHud {
    meter: ManualMeter,
    component: Component,
    screen: Option<HudMovie<NoNatives>>,
    /// The movie was looked for in the current set.
    tried: bool,
    view: HudMovieView,
    generation: u64,
}

impl ManualHud {
    /// The next frame loads the movie again and shows it from the start.
    fn unload(&mut self) {
        self.screen = None;
        self.tried = false;
        self.component = Component::default();
        self.view.forget_textures();
    }
    fn frame(&mut self, on: bool, seconds: f32, set: &RetailMenuMovies) -> Vec<Draw> {
        let shown = self.component.set_enabled(on);
        let mode = on.then(|| self.component.mode_state(&self.meter)).flatten();
        let value = self.meter.movie_value();
        let Some(screen) = self.screen.as_mut() else { return Vec::new() };
        let mut run = || -> Result<Vec<Draw>, String> {
            for state in [shown, mode].into_iter().flatten() {
                screen.set_state(state)?;
            }
            if !on {
                return Ok(Vec::new());
            }
            // The component passes the number as text (825D3B38).
            screen.call("_global.MeterForManualing.Update", vec![Value::Text(value.to_string())])?;
            screen.update(seconds, &set.movies)?;
            Ok(screen.draws(set, "")?.0)
        };
        run().unwrap_or_else(|e| {
            error!("HUD_MANUAL: {e}");
            self.screen = None;
            Vec::new()
        })
    }
}

fn enabled(presenter: Option<&Presenter>) -> bool {
    presenter.and_then(|p| p.meters.lock().ok().map(|m| m.on(Meter::Manual))).unwrap_or(false)
}

/// The `fe` records 955AAC0B4FF09C4D / A38AE3D662E50818 (8255E080 -> 82482B10).
fn cue_sound(cue: Cue) -> &'static str {
    match cue {
        Cue::Enter => "manual_good",
        Cue::Lost => "manual_bad",
    }
}

/// The writer runs only while the meter is on (8255E080).
fn sample(
    mut hud: ResMut<ManualHud>,
    presenter: Option<Res<Presenter>>,
    controls: Option<Res<crate::physics::PlayerControls>>,
    skater: Option<Res<SkaterRuntime>>,
    mut sounds: MessageWriter<crate::ui_audio::FrontendSound>,
) {
    let (Some(controls), Some(skater)) = (controls, skater) else { return };
    if !enabled(presenter.as_deref()) {
        return;
    }
    let physical = &skater.player_input.physical;
    let cue = hud.meter.step(Input {
        stick_y: f32::from_bits(controls.controller.words()[10]),
        manual: physical.ground.flag_325 != 0,
        airborne: physical.filtered_state_0 == FilteredCategory::Air as u32,
    });
    if let Some(cue) = cue {
        sounds.write(crate::ui_audio::FrontendSound::named(cue_sound(cue)));
    }
}

type Hiding<'w> = (
    Option<Res<'w, crate::fe_backdrop::FeHud>>,
    Option<Res<'w, crate::graphics_menu::Menu>>,
    Option<Res<'w, crate::retail_menus::RetailMenus>>,
    Option<Res<'w, crate::movie_player::MoviePlayer>>,
);

#[allow(clippy::too_many_arguments)]
fn update(
    mut commands: Commands,
    mut hud: ResMut<ManualHud>,
    presenter: Option<Res<Presenter>>,
    map: Res<crate::map_transition::CurrentMap>,
    movies: Option<Res<RetailMenuMovies>>,
    config: Res<crate::config::Config>,
    time: Res<Time>,
    (fe_hud, overlay, menus, movie_player): Hiding,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<HudMaterial>>,
) {
    let Some(movies) = movies else { return };
    let on = enabled(presenter.as_deref());
    let hud = &mut *hud;
    if hud.generation != map.generation {
        hud.generation = map.generation;
        hud.meter = ManualMeter::default();
        hud.unload();
    }
    if movies.is_changed() {
        hud.unload();
    }
    if on && !std::mem::replace(&mut hud.tried, true) {
        match HudMovie::load(MOVIE, &movies.movies, NoNatives) {
            Ok(Some(screen)) => hud.screen = Some(screen),
            Ok(None) => warn!("HUD_MANUAL: the menu movie set has no {MOVIE} (Refresh Game Files)"),
            Err(e) => error!("HUD_MANUAL could not load: {e}"),
        }
    }
    let hidden = crate::scoring_hud::gameplay_hud_hidden(
        fe_hud.as_deref(),
        overlay.as_deref(),
        menus.as_deref(),
        crate::scoring_hud::movie_hides_hud(movie_player.as_deref()),
    );
    let draws = if hidden { Vec::new() } else { hud.frame(on, time.delta_secs(), &movies) };
    let root = crate::retail_menu_movies::set_root(&config);
    hud.view.show(&draws, &movies, &root, Z, &mut commands, &mut images, &mut meshes, &mut materials);
}

pub(crate) fn install(app: &mut App) {
    app.init_resource::<ManualHud>()
        .add_systems(
            FixedUpdate,
            sample.after(crate::app::SimulationSet::Physics).run_if(crate::graphics_menu::gameplay_active),
        )
        .add_systems(
            Update,
            update.after(crate::app::FrameSet::Physics).after(crate::challenges::CareerResultSet),
        );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cues_play_retails_two_records() {
        assert_eq!(skate_audio::frontend::key(cue_sound(Cue::Enter)), 0x955A_AC0B_4FF0_9C4D);
        assert_eq!(skate_audio::frontend::key(cue_sound(Cue::Lost)), 0xA38A_E3D6_62E5_0818);
    }

    #[test]
    fn the_side_is_chosen_when_the_mode_changes() {
        let mut c = Component::default();
        assert_eq!(c.set_enabled(true), Some(STATE_SHOW));
        assert_eq!(c.set_enabled(true), None);
        let mut meter = ManualMeter::default();
        (meter.value, meter.mode) = (-0.5, Mode::Rollover);
        assert_eq!(c.mode_state(&meter), Some(2));
        meter.value = 0.5;
        assert_eq!(c.mode_state(&meter), None, "crossing the middle alone sends nothing");
        meter.mode = Mode::On;
        assert_eq!(c.mode_state(&meter), Some(5));
        meter.mode = Mode::Primed;
        assert_eq!(c.mode_state(&meter), None, "the same state is not sent twice");
        assert_eq!(c.set_enabled(false), Some(STATE_HIDE));
    }

    #[test]
    #[ignore = "requires private menu movies"]
    fn the_disc_movie_shows_and_moves_its_arrow() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT"));
        let set = RetailMenuMovies::read(&root.join("private/menu-movies")).unwrap();
        let mut hud = ManualHud { screen: HudMovie::load(MOVIE, &set.movies, NoNatives).unwrap(), ..Default::default() };
        assert!(hud.screen.is_some());
        assert!(hud.frame(false, 0.016, &set).is_empty(), "off draws nothing");
        let positions = |draws: &[Draw]| -> Vec<[f32; 2]> { draws.iter().flat_map(|d| d.vertices.iter().map(|v| v.position)).collect() };
        hud.frame(true, 0.04, &set);
        let middle = positions(&hud.frame(true, 0.04, &set));
        assert!(!middle.is_empty(), "the meter shows");
        hud.meter.value = 0.8;
        hud.frame(true, 0.04, &set);
        assert_ne!(positions(&hud.frame(true, 0.04, &set)), middle, "the arrow moved");
        assert!(hud.screen.is_some(), "no script error");
    }
}
