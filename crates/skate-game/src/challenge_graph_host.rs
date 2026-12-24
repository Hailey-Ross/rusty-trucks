//! The engine side of the challenge state graph VM (research b1114): natives by qualified name (`HUD2.ShowTeleportHUD`)
//! in a registry a mod can add to or override. Queries read `GraphHostState`, which the game fills; engine requests go
//! into an outbox of serializable `GraphCommand`s the game drains, so the VM never touches the ECS and the authority
//! stays in one place.
use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use skate_core::challenges::graph_vm::interp::Host;
use skate_core::challenges::graph_vm::value::{Heap, Userdata, Value};
use skate_core::challenges::graph_vm::VmError;
use skate_core::challenges::timers::{TimerId, Timers};

use crate::challenge_table::TableReader;

pub(crate) const TIMER_EXPIRED: u32 = 0x6957_2ED6;
pub(crate) const TRIGGER_ENTER: u32 = 0x5EAD_1B62;
pub(crate) const TRIGGER_EXIT: u32 = 0xE961_529A;
pub(crate) const TELEPORTER_SIGNUP: u32 = 0x23B5_9DD1;
pub(crate) const HUD_YES: u32 = 0xE4A8_382F;
pub(crate) const HUD_NO: u32 = 0x4EDC_56C2;
pub(crate) const HUD_POPUP_OPTION: u32 = 0x4213_35B9;
pub(crate) const ASSET_LOAD_COMPLETE: u32 = 0x236A_2BD8;

/// A script value as a command carries it: userdata keep their kind and handle (resolved through the challenge
/// table reader), tables and functions only their kind.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Arg {
    Nil,
    Bool(bool),
    Num(f32),
    Str(String),
    Userdata { kind: u8, handle: u64 },
    Table(u32),
    Function,
}

impl Arg {
    pub(crate) fn from_value(v: &Value) -> Arg {
        match v {
            Value::Nil => Arg::Nil,
            Value::Bool(b) => Arg::Bool(*b),
            Value::Num(n) => Arg::Num(*n),
            Value::Str(s) => Arg::Str(s.to_string()),
            Value::Userdata(u) => Arg::Userdata { kind: u.kind as u8, handle: u.handle },
            Value::Table(t) => Arg::Table(t.0),
            Value::Func(_) | Value::Native(_) => Arg::Function,
        }
    }
}

/// One engine request from a script: the native's name, its arguments, and the handle it returned to the script
/// when it creates something the game owns (a HUD, an indicator group, a save buffer).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct GraphCommand {
    pub(crate) native: String,
    pub(crate) args: Vec<Arg>,
    pub(crate) handle: Option<u32>,
}

/// What query natives answer, filled by the game before it posts messages.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct GraphHostState {
    pub(crate) local_player_id: f32,
    pub(crate) asset_load_complete: bool,
}

pub(crate) struct NativeCtx<'s> {
    pub(crate) name: &'s str,
    pub(crate) state: &'s GraphHostState,
    pub(crate) timers: &'s mut Timers,
    outbox: &'s mut Vec<GraphCommand>,
    next_handle: &'s mut u32,
}

impl NativeCtx<'_> {
    pub(crate) fn request(&mut self, args: &[Value]) {
        self.push(args, None);
    }

    /// Records the request with a new handle and returns that handle for the script to keep.
    pub(crate) fn create(&mut self, args: &[Value]) -> Value {
        *self.next_handle += 1;
        let h = *self.next_handle;
        self.push(args, Some(h));
        Value::Num(h as f32)
    }

    fn push(&mut self, args: &[Value], handle: Option<u32>) {
        let args = args.iter().map(Arg::from_value).collect();
        self.outbox.push(GraphCommand { native: self.name.to_string(), args, handle });
    }
}

pub(crate) type NativeFn =
    Arc<dyn Fn(&mut NativeCtx, &[Value], &mut Heap) -> Result<Vec<Value>, VmError> + Send + Sync>;

/// Natives and enum tables by qualified name. The Lua library names (`print`, `ChangeState`, `string.*`) are the
/// VM's own and cannot be replaced here.
#[derive(Clone, Default)]
pub(crate) struct NativeRegistry {
    natives: BTreeMap<String, NativeFn>,
    enums: BTreeMap<String, Vec<(String, EnumValue)>>,
}

/// One enum entry: a number, or text for the few string tables (`Broadcasters.Ports`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub(crate) enum EnumValue {
    Num(f32),
    Text(String),
}

#[derive(Deserialize)]
struct EnumsFile {
    format: String,
    version: u32,
    libraries: BTreeMap<String, BTreeMap<String, BTreeMap<String, EnumValue>>>,
}

const ENUMS_FORMAT: &str = "skate3rust.challenge-graph-enums";

fn request(ctx: &mut NativeCtx, args: &[Value], _: &mut Heap) -> Result<Vec<Value>, VmError> {
    ctx.request(args);
    Ok(Vec::new())
}

fn create(ctx: &mut NativeCtx, args: &[Value], _: &mut Heap) -> Result<Vec<Value>, VmError> {
    Ok(vec![ctx.create(args)])
}

/// b832 / b956: `AddCountdownTimer(seconds)` (82D5C230), seconds default 0, returns the new timer id.
fn add_countdown_timer(ctx: &mut NativeCtx, args: &[Value], _: &mut Heap) -> Result<Vec<Value>, VmError> {
    let seconds = args.first().and_then(Value::to_number).unwrap_or(0.0);
    Ok(vec![Value::Num(ctx.timers.add_countdown(seconds).0 as f32)])
}

fn local_player_id(ctx: &mut NativeCtx, _: &[Value], _: &mut Heap) -> Result<Vec<Value>, VmError> {
    Ok(vec![Value::Num(ctx.state.local_player_id)])
}

fn asset_load_complete(ctx: &mut NativeCtx, _: &[Value], _: &mut Heap) -> Result<Vec<Value>, VmError> {
    Ok(vec![Value::Bool(ctx.state.asset_load_complete)])
}

const REQUESTS: [&str; 11] = [
    "Effects.StartEffect",
    "HUD2.ShowCentralMessage",
    "Challenge.CompleteChallenge",
    "DMO.RestoreFromSavedState",
    "DMO.ReleaseSerializeBuffer",
    "Teleport.ToWorldFileLocation",
    "VisualIndicators.AddLocationIndicator",
    "Trigger.ResetTriggerVolumeState",
    "HUD2.ShowTeleportHUD",
    "Popup.ShowYesNoPopup",
    "FrontEnd.ShowGenericAttributePopup",
];

const CREATES: [&str; 3] = ["VisualIndicators.CreateGroup", "HUD2.SetupTeleportHUD", "DMO.DeserializeAndSaveState"];

impl NativeRegistry {
    /// The retail natives ported so far (graphs `dummy`, `testing_dmo_reset`, `teleport`).
    pub(crate) fn retail() -> NativeRegistry {
        let mut r = NativeRegistry::default();
        r.register("ChallengeTimer.AddCountdownTimer", add_countdown_timer);
        r.register("Online.GetLocalPlayerID", local_player_id);
        r.register("ChallengeAsset.IsChallengeAssetLoadComplete", asset_load_complete);
        for name in REQUESTS {
            r.register(name, request);
        }
        for name in CREATES {
            r.register(name, create);
        }
        r
    }

    /// Reads `enums.json` (exported from the player's default.xex, doc 42) from each folder in order; a later folder (a
    /// mod's) adds or replaces single entries. A folder without the file is skipped.
    pub(crate) fn load_enums(&mut self, folders: &[std::path::PathBuf]) -> Result<usize, String> {
        let mut files = 0;
        for dir in folders {
            let path = dir.join("enums.json");
            let Ok(bytes) = std::fs::read(&path) else { continue };
            let file: EnumsFile = serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
            if file.format != ENUMS_FORMAT || file.version != 1 {
                return Err(format!("{}: format {} version {}", path.display(), file.format, file.version));
            }
            for (library, enums) in file.libraries {
                for (name, entries) in enums {
                    let slot = self.enums.entry(format!("{library}.{name}")).or_default();
                    for (key, value) in entries {
                        match slot.iter_mut().find(|(n, _)| *n == key) {
                            Some(s) => s.1 = value,
                            None => slot.push((key, value)),
                        }
                    }
                }
            }
            files += 1;
        }
        Ok(files)
    }

    /// Adds `name`, or replaces the native already registered under it (the mod entry point).
    pub(crate) fn register(
        &mut self,
        name: &str,
        f: impl Fn(&mut NativeCtx, &[Value], &mut Heap) -> Result<Vec<Value>, VmError> + Send + Sync + 'static,
    ) {
        self.natives.insert(name.to_string(), Arc::new(f));
    }

    pub(crate) fn remove(&mut self, name: &str) -> bool {
        self.natives.remove(name).is_some()
    }

    pub(crate) fn register_enum(&mut self, path: &str, values: &[(&str, f32)]) {
        let entry = self.enums.entry(path.to_string()).or_default();
        for (name, v) in values {
            match entry.iter_mut().find(|(n, _)| n == name) {
                Some(slot) => slot.1 = EnumValue::Num(*v),
                None => entry.push((name.to_string(), EnumValue::Num(*v))),
            }
        }
    }

    pub(crate) fn contains(&self, name: &str) -> bool {
        self.natives.contains_key(name)
    }

    /// Makes every registered name callable and every enum readable in a runner's heap.
    pub(crate) fn install(&self, heap: &mut Heap) -> Result<(), VmError> {
        for name in self.natives.keys() {
            heap.register_native(name)?;
        }
        for (path, values) in &self.enums {
            let numbers: Vec<(&str, f32)> =
                values.iter().filter_map(|(n, v)| if let EnumValue::Num(x) = v { Some((n.as_str(), *x)) } else { None }).collect();
            let table = heap.register_enum(path, &numbers)?;
            for (n, v) in values {
                if let EnumValue::Text(s) = v {
                    heap.set_field(table, n, Value::str(s))?;
                }
            }
        }
        Ok(())
    }
}

/// The `Host` one runner calls: the registry, the state queries read, the challenge timers, the outbox and r0's
/// reader.
pub(crate) struct GraphHost<'a> {
    pub(crate) natives: NativeRegistry,
    pub(crate) state: GraphHostState,
    pub(crate) timers: Timers,
    outbox: Vec<GraphCommand>,
    next_handle: u32,
    reader: Option<TableReader<'a>>,
    log: Vec<String>,
}

impl<'a> GraphHost<'a> {
    pub(crate) fn new(natives: NativeRegistry, reader: Option<TableReader<'a>>) -> GraphHost<'a> {
        GraphHost {
            natives,
            state: GraphHostState::default(),
            timers: Timers::default(),
            outbox: Vec::new(),
            next_handle: 0,
            reader,
            log: Vec::new(),
        }
    }

    pub(crate) fn install(&self, heap: &mut Heap) -> Result<(), VmError> {
        self.natives.install(heap)
    }

    /// The engine requests since the last drain, in the order the scripts made them.
    pub(crate) fn drain(&mut self) -> Vec<GraphCommand> {
        std::mem::take(&mut self.outbox)
    }

    pub(crate) fn reader(&self) -> Option<&TableReader<'a>> {
        self.reader.as_ref()
    }

    pub(crate) fn drain_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }

    /// One 60 Hz challenge timer tick; the game posts `TIMER_EXPIRED` with `TimerID` for each id returned.
    pub(crate) fn tick(&mut self) -> Vec<TimerId> {
        self.timers.tick()
    }
}

impl Host for GraphHost<'_> {
    fn call(&mut self, name: &str, args: &[Value], heap: &mut Heap) -> Result<Vec<Value>, VmError> {
        let Some(f) = self.natives.natives.get(name).cloned() else {
            return Err(VmError::UnknownNative(name.into()));
        };
        let mut ctx = NativeCtx {
            name,
            state: &self.state,
            timers: &mut self.timers,
            outbox: &mut self.outbox,
            next_handle: &mut self.next_handle,
        };
        f(&mut ctx, args, heap)
    }

    fn log(&mut self, line: &str) {
        self.log.push(line.to_string());
    }

    fn index(&mut self, ud: Userdata, key: &Value, heap: &mut Heap) -> Result<Value, VmError> {
        match &mut self.reader {
            Some(r) => r.read_index(ud, key, heap),
            None => Err(VmError::Runtime(format!("no challenge table reads {:?} userdata", ud.kind))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::challenge_graphs::GraphLibrary;
    use skate_core::challenges::graph_vm::chunk::{Const, HEADER};
    use skate_core::challenges::graph_vm::runner::{Graph, GraphDef, HandlerDef, Runner, StateDef, INITIAL, STATE_ENTER};
    use skate_core::challenges::graph_vm::value::UserdataKind;
    use std::path::PathBuf;

    const GETGLOBAL: u32 = 5;
    const GETTABLE: u32 = 6;
    const LOADK: u32 = 1;
    const CALL: u32 = 28;
    const RETURN: u32 = 30;
    const SETGLOBAL: u32 = 7;
    const CLOSURE: u32 = 36;
    const K: u32 = 256;

    fn abc(op: u32, a: u32, b: u32, c: u32) -> u32 {
        op | a << 6 | c << 14 | b << 23
    }
    fn abx(op: u32, a: u32, bx: u32) -> u32 {
        op | a << 6 | bx << 14
    }

    fn emit(params: u8, stack: u8, vararg: u8, code: &[u32], k: &[Const], kids: &[Vec<u8>], out: &mut Vec<u8>) {
        let u = |out: &mut Vec<u8>, v: u32| out.extend_from_slice(&v.to_le_bytes());
        u(out, 0);
        u(out, 0);
        u(out, 0);
        out.extend_from_slice(&[0, params, vararg, stack]);
        u(out, code.len() as u32);
        for &c in code {
            u(out, c);
        }
        u(out, k.len() as u32);
        for c in k {
            match c {
                Const::Nil => out.push(0),
                Const::Bool(b) => out.extend_from_slice(&[1, *b as u8]),
                Const::Num(x) => {
                    out.push(3);
                    out.extend_from_slice(&x.to_le_bytes());
                }
                Const::Str(t) => {
                    out.push(4);
                    u(out, t.len() as u32 + 1);
                    out.extend_from_slice(t.as_bytes());
                    out.push(0);
                }
            }
        }
        u(out, kids.len() as u32);
        for kid in kids {
            out.extend_from_slice(kid);
        }
        u(out, 0);
        u(out, 0);
        u(out, 0);
    }

    /// A retail-shaped chunk (main = `h_1 = function(challenge, message, vars) ... end`).
    fn handler_chunk(code: &[u32], k: &[Const]) -> Vec<u8> {
        let mut body = Vec::new();
        emit(3, 10, 0, code, k, &[], &mut body);
        let mut out = HEADER.to_vec();
        let main = [abx(CLOSURE, 0, 0), abx(SETGLOBAL, 0, 0), abc(RETURN, 0, 1, 0)];
        emit(0, 2, 2, &main, &[Const::Str("h_1".into())], &[body], &mut out);
        out
    }

    /// One state `initial` whose stateenter runs `code`.
    fn synthetic(code: &[u32], k: &[Const]) -> Graph {
        let bytes = handler_chunk(code, k);
        let def = GraphDef {
            name: "synthetic".into(),
            parent: None,
            states: vec![StateDef {
                name: INITIAL.into(),
                handlers: vec![HandlerDef {
                    message: "stateenter".into(),
                    message_id: STATE_ENTER,
                    name: "stateenter".into(),
                    offset: 0,
                    size: bytes.len(),
                }],
            }],
        };
        Graph::load(&[(&def, &bytes)]).unwrap()
    }

    fn s(x: &str) -> Const {
        Const::Str(x.into())
    }

    /// `Foo.Bar(1); Foo.Baz("x")`
    fn two_calls() -> Graph {
        let code = [
            abx(GETGLOBAL, 5, 0),
            abc(GETTABLE, 5, 5, K + 1),
            abx(LOADK, 6, 2),
            abc(CALL, 5, 2, 1),
            abx(GETGLOBAL, 5, 0),
            abc(GETTABLE, 5, 5, K + 3),
            abx(LOADK, 6, 4),
            abc(CALL, 5, 2, 1),
            abc(RETURN, 0, 1, 0),
        ];
        synthetic(&code, &[s("Foo"), s("Bar"), Const::Num(1.0), s("Baz"), s("x")])
    }

    fn cmd(native: &str, args: Vec<Arg>, handle: Option<u32>) -> GraphCommand {
        GraphCommand { native: native.into(), args, handle }
    }

    fn test_registry() -> NativeRegistry {
        let mut r = NativeRegistry::default();
        r.register("Foo.Bar", request);
        r.register("Foo.Baz", request);
        r
    }

    #[test]
    fn outbox_keeps_call_order() {
        let graph = two_calls();
        let mut runner = Runner::new().unwrap();
        let mut host = GraphHost::new(test_registry(), None);
        host.install(&mut runner.heap).unwrap();
        assert!(runner.start(&graph, &mut host, INITIAL).is_empty());
        assert_eq!(
            host.drain(),
            vec![
                cmd("Foo.Bar", vec![Arg::Num(1.0)], None),
                cmd("Foo.Baz", vec![Arg::Str("x".into())], None),
            ]
        );
        assert!(host.drain().is_empty());
    }

    #[test]
    fn unknown_natives_are_errors() {
        let missing = synthetic(&[abx(GETGLOBAL, 5, 0), abc(CALL, 5, 1, 1), abc(RETURN, 0, 1, 0)], &[s("Missing")]);
        let mut runner = Runner::new().unwrap();
        let mut host = GraphHost::new(test_registry(), None);
        host.install(&mut runner.heap).unwrap();
        assert_eq!(runner.start(&missing, &mut host, INITIAL), vec![VmError::UnknownNative("Missing".into())]);

        // Installed in the heap, then removed from the registry (a mod disabled): the host answers UnknownNative.
        let mut runner = Runner::new().unwrap();
        host.install(&mut runner.heap).unwrap();
        assert!(host.natives.remove("Foo.Baz"));
        let errors = runner.start(&two_calls(), &mut host, INITIAL);
        assert_eq!(errors, vec![VmError::UnknownNative("Foo.Baz".into())]);
        assert_eq!(host.drain(), vec![cmd("Foo.Bar", vec![Arg::Num(1.0)], None)]);
    }

    #[test]
    fn a_mod_native_replaces_the_registered_one() {
        let mut natives = test_registry();
        natives.register("Foo.Bar", |ctx: &mut NativeCtx, args: &[Value], _: &mut Heap| {
            let doubled: Vec<Value> = args.iter().map(|v| Value::Num(v.to_number().unwrap_or(0.0) * 2.0)).collect();
            Ok(vec![ctx.create(&doubled)])
        });
        natives.register("Foo.Qux", request);
        assert!(natives.contains("Foo.Qux"));
        let mut runner = Runner::new().unwrap();
        let mut host = GraphHost::new(natives, None);
        host.install(&mut runner.heap).unwrap();
        assert!(runner.start(&two_calls(), &mut host, INITIAL).is_empty());
        assert_eq!(
            host.drain(),
            vec![
                cmd("Foo.Bar", vec![Arg::Num(2.0)], Some(1)),
                cmd("Foo.Baz", vec![Arg::Str("x".into())], None),
            ]
        );
    }

    #[test]
    fn commands_round_trip_through_json() {
        let c = cmd(
            "Teleport.ToWorldFileLocation",
            vec![Arg::Num(1.0), Arg::Userdata { kind: UserdataKind::Light as u8, handle: 3 }, Arg::Nil],
            Some(4),
        );
        let text = serde_json::to_string(&c).unwrap();
        assert_eq!(serde_json::from_str::<GraphCommand>(&text).unwrap(), c);
    }

    #[test]
    fn enums_load_layer_and_install() {
        let base = std::env::temp_dir().join(format!("skate-enums-{}", std::process::id()));
        let (a, b) = (base.join("a"), base.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(a.join("enums.json"), r#"{"format":"skate3rust.challenge-graph-enums","version":1,"libraries":{"Effects":{"eChallengeEffect":{"OOB":0,"FadeIn":1}},"Broadcasters":{"Ports":{"Sim":"SimPort"}}}}"#).unwrap();
        std::fs::write(b.join("enums.json"), r#"{"format":"skate3rust.challenge-graph-enums","version":1,"libraries":{"Effects":{"eChallengeEffect":{"Mod":7}}}}"#).unwrap();
        let mut registry = NativeRegistry::retail();
        assert_eq!(registry.load_enums(&[a.clone(), base.join("missing"), b.clone()]), Ok(2));
        let mut heap = Heap::new();
        registry.install(&mut heap).unwrap();
        let Value::Table(ports) = heap.global("Broadcasters") else { panic!("no Broadcasters") };
        let Value::Table(ports) = heap.get_field(ports, "Ports").unwrap() else { panic!("no Ports") };
        assert_eq!(heap.get_field(ports, "Sim").unwrap(), Value::str("SimPort"));
        std::fs::write(b.join("enums.json"), r#"{"format":"other","version":1,"libraries":{}}"#).unwrap();
        assert!(NativeRegistry::retail().load_enums(&[b.clone()]).unwrap_err().contains("format other"));
        std::fs::remove_dir_all(&base).ok();
        let Value::Table(effects) = heap.global("Effects") else { panic!("no Effects") };
        let Value::Table(e) = heap.get_field(effects, "eChallengeEffect").unwrap() else { panic!("no enum") };
        assert_eq!(heap.get_field(e, "FadeIn").unwrap(), Value::Num(1.0));
        assert_eq!(heap.get_field(e, "Mod").unwrap(), Value::Num(7.0));
        assert!(matches!(heap.get_field(effects, "StartEffect").unwrap(), Value::Native(_)));
    }

    // Retail graphs from the private install. r0 is a plain table with synthetic values: the install has no
    // challenge table yet (data.json / vaults.bin), so field values here are stand-ins, not disc values.

    fn retail_graph(name: &str) -> Option<Graph> {
        let root = std::env::var_os("SKATE3_ASSET_ROOT")?;
        let dir = GraphLibrary::retail_folder(&PathBuf::from(root));
        if !dir.join("index.json").is_file() {
            return None;
        }
        Some(GraphLibrary::load(&[dir]).unwrap().graph(name).unwrap())
    }

    struct Run {
        graph: Graph,
        runner: Runner,
        host: GraphHost<'static>,
        r0: Arg,
    }

    impl Run {
        fn new(graph: Graph, r0: &[(&str, Value)], vars: &[(&str, Value)]) -> Run {
            let mut runner = Runner::new().unwrap();
            let mut registry = NativeRegistry::retail();
            let root = PathBuf::from(std::env::var_os("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT"));
            assert_eq!(registry.load_enums(&[GraphLibrary::retail_folder(&root)]), Ok(1), "the install's enums.json");
            let host = GraphHost::new(registry, None);
            host.install(&mut runner.heap).unwrap();
            let (Value::Table(c), Value::Table(v)) = (runner.challenge.clone(), runner.vars.clone()) else {
                panic!("table r0 / vars")
            };
            for (k, val) in r0 {
                runner.heap.set_field(c, k, val.clone()).unwrap();
            }
            for (k, val) in vars {
                runner.heap.set_field(v, k, val.clone()).unwrap();
            }
            Run { graph, runner, host, r0: Arg::Table(c.0) }
        }

        fn start(&mut self) {
            let errors = self.runner.start(&self.graph, &mut self.host, INITIAL);
            assert!(errors.is_empty(), "{errors:?}");
        }

        fn post(&mut self, id: u32, fields: &[(&str, Value)]) {
            let errors = self.runner.post(&self.graph, &mut self.host, id, fields);
            assert!(errors.is_empty(), "{errors:?}");
        }

        fn state(&self) -> &str {
            self.runner.current.as_deref().unwrap_or("")
        }

        /// Ticks until a timer expires, posts timerexpired for it, and returns the tick count.
        fn run_timer(&mut self, max: u32) -> u32 {
            for n in 1..=max {
                let expired = self.host.tick();
                if !expired.is_empty() {
                    for id in expired {
                        self.post(TIMER_EXPIRED, &[("TimerID", Value::Num(id.0 as f32))]);
                    }
                    return n;
                }
            }
            panic!("no timer expired in {max} ticks");
        }
    }

    #[test]
    #[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
    fn retail_dummy_runs_to_complete() {
        let Some(graph) = retail_graph("dummy") else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
        let mut run = Run::new(graph, &[("CentralMessageHALIDChallengeComplete", Value::str("ID_TEST_DONE"))], &[]);
        run.start();
        assert_eq!(run.state(), "challenge_running");
        assert_eq!(run.host.drain(), vec![cmd("Effects.StartEffect", vec![Arg::Num(1.0), Arg::Num(0.25)], None)]);
        // 2 s = 120 ticks, expiring on update 121 (timers.rs rule).
        assert_eq!(run.run_timer(1000), 121);
        assert_eq!(run.state(), "challenge_running");
        assert_eq!(run.host.drain(), vec![cmd("HUD2.ShowCentralMessage", vec![Arg::Str("ID_TEST_DONE".into())], None)]);
        assert_eq!(run.run_timer(1000), 61);
        assert_eq!(run.state(), "complete");
        let r0 = run.r0.clone();
        assert_eq!(run.host.drain(), vec![cmd("Challenge.CompleteChallenge", vec![r0, Arg::Num(1.0)], None)]);
        assert!(run.host.tick().is_empty());
    }

    #[test]
    #[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
    fn retail_testing_dmo_reset_saves_and_restores() {
        let Some(graph) = retail_graph("testing_dmo_reset") else {
            test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing")
        };
        let r0 = [("ChallengeBoundary", Value::str("boundary")), ("CentralMessageHALIDChallengeComplete", Value::str("ID_TEST_DONE"))];
        let vars = [("kActivityID", Value::Num(7.0))];

        // Assets still loading at enter: the save waits for this activity's challengeassetloadcomplete.
        let mut run = Run::new(graph.clone(), &r0, &vars);
        run.start();
        assert_eq!(run.state(), "challenge_running");
        assert!(run.host.drain().is_empty());
        run.post(ASSET_LOAD_COMPLETE, &[("ActivityKey", Value::Num(8.0))]);
        assert!(run.host.drain().is_empty());
        run.post(ASSET_LOAD_COMPLETE, &[("ActivityKey", Value::Num(7.0))]);
        let boundary = Arg::Str("boundary".into());
        assert_eq!(
            run.host.drain(),
            vec![cmd("DMO.DeserializeAndSaveState", vec![boundary.clone(), Arg::Num(-2.0)], Some(1))]
        );
        run.post(ASSET_LOAD_COMPLETE, &[("ActivityKey", Value::Num(7.0))]);
        assert!(run.host.drain().is_empty(), "a second load message saves again");
        assert_eq!(run.run_timer(1000), 301);
        assert_eq!(run.host.drain(), vec![cmd("HUD2.ShowCentralMessage", vec![Arg::Str("ID_TEST_DONE".into())], None)]);
        assert_eq!(run.run_timer(1000), 61);
        assert_eq!(run.state(), "complete");
        let r0_arg = run.r0.clone();
        assert_eq!(
            run.host.drain(),
            vec![
                cmd("DMO.RestoreFromSavedState", vec![Arg::Num(-2.0), Arg::Num(1.0)], None),
                cmd("DMO.ReleaseSerializeBuffer", vec![Arg::Num(1.0)], None),
                cmd("Challenge.CompleteChallenge", vec![r0_arg, Arg::Num(1.0)], None),
            ]
        );

        // Assets already loaded at enter: the save happens at once.
        let mut run = Run::new(graph, &r0, &vars);
        run.host.state.asset_load_complete = true;
        run.start();
        assert_eq!(run.host.drain(), vec![cmd("DMO.DeserializeAndSaveState", vec![boundary, Arg::Num(-2.0)], Some(1))]);
    }

    #[test]
    #[ignore = "needs the private install (SKATE3_ASSET_ROOT)"]
    fn retail_teleport_prompt_confirm_and_teleport() {
        let Some(graph) = retail_graph("teleport") else { test_skip!("SKATE3_ASSET_ROOT challenge_graphs missing") };
        const TRIGGER: u64 = 0x2C70_1706_0000_0001;
        let player = 3.0;
        let build = |exits: usize| {
            let mut run = Run::new(graph.clone(), &[], &[("kActivityID", Value::Num(7.0))]);
            run.host.state.local_player_id = player;
            let h = &mut run.runner.heap;
            let locations = h.new_table(0, 0);
            let titles = h.new_table(0, 0);
            h.set_field(locations, "Count", Value::Num(exits as f32)).unwrap();
            for i in 1..=exits {
                h.set(locations, &Value::Num(i as f32), Value::Userdata(Userdata::light(100 + i as u64))).unwrap();
                h.set(titles, &Value::Num(i as f32), Value::str(&format!("ID_EXIT_{i}"))).unwrap();
            }
            let trigger = h.new_userdata(UserdataKind::UInt64, TRIGGER);
            let Value::Table(c) = run.runner.challenge.clone() else { unreachable!() };
            for (k, v) in [
                ("TeleportExitLocation", Value::Table(locations)),
                ("TeleportExitTitles", Value::Table(titles)),
                ("TeleporterTrigger", trigger),
                ("Location", Value::str("loc")),
                ("SignUpIndicator", Value::str("sign")),
                ("Title", Value::str("ID_TELE_TITLE")),
            ] {
                run.runner.heap.set_field(c, k, v).unwrap();
            }
            (run, Arg::Table(locations.0), Arg::Table(titles.0))
        };
        let trigger_arg = Arg::Userdata { kind: UserdataKind::UInt64 as u8, handle: TRIGGER };
        let reset = cmd("Trigger.ResetTriggerVolumeState", vec![trigger_arg.clone()], None);
        let show = |on: bool| cmd("HUD2.ShowTeleportHUD", vec![Arg::Num(2.0), Arg::Bool(on)], None);
        let volume = |run: &mut Run, other_volume: bool| {
            run.runner.heap.new_userdata(UserdataKind::UInt64, if other_volume { TRIGGER + 1 } else { TRIGGER })
        };

        let (mut run, _, _) = build(1);
        run.start();
        assert_eq!(run.state(), "wait_for_teleport_volume");
        let r0 = run.r0.clone();
        assert_eq!(
            run.host.drain(),
            vec![
                cmd("VisualIndicators.CreateGroup", vec![Arg::Bool(false)], Some(1)),
                cmd("VisualIndicators.AddLocationIndicator", vec![Arg::Num(1.0), Arg::Str("loc".into()), Arg::Str("sign".into())], None),
                cmd("HUD2.SetupTeleportHUD", vec![r0], Some(2)),
                reset.clone(),
            ]
        );
        run.post(ASSET_LOAD_COMPLETE, &[]);
        assert!(run.host.drain().is_empty());

        // Only the local player in this teleporter's volume shows the prompt.
        let v = volume(&mut run, false);
        run.post(TRIGGER_ENTER, &[("PlayerID", Value::Num(4.0)), ("VolumeID", v)]);
        let v = volume(&mut run, true);
        run.post(TRIGGER_ENTER, &[("PlayerID", Value::Num(player)), ("VolumeID", v)]);
        assert!(run.host.drain().is_empty());
        let v = volume(&mut run, false);
        run.post(TRIGGER_ENTER, &[("PlayerID", Value::Num(player)), ("VolumeID", v)]);
        assert_eq!(run.host.drain(), vec![show(true)]);
        let v = volume(&mut run, false);
        run.post(TRIGGER_EXIT, &[("PlayerID", Value::Num(player)), ("VolumeID", v)]);
        assert_eq!(run.host.drain(), vec![show(false)]);

        // Sign-up for another activity is ignored; this one hides the prompt and asks to confirm (one exit: yes / no).
        run.post(TELEPORTER_SIGNUP, &[("ActivityKey", Value::Num(8.0))]);
        assert_eq!(run.state(), "wait_for_teleport_volume");
        run.post(TELEPORTER_SIGNUP, &[("ActivityKey", Value::Num(7.0))]);
        assert_eq!(run.state(), "wait_for_confirmation");
        let yes_no = cmd(
            "Popup.ShowYesNoPopup",
            vec![Arg::Str("ID_TELE_TITLE".into()), Arg::Str("ID_PAUSEMENU_CONFIRM".into())],
            None,
        );
        assert_eq!(run.host.drain(), vec![show(false), yes_no.clone()]);

        // No: back to waiting, the volume re-armed.
        run.post(HUD_NO, &[]);
        assert_eq!(run.state(), "wait_for_teleport_volume");
        assert_eq!(run.host.drain(), vec![reset.clone()]);

        // Yes: the first exit, then waiting again with the volume re-armed.
        run.post(TELEPORTER_SIGNUP, &[("ActivityKey", Value::Num(7.0))]);
        assert_eq!(run.host.drain(), vec![show(false), yes_no]);
        run.post(HUD_YES, &[]);
        assert_eq!(run.state(), "wait_for_teleport_volume");
        let exit = |i: u64| Arg::Userdata { kind: UserdataKind::Light as u8, handle: 100 + i };
        assert_eq!(
            run.host.drain(),
            vec![cmd("Teleport.ToWorldFileLocation", vec![Arg::Num(player), exit(1)], None), reset.clone()]
        );

        // Two exits: the list popup, and the chosen option (0-based) picks the exit.
        let (mut run, _, titles) = build(2);
        run.start();
        run.host.drain();
        run.post(TELEPORTER_SIGNUP, &[("ActivityKey", Value::Num(7.0))]);
        assert_eq!(
            run.host.drain(),
            vec![
                show(false),
                cmd(
                    "FrontEnd.ShowGenericAttributePopup",
                    vec![Arg::Str("ID_TELE_TITLE".into()), Arg::Str("ID_TELEPORT_STADIUM_RAMPS_DESC".into()), titles],
                    None,
                ),
            ]
        );
        run.post(HUD_POPUP_OPTION, &[("OptionIndex", Value::Num(1.0))]);
        assert_eq!(run.state(), "wait_for_teleport_volume");
        assert_eq!(
            run.host.drain(),
            vec![cmd("Teleport.ToWorldFileLocation", vec![Arg::Num(player), exit(2)], None), reset]
        );
        assert!(run.host.drain_log().is_empty());
    }
}
