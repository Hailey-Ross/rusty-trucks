use crate::{
    math::{Basis3, Vector3},
    physics::{
        collision::{Sphere, Triangle, WorldContactSettings},
        world_contact::{
            ContactPrimitive, PrimitiveContactManifold, PrimitivePairSettings,
            primitive_pair_contacts, primitive_triangle_world_contacts, triangle_from_volume,
        },
    },
};

fn v(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3::new(x, y, z)
}
fn close(a: f32, b: f32) {
    assert!((a - b).abs() < 2.0e-5, "{a} != {b}");
}
fn same(a: Vector3, b: Vector3) {
    close(a.x, b.x);
    close(a.y, b.y);
    close(a.z, b.z);
}
fn floor() -> Triangle {
    triangle_from_volume(
        [v(-5.0, 0.0, -5.0), v(0.0, 0.0, 5.0), v(5.0, 0.0, -5.0)],
        0.0,
        [-1.0; 3],
        2,
    )
}
fn world() -> WorldContactSettings {
    WorldContactSettings {
        volume_padding: 0.0,
        maximum_separating_distance: 1.0,
        edge_cos_bend_normal_threshold: -1.0,
        convexity_epsilon: 0.0,
        is_object: false,
    }
}
fn pair() -> PrimitivePairSettings {
    PrimitivePairSettings {
        padding_a: 0.0,
        padding_b: 0.0,
        additional_padding: 0.0,
        edge_cos_bend_normal_threshold: 0.0,
        convexity_epsilon: 0.0,
    }
}
const UPRIGHT: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]];
const LYING_X: [[f32; 3]; 3] = [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]];
fn cylinder(center: Vector3, columns: [[f32; 3]; 3], fatness: f32) -> ContactPrimitive {
    ContactPrimitive::Cylinder {
        center,
        basis: Basis3 { columns },
        half_height: 0.5,
        radius: 0.3,
        fatness,
    }
}
fn on_floor(shape: ContactPrimitive) -> PrimitiveContactManifold {
    primitive_triangle_world_contacts(shape, floor(), Vector3::ZERO, world()).unwrap()
}
fn radial(p: Vector3) -> f32 {
    (p.x * p.x + p.z * p.z).sqrt()
}

#[test]
fn cylinder_cap_on_the_ground_gives_the_eight_octagon_corners() {
    for fatness in [0.0, 0.05] {
        let result = on_floor(cylinder(v(0.0, 0.49 + fatness, 0.0), UPRIGHT, fatness));
        assert_eq!(result.count, 8, "fatness {fatness}");
        same(result.normal, v(0.0, 1.0, 0.0));
        for p in &result.points[..8] {
            close(p.a.y, -0.01);
            close(p.b.y, 0.0);
            close(radial(p.a), 0.3);
            close(p.a.x, p.b.x);
            close(p.a.z, p.b.z);
        }
    }
}

#[test]
fn cylinder_side_on_the_ground_gives_both_ends_of_the_side_line() {
    let result = on_floor(cylinder(v(0.0, 0.29, 0.0), LYING_X, 0.0));
    assert_eq!(result.count, 2);
    same(result.normal, v(0.0, 1.0, 0.0));
    let mut xs = result.points[..2].iter().map(|p| p.a.x).collect::<Vec<_>>();
    xs.sort_by(f32::total_cmp);
    close(xs[0], -0.5);
    close(xs[1], 0.5);
    for p in &result.points[..2] {
        close(p.a.y, -0.01);
        close(p.b.y, 0.0);
        close(p.a.z, 0.0);
    }
}

#[test]
fn tilted_cylinder_touches_the_ground_with_its_rim_point() {
    let h = std::f32::consts::FRAC_1_SQRT_2;
    let columns = [[h, -h, 0.0], [0.0, 0.0, -1.0], [h, h, 0.0]];
    let support = (0.5 + 0.3) * h;
    let result = on_floor(cylinder(v(0.0, support - 0.01, 0.0), columns, 0.0));
    assert_eq!(result.count, 1);
    same(result.normal, v(0.0, 1.0, 0.0));
    let p = result.points[0];
    close(p.a.y, -0.01);
    close(p.b.y, 0.0);
    close(p.a.x, -0.5 * h + 0.3 * h);
    close(p.a.z, 0.0);
}

#[test]
fn cylinder_side_against_a_sphere_in_both_orders() {
    let a = cylinder(Vector3::ZERO, UPRIGHT, 0.0);
    let b = ContactPrimitive::Sphere(Sphere {
        center: v(0.55, 0.0, 0.0),
        radius: 0.3,
    });
    let result = primitive_pair_contacts(a, b, pair()).unwrap();
    assert_eq!(result.count, 1);
    same(result.normal, v(-1.0, 0.0, 0.0));
    same(result.points[0].a, v(0.3, 0.0, 0.0));
    same(result.points[0].b, v(0.25, 0.0, 0.0));
    let reversed = primitive_pair_contacts(b, a, pair()).unwrap();
    assert_eq!(reversed.count, 1);
    same(reversed.normal, v(1.0, 0.0, 0.0));
    same(reversed.points[0].a, v(0.25, 0.0, 0.0));
    same(reversed.points[0].b, v(0.3, 0.0, 0.0));
}

#[test]
fn capsule_across_the_cylinder_cap_is_clipped_to_the_cap() {
    let a = cylinder(Vector3::ZERO, UPRIGHT, 0.0);
    let b = ContactPrimitive::Capsule {
        center: v(0.0, 0.6, 0.0),
        axis: v(0.0, 0.0, 1.0),
        half_length: 0.4,
        radius: 0.15,
    };
    let result = primitive_pair_contacts(a, b, pair()).unwrap();
    assert_eq!(result.count, 2);
    same(result.normal, v(0.0, -1.0, 0.0));
    let mut zs = result.points[..2].iter().map(|p| p.a.z).collect::<Vec<_>>();
    zs.sort_by(f32::total_cmp);
    close(zs[0], -0.3);
    close(zs[1], 0.3);
    for p in &result.points[..2] {
        close(p.a.y, 0.5);
        close(p.b.y, 0.45);
        close(p.a.x, 0.0);
    }
}

#[test]
fn cylinder_cap_on_a_box_in_both_orders() {
    let a = cylinder(Vector3::ZERO, UPRIGHT, 0.0);
    let b = ContactPrimitive::RoundedBox {
        center: v(0.0, -0.6, 0.0),
        basis: Basis3 {
            columns: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        },
        half_extents: v(1.0, 0.1, 1.0),
        radius: 0.02,
    };
    let result = primitive_pair_contacts(a, b, pair()).unwrap();
    assert_eq!(result.count, 8);
    same(result.normal, v(0.0, 1.0, 0.0));
    for p in &result.points[..8] {
        close(p.a.y, -0.5);
        close(p.b.y, -0.48);
        close(radial(p.a), 0.3);
    }
    let reversed = primitive_pair_contacts(b, a, pair()).unwrap();
    same(reversed.normal, v(0.0, -1.0, 0.0));
    assert!(reversed.count > 0);
    for p in &reversed.points[..reversed.count] {
        close(p.a.y, -0.48);
        close(p.b.y, -0.5);
    }
}

#[test]
fn rotated_box_edge_under_a_cylinder_cap() {
    let a = cylinder(Vector3::ZERO, UPRIGHT, 0.0);
    let h = std::f32::consts::FRAC_1_SQRT_2;
    let b = ContactPrimitive::RoundedBox {
        center: v(0.0, -0.5 - 0.2 * std::f32::consts::SQRT_2 + 0.01, 0.0),
        basis: Basis3 {
            columns: [[h, h, 0.0], [-h, h, 0.0], [0.0, 0.0, 1.0]],
        },
        half_extents: v(0.2, 0.2, 1.0),
        radius: 0.0,
    };
    let result = primitive_pair_contacts(a, b, pair()).unwrap();
    assert_eq!(result.count, 2);
    same(result.normal, v(0.0, 1.0, 0.0));
    let mut zs = result.points[..2].iter().map(|p| p.a.z).collect::<Vec<_>>();
    zs.sort_by(f32::total_cmp);
    close(zs[0], -0.3);
    close(zs[1], 0.3);
    for p in &result.points[..2] {
        close(p.a.y, -0.5);
        close(p.b.y, -0.49);
        close(p.a.x, 0.0);
    }
}

#[test]
fn stacked_cylinders_meet_cap_to_cap() {
    let a = cylinder(Vector3::ZERO, UPRIGHT, 0.0);
    let b = cylinder(v(0.0, 0.98, 0.0), UPRIGHT, 0.0);
    let result = primitive_pair_contacts(a, b, pair()).unwrap();
    assert!((8..=16).contains(&result.count), "{}", result.count);
    same(result.normal, v(0.0, -1.0, 0.0));
    for p in &result.points[..result.count] {
        close(p.a.y, 0.5);
        close(p.b.y, 0.48);
        assert!(radial(p.a) <= 0.3 + 2.0e-5);
    }
}

#[test]
fn crossed_cylinders_meet_side_on_cap() {
    let a = cylinder(Vector3::ZERO, UPRIGHT, 0.0);
    let b = cylinder(v(0.0, 0.78, 0.0), LYING_X, 0.01);
    let result = primitive_pair_contacts(a, b, pair()).unwrap();
    assert_eq!(result.count, 2);
    same(result.normal, v(0.0, -1.0, 0.0));
    let mut xs = result.points[..2].iter().map(|p| p.a.x).collect::<Vec<_>>();
    xs.sort_by(f32::total_cmp);
    close(xs[0], -0.3);
    close(xs[1], 0.3);
    for p in &result.points[..2] {
        close(p.a.y, 0.5);
        close(p.b.y, 0.47);
    }
    let apart = cylinder(v(0.0, 1.0, 0.0), LYING_X, 0.0);
    assert!(primitive_pair_contacts(a, apart, pair()).is_none());
}
