//! The Hall of Meat score HUD (`source/screens/hud2/homscoring`). Values: `skate_core::hall_of_meat::BailHud`; details:
//! docs/hails-additions/42-challenges.md#hall-of-meat-score-hud
use crate::{
    apt_scene::Draw,
    apt_stage::StageNatives,
    apt_vm::{Value, Vm},
    fe_language::{format_typed, number_string, Arg, NumberFormat},
    hud_analyser::{HudMovie, HudMovieView},
    retail_menu_movies::RetailMenuMovies,
    scoring_hud::HudMaterial,
    ui_audio::FrontendSound,
};
use bevy::prelude::*;
use skate_core::{
    challenges::timers::DurationFormat,
    hall_of_meat::{BailHud, HudEvent},
    player::conditioner_capabilities::ConditionerCapabilityContext,
};

const MOVIE: &str = "source/screens/hud2/homscoring";
const STATE_SHOW: i32 = 1;
const STATE_HIDE: i32 = 2;
const STATE_REFRESH: i32 = 3;
/// Between the manual meter and the central messages.
const Z: f32 = 29.7;
/// The `speed` text type's factors from m/s and unit words (824FE968).
const METRIC_SPEED: (f64, &str) = (3.6, "ID_COMMON_KMPH");
const IMPERIAL_SPEED: (f64, &str) = (2.25, "ID_COMMON_MPH");
/// The `fe` records the movie's scripts name as `FE_SOUND_<NAME>`.
const SOUNDS: [&str; 2] = ["hom_transition", "hom_score_red"];

fn localized(id: &str) -> String {
    crate::language::string(id).unwrap_or_else(|| id.to_owned())
}

/// The movie's natives (8265FE70, 8265FF30, 82660028, 82660130, 826601E8).
#[derive(Default)]
pub(crate) struct HomNatives {
    values: BailHud,
    imperial: bool,
    sounds: Vec<String>,
}

impl HomNatives {
    /// A row text such as `{0:speed}` with its number (825AAAA8).
    fn typed_text(&self, id: &str, number: &str) -> String {
        let format = NumberFormat::current();
        let typed = |kind: &str, arg: &str| {
            let value = arg.trim().parse::<f64>().unwrap_or(0.0);
            match kind {
                "speed" => {
                    let (factor, word) = if self.imperial { IMPERIAL_SPEED } else { METRIC_SPEED };
                    Some(format!("{} {}", format.float(value * factor, 0), localized(word)))
                }
                "distance" => Some(skate_core::career_stats::distance_text(
                    value,
                    self.imperial,
                    &|x, decimals| format.float(x, decimals),
                    &localized("ID_COMMON_METRIC_DISTANCE"),
                    &localized("ID_COMMON_METRIC_NEW_FEET"),
                )),
                _ => None,
            }
        };
        format_typed(&format, &localized(id), &[number.to_owned()], typed)
    }
}

fn numbers(vm: &mut Vm, values: impl IntoIterator<Item = f64>) -> Result<Value, String> {
    Ok(Value::Object(vm.array(values.into_iter().map(Value::Number).collect())?))
}

impl StageNatives for HomNatives {
    fn objects(&self) -> Vec<String> {
        ["Audio", "FELanguage", "HUDComponents", "ScreenManager"].map(String::from).to_vec()
    }
    fn call(&mut self, vm: &mut Vm, object: &str, method: &str, args: Vec<Value>) -> Result<Value, String> {
        let v = &self.values;
        let text = |i: usize| args.get(i).map(Value::text).unwrap_or_default();
        match (object, method) {
            ("HUDComponents", "HOM_GetScore") => Ok(Value::Number(v.total.into())),
            ("HUDComponents", "HOM_GetBonusScores") => numbers(
                vm,
                [v.speed_points, v.fall_points, v.air_points, v.time_points, v.rotation_points].map(f64::from),
            ),
            ("HUDComponents", "HOM_GetBonusData") => {
                let measured = [v.start_speed, v.max_fall, v.max_air, v.duration, v.rotation];
                let mut items: Vec<Value> = measured.map(|x| Value::Number(x.into())).to_vec();
                // Five "show this line without points" switches the model writer (82774828) never sets.
                items.extend([false; 5].map(Value::Bool));
                Ok(Value::Object(vm.array(items)?))
            }
            // Vehicles, props, body tweak, peds, skaters. The model writer always gives 0 skaters.
            ("HUDComponents", "HOM_GetBonusCollisionData") => {
                let count = |hits: &[u32]| Value::Number(hits.len() as f64);
                let items =
                    vec![count(&v.vehicles), count(&v.props), Value::Bool(v.tweak.is_some()), count(&v.peds), count(&[])];
                Ok(Value::Object(vm.array(items)?))
            }
            ("HUDComponents", "HOM_GetBonusCollisionScore") => {
                let points = |hits: &[u32]| hits.iter().map(|&p| f64::from(p)).collect::<Vec<_>>();
                let items = vec![
                    numbers(vm, points(&v.vehicles))?,
                    numbers(vm, points(&v.props))?,
                    Value::Number(v.tweak.unwrap_or(0).into()),
                    numbers(vm, points(&v.peds))?,
                    numbers(vm, [])?,
                ];
                Ok(Value::Object(vm.array(items)?))
            }
            ("FELanguage", "GetLocalizedFormatNumberString") => {
                let value = match args.first() {
                    Some(Value::Number(n)) => Arg::Number(*n),
                    _ => Arg::Undefined,
                };
                Ok(Value::Text(number_string(&NumberFormat::current(), &value, None)))
            }
            ("FELanguage", "GetLocalizedFormatStringCustom") => Ok(Value::Text(self.typed_text(&text(0), &text(1)))),
            ("FELanguage", "GetLocaleText") => Ok(Value::Text(localized(&text(0)))),
            ("FELanguage", "GetLocalizedTime") => {
                let seconds = args.first().map_or(0.0, |a| a.number() as f32);
                Ok(Value::Text(format!("#{}", DurationFormat::default().time_text(seconds))))
            }
            ("Audio", "PlaySound") => {
                if let Some(Value::Text(name)) = args.first() {
                    self.sounds.push(name.clone());
                }
                Ok(Value::Undefined)
            }
            ("ScreenManager", "OnLoaded") => {
                let global = vm.global;
                for name in SOUNDS {
                    vm.set(global, format!("FE_SOUND_{}", name.to_ascii_uppercase()), Value::Text(name.into()))?;
                }
                Ok(Value::Undefined)
            }
            _ => Ok(Value::Undefined),
        }
    }
}

/// The HUD component's switches: visible (model +8), shown (component +0x10) and the model's change flag.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Component {
    visible: bool,
    shown: bool,
    changed: bool,
}

impl Component {
    fn event(&mut self, event: &HudEvent, enabled: bool) {
        match event {
            HudEvent::Bail { opened, .. } => {
                if *opened {
                    self.visible = enabled;
                }
                self.changed |= enabled;
            }
            HudEvent::Clear => self.visible = false,
        }
    }
    /// The show / hide edge (82C0F870), then the refresh of a shown component whose model changed (82667500,
    /// 82667498). A change while hidden waits for the next show.
    fn states(&mut self) -> impl Iterator<Item = i32> {
        let edge = (std::mem::replace(&mut self.shown, self.visible) != self.visible)
            .then_some(if self.visible { STATE_SHOW } else { STATE_HIDE });
        let refresh = (self.shown && std::mem::take(&mut self.changed)).then_some(STATE_REFRESH);
        edge.into_iter().chain(refresh)
    }
}

/// When the HUD may show and what it shows. The numbers come from `Challenges::hom_feed`.
#[derive(Resource)]
pub(crate) struct HomHud {
    /// The Hall of Meat challenge's HUD group is up (`HUD2.SetHOMHudGroup`).
    in_challenge: bool,
    /// `HOM.EnableHOMVisuals`.
    visuals: bool,
    /// Game Settings > Hall of Meat mode: bails outside challenges show the HUD too.
    mode: bool,
    /// A challenge of any kind runs: the mode does not count.
    challenge: bool,
    component: Component,
    screen: Option<HudMovie<HomNatives>>,
    /// The movie was looked for in the current set.
    tried: bool,
    /// The hide animation is over.
    idle: bool,
    view: HudMovieView,
    generation: u64,
}

impl Default for HomHud {
    fn default() -> Self {
        Self {
            in_challenge: false,
            visuals: true,
            mode: false,
            challenge: false,
            component: Component::default(),
            screen: None,
            tried: false,
            idle: true,
            view: HudMovieView::default(),
            generation: 0,
        }
    }
}

impl HomHud {
    pub(crate) fn set_in_challenge(&mut self, on: bool) {
        self.in_challenge = on;
        if !on {
            self.component.visible = false;
        }
    }
    pub(crate) fn disable_visuals(&mut self) {
        self.visuals = false;
    }
    /// The run is over: its HUD group goes and the visuals come back on.
    pub(crate) fn leave_challenge(&mut self) {
        self.set_in_challenge(false);
        self.visuals = true;
    }
    fn enabled(&self) -> bool {
        if self.challenge || self.in_challenge { self.in_challenge && self.visuals } else { self.mode }
    }
    fn conditioner(&self) -> ConditionerCapabilityContext {
        ConditionerCapabilityContext {
            in_front_end: false,
            hall_of_meat_enabled: self.mode,
            challenge_query_active: self.challenge || self.in_challenge,
            challenge_configuration_enabled: self.in_challenge && self.visuals,
        }
    }
    fn unload(&mut self) {
        self.screen = None;
        self.tried = false;
        self.idle = true;
        self.component = Component::default();
        self.view.forget_textures();
    }
    /// Each event's states go out with that event's values, so no hit is lost or counted twice.
    fn run(&mut self, events: Vec<HudEvent>, seconds: f32, set: &RetailMenuMovies) -> Result<Vec<Draw>, String> {
        let enabled = self.enabled();
        let Self { component, screen, idle, .. } = self;
        let Some(screen) = screen.as_mut() else {
            for event in &events {
                component.event(event, enabled);
            }
            component.states().for_each(drop);
            return Ok(Vec::new());
        };
        let mut send = |component: &mut Component, screen: &mut HudMovie<HomNatives>| {
            component.states().try_for_each(|state| {
                *idle = false;
                screen.set_state(state)
            })
        };
        for event in events {
            component.event(&event, enabled);
            if let HudEvent::Bail { values, .. } = event {
                if enabled {
                    screen.natives.values = values;
                }
            }
            send(component, screen)?;
        }
        send(component, screen)?;
        if *idle {
            return Ok(Vec::new());
        }
        screen.update(seconds, &set.movies)?;
        let draws = screen.draws(set, "")?.0;
        *idle = !component.shown && draws.is_empty();
        Ok(draws)
    }
    fn frame(&mut self, events: Vec<HudEvent>, seconds: f32, set: &RetailMenuMovies) -> Vec<Draw> {
        self.run(events, seconds, set).unwrap_or_else(|e| {
            error!("HUD_HOM: {e}");
            self.screen = None;
            Vec::new()
        })
    }
}

/// The minimap is away while the bail's score shows (82774E88, 82774648).
const MINIMAP_HIDER: &str = "hall_of_meat";

/// The setting and the running challenge reach the HUD and the skater's capability mask (the camera's answer to a broken bone).
#[allow(clippy::too_many_arguments)]
fn sync_mode(
    mut hud: ResMut<HomHud>,
    menus: Option<Res<crate::retail_menus::RetailMenus>>,
    challenges: Option<Res<crate::challenges::Challenges>>,
    ftl: Option<Res<crate::ftl_host::FollowTheLeader>>,
    races: Option<Res<crate::race_host::Races>>,
    contests: Option<Res<crate::contest_host::Contests>>,
    skater: Option<ResMut<crate::physics::SkaterRuntime>>,
    minimap: Option<ResMut<crate::hud_minimap::MinimapIcons>>,
) {
    let bailing = challenges.as_ref().is_some_and(|c| c.hom_feed.is_open());
    hud.mode = menus.as_deref().is_some_and(crate::retail_menus::hall_of_meat_mode);
    hud.challenge = challenges.is_some_and(|c| c.run.is_some() || c.tutorial.is_some())
        || ftl.is_some_and(|f| f.run.is_some() || f.hom.is_some() || f.one_up.is_some() || f.activity.is_some())
        || races.is_some_and(|r| r.run.is_some())
        || contests.is_some_and(|c| c.run.is_some());
    let context = hud.conditioner();
    if let Some(mut skater) = skater.filter(|s| s.conditioner != context) {
        skater.conditioner = context;
    }
    if let Some(mut minimap) = minimap {
        // The choice made as the bail opened, like the score HUD's.
        let hide = bailing && hud.component.visible;
        if minimap.hidden_by().any(|by| by == MINIMAP_HIDER) != hide {
            minimap.set_hidden(MINIMAP_HIDER, hide);
        }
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
    mut hud: ResMut<HomHud>,
    challenges: Option<ResMut<crate::challenges::Challenges>>,
    map: Res<crate::map_transition::CurrentMap>,
    movies: Option<Res<RetailMenuMovies>>,
    config: Res<crate::config::Config>,
    time: Res<Time>,
    (fe_hud, overlay, menus, movie_player): Hiding,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<HudMaterial>>,
    mut sounds: MessageWriter<FrontendSound>,
) {
    let events = challenges.filter(|c| !c.hom_feed.is_empty()).map(|mut c| c.hom_feed.take()).unwrap_or_default();
    let Some(movies) = movies else { return };
    let hud = &mut *hud;
    if hud.generation != map.generation || movies.is_changed() {
        hud.generation = map.generation;
        hud.unload();
    }
    if hud.enabled() && !std::mem::replace(&mut hud.tried, true) {
        match HudMovie::load(MOVIE, &movies.movies, HomNatives::default()) {
            Ok(Some(screen)) => hud.screen = Some(screen),
            Ok(None) => warn!("HUD_HOM: the menu movie set has no {MOVIE} (Refresh Game Files)"),
            Err(e) => error!("HUD_HOM could not load: {e}"),
        }
    }
    if let Some(screen) = hud.screen.as_mut() {
        screen.natives.imperial = menus.as_deref().is_some_and(crate::retail_menus::imperial);
    }
    let mut draws = hud.frame(events, time.delta_secs(), &movies);
    let hidden = crate::scoring_hud::gameplay_hud_hidden(
        fe_hud.as_deref(),
        overlay.as_deref(),
        menus.as_deref(),
        crate::scoring_hud::movie_hides_hud(movie_player.as_deref()),
    );
    if hidden {
        draws.clear();
    }
    if let Some(screen) = hud.screen.as_mut() {
        for name in std::mem::take(&mut screen.natives.sounds) {
            if !hidden {
                sounds.write(FrontendSound::named(&name));
            }
        }
    }
    let root = crate::retail_menu_movies::set_root(&config);
    hud.view.show(&draws, &movies, &root, Z, &mut commands, &mut images, &mut meshes, &mut materials);
}

pub(crate) fn install(app: &mut App) {
    app.init_resource::<HomHud>().add_systems(
        Update,
        (sync_mode, update).chain().after(crate::app::FrameSet::Physics).after(crate::challenges::CareerResultSet),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bail() -> BailHud {
        BailHud {
            total: 12_345,
            start_speed: 10.0,
            max_fall: 4.5,
            max_air: 1.5,
            duration: 3.25,
            rotation: 400.0,
            speed_points: 100,
            fall_points: 200,
            air_points: 300,
            time_points: 400,
            rotation_points: 500,
            vehicles: vec![1000, 500],
            props: vec![250],
            tweak: Some(500),
            peds: vec![750],
        }
    }

    fn ask(natives: &mut HomNatives, method: &str) -> (Vm, Value) {
        let mut vm = Vm::new();
        let value = natives.call(&mut vm, "HUDComponents", method, Vec::new()).unwrap();
        (vm, value)
    }

    fn items(vm: &Vm, value: &Value) -> Vec<Value> {
        let Value::Object(id) = value else { panic!("an array") };
        let n = vm.get(*id, "length").number() as usize;
        (0..n).map(|i| vm.get(*id, &i.to_string())).collect()
    }

    #[test]
    fn the_natives_answer_in_the_movies_order() {
        let mut n = HomNatives { values: bail(), ..Default::default() };
        let plain = |v: &[f64]| v.iter().map(|x| Value::Number(*x)).collect::<Vec<_>>();
        assert_eq!(ask(&mut n, "HOM_GetScore").1, Value::Number(12_345.0));
        let (vm, scores) = ask(&mut n, "HOM_GetBonusScores");
        assert_eq!(items(&vm, &scores), plain(&[100.0, 200.0, 300.0, 400.0, 500.0]));
        let (vm, data) = ask(&mut n, "HOM_GetBonusData");
        let data = items(&vm, &data);
        assert_eq!(data[..5], plain(&[10.0, 4.5, 1.5, 3.25, 400.0]));
        assert_eq!(data[5..], vec![Value::Bool(false); 5]);
        let (vm, counts) = ask(&mut n, "HOM_GetBonusCollisionData");
        let expected = [Value::Number(2.0), Value::Number(1.0), Value::Bool(true), Value::Number(1.0), Value::Number(0.0)];
        assert_eq!(items(&vm, &counts), expected);
        let (vm, points) = ask(&mut n, "HOM_GetBonusCollisionScore");
        let points = items(&vm, &points);
        assert_eq!(items(&vm, &points[0]), plain(&[1000.0, 500.0]));
        assert_eq!(items(&vm, &points[1]), plain(&[250.0]));
        assert_eq!(points[2], Value::Number(500.0));
        assert_eq!(items(&vm, &points[3]), plain(&[750.0]));
        assert!(items(&vm, &points[4]).is_empty());
    }

    #[test]
    fn a_bail_shows_refreshes_and_hides_in_retails_order() {
        let mut c = Component::default();
        let mut send = |event: Option<HudEvent>, enabled: bool| {
            if let Some(event) = event {
                c.event(&event, enabled);
            }
            c.states().collect::<Vec<_>>()
        };
        let values = |opened| Some(HudEvent::Bail { opened, values: bail() });
        assert_eq!(send(values(true), true), [STATE_SHOW, STATE_REFRESH]);
        assert_eq!(send(None, true), [0; 0], "nothing changed");
        assert_eq!(send(values(false), true), [STATE_REFRESH]);
        assert_eq!(send(Some(HudEvent::Clear), true), [STATE_HIDE]);
        assert_eq!(send(Some(HudEvent::Clear), true), [0; 0]);
        assert_eq!(send(values(true), false), [0; 0], "off: the bail shows nothing");
        assert_eq!(send(values(false), true), [0; 0], "it shows only from a bail's start");
        assert_eq!(send(values(true), true), [STATE_SHOW, STATE_REFRESH]);
    }

    #[test]
    fn only_a_hall_of_meat_run_or_the_mode_enables_the_hud() {
        let mut hud = HomHud::default();
        assert!(!hud.enabled(), "plain free skate");
        hud.set_in_challenge(true);
        assert!(hud.enabled());
        hud.disable_visuals();
        assert!(!hud.enabled(), "a DisableHOM row");
        hud.leave_challenge();
        assert!(!hud.enabled());
        hud.mode = true;
        assert!(hud.enabled());
        assert_eq!(hud.conditioner().capabilities() & 4, 4, "a broken bone reaches the camera");
        hud.challenge = true;
        assert!(!hud.enabled(), "another challenge runs");
        assert_eq!(hud.conditioner().capabilities() & 4, 0);
    }

    #[test]
    fn speed_and_distance_follow_the_units() {
        let mut n = HomNatives::default();
        assert!(n.typed_text("{0:speed}", "10").starts_with("36 "));
        assert!(n.typed_text("{0:distance}", "4.5").starts_with("4.5 "));
        n.imperial = true;
        assert!(n.typed_text("{0:speed}", "20").starts_with("45 "));
        assert!(n.typed_text("{0:distance}", "4.5").starts_with("13.5 "));
    }

    #[test]
    #[ignore = "requires private menu movies"]
    fn the_disc_movie_shows_a_bail_and_hides_again() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT"));
        let set = RetailMenuMovies::read(&root.join("private/menu-movies")).unwrap();
        let screen = HudMovie::load(MOVIE, &set.movies, HomNatives::default()).unwrap();
        let mut hud = HomHud { screen, ..Default::default() };
        assert!(hud.screen.is_some());
        hud.set_in_challenge(true);
        assert!(hud.frame(Vec::new(), 0.033, &set).is_empty(), "nothing before the first bail");
        let quiet = BailHud { vehicles: Vec::new(), props: Vec::new(), peds: Vec::new(), tweak: None, ..bail() };
        let settle = |hud: &mut HomHud, event: HudEvent| {
            hud.run(vec![event], 0.033, &set).unwrap();
            (0..120).map(|_| hud.run(Vec::new(), 0.033, &set).unwrap()).last().unwrap()
        };
        let vertices = |draws: &[Draw]| draws.iter().map(|d| d.vertices.len()).sum::<usize>();
        let few = BailHud { total: 1, speed_points: 0, fall_points: 0, air_points: 0, time_points: 0, rotation_points: 0, ..quiet.clone() };
        let score_only = vertices(&settle(&mut hud, HudEvent::Bail { opened: true, values: few }));
        assert!(score_only > 0, "the score shows");
        let metrics = vertices(&settle(&mut hud, HudEvent::Bail { opened: false, values: quiet }));
        assert!(metrics > score_only, "the bonus lines show: {metrics} over {score_only}");
        let hits = vertices(&settle(&mut hud, HudEvent::Bail { opened: false, values: bail() }));
        assert!(hits > metrics, "the collision lines show: {hits} over {metrics}");
        let after = settle(&mut hud, HudEvent::Clear);
        assert!(after.is_empty() && hud.idle, "hidden once the skater is up");
        assert!(hud.screen.is_some(), "no script error");
    }
}
