//! The exported challenge state graphs (`assets/private/challenge_graphs`, doc 42 "Challenge state graphs as data"):
//! reads `index.json`, each graph's json and chunks, and builds the VM graph with its parent chain. A later folder
//! (a mod's) replaces a graph of the same name.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use skate_core::challenges::graph_vm::runner::{Graph, GraphDef, HandlerDef, StateDef};
use skate_core::challenges::world_scripts::InstanceDef;

const FORMAT: &str = "skate3rust.challenge-graphs";
/// The world scripts (`assets/private/world_scripts`, doc 42 "World scripts", research b1192): the same graph files.
const WORLD_FORMAT: &str = "skate3rust.world-scripts";
const MAX_CHAIN: usize = 32;

#[derive(Deserialize)]
struct IndexFile {
    format: String,
    version: u32,
    graphs: BTreeMap<String, IndexEntry>,
    #[serde(default)]
    instances: BTreeMap<String, InstanceFile>,
    #[serde(default)]
    locators: BTreeMap<String, [[f32; 4]; 4]>,
    #[serde(default)]
    splines: BTreeMap<String, SplineFile>,
}

#[derive(Deserialize)]
struct InstanceFile {
    name: String,
    transform: [[f32; 4]; 4],
    #[serde(rename = "box")]
    bounds: [[f32; 3]; 2],
    graphs: BTreeMap<String, String>,
    parameters: BTreeMap<String, BTreeMap<String, ParameterFile>>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ParameterFile {
    One(ParameterItem),
    Many(Vec<ParameterItem>),
}

#[derive(Deserialize)]
struct ParameterItem {
    value: String,
    flags: u32,
}

#[derive(Deserialize)]
pub(crate) struct SplineFile {
    pub(crate) guid: String,
    pub(crate) segments: Vec<Vec<f32>>,
}

fn hex(field: &str, text: &str) -> Result<u64, String> {
    u64::from_str_radix(text, 16).map_err(|e| format!("{field} {text}: {e}"))
}

#[derive(Deserialize)]
struct IndexEntry {
    json: String,
    chunks: String,
}

#[derive(Deserialize)]
struct GraphFile {
    name: String,
    parent: Option<String>,
    states: Vec<StateFile>,
}

#[derive(Deserialize)]
struct StateFile {
    name: String,
    handlers: Vec<HandlerFile>,
}

#[derive(Deserialize)]
struct HandlerFile {
    message: Option<String>,
    message_id: u32,
    name: Option<String>,
    offset: usize,
    size: usize,
}

pub(crate) struct GraphLibrary {
    entries: BTreeMap<String, (GraphDef, Vec<u8>)>,
    world: bool,
    /// World scripts only: instances by guid, locators by name, splines by record key (later folders win).
    pub(crate) instances: BTreeMap<u64, InstanceDef>,
    pub(crate) locators: BTreeMap<String, [[f32; 4]; 4]>,
    pub(crate) splines: BTreeMap<u64, SplineFile>,
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// A file an index names, inside its own folder.
pub(crate) fn inside(dir: &Path, file: &str) -> Result<PathBuf, String> {
    let plain = !file.is_empty() && Path::new(file).components().all(|c| matches!(c, std::path::Component::Normal(_)));
    if plain { Ok(dir.join(file)) } else { Err(format!("{}: {file:?} is not a file in this folder", dir.display())) }
}

impl GraphLibrary {
    /// The private install's `challenge_graphs` folder: `<assets>/private/challenge_graphs`.
    pub(crate) fn retail_folder(assets: &Path) -> PathBuf {
        assets.join("private").join("challenge_graphs")
    }

    pub(crate) fn load(folders: &[PathBuf]) -> Result<GraphLibrary, String> {
        Self::load_format(folders, false)
    }

    /// The world scripts' graphs: `<assets>/private/world_scripts` and mods' folders after it.
    pub(crate) fn load_world(folders: &[PathBuf]) -> Result<GraphLibrary, String> {
        Self::load_format(folders, true)
    }

    fn load_format(folders: &[PathBuf], world: bool) -> Result<GraphLibrary, String> {
        let format = if world { WORLD_FORMAT } else { FORMAT };
        let mut entries = BTreeMap::new();
        let (mut instances, mut locators, mut splines) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
        for dir in folders {
            let index: IndexFile = read_json(&dir.join("index.json"))?;
            if index.format != format || index.version != 1 {
                return Err(format!("{}: format {} version {}", dir.display(), index.format, index.version));
            }
            for (guid, i) in index.instances {
                let mut def = InstanceDef { name: i.name, transform: i.transform, bounds: i.bounds, ..Default::default() };
                for (graph, event) in i.graphs {
                    def.graphs.insert(graph, hex("event", &event)?);
                }
                for (group, fields) in i.parameters {
                    let group = def.parameters.entry(group).or_default();
                    for (field, p) in fields {
                        let items = match p {
                            ParameterFile::One(p) => vec![p],
                            ParameterFile::Many(items) => items,
                        };
                        let items = items.iter().map(|p| Ok((hex("parameter", &p.value)?, p.flags))).collect::<Result<Vec<_>, String>>()?;
                        group.insert(field, items);
                    }
                }
                instances.insert(hex("instance", &guid)?, def);
            }
            locators.extend(index.locators);
            for (key, spline) in index.splines {
                splines.insert(hex("spline", &key)?, spline);
            }
            for (name, entry) in index.graphs {
                let file: GraphFile = read_json(&inside(dir, &entry.json)?)?;
                if file.name != name {
                    return Err(format!("{}: index names {name}, the file says {}", dir.display(), file.name));
                }
                let chunks_path = inside(dir, &entry.chunks)?;
                let chunks = std::fs::read(&chunks_path).map_err(|e| format!("{}: {e}", chunks_path.display()))?;
                let def = GraphDef {
                    name: file.name,
                    parent: file.parent,
                    states: file.states.into_iter().map(|s| StateDef {
                        name: s.name,
                        handlers: s.handlers.into_iter().map(|h| HandlerDef {
                            message: h.message.unwrap_or_default(),
                            message_id: h.message_id,
                            name: h.name.unwrap_or_default(),
                            offset: h.offset,
                            size: h.size,
                        }).collect(),
                    }).collect(),
                };
                entries.insert(name, (def, chunks));
            }
        }
        Ok(GraphLibrary { entries, world, instances, locators, splines })
    }

    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    /// The graph `name` over its parent chain, loaded into the VM.
    pub(crate) fn graph(&self, name: &str) -> Result<Graph, String> {
        let mut chain: Vec<(&GraphDef, &[u8])> = Vec::new();
        let mut next = Some(name);
        while let Some(current) = next {
            if chain.len() >= MAX_CHAIN {
                return Err(format!("{name}: parent chain longer than {MAX_CHAIN}"));
            }
            let (def, chunks) = self.entries.get(current).ok_or_else(|| format!("{name}: no graph {current}"))?;
            chain.push((def, chunks.as_slice()));
            next = def.parent.as_deref();
        }
        let graph = if self.world { Graph::load_world(&chain) } else { Graph::load(&chain) };
        graph.map_err(|e| format!("{name}: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Data-gated: SKATE3_WORLD_SCRIPTS = an exported world_scripts folder. Every graph loads over `default`.
    #[test]
    fn exported_world_scripts_load() {
        let Some(dir) = std::env::var_os("SKATE3_WORLD_SCRIPTS") else { return };
        let lib = GraphLibrary::load_world(&[PathBuf::from(dir)]).unwrap();
        let names: Vec<String> = lib.names().map(str::to_owned).collect();
        assert_eq!(names.len(), 23, "{names:?}");
        for name in &names {
            let graph = lib.graph(name).unwrap();
            assert!(graph.world && graph.state_index("initial").is_some(), "{name}");
        }
        for name in &names {
            let globals: Vec<String> = lib.graph(name).unwrap().globals.iter().map(|(n, _)| n.to_string()).collect();
            if !globals.is_empty() {
                eprintln!("{name} helper globals: {globals:?}");
            }
        }
        assert_eq!(lib.instances.len(), 3);
        assert!(lib.locators.contains_key("hom_dwtn_09_spawnpoint_reporter"));
        assert_eq!(lib.splines[&0x0B92_1A45_8000_6B1E].segments.len(), 2);

        use skate_core::challenges::world_bindings::{Bindings, Kind, Request};
        use skate_core::challenges::world_scripts::WorldScripts;
        let places = crate::world_script_runtime::places(&lib).unwrap();
        let mut scripts = WorldScripts::new(lib.instances.clone());
        scripts.natives = crate::world_script_runtime::BINDINGS.iter().map(|b| b.to_string()).collect();
        let guid = 0x2C70_1706_0022_199B;
        let mut state = skate_core::challenges::world_bindings::ScriptState::default();
        let mut host = Bindings::new(&places, guid, &mut state);
        let errors = scripts.command(guid, "start", "test", &mut |n| lib.graph(n), &mut host).unwrap();
        eprintln!("hom_dwtn_09 start: errors {errors:?} state {:?} unported {:?}", scripts.state(guid), host.unported);
        for r in &host.requests {
            eprintln!("  {r:?}");
        }
        assert!(errors.is_empty(), "{errors:?}");
        let reporter = places.locators["hom_dwtn_09_spawnpoint_reporter"];
        assert!(host.requests.iter().any(|r| matches!(r, Request::Spawn { kind: Kind::Pedestrian, model, .. } if model == "female_granny_2")));
        assert!(host.requests.iter().any(|r| matches!(r, Request::Spawn { transform, .. } if *transform == reporter)), "{:?}", host.requests);
        assert!(host.requests.iter().any(|r| matches!(r, Request::Spawn { kind: Kind::Vehicle, model, .. } if model == "suv01")));
        assert!(scripts.is_live(guid));

        // hom_dwtn_05 (b1206): one spline container split into four, param 0's Model.Spline[1..4].
        assert_eq!(lib.splines.len(), 5);
        let dwtn05 = 0x2C70_1706_0022_18DA;
        let items = &lib.instances[&dwtn05].parameters["Model"]["Spline"];
        assert_eq!(items.iter().map(|&(_, f)| f & 0xFFFF).collect::<Vec<_>>(), vec![1, 2, 3, 4]);
        assert_eq!(items.iter().map(|&(k, _)| lib.splines[&k].segments.len()).collect::<Vec<_>>(), vec![36, 36, 27, 27]);
        let mut places = places;
        let tables = PathBuf::from(std::env::var_os("SKATE3_WORLD_SCRIPTS").unwrap()).join("..").join("living_world").join("tables.json");
        places.available = crate::world_script_runtime::available(&tables);
        let cars = |requests: &[Request]| requests.iter().filter(|r| matches!(r, Request::Spawn { kind: Kind::Vehicle, .. })).count();
        let mut state = skate_core::challenges::world_bindings::ScriptState::default();
        let mut host = Bindings::new(&places, dwtn05, &mut state);
        let errors = scripts.command(dwtn05, "start", "test", &mut |n| lib.graph(n), &mut host).unwrap();
        eprintln!("hom_dwtn_05 start: errors {errors:?} state {:?} unported {:?} requests {}", scripts.state(dwtn05), host.unported, host.requests.len());
        assert!(errors.is_empty() && host.unported.is_empty(), "{errors:?} {:?}", host.unported);
        assert_eq!(cars(&host.requests), 4);
        // kSpawnPeriod 2.5 s = 150 ticks, expiring on update 151; timerexpired spawns the next group and resets it.
        let mut ticks = 0;
        let fired = loop {
            ticks += 1;
            let t = state.tick(&places);
            if !t.timers.is_empty() {
                break t.timers;
            }
            assert!(ticks < 400);
        };
        assert_eq!((ticks, fired.len(), fired[0].0), (151, 1, dwtn05));
        let id = fired[0].1;
        let mut host = Bindings::new(&places, dwtn05, &mut state);
        let msg = [("TimerID", skate_core::challenges::graph_vm::value::Value::Num(id as f32))];
        let errors = scripts.post_to(dwtn05, &mut host, crate::challenge_graph_host::TIMER_EXPIRED, &msg);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(cars(&host.requests), 4);
        assert_eq!(state.timers.remaining(skate_core::challenges::timers::TimerId(id)), Some(150));
    }

    #[test]
    fn missing_folder_is_an_error() {
        let err = GraphLibrary::load(&[PathBuf::from("does-not-exist-challenge-graphs")]).err().unwrap();
        assert!(err.contains("index.json"), "{err}");
    }

    #[test]
    fn wrong_format_and_unknown_parent_are_errors() {
        let dir = std::env::temp_dir().join(format!("skate-graphs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.json"), r#"{"format":"other","version":1,"graphs":{}}"#).unwrap();
        assert!(GraphLibrary::load(std::slice::from_ref(&dir)).err().unwrap().contains("format other"));
        std::fs::write(dir.join("index.json"),
            r#"{"format":"skate3rust.challenge-graphs","version":1,"graphs":{"a":{"json":"a.json","chunks":"a.chunks"}}}"#).unwrap();
        std::fs::write(dir.join("a.json"), r#"{"name":"a","parent":"missing","states":[]}"#).unwrap();
        std::fs::write(dir.join("a.chunks"), b"").unwrap();
        let library = GraphLibrary::load(std::slice::from_ref(&dir)).unwrap();
        assert_eq!(library.names().collect::<Vec<_>>(), vec!["a"]);
        assert!(library.graph("a").err().unwrap().contains("no graph missing"));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Every exported retail graph loads with its parent chain (`SKATE3_ASSET_ROOT` = the install's assets folder).
    #[test]
    #[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
    fn every_retail_graph_loads() {
        let assets = PathBuf::from(std::env::var("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT"));
        let library = GraphLibrary::load(&[GraphLibrary::retail_folder(&assets)]).unwrap();
        let names: Vec<String> = library.names().map(str::to_owned).collect();
        assert_eq!(names.len(), 41);
        let handlers: usize = names.iter().map(|n| library.graph(n).unwrap().states.iter().map(|s| s.handlers.len()).sum::<usize>()).sum();
        assert!(handlers >= 955, "{handlers} handlers with parents counted");
    }
}
