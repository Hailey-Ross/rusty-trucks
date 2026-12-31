//! Building pieces in the Object Dropper's hand snap to the park pieces around them.
//! docs/hails-additions/27-dynamic-props.md#piece-snapping
use super::{objects, item_boxes, park_edit, park_placement, turn, turn_back, Member, ObjectBox, Session, WORLD_AXES};
use bevy::prelude::*;
use serde::Deserialize;
use skate_core::park_snap::{self, Pose, SnapPoint, SnapShape, SnapTuning};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;

/// Summed movement input a new search needs (0x8209BE90).
const MOVED: f32 = 1e-4;

#[derive(Deserialize)]
pub(super) struct File {
    /// Per piece: group, position, x axis, y axis, z axis.
    pub(super) points: BTreeMap<String, Vec<Vec<f32>>>,
    #[serde(default)]
    pub(super) advance: Vec<String>,
}

/// The snap points of every building piece, and what stands around the hand.
#[derive(Resource, Default)]
pub(crate) struct Snaps {
    shapes: HashMap<String, Arc<SnapShape>>,
    tuning: SnapTuning,
    around: Option<Around>,
}

/// Kept until the hand or a placed piece changes.
struct Around {
    stamp: park_edit::Stamp,
    members: Vec<Member>,
    /// One per member; a loose prop has no points.
    held: Vec<Arc<SnapShape>>,
    /// The hand's box in its own frame.
    hand: ObjectBox,
    pieces: Vec<(Arc<SnapShape>, Pose, [[f32; 3]; 2])>,
}

fn shape_of(rows: &[Vec<f32>], advance: bool, tuning: &SnapTuning) -> SnapShape {
    let points: Vec<SnapPoint> = rows.iter()
        .filter(|r| r.len() == 13 && r.iter().all(|v| v.is_finite()))
        .map(|r| {
            let v = |i: usize| [r[i], r[i + 1], r[i + 2]];
            SnapPoint { group: r[0] as u8, pose: Pose { position: v(1), axes: [v(4), v(7), v(10)] } }
        })
        .collect();
    SnapShape::new(&points, advance, tuning)
}

/// Lowest and highest corner of a box in the world.
fn span(b: &ObjectBox, grow: f32) -> [[f32; 3]; 2] {
    let reach = WORLD_AXES.map(|axis| b.reach(axis) + grow);
    [std::array::from_fn(|i| b.center[i] - reach[i]), std::array::from_fn(|i| b.center[i] + reach[i])]
}

impl Snaps {
    /// None without the export: nothing snaps.
    pub(crate) fn load(asset_root: &Path, tuning: &SnapTuning) -> Option<Self> {
        let path = super::directory(asset_root).join("object-dropper.snaps.json");
        let text = std::fs::read_to_string(&path).ok()?;
        match serde_json::from_str::<File>(&text) {
            Ok(file) => Some(Self::new(&file, tuning)),
            Err(error) => {
                warn!("SKATE_DROPPER: {}: {error}", path.display());
                None
            }
        }
    }

    pub(super) fn new(file: &File, tuning: &SnapTuning) -> Self {
        let shapes = file.points.iter()
            .map(|(piece, rows)| (piece.clone(), Arc::new(shape_of(rows, file.advance.contains(piece), tuning))))
            .collect();
        Self { shapes, tuning: *tuning, around: None }
    }

    fn refresh(&mut self, world: &World) {
        let members = &world.resource::<Session>().members;
        let stamp = park_edit::stamp(world);
        if self.around.as_ref().is_some_and(|a| a.stamp == stamp && a.members == *members) {
            return;
        }
        let ids: Vec<u32> = members.iter().map(|m| m.id).collect();
        let placed = park_edit::placed(world);
        let shape = |id: u32| placed.iter().find(|p| p.id == id).and_then(|p| self.shapes.get(&p.name)).cloned().unwrap_or_default();
        let held: Vec<Arc<SnapShape>> = ids.iter().map(|id| shape(*id)).collect();
        let mut pieces = Vec::new();
        if held.iter().any(|s| !s.is_empty()) {
            let others: Vec<u32> = placed.iter().map(|p| p.id).filter(|id| !ids.contains(id)).collect();
            let boxes: BTreeMap<u32, ObjectBox> = park_edit::boxes(world, &others).into_iter().collect();
            for piece in &placed {
                if let (Some(own), Some(shape)) = (boxes.get(&piece.id), self.shapes.get(&piece.name).filter(|s| !s.is_empty())) {
                    pieces.push((shape.clone(), Pose { axes: piece.basis, position: piece.position }, span(own, 0.0)));
                }
            }
        }
        self.around = Some(Around { stamp, members: members.clone(), held, hand: hand_box(world, members, &ids), pieces });
    }

    /// Where the hand at `hand` snaps to (8288A5E0, 82889F58).
    fn find(&self, hand: &Pose, fine: bool) -> Option<Pose> {
        let around = self.around.as_ref()?;
        let held: Vec<park_snap::Placed> = around.members.iter().zip(&around.held)
            .map(|(m, shape)| park_snap::Placed { shape, pose: hand.of(&Pose { axes: m.basis, position: m.offset }) })
            .collect();
        let own = ObjectBox { center: hand.point(around.hand.center), axes: hand.axes, half: around.hand.half };
        let area = span(&own, self.tuning.gather);
        let targets: Vec<park_snap::Placed> = around.pieces.iter()
            .filter(|(_, _, s)| (0..3).all(|i| s[0][i] <= area[1][i] && s[1][i] >= area[0][i]))
            .map(|(shape, pose, _)| park_snap::Placed { shape, pose: *pose })
            .collect();
        park_snap::find(&held, &targets, &area, fine, &self.tuning).map(|m| park_snap::snapped(hand, &m))
    }
}

fn hand_box(world: &World, members: &[Member], ids: &[u32]) -> ObjectBox {
    let (items, boxes) = (objects(world, ids), item_boxes(world, ids));
    let (mut low, mut high) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for m in members {
        let (Some(item), Some((_, own))) = (items.iter().find(|o| o.id == m.id), boxes.iter().find(|(id, _)| *id == m.id)) else { continue };
        let into = |v: [f32; 3]| turn(&m.basis, turn_back(&item.basis, v));
        let center = into(super::sub(own.center, item.position));
        let own = ObjectBox { center: std::array::from_fn(|i| center[i] + m.offset[i]), axes: own.axes.map(into), half: own.half };
        let [a, b] = span(&own, 0.0);
        low = std::array::from_fn(|i| low[i].min(a[i]));
        high = std::array::from_fn(|i| high[i].max(b[i]));
    }
    if low[0] > high[0] {
        (low, high) = ([0.0; 3], [0.0; 3]);
    }
    ObjectBox { center: std::array::from_fn(|i| (low[i] + high[i]) * 0.5), axes: WORLD_AXES, half: std::array::from_fn(|i| (high[i] - low[i]) * 0.5) }
}

/// The player moves the object: left stick (cubed) or D-pad up / down.
pub(crate) fn moved(raw: &crate::input::RawInput) -> bool {
    let up = f32::from(raw.buttons & 0x0001 != 0) - f32::from(raw.buttons & 0x0002 != 0);
    raw.left.iter().map(|v| (v * v * v).abs()).sum::<f32>() + up.abs() > MOVED
}

/// 8288C148: where the hand shows for its free pose `hand`. A new search only while it is `moved`; else the last match stays.
/// `fine`: LT is held.
pub(crate) fn update(world: &mut World, hand: Pose, moved: bool, fine: bool) -> Pose {
    let mut hand = hand;
    if moved {
        let mut session = world.resource_mut::<Session>();
        let starts = fine && !session.fine;
        session.fine = fine;
        if let Some(shown) = starts.then(|| session.keep_snapped()).flatten() {
            hand = shown;
        }
        let snaps = if session.quick.options.snap { world.remove_resource::<Snaps>() } else { None };
        let found = snaps.and_then(|mut snaps| {
            snaps.refresh(world);
            let found = snaps.find(&hand, fine);
            world.insert_resource(snaps);
            found
        });
        // 82889F58: a match on a refused spot is dropped, and the hand shows where it is.
        let found = found.filter(|at| park_placement::check(world, at, false).is_none());
        world.resource_mut::<Session>().snapped = found;
    }
    world.resource::<Session>().snapped.unwrap_or(hand)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object_dropper::{pose_hand, run_actions, run_quick_actions, Cursor, EditorAction, QuickAction, Tuning};

    /// A 3 x 1.5 x 3 m block at x = 0 (piece 1) and one in hand.
    fn world(advance: bool) -> (World, u32) {
        let mut world = park_edit::tests::world_with_boxes([-1.5, 0.0, -1.5], [1.5, 1.5, 1.5]);
        let face = |group: f32, x: f32, z: f32| [[-1.5, 0.0], [1.5, 0.0], [1.5, 1.5], [-1.5, 1.5]]
            .map(|[a, y]| vec![group, a, y, 1.5 * z, x, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, z]);
        let rows = [face(1.0, 1.0, 1.0), face(2.0, -1.0, -1.0)].concat();
        let piece = park_edit::look(&world, 1).unwrap().template;
        let advance = if advance { vec![piece.clone()] } else { Vec::new() };
        let tuning = Tuning::default();
        world.insert_resource(Snaps::new(&File { points: [(piece.clone(), rows)].into(), advance }, &tuning.snap));
        let id = park_edit::add(&mut world, &piece, None, park_edit::Stand { position: [0.0, 0.0, 8.0], basis: WORLD_AXES }).unwrap();
        world.insert_resource(tuning.clone());
        let mut session = world.resource_mut::<Session>();
        session.cursor = Some(Cursor::new([0.0, 0.0, 8.0], None, &tuning));
        session.hold(vec![Member::single(id)], Some(WORLD_AXES));
        (world, id)
    }

    fn at(position: [f32; 3]) -> Pose {
        Pose { axes: WORLD_AXES, position }
    }

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4)
    }

    fn drag(world: &mut World, position: [f32; 3], fine: bool) -> [f32; 3] {
        let shown = update(world, at(position), true, fine);
        pose_hand(world, shown.position, &shown.axes);
        shown.position
    }

    #[test]
    fn a_held_piece_snaps_when_close_and_lets_go_when_moved_on() {
        let (mut world, id) = world(false);
        let near = [0.1, 0.05, 3.4];
        assert!(close(drag(&mut world, near, false), [0.0, 0.0, 3.0]));
        assert!(close(update(&mut world, at([9.0, 0.0, 9.0]), false, false).position, [0.0, 0.0, 3.0]), "no new search without a move");
        assert_eq!(drag(&mut world, [0.0, 0.0, 4.2], false), [0.0, 0.0, 4.2], "the face is past the box and its 0.75 m");
        assert!(close(drag(&mut world, near, false), [0.0, 0.0, 3.0]));
        world.resource_mut::<Session>().quick.options.snap = false;
        assert_eq!(drag(&mut world, near, false), near, "the option is off");
        world.resource_mut::<Session>().quick.options.snap = true;
        world.remove_resource::<Snaps>();
        assert_eq!(drag(&mut world, near, false), near, "no export");
        assert!(park_edit::is_piece(&world, id));
    }

    #[test]
    fn lt_takes_the_grid_and_stops_pieces_with_the_flag() {
        let near = [0.8, 0.0, 3.2];
        let (mut plain, _) = world(false);
        assert!(close(drag(&mut plain, near, false), [0.0, 0.0, 3.0]), "corner on corner");
        assert!(close(drag(&mut plain, near, true), [0.0, 0.0, 3.0]), "LT starts from the shown spot");
        assert!(close(drag(&mut plain, near, true), [0.75, 0.0, 3.0]));
        let (mut rail, _) = world(true);
        assert!(close(drag(&mut rail, near, false), [0.75, 0.0, 3.0]));
        drag(&mut rail, near, true);
        assert_eq!(drag(&mut rail, near, true), near);
    }

    #[test]
    fn placing_keeps_the_snapped_spot_and_undo_takes_it_back() {
        let (mut world, id) = world(false);
        let tuning = world.resource::<Tuning>().clone();
        drag(&mut world, [0.1, 0.05, 3.4], false);
        park_edit::set_hand(&mut world, [id].into_iter());
        assert!(run_actions(&mut world, vec![EditorAction::Place], &tuning));
        let spot = |world: &World| park_edit::look(world, id).and_then(|l| l.stand).map(|s| s.position);
        assert!(close(spot(&world).unwrap(), [0.0, 0.0, 3.0]));
        let session = world.resource::<Session>();
        assert!(session.snapped.is_none() && session.members.is_empty());
        run_quick_actions(&mut world, vec![QuickAction::Undo { held: false }], &tuning);
        assert_eq!(spot(&world), None);
        run_quick_actions(&mut world, vec![QuickAction::Redo], &tuning);
        assert!(close(spot(&world).unwrap(), [0.0, 0.0, 3.0]));
    }

    #[test]
    fn a_group_snaps_as_one() {
        let (mut world, id) = world(false);
        let piece = park_edit::look(&world, 1).unwrap().template;
        let far = park_edit::add(&mut world, &piece, None, park_edit::Stand { position: [0.0, 0.0, 14.0], basis: WORLD_AXES }).unwrap();
        world.resource_mut::<Session>().fill(vec![Member::single(id), Member { offset: [0.0, 0.0, 6.0], ..Member::single(far) }], Some(WORLD_AXES));
        drag(&mut world, [0.1, 0.05, 3.4], false);
        let spot = |id: u32| park_edit::look(&world, id).unwrap().stand.unwrap().position;
        assert!(close(spot(id), [0.0, 0.0, 3.0]) && close(spot(far), [0.0, 0.0, 9.0]));
    }

    #[test]
    fn small_input_starts_no_search() {
        let raw = |x: f32, buttons: u16| crate::input::RawInput { left: [x, 0.0], buttons, ..Default::default() };
        assert!(!moved(&raw(0.04, 0)) && moved(&raw(0.1, 0)) && moved(&raw(0.0, 1)) && !moved(&raw(0.0, 3)));
    }
}
