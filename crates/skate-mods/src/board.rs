//! `sdk.board`: how the local player's skateboard looks and feels while a mod runs.
//! docs/hails-additions/58-custom-boards.md
use serde::{Deserialize, Deserializer, Serialize};

pub const SLOTS: [&str; 3] = ["deck", "trucks", "wheels"];
pub const AREAS: [&str; 3] = ["grip", "graphic", "edge"];
pub const MAX_SHEET_SIDE: u32 = 64;
pub const MAX_FPS: f32 = 120.0;
const DEFAULT_FPS: f32 = 12.0;

/// Everything a mod set; an absent field keeps the player's own board.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BoardOptions {
    pub deck: Option<PartLook>,
    pub trucks: Option<PartLook>,
    pub wheels: Option<PartLook>,
    /// 0 loose .. 1 tight, clamped like the player's slider.
    pub truck_tightness: Option<f32>,
    /// 0 soft .. 1 hard, clamped like the player's slider.
    pub wheel_hardness: Option<f32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PartLook {
    /// A GLB in the mod's folder, in place of the part's mesh.
    pub model: Option<String>,
    /// PNGs in the mod's folder, in the part's texture layout.
    pub picture: Option<String>,
    pub normal: Option<String>,
    pub tint: Option<[f32; 3]>,
    pub metal: Option<f32>,
    pub roughness: Option<f32>,
    /// Deck only.
    pub grip: Option<AreaLook>,
    pub graphic: Option<AreaLook>,
    pub edge: Option<AreaLook>,
}

/// A picture on one deck area; more than one frame makes it a sprite sheet, read left to right, then down.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AreaLook {
    pub picture: String,
    /// Multiplied with the picture.
    pub tint: Option<[f32; 3]>,
    /// A PNG over the same area, white where the picture is cut away: griptape cut with a knife.
    pub cut: Option<String>,
    /// What shows in the cuts, a color, a picture or both multiplied; without either, the deck below.
    pub gap: Option<[f32; 3]>,
    pub gap_picture: Option<String>,
    #[serde(deserialize_with = "whole")]
    pub columns: Option<u32>,
    #[serde(deserialize_with = "whole")]
    pub rows: Option<u32>,
    #[serde(deserialize_with = "whole")]
    pub frames: Option<u32>,
    pub fps: Option<f32>,
}

/// Lua division gives floats (`8 / 2` is 4.0), so a whole float is a count too.
fn whole<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u32>, D::Error> {
    let Some(v) = Option::<f64>::deserialize(d)? else { return Ok(None) };
    if v.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&v) {
        Ok(Some(v as u32))
    } else {
        Err(serde::de::Error::custom(format_args!("board: {v} is not a whole number of 0 or more")))
    }
}

impl BoardOptions {
    pub fn part(&self, slot: usize) -> Option<&PartLook> {
        match slot {
            0 => self.deck.as_ref(),
            1 => self.trucks.as_ref(),
            2 => self.wheels.as_ref(),
            _ => None,
        }
    }

    pub fn parts_mut(&mut self) -> [&mut Option<PartLook>; 3] {
        [&mut self.deck, &mut self.trucks, &mut self.wheels]
    }

    /// What is wrong with the options, in words for the mod's author.
    pub fn check(&self) -> Result<(), String> {
        for (slot, name) in SLOTS.iter().enumerate() {
            let Some(part) = self.part(slot) else { continue };
            if slot != 0 {
                if let Some(area) = part.areas().iter().position(|a| a.is_some()) {
                    return Err(format!("board {name}.{}: only the deck has areas (grip, graphic, edge)", AREAS[area]));
                }
            }
            part.check(name)?;
        }
        for (name, v) in [("truck_tightness", self.truck_tightness), ("wheel_hardness", self.wheel_hardness)] {
            if v.is_some_and(|v| !v.is_finite()) {
                return Err(format!("board {name}: must be a number from 0 to 1"));
            }
        }
        Ok(())
    }

    /// Fills what this board leaves open from a later mod's board: the first mod to set a field keeps it.
    pub fn merge(&mut self, later: &Self) {
        let mut later_parts = later.clone();
        for (mine, theirs) in self.parts_mut().into_iter().zip(later_parts.parts_mut()) {
            let Some(theirs) = theirs.take() else { continue };
            match mine {
                Some(mine) => mine.merge(theirs),
                None => *mine = Some(theirs),
            }
        }
        self.truck_tightness = self.truck_tightness.or(later.truck_tightness);
        self.wheel_hardness = self.wheel_hardness.or(later.wheel_hardness);
    }

    /// Truck tightness and wheel hardness over the player's own.
    pub fn equipment(&self, truck: f32, wheel: f32) -> (f32, f32) {
        (self.truck_tightness.map_or(truck, |v| v.clamp(0.0, 1.0)), self.wheel_hardness.map_or(wheel, |v| v.clamp(0.0, 1.0)))
    }
}

impl PartLook {
    pub fn areas(&self) -> [&Option<AreaLook>; 3] {
        [&self.grip, &self.graphic, &self.edge]
    }

    pub fn areas_mut(&mut self) -> [&mut Option<AreaLook>; 3] {
        [&mut self.grip, &mut self.graphic, &mut self.edge]
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    fn check(&self, name: &str) -> Result<(), String> {
        if let Some(path) = &self.model {
            if path.is_empty() || !crate::scene::valid_asset(path) {
                return Err(format!("board {name}.model: \"{path}\" is not a .glb path inside the mod's folder"));
            }
        }
        for (field, path) in [("picture", &self.picture), ("normal", &self.normal)] {
            if let Some(path) = path {
                check_picture(&format!("{name}.{field}"), path)?;
            }
        }
        let unit = |v: f32| (0.0..=1.0).contains(&v);
        if self.tint.is_some_and(|t| !t.iter().all(|v| unit(*v))) {
            return Err(format!("board {name}.tint: must be {{r, g, b}}, each from 0 to 1"));
        }
        for (field, v) in [("metal", self.metal), ("roughness", self.roughness)] {
            if v.is_some_and(|v| !unit(v)) {
                return Err(format!("board {name}.{field}: must be from 0 to 1"));
            }
        }
        for (area, look) in AREAS.iter().zip(self.areas()) {
            if let Some(look) = look {
                look.check(&format!("{name}.{area}"))?;
            }
        }
        Ok(())
    }

    fn merge(&mut self, later: Self) {
        self.model = self.model.take().or(later.model);
        self.picture = self.picture.take().or(later.picture);
        self.normal = self.normal.take().or(later.normal);
        self.tint = self.tint.or(later.tint);
        self.metal = self.metal.or(later.metal);
        self.roughness = self.roughness.or(later.roughness);
        self.grip = self.grip.take().or(later.grip);
        self.graphic = self.graphic.take().or(later.graphic);
        self.edge = self.edge.take().or(later.edge);
    }
}

fn check_picture(field: &str, path: &str) -> Result<(), String> {
    if crate::graphics_dynamic::valid_texture_path(path) {
        Ok(())
    } else {
        Err(format!("board {field}: \"{path}\" is not a .png path inside the mod's folder"))
    }
}

impl AreaLook {
    /// Names the picture as it is drawn: its file, or everything that is worked into it.
    pub fn source(&self) -> String {
        if self.tint.is_none() && self.cut.is_none() {
            return self.picture.clone();
        }
        format!("{} {:?} {:?} {:?} {:?}", self.picture, self.tint, self.cut, self.gap, self.gap_picture)
    }

    pub fn sheet(&self) -> (u32, u32) {
        (self.columns.unwrap_or(1), self.rows.unwrap_or(1))
    }

    pub fn frame_count(&self) -> u32 {
        let (columns, rows) = self.sheet();
        self.frames.unwrap_or(columns.saturating_mul(rows)).max(1)
    }

    pub fn animated(&self) -> bool {
        self.frame_count() > 1
    }

    fn check(&self, name: &str) -> Result<(), String> {
        check_picture(&format!("{name}.picture"), &self.picture)?;
        for (field, path) in [("cut", &self.cut), ("gap_picture", &self.gap_picture)] {
            if let Some(path) = path {
                check_picture(&format!("{name}.{field}"), path)?;
            }
        }
        for (field, color) in [("tint", self.tint), ("gap", self.gap)] {
            if color.is_some_and(|c| !c.iter().all(|v| (0.0..=1.0).contains(v))) {
                return Err(format!("board {name}.{field}: must be {{r, g, b}}, each from 0 to 1"));
            }
        }
        if self.cut.is_none() && (self.gap.is_some() || self.gap_picture.is_some()) {
            return Err(format!("board {name}.gap: needs a cut picture that says where it shows"));
        }
        if self.cut.is_some() && self.animated() {
            return Err(format!("board {name}.cut: a moving picture cannot be cut"));
        }
        let (columns, rows) = self.sheet();
        for (field, v) in [("columns", columns), ("rows", rows)] {
            if !(1..=MAX_SHEET_SIDE).contains(&v) {
                return Err(format!("board {name}.{field}: {v} is not from 1 to {MAX_SHEET_SIDE}"));
            }
        }
        let cells = columns * rows;
        if self.frames.is_some_and(|f| !(1..=cells).contains(&f)) {
            return Err(format!(
                "board {name}.frames: {} is not from 1 to {cells}, the cells of a sheet with {columns} columns and {rows} rows",
                self.frames.unwrap_or(0)
            ));
        }
        if self.fps.is_some_and(|f| !(f > 0.0 && f <= MAX_FPS)) {
            return Err(format!("board {name}.fps: must be above 0 and at most {MAX_FPS}"));
        }
        Ok(())
    }

    /// The sheet's cells must be whole pixels.
    pub fn check_size(&self, name: &str, width: u32, height: u32) -> Result<(), String> {
        let (columns, rows) = self.sheet();
        for (side, size, count, what) in [("wide", width, columns, "columns"), ("high", height, rows, "rows")] {
            if count == 0 || size % count != 0 {
                return Err(format!("board {name}: the picture is {size} pixels {side}, which does not divide into {count} {what}"));
            }
        }
        Ok(())
    }

    /// The frame shown `seconds` after the picture was set.
    pub fn frame_at(&self, seconds: f64) -> u32 {
        let frames = self.frame_count();
        if frames == 1 || !seconds.is_finite() {
            return 0;
        }
        let fps = f64::from(self.fps.unwrap_or(DEFAULT_FPS));
        ((seconds.max(0.0) * fps) as u64 % u64::from(frames)) as u32
    }

    /// The frame's rectangle in the picture: offset u, v and size u, v.
    pub fn cell(&self, frame: u32) -> [f32; 4] {
        let (columns, rows) = self.sheet();
        let (columns, rows) = (columns.max(1), rows.max(1));
        let size = [1.0 / columns as f32, 1.0 / rows as f32];
        [(frame % columns) as f32 * size[0], (frame / columns) as f32 * size[1], size[0], size[1]]
    }
}

/// Width and height from a PNG's header.
pub fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || bytes[..8] != *b"\x89PNG\r\n\x1a\n" || bytes[12..16] != *b"IHDR" {
        return None;
    }
    let word = |at: usize| u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    Some((word(16), word(20)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn board(v: Value) -> BoardOptions {
        serde_json::from_value(v).unwrap()
    }

    fn problem(v: Value) -> String {
        board(v).check().unwrap_err()
    }

    #[test]
    fn good_boards_pass() {
        for v in [
            json!({}),
            json!({"deck": {"tint": [1, 0.5, 0]}}),
            json!({"deck": {"graphic": {"picture": "logo.png", "columns": 4, "rows": 2, "frames": 7, "fps": 24}}}),
            json!({"deck": {"model": "models/deck.glb"}, "trucks": {"metal": 1, "roughness": 0.2}, "wheels": {"picture": "w.png", "normal": "n.png"}}),
            json!({"deck": {"grip": {"picture": "g.png", "tint": [0.1, 0.1, 0.1], "cut": "web.png", "gap": [1, 0, 0], "gap_picture": "wood.png"}}}),
            json!({"truck_tightness": 3, "wheel_hardness": -1}),
        ] {
            assert_eq!(board(v.clone()).check(), Ok(()), "{v}");
        }
    }

    #[test]
    fn mistakes_are_named() {
        for (v, part) in [
            (json!({"deck": {"model": "../deck.glb"}}), "deck.model"),
            (json!({"deck": {"model": ""}}), "deck.model"),
            (json!({"wheels": {"picture": "C:/w.png"}}), "wheels.picture"),
            (json!({"wheels": {"picture": "w.jpg"}}), "wheels.picture"),
            (json!({"trucks": {"tint": [2, 0, 0]}}), "trucks.tint"),
            (json!({"trucks": {"metal": 1.5}}), "trucks.metal"),
            (json!({"trucks": {"grip": {"picture": "a.png"}}}), "only the deck"),
            (json!({"deck": {"grip": {}}}), "deck.grip.picture"),
            (json!({"deck": {"grip": {"picture": "a.png", "columns": 0}}}), "deck.grip.columns"),
            (json!({"deck": {"grip": {"picture": "a.png", "rows": 65}}}), "deck.grip.rows"),
            (json!({"deck": {"edge": {"picture": "a.png", "columns": 2, "rows": 2, "frames": 5}}}), "from 1 to 4"),
            (json!({"deck": {"edge": {"picture": "a.png", "frames": 0}}}), "deck.edge.frames"),
            (json!({"deck": {"edge": {"picture": "a.png", "fps": 0}}}), "deck.edge.fps"),
            (json!({"deck": {"grip": {"picture": "a.png", "tint": [2, 0, 0]}}}), "deck.grip.tint"),
            (json!({"deck": {"grip": {"picture": "a.png", "cut": "web.jpg"}}}), "deck.grip.cut"),
            (json!({"deck": {"grip": {"picture": "a.png", "gap": [1, 0, 0]}}}), "needs a cut"),
            (json!({"deck": {"grip": {"picture": "a.png", "columns": 2, "cut": "web.png"}}}), "cannot be cut"),
        ] {
            let said = problem(v.clone());
            assert!(said.contains(part), "{v}: {said}");
        }
        let nan = BoardOptions { truck_tightness: Some(f32::NAN), ..Default::default() };
        assert!(nan.check().unwrap_err().contains("truck_tightness"));
    }

    #[test]
    fn whole_floats_count_and_unknown_fields_do_not_parse() {
        let b = board(json!({"deck": {"grip": {"picture": "a.png", "columns": 4.0}}}));
        assert_eq!(b.deck.unwrap().grip.unwrap().columns, Some(4));
        for v in [
            json!({"deck": {"grip": {"picture": "a.png", "columns": 1.5}}}),
            json!({"deck": {"grip": {"picture": "a.png", "columns": -1}}}),
            json!({"deck": {"color": [1, 1, 1]}}),
            json!({"bearings": {}}),
        ] {
            assert!(serde_json::from_value::<BoardOptions>(v.clone()).is_err(), "{v}");
        }
    }

    #[test]
    fn equipment_is_clamped_and_falls_back_to_the_players() {
        assert_eq!(board(json!({"truck_tightness": 3})).equipment(0.7, 0.6), (1.0, 0.6));
        assert_eq!(board(json!({"wheel_hardness": -2})).equipment(0.7, 0.6), (0.7, 0.0));
        assert_eq!(BoardOptions::default().equipment(0.7, 0.6), (0.7, 0.6));
    }

    #[test]
    fn frames_run_in_order_and_wrap() {
        let a = AreaLook { picture: "a.png".into(), columns: Some(3), rows: Some(2), frames: Some(5), fps: Some(10.0), ..Default::default() };
        assert_eq!([0.0, 0.05, 0.11, 0.45, 0.51].map(|t| a.frame_at(t)), [0, 0, 1, 4, 0]);
        assert_eq!([-1.0, f64::NAN].map(|t| a.frame_at(t)), [0, 0]);
        assert_eq!(a.cell(0), [0.0, 0.0, 1.0 / 3.0, 0.5]);
        assert_eq!(a.cell(4), [1.0 / 3.0, 0.5, 1.0 / 3.0, 0.5]);
        let still = AreaLook { picture: "a.png".into(), ..Default::default() };
        assert_eq!((still.frame_at(100.0), still.cell(0), still.animated()), (0, [0.0, 0.0, 1.0, 1.0], false));
    }

    #[test]
    fn a_sheet_must_divide_into_whole_pixels() {
        let a = AreaLook { picture: "a.png".into(), columns: Some(4), rows: Some(2), ..Default::default() };
        assert_eq!(a.check_size("deck.grip", 1024, 128), Ok(()));
        assert!(a.check_size("deck.grip", 1022, 128).unwrap_err().contains("4 columns"));
        assert!(a.check_size("deck.grip", 1024, 127).unwrap_err().contains("2 rows"));
    }

    #[test]
    fn the_first_mod_keeps_a_field() {
        let mut a = board(json!({"deck": {"tint": [1, 0, 0]}, "truck_tightness": 0.2}));
        a.merge(&board(json!({"deck": {"tint": [0, 1, 0], "metal": 0.5}, "wheels": {"tint": [0, 0, 1]}, "truck_tightness": 0.9, "wheel_hardness": 0.4})));
        assert_eq!(a, board(json!({"deck": {"tint": [1, 0, 0], "metal": 0.5}, "wheels": {"tint": [0, 0, 1]}, "truck_tightness": 0.2, "wheel_hardness": 0.4})));
    }

    #[test]
    fn png_sizes_come_from_the_header() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        png.extend([0, 0, 2, 0, 0, 0, 0, 128]);
        assert_eq!(png_size(&png), Some((512, 128)));
        assert_eq!(png_size(&png[..20]), None);
        assert_eq!(png_size(b"GIF89a, and then some more bytes"), None);
    }
}
