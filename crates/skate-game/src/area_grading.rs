//! Skate 2's color by area: a color cube, exposure, fog and bloom per zone of the map, blended as the camera moves.
//! docs/hails-additions/65-other-skate-games.md#color-by-area
//! Zones and blends after the Skate 3 Remaster project (docs/licenses/skate-3-remaster-MIT.txt).
use bevy::{
    prelude::*,
    render::{
        extract_resource::ExtractResource,
        render_resource::{binding_types::*, *},
        renderer::{RenderDevice, RenderQueue},
    },
};
use std::{path::Path, sync::Arc};

use crate::retail_render::{FrameStateData, RetailScene};

const CUBE_SIDE: u32 = 32;
const CUBE_BYTES: usize = (CUBE_SIDE * CUBE_SIDE * CUBE_SIDE * 4) as usize;

/// Skate 2's lens ghosts (color, scale); it has five.
pub(crate) const AREA_GHOSTS: [Vec4; 6] = [
    Vec4::new(0.2, 0.0, 0.0, 0.8),
    Vec4::new(0.2, 0.0, 0.0, 1.6),
    Vec4::new(0.0, 0.2, 0.0, 1.75),
    Vec4::new(0.0, 0.0, 0.2, 2.0),
    Vec4::new(0.2, 0.0, 0.0, 6.0),
    Vec4::ZERO,
];

#[derive(serde::Deserialize)]
struct Meta {
    cubes: Vec<String>,
    lookup: Lookup,
    bloom: bool,
    zones: Vec<MetaZone>,
    grid: Option<Grid>,
}

#[derive(serde::Deserialize)]
struct Lookup {
    scale: f32,
    offset: f32,
}

#[derive(serde::Deserialize)]
struct MetaZone {
    cube: usize,
    /// Target, min, max, damping.
    exposure: Option<[f32; 4]>,
    fog: Option<MetaFog>,
    bloom: Option<AreaBloom>,
}

#[derive(serde::Deserialize)]
struct MetaFog {
    ramp: [f32; 4],
    #[serde(rename = "colour")]
    color: [f32; 4],
}

#[derive(serde::Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct AreaBloom {
    pub threshold: f32,
    pub level0: f32,
    pub level1: f32,
    /// 1 = unchanged.
    pub saturation: f32,
}

#[derive(serde::Deserialize, Clone, Copy, Debug)]
struct Grid {
    x0: f32,
    z0: f32,
    cell: f32,
    width: usize,
    height: usize,
}

/// One zone's values: what the blends head for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Zone {
    cube: usize,
    exposure: Option<Vec4>,
    /// Ramp (w 1) and color.
    fog: Option<[Vec4; 2]>,
    bloom: Option<AreaBloom>,
}

/// A map's grading file.
pub(crate) struct Data {
    names: Vec<String>,
    cubes: Vec<u8>,
    lookup: Vec2,
    zones: Vec<Zone>,
    grid: Option<(Grid, Vec<u8>)>,
}

impl Data {
    fn parse(json: &[u8], cubes: Vec<u8>, cells: Option<Vec<u8>>) -> Result<Self, String> {
        let meta: Meta = serde_json::from_slice(json).map_err(|e| e.to_string())?;
        if meta.cubes.is_empty() || cubes.len() != meta.cubes.len() * CUBE_BYTES {
            return Err(format!("{} bytes for {} cubes", cubes.len(), meta.cubes.len()));
        }
        if !(meta.lookup.scale.is_finite() && meta.lookup.offset.is_finite()) {
            return Err("lookup".into());
        }
        if meta.zones.is_empty() {
            return Err("no zones".into());
        }
        let zones = meta
            .zones
            .iter()
            .enumerate()
            .map(|(i, z)| z.read(meta.cubes.len(), meta.bloom).ok_or_else(|| format!("zone {i}")))
            .collect::<Result<Vec<_>, _>>()?;
        let grid = match meta.grid {
            None => None,
            Some(g) => {
                let cells = cells.ok_or("no zones file")?;
                if !(g.x0.is_finite() && g.z0.is_finite() && g.cell.is_finite() && g.cell > 0.0)
                    || g.width.checked_mul(g.height) != Some(cells.len())
                {
                    return Err(format!("{} cells for a {} x {} grid", cells.len(), g.width, g.height));
                }
                if cells.iter().any(|c| usize::from(*c) >= zones.len()) {
                    return Err("a cell names a zone the file does not have".into());
                }
                Some((g, cells))
            }
        };
        Ok(Self { names: meta.cubes, cubes, lookup: Vec2::new(meta.lookup.scale, meta.lookup.offset), zones, grid })
    }

    fn load(root: &Path, map: &str) -> Option<Result<Self, String>> {
        let file = |kind: &str| std::fs::read(root.join(format!("private/color-grading/{map}.{kind}")));
        let json = file("json").ok()?;
        Some(file("cubes").map_err(|e| format!("cubes: {e}")).and_then(|cubes| Self::parse(&json, cubes, file("zones").ok())))
    }

    /// The zone under `at`. Outside the grid it is zone 0, the game's defaults.
    fn zone(&self, at: Vec3) -> Zone {
        let index = self.grid.as_ref().map_or(0, |(g, cells)| {
            let (x, z) = (((at.x - g.x0) / g.cell).floor(), ((at.z - g.z0) / g.cell).floor());
            if !(0.0..g.width as f32).contains(&x) || !(0.0..g.height as f32).contains(&z) {
                return 0;
            }
            usize::from(cells[z as usize * g.width + x as usize])
        });
        self.zones[index]
    }

    fn cube(&self, index: usize) -> &[u8] {
        &self.cubes[index * CUBE_BYTES..(index + 1) * CUBE_BYTES]
    }
}

impl MetaZone {
    fn read(&self, cubes: usize, bloom: bool) -> Option<Zone> {
        let finite = |v: &[f32]| v.iter().all(|v| v.is_finite());
        let exposure_ok = self.exposure.is_none_or(|e| finite(&e) && e[0] > 0.0 && e[1] > 0.0 && e[2] >= e[1] && e[3] >= 0.0);
        let fog_ok = self.fog.as_ref().is_none_or(|f| finite(&f.ramp) && finite(&f.color));
        let bloom_ok = self.bloom.is_none_or(|b| finite(&[b.threshold, b.level0, b.level1, b.saturation]));
        (self.cube < cubes && exposure_ok && fog_ok && bloom_ok).then(|| Zone {
            cube: self.cube,
            exposure: self.exposure.map(Vec4::from_array),
            fog: self.fog.as_ref().map(|f| [Vec4::from_array(f.ramp).with_w(1.0), Vec4::from_array(f.color)]),
            bloom: self.bloom.filter(|_| bloom),
        })
    }
}

/// How the exposure follows a zone: pinned at its max, or metered between its min and max.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Hold {
    Max,
    #[default]
    Meter,
}

impl Hold {
    pub(crate) fn parse(name: &str) -> Option<Self> {
        match name {
            "max" => Some(Self::Max),
            "meter" => Some(Self::Meter),
            _ => None,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Max => "max",
            Self::Meter => "meter",
        }
    }
}

/// Seconds each part takes into a new zone's values; 0 = at once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BlendTimes {
    pub cube: f32,
    pub exposure: f32,
    pub fog: f32,
    pub bloom_threshold: f32,
    pub bloom: f32,
}

impl Default for BlendTimes {
    fn default() -> Self {
        Self { cube: 1.8, exposure: 0.0, fog: 5.0, bloom_threshold: 0.25, bloom: 2.0 }
    }
}

/// Mods change these through `sdk.world.set_tuning('area_grading', ...)` (modding::world_tuning).
#[derive(Resource, Clone, Debug, PartialEq)]
pub(crate) struct AreaGradingSettings {
    pub enabled: bool,
    /// Share of the color cube in the picture, 0..1.
    pub strength: f32,
    /// One of the file's cubes, in every zone.
    pub cube: Option<String>,
    pub times: BlendTimes,
    pub hold: Hold,
}

impl Default for AreaGradingSettings {
    fn default() -> Self {
        Self { enabled: true, strength: 1.0, cube: None, times: BlendTimes::default(), hold: Hold::default() }
    }
}

trait Mix: Copy + PartialEq {
    fn mix(self, to: Self, t: f32) -> Self;
}

impl Mix for f32 {
    fn mix(self, to: Self, t: f32) -> Self {
        self + (to - self) * t
    }
}

impl Mix for Vec3 {
    fn mix(self, to: Self, t: f32) -> Self {
        self + (to - self) * t
    }
}

impl Mix for Vec4 {
    fn mix(self, to: Self, t: f32) -> Self {
        self + (to - self) * t
    }
}

impl Mix for [Vec4; 2] {
    fn mix(self, to: Self, t: f32) -> Self {
        [self[0].mix(to[0], t), self[1].mix(to[1], t)]
    }
}

fn progress(since: f32, seconds: f32) -> f32 {
    if since >= seconds { 1.0 } else { since / seconds }
}

/// A value on its way from where it was when the target last changed.
#[derive(Clone, Copy, Debug)]
struct Fade<T> {
    from: T,
    to: T,
    since: f32,
}

impl<T: Mix> Fade<T> {
    fn settled(at: T) -> Self {
        Self { from: at, to: at, since: f32::INFINITY }
    }

    fn value(&self, seconds: f32) -> T {
        let t = progress(self.since, seconds);
        if t >= 1.0 { self.to } else { self.from.mix(self.to, t) }
    }

    /// A part a zone has no value for goes back to the map's own at once.
    fn aim(fade: &mut Option<Self>, to: Option<T>, seconds: f32) {
        *fade = to.map(|to| match *fade {
            Some(f) if f.to == to => f,
            Some(f) => Self { from: f.value(seconds), to, since: 0.0 },
            None => Self::settled(to),
        });
    }
}

#[derive(Clone, Copy, Debug)]
struct Fades {
    /// The cubes' pair and the time since it changed. A change during a blend starts from the cube it was heading for.
    cubes: (usize, usize, f32),
    exposure: Option<Fade<Vec4>>,
    fog: Option<Fade<[Vec4; 2]>>,
    bloom_threshold: Option<Fade<f32>>,
    /// Level 0, level 1, saturation.
    bloom: Option<Fade<Vec3>>,
}

impl Fades {
    fn settled(zone: Zone) -> Self {
        let mut fades = Self { cubes: (zone.cube, zone.cube, f32::INFINITY), exposure: None, fog: None, bloom_threshold: None, bloom: None };
        fades.aim(zone, &BlendTimes::default());
        fades
    }

    fn aim(&mut self, zone: Zone, times: &BlendTimes) {
        if zone.cube != self.cubes.1 {
            self.cubes = (self.cubes.1, zone.cube, 0.0);
        }
        Fade::aim(&mut self.exposure, zone.exposure, times.exposure);
        Fade::aim(&mut self.fog, zone.fog, times.fog);
        Fade::aim(&mut self.bloom_threshold, zone.bloom.map(|b| b.threshold), times.bloom_threshold);
        Fade::aim(&mut self.bloom, zone.bloom.map(|b| Vec3::new(b.level0, b.level1, b.saturation)), times.bloom);
    }

    fn tick(&mut self, dt: f32) {
        self.cubes.2 += dt;
        for since in [
            self.exposure.as_mut().map(|f| &mut f.since),
            self.fog.as_mut().map(|f| &mut f.since),
            self.bloom_threshold.as_mut().map(|f| &mut f.since),
            self.bloom.as_mut().map(|f| &mut f.since),
        ]
        .into_iter()
        .flatten()
        {
            *since += dt;
        }
    }

    fn live(&self, data: &Arc<Data>, settings: &AreaGradingSettings) -> AreaLive {
        let times = &settings.times;
        let (from, to, since) = self.cubes;
        let blend = progress(since, times.cube);
        AreaLive {
            cubes: (settings.strength > 0.0).then(|| CubeDraw {
                data: data.clone(),
                // Once the blend is over the first cube no longer counts.
                from: if blend >= 1.0 { to } else { from },
                to,
                area: Vec4::new(blend, data.lookup.x, data.lookup.y, settings.strength),
            }),
            exposure: self.exposure.map(|f| {
                let e = f.value(times.exposure);
                match settings.hold {
                    Hold::Max => Vec4::new(e.x, e.z, e.z, e.w),
                    Hold::Meter => e,
                }
            }),
            fog: self.fog.map(|f| f.value(times.fog)),
            bloom: self.bloom_threshold.zip(self.bloom).map(|(threshold, rest)| {
                let rest = rest.value(times.bloom);
                AreaBloom { threshold: threshold.value(times.bloom_threshold), level0: rest.x, level1: rest.y, saturation: rest.z }
            }),
        }
    }
}

/// The map's grading and its blends; empty on a map without a grading file.
#[derive(Resource, Default)]
pub(crate) struct AreaGrading {
    data: Option<Arc<Data>>,
    fades: Option<Fades>,
}

impl AreaGrading {
    /// The names of the map's color cubes.
    pub(crate) fn cube_names(&self) -> &[String] {
        self.data.as_ref().map(|d| d.names.as_slice()).unwrap_or_default()
    }

    /// This frame's values with the camera at `at`. The first zone applies at once.
    fn step(&mut self, at: Option<Vec3>, dt: f32, settings: &AreaGradingSettings) -> Option<AreaLive> {
        let data = self.data.as_ref()?;
        if let Some(fades) = &mut self.fades {
            fades.tick(dt);
        }
        if let Some(at) = at {
            let mut zone = data.zone(at);
            if let Some(cube) = settings.cube.as_ref().and_then(|name| data.names.iter().position(|n| n == name)) {
                zone.cube = cube;
            }
            match &mut self.fades {
                Some(fades) => fades.aim(zone, &settings.times),
                none => *none = Some(Fades::settled(zone)),
            }
        }
        self.fades.as_ref().map(|fades| fades.live(data, settings))
    }
}

/// This frame's values; all None without a grading.
#[derive(Resource, Clone, Default, ExtractResource)]
pub(crate) struct AreaLive {
    cubes: Option<CubeDraw>,
    /// Target, min, max and damping in place of the map's.
    pub exposure: Option<Vec4>,
    pub fog: Option<[Vec4; 2]>,
    pub bloom: Option<AreaBloom>,
}

#[derive(Clone)]
struct CubeDraw {
    data: Arc<Data>,
    from: usize,
    to: usize,
    /// Blend, lookup scale, lookup offset, strength.
    area: Vec4,
}

impl AreaLive {
    fn is_empty(&self) -> bool {
        self.cubes.is_none() && self.exposure.is_none() && self.fog.is_none() && self.bloom.is_none()
    }
}

/// At startup and on every map change.
pub(crate) fn load(
    config: Res<crate::config::Config>,
    retail: Res<RetailScene>,
    mut grading: ResMut<AreaGrading>,
    mut live: ResMut<AreaLive>,
) {
    *grading = AreaGrading::default();
    *live = AreaLive::default();
    let Some(map) = config.map_path.as_ref().and_then(|p| p.file_stem()).filter(|_| retail.0) else { return };
    let map = map.to_string_lossy();
    match Data::load(&config.asset_root, &map) {
        Some(Ok(data)) => {
            info!("AREA_GRADING map={map} cubes={} zones={}", data.names.len(), data.zones.len());
            grading.data = Some(Arc::new(data));
        }
        Some(Err(e)) => warn!("AREA_GRADING map={map}: not used, {e}"),
        None => {}
    }
}

pub(crate) fn follow(
    time: Res<Time>,
    cameras: Query<&GlobalTransform, With<crate::camera::GameplayCamera>>,
    settings: Res<AreaGradingSettings>,
    mut grading: ResMut<AreaGrading>,
    mut live: ResMut<AreaLive>,
    mut state: ResMut<FrameStateData>,
) {
    if grading.data.is_some() {
        let now = if settings.enabled {
            grading.step(cameras.iter().next().map(|c| c.translation()), time.delta_secs(), &settings)
        } else {
            grading.fades = None;
            None
        };
        match now {
            Some(now) => *live = now,
            None if !live.is_empty() => *live = AreaLive::default(),
            None => {}
        }
    }
    let fog = live.fog.unwrap_or_default();
    if state.area_fog != fog {
        state.area_fog = fog;
    }
}

/// The tone pass's group 1 with `AREA_CUBE` (retail_tone.wgsl).
pub(crate) fn cube_layout() -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        "area color cubes",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_3d(TextureSampleType::Float { filterable: true }),
                texture_3d(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
                uniform_buffer::<Vec4>(false),
            ),
        ),
    )
}

/// The one or two cubes in use on the GPU.
struct Loaded {
    data: Arc<Data>,
    cubes: [(usize, TextureView); 2],
    group: BindGroup,
}

#[derive(Resource)]
pub(crate) struct CubeGpu {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    area: Buffer,
    loaded: Option<Loaded>,
}

impl CubeGpu {
    /// The tone pass's group 1; None without a grading.
    pub(crate) fn group(&self) -> Option<&BindGroup> {
        self.loaded.as_ref().map(|l| &l.group)
    }
}

pub(crate) fn initialize(mut commands: Commands, device: Res<RenderDevice>) {
    commands.insert_resource(CubeGpu {
        layout: cube_layout(),
        sampler: device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            address_mode_u: AddressMode::ClampToEdge,
            address_mode_v: AddressMode::ClampToEdge,
            address_mode_w: AddressMode::ClampToEdge,
            ..default()
        }),
        area: device.create_buffer(&BufferDescriptor {
            label: Some("area color cubes"),
            size: 16,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }),
        loaded: None,
    });
}

pub(crate) fn upload(
    live: Res<AreaLive>,
    mut gpu: ResMut<CubeGpu>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    cache: Res<PipelineCache>,
) {
    let Some(draw) = &live.cubes else {
        if gpu.loaded.is_some() {
            gpu.loaded = None;
        }
        return;
    };
    let bytes: Vec<u8> = draw.area.to_array().into_iter().flat_map(f32::to_le_bytes).collect();
    queue.write_buffer(&gpu.area, 0, &bytes);
    let same = gpu.loaded.take().filter(|l| Arc::ptr_eq(&l.data, &draw.data));
    if same.as_ref().is_some_and(|l| l.cubes[0].0 == draw.from && l.cubes[1].0 == draw.to) {
        gpu.loaded = same;
        return;
    }
    let held = |index: usize| same.as_ref().and_then(|l| l.cubes.iter().find(|(i, _)| *i == index)).map(|(_, view)| view.clone());
    let from = held(draw.from).unwrap_or_else(|| cube_texture(&device, &queue, draw.data.cube(draw.from)));
    let to = if draw.to == draw.from {
        from.clone()
    } else {
        held(draw.to).unwrap_or_else(|| cube_texture(&device, &queue, draw.data.cube(draw.to)))
    };
    let group = device.create_bind_group(
        "area color cubes",
        &cache.get_bind_group_layout(&gpu.layout),
        &BindGroupEntries::sequential((&from, &to, &gpu.sampler, gpu.area.as_entire_binding())),
    );
    gpu.loaded = Some(Loaded { data: draw.data.clone(), cubes: [(draw.from, from), (draw.to, to)], group });
}

fn cube_texture(device: &RenderDevice, queue: &RenderQueue, rgba: &[u8]) -> TextureView {
    device
        .create_texture_with_data(
            queue,
            &TextureDescriptor {
                label: Some("area color cube"),
                size: Extent3d { width: CUBE_SIDE, height: CUBE_SIDE, depth_or_array_layers: CUBE_SIDE },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D3,
                format: TextureFormat::Rgba8Unorm,
                usage: TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            TextureDataOrder::LayerMajor,
            rgba,
        )
        .create_view(&TextureViewDescriptor::default())
}

#[cfg(test)]
#[path = "area_grading_tests.rs"]
mod tests;
