//! FE 59 CommonBrowser as My Parks: the saved skate.PARKs, load one, delete one. The files are `park_save`'s.
//! docs/hails-additions/39-skatepark-layouts.md#my-parks-fe-59
use crate::apt_vm::{to_integer, Value, Vm};
use crate::park_setup::{Lot, THUMBNAIL_FOLDER};
use bevy::prelude::Resource;
use skate_core::fe_popup::PopupRequest;
use skate_core::menus::{Edit, EntryRef, Handler, Icon, MenuRegistry, Owner, Placement};
use skate_data::attrib_hash::numeric_name;

pub(crate) const MOVIE: &str = "source/screens/browser/browser";
pub(crate) const PATH: &str = "browser/browser.swf";
pub(crate) const TEMPLATE: &str = "CommonBrowser";
/// TU3 FE id 59 (disc index 57).
pub(crate) const SCREEN: &str = "3d5ea5d1255af846";
/// The My Parks row as a registry item, so a mod can disable, replace or hook it.
pub(crate) const ITEM: &str = "MyParks";
/// A tab no mode has: the item is only the sub option row, never a row of its own.
const ITEM_TAB: &str = "park.rows";
/// 8261E4A0: row 1 of the skate.Park item.
const ROW: i32 = 1;

pub(crate) const LOAD_POPUP: &str = "engine:my_parks.load";
pub(crate) const DIRTY_POPUP: &str = "engine:my_parks.dirty";
pub(crate) const DELETE_POPUP: &str = "engine:my_parks.delete";

/// The movie's MAX_THUMBNAILS and THUMBS_PER_ROW.
const PAGE: usize = 8;
/// 82621778: Up and Down go this far.
const VERTICAL_STEP: usize = 4;
/// The memory card asset type of a park's picture.
const PARK_PICTURE: i32 = 10;

const STATE_WAIT: i32 = 0;
const STATE_PARKS_READY: i32 = 4;
const STATE_SETUP_TABS: i32 = 5;
const STATE_SELECTED: i32 = 9;

/// The tab ids of TU3's table 83027AB0.
const TOP_TABS: [&str; 3] = ["ID_COMMON_BROWSER_MY_PARKS", "ID_COMMON_BROWSER_DOWNLOADED", "ID_COMMON_BROWSER_COMMUNITY"];
const SUB_TABS: [&str; 2] = ["ID_COMMON_BROWSER_SAVED_PARKS", "ID_COMMON_BROWSER_SHARED_PARKS"];
/// The tab control's name for "no icon": the tabs show their text.
const SUB_ICONS: [&str; 2] = ["", ""];

const KEY_PREVIOUS: u32 = 3;
const KEYS_TABS: [u32; 4] = [6, 7, 9, 10];
const KEY_UP: u32 = 12;
const KEY_DOWN: u32 = 13;
const KEY_LEFT: u32 = 14;
const KEY_RIGHT: u32 = 15;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Row {
    /// The save's id (`park-3`).
    pub id: String,
    pub name: String,
    /// The world rows its layout loads as; empty when this install has none.
    pub worlds: Vec<String>,
}

/// What the screen needs from `park_save`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Request {
    List,
    Load(String),
    Delete(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Key {
    pub sound: Option<&'static str>,
    /// The movie does not get the key.
    pub consumed: bool,
    pub close: bool,
}

#[derive(Resource, Clone, Debug, Default)]
pub(crate) struct MyParks {
    /// The screen is on top.
    pub open: bool,
    lots: Vec<Lot>,
    rows: Vec<Row>,
    selected: usize,
    /// Screen +126: a pick or a delete is being answered, a second one is not taken.
    busy: bool,
    /// The park the open question is about.
    asked: Option<String>,
    pub request: Option<Request>,
    /// Movie states and sounds for the stage, in order.
    pub states: Vec<i32>,
    pub sounds: Vec<&'static str>,
    /// A park loads: the stage closes this screen and the pause menu.
    pub leave: bool,
    /// Asked for from outside the menu: the stage opens this screen.
    pub wanted: bool,
}

impl MyParks {
    pub(crate) fn start(&mut self, lots: &[Lot]) {
        *self = Self { open: true, lots: lots.to_vec(), ..Default::default() };
    }

    /// 82621598 and 82623BE8: the tabs, then wait for the list.
    pub(crate) fn loaded(&mut self) {
        self.states.push(STATE_SETUP_TABS);
        self.reload();
    }

    fn reload(&mut self) {
        self.states.push(STATE_WAIT);
        self.request = Some(Request::List);
    }

    /// The answer to [`Request::List`].
    pub(crate) fn show(&mut self, rows: Vec<Row>) {
        self.rows = rows;
        self.selected = self.selected.min(self.rows.len().saturating_sub(1));
        self.states.push(STATE_PARKS_READY);
    }

    /// A question is up about `id`.
    pub(crate) fn ask(&mut self, id: String) {
        self.asked = Some(id);
    }

    /// The question's park when the answer was yes. No leaves the list as it is.
    pub(crate) fn answer(&mut self, yes: bool) -> Option<String> {
        let id = self.asked.take().filter(|_| yes);
        self.busy = id.is_some();
        id
    }

    /// Loading or deleting ended without leaving the screen: list what is there now.
    pub(crate) fn resume(&mut self) {
        self.busy = false;
        self.reload();
    }

    /// 82621778. A and Y go to the movie, which calls [`Self::call`] back.
    pub(crate) fn key(&mut self, key: u32) -> Key {
        let sound = match key {
            KEY_PREVIOUS => return Key { sound: Some("core_b_button"), consumed: true, close: true },
            // The other tabs are online content: 82622328 refuses them without a sign-in.
            k if KEYS_TABS.contains(&k) => return Key { consumed: true, ..Default::default() },
            KEY_UP => "core_nav_up",
            KEY_DOWN => "core_nav_down",
            KEY_LEFT => "core_nav_left",
            KEY_RIGHT => "core_nav_right",
            _ => return Key::default(),
        };
        if self.rows.is_empty() {
            return Key { consumed: true, ..Default::default() };
        }
        let step = if matches!(key, KEY_UP | KEY_DOWN) { VERTICAL_STEP } else { 1 };
        // 82621D10 stays put when the step leaves the list, 82621B50 stops on the last park.
        let to = if matches!(key, KEY_UP | KEY_LEFT) { self.selected.checked_sub(step) } else { Some((self.selected + step).min(self.rows.len() - 1)) };
        if let Some(to) = to {
            let turned = to / PAGE != self.selected / PAGE;
            self.selected = to;
            if turned { self.reload() } else { self.states.push(STATE_SELECTED) }
        }
        Key { sound: Some(sound), consumed: true, close: false }
    }

    /// The lot and layout picture of a row.
    fn place(&self, row: &Row) -> Option<(&Lot, &str)> {
        let ours = |world: &str| row.worlds.iter().any(|w| numeric_name(w) == numeric_name(world));
        self.lots.iter().find_map(|lot| lot.layouts.iter().find(|l| ours(&l.world)).map(|l| (lot, l.thumbnail.as_str())))
    }

    /// 825B7AF0 over 82629C80: the 21 values of one thumbnail. A local park fills name, location and DLC; +16 tells the
    /// movie so.
    fn thumb(&self, index: usize) -> Option<Vec<Value>> {
        let row = self.rows.get(index)?;
        let place = self.place(row);
        let text = |t: &str| Value::Text(t.into());
        let zero = || Value::Number(0.0);
        let mut values = vec![text(""), text("0.0"), Value::Text(index.to_string()), Value::Number(3.0), Value::Bool(false), text(""), zero(), text(""), zero()];
        values.push(place.map_or_else(|| text("#-"), |(lot, _)| text(&lot.name)));
        values.extend([text(""), text(""), text(""), text(""), zero(), zero(), Value::Bool(true), zero()]);
        values.extend([text(&row.name), text(""), Value::Bool(place.is_some_and(|(lot, _)| lot.dlc))]);
        Some(values)
    }

    /// `ImageRenderer_MemcardLoad(type, file, slot)` of a park as the arguments of `ImageRenderer_Load`.
    pub(crate) fn picture(&self, object: &str, method: &str, args: &[Value]) -> Option<[Value; 2]> {
        if !self.open || (object, method) != ("Game", "ImageRenderer_MemcardLoad") {
            return None;
        }
        let [kind, file, slot] = args else { return None };
        if to_integer(kind) != PARK_PICTURE {
            return None;
        }
        let (_, picture) = self.place(self.rows.get(usize::try_from(to_integer(file)).ok()?)?)?;
        Some([Value::Text(format!("{THUMBNAIL_FOLDER}{picture}")), slot.clone()])
    }

    /// 825B8268 / 825B8350.
    fn pick(&mut self, args: &[Value], sound: &'static str, request: fn(String) -> Request) {
        self.sounds.push(sound);
        let row = args.first().map(to_integer).and_then(|i| self.rows.get(usize::try_from(i).ok()?));
        if let Some(row) = row.filter(|_| !self.busy) {
            self.request = Some(request(row.id.clone()));
            self.busy = true;
        }
    }

    /// The movie's natives (registered at 825B75C0).
    pub(crate) fn call(&mut self, vm: &mut Vm, object: &str, method: &str, args: &[Value]) -> Result<Option<Value>, String> {
        if !self.open || object != TEMPLATE {
            return Ok(None);
        }
        let number = |n: usize| Value::Number(n as f64);
        let names = |ids: &[&str]| ids.iter().map(|id| Value::Text((*id).into())).collect::<Vec<_>>();
        Ok(Some(match method {
            "GetTitle" => Value::Text("ID_COMMON_BROWSER_MY_PARKS".into()),
            "GetNumItems" | "GetNumItemsForScrollBar" => number(self.rows.len()),
            "GetMediaThumbData" => match args.first().map(to_integer).and_then(|i| self.thumb(usize::try_from(i).ok()?)) {
                Some(values) => Value::Object(vm.array(values)?),
                None => Value::Number(0.0),
            },
            "GetTopLevelTabNames" => Value::Object(vm.array(names(&TOP_TABS))?),
            "GetBottomLevelTabNames" => Value::Object(vm.array(names(&SUB_TABS))?),
            "GetBottomLevelTabIconNames" => Value::Object(vm.array(names(&SUB_ICONS))?),
            "GetSelectedTopLevelTabIndex" | "GetSelectedBottomLevelTabIndex" => Value::Number(0.0),
            "GetCurrentMediaThumbIndex" => number(self.selected),
            "GetCurrentWindowIndex" => number(self.selected / PAGE),
            // The park controller's (vtable +112); the movie knows 0 photo and 1 video.
            "GetCurrentContentType" => Value::Number(2.0),
            "OnMediaThumbSelected" => {
                self.pick(args, "core_a_button", Request::Load);
                Value::Undefined
            }
            "OnMediaThumbDelete" => {
                self.pick(args, "core_y_button", Request::Delete);
                Value::Undefined
            }
            "ShowSelectButton" | "ShowDeleteButton" => Value::Bool(true),
            // 825B8748: only the shared parks count the space.
            "GetSpaceAvailableText" => Value::Text("#".into()),
            "ShouldShowSpaceAvailableText" | "ShowUploadButton" | "ShowBookmarkButton" | "ShowDeleteBookmarkButton" | "ShowFeatureButton"
            | "ShowPlayerFeatureButton" | "IsOnline" | "GetIsFromWebKit" | "GetHasOnlineContentError" => Value::Bool(false),
            // Upload, bookmark, feature and the sign-in are online only.
            _ => Value::Undefined,
        }))
    }
}

/// The question before a load: unsaved changes ask what New Park asks, else a player in a park is asked (8262A570).
/// Ours on purpose: retail (8262A570) asks its own question in every park and does not look at the changes.
pub(crate) fn load_question(in_park: bool, dirty: bool) -> Option<PopupRequest> {
    if dirty {
        return Some(crate::park_setup::dirty_popup(DIRTY_POPUP));
    }
    in_park.then(|| question("ID_SKATEPARK_LOAD_PARK_CONFIRM", ["ID_COMMON_YES", "ID_COMMON_NO"], LOAD_POPUP))
}

/// 82523BC0; only choice 1 deletes (82523D20).
pub(crate) fn delete_question() -> PopupRequest {
    question("ID_MEMCARD_PROMPT_DELETE_SKATEPARK", ["ID_COMMON_NO", "ID_COMMON_YES"], DELETE_POPUP)
}

fn question(text: &str, options: [&str; 2], callback: &str) -> PopupRequest {
    PopupRequest {
        title: "ID_COMMON_WARNING_TITLE".into(),
        description: text.into(),
        options: options.map(String::from).to_vec(),
        callback: callback.into(),
        ..Default::default()
    }
}

/// Add the row's item with the handler that opens the screen.
pub(crate) fn register(registry: &mut MenuRegistry) {
    let owner = Owner::Engine(format!("{}{SCREEN}", crate::retail_menus::SCREEN));
    let item = Edit::Item {
        id: ITEM.into(),
        label: Some("ID_CROSSBAR_MY_PARKS".into()),
        icon: Some(Icon::Retail("skatepark".into())),
        help: Some("ID_CROSSBAR_MY_PARKS_HELPER_TEXT".into()),
        place: Some(Placement { category: Some(ITEM_TAB.into()), ..Default::default() }),
    };
    if let Err(error) = registry.edit(owner.clone(), item) {
        bevy::log::warn!("RETAIL_MENUS My Parks: {error}");
        return;
    }
    registry.register_handler(EntryRef::item(ITEM), Handler { owner, select: true, highlight: false, callback: None });
}

/// The selected pause item and sub option row, with the My Parks row turned into its item. A mod that took over the
/// whole skate.Park item keeps the row.
pub(crate) fn route(registry: &MenuRegistry, selected: Option<String>, sub: Option<(String, i32)>) -> (Option<String>, Option<(String, i32)>) {
    let ours = sub.as_ref().is_some_and(|(item, row)| item == crate::park_setup::ITEM && *row == ROW)
        && registry.has_handler(&EntryRef::item(ITEM))
        && matches!(registry.select_owner(&EntryRef::item(crate::park_setup::ITEM)), Some(Owner::Engine(name)) if name == crate::retail_menus::PARK);
    if ours { (Some(ITEM.into()), None) } else { (selected, sub) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::park_setup::Layout;
    use skate_core::menus::{Condition, Interceptor, Item, MenuAction, MenuContext, MenuData, Mode, Outcome, Popup, Rule, Tab};

    fn screen(count: usize) -> MyParks {
        let lot = Lot {
            key: "mega".into(),
            name: "ID_MEGA".into(),
            dlc: true,
            layouts: vec![Layout { world: "mega_full".into(), thumbnail: "mega_pic".into(), ..Default::default() }],
            ..Default::default()
        };
        let mut s = MyParks::default();
        s.start(&[lot]);
        s.loaded();
        assert_eq!(s.request.take(), Some(Request::List));
        s.show((1..=count).map(|n| Row { id: format!("park-{n}"), name: format!("P{n}"), worlds: vec!["mega_full".into()] }).collect());
        assert_eq!(std::mem::take(&mut s.states), [STATE_SETUP_TABS, STATE_WAIT, STATE_PARKS_READY]);
        s
    }

    fn call(s: &mut MyParks, method: &str, args: &[Value]) -> Option<Value> {
        s.call(&mut Vm::default(), TEMPLATE, method, args).unwrap()
    }

    #[test]
    fn the_cursor_moves_like_retails_and_turns_the_page() {
        let mut s = screen(11);
        assert_eq!(s.key(KEY_UP), Key { sound: Some("core_nav_up"), consumed: true, close: false });
        assert!(s.selected == 0 && s.states.is_empty(), "nothing above");
        s.key(KEY_DOWN);
        assert_eq!((s.selected, std::mem::take(&mut s.states)), (4, vec![STATE_SELECTED]));
        s.key(KEY_DOWN);
        assert_eq!((s.selected, std::mem::take(&mut s.states), s.request.take()), (8, vec![STATE_WAIT], Some(Request::List)));
        assert_eq!(call(&mut s, "GetCurrentWindowIndex", &[]), Some(Value::Number(1.0)));
        s.key(KEY_DOWN);
        assert_eq!(s.selected, 10, "stops on the last park");
        for _ in 0..3 {
            s.key(KEY_LEFT);
        }
        assert_eq!(s.selected, 7);
        assert_eq!(s.request, Some(Request::List));
        assert_eq!(s.key(KEY_PREVIOUS), Key { sound: Some("core_b_button"), consumed: true, close: true });
        assert_eq!(s.key(2), Key::default(), "A is the movie's");
        assert_eq!(s.key(4), Key::default(), "Y is the movie's");
        assert_eq!(s.key(KEYS_TABS[0]), Key { consumed: true, ..Default::default() }, "no online tabs");
    }

    #[test]
    fn an_empty_list_has_no_cursor_and_nothing_to_pick() {
        let mut s = screen(0);
        assert_eq!(s.key(KEY_RIGHT), Key { consumed: true, ..Default::default() });
        assert_eq!(call(&mut s, "GetNumItems", &[]), Some(Value::Number(0.0)));
        assert_eq!(call(&mut s, "GetMediaThumbData", &[Value::Number(0.0)]), Some(Value::Number(0.0)));
        call(&mut s, "OnMediaThumbSelected", &[Value::Number(0.0)]);
        assert_eq!((s.request.clone(), s.busy), (None, false));
    }

    #[test]
    fn a_thumbnail_tells_the_name_the_lot_and_the_pack() {
        let mut s = screen(2);
        let values = s.thumb(1).unwrap();
        assert_eq!(values.len(), 21);
        assert_eq!((&values[2], &values[9], &values[16]), (&Value::Text("1".into()), &Value::Text("ID_MEGA".into()), &Value::Bool(true)));
        assert_eq!((&values[18], &values[20]), (&Value::Text("P2".into()), &Value::Bool(true)));
        let load = |s: &MyParks, kind: f64, file: f64| s.picture("Game", "ImageRenderer_MemcardLoad", &[Value::Number(kind), Value::Number(file), Value::Number(5.0)]);
        assert_eq!(load(&s, 10.0, 1.0), Some([Value::Text(format!("{THUMBNAIL_FOLDER}mega_pic")), Value::Number(5.0)]));
        assert_eq!(load(&s, 10.0, 2.0), None);
        assert_eq!(load(&s, 7.0, 1.0), None, "not a park's picture");
        s.rows[1].worlds.clear();
        assert_eq!(s.thumb(1).unwrap()[9], Value::Text("#-".into()), "a lot this install lacks");
        assert_eq!(load(&s, 10.0, 1.0), None);
        s.open = false;
        assert_eq!(call(&mut s, "GetNumItems", &[]), None);
    }

    #[test]
    fn one_question_at_a_time_and_no_frees_the_list() {
        let mut s = screen(3);
        call(&mut s, "OnMediaThumbDelete", &[Value::Number(1.0)]);
        assert_eq!(s.request.take(), Some(Request::Delete("park-2".into())));
        call(&mut s, "OnMediaThumbSelected", &[Value::Number(0.0)]);
        assert_eq!(s.request, None, "the delete is still being answered");
        s.ask("park-2".into());
        assert_eq!(s.answer(false), None);
        call(&mut s, "OnMediaThumbSelected", &[Value::Number(2.0)]);
        assert_eq!(s.request.take(), Some(Request::Load("park-3".into())));
        s.ask("park-3".into());
        assert_eq!(s.answer(true).as_deref(), Some("park-3"));
        assert_eq!(s.answer(true), None, "one answer per question");
        assert_eq!(s.sounds, ["core_y_button", "core_a_button", "core_a_button"]);
    }

    #[test]
    fn the_cursor_stays_on_the_list_after_a_delete() {
        let mut s = screen(9);
        s.selected = 8;
        let rows = s.rows[..8].to_vec();
        s.resume();
        s.show(rows);
        assert_eq!((s.selected, s.selected / PAGE), (7, 0));
    }

    #[test]
    fn the_questions_and_their_option_order() {
        assert_eq!(load_question(false, false), None);
        let load = load_question(true, false).unwrap();
        assert_eq!((load.description.as_str(), load.options[0].as_str()), ("ID_SKATEPARK_LOAD_PARK_CONFIRM", "ID_COMMON_YES"));
        let dirty = load_question(true, true).unwrap();
        assert_eq!((dirty.title.as_str(), dirty.options[1].as_str(), dirty.callback.as_str()), (crate::park_setup::DIRTY_TITLE, "ID_COMMON_YES", DIRTY_POPUP));
        let delete = delete_question();
        assert_eq!((delete.description.as_str(), delete.options[1].as_str()), ("ID_MEMCARD_PROMPT_DELETE_SKATEPARK", "ID_COMMON_YES"));
    }

    fn registry() -> MenuRegistry {
        let park = crate::park_setup::ITEM.to_owned();
        let data = MenuData {
            items: vec![Item { id: park.clone(), label: "L".into(), icon: Icon::Retail("skatepark".into()), help: String::new(), sub_option_kind: 0 }],
            modes: vec![Mode { key: "FreePlay".into(), title: "T".into(), slots: 8, tabs: vec![Tab { category: "Create".into(), items: vec![park.clone()] }] }],
            ..Default::default()
        };
        let mut registry = MenuRegistry::new(data);
        let owner = Owner::Engine(crate::retail_menus::PARK.into());
        registry.register_handler(EntryRef::item(&park), Handler { owner, select: true, highlight: false, callback: None });
        registry
    }

    #[test]
    fn the_row_is_an_item_a_mod_can_hook_replace_or_disable() {
        let context = MenuContext::new("FreePlay");
        let row = || Some((crate::park_setup::ITEM.to_owned(), ROW));
        let mut registry = registry();
        assert_eq!(route(&registry, None, row()), (None, row()), "no screen in this install");
        register(&mut registry);
        assert_eq!(registry.data().mode("FreePlay").unwrap().tabs[0].items.len(), 1, "no row of its own");
        assert_eq!(route(&registry, None, row()), (Some(ITEM.into()), None));
        let new_park = Some((crate::park_setup::ITEM.to_owned(), crate::park_setup::NEW_PARK_ROW));
        assert_eq!(route(&registry, None, new_park.clone()), (None, new_park));
        let select = || MenuAction::Select { entry: EntryRef::item(ITEM) };
        let screen = Owner::Engine(format!("{}{SCREEN}", crate::retail_menus::SCREEN));
        assert!(matches!(registry.dispatch(select(), &context), Outcome::Forward(owner, _) if owner == screen));
        let owner = Owner::Mod("m".into());
        let popup = Popup { title: "T".into(), description: "D".into(), yes: "Y".into(), no: "N".into() };
        registry.add_interceptor(EntryRef::item(ITEM), Interceptor { owner: owner.clone(), when: Rule::Always, popup: popup.clone() });
        assert_eq!(registry.dispatch(select(), &context), Outcome::Confirm(popup));
        registry.remove_owner(&owner);
        registry.set_enabled(EntryRef::item(ITEM), owner.clone(), Condition::Rule(Rule::Not(Box::new(Rule::Always))));
        assert_eq!(registry.dispatch(select(), &context), Outcome::Ignored);
        registry.remove_owner(&owner);
        registry.register_handler(EntryRef::item(ITEM), Handler { owner: owner.clone(), select: true, highlight: false, callback: None });
        assert!(matches!(registry.dispatch(select(), &context), Outcome::Forward(o, _) if o == owner));
        registry.register_handler(EntryRef::item(crate::park_setup::ITEM), Handler { owner, select: true, highlight: false, callback: None });
        assert_eq!(route(&registry, None, row()), (None, row()), "a mod took the whole item");
    }
}
