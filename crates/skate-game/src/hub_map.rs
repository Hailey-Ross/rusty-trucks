//! Skate 2's Challenge Map list: docs/hails-additions/65-other-skate-games.md#challenge-map
use crate::apt_scene::{Draw, Fill, Vertex, MAP_MARKERS};
use crate::apt_vm::{Value, Vm};
use serde::Deserialize;
use skate_core::menus::MapMarker;
use std::collections::BTreeMap;

/// States the host posts to the movie.
pub mod movie_state {
    pub const INITIALIZE: i32 = 0;
    pub const REBUILD_LIST: i32 = 10;
    pub const NEWS: i32 = 30;
    pub const BASIC_HELP: i32 = 50;
    pub const SELECT_REGION: i32 = 60;
    pub const LIST_INPUT: i32 = 71;
    pub const LIST_TITLE: i32 = 80;
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Group {
    /// The category's language id; its text holds the count ("Plazas (%d)").
    pub label: String,
    pub places: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Picture {
    pub picture: String,
    pub bounds: [i32; 6],
}

#[derive(Deserialize)]
struct Place {
    id: String,
    name: String,
    matrix: [[f32; 4]; 4],
}

#[derive(Deserialize)]
struct File {
    destinations: Vec<Place>,
    map: Option<Picture>,
    #[serde(default)]
    map_groups: Vec<Group>,
}

/// The map's places (setup's private/teleports.json).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapData {
    pub picture: Picture,
    pub groups: Vec<Group>,
    /// By id: name and world x / z.
    pub places: BTreeMap<String, (String, [f32; 2])>,
    /// The city picture and the crosshair: texture and size.
    pub textures: [(String, [u32; 2]); 2],
}

/// On screen. NOT RETAIL YET: the game's size for it is not read.
const CROSSHAIR: f32 = 64.0;

impl MapData {
    /// None without a picture or a group with places.
    pub fn parse(text: &str) -> Result<Option<Self>, String> {
        let file: File = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let places: BTreeMap<_, _> = file.destinations.into_iter().map(|p| (p.id, (p.name, [p.matrix[3][0], p.matrix[3][2]]))).collect();
        let groups: Vec<_> = file.map_groups.into_iter().map(|mut group| {
            group.places.retain(|id| places.contains_key(id));
            group
        }).filter(|group| !group.places.is_empty()).collect();
        Ok(file.map.filter(|_| !groups.is_empty()).map(|picture| Self { picture, groups, places, ..Default::default() }))
    }

    /// The map of an install's `private` folder; None when it has none.
    pub fn load(private: &std::path::Path) -> Result<Option<Self>, String> {
        let read = |file: &str| std::fs::read_to_string(private.join(file)).map_err(|e| format!("{file}: {e}"));
        let Some(mut data) = Self::parse(&read("teleports.json")?)? else { return Ok(None) };
        let manifest: serde_json::Value = serde_json::from_str(&read("menu-movies/manifest.json")?).map_err(|e| e.to_string())?;
        let keys = [format!("fe/source/images/map/{}", data.picture.picture), "fe/source/screens/map/cursorchallengemap".to_owned()];
        for (texture, key) in data.textures.iter_mut().zip(keys) {
            let image = &manifest["images"][&key];
            let side = |name: &str| image[name].as_u64().and_then(|v| u32::try_from(v).ok());
            let (Some(file), Some(width), Some(height)) = (image["rgba"].as_str(), side("width"), side("height")) else {
                return Err(format!("the map picture {key} is missing"));
            };
            *texture = (file.to_owned(), [width, height]);
        }
        Ok(Some(data))
    }
}

/// What B or A did.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// The list changed.
    List,
    Close,
    Travel(String),
}

#[derive(Clone, Debug, Default)]
pub struct MapHost {
    pub data: std::sync::Arc<MapData>,
    /// The open group; None on the list of groups.
    pub group: Option<usize>,
    pub highlight: usize,
}

impl MapHost {
    pub fn new(data: std::sync::Arc<MapData>) -> Self {
        Self { data, group: None, highlight: 0 }
    }

    fn places(&self) -> &[String] {
        self.group.and_then(|group| self.data.groups.get(group)).map_or(&[], |group| &group.places)
    }

    fn rows(&self, localize: &dyn Fn(&str) -> String) -> Vec<String> {
        match self.group {
            None => self.data.groups.iter().map(|group| localize(&group.label).replace("%d", &group.places.len().to_string())).collect(),
            Some(_) => self.places().iter().map(|id| self.data.places[id].0.clone()).collect(),
        }
    }

    /// A on the highlighted row.
    pub fn select(&mut self) -> Option<Step> {
        if self.group.is_some() {
            return self.places().get(self.highlight).cloned().map(Step::Travel);
        }
        (self.highlight < self.data.groups.len()).then(|| {
            self.group = Some(std::mem::take(&mut self.highlight));
            Step::List
        })
    }

    /// B.
    pub fn back(&mut self) -> Step {
        match self.group.take() {
            Some(group) => {
                self.highlight = group;
                Step::List
            }
            None => Step::Close,
        }
    }

    /// The places to mark, in map pixels from the picture's middle: the open group's, or every group's. The
    /// highlighted one is true.
    pub fn markers(&self) -> Vec<([f32; 2], bool)> {
        let shown: Vec<&String> = match self.group {
            Some(_) => self.places().iter().collect(),
            None => self.data.groups.get(self.highlight).map_or(Vec::new(), |group| group.places.iter().collect()),
        };
        shown.into_iter().enumerate().map(|(i, id)| {
            let point = self.data.places[id].1;
            let marker = MapMarker { icon: String::new(), point, bounds: self.data.picture.bounds };
            (marker.projected(), self.group.is_some() && i == self.highlight)
        }).collect()
    }

    /// Draws the city and the crosshair where the movie holds their place, at the picture's own size.
    pub fn draw(&self, draws: Vec<Draw>) -> Vec<Draw> {
        let [city, crosshair] = &self.data.textures;
        draws.into_iter().flat_map(|draw| {
            if draw.texture != MAP_MARKERS {
                return vec![draw];
            }
            let [x, y] = draw.vertices[0].position;
            let quad = |texture: &str, [cx, cy]: [f32; 2], [w, h]: [f32; 2]| {
                let at = |u: f32, v: f32| Vertex { position: [cx + (u - 0.5) * w, cy + (v - 0.5) * h], uv: [u, v] };
                Draw {
                    texture: texture.to_owned(),
                    vertices: vec![at(0., 0.), at(1., 0.), at(1., 1.), at(0., 0.), at(1., 1.), at(0., 1.)],
                    multiply: draw.multiply,
                    add: draw.add,
                    fill: Fill::TextureClamped,
                }
            };
            std::iter::once(quad(&city.0, [x, y], city.1.map(|v| v as f32)))
                .chain(self.markers().into_iter().filter(|(_, highlighted)| *highlighted)
                    .map(|([dx, dy], _)| quad(&crosshair.0, [x + dx, y + dy], [CROSSHAIR; 2])))
                .collect()
        }).collect()
    }

    /// One native call; None = not ours.
    pub fn call(&mut self, vm: &mut Vm, localize: &dyn Fn(&str) -> String, object: &str, method: &str, args: &[Value]) -> Result<Option<Value>, String> {
        if object == "Game" && method == "OnMenuHilight" {
            self.highlight = args.get(1).map_or(0.0, Value::number).max(0.0) as usize;
            return Ok(Some(Value::Undefined));
        }
        if object == "Game" {
            return Ok(matches!(method, "OnMenuGetItemEnabled" | "IsSinglePlayerMode").then_some(Value::Bool(true)));
        }
        if object != "FEChallengeMap" {
            return Ok(None);
        }
        Ok(Some(match method {
            // The list's region; the map and the news are never chosen.
            "UpdateRegionHighlight" => Value::Number(0.0),
            "GetStuffMenuItems" => {
                let rows = self.rows(localize);
                let values = std::iter::once(Value::Number(rows.len() as f64)).chain(rows.into_iter().map(Value::Text)).collect();
                Value::Object(vm.array(values)?)
            }
            "GetStuffTitleText" => Value::Text(match self.group.and_then(|group| self.data.groups.get(group)) {
                Some(group) => localize(&group.label).replace("%d", &group.places.len().to_string()),
                None => localize("ID_CHALLENGE_MAP_STUFF"),
            }),
            "GetStuffMenuChallengeFilterType" => Value::Bool(true),
            // Without news the movie shows its own text for none.
            "GetMapDistrictText" | "GetNewsItemIcon" | "GetNewsItemText" => Value::Text(String::new()),
            _ => return Ok(None),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_opens_a_group_travels_and_goes_back() {
        let place = |id: &str, x: f32| format!(r#"{{"id":"{id}","name":"{id} name","matrix":[[1,0,0,0],[0,1,0,0],[0,0,1,0],[{x},5,0,1]]}}"#);
        let text = format!(r#"{{"destinations":[{},{}],"map":{{"picture":"map512","bounds":[100,-100,100,-100,200,200]}},
            "map_groups":[{{"label":"L","places":["gone"]}},{{"label":"P","places":["a","b"]}}]}}"#, place("a", 0.0), place("b", 100.0));
        let data = MapData::parse(&text).unwrap().unwrap();
        assert_eq!(data.groups.len(), 1, "a group without places is left out");
        let mut map = MapHost::new(data.into());
        let localize = |id: &str| format!("{id} (%d)");
        assert_eq!(map.rows(&localize), ["P (2)"]);
        assert_eq!(map.select(), Some(Step::List));
        assert_eq!(map.rows(&localize), ["a name", "b name"]);
        map.highlight = 1;
        assert_eq!(map.markers(), [([0.0, 0.0], false), ([99.0, 0.0], true)]);
        assert_eq!(map.select(), Some(Step::Travel("b".into())));
        assert_eq!((map.back(), map.highlight), (Step::List, 0));
        assert_eq!(map.back(), Step::Close);
        assert!(MapData::parse(r#"{"destinations":[],"map":null}"#).unwrap().is_none());
    }
}
