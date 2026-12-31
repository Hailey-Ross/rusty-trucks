//! The trick analyzer HUD (`source/screens/hud2/trickanalyser`) and a small loader for HUD movies of the menu movie
//! set. Details: docs/hails-additions/31-retail-menus.md#trick-analyzer
use crate::{
    apt_movie::Movie,
    apt_scene::{compose, Draw, Fill, Vertex},
    apt_stage::{Stage, StageNatives},
    apt_vm::{Value, Vm},
    input::{gesture_catalog::Group, gesture_mapping},
    physics::SkaterRuntime,
    presentation_run::Presenter,
    retail_menu_movies::{MenuImage, RetailMenuMovies},
    retail_menus::RetailMenus,
    scoring_hud::{render_draws, HudMaterial, Slot},
};
use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use skate_core::{
    graph::intents::IntentMap,
    input::gesture::{Recognizer, Settings},
};
use std::{
    collections::{BTreeMap, VecDeque},
    path::Path,
    sync::{Arc, Mutex},
};

// ---------------------------------------------------------------- the on-screen help switches

/// The three on-screen help meters (bytes +159 / +160 / +161 of the settings object `[8306707C]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meter {
    Analyzer,
    Pump,
    Manual,
}

/// Which meters are on. All start off; the switches are saved with the game settings (825004B0 / 824FFD10).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HudMeters {
    on: [bool; 3],
}

impl HudMeters {
    pub(crate) fn on(&self, meter: Meter) -> bool {
        self.on[meter as usize]
    }
    /// `HUD2.Set*Enabled` (828532C0): this meter only, the others keep their value.
    pub(crate) fn set(&mut self, meter: Meter, on: bool) {
        self.on[meter as usize] = on;
    }
    /// The Show* events (82579FD0): this meter on, the other two off.
    pub(crate) fn show_only(&mut self, meter: Meter) {
        self.on = [false; 3];
        self.set(meter, true);
    }
    /// The pause menu's On-Screen Help rows (8261EC50): 0 trick analyzer, 1 manual meter; each turns the other off.
    pub(crate) fn toggle_row(&mut self, row: i32) {
        let (meter, other) = match row {
            0 => (Meter::Analyzer, Meter::Manual),
            1 => (Meter::Manual, Meter::Analyzer),
            _ => return,
        };
        self.set(meter, !self.on(meter));
        self.set(other, false);
    }
}

// ---------------------------------------------------------------- HUD movies of the menu movie set

/// One HUD movie of the menu movie set (a mod's override included) on its own stage. `N` answers its natives.
pub(crate) struct HudMovie<N: StageNatives> {
    stage: Stage,
    pub(crate) natives: N,
}

impl<N: StageNatives> HudMovie<N> {
    /// `None`: the set has no such movie.
    pub(crate) fn load(key: &str, movies: &BTreeMap<String, Movie>, natives: N) -> Result<Option<Self>, String> {
        Self::load_with(key, movies, natives, &[])
    }
    /// `globals`: what the front end's root movie defines before a screen loads.
    pub(crate) fn load_with(key: &str, movies: &BTreeMap<String, Movie>, mut natives: N, globals: &[(String, Value)]) -> Result<Option<Self>, String> {
        if !movies.contains_key(key) {
            return Ok(None);
        }
        let mut stage = Stage::new(&natives)?;
        // The main movie's default; the HUD movies add it to their positions.
        stage.vm.set(stage.vm.global, "Screen_EdgeOffset", Value::Number(0.0))?;
        for (name, value) in globals {
            stage.vm.set(stage.vm.global, name.as_str(), value.clone())?;
        }
        stage.load_root(key, movies, &mut natives)?;
        Ok(Some(Self { stage, natives }))
    }
    /// `screen.SetState(n)`, the call every HUD component makes on its movie.
    pub(crate) fn set_state(&mut self, state: i32) -> Result<(), String> {
        self.stage.call_path("_level0.screen.SetState", vec![Value::Number(state.into())], &mut self.natives)?;
        Ok(())
    }
    pub(crate) fn call(&mut self, path: &str, args: Vec<Value>) -> Result<Value, String> {
        self.stage.call_path(path, args, &mut self.natives)
    }
    pub(crate) fn update(&mut self, seconds: f32, movies: &BTreeMap<String, Movie>) -> Result<(), String> {
        self.stage.update(seconds * 1000.0, movies, &mut self.natives)
    }
    fn clip(&self, name: &str) -> Option<usize> {
        let vm = &self.stage.vm;
        let Value::Object(root) = vm.get(vm.global, "_level0") else { return None };
        match vm.get(root, name) {
            Value::Object(id) => Some(id),
            _ => None,
        }
    }
    /// The matrix of a visible clip on the movie's root, for what the engine draws in its place.
    pub(crate) fn place(&self, name: &str) -> Option<[f32; 6]> {
        let id = self.clip(name)?;
        let level = self.stage.levels().first()?;
        self.stage
            .vm
            .get(id, "_visible")
            .truth()
            .then(|| crate::apt_movie::clip_matrix(&level.movie, &self.stage.vm, id))
    }
    /// The movie's draws, split where the engine's own drawing goes: below, and from the root clip `above` up (which
    /// must be the movie's topmost clip).
    pub(crate) fn draws(&mut self, set: &RetailMenuMovies, above: &str) -> Result<(Vec<Draw>, Vec<Draw>), String> {
        let mut all = self.stage.draw(|key, movie| set.scene(key, movie))?;
        let Some(id) = self.clip(above) else { return Ok((all, Vec::new())) };
        let visible = self.stage.vm.get(id, "_visible");
        self.stage.vm.set(id, "_visible", Value::Bool(false))?;
        let below = self.stage.draw(|key, movie| set.scene(key, movie)).map(|d| d.len());
        self.stage.vm.set(id, "_visible", visible)?;
        let top = all.split_off(below?.min(all.len()));
        Ok((all, top))
    }
}

/// The retained draw slots and textures of one hosted HUD movie; it outlives a reload of the movie.
#[derive(Default)]
pub(crate) struct HudMovieView {
    slots: Vec<Slot>,
    textures: BTreeMap<String, Handle<Image>>,
}

fn rgba_image(width: u32, height: u32, bytes: Vec<u8>) -> Image {
    Image::new(
        Extent3d { width, height, depth_or_array_layers: 1 },
        TextureDimension::D2,
        bytes,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

impl HudMovieView {
    /// After an override changed: a mod's bitmap may have replaced a texture.
    pub(crate) fn forget_textures(&mut self) {
        self.textures.clear();
    }
    /// Draws on the HUD layer; textures resolve against the menu movie set in `root`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn show(
        &mut self,
        draws: &[Draw],
        set: &RetailMenuMovies,
        root: &Path,
        z: f32,
        commands: &mut Commands,
        images: &mut Assets<Image>,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<HudMaterial>,
    ) {
        for draw in draws {
            if self.textures.contains_key(&draw.texture) {
                continue;
            }
            // A solid unit has no texture: plain white.
            let image = if draw.texture.is_empty() {
                Some((1, 1, vec![255; 4]))
            } else {
                match set.image(&draw.texture) {
                    Some(MenuImage::Retail { path, width, height }) => std::fs::read(root.join(path))
                        .ok()
                        .filter(|b| b.len() == width as usize * height as usize * 4)
                        .map(|b| (width, height, b)),
                    Some(MenuImage::Mod(m)) => Some((m.width, m.height, m.rgba.clone())),
                    None => None,
                }
            };
            let (width, height, bytes) = image.unwrap_or_else(|| {
                warn!("HUD movie texture missing: {}", draw.texture);
                (1, 1, vec![0; 4])
            });
            self.textures.insert(draw.texture.clone(), images.add(rgba_image(width, height, bytes)));
        }
        let textures = &self.textures;
        render_draws(commands, meshes, materials, &mut self.slots, draws, |t| textures.get(t).cloned(), z, true);
    }
}

// ---------------------------------------------------------------- the stick trace and the trick it belongs to

/// Retail's numbers (82694260, 8266B560, 82696030).
#[derive(Clone, Debug)]
pub(crate) struct Rules {
    /// Input ticks a finished trace stays before it clears.
    pub hold_ticks: u32,
    pub scale: f32,
    pub half_width: f32,
    /// Samples closer than this on both axes count as still.
    pub still_distance: f32,
    pub still_limit: u32,
}
impl Default for Rules {
    fn default() -> Self {
        Self { hold_ticks: 180, scale: 50.0, half_width: 2.0, still_distance: 0.01, still_limit: 5 }
    }
}

const RING: usize = 201;
const PATH_LIMIT: usize = 200;
const PENDING: usize = 16;

/// The component's data object (8266B560 / 8266B4D8).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct TrickData {
    pub gesture: String,
    pub stance: bool,
    /// Quads, four corners each.
    pub vertices: Vec<[f32; 2]>,
    pub changed: bool,
}

/// Right stick history and the recognized gestures waiting for their trick.
#[derive(Default)]
pub(crate) struct Tracker {
    /// Newest first.
    ring: VecDeque<[f32; 2]>,
    frame: u64,
    pending: Vec<(String, u64)>,
    /// A trick was found: the next gesture starts over.
    found: bool,
    held: u32,
    pub trick: TrickData,
}

impl Tracker {
    fn clear(&mut self) {
        self.pending.clear();
        self.found = false;
        self.held = 0;
        self.trick = TrickData { changed: true, ..TrickData::default() };
    }

    /// One input tick (826962D8, 82696030).
    pub(crate) fn tick(&mut self, sample: [f32; 2], recognized: &[String], active: bool, rules: &Rules) {
        if self.found {
            self.held += 1;
            if self.held >= rules.hold_ticks {
                self.clear();
            }
        }
        self.frame += 1;
        self.ring.push_front(sample);
        self.ring.truncate(RING);
        for gesture in recognized.iter().filter(|_| active) {
            if self.found {
                self.clear();
            }
            if self.pending.len() < PENDING {
                self.pending.push((gesture.clone(), self.frame));
            }
        }
    }

    /// A trick began (82693EA0): the first waiting gesture that can make it gives the trace. `gesture`: the name of
    /// the trick record's first gesture, `None` without a record.
    pub(crate) fn trick_began(
        &mut self,
        trick: u64,
        makes: impl Fn(&str, u64) -> bool,
        gesture: Option<String>,
        stance: bool,
        rules: &Rules,
    ) -> bool {
        let Some(end) = self.pending.iter().find(|(g, _)| makes(g, trick)).map(|(_, frame)| *frame) else {
            return false;
        };
        let path = path(&self.ring, self.frame, end, rules);
        self.trick.stance = stance;
        if let Some(gesture) = gesture {
            self.trick.gesture = gesture;
        }
        if path.len() > 1 {
            self.trick.vertices = quads(&path, rules);
        }
        self.trick.changed = true;
        self.found = true;
        true
    }
}

/// The stick path up to the gesture's end, newest to oldest, averaged over five samples (82694260).
fn path(ring: &VecDeque<[f32; 2]>, frame: u64, end: u64, rules: &Rules) -> Vec<[f32; 2]> {
    let age = (frame.saturating_sub(2).max(end) - end) as usize;
    let count = ring.len().min(PATH_LIMIT);
    let mut out = Vec::new();
    let (mut previous, mut still) = ([0.0f32; 2], 0);
    for i in age..count {
        let p = ring[i];
        if (p[0] - previous[0]).abs() < rules.still_distance && (p[1] - previous[1]).abs() < rules.still_distance {
            still += 1;
            if still >= rules.still_limit {
                break;
            }
        }
        previous = p;
        let mut sum = [0.0f32; 2];
        for k in i as i64 - 2..=i as i64 + 2 {
            let s = ring[k.clamp(age as i64, count as i64 - 1) as usize];
            sum = [sum[0] + s[0], sum[1] + s[1]];
        }
        out.push([sum[0] * 0.2, sum[1] * 0.2]);
    }
    out
}

/// One quad per segment from the oldest point on, widened along x only (8266B560); the first one's corners cross.
fn quads(path: &[[f32; 2]], rules: &Rules) -> Vec<[f32; 2]> {
    let points: Vec<[f32; 2]> = path.iter().rev().map(|p| [p[0] * rules.scale, p[1] * rules.scale]).collect();
    let side = |p: [f32; 2], sign: f32| [p[0] + sign * rules.half_width, p[1]];
    points
        .windows(2)
        .enumerate()
        .flat_map(|(i, s)| {
            let first = if i == 0 { -1.0 } else { 1.0 };
            [side(s[0], first), side(s[0], -first), side(s[1], -1.0), side(s[1], 1.0)]
        })
        .collect()
}

/// The trace's first `vertices` corners in the movie, in one color (824FA4A0 draws a quad list).
fn trace_draw(vertices: &[[f32; 2]], matrix: [f32; 6], color: [f32; 3]) -> Option<Draw> {
    let at = |p: [f32; 2]| {
        let m = compose(matrix, [1.0, 0.0, 0.0, 1.0, p[0], p[1]]);
        Vertex { position: [m[4], m[5]], uv: [0.0; 2] }
    };
    let vertices: Vec<Vertex> =
        vertices.chunks_exact(4).flat_map(|q| [0, 1, 2, 0, 2, 3].map(|i| at(q[i]))).collect();
    (!vertices.is_empty()).then(|| Draw {
        texture: String::new(),
        vertices,
        multiply: [color[0], color[1], color[2], 1.0],
        add: [0.0; 4],
        fill: Fill::Solid,
    })
}

// ---------------------------------------------------------------- the HUD component

const STATE_SHOW: i32 = 1;
const STATE_HIDE: i32 = 2;
const STATE_GESTURE: i32 = 3;

/// The component `trickanalyzer` (vtable 82305E7C): what it tells the movie and how much of the trace it draws.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Component {
    active: bool,
    segments: usize,
    second: bool,
    finished: bool,
}
impl Default for Component {
    fn default() -> Self {
        Self { active: false, segments: 1, second: false, finished: false }
    }
}

impl Component {
    fn restart(&mut self) {
        (self.segments, self.second, self.finished) = (1, false, false);
    }
    /// 82C0F870: a change of the switch shows or hides the movie.
    fn set_enabled(&mut self, on: bool) -> Option<i32> {
        if on == self.active {
            return None;
        }
        self.active = on;
        self.restart();
        Some(if on { STATE_SHOW } else { STATE_HIDE })
    }
    /// 82669950: new data starts the trace over; a gesture already shown is refreshed first.
    fn update(&mut self, changed: &mut bool) -> Option<i32> {
        if !self.active || !std::mem::take(changed) {
            return None;
        }
        let shown = self.finished;
        self.restart();
        shown.then_some(STATE_GESTURE)
    }
    /// One retail render (82669A08): a segment more every second one; the gesture shows with the last segment.
    fn render(&mut self, vertices: usize) -> Option<i32> {
        if vertices == 0 {
            return None;
        }
        if self.second {
            self.segments += 1;
        }
        self.second = !self.second;
        if self.segments * 4 != vertices {
            return None;
        }
        self.finished = true;
        Some(STATE_GESTURE)
    }
    fn drawn(&self, vertices: usize) -> usize {
        (self.segments * 4).min(vertices)
    }
}

// ---------------------------------------------------------------- the movie's natives

const MOVIE: &str = "source/screens/hud2/trickanalyser";

#[derive(Default)]
pub(crate) struct AnalyzerNatives {
    gesture: String,
    stance: bool,
    /// `HUDComponents.PlayerStance_IsRegular`: the natural stance.
    regular: bool,
    switch: bool,
}

impl StageNatives for AnalyzerNatives {
    fn objects(&self) -> Vec<String> {
        ["HUDComponents", "ScreenManager", "Tricks"].map(String::from).to_vec()
    }
    fn call(&mut self, vm: &mut Vm, object: &str, method: &str, _args: Vec<Value>) -> Result<Value, String> {
        Ok(match (object, method) {
            ("HUDComponents", "TrickAnalyzer_GetTrickData") => {
                Value::Object(vm.array(vec![Value::Text(self.gesture.clone()), Value::Bool(self.stance)])?)
            }
            ("HUDComponents", "PlayerStance_IsRegular") => Value::Bool(self.regular),
            ("Tricks", "IsStanceTrickGesturesFlipped") => {
                let stance = skate_core::trick_guide::Stance { regular: self.regular, alternate: self.switch, ..Default::default() };
                Value::Bool(skate_core::trick_guide::gestures_flipped(stance))
            }
            _ => Value::Undefined,
        })
    }
}

// ---------------------------------------------------------------- the engine side

/// Data the analyzer needs, read when it is first switched on.
struct Source {
    recognizers: Vec<Recognizer>,
    maximum_misses: u8,
    color: [f32; 3],
    /// The tricks (record keys) each gesture can make.
    makes: BTreeMap<String, Vec<u64>>,
}

const GROUPS: [Group; 7] =
    [Group::Square, Group::Nose, Group::Tail, Group::Nose90, Group::Tail90, Group::NoseN90, Group::TailN90];

/// The record keys of the normal and mirrored trick of a gesture in each of the seven gesture maps.
fn tricks_of(gesture: &str) -> Vec<u64> {
    let mut intents = IntentMap::new();
    intents.insert(gesture, 1.0);
    GROUPS
        .into_iter()
        .flat_map(|group| [false, true].map(|mirrored| gesture_mapping::select(group, &intents, mirrored)))
        .flatten()
        .map(|name| skate_data::attrib_hash::hash(&name.to_ascii_lowercase()))
        .collect()
}

/// A `Vector3` field's bytes (big-endian floats as hex) times 1 / 255.
fn color_of(hex: &str) -> Option<[f32; 3]> {
    let word = |i: usize| u32::from_str_radix(hex.get(i * 8..i * 8 + 8)?, 16).ok().map(f32::from_bits);
    Some([word(0)?, word(1)?, word(2)?].map(|v| v / 255.0))
}

impl Source {
    fn load(root: &Path) -> Result<Self, String> {
        let data = skate_data::collections::Collections::load(root)?;
        let misses = data.field("recognizer", "right_stick", "NumTicksPatternNotInRangeBeforeCulling")?;
        let color = data.field("Hash_0058105591BB96CB", "Hash_9C94534A5628B11F", "Hash_5CCF6D6EB3511F3D")?;
        let mut recognizers = Vec::new();
        // The right stick's files in the input manager's order (82695A68).
        for file in ["skater.pat", "skater90.pat", "skaterN90.pat", "skater_air.pat", "skater_fingerflip.pat"] {
            let patterns = skate_data::gesture_patterns::load(&root.join("private/stock/data/joystick").join(file))?;
            recognizers.push(Recognizer::new(patterns)?);
        }
        let makes = recognizers
            .iter()
            .flat_map(|r| r.patterns())
            .map(|p| (p.name.clone(), tricks_of(&p.name)))
            .collect();
        Ok(Self {
            recognizers,
            maximum_misses: u8::from_str_radix(&misses.data, 16).map_err(|e| e.to_string())?,
            color: color_of(&color.data).ok_or("trick analyzer color is not a Vector3")?,
            makes,
        })
    }
    fn recognize(&mut self, sample: [f32; 2]) -> Vec<String> {
        // The difficulty only changes the gesture speed, which nothing here reads.
        let settings = || Settings { maximum_misses: self.maximum_misses, difficulty: 0 };
        self.recognizers
            .iter_mut()
            .filter_map(|r| r.sample(sample, settings()).map(|hit| r.patterns()[hit.pattern].name.clone()))
            .collect()
    }
}

/// Above the challenge HUD, below the central messages.
const Z: f32 = 29.7;
/// The console renders 30 frames a second and the trace advances per render.
const RENDERS_PER_SECOND: f32 = 30.0;
const MAX_RENDERS: usize = 4;

#[derive(Resource, Default)]
pub(crate) struct Analyzer {
    pub(crate) rules: Rules,
    requested: bool,
    loading: Arc<Mutex<Option<Source>>>,
    source: Option<Source>,
    tracker: Tracker,
    component: Component,
    screen: Option<HudMovie<AnalyzerNatives>>,
    /// The movie was looked for in the current set.
    tried: bool,
    view: HudMovieView,
    renders: f32,
    generation: u64,
}

impl Analyzer {
    /// Reads the data on its own thread (the collections file is large).
    fn request(&mut self, root: &Path) {
        if std::mem::replace(&mut self.requested, true) {
            return;
        }
        let (slot, root) = (self.loading.clone(), root.to_owned());
        std::thread::spawn(move || match Source::load(&root) {
            Ok(source) => {
                if let Ok(mut slot) = slot.lock() {
                    *slot = Some(source);
                }
            }
            Err(e) => warn!("HUD_ANALYZER off: {e}"),
        });
    }
    /// The next frame loads the movie again and shows it from the start.
    fn unload(&mut self) {
        self.screen = None;
        self.tried = false;
        self.component = Component::default();
        self.view.forget_textures();
    }
    fn send(&mut self, state: Option<i32>) {
        let (Some(state), Some(screen)) = (state, self.screen.as_mut()) else { return };
        screen.natives.gesture.clone_from(&self.tracker.trick.gesture);
        screen.natives.stance = self.tracker.trick.stance;
        if let Err(e) = screen.set_state(state) {
            error!("HUD_ANALYZER SetState({state}): {e}");
            self.screen = None;
        }
    }
    /// One frame of the shown HUD: the component's calls, the movie, its draws with the trace between.
    fn frame(&mut self, on: bool, seconds: f32, set: &RetailMenuMovies) -> Vec<Draw> {
        let state = self.component.set_enabled(on);
        self.send(state);
        let state = self.component.update(&mut self.tracker.trick.changed);
        self.send(state);
        if !on {
            return Vec::new();
        }
        let corners = self.tracker.trick.vertices.len();
        self.renders = (self.renders + seconds * RENDERS_PER_SECOND).min(MAX_RENDERS as f32);
        while self.renders >= 1.0 {
            self.renders -= 1.0;
            let state = self.component.render(corners);
            self.send(state);
        }
        let color = self.source.as_ref().map(|s| s.color);
        let trace = &self.tracker.trick.vertices[..self.component.drawn(corners)];
        let Some(screen) = self.screen.as_mut() else { return Vec::new() };
        let result = screen.update(seconds, &set.movies).and_then(|()| screen.draws(set, "mGestureAnim"));
        match result {
            Ok((mut draws, gesture)) => {
                if let (Some(matrix), Some(color)) = (screen.place("mTrickAnalyzer"), color) {
                    draws.extend(trace_draw(trace, matrix, color));
                }
                draws.extend(gesture);
                draws
            }
            Err(e) => {
                error!("HUD_ANALYZER: {e}");
                self.screen = None;
                Vec::new()
            }
        }
    }
}

fn enabled(presenter: Option<&Presenter>) -> bool {
    presenter.and_then(|p| p.meters.lock().ok().map(|m| m.on(Meter::Analyzer))).unwrap_or(false)
}

fn sample(
    mut analyzer: ResMut<Analyzer>,
    presenter: Option<Res<Presenter>>,
    controls: Option<Res<crate::physics::PlayerControls>>,
    skater: Option<Res<SkaterRuntime>>,
) {
    let (Some(controls), Some(skater)) = (controls, skater) else { return };
    let on = enabled(presenter.as_deref());
    let analyzer = &mut *analyzer;
    let words = controls.controller.words();
    // The manager negates y and has its own dead zone (gesture_input.rs).
    let stick = [f32::from_bits(words[9]), -f32::from_bits(words[10])].map(|v| if v.abs() < 0.1 { 0.0 } else { v });
    let recognized = analyzer.source.as_mut().filter(|_| on).map(|s| s.recognize(stick)).unwrap_or_default();
    // Not on foot (826941B8).
    let on_board = skater.player_input.physical.state.category_12 != 500;
    analyzer.tracker.tick(stick, &recognized, on && on_board, &analyzer.rules);
}

type Hiding<'w> = (
    Option<Res<'w, crate::fe_backdrop::FeHud>>,
    Option<Res<'w, crate::graphics_menu::Menu>>,
    Option<Res<'w, RetailMenus>>,
    Option<Res<'w, crate::movie_player::MoviePlayer>>,
);

#[allow(clippy::too_many_arguments)]
fn update(
    mut commands: Commands,
    mut analyzer: ResMut<Analyzer>,
    presenter: Option<Res<Presenter>>,
    (challenges, living, ftl, races, contests): (
        Option<Res<crate::challenges::Challenges>>, Option<Res<crate::living_world::LivingWorldSettings>>,
        Option<Res<crate::ftl_host::FollowTheLeader>>, Option<Res<crate::race_host::Races>>, Option<Res<crate::contest_host::Contests>>,
    ),
    mut skater: ResMut<SkaterRuntime>,
    guide: Option<Res<crate::trick_guide_host::TrickGuideData>>,
    map: Res<crate::map_transition::CurrentMap>,
    movies: Option<Res<RetailMenuMovies>>,
    config: Res<crate::config::Config>,
    time: Res<Time>,
    (fe_hud, overlay, menus, movie_player): Hiding,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<HudMaterial>>,
) {
    // The challenge systems take the began list while they run; without them it is taken here, on or off.
    let opted_in = crate::challenges::opted_in(living, challenges.as_ref().map(Res::clone), ftl, races, contests);
    let began = match challenges {
        Some(c) if opted_in => c.tricks_began_this_frame.clone(),
        _ => skater.scoring.take_announced(),
    };
    let Some(movies) = movies else { return };
    let on = enabled(presenter.as_deref());
    let analyzer = &mut *analyzer;
    if on {
        analyzer.request(&config.asset_root);
    }
    if analyzer.source.is_none() {
        analyzer.source = analyzer.loading.lock().ok().and_then(|mut s| s.take());
    }
    if analyzer.generation != map.generation {
        analyzer.generation = map.generation;
        analyzer.tracker = Tracker::default();
        analyzer.unload();
    }
    if movies.is_changed() {
        analyzer.unload();
    }
    let (regular, switch) = (skater.animation.regular_stance(), skater.animation.riding_switch());
    let on_board = skater.player_input.physical.state.category_12 != 500;
    if let Some(source) = analyzer.source.as_ref().filter(|_| on && on_board) {
        let makes = |gesture: &str, trick: u64| source.makes.get(gesture).is_some_and(|t| t.contains(&trick));
        for trick in began {
            let gesture = guide.as_ref().and_then(|g| {
                let (_, t) = g.0.tricks.iter().find(|(k, _)| *k == trick)?;
                let slot = t.entry.slots.first()?;
                Some(g.0.slot_names(slot, skate_core::trick_guide::Stance { regular, ..Default::default() })[0].clone())
            });
            analyzer.tracker.trick_began(trick, makes, gesture, regular != switch, &analyzer.rules);
        }
    }
    if on && !analyzer.tried {
        analyzer.tried = true;
        match HudMovie::load(MOVIE, &movies.movies, AnalyzerNatives { regular, switch, ..Default::default() }) {
            Ok(Some(screen)) => analyzer.screen = Some(screen),
            Ok(None) => warn!("HUD_ANALYZER: the menu movie set has no {MOVIE} (Refresh Game Files)"),
            Err(e) => error!("HUD_ANALYZER could not load: {e}"),
        }
    }
    if let Some(screen) = analyzer.screen.as_mut() {
        (screen.natives.regular, screen.natives.switch) = (regular, switch);
    }
    let hidden = crate::scoring_hud::gameplay_hud_hidden(
        fe_hud.as_deref(),
        overlay.as_deref(),
        menus.as_deref(),
        crate::scoring_hud::movie_hides_hud(movie_player.as_deref()),
    );
    // Hidden (paused, a front-end screen, HUD Off): the trace waits.
    let draws = if hidden { Vec::new() } else { analyzer.frame(on, time.delta_secs(), &movies) };
    let root = crate::retail_menu_movies::set_root(&config);
    analyzer.view.show(&draws, &movies, &root, Z, &mut commands, &mut images, &mut meshes, &mut materials);
}

const SAVED: [(&str, Meter); 3] =
    [("hud.trick_analyzer", Meter::Analyzer), ("hud.pump_meter", Meter::Pump), ("hud.manual_meter", Meter::Manual)];

fn load_saved(presenter: Option<Res<Presenter>>, stored: Option<Res<crate::retail_menus::StoredSettings>>) {
    let (Some(presenter), Some(stored)) = (presenter, stored) else { return };
    let Ok(mut meters) = presenter.meters.lock() else { return };
    for (id, meter) in SAVED {
        if let Some(on) = stored.flag(id) {
            meters.set(meter, on);
        }
    }
}

/// Saves the player's switches as they change; a mod's value is not saved.
fn save_changed(
    presenter: Option<Res<Presenter>>,
    holds: Option<Res<crate::modding::world_tuning::MeterHolds>>,
    stored: Option<ResMut<crate::retail_menus::StoredSettings>>,
) {
    let (Some(presenter), Some(mut stored)) = (presenter, stored) else { return };
    let Ok(meters) = presenter.meters.lock().map(|m| *m) else { return };
    let flags = SAVED.map(|(id, meter)| {
        let now = meters.on(meter);
        (id, holds.as_deref().map_or(now, |h| h.player(meter, now)))
    });
    if flags.iter().any(|(id, on)| stored.flag(id).unwrap_or(false) != *on) {
        stored.save_flags(flags);
    }
}

/// The pause menu's On-Screen Help rows switch the meters; the rows read which are on (their "off" labels).
fn sync_rows(menus: Option<ResMut<RetailMenus>>, presenter: Option<Res<Presenter>>) {
    let (Some(mut menus), Some(presenter)) = (menus, presenter) else { return };
    let Ok(mut meters) = presenter.meters.lock() else { return };
    if !menus.help_rows.is_empty() {
        for row in std::mem::take(&mut menus.help_rows) {
            meters.toggle_row(row);
        }
    }
    use crate::crossbar_host::sub_option_facts::{MANUAL_METER, TRICK_ANALYZER};
    for (fact, meter) in [(TRICK_ANALYZER, Meter::Analyzer), (MANUAL_METER, Meter::Manual)] {
        let want = f64::from(u8::from(meters.on(meter)));
        if menus.context.facts.get(fact).copied().unwrap_or(0.0) != want {
            menus.context.facts.insert(fact.into(), want);
        }
    }
}

pub(crate) fn install(app: &mut App) {
    app.init_resource::<Analyzer>()
        .add_systems(PostStartup, load_saved)
        .add_systems(
            FixedUpdate,
            sample.after(crate::app::SimulationSet::Physics).run_if(crate::graphics_menu::gameplay_active),
        )
        .add_systems(
            Update,
            (sync_rows, save_changed, update).chain().after(crate::app::FrameSet::Physics).after(crate::challenges::CareerResultSet),
        );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str) -> u64 {
        skate_data::attrib_hash::hash(name)
    }
    fn makes(gesture: &str, trick: u64) -> bool {
        tricks_of(gesture).contains(&trick)
    }

    #[test]
    fn the_switches_follow_each_retail_writer() {
        let mut m = HudMeters::default();
        assert!([Meter::Analyzer, Meter::Pump, Meter::Manual].iter().all(|k| !m.on(*k)), "all off at first");
        m.toggle_row(1);
        m.toggle_row(0);
        assert_eq!((m.on(Meter::Analyzer), m.on(Meter::Manual)), (true, false), "a row turns the other off");
        m.set(Meter::Manual, true);
        assert!(m.on(Meter::Analyzer), "the script setter leaves the others");
        m.toggle_row(0);
        assert_eq!(m, HudMeters::default(), "switching off clears the other too");
        m.set(Meter::Manual, true);
        m.show_only(Meter::Pump);
        assert_eq!(m.on, [false, true, false]);
        m.toggle_row(7);
        assert_eq!(m.on, [false, true, false]);
    }

    #[test]
    fn the_help_rows_switch_the_meters_and_their_labels() {
        use crate::crossbar_host::sub_option_facts::{MANUAL_METER, TRICK_ANALYZER};
        let mut app = App::new();
        app.insert_resource(RetailMenus::new(skate_core::menus::MenuData::default(), true))
            .init_resource::<Presenter>()
            .add_systems(Update, sync_rows);
        let mut facts = |row: Option<i32>| {
            app.world_mut().resource_mut::<RetailMenus>().help_rows.extend(row);
            app.update();
            let menus = app.world().resource::<RetailMenus>();
            [TRICK_ANALYZER, MANUAL_METER].map(|f| menus.context.facts.get(f).copied().unwrap_or(0.0))
        };
        assert_eq!(facts(None), [0.0, 0.0]);
        assert_eq!(facts(Some(0)), [1.0, 0.0]);
        assert_eq!(facts(None), [1.0, 0.0], "a row is applied once");
        assert_eq!(facts(Some(1)), [0.0, 1.0]);
        assert_eq!(facts(Some(1)), [0.0, 0.0]);
    }

    #[test]
    fn the_switches_are_saved_and_come_back() {
        let dir = std::env::temp_dir().join(format!("skate3rust-meters-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("game-settings.json");
        let session = || {
            let mut app = App::new();
            app.insert_resource(crate::retail_menus::StoredSettings::load(path.clone()))
                .init_resource::<Presenter>()
                .add_systems(PostStartup, load_saved)
                .add_systems(Update, save_changed);
            app.update();
            app
        };
        let read = |app: &App| *app.world().resource::<Presenter>().meters.lock().unwrap();
        let mut app = session();
        assert_eq!(read(&app), HudMeters::default());
        assert!(!path.exists(), "nothing saved until a switch changes");
        app.world().resource::<Presenter>().meters.lock().unwrap().toggle_row(1);
        app.update();
        assert!(path.exists());
        let mut app = session();
        assert_eq!((read(&app).on(Meter::Manual), read(&app).on(Meter::Analyzer)), (true, false));
        app.world().resource::<Presenter>().meters.lock().unwrap().toggle_row(1);
        app.update();
        assert_eq!(read(&session()), HudMeters::default(), "off is saved too");
        let mut app = session();
        crate::modding::world_tuning::set(app.world_mut(), "dev.a", "hud_meters", Some(serde_json::json!({"trick_analyzer": true}))).unwrap();
        app.update();
        assert!(read(&app).on(Meter::Analyzer));
        assert_eq!(read(&session()), HudMeters::default(), "a mod's value is not saved");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_gesture_makes_its_normal_and_mirrored_trick() {
        assert!(makes("Kickflip", key("kickflip")) && makes("Kickflip", key("heelflip")));
        assert!(!makes("Kickflip", key("varialkickflip")));
        assert!(!makes("NoSuchGesture", key("kickflip")));
    }

    #[test]
    fn the_trace_belongs_to_the_trick_that_began() {
        let rules = Rules::default();
        let mut t = Tracker::default();
        for i in 0..10 {
            t.tick([0.0, i as f32 * 0.1], &[], true, &rules);
        }
        t.tick([0.0, 1.0], &["Kickflip".into()], true, &rules);
        assert!(!t.trick_began(key("hardflip"), makes, Some("x".into()), true, &rules));
        assert_eq!(t.trick, TrickData::default(), "no gesture for it: nothing changes");
        assert!(t.trick_began(key("kickflip"), makes, Some("kickflip".into()), true, &rules));
        assert_eq!((t.trick.gesture.as_str(), t.trick.stance, t.trick.changed), ("kickflip", true, true));
        assert_eq!(t.trick.vertices.len() % 4, 0);
        assert!(!t.trick.vertices.is_empty());
        // A record without data keeps the name; the next gesture clears.
        assert!(t.trick_began(key("heelflip"), makes, None, false, &rules));
        assert_eq!((t.trick.gesture.as_str(), t.trick.stance), ("kickflip", false));
        t.trick.changed = false;
        t.tick([0.0, 1.0], &["Ollie".into()], true, &rules);
        assert_eq!(t.trick, TrickData { changed: true, ..TrickData::default() });
        assert_eq!(t.pending.len(), 1);
    }

    #[test]
    fn a_found_trick_clears_after_180_ticks_and_on_foot_gestures_do_not_wait() {
        let rules = Rules::default();
        let mut t = Tracker::default();
        t.tick([0.0, 1.0], &["Kickflip".into()], false, &rules);
        assert!(t.pending.is_empty());
        t.tick([0.0, 1.0], &["Kickflip".into()], true, &rules);
        assert!(t.trick_began(key("kickflip"), makes, Some("kickflip".into()), true, &rules));
        for _ in 0..179 {
            t.tick([0.0; 2], &[], true, &rules);
        }
        assert_eq!(t.trick.gesture, "kickflip");
        t.tick([0.0; 2], &[], true, &rules);
        assert!(t.trick.gesture.is_empty() && t.trick.vertices.is_empty() && t.pending.is_empty());
        for _ in 0..20 {
            t.tick([0.0; 2], &["Ollie".into()], true, &rules);
        }
        assert_eq!(t.pending.len(), PENDING);
    }

    #[test]
    fn the_path_averages_five_samples_and_stops_at_rest() {
        let rules = Rules::default();
        // Newest first: a line, then the stick at rest.
        let mut ring: VecDeque<[f32; 2]> = (0..6).map(|i| [1.0 - i as f32 * 0.1, 0.0]).collect();
        ring.extend([[0.0; 2]; 20]);
        let p = path(&ring, 100, 100, &rules);
        // The first rest sample moved from 0.5, so the fifth still one is the sixth at rest.
        assert_eq!(p.len(), 6 + 5);
        assert!((p[0][0] - (1.0 + 1.0 + 1.0 + 0.9 + 0.8) * 0.2).abs() < 1e-6);
        assert!((p[2][0] - 0.8).abs() < 1e-6);
        // A gesture that ended 10 ticks ago skips the 8 newest samples.
        assert_eq!(path(&ring, 100, 90, &rules).len(), 4);
    }

    #[test]
    fn segments_are_quads_two_units_wide() {
        let rules = Rules::default();
        // Newest first: the trace runs from (0, 0) to (0, 1) to (1, 1).
        let q = quads(&[[1.0, 1.0], [0.0, 1.0], [0.0, 0.0]], &rules);
        assert_eq!(q[..4], [[-2.0, 0.0], [2.0, 0.0], [-2.0, 50.0], [2.0, 50.0]]);
        assert_eq!(q[4..], [[2.0, 50.0], [-2.0, 50.0], [48.0, 50.0], [52.0, 50.0]]);
        let d = trace_draw(&q[..4], [2.0, 0.0, 0.0, 1.0, 100.0, 10.0], [1.0, 0.5, 0.0]).unwrap();
        assert_eq!((d.vertices.len(), d.vertices[1].position), (6, [104.0, 10.0]));
        assert_eq!(d.multiply, [1.0, 0.5, 0.0, 1.0]);
        assert!(trace_draw(&[], [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], [1.0; 3]).is_none());
    }

    #[test]
    fn the_gesture_shows_when_the_trace_is_complete() {
        let mut c = Component::default();
        let mut changed = true;
        assert_eq!(c.update(&mut changed), None, "hidden: the data waits");
        assert!(changed);
        assert_eq!((c.set_enabled(true), c.set_enabled(true)), (Some(STATE_SHOW), None));
        assert_eq!(c.update(&mut changed), None, "no gesture shown yet");
        assert!(!changed);
        // Three segments: one more every second render.
        let states: Vec<_> = (0..7).map(|_| c.render(12)).collect();
        assert_eq!(states, [None, None, None, Some(3), Some(3), None, None]);
        assert_eq!((c.drawn(12), c.finished), (12, true));
        changed = true;
        assert_eq!(c.update(&mut changed), Some(STATE_GESTURE), "cleared data refreshes the gesture");
        assert_eq!((c.segments, c.finished, c.render(0)), (1, false, None));
        assert_eq!(c.set_enabled(false), Some(STATE_HIDE));
    }

    #[test]
    fn the_trace_color_is_three_big_endian_floats() {
        assert_eq!(color_of("437F0000000000004318CCCD"), Some([1.0, 0.0, f32::from_bits(0x4318CCCD) / 255.0]));
        assert_eq!(color_of("437F0000"), None);
    }

    #[test]
    fn a_missing_movie_is_no_hud() {
        assert!(HudMovie::load(MOVIE, &BTreeMap::new(), AnalyzerNatives::default()).unwrap().is_none());
    }

    #[test]
    #[ignore = "requires private menu movies"]
    fn the_disc_movie_shows_the_trace_and_the_gesture() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT"));
        let set = RetailMenuMovies::read(&root.join("private/menu-movies")).unwrap();
        let source = Source::load(&root).unwrap();
        assert!(source.makes["Kickflip"].contains(&key("kickflip")));
        let mut a = Analyzer { source: Some(source), ..Default::default() };
        a.screen = HudMovie::load(MOVIE, &set.movies, AnalyzerNatives { regular: true, ..Default::default() }).unwrap();
        assert!(a.screen.is_some());
        assert!(a.frame(false, 0.016, &set).is_empty(), "off draws nothing");
        let backer = a.frame(true, 0.016, &set).len();
        assert!(backer > 0, "the backer shows");
        for i in 0..10 {
            a.tracker.tick([0.0, i as f32 * 0.1], &[], true, &a.rules);
        }
        a.tracker.tick([0.0, 1.0], &["Kickflip".into()], true, &a.rules);
        assert!(a.tracker.trick_began(key("kickflip"), makes, Some("ollie_kickflip".into()), true, &a.rules));
        let first = a.frame(true, 0.04, &set);
        assert_eq!(first.len(), backer + 1, "the backer and the trace");
        let mut last = Vec::new();
        for _ in 0..60 {
            last = a.frame(true, 0.04, &set);
        }
        assert!(last.len() > backer + 1, "the gesture follows");
        assert!(a.screen.is_some(), "no script error");
        a.tracker.clear();
        for _ in 0..60 {
            last = a.frame(true, 0.04, &set);
        }
        assert_eq!(last.len(), backer, "cleared: the backer alone");
        // The trick table and the movie spell this one with different capitals.
        for i in 0..10 {
            a.tracker.tick([0.0, i as f32 * 0.1], &[], true, &a.rules);
        }
        a.tracker.tick([0.0, 1.0], &["Kickflip".into()], true, &a.rules);
        assert!(a.tracker.trick_began(key("kickflip"), makes, Some("grind_5_0_Grind".into()), true, &a.rules));
        for _ in 0..60 {
            last = a.frame(true, 0.04, &set);
        }
        assert!(last.len() > backer + 1, "the 5-0 gesture shows");
        assert!(a.screen.is_some());
    }
}
