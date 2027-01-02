//! Character SH/key/rim shader, independent of the world's additive lights.
use crate::retail_irradiance::Irradiance;
use crate::skate1_character::{Skate1CharacterMaterial, Skate1Look, Skate1Params, Skate1Textures};
use crate::skate2_character::{Skate2CharacterMaterial, Skate2Lighting, Skate2Look};
use bevy::{
    asset::embedded_asset,
    camera::visibility::RenderLayers,
    gltf::GltfMaterialName,
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};
use serde::Deserialize;
use std::collections::HashMap;

pub(crate) struct CharacterLightingPlugin;
impl Plugin for CharacterLightingPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "retail_character.wgsl");
        embedded_asset!(app, "retail_character_depth.wgsl");
        embedded_asset!(app, "retail_character_common.wgsl");
        let common: Handle<Shader> = bevy::asset::load_embedded_asset!(app.world().resource::<AssetServer>(), "retail_character_common.wgsl");
        app.insert_resource(CharacterShader(common));
        app.add_plugins(MaterialPlugin::<CharacterMaterial>::default())
            .add_systems(Startup, load)
            .add_systems(PreUpdate, load.after(crate::map_transition::MapTransitionSet).run_if(crate::retail_render::world_changed))
            .add_systems(Update, (bind, shadow_views).chain().in_set(CharacterUpdateSet))
            .add_systems(
                Update,
                (update, relight_older).chain().after(crate::multiplayer::RemoteRenderSet).in_set(CharacterUpdateSet),
            );
    }
}
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct MaterialData {
    pub shader: String,
    /// The vault row's program (`material_character.<key>.effect`, research b1168); None on an older export.
    #[serde(default)]
    pub effect: Option<String>,
    pub params: Vec<[f32; 4]>,
    pub specular: Option<String>,
    /// The picture blended in after a bail (docs/hails-additions/57-dirt-after-bails.md); None on an older export.
    #[serde(default)]
    pub dirt: Option<String>,
}
impl MaterialData {
    /// cacstamp_cloth / cacstamp_shift lerp toward the stamp; cacstamp_skin multiplies it (research b1167).
    pub(crate) fn stamp_lerps(&self) -> bool {
        self.effect.as_deref().is_some_and(|e| e.starts_with("cacstamp_cloth") || e == "cacstamp_shift")
    }
    pub(crate) fn is_hair(&self) -> bool {
        matches!(self.shader.as_str(), "character.hair" | "character.hair_ropa"
            | "character.default_hair" | "character.default_hair_ropa")
    }
}

#[derive(Resource)]
struct CharacterShader(#[allow(dead_code)] Handle<Shader>);
#[derive(Deserialize)]
struct LightingData {
    materials: HashMap<String, MaterialData>,
    default_sh: [[f32; 3]; 9],
    #[serde(default)]
    native: HashMap<String, HashMap<String, MaterialData>>,
}
#[derive(Resource)]
pub(crate) struct Lighting {
    data: LightingData,
    skate1: Option<crate::skate1_character::Skate1Lighting>,
    skate2: Option<Skate2Lighting>,
    probes: Irradiance,
    pub(crate) light: Vec4,
    display_sh: Option<[Vec4; 9]>,
    blended_shadow: Option<Vec3>,
}

impl Lighting {
    /// No materials or probes, only the light (tests outside this module).
    #[cfg(test)]
    pub(crate) fn with_light(light: Vec4) -> Self {
        Self { skate1: None, skate2: None, data: LightingData { materials: HashMap::new(), default_sh: [[0.; 3]; 9], native: HashMap::new() }, probes: default(), light, display_sh: None, blended_shadow: None }
    }

    pub(crate) fn default_sh(&self) -> [Vec4; 9] {
        std::array::from_fn(|i| Vec3::from_array(self.data.default_sh[i]).extend(0.))
    }

    /// The ambient Skate 2 lights the people on the street with.
    pub(crate) fn people_ambient(&self) -> Option<[Vec4; 9]> {
        self.skate2.as_ref()?;
        Some(self.display_sh.unwrap_or_else(|| self.default_sh()))
    }
}
#[derive(Clone, Debug, Default, ShaderType)]
pub(crate) struct CharacterParams {
    pub light: Vec4,
    pub tint: Vec4,
    // normal map present, dedicated specular mask, alpha cutoff, hair family
    pub options: Vec4,
    pub rows: [Vec4; 9],
    pub sh: [Vec4; 9],
    /// The hair highlight tint (a CAS color pick's recipe B, doc 43 "Color rows"); w = 1 when set.
    pub highlight_tint: Vec4,
}
/// Character material binding and lighting updates; the ghost fade draws after them.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct CharacterUpdateSet;

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub(crate) struct CharacterMaterial {
    #[uniform(0)]
    params: CharacterParams,
    #[texture(1)]
    #[sampler(2)]
    diffuse: Option<Handle<Image>>,
    #[texture(3)]
    #[sampler(4)]
    normal: Option<Handle<Image>>,
    #[texture(5)]
    #[sampler(6)]
    mask: Option<Handle<Image>>,
    alpha: AlphaMode,
}
impl CharacterMaterial {
    /// The same look as the created outfits' material, which a mod's board builds on.
    pub(crate) fn to_skater(&self) -> crate::customiser_material::SkaterMaterial {
        let tint = self.params.tint;
        crate::customiser_material::SkaterMaterial {
            base: StandardMaterial {
                base_color: Color::linear_rgba(tint.x, tint.y, tint.z, tint.w),
                base_color_texture: self.diffuse.clone(),
                normal_map_texture: self.normal.clone(),
                metallic: 0.,
                perceptual_roughness: 0.6,
                alpha_mode: self.alpha,
                ..default()
            },
            extension: crate::customiser_material::SkinStamp {
                retail: self.params.clone(),
                retail_mask: self.mask.clone(),
                ..default()
            },
        }
    }
}
impl Material for CharacterMaterial {
    fn fragment_shader() -> ShaderRef {
        bevy::asset::AssetPath::from(bevy::asset::embedded_path!("retail_character.wgsl")).with_source("embedded").into()
    }
    fn prepass_fragment_shader() -> ShaderRef {
        bevy::asset::AssetPath::from(bevy::asset::embedded_path!("retail_character_depth.wgsl")).with_source("embedded").into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        self.alpha
    }
}
/// Placement fade (`skater_ghost`): the shader's output alpha is `alpha * tint.a`, the
/// retail `i_params.x` opacity multiply.
impl crate::skater_ghost::GhostMaterial for CharacterMaterial {
    fn ghost(&mut self, original: &Self, opacity: f32) {
        self.alpha = match original.alpha {
            AlphaMode::Opaque | AlphaMode::Mask(_) | AlphaMode::AlphaToCoverage => AlphaMode::Blend,
            other => other,
        };
        self.params.tint.w = original.params.tint.w * opacity;
    }
}

#[derive(Component)]
pub(crate) struct ShadowSource;

/// Package-owned graphics retain their authored PBR materials.
#[derive(Component)]
pub(crate) struct ModGraphicsLit;

#[derive(Component)]
struct OriginalCharacterMaterial {
    material: Handle<StandardMaterial>,
    layers: Option<RenderLayers>,
}
/// A map's character lighting files, read off the game thread at a map switch (`map_read_ahead`).
pub(crate) struct PreparedLighting {
    data: LightingData,
    skate1: Option<crate::skate1_character::Skate1Lighting>,
    skate2: Option<Skate2Lighting>,
    probes: Irradiance,
    light: Vec4,
}

/// Reads the map's lighting; `Err(Some)` is a warning to log, `Err(None)` a silent skip.
pub(crate) fn read(root: &std::path::Path, map_path: &std::path::Path) -> Result<PreparedLighting, Option<String>> {
    let path = root.join("private/character-lighting.json");
    let bytes = std::fs::read(&path).map_err(|e| Some(e.to_string()))?;
    let mut data = serde_json::from_slice::<LightingData>(&bytes).map_err(|e| Some(e.to_string()))?;
    fn or_plain<T>(parsed: Result<Option<T>, String>) -> Option<T> {
        parsed.unwrap_or_else(|e| {
            warn!("SKATE_CHARACTER_LIGHTING: {e}");
            None
        })
    }
    let skate1 = or_plain(crate::skate1_character::Skate1Lighting::parse(&bytes));
    let skate2 = or_plain(Skate2Lighting::parse(&bytes));
    data.native = std::fs::read(crate::customiser_parts::asset_directory(root).join("native-lighting.json"))
        .ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let name = map_path.file_stem().unwrap_or_default().to_string_lossy();
    let overlay = root.join("private/native-lighting").join(format!("{name}.irradiance"));
    let probe_path = if overlay.is_file() { overlay } else { map_path.with_extension("irradiance") };
    let probes = std::fs::read(probe_path)
        .map_err(|e| e.to_string())
        .and_then(|b| Irradiance::parse(&b))
        .map_err(|e| Some(format!("spatial data unavailable: {e}")))?;
    let sky: serde_json::Value = std::fs::read(root.join("private/native-skies").join(format!("{name}.json")))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .ok_or_else(|| Some("missing authored light direction".to_owned()))?;
    let sun = sky["environment"]["sun_direction"].as_array().filter(|s| s.len() == 3).ok_or(None)?;
    let mut light = Vec4::new(0., 0., 0., 2.5); // Existing retail scene exposure.
    for i in 0..3 {
        light[i] = sun[i].as_f64().ok_or(None)? as f32;
    }
    Ok(PreparedLighting { data, skate1, skate2, probes, light })
}

#[allow(clippy::too_many_arguments)]
fn load(mut commands: Commands, config: Res<crate::config::Config>, sources: Query<Entity, With<ShadowSource>>, mut shadow: ResMut<crate::retail_render::FrameStateData>,
    retail: Res<crate::retail_render::RetailScene>,
    originals: Query<(Entity, &OriginalCharacterMaterial)>,
    cameras: Query<(Entity, &RenderLayers), With<crate::camera::GameplayCamera>>,
    mut customiser: ResMut<Assets<crate::customiser_material::SkaterMaterial>>,
    prepared: Option<ResMut<crate::map_read_ahead::PreparedMapData>>,
) {
    for (_, material) in customiser.iter_mut() { material.extension.retail.light = Vec4::ZERO; }
    commands.remove_resource::<Lighting>();
    for e in &sources { commands.entity(e).try_despawn(); }
    // Only the floor: the clock and ocean PCA in this resource are rewritten
    // every frame and are not this system's to reset.
    shadow.shadow = Vec4::ZERO;
    // A map change runs this alongside the transition that despawns the skater it
    // is restoring, and the despawn lands first. Restoring a material on an
    // entity that is already gone is the expected case, not an error.
    for (entity, original) in &originals {
        let mut entity = commands.entity(entity);
        entity.try_remove::<(MeshMaterial3d<CharacterMaterial>, MeshMaterial3d<Skate1CharacterMaterial>, MeshMaterial3d<Skate2CharacterMaterial>, OriginalCharacterMaterial)>()
            .try_insert(MeshMaterial3d(original.material.clone()));
        if let Some(layers) = &original.layers { entity.try_insert(layers.clone()); }
        else { entity.try_remove::<RenderLayers>(); }
    }
    for (entity, layers) in &cameras {
        commands.entity(entity).try_insert(layers.clone().without(28).without(crate::retail_render::WORLD_SHADOW_LAYER));
    }
    if !retail.0 { return; }
    let Some(map_path) = &config.map_path else {
        return;
    };
    let ready = prepared.and_then(|mut p| p.take_lighting(map_path));
    let PreparedLighting { data, skate1, skate2, probes, light } = match ready.unwrap_or_else(|| read(&config.asset_root, map_path)) {
        Ok(lighting) => lighting,
        Err(Some(e)) => {
            warn!("SKATE_CHARACTER_LIGHTING: {e}");
            return;
        }
        Err(None) => return,
    };
    let name = map_path.file_stem().unwrap_or_default().to_string_lossy();
    info!("SKATE_CHARACTER_LIGHTING: loaded authored {name} irradiance and character parameters");
    let bounds = crate::retail_render::cascade_bounds(&config.asset_root);
    if bounds.is_none() {
        warn!("SKATE_CHARACTER_LIGHTING: no retail cascade splits (render-parameters.json), using the engine defaults");
    }
    spawn_shadow_sources(&mut commands, light.truncate(), bounds.as_deref());
    commands.insert_resource(Lighting {
        data,
        skate1,
        skate2,
        probes,
        light,
        display_sh: None,
        blended_shadow: crate::retail_render::blended_shadow(&config.asset_root),
    });
}
/// `bounds`: the sun's cascade far bounds from the disc (`retail_render::cascade_bounds`, doc 25 / CSM note).
fn spawn_shadow_sources(commands: &mut Commands, light: Vec3, bounds: Option<&[f32]>) {
    let builder = bevy::light::CascadeShadowConfigBuilder { maximum_distance: 100., first_cascade_far_bound: 10., ..default() };
    let sun_cascades = match bounds {
        Some(bounds) => bevy::light::CascadeShadowConfig {
            bounds: bounds.to_vec(),
            overlap_proportion: builder.overlap_proportion,
            minimum_distance: builder.minimum_distance,
        },
        None => builder.build(),
    };
    // Scene sun for authored PBR materials, plus all-caster shadow visibility
    // sampled by the native character shader.
    commands.spawn((
        ShadowSource,
        Name::new("Scene sun and shadow visibility"),
        DirectionalLight {
            illuminance: 11_000.,
            shadows_enabled: true,
            affects_lightmapped_mesh_diffuse: false,
            ..default()
        },
        Transform::default().looking_to(-light, Vec3::Y),
        sun_cascades,
    ));
    // Characters and mod graphics inhabit layer 28. The world receiver samples
    // this separate map so baked building/terrain shadows are not re-applied.
    commands.spawn((
        ShadowSource,
        Name::new("Dynamic object shadows onto baked world"),
        DirectionalLight {
            illuminance: 0.,
            shadows_enabled: true,
            affects_lightmapped_mesh_diffuse: true,
            // Receiver-only map: no self-shadow acne to hide with large bias.
            shadow_depth_bias: 0.002,
            shadow_normal_bias: 0.0,
            ..default()
        },
        RenderLayers::layer(28),
        Transform::default().looking_to(-light, Vec3::Y),
        bevy::light::CascadeShadowConfigBuilder {
            num_cascades: 1,
            maximum_distance: 24.,
            ..default()
        }
        .build(),
    ));
    // The props' world shadow map: world sections only, retail's 512 grid and view (retail_render::world_shadow_view).
    // Bevy's cascade only picks the visible casters; its far bound covers every visible receiver in retail's box.
    commands.spawn((
        ShadowSource,
        crate::retail_render::WorldShadowLight,
        Name::new("World shadow map for props"),
        DirectionalLight { illuminance: 0., shadows_enabled: true, affects_lightmapped_mesh_diffuse: false, ..default() },
        RenderLayers::layer(crate::retail_render::WORLD_SHADOW_LAYER),
        Transform::default().looking_to(-light, Vec3::Y),
        bevy::light::CascadeShadowConfigBuilder { num_cascades: 1, maximum_distance: 100., ..default() }.build(),
    ));
}

fn bind(
    mut commands: Commands,
    lighting: Option<Res<Lighting>>,
    source: Res<Assets<StandardMaterial>>,
    server: Res<AssetServer>,
    mut materials: ResMut<Assets<CharacterMaterial>>,
    (mut older, look): (ResMut<Assets<Skate1CharacterMaterial>>, Res<Skate1Look>),
    (mut second, second_look): (ResMut<Assets<Skate2CharacterMaterial>>, Res<Skate2Look>),
    entities: Query<(Entity, &GltfMaterialName, &MeshMaterial3d<StandardMaterial>, Option<&RenderLayers>, Option<&crate::skater_ghost::GhostSaved<StandardMaterial>>)>,
    parents: Query<&ChildOf>,
    players: Query<(), Or<(With<crate::world::PlayerRoot>, With<crate::multiplayer::appearance::RemoteCharacter>)>>,
    mod_graphics: Query<(), With<ModGraphicsLit>>,
    parts: Query<(), With<crate::customiser_parts::PartRoot>>,
    native: Query<&crate::custom_models::NativeModelRoot>,
    imports: Query<(), With<crate::custom_models::CustomModelRoot>>,
) {
    let Some(lighting) = lighting else {
        return;
    };
    for (entity, name, handle, layers, ghost) in &entities {
        // A mesh mid placement fade binds from its own material, not the faded copy.
        let handle = ghost.map_or(&handle.0, |g| &g.original);
        let under_player = parents.iter_ancestors(entity).any(|e| players.contains(e));
        let under_mod = parents.iter_ancestors(entity).any(|e| mod_graphics.contains(e));
        if under_mod || !under_player {
            continue;
        }
        // Modular CAC pieces own an extended material with tattoos/hair coverage.
        // Giving them a second material races publication and can render twice.
        if under_player && parents.iter_ancestors(entity).any(|e| parts.contains(e)) {
            continue;
        }
        let native_key = parents.iter_ancestors(entity).find_map(|e| native.get(e).ok().map(|n| &n.0));
        if under_player
            && native_key.is_none()
            && parents.iter_ancestors(entity).any(|e| imports.contains(e))
        {
            continue;
        }
        let table = if let Some(key) = native_key {
            lighting.data.native.get(key)
        } else {
            Some(&lighting.data.materials)
        };
        let data = table.and_then(|m| m.get(&name.0));
        let Some(data) = data else {
            continue;
        };
        if data.params.len() != 9 {
            let own = lighting.skate1.as_ref().filter(|_| native_key.is_none())
                .and_then(|l| Some((l.materials.get(&name.0)?, l.preset(&look).inspect_err(|e| warn_once!("SKATE_CHARACTER_LIGHTING: {e}")).ok()?)));
            if let (Some((values, preset)), Some(m)) = (own, source.get(handle)) {
                let sh = lighting.data.default_sh.map(|v| Vec3::from_array(v).extend(0.));
                let params = Skate1Params::new(values, preset, &look, lighting.light, sh);
                let material = older.add(Skate1CharacterMaterial::new(params, Skate1Textures::of(m), m));
                commands.entity(entity).try_remove::<MeshMaterial3d<StandardMaterial>>().try_insert((
                    OriginalCharacterMaterial { material: handle.clone(), layers: layers.cloned() },
                    MeshMaterial3d(material),
                    RenderLayers::from_layers(&[0, 28]),
                ));
                continue;
            }
            if let (Some(l), Some(m), true) = (&lighting.skate2, source.get(handle), native_key.is_none()) {
                let sh = lighting.data.default_sh.map(|v| Vec3::from_array(v).extend(0.));
                let built = l.material(&name.0, &second_look, lighting.light, sh, m).unwrap_or_else(|e| {
                    warn_once!("SKATE_CHARACTER_LIGHTING: {e}");
                    None
                });
                if let Some(material) = built {
                    commands.entity(entity).try_remove::<MeshMaterial3d<StandardMaterial>>().try_insert((
                        OriginalCharacterMaterial { material: handle.clone(), layers: layers.cloned() },
                        MeshMaterial3d(second.add(material)),
                        RenderLayers::from_layers(&[0, 28]),
                    ));
                    continue;
                }
            }
            // A part without its own values keeps its plain material but still shades the ground.
            if let Some(layers) = shadow_caster_layers(layers) { commands.entity(entity).try_insert(layers); }
            continue;
        }
        let Some(m) = source.get(handle) else {
            continue;
        };
        let alpha_cutoff = if let AlphaMode::Mask(cutoff) = m.alpha_mode {
            cutoff
        } else {
            -1.
        };
        let tint=Vec4::from_array(m.base_color.to_linear().to_f32_array());
        let specular = data.specular.as_ref();
        let material = materials.add(CharacterMaterial {
            params: CharacterParams {
                light: lighting.light,
                tint,
                options: Vec4::new(
                    f32::from(m.normal_map_texture.is_some()),
                    f32::from(specular.is_some()),
                    alpha_cutoff,
                    f32::from(data.is_hair()),
                ),
                rows: std::array::from_fn(|i| Vec4::from_array(data.params[i])),
                highlight_tint: Vec4::ZERO,
                sh: lighting
                    .data
                    .default_sh
                    .map(|v| Vec3::from_array(v).extend(0.)),
            },
            diffuse: m.base_color_texture.clone(),
            normal: m.normal_map_texture.clone(),
            mask: specular.map(|path| {
                server.load_with_settings(
                    path.clone(),
                    |settings: &mut bevy::image::ImageLoaderSettings| {
                        settings.is_srgb = false;
                    },
                )
            }),
            alpha: m.alpha_mode,
        });
        // Skater meshes come and go with the outfit and the map, so binding one
        // that has since been despawned is routine rather than a fault.
        commands
            .entity(entity)
            .try_remove::<MeshMaterial3d<StandardMaterial>>()
            .try_insert((
                OriginalCharacterMaterial { material: handle.clone(), layers: layers.cloned() },
                MeshMaterial3d(material),
                RenderLayers::from_layers(&[0, 28]),
            ));
    }
}
/// The layers of a mesh that also casts onto the baked world, or `None` when it already does.
fn shadow_caster_layers(layers: Option<&RenderLayers>) -> Option<RenderLayers> {
    let layers = layers.cloned().unwrap_or_default();
    (!layers.intersects(&RenderLayers::layer(28))).then(|| layers.with(28))
}
fn shadow_views(
    mut commands: Commands,
    lighting: Option<Res<Lighting>>,
    cameras: Query<(Entity, Option<&RenderLayers>), With<crate::camera::GameplayCamera>>,
) {
    if lighting.is_none() {
        return;
    }
    for (entity, layers) in &cameras {
        let layers = layers.cloned().unwrap_or_default();
        let world_shadow = crate::retail_render::WORLD_SHADOW_LAYER;
        if !layers.intersects(&RenderLayers::layer(28)) || !layers.intersects(&RenderLayers::layer(world_shadow)) {
            commands.entity(entity).insert(layers.with(28).with(world_shadow));
        }
    }
}
/// The older games' materials under the same light, after `update` moved it.
fn relight_older(
    lighting: Option<ResMut<Lighting>>,
    roots: Query<(Entity, &Transform, Has<crate::world::PlayerRoot>), Or<(With<crate::world::PlayerRoot>, With<crate::multiplayer::appearance::RemoteCharacter>)>>,
    (meshes, second_meshes): (Query<(Entity, &MeshMaterial3d<Skate1CharacterMaterial>)>, Query<(Entity, &MeshMaterial3d<Skate2CharacterMaterial>)>),
    parents: Query<&ChildOf>,
    (mut materials, mut second): (ResMut<Assets<Skate1CharacterMaterial>>, ResMut<Assets<Skate2CharacterMaterial>>),
) {
    let Some(mut lighting) = lighting.filter(|l| l.skate1.is_some() || l.skate2.is_some()) else { return };
    let fallback = lighting.data.default_sh.map(|v| Vec3::from_array(v).extend(0.));
    for (root, at, local) in &roots {
        let sh = lighting.display_sh.filter(|_| local).unwrap_or_else(|| lighting.probes.sample(at.translation, fallback));
        for (entity, handle) in &meshes {
            if parents.iter_ancestors(entity).any(|e| e == root) {
                Skate1CharacterMaterial::relight(&mut materials, &handle.0, &sh, lighting.light);
            }
        }
        for (entity, handle) in &second_meshes {
            if parents.iter_ancestors(entity).any(|e| e == root) {
                Skate2CharacterMaterial::relight(&mut second, &handle.0, &sh, lighting.light);
            }
        }
    }
}
fn update(
    lighting: Option<ResMut<Lighting>>,
    local_root: Query<(Entity, &Transform), With<crate::world::PlayerRoot>>,
    remote_roots: Query<(Entity, &Transform), With<crate::multiplayer::appearance::RemoteCharacter>>,
    character_meshes: Query<(Entity, &MeshMaterial3d<CharacterMaterial>)>,
    customiser_meshes: Query<(Entity, &MeshMaterial3d<crate::customiser_material::SkaterMaterial>)>,
    parents: Query<&ChildOf>,
    mut materials: ResMut<Assets<CharacterMaterial>>,
    mut customiser: ResMut<Assets<crate::customiser_material::SkaterMaterial>>,
    mut shadow: ResMut<crate::retail_render::FrameStateData>,
    shadow_settings: Option<Res<crate::retail_render::WorldShadowSettings>>,
    time: Res<Time>,
) {
    let Some(mut lighting) = lighting else {
        return;
    };
    let fallback = lighting
        .data
        .default_sh
        .map(|v| Vec3::from_array(v).extend(0.));
    if let Ok((local, root)) = local_root.single() {
        let sh = lighting.probes.sample(root.translation, fallback);
        let displayed = lighting.display_sh.map_or(sh, |old| {
            let weight = 1. - (-time.delta_secs().clamp(0., 0.05) / 0.35).exp();
            std::array::from_fn(|i| old[i].lerp(sh[i], weight))
        });
        apply_sh_to_hierarchy(
            local,
            displayed,
            lighting.light,
            &character_meshes,
            &customiser_meshes,
            &parents,
            &mut materials,
            &mut customiser,
        );
        lighting.display_sh = Some(displayed);
        // Retail world shadow floor (a constant in every world receiver shader),
        // not the local probe's ambient term: see RETAIL_WORLD_SHADOW_FLOOR.
        // A mod's floor wins over the game's own shadow color.
        let retail = crate::retail_render::RETAIL_WORLD_SHADOW_FLOOR;
        let floor = shadow_settings.map_or(retail, |s| s.floor);
        let own = lighting.blended_shadow.filter(|_| floor == retail);
        shadow.enable_world_shadows(own.unwrap_or(floor), lighting.blended_shadow.is_some());
    }
    for (remote, root) in &remote_roots {
        let sh = lighting.probes.sample(root.translation, fallback);
        apply_sh_to_hierarchy(
            remote,
            sh,
            lighting.light,
            &character_meshes,
            &customiser_meshes,
            &parents,
            &mut materials,
            &mut customiser,
        );
    }
}

pub(crate) fn customiser_retail_enabled(retail: &CharacterParams) -> bool {
    // Warm stamps options.z = -1 for authored CAC rows; tint.w is also forced on.
    retail.options.z < 0. || retail.tint.w > 0.
}

pub(crate) fn seed_customiser_retail(material: &mut crate::customiser_material::SkaterMaterial, light: Vec4, sh: [Vec4; 9]) {
    if !customiser_retail_enabled(&material.extension.retail) {
        return;
    }
    material.extension.retail.light = light;
    material.extension.retail.sh = sh;
}

fn apply_sh_to_hierarchy(
    root: Entity,
    sh: [Vec4; 9],
    light: Vec4,
    character_meshes: &Query<(Entity, &MeshMaterial3d<CharacterMaterial>)>,
    customiser_meshes: &Query<(Entity, &MeshMaterial3d<crate::customiser_material::SkaterMaterial>)>,
    parents: &Query<&ChildOf>,
    materials: &mut Assets<CharacterMaterial>,
    customiser: &mut Assets<crate::customiser_material::SkaterMaterial>,
) {
    for (entity, handle) in character_meshes {
        if !parents.iter_ancestors(entity).any(|ancestor| ancestor == root) {
            continue;
        }
        // Assets::get_mut queues Modified even when no field is written. Read
        // first so stationary objects do not rebuild their GPU materials.
        if materials.get(&handle.0).is_some_and(|material| lighting_changed(&material.params, &sh, light)) {
            let material = materials.get_mut(&handle.0).unwrap();
            material.params.sh = sh;
            material.params.light = light;
        }
    }
    for (entity, handle) in customiser_meshes {
        if !parents.iter_ancestors(entity).any(|ancestor| ancestor == root) {
            continue;
        }
        if customiser.get(&handle.0).is_some_and(|material| {
            customiser_retail_enabled(&material.extension.retail)
                && lighting_changed(&material.extension.retail, &sh, light)
        }) {
            let material = customiser.get_mut(&handle.0).unwrap();
            material.extension.retail.light = light;
            material.extension.retail.sh = sh;
        }
    }
}

fn lighting_changed(params: &CharacterParams, sh: &[Vec4; 9], light: Vec4) -> bool {
    params.light.to_array().map(f32::to_bits) != light.to_array().map(f32::to_bits)
        || params.sh.iter().zip(sh).any(|(a, b)| {
            a.to_array().map(f32::to_bits) != b.to_array().map(f32::to_bits)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skater_without_the_nine_rows_still_joins_the_ground_shadow_layer() {
        let layers = shadow_caster_layers(None).unwrap();
        assert!(layers.intersects(&RenderLayers::layer(0)) && layers.intersects(&RenderLayers::layer(28)));
        assert_eq!(shadow_caster_layers(Some(&layers)), None);
    }
    #[test]
    fn mod_materials_keep_package_textures_even_with_stock_material_names() {
        use bevy::ecs::system::RunSystemOnce;
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<StandardMaterial>()
            .init_asset::<CharacterMaterial>()
            .init_asset::<Skate1CharacterMaterial>()
            .init_resource::<Skate1Look>()
            .init_asset::<Skate2CharacterMaterial>()
            .init_resource::<Skate2Look>();
        let world = app.world_mut();
        let diffuse = world.resource_mut::<Assets<Image>>().add(Image::default());
        let normal = world.resource_mut::<Assets<Image>>().add(Image::default());
        let source = world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial {
            base_color_texture: Some(diffuse.clone()), normal_map_texture: Some(normal.clone()),
            base_color: Color::srgba(1., 0., 0., 0.5), alpha_mode: AlphaMode::Blend, ..default()
        });
        world.insert_resource(Lighting {
            skate1: None,
            skate2: None,
            data: LightingData {
                materials: HashMap::from([
                    ("Retail_Rostral".into(), MaterialData { shader: "character.face".into(), effect: None, params: vec![[9.; 4]; 9], specular: Some("Rostral_specular.png".into()), dirt: None }),
                    ("Retail_Organ".into(), MaterialData { shader: "character.default_cloth".into(), effect: None, params: vec![[2.; 4]; 9], specular: Some("stock_cloth_specular.png".into()), dirt: None }),
                ]), default_sh: [[0.; 3]; 9], native: HashMap::new(),
            }, probes: default(), light: Vec4::ONE, display_sh: None, blended_shadow: None,
        });
        let root = world.spawn(ModGraphicsLit).id();
        let meshes: Vec<_> = ["CarPaint", "Retail_Rostral"].into_iter().map(|name| {
            world.spawn((ChildOf(root), GltfMaterialName(name.into()), MeshMaterial3d(source.clone()))).id()
        }).collect();
        world.run_system_once(bind).unwrap();
        for mesh in meshes {
            assert!(world.get::<MeshMaterial3d<CharacterMaterial>>(mesh).is_none());
            assert_eq!(world.get::<MeshMaterial3d<StandardMaterial>>(mesh).unwrap().0, source);
        }
    }

    #[test]
    fn unchanged_lighting_does_not_emit_material_modifications() {
        use bevy::asset::AssetEvent;
        use bevy::ecs::system::RunSystemOnce;
        use crate::customiser_material::SkaterMaterial;

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<CharacterMaterial>()
            .init_asset::<SkaterMaterial>();
        let character = app.world_mut().resource_mut::<Assets<CharacterMaterial>>().add(CharacterMaterial {
            params: CharacterParams::default(), diffuse: None, normal: None, mask: None,
            alpha: AlphaMode::Opaque,
        });
        let mut skater = SkaterMaterial::default();
        skater.extension.retail.options.z = -1.;
        let customiser = app.world_mut().resource_mut::<Assets<SkaterMaterial>>().add(skater);
        let root = app.world_mut().spawn_empty().id();
        app.world_mut().spawn((ChildOf(root), MeshMaterial3d(character.clone())));
        app.world_mut().spawn((ChildOf(root), MeshMaterial3d(customiser.clone())));
        // Flush Added events before measuring updates.
        app.update();
        app.world_mut().resource_mut::<Messages<AssetEvent<CharacterMaterial>>>().clear();
        app.world_mut().resource_mut::<Messages<AssetEvent<SkaterMaterial>>>().clear();

        for (sh, light, expected) in [
            ([Vec4::ZERO; 9], Vec4::ZERO, 0),
            ([Vec4::ONE; 9], Vec4::ONE, 1),
            ([Vec4::ONE; 9], Vec4::ONE, 0),
            ([Vec4::ONE; 9], Vec4::ZERO, 1),
        ] {
            app.world_mut().run_system_once(move |
                meshes: Query<(Entity, &MeshMaterial3d<CharacterMaterial>)>,
                cac: Query<(Entity, &MeshMaterial3d<SkaterMaterial>)>,
                parents: Query<&ChildOf>,
                mut materials: ResMut<Assets<CharacterMaterial>>,
                mut customiser: ResMut<Assets<SkaterMaterial>>,
            | apply_sh_to_hierarchy(root, sh, light, &meshes, &cac, &parents, &mut materials, &mut customiser)).unwrap();
            app.update();
            let character_events: Vec<_> = app.world_mut().resource_mut::<Messages<AssetEvent<CharacterMaterial>>>().drain().collect();
            let customiser_events: Vec<_> = app.world_mut().resource_mut::<Messages<AssetEvent<SkaterMaterial>>>().drain().collect();
            assert_eq!(character_events.iter().filter(|event| matches!(event, AssetEvent::Modified { .. })).count(), expected);
            assert_eq!(customiser_events.iter().filter(|event| matches!(event, AssetEvent::Modified { .. })).count(), expected);
            let params = &app.world().resource::<Assets<CharacterMaterial>>().get(&character).unwrap().params;
            assert_eq!(params.sh, sh);
            assert_eq!(params.light, light);
            let params = &app.world().resource::<Assets<SkaterMaterial>>().get(&customiser).unwrap().extension.retail;
            assert_eq!(params.sh, sh);
            assert_eq!(params.light, light);
        }
    }

    #[test]
    fn customiser_hair_families_include_pro_skater_defaults() {
        for shader in ["character.hair", "character.hair_ropa", "character.default_hair", "character.default_hair_ropa"] {
            assert!(MaterialData {shader:shader.into(),effect: None, params:vec![],specular:None, dirt: None}.is_hair(), "{shader}");
        }
        for shader in ["character.default_skin", "character.default_cloth", "character.default_cloth_ropa"] {
            assert!(!MaterialData {shader:shader.into(),effect: None, params:vec![],specular:None, dirt: None}.is_hair(), "{shader}");
        }
    }
    #[test]
    fn customiser_material_binding_uses_native_rows_and_leaves_cac_material_owned() {
        use bevy::ecs::system::RunSystemOnce;
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()));
        app.init_resource::<Assets<StandardMaterial>>().init_resource::<Assets<CharacterMaterial>>()
            .init_resource::<Assets<Skate1CharacterMaterial>>().init_resource::<Skate1Look>()
            .init_resource::<Assets<Skate2CharacterMaterial>>().init_resource::<Skate2Look>();
        let world = app.world_mut();
        let material = world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
        let authored = MaterialData { shader: "character.cloth".into(), effect: None, params: vec![[2., 3., 4., 5.]; 9], specular: None, dirt: None };
        world.insert_resource(Lighting {
            skate1: None,
            skate2: None,
            data: LightingData { materials: HashMap::new(), default_sh: [[0.; 3]; 9],
                native: HashMap::from([("pro".into(), HashMap::from([("Retail_Torso".into(), authored)]))]) },
            probes: default(), light: Vec4::ONE, display_sh: None, blended_shadow: None,
        });
        let player = world.spawn(crate::world::PlayerRoot).id();
        let pro = world.spawn((crate::custom_models::NativeModelRoot("pro".into()), ChildOf(player))).id();
        let torso = world.spawn((ChildOf(pro), GltfMaterialName("Retail_Torso".into()), MeshMaterial3d(material.clone()))).id();
        let part = world.spawn((crate::customiser_parts::PartRoot("shirt".into()), ChildOf(player))).id();
        let cloth = world.spawn((ChildOf(part), GltfMaterialName("Retail_Torso".into()), MeshMaterial3d(material))).id();
        let hair_data=MaterialData {shader:"character.default_hair".into(),effect: None, params:vec![[1.;4];9],specular:None, dirt: None};
        world.resource_mut::<Lighting>().data.native.get_mut("pro").unwrap().insert("Retail_Hair".into(),hair_data);
        let hair_material=world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
        let hair=world.spawn((ChildOf(pro),GltfMaterialName("Retail_Hair".into()),MeshMaterial3d(hair_material))).id();
        world.run_system_once(bind).unwrap();
        let hair_handle=&world.get::<MeshMaterial3d<CharacterMaterial>>(hair).unwrap().0;
        assert_eq!(world.resource::<Assets<CharacterMaterial>>().get(hair_handle).unwrap().params.options.w,1.);

        let h = &world.get::<MeshMaterial3d<CharacterMaterial>>(torso).unwrap().0;
        assert_eq!(world.resource::<Assets<CharacterMaterial>>().get(h).unwrap().params.rows[0], Vec4::new(2., 3., 4., 5.));
        assert!(world.get::<MeshMaterial3d<StandardMaterial>>(torso).is_none());
        assert!(world.get::<MeshMaterial3d<CharacterMaterial>>(cloth).is_none());
        assert!(world.get::<MeshMaterial3d<StandardMaterial>>(cloth).is_some());
    }

    #[test]
    fn custom_scene_restores_character_and_removes_only_gameplay_shadow_layer() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.insert_resource(crate::config::Config {
            asset_root: "unused".into(), verification_capture: None,
            map: None, map_path: None, difficulty: crate::difficulty::Difficulty::Hardcore,
            check_assets: false, validate_maps: false, start_paused: false, teleport: None, mute: false,
            multiplayer: Default::default(), map_fingerprint: 0,
        });
        world.insert_resource(crate::retail_render::RetailScene(false));
        world.init_resource::<Assets<crate::customiser_material::SkaterMaterial>>();
        world.insert_resource(crate::retail_render::FrameStateData {
            shadow: Vec4::ONE, clock: Vec4::ONE, pca: [Vec4::ONE; 7], view_dot_light: Vec4::ONE, traffic_lights: [Vec4::ONE; 2], ..Default::default()
        });
        let material = Handle::<StandardMaterial>::default();
        let player = world.spawn((
            OriginalCharacterMaterial { material: material.clone(), layers: None },
            MeshMaterial3d(Handle::<CharacterMaterial>::default()),
            RenderLayers::from_layers(&[0, 28]),
        )).id();
        let light = world.spawn(ShadowSource).id();
        let camera = world.spawn((crate::camera::GameplayCamera, RenderLayers::from_layers(&[0, 28]))).id();
        let overlay = world.spawn(RenderLayers::layer(31)).id();
        world.run_system_once(load).unwrap();
        assert!(world.get_entity(light).is_err());
        assert_eq!(world.get::<MeshMaterial3d<StandardMaterial>>(player).unwrap().0, material);
        assert!(world.get::<MeshMaterial3d<CharacterMaterial>>(player).is_none());
        assert!(world.get::<RenderLayers>(player).is_none());
        assert_eq!(world.get::<RenderLayers>(camera).unwrap(), &RenderLayers::default());
        assert_eq!(world.get::<RenderLayers>(overlay).unwrap(), &RenderLayers::layer(31));
        assert_eq!(world.resource::<crate::retail_render::FrameStateData>().shadow, Vec4::ZERO);
    }

    #[test]
    fn the_sun_uses_the_retail_cascade_bounds() {
        let mut world = World::new();
        let mut queue = bevy::ecs::world::CommandQueue::default();
        spawn_shadow_sources(&mut Commands::new(&mut queue, &world), Vec3::Y, Some(&[1.8, 7.2, 28.8]));
        queue.apply(&mut world);
        let sun: Vec<Vec<f32>> = world.query::<(&DirectionalLight, &bevy::light::CascadeShadowConfig)>().iter(&world)
            .filter(|(light, _)| light.illuminance > 0.0).map(|(_, c)| c.bounds.clone()).collect();
        assert_eq!(sun, [vec![1.8, 7.2, 28.8]]);
    }

    #[test]
    fn world_receiver_source_excludes_world_casters_and_emits_no_light() {
        let mut world = World::new();
        let mut queue = bevy::ecs::world::CommandQueue::default();
        spawn_shadow_sources(&mut Commands::new(&mut queue, &world), Vec3::Y, None);
        queue.apply(&mut world);
        let player = RenderLayers::from_layers(&[0, 28]);
        let terrain = RenderLayers::default();
        let mut receivers = 0;
        let mut character_sources = 0;
        let mut world_shadow = 0;
        for (light, layers, cascades, is_world_shadow) in world
            .query::<(&DirectionalLight, Option<&RenderLayers>, &bevy::light::CascadeShadowConfig, Has<crate::retail_render::WorldShadowLight>)>()
            .iter(&world)
        {
            let layers = layers.cloned().unwrap_or_default();
            assert!(light.shadows_enabled);
            if is_world_shadow {
                // The props' world shadow map: world sections only (layer 26), no light, not the CSM receiver.
                assert_eq!(layers, RenderLayers::layer(crate::retail_render::WORLD_SHADOW_LAYER));
                assert_eq!(light.illuminance, 0.);
                assert!(!light.affects_lightmapped_mesh_diffuse);
                assert_eq!(cascades.bounds.len(), 1);
                world_shadow += 1;
                continue;
            }
            assert!(layers.intersects(&player));
            if light.affects_lightmapped_mesh_diffuse {
                assert_eq!(light.illuminance, 0.);
                assert!(!layers.intersects(&terrain));
                assert_eq!(cascades.bounds, vec![24.]);
                assert_eq!(light.shadow_normal_bias, 0.);
                assert!(light.shadow_depth_bias < 0.005);
                receivers += 1;
            } else {
                assert_eq!(light.illuminance, 11_000.);
                assert!(layers.intersects(&terrain));
                character_sources += 1;
            }
        }
        assert_eq!((receivers, character_sources, world_shadow), (1, 1, 1));
    }

    #[test]
    fn cloth_and_shift_stamps_lerp_and_skin_stamps_multiply() {
        let data = |effect: Option<&str>| MaterialData { shader: String::new(), effect: effect.map(Into::into), params: vec![], specular: None, dirt: None };
        for e in ["cacstamp_cloth", "cacstamp_cloth_ropa", "cacstamp_shift"] {
            assert!(data(Some(e)).stamp_lerps(), "{e}");
        }
        for e in [Some("cacstamp_skin"), Some("cac_face"), Some("cac_cloth"), None] {
            assert!(!data(e).stamp_lerps(), "{e:?}");
        }
    }
}
