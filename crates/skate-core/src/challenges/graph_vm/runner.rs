//! The state graph runner (research b830 section 1 and 3, b832): a graph is states by name, each a set of message
//! handlers; a handler gets (challenge, message, vars). `ChangeState` is deferred: after the message, the old state
//! gets `stateexit`, the new one `stateenter`. The `global` state's handlers run for every message, after the current
//! state's (the rule the hand-ported machines already follow, `ots.rs` module doc, b832).
use super::chunk;
use super::interp::{Host, Interp, Program};
use super::lib;
use super::value::{FuncRef, Heap, UserdataKind, Value};
use super::VmError;
use std::sync::Arc;

pub const STATE_ENTER: u32 = 0xF0D7_14B1;
pub const STATE_EXIT: u32 = 0x67D6_355C;
pub const GLOBAL: &str = "global";
pub const INITIAL: &str = "initial";
pub const DEFAULT_BUDGET: u64 = 1_000_000;
const MAX_CHAINED_CHANGES: usize = 64;

/// One handler row of the export's `<graph>.json`: its chunk is `size` bytes at `offset` in `<graph>.chunks`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandlerDef {
    pub message: String,
    pub message_id: u32,
    pub name: String,
    pub offset: usize,
    pub size: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateDef {
    pub name: String,
    pub handlers: Vec<HandlerDef>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphDef {
    pub name: String,
    pub parent: Option<String>,
    pub states: Vec<StateDef>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Handler {
    pub message_id: u32,
    pub name: String,
    pub func: FuncRef,
}

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub name: Arc<str>,
    pub handlers: Vec<Handler>,
}

/// A loaded graph: its own states over its parents' (a child state replaces the parent's state of the same name).
#[derive(Clone, Debug, PartialEq)]
pub struct Graph {
    pub name: String,
    pub states: Vec<State>,
    pub program: Program,
    /// A world script graph (b1192): handlers take 5 arguments and chunks may define helper globals.
    pub world: bool,
    /// Helper closures the chunks' main functions define, set as globals before every handler call.
    pub globals: Vec<(Arc<str>, FuncRef)>,
}

impl Graph {
    /// `chain` is the graph first, then each parent up to the root, each with its `.chunks` bytes.
    pub fn load(chain: &[(&GraphDef, &[u8])]) -> Result<Graph, VmError> {
        Self::load_kind(chain, false)
    }

    /// A world script graph (`<definition>/<event>` over `default`, research b1192).
    pub fn load_world(chain: &[(&GraphDef, &[u8])]) -> Result<Graph, VmError> {
        Self::load_kind(chain, true)
    }

    fn load_kind(chain: &[(&GraphDef, &[u8])], world: bool) -> Result<Graph, VmError> {
        let mut globals = Vec::new();
        let name = chain.first().map(|(g, _)| g.name.clone()).ok_or_else(|| VmError::Load("empty chain".into()))?;
        let mut program = Program::default();
        let mut states: Vec<State> = Vec::new();
        for (def, bytes) in chain.iter().rev() {
            for s in &def.states {
                let mut handlers = Vec::new();
                for h in &s.handlers {
                    let end = h.offset.checked_add(h.size).filter(|&e| e <= bytes.len());
                    let end = end.ok_or_else(|| {
                        VmError::Load(format!("{}.{}.{}: chunk range outside the file", def.name, s.name, h.name))
                    })?;
                    let at = |e: VmError| VmError::Load(format!("{}.{}.{}: {e}", def.name, s.name, h.name));
                    let c = chunk::load(&bytes[h.offset..end]).map_err(at)?;
                    if c.len != h.size {
                        return Err(at(VmError::Load(format!("chunk is {} bytes, row says {}", c.len, h.size))));
                    }
                    let chunk = program.chunks.len() as u32;
                    let proto = if world {
                        let (proto, _, others) = c.handler_and_globals().map_err(at)?;
                        globals.extend(others.into_iter().map(|(n, p)| (n, FuncRef { chunk, proto: p })));
                        proto
                    } else {
                        c.handler().map_err(at)?.0
                    };
                    let func = FuncRef { chunk, proto };
                    program.chunks.push(c);
                    handlers.push(Handler { message_id: h.message_id, name: h.name.clone(), func });
                }
                let state = State { name: s.name.as_str().into(), handlers };
                match states.iter_mut().find(|o| o.name == state.name) {
                    Some(o) => *o = state,
                    None => states.push(state),
                }
            }
        }
        Ok(Graph { name, states, program, world, globals })
    }

    pub fn state_index(&self, name: &str) -> Option<usize> {
        self.states.iter().position(|s| &*s.name == name)
    }
}

/// One running graph instance. Everything the scripts can reach lives in `heap`, so `snapshot` captures it whole.
#[derive(Clone, Debug, PartialEq)]
pub struct Runner {
    pub heap: Heap,
    pub current: Option<Arc<str>>,
    pub pending: Option<Arc<str>>,
    /// r0 of every handler: retail's is a DataProvider userdata (b1115), pushed new for every message, so a
    /// DataProvider here gets a new object per message; any other value (a table for tests) is passed as is.
    pub challenge: Value,
    /// r2 of every handler: the per-run script state.
    pub vars: Value,
    /// A world handler's param 2: the running graph's own table (hom_dwtn_05 keeps StartNewCarGroup / kSpawnPeriod in it
    /// from stateenter for timerexpired), new when a command starts its graph [inferred lifetime].
    pub graph_locals: Value,
    pub budget: u64,
}

impl Runner {
    pub fn new() -> Result<Runner, VmError> {
        let mut heap = Heap::new();
        lib::install(&mut heap)?;
        let challenge = Value::Table(heap.new_table(0, 0));
        let vars = Value::Table(heap.new_table(0, 0));
        Ok(Runner { heap, current: None, pending: None, challenge, vars, graph_locals: Value::Nil, budget: DEFAULT_BUDGET })
    }

    /// A runner whose r0 is a DataProvider userdata with the host's `handle`.
    pub fn with_provider(handle: u64) -> Result<Runner, VmError> {
        let mut r = Runner::new()?;
        r.heap.collect(&[r.vars.clone()]);
        r.challenge = r.heap.new_userdata(UserdataKind::DataProvider, handle);
        Ok(r)
    }

    /// Enters the first state (retail's start path not read: entering `initial` with stateenter is assumed).
    pub fn start(&mut self, graph: &Graph, host: &mut dyn Host, state: &str) -> Vec<VmError> {
        self.pending = Some(state.into());
        if graph.world {
            self.graph_locals = Value::Table(self.heap.new_table(0, 0));
        }
        let mut errors = Vec::new();
        self.flush(graph, host, &mut errors);
        self.heap.collect(&[self.challenge.clone(), self.vars.clone(), self.graph_locals.clone()]);
        errors
    }

    /// Posts one message: the current state's handlers for `message_id`, then the global state's, then the deferred
    /// state change. A handler that errors stops; the others still run (b1114: log, stop that handler, keep going).
    pub fn post(&mut self, graph: &Graph, host: &mut dyn Host, message_id: u32, fields: &[(&str, Value)]) -> Vec<VmError> {
        let mut errors = Vec::new();
        match self.message(fields) {
            Ok(msg) => {
                self.dispatch(graph, host, message_id, msg, &mut errors);
                self.flush(graph, host, &mut errors);
            }
            Err(e) => errors.push(e),
        }
        self.heap.collect(&[self.challenge.clone(), self.vars.clone(), self.graph_locals.clone()]);
        errors
    }

    fn message(&mut self, fields: &[(&str, Value)]) -> Result<Value, VmError> {
        let t = self.heap.new_table(0, fields.len());
        for (k, v) in fields {
            self.heap.set_field(t, k, v.clone())?;
        }
        Ok(Value::Table(t))
    }

    fn dispatch(&mut self, graph: &Graph, host: &mut dyn Host, id: u32, msg: Value, errors: &mut Vec<VmError>) {
        let mut order: Vec<&Handler> = Vec::new();
        let current = self.current.as_deref().and_then(|n| graph.state_index(n));
        let global = graph.state_index(GLOBAL);
        for s in [current, global.filter(|g| Some(*g) != current)].into_iter().flatten() {
            order.extend(graph.states[s].handlers.iter().filter(|h| h.message_id == id));
        }
        let r0 = match self.challenge {
            Value::Userdata(u) if u.kind == UserdataKind::DataProvider => {
                self.heap.new_userdata(UserdataKind::DataProvider, u.handle)
            }
            ref v => v.clone(),
        };
        for (name, func) in &graph.globals {
            if let Err(e) = self.heap.set_global(name, Value::Func(*func)) {
                errors.push(e);
            }
        }
        for h in order {
            // A world handler: (definition, message, the graph's own table, the shared vars, param 4 unused by the disc).
            let args = if graph.world {
                vec![r0.clone(), msg.clone(), self.graph_locals.clone(), self.vars.clone(), Value::Nil]
            } else {
                vec![r0.clone(), msg.clone(), self.vars.clone()]
            };
            let mut it = Interp::new(&graph.program, &mut self.heap, host, self.budget);
            let r = it.call(&Value::Func(h.func), args);
            if let Some(next) = it.change_state.take() {
                self.pending = Some(next);
            }
            if let Err(e) = r {
                host.log(&format!("{}: handler {} failed: {e}", graph.name, h.name));
                errors.push(e);
            }
        }
    }

    fn flush(&mut self, graph: &Graph, host: &mut dyn Host, errors: &mut Vec<VmError>) {
        for _ in 0..MAX_CHAINED_CHANGES {
            let Some(next) = self.pending.take() else { return };
            if graph.state_index(&next).is_none() {
                errors.push(VmError::Runtime(format!("ChangeState to unknown state '{next}'")));
                return;
            }
            if self.current.is_some() {
                match self.message(&[]) {
                    Ok(m) => self.dispatch(graph, host, STATE_EXIT, m, errors),
                    Err(e) => errors.push(e),
                }
            }
            self.current = Some(next);
            match self.message(&[]) {
                Ok(m) => self.dispatch(graph, host, STATE_ENTER, m, errors),
                Err(e) => errors.push(e),
            }
        }
        if self.pending.is_some() {
            errors.push(VmError::Runtime(format!("more than {MAX_CHAINED_CHANGES} chained state changes")));
            self.pending = None;
        }
    }
}
