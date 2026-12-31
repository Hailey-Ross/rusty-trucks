//! A park tutorial in the Object Dropper: its view and commands, its input filters and its catalog.
//! docs/hails-additions/42-challenges.md#park-tutorials
use super::park_edit::{self, Stand};
use super::park_quick_menu::{Page, ROWS};
use super::{Dropped, EditorEvent, EditorState, ObjectBox, Session};
use bevy::prelude::*;
use skate_core::challenges::park::{piece_key, DropperRules, Matrix, Mode, ParkCommand, ParkHost, ParkItem, ParkView};
use skate_core::triggers::OrientedBox;
use std::collections::{BTreeMap, BTreeSet};

/// Marks a dropped object's id; the script props keep their script handles, which count up from 1.
const DROPPED: u64 = 1 << 40;

/// Small ids for the scripts, which hold numbers as 32-bit floats; a layout piece's own id takes all 32 bits.
#[derive(Debug)]
struct Ids {
    pieces: BTreeMap<i32, u32>,
    next: i32,
}

impl Default for Ids {
    fn default() -> Self {
        Self { pieces: BTreeMap::new(), next: 1 }
    }
}

impl Ids {
    fn script(&mut self, piece: u32) -> i32 {
        if let Some((id, _)) = self.pieces.iter().find(|(_, p)| **p == piece) {
            return *id;
        }
        let id = self.next;
        self.bind(id, piece);
        id
    }

    fn bind(&mut self, id: i32, piece: u32) {
        self.pieces.insert(id, piece);
        self.next = self.next.max(id + 1);
    }

    fn piece(&self, id: i32) -> Option<u32> {
        self.pieces.get(&id).copied()
    }

    /// The park gives a deleted piece's id out again, so its script id ends with it.
    fn keep(&mut self, standing: &BTreeSet<u32>) {
        self.pieces.retain(|_, piece| standing.contains(piece));
    }
}

/// The park as it was before the tutorial.
struct Before {
    pieces: park_edit::Looks,
    objects: BTreeSet<u32>,
}

/// What the running park tutorial holds of the dropper; the default outside one.
#[derive(Resource, Default)]
pub(crate) struct ParkTutorial {
    active: bool,
    generation: u64,
    /// The bank row's EnableObjectDropper.
    offered: bool,
    pub rules: DropperRules,
    ready: bool,
    ids: Ids,
    locked: BTreeSet<u32>,
    filter: Vec<String>,
    before: Option<Before>,
}

/// The props the world scripts made (`WorldScriptRuntime::dmos`), as the dropper sees and deletes them.
#[derive(Resource, Default)]
pub(crate) struct ScriptProps {
    live: BTreeMap<u64, (u32, Option<Entity>)>,
    deleted: BTreeSet<u64>,
}

/// Shows the world scripts' props to the dropper and returns them without the ones it deleted.
pub(crate) fn share_script_props(world: &mut World, mut props: BTreeMap<u64, (u32, Option<Entity>)>) -> BTreeMap<u64, (u32, Option<Entity>)> {
    let mut shared = world.get_resource_or_init::<ScriptProps>();
    let deleted = std::mem::take(&mut shared.deleted);
    props.retain(|handle, _| !deleted.contains(handle));
    if shared.live != props {
        shared.live.clone_from(&props);
    }
    props
}

/// The bodies of the script props the dropper may delete now: only in a park tutorial.
pub(super) fn script_bodies(world: &World) -> impl Iterator<Item = u32> + '_ {
    let active = world.get_resource::<ParkTutorial>().is_some_and(|t| t.active);
    world.get_resource::<ScriptProps>().filter(|_| active).into_iter().flat_map(|p| p.live.values().map(|(id, _)| *id))
}

fn remove_script_prop(world: &mut World, handle: u64) -> bool {
    let Some(mut props) = world.get_resource_mut::<ScriptProps>() else { return false };
    let Some((id, entity)) = props.live.remove(&handle) else { return false };
    props.deleted.insert(handle);
    super::remove_placed(world, id, entity);
    true
}

/// Deletes the script prop with body `id`; false when there is none.
pub(super) fn remove_script_body(world: &mut World, id: u32) -> bool {
    let handle = world.get_resource::<ScriptProps>().filter(|_| active(world))
        .and_then(|p| p.live.iter().find(|(_, (body, _))| *body == id).map(|(h, _)| *h));
    handle.is_some_and(|handle| remove_script_prop(world, handle))
}

/// The dropper opens although a challenge runs: the tutorial offers it and its events did not disable it.
pub(super) fn may_open(world: &World) -> bool {
    world.get_resource::<ParkTutorial>().is_some_and(|t| t.active && t.offered && !t.rules.disabled)
}

pub(super) fn active(world: &World) -> bool {
    world.get_resource::<ParkTutorial>().is_some_and(|t| t.active)
}

pub(super) fn rules(world: &World) -> DropperRules {
    world.get_resource::<ParkTutorial>().map(|t| t.rules.clone()).unwrap_or_default()
}

/// The catalog's only pieces, empty for all of them.
pub(super) fn filter(world: &World) -> Vec<String> {
    world.get_resource::<ParkTutorial>().map(|t| t.filter.clone()).unwrap_or_default()
}

/// 8255CF78: a locked piece is not picked.
pub(super) fn is_locked(world: &World, piece: u32) -> bool {
    world.get_resource::<ParkTutorial>().is_some_and(|t| t.locked.contains(&piece))
}

/// Whether the input filters let `event` through, and whether it still counts as a copy (LB): free cam 825CBB18, catalog
/// 825CAC18, group select 825C9818, manipulate 825CA178.
pub(super) fn admit(rules: &DropperRules, state: EditorState, event: EditorEvent, copying: bool) -> Option<bool> {
    use EditorEvent::*;
    let open = |input: &str| rules.allows(input);
    let passes = match (state, event) {
        (_, AUp) if state != EditorState::FreeCam => true,
        (_, YUp | RbUp | RtUp) => true,
        (_, Back) => open("General_QuickMenu"),
        (_, B | Start) => open("General_Back"),
        (EditorState::FreeCam | EditorState::Manipulate, Y) => open("General_Delete"),
        (EditorState::FreeCam | EditorState::Manipulate, X) => open("General_NewObject"),
        (EditorState::FreeCam, A) => open("FreeCam_PickUp") || open("FreeCam_GroupSelect") || open("FreeCam_Clone"),
        (EditorState::FreeCam, AUp) => {
            let copies = copying && open("FreeCam_Clone");
            return (copies || open("FreeCam_PickUp")).then_some(copies);
        }
        (EditorState::Catalog, A) => open("Catalog_Select"),
        (EditorState::Catalog, _) => open("Catalog_Browse"),
        (EditorState::GroupSelect, A) => open("GroupSelect_Add"),
        (EditorState::GroupSelect, Y) => open("GroupSelect_Remove"),
        (EditorState::GroupSelect, X) => {
            let copies = copying && open("GroupSelect_Clone");
            return (copies || open("GroupSelect_Confirm")).then_some(copies);
        }
        (EditorState::Manipulate, A) => open(if copying { "Manipulate_PlaceAndClone" } else { "Manipulate_Place" }),
        (EditorState::Manipulate, RbDown) => open("Manipulate_LockAxesLR") || open("Manipulate_LockAxesUD"),
        (EditorState::Manipulate, RtDown) => open("Manipulate_Rotate"),
        (EditorState::Manipulate, L3) => open("Manipulate_Reset"),
        _ => true,
    };
    passes.then_some(copying)
}

/// The quick menu's rows by their filter, in row order (825D02C0).
const ROW_INPUTS: [&str; ROWS] = ["QuickMenu_Color", "QuickMenu_Branding", "QuickMenu_Style", "QuickMenu_Options", "QuickMenu_Copy",
    "QuickMenu_Paste", "QuickMenu_Undo", "QuickMenu_Redo"];

pub(super) fn closed_rows(rules: &DropperRules) -> [bool; ROWS] {
    ROW_INPUTS.map(|input| !rules.allows(input))
}

/// Whether the filters let `event` through to the quick menu: main page 825CF360, color page 825CEAF8. The option page
/// 825CE7E0 and the lists 825CFEE8 test none.
pub(super) fn admit_quick(rules: &DropperRules, page: Page, event: EditorEvent) -> bool {
    use EditorEvent::*;
    match (page, event) {
        (Page::Main, B) => rules.allows("QuickMenu_Back"),
        (Page::Color, A) => rules.allows("ColorMenu_Apply"),
        (Page::Color, X) => rules.allows("ColorMenu_ApplyAll"),
        (Page::Color, B) => rules.allows("ColorMenu_Back"),
        (Page::Color, Up | Down | Left | Right) => rules.allows("ColorMenu_Select"),
        _ => true,
    }
}

fn mode(state: EditorState) -> Mode {
    match state {
        EditorState::FreeCam => Mode::FreeCam,
        EditorState::Catalog => Mode::Catalog,
        EditorState::Manipulate => Mode::Manipulate,
        EditorState::GroupSelect => Mode::GroupSelect,
    }
}

fn pose(position: [f32; 3], basis: [[f32; 3]; 3]) -> Matrix {
    let row = |v: [f32; 3], w: f32| [v[0], v[1], v[2], w];
    [row(basis[0], 0.0), row(basis[1], 0.0), row(basis[2], 0.0), row(position, 1.0)]
}

fn bounds(own: Option<&ObjectBox>, position: [f32; 3]) -> OrientedBox {
    match own {
        Some(b) => OrientedBox { center: b.center, axes: b.axes, half_extents: b.half, fatness: 0.0 },
        None => OrientedBox { center: position, axes: super::WORLD_AXES, half_extents: [0.0; 3], fatness: 0.0 },
    }
}

fn model(piece: &str) -> u64 {
    u64::from_str_radix(piece, 16).unwrap_or(0)
}

/// The entity types of the movable objects the skater is on or over (82C64DD8: group 3 of the scoring context set).
fn on_objects(world: &World) -> Vec<u32> {
    let (Some(skater), Some(physics)) = (world.get_resource::<crate::physics::SkaterRuntime>(), world.get_resource::<crate::physics::GamePhysics>())
        else { return Vec::new() };
    let set = crate::physics::context_sets::world_objects(physics, skater);
    set.groups[skate_core::challenges::context_set::GROUP_WORLD_OBJECTS as usize].iter().map(|e| e.1).collect()
}

/// The dropper as the tutorial's scripts drive it.
struct Dropper<'a> {
    world: &'a mut World,
    state: &'a mut ParkTutorial,
}

impl ParkHost for Dropper<'_> {
    fn view(&mut self) -> ParkView {
        let (world, state) = (&*self.world, &mut *self.state);
        let pieces = park_edit::placed(world);
        let standing: BTreeSet<u32> = pieces.iter().map(|p| p.id).collect();
        state.ids.keep(&standing);
        state.locked.retain(|id| standing.contains(id));
        let own_boxes: BTreeMap<u32, ObjectBox> = park_edit::boxes(world, &standing.iter().copied().collect::<Vec<_>>()).into_iter().collect();
        let object_boxes: BTreeMap<u32, ObjectBox> = super::object_boxes(world).into_iter().collect();
        let mut keys = Vec::new();
        let mut items: Vec<ParkItem> = pieces
            .iter()
            .map(|p| {
                keys.push(p.id);
                let [r, g, b] = p.tint.unwrap_or([1.0; 3]);
                ParkItem { model: model(&p.name), terrain: Some(state.ids.script(p.id)), object: None, pose: pose(p.position, p.basis),
                    bounds: bounds(own_boxes.get(&p.id), p.position), tint: [r, g, b, 1.0] }
            })
            .collect();
        let dropped = world.get_resource::<Dropped>().map(|d| d.objects.as_slice()).unwrap_or_default();
        let dropped = dropped.iter().map(|(id, name, _)| (*id, DROPPED | u64::from(*id), name.clone()));
        let template = |entity: Option<Entity>| entity.and_then(|e| world.get::<crate::skate_world::PropInstance>(e)).map(|p| p.template.clone());
        let script = world.get_resource::<ScriptProps>().into_iter().flat_map(|p| &p.live);
        let script = script.map(|(handle, (id, entity))| (*id, *handle, template(*entity).unwrap_or_default()));
        let catalog = world.get_resource::<super::Catalog>();
        let dynamics = world.get_resource::<crate::physics::GamePhysics>().and_then(|p| p.prop_dynamics());
        for (id, object, name) in dropped.chain(script) {
            let Some((origin, basis)) = dynamics.and_then(|d| d.pose(id)) else { continue };
            let at = [origin.x, origin.y, origin.z];
            let piece = catalog.and_then(|c| c.items.iter().find(|i| i.name == name)).map_or("", |i| i.piece.as_str());
            keys.push(id);
            items.push(ParkItem { model: model(piece), terrain: None, object: Some(object), pose: pose(at, basis.columns),
                bounds: bounds(object_boxes.get(&id), at), tint: [1.0; 4] });
        }
        let mut view = ParkView { items, next_terrain: state.ids.next, on_objects: on_objects(world), ..Default::default() };
        if let Some(session) = world.get_resource::<Session>().filter(|s| s.open) {
            let places = |ids: Vec<u32>| ids.iter().filter_map(|id| keys.iter().position(|k| k == id)).collect::<Vec<_>>();
            view.open = true;
            view.mode = mode(session.editor.state);
            view.quick_menu = session.quick.open;
            view.customizing = session.quick.open && matches!(session.quick.page, Page::Color | Page::Brand | Page::Style);
            let picked = places(session.selection());
            if session.held.is_some() { view.selected = picked } else { view.highlighted = picked }
        }
        view
    }

    fn run(&mut self, command: ParkCommand) {
        match command {
            // Every piece of the layout is loose here already.
            ParkCommand::UnlockTerrain => {}
            ParkCommand::Spawn { terrain, model, matrix } => {
                let row = |i: usize| [matrix[i][0], matrix[i][1], matrix[i][2]];
                let stand = Stand { position: row(3), basis: [row(0), row(1), row(2)] };
                match park_edit::add(self.world, &piece_key(model), None, stand) {
                    Ok(id) => self.state.ids.bind(terrain, id),
                    Err(error) => warn!("SKATE_TUTORIAL park spawn {}: {error}", piece_key(model)),
                }
            }
            ParkCommand::Remove { terrain } => {
                if let Some(id) = self.state.ids.pieces.remove(&terrain) {
                    self.state.locked.remove(&id);
                    self.let_go(id);
                    super::remove_item(self.world, id);
                }
            }
            ParkCommand::SetLocked { terrain, locked } => {
                if let Some(id) = self.state.ids.piece(terrain) {
                    if locked { self.state.locked.insert(id) } else { self.state.locked.remove(&id) };
                }
            }
            ParkCommand::CatalogFilter(models) => {
                self.state.filter = models.into_iter().map(piece_key).collect();
                if let Some(mut catalog) = self.world.get_resource_mut::<super::Catalog>() {
                    catalog.only.clone_from(&self.state.filter);
                }
                if let Some(mut session) = self.world.get_resource_mut::<Session>() {
                    (session.editor.tab, session.editor.sub, session.editor.item) = (0, 0, 0);
                }
            }
            ParkCommand::CachedOrientation(turn) => {
                if let Some(mut session) = self.world.get_resource_mut::<Session>() {
                    session.cached = Some(turn);
                }
            }
            ParkCommand::RemoveObject { object } => {
                if object & DROPPED == 0 {
                    remove_script_prop(self.world, object);
                } else {
                    let id = (object & !DROPPED) as u32;
                    self.let_go(id);
                    super::remove_object(self.world, id);
                }
            }
        }
    }

    fn ready(&self) -> bool {
        self.state.ready
    }
}

impl Dropper<'_> {
    fn let_go(&mut self, id: u32) {
        if self.world.get_resource::<Session>().is_some_and(|s| s.in_hand(id)) {
            let tuning = self.world.get_resource::<super::Tuning>().cloned().unwrap_or_default();
            super::cancel_hand(self.world, &tuning);
            self.world.resource_mut::<Session>().editor.state = EditorState::FreeCam;
        }
    }
}

fn generation(world: &World) -> u64 {
    world.get_resource::<crate::map_transition::CurrentMap>().map_or(0, |m| m.generation)
}

/// The running park tutorial's scripts and the dropper meet once a frame, after the challenge update.
pub(super) fn update(world: &mut World) {
    let generation = generation(world);
    if world.get_resource::<ParkTutorial>().is_some_and(|t| t.active && t.generation != generation) {
        finish(world, false);
    }
    let tutorial = world.get_resource_mut::<crate::challenges::Challenges>()
        .and_then(|mut c| c.bypass_change_detection().tutorial.take_if(|t| t.in_park()));
    let Some(mut tutorial) = tutorial else {
        if active(world) {
            finish(world, true);
        }
        return;
    };
    let shared = world.get_resource::<crate::presentation_run::Presenter>().map(|p| p.dropper.clone());
    let mut rules = shared.as_ref().and_then(|r| r.lock().ok().map(|r| r.clone())).unwrap_or_default();
    exchange(world, &mut tutorial, &mut rules);
    if let Some(mut shared) = shared.as_ref().and_then(|r| r.lock().ok()) {
        shared.cleared = rules.cleared;
    }
    if let Some(mut challenges) = world.get_resource_mut::<crate::challenges::Challenges>() {
        challenges.bypass_change_detection().tutorial = Some(tutorial);
    }
}

fn exchange(world: &mut World, tutorial: &mut crate::tutorial_run::TutorialRun, rules: &mut DropperRules) {
    let mut state = std::mem::take(&mut *world.get_resource_or_init::<ParkTutorial>());
    if !state.active {
        info!("SKATE_TUTORIAL {} takes the dropper", tutorial.data.id);
        (state.active, state.generation) = (true, generation(world));
    }
    state.offered = tutorial.data.object_dropper;
    state.ready = park_edit::keep(world, true);
    if state.ready && state.before.is_none() {
        let objects = world.get_resource::<Dropped>().map(|d| d.objects.iter().map(|o| o.0).collect()).unwrap_or_default();
        state.before = Some(Before { pieces: park_edit::changed(world), objects });
    }
    if state.rules.ui_hidden != rules.ui_hidden {
        if let Some(mut session) = world.get_resource_mut::<Session>().filter(|s| s.open) {
            session.posted.push(super::screen_mode(if rules.ui_hidden { "DisableUI" } else { "EnableUI" }));
        }
    }
    tutorial.exchange_park(&mut Dropper { world: &mut *world, state: &mut state }, rules);
    state.rules = rules.clone();
    state.rules.cleared.clear();
    world.insert_resource(state);
}

/// The tutorial ended or was left: the dropper is the player's again. `restore`: on the same map the park goes back to what
/// it was before (what retail undoes is not verified).
fn finish(world: &mut World, restore: bool) {
    if restore && world.get_resource::<Session>().is_some_and(|s| s.open) {
        super::close(world);
    }
    let state = std::mem::take(&mut *world.resource_mut::<ParkTutorial>());
    info!("SKATE_TUTORIAL park state cleared (restore {restore})");
    if let Some(before) = state.before.filter(|_| restore) {
        let objects = world.get_resource::<Dropped>().map(|d| d.objects.iter().map(|o| o.0).collect::<Vec<_>>()).unwrap_or_default();
        for id in objects.into_iter().filter(|id| !before.objects.contains(id)) {
            super::remove_object(world, id);
        }
        park_edit::restore(world, &before.pieces);
    }
    if let Some(mut catalog) = world.get_resource_mut::<super::Catalog>() {
        catalog.only.clear();
    }
    if let Some(mut session) = world.get_resource_mut::<Session>() {
        session.cached = None;
    }
    park_edit::keep(world, false);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object_dropper::{Member, Turning, Tuning};
    use crate::tutorial_run::{tests as run_tests, ParkData, TutorialRun};

    const CURB: u64 = 0x2C70170300000001;

    #[test]
    fn script_ids_are_small_and_end_with_their_piece() {
        let mut ids = Ids::default();
        assert_eq!((ids.script(0xFFFF_FFF1), ids.script(0xFFFF_FFF2), ids.script(0xFFFF_FFF1)), (1, 2, 1));
        ids.bind(7, 0x10_0000);
        assert_eq!((ids.piece(7), ids.script(0x10_0001)), (Some(0x10_0000), 8));
        ids.keep(&[0xFFFF_FFF2, 0x10_0001].into());
        assert_eq!((ids.piece(7), ids.piece(2)), (None, Some(0xFFFF_FFF2)));
        assert_eq!(ids.script(0x10_0000), 9, "a new piece under a used id is another one to the scripts");
    }

    #[test]
    fn a_filtered_input_does_nothing() {
        use EditorEvent::*;
        use EditorState::*;
        let mut rules = DropperRules::default();
        assert_eq!(admit(&rules, Manipulate, A, true), Some(true), "no filters outside a tutorial");
        rules.event("AddAllObjectDropperInputFilters", None);
        for (state, event) in [(FreeCam, A), (FreeCam, B), (FreeCam, X), (FreeCam, Y), (FreeCam, Back), (Catalog, Up), (Catalog, A),
            (Manipulate, RtDown), (Manipulate, L3), (Manipulate, A), (GroupSelect, A), (GroupSelect, X)] {
            assert_eq!(admit(&rules, state, event, false), None, "{state:?} {event:?}");
        }
        assert_eq!(admit(&rules, Manipulate, RtUp, false), Some(false), "releases always pass");
        rules.event("RemoveObjectDropperInputFilter", Some("FreeCam_PickUp"));
        assert_eq!(admit(&rules, FreeCam, AUp, true), Some(false), "LB held without the clone input takes the piece");
        rules.event("RemoveObjectDropperInputFilter", Some("Manipulate_PlaceAndClone"));
        assert_eq!((admit(&rules, Manipulate, A, true), admit(&rules, Manipulate, A, false)), (Some(true), None));
        rules.event("RemoveObjectDropperInputFilter", Some("QuickMenu_Color"));
        assert_eq!(closed_rows(&rules), [false, true, true, true, true, true, true, true]);
        assert!(!admit_quick(&rules, Page::Main, B) && !admit_quick(&rules, Page::Color, X));
        rules.event("RemoveObjectDropperInputFilter", Some("ColorMenu_Select"));
        assert!(admit_quick(&rules, Page::Color, Left) && !admit_quick(&rules, Page::Color, A));
    }

    #[test]
    fn a_script_prop_is_deleted_only_in_a_tutorial_and_leaves_the_scripts_list() {
        let mut world = World::new();
        let props: BTreeMap<u64, (u32, Option<Entity>)> = [(1, (50, None)), (2, (51, None))].into();
        assert_eq!(share_script_props(&mut world, props.clone()), props);
        assert!(!remove_script_body(&mut world, 50), "outside a tutorial it is not the dropper's");
        world.insert_resource(ParkTutorial { active: true, ..Default::default() });
        assert!(remove_script_body(&mut world, 50) && !remove_script_body(&mut world, 50));
        assert_eq!(script_bodies(&world).collect::<Vec<_>>(), [51]);
        assert_eq!(share_script_props(&mut world, props).into_keys().collect::<Vec<_>>(), [2]);
    }

    fn volume(id: u64, x: f32) -> crate::challenges::Volume {
        let name = format!("v{id}");
        crate::challenges::Volume { name: name.clone(), id: format!("{id:016X}"), volume: serde_json::from_value(serde_json::json!({
            "id": format!("{id:016X}"), "name": name, "shape": { "kind": "box", "center": [x, 0.0, 0.0], "half_extents": [1.0, 1.0, 1.0] } })).unwrap() }
    }

    /// Clear one piece, hold another one turned like a locator, all through the real host.
    #[test]
    fn a_tutorials_goal_is_met_in_the_dropper() {
        let api = |name: &str, args: serde_json::Value| serde_json::json!({ "api": name, "args": args });
        let lit = |v: serde_json::Value| serde_json::json!({ "lit": v });
        let mut data = run_tests::data();
        data.start.matrix[3][0] = 0.0;
        data.object_dropper = true;
        let quarter = [[0., 0., -1., 0.], [0., 1., 0., 0.], [1., 0., 0., 0.], [0., 0., 0., 1.]];
        data.park = Some(ParkData { world: "park".into(), volumes: vec![volume(11, 20.0)], locators: [("spot".to_owned(), quarter)].into(), ..Default::default() });
        data.objectives[0].condition = serde_json::json!({ "locals": 0, "body": [
            { "call": api("Terrain.CullTerrainPiecesInVolume", serde_json::json!([lit("11".into())])) },
            { "return": { "and": [
                api("ObjectDropper.IsHoldingItemOfModelID", serde_json::json!([lit(CURB.to_string().into())])),
                api("ObjectDropper.IsOrientationSimilarToSelectedItem", serde_json::json!([lit("spot".into()), lit(0.into())])),
            ] } },
        ] });
        let mut run = TutorialRun::new(data, Default::default());
        let mut presenter = crate::presentation_run::Presenter::default();
        let mut world = park_edit::tests::world();
        let mut rules = DropperRules::default();
        let mut frames = |world: &mut World, run: &mut TutorialRun, count: usize| {
            for _ in 0..count {
                run.step(&run_tests::input(&[], &[], false, 1, 0.0), &mut presenter);
                if run.in_park() {
                    exchange(world, run, &mut rules);
                }
            }
        };
        frames(&mut world, &mut run, 60);
        assert!(run.in_park() && may_open(&world) && !run.objective_completed);
        assert!(!park_edit::is_piece(&world, 3) && park_edit::is_piece(&world, 1), "the script cleared its volume only");
        {
            let mut session = world.resource_mut::<Session>();
            session.open = true;
            session.editor.state = EditorState::Manipulate;
            session.hold(vec![Member::single(1)], Some(crate::object_dropper::WORLD_AXES));
        }
        frames(&mut world, &mut run, 10);
        assert!(!run.objective_completed, "held, not turned yet");
        let (tuning, mut turning) = (Tuning::default(), Turning::default());
        let mut frame = crate::object_dropper::WORLD_AXES;
        for update in 0..12 {
            frame = turning.step(frame, 0.0, if update == 0 { [1.0, 0.0] } else { [0.0; 2] }, None, &tuning.rotate, 1.0);
        }
        park_edit::move_piece(&mut world, 1, Stand { position: [0.0, 1.0, 0.0], basis: frame });
        frames(&mut world, &mut run, 10);
        assert!(run.objective_completed, "turned a quarter");
        world.resource_mut::<Session>().open = false;
        finish(&mut world, true);
        assert!(!active(&world) && !may_open(&world) && park_edit::is_piece(&world, 3), "the park is as it was before");
    }
}
