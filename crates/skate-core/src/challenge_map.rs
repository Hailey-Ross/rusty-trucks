//! The retail Challenge Map navigation (FE 17, b255 / b256): tab, folder stack, highlight, selection.
//! Details: docs/hails-additions/31-retail-menus.md#challenge-map-navigation
use crate::challenges::poster::{Outcome, Page, Poster, PosterView};
use crate::menus::{EntryKind, EntryRef, MenuContext, MenuRegistry, Owner};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The movie's `SetState` codes the C++ posts (b256 "Movie refresh") [code + data].
pub mod state {
    pub const RELOAD_LIST: i32 = 10;
    pub const INFO_PANEL: i32 = 20;
    pub const LIST_PANEL: i32 = 21;
    pub const PICK_TEAMMATES: i32 = 22;
    pub const DEFAULT_MAP: i32 = 33;
    pub const MAP_TEXTURE: i32 = 34;
    pub const LIST_TITLE_ON: i32 = 40;
    pub const LIST_TITLE_OFF: i32 = 41;
    pub const LIST_TITLE: i32 = 80;
    pub const DISTRICT_TITLE: i32 = 90;
    pub const SELECT_TAB: i32 = 100;
    pub const CURSOR: i32 = 110;
    pub const LEGEND_ON: i32 = 120;
    pub const LEGEND_OFF: i32 = 130;
}

/// One row of the current list (GetStuffMenuItems' per-row values).
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub entry: EntryRef,
    /// The label string id (the host localizes it).
    pub label: String,
    /// Grayed unless something handles it (ours: the registry's rule; retail's `!vt+0x28` is "not a header").
    pub enabled: bool,
    /// A folder row's count, shown as "label (n)" (`sub_8264ACF8` "%s (%d)" when the child's showCount is set,
    /// b255): its real rows, headers left out. None for leaves.
    pub count: Option<usize>,
}

/// An option on an entry's page (82648AB0's kinds 0 to 2; 3, the co-op sign-up, is online only).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChoiceKind {
    SignUp,
    Teleport,
    PickTeammates,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub kind: ChoiceKind,
    pub label: String,
    pub enabled: bool,
}

/// The answer to "own it or kill it?" on a completed challenge (826498B0): which of its goals the run counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplayTier {
    Own,
    Kill,
}

/// What a challenge's page needs: its type and what the panel shows (`teammates`, `can_sign_up` and `killable` decide
/// the options).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub challenge_type: u32,
    pub view: PosterView,
    /// Activated and not played yet (`Career::new`).
    pub new: bool,
}

impl Card {
    /// The list row's status icon (826481B8): the best result, then new.
    pub fn status_icon(&self) -> &'static str {
        match (self.view.killed, self.view.owned, self.new) {
            (true, ..) => "killed",
            (_, true, _) => "owned",
            (.., true) => "new",
            _ => "none",
        }
    }
}

/// The option rules as data; retail's values as defaults.
#[derive(Clone, Debug, PartialEq)]
pub struct ChoiceRules {
    /// Types with a sign-up alone (826487D0): own the spot, anywhere photo, anywhere film.
    pub sign_up_only: Vec<u32>,
    /// A type's own sign-up label (82648468).
    pub sign_up_labels: BTreeMap<u32, String>,
    /// The tab whose sign-ups are replays (82648C28).
    pub replay_tab: String,
    /// Killable types that never ask (82648C28): races.
    pub never_ask: Vec<u32>,
}

impl Default for ChoiceRules {
    fn default() -> Self {
        Self {
            sign_up_only: vec![9, 37, 39],
            sign_up_labels: [(9, "ID_CIC_PLAY_OTS".to_owned())].into(),
            replay_tab: "progression_completed".into(),
            never_ask: vec![19],
        }
    }
}

/// Changes over [`ChoiceRules`]: a list or the tab replaces, labels are set type by type.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChoiceRulesPatch {
    pub sign_up_only: Option<Vec<u32>>,
    pub sign_up_labels: BTreeMap<u32, String>,
    pub replay_tab: Option<String>,
    pub never_ask: Option<Vec<u32>>,
}

impl ChoiceRules {
    pub fn apply(&mut self, patch: &ChoiceRulesPatch) {
        if let Some(v) = &patch.sign_up_only {
            self.sign_up_only.clone_from(v);
        }
        self.sign_up_labels.extend(patch.sign_up_labels.iter().map(|(t, l)| (*t, l.clone())));
        if let Some(v) = &patch.replay_tab {
            self.replay_tab.clone_from(v);
        }
        if let Some(v) = &patch.never_ask {
            self.never_ask.clone_from(v);
        }
    }
}

/// A confirmed option, for the host to run through the registry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pick {
    pub entry: EntryRef,
    pub kind: ChoiceKind,
    /// Set on the completed tab only.
    pub replay: Option<ReplayTier>,
    /// The picked teammates' character keys in slot order; empty = the defaults ride.
    pub teammates: Vec<String>,
}

/// What a select or back press asks the host to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Nothing (a grayed row, an empty folder, a refresh pending).
    None,
    /// The list changed (folder pushed / popped, tab switched): post these states.
    Refresh(Vec<i32>),
    /// An option was confirmed: dispatch it through the registry (its handler decides: a teleport, a mod).
    Select(Pick),
    /// Ask "own it or kill it?"; the choice comes back through `answer`.
    AskReplay,
    /// B at the root: close the screen (`sub_82D0AFA0(FE, 0x38, -1)`).
    Close,
}

/// The screen's navigation state (plain data: a host can snapshot it).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChallengeMapState {
    /// The mode root (`progression` offline, `online` online).
    pub root: Option<EntryRef>,
    pub tab: usize,
    pub stack: Vec<EntryRef>,
    /// The selected row (`mgr+0xE5E8`, GetStuffMenuItems[1]); retail's helper index `+0xD8` follows it through the
    /// movie's OnMenuHilight round trip after every refresh, so one field gives the same outcome.
    pub hilight: usize,
    /// Each tab's row at the root (`mgr+0x118 + 4*tab`), keyed by the tab's id so a mod adding tabs keeps them.
    pub tab_rows: BTreeMap<String, usize>,
    /// The map picture shown (`+0xEC`); None = the default map.
    pub picture: Option<String>,
    pub legend: bool,
    /// The challenges' pages by id, filled by the host.
    pub cards: Arc<BTreeMap<String, Card>>,
    pub rules: ChoiceRules,
    /// The open challenge page's panel; its Pick Teammates page is the poster's own (`Page::PickTeammates`).
    pub panel: Option<Poster>,
    /// The replay question is up.
    pub asking: bool,
}

/// The `world` map name retail treats as "use the default map" (string 0x821F89E4, b256).
pub const DEFAULT_PICTURE_NAME: &str = "map_portcarverton";

/// Entries that open their own page (82646FB0).
fn has_page(kind: EntryKind) -> bool {
    matches!(kind, EntryKind::Challenge | EntryKind::World | EntryKind::FeLocation)
}

impl ChallengeMapState {
    /// Screen open (`sub_826457E0`): the mode root, the preferred tab (ours: the first visible one; retail's
    /// "initial tab" Lua is not ported), and the open states (10, 90, 21, 33, 41).
    pub fn open(registry: &MenuRegistry, ctx: &MenuContext, root: &str) -> (Self, Vec<i32>) {
        let mut s = Self { root: Some(EntryRef::map(EntryKind::MapListing, root)), rules: registry.choice_rules(), ..Default::default() };
        if let Some(i) = s.tabs(registry, ctx).iter().position(|t| t.id == "progression_locations") {
            s.tab = i;
        }
        (s, vec![state::RELOAD_LIST, state::DISTRICT_TITLE, state::LIST_PANEL, state::DEFAULT_MAP, state::LIST_TITLE_OFF])
    }

    /// The tabs (GetSuperCategories): the root's visible children.
    pub fn tabs(&self, registry: &MenuRegistry, ctx: &MenuContext) -> Vec<EntryRef> {
        let Some(root) = &self.root else { return Vec::new() };
        registry.data().map_children(root).into_iter().map(|n| n.entry.clone()).filter(|e| registry.visible(e, ctx)).collect()
    }

    /// The folder whose children are listed: the top of the stack, else the current tab.
    pub fn node(&self, registry: &MenuRegistry, ctx: &MenuContext) -> Option<EntryRef> {
        self.stack.last().cloned().or_else(|| self.tabs(registry, ctx).get(self.tab).cloned())
    }

    /// The current list (GetStuffMenuItems).
    pub fn rows(&self, registry: &MenuRegistry, ctx: &MenuContext) -> Vec<Row> {
        let Some(node) = self.node(registry, ctx) else { return Vec::new() };
        registry
            .data()
            .map_children(&node)
            .into_iter()
            .filter(|n| registry.visible(&n.entry, ctx))
            // A map_category header is never grayed (OnMenuGetItemEnabled `82646D18` defaults to enabled, b454); it is
            // a header clip the cursor skips.
            .map(|n| Row { entry: n.entry.clone(), label: n.label.clone(),
                // A spacer folder (empty label) shows nothing, not " (0)" (ours: retail's showCount for it is unread).
                count: (n.entry.kind == EntryKind::MapListing && !n.label.is_empty()).then(|| registry.data().map_children(&n.entry).into_iter()
                    .filter(|c| c.entry.kind != EntryKind::MapCategory && registry.visible(&c.entry, ctx)).count()),
                enabled: n.entry.kind == EntryKind::MapCategory || registry.enabled(&n.entry, ctx) })
            .collect()
    }

    /// The list title (GetStuffTitleText): the folder's label.
    pub fn title(&self, registry: &MenuRegistry, ctx: &MenuContext) -> String {
        self.node(registry, ctx).and_then(|n| registry.data().map_node(&n).map(|m| m.label.clone())).unwrap_or_default()
    }

    /// `sub_82D0D100(mgr, index)`: the first real row (not a `map_category` header) at or after `index`, wrapping;
    /// unchanged when there is none. At the root it is also the tab's saved row.
    fn set_sel(&mut self, registry: &MenuRegistry, ctx: &MenuContext, index: usize) {
        let rows = self.rows(registry, ctx);
        let n = rows.len();
        if let Some(i) = (0..n).map(|k| (index + k) % n).find(|&i| rows[i].entry.kind != EntryKind::MapCategory) {
            self.hilight = i;
        }
        if self.stack.is_empty() {
            if let Some(tab) = self.tabs(registry, ctx).get(self.tab) {
                self.tab_rows.insert(tab.id.clone(), self.hilight);
            }
        }
    }

    /// The picture for the current list and row (`82649FF8`): the highlighted location's `world` map; folders and the
    /// root show the default map, as does `map_portcarverton`.
    pub fn picture_for(&self, registry: &MenuRegistry, ctx: &MenuContext) -> Option<String> {
        let entry = match self.page() {
            Some(page) => page.clone(),
            None => self.rows(registry, ctx).get(self.hilight)?.entry.clone(),
        };
        let entry = Some(entry).filter(|e| e.kind == EntryKind::FeLocation)?;
        registry.data().map_pictures.get(&entry.id).filter(|n| n.as_str() != DEFAULT_PICTURE_NAME).cloned()
    }

    /// The map markers (`82649CD8` -> `8264A2A0`, b256 section 2): in a list of locations, one per location with marker
    /// data, in list order, the highlighted one last (`8268D898` draws it on top); other lists show none. Each is
    /// (icon texture name, map pixels from the center, highlighted).
    pub fn markers(&self, registry: &MenuRegistry, ctx: &MenuContext) -> Vec<(String, [f32; 2], bool)> {
        let markers = &registry.data().map_markers;
        if let Some(page) = self.page() {
            let marker = markers.get(&page.id).filter(|_| page.kind == EntryKind::FeLocation);
            return marker.map(|m| (m.icon.clone(), m.projected(), true)).into_iter().collect();
        }
        let rows = self.rows(registry, ctx);
        let mut out: Vec<(String, [f32; 2], bool)> = rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.entry.kind == EntryKind::FeLocation)
            .filter_map(|(i, r)| markers.get(&r.entry.id).map(|m| (m.icon.clone(), m.projected(), i == self.hilight)))
            .collect();
        out.sort_by_key(|(.., highlighted)| *highlighted);
        out
    }

    /// Re-reads the picture; SetState 34 (RefreshMapTexture) when it changed.
    fn refresh_picture(&mut self, registry: &MenuRegistry, ctx: &MenuContext, states: &mut Vec<i32>) {
        let picture = self.picture_for(registry, ctx);
        if picture != self.picture {
            self.picture = picture;
            states.push(state::MAP_TEXTURE);
        }
    }

    /// The refreshers after a push, pop or tab switch: the panel (826470A0), the map picture (82649FF8), the cursor
    /// (82649CD8).
    fn refresh(&mut self, registry: &MenuRegistry, ctx: &MenuContext) -> Action {
        let mut states = if self.page().is_some() { vec![state::INFO_PANEL] } else { vec![state::LIST_PANEL, state::LIST_TITLE, state::RELOAD_LIST] };
        states.extend([state::SELECT_TAB, state::DISTRICT_TITLE]);
        states.push(if self.stack.is_empty() || self.page().is_some() { state::LIST_TITLE_OFF } else { state::LIST_TITLE_ON });
        self.refresh_picture(registry, ctx, &mut states);
        states.push(state::CURSOR);
        Action::Refresh(states)
    }

    /// The entry whose page is open.
    pub fn page(&self) -> Option<&EntryRef> {
        self.stack.last().filter(|e| has_page(e.kind))
    }

    /// The Pick Teammates page is open (+0x48).
    pub fn picking(&self) -> bool {
        self.panel.as_ref().is_some_and(|p| p.page == Page::PickTeammates)
    }

    /// The open page's options (82648908 the count, 82648AB0 the kinds, 82648468 the labels, 82646D18 which are on).
    pub fn choices(&self) -> Vec<Choice> {
        let choice = |kind, label: &str, enabled| Choice { kind, label: label.to_owned(), enabled };
        let teleport = choice(ChoiceKind::Teleport, "ID_COMMON_TELEPORT", true);
        let Some(entry) = self.page() else { return Vec::new() };
        if entry.kind != EntryKind::Challenge {
            return vec![teleport];
        }
        let sign_up = |label: &str, enabled| choice(ChoiceKind::SignUp, label, enabled);
        let Some(card) = self.cards.get(&entry.id) else { return vec![sign_up("ID_COMMON_SIGNUP", true), teleport] };
        let label = self.rules.sign_up_labels.get(&card.challenge_type).map_or("ID_COMMON_SIGNUP", String::as_str);
        let enough = card.view.can_sign_up;
        if self.rules.sign_up_only.contains(&card.challenge_type) {
            return vec![sign_up(label, enough)];
        }
        if !enough {
            return vec![teleport];
        }
        let mut out = vec![sign_up(label, true), teleport];
        if card.view.teammates {
            out.push(choice(ChoiceKind::PickTeammates, "ID_COMMON_PICK_TEAMMATES", true));
        }
        out
    }

    fn pick(&self, entry: EntryRef, kind: ChoiceKind, replay: Option<ReplayTier>) -> Action {
        let team = self.panel.as_ref().and_then(|p| p.view.team.as_ref());
        let teammates = team.filter(|_| kind == ChoiceKind::SignUp).map(|t| t.picks()).unwrap_or_default();
        Action::Select(Pick { entry, kind, replay, teammates })
    }

    /// A on the open page's option (82648C28).
    fn choose(&mut self, registry: &MenuRegistry, ctx: &MenuContext, index: usize) -> Action {
        let Some(entry) = self.page().cloned() else { return Action::None };
        let Some(choice) = self.choices().into_iter().nth(index).filter(|c| c.enabled) else { return Action::None };
        match choice.kind {
            ChoiceKind::Teleport => self.pick(entry, ChoiceKind::Teleport, None),
            ChoiceKind::PickTeammates => {
                let Some(panel) = self.panel.as_mut() else { return Action::None };
                panel.set_index(1);
                match panel.press(2) {
                    Outcome::State(_) => Action::Refresh(vec![state::PICK_TEAMMATES]),
                    _ => Action::None,
                }
            }
            ChoiceKind::SignUp => {
                if self.tabs(registry, ctx).get(self.tab).is_none_or(|t| t.id != self.rules.replay_tab) {
                    return self.pick(entry, ChoiceKind::SignUp, None);
                }
                let asks = self.cards.get(&entry.id).is_some_and(|c| c.view.killable && !self.rules.never_ask.contains(&c.challenge_type));
                if asks {
                    self.asking = true;
                    return Action::AskReplay;
                }
                self.pick(entry, ChoiceKind::SignUp, Some(ReplayTier::Own))
            }
        }
    }

    /// The replay question's button (826498B0): 0 own it, 1 kill it, anything else stays on the page.
    pub fn answer(&mut self, choice: i32) -> Action {
        if !std::mem::take(&mut self.asking) {
            return Action::None;
        }
        let tier = match choice {
            0 => ReplayTier::Own,
            1 => ReplayTier::Kill,
            _ => return Action::None,
        };
        let Some(entry) = self.page().cloned() else { return Action::None };
        self.pick(entry, ChoiceKind::SignUp, Some(tier))
    }

    /// OnMenuGetItemEnabled (82646D18): the teammate page's rows, the page's options, else the list's.
    pub fn row_enabled(&self, registry: &MenuRegistry, ctx: &MenuContext, index: usize) -> bool {
        if self.picking() {
            return self.panel.as_ref().and_then(|p| p.view.team.as_ref()).is_some_and(|t| t.row_enabled(index));
        }
        if self.page().is_some() {
            return self.choices().get(index).is_some_and(|c| c.enabled);
        }
        self.rows(registry, ctx).get(index).is_some_and(|r| r.enabled)
    }

    /// OnMenuHilight (`826477D8`): +0xD8 = index and `D100(mgr, index)`; the map picture and cursor follow.
    pub fn hilight(&mut self, registry: &MenuRegistry, ctx: &MenuContext, index: usize) -> Vec<i32> {
        if self.picking() {
            if let Some(p) = self.panel.as_mut() {
                p.set_teammate_row(index);
            }
            return Vec::new();
        }
        if self.page().is_some() {
            return vec![state::CURSOR];
        }
        self.set_sel(registry, ctx, index);
        let mut states = Vec::new();
        self.refresh_picture(registry, ctx, &mut states);
        states.push(state::CURSOR);
        states
    }

    /// OnMenuSelect (`826475B8`): a folder with something in it is pushed, and so is a location, park or challenge,
    /// whose page lists its options; a grayed row or an empty folder does nothing. Ours: an entry a mod handles, and
    /// the kinds without a page, are selected at once.
    pub fn select(&mut self, registry: &MenuRegistry, ctx: &MenuContext, index: usize) -> Action {
        if self.asking {
            return Action::None;
        }
        if self.picking() {
            if !self.row_enabled(registry, ctx, index) {
                return Action::None;
            }
            let Some(panel) = self.panel.as_mut() else { return Action::None };
            panel.set_teammate_row(index);
            return match panel.press(2) {
                Outcome::State(_) => Action::Refresh(vec![state::INFO_PANEL]),
                _ => Action::None,
            };
        }
        if self.page().is_some() {
            return self.choose(registry, ctx, index);
        }
        let rows = self.rows(registry, ctx);
        let Some(row) = rows.get(index) else { return Action::None };
        // A map_category header row does nothing (`826475B8`, research b454).
        if !row.enabled || row.entry.kind == EntryKind::MapCategory {
            return Action::None;
        }
        if row.entry.kind.is_map_folder() {
            if registry.data().map_children(&row.entry).is_empty() {
                return Action::None;
            }
            self.stack.push(row.entry.clone());
            self.set_sel(registry, ctx, 0);
            return self.refresh(registry, ctx);
        }
        let entry = row.entry.clone();
        if !has_page(entry.kind) || matches!(registry.select_owner(&entry), Some(Owner::Mod(_))) {
            return self.pick(entry, ChoiceKind::Teleport, None);
        }
        // The panel starts on the default riders each time (826471E4).
        self.panel = self.cards.get(&entry.id).filter(|_| entry.kind == EntryKind::Challenge).map(|c| Poster::new(c.view.clone()));
        self.stack.push(entry);
        self.refresh(registry, ctx)
    }

    /// B (`82646B28`): hide the legend, else step back on the teammate page (82647308: empty a slot, or leave it with
    /// the riders kept), else pop a page or folder, else close at the root. The pop (`sub_82D0D378`) selects
    /// the folder the player left in its parent's list (`D100` on its row; unchanged if it is not listed).
    pub fn back(&mut self, registry: &MenuRegistry, ctx: &MenuContext) -> Action {
        if self.legend {
            self.legend = false;
            return Action::Refresh(vec![state::LEGEND_OFF]);
        }
        if self.asking {
            return Action::None;
        }
        if self.picking() {
            return match self.panel.as_mut().map(|p| p.press(3)) {
                Some(Outcome::State(_)) => Action::Refresh(vec![state::INFO_PANEL]),
                _ => Action::None,
            };
        }
        self.panel = None;
        if let Some(left) = self.stack.pop() {
            if let Some(i) = self.rows(registry, ctx).iter().position(|r| r.entry == left) {
                self.set_sel(registry, ctx, i);
            }
            return self.refresh(registry, ctx);
        }
        Action::Close
    }

    /// Y: show the legend (Y again does nothing; B hides it).
    pub fn legend_on(&mut self) -> Action {
        if self.legend {
            return Action::None;
        }
        self.legend = true;
        Action::Refresh(vec![state::LEGEND_ON])
    }

    /// Next / previous tab (triggers, d-pad or stick left / right): clamped, no wrap; the folder stack resets and the
    /// tab's saved row comes back (`sub_82D0C1C0`, then the load step `82D0D728`: `D100(mgr, mgr+0x118 + 4*tab)`;
    /// the first visit starts at row 0, ours: retail's initial slot values are not read, research b261).
    pub fn step_tab(&mut self, registry: &MenuRegistry, ctx: &MenuContext, forward: bool) -> Action {
        let count = self.tabs(registry, ctx).len();
        let next = if forward { (self.tab + 1).min(count.saturating_sub(1)) } else { self.tab.saturating_sub(1) };
        if next == self.tab || self.legend || self.asking {
            return Action::None;
        }
        self.tab = next;
        self.stack.clear();
        self.panel = None;
        let saved = self.tabs(registry, ctx).get(next).and_then(|t| self.tab_rows.get(&t.id).copied()).unwrap_or(0);
        self.set_sel(registry, ctx, saved);
        self.refresh(registry, ctx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menus::{Handler, MapNode, MenuData, Owner};

    fn registry() -> MenuRegistry {
        let node = |kind, key: &str, parent: Option<(EntryKind, &str)>, order| MapNode {
            entry: EntryRef::map(kind, key),
            parent: parent.map(|(k, p)| EntryRef::map(k, p)),
            label: format!("L_{key}"),
            order,
        };
        use EntryKind::*;
        let data = MenuData {
            map_nodes: vec![
                node(MapListing, "progression", None, 0),
                node(MapListing, "progression_active", Some((MapListing, "progression")), 0),
                node(MapListing, "progression_locations", Some((MapListing, "progression")), 3),
                node(MapListing, "downtown", Some((MapListing, "progression_locations")), 0),
                node(MapListing, "empty", Some((MapListing, "progression_locations")), 1),
                node(MapListing, "uptown", Some((MapListing, "progression_locations")), 2),
                node(FeLocation, "uptown_spot", Some((MapListing, "uptown")), 0),
                node(FeLocation, "dist_downtown_aletown", Some((MapListing, "downtown")), 0),
                node(Challenge, "c1", Some((MapListing, "progression_active")), 0),
            ],
            ..Default::default()
        };
        let mut data = data;
        data.map_markers.insert(
            "dist_downtown_aletown".into(),
            crate::menus::MapMarker { icon: "mini_teleport".into(), point: [600.0, -100.0], bounds: [2050, -850, 1050, -1250, 512, 512] },
        );
        let mut r = MenuRegistry::new(data);
        let owner = Owner::Engine("teleport:dist_downtown_aletown".into());
        r.register_handler(EntryRef::map(FeLocation, "dist_downtown_aletown"), Handler { owner, select: true, highlight: false, callback: None });
        r
    }

    fn kinds(s: &ChallengeMapState) -> Vec<(ChoiceKind, bool)> {
        s.choices().iter().map(|c| (c.kind, c.enabled)).collect()
    }

    /// A map with one challenge `c1` on the Active (0) and Completed (1) tabs, its page open on `tab`.
    fn challenge_page(tab: usize, card: Card, owner: Owner) -> (MenuRegistry, MenuContext, ChallengeMapState, Action) {
        use EntryKind::*;
        let node = |kind, key: &str, parent: Option<&str>, order| MapNode {
            entry: EntryRef::map(kind, key),
            parent: parent.map(|p| EntryRef::map(MapListing, p)),
            label: key.to_owned(),
            order,
        };
        let data = MenuData {
            map_nodes: vec![node(MapListing, "progression", None, 0), node(MapListing, "progression_active", Some("progression"), 0),
                node(MapListing, "progression_completed", Some("progression"), 1), node(MapCategory, "hom", Some("progression_active"), 0),
                node(Challenge, "c1", Some("progression_active"), 1), node(Challenge, "c1", Some("progression_completed"), 0)],
            ..Default::default()
        };
        let mut r = MenuRegistry::new(data);
        r.register_handler(EntryRef::map(Challenge, "c1"), Handler { owner, select: true, highlight: false, callback: None });
        let ctx = MenuContext::new("Career").with(crate::menus::facts::GAME_MODE, 1.0).with(crate::menus::facts::COMPLETED_CHALLENGES, 1.0);
        let (mut s, _) = ChallengeMapState::open(&r, &ctx, "progression");
        s.cards = Arc::new([("c1".to_owned(), card)].into());
        if tab == 1 {
            s.step_tab(&r, &ctx, true);
        }
        let row = s.rows(&r, &ctx).iter().position(|r| r.entry.kind == Challenge).unwrap();
        assert_eq!(s.select(&r, &ctx, 0) == Action::None, row != 0, "a heading does nothing");
        let action = if row == 0 { Action::None } else { s.select(&r, &ctx, row) };
        (r, ctx, s, action)
    }

    fn engine() -> Owner {
        Owner::Engine("signup:c1".into())
    }

    fn card(challenge_type: u32, killable: bool) -> Card {
        Card { challenge_type, new: false, view: PosterView { challenge_id: "c1".into(), can_sign_up: true, killable, ..PosterView::default() } }
    }

    fn signed(replay: Option<ReplayTier>, teammates: &[&str]) -> Action {
        Action::Select(Pick { entry: EntryRef::map(EntryKind::Challenge, "c1"), kind: ChoiceKind::SignUp, replay,
            teammates: teammates.iter().map(|t| t.to_string()).collect() })
    }

    #[test]
    fn a_challenge_page_offers_sign_up_and_teleport_by_type() {
        use ChoiceKind::*;
        let (r, ctx, mut s, opened) = challenge_page(0, card(31, true), engine());
        assert_eq!(opened, Action::Refresh(vec![20, 100, 90, 41, 110]));
        assert_eq!(kinds(&s), [(SignUp, true), (Teleport, true)]);
        assert_eq!(s.select(&r, &ctx, 0), signed(None, &[]), "the Challenges tab never asks");
        assert!(matches!(s.select(&r, &ctx, 1), Action::Select(Pick { kind: Teleport, .. })));
        assert_eq!(s.select(&r, &ctx, 2), Action::None);
        for (kind, label) in [(9, "ID_CIC_PLAY_OTS"), (37, "ID_COMMON_SIGNUP"), (39, "ID_COMMON_SIGNUP")] {
            let (.., s, _) = challenge_page(0, card(kind, false), engine());
            assert_eq!(kinds(&s), [(SignUp, true)], "type {kind}");
            assert_eq!(s.choices()[0].label, label);
        }
        let (.., mut s, _) = challenge_page(0, card(8, false), engine());
        s.cards = Default::default();
        assert_eq!(kinds(&s), [(SignUp, true), (Teleport, true)], "a challenge without a card");
    }

    #[test]
    fn choice_rule_layers_apply_at_each_opening_and_go_with_their_owner() {
        let (mut r, ctx, s, _) = challenge_page(0, card(9, false), engine());
        assert_eq!(s.rules, ChoiceRules::default());
        let (a, b) = (Owner::Mod("a".into()), Owner::Mod("b".into()));
        r.set_choice_rules(a.clone(), Some(ChoiceRulesPatch { sign_up_only: Some(vec![31]), sign_up_labels: [(31, "ID_A".to_owned())].into(),
            ..Default::default() }));
        r.set_choice_rules(b.clone(), Some(ChoiceRulesPatch { sign_up_only: Some(vec![]), never_ask: Some(vec![]), ..Default::default() }));
        let open = |r: &MenuRegistry| ChallengeMapState::open(r, &ctx, "progression").0.rules;
        let rules = open(&r);
        assert!(rules.sign_up_only.is_empty() && rules.never_ask.is_empty(), "the later mod wins");
        assert_eq!((rules.sign_up_labels[&9].as_str(), rules.sign_up_labels[&31].as_str()), ("ID_CIC_PLAY_OTS", "ID_A"));
        assert_eq!(rules.replay_tab, "progression_completed", "an unset field stays retail's");
        r.set_choice_rules(b, None);
        assert_eq!(open(&r).sign_up_only, [31]);
        r.remove_owner(&a);
        assert_eq!(open(&r), ChoiceRules::default());
    }

    #[test]
    fn a_team_short_of_members_can_only_teleport() {
        let mut short = card(8, false);
        (short.view.can_sign_up, short.view.teammates) = (false, true);
        let (.., s, _) = challenge_page(0, short.clone(), engine());
        assert_eq!(kinds(&s), [(ChoiceKind::Teleport, true)]);
        short.challenge_type = 37;
        let (r, ctx, mut s, _) = challenge_page(0, short, engine());
        assert_eq!(kinds(&s), [(ChoiceKind::SignUp, false)]);
        assert_eq!(s.select(&r, &ctx, 0), Action::None);
    }

    #[test]
    fn a_completed_killable_challenge_asks_own_or_kill() {
        for (choice, tier) in [(0, ReplayTier::Own), (1, ReplayTier::Kill)] {
            let (r, ctx, mut s, _) = challenge_page(1, card(31, true), engine());
            assert_eq!(s.select(&r, &ctx, 0), Action::AskReplay);
            assert_eq!(s.select(&r, &ctx, 0), Action::None, "the question is up");
            assert_eq!(s.answer(choice), signed(Some(tier), &[]));
            assert_eq!(s.answer(choice), Action::None, "answered once");
        }
        let (r, ctx, mut s, _) = challenge_page(1, card(31, true), engine());
        s.select(&r, &ctx, 0);
        assert_eq!(s.answer(-1), Action::None, "canceled");
        assert_eq!(s.select(&r, &ctx, 0), Action::AskReplay, "still on the page");
        for other in [card(31, false), card(19, true)] {
            let (r, ctx, mut s, _) = challenge_page(1, other, engine());
            assert_eq!(s.select(&r, &ctx, 0), signed(Some(ReplayTier::Own), &[]));
        }
    }

    #[test]
    fn the_page_picks_teammates_and_signs_up_with_them() {
        use crate::challenges::poster::{Mate, TeamPick};
        let mate = |n: usize| Mate { character: format!("teammate_0{n}"), name: format!("#Mate{n}") };
        let mut team = card(8, false);
        team.view.teammates = true;
        team.view.team = Some(TeamPick::new("Team".into(), (1..4).map(mate).collect(), vec![mate(1), mate(2)]));
        let (r, ctx, mut s, _) = challenge_page(0, team, engine());
        assert_eq!(kinds(&s).len(), 3);
        assert_eq!(s.select(&r, &ctx, 0), signed(None, &[]), "without a pick the defaults ride");
        assert_eq!(s.select(&r, &ctx, 2), Action::Refresh(vec![22]));
        assert!(s.picking() && !s.row_enabled(&r, &ctx, 0), "the team name is a heading");
        assert_eq!(s.select(&r, &ctx, 3), Action::None, "the first slot");
        assert!(!s.row_enabled(&r, &ctx, 3), "picked already");
        assert_eq!(s.back(&r, &ctx), Action::None, "B empties the slot");
        assert!(s.picking() && s.row_enabled(&r, &ctx, 3));
        s.select(&r, &ctx, 3);
        assert_eq!(s.select(&r, &ctx, 1), Action::Refresh(vec![20]), "the last slot returns to the page");
        assert_eq!(s.select(&r, &ctx, 0), signed(None, &["teammate_03", "teammate_01"]));
        s.select(&r, &ctx, 2);
        assert_eq!(s.back(&r, &ctx), Action::Refresh(vec![20]), "B with no slot filled leaves");
        assert_eq!(s.select(&r, &ctx, 0), signed(None, &["teammate_03", "teammate_01"]), "and keeps the riders");
        s.back(&r, &ctx);
        s.select(&r, &ctx, 1);
        assert_eq!(s.select(&r, &ctx, 0), signed(None, &[]), "a new page starts on the defaults");
    }

    #[test]
    fn an_entry_a_mod_handles_is_selected_at_once() {
        let (.., s, action) = challenge_page(0, card(8, false), Owner::Mod("m".into()));
        assert!(matches!(action, Action::Select(_)) && s.page().is_none());
    }

    #[test]
    fn the_map_opens_on_locations_pushes_folders_and_selects_a_teleport() {
        let r = registry();
        let ctx = MenuContext::new("Career").with(crate::menus::facts::GAME_MODE, 1.0);
        let (mut s, open) = ChallengeMapState::open(&r, &ctx, "progression");
        assert_eq!(open, [10, 90, 21, 33, 41]);
        assert_eq!(s.tabs(&r, &ctx).iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["progression_active", "progression_locations"]);
        // The tab Lua (map_listing Hash_3E294F92C056A144): in free skate (game mode 0) Challenges is hidden.
        let free = MenuContext::new("FreePlay");
        assert_eq!(s.tabs(&r, &free).iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["progression_locations"]);
        assert_eq!(s.tab, 1, "opens on the locations tab");
        let rows = s.rows(&r, &ctx);
        assert_eq!(rows.iter().map(|r| (r.entry.id.as_str(), r.enabled)).collect::<Vec<_>>(), [("downtown", true), ("empty", false), ("uptown", false)]);
        // Folder rows carry their row count ("Downtown District (14)" in retail).
        assert_eq!(rows.iter().map(|r| r.count).collect::<Vec<_>>(), [Some(1), Some(0), Some(1)]);
        assert_eq!(s.title(&r, &ctx), "L_progression_locations");
        assert_eq!(s.select(&r, &ctx, 1), Action::None, "an empty, greyed folder does nothing");
        assert_eq!(s.select(&r, &ctx, 0), Action::Refresh(vec![21, 80, 10, 100, 90, 40, 110]));
        assert_eq!(s.title(&r, &ctx), "L_downtown");
        // Downtown's one location: its marker, highlighted (b256 projection: x = 512/2 / 1450 * (600 - 600) * 0.99,
        // y = 512/2 / 1150 * (-100 - -100) * 0.95 = the map center).
        assert_eq!(s.markers(&r, &ctx), vec![("mini_teleport".to_owned(), [0.0, 0.0], true)]);
        let off = crate::menus::MapMarker { icon: String::new(), point: [1325.0, 475.0], bounds: [2050, -850, 1050, -1250, 512, 512] };
        let [x, y] = off.projected();
        assert!((x - 256.0 / 1450.0 * 725.0 * 0.99).abs() < 1e-3 && (y - 256.0 / 1150.0 * 575.0 * 0.95).abs() < 1e-3, "{x} {y}");
        assert_eq!(s.hilight(&r, &ctx, 0), [110]);
        // The location's page: one Teleport option; B comes back to the list.
        assert_eq!(s.select(&r, &ctx, 0), Action::Refresh(vec![20, 100, 90, 41, 110]));
        assert_eq!(s.title(&r, &ctx), "L_dist_downtown_aletown");
        assert_eq!(s.markers(&r, &ctx).len(), 1);
        assert_eq!(kinds(&s), [(ChoiceKind::Teleport, true)]);
        assert!(s.row_enabled(&r, &ctx, 0) && !s.row_enabled(&r, &ctx, 1));
        assert!(matches!(s.back(&r, &ctx), Action::Refresh(_)));
        assert_eq!(s.title(&r, &ctx), "L_downtown");
        s.select(&r, &ctx, 0);
        let entry = EntryRef::map(EntryKind::FeLocation, "dist_downtown_aletown");
        assert_eq!(s.select(&r, &ctx, 0), Action::Select(Pick { entry, kind: ChoiceKind::Teleport, replay: None, teammates: vec![] }));
        s.back(&r, &ctx);
        // Back pops to the folder's row in its parent (`sub_82D0D378`), then closes at the root.
        assert!(matches!(s.back(&r, &ctx), Action::Refresh(_)));
        assert_eq!(s.hilight, 0);
        s.hilight(&r, &ctx, 2);
        s.stack.push(EntryRef::map(EntryKind::MapListing, "uptown"));
        assert!(matches!(s.back(&r, &ctx), Action::Refresh(_)));
        assert_eq!(s.hilight, 2, "back on the Uptown row");
        // Tabs clamp, no wrap; the challenges tab's challenge has no handler, so it is grayed. Each tab comes back on
        // its saved row (`mgr+0x118 + 4*tab`).
        assert_eq!(s.step_tab(&r, &ctx, true), Action::None);
        assert!(matches!(s.step_tab(&r, &ctx, false), Action::Refresh(_)));
        assert_eq!(s.hilight, 0, "a first visit starts at row 0");
        assert_eq!(s.rows(&r, &ctx)[0].enabled, false);
        assert_eq!(s.step_tab(&r, &ctx, false), Action::None);
        assert!(matches!(s.step_tab(&r, &ctx, true), Action::Refresh(_)));
        assert_eq!(s.hilight, 2, "the locations tab's saved row");
        assert!(matches!(s.step_tab(&r, &ctx, false), Action::Refresh(_)));
        // The legend: Y shows it, B hides it before anything else.
        assert!(matches!(s.legend_on(), Action::Refresh(_)));
        assert_eq!(s.legend_on(), Action::None);
        assert_eq!(s.back(&r, &ctx), Action::Refresh(vec![130]));
        assert_eq!(s.back(&r, &ctx), Action::Close);
    }
}
