//! Object Dropper snapping: how a held building piece's snap points find another piece's, and where that puts the piece.
//! Details: docs/hails-additions/27-dynamic-props.md#piece-snapping

type V3 = [f32; 3];

/// Retail values (82871330, 8286E720, 8286E7F8, 8286F2E0, 8288A5E0); a mod may change them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapTuning {
    /// Farthest a match may pull a piece, m (field B0C05776CE3E2630).
    pub reach: f32,
    /// Two points match when they face each other within this, degrees (field 31255295B85ECC39).
    pub facing_deg: f32,
    /// Score weight of a pair whose `advance` flags agree (0x8208E9D8); any other pair weighs 1.
    pub alike_weight: f32,
    /// Spacing of the positions along a face, m (0x821814A0).
    pub grid: f32,
    /// How far a face reaches past its outer points, m (0x82099920).
    pub edge: f32,
    /// An `advance` point with at most this much vertical facing takes no face without the flag (0x820641A8).
    pub level: f32,
    /// How far around the held piece's box points are gathered, m (0x821814A0).
    pub gather: f32,
}

impl Default for SnapTuning {
    fn default() -> Self {
        Self { reach: 1.5, facing_deg: 45.0, alike_weight: 0.025, grid: 0.75, edge: 0.005, level: 0.1, gather: 0.75 }
    }
}

/// Columns x, y, z and a position. A snap point's z faces out of its piece.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub axes: [V3; 3],
    pub position: V3,
}

impl Pose {
    fn direction(&self, v: V3) -> V3 {
        std::array::from_fn(|i| self.axes[0][i] * v[0] + self.axes[1][i] * v[1] + self.axes[2][i] * v[2])
    }

    pub fn point(&self, v: V3) -> V3 {
        add(self.direction(v), self.position)
    }

    fn local(&self, p: V3) -> V3 {
        let d = sub(p, self.position);
        self.axes.map(|a| dot(a, d))
    }

    pub fn of(&self, inner: &Pose) -> Pose {
        Pose { axes: inner.axes.map(|a| self.direction(a)), position: self.point(inner.position) }
    }

    fn at(self, position: V3) -> Pose {
        Pose { position, ..self }
    }
}

/// One exported snap point (`object-dropper.snaps.json`) in the piece's model frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapPoint {
    /// Points of one face share a group; 0 stands alone.
    pub group: u8,
    pub pose: Pose,
}

/// A piece's points sorted into single points and faces, in the model frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SnapShape {
    singles: Vec<(Pose, bool)>,
    faces: Vec<Face>,
    /// The recipe's `AdvanceSnap`.
    advance: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Face {
    frame: Pose,
    points: Vec<V3>,
    corners: Vec<[f32; 2]>,
    start: [f32; 2],
    low: [f32; 2],
    high: [f32; 2],
}

fn add(a: V3, b: V3) -> V3 {
    std::array::from_fn(|i| a[i] + b[i])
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
fn neg(a: V3) -> V3 {
    a.map(|v| -v)
}
fn unit(a: V3) -> V3 {
    let n = dot(a, a).sqrt();
    if n > 0.0 { a.map(|v| v / n) } else { a }
}
fn rounded(v: f32, step: f32) -> f32 {
    step * (v / step + 0.5).floor()
}

/// `82871A30`: the outline of up to four face positions, from the lowest one around.
fn outline(points: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let mut start = 0;
    for (i, p) in points.iter().enumerate() {
        if p[1] < points[start][1] {
            start = i;
        }
    }
    let (mut out, mut at, mut heading) = (vec![points[start]], start, [1.0_f32, 0.0]);
    while out.len() < points.len() {
        let mut best: Option<(f32, usize)> = None;
        for (i, p) in points.iter().enumerate() {
            let d = [p[0] - points[at][0], p[1] - points[at][1]];
            if i == at || d == [0.0; 2] {
                continue;
            }
            let angle = (heading[0] * d[1] - heading[1] * d[0]).atan2(heading[0] * d[0] + heading[1] * d[1]);
            if angle >= 0.0 && best.is_none_or(|(a, _)| angle < a) {
                best = Some((angle, i));
            }
        }
        let Some((_, next)) = best.filter(|(_, i)| *i != start) else { break };
        heading = [points[next][0] - points[at][0], points[next][1] - points[at][1]];
        at = next;
        out.push(points[at]);
    }
    out
}

impl SnapShape {
    /// `82865230`: the first point of a group gives its face the frame, and only its first four positions count (82871330).
    pub fn new(points: &[SnapPoint], advance: bool, tuning: &SnapTuning) -> Self {
        let mut shape = Self { advance, ..Default::default() };
        let mut groups: Vec<(u8, Vec<Pose>)> = Vec::new();
        for p in points {
            if p.group == 0 {
                shape.singles.push((p.pose, advance && p.pose.axes[2][1].abs() <= tuning.level));
            } else if let Some((_, found)) = groups.iter_mut().find(|(g, _)| *g == p.group) {
                found.push(p.pose);
            } else {
                groups.push((p.group, vec![p.pose]));
            }
        }
        for (_, mut poses) in groups {
            poses.truncate(4);
            let frame = poses[0];
            let points: Vec<V3> = poses.iter().map(|p| p.position).collect();
            let flat: Vec<[f32; 2]> = points.iter().map(|p| {
                let q = frame.local(*p);
                [rounded(q[0], tuning.grid), rounded(q[1], tuning.grid)]
            }).collect();
            let low: [f32; 2] = std::array::from_fn(|i| flat.iter().map(|p| p[i]).fold(f32::INFINITY, f32::min));
            let high: [f32; 2] = std::array::from_fn(|i| flat.iter().map(|p| p[i]).fold(f32::NEG_INFINITY, f32::max));
            shape.faces.push(Face {
                frame, points, corners: outline(&flat), start: low,
                low: low.map(|v| v - tuning.edge), high: high.map(|v| v + tuning.edge),
            });
        }
        shape
    }

    pub fn is_empty(&self) -> bool {
        self.singles.is_empty() && self.faces.is_empty()
    }
}

/// A piece in the world.
#[derive(Clone, Copy, Debug)]
pub struct Placed<'a> {
    pub shape: &'a SnapShape,
    pub pose: Pose,
}

/// The held point and the target point it goes to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapMatch {
    pub held: Pose,
    pub target: Pose,
}

struct Search<'a> {
    tuning: &'a SnapTuning,
    best: f32,
    found: Option<SnapMatch>,
}

impl Search<'_> {
    fn weight(&self, alike: bool) -> f32 {
        if alike { self.tuning.alike_weight } else { 1.0 }
    }

    /// `8286F258`: the held point looks at the target's back, strictly within the angle.
    fn faces(&self, held: V3, target: V3) -> bool {
        dot(unit(held), neg(unit(target))).clamp(-1.0, 1.0).acos() < self.tuning.facing_deg.to_radians()
    }

    /// `8286E880`: takes the pair when it beats the best score and stays in reach.
    fn take(&mut self, from: V3, to: V3, alike: bool) -> bool {
        let d = sub(from, to);
        let d2 = dot(d, d);
        let score = self.weight(alike) * d2;
        if score >= self.best || d2 >= self.tuning.reach * self.tuning.reach {
            return false;
        }
        self.best = score;
        true
    }

    /// `8286EA48`: the spot of `face` (world frame `frame`) nearest to `p`, on its corners or its grid.
    fn on_face(&mut self, p: V3, alike: bool, face: &Face, frame: &Pose, corners: bool) -> Option<V3> {
        let q = frame.local(p);
        let w = self.weight(alike);
        if w * q[2] * q[2] >= self.best || q[2].abs() >= self.tuning.reach {
            return None;
        }
        let spot = if corners {
            let mut near = self.best;
            let mut spot = None;
            for c in &face.corners {
                let score = w * ((c[0] - q[0]).powi(2) + (c[1] - q[1]).powi(2));
                if score < near {
                    (near, spot) = (score, Some(*c));
                }
            }
            spot?
        } else {
            let c = [rounded(q[0], self.tuning.grid), rounded(q[1], self.tuning.grid)];
            if (0..2).any(|i| c[i] <= face.low[i] || c[i] >= face.high[i]) {
                return None;
            }
            c
        };
        let to = frame.point([spot[0], spot[1], 0.0]);
        self.take(p, to, alike).then_some(to)
    }
}

/// A face's box in the world, grown by `reach`, holds `p` (8286E7F8).
fn near(points: &[V3], pose: &Pose, p: V3, reach: f32) -> bool {
    (0..3).all(|i| {
        let (low, high) = bounds(points, pose, i);
        p[i] >= low - reach && p[i] <= high + reach
    })
}

fn bounds(points: &[V3], pose: &Pose, axis: usize) -> (f32, f32) {
    points.iter().map(|q| pose.point(*q)[axis]).fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)))
}

/// The best pair between the pieces in hand and the points of `targets` inside `area`, lowest and highest corner (8286F2E0,
/// 8286FC40); the first of equal ones wins. Plain faces meet at their corners, with `fine` on the whole grid; pieces with
/// `AdvanceSnap` always use the grid and do not snap at all with `fine` (8288A5E0).
pub fn find(held: &[Placed], targets: &[Placed], area: &[V3; 2], fine: bool, tuning: &SnapTuning) -> Option<SnapMatch> {
    let plain = held.iter().any(|h| !h.shape.advance);
    if fine && !plain {
        return None;
    }
    let mut s = Search { tuning, best: tuning.reach, found: None };
    for target in targets {
        let only_corners = !fine && plain && !target.shape.advance;
        let near = Target::new(target, area);
        for held in held {
            search(&mut s, held, &near, only_corners);
        }
    }
    s.found
}

/// A target piece's points and faces in the world that touch the area (8287D118).
struct Target<'a> {
    placed: &'a Placed<'a>,
    singles: Vec<(Pose, bool)>,
    faces: Vec<(&'a Face, Pose)>,
}

impl<'a> Target<'a> {
    fn new(placed: &'a Placed<'a>, area: &[V3; 2]) -> Self {
        let touches = |i: usize, low: f32, high: f32| low <= area[1][i] && high >= area[0][i];
        let singles = placed.shape.singles.iter().map(|(p, level)| (placed.pose.of(p), *level));
        let faces = placed.shape.faces.iter().map(|f| (f, placed.pose.of(&f.frame)));
        Self {
            placed,
            singles: singles.filter(|(p, _)| (0..3).all(|i| touches(i, p.position[i], p.position[i]))).collect(),
            faces: faces.filter(|(f, _)| (0..3).all(|i| {
                let (low, high) = bounds(&f.points, &placed.pose, i);
                touches(i, low, high)
            })).collect(),
        }
    }
}

fn search(s: &mut Search, held: &Placed, near_by: &Target, only_corners: bool) {
    let (tuning, target) = (s.tuning, near_by.placed);
    let alike = held.shape.advance == target.shape.advance;
    for (point, level) in &held.shape.singles {
        let a = held.pose.of(point);
        for (b, _) in &near_by.singles {
            let b = *b;
            if s.faces(a.axes[2], b.axes[2]) && s.take(a.position, b.position, alike) {
                s.found = Some(SnapMatch { held: a, target: b });
            }
        }
        for (face, frame) in &near_by.faces {
            if (*level && !target.shape.advance) || !near(&face.points, &target.pose, a.position, tuning.reach) || !s.faces(a.axes[2], frame.axes[2]) {
                continue;
            }
            if let Some(to) = s.on_face(a.position, alike, face, frame, only_corners) {
                s.found = Some(SnapMatch { held: a, target: frame.at(to) });
            }
        }
    }
    for face in &held.shape.faces {
        let frame = held.pose.of(&face.frame);
        for (b, level) in &near_by.singles {
            let b = *b;
            if (*level && !held.shape.advance) || !near(&face.points, &held.pose, b.position, tuning.reach) || !s.faces(frame.axes[2], b.axes[2]) {
                continue;
            }
            if let Some(from) = s.on_face(b.position, alike, face, &frame, only_corners) {
                s.found = Some(SnapMatch { held: frame.at(from), target: b });
            }
        }
        for (other, to_frame) in &near_by.faces {
            let apart = (0..3).any(|i| {
                let (a, b) = (bounds(&face.points, &held.pose, i), bounds(&other.points, &target.pose, i));
                a.0 - tuning.reach > b.1 || b.0 > a.1 + tuning.reach
            });
            if apart || !s.faces(frame.axes[2], to_frame.axes[2]) {
                continue;
            }
            for spot in spots(face, only_corners, tuning) {
                let from = frame.point([spot[0], spot[1], 0.0]);
                if let Some(to) = s.on_face(from, alike, other, to_frame, only_corners) {
                    s.found = Some(SnapMatch { held: frame.at(from), target: to_frame.at(to) });
                }
            }
        }
    }
}

/// The positions a held face tries (8286F018, 8286EE98).
fn spots(face: &Face, corners: bool, tuning: &SnapTuning) -> Vec<[f32; 2]> {
    if corners {
        return face.corners.clone();
    }
    let step = |i: usize| {
        let count = ((face.high[i] - face.start[i]) / tuning.grid).max(0.0) as usize;
        (0..=count).map(move |n| face.start[i] + n as f32 * tuning.grid).filter(move |v| *v < face.high[i])
    };
    step(0).flat_map(|x| step(1).map(move |y| [x, y])).collect()
}

/// `828710B8`, `82870208`: the held piece's pose with its point on the target, z against z and its y on the target's
/// nearest x or y.
pub fn snapped(pose: &Pose, m: &SnapMatch) -> Pose {
    let z = neg(m.target.axes[2]);
    let (by_x, by_y) = (dot(m.held.axes[1], m.target.axes[0]), dot(m.held.axes[1], m.target.axes[1]));
    let (axis, sign) = if by_y.abs() > by_x.abs() { (m.target.axes[1], by_y) } else { (m.target.axes[0], by_x) };
    let y = if sign >= 0.0 { axis } else { neg(axis) };
    let to = Pose { axes: [cross(y, z), y, z], position: m.target.position };
    let turn = |v: V3| to.direction(m.held.axes.map(|a| dot(a, v)));
    let axes = pose.axes.map(turn);
    let z = unit(axes[2]);
    let x = unit(cross(axes[1], z));
    Pose { axes: [x, cross(z, x), z], position: add(to.position, turn(sub(pose.position, m.held.position))) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORLD: [V3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    const BACK: [V3; 3] = [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]];

    fn point(group: u8, axes: [V3; 3], position: V3) -> SnapPoint {
        SnapPoint { group, pose: Pose { axes, position } }
    }

    fn at(position: V3) -> Pose {
        Pose { axes: WORLD, position }
    }

    /// A 3 x 1.5 x 3 m block: one face at z = 1.5 looking out along +z, one at z = -1.5 along -z.
    fn block(advance: bool) -> SnapShape {
        let face = |group, axes, z: f32| [[-1.5, 0.0], [1.5, 0.0], [1.5, 1.5], [-1.5, 1.5]].map(|[x, y]| point(group, axes, [x, y, z]));
        SnapShape::new(&[face(1, WORLD, 1.5), face(2, BACK, -1.5)].concat(), advance, &SnapTuning::default())
    }

    const EVERYWHERE: [V3; 2] = [[-1e6; 3], [1e6; 3]];

    fn find(held: &Placed, targets: &[Placed], fine: bool, tuning: &SnapTuning) -> Option<SnapMatch> {
        super::find(&[*held], targets, &EVERYWHERE, fine, tuning)
    }

    fn close(a: V3, b: V3) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-4)
    }

    #[test]
    fn a_block_snaps_flush_to_its_neighbor_and_keeps_its_place_along_the_grid() {
        let t = SnapTuning::default();
        let shape = block(false);
        let fixed = [Placed { shape: &shape, pose: at([0.0; 3]) }];
        for (from, to) in [([0.1, 0.05, 3.4], [0.0, 0.0, 3.0]), ([0.8, 0.0, 3.2], [0.75, 0.0, 3.0])] {
            let held = Placed { shape: &shape, pose: at(from) };
            let m = find(&held, &fixed, true, &t).unwrap();
            let pose = snapped(&held.pose, &m);
            assert!(close(pose.position, to), "{from:?} -> {:?}", pose.position);
            assert!((0..3).all(|i| close(pose.axes[i], WORLD[i])));
        }
        let held = Placed { shape: &shape, pose: at([0.6, 0.0, 3.2]) };
        let corner = snapped(&held.pose, &find(&held, &fixed, false, &t).unwrap());
        assert!(close(corner.position, [0.0, 0.0, 3.0]), "corners only: {:?}", corner.position);
        let short = [[-9.0, -9.0, 1.6], [9.0; 3]];
        assert!(super::find(&[held], &fixed, &short, false, &t).is_none(), "the face is outside the area");
    }

    #[test]
    fn a_piece_with_the_flag_on_either_side_uses_the_grid() {
        let t = SnapTuning::default();
        let (plain, rail) = (block(false), block(true));
        for (held, target, fine, to) in [(&plain, &rail, false, Some(0.75)), (&rail, &plain, false, Some(0.75)), (&rail, &rail, false, Some(0.75)),
            (&plain, &plain, false, Some(0.0)), (&plain, &plain, true, Some(0.75)), (&rail, &plain, true, None)] {
            let held = Placed { shape: held, pose: at([0.6, 0.0, 3.2]) };
            let m = find(&held, &[Placed { shape: target, pose: at([0.0; 3]) }], fine, &t);
            let x = m.map(|m| snapped(&held.pose, &m).position[0]);
            assert!(x.is_none() == to.is_none() && x.zip(to).is_none_or(|(x, to)| (x - to).abs() < 1e-4), "{x:?} {to:?} fine {fine}");
        }
    }

    #[test]
    fn far_or_badly_turned_pieces_stay_free() {
        let t = SnapTuning::default();
        let shape = block(false);
        let fixed = [Placed { shape: &shape, pose: at([0.0; 3]) }];
        assert!(find(&Placed { shape: &shape, pose: at([0.0, 0.0, 4.6]) }, &fixed, false, &t).is_none(), "1.6 m away");
        let one = |axes| SnapShape::new(&[point(0, axes, [0.0; 3])], false, &t);
        let (target, turn) = (one(WORLD), |deg: f32| {
            let (s, c) = deg.to_radians().sin_cos();
            [[-c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, -c]]
        });
        let fixed = [Placed { shape: &target, pose: at([0.0; 3]) }];
        for (deg, snaps) in [(0.0, true), (44.0, true), (46.0, false), (180.0, false)] {
            let held = one(turn(deg));
            assert_eq!(find(&Placed { shape: &held, pose: at([0.0, 0.0, 0.5]) }, &fixed, false, &t).is_some(), snaps, "{deg} degrees");
        }
    }

    #[test]
    fn a_turned_piece_lines_up_with_the_nearest_quarter_turn() {
        let t = SnapTuning::default();
        let (s, c) = 80.0_f32.to_radians().sin_cos();
        let (target, held) = (SnapShape::new(&[point(0, WORLD, [0.0; 3])], false, &t), SnapShape::new(&[point(0, BACK, [0.0, 0.0, -1.0])], false, &t));
        let pose = Pose { axes: [[c, s, 0.0], [-s, c, 0.0], [0.0, 0.0, 1.0]], position: [0.0, 0.0, 1.3] };
        let m = find(&Placed { shape: &held, pose }, &[Placed { shape: &target, pose: at([0.0; 3]) }], false, &t).unwrap();
        let got = snapped(&pose, &m);
        assert!(close(got.position, [0.0, 0.0, 1.0]) && close(got.axes[0], [0.0, 1.0, 0.0]) && close(got.axes[1], [-1.0, 0.0, 0.0]), "{got:?}");
    }

    #[test]
    fn pieces_of_the_same_kind_win_over_closer_ones_and_the_first_of_equals_stays() {
        let t = SnapTuning::default();
        let one = |advance| SnapShape::new(&[point(0, WORLD, [0.0; 3])], advance, &t);
        let (rail, plain) = (one(true), one(false));
        let held = SnapShape::new(&[point(0, BACK, [0.0; 3])], true, &t);
        let held = Placed { shape: &held, pose: at([0.0; 3]) };
        let find = |targets: &[Placed]| find(&held, targets, false, &t).map(|m| m.target.position);
        let (a, b) = (Placed { shape: &plain, pose: at([0.2, 0.0, 0.0]) }, Placed { shape: &rail, pose: at([1.0, 0.0, 0.0]) });
        assert_eq!(find(&[a, b]), Some([1.0, 0.0, 0.0]));
        assert_eq!(find(&[Placed { shape: &plain, pose: at([1.3, 0.0, 0.0]) }]), None, "unlike pieces let go at 1.22 m");
        assert_eq!(find(&[b, Placed { shape: &rail, pose: at([-1.0, 0.0, 0.0]) }]), Some([1.0, 0.0, 0.0]));
        let face = block(false);
        assert_eq!(find(&[Placed { shape: &face, pose: at([0.0, 0.0, -1.5]) }]), None, "a level rail end takes no plain face");
    }

    #[test]
    fn an_outline_keeps_the_four_corners_once() {
        let square = [[0.0, 0.0], [1.5, 0.0], [1.5, 1.5], [0.0, 1.5]];
        assert_eq!(outline(&square), square);
        assert_eq!(outline(&[[1.0, 1.0]]), [[1.0, 1.0]]);
    }
}
