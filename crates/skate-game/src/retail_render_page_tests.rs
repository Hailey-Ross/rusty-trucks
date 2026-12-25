use super::*;
use bevy::render::render_resource::{BindingType, TextureSampleType};

/// The derive `WorldMaterial` had before the page bindings went manual: the fallback layout must match it.
#[derive(AsBindGroup)]
#[allow(dead_code)]
struct DerivedWorldMaterial {
    #[storage(0, read_only)]
    params: Handle<ShaderStorageBuffer>,
    #[storage(1, read_only)]
    slots: Handle<ShaderStorageBuffer>,
    #[storage(2, read_only)]
    frame_state: Handle<ShaderStorageBuffer>,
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
    #[texture(12, dimension = "cube_array")]
    cubes: Handle<Image>,
    #[uniform(13)]
    park: ParkDraw,
    #[texture(14)]
    #[sampler(15)]
    video_feed: Handle<Image>,
}

/// A plain Vulkan device with no optional features; `None` on a machine without one.
fn test_device() -> Option<RenderDevice> {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor { backends: wgpu::Backends::VULKAN, ..Default::default() });
    let adapter = bevy::tasks::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
    let (device, _queue) = bevy::tasks::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
    Some(RenderDevice::from(device))
}

/// A Vulkan device with the page array features the adapter has and its limits; `None` without one.
fn full_device() -> Option<RenderDevice> {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor { backends: wgpu::Backends::VULKAN, ..Default::default() });
    let adapter = bevy::tasks::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
        .inspect_err(|e| eprintln!("request_adapter: {e}"))
        .ok()?;
    let wanted = WgpuFeatures::TEXTURE_BINDING_ARRAY
        | WgpuFeatures::SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING
        | WgpuFeatures::TEXTURE_COMPRESSION_BC;
    let descriptor = wgpu::DeviceDescriptor {
        required_features: adapter.features() & wanted,
        required_limits: adapter.limits(),
        ..Default::default()
    };
    let (device, _queue) = bevy::tasks::block_on(adapter.request_device(&descriptor))
        .inspect_err(|e| eprintln!("request_device: {e}"))
        .ok()?;
    Some(RenderDevice::from(device))
}

/// wgpu validates the real layout (a binding array forbids a uniform buffer in the same group, wgpu-core
/// `validate_binding_arrays`); an invalid layout panics in wgpu's default error handler.
#[test]
fn both_layouts_are_accepted_by_a_device_with_the_features() {
    let Some(device) = full_device() else {
        eprintln!("no Vulkan adapter: layout creation skipped");
        return;
    };
    device.create_bind_group_layout("fixed pages", &world_layout_entries(&device, false, false));
    if !native_pages_allowed(device.features(), device.limits().max_binding_array_elements_per_shader_stage, None) {
        eprintln!("adapter lacks the page array features: array layout creation skipped");
        return;
    }
    device.create_bind_group_layout("page array", &world_layout_entries(&device, false, true));
    eprintln!("both page layouts created");
}

#[test]
fn native_pages_need_every_feature_the_limit_and_no_opt_out() {
    let all = WgpuFeatures::TEXTURE_BINDING_ARRAY
        | WgpuFeatures::SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING
        | WgpuFeatures::TEXTURE_COMPRESSION_BC;
    assert!(native_pages_allowed(all, PAGE_SLOTS, None));
    assert!(native_pages_allowed(all | WgpuFeatures::PUSH_CONSTANTS, 1_048_576, Some("1")));
    assert!(native_pages_allowed(all, PAGE_SLOTS, Some("")));
    assert!(!native_pages_allowed(all, PAGE_SLOTS, Some("0")));
    assert!(!native_pages_allowed(all, PAGE_SLOTS, Some(" 0 ")));
    assert!(!native_pages_allowed(all, PAGE_SLOTS - 1, None));
    assert!(!native_pages_allowed(all - WgpuFeatures::TEXTURE_BINDING_ARRAY, PAGE_SLOTS, None));
    assert!(!native_pages_allowed(
        all - WgpuFeatures::SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING,
        PAGE_SLOTS,
        None
    ));
    assert!(!native_pages_allowed(all - WgpuFeatures::TEXTURE_COMPRESSION_BC, PAGE_SLOTS, None));
    assert!(!native_pages_allowed(WgpuFeatures::empty(), u32::MAX, None));
}

#[test]
fn fallback_layout_matches_the_old_derive_and_the_array_layout_only_swaps_the_pages() {
    let Some(device) = test_device() else {
        eprintln!("no Vulkan adapter: layout comparison skipped");
        return;
    };
    let mut derived = DerivedWorldMaterial::bind_group_layout_entries(&device, false);
    derived.sort_by_key(|entry| entry.binding);
    let fallback = world_layout_entries(&device, false, false);
    assert_eq!(fallback, derived);
    assert_eq!(fallback.iter().map(|e| e.binding).collect::<Vec<_>>(), (0..=15).collect::<Vec<_>>());

    let array = world_layout_entries(&device, false, true);
    let expected: Vec<_> = derived
        .iter()
        .filter(|entry| !(4..=10).contains(&entry.binding))
        .map(|entry| {
            let mut entry = *entry;
            if entry.binding == 3 {
                entry.count = std::num::NonZeroU32::new(PAGE_SLOTS);
            }
            if let (13, BindingType::Buffer { ty, .. }) = (entry.binding, &mut entry.ty) {
                *ty = bevy::render::render_resource::BufferBindingType::Storage { read_only: true };
            }
            entry
        })
        .collect();
    assert_eq!(array, expected);
    let pages = array.iter().find(|entry| entry.binding == 3).unwrap();
    assert!(matches!(
        pages.ty,
        BindingType::Texture {
            sample_type: TextureSampleType::Float { filterable: true },
            view_dimension: TextureViewDimension::D2Array,
            multisampled: false
        }
    ));
    assert_eq!(pages.count.map(|c| c.get()), Some(128));
}
