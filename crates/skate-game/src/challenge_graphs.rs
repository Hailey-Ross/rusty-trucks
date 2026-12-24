//! The exported challenge state graphs (`assets/private/challenge_graphs`, doc 42 "Challenge state graphs as data"):
//! reads `index.json`, each graph's json and chunks, and builds the VM graph with its parent chain. A later folder
//! (a mod's) replaces a graph of the same name.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use skate_core::challenges::graph_vm::runner::{Graph, GraphDef, HandlerDef, StateDef};

const FORMAT: &str = "skate3rust.challenge-graphs";
const MAX_CHAIN: usize = 32;

#[derive(Deserialize)]
struct IndexFile {
    format: String,
    version: u32,
    graphs: BTreeMap<String, IndexEntry>,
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
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

impl GraphLibrary {
    /// The private install's `challenge_graphs` folder: `<assets>/private/challenge_graphs`.
    pub(crate) fn retail_folder(assets: &Path) -> PathBuf {
        assets.join("private").join("challenge_graphs")
    }

    pub(crate) fn load(folders: &[PathBuf]) -> Result<GraphLibrary, String> {
        let mut entries = BTreeMap::new();
        for dir in folders {
            let index: IndexFile = read_json(&dir.join("index.json"))?;
            if index.format != FORMAT || index.version != 1 {
                return Err(format!("{}: format {} version {}", dir.display(), index.format, index.version));
            }
            for (name, entry) in index.graphs {
                let file: GraphFile = read_json(&dir.join(&entry.json))?;
                if file.name != name {
                    return Err(format!("{}: index names {name}, the file says {}", dir.display(), file.name));
                }
                let chunks_path = dir.join(&entry.chunks);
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
        Ok(GraphLibrary { entries })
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
        Graph::load(&chain).map_err(|e| format!("{name}: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
