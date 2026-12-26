//! RenderWare GP cylinder (volume type 5): maximum feature, interval and the
//! cylinder separating-direction search.
//!
//! TU3: GP image 82ADB780 (axis = frame row 2 at +0x10 and +0x40, row 1 at
//! +0x20, row 0 at +0x30, half height +0x70, radius +0x74, fatness +0x80, one
//! face normal and one edge direction), GP methods table 82FD58BC (feature
//! 82ADA958, intervals 82ADB4B0 / 82ADB608). The bodies follow the RW
//! structure of b5-decomp `GPCylinder.cpp` and `SeparatingDirection.cpp`
//! (FindBestSepDirWithCylinder, its candidate builder and evaluator,
//! RimToEdge, RimToRim, AddRimToRimCandidates, AddAxisToEdgeCandidate).
//! Pair dispatch: a cylinder as the first volume uses the search as is, as the
//! second volume with the operands swapped and the direction negated.

use super::{MaximumFeature, PrimitiveKind, prism_math::*, project_directions};
use crate::physics::reciprocal_sqrt::estimate;

const FLT_MIN: f32 = f32::MIN_POSITIVE;
const CAP_COSINE: f32 = 0.999_800_03;
const SIDE_COSINE: f32 = 0.02;
const OCTAGON_DIAGONAL: f32 = 0.707_106_77;
const RIM_TOLERANCE_SCALE: f32 = 1.0e-7;

fn add(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] + b[i])
}
fn neg(a: V) -> V {
    a.map(|v| -v)
}
fn splat(s: f32) -> V {
    [s; 4]
}
fn rsqrt_once(x: f32) -> f32 {
    let r = estimate(x);
    (r * 0.5).mul_add((-x).mul_add(r * r, 1.0), r)
}
fn guarded_length(squared: f32) -> f32 {
    if squared == 0.0 { 0.0 } else { squared * inverse_length(squared) }
}
fn reject(v: V, axis: V) -> V {
    sub(v, scale(axis, dot(v, axis)))
}
fn rim_radial(v: V) -> V {
    let squared = dot(v, v);
    let r = rsqrt_once(squared);
    if squared >= FLT_MIN { scale(v, r * r) } else { scale(v, r) }
}
fn rim_point(v: V, radius: f32, center: V) -> V {
    madd(rim_radial(v), radius, center)
}

fn dimensions(gp: &[u32; 48]) -> (f32, f32) {
    (f32::from_bits(gp[28]), f32::from_bits(gp[29]))
}

/// GetInterval / GetIntervals: center +- (half height |a.d| + radius sqrt|1 - (a.d)^2|).
pub(super) fn cylinder_interval(gp: &[u32; 48], direction: V) -> (f32, f32) {
    let center = dot(load(gp, 0), direction);
    let axis = dot(load(gp, 16), direction);
    let sine = guarded_length((1.0 - axis * axis).abs());
    let (half_height, radius) = dimensions(gp);
    let projection = half_height.mul_add(axis.abs(), radius * sine).abs();
    (center - projection, projection + center)
}

/// GetMaximumFeature: an octagon cap face (8 edges) when the direction is
/// within the cap cosine of the axis, the side line (1 edge) when it is within
/// the side cosine of perpendicular, else the rim point.
pub fn cylinder_maximum_feature(
    gp: &[u32; 48],
    mode: u32,
    direction: [u32; 4],
    output: &mut MaximumFeature,
) {
    let position = load(gp, 0);
    let x_axis = load(gp, 12);
    let y_axis = load(gp, 8);
    let z_axis = load(gp, 4);
    let d = direction.map(f32::from_bits);
    let local = [dot(x_axis, d), dot(y_axis, d), dot(z_axis, d), 0.0];
    let (half_height, radius) = dimensions(gp);
    let local_z = local[2];
    let normal;
    let mut point = load(output, 136);
    let edges;
    if local_z.abs() > CAP_COSINE {
        let up = [0.0, 0.0, 1.0, 0.0];
        let mut z = half_height;
        let mut ccw = mode != 0;
        normal = if local_z < 0.0 {
            ccw = !ccw;
            z = -z;
            neg(up)
        } else {
            up
        };
        let diagonal = radius * OCTAGON_DIAGONAL;
        let octagon = [
            [0.0, radius, z, 0.0],
            [diagonal, diagonal, z, 0.0],
            [radius, 0.0, z, 0.0],
            [diagonal, -diagonal, z, 0.0],
            [0.0, -radius, z, 0.0],
            [-diagonal, -diagonal, z, 0.0],
            [-radius, 0.0, z, 0.0],
            [-diagonal, diagonal, z, 0.0],
        ];
        for i in 0..8 {
            let (base, edge, wall) = if ccw {
                let base = octagon[7 - i];
                let edge = sub(octagon[(14 - i) & 7], base);
                (base, edge, cross(edge, up))
            } else {
                let base = octagon[i];
                let edge = sub(octagon[(i + 1) & 7], base);
                (base, edge, cross(up, edge))
            };
            let length = guarded_length(dot(edge, edge));
            let inverse = reciprocal(length);
            let offset = 4 + i * 16;
            store(output, offset, base);
            store(output, offset + 4, scale(edge, inverse));
            store(output, offset + 8, scale(wall, inverse));
            store(output, offset + 12, splat(length));
        }
        edges = 8;
    } else if local_z.abs() <= SIDE_COSINE {
        let unit = scale(local, inverse_length(dot(local, local)));
        let mut top = scale(unit, radius);
        top[2] = half_height;
        let mut bottom = top;
        bottom[2] = -half_height;
        let up = sub(top, bottom);
        let down = sub(bottom, top);
        store(output, 4, top);
        store(output, 8, scale(down, inverse_length(dot(down, down))));
        store(output, 16, splat(guarded_length(dot(up, up))));
        normal = local;
        edges = 1;
    } else {
        let mut radial = local;
        radial[2] = 0.0;
        let mut rim = scale(scale(radial, inverse_length(dot(radial, radial))), radius);
        rim[2] = if local_z < 0.0 { -half_height } else { half_height };
        normal = local;
        point = rim;
        edges = 0;
    }
    let rotate = |v: V| madd(z_axis, v[2], madd(y_axis, v[1], scale(x_axis, v[0])));
    let place = |v: V| madd(z_axis, v[2], madd(y_axis, v[1], madd(x_axis, v[0], position)));
    store(output, 132, rotate(normal));
    store(output, 136, place(point));
    for i in 0..edges {
        let offset = 4 + i * 16;
        let base = load(output, offset);
        let dir = load(output, offset + 4);
        let wall = load(output, offset + 8);
        store(output, offset + 4, rotate(dir));
        store(output, offset, place(base));
        store(output, offset + 8, rotate(wall));
    }
    output[140] = edges as u32;
    output[0] = 0;
}

/// FindBestSepDirWithCylinder with the cylinder as the first volume. Returns
/// the broadcast separation and the direction from the cylinder toward `other`.
pub(super) fn cylinder_separating_direction(
    cylinder: &[u32; 48],
    other: &[u32; 48],
    other_kind: PrimitiveKind,
) -> ([u32; 4], [u32; 4]) {
    let mut candidates = [[0.0; 4]; 17];
    let count = candidates_for(&mut candidates, cylinder, other, other_kind);
    let directions: [[u32; 4]; 17] = candidates.map(|c| c.map(f32::to_bits));
    let mut other_intervals = [[0; 12]; 17];
    project_directions(other, other_kind, &directions[..count], &mut other_intervals[..count]);
    let mut best = 0;
    let mut best_separation = 0.0;
    let mut best_flip = false;
    for i in 0..count {
        let (cylinder_min, cylinder_max) = cylinder_interval(cylinder, candidates[i]);
        let other_min = f32::from_bits(other_intervals[i][0]);
        let other_max = f32::from_bits(other_intervals[i][4]);
        let other_above = other_min - cylinder_max;
        let cylinder_above = cylinder_min - other_max;
        let (separation, flip) =
            if cylinder_above > other_above { (cylinder_above, true) } else { (other_above, false) };
        if i == 0 || separation > best_separation {
            best = i;
            best_separation = separation;
            best_flip = flip;
        }
    }
    let direction = if best_flip { neg(candidates[best]) } else { candidates[best] };
    ([best_separation.to_bits(); 4], direction.map(f32::to_bits))
}

fn candidates_for(
    out: &mut [V; 17],
    cylinder: &[u32; 48],
    other: &[u32; 48],
    other_kind: PrimitiveKind,
) -> usize {
    let position = load(cylinder, 0);
    let axis = load(cylinder, 16);
    let (half_height, radius) = dimensions(cylinder);
    let other_position = load(other, 0);
    out[0] = axis;
    let mut n = 1;
    for i in 0..(other[35] >> 24) as usize {
        out[n] = load(other, 4 + 4 * i);
        n += 1;
    }
    if matches!(other_kind, PrimitiveKind::Sphere) {
        let mut c = cross(axis, sub(other_position, position));
        let mut squared = dot(c, c);
        if FLT_MIN > squared {
            let seed = if axis[0] > 0.5 { [0.0, 1.0, 0.0, 0.0] } else { [1.0, 0.0, 0.0, 0.0] };
            c = cross(axis, seed);
            squared = dot(c, c);
        }
        out[n] = cross(axis, scale(c, inverse_length(squared)));
        n += 1;
    }
    if matches!(other_kind, PrimitiveKind::Cylinder) {
        let other_axis = load(other, 16);
        let (other_half, other_radius) = dimensions(other);
        let offset = scale(other_axis, other_half);
        for rim in [add(other_position, offset), sub(other_position, offset)] {
            out[n] = rim_to_edge_segment(rim, other_axis, other_radius, position, axis, 0.0, half_height);
            n += 1;
        }
        add_rim_to_rim(out, &mut n, cylinder, other);
    }
    let offset = scale(axis, half_height);
    let rim_plus = add(position, offset);
    let rim_minus = sub(position, offset);
    if (other[35] >> 16) & 255 == 1 {
        let other_axis = load(other, 16);
        let other_half = f32::from_bits(other[28]);
        out[n] = rim_to_edge_segment(rim_plus, axis, radius, other_position, other_axis, 0.0, other_half);
        out[n + 1] = rim_to_edge_segment(rim_minus, neg(axis), radius, other_position, other_axis, 0.0, other_half);
        out[n + 2] = axis_to_edge(position, axis, other_position, other_axis, 0.0, other_half);
        return n + 3;
    }
    match other_kind {
        PrimitiveKind::Box => {
            let axes = [load(other, 16), load(other, 20), load(other, 24)];
            let half = [f32::from_bits(other[28]), f32::from_bits(other[29]), f32::from_bits(other[30])];
            let signed = |k: usize, d: f32| if 0.0 > d { -half[k] } else { half[k] };
            for rim in [rim_plus, rim_minus] {
                let delta = sub(rim, other_position);
                let sh: [f32; 3] = std::array::from_fn(|k| signed(k, dot(delta, axes[k])));
                let vertex = add(
                    add(add(scale(axes[0], sh[0]), scale(axes[1], sh[1])), scale(axes[2], sh[2])),
                    other_position,
                );
                for k in 0..3 {
                    out[n] = rim_to_edge_segment(rim, axis, radius, vertex, axes[k], -sh[k], half[k]);
                    n += 1;
                }
            }
            let sa: [f32; 3] = std::array::from_fn(|k| signed(k, dot(axis, axes[k])));
            let corner = |s: [f32; 3]| {
                add(add(add(scale(axes[0], s[0]), scale(axes[1], s[1])), scale(axes[2], s[2])), other_position)
            };
            let walks = [
                ([-sa[0], sa[1], sa[2]], [1, 2]),
                ([sa[0], -sa[1], sa[2]], [2, 0]),
                ([sa[0], sa[1], -sa[2]], [0, 1]),
            ];
            for (signs, edges) in walks {
                let c = corner(signs);
                for k in edges {
                    out[n] = axis_to_edge(position, axis, c, axes[k], -sa[k], half[k]);
                    n += 1;
                }
            }
        }
        PrimitiveKind::Triangle => {
            let v = [load(other, 0), load(other, 8), load(other, 12)];
            for rim in [rim_plus, rim_minus] {
                for i in 0..3 {
                    out[n] = rim_to_edge(rim, axis, radius, v[i], v[(i + 1) % 3]);
                    n += 1;
                }
            }
            for i in 0..3 {
                let half_edge = f32::from_bits(other[28 + i]) * 0.5;
                out[n] = axis_to_edge(position, axis, v[i], load(other, 16 + 4 * i), half_edge, half_edge);
                n += 1;
            }
        }
        _ => {}
    }
    n
}

/// AddRimToEdgeCandidate: the edge is point + direction * (offset +- half).
fn rim_to_edge_segment(center: V, axis: V, radius: f32, point: V, direction: V, offset: f32, half: f32) -> V {
    let a = madd(direction, offset + half, point);
    let b = madd(direction, offset - half, point);
    rim_to_edge(center, axis, radius, a, b)
}

/// RimToEdge: ten damped regula-falsi steps along the edge for the rim point
/// whose gap is perpendicular to the edge, then the gap direction.
fn rim_to_edge(center: V, axis: V, radius: f32, p1: V, p2: V) -> V {
    let edge = sub(p2, p1);
    let nearest = |p: V| {
        let rim = rim_point(reject(sub(p, center), axis), radius, center);
        (rim, dot(sub(rim, p), edge))
    };
    let (mut rim_high, mut s_high) = nearest(p1);
    let (mut rim_low, mut s_low) = nearest(p2);
    let (mut edge_high, mut edge_low) = (p1, p2);
    if s_low > s_high {
        std::mem::swap(&mut rim_high, &mut rim_low);
        std::mem::swap(&mut s_high, &mut s_low);
        std::mem::swap(&mut edge_high, &mut edge_low);
    }
    let mut t = 1.0f32;
    for _ in 0..10 {
        let half_t = t * 0.5;
        let lambda = (s_high * reciprocal(s_high - s_low) + half_t) * reciprocal(t + 1.0);
        let m = madd(edge_low, lambda, scale(edge_high, 1.0 - lambda));
        let (rim, s) = nearest(m);
        if !(s >= 0.0) {
            (rim_low, edge_low, s_low) = (rim, m, s);
        } else {
            (rim_high, edge_high, s_high) = (rim, m, s);
        }
        t = half_t;
    }
    let (rim, end) = if s_high > -s_low { (rim_low, edge_low) } else { (rim_high, edge_high) };
    let tangent = cross(sub(rim, center), axis);
    let delta = sub(end, rim);
    let squared = dot(delta, delta);
    if squared >= FLT_MIN {
        return scale(delta, rsqrt_once(squared));
    }
    let fallback = cross(tangent, edge);
    scale(fallback, rsqrt_once(dot(fallback, fallback)))
}

/// AddRimToRimCandidates: the four rim pairings when the axes are not parallel.
fn add_rim_to_rim(out: &mut [V; 17], n: &mut usize, a: &[u32; 48], b: &[u32; 48]) {
    let (axis_a, axis_b) = (load(a, 16), load(b, 16));
    let c = cross(axis_a, axis_b);
    let squared = dot(c, c);
    if !(squared > FLT_MIN) {
        return;
    }
    let separation = scale(c, inverse_length(squared));
    let (half_a, radius_a) = dimensions(a);
    let (half_b, radius_b) = dimensions(b);
    let (pos_a, pos_b) = (load(a, 0), load(b, 0));
    let (off_a, off_b) = (scale(axis_a, half_a), scale(axis_b, half_b));
    let pairings = [
        (add(pos_a, off_a), axis_a, add(pos_b, off_b), axis_b, separation),
        (sub(pos_a, off_a), neg(axis_a), add(pos_b, off_b), axis_b, neg(separation)),
        (add(pos_a, off_a), axis_a, sub(pos_b, off_b), neg(axis_b), neg(separation)),
        (sub(pos_a, off_a), neg(axis_a), sub(pos_b, off_b), neg(axis_b), separation),
    ];
    for (c1, a1, c2, a2, s) in pairings {
        if let Some(direction) = rim_to_rim(c1, a1, radius_a, c2, a2, radius_b, s) {
            out[*n] = direction;
            *n += 1;
        }
    }
}

/// RimToRim: a candidate between two rim circles, none when the radii are
/// degenerate or the rims interlock.
fn rim_to_rim(c1: V, a1: V, r1: f32, c2: V, a2: V, r2: f32, separation: V) -> Option<V> {
    let tolerance = r1.min(r2) * RIM_TOLERANCE_SCALE;
    if FLT_MIN > tolerance {
        return None;
    }
    let probe2 = madd(cross(separation, a2), r2, c2);
    let probe1 = sub(c1, scale(cross(separation, a1), r1));
    let rejected = reject(sub(probe1, c2), a2);
    if r2 * r2 > dot(rejected, rejected) {
        return None;
    }
    let probe2_from_c1 = sub(probe2, c1);
    let rejected = reject(probe2_from_c1, a1);
    if r1 * r1 > dot(rejected, rejected) {
        return None;
    }
    let centers = sub(c1, c2);
    if tolerance > dot(centers, separation).abs() {
        let p1 = rim_point(reject(probe2_from_c1, a1), r1, c1);
        let p2 = rim_point(reject(sub(p1, c2), a2), r2, c2);
        let delta = sub(p2, p1);
        let squared = dot(delta, delta);
        if squared > FLT_MIN {
            return Some(scale(delta, inverse_length(squared)));
        }
        let fallback = cross(add(a1, a2), separation);
        return Some(scale(fallback, inverse_length(dot(fallback, fallback))));
    }
    let mut seed = c1;
    let distance_squared = dot(centers, centers);
    let radius_sum = r1 + r2;
    if radius_sum * radius_sum > distance_squared && distance_squared > FLT_MIN {
        let distance = guarded_length(distance_squared);
        let s = (distance + radius_sum) * 0.5;
        let area = guarded_length(((s * (s - distance)) * (s - r1)) * (s - r2));
        let height = reciprocal(distance) * (area * 2.0);
        seed = madd(sub(probe1, c1), reciprocal(r1) * height, c1);
    }
    let score = |reference: V, p1: V| dot(sub(reference, c2), cross(a2, sub(p1, c2)));
    let p2_seed = rim_point(reject(sub(seed, c2), a2), r2, c2);
    let mut p1_low = rim_point(reject(probe2_from_c1, a1), r1, c1);
    let mut p1_high = rim_point(reject(sub(p2_seed, c1), a1), r1, c1);
    let mut ref_low = probe2;
    let mut ref_high = p2_seed;
    let mut s_low = score(ref_low, p1_low);
    let mut s_high = score(ref_high, p1_high);
    if s_low * s_high > 0.0 {
        ref_low = sub(add(c2, c2), ref_low);
        p1_low = rim_point(reject(sub(ref_low, c1), a1), r1, c1);
        s_low = score(ref_low, p1_low);
        if s_low * s_high > 0.0 {
            return None;
        }
    }
    if s_low > s_high {
        std::mem::swap(&mut p1_low, &mut p1_high);
        std::mem::swap(&mut ref_low, &mut ref_high);
        std::mem::swap(&mut s_low, &mut s_high);
    }
    let mut t = 1.0f32;
    let mut iteration = 0;
    let (reference, p1) = loop {
        if s_high > -s_low {
            if s_low > -tolerance || iteration == 10 {
                break (ref_low, p1_low);
            }
        } else if tolerance > s_high || iteration == 10 {
            break (ref_high, p1_high);
        }
        let lambda = (s_high * reciprocal(s_high - s_low) + t * 0.5) * reciprocal(t + 1.0);
        let m = madd(ref_low, lambda, scale(ref_high, 1.0 - lambda));
        let m_delta = sub(m, c2);
        let q2 = madd(scale(m_delta, inverse_length(dot(m_delta, m_delta))), r2, c2);
        let q1 = rim_point(reject(sub(q2, c1), a1), r1, c1);
        let s = score(q2, q1);
        if 0.0 > s {
            (ref_low, p1_low, s_low) = (q2, q1, s);
        } else {
            (ref_high, p1_high, s_high) = (q2, q1, s);
        }
        iteration += 1;
        t *= 0.5;
    };
    let tangent2 = cross(sub(reference, c2), a2);
    let tangent1 = cross(sub(p1, c1), a1);
    let delta = sub(reference, p1);
    let squared = dot(delta, delta);
    if squared >= FLT_MIN {
        return Some(scale(delta, rsqrt_once(squared)));
    }
    let fallback = cross(tangent1, tangent2);
    Some(scale(fallback, rsqrt_once(dot(fallback, fallback))))
}

/// AddAxisToEdgeCandidate: the infinite cylinder axis against the edge
/// point + direction * t, t in offset +- half. The clamped arm uses the
/// absolute end point, as retail does.
fn axis_to_edge(axis_point: V, axis: V, edge_point: V, direction: V, offset: f32, half: f32) -> V {
    let c = cross(axis, direction);
    let squared = dot(c, c);
    if FLT_MIN > squared {
        let perpendicular = cross(cross(axis, sub(axis_point, edge_point)), axis);
        let length = dot(perpendicular, perpendicular);
        return if FLT_MIN > length { axis } else { scale(perpendicular, inverse_length(length)) };
    }
    let plane = cross(axis, c);
    let parameter = dot(plane, sub(axis_point, edge_point)) * reciprocal(dot(plane, direction));
    let from_middle = parameter - offset;
    let clamped = if from_middle > half {
        offset + half
    } else if -half > from_middle {
        offset - half
    } else {
        return scale(c, inverse_length(squared));
    };
    let end = madd(direction, clamped, edge_point);
    let radial = cross(axis, cross(end, axis));
    scale(radial, inverse_length(dot(radial, radial)))
}

fn store(words: &mut [u32], offset: usize, v: V) {
    words[offset..offset + 4].copy_from_slice(&v.map(f32::to_bits));
}
