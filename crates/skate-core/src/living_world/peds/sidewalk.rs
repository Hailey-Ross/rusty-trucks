//! Sidewalk routes from the road network, for the games without a navmesh (the first Skate, Skate 2). A road's walking
//! line runs outside its right edge; at a junction a ped turns the corner or crosses one road. Retail builds the same
//! kind of route from road ends and junction corners while it runs (the first Skate: `8251f5b0`, `8251e778`, `8251f788`).
//! What is proven and what is ours: docs/hails-additions/65-other-skate-games.md#walking-on-the-sidewalks

use super::super::traffic::{JunctionId, Light, RoadInput, SignalClock, ENDS};
use super::super::{Rng, Vec3};
use super::skate1_ops::{Crossing, Leg};
use std::collections::{BTreeMap, BTreeSet};

/// Distances in meters. Ours unless an address is named.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidewalkRules {
    /// How far the walking line lies outside the road's edge (`8251f788`), past its parking strip if it
    /// has one.
    pub offset: f32,
    /// Seconds a walk light must still have for a ped to start crossing (Skate 2 `82c084f8`: 3; the first Skate: none).
    pub walk_left: f32,
    /// How near a ped comes to a point before it takes the next.
    pub reached: f32,
    /// A point the ped walked past also counts within this distance.
    pub passed: f32,
    /// Curb points farther apart than this are not one corner.
    pub corner: f32,
    /// A ped this far off its way looks for the nearest sidewalk again.
    pub strayed: f32,
    /// The farthest sidewalk a ped is placed on or walks to.
    pub join: f32,
    /// Steps before a ped without a sidewalk in reach looks again.
    pub retry: u32,
    /// How fast a walking ped turns to its point, radians per second.
    pub turn_rate: f32,
    /// The waiting places at a crossing: the first one's distance from both roads (`8211e1f4`), the distance between them
    /// (`82128600`), and how many lie along the road and behind each other. Retail has 4 rows and leaves out those off
    /// its navmesh; without one the rows stay on the sidewalk.
    pub spot_first: f32,
    pub spot_step: f32,
    pub spots_along: u8,
    pub spot_rows: u8,
    /// How near a ped comes to its waiting place.
    pub spot_reached: f32,
}

impl SidewalkRules {
    pub const FIRST: Self = Self {
        offset: 1.0,
        walk_left: 0.0,
        reached: 1.2,
        passed: 3.0,
        corner: 25.0,
        strayed: 12.0,
        join: 40.0,
        retry: 60,
        turn_rate: std::f32::consts::PI,
        spot_first: 0.5,
        spot_step: 1.4,
        spots_along: 4,
        spot_rows: 2,
        spot_reached: 0.6,
    };
    pub const SECOND: Self = Self { walk_left: 3.0, ..Self::FIRST };
}

impl Default for SidewalkRules {
    fn default() -> Self {
        Self::FIRST
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Along a road.
    Side,
    Corner,
    /// Over the road at `end` of a junction; `signalled`: it has walk lights.
    Crossing { junction: JunctionId, end: u8, signalled: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub to: usize,
    pub kind: Kind,
    /// The points on the way, the last one `to` itself.
    pub points: Vec<Vec3>,
}

/// Points (a road's two ends) and the ways between them. A point's first way is the one along its road.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sidewalks {
    pub nodes: Vec<Vec3>,
    pub links: Vec<Vec<Link>>,
    pub rules: SidewalkRules,
}

/// The nearest place on a sidewalk.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub at: Vec3,
    pub distance: f32,
    from: usize,
    next: usize,
}

fn flat(a: Vec3, b: Vec3) -> f32 {
    (a[0] - b[0]).hypot(a[2] - b[2])
}

/// How far along `a` to `b` the point lies, seen from above: 0 at `a`, 1 at `b`, outside that range beyond them.
fn along(a: Vec3, b: Vec3, at: Vec3) -> f32 {
    let d = [b[0] - a[0], b[2] - a[2]];
    let l = d[0] * d[0] + d[1] * d[1];
    if l > 1e-6 { ((at[0] - a[0]) * d[0] + (at[2] - a[2]) * d[1]) / l } else { 1.0 }
}

fn on_line(a: Vec3, b: Vec3, at: Vec3) -> Vec3 {
    let t = along(a, b, at).clamp(0.0, 1.0);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// `edge` moved away from `other`, the road's other edge.
fn outside(edge: Vec3, other: Vec3, offset: f32) -> Vec3 {
    let d = flat(edge, other).max(1e-3);
    [edge[0] + (edge[0] - other[0]) / d * offset, edge[1], edge[2] + (edge[2] - other[2]) / d * offset]
}

impl Sidewalks {
    pub fn build(roads: &RoadInput) -> Self {
        Self::with_rules(roads, SidewalkRules::default())
    }

    pub fn with_rules(roads: &RoadInput, rules: SidewalkRules) -> Self {
        let mut out = Sidewalks { rules, ..Default::default() };
        // (node, end) -> the curb point of the road that arrives there, and of the one that leaves.
        let mut curbs: BTreeMap<u64, BTreeMap<u8, [Option<usize>; 2]>> = BTreeMap::new();
        for s in roads.segments.iter().filter(|s| !s.pieces.is_empty()) {
            let offset = rules.offset + s.curb_width;
            let mut line = vec![outside(s.pieces[0].right_start, s.pieces[0].left_start, offset)];
            line.extend(s.pieces.iter().map(|p| outside(p.right_end, p.left_end, offset)));
            let (start, end) = (out.nodes.len(), out.nodes.len() + 1);
            out.nodes.extend([line[0], line[line.len() - 1]]);
            let back: Vec<Vec3> = line.iter().rev().skip(1).copied().collect();
            out.links.push(vec![Link { to: end, kind: Kind::Side, points: line[1..].to_vec() }]);
            out.links.push(vec![Link { to: start, kind: Kind::Side, points: back }]);
            curbs.entry(s.to_node).or_default().entry(s.to_end).or_default()[0].get_or_insert(end);
            curbs.entry(s.from_node).or_default().entry(s.from_end).or_default()[1].get_or_insert(start);
        }
        let signalled: BTreeMap<u64, bool> = roads.junctions.iter().map(|j| (j.id.0, j.signalled)).collect();
        for (node, ends) in &curbs {
            for (&end, pair) in ends {
                if let [Some(a), Some(b)] = *pair {
                    let kind = Kind::Crossing { junction: JunctionId(*node), end, signalled: signalled.get(node).copied().unwrap_or(false) };
                    out.join(a, b, kind);
                }
                // Each curb point turns the corner to the nearest curb of another road.
                for a in pair.iter().flatten().copied() {
                    let near = ends
                        .iter()
                        .filter(|(other, _)| **other != end)
                        .flat_map(|(_, p)| p.iter().flatten().copied())
                        .map(|b| (flat(out.nodes[a], out.nodes[b]), b))
                        .min_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
                    if let Some((_, b)) = near.filter(|(d, _)| *d <= rules.corner) {
                        out.join(a, b, Kind::Corner);
                    }
                }
            }
        }
        out
    }

    fn join(&mut self, a: usize, b: usize, kind: Kind) {
        for (from, to) in [(a, b), (b, a)] {
            if !self.links[from].iter().any(|l| l.to == to) {
                let points = vec![self.nodes[to]];
                self.links[from].push(Link { to, kind, points });
            }
        }
    }

    /// Where the leg to point `next` of a way starts.
    fn start(&self, from: usize, link: usize, next: usize) -> Vec3 {
        if next == 0 { self.nodes[from] } else { self.links[from][link].points[next - 1] }
    }

    /// Waiting place `n` at a crossing's curb point `node`; the crossing leads to `over`.
    pub fn spot(&self, node: usize, over: usize, n: u8) -> Vec3 {
        let toward = |a: Vec3, b: Vec3| {
            let d = flat(a, b).max(1e-3);
            [(b[0] - a[0]) / d, (b[2] - a[2]) / d]
        };
        let (rules, c) = (&self.rules, self.nodes[node]);
        let back = toward(self.nodes[over], c);
        let road = self.links[node].first().map_or([0.0; 2], |l| toward(c, l.points[0]));
        let along = rules.spots_along.max(1);
        // The curb point already lies `offset` off the road.
        let u = rules.spot_first + rules.spot_step * f32::from(n / along) - rules.offset;
        let v = rules.spot_first + rules.spot_step * f32::from(n % along);
        [c[0] + back[0] * u + road[0] * v, c[1], c[2] + back[1] * u + road[1] * v]
    }

    /// The first free waiting place at a curb point.
    fn free(&self, node: usize, taken: &Taken) -> Option<u8> {
        (0..self.rules.spots_along * self.rules.spot_rows).find(|&n| !taken.contains(&(node, n)))
    }

    /// The nearest place on a sidewalk within reach. `height` counts the height difference as distance too; leave it
    /// off for a point whose height means nothing (a census point).
    pub fn nearest(&self, at: Vec3, height: bool) -> Option<Place> {
        let mut best: Option<Place> = None;
        for (from, links) in self.links.iter().enumerate() {
            // Both directions share one line.
            let Some(link) = links.first().filter(|l| l.kind == Kind::Side && from < l.to) else { continue };
            let mut a = self.nodes[from];
            for (next, &b) in link.points.iter().enumerate() {
                let p = on_line(a, b, at);
                let distance = flat(p, at) + if height { (p[1] - at[1]).abs() } else { 0.0 };
                if best.is_none_or(|b| distance < b.distance) {
                    best = Some(Place { at: p, distance, from, next });
                }
                a = b;
            }
        }
        best.filter(|p| p.distance <= self.rules.join)
    }
}

/// The waiting places in use, (curb point, place): what every ped [`Walker::holds`].
pub type Taken = BTreeSet<(usize, u8)>;

/// Where a ped is on its route.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Walker {
    way: Option<(usize, usize)>,
    next: usize,
    /// The ped has come near its way, so leaving it counts as straying.
    joined: bool,
    wait: u32,
    /// The places at both ends of the crossing it takes.
    spots: Option<[(usize, u8); 2]>,
    /// It has stood at the near one and crosses.
    crossing: bool,
}

/// What a ped walks to now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub target: Vec3,
    pub kind: Kind,
    /// The curb beside this leg, along a road.
    pub curb: Option<[Vec3; 2]>,
}

impl Step {
    /// The leg the ped graph reads. A ped counts as entering the crosswalk until it reaches the far curb (`8251f540`),
    /// and only a green walk light lets it go, not the warning after it (`8251f448`).
    pub fn leg(&self, clock: Option<&SignalClock>, rules: &SidewalkRules) -> Leg {
        match self.kind {
            Kind::Side | Kind::Corner => Leg::Path,
            Kind::Crossing { end, signalled, .. } => {
                // The crossed road's own cars must stand, so the light is the one of the next end.
                let walk = clock.filter(|_| signalled).map(|c| {
                    let sign = c.walk_for_end((end + 1) % ENDS as u8);
                    sign.light == Light::Green && (rules.walk_left <= 0.0 || sign.remaining > rules.walk_left)
                });
                Leg::Crosswalk(Crossing { near_side: true, walk, toward: self.target })
            }
        }
    }

    /// Inside a junction, where the graph does not send the ped off the road.
    pub fn on_intersection(&self) -> bool {
        self.kind != Kind::Side
    }
}

impl Walker {
    /// Forgets the route: the next step starts from the nearest sidewalk.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// The waiting places the ped keeps from others.
    pub fn holds(&self) -> impl Iterator<Item = (usize, u8)> {
        self.spots.into_iter().flatten()
    }

    fn goal(&self, walks: &Sidewalks, link: &Link) -> Vec3 {
        match self.spots {
            Some([near, far]) if self.crossing => walks.spot(far.0, near.0, far.1),
            Some([near, far]) => walks.spot(near.0, far.0, near.1),
            None => link.points[self.next],
        }
    }

    /// The point to walk to from `at`, `None` without a sidewalk in reach. At a junction every way but the one the ped
    /// came by is as likely as the others (`8251e778`), but a crossing needs a free waiting place at both its curbs
    /// (`8251f788`).
    pub fn step(&mut self, walks: &Sidewalks, at: Vec3, rng: &mut Rng, taken: &mut Taken) -> Option<Step> {
        let rules = &walks.rules;
        // The sidewalks may have been rebuilt since the last step.
        let known = self.way.filter(|&(from, i)| walks.links.get(from).and_then(|l| l.get(i)).is_some_and(|l| self.next < l.points.len()));
        let mut way = known;
        if let Some((from, i)) = known {
            let target = self.goal(walks, &walks.links[from][i]);
            let off = flat(on_line(walks.start(from, i, self.next), target, at), at);
            self.joined |= off <= rules.strayed * 0.5;
            if self.joined && off > rules.strayed {
                way = None;
            }
        }
        if way.is_none() {
            (self.way, self.spots) = (None, None);
            if self.wait > 0 {
                self.wait -= 1;
                return None;
            }
            let Some(place) = walks.nearest(at, true) else {
                self.wait = rules.retry;
                return None;
            };
            self.joined = place.distance <= rules.strayed * 0.5;
            let link = &walks.links[place.from][0];
            // Either direction (`8251e138`); the other one starts at the road's other end.
            (self.way, self.next) = if rng.unit() < 0.5 {
                (Some((link.to, 0)), link.points.len() - 1 - place.next)
            } else {
                (Some((place.from, 0)), place.next)
            };
        }
        // A short way may already be walked when it is taken.
        for _ in 0..4 {
            let (from, i) = self.way?;
            let link = &walks.links[from][i];
            let target = self.goal(walks, link);
            let d = flat(target, at);
            if self.spots.is_some() && !self.crossing {
                if d > rules.spot_reached {
                    break;
                }
                self.crossing = true;
                continue;
            }
            let passed = d <= rules.passed && along(walks.start(from, i, self.next), target, at) >= 1.0;
            if d > rules.reached && !passed {
                break;
            }
            if self.next + 1 < link.points.len() {
                self.next += 1;
                continue;
            }
            let here = link.to;
            self.spots = None;
            let places = |l: &Link| match l.kind {
                Kind::Crossing { .. } => Some([(here, walks.free(here, taken)?), (l.to, walks.free(l.to, taken)?)]),
                _ => None,
            };
            let open = |l: &Link| !matches!(l.kind, Kind::Crossing { .. }) || places(l).is_some();
            let ways: Vec<usize> = (0..walks.links[here].len()).filter(|&j| walks.links[here][j].to != from && open(&walks.links[here][j])).collect();
            let pick = match ways.len() {
                // A dead end: back the way it came.
                0 => walks.links[here].iter().position(|l| l.to == from)?,
                n => ways[((rng.unit() * n as f32) as usize).min(n - 1)],
            };
            (self.way, self.next, self.crossing) = (Some((here, pick)), 0, false);
            self.spots = places(&walks.links[here][pick]);
            taken.extend(self.holds());
        }
        let (from, i) = self.way?;
        let link = &walks.links[from][i];
        let kind = if self.spots.is_some() && !self.crossing { Kind::Corner } else { link.kind };
        // A road's own way (its first point is an even node) has the road on its left, the way back on its right.
        let curb = (kind == Kind::Side).then(|| {
            let (a, b) = (walks.start(from, i, self.next), link.points[self.next]);
            let l = flat(a, b).max(1e-3) * if from % 2 == 0 { 1.0 } else { -1.0 };
            let out = [(b[2] - a[2]) / l * rules.offset, (a[0] - b[0]) / l * rules.offset];
            [a, b].map(|p| [p[0] + out[0], p[1], p[2] + out[1]])
        });
        Some(Step { target: self.goal(walks, link), kind, curb })
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::traffic::{Curve, JunctionInput, PieceInput, SegmentId, SegmentInput, SignalTimings};
    use super::*;

    /// A road of two 20 m pieces, 6 m wide to the right of its center line.
    fn road(id: u64, from: (u64, u8), to: (u64, u8), a: [f32; 2], b: [f32; 2]) -> SegmentInput {
        let d = [(b[0] - a[0]) / 40.0, (b[1] - a[1]) / 40.0];
        let at = |s: f32, out: f32| [a[0] + d[0] * s - d[1] * out, 0.0, a[1] + d[1] * s + d[0] * out];
        let piece = |s: f32| PieceInput {
            end_distance: s + 20.0,
            centre: Curve::straight(at(s, 3.0), at(s + 20.0, 3.0)),
            left_start: at(s, 0.0),
            right_start: at(s, 6.0),
            left_end: at(s + 20.0, 0.0),
            right_end: at(s + 20.0, 6.0),
        };
        SegmentInput {
            id: SegmentId(id), from_node: from.0, from_end: from.1, to_node: to.0, to_end: to.1, length: 40.0, speed_limit: 14.0,
            lanes: 1, manoeuvres: 0, curb_width: 0.0, district: 0, pieces: vec![piece(0.0), piece(20.0)],
        }
    }

    /// A corner of two two-way roads at junction 1: one from the west (end 0), one to the south (end 1).
    fn town() -> Sidewalks {
        let none = || [None, None, None, None];
        Sidewalks::build(&RoadInput {
            segments: vec![
                road(1, (2, 0), (1, 0), [-50.0, 0.0], [-10.0, 0.0]),
                road(2, (1, 0), (2, 0), [-10.0, 0.0], [-50.0, 0.0]),
                road(3, (1, 1), (3, 0), [0.0, 10.0], [0.0, 50.0]),
                road(4, (3, 0), (1, 1), [0.0, 50.0], [0.0, 10.0]),
            ],
            junctions: vec![JunctionInput { id: JunctionId(1), signalled: true, speed: 14.0, approaches: none(), exits: none(), connectors: vec![] }],
        })
    }

    #[test]
    fn the_line_runs_outside_the_right_edge() {
        let walks = town();
        assert_eq!(walks.nodes[0], [-50.0, 0.0, 7.0]);
        assert_eq!(walks.links[0][0].points, [[-30.0, 0.0, 7.0], [-10.0, 0.0, 7.0]]);
    }

    #[test]
    fn a_leg_along_a_road_knows_its_curb() {
        let walks = town();
        for (way, x) in [((0, 0), -40.0), ((1, 0), -20.0)] {
            let mut w = Walker { way: Some(way), joined: true, ..Default::default() };
            let step = w.step(&walks, [x, 0.0, 7.0], &mut Rng::new(1), &mut Taken::new()).unwrap();
            assert_eq!(step.curb.unwrap().map(|p| p[2]), [6.0; 2], "road 1's right edge");
        }
    }

    #[test]
    fn a_junction_has_crossings_and_corners() {
        let walks = town();
        // Road 1 arrives at node point 1; road 2 leaves from point 2, over the same road.
        let over = walks.links[1].iter().find(|l| l.to == 2).unwrap();
        assert_eq!(over.kind, Kind::Crossing { junction: JunctionId(1), end: 0, signalled: true });
        // The inner corner of the two roads.
        let corner = walks.links[1].iter().find(|l| l.kind == Kind::Corner).unwrap();
        assert!(flat(walks.nodes[1], walks.nodes[corner.to]) < 8.0, "{:?}", walks.nodes[corner.to]);
    }

    #[test]
    fn a_ped_walks_on_and_never_leaves_the_lines() {
        let walks = town();
        for seed in 0..20 {
            let (mut w, mut rng, mut at) = (Walker::default(), Rng::new(seed), [-29.0, 0.0, 6.0]);
            let (mut walked, mut seen) = (0.0, std::collections::BTreeSet::new());
            for _ in 0..4000 {
                let step = w.step(&walks, at, &mut rng, &mut Taken::new()).unwrap();
                seen.insert(step.target.map(|v| v as i32));
                let d = flat(step.target, at).max(1e-3);
                let go = d.min(0.1);
                at = [at[0] + (step.target[0] - at[0]) / d * go, 0.0, at[2] + (step.target[2] - at[2]) / d * go];
                walked += go;
            }
            assert!(walked > 390.0 && seen.len() >= 6, "seed {seed}: {walked} m, {} points", seen.len());
        }
    }

    #[test]
    fn peds_wait_at_places_of_their_own() {
        let walks = town();
        // Point 1 is the curb of road 1 at the junction, at (-10, 7); road 1 runs west from there and point 2 is across.
        assert_eq!(walks.spot(1, 2, 0), [-10.5, 0.0, 6.5]);
        assert_eq!(walks.spot(1, 2, 1), [-11.9, 0.0, 6.5]);
        assert_eq!(walks.spot(1, 2, 4), [-10.5, 0.0, 7.9]);
        let over = walks.links[1].iter().position(|l| l.to == 2).unwrap();
        let (mut taken, mut targets) = (Taken::new(), BTreeSet::new());
        let all = usize::from(walks.rules.spots_along * walks.rules.spot_rows);
        for seed in 0..200 {
            let mut w = Walker { way: Some((0, 0)), next: 1, joined: true, ..Default::default() };
            let step = w.step(&walks, walks.nodes[1], &mut Rng::new(seed), &mut taken).unwrap();
            if w.way == Some((1, over)) {
                assert_eq!(w.holds().count(), 2);
                let near = walks.spot(1, 2, w.spots.unwrap()[0].1);
                assert!(targets.insert(near.map(|v| (v * 10.0) as i32)), "two peds at one place");
                // It goes to its place first, then over the road to the place it keeps there.
                if flat(near, walks.nodes[1]) > walks.rules.spot_reached {
                    assert_eq!((step.target, step.kind), (near, Kind::Corner));
                }
                let step = w.step(&walks, near, &mut Rng::new(seed), &mut taken).unwrap();
                assert!(matches!(step.kind, Kind::Crossing { .. }) && step.target[2] < 0.0);
            }
        }
        // Once both curbs are full nobody else takes the crossing.
        assert_eq!((targets.len(), taken.len()), (all, 2 * all));
    }

    #[test]
    fn a_map_without_roads_gives_no_step() {
        let walks = Sidewalks::build(&RoadInput { segments: vec![], junctions: vec![] });
        assert_eq!(Walker::default().step(&walks, [0.0; 3], &mut Rng::new(1), &mut Taken::new()), None);
    }

    #[test]
    fn a_point_in_the_road_moves_to_its_nearer_sidewalk() {
        let walks = town();
        let near = walks.nearest([-25.0, 0.0, 2.0], true).unwrap();
        assert_eq!((near.at, near.distance), ([-25.0, 0.0, 7.0], 5.0));
        assert_eq!(walks.nearest([-25.0, 0.0, -2.0], true).unwrap().at, [-25.0, 0.0, -7.0]);
        // A census point carries another height; it only counts when asked for.
        assert_eq!(walks.nearest([-25.0, 60.0, 2.0], false).unwrap().at, [-25.0, 0.0, 7.0]);
        assert_eq!(walks.nearest([-25.0, 60.0, 2.0], true), None);
        assert_eq!(walks.nearest([500.0, 0.0, 0.0], false), None);
    }

    #[test]
    fn a_ped_takes_either_direction_from_where_it_stands() {
        let walks = town();
        let mut targets = std::collections::BTreeSet::new();
        for seed in 0..32 {
            let step = Walker::default().step(&walks, [-25.0, 0.0, 7.0], &mut Rng::new(seed), &mut Taken::new()).unwrap();
            assert_eq!(step.kind, Kind::Side);
            targets.insert(step.target[0] as i32);
        }
        assert_eq!(targets.into_iter().collect::<Vec<_>>(), [-30, -10]);
    }

    #[test]
    fn a_ped_pushed_off_its_way_takes_the_nearest_sidewalk() {
        let walks = town();
        let (mut w, mut rng) = (Walker::default(), Rng::new(3));
        w.step(&walks, [-25.0, 0.0, 7.0], &mut rng, &mut Taken::new()).unwrap();
        // The road to the south: its east side is at x = -7, its west side at x = 7.
        let step = w.step(&walks, [8.0, 0.0, 40.0], &mut rng, &mut Taken::new()).unwrap();
        assert_eq!((step.target[0].abs(), step.kind), (7.0, Kind::Side));
        assert!(step.target[2] >= 30.0);
        // Out of reach it has no way, and it looks again only after a while.
        assert_eq!(w.step(&walks, [500.0, 0.0, 0.0], &mut rng, &mut Taken::new()), None);
        assert_eq!(w.step(&walks, [8.0, 0.0, 40.0], &mut rng, &mut Taken::new()), None);
        assert!((0..=walks.rules.retry).any(|_| w.step(&walks, [8.0, 0.0, 40.0], &mut rng, &mut Taken::new()).is_some()));
    }

    #[test]
    fn the_way_runs_outside_a_parking_strip() {
        let mut r = road(1, (2, 0), (1, 0), [-50.0, 0.0], [-10.0, 0.0]);
        r.curb_width = 4.0;
        let walks = Sidewalks::build(&RoadInput { segments: vec![r], junctions: vec![] });
        assert_eq!(walks.nodes, [[-50.0, 0.0, 11.0], [-10.0, 0.0, 11.0]]);
    }

    #[test]
    fn a_point_just_missed_counts_as_reached() {
        let walks = town();
        let mut w = Walker { way: Some((0, 0)), next: 0, joined: true, ..Default::default() };
        let step = w.step(&walks, [-29.0, 0.0, 9.0], &mut Rng::new(1), &mut Taken::new()).unwrap();
        assert_eq!(step.target, [-10.0, 0.0, 7.0]);
    }

    #[test]
    fn a_crossing_waits_for_the_green_walk_light() {
        let over = |signalled| Step { target: [1.0, 0.0, 2.0], kind: Kind::Crossing { junction: JunctionId(1), end: 0, signalled }, curb: None };
        let walk_by = |rules: &SidewalkRules, step: Step, clock: Option<&SignalClock>| match step.leg(clock, rules) {
            Leg::Crosswalk(c) => {
                assert!(c.near_side && c.toward == step.target);
                c.walk
            }
            leg => panic!("{leg:?}"),
        };
        let walk = |step: Step, clock: Option<&SignalClock>| walk_by(&SidewalkRules::FIRST, step, clock);
        let mut late = 0u32;
        let mut clock = SignalClock::new(SignalTimings { green: 12.0, amber: 2.0, all_red: 2.0, walk_split: 0.4 });
        let (mut lights, mut ticks) = (std::collections::BTreeSet::new(), [0u32; 2]);
        for _ in 0..32 * 60 {
            clock.tick(&mut Vec::new());
            let go = walk(over(true), Some(&clock)).unwrap();
            lights.insert(go);
            ticks[usize::from(go)] += 1;
            late += u32::from(go && walk_by(&SidewalkRules::SECOND, over(true), Some(&clock)) == Some(false));
            // The cars of the crossed road never have green while the ped may go.
            assert!(!go || clock.controller_for_end(0).car().light == Light::Red);
        }
        assert_eq!(lights.len(), 2);
        // 7.2 s of a 32 s round.
        assert!((ticks[1] as f32 / 60.0 - 7.2).abs() < 0.2, "{ticks:?}");
        // In Skate 2 nobody starts to cross in the last 3 s of it.
        assert!((late as f32 / 60.0 - 3.0).abs() < 0.1, "{late}");
        assert_eq!(walk(over(false), Some(&clock)), None);
        assert_eq!(walk(over(true), None), None);
        assert_eq!(Step { target: [0.0; 3], kind: Kind::Side, curb: None }.leg(Some(&clock), &SidewalkRules::SECOND), Leg::Path);
    }
}
