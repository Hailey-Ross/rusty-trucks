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
use skate_core::particles::{Constants, Density, EffectId, EmitterDef, INVALID_TYPE, ParticleManager};
use skate_data::particles::EffectsFile;

const EFFECTS: &str = "private/particles/effects.json";
const TEXTURES: &str = "private/particles";
/// EAF8 row the local player's controller reads (record +152 bit 31).
const LOCAL_SURFACES: &str = "local";
const SPLASH: &str = "splash";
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
    /// Surface id -> emitter index of the looping `slide` and `roll_rear` slots.
    slide: BTreeMap<u32, Option<usize>>,
    roll_rear: BTreeMap<u32, Option<usize>>,
    /// The looping slots' live effects per wheel: (effect, emitter index).
    sliding: [Option<(EffectId, usize)>; 4],
    rolling: [Option<(EffectId, usize)>; 4],
    /// AudioSurfaceMap word +0x2C per material (row 94 for materials past it).
    surface_ids: Vec<i32>,
    landed: [Landed; 4],
}

impl WheelTrigger {
    fn new(file: &EffectsFile) -> Self {
        let slot = |pick: fn(&skate_data::particles::SurfaceRow) -> Option<&str>| -> BTreeMap<u32, Option<usize>> {
            file.skater_surfaces
                .get(LOCAL_SURFACES)
                .map(|rows| rows.iter().map(|r| (r.surface, pick(r).and_then(|id| file.index_of(id)))).collect())
                .unwrap_or_default()
        };
        Self {
            land: slot(|r| r.land.as_deref()),
            slide: slot(|r| r.slide.as_deref()),
            roll_rear: slot(|r| r.roll_rear.as_deref()),
            ..Self::default()
        }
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

/// The skater record fields the controller reads (audio state `+0`, `+620..`, `+208`, `+232`, `+812`).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SkaterInput {
    pub skater: [f32; 3],
    pub under_water: bool,
    pub contact: [bool; 4],
    pub material: [u32; 4],
    pub position: [[f32; 3]; 4],
    pub ground_speed: f32,
    pub slip: f32,
}

#[derive(Resource)]
pub(crate) struct Particles {
    pub defs: Vec<EmitterDef>,
    pub constants: Constants,
    pub manager: ParticleManager,
    wheels: WheelTrigger,
    one_shots: Vec<EffectId>,
    /// The under-water `splash` (type 9) emitter and its live effect.
    splash_def: Option<usize>,
    splash: Option<EffectId>,
    /// Emitter ids in `defs` order, for mods naming an effect.
    ids: Vec<String>,
    /// Mod effects by (owner, key): the effect and its emitter index.
    mod_effects: BTreeMap<(String, String), (EffectId, usize)>,
    /// The rows from setup; mod rows are laid over them by id (`mod_define`).
    base_rows: Vec<skate_data::particles::EmitterRow>,
    /// Mod field overrides by (owner, emitter id), applied in owner order over `base_rows`.
    mod_rows: BTreeMap<(String, String), serde_json::Map<String, serde_json::Value>>,
}

/// Releases every particle effect a stopped mod started.
pub(crate) fn clear_owner(world: &mut World, owner: &str) {
    if let Some(mut particles) = world.get_resource_mut::<Particles>() {
        particles.mod_clear(owner);
    }
}

/// 82D9AA00 builds the corners with Rz * Ry * Rx over the camera rows right, up, forward; Bevy's camera Z points back,
/// so the x and y angles flip sign (doc 51, "Corner rotation").
fn corner_spin(r: [f32; 3]) -> Quat {
    Quat::from_rotation_z(r[2]) * Quat::from_rotation_y(-r[1]) * Quat::from_rotation_x(-r[0])
}

impl Particles {
    pub(crate) fn from_file(file: &EffectsFile) -> Self {
        let constants = file.constants.to_constants();
        Self {
            defs: file.defs(),
            manager: ParticleManager::new(constants.rng_seed),
            constants,
            wheels: WheelTrigger::new(file),
            one_shots: Vec::new(),
            splash_def: file.index_of(SPLASH),
            splash: None,
            ids: file.emitters.iter().map(|e| e.id.clone()).collect(),
            mod_effects: BTreeMap::new(),
            base_rows: file.emitters.clone(),
            mod_rows: BTreeMap::new(),
        }
    }

    /// `sdk.particles.define`: lays `fields` over the emitter row `effect` (a new id starts from the defaults). Only
    /// row fields are accepted, the type must be a retail type (0..15) and the texture one setup exported.
    pub(crate) fn mod_define(&mut self, owner: &str, effect: &str, fields: serde_json::Map<String, serde_json::Value>)
        -> Result<(), String> {
        let known = serde_json::to_value(skate_data::particles::EmitterRow::default()).map_err(|e| e.to_string())?;
        if let Some(bad) = fields.keys().find(|k| *k == "id" || known.get(k.as_str()).is_none()) {
            return Err(format!("particle field {bad:?} is not an emitter row field"));
        }
        let slot = (owner.to_owned(), effect.to_owned());
        let before = self.mod_rows.insert(slot.clone(), fields);
        if let Err(e) = self.rebuild_defs() {
            match before {
                Some(old) => self.mod_rows.insert(slot, old),
                None => self.mod_rows.remove(&slot),
            };
            self.rebuild_defs()?;
            return Err(e);
        }
        Ok(())
    }

    /// Base rows with every mod's fields over them; ids added by mods stay at the end so effect indexes hold. A removed
    /// mod row falls back to its base row, or for an id only a mod added, to the defaults with no texture.
    fn rebuild_defs(&mut self) -> Result<(), String> {
        let textures: Vec<&str> = self.base_rows.iter().map(|r| r.texture.as_str()).collect();
        let mut defs = Vec::with_capacity(self.ids.len());
        let mut ids = self.ids.clone();
        for ((_, id), _) in &self.mod_rows {
            if !ids.contains(id) {
                ids.push(id.clone());
            }
        }
        for id in &ids {
            let mut row = match self.base_rows.iter().find(|r| &r.id == id) {
                Some(r) => serde_json::to_value(r).map_err(|e| e.to_string())?,
                None => serde_json::to_value(skate_data::particles::EmitterRow { id: id.clone(), ..Default::default() })
                    .map_err(|e| e.to_string())?,
            };
            for ((_, rid), fields) in &self.mod_rows {
                if rid == id {
                    for (k, v) in fields {
                        row[k.as_str()] = v.clone();
                    }
                }
            }
            let row: skate_data::particles::EmitterRow =
                serde_json::from_value(row).map_err(|e| format!("particle effect {id:?}: {e}"))?;
            if self.mod_rows.keys().any(|(_, rid)| rid == id) {
                if row.type_id as usize >= INVALID_TYPE as usize {
                    return Err(format!("particle effect {id:?}: type {} is not a retail type", row.type_id));
                }
                if !textures.contains(&row.texture.as_str()) {
                    return Err(format!("particle effect {id:?}: texture {:?} was not exported", row.texture));
                }
            }
            defs.push(row.to_def());
        }
        self.defs = defs;
        self.ids = ids;
        Ok(())
    }

    /// `sdk.particles.spawn`: the same key with the same effect moves it; another effect replaces it.
    pub(crate) fn mod_spawn(&mut self, owner: &str, key: &str, effect: &str, position: [f32; 3]) -> Result<(), String> {
        let defined = self.base_rows.iter().any(|r| r.id == effect) || self.mod_rows.keys().any(|(_, id)| id == effect);
        let def = self.ids.iter().position(|id| id == effect).filter(|_| defined)
            .ok_or_else(|| format!("unknown particle effect {effect:?}"))?;
        let at = skate_core::particles::Transform::at(position);
        let slot = (owner.to_owned(), key.to_owned());
        if let Some(&(id, d)) = self.mod_effects.get(&slot) {
            if d == def {
                if let Some(e) = self.manager.get_mut(id) {
                    e.transform = at;
                    return Ok(());
                }
            }
            self.manager.release(id);
            self.mod_effects.remove(&slot);
        }
        let id = self.manager.create(&self.defs, def, at, &self.constants)
            .ok_or_else(|| format!("particle effect {effect:?} not created (type full or invalid)"))?;
        self.mod_effects.insert(slot, (id, def));
        Ok(())
    }

    pub(crate) fn mod_stop(&mut self, owner: &str, key: &str) {
        if let Some((id, _)) = self.mod_effects.remove(&(owner.to_owned(), key.to_owned())) {
            self.manager.release(id);
        }
    }

    fn mod_clear(&mut self, owner: &str) {
        let keys: Vec<_> = self.mod_effects.keys().filter(|(o, _)| o == owner).cloned().collect();
        for k in keys {
            if let Some((id, _)) = self.mod_effects.remove(&k) {
                self.manager.release(id);
            }
        }
        let before = self.mod_rows.len();
        self.mod_rows.retain(|(o, _), _| o != owner);
        if self.mod_rows.len() != before {
            let _ = self.rebuild_defs();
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

    pub(crate) fn has_splash(&self) -> bool {
        self.splash_def.is_some()
    }

    /// 8279A2D0 start: while the skater is under water a `splash` follows the skater point; released when it clears.
    fn under_water(&mut self, input: &SkaterInput) {
        let at = skate_core::particles::Transform::at(input.skater);
        match (self.splash, input.under_water) {
            (None, true) => {
                self.splash = self.splash_def.and_then(|def| self.manager.create(&self.defs, def, at, &self.constants));
            }
            (Some(id), true) => {
                if let Some(effect) = self.manager.get_mut(id) {
                    effect.transform = at;
                }
            }
            (Some(id), false) => {
                self.manager.release(id);
                self.splash = None;
            }
            (None, false) => {}
        }
    }

    /// The looping wheel slots (8279A774 rear roll, 8279A8A4 slide): each frame the slot's effect is stopped, then
    /// emits again while its condition holds; a surface change re-creates it; no effect for the surface releases it.
    fn loops(&mut self, wheels: &SkaterInput) {
        let c = &self.constants;
        let moving = wheels.ground_speed > c.wheel_speed_gate;
        for w in 0..4 {
            let latched = self.wheels.landed[w].latched();
            let surface = self.wheels.surface_id(wheels.material[w], c);
            let at = skate_core::particles::Transform::at(wheels.position[w]);
            let slide = (latched && moving && wheels.slip != c.wheel_slip_gate)
                .then(|| self.wheels.slide.get(&surface).copied().flatten())
                .flatten();
            let roll = (w >= 2 && latched && moving).then(|| self.wheels.roll_rear.get(&surface).copied().flatten()).flatten();
            let (manager, defs) = (&mut self.manager, &self.defs);
            for (slot, want) in [(&mut self.wheels.sliding[w], slide), (&mut self.wheels.rolling[w], roll)] {
                if let Some((id, _)) = *slot {
                    manager.set_emitting(id, false);
                }
                match (*slot, want) {
                    (Some((id, have)), Some(def)) if have == def => {
                        manager.set_emitting(id, true);
                        if let Some(effect) = manager.get_mut(id) {
                            effect.transform = at;
                        }
                    }
                    (old, Some(def)) => {
                        if let Some((id, _)) = old {
                            manager.release(id);
                        }
                        *slot = manager.create(defs, def, at, c).map(|id| (id, def));
                    }
                    (_, None) => {}
                }
            }
        }
    }

    /// Controllers, then the manager update (827991A0 order).
    pub(crate) fn step(&mut self, wheels: Option<SkaterInput>, simulate: bool, dt: f32) {
        self.manager.simulate = simulate;
        if let Some(input) = &wheels {
            self.under_water(input);
            let (contact, material, position) = (input.contact, input.material, input.position);
            for (w, def) in self.wheels.landings(contact, material, &self.constants).into_iter().enumerate() {
                let Some(def) = def else { continue };
                let at = skate_core::particles::Transform::at(position[w]);
                if let Some(id) = self.manager.create(&self.defs, def, at, &self.constants) {
                    self.one_shots.push(id);
                }
            }
            self.loops(input);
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
    menu: Option<Res<crate::graphics_menu::Menu>>,
) {
    let Some(mut particles) = particles else { return };
    particles.manager.density = menu.map_or(Density::FULL, |m| m.particle_density());
    if let Some(library) = library.filter(|l| l.is_changed()) {
        particles.wheels.surface_ids =
            library.player_tuning().surface_table.iter().map(|row| row[SURFACE_WORD]).collect();
    }
    let simulate = !replay.is_some_and(|r| r.active);
    let wheels = cues.map(|c| {
        let a = &c.raw.audio;
        SkaterInput {
            skater: a.com_position,
            under_water: a.under_water,
            contact: a.wheel_contact,
            material: a.wheel_material,
            position: a.wheel_position,
            ground_speed: a.ground_speed,
            slip: a.slip,
        }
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
                    let spin = rotation * corner_spin(p.rotation);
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

    #[test]
    fn corners_follow_the_retail_matrix_with_forward_flipped_to_bevy() {
        let (rx, ry, rz) = (0.3f32, -0.7f32, 1.1f32);
        let (sx, cx, sy, cy, sz, cz) = (rx.sin(), rx.cos(), ry.sin(), ry.cos(), rz.sin(), rz.cos());
        let right = Vec3::new(cy * cz, cy * sz, -sy);
        let up = Vec3::new(sx * sy * cz - cx * sz, sx * sy * sz + cx * cz, sx * cy);
        let flip = Vec3::new(1.0, 1.0, -1.0);
        let spin = corner_spin([rx, ry, rz]);
        assert!((spin * Vec3::X - right * flip).length() < 1e-5);
        assert!((spin * Vec3::Y - up * flip).length() < 1e-5);
    }

    const FILE: &str = r#"{"version": 1, "constants": {},
        "emitters": [
            {"id": "dustland", "key": "1E45C441", "type": 3, "texture": "dust", "life": 0.3, "life_variance": 0.1,
             "scale": 0.2, "scale_variance": 0.2, "emission_rate": 10, "emission_rate_variance": 3,
             "emission_duration": 0.1, "fade_in_pct": 10, "fade_out_pct": 50},
            {"id": "grassland", "key": "F4688E7E", "type": 6, "texture": "grass", "life": 0.3,
             "emission_rate": 10, "emission_duration": 0.1, "fade_in_pct": 10, "fade_out_pct": 50},
            {"id": "dustslide", "key": "0C24A1A6", "type": 4, "texture": "dust", "life": 0.3,
             "emission_rate": 10, "emission_duration": 0, "fade_in_pct": 10, "fade_out_pct": 50},
            {"id": "grassslide", "key": "39B33AE0", "type": 7, "texture": "grass", "life": 0.3,
             "emission_rate": 10, "emission_duration": 0, "fade_in_pct": 10, "fade_out_pct": 50},
            {"id": "pebble", "key": "27295041", "type": 5, "texture": "dust", "life": 0.3,
             "emission_rate": 10, "emission_duration": 0, "fade_in_pct": 10, "fade_out_pct": 50},
            {"id": "splash", "key": "3962AB63", "type": 9, "texture": "water", "life": 0.5,
             "emission_rate": 10, "emission_duration": 0, "fade_in_pct": 10, "fade_out_pct": 50},
            {"id": "invalid", "key": "74E2E0A0", "type": 15}],
        "skater_surfaces": {"local": [
            {"surface": 0, "land": "dustland", "slide": "dustslide", "roll_rear": "pebble"},
            {"surface": 1, "land": "grassland", "slide": "grassslide", "roll_rear": "invalid"},
            {"surface": 3, "land": "invalid", "slide": "invalid", "roll_rear": "invalid"}]},
        "props": [], "world_locators": [], "ambient": []}"#;

    fn particles() -> Particles {
        let mut p = Particles::from_file(&EffectsFile::parse(FILE).unwrap());
        // Materials 0..2: surface 0, 1, 2 (2 is not in the map).
        p.wheels.surface_ids = vec![0, 1, 2];
        p
    }

    const DT: f32 = 1.0 / 60.0;

    fn roll(p: &mut Particles, frames: usize, material: u32, speed: f32, slip: f32) {
        for _ in 0..frames {
            let input = SkaterInput { contact: [true; 4], material: [material; 4], ground_speed: speed, slip, ..SkaterInput::default() };
            p.step(Some(input), true, DT);
        }
    }
    fn live(p: &Particles, type_id: u8) -> usize {
        p.manager.lists[type_id as usize].iter().filter(|e| e.held && !e.stopped).count()
    }

    #[test]
    fn density_off_keeps_the_effects_but_spawns_no_particles() {
        let particle_count = |p: &Particles| p.manager.lists.iter().flatten().map(|e| e.emitter.particles.len()).sum::<usize>();
        let mut full = particles();
        let mut off = particles();
        off.manager.density = Density::OFF;
        for p in [&mut full, &mut off] {
            run(p, 10, false, 0);
            roll(p, 1, 0, 0.0, 0.0);
            roll(p, 3, 0, 5.0, 0.2);
        }
        assert_eq!(live(&off, 4), live(&full, 4));
        assert!(particle_count(&full) > 0);
        assert_eq!(particle_count(&off), 0);
    }

    #[test]
    fn rolling_on_concrete_kicks_pebbles_from_the_rear_wheels_and_slides_dust_from_all() {
        let mut p = particles();
        // In the air for more than 5 frames, then down: the landed latch is set (rolling.rs Landed).
        run(&mut p, 10, false, 0);
        roll(&mut p, 1, 0, 0.0, 0.0);
        roll(&mut p, 3, 0, 5.0, 0.2);
        assert_eq!(live(&p, 5), 2, "pebbles from wheels 2 and 3 only");
        assert_eq!(live(&p, 4), 4, "dust slide from every wheel");
        // The same effects keep emitting frame after frame (no re-create).
        let ids: Vec<_> = p.wheels.sliding.iter().map(|s| s.map(|(id, _)| id)).collect();
        roll(&mut p, 3, 0, 5.0, 0.2);
        assert_eq!(ids, p.wheels.sliding.iter().map(|s| s.map(|(id, _)| id)).collect::<Vec<_>>());
    }

    #[test]
    fn a_splash_follows_the_skater_under_water_and_is_released_when_out() {
        let mut p = particles();
        let step = |p: &mut Particles, under_water: bool, x: f32| {
            p.step(Some(SkaterInput { under_water, skater: [x, 1.0, 0.0], ..SkaterInput::default() }), true, DT);
        };
        step(&mut p, true, 0.0);
        let id = p.splash.expect("splash created");
        step(&mut p, true, 2.0);
        assert_eq!(p.splash, Some(id), "kept, not re-created");
        assert_eq!(p.manager.get_mut(id).unwrap().transform, skate_core::particles::Transform::at([2.0, 1.0, 0.0]));
        step(&mut p, false, 2.0);
        assert!(p.splash.is_none());
        assert!(p.manager.get_mut(id).is_none_or(|e| !e.held), "released");
    }

    #[test]
    fn slow_or_no_slip_stops_the_loops_and_a_surface_change_recreates_them() {
        let mut p = particles();
        // In the air for more than 5 frames, then down: the landed latch is set (rolling.rs Landed).
        run(&mut p, 10, false, 0);
        roll(&mut p, 1, 0, 0.0, 0.0);
        roll(&mut p, 2, 0, 5.0, 0.2);
        roll(&mut p, 1, 0, 5.0, 0.0);
        assert_eq!((live(&p, 4), live(&p, 5)), (0, 2), "no slip: slides stop, pebbles go on");
        roll(&mut p, 1, 0, 0.5, 0.2);
        assert_eq!((live(&p, 4), live(&p, 5)), (0, 0), "at or under the speed gate nothing emits");
        roll(&mut p, 1, 1, 5.0, 0.2);
        assert_eq!((live(&p, 7), live(&p, 4), live(&p, 5)), (4, 0, 0), "grass: grass slides, no pebbles");
    }

    fn run(p: &mut Particles, frames: usize, contact: bool, material: u32) {
        for _ in 0..frames {
            p.step(Some(SkaterInput { contact: [contact; 4], material: [material; 4], ..SkaterInput::default() }), true, DT);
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
    fn mods_start_move_stop_and_lose_their_effects_when_they_stop() {
        let mut p = particles();
        assert!(p.mod_spawn("m", "k", "nope", [0.0; 3]).is_err());
        p.mod_spawn("m", "k", "dustland", [0.0; 3]).unwrap();
        let (id, _) = p.mod_effects[&("m".into(), "k".into())];
        p.mod_spawn("m", "k", "dustland", [1.0, 2.0, 3.0]).unwrap();
        assert_eq!(p.mod_effects[&("m".into(), "k".into())].0, id);
        assert_eq!(p.manager.get_mut(id).unwrap().transform.origin, [1.0, 2.0, 3.0]);
        p.mod_spawn("m", "j", "dustland", [0.0; 3]).unwrap();
        p.mod_spawn("other", "k", "dustland", [0.0; 3]).unwrap();
        p.mod_stop("m", "k");
        assert!(p.manager.get_mut(id).is_none_or(|e| !e.held));
        p.mod_clear("m");
        assert_eq!(p.mod_effects.keys().map(|(o, k)| (o.as_str(), k.as_str())).collect::<Vec<_>>(), [("other", "k")]);
    }

    #[test]
    fn mods_define_rows_over_setup_and_lose_them_when_they_stop() {
        let mut p = particles();
        let life = p.defs[0].life;
        let fields = |v: serde_json::Value| v.as_object().unwrap().clone();
        p.mod_define("m", "dustland", fields(serde_json::json!({"life": 2.5}))).unwrap();
        assert_eq!(p.defs[0].life, 2.5);
        assert!(p.mod_define("m", "dustland", fields(serde_json::json!({"lief": 1.0}))).is_err());
        assert!(p.mod_define("m", "mine", fields(serde_json::json!({"type": 15, "texture": "dust"}))).is_err());
        assert!(p.mod_define("m", "mine", fields(serde_json::json!({"type": 3, "texture": "nope"}))).is_err());
        assert_eq!(p.defs[0].life, 2.5);
        p.mod_define("m", "mine", fields(serde_json::json!({"type": 3, "texture": "dust", "life": 1.0}))).unwrap();
        p.mod_spawn("m", "k", "mine", [0.0; 3]).unwrap();
        p.mod_clear("m");
        assert_eq!(p.defs[0].life, life);
        assert!(p.mod_effects.is_empty());
        assert!(p.mod_spawn("m", "k", "mine", [0.0; 3]).is_err());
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
        p.step(Some(SkaterInput { contact: [true; 4], material: [0; 4], ..SkaterInput::default() }), false, DT);
        assert_eq!(p.manager.live_effects(3), 0);
    }
}
