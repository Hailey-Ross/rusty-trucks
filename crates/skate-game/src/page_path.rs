//! How the world pages are bound: one binding array or the eight fixed bindings (doc 49 "Page array safety").
//! The choice (environment, the player's Texture Path, the crash guard marker, the device features, a trial creation),
//! the child's guard lines and the supervisor's marker.
use bevy::prelude::*;
use bevy::render::render_resource::{
    BindGroupEntry, BindingResource, BufferDescriptor, BufferUsages, ColorTargetState, ColorWrites, Extent3d, MultisampleState,
    PipelineCompilationOptions, PipelineLayoutDescriptor, PrimitiveState, RawFragmentState, RawRenderPipelineDescriptor,
    RawVertexState, SamplerDescriptor, ShaderModuleDescriptor, ShaderSource, TextureDescriptor, TextureDimension, TextureFormat,
    TextureUsages, TextureViewDescriptor, TextureViewDimension,
};
use bevy::render::renderer::{RenderAdapterInfo, RenderDevice};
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
        return PagePath::Fixed("crash guard: the last start on this GPU and driver ended during the binding array path".into());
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
        if path == PagePath::Array
            && let Err(error) = trial(device, &crate::retail_render::world_layout_entries(device, false, true))
        {
            path = PagePath::Fixed(format!("trial failed: {error}"));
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
    let wgpu_device = device.wgpu_device();
    let filters = [wgpu::ErrorFilter::Validation, wgpu::ErrorFilter::Internal, wgpu::ErrorFilter::OutOfMemory];
    for filter in filters {
        wgpu_device.push_error_scope(filter);
    }
    trial_objects(device, layout_entries);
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
    if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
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
    let park_size = entries
        .iter()
        .find(|e| e.binding == 13)
        .and_then(|e| match e.ty {
            bevy::render::render_resource::BindingType::Buffer { min_binding_size, .. } => min_binding_size.map(|s| s.get()),
            _ => None,
        })
        .unwrap_or(16)
        .next_multiple_of(16);
    let park = device.create_buffer(&BufferDescriptor { label: Some("page array trial"), size: park_size, usage: BufferUsages::STORAGE, mapped_at_creation: false });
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
