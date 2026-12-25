//! Big texture arrays (the retail map's texture pages, up to ~440 MB each) go to the GPU a few layers per frame.
//! Bevy uploads an image whole in the frame it is prepared, which froze the loading screen for 60-110 ms per page at
//! the end of a map change. Such an image is published without data (Bevy only allocates the texture) and its layers
//! are written here within the render upload budget (`map_render::render_upload_budget`); the map change and the
//! startup loading screen wait until it is done (`map_render::render_upload_backlog`).
use bevy::prelude::*;
use bevy::render::render_asset::{RenderAssetBytesPerFrameLimiter, RenderAssets};
use bevy::render::render_resource::{Extent3d, Origin3d, TexelCopyBufferLayout, TexelCopyTextureInfo, TextureAspect,
    TextureFormat, TextureViewDimension};
use bevy::render::renderer::RenderQueue;
use bevy::render::texture::GpuImage;
use std::sync::{Mutex, atomic::{AtomicBool, Ordering::Relaxed}};
use std::time::{Duration, Instant};

struct Pending {
    id: AssetId<Image>,
    bytes: Vec<u8>,
    format: TextureFormat,
    width: u32,
    height: u32,
    layers: u32,
    /// The image's whole layer count and the first layer written (0 for a deferred upload; a replaced layer's index).
    total: u32,
    first: u32,
    levels: u32,
    next: u32,
    queued: Instant,
    started: bool,
}

static QUEUE: Mutex<Vec<Pending>> = Mutex::new(Vec::new());
static BUSY: AtomicBool = AtomicBool::new(false);
/// An image that never reaches the render world (its map was retired first) is dropped after this.
const ABANDON: Duration = Duration::from_secs(60);

/// Layers are still to be written.
pub(crate) fn busy() -> bool {
    BUSY.load(Relaxed)
}

/// Page storage formats the layer writer knows (native pages, b1142 section 3).
fn writable(format: TextureFormat, width: u32, height: u32) -> bool {
    let (bw, bh) = format.block_dimensions();
    matches!(format, TextureFormat::Rgba8Unorm | TextureFormat::Bc1RgbaUnorm | TextureFormat::Bc3RgbaUnorm)
        && width % bw == 0 && height % bh == 0
}

/// Called as `id` goes into `Assets<Image>`: a 2D array in a writable format larger than the frame budget keeps its
/// texture description and hands its layer-major bytes to the render world's writer.
pub(crate) fn defer(id: AssetId<Image>, image: &mut Image) {
    let Some(budget) = crate::map_render::render_upload_budget() else { return };
    let d = &image.texture_descriptor;
    let array = image.texture_view_descriptor.as_ref().and_then(|v| v.dimension) == Some(TextureViewDimension::D2Array);
    if !array || !writable(d.format, d.size.width, d.size.height) || d.size.depth_or_array_layers < 2
        || image.data_order != bevy::render::render_resource::TextureDataOrder::LayerMajor
        || image.data.as_ref().is_none_or(|b| b.len() <= budget) {
        return;
    }
    let (format, width, height, layers, levels) =
        (d.format, d.size.width, d.size.height, d.size.depth_or_array_layers, d.mip_level_count);
    let bytes = image.data.take().expect("checked above");
    if bytes.len() != layer_bytes(format, width, height, levels) * layers as usize {
        image.data = Some(bytes);
        return;
    }
    BUSY.store(true, Relaxed);
    QUEUE.lock().unwrap_or_else(|e| e.into_inner())
        .push(Pending { id, bytes, format, width, height, layers, total: layers, first: 0, levels, next: 0,
            queued: Instant::now(), started: false });
}

/// Replaces one layer (with its mip chain, layer-major) of an already published array image, after any upload of that
/// image still queued (team brand billboards, research b1068). Dropped if the image's format differs.
#[allow(clippy::too_many_arguments)]
pub(crate) fn replace_layer(id: AssetId<Image>, layer: u32, total: u32, format: TextureFormat, width: u32, height: u32,
    levels: u32, bytes: Vec<u8>) {
    if !writable(format, width, height) || bytes.len() != layer_bytes(format, width, height, levels) || layer >= total {
        warn!("replace_layer: {} bytes do not fit a {width}x{height} {format:?} layer with {levels} levels", bytes.len());
        return;
    }
    BUSY.store(true, Relaxed);
    QUEUE.lock().unwrap_or_else(|e| e.into_inner())
        .push(Pending { id, bytes, format, width, height, layers: 1, total, first: layer, levels, next: 0,
            queued: Instant::now(), started: false });
}

fn mip(size: u32, level: u32) -> u32 {
    (size >> level).max(1)
}

/// One level's copy as wgpu's `create_texture_with_data` makes it (wgpu `util/device.rs:118-157`): the physical size
/// in whole blocks, `width_blocks * block_bytes` per row, `height_blocks` rows.
#[derive(Debug, PartialEq)]
struct LevelCopy {
    size: Extent3d,
    bytes_per_row: u32,
    rows: u32,
    len: usize,
}

fn level_copy(format: TextureFormat, width: u32, height: u32, level: u32) -> LevelCopy {
    let size = Extent3d { width: mip(width, level), height: mip(height, level), depth_or_array_layers: 1 }
        .physical_size(format);
    let (bw, bh) = format.block_dimensions();
    let bytes_per_row = size.width / bw * format.block_copy_size(None).unwrap_or(4);
    let rows = size.height / bh;
    LevelCopy { size, bytes_per_row, rows, len: bytes_per_row as usize * rows as usize }
}

fn layer_bytes(format: TextureFormat, width: u32, height: u32, levels: u32) -> usize {
    (0..levels).map(|m| level_copy(format, width, height, m).len).sum()
}

/// Writes one layer's mip chain (`bytes` holds exactly that layer) into array layer `z`.
#[allow(clippy::too_many_arguments)]
fn write_layer(queue: &wgpu::Queue, texture: &wgpu::Texture, format: TextureFormat, width: u32, height: u32,
    levels: u32, z: u32, bytes: &[u8]) {
    let mut offset = 0;
    for level in 0..levels {
        let copy = level_copy(format, width, height, level);
        queue.write_texture(
            TexelCopyTextureInfo { texture, mip_level: level, origin: Origin3d { x: 0, y: 0, z }, aspect: TextureAspect::All },
            &bytes[offset..offset + copy.len],
            TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(copy.bytes_per_row), rows_per_image: Some(copy.rows) },
            copy.size,
        );
        offset += copy.len;
    }
}

/// Render world, after `PrepareAssets`: write whole layers of the queued images until the frame's budget is used
/// (at least one layer a frame).
pub(crate) fn write_layers(images: Res<RenderAssets<GpuImage>>, queue: Res<RenderQueue>,
    limiter: Res<RenderAssetBytesPerFrameLimiter>) {
    let mut pending = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    if pending.is_empty() {
        BUSY.store(false, Relaxed);
        return;
    }
    let max = limiter.max_bytes.unwrap_or(usize::MAX);
    let mut left = max.saturating_sub(limiter.bytes_written.load(Relaxed));
    let (mut wrote, mut written) = (false, 0usize);
    let mut unfinished: Vec<AssetId<Image>> = Vec::new();
    pending.retain_mut(|p| {
        // A replaced layer waits for the image's own upload queued before it.
        if unfinished.contains(&p.id) {
            return true;
        }
        let Some(gpu) = images.get(p.id) else {
            // Retired after its writes began, or never prepared at all.
            let keep = !p.started && p.queued.elapsed() < ABANDON;
            if keep {
                unfinished.push(p.id);
            }
            return keep;
        };
        if gpu.size.depth_or_array_layers != p.total || gpu.mip_level_count != p.levels {
            return false;
        }
        if gpu.texture_format != p.format {
            warn!("layered upload dropped: {}x{}x{} image is {:?}, its {} queued layers are {:?}", gpu.size.width,
                gpu.size.height, p.total, gpu.texture_format, p.layers, p.format);
            return false;
        }
        p.started = true;
        let per_layer = layer_bytes(p.format, p.width, p.height, p.levels);
        while p.next < p.layers && (!wrote || left >= per_layer) {
            let offset = p.next as usize * per_layer;
            write_layer(&queue, &gpu.texture, p.format, p.width, p.height, p.levels, p.first + p.next,
                &p.bytes[offset..offset + per_layer]);
            p.next += 1;
            left = left.saturating_sub(per_layer);
            written += per_layer;
            wrote = true;
        }
        let more = p.next < p.layers;
        if more {
            unfinished.push(p.id);
        }
        more
    });
    if limiter.max_bytes.is_some() {
        limiter.bytes_written.fetch_add(written, Relaxed);
    }
    BUSY.store(!pending.is_empty(), Relaxed);
}

/// Logs every image added with more bytes than the frame budget that still carries its data, so it goes to the GPU
/// whole in one frame (doc 49, "Upload burst at start-up").
pub(crate) fn log_whole_uploads(mut events: MessageReader<AssetEvent<Image>>, images: Res<Assets<Image>>) {
    let Some(budget) = crate::map_render::render_upload_budget() else { return };
    for event in events.read() {
        let AssetEvent::Added { id } = event else { continue };
        let Some(image) = images.get(*id) else { continue };
        let Some(len) = image.data.as_ref().map(Vec::len).filter(|len| *len > budget) else { continue };
        let d = &image.texture_descriptor;
        let dim = image.texture_view_descriptor.as_ref().and_then(|v| v.dimension);
        eprintln!("UPLOAD_WHOLE id={id:?} bytes={len} size={}x{}x{} levels={} format={:?} view={dim:?}",
            d.size.width, d.size.height, d.size.depth_or_array_layers, d.mip_level_count, d.format);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RGBA: TextureFormat = TextureFormat::Rgba8Unorm;
    const BC1: TextureFormat = TextureFormat::Bc1RgbaUnorm;
    const BC3: TextureFormat = TextureFormat::Bc3RgbaUnorm;

    #[test]
    fn layer_bytes_sum_the_mip_chain() {
        assert_eq!(layer_bytes(RGBA, 4, 2, 3), 4 * 2 * 4 + 2 * 1 * 4 + 1 * 1 * 4);
        assert_eq!(layer_bytes(RGBA, 1, 1, 1), 4);
    }

    #[test]
    fn bc_layers_count_whole_blocks_down_to_one() {
        assert_eq!(layer_bytes(BC1, 4, 4, 3), 8 + 8 + 8);
        assert_eq!(layer_bytes(BC3, 4, 4, 3), 16 + 16 + 16);
        assert_eq!(layer_bytes(BC1, 8, 8, 4), 2 * 2 * 8 + 8 + 8 + 8);
        assert_eq!(layer_bytes(BC3, 256, 128, 9), [64 * 32, 32 * 16, 16 * 8, 8 * 4, 4 * 2, 2, 1, 1, 1].iter().sum::<usize>() * 16);
        assert_eq!(level_copy(BC1, 8, 8, 2), LevelCopy { size: Extent3d { width: 4, height: 4, depth_or_array_layers: 1 },
            bytes_per_row: 8, rows: 1, len: 8 });
        assert_eq!(level_copy(BC3, 16, 8, 1), LevelCopy { size: Extent3d { width: 8, height: 4, depth_or_array_layers: 1 },
            bytes_per_row: 32, rows: 1, len: 32 });
        assert!(writable(BC1, 8, 8) && writable(BC3, 4, 12) && !writable(BC1, 6, 8) && writable(RGBA, 3, 5));
        assert!(!writable(TextureFormat::Rgba8UnormSrgb, 8, 8) && !writable(TextureFormat::Bc7RgbaUnorm, 8, 8));
    }

    /// The RGBA8 copies are the ones written before BC support: `w * h * 4` bytes, `w * 4` per row, `h` rows.
    #[test]
    fn rgba8_copies_match_the_old_math() {
        for (width, height) in [(1u32, 1u32), (3, 5), (4, 2), (256, 256), (512, 128), (100, 300)] {
            let levels = 32 - width.max(height).leading_zeros();
            let mut old_layer = 0;
            for level in 0..levels {
                let (w, h) = (mip(width, level), mip(height, level));
                let len = w as usize * h as usize * 4;
                assert_eq!(level_copy(RGBA, width, height, level), LevelCopy {
                    size: Extent3d { width: w, height: h, depth_or_array_layers: 1 }, bytes_per_row: w * 4, rows: h, len });
                old_layer += len;
            }
            assert_eq!(layer_bytes(RGBA, width, height, levels), old_layer);
        }
    }

    /// A 2-layer 8x8 BC1 array with 4 levels goes up through `write_layer` without a validation error and reads back
    /// as written. Skipped without a Vulkan adapter with BC support.
    #[test]
    fn bc1_array_uploads_through_write_layer() {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor { backends: wgpu::Backends::VULKAN, ..Default::default() });
        let Ok(adapter) = bevy::tasks::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())) else {
            eprintln!("no Vulkan adapter: BC upload skipped");
            return;
        };
        if !adapter.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC) {
            eprintln!("adapter lacks BC compression: BC upload skipped");
            return;
        }
        let descriptor = wgpu::DeviceDescriptor { required_features: wgpu::Features::TEXTURE_COMPRESSION_BC, ..Default::default() };
        let Ok((device, queue)) = bevy::tasks::block_on(adapter.request_device(&descriptor)) else {
            eprintln!("request_device failed: BC upload skipped");
            return;
        };
        let (size, layers, levels) = (8, 2, 4);
        device.push_error_scope(wgpu::ErrorFilter::Validation);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("bc1 test array"),
            size: Extent3d { width: size, height: size, depth_or_array_layers: layers },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: BC1,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let per_layer = layer_bytes(BC1, size, size, levels);
        assert_eq!(per_layer, 56);
        let bytes: Vec<u8> = (0..per_layer * layers as usize).map(|i| (i * 7 + i / 13) as u8).collect();
        for z in 0..layers {
            let offset = z as usize * per_layer;
            write_layer(&queue, &texture, BC1, size, size, levels, z, &bytes[offset..offset + per_layer]);
        }
        const PITCH: u32 = 256;
        let slot = |z: u32, level: u32| ((z * levels + level) * PITCH * 2) as u64;
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("bc1 readback"),
            size: slot(layers, 0),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        for z in 0..layers {
            for level in 0..levels {
                let copy = level_copy(BC1, size, size, level);
                encoder.copy_texture_to_buffer(
                    TexelCopyTextureInfo { texture: &texture, mip_level: level, origin: Origin3d { x: 0, y: 0, z },
                        aspect: TextureAspect::All },
                    wgpu::TexelCopyBufferInfo { buffer: &readback, layout: TexelCopyBufferLayout {
                        offset: slot(z, level), bytes_per_row: Some(PITCH), rows_per_image: Some(copy.rows) } },
                    copy.size,
                );
            }
        }
        queue.submit([encoder.finish()]);
        readback.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map readback"));
        device.poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let error = bevy::tasks::block_on(device.pop_error_scope());
        assert!(error.is_none(), "validation error: {error:?}");
        let data = readback.slice(..).get_mapped_range();
        let mut offset = 0;
        for z in 0..layers {
            for level in 0..levels {
                let copy = level_copy(BC1, size, size, level);
                for row in 0..copy.rows {
                    let at = (slot(z, level) + (row * PITCH) as u64) as usize;
                    let row_len = copy.bytes_per_row as usize;
                    assert_eq!(&data[at..at + row_len], &bytes[offset..offset + row_len], "layer {z} level {level} row {row}");
                    offset += row_len;
                }
            }
        }
        assert_eq!(offset, bytes.len());
    }
}
