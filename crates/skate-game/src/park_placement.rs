//! Whether what the Object Dropper holds may stand where it is.
//! docs/hails-additions/27-dynamic-props.md#refused-spots-for-park-pieces
use super::{object_boxes, objects, park_edit, sub, turn, turn_back, Member, ObjectBox, Placement, Session, Tuning};
use bevy::prelude::*;
use serde::Deserialize;
use skate_core::park_placement::{self as rule, Contacts, Refusal, Triangle};
use skate_core::park_snap::Pose;
use skate_core::triggers::OrientedBox;
use std::collections::{BTreeMap, VecDeque};
use std::path::Path;

/// `object-dropper.bounds.json`: per park layout, the volumes its pieces must stand in (82885B30).
#[derive(Deserialize)]
struct BoundsFile {
    layouts: BTreeMap<String, LayoutBounds>,
}

#[derive(Deserialize)]
struct LayoutBounds {
    volumes: Vec<String>,
    #[serde(default)]
    boxes: BTreeMap<String, VolumeBox>,
}

#[derive(Deserialize)]
struct VolumeBox {
    center: [f32; 3],
    axes: [[f32; 3]; 3],
    half_extents: [f32; 3],
}

/// Ground tiles are this large and used until the piece is this close to their edge, m.
const TILE: f32 = 12.0;
const TILE_EDGE: f32 = 4.0;
/// A spot under test and the one shown, and what they were before.
const KEPT: usize = 4;

#[derive(Clone, PartialEq)]
struct Key {
    stamp: park_edit::Stamp,
    settled: bool,
    members: Vec<Member>,
    hand: Pose,
    collision: bool,
}

struct Piece {
    id: u32,
    flags: u32,
    template: String,
    matrix: Mat4,
    reach: [[f32; 3]; 2],
}

/// The world's triangles around a place, seen from above.
struct Ground {
    stamp: park_edit::Stamp,
    settled: bool,
    center: [f32; 3],
    triangles: Vec<Triangle>,
}

#[derive(Resource, Default)]
pub(crate) struct Spots {
    /// None: the setup has none for this park.
    bounds: Option<Vec<OrientedBox>>,
    pieces: Option<(park_edit::Stamp, Vec<Piece>)>,
    ground: Option<Ground>,
    seen: VecDeque<(Key, Option<Refusal>)>,
}

fn bounds(world: &World, asset_root: &Path) -> Option<Vec<OrientedBox>> {
    let layout = world.get_resource::<crate::map_transition::CurrentMap>()?.layout.clone()?;
    let path = super::directory(asset_root).join("object-dropper.bounds.json");
    let text = std::fs::read_to_string(&path).ok()?;
    let file: BoundsFile = serde_json::from_str(&text).map_err(|error| warn!("SKATE_DROPPER: {}: {error}", path.display())).ok()?;
    let own = file.layouts.get(&layout.to_ascii_lowercase())?;
    let volumes = world.get_resource::<crate::trigger_volumes::TriggerVolumes>();
    let found = placed_volumes(own, volumes);
    if found.len() < own.volumes.len() {
        warn!("SKATE_DROPPER: {layout}: {} of {} park volumes found", found.len(), own.volumes.len());
    }
    // None found of a list that is there: no volumes would mean everywhere.
    (own.volumes.is_empty() || !found.is_empty()).then_some(found)
}

fn placed_volumes(own: &LayoutBounds, volumes: Option<&crate::trigger_volumes::TriggerVolumes>) -> Vec<OrientedBox> {
    own.volumes.iter()
        .filter_map(|id| {
            let exported = own.boxes.get(id).map(|b| OrientedBox { center: b.center, axes: b.axes, half_extents: b.half_extents, fatness: 0.0 });
            let id = u64::from_str_radix(id, 16).ok()?;
            exported.or_else(|| volumes?.map.iter().find(|v| v.instance_id == Some(id)).map(|v| v.shape))
        })
        .filter(OrientedBox::is_valid)
        .collect()
}

/// The dropper opens.
pub(crate) fn begin(world: &mut World, asset_root: &Path) {
    let bounds = bounds(world, asset_root);
    if let Some(bounds) = &bounds {
        info!("SKATE_DROPPER park volumes: {}", bounds.len());
    }
    world.insert_resource(Spots { bounds, ..Default::default() });
}

/// Why the hand may not be emptied with it at `hand`; None: it may. The last answers are kept, unless `fresh`: loose
/// objects move on their own.
pub(crate) fn check(world: &mut World, hand: &Pose, fresh: bool) -> Option<Refusal> {
    let rules = world.get_resource::<Tuning>().map_or_else(|| Tuning::default().placement, |t| t.placement);
    let session = world.resource::<Session>();
    if !rules.enabled || session.members.is_empty() {
        return None;
    }
    let key = Key {
        stamp: park_edit::stamp(world), settled: park_edit::settled(world), members: session.members.clone(), hand: *hand,
        collision: session.quick.options.collision,
    };
    let mut spots = world.remove_resource::<Spots>().unwrap_or_default();
    let kept = if fresh { None } else { spots.seen.iter().find(|(k, _)| *k == key).map(|(_, answer)| *answer) };
    let answer = kept.unwrap_or_else(|| {
        let answer = spots.judge(world, &key, &rules);
        spots.seen.retain(|(k, _)| *k != key);
        spots.seen.truncate(KEPT - 1);
        spots.seen.push_front((key, answer));
        answer
    });
    world.insert_resource(spots);
    answer
}

impl Spots {
    /// 8287CF00, 82883180, and for a group 82879838: every item must pass. A group's items are not tested against each other.
    fn judge(&mut self, world: &World, key: &Key, rules: &Placement) -> Option<Refusal> {
        let ids: Vec<u32> = key.members.iter().map(|m| m.id).collect();
        let (own, others): (Vec<_>, Vec<_>) = object_boxes(world).into_iter().partition(|(id, _)| ids.contains(id));
        let others: Vec<ObjectBox> = others.into_iter().map(|(_, b)| b).collect();
        let loose = moved_boxes(world, key, &own);
        let volumes = self.bounds.as_deref().unwrap_or_default();
        let solids = park_edit::solids(world);
        let held: Vec<(u32, &str, Mat4)> = solids.iter()
            .flat_map(|s| key.members.iter().filter_map(move |m| {
                let template = s.template(m.id)?;
                let (position, basis) = m.pose(key.hand.position, &key.hand.axes);
                Some((m.id, template, s.pose(m.id, template, Some(park_edit::Stand { position, basis }))?))
            }))
            .collect();
        let center = |template: &str, matrix: &Mat4| -> Option<[f32; 3]> {
            Some(matrix.transform_point3(solids.as_ref()?.center(template)?).to_array())
        };
        if loose.iter().any(|b| !rule::in_bounds(b.center, volumes, 0.0))
            || held.iter().filter_map(|(_, template, matrix)| center(template, matrix))
                .any(|at| !rule::in_bounds(at, volumes, rules.piece.bounds_margin)) {
            return Some(Refusal::Outside);
        }
        if loose.iter().any(|own| others.iter().any(|b| own.overlaps(b, rules.margin))) {
            return Some(Refusal::Overlap);
        }
        if let Some(solids) = &solids {
            if self.pieces.as_ref().is_none_or(|(stamp, _)| *stamp != key.stamp) {
                self.pieces = Some((key.stamp, placed(solids, &ids)));
            }
            let mut links = Vec::new();
            for (id, template, matrix) in &held {
                let Some(at) = center(template, matrix) else { continue };
                let refused = self.judge_piece(world, solids, key, rules, (*id, *template, matrix, at), &others, &mut links);
                if refused.is_some() {
                    return refused;
                }
            }
            if self.crowded(solids, &links, rules) {
                return Some(Refusal::Crowded);
            }
        }
        for own in &loose {
            if under_ground(self.ground(world, key, own.center), own.center, rules) {
                return Some(Refusal::Covered);
            }
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn judge_piece(&mut self, world: &World, solids: &park_edit::Solids, key: &Key, rules: &Placement,
        (id, template, matrix, center): (u32, &str, &Mat4, [f32; 3]), objects: &[ObjectBox], links: &mut Vec<(u32, u32)>) -> Option<Refusal> {
        let full = posed(solids.triangles(template), matrix);
        // Retail skips the overlap part for a piece without collision.
        let own_reach = rule::reach(&full)?;
        let (piece, flags) = (rules.piece, solids.flags(template));
        let mut contacts = Contacts {
            object: objects.iter().any(|b| rule::any_touch(&full, &rule::box_triangles(b.center, &b.axes, b.half), piece.touch)),
            ..Default::default()
        };
        let tested = if key.collision { rule::shrunk(&full, center, piece.shrink) } else { full };
        let left_out = rule::left_out(key.collision);
        let special = flags & (rule::flag::PLAIN | rule::flag::ALLOW_COLLISION) == 0;
        let ray = [[center[0], center[1], center[2]], [center[0], center[1] + piece.ray, center[2]]];
        let pieces = self.pieces.as_ref().map(|(_, p)| p.as_slice()).unwrap_or_default();
        for other in pieces.iter().filter(|o| left_out.iter().any(|out| o.flags & out == 0)) {
            let near = rule::meet(&own_reach, &other.reach, piece.touch);
            let above = key.collision && rule::meet(&ray, &other.reach, piece.ray_radius);
            if !near && !above {
                continue;
            }
            let triangles = posed(solids.triangles(&other.template), &other.matrix);
            let hit = near && rule::any_touch(&tested, &triangles, piece.touch);
            for i in (0..2).filter(|i| other.flags & left_out[*i] == 0) {
                contacts.hit[i] |= hit;
                if above {
                    contacts.cover[i].add(center, &triangles, &piece);
                }
            }
            if hit && left_out[0] & other.flags == 0 {
                contacts.count += 1;
                if !key.collision {
                    links.push((id, other.id));
                }
            }
        }
        if special && key.settled {
            // Only these also test the world itself (8287CAC8 takes the query with the ground pool).
            let hit = rule::any_touch(&tested, self.ground(world, key, center), piece.touch);
            contacts.hit = contacts.hit.map(|h| h || hit);
        }
        if let refused @ Some(_) = rule::verdict(flags, key.collision, &contacts, &piece) {
            return refused;
        }
        // NOT RETAIL: without the park's volumes at least nothing is lost under the ground.
        let top = [center[0], own_reach[1][1], center[2]];
        (self.bounds.is_none() && key.settled && under_ground(self.ground(world, key, top), top, rules)).then_some(Refusal::Covered)
    }

    /// 8287DB88: `links` joins each held piece with those it cuts into; add which of those cut into each other.
    fn crowded(&self, solids: &park_edit::Solids, links: &[(u32, u32)], rules: &Placement) -> bool {
        let Some((_, pieces)) = &self.pieces else { return false };
        if links.len() < rules.piece.stack {
            return false;
        }
        let met: Vec<(&Piece, Vec<Triangle>)> = pieces.iter()
            .filter(|p| links.iter().any(|(_, other)| *other == p.id))
            .map(|p| (p, posed(solids.triangles(&p.template), &p.matrix)))
            .collect();
        let mut all = links.to_vec();
        for (i, (a, own)) in met.iter().enumerate() {
            all.extend(met[i + 1..].iter()
                .filter(|(b, other)| rule::meet(&a.reach, &b.reach, rules.piece.touch) && rule::any_touch(own, other, rules.piece.touch))
                .map(|(b, _)| (a.id, b.id)));
        }
        rule::crowded(&all, rules.piece.stack)
    }

    /// The world's triangles around `at`; one read serves the spots near it.
    fn ground(&mut self, world: &World, key: &Key, at: [f32; 3]) -> &[Triangle] {
        let fits = |g: &Ground| g.stamp == key.stamp && g.settled == key.settled
            && [0, 2].iter().all(|i| (at[*i] - g.center[*i]).abs() <= TILE - TILE_EDGE);
        if !self.ground.as_ref().is_some_and(fits) {
            let physics = world.get_resource::<crate::physics::GamePhysics>();
            let triangles = physics.into_iter().flat_map(|p| p.world().triangles())
                .map(|entry| entry.triangle.vertices.map(|v| [v.x, v.y, v.z]))
                .filter(|t| [0, 2].iter().all(|i| t.iter().any(|p| p[*i] <= at[*i] + TILE) && t.iter().any(|p| p[*i] >= at[*i] - TILE)))
                .collect();
            self.ground = Some(Ground { stamp: key.stamp, settled: key.settled, center: at, triangles });
        }
        self.ground.as_ref().map(|g| g.triangles.as_slice()).unwrap_or_default()
    }
}

/// The pieces that stand, without the ones in hand.
fn placed(solids: &park_edit::Solids, hand: &[u32]) -> Vec<Piece> {
    let mut reaches: BTreeMap<&str, Option<[[f32; 3]; 2]>> = BTreeMap::new();
    solids.standing()
        .filter(|(id, ..)| !hand.contains(id))
        .filter_map(|(id, template, matrix)| {
            let [low, high] = (*reaches.entry(template).or_insert_with(|| rule::reach(solids.triangles(template))))?;
            let (center, half) = ((Vec3::from(low) + Vec3::from(high)) * 0.5, (Vec3::from(high) - Vec3::from(low)) * 0.5);
            let at = matrix.transform_point3(center);
            let reach = matrix.x_axis.truncate().abs() * half.x + matrix.y_axis.truncate().abs() * half.y + matrix.z_axis.truncate().abs() * half.z;
            Some(Piece { id, flags: solids.flags(template), template: template.to_owned(), matrix, reach: [(at - reach).to_array(), (at + reach).to_array()] })
        })
        .collect()
}

fn posed(triangles: &[Triangle], matrix: &Mat4) -> Vec<Triangle> {
    triangles.iter().map(|t| t.map(|p| matrix.transform_point3(Vec3::from_array(p)).to_array())).collect()
}

/// The boxes `own` of the loose objects in hand, as they are with the hand at the key's place.
fn moved_boxes(world: &World, key: &Key, own: &[(u32, ObjectBox)]) -> Vec<ObjectBox> {
    let items = objects(world, &own.iter().map(|(id, _)| *id).collect::<Vec<_>>());
    own.iter()
        .filter_map(|(id, b)| {
            let (item, member) = (items.iter().find(|o| o.id == *id)?, key.members.iter().find(|m| m.id == *id)?);
            let (position, basis) = member.pose(key.hand.position, &key.hand.axes);
            let into = |v: [f32; 3]| turn(&basis, turn_back(&item.basis, v));
            let center = into(sub(b.center, item.position));
            Some(ObjectBox { center: std::array::from_fn(|i| position[i] + center[i]), axes: b.axes.map(into), half: b.half })
        })
        .collect()
}

/// The upward rays of 82882E68.
fn under_ground(ground: &[Triangle], [x, y, z]: [f32; 3], rules: &Placement) -> bool {
    use skate_core::{math::Vector3, physics::triangle_query::thin_triangle};
    let (start, up) = (Vector3::new(x, y, z), Vector3::new(0.0, rules.piece.ray, 0.0));
    let nearest = |flip: bool| {
        ground.iter()
            .filter_map(|t| {
                let [a, b, c] = t.map(|p| Vector3::new(p[0], p[1], p[2]));
                thin_triangle(start, up, if flip { [a, c, b] } else { [a, b, c] }).map(|h| h.fraction)
            })
            .min_by(f32::total_cmp)
    };
    super::under_the_world(nearest(false), nearest(true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object_dropper::{park_snapping, refused_spot, run_actions, Cursor, EditorAction, WORLD_AXES};

    const LOW: [f32; 3] = [-1.5, 0.0, -1.5];
    const HIGH: [f32; 3] = [1.5, 1.5, 1.5];

    /// Piece 1, a 3 x 1.5 x 3 m block at the origin, and one like it in hand.
    fn world(yielding: bool) -> (World, u32) {
        let mut world = park_edit::tests::world_with_boxes(LOW, HIGH);
        let triangles = rule::box_triangles([0.0, 0.75, 0.0], &WORLD_AXES, [1.5, 0.75, 1.5]).to_vec();
        park_edit::tests::make_solid(&mut world, triangles, yielding);
        let piece = park_edit::look(&world, 1).unwrap().template;
        let id = park_edit::add(&mut world, &piece, None, park_edit::Stand { position: [0.0, 0.0, 8.0], basis: WORLD_AXES }).unwrap();
        let tuning = Tuning::default();
        world.insert_resource(tuning.clone());
        world.insert_resource(Spots::default());
        let mut session = world.resource_mut::<Session>();
        session.cursor = Some(Cursor::new([0.0, 0.0, 8.0], None, &tuning));
        session.hold(vec![Member::single(id)], Some(WORLD_AXES));
        park_edit::set_hand(&mut world, [id].into_iter());
        (world, id)
    }

    fn at(position: [f32; 3]) -> Pose {
        Pose { axes: WORLD_AXES, position }
    }

    fn volume(center: [f32; 3], half: f32) -> OrientedBox {
        OrientedBox { center, axes: WORLD_AXES, half_extents: [half; 3], fatness: 0.0 }
    }

    #[test]
    fn a_piece_may_stand_beside_but_not_in_another() {
        let (mut world, _) = world(false);
        assert_eq!(check(&mut world, &at([0.0, 0.0, 3.0]), false), None);
        assert_eq!(check(&mut world, &at([1.0, 0.5, 1.0]), false), Some(Refusal::Overlap));
        assert_eq!(check(&mut world, &at([0.0; 3]), false), Some(Refusal::Covered));
        world.resource_mut::<Session>().quick.options.collision = false;
        assert_eq!(check(&mut world, &at([1.0, 0.5, 1.0]), false), None, "the option is off");
        world.resource_mut::<Session>().quick.options.collision = true;
        world.resource_mut::<Tuning>().placement.enabled = false;
        assert_eq!(check(&mut world, &at([1.0, 0.5, 1.0]), true), None, "a mod turned the test off");
        let (mut world, _) = self::world(true);
        assert_eq!(check(&mut world, &at([1.0, 0.5, 1.0]), false), Some(Refusal::Overlap), "two with AllowCollision");
    }

    #[test]
    fn the_last_answers_are_kept() {
        let (mut world, _) = world(false);
        for x in 0..10 {
            check(&mut world, &at([1.0, 0.5, x as f32]), false);
        }
        assert_eq!(world.resource::<Spots>().seen.len(), KEPT);
        world.resource_mut::<Spots>().seen[0].1 = Some(Refusal::Crowded);
        assert_eq!(check(&mut world, &at([1.0, 0.5, 9.0]), false), Some(Refusal::Crowded));
        assert_eq!(check(&mut world, &at([1.0, 0.5, 9.0]), true), None);
        assert_eq!(world.resource::<Spots>().seen.len(), KEPT);
    }

    #[test]
    fn a_fourth_piece_in_one_spot_is_refused_without_the_option() {
        let (mut world, _) = world(false);
        let piece = park_edit::look(&world, 1).unwrap().template;
        world.resource_mut::<Session>().quick.options.collision = false;
        let add = |world: &mut World, x: f32| {
            park_edit::add(world, &piece, None, park_edit::Stand { position: [x, 0.1, 0.1], basis: WORLD_AXES }).unwrap()
        };
        add(&mut world, 0.3);
        let spot = at([0.6, 0.2, 0.2]);
        assert_eq!(check(&mut world, &spot, false), None);
        add(&mut world, 0.9);
        assert_eq!(check(&mut world, &spot, false), Some(Refusal::Crowded));
    }

    #[test]
    fn a_spot_outside_the_park_is_refused_and_a_match_there_dropped() {
        let (mut world, id) = world(false);
        world.resource_mut::<Spots>().bounds = Some(vec![volume([0.0; 3], 2.0), volume([0.0, 0.0, 8.0], 3.0)]);
        assert_eq!(check(&mut world, &at([0.0, 0.0, 5.0]), false), None);
        assert_eq!(check(&mut world, &at([0.0, 0.0, 3.0]), false), Some(Refusal::Outside));
        let tuning = world.resource::<Tuning>().clone();
        let piece = park_edit::look(&world, id).unwrap().template;
        let face = |group: f32, z: f32| [[-1.5, 0.0], [1.5, 0.0], [1.5, 1.5], [-1.5, 1.5]]
            .map(|[a, y]| vec![group, a, y, 1.5 * z, z, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, z]);
        let file = park_snapping::File { points: [(piece, [face(1.0, 1.0), face(2.0, -1.0)].concat())].into(), advance: Vec::new() };
        world.insert_resource(park_snapping::Snaps::new(&file, &tuning.snap));
        let near = [0.1, 0.05, 3.4];
        assert_eq!(park_snapping::update(&mut world, at(near), true, false).position, near);
        world.resource_mut::<Spots>().bounds = None;
        world.resource_mut::<Spots>().seen.clear();
        let shown = park_snapping::update(&mut world, at(near), true, false).position;
        assert!((shown[2] - 3.0).abs() < 1e-4, "{shown:?}");
    }

    #[test]
    fn a_refused_piece_stays_in_hand_and_takes_the_look() {
        let (mut world, id) = world(false);
        let tuning = world.resource::<Tuning>().clone();
        world.resource_mut::<Session>().cursor.as_mut().unwrap().position = [1.0, 0.5, 1.0];
        assert!(refused_spot(&mut world));
        let looks = world.resource::<Session>().looks(true);
        assert_eq!((looks.held, looks.lit, looks.refused), (vec![id], vec![], true));
        run_actions(&mut world, vec![EditorAction::Blocked], &tuning);
        assert_eq!(world.resource::<Session>().held, Some(id));
        world.resource_mut::<Session>().cursor.as_mut().unwrap().position = [0.0, 0.0, 5.0];
        assert!(!refused_spot(&mut world));
        assert!(!world.resource::<Session>().looks(false).refused);
        let mut session = world.resource_mut::<Session>();
        session.members.clear();
        (session.group, session.hover) = (vec![4, 5], Some(5));
        assert_eq!(session.looks(false).lit, [4, 5]);
        session.hover = Some(6);
        assert_eq!(session.looks(false).lit, [4, 5, 6]);
        (session.group, session.hover) = (vec![], None);
        assert_eq!(session.looks(false), Default::default());
    }

    #[test]
    fn park_volumes_come_from_the_file_or_the_map() {
        let own: LayoutBounds = serde_json::from_str(r#"{"volumes": ["2c70170600250bad", "00000000000000ff"], "boxes": {"2c70170600250bad":
            {"center": [1, 2, 3], "axes": [[1, 0, 0], [0, 1, 0], [0, 0, 1]], "half_extents": [4, 5, 6]}}}"#).unwrap();
        let found = placed_volumes(&own, None);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].center, found[0].half_extents), ([1.0, 2.0, 3.0], [4.0, 5.0, 6.0]));
    }
}
