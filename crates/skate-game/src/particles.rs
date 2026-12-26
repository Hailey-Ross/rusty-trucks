//! Sk8::ParticleSystem in the game: effects.json and the particle textures from setup, the core
//! `ParticleManager` stepped on the fixed tick, the wheel landing trigger and one camera-facing quad batch per
//! type. Retail addresses and what is not retail yet: docs/hails-additions/51-particles.md.
use std::collections::{BTreeMap, HashMap};

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::{NoFrustumCulling, VisibilitySystems},
    image::{CompressedImageFormats, ImageSampler, ImageType},
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use skate_audio::player::{rolling::Landed, state::NO_MATERIAL};
use skate_core::particles::{Constants, EffectId, EmitterDef, INVALID_TYPE, ParticleManager};
use skate_data::particles::EffectsFile;

const EFFECTS: &str = "private/particles/effects.json";
const TEXTURES: &str = "private/particles";
/// EAF8 row the local player's controller reads (record +152 bit 31).
const LOCAL_SURFACES: &str = "local";
/// AudioSurfaceMap word +0x2C: the particle surface id.
const SURFACE_WORD: usize = 11;

pub(crate) struct ParticlesPlugin;

impl Plugin for ParticlesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup)
            .add_systems(FixedUpdate, tick.after(crate::game_audio::skate_events::observe))
            .add_systems(
                PostUpdate,
                draw.after(bevy::transform::TransformSystems::Propagate).before(VisibilitySystems::CheckVisibility),
            );
    }
}

/// The skater controller's wheel slots (8279A2D0) for the local player.
#[derive(Clone, Debug, Default)]
pub(crate) struct WheelTrigger {
    /// Surface id -> emitter index of the `land` slot.
    land: BTreeMap<u32, Option<usize>>,
    /// AudioSurfaceMap word +0x2C per material (row 94 for materials past it).
    surface_ids: Vec<i32>,
    landed: [Landed; 4],
}

impl WheelTrigger {
    fn new(file: &EffectsFile) -> Self {
        let land = file
            .skater_surfaces
            .get(LOCAL_SURFACES)
            .map(|rows| {
                rows.iter().map(|r| (r.surface, r.land.as_deref().and_then(|id| file.index_of(id)))).collect()
            })
            .unwrap_or_default();
        Self { land, ..Self::default() }
    }

    /// The surface id of a wheel material: the fallback for no contact or an id outside the surface map.
    pub(crate) fn surface_id(&self, material: u32, constants: &Constants) -> u32 {
        let fallback = constants.fallback_surface;
        if material == NO_MATERIAL || self.surface_ids.is_empty() {
            return fallback;
        }
        let row = (material as usize).min(self.surface_ids.len() - 1);
        let id = u32::try_from(self.surface_ids[row]).unwrap_or(fallback);
        if self.land.contains_key(&id) { id } else { fallback }
    }

    /// One fixed tick: per wheel, the emitter to create where its landed latch rose (one-shot).
    pub(crate) fn landings(&mut self, contact: [bool; 4], material: [u32; 4], constants: &Constants) -> [Option<usize>; 4] {
        std::array::from_fn(|w| {
            let before = self.landed[w].latched();
            self.landed[w].step(contact[w]);
            if before || !self.landed[w].latched() {
                return None;
            }
            self.land.get(&self.surface_id(material[w], constants)).copied().flatten()
        })
    }
}

#[derive(Resource)]
pub(crate) struct Particles {
    pub defs: Vec<EmitterDef>,
    pub constants: Constants,
    pub manager: ParticleManager,
    wheels: WheelTrigger,
    one_shots: Vec<EffectId>,
}

impl Particles {
    pub(crate) fn from_file(file: &EffectsFile) -> Self {
        Self {
            defs: file.defs(),
            constants: file.constants.to_constants(),
            manager: ParticleManager::new(0),
            wheels: WheelTrigger::new(file),
            one_shots: Vec::new(),
        }
    }

    /// A one-shot effect is released once its emission is over and its particles are gone.
    fn release_finished(&mut self) {
        let (defs, manager) = (&self.defs, &mut self.manager);
        self.one_shots.retain(|&id| {
            let Some(effect) = manager.get_mut(id) else { return false };
            let def = &defs[effect.def];
            let done = def.emission_duration > 0.0 && effect.emitter.time > def.emission_duration && effect.count == 0;
            if done {
                effect.held = false;
            }
            !done
        });
    }

    /// Controllers, then the manager update (827991A0 order).
    pub(crate) fn step(&mut self, wheels: Option<([bool; 4], [u32; 4], [[f32; 3]; 4])>, simulate: bool, dt: f32) {
        self.manager.simulate = simulate;
        if let Some((contact, material, position)) = wheels {
            for (w, def) in self.wheels.landings(contact, material, &self.constants).into_iter().enumerate() {
                let Some(def) = def else { continue };
                let at = skate_core::particles::Transform::at(position[w]);
                if let Some(id) = self.manager.create(&self.defs, def, at, &self.constants) {
                    self.one_shots.push(id);
                }
            }
        }
        self.manager.update(&self.defs, &self.constants, dt);
        self.release_finished();
    }
}

fn load_png(path: &std::path::Path) -> Result<Image, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    Image::from_buffer(
        &bytes,
        ImageType::MimeType("image/png"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::default(),
        RenderAssetUsages::RENDER_WORLD,
    )
    .map_err(|e| e.to_string())
}

struct Batch {
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
    entity: Entity,
    texture: Option<String>,
    drawn: usize,
}

#[derive(Resource)]
struct ParticleDraw {
    textures: HashMap<String, Handle<Image>>,
    batches: Vec<Batch>,
}

fn empty_mesh() -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, Vec::<[f32; 3]>::new())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, Vec::<[f32; 3]>::new())
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, Vec::<[f32; 4]>::new())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, Vec::<[f32; 2]>::new())
        .with_inserted_indices(Indices::U32(Vec::new()))
}

fn setup(
    mut commands: Commands,
    config: Res<crate::config::Config>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let path = config.asset_root.join(EFFECTS);
    let file = match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| EffectsFile::parse(&t)) {
        Ok(file) => file,
        Err(error) => {
            info!("Particles disabled ({}): {error}", path.display());
            return;
        }
    };
    let mut textures = HashMap::new();
    for def in &file.emitters {
        if def.texture.is_empty() || textures.contains_key(&def.texture) {
            continue;
        }
        let png = config.asset_root.join(TEXTURES).join(format!("{}.png", def.texture));
        match load_png(&png) {
            Ok(image) => {
                textures.insert(def.texture.clone(), images.add(image));
            }
            Err(error) => info!("Particle texture {} not loaded: {error}", png.display()),
        }
    }
    let batches = (0..usize::from(INVALID_TYPE))
        .map(|type_id| {
            let mesh = meshes.add(empty_mesh());
            let material = materials.add(StandardMaterial {
                base_color: Color::WHITE,
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                double_sided: true,
                cull_mode: None,
                ..default()
            });
            let entity = commands
                .spawn((
                    Name::new(format!("particles type {type_id}")),
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    Transform::default(),
                    NoFrustumCulling,
                ))
                .id();
            Batch { mesh, material, entity, texture: None, drawn: 0 }
        })
        .collect();
    commands.insert_resource(Particles::from_file(&file));
    commands.insert_resource(ParticleDraw { textures, batches });
}

fn tick(
    particles: Option<ResMut<Particles>>,
    cues: Option<Res<crate::game_audio::skate_events::Cues>>,
    library: Option<Res<crate::game_audio::Library>>,
    replay: Option<Res<crate::replay::Replay>>,
    time: Res<Time>,
) {
    let Some(mut particles) = particles else { return };
    if let Some(library) = library.filter(|l| l.is_changed()) {
        particles.wheels.surface_ids =
            library.player_tuning().surface_table.iter().map(|row| row[SURFACE_WORD]).collect();
    }
    let simulate = !replay.is_some_and(|r| r.active);
    let wheels = cues.map(|c| {
        let a = &c.raw.audio;
        (a.wheel_contact, a.wheel_material, a.wheel_position)
    });
    particles.step(wheels, simulate, time.delta_secs());
}

fn take3(mesh: &mut Mesh, id: bevy::mesh::MeshVertexAttribute) -> Vec<[f32; 3]> {
    match mesh.remove_attribute(id) {
        Some(VertexAttributeValues::Float32x3(mut v)) => {
            v.clear();
            v
        }
        _ => Vec::new(),
    }
}

/// Per type 0..14 (82D9B508 / 82D9BEA0): camera-facing quads of every effect in list order, the effect skipped
/// (count 0) when behind the camera.
fn draw(
    particles: Option<ResMut<Particles>>,
    state: Option<ResMut<ParticleDraw>>,
    camera: Query<&GlobalTransform, With<crate::camera::GameplayCamera>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut anchors: Query<(&mut Transform, &mut GlobalTransform), Without<crate::camera::GameplayCamera>>,
) {
    let (Some(mut particles), Some(mut state)) = (particles, state) else { return };
    let Some(view) = camera.iter().next() else { return };
    let (eye, rotation) = (view.translation(), view.to_scale_rotation_translation().1);
    let forward = view.forward().as_vec3();
    let half_scale = particles.constants.quad_half_size;
    let ParticleDraw { textures, batches } = &mut *state;
    let Particles { defs, manager, .. } = &mut *particles;
    for (type_id, batch) in batches.iter_mut().enumerate() {
        let list = &mut manager.lists[type_id];
        let mut first: Option<(Vec3, &str)> = None;
        let mut quads = 0;
        for effect in list.iter_mut() {
            let origin = Vec3::from_array(effect.transform.origin);
            if forward.dot(origin - eye) < 0.0 {
                effect.count = 0;
                continue;
            }
            if first.is_none() {
                first = Some((origin, defs[effect.def].texture.as_str()));
            }
            quads += effect.emitter.particles.len();
        }
        let texture = first.and_then(|(_, name)| textures.get(name).map(|h| (name, h)));
        if texture.is_none() {
            quads = 0;
        }
        if quads == 0 && batch.drawn == 0 {
            continue;
        }
        if let Some((name, handle)) = texture
            && batch.texture.as_deref() != Some(name)
        {
            if let Some(material) = materials.get_mut(&batch.material) {
                material.base_color_texture = Some(handle.clone());
            }
            batch.texture = Some(name.to_owned());
        }
        let Some(mesh) = meshes.get_mut(&batch.mesh) else { continue };
        let anchor = first.map_or(Vec3::ZERO, |(origin, _)| origin);
        let mut positions = take3(mesh, Mesh::ATTRIBUTE_POSITION);
        let mut normals = take3(mesh, Mesh::ATTRIBUTE_NORMAL);
        let mut colors = match mesh.remove_attribute(Mesh::ATTRIBUTE_COLOR) {
            Some(VertexAttributeValues::Float32x4(mut v)) => {
                v.clear();
                v
            }
            _ => Vec::new(),
        };
        let mut uvs = match mesh.remove_attribute(Mesh::ATTRIBUTE_UV_0) {
            Some(VertexAttributeValues::Float32x2(mut v)) => {
                v.clear();
                v
            }
            _ => Vec::new(),
        };
        let mut indices = match mesh.remove_indices() {
            Some(Indices::U32(mut v)) => {
                v.clear();
                v
            }
            _ => Vec::new(),
        };
        if quads > 0 {
            let normal = (-forward).to_array();
            for effect in list.iter().filter(|e| forward.dot(Vec3::from_array(e.transform.origin) - eye) >= 0.0) {
                for p in &effect.emitter.particles {
                    let half = p.size * half_scale;
                    let spin = rotation * Quat::from_euler(EulerRot::XYZ, p.rotation[0], p.rotation[1], p.rotation[2]);
                    let (right, up) = (spin * Vec3::X * half, spin * Vec3::Y * half);
                    let center = Vec3::from_array(p.position) - anchor;
                    let base = positions.len() as u32;
                    for (corner, uv) in [(-right - up, [0.0, 1.0]), (right - up, [1.0, 1.0]), (right + up, [1.0, 0.0]), (-right + up, [0.0, 0.0])] {
                        positions.push((center + corner).to_array());
                        normals.push(normal);
                        colors.push(p.color);
                        uvs.push(uv);
                    }
                    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
                }
            }
        }
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
        mesh.insert_indices(Indices::U32(indices));
        batch.drawn = quads;
        if let Ok((mut transform, mut global)) = anchors.get_mut(batch.entity) {
            transform.translation = anchor;
            *global = GlobalTransform::from_translation(anchor);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"{"version": 1, "constants": {},
        "emitters": [
            {"id": "dustland", "key": "1E45C441", "type": 3, "texture": "dust", "life": 0.3, "life_variance": 0.1,
             "scale": 0.2, "scale_variance": 0.2, "emission_rate": 10, "emission_rate_variance": 3,
             "emission_duration": 0.1, "fade_in_pct": 10, "fade_out_pct": 50},
            {"id": "grassland", "key": "F4688E7E", "type": 6, "texture": "grass", "life": 0.3,
             "emission_rate": 10, "emission_duration": 0.1, "fade_in_pct": 10, "fade_out_pct": 50},
            {"id": "invalid", "key": "74E2E0A0", "type": 15}],
        "skater_surfaces": {"local": [
            {"surface": 0, "land": "dustland"}, {"surface": 1, "land": "grassland"}, {"surface": 3, "land": "invalid"}]},
        "props": [], "world_locators": [], "ambient": []}"#;

    fn particles() -> Particles {
        let mut p = Particles::from_file(&EffectsFile::parse(FILE).unwrap());
        // Materials 0..2: surface 0, 1, 2 (2 is not in the map).
        p.wheels.surface_ids = vec![0, 1, 2];
        p
    }

    const DT: f32 = 1.0 / 60.0;

    fn run(p: &mut Particles, frames: usize, contact: bool, material: u32) {
        for _ in 0..frames {
            p.step(Some(([contact; 4], [material; 4], [[0.0; 3]; 4])), true, DT);
        }
    }

    #[test]
    fn surface_ids_follow_the_map_and_fall_back() {
        let p = particles();
        let c = &p.constants;
        assert_eq!(p.wheels.surface_id(0, c), 0);
        assert_eq!(p.wheels.surface_id(1, c), 1);
        assert_eq!(p.wheels.surface_id(2, c), 3, "an id missing from the map uses the fallback");
        assert_eq!(p.wheels.surface_id(50, c), 3, "past the table: the last row (id 2), not in the map");
        assert_eq!(p.wheels.surface_id(NO_MATERIAL, c), 3);
    }

    #[test]
    fn landing_after_more_than_five_air_frames_creates_one_effect_per_wheel() {
        let mut p = particles();
        run(&mut p, 10, false, NO_MATERIAL);
        run(&mut p, 1, true, 0);
        assert_eq!(p.manager.live_effects(3), 4);
        run(&mut p, 5, true, 0);
        assert_eq!(p.manager.live_effects(3), 4, "one-shot: no new effects while rolling");
    }

    #[test]
    fn short_hops_do_not_trigger() {
        let mut p = particles();
        run(&mut p, 10, false, NO_MATERIAL);
        run(&mut p, 30, true, 0);
        p.manager = ParticleManager::new(0);
        p.one_shots.clear();
        run(&mut p, 5, false, NO_MATERIAL);
        run(&mut p, 1, true, 0);
        assert_eq!(p.manager.live_effects(3), 0);
    }

    #[test]
    fn surfaces_pick_the_land_slot() {
        let mut p = particles();
        run(&mut p, 10, false, NO_MATERIAL);
        run(&mut p, 1, true, 1);
        assert_eq!((p.manager.live_effects(3), p.manager.live_effects(6)), (0, 4));
        let mut p = particles();
        run(&mut p, 10, false, NO_MATERIAL);
        run(&mut p, 1, true, 2);
        assert_eq!(p.manager.live_effects(15), 0, "the fallback surface's invalid row creates nothing");
    }

    #[test]
    fn one_shot_effects_end_after_their_particles() {
        let mut p = particles();
        run(&mut p, 10, false, NO_MATERIAL);
        run(&mut p, 1, true, 0);
        assert!(p.manager.lists[3].iter().all(|e| e.count > 0));
        run(&mut p, 60, true, 0);
        assert_eq!(p.manager.live_effects(3), 0);
        assert!(p.one_shots.is_empty());
    }

    #[test]
    fn frozen_manager_creates_nothing() {
        let mut p = particles();
        run(&mut p, 10, false, NO_MATERIAL);
        p.step(Some(([true; 4], [0; 4], [[0.0; 3]; 4])), false, DT);
        assert_eq!(p.manager.live_effects(3), 0);
    }
}
