//! Retail challenges in play: the own the spot challenges from `private/challenges.json` (setup challenges.py) run
//! through `skate_core::challenges::ots` (docs/hails-additions/42-challenges.md).
//!
//! A run arms its volumes, feeds the state machine the player's trigger events, the banked sequences and 60 Hz timer
//! ticks, and carries out its commands. Points follow retail (research b841): a landed, non-bail sequence that passed
//! through the spot volume adds its score; otherwise nothing counts, and every sequence clears the spot.
//! Start: the sign-up prompt inside the challenge's sign-up sphere (D-pad Up, no confirm popup; research b843), or
//! `SKATE_CHALLENGE=<id>` on that challenge's map.
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use crate::hud_challenge::{ChallengeHudState, Component, DpoSlot, ObjectiveRow};
use skate_core::challenges::ots::{Command, Event, HudComponent, Ots, Params, TargetText};
use skate_core::challenges::Completion;
use skate_core::challenges::poster::{Outcome, Poster, PosterView, Title, BEAT_SCORE};
use skate_data::trigger_volumes::TriggerVolumeRecord;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Volume {
    pub name: String,
    pub id: String,
    pub volume: TriggerVolumeRecord,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Start {
    pub locator: String,
    pub matrix: [[f32; 4]; 4],
}

/// One challenge as setup wrote it; `id` is the retail key (`ots_dwtn_01`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Challenge {
    pub id: String,
    pub family: String,
    pub map: String,
    #[serde(default)]
    pub title_id: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    /// The sign-up poster's description id, its "%d" argument and IsObjectivesEnabled (research b947).
    #[serde(default)]
    pub description_id: Option<String>,
    #[serde(default)]
    pub description_arg: i64,
    #[serde(default)]
    pub objectives_enabled: bool,
    pub boundary: Volume,
    pub scoring: Volume,
    pub spot: Volume,
    /// More spots that count like `spot` (one Skate 2 challenge has two).
    #[serde(default)]
    pub other_spots: Vec<Volume>,
    pub start: Start,
    /// The challenge locator (retail Location): center of the sign-up and discovery spheres (research b842 / b843).
    pub location: Start,
    pub sign_up_radius: f32,
    pub discovery_radius: f32,
    pub owned_points: i32,
    /// 0: the challenge has one score.
    pub killed_points: i32,
    /// A score must be above the target, not equal to it (the first Skate).
    #[serde(default)]
    pub beat_points: bool,
    /// Riding into the boundary starts it where the skater is, without a sign-up (the first Skate).
    #[serde(default)]
    pub starts_in_boundary: bool,
    /// Retail `eChallengeTypes` (own the spot 9), inherited through the bank row's parents.
    #[serde(default)]
    pub challenge_type: Option<i32>,
    /// The challenge parameters (research b847; absent in an export from before them: the retail defaults below).
    #[serde(default)]
    pub out_of_bounds_time: Option<i32>,
    #[serde(default)]
    pub owned_display_time: Option<f32>,
    #[serde(default)]
    pub killed_display_time: Option<f32>,
    /// The central message id shown on leaving the challenge boundary (`CentralMessageHALIDReturnToChallengeArea`).
    #[serde(default)]
    pub return_to_area_message: Option<String>,
    /// The owned it / killed it objective rows as data (absent in an older export: the native check runs).
    #[serde(default)]
    pub objectives: Option<crate::challenge_objectives::ObjectiveSets>,
    /// `SetManualAndWalkAsConnector` and its volumes (manual_connector.rs); exports before 2026-12-30 lack them (on).
    #[serde(flatten)]
    pub connector: crate::manual_connector::ConnectorRow,
}

impl Challenge {
    fn starts_at(&self, point: [f32; 3]) -> bool {
        self.starts_in_boundary && self.boundary.volume.shape.oriented_box().contains_point(point)
    }

    fn spots(&self) -> impl Iterator<Item = &Volume> {
        std::iter::once(&self.spot).chain(&self.other_spots)
    }

    pub(crate) fn volumes(&self) -> impl Iterator<Item = &Volume> {
        [&self.boundary, &self.scoring].into_iter().chain(self.spots())
    }
}

#[derive(Deserialize)]
struct File {
    format: String,
    version: u32,
    challenges: Vec<Challenge>,
}

pub(crate) fn load(assets: &Path) -> Result<Vec<Challenge>, String> {
    let path = assets.join("private/challenges.json");
    let file: File = serde_json::from_slice(&std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if file.format != "skate3rust.challenges" || file.version != 1 {
        return Err(format!("{}: unsupported {} v{}", path.display(), file.format, file.version));
    }
    Ok(file.challenges)
}

/// The local skater signed up for a challenge (retail 0x905C8249; serializable: the authority starts the run).
#[derive(Message, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ChallengeSignUp {
    pub body: String,
    pub challenge: String,
}

/// A challenge offered to the local skater without a sign-up sphere (the career's queued start): the sign-up card
/// opens for it as for a sphere's press, and its Accept signs up. Without the card it signs up at once.
#[derive(Message, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct ChallengeOffer {
    pub challenge: String,
}

/// The sign-up card of a tutorial: its title and description; no objectives, killed it or co-op.
fn tutorial_poster_view(t: &crate::tutorial_run::TutorialData, saved: &crate::challenge_records::Saved,
    progression: Option<&skate_core::career::Progression>) -> PosterView {
    let rewards = progression.and_then(|p| p.challenge_rewards.get(&t.id));
    PosterView {
        challenge_id: t.id.clone(),
        title_id: t.title_id.clone(),
        description: t.description_id.clone().map(|id| Title { id, arg: None }),
        owned: saved.completion.as_deref() == Some("owned"),
        rewards: rewards.map_or((0, 0, 0), |r| (r.owned.sales as i32, 0, 0)),
        rewards_shown: rewards.is_some(),
        can_sign_up: true,
        ..PosterView::default()
    }
}

/// eChallengeTypes of own the spot.
const OWN_THE_SPOT_TYPE: i32 = 9;

/// The action overlay state of a challenge's sign-up (82665E88, research b849): one own the spot (eChallengeTypes 9)
/// shows the OTS state 5 ("Activate Spot"), any other challenge the Challenge state 1. An export from before the
/// type keys on the family.
/// What the sign-up poster shows for `c` (research b947): the description with its argument, killable and the owned /
/// killed board sales from the career's progression export (827CDA70, 825BF2C0; the co-op bonus is online only), and
/// own the spot's objective titles (8264D130, type 9: beat the owned / killed point requirement). No teammates or
/// co-op offline, so Start is the only option.
fn poster_view(c: &Challenge, saved: &crate::challenge_records::Saved, progression: Option<&skate_core::career::Progression>) -> PosterView {
    let rewards = progression.and_then(|p| p.challenge_rewards.get(&c.id));
    PosterView {
        challenge_id: c.id.clone(),
        title_id: c.title_id.clone().or_else(|| c.title.clone()),
        description: c.description_id.clone().map(|id| Title { id, arg: Some(c.description_arg) }),
        objectives_enabled: c.objectives_enabled,
        objectives_owned: vec![Title { id: BEAT_SCORE.into(), arg: Some(c.owned_points as i64) }],
        objectives_killed: if c.killed_points > 0 { vec![Title { id: BEAT_SCORE.into(), arg: Some(c.killed_points as i64) }] } else { Vec::new() },
        killable: progression.is_some_and(|p| p.killable.contains(&c.id)),
        owned: saved.completion.as_deref() == Some("owned"),
        killed: saved.completion.as_deref() == Some("killed"),
        rewards: rewards.map_or((0, 0, 0), |r| (r.owned.sales as i32, r.killed.sales as i32, 0)),
        rewards_shown: rewards.is_some(),
        can_sign_up: true,
        ..PosterView::default()
    }
}

/// What the sign-up prompt needs of any challenge kind (own the spot, follow the leader): one sign-up sphere.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Offer {
    pub id: String,
    pub family: String,
    pub title_id: Option<String>,
    pub title: Option<String>,
    pub description_id: Option<String>,
    pub challenge_type: Option<i32>,
    pub location: [f32; 4],
    pub sign_up_radius: f32,
    /// A Teams row's competitor count: the sign-up gate 825EE7A8 needs that many team members (doc 42 "Team contests").
    pub team_size: Option<usize>,
    /// An IsGVR row: its team follows the player's stance, so nobody is picked (825EE890).
    pub team_gvr: bool,
}

/// The bank row's sign-up fields as setup exports them for every non own the spot kind (races, contests, follow the
/// leader): Location (the sphere's center) and GlobalActivateRadius, with the poster's description and the type.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub(crate) struct SignUpFields {
    #[serde(default)]
    pub description_id: Option<String>,
    #[serde(default)]
    pub challenge_type: Option<i32>,
    #[serde(default)]
    pub location: Option<Start>,
    #[serde(default)]
    pub sign_up_radius: Option<f32>,
}

impl SignUpFields {
    /// The row's offer to the sign-up prompt when it is on `map` and has a sphere.
    pub(crate) fn offer(&self, id: &str, family: &str, row_map: Option<&str>, title_id: Option<&String>, title: Option<&String>,
        map: Option<&Path>) -> Option<Offer> {
        let here = row_map.is_some_and(|m| map.is_some_and(|p| crate::teleport_menu::same_map(p, m)));
        here.then_some(())?;
        Some(Offer { id: id.into(), family: family.into(), title_id: title_id.cloned(), title: title.cloned(),
            description_id: self.description_id.clone(), challenge_type: self.challenge_type,
            location: self.location.as_ref()?.matrix[3], sign_up_radius: self.sign_up_radius?, team_size: None, team_gvr: false })
    }
}

impl From<&crate::tutorial_run::TutorialData> for Offer {
    fn from(t: &crate::tutorial_run::TutorialData) -> Self {
        Self { id: t.id.clone(), family: "tutorial".into(), title_id: t.title_id.clone(), title: t.title.clone(),
            description_id: t.description_id.clone(), challenge_type: None, location: t.location.matrix[3],
            sign_up_radius: t.sign_up_radius, team_size: None, team_gvr: false }
    }
}

impl From<&Challenge> for Offer {
    fn from(c: &Challenge) -> Self {
        Self { id: c.id.clone(), family: c.family.clone(), title_id: c.title_id.clone(), title: c.title.clone(),
            description_id: c.description_id.clone(), challenge_type: c.challenge_type, location: c.location.matrix[3],
            sign_up_radius: c.sign_up_radius, team_size: None, team_gvr: false }
    }
}

pub(crate) fn sign_up_state(c: &Offer) -> i32 {
    let ots = c.challenge_type.map_or(c.family == "own_the_spots", |t| t == OWN_THE_SPOT_TYPE);
    if ots { 5 } else { 1 }
}

/// The poster of a challenge without own the spot's objective titles (8264D130 adds them for type 9 only, b947).
/// `members`: the career team's unlocked members (Team_CountUnlockedMembers 827CAEE8), `None` without a career.
fn offer_poster_view(c: &Offer, saved: &crate::challenge_records::Saved, progression: Option<&skate_core::career::Progression>,
    members: Option<usize>) -> PosterView {
    let rewards = progression.and_then(|p| p.challenge_rewards.get(&c.id));
    PosterView {
        challenge_id: c.id.clone(),
        title_id: c.title_id.clone().or_else(|| c.title.clone()),
        description: c.description_id.clone().map(|id| Title { id, arg: None }),
        killable: progression.is_some_and(|p| p.killable.contains(&c.id)),
        owned: saved.completion.as_deref() == Some("owned"),
        killed: saved.completion.as_deref() == Some("killed"),
        rewards: rewards.map_or((0, 0, 0), |r| (r.owned.sales as i32, r.killed.sales as i32, 0)),
        rewards_shown: rewards.is_some(),
        can_sign_up: team_gate(c.team_size, members),
        ..PosterView::default()
    }
}

/// A Teams row's riders for its poster and the Pick Teammates page (doc 42 "Pick Teammates").
#[allow(clippy::too_many_arguments)]
fn add_offer_team(view: &mut PosterView, c: &Offer, team: Option<&skate_core::career::team::Team>, races: Option<&crate::race_host::Races>,
    contests: Option<&crate::contest_host::Contests>, poster: &crate::poster_host::PosterScreen, regular: bool, assets: &Path) {
    if c.team_size.is_some() {
        add_offer_riders(view, c, team, races, contests, poster, regular, &crate::race_ai_host::looks(assets));
    }
}

#[allow(clippy::too_many_arguments)]
fn add_offer_riders(view: &mut PosterView, c: &Offer, team: Option<&skate_core::career::team::Team>, races: Option<&crate::race_host::Races>,
    contests: Option<&crate::contest_host::Contests>, poster: &crate::poster_host::PosterScreen, regular: bool, looks: &BTreeMap<String, crate::race_ai_host::ActorRow>) {
    let Some(size) = c.team_size else { return };
    let joined = poster.default_riders(&c.id, team.map(crate::poster_host::joined).unwrap_or_default());
    let rows = contests.and_then(|x| x.contests.iter().find(|r| r.id == c.id)).map(|r| crate::contest_host::rider_rows(r, &joined, regular))
        .or_else(|| races.and_then(|x| x.races.iter().find(|r| r.id == c.id)).map(|r| crate::race_host::rider_rows(r, &joined)))
        .unwrap_or_default();
    let slots = size.saturating_sub(1).min(crate::contest_host::FILL_INS.len());
    let name = |k: &str| looks.get(k).map_or_else(|| format!("#{k}"), |l| l.name_id.clone());
    crate::poster_host::add_team(view, c.team_gvr, team, rows.into_iter().take(slots).collect(), name);
}

/// The Challenge Map's pages, filled when the map opens: what each challenge's sign-up poster shows (doc 31
/// "Challenge options page"). A challenge no host runs still gets its title, goals and rewards.
#[allow(clippy::too_many_arguments)]
fn fill_map_cards(mut travel: ResMut<crate::challenge_map::ChallengeMapTravel>, leaves: Option<Res<crate::retail_menus::ChallengeLeaves>>,
    challenges: Res<Challenges>, career: Option<Res<crate::career::CareerState>>, ftl: Option<Res<crate::ftl_host::FollowTheLeader>>,
    races: Option<Res<crate::race_host::Races>>, contests: Option<Res<crate::contest_host::Contests>>,
    poster: Res<crate::poster_host::PosterScreen>, skater: Res<crate::physics::SkaterRuntime>, config: Res<crate::config::Config>) {
    if !travel.cards_wanted {
        return;
    }
    travel.cards_wanted = false;
    let Some(leaves) = leaves else { return };
    let progression = career.as_ref().and_then(|c| c.data.as_ref()).map(|d| &d.progression);
    let team = career.as_ref().map(|c| &c.career.team);
    let members = team.map(|t| t.count());
    let maps: std::collections::BTreeSet<&str> = leaves.items.iter().filter_map(|i| i.map.as_deref()).collect();
    let mut offers: BTreeMap<String, Offer> = BTreeMap::new();
    for map in maps {
        let file = format!("{map}.skate");
        let path = Some(Path::new(&file));
        let all = ftl.as_deref().into_iter().flat_map(|f| f.offers(path))
            .chain(races.as_deref().into_iter().flat_map(|r| r.offers(path)))
            .chain(contests.as_deref().into_iter().flat_map(|c| c.offers(path)));
        offers.extend(all.map(|o| (o.id.clone(), o)));
    }
    let looks = crate::race_ai_host::looks(&config.asset_root);
    let cards = leaves.items.iter().filter(|i| !i.debug_only).map(|i| {
        let saved = challenges.records.get(&i.id);
        let mut view = if let Some(c) = challenges.retail.iter().find(|c| c.id == i.id) {
            poster_view(c, &saved, progression)
        } else if let Some(t) = challenges.tutorials.iter().find(|t| t.id == i.id) {
            tutorial_poster_view(t, &saved, progression)
        } else {
            let offer = offers.remove(&i.id).unwrap_or_else(|| Offer { id: i.id.clone(), family: String::new(), title_id: i.title_id.clone(),
                title: i.title.clone(), description_id: None, challenge_type: Some(i.challenge_type as i32), location: [0.; 4],
                sign_up_radius: 0., team_size: None, team_gvr: false });
            let mut view = offer_poster_view(&offer, &saved, progression, members);
            add_offer_riders(&mut view, &offer, team, races.as_deref(), contests.as_deref(), &poster,
                skater.animation.regular_stance(), &looks);
            view
        };
        view.objectives_enabled |= i.objectives_enabled;
        (i.id.clone(), skate_core::challenge_map::Card { challenge_type: i.challenge_type, view,
            new: career.as_ref().is_some_and(|c| c.career.new.contains(&i.id)) })
    }).collect();
    travel.cards = std::sync::Arc::new(cards);
}

/// The sign-up gate 825EE7A8: a Teams row needs at least its competitor count of team members; without a career
/// (its vf+8 check false) it passes.
pub(crate) fn team_gate(team_size: Option<usize>, members: Option<usize>) -> bool {
    match (team_size, members) {
        (Some(n), Some(m)) => n <= m,
        _ => true,
    }
}

/// eChallengeTypes of create-a-spot: listed last, labeled by `CREATE_A_SPOT_LABEL` (research b851).
const CREATE_A_SPOT_TYPE: i32 = 35;
const CREATE_A_SPOT_LABEL: &str = "#CreateASpot Needs A Name!";
/// The overlay text and the pick popup's title with several challenges in range (82665DA0 / 826660F0, b851).
pub(crate) const MULTIPLE_CHALLENGES: &str = "ID_SIGNUP_MULTIPLIESIGNUP_SIGNUPHUD";
/// At most this many challenges in the pick popup (826660F0).
const PICK_MAX: usize = 4;
pub(crate) const PICK_POPUP: &str = "engine:challenge.pick";
/// A press counts only once the prompt has shown this long: retail's show sets 15 component ticks (82665CD0, research
/// b854), counted at the console's 30 a second.
pub(crate) const REPRESS_DELAY_SECONDS: f32 = 15.0 / 30.0;

/// Every challenge whose sign-up sphere (`sign_up_radius` around `location`) holds `point`, in retail's list order
/// (82D29C38, b851): create-a-spot ones last in query order, the others before them in reverse query order.
pub(crate) fn in_sign_up<'a>(candidates: impl Iterator<Item = &'a Offer>, point: [f32; 3]) -> Vec<&'a Offer> {
    let found: Vec<&Offer> = candidates.filter(|c| distance(point, c.location) <= c.sign_up_radius).collect();
    let spot = |c: &&Offer| c.challenge_type == Some(CREATE_A_SPOT_TYPE);
    found.iter().rev().filter(|c| !spot(c)).chain(found.iter().filter(|c| spot(c))).copied().collect()
}

/// The pick popup for several challenges in range: "Multiple Challenges", an empty body, one entry per challenge
/// (its Title id), B cancels (826660F0, b851).
pub(crate) fn pick_popup(list: &[Offer]) -> skate_core::fe_popup::PopupRequest {
    let label = |c: &Offer| if c.challenge_type == Some(CREATE_A_SPOT_TYPE) {
        CREATE_A_SPOT_LABEL.to_owned()
    } else {
        c.title_id.clone().or_else(|| c.title.clone()).unwrap_or_else(|| c.id.clone())
    };
    skate_core::fe_popup::PopupRequest {
        title: MULTIPLE_CHALLENGES.into(),
        description: "#".into(),
        options: list.iter().take(PICK_MAX).map(label).collect(),
        cancelable: true,
        callback: PICK_POPUP.into(),
        ..Default::default()
    }
}

fn distance(a: [f32; 3], b: [f32; 4]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// The HUD text ids (research b845): the DPO titles (target, personal best) and the objective row per target.
pub(crate) const DPO_TARGET_TITLE: &str = "ID_COMMON_TARGET";
pub(crate) const DPO_PERSONAL_BEST_TITLE: &str = "ID_DPO_PERSONALBEST";
pub(crate) const NEW_PERSONAL_BEST: &str = "ID_LEADERBOARD_NEW_PERSONAL_BEST";
/// The central message style for `HUD2.eMessageColour.Green` (White 0, Red 1, Green 2, 8284DC78; the binding
/// 82850618 passes the color through as the style; research b847).
const GREEN_STYLE: i32 = 2;

pub(crate) fn objective_text(text: TargetText) -> &'static str {
    match text {
        TargetText::BeatOwnSpot => "ID_CHALLENGE_OBJECTIVE_BEAT_OWNSPOT",
        TargetText::BeatKillSpot => "ID_CHALLENGE_OBJECTIVE_BEAT_KILLSPOT",
        TargetText::BeatPersonalScore => "ID_CHALLENGE_OBJECTIVE_BEAT_PERSONALSCORE",
    }
}

fn hud_component(c: HudComponent) -> Option<Component> {
    match c {
        // Races start it (b995 item 4); own the spot never does (b844).
        HudComponent::Countdown => Some(Component::Countdown),
        HudComponent::Timer => Some(Component::Timer),
        HudComponent::Objective => Some(Component::Objective),
        HudComponent::Dpo => Some(Component::Dpo),
        HudComponent::OwnedIt => Some(Component::OwnedIt),
        HudComponent::KilledIt => Some(Component::KilledIt),
    }
}

/// `UpdateHud`: DPO 0 = score / target, DPO 1 = score / personal best, objective row 0 = the target text (b845).
pub(crate) fn update_hud(hud: &mut ChallengeHudState, score: i32, target: i32, personal_best: i32, text: TargetText) {
    hud.dpo[0] = DpoSlot { numerator: score.to_string(), denominator: target.to_string(), title: DPO_TARGET_TITLE.into(), highlight: hud.dpo[0].highlight, ..Default::default() };
    hud.dpo[1] = DpoSlot { numerator: score.to_string(), denominator: personal_best.to_string(), title: DPO_PERSONAL_BEST_TITLE.into(), highlight: hud.dpo[1].highlight, ..Default::default() };
    hud.two_dpos = true;
    hud.objectives = vec![ObjectiveRow { state: 3, kind: crate::hud_challenge::CHECK_ROW, title: objective_text(text).into(), value: String::new(), title_arg: None }];
}

/// The framework vault's `default` row (research b847), for an export from before the parameters.
const OUT_OF_BOUNDS_TIME: i32 = 5;
const OWNED_DISPLAY_TIME: f32 = 3.1;
const KILLED_DISPLAY_TIME: f32 = 3.3;
pub(crate) const RETURN_TO_AREA: &str = "ID_CHALLENGE_CENTRAL_MESSAGE_OBJECTIVE_RETURNTOCHAL";

pub(crate) fn params(c: &Challenge) -> Result<Params, String> {
    Ok(Params {
        boundary: u64::from_str_radix(&c.boundary.id, 16).map_err(|e| format!("{}: boundary id {e}", c.id))?,
        owned_points: c.owned_points,
        killed_points: c.killed_points,
        out_of_bounds_time: c.out_of_bounds_time.unwrap_or(OUT_OF_BOUNDS_TIME) as f32,
        owned_display_time: c.owned_display_time.unwrap_or(OWNED_DISPLAY_TIME),
        killed_display_time: c.killed_display_time.unwrap_or(KILLED_DISPLAY_TIME),
    })
}

/// The objectives of a running own the spot (retail objective group, research b839 / b841).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Objectives {
    pub requirement: i32,
    pub points: i32,
    pub spot_entered: bool,
    pub evaluating: bool,
    /// The objective group from the exported rows; when present it decides instead of the native check.
    pub data: Option<crate::challenge_objectives::DataObjectives>,
}

impl Objectives {
    /// A banked sequence: the event it raises, if any. Mode 5: the spot clears after every sequence.
    pub fn bank(&mut self, score: i32, wiped_out: bool) -> Option<Event> {
        if let Some(data) = self.data.as_mut() {
            self.spot_entered = false;
            if !self.evaluating {
                return None;
            }
            let banked = data.bank(score, wiped_out, self.requirement);
            self.points = banked.points;
            // The exported group lists only the spot row; retail's points objective (group points >= requirement,
            // `global_points_objective`, b840) is not in it, so its gate is applied here.
            return if banked.all_complete && banked.points >= self.requirement {
                Some(Event::AllObjectivesComplete { points: banked.points })
            } else if banked.completed {
                Some(Event::NotEnoughPoints { points: banked.points })
            } else {
                None
            };
        }
        let counted = self.evaluating && !wiped_out && self.spot_entered;
        self.spot_entered = false;
        if !counted {
            return None;
        }
        self.points += score;
        Some(if self.points >= self.requirement {
            Event::AllObjectivesComplete { points: self.points }
        } else {
            Event::NotEnoughPoints { points: self.points }
        })
    }

    pub fn reset(&mut self) {
        self.points = 0;
        self.spot_entered = false;
        let requirement = self.requirement;
        if let Some(data) = self.data.as_mut() {
            data.reset(requirement);
        }
    }
}

pub(crate) struct Run {
    pub challenge: Challenge,
    /// The hand port, or the retail graph with Graph Challenges on (challenge_graph_ots.rs).
    pub ots: crate::challenge_graph_ots::OtsDriver,
    pub objectives: Objectives,
    /// The first start's teleport has passed.
    began: bool,
    tick_carry: f32,
    /// Inside the discovery sphere last frame (retail 8255BEB8 diffs it per frame); None before the first look.
    in_discovery: Option<bool>,
    /// The highlight group and its reel (b838: the completed line, played after the treatment).
    reel: crate::ftl_host::ReelState,
    /// The skater's physical state last frame (300 = bail) and the closed bails seen, for Wipeout / WipeoutOver.
    last_state: u32,
    bails_seen: u32,
}

/// What mods change (`sdk.challenges`, modding/challenges.rs): hidden challenges, value overrides by (mod, challenge),
/// an abort request, and the events queued for `on_event`.
#[derive(Default)]
pub(crate) struct ModControl {
    pub disabled: BTreeMap<String, BTreeSet<String>>,
    pub overrides: BTreeMap<(String, String), skate_mods::ChallengeOptions>,
    pub abort: bool,
    pub events: Vec<serde_json::Value>,
    /// Mods' own challenges in the list (`sdk.challenges.add`): their id -> the mod.
    pub added: BTreeMap<String, String>,
}

/// Events kept for mods between two mod ticks; older ones drop first.
const MOD_EVENTS_MAX: usize = 64;

impl ModControl {
    pub(crate) fn enabled(&self, id: &str) -> bool {
        self.disabled.get(id).is_none_or(BTreeSet::is_empty)
    }

    /// How many challenges a mod hides (the minimap rebuilds when it changes).
    pub(crate) fn hidden_count(&self) -> usize {
        self.disabled.values().filter(|o| !o.is_empty()).count()
    }

    /// The challenge with every mod's overrides on top of the setup data, in mod id order.
    pub(crate) fn apply(&self, mut c: Challenge) -> Challenge {
        for o in self.overrides.iter().filter(|((_, id), _)| *id == c.id).map(|(_, o)| o) {
            c.owned_points = o.owned_points.unwrap_or(c.owned_points);
            c.killed_points = o.killed_points.unwrap_or(c.killed_points);
            c.out_of_bounds_time = o.out_of_bounds_time.or(c.out_of_bounds_time);
            c.owned_display_time = o.owned_display_time.or(c.owned_display_time);
            c.killed_display_time = o.killed_display_time.or(c.killed_display_time);
        }
        c
    }

    pub(crate) fn event(&mut self, event: serde_json::Value) {
        if self.events.len() >= MOD_EVENTS_MAX {
            self.events.remove(0);
        }
        self.events.push(event);
    }

    /// Everything one mod set, when it stops.
    pub(crate) fn clear_owner(&mut self, owner: &str) {
        self.disabled.values_mut().for_each(|o| { o.remove(owner); });
        self.disabled.retain(|_, o| !o.is_empty());
        self.overrides.retain(|(o, _), _| o != owner);
    }
}

#[derive(Resource, Default)]
pub(crate) struct Challenges {
    /// The sequences the player banked this frame (taken once here; the contest host reads them).
    pub banked_this_frame: Vec<crate::scoring_runtime::BankedSequence>,
    /// This frame's score step awards (cMsgPointsAwarded), for the objective feeds.
    pub awarded_this_frame: Vec<i32>,
    /// The player's airs that ended landed this frame (cMsgAirCompleted; the contest host's air rounds).
    pub airs_this_frame: Vec<skate_core::challenges::contest_run::CompletedAir>,
    /// The player's powerslides that ended this frame, by length.
    pub slides_this_frame: Vec<f32>,
    /// The player's grinds that ended counted this frame, by length (cMsgGrindCompleted GrindLength).
    pub grinds_this_frame: Vec<f32>,
    /// The frame's tricks done / begun, session marker uses (true) and sets (false) and new pushes, taken once here
    /// like the banked sequences, for every objective feed (tutorials here, the objectives_shared host after).
    pub tricks_done_this_frame: Vec<u64>,
    pub tricks_began_this_frame: Vec<u64>,
    pub markers_this_frame: Vec<bool>,
    pub pushes_this_frame: u32,
    /// The body tweak pose the last bail closed in (Hall of Meat P+0x3540, latched by career_stats_host at close).
    pub last_bail_pose: Option<usize>,
    /// The last closed bail's Hall of Meat score (P+0x34DC, final at bail close; Trick.GetHOMScore).
    pub last_bail_score: Option<skate_core::hall_of_meat::BailScore>,
    /// A presentation TeleportLocalPlayer move is under way (its event finishes when it is no longer pending).
    pub presentation_teleport: bool,
    /// Bails closed so far (the Hall of Meat host turns a change into WipeoutOver).
    pub bails_closed: u32,
    pub last_bail: skate_core::hall_of_meat::BailSummary,
    /// The running bail's ticks for the score HUD (`hud_hom.rs`).
    pub hom_feed: skate_core::hall_of_meat::HudFeed,
    /// The bail tracker's DMO slot query (retail values; the mod entry point for props hit in bails).
    pub dmo_query: skate_core::hall_of_meat::DmoQuery,
    pub retail: Vec<Challenge>,
    pub loaded: bool,
    pub generation: Option<u64>,
    pub run: Option<Run>,
    /// Per challenge id: best completion, high score and discovery status (`settings/challenges.json`).
    pub records: crate::challenge_records::Records,
    /// Commands from the start, carried out by the next update.
    pending: Vec<Command>,
    /// The challenge whose boundary holds the skater, for those that start by riding in.
    inside: Option<String>,
    /// The challenge whose sign-up prompt shows, and the input batch last read for its press.
    signing_up: Vec<String>,
    /// The challenges offered in the open pick popup, by entry.
    picking: Option<Vec<String>>,
    /// Seconds the prompt has shown (reset each time it appears), for the re-press delay.
    prompt_age: f32,
    last_batch: u64,
    /// `--verify` runs: `SKATE_VERIFY_CHALLENGE=<id>` places the skater at that challenge's sign-up and signs up
    /// once its prompt has shown for a moment (the frames it has shown so far).
    verify: Option<(String, u32)>,
    pub mods: ModControl,
    /// The career's activated challenges while gating is on (`career.rs`); `None` = every challenge is available.
    pub gate: Option<BTreeSet<String>>,
    /// The tutorial rows (research b858) and the one running; `verify_tutorial` = `SKATE_VERIFY_TUTORIAL` for test runs.
    pub tutorials: Vec<crate::tutorial_run::TutorialData>,
    pub tutorial: Option<crate::tutorial_run::TutorialRun>,
    tutorial_carry: f32,
    verify_tutorial: Option<String>,
    /// The own the spot and tutorials graph data for Graph Challenges, loaded at their first run.
    ots_graph: crate::challenge_graph_runtime::GraphCache,
    tutorial_graph: crate::challenge_graph_runtime::GraphCache,
}

impl Challenges {
    /// The pause menu's Restart or Quit; false when neither an own the spot nor a tutorial runs.
    pub(crate) fn menu_request(&mut self, request: crate::challenge_menu::Request) -> bool {
        use crate::challenge_menu::Request;
        match (request, self.tutorial.as_mut()) {
            (Request::Restart, Some(t)) => t.restart = true,
            (Request::Quit, t) if t.is_some() || self.run.is_some() => self.mods.abort = true,
            _ => return false,
        }
        true
    }

    /// The first sign-up's scene of `id` played.
    pub(crate) fn mark_seen(&mut self, id: &str) {
        if self.records.update(id, |s| s.discovery = crate::challenge_records::SEEN_INTRO) {
            self.records.save_in_background();
        }
    }

    pub(crate) fn on_map<'a>(&'a self, map: Option<&'a Path>) -> impl Iterator<Item = &'a Challenge> + 'a {
        self.retail.iter().filter(move |c| map.is_some_and(|p| crate::teleport_menu::same_map(p, &c.map)))
    }

    /// Discoverable and open to sign-up: no mod hid it, and the career activated it when gating is on.
    pub(crate) fn available(&self, id: &str) -> bool {
        self.mods.enabled(id) && self.gate.as_ref().is_none_or(|g| g.contains(id))
    }
}

fn arm_volumes(volumes: &mut crate::trigger_volumes::TriggerVolumes, c: &Challenge) {
    for v in c.volumes() {
        if volumes.get(&v.id).is_none() {
            volumes.map.push(crate::trigger_volumes::TriggerVolume::from_record(&v.volume));
        }
    }
}

/// A new map: read the challenges once, drop a run from the old map, start `SKATE_CHALLENGE` if it is on this one.
fn arm(
    mut challenges: ResMut<Challenges>,
    config: Res<crate::config::Config>,
    map: Res<crate::map_transition::CurrentMap>,
    mut volumes: ResMut<crate::trigger_volumes::TriggerVolumes>,
    mut hud: ResMut<ChallengeHudState>,
    mut skater: ResMut<crate::physics::SkaterRuntime>,
    living: Option<Res<crate::living_world::LivingWorldSettings>>,
) {
    if challenges.generation == Some(map.generation) {
        return;
    }
    if challenges.generation.is_none() && config.verification_capture.is_some() {
        challenges.verify = std::env::var("SKATE_VERIFY_CHALLENGE").ok().map(|id| (id, 0));
        challenges.verify_tutorial = std::env::var("SKATE_VERIFY_TUTORIAL").ok();
    }
    challenges.generation = Some(map.generation);
    if !challenges.loaded {
        challenges.loaded = true;
        challenges.records = crate::challenge_records::Records::load(crate::user_settings::file(&config.asset_root, "challenges.json"));
        // A mod's own challenges added before the first map keep their place behind the disc's.
        let keys = challenges.mods.added.clone();
        let added: Vec<Challenge> = challenges.retail.drain(..).filter(|c| keys.contains_key(&c.id)).collect();
        challenges.retail = load(&config.asset_root).unwrap_or_else(|e| {
            info!("SKATE_CHALLENGES none ({e})");
            Vec::new()
        });
        challenges.retail.extend(added);
        challenges.tutorials = crate::tutorial_run::load(&config.asset_root);
        info!("SKATE_CHALLENGES tutorials={}", challenges.tutorials.len());
    }
    if let Some(t) = challenges.tutorial.take() {
        info!("SKATE_TUTORIAL {} dropped by the map change", t.data.id);
    }
    if let Some(run) = challenges.run.take() {
        info!("SKATE_CHALLENGE {} dropped by the map change", run.challenge.id);
        *hud = ChallengeHudState::default();
    }
    let count = challenges.on_map(map.path.as_deref()).count();
    info!("SKATE_CHALLENGES map={} own_the_spot={count}", map.name);
    // Discovery (8255BD38, research b850): entering a challenge's boundary volume marks it discovered, so every
    // challenge boundary on the map is armed, not only a running one's.
    let boundaries: Vec<TriggerVolumeRecord> = challenges.on_map(map.path.as_deref()).map(|c| c.boundary.volume.clone()).collect();
    for b in &boundaries {
        if volumes.get(&b.id).is_none() {
            volumes.map.push(crate::trigger_volumes::TriggerVolume::from_record(b));
        }
    }
    if let Some((id, _)) = challenges.verify.clone() {
        if let Some(c) = challenges.on_map(map.path.as_deref()).find(|c| c.id == id) {
            info!("SKATE_VERIFY_CHALLENGE {id} start at its sign-up {:?}", &c.location.matrix[3][..3]);
            if let Err(e) = skater.travel_to(c.location.matrix) {
                warn!("SKATE_VERIFY_CHALLENGE {e}");
            }
        }
    }
    let Ok(wanted) = std::env::var("SKATE_CHALLENGE") else { return };
    let Some(c) = challenges.on_map(map.path.as_deref()).find(|c| c.id == wanted).cloned() else {
        info!("SKATE_CHALLENGE {wanted} is not on {}", map.name);
        return;
    };
    start_run(&mut challenges, &mut volumes, c, graph_assets(living.as_deref(), &config));
}

/// The install's assets while Graph Challenges is on (living_world/opt_ins.rs).
pub(crate) fn graph_assets<'c>(living: Option<&crate::living_world::LivingWorldSettings>, config: &'c crate::config::Config) -> Option<&'c Path> {
    living.is_some_and(|l| crate::living_world::opt_ins::in_effect(l).graph_challenges).then_some(config.asset_root.as_path())
}

/// Graph Challenges for own the spot: the run on the retail graph, or None (opt-in off, data missing, a mod changed the
/// values, the challenge's StateGraph is another graph); every reason but the opt-in is logged.
fn graph_run(challenges: &mut Challenges, graph_assets: Option<&Path>, c: &Challenge, best: i32, intro_seen: bool)
    -> Option<crate::challenge_graph_ots::GraphOts> {
    let assets = graph_assets?;
    // r0 is the disc row; a mod's value overrides (sdk.challenges) only reach the hand port.
    if challenges.mods.overrides.keys().any(|(_, id)| *id == c.id) {
        info!("SKATE_GRAPH_OTS {}: a mod overrides its values, the hand port runs it", c.id);
        return None;
    }
    let data = graph_data(&mut challenges.ots_graph, assets, crate::challenge_graph_ots::GRAPH, "SKATE_GRAPH_OTS")?;
    match crate::challenge_graph_ots::GraphOts::for_challenge(&c.id, data, best, intro_seen) {
        Ok(g) => Some(g),
        Err(e) => {
            warn!("SKATE_GRAPH_OTS {e}; the hand port runs it");
            None
        }
    }
}

/// One graph's data, loaded at its first run and again after a change of mods (a failed load is logged once).
pub(crate) fn graph_data<'a>(cache: &'a mut crate::challenge_graph_runtime::GraphCache, assets: &Path,
    graph: &str, tag: &str) -> Option<&'a crate::challenge_graph_runtime::Loaded> {
    cache.get(assets, graph, tag)
}

/// Graph Challenges for a tutorial: the run on the retail `tutorials` graph, or None (opt-in off, data missing, a mod
/// changed the row, the row's StateGraph is another graph); every reason but the opt-in is logged.
fn tutorial_graph_run(challenges: &mut Challenges, graph_assets: Option<&Path>, id: &str)
    -> Option<crate::challenge_graph_tutorials::GraphTutorial> {
    let assets = graph_assets?;
    if challenges.mods.overrides.keys().any(|(_, o)| o == id) {
        info!("SKATE_GRAPH_TUTORIAL {id}: a mod overrides its values, the hand port runs it");
        return None;
    }
    let graph = crate::challenge_graph_tutorials::GRAPH;
    let data = graph_data(&mut challenges.tutorial_graph, assets, graph, "SKATE_GRAPH_TUTORIAL")?;
    crate::challenge_graph_tutorials::GraphTutorial::for_challenge(id, data)
        .map_err(|e| warn!("SKATE_GRAPH_TUTORIAL {e}; the hand port runs it")).ok()
}

fn start_run(challenges: &mut Challenges, volumes: &mut crate::trigger_volumes::TriggerVolumes, c: Challenge, graph_assets: Option<&Path>) {
    let c = challenges.mods.apply(c);
    match params(&c) {
        Ok(p) => {
            arm_volumes(volumes, &c);
            let saved = challenges.records.get(&c.id);
            let (best, intro_seen) = (saved.high_score, saved.discovery == crate::challenge_records::SEEN_INTRO);
            info!("SKATE_CHALLENGE start {} owned={} killed={} best={best} record={:?} intro_seen={intro_seen}", c.id,
                c.owned_points, c.killed_points, saved.completion);
            challenges.mods.event(serde_json::json!({"name": "challenge_started", "challenge": c.id}));
            let port = Ots::new(p, best, intro_seen);
            let mut ots = match graph_run(challenges, graph_assets, &c, best, intro_seen) {
                Some(g) => crate::challenge_graph_ots::OtsDriver::with_graph(&c.id, port, g),
                None => crate::challenge_graph_ots::OtsDriver::port(&c.id, port),
            };
            if ots.on_graph() {
                info!("SKATE_GRAPH_OTS {} runs on {}", c.id, crate::challenge_graph_ots::GRAPH);
            }
            challenges.pending.extend(ots.start());
            // Own the spot runs its owned it rows (the killed it set has the same shape; which group retail swaps
            // in for the kill target is not read [inferred]).
            let volumes = c.volumes()
                .filter_map(|v| Some((v.name.clone(), u64::from_str_radix(&v.id, 16).ok()?))).collect();
            let data = c.objectives.as_ref()
                .and_then(|o| crate::challenge_objectives::DataObjectives::new(&c.id, &o.owned, volumes, Default::default()));
            let objectives = Objectives { data, ..Default::default() };
            let bails_seen = challenges.bails_closed;
            challenges.run = Some(Run { ots, challenge: c, objectives, began: false, tick_carry: 0., in_discovery: None, reel: Default::default(),
                last_state: 0, bails_seen });
        }
        Err(e) => warn!("SKATE_CHALLENGE {e}"),
    }
}

/// The sign-up prompt (research b849 / b850): the SignUpManager's "signup" element (HUD
/// `cChallengeSignUpManager-DPadUp`) lists the challenges whose sign-up sphere holds the player; with no run going the
/// action overlay shows the challenge's sign-up state with its title; D-pad Up signs up at once (no confirm popup,
/// no sound on that path).
/// A teleporter prompt on the same spot keeps the overlay and the button.
#[allow(clippy::too_many_arguments)]
fn sign_up(
    mut commands: Commands,
    mut challenges: ResMut<Challenges>,
    map: Res<crate::map_transition::CurrentMap>,
    skater: Res<crate::physics::SkaterRuntime>,
    input: Res<crate::input::ControllerInput>,
    mut popups: ResMut<crate::popup_host::PopupMods>,
    mut signed: MessageWriter<ChallengeSignUp>,
    mut discovered: MessageWriter<crate::career::ChallengeDiscovered>,
    menu: Option<Res<crate::graphics_menu::Menu>>,
    replay: Res<crate::replay::Replay>,
    lines: Query<Entity, With<SignUpLine>>,
    mut entered: MessageReader<crate::trigger_volumes::TriggerEntered>,
    time: Res<Time>,
    (mut poster, career, ftl, races, contests, mut offered, config): (ResMut<crate::poster_host::PosterScreen>, Option<Res<crate::career::CareerState>>,
        Option<Res<crate::ftl_host::FollowTheLeader>>, Option<Res<crate::race_host::Races>>, Option<Res<crate::contest_host::Contests>>,
        MessageReader<ChallengeOffer>, Res<crate::config::Config>),
) {
    // The poster's answer (825ED410): A starts the challenge (825EE188 -> 82D52B60), B cancels the pending sign-up.
    match poster.outcome.take() {
        Some(Outcome::Start(id)) => {
            info!("SKATE_CHALLENGE sign-up {id} (poster)");
            signed.write(ChallengeSignUp { body: crate::trigger_volumes::PLAYER.into(), challenge: id });
        }
        Some(Outcome::Cancel) => {
            info!("SKATE_CHALLENGE sign-up cancelled (poster)");
            challenges.prompt_age = 0.;
        }
        _ => {}
    }
    // A challenge offered without a sphere (the career's queued start; the PS3 recording shows each skate.School
    // lesson's card first): its card, else a sign-up at once.
    for offer in offered.read() {
        let id = &offer.challenge;
        let saved = challenges.records.get(id);
        let progression = career.as_ref().and_then(|c| c.data.as_ref()).map(|d| &d.progression);
        let path = map.path.as_deref();
        let members = career.as_ref().map(|c| c.career.team.count());
        let view = if let Some(c) = challenges.retail.iter().find(|r| &r.id == id) {
            Some(poster_view(c, &saved, progression))
        } else if let Some(t) = challenges.tutorials.iter().find(|t| &t.id == id) {
            Some(tutorial_poster_view(t, &saved, progression))
        } else {
            let mut offers: Vec<Offer> = ftl.as_deref().into_iter().flat_map(|f| f.offers(path)).collect();
            offers.extend(races.as_deref().into_iter().flat_map(|r| r.offers(path)));
            offers.extend(contests.as_deref().into_iter().flat_map(|c| c.offers(path)));
            offers.iter().find(|o| &o.id == id).map(|o| {
                let mut view = offer_poster_view(o, &saved, progression, members);
                add_offer_team(&mut view, o, career.as_ref().map(|c| &c.career.team), races.as_deref(), contests.as_deref(),
                    &poster, skater.animation.regular_stance(), &config.asset_root);
                view
            })
        };
        match view.filter(|_| poster.available && poster.poster.is_none()) {
            Some(view) => {
                info!("SKATE_CHALLENGE poster {id} (offered)");
                poster.poster = Some(Poster::new(view));
            }
            None => {
                info!("SKATE_CHALLENGE sign-up {id} (offered)");
                signed.write(ChallengeSignUp { body: crate::trigger_volumes::PLAYER.into(), challenge: id.clone() });
            }
        }
    }
    let gameplay = crate::graphics_menu::gameplay_active(menu) && !replay.active && poster.poster.is_none();
    let feet = crate::trigger_volumes::player_points(&skater)[0];
    let boundaries: Vec<String> = entered.read().filter(|e| e.body == crate::trigger_volumes::PLAYER).map(|e| e.volume.clone()).collect();
    if !boundaries.is_empty() {
        let found: Vec<String> = challenges
            .on_map(map.path.as_deref())
            .filter(|c| boundaries.contains(&c.boundary.id) && challenges.mods.enabled(&c.id))
            .filter(|c| challenges.records.get(&c.id).discovery == crate::challenge_records::NOT_DISCOVERED)
            .map(|c| c.id.clone())
            .collect();
        for id in &found {
            info!("SKATE_CHALLENGE discovered {id}");
            challenges.records.update(id, |s| s.discovery = crate::challenge_records::DISCOVERED);
            challenges.mods.event(serde_json::json!({"name": "challenge_discovered", "challenge": id}));
            discovered.write(crate::career::ChallengeDiscovered { challenge: id.clone() });
        }
        if !found.is_empty() {
            challenges.records.save_in_background();
        }
    }
    // The pick popup's answer: the challenge offered at that entry (kept by id, so a change of what is in range
    // while it is open cannot start another one); B or a cleared popup starts nothing.
    let choices: Vec<i32> = popups.engine_choices.iter().filter(|(c, _)| c == PICK_POPUP).map(|&(_, i)| i).collect();
    popups.engine_choices.retain(|(c, _)| c != PICK_POPUP);
    if let (Some(&choice), Some(offered)) = (choices.first(), challenges.picking.take()) {
        match usize::try_from(choice).ok().and_then(|i| offered.get(i)) {
            Some(id) => {
                info!("SKATE_CHALLENGE sign-up {id} (picked)");
                signed.write(ChallengeSignUp { body: crate::trigger_volumes::PLAYER.into(), challenge: id.clone() });
            }
            None => info!("SKATE_CHALLENGE pick cancelled"),
        }
    }
    if !popups.stage_ready {
        challenges.picking = None;
    }
    let idle = challenges.run.is_none() && challenges.tutorial.is_none() && ftl.as_ref().is_none_or(|f| !f.busy())
        && races.as_ref().is_none_or(|r| r.run.is_none()) && contests.as_ref().is_none_or(|c| c.run.is_none());
    let near: Vec<Offer> = if gameplay && idle && popups.signup_title.is_none() && challenges.picking.is_none() {
        let path = map.path.as_deref();
        let mut offers: Vec<Offer> = challenges.on_map(path).filter(|c| !c.starts_in_boundary).map(Offer::from).collect();
        offers.extend(challenges.tutorials.iter().filter(|t| t.offered && path.is_some_and(|p| crate::teleport_menu::same_map(p, &t.map))).map(Offer::from));
        offers.extend(ftl.as_deref().into_iter().flat_map(|f| f.offers(path)));
        offers.extend(races.as_deref().into_iter().flat_map(|r| r.offers(path)));
        offers.extend(contests.as_deref().into_iter().flat_map(|c| c.offers(path)));
        offers.retain(|c| challenges.available(&c.id));
        in_sign_up(offers.iter(), feet).into_iter().cloned().collect()
    } else {
        Vec::new()
    };
    let inside = challenges.on_map(map.path.as_deref()).find(|c| c.starts_at(feet)).map(|c| c.id.clone());
    if gameplay && idle && inside != challenges.inside {
        if let Some(id) = inside.as_ref().filter(|id| challenges.available(id)) {
            info!("SKATE_CHALLENGE sign-up {id} (boundary)");
            signed.write(ChallengeSignUp { body: crate::trigger_volumes::PLAYER.into(), challenge: id.clone() });
        }
        challenges.inside = inside;
    }
    let ids: Vec<String> = near.iter().map(|c| c.id.clone()).collect();
    if ids != challenges.signing_up {
        info!("SKATE_CHALLENGE sign-up prompt {ids:?}");
        if challenges.signing_up.is_empty() {
            challenges.prompt_age = 0.;
        }
        challenges.signing_up = ids.clone();
    } else {
        challenges.prompt_age += time.delta_secs();
    }
    let (modifier, _, _) = input.session_marker_actions();
    let mut pressed = !near.is_empty() && !modifier && input.dpad_up_pressed() && challenges.last_batch != input.consumed_batches
        && challenges.prompt_age >= REPRESS_DELAY_SECONDS;
    if pressed {
        info!("SKATE_CHALLENGE sign-up press (D-pad Up, LB up) near {ids:?}");
    }
    challenges.last_batch = input.consumed_batches;
    if let Some((id, frames)) = challenges.verify.as_mut().filter(|(id, _)| near.iter().any(|c| c.id == *id)) {
        if *frames != u32::MAX {
            *frames += 1;
            if *frames == 30 {
                *frames = u32::MAX;
                info!("SKATE_VERIFY_CHALLENGE {id} pressed");
                pressed = true;
            }
        }
    }
    if pressed {
        match near.as_slice() {
            // One challenge: the sign-up poster first (b932, b935), with the stage and the screens switch.
            [c] if poster.available => {
                info!("SKATE_CHALLENGE poster {}", c.id);
                let saved = challenges.records.get(&c.id);
                let progression = career.as_ref().and_then(|c| c.data.as_ref()).map(|d| &d.progression);
                let lesson = challenges.tutorials.iter().find(|t| t.id == c.id);
                let view = match challenges.retail.iter().find(|r| r.id == c.id) {
                    Some(ots) => poster_view(ots, &saved, progression),
                    None if lesson.is_some() => lesson.map(|t| tutorial_poster_view(t, &saved, progression)).unwrap_or_default(),
                    None => {
                        let mut view = offer_poster_view(c, &saved, progression, career.as_ref().map(|c| c.career.team.count()));
                        add_offer_team(&mut view, c, career.as_ref().map(|c| &c.career.team), races.as_deref(), contests.as_deref(),
                            &poster, skater.animation.regular_stance(), &config.asset_root);
                        view
                    }
                };
                poster.poster = Some(Poster::new(view));
            }
            [c] => {
                info!("SKATE_CHALLENGE sign-up {}", c.id);
                signed.write(ChallengeSignUp { body: crate::trigger_volumes::PLAYER.into(), challenge: c.id.clone() });
            }
            // Without the menu stage there is no popup to pick from: the first entry starts, as a pick would.
            [c, ..] if !popups.stage_ready => {
                info!("SKATE_CHALLENGE sign-up {} (first of {}, no popup stage)", c.id, near.len());
                signed.write(ChallengeSignUp { body: crate::trigger_volumes::PLAYER.into(), challenge: c.id.clone() });
            }
            list => {
                info!("SKATE_CHALLENGE pick popup {ids:?}");
                challenges.picking = Some(list.iter().take(PICK_MAX).map(|c| c.id.clone()).collect());
                popups.engine_requests.push(pick_popup(list));
            }
        }
    }
    // The overlay (82665DA0): one challenge shows its own state and title, several the Challenge state 1 with
    // "Multiple Challenges".
    let shown = near.first().filter(|_| !pressed);
    if let Some(c) = shown {
        popups.signup_state = if near.len() == 1 { sign_up_state(c) } else { 1 };
        popups.signup_title = Some(if near.len() == 1 {
            c.title.clone().or_else(|| c.title_id.clone()).unwrap_or_else(|| c.id.clone())
        } else {
            MULTIPLE_CHALLENGES.into()
        });
    }
    let line = lines.iter().next();
    match (shown.as_ref().filter(|_| !popups.signup_ready), line) {
        (Some(c), None) => {
            let title = if near.len() > 1 { "Multiple Challenges".to_owned() } else { c.title.clone().unwrap_or_else(|| c.id.clone()) };
            commands.spawn((SignUpLine, GlobalZIndex(5), Node { position_type: PositionType::Absolute, bottom: percent(18),
                width: percent(100), justify_content: JustifyContent::Center, ..default() }))
                .with_child((Text::new(format!("D-pad Up: sign up, {title}")), TextFont { font_size: 24., ..default() },
                    TextColor(Color::WHITE)));
        }
        (None, Some(e)) => commands.entity(e).despawn(),
        _ => {}
    }
}

#[derive(Component)]
struct SignUpLine;

/// One frame of a run: events in, timers, commands out.
#[allow(clippy::too_many_arguments)]
fn update(
    mut challenges: ResMut<Challenges>,
    mut skater: ResMut<crate::physics::SkaterRuntime>,
    mut volumes: ResMut<crate::trigger_volumes::TriggerVolumes>,
    mut signed: MessageReader<ChallengeSignUp>,
    map: Res<crate::map_transition::CurrentMap>,
    mut hud: ResMut<ChallengeHudState>,
    mut central: MessageWriter<crate::hud_central::CentralMessage>,
    mut entered: MessageReader<crate::trigger_volumes::TriggerEntered>,
    mut exited: MessageReader<crate::trigger_volumes::TriggerExited>,
    time: Res<Time>,
    mut career: MessageWriter<crate::career::ChallengeResult>,
    mut markers: MessageReader<crate::ui_audio::SessionMarkerEvent>,
    config: Res<crate::config::Config>,
    extras: (Option<Res<crate::input::ControllerInput>>, Option<Res<crate::physics::GamePhysics>>, Option<ResMut<crate::camera::CameraRuntime>>, ResMut<crate::presentation_run::Presenter>, Option<Res<crate::living_world::LivingWorldSettings>>),
    mut end_dialog: ResMut<crate::end_dialog_host::EndDialogScreen>,
    reel_res: (Option<ResMut<crate::replay::Replay>>, Option<ResMut<crate::pause_man::ThePauseMan>>, Option<Res<crate::ftl_host::ChallengeTuning>>,
        Option<ResMut<crate::screen_looks::ScreenLooks>>, Option<Res<crate::world_script_runtime::WorldScriptSnapshot>>),
) {
    let (pad, physics, mut camera, mut presenter, living) = extras;
    let (mut replay, mut pause, tuning, mut looks, world_scripts) = reel_res;
    use crate::ui_audio::SessionMarkerAction;
    let marker_flags: Vec<bool> = markers.read().filter_map(|m| match m.action {
        SessionMarkerAction::Returned => Some(true),
        SessionMarkerAction::Placed => Some(false),
        _ => None,
    }).collect();
    let mut sign_ups: Vec<String> = signed.read().filter(|s| s.body == crate::trigger_volumes::PLAYER).map(|s| s.challenge.clone()).collect();
    sign_ups.extend(challenges.verify_tutorial.take());
    for id in sign_ups {
        let found = challenges.on_map(map.path.as_deref()).find(|c| c.id == id).cloned();
        let tutorial = challenges.tutorials.iter()
            .find(|t| t.id == id && map.path.as_deref().is_some_and(|p| crate::teleport_menu::same_map(p, &t.map))).cloned();
        let idle = challenges.run.is_none() && challenges.tutorial.is_none();
        match (found, tutorial) {
            (Some(c), _) if idle => start_run(&mut challenges, &mut volumes, c, graph_assets(living.as_deref(), &config)),
            (None, Some(t)) if idle => {
                info!("SKATE_TUTORIAL start {}", t.id);
                for v in t.park.iter().flat_map(|p| &p.volumes) {
                    if volumes.get(&v.id).is_none() {
                        volumes.map.push(crate::trigger_volumes::TriggerVolume::from_record(&v.volume));
                    }
                }
                let groups = crate::challenge_objectives::trick_groups(&config.asset_root);
                let mut run = crate::tutorial_run::TutorialRun::new(t, groups);
                if let Some(g) = tutorial_graph_run(&mut challenges, graph_assets(living.as_deref(), &config), &run.data.id) {
                    info!("SKATE_GRAPH_TUTORIAL {} runs on {}", run.data.id, crate::challenge_graph_tutorials::GRAPH);
                    run = run.on_graph(g);
                }
                challenges.tutorial = Some(run);
            }
            _ => info!("SKATE_CHALLENGE sign-up {id}: no own the spot or tutorial here (another host may start it)"),
        }
    }
    let banked = skater.scoring.take_banked();
    challenges.banked_this_frame = banked.clone();
    challenges.awarded_this_frame = skater.scoring.take_awarded();
    challenges.airs_this_frame = skater.scoring.take_completed_airs();
    challenges.slides_this_frame = skater.scoring.take_completed_slides();
    challenges.grinds_this_frame = skater.scoring.take_completed_grinds();
    let began = skater.scoring.take_announced();
    let done = skater.scoring.take_done();
    // taken every frame: a count left untaken piled up while no tutorial ran and reached the next one's first frame
    let pushes = skater.animation_input.take_pushes();
    challenges.tricks_done_this_frame = done.clone();
    challenges.tricks_began_this_frame = began.clone();
    challenges.markers_this_frame = marker_flags.clone();
    challenges.pushes_this_frame = pushes;
    let entered: Vec<String> = entered.read().filter(|e| e.body == crate::trigger_volumes::PLAYER).map(|e| e.volume.clone()).collect();
    let exited: Vec<String> = exited.read().filter(|e| e.body == crate::trigger_volumes::PLAYER).map(|e| e.volume.clone()).collect();
    if let Some(mut tutorial) = challenges.tutorial.take() {
        tutorial.set_park_tolerance(tuning.as_deref().map(|t| t.park).unwrap_or_default());
        let ids = |list: &[String]| list.iter().filter_map(|i| u64::from_str_radix(i, 16).ok()).collect::<Vec<_>>();
        let map_volumes: Vec<(String, u64)> =
            volumes.map.iter().filter_map(|v| Some((v.name.clone(), u64::from_str_radix(&v.id, 16).ok()?))).collect();
        challenges.tutorial_carry += time.delta_secs() * skate_core::challenges::timers::TICKS_PER_SECOND;
        let ticks = challenges.tutorial_carry as u32;
        challenges.tutorial_carry -= ticks as f32;
        let (entered_ids, exited_ids) = (ids(&entered), ids(&exited));
        let lines: Vec<(i32, bool)> = banked.iter().map(|s| (s.score, s.wiped_out)).collect();
        let feet = crate::trigger_volumes::player_points(&skater)[0];
        let raw = pad.as_ref().map(|p| p.raw_input()).unwrap_or_default();
        let grinds = challenges.grinds_this_frame.clone();
        let awarded = challenges.awarded_this_frame.clone();
        let input = crate::tutorial_run::Inputs { volumes: &map_volumes, entered: &entered_ids, exited: &exited_ids,
            banked: &lines, awarded: &awarded, ticks, teleport_pending: skater.teleport_pending(),
            distance: distance(feet, tutorial.data.start.matrix[3]), state_id: skater.physical_state_id(),
            in_sequence: skater.scoring.sequence_active(), markers: &marker_flags, tricks: &done, began: &began,
            right_stick_y: raw.right[1], triggers: raw.triggers, manual: skater.scoring.manual(),
            pushes, grinds: &grinds, pump_acceleration: skater.ground.pumping.pump_acceleration,
            pump_user: skater.ground.pumping.intentional_pumping != 0,
            grind_rail: (400..=405).contains(&skater.physical_state_id())
                .then_some(skater.player_input.grind.rail_owner).flatten()
                .and_then(|owner| physics.as_ref().and_then(|p| p.rail_guids(owner))),
            time_to_grind: {
                let air = &skater.player_input.physical.air;
                if air.flag_443 != 0 { air.collision_time_180 - air.time_in_state_176 } else { skate_core::challenges::api::NO_GRIND_TIME }
            },
            board_adjust: skater.animation_input.fields.board_adjust,
            wipeout_over: crate::challenge_objectives::wipeout_over(&skater),
            physics_teleport: crate::challenge_objectives::physics_teleport(&skater),
            bail_reset: crate::challenge_objectives::bail_reset(&skater),
            bail_pose: challenges.last_bail_pose,
            bail_score: challenges.last_bail_score.map_or(0, |s| s.total),
            bail: challenges.last_bail,
            live: crate::challenge_objectives::live_facts(&skater, &raw),
            end_choice: end_dialog.choice.take() };
        if let Some(w) = world_scripts.as_deref() {
            tutorial.world.clone_from(&w.0);
        }
        for air in &challenges.airs_this_frame {
            tutorial.record_landed_air(air);
        }
        let actions = if std::mem::take(&mut challenges.mods.abort) { tutorial.abandon(&mut presenter) } else { tutorial.step(&input, &mut presenter) };
        if std::mem::take(&mut tutorial.objective_completed) {
            crate::screen_looks::post(looks.as_deref_mut(), crate::screen_looks::Look::ObjectiveComplete);
        }
        // TeleportLocalPlayer: the locator from the tutorial's export; done once the move is no longer pending (the
        // transition end, 8257A7D8). A name the export did not resolve is logged and done at once.
        if let Ok(mut t) = presenter.teleport.lock() {
            if let Some(name) = t.request.take() {
                match tutorial.data.locators.get(&name) {
                    Some(m) => {
                        info!("SKATE_TUTORIAL presentation teleport to {name} {:?}", &m[3][..3]);
                        if let Err(e) = skater.travel_ex(*m, None, !tutorial.data.spawn_offboard) {
                            warn!("SKATE_TUTORIAL presentation teleport {e}");
                        }
                        challenges.presentation_teleport = true;
                    }
                    None => {
                        warn!("SKATE_TUTORIAL presentation teleport: no locator {name} in the export (Refresh Game Files)");
                        t.finished = true;
                    }
                }
            } else if challenges.presentation_teleport && !skater.teleport_pending() {
                challenges.presentation_teleport = false;
                t.finished = true;
            }
        }
        // The sim controller posts its rate every frame while set (8256E4F0 -> OnRequestSetSimRate, count 1).
        if let (Some(timestep), Some(camera)) = (presenter.sim_timestep(), camera.as_mut()) {
            camera.presentation_rate_requests.push(skate_core::camera::SimulationRateRequest { timestep, ticks: 1 });
        }
        let mut finished = false;
        for action in actions {
            match action {
                crate::tutorial_run::Action::Teleport { matrix, offboard } => {
                    if let Err(e) = skater.travel_ex(matrix, None, !offboard) {
                        warn!("SKATE_TUTORIAL teleport {e}");
                    }
                }
                crate::tutorial_run::Action::OpenEndDialog => {
                    let d = &mut end_dialog;
                    d.dialog.passed = true;
                    d.dialog.killed = false;
                    d.title = tutorial.data.title_id.clone();
                    if d.available {
                        info!("SKATE_CHALLENGE end dialog {:?} options {:?}", d.movie(), d.dialog.slots);
                        d.open = true;
                    } else {
                        info!("SKATE_CHALLENGE end dialog NOT RETAIL YET (no movie): continue");
                        d.choice = Some(skate_core::challenges::end_dialog::Action::Continue);
                    }
                }
                // The owned it banner (hud2/ownthespot's banner movie) shows as in own the spot; the objective HUD
                // lists the rows with DisplayInHUD by their titles (doc 42 "Tutorial HUD").
                crate::tutorial_run::Action::ShowHud(skate_core::challenges::tutorial::Hud::OwnedIt, shown) => hud.show(Component::OwnedIt, shown),
                crate::tutorial_run::Action::ShowHud(skate_core::challenges::tutorial::Hud::Objective, shown) => {
                    info!("SKATE_TUTORIAL objective HUD {shown}");
                    hud.show(Component::Objective, shown);
                    if !shown {
                        hud.activity_title = None;
                        hud.objectives.clear();
                    }
                }
                crate::tutorial_run::Action::Finished(completion) => {
                    career.write(crate::career::ChallengeResult { challenge: tutorial.data.id.clone(), completion, reactivate: tutorial.data.persistent });
                    finished = true;
                }
            }
        }
        if !finished {
            if hud.is_shown(Component::Objective) {
                let rows = tutorial.objective_rows();
                if hud.objectives != rows {
                    hud.objectives = rows;
                }
                if hud.activity_title != tutorial.data.title_id {
                    hud.activity_title = tutorial.data.title_id.clone();
                }
            }
            challenges.tutorial = Some(tutorial);
        } else {
            if let Ok(mut rules) = presenter.dropper.lock() {
                *rules = Default::default();
            }
            if end_dialog.open {
                end_dialog.open = false;
                end_dialog.dialog.close(false);
            }
        }
    }
    let mut commands = std::mem::take(&mut challenges.pending);
    let abort = std::mem::take(&mut challenges.mods.abort);
    let mut mod_events = Vec::new();
    let bails_closed = challenges.bails_closed;
    let Some(run) = challenges.run.as_mut() else { return };
    if abort {
        info!("SKATE_CHALLENGE {} abandoned from the pause menu or by a mod", run.challenge.id);
        commands.extend(run.ots.handle(Event::Abandon));
    }
    let volume_event = |id: &str, enter: bool| {
        u64::from_str_radix(id, 16).ok().map(|volume| if enter { Event::TriggerEnter { volume } } else { Event::TriggerExit { volume } })
    };
    for (id, verb) in exited.iter().map(|i| (i, "exit")).chain(entered.iter().map(|i| (i, "enter"))) {
        if let Some(v) = run.challenge.volumes().find(|v| v.id == *id) {
            info!("SKATE_CHALLENGE {} {verb} {}", run.challenge.id, v.name);
        }
    }
    for id in &exited {
        if let (Some(data), Ok(v)) = (run.objectives.data.as_mut(), u64::from_str_radix(id, 16)) {
            data.exit(v);
        }
        if let Some(e) = volume_event(id, false) {
            commands.extend(run.ots.handle(e));
        }
    }
    for id in &entered {
        if run.challenge.spots().any(|v| v.id == *id) {
            run.objectives.spot_entered = true;
        }
        if let (Some(data), Ok(v)) = (run.objectives.data.as_mut(), u64::from_str_radix(id, 16)) {
            data.enter(v);
        }
        if let Some(e) = volume_event(id, true) {
            commands.extend(run.ots.handle(e));
        }
    }
    // ownthespot_shared_mlui challenge_running: a bail stops the evaluation, its end resets the objectives (b1169).
    let state_id = skater.physical_state_id();
    if state_id == 300 && run.last_state != 300 {
        commands.extend(run.ots.handle(Event::Wipeout));
    }
    run.last_state = state_id;
    if bails_closed != run.bails_seen {
        run.bails_seen = bails_closed;
        commands.extend(run.ots.handle(Event::WipeoutOver));
    }
    let feet = crate::trigger_volumes::player_points(&skater)[0];
    let distance = distance(feet, run.challenge.location.matrix[3]);
    let inside = distance <= run.challenge.discovery_radius;
    if run.in_discovery == Some(true) && !inside {
        info!("SKATE_CHALLENGE {} left the discovery sphere ({distance:.1} m)", run.challenge.id);
        commands.extend(run.ots.handle(Event::ExitDiscovery));
    }
    run.in_discovery = Some(inside);
    run.reel.track_sequence(skater.scoring.sequence_active(), replay.as_deref());
    if run.reel.step(replay.as_deref_mut(), pause.as_deref_mut(), &config.asset_root) {
        info!("SKATE_CHALLENGE {} highlight reel complete", run.challenge.id);
        commands.extend(run.ots.handle(Event::HighlightReelComplete));
    }
    for s in banked {
        // Either event means the spot row completed, enough points or not.
        if let Some(e) = run.objectives.bank(s.score, s.wiped_out) {
            crate::screen_looks::post(looks.as_deref_mut(), crate::screen_looks::Look::ObjectiveComplete);
            info!("SKATE_CHALLENGE sequence score={} points={} requirement={}", s.score, run.objectives.points, run.objectives.requirement);
            commands.extend(run.ots.handle(e));
        }
    }
    run.tick_carry += time.delta_secs() * skate_core::challenges::timers::TICKS_PER_SECOND;
    while run.tick_carry >= 1. {
        run.tick_carry -= 1.;
        commands.extend(run.ots.tick());
    }
    let mut finished = None;
    let (mut intro_seen, mut high_score) = (false, None);
    let mut i = 0;
    while i < commands.len() {
        let command = commands[i].clone();
        i += 1;
        match command {
            // Riding in starts it where the skater is; only a restart goes back to the start.
            Command::Teleport if run.challenge.starts_in_boundary && !run.began => run.began = true,
            Command::Teleport => {
                info!("SKATE_CHALLENGE {} teleport to {} {:?} from {feet:?}", run.challenge.id, run.challenge.start.locator,
                    &run.challenge.start.matrix[3][..3]);
                if let Err(e) = skater.travel_ex(run.challenge.start.matrix, None, true) {
                    warn!("SKATE_CHALLENGE teleport {e}");
                }
            }
            // The challenge HUD movies are exported; until they run, the HUD counts as loaded at once.
            Command::CreateHud => commands.extend(run.ots.handle(Event::HudLoaded)),
            Command::AddHighlight => {
                let def = run.challenge.objectives.as_ref().and_then(|o| o.owned.first()).and_then(|o| o.highlight.as_ref()).map(|h| h.definition());
                match (def, replay.as_deref()) {
                    (Some(def), Some(r)) => {
                        // V.SequenceBeginTime: kept from the line's sequencebegin (the line has banked by now).
                        let begin = run.reel.sequence_begin;
                        let added = run.reel.add(&def, false, true, begin, r.last_time(), false, 2.0, 0.25, tuning.as_deref());
                        info!("SKATE_CHALLENGE {} highlight added={added} {:?}", run.challenge.id, run.reel.highlights.list().last());
                    }
                    _ => info!("SKATE_CHALLENGE {} no highlight definition (Refresh Game Files) or no replay", run.challenge.id),
                }
            }
            Command::RemoveAllHighlights => run.reel.highlights.clear(),
            Command::PlayHighlightReel => {
                if !run.reel.play(replay.as_deref_mut(), pause.as_deref_mut(), &config.asset_root, tuning.as_deref()) {
                    commands.extend(run.ots.handle(Event::HighlightReelComplete));
                }
            }
            Command::Evaluation(on) => run.objectives.evaluating = on,
            Command::ResetObjectives => run.objectives.reset(),
            Command::SetPointRequirement(points) => run.objectives.requirement = points + i32::from(run.challenge.beat_points),
            Command::Complete(c) => finished = Some(c),
            Command::MarkIntroSeen => intro_seen = true,
            Command::SetHighScore(points) => high_score = Some(points),
            Command::ShowHud(c, shown) => {
                if let Some(c) = hud_component(c) {
                    hud.show(c, shown);
                }
            }
            Command::StartTimerHud { .. } => hud.show(Component::Timer, true),
            Command::UpdateHud { score, target, personal_best, text } => {
                info!("SKATE_CHALLENGE {} hud score={score} target={target} best={personal_best} {text:?}", run.challenge.id);
                update_hud(&mut hud, score, target, personal_best, text);
            }
            Command::NewPersonalBestMessage => {
                mod_events.push(serde_json::json!({"name": "challenge_personal_best", "challenge": run.challenge.id,
                    "points": run.ots.personal_best()}));
                central.write(crate::hud_central::CentralMessage { style: GREEN_STYLE, ..crate::hud_central::CentralMessage::new(NEW_PERSONAL_BEST) });
            }
            // Retail ShowModifiedCentralMessage (82850770, research b852): the second central slot, off-white, 6 s,
            // not cleared when the player is back in the area.
            Command::ReturnToAreaMessage => {
                let text = run.challenge.return_to_area_message.clone().unwrap_or_else(|| RETURN_TO_AREA.into());
                central.write(crate::hud_central::CentralMessage::modified(text));
            }
            other => info!("SKATE_CHALLENGE {} {other:?}", run.challenge.id),
        }
    }
    if hud.is_shown(Component::Timer) {
        let (text, flag) = skate_core::challenges::timers::hud_text(run.ots.out_of_bounds_ticks().unwrap_or(0));
        if hud.timer_text != text || hud.timer_flag != flag {
            hud.timer_text = text;
            hud.timer_flag = flag;
        }
    }
    let (id, best) = (run.challenge.id.clone(), run.ots.personal_best());
    // Retail writes the high score as the graph asks (SetHighScore 827D1108, the graph compares first) and the tier
    // through CompleteChallenge (82C1D878, moves up only); SeenIntro through SetDiscoveryStatus (research b846).
    let records = &mut challenges.records;
    let mut changed = intro_seen && records.update(&id, |s| s.discovery = crate::challenge_records::SEEN_INTRO);
    if let Some(points) = high_score {
        changed |= records.update(&id, |s| s.high_score = points);
    }
    if let Some(completion) = finished {
        changed |= records.update(&id, |s| {
            let mut r = s.record();
            r.complete(completion);
            s.set_record(r);
        });
        let record = records.get(&id).record();
        info!("SKATE_CHALLENGE end {id} completion={completion:?} best={best} record={:?} high_score={}",
            record.completion.unwrap_or(Completion::Abandoned), record.high_score);
        mod_events.push(serde_json::json!({"name": "challenge_ended", "challenge": id, "points": best,
            "completion": completion_name(completion)}));
        career.write(crate::career::ChallengeResult { challenge: id.clone(), completion, reactivate: true });
        *hud = ChallengeHudState::default();
        if let Some(run) = challenges.run.as_mut() {
            run.reel.stop(replay.as_deref_mut(), pause.as_deref_mut());
        }
        challenges.run = None;
    }
    for e in mod_events {
        challenges.mods.event(e);
    }
    if changed {
        challenges.records.save_in_background();
    }
}

/// The completion as mods see it (`challenge_ended`, the `sdk.challenges` records).
pub(crate) fn completion_name(c: Completion) -> &'static str {
    match c {
        Completion::Abandoned => "abandoned",
        Completion::Owned => "owned",
        Completion::Killed => "killed",
    }
}

/// Ordering for the career (career.rs reads the results `update` writes).
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct CareerResultSet;

/// The Challenges opt-in (living_world/opt_ins.rs): off by default while the challenges are being built.
/// Switched off in the middle of a challenge, it stays on until that challenge ends or is quit; an own the spot run
/// is dropped at once (`switch_off`).
pub(crate) fn opted_in(
    living: Option<Res<crate::living_world::LivingWorldSettings>>,
    challenges: Option<Res<Challenges>>,
    ftl: Option<Res<crate::ftl_host::FollowTheLeader>>,
    races: Option<Res<crate::race_host::Races>>,
    contests: Option<Res<crate::contest_host::Contests>>,
) -> bool {
    living.is_some_and(|l| l.user_opt_ins.challenges)
        || challenges.is_some_and(|c| c.tutorial.is_some())
        || ftl.is_some_and(|f| f.busy())
        || races.is_some_and(|r| r.run.is_some())
        || contests.is_some_and(|c| c.run.is_some())
}

/// The opt-in switched off: the run, its HUD and the prompt go; switching back on arms the map again.
fn switch_off(
    mut commands: Commands,
    mut challenges: ResMut<Challenges>,
    mut hud: ResMut<ChallengeHudState>,
    lines: Query<Entity, With<SignUpLine>>,
) {
    if challenges.generation.is_none() {
        return;
    }
    if let Some(run) = challenges.run.take() {
        info!("SKATE_CHALLENGE {} dropped: challenges switched off", run.challenge.id);
    }
    *hud = ChallengeHudState::default();
    challenges.signing_up.clear();
    challenges.picking = None;
    challenges.generation = None;
    challenges.pending.clear();
    for e in &lines {
        commands.entity(e).despawn();
    }
}

pub(crate) fn install(app: &mut App) {
    app.init_resource::<Challenges>()
        .init_resource::<crate::presentation_run::Presenter>()
        .init_resource::<crate::end_dialog_host::EndDialogScreen>()
        .init_resource::<crate::poster_host::PosterScreen>()
        .init_resource::<ChallengeHudState>()
        .add_message::<ChallengeSignUp>()
        .add_message::<ChallengeOffer>()
        .add_systems(PreUpdate, arm.after(crate::map_transition::MapTransitionSet).run_if(opted_in))
        .add_systems(Update, switch_off.run_if(not(opted_in)))
        .add_systems(Update, fill_map_cards.before(crate::retail_menu_stage::MenuStageSet).run_if(opted_in))
        .add_systems(Update, (sign_up.after(crate::teleporters::prompt).before(crate::retail_menu_stage::MenuStageSet), update.after(crate::trigger_volumes::TriggerSet).in_set(CareerResultSet)).chain().run_if(opted_in))
        .add_systems(Update, (crate::presentation_run::tick, crate::presentation_run::play_sfx, crate::presentation_run::apply_sim_control).chain().after(CareerResultSet).run_if(opted_in))
        .add_systems(Update, crate::hud_challenge::show_callouts.after(crate::presentation_run::tick).before(crate::retail_menu_stage::MenuStageSet))
        .add_systems(Update, crate::presentation_run::captions.after(crate::presentation_run::tick).before(crate::retail_menu_stage::MenuStageSet))
        .add_systems(Startup, crate::presentation_run::load_speech);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_team_row_signs_up_only_with_enough_team_members() {
        assert!(!team_gate(Some(3), Some(2)), "the player plus one teammate is short of three");
        assert!(team_gate(Some(3), Some(3)) && team_gate(Some(2), Some(5)));
        assert!(team_gate(None, Some(1)) && team_gate(Some(3), None), "no Teams row, or no career");
    }

    #[test]
    fn only_a_landed_line_through_the_spot_counts() {
        let mut o = Objectives { requirement: 1000, evaluating: true, ..default() };
        assert_eq!(o.bank(5000, false), None);
        o.spot_entered = true;
        assert_eq!(o.bank(5000, true), None);
        assert!(!o.spot_entered);
        o.spot_entered = true;
        assert_eq!(o.bank(400, false), Some(Event::NotEnoughPoints { points: 400 }));
        o.reset();
        o.spot_entered = true;
        assert_eq!(o.bank(1200, false), Some(Event::AllObjectivesComplete { points: 1200 }));
    }

    #[test]
    fn a_challenge_can_start_by_riding_into_its_boundary() {
        let mut c = at("a", 50., 10.);
        assert!(!c.starts_at([0., 0., 0.]));
        c.starts_in_boundary = true;
        assert!(c.starts_at([0., 0., 0.]) && !c.starts_at([50., 0., 0.]));
    }

    #[test]
    fn nothing_counts_while_scoring_is_off() {
        let mut o = Objectives { requirement: 1000, spot_entered: true, ..default() };
        assert_eq!(o.bank(5000, false), None);
    }

    fn at(id: &str, x: f32, radius: f32) -> Challenge {
        let v = Volume { name: "v".into(), id: "1".into(), volume: serde_json::from_value(serde_json::json!({"id": "1", "name": "v",
            "shape": {"kind": "box", "center": [0., 0., 0.], "axes": [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
                      "half_extents": [1., 1., 1.], "fatness": 0.}})).unwrap() };
        let m = |x: f32| Start { locator: "l".into(), matrix: [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [x, 0., 0., 1.]] };
        Challenge { id: id.into(), family: "own_the_spots".into(), map: "DownTown".into(), title_id: None, title: None,
            description_id: None, description_arg: 0, objectives_enabled: false,
            boundary: v.clone(), scoring: v.clone(), spot: v, other_spots: Vec::new(), start: m(0.), location: m(x), sign_up_radius: radius,
            discovery_radius: 100., owned_points: 1000, killed_points: 1500, beat_points: false, starts_in_boundary: false,
            challenge_type: Some(9), out_of_bounds_time: None, owned_display_time: None, killed_display_time: None,
            return_to_area_message: None, objectives: None, connector: Default::default() }
    }

    #[test]
    fn own_the_spot_signs_up_in_the_ots_overlay_state() {
        let mut c = at("a", 0., 10.);
        assert_eq!(sign_up_state(&Offer::from(&c)), 5);
        c.challenge_type = Some(3);
        assert_eq!(sign_up_state(&Offer::from(&c)), 1);
        c.challenge_type = None;
        assert_eq!(sign_up_state(&Offer::from(&c)), 5, "family fallback");
    }

    #[test]
    fn every_sign_up_sphere_holding_the_skater_lists_in_retail_order() {
        let mut spot = at("s", 6., 10.);
        spot.challenge_type = Some(CREATE_A_SPOT_TYPE);
        let list: Vec<Offer> = [at("a", 0., 10.), spot, at("b", 12., 10.), at("c", 40., 10.)].iter().map(Offer::from).collect();
        let ids = |p: [f32; 3]| in_sign_up(list.iter(), p).into_iter().map(|c| c.id.as_str()).collect::<Vec<_>>();
        assert_eq!(ids([9., 0., 0.]), ["b", "a", "s"], "others reversed, create-a-spot last (b851)");
        assert_eq!(ids([20., 0., 0.]), ["b"]);
        assert!(ids([25., 0., 0.]).is_empty());
    }

    #[test]
    fn a_race_or_contest_row_offers_its_sphere_on_its_own_map_only() {
        let fields: SignUpFields = serde_json::from_value(serde_json::json!({"challenge_type": 19, "sign_up_radius": 3.0,
            "location": {"locator": "race_dwtn_01_challengeLocator_01", "matrix": [[1,0,0,0],[0,1,0,0],[0,0,1,0],[4,5,6,1]]}})).unwrap();
        let here = Some(Path::new("maps/DownTown.skate"));
        let o = fields.offer("race_dwtn_01", "races", Some("downtown"), None, None, here).unwrap();
        assert_eq!((o.location, o.sign_up_radius, sign_up_state(&o)), ([4., 5., 6., 1.], 3.0, 1));
        let list = [o];
        assert_eq!(in_sign_up(list.iter(), [5., 5., 6.]).len(), 1);
        assert!(fields.offer("race_dwtn_01", "races", Some("industrial"), None, None, here).is_none(), "another map");
        assert!(SignUpFields { location: None, ..fields.clone() }.offer("r", "races", Some("downtown"), None, None, here).is_none(),
            "an older export without the location");
    }

    #[test]
    fn several_in_range_offer_up_to_four_by_title() {
        let mut list: Vec<Challenge> = (0..6).map(|i| at(&format!("c{i}"), 0., 10.)).collect();
        list[0].title_id = Some("ID_C0_TITLE".into());
        list[1].challenge_type = Some(CREATE_A_SPOT_TYPE);
        let p = pick_popup(&list.iter().map(Offer::from).collect::<Vec<_>>());
        assert_eq!((p.title.as_str(), p.description.as_str(), p.cancelable, p.callback.as_str()),
            (MULTIPLE_CHALLENGES, "#", true, PICK_POPUP));
        assert_eq!(p.options, ["ID_C0_TITLE", CREATE_A_SPOT_LABEL, "c2", "c3"]);
    }

    #[test]
    fn the_export_loads() {
        let dir = std::env::temp_dir().join(format!("skate-challenges-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("private")).unwrap();
        let volume = serde_json::json!({"id": "0008b0cd03e38706", "name": "b",
            "shape": {"kind": "box", "center": [0., 0., 0.], "axes": [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
                      "half_extents": [1., 1., 1.], "fatness": 0.}});
        let v = serde_json::json!({"name": "b", "id": "0008b0cd03e38706", "volume": volume});
        let file = serde_json::json!({"format": "skate3rust.challenges", "version": 1, "challenges": [{
            "id": "ots_dwtn_01", "family": "own_the_spots", "map": "DownTown", "boundary": v, "scoring": v, "spot": v,
            "start": {"locator": "s", "matrix": [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [0., 0., 0., 1.]]},
            "location": {"locator": "l", "matrix": [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [0., 0., 0., 1.]]},
            "sign_up_radius": 10., "discovery_radius": 100., "owned_points": 1000, "killed_points": 1500}]});
        std::fs::write(dir.join("private/challenges.json"), file.to_string()).unwrap();
        let loaded = load(&dir).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(loaded[0].id, "ots_dwtn_01");
        let p = params(&loaded[0]).unwrap();
        assert_eq!(p.boundary, 0x0008_B0CD_03E3_8706);
        assert_eq!((p.out_of_bounds_time, p.owned_display_time, p.killed_display_time), (5.0, 3.1, 3.3), "retail defaults");
    }
}
