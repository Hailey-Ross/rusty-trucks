use super::*;

fn all() -> WgpuFeatures {
    WgpuFeatures::TEXTURE_BINDING_ARRAY
        | WgpuFeatures::SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING
        | WgpuFeatures::TEXTURE_COMPRESSION_BC
}

fn gpu(driver: &str) -> PageArrayFallback {
    PageArrayFallback { adapter: "AMD Custom GPU 0405 (1002:163f)".into(), driver: driver.into() }
}

#[test]
fn choice_combines_env_toggle_marker_and_features() {
    let here = gpu("radv Mesa 24.3.0");
    let other_driver = gpu("radv Mesa 25.0.1");
    let base = Inputs { features: all(), max_array_elements: 128, env: None, texture_path: TexturePath::Automatic, marker: None, adapter: &here };
    assert_eq!(choose(&base), PagePath::Array);
    let fixed = |inputs: Inputs| matches!(choose(&inputs), PagePath::Fixed(_));
    assert!(fixed(Inputs { env: Some("0"), ..base }));
    assert!(fixed(Inputs { env: Some(" 0 "), ..base }));
    assert_eq!(choose(&Inputs { env: Some("1"), ..base }), PagePath::Array);
    assert!(fixed(Inputs { texture_path: TexturePath::Compatibility, ..base }));
    // The marker forces the fixed path only on the GPU and driver it names; a driver update tries the array again.
    assert!(fixed(Inputs { marker: Some(&here), ..base }));
    assert_eq!(choose(&Inputs { marker: Some(&other_driver), ..base }), PagePath::Array);
    assert!(fixed(Inputs { features: all() - WgpuFeatures::TEXTURE_BINDING_ARRAY, ..base }));
    assert!(fixed(Inputs { max_array_elements: 127, ..base }));
    // The reason names the strongest override first.
    assert_eq!(
        choose(&Inputs { env: Some("0"), texture_path: TexturePath::Compatibility, marker: Some(&here), ..base }),
        PagePath::Fixed("SKATE_NATIVE_PAGES=0".into())
    );
}

#[test]
fn guard_marks_only_a_failed_exit_between_array_and_ok() {
    let line = "REPORT_PAGES array\tC:\\Games\\Skate\\settings\\graphics.json\tAMD Custom GPU 0405 (1002:163f)\tradv Mesa 24.3.0\r";
    let mut guard = Guard::default();
    assert!(!guard.observe("2026-12-25 INFO world pages: binding array (adapter x, driver y)"));
    assert!(guard.marker(false).is_none(), "no array line, no marker");
    assert!(guard.observe(line));
    let (path, marker) = guard.marker(false).expect("crash during the array path");
    assert_eq!(path, &PathBuf::from("C:\\Games\\Skate\\settings\\graphics.json"));
    assert_eq!(marker, &gpu("radv Mesa 24.3.0"));
    assert!(guard.marker(true).is_none(), "a normal quit never marks");
    assert!(guard.observe("REPORT_PAGES ok"));
    assert!(guard.marker(false).is_none(), "a crash after the ok line is not the array's");
}

#[test]
fn marker_keeps_every_other_setting() {
    let dir = std::env::temp_dir().join(format!("page-guard-{}", std::process::id()));
    let path = dir.join("settings/graphics.json");
    let marker = gpu("radv Mesa 24.3.0");
    write_marker(&path, &marker).unwrap();
    let fresh: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(fresh["page_array_fallback"]["driver"], "radv Mesa 24.3.0");
    std::fs::write(&path, r#"{"width":1920,"future_field":{"a":1},"texture_path":"automatic"}"#).unwrap();
    write_marker(&path, &marker).unwrap();
    let kept: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!((kept["width"].as_u64(), kept["future_field"]["a"].as_u64()), (Some(1920), Some(1)));
    let saved: Saved = serde_json::from_value(kept).unwrap();
    assert_eq!(saved.page_array_fallback, Some(marker.clone()));
    std::fs::write(&path, "not json").unwrap();
    assert!(write_marker(&path, &marker).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "not json", "a broken file is left alone");
    let _ = std::fs::remove_dir_all(dir);
}

/// A Vulkan device with the page array features the adapter has and its limits; `None` without one.
fn full_device() -> Option<RenderDevice> {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor { backends: wgpu::Backends::VULKAN, ..Default::default() });
    let adapter = bevy::tasks::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
    let descriptor = wgpu::DeviceDescriptor {
        required_features: adapter.features() & all(),
        required_limits: adapter.limits(),
        ..Default::default()
    };
    let (device, _queue) = bevy::tasks::block_on(adapter.request_device(&descriptor)).ok()?;
    Some(RenderDevice::from(device))
}

/// The trial passes with the real layout and catches the layout that crashed the game (a uniform buffer beside the
/// binding array) as an error instead of a panic.
#[test]
fn trial_accepts_the_real_layout_and_catches_the_uniform_miss() {
    let Some(device) = full_device() else {
        eprintln!("no Vulkan adapter: trial skipped");
        return;
    };
    if !crate::retail_render::native_pages_allowed(device.features(), device.limits().max_binding_array_elements_per_shader_stage, None) {
        eprintln!("adapter lacks the page array features: trial skipped");
        return;
    }
    let real = crate::retail_render::world_layout_entries(&device, false, true);
    assert_eq!(trial(&device, &real), Ok(()));
    let mut uniform = real.clone();
    for entry in uniform.iter_mut().filter(|e| e.binding == 13) {
        if let bevy::render::render_resource::BindingType::Buffer { ty, .. } = &mut entry.ty {
            *ty = bevy::render::render_resource::BufferBindingType::Uniform;
        }
    }
    let error = trial(&device, &uniform).expect_err("uniform buffer beside a binding array");
    eprintln!("trial error as logged: {error}");
    assert!(error.contains("Validation Error: ") && error.len() > "Validation Error: ".len(), "the cause is in the line: {error}");
    assert_eq!(trial(&device, &real), Ok(()), "the scopes were all popped");
}
