//! The fisheye lens and vignette of NIS scenes (research b1077).
//!
//! Retail draws `postfx_basictex_fisheyePS` as the last pass to the screen while an ICE scene plays (the lesson
//! demos, Coach Frank, the Trick Guide), never in gameplay. The recomp's draw-time capture read c0 = (0, 0.25, 0, 0),
//! c1 = (0.72, 0.9, 1, 0), c2 = (0, 1, 0, 0), with `vignette_gradient` (512 x 2, miscboot.big globaltextures.rx2) on
//! slot 2. c1 (`f_Fisheye_Warp`) is set by PostFx_Update (827F3D20) from the `postfx` attribute record's three fields
//! (0.72, 0.9, 1), and while a scene plays it is m * those + (1 - m) * (0, 1, 0, 0), m the take's lens strength: the
//! FishEye channel's MULTIPLIER * 4.7619 while the take overrides it, else the resting 1 (the lesson scenes have no keys;
//! the film enders key 0, no lens). The shader, in the display's gamma space:
//!   q = uv - 0.5, d2 = |q|^2, r = |(q.x * 16/9, q.y)|, frame sampled at q * (c1.x d2^2 + c1.y) + 0.5,
//!   vignette = gradient(c0.x + 1 - r * c1.z, c1.x * d2), out = frame * (1 + (sat(vignette + c0.w) - 1) * c2.y).
//! Ours: one full-screen pass after the retail tone pass with the same math (`NisFisheyeLook`, retail defaults; a mod
//! may patch it through `sdk.graphics.nis_fisheye`).
use bevy::{
    asset::{RenderAssetUsages, embedded_asset},
    core_pipeline::{
        FullscreenShader,
        core_3d::graph::{Core3d, Node3d},
    },
    ecs::query::QueryItem,
    image::{CompressedImageFormats, ImageSampler, ImageType},
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_asset::RenderAssets,
        render_graph::{NodeRunError, RenderGraphContext, RenderGraphExt, RenderLabel, ViewNode, ViewNodeRunner},
        render_resource::{binding_types::*, *},
        renderer::RenderContext,
        texture::{FallbackImage, GpuImage},
        view::ViewTarget,
    },
};
use skate_mods::presentation::NisFisheyePatch;

/// The `postfx` attribute record PostFx_Update reads the warp from (827F3D20), and its three fields.
const POSTFX_RECORD: &str = "Hash_316A03931530B5E6";
const POSTFX_WARP: [&str; 3] = ["Hash_03D419B25E35E90C", "Hash_C83E225B09FC3D00", "Hash_D35E9A015DF6C989"];

/// Retail's staged constants (rows c0..c2 of the fisheye pass).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FisheyeValues {
    pub enabled: bool,
    /// c1.x: k = curve * d2^2 + zoom; also scales the vignette's v.
    pub curve: f32,
    /// c1.y.
    pub zoom: f32,
    /// c1.z: the gradient's u falls by this per unit of aspect radius.
    pub vignette_radius: f32,
    /// c0.x: added to the gradient's u.
    pub vignette_offset: f32,
    /// c0.w: added to the gradient sample before the saturate.
    pub vignette_lift: f32,
    /// c2.y.
    pub vignette_strength: f32,
}

impl Default for FisheyeValues {
    fn default() -> Self {
        Self { enabled: true, curve: 0.72, zoom: 0.9, vignette_radius: 1.0, vignette_offset: 0.0, vignette_lift: 0.0,
            vignette_strength: 1.0 }
    }
}

impl FisheyeValues {
    fn patched(mut self, p: &NisFisheyePatch) -> Self {
        let set = |v: &mut f32, p: Option<f32>| if let Some(p) = p { *v = p };
        if let Some(e) = p.enabled { self.enabled = e; }
        set(&mut self.curve, p.curve);
        set(&mut self.zoom, p.zoom);
        set(&mut self.vignette_radius, p.vignette_radius);
        set(&mut self.vignette_offset, p.vignette_offset);
        set(&mut self.vignette_lift, p.vignette_lift);
        set(&mut self.vignette_strength, p.vignette_strength);
        self
    }

    /// The warp at lens strength `m` (827F3D20): m * (curve, zoom, radius) + (1 - m) * (0, 1, 0).
    pub(crate) fn at_strength(mut self, m: f32) -> Self {
        self.curve *= m;
        self.zoom = self.zoom * m + (1.0 - m);
        self.vignette_radius *= m;
        self
    }

    /// The pass's three constant rows, in retail's register layout.
    pub(crate) fn rows(&self) -> [Vec4; 3] {
        [Vec4::new(self.vignette_offset, 0.25, 0.0, self.vignette_lift), Vec4::new(self.curve, self.zoom, self.vignette_radius, 0.0),
            Vec4::new(0.0, self.vignette_strength, 0.0, 0.0)]
    }

    /// Where the pass samples the frame for a screen position (0..1).
    pub(crate) fn source_uv(&self, uv: Vec2) -> Vec2 {
        let q = uv - 0.5;
        let d2 = q.length_squared();
        q * (self.curve * d2 * d2 + self.zoom) + 0.5
    }

    /// Where the pass samples the vignette gradient for a screen position (0..1).
    pub(crate) fn vignette_uv(&self, uv: Vec2) -> Vec2 {
        let q = uv - 0.5;
        let r = Vec2::new(q.x * 16.0 / 9.0, q.y).length();
        Vec2::new(self.vignette_offset + 1.0 - r * self.vignette_radius, self.curve * q.length_squared())
    }
}

/// Retail's values plus at most one mod's patch.
#[derive(Resource, Default, Debug)]
pub(crate) struct NisFisheyeLook {
    pub base: FisheyeValues,
    patched: Option<(String, NisFisheyePatch)>,
}

impl NisFisheyeLook {
    pub(crate) fn active(&self) -> FisheyeValues {
        self.patched.as_ref().map_or(self.base, |(_, p)| self.base.patched(p))
    }

    pub(crate) fn patched_by(&self) -> Option<&str> {
        self.patched.as_ref().map(|(owner, _)| owner.as_str())
    }

    /// `patch == None` releases the owner's patch.
    pub(crate) fn patch(&mut self, owner: &str, patch: Option<NisFisheyePatch>) -> Result<(), String> {
        if let Some(holder) = self.patched_by()
            && holder != owner
        {
            return Err(format!("the NIS fisheye is set by mod {holder}"));
        }
        self.patched = patch.map(|patch| (owner.to_owned(), patch));
        Ok(())
    }

    /// Mod disable / failure (`Some(id)`) or a full mod runtime reset (`None`).
    pub(crate) fn clear_owner(&mut self, owner: Option<&str>) {
        if owner.is_none_or(|o| self.patched_by() == Some(o)) {
            self.patched = None;
        }
    }

    /// `sdk.snapshot.nis_fisheye`.
    pub(crate) fn snapshot(&self) -> serde_json::Value {
        let v = self.active();
        serde_json::json!({"enabled": v.enabled, "curve": v.curve, "zoom": v.zoom, "vignette_radius": v.vignette_radius,
            "vignette_offset": v.vignette_offset, "vignette_lift": v.vignette_lift, "vignette_strength": v.vignette_strength,
            "owner": self.patched_by()})
    }
}

/// The NIS player's take on screen: its lens strength while the take overrides the FishEye channel (None: resting 1).
#[derive(Resource, Default, Debug)]
pub(crate) struct NisTakeLens(pub Option<f32>);

/// The lens this frame: `on` while the NIS player runs a scene.
#[derive(Resource, Clone, Debug, Default, ExtractResource)]
struct NisFisheye {
    on: bool,
    rows: [Vec4; 3],
    gradient: Option<Handle<Image>>,
}

/// The views the lens draws on (the gameplay camera, not the in-world video screens).
#[derive(Component, Clone, Copy, Default, ExtractComponent)]
pub(crate) struct NisFisheyeView;

#[derive(Resource)]
struct Gradient(Option<Handle<Image>>);

fn load_gradient(mut commands: Commands, config: Res<crate::config::Config>, mut images: ResMut<Assets<Image>>) {
    let path = config.asset_root.join("private/render/vignette_gradient.png");
    let image = std::fs::read(&path).map_err(|e| e.to_string()).and_then(|bytes| {
        // Raw values: retail samples the gradient without a gamma conversion and multiplies in gamma space.
        Image::from_buffer(&bytes, ImageType::MimeType("image/png"), CompressedImageFormats::NONE, false,
            ImageSampler::linear(), RenderAssetUsages::RENDER_WORLD)
        .map_err(|e| e.to_string())
    });
    let handle = match image {
        Ok(image) => Some(images.add(image)),
        Err(error) => {
            info!("NIS fisheye vignette disabled ({}): {error}", path.display());
            None
        }
    };
    commands.insert_resource(Gradient(handle));
}

/// The resting warp from the setup's `postfx` record (kept at retail's values when the install lacks it).
fn load_warp(look: &mut NisFisheyeLook, data: &skate_data::collections::Collections) {
    let read = |field: &str| data.float("postfx", POSTFX_RECORD, field);
    match (read(POSTFX_WARP[0]), read(POSTFX_WARP[1]), read(POSTFX_WARP[2])) {
        (Ok(curve), Ok(zoom), Ok(radius)) => {
            (look.base.curve, look.base.zoom, look.base.vignette_radius) = (curve, zoom, radius);
            info!("NIS fisheye warp from the postfx record: {curve} {zoom} {radius}");
        }
        (a, b, c) => info!("NIS fisheye warp: retail defaults ({:?})", [a.err(), b.err(), c.err()]),
    }
}

#[allow(clippy::too_many_arguments)]
fn update(mut look: ResMut<NisFisheyeLook>, take: Res<NisTakeLens>, gradient: Res<Gradient>, mut lens: ResMut<NisFisheye>,
    mut commands: Commands, physics: Option<Res<crate::physics::GamePhysics>>, mut warp_read: Local<bool>,
    cameras: Query<Entity, (With<crate::camera::GameplayCamera>, Without<NisFisheyeView>)>) {
    for camera in &cameras {
        commands.entity(camera).insert(NisFisheyeView);
    }
    if !*warp_read && let Some(physics) = physics {
        *warp_read = true;
        load_warp(look.bypass_change_detection(), physics.collections());
    }
    let strength = take.0.unwrap_or(1.0);
    let values = look.active().at_strength(strength);
    let on = values.enabled && crate::nis_player::playing();
    if on != lens.on {
        info!("NIS_FISHEYE {}", if on { format!("on {values:?}") } else { "off".into() });
    } else if on && take.is_changed() {
        info!("NIS_FISHEYE strength {strength:.3}");
    }
    lens.on = on;
    lens.rows = values.rows();
    if lens.gradient != gradient.0 {
        lens.gradient = gradient.0.clone();
    }
}

pub(crate) struct NisFisheyePlugin;

impl Plugin for NisFisheyePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "nis_fisheye.wgsl");
        app.init_resource::<NisFisheyeLook>().init_resource::<NisFisheye>().init_resource::<NisTakeLens>()
            .add_plugins((ExtractResourcePlugin::<NisFisheye>::default(), ExtractComponentPlugin::<NisFisheyeView>::default()))
            .add_systems(Startup, load_gradient)
            .add_systems(PostUpdate, update.run_if(resource_exists::<Gradient>));
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.add_systems(RenderStartup, initialize)
                .add_render_graph_node::<ViewNodeRunner<FisheyeNode>>(Core3d, FisheyeLabel)
                .add_render_graph_edges(Core3d, (crate::retail_exposure::ExposureLabel, FisheyeLabel, Node3d::EndMainPassPostProcessing));
        }
    }
}

#[derive(Resource)]
struct Pipeline {
    layout: BindGroupLayoutDescriptor,
    /// HDR and LDR views (maps without retail data have no `Hdr`).
    pipelines: [CachedRenderPipelineId; 2],
    sampler: Sampler,
}

fn initialize(mut commands: Commands, cache: Res<PipelineCache>, assets: Res<AssetServer>,
    fullscreen: Res<FullscreenShader>, device: Res<bevy::render::renderer::RenderDevice>) {
    let layout = BindGroupLayoutDescriptor::new("nis fisheye", &BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, (
        texture_2d(TextureSampleType::Float { filterable: true }),
        texture_2d(TextureSampleType::Float { filterable: true }),
        sampler(SamplerBindingType::Filtering),
        uniform_buffer::<[Vec4; 3]>(false),
    )));
    let queue = |format| cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("nis fisheye".into()),
        layout: vec![layout.clone()],
        vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState {
            shader: assets.load(bevy::asset::AssetPath::from(bevy::asset::embedded_path!("nis_fisheye.wgsl")).with_source("embedded")),
            targets: vec![Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL })],
            ..default()
        }),
        ..default()
    });
    let pipelines = [queue(ViewTarget::TEXTURE_FORMAT_HDR), queue(<TextureFormat as bevy::image::BevyDefault>::bevy_default())];
    let sampler = device.create_sampler(&SamplerDescriptor {
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        address_mode_u: AddressMode::ClampToEdge,
        address_mode_v: AddressMode::ClampToEdge,
        ..default()
    });
    commands.insert_resource(Pipeline { layout, pipelines, sampler });
}

#[derive(Debug, Hash, PartialEq, Eq, Clone, RenderLabel)]
struct FisheyeLabel;

#[derive(Default)]
struct FisheyeNode;

impl ViewNode for FisheyeNode {
    type ViewQuery = (&'static ViewTarget, &'static NisFisheyeView);

    fn run<'w>(&self, _: &mut RenderGraphContext, context: &mut RenderContext, (target, _): QueryItem<Self::ViewQuery>,
        world: &'w World) -> Result<(), NodeRunError> {
        let lens = world.resource::<NisFisheye>();
        if !lens.on {
            return Ok(());
        }
        let Some(p) = world.get_resource::<Pipeline>() else { return Ok(()) };
        let cache = world.resource::<PipelineCache>();
        let Some(pipeline) = cache.get_render_pipeline(p.pipelines[usize::from(!target.is_hdr())]) else { return Ok(()) };
        // No exported gradient: the fallback white leaves the frame unshaded (only the warp).
        let gradient = lens.gradient.as_ref().and_then(|h| world.resource::<RenderAssets<GpuImage>>().get(h));
        let gradient_view = gradient.map_or(&world.resource::<FallbackImage>().d2.texture_view, |g| &g.texture_view);
        let bytes: Vec<u8> = lens.rows.iter().flat_map(|v| v.to_array()).flat_map(f32::to_le_bytes).collect();
        let device = context.render_device();
        let buffer = device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("nis fisheye params"), contents: &bytes, usage: BufferUsages::UNIFORM,
        });
        let post = target.post_process_write();
        let group = device.create_bind_group("nis fisheye", &cache.get_bind_group_layout(&p.layout),
            &BindGroupEntries::sequential((post.source, gradient_view, &p.sampler, buffer.as_entire_binding())));
        let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("nis fisheye"),
            color_attachments: &[Some(RenderPassColorAttachment { view: post.destination, depth_slice: None, resolve_target: None,
                ops: Operations::default() })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_render_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retail_values_warp_outward_and_shade_the_corners() {
        let v = FisheyeValues::default();
        assert_eq!(v.rows(), [Vec4::new(0.0, 0.25, 0.0, 0.0), Vec4::new(0.72, 0.9, 1.0, 0.0), Vec4::new(0.0, 1.0, 0.0, 0.0)]);
        assert_eq!(v.source_uv(Vec2::splat(0.5)), Vec2::splat(0.5), "the center stays put");
        let mid = v.source_uv(Vec2::new(0.75, 0.5));
        assert!((mid.x - (0.5 + 0.25 * (0.72 * 0.0625f32.powi(2) + 0.9))).abs() < 1e-6, "zoomed in near the center: {mid}");
        let corner = v.source_uv(Vec2::ZERO);
        assert!(corner.x < 0.0 && corner.y < 0.0, "the corners sample outside the frame (k = 1.08): {corner}");
        let center = v.vignette_uv(Vec2::splat(0.5));
        assert_eq!(center, Vec2::new(1.0, 0.0), "the center reads the white end of the gradient");
        let far = v.vignette_uv(Vec2::ZERO);
        assert!(far.x < 0.0 && (far.y - 0.36).abs() < 1e-6, "the corners read the dark end: {far}");
    }

    #[test]
    fn a_takes_strength_blends_the_warp_toward_no_lens() {
        let v = FisheyeValues::default();
        assert_eq!(v.at_strength(1.0), v, "the resting strength keeps the record's warp");
        let off = v.at_strength(0.0);
        assert_eq!(off.rows()[1], Vec4::new(0.0, 1.0, 0.0, 0.0), "strength 0 (the film enders): no warp");
        assert_eq!(off.source_uv(Vec2::ZERO), Vec2::ZERO);
        assert_eq!(off.vignette_uv(Vec2::ZERO), Vec2::new(1.0, 0.0), "and the vignette reads white everywhere");
        // A race start take keys MULTIPLIER 36 / 256: about two thirds of the lens.
        let m = 36.0 / 256.0 * skate_data::ice_camera::FISHEYE_MULTIPLIER_SCALE;
        let race = v.at_strength(m).rows()[1];
        assert!((race.x - 0.72 * m).abs() < 1e-6 && (race.y - (0.9 * m + 1.0 - m)).abs() < 1e-6 && (race.z - m).abs() < 1e-6);
    }

    #[test]
    fn one_mod_patches_and_disable_restores_retail() {
        let mut look = NisFisheyeLook::default();
        look.patch("a", Some(NisFisheyePatch { zoom: Some(1.0), vignette_strength: Some(0.0), ..default() })).unwrap();
        assert_eq!((look.active().zoom, look.active().vignette_strength, look.active().curve), (1.0, 0.0, 0.72));
        assert!(look.patch("b", Some(NisFisheyePatch::default())).is_err(), "one mod at a time");
        look.clear_owner(Some("b"));
        assert_eq!(look.patched_by(), Some("a"));
        look.clear_owner(Some("a"));
        assert_eq!(look.active(), FisheyeValues::default());
    }
}
