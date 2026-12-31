//! Whether a held building piece may stand where it is.
//! Details: docs/hails-additions/27-dynamic-props.md#refused-spots-for-park-pieces
use crate::triggers::OrientedBox;
use std::collections::{BTreeMap, BTreeSet};

type V3 = [f32; 3];
pub type Triangle = [V3; 3];

/// Piece flags (828662B8).
pub mod flag {
    /// The recipe's `AllowCollision`.
    pub const ALLOW_COLLISION: u32 = 1;
    /// Neither that nor one of the special pieces (teleporters, spawner).
    pub const PLAIN: u32 = 8;
}

pub fn piece_flags(allow_collision: bool, special: bool) -> u32 {
    match (allow_collision, special) {
        (true, _) => flag::ALLOW_COLLISION,
        (false, true) => 0,
        (false, false) => flag::PLAIN,
    }
}

/// Retail values (8287C400, 8287CAC8, 828784A0); a mod may change them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacementTuning {
    /// How far past a volume of the park a piece's center may be, m (0x8208EA80).
    pub bounds_margin: f32,
    /// Size at which a piece is tested with the Collision option on (0x8208F68C).
    pub shrink: f32,
    /// Two surfaces this close touch, m (0x82165A10).
    pub touch: f32,
    /// Length and radius of the rays above the center, m (0x820996EC, 0x82165A00).
    pub ray: f32,
    pub ray_radius: f32,
    /// Share of the ray by which the outer side of a surface may be the farther one (0x82181A88).
    pub ray_slack: f32,
    /// With the option off: most pieces that may all touch each other, and most contacts of one piece.
    pub stack: usize,
    pub contacts: usize,
}

impl Default for PlacementTuning {
    fn default() -> Self {
        Self { bounds_margin: 0.03, shrink: 0.97, touch: 0.0, ray: 20.0, ray_radius: 0.05, ray_slack: 1e-6, stack: 3, contacts: 50 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Outside the volumes a park is built in.
    Outside,
    /// Cuts into another piece or object.
    Overlap,
    /// Inside or under something closed.
    Covered,
    /// Too many pieces in one place.
    Crowded,
}

impl Refusal {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Outside => "outside the park",
            Self::Overlap => "cuts into something",
            Self::Covered => "inside something",
            Self::Crowded => "too many pieces in one place",
        }
    }
}

/// The nearest surface above a point, as shares of the ray: seen from outside and from inside its solid.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cover {
    pub outer: Option<f32>,
    pub inner: Option<f32>,
}

impl Cover {
    pub fn add(&mut self, at: V3, triangles: &[Triangle], tuning: &PlacementTuning) {
        for triangle in triangles {
            if let Some((share, inner)) = above(at, triangle, tuning) {
                let best = if inner { &mut self.inner } else { &mut self.outer };
                *best = Some(best.map_or(share, |b| b.min(share)));
            }
        }
    }

    fn free(&self, slack: f32) -> bool {
        self.inner.is_none_or(|inner| self.outer.is_some_and(|outer| outer - slack <= inner))
    }
}

/// What a piece meets where it is. The two passes leave out the placed pieces with the flags of [`left_out`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Contacts {
    /// A loose object; no option lets a piece into one.
    pub object: bool,
    pub hit: [bool; 2],
    pub cover: [Cover; 2],
    /// Pieces hit in the first pass.
    pub count: usize,
}

pub fn left_out(collision: bool) -> [u32; 2] {
    if collision { [flag::PLAIN, flag::ALLOW_COLLISION] } else { [0, flag::PLAIN | flag::ALLOW_COLLISION] }
}

/// 8287CAC8 for a piece with `flags`. `collision` is the editor's Collision option.
pub fn verdict(flags: u32, collision: bool, contacts: &Contacts, tuning: &PlacementTuning) -> Option<Refusal> {
    let [first, second] = contacts.hit;
    let blocked = if flags & (flag::PLAIN | flag::ALLOW_COLLISION) == 0 {
        first || second
    } else if collision && flags & flag::ALLOW_COLLISION != 0 {
        first
    } else {
        second
    };
    if blocked || contacts.object {
        return Some(Refusal::Overlap);
    }
    if collision {
        let open = (0..2).all(|i| contacts.hit[i] || contacts.cover[i].free(tuning.ray_slack));
        return (!open).then_some(Refusal::Covered);
    }
    (contacts.count > tuning.contacts).then_some(Refusal::Crowded)
}

/// 82885C90: the point is in one of the volumes. No volumes: everywhere.
pub fn in_bounds(point: V3, volumes: &[OrientedBox], margin: f32) -> bool {
    volumes.is_empty() || volumes.iter().any(|v| {
        let d = sub(point, v.center);
        (0..3).all(|i| dot(d, v.axes[i]).abs() <= v.half_extents[i] + margin)
    })
}

/// 82878698: more than `limit` pieces all touch each other.
pub fn crowded(links: &[(u32, u32)], limit: usize) -> bool {
    let mut near: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    for (a, b) in links.iter().filter(|(a, b)| a != b) {
        near.entry(*a).or_default().insert(*b);
        near.entry(*b).or_default().insert(*a);
    }
    fn grow(near: &BTreeMap<u32, BTreeSet<u32>>, open: &BTreeSet<u32>, more: usize) -> bool {
        more == 0 || open.iter().any(|id| {
            let rest: BTreeSet<u32> = near[id].range(id + 1..).filter(|n| open.contains(n)).copied().collect();
            rest.len() + 1 >= more && grow(near, &rest, more - 1)
        })
    }
    grow(&near, &near.keys().copied().collect(), limit + 1)
}

/// Whether two triangles meet or are at most `margin` apart along every axis that could part them.
pub fn touches(a: &Triangle, b: &Triangle, margin: f32) -> bool {
    let (a, b) = (a.map(|p| sub(p, a[0])), b.map(|p| sub(p, a[0])));
    let sides = |t: &Triangle| [sub(t[1], t[0]), sub(t[2], t[1]), sub(t[0], t[2])];
    let (ea, eb) = (sides(&a), sides(&b));
    let (na, nb) = (cross(ea[0], ea[1]), cross(eb[0], eb[1]));
    let parted = |axis: V3| {
        let length = dot(axis, axis).sqrt();
        if length < 1e-7 {
            return false;
        }
        let span = |t: &Triangle| t.iter().map(|p| dot(*p, axis)).fold((f32::INFINITY, f32::NEG_INFINITY), |(l, h), v| (l.min(v), h.max(v)));
        let ((la, ha), (lb, hb)) = (span(&a), span(&b));
        (lb - ha).max(la - hb) > margin * length
    };
    !(parted(na) || parted(nb)
        || ea.iter().any(|x| eb.iter().any(|y| parted(cross(*x, *y))))
        || ea.iter().any(|x| parted(cross(na, *x)))
        || eb.iter().any(|y| parted(cross(nb, *y))))
}

/// Whether any two triangles of the two sets touch.
pub fn any_touch(a: &[Triangle], b: &[Triangle], margin: f32) -> bool {
    let (Some(ra), Some(rb)) = (reach(a), reach(b)) else { return false };
    let boxed = |set: &[Triangle], area: &[V3; 2]| -> Vec<(Triangle, [V3; 2])> {
        set.iter().map(|t| (*t, reach(std::slice::from_ref(t)).unwrap_or_default())).filter(|(_, r)| meet(r, area, margin)).collect()
    };
    if !meet(&ra, &rb, margin) {
        return false;
    }
    let (a, b) = (boxed(a, &rb), boxed(b, &ra));
    a.iter().any(|(ta, ra)| b.iter().any(|(tb, rb)| meet(ra, rb, margin) && touches(ta, tb, margin)))
}

/// Lowest and highest corner; None without triangles.
pub fn reach(triangles: &[Triangle]) -> Option<[V3; 2]> {
    (!triangles.is_empty()).then(|| {
        triangles.iter().flatten().fold([[f32::INFINITY; 3], [f32::NEG_INFINITY; 3]], |[l, h], p| {
            [std::array::from_fn(|i| l[i].min(p[i])), std::array::from_fn(|i| h[i].max(p[i]))]
        })
    })
}

pub fn meet(a: &[V3; 2], b: &[V3; 2], margin: f32) -> bool {
    (0..3).all(|i| a[0][i] <= b[1][i] + margin && b[0][i] <= a[1][i] + margin)
}

/// The triangles made smaller around `center`.
pub fn shrunk(triangles: &[Triangle], center: V3, size: f32) -> Vec<Triangle> {
    triangles.iter().map(|t| t.map(|p| std::array::from_fn(|i| center[i] + (p[i] - center[i]) * size))).collect()
}

/// The twelve triangles of a box.
pub fn box_triangles(center: V3, axes: &[V3; 3], half: V3) -> [Triangle; 12] {
    let corner = |i: usize| -> V3 {
        let side = |a: usize| if i >> a & 1 == 1 { half[a] } else { -half[a] };
        std::array::from_fn(|c| center[c] + axes[0][c] * side(0) + axes[1][c] * side(1) + axes[2][c] * side(2))
    };
    const FACES: [[usize; 4]; 6] = [[0, 4, 6, 2], [1, 3, 7, 5], [0, 1, 5, 4], [2, 6, 7, 3], [0, 2, 3, 1], [4, 5, 7, 6]];
    std::array::from_fn(|i| {
        let [a, b, c, d] = FACES[i / 2];
        if i % 2 == 0 { [corner(a), corner(b), corner(c)] } else { [corner(a), corner(c), corner(d)] }
    })
}

/// Where a ray straight up meets a triangle, and whether from inside its solid.
fn above(at: V3, t: &Triangle, tuning: &PlacementTuning) -> Option<(f32, bool)> {
    let r = tuning.ray_radius;
    for i in [0, 2] {
        if t.iter().all(|p| p[i] < at[i] - r) || t.iter().all(|p| p[i] > at[i] + r) {
            return None;
        }
    }
    let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
    if n[1].abs() <= 1e-3 * dot(n, n).sqrt() {
        return None;
    }
    let side = |a: V3, b: V3| ((b[2] - a[2]) * (at[0] - a[0]) - (b[0] - a[0]) * (at[2] - a[2])) * n[1].signum();
    let mut near = [at[0], at[2]];
    if (0..3).any(|i| side(t[i], t[(i + 1) % 3]) < 0.0) {
        let edge = |i: usize| {
            let (a, b) = (t[i], t[(i + 1) % 3]);
            let (x, z) = (b[0] - a[0], b[2] - a[2]);
            let k = (((at[0] - a[0]) * x + (at[2] - a[2]) * z) / (x * x + z * z).max(1e-12)).clamp(0.0, 1.0);
            let p = [a[0] + x * k, a[2] + z * k];
            ((p[0] - at[0]).powi(2) + (p[1] - at[2]).powi(2), p)
        };
        let (gap, p) = (0..3).map(edge).min_by(|a, b| a.0.total_cmp(&b.0))?;
        if gap > r * r {
            return None;
        }
        near = p;
    }
    let y = t[0][1] - (n[0] * (near[0] - t[0][0]) + n[2] * (near[1] - t[0][2])) / n[1];
    let share = (y - at[1]) / tuning.ray;
    (0.0..=1.0).contains(&share).then_some((share, n[1] > 0.0))
}

fn sub(a: V3, b: V3) -> V3 {
    std::array::from_fn(|i| a[i] - b[i])
}

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

#[cfg(test)]
mod tests {
    use super::*;

    const AXES: [V3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

    fn cube(center: V3) -> [Triangle; 12] {
        box_triangles(center, &AXES, [1.0; 3])
    }

    /// A 2 m cube at `at` against a placed one at the origin.
    fn judge(at: V3, flags: u32, placed: u32, collision: bool) -> Option<Refusal> {
        let tuning = PlacementTuning::default();
        let (own, other) = (cube(at), cube([0.0; 3]));
        let own = shrunk(&own, at, if collision { tuning.shrink } else { 1.0 });
        let mut contacts = Contacts::default();
        for (i, _) in left_out(collision).into_iter().enumerate().filter(|(_, out)| placed & out == 0) {
            contacts.hit[i] = any_touch(&own, &other, tuning.touch);
            contacts.cover[i].add(at, &other, &tuning);
            contacts.count += usize::from(i == 0 && contacts.hit[i]);
        }
        verdict(flags, collision, &contacts, &tuning)
    }

    #[test]
    fn box_faces_look_outward() {
        for t in cube([0.0; 3]) {
            let middle: V3 = std::array::from_fn(|i| (t[0][i] + t[1][i] + t[2][i]) / 3.0);
            assert!(dot(cross(sub(t[1], t[0]), sub(t[2], t[0])), middle) > 0.0, "{t:?}");
        }
    }

    #[test]
    fn pieces_stand_side_by_side_but_not_in_each_other() {
        let plain = flag::PLAIN;
        assert_eq!(judge([2.0, 0.0, 0.0], plain, plain, true), None, "wall on wall");
        assert_eq!(judge([1.98, 0.0, 0.0], plain, plain, true), None, "within the 3 percent");
        assert_eq!(judge([1.9, 0.0, 0.0], plain, plain, true), Some(Refusal::Overlap));
        assert_eq!(judge([0.0; 3], plain, plain, true), Some(Refusal::Covered), "the smaller size fits inside: the ray finds it");
        assert_eq!(judge([0.0, -5.0, 0.0], plain, plain, true), None, "under a piece is no reason");
    }

    #[test]
    fn a_piece_with_allow_collision_goes_through_the_others_only() {
        let (free, plain) = (flag::ALLOW_COLLISION, flag::PLAIN);
        assert_eq!(judge([1.0, 0.5, 0.5], free, plain, true), None);
        assert_eq!(judge([1.0, 0.5, 0.5], plain, free, true), None);
        assert_eq!(judge([1.0, 0.5, 0.5], free, free, true), Some(Refusal::Overlap));
        assert_eq!(judge([1.0, 0.5, 0.5], 0, plain, true), Some(Refusal::Overlap), "a special piece goes through nothing");
        assert_eq!(judge([1.0, 0.5, 0.5], 0, free, true), Some(Refusal::Overlap));
        assert_eq!(judge([1.0, 0.5, 0.5], plain, 0, true), Some(Refusal::Overlap));
    }

    #[test]
    fn without_the_option_pieces_may_cut_into_each_other() {
        assert_eq!(judge([1.0, 0.5, 0.5], flag::PLAIN, flag::PLAIN, false), None);
        assert_eq!(judge([0.0; 3], flag::PLAIN, flag::PLAIN, false), None);
        assert_eq!(judge([1.0, 0.5, 0.5], flag::PLAIN, 0, false), Some(Refusal::Overlap), "not into a special one");
        let object = Contacts { object: true, ..Default::default() };
        let many = Contacts { count: 51, ..Default::default() };
        let tuning = PlacementTuning::default();
        for collision in [false, true] {
            assert_eq!(verdict(flag::PLAIN, collision, &object, &tuning), Some(Refusal::Overlap));
        }
        assert_eq!(verdict(flag::PLAIN, false, &many, &tuning), Some(Refusal::Crowded));
        assert_eq!(verdict(flag::PLAIN, false, &Contacts { count: 50, ..many }, &tuning), None);
    }

    #[test]
    fn a_fourth_piece_in_one_place_is_too_many() {
        let three = [(1, 2), (2, 3), (3, 1)];
        assert!(!crowded(&three, 3) && crowded(&three, 2));
        assert!(!crowded(&[&three[..], &[(4, 1), (4, 2)]].concat(), 3), "the fourth misses one");
        assert!(crowded(&[&three[..], &[(4, 1), (2, 4), (4, 3), (4, 4)]].concat(), 3));
        assert!(!crowded(&[], 3));
    }

    #[test]
    fn the_center_must_be_in_one_volume() {
        let volume = |x: f32| OrientedBox { center: [x, 0.0, 0.0], axes: AXES, half_extents: [1.0; 3], fatness: 0.0 };
        assert!(in_bounds([50.0; 3], &[], 0.03));
        let volumes = [volume(0.0), volume(5.0)];
        assert!(in_bounds([1.02, 0.0, 0.0], &volumes, 0.03) && in_bounds([5.0, 0.9, 0.0], &volumes, 0.03));
        assert!(!in_bounds([1.05, 0.0, 0.0], &volumes, 0.03) && !in_bounds([0.0, 1.05, 0.0], &volumes, 0.03));
    }

    #[test]
    fn triangles_in_one_plane_touch_at_an_edge_only() {
        let a = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        let moved = |x: f32, y: f32| a.map(|p| [p[0] + x, p[1] + y, p[2]]);
        assert!(touches(&a, &moved(1.0, 0.0), 0.0) && touches(&a, &moved(0.5, 0.0), 0.0));
        assert!(!touches(&a, &moved(1.01, 0.0), 0.0) && !touches(&a, &moved(0.2, 0.01), 0.0));
        assert!(touches(&a, &moved(0.2, 0.01), 0.02));
        let far = [[0.8, -1.0, 0.8], [0.8, 1.0, 0.8], [0.8, 0.0, 2.0]];
        assert!(!touches(&a, &far, 0.0), "the boxes meet, the triangles do not");
    }

    #[test]
    fn the_ray_hits_the_seam_of_two_triangles() {
        let tuning = PlacementTuning::default();
        let mut cover = Cover::default();
        cover.add([0.0; 3], &cube([0.0; 3]), &tuning);
        assert_eq!(cover, Cover { outer: None, inner: Some(0.05) });
        cover.add([0.0; 3], &cube([0.0, 9.0, 0.0]), &tuning);
        assert_eq!(cover.outer, Some(0.4));
        assert!(!cover.free(tuning.ray_slack));
        let mut roof = Cover::default();
        roof.add([1.04, -5.0, 0.0], &cube([0.0; 3]), &tuning);
        assert!(roof.outer.is_some() && roof.free(tuning.ray_slack));
        let mut past = Cover::default();
        past.add([1.06, -5.0, 0.0], &cube([0.0; 3]), &tuning);
        assert_eq!(past, Cover::default());
    }
}
