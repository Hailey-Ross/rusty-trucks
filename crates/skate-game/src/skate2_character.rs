//! Skate 2's shading of its skater, clothes, board and hair, from the named values its setup writes into
//! private/character-lighting.json (`materials[].skate2`, `skate2_lights`).
use bevy::{
    asset::embedded_asset,
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};
use serde::Deserialize;
use std::collections::HashMap;

pub(crate) struct Skate2CharacterPlugin;
impl Plugin for Skate2CharacterPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "skate2_character.wgsl");
        app.init_resource::<Skate2Look>().add_plugins(MaterialPlugin::<Skate2CharacterMaterial>::default());
    }
}

/// What a mod can change. Read when a material is built.
#[derive(Resource, Clone, Debug, PartialEq)]
pub(crate) struct Skate2Look {
    /// A key of `skate2_lights.locations`. It says whether the ambient light comes from the map or is its own.
    pub location: String,
    /// The key light comes from the map's sun instead of the location's.
    pub follow_map_sun: bool,
    /// The stored exposure instead of the scene's, which the world around the skater has.
    pub own_exposure: bool,
    /// Hair highlights in the stored highlight color instead of the model's own tint.
    pub stored_highlight: bool,
}
impl Default for Skate2Look {
    fn default() -> Self {
        Self { location: "freeskate".into(), follow_map_sun: true, own_exposure: false, stored_highlight: false }
    }
}

/// The character editor's color. The model's base color already holds a tint for skin and hair, so this is not
/// multiplied on top of it.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Skate2Color {
    #[allow(dead_code)]
    pub base: [f32; 3],
    pub highlight: [f32; 3],
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Skate2Lit {
    pub brightness: f32,
    pub rim_fresnel: f32,
    pub key_color: [f32; 3],
    pub key_fresnel: f32,
    pub key_spec_color: [f32; 3],
    pub key_spec_power: f32,
    pub rim_spec_color: [f32; 3],
    pub rim_spec_power: f32,
    pub ambient_scale: f32,
    pub rim_color: [f32; 3],
    /// Skin and face only.
    #[allow(dead_code)]
    pub color: Option<Skate2Color>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Skate2Hair {
    pub spec_power: f32,
    pub ambient_scale: f32,
    pub color: Skate2Color,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "shader", rename_all = "snake_case")]
pub(crate) enum Skate2Values {
    Skin(Skate2Lit),
    Face(Skate2Lit),
    Cloth(Skate2Lit),
    /// Shoes, eyes, trucks and wheels.
    Surface(Skate2Lit),
    Hair(Skate2Hair),
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Skate2Location {
    /// Inferred: points from the skater toward the sun.
    pub sun_position: [f32; 3],
    pub default_sh: [[f32; 3]; 9],
    pub use_world_sh_probes: bool,
}

/// Skate 2's part of character-lighting.json.
#[derive(Resource, Clone, Debug)]
pub(crate) struct Skate2Lighting {
    pub materials: HashMap<String, Skate2Values>,
    pub locations: HashMap<String, Skate2Location>,
    pub exposure: f32,
}
impl Skate2Lighting {
    /// `None` for the file of another game, or one written before these values were.
    pub(crate) fn parse(bytes: &[u8]) -> Result<Option<Self>, String> {
        #[derive(Deserialize)]
        struct Entry {
            skate2: Option<serde_json::Value>,
        }
        #[derive(Deserialize)]
        struct Lights {
            locations: HashMap<String, serde_json::Value>,
            exposure: f32,
        }
        #[derive(Deserialize)]
        struct File {
            #[serde(default)]
            materials: HashMap<String, Entry>,
            skate2_lights: Option<serde_json::Value>,
        }
        let file: File = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let mut materials = HashMap::new();
        for (name, entry) in file.materials {
            let Some(raw) = entry.skate2 else { continue };
            let values = serde_json::from_value(raw).map_err(|e| format!("skate2 values of {name}: {e}"))?;
            materials.insert(name, values);
        }
        if materials.is_empty() {
            return Ok(None);
        }
        let lights = file.skate2_lights.ok_or("missing field `skate2_lights`")?;
        let lights: Lights = serde_json::from_value(lights).map_err(|e| format!("skate2_lights: {e}"))?;
        let mut locations = HashMap::new();
        for (key, raw) in lights.locations {
            let location = serde_json::from_value(raw).map_err(|e| format!("skate2_lights {key}: {e}"))?;
            locations.insert(key, location);
        }
        Ok(Some(Self { materials, locations, exposure: lights.exposure }))
    }

    /// The material for the glb's material `name`, or `None` when the file has no values for it. `light`: the map's sun
    /// and the scene exposure, `sh`: the map's ambient, both as the Skate 3 material gets them.
    pub(crate) fn material(
        &self, name: &str, look: &Skate2Look, light: Vec4, sh: [Vec4; 9], source: &StandardMaterial,
    ) -> Result<Option<Skate2CharacterMaterial>, String> {
        let Some(values) = self.materials.get(name) else { return Ok(None) };
        let location = self.locations.get(&look.location)
            .ok_or_else(|| format!("skate2_lights has no location {}", look.location))?;
        let params = Skate2Params::new(values, location, self.exposure, look, light, sh);
        Ok(Some(Skate2CharacterMaterial::new(params, location.use_world_sh_probes, source)))
    }
}

/// Slots: skate2_character.wgsl. `light`, `tint` and `options` stay first for retail_character_depth.wgsl.
#[derive(Clone, Debug, Default, ShaderType)]
pub(crate) struct Skate2Params {
    pub light: Vec4,
    pub tint: Vec4,
    pub options: Vec4,
    pub sun: Vec4,
    pub settings: Vec4,
    pub rates: Vec4,
    pub key_color: Vec4,
    pub key_gloss: Vec4,
    pub rim_color: Vec4,
    pub rim_gloss: Vec4,
    pub highlight: Vec4,
    pub sh: [Vec4; 9],
    /// The depth shader's uniform is this much longer.
    pub spare: [Vec4; 2],
}
impl Skate2Params {
    fn new(
        values: &Skate2Values, location: &Skate2Location, exposure: f32, look: &Skate2Look, light: Vec4, sh: [Vec4; 9],
    ) -> Self {
        let lane = |v: [f32; 3], w: f32| Vec3::from_array(v).extend(w);
        let sun = Vec3::from_array(location.sun_position).normalize_or_zero();
        let own_sun = !look.follow_map_sun && sun != Vec3::ZERO;
        let mut params = Self {
            light,
            tint: Vec4::ONE,
            options: Vec4::new(0., 0., -1., 0.),
            sun: if own_sun { sun.extend(1.) } else { Vec4::ZERO },
            settings: Vec4::new(if look.own_exposure { exposure } else { 0. }, f32::from(look.stored_highlight), 0., 0.),
            sh: if location.use_world_sh_probes { sh } else { location.default_sh.map(|v| lane(v, 0.)) },
            ..default()
        };
        match values {
            Skate2Values::Skin(v) | Skate2Values::Face(v) | Skate2Values::Cloth(v) | Skate2Values::Surface(v) => {
                params.rates = Vec4::new(v.brightness, v.rim_fresnel, v.key_fresnel, v.ambient_scale);
                params.key_color = lane(v.key_color, 0.);
                params.key_gloss = lane(v.key_spec_color, v.key_spec_power);
                params.rim_color = lane(v.rim_color, 0.);
                params.rim_gloss = lane(v.rim_spec_color, v.rim_spec_power);
            }
            Skate2Values::Hair(v) => {
                params.options.w = 1.;
                params.rates.w = v.ambient_scale;
                params.highlight = lane(v.color.highlight, v.spec_power);
            }
        }
        params
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub(crate) struct Skate2CharacterMaterial {
    #[uniform(0)]
    pub params: Skate2Params,
    #[texture(1)]
    #[sampler(2)]
    diffuse: Option<Handle<Image>>,
    #[texture(3)]
    #[sampler(4)]
    normal: Option<Handle<Image>>,
    alpha: AlphaMode,
    /// The ambient light follows the map.
    map_ambient: bool,
    /// The glb's material.
    source: StandardMaterial,
}
impl Skate2CharacterMaterial {
    fn new(mut params: Skate2Params, map_ambient: bool, source: &StandardMaterial) -> Self {
        params.tint = Vec4::from_array(source.base_color.to_linear().to_f32_array());
        params.options.x = f32::from(source.normal_map_texture.is_some());
        params.options.z = if let AlphaMode::Mask(cutoff) = source.alpha_mode { cutoff } else { -1. };
        Self {
            params,
            diffuse: source.base_color_texture.clone(),
            normal: source.normal_map_texture.clone(),
            alpha: source.alpha_mode,
            map_ambient,
            source: source.clone(),
        }
    }

    /// Follows the map's light. An unchanged material is left alone, so it is not uploaded again.
    pub(crate) fn relight(materials: &mut Assets<Self>, handle: &Handle<Self>, sh: &[Vec4; 9], light: Vec4) {
        if materials.get(handle).is_some_and(|m| m.params.light != light || m.map_ambient && m.params.sh != *sh)
            && let Some(material) = materials.get_mut(handle)
        {
            material.params.light = light;
            if material.map_ambient {
                material.params.sh = *sh;
            }
        }
    }

    /// What a mod's board builds on: the plain material the glb had.
    pub(crate) fn to_skater(&self) -> crate::customiser_material::SkaterMaterial {
        crate::customiser_material::SkaterMaterial { base: self.source.clone(), extension: default() }
    }
}
impl Material for Skate2CharacterMaterial {
    fn fragment_shader() -> ShaderRef {
        bevy::asset::AssetPath::from(bevy::asset::embedded_path!("skate2_character.wgsl")).with_source("embedded").into()
    }
    fn prepass_fragment_shader() -> ShaderRef {
        bevy::asset::AssetPath::from(bevy::asset::embedded_path!("retail_character_depth.wgsl")).with_source("embedded").into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        self.alpha
    }
}
impl crate::skater_ghost::GhostMaterial for Skate2CharacterMaterial {
    fn ghost(&mut self, original: &Self, opacity: f32) {
        self.alpha = match original.alpha {
            AlphaMode::Opaque | AlphaMode::Mask(_) | AlphaMode::AlphaToCoverage => AlphaMode::Blend,
            other => other,
        };
        self.params.tint.w = original.params.tint.w * opacity;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const LIGHT: Vec4 = Vec4::new(0., 1., 0., 2.);
    const MAP_SH: [Vec4; 9] = [Vec4::new(7., 8., 9., 0.); 9];

    fn location(world: bool) -> Value {
        json!({"sun_position": [0., 3., 4.], "default_sh": vec![[1., 2., 3.]; 9], "use_world_sh_probes": world,
            "use_worldpainter": true, "Hash_0000000000000ABC": [[0., 0., 0.]]})
    }
    fn values(shader: &str) -> Value {
        let color = json!({"base": [0.5, 0.25, 0.125], "highlight": [0.1, 0.2, 0.3]});
        if shader == "hair" {
            return json!({"shader": "hair", "effect": "made_up", "spec_power": 11., "ambient_scale": 12., "color": color});
        }
        let mut lit = json!({"shader": shader, "effect": "made_up", "brightness": 1., "rim_fresnel": 2.,
            "key_color": [4., 5., 6.], "key_fresnel": 3., "key_spec_color": [7., 8., 9.], "key_spec_power": 10.,
            "rim_spec_color": [13., 14., 15.], "rim_spec_power": 16., "ambient_scale": 17., "rim_color": [18., 19., 20.]});
        if matches!(shader, "skin" | "face") {
            lit["color"] = color;
        }
        lit
    }
    fn file(part: Value) -> Value {
        json!({"materials": {"Retail_Part": {"shader": "model.x", "params": [], "skate2": part}}, "default_sh": [],
            "skate2_lights": {"locations": {"freeskate": location(true), "indoors": location(false)},
                "shadow_bias": 0.5, "shadow_radius": 0.5, "exposure": 6.}})
    }
    fn parse(file: &Value) -> Result<Option<Skate2Lighting>, String> {
        Skate2Lighting::parse(&serde_json::to_vec(file).unwrap())
    }
    fn built(shader: &str, look: &Skate2Look, source: &StandardMaterial) -> Skate2CharacterMaterial {
        let data = parse(&file(values(shader))).unwrap().unwrap();
        data.material("Retail_Part", look, LIGHT, MAP_SH, source).unwrap().unwrap()
    }
    fn params(shader: &str, look: &Skate2Look) -> Skate2Params {
        built(shader, look, &StandardMaterial::default()).params
    }

    #[test]
    fn a_file_without_the_values_is_another_games() {
        assert!(parse(&json!({"materials": {"Retail_Part": {"shader": "x", "params": []}}, "default_sh": []})).unwrap().is_none());
    }

    #[test]
    fn a_missing_value_is_named_with_its_material() {
        for (shader, field) in [("cloth", "key_color"), ("skin", "rim_fresnel"), ("face", "ambient_scale"), ("hair", "color")] {
            let mut part = values(shader);
            part.as_object_mut().unwrap().remove(field);
            let error = parse(&file(part)).unwrap_err();
            assert!(error.contains("Retail_Part") && error.contains(&format!("`{field}`")), "{error}");
        }
        let mut odd = values("cloth");
        odd["shader"] = json!("odd");
        assert!(parse(&file(odd)).unwrap_err().contains("odd"));
        let mut lights = file(values("cloth"));
        lights["skate2_lights"]["locations"]["indoors"].as_object_mut().unwrap().remove("default_sh");
        let error = parse(&lights).unwrap_err();
        assert!(error.contains("indoors") && error.contains("`default_sh`"), "{error}");
        lights["skate2_lights"].as_object_mut().unwrap().remove("exposure");
        assert!(parse(&lights).unwrap_err().contains("`exposure`"));
        lights.as_object_mut().unwrap().remove("skate2_lights");
        assert!(parse(&lights).unwrap_err().contains("`skate2_lights`"));
    }

    #[test]
    fn only_a_named_part_in_a_known_location_gets_a_material() {
        let data = parse(&file(values("cloth"))).unwrap().unwrap();
        let get = |name: &str, look: &Skate2Look| data.material(name, look, LIGHT, MAP_SH, &StandardMaterial::default());
        assert!(get("Retail_Other", &default()).unwrap().is_none());
        assert!(get("Retail_Part", &Skate2Look { location: "nowhere".into(), ..default() }).unwrap_err().contains("nowhere"));
    }

    #[test]
    fn values_reach_their_slots() {
        for shader in ["skin", "face", "cloth", "surface"] {
            let p = params(shader, &default());
            assert_eq!(p.options.w, 0., "{shader}");
            assert_eq!(p.rates, Vec4::new(1., 2., 3., 17.));
            assert_eq!(p.key_color.truncate(), Vec3::new(4., 5., 6.));
            assert_eq!(p.key_gloss, Vec4::new(7., 8., 9., 10.));
            assert_eq!(p.rim_gloss, Vec4::new(13., 14., 15., 16.));
            assert_eq!(p.rim_color.truncate(), Vec3::new(18., 19., 20.));
            assert_eq!(p.tint, Vec4::ONE, "the stored color is not multiplied in");
        }
        let hair = params("hair", &default());
        assert_eq!((hair.options.w, hair.rates.w), (1., 12.));
        assert_eq!(hair.highlight, Vec4::new(0.1, 0.2, 0.3, 11.));
        assert_eq!(hair.tint, Vec4::ONE);
    }

    #[test]
    fn the_look_picks_sun_exposure_and_highlight() {
        let p = params("hair", &default());
        assert_eq!((p.light, p.sun, p.settings), (LIGHT, Vec4::ZERO, Vec4::ZERO));
        let look = Skate2Look { follow_map_sun: false, own_exposure: true, stored_highlight: true, ..default() };
        let p = params("hair", &look);
        assert!(p.sun.abs_diff_eq(Vec4::new(0., 0.6, 0.8, 1.), 1e-6));
        assert_eq!(p.settings, Vec4::new(6., 1., 0., 0.));
    }

    #[test]
    fn a_location_without_the_maps_ambient_keeps_its_own() {
        let mut materials = Assets::<Skate2CharacterMaterial>::default();
        let (moved, sh) = (Vec4::new(1., 0., 0., 2.), [Vec4::splat(0.5); 9]);
        for (key, before, after) in [("freeskate", MAP_SH, sh), ("indoors", [Vec4::new(1., 2., 3., 0.); 9], [Vec4::new(1., 2., 3., 0.); 9])] {
            let look = Skate2Look { location: key.into(), ..default() };
            let handle = materials.add(built("cloth", &look, &StandardMaterial::default()));
            assert_eq!(materials.get(&handle).unwrap().params.sh, before, "{key}");
            Skate2CharacterMaterial::relight(&mut materials, &handle, &sh, moved);
            let p = &materials.get(&handle).unwrap().params;
            assert_eq!((p.light, p.sh), (moved, after), "{key}");
        }
    }

    #[test]
    fn the_glb_material_gives_tint_and_cutoff_and_comes_back_for_a_board() {
        let source = StandardMaterial {
            base_color: Color::linear_rgba(0.5, 0.25, 1., 1.),
            normal_map_texture: Some(Handle::default()),
            metallic: 0.5,
            alpha_mode: AlphaMode::Mask(0.5),
            ..default()
        };
        let material = built("hair", &default(), &source);
        assert_eq!(material.params.options, Vec4::new(1., 0., 0.5, 1.));
        assert_eq!(material.params.tint, Vec4::new(0.5, 0.25, 1., 1.));
        let back = material.to_skater().base;
        assert_eq!((back.metallic, back.alpha_mode, back.normal_map_texture), (0.5, AlphaMode::Mask(0.5), Some(Handle::default())));
        let mut faded = material.clone();
        crate::skater_ghost::GhostMaterial::ghost(&mut faded, &material, 0.5);
        assert_eq!((faded.params.tint.w, faded.alpha), (0.5, AlphaMode::Blend));
        assert_eq!(params("surface", &default()).options, Vec4::new(0., 0., -1., 0.));
    }

    fn module(source: &str) -> naga::Module {
        use naga_oil::compose::{ComposableModuleDescriptor, Composer, NagaModuleDescriptor, ShaderDefValue};
        let mut defs = HashMap::from([("MATERIAL_BIND_GROUP".to_string(), ShaderDefValue::UInt(3))]);
        for name in ["VERTEX_POSITIONS", "VERTEX_NORMALS", "VERTEX_UVS_A"] {
            defs.insert(name.into(), ShaderDefValue::Bool(true));
        }
        let mut composer = Composer::default().with_capabilities(naga::valid::Capabilities::all());
        let view = "#define_import_path bevy_pbr::mesh_view_bindings\n\
            struct View {view_from_world:mat4x4<f32>,world_from_view:mat4x4<f32>,world_position:vec3<f32>}\n\
            struct Light {flags:u32}\n\
            struct Lights {n_directional_lights:u32,directional_lights:array<Light,10>}\n\
            @group(0) @binding(0) var<uniform> view:View;\n\
            @group(0) @binding(1) var<storage> lights:Lights;";
        let shadows = "#define_import_path bevy_pbr::shadows\n\
            fn fetch_directional_shadow(id:u32,p:vec4<f32>,n:vec3<f32>,z:f32)->f32 {return 1.0;}";
        for (file_path, source) in [
            ("forward", include_str!("../../../vendor/bevy_pbr/src/render/forward_io.wgsl")),
            ("prepass", include_str!("../../../vendor/bevy_pbr/src/prepass/prepass_io.wgsl")),
            ("view", view),
            ("shadows", shadows),
            ("common", include_str!("retail_character_common.wgsl")),
        ] {
            let module = ComposableModuleDescriptor { source, file_path, shader_defs: defs.clone(), ..Default::default() };
            if let Err(e) = composer.add_composable_module(module) {
                panic!("{}", e.emit_to_string(&composer));
            }
        }
        let module = composer
            .make_naga_module(NagaModuleDescriptor { source, file_path: "skate2", shader_defs: defs, ..Default::default() })
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&composer)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&module).unwrap();
        module
    }
    /// The size of the material's uniform and where its first members are.
    fn layout(module: &naga::Module) -> (u32, Vec<(String, u32)>) {
        let uniform = module.global_variables.iter().map(|(_, v)| v)
            .find(|v| v.binding.as_ref().is_some_and(|b| b.group == 3 && b.binding == 0)).expect("params");
        let naga::TypeInner::Struct { span, members } = &module.types[uniform.ty].inner else { panic!("params is a struct") };
        (*span, members.iter().take(3).map(|m| (m.name.clone().unwrap(), m.offset)).collect())
    }

    #[test]
    fn the_shader_validates_and_its_uniform_serves_the_depth_shader_too() {
        let (size, first) = layout(&module(include_str!("skate2_character.wgsl")));
        assert_eq!(u64::from(size), Skate2Params::min_size().get());
        let (depth_size, depth_first) = layout(&module(include_str!("retail_character_depth.wgsl")));
        assert_eq!(first, depth_first);
        assert!(depth_size <= size);
    }
}
