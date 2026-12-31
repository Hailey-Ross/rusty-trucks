//! The presentation event handlers by type name (research b964 §3 / §5 step 3) for skate-core's
//! `presentation::Manager`. Every retail type has a handler, so no group stalls on an unported one: the ported hosts
//! replace the logged stubs one by one; a mod registers or overrides a handler by name.
//! Details: docs/hails-additions/42-challenges.md#presentation-handler-registry
#![allow(dead_code)] // set_engine / set_mod: the ported hosts and the mod API are the next callers
use crate::hud_analyser::{HudMeters, Meter};
use bevy::log::info;
use skate_core::presentation::{Event, Handlers, Manager, Out, EVENT_TYPES};
use skate_core::challenges::callout::{Instruction, Panel};
use skate_core::challenges::park::DropperRules;
use skate_core::presentation_fade::{Fade, FadeMode, FadeMsg};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// The game's one presentation manager (retail's PresentationManager singleton) with its handlers and the hosts
/// they share. One resource for every owner (tutorials, the career, mods); updated once a frame.
#[derive(bevy::prelude::Resource)]
pub struct Presenter {
    pub manager: Manager,
    pub handlers: Registry,
    pub fade: Arc<Mutex<FadeHost>>,
    pub callout: Arc<Mutex<CalloutHost>>,
    pub sim: Arc<Mutex<SimControl>>,
    /// Achievement names the GrantAchievement events asked for, for the career to grant.
    pub grants: Arc<Mutex<Vec<String>>>,
    /// The presentation speech lines (nis.big export) and the speaker names, loaded at startup.
    pub speech: Arc<Mutex<SpeechLines>>,
    /// Lines the Speech events started, for the audio side to play.
    pub speech_out: Arc<Mutex<Vec<SpeechPlay>>>,
    /// Cast lines the Speech events asked for (ids under 5000), for the world speech's main cast to play.
    pub cast_out: Arc<Mutex<Vec<CastSpeech>>>,
    /// The NIS player's requests and its end report (`nis_player`).
    pub nis: Arc<Mutex<NisHost>>,
    /// `fe` record names the SFX events asked for (`play_sfx`).
    pub sfx: Arc<Mutex<Vec<String>>>,
    /// The TeleportLocalPlayer request and its end report.
    pub teleport: Arc<Mutex<TeleportHost>>,
    /// The pin, the session marker blocks and the central messages.
    pub player: Arc<Mutex<PlayerHost>>,
    /// The Replay request and its end report.
    pub replay: Arc<Mutex<ReplayHost>>,
    /// The trick display parts the minimal scoring HUD hides (`scoring_hud`).
    pub trick_display: Arc<Mutex<TrickDisplayParts>>,
    /// ShowMapTutorial requests not yet taken by the map tutorial screen (`map_tutorial`).
    pub map_tutorial: Arc<Mutex<u32>>,
    /// The on-screen help meters that are on (`hud_analyser`).
    pub meters: Arc<Mutex<HudMeters>>,
    /// WorldScriptCommand requests for `world_script_runtime`.
    pub world_script: Arc<Mutex<WorldScriptRequests>>,
    /// What a park tutorial's events allow in the Object Dropper.
    pub dropper: Arc<Mutex<DropperRules>>,
    /// Groups that finished or were removed (`presentationeventgroupfinished`), for owners that wait on a group
    /// (the career's Execute); the newest 64 kept.
    finished: Vec<String>,
    /// A tutorial already ran the update this frame (with its zero-time passes).
    driven: bool,
}

impl Default for Presenter {
    fn default() -> Self {
        let fade = Arc::new(Mutex::new(FadeHost::default()));
        let mut handlers = Registry::default();
        handlers.set_engine("FadeIn", Box::new(FadeHandler { host: fade.clone(), mode: FadeMode::In }));
        handlers.set_engine("FadeOut", Box::new(FadeHandler { host: fade.clone(), mode: FadeMode::Out }));
        let callout = Arc::new(Mutex::new(CalloutHost::default()));
        handlers.set_engine("ShowTutorialCalloutHUD", Box::new(CalloutHandler { host: callout.clone(), show: true }));
        handlers.set_engine("HideTutorialCalloutHUD", Box::new(CalloutHandler { host: callout.clone(), show: false }));
        let sim = Arc::new(Mutex::new(SimControl::default()));
        handlers.set_engine("SetSimRate", Box::new(SimRateHandler { host: sim.clone(), set: true }));
        handlers.set_engine("RestoreSimRate", Box::new(SimRateHandler { host: sim.clone(), set: false }));
        for (kind, op) in [("FixSkaterInAir", SimOp::Fix), ("UnfixSkaterInAir", SimOp::Unfix), ("EvaluateObjectivesWhileSimPaused", SimOp::Eval),
            ("StopEvaluatingObjectivesWhileSimPaused", SimOp::StopEval), ("PauseSim", SimOp::Pause), ("UnpauseSim", SimOp::Unpause),
            ("EnableInputRestriction", SimOp::Restrict), ("ClearInputRestrictions", SimOp::ClearRestrict)] {
            handlers.set_engine(kind, Box::new(SimStateHandler { host: sim.clone(), op }));
        }
        let player = Arc::new(Mutex::new(PlayerHost::default()));
        handlers.set_engine("PinLocalPlayer", Box::new(PinHandler { host: player.clone(), pin: true }));
        handlers.set_engine("UnpinLocalPlayer", Box::new(PinHandler { host: player.clone(), pin: false }));
        for (kind, use_list, block) in [("EnableSetSessionMarker", false, false), ("DisableSetSessionMarker", false, true),
            ("EnableUseSessionMarker", true, false), ("DisableUseSessionMarker", true, true)] {
            handlers.set_engine(kind, Box::new(SessionMarkerHandler { host: player.clone(), use_list, block }));
        }
        handlers.set_engine("CentralMessage", Box::new(CentralHandler { host: player.clone() }));
        let replay = Arc::new(Mutex::new(ReplayHost::default()));
        handlers.set_engine("Replay", Box::new(ReplayHandler { host: replay.clone() }));
        let grants = Arc::new(Mutex::new(Vec::new()));
        handlers.set_engine("GrantAchievement", Box::new(GrantHandler { grants: grants.clone() }));
        let speech = Arc::new(Mutex::new(SpeechLines::default()));
        let speech_out = Arc::new(Mutex::new(Vec::new()));
        let cast_out = Arc::new(Mutex::new(Vec::new()));
        for (kind, wait) in [("Speech", true), ("SpeechNoWait", false)] {
            handlers.set_engine(kind, Box::new(SpeechHandler { lines: speech.clone(), out: speech_out.clone(), cast: cast_out.clone(), wait, left: 0.0, line: 0 }));
        }
        let nis = Arc::new(Mutex::new(NisHost::default()));
        handlers.set_engine("NIS", Box::new(NisHandler { host: nis.clone() }));
        let sfx = Arc::new(Mutex::new(Vec::new()));
        handlers.set_engine("SFX", Box::new(SfxHandler { out: sfx.clone() }));
        let teleport = Arc::new(Mutex::new(TeleportHost::default()));
        handlers.set_engine("TeleportLocalPlayer", Box::new(TeleportHandler { host: teleport.clone() }));
        let trick_display = Arc::new(Mutex::new(TrickDisplayParts::default()));
        for (kind, minimal) in [("ActivateMinimalScoringHUD", true), ("DeactivateMinimalScoringHUD", false)] {
            handlers.set_engine(kind, Box::new(MinimalScoringHandler { host: trick_display.clone(), minimal }));
        }
        let map_tutorial = Arc::new(Mutex::new(0));
        handlers.set_engine("ShowMapTutorial", Box::new(MapTutorialHandler { requests: map_tutorial.clone() }));
        let meters = Arc::new(Mutex::new(HudMeters::default()));
        for (meter, show, hide) in [(Meter::Analyzer, "ShowTrickAnalyzer", "HideTrickAnalyzer"),
            (Meter::Pump, "ShowPumpMeter", "HidePumpMeter"), (Meter::Manual, "ShowManualMeter", "HideManualMeter")] {
            handlers.set_engine(show, Box::new(MeterHandler { host: meters.clone(), meter, show: true }));
            handlers.set_engine(hide, Box::new(MeterHandler { host: meters.clone(), meter, show: false }));
        }
        let world_script = Arc::new(Mutex::new(WorldScriptRequests::default()));
        for (kind, wait) in [("WorldScriptCommand", false), ("WorldScriptCommandAndWait", true)] {
            handlers.set_engine(kind, Box::new(WorldScriptHandler { host: world_script.clone(), wait, guid: None }));
        }
        let dropper = Arc::new(Mutex::new(DropperRules::default()));
        for kind in ["EnableObjectDropper", "DisableObjectDropper", "HideObjectDropperUI", "ShowObjectDropperUI", "HideObjectDropperCursor",
            "AddAllObjectDropperInputFilters", "ClearObjectDropperInputFilters", "RemoveObjectDropperInputFilter", "ClearDMOsWithinVolume"] {
            handlers.set_engine(kind, Box::new(DropperHandler { rules: dropper.clone() }));
        }
        Self { manager: Manager::default(), handlers, fade, callout, sim, grants, speech, speech_out, cast_out, nis, sfx, teleport,
            player, replay, trick_display, map_tutorial, meters, world_script, dropper, finished: Vec::new(), driven: false }
    }
}

impl Presenter {
    /// Plays one speech line (speaker, id) on the presentation stream unless a line is playing (the FE natives that
    /// play a line, e.g. TriggerMapTutorialSpeech).
    pub fn play_line(&self, line: (u32, u32)) -> bool {
        let Ok(mut lines) = self.speech.lock() else { return false };
        if !lines.may_play(line) {
            return false;
        }
        self.start_line(&mut lines, line).is_some()
    }

    fn start_line(&self, lines: &mut SpeechLines, line: (u32, u32)) -> Option<u64> {
        let file = lines.pick(line)?;
        let path = lines.audio.join(format!("{file}.wav"));
        let seconds = wav_seconds(&path).unwrap_or(0.0);
        let started = if line.0 == SFX_POST {
            lines.sting = seconds;
            lines.sting_started += 1;
            lines.sting_started
        } else {
            lines.begin(seconds, &file)
        };
        if let Ok(mut out) = self.speech_out.lock() {
            out.push(SpeechPlay { file: path, character: line.0, id: line.1, seconds });
        }
        Some(started)
    }

    /// A cutscene's line or sting (824A6728 / 824A63F0): a sting has its own stream and stops the running line; a line
    /// replaces the running one and plays over a sting; both streams busy refuse it. Returns the count for
    /// [`Self::stop_line`] / [`Self::stop_sting`].
    pub fn play_scene_line(&self, line: (u32, u32)) -> Option<u64> {
        let mut lines = self.speech.lock().ok()?;
        if !lines.lines.contains_key(&line) || line.0 != SFX_POST && lines.playing > 0.0 && lines.sting > 0.0 {
            return None;
        }
        if lines.playing > 0.0 {
            self.cut(&mut lines);
            lines.started += 1;
        }
        self.start_line(&mut lines, line)
    }

    fn cut(&self, lines: &mut SpeechLines) {
        lines.playing = 0.0;
        lines.stop = true;
        if let Ok(mut out) = self.speech_out.lock() {
            out.retain(|p| p.character == SFX_POST);
        }
    }

    /// Stops that sting if it still plays (824A6850).
    pub fn stop_sting(&self, sting: u64) {
        let Ok(mut lines) = self.speech.lock() else { return };
        if lines.sting_started == sting && lines.sting > 0.0 {
            lines.sting = 0.0;
            lines.stop_sting = true;
            if let Ok(mut out) = self.speech_out.lock() {
                out.retain(|p| p.character != SFX_POST);
            }
        }
    }

    /// Stops that line if it still plays (824A6850).
    pub fn stop_line(&self, line: u64) {
        let Ok(mut lines) = self.speech.lock() else { return };
        if lines.started == line && lines.playing > 0.0 {
            self.cut(&mut lines);
        }
    }

    /// One update: the fade object steps its 60 Hz ticks first (the owner's update 825523E0), then the manager.
    pub fn update(&mut self, dt: f32) -> Vec<Out> {
        if let Ok(mut f) = self.fade.lock() {
            f.advance(dt);
        }
        if let Ok(mut s) = self.speech.lock() {
            s.playing = (s.playing - dt).max(0.0);
            s.sting = (s.sting - dt).max(0.0);
        }
        let out = self.manager.update(dt, &mut self.handlers);
        self.driven = true;
        for o in &out {
            let (Out::GroupFinished(id) | Out::GroupRemoved(id)) = o;
            self.finished.push(id.clone());
        }
        let over = self.finished.len().saturating_sub(64);
        self.finished.drain(..over);
        if let Ok(mut c) = self.callout.lock() {
            c.update(dt);
        }
        out
    }

    /// Whether `group` finished or was removed since the last ask (each id is reported once).
    pub fn take_finished(&mut self, group: &str) -> bool {
        let found = self.finished.iter().position(|g| g == group);
        found.map(|i| self.finished.remove(i)).is_some()
    }

    pub fn take_grants(&self) -> Vec<String> {
        self.grants.lock().map(|mut g| std::mem::take(&mut *g)).unwrap_or_default()
    }

    /// The sim controller's timestep while a SetSimRate holds (posted every frame), else None.
    pub fn sim_timestep(&self) -> Option<f32> {
        self.sim.lock().ok().and_then(|s| (s.timestep > 0.0).then_some(s.timestep))
    }

    /// Controller reset (8256E460, the challenge's cleanup): rate back to normal, unfixed, restrictions cleared (not
    /// the pause or the evaluation flag). Ours also drops a PauseSim the tutorial left (its groups are removed
    /// without the undo that would unpause), so an abandoned lesson never leaves the world frozen.
    pub fn reset_sim(&mut self) {
        if let Ok(mut s) = self.sim.lock() {
            s.restore();
            s.fix_in_air = false;
            s.input_mask = 0;
            if s.paused {
                s.pause_ops.push(false);
            }
        }
        if let Ok(mut p) = self.player.lock() {
            p.pinned = false;
        }
    }

    /// A pinned local player (PinLocalPlayer), for `input::player_pinned`.
    pub fn player_pinned(&self) -> bool {
        self.player.lock().is_ok_and(|p| p.pinned)
    }

    /// The session marker blocks (set, use) for the local player.
    pub fn marker_blocks(&self) -> (bool, bool) {
        self.player.lock().map(|p| (p.set_marker_blocked, p.use_marker_blocked)).unwrap_or((false, false))
    }

    /// Objectives are evaluated: the world steps, or EvaluateObjectivesWhileSimPaused holds.
    pub fn objectives_evaluate(&self) -> bool {
        self.sim.lock().is_ok_and(|s| !s.world_paused || s.eval_while_paused)
    }

    /// The tutorial ended: the callout hides (its instruction goes back to the reset state, 82D29B18).
    pub fn reset_callout(&mut self) {
        if let Ok(mut c) = self.callout.lock() {
            c.instruction.hide();
            c.update(0.0);
            let visible = c.instruction.visible;
            c.instruction = Instruction { revision: c.instruction.revision.wrapping_add(1), visible, ..Instruction::default() };
        }
    }

    /// The fade overlay alpha (0 clear, 1 covered); retail draws no overlay from it (research b1081).
    pub fn fade_alpha(&self) -> f32 {
        self.fade.lock().map(|f| f.alpha.max(f.graph.unwrap_or(0.0))).unwrap_or(0.0)
    }

    /// The amount the last fade tick posted (cMsgFadeAmount NormalizedAmount), None when that tick posted none: what
    /// the post_fx grade reads (827A9CA0 -> 827AAF10, reset to -1 after each record).
    pub fn fade_amount(&self) -> Option<f32> {
        self.fade.lock().ok().and_then(|f| f.graph.or(f.posted))
    }

    /// A challenge script's Effects.StartEffect fade on this fade object (contests, lessons).
    pub fn start_fade(&self, mode: FadeMode, seconds: f32) {
        if let Ok(mut f) = self.fade.lock() {
            let msgs = f.fade.start(mode, seconds);
            f.take(msgs);
        }
    }

    pub fn fading_out(&self) -> bool {
        self.fade.lock().is_ok_and(|f| f.fade.going_out())
    }

    /// Ends every fade at once, clear (82D5C080).
    pub fn clear_fade(&self) {
        if let Ok(mut f) = self.fade.lock() {
            let msgs = f.fade.reset();
            f.take(msgs);
        }
    }

    /// The amount a challenge graph's own fade posted this frame (one_up_host.rs), None when it posts none.
    pub fn set_graph_fade(&self, amount: Option<f32>) {
        if let Ok(mut f) = self.fade.lock() {
            f.graph = amount;
        }
    }
}

/// The fade object on the game clock: whole 60 Hz ticks from the frame time, the last alpha, the finishes seen.
#[derive(Default)]
pub struct FadeHost {
    pub fade: Fade,
    pub alpha: f32,
    /// The amount the last tick posted, None when it posted none (kept over frames that run no tick).
    pub posted: Option<f32>,
    /// [`Presenter::set_graph_fade`].
    graph: Option<f32>,
    finished: [bool; 4],
    carry: f32,
}

impl FadeHost {
    fn take(&mut self, msgs: Vec<FadeMsg>) {
        self.posted = None;
        for m in msgs {
            match m {
                FadeMsg::Alpha(a) => {
                    self.alpha = a;
                    self.posted = Some(a);
                }
                FadeMsg::Other(_) => {}
                FadeMsg::Finished(mode) => self.finished[mode as usize] = true,
            }
        }
    }

    pub fn advance(&mut self, dt: f32) {
        self.carry += dt.max(0.0);
        let step = self.fade.params.step.max(1e-4);
        let mut n = 0;
        while self.carry >= step && n < 60 {
            self.carry -= step;
            let msgs = self.fade.tick();
            self.take(msgs);
            n += 1;
        }
        if n == 60 {
            self.carry = 0.0;
        }
    }
}

/// FadeIn (0) / FadeOut (1), 8257B040: arg1 seconds (lenient float); done on the fade's finish message for its own
/// mode; undo cancels every slot (82D5C010, overlay off at once); stop does nothing.
pub struct FadeHandler {
    host: Arc<Mutex<FadeHost>>,
    mode: FadeMode,
}

impl Handler for FadeHandler {
    fn start(&mut self, event: &Event) {
        let seconds = event.args[0].as_deref().map(lenient_float).unwrap_or(0.0);
        if let Ok(mut h) = self.host.lock() {
            h.finished[self.mode as usize] = false;
            let msgs = h.fade.start(self.mode, seconds);
            h.take(msgs);
        }
        info!("PRESENTATION {} {seconds} s (the amount feeds the post_fx grade; with disc data the picture does not change)", event.kind);
    }
    fn is_done(&mut self, _event: &Event) -> bool {
        self.host.lock().map(|h| h.finished[self.mode as usize]).unwrap_or(true)
    }
    fn undo(&mut self, _event: &Event) {
        if let Ok(mut h) = self.host.lock() {
            h.fade.cancel_all();
        }
    }
}

/// The once-a-frame update for every group, unless a tutorial already ran it this frame.
pub fn tick(mut presenter: bevy::prelude::ResMut<Presenter>, time: bevy::prelude::Res<bevy::prelude::Time>) {
    if !presenter.driven {
        presenter.update(time.delta_secs());
    }
    presenter.driven = false;
}

/// Startup: the presentation speech lines from the install (none without the export: Speech events then only log).
pub fn load_speech(presenter: bevy::prelude::Res<Presenter>, config: bevy::prelude::Res<crate::config::Config>) {
    let lines = SpeechLines::load(&config.asset_root);
    info!("PRESENTATION speech: {} speakers, {} lines", lines.speakers.len(), lines.lines.len());
    if let Ok(mut s) = presenter.speech.lock() {
        *s = lines;
    }
}

/// Scripted dialogue captions: a line with a text shows it while it plays (824A9D38), page by page, and clears it at its
/// end (824A54D0). docs/hails-additions/42-challenges.md#presentation-speech
pub fn captions(presenter: bevy::prelude::Res<Presenter>, time: bevy::prelude::Res<bevy::prelude::Time>,
                line: Option<bevy::prelude::ResMut<crate::movie_player::MovieSubtitle>>,
                mut state: bevy::prelude::Local<(u64, Option<skate_data::subtitles::TimedLine>)>) {
    let Some(mut line) = line else { return };
    let Ok(lines) = presenter.speech.lock() else { return };
    let (seen, shown) = &mut *state;
    if lines.playing <= 0.0 {
        *shown = None;
    } else if *seen != lines.started {
        *shown = crate::language::string(&lines.caption).and_then(|text| skate_data::subtitles::TimedLine::new(&text));
    } else {
        *shown = shown.take().and_then(|s| s.after(time.delta_secs() * 1000.0));
    }
    *seen = lines.started;
    if line.page.as_deref() != shown.as_ref().map(|s| s.page()) {
        line.set_page(shown.as_ref().map(|s| s.page().to_owned()));
    }
}

/// The nis.big export (`private/audio/speech/nis.json`, decoded lines in `speech/nis/<file>.wav`) by (character,
/// speech id), and the eSk8Characters speaker names (`menu-tables.json` speakers). Data a mod can replace.
#[derive(Default)]
pub struct SpeechLines {
    pub speakers: Vec<String>,
    /// A line's takes in nisresident.big's file-table order (824A5A08).
    pub lines: BTreeMap<(u32, u32), Vec<String>>,
    pub audio: std::path::PathBuf,
    /// Speech id -> main-cast event (TU3 0x8224F1B8, read by 824AC050: `menu-tables.json` `cast_lines`).
    pub cast: skate_audio::world::cameraman::ScriptTable,
    /// Per line: the take order this pass and the cursor (82482130).
    picks: BTreeMap<(u32, u32), (Vec<usize>, usize)>,
    /// The shuffle's random source (retail: the global PRNG 82A8AF10; ours seeded, so runs repeat).
    rng: u32,
    /// Seconds left of the line playing now (one stream: a request meanwhile does not play, b1014).
    pub playing: f32,
    /// Counts the lines started; a Speech whose line was stopped by a later one ends (cMsgSpeechEnded).
    started: u64,
    /// The caption's text id of the line started last.
    caption: String,
    /// The playing line was stopped; `nis_speech` takes this and ends its voice.
    pub stop: bool,
    /// A cutscene's sting (its own stream): seconds left, the count of stings started, stopped.
    sting: f32,
    sting_started: u64,
    pub stop_sting: bool,
}

/// The text id of a take's caption (82481FE8: the file name behind a prefix, in capitals).
fn caption_id(file: &str) -> String {
    format!("SPEECH_SCRIPTED_{}", file.to_ascii_uppercase())
}

/// The SFXPost character: a cutscene's stings.
pub const SFX_POST: u32 = 99;

/// The one line that may cut in while a line plays (824A4EE8): SkateCoach (31) 5706, Coach Frank's quit line.
pub const QUIT_LINE: (u32, u32) = (31, 5706);

impl SpeechLines {
    /// 824A4EE8: while a line plays only the quit line is taken; it stops the current line and plays next.
    pub fn may_play(&self, line: (u32, u32)) -> bool {
        self.playing <= 0.0 || line == QUIT_LINE
    }

    fn begin(&mut self, seconds: f32, file: &str) -> u64 {
        self.playing = seconds;
        self.caption = caption_id(file);
        self.started += 1;
        self.started
    }

    pub fn load(asset_root: &std::path::Path) -> Self {
        let (speakers, cast) = std::fs::read_to_string(asset_root.join(crate::retail_menus::TABLES)).ok()
            .and_then(|t| skate_data::menu_tables::MenuTables::from_json(&t).ok())
            .map(|t| (t.speakers, t.cast_lines)).unwrap_or_default();
        let cast = skate_audio::world::cameraman::ScriptTable::from_rows(&cast);
        let audio = asset_root.join("private/audio/speech/nis");
        let mut lines: BTreeMap<(u32, u32), Vec<String>> = BTreeMap::new();
        let index = std::fs::read_to_string(asset_root.join("private/audio/speech/nis.json")).ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
        for l in index.as_ref().and_then(|i| i["lines"].as_array()).into_iter().flatten() {
            let (Some(c), Some(id), Some(file)) = (l["character"].as_u64(), l["id"].as_u64(), l["file"].as_str()) else { continue };
            lines.entry((c as u32, id as u32)).or_default().push(file.to_owned());
        }
        // post.big's stingers (audio manifest "stingers": id -> file under private/audio): SFXPost (99) lines the NIS
        // post track plays (research b1177), taken before an nis.big line of the same id.
        let manifest = std::fs::read_to_string(asset_root.join("private/audio/audio_manifest.json")).ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
        for (id, entry) in manifest.as_ref().and_then(|m| m["stingers"].as_object()).into_iter().flatten() {
            let (Ok(id), Some(file)) = (id.parse::<u32>(), entry["file"].as_str()) else { continue };
            let path = asset_root.join("private/audio").join(file).with_extension("");
            lines.insert((SFX_POST, id), vec![path.to_string_lossy().into_owned()]);
        }
        Self { speakers, lines, audio, cast, picks: BTreeMap::new(), rng: 0x9E37_79B9, playing: 0.0, started: 0, caption: String::new(), stop: false, sting: 0.0, sting_started: 0, stop_sting: false }
    }

    /// The main-cast event of a cast speech id (824AC050's table, [`Self::cast`]).
    pub fn cast_event(&self, id: u32) -> Option<u16> {
        self.cast.event(id)
    }

    fn random(&mut self) -> u32 {
        if self.rng == 0 {
            self.rng = 0x9E37_79B9;
        }
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng
    }

    /// 82482130: takes play round-robin; at the start of each pass a line with more than 2 takes is shuffled with
    /// count / 2 swaps of random pairs (824821C0), so 2 takes alternate in file order.
    pub fn pick(&mut self, line: (u32, u32)) -> Option<String> {
        let count = self.lines.get(&line)?.len();
        if count == 0 {
            return None;
        }
        let (mut order, cursor) = self.picks.remove(&line).unwrap_or_else(|| ((0..count).collect(), 0));
        if cursor == 0 && count > 2 {
            for _ in 0..count / 2 {
                let (a, b) = (self.random() as usize % count, self.random() as usize % count);
                order.swap(a, b);
            }
        }
        let take = order[cursor];
        self.picks.insert(line, (order, (cursor + 1) % count));
        self.lines.get(&line).map(|t| t[take].clone())
    }

    /// 8257C308: the speaker name's eSk8Characters id (exact name).
    pub fn character(&self, speaker: &str) -> Option<u32> {
        self.speakers.iter().position(|s| s == speaker).map(|i| i as u32)
    }
}

/// A line a Speech event started.
#[derive(Clone, Debug, PartialEq)]
pub struct SpeechPlay {
    pub file: std::path::PathBuf,
    pub character: u32,
    pub id: u32,
    pub seconds: f32,
}

/// Seconds of a 16-bit PCM wav from its header (byte rate) and size; None if unreadable.
fn wav_seconds(path: &std::path::Path) -> Option<f32> {
    use std::io::Read;
    let mut head = [0u8; 44];
    let mut f = std::fs::File::open(path).ok()?;
    f.read_exact(&mut head).ok()?;
    let rate = u32::from_le_bytes(head[28..32].try_into().ok()?);
    let len = f.metadata().ok()?.len();
    (rate > 0 && &head[0..4] == b"RIFF").then(|| (len.saturating_sub(44)) as f32 / rate as f32)
}

/// Speech (2) / SpeechNoWait (3), 8257C308 (b874): arg1 the speaker (eSk8Characters name), arg2 the speech id (atoi).
/// Speech holds its group until the line ends or 10.0 s (821963E4), SpeechNoWait finishes at once.
/// The take: `SpeechLines::pick` (b1014). NOT RETAIL YET: the Unknown speaker's AudioCharacterOverride attribute.
pub struct SpeechHandler {
    lines: Arc<Mutex<SpeechLines>>,
    out: Arc<Mutex<Vec<SpeechPlay>>>,
    cast: Arc<Mutex<Vec<CastSpeech>>>,
    wait: bool,
    left: f32,
    /// `SpeechLines::started` when this event's line began.
    line: u64,
}

/// A cast line a Speech event asked for: the speaker's character (the eSk8Characters index, also its main-cast
/// voice) and the main-cast event of the speech id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CastSpeech {
    pub character: u32,
    pub event: u16,
    pub id: u32,
    /// PlaySkaterSpeech's param (-1: none; Speech events pass none).
    pub param: i32,
}

/// The first NIS speech id: lower ids are cast / announcer / camera-man lines (824A4EE8: `4999 < id`).
pub const NIS_FIRST_ID: u32 = 5000;

impl Presenter {
    /// PlaySkaterSpeech's cast line (824AC050): the id's main-cast event from the loaded table, queued for the world
    /// speech on `character`'s voice. None: no event for the id (nothing posted).
    pub fn cast_line(&self, character: u32, id: u32, param: i32) -> Option<u16> {
        let event = self.speech.lock().ok()?.cast_event(id)?;
        if let Ok(mut out) = self.cast_out.lock() {
            out.push(CastSpeech { character, event, id, param });
        }
        Some(event)
    }
}

/// Speech's own limit (821963E4).
pub const SPEECH_TIMEOUT: f32 = 10.0;

impl Handler for SpeechHandler {
    fn start(&mut self, event: &Event) {
        self.left = 0.0;
        let speaker = event.args[0].as_deref().unwrap_or("");
        let id = event.args[1].as_deref().map(lenient_float).unwrap_or(0.0) as u32;
        let Ok(mut lines) = self.lines.lock() else { return };
        let Some(character) = lines.character(speaker) else {
            info!("PRESENTATION {} {speaker} {id}: unknown speaker (no speaker table?)", event.kind);
            return;
        };
        // Ids under 5000 are cast lines, not NIS (Speech_Play 824A4EE8): the id's main-cast event from retail's table
        // (824AC050), asked of the speaker on the world speech's main cast. The event does not wait on them.
        if id < NIS_FIRST_ID {
            match lines.cast_event(id) {
                Some(cast_event) => {
                    info!("PRESENTATION {} {speaker} ({character}) {id}: main-cast event {cast_event}", event.kind);
                    if let Ok(mut out) = self.cast.lock() {
                        out.push(CastSpeech { character, event: cast_event, id, param: -1 });
                    }
                }
                None => info!("PRESENTATION {} {speaker} ({character}) {id}: no main-cast event for this id", event.kind),
            }
            return;
        }
        // A line already playing: the request ends at once (Started + Ended on the next update, b1014), except the
        // quit line, which stops it (the stopped line's Speech ends) and plays.
        if !lines.may_play((character, id)) {
            info!("PRESENTATION {} {speaker} ({character}) {id}: a line is playing, not played", event.kind);
            return;
        }
        let Some(file) = lines.pick((character, id)) else {
            info!("PRESENTATION {} {speaker} ({character}) {id}: no line in the export", event.kind);
            return;
        };
        let path = lines.audio.join(format!("{file}.wav"));
        let seconds = wav_seconds(&path).unwrap_or(0.0);
        info!("PRESENTATION {} {speaker} ({character}) {id}: {file} {seconds:.2} s", event.kind);
        self.line = lines.begin(seconds, &file);
        if self.wait {
            self.left = seconds.min(SPEECH_TIMEOUT);
        }
        if let Ok(mut out) = self.out.lock() {
            out.push(SpeechPlay { file: path, character, id, seconds });
        }
    }
    fn update(&mut self, _event: &Event, dt: f32) {
        self.left -= dt;
        if self.lines.lock().is_ok_and(|l| l.started != self.line) {
            self.left = 0.0;
        }
    }
    fn is_done(&mut self, _event: &Event) -> bool {
        self.left <= 0.0
    }
    fn stop(&mut self, _event: &Event) {
        self.left = 0.0;
    }
}

/// The Object Dropper events (doc 42 "Park tutorials"), done at once.
struct DropperHandler {
    rules: Arc<Mutex<DropperRules>>,
}

impl Handler for DropperHandler {
    fn start(&mut self, event: &Event) {
        if let Ok(mut r) = self.rules.lock() {
            r.event(&event.kind, event.args[0].as_deref());
        }
    }
}

/// GrantAchievement: the career grants the named achievement (done at once).
pub struct GrantHandler {
    grants: Arc<Mutex<Vec<String>>>,
}

impl Handler for GrantHandler {
    fn start(&mut self, event: &Event) {
        if let (Some(name), Ok(mut g)) = (event.args[0].clone(), self.grants.lock()) {
            g.push(name);
        }
    }
}

/// The presentation sim controller (owner +0x1C8, research b900 §5, b902 §2): its rate as a timestep (0 = not set),
/// the fix in air (+0xC), the input restriction mask (+0x10), objective evaluation while paused (controller +8 ->
/// +0x80) and the PauseSim requests for the pause manager (mode 5).
#[derive(Default)]
pub struct SimControl {
    pub timestep: f32,
    pub fix_in_air: bool,
    pub input_mask: u32,
    pub eval_while_paused: bool,
    /// PauseSim (true: push mode 5, 8256E638) and UnpauseSim (false: remove every mode 5 entry, 825621A8) in order,
    /// for `apply_sim_control`.
    pub pause_ops: Vec<bool>,
    /// Mode 5 entries this controller pushed and has not removed (so a tutorial's end can drop them).
    pub paused: bool,
    /// The world does not step (the pause manager's simulation bit), as of the last `apply_sim_control`.
    pub world_paused: bool,
}

impl SimControl {
    /// Handler stop 82579B90: unfix, evaluation off, unpause, rate restored, restrictions cleared.
    pub fn stop_all(&mut self) {
        self.fix_in_air = false;
        self.eval_while_paused = false;
        self.pause_ops.push(false);
        self.restore();
        self.input_mask = 0;
    }

    /// vt+0x80: +0x14 = 0, so the controller stops posting and the sim returns to 1/60 about 2 ticks later.
    pub fn restore(&mut self) {
        if self.timestep > 0.0 {
            info!("PRESENTATION RestoreSimRate (timestep {:.4} -> normal)", self.timestep);
        }
        self.timestep = 0.0;
    }
}

/// SetSimRate (47, 8282A2F8 via the handler): timestep 1 / atof(arg1), arg1 a tick rate ("30" = 30 ticks a second,
/// half speed against 60); undo restores. RestoreSimRate (48). Both done at once; the handlers' stop (82579B90)
/// restores the rate.
pub struct SimRateHandler {
    host: Arc<Mutex<SimControl>>,
    set: bool,
}

impl Handler for SimRateHandler {
    fn start(&mut self, event: &Event) {
        let Ok(mut s) = self.host.lock() else { return };
        if !self.set {
            s.restore();
            return;
        }
        let rate = event.args[0].as_deref().map(lenient_float).unwrap_or(0.0);
        if rate > 0.0 {
            s.timestep = 1.0 / rate;
            info!("PRESENTATION SetSimRate {rate} (timestep {:.4})", s.timestep);
        } else {
            info!("PRESENTATION SetSimRate {:?}: not a rate, ignored", event.args[0]);
        }
    }
    fn undo(&mut self, _event: &Event) {
        if self.set {
            if let Ok(mut s) = self.host.lock() {
                s.restore();
            }
        }
    }
    fn stop(&mut self, _event: &Event) {
        if let Ok(mut s) = self.host.lock() {
            s.stop_all();
        }
    }
}

/// The sim controller's other types (b900 §5): all done at once; undo per type; stop resets everything (82579B90).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimOp {
    /// FixSkaterInAir 35 (vt+0x64, 82561D40: +0xC = 1) / UnfixSkaterInAir 36 (vt+0x68).
    Fix,
    Unfix,
    /// EvaluateObjectivesWhileSimPaused 43 / StopEvaluating... 44 (vt+0x84(1 / 0)).
    Eval,
    StopEval,
    /// PauseSim 45 (vt+0x74) / UnpauseSim 46 (vt+0x78).
    Pause,
    Unpause,
    /// EnableInputRestriction 51 (vt+0x6C(atoi(arg1)): mask |= arg) / ClearInputRestrictions 52 (vt+0x70: mask = 0).
    Restrict,
    ClearRestrict,
}

pub struct SimStateHandler {
    host: Arc<Mutex<SimControl>>,
    op: SimOp,
}

impl Handler for SimStateHandler {
    fn start(&mut self, event: &Event) {
        let Ok(mut s) = self.host.lock() else { return };
        match self.op {
            SimOp::Fix => s.fix_in_air = true,
            SimOp::Unfix => s.fix_in_air = false,
            SimOp::Eval => s.eval_while_paused = true,
            SimOp::StopEval => s.eval_while_paused = false,
            SimOp::Pause => s.pause_ops.push(true),
            SimOp::Unpause => s.pause_ops.push(false),
            SimOp::Restrict => s.input_mask |= event.args[0].as_deref().map(atoi).unwrap_or(0) as u32,
            SimOp::ClearRestrict => s.input_mask = 0,
        }
        info!("PRESENTATION {} {:?} (mask {:#x})", event.kind, event.args[0], s.input_mask);
    }
    fn undo(&mut self, _event: &Event) {
        let Ok(mut s) = self.host.lock() else { return };
        match self.op {
            SimOp::Fix => s.fix_in_air = false,
            SimOp::Eval => s.eval_while_paused = false,
            SimOp::Pause => s.pause_ops.push(false),
            SimOp::Restrict => s.input_mask = 0,
            _ => {}
        }
    }
    fn stop(&mut self, _event: &Event) {
        if let Ok(mut s) = self.host.lock() {
            s.stop_all();
        }
    }
}

/// C atoi: leading spaces, a sign, then digits; anything else ends it (0 with no digits).
fn atoi(text: &str) -> i32 {
    let t = text.trim_start();
    let (neg, rest) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let n = rest.bytes().take_while(u8::is_ascii_digit).fold(0i64, |n, d| (n * 10 + i64::from(d - b'0')).min(i64::from(i32::MAX) + 1));
    (if neg { -n } else { n }) as i32
}

/// The local player's presentation state outside the sim controller: the pin (cMsgPinPlayer) and the session
/// marker blocks (the TeleportManager's lists +0x48 set / +0x98 use, 82D55710..82D558B8).
#[derive(Default, Debug)]
pub struct PlayerHost {
    pub pinned: bool,
    pub set_marker_blocked: bool,
    pub use_marker_blocked: bool,
    /// CentralMessage text ids for the central HUD (slot 1).
    pub central: Vec<String>,
}

/// PinLocalPlayer 6 / UnpinLocalPlayer 7 (8257C938): posts cMsgPinPlayer(type == Pin), the message AI.PinAI posts
/// for the local player (8284ADC8), so the same pin as a contest's or race's; done at once. Undo (8257C9D8): only a
/// Pin unpins. Stop (8257C8B8): always unpins.
pub struct PinHandler {
    host: Arc<Mutex<PlayerHost>>,
    pin: bool,
}

impl Handler for PinHandler {
    fn start(&mut self, event: &Event) {
        if let Ok(mut h) = self.host.lock() {
            h.pinned = self.pin;
        }
        info!("PRESENTATION {}", event.kind);
    }
    fn undo(&mut self, _event: &Event) {
        if self.pin {
            if let Ok(mut h) = self.host.lock() {
                h.pinned = false;
            }
        }
    }
    fn stop(&mut self, _event: &Event) {
        if let Ok(mut h) = self.host.lock() {
            h.pinned = false;
        }
    }
}

/// Enable / DisableSetSessionMarker 11 / 12 and Enable / DisableUseSessionMarker 13 / 14 (8257A960): Disable adds the
/// local player to the list, Enable removes it; undo does the opposite (8257AA28); done at once.
pub struct SessionMarkerHandler {
    host: Arc<Mutex<PlayerHost>>,
    use_list: bool,
    block: bool,
}

impl SessionMarkerHandler {
    fn set(&self, block: bool) {
        if let Ok(mut h) = self.host.lock() {
            if self.use_list {
                h.use_marker_blocked = block;
            } else {
                h.set_marker_blocked = block;
            }
        }
    }
}

impl Handler for SessionMarkerHandler {
    fn start(&mut self, event: &Event) {
        self.set(self.block);
        info!("PRESENTATION {}", event.kind);
    }
    fn undo(&mut self, _event: &Event) {
        self.set(!self.block);
    }
}

/// CentralMessage 23 (HUD group 82578A80): arg1 (null: ID_COMMON_UNKNOWN) into the central HUD's first slot; done
/// at once. Undo / stop: nothing.
pub struct CentralHandler {
    host: Arc<Mutex<PlayerHost>>,
}

impl Handler for CentralHandler {
    fn start(&mut self, event: &Event) {
        let id = event.args[0].clone().filter(|a| !a.is_empty()).unwrap_or_else(|| "ID_COMMON_UNKNOWN".into());
        info!("PRESENTATION CentralMessage {id}");
        if let Ok(mut h) = self.host.lock() {
            h.central.push(id);
        }
    }
}

/// The Replay request and its end (`replay.rs` plays the window as a reel clip).
#[derive(Default, Debug)]
pub struct ReplayHost {
    /// Seconds back from now a Replay asked for, not taken yet.
    pub request: Option<f64>,
    pub finished: bool,
}

/// Replay 19 (the NIS handler 8257ACA0's replay key, b874 §2): the NIS player replays the last atoi(arg1) seconds
/// (now - arg1 * 60 ticks .. now); done on the scene's end (cMsgNISChallengeNotify). Stop: the scene stops.
pub struct ReplayHandler {
    host: Arc<Mutex<ReplayHost>>,
}

impl Handler for ReplayHandler {
    fn start(&mut self, event: &Event) {
        let seconds = event.args[0].as_deref().map(atoi).unwrap_or(0).max(0);
        info!("PRESENTATION Replay last {seconds} s");
        if let Ok(mut h) = self.host.lock() {
            h.request = Some(f64::from(seconds));
            h.finished = false;
        }
    }
    fn is_done(&mut self, _event: &Event) -> bool {
        self.host.lock().map(|h| h.finished).unwrap_or(true)
    }
    fn stop(&mut self, _event: &Event) {
        if let Ok(mut h) = self.host.lock() {
            h.request = None;
            h.finished = true;
        }
    }
}

/// The tutorial callout's instruction and HUD component (skate-core `challenges::callout`); the states it produced
/// wait in `states` until the challenge HUD takes them.
#[derive(Default)]
pub struct CalloutHost {
    pub instruction: Instruction,
    pub panel: Panel,
    /// PlayerStance_IsRegular is false (the gestures re-place on a change, state 77).
    pub goofy: bool,
    /// Riding switch (FE+0xE0 +0x14), the second stance flag of 825DE940 (research b1182).
    pub switch: bool,
    pub states: Vec<i32>,
}

impl CalloutHost {
    pub fn update(&mut self, dt: f32) {
        let states = self.panel.update(&self.instruction, dt, !self.goofy);
        for s in &states {
            info!("PRESENTATION callout state {s} key {} text {}", self.instruction.key, self.instruction.text);
        }
        self.states.extend(states);
    }
}

/// ShowTutorialCalloutHUD (20): arg1 the gesture record key (empty = text only), arg2 the text; HideTutorialCalloutHUD
/// (21). Both done at once.
pub struct CalloutHandler {
    host: Arc<Mutex<CalloutHost>>,
    show: bool,
}

impl Handler for CalloutHandler {
    fn start(&mut self, event: &Event) {
        if let Ok(mut h) = self.host.lock() {
            if self.show {
                h.instruction.show(event.args[0].as_deref(), event.args[1].as_deref().unwrap_or(""));
            } else {
                h.instruction.hide();
            }
        }
    }
}

/// 82AE9028: skips leading characters that cannot start a number, then reads the longest float prefix.
fn lenient_float(s: &str) -> f32 {
    let start = s.find(|c: char| c.is_ascii_digit() || c == '-' || c == '.').unwrap_or(s.len());
    let rest = &s[start..];
    (1..=rest.len()).rev().filter(|&i| rest.is_char_boundary(i)).find_map(|i| rest[..i].parse::<f32>().ok()).unwrap_or(0.0)
}

/// The trickdisplay HUD element's part flags (element +0x8D..+0x8F; all set by its constructor in 8265A7E8).
/// The HUD's update (82666BC0) sends screen events 20 / 22 / 24 for a hidden part and 21 / 23 / 25 for a shown one.
/// The movie's SetState: 20 / 21 = the multiplier, 24 / 25 = the score, and 22 / 23 have no handler.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrickDisplayParts {
    pub shown: [bool; 3],
}

impl Default for TrickDisplayParts {
    fn default() -> Self {
        Self { shown: [true; 3] }
    }
}

impl TrickDisplayParts {
    /// The screen events for the parts that differ from `applied`.
    pub fn states(&self, applied: [bool; 3]) -> Vec<u32> {
        (0..3).filter(|&i| self.shown[i] != applied[i]).map(|i| 20 + 2 * i as u32 + self.shown[i] as u32).collect()
    }
}

/// ActivateMinimalScoringHUD (49) hides the three parts and DeactivateMinimalScoringHUD (50) shows them (82578A80).
/// Undo does the opposite (82579478). Stop shows them (825799F8). Both are done at once.
pub struct MinimalScoringHandler {
    host: Arc<Mutex<TrickDisplayParts>>,
    minimal: bool,
}

impl MinimalScoringHandler {
    fn set(&self, shown: bool) {
        if let Ok(mut h) = self.host.lock() {
            h.shown = [shown; 3];
        }
    }
}

impl Handler for MinimalScoringHandler {
    fn start(&mut self, _event: &Event) {
        self.set(!self.minimal);
    }
    fn undo(&mut self, _event: &Event) {
        self.set(self.minimal);
    }
    fn stop(&mut self, _event: &Event) {
        self.set(true);
    }
}

/// The Show / Hide events of the trick analyzer, pump meter and manual meter (start 82579FD0, undo 8257A160): Show
/// turns the other two off. Undo does the opposite. Done at once; stop does nothing.
pub struct MeterHandler {
    host: Arc<Mutex<HudMeters>>,
    meter: Meter,
    show: bool,
}

impl MeterHandler {
    fn set(&self, show: bool) {
        if let Ok(mut h) = self.host.lock() {
            if show {
                h.show_only(self.meter);
            } else {
                h.set(self.meter, false);
            }
        }
    }
}

impl Handler for MeterHandler {
    fn start(&mut self, _event: &Event) {
        self.set(self.show);
    }
    fn undo(&mut self, _event: &Event) {
        self.set(!self.show);
    }
}

/// One event type's behavior (retail start / update / done / undo / stop slots; b900).
pub trait Handler: Send + Sync {
    fn start(&mut self, event: &Event);
    fn update(&mut self, _event: &Event, _dt: f32) {}
    /// Instant types are done at once.
    fn is_done(&mut self, _event: &Event) -> bool {
        true
    }
    fn undo(&mut self, _event: &Event) {}
    fn stop(&mut self, _event: &Event) {}
}

/// Between the NIS events and the NIS player (`nis_player`): the scene to play, a stop, and the end report.
#[derive(Default, Debug)]
pub struct NisHost {
    /// A scene the player has not taken yet.
    pub request: Option<String>,
    /// A located playback definition's world position and facing for the request (b1050 / b1078): the scene plays
    /// there instead of at its record's origin. None: the record's origin.
    pub placement: Option<([f32; 3], [f32; 3])>,
    /// The submitted player slots (ResetNISPlayerIndexes + submits; b1082): actor i of kind `dynamic` plays slot
    /// cast[i], -1 or past the end leaves it out. Empty: none submitted.
    pub cast: Vec<i32>,
    /// Per player slot, the look its competitor wears (retail's slot table 83067068 +0x98 character key; b1082):
    /// a characters_marquee key; None for the player (slot 0) or an empty slot.
    pub slot_looks: Vec<Option<String>>,
    /// The player should end the running scene (the event's stop: skip / group removal).
    pub stop: bool,
    /// The running scene ended (retail cMsgNISChallengeNotify with +0x10 == 1, 8257AE30).
    pub finished: bool,
    /// A skip request (retail PostMsg_NISSkip 8285F0E8: the skip button, or a mod); the player decides whether the
    /// running scene may be skipped.
    pub skip: bool,
}

/// NIS (type 5, start 8257ACA0, research b874): plays scene arg1; done when the player reports the scene's end; stop
/// (8257AE68) stops the player; undo does nothing.
/// ShowMapTutorial (event 68, PresHudGroup_Start, b1076): pushes FE 71, the map tutorial video; the event ends at once
/// [inferred: the screen, not the event, holds the player].
pub struct MapTutorialHandler {
    requests: Arc<Mutex<u32>>,
}

impl Handler for MapTutorialHandler {
    fn start(&mut self, _event: &Event) {
        info!("PRESENTATION ShowMapTutorial: FE 71 requested");
        if let Ok(mut n) = self.requests.lock() {
            *n += 1;
        }
    }
    fn is_done(&mut self, _event: &Event) -> bool {
        true
    }
}

pub struct NisHandler {
    host: Arc<Mutex<NisHost>>,
}

impl Handler for NisHandler {
    fn start(&mut self, event: &Event) {
        let scene = event.args[0].clone().unwrap_or_default();
        info!("PRESENTATION NIS {scene}");
        if let Ok(mut h) = self.host.lock() {
            h.request = Some(scene);
            h.placement = None;
            h.cast.clear();
            h.slot_looks.clear();
            h.stop = false;
            h.finished = false;
        }
    }
    fn is_done(&mut self, _event: &Event) -> bool {
        self.host.lock().map(|h| h.finished).unwrap_or(true)
    }
    fn stop(&mut self, _event: &Event) {
        if let Ok(mut h) = self.host.lock() {
            h.request = None;
            h.stop = true;
        }
    }
}

/// SFX (type 65, research b874): hash64(arg1) to the audio object's vt+0x2C(hash, 0), the call Audio_PlayFeSound makes,
/// so it plays the `fe` record named arg1; done at once.
pub struct SfxHandler {
    out: Arc<Mutex<Vec<String>>>,
}

impl Handler for SfxHandler {
    fn start(&mut self, event: &Event) {
        if let (Some(name), Ok(mut out)) = (event.args[0].clone().filter(|n| !n.is_empty()), self.out.lock()) {
            info!("PRESENTATION SFX {name}");
            out.push(name);
        }
    }
}

/// The scene's teleport request and its end report (`challenges.rs` resolves the locator and moves the skater).
#[derive(Default, Debug)]
pub struct TeleportHost {
    /// A locator name the game has not taken yet.
    pub request: Option<String>,
    /// The teleport is done (or could not be made).
    pub finished: bool,
}

/// TeleportLocalPlayer (type 8, start 8257A628, research b874): with arg2 empty, a teleport to locator arg1 with
/// the 0.5 s transition (82D54C90), done when the transition ends (8257A7D8). NOT RETAIL YET: arg2 (a named target
/// through the teleport subsystem's vt+0x24) is logged and done at once; no exported row sets it.
pub struct TeleportHandler {
    host: Arc<Mutex<TeleportHost>>,
}

impl Handler for TeleportHandler {
    fn start(&mut self, event: &Event) {
        let Ok(mut h) = self.host.lock() else { return };
        let target = event.args[0].clone().filter(|n| !n.is_empty());
        if event.args[1].as_deref().is_some_and(|a| !a.is_empty()) || target.is_none() {
            info!("PRESENTATION TeleportLocalPlayer {:?} (not ported: done at once)", event.args);
            h.request = None;
            h.finished = true;
            return;
        }
        info!("PRESENTATION TeleportLocalPlayer {target:?}");
        h.request = target;
        h.finished = false;
    }
    fn is_done(&mut self, _event: &Event) -> bool {
        self.host.lock().map(|h| h.finished).unwrap_or(true)
    }
    fn stop(&mut self, _event: &Event) {
        if let Ok(mut h) = self.host.lock() {
            h.request = None;
            h.finished = true;
        }
    }
}

/// Plays the SFX events' records. A teleport request no running tutorial took this frame (another owner's group)
/// is done at once, as before its port. NOT RETAIL YET: teleports outside the tutorials.
pub(crate) fn play_sfx(presenter: Option<bevy::prelude::Res<Presenter>>, mut sounds: bevy::prelude::MessageWriter<crate::ui_audio::FrontendSound>) {
    let Some(p) = presenter else { return };
    for name in p.sfx.lock().map(|mut o| std::mem::take(&mut *o)).unwrap_or_default() {
        sounds.write(crate::ui_audio::FrontendSound::named(&name));
    }
    if let Ok(mut t) = p.teleport.lock() {
        if let Some(name) = t.request.take() {
            info!("PRESENTATION TeleportLocalPlayer {name}: no tutorial runs (not ported here: done at once)");
            t.finished = true;
        }
    }
}

/// The sim controller's per-frame update (8256E4F0) and the other hosts' game side: the PauseSim requests on the
/// pause manager, the restriction mask on the actor (+0x774, skater slot 32), the fix in air (skater slot 30: bit 23
/// this frame, kept while the skater is in the air, state category 200), the Replay window, the central messages.
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_sim_control(
    presenter: Option<bevy::prelude::Res<Presenter>>,
    mut pause: Option<bevy::prelude::ResMut<crate::pause_man::ThePauseMan>>,
    mut controls: Option<bevy::prelude::ResMut<crate::physics::PlayerControls>>,
    mut physics: Option<bevy::prelude::ResMut<crate::physics::GamePhysics>>,
    skater: Option<bevy::prelude::Res<crate::physics::SkaterRuntime>>,
    mut replay: Option<bevy::prelude::ResMut<crate::replay::Replay>>,
    mut central: bevy::prelude::MessageWriter<crate::hud_central::CentralMessage>,
    mut replaying: bevy::prelude::Local<bool>,
) {
    let Some(p) = presenter else { return };
    if let Ok(mut s) = p.sim.lock() {
        for push in std::mem::take(&mut s.pause_ops) {
            if let Some(m) = pause.as_deref_mut() {
                if push {
                    m.push(skate_core::pause_man::mode::SIMULATION);
                } else {
                    m.pop(skate_core::pause_man::mode::SIMULATION);
                }
            }
            s.paused = push;
        }
        s.world_paused = !crate::pause_man::world_steps(pause.as_deref());
        if let Some(c) = controls.as_deref_mut() {
            c.actor_flags = s.input_mask;
        }
        let airborne = skater.as_deref().is_some_and(|k| k.player_input.physical.state.category_12 == 200);
        if let Some(ph) = physics.as_deref_mut() {
            ph.set_fixed_in_air(s.fix_in_air);
        }
        if s.fix_in_air {
            s.fix_in_air = airborne;
        }
    }
    if let Ok(mut h) = p.player.lock() {
        for id in std::mem::take(&mut h.central) {
            central.write(crate::hud_central::CentralMessage::new(id));
        }
    }
    if let (Ok(mut h), Some(r)) = (p.replay.lock(), replay.as_deref_mut()) {
        if let Some(seconds) = h.request.take() {
            let now = r.last_time();
            r.reel_done = false;
            r.play_reel_clip(now - seconds, now, None);
            *replaying = true;
        } else if *replaying && h.finished {
            r.stop_reel();
            *replaying = false;
        } else if *replaying && r.reel_done {
            r.reel_done = false;
            h.finished = true;
            *replaying = false;
        }
    }
}

/// WorldScriptCommand requests (guid, command) and the guids whose command graph finished.
#[derive(Default)]
pub struct WorldScriptRequests {
    pub requests: Vec<(u64, String)>,
    pub finished: Vec<u64>,
}

/// WorldScriptCommand / ...AndWait (828A9E98, research b1192): arg1 the instance guid as signed decimal (82AE8F78),
/// arg2 the command. The plain one is done at once; AndWait holds the group until the runtime reports the command's
/// graph entered its complete state (research b1203, doc 42 "World scripts").
pub struct WorldScriptHandler {
    host: Arc<Mutex<WorldScriptRequests>>,
    wait: bool,
    guid: Option<u64>,
}

impl Handler for WorldScriptHandler {
    fn start(&mut self, event: &Event) {
        let guid = event.args[0].as_deref().and_then(|g| g.trim().parse::<i64>().ok()).map(|g| g as u64);
        let command = event.args[1].clone().unwrap_or_default();
        info!("PRESENTATION {} {:?} {command:?}", event.kind, guid.map(|g| format!("{g:016X}")));
        self.guid = guid.filter(|_| self.wait);
        if let (Some(g), Ok(mut h)) = (guid, self.host.lock()) {
            h.finished.retain(|f| *f != g);
            h.requests.push((g, command));
        }
    }
    fn is_done(&mut self, _event: &Event) -> bool {
        let Some(g) = self.guid else { return true };
        self.host.lock().map(|h| h.finished.contains(&g)).unwrap_or(true)
    }
    fn stop(&mut self, _event: &Event) {
        self.guid = None;
    }
}

/// A type whose host is not ported yet: logged, done at once (NOT RETAIL YET for the waiting types such as NIS, FMV,
/// Speech, which retail holds until their end message).
pub struct Stub;

impl Handler for Stub {
    fn start(&mut self, event: &Event) {
        info!("PRESENTATION stub {} {:?} (not ported: done at once)", event.kind, event.args);
    }
}

/// Wait (type 4, 8257C820): holds the group for arg1 seconds of game time (atof; an unreadable number waits 0).
#[derive(Default)]
pub struct Wait {
    left: f32,
}

impl Handler for Wait {
    fn start(&mut self, event: &Event) {
        self.left = event.args[0].as_deref().and_then(|a| a.trim().parse::<f32>().ok()).unwrap_or(0.0);
    }
    fn update(&mut self, _event: &Event, dt: f32) {
        self.left -= dt;
    }
    fn is_done(&mut self, _event: &Event) -> bool {
        self.left <= 0.0
    }
    fn stop(&mut self, _event: &Event) {
        self.left = 0.0;
    }
}

/// Who registered a handler: the engine's own, or a mod (dropped with `remove_mod`, the engine's comes back).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Engine,
    Mod(String),
}

struct Entry {
    handler: Box<dyn Handler>,
    source: Source,
}

/// The handler map (retail's map by type; R11). Unknown names log once per event and finish.
pub struct Registry {
    engine: BTreeMap<String, Box<dyn Handler>>,
    overrides: BTreeMap<String, Entry>,
}

impl Default for Registry {
    /// Every retail type: Wait ported, the rest logged stubs.
    fn default() -> Self {
        let mut engine: BTreeMap<String, Box<dyn Handler>> = EVENT_TYPES.iter().map(|n| (n.to_string(), Box::new(Stub) as Box<dyn Handler>)).collect();
        engine.insert("Wait".into(), Box::new(Wait::default()));
        Self { engine, overrides: BTreeMap::new() }
    }
}

impl Registry {
    /// The engine's handler for a type (a ported host replacing its stub).
    pub fn set_engine(&mut self, kind: &str, handler: Box<dyn Handler>) {
        self.engine.insert(kind.into(), handler);
    }

    /// A mod's handler: a new type, or an override of a retail one while the mod is on.
    pub fn set_mod(&mut self, mod_id: &str, kind: &str, handler: Box<dyn Handler>) {
        self.overrides.insert(kind.into(), Entry { handler, source: Source::Mod(mod_id.into()) });
    }

    /// Mod disable: its handlers go (the manager's `remove_owner` stops its running events first).
    pub fn remove_mod(&mut self, mod_id: &str) {
        self.overrides.retain(|_, e| e.source != Source::Mod(mod_id.into()));
    }

    pub fn source(&self, kind: &str) -> Option<Source> {
        match self.overrides.get(kind) {
            Some(e) => Some(e.source.clone()),
            None => self.engine.contains_key(kind).then_some(Source::Engine),
        }
    }

    fn get(&mut self, kind: &str) -> Option<&mut Box<dyn Handler>> {
        match self.overrides.get_mut(kind) {
            Some(e) => Some(&mut e.handler),
            None => self.engine.get_mut(kind),
        }
    }
}

impl Handlers for Registry {
    fn start(&mut self, event: &Event) {
        match self.get(&event.kind) {
            Some(h) => h.start(event),
            None => info!("PRESENTATION unknown type {} {:?}: done at once", event.kind, event.args),
        }
    }
    fn update(&mut self, event: &Event, dt: f32) {
        if let Some(h) = self.get(&event.kind) {
            h.update(event, dt);
        }
    }
    fn is_done(&mut self, event: &Event) -> bool {
        self.get(&event.kind).is_none_or(|h| h.is_done(event))
    }
    fn undo(&mut self, event: &Event) {
        if let Some(h) = self.get(&event.kind) {
            h.undo(event);
        }
    }
    fn stop(&mut self, event: &Event) {
        if let Some(h) = self.get(&event.kind) {
            h.stop(event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skate_core::presentation::{Group, Manager, Out};

    fn ev(kind: &str, arg: Option<&str>) -> Event {
        Event { kind: kind.into(), args: [arg.map(Into::into), None], mask: 0 }
    }

    fn group(id: &str, events: Vec<Event>) -> Group {
        Group { id: id.into(), owner: "t".into(), events }
    }

    #[test]
    fn a_spoken_line_shows_its_caption_while_it_plays() {
        use bevy::prelude::*;
        crate::language::set_mod_text([(caption_id("99_9999_TST-CAP_1"), "[1000]One[2000]Two".to_owned())].into());
        let mut app = App::new();
        app.init_resource::<Time>().init_resource::<crate::movie_player::MovieSubtitle>().init_resource::<Presenter>().add_systems(Update, captions);
        let page = |app: &mut App, ms: u64| {
            app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_millis(ms));
            app.update();
            app.world().resource::<crate::movie_player::MovieSubtitle>().page.clone()
        };
        assert_eq!(page(&mut app, 16), None);
        app.world().resource::<Presenter>().speech.lock().unwrap().begin(5.0, "99_9999_tst-cap_1");
        assert_eq!(page(&mut app, 16).as_deref(), Some("One"));
        assert_eq!(page(&mut app, 1000).as_deref(), Some("Two"));
        app.world().resource::<Presenter>().speech.lock().unwrap().playing = 0.0;
        assert_eq!(page(&mut app, 16), None, "the line ended");
        app.world().resource::<Presenter>().speech.lock().unwrap().begin(5.0, "99_9999_NO-TEXT_1");
        assert_eq!(page(&mut app, 16), None);
        crate::language::set_mod_text(Default::default());
    }

    #[test]
    fn every_retail_type_has_a_handler_and_unknown_ones_finish() {
        let mut r = Registry::default();
        assert!(EVENT_TYPES.iter().all(|k| r.source(k) == Some(Source::Engine)));
        let mut m = Manager::default();
        m.start(group("a", vec![ev("NIS", Some("intro")), ev("NoSuchType", None), ev("CentralMessage", Some("ID_X"))]));
        assert_eq!(m.update(0.016, &mut r), [Out::GroupFinished("a".into())]);
    }

    #[test]
    fn nis_holds_its_group_until_the_player_reports_the_end() {
        let mut p = Presenter::default();
        p.manager.start(group("a", vec![ev("NIS", Some("tut_sksc_01"))]));
        assert!(p.update(0.016).is_empty());
        assert_eq!(p.nis.lock().unwrap().request.take().as_deref(), Some("tut_sksc_01"));
        assert!(p.update(0.016).is_empty());
        p.nis.lock().unwrap().finished = true;
        assert_eq!(p.update(0.016), [Out::GroupFinished("a".into())]);
        // A removed group stops the running scene.
        p.manager.start(group("b", vec![ev("NIS", Some("tut_sksc_02"))]));
        p.update(0.016);
        p.manager.remove_owner("t", &mut p.handlers);
        assert!(p.nis.lock().unwrap().stop);
    }

    /// The id table (setup's `cast_lines`, synthetic rows here) maps ids to main-cast events; event 0 is a real event.
    #[test]
    fn cast_speech_ids_map_to_main_cast_events() {
        let p = Presenter::default();
        p.speech.lock().unwrap().cast = skate_audio::world::cameraman::ScriptTable::from_rows(&[[101, 0], [309, 8]]);
        let s = p.speech.lock().unwrap();
        assert_eq!((s.cast_event(101), s.cast_event(309), s.cast_event(5044)), (Some(0), Some(8), None));
        drop(s);
        assert_eq!(p.cast_line(26, 309, 3), Some(8));
        assert_eq!(p.cast_line(26, 310, 3), None, "no row: nothing queued");
        assert_eq!(*p.cast_out.lock().unwrap(), [CastSpeech { character: 26, event: 8, id: 309, param: 3 }]);
    }

    /// A SpeechNoWait with a cast id asks the main cast for the event in the speaker's voice and does not wait.
    #[test]
    fn a_cast_speech_event_goes_to_the_main_cast() {
        let mut p = Presenter::default();
        if let Ok(mut s) = p.speech.lock() {
            s.speakers = (0..31).map(|i| if i == 30 { "Reda".to_string() } else { format!("s{i}") }).collect();
            s.cast = skate_audio::world::cameraman::ScriptTable::from_rows(&[[309, 8]]);
        }
        p.manager.start(group("ftl", vec![Event { kind: "SpeechNoWait".into(), args: [Some("Reda".into()), Some("309".into())], mask: 0 }]));
        assert_eq!(p.update(1.0 / 60.0), [Out::GroupFinished("ftl".into())]);
        let out = p.cast_out.lock().map(|o| o.clone()).unwrap_or_default();
        assert_eq!(out, [CastSpeech { character: 30, event: 8, id: 309, param: -1 }]);
    }

    #[test]
    fn wait_holds_the_group_for_its_seconds() {
        let mut r = Registry::default();
        let mut m = Manager::default();
        m.start(group("a", vec![ev("Wait", Some("0.5")), ev("SFX", Some("x"))]));
        assert!(m.update(0.25, &mut r).is_empty());
        assert_eq!(m.update(0.25, &mut r), [Out::GroupFinished("a".into())]);
    }

    #[test]
    fn fade_out_holds_its_group_until_black_and_a_fade_in_clears_it() {
        let mut p = Presenter::default();
        p.manager.start(group("a", vec![ev("FadeOut", Some("0.5"))]));
        let mut finished = 0;
        for n in 1..=40 {
            if !p.update(1.0 / 60.0).is_empty() {
                finished = n;
                break;
            }
        }
        // the start update posts nothing; the fade reaches black after 30 to 31 ticks
        assert!((30..=32).contains(&finished), "{finished}");
        assert_eq!(p.fade_alpha(), 1.0);
        p.update(1.0 / 60.0);
        assert_eq!(p.fade_amount(), Some(1.0), "a held FadeOut posts 1 every tick (the grade's input)");
        p.manager.start(group("b", vec![ev("FadeIn", Some("x0.25"))]));
        let mut done = false;
        for _ in 0..40 {
            done |= !p.update(1.0 / 60.0).is_empty();
        }
        assert!(done && p.fade_alpha() < 1e-3 && !p.fade.lock().unwrap().fade.overlay);
        p.update(1.0 / 60.0);
        assert_eq!(p.fade_amount(), None, "no slot posts: the grade has no fade input");
        assert_eq!(lenient_float("abc-1.5e1z"), -15.0);
    }

    #[test]
    fn callout_events_reach_the_challenge_hud_in_order_and_cleanup_hides_it() {
        let mut p = Presenter::default();
        let mut hint = ev("ShowTutorialCalloutHUD", Some("kickflip"));
        hint.args[1] = Some("ID_CHALLENGE_TUT_SKSC_11_HINT_N_01".into());
        p.manager.start(group("a", vec![hint, ev("Wait", Some("0.5"))]));
        p.update(0.0);
        p.update(1.0 / 60.0);
        let mut hud = crate::hud_challenge::ChallengeHudState::default();
        crate::hud_challenge::take_callout(&mut hud, &p, None);
        assert_eq!((hud.callout.states.as_slice(), hud.callout.sent, hud.callout.text.as_str()), (&[-10, 10][..], 2, "ID_CHALLENGE_TUT_SKSC_11_HINT_N_01"));
        p.reset_callout();
        crate::hud_challenge::take_callout(&mut hud, &p, None);
        assert_eq!((hud.callout.states.last(), hud.callout.sent), (Some(&-20), 3));
    }

    #[test]
    fn sfx_queues_its_record_and_a_teleport_holds_its_group_until_the_move_ends() {
        let mut p = Presenter::default();
        p.manager.start(group("a", vec![ev("SFX", Some("tutorial_off")), ev("TeleportLocalPlayer", Some("tut_sksc_02_startlocator_01"))]));
        let out = p.update(0.0);
        assert_eq!(p.sfx.lock().unwrap().as_slice(), ["tutorial_off".to_string()]);
        assert!(out.is_empty(), "the teleport holds the group");
        assert_eq!(p.teleport.lock().unwrap().request.as_deref(), Some("tut_sksc_02_startlocator_01"));
        p.teleport.lock().unwrap().request = None;
        assert!(p.update(1.0 / 60.0).is_empty(), "taken, still moving");
        p.teleport.lock().unwrap().finished = true;
        assert!(matches!(p.update(1.0 / 60.0).as_slice(), [Out::GroupFinished(id)] if id == "a"));
        let mut named = ev("TeleportLocalPlayer", Some("x"));
        named.args[1] = Some("target".into());
        p.manager.start(group("b", vec![named]));
        assert!(matches!(p.update(0.0).as_slice(), [Out::GroupFinished(id)] if id == "b"), "a named target is done at once");
    }

    #[test]
    fn set_sim_rate_holds_a_tick_rate_until_restored_or_reset() {
        let mut p = Presenter::default();
        p.manager.start(group("a", vec![ev("SetSimRate", Some("30"))]));
        p.update(0.0);
        assert_eq!(p.sim_timestep(), Some(1.0 / 30.0));
        p.manager.start(group("b", vec![ev("RestoreSimRate", Some("60"))]));
        p.update(0.0);
        assert_eq!(p.sim_timestep(), None);
        p.manager.start(group("c", vec![ev("SetSimRate", Some("45"))]));
        p.update(0.0);
        assert_eq!(p.sim_timestep(), Some(1.0 / 45.0));
        p.reset_sim();
        assert_eq!(p.sim_timestep(), None);
        p.manager.start(group("d", vec![ev("SetSimRate", Some("junk"))]));
        p.update(0.0);
        assert_eq!(p.sim_timestep(), None, "an unreadable rate is ignored");
    }

    #[test]
    fn a_lesson_pins_restricts_pauses_and_blocks_the_marker_until_undone() {
        let mut p = Presenter::default();
        p.manager.start(group("intro", vec![ev("EnableInputRestriction", Some("8191")), ev("PinLocalPlayer", None),
            ev("DisableUseSessionMarker", None), ev("PauseSim", None), ev("FixSkaterInAir", None),
            ev("EvaluateObjectivesWhileSimPaused", None), ev("CentralMessage", None)]));
        p.update(0.0);
        assert!(p.player_pinned());
        assert_eq!(p.marker_blocks(), (false, true));
        {
            let s = p.sim.lock().unwrap();
            assert_eq!(s.input_mask, 8191);
            assert!(s.fix_in_air && s.eval_while_paused);
            assert_eq!(s.pause_ops, vec![true]);
        }
        assert_eq!(p.player.lock().unwrap().central, vec!["ID_COMMON_UNKNOWN".to_owned()], "a null id reads the unknown one");
        p.manager.start(group("hint", vec![ev("EnableInputRestriction", Some("2048")), ev("UnpinLocalPlayer", None),
            ev("EnableUseSessionMarker", None), ev("UnpauseSim", None), ev("UnfixSkaterInAir", None),
            ev("StopEvaluatingObjectivesWhileSimPaused", None)]));
        p.update(0.0);
        assert!(!p.player_pinned());
        assert_eq!(p.marker_blocks(), (false, false));
        let s = p.sim.lock().unwrap();
        assert_eq!(s.input_mask, 8191 | 2048, "restrictions add up until cleared");
        assert!(!s.fix_in_air && !s.eval_while_paused);
        assert_eq!(s.pause_ops, vec![true, false]);
    }

    #[test]
    fn a_skipped_lesson_group_undoes_its_pause_pin_and_restriction() {
        let mut p = Presenter::default();
        p.manager.start(group("a", vec![ev("PauseSim", None), ev("PinLocalPlayer", None), ev("EnableInputRestriction", Some("7")),
            ev("Wait", Some("5"))]));
        p.update(0.0);
        let mut handlers = std::mem::take(&mut p.handlers);
        p.manager.skip("a", &mut handlers);
        p.handlers = handlers;
        assert!(!p.player_pinned());
        let s = p.sim.lock().unwrap();
        assert_eq!(s.input_mask, 0);
        assert_eq!(s.pause_ops, vec![true, false], "PauseSim's undo unpauses");
    }

    #[test]
    fn atoi_reads_like_c() {
        assert_eq!(atoi("8191"), 8191);
        assert_eq!(atoi("  -3x"), -3);
        assert_eq!(atoi("junk"), 0);
    }

    /// A mono 16-bit wav of `seconds` at 48 kHz.
    fn wav(seconds: f32) -> Vec<u8> {
        let data = (seconds * 48_000.0) as u32 * 2;
        let mut w = Vec::new();
        w.extend(b"RIFF");
        w.extend((36 + data).to_le_bytes());
        w.extend(b"WAVEfmt ");
        w.extend(16u32.to_le_bytes());
        w.extend(1u16.to_le_bytes());
        w.extend(1u16.to_le_bytes());
        w.extend(48_000u32.to_le_bytes());
        w.extend(96_000u32.to_le_bytes());
        w.extend(2u16.to_le_bytes());
        w.extend(16u16.to_le_bytes());
        w.extend(b"data");
        w.extend(data.to_le_bytes());
        w.resize(w.len() + data as usize, 0);
        w
    }

    #[test]
    fn stingers_load_as_sfx_post_lines_before_nis_lines() {
        let root = std::env::temp_dir().join(format!("skate-stinger-test-{}", std::process::id()));
        let stingers = root.join("private/audio/stingers");
        std::fs::create_dir_all(&stingers).unwrap();
        std::fs::write(stingers.join("99_9105_dom_intro.wav"), wav(0.25)).unwrap();
        std::fs::write(root.join("private/audio/audio_manifest.json"),
            r#"{"stingers":{"9105":{"name":"dom_intro","file":"stingers/99_9105_dom_intro.wav"},"x":{"file":"y.wav"}}}"#).unwrap();
        std::fs::create_dir_all(root.join("private/audio/speech")).unwrap();
        std::fs::write(root.join("private/audio/speech/nis.json"), r#"{"lines":[{"character":99,"id":9105,"file":"99_9105_old"},{"character":99,"id":6003,"file":"99_6003_x"}]}"#).unwrap();
        let mut lines = SpeechLines::load(&root);
        assert_eq!(lines.lines.len(), 2);
        assert_eq!(lines.lines[&(99, 6003)], vec!["99_6003_x".to_owned()]);
        let file = lines.pick((99, 9105)).unwrap();
        assert!(lines.audio.join(format!("{file}.wav")).exists(), "the stinger's own file: {file}");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn speech_plays_the_speakers_line_and_waits_for_its_end_while_no_wait_finishes_at_once() {
        let dir = std::env::temp_dir().join(format!("skate-speech-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("31_5012_TUT-X_3.wav"), wav(0.5)).unwrap();
        let mut p = Presenter::default();
        {
            let mut lines = p.speech.lock().unwrap();
            lines.speakers = (0..104).map(|i| if i == 31 { "SkateCoach".to_owned() } else { format!("S{i}") }).collect();
            lines.lines.insert((31, 5012), vec!["31_5012_TUT-X_3".into()]);
            lines.audio = dir.clone();
        }
        let mut speech = ev("Speech", Some("SkateCoach"));
        speech.args[1] = Some("5012".into());
        p.manager.start(group("a", vec![speech.clone()]));
        assert!(p.update(0.0).is_empty(), "holds for the line");
        assert!(p.update(0.25).is_empty());
        assert_eq!(p.update(0.3), [Out::GroupFinished("a".into())]);
        let played = std::mem::take(&mut *p.speech_out.lock().unwrap());
        assert_eq!((played.len(), played[0].character, played[0].id), (1, 31, 5012));
        assert!((played[0].seconds - 0.5).abs() < 1e-3);
        speech.kind = "SpeechNoWait".into();
        p.manager.start(group("b", vec![speech, ev("Speech", Some("Nobody"))]));
        assert_eq!(p.update(0.0), [Out::GroupFinished("b".into())], "no wait; an unknown speaker finishes at once");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn only_the_quit_line_cuts_in_and_the_stopped_speech_ends() {
        let dir = std::env::temp_dir().join(format!("skate-quit-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["31_5012_A", "31_5013_B", "31_5706_Q"] {
            std::fs::write(dir.join(format!("{f}.wav")), wav(2.0)).unwrap();
        }
        let mut p = Presenter::default();
        {
            let mut lines = p.speech.lock().unwrap();
            lines.speakers = (0..104).map(|i| if i == 31 { "SkateCoach".to_owned() } else { format!("S{i}") }).collect();
            for (id, f) in [(5012, "31_5012_A"), (5013, "31_5013_B"), (5706, "31_5706_Q")] {
                lines.lines.insert((31, id), vec![f.into()]);
            }
            lines.audio = dir.clone();
        }
        let line = |kind: &str, id: &str| {
            let mut e = ev(kind, Some("SkateCoach"));
            e.args[1] = Some(id.into());
            e
        };
        p.manager.start(group("a", vec![line("Speech", "5012")]));
        assert!(p.update(0.1).is_empty(), "holds for its line");
        // Requests from outside the group (the FE natives' path reaches the same speech system).
        assert!(!p.play_line((31, 5013)), "another line does not play while one plays");
        assert!(p.play_line(QUIT_LINE), "the quit line plays over the current one");
        let played: Vec<u32> = p.speech_out.lock().unwrap().iter().map(|s| s.id).collect();
        assert_eq!(played, [5012, 5706]);
        assert_eq!(p.update(0.1), [Out::GroupFinished("a".into())], "the stopped line's Speech ends");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_sting_has_its_own_stream_beside_one_scene_line() {
        let p = Presenter::default();
        for (c, id) in [(40, 5001), (40, 5002), (SFX_POST, 7001)] {
            p.speech.lock().unwrap().lines.insert((c, id), vec![format!("{c}_{id}")]);
        }
        let run = |line: f32, sting: f32| {
            let mut l = p.speech.lock().unwrap();
            (l.playing, l.sting) = (line, sting);
        };
        let left = || { let l = p.speech.lock().unwrap(); (l.playing, l.sting) };
        let sting = p.play_scene_line((SFX_POST, 7001)).unwrap();
        run(0.0, 4.0);
        let first = p.play_scene_line((40, 5001)).expect("a line plays over the sting");
        run(3.0, 4.0);
        assert_eq!(p.play_scene_line((40, 5002)), None, "both streams are busy");
        run(3.0, 0.0);
        assert_ne!(p.play_scene_line((40, 5002)), Some(first), "a newer line replaces the older");
        run(3.0, 0.0);
        p.stop_line(first);
        assert_eq!(left().0, 3.0, "not that line any more");
        p.play_scene_line((SFX_POST, 7001)).unwrap();
        assert_eq!(left().0, 0.0, "a sting stops the running line");
        assert!(p.speech.lock().unwrap().stop);
        run(0.0, 4.0);
        p.stop_sting(sting);
        assert_eq!(left().1, 4.0, "an older sting");
        assert_eq!(p.play_scene_line((40, 9999)), None);
    }

    #[test]
    fn takes_play_round_robin_two_alternate_and_more_shuffle_each_pass() {
        let mut l = SpeechLines::default();
        l.lines.insert((31, 1), vec!["a".into(), "b".into()]);
        l.lines.insert((31, 2), (0..5).map(|i| i.to_string()).collect());
        assert_eq!([l.pick((31, 1)), l.pick((31, 1)), l.pick((31, 1))], [Some("a".into()), Some("b".into()), Some("a".into())]);
        let mut pass: Vec<String> = (0..5).filter_map(|_| l.pick((31, 2))).collect();
        pass.sort();
        assert_eq!(pass, ["0", "1", "2", "3", "4"], "every take once per pass");
        assert_eq!(l.pick((9, 9)), None);
    }

    struct Hold;
    impl Handler for Hold {
        fn start(&mut self, _event: &Event) {}
        fn is_done(&mut self, _event: &Event) -> bool {
            false
        }
    }

    #[test]
    fn a_mod_overrides_a_type_until_it_is_removed() {
        let mut r = Registry::default();
        r.set_mod("hold", "FadeIn", Box::new(Hold));
        assert_eq!(r.source("FadeIn"), Some(Source::Mod("hold".into())));
        let mut m = Manager::default();
        m.start(group("a", vec![ev("FadeIn", None)]));
        assert!(m.update(0.1, &mut r).is_empty(), "the mod's handler holds the group");
        r.remove_mod("hold");
        assert_eq!(r.source("FadeIn"), Some(Source::Engine));
        assert_eq!(m.update(0.1, &mut r), [Out::GroupFinished("a".into())]);
    }
}

#[cfg(test)]
mod minimal_scoring_tests {
    use super::*;

    #[test]
    fn world_script_commands_parse_the_signed_guid_and_and_wait_holds_until_finished() {
        let host = Arc::new(Mutex::new(WorldScriptRequests::default()));
        let event = Event { kind: "WorldScriptCommandAndWait".into(), args: [Some("3202084649600091164".into()), Some("start".into())], mask: 0 };
        let mut plain = WorldScriptHandler { host: host.clone(), wait: false, guid: None };
        plain.start(&event);
        assert!(plain.is_done(&event));
        let mut wait = WorldScriptHandler { host: host.clone(), wait: true, guid: None };
        wait.start(&event);
        assert_eq!(host.lock().unwrap().requests, vec![(0x2C70_1706_0025_041C, "start".to_string()); 2]);
        assert!(!wait.is_done(&event));
        host.lock().unwrap().finished.push(0x2C70_1706_0025_041C);
        assert!(wait.is_done(&event));
        let negative = Event { kind: "WorldScriptCommand".into(), args: [Some("-1".into()), Some("stop".into())], mask: 0 };
        plain.start(&negative);
        assert_eq!(host.lock().unwrap().requests[2], (u64::MAX, "stop".to_string()));
    }

    #[test]
    fn minimal_scoring_hides_the_trick_display_parts_and_undo_and_stop_show_them() {
        let host = Arc::new(Mutex::new(TrickDisplayParts::default()));
        let event = Event { kind: "ActivateMinimalScoringHUD".into(), args: [None, None], mask: 0 };
        let mut on = MinimalScoringHandler { host: host.clone(), minimal: true };
        let mut off = MinimalScoringHandler { host: host.clone(), minimal: false };
        let parts = |h: &Arc<Mutex<TrickDisplayParts>>| *h.lock().unwrap();
        on.start(&event);
        assert_eq!(parts(&host).shown, [false; 3]);
        assert_eq!(parts(&host).states([true; 3]), vec![20, 22, 24], "the hide events per part (82666BC0)");
        assert!(parts(&host).states([false; 3]).is_empty(), "nothing changed, nothing sent");
        on.undo(&event);
        assert_eq!(parts(&host).shown, [true; 3]);
        off.undo(&event);
        assert_eq!(parts(&host).states([true; 3]), vec![20, 22, 24]);
        on.stop(&event);
        assert_eq!(parts(&host).states([false; 3]), vec![21, 23, 25]);
    }

    #[test]
    fn meter_events_leave_one_meter_on_and_undo_does_the_opposite() {
        let host = Arc::new(Mutex::new(HudMeters::default()));
        let event = Event { kind: "ShowTrickAnalyzer".into(), args: [None, None], mask: 0 };
        let handler = |meter, show| MeterHandler { host: host.clone(), meter, show };
        let on = || {
            let h = host.lock().unwrap();
            [Meter::Analyzer, Meter::Pump, Meter::Manual].map(|m| h.on(m))
        };
        handler(Meter::Manual, true).start(&event);
        handler(Meter::Analyzer, true).start(&event);
        assert_eq!(on(), [true, false, false]);
        handler(Meter::Manual, false).start(&event);
        assert_eq!(on(), [true, false, false], "Hide clears its own only");
        handler(Meter::Analyzer, true).stop(&event);
        assert_eq!(on(), [true, false, false]);
        handler(Meter::Pump, false).undo(&event);
        assert_eq!(on(), [false, true, false]);
        handler(Meter::Pump, true).undo(&event);
        assert_eq!(on(), [false; 3]);
    }
}
