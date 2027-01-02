//! The pause menu while a challenge runs: Restart Challenge, View Objectives and Quit Challenge
//! (docs/hails-additions/42-challenges.md "The pause menu in a challenge").

use bevy::prelude::*;
use skate_core::menus::{facts, Cmp, Condition, EntryRef, Handler, Interceptor, MenuData, MenuRegistry, Mode, Owner, Popup, Rule, Tab};

use crate::retail_menus::RetailMenus;

/// Retail's mode 3 (vtable 82303D2C). The exported tables leave it out: its first tab is built at run time.
pub(crate) const MODE: &str = "SinglePlayerChallenge";
pub(crate) const RESTART_ITEM: &str = "RestartChallenge";
pub(crate) const OBJECTIVES_ITEM: &str = "ChallengeObjectives";
pub(crate) const QUIT_ITEM: &str = "QuitChallenge";
/// Owner prefix of the Restart and Quit handlers.
pub(crate) const CHALLENGE: &str = "challenge:";

/// What the player confirmed in the pause menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Request {
    Restart,
    Quit,
}

impl Request {
    /// The request behind an engine handler's owner name.
    pub(crate) fn of(owner: &str) -> Option<Self> {
        match owner.strip_prefix(CHALLENGE)? {
            RESTART_ITEM => Some(Self::Restart),
            QUIT_ITEM => Some(Self::Quit),
            _ => None,
        }
    }
}

/// The rows of the challenge that runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Rows {
    pub restart: bool,
    pub objectives: bool,
}

/// 8261F790: Restart unless the challenge is an own the spot (type 9), Objectives for the types whose row sets
/// 4C807B9C7F6C6F47 (films, photos, follow the leader, Hall of Meat, activities), Quit always.
pub(crate) fn running(world: &World) -> Option<Rows> {
    if let Some(c) = world.get_resource::<crate::challenges::Challenges>() {
        if c.run.is_some() {
            return Some(Rows { restart: false, objectives: false });
        }
        if c.tutorial.is_some() {
            return Some(Rows { restart: true, objectives: false });
        }
    }
    if let Some(f) = world.get_resource::<crate::ftl_host::FollowTheLeader>() {
        if f.run.is_some() || f.hom.is_some() || f.activity.is_some() {
            return Some(Rows { restart: true, objectives: true });
        }
        if f.one_up.is_some() || f.skate_game.is_some() {
            return Some(Rows { restart: true, objectives: false });
        }
    }
    let race = world.get_resource::<crate::race_host::Races>().is_some_and(|r| r.run.is_some());
    let contest = world.get_resource::<crate::contest_host::Contests>().is_some_and(|c| c.run.is_some());
    (race || contest).then_some(Rows { restart: true, objectives: false })
}

/// Tables 822059D4 and 822059F8.
fn mode() -> Mode {
    let tab = |category: &str, items: &[&str]| Tab { category: category.into(), items: items.iter().map(|i| (*i).to_owned()).collect() };
    Mode {
        key: MODE.into(),
        title: "ID_CROSSBAR_SINGLE_PLAYER_CHALLENGE_MODE_TITLE".into(),
        slots: 8,
        tabs: vec![
            tab("SinglePlayer", &[RESTART_ITEM, OBJECTIVES_ITEM, QUIT_ITEM]),
            tab("Create", &["ReplayEditor"]),
            tab("Learn", &["TrickGuide"]),
            tab("Options", &["GameSettings", "SignIn"]),
        ],
    }
}

/// Add the page to the menu tables, unless they carry one or miss its rows.
pub(crate) fn add_mode(data: &mut MenuData) {
    if data.mode(MODE).is_none() && data.item(QUIT_ITEM).is_some() {
        data.modes.push(mode());
    }
}

/// The rows' rules, questions (popups 268 and 214) and handlers.
pub(crate) fn register(registry: &mut MenuRegistry) {
    if registry.data().mode(MODE).is_none() {
        return;
    }
    let shown = |fact: &str| Condition::Rule(Rule::fact(fact, Cmp::Ne, 0.0));
    registry.set_visible(EntryRef::item(RESTART_ITEM), Owner::Retail, shown(facts::CHALLENGE_RESTART));
    registry.set_visible(EntryRef::item(OBJECTIVES_ITEM), Owner::Retail, shown(facts::CHALLENGE_OBJECTIVES));
    for (item, description) in [(RESTART_ITEM, "ID_OPTIONS_MENU_RETRY_CHALLENGE"), (QUIT_ITEM, "ID_QUIT_CHALLENGE_MESSAGE")] {
        registry.add_interceptor(EntryRef::item(item), Interceptor {
            owner: Owner::Retail,
            when: Rule::Mode(vec![MODE.into()]),
            popup: Popup {
                title: "ID_COMMON_WARNING_TITLE".into(),
                description: description.into(),
                yes: "ID_COMMON_YES".into(),
                no: "ID_COMMON_NO".into(),
            },
        });
        let owner = Owner::Engine(format!("{CHALLENGE}{item}"));
        registry.register_handler(EntryRef::item(item), Handler { owner, select: true, highlight: false, callback: None });
    }
}

/// Hand the confirmed row to the challenge that runs (8261D600 posts restartchallenge, 8261D530 abandonchallenge).
pub(crate) fn apply(world: &mut World) {
    let Some(request) = world.get_resource_mut::<RetailMenus>().and_then(|mut m| m.challenge_request.take()) else { return };
    let taken = send(world, request);
    info!("SKATE_CHALLENGE_MENU {request:?} taken={taken}");
}

fn send(world: &mut World, request: Request) -> bool {
    if let Some(mut c) = world.get_resource_mut::<crate::challenges::Challenges>()
        && c.menu_request(request)
    {
        return true;
    }
    if let Some(mut f) = world.get_resource_mut::<crate::ftl_host::FollowTheLeader>()
        && f.menu_request(request)
    {
        return true;
    }
    if let Some(run) = world.get_resource_mut::<crate::race_host::Races>().as_mut().and_then(|r| r.run.as_mut()) {
        run.menu_request(request);
        return true;
    }
    if let Some(run) = world.get_resource_mut::<crate::contest_host::Contests>().as_mut().and_then(|c| c.run.as_mut()) {
        run.menu_request(request);
        return true;
    }
    false
}

pub(crate) fn waiting(menus: Option<Res<RetailMenus>>) -> bool {
    menus.is_some_and(|m| m.challenge_request.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use skate_core::menus::{Icon, Item, MenuAction, MenuContext, Outcome};

    fn menus() -> RetailMenus {
        let item = |id: &str| Item { id: id.into(), label: id.into(), icon: Icon::Retail(id.into()), help: String::new(), sub_option_kind: -1 };
        let items = [RESTART_ITEM, OBJECTIVES_ITEM, QUIT_ITEM, "ReplayEditor", "TrickGuide", "GameSettings", "SignIn"].map(item).to_vec();
        RetailMenus::new(MenuData { items, ..Default::default() }, true)
    }

    #[test]
    fn the_page_asks_before_it_restarts_or_quits() {
        let mut m = menus();
        m.set_mode(MODE.into());
        for (item, text, request) in [
            (RESTART_ITEM, "ID_OPTIONS_MENU_RETRY_CHALLENGE", Request::Restart),
            (QUIT_ITEM, "ID_QUIT_CHALLENGE_MESSAGE", Request::Quit),
        ] {
            m.context.facts.insert(facts::CHALLENGE_RESTART.into(), 1.0);
            let entry = EntryRef::item(item);
            let Outcome::Confirm(popup) = m.act(MenuAction::Select { entry: entry.clone() }) else { panic!("{item} asks first") };
            assert_eq!(popup.description, text);
            let Outcome::Forward(Owner::Engine(name), _) = m.act(MenuAction::Confirm { entry, accepted: true }) else { panic!("{item} runs") };
            assert_eq!(Request::of(&name), Some(request));
        }
    }

    #[test]
    fn the_game_mode_comes_back_after_the_challenge() {
        let mut m = menus();
        m.set_mode("CareerPark".into());
        m.set_mode(MODE.into());
        m.set_mode(MODE.into());
        assert_eq!((m.context.mode.as_str(), m.base_mode()), (MODE, "Career"));
        m.set_mode("Career".into());
        assert_eq!((m.context.mode.as_str(), m.base_mode()), ("Career", "Career"));
    }

    #[test]
    fn restart_and_objectives_follow_the_challenge() {
        let m = menus();
        let entry = EntryRef::item(RESTART_ITEM);
        let ctx = MenuContext::new(MODE);
        assert!(!m.registry.visible(&entry, &ctx), "an own the spot has no Restart");
        assert!(m.registry.visible(&entry, &ctx.with(facts::CHALLENGE_RESTART, 1.0)));
        assert!(m.registry.visible(&EntryRef::item(QUIT_ITEM), &MenuContext::new(MODE)));
        assert!(!m.registry.visible(&EntryRef::item(OBJECTIVES_ITEM), &MenuContext::new(MODE)));
    }
}
