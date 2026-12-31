//! FE 53 ObjectDropper's `SkatePark` natives (research b1176): the movie draws the dropper's catalog from these;
//! object_dropper.rs runs the buttons and fills the view each update. Doc 27, "Object Dropper menu movie".
use crate::apt_vm::{Value, Vm};
use crate::object_dropper::park_quick_menu::{native, Picked, QuickView};
use std::collections::BTreeMap;

/// What the movie reads, built by object_dropper.rs from the catalog and the editor.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DropperView {
    pub color: [u8; 3],
    /// Tab text ids (GetSuperCategories 825B4780, not localized).
    pub tabs: Vec<String>,
    /// Sub-category text ids and their unlocked item counts (GetSubCategories 825B4988 formats "%s (%d)").
    pub subs: Vec<(String, usize)>,
    /// Item text ids, unlocked and newly unlocked flags (825B4E70 / 825B5180 / 825B5320).
    pub items: Vec<String>,
    pub unlocked: Vec<bool>,
    pub newly_unlocked: Vec<bool>,
    /// Screen +0x68 / +0x70 / +0x78.
    pub tab: usize,
    pub sub: usize,
    pub item: usize,
    /// Screen +0x2CF.
    pub selecting_sub: bool,
    /// The selected item's size (GetSize 825B60C8) and unlock text id (GetUnlockString 825B5FA8).
    pub size: u8,
    pub unlock_string: String,
    /// A held object (IsItemSelected: editor +0x1450).
    pub item_selected: bool,
    /// An object to copy is under the view or in hand, and the duplicate button is down.
    pub duplicate_allowed: bool,
    pub duplicate: bool,
    /// IsCurrentItemTerrain 825B54C0, and its style (empty: none).
    pub terrain: bool,
    pub style: &'static str,
    /// A budget meter is past its warning (IsFengShuiShowingWarning 825B57B8).
    pub warning: bool,
    /// Hidden by a tutorial (screen +0x228 and +0x2CE).
    pub ui_hidden: bool,
    pub cursor_hidden: bool,
}

/// A terrain item's text id (82881750): as [`item_id`], with the name's second '_' field.
pub(crate) fn terrain_id(name: &str) -> String {
    let mut fields = name.split('_');
    match (fields.next(), fields.next()) {
        (Some(first), Some(text)) if first.len() == 2 => format!("ID_SKATEPARK_OBJECT_{}", text.to_ascii_uppercase()),
        _ => item_id(name),
    }
}

/// GetStyle's answers (825B6170) by the name's style suffix.
pub(crate) fn style_id(name: &str) -> &'static str {
    match name.rsplit('_').next().map(str::to_ascii_lowercase).as_deref() {
        Some("downtown") => "downtown",
        Some("industrial") => "industrial",
        Some("university") => "uni",
        _ => "",
    }
}

/// Retail's text id rule for a category row (828816D8): "ID_SKATEPARK_CATEGORY_" + field, upper-cased.
pub(crate) fn category_id(field: Option<&str>) -> String {
    match field.filter(|f| !f.is_empty()) {
        Some(f) => format!("ID_SKATEPARK_CATEGORY_{}", f.to_ascii_uppercase()),
        None => "ID_STRING_MISSING".into(),
    }
}

/// Retail's DMO item text id (82881860): a name whose first '_' is at index 2 reads as "ID_SKATEPARK_OBJECT_" + the
/// text after its last '_', upper-cased; other names show raw ("#").
pub(crate) fn item_id(name: &str) -> String {
    if name.is_empty() {
        return "ID_STRING_MISSING".into();
    }
    match (name.find('_'), name.rfind('_')) {
        (Some(2), Some(last)) => format!("ID_SKATEPARK_OBJECT_{}", name[last + 1..].to_ascii_uppercase()),
        _ => format!("#{name}"),
    }
}

#[derive(Default)]
pub(crate) struct DropperHost {
    /// The open dropper's view; None while FE 53 is closed.
    pub view: Option<DropperView>,
    /// ItemSelectionReady (825B45B0) set the screen's ready byte +0x200.
    pub selection_ready: bool,
    /// The open quick menu (FE 54) and what its list reported (park_quick_menu.rs).
    pub quick: Option<QuickView>,
    pub picked: Vec<Picked>,
}

impl DropperHost {
    pub(crate) fn call(&mut self, vm: &mut Vm, language: &BTreeMap<String, String>, object: &str, method: &str, args: &[Value]) -> Result<Option<Value>, String> {
        if let Some(quick) = &self.quick {
            if let Some(value) = native(vm, quick, &mut self.picked, object, method, args)? {
                return Ok(Some(value));
            }
        }
        let Some(view) = &self.view else { return Ok(None) };
        // The list control (menu_picker) asks per row; a false turns it into the grayed `disabled` look.
        if object == "Game" {
            return Ok(match method {
                "OnMenuGetItemEnabled" => Some(Value::Bool(true)),
                "OnMenuHilight" | "OnMenuSelect" => Some(Value::Undefined),
                _ => None,
            });
        }
        if object != "SkatePark" {
            return Ok(None);
        }
        let index = |i: usize| Value::Number(i as f64);
        let arg = || args.first().and_then(|v| usize::try_from(i64::from(crate::apt_vm::to_integer(v))).ok()).unwrap_or(0);
        let texts = |vm: &mut Vm, list: Vec<String>| -> Result<Value, String> { Ok(Value::Object(vm.array(list.into_iter().map(Value::Text).collect())?)) };
        let bools = |vm: &mut Vm, list: &[bool]| -> Result<Value, String> { Ok(Value::Object(vm.array(list.iter().map(|b| Value::Bool(*b)).collect())?)) };
        Ok(Some(match method {
            "GetCurrentSuperCategoryIndex" => index(view.tab),
            "GetCurrentSubCategoryIndex" => index(view.sub),
            "GetCurrentItemIndex" => index(view.item),
            "GetSuperCategories" => texts(vm, view.tabs.clone())?,
            "GetSubCategories" => {
                let rows = view.subs.iter().map(|(id, n)| format!("{} ({n})", language.get(id).map_or(id.strip_prefix('#').unwrap_or(id), String::as_str))).collect();
                texts(vm, rows)?
            }
            "GetSubCategoryName" => Value::Text(view.subs.get(arg()).map_or_else(|| "ID_STRING_MISSING".into(), |(id, _)| id.clone())),
            "GetSubCategoryDescription" => Value::Text(view.subs.get(arg()).map_or_else(
                || "ID_STRING_MISSING".into(),
                |(id, _)| if id == "ID_STRING_MISSING" { id.clone() } else if id.starts_with('#') { "#".into() } else { format!("{id}_DESCRIPTION") },
            )),
            "GetItems" => texts(vm, view.items.clone())?,
            "GetItemsUnlocked" => bools(vm, &view.unlocked)?,
            "GetItemsNewlyUnlocked" => bools(vm, &view.newly_unlocked)?,
            "IsSelectingSubCategory" => Value::Bool(view.selecting_sub),
            "ItemSelectionReady" => {
                self.selection_ready = true;
                Value::Undefined
            }
            "GetSize" => Value::Number(f64::from(view.size)),
            "GetUnlockString" => Value::Text(view.unlock_string.clone()),
            "IsItemSelected" => Value::Bool(view.item_selected),
            // b1176 section 3: only a tutorial hides them; the other modes are not ported.
            "IsUIEnabled" => Value::Bool(!view.ui_hidden),
            "IsCursorVisible" => Value::Bool(!view.cursor_hidden),
            "IsSpawnerPresent" => Value::Bool(true),
            "IsDuplicateModeAllowed" => Value::Bool(view.duplicate_allowed),
            "IsDuplicateModeEnabled" => Value::Bool(view.duplicate),
            // 825B62B8: the color picked in the quick menu, 0 to 255.
            "GetColour" => Value::Object(vm.array(view.color.iter().map(|c| Value::Number(f64::from(*c))).collect())?),
            "IsWorldSpawner" | "IsFineTuneModeEnabled" => Value::Bool(false),
            "IsFengShuiShowingWarning" => Value::Bool(view.warning),
            "IsCurrentItemTerrain" => Value::Bool(view.terrain),
            "GetStyle" => Value::Text(if view.style.is_empty() { "invalid" } else { view.style }.into()),
            _ => return Ok(None),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_ids_follow_the_retail_rules() {
        assert_eq!(item_id("bg_DMO_GLBL_DumpsterMedium"), "ID_SKATEPARK_OBJECT_DUMPSTERMEDIUM");
        assert_eq!(item_id("Rail"), "#Rail");
        assert_eq!(terrain_id("ba_bigstairs_lrg_Downtown"), "ID_SKATEPARK_OBJECT_BIGSTAIRS");
        assert_eq!(terrain_id("DH_TheKink"), "ID_SKATEPARK_OBJECT_THEKINK");
        assert_eq!((terrain_id("Kink"), terrain_id("")), ("#Kink".into(), "ID_STRING_MISSING".into()));
        assert_eq!((style_id("aa_padVert_lrg_University"), style_id("DH_TheKink")), ("uni", ""));
        assert_eq!(item_id(""), "ID_STRING_MISSING");
        assert_eq!(category_id(Some("dmo_bins")), "ID_SKATEPARK_CATEGORY_DMO_BINS");
        assert_eq!(category_id(None), "ID_STRING_MISSING");
    }

    #[test]
    fn the_natives_answer_only_while_open() {
        let mut vm = Vm::new();
        let language = BTreeMap::from([("ID_SKATEPARK_CATEGORY_DMO_BINS".to_owned(), "Bins".to_owned())]);
        let mut host = DropperHost::default();
        assert_eq!(host.call(&mut vm, &language, "SkatePark", "GetCurrentItemIndex", &[]).unwrap(), None);
        host.view = Some(DropperView { subs: vec![("ID_SKATEPARK_CATEGORY_DMO_BINS".into(), 3)], item: 2, ..Default::default() });
        assert_eq!(host.call(&mut vm, &language, "SkatePark", "GetCurrentItemIndex", &[]).unwrap(), Some(Value::Number(2.0)));
        assert_eq!(
            host.call(&mut vm, &language, "SkatePark", "GetSubCategoryDescription", &[Value::Number(0.0)]).unwrap(),
            Some(Value::Text("ID_SKATEPARK_CATEGORY_DMO_BINS_DESCRIPTION".into()))
        );
        assert!(host.call(&mut vm, &language, "Game", "GetCurrentItemIndex", &[]).unwrap().is_none());
        assert_eq!(host.call(&mut vm, &language, "SkatePark", "IsDuplicateModeAllowed", &[]).unwrap(), Some(Value::Bool(false)));
        host.view.as_mut().unwrap().duplicate_allowed = true;
        assert_eq!(host.call(&mut vm, &language, "SkatePark", "IsDuplicateModeAllowed", &[]).unwrap(), Some(Value::Bool(true)));
        assert_eq!(host.call(&mut vm, &language, "Game", "OnMenuGetItemEnabled", &[]).unwrap(), Some(Value::Bool(true)), "a false grays the row");
        host.quick = Some(QuickView::default());
        assert_eq!(host.call(&mut vm, &language, "SkatePark", "GetNumBrands", &[]).unwrap(), Some(Value::Number(7.0)));
        assert_eq!(host.call(&mut vm, &language, "SkatePark", "GetCurrentItemIndex", &[]).unwrap(), Some(Value::Number(2.0)));
    }
}
