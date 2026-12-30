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
    /// Parameter group -> field -> its items as (value, flags = type << 16 | index): one item with index 0xFFFF for a
    /// scalar, else an array's elements (hom_indu_02: `Model.Spline` = [(spline key, 0x20001)]; research b1206).
    pub parameters: BTreeMap<String, BTreeMap<String, Vec<(u64, u32)>>>,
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

    /// WorldScripting.GetSharedVars' copies (82D03240, research b1205): every known instance's vars table (handler
    /// param 3) as the objectives see it; an instance no command has run on gives an empty table.
    pub fn shared_vars(&self) -> BTreeMap<u64, super::predicate::Value> {
        let empty = || super::predicate::Value::Record(Default::default());
        self.instances.keys().map(|g| {
            let v = self.live.get(g).map_or_else(empty, |l| to_objective(&l.runner.heap, &l.runner.vars, 0).unwrap_or_else(empty));
            (*g, v)
        }).collect()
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

/// A world script value as an objective value: numbers, strings, booleans, uint64 handles and tables (a table with
/// only its 1..n array part as a list, any other as a record with integer keys as text); functions and other
/// userdata are left out, as retail's serializer does not carry them [inferred].
fn to_objective(heap: &super::graph_vm::value::Heap, v: &Value, depth: u32) -> Option<super::predicate::Value> {
    use super::graph_vm::value::{Key, UserdataKind};
    use super::predicate::Value as P;
    Some(match v {
        Value::Nil => P::Nil,
        Value::Bool(b) => P::Bool(*b),
        Value::Num(n) => P::Num(*n),
        Value::Str(s) => P::Str(s.clone()),
        Value::Userdata(u) if u.kind == UserdataKind::UInt64 => P::Handle(u.handle),
        Value::Table(id) if depth < 8 => {
            let t = heap.table(*id).ok()?;
            let array: Vec<P> = t.array.iter().map(|x| to_objective(heap, x, depth + 1).unwrap_or(P::Nil)).collect();
            let hash: Vec<(&Key, &Value)> = t.hash.iter().filter(|(_, x)| !matches!(x, Value::Nil)).collect();
            if hash.is_empty() && array.iter().all(|x| *x != P::Nil) {
                return Some(P::List(array.into()));
            }
            let mut map = BTreeMap::new();
            for (i, x) in array.into_iter().enumerate().filter(|(_, x)| *x != P::Nil) {
                map.insert(std::sync::Arc::from(format!("{}", i + 1).as_str()), x);
            }
            for (k, x) in hash {
                let key: std::sync::Arc<str> = match k {
                    Key::Str(s) => s.clone(),
                    Key::Num(bits) => {
                        let n = f32::from_bits(*bits);
                        if n.fract() == 0.0 { format!("{}", n as i64).into() } else { continue }
                    }
                    _ => continue,
                };
                if let Some(x) = to_objective(heap, x, depth + 1) {
                    map.insert(key, x);
                }
            }
            P::Record(std::sync::Arc::new(map))
        }
        _ => return None,
    })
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
    fn shared_vars_copy_handles_lists_and_fields() {
        use super::super::graph_vm::value::{Heap, UserdataKind};
        use super::super::predicate::Value as P;
        let mut heap = Heap::new();
        let vars = heap.new_table(0, 0);
        let reporter = heap.new_userdata(UserdataKind::UInt64, 7);
        heap.set_field(vars, "spawnReporter", reporter).unwrap();
        heap.set_field(vars, "numpeds", Value::Num(2.0)).unwrap();
        let list = heap.new_table(0, 0);
        for (i, h) in [3u64, 4].into_iter().enumerate() {
            let u = heap.new_userdata(UserdataKind::UInt64, h);
            heap.set(list, &Value::Num(i as f32 + 1.0), u).unwrap();
        }
        heap.set_field(vars, "pedHandles", Value::Table(list)).unwrap();
        let Some(P::Record(r)) = to_objective(&heap, &Value::Table(vars), 0) else { panic!("a record") };
        assert_eq!(r.get("spawnReporter"), Some(&P::Handle(7)));
        assert_eq!(r.get("numpeds"), Some(&P::Num(2.0)));
        assert_eq!(r.get("pedHandles"), Some(&P::List(vec![P::Handle(3), P::Handle(4)].into())));
        let s = scripts();
        assert_eq!(s.shared_vars().get(&0x2C70), Some(&P::Record(Default::default())), "no command run yet: an empty table");
        assert_eq!(s.shared_vars().get(&9), None, "unknown guid: nil");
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
