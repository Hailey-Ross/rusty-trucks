//! The Object Dropper: its catalog, the template library dropped objects are copied from, and drops.
//! docs/hails-additions/27-dynamic-props.md#object-dropper-catalog-export, research b1170.
use bevy::prelude::*;
use serde::Deserialize;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

#[path = "park_quick_menu.rs"]
pub(crate) mod park_quick_menu;
use park_quick_menu::{Action as QuickAction, Layout, Placed};
#[path = "park_edit.rs"]
pub(crate) mod park_edit;
#[path = "park_axis_lock.rs"]
mod park_axis_lock;
#[path = "park_placement.rs"]
mod park_placement;
#[path = "park_snapping.rs"]
mod park_snapping;
#[path = "park_save.rs"]
pub(crate) mod park_save;
#[path = "park_tutorial.rs"]
pub(crate) mod park_tutorial;

/// The hidden root of one catalog prop's render entities (skate_world::InstanceKind::Library).
#[derive(Component)]
pub(crate) struct DropperTemplate {
    pub name: String,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Category {
    pub key: String,
    pub parent: Option<String>,
    pub name: Option<String>,
    pub icon: Option<String>,
    pub top_level: bool,
    pub comp: Option<String>,
    pub order: Option<i32>,
    /// The shown name in place of a text id (mods).
    #[serde(default)]
    pub text: Option<String>,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Item {
    pub piece: String,
    pub name: String,
    pub comp: String,
    pub arena: String,
    pub fps_cost: Option<i64>,
    pub unlock: Option<String>,
    /// Size class 1..3 for the catalog's X filter; none = parsed from the name (mod items can set it directly).
    #[serde(default)]
    pub size: Option<u8>,
    /// The shown name in place of a text id (mods).
    #[serde(default)]
    pub text: Option<String>,
}

impl Item {
    /// Retail ParseSizeString 8287EBA8 (b1175): the name's third '_' field, any case: sm / sml 1, md / med 2,
    /// lg / lrg 3, else 0 (no size).
    pub(crate) fn size(&self) -> u8 {
        self.size.unwrap_or_else(|| {
            match self.name.split('_').nth(2).map(str::to_ascii_lowercase).as_deref() {
                Some("sm" | "sml") => 1,
                Some("md" | "med") => 2,
                Some("lg" | "lrg") => 3,
                _ => 0,
            }
        })
    }
}

/// Why a locked item is refused, in 825CAC18's order (research b1201): the promo row's unlock (82881F40, popup 0xC2),
/// an unlock in a `dlc_mapping` row's C90D657030918FDB array (82881D90: the `core_error` sound only), one in a row's
/// `unlocks` array (82881E68, popup 0xC1), else progression (0xC0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LockReason {
    Promo,
    Silent,
    Dlc,
    Progression,
}

/// The unlock name hashes (FNV-1) behind each reason, read once from the collections, so DLC and mod rows add to them.
#[derive(Clone, Debug, Default)]
pub(crate) struct LockRules {
    promo: BTreeSet<u32>,
    silent: BTreeSet<u32>,
    dlc: BTreeSet<u32>,
}

const PROMO_CLASS: &str = "Hash_B61E4BF443B270A5";
const PROMO_KEY: &str = "skatepark_unlock_drpepper_3";
const PROMO_NAME: &str = "Hash_942AB8AEE4B414ED";
const DLC_MAPPING: &str = "Hash_1A1DB8FD87E77DA7";
const SILENT_ARRAY: &str = "Hash_C90D657030918FDB";
const UNLOCKS_ARRAY: &str = "Hash_2BDFE21A12094B1D";
pub(crate) const LOCKED_SOUND: &str = "core_error";

impl LockRules {
    pub(crate) fn from_collections(data: &skate_data::collections::Collections) -> Self {
        use skate_data::attrib_hash::numeric_name;
        let fnv1 = skate_core::career::unlocks::fnv1;
        let mut rules = Self::default();
        if let Ok(name) = data.field(PROMO_CLASS, PROMO_KEY, PROMO_NAME).map(|f| f.data.as_str()) {
            if !name.is_empty() {
                rules.promo.insert(fnv1(name));
            }
        }
        let class = numeric_name(DLC_MAPPING);
        let rows: Vec<_> = data.entries().iter().filter(|r| numeric_name(&r.class_name) == class).collect();
        for row in rows.iter().filter(|r| reaches_default(&rows, &r.key)) {
            for (array, set) in [(SILENT_ARRAY, &mut rules.silent), (UNLOCKS_ARRAY, &mut rules.dlc)] {
                let items = row.fields.get(array).and_then(|f| f.array.as_ref()).map(|a| a.items.as_slice()).unwrap_or_default();
                for item in items {
                    let word = |r: std::ops::Range<usize>| item.get(r).and_then(|h| u32::from_str_radix(h, 16).ok());
                    if let (Some(kind), Some(id)) = (word(0..8), word(8..16)) {
                        if kind == skate_core::career::unlocks::kind::SKATEPARK_SET {
                            set.insert(id);
                        }
                    }
                }
            }
        }
        rules
    }

}

/// 828DA2C8's row filter: the row's parent chain (within the class) reaches `default`.
pub(crate) fn reaches_default(rows: &[&skate_data::collections::Collection], key: &str) -> bool {
    let mut key = key;
    for _ in 0..=rows.len() {
        if key == "default" {
            return true;
        }
        match rows.iter().find(|r| r.key == key) {
            Some(row) => key = &row.parent,
            None => return false,
        }
    }
    false
}

impl LockRules {
    pub(crate) fn reason(&self, unlock: &str) -> LockReason {
        if unlock.is_empty() {
            return LockReason::Progression;
        }
        let hash = skate_core::career::unlocks::fnv1(unlock);
        if self.promo.contains(&hash) {
            LockReason::Promo
        } else if self.silent.contains(&hash) {
            LockReason::Silent
        } else if self.dlc.contains(&hash) {
            LockReason::Dlc
        } else {
            LockReason::Progression
        }
    }
}

/// A piece of the static recipe: only offered in a skate.PARK world.
#[derive(Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct TerrainItem {
    #[serde(flatten)]
    pub item: Item,
    /// Its share of the terrain budget: the triangles of its collision meshes (82865698).
    #[serde(default)]
    pub cost: u32,
}

/// What some items take from the budget.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Load {
    pub objects: usize,
    pub pieces: usize,
    pub cost: u64,
}

#[derive(Resource, Deserialize, Clone, Debug, Default)]
pub(crate) struct Catalog {
    #[serde(default)]
    pub terrain: Vec<TerrainItem>,
    /// The player is in a park, where terrain is offered.
    #[serde(skip)]
    pub in_park: bool,
    /// The only pieces the catalog shows, in any size (SetCatalogFilter 825CD8D0, 828803D8); empty: all of them.
    #[serde(skip)]
    pub only: Vec<String>,
    #[serde(skip)]
    costs: HashMap<String, u32>,
    /// The mods' items and the places each takes in the object budget.
    #[serde(skip)]
    custom: HashMap<String, usize>,
    pub categories: Vec<Category>,
    pub items: Vec<Item>,
    /// The disc's tuning values by Tuning field name (object_dropper.py TUNING).
    #[serde(default)]
    pub tuning: HashMap<String, f32>,
    /// Pieces the export found no model for (object_dropper.py; DLC rows whose model was not read).
    #[serde(default)]
    pub missing: Vec<String>,
    #[serde(skip)]
    pub locks: LockRules,
}

impl Load {
    fn with_piece(self, cost: u32) -> Self {
        Self { pieces: self.pieces + 1, cost: self.cost + u64::from(cost), ..self }
    }

    fn without(self, other: Self) -> Self {
        Self {
            objects: self.objects.saturating_sub(other.objects),
            pieces: self.pieces.saturating_sub(other.pieces),
            cost: self.cost.saturating_sub(other.cost),
        }
    }
}

pub(crate) fn directory(asset_root: &Path) -> PathBuf {
    asset_root.join("private").join("object-dropper")
}

/// The sub-category of the mods' props without one of the catalog's, and the tab it is under.
const CUSTOM_CATEGORY: &str = "custom_props";
const CUSTOM_TAB: &str = "dmo1";

impl Catalog {
    /// List the mods' props, in place of those listed before.
    pub(crate) fn set_custom(&mut self, props: &crate::custom_props::CustomProps) {
        self.categories.retain(|c| c.key != CUSTOM_CATEGORY);
        let before = std::mem::take(&mut self.custom);
        self.items.retain(|i| !before.contains_key(&i.name));
        let mut own = false;
        for prop in props.0.values() {
            let wanted = prop.options.category.as_deref();
            let comp = wanted.and_then(|key| self.categories.iter().find(|c| !c.top_level && c.key == key).and_then(|c| c.comp.clone()));
            if let (Some(key), None) = (wanted, &comp) {
                warn!("SKATE_DROPPER {}: no category {key}; listed under Custom props", prop.name);
            }
            own |= comp.is_none();
            self.items.push(Item {
                piece: prop.name.clone(),
                name: prop.name.clone(),
                comp: comp.unwrap_or_else(|| CUSTOM_CATEGORY.into()),
                arena: String::new(),
                fps_cost: None,
                unlock: None,
                size: Some(0),
                text: Some(prop.options.name.clone()),
            });
            self.custom.insert(prop.name.clone(), prop.options.slots() as usize);
        }
        if own {
            let tabs = || self.categories.iter().filter(|c| c.top_level);
            let parent = tabs().find(|c| c.key == CUSTOM_TAB).or_else(|| tabs().next()).map(|c| c.key.clone());
            self.categories.push(Category {
                key: CUSTOM_CATEGORY.into(),
                parent,
                name: None,
                icon: None,
                top_level: false,
                comp: Some(CUSTOM_CATEGORY.into()),
                order: None,
                text: Some("Custom props".into()),
            });
        }
    }

    fn slots(&self, name: &str) -> usize {
        self.custom.get(name).copied().unwrap_or(1)
    }

    pub(crate) fn load(asset_root: &Path) -> Option<Self> {
        let path = directory(asset_root).join("object-dropper.json");
        let text = std::fs::read_to_string(&path).ok()?;
        match serde_json::from_str::<Self>(&text) {
            Ok(mut catalog) => {
                catalog.costs = catalog.terrain.iter().map(|t| (t.item.piece.clone(), t.cost)).collect();
                Some(catalog)
            }
            Err(error) => {
                warn!("SKATE_DROPPER: {}: {error}", path.display());
                None
            }
        }
    }

    fn sorted<'a>(mut rows: Vec<&'a Category>) -> Vec<&'a Category> {
        rows.sort_by_key(|c| (c.order.unwrap_or(i32::MAX), c.key.clone()));
        rows
    }

    /// The top-level tabs in their order field's order.
    pub(crate) fn tabs(&self) -> Vec<&Category> {
        // Without a terrain export every tab stays, as before.
        let all = (self.in_park || self.terrain.is_empty()) && self.only.is_empty();
        let offers = |tab: &Category| self.sub_categories(&tab.key).iter().any(|s| !self.items_in(&s.key).is_empty());
        Self::sorted(self.categories.iter().filter(|c| c.top_level && (all || offers(c))).collect())
    }

    pub(crate) fn is_terrain(&self, item: &Item) -> bool {
        self.terrain.iter().any(|t| std::ptr::eq(&t.item, item))
    }

    fn load_of<'a>(&self, items: impl Iterator<Item = &'a Placed>) -> Load {
        items.fold(Load::default(), |load, item| match item.tint {
            Some(_) => load.with_piece(self.cost(&item.name)),
            None => Load { objects: load.objects + self.slots(&item.name), ..load },
        })
    }

    fn cost(&self, piece: &str) -> u32 {
        self.costs.get(piece).copied().unwrap_or(0)
    }

    /// A tab's sub-categories (rows whose parent is the tab).
    pub(crate) fn sub_categories(&self, tab: &str) -> Vec<&Category> {
        let offers = |c: &Category| self.only.is_empty() || !self.items_in(&c.key).is_empty();
        Self::sorted(self.categories.iter().filter(|c| !c.top_level && c.parent.as_deref() == Some(tab) && offers(c)).collect())
    }

    /// A sub-category's props: the recipe comp its comp field names (case-insensitive), in recipe order.
    /// The entry counts at the editor's catalog cursor.
    pub(crate) fn shape(&self, editor: &Editor) -> Shape {
        let tabs = self.tabs();
        let subs = tabs.get(editor.tab).map(|t| self.sub_categories(&t.key)).unwrap_or_default();
        let items = subs.get(editor.sub).map_or(0, |s| self.listed(&s.key, editor.size).len());
        let sized = self.selected(editor).is_some_and(|i| i.size() != 0);
        Shape { tabs: tabs.len(), subs: subs.len(), items, refused: None, sized, ..Default::default() }
    }

    /// Where item `name` (a terrain piece by its recipe id) is listed: tab, sub-category, entry and the size filter that shows it.
    fn find(&self, name: &str, size: u8) -> Option<(usize, usize, usize, u8)> {
        self.tabs().iter().enumerate().find_map(|(tab, row)| {
            self.sub_categories(&row.key).iter().enumerate().find_map(|(sub, row)| {
                let item = self.items_in(&row.key).into_iter().find(|i| if self.is_terrain(i) { i.piece == name } else { i.name == name })?;
                let at = |size: u8| self.listed(&row.key, size).iter().position(|i| std::ptr::eq(*i, item)).map(|at| (tab, sub, at, size));
                at(size).or_else(|| at(item.size()))
            })
        })
    }

    /// The item under the editor's catalog cursor.
    pub(crate) fn selected(&self, editor: &Editor) -> Option<&Item> {
        let tab = self.tabs().get(editor.tab)?.key.clone();
        let sub = self.sub_categories(&tab).get(editor.sub)?.key.clone();
        self.listed(&sub, editor.size).get(editor.item).copied()
    }

    /// The item list under the size filter (retail 828803D8, b1175): an item stays when its size matches or either
    /// side has none.
    pub(crate) fn listed(&self, category: &str, size: u8) -> Vec<&Item> {
        let any = size == 0 || !self.only.is_empty();
        self.items_in(category).into_iter().filter(|i| any || i.size() == 0 || i.size() == size).collect()
    }

    pub(crate) fn items_in(&self, category: &str) -> Vec<&Item> {
        let Some(comp) = self.categories.iter().find(|c| c.key == category).and_then(|c| c.comp.as_deref()) else {
            return Vec::new();
        };
        let terrain = self.terrain.iter().filter(|_| self.in_park).map(|t| &t.item);
        let shown = |i: &Item| self.only.is_empty() || self.only.iter().any(|p| p.eq_ignore_ascii_case(&i.piece));
        self.items.iter().chain(terrain).filter(|i| i.comp.eq_ignore_ascii_case(comp) && shown(i)).collect()
    }
}

/// The catalog's props as a collision layer and bodies that are never stepped: the source of each drop's spec.
pub(crate) struct Library {
    layer: crate::skate_world::PropCollisionLayer,
    dynamics: crate::physics::prop_dynamics::PropDynamics,
    by_name: HashMap<String, u32>,
}

impl Library {
    pub(crate) fn load(
        asset_root: &Path,
        material: skate_core::physics::contact::RetailContactMaterial,
        simulation: skate_core::physics::rigid_body::RetailSimulationStep,
    ) -> Option<Self> {
        let directory = directory(asset_root);
        let (layer, dynamics) = crate::skate_world::load_library_layer(
            asset_root,
            &directory.join("object-dropper.props.skate"),
            &directory.join("object-dropper.props.json"),
            "object_dropper",
            material,
            simulation,
        )?;
        let by_name = dynamics
            .ids()
            .filter_map(|id| Some((dynamics.template_of(id)?.split_once('/')?.1.to_owned(), id)))
            .collect::<HashMap<_, _>>();
        info!("SKATE_DROPPER library: {} props", by_name.len());
        Some(Self { layer, dynamics, by_name })
    }

    pub(crate) fn len(&self) -> usize {
        self.by_name.len()
    }

    /// A runtime spec (template, collision triangles, physics, type data) and packed surface for prop `name`.
    pub(crate) fn spec(&self, name: &str) -> Option<(crate::physics::prop_dynamics::RuntimeProp, u32)> {
        let id = *self.by_name.get(name)?;
        let mut spec = self.dynamics.copy_spec(id)?;
        let entry = self.layer.instances().get(self.dynamics.instance_of(id)?)?;
        spec.local = entry.local_points().to_vec();
        let surface = self.layer.world().triangles().get(entry.range.start)?.tag;
        Some((spec, surface))
    }
}

/// The `FEObjectDropperScreenMode_*` constants the host registers for the objectdropper movie (value = index; retail
/// table 0x8302C440, b1171 section 1).
pub(crate) const SCREEN_MODES: [&str; 30] = [
    "FreeCam", "Catalog", "Manipulate", "Refresh", "NextCategory", "PreviousCategory", "NextSubCategory",
    "PreviousSubCategory", "NextItem", "PreviousItem", "NextType", "PreviousType", "SnapObject", "MoveOnLockedAxis",
    "RotateObject", "GroupSelect", "HideSelection", "ShowSelection", "Delete", "RefreshFengShui", "EnableUI",
    "DisableUI", "RefreshDuplicate", "RefreshFineTune", "RefreshSize", "ShowLockAxis", "ShowRotate", "RefreshInfo",
    "GotoSubCategories", "GotoItems",
];

/// The `FEObjectQuickMenuScreenMode_*` constants for the objectquickmenu movie (retail table 0x8302C4B8).
pub(crate) const QUICK_MENU_MODES: [&str; 26] = [
    "EnableColor", "EnableBranding", "EnableStyle", "EnableOptions", "EnableCopy", "EnablePaste", "EnableUndo",
    "EnableRedo", "ActivateOptionsMenu", "ActivateQuickMenu", "ActivateColorMenu", "ActivateStyleMenu",
    "ActivateBrandingMenu", "RefreshSnap", "RefreshCollision", "RefreshInvertYAxis", "RefreshInvertXAxis",
    "RefreshCursorSpeed", "EnableSnap", "EnableCollision", "EnableInvertYAxis", "EnableInvertXAxis", "EnableCursor",
    "RefreshCursor", "RefreshColourMenuButtonCallouts", "RefreshPropertiesMenuButtonCallouts",
];

pub(crate) fn screen_mode(name: &str) -> u8 {
    SCREEN_MODES.iter().position(|m| *m == name).expect("known dropper screen mode") as u8
}

/// The dropper screen's state (retail screen +0x44, set by 825CC4F8; HandleButton 825C8D38 dispatches on it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum EditorState {
    #[default]
    FreeCam,
    Catalog,
    Manipulate,
    /// Collecting several placed objects (825C9818).
    GroupSelect,
}

/// Pad events the editor reacts to (retail FE event ids: the Apt key table, b1171 section 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EditorEvent {
    Start,
    A,
    B,
    X,
    Y,
    /// Retail Apt keys 46 / 48.
    AUp,
    YUp,
    /// Select / Back (retail Apt key 1).
    Back,
    RbDown,
    RbUp,
    RtDown,
    RtUp,
    LtDown,
    /// D-pad or left stick up / down (retail Apt keys 12 / 13).
    Up,
    Down,
    /// D-pad or left stick left / right (retail Apt keys 14 / 15); only the quick menu uses them.
    Left,
    Right,
    /// The left stick pressed in (retail Apt key 11).
    L3,
}

/// How many entries the catalog cursor can step through right now (the editor stays free of catalog data).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Shape {
    pub tabs: usize,
    pub subs: usize,
    pub items: usize,
    /// A on the item is refused: locked (UnlockMgr kind 7) or over the budget (8288EE08), b1174. With an object in
    /// hand: placing it is refused (8288EF58).
    pub refused: Option<&'static str>,
    /// The selected item has a size class (X cycles the filter only then, 825CAC18 via 8287EBA8).
    pub sized: bool,
    /// A placed object is under the view.
    pub hover: bool,
    /// The duplicate button (LB) is down.
    pub copying: bool,
    /// The budget has no room for a copy of what is selected.
    pub copy_full: bool,
    /// Some object is placed.
    pub placed: bool,
    /// Objects in the group select.
    pub grouped: usize,
    /// The object in hand was placed before.
    pub moved: bool,
    /// The spot of the object in hand is refused (8288D280 false).
    pub blocked: bool,
}

/// What the editor asks the game to do for one event.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum EditorAction {
    /// Post `FEObjectDropperScreenMode_<value>` to the movie.
    Mode(u8),
    Leave,
    /// Take the item under the catalog cursor into the hand (retail 825CAC18 A on an item, b1174).
    Pick,
    /// A that retail refuses: a locked or too expensive item, or placing over the budget.
    Refused(&'static str),
    Place,
    /// Turn the object in hand back to how the dropper opened (82888DA8).
    Reset,
    Delete,
    /// Delete the placed object under the view (8288D798); `first` keeps the layout for undo.
    DeleteUnder { first: bool },
    /// Take the group, else the placed object under the view, in hand (8288D418).
    Take,
    /// Take a copy of what was just placed, else of the group or the object under the view, in hand (8288D1F0).
    Copy,
    /// Start a group with the object under the view (82889EA8).
    GroupStart,
    /// The object under the view joins (8287A750) or leaves (8287AA70) the group.
    GroupAdd,
    GroupRemove,
    /// Forget the group; its objects stay placed.
    GroupClear,
    Sound(&'static str),
    CopyFull,
    /// Let go of a placed object: it goes back where it was.
    PutBack,
    Blocked,
    /// Move the catalog cursor to the one item in hand (82881C00).
    ShowItem,
    /// Back: open the quick menu (825C9F88).
    QuickMenu,
}

/// What a held button does in the group select (screen +0x2DC: 0, 1, 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum Selecting {
    #[default]
    Nothing,
    Add,
    Remove,
}

/// Y held in free cam (screen +0x2B4 counts to +0x2B8), in front-end updates.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct DeleteRepeat {
    pub wait: f32,
    /// None before the first repeat: [`GroupRules::delete_repeat`].
    pub every: Option<f32>,
}

/// The dropper's button handling (retail free cam 825CBB18, catalog 825CAC18, manipulate 825CA178, group select 825C9818,
/// held buttons 825C84A8). The movie side draws from the posted modes; the game side runs the actions.
#[derive(Debug)]
pub(crate) struct Editor {
    pub state: EditorState,
    /// Editor sub-state while a shoulder button is held: RB moves on a locked axis, RT rotates.
    pub lock_axis: bool,
    pub rotating: bool,
    /// Catalog cursor (retail screen +0x68 tab, +0x70 sub-category, +0x78 item) and focus (+0x2CF clear = item list).
    pub tab: usize,
    pub sub: usize,
    pub item: usize,
    pub in_items: bool,
    /// The item list's size filter (catalog list +0x100): 1 at start (8287FB38), X steps 1, 2, 3, 1; 0 / 4 stay.
    pub size: u8,
    /// Seconds A has been down in free cam (screen +0x20C, +0x208).
    pub pressed: Option<f32>,
    /// Y is down in free cam after deleting an object (screen +0x22B).
    pub deleting: Option<DeleteRepeat>,
    pub selecting: Selecting,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            state: EditorState::default(),
            lock_axis: false,
            rotating: false,
            tab: 0,
            sub: 0,
            item: 0,
            in_items: false,
            size: 1,
            pressed: None,
            deleting: None,
            selecting: Selecting::Nothing,
        }
    }
}

/// Step an index with wrap-around (retail steps only when the count is at least 2).
fn step(index: usize, count: usize, forward: bool) -> Option<usize> {
    (count >= 2).then(|| if forward { (index + 1) % count } else { (index + count - 1) % count })
}

impl Editor {
    pub(crate) fn handle(&mut self, event: EditorEvent, holding: bool, shape: Shape) -> Vec<EditorAction> {
        use EditorAction::*;
        use EditorEvent::*;
        match (self.state, event) {
            // Catalog (825CAC18, b1174): RT / LT step tabs and focus the sub-category list, Up / Down step the focused
            // list, A opens a sub-category's items or takes the item, B backs out one level, X re-sizes an item.
            (EditorState::Catalog, RtDown | LtDown) => match step(self.tab, shape.tabs, event == RtDown) {
                Some(tab) => {
                    (self.tab, self.sub, self.item, self.in_items) = (tab, 0, 0, false);
                    vec![Mode(screen_mode(if event == RtDown { "NextCategory" } else { "PreviousCategory" }))]
                }
                None => Vec::new(),
            },
            (EditorState::Catalog, Up | Down) if self.in_items => match step(self.item, shape.items, event == Down) {
                Some(item) => {
                    self.item = item;
                    vec![Mode(screen_mode(if event == Down { "NextItem" } else { "PreviousItem" }))]
                }
                None => Vec::new(),
            },
            (EditorState::Catalog, Up | Down) => match step(self.sub, shape.subs, event == Down) {
                Some(sub) => {
                    (self.sub, self.item) = (sub, 0);
                    vec![Mode(screen_mode(if event == Down { "NextSubCategory" } else { "PreviousSubCategory" }))]
                }
                None => Vec::new(),
            },
            (EditorState::Catalog, A) if !self.in_items => {
                if shape.subs == 0 {
                    return Vec::new();
                }
                (self.in_items, self.item) = (true, 0);
                vec![Mode(screen_mode("GotoItems"))]
            }
            (EditorState::Catalog, A) => {
                if shape.items == 0 {
                    return Vec::new();
                }
                if let Some(why) = shape.refused {
                    return vec![Refused(why)];
                }
                self.state = EditorState::Manipulate;
                vec![Pick, Mode(screen_mode("Manipulate"))]
            }
            (EditorState::Catalog, B) if self.in_items => {
                self.in_items = false;
                vec![Mode(screen_mode("GotoSubCategories"))]
            }
            (EditorState::Catalog, B) => {
                self.state = EditorState::FreeCam;
                vec![Mode(screen_mode("FreeCam"))]
            }
            (EditorState::Catalog, X) if self.in_items && shape.sized => {
                // 825D1948; the list is rebuilt from the new filter and the cursor re-checked by the caller.
                self.size = match self.size {
                    1 => 2,
                    2 => 3,
                    3 => 1,
                    other => other,
                };
                vec![Mode(screen_mode("RefreshSize"))]
            }
            // 825CBB18 / 825CA178; the catalog only from the item list on an unlocked item (82882060).
            (EditorState::FreeCam | EditorState::Manipulate, Back) => vec![QuickMenu],
            (EditorState::Catalog, Back) if self.in_items && shape.items > 0 && shape.refused != Some("locked") => vec![QuickMenu],
            (EditorState::FreeCam, Start | B) => vec![Leave],
            (EditorState::FreeCam, X) if !holding => {
                self.state = EditorState::Catalog;
                vec![Mode(screen_mode("Catalog"))]
            }
            // 825CBB18, doc 31 "Copying and moving placed objects": A acts on release, holding it starts the group select.
            (EditorState::FreeCam, A) if !holding && shape.placed => {
                self.pressed = Some(0.0);
                Vec::new()
            }
            (EditorState::FreeCam, AUp) => {
                if self.pressed.take().is_none() || holding || !shape.hover {
                    return Vec::new();
                }
                if shape.copying && shape.copy_full {
                    return vec![CopyFull];
                }
                self.state = EditorState::Manipulate;
                let mode = Mode(screen_mode("Manipulate"));
                if shape.copying { vec![Copy, Sound(COPY_SOUND), mode] } else { vec![Take, Sound(TAKE_SOUND), mode] }
            }
            // 825CC400.
            (EditorState::FreeCam, Y) if !holding && shape.hover => {
                self.deleting = Some(DeleteRepeat::default());
                vec![DeleteUnder { first: true }, Mode(screen_mode("RefreshFengShui")), Sound(DELETE_SOUND), Mode(screen_mode("Delete"))]
            }
            (EditorState::FreeCam, YUp) => {
                self.deleting = None;
                vec![Mode(screen_mode("FreeCam"))]
            }
            // 825C9818, doc 31 "Group select".
            (EditorState::GroupSelect, Back) => vec![QuickMenu],
            (EditorState::GroupSelect, B) => {
                self.state = EditorState::FreeCam;
                vec![Sound(CANCEL_SOUND), GroupClear, Mode(screen_mode("FreeCam"))]
            }
            (EditorState::GroupSelect, A) => {
                self.selecting = Selecting::Add;
                vec![Sound("core_a_button")]
            }
            (EditorState::GroupSelect, Y) => {
                self.selecting = Selecting::Remove;
                vec![Sound("core_y_button")]
            }
            (EditorState::GroupSelect, AUp | YUp) => {
                self.selecting = Selecting::Nothing;
                Vec::new()
            }
            // Retail plays no sound for the copy of a group.
            (EditorState::GroupSelect, X) if shape.grouped > 0 => {
                if shape.copying && shape.copy_full {
                    return vec![CopyFull];
                }
                self.state = EditorState::Manipulate;
                let mode = Mode(screen_mode("Manipulate"));
                if shape.copying { vec![Copy, mode] } else { vec![Take, Sound(TAKE_SOUND), mode] }
            }
            // 825CA178 key 5: not while RB or RT is held.
            (EditorState::Manipulate, X) if holding && !self.lock_axis && !self.rotating => {
                self.state = EditorState::Catalog;
                vec![ShowItem, Delete, Mode(screen_mode("Catalog"))]
            }
            // 825CA178 keys 6, 7, 50, 51: the first of RB and RT counts until it is let go.
            (EditorState::Manipulate, RbDown) if !self.rotating => {
                self.lock_axis = true;
                vec![Mode(screen_mode("MoveOnLockedAxis"))]
            }
            (EditorState::Manipulate, RtDown) if !self.lock_axis => {
                self.rotating = true;
                vec![Mode(screen_mode("RotateObject"))]
            }
            (state, RbUp | RtUp) => {
                let on = if event == RbUp { &mut self.lock_axis } else { &mut self.rotating };
                let was = std::mem::take(on);
                if was && state == EditorState::Manipulate { vec![Mode(screen_mode("Manipulate"))] } else { Vec::new() }
            }
            (EditorState::Manipulate, L3) if holding => vec![Reset],
            // 825CA178 key 2: over the budget the object stays in hand.
            (EditorState::Manipulate, A) if holding && shape.refused == Some(TOO_MANY) => {
                vec![Refused(TOO_MANY), Mode(screen_mode("RefreshFengShui"))]
            }
            (EditorState::Manipulate, A) if holding && shape.blocked => vec![Blocked, Mode(screen_mode("RefreshFengShui"))],
            (EditorState::Manipulate, A) if holding => {
                let mode = Mode(screen_mode("RefreshFengShui"));
                if shape.copying && !shape.copy_full {
                    return vec![Place, Sound(PLACE_SOUND), Copy, mode];
                }
                self.state = EditorState::FreeCam;
                if shape.copying { vec![Place, Sound(PLACE_SOUND), CopyFull, mode] } else { vec![Place, Sound(PLACE_SOUND), mode] }
            }
            // 825CA178 key 3: let go without placing; a new object is gone.
            (EditorState::Manipulate, B) => {
                self.state = EditorState::FreeCam;
                let mode = Mode(screen_mode("RefreshFengShui"));
                match holding {
                    true if shape.moved => vec![Sound(CANCEL_SOUND), PutBack, mode],
                    true => vec![Sound(CANCEL_SOUND), Delete, mode],
                    false => vec![Sound(CANCEL_SOUND), mode],
                }
            }
            (EditorState::Manipulate, Y) if holding => {
                self.state = EditorState::FreeCam;
                vec![Delete, Sound(DELETE_SOUND), Mode(screen_mode("Delete"))]
            }
            _ => Vec::new(),
        }
    }

    /// Forget the buttons that are down.
    pub(crate) fn let_go(&mut self) {
        (self.pressed, self.deleting, self.selecting) = (None, None, Selecting::Nothing);
    }

    /// The held buttons, once per update (825C84A8).
    pub(crate) fn tick(&mut self, seconds: f32, shape: Shape, rules: &GroupRules) -> Vec<EditorAction> {
        use EditorAction::*;
        match self.state {
            EditorState::FreeCam => {
                self.selecting = Selecting::Nothing;
                if let Some(repeat) = &mut self.deleting {
                    let every = repeat.every.unwrap_or(rules.delete_repeat);
                    repeat.wait += seconds * FRONT_END_UPDATES_PER_SECOND;
                    if !shape.hover || repeat.wait < every.max(1.0) {
                        return Vec::new();
                    }
                    *repeat = DeleteRepeat { wait: 0.0, every: Some((every / 2.0).trunc()) };
                    return vec![DeleteUnder { first: false }, Sound(DELETE_SOUND), Mode(screen_mode("RefreshFengShui"))];
                }
                let Some(held) = &mut self.pressed else { return Vec::new() };
                *held += seconds;
                if *held <= rules.hold {
                    return Vec::new();
                }
                self.pressed = None;
                (self.state, self.selecting) = (EditorState::GroupSelect, Selecting::Add);
                vec![Mode(screen_mode("GroupSelect")), Sound(GROUP_SOUND), GroupStart]
            }
            EditorState::GroupSelect => {
                (self.pressed, self.deleting) = (None, None);
                match self.selecting {
                    Selecting::Add if shape.hover => vec![GroupAdd],
                    Selecting::Remove if shape.hover => vec![GroupRemove],
                    _ => Vec::new(),
                }
            }
            EditorState::Catalog | EditorState::Manipulate => {
                self.let_go();
                Vec::new()
            }
        }
    }
}

/// Front-end sound records of the dropper (825CBB18, 825CA178, 825C9818, 825CC4F8).
const TAKE_SOUND: &str = "sp_object_pickup";
const COPY_SOUND: &str = "sp_duplicate";
const PLACE_SOUND: &str = "sp_object_drop";
const DELETE_SOUND: &str = "sp_object_delete";
const CANCEL_SOUND: &str = "sp_object_cancel";
const GROUP_SOUND: &str = "sp_group_select";

/// The group select and the held buttons of free cam (825C84A8, 8287A750).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GroupRules {
    /// Seconds A is held before the group select starts.
    pub hold: f32,
    /// Objects a group holds (8287A4A0).
    pub cap: usize,
    /// Meters from the group's middle to an object's box along each world axis (0x8218155C).
    pub reach: f32,
    /// Front-end updates until a held Y deletes the next object; halved after each one.
    pub delete_repeat: f32,
}

impl Default for GroupRules {
    fn default() -> Self {
        Self { hold: 0.2, cap: 50, reach: 70.0, delete_repeat: 60.0 }
    }
}

/// Speeds per retail update in one editor mode (class objectdropper, records free_cam and manipulate).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ModeSpeeds {
    /// Left stick (BF2D64741246823F).
    pub cursor: f32,
    /// D-pad up / down (23E188CB1C0B3760).
    pub elevate: f32,
    /// D-pad right / left along the camera's view (0756B823F352DA22).
    pub along_view: f32,
    /// Right stick in radians (D5ABC2A4567B072F / E2A0591E7E13858C).
    pub yaw: f32,
    pub pitch: f32,
    /// D-pad right / left with an object in hand, meters (5A1E29986CA4DCFC).
    pub zoom: f32,
    /// Factor on the cursor speeds at the nearest and the farthest zoom (the ends of the straight curve D6BCD32064145E72).
    pub near: f32,
    pub far: f32,
}

impl ModeSpeeds {
    fn set(&mut self, key: &str, value: f32) {
        match key {
            "cursor_speed" => self.cursor = value,
            "elevate_speed" => self.elevate = value,
            "view_speed" => self.along_view = value,
            "yaw_speed" => self.yaw = value,
            "pitch_speed" => self.pitch = value,
            "zoom_speed" => self.zoom = value,
            "near_factor" => self.near = value,
            "far_factor" => self.far = value,
            _ => {}
        }
    }
}

/// The dropper's tuning (research b1172). Retail reads these from the disc classes objectdropper / editor_cursor
/// (skater-collections); a mod can override any of them.
#[derive(Resource, Clone, Debug, PartialEq)]
pub(crate) struct Tuning {
    /// With empty hands and with an object in hand.
    pub free: ModeSpeeds,
    pub held: ModeSpeeds,
    /// Height ramp: start, growth per update, cap (retail constants 820D06C0 / 820994B4 / 82063B08).
    pub elevate_ramp: [f32; 3],
    /// Horizontal radius and height limit around the anchor (editor_cursor 893DA1B966231D76 / 0B2454C666410860).
    pub radius: f32,
    pub height: f32,
    /// Smackable meter caps (8288EA18 / 8288EB40): selection plus placed objects stay within both.
    pub smackable_caps: [f32; 2],
    /// Terrain meter caps (8288EBE8): cost and pieces.
    pub terrain_caps: [f32; 2],
    /// Meter warning threshold (8288F1B8).
    pub warning: f32,
    /// Quick menu: cursor speed range and step, undo entries.
    pub quick: park_quick_menu::Limits,
    /// Look-down range in degrees with empty hands and with an object in hand (editor_camera record +8 / +10, +4 / +C).
    pub camera_pitch_free: [f32; 2],
    pub camera_pitch_held: [f32; 2],
    /// Meters from the camera to the object in hand: at the start, and the zoom range (7F9E4FD28E069D0B / C1D41A1A66112171).
    pub camera_distance: f32,
    pub camera_zoom: [f32; 2],
    /// Share of the way to the wanted distance per update (editor_camera record +0).
    pub camera_zoom_ease: f32,
    /// Meters along the view in which a placed park piece is targeted. NOT RETAIL YET (doc 31).
    pub pick_reach: f32,
    pub camera_start: CameraStart,
    /// Radius of the camera's wall test (0x82181B90).
    pub camera_radius: f32,
    pub placement: Placement,
    pub group: GroupRules,
    pub rotate: RotateRules,
    pub steps: park_axis_lock::StepRules,
    pub look: crate::piece_look::LookTuning,
    pub snap: skate_core::park_snap::SnapTuning,
    /// The previewed object: radians per update (820D71E8), and the half angle its box's diagonal is fitted to (822F8B48).
    pub preview_turn: f32,
    pub preview_angle: f32,
    /// What the catalog darkens the world to, 0 to 255 (825D8E68).
    pub catalog_tint: f32,
}

/// Where the first camera may stand (class DCB447FD9C71C581, row F1A085A8C2D3F551; 82515A38).
/// docs/hails-additions/31-retail-menus.md#start-camera-walls-and-refused-spots
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CameraStart {
    pub columns: u32,
    pub rows: u32,
    /// Degrees above the horizon: the first row, and where the rows end.
    pub pitch: [f32; 2],
    pub reach: f32,
    /// A direction is taken at once when it is free for more than this many meters.
    pub clear: f32,
    pub lead: f32,
    pub radius: f32,
    pub height: f32,
}

/// Turning the object in hand with RT held (8288C310 sub-state 2, 82888CE0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RotateRules {
    /// Radians per flick of the stick, and at most this many per update on the way.
    pub step: f32,
    pub speed: f32,
    /// Radians per update at full stick with LT held (GodHand_AdvancedModifier).
    pub fine: f32,
}

impl Default for RotateRules {
    fn default() -> Self {
        Self { step: std::f32::consts::FRAC_PI_2, speed: 0.15, fine: 0.04 }
    }
}

/// The placement test (82882E68, 82883068, 82C4C948 for loose objects, 8287CF00 for park pieces).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Placement {
    /// Off: every spot is allowed.
    pub enabled: bool,
    /// Objects closer than this overlap (0x82063A48).
    pub margin: f32,
    /// The park pieces' own values; its ray also serves the objects.
    pub piece: skate_core::park_placement::PlacementTuning,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            free: ModeSpeeds { cursor: 0.3, elevate: 0.1, along_view: 0.3, yaw: 0.04, pitch: 0.02, zoom: 1.0, near: 1.0, far: 1.0 },
            held: ModeSpeeds { cursor: 0.5, elevate: 0.15, along_view: 0.0, yaw: 0.04, pitch: 0.03, zoom: 0.7, near: 0.2, far: 1.5 },
            elevate_ramp: [0.3, 0.15, 3.0],
            radius: 9.0,
            height: 7.0,
            smackable_caps: [47.0, 48.0],
            terrain_caps: [200_000.0, 748.0],
            warning: 0.75,
            quick: Default::default(),
            camera_pitch_free: [-80.0, 60.0],
            camera_pitch_held: [5.0, 80.0],
            camera_distance: 8.0,
            camera_zoom: [5.0, 40.0],
            camera_zoom_ease: 0.7,
            pick_reach: 40.0,
            camera_start: CameraStart { columns: 8, rows: 3, pitch: [30.0, 20.0], reach: 12.0, clear: 8.0, lead: 0.5, radius: 0.5, height: 2.0 },
            camera_radius: 0.4,
            placement: Placement { enabled: true, margin: 0.001, piece: Default::default() },
            group: GroupRules::default(),
            rotate: RotateRules::default(),
            steps: Default::default(),
            look: Default::default(),
            snap: Default::default(),
            preview_turn: 0.01,
            preview_angle: std::f32::consts::FRAC_PI_8,
            catalog_tint: 30.0,
        }
    }
}

impl Tuning {
    /// The defaults with the catalog's disc values over them.
    pub(crate) fn from_catalog(catalog: &Catalog) -> Self {
        let mut tuning = Self::default();
        for (key, value) in &catalog.tuning {
            match key.as_str() {
                "radius" => tuning.radius = *value,
                "height" => tuning.height = *value,
                "cursor_speed_min" => tuning.quick.speed_min = *value,
                "cursor_speed_max" => tuning.quick.speed_max = *value,
                "cursor_speed_step" => tuning.quick.speed_step = *value,
                "undo_entries" => tuning.quick.history = *value as usize,
                "object_cap" => tuning.smackable_caps[0] = *value,
                "object_cap_total" => tuning.smackable_caps[1] = *value,
                "terrain_cost_cap" => tuning.terrain_caps[0] = *value,
                "terrain_piece_cap" => tuning.terrain_caps[1] = *value,
                "budget_warning" => tuning.warning = *value,
                "camera_pitch_free_min" => tuning.camera_pitch_free[0] = *value,
                "camera_pitch_free_max" => tuning.camera_pitch_free[1] = *value,
                "camera_pitch_held_min" => tuning.camera_pitch_held[0] = *value,
                "camera_pitch_held_max" => tuning.camera_pitch_held[1] = *value,
                "camera_distance" => tuning.camera_distance = *value,
                "camera_zoom_min" => tuning.camera_zoom[0] = *value,
                "camera_zoom_max" => tuning.camera_zoom[1] = *value,
                "camera_zoom_ease" => tuning.camera_zoom_ease = *value,
                "pick_reach" => tuning.pick_reach = *value,
                "preview_turn" => tuning.preview_turn = *value,
                "preview_angle" => tuning.preview_angle = value.clamp(0.05, 1.5),
                "catalog_tint" => tuning.catalog_tint = value.clamp(0.0, 255.0),
                "camera_radius" => tuning.camera_radius = value.max(0.0),
                "camera_start_columns" => tuning.camera_start.columns = *value as u32,
                "camera_start_rows" => tuning.camera_start.rows = *value as u32,
                "camera_start_pitch_first" => tuning.camera_start.pitch[0] = *value,
                "camera_start_pitch_end" => tuning.camera_start.pitch[1] = *value,
                "camera_start_reach" => tuning.camera_start.reach = *value,
                "camera_start_clear" => tuning.camera_start.clear = *value,
                "camera_start_lead" => tuning.camera_start.lead = *value,
                "camera_start_radius" => tuning.camera_start.radius = value.max(0.0),
                "camera_start_height" => tuning.camera_start.height = *value,
                "placement_test" => tuning.placement.enabled = *value != 0.0,
                "placement_ray" => tuning.placement.piece.ray = value.max(0.01),
                "placement_ray_radius" => tuning.placement.piece.ray_radius = value.max(0.0),
                "placement_bounds_margin" => tuning.placement.piece.bounds_margin = *value,
                "placement_shrink" => tuning.placement.piece.shrink = value.max(0.0),
                "placement_touch" => tuning.placement.piece.touch = value.max(0.0),
                "placement_stack" => tuning.placement.piece.stack = (*value as usize).max(1),
                "placement_contacts" => tuning.placement.piece.contacts = *value as usize,
                "placement_margin" => tuning.placement.margin = *value,
                "group_hold" => tuning.group.hold = *value,
                "group_cap" => tuning.group.cap = *value as usize,
                "group_reach" => tuning.group.reach = *value,
                "delete_repeat" => tuning.group.delete_repeat = *value,
                "rotate_step" => tuning.rotate.step = value.to_radians(),
                "rotate_speed" => tuning.rotate.speed = value.max(0.0),
                "rotate_fine" => tuning.rotate.fine = *value,
                "lock_step" => tuning.steps.step = value.max(0.0),
                "lock_step_far" => tuning.steps.far = value.max(0.0),
                "lock_far_after" => tuning.steps.far_after = *value as u32,
                "lock_speed" => tuning.steps.speed = value.max(0.0),
                "snap_reach" => tuning.snap.reach = value.max(0.0),
                "snap_facing" => tuning.snap.facing_deg = *value,
                "snap_alike" => tuning.snap.alike_weight = value.max(0.0),
                "snap_grid" => tuning.snap.grid = value.max(0.05),
                "snap_edge" => tuning.snap.edge = value.max(0.0),
                "snap_level" => tuning.snap.level = *value,
                "snap_gather" => tuning.snap.gather = value.max(0.0),
                key => {
                    if tuning.look.set(key, *value) {
                        continue;
                    }
                    if let Some(key) = key.strip_prefix("free_") {
                        tuning.free.set(key, *value);
                    } else if let Some(key) = key.strip_prefix("held_") {
                        tuning.held.set(key, *value);
                    }
                }
            }
        }
        tuning
    }

    pub(crate) fn speeds(&self, holding: bool) -> &ModeSpeeds {
        if holding { &self.held } else { &self.free }
    }

    /// The smackable meter for `placed` dropped objects plus `selection` more: max over both caps.
    pub(crate) fn smackable(&self, placed: usize, selection: usize) -> f32 {
        let [a, b] = self.smackable_caps;
        (selection as f32 / a).max(selection as f32 / b) + (placed as f32 / a).max(placed as f32 / b)
    }

    /// Whether `selection` more objects fit (retail 8288EE08: the meter stays at or under 1.0).
    pub(crate) fn fits(&self, placed: usize, selection: usize) -> bool {
        self.smackable(placed, selection) <= 1.0
    }

    /// The terrain meter (8288ED40).
    pub(crate) fn terrain(&self, used: Load, more: Load) -> f32 {
        let meter = |l: Load| (l.cost as f32 / self.terrain_caps[0]).max(l.pieces as f32 / self.terrain_caps[1]);
        meter(used) + meter(more)
    }

    /// 8288EF58: every meter has room for `more`.
    pub(crate) fn room(&self, used: Load, more: Load) -> bool {
        self.fits(used.objects, more.objects) && self.terrain(used, more) <= 1.0
    }
}

/// The placement cursor (retail editor update 8288C310 and move 828883D8): camera-relative moves, clamped to a
/// cylinder around the anchor set when the dropper opens.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Cursor {
    pub position: [f32; 3],
    /// The clamp center, when the editor opened with one (retail editor +0x14D0; the open-world dropper passes none,
    /// research b1173).
    pub anchor: Option<[f32; 3]>,
    ramp: f32,
}

impl Cursor {
    pub(crate) fn new(start: [f32; 3], anchor: Option<[f32; 3]>, tuning: &Tuning) -> Self {
        Self { position: start, anchor, ramp: tuning.elevate_ramp[0] }
    }

    /// `frames` retail updates: `stick` (x right, y forward, each already cubed like the GodHand bindings), `elevate` (+1 up,
    /// -1 down, 0 none), `forward` the camera's flat forward, `speed` the cursor-speed option times the zoom curve.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn update(&mut self, stick: [f32; 2], elevate: f32, forward: [f32; 2], speed: f32, speeds: &ModeSpeeds, tuning: &Tuning, frames: f32) {
        let side = [-forward[1], forward[0]];
        let step = speeds.cursor * speed * frames;
        let mut p = self.position;
        p[0] += (stick[0] * side[0] + stick[1] * forward[0]) * step;
        p[2] += (stick[0] * side[1] + stick[1] * forward[1]) * step;
        let [start, grow, cap] = tuning.elevate_ramp;
        if elevate == 0.0 {
            self.ramp = start;
        } else {
            p[1] += elevate * speeds.elevate * speed * self.ramp * frames;
            self.ramp = (self.ramp + grow * frames).min(cap);
        }
        if let Some(anchor) = self.anchor {
            let (dx, dz) = (p[0] - anchor[0], p[2] - anchor[2]);
            let d = (dx * dx + dz * dz).sqrt();
            if d > tuning.radius {
                p[0] = anchor[0] + dx / d * tuning.radius;
                p[2] = anchor[2] + dz / d * tuning.radius;
            }
            p[1] = p[1].clamp(anchor[1] - tuning.height, anchor[1] + tuning.height);
        }
        self.position = p;
    }
}

/// The world step 82859E70 updates the editor (8288BAF0) once per 1/60 s; its speeds are per update.
pub(crate) const UPDATES_PER_SECOND: f32 = 60.0;
/// The front end's update rate, assumed (doc 31).
const FRONT_END_UPDATES_PER_SECOND: f32 = 30.0;

/// The editor camera (retail 8288CE40 / 82886CC8): at the cursor with empty hands, orbiting it with an object in hand.
/// docs/hails-additions/31-retail-menus.md#object-dropper-quick-menu
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct EditorCamera {
    pub yaw: f32,
    /// Radians below the horizon.
    pub pitch: f32,
    pub distance: f32,
    /// The distance the zoom asks for; `distance` follows it.
    pub wanted: f32,
}

impl EditorCamera {
    /// `frames` retail updates of the right stick (x right, y up). Both axes turn the other way with an object in hand.
    pub(crate) fn turn(&mut self, stick: [f32; 2], holding: bool, options: &park_quick_menu::Options, tuning: &Tuning, frames: f32) {
        let sign = |flip: bool| if flip { -1.0 } else { 1.0 };
        let [x, y] = stick.map(|v| v * v * v * sign(!holding) * frames);
        let speeds = tuning.speeds(holding);
        self.yaw += x * sign(options.invert_x) * speeds.yaw;
        self.pitch += y * sign(options.invert_y) * speeds.pitch;
        let [low, high] = if holding { tuning.camera_pitch_held } else { tuning.camera_pitch_free };
        self.pitch = self.pitch.max(low.to_radians()).min(high.to_radians());
    }

    /// `frames` retail updates of the zoom (+1 in, -1 out) with an object in hand.
    pub(crate) fn zoom(&mut self, input: f32, tuning: &Tuning, frames: f32) {
        let [near, far] = tuning.camera_zoom;
        self.wanted = (self.wanted - input * tuning.held.zoom * frames).max(near).min(far);
        self.distance += (self.wanted - self.distance) * (1.0 - (1.0 - tuning.camera_zoom_ease).max(0.0).powf(frames));
    }

    /// What the zoom makes of the cursor speeds.
    pub(crate) fn speed_factor(&self, holding: bool, tuning: &Tuning) -> f32 {
        let ([near, far], speeds) = (tuning.camera_zoom, tuning.speeds(holding));
        let share = if far > near { ((self.distance - near) / (far - near)).clamp(0.0, 1.0) } else { 0.0 };
        speeds.near + (speeds.far - speeds.near) * share
    }

    pub(crate) fn look(&self) -> [f32; 3] {
        let (s, c) = self.pitch.sin_cos();
        [self.yaw.sin() * c, -s, self.yaw.cos() * c]
    }

    /// Where the camera stands for a cursor at `cursor`.
    pub(crate) fn eye(&self, cursor: [f32; 3], holding: bool) -> [f32; 3] {
        let back = if holding { self.distance } else { 0.0 };
        let look = self.look();
        std::array::from_fn(|i| cursor[i] - look[i] * back)
    }

    /// Look from `eye` at `target` (82886B78).
    pub(crate) fn aim(&mut self, eye: [f32; 3], target: [f32; 3]) {
        let to = sub(target, eye);
        let length = dot(to, to).sqrt();
        if length <= CAMERA_EPSILON {
            return;
        }
        if to[0].hypot(to[2]) > CAMERA_EPSILON {
            self.yaw = to[0].atan2(to[2]);
        }
        self.pitch = (-to[1] / length).clamp(-1.0, 1.0).asin();
        self.distance = length;
    }

    /// Where a picked object goes (8288D1F0): `distance` in front of the camera.
    pub(crate) fn ahead(&self, eye: [f32; 3]) -> [f32; 3] {
        let look = self.look();
        std::array::from_fn(|i| eye[i] + look[i] * self.distance)
    }
}

const CAMERA_EPSILON: f32 = f32::EPSILON;

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| a[i] - b[i])
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// A camera ray's nearest hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CameraHit {
    pub fraction: f32,
    pub position: [f32; 3],
    pub normal: [f32; 3],
}

/// 82886500: keep the camera out of walls on its way from `from` to `to`. With an object in hand (`orbits`) it comes closer to
/// it, else it slides along the wall. None: `to` stands.
pub(crate) fn camera_fit(target: [f32; 3], from: [f32; 3], to: [f32; 3], orbits: bool, cast: impl Fn([f32; 3], [f32; 3]) -> Option<CameraHit>) -> Option<[f32; 3]> {
    let (arm, moved) = (sub(target, to), sub(to, from));
    let orbits = orbits && dot(arm, arm) > CAMERA_EPSILON;
    let moves = dot(moved, moved) > CAMERA_EPSILON;
    if !orbits && !moves {
        return None;
    }
    let path = if moves { cast(from, to) } else { None };
    if orbits && path.is_some() {
        if let Some(hit) = cast(target, to).filter(|h| h.fraction.abs() > CAMERA_EPSILON) {
            return Some(std::array::from_fn(|i| target[i] - arm[i] * hit.fraction));
        }
    }
    let hit = path?;
    let into = dot(moved, hit.normal);
    let slid = std::array::from_fn(|i| to[i] - hit.normal[i] * into);
    Some(if cast(from, slid).is_some() { from } else { slid })
}

/// 82515A38 and 8288B708: where the first camera stands. The directions start behind the skater; None when all are blocked.
pub(crate) fn camera_start(position: [f32; 3], heading: f32, start: &CameraStart, cast: impl Fn([f32; 3], [f32; 3]) -> Option<CameraHit>) -> Option<[f32; 3]> {
    let base = [position[0], position[1] + start.height, position[2]];
    let mut best = None;
    for index in 0..start.rows.min(64) * start.columns.min(64) {
        let (row, column) = (index / start.columns, index % start.columns);
        let pitch = (start.pitch[0] - row as f32 * (start.pitch[0] - start.pitch[1]) / start.rows as f32).to_radians();
        let yaw = heading + std::f32::consts::PI + column as f32 * std::f32::consts::TAU / start.columns as f32;
        let direction = [yaw.sin() * pitch.cos(), pitch.sin(), yaw.cos() * pitch.cos()];
        let along = |from: [f32; 3], d: f32| std::array::from_fn(|i| from[i] + direction[i] * d);
        match cast(along(base, start.lead), along(base, start.reach)) {
            None => return Some(along(position, start.reach)),
            Some(hit) if hit.fraction > start.clear / start.reach => return Some(hit.position),
            Some(hit) if hit.fraction > 0.0 => best = Some(hit.position),
            Some(_) => {}
        }
    }
    best
}

/// An object's box: center, axes, half extents.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ObjectBox {
    pub center: [f32; 3],
    pub axes: [[f32; 3]; 3],
    pub half: [f32; 3],
}

impl ObjectBox {
    /// From the center to the box's farthest point along `axis`, times the axis' length.
    fn reach(&self, axis: [f32; 3]) -> f32 {
        self.axes.iter().zip(self.half).map(|(a, half)| (dot(*a, axis) * half).abs()).sum()
    }

    /// Whether the boxes touch or are closer than `margin` along every separating axis.
    pub(crate) fn overlaps(&self, other: &Self, margin: f32) -> bool {
        let between = sub(other.center, self.center);
        let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        let edges = self.axes.iter().flat_map(|a| other.axes.iter().map(move |b| cross(*a, *b)));
        self.axes.iter().chain(&other.axes).copied().chain(edges).all(|axis| {
            let length = dot(axis, axis).sqrt();
            if length < 1e-4 {
                return true;
            }
            dot(between, axis).abs() <= self.reach(axis) + other.reach(axis) + margin * length
        })
    }

    /// Meters along `look` to where the ray enters the box.
    pub(crate) fn hit(&self, eye: [f32; 3], look: [f32; 3]) -> Option<f32> {
        let to = sub(self.center, eye);
        let (mut near, mut far) = (0.0_f32, f32::INFINITY);
        for (axis, half) in self.axes.iter().zip(self.half) {
            let (at, speed) = (dot(to, *axis), dot(look, *axis));
            if speed.abs() < 1e-6 {
                if at.abs() > half {
                    return None;
                }
                continue;
            }
            let (a, b) = ((at - half) / speed, (at + half) / speed);
            near = near.max(a.min(b));
            far = far.min(a.max(b));
        }
        (near <= far).then_some(near)
    }
}

const WORLD_AXES: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// One object in hand: its place and turn in the hand's frame, whose origin is the cursor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Member {
    pub id: u32,
    pub offset: [f32; 3],
    pub basis: [[f32; 3]; 3],
}

impl Member {
    fn single(id: u32) -> Self {
        Self { id, offset: [0.0; 3], basis: WORLD_AXES }
    }

    /// Where the object is with the hand at `at`, turned by `frame`.
    fn pose(&self, at: [f32; 3], frame: &[[f32; 3]; 3]) -> ([f32; 3], [[f32; 3]; 3]) {
        let offset = turn(frame, self.offset);
        (std::array::from_fn(|i| at[i] + offset[i]), self.basis.map(|column| turn(frame, column)))
    }
}

fn turn(frame: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| frame[0][i] * v[0] + frame[1][i] * v[1] + frame[2][i] * v[2])
}

/// The frame turned right-handed by `angle` about the unit `axis`, its axes kept square.
fn turned(frame: &[[f32; 3]; 3], axis: [f32; 3], angle: f32) -> [[f32; 3]; 3] {
    let turn = Quat::from_axis_angle(Vec3::from_array(axis).normalize_or(Vec3::Y), angle);
    let [x, y, _] = frame.map(|c| turn * Vec3::from_array(c));
    let x = x.normalize_or(Vec3::X);
    let y = (y - x * x.dot(y)).normalize_or(Vec3::Y);
    [x.to_array(), y.to_array(), x.cross(y).to_array()]
}

/// 82887FA8: the frame's own axis nearest to the camera's flat left, with its sign.
fn side_axis(frame: &[[f32; 3]; 3], yaw: f32) -> [f32; 3] {
    let left = [yaw.cos(), 0.0, -yaw.sin()];
    let nearest = frame.iter().max_by(|a, b| dot(**a, left).abs().total_cmp(&dot(**b, left).abs())).unwrap_or(&frame[0]);
    let sign = if dot(*nearest, left) < 0.0 { -1.0 } else { 1.0 };
    nearest.map(|v| v * sign)
}

/// A turn of the object in hand on its way.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Turning {
    axis: [f32; 3],
    upright: bool,
    left: f32,
}

impl Turning {
    /// One update: `flick` is the stick direction pressed in this update (x right, y up), `fine` the cubed stick with LT held.
    fn step(&mut self, frame: [[f32; 3]; 3], yaw: f32, flick: [f32; 2], fine: Option<[f32; 2]>, rules: &RotateRules, frames: f32) -> [[f32; 3]; 3] {
        let up = [0.0, 1.0, 0.0];
        let mut frame = frame;
        if let Some([x, y]) = fine {
            let (axis, amount) = if y.abs() > x.abs() { (side_axis(&frame, yaw), y) } else { (up, x) };
            if amount != 0.0 {
                frame = turned(&frame, axis, amount * rules.fine * frames);
            }
        } else if flick != [0.0; 2] {
            let upright = flick[0].abs() >= flick[1].abs();
            if self.left == 0.0 || self.upright != upright {
                // A turn about the other axis first finishes the running one.
                if self.left != 0.0 {
                    frame = turned(&frame, self.axis, self.left);
                }
                *self = Self { axis: if upright { up } else { side_axis(&frame, yaw) }, upright, left: 0.0 };
            }
            let way = if upright { flick[0] } else { flick[1] };
            self.left += rules.step * way.signum();
        }
        if self.left != 0.0 {
            let most = rules.speed * frames;
            let now = self.left.clamp(-most, most);
            frame = turned(&frame, self.axis, now);
            self.left = if now == self.left { 0.0 } else { self.left - now };
        }
        frame
    }

    /// The rest of the running turn at once (82888CE0).
    fn finish(&mut self, frame: [[f32; 3]; 3]) -> [[f32; 3]; 3] {
        let left = std::mem::take(&mut self.left);
        if left == 0.0 { frame } else { turned(&frame, self.axis, left) }
    }
}

fn turn_back(frame: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    frame.map(|axis| dot(axis, v))
}

/// 8287ABA8: the middle of the objects' boxes, measured along the first object's axes.
fn middle(objects: &[Placed], boxes: &[(u32, ObjectBox)]) -> Option<[f32; 3]> {
    let frame = objects.first()?.basis;
    let (mut low, mut high) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for object in objects {
        let own = boxes.iter().find(|(id, _)| *id == object.id).map(|(_, b)| b);
        let at = turn_back(&frame, own.map_or(object.position, |b| b.center));
        let reach = frame.map(|axis| own.map_or(0.0, |b| b.reach(axis)));
        low = std::array::from_fn(|i| low[i].min(at[i] - reach[i]));
        high = std::array::from_fn(|i| high[i].max(at[i] + reach[i]));
    }
    Some(turn(&frame, std::array::from_fn(|i| (low[i] + high[i]) * 0.5)))
}

/// The objects as they are taken in hand: the hand's place, its frame (the first object's turn) and its members.
fn gather(objects: &[Placed], boxes: &[(u32, ObjectBox)]) -> Option<([f32; 3], [[f32; 3]; 3], Vec<Member>)> {
    let first = objects.first()?;
    let frame = first.basis;
    if objects.len() == 1 {
        return Some((first.position, frame, vec![Member::single(first.id)]));
    }
    let at = middle(objects, boxes)?;
    let member = |o: &Placed| Member { id: o.id, offset: turn_back(&frame, sub(o.position, at)), basis: o.basis.map(|column| turn_back(&frame, column)) };
    Some((at, frame, objects.iter().map(member).collect()))
}

/// 8287A750's answers 0 to 3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Grouped {
    Added,
    Already,
    TooFar,
    Full,
}

/// 8287A750: `middle` is the group's, none while it is empty.
fn group_add(group: &mut Vec<u32>, id: u32, middle: Option<[f32; 3]>, own: Option<&ObjectBox>, rules: &GroupRules) -> Grouped {
    if group.contains(&id) {
        return Grouped::Already;
    }
    if group.len() >= rules.cap {
        return Grouped::Full;
    }
    if let (Some(middle), Some(own)) = (middle, own) {
        let to = sub(own.center, middle);
        if WORLD_AXES.iter().zip(to).any(|(axis, to)| to.abs() > own.reach(*axis) + rules.reach) {
            return Grouped::TooFar;
        }
    }
    group.push(id);
    Grouped::Added
}

/// 82883068: a ray up from the object that meets a surface from behind before one from its front started under the world.
pub(crate) fn under_the_world(front: Option<f32>, back: Option<f32>) -> bool {
    back.is_some_and(|back| front.is_none_or(|front| front - 1e-6 > back))
}

/// Pad presses and releases as editor events, from two `RawInput` snapshots (XInput button bits, input/platform.rs
/// BUTTONS; RT as a held trigger past half).
pub(crate) fn pad_events(before: &crate::input::RawInput, now: &crate::input::RawInput) -> Vec<EditorEvent> {
    use EditorEvent::*;
    let pressed = now.buttons & !before.buttons;
    let released = before.buttons & !now.buttons;
    let stick = |r: &crate::input::RawInput| {
        u16::from(r.left[1] > 0.5) | u16::from(r.left[1] < -0.5) << 1 | u16::from(r.left[0] < -0.5) << 2 | u16::from(r.left[0] > 0.5) << 3
    };
    let pressed = pressed | (stick(now) & !stick(before));
    let mut events: Vec<EditorEvent> = [(0x0010, Start), (0x0020, Back), (0x0040, L3), (0x1000, A), (0x2000, B), (0x4000, X), (0x8000, Y),
        (0x0200, RbDown), (0x0001, Up), (0x0002, Down), (0x0004, Left), (0x0008, Right)]
        .into_iter()
        .filter(|(bit, _)| pressed & bit != 0)
        .map(|(_, e)| e)
        .collect();
    events.extend([(0x0200, RbUp), (0x1000, AUp), (0x8000, YUp)].into_iter().filter(|(bit, _)| released & bit != 0).map(|(_, e)| e));
    match (before.triggers[1] > 0.5, now.triggers[1] > 0.5) {
        (false, true) => events.push(RtDown),
        (true, false) => events.push(RtUp),
        _ => {}
    }
    if now.triggers[0] > 0.5 && before.triggers[0] <= 0.5 {
        events.push(LtDown);
    }
    events
}

/// How long a scripted button stays down, seconds.
const SCRIPTED_PRESS: f32 = 0.1;

/// Dev: `SKATE_DROPPER_KEYS=<seconds>:<XInput bits, hex>,...` presses buttons that long after the dropper opened.
fn scripted_buttons(clock: f32) -> u16 {
    static KEYS: std::sync::OnceLock<Vec<(f32, u16)>> = std::sync::OnceLock::new();
    let keys = KEYS.get_or_init(|| scripted_keys(&std::env::var("SKATE_DROPPER_KEYS").unwrap_or_default()));
    keys.iter().filter(|(at, _)| (*at..at + SCRIPTED_PRESS).contains(&clock)).fold(0, |all, (_, bits)| all | bits)
}

fn scripted_keys(list: &str) -> Vec<(f32, u16)> {
    list.split(',').filter_map(|token| token.trim().split_once(':')).filter_map(|(at, bits)| Some((at.parse().ok()?, u16::from_str_radix(bits, 16).ok()?))).collect()
}

/// The left stick's press or repeat on its stronger axis (8288C310 sub-state 2).
fn stick_flick(presses: [f32; 3], stick: [f32; 2]) -> [f32; 2] {
    if stick[0].abs() > stick[1].abs() { [presses[0], 0.0] } else { [0.0, presses[1]] }
}

/// The open dropper: its screen state, cursor, the catalog item in hand and the last pad snapshot.
#[derive(Resource, Default)]
pub(crate) struct Session {
    /// Set by the phone row (LB + B with no photographer armed); the update opens on it.
    pub requested: bool,
    /// A refusal popup is up; the editor takes no buttons until it is answered (the popup has focus).
    pub popup: bool,
    pub open: bool,
    /// Seconds since it opened, for [`scripted_buttons`].
    clock: f32,
    /// The map it was opened on.
    generation: Option<u64>,
    pub editor: Editor,
    pub cursor: Option<Cursor>,
    /// The first object in hand.
    pub held: Option<u32>,
    /// All objects in hand, `held` first.
    members: Vec<Member>,
    /// The placed objects of the group select, in the order they were added.
    group: Vec<u32>,
    pub last: crate::input::RawInput,
    pub camera: EditorCamera,
    /// The skater's roots hidden while open, with their visibility before (retail unspawns the player, b1173).
    hidden: Vec<(Entity, Visibility)>,
    /// Modes waiting for the FE 53 movie (retail_menu_stage posts them through ScreenManager.SetScreenState).
    pub posted: Vec<u8>,
    /// What the movie reads through SkatePark (object_dropper_host.rs), refreshed each update while open.
    pub view: crate::object_dropper_host::DropperView,
    pub quick: park_quick_menu::QuickMenu,
    /// The placed park piece under the view (retail E+1454), for the quick menu's color and style.
    pub target: Option<u32>,
    /// The pieces as the open color or style page puts them back.
    snapshot: park_edit::Looks,
    /// The placed object under the view.
    pub hover: Option<u32>,
    /// The object in hand was placed before (retail screen +0x214).
    moved: bool,
    /// The turn of a copied or taken object; none: it turns with the camera.
    hand_basis: Option<[[f32; 3]; 3]>,
    turning: Turning,
    repeats: park_axis_lock::Repeats,
    steps: park_axis_lock::Steps,
    /// RT turned the object last update.
    rotated: bool,
    /// Where the hand shows while it is snapped; the cursor and `hand_basis` stay free.
    snapped: Option<skate_core::park_snap::Pose>,
    /// LT was held at the last snap search (cursor +15 clear).
    fine: bool,
    /// The turn the next catalog item starts with (editor +0x1530): the last one placed or reset, or a script's.
    pub cached: Option<[[f32; 3]; 3]>,
    /// Where the camera stood last update.
    eye: Option<[f32; 3]>,
}

impl Session {
    /// Where an object taken in hand now appears.
    fn hand(&self) -> Option<[f32; 3]> {
        self.cursor.as_ref().map(|c| self.camera.ahead(c.position))
    }

    /// Whether object `id` is in hand.
    pub(crate) fn in_hand(&self, id: u32) -> bool {
        self.members.iter().any(|m| m.id == id)
    }

    /// The selected objects (8288D840): those in hand, else the group, else the one under the view.
    fn selection(&self) -> Vec<u32> {
        if !self.members.is_empty() {
            self.members.iter().map(|m| m.id).collect()
        } else if self.editor.state == EditorState::GroupSelect || !self.group.is_empty() {
            self.group.clone()
        } else {
            self.hover.into_iter().collect()
        }
    }

    /// 82887568, 82887B78, 82887D50: look 2 or 5 for the objects in hand, else look 1 for the group and the one under the view.
    fn looks(&self, refused: bool) -> crate::piece_look::Shown {
        if !self.members.is_empty() {
            return crate::piece_look::Shown { held: self.members.iter().map(|m| m.id).collect(), refused, ..Default::default() };
        }
        let mut lit = self.group.clone();
        lit.extend(self.hover.filter(|id| !self.group.contains(id)));
        crate::piece_look::Shown { lit, ..Default::default() }
    }

    /// The pieces the quick menu colors (825D0D18, 825CF1A0): those in hand, else the group, else the one under the view.
    fn colored(&self) -> Vec<u32> {
        if self.editor.state == EditorState::Catalog {
            Vec::new()
        } else if !self.members.is_empty() || self.editor.state == EditorState::GroupSelect {
            self.selection()
        } else {
            self.target.into_iter().collect()
        }
    }

    fn fill(&mut self, members: Vec<Member>, basis: Option<[[f32; 3]; 3]>) {
        self.turning = Turning::default();
        self.steps.stop();
        (self.rotated, self.snapped) = (false, None);
        self.held = members.first().map(|m| m.id);
        (self.members, self.hand_basis, self.hover) = (members, basis, None);
        self.group.clear();
    }

    /// Take new objects in hand: the cursor moves out in front of the camera, which stays where it is.
    fn hold(&mut self, members: Vec<Member>, basis: Option<[[f32; 3]; 3]>) {
        if let (None, Some(at), Some(cursor)) = (self.held, self.hand(), self.cursor.as_mut()) {
            cursor.position = at;
        }
        self.fill(members, basis);
    }

    /// Take placed objects in hand where they stand: the camera turns to them.
    fn take(&mut self, at: [f32; 3], basis: [[f32; 3]; 3], members: Vec<Member>, tuning: &Tuning) {
        let Some(cursor) = self.cursor.as_mut() else { return };
        let eye = self.camera.eye(cursor.position, self.held.is_some());
        cursor.position = at;
        self.camera.aim(eye, at);
        self.camera.wanted = self.camera.distance.max(tuning.camera_zoom[0]).min(tuning.camera_zoom[1]);
        self.moved = true;
        self.fill(members, Some(basis));
    }

    /// Put `to` where the undo steps hold `from` for piece `id` (its mod ended).
    pub(crate) fn replace_look(&mut self, id: u32, from: &park_edit::Look, to: &park_edit::Look) {
        let states = self.quick.history.states_mut().map(|l| &mut l.pieces);
        for look in states.chain([&mut self.snapshot]).filter_map(|looks| looks.get_mut(&id)).filter(|l| *l == from) {
            look.clone_from(to);
        }
    }

    /// 8288AB50: a snapped hand really goes where it shows.
    fn keep_snapped(&mut self) -> Option<skate_core::park_snap::Pose> {
        let shown = self.snapped.take()?;
        if let Some(cursor) = self.cursor.as_mut() {
            cursor.position = shown.position;
        }
        self.hand_basis = Some(shown.axes);
        Some(shown)
    }

    /// 8288B4E0: RT and RB start from where the hand shows; letting go ends the running turn or step at once.
    fn switch_modes(&mut self, rotating: bool, locked: bool, yaw: f32) {
        if self.rotated && !rotating {
            self.hand_basis = self.hand_basis.map(|frame| self.turning.finish(frame));
        }
        if self.steps.on() && !locked {
            let rest = self.steps.stop();
            if let Some(cursor) = self.cursor.as_mut() {
                cursor.position = std::array::from_fn(|i| cursor.position[i] + rest[i]);
            }
        }
        if rotating && !self.rotated {
            self.keep_snapped();
        }
        if locked && !self.steps.on() {
            self.keep_snapped();
            self.steps.start(&self.hand_basis.unwrap_or(camera_frame(yaw)), yaw);
        }
        self.rotated = rotating;
    }

    /// 828897E8: a turn or step on its way ends before the object is placed. Where the hand goes for that.
    fn finish_moves(&mut self) -> Option<skate_core::park_snap::Pose> {
        let rest = self.steps.finish();
        if self.turning.left == 0.0 && rest == [0.0; 3] {
            return None;
        }
        self.hand_basis = self.hand_basis.map(|frame| self.turning.finish(frame));
        let cursor = self.cursor.as_mut()?;
        cursor.position = std::array::from_fn(|i| cursor.position[i] + rest[i]);
        let free = skate_core::park_snap::Pose { axes: self.hand_basis.unwrap_or(camera_frame(self.camera.yaw)), position: cursor.position };
        self.snapped.is_none().then_some(free)
    }

    /// Where the hand shows.
    fn shown(&self) -> Option<skate_core::park_snap::Pose> {
        let free = |c: &Cursor| skate_core::park_snap::Pose { axes: self.hand_basis.unwrap_or(camera_frame(self.camera.yaw)), position: c.position };
        self.snapped.or_else(|| self.cursor.as_ref().map(free))
    }

    /// Empty the hand; the cursor goes back to the camera (8288D280, 8288D330).
    fn release(&mut self) -> Vec<u32> {
        if self.held.take().is_none() {
            return Vec::new();
        }
        (self.moved, self.hand_basis, self.snapped) = (false, None, None);
        self.steps.stop();
        if let Some(cursor) = self.cursor.as_mut() {
            cursor.position = self.camera.eye(cursor.position, true);
        }
        std::mem::take(&mut self.members).into_iter().map(|m| m.id).collect()
    }
}

/// Hide the skater (open) or show them again (close). Physics keeps running: dropped props step in the player's solve.
fn set_skater_hidden(world: &mut World, hide: bool) {
    if hide {
        let roots: Vec<Entity> = world.query_filtered::<Entity, With<crate::world::PlayerRoot>>().iter(world).collect();
        let mut hidden = Vec::new();
        for entity in roots {
            if let Some(mut v) = world.get_mut::<Visibility>(entity) {
                hidden.push((entity, *v));
                *v = Visibility::Hidden;
            }
        }
        world.resource_mut::<Session>().hidden = hidden;
    } else {
        for (entity, before) in std::mem::take(&mut world.resource_mut::<Session>().hidden) {
            if let Some(mut v) = world.get_mut::<Visibility>(entity) {
                *v = before;
            }
        }
    }
}

type StockData = (Option<Catalog>, std::sync::Arc<park_quick_menu::Lists>);

/// The player's setup data the dropper opens with, read once in the background at start (0.05 s of reading otherwise
/// stops the frame that opens it).
#[derive(Resource, Clone, Default)]
struct Stock(std::sync::Arc<std::sync::OnceLock<StockData>>);

impl Stock {
    fn get(&self, root: &std::path::Path) -> &StockData {
        self.0.get_or_init(|| Self::load(root))
    }
    fn load(root: &std::path::Path) -> StockData {
        let mut catalog = Catalog::load(root);
        let mut lists = park_quick_menu::Lists::default();
        if let (Some(c), Ok(data)) = (catalog.as_mut(), skate_data::collections::Collections::load(root)) {
            c.locks = LockRules::from_collections(&data);
            lists = park_quick_menu::Lists::from_collections(&data);
        }
        (catalog, lists.into())
    }
}

fn read_stock(mut commands: Commands, config: Option<Res<crate::config::Config>>) {
    let Some(root) = config.map(|c| c.asset_root.clone()) else { return };
    let stock = Stock::default();
    commands.insert_resource(stock.clone());
    bevy::tasks::AsyncComputeTaskPool::get().spawn(async move { stock.0.get_or_init(|| Stock::load(&root)); }).detach();
}

pub(crate) struct ObjectDropperPlugin;

impl Plugin for ObjectDropperPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Session>()
            .add_systems(PostStartup, read_stock)
            .add_systems(Update, update.after(crate::modding::ModCameraSet).before(crate::app::FrameSet::Verification))
            .add_systems(Update, park_edit::update.run_if(park_edit::busy).after(update).before(crate::app::FrameSet::Verification))
            .add_systems(Update, park_tutorial::update.after(crate::challenges::CareerResultSet).before(update))
            .init_resource::<crate::dropper_preview::Preview>()
            .add_systems(Update, crate::dropper_preview::update.after(update).after(crate::custom_props::finish_models).before(crate::app::FrameSet::Verification))
            .add_systems(Update, crate::custom_props::finish_models.run_if(any_with_component::<crate::custom_props::NewModel>))
            .add_plugins(park_save::plugin);
    }
}

/// Open or close the dropper from outside the phone (mods: `sdk.world.object_dropper`).
pub(crate) fn request(world: &mut World, open: bool) {
    let is_open = world.get_resource::<Session>().is_some_and(|s| s.open);
    if open && !is_open {
        world.get_resource_or_init::<Session>().requested = true;
    } else if !open && is_open {
        close(world);
    }
}

/// Retail offers the dropper anywhere outside a challenge (research b1170 section 1.1); same checks as the minimap.
fn challenge_running(world: &World) -> bool {
    world.get_resource::<crate::challenges::Challenges>().is_some_and(|c| c.run.is_some() || c.tutorial.is_some())
        || world.get_resource::<crate::ftl_host::FollowTheLeader>()
            .is_some_and(|f| f.run.is_some() || f.hom.is_some() || f.one_up.is_some() || f.activity.is_some())
        || world.get_resource::<crate::race_host::Races>().is_some_and(|r| r.run.is_some())
        || world.get_resource::<crate::contest_host::Contests>().is_some_and(|c| c.run.is_some())
}

fn skater_pose(world: &World) -> Option<([f32; 3], f32)> {
    let m = world.get_resource::<crate::physics::SkaterRuntime>()?.animated_skeleton.roots.animation_to_world;
    Some(([m[3][0], m[3][1], m[3][2]], m[2][0].atan2(m[2][2])))
}

fn map_generation(world: &World) -> Option<u64> {
    world.get_resource::<crate::map_transition::CurrentMap>().map(|m| m.generation)
}

fn update(world: &mut World) {
    let opening = world.resource::<Session>().requested && !world.resource::<Session>().open;
    if opening && challenge_running(world) && !park_tutorial::may_open(world) {
        world.resource_mut::<Session>().requested = false;
        info!("SKATE_DROPPER refused: a challenge is running");
        return;
    }
    if opening {
        let root = world.resource::<crate::config::Config>().asset_root.clone();
        let stock = world.get_resource_or_init::<Stock>().clone();
        let (stock_catalog, lists) = stock.get(&root).clone();
        let catalog = stock_catalog.map(|mut c| {
            c.in_park = world.get_resource::<crate::map_transition::CurrentMap>().is_some_and(|m| m.layout.is_some());
            c.only = park_tutorial::filter(world);
            if let Some(props) = world.get_resource::<crate::custom_props::CustomProps>() {
                c.set_custom(props);
            }
            c
        });
        let Some((position, heading)) = skater_pose(world) else { return };
        let tuning = catalog.as_ref().map(Tuning::from_catalog).unwrap_or_default();
        let last = world.resource::<crate::input::ControllerInput>().raw_input();
        let target = [position[0], position[1] + 1.0, position[2]];
        let start = camera_start(position, heading, &tuning.camera_start, |a, b| camera_cast(world, a, b, tuning.camera_start.radius));
        let eye = start.unwrap_or([target[0] + tuning.camera_distance, target[1] + tuning.camera_distance, target[2]]);
        let in_tutorial = park_tutorial::active(world);
        let ui_hidden = park_tutorial::rules(world).ui_hidden;
        let generation = map_generation(world);
        let mut session = world.resource_mut::<Session>();
        session.requested = false;
        let Some(catalog) = catalog else {
            warn!("SKATE_DROPPER: no catalog (run Refresh Game Files)");
            return;
        };
        // 8288B708: the camera looks at the skater + (0, 1, 0); with empty hands the cursor is where it stands.
        session.cursor = Some(Cursor::new(eye, None, &tuning));
        session.camera = EditorCamera { yaw: heading, ..Default::default() };
        session.camera.aim(eye, target);
        session.camera.wanted = session.camera.distance;
        session.eye = Some(eye);
        (session.hover, session.moved, session.hand_basis) = (None, false, None);
        (session.repeats, session.fine) = Default::default();
        if !in_tutorial {
            session.cached = None;
        }
        if ui_hidden {
            session.posted.push(screen_mode("DisableUI"));
        }
        session.editor = Editor::default();
        session.group.clear();
        session.quick.reset();
        session.quick.lists = lists;
        session.target = None;
        session.generation = generation;
        session.open = true;
        session.clock = 0.0;
        session.last = last;
        world.remove_resource::<park_snapping::Snaps>();
        if let Some(snaps) = catalog.in_park.then(|| park_snapping::Snaps::load(&root, &tuning.snap)).flatten() {
            world.insert_resource(snaps);
        }
        world.insert_resource(tuning);
        world.insert_resource(catalog);
        park_placement::begin(world, &root);
        set_skater_hidden(world, true);
        park_edit::begin(world);
        if let Some(mut living) = world.get_resource_mut::<crate::living_world::LivingWorldSettings>() {
            living.editor_off = true;
        }
        info!("SKATE_DROPPER open at {position:?}");
    }
    if !world.resource::<Session>().open {
        return;
    }
    if world.resource::<Session>().generation != map_generation(world) {
        world.resource_mut::<Session>().leave_map();
        close(world);
        return;
    }
    let mut raw = world.resource::<crate::input::ControllerInput>().raw_input();
    let scripted = {
        let seconds = world.resource::<Time>().delta_secs();
        let mut session = world.resource_mut::<Session>();
        session.clock += seconds;
        scripted_buttons(session.clock)
    };
    raw.buttons |= scripted;
    // The PC overlay has the pad.
    if world.get_resource::<crate::graphics_menu::Menu>().is_some_and(|m| m.open) {
        world.resource_mut::<Session>().last = raw;
        return;
    }
    let tuning = world.resource::<Tuning>().clone();
    // The press that answers a popup is not also a press for the editor.
    let had_popup = world.resource::<Session>().popup;
    if popup_answer(world, TOO_MANY_POPUP).is_some() || popup_answer(world, GROUP_FULL_POPUP).is_some() {
        world.resource_mut::<Session>().popup = false;
    }
    if let Some(choice) = popup_answer(world, LOCKED_POPUP) {
        // Yes (0) on 0xC0 builds a screen change through 825C5980 (825CAB20; target not read): NOT RETAIL YET.
        info!("SKATE_DROPPER locked item popup answered {choice}");
        world.resource_mut::<Session>().popup = false;
    }
    let seconds = world.resource::<Time>().delta_secs();
    let (events, presses) = {
        let mut session = world.resource_mut::<Session>();
        let (events, presses) = (pad_events(&session.last, &raw), session.repeats.update(&raw, seconds));
        session.last = raw;
        if had_popup { (Vec::new(), [0.0; 3]) } else { (events, presses) }
    };
    let copying = raw.buttons & 0x0100 != 0;
    let rules = park_tutorial::rules(world);
    let events = if world.resource::<Session>().quick.open { run_quick_menu(world, events, &tuning) } else { events };
    for event in events {
        let state = world.resource::<Session>().editor.state;
        let Some(copies) = park_tutorial::admit(&rules, state, event, copying) else {
            if event == EditorEvent::AUp {
                world.resource_mut::<Session>().editor.pressed = None;
            }
            continue;
        };
        let actions = {
            let mut shape = shape(world);
            shape.copying = copies;
            let session = world.resource::<Session>();
            let placing = event == EditorEvent::A && session.editor.state == EditorState::Manipulate && session.held.is_some();
            if placing && shape.refused.is_none() {
                shape.blocked = refused_spot(world);
            }
            let mut session = world.resource_mut::<Session>();
            let holding = session.held.is_some();
            session.editor.handle(event, holding, shape)
        };
        // Retail re-checks the cursors after the list changes (825D1018 / 825D0EF8 after X): ours keeps the item
        // index inside the rebuilt list.
        let items = shape(world).items;
        let mut session = world.resource_mut::<Session>();
        session.editor.item = session.editor.item.min(items.saturating_sub(1));
        drop(session);
        if !run_actions(world, actions, &tuning) {
            return;
        }
    }
    if !world.resource::<Session>().quick.open && !world.resource::<Session>().popup {
        let shape = shape(world);
        let mut group = tuning.group;
        if !rules.allows("FreeCam_GroupSelect") {
            group.hold = f32::INFINITY;
        }
        let mut session = world.resource_mut::<Session>();
        // 825C84A8 tests the filter again while the button is held.
        let selecting = match session.editor.selecting {
            Selecting::Add => rules.allows("GroupSelect_Add"),
            Selecting::Remove => rules.allows("GroupSelect_Remove"),
            Selecting::Nothing => true,
        };
        if !selecting {
            session.editor.selecting = Selecting::Nothing;
        }
        let actions = session.editor.tick(seconds, shape, &group);
        drop(session);
        if !run_actions(world, actions, &tuning) {
            return;
        }
    }
    let elevates = rules.allows("General_Elevate");
    let up = elevates && raw.buttons & 0x0001 != 0;
    let down = elevates && raw.buttons & 0x0002 != 0;
    let cube = |v: f32| v * v * v;
    let frames = seconds * UPDATES_PER_SECOND;
    let mut session = world.resource_mut::<Session>();
    // The quick menu zeroes the camera input and locks the editor (825CDF30).
    let frozen = session.quick.open;
    let options = session.quick.options.clone();
    let held = session.held;
    session.camera.turn(if frozen { [0.0; 2] } else { raw.right }, held.is_some(), &options, &tuning, frames);
    let browsing = session.editor.state == EditorState::Catalog;
    // 825C8E20 sets the editor sub-state to 0, which stops the cursor (8288C310) until the popup is answered.
    let cursor_frozen = frozen || session.popup;
    let along = if browsing || cursor_frozen { 0.0 } else { f32::from(raw.buttons & 0x0008 != 0) - f32::from(raw.buttons & 0x0004 != 0) };
    if held.is_some() {
        session.camera.zoom(along, &tuning, frames);
    }
    let camera_pose = session.camera;
    let yaw = camera_pose.yaw;
    let rotating = held.is_some() && session.editor.rotating && rules.allows("Manipulate_Rotate");
    let locked = held.is_some() && session.editor.lock_axis;
    let modifier = raw.triggers[0] > 0.5 && rules.allows("General_AdvancedModifier");
    session.switch_modes(rotating, locked, yaw);
    if held.is_some() && !cursor_frozen {
        let fine = (rotating && modifier).then(|| raw.left.map(cube));
        let flick = if rotating { stick_flick(presses, raw.left) } else { [0.0; 2] };
        let mut turning = session.turning;
        if fine.is_some() || flick != [0.0; 2] || turning.left != 0.0 {
            let frame = session.hand_basis.unwrap_or(camera_frame(yaw));
            session.hand_basis = Some(turning.step(frame, yaw, flick, fine, &tuning.rotate, frames));
            session.turning = turning;
        }
    }
    let pan = if rotating || locked || !rules.allows("General_Pan") { [0.0; 2] } else { raw.left.map(cube) };
    let forward = [yaw.sin(), yaw.cos()];
    let speeds = tuning.speeds(held.is_some());
    let speed = options.cursor_speed * camera_pose.speed_factor(held.is_some(), &tuning);
    let mut elevate = f32::from(up) - f32::from(down);
    let mut shift = [0.0; 3];
    if locked && !cursor_frozen {
        let open = [rules.allows("Manipulate_LockAxesLR"), rules.allows("Manipulate_LockAxesUD"), elevates];
        shift = if modifier {
            let stick = std::array::from_fn(|i| if open[i] { cube(raw.left[i]) } else { 0.0 });
            session.steps.slide(stick, speeds.cursor * speed * frames)
        } else {
            let idle = elevate == 0.0 && raw.left == [0.0; 2];
            elevate = 0.0;
            session.steps.step(std::array::from_fn(|i| if open[i] { presses[i] } else { 0.0 }), idle, &tuning.steps, frames)
        };
    }
    let Some(cursor) = session.cursor.as_mut() else { return };
    // NOT RETAIL YET: the cursor holds still while the catalog has focus (whether retail's editor update keeps moving it
    // under the catalog is not checked); here the D-pad and stick drive the lists.
    if !browsing && !cursor_frozen {
        cursor.position = std::array::from_fn(|i| cursor.position[i] + shift[i]);
        cursor.update(pan, elevate, forward, speed, speeds, &tuning, frames);
        let look = camera_pose.look();
        for (axis, look) in cursor.position.iter_mut().zip(look) {
            *axis += look * along * speeds.along_view * speed * frames;
        }
    }
    let mut target = cursor.position;
    let mut camera_pose = camera_pose;
    let wanted_eye = camera_pose.eye(target, held.is_some());
    let from = session.eye.unwrap_or(wanted_eye);
    let hand_basis = session.hand_basis;
    let fitted = camera_fit(target, from, wanted_eye, held.is_some(), |a, b| camera_cast(world, a, b, tuning.camera_radius));
    let eye = fitted.unwrap_or(wanted_eye);
    let mut session = world.resource_mut::<Session>();
    session.eye = Some(eye);
    if fitted.is_some() {
        if held.is_some() {
            camera_pose.aim(eye, target);
            if along != 0.0 {
                camera_pose.wanted = camera_pose.distance;
            }
            session.camera = camera_pose;
        } else if let Some(cursor) = session.cursor.as_mut() {
            // 8288BAF0: the empty hand's cursor is where the camera got to.
            cursor.position = eye;
            target = eye;
        }
    }
    let eye = Vec3::from_array(eye);
    if held.is_some() {
        let free = skate_core::park_snap::Pose { axes: hand_basis.unwrap_or(camera_frame(yaw)), position: target };
        let moved = !browsing && !cursor_frozen && !rotating && park_snapping::moved(&raw);
        let shown = park_snapping::update(world, free, moved, modifier);
        pose_hand(world, shown.position, &shown.axes);
    }
    let hand: Vec<u32> = world.resource::<Session>().members.iter().map(|m| m.id).collect();
    park_edit::set_hand(world, hand.iter().copied());
    // 82887568: look 5 instead of 2.
    let shown = world.resource::<Session>().shown().filter(|_| !hand.is_empty());
    let refused = shown.is_some_and(|at| park_placement::check(world, &at, false).is_some());
    let camera = world.query_filtered::<Entity, With<crate::camera::GameplayCamera>>().iter(world).next();
    if let Some(mut t) = camera.and_then(|c| world.get_mut::<Transform>(c)) {
        *t = Transform::from_translation(eye).looking_to(Vec3::from_array(camera_pose.look()), Vec3::Y);
    }
    if !frozen {
        // Not while the quick menu is up: it acts on the piece it was opened on.
        let state = world.resource::<Session>().editor.state;
        let free = state == EditorState::FreeCam && held.is_none();
        let looking = free || state == EditorState::GroupSelect;
        let object = if looking { object_under(world, eye.to_array(), camera_pose.look(), tuning.pick_reach) } else { None };
        let piece = if looking { park_edit::pick(world, eye, Vec3::from_array(camera_pose.look()), tuning.pick_reach, |id| park_tutorial::is_locked(world, id)) } else { None };
        let (hover, target) = under_view(object, piece, park_edit::has_terrain(world));
        let target = target.filter(|_| free);
        let mut session = world.resource_mut::<Session>();
        if free && session.hover != hover {
            session.posted.push(screen_mode(if hover.is_some() { "ShowSelection" } else { "HideSelection" }));
        }
        (session.target, session.hover) = (target, hover);
    }
    let looks = world.resource::<Session>().looks(refused);
    crate::piece_look::show(world, looks);
    let mut view = view(world);
    view.duplicate = copying && view.duplicate_allowed && !frozen;
    if view.duplicate != world.resource::<Session>().view.duplicate {
        world.resource_mut::<Session>().posted.push(screen_mode("RefreshDuplicate"));
    }
    let context = quick_context(world, &tuning);
    let previewing = {
        let quick = &world.resource::<Session>().quick;
        quick.open && quick.page == park_quick_menu::Page::Style
    };
    if let Some(mut edit) = world.get_resource_mut::<park_edit::ParkEdit>().filter(|e| e.previewing != previewing) {
        edit.previewing = previewing;
    }
    if let Some(mut backdrop) = world.get_resource_mut::<crate::fe_backdrop::FeBackdrop>() {
        backdrop.catalog = browsing.then_some(tuning.catalog_tint as i32);
    }
    if let Some(mut hud) = world.get_resource_mut::<crate::fe_backdrop::FeHud>().filter(|h| h.catalog != browsing) {
        hud.catalog = browsing;
    }
    let mut session = world.resource_mut::<Session>();
    session.view = view;
    if session.quick.open {
        session.quick.view = session.quick.build_view(&context, &tuning.quick);
    }
}

/// 828897E8: a turn or step on its way ends, then the spot is tested.
fn refused_spot(world: &mut World) -> bool {
    finish_moves(world);
    let Some(at) = world.resource::<Session>().shown() else { return false };
    let refused = park_placement::check(world, &at, true);
    if let Some(why) = refused {
        info!("SKATE_DROPPER place refused: {} at {:?}", why.as_str(), at.position);
    }
    refused.is_some()
}

fn finish_moves(world: &mut World) {
    let settled = world.resource_mut::<Session>().finish_moves();
    if let Some(at) = settled {
        pose_hand(world, at.position, &at.axes);
    }
}

/// Put everything in hand where it is with the hand at `at`, turned by `frame`.
fn pose_hand(world: &mut World, at: [f32; 3], frame: &[[f32; 3]; 3]) {
    let poses: Vec<_> = world.resource::<Session>().members.iter().map(|m| (m.id, m.pose(at, frame))).collect();
    for (id, (at, columns)) in poses {
        if park_edit::is_piece(world, id) {
            park_edit::move_piece(world, id, park_edit::Stand { position: at, basis: columns });
        } else if let Some(mut physics) = world.get_resource_mut::<crate::physics::GamePhysics>() {
            physics.place_prop(id, skate_core::math::Vector3::new(at[0], at[1], at[2]), skate_core::math::Basis3 { columns });
        }
    }
}

/// Move the catalog cursor to the item in hand; a group leaves it.
fn show_item(world: &mut World) {
    let session = world.resource::<Session>();
    let [Member { id, .. }] = session.members[..] else { return };
    let dropped = || world.get_resource::<Dropped>()?.objects.iter().find(|o| o.0 == id).map(|o| o.1.clone());
    let Some(name) = park_edit::look(world, id).map(|l| l.template).or_else(dropped) else { return };
    let Some(place) = world.get_resource::<Catalog>().and_then(|c| c.find(&name, session.editor.size)) else { return };
    let mut session = world.resource_mut::<Session>();
    let editor = &mut session.editor;
    (editor.tab, editor.sub, editor.item, editor.size) = place;
}

/// Run what the editor asked for; false once the dropper is closed.
fn run_actions(world: &mut World, actions: Vec<EditorAction>, tuning: &Tuning) -> bool {
    // Taken before the actions run: a copy after placing is a copy of what was in hand.
    let selection = world.resource::<Session>().selection();
    for action in actions {
        match action {
            EditorAction::Leave => {
                close(world);
                return false;
            }
            EditorAction::Pick => pick_up(world),
            EditorAction::ShowItem => show_item(world),
            EditorAction::Refused(why) => {
                info!("SKATE_DROPPER pick refused: {why}");
                if why == "locked" {
                    locked_popup(world);
                } else if why == TOO_MANY {
                    let placing = world.resource::<Session>().held.is_some();
                    too_many_popup(world, placing);
                }
            }
            EditorAction::Place => {
                // The placement callback 825CDC08 keeps the layout without the new objects; 825CBB18 did it for taken ones.
                let session = world.resource::<Session>();
                if session.held.is_some() && !session.moved {
                    push_history(world, tuning);
                }
                finish_moves(world);
                let mut session = world.resource_mut::<Session>();
                // 828897E8: the next catalog item starts with this turn.
                session.cached = session.snapped.map(|p| p.axes).or(session.hand_basis).or(session.cached);
                session.release();
            }
            EditorAction::Reset => {
                let mut session = world.resource_mut::<Session>();
                session.turning = Turning::default();
                (session.hand_basis, session.cached) = (Some(WORLD_AXES), Some(WORLD_AXES));
            }
            EditorAction::Take => take_objects(world, tuning),
            EditorAction::Copy => {
                if !copy_objects(world, &selection) {
                    let mut session = world.resource_mut::<Session>();
                    session.group.clear();
                    session.editor.state = EditorState::FreeCam;
                    session.posted.push(screen_mode("FreeCam"));
                }
            }
            EditorAction::CopyFull => {
                info!("SKATE_DROPPER copy refused: {TOO_MANY}");
                too_many_popup(world, false);
            }
            EditorAction::PutBack => cancel_hand(world, tuning),
            EditorAction::Blocked => {
                world.write_message(crate::ui_audio::FrontendSound::named(INVALID_PLACEMENT_SOUND));
            }
            EditorAction::QuickMenu => {
                let tint = world.resource::<Session>().colored().into_iter().find_map(|id| park_edit::look(world, id)).map(|l| l.tint);
                let mut session = world.resource_mut::<Session>();
                if session.quick.movie {
                    // 825CDF30: the palette starts at the target's own color.
                    if let Some(at) = tint.and_then(|t| session.quick.lists.tints.iter().position(|c| *c == t)) {
                        session.quick.color = at;
                    }
                    // The releases go to the quick menu.
                    session.editor.let_go();
                    session.quick.show();
                }
            }
            EditorAction::Delete => {
                let released = world.resource_mut::<Session>().release();
                for id in released {
                    remove_item(world, id);
                }
            }
            EditorAction::DeleteUnder { first } => {
                if first {
                    push_history(world, tuning);
                }
                let hover = world.resource::<Session>().hover;
                if let Some(id) = hover {
                    remove_item(world, id);
                }
            }
            EditorAction::GroupStart => {
                world.resource_mut::<Session>().group.clear();
                add_to_group(world, &tuning.group);
            }
            EditorAction::GroupAdd => {
                if add_to_group(world, &tuning.group) == Some(Grouped::Full) {
                    info!("SKATE_DROPPER group is full");
                    world.write_message(crate::ui_audio::FrontendSound::named(LOCKED_SOUND));
                    let shown = raise_popup(world, group_full_request());
                    let mut session = world.resource_mut::<Session>();
                    session.popup = shown;
                    session.editor.selecting = Selecting::Nothing;
                }
            }
            EditorAction::GroupRemove => {
                let mut session = world.resource_mut::<Session>();
                let hover = session.hover;
                session.group.retain(|id| Some(*id) != hover);
            }
            EditorAction::GroupClear => world.resource_mut::<Session>().group.clear(),
            EditorAction::Sound(name) => {
                world.write_message(crate::ui_audio::FrontendSound::named(name));
            }
            EditorAction::Mode(mode) => world.resource_mut::<Session>().posted.push(mode),
        }
    }
    true
}

/// The player's answer to engine popup `callback`, once.
fn popup_answer(world: &mut World, callback: &str) -> Option<i32> {
    let mut popups = world.get_resource_mut::<crate::popup_host::PopupMods>()?;
    let i = popups.engine_choices.iter().position(|(c, _)| c == callback)?;
    Some(popups.engine_choices.remove(i).1)
}

fn quick_context(world: &World, tuning: &Tuning) -> park_quick_menu::Context {
    let session = world.resource::<Session>();
    let load = world.get_resource::<Catalog>().map(|c| c.load_of(session.quick.clipboard.iter()));
    let load = load.unwrap_or(Load { objects: session.quick.clipboard.len(), ..Default::default() });
    let catalog = session.editor.state == EditorState::Catalog;
    // 825D0D18: one piece of the selection that takes a color is enough. NOT RETAIL YET: only a piece under the view takes a
    // style.
    let color_ok = session.colored().into_iter().any(|id| park_edit::takes(world, id).0);
    let style_ok = session.target.filter(|_| !catalog && session.held.is_none()).is_some_and(|id| park_edit::takes(world, id).1);
    park_quick_menu::Context {
        catalog,
        holding: session.held.is_some(),
        selected: !session.selection().is_empty(),
        fits: tuning.room(used(world, |_| true), load),
        color_ok,
        style_ok,
        closed: park_tutorial::closed_rows(&park_tutorial::rules(world)),
    }
}

/// One update of the open quick menu; returns the events the editor still gets (the shoulder releases).
fn run_quick_menu(world: &mut World, events: Vec<EditorEvent>, tuning: &Tuning) -> Vec<EditorEvent> {
    // The press that answers a popup is not also a press for the menu (paste: 825D0A88 sets screen +69 for this).
    let had_popup = world.resource::<Session>().quick.popup;
    if let Some(choice) = popup_answer(world, park_quick_menu::APPLY_ALL_POPUP) {
        let actions = world.resource_mut::<Session>().quick.answer(choice);
        run_quick_actions(world, actions, tuning);
    }
    if popup_answer(world, park_quick_menu::PASTE_FULL_POPUP).is_some() {
        world.resource_mut::<Session>().quick.popup = false;
    }
    let context = quick_context(world, tuning);
    let actions = world.resource_mut::<Session>().quick.take_picked(&context);
    run_quick_actions(world, actions, tuning);
    let mut left = Vec::new();
    for event in events {
        if matches!(event, EditorEvent::RbUp | EditorEvent::RtUp) {
            left.push(event);
            continue;
        }
        if matches!(event, EditorEvent::AUp | EditorEvent::YUp) {
            continue;
        }
        if had_popup || !world.resource::<Session>().quick.open {
            continue;
        }
        if !park_tutorial::admit_quick(&park_tutorial::rules(world), world.resource::<Session>().quick.page, event) {
            continue;
        }
        let context = quick_context(world, tuning);
        let actions = world.resource_mut::<Session>().quick.handle(event, &context, &tuning.quick);
        run_quick_actions(world, actions, tuning);
    }
    left
}

fn run_quick_actions(world: &mut World, actions: Vec<QuickAction>, tuning: &Tuning) {
    for action in actions {
        match action {
            QuickAction::Push => push_history(world, tuning),
            QuickAction::CancelHeld => {
                // Undo puts taken objects back.
                let moved = world.resource::<Session>().moved;
                let released = world.resource_mut::<Session>().release();
                for id in released.into_iter().filter(|_| !moved) {
                    remove_item(world, id);
                }
                let mut session = world.resource_mut::<Session>();
                session.editor.state = EditorState::FreeCam;
                session.posted.push(screen_mode("FreeCam"));
            }
            QuickAction::Snapshot => {
                let looks = park_edit::changed(world);
                world.resource_mut::<Session>().snapshot = looks;
            }
            QuickAction::Restore => restore_snapshot(world),
            QuickAction::Color { index, all } => {
                let session = world.resource::<Session>();
                let (tint, pieces) = (session.quick.lists.tints.get(index).copied(), session.colored());
                match tint {
                    Some(tint) if all => park_edit::color(world, None, tint),
                    Some(tint) => pieces.into_iter().for_each(|id| park_edit::color(world, Some(id), tint)),
                    None => {}
                }
            }
            QuickAction::Style { index, all } => {
                let target = world.resource::<Session>().target;
                if all || target.is_some() {
                    park_edit::style(world, target.filter(|_| !all), index);
                }
            }
            QuickAction::Undo { held } => {
                let current = state(world);
                let target = world.resource_mut::<Session>().quick.history.undo(current, held, tuning.quick.history);
                if let Some(target) = target {
                    restore_layout(world, &target);
                }
            }
            QuickAction::Redo => {
                let target = world.resource_mut::<Session>().quick.history.redo();
                if let Some(target) = target {
                    restore_layout(world, &target);
                }
            }
            QuickAction::Copy => {
                let copied = objects(world, &world.resource::<Session>().selection());
                world.resource_mut::<Session>().quick.clipboard = copied;
            }
            QuickAction::Paste => paste(world),
            QuickAction::Full => {
                info!("SKATE_DROPPER paste refused: too many objects");
                let shown = raise_popup(world, too_many_request(park_quick_menu::PASTE_FULL_POPUP));
                world.resource_mut::<Session>().quick.popup = shown;
            }
            QuickAction::Sound(name) => {
                world.write_message(crate::ui_audio::FrontendSound::named(name));
            }
            QuickAction::Popup(request) => {
                if !raise_popup(world, request) {
                    // Nobody can answer: No.
                    let actions = world.resource_mut::<Session>().quick.answer(1);
                    run_quick_actions(world, actions, tuning);
                }
            }
        }
    }
}

/// The clipboard in hand at the cursor. One object turns with the camera, several keep the turns they were copied with.
fn paste(world: &mut World) {
    let copied = world.resource::<Session>().quick.clipboard.clone();
    if copied.is_empty() || world.resource::<Session>().hand().is_none() {
        return;
    }
    match copies(world, &copied) {
        Ok((frame, members)) => {
            let mut session = world.resource_mut::<Session>();
            let basis = (members.len() > 1).then_some(frame);
            session.hold(members, basis);
            session.editor.state = EditorState::Manipulate;
            session.posted.push(screen_mode("Manipulate"));
        }
        Err(error) => warn!("SKATE_DROPPER paste: {error}"),
    }
}

fn restore_snapshot(world: &mut World) {
    let looks = world.resource::<Session>().snapshot.clone();
    park_edit::restore(world, &looks);
}

/// The layout an undo step brings back, without the object in hand.
fn state(world: &World) -> Layout {
    let session = world.resource::<Session>();
    let mut pieces = park_edit::changed(world);
    pieces.retain(|id, _| session.moved || !session.in_hand(*id));
    Layout { objects: layout(world, true), pieces }
}

fn push_history(world: &mut World, tuning: &Tuning) {
    let state = state(world);
    world.resource_mut::<Session>().quick.history.push(state, tuning.quick.history);
}

/// The dropped objects where they are now; `placed_only` leaves out those in hand.
fn layout(world: &World, placed_only: bool) -> Vec<Placed> {
    let session = world.resource::<Session>();
    let Some(dropped) = world.get_resource::<Dropped>() else { return Vec::new() };
    let Some(dynamics) = world.get_resource::<crate::physics::GamePhysics>().and_then(|p| p.prop_dynamics()) else { return Vec::new() };
    dropped
        .objects
        .iter()
        .filter(|(id, ..)| !placed_only || !session.in_hand(*id))
        .filter_map(|(id, name, _)| {
            let (origin, basis) = dynamics.pose(*id)?;
            Some(Placed { id: *id, name: name.clone(), position: [origin.x, origin.y, origin.z], basis: basis.columns, tint: None })
        })
        .collect()
}

/// What the placed items `keep` picks take from the budget, those in hand included.
fn used(world: &World, keep: impl Fn(u32) -> bool) -> Load {
    let objects = world.get_resource::<Dropped>().map_or(0, |d| d.objects.iter().filter(|o| keep(o.0)).map(|o| crate::custom_props::slots(world, &o.1)).sum());
    let Some(catalog) = world.get_resource::<Catalog>() else { return Load { objects, ..Default::default() } };
    park_edit::templates_of(world)
        .filter(|(id, _)| keep(*id))
        .fold(Load { objects, ..Default::default() }, |load, (_, template)| load.with_piece(catalog.cost(template)))
}

/// The dropped objects and park pieces `ids` where they are now, in that order.
fn objects(world: &World, ids: &[u32]) -> Vec<Placed> {
    if ids.is_empty() {
        return Vec::new();
    }
    let mut all = layout(world, false);
    all.extend(park_edit::placed(world));
    ids.iter().filter_map(|id| all.iter().find(|o| o.id == *id).cloned()).collect()
}

/// Make the dropped objects match `target`: extra ones go, moved ones go back, missing ones are made again (their new
/// body ids replace the old ones in the history). The park pieces take their looks back.
fn restore_layout(world: &mut World, target: &Layout) {
    use skate_core::math::{Basis3, Vector3};
    park_edit::restore(world, &target.pieces);
    let target = &target.objects;
    let now = layout(world, true);
    let same = |a: &Placed, b: &Placed| a.id == b.id && a.name == b.name;
    for object in now.iter().filter(|o| !target.iter().any(|t| same(t, o))) {
        remove_object(world, object.id);
    }
    for object in target {
        let origin = Vector3::new(object.position[0], object.position[1], object.position[2]);
        let basis = Basis3 { columns: object.basis };
        match now.iter().find(|o| same(o, object)) {
            Some(current) if current == object => {}
            Some(_) => {
                if let Some(mut physics) = world.get_resource_mut::<crate::physics::GamePhysics>() {
                    physics.place_prop(object.id, origin, basis);
                }
            }
            None => match place_prop(world, &object.name, origin, basis) {
                Ok((id, entity)) => {
                    world.get_resource_or_init::<Dropped>().objects.push((id, object.name.clone(), entity));
                    let mut session = world.resource_mut::<Session>();
                    for entry in session.quick.history.states_mut().flat_map(|l| &mut l.objects).filter(|p| same(p, object)) {
                        entry.id = id;
                    }
                }
                Err(error) => warn!("SKATE_DROPPER restore: {error}"),
            },
        }
    }
    info!("SKATE_DROPPER layout restored: {} objects", target.len());
}

/// The catalog as the FE 53 movie reads it (SkatePark natives, research b1176).
fn view(world: &World) -> crate::object_dropper_host::DropperView {
    use crate::object_dropper_host::{category_id, item_id, style_id, terrain_id, DropperView};
    let session = world.resource::<Session>();
    let Some(catalog) = world.get_resource::<Catalog>() else { return DropperView::default() };
    let editor = &session.editor;
    let unlocks = world.get_resource::<crate::career::CareerState>().map(|c| &c.career.unlocks);
    let kind = skate_core::career::unlocks::kind::SKATEPARK_SET;
    let unlocked = |item: &Item| item.unlock.as_deref().is_none_or(|n| unlocks.is_none_or(|u| u.is_unlocked(kind, n)));
    let tabs = catalog.tabs();
    let subs = tabs.get(editor.tab).map(|t| catalog.sub_categories(&t.key)).unwrap_or_default();
    let items = subs.get(editor.sub).map(|s| catalog.listed(&s.key, editor.size)).unwrap_or_default();
    let selected = catalog.selected(editor);
    let terrain = selected.is_some_and(|i| catalog.is_terrain(i));
    let tuning = world.get_resource::<Tuning>().cloned().unwrap_or_default();
    let all = used(world, |_| true);
    let rules = park_tutorial::rules(world);
    let own = |text: &Option<String>| text.as_ref().map(|t| format!("#{t}"));
    DropperView {
        color: session.quick.lists.colors.get(session.quick.color).copied().unwrap_or([255; 3]),
        terrain,
        style: selected.filter(|_| terrain).map_or("", |i| style_id(&i.name)),
        warning: tuning.smackable(all.objects, 0).max(tuning.terrain(all, Load::default())) > tuning.warning,
        tabs: tabs.iter().map(|c| category_id(c.name.as_deref())).collect(),
        subs: subs
            .iter()
            .map(|s| (own(&s.text).unwrap_or_else(|| category_id(s.name.as_deref())), catalog.listed(&s.key, editor.size).into_iter().filter(|i| unlocked(i)).count()))
            .collect(),
        items: items.iter().map(|i| own(&i.text).unwrap_or_else(|| if catalog.is_terrain(i) { terrain_id(&i.name) } else { item_id(&i.name) })).collect(),
        unlocked: items.iter().map(|i| unlocked(i)).collect(),
        newly_unlocked: items
            .iter()
            .map(|i| i.unlock.as_deref().is_some_and(|n| unlocks.is_some_and(|u| u.is_new(kind, n))))
            .collect(),
        tab: editor.tab,
        sub: editor.sub,
        item: editor.item,
        selecting_sub: !editor.in_items,
        size: selected.map_or(0, Item::size),
        unlock_string: selected.and_then(|i| i.unlock.as_deref()).map_or_else(String::new, |n| format!("ID_{n}")),
        item_selected: session.held.is_some(),
        duplicate_allowed: !session.selection().is_empty(),
        duplicate: false,
        ui_hidden: rules.ui_hidden,
        cursor_hidden: rules.cursor_hidden,
    }
}

/// The catalog shape plus retail's A-on-item gate (825CAC18, b1174): an item with an unlock name needs UnlockMgr
/// kind 7 (career unlocks; no career loaded counts as unlocked), then the budget must take one more object.
fn shape(world: &World) -> Shape {
    let Some(catalog) = world.get_resource::<Catalog>() else { return Shape::default() };
    let editor = &world.resource::<Session>().editor;
    let mut shape = catalog.shape(editor);
    let session = world.resource::<Session>();
    (shape.hover, shape.moved, shape.grouped) = (session.hover.is_some(), session.moved, session.group.len());
    let tuning = world.get_resource::<Tuning>().cloned().unwrap_or_default();
    let all = used(world, |_| true);
    let selection = session.selection();
    shape.placed = all.objects > 0 || (all.pieces > 0 && park_edit::has_terrain(world));
    shape.copy_full = !tuning.room(all, used(world, |id| selection.contains(&id)));
    if session.held.is_some() {
        // The items in hand are already among the placed ones (doc 31).
        let hand = used(world, |id| session.in_hand(id));
        let fits = tuning.room(all.without(hand), hand);
        shape.refused = if fits { None } else { Some(TOO_MANY) };
    } else if let Some(item) = catalog.selected(editor) {
        let unlocks = world.get_resource::<crate::career::CareerState>().map(|c| &c.career.unlocks);
        let locked = item.unlock.as_deref().is_some_and(|name| {
            unlocks.is_some_and(|u| !u.is_unlocked(skate_core::career::unlocks::kind::SKATEPARK_SET, name))
        });
        let one = if catalog.is_terrain(item) { Load::default().with_piece(catalog.cost(&item.piece)) } else { Load { objects: catalog.slots(&item.name), ..Default::default() } };
        shape.refused = if catalog.missing.contains(&item.piece) {
            // Retail builds these with another creator (IsItemMissing 82882378, b1175; not checked what it shows).
            Some("no model")
        } else if locked {
            Some("locked")
        } else if catalog.is_terrain(item) && !park_edit::has_terrain(world) {
            // 825CAC18: nothing happens while the item loads.
            Some("still loading")
        } else if !tuning.room(all, one) {
            Some(TOO_MANY)
        } else {
            None
        };
    }
    shape
}

/// [`Shape::refused`] when the budget is full.
pub(crate) const TOO_MANY: &str = "too many objects";
/// The callback id of the too-many-objects popup.
pub(crate) const TOO_MANY_POPUP: &str = "engine:dropper.too_many";
/// 825CA178's sound for a refused placement, before the popup's own `core_error`.
pub(crate) const INVALID_PLACEMENT_SOUND: &str = "sp_invalid_placement";

/// The too-many-objects popup (825C8E20 from the editor, 825CFDFC from Paste).
pub(crate) fn too_many_request(callback: &str) -> skate_core::fe_popup::PopupRequest {
    skate_core::fe_popup::PopupRequest {
        title: "ID_SKATEPARK_OBJECTLIMIT_WARNING".into(),
        description: "ID_SKATEPARK_TOO_MANY_OBJECTS".into(),
        options: vec!["ID_COMMON_OK".into()],
        callback: callback.into(),
        ..Default::default()
    }
}

/// The callback id of the full group's popup.
pub(crate) const GROUP_FULL_POPUP: &str = "engine:dropper.group_full";

/// 825C8F10, raised by 825C84A8 when 8287A750 answers 3.
pub(crate) fn group_full_request() -> skate_core::fe_popup::PopupRequest {
    skate_core::fe_popup::PopupRequest { description: "ID_SKATEPARK_GROUPSELECTFULL".into(), ..too_many_request(GROUP_FULL_POPUP) }
}

/// Queue an engine popup; false when no menu stage is up to show it.
fn raise_popup(world: &mut World, request: skate_core::fe_popup::PopupRequest) -> bool {
    world.get_resource_mut::<crate::popup_host::PopupMods>().is_some_and(|mut p| {
        if p.stage_ready {
            p.engine_requests.push(request);
        }
        p.stage_ready
    })
}

/// 825C8E20; `placing`: from A with an object in hand.
fn too_many_popup(world: &mut World, placing: bool) {
    if placing {
        world.write_message(crate::ui_audio::FrontendSound::named(INVALID_PLACEMENT_SOUND));
    }
    world.write_message(crate::ui_audio::FrontendSound::named(LOCKED_SOUND));
    let shown = raise_popup(world, too_many_request(TOO_MANY_POPUP));
    world.resource_mut::<Session>().popup = shown;
}

/// The callback id of the locked item popup.
pub(crate) const LOCKED_POPUP: &str = "engine:dropper.locked";

/// FE popup table records 0xC2 / 0xC1 / 0xC0 (b1175 section 4) raised by 825CAC18 for a locked item by its reason;
/// none for the silent reason (only the `core_error` sound).
pub(crate) fn locked_item_popup(reason: LockReason) -> Option<skate_core::fe_popup::PopupRequest> {
    let (description, options): (&str, &[&str]) = match reason {
        LockReason::Silent => return None,
        LockReason::Promo => ("ID_SKATEPARK_DRPEPPERLOCKEDASSET", &["ID_COMMON_OK"]),
        LockReason::Dlc => ("ID_SKATEPARK_ASSET_DLC_LOCKED", &["ID_COMMON_YES", "ID_COMMON_NO"]),
        LockReason::Progression => ("ID_SKATEPARK_ASSET_PROGRESSION_LOCKED", &["ID_COMMON_YES", "ID_COMMON_NO"]),
    };
    Some(skate_core::fe_popup::PopupRequest {
        title: "ID_ERROR_SKATE_PARK".into(),
        description: description.into(),
        options: options.iter().map(|s| s.to_string()).collect(),
        callback: LOCKED_POPUP.into(),
        ..Default::default()
    })
}

fn locked_popup(world: &mut World) {
    let reason = world.get_resource::<Catalog>().map_or(LockReason::Progression, |c| {
        let editor = &world.resource::<Session>().editor;
        c.locks.reason(c.selected(editor).and_then(|i| i.unlock.as_deref()).unwrap_or(""))
    });
    info!("SKATE_DROPPER locked item: {reason:?}");
    let Some(request) = locked_item_popup(reason) else {
        world.write_message(crate::ui_audio::FrontendSound::named(LOCKED_SOUND));
        return;
    };
    let shown = raise_popup(world, request);
    world.resource_mut::<Session>().popup = shown;
}

/// Spawn the catalog item in hand at the cursor and hold it (retail: the held object is the real object, moved with
/// the cursor, b1172).
fn pick_up(world: &mut World) {
    let (name, piece, position, basis) = {
        let session = world.resource::<Session>();
        let Some((catalog, item)) = world.get_resource::<Catalog>().and_then(|c| Some((c, c.selected(&session.editor)?))) else { return };
        let Some(at) = session.hand() else { return };
        // 82888FE8: the cached turn, else the world's axes.
        (item.name.clone(), catalog.is_terrain(item).then(|| item.piece.clone()), at, session.cached.unwrap_or(WORLD_AXES))
    };
    let made = match piece {
        Some(piece) => park_edit::add(world, &piece, None, park_edit::Stand { position, basis }),
        None => drop_object(world, &name, position, 0.0),
    };
    match made {
        Ok(id) => {
            let mut session = world.resource_mut::<Session>();
            session.cached = Some(basis);
            session.hold(vec![Member::single(id)], Some(basis));
        }
        Err(error) => {
            warn!("SKATE_DROPPER {name}: {error}");
        }
    }
}

/// The nearest map surface on a camera's way.
fn camera_cast(world: &World, from: [f32; 3], to: [f32; 3], radius: f32) -> Option<CameraHit> {
    let vector = |p: [f32; 3]| skate_core::math::Vector3::new(p[0], p[1], p[2]);
    let physics = world.get_resource::<crate::physics::GamePhysics>()?;
    let hit = physics.world().query_swept_line(vector(from), vector(to), radius).ok()??.geometry;
    Some(CameraHit {
        fraction: hit.fraction,
        position: [hit.position.x, hit.position.y, hit.position.z],
        normal: [hit.normal.x, hit.normal.y, hit.normal.z],
    })
}

/// The boxes of the live props by body id.
fn object_boxes(world: &World) -> Vec<(u32, ObjectBox)> {
    let Some(dynamics) = world.get_resource::<crate::physics::GamePhysics>().and_then(|p| p.prop_dynamics()) else { return Vec::new() };
    dynamics
        .obstacle_boxes()
        .into_iter()
        .map(|(id, c, basis, h, ..)| (id, ObjectBox { center: [c.x, c.y, c.z], axes: basis.columns, half: [h.x, h.y, h.z] }))
        .collect()
}

/// The boxes of the live props and of the park pieces among `ids`.
fn item_boxes(world: &World, ids: &[u32]) -> Vec<(u32, ObjectBox)> {
    let mut boxes = object_boxes(world);
    boxes.extend(park_edit::boxes(world, ids));
    boxes
}

/// The item the editor acts on and the piece the quick menu colors. Without the terrain export a piece only takes color and
/// style, and an object always covers it.
fn under_view(object: Option<(f32, u32)>, piece: Option<(f32, u32)>, terrain: bool) -> (Option<u32>, Option<u32>) {
    let nearer = |(p, _): &(f32, u32)| object.is_none_or(|(o, _)| terrain && *p < o);
    match piece.filter(nearer) {
        Some((_, id)) => (terrain.then_some(id), Some(id)),
        None => (object.map(|(_, id)| id), None),
    }
}

/// The turn of an object that turns with the camera.
fn camera_frame(yaw: f32) -> [[f32; 3]; 3] {
    let (s, c) = yaw.sin_cos();
    [[c, 0., -s], [0., 1., 0.], [s, 0., c]]
}

/// The dropped object (in a park tutorial also a world script's prop) under the view, nearest first, and how far.
fn object_under(world: &World, eye: [f32; 3], look: [f32; 3], reach: f32) -> Option<(f32, u32)> {
    let mut ids: BTreeSet<u32> = park_tutorial::script_bodies(world).collect();
    ids.extend(world.get_resource::<Dropped>().into_iter().flat_map(|d| d.objects.iter().map(|o| o.0)));
    if ids.is_empty() {
        return None;
    }
    object_boxes(world)
        .into_iter()
        .filter(|(id, _)| ids.contains(id))
        .filter_map(|(id, b)| Some((b.hit(eye, look).filter(|t| *t <= reach)?, id)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

/// 8288D418: the group, else the placed object under the view, goes in hand; the undo step keeps where they were.
fn take_objects(world: &mut World, tuning: &Tuning) {
    let selection = world.resource::<Session>().selection();
    let taken = objects(world, &selection);
    let Some((at, frame, members)) = gather(&taken, &item_boxes(world, &selection)) else {
        let mut session = world.resource_mut::<Session>();
        session.group.clear();
        session.editor.state = EditorState::FreeCam;
        session.posted.push(screen_mode("FreeCam"));
        return;
    };
    push_history(world, tuning);
    world.resource_mut::<Session>().take(at, frame, members, tuning);
}

/// New objects like `originals`, all or none, as they are taken in hand.
fn copies(world: &mut World, originals: &[Placed]) -> Result<([[f32; 3]; 3], Vec<Member>), String> {
    use skate_core::math::{Basis3, Vector3};
    let load = world.get_resource::<Catalog>().map(|c| c.load_of(originals.iter()));
    let load = load.unwrap_or(Load { objects: originals.len(), ..Default::default() });
    if !world.get_resource::<Tuning>().cloned().unwrap_or_default().room(used(world, |_| true), load) {
        return Err(TOO_MANY.into());
    }
    let mut made: Vec<Placed> = Vec::new();
    for object in originals {
        let [x, y, z] = object.position;
        let new = if object.tint.is_some() {
            park_edit::add(world, &object.name, object.tint, park_edit::Stand { position: object.position, basis: object.basis })
        } else {
            place_prop(world, &object.name, Vector3::new(x, y, z), Basis3 { columns: object.basis }).map(|(id, entity)| {
                world.get_resource_or_init::<Dropped>().objects.push((id, object.name.clone(), entity));
                id
            })
        };
        match new {
            Ok(id) => made.push(Placed { id, ..object.clone() }),
            Err(error) => {
                for object in made {
                    remove_item(world, object.id);
                }
                return Err(error);
            }
        }
    }
    let ids: Vec<u32> = made.iter().map(|o| o.id).collect();
    let (_, frame, members) = gather(&made, &item_boxes(world, &ids)).ok_or("nothing to copy")?;
    Ok((frame, members))
}

/// A copy of dropped objects `sources` in hand, turned like them. The caller checked the budget.
fn copy_objects(world: &mut World, sources: &[u32]) -> bool {
    let originals = objects(world, sources);
    if originals.is_empty() || world.resource::<Session>().hand().is_none() {
        return false;
    }
    match copies(world, &originals) {
        Ok((frame, members)) => {
            world.resource_mut::<Session>().hold(members, Some(frame));
            true
        }
        Err(error) => {
            warn!("SKATE_DROPPER copy: {error}");
            false
        }
    }
}

/// 82887D50: the object under the view joins the group; none without one.
fn add_to_group(world: &mut World, rules: &GroupRules) -> Option<Grouped> {
    let session = world.resource::<Session>();
    // NOT RETAIL YET: a world script's prop can only be deleted.
    let id = session.hover.filter(|id| !park_tutorial::script_bodies(world).any(|body| body == *id))?;
    let boxes = item_boxes(world, &[session.group.as_slice(), &[id]].concat());
    let middle = middle(&objects(world, &session.group), &boxes);
    let own = boxes.iter().find(|(other, _)| *other == id).map(|(_, b)| b);
    Some(group_add(&mut world.resource_mut::<Session>().group, id, middle, own, rules))
}

impl Session {
    /// Another map loaded under the editor: what it held and where it stood belong to the old one.
    fn leave_map(&mut self) {
        self.release();
        self.quick.hide();
        (self.cursor, self.target) = (None, None);
    }
}

/// Empty the hand without placing: new objects go, placed ones go back (825CA178, 82517260).
fn cancel_hand(world: &mut World, tuning: &Tuning) {
    let moved = world.resource::<Session>().moved;
    let released = world.resource_mut::<Session>().release();
    if released.is_empty() {
        return;
    }
    if !moved {
        for id in released {
            remove_item(world, id);
        }
        return;
    }
    let current = state(world);
    let target = world.resource_mut::<Session>().quick.history.undo(current, true, tuning.quick.history);
    if let Some(target) = target {
        restore_layout(world, &target);
    }
}

/// Retail close (825CB440 / FE 53 slot 6 825C8278): the skater comes back at the cursor, facing the camera.
fn close(world: &mut World) {
    use park_quick_menu::Page;
    let quick = &world.resource::<Session>().quick;
    if quick.open && matches!(quick.page, Page::Color | Page::Style) {
        // A mod closed it in the middle of a preview.
        restore_snapshot(world);
    }
    // Before the park pieces close: putting a taken object back restores the whole layout.
    let tuning = world.get_resource::<Tuning>().cloned().unwrap_or_default();
    let in_challenge = challenge_running(world);
    cancel_hand(world, &tuning);
    park_edit::set_hand(world, std::iter::empty());
    crate::piece_look::show(world, Default::default());
    if let Some(mut backdrop) = world.get_resource_mut::<crate::fe_backdrop::FeBackdrop>() {
        backdrop.catalog = None;
    }
    if let Some(mut hud) = world.get_resource_mut::<crate::fe_backdrop::FeHud>() {
        hud.catalog = false;
    }
    park_edit::end(world);
    world.remove_resource::<park_snapping::Snaps>();
    world.remove_resource::<park_placement::Spots>();
    let (target, yaw) = {
        let mut session = world.resource_mut::<Session>();
        session.open = false;
        session.popup = false;
        session.quick.hide();
        (session.hover, session.eye) = (None, None);
        session.group.clear();
        let target = session.cursor.take().map(|c| c.position);
        (target, session.camera.yaw)
    };
    set_skater_hidden(world, false);
    if let Some(mut living) = world.get_resource_mut::<crate::living_world::LivingWorldSettings>() {
        living.editor_off = false;
    }
    if let Some(p) = target {
        let (s, c) = yaw.sin_cos();
        let mut matrix = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [p[0], p[1], p[2], 0.0]];
        matrix[0] = [c, 0.0, -s, 0.0];
        matrix[2] = [s, 0.0, c, 0.0];
        let mut skater = world.resource_mut::<crate::physics::SkaterRuntime>();
        let fit = skater.ground_fit;
        if let Err(error) = skater.travel_fit(matrix, None, true, fit) {
            warn!("SKATE_DROPPER close: {error}");
        }
        // 825CB440 outside a challenge: the marker takes the respawn matrix, on board (b1173, b422).
        let generation = world.get_resource::<crate::map_transition::CurrentMap>().map_or(0, |m| m.generation);
        if let Some(mut marker) = world.get_resource_mut::<crate::session_marker::SessionMarker>().filter(|_| !in_challenge) {
            marker.set(matrix, true, generation);
        }
    }
    info!("SKATE_DROPPER close at {target:?}");
}

/// Dropped objects by body id and their render entity (ours: retail's list lives in the ParkSetup state, b1170 1.5).
#[derive(Resource, Default)]
pub(crate) struct Dropped {
    pub objects: Vec<(u32, String, Option<Entity>)>,
}

/// Drop catalog prop `name` at `position` facing `yaw`; returns its body id. The single entry for game and mod drops.
pub(crate) fn drop_object(world: &mut World, name: &str, position: [f32; 3], yaw: f32) -> Result<u32, String> {
    use skate_core::math::{Basis3, Vector3};
    let placed = used(world, |_| true).objects;
    if !world.get_resource::<Tuning>().cloned().unwrap_or_default().fits(placed, crate::custom_props::slots(world, name)) {
        return Err("drop: too many objects".into());
    }
    let (s, c) = yaw.sin_cos();
    let basis = Basis3 { columns: [[c, 0., -s], [0., 1., 0.], [s, 0., c]] };
    let (id, entity) = place_prop(world, name, Vector3::new(position[0], position[1], position[2]), basis)?;
    world.get_resource_or_init::<Dropped>().objects.push((id, name.to_owned(), entity));
    info!("SKATE_DROPPER drop {name} id={id} at {position:?}");
    Ok(id)
}

/// A library prop's body and visible copy at a pose (the dropper and world scripts' Dmo.Spawn); no limit, no list.
pub(crate) fn place_prop(world: &mut World, name: &str, origin: skate_core::math::Vector3, basis: skate_core::math::Basis3) -> Result<(u32, Option<Entity>), String> {
    let (mut spec, surface) = prop_spec(world, name).map_err(|e| format!("place: {e}"))?;
    spec.origin = origin;
    spec.basis = basis;
    let mut physics = world.get_resource_mut::<crate::physics::GamePhysics>().ok_or("place: no physics")?;
    let id = physics.spawn_runtime_prop(&spec, surface).ok_or("place: no body")?;
    Ok((id, show_model(world, name, id)))
}

/// The body spec and packed surface of prop `name`: a mod's, else the library's.
pub(crate) fn prop_spec(world: &World, name: &str) -> Result<(crate::physics::prop_dynamics::RuntimeProp, u32), String> {
    if let Some(found) = crate::custom_props::spec(world, name) {
        return found;
    }
    let physics = world.get_resource::<crate::physics::GamePhysics>().ok_or("no physics")?;
    physics.dropper_spec(name).ok_or_else(|| match name.split_once(':') {
        Some((owner, _)) => format!("{name} comes from the mod {owner}, which is not running or no longer has it"),
        None => format!("unknown prop {name}"),
    })
}

/// The visible copy of prop `name` for body `id`.
pub(crate) fn show_model(world: &mut World, name: &str, id: u32) -> Option<Entity> {
    crate::custom_props::spawn_model(world, name, id).or_else(|| clone_template(world, name, id))
}

/// The mods' props changed: an open catalog lists them again.
pub(crate) fn refresh_custom(world: &mut World) {
    if !world.contains_resource::<Catalog>() {
        return;
    }
    world.resource_scope(|world, mut catalog: Mut<Catalog>| {
        if let Some(props) = world.get_resource::<crate::custom_props::CustomProps>() {
            catalog.set_custom(props);
        }
        let Some(mut session) = world.get_resource_mut::<Session>().filter(|s| s.open) else { return };
        let session = &mut *session;
        let editor = &mut session.editor;
        editor.tab = editor.tab.min(catalog.shape(editor).tabs.saturating_sub(1));
        editor.sub = editor.sub.min(catalog.shape(editor).subs.saturating_sub(1));
        editor.item = editor.item.min(catalog.shape(editor).items.saturating_sub(1));
        if editor.state == EditorState::Catalog {
            editor.in_items = false;
            session.posted.push(screen_mode("Catalog"));
        }
    });
}

/// Remove the dropped objects with these names, and empty the hand if it holds one. Where they stood.
pub(crate) fn remove_named(world: &mut World, names: &BTreeSet<String>) -> Vec<Placed> {
    let ids = |world: &World| -> Vec<u32> {
        world.get_resource::<Dropped>().map(|d| d.objects.iter().filter(|o| names.contains(&o.1)).map(|o| o.0).collect()).unwrap_or_default()
    };
    let named = ids(world);
    let Some(session) = world.get_resource::<Session>().filter(|_| !named.is_empty()) else { return Vec::new() };
    if session.members.iter().any(|m| named.contains(&m.id)) {
        let tuning = world.get_resource::<Tuning>().cloned().unwrap_or_default();
        cancel_hand(world, &tuning);
        let mut session = world.resource_mut::<Session>();
        session.group.clear();
        session.editor.state = EditorState::FreeCam;
        session.posted.push(screen_mode("FreeCam"));
    }
    let stood = layout(world, false).into_iter().filter(|o| names.contains(&o.name)).collect();
    for id in ids(world) {
        remove_object(world, id);
        let mut session = world.resource_mut::<Session>();
        session.hover = session.hover.filter(|h| *h != id);
    }
    stood
}

/// Put back what [`remove_named`] took, as the mod has it now. Those that do not go back.
pub(crate) fn place_again(world: &mut World, objects: Vec<Placed>) -> Vec<Placed> {
    use skate_core::math::{Basis3, Vector3};
    let mut left = Vec::new();
    for object in objects {
        let [x, y, z] = object.position;
        match place_prop(world, &object.name, Vector3::new(x, y, z), Basis3 { columns: object.basis }) {
            Ok((id, entity)) => {
                world.get_resource_or_init::<Dropped>().objects.push((id, object.name, entity));
                park_save::replaced(world, object.id, id);
            }
            Err(error) => {
                warn!("SKATE_DROPPER {}: {error}", object.name);
                left.push(object);
            }
        }
    }
    left
}

/// Remove a prop made by [`place_prop`] (body and visible copy).
pub(crate) fn remove_placed(world: &mut World, id: u32, entity: Option<Entity>) {
    if let Some(mut physics) = world.get_resource_mut::<crate::physics::GamePhysics>() {
        physics.remove_runtime_prop(id);
    }
    if let Some(entity) = entity.and_then(|e| world.get_entity_mut(e).ok()) {
        entity.despawn();
    }
}

/// Remove a dropped object or a park piece.
fn remove_item(world: &mut World, id: u32) -> bool {
    if remove_object(world, id) || park_tutorial::remove_script_body(world, id) {
        return true;
    }
    if let Some(mut session) = world.get_resource_mut::<Session>() {
        session.group.retain(|grouped| *grouped != id);
    }
    park_edit::remove(world, id)
}

/// Remove dropped object `id`; false for anything not dropped.
pub(crate) fn remove_object(world: &mut World, id: u32) -> bool {
    let Some(at) = world.get_resource::<Dropped>().and_then(|d| d.objects.iter().position(|o| o.0 == id)) else { return false };
    let (_, _, entity) = world.resource_mut::<Dropped>().objects.remove(at);
    if let Some(mut session) = world.get_resource_mut::<Session>() {
        session.group.retain(|grouped| *grouped != id);
    }
    if let Some(mut physics) = world.get_resource_mut::<crate::physics::GamePhysics>() {
        physics.remove_runtime_prop(id);
    }
    if let Some(entity) = entity.and_then(|e| world.get_entity_mut(e).ok()) {
        entity.despawn();
    }
    true
}

/// A visible copy of the hidden template's render entities, tagged with the body id (its pose follows the body).
pub(crate) fn clone_template(world: &mut World, name: &str, id: u32) -> Option<Entity> {
    use bevy::camera::primitives::Aabb;
    let mut query = world.query::<(&DropperTemplate, &Children)>();
    let children: Vec<Entity> = query.iter(world).find(|(t, _)| t.name == name)?.1.iter().collect();
    let parts: Vec<_> = children
        .iter()
        .filter_map(|&child| {
            let e = world.get_entity(child).ok()?;
            Some((
                e.get::<Mesh3d>()?.clone(),
                e.get::<MeshMaterial3d<crate::retail_render::WorldMaterial>>()?.clone(),
                *e.get::<Transform>()?,
                e.get::<Aabb>().copied(),
                e.get::<bevy::camera::visibility::RenderLayers>().cloned(),
            ))
        })
        .collect();
    info!("SKATE_DROPPER model {name} id={id} parts={}", parts.len());
    let root = (
        Name::new(format!("dropped {name} {id}")),
        crate::skate_world::PropInstance { id, template: name.to_owned(), name: format!("{name}#{id}") },
        Transform::default(),
        Visibility::default(),
    );
    let mut parent = world.spawn(root);
    parent.with_children(|c| {
        for (mesh, material, transform, aabb, layers) in parts {
            let mut child = c.spawn((mesh, material, transform));
            if let Some(aabb) = aabb {
                child.insert(aabb);
            }
            if let Some(layers) = layers {
                child.insert(layers);
            }
        }
    });
    Some(parent.id())
}

#[cfg(test)]
mod tests {
    use super::*;
    use park_quick_menu::Options;

    fn camera() -> EditorCamera {
        EditorCamera { yaw: 0.0, pitch: 0.3, distance: 8.0, wanted: 8.0 }
    }

    /// 82886CC8 negates both turns while nothing is in hand; 8288CE40 reads the cubed stick.
    #[test]
    fn the_right_stick_turns_the_free_and_the_orbit_camera_in_opposite_ways() {
        let (tuning, options) = (Tuning::default(), Options::default());
        let near = |a: f32, b: f32| assert!((a - b).abs() < 1e-5, "{a} {b}");
        let mut free = camera();
        free.turn([1.0, 1.0], false, &options, &tuning, 1.0);
        near(free.yaw, -0.04);
        near(free.pitch, 0.28);
        let mut held = camera();
        held.turn([1.0, 1.0], true, &options, &tuning, 1.0);
        near(held.yaw, 0.04);
        near(held.pitch, 0.33);
        let mut half = camera();
        half.turn([0.5, 0.0], false, &options, &tuning, 1.0);
        near(half.yaw, -0.005);
    }

    #[test]
    fn camera_and_cursor_move_the_same_at_any_frame_rate() {
        let (tuning, options) = (Tuning::default(), Options::default());
        for fps in [60_u32, 150, 360] {
            let (mut c, mut cursor) = (camera(), Cursor::new([0.0; 3], None, &tuning));
            for _ in 0..fps {
                let frames = UPDATES_PER_SECOND / fps as f32;
                c.turn([0.5, 0.0], false, &options, &tuning, frames);
                cursor.update([0.0, 1.0], 0.0, [0.0, 1.0], 1.0, &tuning.free, &tuning, frames);
            }
            assert!((c.yaw + 60.0 * 0.005).abs() < 1e-3, "{fps} fps: {}", c.yaw);
            assert!((cursor.position[2] - 60.0 * tuning.free.cursor).abs() < 1e-2, "{fps} fps: {:?}", cursor.position);
        }
    }

    #[test]
    fn the_zoom_stays_in_range_and_scales_the_cursor_speed() {
        let tuning = Tuning::default();
        let mut c = camera();
        c.zoom(-1.0, &tuning, 1.0);
        assert!((c.wanted - 8.7).abs() < 1e-5 && (c.distance - 8.49).abs() < 1e-4, "{c:?}");
        for (input, distance, factor) in [(1.0, 5.0, 0.2), (-1.0, 40.0, 1.5)] {
            for _ in 0..200 {
                c.zoom(input, &tuning, 1.0);
            }
            assert!((c.distance - distance).abs() < 1e-3, "{c:?}");
            assert!((c.speed_factor(true, &tuning) - factor).abs() < 1e-3);
            assert_eq!(c.speed_factor(false, &tuning), 1.0);
        }
    }

    #[test]
    fn the_invert_switches_flip_one_axis_each() {
        let tuning = Tuning::default();
        for holding in [false, true] {
            let turned = |options: Options| {
                let mut c = camera();
                c.turn([1.0, 1.0], holding, &options, &tuning, 1.0);
                (c.yaw, c.pitch - camera().pitch)
            };
            let (yaw, pitch) = turned(Options::default());
            assert_eq!(turned(Options { invert_y: true, ..Default::default() }).0, yaw);
            assert!((turned(Options { invert_y: true, ..Default::default() }).1 + pitch).abs() < 1e-5);
            assert_eq!(turned(Options { invert_x: true, ..Default::default() }), (-yaw, pitch));
        }
    }

    #[test]
    fn the_camera_pitch_stays_in_its_range() {
        let (tuning, options) = (Tuning::default(), Options::default());
        let mut c = camera();
        let mut run = |stick: f32, holding: bool| {
            for _ in 0..200 {
                c.turn([0.0, stick], holding, &options, &tuning, 1.0);
            }
            c.pitch.to_degrees().round()
        };
        assert_eq!([run(1.0, false), run(-1.0, false)], [-80.0, 60.0]);
        assert_eq!([run(1.0, true), run(-1.0, true)], [80.0, 5.0]);
    }

    /// 8288D1F0 / 8288D280: taking and placing an object moves the cursor, never the camera.
    #[test]
    fn taking_and_releasing_an_object_keeps_the_camera_in_place() {
        let start = [1.0, 2.0, 3.0];
        let mut s = Session { cursor: Some(Cursor::new(start, None, &Tuning::default())), camera: camera(), ..Default::default() };
        let near = |a: [f32; 3], b: [f32; 3]| assert!((0..3).all(|i| (a[i] - b[i]).abs() < 1e-4), "{a:?} {b:?}");
        s.hold(vec![Member::single(7)], None);
        let at = s.cursor.as_ref().unwrap().position;
        near(at, [1.0, 2.0 - 8.0 * 0.3_f32.sin(), 3.0 + 8.0 * 0.3_f32.cos()]);
        near(s.camera.eye(at, true), start);
        assert_eq!(s.release(), [7]);
        near(s.cursor.as_ref().unwrap().position, start);
        assert!(s.release().is_empty());
        near(s.cursor.as_ref().unwrap().position, start);
    }

    fn category(key: &str, parent: Option<&str>, top: bool, comp: Option<&str>, order: i32) -> Category {
        Category { key: key.into(), parent: parent.map(Into::into), name: Some(key.into()), icon: None, top_level: top,
            comp: comp.map(Into::into), order: Some(order), text: None }
    }

    fn item(name: &str, comp: &str) -> Item {
        Item { piece: "0".into(), name: name.into(), comp: comp.into(), arena: "0".into(), fps_cost: None, unlock: None, size: None, text: None }
    }

    /// b1170 1.2: tabs and sub-categories sort by EBF090FD; a sub-category lists its recipe comp's props.
    #[test]
    fn the_catalog_groups_props_by_tab_and_comp_in_order() {
        let catalog = Catalog {
            categories: vec![category("dmo1", None, true, None, 30), category("terrain1", None, true, None, 10),
                category("dmo_bins", Some("dmo1"), false, Some("dmo_bins"), 200),
                category("dmo_barriers", Some("dmo1"), false, Some("dmo_barriers"), 100),
                category("plaza", Some("terrain1"), false, Some("plaza"), 100)],
            items: vec![item("am_DMO_Glbl_safetyBarrierLong", "DMO_Barriers"), item("bg_DMO_GLBL_DumpsterMedium", "DMO_Bins")],
            tuning: HashMap::new(),
            missing: Vec::new(),
            terrain: Vec::new(),
            in_park: false,
            costs: HashMap::new(),
            locks: LockRules::default(),
            ..Default::default()
        };
        assert_eq!(catalog.tabs().iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), ["terrain1", "dmo1"]);
        assert_eq!(catalog.sub_categories("dmo1").iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), ["dmo_barriers", "dmo_bins"]);
        assert_eq!(catalog.items_in("dmo_bins").iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["bg_DMO_GLBL_DumpsterMedium"]);
        assert!(catalog.items_in("plaza").is_empty(), "terrain items are not exported yet");
    }

    fn custom(owner: &str, id: &str, extra: serde_json::Value) -> crate::custom_props::CustomProp {
        let mut options = serde_json::json!({"name": format!("My {id}"), "model": "a.glb"});
        options.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        crate::custom_props::CustomProp::new(owner, id, serde_json::from_value(options).unwrap(), vec![[[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 1.0]]], String::new())
    }

    fn custom_props(props: Vec<crate::custom_props::CustomProp>) -> crate::custom_props::CustomProps {
        crate::custom_props::CustomProps(props.into_iter().map(|p| (p.name.clone(), p)).collect())
    }

    #[test]
    fn a_mods_props_join_the_catalog_and_leave_it_as_it_was() {
        let mut catalog = Catalog {
            categories: vec![category("dmo1", None, true, None, 30), category("dmo_bins", Some("dmo1"), false, Some("DMO_Bins"), 200)],
            items: vec![item("bg_DMO_GLBL_DumpsterMedium", "DMO_Bins")],
            ..Default::default()
        };
        let (categories, items) = (catalog.categories.clone(), catalog.items.clone());
        let props = custom_props(vec![
            custom("me", "big_ramp_sm", serde_json::json!({"cost": 3})),
            custom("me", "bin", serde_json::json!({"category": "dmo_bins"})),
            custom("you", "lost", serde_json::json!({"category": "nowhere"})),
        ]);
        for _ in 0..2 {
            catalog.set_custom(&props);
            assert_eq!(catalog.sub_categories("dmo1").iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), ["dmo_bins", CUSTOM_CATEGORY]);
            let names = |key: &str| catalog.listed(key, 3).iter().map(|i| i.name.clone()).collect::<Vec<_>>();
            assert_eq!(names(CUSTOM_CATEGORY), ["me:big_ramp_sm", "you:lost"], "no size, so in every size");
            assert_eq!(names("dmo_bins"), ["bg_DMO_GLBL_DumpsterMedium", "me:bin"]);
        }
        let placed = |name: &str| Placed { id: 1, name: name.into(), position: [0.0; 3], basis: WORLD_AXES, tint: None };
        assert_eq!(catalog.load_of([placed("me:big_ramp_sm"), placed("bg_DMO_GLBL_DumpsterMedium")].iter()).objects, 4);
        assert_eq!(catalog.find("me:big_ramp_sm", 1), Some((0, 1, 0, 1)));
        catalog.set_custom(&Default::default());
        assert_eq!((&catalog.categories, &catalog.items), (&categories, &items));
        assert_eq!(catalog.slots("me:big_ramp_sm"), 1);
    }

    #[test]
    fn scripted_keys_read_times_and_bits() {
        assert_eq!(scripted_keys("1.5:4000, 2:0002,bad,3:zz"), [(1.5, 0x4000), (2.0, 0x0002)]);
        assert!(scripted_keys("").is_empty());
    }

    #[test]
    fn a_stopped_mods_rows_leave_an_open_catalog() {
        let mut world = World::new();
        let mut catalog = Catalog { categories: vec![category("dmo1", None, true, None, 30), category("dmo_bins", Some("dmo1"), false, Some("DMO_Bins"), 200)],
            items: vec![item("bg_DMO_GLBL_DumpsterMedium", "DMO_Bins")], ..Default::default() };
        let props = custom_props(vec![custom("me", "ramp", serde_json::json!({}))]);
        catalog.set_custom(&props);
        world.insert_resource(catalog);
        world.insert_resource(props);
        world.insert_resource(Session { open: true, editor: Editor { state: EditorState::Catalog, sub: 1, in_items: true, ..Default::default() }, ..Default::default() });
        assert_eq!(view(&world).items, ["#My ramp"]);
        assert_eq!(view(&world).subs[1], ("#Custom props".into(), 1));
        crate::custom_props::clear_owner(&mut world, "me");
        let session = world.resource::<Session>();
        assert_eq!((session.editor.sub, session.editor.in_items, session.posted.as_slice()), (0, false, [screen_mode("Catalog")].as_slice()));
        assert_eq!(view(&world).subs.len(), 1);
        assert_eq!(prop_spec(&world, "me:ramp").unwrap_err(), "no physics");
    }

    /// b1171: the mode tables' values are their index (FreeCam 0 .. GotoItems 29, EnableColor 0 ..).
    #[test]
    fn screen_modes_take_the_retail_table_order() {
        assert_eq!(screen_mode("FreeCam"), 0);
        assert_eq!(screen_mode("MoveOnLockedAxis"), 13);
        assert_eq!(screen_mode("Delete"), 18);
        assert_eq!(screen_mode("RefreshFengShui"), 19);
        assert_eq!(screen_mode("GotoItems"), 29);
        assert_eq!(QUICK_MENU_MODES[25], "RefreshPropertiesMenuButtonCallouts");
    }

    /// b1171 section 2: X opens the catalog from free cam, B places from manipulate (RefreshFengShui), RB / RT are held.
    #[test]
    fn a_locked_item_raises_the_progression_popup() {
        let p = locked_item_popup(LockReason::Progression).unwrap();
        assert_eq!((p.title.as_str(), p.description.as_str()), ("ID_ERROR_SKATE_PARK", "ID_SKATEPARK_ASSET_PROGRESSION_LOCKED"));
        assert_eq!(p.options, ["ID_COMMON_YES", "ID_COMMON_NO"]);
        assert!(!p.cancelable, "record 0xC0: not cancelable");
        assert_eq!(p.callback, LOCKED_POPUP);
    }

    /// b1201: promo row, then the C90D array (sound only), then `unlocks` (0xC1), else 0xC0; kind 7 items only, rows
    /// whose parent chain reaches `default` only.
    #[test]
    fn locked_items_pick_their_reason_from_the_collections_rows() {
        use serde_json::json;
        let fnv1 = skate_core::career::unlocks::fnv1;
        let row = |class: &str, key: &str, parent: &str, fields: serde_json::Value| {
            json!({ "class": class, "key": key, "parent": parent, "fields": fields, "source": "t", "sha256": "" })
        };
        let array = |items: Vec<String>| json!({ "type": "Sk8::BE::tUnlockableItemInfo", "data": "", "array": { "items": items } });
        let set = |name: &str| format!("00000007{:08X}", fnv1(name));
        let data: skate_data::collections::Collections = serde_json::from_value(json!({ "version": 1, "collections": [
            row(PROMO_CLASS, PROMO_KEY, "default", json!({ PROMO_NAME: { "type": "EA::Reflection::Text", "data": "promo_unlock" } })),
            row(DLC_MAPPING, "default", "", json!({})),
            row(DLC_MAPPING, "pack", "default", json!({
                SILENT_ARRAY: array(vec![set("silent_unlock"), format!("00000005{:08X}", fnv1("dlc_unlock"))]),
                UNLOCKS_ARRAY: array(vec![set("dlc_unlock")]),
            })),
            row(DLC_MAPPING, "orphan", "elsewhere", json!({ UNLOCKS_ARRAY: array(vec![set("orphan_unlock")]) })),
        ] }))
        .unwrap();
        let rules = LockRules::from_collections(&data);
        assert_eq!(rules.reason("promo_unlock"), LockReason::Promo);
        assert_eq!(rules.reason("silent_unlock"), LockReason::Silent);
        assert_eq!(rules.reason("dlc_unlock"), LockReason::Dlc, "kind 5 in C90D does not count");
        assert_eq!(rules.reason("orphan_unlock"), LockReason::Progression, "row outside default");
        assert_eq!(rules.reason(""), LockReason::Progression);
        assert_eq!(locked_item_popup(LockReason::Silent), None);
        let promo = locked_item_popup(LockReason::Promo).unwrap();
        assert_eq!((promo.description.as_str(), promo.options.as_slice()), ("ID_SKATEPARK_DRPEPPERLOCKEDASSET", ["ID_COMMON_OK".to_string()].as_slice()));
        let dlc = locked_item_popup(LockReason::Dlc).unwrap();
        assert_eq!(dlc.description, "ID_SKATEPARK_ASSET_DLC_LOCKED");
        assert_eq!(dlc.options, ["ID_COMMON_YES", "ID_COMMON_NO"]);
    }

    #[test]
    fn the_editor_follows_the_retail_button_handlers() {
        use EditorAction::*;
        use EditorEvent::*;
        let shape = Shape { tabs: 3, subs: 4, items: 5, refused: None, sized: false, ..Default::default() };
        let mut editor = Editor::default();
        assert_eq!(editor.handle(X, false, shape), [Mode(1)]);
        assert_eq!(editor.state, EditorState::Catalog);
        assert_eq!(editor.handle(A, false, shape), [Mode(29)]);
        assert!(editor.in_items);
        assert_eq!(editor.handle(A, false, shape), [Pick, Mode(2)]);
        assert_eq!(editor.handle(RbDown, true, shape), [Mode(13)]);
        assert!(editor.lock_axis);
        assert!(editor.handle(RtDown, true, shape).is_empty() && editor.handle(X, true, shape).is_empty(), "RB is held");
        assert_eq!(editor.handle(RbUp, true, shape), [Mode(2)]);
        assert!(!editor.lock_axis);
        assert_eq!(editor.handle(X, true, shape), [ShowItem, Delete, Mode(1)]);
        assert_eq!(editor.state, EditorState::Catalog);
        assert_eq!(editor.handle(A, false, shape), [Pick, Mode(2)]);
        assert_eq!(editor.handle(A, true, shape), [Place, Sound(PLACE_SOUND), Mode(19)]);
        editor.state = EditorState::Manipulate;
        assert_eq!(editor.handle(B, true, shape), [Sound(CANCEL_SOUND), Delete, Mode(19)]);
        assert_eq!(editor.state, EditorState::FreeCam);
        assert_eq!(editor.handle(B, false, shape), [Leave]);
    }

    #[test]
    fn back_opens_the_quick_menu_where_retail_does() {
        use EditorEvent::*;
        let open = [EditorAction::QuickMenu];
        let shape = Shape { tabs: 1, subs: 1, items: 1, refused: None, sized: false, ..Default::default() };
        let mut editor = Editor::default();
        assert_eq!(editor.handle(Back, false, shape), open);
        editor.state = EditorState::Manipulate;
        assert_eq!(editor.handle(Back, true, shape), open);
        editor.state = EditorState::Catalog;
        assert!(editor.handle(Back, false, shape).is_empty(), "sub-category list");
        editor.in_items = true;
        assert_eq!(editor.handle(Back, false, shape), open);
        assert!(editor.handle(Back, false, Shape { refused: Some("locked"), ..shape }).is_empty());
    }

    /// b1174 (825CAC18): tabs wrap and refocus the sub-category list, Up / Down step the focused list, B backs out a
    /// level, X only re-sizes in the item list, single-entry lists do not step.
    #[test]
    fn the_catalog_follows_the_retail_handler() {
        use EditorAction::*;
        use EditorEvent::*;
        let shape = Shape { tabs: 3, subs: 4, items: 5, refused: None, sized: true, ..Default::default() };
        let mut editor = Editor { state: EditorState::Catalog, ..Editor::default() };
        assert!(editor.handle(X, false, shape).is_empty());
        assert_eq!(editor.handle(LtDown, false, shape), [Mode(5)]);
        assert_eq!(editor.tab, 2);
        assert_eq!(editor.handle(RtDown, false, shape), [Mode(4)]);
        assert_eq!(editor.tab, 0);
        assert_eq!(editor.handle(Up, false, shape), [Mode(7)]);
        assert_eq!(editor.sub, 3);
        assert_eq!(editor.handle(A, false, shape), [Mode(29)]);
        assert_eq!(editor.handle(Down, false, shape), [Mode(8)]);
        assert_eq!((editor.sub, editor.item), (3, 1));
        assert_eq!(editor.handle(X, false, shape), [Mode(24)]);
        assert_eq!(editor.size, 2);
        assert!(editor.handle(X, false, Shape { sized: false, ..shape }).is_empty());
        assert_eq!(editor.size, 2);
        assert_eq!(editor.handle(RtDown, false, shape), [Mode(4)]);
        assert_eq!((editor.tab, editor.sub, editor.item, editor.in_items), (1, 0, 0, false));
        assert_eq!(editor.handle(A, false, shape), [Mode(29)]);
        assert_eq!(editor.handle(B, false, shape), [Mode(28)]);
        assert_eq!(editor.handle(B, false, shape), [Mode(0)]);
        assert_eq!(editor.state, EditorState::FreeCam);
        let single = Shape { tabs: 1, subs: 1, items: 1, refused: None, sized: false, ..Default::default() };
        let mut editor = Editor { state: EditorState::Catalog, ..Editor::default() };
        assert!(editor.handle(RtDown, false, single).is_empty());
        assert!(editor.handle(Down, false, single).is_empty());
        let empty = Shape { tabs: 1, subs: 1, items: 0, refused: None, sized: false, ..Default::default() };
        editor.handle(A, false, empty);
        assert!(editor.handle(A, false, empty).is_empty());
        assert_eq!(editor.state, EditorState::Catalog);
        let locked = Shape { tabs: 1, subs: 1, items: 1, refused: Some("locked"), sized: false, ..Default::default() };
        assert_eq!(editor.handle(A, false, locked), [Refused("locked")]);
        assert_eq!(editor.state, EditorState::Catalog);
    }

    /// 825C8E20 / 825CFDFC: one OK button, not cancelable.
    #[test]
    fn the_too_many_objects_popup_has_one_ok_button() {
        let p = too_many_request(TOO_MANY_POPUP);
        assert_eq!((p.title.as_str(), p.description.as_str()), ("ID_SKATEPARK_OBJECTLIMIT_WARNING", "ID_SKATEPARK_TOO_MANY_OBJECTS"));
        assert_eq!(p.options, ["ID_COMMON_OK"]);
        assert!(!p.cancelable);
        assert_eq!(p.callback, TOO_MANY_POPUP);
        assert_ne!(p.callback, park_quick_menu::PASTE_FULL_POPUP);
    }

    /// 825CA178 / 825CAC18: over the budget the object stays in hand and the catalog stays open.
    #[test]
    fn a_full_budget_refuses_placing_and_picking_without_a_state_change() {
        use EditorAction::*;
        use EditorEvent::*;
        let full = Shape { tabs: 1, subs: 1, items: 1, refused: Some(TOO_MANY), sized: false, ..Default::default() };
        let mut editor = Editor { state: EditorState::Manipulate, ..Editor::default() };
        assert_eq!(editor.handle(A, true, full), [Refused(TOO_MANY), Mode(screen_mode("RefreshFengShui"))]);
        assert_eq!(editor.state, EditorState::Manipulate);
        assert_eq!(editor.handle(A, true, Shape { refused: None, ..full })[0], Place);
        let mut editor = Editor { state: EditorState::Catalog, in_items: true, ..Editor::default() };
        assert_eq!(editor.handle(A, false, full), [Refused(TOO_MANY)]);
        assert_eq!(editor.state, EditorState::Catalog);
    }

    /// The object in hand counts once: 46 placed and one in hand may be placed, 47 and one may not.
    #[test]
    fn placing_counts_the_object_in_hand_once() {
        let mut world = World::new();
        world.insert_resource(Catalog::default());
        world.insert_resource(Session { held: Some(1), members: vec![Member::single(1)], ..Default::default() });
        let mut refused = |count: u32| {
            world.insert_resource(Dropped { objects: (1..=count).map(|id| (id, String::new(), None)).collect() });
            shape(&world).refused
        };
        assert_eq!(refused(47), None);
        assert_eq!(refused(48), Some(TOO_MANY));
    }

    /// Popups only count as shown while a stage can show them.
    #[test]
    fn a_refusal_popup_waits_only_when_the_stage_can_show_it() {
        let mut world = World::new();
        assert!(!raise_popup(&mut world, too_many_request(TOO_MANY_POPUP)));
        world.insert_resource(crate::popup_host::PopupMods::default());
        assert!(!raise_popup(&mut world, too_many_request(TOO_MANY_POPUP)));
        world.resource_mut::<crate::popup_host::PopupMods>().stage_ready = true;
        assert!(raise_popup(&mut world, too_many_request(TOO_MANY_POPUP)));
        assert_eq!(world.resource::<crate::popup_host::PopupMods>().engine_requests.len(), 1);
    }

    #[test]
    fn the_catalog_can_change_the_object_caps() {
        let mut catalog = Catalog::default();
        catalog.tuning.insert("object_cap".into(), 2.0);
        catalog.tuning.insert("object_cap_total".into(), 3.0);
        let tuning = Tuning::from_catalog(&catalog);
        assert!(tuning.fits(1, 1) && !tuning.fits(2, 1));
    }

    /// b1172: the smackable meter allows 47 objects (max of n/47 and n/48 stays at or under 1.0).
    #[test]
    fn the_smackable_meter_caps_dropped_objects_at_47() {
        let tuning = Tuning::default();
        assert!(tuning.fits(46, 1));
        assert!(!tuning.fits(47, 1));
        assert!(tuning.smackable(36, 0) > tuning.warning);
    }

    /// b1172: moves follow the camera, the height ramp grows to its cap and resets, and the cursor stays in the
    /// cylinder around its anchor.
    #[test]
    fn the_cursor_moves_with_the_camera_inside_its_cylinder() {
        let tuning = Tuning::default();
        let mut cursor = Cursor::new([0.0, 10.0, 0.0], Some([0.0, 10.0, 0.0]), &tuning);
        cursor.update([0.0, 1.0], 0.0, [0.0, 1.0], 1.0, &tuning.free, &tuning, 1.0);
        assert!((cursor.position[2] - 0.3).abs() < 1e-6 && cursor.position[0].abs() < 1e-6);
        cursor.update([1.0, 0.0], 0.0, [0.0, 1.0], 1.0, &tuning.free, &tuning, 1.0);
        assert!((cursor.position[0] + 0.3).abs() < 1e-6, "side axis is up x forward");
        for _ in 0..200 {
            cursor.update([0.0, 1.0], 1.0, [0.0, 1.0], 1.0, &tuning.free, &tuning, 1.0);
        }
        let flat = (cursor.position[0].powi(2) + cursor.position[2].powi(2)).sqrt();
        assert!((flat - 9.0).abs() < 1e-4);
        assert!((cursor.position[1] - 17.0).abs() < 1e-4);
        assert!((cursor.ramp - 3.0).abs() < 1e-6);
        cursor.update([0.0, 0.0], 0.0, [0.0, 1.0], 1.0, &tuning.free, &tuning, 1.0);
        assert!((cursor.ramp - 0.3).abs() < 1e-6);
        let mut free = Cursor::new([0.0, 10.0, 0.0], None, &tuning);
        for _ in 0..100 {
            free.update([0.0, 1.0], 0.0, [0.0, 1.0], 1.0, &tuning.free, &tuning, 1.0);
        }
        assert!(free.position[2] > 29.0, "no anchor, no clamp (open-world dropper)");
    }

    #[test]
    fn the_catalog_tuning_overrides_the_defaults() {
        let catalog: Catalog = serde_json::from_str(r#"{"categories": [], "items": [], "tuning": {"radius": 12.0, "camera_pitch_free_min": -45.0, "held_zoom_speed": 2.0, "free_view_speed": 0.6,
            "placement_shrink": 0.9, "placement_ray": 5.0, "placement_stack": 0.0}}"#).unwrap();
        let tuning = Tuning::from_catalog(&catalog);
        assert_eq!(tuning.radius, 12.0);
        assert_eq!(tuning.height, 7.0);
        assert_eq!(tuning.camera_pitch_free, [-45.0, 60.0]);
        assert_eq!((tuning.held.zoom, tuning.free.zoom, tuning.free.along_view), (2.0, 1.0, 0.6));
        let piece = tuning.placement.piece;
        assert_eq!((piece.shrink, piece.ray, piece.stack, piece.bounds_margin), (0.9, 5.0, 1, 0.03));
    }

    #[test]
    fn pad_snapshots_become_presses_releases_and_trigger_holds() {
        use crate::input::RawInput;
        use EditorEvent::*;
        let idle = RawInput::default();
        let down = RawInput { buttons: 0x4000 | 0x0200, triggers: [0.0, 0.9], ..Default::default() };
        assert_eq!(pad_events(&idle, &down), [X, RbDown, RtDown]);
        assert!(pad_events(&down, &down).is_empty());
        assert_eq!(pad_events(&down, &idle), [RbUp, RtUp]);
        let faces = RawInput { buttons: 0x1000 | 0x8000, ..Default::default() };
        assert_eq!(pad_events(&idle, &faces), [A, Y]);
        assert_eq!(pad_events(&faces, &idle), [AUp, YUp]);
        let nav = RawInput { buttons: 0x0020 | 0x0002, triggers: [0.9, 0.0], left: [0.0, 0.8], ..Default::default() };
        assert_eq!(pad_events(&idle, &nav), [Back, Up, Down, LtDown]);
        assert!(pad_events(&nav, &nav).is_empty());
        let side = RawInput { buttons: 0x0004, left: [0.8, 0.0], ..Default::default() };
        assert_eq!(pad_events(&idle, &side), [Left, Right]);
    }

    /// The installed catalog and library load and agree (needs SKATE3_ASSET_ROOT after a Refresh Game Files).
    #[test]
    #[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
    fn the_installed_catalog_and_library_load() {
        let Some(root) = std::env::var_os("SKATE3_ASSET_ROOT").map(PathBuf::from) else { return };
        let Some(catalog) = Catalog::load(&root) else { return };
        // 119 from the disc alone (doc 27); installed DLC packages add their rows.
        assert!(catalog.items.len() >= 119, "{} items", catalog.items.len());
        let material = skate_core::physics::contact::RetailContactMaterial { static_friction: 0.5, dynamic_friction: 0.5, restitution: 0.0 };
        let step = skate_core::physics::rigid_body::RetailSimulationStep::fixed_60_hz(0, 0.01, skate_core::math::Vector3::new(0., -9.81, 0.));
        let library = Library::load(&root, material, crate::physics::prop_dynamics::prop_simulation(step)).expect("library");
        let modeled: Vec<_> = catalog.items.iter().filter(|i| !catalog.missing.contains(&i.piece)).collect();
        assert_eq!(library.len(), modeled.len());
        for item in modeled {
            let (spec, _) = library.spec(&item.name).unwrap_or_else(|| panic!("no spec for {}", item.name));
            assert!(!spec.local.is_empty(), "{} has collision", item.name);
        }
    }

    #[test]
    fn placed_objects_are_taken_copied_and_put_back() {
        use EditorAction::*;
        use EditorEvent::*;
        let over = Shape { hover: true, placed: true, ..Default::default() };
        let copying = Shape { copying: true, ..over };
        let full = Shape { copy_full: true, ..copying };
        let start = |state| Editor { state, ..Editor::default() };
        let click = |editor: &mut Editor, shape| {
            assert!(editor.handle(A, false, shape).is_empty(), "A acts on release");
            editor.handle(AUp, false, shape)
        };
        let mut editor = Editor::default();
        assert!(click(&mut editor, Shape::default()).is_empty());
        assert!(click(&mut editor, Shape { hover: false, ..over }).is_empty());
        assert!(editor.handle(AUp, false, over).is_empty(), "no press before it");
        assert_eq!(click(&mut editor, full), [CopyFull]);
        assert_eq!(editor.state, EditorState::FreeCam);
        assert_eq!(click(&mut editor, over), [Take, Sound(TAKE_SOUND), Mode(2)]);
        assert_eq!(editor.state, EditorState::Manipulate);
        assert_eq!(editor.handle(B, true, Shape { moved: true, ..over }), [Sound(CANCEL_SOUND), PutBack, Mode(19)]);
        assert_eq!(click(&mut editor, copying), [Copy, Sound(COPY_SOUND), Mode(2)]);
        // LB held: placing keeps the next copy in hand until the budget is full.
        assert_eq!(editor.handle(A, true, copying), [Place, Sound(PLACE_SOUND), Copy, Mode(19)]);
        assert_eq!(editor.state, EditorState::Manipulate);
        assert_eq!(editor.handle(A, true, full), [Place, Sound(PLACE_SOUND), CopyFull, Mode(19)]);
        assert_eq!(editor.state, EditorState::FreeCam);
        let mut editor = start(EditorState::Manipulate);
        assert_eq!(editor.handle(A, true, Shape { blocked: true, ..copying }), [Blocked, Mode(19)]);
        assert_eq!(editor.state, EditorState::Manipulate);
    }

    /// 825CC400 and 825C84A8: one undo step for all objects deleted while Y stays down, the wait halves.
    #[test]
    fn a_held_y_deletes_one_object_after_the_other() {
        use EditorAction::*;
        use EditorEvent::*;
        let rules = GroupRules { delete_repeat: 4.0, ..Default::default() };
        let over = Shape { hover: true, placed: true, ..Default::default() };
        let beside = Shape { hover: false, ..over };
        let frame = 1.0 / FRONT_END_UPDATES_PER_SECOND;
        let mut editor = Editor::default();
        assert!(editor.handle(Y, false, beside).is_empty());
        assert!(editor.tick(10.0, over, &rules).is_empty(), "a press beside an object deletes nothing later");
        assert_eq!(editor.handle(Y, false, over), [DeleteUnder { first: true }, Mode(19), Sound(DELETE_SOUND), Mode(18)]);
        let again = [DeleteUnder { first: false }, Sound(DELETE_SOUND), Mode(19)];
        assert!(editor.tick(3.0 * frame, over, &rules).is_empty());
        assert_eq!(editor.tick(1.1 * frame, over, &rules), again);
        assert!(editor.tick(1.5 * frame, over, &rules).is_empty());
        assert!(editor.tick(2.0 * frame, beside, &rules).is_empty(), "nothing under the view");
        assert_eq!(editor.tick(0.0, over, &rules), again);
        assert_eq!(editor.tick(1.1 * frame, over, &rules), again);
        assert_eq!(editor.handle(YUp, false, over), [Mode(0)]);
        assert!(editor.tick(10.0, over, &rules).is_empty());
    }

    /// 825C84A8, 825C9818.
    #[test]
    fn holding_a_starts_the_group_select() {
        use EditorAction::*;
        use EditorEvent::*;
        let rules = GroupRules::default();
        let over = Shape { hover: true, placed: true, ..Default::default() };
        let beside = Shape { hover: false, ..over };
        let mut editor = Editor::default();
        editor.handle(A, false, beside);
        assert!(editor.tick(0.15, beside, &rules).is_empty());
        assert_eq!(editor.tick(0.1, beside, &rules), [Mode(15), Sound(GROUP_SOUND), GroupStart]);
        assert_eq!(editor.state, EditorState::GroupSelect);
        assert_eq!(editor.tick(0.1, over, &rules), [GroupAdd], "A is still down");
        assert!(editor.tick(0.1, beside, &rules).is_empty());
        assert!(editor.handle(AUp, false, over).is_empty());
        assert!(editor.tick(0.1, over, &rules).is_empty());
        assert_eq!(editor.handle(Y, false, over), [Sound("core_y_button")]);
        assert_eq!(editor.tick(0.1, over, &rules), [GroupRemove]);
        editor.handle(YUp, false, over);
        assert!(editor.handle(X, false, over).is_empty(), "an empty group");
        let group = Shape { grouped: 3, ..over };
        assert_eq!(editor.handle(X, false, Shape { copying: true, copy_full: true, ..group }), [CopyFull]);
        assert_eq!(editor.state, EditorState::GroupSelect);
        assert_eq!(editor.handle(Back, false, group), [QuickMenu]);
        assert_eq!(editor.handle(X, false, group), [Take, Sound(TAKE_SOUND), Mode(2)]);
        assert_eq!(editor.state, EditorState::Manipulate);
        editor.state = EditorState::GroupSelect;
        assert_eq!(editor.handle(X, false, Shape { copying: true, ..group }), [Copy, Mode(2)]);
        editor.state = EditorState::GroupSelect;
        assert_eq!(editor.handle(B, false, group), [Sound(CANCEL_SOUND), GroupClear, Mode(0)]);
        assert_eq!(editor.state, EditorState::FreeCam);
    }

    fn placed(id: u32, position: [f32; 3], basis: [[f32; 3]; 3]) -> Placed {
        Placed { id, name: String::new(), position, basis, tint: None }
    }

    fn park_catalog() -> Catalog {
        let category = |key: &str, parent: Option<&str>, order: i32| serde_json::json!({ "key": key, "parent": parent, "name": key,
            "icon": key, "top_level": parent.is_none(), "comp": parent.map(|_| key), "order": order });
        let item = |piece: &str, comp: &str| serde_json::json!({ "piece": piece, "name": format!("aa_{piece}_lrg_Downtown"), "comp": comp,
            "arena": piece, "fps_cost": null, "unlock": null, "cost": 100_000 });
        serde_json::from_value(serde_json::json!({
            "categories": [category("terrain", None, 10), category("props", None, 30), category("plaza", Some("terrain"), 1), category("bins", Some("props"), 1)],
            "items": [item("bin", "Bins")], "terrain": [item("stairs", "Plaza")],
        })).unwrap()
    }

    #[test]
    fn terrain_is_offered_in_a_park_only() {
        let mut catalog = park_catalog();
        let tabs = |c: &Catalog| c.tabs().iter().map(|t| t.key.clone()).collect::<Vec<_>>();
        assert_eq!(tabs(&catalog), ["props"]);
        assert!(catalog.items_in("plaza").is_empty());
        catalog.in_park = true;
        assert_eq!(tabs(&catalog), ["terrain", "props"]);
        let (stairs, bin) = (catalog.items_in("plaza")[0], catalog.items_in("bins")[0]);
        assert_eq!((catalog.is_terrain(stairs), catalog.is_terrain(bin), stairs.piece.as_str()), (true, false, "stairs"));
        let old = Catalog { terrain: Vec::new(), in_park: false, ..catalog.clone() };
        assert_eq!(tabs(&old), ["terrain", "props"], "without the export nothing changes");
    }

    #[test]
    fn the_catalog_cursor_finds_an_item() {
        let mut catalog = park_catalog();
        assert_eq!(catalog.find("stairs", 1), None, "no terrain outside a park");
        catalog.in_park = true;
        assert_eq!(catalog.find("stairs", 1), Some((0, 0, 0, 3)), "the size filter follows a large piece");
        assert_eq!(catalog.find("aa_bin_lrg_Downtown", 3), Some((1, 0, 0, 3)));
        assert_eq!(catalog.find("bin", 3), None);
    }

    #[test]
    fn rt_and_rb_start_from_the_snapped_spot() {
        let quarter = [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]];
        let shown = skate_core::park_snap::Pose { axes: quarter, position: [1.0, 2.0, 3.0] };
        for (rotating, locked) in [(true, false), (false, true)] {
            let mut session = Session { cursor: Some(Cursor::new([0.0; 3], None, &Tuning::default())), snapped: Some(shown), hand_basis: Some(WORLD_AXES), ..Default::default() };
            session.switch_modes(rotating, locked, 0.0);
            assert_eq!((session.snapped, session.hand_basis), (None, Some(quarter)));
            assert_eq!(session.cursor.as_ref().unwrap().position, shown.position);
        }
        let mut session = Session { hand_basis: Some(WORLD_AXES), rotated: true, ..Default::default() };
        session.turning = Turning { axis: [0.0, 1.0, 0.0], upright: true, left: std::f32::consts::FRAC_PI_2 };
        session.switch_modes(false, false, 0.0);
        let done = session.hand_basis.unwrap();
        assert!(done.iter().flatten().zip(quarter.iter().flatten()).all(|(a, b)| (a - b).abs() < 1e-4), "letting go of RT ends the turn");
    }

    #[test]
    fn a_catalog_filter_leaves_only_its_pieces_and_their_lists() {
        let mut catalog = park_catalog();
        catalog.in_park = true;
        catalog.only = vec!["STAIRS".into()];
        assert_eq!(catalog.tabs().iter().map(|t| t.key.as_str()).collect::<Vec<_>>(), ["terrain"]);
        assert_eq!(catalog.sub_categories("terrain").len(), 1);
        assert!(catalog.items_in("bins").is_empty());
        assert_eq!(catalog.listed("plaza", 1).len(), 1, "the size filter is off");
    }

    #[test]
    fn a_flick_turns_the_object_a_quarter_in_steps() {
        let rules = RotateRules::default();
        let near = |a: [[f32; 3]; 3], b: [[f32; 3]; 3]| assert!(a.iter().flatten().zip(b.iter().flatten()).all(|(a, b)| (a - b).abs() < 1e-4), "{a:?} {b:?}");
        let run = |turning: &mut Turning, frame, flick, updates: usize| {
            (0..updates).fold(frame, |frame, i| turning.step(frame, 0.0, if i == 0 { flick } else { [0.0; 2] }, None, &rules, 1.0))
        };
        let mut turning = Turning::default();
        let first = run(&mut turning, WORLD_AXES, [1.0, 0.0], 1);
        assert!((first[0][0] - 0.15_f32.cos()).abs() < 1e-5 && turning.left > 1.0);
        let quarter = [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]];
        near(run(&mut turning, first, [0.0; 2], 10), quarter);
        assert_eq!(turning.left, 0.0);
        let mut turning = Turning::default();
        near(run(&mut turning, WORLD_AXES, [0.0, 1.0], 11), [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]]);
        let mut turning = Turning::default();
        let started = run(&mut turning, WORLD_AXES, [1.0, 0.0], 2);
        let both = run(&mut turning, started, [0.0, 1.0], 11);
        let back = run(&mut Turning::default(), both, [0.0, -1.0], 11);
        near(back, quarter);
        let fine = Turning::default().step(WORLD_AXES, 0.0, [0.0; 2], Some([1.0, 0.0]), &rules, 1.0);
        assert!((fine[0][0] - 0.04_f32.cos()).abs() < 1e-5);
    }

    #[test]
    fn the_reset_and_the_group_reach_the_object_and_the_colors() {
        let shape = Shape::default();
        let mut editor = Editor { state: EditorState::Manipulate, ..Default::default() };
        assert_eq!(editor.handle(EditorEvent::L3, true, shape), [EditorAction::Reset]);
        assert!(editor.handle(EditorEvent::L3, false, shape).is_empty());
        let mut session = Session { target: Some(4), group: vec![5, 6], ..Default::default() };
        session.editor.state = EditorState::GroupSelect;
        assert_eq!(session.colored(), [5, 6]);
        (session.editor.state, session.group) = (EditorState::FreeCam, Vec::new());
        assert_eq!(session.colored(), [4]);
        session.hold(vec![Member::single(7)], None);
        assert_eq!(session.colored(), [7]);
        session.editor.state = EditorState::Catalog;
        assert!(session.colored().is_empty());
    }

    #[test]
    fn terrain_has_its_own_budget() {
        let tuning = Tuning::default();
        let load = |objects, pieces, cost| Load { objects, pieces, cost };
        assert!(tuning.room(load(0, 450, 197_832), load(0, 1, 2_000)));
        assert!(!tuning.room(load(0, 450, 197_832), load(0, 1, 2_300)), "over the cost");
        assert!(!tuning.room(load(0, 748, 0), load(0, 1, 0)), "over the count");
        assert!(tuning.room(load(0, 748, 200_000), load(1, 0, 0)), "an object takes no terrain");
        assert!(!tuning.room(load(47, 0, 0), load(1, 0, 0)));
        let mut catalog = park_catalog();
        catalog.costs.insert("stairs".into(), 7);
        let piece = Placed { name: "stairs".into(), tint: Some([1.0; 3]), ..placed(1, [0.0; 3], WORLD_AXES) };
        assert_eq!(catalog.load_of([piece, placed(2, [0.0; 3], WORLD_AXES)].iter()), load(1, 1, 7));
        assert_eq!(load(3, 2, 9).without(load(1, 2, 4)), load(2, 0, 5));
        catalog.tuning = [("terrain_cost_cap".to_owned(), 10.0), ("terrain_piece_cap".to_owned(), 2.0)].into();
        assert_eq!(Tuning::from_catalog(&catalog).terrain_caps, [10.0, 2.0]);
    }

    #[test]
    fn the_nearer_of_object_and_piece_is_under_the_view() {
        assert_eq!(under_view(Some((5.0, 1)), Some((3.0, 2)), true), (Some(2), Some(2)));
        assert_eq!(under_view(Some((2.0, 1)), Some((3.0, 2)), true), (Some(1), None));
        assert_eq!(under_view(Some((5.0, 1)), Some((3.0, 2)), false), (Some(1), None), "no terrain export: objects first");
        assert_eq!(under_view(None, Some((3.0, 2)), false), (None, Some(2)), "and a piece only takes color and style");
    }

    #[test]
    fn a_group_keeps_its_arrangement_in_hand() {
        let turned = [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]];
        let objects = [placed(4, [1.0, 0.0, 2.0], turned), placed(9, [5.0, 1.0, 2.0], WORLD_AXES)];
        let cube = |id, center| (id, ObjectBox { center, axes: WORLD_AXES, half: [1.0; 3] });
        let (at, frame, members) = gather(&objects, &[cube(9, [5.0, 2.0, 2.0]), cube(4, [1.0, 1.0, 2.0])]).unwrap();
        let near = |a: [f32; 3], b: [f32; 3]| assert!((0..3).all(|i| (a[i] - b[i]).abs() < 1e-5), "{a:?} {b:?}");
        near(at, [3.0, 1.5, 2.0]);
        assert_eq!(frame, turned);
        for (member, object) in members.iter().zip(&objects) {
            let (position, basis) = member.pose(at, &frame);
            assert_eq!(member.id, object.id);
            near(position, object.position);
            (0..3).for_each(|i| near(basis[i], object.basis[i]));
        }
        // With the frame turned to the world's axes the row stands a quarter turn around the middle.
        near(members[0].pose(at, &WORLD_AXES).0, [3.0, 0.0, 0.0]);
        near(members[1].pose(at, &WORLD_AXES).0, [3.0, 1.0, 4.0]);
        assert!(gather(&[], &[]).is_none());
    }

    #[test]
    fn a_group_takes_each_object_once_within_its_limits() {
        let rules = GroupRules { cap: 2, ..Default::default() };
        let at = |x: f32| ObjectBox { center: [x, 0.0, 0.0], axes: WORLD_AXES, half: [1.0; 3] };
        let mut group = Vec::new();
        assert_eq!(group_add(&mut group, 1, None, Some(&at(500.0)), &rules), Grouped::Added);
        assert_eq!(group_add(&mut group, 1, Some([0.0; 3]), Some(&at(0.0)), &rules), Grouped::Already);
        assert_eq!(group_add(&mut group, 2, Some([0.0; 3]), Some(&at(71.5)), &rules), Grouped::TooFar);
        assert_eq!(group_add(&mut group, 2, Some([0.0; 3]), Some(&at(70.5)), &rules), Grouped::Added);
        assert_eq!(group_add(&mut group, 3, Some([0.0; 3]), Some(&at(0.0)), &rules), Grouped::Full);
        assert_eq!(group, [1, 2]);
        let popup = group_full_request();
        assert_eq!((popup.description.as_str(), popup.callback.as_str()), ("ID_SKATEPARK_GROUPSELECTFULL", GROUP_FULL_POPUP));
        assert_eq!(popup.title, "ID_SKATEPARK_OBJECTLIMIT_WARNING");
    }

    /// 44 placed and 3 in hand fit the cap of 47, 45 and 3 do not.
    #[test]
    fn the_budget_counts_every_object_of_a_group() {
        let mut world = World::new();
        world.insert_resource(Catalog::default());
        let dropped = |count: u32| Dropped { objects: (1..=count).map(|id| (id, String::new(), None)).collect() };
        let members: Vec<_> = (1..=3).map(Member::single).collect();
        world.insert_resource(Session { held: Some(1), members, ..Default::default() });
        world.insert_resource(dropped(47));
        assert_eq!(shape(&world).refused, None);
        assert!(shape(&world).copy_full);
        world.insert_resource(dropped(48));
        assert_eq!(shape(&world).refused, Some(TOO_MANY));
        world.insert_resource(Session { group: vec![1, 2, 3], ..Default::default() });
        world.insert_resource(dropped(44));
        assert!(!shape(&world).copy_full && shape(&world).grouped == 3);
        world.insert_resource(dropped(45));
        assert!(shape(&world).copy_full);
    }

    /// A removed object leaves the group; the others stay placed.
    #[test]
    fn removing_an_object_takes_it_out_of_the_group() {
        let mut world = World::new();
        world.insert_resource(Session { group: vec![1, 2], hover: Some(2), ..Default::default() });
        world.insert_resource(Dropped { objects: (1..=3).map(|id| (id, String::new(), None)).collect() });
        assert!(remove_object(&mut world, 1));
        assert_eq!(world.resource::<Session>().selection(), [2]);
        assert!(run_actions(&mut world, vec![EditorAction::GroupRemove], &Tuning::default()));
        assert!(world.resource::<Session>().group.is_empty());
        assert_eq!(world.resource::<Dropped>().objects.len(), 2);
    }

    #[test]
    fn taken_objects_stay_where_they_are() {
        let tuning = Tuning::default();
        let eye = [1.0, 2.0, 3.0];
        let mut s = Session { cursor: Some(Cursor::new(eye, None, &tuning)), camera: camera(), group: vec![7, 8], ..Default::default() };
        let at = [4.0, 1.0, 9.0];
        s.take(at, WORLD_AXES, vec![Member::single(7), Member::single(8)], &tuning);
        assert_eq!(s.cursor.as_ref().unwrap().position, at);
        assert!((0..3).all(|i| (s.camera.eye(at, true)[i] - eye[i]).abs() < 1e-4));
        assert!(s.moved && s.hand_basis == Some(WORLD_AXES) && s.held == Some(7) && s.group.is_empty());
        assert!(s.in_hand(8) && !s.in_hand(9));
        assert_eq!(s.release(), [7, 8]);
        assert!(!s.moved && s.hand_basis.is_none() && s.held.is_none() && !s.in_hand(8));
        assert!(s.release().is_empty());
    }

    /// A wall filling x > 5.
    fn wall(from: [f32; 3], to: [f32; 3]) -> Option<CameraHit> {
        let fraction = (5.0 - from[0]) / (to[0] - from[0]);
        (from[0] <= 5.0 && to[0] > 5.0).then(|| CameraHit { fraction, position: std::array::from_fn(|i| from[i] + (to[i] - from[i]) * fraction), normal: [-1.0, 0.0, 0.0] })
    }

    #[test]
    fn the_camera_slides_or_comes_closer_at_a_wall() {
        let near = |a: Option<[f32; 3]>, b: [f32; 3]| assert!((0..3).all(|i| (a.unwrap()[i] - b[i]).abs() < 1e-4), "{a:?} {b:?}");
        let origin = [0.0; 3];
        assert_eq!(camera_fit(origin, [4.0, 0.0, 0.0], [4.5, 0.0, 1.0], false, wall), None);
        assert_eq!(camera_fit(origin, [4.0, 0.0, 0.0], [4.0, 0.0, 0.0], false, wall), None);
        near(camera_fit(origin, [4.0, 0.0, 0.0], [6.0, 0.0, 1.0], false, wall), [4.0, 0.0, 1.0]);
        near(camera_fit(origin, [4.0, 0.0, 0.0], [10.0, 2.0, 0.0], true, wall), [5.0, 1.0, 0.0]);
        // Stopped where it stood when the slide is blocked too.
        let solid = |_: [f32; 3], _: [f32; 3]| Some(CameraHit { fraction: 0.0, position: [0.0; 3], normal: [0.0, 1.0, 0.0] });
        near(camera_fit(origin, [1.0, 2.0, 3.0], [2.0, 2.0, 3.0], true, solid), [1.0, 2.0, 3.0]);
    }

    #[test]
    fn the_first_camera_stands_behind_the_skater_or_in_the_next_free_direction() {
        let start = Tuning::default().camera_start;
        let near = |a: Option<[f32; 3]>, b: [f32; 3]| assert!((0..3).all(|i| (a.unwrap()[i] - b[i]).abs() < 1e-3), "{a:?} {b:?}");
        let (up, out) = (12.0 * 0.5, 12.0 * 30.0_f32.to_radians().cos());
        near(camera_start([0.0; 3], 0.0, &start, |_, _| None), [0.0, up, -out]);
        // Facing -x: behind is a wall at x > 4, 45 degrees further is too, 90 degrees is free.
        let close = |a: [f32; 3], b: [f32; 3]| wall([a[0] + 1.0, a[1], a[2]], [b[0] + 1.0, b[1], b[2]]);
        near(camera_start([0.0; 3], -std::f32::consts::FRAC_PI_2, &start, close), [0.0, up, -out]);
        let blocked = |from: [f32; 3], _: [f32; 3]| Some(CameraHit { fraction: 0.0, position: from, normal: [0.0; 3] });
        assert_eq!(camera_start([0.0; 3], 0.0, &start, blocked), None);
        assert_eq!(camera_start([0.0; 3], 0.0, &CameraStart { columns: 0, ..start }, |_, _| None), None);
        let mut c = camera();
        c.aim([0.0, 3.0, -4.0], [0.0; 3]);
        assert!((c.distance - 5.0).abs() < 1e-5 && c.yaw.abs() < 1e-5 && (c.pitch - 0.6_f32.asin()).abs() < 1e-5);
    }

    #[test]
    fn boxes_overlap_only_without_a_gap() {
        let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let at = |x: f32, axes| ObjectBox { center: [x, 0.0, 0.0], axes, half: [1.0; 3] };
        let (s, c) = std::f32::consts::FRAC_PI_4.sin_cos();
        let turned = [[c, 0.0, -s], [0.0, 1.0, 0.0], [s, 0.0, c]];
        assert!(at(0.0, axes).overlaps(&at(1.9, axes), 0.001));
        assert!(!at(0.0, axes).overlaps(&at(2.1, axes), 0.001));
        assert!(at(0.0, axes).overlaps(&at(2.3, turned), 0.001));
        assert!(!at(0.0, axes).overlaps(&at(2.5, turned), 0.001));
        assert_eq!(at(5.0, axes).hit([0.0; 3], [1.0, 0.0, 0.0]), Some(4.0));
        assert_eq!(at(5.0, axes).hit([0.0; 3], [0.0, 0.0, 1.0]), None);
        assert_eq!(at(-5.0, axes).hit([0.0; 3], [1.0, 0.0, 0.0]), None);
    }

    #[test]
    fn a_spot_under_the_ground_is_refused() {
        assert!(!under_the_world(None, None));
        assert!(!under_the_world(Some(0.2), None));
        assert!(under_the_world(None, Some(0.2)));
        assert!(under_the_world(Some(0.5), Some(0.2)));
        assert!(!under_the_world(Some(0.2), Some(0.5)), "a roof seen from below");
    }
}
