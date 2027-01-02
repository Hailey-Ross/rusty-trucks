//! The central message HUD (`hud2/hudcentral`) on the scoring HUD's APT VM; mods: `sdk.ui.central_message`.
//! Retail post path 82663F38: docs/hails-additions/31-retail-menus.md#central-message-hud
use crate::{
    apt_movie::Movie,
    apt_vm::{Host, ObjectKind, Value, Vm},
};
use bevy::prelude::*;

/// Show one center-screen line: a language id of the HUD movie (`ID_CHASE_TAZER_1`) or plain text. Retail's
/// defaults: style 0 (off-white), audio hook 0 (the default central message sound), shown for
/// [`DISPLAY_SECONDS`] (`seconds` overrides it, a mod's choice).
#[derive(Message, Clone, Debug, PartialEq)]
pub(crate) struct CentralMessage {
    pub text: String,
    pub style: i32,
    pub audio_hook: i32,
    pub seconds: Option<f32>,
    /// Retail's second, "modified" slot (ShowModifiedCentralMessage 82850770, research b852): its own clip
    /// (`mcModifiedMessage`: lower, smaller, no sound, gone at once on hide), shown beside a normal message.
    pub modified: bool,
    /// ShowCustomCentralMessage's argument list (one comma-separated string, as the challenge graphs pass it),
    /// filled into the id's `{n:type}` placeholders.
    pub args: Option<String>,
    /// Each argument is a text id (a skater's name id): shown as its text.
    pub localize_args: bool,
    /// ShowTeamCentralMessage (82850AF0 -> 826642C8, research b1093 / b1097): the team banner for this team index
    /// (0 red, 1 blue), the screen event 13 (`mTeamMessage`); hidden by the screen event 14 after
    /// [`TEAM_DISPLAY_SECONDS`].
    pub team: Option<i32>,
    /// One more line below the text: a trick's name ids, or words.
    pub below: Option<String>,
}

impl CentralMessage {
    pub(crate) fn new(text: impl Into<String>) -> Self {
        Self { text: text.into(), style: 0, audio_hook: 0, seconds: None, modified: false, args: None, localize_args: false, team: None, below: None }
    }
    pub(crate) fn modified(text: impl Into<String>) -> Self {
        Self { modified: true, ..Self::new(text) }
    }
}

/// The id's text with its arguments: `{n:s}` the text as is, `{n:points}` the grouped integer (the typed formats of
/// 824FE848, research b1020). NOT RETAIL YET [inferred]: ShowCustomCentralMessage's own formatter is not read; the
/// challenge text path (`fe_language::format_typed`) stands in.
pub(crate) fn format_message(template: &str, args: Option<&str>) -> String {
    let Some(list) = args else { return template.to_owned() };
    let format = crate::fe_language::NumberFormat::current();
    let args: Vec<String> = list.split(',').map(str::to_owned).collect();
    crate::fe_language::format_typed(&format, template, &args, |kind, a| crate::fe_language::retail_typed(&format, kind, a))
}

/// How long a message stays before the movie's outro: retail's central HUD update (`82664550`) counts the shown
/// message's updates (`+0xBC`) and sends the screen event 5 (`SetState(5)`: `HideMessage`, the outro) at 180
/// (`0xB4`), i.e. 6 s at the console's 30 updates a second; time-based here, so any frame rate gives the same.
pub(crate) const DISPLAY_SECONDS: f32 = 180.0 / 30.0;

/// The team banner's limit: 82664550 counts +0x1F0 while +0x1F4 is set and posts the screen event 14 at 0x78 (b1097).
pub(crate) const TEAM_DISPLAY_SECONDS: f32 = 120.0 / 30.0;

/// `ScreenManager` colors the movie reads (`source/helper/screenmanager`: `mColour_OffWhite` 0xFFFDEC,
/// `mColour_Red` 9904651, `mColour_Green` 8568345); that movie runs on the front-end stage, not here.
pub(crate) const SCREEN_MANAGER_COLOURS: [(&str, f64); 3] =
    [("mColour_OffWhite", 16776940.0), ("mColour_Red", 9904651.0), ("mColour_Green", 8568345.0)];

pub struct Bindings {
    pub movie: Movie,
    text: String,
    style: i32,
    audio_hook: i32,
    modified_text: String,
    modified_style: i32,
    /// Central_GetTeamMessageData 8265D828: the formatted text (+0x170) and the team index (+0x16C).
    team_text: String,
    team_index: i32,
    /// `Audio.PlaySound` names the movie asked for since the last update (`fe` record names).
    pub sounds: Vec<String>,
    random: u32,
    /// Linked library classes by Object.registerClass name (image_renderer's Image_Renderer_Component).
    classes: std::collections::BTreeMap<String, usize>,
    /// The image renderer's slots (`Game.ImageRenderer_*`): the team banner's logo loader.
    pub image_slots: crate::image_renderer_host::ImageSlots,
}

pub struct Runtime {
    pub vm: Vm,
    pub bindings: Bindings,
    controller: usize,
    /// The first Skate's message clip and its label: its movie has no class, `hud/hudbase` drives it (doc 65).
    first: Option<(usize, usize)>,
    /// The text id it shows now.
    first_id: String,
    /// The shown message's time on screen and its limit (retail `+0xBC` / `+0xC0`); `None` = nothing up.
    shown: Option<(f32, f32)>,
    /// The same for the modified slot (retail `+0x164`).
    modified: Option<(f32, f32)>,
    /// The team banner (retail `+0x1F0` / `+0x1F4`).
    team: Option<(f32, f32)>,
}

fn array(vm: &mut Vm, values: impl IntoIterator<Item = Value>) -> Result<Value, String> {
    let object = vm.object(ObjectKind::Plain);
    let mut n = 0;
    for value in values {
        vm.set(object, n.to_string(), value)?;
        n += 1;
    }
    vm.set(object, "length", Value::Number(n as f64))?;
    Ok(Value::Object(object))
}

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
        let native = match vm.objects.get(object).map(|o| &o.kind) {
            Some(ObjectKind::Native(name)) => name.as_str(),
            _ => "global",
        };
        match (native, method) {
            ("Math", "floor") => Ok(Value::Number(args.first().ok_or("Math.floor argument")?.number().floor())),
            ("Math", "ceil") => Ok(Value::Number(args.first().ok_or("Math.ceil argument")?.number().ceil())),
            ("Math", "random") => {
                // Presentation-only random source.
                self.random ^= self.random << 13;
                self.random ^= self.random >> 17;
                self.random ^= self.random << 5;
                Ok(Value::Number(self.random as f64 / 4294967296.0))
            }
            ("global", "ASSetPropFlags") => Ok(Value::Undefined),
            ("Object", "registerClass") => {
                if let (Some(name), Some(Value::Object(class))) = (args.first(), args.get(1)) {
                    self.classes.insert(name.text(), *class);
                    return Ok(Value::Bool(true));
                }
                Ok(Value::Bool(false))
            }
            ("FELanguage", "GetLanguage") => Ok(Value::Text(crate::language::name().into())),
            ("HUDComponents", "Central_GetMessageData") => {
                array(vm, [Value::Text(self.text.clone()), Value::Number(self.style as f64)])
            }
            // Retail 8265D728: text, style and two zeros (no format arguments on this path).
            ("HUDComponents", "Central_GetModifiedMessageData") => array(vm, [Value::Text(self.modified_text.clone()),
                Value::Number(self.modified_style as f64), Value::Number(0.0), Value::Number(0.0)]),
            // Skate 2's finished / failed banner and countdown; no challenge of its drives them yet.
            ("HUDComponents", "Central_GetCompleteMessageData") => Ok(Value::Text(self.text.clone())),
            ("HUDComponents", "Central_GetCountdownTime") => Ok(Value::Number(0.0)),
            ("HUDComponents", "Central_GetAudioHook") => Ok(Value::Number(self.audio_hook as f64)),
            ("HUDComponents", "Central_GetTeamMessageData") => array(vm, [Value::Text(self.team_text.clone()), Value::Number(self.team_index as f64)]),
            // SetState 13 passes it to ShowTeamMessage, whose body never reads it (b1097).
            ("Mission", "GetTeamInfo") => array(vm, [Value::Text(String::new()), Value::Text(String::new())]),
            // image_renderer's natives (LoadTeamLogoTexture = 825A5B20 by team index; doc 42 "Team logos").
            ("Game", m) if m.starts_with("ImageRenderer_") => Ok(self.image_slots.call("Game", m, &args).unwrap_or(Value::Undefined)),
            ("Audio", "PlaySound") => {
                if let Some(Value::Text(name)) = args.first() {
                    self.sounds.push(name.clone());
                }
                Ok(Value::Undefined)
            }
            // The message clip's timeline calls it, but the name is not in the TU3 image: retail's Audio object has
            // no such method, and AS2 makes the call a no-op.
            ("Audio", "PlayGenCentralMsge") => Ok(Value::Undefined),
            // The screen registers with the front end's screen manager; the HUD has none to answer.
            ("ScreenManager", _) => Ok(Value::Undefined),
            _ => Err(format!("Unimplemented central HUD binding {native}.{method}")),
        }
    }
}

impl Runtime {
    /// `sounds`: the `fe` record names, registered as `FE_SOUND_<NAME>` like the front end's RegisterAudioEnum.
    pub fn load(json: &serde_json::Value, sounds: &[String]) -> Result<Self, String> {
        Self::load_linked(json, sounds, &crate::hud_imports::HudLibraries::default())
    }

    /// With the movie's imports linked from the menu movie set (source/controls/image_renderer for the team logo).
    pub fn load_linked(json: &serde_json::Value, sounds: &[String], libraries: &crate::hud_imports::HudLibraries) -> Result<Self, String> {
        let mut vm = Vm::new();
        for name in ["MovieClip", "FELanguage", "HUDComponents", "Math", "Audio", "Mission", "ScreenManager", "Object", "Game"] {
            let object = vm.object(ObjectKind::Native(name.into()));
            let prototype = vm.object(ObjectKind::Plain);
            vm.set(object, "prototype", Value::Object(prototype))?;
            vm.set(vm.global, name, Value::Object(object))?;
        }
        let Value::Object(manager) = vm.get(vm.global, "ScreenManager") else {
            return Err("ScreenManager".into());
        };
        for (name, colour) in SCREEN_MANAGER_COLOURS {
            vm.set(manager, name, Value::Number(colour))?;
        }
        for name in sounds {
            vm.set(vm.global, format!("FE_SOUND_{}", name.to_ascii_uppercase()), Value::Text(name.clone()))?;
        }
        vm.set(vm.global, "Screen_EdgeOffset", Value::Number(0.0))?;
        let mut bindings = Bindings {
            movie: libraries.link("hud/runtime/hudcentral", json)?,
            text: String::new(),
            style: 0,
            audio_hook: 0,
            modified_text: String::new(),
            modified_style: 0,
            team_text: String::new(),
            team_index: 0,
            sounds: Vec::new(),
            random: 0x9e3779b9,
            classes: Default::default(),
            image_slots: Default::default(),
        };
        for code in &libraries.init {
            vm.run(code, &mut bindings)?;
        }
        let initial: Vec<_> = bindings
            .movie
            .characters
            .values()
            .flat_map(|c| &c.frames)
            .flat_map(|f| &f.controls)
            .filter(|c| c.type_name == "do_init_action")
            .map(|c| c.actions_offset)
            .collect();
        for offset in initial {
            let code = bindings.movie.actions[&offset.to_string()].clone();
            vm.run(&code, &mut bindings)?;
        }
        // registerClass binds by linkage name: every clip of that character gets the class (as the challenge HUDs).
        let movie = &bindings.movie;
        let classes: std::collections::BTreeMap<i32, usize> = movie.linkage.iter().map(|(name, character)| (*character, name))
            .chain(movie.class_links.iter().map(|(character, name)| (*character, name)))
            .filter_map(|(character, name)| Some((character, *bindings.classes.get(name)?)))
            .collect();
        bindings.movie.classes.extend(classes);
        vm.begin_update();
        bindings.movie.initialize(&mut vm)?;
        let mut runtime = Self { vm, bindings, controller: usize::MAX, first: None, first_id: String::new(), shown: None, modified: None, team: None };
        runtime.drain()?;
        if let Some(clip) = runtime.child(runtime.bindings.movie.root, &["mcMessageText"]) {
            if let Some(label) = runtime.child(clip, &["mcText2", "mcTextStringWhite", "labelText"]) {
                runtime.first = Some((clip, label));
                return Ok(runtime);
            }
        }
        let Value::Object(controller) = runtime.vm.get(runtime.bindings.movie.root, "screen") else {
            return Err("Central HUD controller was not constructed".into());
        };
        runtime.controller = controller;
        runtime.vm.call_method(controller, "Show", vec![Value::Bool(true)], &mut runtime.bindings)?;
        runtime.drain()?;
        Ok(runtime)
    }

    fn child(&self, from: usize, path: &[&str]) -> Option<usize> {
        path.iter().try_fold(from, |at, name| match self.vm.get(at, name) {
            Value::Object(next) => Some(next),
            _ => None,
        })
    }

    /// hudbase's ShowCentralMessage: the centered text in white, or red for style 1, then the clip's intro.
    fn show_first(&mut self, text: &str, style: i32, intro: bool) -> Result<(), String> {
        let Some((clip, label)) = self.first else { return Ok(()) };
        self.vm.begin_update();
        let colour = if style == 1 { SCREEN_MANAGER_COLOURS[1].1 } else { f64::from(0xFFFFFF) };
        for (key, value) in [("text", Value::Text(text.into())), ("autoSize", Value::Text("center".into())), ("textColor", Value::Number(colour))] {
            self.vm.set(label, key, value)?;
            self.bindings.property_changed(&mut self.vm, label, key)?;
        }
        if intro { self.play_first(clip, "intro") } else { self.drain() }
    }

    fn play_first(&mut self, clip: usize, frame: &str) -> Result<(), String> {
        self.bindings.call(&mut self.vm, clip, "gotoAndPlay", vec![Value::Text(frame.into())])?;
        self.drain()
    }

    fn drain(&mut self) -> Result<(), String> {
        let mut calls = 0;
        while let Some(crate::apt_movie::Pending { object, offset, event }) = self.bindings.movie.next_action() {
            calls += 1;
            if calls > 4096 {
                return Err("Central HUD frame action limit".into());
            }
            if event == crate::apt_movie::CLASS_CONSTRUCTOR {
                let movie = &self.bindings.movie;
                if let Some(class) = movie.instances.get(&object).and_then(|i| movie.classes.get(&i.character)).copied() {
                    self.vm.call_function(class, object, vec![], &mut self.bindings)?;
                }
                continue;
            }
            let code = self.bindings.movie.actions.get(&offset.to_string()).ok_or("Missing central HUD action block")?.clone();
            self.vm.run_on(object, &code, &mut self.bindings)?;
        }
        Ok(())
    }

    /// Retail `82663F38` then the screen event 4 (`SetState(4)`). Retail stores the formatted, localized text
    /// (the id is looked up, `8290C8A8`), so a language id the movie knows goes in as its text ("ZAP!"); anything
    /// else as written. It restarts the timer.
    /// The modified slot: retail 826640F0 then the screen event 10 (its own timer; 11 hides it).
    pub fn show(&mut self, message: &CentralMessage) -> Result<(), String> {
        let known = self.bindings.movie.text_assets.language.contains_key(&message.text);
        let assets = &self.bindings.movie.text_assets;
        let args = message.args.as_ref().map(|a| if message.localize_args {
            a.split(',').map(|x| assets.localize(x).to_string()).collect::<Vec<_>>().join(",")
        } else {
            a.clone()
        });
        let mut text = if known { format_message(&assets.localize(&message.text), args.as_deref()) } else { format!("#{}", message.text) };
        if let Some(below) = &message.below {
            text = format!("{text}^^{}", crate::apt_text::localize_trick(below, Some(assets)));
        }
        let timer = Some((0.0, message.seconds.unwrap_or(DISPLAY_SECONDS)));
        if self.first.is_some() {
            let text = text.strip_prefix('#').unwrap_or(&text).to_owned();
            // The same line with another number (a countdown) changes in place.
            let again = self.shown.is_some() && message.args.is_some() && self.first_id == message.text;
            self.first_id.clone_from(&message.text);
            self.show_first(&text, message.style, !again)?;
            self.bindings.text = text;
            self.shown = timer;
            return Ok(());
        }
        let state = if let Some(team) = message.team {
            self.bindings.team_text = text;
            self.bindings.team_index = team;
            self.team = Some((0.0, message.seconds.unwrap_or(TEAM_DISPLAY_SECONDS)));
            13.0
        } else if message.modified {
            self.bindings.modified_text = text;
            self.bindings.modified_style = message.style;
            self.modified = timer;
            10.0
        } else {
            self.bindings.text = text;
            self.bindings.style = message.style;
            self.bindings.audio_hook = message.audio_hook;
            self.shown = timer;
            4.0
        };
        self.vm.begin_update();
        self.vm.call_method(self.controller, "SetState", vec![Value::Number(state)], &mut self.bindings)?;
        self.drain()
    }

    /// The text the message clip shows now (`mScreen.mcMessageText...labelText.text`), for logs and tests.
    pub fn message_text(&self) -> &str {
        &self.bindings.text
    }

    /// The text of the modified slot.
    pub fn modified_text(&self) -> &str {
        &self.bindings.modified_text
    }

    /// Whether a message is up in either slot (shown and not yet hidden).
    pub fn showing(&self) -> bool {
        self.shown.is_some() || self.modified.is_some() || self.team.is_some()
    }

    /// Retail's central HUD update (`82664550`): `dt` seconds more on screen; at the limit the screen event 5
    /// (`SetState(5)`: the movie's `HideMessage`, which plays the outro). True when it hid the message now.
    /// The modified slot counts on its own and hides with the screen event 11. True when either hid now.
    pub fn tick(&mut self, dt: f32) -> Result<bool, String> {
        let mut hid = false;
        for (slot, state) in [(0, 5.0), (1, 11.0), (2, 14.0)] {
            let timer = match slot { 0 => &mut self.shown, 1 => &mut self.modified, _ => &mut self.team };
            let Some((t, limit)) = timer.as_mut() else { continue };
            *t += dt;
            if *t < *limit {
                continue;
            }
            *timer = None;
            self.vm.begin_update();
            hid = true;
            if let Some((clip, _)) = self.first {
                self.play_first(clip, "outro")?;
                continue;
            }
            self.vm.call_method(self.controller, "SetState", vec![Value::Number(state)], &mut self.bindings)?;
            self.drain()?;
        }
        Ok(hid)
    }

    /// One frame of the movie's timelines (intro / idle / outro of the message clip).
    pub fn update(&mut self) -> Result<(), String> {
        self.vm.begin_update();
        self.bindings.movie.advance(&mut self.vm)?;
        self.drain()?;
        self.vm.collect(self.bindings.movie.instances.keys().copied())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires the installed central HUD (SKATE3_ASSET_ROOT=<install>/assets)"]
    fn a_taze_line_shows_its_text_and_plays_the_default_sound() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE3_ASSET_ROOT").unwrap());
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("private/hud/runtime/hudcentral.json")).unwrap()).unwrap();
        let mut hud = Runtime::load(&json, &["central_message_default".to_owned()]).unwrap();
        assert_eq!(hud.bindings.movie.text_assets.localize("ID_CHASE_TAZER_1"), "ZAP!");
        hud.show(&CentralMessage::new("ID_CHASE_TAZER_1")).unwrap();
        // ShowMessage wrote the localized text into the message clip's label (mcText2.mcTextStringWhite.labelText.text).
        let zap = Value::Text("ZAP!".into());
        assert!(hud.vm.objects.iter().any(|o| o.fields.get("text") == Some(&zap)), "label text set");
        assert_eq!(hud.bindings.sounds, ["central_message_default"], "kAUDIOHOOK_DEFAULT is 0");
        for _ in 0..90 {
            hud.update().unwrap();
        }
        // Retail hides it after 180 central HUD updates (6 s at 30 a second, `82664550`): SetState(5), the outro.
        assert!(hud.showing());
        assert!(!hud.tick(DISPLAY_SECONDS - 0.5).unwrap(), "still up before 6 s");
        assert!(hud.tick(0.5).unwrap(), "hidden at 6 s");
        assert!(!hud.showing());
        for _ in 0..60 {
            hud.update().unwrap();
        }
        // The modified slot (b852): beside a normal message, no sound, its own 6 s.
        hud.show(&CentralMessage::new("ID_CHASE_TAZER_1")).unwrap();
        hud.bindings.sounds.clear();
        hud.show(&CentralMessage::modified("ID_CHASE_TAZER_1")).unwrap();
        assert_eq!(hud.modified_text(), "ZAP!");
        assert!(hud.bindings.sounds.is_empty(), "kAUDIOHOOK_NONE");
        assert!(hud.tick(DISPLAY_SECONDS).unwrap() && !hud.showing(), "both slots hide at 6 s");
        // Plain text from a mod stays as written.
        hud.show(&CentralMessage::new("Nice line")).unwrap();
        assert_eq!(hud.message_text(), "#Nice line");
        assert!(hud.tick(DISPLAY_SECONDS).unwrap());
        // The team banner (b1097): screen event 13 with the formatted text and the team index, hidden at 4 s by 14.
        let team = CentralMessage { args: Some("#Red Team".into()), localize_args: true, team: Some(0), ..CentralMessage::new("ID_CHASE_TAZER_1") };
        hud.show(&team).unwrap();
        assert_eq!(hud.bindings.team_text, "ZAP!");
        assert!(hud.showing());
        for _ in 0..30 {
            hud.update().unwrap();
        }
        assert!(!hud.tick(TEAM_DISPLAY_SECONDS - 0.5).unwrap(), "still up before 4 s");
        assert!(hud.tick(0.5).unwrap() && !hud.showing(), "hidden at 4 s");
    }

    /// The first Skate's message clip (`SKATE1_ASSET_ROOT`, a HUD export with its centralhud movie).
    #[test]
    fn the_first_skates_messages_show_and_leave() {
        let Some(root) = std::env::var_os("SKATE1_ASSET_ROOT").map(std::path::PathBuf::from) else { return };
        let Ok(bytes) = std::fs::read(root.join("private/hud/runtime/hudcentral.json")) else {
            eprintln!("skipped: no hudcentral.json in this export");
            return;
        };
        let mut hud = Runtime::load(&serde_json::from_slice(&bytes).unwrap(), &[]).unwrap();
        let (clip, label) = hud.first.expect("the first Skate's clip");
        let frame = |hud: &Runtime| hud.vm.get(clip, "_currentframe").number();
        hud.show(&CentralMessage { style: 1, ..CentralMessage::new("ID_MISSION_CHALLENGE_FAILED") }).unwrap();
        assert_eq!(hud.vm.get(label, "text").text(), "CHALLENGE FAILED!");
        assert_eq!(hud.vm.get(label, "textColor").number(), SCREEN_MANAGER_COLOURS[1].1);
        let before = frame(&hud);
        for _ in 0..30 {
            hud.update().unwrap();
        }
        assert!(hud.showing() && frame(&hud) != before, "the intro plays");
        assert!(hud.tick(DISPLAY_SECONDS).unwrap() && !hud.showing());
        for _ in 0..60 {
            hud.update().unwrap();
        }
        hud.show(&CentralMessage::new("ID_MISSION_COUNTDOWN_GO")).unwrap();
        assert_eq!(hud.vm.get(label, "text").text(), "Go!");
        let back = |n: &str| CentralMessage { args: Some(n.into()), ..CentralMessage::new("ID_COMMON_MISSION_LEFT_AREA_WARNING") };
        hud.show(&back("5")).unwrap();
        assert_eq!(hud.vm.get(label, "text").text(), "Return to Challenge Area: 5");
        for _ in 0..30 {
            hud.update().unwrap();
        }
        let before = frame(&hud);
        hud.show(&back("4")).unwrap();
        assert_eq!((hud.vm.get(label, "text").text(), frame(&hud)), ("Return to Challenge Area: 4".into(), before), "the number changes, the clip stays");
    }

    #[test]
    #[ignore = "requires the installed central HUD and menu movies (SKATE3_ASSET_ROOT=<install>/assets)"]
    fn the_team_banner_loads_its_teams_logo_through_the_linked_image_renderer() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE3_ASSET_ROOT").unwrap());
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("private/hud/runtime/hudcentral.json")).unwrap()).unwrap();
        let libraries = crate::hud_imports::HudLibraries::load(&root.join("private/menu-movies"), &[&json]);
        assert!(libraries.failures.is_empty(), "{:?}", libraries.failures);
        let mut hud = Runtime::load_linked(&json, &["central_message_default".to_owned()], &libraries).unwrap();
        hud.bindings.image_slots.team_logos = ["red_logo".into(), "blue_logo".into()];
        let team = CentralMessage { args: Some("#Blue Team".into()), localize_args: true, team: Some(1), ..CentralMessage::new("ID_CHASE_TAZER_1") };
        hud.show(&team).unwrap();
        for _ in 0..30 {
            hud.update().unwrap();
        }
        let loaded: Vec<_> = hud.bindings.image_slots.slots.iter().filter_map(|s| s.image.clone()).collect();
        eprintln!("image slots after the team banner: {loaded:?}");
        assert!(loaded.iter().any(|i| i.ends_with("blue_logo")), "the banner's logo loader loads team 1's logo: {loaded:?}");
    }
}
