//! Retail bloom: threshold to quarter size, Gaussian blurs, combine, ghosts, added by the tone pass.
//! docs/hails-additions/55-bloom.md
use bevy::{
    prelude::*,
    render::{
        extract_resource::ExtractResource,
        render_resource::{binding_types::*, *},
        renderer::{RenderContext, RenderDevice},
    },
};
use std::sync::Mutex;

use crate::area_grading::{AREA_GHOSTS, AreaBloom, AreaLive};

/// The bloom values: the disc's post_fx `bloom` and `flare` rows by default (`render-parameters.json`); mods change
/// them through `sdk.world.set_tuning('bloom', ...)`. Without the rows the bloom stays off.
#[derive(Resource, Clone, Debug, PartialEq)]
pub(crate) struct BloomSettings {
    pub enabled: bool,
    pub threshold: f32,
    pub saturation: f32,
    /// f_BloomMultiply xyz: combine gain of level 1, gain of level 2 (blur and combine), gain of level 3's blur.
    pub gains: Vec3,
    /// Ghost color (rgb) and scale (w).
    pub ghosts: [Vec4; 6],
    /// mgr+0xC3C, 0 in plain play; above 0 the blurs bend toward a zoom blur and the ghosts fade.
    pub c: f32,
    /// The gain of the level 2 blur alone, `gains.y` when None (an area's bloom has one of its own).
    pub level2_blur_gain: Option<f32>,
    /// An area's bloom (area_grading.rs) may turn the bloom on: not with `SKATE_BLOOM=0` or a mod's `enabled = false`.
    pub area_allowed: bool,
}

impl Default for BloomSettings {
    fn default() -> Self {
        Self { enabled: false, threshold: 0.4, saturation: 0.0, gains: Vec3::new(3.0, 0.1, 0.5), ghosts: [Vec4::ZERO; 6], c: 0.0, level2_blur_gain: None, area_allowed: true }
    }
}

impl BloomSettings {
    pub(crate) fn from_rows(bloom: Option<&[[f32; 4]]>, flare: Option<&[[f32; 4]]>) -> Self {
        let mut s = Self::default();
        let on = std::env::var("SKATE_BLOOM").map_or(true, |v| v != "0");
        s.area_allowed = on;
        let Some([a, b]) = bloom else { return s };
        s.threshold = a[2];
        s.saturation = a[3];
        s.gains = Vec3::new(b[0], b[1], b[2]);
        if let Some(rows) = flare.filter(|r| r.len() == 6) {
            for (g, r) in s.ghosts.iter_mut().zip(rows) {
                *g = Vec4::from_array(*r);
            }
        }
        s.enabled = on;
        s
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Row {
    Success,
    Failure,
}

/// The running success / failure look and its curve weight (827F5450; set by `colour_matrix::update_grade`).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct BloomLook(pub Option<(Row, f32)>);

/// post_fx `bloom_success` / `bloom_failure`: threshold, saturation and gains.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub(crate) struct BloomRows {
    success: Option<(f32, f32, Vec3)>,
    failure: Option<(f32, f32, Vec3)>,
}

/// This frame's values, as drawn.
#[derive(Resource, Clone, Debug, Default, PartialEq, ExtractResource)]
pub(crate) struct BloomLive(pub BloomSettings);

/// 827F5450's look branches: threshold and saturation lerp by the weight; the gains are the look row's for as long as
/// the look runs, whatever the weight. Gains a mod changed stay.
fn faded(settings: &BloomSettings, base: &BloomSettings, fade: Option<f32>, success: Option<(f32, f32, Vec3)>) -> BloomSettings {
    let mut s = settings.clone();
    if let (Some(w), Some((threshold, saturation, gains))) = (fade, success) {
        s.threshold += (threshold - s.threshold) * w;
        s.saturation += (saturation - s.saturation) * w;
        if settings.gains == base.gains {
            s.gains = gains;
            s.level2_blur_gain = None;
        }
    }
    s
}

/// The values with an area's bloom in place of the map's row. Values a mod changed stay.
fn in_area(settings: &BloomSettings, base: &BloomSettings, area: Option<&AreaBloom>) -> BloomSettings {
    let mut s = settings.clone();
    let Some(area) = area.filter(|_| settings.area_allowed) else { return s };
    s.enabled = true;
    if settings.threshold == base.threshold {
        s.threshold = area.threshold;
    }
    if settings.saturation == base.saturation {
        s.saturation = area.saturation - 1.0;
    }
    if settings.gains == base.gains {
        s.gains = Vec3::new(area.level0, area.level1, base.gains.z);
        s.level2_blur_gain = Some(1.0);
    }
    if settings.ghosts == base.ghosts {
        s.ghosts = AREA_GHOSTS;
    }
    s
}

/// The bloom channels of a camera scene (render globals +0x7C94, +0x7C98, +0x7D5C). The defaults are the base block's
/// (827A73C8), which a take without the override falls back to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SceneBloom {
    pub threshold: f32,
    pub intensity: f32,
    pub radial_blur: f32,
}

impl Default for SceneBloom {
    fn default() -> Self {
        Self { threshold: 1.4, intensity: 0.5, radial_blur: 0.0 }
    }
}

/// Set while the NIS player runs a scene (nis_player.rs); None in play.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct NisBloom(pub Option<SceneBloom>);

/// 827F3D20's camera scene block, after 827F5450: it replaces what the record and the looks gave. Values a mod
/// changed stay.
fn in_scene(mut s: BloomSettings, settings: &BloomSettings, base: &BloomSettings, scene: Option<SceneBloom>) -> BloomSettings {
    let Some(scene) = scene else { return s };
    let c = scene.radial_blur;
    if settings.threshold == base.threshold {
        s.threshold = scene.threshold * 0.5;
    }
    if settings.saturation == base.saturation {
        s.saturation = 1.0;
    }
    if settings.gains == base.gains {
        s.gains = Vec3::new(scene.intensity * 4.0, (1.0 - c) * scene.intensity * 4.0, 0.0);
        s.level2_blur_gain = None;
    }
    s.c = c;
    s
}

pub(crate) fn update_live(
    settings: Res<BloomSettings>,
    base: Option<Res<BloomBase>>,
    look: Res<BloomLook>,
    rows: Res<BloomRows>,
    scene: Option<Res<NisBloom>>,
    area: Option<Res<AreaLive>>,
    mut live: ResMut<BloomLive>,
) {
    let base = base.map_or_else(BloomSettings::default, |b| b.0.clone());
    let row = look.0.and_then(|(row, _)| match row {
        Row::Success => rows.success,
        Row::Failure => rows.failure,
    });
    let area = area.and_then(|a| a.bloom);
    let (settings, base) = (in_area(&settings, &base, area.as_ref()), in_area(&base, &base, area.as_ref()));
    let looked = faded(&settings, &base, look.0.map(|(_, w)| w), row);
    live.set_if_neq(BloomLive(in_scene(looked, &settings, &base, scene.and_then(|s| s.0))));
}

/// The disc's values, kept so a mod's `bloom` patch can be dropped again (modding::world_tuning).
#[derive(Resource, Clone, Debug, Default)]
pub(crate) struct BloomBase(pub BloomSettings);

/// At startup and on every map change: the row of the map's environment (82800FF8), else the plain `bloom` row, with
/// the mods' `bloom` patches on top. A camera scene's values do not outlive the map.
pub(crate) fn load(world: &mut World) {
    world.insert_resource(NisBloom::default());
    let config = world.resource::<crate::config::Config>();
    let map = config.map_path.as_ref().and_then(|p| p.file_stem()).map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let rows: Option<std::collections::BTreeMap<String, Vec<[f32; 4]>>> =
        std::fs::read(config.asset_root.join("private/render-parameters.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let rows = rows.unwrap_or_default();
    let base = BloomSettings::from_rows(map_row(&rows, &map), rows.get("post_fx.flare").map(Vec::as_slice));
    world.insert_resource(BloomBase(base));
    let row = |n: &str| rows.get(n).filter(|r| r.len() == 2).map(|r| (r[0][2], r[0][3], Vec3::new(r[1][0], r[1][1], r[1][2])));
    let looks = BloomRows { success: row("post_fx.bloom_success"), failure: row("post_fx.bloom_failure") };
    world.insert_resource(looks);
    crate::modding::world_tuning::refresh(world, "bloom");
    let s = world.resource::<BloomSettings>();
    info!("RETAIL_BLOOM map={map} enabled={} threshold={} saturation={} gains={:?}", s.enabled, s.threshold, s.saturation, s.gains);
}

fn map_row<'a>(rows: &'a std::collections::BTreeMap<String, Vec<[f32; 4]>>, map: &str) -> Option<&'a [[f32; 4]]> {
    rows.get(&format!("post_fx.bloom@{map}")).or_else(|| rows.get("post_fx.bloom")).map(Vec::as_slice)
}

/// 827EF1F0's c4 for the threshold pass: (x, z) = (offset, scale) of `sat((m - f) * z) + x`.
pub(crate) fn threshold_constants(f: f32) -> (f32, f32) {
    let c = 1.0 - f;
    let c = if c > 1.0 { 1.0 } else if c < 0.1 { 10.0 } else { c };
    (if f < 0.0 { -f } else { 0.0 }, 1.0 / c)
}

/// 827E91A0: the sigma 3 Gaussian folded into 9 bilinear taps (offset in texels, weight), center first.
pub(crate) fn gaussian_taps() -> [(f32, f32); 9] {
    let g = |x: f64| (-x * x / 18.0).exp() / (3.0 * (2.0 * std::f64::consts::PI).sqrt());
    let mut taps = [(0.0, g(0.0) as f32); 9];
    for i in 1..=4 {
        let (a, b) = (g((2 * i - 1) as f64), g((2 * i) as f64));
        let offset = (2 * i) as f64 - a / (a + b);
        taps[i] = (offset as f32, (a + b) as f32);
        taps[i + 4] = (-offset as f32, (a + b) as f32);
    }
    taps
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Pass {
    dir: [f32; 4],
    gain: [f32; 4],
    threshold: [f32; 4],
    texel: [f32; 4],
    taps: [[f32; 4]; 9],
    ghosts: [[f32; 4]; 6],
}

impl Pass {
    fn bytes(&self) -> Vec<u8> {
        [self.dir, self.gain, self.threshold, self.texel].iter().chain(&self.taps).chain(&self.ghosts).flatten().flat_map(|f| f.to_le_bytes()).collect()
    }
}

const PASS_SIZE: u64 = 4 * (4 + 9 + 6) * 4;
const FORMAT: TextureFormat = TextureFormat::Rgba16Float;

struct Targets {
    size: UVec2,
    q: [TextureView; 2],
    s: [TextureView; 2],
}

#[derive(Resource)]
pub(crate) struct BloomGpu {
    layout: BindGroupLayoutDescriptor,
    pipelines: [CachedRenderPipelineId; 5],
    passes: [Buffer; 7],
    black: TextureView,
    sampler: Sampler,
    targets: Mutex<Option<Targets>>,
}

pub(crate) fn initialize(
    mut commands: Commands,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
    assets: Res<AssetServer>,
    fullscreen: Res<bevy::core_pipeline::FullscreenShader>,
) {
    let layout = BindGroupLayoutDescriptor::new(
        "retail bloom",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
                uniform_buffer_sized(false, std::num::NonZeroU64::new(PASS_SIZE)),
                texture_2d(TextureSampleType::Float { filterable: true }),
                storage_buffer_read_only::<Vec4>(false),
            ),
        ),
    );
    let shader: Handle<Shader> =
        assets.load(bevy::asset::AssetPath::from(bevy::asset::embedded_path!("retail_bloom.wgsl")).with_source("embedded"));
    let pipelines = ["threshold", "downsample", "tap9", "combine", "ghost"].map(|entry| {
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some(format!("retail bloom {entry}").into()),
            layout: vec![layout.clone()],
            vertex: fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: shader.clone(),
                entry_point: Some(entry.into()),
                targets: vec![Some(ColorTargetState { format: FORMAT, blend: None, write_mask: ColorWrites::ALL })],
                ..default()
            }),
            ..default()
        })
    });
    let passes = std::array::from_fn(|_| {
        device.create_buffer(&BufferDescriptor {
            label: Some("retail bloom pass"),
            size: PASS_SIZE,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    });
    let black = device
        .create_texture(&TextureDescriptor {
            label: Some("retail bloom off"),
            size: Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: FORMAT,
            usage: TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&TextureViewDescriptor::default());
    commands.insert_resource(BloomGpu {
        layout,
        pipelines,
        passes,
        black,
        sampler: device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            address_mode_u: AddressMode::ClampToEdge,
            address_mode_v: AddressMode::ClampToEdge,
            ..default()
        }),
        targets: Mutex::new(None),
    });
}

fn target(device: &RenderDevice, size: UVec2) -> TextureView {
    device
        .create_texture(&TextureDescriptor {
            label: Some("retail bloom target"),
            size: Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: FORMAT,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&TextureViewDescriptor::default())
}

fn taps(n: f32) -> [[f32; 4]; 9] {
    gaussian_taps().map(|(o, w)| [o / n, o / n, w, 0.0])
}

/// The seven passes' uniforms for a scene of `size` pixels.
fn passes(settings: &BloomSettings, size: UVec2) -> [Pass; 7] {
    let (q, s) = ((size / 4).max(UVec2::ONE).as_vec2(), (size / 16).max(UVec2::ONE).as_vec2());
    let (x, z) = threshold_constants(settings.threshold);
    let m = settings.gains;
    let c = settings.c;
    let base = Pass { gain: [m.x, m.y, m.z, 1.0], ..default() };
    let ghosts = settings.ghosts.map(|g| [g.x * (1.0 - c), g.y * (1.0 - c), g.z * (1.0 - c), g.w]);
    [
        Pass { threshold: [x, z, settings.threshold, settings.saturation], texel: [1.0 / size.x as f32, 1.0 / size.y as f32, 0.0, 0.0], ..base },
        Pass { texel: [1.0 / q.x, 1.0 / q.y, 0.0, 0.0], ..base },
        // 827F6DC0 passes the source width as the kernel size, also for vertical passes (retail quirk).
        Pass { dir: [1.0, 0.0, 0.0, c], gain: [m.x, m.y, m.z, 1.0], taps: taps(q.x), ..base },
        Pass { dir: [1.0, 0.0, 0.0, c], gain: [m.x, m.y, m.z, settings.level2_blur_gain.unwrap_or(m.y)], taps: taps(s.x), ..base },
        Pass { dir: [0.0, 1.0, 0.0, c], gain: [m.x, m.y, m.z, 1.0], taps: taps(s.x), ..base },
        // 827F6AB0: the kernel size is the source height.
        Pass { dir: [0.0, 1.0, 0.0, c], taps: taps(q.y), ..base },
        Pass { ghosts, ..base },
    ]
}

/// The off texture when bloom is off or not ready.
pub(crate) fn black(world: &World) -> Option<TextureView> {
    world.get_resource::<BloomGpu>().map(|g| g.black.clone())
}

/// Records the bloom passes from `source` (the HDR scene, `size` pixels) and returns the bloom texture for the tone
/// pass, or the black texture when bloom is off or its pipelines are not ready.
pub(crate) fn render(context: &mut RenderContext, world: &World, source: &TextureView, size: UVec2, exposure: &Buffer) -> Option<TextureView> {
    let gpu = world.get_resource::<BloomGpu>()?;
    let settings = &world.get_resource::<BloomLive>()?.0;
    let cache = world.resource::<PipelineCache>();
    let Some(pipes) = gpu.pipelines.iter().map(|id| cache.get_render_pipeline(*id)).collect::<Option<Vec<_>>>() else {
        return Some(gpu.black.clone());
    };
    if !settings.enabled || size.x < 16 || size.y < 16 {
        return Some(gpu.black.clone());
    }
    let device = context.render_device().clone();
    let mut targets = gpu.targets.lock().unwrap();
    if targets.as_ref().is_none_or(|t| t.size != size) {
        let q = (size / 4).max(UVec2::ONE);
        let s = (size / 16).max(UVec2::ONE);
        *targets = Some(Targets { size, q: [target(&device, q), target(&device, q)], s: [target(&device, s), target(&device, s)] });
    }
    let t = targets.as_ref()?;
    let passes = passes(settings, size);
    let queue = world.resource::<bevy::render::renderer::RenderQueue>();
    for (buffer, pass) in gpu.passes.iter().zip(&passes) {
        queue.write_buffer(buffer, 0, &pass.bytes());
    }
    let layout = cache.get_bind_group_layout(&gpu.layout);
    // (pipeline, pass buffer, source, second, destination)
    let steps: [(usize, usize, &TextureView, &TextureView, &TextureView); 7] = [
        (0, 0, source, &gpu.black, &t.q[0]),
        (1, 1, &t.q[0], &gpu.black, &t.s[0]),
        (2, 2, &t.q[0], &gpu.black, &t.q[1]),
        (2, 3, &t.s[0], &gpu.black, &t.s[1]),
        (2, 4, &t.s[1], &gpu.black, &t.s[0]),
        (3, 5, &t.q[1], &t.s[0], &t.q[0]),
        (4, 6, &t.q[0], &gpu.black, &t.q[1]),
    ];
    for (pipe, pass, src, second, dst) in steps {
        let group = device.create_bind_group(
            "retail bloom",
            &layout,
            &BindGroupEntries::sequential((src, &gpu.sampler, gpu.passes[pass].as_entire_binding(), second, exposure.as_entire_binding())),
        );
        let mut rp = context.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("retail bloom"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: dst,
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load: LoadOp::Clear(default()), store: StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        rp.set_render_pipeline(pipes[pipe]);
        rp.set_bind_group(0, &group, &[]);
        rp.draw(0..3, 0..1);
    }
    Some(t.q[1].clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaussian_matches_827e91a0() {
        let t = gaussian_taps();
        assert!((t[0].1 - 0.132981).abs() < 1e-5);
        let want = [(1.458430, 0.232277), (3.403985, 0.135327), (5.351806, 0.051156), (7.302941, 0.012539)];
        for (i, (o, w)) in want.iter().enumerate() {
            assert!((t[i + 1].0 - o).abs() < 1e-4 && (t[i + 1].1 - w).abs() < 1e-5, "{i}");
            assert!((t[i + 5].0 + o).abs() < 1e-4);
        }
        assert!((t.iter().map(|x| x.1).sum::<f32>() - 0.995579).abs() < 1e-4);
    }

    #[test]
    fn threshold_constants_match_plain_play() {
        let (x, z) = threshold_constants(0.4);
        assert_eq!(x, 0.0);
        assert!((z - 1.0 / 0.6).abs() < 1e-6);
        assert_eq!(threshold_constants(-0.5), (0.5, 1.0));
    }

    #[test]
    fn rows_fill_the_settings() {
        let s = BloomSettings::from_rows(Some(&[[0.0, 0.0, 0.4, 0.0], [3.0, 0.1, 0.5, 0.0]]), Some(&[[0.2, 0.0, 0.0, 0.8]; 6]));
        assert_eq!(s.gains, Vec3::new(3.0, 0.1, 0.5));
        assert_eq!(s.ghosts[0], Vec4::new(0.2, 0.0, 0.0, 0.8));
        assert!(!BloomSettings::from_rows(None, None).enabled);
    }

    #[test]
    fn a_look_takes_its_gains_at_once_and_lerps_the_rest() {
        let park = BloomSettings { threshold: 0.5, saturation: 1.0, gains: Vec3::new(0.5, 0.6, 1.0), ..default() };
        let success = Some((0.4, 0.0, Vec3::new(3.0, 0.1, 0.5)));
        assert_eq!(faded(&park, &park, None, success), park);
        let start = faded(&park, &park, Some(0.0), success);
        assert_eq!((start.threshold, start.saturation, start.gains), (0.5, 1.0, Vec3::new(3.0, 0.1, 0.5)));
        assert_eq!(faded(&park, &park, Some(0.5), success).saturation, 0.5);
        let modded = BloomSettings { gains: Vec3::ONE, ..park.clone() };
        assert_eq!(faded(&modded, &park, Some(0.0), success).gains, Vec3::ONE);
    }

    #[test]
    fn a_scene_replaces_the_row_and_the_looks() {
        let park = BloomSettings { enabled: true, threshold: 0.5, saturation: 1.0, gains: Vec3::new(0.5, 0.6, 1.0), ..default() };
        let success = Some((0.4, 0.0, Vec3::new(3.0, 0.1, 0.5)));
        let looked = faded(&park, &park, Some(0.5), success);
        assert_eq!(in_scene(looked.clone(), &park, &park, None), looked);
        let rest = in_scene(looked, &park, &park, Some(SceneBloom::default()));
        assert_eq!((rest.threshold, rest.saturation, rest.gains, rest.c), (0.7, 1.0, Vec3::new(2.0, 2.0, 0.0), 0.0));
        let flash = SceneBloom { threshold: -0.5, intensity: 1.0, radial_blur: 0.25 };
        let s = in_scene(park.clone(), &park, &park, Some(flash));
        assert_eq!((s.threshold, s.saturation, s.gains, s.c), (-0.25, 1.0, Vec3::new(4.0, 3.0, 0.0), 0.25));
        assert_eq!((s.enabled, s.ghosts), (park.enabled, park.ghosts));
    }

    #[test]
    fn a_mods_values_stay_in_a_scene() {
        let base = BloomSettings::default();
        let modded = BloomSettings { threshold: 0.6, ..base.clone() };
        let s = in_scene(modded.clone(), &modded, &base, Some(SceneBloom { threshold: -0.5, intensity: 1.0, radial_blur: 0.0 }));
        assert_eq!((s.threshold, s.saturation, s.gains), (0.6, 1.0, Vec3::new(4.0, 4.0, 0.0)));
    }

    #[test]
    fn a_scenes_values_clear_with_it() {
        let mut app = App::new();
        app.init_resource::<BloomSettings>().init_resource::<BloomLook>().init_resource::<BloomRows>()
            .init_resource::<BloomLive>().insert_resource(NisBloom(Some(SceneBloom::default()))).add_systems(Update, update_live);
        app.update();
        assert_eq!(app.world().resource::<BloomLive>().0.threshold, 0.7);
        app.insert_resource(NisBloom::default());
        app.update();
        assert_eq!(app.world().resource::<BloomLive>().0, BloomSettings::default());
    }

    #[test]
    fn a_map_uses_its_own_row_and_others_the_plain_one() {
        let rows = std::collections::BTreeMap::from([
            ("post_fx.bloom".to_owned(), vec![[0.0, 0.0, 0.4, 0.0], [3.0, 0.1, 0.5, 0.0]]),
            ("post_fx.bloom@megapark".to_owned(), vec![[0.0, 0.0, 0.5, 1.0], [0.5, 0.6, 1.0, 0.0]]),
        ]);
        assert_eq!(map_row(&rows, "megapark").unwrap()[0][2], 0.5);
        assert_eq!(map_row(&rows, "downtown").unwrap()[0][2], 0.4);
    }

    fn area() -> AreaBloom {
        AreaBloom { threshold: 0.3, level0: 1.5, level1: 2.0, saturation: 1.4 }
    }

    #[test]
    fn without_an_area_the_passes_are_the_maps() {
        let park = BloomSettings { enabled: true, threshold: 0.5, saturation: 1.0, gains: Vec3::new(0.5, 0.6, 1.0), ..default() };
        assert_eq!(in_area(&park, &park, None), park);
        let size = UVec2::new(1280, 720);
        let plain = passes(&park, size);
        assert_eq!(plain.map(|p| p.gain[3]), [1.0, 1.0, 1.0, park.gains.y, 1.0, 1.0, 1.0]);
        let same = passes(&BloomSettings { level2_blur_gain: Some(park.gains.y), ..park.clone() }, size);
        assert_eq!(plain.map(|p| p.bytes()), same.map(|p| p.bytes()));
        let once = passes(&BloomSettings { level2_blur_gain: Some(1.0), ..park }, size);
        assert_eq!(once[3].gain, [0.5, 0.6, 1.0, 1.0]);
        for i in [0, 1, 2, 4, 5, 6] {
            assert_eq!(plain[i].bytes(), once[i].bytes(), "pass {i}");
        }
    }

    #[test]
    fn an_area_stands_in_for_the_row_and_a_mods_values_stay() {
        let base = BloomSettings::default();
        let s = in_area(&base, &base, Some(&area()));
        assert_eq!((s.enabled, s.threshold, s.gains, s.level2_blur_gain), (true, 0.3, Vec3::new(1.5, 2.0, 0.5), Some(1.0)));
        assert!((s.saturation - 0.4).abs() < 1e-6);
        assert_eq!(s.ghosts, AREA_GHOSTS);
        let modded = BloomSettings { threshold: 0.6, gains: Vec3::ONE, ..base.clone() };
        let s = in_area(&modded, &base, Some(&area()));
        assert_eq!((s.threshold, s.gains, s.level2_blur_gain), (0.6, Vec3::ONE, None));
        let off = BloomSettings { area_allowed: false, ..base.clone() };
        assert_eq!(in_area(&off, &base, Some(&area())), off);
    }

    #[test]
    fn a_scene_hides_the_areas_bloom() {
        let base = BloomSettings::default();
        let zoned = in_area(&base, &base, Some(&area()));
        let s = in_scene(zoned.clone(), &zoned, &zoned, Some(SceneBloom::default()));
        assert_eq!((s.threshold, s.saturation, s.gains, s.level2_blur_gain), (0.7, 1.0, Vec3::new(2.0, 2.0, 0.0), None));
    }

    #[test]
    fn pass_bytes_match_the_uniform_size() {
        assert_eq!(Pass::default().bytes().len() as u64, PASS_SIZE);
    }
}
