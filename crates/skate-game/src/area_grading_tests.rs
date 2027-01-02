use super::*;
use naga_oil::compose::{ComposableModuleDescriptor, Composer, NagaModuleDescriptor, ShaderDefValue};

/// Three zones along x, 8 m each from x = -10: 0 and 1 share cube `a`, 1 and 2 share the bloom.
fn file() -> serde_json::Value {
    let zone = |cube: usize, v: f32, bloom: f32| {
        serde_json::json!({"cube": cube, "exposure": [0.25, 0.1, 1.0 + v, 0.15], "sky": [1.0, 1.0],
            "fog": {"ramp": [v, 0.0, 1.0, 0.0], "colour": [v, v, v, -v]},
            "bloom": {"threshold": bloom, "scale": 1.0, "level0": bloom, "level1": bloom, "saturation": 1.0 + bloom}})
    };
    serde_json::json!({"cubes": ["a", "b"], "lookup": {"scale": 0.96875, "offset": 0.015625}, "bloom": true,
        "zones": [zone(0, 0.0, 0.0), zone(0, 0.0, 0.5), zone(1, 1.0, 0.5)],
        "grid": {"x0": -10.0, "z0": 100.0, "cell": 8.0, "width": 3, "height": 2}})
}

fn parse(json: &serde_json::Value, cube_bytes: usize, cells: Option<&[u8]>) -> Result<Data, String> {
    Data::parse(json.to_string().as_bytes(), vec![7; cube_bytes], cells.map(<[u8]>::to_vec))
}

fn grading() -> AreaGrading {
    let data = parse(&file(), 2 * CUBE_BYTES, Some(&[0, 1, 2, 2, 1, 0])).unwrap();
    AreaGrading { data: Some(Arc::new(data)), fades: None }
}

const IN_ZONE: [Vec3; 3] = [Vec3::new(-9.0, 0.0, 101.0), Vec3::new(-1.0, 0.0, 101.0), Vec3::new(7.0, 0.0, 101.0)];

#[test]
fn a_zone_is_the_cell_under_the_camera_and_zone_0_outside() {
    let data = grading().data.unwrap();
    let at = |x: f32, z: f32| data.zones.iter().position(|zone| *zone == data.zone(Vec3::new(x, 50.0, z))).unwrap();
    assert_eq!([at(-9.0, 101.0), at(-1.0, 101.0), at(7.0, 101.0)], [0, 1, 2]);
    assert_eq!([at(-9.0, 109.0), at(-1.0, 109.0), at(7.0, 109.0)], [2, 1, 0]);
    assert_eq!(at(13.9, 107.9), 2);
    for (x, z) in [(14.5, 101.0), (-10.1, 109.0), (-9.0, 116.5), (-9.0, 99.9), (1e6, 1e6), (f32::NAN, 101.0)] {
        assert_eq!(at(x, z), 0, "{x} {z}");
    }
}

#[test]
fn a_file_with_a_bad_size_or_value_is_refused() {
    let cells: &[u8] = &[0, 1, 2, 2, 1, 0];
    assert!(parse(&file(), 2 * CUBE_BYTES, Some(cells)).is_ok());
    assert!(parse(&file(), 2 * CUBE_BYTES - 1, Some(cells)).is_err(), "half a texel");
    assert!(parse(&file(), CUBE_BYTES, Some(cells)).is_err(), "a cube short");
    assert!(parse(&file(), 0, Some(cells)).is_err());
    assert!(parse(&file(), 2 * CUBE_BYTES, Some(&cells[..5])).is_err(), "a cell short");
    assert!(parse(&file(), 2 * CUBE_BYTES, None).is_err(), "no zones file");
    assert!(parse(&file(), 2 * CUBE_BYTES, Some(&[0, 1, 2, 2, 1, 3])).is_err(), "no such zone");
    assert!(Data::parse(b"{", Vec::new(), None).is_err());
    let changed = |path: &str, value: serde_json::Value| {
        let mut json = file();
        *json.pointer_mut(path).unwrap() = value;
        parse(&json, 2 * CUBE_BYTES, Some(cells))
    };
    assert!(changed("/zones/2/cube", serde_json::json!(2)).is_err(), "no such cube");
    assert!(changed("/zones/0/exposure", serde_json::json!([0.25, 2.0, 1.0, 0.15])).is_err(), "max below min");
    assert!(changed("/grid/cell", serde_json::json!(0.0)).is_err());
    assert!(changed("/zones", serde_json::json!([])).is_err());
    assert!(changed("/bloom", serde_json::json!(false)).unwrap().zones.iter().all(|z| z.bloom.is_none()));
    let one = changed("/grid", serde_json::Value::Null).unwrap();
    assert_eq!(one.zone(Vec3::splat(1e5)), one.zones[0], "no grid: one zone everywhere");
}

#[test]
fn the_first_zone_applies_at_once_and_a_change_restarts_only_what_differs() {
    assert_eq!(AreaGradingSettings::default().hold, Hold::Meter);
    let settings = AreaGradingSettings { hold: Hold::Max, ..default() };
    let mut g = grading();
    let live = g.step(Some(IN_ZONE[0]), 0.0, &settings).unwrap();
    assert_eq!(live.cubes.as_ref().unwrap().area, Vec4::new(1.0, 0.96875, 0.015625, 1.0));
    assert_eq!(live.exposure, Some(Vec4::new(0.25, 1.0, 1.0, 0.15)), "held at the max");
    assert_eq!(live.fog.unwrap()[0].w, 1.0);
    g.step(Some(IN_ZONE[1]), 0.1, &settings);
    let live = g.step(Some(IN_ZONE[1]), 0.125, &settings).unwrap();
    assert_eq!(live.cubes.unwrap().area.x, 1.0, "the same cube");
    let bloom = live.bloom.unwrap();
    assert_eq!((bloom.threshold, bloom.level0), (0.25, 0.03125));
    g.step(Some(IN_ZONE[2]), 0.0, &settings);
    let live = g.step(Some(IN_ZONE[2]), 0.9, &settings).unwrap();
    let cubes = live.cubes.unwrap();
    assert_eq!((cubes.from, cubes.to), (0, 1));
    assert!((cubes.area.x - 0.5).abs() < 1e-5);
    assert_eq!(live.exposure.unwrap().z, 2.0, "at once");
    assert!((live.fog.unwrap()[1].x - 0.18).abs() < 1e-5);
    assert_eq!(live.bloom.unwrap().threshold, 0.5);
}

#[test]
fn the_blends_take_the_same_time_at_any_frame_rate() {
    let settings = AreaGradingSettings { times: BlendTimes { exposure: 3.0, ..default() }, ..default() };
    let run = |fps: usize| {
        let mut g = grading();
        g.step(Some(IN_ZONE[0]), 0.0, &settings);
        let mut live = None;
        // Half a second toward zone 2, then back toward zone 1 before those blends end.
        for (zone, halves) in [(2, 1), (1, 2)] {
            g.step(Some(IN_ZONE[zone]), 0.0, &settings);
            for _ in 0..fps / 2 * halves {
                live = g.step(Some(IN_ZONE[zone]), 1.0 / fps as f32, &settings);
            }
        }
        let live = live.unwrap();
        let (cubes, bloom) = (live.cubes.unwrap(), live.bloom.unwrap());
        assert_eq!((cubes.from, cubes.to), (1, 0), "{fps} fps");
        [cubes.area.x, live.exposure.unwrap().z, live.fog.unwrap()[0].x, live.fog.unwrap()[1].w, bloom.threshold, bloom.level0]
    };
    let slow = run(20);
    for fps in [30, 60, 144, 400] {
        for (i, (a, b)) in slow.iter().zip(run(fps)).enumerate() {
            assert!((a - b).abs() < 1e-3, "value {i} at {fps} fps: {b}, {a} at 20");
        }
    }
    assert!((slow[0] - 1.0 / 1.8).abs() < 1e-3);
    assert!((slow[2] - 0.08).abs() < 1e-3, "0.1 of the way there, then 0.2 of the way back");
}

#[test]
fn the_settings_choose_the_cube_the_strength_and_the_hold() {
    let mut settings = AreaGradingSettings { cube: Some("b".into()), strength: 0.5, hold: Hold::Meter, ..default() };
    let live = grading().step(Some(IN_ZONE[0]), 0.0, &settings).unwrap();
    let cubes = live.cubes.unwrap();
    assert_eq!((cubes.to, cubes.area.w), (1, 0.5));
    assert_eq!(live.exposure, Some(Vec4::new(0.25, 0.1, 1.0, 0.15)));
    settings.cube = Some("none of them".into());
    assert_eq!(grading().step(Some(IN_ZONE[0]), 0.0, &settings).unwrap().cubes.unwrap().to, 0);
    settings.strength = 0.0;
    let live = grading().step(Some(IN_ZONE[0]), 0.0, &settings).unwrap();
    assert!(live.cubes.is_none() && live.fog.is_some());
    for hold in [Hold::Max, Hold::Meter] {
        assert_eq!(Hold::parse(hold.name()), Some(hold));
        assert!(skate_mods::world_tuning::AREA_EXPOSURE_HOLDS.contains(&hold.name()));
    }
}

#[test]
fn without_a_grading_nothing_is_written_and_turning_it_off_clears_the_fog() {
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<AreaGradingSettings>()
        .init_resource::<AreaGrading>()
        .init_resource::<AreaLive>()
        .init_resource::<FrameStateData>()
        .add_systems(Update, follow);
    app.world_mut().spawn((crate::camera::GameplayCamera, GlobalTransform::from_translation(IN_ZONE[2])));
    app.update();
    assert!(app.world().resource::<AreaLive>().is_empty());
    assert_eq!(app.world().resource::<FrameStateData>().area_fog, [Vec4::ZERO; 2]);
    app.insert_resource(grading());
    app.update();
    assert_eq!(app.world().resource::<FrameStateData>().area_fog, [Vec4::new(1.0, 0.0, 1.0, 1.0), Vec4::new(1.0, 1.0, 1.0, -1.0)]);
    app.world_mut().resource_mut::<AreaGradingSettings>().enabled = false;
    app.update();
    assert!(app.world().resource::<AreaLive>().is_empty());
    assert_eq!(app.world().resource::<FrameStateData>().area_fog, [Vec4::ZERO; 2]);
}

fn tone_module(defs: &[&str]) -> naga::Module {
    let defs: std::collections::HashMap<String, ShaderDefValue> =
        defs.iter().map(|d| (d.to_string(), ShaderDefValue::Bool(true))).collect();
    let mut composer = Composer::default().with_capabilities(naga::valid::Capabilities::all());
    composer
        .add_composable_module(ComposableModuleDescriptor {
            source: include_str!("../../../vendor/bevy_core_pipeline/src/fullscreen_vertex_shader/fullscreen.wgsl"),
            file_path: "fullscreen",
            shader_defs: defs.clone(),
            ..Default::default()
        })
        .map(|_| ())
        .unwrap();
    let module = composer
        .make_naga_module(NagaModuleDescriptor {
            source: include_str!("retail_tone.wgsl"),
            file_path: "retail_tone",
            shader_defs: defs,
            ..Default::default()
        })
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&composer)));
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&module).unwrap();
    module
}

#[test]
fn the_tone_shader_validates_with_the_cubes() {
    let group_1 = |module: &naga::Module| module.global_variables.iter().filter(|(_, v)| v.binding.as_ref().is_some_and(|b| b.group == 1)).count();
    for see_through in [&[][..], &["SEE_THROUGH"]] {
        assert_eq!(group_1(&tone_module(see_through)), 0);
        assert_eq!(group_1(&tone_module(&[see_through, &["AREA_CUBE"]].concat())), cube_layout().entries.len());
    }
}

/// The tone shader without its `AREA_CUBE` parts is the one from before them. A change to the shared part on purpose
/// takes a new number here.
#[test]
fn the_tone_shader_without_the_cubes_is_unchanged() {
    let source = include_str!("retail_tone.wgsl").replace("\r\n", "\n");
    let (mut kept, mut skipping) = (Vec::new(), false);
    for line in source.split('\n') {
        match line {
            "#ifdef AREA_CUBE" => skipping = true,
            "#endif" if skipping => skipping = false,
            _ if skipping => {}
            _ => kept.push(line),
        }
    }
    let hash = kept.join("\n").bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    assert_eq!(hash, 0xa5a9_e0a0_02f1_1301);
}
