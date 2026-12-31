//! A mod car's own size, collision and edges (`vehicles` tuning, `shapes`):
//! docs/hails-additions/26h-living-world-traffic.md#car-shapes-for-mods

use super::vehicles::{CarCollision, CarGrabSpline, VehicleData, VehicleModel, VehicleOverrides};
use crate::grind_world::props::{PropRail, PropSegment};
use bevy::prelude::*;
use skate_mods::world_tuning::VehicleShapePatch;
use std::sync::Arc;

const COLLISION_TRIANGLES_MAX: usize = 4096;

/// One model record's shape, read when the patch is applied. `None` = the base record's.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CarShape {
    pub base: String,
    pub bounds: Option<[[f32; 3]; 2]>,
    pub wheel_radius: Option<f32>,
    pub collision: Option<CarCollision>,
    pub grab: Option<Vec<CarGrabSpline>>,
    pub rails: Option<Arc<[PropRail]>>,
    pub colors: Option<Vec<[f32; 4]>>,
    /// Paint finishes, 0 matte .. 1 glossy.
    pub finishes: Vec<f32>,
}

impl CarShape {
    pub(crate) fn from_patch(key: &str, p: &VehicleShapePatch, read: impl Fn(&str) -> Result<Vec<u8>, String>) -> Self {
        let collision = p.collision.as_ref().and_then(|path| match read(path).and_then(|b| collision_from_glb(&b)) {
            Ok(c) => Some(c),
            Err(e) => {
                warn!("LIVING_WORLD traffic: {key} collision {path} ignored: {e}");
                None
            }
        });
        let bounds = p.bounds.or_else(|| collision.as_ref().map(|c| mesh_bounds(&c.triangles)));
        // The base car's edges sit on the base car's body: with another size only the mod's own are used.
        let own = bounds.is_some();
        Self {
            base: p.base.clone(),
            bounds,
            wheel_radius: p.wheel_radius,
            collision,
            grab: p.grab_edge.as_ref().map(|e| vec![grab_spline(e)]).or(own.then(Vec::new)),
            rails: p.grind_edges.as_ref().map(|e| e.iter().enumerate().map(|(i, line)| rail(key, i, line)).collect()).or(own.then(|| Arc::from([]))),
            colors: p.colors.as_ref().map(|c| c.iter().map(|c| [c[0], c[1], c[2], 1.0]).collect()),
            finishes: p.finishes.clone().unwrap_or_default(),
        }
    }

    fn model(&self, key: &str, data: &VehicleData) -> VehicleModel {
        let mut m = data.models.get(&self.base).cloned().unwrap_or_default();
        if let Some(b) = self.bounds {
            m.bounds = b;
            m.collision = self.collision.clone();
        }
        m.wheel_radius = self.wheel_radius.unwrap_or(m.wheel_radius);
        if let Some(g) = &self.grab {
            m.grab_splines = g.clone();
        }
        if let Some(r) = &self.rails {
            m.grind_rails = r.clone();
        }
        if let Some(c) = &self.colors {
            m.chassis_ids = (0..c.len()).map(|i| format!("{key}/chassis/{i}")).collect();
            m.chassis = c.clone();
        }
        m
    }
}

/// The paint finish of a car (ours; retail paint is always glossy, 1): one of the shape's, drawn from the record's seed
/// beside retail's own draws.
pub(crate) fn finish(overrides: &VehicleOverrides, key: &str, seed: u64) -> f32 {
    use skate_core::living_world::rng::{derive, Rng};
    let Some(f) = overrides.shapes.get(key).map(|s| &s.finishes).filter(|f| !f.is_empty()) else { return 1.0 };
    f[Rng::new(derive(seed, &[0x4649_4e53])).modulo(f.len() as u32) as usize]
}

/// The body color of a traffic car. The record's index counts the export's colors, so a shape with its own list draws
/// from the record's seed over that whole list instead.
pub(crate) fn color_index(overrides: &VehicleOverrides, key: &str, seed: u64, exported: u32) -> u32 {
    use skate_core::living_world::rng::{derive, Rng};
    match overrides.shapes.get(key).and_then(|s| s.colors.as_ref()).filter(|c| !c.is_empty()) {
        Some(c) => Rng::new(derive(seed, &[0x434f_4c52])).modulo(c.len() as u32),
        None => exported,
    }
}

/// The model record a car is built from, and the same again when a mod gave the record a shape (the car keeps it).
pub(crate) fn model_of(data: &VehicleData, overrides: &VehicleOverrides, key: &str) -> (VehicleModel, Option<Arc<VehicleModel>>) {
    match overrides.shapes.get(key) {
        Some(s) => {
            let m = s.model(key, data);
            (m.clone(), Some(Arc::new(m)))
        }
        None => (data.models.get(key).cloned().unwrap_or_default(), None),
    }
}

/// A file of the mods folder by its asset path (`mods://<folder>/<file>`).
pub(crate) fn read_mod_file(path: &str) -> Result<Vec<u8>, String> {
    let relative = path.strip_prefix("mods://").ok_or("not a mods:// path")?;
    if !skate_mods::scene::valid_asset(relative) {
        return Err("invalid path".into());
    }
    let root = crate::modding::package_root().canonicalize().map_err(|e| e.to_string())?;
    let full = root.join(relative).canonicalize().map_err(|e| e.to_string())?;
    if !full.starts_with(&root) {
        return Err("outside the mods folder".into());
    }
    std::fs::read(full).map_err(|e| e.to_string())
}

fn collision_from_glb(bytes: &[u8]) -> Result<CarCollision, String> {
    let triangles = glb_triangles(bytes, COLLISION_TRIANGLES_MAX)?;
    if triangles.len() > COLLISION_TRIANGLES_MAX {
        return Err(format!("more than {COLLISION_TRIANGLES_MAX} triangles"));
    }
    CarCollision::from_triangles(triangles).ok_or_else(|| "no triangles".into())
}

/// A GLB's triangles in its own space; reading stops once there are more than `limit`.
pub(crate) fn glb_triangles(bytes: &[u8], limit: usize) -> Result<Vec<[[f32; 3]; 3]>, String> {
    let gltf = gltf::Gltf::from_slice(bytes).map_err(|e| e.to_string())?;
    let blob = gltf.blob.as_deref();
    let mut triangles = Vec::new();
    let mut nodes: Vec<(gltf::Node, Mat4)> = gltf.scenes().flat_map(|s| s.nodes()).map(|n| (n, Mat4::IDENTITY)).collect();
    while let Some((node, parent)) = nodes.pop() {
        let world = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
        for primitive in node.mesh().into_iter().flat_map(|m| m.primitives().collect::<Vec<_>>()) {
            if primitive.mode() != gltf::mesh::Mode::Triangles {
                return Err("only triangle lists".into());
            }
            let reader = primitive.reader(|b| matches!(b.source(), gltf::buffer::Source::Bin).then_some(blob).flatten());
            let points: Vec<[f32; 3]> = reader.read_positions().ok_or("no positions in the file")?.map(|p| world.transform_point3(Vec3::from_array(p)).to_array()).collect();
            let indices: Vec<u32> = reader.read_indices().map_or_else(|| (0..points.len() as u32).collect(), |i| i.into_u32().collect());
            for t in indices.chunks_exact(3) {
                let corner = |i: u32| points.get(i as usize).copied().filter(|p| p.iter().all(|x| x.is_finite())).ok_or("bad vertex");
                triangles.push([corner(t[0])?, corner(t[1])?, corner(t[2])?]);
            }
            if triangles.len() > limit {
                return Ok(triangles);
            }
        }
        nodes.extend(node.children().map(|c| (c, world)).collect::<Vec<_>>());
    }
    Ok(triangles)
}

fn mesh_bounds(triangles: &[[[f32; 3]; 3]]) -> [[f32; 3]; 2] {
    let mut b = [[f32::MAX; 3], [f32::MIN; 3]];
    for p in triangles.iter().flatten() {
        for i in 0..3 {
            b[0][i] = b[0][i].min(p[i]);
            b[1][i] = b[1][i].max(p[i]);
        }
    }
    // The body mesh ends above the road; the car stands on it.
    b[0][1] = b[0][1].min(0.0);
    b
}

/// Straight pieces as the cubic segments of the stock cars' rear edge (direction and flags as theirs).
fn grab_spline(edge: &[[f32; 3]]) -> CarGrabSpline {
    let points = edge
        .windows(2)
        .flat_map(|w| {
            let (a, b) = (Vec3::from_array(w[0]), Vec3::from_array(w[1]));
            [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0].map(|t| a.lerp(b, t).to_array())
        })
        .collect();
    CarGrabSpline { points, direction: [0.0, 0.0, -1.0], flags: 0x3E4 }
}

pub(crate) fn rail(key: &str, index: usize, line: &[[f32; 3]]) -> PropRail {
    let id = key.bytes().chain([index as u8]).fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    let segments = line
        .windows(2)
        .map(|w| PropSegment {
            start: [w[0][0], w[0][1], w[0][2], 1.0],
            end: [w[1][0], w[1][1], w[1][2], 1.0],
            min: std::array::from_fn(|i| w[0][i].min(w[1][i])),
            max: std::array::from_fn(|i| w[0][i].max(w[1][i])),
        })
        .collect();
    // The stock car rails' type signature.
    PropRail { guids: [id, 0x0000_1345_03E3_8811], segments }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glb() -> Vec<u8> {
        let mut bin = Vec::new();
        for p in [[-0.9f32, 0.3, -2.0], [0.9, 0.3, -2.0], [0.0, 1.4, 2.2]] {
            p.iter().for_each(|x| bin.extend(x.to_le_bytes()));
        }
        let mut json = serde_json::json!({
            "asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}],
            "nodes": [{"mesh": 0, "translation": [0.0, 0.1, 0.0]}],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0}}]}],
            "buffers": [{"byteLength": bin.len()}], "bufferViews": [{"buffer": 0, "byteLength": bin.len()}],
            "accessors": [{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [-0.9, 0.3, -2.0], "max": [0.9, 1.4, 2.2]}]
        })
        .to_string()
        .into_bytes();
        while json.len() % 4 != 0 {
            json.push(b' ');
        }
        let mut out = b"glTF".to_vec();
        out.extend(2u32.to_le_bytes());
        out.extend((28 + json.len() as u32 + bin.len() as u32).to_le_bytes());
        out.extend((json.len() as u32).to_le_bytes());
        out.extend(b"JSON");
        out.extend(json);
        out.extend((bin.len() as u32).to_le_bytes());
        out.extend(b"BIN\0");
        out.extend(bin);
        out
    }

    fn data() -> VehicleData {
        let mut d = VehicleData::default();
        d.models.insert(
            "vehicle_sedan01".into(),
            VehicleModel {
                wheel_radius: 0.3,
                bounds: [[-0.9, 0.0, -2.3], [0.9, 1.4, 2.2]],
                chassis: vec![[0.1, 0.2, 0.3, 1.0]],
                chassis_ids: vec!["vehicle_sedan01/chassis/0".into()],
                grab_splines: vec![CarGrabSpline { points: vec![[0.0; 3]; 4], direction: [0.0, 0.0, -1.0], flags: 0 }],
                ..Default::default()
            },
        );
        d
    }

    #[test]
    fn a_mod_car_has_its_own_size_collision_and_edges() {
        let patch: VehicleShapePatch = serde_json::from_value(serde_json::json!({
            "base": "vehicle_sedan01", "wheel_radius": 0.34, "collision": "mods://a/c.glb",
            "grab_edge": [[0.7, 1.0, -2.2], [0.0, 1.1, -2.3], [-0.7, 1.0, -2.2]],
            "grind_edges": [[[0.6, 1.4, 0.4], [0.6, 1.42, -0.9]]], "colors": [[0.2, 0.0, 0.0], [0.0, 0.0, 0.0]]
        }))
        .unwrap();
        let shape = CarShape::from_patch("my_sedan", &patch, |_| Ok(glb()));
        let mut o = VehicleOverrides::default();
        o.shapes.insert("my_sedan".into(), shape);
        let (m, own) = model_of(&data(), &o, "my_sedan");
        assert_eq!(own.as_deref(), Some(&m));
        assert_eq!(m.wheel_radius, 0.34);
        assert_eq!(m.bounds[0], [-0.9, 0.0, -2.0]);
        assert!((m.bounds[1][1] - 1.5).abs() < 1e-6, "the node's own offset counts: {:?}", m.bounds);
        assert_eq!(m.collision.as_ref().map(|c| c.triangles.len()), Some(1));
        assert_eq!((m.grab_splines.len(), m.grab_splines[0].points.len()), (1, 8));
        assert_eq!((m.grind_rails.len(), m.grind_rails[0].segments[0].end), (1, [0.6, 1.42, -0.9, 1.0]));
        assert_eq!((m.chassis.len(), m.chassis_ids[1].as_str()), (2, "my_sedan/chassis/1"));
    }

    #[test]
    fn a_resized_car_drops_the_base_edges_and_a_recolored_one_keeps_them() {
        let shape = |v: serde_json::Value| CarShape::from_patch("m", &serde_json::from_value(v).unwrap(), |_| Err("missing".into()));
        let mut o = VehicleOverrides::default();
        o.shapes.insert("big".into(), shape(serde_json::json!({"base": "vehicle_sedan01", "bounds": [[-1.0, 0.0, -2.5], [1.0, 1.7, 2.5]]})));
        o.shapes.insert("red".into(), shape(serde_json::json!({"base": "vehicle_sedan01", "colors": [[1.0, 0.0, 0.0]], "collision": "mods://a/gone.glb"})));
        assert!(model_of(&data(), &o, "big").0.grab_splines.is_empty());
        let red = model_of(&data(), &o, "red").0;
        assert_eq!((red.grab_splines.len(), red.bounds), (1, data().models["vehicle_sedan01"].bounds));
        assert!(model_of(&data(), &o, "vehicle_sedan01").1.is_none());
    }

    #[test]
    fn a_shapes_whole_color_list_is_used_and_a_record_keeps_its_color() {
        let shape = |v: serde_json::Value| CarShape::from_patch("m", &serde_json::from_value(v).unwrap(), |_| Err("missing".into()));
        let mut o = VehicleOverrides::default();
        let colors: Vec<_> = (0..26).map(|i| [i as f32 / 26.0, 0.0, 0.0]).collect();
        o.shapes.insert("mix".into(), shape(serde_json::json!({"base": "vehicle_sedan01", "colors": colors})));
        o.shapes.insert("plain".into(), shape(serde_json::json!({"base": "vehicle_sedan01"})));
        // The record's index only reaches the base's few colors.
        let drawn: std::collections::BTreeSet<u32> = (0..2000).map(|s| color_index(&o, "mix", s, s as u32 % 8)).collect();
        assert_eq!(drawn, (0..26).collect());
        assert_eq!(color_index(&o, "mix", 7, 0), color_index(&o, "mix", 7, 5));
        assert!((0..8).all(|i| color_index(&o, "plain", 3, i) == i && color_index(&o, "vehicle_sedan01", 3, i) == i));
    }
    #[test]
    fn cars_of_one_shape_get_different_finishes_and_a_record_keeps_its_own() {
        let shape = |v: serde_json::Value| CarShape::from_patch("m", &serde_json::from_value(v).unwrap(), |_| Err("missing".into()));
        let mut o = VehicleOverrides::default();
        o.shapes.insert("mix".into(), shape(serde_json::json!({"base": "vehicle_sedan01", "finishes": [1.0, 1.0, 0.0]})));
        o.shapes.insert("plain".into(), shape(serde_json::json!({"base": "vehicle_sedan01"})));
        let drawn: Vec<f32> = (0..300).map(|s| finish(&o, "mix", s)).collect();
        let matte = drawn.iter().filter(|g| **g == 0.0).count();
        assert!((60..=140).contains(&matte), "about a third: {matte}");
        assert_eq!(finish(&o, "mix", 7), drawn[7]);
        assert!((0..50).all(|s| finish(&o, "plain", s) == 1.0 && finish(&o, "vehicle_sedan01", s) == 1.0));
    }

    #[test]
    fn mod_files_stay_inside_the_mods_folder() {
        assert!(read_mod_file("private/x.glb").is_err());
        assert!(read_mod_file("mods://../x.glb").is_err());
    }
}
