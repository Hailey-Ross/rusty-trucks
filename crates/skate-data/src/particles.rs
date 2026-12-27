//! `assets/private/particles/effects.json` (tools/asset_pipeline/particles.py, doc 51): the class 492A emitter rows,
//! their trigger tables and the shared constants, read into `skate_core::particles` types. No game data lives here.
use serde::{Deserialize, Serialize};
use skate_core::particles::{Constants, EmitterDef, Vec3, Vec4};
use std::collections::BTreeMap;

pub const SCHEMA: u32 = 1;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EmitterRow {
    pub id: String,
    pub key: String,
    #[serde(rename = "type")]
    pub type_id: u8,
    pub texture: String,
    pub visible_distance: f32,
    pub velocity: Vec3,
    pub velocity_variance: Vec3,
    pub box_base: Vec3,
    pub box_extent: Vec3,
    pub rotation_velocity: Vec3,
    pub rotation_velocity_variance: Vec3,
    pub color_extent: Vec4,
    pub emission_radius: Vec3,
    pub scale: f32,
    pub scale_variance: f32,
    pub scale_growth_rate: f32,
    pub life: f32,
    pub life_variance: f32,
    pub gravity: f32,
    pub emission_rate: f32,
    pub emission_rate_variance: f32,
    pub emission_duration: f32,
    pub drag: f32,
    pub max_particle_count: i16,
    pub fade_in_pct: i16,
    pub fade_out_pct: i16,
    pub unused_152: f32,
}

impl EmitterRow {
    pub fn to_def(&self) -> EmitterDef {
        EmitterDef {
            id: self.id.clone(),
            type_id: self.type_id,
            texture: self.texture.clone(),
            visible_distance: self.visible_distance,
            velocity: self.velocity,
            velocity_variance: self.velocity_variance,
            box_base: self.box_base,
            box_extent: self.box_extent,
            rotation_velocity: self.rotation_velocity,
            rotation_velocity_variance: self.rotation_velocity_variance,
            color_extent: self.color_extent,
            emission_radius: self.emission_radius,
            scale: self.scale,
            scale_variance: self.scale_variance,
            scale_growth_rate: self.scale_growth_rate,
            life: self.life,
            life_variance: self.life_variance,
            gravity: self.gravity,
            emission_rate: self.emission_rate,
            emission_rate_variance: self.emission_rate_variance,
            emission_duration: self.emission_duration,
            drag: self.drag,
            max_particle_count: self.max_particle_count,
            fade_in_pct: self.fade_in_pct,
            fade_out_pct: self.fade_out_pct,
            unused_152: self.unused_152,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConstantsRow {
    pub wheel_speed_gate: f32,
    pub wheel_slip_gate: f32,
    pub waypoint_removal_factor: f32,
    pub max_effects_per_type: usize,
    pub percent_scale: f32,
    pub quad_half_size: f32,
    pub fluff_bounds: Vec4,
    pub fallback_surface: u32,
    pub color_base: Vec4,
    pub rng_seed: u32,
}

impl Default for ConstantsRow {
    fn default() -> Self {
        let c = Constants::default();
        Self {
            wheel_speed_gate: c.wheel_speed_gate,
            wheel_slip_gate: c.wheel_slip_gate,
            waypoint_removal_factor: c.waypoint_removal_factor,
            max_effects_per_type: c.max_effects_per_type,
            percent_scale: c.percent_scale,
            quad_half_size: c.quad_half_size,
            fluff_bounds: c.fluff_bounds,
            fallback_surface: c.fallback_surface,
            color_base: c.color_base,
            rng_seed: c.rng_seed,
        }
    }
}

impl ConstantsRow {
    pub fn to_constants(&self) -> Constants {
        Constants {
            wheel_speed_gate: self.wheel_speed_gate,
            wheel_slip_gate: self.wheel_slip_gate,
            waypoint_removal_factor: self.waypoint_removal_factor,
            max_effects_per_type: self.max_effects_per_type,
            percent_scale: self.percent_scale,
            quad_half_size: self.quad_half_size,
            fluff_bounds: self.fluff_bounds,
            fallback_surface: self.fallback_surface,
            color_base: self.color_base,
            rng_seed: self.rng_seed,
        }
    }
}

/// EAF8 `effects` row: surface id -> the three wheel slots (emitter ids).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SurfaceRow {
    pub surface: u32,
    pub land: Option<String>,
    pub slide: Option<String>,
    pub roll_rear: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EffectsFile {
    pub version: u32,
    pub constants: ConstantsRow,
    pub emitters: Vec<EmitterRow>,
    pub skater_surfaces: BTreeMap<String, Vec<SurfaceRow>>,
    /// Class 854E (DMO) rows, class 913E locator types and the 2ED7 ambient row: `id` plus the refs and unnamed
    /// values by name or hash, kept open so later steps read them without a schema change.
    pub props: Vec<BTreeMap<String, serde_json::Value>>,
    pub world_locators: Vec<BTreeMap<String, serde_json::Value>>,
    pub ambient: Vec<BTreeMap<String, serde_json::Value>>,
}

impl EffectsFile {
    pub fn parse(text: &str) -> Result<Self, String> {
        let file: Self = serde_json::from_str(text).map_err(|e| format!("effects.json: {e}"))?;
        if file.version != SCHEMA {
            return Err(format!("effects.json: schema {} (expected {SCHEMA})", file.version));
        }
        Ok(file)
    }

    pub fn defs(&self) -> Vec<EmitterDef> {
        self.emitters.iter().map(EmitterRow::to_def).collect()
    }

    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.emitters.iter().position(|e| e.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"version": 1,
        "constants": {"wheel_speed_gate": 2.0},
        "emitters": [{"id": "a", "key": "00", "type": 3, "texture": "dust", "life": 0.25, "velocity": [1, 2, 3],
                      "color_extent": [0, 0, 0, 1], "fade_in_pct": 10, "fade_out_pct": 50, "max_particle_count": 100}],
        "skater_surfaces": {"local": [{"surface": 0, "land": "a", "slide": null, "roll_rear": "b"}]},
        "props": [{"id": "default", "land": "a", "39BAAD2377B23CC8": 0.25}],
        "world_locators": [], "ambient": []}"#;

    #[test]
    fn parses_rows_and_fills_retail_constant_defaults() {
        let file = EffectsFile::parse(SAMPLE).unwrap();
        let defs = file.defs();
        assert_eq!(defs[0].type_id, 3);
        assert_eq!(defs[0].velocity, [1.0, 2.0, 3.0]);
        assert_eq!((defs[0].fade_in_pct, defs[0].fade_out_pct), (10, 50));
        let c = file.constants.to_constants();
        assert_eq!(c.wheel_speed_gate, 2.0);
        assert_eq!(c.max_effects_per_type, 64);
        assert_eq!(c.waypoint_removal_factor, 1.5);
        assert_eq!((c.color_base, c.rng_seed), ([1.0, 1.0, 1.0, 0.0], 0x1234_56A2));
        assert_eq!(file.skater_surfaces["local"][0].slide, None);
        assert_eq!(file.index_of("a"), Some(0));
        assert_eq!(file.props[0]["land"], "a");
    }

    #[test]
    fn rejects_other_schemas() {
        assert!(EffectsFile::parse(r#"{"version": 2}"#).is_err());
    }
}
