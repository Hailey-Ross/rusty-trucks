//! Garment cloth (ROPA) on skinned characters: docs/hails-additions/54-cloth.md.
use bevy::{gltf::GltfExtras, mesh::{skinning::{SkinnedMesh, SkinnedMeshInverseBindposes}, VertexAttributeValues}, prelude::*};
use skate_core::cloth::{Cloth, ClothParams, Driver, Pair, Target};
use skate_data::ropa2::{Link, Ropa2};
use std::{collections::HashMap, sync::Arc};

/// Mods and settings reach the cloth through this resource; `enabled = false` puts every garment back at rest.
#[derive(Resource, Clone, Debug, PartialEq)]
pub(crate) struct ClothSettings {
    pub enabled: bool,
    /// Retail makes at most 4 cloth effects per character (82781DE0).
    pub max_per_character: usize,
    pub params: ClothParams,
}

impl Default for ClothSettings {
    fn default() -> Self {
        Self { enabled: std::env::var("SKATE_CLOTH").map_or(true, |v| v != "0"), max_per_character: 4, params: ClothParams::default() }
    }
}

#[derive(Resource, Default)]
struct ClothFiles {
    by_model: Option<HashMap<u64, u64>>,
    files: HashMap<u64, Option<Arc<Ropa2>>>,
}

#[derive(Component)]
struct ClothChecked;

#[derive(Component)]
pub(crate) struct ClothPart {
    cloth: Option<Cloth>,
    file: Arc<Ropa2>,
    rest: Vec<[f32; 3]>,
    normal: Vec<[f32; 3]>,
    skin: Vec<([u16; 4], [f32; 4])>,
    vertex_particle: Vec<Option<u32>>,
    particle_vertex: Vec<Option<u32>>,
    private: bool,
    moved: bool,
}

pub(crate) struct ClothPlugin;

impl Plugin for ClothPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ClothSettings>()
            .init_resource::<ClothFiles>()
            .add_systems(PostUpdate, (attach, step).chain().after(bevy::transform::TransformSystems::Propagate));
    }
}

fn parse_id(text: &str) -> Option<u64> {
    let t = text.trim();
    u64::from_str_radix(t.strip_prefix("0x").unwrap_or(t), 16).ok()
}

/// The catalog's model file id (the mesh) to its LOD's arena id (the cloth file's name).
pub(crate) fn model_to_cloth(catalog: &serde_json::Value) -> HashMap<u64, u64> {
    let mut map = HashMap::new();
    for component in catalog["components"].as_array().into_iter().flatten() {
        for model in component["models"].as_array().into_iter().flatten() {
            for lod in model["lods"].as_array().into_iter().flatten() {
                if let (Some(m), Some(a)) = (lod["model_id"].as_str().and_then(parse_id), lod["arena_asset_id"].as_str().and_then(parse_id)) {
                    map.insert(m, a);
                }
            }
        }
    }
    map
}

/// A mesh names its cloth file directly (`extras.ropa`, marquee parts and mods) or by its model file (`extras.rx2`).
fn cloth_of(extras: &GltfExtras, by_model: Option<&HashMap<u64, u64>>) -> Option<u64> {
    let v: serde_json::Value = serde_json::from_str(&extras.value).ok()?;
    if let Some(id) = v["ropa"].as_str().and_then(parse_id) {
        return Some(id);
    }
    by_model?.get(&parse_id(v["rx2"].as_str()?)?).copied()
}

fn root_of(mut e: Entity, parents: &Query<&ChildOf>) -> Entity {
    for _ in 0..256 {
        match parents.get(e) {
            Ok(p) => e = p.parent(),
            Err(_) => break,
        }
    }
    e
}

#[allow(clippy::too_many_arguments)]
fn attach(
    mut commands: Commands,
    config: Res<crate::config::Config>,
    settings: Res<ClothSettings>,
    mut files: ResMut<ClothFiles>,
    meshes: Res<Assets<Mesh>>,
    fresh: Query<(Entity, &GltfExtras, &Mesh3d), (With<SkinnedMesh>, Without<ClothChecked>)>,
    parts: Query<Entity, With<ClothPart>>,
    rigid: Query<Entity, (With<ClothChecked>, Without<ClothPart>)>,
    mut limit: Local<Option<usize>>,
    parents: Query<&ChildOf>,
) {
    // A new limit (a mod's, or its end): the garments left rigid are looked at again.
    if limit.replace(settings.max_per_character).is_some_and(|l| l < settings.max_per_character) {
        for e in &rigid {
            commands.entity(e).remove::<ClothChecked>();
        }
    }
    if fresh.is_empty() {
        return;
    }
    if files.by_model.is_none() {
        let dir = crate::customiser_parts::asset_directory(&config.asset_root);
        let catalog = std::fs::read(dir.join("catalog.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
        files.by_model = Some(catalog.as_ref().map(model_to_cloth).unwrap_or_default());
    }
    let mut per_root: HashMap<Entity, usize> = HashMap::new();
    for e in &parts {
        *per_root.entry(root_of(e, &parents)).or_default() += 1;
    }
    for (entity, extras, mesh3d) in &fresh {
        let Some(mesh) = meshes.get(&mesh3d.0) else { continue };
        commands.entity(entity).insert(ClothChecked);
        let Some(arena) = cloth_of(extras, files.by_model.as_ref()) else { continue };
        let root = root_of(entity, &parents);
        if per_root.get(&root).copied().unwrap_or(0) >= settings.max_per_character {
            continue;
        }
        let asset_root = config.asset_root.clone();
        let file = files.files.entry(arena).or_insert_with(|| match Ropa2::load(&asset_root, arena) {
            Ok(f) => f.map(Arc::new),
            Err(e) => {
                warn!("Cloth file {arena:016x}: {e}");
                None
            }
        });
        let Some(file) = file.clone() else { continue };
        let Some(part) = build_part(mesh, file) else { continue };
        *per_root.entry(root).or_default() += 1;
        info!(
            "SKATE_CLOTH attach {arena:016x}: {} particles, {} of {} vertices",
            part.file.particles.len(),
            part.vertex_particle.iter().flatten().count(),
            part.rest.len()
        );
        commands.entity(entity).insert(part);
    }
}

fn build_part(mesh: &Mesh, file: Arc<Ropa2>) -> Option<ClothPart> {
    let Some(VertexAttributeValues::Float32x3(rest)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { return None };
    let Some(VertexAttributeValues::Uint32(particle)) = mesh.attribute(crate::skate_world::ATTRIBUTE_ROPA_PARTICLE) else { return None };
    let Some(VertexAttributeValues::Uint16x4(joints)) = mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX) else { return None };
    let Some(VertexAttributeValues::Float32x4(weights)) = mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT) else { return None };
    let normal = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
        Some(VertexAttributeValues::Float32x3(n)) => n.clone(),
        _ => vec![[0.0, 1.0, 0.0]; rest.len()],
    };
    let n = file.particles.len();
    let mut particle_vertex = vec![None; n];
    let vertex_particle: Vec<Option<u32>> = particle
        .iter()
        .enumerate()
        .map(|(v, &p)| {
            ((p as usize) < n).then(|| {
                particle_vertex[p as usize].get_or_insert(v as u32);
                p
            })
        })
        .collect();
    if particle_vertex.iter().all(Option::is_none) {
        return None;
    }
    Some(ClothPart {
        cloth: None,
        file,
        rest: rest.clone(),
        normal,
        skin: joints.iter().copied().zip(weights.iter().copied()).collect(),
        vertex_particle,
        particle_vertex,
        private: false,
        moved: false,
    })
}

fn skin_matrix(joints: &[Mat4], (index, weight): ([u16; 4], [f32; 4])) -> Mat4 {
    let mut m = Mat4::ZERO;
    for i in 0..4 {
        if weight[i] != 0.0 {
            if let Some(j) = joints.get(index[i] as usize) {
                m += *j * weight[i];
            }
        }
    }
    m
}

fn new_cloth(file: &Ropa2, targets: &[Target], has_vertex: Vec<bool>) -> Cloth {
    let n = file.particles.len();
    let mut pinned = vec![false; n];
    let mut pairs = Vec::new();
    let mut drivers = Vec::new();
    for link in &file.links {
        match *link {
            Link::Pair { a, b, min, max } => pairs.push(Pair { a, b, min, max }),
            Link::Driver { particle, min, max } => {
                if min == 0.0 && max == 0.0 {
                    if let Some(p) = pinned.get_mut(particle as usize) {
                        *p = true;
                    }
                }
                drivers.push(Driver { particle, min, max });
            }
        }
    }
    let inverse_mass = file.particles.iter().map(|p| p.inverse_mass()).collect();
    Cloth::new(targets.iter().map(|t| t.pos).collect(), inverse_mass, pinned, has_vertex, pairs, drivers)
}

#[allow(clippy::type_complexity)]
fn step(
    settings: Res<ClothSettings>,
    time: Res<Time>,
    inverse_bindposes: Res<Assets<SkinnedMeshInverseBindposes>>,
    mut meshes: ResMut<Assets<Mesh>>,
    globals: Query<&GlobalTransform>,
    mut parts: Query<(&mut ClothPart, &SkinnedMesh, &mut Mesh3d)>,
    mut joints: Local<Vec<Mat4>>,
    mut targets: Local<Vec<Target>>,
) {
    let dt = time.delta_secs();
    for (mut part, skinned, mut mesh3d) in &mut parts {
        let part = &mut *part;
        if !settings.enabled {
            if part.moved {
                if let Some(mesh) = meshes.get_mut(&mesh3d.0) {
                    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, part.rest.clone());
                }
                part.moved = false;
                part.cloth = None;
            }
            continue;
        }
        if dt <= 0.0 {
            continue;
        }
        let Some(binds) = inverse_bindposes.get(&skinned.inverse_bindposes) else { continue };
        joints.clear();
        joints.extend(skinned.joints.iter().zip(binds.iter()).map(|(j, ib)| {
            globals.get(*j).map_or(Mat4::IDENTITY, |g| g.to_matrix() * *ib)
        }));
        targets.clear();
        targets.extend(part.particle_vertex.iter().map(|v| match v {
            Some(v) => {
                let v = *v as usize;
                let m = skin_matrix(&joints, part.skin[v]);
                let pos = m.transform_point3(Vec3::from_array(part.rest[v]));
                let dir = m.transform_vector3(Vec3::from_array(part.normal[v])).normalize_or_zero();
                Target { pos: pos.to_array(), dir: dir.to_array() }
            }
            None => Target { pos: [0.0; 3], dir: [0.0, 1.0, 0.0] },
        }));
        if part.cloth.is_none() {
            let has_vertex = part.particle_vertex.iter().map(Option::is_some).collect();
            part.cloth = Some(new_cloth(&part.file, &targets, has_vertex));
        }
        let Some(cloth) = part.cloth.as_mut() else { continue };
        cloth.step(&settings.params, dt, &targets);
        // With the upload budget used up, a changed mesh would be gone for a frame (doc 54): keep the last shape.
        if crate::map_render::render_upload_backlog() {
            continue;
        }
        if !part.private {
            let Some(clone) = meshes.get(&mesh3d.0).cloned() else { continue };
            mesh3d.0 = meshes.add(clone);
            part.private = true;
        }
        let positions: Vec<[f32; 3]> = part
            .rest
            .iter()
            .enumerate()
            .map(|(v, rest)| match part.vertex_particle[v] {
                Some(p) => {
                    let m = skin_matrix(&joints, part.skin[v]);
                    if m.determinant().abs() < 1e-8 {
                        return *rest;
                    }
                    m.inverse().transform_point3(Vec3::from_array(cloth.pos[p as usize])).to_array()
                }
                None => *rest,
            })
            .collect();
        if let Some(mesh) = meshes.get_mut(&mesh3d.0) {
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
            part.moved = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_maps_model_files_to_cloth_files() {
        let catalog = serde_json::json!({"components": [{"models": [{"lods": [
            {"model_id": "00000dcc03e38811", "arena_asset_id": "c76288edc9549780"}]}]}]});
        assert_eq!(model_to_cloth(&catalog).get(&0x0000_0dcc_03e3_8811), Some(&0xc762_88ed_c954_9780));
        assert_eq!(parse_id("0x00000DCC03E38811"), Some(0x0000_0dcc_03e3_8811));
    }

    #[test]
    fn a_named_cloth_file_wins_over_the_catalog() {
        let map = HashMap::from([(0x11u64, 0x22u64)]);
        let by_model = GltfExtras { value: r#"{"rx2":"0x0000000000000011"}"#.into() };
        let named = GltfExtras { value: r#"{"rx2":"0x0000000000000011","ropa":"0x33"}"#.into() };
        assert_eq!(cloth_of(&by_model, Some(&map)), Some(0x22));
        assert_eq!(cloth_of(&named, Some(&map)), Some(0x33));
        assert_eq!(cloth_of(&by_model, None), None);
    }

    #[test]
    fn skin_matrix_blends_by_weight() {
        let joints = [Mat4::from_translation(Vec3::X), Mat4::from_translation(Vec3::Y)];
        let m = skin_matrix(&joints, ([0, 1, 0, 0], [0.5, 0.5, 0.0, 0.0]));
        assert!(m.transform_point3(Vec3::ZERO).distance(Vec3::new(0.5, 0.5, 0.0)) < 1e-6);
    }

    #[test]
    fn zero_leash_drivers_pin_their_particles() {
        let file = Ropa2 {
            particles: vec![skate_data::ropa2::Particle { rest: [0.0; 3], mass: 1.0 }; 2],
            links: vec![Link::Driver { particle: 0, min: 0.0, max: 0.0 }, Link::Driver { particle: 1, min: 0.0, max: 0.1 }],
            ..Default::default()
        };
        let t = [Target { pos: [0.0; 3], dir: [0.0, 1.0, 0.0] }; 2];
        let cloth = new_cloth(&file, &t, vec![true, true]);
        assert_eq!(cloth.pinned, vec![true, false]);
    }
}
