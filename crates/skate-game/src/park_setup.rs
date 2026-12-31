//! FE 58 ParkSetup: skate.Park > New Park, the lot and its starting layout (research b1240):
//! docs/hails-additions/31-retail-menus.md#new-park-fe-58

use crate::apt_vm::{to_integer, Value};
use skate_core::{career::unlocks::Unlocks, fe_popup::PopupRequest};
use skate_data::{attrib_hash::numeric_name, collections::Collections};

pub(crate) const MOVIE: &str = "source/screens/skatepark/parksetup";
pub(crate) const PATH: &str = "skatepark/parksetup.swf";
pub(crate) const TEMPLATE: &str = "ParkSetup";
pub(crate) const ITEM: &str = "EnterSkatePark";
/// The item's sub option rows (8261E4A0).
pub(crate) const NEW_PARK_ROW: i32 = 0;
pub(crate) const TUTORIAL_ROW: i32 = 3;
pub(crate) const LOCKED_POPUP: &str = "park_setup.locked";
pub(crate) const DIRTY_POPUP: &str = "park_setup.dirty";
pub(crate) const DIRTY_TITLE: &str = "ID_SKATEPARK_DIRTY_TITLE";

const WORLD_CLASS: &str = "Hash_BC69C54E6E102D88";
const PARK_ROOT: &str = "default_skateparks";
const IS_LAYOUT: &str = "Hash_FC96AC5110FA08F6";
const NAME: &str = "Hash_095E1D9778F0C6F4";
const THUMBNAIL: &str = "Hash_6327D79EE89200D8";
const SORT: &str = "Hash_E69A80EE0520102D";
const UNLOCK: &str = "Hash_3A3029D4DCA2E714";
pub(crate) const THUMBNAIL_FOLDER: &str = "fe\\source\\images\\skatepark\\";

const KEY_NEXT: u32 = 2;
const KEY_PREVIOUS: u32 = 3;
const KEY_UP: u32 = 12;
const KEY_DOWN: u32 = 13;
const KEY_LEFT: u32 = 14;
const KEY_RIGHT: u32 = 15;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Layout {
    /// The world row the park loads as.
    pub world: String,
    pub name: String,
    pub thumbnail: String,
    pub(crate) sort: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Lot {
    pub key: String,
    pub name: String,
    pub(crate) sort: i32,
    /// (unlock kind, name hash); none = always open.
    pub unlock: Option<[u32; 2]>,
    /// The lot's row comes from a DLC pack.
    pub dlc: bool,
    pub layouts: Vec<Layout>,
}

/// The lots and their layouts in retail's order (825D1BF8), from the disc's and the installed packs' world rows.
pub(crate) fn lots(data: &Collections) -> Vec<Lot> {
    let class = numeric_name(WORLD_CLASS);
    let root = numeric_name(PARK_ROOT);
    let text = |key: &str, field: &str| data.field(WORLD_CLASS, key, field).map(|f| f.data.clone()).unwrap_or_default();
    let sort = |key: &str| u32::from_str_radix(&text(key, SORT), 16).map_or(0, |v| v as i32);
    let rows: Vec<_> = data.entries().iter().filter(|r| numeric_name(&r.class_name) == class).collect();
    let is_layout = |key: &str| text(key, IS_LAYOUT).starts_with("01");
    let mut lots: Vec<Lot> = rows
        .iter()
        .filter(|r| numeric_name(&r.parent) == root && !is_layout(&r.key))
        .map(|lot| {
            let id = numeric_name(&lot.key);
            let mut layouts: Vec<Layout> = rows
                .iter()
                .filter(|r| numeric_name(&r.parent) == id && is_layout(&r.key))
                .map(|r| Layout { world: r.key.clone(), name: text(&r.key, NAME), thumbnail: text(&r.key, THUMBNAIL), sort: sort(&r.key) })
                .collect();
            layouts.sort_by_key(|l| l.sort);
            let unlock = text(&lot.key, UNLOCK);
            let word = |at: usize| unlock.get(at..at + 8).and_then(|h| u32::from_str_radix(h, 16).ok());
            Lot {
                name: text(&lot.key, NAME),
                sort: sort(&lot.key),
                unlock: word(0).zip(word(8)).map(|(k, n)| [k, n]).filter(|u| u[1] != 0),
                // Setup resolves the disc rows' parent names; a pack's rows keep the hash.
                dlc: numeric_name(&lot.parent) == root && lot.parent != PARK_ROOT,
                key: lot.key.clone(),
                layouts,
            }
        })
        .filter(|l| !l.layouts.is_empty())
        .collect();
    lots.sort_by_key(|l| l.sort);
    lots
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Action {
    /// B: back to the pause menu.
    Close,
    /// A on an open lot: load this world row.
    Load(String),
    /// A on a locked lot.
    Locked { dlc: bool },
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ParkSetup {
    pub lots: Vec<Lot>,
    /// Per lot, whether it is open; refreshed when the screen opens.
    pub open_lots: Vec<bool>,
    /// The screen is on top.
    pub open: bool,
    /// 0 the lot, 1 the layout.
    pub bar: usize,
    lot: usize,
    layout: usize,
    /// The world row waiting for the answer about unsaved changes.
    asked: Option<String>,
    /// The world row to load now.
    pub load: Option<String>,
}

impl ParkSetup {
    /// 825D2588: a park with unsaved changes asks first.
    pub(crate) fn pick(&mut self, world: String, dirty: bool) -> Option<PopupRequest> {
        if !dirty {
            self.load = Some(world);
            return None;
        }
        self.asked = Some(world);
        Some(dirty_popup(DIRTY_POPUP))
    }

    /// 825D2670: only choice 1 goes on.
    pub(crate) fn answer(&mut self, choice: i32) {
        self.load = self.asked.take().filter(|_| choice == 1);
    }

    /// 825D1BF8: every index starts at 0.
    pub(crate) fn start(&mut self, unlocks: Option<&Unlocks>) {
        (self.bar, self.lot, self.layout) = (0, 0, 0);
        (self.asked, self.load) = (None, None);
        // An installed pack's lots are open: retail grants them with the pack.
        self.open_lots = self.lots.iter().map(|l| l.dlc || l.unlock.is_none_or(|[k, hash]| {
            unlocks.is_none_or(|u| u.unlock_all || u.granted_hash(k, hash))
        })).collect();
    }

    fn selected(&self) -> Option<(&Lot, &Layout)> {
        let lot = self.lots.get(self.lot)?;
        Some((lot, lot.layouts.get(self.layout)?))
    }

    fn unlocked(&self) -> bool {
        self.open_lots.get(self.lot).copied().unwrap_or(false)
    }

    /// The screen's input (vtable slot of 825D21E0 / 825D28C0): the sound and what to do. Every direction redraws.
    pub(crate) fn key(&mut self, key: u32) -> (Option<&'static str>, Option<Action>) {
        let step = |at: usize, count: usize, forward: bool| match count {
            0 => 0,
            n if forward => (at + 1) % n,
            n => (at + n - 1) % n,
        };
        match key {
            KEY_UP | KEY_DOWN => {
                self.bar = step(self.bar, 2, key == KEY_DOWN);
                (Some(if key == KEY_UP { "core_nav_up" } else { "core_nav_down" }), None)
            }
            KEY_LEFT | KEY_RIGHT => {
                let forward = key == KEY_RIGHT;
                if self.bar == 0 {
                    self.lot = step(self.lot, self.lots.len(), forward);
                    self.layout = 0;
                } else {
                    self.layout = step(self.layout, self.lots.get(self.lot).map_or(0, |l| l.layouts.len()), forward);
                }
                (Some(if forward { "core_nav_right" } else { "core_nav_left" }), None)
            }
            KEY_PREVIOUS => (Some("core_b_button"), Some(Action::Close)),
            KEY_NEXT => {
                let action = self.selected().map(|(lot, layout)| {
                    if self.unlocked() { Action::Load(layout.world.clone()) } else { Action::Locked { dlc: lot.dlc } }
                });
                (Some("core_a_button"), action)
            }
            _ => (None, None),
        }
    }

    /// The movie's four natives (825B4688, 825B45E8, 825B4638, 825B46B8).
    pub(crate) fn call(&self, object: &str, method: &str, args: &[Value]) -> Option<Value> {
        if !self.open || object != "SkatePark" {
            return None;
        }
        let selected = self.selected();
        Some(match method {
            "ParkSetup_GetSelectedBar" => Value::Number(self.bar as f64),
            "ParkSetup_GetSelectedName" => Value::Text(match (args.first().map(to_integer), selected) {
                (Some(0), Some((lot, _))) => lot.name.clone(),
                (Some(1), Some((_, layout))) => layout.name.clone(),
                _ => "#INVALID".into(),
            }),
            "ParkSetup_GetSelectedThumbnail" => Value::Text(selected.map_or_else(|| "#".into(), |(_, l)| format!("{THUMBNAIL_FOLDER}{}", l.thumbnail))),
            "ParkSetup_IsSelectedParkUnlocked" => Value::Number(f64::from(u8::from(self.unlocked()))),
            _ => return None,
        })
    }
}

/// The question about unsaved changes (825D2588): No first, Yes is choice 1.
pub(crate) fn dirty_popup(callback: &str) -> PopupRequest {
    PopupRequest {
        title: DIRTY_TITLE.into(),
        description: "ID_SKATEPARK_DIRTY_DESC".into(),
        options: vec!["ID_COMMON_NO".into(), "ID_COMMON_YES".into()],
        callback: callback.into(),
        ..Default::default()
    }
}

/// Popups 0xBA / 0xBB of a locked lot.
pub(crate) fn locked_popup(dlc: bool) -> PopupRequest {
    PopupRequest {
        title: "ID_ERROR_SKATE_PARK".into(),
        description: if dlc { "ID_SKATEPARK_NEWPARK_BUYTHEDLC" } else { "ID_SKATEPARK_NEWPARK_PROGRESSION_LOCKED" }.into(),
        options: vec!["ID_COMMON_YES".into(), "ID_COMMON_NO".into()],
        callback: LOCKED_POPUP.into(),
        ..Default::default()
    }
}

/// The travel destination that starts on `world`: its layout's own player start.
pub(crate) fn destination<'a>(world: &str, all: &'a [crate::teleport_menu::Destination]) -> Option<&'a str> {
    all.iter().find(|d| d.world.as_deref() == Some(world) && d.matrix.is_some() && !d.fallback()).map(|d| d.id.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use skate_core::career::unlocks::kind;

    fn setup() -> ParkSetup {
        let layout = |w: &str| Layout { world: w.into(), name: format!("ID_{w}"), thumbnail: format!("t_{w}"), sort: 0 };
        let lot = |k: &str, unlock, dlc| Lot { key: k.into(), name: format!("ID_{k}"), sort: 0, unlock, dlc, layouts: vec![layout(&format!("{k}_empty")), layout(&format!("{k}_full"))] };
        let mut s = ParkSetup {
            lots: vec![lot("start", None, false), lot("mega", Some([9, 0x6599_5D27]), false), lot("zen", Some([9, 0xA3B5_94EC]), true)],
            open: true,
            ..Default::default()
        };
        s.start(Some(&Unlocks { unlock_all: false, ..Default::default() }));
        s
    }

    fn text(s: &ParkSetup, method: &str, args: &[Value]) -> Option<Value> {
        s.call("SkatePark", method, args)
    }

    #[test]
    fn the_bars_wrap_and_a_new_lot_starts_on_its_first_layout() {
        let mut s = setup();
        s.key(KEY_DOWN);
        s.key(KEY_RIGHT);
        assert_eq!(s.key(KEY_NEXT).1, Some(Action::Load("start_full".into())), "A works on either bar");
        s.key(KEY_RIGHT);
        assert_eq!(s.key(KEY_NEXT).1, Some(Action::Load("start_empty".into())));
        s.key(KEY_LEFT);
        s.key(KEY_DOWN);
        assert_eq!(s.bar, 0);
        s.key(KEY_LEFT);
        assert_eq!(text(&s, "ParkSetup_GetSelectedName", &[Value::Number(0.0)]), Some(Value::Text("ID_zen".into())));
        assert_eq!(text(&s, "ParkSetup_GetSelectedThumbnail", &[]), Some(Value::Text("fe\\source\\images\\skatepark\\t_zen_empty".into())));
        assert_eq!(text(&s, "ParkSetup_GetSelectedName", &[Value::Number(4.0)]), Some(Value::Text("#INVALID".into())));
        assert_eq!(s.key(KEY_PREVIOUS), (Some("core_b_button"), Some(Action::Close)));
    }

    #[test]
    fn a_locked_lot_asks_and_a_grant_or_the_pack_opens_it() {
        let mut s = setup();
        assert_eq!(s.open_lots, [true, false, true]);
        s.key(KEY_RIGHT);
        assert_eq!(text(&s, "ParkSetup_IsSelectedParkUnlocked", &[]), Some(Value::Number(0.0)));
        assert_eq!(s.key(KEY_NEXT).1, Some(Action::Locked { dlc: false }));
        let mut u = Unlocks { unlock_all: false, ..Default::default() };
        u.grant(kind::WORLDS, "megapark");
        s.start(Some(&u));
        assert_eq!(s.open_lots, [true, true, true]);
        s.start(Some(&Unlocks { unlock_all: true, ..Default::default() }));
        assert_eq!(s.open_lots, [true, true, true]);
        s.start(None);
        assert_eq!(s.open_lots, [true, true, true], "no career: everything is open");
    }

    #[test]
    fn unsaved_changes_ask_and_only_yes_loads() {
        let mut s = setup();
        assert_eq!(s.pick("start_full".into(), false), None);
        assert_eq!(s.load.take().as_deref(), Some("start_full"));
        let popup = s.pick("start_empty".into(), true).unwrap();
        assert_eq!((popup.callback.as_str(), popup.options[1].as_str()), (DIRTY_POPUP, "ID_COMMON_YES"));
        assert_eq!(s.load, None, "waits for the answer");
        s.answer(0);
        assert_eq!(s.load, None);
        s.answer(1);
        assert_eq!(s.load, None, "one answer per question");
        s.pick("start_empty".into(), true);
        s.answer(1);
        assert_eq!(s.load.take().as_deref(), Some("start_empty"));
    }

    #[test]
    fn no_lots_answer_retails_placeholders() {
        let mut s = ParkSetup { open: true, ..Default::default() };
        s.start(None);
        for k in [KEY_UP, KEY_RIGHT, KEY_DOWN, KEY_LEFT] {
            s.key(k);
        }
        assert_eq!(s.key(KEY_NEXT).1, None);
        assert_eq!(text(&s, "ParkSetup_GetSelectedThumbnail", &[]), Some(Value::Text("#".into())));
    }

    #[test]
    #[ignore = "requires the converted vault (SKATE3_ASSET_ROOT)"]
    fn the_installed_lots_have_an_empty_and_a_full_layout_with_a_destination() {
        let root = std::path::PathBuf::from(std::env::var("SKATE3_ASSET_ROOT").unwrap());
        let lots = lots(&Collections::load(&root).unwrap());
        let stock: Vec<_> = lots.iter().filter(|l| !l.dlc).map(|l| l.key.as_str()).collect();
        assert_eq!(stock, ["dist_startpark", "dist_industrialpark", "dist_downtownpark", "dist_megapark"]);
        let all = crate::teleport_menu::load(&root).unwrap();
        for lot in &lots {
            println!("{} {:?} dlc {}", lot.key, lot.unlock, lot.dlc);
            assert!(lot.layouts.is_sorted_by_key(|l| l.sort), "{:?}", lot.layouts);
            let mut kinds: Vec<_> = lot.layouts.iter().map(|l| l.world.rsplit('_').next().unwrap()).collect();
            if lot.dlc {
                kinds.sort_unstable();
            }
            assert_eq!(kinds, ["empty", "full"], "{}", lot.key);
            assert_eq!(lot.unlock.unwrap()[0], kind::WORLDS);
            for layout in &lot.layouts {
                assert!(destination(&layout.world, &all).is_some(), "{}", layout.world);
                assert!(layout.name.starts_with("ID_WORLD_SKATEPARK_") && !layout.thumbnail.is_empty(), "{layout:?}");
            }
        }
    }
}
