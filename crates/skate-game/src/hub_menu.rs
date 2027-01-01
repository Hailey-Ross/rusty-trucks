//! Skate 2's pause menu, popup and settings screen, each run on its own movie: docs/hails-additions/65-other-skate-games.md#pause-menu
use crate::apt_movie::{Movie, Pending, CLASS_CONSTRUCTOR};
use crate::apt_vm::{Host, ObjectKind, Value, Vm};
use crate::fe_language::{format_string, Arg, NumberFormat};
use std::collections::{BTreeMap, BTreeSet};

/// The front end's input enum (`RegisterAptInputEnum`).
pub const KEYS: [(&str, i32); 7] =
    [("AptNext", 2), ("AptPrevious", 3), ("AptMisc", 5), ("AptLeft", 14), ("AptRight", 15), ("AptUp", 12), ("AptDown", 13)];

/// What a row holds besides its text.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Link,
    /// Bars out of ten.
    Slider(i64),
    /// The chosen value's language id.
    Choice(String),
}

/// One row of the menu: the language id it shows and whether it can be chosen.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub text: String,
    pub enabled: bool,
    pub kind: Kind,
}

impl Row {
    pub fn link(text: impl Into<String>, enabled: bool) -> Self {
        Self { text: text.into(), enabled, kind: Kind::Link }
    }
}

/// Which screen a runtime is.
#[derive(Clone, Debug, PartialEq)]
pub enum Screen {
    Pause,
    /// A question: title and text (language ids); the rows are the answers.
    Popup { title: String, text: String },
    Settings { title: String },
    TrickGuide,
    Map,
    /// The title and the button help around the settings screen.
    LetterBox,
    /// Darkens the game behind the settings.
    Dimmer,
}

impl Screen {
    pub fn movie(&self) -> &'static str {
        match self {
            Self::Pause => "source/screens/starthub/starthubmenu",
            Self::Popup { .. } => "source/screens/popup/sk8popup",
            Self::Settings { .. } => "source/screens/options/options",
            Self::TrickGuide => "source/screens/tricks/trickguide",
            Self::Map => "source/screens/map/challengemap",
            Self::LetterBox => "source/screens/main/letterbox",
            Self::Dimmer => "source/screens/main/dimmer",
        }
    }

    /// The question before quitting the game.
    pub fn quit() -> Self {
        Self::Popup { title: "ID_COMMON_WARNING_TITLE".into(), text: "ID_QUIT_GAME_MESSAGE".into() }
    }

    /// Where the movie keeps the highlighted row.
    fn row(&self) -> &'static str {
        match self {
            Self::Pause => "mHub.mcChallengeInfo.mMenuPicker.mCurrentValue",
            Self::Popup { .. } => "mcPanel.mMenuPicker.mCurrentValue",
            Self::TrickGuide => "screen.mMenuPicker.mCurrentValue",
            _ => "screen.mCurrentIndex",
        }
    }
}

/// The popup's answers: No comes first and is the default.
pub fn answers() -> Vec<Row> {
    ["ID_COMMON_NO", "ID_COMMON_YES"].map(|text| Row::link(text, true)).to_vec()
}

pub struct Bindings {
    pub movie: Movie,
    pub screen: Screen,
    pub rows: Vec<Row>,
    pub cash: i64,
    /// `Audio.PlaySound` names asked for since the last take.
    pub sounds: Vec<String>,
    /// The Trick Guide's lists.
    pub guide: crate::trick_guide_natives::TrickGuideHost,
    pub map: crate::hub_map::MapHost,
    /// The dimmer asked for since the last take.
    pub dimmer: Option<bool>,
    /// Calls for the letterbox's movie since the last take.
    pub letterbox: Vec<(String, Vec<Value>)>,
    /// The screen reported its intro / outro done.
    pub intro_done: bool,
    pub outro_done: bool,
    /// Natives the movie called that nothing answers.
    pub unhandled: BTreeSet<String>,
    classes: BTreeMap<String, usize>,
}

pub struct Runtime {
    pub vm: Vm,
    pub bindings: Bindings,
    controller: usize,
}

const SCREEN_ID: f64 = 600.0;

impl Host for Bindings {
    fn property_changed(&mut self, vm: &mut Vm, object: usize, key: &str) -> Result<(), String> {
        if key == "text" || key == "autoSize" {
            self.movie.text_changed(vm, object)?;
        }
        if ["_xscale", "_yscale", "_rotation", "_width", "_height"].iter().any(|k| key.eq_ignore_ascii_case(k)) {
            self.movie.transform_changed(vm, object, key)?;
        }
        Ok(())
    }

    fn call(&mut self, vm: &mut Vm, object: usize, method: &str, args: Vec<Value>) -> Result<Value, String> {
        if self.movie.method(vm, object, method, &args)? {
            return Ok(Value::Undefined);
        }
        if method == "attachMovie" && self.movie.instances.contains_key(&object) {
            return self.attach(vm, object, &args);
        }
        if matches!(method, "setTextFormat" | "setNewTextFormat") && self.movie.instances.contains_key(&object) {
            if let Some(Value::Object(format)) = args.last() {
                self.movie.set_text_format(vm, object, *format)?;
            }
            return Ok(Value::Undefined);
        }
        if self.screen == Screen::TrickGuide {
            let native = match vm.objects.get(object).map(|o| &o.kind) {
                Some(ObjectKind::Native(name)) => name.clone(),
                _ => String::new(),
            };
            if let Some(value) = self.guide.call(vm, &native, method, &args)? {
                return Ok(value);
            }
        }
        if self.screen == Screen::Map {
            let native = match vm.objects.get(object).map(|o| &o.kind) {
                Some(ObjectKind::Native(name)) => name.clone(),
                _ => String::new(),
            };
            let assets = &self.movie.text_assets;
            if let Some(value) = self.map.call(vm, &|id| assets.localize(id), &native, method, &args)? {
                return Ok(value);
            }
        }
        let native = match vm.objects.get(object).map(|o| &o.kind) {
            Some(ObjectKind::Native(name)) => name.as_str(),
            _ => "global",
        };
        let number = |i: usize| args.get(i).map_or(0.0, Value::number);
        Ok(match (native, method) {
            ("Math", "floor") => Value::Number(number(0).floor()),
            ("Math", "ceil") => Value::Number(number(0).ceil()),
            ("Math", "round") => Value::Number(number(0).round()),
            ("Math", "abs") => Value::Number(number(0).abs()),
            ("Math", "max") => Value::Number(number(0).max(number(1))),
            ("Math", "min") => Value::Number(number(0).min(number(1))),
            ("global", "ASSetPropFlags") => Value::Undefined,
            ("Object", "registerClass") => {
                if let (Some(name), Some(Value::Object(class))) = (args.first(), args.get(1)) {
                    self.classes.insert(name.text(), *class);
                }
                Value::Bool(true)
            }
            ("StartHub", "GetNumOptions") => Value::Number(self.rows.len() as f64),
            ("StartHub", "GetOptionText") => Value::Text(self.rows.get(number(0) as usize).map_or(String::new(), |r| r.text.clone())),
            ("Game", "IsFreeSkateMode") => Value::Bool(true),
            ("Game", "IsPartyPlayMode") => Value::Bool(false),
            // (menu id, row)
            ("Game", "OnMenuGetItemEnabled") => {
                // The pickers look for a row that can be chosen without end: with none, the first counts as one.
                let row = number(1) as usize;
                Value::Bool(self.rows.get(row).is_none_or(|r| r.enabled) || (row == 0 && !self.rows.iter().any(|r| r.enabled)))
            },
            ("Game", "OnMenuHilight" | "OnMenuSelect") => Value::Undefined,
            ("Popup", "GetTitle" | "GetDescription") => match &self.screen {
                Screen::Popup { title, text } => Value::Text(if method == "GetTitle" { title.clone() } else { text.clone() }),
                _ => Value::Undefined,
            },
            ("Game", "GameSettings_GetScreenTitle") => match &self.screen {
                Screen::Settings { title } => Value::Text(title.clone()),
                _ => Value::Undefined,
            },
            ("Game", "GameSettings_GetNumOptions") => Value::Number(self.rows.len() as f64),
            ("Game", "GameSettings_GetOptionType") => Value::Text(match self.rows.get(number(0) as usize).map(|r| &r.kind) {
                Some(Kind::Link) => "option",
                Some(Kind::Slider(_)) => "slider",
                Some(Kind::Choice(_)) => "selector",
                None => "",
            }.into()),
            ("Game", "GameSettings_GetOptionTitle") => Value::Text(self.rows.get(number(0) as usize).map(|r| r.text.clone()).unwrap_or_default()),
            ("Game", "GameSettings_GetIntegerValue") => Value::Number(match self.rows.get(number(0) as usize).map(|r| &r.kind) {
                Some(Kind::Slider(bars)) => *bars as f64,
                _ => 0.0,
            }),
            ("Game", "GameSettings_GetStringValue") => Value::Text(match self.rows.get(number(0) as usize).map(|r| &r.kind) {
                Some(Kind::Choice(text)) => text.clone(),
                _ => String::new(),
            }),
            // "#" shows no help. NOT RETAIL YET: which rows name A is not read from the program.
            ("Game", "GameSettings_GetButtonHelpTextA") => Value::Text(
                if self.rows.iter().any(|r| r.kind == Kind::Link) { "ID_COMMON_SELECT" } else { "#" }.into()),
            ("Game", "GameSettings_GetButtonHelpTextB") => Value::Text("ID_COMMON_BACK".into()),
            ("LetterBox", _) => {
                self.letterbox.push((method.to_owned(), args));
                Value::Undefined
            }
            ("ScreenManager", "EnableDimmer") => {
                self.dimmer = Some(matches!(args.first(), Some(Value::Bool(true))));
                Value::Undefined
            }
            ("Popup", "GetNumOptions") => Value::Number(self.rows.len() as f64),
            ("Popup", "GetOption") => Value::Text(self.rows.get(number(0) as usize).map(|r| r.text.clone()).unwrap_or_default()),
            ("Popup", "IsPopupCancelable") => Value::Bool(false),
            ("FEUnlock", "Cash_GetFormattedCashString") => Value::Text(format!("${}", NumberFormat::current().int(self.cash))),
            // (id, number of arguments, arguments)
            ("FELanguage", "GetLocalizedFormatString") => {
                let given: Vec<_> = args.iter().skip(2).map(|a| match a {
                    Value::Number(n) => Arg::Number(*n),
                    Value::Bool(b) => Arg::Bool(*b),
                    other => Arg::Text(other.text()),
                }).collect();
                let text = self.movie.text_assets.localize(&args.first().map(Value::text).unwrap_or_default());
                Value::Text(format_string(&NumberFormat::current(), &text, &given))
            }
            ("ScreenManager", "OnLoaded") => Value::Undefined,
            ("FEUnlock", "Cash_GetPlayerCashTotal") => Value::Number(self.cash as f64),
            ("FELanguage", "GetLanguage") => Value::Text(crate::language::name().into()),
            ("ScreenManager", "IntroComplete") => {
                self.intro_done = true;
                Value::Undefined
            }
            ("ScreenManager", "OutroComplete") => {
                self.outro_done = true;
                Value::Undefined
            }
            ("ScreenManager", "RegisterScreen") => Value::Undefined,
            ("Audio", "PlaySound") => {
                if let Some(Value::Text(name)) = args.first() {
                    self.sounds.push(name.clone());
                }
                Value::Undefined
            }
            _ => {
                self.unhandled.insert(format!("{native}.{method}"));
                Value::Undefined
            }
        })
    }
}

impl Bindings {
    /// MovieClip.attachMovie(linkage, name, depth[, init]): the new clips' class constructors run before it returns,
    /// nested clips first (as `hud_challenge`).
    fn attach(&mut self, vm: &mut Vm, parent: usize, args: &[Value]) -> Result<Value, String> {
        let text = |i: usize| args.get(i).map(Value::text).unwrap_or_default();
        let init = match args.get(3) {
            Some(Value::Object(o)) => Some(*o),
            _ => None,
        };
        let before = self.movie.immediate.len();
        let depth = args.get(2).map_or(0, crate::apt_vm::to_integer);
        let Some(child) = self.movie.attach(vm, parent, &text(0), &text(1), depth, init)? else { return Ok(Value::Undefined) };
        let queued: Vec<Pending> = self.movie.immediate.drain(before.min(self.movie.immediate.len())..).collect();
        let (mut constructors, rest): (Vec<_>, Vec<_>) = queued.into_iter().partition(|p| p.event == CLASS_CONSTRUCTOR);
        self.movie.immediate.extend(rest);
        constructors.sort_by_key(|p| p.object == child);
        for clip in constructors.into_iter().map(|p| p.object) {
            let class = self.movie.instances.get(&clip).and_then(|i| self.movie.classes.get(&i.character)).copied();
            if let Some(class) = class {
                vm.call_function(class, clip, vec![], self)?;
            }
        }
        Ok(Value::Object(child))
    }
}

impl Runtime {
    /// The screen, built and showing its rows. `sounds`: the `fe` record names, registered as `FE_SOUND_<NAME>`.
    pub fn load(json: &serde_json::Value, sounds: &[String], libraries: &crate::hud_imports::HudLibraries, screen: Screen, rows: Vec<Row>, guide: crate::trick_guide_natives::TrickGuideHost) -> Result<Self, String> {
        let mut runtime = Self::build(json, sounds, libraries, screen, rows, guide)?;
        runtime.start()?;
        Ok(runtime)
    }

    /// The screen before it reads its rows.
    pub fn build(json: &serde_json::Value, sounds: &[String], libraries: &crate::hud_imports::HudLibraries, screen: Screen, rows: Vec<Row>, guide: crate::trick_guide_natives::TrickGuideHost) -> Result<Self, String> {
        let mut vm = Vm::new();
        for name in ["MovieClip", "FELanguage", "FEUnlock", "StartHub", "Math", "Audio", "Mission", "ScreenManager", "Object", "Game", "Popup", "LetterBox", "FETrickTutorial", "FEChallengeMap", "HUDComponents"] {
            // Names ignore case: this one would hide the letterbox movie's own class.
            if name == "LetterBox" && screen == Screen::LetterBox {
                continue;
            }
            let object = vm.object(ObjectKind::Native(name.into()));
            let prototype = vm.object(ObjectKind::Plain);
            vm.set(object, "prototype", Value::Object(prototype))?;
            vm.set(vm.global, name, Value::Object(object))?;
        }
        for (name, key) in KEYS {
            vm.set(vm.global, name, Value::Number(f64::from(key)))?;
        }
        for name in sounds {
            vm.set(vm.global, format!("FE_SOUND_{}", name.to_ascii_uppercase()), Value::Text(name.clone()))?;
        }
        for (name, size) in [("Screen_EdgeOffset", 0.0), ("Screen_Width", 1280.0), ("Screen_Height", 720.0)] {
            vm.set(vm.global, name, Value::Number(size))?;
        }
        let mut bindings = Bindings {
            movie: libraries.link(screen.movie(), json)?,
            screen,
            rows,
            cash: 0,
            sounds: Vec::new(),
            guide,
            map: Default::default(),
            dimmer: None,
            letterbox: Vec::new(),
            intro_done: false,
            outro_done: false,
            unhandled: BTreeSet::new(),
            classes: BTreeMap::new(),
        };
        for code in &libraries.init {
            vm.run(code, &mut bindings)?;
        }
        let root = bindings.movie.characters.get(&0).map(|c| &c.frames);
        let initial: Vec<_> = root.into_iter().flatten().flat_map(|f| &f.controls)
            .filter(|c| c.type_name == "do_init_action").map(|c| c.actions_offset).collect();
        for offset in initial {
            let code = bindings.movie.actions.get(&offset.to_string()).ok_or("Missing menu init block")?.clone();
            vm.run(&code, &mut bindings)?;
        }
        let movie = &bindings.movie;
        let classes: BTreeMap<i32, usize> = movie.linkage.iter().map(|(name, character)| (*character, name))
            .chain(movie.class_links.iter().map(|(character, name)| (*character, name)))
            .filter_map(|(character, name)| Some((character, *bindings.classes.get(name)?)))
            .collect();
        bindings.movie.classes.extend(classes);
        vm.begin_update();
        bindings.movie.initialize(&mut vm)?;
        let mut runtime = Self { vm, bindings, controller: usize::MAX };
        runtime.drain()?;
        Ok(runtime)
    }

    fn start(&mut self) -> Result<(), String> {
        let runtime = self;
        // A plain timeline, without a controller.
        if runtime.bindings.screen == Screen::Dimmer {
            return Ok(());
        }
        let Value::Object(controller) = runtime.vm.get(runtime.bindings.movie.root, "screen") else {
            return Err("The menu's controller was not constructed".into());
        };
        runtime.controller = controller;
        runtime.vm.set(controller, "Id", Value::Number(SCREEN_ID))?;
        match runtime.bindings.screen {
            Screen::Pause => {
                runtime.call("SetState", vec![Value::Number(0.0)])?;
                runtime.play("intro")?;
            }
            Screen::Settings { .. } => {
                runtime.call("SetState", vec![Value::Number(1.0)])?;
                runtime.play("intro")?;
            }
            Screen::TrickGuide => {
                runtime.call("SetState", vec![Value::Number(f64::from(skate_core::trick_guide::movie_state::REBUILD))])?;
                runtime.play("intro")?;
            }
            // Its rows come with `open_map`.
            Screen::Map => {
                runtime.call("SetState", vec![Value::Number(f64::from(crate::hub_map::movie_state::INITIALIZE))])?;
                runtime.play("intro")?;
            }
            Screen::LetterBox | Screen::Dimmer => {}
            Screen::Popup { .. } => {
                runtime.call("OnLoaded", vec![])?;
                runtime.call("SetState", vec![Value::Number(0.0)])?;
                // Its constructor hides it; the game shows it.
                let root = runtime.bindings.movie.root;
                runtime.vm.set(root, "_visible", Value::Bool(true))?;
            }
        }
        Ok(())
    }

    fn call(&mut self, method: &str, args: Vec<Value>) -> Result<(), String> {
        self.vm.call_method(self.controller, method, args, &mut self.bindings)?;
        self.drain()
    }

    /// The screen clip's timeline from a label: `intro` and `outro` each report back when done.
    pub fn play(&mut self, label: &str) -> Result<(), String> {
        let root = self.bindings.movie.root;
        self.bindings.movie.method(&mut self.vm, root, "gotoAndPlay", &[Value::Text(label.into())])?;
        self.drain()
    }

    /// Posts what the highlighted or opened trick row asked for.
    fn guide_states(&mut self) -> Result<(), String> {
        // Setting a state can highlight a row again.
        for _ in 0..8 {
            let states = std::mem::take(&mut self.bindings.guide.states);
            if states.is_empty() {
                return Ok(());
            }
            for state in states {
                self.call("SetState", vec![Value::Number(f64::from(state))])?;
            }
        }
        Err("The Trick Guide does not settle".into())
    }

    /// The Trick Guide one list up. False at its first list: the screen closes.
    pub fn guide_back(&mut self) -> Result<bool, String> {
        match self.bindings.guide.state.back() {
            skate_core::trick_guide::Back::Close => Ok(false),
            skate_core::trick_guide::Back::Up(state) => {
                self.bindings.guide.states.push(state);
                self.guide_states().map(|()| true)
            }
        }
    }

    /// The map's places, once the screen is built.
    pub fn open_map(&mut self, map: crate::hub_map::MapHost) -> Result<(), String> {
        use crate::hub_map::movie_state::{BASIC_HELP, LIST_INPUT, NEWS, SELECT_REGION};
        self.bindings.map = map;
        self.map_list()?;
        for state in [NEWS, SELECT_REGION, LIST_INPUT, BASIC_HELP] {
            self.call("SetState", vec![Value::Number(f64::from(state))])?;
        }
        Ok(())
    }

    /// The map's list again after it changed.
    pub fn map_list(&mut self) -> Result<(), String> {
        let highlight = self.bindings.map.highlight;
        for state in [crate::hub_map::movie_state::LIST_TITLE, crate::hub_map::movie_state::REBUILD_LIST] {
            self.call("SetState", vec![Value::Number(f64::from(state))])?;
        }
        self.bindings.map.highlight = 0;
        let sounds = self.bindings.sounds.len();
        for _ in 0..highlight {
            self.call("UpdateInput", vec![Value::Number(13.0), Value::Number(0.0)])?;
        }
        self.bindings.sounds.truncate(sounds);
        Ok(())
    }

    /// The settings screen with other rows: another page (`title`), or the same rows with changed values.
    pub fn show(&mut self, title: Option<String>, rows: Vec<Row>) -> Result<(), String> {
        self.bindings.rows = rows;
        let state = if let Some(title) = title {
            self.bindings.screen = Screen::Settings { title };
            1.0
        } else {
            50.0
        };
        self.call("SetState", vec![Value::Number(state)])
    }

    /// Calls another movie made on the letterbox.
    pub fn letterbox(&mut self, calls: Vec<(String, Vec<Value>)>) -> Result<(), String> {
        calls.into_iter().try_for_each(|(method, args)| self.call(&method, args))
    }

    /// The highlighted row.
    pub fn selected(&self) -> usize {
        self.read(self.bindings.screen.row()).number().max(0.0) as usize
    }

    pub fn close(&mut self) -> Result<(), String> {
        self.play("outro")
    }

    /// A property by its path from the screen clip.
    pub fn read(&self, path: &str) -> Value {
        path.split('.').fold(Value::Object(self.bindings.movie.root), |at, name| match at {
            Value::Object(object) => self.vm.get(object, name),
            _ => Value::Undefined,
        })
    }

    fn drain(&mut self) -> Result<(), String> {
        let mut calls = 0;
        while let Some(Pending { object, offset, event }) = self.bindings.movie.next_action() {
            calls += 1;
            if calls > 4096 {
                return Err("Pause menu frame action limit".into());
            }
            if event == CLASS_CONSTRUCTOR {
                let movie = &self.bindings.movie;
                if let Some(class) = movie.instances.get(&object).and_then(|i| movie.classes.get(&i.character)).copied() {
                    self.vm.call_function(class, object, vec![], &mut self.bindings)?;
                }
                continue;
            }
            let code = self.bindings.movie.actions.get(&offset.to_string()).ok_or("Missing menu action block")?.clone();
            self.vm.run_on(object, &code, &mut self.bindings)?;
        }
        Ok(())
    }

    /// One frame of the movie.
    pub fn update(&mut self) -> Result<(), String> {
        self.vm.begin_update();
        self.bindings.movie.advance(&mut self.vm)?;
        self.drain()?;
        self.guide_states()?;
        self.vm.collect(self.bindings.movie.instances.keys().copied())?;
        Ok(())
    }

    /// A button of [`KEYS`]. The menu takes none before its intro is done.
    pub fn input(&mut self, key: i32) -> Result<(), String> {
        if !self.bindings.intro_done {
            return Ok(());
        }
        self.call("UpdateInput", vec![Value::Number(f64::from(key)), Value::Number(0.0)])
    }
}
