//! The cards a cutscene's camera track shows (team names, pro names, billboards: ICE element OVERLAY). Details:
//! docs/hails-additions/43-career.md#cutscene-cards
use crate::{
    apt_scene::Draw,
    apt_stage::StageNatives,
    apt_vm::{to_integer, Value, Vm},
    hud_analyser::{HudMovie, HudMovieView},
    hud_challenge::ChallengeHudState,
    image_renderer_host::{ImageSlots, SLOT_TEXTURE_PREFIX},
    retail_menu_movies::RetailMenuMovies,
    scoring_hud::HudMaterial,
};
use bevy::prelude::*;
use std::collections::BTreeMap;

/// Above the central messages, below the menus.
const Z: f32 = 31.0;
const HIDE: i32 = -1;

const SPOT_FOUND: &str = "source/screens/challenge/spotfound";
const PHOTO: &str = "source/screens/hudComponents/phototreatment";

/// A card's movie and the states that show and hide it; without `hide` the movie ends by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Card {
    pub movie: &'static str,
    pub show: i32,
    pub hide: Option<i32>,
}

/// The card of each overlay number; retail's records are the default.
pub(crate) struct Cards(pub BTreeMap<u32, Card>);

impl Default for Cards {
    fn default() -> Self {
        Self((0..49).filter_map(|n| Some((n, retail_card(n)?))).collect())
    }
}

/// 825EF748's records with 825F0028 / 825F0320's states. `None`: nothing to show (SpotOwned 6..9 and KilledIt 12, 14..16
/// have no movie), or 17, which opens the results screen (`nis_player::SceneEndDialog`).
fn retail_card(number: u32) -> Option<Card> {
    match number {
        2 => return Some(Card { movie: SPOT_FOUND, show: 4, hide: Some(5) }),
        3 => return Some(Card { movie: SPOT_FOUND, show: 0, hide: Some(1) }),
        4 => return Some(Card { movie: SPOT_FOUND, show: 6, hide: Some(7) }),
        5 => return Some(Card { movie: SPOT_FOUND, show: 2, hide: Some(3) }),
        11 => return Some(Card { movie: PHOTO, show: 1, hide: None }),
        47 => return Some(Card { movie: PHOTO, show: 2, hide: None }),
        _ => {}
    }
    let (movie, show) = match number {
        13 => ("source/screens/nis/filmoverlay", 1),
        18 => ("source/screens/nis/gvrreg", 1),
        19 => ("source/screens/nis/gvrgoofy", 1),
        20 => ("source/screens/nis/teamred", 1),
        21 => ("source/screens/nis/teamblue", 1),
        22 => ("source/screens/nis/players_choice", 1),
        23 => ("source/screens/nis/owned", 1),
        24 => ("source/screens/nis/team_celebrate", 1),
        25 => ("source/screens/nis/billboard1", 1),
        26 => ("source/screens/nis/billboard2", 1),
        27 => ("source/screens/nis/billboard3", 1),
        28 => ("source/screens/nis/billboard4", 1),
        29 => ("source/screens/nis/billboard5", 1),
        30..=46 => ("source/screens/nis/pros_titling", number as i32 - 29),
        48 => ("source/screens/nis/pros_titling", 18),
        _ => return None,
    };
    Some(Card { movie, show, hide: Some(HIDE) })
}

/// Mission.GetTitle's two answers without a title (825BBFA8).
pub(crate) struct TitleTexts {
    pub no_challenge: String,
    pub no_title: String,
}

impl Default for TitleTexts {
    fn default() -> Self {
        Self { no_challenge: "ID_FREESKATE_CHALLENGE_LOBBY".into(), no_title: "#Missing Instance Title...".into() }
    }
}

/// A challenge row's title: its text id, else the plain text a mod's challenge has instead.
#[derive(Clone, Debug, Default, PartialEq)]
struct RowTitle(Option<String>);

impl RowTitle {
    fn new(id: Option<&String>, text: Option<&String>) -> Self {
        Self(id.cloned().or_else(|| text.map(|t| format!("#{t}"))))
    }
}

/// 825BBFA8: the running challenge's own title (its row's field E2A50788B6C20C92).
fn mission_title(running: Option<RowTitle>, texts: &TitleTexts) -> String {
    match running {
        Some(row) => row.0.unwrap_or_else(|| texts.no_title.clone()),
        None => texts.no_challenge.clone(),
    }
}

/// contest_shared end_options @533-599: more rounds won; level teams have no winner.
pub(crate) fn contest_winner(rounds_won: [u32; 2]) -> Option<usize> {
    match rounds_won[0].cmp(&rounds_won[1]) {
        std::cmp::Ordering::Greater => Some(0),
        std::cmp::Ordering::Less => Some(1),
        std::cmp::Ordering::Equal => None,
    }
}

/// race_shared outro_nis @70-76: the first team only at rank 1, else the second.
pub(crate) fn race_winner(rank_one: Option<usize>) -> usize {
    usize::from(rank_one != Some(0))
}

/// The hosts whose challenge can be running.
#[derive(bevy::ecs::system::SystemParam)]
struct Running<'w> {
    challenges: Option<Res<'w, crate::challenges::Challenges>>,
    objectives: Option<Res<'w, crate::ftl_host::FollowTheLeader>>,
    races: Option<Res<'w, crate::race_host::Races>>,
    contests: Option<Res<'w, crate::contest_host::Contests>>,
}

impl Running<'_> {
    fn title(&self) -> Option<RowTitle> {
        if let Some(c) = self.challenges.as_deref() {
            if let Some(run) = &c.run {
                return Some(RowTitle::new(run.challenge.title_id.as_ref(), run.challenge.title.as_ref()));
            }
            if let Some(tutorial) = &c.tutorial {
                return Some(RowTitle::new(tutorial.data.title_id.as_ref(), None));
            }
        }
        if let Some(run) = self.races.as_deref().and_then(|r| r.run.as_ref()) {
            return Some(RowTitle::new(run.race.title_id.as_ref(), run.race.title.as_ref()));
        }
        if let Some(run) = self.contests.as_deref().and_then(|c| c.run.as_ref()) {
            return Some(RowTitle::new(run.contest.title_id.as_ref(), run.contest.title.as_ref()));
        }
        let o = self.objectives.as_deref()?;
        if let Some(run) = &o.one_up {
            return Some(RowTitle::new(run.data.title_id.as_ref(), run.data.title.as_ref()));
        }
        if let Some(run) = &o.skate_game {
            return Some(RowTitle::new(run.data.title_id.as_ref(), run.data.title.as_ref()));
        }
        let data = o.run.as_ref().map(|s| &s.data).or_else(|| o.hom.as_ref().map(|s| &s.data))
            .or_else(|| o.activity.as_ref().map(|s| &s.data))?;
        Some(RowTitle::new(data.title_id.as_ref(), data.title.as_ref()))
    }

    fn winning_team(&self) -> Option<usize> {
        let race = self.races.as_deref().and_then(|r| r.run.as_ref()).and_then(|r| r.winning_team());
        race.or_else(|| self.contests.as_deref().and_then(|c| c.run.as_ref()).and_then(|c| c.winning_team()))
    }
}

/// What the card movies ask the engine.
#[derive(Clone, Default)]
struct Natives {
    images: ImageSlots,
    team_names: [String; 2],
    subtitles: bool,
    /// Mission.GetTitle's text id or `#` literal.
    title: String,
    /// `None`: retail's -1, set before any winner (8254F360).
    winning_team: Option<usize>,
    /// Sounds the movies asked for this frame.
    sounds: Vec<String>,
}

/// 825BD218 puts `#` before both strings; a bare `#` motto is the movie's layout without one. A name that is already a
/// text id or a `#` literal stays as it is.
fn team_name(name: &str) -> String {
    if name.is_empty() { "#".into() } else { name.into() }
}

impl StageNatives for Natives {
    fn objects(&self) -> Vec<String> {
        ["Audio", "Game", "Mission", "ScreenManager"].map(String::from).to_vec()
    }
    fn call(&mut self, vm: &mut Vm, object: &str, method: &str, args: Vec<Value>) -> Result<Value, String> {
        if let Some(value) = self.images.call(object, method, &args) {
            return Ok(value);
        }
        let text = |s: String| Value::Text(s);
        // Offline the motto is empty (82518288) and no online player owns a spot or won the vote (825C0390's -1).
        Ok(match (object, method) {
            ("Mission", "GetTeamInfo") => {
                let team = usize::from(args.first().map_or(0, to_integer) >= 1);
                Value::Object(vm.array(vec![text(team_name(&self.team_names[team])), text("#".into())])?)
            }
            ("Mission", "GetWinningTeamInfo") => {
                // 825C03D8: the team's index, name and motto; without a winner -1 and two bare `#`.
                let name = self.winning_team.and_then(|t| self.team_names.get(t)).map_or("", String::as_str);
                let team = self.winning_team.map_or(-1.0, |t| t as f64);
                Value::Object(vm.array(vec![Value::Number(team), text(team_name(name)), text("#".into())])?)
            }
            ("Mission", "GetOwnerName" | "GetPlayersChoiceName") => text(String::new()),
            ("Mission", "GetIsOnlineMission" | "GetIsPartyPlayMission") => Value::Bool(false),
            ("Mission", "GetTitle") => text(self.title.clone()),
            ("Audio", "PlaySound") => {
                if let Some(Value::Text(name)) = args.first() {
                    self.sounds.push(name.clone());
                }
                Value::Undefined
            }
            ("Audio", "HasSubtitles") => Value::Bool(self.subtitles),
            _ => Value::Undefined,
        })
    }
}

/// The cutscene player says which card its camera shows; the host loads, plays and draws the movies.
#[derive(Resource, Default)]
pub(crate) struct NisOverlays {
    /// The overlay numbers of the running scene, loaded before the first one shows.
    scene: Option<Vec<u32>>,
    wanted: u32,
    current: u32,
    screens: BTreeMap<&'static str, HudMovie<Natives>>,
    loaded: bool,
    view: HudMovieView,
    pub(crate) cards: Cards,
    pub(crate) titles: TitleTexts,
    /// What the front end's root movie defines for its screens.
    globals: Vec<(String, Value)>,
}

impl NisOverlays {
    pub(crate) fn begin(&mut self, numbers: Vec<u32>) {
        self.leave();
        self.scene = numbers.iter().any(|&n| n != 0).then_some(numbers);
    }
    pub(crate) fn show(&mut self, number: u32) {
        self.wanted = number;
    }
    /// The scene ended or was skipped: nothing stays up (825EFEE0).
    pub(crate) fn leave(&mut self) {
        self.scene = None;
        (self.wanted, self.current) = (0, 0);
        self.screens.clear();
        self.loaded = false;
    }

    fn load(&mut self, movies: &RetailMenuMovies, natives: &Natives) {
        for &number in self.scene.iter().flatten().filter(|&&n| n != 0) {
            let Some(key) = self.cards.0.get(&number).map(|c| c.movie) else {
                info!("NIS overlay {number}: no card");
                continue;
            };
            if self.screens.contains_key(key) {
                continue;
            }
            match HudMovie::load_with(key, &movies.movies, natives.clone(), &self.globals) {
                Ok(Some(screen)) => {
                    self.screens.insert(key, screen);
                }
                Ok(None) => warn!("NIS overlay {number}: the menu movie set has no {key} (Refresh Game Files)"),
                Err(e) => error!("NIS overlay {number} could not load: {e}"),
            }
        }
    }

    /// The states to send as the shown number changes: the old card out, then the new one in (825EFFD8).
    fn change(&mut self) -> Vec<(&'static str, i32)> {
        let old = std::mem::replace(&mut self.current, self.wanted);
        if old == self.wanted {
            return Vec::new();
        }
        info!("NIS overlay {old} -> {}", self.wanted);
        let out = self.cards.0.get(&old).and_then(|c| Some((c.movie, c.hide?)));
        let shown = self.cards.0.get(&self.wanted).map(|c| (c.movie, c.show));
        out.into_iter().chain(shown).collect()
    }

    fn frame(&mut self, seconds: f32, set: &RetailMenuMovies) -> Vec<Draw> {
        let changes = self.change();
        let mut all = Vec::new();
        let mut failed = Vec::new();
        for (&key, screen) in &mut self.screens {
            let mut run = || -> Result<Vec<Draw>, String> {
                for &(_, state) in changes.iter().filter(|c| c.0 == key) {
                    screen.set_state(state)?;
                }
                screen.update(seconds, &set.movies)?;
                let mut draws = screen.draws(set, "")?.0;
                for draw in draws.iter_mut().filter(|d| d.texture.starts_with(SLOT_TEXTURE_PREFIX)) {
                    if let Some(image) = screen.natives.images.texture(&draw.texture) {
                        draw.texture = image.to_owned();
                    }
                }
                // An empty slot draws nothing.
                draws.retain(|d| !d.texture.starts_with(SLOT_TEXTURE_PREFIX));
                Ok(draws)
            };
            match run() {
                Ok(draws) => all.extend(draws),
                Err(e) => {
                    error!("NIS overlay {key}: {e}");
                    failed.push(key);
                }
            }
        }
        for key in failed {
            self.screens.remove(key);
        }
        all
    }
}

/// The globals the card movies read: the frontend sound names and the screen edge (0 = widescreen).
fn front_end_globals(asset_root: &std::path::Path) -> Vec<(String, Value)> {
    let sounds = crate::scoring_hud::frontend_sounds(asset_root).into_iter();
    let mut globals: Vec<_> = sounds.map(|n| (format!("FE_SOUND_{}", n.to_ascii_uppercase()), Value::Text(n))).collect();
    globals.push(("Screen_EdgeOffset".into(), Value::Number(0.0)));
    globals
}

#[allow(clippy::too_many_arguments)]
fn update(
    mut commands: Commands,
    mut overlays: ResMut<NisOverlays>,
    challenge: Option<Res<ChallengeHudState>>,
    running: Running,
    menus: Option<Res<crate::retail_menus::RetailMenus>>,
    movies: Option<Res<RetailMenuMovies>>,
    config: Res<crate::config::Config>,
    time: Res<Time>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<HudMaterial>>,
    mut sounds: MessageWriter<crate::ui_audio::FrontendSound>,
) {
    let Some(movies) = movies else { return };
    let overlays = &mut *overlays;
    if movies.is_changed() {
        overlays.view.forget_textures();
        overlays.screens.clear();
        (overlays.loaded, overlays.current) = (false, 0);
    }
    if overlays.scene.is_some() && !std::mem::replace(&mut overlays.loaded, true) {
        let mut natives = Natives {
            subtitles: menus.as_deref().is_some_and(crate::movie_player::subtitles_on),
            title: mission_title(running.title(), &overlays.titles),
            winning_team: running.winning_team(),
            ..Default::default()
        };
        if let Some(challenge) = challenge {
            natives.images.team_logos.clone_from(&challenge.team_logos);
            natives.team_names.clone_from(&challenge.team_names);
        }
        overlays.globals = front_end_globals(&config.asset_root);
        overlays.load(&movies, &natives);
    }
    let draws = if overlays.screens.is_empty() { Vec::new() } else { overlays.frame(time.delta_secs(), &movies) };
    for name in overlays.screens.values_mut().flat_map(|s| s.natives.sounds.drain(..)) {
        sounds.write(crate::ui_audio::FrontendSound::named(&name));
    }
    let root = crate::retail_menu_movies::set_root(&config);
    overlays.view.show(&draws, &movies, &root, Z, &mut commands, &mut images, &mut meshes, &mut materials);
}

pub(crate) fn install(app: &mut App) {
    app.init_resource::<NisOverlays>().add_systems(Update, update.after(crate::nis_player::NisDrive));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_card_replaces_the_old_one_and_the_end_clears_it() {
        let mut o = NisOverlays::default();
        o.begin(vec![0, 20, 21]);
        assert!(o.change().is_empty());
        o.show(20);
        assert_eq!(o.change(), [("source/screens/nis/teamred", 1)]);
        assert!(o.change().is_empty(), "sent once");
        o.show(21);
        assert_eq!(o.change(), [("source/screens/nis/teamred", -1), ("source/screens/nis/teamblue", 1)]);
        o.show(0);
        assert_eq!(o.change(), [("source/screens/nis/teamblue", -1)]);
        o.show(21);
        o.change();
        o.leave();
        assert!(o.change().is_empty() && o.scene.is_none());
        o.begin(vec![0]);
        assert!(o.scene.is_none(), "a scene without cards loads nothing");
    }

    #[test]
    fn spot_found_changes_corner_and_the_photo_flash_ends_by_itself() {
        let mut o = NisOverlays::default();
        o.show(2);
        assert_eq!(o.change(), [(SPOT_FOUND, 4)]);
        o.show(3);
        assert_eq!(o.change(), [(SPOT_FOUND, 5), (SPOT_FOUND, 0)]);
        o.show(11);
        assert_eq!(o.change(), [(SPOT_FOUND, 1), (PHOTO, 1)]);
        o.show(0);
        assert!(o.change().is_empty());
    }

    #[test]
    fn the_title_is_the_running_challenges_own() {
        let texts = TitleTexts::default();
        let (id, plain) = ("ID_CHALLENGE_OTS_DWTN_01_TITLE".to_owned(), "Planter Madness".to_owned());
        assert_eq!(mission_title(Some(RowTitle::new(Some(&id), Some(&plain))), &texts), id);
        assert_eq!(mission_title(Some(RowTitle::new(None, Some(&plain))), &texts), "#Planter Madness", "a mod's challenge");
        assert_eq!(mission_title(Some(RowTitle::new(None, None)), &texts), "#Missing Instance Title...");
        assert_eq!(mission_title(None, &texts), "ID_FREESKATE_CHALLENGE_LOBBY");
    }

    #[test]
    fn the_winning_team_follows_the_graphs_rules() {
        assert_eq!([[2, 1], [1, 2], [1, 1]].map(contest_winner), [Some(0), Some(1), None]);
        assert_eq!([Some(0), Some(1), None].map(race_winner), [0, 1, 1]);
    }

    #[test]
    fn the_winning_team_card_gets_the_winners_index_and_name() {
        let ask = |winning_team| {
            let mut natives = Natives { team_names: ["#Reds".into(), "#Blues".into()], winning_team, ..Default::default() };
            let mut vm = crate::apt_stage::Stage::new(&natives).unwrap().vm;
            let Value::Object(info) = natives.call(&mut vm, "Mission", "GetWinningTeamInfo", Vec::new()).unwrap() else { panic!("no array") };
            ["0", "1", "2"].map(|i| match vm.get(info, i) {
                Value::Number(n) => n.to_string(),
                Value::Text(t) => t,
                other => panic!("{i}: {other:?}"),
            })
        };
        assert_eq!(ask(Some(0)), ["0", "#Reds", "#"]);
        assert_eq!(ask(Some(1)), ["1", "#Blues", "#"]);
        assert_eq!(ask(None), ["-1", "#", "#"], "no winner yet");
    }

    #[test]
    fn every_pro_has_a_state_of_the_shared_movie() {
        let states: Vec<i32> = (30..=48).filter(|&n| n != 47).filter_map(retail_card).map(|c| {
            assert_eq!(c.movie, "source/screens/nis/pros_titling");
            c.show
        }).collect();
        assert_eq!(states, (1..=18).collect::<Vec<_>>());
        assert!([0, 1, 6, 7, 8, 9, 10, 12, 14, 15, 16, 17, 49].into_iter().all(|n| retail_card(n).is_none()));
    }

    /// SKATE3_ASSET_ROOT=<install>\assets: every card movie loads, shows something and goes away again.
    #[test]
    #[ignore]
    fn the_disc_movies_show_their_cards() {
        let root = std::path::PathBuf::from(std::env::var("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT"));
        let set = RetailMenuMovies::read(&root.join("private/menu-movies")).unwrap();
        let names = ["#Team One".to_owned(), "#Team Two".to_owned()];
        for number in (0..49).filter(|&n| retail_card(n).is_some()) {
            let mut o = NisOverlays { globals: front_end_globals(&root), ..Default::default() };
            o.begin(vec![number]);
            let mut natives = Natives { team_names: names.clone(), title: TitleTexts::default().no_challenge, winning_team: Some(1),
                ..Default::default() };
            natives.images.team_logos = crate::contest_host::DEFAULT_TEAM_LOGOS.map(String::from);
            o.load(&set, &natives);
            assert_eq!(o.screens.len(), 1, "{number}");
            // The frame with the most on screen: the photo flash is over before the last one.
            let play = |o: &mut NisOverlays, frames: usize| (0..frames).map(|_| o.frame(1.0 / 30.0, &set)).max_by_key(Vec::len).unwrap();
            let before = play(&mut o, 5).len();
            o.show(number);
            let shown = play(&mut o, 45);
            println!("OVERLAY {number} before {before} shown {} textures {:?}", shown.len(),
                shown.iter().map(|d| d.texture.as_str()).collect::<std::collections::BTreeSet<_>>());
            assert!(shown.len() > before, "{number} shows nothing");
            assert_eq!(o.screens.len(), 1, "{number} failed");
            o.show(0);
            play(&mut o, 90);
            let after = play(&mut o, 1).len();
            let sounds: Vec<_> = o.screens.values().flat_map(|s| s.natives.sounds.clone()).collect();
            println!("OVERLAY {number} sounds {sounds:?}");
            if retail_card(number).is_some_and(|c| c.movie == PHOTO) {
                assert!(sounds.iter().any(|s| s.starts_with("photo_")), "{number}: {sounds:?}");
            }
            println!("OVERLAY {number} after {after}");
            assert!(after < shown.len(), "{number} stays up");
        }
    }
}
