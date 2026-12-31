//! `sdk.dropper`: a mod's own props in the Object Dropper's list.
//! docs/hails-additions/59-custom-props.md
use serde::{Deserialize, Serialize};

pub const MAX_COST: u32 = 47;
pub const MAX_NAME: usize = 40;
pub const MAX_EDGES: usize = 32;
pub const MAX_EDGE_POINTS: usize = 32;
/// Meters from the prop's origin.
pub const MAX_REACH: f32 = 50.0;
pub const DEFAULT_MASS: f32 = 50.0;
const MASS: std::ops::RangeInclusive<f32> = 0.5..=20_000.0;
const SCALE: std::ops::RangeInclusive<f32> = 0.25..=4.0;
const DEFAULT_SURFACE: u32 = 3;

/// What a wheel or a grind sounds like on the prop.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Surface {
    Tag(f64),
    Name(String),
}

impl Surface {
    /// The audio surface tag, 0 to 127.
    pub fn tag(&self) -> Option<u32> {
        match self {
            Self::Tag(v) => (v.fract() == 0.0 && (0.0..=127.0).contains(v)).then_some(*v as u32),
            Self::Name(name) => match name.as_str() {
                "asphalt" => Some(1),
                "concrete" => Some(3),
                "wood" => Some(6),
                "metal" => Some(9),
                _ => None,
            },
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DropperProp {
    /// Shown in the list.
    pub name: String,
    /// GLBs in the mod's folder: meters, y up, the origin on the ground.
    pub model: String,
    pub collision: Option<String>,
    /// Sizes the model, the solid shape and the grind edges together.
    pub scale: Option<f32>,
    /// Kilograms.
    pub mass: Option<f32>,
    /// Never moves; absent: true without a mass.
    pub fixed: Option<bool>,
    #[serde(deserialize_with = "crate::lua_list::list")]
    pub grind_edges: Vec<Vec<[f32; 3]>>,
    /// A catalog item whose weight, hit sounds and surface it takes.
    pub like: Option<String>,
    pub surface: Option<Surface>,
    /// Places it takes in the object budget.
    pub cost: Option<f64>,
    /// A sub-category's key; absent: Custom props.
    pub category: Option<String>,
}

impl DropperProp {
    pub fn slots(&self) -> u32 {
        self.cost.map_or(1, |c| c as u32)
    }

    pub fn is_fixed(&self) -> bool {
        self.fixed.unwrap_or(self.mass.is_none())
    }

    pub fn size(&self) -> f32 {
        self.scale.unwrap_or(1.0)
    }

    /// The surface tag over the one `like` gives.
    pub fn surface_tag(&self) -> Option<u32> {
        self.surface.as_ref().and_then(Surface::tag).or(self.like.is_none().then_some(DEFAULT_SURFACE))
    }

    /// The mass over the one `like` gives; none for a fixed prop.
    pub fn own_mass(&self) -> Option<f32> {
        self.mass.or((!self.is_fixed() && self.like.is_none()).then_some(DEFAULT_MASS))
    }

    /// What is wrong with the options, in words for the mod's author.
    pub fn check(&self, id: &str) -> Result<(), String> {
        let wrong = |field: &str, what: String| Err(format!("dropper {id}.{field}: {what}"));
        if !crate::schema::valid_id(id) {
            return Err(format!("dropper: \"{id}\" is not an id (a to z, 0 to 9, _ - . and at most 64 characters)"));
        }
        if self.name.trim().is_empty() || self.name.chars().count() > MAX_NAME || self.name.chars().any(char::is_control) {
            return wrong("name", format!("must be 1 to {MAX_NAME} characters"));
        }
        for (field, path) in [("model", Some(&self.model)), ("collision", self.collision.as_ref())] {
            let Some(path) = path else { continue };
            if path.is_empty() || !crate::scene::valid_asset(path) {
                return wrong(field, format!("\"{path}\" is not a .glb path inside the mod's folder"));
            }
        }
        if self.mass.is_some_and(|m| !MASS.contains(&m)) {
            return wrong("mass", format!("must be from {} to {} kg", MASS.start(), MASS.end()));
        }
        if self.scale.is_some_and(|s| !SCALE.contains(&s)) {
            return wrong("scale", format!("must be from {} to {}", SCALE.start(), SCALE.end()));
        }
        if self.fixed == Some(true) && self.mass.is_some() {
            return wrong("mass", "a fixed prop has no mass".into());
        }
        if self.grind_edges.len() > MAX_EDGES {
            return wrong("grind_edges", format!("at most {MAX_EDGES} lines"));
        }
        for (i, line) in self.grind_edges.iter().enumerate() {
            let field = format!("grind_edges[{}]", i + 1);
            if !(2..=MAX_EDGE_POINTS).contains(&line.len()) {
                return wrong(&field, format!("must have 2 to {MAX_EDGE_POINTS} points"));
            }
            if !line.iter().flatten().all(|v| v.is_finite() && v.abs() <= MAX_REACH) {
                return wrong(&field, format!("every point must be within {MAX_REACH} m of the origin"));
            }
            if line.windows(2).any(|w| w[0] == w[1]) {
                return wrong(&field, "the same point twice in a row".into());
            }
        }
        if self.surface.as_ref().is_some_and(|s| s.tag().is_none()) {
            return wrong("surface", "must be \"asphalt\", \"concrete\", \"wood\", \"metal\" or a tag from 0 to 127".into());
        }
        if self.cost.is_some_and(|c| c.fract() != 0.0 || !(1.0..=f64::from(MAX_COST)).contains(&c)) {
            return wrong("cost", format!("must be a whole number from 1 to {MAX_COST}"));
        }
        for (field, text) in [("like", &self.like), ("category", &self.category)] {
            if text.as_ref().is_some_and(|t| t.is_empty() || t.len() > 128 || !t.chars().all(|c| c.is_ascii_graphic())) {
                return wrong(field, "is not a name from the catalog".into());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn prop(extra: Value) -> DropperProp {
        let mut v = json!({"name": "Kicker", "model": "kicker.glb"});
        v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn good_props_pass_and_defaults_hold() {
        for v in [
            json!({}),
            json!({"scale": 0.5, "grind_edges": {}}),
            json!({"fixed": true, "surface": "wood", "cost": 2.0, "category": "dmo_ramps"}),
            json!({"collision": "a/b.glb", "mass": 60, "grind_edges": [[[-1, 0.4, 0], [1, 0.4, 0]]], "surface": 9}),
        ] {
            assert_eq!(prop(v.clone()).check("kicker"), Ok(()), "{v}");
        }
        let plain = prop(json!({}));
        assert_eq!((plain.slots(), plain.surface_tag(), plain.size()), (1, Some(3), 1.0));
        assert_eq!((plain.is_fixed(), plain.own_mass()), (true, None), "no mass: it stays where it is put");
        let loose = prop(json!({"mass": 60}));
        assert_eq!((loose.is_fixed(), loose.own_mass()), (false, Some(60.0)));
        assert_eq!(prop(json!({"fixed": false})).own_mass(), Some(DEFAULT_MASS));
        let like = prop(json!({"like": "am_DMO_Glbl_x", "fixed": false}));
        assert_eq!((like.surface_tag(), like.own_mass()), (None, None), "the game's prop decides");
        assert_eq!(prop(json!({"like": "x", "surface": "metal"})).surface_tag(), Some(9));
    }

    #[test]
    fn mistakes_are_named() {
        for (v, part) in [
            (json!({"name": " "}), "kicker.name"),
            (json!({"model": "../a.glb"}), "kicker.model"),
            (json!({"model": ""}), "kicker.model"),
            (json!({"collision": "a.obj"}), "kicker.collision"),
            (json!({"mass": 0}), "kicker.mass"),
            (json!({"scale": 0.2}), "kicker.scale"),
            (json!({"scale": 5}), "kicker.scale"),
            (json!({"mass": 5, "fixed": true}), "a fixed prop"),
            (json!({"grind_edges": [[[0, 0, 0]]]}), "grind_edges[1]"),
            (json!({"grind_edges": [[[0, 0, 0], [0, 0, 0]]]}), "same point"),
            (json!({"grind_edges": [[[0, 0, 0], [0, 99, 0]]]}), "within 50 m"),
            (json!({"surface": "lava"}), "kicker.surface"),
            (json!({"surface": 128}), "kicker.surface"),
            (json!({"cost": 0}), "kicker.cost"),
            (json!({"cost": 1.5}), "kicker.cost"),
            (json!({"category": ""}), "kicker.category"),
        ] {
            let said = prop(v.clone()).check("kicker").unwrap_err();
            assert!(said.contains(part), "{v}: {said}");
        }
        assert!(prop(json!({})).check("Bad Id").is_err());
        assert!(serde_json::from_value::<DropperProp>(json!({"name": "a", "color": 1})).is_err());
    }
}
