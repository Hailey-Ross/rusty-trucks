//! The sign-up poster's natives (FE screen 0x1B page 0, movie state 20; research b932 §2). Rules: skate-core
//! `challenges::poster`. Details: docs/hails-additions/42-challenges.md#change-the-sign-up-poster-challengesposterrs
use crate::apt_vm::{Value, Vm};
use bevy::prelude::Resource;
use crate::fe_language::{format_string, format_typed, teammate_text, template, Arg, NumberFormat};
use skate_core::challenges::poster::{Mate, Outcome, Page, Poster, PosterView, TeamPick, Title};
use std::collections::BTreeMap;

/// The teammates picked for a challenge, by character key, in slot order. Empty = the defaults ride. A retry keeps it;
/// the next poster's start or a sign-up from the map replaces it (doc 42 "Pick Teammates").
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TeamSelection {
    pub challenge: String,
    pub characters: Vec<String>,
}

impl TeamSelection {
    /// The teammates to seat for `challenge`: the picks, then the joined ones not picked.
    pub fn riders(&self, challenge: &str, joined: Vec<String>) -> Vec<String> {
        if self.challenge != challenge || self.characters.is_empty() {
            return joined;
        }
        let rest = joined.into_iter().filter(|j| !self.characters.contains(j));
        self.characters.iter().cloned().chain(rest).collect()
    }
}

/// The joined career teammates' character keys, in member order.
pub(crate) fn joined(team: &skate_core::career::team::Team) -> Vec<String> {
    team.teammates.iter().filter(|t| t.joined).map(|t| t.character.clone()).collect()
}

/// A Teams row's riders on its poster. `defaults`: the player's team slots (8256D4F0); `name`: a character's name.
pub(crate) fn add_team(view: &mut PosterView, gvr: bool, team: Option<&skate_core::career::team::Team>, defaults: Vec<String>,
    name: impl Fn(&str) -> String) {
    let mates: Vec<Mate> = team.into_iter().flat_map(|t| &t.teammates).filter(|t| t.joined)
        .map(|t| Mate { character: t.character.clone(), name: format!("#{}", t.name) }).collect();
    let defaults = defaults.into_iter().map(|c| {
        mates.iter().find(|m| m.character == c).cloned().unwrap_or_else(|| Mate { name: name(&c), character: c })
    }).collect();
    view.teammates = team.is_some() && !gvr;
    view.team = Some(TeamPick::new(team.map(|t| t.name.clone()).unwrap_or_default(), mates, defaults));
}

/// The poster between the sign-up and the menu stage: the sign-up opens it, the stage shows it and takes A / B, the
/// sign-up takes the outcome.
#[derive(Resource, Default)]
pub(crate) struct PosterScreen {
    pub poster: Option<Poster>,
    pub outcome: Option<Outcome>,
    /// Who rides beside the player in the challenge last started from a poster.
    pub selection: TeamSelection,
    /// Mods' picks by mod id, newest last (doc 43 "Team picks from a mod").
    pub mod_picks: Vec<(String, TeamSelection)>,
    /// The stage has the poster movie and the screens switch is on; without it the sign-up starts at once.
    pub available: bool,
}

impl PosterScreen {
    /// The teammates to seat for `challenge`: the player's own picks, else the newest mod's, else the joined ones.
    pub fn riders(&self, challenge: &str, joined: Vec<String>) -> Vec<String> {
        let player = Some(&self.selection).filter(|s| s.challenge == challenge && !s.characters.is_empty());
        match player {
            Some(s) => s.riders(challenge, joined),
            None => self.default_riders(challenge, joined),
        }
    }

    /// The riders a new poster lists before the player picks: the newest mod's, else the joined ones.
    pub fn default_riders(&self, challenge: &str, joined: Vec<String>) -> Vec<String> {
        match self.mod_picks.iter().rev().map(|(_, s)| s).find(|s| s.challenge == challenge) {
            Some(s) => s.riders(challenge, joined),
            None => joined,
        }
    }

    /// Set (empty: drop) mod `owner`'s picks for `challenge`.
    pub fn set_mod_picks(&mut self, owner: &str, challenge: &str, characters: Vec<String>) {
        self.mod_picks.retain(|(o, s)| o != owner || s.challenge != challenge);
        if !characters.is_empty() {
            self.mod_picks.push((owner.to_owned(), TeamSelection { challenge: challenge.to_owned(), characters }));
        }
    }

    /// A face button on the shown poster (2 = A, 3 = B); closes it on Start / Cancel.
    pub fn press(&mut self, key: u8) -> Option<Outcome> {
        let outcome = self.poster.as_mut()?.press(key);
        if outcome == Outcome::Ignored {
            return None;
        }
        // a page switch keeps the screen open (825ED410 posts the state)
        if let Outcome::State(_) = outcome {
            return Some(outcome);
        }
        let poster = self.poster.take();
        if let (Outcome::Start(challenge), Some(p)) = (&outcome, poster) {
            self.selection = TeamSelection { challenge: challenge.clone(), characters: p.view.team.map(|t| t.picks()).unwrap_or_default() };
        }
        self.outcome = Some(outcome.clone());
        Some(outcome)
    }
}

/// The open poster; Mission.* natives are answered only by name, so the end dialog's stay its own.
#[derive(Clone, Default)]
pub struct PosterHost {
    pub poster: Poster,
    /// Names for the TEAMMATE text type (`CareerProfile::teammates`).
    pub teammates: Vec<String>,
}

/// The localized text as a literal (`#` + text): the movies show text natives as is (laptop run 2026-11-07 showed `#`
/// + id as the raw id).
fn text(id: Option<&str>, language: &BTreeMap<String, String>) -> Value {
    Value::Text(id.map(|t| format!("#{}", template(language, t))).unwrap_or_default())
}

/// A title localized with its argument, printed with "%d" / "%i" first (825C2018 / 8264D130; the substitution itself is
/// inferred, b947), or the id for the movie to resolve.
fn title(t: Option<&Title>, language: &BTreeMap<String, String>, numbers: &NumberFormat) -> Value {
    match t {
        Some(Title { id, arg: Some(n) }) => Value::Text(format!("#{}", format_string(numbers, template(language, id), &[Arg::Text(n.to_string())]))),
        Some(Title { id, arg: None }) => text(Some(id), language),
        None => Value::Text(String::new()),
    }
}

/// The description through the typed path (825C2018 -> 8290C9A0): its argument names a teammate on the anywhere
/// photo / film challenges (`{N:TEAMMATE}`, b977).
fn description(t: Option<&Title>, language: &BTreeMap<String, String>, numbers: &NumberFormat, teammates: &[String]) -> Value {
    match t {
        Some(Title { id, arg: Some(n) }) => {
            let unknown = template(language, "ID_COMMON_UNKNOWN");
            let typed = |kind: &str, a: &str| (kind == "TEAMMATE").then(|| teammate_text(a, teammates, unknown));
            Value::Text(format!("#{}", format_typed(numbers, template(language, id), &[n.to_string()], typed)))
        }
        other => title(other, language, numbers),
    }
}

fn number(args: &[Value], i: usize) -> Option<f64> {
    match args.get(i) {
        Some(Value::Number(n)) => Some(*n),
        _ => None,
    }
}

fn flag(args: &[Value], i: usize) -> bool {
    match args.get(i) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => *n != 0.0,
        _ => false,
    }
}

impl PosterHost {
    pub fn call(&mut self, vm: &mut Vm, language: &BTreeMap<String, String>, numbers: &NumberFormat, object: &str, method: &str,
        args: &[Value]) -> Result<Option<Value>, String> {
        let view = &self.poster.view;
        let objectives = |killed: bool| if killed { &view.objectives_killed } else { &view.objectives_owned };
        Ok(Some(match (object, method) {
            ("SignUpPoster", "GetSignUpTitle") | ("HUDComponents", "SignUp_GetChallengeTitle") => text(view.title_id.as_deref(), language),
            ("SignUpPoster", "GetSignUpDescription") => description(view.description.as_ref(), language, numbers, &self.teammates),
            ("SignUpPoster", "CanSignUpToChallenge") => Value::Bool(view.can_sign_up),
            ("SignUpPoster", "GetCICMenuOptions") => {
                let items = self.poster.option_texts().into_iter().map(|t| if t.starts_with('#') { Value::Text(t) } else { text(Some(&t), language) }).collect();
                Value::Object(vm.array(items)?)
            }
            ("SignUpPoster", "SetCICMenuOptionIndex") => {
                self.poster.set_index(number(args, 0).filter(|n| *n >= 0.0).unwrap_or(0.0) as usize);
                Value::Undefined
            }
            ("SignUpPoster", "GetCICMenuOptionIndex") => Value::Number(self.poster.index() as f64),
            // The lot list (825C19A8 / 825C1928 / 825C1978, b1089): [texts, statuses] and the cursor.
            ("SignUpPoster", "GetOTLActivitiesChunk") => {
                let (texts, statuses) = self.poster.lot_chunk();
                let texts = texts.iter().map(|t| text(Some(t), language)).collect();
                let statuses = statuses.into_iter().map(|s| Value::Number(s as f64)).collect();
                let (texts, statuses) = (Value::Object(vm.array(texts)?), Value::Object(vm.array(statuses)?));
                Value::Object(vm.array(vec![texts, statuses])?)
            }
            ("SignUpPoster", "SetSortedOTLActivityIndex") => {
                bevy::log::info!("RETAIL_MENUS lot list cursor {:?}", args.first());
                self.poster.set_lot_index(number(args, 0).filter(|n| *n >= 0.0).unwrap_or(0.0) as usize);
                Value::Undefined
            }
            // Screen vt+0x48 825ED218: every row is enabled outside page 3 (the teammate pick).
            ("Game", "OnMenuGetItemEnabled") => Value::Bool(match view.team.as_ref().filter(|_| self.poster.page == Page::PickTeammates) {
                Some(t) => t.row_enabled(number(args, 1).filter(|n| *n >= 0.0).unwrap_or(0.0) as usize),
                None => true,
            }),
            ("Game", "OnMenuHilight") if self.poster.page == Page::PickTeammates => {
                self.poster.set_teammate_row(number(args, 1).filter(|n| *n >= 0.0).unwrap_or(0.0) as usize);
                Value::Undefined
            }
            // 825BFF98: the member's index, on the poster and on the Challenge Map's page (arg 0).
            ("Mission", "SetTeammateMenuIndex") => {
                if let Some(i) = number(args, 1).filter(|n| *n >= 0.0) {
                    self.poster.set_teammate_row(i as usize + 1);
                }
                Value::Undefined
            }
            ("Mission", "GetTeammateSelectionIndex") => Value::Number(view.team.as_ref().map_or(0, TeamPick::picked) as f64),
            ("TeammateSelect", "GetTeamName") => Value::Text(view.team.as_ref().map(|t| t.team_name.clone()).unwrap_or_default()),
            ("TeammateSelect", "GetNumTeammatesForChallenge") => Value::Number(view.team.as_ref().map_or(0, TeamPick::slots) as f64),
            // [count, name, ...]: the page puts '#' before a name, the poster's rider list shows it as is.
            ("TeammateSelect", "GetAvailableTeammates") => {
                let mates = view.team.as_ref().map(|t| t.mates.as_slice()).unwrap_or_default();
                let names = mates.iter().map(|m| Value::Text(m.name.trim_start_matches('#').into()));
                Value::Object(vm.array(std::iter::once(Value::Number(mates.len() as f64)).chain(names).collect())?)
            }
            ("TeammateSelect", "GetSelectedTeammates") => {
                let mates = view.team.as_ref().map(TeamPick::selected).unwrap_or_default();
                let names = mates.iter().map(|m| if m.name.starts_with('#') { Value::Text(m.name.clone()) } else { text(Some(&m.name), language) });
                Value::Object(vm.array(std::iter::once(Value::Number(mates.len() as f64)).chain(names).collect())?)
            }
            ("SignUpPoster", "GetSortedOTLActivityIndex") => Value::Number(self.poster.lot.as_ref().map_or(0, |l| l.index) as f64),
            ("SignUpPoster", "IsCompetitorChallenge") => Value::Bool(false),
            ("SignUpPoster", "GetCompetitors") => Value::Object(vm.array(Vec::new())?),
            // Arg 0 (isInMap) is true from the Challenge Map's page.
            ("Mission", "IsDescriptionEnabled") => Value::Bool(view.description.as_ref().is_some_and(|d| !d.id.is_empty())),
            ("Mission", "IsObjectivesEnabled") => Value::Bool(view.objectives_enabled),
            ("Mission", "IsChallengeKillable") => Value::Bool(view.killable),
            ("Mission", "IsChallengeOwned") => Value::Bool(view.owned),
            ("Mission", "IsChallengeKilled") => Value::Bool(view.killed),
            ("Mission", "GetBoardSalesReward") => Value::Number(if flag(args, 1) { view.rewards.1 } else { view.rewards.0 } as f64),
            ("Mission", "GetCoopBoardSaleBonusReward") => Value::Number(view.rewards.2 as f64),
            ("Mission", "AreRewardsShownForChallenge") => Value::Bool(view.rewards_shown),
            // 825BFE48: the row's Teams field.
            ("Mission", "ShowCareerTeammates") => Value::Bool(view.team.is_some()),
            ("Mission", "IsCompetitorsEnabled") => Value::Bool(false),
            ("Mission", "HasUnlockedEnoughTeammatesForChallenge") => Value::Bool(view.can_sign_up),
            ("HUDComponents", "SignUp_GetNumObjectives") => Value::Number(objectives(flag(args, 0)).len() as f64),
            ("HUDComponents", "SignUp_GetObjectiveTitle") => {
                let i = number(args, 0).filter(|n| *n >= 0.0).map_or(usize::MAX, |n| n as usize);
                title(objectives(flag(args, 1)).get(i), language, numbers)
            }
            _ => return Ok(None),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skate_core::career::team::Team;

    fn team_view(joined: usize) -> PosterView {
        let mut team = Team::default();
        for _ in 0..joined {
            team.unlock_teammate();
        }
        for (i, t) in team.teammates.iter_mut().enumerate() {
            t.name = format!("Mate{}", i + 1);
        }
        let mut view = PosterView { challenge_id: "street_dwtn_01".into(), can_sign_up: true, ..PosterView::default() };
        add_team(&mut view, false, Some(&team), vec!["teammate_01".into(), "teammate_02".into()], |c| c.to_owned());
        view
    }

    #[test]
    fn the_teammate_natives_list_the_joined_members_and_the_picks_reach_the_start() {
        let mut host = PosterHost { poster: Poster::new(team_view(3)), teammates: Vec::new() };
        let mut vm = Vm::new();
        let (language, numbers) = (BTreeMap::new(), NumberFormat::default());
        let mut call = |host: &mut PosterHost, o: &str, m: &str, args: &[Value]| host.call(&mut vm, &language, &numbers, o, m, args).unwrap().unwrap();
        let n = |v: f64| Value::Number(v);
        assert_eq!(call(&mut host, "TeammateSelect", "GetNumTeammatesForChallenge", &[]), n(2.0));
        assert_eq!(call(&mut host, "TeammateSelect", "GetTeamName", &[]), Value::Text("MyTeamName".into()));
        assert!(matches!(call(&mut host, "TeammateSelect", "GetAvailableTeammates", &[]), Value::Object(_)));
        assert_eq!(host.poster.view.team.as_ref().unwrap().mates.iter().map(|m| m.character.as_str()).collect::<Vec<_>>(),
            ["teammate_01", "teammate_02", "teammate_03"], "member 4 has not joined");
        call(&mut host, "SignUpPoster", "SetCICMenuOptionIndex", &[n(1.0)]);
        let mut screen = PosterScreen { poster: Some(host.poster.clone()), ..Default::default() };
        assert_eq!(screen.press(2), Some(Outcome::State(30)));
        host.poster = screen.poster.clone().unwrap();
        assert_eq!(call(&mut host, "Game", "OnMenuGetItemEnabled", &[n(0.0), n(0.0)]), Value::Bool(false), "the team name header");
        call(&mut host, "Game", "OnMenuHilight", &[n(0.0), n(3.0)]);
        screen.poster = Some(host.poster.clone());
        assert_eq!(screen.press(2), None, "the key goes on to the movie");
        host.poster = screen.poster.clone().unwrap();
        assert_eq!(call(&mut host, "Mission", "GetTeammateSelectionIndex", &[Value::Bool(false)]), n(1.0));
        assert_eq!(call(&mut host, "Game", "OnMenuGetItemEnabled", &[n(0.0), n(3.0)]), Value::Bool(false), "picked");
        call(&mut host, "Mission", "SetTeammateMenuIndex", &[Value::Bool(false), n(0.0)]);
        screen.poster = Some(host.poster.clone());
        assert_eq!(screen.press(2), Some(Outcome::State(20)));
        screen.poster.as_mut().unwrap().set_index(0);
        assert_eq!(screen.press(2), Some(Outcome::Start("street_dwtn_01".into())));
        assert_eq!(screen.selection.characters, ["teammate_03", "teammate_01"]);
        let joined = || vec!["teammate_01".to_string(), "teammate_02".into(), "teammate_03".into()];
        assert_eq!(screen.selection.riders("street_dwtn_01", joined()), ["teammate_03", "teammate_01", "teammate_02"]);
        assert_eq!(screen.selection.riders("race_dwtn_01", joined()), joined(), "another challenge seats the defaults");
    }

    #[test]
    fn a_goofy_vs_regular_row_shows_its_riders_without_the_pick_entry() {
        let mut view = PosterView { can_sign_up: true, ..PosterView::default() };
        add_team(&mut view, true, Some(&Team::default()), vec!["busenitz".into()], |c| format!("ID_{c}"));
        assert!(!view.teammates);
        assert_eq!(view.team.unwrap().selected()[0].name, "ID_busenitz");
    }

    #[test]
    fn natives_answer_from_the_view() {
        let view = PosterView {
            challenge_id: "photo_dwtn_01".into(),
            title_id: Some("ID_PHOTO_DWTN_01".into()),
            can_sign_up: true,
            coop: true,
            rewards: (100, 250, 50),
            objectives_owned: vec![Title { id: "ID_OBJ_A".into(), arg: None }, Title { id: "ID_OBJECTIVE_BEAT_SCORE".into(), arg: Some(1000) }],
            ..PosterView::default()
        };
        let mut host = PosterHost { poster: Poster::new(view), teammates: Vec::new() };
        let mut vm = Vm::new();
        let language = BTreeMap::from([("ID_OBJECTIVE_BEAT_SCORE".to_string(), "Beat {0:i}".to_string())]);
        let numbers = NumberFormat::default();
        let mut call = |o: &str, m: &str, args: &[Value]| host.call(&mut vm, &language, &numbers, o, m, args).unwrap().unwrap();
        assert_eq!(call("SignUpPoster", "GetSignUpTitle", &[]), Value::Text("#ID_PHOTO_DWTN_01".into()), "an id without text stays the id");
        assert_eq!(call("Mission", "GetBoardSalesReward", &[Value::Bool(false), Value::Bool(true)]), Value::Number(250.0));
        assert_eq!(call("HUDComponents", "SignUp_GetNumObjectives", &[Value::Bool(false)]), Value::Number(2.0));
        assert_eq!(call("HUDComponents", "SignUp_GetObjectiveTitle", &[Value::Number(1.0), Value::Bool(false)]), Value::Text("#Beat 1000".into()));
        assert_eq!(call("HUDComponents", "SignUp_GetObjectiveTitle", &[Value::Number(0.0), Value::Bool(false)]), Value::Text("#ID_OBJ_A".into()));
        call("SignUpPoster", "SetCICMenuOptionIndex", &[Value::Number(1.0)]);
        assert_eq!(call("SignUpPoster", "GetCICMenuOptionIndex", &[]), Value::Number(2.0), "entry 1 without teammates is co-op");
        assert!(host.call(&mut vm, &language, &numbers, "Mission", "GetNumEndMissionOptions", &[]).unwrap().is_none(), "the end dialog's natives stay its own");
    }

    #[test]
    fn the_lot_list_natives_move_the_cursor_and_answer_the_chunk() {
        use skate_core::challenges::poster::{LotList, LotRow};
        let rows = vec![LotRow { text_id: "ID_CHALLENGE_TYPE_GAP".into(), status: 2, activity: None },
            LotRow { text_id: "ID_A".into(), status: 0, activity: Some(("otl_a".into(), PosterView::default())) }];
        let mut host = PosterHost { poster: Poster::lot(LotList { rows, ..LotList::default() }), teammates: Vec::new() };
        let mut vm = Vm::new();
        let (language, numbers) = (BTreeMap::new(), NumberFormat::default());
        let mut call = |o: &str, m: &str, args: &[Value]| host.call(&mut vm, &language, &numbers, o, m, args).unwrap().unwrap();
        assert!(matches!(call("SignUpPoster", "GetOTLActivitiesChunk", &[]), Value::Object(_)));
        call("SignUpPoster", "SetSortedOTLActivityIndex", &[Value::Number(1.0)]);
        assert_eq!(call("SignUpPoster", "GetSortedOTLActivityIndex", &[]), Value::Number(1.0));
        assert_eq!(host.poster.lot.as_ref().map(|l| l.index), Some(1));
        assert_eq!(host.call(&mut vm, &language, &numbers, "Game", "OnMenuGetItemEnabled", &[Value::Number(0.0), Value::Number(0.0)]).unwrap(), Some(Value::Bool(true)));
    }
}
