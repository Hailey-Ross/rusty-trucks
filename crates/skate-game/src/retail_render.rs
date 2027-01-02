//! Retail world materials for merged geometry.
//!
//! The old renderer gave every material its own bind group, so a material was a
//! draw. Here the material table is GPU data: `params` and `slots` are storage
//! arrays indexed by the `.skate` per-vertex material index, so one draw covers
//! every material in its slab (RFC 1 D1/D2).
//!
//! Only *textures* are slabbed. A `texture_2d_array` has a finite layer count
//! and every layer must share dimensions, so textures are grouped into pages by
//! size and a slab is sealed when a page fills. Parameters have no such limit,
//! which is why they are not what defines a slab.
use bevy::{
    asset::{AssetPath, RenderAssetUsages, embedded_asset, embedded_path, uuid_handle},
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    ecs::system::{SystemParamItem, lifetimeless::SRes},
    prelude::*,
    render::extract_component::ExtractComponent,
    render::{
        Render, RenderApp, RenderSystems,
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_asset::RenderAssets,
        renderer::{RenderDevice, RenderQueue},
        settings::WgpuFeatures,
        storage::GpuShaderStorageBuffer,
        render_resource::{
            AsBindGroup, AsBindGroupError, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor, BindGroupLayoutEntry, BindingResource, BindingType, BlendComponent,
            BlendFactor, BlendOperation, BlendState, BufferBindingType, BufferInitDescriptor, BufferUsages, ColorWrites, DepthBiasState, Extent3d, Face, OwnedBindingResource,
            PipelineCache, PreparedBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError, TextureDimension, TextureFormat, TextureViewDescriptor,
            TextureViewDimension, UnpreparedBindGroup, encase,
        },
        storage::ShaderStorageBuffer,
        texture::{FallbackImage, GpuImage},
    },
    shader::ShaderRef,
};
use skate_data::skate_map::SkateMap;
use std::collections::{BTreeMap, HashMap};

use crate::map_render::AssetSink;

/// Pages per slab. A `texture_2d_array` needs uniform layer dimensions, and
/// retail packages use more than a handful of sizes, so a single page would
/// force wholesale rescaling. Eight keeps the sampled-texture count inside the
/// 16-per-stage floor while covering the observed size spread.
pub(crate) const PAGE_CLASSES: usize = 8;

/// Conservative `max_texture_array_layers`. The scene is staged off the main
/// thread with no render device in hand, so this is a constant rather than a
/// queried limit; every desktop target we care about allows at least this many.
const MAX_PAGE_LAYERS: usize = 2048;

/// scene.hlsl's retail world ALPHAREF is 30, not the portable 0.5.
const ALPHA_REF: f32 = 30. / 255.;

/// Shader family of the retail `environment.transparent` materials
/// (`transparentenvironment_defaultPS` in `shaders_final.big`): chain-link
/// fences, wire mesh, grilles. Diffuse^2 times the shadowed lightmap, scaled by
/// the diffuse alpha (ALU 43), plus the lightmap-masked specular, with no normal
/// map and no `kd`; the output alpha is the diffuse alpha squared (ALU 53). See
/// the `fam == 16u` terms of `retail_world.wgsl`.
pub(crate) const TRANSPARENT_ENVIRONMENT_FAMILY: u32 = 16;

/// Alpha test reference of the retail `environment.transparent` blend state
/// (state 27 built in `sub_82CF5A10`, chosen by the technique setter
/// `sub_82CEC170`): GREATEREQUAL 16, tested against the output alpha.
const TRANSPARENT_ALPHA_REF: f32 = 16. / 255.;

/// Family 17: retail `advertisement_defaultPS` billboards: docs/hails-additions/35-world-shading-parity.md#advertisement-family-17
pub(crate) const ADVERTISEMENT_FAMILY: u32 = 17;

/// Family 18: retail `transparentincandescent_defaultPS` lit signs (blend state 24, 82CED6D8): docs/hails-additions/35-world-shading-parity.md#incandescent-transparent-family-18
pub(crate) const INCANDESCENT_TRANSPARENT_FAMILY: u32 = 18;

/// Families 19 / 20: retail `trafficlight.one` / `.two` (lamp UV sets from `g_TrafficLightsStatus_*`): docs/hails-additions/35-world-shading-parity.md#traffic-light-families
pub(crate) const TRAFFIC_LIGHT_ONE_FAMILY: u32 = 19;
pub(crate) const TRAFFIC_LIGHT_TWO_FAMILY: u32 = 20;

/// Family 21: retail `animated.flag` (`vertexanimate_defaultPS` / `_defaultVS` cloth sway): docs/hails-additions/35-world-shading-parity.md#animated-flag-family-21
pub(crate) const ANIMATED_FLAG_FAMILY: u32 = 21;

/// `mode.y` bit of `incandescent.videoscreen` materials: diffuse from the live feed while it runs: docs/hails-additions/35-world-shading-parity.md#videoscreen-live-feed
pub(crate) const VIDEO_SCREEN_FLAG: u32 = 1 << 10;
/// `mode.y` bits of a Skate 2 material and its program variants (Skate 2's own world programs): docs/hails-additions/65-other-skate-games.md#skate-2-world-shading
const SKATE2_FLAG: u32 = 1 << 14;
const SKATE2_TRANSPARENT: u32 = 1 << 11;
const SKATE2_DECAL_ZBIAS: u32 = 1 << 12;
const SKATE2_BACKLIT_ZBIAS: u32 = 1 << 13;
const SKATE2_TERRAIN: u32 = 1 << 15;
const SKATE2_BUILDING: u32 = 1 << 16;
/// The first Skate's materials (`rendering.lit_scale`): texture times baked light times one scale.
const PLAIN_LIGHT: u32 = 1 << 17;

/// Family 22: Skate 2's `godray.spotlight` light beams, added to the frame.
const GODRAY_FAMILY: u32 = 22;

pub(crate) const VIDEO_SCREEN_SHADER: &str = "incandescent.videoscreen";

/// Shared per-frame state: shadow floor, animation clock and authored ocean PCA.
/// Map-independent, so it is a fixed handle rather than a staged asset.
pub(crate) const FRAME_STATE: Handle<ShaderStorageBuffer> =
    uuid_handle!("7f3a1c58-9d21-4e0b-9a44-2c6b8e51d7a3");

// ---------------------------------------------------------------------------
// GPU data
// ---------------------------------------------------------------------------

/// Per-material shading constants. Byte layout must match `WorldParams` in
/// `retail_material_bindings.wgsl`: seventeen `vec4<f32>`, 272 bytes.
#[derive(Clone, Debug, Default)]
pub(crate) struct WorldParams {
    /// family, texture flags, alpha cutoff (-1 for opaque), exposure
    pub mode: Vec4,
    /// Diagnostic solid foliage colour; w=0 keeps retail shading.
    pub foliage_debug: Vec4,
    /// macro UV scale, opacity, detail UV scale, material multiplier
    pub surface: Vec4,
    /// tree LM scale/floor/tint, proxy multiplier: reference day capture
    pub family: Vec4,
    pub fog_ramp: Vec4,
    pub fog_color: Vec4,
    pub shadow_color: Vec4,
    pub sun_direction: Vec4,
    /// x: per-material decal strength (retail 1.0 for every decal).
    pub decal: Vec4,
    pub water: [Vec4; 4],
    /// Better Water fountains (family 30, not retail): the donor's `water` rows
    /// (see [`bind_fountain_donor`]); zero = no donor.
    pub fountain: [Vec4; 4],
}

impl WorldParams {
    pub(crate) const SIZE: usize = 17 * 16;

    fn encode(&self, out: &mut Vec<u8>) {
        for row in [
            self.mode,
            self.foliage_debug,
            self.surface,
            self.family,
            self.fog_ramp,
            self.fog_color,
            self.shadow_color,
            self.sun_direction,
            self.decal,
            self.water[0],
            self.water[1],
            self.water[2],
            self.water[3],
            self.fountain[0],
            self.fountain[1],
            self.fountain[2],
            self.fountain[3],
        ] {
            for component in row.to_array() {
                out.extend_from_slice(&component.to_le_bytes());
            }
        }
    }
}

/// Where each texture channel of one material lives, as `MaterialSlots` in the
/// shader: nine `u32`, 36 bytes.
///
/// Each channel packs `clamp << 31 | class << 16 | layer`. `ABSENT` is all ones,
/// whose class reads back above `PAGE_CLASSES` and so lands in the shader's
/// default branch; callers still gate on the presence bits in `mode.y`.
#[derive(Clone, Copy, Debug)]
struct MaterialSlots([u32; 9]);

const ABSENT: u32 = 0xffff_ffff;

impl Default for MaterialSlots {
    fn default() -> Self {
        Self([ABSENT; 9])
    }
}

impl MaterialSlots {
    const SIZE: usize = 36;

    fn encode(&self, out: &mut Vec<u8>) {
        for slot in self.0 {
            out.extend_from_slice(&slot.to_le_bytes());
        }
    }
}

fn pack_slot(class: usize, layer: usize, clamp: bool) -> u32 {
    debug_assert!(class < PAGE_SLOTS as usize && layer < MAX_PAGE_LAYERS);
    (u32::from(clamp) << 31) | ((class as u32) << 16) | layer as u32
}

/// Retail dynamic-shadow floor on the baked world: `min(lightmap^2, csm + (0.05, 0.09, 0.13))`: docs/hails-additions/35-world-shading-parity.md#world-shadow-floor
pub(crate) const RETAIL_WORLD_SHADOW_FLOOR: Vec3 = Vec3::new(0.05, 0.09, 0.13);

/// Family 15: the props' retail `dynamicobject_defaultPS` (no lightmap, sun + dynamic shadow), doc 27 "D9".
pub(crate) const DYNAMIC_OBJECT_FAMILY: u32 = 15;

/// Engine-side setting for the world shadow floor: retail by default, patched by
/// mods through `sdk.world.set_tuning('shadows', {world_floor = {r, g, b}})` and
/// rebuilt from the default when the mod stops (`modding::world_tuning`).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub(crate) struct WorldShadowSettings {
    pub floor: Vec3,
}

/// `WORLD_SHADOW_FLOOR` when the floor is set or a mod changes it (car shadows under bridges are
/// diagnosable from the log: retail floor or a mod's value).
fn log_world_shadow_floor(settings: Res<WorldShadowSettings>) {
    if settings.is_changed() {
        let f = settings.floor;
        info!(
            "WORLD_SHADOW_FLOOR rgb=[{:.3}, {:.3}, {:.3}] retail={}",
            f.x, f.y, f.z, f == RETAIL_WORLD_SHADOW_FLOOR
        );
    }
}

/// Retail world decal strength: the decal programs blend at the decal texture's own alpha.
pub(crate) const RETAIL_DECAL_OPACITY: f32 = 1.0;

/// Strength of every world decal (retail default; mods: `set_tuning('decals')`), as `frame_state.clock.w`.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub(crate) struct DecalSettings {
    pub opacity: f32,
}

impl Default for DecalSettings {
    fn default() -> Self {
        Self { opacity: RETAIL_DECAL_OPACITY }
    }
}

impl Default for WorldShadowSettings {
    fn default() -> Self {
        Self { floor: RETAIL_WORLD_SHADOW_FLOOR }
    }
}

/// Shared frame state, matching `FrameState` in the bindings module: 464 bytes.
///
/// `shadow.w` gates every dynamic-shadow read in the world shader. Shadows are
/// out of scope for v1 (RFC 1 D5), so it stays zero and the shader never touches
/// the cascade bindings; re-enabling them is a write to this field.
#[derive(Resource, Clone, ExtractResource)]
pub(crate) struct FrameStateData {
    pub shadow: Vec4,
    pub clock: Vec4,
    pub pca: [Vec4; 7],
    /// The same PCA animation at the water look's `wave_rate`, blended between
    /// frames, for family 33 water (water_look.rs). Equals `pca` at retail rate.
    pub pca_slow: [Vec4; 7],
    /// Water look layer (water_look.rs): x ripple scale, y reflection blur
    /// (mips), z third wave (0 / 1), w body calming (0 / 1).
    pub water_look: Vec4,
    /// Water look reflection tint (rgb); w the flowing water's ripple scale, 0 = the look stays off family 30.
    pub water_tint: Vec4,
    /// Water look ocean swells (family 31, not retail): x slope amplitude (0 = off), y wavelength (m), z speed (m/s).
    pub ocean_swell: Vec4,
    /// Water look fountains (family 30, not retail): x meters per basin wave tile (0 = off), y basin calming
    /// floor, z cascade foam, w the cascade clock (`water_time` at `cascade_rate`).
    pub fountain: Vec4,
    /// Water look fountain basins (not retail): rgb body color, w reflection share of the material's mask.
    pub fountain_body: Vec4,
    /// Water look fountain basins (not retail): x wave tilt gain.
    pub fountain_ripple: Vec4,
    /// Retail `g_ViewDotLight` (hash 0xE552F1C3, 826DD6B8): .x scales, .y floors tree lightmap, .z billboard floor.
    pub view_dot_light: Vec4,
    /// Retail `g_TrafficLightsStatus_1` / `_2`: one component per lamp slot; above 1 the lamp is on.
    pub traffic_lights: [Vec4; 2],
    /// x: 1 while the videoscreen feed is live (`video_screens.rs`), else the static screen texture.
    pub video_feed: Vec4,
    /// The props' world shadow term (`dynamicobject_defaultPS`, research b1022): x the floor (`g_CSMSelfBias.w`),
    /// y the window around the camera in meters, w 1 when on (data present).
    pub prop_world_shadow: Vec4,
    /// An area's fog (area_grading.rs): the ramp (w 1 = used in place of the materials' own) and the color. Zero on
    /// maps without a grading.
    pub area_fog: [Vec4; 2],
}

impl Default for FrameStateData {
    fn default() -> Self {
        Self {
            shadow: Vec4::ZERO,
            clock: Vec4::ZERO,
            pca: [Vec4::ZERO; 7],
            pca_slow: [Vec4::ZERO; 7],
            water_look: Vec4::ZERO,
            water_tint: Vec4::ZERO,
            ocean_swell: Vec4::ZERO,
            fountain: Vec4::ZERO,
            fountain_body: Vec4::ZERO,
            fountain_ripple: Vec4::ZERO,
            view_dot_light: RETAIL_VIEW_DOT_LIGHT,
            traffic_lights: [Vec4::ZERO; 2],
            video_feed: Vec4::ZERO,
            prop_world_shadow: Vec4::ZERO,
            area_fog: [Vec4::ZERO; 2],
        }
    }
}

/// Retail `g_ViewDotLight` before the first camera frame: `.x` at a view
/// perpendicular to the light (see `ViewDotLightParams`).
const RETAIL_VIEW_DOT_LIGHT: Vec4 = Vec4::new(0.5, 0.02, 0.4, 0.);

/// The props' world shadow (research b1022): retail's sun-aligned world shadow map around the camera, which
/// `dynamicobject_defaultPS` reads as `max(world, g_CSMSelfBias.w)`. `retail` = the disc's `rendering/cascade_shadowmap`
/// values (`render-parameters.json` `rendering.cascade_shadowmap`), `None` without them (the term stays lit, no invented
/// constants); `floor` / `window` = those values or a mod's (`set_tuning('shadows', {prop_floor, prop_window})`).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct PropWorldShadow {
    pub retail: Option<(f32, f32)>,
    pub floor: f32,
    pub window: f32,
}

impl PropWorldShadow {
    /// From the `rendering.cascade_shadowmap` rows: [self bias xyz, floor (w)], [window, light depth range, 0, 0].
    fn from_rows(rows: &[[f32; 4]]) -> Option<Self> {
        let [bias, extent] = rows else { return None };
        let (floor, window) = (bias[3], extent[0]);
        (floor.is_finite() && (0.0..=1.0).contains(&floor) && window.is_finite() && window > 0.0)
            .then_some(Self { retail: Some((floor, window)), floor, window })
    }

    /// The frame row: x floor, y the map's texels per side, z 1 for the debug view (`SKATE_DEBUG_PROP_SHADOW=1`: props
    /// drawn green where the world shadow term is lit, red where shaded), w 1 when on.
    pub(crate) fn row(&self) -> Vec4 {
        if self.retail.is_none() && self.window <= 0.0 {
            return Vec4::ZERO;
        }
        static DEBUG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let debug = *DEBUG.get_or_init(|| std::env::var("SKATE_DEBUG_PROP_SHADOW").is_ok_and(|v| v == "1"));
        Vec4::new(self.floor, WORLD_SHADOW_MAP_SIZE as f32, if debug { 1.0 } else { 0.0 }, 1.0)
    }
}

/// Retail's self-shadow bias of the sun map (`g_CSMSelfBias.xyz`), one world height in meters per cascade, near to far:
/// docs/hails-additions/27-dynamic-props.md "D9d". `retail` = the disc's, `None` without them (the engine's one bias
/// stays); `heights` = those values or a mod's.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct SunSelfBias {
    pub retail: Option<[f32; 3]>,
    pub heights: Option<[f32; 3]>,
}

impl SunSelfBias {
    /// From the `rendering.cascade_shadowmap` rows: [self bias xyz, floor], [window, light depth range (m), 0, 0].
    fn from_rows(rows: &[[f32; 4]]) -> Option<Self> {
        let [bias, extent] = rows else { return None };
        let range = extent[1];
        let heights = [bias[0] * range, bias[1] * range, bias[2] * range];
        (range > 0.0 && heights.iter().all(|h| h.is_finite() && *h >= 0.0))
            .then_some(Self { retail: Some(heights), heights: Some(heights) })
    }

    /// The offsets toward the light that raise a receiver by `heights`; `up` = the y of the direction to the light.
    /// Cascades past the third keep the last value.
    fn along_light(&self, up: f32) -> Option<bevy::pbr::CascadeDepthBias> {
        let heights = self.heights.filter(|_| up > 1e-3)?;
        Some(bevy::pbr::CascadeDepthBias(std::array::from_fn(|i| heights[i.min(2)] / up)))
    }
}

/// Keeps the sun's per-cascade bias on [`SunSelfBias`]. Retail has no normal bias, so the sun's is off with it.
#[allow(clippy::type_complexity)]
fn advance_sun_self_bias(
    mut commands: Commands,
    bias: Option<Res<SunSelfBias>>,
    mut suns: Query<
        (Entity, &mut DirectionalLight, &GlobalTransform, Option<&bevy::pbr::CascadeDepthBias>),
        (With<crate::retail_character::ShadowSource>, Without<WorldShadowLight>),
    >,
) {
    for (entity, mut light, transform, current) in &mut suns {
        if light.illuminance <= 0.0 {
            continue;
        }
        let wanted = bias.as_ref().and_then(|b| b.along_light(transform.back().y));
        if current.copied() == wanted {
            continue;
        }
        info!("SUN_SELF_BIAS heights={:?} along_light={wanted:?}", bias.as_ref().and_then(|b| b.heights));
        match wanted {
            Some(wanted) => {
                commands.entity(entity).insert(wanted);
                light.shadow_normal_bias = 0.0;
            }
            None => {
                commands.entity(entity).remove::<bevy::pbr::CascadeDepthBias>();
                light.shadow_normal_bias = DirectionalLight::DEFAULT_SHADOW_NORMAL_BIAS;
            }
        }
    }
}

/// Render layer of the world sections, the only casters of the world shadow map (research b1023).
pub(crate) const WORLD_SHADOW_LAYER: usize = 26;
/// Retail's world shadow map: 512 x 512 (research b1022 / b1023).
pub(crate) const WORLD_SHADOW_MAP_SIZE: u32 = 512;

/// On every world section draw: a world shadow caster.
#[derive(Component, Clone, Copy, Default)]
pub(crate) struct WorldShadowCaster;

/// The light that draws the world shadow map (`ShadowMapOverride`, layer [`WORLD_SHADOW_LAYER`]).
#[derive(Component)]
pub(crate) struct WorldShadowLight;

/// Retail's world shadow view (BuildFrustum 827FB200, BuildCullList 827FCD28, ComputeViewBlock 827FB608; research
/// b1023): a sun-aligned box of half-width `half_width` centered on the camera, x/y snapped to whole texels, depth =
/// the world height between the casters' Y range padded by 15% (reverse depth: higher = nearer). `None` without a
/// caster in the box (retail keeps the depth column unless |f - n| > 0).
pub(crate) fn world_shadow_view(sun_forward: Vec3, camera: Vec3, half_width: f32, casters: impl IntoIterator<Item = (Vec3, Vec3)>) -> Option<(Mat4, Mat4)> {
    let d = (-sun_forward).try_normalize()?;
    let seed = if d.y.abs() > 0.999 { Vec3::X } else { Vec3::Y };
    let f_axis = d.cross(seed).normalize();
    let u_axis = d.cross(f_axis).normalize();
    let world_from_view = Mat4::from_cols(f_axis.extend(0.0), u_axis.extend(0.0), d.extend(0.0), camera.extend(1.0));
    let view_from_world = world_from_view.inverse();
    let (mut min_y, mut max_y) = (f32::MAX, f32::MIN_POSITIVE);
    for (min, max) in casters {
        let (center, half) = ((min + max) * 0.5, (max - min) * 0.5);
        let c = view_from_world.transform_point3(center);
        let ex = half.dot(f_axis.abs());
        let ey = half.dot(u_axis.abs());
        if c.x.abs() - ex <= half_width && c.y.abs() - ey <= half_width {
            min_y = min_y.min(min.y);
            max_y = max_y.max(max.y);
        }
    }
    let range = max_y - min_y;
    if !(range > 0.0) {
        return None;
    }
    let (n, f) = (min_y - 0.15 * range, max_y + 0.15 * range);
    let snap = WORLD_SHADOW_MAP_SIZE as f32 * 0.5;
    let mut r0 = view_from_world.row(0) / half_width;
    let mut r1 = view_from_world.row(1) / half_width;
    r0.w = (r0.w * snap).floor() / snap;
    r1.w = (r1.w * snap).floor() / snap;
    let r2 = Vec4::new(0.0, 1.0 / (f - n), 0.0, -n / (f - n));
    let clip_from_world = Mat4::from_cols(r0, r1, r2, Vec4::W).transpose();
    Some((world_from_view, clip_from_world))
}

#[allow(clippy::type_complexity)]
fn advance_world_shadow_light(
    mut commands: Commands,
    params: Option<Res<PropWorldShadow>>,
    lights: Query<Entity, With<WorldShadowLight>>,
    suns: Query<(&DirectionalLight, &GlobalTransform), (With<crate::retail_character::ShadowSource>, Without<WorldShadowLight>)>,
    cameras: Query<&GlobalTransform, With<crate::camera::GameplayCamera>>,
    casters: Query<(&bevy::camera::primitives::Aabb, &GlobalTransform), With<WorldShadowCaster>>,
) {
    let Ok(light) = lights.single() else { return };
    let Some(params) = params.filter(|p| p.row().w > 0.0) else { return };
    let Some((_, sun)) = suns.iter().find(|(l, _)| l.illuminance > 0.0) else { return };
    let Some(camera) = cameras.iter().next() else { return };
    let boxes = casters.iter().map(|(aabb, t)| {
        let center = t.transform_point(aabb.center.into());
        let m = t.affine().matrix3;
        let half = Vec3::new(
            Vec3::from(m.row(0).abs()).dot(aabb.half_extents.into()),
            Vec3::from(m.row(1).abs()).dot(aabb.half_extents.into()),
            Vec3::from(m.row(2).abs()).dot(aabb.half_extents.into()),
        );
        (center - half, center + half)
    });
    if let Some((world_from_view, clip_from_world)) = world_shadow_view(*sun.forward(), camera.translation(), params.window, boxes) {
        commands.entity(light).insert(bevy::pbr::ShadowMapOverride { size: WORLD_SHADOW_MAP_SIZE, world_from_view, clip_from_world });
    }
}

fn load_prop_world_shadow(mut commands: Commands, config: Res<crate::config::Config>) {
    let rows = MaterialTuning::load(&config.asset_root).rows.remove("rendering.cascade_shadowmap");
    let params = rows.as_deref().and_then(PropWorldShadow::from_rows).unwrap_or_default();
    info!("PROP_WORLD_SHADOW floor={:.3} window={:.1} from_data={}", params.floor, params.window, params.retail.is_some());
    commands.insert_resource(params);
    commands.insert_resource(rows.as_deref().and_then(SunSelfBias::from_rows).unwrap_or_default());
}

fn advance_prop_world_shadow(params: Option<Res<PropWorldShadow>>, mut state: ResMut<FrameStateData>) {
    let row = params.map_or(Vec4::ZERO, |p| p.row());
    if state.prop_world_shadow != row {
        info!("PROP_WORLD_SHADOW row floor={:.3} map_texels={:.0} debug={} on={}", row.x, row.y, row.z, row.w);
        state.prop_world_shadow = row;
    }
}

/// Inputs of `g_ViewDotLight` from VLT `rendering.default` (828012D0), mod-changeable: docs/hails-additions/35-world-shading-parity.md#viewdotlight-inputs
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub(crate) struct ViewDotLightParams {
    pub light: Vec3,
    pub bias: f32,
    pub scale: f32,
    pub tree_floor: f32,
    pub light_floor: f32,
}

impl Default for ViewDotLightParams {
    fn default() -> Self {
        Self { light: Vec3::new(0.5, 0., -0.879), bias: 0.5, scale: 0.2, tree_floor: 0.02, light_floor: 0.4 }
    }
}

impl ViewDotLightParams {
    /// From the `rendering.default` rows: light direction, (bias, scale), (tree
    /// floor, light floor).
    fn from_rows(rows: &[[f32; 4]]) -> Option<Self> {
        let [light, factors, floors] = rows else { return None };
        let params = Self {
            light: Vec3::new(light[0], light[1], light[2]),
            bias: factors[0],
            scale: factors[1],
            tree_floor: floors[0],
            light_floor: floors[1],
        };
        let values = [params.light.x, params.light.y, params.light.z, params.bias, params.scale, params.tree_floor, params.light_floor];
        values.iter().all(|v| v.is_finite()).then_some(params)
    }

    pub(crate) fn value(&self, forward: Vec3) -> Vec4 {
        Vec4::new(self.bias + self.scale * forward.dot(self.light), self.tree_floor, self.light_floor, 0.)
    }
}

impl FrameStateData {
    const SIZE: usize = 29 * 16;

    /// Turns the world's dynamic-shadow reads on with `floor` as the lightest
    /// value a dynamic shadow can leave on the baked world (see
    /// [`RETAIL_WORLD_SHADOW_FLOOR`]).
    ///
    /// `blended`: the first Skate's rule, which fades the baked light toward `floor` by the shadow's strength; w is 2.
    pub(crate) fn enable_world_shadows(&mut self, floor: Vec3, blended: bool) {
        self.shadow = floor.clamp(Vec3::ZERO, Vec3::ONE).extend(if blended { 2. } else { 1. });
    }

    /// The rows in shader order (shadow, clock, PCA, slow PCA, water look, tint, ocean swell, fountain and basin body, view-dot-light, traffic lights).
    fn rows(&self) -> impl Iterator<Item = Vec4> + '_ {
        std::iter::once(self.shadow)
            .chain(std::iter::once(self.clock))
            .chain(self.pca)
            .chain(self.pca_slow)
            .chain([self.water_look, self.water_tint, self.ocean_swell, self.fountain, self.fountain_body, self.fountain_ripple])
            .chain(std::iter::once(self.view_dot_light))
            .chain(self.traffic_lights)
            .chain(std::iter::once(self.video_feed))
            .chain(std::iter::once(self.prop_world_shadow))
            .chain(self.area_fog)
    }

    /// The buffer bytes, little-endian f32 lanes, in a fixed array: no allocation per frame (b250).
    fn encode(&self) -> [u8; Self::SIZE] {
        let mut out = [0u8; Self::SIZE];
        for (i, value) in self.rows().flat_map(|row| row.to_array()).enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&value.to_le_bytes());
        }
        out
    }

    /// The previous `Vec` encoder, kept as the tests' reference for [`Self::encode`].
    #[cfg(test)]
    fn encode_vec(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(Self::SIZE);
        for row in std::iter::once(self.shadow)
            .chain(std::iter::once(self.clock))
            .chain(self.pca)
            .chain(self.pca_slow)
            .chain([self.water_look, self.water_tint, self.ocean_swell, self.fountain, self.fountain_body, self.fountain_ripple])
            .chain(std::iter::once(self.view_dot_light))
            .chain(self.traffic_lights)
            .chain(std::iter::once(self.video_feed))
            .chain(std::iter::once(self.prop_world_shadow))
            .chain(self.area_fog)
        {
            for component in row.to_array() {
                out.extend_from_slice(&component.to_le_bytes());
            }
        }
        out
    }
}

/// Marks a camera that wants the retail tone curve rather than Bevy's.
///
/// `retail_exposure` meters this view and runs the tone pass on it. The world
/// shader emits linear radiance premultiplied by the baseline exposure of 2.5,
/// which the tone curve divides back out, so a camera without this marker
/// renders that unmapped signal straight into an 8-bit surface and clips
/// everything bright to white.
#[derive(Component, ExtractComponent, Clone, Copy, Default, Debug)]
pub(crate) struct RetailTone;

/// A [RetailTone] view that applies the tone curve without metering (the exposure state is shared; the
/// videoscreen feed must not adapt it a second time per frame).
#[derive(Component, ExtractComponent, Clone, Copy, Default, Debug)]
pub(crate) struct ToneOnly;

/// A [RetailTone] view that keeps what it did not draw see-through (a picture over another one).
#[derive(Component, ExtractComponent, Clone, Copy, Default, Debug)]
pub(crate) struct SeeThrough;

// ---------------------------------------------------------------------------
// Render classes
// ---------------------------------------------------------------------------

/// Pipeline state that cannot vary per vertex, and therefore cannot be merged
/// into one draw.
///
/// Alpha testing is a class, even though the cutoff itself lives in `mode.z`
/// per material. A shader that can `discard` cannot resolve depth before it
/// runs, so the hardware stops writing depth early and nothing rejects the
/// fragments hidden behind it. Sharing one draw between opaque and alpha-tested
/// geometry therefore imposed alpha-tested overdraw on the whole world: the
/// opaque pass shaded 2.16x the pixels it kept. Keeping the classes apart lets
/// the opaque variant compile without `discard` and reject hidden fragments
/// before shading them. The split only costs a draw where one slab holds both
/// kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum RenderClass {
    Opaque,
    OpaqueTwoSided,
    Cutout,
    CutoutTwoSided,
    Blended,
    BlendedTwoSided,
    /// Retail `environment.transparent` (fences): blended, but with depth write
    /// on, color writes to RGB only and one-sided culling (depth state 2,
    /// blend state 27, rasterizer state 1 in `sub_82CEC170`).
    BlendedDepthWrite,
    /// Retail `incandescent.transparent` (lit signs): blended with depth write
    /// on like the fences, but writing alpha too and without an alpha test
    /// (blend state 24 instead of 27).
    BlendedDepthWriteRgba,
    /// Skate 2's `decalzbias` / `zbiasincandescentbacklit`: blended, drawn nearer the camera than what it lies on.
    BlendedOverlay,
    /// Skate 2's `godrayspotlight`: ONE / ONE, no culling.
    Additive,
}

impl RenderClass {
    /// `cutout` only separates the opaque classes. A blended material resolves
    /// coverage by blending, and its cutoff is honoured by the same shader
    /// variant either way, so splitting it would buy nothing.
    fn new(blended: bool, cutout: bool, two_sided: bool) -> Self {
        match (blended, cutout, two_sided) {
            (true, _, false) => Self::Blended,
            (true, _, true) => Self::BlendedTwoSided,
            (false, true, false) => Self::Cutout,
            (false, true, true) => Self::CutoutTwoSided,
            (false, false, false) => Self::Opaque,
            (false, false, true) => Self::OpaqueTwoSided,
        }
    }

    pub(crate) fn two_sided(self) -> bool {
        matches!(
            self,
            Self::OpaqueTwoSided | Self::CutoutTwoSided | Self::BlendedTwoSided | Self::Additive
        )
    }

    /// Whether this class's shader variant keeps the `discard`, and so gives up
    /// early depth writes.
    fn discards(self) -> bool {
        !matches!(self, Self::Opaque | Self::OpaqueTwoSided)
    }

    fn alpha_mode(self) -> AlphaMode {
        match self {
            // Genuinely opaque: no cutoff reaches the shader, so Bevy must not
            // set MAY_DISCARD either.
            Self::Opaque | Self::OpaqueTwoSided => AlphaMode::Opaque,
            // `Mask` so Bevy sets MAY_DISCARD; the threshold is per-material in
            // `mode.z`.
            Self::Cutout | Self::CutoutTwoSided => AlphaMode::Mask(ALPHA_REF),
            Self::Blended
            | Self::BlendedTwoSided
            | Self::BlendedDepthWrite
            | Self::BlendedDepthWriteRgba
            | Self::BlendedOverlay
            | Self::Additive => AlphaMode::Blend,
        }
    }

    /// Whether this class's pipeline turns depth write on over Bevy's blended
    /// state (retail depth state 2).
    fn retail_depth_write(self) -> bool {
        matches!(self, Self::BlendedDepthWrite | Self::BlendedDepthWriteRgba)
    }

    /// Whether the color target's alpha channel is masked off (retail blend
    /// state 27 writes RGB only).
    fn masks_alpha(self) -> bool {
        self == Self::BlendedDepthWrite
    }

    pub(crate) const ALL: [Self; 10] = [
        Self::Opaque,
        Self::OpaqueTwoSided,
        Self::Cutout,
        Self::CutoutTwoSided,
        Self::Blended,
        Self::BlendedTwoSided,
        Self::BlendedDepthWrite,
        Self::BlendedDepthWriteRgba,
        Self::BlendedOverlay,
        Self::Additive,
    ];
}

// ---------------------------------------------------------------------------
// Material asset
// ---------------------------------------------------------------------------

/// One slab's worth of world materials, plus the pipeline state of one class.
///
/// Every field except `class` is shared between the classes of a slab, so the
/// four class variants cost four bind groups, not four copies of the data.
/// The page bindings are either eight fixed bindings or one binding array
/// ([native_pages]): docs/hails-additions/49-lower-end-machines.md#native-pages-steps-1-2
#[derive(Asset, TypePath, Clone, Debug)]
pub(crate) struct WorldMaterial {
    pub shared: WorldShared,
    /// Eight on the fixed path; up to [PAGE_SLOTS] on the array path.
    pub pages: std::sync::Arc<[Handle<Image>]>,
    pub class: RenderClass,
}

/// The bindings of [WorldMaterial] that do not depend on the page path.
#[derive(AsBindGroup, Clone, Debug)]
pub(crate) struct WorldShared {
    #[storage(0, read_only)]
    pub params: Handle<ShaderStorageBuffer>,
    #[storage(1, read_only)]
    pub slots: Handle<ShaderStorageBuffer>,
    #[storage(2, read_only)]
    pub frame_state: Handle<ShaderStorageBuffer>,
    #[texture(12, dimension = "cube_array")]
    pub cubes: Handle<Image>,
    /// The per-draw inputs of the environmentpark programs (skate.Park pieces; [ParkDraw]).
    #[uniform(13)]
    pub park: ParkDraw,
    /// The videoscreen feed (`video_screens::VIDEO_FEED`), sampled by [VIDEO_SCREEN_FLAG] materials.
    #[texture(14)]
    #[sampler(15)]
    pub video_feed: Handle<Image>,
}

/// The fixed page bindings 3..10 and the repeat sampler 11 (page 0's sampler).
#[derive(AsBindGroup)]
struct EightPages {
    #[texture(3, dimension = "2d_array")]
    #[sampler(11)]
    page_0: Handle<Image>,
    #[texture(4, dimension = "2d_array")]
    page_1: Handle<Image>,
    #[texture(5, dimension = "2d_array")]
    page_2: Handle<Image>,
    #[texture(6, dimension = "2d_array")]
    page_3: Handle<Image>,
    #[texture(7, dimension = "2d_array")]
    page_4: Handle<Image>,
    #[texture(8, dimension = "2d_array")]
    page_5: Handle<Image>,
    #[texture(9, dimension = "2d_array")]
    page_6: Handle<Image>,
    #[texture(10, dimension = "2d_array")]
    page_7: Handle<Image>,
}

/// Elements of the page binding array (`retail_material_bindings.wgsl` PAGE_SLOTS).
pub(crate) const PAGE_SLOTS: u32 = 128;

/// [WorldShared::park]: a uniform on the fixed path, a read-only storage buffer beside the page binding array.
const PARK_BINDING: u32 = 13;

static NATIVE_PAGES: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

/// Whether the world pages are bound as one binding array; decided once per process (`page_path::PagePathPlugin`,
/// with the features and the environment alone when that never ran).
pub(crate) fn native_pages(device: &RenderDevice) -> bool {
    *NATIVE_PAGES.get_or_init(|| match crate::page_path::decided() {
        Some(path) => *path == crate::page_path::PagePath::Array,
        None => {
            let on = native_pages_allowed(
                device.features(),
                device.limits().max_binding_array_elements_per_shader_stage,
                std::env::var("SKATE_NATIVE_PAGES").ok().as_deref(),
            );
            info!("world pages: {} (no page path decision)", if on { "binding array" } else { "eight fixed bindings" });
            on
        }
    })
}

pub(crate) fn native_pages_allowed(features: WgpuFeatures, max_array_elements: u32, env: Option<&str>) -> bool {
    let needed = WgpuFeatures::TEXTURE_BINDING_ARRAY
        | WgpuFeatures::SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING
        | WgpuFeatures::TEXTURE_COMPRESSION_BC;
    features.contains(needed) && max_array_elements >= PAGE_SLOTS && env.map(str::trim) != Some("0")
}

impl WorldMaterial {
    fn with_pages(
        params: Handle<ShaderStorageBuffer>,
        slots: Handle<ShaderStorageBuffer>,
        pages: &std::sync::Arc<[Handle<Image>]>,
        cubes: Handle<Image>,
        class: RenderClass,
    ) -> Self {
        Self {
            shared: WorldShared {
                params,
                slots,
                frame_state: FRAME_STATE,
                cubes,
                park: ParkDraw::default(),
                video_feed: crate::video_screens::VIDEO_FEED,
            },
            pages: pages.clone(),
            class,
        }
    }

    fn eight_pages(&self) -> EightPages {
        // The array path uses only page 0's sampler from these.
        let [page_0, page_1, page_2, page_3, page_4, page_5, page_6, page_7] =
            std::array::from_fn(|i| self.pages.get(i).or(self.pages.first()).cloned().unwrap_or_default());
        EightPages { page_0, page_1, page_2, page_3, page_4, page_5, page_6, page_7 }
    }
}

#[cfg(test)]
#[path = "retail_render_page_tests.rs"]
mod page_tests;

pub(crate) fn world_layout_entries(render_device: &RenderDevice, force_no_bindless: bool, page_array: bool) -> Vec<BindGroupLayoutEntry> {
    let mut entries = WorldShared::bind_group_layout_entries(render_device, force_no_bindless);
    let mut pages = EightPages::bind_group_layout_entries(render_device, force_no_bindless);
    if page_array {
        for entry in entries.iter_mut().filter(|entry| entry.binding == PARK_BINDING) {
            if let BindingType::Buffer { ty, .. } = &mut entry.ty {
                *ty = BufferBindingType::Storage { read_only: true };
            }
        }
        pages.retain(|entry| !(4..=10).contains(&entry.binding));
        for entry in pages.iter_mut().filter(|entry| entry.binding == 3) {
            entry.count = std::num::NonZeroU32::new(PAGE_SLOTS);
        }
    }
    entries.extend(pages);
    entries.sort_by_key(|entry| entry.binding);
    entries
}

impl AsBindGroup for WorldMaterial {
    type Data = WorldMaterialKey;
    type Param = (SRes<RenderAssets<GpuImage>>, SRes<FallbackImage>, SRes<RenderAssets<GpuShaderStorageBuffer>>);

    fn label() -> &'static str {
        "WorldMaterial"
    }

    fn bind_group_data(&self) -> Self::Data {
        self.into()
    }

    fn bind_group_layout_entries(render_device: &RenderDevice, force_no_bindless: bool) -> Vec<BindGroupLayoutEntry> {
        world_layout_entries(render_device, force_no_bindless, native_pages(render_device))
    }

    fn unprepared_bind_group(
        &self,
        layout: &BindGroupLayout,
        render_device: &RenderDevice,
        param: &mut SystemParamItem<'_, '_, Self::Param>,
        force_no_bindless: bool,
    ) -> Result<UnpreparedBindGroup, AsBindGroupError> {
        if native_pages(render_device) {
            return Err(AsBindGroupError::CreateBindGroupDirectly);
        }
        let mut bindings = self.shared.unprepared_bind_group(layout, render_device, param, force_no_bindless)?.bindings;
        bindings.extend(self.eight_pages().unprepared_bind_group(layout, render_device, param, force_no_bindless)?.bindings.0);
        Ok(UnpreparedBindGroup { bindings })
    }

    fn as_bind_group(
        &self,
        layout_descriptor: &BindGroupLayoutDescriptor,
        render_device: &RenderDevice,
        pipeline_cache: &PipelineCache,
        param: &mut SystemParamItem<'_, '_, Self::Param>,
    ) -> Result<PreparedBindGroup, AsBindGroupError> {
        let layout = pipeline_cache.get_bind_group_layout(layout_descriptor);
        let mut bindings = if native_pages(render_device) {
            let mut bindings = self.shared.unprepared_bind_group(&layout, render_device, param, false)?.bindings;
            let eight = self.eight_pages().unprepared_bind_group(&layout, render_device, param, false)?.bindings;
            bindings.extend(eight.0.into_iter().filter(|(binding, _)| *binding == 11));
            let mut park = encase::StorageBuffer::new(Vec::new());
            park.write(&self.shared.park).expect("ParkDraw encodes");
            let park = render_device.create_buffer_with_data(&BufferInitDescriptor {
                label: Some("world park draw"),
                contents: &park.into_inner(),
                usage: BufferUsages::STORAGE,
            });
            for (binding, resource) in bindings.iter_mut() {
                if *binding == PARK_BINDING {
                    *resource = OwnedBindingResource::Buffer(park.clone());
                }
            }
            bindings
        } else {
            self.unprepared_bind_group(&layout, render_device, param, false)?.bindings
        };
        bindings.sort_by_key(|(binding, _)| *binding);
        let (images, fallback, _) = param;
        let mut views = Vec::with_capacity(PAGE_SLOTS as usize);
        if native_pages(render_device) {
            debug_assert!(self.pages.len() <= PAGE_SLOTS as usize);
            for page in self.pages.iter() {
                views.push(&*images.get(page).ok_or(AsBindGroupError::RetryNextUpdate)?.texture_view);
            }
            views.resize(PAGE_SLOTS as usize, &*fallback.d2_array.texture_view);
        }
        let mut entries: Vec<BindGroupEntry> = bindings
            .iter()
            .map(|(binding, resource)| BindGroupEntry { binding: *binding, resource: resource.get_binding() })
            .collect();
        if !views.is_empty() {
            entries.push(BindGroupEntry { binding: 3, resource: BindingResource::TextureViewArray(&views) });
        }
        let bind_group = render_device.create_bind_group(Self::label(), &layout, &entries);
        if !views.is_empty() {
            crate::page_path::array_bound();
        }
        Ok(PreparedBindGroup { bindings, bind_group })
    }
}

/// Per-draw inputs of the environmentpark programs (b439, b442 / b443): tint and shadow colors.
#[derive(bevy::render::render_resource::ShaderType, Clone, Copy, Debug, PartialEq)]
pub(crate) struct ParkDraw {
    /// rgb: the piece's tint; w: opacity, 1 except on a sinking prop's blended copy (`physics::prop_water`).
    pub tint: Vec4,
    pub dynamic_shadow: Vec4,
    pub exponential_shadow: Vec4,
    /// The world's projected lightmap bounds (x0, x1, z0, z1; research b440), bound as the material's lightmap
    /// channel; zero = none (neutral 1).
    pub lightmap_bounds: Vec4,
}

impl Default for ParkDraw {
    fn default() -> Self {
        Self {
            tint: Vec4::ONE,
            dynamic_shadow: Vec4::new(0.2, 0.2, 0.2, 1.0),
            exponential_shadow: Vec4::new(0.2, 0.2, 0.2, 1.0),
            lightmap_bounds: Vec4::ZERO,
        }
    }
}

/// Only the state `specialize` needs: face culling, and whether the fragment
/// shader keeps its `discard`.
///
/// Bevy's own pipeline key carries the alpha mode, but it selects blend state
/// rather than shader defs, so the `discard` has to be keyed here.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct WorldMaterialKey {
    two_sided: bool,
    discards: bool,
    retail_depth_write: bool,
    masks_alpha: bool,
    overlay: bool,
    additive: bool,
}

impl From<&WorldMaterial> for WorldMaterialKey {
    fn from(material: &WorldMaterial) -> Self {
        Self {
            two_sided: material.class.two_sided(),
            discards: material.class.discards(),
            retail_depth_write: material.class.retail_depth_write(),
            masks_alpha: material.class.masks_alpha(),
            overlay: material.class == RenderClass::BlendedOverlay,
            additive: material.class == RenderClass::Additive,
        }
    }
}

// Use the same path derivation as embedded_asset!: alternate binary targets have
// a different crate namespace even though they share these source files.
fn retail_shader(path: &str) -> ShaderRef {
    AssetPath::from(embedded_path!(path))
        .with_source("embedded")
        .into()
}

impl Material for WorldMaterial {
    fn vertex_shader() -> ShaderRef {
        retail_shader("retail_world.wgsl")
    }

    fn fragment_shader() -> ShaderRef {
        retail_shader("retail_world.wgsl")
    }

    // Shadow maps are built from the prepass, and `specialize` below declares one
    // vertex layout for every pipeline. Both prepass stages are ours so that the
    // layout and the shader agree about where `material_index` lives.
    fn prepass_vertex_shader() -> ShaderRef {
        retail_shader("retail_depth.wgsl")
    }

    fn prepass_fragment_shader() -> ShaderRef {
        retail_shader("retail_depth.wgsl")
    }

    fn alpha_mode(&self) -> AlphaMode {
        self.class.alpha_mode()
    }

    fn specialize(
        _: &bevy::pbr::MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &bevy::mesh::MeshVertexBufferLayoutRef,
        key: bevy::pbr::MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // The material index is a vertex attribute, so the layout is ours to
        // declare rather than Bevy's mesh pipeline's.
        descriptor.vertex.buffers = vec![layout.0.get_layout(&[
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            Mesh::ATTRIBUTE_NORMAL.at_shader_location(1),
            Mesh::ATTRIBUTE_UV_0.at_shader_location(2),
            Mesh::ATTRIBUTE_UV_1.at_shader_location(3),
            Mesh::ATTRIBUTE_COLOR.at_shader_location(4),
            crate::skate_world::ATTRIBUTE_MATERIAL_INDEX.at_shader_location(5),
            Mesh::ATTRIBUTE_TANGENT.at_shader_location(6),
        ])?];
        // Retail foliage is two-sided; opaque world triangles retain winding.
        descriptor.primitive.cull_mode = if key.bind_group_data.two_sided {
            None
        } else {
            Some(Face::Back)
        };
        // Only the classes that can actually reject a texel compile the
        // `discard`. Without it the hardware resolves depth before the shader
        // runs, so hidden fragments never reach it.
        if key.bind_group_data.discards
            && let Some(fragment) = &mut descriptor.fragment
        {
            fragment.shader_defs.push("WORLD_ALPHA_CUTOFF".into());
        }
        if NATIVE_PAGES.get() == Some(&true) {
            descriptor.vertex.shader_defs.push("WORLD_PAGE_ARRAY".into());
            if let Some(fragment) = &mut descriptor.fragment {
                fragment.shader_defs.push("WORLD_PAGE_ARRAY".into());
            }
        }
        // Bevy's blended pipeline leaves depth write off; the retail fence and
        // lit-sign states write depth, and the fence state only color.
        if key.bind_group_data.retail_depth_write {
            if let Some(depth) = &mut descriptor.depth_stencil {
                depth.depth_write_enabled = true;
            }
            // Blend states 24 and 27: SRC_ALPHA / INV_SRC_ALPHA / ADD for color
            // and alpha alike (Bevy's ALPHA_BLENDING uses ONE for source alpha).
            let over = BlendComponent {
                src_factor: BlendFactor::SrcAlpha,
                dst_factor: BlendFactor::OneMinusSrcAlpha,
                operation: BlendOperation::Add,
            };
            if let Some(fragment) = &mut descriptor.fragment {
                for target in fragment.targets.iter_mut().flatten() {
                    target.blend = Some(BlendState { color: over, alpha: over });
                }
            }
        }
        if key.bind_group_data.overlay
            && let Some(depth) = &mut descriptor.depth_stencil
        {
            depth.bias = DepthBiasState { constant: 4096, slope_scale: 1., clamp: 0. };
        }
        if key.bind_group_data.additive {
            let add = BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::One, operation: BlendOperation::Add };
            if let Some(fragment) = &mut descriptor.fragment {
                for target in fragment.targets.iter_mut().flatten() {
                    target.blend = Some(BlendState { color: add, alpha: add });
                }
            }
        }
        if key.bind_group_data.masks_alpha {
            if let Some(fragment) = &mut descriptor.fragment {
                for target in fragment.targets.iter_mut().flatten() {
                    target.write_mask = ColorWrites::COLOR;
                }
            }
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Material definitions
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Binding {
    pub texture: u32,
    pub uv: u32,
    pub u: u32,
    pub v: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Definition {
    pub shader: String,
    pub family: u32,
    pub flags: u32,
    pub bindings: BTreeMap<String, Binding>,
    pub parameters: BTreeMap<String, Vec<String>>,
}

impl Definition {
    pub(crate) fn parse(bytes: &[u8]) -> Option<Self> {
        struct Reader<'a>(&'a [u8]);
        impl<'a> Reader<'a> {
            fn take(&mut self, n: usize) -> Option<&'a [u8]> {
                let v = self.0.get(..n)?;
                self.0 = &self.0[n..];
                Some(v)
            }
            fn u32(&mut self) -> Option<u32> {
                Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
            }
            fn text(&mut self) -> Option<String> {
                let n = self.u32()? as usize;
                String::from_utf8(self.take(n)?.to_vec()).ok()
            }
        }
        let mut r = Reader(bytes);
        r.take(16)?;
        let shader = r.text()?;
        let stored_family = r.u32()?;
        // Older map packages retained the complete bindings but classified
        // non-flowing water as unknown. Upgrade without re-exporting geometry.
        let family = if matches!(
            shader.as_str(),
            "water.default" | "water.alpha" | "water.skatepark"
        ) {
            33
        } else if stored_family == 0 && shader.starts_with("dynamicobject.") {
            // Prop packages exported before the converter knew this family
            // stored 0 with complete bindings; classify them on load.
            DYNAMIC_OBJECT_FAMILY
        } else if stored_family == 0 && shader == "environment.transparent" {
            // Map packages exported before the converter knew this family
            // stored 0 and drew as opaque family 1; classify them on load.
            TRANSPARENT_ENVIRONMENT_FAMILY
        } else if stored_family == 0 && shader == "advertisement.default" {
            ADVERTISEMENT_FAMILY
        } else if stored_family == 0 && shader == VIDEO_SCREEN_SHADER {
            // videoscreen_defaultPS is byte-identical to baseincandescent_defaultPS.
            12
        } else if stored_family == 0 && shader == GODRAY_SHADER {
            GODRAY_FAMILY
        } else if stored_family == 0 && shader == GLARE_SHADER {
            GLARE_FAMILY
        } else if stored_family == 0 && shader == "incandescent.transparent" {
            INCANDESCENT_TRANSPARENT_FAMILY
        } else if stored_family == 0 && shader == "animated.flag" {
            ANIMATED_FLAG_FAMILY
        } else if stored_family == 0 && shader == "trafficlight.one" {
            TRAFFIC_LIGHT_ONE_FAMILY
        } else if stored_family == 0 && shader == "trafficlight.two" {
            TRAFFIC_LIGHT_TWO_FAMILY
        } else {
            stored_family
        };
        let flags = r.u32()?;
        let mut bindings = BTreeMap::new();
        for _ in 0..r.u32()? {
            bindings.insert(
                r.text()?,
                Binding {
                    texture: r.u32()?,
                    uv: r.u32()?,
                    u: r.u32()?,
                    v: r.u32()?,
                },
            );
        }
        let mut parameters = BTreeMap::new();
        for _ in 0..r.u32()? {
            let name = r.text()?;
            let values = (0..r.u32()?)
                .map(|_| r.text())
                .collect::<Option<Vec<_>>>()?;
            // Names/GUIDs do not affect shading or batching.
            if !matches!(name.as_str(), "Name" | "AttribulatorMaterialName") {
                parameters.insert(name, values);
            }
        }
        r.text()?;
        if !r.0.is_empty() {
            return None;
        }
        let family = if skate2_lighting(&parameters) {
            skate2_family(&shader, &bindings).unwrap_or(family)
        } else {
            family
        };
        Some(Self {
            shader,
            family,
            flags,
            bindings,
            parameters,
        })
    }

    fn skate2(&self) -> bool {
        skate2_lighting(&self.parameters) || self.shader == GODRAY_SHADER || self.shader == GLARE_SHADER
    }

    /// A definition-free material: diffuse and lightmap out of the portable
    /// `.skate` fields. Custom maps and Skate 2 era exports land here.
    fn portable() -> Self {
        Self {
            shader: String::new(),
            family: 1,
            flags: 0,
            bindings: BTreeMap::new(),
            parameters: BTreeMap::new(),
        }
    }

    pub(crate) fn scalar(&self, name: &str) -> Option<f32> {
        self.parameters
            .get(name)?
            .first()?
            .parse::<f32>()
            .ok()
            .filter(|v| v.is_finite())
    }

    pub(crate) fn supported(&self, tuning: &MaterialTuning) -> bool {
        (1..=13).contains(&self.family)
            // environmentpark_*PS (skate.Park pieces, research b442): their m_params rows fall back to the retail
            // fog scale when an older install lacks them (Request::new).
            || (50..=52).contains(&self.family)
            || self.family == TRANSPARENT_ENVIRONMENT_FAMILY
            || self.family == GODRAY_FAMILY
            || self.family == GLARE_FAMILY
            || self.family == ADVERTISEMENT_FAMILY
            || self.family == INCANDESCENT_TRANSPARENT_FAMILY
            || self.family == TRAFFIC_LIGHT_ONE_FAMILY
            || self.family == TRAFFIC_LIGHT_TWO_FAMILY
            || match self.family {
                14 | 32 => tuning.rows.get(&self.shader).is_some_and(|r| !r.is_empty()),
                31 => {
                    tuning.pca_available
                        && tuning.rows.get(&self.shader).is_some_and(|r| r.len() == 3)
                }
                30 => tuning.rows.get(&self.shader).is_some_and(|r| r.len() == 4),
                // Both `m_params` rows (c14, c15) come from setup data
                // (`material_dynamicobject` in the attribulator collections).
                DYNAMIC_OBJECT_FAMILY => {
                    tuning.rows.get(&self.shader).is_some_and(|r| r.len() == 2)
                }
                // Without its m_params rows (setup data before the export) the flag
                // stays on the fallback rather than swaying with zero amplitude.
                ANIMATED_FLAG_FAMILY => tuning.rows.get(&self.shader).is_some_and(|r| r.len() == 3),
                33 => {
                    tuning.pca_available
                        && self.bindings.contains_key("normal")
                        && self.bindings.contains_key("normal2")
                        && tuning.rows.get(&self.shader).is_some_and(|r| r.len() == 4)
                }
                _ => false,
            }
    }
}

/// The sun's cascade far bounds (`render-parameters.json` `rendering.cascade_splits`: retail's
/// `rendering/cascade_shadowmap` splits, 1.8 / 7.2 / 28.8 m on the disc). None without them.
pub(crate) fn cascade_bounds(root: &std::path::Path) -> Option<Vec<f32>> {
    cascade_bounds_from_rows(MaterialTuning::load(root).rows.get("rendering.cascade_splits")?)
}

/// The shadow color of a game that fades its baked light toward one (`rendering.blended_shadow`, the first Skate).
pub(crate) fn blended_shadow(root: &std::path::Path) -> Option<Vec3> {
    let [[r, g, b, _]] = MaterialTuning::load(root).rows.get("rendering.blended_shadow")?[..] else { return None };
    Some(Vec3::new(r, g, b))
}

fn cascade_bounds_from_rows(rows: &[[f32; 4]]) -> Option<Vec<f32>> {
    let [row] = rows else { return None };
    let bounds: Vec<f32> = row.iter().copied().take_while(|v| *v > 0.0).collect();
    (!bounds.is_empty() && bounds.iter().all(|v| v.is_finite()) && bounds.windows(2).all(|w| w[0] < w[1])).then_some(bounds)
}

#[derive(Default)]
pub(crate) struct MaterialTuning {
    rows: BTreeMap<String, Vec<[f32; 4]>>,
    pca_available: bool,
}

impl MaterialTuning {
    fn lit_scale(&self) -> Option<f32> {
        self.rows.get("rendering.lit_scale")?.first().map(|row| row[0])
    }

    /// The disc's `m_params` rows of one shader.
    pub(crate) fn shader_rows(&self, shader: &str) -> Option<&[[f32; 4]]> {
        self.rows.get(shader).map(Vec::as_slice)
    }

    pub(crate) fn load(root: &std::path::Path) -> Self {
        let path = root.join("private/render-parameters.json");
        match std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice::<BTreeMap<String, Vec<[f32; 4]>>>(&b).ok())
        {
            Some(rows) if rows.values().flatten().flatten().all(|x| x.is_finite()) => Self {
                rows,
                pca_available: read_pca(root).is_some(),
            },
            _ => {
                warn!(
                    "Retail water/scroll tuning unavailable: {}",
                    path.display()
                );
                Self::default()
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Texture pages
// ---------------------------------------------------------------------------

/// How one channel wants its texture sampled. Mirrors the reference role codes:
/// repeat with mips, clamped without, clamped with.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Usage {
    clamp: bool,
    mips: bool,
}

impl Usage {
    const REPEAT: Self = Self {
        clamp: false,
        mips: true,
    };
    const CLAMP: Self = Self {
        clamp: true,
        mips: false,
    };
    const CLAMP_MIPS: Self = Self {
        clamp: true,
        mips: true,
    };
}

/// Deduplicates textures by content so identical pixels share one layer.
/// Returns a lookup from 1-based source id to canonical 1-based id, with 0
/// meaning "no texture" in both directions.
fn canonical_texture_ids(textures: &[skate_data::skate_map::Texture]) -> Vec<u32> {
    // Hashing every pixel serially took ~250 ms on a full district, so digests
    // are computed in parallel; a digest match still compares the pixels.
    let digests = parallel_map(textures, |texture| *blake3::hash(&texture.rgba).as_bytes());
    let mut seen: HashMap<(u32, u32, u32, [u8; 32]), u32> = HashMap::new();
    let mut ids = vec![0; textures.len() + 1];
    for (index, (texture, digest)) in textures.iter().zip(digests).enumerate() {
        let id = index as u32 + 1;
        let first = *seen
            .entry((texture.width, texture.height, texture.color_space, digest))
            .or_insert(id);
        ids[index + 1] = if textures[first as usize - 1].rgba == texture.rgba { first } else { id };
    }
    ids
}

/// Maps `items` on up to eight scoped threads, preserving input order. Dynamic
/// assignment balances a few large textures against many small ones (the same
/// scheme as the map texture decoder).
fn parallel_map<T: Sync, R: Send>(items: &[T], job: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let workers = std::thread::available_parallelism()
        .map_or(1, |n| n.get().min(8))
        .min(items.len());
    if workers <= 1 {
        return items.iter().map(job).collect();
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let run = || {
        let mut done = Vec::new();
        loop {
            let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let Some(item) = items.get(index) else { break };
            done.push((index, job(item)));
        }
        done
    };
    let mut results: Vec<Option<R>> = items.iter().map(|_| None).collect();
    std::thread::scope(|scope| {
        let jobs: Vec<_> = (1..workers).map(|_| scope.spawn(&run)).collect();
        let mut finished = run();
        for job in jobs {
            finished.extend(job.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)));
        }
        for (index, result) in finished {
            results[index] = Some(result);
        }
    });
    results.into_iter().map(|result| result.expect("every item is claimed once")).collect()
}

/// A page under construction: one texture size, one growing list of layers.
struct Page {
    width: u32,
    height: u32,
    layers: Vec<u32>,
    mips: bool,
    /// RGBA8 pages build their levels from `mips`; BC pages hold the store's disc levels.
    format: TextureFormat,
    levels: u32,
}

impl Page {
    fn new(class: PageClass) -> Self {
        Self { width: class.width, height: class.height, layers: Vec::new(), mips: false, format: class.format, levels: class.levels }
    }

    fn class(&self) -> PageClass {
        PageClass::of(self.width, self.height, self.levels, self.format)
    }
}

/// What textures share one page array on the binding array path: docs/hails-additions/49-lower-end-machines.md#native-pages-step-3
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PageClass {
    pub width: u32,
    pub height: u32,
    pub levels: u32,
    pub format: TextureFormat,
}

impl PageClass {
    /// Only the texture's own shape and storage format decide its class, so a replaced texture joins the class of
    /// its new shape.
    pub(crate) fn of(width: u32, height: u32, levels: u32, format: TextureFormat) -> Self {
        Self { width, height, levels, format }
    }

    /// An RGBA8 page texture with the levels [mip_chain] gives it.
    pub(crate) fn rgba8(width: u32, height: u32) -> Self {
        Self::of(width, height, 32 - width.max(height).leading_zeros(), TextureFormat::Rgba8Unorm)
    }

    fn native(&self) -> bool {
        self.format != RGBA_PAGE
    }

    fn format_rank(&self) -> u8 {
        match self.format {
            TextureFormat::Rgba8Unorm => 0,
            TextureFormat::Bc1RgbaUnorm => 1,
            _ => 2,
        }
    }
}

/// Multi-level entries go BC; a single-level one only when nothing but the lightmap channel binds it.
fn takes_bc(levels: u32, tiled: bool) -> bool {
    levels > 1 || !tiled
}

/// The page textures a map's native store (`native_store`) supplies, by canonical texture id, with the store's bytes
/// read once for this table: docs/hails-additions/49-lower-end-machines.md#native-pages-step-5-engine
pub(crate) struct NativeSet {
    textures: HashMap<u32, crate::native_store::Entry>,
    bytes: Vec<u8>,
    entries: usize,
    /// Single-level entries left RGBA8 because a non-lightmap channel binds them.
    kept_rgba8: usize,
}

impl NativeSet {
    /// Store entries for the page textures `ids` whose `.skate` texture has the same size, minus the team brand ids
    /// (their swaps write RGBA8 layers). World textures replaced by a mod would be left out the same way; no such
    /// override exists yet.
    /// A single-level entry bound to any channel but the lightmap (read at level 0 only) also stays RGBA8, so a tiled
    /// texture keeps today's box mips instead of shimmering. `ids`: (canonical id, used outside the lightmap channel).
    fn for_map(map: &SkateMap, ids: &HashMap<u32, bool>) -> Option<Self> {
        let store = crate::native_store::lookup(&map.name)?;
        let mut textures = HashMap::new();
        let mut kept_rgba8 = 0;
        for (&id, &tiled) in ids {
            let texture = &map.textures[id as usize - 1];
            let asset = texture.name.strip_prefix("0x").and_then(|h| u64::from_str_radix(h, 16).ok());
            if asset.is_some_and(|a| store.rgba8_ids.contains(&a)) {
                continue;
            }
            if let Some(entry) = store.entry(&texture.name).filter(|e| (e.width, e.height) == (texture.width, texture.height)) {
                if takes_bc(entry.levels, tiled) {
                    textures.insert(id, entry);
                } else {
                    kept_rgba8 += 1;
                }
            }
        }
        if textures.is_empty() {
            info!("WORLD_NATIVE_STORE map={} entries={} used=0 kept_rgba8={kept_rgba8}", map.name, store.len());
            return None;
        }
        let mut hits: Vec<&mut crate::native_store::Entry> = textures.values_mut().collect();
        match store.read_blobs(&mut hits) {
            Ok(bytes) => Some(Self { textures, bytes, entries: store.len(), kept_rgba8 }),
            Err(error) => {
                warn!("WORLD_NATIVE_STORE map={}: the store could not be read ({error}); pages stay RGBA8", map.name);
                None
            }
        }
    }

    fn class(&self, id: u32) -> Option<PageClass> {
        self.textures.get(&id).map(|e| PageClass::of(e.width, e.height, e.levels, e.format))
    }

    /// A BC page's layer-major bytes: the members' blobs in layer order, no decode.
    fn page_bytes(&self, layers: &[u32]) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(layers.iter().map(|id| self.textures[id].len as usize).sum());
        for id in layers {
            let entry = &self.textures[id];
            bytes.extend_from_slice(&self.bytes[entry.offset as usize..][..entry.len as usize]);
        }
        bytes
    }
}

/// The classes that get their own arrays.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct ClassPlan {
    /// Most used first.
    pub classes: Vec<PageClass>,
    /// Arrays they take; a class past the layer limit takes several.
    pub arrays: usize,
    /// Classes left without a slot, and their textures, resampled into the nearest class by area.
    pub overflow_classes: usize,
    pub resampled: usize,
}

/// `demand`: (class, channel uses, distinct textures). Most used first, each class takes
/// `ceil(textures / layers)` arrays while the `slots` last; a class that does not fit is resampled.
pub(crate) fn plan_classes(demand: &[(PageClass, usize, usize)], slots: usize, layers: usize) -> ClassPlan {
    let mut order: Vec<_> = demand.iter().filter(|(_, _, textures)| *textures > 0).collect();
    order.sort_unstable_by_key(|(class, uses, _)| (std::cmp::Reverse(*uses), class.width, class.height, class.levels, class.format_rank()));
    let mut plan = ClassPlan::default();
    for &&(class, _, textures) in &order {
        let arrays = textures.div_ceil(layers.max(1));
        if plan.arrays + arrays <= slots {
            plan.arrays += arrays;
            plan.classes.push(class);
        } else {
            plan.overflow_classes += 1;
            plan.resampled += textures;
        }
    }
    plan
}

/// The pages a slab may open: fixed = one page per size, sealed when one is full; array = a full page opens another
/// of its size while slots are left.
#[derive(Clone)]
struct SlabLayout {
    classes: Vec<PageClass>,
    layers: usize,
    slots: usize,
    split: bool,
    /// Array path with a native store: the textures that go to BC classes.
    native: Option<std::sync::Arc<NativeSet>>,
}

/// Box-filters decoded UNORM faces down to 1x1. The same chain the native
/// renderer used, and what keeps repeating world maps from aliasing at distance.
pub(crate) fn mip_chain(rgba: &[u8], width: u32, height: u32, layers: u32) -> (Vec<u8>, u32) {
    let count = 32 - width.max(height).leading_zeros();
    let mut bytes = Vec::with_capacity(rgba.len() * 4 / 3 + 64);
    for face in rgba
        .chunks_exact((width * height * 4) as usize)
        .take(layers as usize)
    {
        let mut level = face.to_vec();
        let (mut w, mut h) = (width as usize, height as usize);
        bytes.extend_from_slice(&level);
        while w > 1 || h > 1 {
            let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
            let next = halve(&level, w, h, nw, nh);
            bytes.extend_from_slice(&next);
            level = next;
            w = nw;
            h = nh;
        }
    }
    (bytes, count)
}

/// One 2x2 box-filter step. Even sizes take a row-pair fast path with no edge
/// clamping; it produces the same bytes as the general loop.
fn halve(level: &[u8], w: usize, h: usize, nw: usize, nh: usize) -> Vec<u8> {
    let mut next = vec![0; nw * nh * 4];
    if w % 2 == 0 && h % 2 == 0 {
        for (y, out) in next.chunks_exact_mut(nw * 4).enumerate() {
            let top = &level[2 * y * w * 4..][..w * 4];
            let bottom = &level[(2 * y + 1) * w * 4..][..w * 4];
            for ((pixel, a), b) in out.chunks_exact_mut(4).zip(top.chunks_exact(8)).zip(bottom.chunks_exact(8)) {
                for c in 0..4 {
                    let sum = a[c] as u32 + a[c + 4] as u32 + b[c] as u32 + b[c + 4] as u32;
                    pixel[c] = ((sum + 2) / 4) as u8;
                }
            }
        }
        return next;
    }
    for y in 0..nh {
        for x in 0..nw {
            for c in 0..4 {
                let mut sum = 0u32;
                for dy in 0..2 {
                    for dx in 0..2 {
                        sum += level[((y * 2 + dy).min(h - 1) * w + (x * 2 + dx).min(w - 1)) * 4 + c] as u32;
                    }
                }
                next[(y * nw + x) * 4 + c] = ((sum + 2) / 4) as u8;
            }
        }
    }
    next
}

/// Area-average resample, used only for textures whose size did not earn a page.
pub(crate) fn resample(rgba: &[u8], width: u32, height: u32, target_w: u32, target_h: u32) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let (tw, th) = (target_w as usize, target_h as usize);
    let mut out = vec![0u8; tw * th * 4];
    for y in 0..th {
        let (y0, y1) = (y * h / th, (((y + 1) * h + th - 1) / th).min(h).max(y * h / th + 1));
        for x in 0..tw {
            let (x0, x1) = (x * w / tw, (((x + 1) * w + tw - 1) / tw).min(w).max(x * w / tw + 1));
            for c in 0..4 {
                let mut sum = 0u32;
                let mut n = 0u32;
                for sy in y0..y1 {
                    for sx in x0..x1 {
                        sum += rgba[(sy * w + sx) * 4 + c] as u32;
                        n += 1;
                    }
                }
                out[(y * tw + x) * 4 + c] = (sum / n.max(1)) as u8;
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Material table
// ---------------------------------------------------------------------------

/// What the scene builder needs to know about one source material.
#[derive(Clone, Copy)]
pub(crate) struct MaterialEntry {
    /// Slab owning this material's textures.
    pub slab: u16,
    pub class: RenderClass,
    /// Index into the slab's `params`/`slots` arrays, i.e. the value written into
    /// the per-vertex material attribute.
    index: u32,
}

pub(crate) struct MaterialTable {
    /// One slot per source material index; `None` where the material has no
    /// renderable geometry contribution.
    entries: Vec<Option<MaterialEntry>>,
    materials: HashMap<(u16, RenderClass), Handle<WorldMaterial>>,
    /// The untinted materials, to derive tinted ones from ([MaterialTable::tinted]).
    values: HashMap<(u16, RenderClass), WorldMaterial>,
    tinted: HashMap<(u16, RenderClass, [u32; 13]), Handle<WorldMaterial>>,
    slabs: u16,
    /// Source indices of the `incandescent.videoscreen` materials.
    pub(crate) screens: Vec<usize>,
    /// Where each retail texture (by its asset id, the map's `0x...` texture name) sits in the pages, for the team
    /// brand swaps (team_brand.rs).
    pub(crate) texture_layers: HashMap<u64, Vec<TextureLayer>>,
    /// Page image bytes (all levels) and non-empty page arrays over every slab, for the `WORLD_PAGES` line.
    page_bytes: u64,
    page_arrays: usize,
    /// The BC part of those, and the distinct textures placed in BC pages.
    bc_bytes: u64,
    bc_arrays: usize,
    bc_textures: usize,
}

/// One placement of a texture in a page: the page image, its layer and the page's shape.
#[derive(Clone, Debug)]
pub(crate) struct TextureLayer {
    pub page: Handle<Image>,
    pub layer: u32,
    pub layers: u32,
    pub width: u32,
    pub height: u32,
    pub mips: bool,
}

impl MaterialTable {
    pub(crate) fn entry(&self, source: usize) -> Option<MaterialEntry> {
        *self.entries.get(source)?
    }

    /// The per-vertex material attribute value. Unrenderable materials never
    /// reach a merged mesh, so zero is only a defensive default.
    pub(crate) fn slab_index(&self, source: usize) -> u32 {
        self.entry(source).map_or(0, |entry| entry.index)
    }

    pub(crate) fn material(&self, slab: u16, class: RenderClass) -> Handle<WorldMaterial> {
        self.materials
            .get(&(slab, class))
            .cloned()
            .unwrap_or_default()
    }

    /// [MaterialTable::material] with a skate.Park piece's draw inputs (its tint, its world's shadow colors): one
    /// material per distinct (slab, class, inputs), sharing the plain one's buffers and pages.
    pub(crate) fn tinted(&mut self, slab: u16, class: RenderClass, draw: ParkDraw, sink: &mut impl AssetSink<WorldMaterial>) -> Handle<WorldMaterial> {
        if draw == ParkDraw::default() {
            return self.material(slab, class);
        }
        let bits = |v: Vec4| v.truncate().to_array().map(f32::to_bits);
        let [a, b, c] = [bits(draw.tint), bits(draw.dynamic_shadow), bits(draw.exponential_shadow)];
        let l = draw.lightmap_bounds.to_array().map(f32::to_bits);
        let key = (slab, class, [a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2], l[0], l[1], l[2], l[3]]);
        if let Some(handle) = self.tinted.get(&key) {
            return handle.clone();
        }
        let Some(mut material) = self.values.get(&(slab, class)).cloned() else { return self.material(slab, class) };
        material.shared.park = draw;
        let handle = sink.add(material);
        self.tinted.insert(key, handle.clone());
        handle
    }

    pub(crate) fn slab_count(&self) -> usize {
        usize::from(self.slabs)
    }

    pub(crate) fn build(
        map: &SkateMap,
        tuning: &MaterialTuning,
        sky: &crate::retail_sky::SkyEnvironment,
        materials: &mut impl AssetSink<WorldMaterial>,
        images: &mut impl AssetSink<Image>,
        buffers: &mut impl AssetSink<ShaderStorageBuffer>,
    ) -> Self {
        let _span = info_span!("build_material_table").entered();
        let canonical = canonical_texture_ids(&map.textures);

        // Pass 1: decode every material into a definition plus the channel
        // texture ids it wants, so page sizing can see the whole demand.
        let mut requests: Vec<Option<Request>> = Vec::with_capacity(map.materials.len());
        let mut unsupported = 0usize;
        let mut unsupported_shaders = std::collections::BTreeMap::<String, usize>::new();
        let mut families = std::collections::BTreeMap::<u32, usize>::new();
        let mut water = Vec::with_capacity(map.materials.len());
        let mut flowing = Vec::with_capacity(map.materials.len());
        let mut screens = Vec::new();
        for (index, material) in map.materials.iter().enumerate() {
            let definition = material
                .retail_definition
                .as_deref()
                .and_then(Definition::parse);
            let mut definition = definition.unwrap_or_else(Definition::portable);
            if !definition.supported(tuning) {
                // A hole is worse than approximate shading, and there is no
                // second world material path to fall back to (RFC 1 D8), so an
                // unsupported family renders as plain diffuse plus lightmap.
                unsupported += 1;
                *unsupported_shaders
                    .entry(format!("{} (family {})", definition.shader, definition.family))
                    .or_default() += 1;
                definition.family = 1;
            }
            *families.entry(definition.family).or_default() += 1;
            water.push(definition.family == 33);
            flowing.push(definition.family == 30);
            if definition.shader == VIDEO_SCREEN_SHADER {
                screens.push(index);
            }
            requests.push(Some(Request::new(
                material,
                &definition,
                tuning,
                sky,
                &canonical,
                map,
            )));
        }
        // decal.y: area of the water body, for the water look's body calming
        // (water_bodies.rs; unused by the retail program). Flowing water (family 30) is grouped on its own,
        // so the large bodies keep their areas, for the fountain basins' calming.
        let areas = crate::water_bodies::body_areas(&map.geometry.vertices, &map.geometry.indices, &water);
        let flowing_areas = crate::water_bodies::body_areas(&map.geometry.vertices, &map.geometry.indices, &flowing);
        for ((request, area), flowing_area) in requests.iter_mut().zip(&areas).zip(&flowing_areas) {
            let area = area.max(*flowing_area);
            if let Some(request) = request
                && area > 0.
            {
                request.params.decal.y = area;
            }
        }
        // One line per water material: where each body is, for water look reports (fountains vs the canal).
        let mut bounds = BTreeMap::<usize, (Vec3, Vec3)>::new();
        for v in &map.geometry.vertices {
            let Some(m) = (v.material as usize).checked_sub(1) else { continue };
            if water.get(m) == Some(&true) || flowing.get(m) == Some(&true) {
                let p = Vec3::from_array(v.position);
                let b = bounds.entry(m).or_insert((p, p));
                *b = (b.0.min(p), b.1.max(p));
            }
        }
        for (m, (lo, hi)) in &bounds {
            info!(
                "WATER_BODY material={m} name={} family={} area={:.0} min=[{:.1}, {:.1}, {:.1}] max=[{:.1}, {:.1}, {:.1}]",
                map.materials[*m].name,
                if water[*m] { 33 } else { 30 },
                areas[*m].max(flowing_areas[*m]),
                lo.x, lo.y, lo.z, hi.x, hi.y, hi.z
            );
        }
        // One line per table (logs must diagnose props / car shadows: which shader family each
        // material ended up in, e.g. 15 = dynamicobject (D9), 1 = the plain fallback).
        info!(
            "RETAIL_MATERIAL_FAMILIES materials={} families={families:?} unsupported={unsupported} dynamic_object_rows={}",
            map.materials.len(),
            tuning.rows.get("dynamicobject.default").map_or(0, |r| r.len())
        );
        if unsupported > 0 {
            warn!(
                "{unsupported} of {} world materials use an unsupported shader family and render as family 1: {unsupported_shaders:?}",
                map.materials.len()
            );
        }

        // Pass 2: choose page sizes from the actual demand, most-used first.
        let page_ids = || requests.iter().flatten().flat_map(|r| r.channels.iter().flatten()).filter(|c| !c.cube).map(|c| c.id);
        let array_layers = crate::page_path::array_layers();
        let native = array_layers
            .and_then(|_| {
                let mut uses: HashMap<u32, bool> = HashMap::new();
                for request in requests.iter().flatten() {
                    for (index, channel) in request.channels.iter().enumerate() {
                        if let Some(channel) = channel.filter(|c| !c.cube) {
                            *uses.entry(channel.id).or_default() |= index != LIGHTMAP_CHANNEL;
                        }
                    }
                }
                NativeSet::for_map(map, &uses)
            })
            .map(std::sync::Arc::new);
        if array_layers.is_none() && crate::native_store::lookup(&map.name).is_some() {
            info!("WORLD_NATIVE_STORE map={} unused: eight fixed bindings", map.name);
        }
        let class_of = |id: u32| {
            let texture = &map.textures[id as usize - 1];
            native.as_ref().and_then(|n| n.class(id)).unwrap_or_else(|| PageClass::rgba8(texture.width, texture.height))
        };
        let mut demand: HashMap<PageClass, usize> = HashMap::new();
        let mut distinct: HashMap<PageClass, std::collections::HashSet<u32>> = HashMap::new();
        for id in page_ids() {
            let class = class_of(id);
            *demand.entry(class).or_default() += 1;
            distinct.entry(class).or_default().insert(id);
        }
        let layout = if let Some(limit) = array_layers {
            let layers = (limit as usize).clamp(1, MAX_PAGE_LAYERS);
            let classes: Vec<(PageClass, usize, usize)> = demand
                .iter()
                .map(|(&class, &uses)| (class, uses, distinct[&class].len()))
                .collect();
            let plan = plan_classes(&classes, PAGE_SLOTS as usize, layers);
            info!(
                "WORLD_PAGE_CLASSES path=array classes={} of {} arrays={} slots={PAGE_SLOTS} layer_limit={layers} resampled={} overflow_classes={} bc_classes={}",
                plan.classes.len(),
                classes.len(),
                plan.arrays,
                plan.resampled,
                plan.overflow_classes,
                plan.classes.iter().filter(|c| c.native()).count()
            );
            if plan.resampled > 0 {
                warn!(
                    "{} world textures in {} classes past the {PAGE_SLOTS} page slots were rescaled to the nearest page",
                    plan.resampled, plan.overflow_classes
                );
            }
            SlabLayout { classes: plan.classes, layers, slots: PAGE_SLOTS as usize, split: true, native: native.clone() }
        } else {
            // No store on this path: every class is RGBA8, one per size.
            let mut sizes: Vec<((u32, u32), usize)> = demand.into_iter().map(|(c, n)| ((c.width, c.height), n)).collect();
            sizes.sort_unstable_by_key(|&(size, count)| (std::cmp::Reverse(count), size));
            let page_sizes: Vec<(u32, u32)> = sizes
                .iter()
                .take(PAGE_CLASSES)
                .map(|&(size, _)| size)
                .collect();
            let rescaled: usize = sizes.iter().skip(PAGE_CLASSES).map(|&(_, n)| n).sum();
            if rescaled > 0 {
                warn!(
                    "{rescaled} world textures fall outside the {PAGE_CLASSES} most common sizes and were rescaled to the nearest page"
                );
            }
            info!(
                "WORLD_PAGE_CLASSES path=fixed classes={} of {} resampled={}",
                page_sizes.len(),
                sizes.len(),
                sizes.iter().skip(PAGE_CLASSES).map(|&((w, h), _)| distinct[&PageClass::rgba8(w, h)].len()).sum::<usize>()
            );
            let classes = page_sizes.into_iter().map(|(w, h)| PageClass::rgba8(w, h)).collect();
            SlabLayout { classes, layers: MAX_PAGE_LAYERS, slots: PAGE_CLASSES, split: false, native: None }
        };

        // After page sizing, so the donor's extra demand leaves the retail page layout as it was.
        bind_fountain_donor(&mut requests);

        // Pass 3: pack materials into slabs, sealing a slab when a page fills.
        let mut table = Self {
            entries: vec![None; map.materials.len()],
            materials: HashMap::new(),
            values: HashMap::new(),
            tinted: HashMap::new(),
            slabs: 0,
            screens,
            texture_layers: HashMap::new(),
            page_bytes: 0,
            page_arrays: 0,
            bc_bytes: 0,
            bc_arrays: 0,
            bc_textures: 0,
        };
        let mut slab = Slab::new(&layout);
        for (source, request) in requests.iter().enumerate() {
            let Some(request) = request else { continue };
            if !slab.fits(request, &map.textures) {
                table.seal(slab, map, materials, images, buffers);
                slab = Slab::new(&layout);
            }
            // `seal` is what increments the count, so the slab being filled is
            // always the next index.
            let entry = slab.insert(request, &map.textures, table.slabs);
            table.entries[source] = Some(entry);
        }
        table.seal(slab, map, materials, images, buffers);
        let mib = |bytes: u64| bytes as f64 / (1024. * 1024.);
        info!(
            "WORLD_PAGES slabs={} arrays={} page_mib={:.1} bc_arrays={} bc_mib={:.1}",
            table.slabs,
            table.page_arrays,
            mib(table.page_bytes),
            table.bc_arrays,
            mib(table.bc_bytes)
        );
        if let Some(native) = &native {
            info!(
                "WORLD_NATIVE_STORE map={} entries={} used={} kept_rgba8={} bc_classes={} bc_mib={:.1} rgba8_mib={:.1}",
                map.name,
                native.entries,
                table.bc_textures,
                native.kept_rgba8,
                layout.classes.iter().filter(|c| c.native()).count(),
                mib(table.bc_bytes),
                mib(table.page_bytes - table.bc_bytes)
            );
        }
        table
    }

    fn seal(
        &mut self,
        slab: Slab,
        map: &SkateMap,
        materials: &mut impl AssetSink<WorldMaterial>,
        images: &mut impl AssetSink<Image>,
        buffers: &mut impl AssetSink<ShaderStorageBuffer>,
    ) {
        if slab.params.is_empty() {
            return;
        }
        let index = self.slabs;
        self.slabs += 1;

        let mut params_bytes = Vec::with_capacity(slab.params.len() * WorldParams::SIZE);
        for params in &slab.params {
            params.encode(&mut params_bytes);
        }
        let mut slots_bytes = Vec::with_capacity(slab.slots.len() * MaterialSlots::SIZE);
        for slots in &slab.slots {
            slots.encode(&mut slots_bytes);
        }
        // `From<T>` goes through `encase`, which will not take a pre-encoded byte
        // blob, so the buffers are constructed from raw bytes instead.
        let params = buffers.add(ShaderStorageBuffer::new(
            &params_bytes,
            RenderAssetUsages::RENDER_WORLD,
        ));
        let slots = buffers.add(ShaderStorageBuffer::new(
            &slots_bytes,
            RenderAssetUsages::RENDER_WORLD,
        ));

        let count = if slab.layout.split { slab.pages.len().max(1) } else { PAGE_CLASSES };
        let pages: std::sync::Arc<[Handle<Image>]> = (0..count)
            .map(|class| {
                let (handle, bytes) = slab.upload_page(class, map, images);
                self.page_bytes += bytes;
                if slab.pages.get(class).is_some_and(|p| p.format != RGBA_PAGE && !p.layers.is_empty()) {
                    self.bc_bytes += bytes;
                    self.bc_arrays += 1;
                    self.bc_textures += slab.pages[class].layers.len();
                }
                handle
            })
            .collect();
        self.page_arrays += slab.pages.iter().filter(|p| !p.layers.is_empty()).count();
        for (&id, &(class, layer)) in &slab.placed {
            let Some(asset) = map.textures.get(id as usize - 1)
                .and_then(|t| u64::from_str_radix(t.name.strip_prefix("0x")?, 16).ok()) else { continue };
            let page = &slab.pages[class];
            self.texture_layers.entry(asset).or_default().push(TextureLayer { page: pages[class].clone(),
                layer: layer as u32, layers: page.layers.len() as u32, width: page.width, height: page.height, mips: page.mips });
        }
        let cubes = slab.upload_cubes(map, images);
        for class in RenderClass::ALL {
            let value = WorldMaterial::with_pages(params.clone(), slots.clone(), &pages, cubes.clone(), class);
            self.values.insert((index, class), value.clone());
            self.materials.insert((index, class), materials.add(value));
        }
    }
}

/// [Request::channels] index of the lightmap, which the shaders read at level 0 only.
const LIGHTMAP_CHANNEL: usize = 1;

/// One material's decoded shading inputs, before page assignment.
struct Request {
    params: WorldParams,
    class: RenderClass,
    /// diffuse, lightmap, normal, detail, macro, decal, specular, environment
    channels: [Option<Channel>; 9],
}

#[derive(Clone, Copy)]
struct Channel {
    /// Canonical 1-based texture id.
    id: u32,
    usage: Usage,
    cube: bool,
}

const GODRAY_SHADER: &str = "godray.spotlight";
/// Skate 2's lamp glare: sprites that face the camera, added to the picture.
const GLARE_SHADER: &str = "glare.default";
const GLARE_FAMILY: u32 = 23;

/// Only Skate 2 packages bind a brightness page (`layerpage_`) with a color page (`chromo_`).
fn skate2_lighting(parameters: &BTreeMap<String, Vec<String>>) -> bool {
    let first = |name: &str| parameters.get(name).and_then(|v| v.first()).map_or("", String::as_str);
    first("lightmap").starts_with("layerpage_") && first("chromaticity").starts_with("chromo_")
}

/// The family of a Skate 2 shader that differs from Skate 3's: docs/hails-additions/65-other-skate-games.md#skate-2-world-shading
fn skate2_family(shader: &str, bindings: &BTreeMap<String, Binding>) -> Option<u32> {
    let bound = |role| bindings.contains_key(role);
    Some(match shader {
        "incandescent.backlit" | "incandescent.backlitzbias" | "incandescent.incandescentzbias" | VIDEO_SCREEN_SHADER => 12,
        "environment.transparent" | "decal.default" => 1,
        "terrain.default" if bound("diffuse2") && bound("specular2") => 1,
        "terrain.decal" if bound("diffuse2") => 3,
        "building.default" if bound("diffuse2") => 1,
        _ => return None,
    })
}

/// The `mode.y` variant bits of a Skate 2 material, 0 for any other game's.
fn skate2_flags(definition: &Definition) -> u32 {
    if !definition.skate2() {
        return 0;
    }
    SKATE2_FLAG
        | match (definition.family, definition.shader.as_str()) {
            (1, "environment.transparent") => SKATE2_TRANSPARENT,
            (1, "decal.default") => SKATE2_DECAL_ZBIAS,
            (12, "incandescent.backlitzbias") => SKATE2_BACKLIT_ZBIAS,
            (1, "terrain.default") | (3, "terrain.decal") => SKATE2_TERRAIN,
            (1, "building.default") => SKATE2_BUILDING,
            _ => 0,
        }
}

/// `family` of a Skate 2 material: its class's `m_params` in Skate 2's settings.
fn skate2_params(flags: u32, family: u32, shader: &str) -> Vec4 {
    match (family, shader) {
        // x: lightmap share, y: brightness.
        (12, "incandescent.backlit" | "incandescent.backlitzbias" | "incandescent.backlituvscroll") => Vec4::new(0.75, 1., 0., 0.),
        (12, VIDEO_SCREEN_SHADER) => Vec4::new(0., 1., 0., 0.),
        (12, _) => Vec4::new(0., 10., 0., 0.),
        // The slope blend's powers and offsets.
        _ if flags & SKATE2_TERRAIN != 0 => Vec4::new(8., 0.04, 8., -0.1),
        // Trees: light scale and floor, tint; w: the proxy multiplier.
        _ => Vec4::new(0.6547124, 0.2, 1., 0.4),
    }
}

/// Retail `m_params.y` of the VLT `material_advertisement` row: the billboards'
/// multiplier (advertisement_defaultPS slot 34). Used when the install's
/// `render-parameters.json` predates the advertisement export.
const ADVERTISEMENT_M_PARAMS_Y: f32 = 0.35;

/// `m_params.y`, the lit-color multiplier (`surface.w`): 1.0 for environment, others from setup data.
fn material_multiplier(family: u32, tuning: &MaterialTuning, shader: &str) -> f32 {
    let fallback = match family {
        ADVERTISEMENT_FAMILY => ADVERTISEMENT_M_PARAMS_Y,
        12 | INCANDESCENT_TRANSPARENT_FAMILY => 1.,
        // The first Skate lights every surface by one scale of its own (squared, as the light is).
        _ => return tuning.lit_scale().unwrap_or(1.),
    };
    tuning
        .rows
        .get(shader)
        .and_then(|rows| rows.first())
        .map(|row| row[1])
        .filter(|y| y.is_finite())
        .unwrap_or(fallback)
}

/// Pipeline class and alpha cutoff (`mode.z`) of one material. The retail
/// fence technique blends, alpha-tests and writes depth whatever the material's
/// own alpha mode says. A cutoff of -1 is one no alpha can fall under.
fn class_and_cutoff(blended: bool, cutout: bool, two_sided: bool, family: u32) -> (RenderClass, f32) {
    if family == TRANSPARENT_ENVIRONMENT_FAMILY {
        return (RenderClass::BlendedDepthWrite, TRANSPARENT_ALPHA_REF);
    }
    if family == GODRAY_FAMILY {
        return (RenderClass::Additive, -1.);
    }
    if family == GLARE_FAMILY {
        return (RenderClass::Additive, 1. / 255.);
    }
    if family == INCANDESCENT_TRANSPARENT_FAMILY {
        return (RenderClass::BlendedDepthWriteRgba, -1.);
    }
    // Traffic light techniques: opaque blend state 26 with rasterizer state 0,
    // which does not cull (cull word 4 against the world's 5).
    if family == TRAFFIC_LIGHT_ONE_FAMILY || family == TRAFFIC_LIGHT_TWO_FAMILY {
        return (RenderClass::OpaqueTwoSided, -1.);
    }
    // vertexanimate: blend state 1 (alpha test, the world reference) and the
    // non-culling rasterizer state 0.
    if family == ANIMATED_FLAG_FAMILY {
        return (RenderClass::CutoutTwoSided, ALPHA_REF);
    }
    (RenderClass::new(blended, cutout, two_sided), if cutout { ALPHA_REF } else { -1. })
}

impl Request {
    fn new(
        material: &skate_data::skate_map::Material,
        definition: &Definition,
        tuning: &MaterialTuning,
        sky: &crate::retail_sky::SkyEnvironment,
        canonical: &[u32],
        map: &SkateMap,
    ) -> Self {
        let lookup = |id: u32, cube: bool| -> Option<u32> {
            let id = *canonical.get(id as usize)?;
            if id == 0 {
                return None;
            }
            let texture = &map.textures[id as usize - 1];
            // Older .skate exports contain only face zero. Never treat those as
            // a cube: six stacked faces is the only valid encoding.
            if cube && texture.height != texture.width * 6 {
                return None;
            }
            Some(id)
        };
        let fetch = |role: &str, fallback: u32, force_clamp: bool| -> Option<Channel> {
            let binding = definition.bindings.get(role);
            let id = lookup(binding.map_or(fallback, |b| b.texture), false)?;
            let clamped = force_clamp || binding.is_some_and(|b| b.u == 1 && b.v == 1);
            let usage = match (clamped, role) {
                (false, _) => Usage::REPEAT,
                (true, "decal") => Usage::CLAMP_MIPS,
                (true, _) => Usage::CLAMP,
            };
            Some(Channel {
                id,
                usage,
                cube: false,
            })
        };
        let diffuse = fetch("diffuse", material.textures[0], false);
        let lightmap = fetch("lightmap", material.textures[1], true);
        let normal = fetch("normal", material.textures[2], false);
        let skate2 = skate2_flags(definition);
        let terrain = skate2 & SKATE2_TERRAIN != 0;
        let detail = fetch(
            if matches!(definition.family, 31 | 33) || terrain {
                "normal2"
            } else {
                "detail"
            },
            0,
            false,
        );
        let macro_map = fetch("macrooverlay", 0, false);
        let decal = fetch(if terrain && definition.family == 1 { "specular2" } else { "decal" }, 0, definition.family == 3);
        let building = skate2 & SKATE2_BUILDING != 0;
        let diffuse2 = if terrain || building { fetch("diffuse2", 0, false) } else { None };
        let specular = fetch("specular", 0, false);
        let environment = definition
            .bindings
            .get("environment")
            .and_then(|b| lookup(b.texture, true))
            .map(|id| Channel {
                id,
                usage: Usage::CLAMP_MIPS,
                cube: true,
            });

        let macro_scale = definition.scalar("macroOverlayUVScale").unwrap_or(0.);
        let macro_opacity = definition.scalar("macroOverlayOpacity").unwrap_or(0.);
        let detail_scale = if terrain {
            definition.scalar("diffuse2UVScale").unwrap_or(1.)
        } else {
            definition.scalar("detailNormalUVScale").unwrap_or(0.)
        };
        let lit_scale = tuning.lit_scale();
        let flags = if lit_scale.is_some() { PLAIN_LIGHT } else { 0 }
            | u32::from(normal.is_some())
            | (u32::from(detail.is_some() && detail_scale > 0. && !terrain) << 1)
            | (u32::from(
                macro_map.is_some()
                    && macro_scale > 0.
                    && (macro_opacity > 0. || definition.family == 31),
            ) << 2)
            | (u32::from(decal.is_some()) << 3)
            | (u32::from(specular.is_some()) << 4)
            | (u32::from(lightmap.is_some()) << 5)
            | (u32::from(environment.is_some()) << 6)
            | (u32::from(detail.is_some()) << 7)
            | if definition.shader == VIDEO_SCREEN_SHADER { VIDEO_SCREEN_FLAG } else { 0 }
            | skate2;

        let blended = material.alpha_mode == 2
            || definition.family == 32
            || (matches!(definition.family, 30 | 33) && definition.shader.ends_with("alpha"));
        // The same condition sets `mode.z` below. A material without it has a
        // cutoff of -1, which no sampled alpha can fall under, so its class must
        // not compile the `discard`.
        let cutout = material.alpha_mode == 1;
        let (class, cutoff) =
            class_and_cutoff(blended, cutout, definition.flags & 4 != 0, definition.family);
        let (class, cutoff) = if skate2 & SKATE2_TRANSPARENT != 0 {
            (RenderClass::BlendedDepthWrite, TRANSPARENT_ALPHA_REF)
        } else if skate2 & (SKATE2_DECAL_ZBIAS | SKATE2_BACKLIT_ZBIAS) != 0 {
            (RenderClass::BlendedOverlay, TRANSPARENT_ALPHA_REF)
        } else if building {
            // Its alpha is glass, not a cutout.
            (RenderClass::Opaque, -1.)
        } else if definition.shader == "incandescent.incandescentzbias" && skate2 != 0 {
            (RenderClass::BlendedOverlay, -1.)
        } else {
            (class, cutoff)
        };

        // The shader's authored `m_params` rows from setup data. For
        // `dynamicobject.*` that is c14 (x unused by the pixel shader, y the
        // material multiplier) and c15 (ambient rgb, w the counter-light weight).
        let mut water = [Vec4::ZERO; 4];
        if let Some(rows) = tuning.rows.get(&definition.shader) {
            for (to, from) in water.iter_mut().zip(rows) {
                *to = Vec4::from_array(*from);
            }
        }
        if matches!(definition.family, 50..=52) && !tuning.rows.contains_key(&definition.shader) {
            // An install from before the environmentpark rows (render_parameters.py): the retail rows'
            // m_params[0].y fog scale 1 (research b443: diffuse / decal / alphatest all 1), nothing else.
            water[0] = Vec4::new(0., 1., 0., 0.);
        }
        if definition.family == 14 {
            water[1] = Vec4::new(
                definition.scalar("uAnimationSpeed").unwrap_or(0.),
                definition.scalar("vAnimationSpeed").unwrap_or(0.),
                0.,
                0.,
            );
        }

        Self {
            params: WorldParams {
                mode: Vec4::new(
                    definition.family as f32,
                    flags as f32,
                    cutoff,
                    2.5,
                ),
                foliage_debug: Vec4::ZERO,
                surface: Vec4::new(
                    macro_scale,
                    macro_opacity,
                    detail_scale,
                    if skate2 != 0 { 1. } else { material_multiplier(definition.family, tuning, &definition.shader) },
                ),
                family: if definition.family == GLARE_FAMILY {
                    Vec4::new(definition.scalar("glareScale").unwrap_or(1.), 0., 0., 0.)
                } else if building {
                    // Floors per texture and their height, m; the other shading reads neither.
                    let first = |name| definition.scalar(name).unwrap_or(1.);
                    skate2_params(skate2, definition.family, &definition.shader).with_x(first("floorCount")).with_y(first("floorHeightMeters"))
                } else if skate2 != 0 {
                    skate2_params(skate2, definition.family, &definition.shader)
                } else {
                    Vec4::new(0.3435, 0.02, lit_scale.unwrap_or(1.), 0.45)
                },
                // Authored by the map's sky package; the defaults evaluate to no
                // fog at all, so a map without one is unchanged.
                fog_ramp: sky.fog_ramp,
                fog_color: sky.fog_color,
                shadow_color: Vec4::ZERO,
                sun_direction: sky.sun_direction,
                // Retail decalenvironment_defaultPS (shaders_final.big) blends the decal at its own
                // texel alpha, mix(d, art^2, art.a), with no material constant; the live strength
                // for mods is frame_state.clock.w (`DecalSettings`).
                decal: Vec4::new(1., 0., 0., 0.),
                water,
                fountain: [Vec4::ZERO; 4],
            },
            class,
            channels: [
                diffuse,
                lightmap,
                normal,
                detail,
                macro_map,
                decal,
                specular,
                environment,
                diffuse2,
            ],
        }
    }
}

/// Better Water fountains (not retail): bind the largest family 33 body's maps to family 30: docs/hails-additions/35-world-shading-parity.md#fountain-donor-binding
fn bind_fountain_donor(requests: &mut [Option<Request>]) {
    let donor = requests
        .iter()
        .flatten()
        .filter(|r| r.params.mode.x == 33. && r.channels[2].is_some() && r.channels[3].is_some())
        .max_by(|a, b| a.params.decal.y.total_cmp(&b.params.decal.y))
        .map(|r| (r.channels, r.params.water));
    let Some((channels, rows)) = donor else { return };
    let repeat = |channel: Option<Channel>| channel.map(|c| Channel { usage: Usage::REPEAT, ..c });
    for request in requests.iter_mut().flatten().filter(|r| r.params.mode.x == 30.) {
        if request.channels[3..6].iter().any(Option::is_some) {
            continue;
        }
        request.channels[3] = repeat(channels[3]);
        request.channels[4] = repeat(channels[2]);
        request.channels[5] = repeat(channels[0]);
        request.params.fountain = rows;
    }
}

/// Accumulates one slab: its pages, its cube array and its GPU arrays.
struct Slab {
    layout: SlabLayout,
    pages: Vec<Page>,
    /// Canonical texture id to (class, layer) within this slab.
    placed: HashMap<u32, (usize, usize)>,
    cubes: Vec<u32>,
    cube_layer: HashMap<u32, usize>,
    params: Vec<WorldParams>,
    slots: Vec<MaterialSlots>,
}

impl Slab {
    fn new(layout: &SlabLayout) -> Self {
        Self {
            layout: layout.clone(),
            pages: layout.classes.iter().map(|&class| Page::new(class)).collect(),
            placed: HashMap::new(),
            cubes: Vec::new(),
            cube_layer: HashMap::new(),
            params: Vec::new(),
            slots: Vec::new(),
        }
    }

    /// The page class a texture goes to: its native BC class when planned, else the RGBA8 class of its size, else the
    /// closest RGBA8 class by area so a rescale changes resolution as little as possible.
    fn class_for(&self, id: u32, texture: &skate_data::skate_map::Texture) -> Option<PageClass> {
        let classes = &self.layout.classes;
        if let Some(class) = self.layout.native.as_ref().and_then(|n| n.class(id)).filter(|c| classes.contains(c)) {
            return Some(class);
        }
        let exact = PageClass::rgba8(texture.width, texture.height);
        if classes.contains(&exact) {
            return Some(exact);
        }
        let area = u64::from(texture.width) * u64::from(texture.height);
        classes.iter().filter(|c| !c.native()).min_by_key(|c| (u64::from(c.width) * u64::from(c.height)).abs_diff(area)).copied()
    }

    /// The page of this class new layers go to: the last one opened.
    fn open_page(&self, class: PageClass) -> usize {
        self.pages.iter().rposition(|p| p.class() == class).expect("every planned class has a page")
    }

    /// Layer capacity (and on the array path, the slots for more pages) is the
    /// only reason to seal a slab: the page *sizes* are chosen once for the
    /// whole map and every slab shares them.
    fn fits(&self, request: &Request, textures: &[skate_data::skate_map::Texture]) -> bool {
        let mut needed: Vec<(PageClass, usize)> = Vec::new();
        let mut counted: Vec<u32> = Vec::new();
        for channel in request.channels.iter().flatten() {
            if channel.cube || self.placed.contains_key(&channel.id) || counted.contains(&channel.id)
            {
                continue;
            }
            counted.push(channel.id);
            let texture = &textures[channel.id as usize - 1];
            if let Some(size) = self.class_for(channel.id, texture) {
                match needed.iter_mut().find(|(s, _)| *s == size) {
                    Some((_, n)) => *n += 1,
                    None => needed.push((size, 1)),
                }
            }
        }
        let mut opened = 0;
        for (size, n) in needed {
            let room = self.layout.layers - self.pages[self.open_page(size)].layers.len();
            if n > room {
                if !self.layout.split {
                    return false;
                }
                opened += (n - room).div_ceil(self.layout.layers);
            }
        }
        self.pages.len() + opened <= self.layout.slots
    }

    fn insert(&mut self, request: &Request, textures: &[skate_data::skate_map::Texture], slab: u16) -> MaterialEntry {
        let index = self.params.len() as u32;
        let mut slots = MaterialSlots::default();
        for (channel_index, channel) in request.channels.iter().enumerate() {
            let Some(channel) = channel else { continue };
            if channel.cube {
                let layer = match self.cube_layer.get(&channel.id) {
                    Some(&layer) => layer,
                    None => {
                        let layer = self.cubes.len();
                        self.cubes.push(channel.id);
                        self.cube_layer.insert(channel.id, layer);
                        layer
                    }
                };
                // Cubes have their own binding, so the class field is unused.
                slots.0[channel_index] = pack_slot(0, layer, true);
                continue;
            }
            let texture = &textures[channel.id as usize - 1];
            let Some(size) = self.class_for(channel.id, texture) else {
                continue;
            };
            let (class, layer) = match self.placed.get(&channel.id) {
                Some(&placed) => placed,
                None => {
                    let mut class = self.open_page(size);
                    if self.pages[class].layers.len() >= self.layout.layers {
                        self.pages.push(Page::new(size));
                        class = self.pages.len() - 1;
                    }
                    let page = &mut self.pages[class];
                    page.layers.push(channel.id);
                    let layer = page.layers.len() - 1;
                    self.placed.insert(channel.id, (class, layer));
                    (class, layer)
                }
            };
            self.pages[class].mips |= channel.usage.mips;
            slots.0[channel_index] = pack_slot(class, layer, channel.usage.clamp);
        }
        self.params.push(request.params.clone());
        self.slots.push(slots);
        MaterialEntry {
            slab,
            class: request.class,
            index,
        }
    }

    fn upload_page(
        &self,
        class: usize,
        map: &SkateMap,
        images: &mut impl AssetSink<Image>,
    ) -> (Handle<Image>, u64) {
        let Some(page) = self.pages.get(class).filter(|p| !p.layers.is_empty()) else {
            return (placeholder_page(images), 4);
        };
        if let Some(native) = self.layout.native.as_ref().filter(|_| page.format != RGBA_PAGE) {
            // The store already is the baked form, so BC pages skip `.pages`.
            let bytes = native.page_bytes(&page.layers);
            let len = bytes.len() as u64;
            let layers = page.layers.len() as u32;
            return (images.add(array_image(page.width, page.height, layers, page.levels, page.format, bytes, TextureViewDimension::D2Array)), len);
        }
        let pixels = |id: u32| -> std::borrow::Cow<'_, [u8]> {
            let texture = &map.textures[id as usize - 1];
            if texture.width == page.width && texture.height == page.height {
                (&texture.rgba[..]).into()
            } else {
                resample(&texture.rgba, texture.width, texture.height, page.width, page.height).into()
            }
        };
        let kind = if page.mips { crate::map_pages::MIPS } else { crate::map_pages::PLAIN };
        let layers = page.layers.len() as u32;
        let built = crate::map_pages::lookup(&map.name).filter(|_| !crate::map_pages::recording());
        let key = (built.is_some() || crate::map_pages::recording()).then(|| {
            let signatures = parallel_map(&page.layers, |&id| crate::map_pages::texture_signature(id, &map.textures[id as usize - 1]));
            crate::map_pages::key(page.width, page.height, kind, &signatures)
        });
        if let Some((levels, bytes)) = built.zip(key).and_then(|(file, key)| file.read(key, page.width, page.height, layers)) {
            let len = bytes.len() as u64;
            return (images.add(array_image(page.width, page.height, layers, levels, RGBA_PAGE, bytes, TextureViewDimension::D2Array)), len);
        }
        let mut bytes = Vec::new();
        let mut levels = 1;
        if page.mips {
            // Mip chains dominate world spawn; layers are independent.
            for (chain, count) in parallel_map(&page.layers, |&id| mip_chain(&pixels(id), page.width, page.height, 1)) {
                levels = count;
                bytes.extend_from_slice(&chain);
            }
        } else {
            for &id in &page.layers {
                bytes.extend_from_slice(&pixels(id));
            }
        }
        if let Some(key) = key.filter(|_| crate::map_pages::recording()) {
            crate::map_pages::push(crate::map_pages::Page { key, width: page.width, height: page.height, layers, levels, bytes: bytes.clone() });
        }
        let len = bytes.len() as u64;
        (images.add(array_image(page.width, page.height, layers, levels, RGBA_PAGE, bytes, TextureViewDimension::D2Array)), len)
    }

    fn upload_cubes(&self, map: &SkateMap, images: &mut impl AssetSink<Image>) -> Handle<Image> {
        let Some(&first) = self.cubes.first() else {
            return placeholder_cube(images);
        };
        let size = map.textures[first as usize - 1].width;
        let built = crate::map_pages::lookup(&map.name).filter(|_| !crate::map_pages::recording());
        let key = (built.is_some() || crate::map_pages::recording()).then(|| {
            let signatures: Vec<u64> = self.cubes.iter().map(|&id| crate::map_pages::texture_signature(id, &map.textures[id as usize - 1])).collect();
            crate::map_pages::key(size, size, crate::map_pages::CUBES, &signatures)
        });
        if let Some((file, key)) = built.zip(key) {
            let faces = 6 * self.cubes.iter().filter(|&&id| map.textures[id as usize - 1].width == size).count() as u32;
            if let Some((levels, bytes)) = file.read(key, size, size, faces).filter(|_| faces > 0) {
                return images.add(array_image(size, size, faces, levels, RGBA_PAGE, bytes, TextureViewDimension::CubeArray));
            }
        }
        let mut bytes = Vec::new();
        let mut levels = 1;
        let mut faces = 0;
        for &id in &self.cubes {
            let texture = &map.textures[id as usize - 1];
            if texture.width != size {
                // A cube array shares one face size. Mismatches are rare enough
                // to drop rather than rescale; the slot still reads as present,
                // so log it instead of silently changing reflections.
                warn!(
                    "environment cube '{}' is {}px in a {}px array; reflection omitted",
                    texture.name, texture.width, size
                );
                continue;
            }
            let (chain, count) = mip_chain(&texture.rgba, size, size, 6);
            levels = count;
            bytes.extend_from_slice(&chain);
            faces += 6;
        }
        if faces == 0 {
            return placeholder_cube(images);
        }
        if let Some(key) = key.filter(|_| crate::map_pages::recording()) {
            crate::map_pages::push(crate::map_pages::Page { key, width: size, height: size, layers: faces, levels, bytes: bytes.clone() });
        }
        images.add(array_image(size, size, faces, levels, RGBA_PAGE, bytes, TextureViewDimension::CubeArray))
    }
}

/// Retail world textures are read raw and squared in the shader, which is the approximate sRGB decode the native
/// renderer used. Uploading them as sRGB would apply the decode twice; native BC pages use the Unorm formats too.
const RGBA_PAGE: TextureFormat = TextureFormat::Rgba8Unorm;

/// `bytes` are layer-major, every level at its physical size in whole blocks (wgpu `create_texture_with_data`).
fn array_image(
    width: u32,
    height: u32,
    layers: u32,
    levels: u32,
    format: TextureFormat,
    bytes: Vec<u8>,
    dimension: TextureViewDimension,
) -> Image {
    let mut image = Image::new_uninit(
        Extent3d {
            width,
            height,
            depth_or_array_layers: layers,
        },
        TextureDimension::D2,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.mip_level_count = levels;
    image.data = Some(bytes);
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(dimension),
        ..default()
    });
    // One sampler serves every page; per-channel clamping is a bit in the slot
    // record, applied to the coordinates in the shader.
    let mut sampler = ImageSamplerDescriptor::linear();
    sampler.address_mode_u = ImageAddressMode::Repeat;
    sampler.address_mode_v = ImageAddressMode::Repeat;
    image.sampler = ImageSampler::Descriptor(sampler);
    image
}

/// Unused bindings still need a resource of the right shape.
fn placeholder_page(images: &mut impl AssetSink<Image>) -> Handle<Image> {
    images.add(array_image(
        1,
        1,
        1,
        1,
        RGBA_PAGE,
        vec![0, 0, 0, 255],
        TextureViewDimension::D2Array,
    ))
}

fn placeholder_cube(images: &mut impl AssetSink<Image>) -> Handle<Image> {
    images.add(array_image(
        1,
        1,
        6,
        1,
        RGBA_PAGE,
        vec![0, 0, 0, 255].repeat(6),
        TextureViewDimension::CubeArray,
    ))
}

// ---------------------------------------------------------------------------
// Scene detection and plugin
// ---------------------------------------------------------------------------

#[derive(Resource)]
pub(crate) struct RetailScene(pub bool);

impl RetailScene {
    /// Package evidence, never the editable map name. Older Skate 2 exports can
    /// retain native provenance/sky/collision without material definitions.
    pub(crate) fn for_map(map: &SkateMap) -> bool {
        map.materials.iter().any(|m| m.retail_definition.is_some())
            || map
                .extensions
                .iter()
                .any(|e| matches!(&e.tag, b"WMET" | b"RWCM" | b"SKYB"))
            || map.geometry.collision.iter().any(|c| c.native_edges.is_some())
            || map.rails.iter().any(|r| r.native.is_some())
    }
}

#[derive(serde::Deserialize, Resource)]
struct OceanPca {
    hz: f32,
    frames: Vec<[[f32; 4]; 7]>,
}

fn read_pca(root: &std::path::Path) -> Option<OceanPca> {
    let pca = std::fs::read(root.join("private/ocean-pca.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<OceanPca>(&b).ok())?;
    (pca.hz == 30.
        && pca.frames.len() == 30
        && pca.frames.iter().flatten().flatten().all(|v| v.is_finite()))
    .then_some(pca)
}

fn load_pca(mut commands: Commands, config: Res<crate::config::Config>) {
    if let Some(pca) = read_pca(&config.asset_root) {
        info!("RETAIL_OCEAN: loaded 30 authored PCA frames");
        commands.insert_resource(pca);
    }
}

fn initialize_frame_state(mut buffers: ResMut<Assets<ShaderStorageBuffer>>) {
    let mut buffer = ShaderStorageBuffer::new(
        &FrameStateData::default().encode(),
        RenderAssetUsages::RENDER_WORLD,
    );
    // Written in place every frame by `write_frame_state`.
    buffer.buffer_description.usage |= BufferUsages::COPY_DST;
    if let Err(error) = buffers.insert(FRAME_STATE.id(), buffer) {
        // Without this buffer every world bind group is unsatisfiable, so the
        // whole map would render black. Fail loudly.
        error!("could not install the shared frame state buffer: {error}");
    }
}

/// Advances the animation clock and ocean PCA frame. `shadow` stays zero while
/// shadows are out of scope (RFC 1 D5), which keeps the shader off the cascade
/// bindings entirely.
fn advance_frame_state(
    mut state: ResMut<FrameStateData>,
    time: Res<Time>,
    pca: Option<Res<OceanPca>>,
    decals: Option<Res<DecalSettings>>,
    look: Option<Res<crate::water_look::WaterLookSettings>>,
    replay: Option<Res<crate::replay::Replay>>,
    mut animation: Local<WaterAnimation>,
    mut clock: Local<WaterClock>,
) {
    let look = look.map_or(crate::water_look::WaterLook::RETAIL, |l| l.active().effective());
    let elapsed = clock.advance(time.delta_secs_f64(), replay.as_deref().filter(|r| r.active).map(|r| r.cursor()));
    state.clock.x = time.elapsed_secs();
    state.clock.w = decals.map_or(RETAIL_DECAL_OPACITY, |d| d.opacity.clamp(0., 1.));
    // The native routine always runs (it drives the PCA frame); the water
    // shaders scroll with `water_time` (retail's g_fAnimationTime).
    let scroll = animation.presentation_frame(elapsed);
    state.clock.z = if look.seamless_clock { water_time(elapsed, f64::from(look.scroll_rate)) } else { scroll };
    if let Some(pca) = pca {
        let frame = usize::from(animation.frame) % pca.frames.len();
        state.pca = pca.frames[frame].map(Vec4::from_array);
        state.pca_slow = if look.wave_rate == 1. {
            state.pca
        } else {
            slow_pca(&pca, elapsed, f64::from(look.wave_rate))
        };
        state.clock.y = 1.;
    }
    state.water_look = Vec4::new(
        look.ripple_scale,
        look.reflection_blur,
        f32::from(u8::from(look.third_wave)),
        f32::from(u8::from(look.body_calming)),
    );
    state.water_tint = Vec3::from_array(look.reflection_tint).extend(look.flowing_lane());
    state.ocean_swell = look.ocean_swell_row().into();
    state.fountain = look.fountain_row(water_time(elapsed, f64::from(look.cascade_rate))).into();
    state.fountain_body = look.fountain_body_row().into();
    state.fountain_ripple = look.fountain_ripple_row().into();
}

/// PCA frame at `rate` x retail 30 Hz, blended between frames (water look `wave_rate`, not retail).
fn slow_pca(pca: &OceanPca, elapsed: f64, rate: f64) -> [Vec4; 7] {
    let position = (elapsed * f64::from(pca.hz) * rate).rem_euclid(pca.frames.len() as f64);
    let index = position as usize % pca.frames.len();
    let next = (index + 1) % pca.frames.len();
    let blend = position.fract() as f32;
    std::array::from_fn(|row| {
        Vec4::from_array(pca.frames[index][row]).lerp(Vec4::from_array(pca.frames[next][row]), blend)
    })
}

/// Water scroll time: retail `g_fAnimationTime` (82791628) x `scroll_rate`, looped seamlessly: docs/hails-additions/35-world-shading-parity.md#water-scroll-time
const WATER_TIME_PERIOD: f64 = 1000.0;

/// The water's own clock: real time in play; during a replay it follows the playback cursor going forward only, so
/// paused (or rewound) playback holds the water still (laptop session 2026-10-20: it kept moving while paused).
/// Forward-only because the ocean frame counter (`WaterAnimation::presentation_frame`) never steps back.
#[derive(Default)]
struct WaterClock {
    elapsed: f64,
    cursor: Option<f64>,
}

impl WaterClock {
    fn advance(&mut self, delta: f64, replay_cursor: Option<f64>) -> f64 {
        self.elapsed += match (replay_cursor, self.cursor) {
            (Some(now), Some(before)) => (now - before).max(0.0),
            (Some(_), None) => 0.0,
            (None, _) => delta,
        };
        self.cursor = replay_cursor;
        self.elapsed
    }
}

fn water_time(elapsed_secs: f64, rate: f64) -> f32 {
    (elapsed_secs * rate).rem_euclid(WATER_TIME_PERIOD) as f32
}

/// Lamp states for `g_TrafficLightsStatus_1` / `_2` (17 s cycle, recomp-read); replaceable resource: docs/hails-additions/35-world-shading-parity.md#traffic-lamp-states
#[derive(Resource, Clone, Debug, PartialEq)]
pub(crate) struct TrafficLightCycle {
    /// (duration in seconds, status_1, status_2), played in order and looped.
    pub phases: Vec<(f32, [Vec4; 2])>,
    pub time: f32,
}

impl Default for TrafficLightCycle {
    fn default() -> Self {
        const ON: f32 = 2.;
        let red = Vec4::new(ON, 0., 0., 0.);
        let amber = Vec4::new(0., ON, 0., 0.);
        let green = Vec4::new(0., 0., ON, ON);
        Self {
            phases: vec![
                (7., [green, red]),
                (1., [amber, red]),
                (0.5, [red, red]),
                (7., [red, green]),
                (1., [red, amber]),
                (0.5, [red, red]),
            ],
            time: 0.,
        }
    }
}

impl TrafficLightCycle {
    /// The two status rows at the cycle's current time.
    pub(crate) fn status(&self) -> [Vec4; 2] {
        let period: f32 = self.phases.iter().map(|(duration, _)| duration.max(0.)).sum();
        if period <= 0. {
            return [Vec4::ZERO; 2];
        }
        let mut t = self.time.rem_euclid(period);
        for (duration, status) in &self.phases {
            if t < *duration {
                return *status;
            }
            t -= duration.max(0.);
        }
        self.phases.last().map_or([Vec4::ZERO; 2], |(_, status)| *status)
    }
}

fn load_view_dot_light(mut commands: Commands, config: Res<crate::config::Config>) {
    let rows = MaterialTuning::load(&config.asset_root).rows.remove("rendering.default");
    commands.insert_resource(rows.as_deref().and_then(ViewDotLightParams::from_rows).unwrap_or_default());
}

/// `g_ViewDotLight` for this frame from the retail camera's forward axis.
fn advance_view_dot_light(
    params: Option<Res<ViewDotLightParams>>,
    scene: Option<Res<crate::nis_looks::NisLook>>,
    mut state: ResMut<FrameStateData>,
    cameras: Query<&GlobalTransform, With<RetailTone>>,
) {
    let mut params = params.map(|p| *p).unwrap_or_default();
    // A cutscene take's sun direction (828012D0).
    if let Some(sun) = scene.and_then(|s| s.sun) {
        params.light = sun;
    }
    if let Some(camera) = cameras.iter().next() {
        state.view_dot_light = params.value(camera.forward().as_vec3());
    }
}

fn advance_traffic_lights(
    mut cycle: ResMut<TrafficLightCycle>,
    mut state: ResMut<FrameStateData>,
    time: Res<Time>,
) {
    cycle.time += time.delta_secs();
    state.traffic_lights = cycle.status();
}

/// The timing branch of TU3 0x82790858; initialization is 0x827905B0.
/// The scroll clock advances per update, independently of the supplied dt.
/// The value is published before the >5 reset. PCA advances at most once
/// per update, uses a strict comparison, and its native counter wraps at u16.
/// This preserves the routine's behavior; host update cadence is separate
/// from original-hardware frame pacing.
#[derive(Default)]
struct WaterAnimation {
    scroll: f32,
    remainder: f32,
    frame: u16,
    presentation_tick: u64,
    published_scroll: f32,
}

impl WaterAnimation {
    /// Host adapter: preserve the console presentation cadence independently
    /// of an unlocked PC renderer. The recovered routine below still runs
    /// once per logical presentation tick, with its original f32 operations.
    fn presentation_frame(&mut self, elapsed: f64) -> f32 {
        let target = (elapsed * 30.0) as u64 + 1;
        while self.presentation_tick < target {
            self.published_scroll = self.advance(f32::from_bits(0x3d08_8889));
            self.presentation_tick += 1;
        }
        self.published_scroll
    }

    fn advance(&mut self, dt: f32) -> f32 {
        self.scroll += f32::from_bits(0x3c88_8889);
        let published = self.scroll;
        if self.scroll > 5.0 {
            self.scroll = 0.0;
        }
        self.remainder += dt;
        let period = f32::from_bits(0x3d08_8889);
        if self.remainder > period {
            self.remainder -= period;
            self.frame = self.frame.wrapping_add(1);
        }
        published
    }
}

/// Uploads this frame's state into the one GPU buffer every world material
/// bound at preparation. Replacing the asset's data instead (as before) makes
/// Bevy create a new GPU buffer that no existing material bind group sees, so
/// the clock, ocean PCA and shadow floor stayed at their first values.
fn write_frame_state(
    state: Res<FrameStateData>,
    buffers: Res<RenderAssets<GpuShaderStorageBuffer>>,
    queue: Res<RenderQueue>,
) {
    if let Some(buffer) = buffers.get(FRAME_STATE.id()) {
        queue.write_buffer(&buffer.buffer, 0, &state.encode());
    }
}

#[cfg(test)]
#[path = "retail_shader_tests.rs"]
mod shader_tests;

pub(crate) struct RetailRenderPlugin;

impl Plugin for RetailRenderPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "retail_world.wgsl");
        embedded_asset!(app, "retail_depth.wgsl");
        embedded_asset!(app, "retail_sky.wgsl");
        bevy::shader::load_shader_library!(app, "retail_material_bindings.wgsl");
        app.init_resource::<FrameStateData>()
            .init_resource::<WorldShadowSettings>()
            .init_resource::<DecalSettings>()
            .add_systems(Update, log_world_shadow_floor)
            .add_plugins((
                MaterialPlugin::<WorldMaterial>::default(),
                MaterialPlugin::<crate::retail_sky::SkyMaterial>::default(),
                crate::retail_character::CharacterLightingPlugin,
                (crate::skate1_character::Skate1CharacterPlugin, crate::skate2_character::Skate2CharacterPlugin),
                crate::living_world::vehicle_material::VehicleMaterialPlugin,
                crate::living_world::ped_material::PedMaterialPlugin,
                crate::custom_prop_material::PropMaterialPlugin,
                crate::retail_exposure::RetailExposurePlugin,
                // After the exposure plugin: its render graph edge needs the tone pass node.
                crate::nis_fisheye::NisFisheyePlugin,
                crate::piece_look::PieceLookPlugin,
                crate::skater_ghost::GhostPlugin,
                crate::video_screens::VideoScreensPlugin,
                crate::movie_player::MoviePlayerPlugin,
            ))
            .add_plugins(ExtractResourcePlugin::<FrameStateData>::default())
            .add_systems(Startup, (initialize_frame_state, load_pca, crate::water_look::load, load_view_dot_light, load_prop_world_shadow))
            .init_resource::<TrafficLightCycle>()
            .add_systems(Update, (advance_frame_state, advance_traffic_lights, advance_view_dot_light, advance_prop_world_shadow))
            .add_systems(
                PostUpdate,
                (advance_world_shadow_light, advance_sun_self_bias).after(bevy::transform::TransformSystems::Propagate),
            );
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app.add_systems(
                Render,
                write_frame_state.in_set(RenderSystems::PrepareResources),
            );
        }
    }
}

pub(crate) fn world_changed(
    mut messages: MessageReader<crate::map_transition::WorldChanged>,
) -> bool {
    messages.read().count() != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blended_shadow_color_turns_the_first_games_rule_on() {
        let root = std::env::temp_dir().join(format!("skate-blended-shadow-{}", std::process::id()));
        std::fs::create_dir_all(root.join("private")).unwrap();
        let file = root.join("private/render-parameters.json");
        std::fs::write(&file, r#"{"rendering.blended_shadow": [[0.25, 0.5, 0.75, 0.0]]}"#).unwrap();
        assert_eq!(blended_shadow(&root), Some(Vec3::new(0.25, 0.5, 0.75)));
        std::fs::write(&file, "{}").unwrap();
        assert_eq!(blended_shadow(&root), None);
        std::fs::remove_dir_all(&root).unwrap();
        let mut state = FrameStateData::default();
        state.enable_world_shadows(Vec3::splat(0.5), true);
        assert_eq!(state.shadow.w, 2.);
        state.enable_world_shadows(Vec3::splat(0.5), false);
        assert_eq!(state.shadow.w, 1.);
    }

    #[test]
    fn cascade_bounds_come_from_the_split_row() {
        assert_eq!(cascade_bounds_from_rows(&[[1.8, 7.2, 28.8, 0.0]]), Some(vec![1.8, 7.2, 28.8]));
        assert_eq!(cascade_bounds_from_rows(&[[1.8, 7.2, 28.8, 40.0]]), Some(vec![1.8, 7.2, 28.8, 40.0]), "a mod may add a cascade");
        assert_eq!(cascade_bounds_from_rows(&[[7.2, 1.8, 0.0, 0.0]]), None, "not increasing");
        assert_eq!(cascade_bounds_from_rows(&[[0.0; 4]]), None);
        assert_eq!(cascade_bounds_from_rows(&[]), None);
    }

    #[test]
    fn sun_self_bias_is_the_disc_fraction_of_the_light_depth_range() {
        let disc = [0.0025, 0.005, 0.012, 0.06];
        let bias = SunSelfBias::from_rows(&[disc, [28.8, 12.0, 0.0, 0.0]]).unwrap();
        for (height, expected) in bias.heights.unwrap().into_iter().zip([0.03, 0.06, 0.144]) {
            assert!((height - expected).abs() < 1e-6, "{height} != {expected}");
        }
        assert_eq!(bias.retail, bias.heights);
        assert_eq!(SunSelfBias::from_rows(&[disc, [28.8, 0.0, 0.0, 0.0]]), None, "an export without the range");
        assert_eq!(SunSelfBias::from_rows(&[disc]), None);
        assert_eq!(SunSelfBias::from_rows(&[[-0.1, 0.0, 0.0, 0.0], [28.8, 12.0, 0.0, 0.0]]), None);
        // Moving along the light by the offset raises the receiver by the height, whatever the sun's elevation.
        let to_light = Vec3::new(0.3, 0.6, -0.5).normalize();
        let offsets = bias.along_light(to_light.y).unwrap().0;
        for (i, offset) in offsets.into_iter().enumerate() {
            assert!(((to_light * offset).y - bias.heights.unwrap()[i.min(2)]).abs() < 1e-6, "cascade {i}");
        }
        assert_eq!(bias.along_light(0.0), None, "a sun on the horizon");
        assert_eq!(SunSelfBias::default().along_light(1.0), None);
    }

    #[test]
    fn only_the_sun_takes_the_self_bias_and_gets_the_engine_bias_back() {
        use bevy::{ecs::system::RunSystemOnce, pbr::CascadeDepthBias};
        let mut world = World::new();
        let down = GlobalTransform::from(Transform::default().looking_to(Vec3::NEG_Y, Vec3::X));
        let sun = world.spawn((crate::retail_character::ShadowSource, DirectionalLight::default(), down)).id();
        let receiver = DirectionalLight { illuminance: 0.0, shadow_normal_bias: 0.5, ..default() };
        let receiver = world.spawn((crate::retail_character::ShadowSource, receiver, down)).id();
        let normal_bias = |world: &World, e| world.get::<DirectionalLight>(e).unwrap().shadow_normal_bias;

        world.run_system_once(advance_sun_self_bias).unwrap();
        assert!(world.get::<CascadeDepthBias>(sun).is_none(), "no data: the engine's one bias");
        assert_eq!(normal_bias(&world, sun), DirectionalLight::DEFAULT_SHADOW_NORMAL_BIAS);

        world.insert_resource(SunSelfBias { retail: None, heights: Some([0.03, 0.06, 0.144]) });
        world.run_system_once(advance_sun_self_bias).unwrap();
        let applied = world.get::<CascadeDepthBias>(sun).unwrap().0;
        assert!((applied[0] - 0.03).abs() < 1e-5 && (applied[2] - 0.144).abs() < 1e-5, "{applied:?}");
        assert_eq!(normal_bias(&world, sun), 0.0);
        assert!(world.get::<CascadeDepthBias>(receiver).is_none());
        assert_eq!(normal_bias(&world, receiver), 0.5);

        world.insert_resource(SunSelfBias::default());
        world.run_system_once(advance_sun_self_bias).unwrap();
        assert!(world.get::<CascadeDepthBias>(sun).is_none());
        assert_eq!(normal_bias(&world, sun), DirectionalLight::DEFAULT_SHADOW_NORMAL_BIAS);
    }

    #[test]
    fn the_shadow_lookup_reads_the_bias_of_its_cascade() {
        let src = include_str!("../../../vendor/bevy_pbr/src/render/shadows.wgsl");
        assert!(src.contains("(*cascade).depth_bias * (*light).direction_to_light.xyz"));
        let types = include_str!("../../../vendor/bevy_pbr/src/render/mesh_view_types.wgsl");
        let cascade = types.split("struct DirectionalCascade {").nth(1).unwrap().split('}').next().unwrap();
        assert!(cascade.contains("depth_bias: f32"));
    }

    struct Recorded<A: Asset>(Vec<A>);

    impl<A: Asset> crate::map_render::AssetSink<A> for Recorded<A> {
        fn add(&mut self, asset: A) -> Handle<A> {
            self.0.push(asset);
            Handle::default()
        }
    }

    fn fnv(bytes: &[u8], mut h: u64) -> u64 {
        for &b in bytes {
            h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
        }
        h
    }

    fn page_images(map: &SkateMap, root: &std::path::Path) -> (std::time::Duration, u64, usize, usize) {
        let tuning = MaterialTuning::load(root);
        let environment = RetailScene::for_map(map)
            .then(|| crate::retail_sky::SkyPackage::load(root, &map.name).ok())
            .flatten()
            .map(|sky| sky.environment())
            .unwrap_or_default();
        let (mut materials, mut images, mut buffers) = (Recorded(vec![]), Recorded(vec![]), Recorded(vec![]));
        let t = std::time::Instant::now();
        MaterialTable::build(map, &tuning, &environment, &mut materials, &mut images, &mut buffers);
        let took = t.elapsed();
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        let mut bytes = 0usize;
        for image in &images.0 {
            let data = image.data.as_deref().unwrap_or_default();
            bytes += data.len();
            let d = image.texture_descriptor.size;
            hash = fnv(&[d.width, d.height, d.depth_or_array_layers, image.texture_descriptor.mip_level_count]
                .map(u32::to_le_bytes).concat(), hash);
            hash = fnv(data, hash);
        }
        (took, hash, bytes, images.0.len())
    }

    /// `SKATE3_ASSET_ROOT=<assets>` + `SKATE3_PAGE_MAPS=<a.skate>;<b.skate>`: builds each map's page file the way
    /// setup does, then loads the map's pages from it and checks every page image is byte-identical to the load-time
    /// build (same hash over sizes, levels and bytes), and that the pages really came from the file.
    #[test]
    #[ignore]
    fn setup_built_pages_are_byte_identical_on_installed_maps() {
        let (Ok(root), Ok(list)) = (std::env::var("SKATE3_ASSET_ROOT"), std::env::var("SKATE3_PAGE_MAPS")) else { return };
        let root = std::path::PathBuf::from(root);
        let dir = std::env::var_os("SKATE3_PAGE_DIR").map_or_else(std::env::temp_dir, std::path::PathBuf::from)
            .join(format!("skpg-maps-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for path in list.split(';').filter(|p| !p.is_empty()) {
            let map = SkateMap::load(std::path::Path::new(path)).expect("map loads");
            crate::map_pages::install(&map.name, None);
            let (built_ms, reference, bytes, images) = page_images(&map, &root);
            let t = std::time::Instant::now();
            let pages = crate::map_pages::build_pages(&map, &root);
            let bake_ms = t.elapsed();
            let file = dir.join(format!("{}.pages", map.name));
            crate::map_pages::write(&file, 0, &pages).unwrap();
            let size = std::fs::metadata(&file).unwrap().len();
            crate::map_pages::install(&map.name, Some(crate::map_pages::PageFile::open(&file).unwrap()));
            let hits = crate::map_pages::HITS.load(std::sync::atomic::Ordering::Relaxed);
            let (loaded_ms, from_file, _, _) = page_images(&map, &root);
            let hits = crate::map_pages::HITS.load(std::sync::atomic::Ordering::Relaxed) - hits;
            crate::map_pages::install(&map.name, None);
            std::fs::remove_file(&file).unwrap();
            println!("MAP_PAGES {} pages={} images={images} image_mb={:.1} file_mb={:.1} build_ms={} bake_ms={} from_file_ms={} identical={}",
                map.name, pages.len(), bytes as f64 / 1048576.0, size as f64 / 1048576.0, built_ms.as_millis(),
                bake_ms.as_millis(), loaded_ms.as_millis(), from_file == reference);
            assert_eq!(from_file, reference, "{}: pages from the file differ from the load-time build", map.name);
            assert_eq!(hits, pages.len(), "{}: every page should come from the file", map.name);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn world_shadow_view_is_retails_camera_centered_height_map() {
        let sun = Vec3::new(0.3, -1.0, 0.2).normalize();
        let camera = Vec3::new(10.0, 2.0, -5.0);
        let ground = (Vec3::new(-100.0, 0.0, -100.0), Vec3::new(100.0, 0.5, 100.0));
        let roof = (Vec3::new(9.0, 0.0, -6.0), Vec3::new(11.0, 10.0, -4.0));
        let far_tower = (Vec3::new(500.0, 0.0, 500.0), Vec3::new(510.0, 200.0, 510.0));
        let (world_from_view, clip) = world_shadow_view(sun, camera, 28.8, [ground, roof, far_tower]).unwrap();
        assert!(world_from_view.w_axis.truncate().distance(camera) < 1e-5, "centered on the camera");
        let c = clip * camera.extend(1.0);
        assert!(c.x.abs() <= 1.0 / 256.0 && c.y.abs() <= 1.0 / 256.0, "camera at the box center up to the texel snap");
        let t = clip.w_axis;
        assert_eq!((t.x * 256.0).fract(), 0.0, "x snapped to whole texels");
        assert_eq!((t.y * 256.0).fract(), 0.0, "y snapped to whole texels");
        // The far tower is outside the box: n/f from ground and roof only, padded by 15% of 10 m.
        let depth = |y: f32| (clip * Vec4::new(camera.x, y, camera.z, 1.0)).z;
        assert!((depth(-1.5) - 0.0).abs() < 1e-5 && (depth(11.5) - 1.0).abs() < 1e-5);
        // Depth depends on height only: moving along the sun ray keeps x/y, changes depth with y.
        let p = Vec3::new(10.0, 3.0, -5.0);
        let (a, b) = (clip * p.extend(1.0), clip * (p - sun * 4.0).extend(1.0));
        assert!((a.truncate().truncate() - b.truncate().truncate()).length() < 1e-5);
        assert!(b.z > a.z, "nearer the sun = higher = larger reverse depth");
        assert!(world_shadow_view(sun, camera, 28.8, [far_tower]).is_none(), "no caster in the box");
    }

    /// The even-size fast path must reproduce the clamped box filter exactly,
    /// including the round-half-up of `(sum + 2) / 4`.
    #[test]
    fn halve_fast_path_matches_clamped_filter() {
        let clamped = |level: &[u8], w: usize, h: usize, nw: usize, nh: usize| {
            let mut next = vec![0u8; nw * nh * 4];
            for y in 0..nh {
                for x in 0..nw {
                    for c in 0..4 {
                        let sum: u32 = [(0, 0), (0, 1), (1, 0), (1, 1)].iter().map(|&(dy, dx)| {
                            level[((y * 2 + dy).min(h - 1) * w + (x * 2 + dx).min(w - 1)) * 4 + c] as u32
                        }).sum();
                        next[(y * nw + x) * 4 + c] = ((sum + 2) / 4) as u8;
                    }
                }
            }
            next
        };
        for (w, h) in [(2, 2), (8, 4), (64, 2), (6, 10), (5, 4), (4, 1), (1, 1), (7, 3)] {
            let level: Vec<u8> = (0..w * h * 4).map(|i| (i * 37 % 251) as u8).collect();
            let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
            assert_eq!(halve(&level, w, h, nw, nh), clamped(&level, w, h, nw, nh), "{w}x{h}");
        }
    }

    #[test]
    fn canonical_ids_share_identical_pixels_only() {
        let texture = |width, rgba: Vec<u8>| skate_data::skate_map::Texture {
            name: String::new(), width, height: 1, color_space: 0, rgba,
        };
        let textures = [
            texture(1, vec![1, 2, 3, 4]),
            texture(1, vec![1, 2, 3, 5]),
            texture(1, vec![1, 2, 3, 4]),
            texture(2, vec![1, 2, 3, 4, 1, 2, 3, 4]),
            texture(2, vec![1, 2, 3, 4, 1, 2, 3, 4]),
        ];
        assert_eq!(canonical_texture_ids(&textures), [0, 1, 2, 1, 4, 4]);
    }

    /// The per-vertex material index only works if no vertex is shared between
    /// triangles of different materials. `main` never had to care: it split
    /// geometry by material, so each partition re-indexed its own vertices.
    /// Merged geometry keeps the source indices, and `@interpolate(flat)` reads
    /// one provoking vertex, so a shared vertex would shade a whole triangle
    /// with a neighbour's material — every symptom of shuffled textures.
    #[test]
    #[ignore = "Requires private installed assets; diagnostic only"]
    fn no_vertex_is_shared_between_materials() {
        let path = std::path::PathBuf::from(
            std::env::var("SKATE_BUDGET_MAP").expect("SKATE_BUDGET_MAP"),
        );
        let map = skate_data::skate_map::SkateMap::load(&path).unwrap();
        let mut conflicts = 0usize;
        let mut corner_disagreements = 0usize;
        for tri in map.geometry.indices.chunks_exact(3) {
            let materials = [
                map.geometry.vertices[tri[0] as usize].material,
                map.geometry.vertices[tri[1] as usize].material,
                map.geometry.vertices[tri[2] as usize].material,
            ];
            if materials[0] != materials[1] || materials[1] != materials[2] {
                corner_disagreements += 1;
            }
        }
        // A vertex referenced by triangles whose corner-0 materials differ.
        let mut owner: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
        for tri in map.geometry.indices.chunks_exact(3) {
            let material = map.geometry.vertices[tri[0] as usize].material;
            for &index in tri {
                match owner.get(&index) {
                    Some(&existing) if existing != material => conflicts += 1,
                    _ => {
                        owner.insert(index, material);
                    }
                }
            }
        }
        eprintln!(
            "VERTEX_SHARING triangles={} vertices={} corner_disagreements={} cross_material_refs={}",
            map.geometry.indices.len() / 3,
            map.geometry.vertices.len(),
            corner_disagreements,
            conflicts
        );
        assert_eq!(
            corner_disagreements, 0,
            "a triangle spans materials, so corner 0 is not authoritative"
        );
        assert_eq!(
            conflicts, 0,
            "vertices are shared across materials; flat interpolation cannot carry \
             a per-vertex material index without splitting them"
        );
    }

    /// `Vertex::material` is one-based with zero meaning "no material". Reading
    /// it as a direct index shades every surface with the *next* material's
    /// textures, which renders cleanly at full frame rate and is invisible to
    /// draw-count and shader-validation tests - it just puts the wrong texture
    /// on almost every object. The one-based reading is what makes the highest
    /// index reach `materials.len()` rather than stop one short.
    #[test]
    #[ignore = "Requires private installed assets"]
    fn vertex_material_indices_are_one_based() {
        let path = std::path::PathBuf::from(
            std::env::var("SKATE_BUDGET_MAP").expect("SKATE_BUDGET_MAP"),
        );
        let map = skate_data::skate_map::SkateMap::load(&path).unwrap();
        let highest = map
            .geometry
            .vertices
            .iter()
            .map(|v| v.material)
            .max()
            .expect("geometry has vertices");
        let lowest = map
            .geometry
            .vertices
            .iter()
            .map(|v| v.material)
            .filter(|&m| m != 0)
            .min()
            .expect("geometry references a material");
        eprintln!(
            "MATERIAL_BASE materials={} lowest={lowest} highest={highest}",
            map.materials.len()
        );
        assert_eq!(
            highest as usize,
            map.materials.len(),
            "the highest material index should reach materials.len() under a \
             one-based reading; a zero-based reading would stop one short"
        );
        assert_eq!(lowest, 1, "one-based indices start at 1");
    }

    /// Reports what `Binding::texture` actually contains, because the reference
    /// delegated that decision to a caller-supplied closure and the two callers
    /// disagreed: one treats the value as a global 1-based texture id, the other
    /// as a slot into the material's own five-entry list. Guessing wrong
    /// substitutes one real texture for another, which renders cleanly and looks
    /// like the textures were shuffled.
    #[test]
    #[ignore = "Requires private installed assets; diagnostic only"]
    fn binding_texture_ids_are_global_not_material_local() {
        let path = std::path::PathBuf::from(
            std::env::var("SKATE_BUDGET_MAP").expect("SKATE_BUDGET_MAP"),
        );
        let map = skate_data::skate_map::SkateMap::load(&path).unwrap();
        let mut histogram: BTreeMap<u32, usize> = BTreeMap::new();
        let mut roles: BTreeMap<String, (u32, u32, usize)> = BTreeMap::new();
        let mut with_definition = 0usize;
        let mut agrees_with_local = 0usize;
        let mut agrees_with_global = 0usize;
        for material in &map.materials {
            let Some(definition) = material
                .retail_definition
                .as_deref()
                .and_then(Definition::parse)
            else {
                continue;
            };
            with_definition += 1;
            for (role, binding) in &definition.bindings {
                *histogram.entry(binding.texture.min(64)).or_default() += 1;
                let entry = roles.entry(role.clone()).or_insert((u32::MAX, 0, 0));
                entry.0 = entry.0.min(binding.texture);
                entry.1 = entry.1.max(binding.texture);
                entry.2 += 1;
            }
            // If ids are material-local, the diffuse binding indexes
            // `material.textures`; if global, it is already a texture id.
            if let Some(diffuse) = definition.bindings.get("diffuse") {
                if (diffuse.texture as usize) < material.textures.len()
                    && material.textures[diffuse.texture as usize] != 0
                {
                    agrees_with_local += 1;
                }
                if diffuse.texture as usize <= map.textures.len() && diffuse.texture != 0 {
                    agrees_with_global += 1;
                }
            }
        }
        eprintln!(
            "BINDING_IDS materials={} with_definition={} textures={} diffuse_plausible_local={} diffuse_plausible_global={}",
            map.materials.len(),
            with_definition,
            map.textures.len(),
            agrees_with_local,
            agrees_with_global
        );
        for (role, (min, max, count)) in &roles {
            eprintln!("BINDING_ROLE {role} min={min} max={max} count={count}");
        }
        let capped: usize = histogram.iter().filter(|(k, _)| **k >= 64).map(|(_, v)| *v).sum();
        eprintln!(
            "BINDING_SMALL_IDS below_five={} at_or_above_64={}",
            histogram.iter().filter(|(k, _)| **k < 5).map(|(_, v)| *v).sum::<usize>(),
            capped
        );
        assert_eq!(
            agrees_with_local, 0,
            "binding ids are not slots into the material's own texture list"
        );
        assert_eq!(
            agrees_with_global, with_definition,
            "every diffuse binding should be a valid one-based global texture id"
        );
    }

    #[test]
    fn slow_water_pca_blends_frames_and_loops() {
        // Frame i holds the value i in every component.
        let pca = OceanPca {
            hz: 30.,
            frames: (0..30).map(|i| [[i as f32; 4]; 7]).collect(),
        };
        let at = |frame: f64| slow_pca(&pca, frame / (30. * 0.75), 0.75)[3].x;
        assert!((at(4.0) - 4.0).abs() < 1e-4);
        assert!((at(4.5) - 4.5).abs() < 1e-4);
        // The last frame blends into the first, then the animation repeats.
        assert!((at(29.5) - 14.5).abs() < 1e-4);
        assert!((at(30.0) - 0.0).abs() < 1e-4);
        assert!((at(64.0) - 4.0).abs() < 1e-3);
    }

    #[test]
    fn native_water_clock_preserves_boundaries_and_hitches() {
        let mut clock = WaterAnimation::default();
        let period = f32::from_bits(0x3d08_8889);
        assert_eq!(clock.advance(period).to_bits(), 0x3c88_8889);
        assert_eq!(clock.frame, 0); // Equal is not greater.
        clock.advance(period);
        assert_eq!(clock.frame, 1);
        clock.advance(1.0);
        assert_eq!(clock.frame, 2); // A hitch does not run a catch-up loop.
        clock.frame = u16::MAX;
        clock.advance(period);
        assert_eq!(clock.frame, 0);
        clock.scroll = 5.0;
        assert!(clock.advance(0.0) > 5.0); // Publish, then reset.
        assert_eq!(clock.scroll, 0.0);
        assert_eq!(clock.advance(0.0).to_bits(), 0x3c88_8889);
    }

    #[test]
    fn water_animation_is_independent_of_host_render_rate() {
        let mut fast = WaterAnimation::default();
        let mut slow = WaterAnimation::default();
        for i in 0..=400 { fast.presentation_frame(f64::from(i) / 400.0); }
        for i in 0..=30 { slow.presentation_frame(f64::from(i) / 30.0); }
        assert_eq!(fast.presentation_tick, slow.presentation_tick);
        assert_eq!(fast.frame, slow.frame);
        assert_eq!(fast.published_scroll.to_bits(), slow.published_scroll.to_bits());
        assert_eq!(fast.remainder.to_bits(), slow.remainder.to_bits());
    }

    #[test]
    fn fountains_borrow_the_largest_still_water_without_touching_retail_flags() {
        let channel = |id| Some(Channel { id, usage: Usage::CLAMP, cube: false });
        let request = |family: u32, area: f32, channels: [Option<Channel>; 9]| {
            let mut params = WorldParams::default();
            params.mode = Vec4::new(family as f32, 0b1_0101 as f32, -1., 2.5);
            params.decal.y = area;
            params.water = [Vec4::splat(family as f32); 4];
            Some(Request { params, class: RenderClass::new(false, false, false), channels })
        };
        let still = |d, n, n2| [channel(d), None, channel(n), channel(n2), None, None, None, None, None];
        let flowing = [channel(30), channel(31), channel(32), None, None, None, None, None, None];
        let mut requests = vec![
            request(33, 100., still(1, 2, 3)),
            request(33, 5000., still(4, 5, 6)),
            request(30, 50., flowing),
            // A flowing material that authored a detail map keeps it.
            request(30, 50., [channel(30), None, channel(32), channel(40), None, None, None, None, None]),
            None,
        ];
        bind_fountain_donor(&mut requests);
        let fountain = requests[2].as_ref().unwrap();
        assert_eq!(fountain.channels.map(|c| c.map(|c| c.id)), [Some(30), Some(31), Some(32), Some(6), Some(5), Some(4), None, None, None]);
        assert!(fountain.channels[3..6].iter().flatten().all(|c| c.usage == Usage::REPEAT));
        assert_eq!(fountain.params.fountain, [Vec4::splat(33.); 4]);
        assert_eq!(fountain.params.mode.y, 0b1_0101 as f32, "presence flags stay as authored");
        let authored = requests[3].as_ref().unwrap();
        assert_eq!(authored.params.fountain, [Vec4::ZERO; 4]);
        assert_eq!(authored.channels[4].map(|c| c.id), None);

        // No still water in the map: nothing to borrow.
        let mut requests = vec![request(30, 50., flowing)];
        bind_fountain_donor(&mut requests);
        assert_eq!(requests[0].as_ref().unwrap().params.fountain, [Vec4::ZERO; 4]);
    }

    #[test]
    fn page_classes_take_slots_by_use_split_at_the_layer_limit_and_count_overflow() {
        let class = PageClass::rgba8;
        assert_eq!(class(64, 32), PageClass::of(64, 32, 7, TextureFormat::Rgba8Unorm));
        assert_eq!(class(1, 1).levels, 1);
        let demand = [(class(4, 4), 10, 9), (class(8, 8), 5, 2), (class(16, 16), 1, 1), (class(2, 2), 3, 0)];
        let plan = plan_classes(&demand, 128, 4);
        assert_eq!(plan.classes, vec![class(4, 4), class(8, 8), class(16, 16)]);
        assert_eq!((plan.arrays, plan.overflow_classes, plan.resampled), (5, 0, 0), "9 textures at 4 layers take 3 arrays");
        let plan = plan_classes(&demand, 4, 4);
        assert_eq!(plan.classes, vec![class(4, 4), class(8, 8)]);
        assert_eq!((plan.arrays, plan.overflow_classes, plan.resampled), (4, 1, 1));
        let plan = plan_classes(&demand, 3, 4);
        assert_eq!(plan.classes, vec![class(4, 4)], "a class that does not fit leaves the slots to smaller ones after it");
        assert_eq!((plan.arrays, plan.overflow_classes, plan.resampled), (3, 2, 3));
    }

    #[test]
    fn array_slabs_keep_every_planned_size_and_split_full_pages() {
        let textures: Vec<skate_data::skate_map::Texture> = [(4, 4), (4, 4), (4, 4), (4, 4), (8, 8), (16, 16), (4, 4)]
            .iter()
            .enumerate()
            .map(|(i, &(width, height))| skate_data::skate_map::Texture {
                name: format!("0x{:x}", i + 1),
                width,
                height,
                color_space: 0,
                rgba: Vec::new(),
            })
            .collect();
        let request = |ids: &[u32]| {
            let mut channels = [None; 9];
            for (slot, &id) in ids.iter().enumerate() {
                channels[slot] = Some(Channel { id, usage: Usage::REPEAT, cube: false });
            }
            Request { params: WorldParams::default(), class: RenderClass::new(false, false, false), channels }
        };
        let rgba = PageClass::rgba8;
        let layout = SlabLayout { classes: vec![rgba(4, 4), rgba(8, 8)], layers: 2, slots: 4, split: true, native: None };
        let mut slab = Slab::new(&layout);
        let first = request(&[1, 2, 3, 5]);
        assert!(slab.fits(&first, &textures));
        slab.insert(&first, &textures, 0);
        // 16x16 has no class: resampled into the nearest size by area (8x8).
        let second = request(&[4, 6]);
        assert!(slab.fits(&second, &textures));
        slab.insert(&second, &textures, 0);
        let shapes: Vec<_> = slab.pages.iter().map(|p| (p.width, p.height, p.layers.clone())).collect();
        assert_eq!(shapes, vec![(4, 4, vec![1, 2]), (8, 8, vec![5, 6]), (4, 4, vec![3, 4])]);
        assert_eq!(slab.placed[&3], (2, 0));
        assert_eq!(slab.slots[0].0[2], pack_slot(2, 0, false));
        for (id, &(page, _)) in &slab.placed {
            let t = &textures[*id as usize - 1];
            assert!(*id == 6 || (t.width, t.height) == (slab.pages[page].width, slab.pages[page].height));
        }
        // One more 4x4 opens a fourth page; with three slots the slab seals instead.
        assert!(slab.fits(&request(&[7]), &textures));
        let full = Slab { layout: SlabLayout { slots: 3, ..layout.clone() }, ..slab };
        assert!(!full.fits(&request(&[7]), &textures));

        // The fixed layout never splits: a full page seals the slab, as before.
        let fixed = SlabLayout { classes: vec![rgba(4, 4)], layers: 2, slots: PAGE_CLASSES, split: false, native: None };
        let mut slab = Slab::new(&fixed);
        slab.insert(&request(&[1, 2]), &textures, 0);
        assert!(!slab.fits(&request(&[3]), &textures));
        assert!(slab.fits(&request(&[1, 2]), &textures));
    }

    #[test]
    fn store_textures_get_bc_classes_and_pages_built_from_their_blobs() {
        use crate::native_store::{self, tests::{levels, write_store}};
        let shapes = [(8, 8), (8, 8), (8, 8), (4, 4), (16, 16), (8, 8)];
        let textures: Vec<skate_data::skate_map::Texture> = shapes
            .iter()
            .enumerate()
            .map(|(i, &(width, height))| skate_data::skate_map::Texture {
                name: format!("0x{:x}", i + 1),
                width,
                height,
                color_space: 0,
                rgba: Vec::new(),
            })
            .collect();
        // 1, 2: BC1 8x8 with 4 levels; 3: BC1 8x8 with 1 level (a lightmap); 4: BC3 4x4; 5: in the store at another
        // size (stale entry); 6: not in the store.
        let dir = std::env::temp_dir().join(format!("skbc-classes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("m.bctex");
        let stored = [("0x1", 1, 8, 8, 4, 10), ("0x2", 1, 8, 8, 4, 20), ("0x3", 1, 8, 8, 1, 30), ("0x4", 3, 4, 4, 3, 40), ("0x5", 1, 8, 8, 4, 50)];
        let rows: Vec<_> = stored.iter().map(|&(n, c, w, h, l, seed)| (n, c, w, h, levels(c, w, h, l, seed))).collect();
        write_store(&path, &rows, 5);
        let store = native_store::NativeStore::open(&path, 5).unwrap();
        let bytes = store.read_all().unwrap();
        assert!(takes_bc(4, true) && takes_bc(1, false) && !takes_bc(1, true), "a 1-level tiled texture keeps RGBA8 box mips");
        let mut native = NativeSet { textures: HashMap::new(), bytes, entries: store.len(), kept_rgba8: 0 };
        for (i, t) in textures.iter().enumerate() {
            if let Some(entry) = store.entry(&t.name).filter(|e| (e.width, e.height) == (t.width, t.height)) {
                native.textures.insert(i as u32 + 1, entry);
            }
        }
        assert_eq!(native.textures.len(), 4, "the 16x16 texture's 8x8 entry is not used");
        let bc1 = |levels| PageClass::of(8, 8, levels, TextureFormat::Bc1RgbaUnorm);
        assert_eq!(native.class(1), Some(bc1(4)));
        assert_eq!(native.class(3), Some(bc1(1)));
        assert_eq!(native.class(4), Some(PageClass::of(4, 4, 3, TextureFormat::Bc3RgbaUnorm)));
        assert_eq!(native.class(6), None);

        // Same size, other format or level count: separate classes, RGBA8 sorted before BC on a tie.
        let demand = [(bc1(4), 3, 2), (PageClass::rgba8(8, 8), 3, 1), (bc1(1), 1, 1)];
        let plan = plan_classes(&demand, 128, 2048);
        assert_eq!(plan.classes, vec![PageClass::rgba8(8, 8), bc1(4), bc1(1)]);

        let request = |ids: &[u32]| {
            let mut channels = [None; 9];
            for (slot, &id) in ids.iter().enumerate() {
                channels[slot] = Some(Channel { id, usage: Usage::REPEAT, cube: false });
            }
            Request { params: WorldParams::default(), class: RenderClass::new(false, false, false), channels }
        };
        let native = std::sync::Arc::new(native);
        // The BC3 class is not planned (no slot): texture 4 falls back to the RGBA8 class nearest by area, never a BC one.
        let classes = vec![bc1(4), bc1(1), PageClass::rgba8(8, 8)];
        let layout = SlabLayout { classes, layers: 8, slots: 8, split: true, native: Some(native.clone()) };
        let mut slab = Slab::new(&layout);
        slab.insert(&request(&[1, 2, 3, 4, 5, 6]), &textures, 0);
        let pages: Vec<_> = slab.pages.iter().map(|p| (p.class(), p.layers.clone())).collect();
        assert_eq!(pages, vec![(bc1(4), vec![1, 2]), (bc1(1), vec![3]), (PageClass::rgba8(8, 8), vec![4, 5, 6])]);

        // A BC page is its members' blobs in layer order, untouched.
        let page = native.page_bytes(&slab.pages[0].layers);
        let blob = |n: usize| rows[n].4.concat();
        assert_eq!(page, [blob(0), blob(1)].concat());
        assert_eq!(page.len(), 2 * (32 + 8 + 8 + 8));
        assert_eq!(native.page_bytes(&slab.pages[1].layers), blob(2));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn gpu_struct_sizes_match_the_shader() {
        let mut bytes = Vec::new();
        WorldParams::default().encode(&mut bytes);
        assert_eq!(bytes.len(), WorldParams::SIZE);
        assert_eq!(WorldParams::SIZE, 272);

        let mut bytes = Vec::new();
        MaterialSlots::default().encode(&mut bytes);
        assert_eq!(bytes.len(), MaterialSlots::SIZE);

        assert_eq!(FrameStateData::default().encode().len(), FrameStateData::SIZE);
        // The fixed-array encoder writes the same bytes as the old Vec one, also with every lane distinct.
        let mut n = 0.0f32;
        let mut next = || { n += 1.25; Vec4::new(n, -n, n * 0.5, n + 0.125) };
        let state = FrameStateData {
            shadow: next(),
            clock: next(),
            pca: std::array::from_fn(|_| next()),
            pca_slow: std::array::from_fn(|_| next()),
            water_look: next(),
            water_tint: next(),
            fountain_body: next(),
            fountain_ripple: next(),
            view_dot_light: next(),
            traffic_lights: std::array::from_fn(|_| next()),
            area_fog: std::array::from_fn(|_| next()),
            ..FrameStateData::default()
        };
        assert_eq!(state.encode().as_slice(), state.encode_vec().as_slice());
        assert_eq!(FrameStateData::default().encode().as_slice(), FrameStateData::default().encode_vec().as_slice());
        // The area fog is the last two rows, zero without a grading, and the shader's struct has as many rows.
        assert!(FrameStateData::default().encode()[27 * 16..].iter().all(|b| *b == 0));
        assert_eq!(state.encode()[27 * 16..28 * 16], state.area_fog[0].to_array().map(f32::to_le_bytes).concat()[..]);
        let wgsl = include_str!("retail_material_bindings.wgsl");
        let fields = wgsl.split("struct FrameState {").nth(1).unwrap().split('}').next().unwrap();
        let rows: usize = fields
            .split("array<vec4<f32>,")
            .enumerate()
            .map(|(i, part)| match i {
                0 => part.matches("vec4<f32>").count(),
                _ => {
                    let (n, rest) = part.split_once('>').unwrap();
                    n.trim().parse::<usize>().unwrap() + rest.matches("vec4<f32>").count()
                }
            })
            .sum();
        assert_eq!(rows * 16, FrameStateData::SIZE);
        // Water time: retail real-time rate, no restart within a session.
        assert_eq!(water_time(0.0, 1.0), 0.0);
        assert_eq!(water_time(2.0, 1.0), 2.0);
        assert!((water_time(10.0, 1.0) - 10.0).abs() < 1e-5);
        assert!((water_time(999.5, 1.0) - 999.5).abs() < 1e-3);
        assert!(water_time(1000.0, 1.0).abs() < 1e-3);
        // Better Water's half rate.
        assert_eq!(water_time(2.0, 0.5), 1.0);
        // Every authored water scroll speed (render-parameters water[1])
        // moves a whole number of tiles per period.
        for speed in [0.01, 0.2, 0.1, 0.4, 0.22] {
            let tiles = speed * WATER_TIME_PERIOD;
            assert!((tiles - tiles.round()).abs() < 1e-6, "speed {speed} is not seamless");
        }

    }

    #[test]
    fn water_clock_holds_while_a_replay_is_paused() {
        let mut clock = WaterClock::default();
        assert_eq!(clock.advance(0.5, None), 0.5);
        // Entering the replay, paused, rewound: still.
        assert_eq!(clock.advance(0.5, Some(10.0)), 0.5);
        assert_eq!(clock.advance(0.5, Some(10.0)), 0.5);
        assert_eq!(clock.advance(0.5, Some(4.0)), 0.5);
        // Playing forward moves it by the cursor step; back in play, real time again.
        assert_eq!(clock.advance(0.5, Some(4.25)), 0.75);
        assert_eq!(clock.advance(0.5, None), 1.25);
    }

    #[test]
    fn slot_packing_round_trips() {
        let packed = pack_slot(5, 1234, true);
        assert_eq!((packed >> 16) & 0xff, 5);
        assert_eq!(packed & 0xffff, 1234);
        assert_ne!(packed & 0x8000_0000, 0);
        assert_ne!(packed, ABSENT);
        assert_eq!((ABSENT >> 16) & 0xff, 0xff);
    }

    #[test]
    fn identical_textures_share_one_layer() {
        let texture = |name: &str, color_space, pixel| skate_data::skate_map::Texture {
            name: name.into(),
            width: 1,
            height: 1,
            color_space,
            rgba: vec![pixel, 0, 0, 255],
        };
        let textures = vec![
            texture("first", 1, 30),
            texture("duplicate", 1, 30),
            texture("linear", 0, 30),
            texture("different", 1, 31),
        ];
        assert_eq!(canonical_texture_ids(&textures), [0, 1, 1, 3, 4]);
    }

    #[test]
    fn world_decals_default_to_retail_full_strength() {
        // decalenvironment_defaultPS: mix(d, art^2, art.a), no strength constant.
        assert_eq!(RETAIL_DECAL_OPACITY, 1.0);
        assert_eq!(DecalSettings::default().opacity, RETAIL_DECAL_OPACITY);
    }

    #[test]
    fn resample_averages_rather_than_dropping_texels() {
        // 2x2 white/black checker to 1x1 must average, not pick a corner.
        let rgba = vec![
            255, 255, 255, 255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255, 255,
        ];
        assert_eq!(resample(&rgba, 2, 2, 1, 1), vec![127, 127, 127, 255]);
    }

    #[test]
    fn classes_split_on_culling_blending_and_alpha_testing() {
        assert_eq!(
            RenderClass::new(false, false, false),
            RenderClass::Opaque,
            "no blending, no cutoff and back-face culling is the plain case"
        );
        assert_eq!(RenderClass::new(false, true, false), RenderClass::Cutout);
        assert_eq!(
            RenderClass::new(true, true, true),
            RenderClass::BlendedTwoSided,
            "blending subsumes the cutoff rather than splitting again"
        );
        assert!(RenderClass::OpaqueTwoSided.two_sided());
        assert!(RenderClass::CutoutTwoSided.two_sided());
        assert!(!RenderClass::Cutout.two_sided());
        assert_eq!(RenderClass::ALL.len(), 10);
        assert!(RenderClass::BlendedDepthWrite.retail_depth_write());
        assert!(!RenderClass::BlendedDepthWrite.two_sided());
        assert!(RenderClass::ALL.iter().filter(|c| c.retail_depth_write()).count() == 2);
        assert!(RenderClass::BlendedDepthWrite.masks_alpha());
        assert!(!RenderClass::BlendedDepthWriteRgba.masks_alpha());
        // incandescent.transparent: blend state 24, depth write on, no alpha test.
        assert_eq!(
            class_and_cutoff(true, false, false, INCANDESCENT_TRANSPARENT_FAMILY),
            (RenderClass::BlendedDepthWriteRgba, -1.)
        );
        // environment.transparent: retail blend state 27 whatever the stored alpha mode.
        for (blended, cutout) in [(false, false), (false, true), (true, false)] {
            assert_eq!(
                class_and_cutoff(blended, cutout, false, TRANSPARENT_ENVIRONMENT_FAMILY),
                (RenderClass::BlendedDepthWrite, 16. / 255.)
            );
        }
        assert_eq!(class_and_cutoff(true, false, false, 1), (RenderClass::Blended, -1.));
        assert_eq!(class_and_cutoff(false, true, true, 1), (RenderClass::CutoutTwoSided, ALPHA_REF));
    }

    /// The whole point of the split: only the opaque classes may drop the
    /// `discard`, and they must not claim an alpha mode that makes Bevy set
    /// MAY_DISCARD for them anyway.
    #[test]
    fn only_opaque_classes_give_up_the_discard() {
        for class in RenderClass::ALL {
            let opaque = matches!(class, RenderClass::Opaque | RenderClass::OpaqueTwoSided);
            assert_eq!(class.discards(), !opaque, "{class:?}");
            assert_eq!(
                class.alpha_mode() == AlphaMode::Opaque,
                opaque,
                "{class:?} must report Opaque exactly when it drops the discard"
            );
        }
    }

    /// The retail world receiver expression (every world `*_defaultPS`):
    /// `min(lightmap^2, csm_visibility + floor)`.
    fn receive(lightmap_sq: Vec3, visibility: f32, floor: Vec3) -> Vec3 {
        lightmap_sq.min(Vec3::splat(visibility) + floor)
    }

    #[test]
    fn world_shadow_floor_is_the_retail_constant() {
        assert_eq!(RETAIL_WORLD_SHADOW_FLOOR, Vec3::new(0.05, 0.09, 0.13));
        assert_eq!(WorldShadowSettings::default().floor, RETAIL_WORLD_SHADOW_FLOOR);
        let mut state = FrameStateData::default();
        state.enable_world_shadows(RETAIL_WORLD_SHADOW_FLOOR, false);
        assert_eq!(state.shadow, RETAIL_WORLD_SHADOW_FLOOR.extend(1.), "w gates the shader reads");
        state.enable_world_shadows(Vec3::new(-1., 0.5, 2.), false);
        assert_eq!(state.shadow, Vec4::new(0., 0.5, 1., 1.), "a mod value is clamped to 0..1");
    }

    #[test]
    fn baked_shade_at_the_floor_hides_a_dynamic_shadow_and_sunlit_ground_takes_it() {
        let floor = RETAIL_WORLD_SHADOW_FLOOR;
        // Ground in a bridge's baked shade (squared lightmap at or below the
        // floor): a car on the bridge above (visibility 0) leaves no mark.
        let shade = Vec3::new(0.04, 0.08, 0.12);
        assert_eq!(receive(shade, 0., floor), shade);
        // The old adapter floor (DownTown probe sh[0] at the reported spot
        // under the bridge, [42.6, 15.8, 353]) darkened that shade.
        let old_floor = Vec3::new(0.0157, 0.0196, 0.0275);
        assert!(receive(shade, 0., old_floor).cmplt(shade).all());
        // Sunlit ground still takes a full-strength shadow down to the floor,
        // and unshadowed ground keeps its baked light.
        let sun = Vec3::new(0.6, 0.55, 0.5);
        assert_eq!(receive(sun, 0., floor), floor);
        assert_eq!(receive(sun, 1., floor), sun);
    }

    /// A material definition blob as the map exporter writes it.
    fn definition_bytes(shader: &str, family: u32, bindings: &[&str], params: &[(&str, &str)]) -> Vec<u8> {
        fn text(out: &mut Vec<u8>, value: &str) {
            out.extend_from_slice(&(value.len() as u32).to_le_bytes());
            out.extend_from_slice(value.as_bytes());
        }
        let mut out = vec![0u8; 16];
        text(&mut out, shader);
        out.extend_from_slice(&family.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(bindings.len() as u32).to_le_bytes());
        for (i, role) in bindings.iter().enumerate() {
            text(&mut out, role);
            for value in [i as u32 + 1, 0, 0, 0] {
                out.extend_from_slice(&value.to_le_bytes());
            }
        }
        out.extend_from_slice(&(params.len() as u32).to_le_bytes());
        for (name, value) in params {
            text(&mut out, name);
            out.extend_from_slice(&1u32.to_le_bytes());
            text(&mut out, value);
        }
        text(&mut out, "");
        out
    }

    /// `material_dynamicobject` m_params rows as setup exports them.
    fn dynamic_object_tuning() -> MaterialTuning {
        let rows = vec![[0.4, 1., 0., 0.], [0.04, 0.04, 0.04, 0.]];
        MaterialTuning {
            rows: BTreeMap::from([
                ("dynamicobject.default".to_string(), rows.clone()),
                ("dynamicobject.alphatest".to_string(), rows),
            ]),
            pca_available: false,
        }
    }

    #[test]
    fn skate2_materials_need_both_skate2_pages() {
        let pages: &[(&str, &str)] = &[("lightmap", "layerpage_0x1"), ("chromaticity", "chromo_0x2")];
        let parse = |shader: &str, bindings: &[&str], params: &[(&str, &str)]| {
            Definition::parse(&definition_bytes(shader, 0, bindings, params)).unwrap()
        };
        let slope = ["diffuse", "diffuse2", "specular2"];
        for (shader, bindings, family, bits) in [
            ("environment.transparent", &slope[..1], 1, SKATE2_TRANSPARENT),
            ("decal.default", &slope[..1], 1, SKATE2_DECAL_ZBIAS),
            ("incandescent.backlitzbias", &slope[..1], 12, SKATE2_BACKLIT_ZBIAS),
            ("incandescent.incandescentzbias", &slope[..1], 12, 0),
            ("terrain.default", &slope[..], 1, SKATE2_TERRAIN),
            ("terrain.decal", &slope[..2], 3, SKATE2_TERRAIN),
            ("building.default", &slope[..2], 1, SKATE2_BUILDING),
        ] {
            let definition = parse(shader, bindings, pages);
            assert_eq!((definition.family, skate2_flags(&definition)), (family, SKATE2_FLAG | bits), "{shader}");
        }
        // A converter that stored Skate 3's fence family gets Skate 2's all the same.
        let fence = Definition::parse(&definition_bytes("environment.transparent", TRANSPARENT_ENVIRONMENT_FAMILY, &slope[..1], pages)).unwrap();
        assert_eq!(fence.family, 1);
        // Without its slope maps terrain keeps the fallback, and a Skate 3 page never takes these rules.
        assert_eq!(parse("terrain.default", &slope[..1], pages).family, 0);
        let skate3 = parse("environment.transparent", &slope[..1], &[("lightmap", "lightpage_0x1")]);
        assert_eq!((skate3.family, skate2_flags(&skate3)), (TRANSPARENT_ENVIRONMENT_FAMILY, 0));
        assert_eq!(parse("godray.spotlight", &slope[..1], &[]).family, GODRAY_FAMILY);
        let glare = parse("glare.default", &slope[..1], &[("glareScale", "3.0")]);
        assert_eq!((glare.family, glare.scalar("glareScale")), (GLARE_FAMILY, Some(3.)));
        assert_eq!(class_and_cutoff(false, false, false, GLARE_FAMILY), (RenderClass::Additive, 1. / 255.));
    }

    #[test]
    fn dynamic_object_materials_take_their_own_family() {
        let roles = ["diffuse", "normal", "specular", "detail"];
        for shader in ["dynamicobject.default", "dynamicobject.alphatest"] {
            // Packages exported before the converter knew the family stored 0.
            for stored in [0, DYNAMIC_OBJECT_FAMILY] {
                let bytes = definition_bytes(shader, stored, &roles, &[("detailNormalUVScale", "8")]);
                let definition = Definition::parse(&bytes).expect("parses");
                assert_eq!(definition.family, DYNAMIC_OBJECT_FAMILY, "{shader} stored {stored}");
                assert_eq!(definition.scalar("detailNormalUVScale"), Some(8.));
                assert!(definition.supported(&dynamic_object_tuning()));
            }
        }
        // Other families keep their stored value, and an unknown shader stays
        // unknown (and so falls back to family 1 in the table as before).
        let world = Definition::parse(&definition_bytes("environment.default", 1, &roles, &[])).unwrap();
        assert_eq!(world.family, 1);
        let unknown = Definition::parse(&definition_bytes("vehicle.default", 0, &roles, &[])).unwrap();
        assert_eq!(unknown.family, 0);
        assert!(!unknown.supported(&dynamic_object_tuning()));
    }

    #[test]
    fn dynamic_object_needs_the_retail_m_params_rows() {
        let bytes = definition_bytes("dynamicobject.default", 0, &["diffuse"], &[]);
        let definition = Definition::parse(&bytes).unwrap();
        // An install without the exported rows keeps the old family 1 fallback
        // rather than shading with invented constants.
        assert!(!definition.supported(&MaterialTuning::default()));
        let mut short = dynamic_object_tuning();
        short.rows.insert("dynamicobject.default".into(), vec![[0.4, 1., 0., 0.]]);
        assert!(!definition.supported(&short));
        assert!(definition.supported(&dynamic_object_tuning()));
    }

    #[test]
    fn dynamic_object_request_carries_m_params_and_detail_scale() {
        let bytes = definition_bytes(
            "dynamicobject.default",
            0,
            &["diffuse", "detail"],
            &[("detailNormalUVScale", "3")],
        );
        let definition = Definition::parse(&bytes).unwrap();
        let make = || skate_data::skate_map::Material {
            name: "prop".into(),
            flags: 0,
            friction: 0.5,
            restitution: 0.1,
            color: [1.; 3],
            roughness: 0.5,
            emissive: 0.,
            textures: [0; 5],
            indirect_strength: 0.,
            alpha_mode: 0,
            alpha_cutoff: 0.5,
            audio: 3,
            physics: 1,
            pattern: 0,
            depth_layer: None,
            retail_definition: Some(bytes.clone()),
        };
        let material = make();
        let map = SkateMap {
            version: 14,
            name: "props".into(),
            spawn: [0.; 3],
            heading: 0.,
            environment: vec![0.; 45],
            materials: vec![make()],
            textures: vec![],
            geometry: skate_data::skate_map::Geometry {
                vertices: vec![],
                indices: vec![],
                collision: vec![],
            },
            rails: vec![],
            doors: vec![],
            lights: vec![],
            routes: vec![],
            extensions: vec![],
        };
        let request = Request::new(
            &material,
            &definition,
            &dynamic_object_tuning(),
            &crate::retail_sky::SkyEnvironment::default(),
            &canonical_texture_ids(&map.textures),
            &map,
        );
        let p = &request.params;
        assert_eq!(p.mode.x, DYNAMIC_OBJECT_FAMILY as f32);
        assert_eq!(p.mode.z, -1., "opaque: no cutoff");
        assert_eq!(p.mode.w, 2.5, "same exposure baseline as the world");
        assert_eq!(p.surface.z, 3., "detailNormalUVScale from the material");
        // c14 / c15 exactly as authored: multiplier m_params[0].y, ambient
        // m_params[1].rgb, counter-light weight m_params[1].w.
        assert_eq!(p.water[0], Vec4::new(0.4, 1., 0., 0.));
        assert_eq!(p.water[1], Vec4::new(0.04, 0.04, 0.04, 0.));
        assert_eq!(p.water[2], Vec4::ZERO);
        assert_eq!(request.class, RenderClass::Opaque);
    }

    #[test]
    fn dynamic_object_branch_reads_its_data_not_literals() {
        let src = include_str!("retail_world.wgsl");
        let start = src.find("} else if fam == 15u {").expect("dynamicobject branch");
        let branch = &src[start..start + src[start..].find("    } else {").unwrap()];
        // Ambient and counter light from m_params[1]; no lightmap read.
        assert!(branch.contains("p.water[1].xyz") && branch.contains("p.water[1].w"));
        assert!(!branch.contains("sample_lightmap") && !branch.contains("baked"));
        // The dynamic shadow uses the same caster light as the world receivers,
        // and the world floor constant stays a lightmapped-receiver rule.
        assert!(branch.contains("fetch_directional_shadow") && branch.contains("& 5u)==5u"));
        assert!(!branch.contains("frame_state.shadow.rgb"));
        assert!(src.contains("if fam == 15u || (fam >= 50u && fam <= 52u) { fog_a *= p.water[0].y; }"));
        // Normal maps are sampled for this family.
        assert!(src.contains("(fam <= 6u || fam == 13u || fam == 15u || (fam >= 50u && fam <= 52u))"));
    }

    #[test]
    fn every_world_shadow_read_uses_the_shared_floor() {
        let src = include_str!("retail_world.wgsl");
        assert_eq!(src.matches("+frame_state.shadow.rgb").count(), 2, "lightmapped and water receivers");
        assert!(!src.contains("0.09,0.13,0.05"), "no per-family hard-coded floor");
    }

    /// A retail definition record with the shader name, stored family and
    /// diffuse / lightmap / specular bindings, no parameters.
    fn transparent_definition(shader: &str, family: u32) -> Vec<u8> {
        fn text(out: &mut Vec<u8>, value: &str) {
            out.extend_from_slice(&(value.len() as u32).to_le_bytes());
            out.extend_from_slice(value.as_bytes());
        }
        let mut out = vec![0u8; 16];
        text(&mut out, shader);
        for value in [family, 2, 3] {
            out.extend_from_slice(&value.to_le_bytes());
        }
        for (i, role) in ["diffuse", "lightmap", "specular"].into_iter().enumerate() {
            text(&mut out, role);
            for value in [i as u32 + 1, 0, 0, 0] {
                out.extend_from_slice(&value.to_le_bytes());
            }
        }
        out.extend_from_slice(&0u32.to_le_bytes());
        text(&mut out, "");
        out
    }

    #[test]
    fn transparent_environment_takes_its_own_family() {
        // Packages exported before the converter knew the family stored 0 and
        // drew chain-link fences as opaque family 1.
        for stored in [0, TRANSPARENT_ENVIRONMENT_FAMILY] {
            let bytes = transparent_definition("environment.transparent", stored);
            let definition = Definition::parse(&bytes).expect("parses");
            assert_eq!(definition.family, TRANSPARENT_ENVIRONMENT_FAMILY, "stored {stored}");
            assert!(definition.supported(&MaterialTuning::default()));
        }
        // Other shaders keep their stored family.
        let reflective = Definition::parse(&transparent_definition("environment.reflective_trans", 13)).unwrap();
        assert_eq!(reflective.family, 13);
        let unknown = Definition::parse(&transparent_definition("model_default", 0)).unwrap();
        assert_eq!(unknown.family, 0);
    }

    #[test]
    fn transparent_environment_shader_matches_retail() {
        let src = include_str!("retail_world.wgsl");
        // transparentenvironment_defaultPS 39, 43, 53: alpha-scaled light, alpha^2 out.
        assert!(src.contains("if fam == 13u || fam == 16u { lin = lml*d*select(a.a,1.0,plain); }"));
        assert!(src.contains("if (fam == 13u || fam == 16u) && !plain { alpha *= alpha; }"));
        assert!(src.contains("if fam >= 7u { alpha = a.a; }"));
        // Shadowed lightmap and the m_params multiplier like the other world families.
        assert!(src.contains("(fam<=8u || fam==13u || fam==16u || fam==17u)"));
        assert!(src.contains("if fam <= 8u || fam == 12u || fam == 13u || (fam >= 16u && fam <= 20u) { fog_a *= p.surface.w; }"));
        // No normal map read: the retail program fetches none.
        let normal_read = src.lines().find(|l| l.contains("sample_normal_map(slot,i.uv,g)")).unwrap();
        assert!(!normal_read.contains("16u"), "{normal_read}");
    }

    #[test]
    fn lightmapped_world_families_average_four_lightmap_taps() {
        // Every lightmapped environment/decal/reflective/transparent/water program
        // fetches tf3 at the (+-0.5, +-0.5) texel corners and scales the sum by 0.25.
        let bindings = include_str!("retail_material_bindings.wgsl");
        let body = bindings.split("fn sample_lightmap_box").nth(1).expect("box helper");
        let body = &body[..body.find("\n}").unwrap()];
        assert!(body.contains("0.5 / vec2<f32>(lightmap_dimensions(slot))"));
        assert_eq!(body.matches("sample_lightmap(slot, uv").count(), 4);
        assert!(body.contains("* 0.25"));
        let world = include_str!("retail_world.wgsl");
        assert!(world.contains(
            "if (fam >= 1u && fam <= 8u) || fam == 13u || fam == 16u || fam == 17u { lm = bindings::sample_lightmap_box(slot, i.uv_b); }"
        ));
        // Families 30 and 33 share the water lightmap fetch.
        assert!(world.contains("let wlm=bindings::sample_lightmap_box(slot,water_lm_uv);"));
        // Trees (9, 10) keep the single tap that tree_defaultPS takes.
        assert!(world.contains(
            "lin = d * max(lm*lm,vec3<f32>(frame_state.view_dot_light.y)) * frame_state.view_dot_light.x;"
        ));
    }

    #[test]
    fn view_dot_light_follows_the_camera_like_retail() {
        let params = ViewDotLightParams::default();
        // Recomp reading 2026-10-09: camera view direction -> logged .x.
        for (forward, logged) in [
            (Vec3::new(0.034, -0.594, 0.804), 0.3621),
            (Vec3::new(0.102, -0.806, 0.584), 0.4075),
            (Vec3::new(0.995, 0.083, 0.049), 0.5908),
        ] {
            let value = params.value(forward);
            assert!((value.x - logged).abs() < 1e-3, "{forward} -> {value}");
            assert_eq!((value.y, value.z, value.w), (0.02, 0.4, 0.));
        }
        // Setup data rows: light, (bias, scale), (tree floor, light floor).
        let rows = [[0.5, 0., -0.879, 0.], [0.5, 0.2, 0., 0.], [0.02, 0.4, 0., 0.]];
        assert_eq!(ViewDotLightParams::from_rows(&rows), Some(params));
        assert_eq!(ViewDotLightParams::from_rows(&rows[..2]), None);
    }

    #[test]
    fn advertisement_takes_its_own_family() {
        // Packages exported before the converter knew the shader stored 0.
        for stored in [0, ADVERTISEMENT_FAMILY] {
            let definition = Definition::parse(&transparent_definition("advertisement.default", stored)).unwrap();
            assert_eq!(definition.family, ADVERTISEMENT_FAMILY, "stored {stored}");
            assert!(definition.supported(&MaterialTuning::default()));
        }
        // advertisement_defaultPS: opaque state (blend state 0), so the class follows the material.
        assert_eq!(class_and_cutoff(false, false, false, ADVERTISEMENT_FAMILY), (RenderClass::Opaque, -1.));
        let world = include_str!("retail_world.wgsl");
        // Slot 33: no kd. Slots 36..41: the reduced output curve.
        assert!(world.contains("if fam == 17u { lml = max(lml,vec3<f32>(frame_state.view_dot_light.z)); kd = 1.0; }"));
        // Slot 34: m_params.y from the setup data, retail 0.35 when the install lacks the row.
        let mut tuning = MaterialTuning::default();
        assert_eq!(material_multiplier(ADVERTISEMENT_FAMILY, &tuning, "advertisement.default"), 0.35);
        tuning.rows.insert("advertisement.default".into(), vec![[0.4, 0.5, 0., 0.]]);
        assert_eq!(material_multiplier(ADVERTISEMENT_FAMILY, &tuning, "advertisement.default"), 0.5);
        assert_eq!(material_multiplier(1, &tuning, "environment.default"), 1.);
        let lit = MaterialTuning { rows: [("rendering.lit_scale".to_owned(), vec![[2.89, 0., 0., 0.]])].into(), ..Default::default() };
        assert_eq!(material_multiplier(1, &lit, "environment.default"), 2.89);
        // baseincandescent / videoscreen (family 12): m_params.y from the row.
        tuning.rows.insert("incandescent.videoscreen".into(), vec![[0., 0.25, 0., 0.]]);
        assert_eq!(material_multiplier(12, &tuning, "incandescent.videoscreen"), 0.25);
        assert_eq!(material_multiplier(12, &tuning, "incandescent.default"), 1.);
        let videoscreen = Definition::parse(&transparent_definition("incandescent.videoscreen", 0)).unwrap();
        assert_eq!(videoscreen.family, 12);
        assert!(include_str!("retail_world.wgsl").contains("if fam <= 8u || fam == 12u || fam == 13u || (fam >= 16u && fam <= 20u) { fog_a *= p.surface.w; }"));
        assert_eq!(FrameStateData::default().view_dot_light, Vec4::new(0.5, 0.02, 0.4, 0.));
        assert!(world.contains("if fam == 8u || fam == 17u { xe = min(xe,vec3<f32>(1.0)); }"));
    }

    #[test]
    fn incandescent_transparent_takes_its_own_family() {
        for stored in [0, INCANDESCENT_TRANSPARENT_FAMILY] {
            let definition = Definition::parse(&transparent_definition("incandescent.transparent", stored)).unwrap();
            assert_eq!(definition.family, INCANDESCENT_TRANSPARENT_FAMILY, "stored {stored}");
            assert!(definition.supported(&MaterialTuning::default()));
        }
        let world = include_str!("retail_world.wgsl");
        // transparentincandescent_defaultPS 3..4, 14: diffuse^2 * m_params, alpha = diffuse alpha.
        assert!(world.contains("} else if fam == 11u || fam == 12u || fam == 18u {"));
        assert!(world.contains("if fam == 18u { alpha = a.a; }"));
        assert!(world.contains("fam == 12u || fam == 13u || (fam >= 16u && fam <= 20u) { fog_a *= p.surface.w; }"));
    }

    #[test]
    fn traffic_lights_take_their_own_families() {
        for (shader, family) in [
            ("trafficlight.one", TRAFFIC_LIGHT_ONE_FAMILY),
            ("trafficlight.two", TRAFFIC_LIGHT_TWO_FAMILY),
        ] {
            for stored in [0, family] {
                let definition = Definition::parse(&transparent_definition(shader, stored)).unwrap();
                assert_eq!(definition.family, family, "{shader} stored {stored}");
                assert!(definition.supported(&MaterialTuning::default()));
            }
            // Blend state 26 is opaque; rasterizer state 0 does not cull.
            assert_eq!(class_and_cutoff(false, false, false, family), (RenderClass::OpaqueTwoSided, -1.));
        }
        // CRLF checkouts (git autocrlf on Windows) would break the multi-line match below.
        let world = include_str!("retail_world.wgsl").replace('\r', "");
        // Vertex programs: lamp slot floor(4 * uvA.z) (color.x), "on" UVs above 1.
        assert!(world.contains("let lamp=min(u32(floor(4.0*i.color.x)),3u);"));
        assert!(world.contains(
            "if frame_state.traffic_lights[fam-19u][lamp]>1.0 { diffuse_uv=i.uv_b; g_diffuse=g_b; }"
        ));
        // Pixel program slot 3: the diffuse is not squared.
        assert!(world.contains("} else if fam == 19u || fam == 20u {"));
        assert!(world.contains("        lin = a.rgb;\n        alpha = a.a;"));
        // Lamps are off until the light cycle writes the status rows.
        assert_eq!(FrameStateData::default().traffic_lights, [Vec4::ZERO; 2]);
    }

    #[test]
    fn animated_flag_takes_its_own_family() {
        let mut tuning = MaterialTuning::default();
        let definition = Definition::parse(&transparent_definition("animated.flag", 0)).unwrap();
        assert_eq!(definition.family, ANIMATED_FLAG_FAMILY);
        // Needs its three m_params rows from the setup data.
        assert!(!definition.supported(&tuning));
        tuning.rows.insert(
            "animated.flag".into(),
            vec![[0., 1., 0., 0.1], [10., 9., 5., 0.1], [1., 6., 5., 0.2]],
        );
        assert!(definition.supported(&tuning));
        assert_eq!(class_and_cutoff(true, false, false, ANIMATED_FLAG_FAMILY), (RenderClass::CutoutTwoSided, ALPHA_REF));
        let world = include_str!("retail_world.wgsl");
        let bindings = include_str!("retail_material_bindings.wgsl");
        // vertexanimate_defaultPS 5..8, 18; vertexanimate_defaultVS sway in both vertex stages.
        assert!(world.contains("lin = d*(lm*lm)*frame_state.view_dot_light.x;"));
        assert!(bindings.contains("fn flag_sway("));
        assert!(world.contains("bindings::flag_sway("));
        assert!(include_str!("retail_depth.wgsl").contains("bindings::flag_sway("));
    }

    #[test]
    fn traffic_light_cycle_matches_the_recomp_reading() {
        let (red, amber, green) = (
            Vec4::new(2., 0., 0., 0.),
            Vec4::new(0., 2., 0., 0.),
            Vec4::new(0., 0., 2., 2.),
        );
        let mut cycle = TrafficLightCycle::default();
        let total: f32 = cycle.phases.iter().map(|(d, _)| d).sum();
        assert_eq!(total, 17.);
        for (time, expected) in [
            (0., [green, red]),
            (6.9, [green, red]),
            (7.5, [amber, red]),
            (8.2, [red, red]),
            (8.6, [red, green]),
            (15.6, [red, amber]),
            (16.8, [red, red]),
            (17.1, [green, red]),
        ] {
            cycle.time = time;
            assert_eq!(cycle.status(), expected, "t = {time}");
        }
        // Lamps switch above 1.0 in the vertex programs; on is 2.0.
        assert!(cycle.status()[0].z > 1.);
    }
}
