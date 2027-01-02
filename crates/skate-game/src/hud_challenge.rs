//! The challenge HUD components (`hud2/hudtimer`, `hud2/dpo`, `hud2/hudobjective2`) and the own the spot banners
//! (`challenge/ownthespot`, `challenge/killedit`), each on its own APT VM next to the central message HUD.
//! The movies only read: their `HUDComponents.*` natives answer from [`ChallengeHudState`], which the challenge
//! runtime (challenges.rs) or a mod writes. Research b844 / b845; docs/hails-additions/42-challenges.md, "the
//! challenge HUD in play".
use crate::{
    apt_movie::Movie,
    apt_vm::{Host, ObjectKind, Value, Vm},
};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The components a challenge HUD shows, in draw order (retail eHUDComponent names).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) enum Component {
    Timer,
    Objective,
    Dpo,
    OwnedIt,
    KilledIt,
    /// The 3-2-1-GO before a race (`hud2/hudcountdown`, b995 item 4).
    Countdown,
    /// The race standings (`hud2/leaderboardhud`, b995 item 1).
    Leaderboard,
    /// The tutorial callout, "Coach Frank Says" (`hud2/hudtutorial`, b866 Â§1, b945 Â§2).
    Tutorial,
    /// Follow the leader's distance to the leader (`hud2/huddistance`, template 45, research b1006 item 8).
    DistanceMeter,
    /// The 1-Up / S.K.A.T.E letters (`hud2/hudthrowmes`, template 44 ThrowDownMessageHUD, research b1058).
    ThrowDown,
    /// The unique-tricks list (`hud2/hudabd`, ABDHUD, research b882 §5 / b1056).
    Abd,
}

impl Component {
    pub const ALL: [Component; 11] = [Component::Timer, Component::Objective, Component::Dpo, Component::OwnedIt, Component::KilledIt,
        Component::Countdown, Component::Leaderboard, Component::Tutorial, Component::DistanceMeter, Component::ThrowDown,
        Component::Abd];

    /// The converted movie (`private/hud/runtime/<file>`, tools/prepare_hud.py).
    pub fn file(self) -> &'static str {
        match self {
            Component::Timer => "hudtimer.json",
            Component::Objective => "hudobjective2.json",
            Component::Dpo => "dpo.json",
            Component::OwnedIt => "ownthespot.json",
            Component::KilledIt => "killedit.json",
            Component::Countdown => "hudcountdown.json",
            Component::Leaderboard => "leaderboardhud.json",
            Component::Tutorial => "hudtutorial.json",
            Component::DistanceMeter => "huddistance.json",
            Component::ThrowDown => "hudthrowmes.json",
            Component::Abd => "hudabd.json",
        }
    }

    /// The first Skate's movie of the component: the goals with their own class in a second movie, and the clock.
    pub fn first_file(self) -> Option<(&'static str, Option<&'static str>)> {
        match self {
            Component::Objective => Some(("objectivehud.json", Some("hudobjective.json"))),
            Component::Timer => Some(("timerhud.json", None)),
            _ => None,
        }
    }

    /// The movie's refresh state while shown (b844: timer 3 `UpdateTimerHUD`, dpo 3 `Update`, objective 3
    /// `SetupObjectives`, distance 3 from its refresh 826647E8); the banners have none.
    fn refresh_state(self) -> Option<f64> {
        match self {
            Component::Timer | Component::Dpo | Component::Objective | Component::DistanceMeter => Some(3.0),
            Component::OwnedIt | Component::KilledIt | Component::Countdown | Component::Leaderboard | Component::Tutorial | Component::ThrowDown
            | Component::Abd => None,
        }
    }
}

/// The front-end sound of each new second under 10 s on the challenge timer.
pub(crate) const LOW_TIME_SOUND: &str = "timer_end";

/// The timer element re-reads its timer on every 5th tick (82663B60, b845), the HUD's per-frame update at the
/// console's 30 Hz [inferred], so every 5/30 s of game time.
pub(crate) const TIMER_REFRESH_SECONDS: f32 = 5.0 / 30.0;

/// The timer element's tick counter (+0x34, 82663B60) in game time: a refresh falls due every `refresh` seconds.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TimerTicks {
    clock: f32,
    due: bool,
}

impl Default for TimerTicks {
    fn default() -> Self {
        Self { clock: 0.0, due: true }
    }
}

impl TimerTicks {
    pub(crate) fn advance(&mut self, seconds: f32, refresh: f32) {
        self.clock += seconds;
        // The epsilon keeps a 30 Hz frame on exactly every 5th tick despite float sums.
        if self.clock + 1e-4 >= refresh {
            self.clock = if refresh > 0.0 { (self.clock - refresh).max(0.0) % refresh } else { 0.0 };
            self.due = true;
        }
    }

    /// Whether this update re-reads the timer (and uses the refresh).
    pub(crate) fn take(&mut self) -> bool {
        std::mem::take(&mut self.due)
    }
}

/// One DPO (the score / target box): the numbers as shown and the title text id (retail `DPOSetParams` /
/// `DPOSetTitle`, `DPO_GetParams` items 0, 1, 2 and 4).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct DpoSlot {
    pub numerator: String,
    pub denominator: String,
    pub title: String,
    pub highlight: i32,
    /// `DPOSetIcon` (item 3, eDPOIcon; the movie does not draw it, b997 section 1).
    #[serde(default)]
    pub icon: u8,
    /// `DPOSetFormatType` + `DPOSetParams`: when set, the texts come from these values (formatter 8266AF68) instead of
    /// `numerator` / `denominator`.
    #[serde(default)]
    pub value: Option<DpoValue>,
}

/// A DPO's format (eDPOFormat value) and its two numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct DpoValue {
    pub format: u8,
    pub numerator: f32,
    pub denominator: f32,
}

/// A check box row's kind: the objective HUD component's constructor (82664B90) sets every row's type (+0x2F0 + 4i)
/// to 1; hudobjective2's SetObjective sends type 0 to its `fraction` frame, which hides the box.
pub(crate) const CHECK_ROW: i32 = 1;

/// One objective row (`Objective_GetObjective*`): state 0 fail, 1 success, 2 inactive, 3 active, 4 disabled; kind
/// non-zero (`CHECK_ROW`) = a check box row, 0 = a fraction row showing `value`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct ObjectiveRow {
    pub state: i32,
    pub kind: i32,
    pub title: String,
    pub value: String,
    /// The title's argument (tObjectiveDefinition word 4): retail formats the title with it once, in the objective
    /// constructor (82C726E8 through the typed formatter 8290C9A0, research b1020).
    #[serde(default)]
    pub title_arg: Option<String>,
}

/// The front-end sound the objective row fill (82664CC8) plays when a counter row's count rises by exactly 1:
/// `subobjective_success` (the `fe` record keyed by this hash).
pub(crate) const COUNTER_TICK_SOUND: u64 = 0xE147_1C52_1B56_0B43;

/// The row fill's counter tick: how many counter rows (type 0, `#count/total`) rose by exactly 1 since the last
/// call. `last` keeps each row's (title, count); a row that is new or changed its title does not tick [inferred:
/// the HUD component's first count is not read].
pub(crate) fn counter_ticks(last: &mut Vec<(String, Option<i32>)>, rows: &[ObjectiveRow]) -> usize {
    let count = |r: &ObjectiveRow| (r.kind == 0).then(|| r.value.trim_start_matches('#').split('/').next()?.parse().ok()).flatten();
    let now: Vec<(String, Option<i32>)> = rows.iter().map(|r| (r.title.clone(), count(r))).collect();
    let ticks = now.iter().zip(last.iter())
        .filter(|((title, c), (was_title, was))| title == was_title && matches!((c, was), (Some(c), Some(w)) if *c == w + 1))
        .count();
    *last = now;
    ticks
}

/// What the challenge HUD shows (retail's HUD elements `timer`, `dpo`, `objective` and the banner flags).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct FilmPick {
    pub index: usize,
    pub total: usize,
}

/// Serializable: the authority's run writes it, peers and replays show the same.
#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct ChallengeHudState {
    pub shown: Vec<Component>,
    pub timer_text: String,
    /// `Timer_GetData` item 1: the movie draws the time red when it is 0.
    pub timer_flag: i32,
    pub dpo: [DpoSlot; 2],
    pub two_dpos: bool,
    pub objectives: Vec<ObjectiveRow>,
    /// The objective HUD's activity name line (a text id the movie localizes): the tutorial's title ("Riding On 4
    /// Wheels" in the PS3 recording); none for own the spot (its 3-argument SetupObjectiveHUDData, b844).
    #[serde(default)]
    pub activity_title: Option<String>,
    /// The first Skate's film menu: which film of how many.
    #[serde(default)]
    pub film_pick: Option<FilmPick>,
    /// The first Skate's sign next to the goals (a `game_icons` frame).
    #[serde(default)]
    pub film_icon: String,
    /// Whole seconds left on the race countdown (`Countdown_GetCountdownTime` "#%d"; 0 draws GO).
    #[serde(default)]
    pub countdown: i32,
    #[serde(default)]
    pub leaderboard: LeaderboardHud,
    #[serde(default)]
    pub callout: CalloutHud,
    #[serde(default)]
    pub distance: DistanceHud,
    #[serde(default)]
    pub throwdown: ThrowDownHud,
    #[serde(default)]
    pub abd: AbdHud,
    /// The running team challenge's two logo textures (the central HUD's team banner, LoadTeamLogoTexture).
    #[serde(default)]
    pub team_logos: [String; 2],
    /// Its two team names (text ids or `#` literals), for the cutscene cards.
    #[serde(default)]
    pub team_names: [String; 2],
}

/// The ABD component's list (+0x10, 0x104-byte entries): HUD2.ABDHUDRefreshFilmTrickList (82852730) writes each
/// listed trick's scoring_trick label (record +0, via 8245F120) through 82659600, which keeps the first
/// [`ABD_ENTRIES`], each with count +0x114 = 0; ABDHUDClearList empties it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct AbdHud {
    pub entries: Vec<(String, i32)>,
}

/// The movie's list rows (labels 0tricks..5tricks; 82659600 stores entries below 5).
pub(crate) const ABD_ENTRIES: usize = 5;

impl AbdHud {
    pub fn refresh(&mut self, labels: impl IntoIterator<Item = String>) {
        self.entries = labels.into_iter().take(ABD_ENTRIES).map(|l| (l, 0)).collect();
    }
}

/// HUD2.ShowSkateMessage's letters (826692F8, research b1058): each new letter as the movie state the component
/// sends with its front-end sound, oldest first (at most 8), and the running count sent.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct ThrowDownHud {
    pub letters: Vec<(i32, String)>,
    pub sent: u32,
}

impl ThrowDownHud {
    /// A 1-Up letter (ShowSkateMessage with its skate flag false): SetState(letters + 5) and the letter's sound, the
    /// local runner's `1up_<1|u|p>_user`, another runner's `1up_<1|u|p>_challenger`; letters outside 1..=3 send the
    /// state without a sound.
    pub fn one_up(&mut self, letters: u32, local: bool) {
        let letter = match letters { 1 => Some("1"), 2 => Some("u"), 3 => Some("p"), _ => None };
        let sound = letter.map(|l| format!("1up_{l}_{}", if local { "user" } else { "challenger" })).unwrap_or_default();
        self.letters.push((letters as i32 + 5, sound));
        let over = self.letters.len().saturating_sub(8);
        self.letters.drain(..over);
        self.sent = self.sent.wrapping_add(1);
    }
}

/// What `DistanceMeter_GetData` (8265C978) returns: the shown distance as text (meters, or feet under imperial units)
/// and the color flag (0 red, 1 white).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct DistanceHud {
    pub metres: f32,
    pub imperial: bool,
    pub flag: i32,
    /// The distance the challenge fails at (the first Skate's movie turns red at 0.6 of it); 0 = none.
    #[serde(default)]
    pub limit: f32,
}

/// The tutorial callout as the movie reads it, and the SetState values the callout component sent (doc 42,
/// "Tutorial callout").
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct CalloutHud {
    /// GetTutorialHalText: a text id or literal.
    pub text: String,
    /// GetTutorialGesturesButtons: gesture, button, connector per slot.
    pub gestures: Vec<[String; 3]>,
    /// PlayerStance_IsRegular.
    pub regular: bool,
    /// Tricks.IsStanceTrickGesturesFlipped (825C2D60, research b1182).
    pub gestures_flipped: bool,
    /// The latest states, oldest first (at most 16), and the running count of every state sent.
    pub states: Vec<i32>,
    pub sent: u32,
}

/// Every frame, whatever runs: the presenter's callout states reach the HUD in the player's stance
/// (PlayerStance_IsRegular 826635A0: the natural stance, CAS byte +120).
pub(crate) fn show_callouts(presenter: Res<crate::presentation_run::Presenter>, skater: Option<Res<crate::physics::SkaterRuntime>>,
    guide: Option<Res<crate::trick_guide_host::TrickGuideData>>, mut hud: ResMut<ChallengeHudState>) {
    if let (Some(skater), Ok(mut c)) = (skater, presenter.callout.lock()) {
        c.goofy = !skater.animation.regular_stance();
        c.switch = skater.animation.riding_switch();
        if c.states.is_empty() {
            return;
        }
    }
    take_callout(&mut hud, &presenter, guide.as_deref());
}

/// Move the callout states the presenter produced into the HUD state, with the text and gestures they show.
pub(crate) fn take_callout(hud: &mut ChallengeHudState, presenter: &crate::presentation_run::Presenter, guide: Option<&crate::trick_guide_host::TrickGuideData>) {
    let Ok(mut c) = presenter.callout.lock() else { return };
    if c.states.is_empty() {
        return;
    }
    let states = std::mem::take(&mut c.states);
    let t = &c.instruction;
    let regular = !c.goofy;
    let stance = skate_core::trick_guide::Stance { regular, alternate: c.switch, ..Default::default() };
    let callout = &mut hud.callout;
    callout.text = t.text.clone();
    callout.regular = regular;
    callout.gestures_flipped = skate_core::trick_guide::gestures_flipped(stance);
    callout.gestures = if t.text_only {
        Vec::new()
    } else {
        guide.zip(skate_data::trick_guide::record_key(&t.key)).map(|(g, k)| g.0.callout_gestures(k, stance)).unwrap_or_default()
    };
    callout.sent = callout.sent.wrapping_add(states.len() as u32);
    callout.states.extend(states);
    let over = callout.states.len().saturating_sub(16);
    callout.states.drain(..over);
}

/// The variant text id the leaderboard movie treats as "no variant".
pub(crate) const LEADERBOARD_NO_VARIANT: &str = "ID_COMMON_UNKNOWN";

/// The leaderboard movie's data (`Leaderboard_Get*Block`, b995 item 1; layouts read from the disc movie 2026-11-08).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct LeaderboardHud {
    /// eLeaderBoardHUD layout (the movie's own values: RankNameTime 4 for races).
    pub layout: i32,
    /// `Mission.GetTitle` (a text id or literal).
    pub title: String,
    /// The variant line under the title (setup block item 3, HUD2 SetVariantString); the movie hides it for
    /// [`LEADERBOARD_NO_VARIANT`] ("#Unknown" too).
    pub variant: String,
    /// One row per racer, in data order (stable racer ids).
    pub rows: Vec<LeaderboardRow>,
    /// A team challenge's two team records (LeaderboardHUDInit teamsEnabled; research b1093 §1).
    #[serde(default)]
    pub teams: Option<TeamBoard>,
}

/// The leaderboard's team records (82851230 / 82851330 / 82851BB0 at B+0x174 + t * 0x14): team 0 is the player's,
/// drawn on top (red), team 1 below (blue).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct TeamBoard {
    /// Text ids or `#literal`s (the name block's last two entries, 8265E510).
    pub names: [String; 2],
    pub ranks: [i32; 2],
    pub scores: [f32; 2],
    pub highlight: [bool; 2],
    /// The row ids on team 0; every other row is on team 1.
    pub top: Vec<u32>,
}

impl TeamBoard {
    fn team(&self, id: u32) -> usize {
        usize::from(!self.top.contains(&id))
    }
}

/// One racer row: the 8 data-block items (rank, score, score text, highlight, turn, team, row slot, sort id) and its name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct LeaderboardRow {
    pub id: u32,
    pub rank: i32,
    /// Below 0 the movie shows "--" instead of `score_text`.
    pub score: f32,
    pub score_text: String,
    /// A text id (localized by the movie's language) or a `#literal`.
    pub name: String,
    /// The local player's row.
    pub highlight: bool,
}

/// The race layout (`eLeaderBoardHUD_RankNameTime`, set to 4 in leaderboardhud's init).
pub(crate) const LEADERBOARD_RANK_NAME_TIME: i32 = 4;
/// 1-Ups (`eLeaderBoardHUD_1up`, the movie's value 1, b882): LeaderboardHUDInit with menu type ThrowDown
/// [inferred: the C++ map from the menu type to the movie layout is not read; S.K.A.T.E has its own `Skate` 7].
pub(crate) const LEADERBOARD_ONE_UP: i32 = 1;
/// Contests with integer scores (`eLeaderBoardHUD_RankNameScore`).
pub(crate) const LEADERBOARD_RANK_NAME_SCORE: i32 = 3;
/// Contests with float scores (`eLeaderBoardHUD_RankNameFloatscore`).
pub(crate) const LEADERBOARD_RANK_NAME_FLOATSCORE: i32 = 6;

impl ChallengeHudState {
    pub fn show(&mut self, component: Component, shown: bool) {
        self.shown.retain(|c| *c != component);
        if shown {
            self.shown.push(component);
        }
    }

    pub fn is_shown(&self, component: Component) -> bool {
        self.shown.contains(&component)
    }

    /// The racers on the shown leaderboard (Skate 2's DPO moves up above 4).
    fn leaderboard_players(&self) -> usize {
        if self.is_shown(Component::Leaderboard) { self.leaderboard.rows.len() } else { 0 }
    }

    /// The part of the state a component reads, to tell whether it needs its refresh state.
    fn reads(&self, component: Component) -> String {
        match component {
            Component::Timer => format!("{}|{}", self.timer_text, self.timer_flag),
            Component::Dpo => format!("{:?}|{}", self.dpo, self.two_dpos),
            Component::Objective => format!("{:?}|{:?}|{:?}", self.objectives, self.film_pick, self.activity_title),
            Component::OwnedIt | Component::KilledIt | Component::Tutorial | Component::ThrowDown => String::new(),
            Component::Countdown => self.countdown.to_string(),
            Component::Leaderboard => format!("{:?}", self.leaderboard),
            Component::DistanceMeter => format!("{:?}", self.distance),
            Component::Abd => format!("{:?}", self.abd),
        }
    }
}

/// A DPO's numerator and denominator text: its values through the retail formatter (skate-core `dpo`, templates
/// localized and filled like FELanguage), else the texts as written.
fn dpo_texts(slot: &DpoSlot, localize: impl Fn(&str) -> String) -> (String, String) {
    use skate_core::challenges::dpo::{self, DpoFormat, DpoText};
    let Some(v) = slot.value else { return (slot.numerator.clone(), slot.denominator.clone()) };
    let format = DpoFormat::from_value(v.format).unwrap_or_default();
    let fill = |t: DpoText| match t {
        DpoText::Plain(s) => s,
        DpoText::Template { id, value } => crate::fe_language::format_string(
            &crate::fe_language::NumberFormat::current(), &localize(id), &[crate::fe_language::Arg::Number(value)]),
    };
    (fill(dpo::numerator(format, v.numerator)), fill(dpo::denominator(format, v.denominator)))
}

pub(crate) fn array(vm: &mut Vm, values: impl IntoIterator<Item = Value>) -> Result<Value, String> {
    let object = vm.object(ObjectKind::Plain);
    let mut n = 0;
    for value in values {
        vm.set(object, n.to_string(), value)?;
        n += 1;
    }
    vm.set(object, "length", Value::Number(n as f64))?;
    Ok(Value::Object(object))
}

/// A static number of a movie's script class (`_global.<class>.<name>`).
fn class_number(vm: &Vm, class: &str, name: &str) -> Option<f64> {
    let Value::Object(class) = vm.get(vm.global, class) else { return None };
    match vm.get(class, name) {
        Value::Number(n) => Some(n),
        _ => None,
    }
}

pub struct Bindings {
    pub movie: Movie,
    state: ChallengeHudState,
    /// `Audio.PlaySound` names the movie asked for since the last update (`fe` record names).
    pub sounds: Vec<String>,
    /// The screen controller the movie registered (`ScreenManager.OnLoaded(movie, controller)`).
    controller: Option<usize>,
    /// The last `Mission.SetKilledItShakeActivation` argument.
    pub shake: bool,
    /// Game Settings > Units is imperial (the `distance` text type shows feet), set by the HUD system each frame.
    pub imperial: bool,
    random: u32,
    /// The image slots Skate 2's DPO loads its icon into.
    pub image_slots: crate::image_renderer_host::ImageSlots,
    /// Object.registerClass bindings: linkage name -> class function.
    classes: BTreeMap<String, usize>,
    /// The movie is the first Skate's.
    first: bool,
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
        // MovieClip.attachMovie(linkage, name, depth[, init]) on one of this movie's clips (the gesture item attaches
        // its "g_" + gesture symbol); the new subtree's class constructors run before it returns, as on the menu
        // stage (apt_stage).
        // MovieClip.createEmptyMovieClip(name, depth): an empty sprite in this movie's display tree (gesture_item's
        // holder for the attached gesture).
        if method == "createEmptyMovieClip" && self.movie.instances.contains_key(&object) {
            let name = args.first().map(Value::text).unwrap_or_default();
            let depth = args.get(1).map_or(0, crate::apt_vm::to_integer);
            let id = crate::apt_stage::new_clip(vm, object, &name)?;
            self.movie.adopt_empty(vm, id, object, depth)?;
            return Ok(Value::Object(id));
        }
        if method == "attachMovie" && self.movie.instances.contains_key(&object) {
            let linkage = args.first().map(Value::text).unwrap_or_default();
            let name = args.get(1).map(Value::text).unwrap_or_default();
            let depth = args.get(2).map_or(0, crate::apt_vm::to_integer);
            let init = match args.get(3) {
                Some(Value::Object(o)) => Some(*o),
                _ => None,
            };
            let before = self.movie.immediate.len();
            let Some(child) = self.movie.attach(vm, object, &linkage, &name, depth, init)? else {
                return Ok(Value::Undefined);
            };
            let queued: Vec<crate::apt_movie::Pending> = self.movie.immediate.drain(before.min(self.movie.immediate.len())..).collect();
            let (mut ctors, rest): (Vec<_>, Vec<_>) = queued.into_iter().partition(|p| p.event == crate::apt_movie::CLASS_CONSTRUCTOR);
            self.movie.immediate.extend(rest);
            ctors.sort_by_key(|p| p.object == child);
            let ctors: Vec<(usize, usize)> = ctors
                .iter()
                .filter_map(|p| Some((p.object, *self.movie.classes.get(&self.movie.instances.get(&p.object)?.character)?)))
                .collect();
            for (clip, class) in ctors {
                vm.call_function(class, clip, vec![], self)?;
            }
            return Ok(Value::Object(child));
        }
        if self.first {
            let native = match vm.objects.get(object).map(|o| &o.kind) {
                Some(ObjectKind::Native(name)) => name.clone(),
                _ => "global".to_owned(),
            };
            if let Some(value) = self.first_call(vm, &native, method, &args)? {
                return Ok(value);
            }
        }
        let native = match vm.objects.get(object).map(|o| &o.kind) {
            Some(ObjectKind::Native(name)) => name.as_str(),
            _ => "global",
        };
        let row = |i: usize| self.state.objectives.get(args.get(i).map_or(0.0, |v| v.number()) as usize).cloned().unwrap_or_default();
        let s = &self.state;
        match (native, method) {
            ("Math", "floor") => Ok(Value::Number(args.first().ok_or("Math.floor argument")?.number().floor())),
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
            ("HUDComponents", "Timer_GetData") => array(vm, [Value::Text(s.timer_text.clone()), Value::Number(s.timer_flag as f64)]),
            ("HUDComponents", "DistanceMeter_GetData") => {
                let text = &self.movie.text_assets;
                let float = |x: f64, d: usize| crate::fe_language::NumberFormat::current().float(x, d);
                let shown = skate_core::career_stats::distance_text(s.distance.metres as f64, s.distance.imperial, &float,
                    &text.localize("ID_COMMON_METRIC_DISTANCE"), &text.localize("ID_COMMON_METRIC_NEW_FEET"));
                array(vm, [Value::Text(shown), Value::Number(s.distance.flag as f64)])
            }
            // hudabd (b882 §5, 82662E08..826632D8): the list entries' scoring_trick labels then their counts.
            ("HUDComponents", "ABD_GetNumTricksInList") => Ok(Value::Number(s.abd.entries.len() as f64)),
            ("HUDComponents", "ABD_GetTrickHalNames") => array(vm, s.abd.entries.iter().map(|(l, _)| Value::Text(l.clone()))
                .chain(s.abd.entries.iter().map(|(_, n)| Value::Number(*n as f64))).collect::<Vec<_>>()),
            // The S.K.A.T.E set / copy slots (+0x528 / +0x72C): empty outside S.K.A.T.E.
            ("HUDComponents", "ABD_GetTrickSetData") | ("HUDComponents", "ABD_GetTricCopyData") =>
                array(vm, [Value::Text(String::new()), Value::Text(String::new()), Value::Number(0.0)]),
            // Its source object (component data +8) is not read: false, the answer without one.
            ("HUDComponents", "ABD_GetMoveToUpperPosition") => Ok(Value::Bool(false)),
            ("HUDComponents", "DPO_IsUsingTwoDPOs") => Ok(Value::Bool(s.two_dpos)),
            // hudcountdown's ShowCountdown: "#3" / "#2" / "#1" pick the number frame, anything else GO (8265D910 "#%d").
            ("HUDComponents", "Countdown_GetCountdownTime") => Ok(Value::Text(format!("#{}", s.countdown))),
            // Skate 2 only; false would silence the count.
            ("HUDComponents", "Countdown_ChallengeHasAudio") => Ok(Value::Bool(true)),
            // The stadium voice set (FE_SOUND_CHALLENGE_STAD_*) is for contests in a stadium; races use COUNT_*.
            ("HUDComponents", "Countdown_IsInStadium") => Ok(Value::Bool(false)),
            // leaderboardhud SetupScreen: [players, top team players, layout, -, is teams, online mission, show players].
            ("HUDComponents", "Leaderboard_GetSetupDataBlock") => {
                let l = &s.leaderboard;
                let top = l.teams.as_ref().map_or(0, |t| t.top.len());
                array(vm, [Value::Number(l.rows.len() as f64), Value::Number(top as f64), Value::Number(l.layout as f64), Value::Text(l.variant.clone()),
                    Value::Bool(l.teams.is_some()), Value::Bool(false), Value::Bool(true)])
            }
            ("HUDComponents", "Leaderboard_GetLeaderboardNameBlock") => {
                let text = &self.movie.text_assets;
                let mut names: Vec<Value> = s.leaderboard.rows.iter().map(|r| Value::Text(text.localize(&r.name))).collect();
                // N + 2: the team names (a text id shows cut by string.sub(text, 2), research b1080 / b1093).
                if let Some(t) = &s.leaderboard.teams {
                    names.extend(t.names.iter().map(|n| Value::Text(if n.starts_with('#') { text.localize(n) } else {
                        skate_core::challenges::teams::cut(&text.localize(n)).to_owned() })));
                }
                array(vm, names)
            }
            // RefreshAll: per row (playerStructItems 8) rank, score, score text, highlight, turn, team, row slot (the
            // `player_<n>` clip: the row's place in rank order, tied ranks by row id, one clip each), sort id.
            // The score text by layout (8265DFD8): a float score is a distance (`%.1f` into ID_COMMON_DISTANCE, 8265DF38).
            // Skate 2's movie reads 5 items per row (its `structItems`) and picks the row's clip by rank - 1, so there
            // the rank is the row's own place.
            ("HUDComponents", "Leaderboard_GetLeaderboardDataBlock") => {
                let row_items = class_number(vm, "leaderboardhud", "structItems").map(|n| n as usize);
                let text = &self.movie.text_assets;
                let float = |x: f64, d: usize| crate::fe_language::NumberFormat::current().float(x, d);
                let teams = s.leaderboard.teams.as_ref();
                let mut items: Vec<Value> = s.leaderboard.rows.iter().flat_map(|r| {
                    // With teams each team fills its own slots: team 0 from 0, team 1 from numTop (b1093 §1.1).
                    let team = teams.map(|t| t.team(r.id));
                    let mut slot = s.leaderboard.rows.iter().filter(|o| team == teams.map(|t| t.team(o.id)) && (o.rank, o.id) < (r.rank, r.id)).count();
                    if team == Some(1) {
                        slot += teams.map_or(0, |t| t.top.len());
                    }
                    let slot = slot.min(7);
                    let score_text = if s.leaderboard.layout == LEADERBOARD_RANK_NAME_FLOATSCORE {
                        skate_core::career_stats::distance_text(r.score_text.trim().parse().unwrap_or(0.0), self.imperial, &float,
                            &text.localize("ID_COMMON_METRIC_DISTANCE"), &text.localize("ID_COMMON_METRIC_NEW_FEET"))
                    } else {
                        r.score_text.clone()
                    };
                    let rank = if row_items.is_some() { slot as f64 + 1.0 } else { r.rank as f64 };
                    let mut row = vec![Value::Number(rank), Value::Number(r.score as f64), Value::Text(score_text),
                        Value::Bool(r.highlight), Value::Number(0.0), Value::Number(team.map_or(0, |t| t + 1) as f64), Value::Number(slot as f64),
                        Value::Number(r.id as f64)];
                    row.truncate(row_items.unwrap_or(row.len()));
                    row
                }).collect();
                // The two team rows (teamStructItems 3): score text (float with layout Floatscore), rank, highlight.
                if let Some(t) = teams {
                    for k in 0..2 {
                        let score = if s.leaderboard.layout == LEADERBOARD_RANK_NAME_FLOATSCORE { format!("{:.1}", t.scores[k]) } else { crate::fe_language::NumberFormat::current().int(t.scores[k] as i64) };
                        items.extend([Value::Text(score), Value::Number(t.ranks[k] as f64), Value::Bool(t.highlight[k])]);
                    }
                }
                array(vm, items)
            }
            // Skate 2 asks for the setup block's items one by one.
            ("HUDComponents", "Leaderboard_GetNumPlayers") => Ok(Value::Number(s.leaderboard_players() as f64)),
            ("HUDComponents", "Leaderboard_GetLayoutType") => Ok(Value::Number(s.leaderboard.layout as f64)),
            ("HUDComponents", "Leaderboard_GetLeaderboardVariantName") => Ok(Value::Text(s.leaderboard.variant.clone())),
            ("Mission", "GetIsOnlineMission") => Ok(Value::Bool(false)),
            // Skate 2's "no icon" name: the running challenge's icon is not in the HUD state.
            ("Game", "GetActiveChallengeIconName") => Ok(Value::Text("nochallenge".into())),
            ("Game", m) if m.starts_with("ImageRenderer_") => Ok(self.image_slots.call("Game", m, &args).unwrap_or(Value::Undefined)),
            ("HUDComponents", "GetTutorialHalText") => Ok(Value::Text(self.movie.text_assets.localize(&s.callout.text))),
            // [count, gesture, button, connector, ...] (82661238).
            ("HUDComponents", "GetTutorialGesturesButtons") => {
                let g = &s.callout.gestures;
                let items: Vec<Value> = std::iter::once(Value::Number(g.len() as f64)).chain(g.iter().flatten().map(|t| Value::Text(t.clone()))).collect();
                array(vm, items)
            }
            ("HUDComponents", "PlayerStance_IsRegular") => Ok(Value::Bool(s.callout.regular)),
            ("Tricks", "IsStanceTrickGesturesFlipped") => Ok(Value::Bool(s.callout.gestures_flipped)),
            ("Mission", "GetTitle") => Ok(Value::Text(self.movie.text_assets.localize(&s.leaderboard.title))),
            // Voice chat status per row: only read in online missions.
            ("FELeaderboard", "GetVoipStatus") => {
                let n = s.leaderboard.rows.len();
                array(vm, (0..n).map(|_| Value::Number(0.0)))
            }
            ("HUDComponents", "DPO_GetParams") => {
                let slots = if s.two_dpos { &s.dpo[..] } else { &s.dpo[..1] };
                let text = &self.movie.text_assets;
                let items: Vec<Value> = slots
                    .iter()
                    .flat_map(|d| {
                        let (numerator, denominator) = dpo_texts(d, |id| text.localize(id));
                        [Value::Text(numerator), Value::Text(denominator), Value::Text(d.title.clone()),
                            Value::Number(d.icon as f64), Value::Number(d.highlight as f64)]
                    })
                    .collect();
                array(vm, items)
            }
            ("HUDComponents", "Objective_GetMaxNumObjectives") => Ok(Value::Number(4.0)),
            ("HUDComponents", "Objective_GetNumObjectives") => Ok(Value::Number(s.objectives.len().min(4) as f64)),
            ("HUDComponents", "Objective_GetObjectiveState") => Ok(Value::Number(row(0).state as f64)),
            ("HUDComponents", "Objective_GetObjectiveType") => Ok(Value::Number(row(0).kind as f64)),
            ("HUDComponents", "Objective_GetObjectiveTitle") => {
                let r = row(0);
                Ok(Value::Text(match r.title_arg {
                    Some(arg) => {
                        let format = crate::fe_language::NumberFormat::current();
                        let typed = |kind: &str, a: &str| crate::fe_language::retail_typed(&format, kind, a);
                        format!("#{}", crate::fe_language::format_typed(&format, &self.movie.text_assets.localize(&r.title), &arg.split('|').map(str::to_owned).collect::<Vec<_>>(), typed))
                    }
                    None => r.title,
                }))
            }
            ("HUDComponents", "Objective_GetObjectiveValue") => Ok(Value::Text(row(0).value)),
            // Own the spot sets up its objective HUD without the activity line (b844: 3-argument SetupObjectiveHUDData);
            // a tutorial shows its title there and no activity type (PS3 recording).
            ("HUDComponents", "Objective_GetActivityTitle") => Ok(Value::Text(s.activity_title.clone().unwrap_or_default())),
            ("HUDComponents", "Objective_GetActivityType") => Ok(Value::Text(String::new())),
            ("HUDComponents", "Objective_GetActivityNameVisibility") => Ok(Value::Bool(s.activity_title.is_some())),
            ("HUDComponents", "Objective_GetActivityTypeVisibility") => Ok(Value::Bool(false)),
            // Skate 2 only: the usual panel place, no variant line ("#" is the movie's own test for none).
            ("HUDComponents", "Objective_IsModifiedPosition") => Ok(Value::Bool(false)),
            ("HUDComponents", "Objective_GetCurrAndReqOPOVisibility") => Ok(Value::Bool(false)),
            ("HUDComponents", "Objective_GetVariantName") => Ok(Value::Text("#".into())),
            ("FELanguage", "GetLanguage") => Ok(Value::Text(crate::language::name().into())),
            ("FELanguage", "GetLocalizedFormatString" | "GetLocalizedFormatStringCustom") => {
                let id = args.first().map(|v| v.text()).unwrap_or_default();
                Ok(Value::Text(self.movie.text_assets.localize(&id)))
            }
            ("Mission", "IsInSkateParkTutorial") => Ok(Value::Bool(false)),
            // The killed it banner's camera shake switch; the shake is not ported (doc 42 open questions).
            ("Mission", "SetKilledItShakeActivation") => {
                self.shake = args.first().is_some_and(|v| v.truth());
                Ok(Value::Undefined)
            }
            ("Audio", "PlaySound") => {
                if let Some(Value::Text(name)) = args.first() {
                    self.sounds.push(name.clone());
                }
                Ok(Value::Undefined)
            }
            ("Render", "SetEffect") => Ok(Value::Undefined),
            ("ScreenManager", "OnLoaded") => {
                if let Some(Value::Object(controller)) = args.get(1) {
                    self.controller = Some(*controller);
                }
                Ok(Value::Undefined)
            }
            ("ScreenManager", _) => Ok(Value::Undefined),
            _ => Err(format!("Unimplemented challenge HUD binding {native}.{method}")),
        }
    }
}

impl Bindings {
    /// What the first Skate's goal and clock movies ask for.
    fn first_call(&self, vm: &mut Vm, native: &str, method: &str, args: &[Value]) -> Result<Option<Value>, String> {
        let s = &self.state;
        let text = &self.movie.text_assets;
        let row = s.objectives.get(args.first().map_or(0.0, Value::number).max(0.0) as usize);
        Ok(Some(match (native, method) {
            (FIRST_SCREEN, "createEmptyMovieClip") => Value::Object(self.movie.root),
            ("Mission", "GetObjectiveCount") => Value::Number(s.objectives.len() as f64),
            ("Mission", "GetObjectiveStatus") => Value::Number(f64::from(row.is_some_and(|r| r.state == 1))),
            ("Mission", "GetObjectiveType") => Value::Number(row.map_or(0.0, |r| r.kind as f64)),
            ("Mission", "GetObjectiveResult") => Value::Text(row.map(|r| r.value.clone()).unwrap_or_default()),
            ("Mission", "GetObjectiveTitle") => Value::Text(row.map(|r| self.row_title(r)).unwrap_or_default()),
            ("Mission", "GetTitle") => Value::Text(text.localize(s.activity_title.as_deref().unwrap_or_default())),
            ("Mission", "GetIconString") => Value::Text(s.film_icon.clone()),
            ("Mission", "GetCurrentScore" | "GetChallengeType") => Value::Number(0.0),
            // [the text, the whole seconds left].
            ("Mission", "GetTimerHUDText") => {
                let seconds = s.timer_text.split(':').fold(0.0, |n, part| n * 60.0 + part.trim().parse().unwrap_or(0.0));
                // Under a minute it writes `:30` (8243B5A0, text 0B896F95).
                let shown = if s.timer_text.contains(':') { s.timer_text.clone() } else { format!(":{}", s.timer_text) };
                array(vm, [Value::Text(shown), Value::Number(seconds)])?
            }
            // 8243B818: [the whole metres or feet, the metres, their share of the limit].
            ("Mission", "GetDistanceHUDText") => {
                let d = &s.distance;
                let (value, unit) = if d.imperial { (d.metres * 3.0, "ID_COMMON_METRIC_NEW_FEET") } else { (d.metres, "ID_COMMON_METRIC_DISTANCE") };
                let share = if d.limit > 0.0 { d.metres / d.limit } else { 0.0 };
                let shown = format!("{} {}", value as i32, text.localize(unit));
                array(vm, [Value::Text(shown), Value::Number(f64::from(d.metres as i32)), Value::Number(f64::from(share))])?
            }
            ("FilmMission", "GetTotalNumberFilmMissions") => Value::Number(s.film_pick.map_or(0.0, |p| p.total as f64)),
            ("FilmMission", "GetSelectedFilmIndex") => Value::Number(s.film_pick.map_or(0.0, |p| p.index as f64)),
            ("FilmMission", "GetPointRequirement") => Value::Number(0.0),
            // (text id, count, values...).
            ("FELanguage", "GetLocalizedFormatString") if args.len() > 2 => {
                let format = crate::fe_language::NumberFormat::current();
                let values: Vec<_> = args[2..].iter().map(|v| crate::fe_language::Arg::Number(v.number())).collect();
                Value::Text(crate::fe_language::format_string(&format, &text.localize(&args[0].text()), &values))
            }
            ("global" | FIRST_SCREEN | "ScreenManager", _) => Value::Undefined,
            // The class asks for the goal movie it is already on.
            (_, "loadMovie") => Value::Undefined,
            ("Audio", m) if m != "PlaySound" => Value::Undefined,
            _ => return Ok(None),
        }))
    }

    fn row_title(&self, r: &ObjectiveRow) -> String {
        let text = self.movie.text_assets.localize(&r.title);
        let Some(arg) = &r.title_arg else { return text };
        let format = crate::fe_language::NumberFormat::current();
        let typed = |kind: &str, a: &str| crate::fe_language::retail_typed(&format, kind, a);
        crate::fe_language::format_typed(&format, &text, &arg.split('|').map(str::to_owned).collect::<Vec<_>>(), &typed)
    }
}

/// The screen the first Skate's goal class is made on; its clip is the goal movie itself.
const FIRST_SCREEN: &str = "FirstScreen";

/// One component movie.
pub struct Runtime {
    pub vm: Vm,
    pub bindings: Bindings,
    pub component: Component,
    controller: usize,
    shown: bool,
    read: String,
    /// The timer showed a low time (under 10 s) at its last refresh.
    low: bool,
    /// The callout state count already sent to hudtutorial.
    callout_sent: u32,
    /// The timer's refresh cadence.
    timer_ticks: TimerTicks,
    /// The movie is Skate 2's, where its script differs from Skate 3's.
    skate2: bool,
    /// What the first Skate's goal list was last set up with.
    first_setup: String,
}

/// `_global` values one HUD movie writes and another reads. Retail runs every HUD movie on one `_global`; ours each run
/// on their own VM, so these are copied from the writer to the others after each update. The DPO moves up by the
/// leaderboard's height (doc 42, "The leaderboard").
pub(crate) const SHARED_GLOBALS: &[(Component, &str)] = &[(Component::Leaderboard, "LeaderboardHUD_Height")];

impl Runtime {
    /// A plain `_global` value (objects belong to this VM and are never shared).
    pub fn shared_global(&self, key: &str) -> Option<Value> {
        self.vm.objects.get(self.vm.global)?.fields.get(key).filter(|v| !matches!(v, Value::Object(_))).cloned()
    }

    pub fn set_shared_global(&mut self, key: &str, value: Value) {
        let global = self.vm.global;
        // Compared before the mutable access, which marks the objects changed for the collector.
        if self.vm.objects.get(global).is_some_and(|o| o.fields.get(key) != Some(&value)) {
            self.vm.objects[global].fields.insert(key.to_owned(), value);
        }
    }

    /// `sounds`: the `fe` record names, registered as `FE_SOUND_<NAME>` like the front end's RegisterAudioEnum.
    #[cfg(test)]
    pub fn load(component: Component, json: &serde_json::Value, sounds: &[String]) -> Result<Self, String> {
        Self::load_linked(component, json, sounds, &crate::hud_imports::HudLibraries::default())
    }

    /// As `load`, with the movie's imports linked from `libraries` (hudtutorial's gesture / button items).
    pub fn load_linked(component: Component, json: &serde_json::Value, sounds: &[String], libraries: &crate::hud_imports::HudLibraries) -> Result<Self, String> {
        let mut vm = Vm::new();
        for name in ["MovieClip", "FELanguage", "HUDComponents", "Math", "Audio", "Mission", "ScreenManager", "Render", "FELeaderboard", "Tricks"] {
            let object = vm.object(ObjectKind::Native(name.into()));
            let prototype = vm.object(ObjectKind::Plain);
            vm.set(object, "prototype", Value::Object(prototype))?;
            vm.set(vm.global, name, Value::Object(object))?;
        }
        let Value::Object(manager) = vm.get(vm.global, "ScreenManager") else {
            return Err("ScreenManager".into());
        };
        for (name, colour) in crate::hud_central::SCREEN_MANAGER_COLOURS {
            vm.set(manager, name, Value::Number(colour))?;
        }
        let first = component.first_file().is_some_and(|(file, _)| json["file"] == file);
        if first {
            let hooks = vm.object(ObjectKind::Plain);
            vm.set(vm.global, "HUDHooks", Value::Object(hooks))?;
            let films = vm.object(ObjectKind::Native("FilmMission".into()));
            vm.set(vm.global, "FilmMission", Value::Object(films))?;
        }
        for name in sounds {
            vm.set(vm.global, format!("FE_SOUND_{}", name.to_ascii_uppercase()), Value::Text(name.clone()))?;
        }
        vm.set(vm.global, "Screen_EdgeOffset", Value::Number(0.0))?;
        // Only Skate 2's DPO calls it (its icon).
        if component == Component::Dpo {
            let object = vm.object(ObjectKind::Native("Game".into()));
            vm.set(vm.global, "Game", Value::Object(object))?;
        }
        // Linked library classes register through Object.registerClass (gesture_item: "Gesture Item").
        if !libraries.is_empty() {
            let object = vm.object(ObjectKind::Native("Object".into()));
            let prototype = vm.object(ObjectKind::Plain);
            vm.set(object, "prototype", Value::Object(prototype))?;
            vm.set(vm.global, "Object", Value::Object(object))?;
        }
        let mut bindings = Bindings {
            movie: libraries.link(&format!("hud/{}", component.file()), json)?,
            state: ChallengeHudState::default(),
            sounds: Vec::new(),
            controller: None,
            shake: false,
            imperial: false,
            random: 0x9e3779b9,
            image_slots: Default::default(),
            classes: BTreeMap::new(),
            first,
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
        // registerClass binds by linkage name: every clip of that character gets the class (as the menu stage does).
        let movie = &bindings.movie;
        let classes: BTreeMap<i32, usize> = movie.linkage.iter().map(|(name, character)| (*character, name))
            .chain(movie.class_links.iter().map(|(character, name)| (*character, name)))
            .filter_map(|(character, name)| Some((character, *bindings.classes.get(name)?)))
            .collect();
        bindings.movie.classes.extend(classes);
        vm.begin_update();
        bindings.movie.initialize(&mut vm)?;
        let mut runtime = Self { vm, bindings, component, controller: usize::MAX, shown: false, read: String::new(), low: false, callout_sent: 0,
            timer_ticks: TimerTicks::default(), skate2: false, first_setup: String::new() };
        runtime.drain()?;
        if first && json["controller"].is_object() {
            runtime.make_first_controller(&json["controller"])?;
        }
        runtime.controller = match (runtime.bindings.controller, runtime.vm.get(runtime.bindings.movie.root, "screen")) {
            (Some(c), _) | (None, Value::Object(c)) => c,
            _ => return Err(format!("{component:?} HUD controller was not constructed")),
        };
        runtime.skate2 = runtime.is_skate2();
        Ok(runtime)
    }

    /// The first Skate keeps the goal movie's class in a movie that loads it: its class, made on our screen object.
    fn make_first_controller(&mut self, json: &serde_json::Value) -> Result<(), String> {
        let class = Movie::load(json)?;
        let controls = || class.characters.values().flat_map(|c| &c.frames).flat_map(|f| &f.controls);
        let screen = self.vm.object(ObjectKind::Native(FIRST_SCREEN.into()));
        for kind in ["do_init_action", "do_action"] {
            for control in controls().filter(|c| c.type_name == kind) {
                let code = class.actions.get(&control.actions_offset.to_string()).ok_or("Missing goal HUD class")?;
                self.vm.run_on(screen, code, &mut self.bindings)?;
            }
        }
        let Value::Object(controller) = self.vm.get(screen, "screen") else { return Err("goal HUD class".into()) };
        self.vm.set(screen, "owner", Value::Object(controller))?;
        self.vm.set(self.vm.global, "FirstScreenKeep", Value::Object(screen))?;
        let root = self.bindings.movie.root;
        self.vm.call_method(screen, "OnComponentLoaded", vec![Value::Object(root)], &mut self.bindings)?;
        self.bindings.controller = Some(controller);
        self.drain()
    }

    fn first_method(&mut self, name: &str, args: Vec<Value>) -> Result<(), String> {
        self.vm.begin_update();
        self.vm.call_method(self.controller, name, args, &mut self.bindings)?;
        self.drain()
    }

    /// The calls its film overlay makes (`hud_film_challenge_overlay` SetState 1, 2 and 0).
    fn sync_first(&mut self, state: &ChallengeHudState, shown: bool, changed: bool) -> Result<(), String> {
        if self.component == Component::Timer {
            // The same movie shows a follow mission's distance (`hud_followme_challenge_overlay` SetState 1).
            let distance = state.is_shown(Component::DistanceMeter);
            let shown = shown || distance;
            if shown != self.shown {
                self.shown = shown;
                self.first_method("Show", vec![Value::Bool(shown), Value::Bool(distance)])?;
            }
            return Ok(());
        }
        if shown && (!self.shown || changed) {
            let setup = format!("{:?}|{:?}|{:?}", state.film_pick, state.activity_title, state.objectives.iter().map(|o| &o.title).collect::<Vec<_>>());
            let other = std::mem::replace(&mut self.first_setup, setup.clone()) != setup;
            if other || !self.shown {
                self.first_method("Setup", vec![Value::Text("film".into())])?;
                self.first_method("UpdateObjectives", vec![])?;
            }
            if !self.shown {
                self.first_method("Play", vec![Value::Text("introCycle".into())])?;
            }
            self.first_method("UpdateObjectiveResults", vec![Value::Bool(false)])?;
        } else if !shown && self.shown {
            self.first_method("Play", vec![Value::Text("outroCycle".into())])?;
        }
        self.shown = shown;
        Ok(())
    }

    /// Told by a static or method only Skate 2's class has.
    fn is_skate2(&self) -> bool {
        let method = |name: &str| matches!(self.vm.get(self.controller, name), Value::Object(_));
        match self.component {
            Component::Dpo => class_number(&self.vm, "dpo", "kLAST_HIGH").is_some(),
            Component::Leaderboard => class_number(&self.vm, "leaderboardhud", "structItems").is_some(),
            Component::Objective => class_number(&self.vm, "hudobjective2", "ModifiedOffset").is_some(),
            Component::OwnedIt | Component::KilledIt => method("UpdateInput"),
            Component::Tutorial => method("ShowAnimatedOllie"),
            _ => false,
        }
    }

    /// The states that show and hide the movie. Skate 2's banners have an intro and outro per screen corner; which
    /// corner its game picks is not read, so both use the top left.
    fn show_hide_states(&self) -> (f64, f64) {
        match self.component {
            Component::OwnedIt if self.skate2 => (6.0, 7.0),
            Component::KilledIt if self.skate2 => (1.0, 5.0),
            _ => (1.0, 2.0),
        }
    }

    fn drain(&mut self) -> Result<(), String> {
        let mut calls = 0;
        while let Some(crate::apt_movie::Pending { object, offset, event }) = self.bindings.movie.next_action() {
            calls += 1;
            if calls > 4096 {
                return Err(format!("{:?} HUD frame action limit", self.component));
            }
            if event == crate::apt_movie::CLASS_CONSTRUCTOR {
                let movie = &self.bindings.movie;
                if let Some(class) = movie.instances.get(&object).and_then(|i| movie.classes.get(&i.character)).copied() {
                    self.vm.call_function(class, object, vec![], &mut self.bindings)?;
                }
                continue;
            }
            let code = self.bindings.movie.actions.get(&offset.to_string()).ok_or("Missing challenge HUD action block")?.clone();
            self.vm.run_on(object, &code, &mut self.bindings)?;
        }
        Ok(())
    }

    fn set_state(&mut self, state: f64) -> Result<(), String> {
        self.vm.begin_update();
        self.vm.call_method(self.controller, "SetState", vec![Value::Number(state)], &mut self.bindings)?;
        self.drain()
    }

    /// Bring the movie to `state`: showing it plays its intro (SetState 1) then fills it, hiding plays its outro
    /// (SetState 2 for the components; the banners hide on any state but 1), and a change of what it reads while
    /// shown sends its refresh state. b844 section 4: the C++ caller is not decoded, this order is the movies' own.
    pub fn sync(&mut self, state: &ChallengeHudState) -> Result<(), String> {
        let shown = state.is_shown(self.component);
        // A shown timer keeps the text it read last until its next 5th tick.
        if self.component == Component::Timer && shown && self.shown && !self.timer_ticks.take() {
            let mut held = state.clone();
            held.timer_text = std::mem::take(&mut self.bindings.state.timer_text);
            held.timer_flag = self.bindings.state.timer_flag;
            self.bindings.state = held;
            return Ok(());
        }
        let mut read = state.reads(self.component);
        if self.skate2 && self.component == Component::Dpo {
            read += &format!("|{}", state.leaderboard_players());
        }
        let changed = read != self.read;
        // Skate 2's refresh leaves a completed row's box alone: states 4 to 7 check off rows 0 to 3.
        let completed: Vec<usize> = if self.skate2 && self.component == Component::Objective && shown {
            let before = if self.shown { &self.bindings.state.objectives[..] } else { &[] };
            state.objectives.iter().take(4).enumerate()
                .filter(|(i, r)| r.state == 1 && before.get(*i).is_none_or(|b| b.state != 1 || b.title != r.title))
                .map(|(i, _)| i).collect()
        } else {
            Vec::new()
        };
        self.bindings.state = state.clone();
        self.read = read;
        if self.bindings.first {
            return self.sync_first(state, shown, changed);
        }
        // hudcountdown has its own states: 2 = ShowCountdown (one per new second, the number and its sound), 1 =
        // HideCountdown (the movie's SetState, read from the disc movie 2026-11-08).
        // leaderboardhud: 3 = SetupScreen then 1 = Show(true) to show, 4 = RefreshAll on a change, 2 = Show(false).
        if self.component == Component::Leaderboard {
            if shown && !self.shown {
                self.shown = true;
                self.set_state(3.0)?;
                self.set_state(1.0)?;
                self.set_state(4.0)?;
            } else if shown && changed {
                self.set_state(4.0)?;
            } else if !shown && self.shown {
                self.shown = false;
                self.set_state(2.0)?;
            }
            return Ok(());
        }
        // hudabd: 1 = Show(true) + UpdateAll, 4 = UpdateList when the list's dirty flag +0x930 is set (826675E0),
        // 2 = Show(false).
        if self.component == Component::Abd {
            if shown && !self.shown {
                self.shown = true;
                self.set_state(1.0)?;
            } else if shown && changed {
                self.set_state(4.0)?;
            } else if !shown && self.shown {
                self.shown = false;
                self.set_state(2.0)?;
            }
            return Ok(());
        }
        // hudthrowmes: every letter sent since the last sync, its state then its sound (826692F8).
        if self.component == Component::ThrowDown {
            let new = state.throwdown.sent.wrapping_sub(self.callout_sent) as usize;
            self.callout_sent = state.throwdown.sent;
            let letters = &state.throwdown.letters;
            for (s, sound) in letters[letters.len().saturating_sub(new)..].to_vec() {
                self.shown = true;
                self.set_state(s as f64)?;
                if !sound.is_empty() {
                    self.bindings.sounds.push(sound);
                }
            }
            return Ok(());
        }
        // hudtutorial: the states the callout component sent since the last sync, in order.
        if self.component == Component::Tutorial {
            let new = state.callout.sent.wrapping_sub(self.callout_sent) as usize;
            self.callout_sent = state.callout.sent;
            let states = &state.callout.states;
            for s in states[states.len().saturating_sub(new)..].to_vec() {
                use skate_core::challenges::callout as c;
                match s {
                    c::STATE_HIDE | c::STATE_HIDE_TEXT => self.shown = false,
                    c::STATE_SHOW | c::STATE_GESTURES | c::STATE_TEXT | c::STATE_TEXT_FIRST => self.shown = true,
                    _ => {}
                }
                // Skate 2's 12 and up show the animated trick demos; its text and hide are 11 and -20.
                let sent = match s {
                    c::STATE_TEXT_FIRST if self.skate2 => vec![c::STATE_SHOW, c::STATE_TEXT],
                    c::STATE_HIDE_TEXT if self.skate2 => vec![-1, c::STATE_HIDE],
                    s => vec![s],
                };
                for s in sent {
                    self.set_state(s as f64)?;
                }
            }
            return Ok(());
        }
        if self.component == Component::Countdown {
            if shown && (!self.shown || changed) {
                self.shown = true;
                self.set_state(2.0)?;
            } else if !shown && self.shown {
                self.shown = false;
                self.set_state(1.0)?;
            }
            return Ok(());
        }
        let (show, hide) = self.show_hide_states();
        if shown && !self.shown {
            self.shown = true;
            if self.component == Component::Objective {
                self.set_state(100.0)?;
            }
            self.set_state(show)?;
            if let Some(refresh) = self.component.refresh_state() {
                self.set_state(refresh)?;
            }
        } else if !shown && self.shown {
            self.shown = false;
            self.set_state(hide)?;
        } else if shown && changed {
            if let Some(refresh) = self.component.refresh_state() {
                self.set_state(refresh)?;
            }
            // The timer under 10 s flashes on every new second (SetState 4) with the `timer_end` front-end sound
            // (event 0xAABBE111A2855FF0 = hash64("timer_end"), b848) and goes back to normal (5) when the time rises
            // above it again (82663940, b845).
            if self.component == Component::Timer {
                let low = state.timer_flag == 0;
                if low {
                    self.bindings.sounds.push(LOW_TIME_SOUND.into());
                    self.set_state(4.0)?;
                } else if self.low {
                    self.set_state(5.0)?;
                }
                self.low = low;
            }
        }
        for row in completed {
            self.set_state(4.0 + row as f64)?;
        }
        Ok(())
    }

    pub fn shown(&self) -> bool {
        self.shown
    }

    /// Game time for the timer's tick counter.
    pub fn advance_clock(&mut self, seconds: f32, refresh: f32) {
        self.timer_ticks.advance(seconds, refresh);
    }

    /// One frame of the movie's timelines.
    pub fn update(&mut self) -> Result<(), String> {
        self.vm.begin_update();
        let span = crate::living_world::timing::span(crate::living_world::timing::HUD_CH_ADVANCE);
        self.bindings.movie.advance(&mut self.vm)?;
        drop(span);
        let span = crate::living_world::timing::span(crate::living_world::timing::HUD_CH_DRAIN);
        self.drain()?;
        // The first Skate's clock reads its time in its own onEnterFrame.
        let root = self.bindings.movie.root;
        if let (true, Value::Object(handler)) = (self.bindings.first, self.vm.get(root, "onEnterFrame")) {
            self.vm.call_function(handler, root, vec![], &mut self.bindings)?;
            self.drain()?;
        }
        drop(span);
        let _span = crate::living_world::timing::span(crate::living_world::timing::HUD_CH_COLLECT);
        self.vm.collect(self.bindings.movie.instances.keys().copied())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_counter_row_ticks_only_on_a_rise_of_exactly_one() {
        let row = |title: &str, value: &str| ObjectiveRow { state: 3, kind: if value.is_empty() { CHECK_ROW } else { 0 }, title: title.into(), value: value.into(), title_arg: None };
        let mut last = Vec::new();
        assert_eq!(counter_ticks(&mut last, &[row("a", "#0/3"), row("b", "")]), 0, "new rows do not tick");
        assert_eq!(counter_ticks(&mut last, &[row("a", "#1/3"), row("b", "")]), 1);
        assert_eq!(counter_ticks(&mut last, &[row("a", "#1/3"), row("b", "")]), 0, "no change");
        assert_eq!(counter_ticks(&mut last, &[row("a", "#3/3"), row("b", "")]), 0, "a jump of 2");
        assert_eq!(counter_ticks(&mut last, &[row("a", "#2/3"), row("b", "")]), 0, "a drop");
        assert_eq!(counter_ticks(&mut last, &[row("c", "#3/3")]), 0, "another objective in that row");
        assert_eq!(counter_ticks(&mut last, &[row("c", "#4/3")]), 1, "no clamp");
    }

    /// b1058: a 1-Up letter is SetState(letters + 5) with retail's sound ids (826692F8): the local runner's
    /// 1up_1 / u / p_user, another runner's _challenger.
    #[test]
    fn one_up_letters_send_their_state_and_retail_sound() {
        let mut t = ThrowDownHud::default();
        t.one_up(1, true);
        t.one_up(3, false);
        t.one_up(4, true);
        assert_eq!(t.letters, [(6, "1up_1_user".to_owned()), (8, "1up_p_challenger".to_owned()), (9, String::new())]);
        assert_eq!(t.sent, 3);
        let key = skate_audio::frontend::key;
        assert_eq!([key("1up_1_user"), key("1up_u_user"), key("1up_p_user")], [0x24A364C3_CB9624A4, 0xDD7432C8_59708C04, 0x5ED3871D_BB725A63]);
        assert_eq!([key("1up_1_challenger"), key("1up_u_challenger"), key("1up_p_challenger")],
            [0xFEBF4922_806E8F25, 0x04096B22_A64002B7, 0x5F0AB143_29E6ED21]);
    }

    #[test]
    fn the_timer_rereads_every_fifth_tick_at_any_frame_rate() {
        for fps in [30.0f32, 60.0, 144.0] {
            let mut ticks = TimerTicks::default();
            assert!(ticks.take(), "the first update reads");
            let mut reads = 0;
            for _ in 0..(fps as usize) {
                ticks.advance(1.0 / fps, TIMER_REFRESH_SECONDS);
                reads += ticks.take() as u32;
            }
            assert_eq!(reads, 6, "{fps} fps: 6 refreshes a second, as 30 Hz / 5");
        }
    }

    #[test]
    fn dpo_values_become_the_movie_texts_through_the_language() {
        let language = |id: &str| match id {
            "ID_COMMON_NUMBER" => "{0:d}".to_string(),
            other => other.to_string(),
        };
        let position = DpoSlot { value: Some(DpoValue { format: 0, numerator: 3.0, denominator: 5.0 }), ..Default::default() };
        assert_eq!(dpo_texts(&position, language), ("3".to_string(), "5".to_string()));
        let killed = DpoSlot { value: Some(DpoValue { format: 2, numerator: 0.0, denominator: 65.0 }), ..Default::default() };
        assert_eq!(dpo_texts(&killed, language), (String::new(), "01:05.00".to_string()));
        let written = DpoSlot { numerator: "120".into(), denominator: "1000".into(), ..Default::default() };
        assert_eq!(dpo_texts(&written, language), ("120".to_string(), "1000".to_string()), "own the spot writes its texts");
    }

    #[test]
    fn showing_and_hiding_tracks_each_component() {
        let mut s = ChallengeHudState::default();
        s.show(Component::Dpo, true);
        s.show(Component::Dpo, true);
        s.show(Component::Timer, true);
        assert_eq!(s.shown, [Component::Dpo, Component::Timer]);
        s.show(Component::Dpo, false);
        assert!(!s.is_shown(Component::Dpo) && s.is_shown(Component::Timer));
    }

    #[test]
    fn each_component_reads_only_its_own_element() {
        let mut a = ChallengeHudState::default();
        let mut b = a.clone();
        b.timer_text = "0:09".into();
        assert_ne!(a.reads(Component::Timer), b.reads(Component::Timer));
        assert_eq!(a.reads(Component::Dpo), b.reads(Component::Dpo));
        a.dpo[0].numerator = "120".into();
        assert_ne!(a.reads(Component::Dpo), b.reads(Component::Dpo));
    }

    /// The installed movies (SKATE3_ASSET_ROOT=<install>/assets, or the hud export folder in SKATE_SCORING_HUD_ROOT)
    /// load, show, refresh and hide without a binding they do not answer.
    #[test]
    #[ignore = "requires the converted challenge HUD movies (SKATE_SCORING_HUD_ROOT=<private/hud>)"]
    fn the_retail_movies_run_through_a_run() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE_SCORING_HUD_ROOT").unwrap());
        let mut state = ChallengeHudState::default();
        for component in Component::ALL {
            let json: serde_json::Value =
                serde_json::from_slice(&std::fs::read(root.join("runtime").join(component.file())).unwrap()).unwrap();
            let mut hud = Runtime::load(component, &json, &["challenge_ots".to_owned(), "killedit_intro".to_owned()]).unwrap();
            state.show(component, true);
            state.timer_text = "0:10".into();
            state.dpo[0] = DpoSlot { numerator: "0".into(), denominator: "1000".into(), title: "ID_CHALLENGE_OBJECTIVE_BEAT_OWNSPOT".into(), highlight: 1, ..Default::default() };
            state.objectives = vec![ObjectiveRow { state: 3, kind: CHECK_ROW, title: "ID_CHALLENGE_OBJECTIVE_BEAT_OWNSPOT".into(), value: String::new(), title_arg: None }];
            hud.sync(&state).unwrap();
            for _ in 0..30 {
                hud.update().unwrap();
            }
            state.timer_text = "0:09".into();
            state.dpo[0].numerator = "450".into();
            hud.sync(&state).unwrap();
            for _ in 0..30 {
                hud.update().unwrap();
            }
            let texts: Vec<String> = hud.vm.objects.iter().filter_map(|o| match o.fields.get("text") {
                Some(Value::Text(t)) if !t.is_empty() => Some(t.clone()),
                _ => None,
            }).collect();
            eprintln!("CHALLENGE_HUD {component:?} texts {texts:?} sounds {:?}", hud.bindings.sounds);
            match component {
                Component::Timer => assert!(texts.iter().any(|t| t.contains("0:09")), "{texts:?}"),
                Component::Dpo => assert!(texts.iter().any(|t| t.contains("450")), "{texts:?}"),
                _ => {}
            }
            state.show(component, false);
            hud.sync(&state).unwrap();
            for _ in 0..30 {
                hud.update().unwrap();
            }
            assert!(!hud.shown());
        }
    }

    /// leaderboardhud with three race rows: shown, set up and refreshed without an unanswered binding, the ranks, names
    /// and times in its text fields.
    #[test]
    #[ignore = "requires the converted challenge HUD movies (SKATE_SCORING_HUD_ROOT=<private/hud>)"]
    fn the_leaderboard_shows_ranks_names_and_times() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE_SCORING_HUD_ROOT").unwrap());
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("runtime").join(Component::Leaderboard.file())).unwrap()).unwrap();
        let mut hud = Runtime::load(Component::Leaderboard, &json, &[]).unwrap();
        let mut state = ChallengeHudState::default();
        let row = |id: u32, rank: i32, score: f32, name: &str, highlight: bool| LeaderboardRow {
            id, rank, score, score_text: skate_core::challenges::dpo::time_text(score), name: name.into(), highlight };
        state.leaderboard = LeaderboardHud { layout: LEADERBOARD_RANK_NAME_TIME, title: String::new(), variant: LEADERBOARD_NO_VARIANT.into(), rows: vec![
            row(0, 2, 1.5, "#Player", true), row(1, 1, 0.0, "ID_COMMON_DANNY_WAY", false), row(2, 3, 4.25, "ID_COMMON_MIKE_CARROLL", false)], teams: None };
        state.show(Component::Leaderboard, true);
        hud.sync(&state).unwrap();
        for _ in 0..30 {
            hud.update().unwrap();
        }
        state.leaderboard.rows[0].score = 2.0;
        state.leaderboard.rows[0].score_text = "02.00".into();
        hud.sync(&state).unwrap();
        for _ in 0..10 {
            hud.update().unwrap();
        }
        let texts: Vec<String> = hud.vm.objects.iter().filter_map(|o| match o.fields.get("text") {
            Some(Value::Text(t)) if !t.is_empty() => Some(t.clone()),
            _ => None,
        }).collect();
        eprintln!("LEADERBOARD texts {texts:?}");
        let height = hud.shared_global("LeaderboardHUD_Height");
        eprintln!("LEADERBOARD height {height:?}");
        assert!(height.as_ref().is_some_and(|h| h.number() > 0.0), "the DPO moves up by this: {height:?}");
        assert!(!texts.iter().any(|t| t == "0" || t == LEADERBOARD_NO_VARIANT), "no variant line: {texts:?}");
        for want in ["Player", "02.00", "04.25"] {
            assert!(texts.iter().any(|t| t.contains(want)), "{want} in {texts:?}");
        }
        assert!(texts.iter().any(|t| t.contains('2')), "a rank in {texts:?}");
        state.show(Component::Leaderboard, false);
        hud.sync(&state).unwrap();
        assert!(!hud.shown());
    }

    /// hudtutorial: a gesture tip (-10 then 10) fills the text and the gesture row, a text tip (11) clears the row,
    /// and the hides (13, -20) leave it invisible.
    #[test]
    #[ignore = "requires the converted challenge HUD movies (SKATE_SCORING_HUD_ROOT=<private/hud>)"]
    fn the_tutorial_callout_shows_its_text_and_gestures() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE_SCORING_HUD_ROOT").unwrap());
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("runtime").join(Component::Tutorial.file())).unwrap()).unwrap();
        let libraries = crate::hud_imports::HudLibraries::load(&root.join("../menu-movies"), &[&json]);
        assert!(!libraries.is_empty(), "gesture_item / button_item2 from the menu movie set: {:?}", libraries.failures);
        let mut hud = Runtime::load_linked(Component::Tutorial, &json, &[], &libraries).unwrap();
        assert!(!libraries.imported_shapes(&hud.bindings.movie).is_empty(), "imported shapes for the gesture row");
        let mut all_shapes: crate::apt_scene::Shapes = serde_json::from_value(json["shapes"].clone()).unwrap();
        all_shapes.extend(libraries.imported_shapes(&hud.bindings.movie));
        let mut state = ChallengeHudState::default();
        let get = |hud: &Runtime, path: &[&str]| {
            let mut at = Value::Object(hud.vm.global);
            for key in path {
                at = match at {
                    Value::Object(o) => hud.vm.get(o, key),
                    _ => Value::Undefined,
                };
            }
            at
        };
        let screen = ["hudtutorial", "mScreen"];
        let label = ["hudtutorial", "mScreen", "mContainer", "mTextAnim", "mText", "label", "text"];
        let gesture = ["hudtutorial", "mScreen", "mContainer", "mGesturesAnim", "mGestures", "mcGestureItem0", "_visible"];
        let send = |hud: &mut Runtime, state: &mut ChallengeHudState, text: &str, gestures: Vec<[String; 3]>, states: &[i32]| {
            state.callout.text = text.into();
            state.callout.gestures = gestures;
            state.callout.regular = true;
            // The object SetState writes: the registered controller's mScreen (not a path through _global).
            // hudtutorial's code reads the class static `hudtutorial.mScreen` (constant 1 = hudtutorial).
            let vis = |hud: &Runtime| format!("{:?} units {}", get(hud, &["hudtutorial", "mScreen", "_visible"]),
                crate::apt_scene::draw(&hud.bindings.movie, &hud.vm, &all_shapes).map(|d| d.len()).unwrap_or(0));
            eprintln!("CALLOUT trace before {states:?}: mScreen visible {:?}", vis(hud));
            // One state per sync, to see which one changes the panel's visibility.
            for &one in states {
                state.callout.states = vec![one];
                state.callout.sent += 1;
                hud.sync(state).unwrap();
                eprintln!("CALLOUT trace after state {one}: mScreen visible {:?}", vis(hud));
            }
            let mut last = vis(hud);
            for n in 0..30 {
                hud.update().unwrap();
                let now = vis(hud);
                if now != last {
                    eprintln!("CALLOUT trace update {n}: mScreen visible {last:?} -> {now:?}");
                    last = now;
                }
            }
        };
        let kickflip = vec![["ollie_kickflip".to_string(), String::new(), String::new()]];
        // A text tip first on its own movie, for comparison (it draws in game).
        let mut text_hud = Runtime::load_linked(Component::Tutorial, &json, &[], &libraries).unwrap();
        send(&mut text_hud, &mut ChallengeHudState::default(), "#3 pushes", Vec::new(), &[-10, 12]);
        send(&mut hud, &mut state, "#Do a kickflip", kickflip, &[-10, 10]);
        eprintln!("CALLOUT gestures: label {:?} gesture0 visible {:?} shown {}", get(&hud, &label), get(&hud, &gesture), hud.shown());
        assert!(hud.shown());
        assert_eq!(get(&hud, &label).text(), "Do a kickflip");
        assert_eq!(get(&hud, &gesture), Value::Bool(true), "the kickflip gesture item shows");
        // It draws from the menu set's gesture_item textures (paths re-rooted at the HUD folder, files present).
        let mut shapes: crate::apt_scene::Shapes = serde_json::from_value(json["shapes"].clone()).unwrap();
        shapes.extend(libraries.imported_shapes(&hud.bindings.movie));
        let drawn: Vec<String> = crate::apt_scene::draw(&hud.bindings.movie, &hud.vm, &shapes).unwrap().into_iter().map(|d| d.texture).collect();
        let gestures: Vec<&String> = drawn.iter().filter(|t| t.contains("gesture_item")).collect();
        eprintln!("CALLOUT drawn {} units, gesture textures {gestures:?}", drawn.len());
        // Layout after the gesture state (the in-game gesture tip drew nothing: doc 42 "Tutorial callout").
        let base = ["hudtutorial", "mScreen"];
        for clip in [&[][..], &["mContainer"][..], &["mContainer", "mPanelAnim"][..], &["mContainer", "mPanelAnim", "mPanel"][..],
            &["mContainer", "mTextAnim"][..], &["mContainer", "mTextAnim", "mText"][..], &["mContainer", "mGesturesAnim"][..],
            &["mContainer", "mGesturesAnim", "mGestures"][..], &["mContainer", "mGesturesAnim", "mGestures", "mcGestureItem0"][..]] {
            let path: Vec<&str> = base.iter().chain(clip.iter()).copied().collect();
            let props: Vec<String> = ["_x", "_y", "_width", "_height", "_xscale", "_yscale", "_alpha", "_visible", "_currentframe"].iter()
                .map(|k| { let mut p = path.clone(); p.push(k); format!("{k}={:?}", get(&hud, &p)) }).collect();
            eprintln!("CALLOUT layout {}: {}", clip.join("."), props.join(" "));
        }
        assert!(!gestures.is_empty() && gestures.iter().all(|t| root.join(t.as_str()).is_file()), "gesture textures draw and exist");
        send(&mut hud, &mut state, "#Turn", Vec::new(), &[11]);
        eprintln!("CALLOUT text: label {:?} gesture0 visible {:?}", get(&hud, &label), get(&hud, &gesture));
        assert_eq!(get(&hud, &label).text(), "Turn");
        send(&mut hud, &mut state, "#", Vec::new(), &[13, -20]);
        eprintln!("CALLOUT hidden: screen visible {:?}", get(&hud, &[screen[0], screen[1], "_visible"]));
        assert!(!hud.shown());
    }

    /// hudcountdown: each new value shows its number frame ("#3" frame 0, "#2" 10, "#1" 20; GO on the language label)
    /// with its count sound.
    #[test]
    #[ignore = "requires the converted challenge HUD movies (SKATE_SCORING_HUD_ROOT=<private/hud>)"]
    fn the_countdown_shows_each_number_frame() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE_SCORING_HUD_ROOT").unwrap());
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("runtime").join(Component::Countdown.file())).unwrap()).unwrap();
        let sounds: Vec<String> = ["3", "2", "1", "go"].iter().map(|n| format!("challenge_count_{n}")).collect();
        let mut hud = Runtime::load(Component::Countdown, &json, &sounds).unwrap();
        let mut state = ChallengeHudState::default();
        state.show(Component::Countdown, true);
        let (mut frames, mut textures) = (Vec::new(), Vec::new());
        for n in [3, 2, 1, 0] {
            state.countdown = n;
            hud.sync(&state).unwrap();
            for _ in 0..6 {
                hud.update().unwrap();
            }
            let path = ["hudcountdown", "mScreen", "mcCountdownText", "mcNumber"];
            let mut at = Value::Object(hud.vm.global);
            for key in path {
                at = match at {
                    Value::Object(o) => hud.vm.get(o, key),
                    _ => Value::Undefined,
                };
            }
            let frame = match at {
                Value::Object(o) => hud.bindings.movie.instances.get(&o).map(|i| i.frame),
                _ => None,
            };
            eprintln!("COUNTDOWN {n}: mcNumber frame {frame:?} sounds {:?}", hud.bindings.sounds);
            // The drawn picture: one texture per number (the install's json and texture files must agree).
            let shapes: crate::apt_scene::Shapes = serde_json::from_value(json["shapes"].clone()).unwrap();
            let drawn: Vec<String> = crate::apt_scene::draw(&hud.bindings.movie, &hud.vm, &shapes).unwrap()
                .into_iter().filter(|d| !d.texture.is_empty()).map(|d| d.texture).collect();
            eprintln!("  DRAW {drawn:?}");
            textures.push(drawn);
            frames.push(frame);
        }
        assert_eq!(&frames[..3], &[Some(0), Some(10), Some(20)], "#3 / #2 / #1 frames");
        assert!(frames[3].is_some_and(|f| f >= 30), "GO on a language frame: {frames:?}");
        for (i, a) in textures.iter().enumerate() {
            assert!(!a.is_empty(), "value {i} draws nothing");
            assert!(textures[i + 1..].iter().all(|b| b != a), "3, 2, 1 and GO draw different pictures: {textures:?}");
        }
    }

    /// hudobjective2 draws a check row on its `normal` frame with the empty box for INACTIVE (2) as for ACTIVE (3), as
    /// the PS3 recording shows on the tutorial start pad (2026-11-16 11:33).
    #[test]
    #[ignore = "requires the converted challenge HUD movies (SKATE_SCORING_HUD_ROOT=<private/hud>)"]
    fn an_inactive_row_draws_its_box_like_an_active_one() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE_SCORING_HUD_ROOT").unwrap());
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("runtime").join(Component::Objective.file())).unwrap()).unwrap();
        let shapes: crate::apt_scene::Shapes = serde_json::from_value(json["shapes"].clone()).unwrap();
        let mut drawn = Vec::new();
        for row_state in [2, 3] {
            let mut hud = Runtime::load(Component::Objective, &json, &[]).unwrap();
            let mut state = ChallengeHudState::default();
            state.show(Component::Objective, true);
            // The game shows the panel before the run has rows (ShowHud comes before ActivateStartObjectives).
            hud.sync(&state).unwrap();
            hud.update().unwrap();
            state.objectives = ["ID_CHALLENGE_TUT_SCHOOL_03_OBJ_04", "ID_CHALLENGE_TUT_SCHOOL_01_OBJ_01"].iter()
                .map(|t| ObjectiveRow { state: row_state, kind: CHECK_ROW, title: (*t).into(), value: String::new(), title_arg: None }).collect();
            hud.sync(&state).unwrap();
            for _ in 0..60 {
                hud.update().unwrap();
            }
            let mut textures: Vec<String> = crate::apt_scene::draw(&hud.bindings.movie, &hud.vm, &shapes).unwrap()
                .into_iter().map(|d| d.texture).collect();
            textures.sort();
            // The empty box is texture 38 of the movie (shape 39 in the row clip's depth 8 sprite).
            let boxes = textures.iter().filter(|t| t.ends_with("_38.Texture.rgba")).count();
            assert_eq!(boxes, 2, "state {row_state}: one empty box per row: {textures:?}");
            drawn.push(textures);
        }
        assert_eq!(drawn[0], drawn[1], "inactive and active rows draw the same pieces");
    }

    /// Follow the leader's meter: the retail movie shows `DistanceMeter_GetData`'s text, white until flag 0.
    #[test]
    #[ignore = "requires the converted challenge HUD movies (SKATE_SCORING_HUD_ROOT=<private/hud>)"]
    fn the_distance_meter_shows_the_distance_and_turns_red() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE_SCORING_HUD_ROOT").unwrap());
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("runtime").join(Component::DistanceMeter.file())).unwrap()).unwrap();
        let libraries = crate::hud_imports::HudLibraries::load(&root.join("../menu-movies"), &[&json]);
        let mut hud = Runtime::load_linked(Component::DistanceMeter, &json, &[], &libraries).unwrap();
        let get = |hud: &Runtime, path: &[&str]| {
            let mut at = Value::Object(hud.vm.global);
            for key in path {
                at = match at {
                    Value::Object(o) => hud.vm.get(o, key),
                    _ => Value::Undefined,
                };
            }
            at
        };
        let label = ["huddistance", "mScreen", "mcTextTimer", "mcTimer", "labelText"];
        let mut state = ChallengeHudState::default();
        state.show(Component::DistanceMeter, true);
        state.distance = DistanceHud { metres: 12.34, imperial: false, flag: 1, limit: 0.0 };
        hud.sync(&state).unwrap();
        for _ in 0..60 {
            hud.update().unwrap();
        }
        let text = |hud: &Runtime| match get(hud, &label) {
            Value::Object(o) => (hud.vm.get(o, "text").text(), hud.vm.get(o, "textColor")),
            other => (format!("{other:?}"), Value::Undefined),
        };
        let (white_text, white) = text(&hud);
        assert_eq!(white_text, "12.3 m");
        state.distance = DistanceHud { metres: 70.0, imperial: true, flag: 0, limit: 0.0 };
        hud.sync(&state).unwrap();
        hud.update().unwrap();
        let (red_text, red) = text(&hud);
        assert_eq!(red_text, "210.0 ft");
        assert_ne!(format!("{white:?}"), format!("{red:?}"), "the color changes with the flag");
        state.show(Component::DistanceMeter, false);
        hud.sync(&state).unwrap();
        assert!(!hud.shown());
    }

    /// b1058: the retail hudthrowmes movie takes a 1-Up letter (SetState 6..8) and its sound is queued once.
    #[test]
    #[ignore = "requires the converted challenge HUD movies (SKATE_SCORING_HUD_ROOT=<private/hud>)"]
    fn the_throwdown_movie_takes_one_up_letters() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE_SCORING_HUD_ROOT").unwrap());
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("runtime").join(Component::ThrowDown.file())).unwrap()).unwrap();
        let libraries = crate::hud_imports::HudLibraries::load(&root.join("../menu-movies"), &[&json]);
        let mut hud = Runtime::load_linked(Component::ThrowDown, &json, &[], &libraries).unwrap();
        let mut state = ChallengeHudState::default();
        hud.sync(&state).unwrap();
        assert!(!hud.shown());
        for _ in 0..600 {
            hud.sync(&state).unwrap();
            hud.update().unwrap();
        }
        state.throwdown.one_up(1, true);
        hud.sync(&state).unwrap();
        for _ in 0..60 {
            hud.update().unwrap();
        }
        assert!(hud.shown());
        let mut shapes: crate::apt_scene::Shapes = serde_json::from_value(json["shapes"].clone()).unwrap();
        shapes.extend(libraries.imported_shapes(&hud.bindings.movie));
        let draws = crate::apt_scene::draw(&hud.bindings.movie, &hud.vm, &shapes).unwrap();
        assert!(!draws.is_empty(), "the letter draws");
        assert_eq!(hud.bindings.sounds.iter().filter(|s| *s == "1up_1_user").count(), 1, "{:?}", hud.bindings.sounds);
        state.throwdown.one_up(2, false);
        hud.sync(&state).unwrap();
        hud.sync(&state).unwrap();
        assert_eq!(hud.bindings.sounds.iter().filter(|s| *s == "1up_u_challenger").count(), 1, "a sync without a new letter sends nothing");
    }

    #[test]
    fn the_abd_list_keeps_the_first_five_labels_with_zero_counts() {
        let mut abd = AbdHud::default();
        abd.refresh((0..7).map(|i| format!("T{i}")));
        assert_eq!(abd.entries.len(), ABD_ENTRIES);
        assert_eq!(abd.entries[0], ("T0".into(), 0));
        assert_eq!(abd.entries[4], ("T4".into(), 0));
    }

    /// b882 §5: the retail hudabd movie shows (state 1) and redraws its list (state 4) from the ABD natives.
    #[test]
    #[ignore = "requires the converted challenge HUD movies (SKATE_SCORING_HUD_ROOT=<private/hud>)"]
    fn the_abd_movie_lists_the_unique_tricks() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE_SCORING_HUD_ROOT").unwrap());
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("runtime").join(Component::Abd.file())).unwrap()).unwrap();
        let libraries = crate::hud_imports::HudLibraries::load(&root.join("../menu-movies"), &[&json]);
        let mut hud = Runtime::load_linked(Component::Abd, &json, &[], &libraries).unwrap();
        let mut state = ChallengeHudState::default();
        for _ in 0..600 {
            hud.sync(&state).unwrap();
            hud.update().unwrap();
        }
        state.shown.push(Component::Abd);
        state.abd.refresh(["ID_TRICK_KICKFLIP".to_string()]);
        hud.sync(&state).unwrap();
        state.abd.refresh(["ID_TRICK_KICKFLIP".to_string(), "ID_TRICK_HEELFLIP".to_string()]);
        hud.sync(&state).unwrap();
        for _ in 0..60 {
            hud.update().unwrap();
        }
        assert!(hud.shown());
        let mut shapes: crate::apt_scene::Shapes = serde_json::from_value(json["shapes"].clone()).unwrap();
        shapes.extend(libraries.imported_shapes(&hud.bindings.movie));
        let draws = crate::apt_scene::draw(&hud.bindings.movie, &hud.vm, &shapes).unwrap();
        assert!(!draws.is_empty(), "the list draws");
    }

    /// Ask 600: the round timer after its show intro, at 33 s left (not low time): composed alpha of what draws.
    #[test]
    #[ignore = "requires the converted challenge HUD movies (SKATE_SCORING_HUD_ROOT=<private/hud>)"]
    fn the_timer_is_opaque_after_its_intro() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE_SCORING_HUD_ROOT").unwrap());
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("runtime").join(Component::Timer.file())).unwrap()).unwrap();
        let shapes: crate::apt_scene::Shapes = serde_json::from_value(json["shapes"].clone()).unwrap();
        let mut hud = Runtime::load(Component::Timer, &json, &[]).unwrap();
        let get = |hud: &Runtime, path: &[&str]| {
            let mut at = Value::Object(hud.vm.global);
            for key in path {
                at = match at {
                    Value::Object(o) => hud.vm.get(o, key),
                    _ => Value::Undefined,
                };
            }
            at
        };
        let mut state = ChallengeHudState::default();
        state.show(Component::Timer, true);
        (state.timer_text, state.timer_flag) = ("33".into(), 1);
        hud.sync(&state).unwrap();
        for frame in 0..90 {
            hud.update().unwrap();
            if frame % 10 == 9 {
                state.timer_text = format!("{}", 32 - frame / 60);
                hud.sync(&state).unwrap();
                let alphas: Vec<f32> = crate::apt_scene::draw(&hud.bindings.movie, &hud.vm, &shapes).unwrap().iter().map(|d| d.multiply[3]).collect();
                let props: Vec<String> = [&["hudtimer", "mScreen", "_currentframe"][..], &["hudtimer", "mScreen", "mcTextTimer", "_currentframe"][..],
                    &["hudtimer", "mScreen", "mcTextTimer", "_alpha"][..], &["hudtimer", "mScreen", "mcTextTimer", "mcTimer", "_currentframe"][..]]
                    .iter().map(|p| format!("{}={:?}", p.last().unwrap(), get(&hud, p))).collect();
                eprintln!("TIMER frame {frame}: draws alpha {alphas:?} {}", props.join(" "));
            }
        }
        let draws = crate::apt_scene::draw(&hud.bindings.movie, &hud.vm, &shapes).unwrap();
        for d in &draws {
            eprintln!("TIMER draw {} multiply {:?} add {:?} vertices {}", d.texture, d.multiply, d.add, d.vertices.len());
        }
        assert!(!draws.is_empty() && draws.iter().all(|d| d.multiply[3] > 0.99), "opaque after the intro");
        // Retail 825D6B68: the Futura Shadow pass in black, then futuraheavy in the text color over it.
        assert!(draws.iter().any(|d| d.texture.contains("futurashadow") && d.multiply[..3].iter().all(|c| *c < 0.01)), "black shadow pass");
        assert!(draws.iter().any(|d| d.texture.contains("futuraheavy") && d.multiply[0] > 0.9), "futuraheavy in the text colour");
    }

    /// Skate 2's `component` movie with its imports linked, as the game loads it.
    fn skate2_movie(component: Component) -> Runtime {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE2_ASSET_ROOT").expect("Skate 2 asset root"));
        let json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("private/hud/runtime").join(component.file())).unwrap()).unwrap();
        let libraries = crate::hud_imports::HudLibraries::load(&root.join("private/menu-movies"), &[&json]);
        assert!(libraries.failures.is_empty(), "{:?}", libraries.failures);
        Runtime::load_linked(component, &json, &[], &libraries).unwrap_or_else(|e| panic!("{component:?}: {e}"))
    }

    fn run(hud: &mut Runtime, state: &ChallengeHudState, updates: usize) {
        hud.sync(state).unwrap();
        for _ in 0..updates {
            hud.update().unwrap();
        }
    }

    /// The value at `path` under the movie's root clip.
    fn at(hud: &Runtime, path: &[&str]) -> Value {
        path.iter().fold(Value::Object(hud.bindings.movie.root), |at, key| match at {
            Value::Object(o) => hud.vm.get(o, key),
            _ => Value::Undefined,
        })
    }

    fn racers(count: u32) -> LeaderboardHud {
        LeaderboardHud { layout: LEADERBOARD_RANK_NAME_TIME, title: "#Race".into(), variant: LEADERBOARD_NO_VARIANT.into(),
            rows: (0..count).map(|id| LeaderboardRow { id, rank: 1, score: 1.0 + id as f32, score_text: format!("0{}.00", id + 1),
                name: format!("#Racer {id}"), highlight: id == 0 }).collect(), teams: None }
    }

    #[test]
    #[ignore = "requires a converted Skate 2 via SKATE2_ASSET_ROOT"]
    fn skate_2s_leaderboard_shows_two_racers() {
        let mut hud = skate2_movie(Component::Leaderboard);
        assert!(hud.skate2);
        let mut state = ChallengeHudState { leaderboard: racers(2), ..Default::default() };
        state.show(Component::Leaderboard, true);
        run(&mut hud, &state, 30);
        let field = |hud: &Runtime, row: &str, name: &str| at(hud, &["mcLeaderboardHUD", row, "mLeaderboardData", name, "text"]).text();
        // Tied at the start: each still has its own row.
        for (row, name, time) in [("playerName0", "Racer 0", "01.00"), ("playerName1", "Racer 1", "02.00")] {
            assert!(field(&hud, row, "name_txt").contains(name), "{row}: {}", field(&hud, row, "name_txt"));
            assert!(field(&hud, row, "score_txt").contains(time), "{row}: {}", field(&hud, row, "score_txt"));
            assert_eq!(at(&hud, &["mcLeaderboardHUD", row, "_visible"]), Value::Bool(true), "{row}");
        }
        assert_eq!(at(&hud, &["mcLeaderboardHUD", "playerName2", "_visible"]), Value::Bool(false));
        (state.leaderboard.rows[0].rank, state.leaderboard.rows[1].rank) = (2, 1);
        run(&mut hud, &state, 10);
        assert!(field(&hud, "playerName0", "name_txt").contains("Racer 1"), "the leader is on top");
        assert!(field(&hud, "playerName1", "name_txt").contains("Racer 0"));
        state.show(Component::Leaderboard, false);
        run(&mut hud, &state, 10);
        assert_eq!(at(&hud, &["_visible"]), Value::Bool(false));
    }

    #[test]
    #[ignore = "requires a converted Skate 2 via SKATE2_ASSET_ROOT"]
    fn skate_2s_dpo_shows_the_score_and_moves_up_for_a_long_leaderboard() {
        let mut hud = skate2_movie(Component::Dpo);
        assert!(hud.skate2);
        let mut state = ChallengeHudState { leaderboard: racers(2), ..Default::default() };
        state.dpo[0] = DpoSlot { numerator: "1".into(), denominator: "#2".into(), title: "#Position".into(), ..Default::default() };
        state.show(Component::Leaderboard, true);
        state.show(Component::Dpo, true);
        run(&mut hud, &state, 30);
        let holder = ["mDPO", "mPosHolder"];
        let text = |hud: &Runtime, path: &[&str]| at(hud, &[&holder[..], path].concat()).text();
        assert!(text(&hud, &["mParams", "numerator", "labeltext", "text"]).contains('1'));
        assert!(text(&hud, &["mParams", "denominator", "labeltext", "text"]).contains('2'));
        assert!(text(&hud, &["mTitle", "title_txt", "text"]).contains("Position"));
        let high = |hud: &Runtime| hud.vm.get(hud.controller, "mLastPosition").number() == 0.0;
        assert!(!high(&hud), "two racers leave it low");
        state.leaderboard = racers(5);
        run(&mut hud, &state, 10);
        assert!(high(&hud), "five racers move it up");
        state.dpo[0].icon = skate_core::challenges::dpo::icon::KILLED_IT;
        run(&mut hud, &state, 10);
        assert!(hud.bindings.image_slots.slots.iter().filter_map(|s| s.image.as_deref()).any(|i| i.ends_with("hud-killed")));
    }

    #[test]
    #[ignore = "requires a converted Skate 2 via SKATE2_ASSET_ROOT"]
    fn skate_2s_other_challenge_movies_run_through_a_run() {
        for component in Component::ALL {
            let mut hud = skate2_movie(component);
            let mut state = ChallengeHudState { timer_text: "0:10".into(), leaderboard: racers(2), countdown: 3, ..Default::default() };
            let row = |state: i32| ObjectiveRow { state, kind: CHECK_ROW, title: "ID_CHALLENGE_OBJECTIVE_BEAT_OWNSPOT".into(), ..Default::default() };
            state.objectives = vec![row(3), row(3)];
            state.abd.refresh(["ID_TRICK_KICKFLIP".to_string()]);
            state.abd.entries[0].1 = 2;
            state.show(component, true);
            state.throwdown.one_up(1, true);
            state.callout = CalloutHud { text: "#Tip".into(), states: vec![-10, 12], sent: 2, ..Default::default() };
            run(&mut hud, &state, 30);
            assert!(hud.shown(), "{component:?}");
            if component == Component::Tutorial {
                assert_ne!(at(&hud, &["container_mc", "mcGestureButtonGroup", "mAnimOllie", "_visible"]), Value::Bool(true));
            }
            state.objectives[0] = row(1);
            state.countdown = 0;
            state.callout.states.push(13);
            state.callout.sent = 3;
            run(&mut hud, &state, 30);
            match component {
                Component::Tutorial => assert_eq!(at(&hud, &["_visible"]), Value::Bool(false)),
                // Two of four rows: the first is mcResult2. Its box plays the check (frames 0 to 69).
                Component::Objective => {
                    let Value::Object(clip) = at(&hud, &["mcResult2"]) else { panic!("no row clip") };
                    assert!(hud.bindings.movie.instances[&clip].frame < 70, "{}", hud.bindings.movie.instances[&clip].frame);
                }
                _ => {}
            }
            state.show(component, false);
            run(&mut hud, &state, 30);
            if component == Component::OwnedIt {
                assert_eq!(at(&hud, &["_visible"]), Value::Bool(false), "the banner's outro ends hidden");
            }
        }
    }

    /// The first Skate's own goal list and clock (`SKATE1_ASSET_ROOT`).
    #[test]
    fn the_first_skates_goal_list_and_clock_run() {
        let Some(assets) = std::env::var_os("SKATE1_ASSET_ROOT").map(std::path::PathBuf::from) else { return };
        let root = assets.join("private/hud");
        let load = |component: Component| {
            let json: serde_json::Value = serde_json::from_slice(&crate::scoring_hud::first_movie(&root, component).expect("movie")).unwrap();
            let libraries = crate::hud_imports::HudLibraries::load(&root.join("../menu-movies"), &[&json]);
            Runtime::load_linked(component, &json, &[], &libraries).unwrap_or_else(|e| panic!("{component:?}: {e}"))
        };
        let text = |hud: &Runtime, path: &[&str]| {
            let mut at = hud.bindings.movie.root;
            for name in path {
                let Value::Object(next) = hud.vm.get(at, name) else { panic!("{name} of {path:?}") };
                at = next;
            }
            hud.vm.get(at, "text").text()
        };
        let mut goals = load(Component::Objective);
        let mut state = ChallengeHudState {
            activity_title: Some("ID_CHALLENGE_FILM_HE_U3_FILM01_TITLE".into()),
            film_pick: Some(FilmPick { index: 1, total: 5 }),
            film_icon: "Icon_regs_film".into(),
            objectives: vec![ObjectiveRow { state: 3, kind: CHECK_ROW, title: "ID_OBJECTIVE_TITLE_TRICK_GRINDS".into(), title_arg: Some("2".into()), ..Default::default() }],
            ..Default::default()
        };
        state.show(Component::Objective, true);
        goals.sync(&state).unwrap();
        assert_eq!(text(&goals, &["mcTextTitle", "title100", "labelText"]), "Filming 101");
        let pick = text(&goals, &["mcHelpButtonY", "mcButtonText", "labelText"]);
        assert!(pick.contains('2') && pick.contains('5'), "{pick}");
        let goal = text(&goals, &["mcResult0", "mcObjective", "labelText"]);
        assert!(goal.contains('2') && !goal.contains("ID_"), "{goal}");
        state.objectives[0].state = 1;
        state.film_pick = None;
        goals.sync(&state).unwrap();
        state.show(Component::Objective, false);
        goals.sync(&state).unwrap();

        let mut clock = load(Component::Timer);
        let mut state = ChallengeHudState { timer_text: "30".into(), timer_flag: 1, ..Default::default() };
        state.show(Component::Timer, true);
        let run = |hud: &mut Runtime, state: &ChallengeHudState| {
            for _ in 0..12 {
                hud.advance_clock(1.0 / 30.0, TIMER_REFRESH_SECONDS);
                hud.sync(state).unwrap();
                hud.update().unwrap();
            }
        };
        run(&mut clock, &state);
        assert!(clock.shown());
        let time = ["mcTextTimer", "mcTimer", "labelText"];
        assert_eq!(text(&clock, &time), ":30");
        state.timer_text = "09".into();
        run(&mut clock, &state);
        assert_eq!(text(&clock, &time), ":09");

        // A follow mission shows the distance there, red from 0.6 of the limit.
        let mut state = ChallengeHudState { distance: DistanceHud { metres: 12.9, limit: 60.0, ..Default::default() }, ..Default::default() };
        state.show(Component::DistanceMeter, true);
        let mut meter = load(Component::Timer);
        run(&mut meter, &state);
        assert_eq!(text(&meter, &time), "12 m");
        state.show(Component::DistanceMeter, false);
        run(&mut meter, &state);
        assert!(!meter.shown());
    }
}
