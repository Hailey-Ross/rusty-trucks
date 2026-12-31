//! A mod's own props in the game's light: the retail loose prop shader on their GLB materials, and mips for their pictures.
//! docs/hails-additions/59-custom-props.md#light
use crate::custom_props::NewModel;
use crate::retail_render::FrameStateData;
use bevy::asset::embedded_asset;
use bevy::image::ImageFilterMode;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, Face, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError, TextureFormat};
use bevy::shader::ShaderRef;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use std::collections::HashMap;

/// `material_dynamicobject` `default` of the disc, for an install without the exported rows.
const DISC_ROWS: [[f32; 4]; 2] = [[0.4, 1.0, 0.0, 0.0], [0.04, 0.04, 0.04, 0.0]];

#[derive(Clone, Debug, Default, PartialEq, ShaderType)]
pub(crate) struct PropParams {
    light: Vec4,
    rows: [Vec4; 2],
    shadow: Vec4,
    tint: Vec4,
    glow: Vec4,
    options: Vec4,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PropKey {
    two_sided: bool,
}

impl From<&PropMaterial> for PropKey {
    fn from(m: &PropMaterial) -> Self {
        Self { two_sided: m.two_sided }
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
#[bind_group_data(PropKey)]
pub(crate) struct PropMaterial {
    #[uniform(0)]
    params: PropParams,
    #[texture(1)]
    #[sampler(2)]
    diffuse: Option<Handle<Image>>,
    #[texture(3)]
    #[sampler(4)]
    normal: Option<Handle<Image>>,
    #[texture(5)]
    #[sampler(6)]
    rough: Option<Handle<Image>>,
    #[texture(7)]
    #[sampler(8)]
    glow: Option<Handle<Image>>,
    two_sided: bool,
}

impl Material for PropMaterial {
    fn fragment_shader() -> ShaderRef {
        bevy::asset::AssetPath::from(bevy::asset::embedded_path!("custom_prop_material.wgsl")).with_source("embedded").into()
    }

    fn specialize(
        _: &bevy::pbr::MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &bevy::mesh::MeshVertexBufferLayoutRef,
        key: bevy::pbr::MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = if key.bind_group_data.two_sided { None } else { Some(Face::Back) };
        Ok(())
    }
}

impl PropMaterial {
    fn new(source: &StandardMaterial, scene: &SceneLight) -> Self {
        let cutoff = if let AlphaMode::Mask(at) = source.alpha_mode { at } else { 0.0 };
        Self {
            params: PropParams {
                light: scene.light,
                rows: scene.rows,
                shadow: scene.shadow,
                tint: source.base_color.to_linear().to_vec4(),
                glow: source.emissive.to_vec4(),
                options: Vec4::new(
                    source.perceptual_roughness, f32::from(source.normal_map_texture.is_some()), f32::from(source.emissive_texture.is_some()), cutoff,
                ),
            },
            diffuse: source.base_color_texture.clone(),
            normal: source.normal_map_texture.clone(),
            rough: source.metallic_roughness_texture.clone(),
            glow: source.emissive_texture.clone(),
            two_sided: source.double_sided || source.cull_mode.is_none(),
        }
    }

    fn pictures(&self) -> impl Iterator<Item = &Handle<Image>> {
        [&self.diffuse, &self.normal, &self.rough, &self.glow].into_iter().flatten()
    }
}

/// The light every custom prop stands in.
#[derive(Clone, Copy, Debug, PartialEq)]
struct SceneLight {
    light: Vec4,
    rows: [Vec4; 2],
    shadow: Vec4,
}

#[derive(Resource)]
struct PropRows([Vec4; 2]);

fn load_rows(mut commands: Commands, config: Res<crate::config::Config>) {
    let rows = crate::retail_render::MaterialTuning::load(&config.asset_root).shader_rows("dynamicobject.default")
        .and_then(|r| r.get(..2)?.try_into().ok()).unwrap_or(DISC_ROWS);
    commands.insert_resource(PropRows(rows.map(Vec4::from_array)));
}

fn scene_light(lighting: &crate::retail_character::Lighting, rows: &PropRows, state: &FrameStateData) -> SceneLight {
    let world = state.prop_world_shadow;
    SceneLight { light: lighting.light, rows: rows.0, shadow: Vec4::new(world.x, world.y, state.shadow.w, world.w) }
}

/// One made material per GLB material, and the pictures getting their mips.
#[derive(Resource, Default)]
pub(crate) struct PropMaterials {
    made: HashMap<AssetId<StandardMaterial>, Handle<PropMaterial>>,
    mips: Vec<(AssetId<Image>, Task<Image>)>,
}

impl PropMaterials {
    /// Props were taken away: their materials go with the last copy.
    pub(crate) fn forget(&mut self) {
        self.made.clear();
    }
}

/// Give the new copies' meshes the retail prop light. A blended part keeps its glTF material.
#[allow(clippy::too_many_arguments)]
pub(crate) fn light_models(
    mut commands: Commands,
    new: Query<&bevy::scene::SceneInstance, With<NewModel>>,
    spawner: Res<SceneSpawner>,
    meshes: Query<&MeshMaterial3d<StandardMaterial>>,
    sources: Res<Assets<StandardMaterial>>,
    images: Res<Assets<Image>>,
    materials: Option<ResMut<Assets<PropMaterial>>>,
    lighting: Option<Res<crate::retail_character::Lighting>>,
    rows: Option<Res<PropRows>>,
    state: Option<Res<FrameStateData>>,
    mut cache: ResMut<PropMaterials>,
) {
    let (Some(mut materials), Some(lighting), Some(rows), Some(state)) = (materials, lighting, rows, state) else { return };
    let scene = scene_light(&lighting, &rows, &state);
    for instance in new.iter().filter(|i| spawner.instance_is_ready(***i)) {
        for part in spawner.iter_instance_entities(**instance) {
            let Ok(handle) = meshes.get(part) else { continue };
            let made = match cache.made.get(&handle.0.id()) {
                Some(made) => made.clone(),
                None => {
                    let Some(source) = sources.get(&handle.0) else { continue };
                    if !matches!(source.alpha_mode, AlphaMode::Opaque | AlphaMode::Mask(_)) {
                        continue;
                    }
                    let material = PropMaterial::new(source, &scene);
                    for picture in material.pictures() {
                        if cache.mips.iter().any(|(id, _)| *id == picture.id()) {
                            continue;
                        }
                        if let Some(image) = images.get(picture).filter(|i| wants_mips(i)).cloned() {
                            cache.mips.push((picture.id(), AsyncComputeTaskPool::get().spawn(async move { with_mips(image) })));
                        }
                    }
                    let made = materials.add(material);
                    cache.made.insert(handle.0.id(), made.clone());
                    made
                }
            };
            commands.entity(part).remove::<MeshMaterial3d<StandardMaterial>>().insert(MeshMaterial3d(made));
        }
    }
}

/// Swap finished pictures in, and follow the scene's light.
fn update_materials(
    mut images: ResMut<Assets<Image>>,
    materials: Option<ResMut<Assets<PropMaterial>>>,
    lighting: Option<Res<crate::retail_character::Lighting>>,
    rows: Option<Res<PropRows>>,
    state: Option<Res<FrameStateData>>,
    mut cache: ResMut<PropMaterials>,
) {
    let (Some(mut materials), Some(lighting), Some(rows), Some(state)) = (materials, lighting, rows, state) else { return };
    let mut done = Vec::new();
    cache.mips.retain_mut(|(id, task)| match block_on(poll_once(task)) {
        Some(image) => {
            done.push((*id, image));
            false
        }
        None => true,
    });
    let changed: Vec<AssetId<Image>> = done.iter().map(|d| d.0).collect();
    for (id, image) in done {
        if let Some(slot) = images.get_mut(id) {
            *slot = image;
        }
    }
    let scene = scene_light(&lighting, &rows, &state);
    let stale = |m: &PropMaterial| {
        (m.params.light, m.params.shadow) != (scene.light, scene.shadow) || m.pictures().any(|p| changed.contains(&p.id()))
    };
    let stale: Vec<_> = materials.iter().filter(|(_, m)| stale(m)).map(|(id, _)| id).collect();
    for id in stale {
        if let Some(m) = materials.get_mut(id) {
            (m.params.light, m.params.shadow) = (scene.light, scene.shadow);
        }
    }
}

fn wants_mips(image: &Image) -> bool {
    let t = &image.texture_descriptor;
    t.mip_level_count == 1 && t.size.width.max(t.size.height) > 1 && t.size.depth_or_array_layers == 1
        && matches!(t.format, TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb)
        && image.data.as_ref().is_some_and(|d| d.len() == (t.size.width * t.size.height * 4) as usize)
}

fn with_mips(mut image: Image) -> Image {
    let size = image.texture_descriptor.size;
    if let Some(data) = &image.data {
        let (chain, count) = crate::retail_render::mip_chain(data, size.width, size.height, 1);
        image.data = Some(chain);
        image.texture_descriptor.mip_level_count = count;
        let sampler = image.sampler.get_or_init_descriptor();
        (sampler.mag_filter, sampler.min_filter, sampler.mipmap_filter) = (ImageFilterMode::Linear, ImageFilterMode::Linear, ImageFilterMode::Linear);
        sampler.anisotropy_clamp = 8;
        sampler.lod_max_clamp = 32.0;
    }
    image
}

pub(crate) struct PropMaterialPlugin;

impl Plugin for PropMaterialPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "custom_prop_material.wgsl");
        app.add_plugins(MaterialPlugin::<PropMaterial>::default())
            .init_resource::<PropMaterials>()
            .add_systems(Startup, load_rows)
            .add_systems(Update, (
                light_models.run_if(any_with_component::<NewModel>).before(crate::custom_props::finish_models),
                update_materials.run_if(|c: Res<PropMaterials>| !c.made.is_empty() || !c.mips.is_empty()),
            ).chain());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::asset::RenderAssetUsages;
    use bevy::render::render_resource::{Extent3d, TextureDimension};

    fn picture(size: u32, format: TextureFormat) -> Image {
        Image::new_fill(Extent3d { width: size, height: size, depth_or_array_layers: 1 }, TextureDimension::D2, &[200, 100, 50, 255], format, RenderAssetUsages::all())
    }

    #[test]
    fn pictures_get_every_smaller_size_once() {
        let plain = picture(8, TextureFormat::Rgba8UnormSrgb);
        assert!(wants_mips(&plain));
        let made = with_mips(plain);
        assert_eq!(made.texture_descriptor.mip_level_count, 4);
        assert_eq!(made.data.as_ref().unwrap().len(), (64 + 16 + 4 + 1) * 4);
        assert_eq!(made.data.as_ref().unwrap()[(64 + 16 + 4) * 4..], [200, 100, 50, 255]);
        assert!(!wants_mips(&made));
        assert!(!wants_mips(&picture(8, TextureFormat::Bc7RgbaUnorm)));
    }

    #[test]
    fn a_gltf_material_takes_the_scene_light_and_keeps_its_own_values() {
        let scene = SceneLight { light: Vec4::new(0.0, 1.0, 0.0, 0.8), rows: DISC_ROWS.map(Vec4::from_array), shadow: Vec4::new(0.06, 512.0, 1.0, 1.0) };
        let source = StandardMaterial {
            base_color: LinearRgba::new(0.5, 0.25, 1.0, 1.0).into(), perceptual_roughness: 0.7, alpha_mode: AlphaMode::Mask(0.4), double_sided: true,
            normal_map_texture: Some(Handle::default()), ..default()
        };
        let m = PropMaterial::new(&source, &scene);
        assert_eq!((m.params.light, m.params.shadow), (scene.light, scene.shadow));
        assert_eq!(m.params.rows[1], Vec4::new(0.04, 0.04, 0.04, 0.0));
        assert!((m.params.tint - Vec4::new(0.5, 0.25, 1.0, 1.0)).length() < 1e-4);
        assert_eq!(m.params.options, Vec4::new(0.7, 1.0, 0.0, 0.4));
        assert!(PropKey::from(&m).two_sided);
        assert!(!PropKey::from(&PropMaterial::new(&StandardMaterial::default(), &scene)).two_sided);
    }
}
