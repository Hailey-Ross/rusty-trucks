//! The park tutorials' script natives (ObjectDropper, Terrain, DMOs) over a copy of the Object Dropper's state.
//! docs/hails-additions/42-challenges.md#park-tutorials
use super::predicate::{Api, Error, Value};
use crate::triggers::OrientedBox;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub type Matrix = [[f32; 4]; 4];

pub const NATIVES: &[&str] = &[
    "ObjectDropper.IsInDropper", "ObjectDropper.IsInCatalogMode", "ObjectDropper.IsInFreeCamMode",
    "ObjectDropper.IsInManipulateMode", "ObjectDropper.IsInGroupSelectMode", "ObjectDropper.IsInQuickMenu",
    "ObjectDropper.IsInVisualCustomization", "ObjectDropper.GetNumberOfItemsSelected",
    "ObjectDropper.GetNumberOfItemsHighlighted", "ObjectDropper.IsHoldingItemOfModelID",
    "ObjectDropper.IsHighlightingItemOfModelID", "ObjectDropper.IsOrientationSimilarToSelectedItem",
    "ObjectDropper.IsLocatorHeightSimilarToSelectedItem", "ObjectDropper.GetSelectedItemTerrainID",
    "ObjectDropper.GetHighlightedItemTerrainID", "ObjectDropper.GetSelectedItemObjectID",
    "ObjectDropper.SetCatalogFilter", "ObjectDropper.SetCachedOrientation", "Terrain.UnlockTerrain",
    "Terrain.CullTerrainPiecesInVolume", "Terrain.LockTerrainPiecesInVolume", "Terrain.Spawn", "Terrain.Lock",
    "Terrain.Unlock", "Terrain.IsInVolume", "Terrain.GetTintColour", "DMOs.InvalidTesterID",
    "DMOs.AddDMOVolumeTester", "DMOs.IsDMOTesterReady", "DMOs.IsDMOInVolume", "DMOs.IsTemporaryDMOInVolume",
    "DMOs.IsOnDMO", "Dmo.GetGuid",
];

pub const NO_TERRAIN: i32 = -1;
const NO_OBJECT: u64 = u64::MAX;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    FreeCam,
    Catalog,
    Manipulate,
    GroupSelect,
}

/// One placed or held item: a terrain piece has a `terrain` id, a movable object an `object` id.
#[derive(Clone, Debug, PartialEq)]
pub struct ParkItem {
    /// The catalog's piece id.
    pub model: u64,
    pub terrain: Option<i32>,
    pub object: Option<u64>,
    pub pose: Matrix,
    pub bounds: OrientedBox,
    pub tint: [f32; 4],
}

/// The dropper this frame; `selected` and `highlighted` are indices into `items`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParkView {
    pub open: bool,
    pub mode: Mode,
    pub quick_menu: bool,
    pub customizing: bool,
    pub items: Vec<ParkItem>,
    pub selected: Vec<usize>,
    pub highlighted: Vec<usize>,
    /// The first unused terrain id (below 2^24, scripts hold ids as 32-bit floats).
    pub next_terrain: i32,
    /// The entity types of the movable objects the skater is on.
    pub on_objects: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ParkCommand {
    UnlockTerrain,
    Spawn { terrain: i32, model: u64, matrix: Matrix },
    Remove { terrain: i32 },
    SetLocked { terrain: i32, locked: bool },
    CatalogFilter(Vec<u64>),
    CachedOrientation([[f32; 3]; 3]),
    RemoveObject { object: u64 },
}

/// The dropper as a park tutorial drives it. Items are asked for by model and terrain id only.
pub trait ParkHost {
    fn view(&mut self) -> ParkView;
    fn run(&mut self, command: ParkCommand);
    /// The view is complete; the goals wait for it, because their scripts clear and fill the park once at the start.
    fn ready(&self) -> bool {
        true
    }
}

/// Mods change it through the `challenges` world tuning (`park_axis_cosine`, `park_height`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tolerance {
    /// Both of the first two axes must agree by more than this cosine (825CD248).
    pub axis_cosine: f32,
    /// The heights must differ by less than this, meters (825CD470).
    pub height: f32,
}

impl Default for Tolerance {
    fn default() -> Self {
        Self { axis_cosine: 0.999, height: 0.15 }
    }
}

/// The catalog's `piece` spelling of a model id.
pub fn piece_key(model: u64) -> String {
    format!("{model:016X}")
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParkScene {
    pub volumes: BTreeMap<u64, OrientedBox>,
    pub locators: BTreeMap<String, Matrix>,
    pub tolerance: Tolerance,
    pub view: ParkView,
    pub commands: Vec<ParkCommand>,
    /// A complete view was taken: the scripts may run.
    pub ready: bool,
}

fn id(value: Option<&Value>) -> Result<u64, Error> {
    match value {
        Some(Value::Str(s)) => s.trim().parse().map_err(|_| Error::Type("an id")),
        _ => Err(Error::Type("an id string")),
    }
}

fn text(value: Option<&Value>) -> Result<&str, Error> {
    match value {
        Some(Value::Str(s)) => Ok(s),
        _ => Err(Error::Type("a name")),
    }
}

fn terrain(value: Option<&Value>) -> i32 {
    match value {
        Some(Value::Num(n)) => *n as i32,
        _ => NO_TERRAIN,
    }
}

fn axes(m: &Matrix) -> [[f32; 3]; 3] {
    [0, 1, 2].map(|i| [m[i][0], m[i][1], m[i][2]])
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Whether two boxes touch (separating axes).
pub fn boxes_touch(a: &OrientedBox, b: &OrientedBox) -> bool {
    let offset = [0, 1, 2].map(|i| b.center[i] - a.center[i]);
    let reach = |o: &OrientedBox, n: [f32; 3]| (0..3).map(|i| dot(o.axes[i], n).abs() * o.half_extents[i]).sum::<f32>() + o.fatness;
    let apart = |n: [f32; 3]| {
        let length = dot(n, n).sqrt();
        length > 1e-4 && {
            let n = n.map(|v| v / length);
            dot(offset, n).abs() > reach(a, n) + reach(b, n)
        }
    };
    !(a.axes.into_iter().chain(b.axes).any(apart) || a.axes.iter().any(|x| b.axes.iter().any(|y| apart(cross(*x, *y)))))
}

impl ParkScene {
    fn picked(&self, list: &[usize], index: Option<&Value>) -> Option<&ParkItem> {
        let at = match index {
            Some(Value::Num(n)) if *n >= 0.0 => *n as usize,
            Some(Value::Num(_)) => return None,
            _ => 0,
        };
        list.get(at).and_then(|&i| self.view.items.get(i))
    }

    fn any_model(&self, list: &[usize], model: u64) -> bool {
        list.iter().any(|&i| self.view.items.get(i).is_some_and(|item| item.model == model))
    }

    fn touches(&self, item: Option<&ParkItem>, volume: Option<&Value>) -> Result<bool, Error> {
        let volume = self.volumes.get(&id(volume)?);
        Ok(matches!((item, volume), (Some(i), Some(v)) if boxes_touch(&i.bounds, v)))
    }

    fn piece(&self, terrain: i32) -> Option<&ParkItem> {
        self.view.items.iter().find(|i| i.terrain == Some(terrain))
    }

    fn pieces_in(&self, volume: Option<&Value>) -> Result<Vec<i32>, Error> {
        let Some(volume) = self.volumes.get(&id(volume)?) else { return Ok(Vec::new()) };
        Ok(self.view.items.iter().filter(|i| boxes_touch(&i.bounds, volume)).filter_map(|i| i.terrain).collect())
    }

    fn remove(&mut self, terrain: i32) {
        let Some(at) = self.view.items.iter().position(|i| i.terrain == Some(terrain)) else { return };
        self.view.items.remove(at);
        for list in [&mut self.view.selected, &mut self.view.highlighted] {
            list.retain(|&i| i != at);
            list.iter_mut().filter(|i| **i > at).for_each(|i| *i -= 1);
        }
        self.commands.push(ParkCommand::Remove { terrain });
    }

    /// ClearDMOsWithinVolume.
    pub fn clear_objects(&mut self, volume: u64) {
        let Some(volume) = self.volumes.get(&volume) else { return };
        let inside = self.view.items.iter().filter(|i| boxes_touch(&i.bounds, volume)).filter_map(|i| i.object);
        self.commands.extend(inside.map(|object| ParkCommand::RemoveObject { object }));
    }

    /// Hands the scripts' commands to the dropper and takes its state for the next evaluation.
    pub fn exchange(&mut self, host: &mut dyn ParkHost) {
        for command in self.commands.drain(..) {
            host.run(command);
        }
        self.view = host.view();
        self.ready |= host.ready();
    }

    /// Answers `name`, None for a native of another table.
    pub fn call(&mut self, name: &str, args: &[Value]) -> Option<Result<Value, Error>> {
        NATIVES.contains(&name).then(|| self.native(name, args))
    }

    fn native(&mut self, name: &str, args: &[Value]) -> Result<Value, Error> {
        let number = |n: i32| Value::Num(n as f32);
        let mode = |m: Mode| Value::Bool(self.view.open && self.view.mode == m);
        Ok(match name {
            "ObjectDropper.IsInDropper" => Value::Bool(self.view.open),
            "ObjectDropper.IsInCatalogMode" => mode(Mode::Catalog),
            "ObjectDropper.IsInFreeCamMode" => mode(Mode::FreeCam),
            "ObjectDropper.IsInManipulateMode" => mode(Mode::Manipulate),
            "ObjectDropper.IsInGroupSelectMode" => mode(Mode::GroupSelect),
            "ObjectDropper.IsInQuickMenu" => Value::Bool(self.view.open && self.view.quick_menu),
            "ObjectDropper.IsInVisualCustomization" => Value::Bool(self.view.open && self.view.customizing),
            "ObjectDropper.GetNumberOfItemsSelected" => number(self.view.selected.len() as i32),
            "ObjectDropper.GetNumberOfItemsHighlighted" => number(self.view.highlighted.len() as i32),
            "ObjectDropper.IsHoldingItemOfModelID" => Value::Bool(self.any_model(&self.view.selected, id(args.first())?)),
            "ObjectDropper.IsHighlightingItemOfModelID" => Value::Bool(self.any_model(&self.view.highlighted, id(args.first())?)),
            "ObjectDropper.IsOrientationSimilarToSelectedItem" => {
                let place = self.locators.get(text(args.first())?).map(axes);
                let item = self.picked(&self.view.selected, args.get(1)).map(|i| axes(&i.pose));
                Value::Bool(matches!((place, item), (Some(a), Some(b))
                    if (0..2).all(|i| dot(a[i], b[i]) > self.tolerance.axis_cosine * dot(b[i], b[i]).sqrt())))
            }
            "ObjectDropper.IsLocatorHeightSimilarToSelectedItem" => {
                let place = self.locators.get(text(args.first())?);
                let item = self.picked(&self.view.selected, args.get(1));
                Value::Bool(matches!((place, item), (Some(a), Some(b)) if (a[3][1] - b.pose[3][1]).abs() < self.tolerance.height))
            }
            "ObjectDropper.GetSelectedItemTerrainID" => number(self.picked(&self.view.selected, args.first()).and_then(|i| i.terrain).unwrap_or(NO_TERRAIN)),
            "ObjectDropper.GetHighlightedItemTerrainID" => {
                number(self.picked(&self.view.highlighted, args.first()).and_then(|i| i.terrain).unwrap_or(NO_TERRAIN))
            }
            "ObjectDropper.GetSelectedItemObjectID" => {
                Value::Handle(self.picked(&self.view.selected, args.first()).and_then(|i| i.object).unwrap_or(NO_OBJECT))
            }
            "ObjectDropper.SetCatalogFilter" => {
                let Some(Value::List(models)) = args.first() else { return Err(Error::Type("a list of models")) };
                let models = models.iter().map(|m| id(Some(m))).collect::<Result<_, _>>()?;
                self.commands.push(ParkCommand::CatalogFilter(models));
                Value::Nil
            }
            "ObjectDropper.SetCachedOrientation" => {
                if let Some(place) = self.locators.get(text(args.first())?).map(axes) {
                    self.commands.push(ParkCommand::CachedOrientation(place));
                }
                Value::Nil
            }
            "Terrain.UnlockTerrain" => {
                self.commands.push(ParkCommand::UnlockTerrain);
                Value::Nil
            }
            "Terrain.CullTerrainPiecesInVolume" => {
                for piece in self.pieces_in(args.first())? {
                    self.remove(piece);
                }
                Value::Nil
            }
            "Terrain.LockTerrainPiecesInVolume" => {
                let locked = args.get(1).is_none_or(Value::truthy);
                let pieces = self.pieces_in(args.first())?;
                self.commands.extend(pieces.into_iter().map(|terrain| ParkCommand::SetLocked { terrain, locked }));
                Value::Nil
            }
            "Terrain.Spawn" => {
                let model = id(args.first())?;
                let Some(matrix) = self.locators.get(text(args.get(1))?).copied() else { return Ok(number(NO_TERRAIN)) };
                let terrain = self.view.next_terrain;
                self.view.next_terrain += 1;
                self.commands.push(ParkCommand::Spawn { terrain, model, matrix });
                number(terrain)
            }
            "Terrain.Lock" | "Terrain.Unlock" => {
                let terrain = terrain(args.first());
                if terrain != NO_TERRAIN {
                    self.commands.push(ParkCommand::SetLocked { terrain, locked: name == "Terrain.Lock" });
                }
                Value::Nil
            }
            "Terrain.IsInVolume" => Value::Bool(self.touches(self.piece(terrain(args.first())), args.get(1))?),
            "Terrain.GetTintColour" => {
                let tint = self.piece(terrain(args.first())).map_or([0.0; 4], |i| i.tint);
                Value::Record(Arc::new(["r", "g", "b", "a"].into_iter().zip(tint).map(|(k, v)| (Arc::from(k), Value::Num(v))).collect()))
            }
            // A tester is its object's id: it stays ready after the object is gone (deleting it is one way to clear).
            "DMOs.InvalidTesterID" => Value::Handle(NO_OBJECT),
            "DMOs.AddDMOVolumeTester" => Value::Handle(match args.first() {
                Some(Value::Handle(h)) if self.view.items.iter().any(|i| i.object == Some(*h)) => *h,
                _ => NO_OBJECT,
            }),
            "DMOs.IsDMOTesterReady" => Value::Bool(matches!(args.first(), Some(Value::Handle(h)) if *h != NO_OBJECT)),
            "DMOs.IsDMOInVolume" | "DMOs.IsTemporaryDMOInVolume" => {
                let item = match args.first() {
                    Some(Value::Handle(h)) => self.view.items.iter().find(|i| i.object == Some(*h)),
                    _ => None,
                };
                Value::Bool(self.touches(item, args.get(1))?)
            }
            "DMOs.IsOnDMO" => Value::Bool(matches!(args.first(), Some(Value::Num(n)) if self.view.on_objects.contains(&(*n as u32)))),
            "Dmo.GetGuid" => match args.first() {
                Some(Value::Handle(h)) => Value::Handle(*h),
                _ => Value::Handle(NO_OBJECT),
            },
            _ => return Err(Error::Type("not a park native")),
        })
    }
}

/// An objective API with the park natives in front of it.
pub struct WithPark<'a, A> {
    pub names: &'a [String],
    pub park: Option<&'a mut ParkScene>,
    pub inner: A,
}

impl<A: Api> Api for WithPark<'_, A> {
    fn call(&mut self, func: u16, args: &[Value]) -> Result<Value, Error> {
        let name = self.names.get(func as usize).map_or("", String::as_str);
        if NATIVES.contains(&name) {
            return match self.park.as_deref_mut().and_then(|p| p.call(name, args)) {
                Some(answer) => answer,
                None => Err(Error::Type("no park scene")),
            };
        }
        self.inner.call(func, args)
    }
}

/// What the tutorial's presentation events allow in the dropper.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DropperRules {
    pub disabled: bool,
    pub ui_hidden: bool,
    pub cursor_hidden: bool,
    /// Volumes ClearDMOsWithinVolume named, until `ParkScene::clear_objects` takes them.
    pub cleared: Vec<u64>,
    filtered: bool,
    open_inputs: BTreeSet<String>,
}

/// The inputs AddAllObjectDropperInputFilters leaves open (82579454: ids 19 and 20).
const NEVER_FILTERED: [&str; 2] = ["General_Pan", "General_Elevate"];

impl DropperRules {
    /// Whether the event was one of the dropper's; `arg` is its first argument, the only one retail reads.
    pub fn event(&mut self, kind: &str, arg: Option<&str>) -> bool {
        match kind {
            "EnableObjectDropper" => self.disabled = false,
            "DisableObjectDropper" => self.disabled = true,
            "HideObjectDropperUI" => self.ui_hidden = true,
            "ShowObjectDropperUI" => self.ui_hidden = false,
            "HideObjectDropperCursor" => self.cursor_hidden = true,
            "AddAllObjectDropperInputFilters" => {
                self.filtered = true;
                self.open_inputs = NEVER_FILTERED.map(str::to_owned).into();
            }
            "ClearObjectDropperInputFilters" => self.filtered = false,
            "RemoveObjectDropperInputFilter" => {
                self.open_inputs.extend(arg.map(str::to_owned));
            }
            "ClearDMOsWithinVolume" => self.cleared.extend(arg.and_then(|a| a.trim().parse::<i64>().ok()).map(|v| v as u64)),
            _ => return false,
        }
        true
    }

    /// `input` as the events spell it (`Manipulate_Place`).
    pub fn allows(&self, input: &str) -> bool {
        !self.filtered || self.open_inputs.contains(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: Matrix = [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [5., 0., 0., 1.]];

    fn item(terrain: Option<i32>, object: Option<u64>, x: f32) -> ParkItem {
        let mut pose = AT;
        pose[3][0] = x;
        let bounds = OrientedBox { center: [x, 0.5, 0.], ..OrientedBox::axis_aligned([-1.; 3], [1.; 3]) };
        ParkItem { model: 7, terrain, object, pose, bounds, tint: [0.1, 0.2, 0.3, 1.] }
    }

    fn scene(items: Vec<ParkItem>) -> ParkScene {
        ParkScene {
            volumes: [(11, OrientedBox::axis_aligned([4., -1., -1.], [6., 1., 1.]))].into(),
            locators: [("spot".to_owned(), AT)].into(),
            view: ParkView { open: true, items, next_terrain: 40, ..Default::default() },
            ..Default::default()
        }
    }

    fn ask(s: &mut ParkScene, name: &str, args: &[Value]) -> Value {
        s.call(name, args).unwrap().unwrap()
    }

    fn word(s: &str) -> Value {
        Value::Str(s.into())
    }

    #[test]
    fn boxes_touch_only_when_no_axis_separates_them() {
        let a = OrientedBox::axis_aligned([-1.; 3], [1.; 3]);
        let h = std::f32::consts::FRAC_1_SQRT_2;
        let turned = |x: f32| OrientedBox { center: [x, 0., 0.], axes: [[h, 0., -h], [0., 1., 0.], [h, 0., h]], ..a };
        assert!(boxes_touch(&a, &turned(2.3)) && !boxes_touch(&a, &turned(2.5)));
        assert!(boxes_touch(&a, &OrientedBox { half_extents: [0.1; 3], ..a }), "one inside the other");
    }

    #[test]
    fn a_piece_in_the_target_volume_counts_by_overlap() {
        let mut s = scene(vec![item(Some(3), None, 6.5), item(Some(4), None, 9.)]);
        assert_eq!(ask(&mut s, "Terrain.IsInVolume", &[Value::Num(3.), word("11")]), Value::Bool(true));
        assert_eq!(ask(&mut s, "Terrain.IsInVolume", &[Value::Num(4.), word("11")]), Value::Bool(false));
        assert_eq!(ask(&mut s, "Terrain.IsInVolume", &[Value::Num(-1.), word("11")]), Value::Bool(false));
        assert_eq!(ask(&mut s, "Terrain.IsInVolume", &[Value::Num(3.), word("12")]), Value::Bool(false), "unknown volume");
    }

    #[test]
    fn culling_removes_the_pieces_and_keeps_the_selection_on_its_items() {
        let mut s = scene(vec![item(Some(3), None, 5.), item(None, Some(9), 5.), item(Some(4), None, 20.)]);
        s.view.selected = vec![2];
        s.view.highlighted = vec![0];
        ask(&mut s, "Terrain.CullTerrainPiecesInVolume", &[word("11")]);
        assert_eq!(s.commands, [ParkCommand::Remove { terrain: 3 }]);
        assert_eq!((s.view.items.len(), s.view.highlighted.len()), (2, 0));
        assert_eq!(ask(&mut s, "ObjectDropper.GetSelectedItemTerrainID", &[]), Value::Num(4.));
    }

    #[test]
    fn a_spawned_piece_has_its_id_at_once() {
        let mut s = scene(Vec::new());
        let first = ask(&mut s, "Terrain.Spawn", &[word("7"), word("spot")]);
        assert_eq!(first, Value::Num(40.));
        ask(&mut s, "Terrain.Lock", &[first]);
        assert_eq!(ask(&mut s, "Terrain.Spawn", &[word("7"), word("nowhere")]), Value::Num(-1.));
        assert_eq!(s.commands, [ParkCommand::Spawn { terrain: 40, model: 7, matrix: AT }, ParkCommand::SetLocked { terrain: 40, locked: true }]);
        assert_eq!(s.view.next_terrain, 41);
    }

    #[test]
    fn locking_a_volume_locks_unless_told_otherwise() {
        let mut s = scene(vec![item(Some(3), None, 5.)]);
        ask(&mut s, "Terrain.LockTerrainPiecesInVolume", &[word("11")]);
        ask(&mut s, "Terrain.LockTerrainPiecesInVolume", &[word("11"), Value::Bool(false)]);
        assert_eq!(s.commands, [true, false].map(|locked| ParkCommand::SetLocked { terrain: 3, locked }));
    }

    #[test]
    fn a_wider_tolerance_accepts_a_rougher_place() {
        let mut held = item(Some(3), None, 5.);
        held.pose[0] = [0.8, 0., -0.6, 0.];
        held.pose[3][1] = 0.4;
        let mut s = scene(vec![held]);
        s.view.selected = vec![0];
        let similar = |s: &mut ParkScene| ["ObjectDropper.IsOrientationSimilarToSelectedItem", "ObjectDropper.IsLocatorHeightSimilarToSelectedItem"]
            .map(|name| ask(s, name, &[word("spot")]));
        assert_eq!(similar(&mut s), [Value::Bool(false), Value::Bool(false)], "retail's");
        s.tolerance = Tolerance { axis_cosine: 0.7, height: 0.5 };
        assert_eq!(similar(&mut s), [Value::Bool(true), Value::Bool(true)]);
    }

    #[test]
    fn the_item_in_hand_is_matched_by_model_turn_and_height() {
        let mut s = scene(vec![item(Some(3), None, 5.)]);
        assert_eq!(ask(&mut s, "ObjectDropper.IsHoldingItemOfModelID", &[word("7")]), Value::Bool(false));
        assert_eq!(ask(&mut s, "ObjectDropper.IsOrientationSimilarToSelectedItem", &[word("spot")]), Value::Bool(false));
        assert_eq!(ask(&mut s, "ObjectDropper.GetSelectedItemTerrainID", &[Value::Num(0.)]), Value::Num(-1.));
        s.view.selected = vec![0];
        assert_eq!(ask(&mut s, "ObjectDropper.IsHoldingItemOfModelID", &[word("7")]), Value::Bool(true));
        assert_eq!(ask(&mut s, "ObjectDropper.IsOrientationSimilarToSelectedItem", &[word("spot")]), Value::Bool(true));
        assert_eq!(ask(&mut s, "ObjectDropper.IsLocatorHeightSimilarToSelectedItem", &[word("spot")]), Value::Bool(true));
        let turn = |degrees: f32| {
            let (sin, cos) = degrees.to_radians().sin_cos();
            [cos, 0., -sin, 0.]
        };
        s.view.items[0].pose[0] = turn(2.);
        s.view.items[0].pose[3][1] = 0.14;
        assert_eq!(ask(&mut s, "ObjectDropper.IsOrientationSimilarToSelectedItem", &[word("spot")]), Value::Bool(true));
        assert_eq!(ask(&mut s, "ObjectDropper.IsLocatorHeightSimilarToSelectedItem", &[word("spot")]), Value::Bool(true));
        s.view.items[0].pose[0] = turn(3.);
        s.view.items[0].pose[3][1] = 0.16;
        assert_eq!(ask(&mut s, "ObjectDropper.IsOrientationSimilarToSelectedItem", &[word("spot")]), Value::Bool(false));
        assert_eq!(ask(&mut s, "ObjectDropper.IsLocatorHeightSimilarToSelectedItem", &[word("spot")]), Value::Bool(false));
    }

    #[test]
    fn modes_answer_only_while_the_dropper_is_open() {
        let mut s = scene(Vec::new());
        assert_eq!(ask(&mut s, "ObjectDropper.IsInFreeCamMode", &[]), Value::Bool(true));
        s.view.quick_menu = true;
        assert_eq!(ask(&mut s, "ObjectDropper.IsInQuickMenu", &[]), Value::Bool(true));
        s.view.open = false;
        assert_eq!(ask(&mut s, "ObjectDropper.IsInQuickMenu", &[]), Value::Bool(false));
    }

    #[test]
    fn a_tester_stays_ready_after_its_object_is_deleted() {
        let mut s = scene(vec![item(None, Some(9), 5.)]);
        let invalid = ask(&mut s, "DMOs.InvalidTesterID", &[]);
        assert_eq!(ask(&mut s, "DMOs.AddDMOVolumeTester", &[Value::Handle(8)]), invalid);
        let tester = ask(&mut s, "DMOs.AddDMOVolumeTester", &[Value::Handle(9)]);
        assert_eq!(ask(&mut s, "DMOs.IsDMOInVolume", &[tester.clone(), word("11")]), Value::Bool(true));
        s.view.items.clear();
        assert_eq!(ask(&mut s, "DMOs.IsDMOTesterReady", &[tester.clone()]), Value::Bool(true));
        assert_eq!(ask(&mut s, "DMOs.IsDMOInVolume", &[tester, word("11")]), Value::Bool(false));
    }

    #[test]
    fn the_scene_hands_its_commands_over_and_takes_the_new_view() {
        #[derive(Default)]
        struct Host(Vec<ParkCommand>);
        impl ParkHost for Host {
            fn view(&mut self) -> ParkView {
                ParkView { next_terrain: self.0.len() as i32, ..Default::default() }
            }
            fn run(&mut self, command: ParkCommand) {
                self.0.push(command);
            }
        }
        let (mut s, mut host) = (scene(Vec::new()), Host::default());
        ask(&mut s, "Terrain.UnlockTerrain", &[]);
        s.exchange(&mut host);
        assert_eq!((host.0, s.commands.len(), s.view.next_terrain), (vec![ParkCommand::UnlockTerrain], 0, 1));
    }

    #[test]
    fn clearing_a_volume_removes_its_movable_objects_only() {
        let mut s = scene(vec![item(Some(3), None, 5.), item(None, Some(9), 5.), item(None, Some(10), 20.)]);
        let mut rules = DropperRules::default();
        rules.event("ClearDMOsWithinVolume", Some("11"));
        rules.cleared.drain(..).for_each(|v| s.clear_objects(v));
        assert_eq!(s.commands, [ParkCommand::RemoveObject { object: 9 }]);
    }

    #[test]
    fn only_the_inputs_taken_off_the_filter_pass() {
        let mut rules = DropperRules::default();
        assert!(rules.allows("Manipulate_Place"));
        assert!(rules.event("AddAllObjectDropperInputFilters", None));
        assert!(rules.allows("General_Pan") && rules.allows("General_Elevate") && !rules.allows("Manipulate_Place"));
        rules.event("RemoveObjectDropperInputFilter", None);
        rules.event("RemoveObjectDropperInputFilter", Some("Manipulate_Place"));
        assert!(rules.allows("Manipulate_Place") && !rules.allows("Manipulate_Reset"));
        rules.event("AddAllObjectDropperInputFilters", None);
        assert!(!rules.allows("Manipulate_Place"));
        rules.event("ClearObjectDropperInputFilters", None);
        assert!(rules.allows("Manipulate_Place") && !rules.event("Wait", Some("1")));
    }
}
