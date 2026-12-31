//! The Challenge Map screen's natives (FEChallengeMap 8264A8A8, b255) and picker callbacks (b256).
//! Details: docs/hails-additions/31-retail-menus.md#challenge-map-host
use crate::apt_vm::{to_integer, Value, Vm};
use skate_core::challenge_map::{Action, ChallengeMapState, Pick};
use skate_core::challenges::poster::{Poster, PosterView};
use skate_core::menus::{EntryKind, MenuContext, MenuRegistry};

#[derive(Clone, Default)]
pub struct ChallengeMapHost {
    /// The map markers to draw (icon, map pixels from the center, highlighted), refreshed after each update while open.
    pub markers: Vec<(String, [f32; 2], bool)>,
    /// The map clip's translation on screen (MapRenderComponent's origin, retail `0x830B8600` = row 3 of the matrix
    /// the render callback `825D4390` writes; b282), set while drawing: markers and the cursor sit at origin + point.
    pub origin: [f32; 2],
    pub state: ChallengeMapState,
    /// The screen is on top of the stack (the picker callbacks are ours).
    pub open: bool,
    /// Screen states to post to the movie, in order.
    pub states: Vec<i32>,
    /// An option the player confirmed, for the stage to dispatch.
    pub selected: Option<Pick>,
    /// "Own it or kill it?" is to be asked, for the stage to show.
    pub ask: bool,
    /// B at the root asked to close the screen.
    pub close: bool,
    /// Each challenge's objective titles (8264C9C8 / 8264D130) and the time format a death race's title uses.
    pub titles: crate::objective_titles::ObjectiveTitles,
    pub numbers: crate::fe_language::NumberFormat,
    pub durations: skate_core::challenges::timers::DurationFormat,
}

fn arg_flag(args: &[Value], i: usize) -> bool {
    match args.get(i) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => *n != 0.0,
        _ => false,
    }
}

impl ChallengeMapHost {
    /// The open page's challenge titles (GetActiveChallengeData: the current node, b255), none on a folder or location.
    fn active_titles(&self) -> Option<&crate::objective_titles::Sides> {
        self.titles.0.get(&self.state.page().filter(|e| e.kind == EntryKind::Challenge)?.id)
    }

    /// Screen init (`sub_826457E0`) on the mode root (`progression` offline).
    pub fn open(&mut self, registry: &MenuRegistry, ctx: &MenuContext, root: &str) {
        let (state, states) = ChallengeMapState::open(registry, ctx, root);
        let (titles, numbers, durations) = (std::mem::take(&mut self.titles), self.numbers.clone(), self.durations);
        *self = Self { state, open: true, states, titles, numbers, durations, ..Default::default() };
    }

    /// An action from a callback or a key: its states, its option, its close.
    pub fn apply(&mut self, action: Action) {
        match action {
            Action::None => {}
            Action::Refresh(states) => self.states.extend(states),
            Action::Select(pick) => self.selected = Some(pick),
            Action::AskReplay => self.ask = true,
            Action::Close => self.close = true,
        }
    }

    /// One native call; None = not ours.
    pub fn call(
        &mut self,
        vm: &mut Vm,
        registry: &MenuRegistry,
        ctx: &MenuContext,
        language: &std::collections::BTreeMap<String, String>,
        object: &str,
        method: &str,
        args: &[Value],
    ) -> Result<Option<Value>, String> {
        let text = |id: &str| Value::Text(language.get(id).cloned().unwrap_or_else(|| id.to_owned()));
        let index = |i: usize| args.get(i).map_or(0, to_integer).max(0) as usize;
        if object == "Game" && self.open {
            return Ok(match method {
                "OnMenuHilight" => {
                    let states = self.state.hilight(registry, ctx, index(1));
                    self.states.extend(states);
                    Some(Value::Undefined)
                }
                "OnMenuSelect" => {
                    let action = self.state.select(registry, ctx, index(1));
                    self.apply(action);
                    Some(Value::Undefined)
                }
                // The picker asks per row (menu, row): our grayed rule (no handler, grayed; folders by their children).
                "OnMenuGetItemEnabled" => Some(Value::Bool(self.state.row_enabled(registry, ctx, index(1)))),
                _ => None,
            });
        }
        // The page's panel asks the sign-up poster's natives with isInMap set (825BFF98 and the rest, b947).
        if matches!(object, "Mission" | "TeammateSelect") && self.open && self.state.page().is_some() {
            let panel = self.state.panel.take();
            let shown = panel.is_some();
            let poster = panel.unwrap_or_else(|| Poster::new(PosterView { can_sign_up: true, ..Default::default() }));
            let mut host = crate::poster_host::PosterHost { poster, teammates: Vec::new() };
            let value = host.call(vm, language, &self.numbers, object, method, args);
            self.state.panel = shown.then_some(host.poster);
            return value;
        }
        if object != "FEChallengeMap" {
            return Ok(None);
        }
        let s = &self.state;
        Ok(Some(match method {
            // 8264AF28: [count, selected, labels, header, icon 1, icon 2]; list 3 marks picker headers, not greying;
            // icon 1 is a challenge's status (826481B8), icon 2 the online co-op one (82648308).
            "GetStuffMenuItems" => {
                let rows = s.rows(registry, ctx);
                let lists: [Vec<Value>; 4] = if rows.is_empty() {
                    std::array::from_fn(|_| vec![Value::Bool(false)])
                } else {
                    [
                        rows.iter().map(|r| match (text(&r.label), r.count) {
                            // 8264ACF8: the localized label, then "%s (%d)" for a folder.
                            (Value::Text(t), Some(n)) => Value::Text(format!("{t} ({n})")),
                            (v, _) => v,
                        }).collect(),
                        rows.iter().map(|r| Value::Bool(r.entry.kind == EntryKind::MapCategory)).collect(),
                        rows.iter().map(|r| Value::Text(s.cards.get(&r.entry.id).filter(|_| r.entry.kind == EntryKind::Challenge)
                            .map_or("none", |c| c.status_icon()).into())).collect(),
                        rows.iter().map(|_| Value::Text("none".into())).collect(),
                    ]
                };
                let mut values = vec![Value::Number(rows.len() as f64), Value::Number(s.hilight as f64)];
                for list in lists {
                    values.push(Value::Object(vm.array(list)?));
                }
                Value::Object(vm.array(values)?)
            }
            "GetStuffTitleText" | "GetChallengeTitle" => text(&s.title(registry, ctx)),
            // 8264C208: the tabs' names; 8264C3F0 the current tab.
            "GetSuperCategories" => {
                let tabs = s.tabs(registry, ctx).iter().map(|t| text(&registry.data().map_node(t).map_or(t.id.clone(), |n| n.label.clone()))).collect();
                Value::Object(vm.array(tabs)?)
            }
            "GetCurrentSuperCategoryIndex" => Value::Number(s.tab as f64),
            // 8264B658: false only on an empty filter folder.
            "IsSelectAvailable" => Value::Bool(s.rows(registry, ctx).get(s.hilight).is_none_or(|r| {
                !r.entry.kind.is_map_folder() || !registry.data().map_children(&r.entry).is_empty()
            })),
            // The map picture (b255 / b256: 8264B488, 8264B4A8, 8264B4B8): the highlighted location's `world` map, else
            // the default. GetMapTexture = [name or "map_missing", +0xF0 (1 unless the park screenshot), +0xF1 (the
            // record flag sub_824FB718, not read: 0)]. NOT RETAIL YET: the park screenshot.
            "IsUsingDefaultMap" => Value::Bool(s.picture.is_none()),
            "GetDefaultMapTexture" => Value::Text("map1024".into()),
            "GetMapTexture" => Value::Object(vm.array(vec![
                Value::Text(s.picture.clone().unwrap_or_else(|| "map_missing".into())),
                Value::Bool(true),
                Value::Bool(false),
            ])?),
            // 8264B570 / 8264B588 (b256 section 2): the cursor sits on the highlighted marker (+0xF2, +0x100 / +0x104,
            // whole pixels); no highlighted marker hides it. The coordinates include the map clip's origin (b282: the
            // movie sets mCursor._x / _y on the root with no offset).
            "IsCursorVisible" => Value::Bool(s.markers(registry, ctx).iter().any(|(.., h)| *h)),
            "GetCursorCoordinates" => {
                let at = s.markers(registry, ctx).into_iter().find(|(.., h)| *h).map_or([0.0; 2], |(_, p, _)| p);
                let o = self.origin;
                Value::Object(vm.array(vec![Value::Number((at[0] + o[0]).trunc() as f64), Value::Number((at[1] + o[1]).trunc() as f64)])?)
            }
            // Retail stubs / constants (b255).
            "GetStuffMenuChallengeFilterType" => Value::Bool(true),
            "GetMapDistrictText" => Value::Text("#GetMapDistrictText".into()),
            "GetPropertyPriceOrPaid" => Value::Text("#GetPropertyPriceOrPaid".into()),
            "IsPropertyOwned" | "IsChallengeTeamChallenge" | "HasOnlineDifficultySelector" => Value::Bool(false),
            "GetMapHelperInfoString" => Value::Text("#".into()),
            // The open challenge's objectives (b947 section 1): arg 0 / 1 = index, killed it.
            "GetChallengeNumObjectives" => {
                let sides = self.active_titles();
                Value::Number(sides.map_or(0, |t| t.side(arg_flag(args, 0)).len()) as f64)
            }
            "GetChallengeObjectiveTitle" => {
                let sides = self.active_titles();
                let entry = sides.and_then(|t| t.side(arg_flag(args, 1)).get(index(0)));
                Value::Text(crate::objective_titles::text(entry, language, &self.numbers, &self.durations))
            }
            // The page's options (82648908, 82648468).
            "GetChallengeComponentNumOptions" => Value::Number(s.choices().len() as f64),
            "GetChallengeComponentOption" => s.choices().get(index(0)).map_or(Value::Text(String::new()), |c| text(&c.label)),
            "GetCurrentOnlineDifficultyName" => Value::Text(String::new()),
            // Xbox Live friends (online): empty.
            "GetChallengeFriendsLeaderboardData" => Value::Object(vm.array(vec![
                Value::Number(0.0),
                Value::Bool(false),
                Value::Number(-1.0),
                Value::Bool(false),
                Value::Bool(false),
            ])?),
            _ => return Ok(None),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skate_core::challenge_map::Card;
    use skate_core::menus::{facts, EntryRef, Handler, MapNode, MenuData, Owner};

    /// The open page answers the movie's option and panel natives; a list row answers none of its goals.
    #[test]
    fn a_challenge_page_answers_its_options_goals_and_panel() {
        let node = |kind, key: &str, parent: Option<&str>| MapNode { entry: EntryRef::map(kind, key),
            parent: parent.map(|p| EntryRef::map(EntryKind::MapListing, p)), label: key.to_owned(), order: 0 };
        let mut registry = MenuRegistry::new(MenuData { map_nodes: vec![node(EntryKind::MapListing, "progression", None),
            node(EntryKind::MapListing, "progression_active", Some("progression")), node(EntryKind::Challenge, "c1", Some("progression_active"))],
            ..Default::default() });
        registry.register_handler(EntryRef::map(EntryKind::Challenge, "c1"),
            Handler { owner: Owner::Engine("signup:c1".into()), select: true, highlight: false, callback: None });
        let ctx = MenuContext::new("Career").with(facts::GAME_MODE, 1.0);
        let mut host = ChallengeMapHost::default();
        host.titles = crate::objective_titles::ObjectiveTitles(std::sync::Arc::new([("c1".to_owned(), Default::default())].into()));
        host.open(&registry, &ctx, "progression");
        assert!(host.titles.0.contains_key("c1"), "opening the map keeps the goals");
        let view = PosterView { challenge_id: "c1".into(), can_sign_up: true, killable: true, owned: true, ..Default::default() };
        host.state.cards = std::sync::Arc::new([("c1".to_owned(), Card { challenge_type: 31, view: view.clone(), new: true })].into());
        assert_eq!(host.state.cards["c1"].status_icon(), "owned", "a result wins over new");
        assert_eq!(Card { view: PosterView::default(), ..host.state.cards["c1"].clone() }.status_icon(), "new");
        let mut vm = Vm::new();
        let language = [("ID_COMMON_TELEPORT".to_owned(), "Teleport".to_owned())].into();
        let mut call = |host: &mut ChallengeMapHost, object: &str, method: &str, args: &[Value]| {
            host.call(&mut vm, &registry, &ctx, &language, object, method, args).unwrap()
        };
        let n = Value::Number;
        assert_eq!(call(&mut host, "FEChallengeMap", "GetChallengeComponentNumOptions", &[]), Some(n(0.0)));
        assert_eq!(call(&mut host, "Mission", "IsChallengeOwned", &[Value::Bool(true)]), None, "no page");
        call(&mut host, "Game", "OnMenuSelect", &[n(0.0), n(0.0)]);
        assert!(host.states.contains(&20));
        assert_eq!(call(&mut host, "FEChallengeMap", "GetChallengeComponentNumOptions", &[]), Some(n(2.0)));
        assert_eq!(call(&mut host, "FEChallengeMap", "GetChallengeComponentOption", &[n(1.0)]), Some(Value::Text("Teleport".into())));
        assert_eq!(call(&mut host, "Mission", "IsChallengeOwned", &[Value::Bool(true)]), Some(Value::Bool(true)));
        assert_eq!(call(&mut host, "Mission", "ShowCareerTeammates", &[Value::Bool(true)]), Some(Value::Bool(false)));
        assert!(host.state.panel.is_some(), "the panel stays");
        call(&mut host, "Game", "OnMenuSelect", &[n(0.0), n(1.0)]);
        assert!(host.selected.is_some_and(|p| p.kind == skate_core::challenge_map::ChoiceKind::Teleport));
    }
}
