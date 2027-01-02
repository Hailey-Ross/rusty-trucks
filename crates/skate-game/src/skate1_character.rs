//! The first Skate's shading of its skater, clothes, board and hair, from the named values its setup writes into
//! private/character-lighting.json (`materials[].skate1`, `skate1_lights`).
use bevy::{
    asset::embedded_asset,
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};
use serde::Deserialize;
use std::collections::HashMap;

/// The light preset the game uses when neither of its two special cases holds.
pub(crate) const PRESET: &str = "Hash_FC732252DE3F8E82";

pub(crate) struct Skate1CharacterPlugin;
impl Plugin for Skate1CharacterPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "skate1_character.wgsl");
        app.init_resource::<Skate1Look>().add_plugins(MaterialPlugin::<Skate1CharacterMaterial>::default());
    }
}

/// What a mod can change. Read when a material is built.
#[derive(Resource, Clone, Debug, PartialEq)]
pub(crate) struct Skate1Look {
    /// A key of `skate1_lights`.
    pub preset: String,
    /// The key light comes from the map's sun instead of its stored direction.
    pub follow_map_sun: bool,
    /// The lights marked for it turn with the camera.
    pub camera_lights: bool,
    /// The signs that take the original camera's axes to ours (right, up, backward). Inferred: its third axis looks
    /// forward, and its first points left as in a right-handed frame.
    pub camera_axes: Vec3,
}
impl Default for Skate1Look {
    fn default() -> Self {
        Self { preset: PRESET.into(), follow_map_sun: false, camera_lights: true, camera_axes: Vec3::new(-1., 1., -1.) }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Skate1Shader {
    Skin,
    Cloth,
    /// NOT RETAIL YET: its own program is missing, so it is drawn as cloth.
    ClothDs,
    Board,
    Hair,
}

fn ones() -> [f32; 4] {
    [1.; 4]
}
fn on() -> bool {
    true
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Skate1Values {
    pub shader: Skate1Shader,
    pub light_channels: [f32; 4],
    pub diffuse_tint: [f32; 4],
    pub spec_power: [f32; 4],
    pub spec_spread: [f32; 4],
    pub spec_tint: [f32; 4],
    pub spec_tint2: [f32; 4],
    pub brightness_modulator: [f32; 4],
    #[serde(rename = "rimLightSpread")]
    pub rim_spread: [f32; 4],
    #[serde(rename = "rimLightTint")]
    pub rim_tint: [f32; 4],
    #[serde(rename = "rimLightSunCrank")]
    pub rim_crank: [f32; 4],
    pub shadow_color: [f32; 4],
    /// Inferred: the shader's ambient is this field of the same name; without it the preset's `ambient`.
    pub ambient_color: Option<[f32; 4]>,
    #[serde(default = "ones")]
    pub exposure: [f32; 4],
    // Skin only.
    pub spec_spread_sec: Option<[f32; 4]>,
    pub desaturate: Option<[f32; 4]>,
    pub luminance_color: Option<[f32; 4]>,
    // Hair only.
    pub anisotropy: Option<[f32; 4]>,
    pub anisotropy_roughness: Option<[f32; 4]>,
    pub spec_multiplier: Option<[f32; 4]>,
}
impl Skate1Values {
    fn check(&self) -> Result<(), String> {
        let needed: &[(&str, bool)] = match self.shader {
            Skate1Shader::Skin => &[
                ("spec_spread_sec", self.spec_spread_sec.is_some()),
                ("desaturate", self.desaturate.is_some()),
                ("luminance_color", self.luminance_color.is_some()),
            ],
            Skate1Shader::Hair => &[
                ("anisotropy", self.anisotropy.is_some()),
                ("anisotropy_roughness", self.anisotropy_roughness.is_some()),
                ("spec_multiplier", self.spec_multiplier.is_some()),
            ],
            _ => &[],
        };
        needed.iter().find(|(_, there)| !there).map_or(Ok(()), |(name, _)| Err(format!("missing field `{name}`")))
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Skate1Light {
    pub sun_color: [f32; 4],
    pub sun_spec_color: [f32; 4],
    pub shadow_color: [f32; 4],
    pub shadow_spec_color: [f32; 4],
    pub direction: [f32; 3],
    pub sun_intensity: f32,
    pub shadow_intensity: f32,
    pub spread: [f32; 2],
    pub sun_spec_intensity: f32,
    pub shadow_spec_intensity: f32,
    /// 1 when the game multiplies the direction by a matrix of its camera object.
    #[serde(rename = "7C", default)]
    pub space: u32,
    #[serde(default = "on")]
    pub enabled: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Skate1Preset {
    pub key_light: Skate1Light,
    pub sec_light: Skate1Light,
    pub fill_light: Skate1Light,
    pub rim_light: Skate1Light,
    pub ambient: Option<[f32; 4]>,
}

/// The first Skate's part of character-lighting.json.
#[derive(Resource, Clone, Debug)]
pub(crate) struct Skate1Lighting {
    pub materials: HashMap<String, Skate1Values>,
    pub presets: HashMap<String, Skate1Preset>,
}
impl Skate1Lighting {
    /// `None` for the file of another game, or one written before these values were.
    pub(crate) fn parse(bytes: &[u8]) -> Result<Option<Self>, String> {
        #[derive(Deserialize)]
        struct Entry {
            skate1: Option<serde_json::Value>,
        }
        #[derive(Deserialize)]
        struct File {
            #[serde(default)]
            materials: HashMap<String, Entry>,
            #[serde(default)]
            skate1_lights: HashMap<String, serde_json::Value>,
        }
        let file: File = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let mut materials = HashMap::new();
        for (name, entry) in file.materials {
            let Some(raw) = entry.skate1 else { continue };
            let values: Skate1Values = serde_json::from_value(raw).map_err(|e| format!("skate1 values of {name}: {e}"))?;
            values.check().map_err(|e| format!("skate1 values of {name}: {e}"))?;
            materials.insert(name, values);
        }
        if materials.is_empty() {
            return Ok(None);
        }
        if file.skate1_lights.is_empty() {
            return Err("missing field `skate1_lights`".into());
        }
        let mut presets = HashMap::new();
        for (key, raw) in file.skate1_lights {
            let preset = serde_json::from_value(raw).map_err(|e| format!("skate1_lights {key}: {e}"))?;
            presets.insert(key, preset);
        }
        Ok(Some(Self { materials, presets }))
    }

    pub(crate) fn preset(&self, look: &Skate1Look) -> Result<&Skate1Preset, String> {
        self.presets.get(&look.preset).ok_or_else(|| format!("skate1_lights has no preset {}", look.preset))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub(crate) struct Skate1Lamp {
    /// Color and strength in the sun and in shadow, for the diffuse light and for the highlights.
    pub sun: Vec4,
    pub shade: Vec4,
    pub sun_gloss: Vec4,
    pub shade_gloss: Vec4,
    /// w = 1 when it turns with the camera.
    pub place: Vec4,
}
impl Skate1Lamp {
    fn new(light: &Skate1Light) -> Self {
        // Inferred: a light that is off adds nothing.
        let lit = f32::from(light.enabled);
        let lane = |color: [f32; 4], strength: f32| Vec4::from_array(color).truncate().extend(strength * lit);
        Self {
            sun: lane(light.sun_color, light.sun_intensity),
            shade: lane(light.shadow_color, light.shadow_intensity),
            sun_gloss: lane(light.sun_spec_color, light.sun_spec_intensity),
            shade_gloss: lane(light.shadow_spec_color, light.shadow_spec_intensity),
            place: Vec3::from_array(light.direction).normalize_or_zero().extend(f32::from(light.space == 1)),
        }
    }
}

/// Slots: skate1_character.wgsl. `light`, `tint` and `options` stay first for retail_character_depth.wgsl.
#[derive(Clone, Debug, Default, ShaderType)]
pub(crate) struct Skate1Params {
    pub light: Vec4,
    pub tint: Vec4,
    pub options: Vec4,
    pub switches: Vec4,
    pub camera_axes: Vec4,
    pub channels: Vec4,
    pub diffuse_tint: Vec4,
    pub spec_power: Vec4,
    pub key_spread: Vec4,
    pub second_spread: Vec4,
    pub broad_tint: Vec4,
    pub tight_tint: Vec4,
    pub rim_spread: Vec4,
    pub rim_tint: Vec4,
    pub rim_crank: Vec4,
    pub ambient: Vec4,
    pub shadow_color: Vec4,
    pub desaturate: Vec4,
    pub luminance: Vec4,
    pub hair_spread: Vec4,
    pub hair_roughness: Vec4,
    pub scales: Vec4,
    pub lamps: [Skate1Lamp; 4],
    pub sh: [Vec4; 9],
}
impl Skate1Params {
    /// `light`: the map's sun and the scene exposure, `sh`: the irradiance, both as the Skate 3 material gets them.
    pub(crate) fn new(values: &Skate1Values, preset: &Skate1Preset, look: &Skate1Look, light: Vec4, sh: [Vec4; 9]) -> Self {
        let row = Vec4::from_array;
        let or_zero = |v: Option<[f32; 4]>| row(v.unwrap_or_default());
        let scaled = |v: [f32; 4], by: f32| (row(v).truncate() * v[3] * by).extend(1.);
        let skin = values.shader == Skate1Shader::Skin;
        let kind = match values.shader {
            Skate1Shader::Cloth | Skate1Shader::ClothDs | Skate1Shader::Board => 0.,
            Skate1Shader::Skin => 1.,
            Skate1Shader::Hair => 2.,
        };
        let power = row(values.spec_power);
        let spread = row(values.spec_spread);
        let rim = row(values.rim_spread);
        let highlight = or_zero(values.spec_multiplier);
        Self {
            light,
            tint: Vec4::ONE,
            options: Vec4::new(0., 0., -1., kind),
            switches: Vec4::new(f32::from(look.follow_map_sun), f32::from(look.camera_lights), 0., 0.),
            camera_axes: look.camera_axes.extend(0.),
            channels: row(values.light_channels),
            diffuse_tint: scaled(values.diffuse_tint, 1.),
            // Only skin has its own powers and mask bounds for the secondary light.
            spec_power: if skin { power } else { Vec4::new(power.x, power.y, power.x, power.y) },
            key_spread: spread,
            second_spread: if skin { or_zero(values.spec_spread_sec) } else { spread },
            broad_tint: scaled(values.spec_tint, values.brightness_modulator[1]),
            tight_tint: scaled(values.spec_tint2, values.brightness_modulator[2]),
            rim_spread: Vec4::new(preset.rim_light.spread[0] * rim.x, preset.rim_light.spread[1] * rim.y, rim.z, rim.w),
            rim_tint: scaled(values.rim_tint, 1.),
            rim_crank: scaled(values.rim_crank, 1.),
            ambient: or_zero(values.ambient_color.or(preset.ambient)),
            shadow_color: row(values.shadow_color),
            desaturate: or_zero(values.desaturate),
            luminance: or_zero(values.luminance_color),
            hair_spread: or_zero(values.anisotropy),
            hair_roughness: or_zero(values.anisotropy_roughness),
            scales: Vec4::new(highlight.x, highlight.y, values.exposure[0], 0.),
            lamps: [&preset.key_light, &preset.sec_light, &preset.fill_light, &preset.rim_light].map(Skate1Lamp::new),
            sh,
        }
    }
}

/// Where the highlight mask is.
#[derive(Clone, Debug)]
pub(crate) enum Skate1Mask {
    /// The red of the game's own specular picture (not decoded as sRGB).
    #[allow(dead_code)]
    Specular(Handle<Image>),
    /// The glb's roughness, which the setup makes as the specular picture inverted.
    Roughness(Handle<Image>),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Skate1Textures {
    pub diffuse: Option<Handle<Image>>,
    pub normal: Option<Handle<Image>>,
    pub mask: Option<Skate1Mask>,
    /// The picture that scales the highlight powers; the setup does not export it yet, and without it they stay as they are.
    pub power: Option<Handle<Image>>,
}
impl Skate1Textures {
    pub(crate) fn of(material: &StandardMaterial) -> Self {
        Self {
            diffuse: material.base_color_texture.clone(),
            normal: material.normal_map_texture.clone(),
            mask: material.metallic_roughness_texture.clone().map(Skate1Mask::Roughness),
            power: None,
        }
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub(crate) struct Skate1CharacterMaterial {
    #[uniform(0)]
    pub params: Skate1Params,
    #[texture(1)]
    #[sampler(2)]
    diffuse: Option<Handle<Image>>,
    #[texture(3)]
    #[sampler(4)]
    normal: Option<Handle<Image>>,
    #[texture(5)]
    #[sampler(6)]
    mask: Option<Handle<Image>>,
    #[texture(7)]
    #[sampler(8)]
    power: Option<Handle<Image>>,
    alpha: AlphaMode,
}
impl Skate1CharacterMaterial {
    /// `source`: the glb's material, for its tint and alpha mode.
    pub(crate) fn new(mut params: Skate1Params, textures: Skate1Textures, source: &StandardMaterial) -> Self {
        let (mask, from) = match textures.mask {
            None => (None, 0.),
            Some(Skate1Mask::Specular(image)) => (Some(image), 1.),
            Some(Skate1Mask::Roughness(image)) => (Some(image), 2.),
        };
        params.tint = Vec4::from_array(source.base_color.to_linear().to_f32_array());
        params.options.x = f32::from(textures.normal.is_some());
        params.options.y = from;
        params.options.z = if let AlphaMode::Mask(cutoff) = source.alpha_mode { cutoff } else { -1. };
        params.switches.z = f32::from(textures.power.is_some());
        Self { params, diffuse: textures.diffuse, normal: textures.normal, mask, power: textures.power, alpha: source.alpha_mode }
    }

    /// Follows the map's light. An unchanged material is left alone, so it is not uploaded again.
    pub(crate) fn relight(materials: &mut Assets<Self>, handle: &Handle<Self>, sh: &[Vec4; 9], light: Vec4) {
        if materials.get(handle).is_some_and(|m| m.params.light != light || m.params.sh != *sh)
            && let Some(material) = materials.get_mut(handle)
        {
            material.params.light = light;
            material.params.sh = *sh;
        }
    }

    /// What a mod's board builds on: the plain material the glb had.
    pub(crate) fn to_skater(&self) -> crate::customiser_material::SkaterMaterial {
        let tint = self.params.tint;
        crate::customiser_material::SkaterMaterial {
            base: StandardMaterial {
                base_color: Color::linear_rgba(tint.x, tint.y, tint.z, tint.w),
                base_color_texture: self.diffuse.clone(),
                normal_map_texture: self.normal.clone(),
                metallic_roughness_texture: self.mask.clone().filter(|_| self.params.options.y == 2.),
                metallic: 0.,
                perceptual_roughness: if self.params.options.y == 2. { 1. } else { 0.6 },
                alpha_mode: self.alpha,
                ..default()
            },
            extension: default(),
        }
    }
}
impl Material for Skate1CharacterMaterial {
    fn fragment_shader() -> ShaderRef {
        bevy::asset::AssetPath::from(bevy::asset::embedded_path!("skate1_character.wgsl")).with_source("embedded").into()
    }
    fn prepass_fragment_shader() -> ShaderRef {
        bevy::asset::AssetPath::from(bevy::asset::embedded_path!("retail_character_depth.wgsl")).with_source("embedded").into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        self.alpha
    }
}
impl crate::skater_ghost::GhostMaterial for Skate1CharacterMaterial {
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

    fn light(base: f32, space: u32) -> Value {
        let color = |at: f32| json!([base + at, base + at + 1., base + at + 2., 1.]);
        json!({"sun_color": color(0.), "sun_spec_color": color(10.), "shadow_color": color(20.), "shadow_spec_color": color(30.),
            "direction": [0., 3., 4.], "sun_intensity": base + 40., "shadow_intensity": base + 41., "spread": [2., 3.],
            "5C": [0., 0., 0.], "68": 0., "sun_spec_intensity": base + 42., "shadow_spec_intensity": base + 43.,
            "74": [0., 0.], "7C": space, "enabled": true})
    }
    fn preset() -> Value {
        json!({"key_light": light(100., 0), "sec_light": light(200., 0), "fill_light": light(300., 1), "rim_light": light(400., 1),
            "ambient": [0.5, 0.25, 0.125, 1.], "lights": [], "Hash_0000000000000ABC": 1.})
    }
    fn values(shader: &str) -> Value {
        json!({"shader": shader, "technique": "made_up", "Hash_0000000000000DEF": [1., 0., 0., 0.],
            "light_channels": [1., 2., 3., 4.], "diffuse_tint": [1., 2., 3., 2.], "spec_power": [5., 6., 7., 8.],
            "spec_spread": [10., 20., 30., 40.], "spec_tint": [1., 2., 3., 0.5], "spec_tint2": [4., 5., 6., 1.],
            "brightness_modulator": [1., 4., 3., 1.], "rimLightSpread": [5., 7., 0.5, 3.], "rimLightTint": [1., 1., 1., 9.],
            "rimLightSunCrank": [1., 2., 3., 2.], "shadow_color": [0.1, 0.2, 0.3, 1.], "ambient_color": [0.7, 0.8, 0.9, 1.],
            "exposure": [1.5, 0., 0., 0.], "spec_spread_sec": [11., 21., 31., 41.], "desaturate": [0.5, 2., 0., 0.],
            "luminance_color": [0.2, 0.3, 0.4, 1.], "anisotropy": [1., 2., 3., 4.], "anisotropy_roughness": [5., 6., 7., 8.],
            "spec_multiplier": [0.25, 0.75, 0., 0.]})
    }
    fn file(part: Value) -> Value {
        json!({"materials": {"Retail_Part": {"shader": "model_x", "params": [], "skate1": part}}, "default_sh": [],
            "skate1_lights": {PRESET: preset(), "other": preset()}})
    }
    fn parse(file: &Value) -> Result<Option<Skate1Lighting>, String> {
        Skate1Lighting::parse(&serde_json::to_vec(file).unwrap())
    }
    fn params(shader: &str, look: &Skate1Look) -> Skate1Params {
        let data = parse(&file(values(shader))).unwrap().unwrap();
        Skate1Params::new(&data.materials["Retail_Part"], data.preset(look).unwrap(), look, Vec4::new(0., 1., 0., 2.5), [Vec4::ONE; 9])
    }

    #[test]
    fn a_file_without_the_values_is_another_games() {
        assert!(parse(&json!({"materials": {"Retail_Part": {"shader": "x", "params": []}}, "default_sh": []})).unwrap().is_none());
    }

    #[test]
    fn a_missing_value_is_named_with_its_material() {
        for (shader, field) in [("cloth", "light_channels"), ("skin", "spec_spread_sec"), ("skin", "desaturate"), ("hair", "anisotropy")] {
            let mut part = values(shader);
            part.as_object_mut().unwrap().remove(field);
            let error = parse(&file(part)).unwrap_err();
            assert!(error.contains("Retail_Part") && error.contains(&format!("`{field}`")), "{error}");
        }
        let mut cloth = values("cloth_ds");
        cloth.as_object_mut().unwrap().remove("anisotropy");
        assert!(parse(&file(cloth)).is_ok(), "cloth does not need the hair's values");
        let mut lights = file(values("cloth"));
        lights["skate1_lights"][PRESET].as_object_mut().unwrap().remove("rim_light");
        let error = parse(&lights).unwrap_err();
        assert!(error.contains(PRESET) && error.contains("`rim_light`"), "{error}");
        lights.as_object_mut().unwrap().remove("skate1_lights");
        assert!(parse(&lights).unwrap_err().contains("`skate1_lights`"));
        assert!(parse(&file(json!({"shader": "odd"}))).unwrap_err().contains("odd"));
    }

    #[test]
    fn the_preset_is_chosen_by_key() {
        let data = parse(&file(values("skin"))).unwrap().unwrap();
        assert!(data.preset(&Skate1Look::default()).is_ok());
        assert!(data.preset(&Skate1Look { preset: "other".into(), ..default() }).is_ok());
        assert!(data.preset(&Skate1Look { preset: "none".into(), ..default() }).unwrap_err().contains("none"));
    }

    #[test]
    fn values_reach_their_slots() {
        let p = params("skin", &Skate1Look::default());
        assert_eq!(p.options.w, 1.);
        assert_eq!(p.channels, Vec4::new(1., 2., 3., 4.));
        assert_eq!(p.diffuse_tint.truncate(), Vec3::new(2., 4., 6.));
        assert_eq!(p.spec_power, Vec4::new(5., 6., 7., 8.));
        assert_eq!((p.key_spread, p.second_spread), (Vec4::new(10., 20., 30., 40.), Vec4::new(11., 21., 31., 41.)));
        assert_eq!(p.broad_tint.truncate(), Vec3::new(2., 4., 6.));
        assert_eq!(p.tight_tint.truncate(), Vec3::new(12., 15., 18.));
        assert_eq!(p.rim_spread, Vec4::new(10., 21., 0.5, 3.));
        assert_eq!(p.rim_tint.truncate(), Vec3::splat(9.));
        assert_eq!(p.rim_crank.truncate(), Vec3::new(2., 4., 6.));
        assert_eq!(p.ambient.truncate(), Vec3::new(0.7, 0.8, 0.9));
        assert_eq!(p.scales, Vec4::new(0.25, 0.75, 1.5, 0.));
        assert_eq!(p.switches, Vec4::new(0., 1., 0., 0.));
        let key = p.lamps[0];
        assert_eq!(key.sun, Vec4::new(100., 101., 102., 140.));
        assert_eq!(key.sun_gloss, Vec4::new(110., 111., 112., 142.));
        assert_eq!(key.shade, Vec4::new(120., 121., 122., 141.));
        assert_eq!(key.shade_gloss, Vec4::new(130., 131., 132., 143.));
        assert!(key.place.truncate().abs_diff_eq(Vec3::new(0., 0.6, 0.8), 1e-6));
        assert_eq!(p.lamps.map(|l| l.place.w), [0., 0., 1., 1.]);
        assert_eq!(p.lamps.map(|l| l.sun.w), [140., 240., 340., 440.]);
    }

    #[test]
    fn only_skin_has_its_own_secondary_highlights() {
        for (shader, kind) in [("cloth", 0.), ("cloth_ds", 0.), ("board", 0.), ("hair", 2.)] {
            let p = params(shader, &Skate1Look { follow_map_sun: true, ..default() });
            assert_eq!(p.options.w, kind, "{shader}");
            assert_eq!(p.spec_power, Vec4::new(5., 6., 5., 6.), "{shader}");
            assert_eq!(p.second_spread, p.key_spread, "{shader}");
            assert_eq!(p.switches.x, 1.);
        }
    }

    #[test]
    fn a_light_that_is_off_adds_nothing_and_the_preset_gives_a_missing_ambient() {
        let mut raw = file(values("board"));
        raw["skate1_lights"][PRESET]["sec_light"]["enabled"] = json!(false);
        raw["materials"]["Retail_Part"]["skate1"].as_object_mut().unwrap().remove("ambient_color");
        let (data, look) = (parse(&raw).unwrap().unwrap(), Skate1Look::default());
        let p = Skate1Params::new(&data.materials["Retail_Part"], data.preset(&look).unwrap(), &look, Vec4::ONE, [Vec4::ZERO; 9]);
        let off = p.lamps[1];
        assert_eq!([off.sun.w, off.shade.w, off.sun_gloss.w, off.shade_gloss.w], [0.; 4]);
        assert_eq!(p.ambient.truncate(), Vec3::new(0.5, 0.25, 0.125));
    }

    #[test]
    fn the_glb_material_gives_tint_cutoff_and_mask() {
        let source = StandardMaterial {
            base_color: Color::linear_rgba(0.5, 0.25, 1., 1.),
            metallic_roughness_texture: Some(Handle::default()),
            alpha_mode: AlphaMode::Mask(0.5),
            ..default()
        };
        let material = Skate1CharacterMaterial::new(params("hair", &default()), Skate1Textures::of(&source), &source);
        assert_eq!(material.params.options, Vec4::new(0., 2., 0.5, 2.));
        assert_eq!(material.params.tint, Vec4::new(0.5, 0.25, 1., 1.));
        let mut faded = material.clone();
        crate::skater_ghost::GhostMaterial::ghost(&mut faded, &material, 0.5);
        assert_eq!((faded.params.tint.w, faded.alpha), (0.5, AlphaMode::Blend));
        let plain = Skate1CharacterMaterial::new(params("board", &default()), default(), &StandardMaterial::default());
        assert_eq!(plain.params.options, Vec4::new(0., 0., -1., 0.));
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
            .make_naga_module(NagaModuleDescriptor { source, file_path: "skate1", shader_defs: defs, ..Default::default() })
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
    fn the_shader_validates_and_shares_its_first_rows_with_the_depth_shader() {
        let (size, first) = layout(&module(include_str!("skate1_character.wgsl")));
        assert_eq!(u64::from(size), Skate1Params::min_size().get());
        let (depth_size, depth_first) = layout(&module(include_str!("retail_character_depth.wgsl")));
        assert_eq!(first, depth_first);
        assert!(depth_size <= size);
    }
}
