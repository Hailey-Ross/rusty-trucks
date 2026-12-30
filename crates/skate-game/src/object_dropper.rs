//! The Object Dropper: its catalog, the template library dropped objects are copied from, and drops.
//! docs/hails-additions/27-dynamic-props.md#object-dropper-catalog-export, research b1170.
use bevy::prelude::*;
use serde::Deserialize;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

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
fn reaches_default(rows: &[&skate_data::collections::Collection], key: &str) -> bool {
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

#[derive(Resource, Deserialize, Clone, Debug, Default)]
pub(crate) struct Catalog {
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

pub(crate) fn directory(asset_root: &Path) -> PathBuf {
    asset_root.join("private").join("object-dropper")
}

impl Catalog {
    pub(crate) fn load(asset_root: &Path) -> Option<Self> {
        let path = directory(asset_root).join("object-dropper.json");
        let text = std::fs::read_to_string(&path).ok()?;
        match serde_json::from_str(&text) {
            Ok(catalog) => Some(catalog),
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
        Self::sorted(self.categories.iter().filter(|c| c.top_level).collect())
    }

    /// A tab's sub-categories (rows whose parent is the tab).
    pub(crate) fn sub_categories(&self, tab: &str) -> Vec<&Category> {
        Self::sorted(self.categories.iter().filter(|c| !c.top_level && c.parent.as_deref() == Some(tab)).collect())
    }

    /// A sub-category's props: the recipe comp its comp field names (case-insensitive), in recipe order.
    /// The entry counts at the editor's catalog cursor.
    pub(crate) fn shape(&self, editor: &Editor) -> Shape {
        let tabs = self.tabs();
        let subs = tabs.get(editor.tab).map(|t| self.sub_categories(&t.key)).unwrap_or_default();
        let items = subs.get(editor.sub).map_or(0, |s| self.listed(&s.key, editor.size).len());
        let sized = self.selected(editor).is_some_and(|i| i.size() != 0);
        Shape { tabs: tabs.len(), subs: subs.len(), items, refused: None, sized }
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
        self.items_in(category).into_iter().filter(|i| size == 0 || i.size() == 0 || i.size() == size).collect()
    }

    pub(crate) fn items_in(&self, category: &str) -> Vec<&Item> {
        let Some(comp) = self.categories.iter().find(|c| c.key == category).and_then(|c| c.comp.as_deref()) else {
            return Vec::new();
        };
        self.items.iter().filter(|i| i.comp.eq_ignore_ascii_case(comp)).collect()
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
}

/// Pad events the editor reacts to (retail FE event ids: the Apt key table, b1171 section 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EditorEvent {
    Start,
    A,
    B,
    X,
    Y,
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
}

/// How many entries the catalog cursor can step through right now (the editor stays free of catalog data).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Shape {
    pub tabs: usize,
    pub subs: usize,
    pub items: usize,
    /// A on the item is refused: locked (UnlockMgr kind 7) or over the budget (8288EE08), b1174.
    pub refused: Option<&'static str>,
    /// The selected item has a size class (X cycles the filter only then, 825CAC18 via 8287EBA8).
    pub sized: bool,
}

/// What the editor asks the game to do for one event.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum EditorAction {
    /// Post `FEObjectDropperScreenMode_<value>` to the movie.
    Mode(u8),
    Leave,
    /// Take the item under the catalog cursor into the hand (retail 825CAC18 A on an item, b1174).
    Pick,
    /// A on an item retail refuses (its popups 0xC0..0xC2 / too many objects are not hosted yet).
    Refused(&'static str),
    Place,
    Delete,
}

/// The dropper's button handling (retail free cam 825CBB18, catalog 825CAC18, manipulate 825CA178). The movie side
/// draws from the posted modes; the game side runs the actions.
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
            (EditorState::FreeCam, Start | B) => vec![Leave],
            (EditorState::FreeCam, X) if !holding => {
                self.state = EditorState::Catalog;
                vec![Mode(screen_mode("Catalog"))]
            }
            (EditorState::Manipulate, RbDown) => {
                self.lock_axis = true;
                vec![Mode(screen_mode("MoveOnLockedAxis"))]
            }
            (EditorState::Manipulate, RtDown) => {
                self.rotating = true;
                vec![Mode(screen_mode("RotateObject"))]
            }
            (EditorState::Manipulate, RbUp) => {
                self.lock_axis = false;
                Vec::new()
            }
            (EditorState::Manipulate, RtUp) => {
                self.rotating = false;
                Vec::new()
            }
            (EditorState::Manipulate, B) => {
                self.state = EditorState::FreeCam;
                vec![Place, Mode(screen_mode("RefreshFengShui"))]
            }
            (EditorState::Manipulate, Y) if holding => {
                self.state = EditorState::FreeCam;
                vec![Delete, Mode(screen_mode("Delete"))]
            }
            _ => Vec::new(),
        }
    }
}

/// The dropper's tuning (research b1172). Retail reads these from the disc classes objectdropper / editor_cursor
/// (skater-collections); a mod can override any of them.
#[derive(Resource, Clone, Debug, PartialEq)]
pub(crate) struct Tuning {
    /// Left-stick move speed per update (objectdropper BF2D64741246823F, record object_spawner).
    pub move_speed: f32,
    /// D-pad up / down speed per update (23E188CB1C0B3760).
    pub elevate_speed: f32,
    /// Height ramp: start, growth per update, cap (retail constants 820D06C0 / 820994B4 / 82063B08).
    pub elevate_ramp: [f32; 3],
    /// Horizontal radius and height limit around the anchor (editor_cursor 893DA1B966231D76 / 0B2454C666410860).
    pub radius: f32,
    pub height: f32,
    /// Smackable meter caps (8288EA18 / 8288EB40): selection plus placed objects stay within both.
    pub smackable_caps: [f32; 2],
    /// Meter warning threshold (8288F1B8).
    pub warning: f32,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            move_speed: 0.35,
            elevate_speed: 0.1,
            elevate_ramp: [0.3, 0.15, 3.0],
            radius: 9.0,
            height: 7.0,
            smackable_caps: [47.0, 48.0],
            warning: 0.75,
        }
    }
}

impl Tuning {
    /// The defaults with the catalog's disc values over them.
    pub(crate) fn from_catalog(catalog: &Catalog) -> Self {
        let mut tuning = Self::default();
        for (key, value) in &catalog.tuning {
            match key.as_str() {
                "move_speed" => tuning.move_speed = *value,
                "elevate_speed" => tuning.elevate_speed = *value,
                "radius" => tuning.radius = *value,
                "height" => tuning.height = *value,
                _ => {}
            }
        }
        tuning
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

    /// One update: `stick` (x right, y forward, each already cubed like the GodHand bindings), `elevate` (+1 up,
    /// -1 down, 0 none), `forward` the camera's flat forward, `speed` the cursor-speed option times the zoom curve.
    pub(crate) fn update(&mut self, stick: [f32; 2], elevate: f32, forward: [f32; 2], speed: f32, tuning: &Tuning) {
        let side = [-forward[1], forward[0]];
        let step = tuning.move_speed * speed;
        let mut p = self.position;
        p[0] += (stick[0] * side[0] + stick[1] * forward[0]) * step;
        p[2] += (stick[0] * side[1] + stick[1] * forward[1]) * step;
        let [start, grow, cap] = tuning.elevate_ramp;
        if elevate == 0.0 {
            self.ramp = start;
        } else {
            p[1] += elevate * tuning.elevate_speed * speed * self.ramp;
            self.ramp = (self.ramp + grow).min(cap);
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

/// Pad presses and releases as editor events, from two `RawInput` snapshots (XInput button bits, input/platform.rs
/// BUTTONS; RT as a held trigger past half).
pub(crate) fn pad_events(before: &crate::input::RawInput, now: &crate::input::RawInput) -> Vec<EditorEvent> {
    use EditorEvent::*;
    let pressed = now.buttons & !before.buttons;
    let released = before.buttons & !now.buttons;
    let stick = |r: &crate::input::RawInput| (r.left[1] > 0.5, r.left[1] < -0.5);
    let (up_before, down_before) = stick(before);
    let (up_now, down_now) = stick(now);
    let pressed = pressed
        | if up_now && !up_before { 0x0001 } else { 0 }
        | if down_now && !down_before { 0x0002 } else { 0 };
    let mut events: Vec<EditorEvent> = [(0x0010, Start), (0x0020, Back), (0x1000, A), (0x2000, B), (0x4000, X), (0x8000, Y),
        (0x0200, RbDown), (0x0001, Up), (0x0002, Down)]
        .into_iter()
        .filter(|(bit, _)| pressed & bit != 0)
        .map(|(_, e)| e)
        .collect();
    if released & 0x0200 != 0 {
        events.push(RbUp);
    }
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

/// The open dropper: its screen state, cursor, the catalog item in hand and the last pad snapshot.
#[derive(Resource, Default)]
pub(crate) struct Session {
    /// Set by the phone row (LB + B with no photographer armed); the update opens on it.
    pub requested: bool,
    /// A locked item's popup is up; the editor takes no buttons until it is answered (the popup has focus).
    pub popup: bool,
    pub open: bool,
    pub editor: Editor,
    pub cursor: Option<Cursor>,
    pub held: Option<u32>,
    pub last: crate::input::RawInput,
    /// Orbit camera around the cursor (retail editor camera 828863A0 / 82886CC8): yaw, pitch, distance.
    pub camera: [f32; 3],
    /// The skater's roots hidden while open, with their visibility before (retail unspawns the player, b1173).
    hidden: Vec<(Entity, Visibility)>,
    /// Modes waiting for the FE 53 movie (retail_menu_stage posts them through ScreenManager.SetScreenState).
    pub posted: Vec<u8>,
    /// What the movie reads through SkatePark (object_dropper_host.rs), refreshed each update while open.
    pub view: crate::object_dropper_host::DropperView,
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

/// Orbit start: pitch and distance (NOT RETAIL YET: editor_camera's start fields are not traced, b1173 section 2).
const CAMERA_START: [f32; 2] = [0.45, 8.0];
const CAMERA_YAW_SPEED: f32 = 0.04;

pub(crate) struct ObjectDropperPlugin;

impl Plugin for ObjectDropperPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Session>()
            .add_systems(Update, update.after(crate::modding::ModCameraSet).before(crate::app::FrameSet::Verification));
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

fn update(world: &mut World) {
    let opening = world.resource::<Session>().requested && !world.resource::<Session>().open;
    if opening && challenge_running(world) {
        world.resource_mut::<Session>().requested = false;
        info!("SKATE_DROPPER refused: a challenge is running");
        return;
    }
    if opening {
        let root = world.resource::<crate::config::Config>().asset_root.clone();
        let catalog = Catalog::load(&root).map(|mut c| {
            c.locks = skate_data::collections::Collections::load(&root).map(|d| LockRules::from_collections(&d)).unwrap_or_default();
            c
        });
        let Some((position, heading)) = skater_pose(world) else { return };
        let tuning = catalog.as_ref().map(Tuning::from_catalog).unwrap_or_default();
        let last = world.resource::<crate::input::ControllerInput>().raw_input();
        let mut session = world.resource_mut::<Session>();
        session.requested = false;
        let Some(catalog) = catalog else {
            warn!("SKATE_DROPPER: no catalog (run Refresh Game Files)");
            return;
        };
        // Retail 825C79E0: cursor and camera target start at the skater + (0, 1, 0), no clamp anchor.
        session.cursor = Some(Cursor::new([position[0], position[1] + 1.0, position[2]], None, &tuning));
        session.camera = [heading, CAMERA_START[0], CAMERA_START[1]];
        session.editor = Editor::default();
        session.open = true;
        session.last = last;
        world.insert_resource(tuning);
        world.insert_resource(catalog);
        set_skater_hidden(world, true);
        if let Some(mut living) = world.get_resource_mut::<crate::living_world::LivingWorldSettings>() {
            living.editor_off = true;
        }
        info!("SKATE_DROPPER open at {position:?}");
    }
    if !world.resource::<Session>().open {
        return;
    }
    let raw = world.resource::<crate::input::ControllerInput>().raw_input();
    let tuning = world.resource::<Tuning>().clone();
    let answered = world.get_resource_mut::<crate::popup_host::PopupMods>().and_then(|mut p| {
        let i = p.engine_choices.iter().position(|(c, _)| c == LOCKED_POPUP)?;
        Some(p.engine_choices.remove(i).1)
    });
    if let Some(choice) = answered {
        // Yes (0) on 0xC0 builds a screen change through 825C5980 (825CAB20; target not read): NOT RETAIL YET.
        info!("SKATE_DROPPER locked item popup answered {choice}");
        world.resource_mut::<Session>().popup = false;
    }
    let events = {
        let mut session = world.resource_mut::<Session>();
        let events = pad_events(&session.last, &raw);
        session.last = raw;
        if session.popup { Vec::new() } else { events }
    };
    for event in events {
        let (held, actions) = {
            let shape = shape(world);
            let mut session = world.resource_mut::<Session>();
            let held = session.held;
            let actions = session.editor.handle(event, held.is_some(), shape);
            (held, actions)
        };
        // Retail re-checks the cursors after the list changes (825D1018 / 825D0EF8 after X): ours keeps the item
        // index inside the rebuilt list.
        let items = shape(world).items;
        let mut session = world.resource_mut::<Session>();
        session.editor.item = session.editor.item.min(items.saturating_sub(1));
        drop(session);
        for action in actions {
            match action {
                EditorAction::Leave => return close(world),
                EditorAction::Pick => pick_up(world),
                EditorAction::Refused(why) => {
                    info!("SKATE_DROPPER pick refused: {why}");
                    if why == "locked" {
                        locked_popup(world);
                    }
                }
                EditorAction::Place => world.resource_mut::<Session>().held = None,
                EditorAction::Delete => {
                    if let Some(id) = held {
                        remove_object(world, id);
                    }
                    world.resource_mut::<Session>().held = None;
                }
                EditorAction::Mode(mode) => world.resource_mut::<Session>().posted.push(mode),
            }
        }
    }
    let up = raw.buttons & 0x0001 != 0;
    let down = raw.buttons & 0x0002 != 0;
    let cube = |v: f32| v * v * v;
    let mut session = world.resource_mut::<Session>();
    session.camera[0] -= raw.right[0] * CAMERA_YAW_SPEED;
    let yaw = session.camera[0];
    let forward = [yaw.sin(), yaw.cos()];
    let browsing = session.editor.state == EditorState::Catalog;
    let Some(cursor) = session.cursor.as_mut() else { return };
    // NOT RETAIL YET: the cursor holds still while the catalog has focus (whether retail's editor update keeps moving it
    // under the catalog is not checked); here the D-pad and stick drive the lists.
    if !browsing {
        cursor.update([cube(raw.left[0]), cube(raw.left[1])], f32::from(up) - f32::from(down), forward, 1.0, &tuning);
    }
    let target = cursor.position;
    let [_, pitch, distance] = session.camera;
    let held = session.held;
    let eye = Vec3::new(
        target[0] - forward[0] * distance * pitch.cos(),
        target[1] + distance * pitch.sin(),
        target[2] - forward[1] * distance * pitch.cos(),
    );
    if let Some(id) = held {
        let (s, c) = yaw.sin_cos();
        let basis = skate_core::math::Basis3 { columns: [[c, 0., -s], [0., 1., 0.], [s, 0., c]] };
        let origin = skate_core::math::Vector3::new(target[0], target[1], target[2]);
        if let Some(mut physics) = world.get_resource_mut::<crate::physics::GamePhysics>() {
            physics.place_prop(id, origin, basis);
        }
    }
    let camera = world.query_filtered::<Entity, With<crate::camera::GameplayCamera>>().iter(world).next();
    if let Some(mut t) = camera.and_then(|c| world.get_mut::<Transform>(c)) {
        *t = Transform::from_translation(eye).looking_at(Vec3::from_array(target), Vec3::Y);
    }
    let view = view(world);
    world.resource_mut::<Session>().view = view;
}

/// The catalog as the FE 53 movie reads it (SkatePark natives, research b1176).
fn view(world: &World) -> crate::object_dropper_host::DropperView {
    use crate::object_dropper_host::{category_id, item_id, DropperView};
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
    DropperView {
        tabs: tabs.iter().map(|c| category_id(c.name.as_deref())).collect(),
        subs: subs
            .iter()
            .map(|s| (category_id(s.name.as_deref()), catalog.listed(&s.key, editor.size).into_iter().filter(|i| unlocked(i)).count()))
            .collect(),
        items: items.iter().map(|i| item_id(&i.name)).collect(),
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
    }
}

/// The catalog shape plus retail's A-on-item gate (825CAC18, b1174): an item with an unlock name needs UnlockMgr
/// kind 7 (career unlocks; no career loaded counts as unlocked), then the budget must take one more object.
fn shape(world: &World) -> Shape {
    let Some(catalog) = world.get_resource::<Catalog>() else { return Shape::default() };
    let editor = &world.resource::<Session>().editor;
    let mut shape = catalog.shape(editor);
    if let Some(item) = catalog.selected(editor) {
        let unlocks = world.get_resource::<crate::career::CareerState>().map(|c| &c.career.unlocks);
        let locked = item.unlock.as_deref().is_some_and(|name| {
            unlocks.is_some_and(|u| !u.is_unlocked(skate_core::career::unlocks::kind::SKATEPARK_SET, name))
        });
        let placed = world.get_resource::<Dropped>().map_or(0, |d| d.objects.len());
        shape.refused = if catalog.missing.contains(&item.piece) {
            // Retail builds these with another creator (IsItemMissing 82882378, b1175; not checked what it shows).
            Some("no model")
        } else if locked {
            Some("locked")
        } else if !world.get_resource::<Tuning>().cloned().unwrap_or_default().fits(placed, 1) {
            Some("too many objects")
        } else {
            None
        };
    }
    shape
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
    let Some(mut popups) = world.get_resource_mut::<crate::popup_host::PopupMods>() else { return };
    if !popups.stage_ready {
        return;
    }
    popups.engine_requests.push(request);
    world.resource_mut::<Session>().popup = true;
}

/// Spawn the catalog item in hand at the cursor and hold it (retail: the held object is the real object, moved with
/// the cursor, b1172).
fn pick_up(world: &mut World) {
    let (name, position, yaw) = {
        let session = world.resource::<Session>();
        let Some(item) = world.get_resource::<Catalog>().and_then(|c| c.selected(&session.editor)) else { return };
        let Some(cursor) = session.cursor.as_ref() else { return };
        (item.name.clone(), cursor.position, session.camera[0])
    };
    match drop_object(world, &name, position, yaw) {
        Ok(id) => world.resource_mut::<Session>().held = Some(id),
        Err(error) => warn!("SKATE_DROPPER: {error}"),
    }
}

/// Retail close (825CB440 / FE 53 slot 6 825C8278): the skater comes back at the cursor, facing the camera.
fn close(world: &mut World) {
    let (target, yaw, held) = {
        let mut session = world.resource_mut::<Session>();
        session.open = false;
        session.popup = false;
        let target = session.cursor.take().map(|c| c.position);
        (target, session.camera[0], session.held.take())
    };
    if let Some(id) = held {
        remove_object(world, id);
    }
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
        if let Some(mut marker) = world.get_resource_mut::<crate::session_marker::SessionMarker>() {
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
    let placed = world.get_resource::<Dropped>().map_or(0, |d| d.objects.len());
    if !world.get_resource::<Tuning>().cloned().unwrap_or_default().fits(placed, 1) {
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
    let mut physics = world.get_resource_mut::<crate::physics::GamePhysics>().ok_or("place: no physics")?;
    let (mut spec, surface) = physics.dropper_spec(name).ok_or_else(|| format!("place: unknown prop {name}"))?;
    spec.origin = origin;
    spec.basis = basis;
    let id = physics.spawn_runtime_prop(&spec, surface).ok_or("place: no body")?;
    Ok((id, clone_template(world, name, id)))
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

/// Remove dropped object `id`; false for anything not dropped.
pub(crate) fn remove_object(world: &mut World, id: u32) -> bool {
    let Some(at) = world.get_resource::<Dropped>().and_then(|d| d.objects.iter().position(|o| o.0 == id)) else { return false };
    let (_, _, entity) = world.resource_mut::<Dropped>().objects.remove(at);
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

    fn category(key: &str, parent: Option<&str>, top: bool, comp: Option<&str>, order: i32) -> Category {
        Category { key: key.into(), parent: parent.map(Into::into), name: Some(key.into()), icon: None, top_level: top,
            comp: comp.map(Into::into), order: Some(order) }
    }

    fn item(name: &str, comp: &str) -> Item {
        Item { piece: "0".into(), name: name.into(), comp: comp.into(), arena: "0".into(), fps_cost: None, unlock: None, size: None }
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
            locks: LockRules::default(),
        };
        assert_eq!(catalog.tabs().iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), ["terrain1", "dmo1"]);
        assert_eq!(catalog.sub_categories("dmo1").iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), ["dmo_barriers", "dmo_bins"]);
        assert_eq!(catalog.items_in("dmo_bins").iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["bg_DMO_GLBL_DumpsterMedium"]);
        assert!(catalog.items_in("plaza").is_empty(), "terrain items are not exported yet");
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
        let shape = Shape { tabs: 3, subs: 4, items: 5, refused: None, sized: false };
        let mut editor = Editor::default();
        assert_eq!(editor.handle(X, false, shape), [Mode(1)]);
        assert_eq!(editor.state, EditorState::Catalog);
        assert_eq!(editor.handle(A, false, shape), [Mode(29)]);
        assert!(editor.in_items);
        assert_eq!(editor.handle(A, false, shape), [Pick, Mode(2)]);
        assert_eq!(editor.handle(RbDown, true, shape), [Mode(13)]);
        assert!(editor.lock_axis);
        assert!(editor.handle(RbUp, true, shape).is_empty());
        assert!(!editor.lock_axis);
        assert_eq!(editor.handle(B, true, shape), [Place, Mode(19)]);
        assert_eq!(editor.state, EditorState::FreeCam);
        assert_eq!(editor.handle(B, false, shape), [Leave]);
    }

    /// b1174 (825CAC18): tabs wrap and refocus the sub-category list, Up / Down step the focused list, B backs out a
    /// level, X only re-sizes in the item list, single-entry lists do not step.
    #[test]
    fn the_catalog_follows_the_retail_handler() {
        use EditorAction::*;
        use EditorEvent::*;
        let shape = Shape { tabs: 3, subs: 4, items: 5, refused: None, sized: true };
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
        let single = Shape { tabs: 1, subs: 1, items: 1, refused: None, sized: false };
        let mut editor = Editor { state: EditorState::Catalog, ..Editor::default() };
        assert!(editor.handle(RtDown, false, single).is_empty());
        assert!(editor.handle(Down, false, single).is_empty());
        let empty = Shape { tabs: 1, subs: 1, items: 0, refused: None, sized: false };
        editor.handle(A, false, empty);
        assert!(editor.handle(A, false, empty).is_empty());
        assert_eq!(editor.state, EditorState::Catalog);
        let locked = Shape { tabs: 1, subs: 1, items: 1, refused: Some("locked"), sized: false };
        assert_eq!(editor.handle(A, false, locked), [Refused("locked")]);
        assert_eq!(editor.state, EditorState::Catalog);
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
        cursor.update([0.0, 1.0], 0.0, [0.0, 1.0], 1.0, &tuning);
        assert!((cursor.position[2] - 0.35).abs() < 1e-6 && cursor.position[0].abs() < 1e-6);
        cursor.update([1.0, 0.0], 0.0, [0.0, 1.0], 1.0, &tuning);
        assert!((cursor.position[0] + 0.35).abs() < 1e-6, "side axis is up x forward");
        for _ in 0..200 {
            cursor.update([0.0, 1.0], 1.0, [0.0, 1.0], 1.0, &tuning);
        }
        let flat = (cursor.position[0].powi(2) + cursor.position[2].powi(2)).sqrt();
        assert!((flat - 9.0).abs() < 1e-4);
        assert!((cursor.position[1] - 17.0).abs() < 1e-4);
        assert!((cursor.ramp - 3.0).abs() < 1e-6);
        cursor.update([0.0, 0.0], 0.0, [0.0, 1.0], 1.0, &tuning);
        assert!((cursor.ramp - 0.3).abs() < 1e-6);
        let mut free = Cursor::new([0.0, 10.0, 0.0], None, &tuning);
        for _ in 0..100 {
            free.update([0.0, 1.0], 0.0, [0.0, 1.0], 1.0, &tuning);
        }
        assert!(free.position[2] > 30.0, "no anchor, no clamp (open-world dropper)");
    }

    #[test]
    fn the_catalog_tuning_overrides_the_defaults() {
        let catalog: Catalog = serde_json::from_str(r#"{"categories": [], "items": [], "tuning": {"radius": 12.0}}"#).unwrap();
        let tuning = Tuning::from_catalog(&catalog);
        assert_eq!(tuning.radius, 12.0);
        assert_eq!(tuning.height, 7.0);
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
        let nav = RawInput { buttons: 0x0020 | 0x0002, triggers: [0.9, 0.0], left: [0.0, 0.8], ..Default::default() };
        assert_eq!(pad_events(&idle, &nav), [Back, Up, Down, LtDown]);
        assert!(pad_events(&nav, &nav).is_empty());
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
}
