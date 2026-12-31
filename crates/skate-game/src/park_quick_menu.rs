//! The Object Dropper's quick menu (FE 54 ObjectQuickMenu): options, clipboard, undo / redo and its natives.
//! docs/hails-additions/31-retail-menus.md#object-dropper-quick-menu
use crate::apt_vm::{to_integer, Value, Vm};
use crate::object_dropper::{park_edit::Looks, EditorEvent, QUICK_MENU_MODES};
use serde::{Deserialize, Serialize};
use skate_core::fe_popup::PopupRequest;
use std::sync::Arc;

/// Rows of the main page, in the movie's order (also the modes `Enable*` 0..7).
pub(crate) const COLOR: usize = 0;
pub(crate) const BRAND: usize = 1;
pub(crate) const STYLE: usize = 2;
pub(crate) const OPTIONS: usize = 3;
pub(crate) const COPY: usize = 4;
pub(crate) const PASTE: usize = 5;
pub(crate) const UNDO: usize = 6;
pub(crate) const REDO: usize = 7;
pub(crate) const ROWS: usize = 8;

/// Option rows in the C++ handler's order (825CE7E0) with the modes 825CE718 posts for them.
const OPTION_ROWS: [&str; 5] = ["EnableSnap", "EnableInvertYAxis", "EnableInvertXAxis", "EnableCursor", "EnableCollision"];
const CURSOR_ROW: usize = 3;

/// Up / Down step a color grid row (825CEAF8).
const COLOR_COLUMNS: usize = 8;
/// 825CF010 caps the palette.
const MAX_COLORS: usize = 64;

/// 825B5BE8's seven brands.
const BRANDS: [&str; 7] = [
    "ID_SKATEPARK_BRAND_OFF", "ID_SKATEPARK_BRAND_LOCAL", "ID_SKATEPARK_BRAND_ONLINE", "ID_SKATEPARK_BRAND_USERCREATED1",
    "ID_SKATEPARK_BRAND_USERCREATED2", "ID_SKATEPARK_BRAND_USERCREATED3", "ID_SKATEPARK_BRAND_USERCREATED4",
];

/// Callback id of the two "apply to all" questions.
pub(crate) const APPLY_ALL_POPUP: &str = "engine:dropper.apply_all";
/// Callback id of the popup for a paste over the budget.
pub(crate) const PASTE_FULL_POPUP: &str = "engine:dropper.paste_full";

pub(crate) fn mode(name: &str) -> u8 {
    QUICK_MENU_MODES.iter().position(|m| *m == name).expect("known quick menu mode") as u8
}

/// The editor options (E+17AC flags, E+17B0 speed; defaults 8288B2E8).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Options {
    /// Both act on skate.Park pieces only (doc 31). Collision off lets pieces cut into each other (`park_placement`).
    pub snap: bool,
    pub collision: bool,
    pub invert_x: bool,
    pub invert_y: bool,
    pub cursor_speed: f32,
}

impl Default for Options {
    fn default() -> Self {
        Self { snap: true, collision: true, invert_x: false, invert_y: false, cursor_speed: 1.0 }
    }
}

/// Cursor speed range and step, and the history cap; `object_dropper::Tuning` carries them so a mod can change them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Limits {
    pub speed_min: f32,
    pub speed_max: f32,
    pub speed_step: f32,
    pub history: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self { speed_min: 0.5, speed_max: 1.5, speed_step: 0.1, history: 6 }
    }
}

impl Options {
    pub(crate) fn step_speed(&mut self, up: bool, limits: &Limits) {
        let step = if up { limits.speed_step } else { -limits.speed_step };
        self.cursor_speed = (self.cursor_speed + step).min(limits.speed_max).max(limits.speed_min);
    }

    /// GetCurrentCursorSpeed 825B5730: the slider's lit bars, 0..10. Retail's low end is 0.4999 (822F94C0), a hair under
    /// the slowest speed, so rounding never costs a bar.
    pub(crate) fn speed_bars(&self, limits: &Limits) -> i32 {
        (((self.cursor_speed - limits.speed_min + 0.0001) * 10.0) as i32).clamp(0, 10)
    }
}

/// One placed object of a layout or the clipboard. `id` is the body id while it lives.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Placed {
    pub id: u32,
    pub name: String,
    pub position: [f32; 3],
    pub basis: [[f32; 3]; 3],
    /// Set on a terrain piece, whose name is its recipe id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tint: Option<[f32; 3]>,
}

/// What one undo step brings back: the dropped objects and the park pieces that differ from the loaded layout.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Layout {
    pub objects: Vec<Placed>,
    #[serde(default)]
    pub pieces: Looks,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Entry<T> {
    sequence: u64,
    state: T,
}

/// Undo / redo (82516E18..82517528): snapshots from before each change, oldest dropped at the cap, and a new change
/// after an undo drops the redo branch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct History<T> {
    entries: Vec<Entry<T>>,
    cursor: usize,
    sequence: u64,
}

impl<T> Default for History<T> {
    fn default() -> Self {
        Self { entries: Vec::new(), cursor: 0, sequence: 0 }
    }
}

impl<T: Clone> History<T> {
    fn append(&mut self, state: T, cap: usize) {
        while self.entries.len() >= cap.max(1) {
            self.entries.remove(0);
        }
        self.entries.push(Entry { sequence: self.sequence, state });
        self.sequence += 1;
        self.cursor = self.entries.len();
    }

    /// 82516F10, called before a change with the state as it is.
    pub(crate) fn push(&mut self, state: T, cap: usize) {
        if self.cursor == self.entries.len() {
            self.append(state, cap);
        } else {
            // After an undo the entry at the cursor already is the current state.
            self.entries.truncate(self.cursor + 1);
            self.cursor = self.entries.len();
        }
    }

    /// 82517190: the change was canceled.
    pub(crate) fn pop_last(&mut self) {
        self.entries.pop();
        self.cursor = self.cursor.min(self.entries.len());
    }

    pub(crate) fn can_undo(&self) -> bool {
        (1..=self.entries.len()).contains(&self.cursor)
    }

    pub(crate) fn can_redo(&self) -> bool {
        self.cursor + 1 < self.entries.len()
    }

    /// 82517260: the state to restore. `held`: an object was in hand, so `current` is not kept for redo.
    pub(crate) fn undo(&mut self, current: T, held: bool, cap: usize) -> Option<T> {
        if !self.can_undo() {
            return None;
        }
        let target = self.entries[self.cursor - 1].sequence;
        if !held && self.cursor == self.entries.len() {
            self.append(current, cap);
        }
        self.cursor = self.entries.iter().position(|e| e.sequence == target)?;
        Some(self.entries[self.cursor].state.clone())
    }

    /// 82517528.
    pub(crate) fn redo(&mut self) -> Option<T> {
        if !self.can_redo() {
            return None;
        }
        self.cursor += 1;
        Some(self.entries[self.cursor].state.clone())
    }

    pub(crate) fn states_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.entries.iter_mut().map(|e| &mut e.state)
    }
}

const STYLE_CLASS: &str = "Hash_ECF326130BF4B510";
const STYLE_NAME: &str = "Hash_551FA5F0841F22A9";
const STYLE_FILTER: &str = "Hash_E110094B3121CE36";
const COLOR_CLASS: &str = "Hash_216767BBB9EF6CB5";
const COLOR_KEY: &str = "Hash_7628C35B98754D68";
const COLOR_ARRAY: &str = "Hash_FD2B311040A28477";

/// The style and color lists of the player's setup (skater-collections.json).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Lists {
    /// Style display names; rows without a filter text are not listed.
    pub styles: Vec<String>,
    /// The name suffix of each style, in the same order.
    pub filters: Vec<String>,
    /// 0..255 each, truncated like 825A61A0.
    pub colors: Vec<[u8; 3]>,
    /// The same colors as a piece's tint takes them.
    pub tints: Vec<[f32; 3]>,
}

impl Lists {
    pub(crate) fn from_collections(data: &skate_data::collections::Collections) -> Self {
        use skate_data::attrib_hash::numeric_name;
        let class = numeric_name(STYLE_CLASS);
        let field = |row: &skate_data::collections::Collection, name: &str| {
            let id = numeric_name(name);
            row.fields.iter().find(|(k, _)| numeric_name(k) == id).map(|(_, f)| f.data.clone()).unwrap_or_default()
        };
        let (filters, styles) = data
            .entries()
            .iter()
            .filter(|r| numeric_name(&r.class_name) == class && r.key != "default" && !field(r, STYLE_FILTER).is_empty())
            .map(|r| (field(r, STYLE_FILTER), field(r, STYLE_NAME)))
            .unzip();
        let component = |item: &str, i: usize| {
            let word = item.get(i * 8..i * 8 + 8)?;
            Some(f32::from_bits(u32::from_str_radix(word, 16).ok()?))
        };
        let tints: Vec<[f32; 3]> = data
            .field(COLOR_CLASS, COLOR_KEY, COLOR_ARRAY)
            .ok()
            .and_then(|f| f.array.as_ref())
            .map(|a| {
                a.items
                    .iter()
                    .filter_map(|item| Some([component(item, 0)?, component(item, 1)?, component(item, 2)?]))
                    .take(MAX_COLORS)
                    .collect()
            })
            .unwrap_or_default();
        let colors = tints.iter().map(|t| t.map(|v| (v * 255.0) as u8)).collect();
        Self { styles, filters, colors, tints }
    }
}

/// Screen +0x70.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Page {
    #[default]
    Main,
    Options,
    Color,
    Brand,
    Style,
}

/// What the quick menu needs to know about the dropper for one event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Context {
    pub catalog: bool,
    pub holding: bool,
    /// Something is under the view or in the group.
    pub selected: bool,
    /// The clipboard fits the budget (8288EF58).
    pub fits: bool,
    /// 825D0D18 / 825D0BA8: the targeted park piece takes a color / a style. Never for the catalog's loose props.
    pub color_ok: bool,
    pub style_ok: bool,
    /// Rows a tutorial closed (the permission bits of 825D02C0).
    pub closed: [bool; ROWS],
}

/// What the quick menu asks the dropper to do.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Action {
    /// Keep the layout as it is now for undo.
    Push,
    CancelHeld,
    Undo { held: bool },
    Redo,
    Copy,
    Paste,
    /// Paste refused: too many objects (popup 825CFDFC, no sound); the menu stays.
    Full,
    /// 825CEFA8 / 825CFE88: remember the pieces as they are now, and put them back.
    Snapshot,
    Restore,
    /// 825CF1A0 / 825D0B20: the palette color or style row on the targeted piece, or on every placed one.
    Color { index: usize, all: bool },
    Style { index: usize, all: bool },
    Sound(&'static str),
    Popup(PopupRequest),
}

/// The style / brand list reported a row (Game.OnMenuHilight / OnMenuSelect).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Picked {
    Highlight(usize),
    Select,
}

#[derive(Debug, Default)]
pub(crate) struct QuickMenu {
    pub open: bool,
    /// The menu stage can show FE 54; without it Back does nothing.
    pub movie: bool,
    pub page: Page,
    pub row: usize,
    pub option: usize,
    pub options: Options,
    pub clipboard: Vec<Placed>,
    pub history: History<Layout>,
    pub color: usize,
    pub brand: usize,
    pub style: usize,
    /// The page's value when it opened, for B.
    before: usize,
    pub popup: bool,
    pub lists: Arc<Lists>,
    /// Modes waiting for the movie, keys for its style / brand list, and what that list reported back.
    pub posted: Vec<u8>,
    pub keys: Vec<i32>,
    pub picked: Vec<Picked>,
    pub view: QuickView,
}

impl QuickMenu {
    /// Screen 54 opens (825C9F88, 825CDF30): first row, main page.
    pub(crate) fn show(&mut self) {
        (self.open, self.page, self.row, self.option, self.popup) = (true, Page::Main, 0, 0, false);
        self.keys.clear();
        self.picked.clear();
        self.posted.clear();
        self.back_to_main();
    }

    pub(crate) fn hide(&mut self) {
        (self.open, self.popup) = (false, false);
        self.posted.clear();
        self.keys.clear();
        self.picked.clear();
    }

    /// Clears what belongs to one dropper session; options stay.
    pub(crate) fn reset(&mut self) {
        self.hide();
        self.clipboard.clear();
        self.history = History::default();
        (self.color, self.brand, self.style) = (0, 0, 0);
    }

    fn back_to_main(&mut self) {
        self.page = Page::Main;
        self.posted.extend([mode("ActivateQuickMenu"), self.row as u8]);
    }

    /// QuickMenu_IsQuickMenuItemEnabled 825D02C0.
    pub(crate) fn enabled(&self, row: usize, context: &Context) -> bool {
        if context.closed.get(row).copied().unwrap_or(true) {
            return false;
        }
        match row {
            COLOR => !context.catalog || context.color_ok,
            STYLE => !context.catalog || context.style_ok,
            BRAND | OPTIONS => true,
            COPY => !context.catalog && (context.holding || context.selected),
            PASTE => !context.catalog && !context.holding && !self.clipboard.is_empty(),
            UNDO => !context.catalog && self.history.can_undo(),
            REDO => !context.catalog && self.history.can_redo(),
            _ => false,
        }
    }

    pub(crate) fn handle(&mut self, event: EditorEvent, context: &Context, limits: &Limits) -> Vec<Action> {
        if self.popup {
            return Vec::new();
        }
        match self.page {
            Page::Main => self.main(event, context),
            Page::Options => self.option_page(event, limits),
            Page::Color => self.color_page(event, context),
            Page::Brand | Page::Style => self.list_page(event, context),
        }
    }

    /// 825CF360.
    fn main(&mut self, event: EditorEvent, context: &Context) -> Vec<Action> {
        use Action::*;
        match event {
            EditorEvent::Up | EditorEvent::Down => {
                let step = if event == EditorEvent::Down { 1 } else { ROWS - 1 };
                let next = (1..ROWS).map(|i| (self.row + i * step) % ROWS).find(|row| self.enabled(*row, context));
                let Some(row) = next else { return Vec::new() };
                self.row = row;
                self.posted.push(row as u8);
                vec![Sound(if event == EditorEvent::Down { "core_nav_down" } else { "core_nav_up" })]
            }
            EditorEvent::B => {
                self.hide();
                vec![Sound("core_b_button")]
            }
            EditorEvent::A if self.row == PASTE && !context.fits && self.enabled(PASTE, context) => vec![Full],
            EditorEvent::A if self.enabled(self.row, context) => {
                let mut actions = vec![Sound("core_a_button")];
                if self.row <= STYLE {
                    if !context.holding {
                        actions.push(Push);
                    }
                    actions.push(Snapshot);
                }
                match self.row {
                    COLOR => {
                        (self.page, self.before) = (Page::Color, self.color);
                        self.posted.extend([mode("ActivateColorMenu"), mode("RefreshCursor")]);
                    }
                    BRAND => {
                        (self.page, self.before) = (Page::Brand, self.brand);
                        self.posted.push(mode("ActivateBrandingMenu"));
                    }
                    STYLE => {
                        (self.page, self.before) = (Page::Style, self.style);
                        self.posted.push(mode("ActivateStyleMenu"));
                    }
                    OPTIONS => {
                        self.page = Page::Options;
                        self.posted.extend([mode("ActivateOptionsMenu"), mode(OPTION_ROWS[self.option])]);
                    }
                    COPY => {
                        self.hide();
                        actions.push(Copy);
                    }
                    PASTE => {
                        self.hide();
                        actions.push(Paste);
                    }
                    row => {
                        self.hide();
                        if context.holding {
                            actions.push(CancelHeld);
                        }
                        actions.push(if row == UNDO { Undo { held: context.holding } } else { Redo });
                    }
                }
                actions
            }
            _ => Vec::new(),
        }
    }

    /// 825CE7E0: Left and Right both flip a switch and both play the left sound.
    fn option_page(&mut self, event: EditorEvent, limits: &Limits) -> Vec<Action> {
        let count = OPTION_ROWS.len();
        let sound = match event {
            EditorEvent::Up | EditorEvent::Down => {
                let down = event == EditorEvent::Down;
                self.option = (self.option + if down { 1 } else { count - 1 }) % count;
                self.posted.push(mode(OPTION_ROWS[self.option]));
                if down { "core_nav_down" } else { "core_nav_up" }
            }
            EditorEvent::Left | EditorEvent::Right => {
                let o = &mut self.options;
                let refresh = match self.option {
                    0 => {
                        o.snap = !o.snap;
                        "RefreshSnap"
                    }
                    1 => {
                        o.invert_y = !o.invert_y;
                        "RefreshInvertYAxis"
                    }
                    2 => {
                        o.invert_x = !o.invert_x;
                        "RefreshInvertXAxis"
                    }
                    CURSOR_ROW => {
                        o.step_speed(event == EditorEvent::Right, limits);
                        "RefreshCursorSpeed"
                    }
                    _ => {
                        o.collision = !o.collision;
                        "RefreshCollision"
                    }
                };
                self.posted.push(mode(refresh));
                "core_nav_left"
            }
            EditorEvent::B => {
                self.back_to_main();
                "core_b_button"
            }
            _ => return Vec::new(),
        };
        vec![Action::Sound(sound)]
    }

    /// 825CEAF8.
    fn color_page(&mut self, event: EditorEvent, context: &Context) -> Vec<Action> {
        let count = self.lists.colors.len();
        let mut actions = Vec::new();
        let mut step = |by: isize| {
            if count > by.unsigned_abs() {
                self.color = (self.color as isize + by).rem_euclid(count as isize) as usize;
                actions.push(Action::Color { index: self.color, all: false });
            }
            self.posted.push(mode("RefreshCursor"));
        };
        let sound = match event {
            EditorEvent::Left => {
                step(-1);
                "core_nav_left"
            }
            EditorEvent::Right => {
                step(1);
                "core_nav_right"
            }
            EditorEvent::Up => {
                step(-(COLOR_COLUMNS as isize));
                "core_nav_up"
            }
            EditorEvent::Down => {
                step(COLOR_COLUMNS as isize);
                "core_nav_down"
            }
            EditorEvent::A if context.color_ok => {
                actions.push(Action::Snapshot);
                self.back_to_main();
                "core_a_button"
            }
            EditorEvent::X => {
                // The snapshot comes first (825CEAF8), so No also goes back to the color previewed before X.
                return vec![Action::Sound("core_x_button"), Action::Snapshot, Action::Color { index: self.color, all: true },
                    self.apply_all("ID_SKATEPARK_APPLY_ALL_COLOUR")];
            }
            EditorEvent::B => return self.cancel(context),
            _ => return Vec::new(),
        };
        actions.push(Action::Sound(sound));
        actions
    }

    /// 825CFEE8 modes 3 and 4: Up / Down (and the style page's A) belong to the movie's own list.
    fn list_page(&mut self, event: EditorEvent, context: &Context) -> Vec<Action> {
        match (self.page, event) {
            (_, EditorEvent::Up) => self.keys.push(12),
            (_, EditorEvent::Down) => self.keys.push(13),
            (Page::Brand, EditorEvent::A) => {
                self.back_to_main();
                return vec![Action::Sound("core_a_button")];
            }
            (Page::Style, EditorEvent::A) => self.keys.push(2),
            (Page::Style, EditorEvent::X) => {
                return vec![Action::Style { index: self.style, all: true }, self.apply_all("ID_SKATEPARK_APPLY_ALL_STYLE")];
            }
            (_, EditorEvent::B) => return self.cancel(context),
            _ => {}
        }
        Vec::new()
    }

    /// B on a value page: the history entry goes unless an object is in hand, and the old value and pieces come back.
    fn cancel(&mut self, context: &Context) -> Vec<Action> {
        if !context.holding {
            self.history.pop_last();
        }
        match self.page {
            Page::Color => self.color = self.before,
            Page::Brand => self.brand = self.before,
            Page::Style => self.style = self.before,
            Page::Main | Page::Options => {}
        }
        self.back_to_main();
        vec![Action::Sound("core_b_button"), Action::Restore]
    }

    /// 825D07C0 / 825D0890.
    fn apply_all(&mut self, description: &str) -> Action {
        self.popup = true;
        Action::Popup(PopupRequest {
            title: "ID_COMMON_WARNING".into(),
            description: description.into(),
            options: vec!["ID_COMMON_YES".into(), "ID_COMMON_NO".into()],
            callback: APPLY_ALL_POPUP.into(),
            ..Default::default()
        })
    }

    /// 825D0960 / 825D0A00: Yes keeps the change and returns to the main page, No puts the pieces back and stays.
    pub(crate) fn answer(&mut self, choice: i32) -> Vec<Action> {
        self.popup = false;
        if choice != 0 {
            return vec![Action::Restore];
        }
        if self.open {
            self.back_to_main();
        }
        Vec::new()
    }

    /// The movie list's callbacks (825D0288 highlight, 825D0120 select).
    pub(crate) fn take_picked(&mut self, context: &Context) -> Vec<Action> {
        let mut actions = Vec::new();
        for picked in std::mem::take(&mut self.picked) {
            match (self.page, picked) {
                (Page::Brand, Picked::Highlight(i)) if i < BRANDS.len() => self.brand = i,
                (Page::Style, Picked::Highlight(i)) if i < self.lists.styles.len() && !self.popup => {
                    self.style = i;
                    actions.push(Action::Style { index: i, all: false });
                }
                (Page::Style, Picked::Select) if context.style_ok && !self.popup => {
                    self.back_to_main();
                    actions.push(Action::Sound("core_a_button"));
                }
                _ => {}
            }
        }
        actions
    }

    pub(crate) fn build_view(&self, context: &Context, limits: &Limits) -> QuickView {
        QuickView {
            page: self.page,
            enabled: std::array::from_fn(|row| self.enabled(row, context)),
            options: self.options.clone(),
            speed_bars: self.options.speed_bars(limits),
            color: self.color,
            brand: self.brand,
            style: self.style,
            color_ok: context.color_ok,
            style_ok: context.style_ok,
            lists: self.lists.clone(),
        }
    }
}

/// What the FE 54 movie reads.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct QuickView {
    pub page: Page,
    pub enabled: [bool; ROWS],
    pub options: Options,
    pub speed_bars: i32,
    pub color: usize,
    pub brand: usize,
    pub style: usize,
    pub color_ok: bool,
    pub style_ok: bool,
    pub lists: Arc<Lists>,
}

/// The 22 natives of the quick menu movie and its list's three Game callbacks; None for anything else.
pub(crate) fn native(vm: &mut Vm, view: &QuickView, picked: &mut Vec<Picked>, object: &str, method: &str, args: &[Value]) -> Result<Option<Value>, String> {
    let index = |i: usize| args.get(i).and_then(|v| usize::try_from(i64::from(to_integer(v))).ok());
    let number = |n: usize| Value::Number(n as f64);
    Ok(Some(match (object, method) {
        ("SkatePark", "QuickMenu_IsQuickMenuItemEnabled") => Value::Bool(index(0).is_some_and(|i| view.enabled.get(i) == Some(&true))),
        ("SkatePark", "QuickMenu_IsOptionItemEnabled" | "IsCollisionUnlocked") => Value::Bool(true),
        ("SkatePark", "GetCurrentSnapState") => Value::Bool(view.options.snap),
        ("SkatePark", "GetCurrentCollisionState") => Value::Bool(view.options.collision),
        ("SkatePark", "GetCurrentInvertXAxisState") => Value::Bool(view.options.invert_x),
        ("SkatePark", "GetCurrentInvertYAxisState") => Value::Bool(view.options.invert_y),
        ("SkatePark", "GetCurrentCursorSpeed") => Value::Number(f64::from(view.speed_bars)),
        // The permission bits are clear in the open-world dropper.
        ("SkatePark", "IsPropertiesMenuBackButtonAllowed" | "IsPropertiesMenuAcceptButtonAllowed" | "IsColorChangeApplyAllAllowed"
            | "IsColorChangeBackAllowed") => Value::Bool(true),
        ("SkatePark", "IsColorChangeApplyAllowed") => Value::Bool(view.color_ok),
        ("SkatePark", "IsStyleChangeAllowed") => Value::Bool(view.style_ok),
        ("SkatePark", "GetNumVisualTypes") => number(view.lists.styles.len()),
        ("SkatePark", "GetVisualTypeName") => Value::Text(index(0).and_then(|i| view.lists.styles.get(i)).map_or_else(
            || "ID_STRING_MISSING".into(),
            |name| format!("ID_SKATEPARK_VISUALTYPE_{}", name.to_ascii_uppercase()),
        )),
        ("SkatePark", "GetCurrentVisualTypeIndex") => number(view.style),
        ("SkatePark", "GetNumBrands") => number(BRANDS.len()),
        ("SkatePark", "GetBrandName") => Value::Text(index(0).and_then(|i| BRANDS.get(i)).map_or("ID_STRING_MISSING", |b| *b).into()),
        ("SkatePark", "GetCurrentBrand") => number(view.brand),
        ("Game", "ColourPicker_GetColours") => {
            let flat = view.lists.colors.iter().flatten().map(|c| Value::Number(f64::from(*c))).collect();
            Value::Object(vm.array(flat)?)
        }
        ("Game", "ColourPicker_GetColourIndex") => number(view.color),
        // 825D01C8: brands 2..6 need a signed-in user.
        ("Game", "OnMenuGetItemEnabled") => Value::Bool(view.page != Page::Brand || !index(1).is_some_and(|i| (2..=6).contains(&i))),
        ("Game", "OnMenuHilight") => {
            picked.extend(index(1).map(Picked::Highlight));
            Value::Undefined
        }
        ("Game", "OnMenuSelect") => {
            picked.push(Picked::Select);
            Value::Undefined
        }
        _ => return Ok(None),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use EditorEvent as E;

    const FREE: Context = Context { catalog: false, holding: false, selected: false, fits: true, color_ok: false, style_ok: false, closed: [false; ROWS] };

    fn placed(id: u32) -> Placed {
        Placed { id, name: "a".into(), position: [0.0; 3], basis: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], tint: None }
    }

    fn opened() -> QuickMenu {
        let lists = Lists { styles: vec!["university".into(), "plaza".into()], colors: vec![[1, 2, 3]; 20], ..Default::default() };
        let mut menu = QuickMenu { lists: Arc::new(lists), ..Default::default() };
        menu.show();
        menu.posted.clear();
        menu
    }

    #[test]
    fn the_history_keeps_six_entries_and_five_undo_steps() {
        let mut h = History::default();
        for state in 0..10 {
            h.push(state, 6);
        }
        // State 10 is current; 4..9 are kept, and keeping 10 for redo drops 4.
        let undone: Vec<i32> = std::iter::from_fn(|| h.undo(10, false, 6)).collect();
        assert_eq!(undone, [9, 8, 7, 6, 5]);
        let redone: Vec<i32> = std::iter::from_fn(|| h.redo()).collect();
        assert_eq!(redone, [6, 7, 8, 9, 10]);
    }

    #[test]
    fn a_change_after_an_undo_drops_the_redo_branch() {
        let mut h = History::default();
        h.push(0, 6);
        h.push(1, 6);
        assert_eq!(h.undo(2, false, 6), Some(1));
        assert!(h.can_redo());
        h.push(1, 6);
        assert!(!h.can_redo());
        assert_eq!(h.undo(3, false, 6), Some(1));
        assert_eq!(h.undo(1, false, 6), Some(0));
        assert_eq!(h.undo(0, false, 6), None);
    }

    #[test]
    fn a_canceled_change_and_a_held_undo_leave_no_redo() {
        let mut h = History::default();
        h.push(0, 6);
        h.pop_last();
        assert!(!h.can_undo());
        h.push(0, 6);
        assert_eq!(h.undo(1, true, 6), Some(0));
        assert!(!h.can_redo());
    }

    #[test]
    fn the_cursor_speed_steps_inside_its_range() {
        let (mut o, limits) = (Options::default(), Limits::default());
        assert_eq!(o.speed_bars(&limits), 5);
        for _ in 0..20 {
            o.step_speed(true, &limits);
        }
        assert_eq!((o.cursor_speed, o.speed_bars(&limits)), (1.5, 10));
        for _ in 0..20 {
            o.step_speed(false, &limits);
        }
        assert_eq!((o.cursor_speed, o.speed_bars(&limits)), (0.5, 0));
    }

    #[test]
    fn editor_state_survives_serialization() {
        let mut h = History::default();
        h.push(vec![placed(3)], 6);
        let back: History<Vec<Placed>> = serde_json::from_str(&serde_json::to_string(&h).unwrap()).unwrap();
        assert_eq!(back, h);
        let old: Layout = serde_json::from_str(r#"{"objects": []}"#).unwrap();
        assert_eq!(old, Layout::default());
        let partial: Options = serde_json::from_str(r#"{"invert_x": true}"#).unwrap();
        assert_eq!(partial, Options { invert_x: true, ..Options::default() });
    }

    #[test]
    fn the_main_page_skips_disabled_rows_and_wraps() {
        let mut menu = opened();
        assert_eq!(menu.handle(E::Up, &FREE, &Limits::default()), [Action::Sound("core_nav_up")]);
        assert_eq!((menu.row, menu.posted.as_slice()), (OPTIONS, [3].as_slice()), "copy..redo have nothing to act on");
        menu.handle(E::Down, &FREE, &Limits::default());
        assert_eq!(menu.row, COLOR);
        let catalog = Context { catalog: true, ..FREE };
        assert!(!menu.enabled(COLOR, &catalog) && !menu.enabled(STYLE, &catalog) && menu.enabled(BRAND, &catalog));
        assert_eq!(menu.handle(E::B, &FREE, &Limits::default()), [Action::Sound("core_b_button")]);
        assert!(!menu.open);
    }

    #[test]
    fn copy_paste_undo_and_redo_close_the_menu() {
        let mut menu = opened();
        let holding = Context { holding: true, ..FREE };
        menu.row = COPY;
        assert_eq!(menu.handle(E::A, &holding, &Limits::default()), [Action::Sound("core_a_button"), Action::Copy]);
        assert!(!menu.open);
        menu.clipboard = vec![placed(1)];
        menu.show();
        menu.row = PASTE;
        let full = Context { fits: false, ..FREE };
        assert_eq!(menu.handle(E::A, &full, &Limits::default()), [Action::Full], "825CFDFC plays no sound");
        assert!(menu.open);
        menu.popup = true;
        assert!(menu.handle(E::A, &full, &Limits::default()).is_empty());
        menu.popup = false;
        assert_eq!(menu.handle(E::A, &FREE, &Limits::default())[1], Action::Paste);
        menu.history.push(Layout::default(), 6);
        menu.show();
        menu.row = UNDO;
        assert_eq!(menu.handle(E::A, &holding, &Limits::default())[1..], [Action::CancelHeld, Action::Undo { held: true }]);
    }

    #[test]
    fn the_options_page_follows_the_native_row_order() {
        let (mut menu, limits) = (opened(), Limits::default());
        menu.row = OPTIONS;
        menu.handle(E::A, &FREE, &limits);
        assert_eq!(menu.posted, [mode("ActivateOptionsMenu"), mode("EnableSnap")]);
        menu.handle(E::Left, &FREE, &limits);
        menu.handle(E::Down, &FREE, &limits);
        menu.handle(E::Right, &FREE, &limits);
        assert!(!menu.options.snap && menu.options.invert_y && !menu.options.invert_x);
        menu.handle(E::Up, &FREE, &limits);
        menu.handle(E::Up, &FREE, &limits);
        assert_eq!(menu.posted.last(), Some(&mode("EnableCollision")));
        menu.posted.clear();
        menu.handle(E::B, &FREE, &limits);
        assert_eq!(menu.posted, [mode("ActivateQuickMenu"), OPTIONS as u8]);
    }

    #[test]
    fn the_color_grid_wraps_and_b_restores() {
        let (mut menu, limits) = (opened(), Limits::default());
        assert_eq!(menu.handle(E::A, &FREE, &limits), [Action::Sound("core_a_button"), Action::Push, Action::Snapshot]);
        menu.history.push(Layout::default(), 6);
        assert_eq!(menu.handle(E::Left, &FREE, &limits), [Action::Color { index: 19, all: false }, Action::Sound("core_nav_left")]);
        assert_eq!(menu.color, 19);
        menu.handle(E::Down, &FREE, &limits);
        assert_eq!(menu.color, 7);
        assert!(menu.handle(E::A, &FREE, &limits).is_empty(), "a loose prop takes no color");
        let actions = menu.handle(E::X, &FREE, &limits);
        assert_eq!(actions[1..3], [Action::Snapshot, Action::Color { index: 7, all: true }]);
        assert!(matches!(&actions[3], Action::Popup(p) if p.description == "ID_SKATEPARK_APPLY_ALL_COLOUR"));
        assert!(menu.handle(E::B, &FREE, &limits).is_empty(), "the popup has the pad");
        assert_eq!(menu.answer(1), [Action::Restore]);
        assert_eq!(menu.page, Page::Color);
        assert_eq!(menu.handle(E::B, &FREE, &limits), [Action::Sound("core_b_button"), Action::Restore]);
        assert_eq!((menu.color, menu.page), (0, Page::Main));
        assert!(!menu.history.can_undo());
    }

    #[test]
    fn a_color_is_kept_by_a_and_by_yes() {
        let (mut menu, limits) = (opened(), Limits::default());
        let piece = Context { color_ok: true, ..FREE };
        menu.handle(E::A, &piece, &limits);
        menu.handle(E::Right, &piece, &limits);
        assert_eq!(menu.handle(E::A, &piece, &limits), [Action::Snapshot, Action::Sound("core_a_button")]);
        assert_eq!((menu.color, menu.page), (1, Page::Main));
        menu.handle(E::A, &piece, &limits);
        menu.handle(E::X, &piece, &limits);
        assert!(menu.answer(0).is_empty());
        assert_eq!(menu.page, Page::Main);
    }

    #[test]
    fn a_style_previews_from_the_list_and_b_or_no_restores() {
        let (mut menu, limits) = (opened(), Limits::default());
        let piece = Context { style_ok: true, ..FREE };
        menu.row = STYLE;
        assert_eq!(menu.handle(E::A, &piece, &limits)[1..], [Action::Push, Action::Snapshot]);
        menu.picked.push(Picked::Highlight(1));
        assert_eq!(menu.take_picked(&piece), [Action::Style { index: 1, all: false }]);
        menu.picked.push(Picked::Select);
        assert!(menu.take_picked(&FREE).is_empty(), "the target takes no style");
        let actions = menu.handle(E::X, &piece, &limits);
        assert_eq!(actions[0], Action::Style { index: 1, all: true });
        assert!(matches!(&actions[1], Action::Popup(p) if p.description == "ID_SKATEPARK_APPLY_ALL_STYLE"));
        menu.picked.push(Picked::Highlight(0));
        assert!(menu.take_picked(&piece).is_empty(), "the popup has the pad");
        assert_eq!(menu.answer(1), [Action::Restore]);
        assert_eq!(menu.handle(E::B, &piece, &limits), [Action::Sound("core_b_button"), Action::Restore]);
        assert_eq!((menu.style, menu.page), (0, Page::Main));
        menu.handle(E::A, &piece, &limits);
        menu.picked.extend([Picked::Highlight(1), Picked::Select]);
        assert_eq!(menu.take_picked(&piece), [Action::Style { index: 1, all: false }, Action::Sound("core_a_button")]);
        assert_eq!((menu.style, menu.page), (1, Page::Main));
    }

    #[test]
    fn the_brand_list_runs_in_the_movie() {
        let (mut menu, limits) = (opened(), Limits::default());
        menu.row = BRAND;
        menu.handle(E::A, &FREE, &limits);
        menu.handle(E::Down, &FREE, &limits);
        assert_eq!(menu.keys, [13]);
        menu.picked.push(Picked::Highlight(1));
        menu.take_picked(&FREE);
        assert_eq!(menu.brand, 1);
        menu.handle(E::B, &FREE, &limits);
        assert_eq!(menu.brand, 0);
    }

    #[test]
    fn the_natives_read_the_view() {
        let mut vm = Vm::new();
        let mut menu = opened();
        menu.page = Page::Brand;
        let view = menu.build_view(&FREE, &Limits::default());
        let mut picked = Vec::new();
        let mut call = |object: &str, method: &str, args: &[Value]| native(&mut vm, &view, &mut picked, object, method, args).unwrap();
        let n = |v: f64| Value::Number(v);
        assert_eq!(call("SkatePark", "QuickMenu_IsQuickMenuItemEnabled", &[n(4.0)]), Some(Value::Bool(false)));
        assert_eq!(call("SkatePark", "GetVisualTypeName", &[n(0.0)]), Some(Value::Text("ID_SKATEPARK_VISUALTYPE_UNIVERSITY".into())));
        assert_eq!(call("SkatePark", "GetBrandName", &[n(7.0)]), Some(Value::Text("ID_STRING_MISSING".into())));
        assert_eq!(call("SkatePark", "GetCurrentCursorSpeed", &[]), Some(n(5.0)));
        assert_eq!(call("Game", "OnMenuGetItemEnabled", &[n(0.0), n(3.0)]), Some(Value::Bool(false)));
        assert_eq!(call("Game", "OnMenuGetItemEnabled", &[n(0.0), n(1.0)]), Some(Value::Bool(true)));
        call("Game", "OnMenuHilight", &[n(0.0), n(1.0), Value::Text("x".into())]);
        assert_eq!(call("SkatePark", "GetItems", &[]), None);
        assert_eq!(picked, [Picked::Highlight(1)]);
    }

    #[test]
    fn the_lists_come_from_the_collections() {
        use serde_json::json;
        let row = |class: &str, key: &str, fields: serde_json::Value| {
            json!({ "class": class, "key": key, "parent": "default", "fields": fields, "source": "t", "sha256": "" })
        };
        let text = |s: &str| json!({ "type": "EA::Reflection::Text", "data": s });
        let data: skate_data::collections::Collections = serde_json::from_value(json!({ "version": 1, "collections": [
            row(STYLE_CLASS, "default", json!({ STYLE_NAME: text(""), STYLE_FILTER: text("") })),
            row(STYLE_CLASS, "one", json!({ STYLE_NAME: text("first"), STYLE_FILTER: text("f") })),
            row(STYLE_CLASS, "two", json!({ STYLE_NAME: text("hidden"), STYLE_FILTER: text("") })),
            row(COLOR_CLASS, COLOR_KEY, json!({ COLOR_ARRAY: { "type": "Vector4", "data": "", "array": {
                "items": ["3F8000003F000000000000003F800000"] } } })),
        ] }))
        .unwrap();
        let lists = Lists::from_collections(&data);
        assert_eq!((lists.styles, lists.filters), (vec!["first".to_owned()], vec!["f".to_owned()]));
        assert_eq!(lists.tints, [[1.0, 0.5, 0.0]]);
        assert_eq!(lists.colors, [[255, 127, 0]]);
    }
}
