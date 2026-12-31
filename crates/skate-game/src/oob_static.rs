//! The out-of-bounds static (retail `Effects.StartEffect(eChallengeEffect.OOB, seconds)`): grows from nothing to full
//! over the given time, then goes away; `ResetEffect` drops it at once. A post pass on the gameplay camera, under the
//! HUD. Doc 42 "Out-of-bounds static".

use crate::pause_man::{world_steps, ThePauseMan};
use crate::session_marker::noise::Noise;
use bevy::{
    asset::{AssetPath, RenderAssetUsages, embedded_asset, embedded_path},
    core_pipeline::{
        FullscreenShader,
        core_3d::graph::{Core3d, Node3d},
    },
    ecs::query::QueryItem,
    image::{BevyDefault, ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::{
        Render, RenderApp, RenderStartup, RenderSystems,
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_asset::RenderAssets,
        render_graph::{NodeRunError, RenderGraphContext, RenderGraphExt, RenderLabel, ViewNode, ViewNodeRunner},
        render_resource::{binding_types::*, *},
        renderer::{RenderContext, RenderDevice, RenderQueue},
        texture::GpuImage,
        view::ViewTarget,
    },
    ui_render::graph::NodeUi,
};

/// Steps made up at most in one frame after a hitch.
const MAX_STEPS: u32 = 16;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct OobStatic {
    ramp: Option<(f32, f32)>,
}

impl OobStatic {
    pub fn start(&mut self, seconds: f32) {
        self.ramp = Some((0.0, seconds.max(f32::EPSILON)));
    }

    pub fn reset(&mut self) {
        self.ramp = None;
    }

    pub fn active(&self) -> bool {
        self.ramp.is_some()
    }

    pub fn amount(&self) -> f32 {
        self.ramp.map_or(0.0, |(elapsed, total)| (elapsed / total).clamp(0.0, 1.0))
    }

    pub fn advance(&mut self, seconds: f32) {
        if let Some((elapsed, total)) = self.ramp.as_mut() {
            *elapsed += seconds;
            if *elapsed >= *total {
                self.ramp = None;
            }
        }
    }
}

/// The look of the static, retail's values by default (doc 42 "The look"); mods: tuning domain `oob_static`.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct StaticLook {
    pub enabled: bool,
    pub texture_size: u32,
    /// A random byte above this makes a channel white.
    pub threshold: u8,
    pub steps_per_second: f32,
    pub phase_steps: [f32; 2],
    /// Noise repeats across and down the screen, per layer.
    pub tilings: [[f32; 2]; 2],
    pub gain: f32,
    pub offset: f32,
}

impl Default for StaticLook {
    fn default() -> Self {
        Self {
            enabled: true,
            texture_size: 64,
            threshold: 128,
            steps_per_second: 30.0,
            phase_steps: [0.045, 0.06],
            tilings: [[10.0, 5.625], [11.0, 6.625]],
            gain: 2.0,
            offset: -2.0,
        }
    }
}

impl StaticLook {
    /// 827EDE58: the strength is 0 while the world is paused.
    fn shown(&self, amount: f32, paused: bool) -> bool {
        self.enabled && !paused && amount > 0.0
    }

    /// The values the noise texture is built from.
    fn texture_key(&self) -> (u32, u8) {
        (self.texture_size, self.threshold)
    }

    fn image(&self) -> Image {
        let size = self.texture_size.max(1);
        let mut image = Image::new(Extent3d { width: size, height: size, depth_or_array_layers: 1 }, TextureDimension::D2,
            Noise::default().texture_with(size, self.threshold), TextureFormat::Rgba8Unorm, RenderAssetUsages::default());
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            address_mode_v: ImageAddressMode::Repeat,
            ..ImageSamplerDescriptor::linear()
        });
        image
    }

    fn params(&self, noise: &Noise, amount: f32) -> Params {
        let [first, second] = noise.phases.map(Noise::weights);
        let [a, b] = self.tilings;
        Params {
            scroll: Vec4::from_array(noise.scroll),
            first: Vec4::from_array(first),
            second: Vec4::from_array(second),
            tiling: Vec4::new(a[0], a[1], b[0], b[1]),
            level: Vec4::new(amount, self.gain, self.offset, 0.0),
        }
    }
}

/// The pattern's place in the noise stream, stepped on the clock.
#[derive(Resource, Default)]
struct Pattern {
    noise: Noise,
    pending: f32,
}

impl Pattern {
    fn advance(&mut self, look: &StaticLook, seconds: f32) {
        self.pending += seconds * look.steps_per_second.max(0.0);
        let due = self.pending.floor();
        self.pending -= due;
        for _ in 0..(due as u32).min(MAX_STEPS) {
            self.noise.advance_by(look.phase_steps);
        }
    }
}

/// Layout of `Params` in oob_static.wgsl.
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
struct Params {
    scroll: Vec4,
    first: Vec4,
    second: Vec4,
    tiling: Vec4,
    level: Vec4,
}

/// What the pass draws this frame; no `params` = hidden, the pass does nothing.
#[derive(Resource, Clone, Default, ExtractResource)]
struct Draw {
    params: Option<Params>,
    noise: Option<Handle<Image>>,
}

/// The views the static draws on (the gameplay camera, not the video screens, photos or mod captures).
#[derive(Component, Clone, Copy, Default, ExtractComponent)]
struct StaticView;

pub fn register(app: &mut App) {
    embedded_asset!(app, "oob_static.wgsl");
    app.init_resource::<OobStatic>()
        .init_resource::<StaticLook>()
        .init_resource::<Pattern>()
        .init_resource::<Draw>()
        .add_plugins((ExtractResourcePlugin::<Draw>::default(), ExtractComponentPlugin::<StaticView>::default()))
        .add_systems(Update, (mark_camera, draw));
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(RenderStartup, initialize).add_systems(Render, upload.in_set(RenderSystems::PrepareResources));
        place(render.world_mut());
    }
}

/// After every picture pass (tone, lens, menu blur), before the UI.
fn place(render: &mut World) {
    render.add_render_graph_node::<ViewNodeRunner<StaticNode>>(Core3d, StaticLabel)
        .add_render_graph_edges(Core3d, (Node3d::EndMainPassPostProcessing, StaticLabel, NodeUi::UiPass));
}

fn mark_camera(mut commands: Commands, cameras: Query<Entity, (With<crate::camera::GameplayCamera>, Without<StaticView>)>) {
    for camera in &cameras {
        commands.entity(camera).insert(StaticView);
    }
}

fn draw(time: Res<Time<Virtual>>, pause: Option<Res<ThePauseMan>>, mut oob: ResMut<OobStatic>, look: Res<StaticLook>, mut pattern: ResMut<Pattern>,
    mut images: ResMut<Assets<Image>>, mut draw: ResMut<Draw>, mut built: Local<Option<(u32, u8)>>) {
    let paused = time.is_paused() || !world_steps(pause.as_deref());
    if oob.active() && !paused {
        oob.advance(time.delta_secs());
    }
    let amount = oob.amount();
    if *built != Some(look.texture_key()) {
        draw.noise = Some(images.add(look.image()));
        *built = Some(look.texture_key());
    }
    if !look.shown(amount, paused) {
        if draw.params.is_some() {
            draw.params = None;
        }
        return;
    }
    pattern.advance(&look, time.delta_secs());
    draw.params = Some(look.params(&pattern.noise, amount));
}

#[derive(Resource)]
struct Pipeline {
    layout: BindGroupLayoutDescriptor,
    /// HDR and LDR views (maps without retail data have no `Hdr`).
    pipelines: [CachedRenderPipelineId; 2],
    params: UniformBuffer<Params>,
}

fn initialize(mut commands: Commands, cache: Res<PipelineCache>, assets: Res<AssetServer>, fullscreen: Res<FullscreenShader>) {
    let layout = BindGroupLayoutDescriptor::new("oob static", &BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, (
        texture_2d(TextureSampleType::Float { filterable: true }),
        texture_2d(TextureSampleType::Float { filterable: true }),
        sampler(SamplerBindingType::Filtering),
        uniform_buffer::<Params>(false),
    )));
    let queue = |format| cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("oob static".into()),
        layout: vec![layout.clone()],
        vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState {
            shader: assets.load(AssetPath::from(embedded_path!("oob_static.wgsl")).with_source("embedded")),
            targets: vec![Some(ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL })],
            ..default()
        }),
        ..default()
    });
    let pipelines = [queue(ViewTarget::TEXTURE_FORMAT_HDR), queue(TextureFormat::bevy_default())];
    commands.insert_resource(Pipeline { layout, pipelines, params: UniformBuffer::default() });
}

fn upload(draw: Res<Draw>, mut pipeline: ResMut<Pipeline>, device: Res<RenderDevice>, queue: Res<RenderQueue>) {
    if let Some(params) = draw.params {
        pipeline.params.set(params);
        pipeline.params.write_buffer(&device, &queue);
    }
}

#[derive(Debug, Hash, PartialEq, Eq, Clone, RenderLabel)]
struct StaticLabel;

#[derive(Default)]
struct StaticNode;

impl ViewNode for StaticNode {
    type ViewQuery = (&'static ViewTarget, &'static StaticView);

    fn run<'w>(&self, _: &mut RenderGraphContext, context: &mut RenderContext, (target, _): QueryItem<Self::ViewQuery>,
        world: &'w World) -> Result<(), NodeRunError> {
        let draw = world.resource::<Draw>();
        if draw.params.is_none() {
            return Ok(());
        }
        let Some(p) = world.get_resource::<Pipeline>() else { return Ok(()) };
        let cache = world.resource::<PipelineCache>();
        let noise = draw.noise.as_ref().and_then(|h| world.resource::<RenderAssets<GpuImage>>().get(h));
        let (Some(pipeline), Some(noise), Some(params)) =
            (cache.get_render_pipeline(p.pipelines[usize::from(!target.is_hdr())]), noise, p.params.binding()) else { return Ok(()) };
        // Past this point the pass must draw: post_process_write swaps the view's textures.
        let post = target.post_process_write();
        let group = context.render_device().create_bind_group("oob static", &cache.get_bind_group_layout(&p.layout),
            &BindGroupEntries::sequential((post.source, &noise.texture_view, &noise.sampler, params)));
        let mut pass = context.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("oob static"),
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
    fn the_static_grows_over_its_time_then_goes_away() {
        let mut oob = OobStatic::default();
        assert_eq!(oob.amount(), 0.0);
        oob.start(5.0);
        oob.advance(2.5);
        assert!((oob.amount() - 0.5).abs() < 1e-6);
        oob.advance(2.4);
        assert!(oob.amount() > 0.97);
        oob.advance(0.2);
        assert!(!oob.active());
        assert_eq!(oob.amount(), 0.0);
    }

    #[test]
    fn a_reset_drops_the_static_at_once() {
        let mut oob = OobStatic::default();
        oob.start(5.0);
        oob.advance(1.0);
        oob.reset();
        assert_eq!(oob.amount(), 0.0);
    }

    #[test]
    fn the_static_hides_while_paused_or_switched_off() {
        let look = StaticLook::default();
        assert!(look.shown(0.5, false));
        assert!(!look.shown(0.5, true));
        assert!(!look.shown(0.0, false));
        assert!(!StaticLook { enabled: false, ..look }.shown(0.5, false));
    }

    #[test]
    fn the_noise_texture_has_retails_distribution_and_is_repeatable() {
        let look = StaticLook::default();
        let texels = look.image().data.expect("texels");
        assert_eq!(texels.len(), 64 * 64 * 4);
        assert_eq!(texels, Noise::default().texture(), "the session marker's texture");
        assert!(texels.iter().all(|&v| v == 0 || v == 255));
        // 127 of the 256 byte values are above 128.
        for channel in 0..4 {
            let white = texels.iter().skip(channel).step_by(4).filter(|&&v| v == 255).count();
            assert!((white as f64 / 4096.0 - 127.0 / 256.0).abs() < 0.04, "channel {channel}: {white}");
        }
    }

    #[test]
    fn the_phases_follow_the_clock_and_crossfade_neighboring_channels() {
        let look = StaticLook::default();
        // 1.01 s is 30 steps at any frame rate: 1.35 and 1.8.
        for frames in [25, 60, 240] {
            let mut pattern = Pattern::default();
            for _ in 0..frames {
                pattern.advance(&look, 1.01 / frames as f32);
            }
            let [a, b] = pattern.noise.phases;
            assert!((a - 1.35).abs() < 1e-4 && (b - 1.8).abs() < 1e-4, "{frames} frames: {a} {b}");
        }
        for (phase, expected) in [
            (0.25, [0.75, 0.25, 0.0, 0.0]),
            (1.25, [0.0, 0.75, 0.25, 0.0]),
            (2.25, [0.0, 0.0, 0.75, 0.25]),
            (3.25, [0.25, 0.0, 0.0, 0.75]),
        ] {
            assert_eq!(Noise::weights(phase), expected);
        }
    }

    #[test]
    fn the_scroll_changes_every_step_and_not_between_steps() {
        let look = StaticLook::default();
        let mut pattern = Pattern::default();
        pattern.advance(&look, 0.034);
        let first = pattern.noise.scroll;
        pattern.advance(&look, 0.01);
        assert_eq!(pattern.noise.scroll, first);
        pattern.advance(&look, 0.03);
        assert_ne!(pattern.noise.scroll, first);
        assert!(pattern.noise.scroll.iter().all(|v| (0.0..1.0).contains(v)));
    }

    fn to_gamma(l: f32) -> f32 {
        if l > 0.0031308 { 1.055 * l.powf(1.0 / 2.4) - 0.055 } else { l * 12.92 }
    }

    fn to_linear(g: f32) -> f32 {
        if g > 0.04045 { ((g + 0.055) / 1.055).powf(2.4) } else { g / 12.92 }
    }

    /// The mix of oob_static.wgsl, linear scene in and linear color out.
    fn mixed(scene: f32, speck: f32, amount: f32) -> f32 {
        let s = amount.clamp(0.0, 1.0);
        to_linear(to_gamma(scene.clamp(0.0, 1.0)) * (1.0 - s) + speck * s)
    }

    #[test]
    fn the_static_mixes_display_values() {
        let shader = include_str!("oob_static.wgsl");
        for line in ["let s = saturate(params.level.x);", "let color = to_gamma(saturate(scene.rgb)) * (1.0 - s) + speck * s;",
            "return vec4<f32>(to_linear(color), scene.a);"] {
            assert!(shader.contains(line), "`mixed` no longer matches the shader: {line}");
        }
        for display in [0.0, 0.02, 0.25, 0.5, 1.0] {
            for speck in [0.0, 0.3, 1.0] {
                for s in [0.0, 0.25, 0.5, 1.0] {
                    let shown = to_gamma(mixed(to_linear(display), speck, s));
                    assert!((shown - (display * (1.0 - s) + speck * s)).abs() < 1e-4, "{display} {speck} {s}: {shown}");
                }
            }
        }
        assert!((to_gamma(mixed(to_linear(0.5), 1.0, 0.5)) - 0.75).abs() < 1e-4, "a bright speck over mid gray, halfway");
        assert!((mixed(0.2, 1.0, 1.5) - 1.0).abs() < 1e-4, "the strength stops at 1");
    }

    #[test]
    fn the_pass_draws_only_while_the_static_shows() {
        let mut app = App::new();
        app.init_resource::<Time<Virtual>>().init_resource::<Assets<Image>>().init_resource::<OobStatic>().init_resource::<StaticLook>()
            .init_resource::<Pattern>().init_resource::<Draw>().add_systems(Update, draw);
        let step = |app: &mut App, seconds: f32| {
            app.world_mut().resource_mut::<Time<Virtual>>().advance_by(std::time::Duration::from_secs_f32(seconds));
            app.update();
            app.world().resource::<Draw>().clone()
        };
        let hidden = step(&mut app, 1.0);
        assert!(hidden.params.is_none() && hidden.noise.is_some());
        app.world_mut().resource_mut::<OobStatic>().start(5.0);
        let shown = step(&mut app, 1.0);
        assert!((shown.params.expect("shown").level.x - 0.2).abs() < 1e-5);
        assert_eq!(shown.noise, hidden.noise, "the texture is kept");
        app.world_mut().resource_mut::<Time<Virtual>>().pause();
        app.update();
        assert!(app.world().resource::<Draw>().params.is_none(), "hidden while paused");
        app.world_mut().resource_mut::<Time<Virtual>>().unpause();
        app.world_mut().resource_mut::<StaticLook>().threshold = 200;
        let rebuilt = step(&mut app, 1.0);
        assert!(rebuilt.params.is_some());
        assert_ne!(rebuilt.noise, hidden.noise, "a new threshold rebuilds the texture");
        assert!(step(&mut app, 5.0).params.is_none(), "over");
    }

    #[test]
    fn only_the_gameplay_camera_gets_the_static() {
        let mut app = App::new();
        app.add_systems(Update, mark_camera);
        let gameplay = app.world_mut().spawn((crate::camera::GameplayCamera, Camera3d::default())).id();
        let other = app.world_mut().spawn(Camera3d::default()).id();
        app.update();
        assert!(app.world().entity(gameplay).contains::<StaticView>());
        assert!(!app.world().entity(other).contains::<StaticView>());
    }

    #[test]
    fn the_pass_runs_after_the_picture_and_before_the_ui() {
        use bevy::render::render_graph::{EmptyNode, RenderGraph};
        let mut world = World::new();
        world.init_resource::<RenderGraph>();
        world.add_render_sub_graph(Core3d)
            .add_render_graph_node::<EmptyNode>(Core3d, Node3d::EndMainPassPostProcessing)
            .add_render_graph_node::<EmptyNode>(Core3d, NodeUi::UiPass);
        place(&mut world);
        let graph = world.resource::<RenderGraph>().get_sub_graph(Core3d).expect("core 3d");
        let before: Vec<_> = graph.iter_node_inputs(StaticLabel).unwrap().map(|(_, n)| n.label).collect();
        let after: Vec<_> = graph.iter_node_outputs(StaticLabel).unwrap().map(|(_, n)| n.label).collect();
        assert_eq!(before, [Node3d::EndMainPassPostProcessing.intern()]);
        assert_eq!(after, [NodeUi::UiPass.intern()]);
    }

    #[test]
    fn the_static_shader_validates() {
        use naga_oil::compose::{ComposableModuleDescriptor, Composer, NagaModuleDescriptor};
        let mut composer = Composer::default().with_capabilities(naga::valid::Capabilities::all());
        if let Err(e) = composer.add_composable_module(ComposableModuleDescriptor {
            source: include_str!("../../../vendor/bevy_core_pipeline/src/fullscreen_vertex_shader/fullscreen.wgsl"),
            file_path: "fullscreen.wgsl",
            ..Default::default()
        }) {
            panic!("{}", e.emit_to_string(&composer));
        }
        let module = composer
            .make_naga_module(NagaModuleDescriptor {
                source: include_str!("oob_static.wgsl"),
                file_path: "oob_static.wgsl",
                ..Default::default()
            })
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&composer)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module)
            .unwrap();
        let uniform = module.global_variables.iter().map(|(_, v)| v)
            .find(|v| v.binding.as_ref().is_some_and(|b| b.group == 0 && b.binding == 3)).expect("params");
        let naga::TypeInner::Struct { span, .. } = module.types[uniform.ty].inner else { panic!("params is a struct") };
        assert_eq!(u64::from(span), Params::min_size().get());
    }
}
