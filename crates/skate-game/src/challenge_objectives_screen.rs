//! FE 70 ChallengeObjectives, the View Objectives row of a challenge's pause menu: the running challenge's goals.
//! docs/hails-additions/42-challenges.md#view-objectives-fe-70

use crate::apt_vm::{Value, Vm};
use crate::challenge_objectives::ObjectiveData;
use crate::fe_language::{format_typed, retail_typed, template, NumberFormat};
use crate::ftl_host::{FtlData, FtlGroup};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use skate_core::challenge_map::ReplayTier;
use skate_core::challenges::objectives::State;
use skate_core::challenges::Completion;
use skate_core::menus::{EntryRef, Handler, MenuRegistry, Owner};
use std::collections::BTreeMap;

pub(crate) const MOVIE: &str = "source/screens/challenge/challenge_objectives";
pub(crate) const PATH: &str = "challenge/challenge_objectives.swf";
pub(crate) const TEMPLATE: &str = "ChallengeObjectives";
/// TU3 FE id 70 (disc index 68).
pub(crate) const SCREEN: &str = "ea06d18909393775";
/// The movie's mState_UpdateObjectives, posted when it has loaded (825EC800).
pub(crate) const STATE_UPDATE: i32 = 1;
/// 825BBFA8's text for a challenge without a title.
const NO_TITLE: &str = "#Missing Instance Title...";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Goal {
    /// Text id and its argument.
    pub title: Option<String>,
    pub arg: Option<String>,
    pub done: bool,
}

/// What the screen shows of the running challenge.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Page {
    pub challenge: String,
    /// Text id, or `#` and the text.
    pub title: Option<String>,
    pub owned: Vec<Goal>,
    pub killed: Vec<Goal>,
    /// Board sales for owning and for killing it (825BF2C0).
    pub rewards: (i32, i32),
    pub killable: bool,
    pub is_owned: bool,
    pub is_killed: bool,
    /// Started from the Challenge Map with "kill it" (825BF290).
    pub replay_kill: bool,
}

#[derive(Resource, Clone, Debug, Default)]
pub(crate) struct ObjectivesScreen {
    /// The screen is on top.
    pub open: bool,
    pub page: Option<Page>,
}

/// One side's live group: killed it, and the goals it lists with their states.
pub(crate) type Side<'a> = (bool, Vec<(&'a ObjectiveData, State)>);

fn side<'a>(killed: bool, rows: &'a [ObjectiveData], states: &[State], listed: &[usize]) -> Side<'a> {
    (killed, listed.iter().filter_map(|&i| Some((rows.get(i)?, *states.get(i)?))).collect())
}

pub(crate) fn sides<'a>(owned: &'a [ObjectiveData], killed: &'a [ObjectiveData], groups: &[FtlGroup]) -> Vec<Side<'a>> {
    groups
        .iter()
        .map(|g| {
            let rows = if g.killed { killed } else { owned };
            side(g.killed, rows, &g.objectives.states(), &g.objectives.listed(rows))
        })
        .collect()
}

fn goals(listed: &[(&ObjectiveData, State)]) -> Vec<Goal> {
    listed.iter().map(|(r, s)| Goal { title: r.title_id.clone(), arg: r.title_arg.clone(), done: *s == State::Complete }).collect()
}

fn page_of(data: &FtlData, sides: &[Side]) -> Page {
    let side = |killed: bool| sides.iter().find(|s| s.0 == killed).map(|(_, listed)| goals(listed)).unwrap_or_default();
    Page {
        challenge: data.id.clone(),
        title: data.title_id.clone().or_else(|| data.title.as_ref().map(|t| format!("#{t}"))),
        owned: side(false),
        killed: side(true),
        // 827CDA70: the row has a killed it group.
        killable: !data.objectives.killed.is_empty(),
        ..Default::default()
    }
}

fn page(world: &World) -> Option<Page> {
    let (data, sides) = world.get_resource::<crate::ftl_host::FollowTheLeader>()?.goals()?;
    let mut page = page_of(data, &sides);
    let id = data.id.as_str();
    let saved = world.get_resource::<crate::challenges::Challenges>().and_then(|c| c.records.get(id).record().completion);
    page.is_owned = saved == Some(Completion::Owned);
    page.is_killed = saved == Some(Completion::Killed);
    page.replay_kill = world
        .get_resource::<crate::challenge_map::ChallengeMapTravel>()
        .is_some_and(|t| t.replaying.as_ref().is_some_and(|(c, tier)| c == id && *tier == ReplayTier::Kill));
    let rewards = world
        .get_resource::<crate::career::CareerState>()
        .and_then(|c| c.data.as_ref())
        .and_then(|d| d.progression.challenge_rewards.get(id));
    page.rewards = rewards.map_or((0, 0), |r| (r.owned.sales as i32, r.killed.sales as i32));
    Some(page)
}

/// Keep the page current while a challenge's pause menu is up.
pub(crate) fn refresh(world: &mut World) {
    let page = page(world);
    if let Some(mut screen) = world.get_resource_mut::<ObjectivesScreen>()
        && screen.page != page
    {
        screen.page = page;
    }
}

pub(crate) fn paused(menus: Option<Res<crate::retail_menus::RetailMenus>>, backdrop: Option<Res<crate::fe_backdrop::FeBackdrop>>) -> bool {
    menus.is_some_and(|m| m.context.mode == crate::challenge_menu::MODE) && backdrop.is_some_and(|b| b.top_key().is_some())
}

/// The row's handler; a mod can put its own in its place.
pub(crate) fn register(registry: &mut MenuRegistry) {
    let item = crate::challenge_menu::OBJECTIVES_ITEM;
    if registry.data().item(item).is_some() {
        let owner = Owner::Engine(format!("{}{SCREEN}", crate::retail_menus::SCREEN));
        registry.register_handler(EntryRef::item(item), Handler { owner, select: true, highlight: false, callback: None });
    }
}

impl ObjectivesScreen {
    /// The natives of the movie and of its `controls/challenge_info` in mode 7.
    pub(crate) fn call(&self, vm: &mut Vm, language: &BTreeMap<String, String>, numbers: &NumberFormat, object: &str, method: &str)
        -> Result<Option<Value>, String> {
        let Some(page) = self.page.as_ref().filter(|_| self.open) else { return Ok(None) };
        Ok(Some(match (object, method) {
            // The control also fills its own header, which the screen hides.
            ("Mission", "GetTitle") | ("SignUpPoster", "GetSignUpTitle") => Value::Text(match &page.title {
                Some(id) if id.starts_with('#') => id.clone(),
                Some(id) => format!("#{}", template(language, id)),
                None => NO_TITLE.into(),
            }),
            // 825BF358: [owned side, killed side, owned board sales, killed board sales], a side = [count, text, done, ...].
            ("Mission", "GetCurrentChallengeObjectives") => {
                let mut side = |goals: &[Goal]| -> Result<Value, String> {
                    let mut values = vec![Value::Number(goals.len() as f64)];
                    for g in goals {
                        values.extend([Value::Text(goal_text(g, language, numbers)), Value::Bool(g.done)]);
                    }
                    Ok(Value::Object(vm.array(values)?))
                };
                let (owned, killed) = (side(&page.owned)?, side(&page.killed)?);
                let rewards = [page.rewards.0, page.rewards.1].map(|n| Value::Number(n.into()));
                Value::Object(vm.array([owned, killed].into_iter().chain(rewards).collect())?)
            }
            ("Mission", "IsCurrentChallengeKillable") => Value::Bool(page.killable),
            ("Mission", "IsCurrentChallengeOwned") => Value::Bool(page.is_owned),
            ("Mission", "IsCurrentChallengeKilled") => Value::Bool(page.is_killed),
            ("Mission", "IsCurrentChallengeOwnedReplay") => Value::Number(if page.replay_kill { 1.0 } else { 0.0 }),
            _ => return Ok(None),
        }))
    }
}

/// The objective's own text (82C726E8), the one the objective HUD shows.
fn goal_text(goal: &Goal, language: &BTreeMap<String, String>, numbers: &NumberFormat) -> String {
    let Some(id) = &goal.title else { return crate::objective_titles::NOT_VALID.into() };
    let text = template(language, id);
    match &goal.arg {
        Some(arg) => format!("#{}", format_typed(numbers, text, std::slice::from_ref(arg), |kind, a| retail_typed(numbers, kind, a))),
        None => format!("#{text}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skate_core::menus::{MenuAction, MenuContext, Outcome};

    fn row(title: &str, arg: Option<&str>) -> ObjectiveData {
        serde_json::from_value(serde_json::json!({"key": title, "condition": null, "title_id": title, "title_arg": arg})).unwrap()
    }

    fn data() -> FtlData {
        let start = serde_json::json!({"locator": "s", "matrix": [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]]});
        let mut data: FtlData = serde_json::from_value(serde_json::json!({
            "id": "made_up", "title_id": "ID_T", "start": start, "objectives": {"owned": [], "killed": []}
        }))
        .unwrap();
        data.objectives.owned = vec![row("ID_POINTS", Some("1500")), row("ID_GAP", None), row("ID_HIDDEN", None), row("ID_MASTER", None)];
        data.objectives.owned[2].display_in_hud = false;
        data.objectives.owned[3].master = true;
        data.objectives.killed = vec![row("ID_KILL", None)];
        data
    }

    fn sides_of(data: &FtlData) -> [Side<'_>; 2] {
        lingering_sides(data, &[])
    }

    fn lingering_sides<'a>(data: &'a FtlData, lingers: &[u32]) -> [Side<'a>; 2] {
        let of = |killed: bool, rows: &'a [ObjectiveData], states: &[State]| {
            side(killed, rows, states, &crate::challenge_objectives::listed(rows, states, lingers, &data.listing.into()))
        };
        [
            of(false, &data.objectives.owned, &[State::Complete, State::Active, State::Active, State::Active]),
            of(true, &data.objectives.killed, &[State::Armed]),
        ]
    }

    fn language() -> BTreeMap<String, String> {
        [("ID_T", "The Gap"), ("ID_POINTS", "Score {0:i}"), ("ID_GAP", "Clear it"), ("ID_KILL", "Clear it twice")]
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .into()
    }

    fn list(vm: &Vm, value: &Value, count: usize) -> Vec<Value> {
        let Value::Object(id) = value else { panic!("an array") };
        (0..count).map(|i| vm.get(*id, &i.to_string())).collect()
    }

    #[test]
    fn the_natives_list_both_sides_with_their_state() {
        let data = data();
        let mut page = page_of(&data, &sides_of(&data));
        page.rewards = (100, 250);
        let screen = ObjectivesScreen { open: true, page: Some(page) };
        let (mut vm, language, numbers) = (Vm::new(), language(), NumberFormat::default());
        let call = |vm: &mut Vm, m: &str| screen.call(vm, &language, &numbers, "Mission", m).unwrap().unwrap();
        let text = |t: &str| Value::Text(t.into());
        assert_eq!(call(&mut vm, "GetTitle"), text("#The Gap"));
        let all = call(&mut vm, "GetCurrentChallengeObjectives");
        let all = list(&vm, &all, 4);
        assert_eq!(all[2..], [Value::Number(100.0), Value::Number(250.0)]);
        let points = format!("#Score {}", numbers.int(1500));
        assert_eq!(list(&vm, &all[0], 5), [Value::Number(2.0), text(&points), Value::Bool(true), text("#Clear it"), Value::Bool(false)]);
        assert_eq!(list(&vm, &all[1], 3), [Value::Number(1.0), text("#Clear it twice"), Value::Bool(false)]);
        assert_eq!(call(&mut vm, "IsCurrentChallengeKillable"), Value::Bool(true));
        assert_eq!(call(&mut vm, "IsCurrentChallengeKilled"), Value::Bool(false));
        assert_eq!(call(&mut vm, "IsCurrentChallengeOwnedReplay"), Value::Number(0.0));
    }

    #[test]
    fn a_challenge_without_a_killed_group_lists_one_side() {
        let mut data = data();
        data.objectives.killed.clear();
        let page = page_of(&data, &sides_of(&data)[..1]);
        assert!(!page.killable && page.killed.is_empty());
        assert_eq!(page.owned.len(), 2);
    }

    #[test]
    fn the_rows_state_mask_drops_finished_goals() {
        let mut data = data();
        data.listing.objective_states = 0x16;
        data.listing.objective_linger_states = 0x1E;
        let titles = |lingers: &[u32]| {
            page_of(&data, &lingering_sides(&data, lingers)).owned.into_iter().map(|g| (g.title.unwrap(), g.done)).collect::<Vec<_>>()
        };
        assert_eq!(titles(&[]), [("ID_GAP".to_owned(), false)]);
        assert_eq!(titles(&[1]), [("ID_POINTS".to_owned(), true), ("ID_GAP".to_owned(), false)], "it stays while its change lingers");
    }

    #[test]
    fn a_closed_screen_answers_nothing() {
        let screen = ObjectivesScreen { open: false, page: Some(Page::default()) };
        assert!(screen.call(&mut Vm::new(), &BTreeMap::new(), &NumberFormat::default(), "Mission", "GetTitle").unwrap().is_none());
    }

    #[test]
    fn the_row_opens_the_screen() {
        let item = crate::challenge_menu::OBJECTIVES_ITEM;
        let row = skate_core::menus::Item {
            id: item.into(),
            label: item.into(),
            icon: skate_core::menus::Icon::Retail("profile".into()),
            help: String::new(),
            sub_option_kind: -1,
        };
        let quit = skate_core::menus::Item { id: crate::challenge_menu::QUIT_ITEM.into(), ..row.clone() };
        let mut menus = crate::retail_menus::RetailMenus::new(skate_core::menus::MenuData { items: vec![row, quit], ..Default::default() }, true);
        assert!(!menus.registry.has_handler(&EntryRef::item(item)));
        register(&mut menus.registry);
        menus.context = MenuContext::new(crate::challenge_menu::MODE).with(skate_core::menus::facts::CHALLENGE_OBJECTIVES, 1.0);
        let Outcome::Forward(Owner::Engine(name), _) = menus.act(MenuAction::Select { entry: EntryRef::item(item) }) else { panic!("opens") };
        assert_eq!(name.strip_prefix(crate::retail_menus::SCREEN), Some(SCREEN));
    }

    #[test]
    #[ignore = "requires private menu movies"]
    fn the_disc_movie_shows_the_goals() {
        let root = std::path::PathBuf::from(std::env::var_os("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT"));
        let set = crate::retail_menu_movies::RetailMenuMovies::read(&root.join("private/menu-movies")).unwrap();
        let (tables, loaded) = crate::retail_menus::read(&root);
        assert!(loaded, "menu tables");
        let registry = crate::retail_menus::RetailMenus::new(tables, true).registry;
        let (context, language) = (MenuContext::new(crate::challenge_menu::MODE), language());
        let data = data();
        let draws = |killed: bool, open: bool| {
            let mut game = crate::crossbar_host::FrontEnd::new(&registry, &context, &language);
            let page = page_of(&data, &sides_of(&data)[..if killed { 2 } else { 1 }]);
            game.objectives = ObjectivesScreen { open: true, page: Some(Page { killable: killed, ..page }) };
            let mut stage = crate::apt_stage::Stage::new(&game).unwrap();
            stage.load_root("source/screens/main", &set.movies, &mut game).unwrap();
            for _ in 0..4 {
                stage.update(16.0, &set.movies, &mut game).unwrap();
            }
            if open {
                let text = |t: &str| Value::Text(t.into());
                let before = game.calls.len();
                stage.call_path("_global.ScreenManager.RegisterTemplate", vec![text(TEMPLATE)], &mut game).unwrap();
                let args = [format!("{MOVIE}.swf").as_str(), "screen", "0", TEMPLATE].map(text).to_vec();
                stage.call_path("_global.ScreenManager.OpenScreen", args, &mut game).unwrap();
                let mut shown = false;
                for frame in 0..120 {
                    stage.update(16.0, &set.movies, &mut game).unwrap();
                    if !shown && (frame > 30 || game.calls.iter().any(|c| c == "Game.OnScreenLoaded(600)")) {
                        shown = true;
                        stage.call_path("_global.ScreenManager.ShowScreen", vec![text("600"), text("true")], &mut game).unwrap();
                        let state = vec![text("600"), Value::Text(STATE_UPDATE.to_string())];
                        stage.call_path("_global.ScreenManager.SetScreenState", state, &mut game).unwrap();
                    }
                }
                let ours = |c: &&String| c.starts_with("Mission.") || c.starts_with("SignUpPoster.");
                assert_eq!(game.calls.iter().skip(before).filter(ours).collect::<Vec<_>>(), Vec::<&String>::new(), "every native is answered");
            }
            stage.draw(|key, movie| set.scene(key, movie)).unwrap().len()
        };
        let (closed, owned, both) = (draws(false, false), draws(false, true), draws(true, true));
        assert!(owned > closed + 4, "the page shows ({closed} -> {owned})");
        assert!(both > owned, "the killed it side adds its rows ({owned} -> {both})");
    }
}
