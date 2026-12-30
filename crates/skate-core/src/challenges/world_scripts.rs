//! World script instances (doc 42 "World scripts", research b1192 / b1193): a hull's 0xEB0029 record ties a volume
//! guid to its `<definition>/oncommand_<name>` graphs. `WorldScriptCommand(guid, name)` runs that graph on the
//! instance's own runner, so the vars table (handler param 3) and whatever the start graph spawned outlive the graph
//! for the stop graph. Engine-free: the game loads graphs and supplies the bindings through `Host`.

use std::collections::BTreeMap;

use super::graph_vm::interp::Host;
use super::graph_vm::runner::{Graph, Runner};
use super::graph_vm::value::Value;
use super::graph_vm::VmError;

/// The state whose entry finishes a WorldScriptCommandAndWait (ChangeState 82D05980 compares the new state with the
/// hash of "complete" at 830C6070; research b1203). A mod graph finishes its command the same way.
pub const COMPLETE_STATE: &str = "complete";

/// One exported instance (`world_scripts/index.json` `instances`, keyed by guid).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InstanceDef {
    pub name: String,
    pub transform: [[f32; 4]; 4],
    pub bounds: [[f32; 3]; 2],
    /// Graph name -> the second word of its retail entry (meaning not identified, b1193).
    pub graphs: BTreeMap<String, u64>,
    /// Parameter group -> field -> (value, flags) (hom_indu_02: `Model.Spline` = the spline record key, flags 0x20001).
    pub parameters: BTreeMap<String, BTreeMap<String, (u64, u32)>>,
}

#[derive(Debug, PartialEq)]
pub enum CommandError {
    UnknownGuid(u64),
    NoGraph { guid: u64, command: String },
    Load(String),
    Vm(VmError),
}

struct Live {
    runner: Runner,
    graph: Graph,
    owner: String,
}

/// Every known instance by guid and the live ones (those a command has run on).
#[derive(Default)]
pub struct WorldScripts {
    pub instances: BTreeMap<u64, InstanceDef>,
    /// The bindings (`Pedestrian.Spawn` ...) every new instance runner gets; calls go to the host.
    pub natives: Vec<String>,
    live: BTreeMap<u64, Live>,
}

impl WorldScripts {
    pub fn new(instances: BTreeMap<u64, InstanceDef>) -> WorldScripts {
        WorldScripts { instances, natives: Vec::new(), live: BTreeMap::new() }
    }

    /// The graph a command runs: the instance's `.../oncommand_<command>` entry, command lowercased (828A9E38
    /// lowercases before hashing). NOT RETAIL YET: retail matches a hash in 82D03050 (not read); every disc instance
    /// names its graphs this way.
    pub fn graph_for(&self, guid: u64, command: &str) -> Result<&str, CommandError> {
        let def = self.instances.get(&guid).ok_or(CommandError::UnknownGuid(guid))?;
        let suffix = format!("/oncommand_{}", command.to_ascii_lowercase());
        def.graphs.keys().find(|g| g.ends_with(&suffix)).map(String::as_str)
            .ok_or_else(|| CommandError::NoGraph { guid, command: command.into() })
    }

    /// Runs `command` on the instance: its graph from `load`, entered at `initial`, on the instance's runner (made on
    /// the first command, kept afterwards). Handler errors come back as the Vec.
    pub fn command(&mut self, guid: u64, command: &str, owner: &str, load: &mut dyn FnMut(&str) -> Result<Graph, String>,
                   host: &mut dyn Host) -> Result<Vec<VmError>, CommandError> {
        let name = self.graph_for(guid, command)?.to_owned();
        let graph = load(&name).map_err(CommandError::Load)?;
        let live = match self.live.remove(&guid) {
            Some(mut live) => {
                live.runner.current = None;
                live.runner.pending = None;
                live.graph = graph;
                live
            }
            None => {
                let mut runner = Runner::new().map_err(CommandError::Vm)?;
                for n in &self.natives {
                    runner.heap.register_native(n).map_err(CommandError::Vm)?;
                }
                runner.heap.register_enum("Spline.eStartType", &[("StopAtEnd", 0.0), ("Looping", 1.0), ("Oscillate", 2.0)]).map_err(CommandError::Vm)?;
                if let Some(def) = self.instances.get(&guid) {
                    runner.challenge = super::world_bindings::provider(&mut runner.heap, &def.parameters).map_err(CommandError::Vm)?;
                }
                Live { runner, graph, owner: owner.into() }
            }
        };
        let live = self.live.entry(guid).or_insert(live);
        Ok(live.runner.start(&live.graph, host, "initial"))
    }

    /// Posts a message to every live instance's graph (timers, distance events).
    pub fn post(&mut self, host: &mut dyn Host, message_id: u32) -> Vec<VmError> {
        let mut errors = Vec::new();
        for live in self.live.values_mut() {
            errors.extend(live.runner.post(&live.graph, host, message_id, &[]));
        }
        errors
    }

    /// A message to one instance (a spline distance event: message 0xB0B425B8 with `EventId`).
    pub fn post_to(&mut self, guid: u64, host: &mut dyn Host, message_id: u32, fields: &[(&str, Value)]) -> Vec<VmError> {
        match self.live.get_mut(&guid) {
            Some(live) => live.runner.post(&live.graph, host, message_id, fields),
            None => Vec::new(),
        }
    }

    pub fn is_live(&self, guid: u64) -> bool {
        self.live.contains_key(&guid)
    }

    /// The current state of an instance's graph (`complete` once its graph finished).
    pub fn state(&self, guid: u64) -> Option<&str> {
        self.live.get(&guid).and_then(|l| l.runner.current.as_deref())
    }

    /// Drops every instance `owner` started (challenge end, mod disable); the caller unspawns what they spawned.
    pub fn drop_owner(&mut self, owner: &str) -> Vec<u64> {
        let gone: Vec<u64> = self.live.iter().filter(|(_, l)| l.owner == owner).map(|(g, _)| *g).collect();
        for g in &gone {
            self.live.remove(g);
        }
        gone
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scripts() -> WorldScripts {
        let mut def = InstanceDef { name: "hom_x_ws_ped_01".into(), ..Default::default() };
        def.graphs.insert("hom_x/oncommand_start".into(), 1);
        def.graphs.insert("hom_x/oncommand_stop".into(), 2);
        WorldScripts::new(BTreeMap::from([(0x2C70, def)]))
    }

    #[test]
    fn commands_resolve_to_the_instance_graphs() {
        let s = scripts();
        assert_eq!(s.graph_for(0x2C70, "Start"), Ok("hom_x/oncommand_start"));
        assert_eq!(s.graph_for(0x2C70, "stop"), Ok("hom_x/oncommand_stop"));
        assert_eq!(s.graph_for(0x2C70, "pause"), Err(CommandError::NoGraph { guid: 0x2C70, command: "pause".into() }));
        assert_eq!(s.graph_for(7, "start"), Err(CommandError::UnknownGuid(7)));
    }
}
