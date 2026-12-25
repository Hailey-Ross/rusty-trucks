//! How the world pages are bound: one binding array or the eight fixed bindings (doc 49 "Page array safety").
//! The choice (environment, the player's Texture Path, the crash guard marker, the device features, a trial creation,
//! a pixel self-test), the child's guard lines and the supervisor's marker.
use bevy::prelude::*;
use bevy::render::render_resource::{
    BindGroupEntry, BindingResource, BufferDescriptor, BufferUsages, ColorTargetState, ColorWrites, Extent3d, MultisampleState,
    PipelineCompilationOptions, PipelineLayoutDescriptor, PrimitiveState, RawFragmentState, RawRenderPipelineDescriptor,
    RawVertexState, SamplerDescriptor, ShaderModuleDescriptor, ShaderSource, TextureDescriptor, TextureDimension, TextureFormat,
    TextureUsages, TextureViewDescriptor, TextureViewDimension,
};
use bevy::render::renderer::{RenderAdapterInfo, RenderDevice, RenderQueue};
use bevy::render::settings::WgpuFeatures;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Frames drawn after the first page array bind group before the child reports the path good.
pub(crate) const OK_FRAMES: u32 = 300;
/// The child's guard lines on stderr, read by the crash supervisor and kept out of the report.
pub(crate) const GUARD: &str = "REPORT_PAGES ";

/// The player's Texture Path (`texture_path` in graphics.json); Compatibility = the eight fixed bindings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub(crate) enum TexturePath {
    #[default]
    Automatic,
    Compatibility,
}
impl From<String> for TexturePath {
    fn from(value: String) -> Self {
        if value.eq_ignore_ascii_case("compatibility") { Self::Compatibility } else { Self::Automatic }
    }
}
impl From<TexturePath> for String {
    fn from(value: TexturePath) -> Self {
        match value {
            TexturePath::Automatic => "automatic".into(),
            TexturePath::Compatibility => "compatibility".into(),
        }
    }
}

/// The crash guard marker (`page_array_fallback`): the GPU and driver a start died on during the binding array path.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct PageArrayFallback {
    pub adapter: String,
    pub driver: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Saved {
    texture_path: TexturePath,
    page_array_fallback: Option<PageArrayFallback>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PagePath {
    Array,
    Fixed(String),
}

static DECIDED: std::sync::OnceLock<PagePath> = std::sync::OnceLock::new();
static ARRAY_LAYERS: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
static ARRAY_BOUND: AtomicBool = AtomicBool::new(false);

/// The path this process uses and why; `None` before the render device exists.
pub(crate) fn decided() -> Option<&'static PagePath> {
    DECIDED.get()
}

/// On the binding array path: the device's `max_texture_array_layers`, which splits a page class into several arrays.
pub(crate) fn array_layers() -> Option<u32> {
    (decided() == Some(&PagePath::Array)).then(|| ARRAY_LAYERS.get().copied()).flatten()
}

/// Called once a world material bind group with the page array exists.
pub(crate) fn array_bound() {
    ARRAY_BOUND.store(true, Ordering::Relaxed);
}

pub(crate) fn settings_file(asset_root: &Path) -> PathBuf {
    asset_root.parent().unwrap_or(asset_root).join("settings/graphics.json")
}

pub(crate) fn adapter_key(info: &RenderAdapterInfo) -> PageArrayFallback {
    PageArrayFallback {
        adapter: format!("{} ({:04x}:{:04x})", info.name, info.vendor, info.device),
        driver: format!("{} {}", info.driver, info.driver_info).trim().to_owned(),
    }
}

pub(crate) struct Inputs<'a> {
    pub features: WgpuFeatures,
    pub max_array_elements: u32,
    pub env: Option<&'a str>,
    pub texture_path: TexturePath,
    pub marker: Option<&'a PageArrayFallback>,
    pub adapter: &'a PageArrayFallback,
}

/// Everything but the trial creation.
pub(crate) fn choose(inputs: &Inputs) -> PagePath {
    if inputs.env.map(str::trim) == Some("0") {
        return PagePath::Fixed("SKATE_NATIVE_PAGES=0".into());
    }
    if inputs.texture_path == TexturePath::Compatibility {
        return PagePath::Fixed("Texture Path is set to Compatibility".into());
    }
    if inputs.marker == Some(inputs.adapter) {
        return PagePath::Fixed("crash guard: an earlier start on this GPU and driver crashed or failed the self-test on the binding array path".into());
    }
    if !crate::retail_render::native_pages_allowed(inputs.features, inputs.max_array_elements, None) {
        return PagePath::Fixed("the GPU lacks the binding array features".into());
    }
    PagePath::Array
}

/// Decides the path once, from the main world's render device (after `RenderPlugin::finish`, before `RenderStartup`
/// creates any layout or pipeline).
pub(crate) struct PagePathPlugin;
impl Plugin for PagePathPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Last, confirm_array);
    }
    fn finish(&self, app: &mut App) {
        let world = app.world();
        let (Some(device), Some(info), Some(config)) = (
            world.get_resource::<RenderDevice>(),
            world.get_resource::<RenderAdapterInfo>(),
            world.get_resource::<crate::config::Config>(),
        ) else {
            return;
        };
        let settings = settings_file(&config.asset_root);
        let saved = read_saved(&settings);
        let adapter = adapter_key(info);
        let env = std::env::var("SKATE_NATIVE_PAGES").ok();
        let mut path = choose(&Inputs {
            features: device.features(),
            max_array_elements: device.limits().max_binding_array_elements_per_shader_stage,
            env: env.as_deref(),
            texture_path: saved.texture_path,
            marker: saved.page_array_fallback.as_ref(),
            adapter: &adapter,
        });
        if path == PagePath::Array {
            let entries = crate::retail_render::world_layout_entries(device, false, true);
            path = match (trial(device, &entries), world.get_resource::<RenderQueue>()) {
                (Err(error), _) => PagePath::Fixed(format!("trial failed: {error}")),
                (Ok(()), Some(queue)) => after_self_test(self_test(device, queue, &entries, &probes()), &settings, &adapter),
                (Ok(()), None) => after_self_test(Err("no render queue".into()), &settings, &adapter),
            };
        }
        let _ = ARRAY_LAYERS.set(device.limits().max_texture_array_layers);
        if DECIDED.set(path.clone()).is_err() {
            warn!("world pages: decided before the trial ran; keeping the earlier path");
            return;
        }
        match &path {
            PagePath::Array => {
                info!("world pages: binding array (adapter {}, driver {})", adapter.adapter, adapter.driver);
                eprintln!("{GUARD}array\t{}\t{}\t{}", settings.display(), adapter.adapter, adapter.driver);
            }
            PagePath::Fixed(reason) => info!("world pages: eight fixed bindings ({reason})"),
        }
    }
}

fn read_saved(path: &Path) -> Saved {
    std::fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

fn confirm_array(mut frames: Local<u32>) {
    if *frames >= OK_FRAMES || !ARRAY_BOUND.load(Ordering::Relaxed) {
        return;
    }
    *frames += 1;
    if *frames == OK_FRAMES {
        info!("world pages: binding array ok ({OK_FRAMES} frames)");
        eprintln!("{GUARD}ok");
    }
}

const TRIAL_SHADER: &str = r#"
@group(0) @binding(3) var pages: binding_array<texture_2d_array<f32>, 128>;
@group(0) @binding(11) var page_sampler: sampler;
@group(0) @binding(13) var<storage, read> park: array<u32>;
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32(i & 1u), f32(i >> 1u), 0.0, 1.0);
}
@fragment fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let slot = (u32(p.x) + park[0]) % 128u;
    let size = vec2<f32>(textureDimensions(pages[slot]));
    return textureSampleLevel(pages[slot], page_sampler, p.xy / size, 0, 0.0);
}
"#;

/// Creates the real array layout, a pipeline indexing the array non-uniformly and a bind group of 128 views inside
/// error scopes; any wgpu error comes back as `Err` instead of reaching wgpu's panicking default handler.
pub(crate) fn trial(device: &RenderDevice, layout_entries: &[bevy::render::render_resource::BindGroupLayoutEntry]) -> Result<(), String> {
    scoped(device, || trial_objects(device, layout_entries)).1
}

/// Runs `body` inside Validation, Internal and OutOfMemory error scopes; the errors come back joined, one line each.
fn scoped<T>(device: &RenderDevice, body: impl FnOnce() -> T) -> (T, Result<(), String>) {
    let wgpu_device = device.wgpu_device();
    let filters = [wgpu::ErrorFilter::Validation, wgpu::ErrorFilter::Internal, wgpu::ErrorFilter::OutOfMemory];
    for filter in filters {
        wgpu_device.push_error_scope(filter);
    }
    let value = body();
    let mut errors = Vec::new();
    for _ in filters {
        match bevy::tasks::futures::now_or_never(wgpu_device.pop_error_scope()) {
            Some(Some(error)) => errors.push(
                error.to_string().lines().map(str::trim).filter(|l| !l.is_empty() && *l != "Caused by:").collect::<Vec<_>>().join(": "),
            ),
            Some(None) => {}
            None => errors.push("error scope not ready".into()),
        }
    }
    (value, if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) })
}

fn park_size(entries: &[bevy::render::render_resource::BindGroupLayoutEntry], at_least: u64) -> u64 {
    entries
        .iter()
        .find(|e| e.binding == 13)
        .and_then(|e| match e.ty {
            bevy::render::render_resource::BindingType::Buffer { min_binding_size, .. } => min_binding_size.map(|s| s.get()),
            _ => None,
        })
        .unwrap_or(16)
        .max(at_least)
        .next_multiple_of(16)
}

fn trial_objects(device: &RenderDevice, layout_entries: &[bevy::render::render_resource::BindGroupLayoutEntry]) {
    let _world = device.create_bind_group_layout("page array trial (world)", layout_entries);
    let entries: Vec<_> = layout_entries.iter().filter(|e| [3, 11, 13].contains(&e.binding)).copied().collect();
    let layout = device.create_bind_group_layout("page array trial", &entries);
    let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
        label: Some("page array trial"),
        source: ShaderSource::Wgsl(TRIAL_SHADER.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
        label: Some("page array trial"),
        bind_group_layouts: &[&*layout],
        push_constant_ranges: &[],
    });
    let _pipeline = device.create_render_pipeline(&RawRenderPipelineDescriptor {
        label: Some("page array trial"),
        layout: Some(&pipeline_layout),
        vertex: RawVertexState { module: &module, entry_point: Some("vs"), compilation_options: PipelineCompilationOptions::default(), buffers: &[] },
        primitive: PrimitiveState::default(),
        depth_stencil: None,
        multisample: MultisampleState::default(),
        fragment: Some(RawFragmentState {
            module: &module,
            entry_point: Some("fs"),
            compilation_options: PipelineCompilationOptions::default(),
            targets: &[Some(ColorTargetState { format: TextureFormat::Rgba8Unorm, blend: None, write_mask: ColorWrites::ALL })],
        }),
        multiview: None,
        cache: None,
    });
    let texture = device.create_texture(&TextureDescriptor {
        label: Some("page array trial"),
        size: Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..default() });
    let views = vec![&*view; crate::retail_render::PAGE_SLOTS as usize];
    let sampler = device.create_sampler(&SamplerDescriptor::default());
    let park = device.create_buffer(&BufferDescriptor {
        label: Some("page array trial"),
        size: park_size(&entries, 16),
        usage: BufferUsages::STORAGE,
        mapped_at_creation: false,
    });
    let _group = device.create_bind_group(
        "page array trial",
        &layout,
        &[
            BindGroupEntry { binding: 3, resource: BindingResource::TextureViewArray(&views) },
            BindGroupEntry { binding: 11, resource: BindingResource::Sampler(&sampler) },
            BindGroupEntry { binding: 13, resource: park.as_entire_binding() },
        ],
    );
}

/// Self-test target size; pixel (x, y) reads probe `(x + 3 * y) % probes`, so every 2x2 quad reads four elements.
pub(crate) const TEST_SIZE: (u32, u32) = (16, 8);

/// One known page array element the self-test reads.
#[derive(Clone, Debug)]
pub(crate) struct Probe {
    pub slot: u32,
    pub format: TextureFormat,
    /// Width, height, layers.
    pub size: [u32; 3],
    /// Every layer, layer major, base level only.
    pub data: Vec<u8>,
    pub layer: u32,
    pub texel: [u32; 2],
    pub expect: [u8; 4],
}
impl Probe {
    fn label(&self) -> String {
        let format = match self.format {
            TextureFormat::Bc1RgbaUnorm => "BC1",
            TextureFormat::Bc3RgbaUnorm => "BC3",
            _ => "RGBA8",
        };
        format!("element {} ({format} {}x{}x{})", self.slot, self.size[0], self.size[1], self.size[2])
    }
    /// BC decoders may replicate or truncate the 565 bits; the colors are picked so both land within 2.
    fn tolerance(&self) -> u8 {
        if self.format == TextureFormat::Rgba8Unorm { 0 } else { 2 }
    }
}

fn bc_color(r5: u16, g6: u16, b5: u16) -> [u8; 8] {
    let c = (r5 << 11 | g6 << 5 | b5).to_le_bytes();
    [c[0], c[1], 0, 0, 0, 0, 0, 0]
}
fn replicate(r5: u16, g6: u16, b5: u16) -> [u8; 3] {
    [(r5 << 3 | r5 >> 2) as u8, (g6 << 2 | g6 >> 4) as u8, (b5 << 3 | b5 >> 2) as u8]
}
fn bc3_block(alpha: u8, r5: u16, g6: u16, b5: u16) -> Vec<u8> {
    let mut block = vec![alpha, 0, 0, 0, 0, 0, 0, 0];
    block.extend(bc_color(r5, g6, b5));
    block
}
fn rgba8(size: [u32; 3], seed: u8) -> Vec<u8> {
    (0..size[0] * size[1] * size[2])
        .flat_map(|i| {
            let i = i as u8;
            [i.wrapping_mul(29).wrapping_add(seed), 250 - i * 7, i.wrapping_mul(53) ^ seed, 101 + i * 3]
        })
        .collect()
}
fn texel_of(data: &[u8], size: [u32; 3], layer: u32, [x, y]: [u32; 2]) -> [u8; 4] {
    let at = (((layer * size[1] + y) * size[0] + x) * 4) as usize;
    data[at..at + 4].try_into().unwrap()
}

/// RGBA8 at slots 0 and 127, BC1 at 1, BC3 at 37, and the placeholder every other slot holds (read at 64).
pub(crate) fn probes() -> Vec<Probe> {
    let rgba = |slot, size: [u32; 3], seed, layer, texel| {
        let data = rgba8(size, seed);
        Probe { slot, format: TextureFormat::Rgba8Unorm, expect: texel_of(&data, size, layer, texel), size, data, layer, texel }
    };
    let [r, g, b] = replicate(11, 40, 6);
    let [r3, g3, b3] = replicate(3, 12, 10);
    vec![
        rgba(0, [2, 2, 3], 17, 2, [1, 0]),
        Probe {
            slot: 1,
            format: TextureFormat::Bc1RgbaUnorm,
            size: [4, 4, 2],
            data: [bc_color(2, 10, 9), bc_color(11, 40, 6)].concat(),
            layer: 1,
            texel: [2, 3],
            expect: [r, g, b, 255],
        },
        Probe {
            slot: 37,
            format: TextureFormat::Bc3RgbaUnorm,
            size: [8, 4, 1],
            data: [bc3_block(60, 5, 20, 3), bc3_block(200, 3, 12, 10)].concat(),
            layer: 0,
            texel: [6, 1],
            expect: [r3, g3, b3, 200],
        },
        rgba(64, [1, 1, 1], 90, 0, [0, 0]),
        rgba(127, [4, 2, 1], 140, 0, [3, 1]),
    ]
}

/// Checks every pixel of the readback (row major, `TEST_SIZE`): the sampled color within the probe's tolerance and
/// `[width, height, layers, probe]` exactly. The error names the first wrong pixel's element and how many were wrong.
pub(crate) fn compare(probes: &[Probe], colors: &[[u8; 4]], sizes: &[[u32; 4]]) -> Result<(), String> {
    let (width, height) = TEST_SIZE;
    let mut first = None;
    let mut wrong = 0;
    for y in 0..height {
        for x in 0..width {
            let i = (y * width + x) as usize;
            let index = ((x + 3 * y) as usize) % probes.len();
            let probe = &probes[index];
            let (color, size) = (colors[i], sizes[i]);
            let want_size = [probe.size[0], probe.size[1], probe.size[2], index as u32];
            let color_ok = color.iter().zip(probe.expect).all(|(&got, want)| got.abs_diff(want) <= probe.tolerance());
            if color_ok && size == want_size {
                continue;
            }
            wrong += 1;
            first.get_or_insert_with(|| {
                format!(
                    "{} at pixel {x},{y}: expected rgba {:?} size {}x{}x{}, got rgba {color:?} size {}x{}x{}",
                    probe.label(),
                    probe.expect,
                    probe.size[0],
                    probe.size[1],
                    probe.size[2],
                    size[0],
                    size[1],
                    size[2]
                )
            });
        }
    }
    match first {
        None => Ok(()),
        Some(first) => Err(format!("{first}; {wrong} of {} pixels wrong", width * height)),
    }
}

const SELF_TEST_SHADER: &str = r#"
@group(0) @binding(3) var pages: binding_array<texture_2d_array<f32>, 128>;
@group(0) @binding(11) var page_sampler: sampler;
@group(0) @binding(13) var<storage, read> cases: array<u32>;
struct Out {
    @location(0) color: vec4<f32>,
    @location(1) size: vec4<u32>,
}
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}
@fragment fn fs(@builtin(position) p: vec4<f32>) -> Out {
    let c = (u32(p.x) + 3u * u32(p.y)) % cases[0];
    let slot = cases[1u + c * 4u];
    let size = textureDimensions(pages[slot]);
    let texel = vec2<f32>(f32(cases[3u + c * 4u]), f32(cases[4u + c * 4u]));
    var out: Out;
    out.color = textureSampleLevel(pages[slot], page_sampler, (texel + 0.5) / vec2<f32>(size), cases[2u + c * 4u], 0.0);
    out.size = vec4<u32>(size, textureNumLayers(pages[slot]), c);
    return out;
}
"#;

/// Elements and time of a passed self-test; `setup_ms` ends after the pipeline and bind group exist.
#[derive(Debug)]
pub(crate) struct SelfTestOk {
    pub elements: usize,
    pub ms: f64,
    pub setup_ms: f64,
}

/// Draws `TEST_SIZE` pixels that each read a probe's element of a 128-slot page binding array with a non-uniform index
/// (`textureSampleLevel` + `textureDimensions` + `textureNumLayers`), reads them back and compares. A driver that
/// collapses the index, misreads BC or reports the wrong size fails here instead of drawing a wrong world.
pub(crate) fn self_test(
    device: &RenderDevice,
    queue: &RenderQueue,
    layout_entries: &[bevy::render::render_resource::BindGroupLayoutEntry],
    probes: &[Probe],
) -> Result<SelfTestOk, String> {
    let start = std::time::Instant::now();
    let (readback, errors) = scoped(device, || self_test_draw(device, queue, layout_entries, probes, start));
    errors?;
    let (colors, sizes, setup_ms) = readback?;
    compare(probes, &colors, &sizes)?;
    Ok(SelfTestOk { elements: probes.len(), ms: start.elapsed().as_secs_f64() * 1000.0, setup_ms })
}

type Readback = (Vec<[u8; 4]>, Vec<[u32; 4]>, f64);

fn self_test_draw(
    device: &RenderDevice,
    queue: &RenderQueue,
    layout_entries: &[bevy::render::render_resource::BindGroupLayoutEntry],
    probes: &[Probe],
    start: std::time::Instant,
) -> Result<Readback, String> {
    let (width, height) = TEST_SIZE;
    let entries: Vec<_> = layout_entries.iter().filter(|e| [3, 11, 13].contains(&e.binding)).copied().collect();
    let layout = device.create_bind_group_layout("page array self-test", &entries);
    let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
        label: Some("page array self-test"),
        source: ShaderSource::Wgsl(SELF_TEST_SHADER.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
        label: Some("page array self-test"),
        bind_group_layouts: &[&*layout],
        push_constant_ranges: &[],
    });
    let target = |format| ColorTargetState { format, blend: None, write_mask: ColorWrites::ALL };
    let pipeline = device.create_render_pipeline(&RawRenderPipelineDescriptor {
        label: Some("page array self-test"),
        layout: Some(&pipeline_layout),
        vertex: RawVertexState { module: &module, entry_point: Some("vs"), compilation_options: PipelineCompilationOptions::default(), buffers: &[] },
        primitive: PrimitiveState::default(),
        depth_stencil: None,
        multisample: MultisampleState::default(),
        fragment: Some(RawFragmentState {
            module: &module,
            entry_point: Some("fs"),
            compilation_options: PipelineCompilationOptions::default(),
            targets: &[Some(target(TextureFormat::Rgba8Unorm)), Some(target(TextureFormat::Rgba32Uint))],
        }),
        multiview: None,
        cache: None,
    });
    let views: Vec<_> = probes
        .iter()
        .map(|probe| {
            let texture = device.create_texture_with_data(
                queue,
                &TextureDescriptor {
                    label: Some("page array self-test probe"),
                    size: Extent3d { width: probe.size[0], height: probe.size[1], depth_or_array_layers: probe.size[2] },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: TextureDimension::D2,
                    format: probe.format,
                    usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
                    view_formats: &[],
                },
                wgpu::util::TextureDataOrder::LayerMajor,
                &probe.data,
            );
            texture.create_view(&TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..default() })
        })
        .collect();
    let placeholder = probes.iter().position(|p| p.slot == 64).unwrap_or(0);
    let slots: Vec<&wgpu::TextureView> = (0..crate::retail_render::PAGE_SLOTS)
        .map(|slot| &*views[probes.iter().position(|p| p.slot == slot).unwrap_or(placeholder)])
        .collect();
    let sampler = device.create_sampler(&SamplerDescriptor::default());
    let mut table = vec![probes.len() as u32];
    for probe in probes {
        table.extend([probe.slot, probe.layer, probe.texel[0], probe.texel[1]]);
    }
    let table_bytes: Vec<u8> = table.iter().flat_map(|v| v.to_le_bytes()).collect();
    let cases = device.create_buffer(&BufferDescriptor {
        label: Some("page array self-test cases"),
        size: park_size(&entries, table_bytes.len() as u64),
        usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&cases, 0, &table_bytes);
    let group = device.create_bind_group(
        "page array self-test",
        &layout,
        &[
            BindGroupEntry { binding: 3, resource: BindingResource::TextureViewArray(&slots) },
            BindGroupEntry { binding: 11, resource: BindingResource::Sampler(&sampler) },
            BindGroupEntry { binding: 13, resource: cases.as_entire_binding() },
        ],
    );
    let setup_ms = start.elapsed().as_secs_f64() * 1000.0;
    let output = |format| {
        device.create_texture(&TextureDescriptor {
            label: Some("page array self-test output"),
            size: Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    };
    let (color, size) = (output(TextureFormat::Rgba8Unorm), output(TextureFormat::Rgba32Uint));
    let (color_view, size_view) = (color.create_view(&default()), size.create_view(&default()));
    const PITCH: u32 = 256;
    let half = (PITCH * height) as u64;
    let readback = device.create_buffer(&BufferDescriptor {
        label: Some("page array self-test readback"),
        size: half * 2,
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("page array self-test") });
    {
        let attachment = |view| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
            })
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("page array self-test"),
            color_attachments: &[attachment(&*color_view), attachment(&*size_view)],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &*group, &[]);
        pass.draw(0..3, 0..1);
    }
    for (texture, offset) in [(&color, 0), (&size, half)] {
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout { offset, bytes_per_row: Some(PITCH), rows_per_image: Some(height) },
            },
            Extent3d { width, height, depth_or_array_layers: 1 },
        );
    }
    let submission = queue.submit([encoder.finish()]);
    let mapped = std::sync::Arc::new(std::sync::Mutex::new(None));
    let sink = mapped.clone();
    readback.slice(..).map_async(wgpu::MapMode::Read, move |result| *sink.lock().unwrap() = Some(result));
    device
        .poll(wgpu::PollType::Wait { submission_index: Some(submission), timeout: Some(std::time::Duration::from_secs(5)) })
        .map_err(|e| format!("readback wait: {e}"))?;
    match mapped.lock().unwrap().take() {
        Some(Ok(())) => {}
        Some(Err(e)) => return Err(format!("readback map: {e}")),
        None => return Err("readback not mapped after the wait".into()),
    }
    let data = readback.slice(..).get_mapped_range();
    let row = |base: u64, y: u32, width_bytes: u32| {
        let at = (base + (y * PITCH) as u64) as usize;
        &data[at..at + width_bytes as usize]
    };
    let mut colors = Vec::with_capacity((width * height) as usize);
    let mut sizes = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        colors.extend(row(0, y, width * 4).chunks_exact(4).map(|c| <[u8; 4]>::try_from(c).unwrap()));
        sizes.extend(row(half, y, width * 16).chunks_exact(16).map(|c| {
            std::array::from_fn(|i| u32::from_le_bytes(c[i * 4..i * 4 + 4].try_into().unwrap()))
        }));
    }
    Ok((colors, sizes, setup_ms))
}

/// The path after the self-test: a pass keeps the array; any failure takes the fixed path and writes the crash guard
/// marker for this GPU and driver into `settings`, so later starts skip straight to the fixed path.
pub(crate) fn after_self_test(result: Result<SelfTestOk, String>, settings: &Path, adapter: &PageArrayFallback) -> PagePath {
    match result {
        Ok(ok) => {
            info!("world pages: self-test ok ({} elements, {:.1} ms; {:.1} ms to the bind group)", ok.elements, ok.ms, ok.setup_ms);
            PagePath::Array
        }
        Err(error) => {
            if let Err(write) = write_marker(settings, adapter) {
                warn!("world pages: self-test marker not written to {}: {write}", settings.display());
            }
            PagePath::Fixed(format!("self-test failed: {error}"))
        }
    }
}

/// The supervisor's view of the child's guard lines.
#[derive(Default)]
pub(crate) struct Guard {
    array: Option<(PathBuf, PageArrayFallback)>,
    ok: bool,
}
impl Guard {
    /// Takes a raw child line; `true` when it was a guard line (not for the report).
    pub(crate) fn observe(&mut self, line: &str) -> bool {
        let Some(rest) = line.trim_end_matches(['\r', '\n']).strip_prefix(GUARD) else { return false };
        if rest == "ok" {
            self.ok = true;
        } else if let Some(fields) = rest.strip_prefix("array\t") {
            let mut parts = fields.splitn(3, '\t');
            if let (Some(path), Some(adapter), Some(driver)) = (parts.next(), parts.next(), parts.next()) {
                self.array = Some((path.into(), PageArrayFallback { adapter: adapter.into(), driver: driver.into() }));
            }
        }
        true
    }

    /// The marker to write: a failed exit after the array path started and before it was confirmed.
    pub(crate) fn marker(&self, success: bool) -> Option<&(PathBuf, PageArrayFallback)> {
        (!success && !self.ok).then_some(self.array.as_ref()).flatten()
    }
}

/// Sets `page_array_fallback` in graphics.json and keeps every other field; a file that is not a JSON object is left alone.
pub(crate) fn write_marker(path: &Path, marker: &PageArrayFallback) -> Result<(), String> {
    let mut settings = match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice::<serde_json::Value>(&bytes).map_err(|e| e.to_string())?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => serde_json::Value::Object(Default::default()),
        Err(e) => return Err(e.to_string()),
    };
    let object = settings.as_object_mut().ok_or("graphics.json is not an object")?;
    object.insert("page_array_fallback".into(), serde_json::to_value(marker).map_err(|e| e.to_string())?);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, serde_json::to_vec_pretty(&settings).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "page_path_tests.rs"]
mod tests;
