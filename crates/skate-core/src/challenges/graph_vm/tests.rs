use super::chunk::{self, Const, HEADER};
use super::interp::{Host, Interp, Program};
use super::lib;
use super::runner::{GraphDef, HandlerDef, Runner, StateDef, STATE_ENTER, STATE_EXIT};
use super::snapshot;
use super::value::{array_key, field_name, ArrayKey, Heap, Table, Userdata, UserdataKind, Value};
use super::VmError;

const MOVE: u32 = 0;
const LOADK: u32 = 1;
const LOADBOOL: u32 = 2;
const LOADNIL: u32 = 3;
const GETGLOBAL: u32 = 5;
const GETTABLE: u32 = 6;
const SETGLOBAL: u32 = 7;
const SETTABLE: u32 = 9;
const NEWTABLE: u32 = 10;
const ADD: u32 = 12;
const SUB: u32 = 13;
const MUL: u32 = 14;
const DIV: u32 = 15;
const MOD: u32 = 16;
const NOT: u32 = 19;
const CONCAT: u32 = 21;
const JMP: u32 = 22;
const EQ: u32 = 23;
const LT: u32 = 24;
const LE: u32 = 25;
const TEST: u32 = 26;
const CALL: u32 = 28;
const RETURN: u32 = 30;
const FORLOOP: u32 = 31;
const FORPREP: u32 = 32;
const SETLIST: u32 = 34;
const CLOSURE: u32 = 36;
const K: u32 = 256;

fn abc(op: u32, a: u32, b: u32, c: u32) -> u32 {
    op | a << 6 | c << 14 | b << 23
}
fn abx(op: u32, a: u32, bx: u32) -> u32 {
    op | a << 6 | bx << 14
}
fn asbx(op: u32, a: u32, sbx: i32) -> u32 {
    abx(op, a, (sbx + 131071) as u32)
}

#[derive(Clone)]
struct P {
    params: u8,
    stack: u8,
    nups: u8,
    vararg: u8,
    code: Vec<u32>,
    k: Vec<Const>,
    kids: Vec<P>,
}

fn p(params: u8, stack: u8, code: Vec<u32>, k: Vec<Const>) -> P {
    P { params, stack, nups: 0, vararg: 0, code, k, kids: Vec::new() }
}

fn n(x: f32) -> Const {
    Const::Num(x)
}
fn s(x: &str) -> Const {
    Const::Str(x.into())
}

fn emit(f: &P, out: &mut Vec<u8>) {
    let u = |out: &mut Vec<u8>, v: u32| out.extend_from_slice(&v.to_le_bytes());
    u(out, 0);
    u(out, 0);
    u(out, 0);
    out.extend_from_slice(&[f.nups, f.params, f.vararg, f.stack]);
    u(out, f.code.len() as u32);
    for &c in &f.code {
        u(out, c);
    }
    u(out, f.k.len() as u32);
    for c in &f.k {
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
    u(out, f.kids.len() as u32);
    for kid in &f.kids {
        emit(kid, out);
    }
    u(out, 0);
    u(out, 0);
    u(out, 0);
}

/// A retail-shaped handler chunk: main = `h_1 = function(...) end`.
fn handler_chunk(h: P) -> Vec<u8> {
    let main = P {
        params: 0,
        stack: 2,
        nups: 0,
        vararg: 2,
        code: vec![abx(CLOSURE, 0, 0), abx(SETGLOBAL, 0, 0), abc(RETURN, 0, 1, 0)],
        k: vec![s("h_1")],
        kids: vec![h],
    };
    let mut out = HEADER.to_vec();
    emit(&main, &mut out);
    out
}

#[derive(Default)]
struct TH {
    log: Vec<String>,
}

impl Host for TH {
    fn call(&mut self, name: &str, args: &[Value], _heap: &mut Heap) -> Result<Vec<Value>, VmError> {
        match name {
            "Echo" => Ok(args.to_vec()),
            "Two" => Ok(vec![Value::Num(1.0), Value::Num(2.0)]),
            "Cmp" => {
                let f = |v: &Value| v.to_number().unwrap_or(0.0).floor();
                Ok(vec![Value::Bool(f(&args[0]) < f(&args[1]))])
            }
            _ => Err(VmError::UnknownNative(name.into())),
        }
    }
    fn log(&mut self, line: &str) {
        self.log.push(line.into());
    }
}

fn setup_heap() -> Heap {
    let mut heap = Heap::new();
    lib::install(&mut heap).unwrap();
    for name in ["Echo", "Two", "Cmp", "HUD2.Show"] {
        heap.register_native(name).unwrap();
    }
    heap
}

fn load_program(h: P) -> (Program, Value) {
    let c = chunk::load(&handler_chunk(h)).unwrap();
    let (proto, name) = c.handler().unwrap();
    assert_eq!(&*name, "h_1");
    (Program { chunks: vec![c] }, Value::Func(super::value::FuncRef { chunk: 0, proto }))
}

fn run(h: P, args: Vec<Value>) -> Result<Vec<Value>, VmError> {
    let (prog, f) = load_program(h);
    let mut heap = setup_heap();
    let mut host = TH::default();
    let mut it = Interp::new(&prog, &mut heap, &mut host, 100_000);
    it.call(&f, args)
}

#[test]
fn table_foreach_visits_pairs_and_stops_at_a_result() {
    let prog = Program::default();
    let mut heap = setup_heap();
    let t = heap.new_table(2, 1);
    heap.table_mut(t).unwrap().set_int(1, num(10.0));
    heap.table_mut(t).unwrap().set_int(2, num(20.0));
    heap.set_field(t, "x", st("y")).unwrap();
    let foreach = Value::Native(heap.native_id("table.foreach").unwrap());
    let print = Value::Native(heap.native_id("print").unwrap());
    let echo = Value::Native(heap.native_id("Echo").unwrap());
    let mut host = TH::default();
    let mut it = Interp::new(&prog, &mut heap, &mut host, 100_000);
    assert_eq!(it.call(&foreach, vec![Value::Table(t), print]).unwrap(), Vec::<Value>::new());
    assert_eq!(it.call(&foreach, vec![Value::Table(t), echo]).unwrap(), vec![num(1.0)], "stops at the first non-nil");
    drop(it);
    assert_eq!(host.log, ["1\t10", "2\t20", "x\ty"]);
}

fn num(x: f32) -> Value {
    Value::Num(x)
}
fn st(x: &str) -> Value {
    Value::str(x)
}

#[test]
fn arithmetic_is_f32_with_string_coercion_and_concat_formats_14g() {
    let h = p(
        0,
        6,
        vec![
            abx(LOADK, 0, 0),
            abc(ADD, 0, 0, K + 1),
            abx(LOADK, 1, 2),
            abc(ADD, 1, 1, K + 1),
            abx(LOADK, 2, 3),
            abc(ADD, 2, 2, K + 4),
            abx(LOADK, 3, 5),
            abc(MOVE, 4, 2, 0),
            abc(CONCAT, 5, 3, 4),
            abc(RETURN, 0, 7, 0),
        ],
        vec![n(16777216.0), n(1.0), s("10"), n(0.1), n(0.2), s("v")],
    );
    let r = run(h, vec![]).unwrap();
    assert_eq!(r[0], num(16777216.0));
    assert_eq!(r[1], num(11.0));
    assert_eq!(r[2], num(0.1f32 + 0.2f32));
    assert_eq!(r[5], st("v0.30000001192093"));
}

#[test]
fn sub_mul_div() {
    let h = p(
        0,
        4,
        vec![
            abx(LOADK, 0, 0),
            abc(SUB, 1, 0, K + 1),
            abc(MUL, 2, 1, K + 2),
            abc(DIV, 3, 2, K + 3),
            abc(RETURN, 1, 4, 0),
        ],
        vec![n(7.0), n(2.0), n(3.0), n(4.0)],
    );
    assert_eq!(run(h, vec![]).unwrap(), vec![num(5.0), num(15.0), num(3.75)]);
    let bad = p(1, 2, vec![abc(ADD, 1, 0, K), abc(RETURN, 1, 2, 0)], vec![n(1.0)]);
    let e = run(bad, vec![Value::Nil]).unwrap_err();
    assert_eq!(e, VmError::Runtime("attempt to perform arithmetic on a nil value".into()));
}

#[test]
fn numbers_print_as_lua_51_14g_of_the_widened_float() {
    use super::value::number_to_string as f;
    assert_eq!(f(3.0), "3");
    assert_eq!(f(-0.5), "-0.5");
    assert_eq!(f(1e15), "9.999999869911e+14");
    assert_eq!(f(1e-5), "9.9999997473788e-06");
    assert_eq!(f(0.1), "0.10000000149012");
    assert_eq!(f(100.0), "100");
    assert_eq!(f(f32::INFINITY), "inf");
    assert_eq!(f(-f32::INFINITY), "-inf");
}

fn compare_fn() -> P {
    p(
        2,
        5,
        vec![
            abc(EQ, 1, 0, 1),
            asbx(JMP, 0, 1),
            abc(LOADBOOL, 2, 0, 1),
            abc(LOADBOOL, 2, 1, 0),
            abc(LT, 1, 0, 1),
            asbx(JMP, 0, 1),
            abc(LOADBOOL, 3, 0, 1),
            abc(LOADBOOL, 3, 1, 0),
            abc(LE, 1, 0, 1),
            asbx(JMP, 0, 1),
            abc(LOADBOOL, 4, 0, 1),
            abc(LOADBOOL, 4, 1, 0),
            abc(RETURN, 2, 4, 0),
        ],
        vec![],
    )
}

#[test]
fn eq_lt_le_on_numbers_and_strings() {
    let b = Value::Bool;
    assert_eq!(run(compare_fn(), vec![num(1.0), num(2.0)]).unwrap(), vec![b(false), b(true), b(true)]);
    assert_eq!(run(compare_fn(), vec![num(2.0), num(2.0)]).unwrap(), vec![b(true), b(false), b(true)]);
    assert_eq!(run(compare_fn(), vec![st("b"), st("a")]).unwrap(), vec![b(false), b(false), b(false)]);
    assert_eq!(run(compare_fn(), vec![st("a"), st("ab")]).unwrap(), vec![b(false), b(true), b(true)]);
    let e = run(compare_fn(), vec![num(1.0), st("1")]).unwrap_err();
    assert_eq!(e, VmError::Runtime("attempt to compare number with string".into()));
}

#[test]
fn eq_on_tables_is_identity() {
    let (prog, f) = load_program(compare_fn());
    let mut heap = setup_heap();
    let (t1, t2) = (heap.new_table(0, 0), heap.new_table(0, 0));
    let mut host = TH::default();
    let mut it = Interp::new(&prog, &mut heap, &mut host, 1000);
    let same = it.call(&f, vec![Value::Table(t1), Value::Table(t1)]).unwrap_err();
    assert_eq!(same, VmError::Runtime("attempt to compare two table values".into()));
    let eq = p(
        2,
        3,
        vec![abc(EQ, 1, 0, 1), asbx(JMP, 0, 1), abc(LOADBOOL, 2, 0, 1), abc(LOADBOOL, 2, 1, 0), abc(RETURN, 2, 2, 0)],
        vec![],
    );
    let (prog, f) = load_program(eq);
    let mut it = Interp::new(&prog, &mut heap, &mut host, 1000);
    assert_eq!(it.call(&f, vec![Value::Table(t1), Value::Table(t1)]).unwrap(), vec![Value::Bool(true)]);
    assert_eq!(it.call(&f, vec![Value::Table(t1), Value::Table(t2)]).unwrap(), vec![Value::Bool(false)]);
}

#[test]
fn test_not_loadnil() {
    let h = p(
        1,
        4,
        vec![
            abc(NOT, 1, 0, 0),
            abc(TEST, 0, 0, 0),
            asbx(JMP, 0, 2),
            abx(LOADK, 2, 0),
            asbx(JMP, 0, 1),
            abx(LOADK, 2, 1),
            abc(LOADNIL, 3, 3, 0),
            abc(RETURN, 1, 4, 0),
        ],
        vec![s("yes"), s("no")],
    );
    assert_eq!(run(h.clone(), vec![num(0.0)]).unwrap(), vec![Value::Bool(false), st("yes"), Value::Nil]);
    assert_eq!(run(h.clone(), vec![Value::Bool(false)]).unwrap(), vec![Value::Bool(true), st("no"), Value::Nil]);
    assert_eq!(run(h, vec![]).unwrap(), vec![Value::Bool(true), st("no"), Value::Nil]);
}

#[test]
fn numeric_for_loops() {
    let h = p(
        3,
        8,
        vec![
            abx(LOADK, 3, 0),
            abc(MOVE, 4, 0, 0),
            abc(MOVE, 5, 1, 0),
            abc(MOVE, 6, 2, 0),
            asbx(FORPREP, 4, 1),
            abc(ADD, 3, 3, 7),
            asbx(FORLOOP, 4, -2),
            abc(RETURN, 3, 2, 0),
        ],
        vec![n(0.0)],
    );
    let go = |a, b, c| run(h.clone(), vec![num(a), num(b), num(c)]).unwrap();
    assert_eq!(go(1.0, 10.0, 1.0), vec![num(55.0)]);
    assert_eq!(go(10.0, 1.0, -2.0), vec![num(30.0)]);
    assert_eq!(go(1.0, 0.0, 1.0), vec![num(0.0)]);
    let e = run(h, vec![st("x"), num(1.0), num(1.0)]).unwrap_err();
    assert_eq!(e, VmError::Runtime("'for' initial value must be a number".into()));
}

#[test]
fn globals_and_tables() {
    let h = p(
        0,
        3,
        vec![
            abc(NEWTABLE, 0, 0, 0),
            abc(SETTABLE, 0, K, K + 1),
            abx(SETGLOBAL, 0, 2),
            abx(GETGLOBAL, 1, 2),
            abc(GETTABLE, 2, 1, K),
            abc(RETURN, 2, 2, 0),
        ],
        vec![s("a"), n(5.0), s("G")],
    );
    assert_eq!(run(h, vec![]).unwrap(), vec![num(5.0)]);
    let nil_key = p(0, 1, vec![abc(NEWTABLE, 0, 0, 0), abc(SETTABLE, 0, K, K), abc(RETURN, 0, 1, 0)], vec![Const::Nil]);
    assert_eq!(run(nil_key, vec![]).unwrap_err(), VmError::Runtime("table index is nil".into()));
}

#[test]
fn calls_with_multiple_results_and_open_arguments() {
    let two = p(0, 2, vec![abx(GETGLOBAL, 0, 0), abc(CALL, 0, 1, 0), abc(RETURN, 0, 0, 0)], vec![s("Two")]);
    assert_eq!(run(two, vec![]).unwrap(), vec![num(1.0), num(2.0)]);
    let one = p(
        0,
        3,
        vec![abx(GETGLOBAL, 0, 0), abx(LOADK, 1, 1), abx(LOADK, 2, 2), abc(CALL, 0, 3, 2), abc(RETURN, 0, 2, 0)],
        vec![s("Echo"), s("x"), n(3.0)],
    );
    assert_eq!(run(one, vec![]).unwrap(), vec![st("x")]);
    let open = p(
        0,
        3,
        vec![
            abx(GETGLOBAL, 0, 0),
            abx(GETGLOBAL, 1, 1),
            abc(CALL, 1, 1, 0),
            abc(CALL, 0, 0, 0),
            abc(RETURN, 0, 0, 0),
        ],
        vec![s("Echo"), s("Two")],
    );
    assert_eq!(run(open, vec![]).unwrap(), vec![num(1.0), num(2.0)]);
}

#[test]
fn unknown_natives_are_named() {
    let field = p(
        0,
        1,
        vec![abx(GETGLOBAL, 0, 0), abc(GETTABLE, 0, 0, K + 1), abc(CALL, 0, 1, 1), abc(RETURN, 0, 1, 0)],
        vec![s("HUD2"), s("Nope")],
    );
    assert_eq!(run(field, vec![]).unwrap_err(), VmError::UnknownNative("HUD2.Nope".into()));
    let global = p(0, 1, vec![abx(GETGLOBAL, 0, 0), abc(CALL, 0, 1, 1), abc(RETURN, 0, 1, 0)], vec![s("Missing")]);
    assert_eq!(run(global, vec![]).unwrap_err(), VmError::UnknownNative("Missing".into()));
    let registered = p(
        0,
        1,
        vec![abx(GETGLOBAL, 0, 0), abc(GETTABLE, 0, 0, K + 1), abc(CALL, 0, 1, 1), abc(RETURN, 0, 1, 0)],
        vec![s("HUD2"), s("Show")],
    );
    assert_eq!(run(registered, vec![]).unwrap_err(), VmError::UnknownNative("HUD2.Show".into()));
}

#[test]
fn nested_closures() {
    let grandchild = p(1, 2, vec![abc(ADD, 1, 0, K), abc(RETURN, 1, 2, 0)], vec![n(1.0)]);
    let mut child = p(
        1,
        3,
        vec![
            abx(CLOSURE, 1, 0),
            abc(MOVE, 2, 0, 0),
            abc(CALL, 1, 2, 2),
            abc(MUL, 1, 1, K),
            abc(RETURN, 1, 2, 0),
        ],
        vec![n(2.0)],
    );
    child.kids.push(grandchild);
    let mut h = p(
        0,
        2,
        vec![abx(CLOSURE, 0, 0), abx(LOADK, 1, 0), abc(CALL, 0, 2, 2), abc(RETURN, 0, 2, 0)],
        vec![n(21.0)],
    );
    h.kids.push(child);
    assert_eq!(run(h, vec![]).unwrap(), vec![num(44.0)]);
}

#[test]
fn setlist_fills_the_array_part() {
    for (c, extra) in [(1u32, None), (0u32, Some(1u32))] {
        let mut code = vec![
            abc(NEWTABLE, 0, 3, 0),
            abx(LOADK, 1, 0),
            abx(LOADK, 2, 1),
            abx(LOADK, 3, 2),
            abc(SETLIST, 0, 3, c),
        ];
        code.extend(extra);
        code.extend([
            abx(GETGLOBAL, 1, 3),
            abc(GETTABLE, 1, 1, K + 4),
            abc(MOVE, 2, 0, 0),
            abc(CALL, 1, 2, 2),
            abc(GETTABLE, 2, 0, K + 5),
            abc(RETURN, 1, 3, 0),
        ]);
        let h = p(0, 4, code, vec![n(10.0), n(20.0), n(30.0), s("table"), s("getn"), n(2.0)]);
        assert_eq!(run(h, vec![]).unwrap(), vec![num(3.0), num(20.0)]);
    }
}

#[test]
fn the_budget_stops_endless_loops() {
    let h = p(0, 1, vec![asbx(JMP, 0, -1), abc(RETURN, 0, 1, 0)], vec![]);
    assert_eq!(run(h, vec![]).unwrap_err(), VmError::Budget);
}

fn load_err(bytes: &[u8]) -> String {
    match chunk::load(bytes) {
        Err(VmError::Load(m)) => m,
        other => panic!("expected a load error, got {other:?}"),
    }
}

#[test]
fn loads_reject_what_the_vm_does_not_run() {
    let ok = handler_chunk(p(0, 1, vec![abc(RETURN, 0, 1, 0)], vec![]));
    assert_eq!(chunk::load(&ok).unwrap().len, ok.len());
    let mut double = ok.clone();
    double[10] = 8;
    assert!(load_err(&double).contains("header"));
    assert!(load_err(&ok[..ok.len() - 3]).contains("truncated"));
    let m = load_err(&handler_chunk(p(0, 2, vec![abc(MOD, 0, 0, 1), abc(RETURN, 0, 1, 0)], vec![])));
    assert!(m.contains("MOD"), "{m}");
    let mut up = p(0, 1, vec![abc(RETURN, 0, 1, 0)], vec![]);
    up.nups = 1;
    assert!(load_err(&handler_chunk(up)).contains("upvalues"));
    let mut va = p(0, 1, vec![abc(RETURN, 0, 1, 0)], vec![]);
    va.vararg = 2;
    assert!(load_err(&handler_chunk(va)).contains("vararg"));
    let m = load_err(&handler_chunk(p(1, 2, vec![abc(TEST, 0, 0, 0), abc(RETURN, 0, 1, 0)], vec![])));
    assert!(m.contains("JMP"), "{m}");
    let m = load_err(&handler_chunk(p(0, 1, vec![abx(LOADK, 0, 5), abc(RETURN, 0, 1, 0)], vec![])));
    assert!(m.contains("out of range"), "{m}");
}

#[test]
fn getn_follows_the_51_array_hash_split() {
    let mut t = Table::new(0, 0);
    for i in [1, 2, 4] {
        t.set_int(i, num(i as f32));
    }
    assert_eq!(t.border(), 4);
    let mut t = Table::new(0, 0);
    for i in 1..=3 {
        t.set_int(i, num(1.0));
    }
    assert_eq!(t.border(), 3);
    t.set_int(3, Value::Nil);
    assert_eq!(t.border(), 2);
    let mut t = Table::new(0, 0);
    t.set_int(5, num(5.0));
    assert_eq!(t.border(), 0);
    let mut t = Table::new(0, 4);
    for i in 1..=3 {
        t.set_int(i, num(1.0));
    }
    assert_eq!(t.border(), 3);
}

fn lib_call(heap: &mut Heap, name: &str, args: Vec<Value>) -> Result<Vec<Value>, VmError> {
    let prog = Program::default();
    let mut host = TH::default();
    let f = Value::Native(heap.native_id(name).unwrap());
    let mut it = Interp::new(&prog, heap, &mut host, 100_000);
    it.call(&f, args)
}

fn list(heap: &mut Heap, xs: &[Value]) -> Value {
    let t = heap.new_table(0, 0);
    for (i, x) in xs.iter().enumerate() {
        heap.table_mut(t).unwrap().set_int(i as i64 + 1, x.clone());
    }
    Value::Table(t)
}

fn read_list(heap: &Heap, t: &Value) -> Vec<Value> {
    let Value::Table(t) = t else { panic!() };
    let t = heap.table(*t).unwrap();
    (1..=t.border()).map(|i| t.get_int(i)).collect()
}

#[test]
fn sort_is_51_auxsort_with_its_unstable_tie_order() {
    let mut heap = setup_heap();
    let xs: Vec<Value> = [2.1, 1.1, 2.2, 1.2, 2.3].iter().map(|&x| num(x)).collect();
    let t = list(&mut heap, &xs);
    let cmp = heap.global("Cmp");
    lib_call(&mut heap, "table.sort", vec![t.clone(), cmp]).unwrap();
    let want: Vec<Value> = [1.2, 1.1, 2.1, 2.2, 2.3].iter().map(|&x| num(x)).collect();
    assert_eq!(read_list(&heap, &t), want);
    let t = list(&mut heap, &[num(3.0), num(1.0), num(2.0), num(5.0), num(4.0), num(0.0)]);
    lib_call(&mut heap, "table.sort", vec![t.clone()]).unwrap();
    assert_eq!(read_list(&heap, &t), [0.0, 1.0, 2.0, 3.0, 4.0, 5.0].iter().map(|&x| num(x)).collect::<Vec<_>>());
    let t = list(&mut heap, &[st("b"), st("c"), st("a")]);
    lib_call(&mut heap, "table.sort", vec![t.clone()]).unwrap();
    assert_eq!(read_list(&heap, &t), vec![st("a"), st("b"), st("c")]);
    let t = list(&mut heap, &[st("b"), num(1.0)]);
    assert!(lib_call(&mut heap, "table.sort", vec![t]).is_err());
}

#[test]
fn insert_remove_getn() {
    let mut heap = setup_heap();
    let t = list(&mut heap, &[num(1.0), num(2.0)]);
    lib_call(&mut heap, "table.insert", vec![t.clone(), num(3.0)]).unwrap();
    lib_call(&mut heap, "table.insert", vec![t.clone(), num(1.0), num(0.0)]).unwrap();
    assert_eq!(read_list(&heap, &t), vec![num(0.0), num(1.0), num(2.0), num(3.0)]);
    assert_eq!(lib_call(&mut heap, "table.remove", vec![t.clone(), num(2.0)]).unwrap(), vec![num(1.0)]);
    assert_eq!(lib_call(&mut heap, "table.remove", vec![t.clone()]).unwrap(), vec![num(3.0)]);
    assert_eq!(read_list(&heap, &t), vec![num(0.0), num(2.0)]);
    assert_eq!(lib_call(&mut heap, "table.getn", vec![t.clone()]).unwrap(), vec![num(2.0)]);
    assert_eq!(lib_call(&mut heap, "table.remove", vec![t.clone(), num(9.0)]).unwrap(), vec![]);
}

#[test]
fn string_and_math_functions() {
    let mut heap = setup_heap();
    let mut c = |name: &str, args: Vec<Value>| lib_call(&mut heap, name, args).unwrap();
    assert_eq!(c("string.sub", vec![st("hello"), num(2.0), num(4.0)]), vec![st("ell")]);
    assert_eq!(c("string.sub", vec![st("hello"), num(-3.0)]), vec![st("llo")]);
    assert_eq!(c("string.sub", vec![st("hello"), num(4.0), num(2.0)]), vec![st("")]);
    assert_eq!(c("string.len", vec![num(12.5)]), vec![num(4.0)]);
    assert_eq!(c("math.min", vec![num(3.0), num(-1.0), num(2.0)]), vec![num(-1.0)]);
    assert_eq!(c("math.max", vec![num(3.0), st("7"), num(2.0)]), vec![num(7.0)]);
    assert_eq!(c("math.abs", vec![num(-2.5)]), vec![num(2.5)]);
    assert_eq!(c("math.floor", vec![num(-2.5)]), vec![num(-3.0)]);
    assert_eq!(c("math.mod", vec![num(-7.0), num(3.0)]), vec![num(-1.0)]);
    assert_eq!(c("assert", vec![num(1.0), st("m")]), vec![num(1.0), st("m")]);
    let e = lib_call(&mut heap, "assert", vec![Value::Bool(false), st("boom")]).unwrap_err();
    assert_eq!(e, VmError::Runtime("boom".into()));
    let e = lib_call(&mut heap, "math.min", vec![]).unwrap_err();
    assert_eq!(e, VmError::Runtime("bad argument #1 to 'min' (number expected, got no value)".into()));
}

#[test]
fn string_format_conversions() {
    let f = |xs: Vec<Value>| lib::format(&xs);
    let r = f(vec![
        st("%d|%5.2f|%s|%-4d|%03d|%x|%5s|%.3s|%%|%g|%i|%f|%e|%+d|%X"),
        num(3.7),
        num(3.14259),
        st("ab"),
        num(7.0),
        num(5.0),
        num(255.0),
        st("hi"),
        st("abcdef"),
        num(0.5),
        num(-2.5),
        num(1.5),
        num(12345.678),
        num(4.0),
        num(255.0),
    ]);
    assert_eq!(r.unwrap(), "3| 3.14|ab|7   |005|ff|   hi|abc|%|0.5|-2|1.500000|1.234568e+04|+4|FF");
    assert_eq!(f(vec![st("P%d with %f"), num(2.0), num(0.1)]).unwrap(), "P2 with 0.100000");
    assert_eq!(f(vec![st("%s %s"), num(1.5), num(100.0)]).unwrap(), "1.5 100");
    assert_eq!(f(vec![st("%5.1f|%-6.2f|"), num(-2.26), num(2.0)]).unwrap(), " -2.3|2.00  |");
    assert_eq!(f(vec![st("%q"), st("a\"b\n")]).unwrap(), "\"a\\\"b\\\n\"");
    assert_eq!(f(vec![st("%y"), num(1.0)]).unwrap_err(), VmError::Runtime("invalid option '%y' to 'format'".into()));
    assert_eq!(
        f(vec![st("%d %d"), num(1.0)]).unwrap_err(),
        VmError::Runtime("bad argument #3 to 'format' (no value)".into())
    );
    let long: String = "x".repeat(120);
    assert_eq!(f(vec![st("%5s"), st(&long)]).unwrap(), long);
}

fn handler(params: u8, stack: u8, code: Vec<u32>, k: Vec<Const>) -> Vec<u8> {
    handler_chunk(p(params, stack, code, k))
}

fn print_then_change(text: &str, next: Option<&str>) -> Vec<u8> {
    let mut code = vec![abx(GETGLOBAL, 3, 0), abx(LOADK, 4, 1), abc(CALL, 3, 2, 1)];
    let mut k = vec![s("print"), s(text)];
    if let Some(next) = next {
        code.extend([abx(GETGLOBAL, 3, 2), abx(LOADK, 4, 3), abc(CALL, 3, 2, 1)]);
        k.extend([s("ChangeState"), s(next)]);
    }
    code.push(abc(RETURN, 0, 1, 0));
    handler(3, 6, code, k)
}

const MSG_X: u32 = 0x1234_5678;

struct Built {
    def: GraphDef,
    bytes: Vec<u8>,
}

type StateRows<'a> = Vec<(&'a str, Vec<(u32, Vec<u8>)>)>;

fn build(name: &str, parent: Option<&str>, states: StateRows) -> Built {
    let mut bytes = Vec::new();
    let mut defs = Vec::new();
    for (sname, hs) in states {
        let mut handlers = Vec::new();
        for (i, (id, chunk)) in hs.into_iter().enumerate() {
            handlers.push(HandlerDef {
                message: format!("{id:08x}"),
                message_id: id,
                name: format!("{sname}_{i}"),
                offset: bytes.len(),
                size: chunk.len(),
            });
            bytes.extend(chunk);
        }
        defs.push(StateDef { name: sname.into(), handlers });
    }
    Built { def: GraphDef { name: name.into(), parent: parent.map(Into::into), states: defs }, bytes }
}

fn test_graph() -> (Built, Built) {
    let run_x = handler(
        3,
        7,
        vec![
            abc(GETTABLE, 3, 1, K),
            abx(GETGLOBAL, 4, 1),
            abx(LOADK, 5, 2),
            abc(MOVE, 6, 3, 0),
            abc(CONCAT, 5, 5, 6),
            abc(CALL, 4, 2, 1),
            abx(GETGLOBAL, 4, 3),
            abx(LOADK, 5, 4),
            abc(CALL, 4, 2, 1),
            abc(RETURN, 0, 1, 0),
        ],
        vec![s("Score"), s("print"), s("run X "), s("ChangeState"), s("done")],
    );
    let run_enter = handler(
        3,
        6,
        vec![
            abx(GETGLOBAL, 3, 0),
            abx(LOADK, 4, 1),
            abc(CALL, 3, 2, 1),
            abc(SETTABLE, 2, K + 2, K + 3),
            abc(RETURN, 0, 1, 0),
        ],
        vec![s("print"), s("enter run"), s("entered"), Const::Bool(true)],
    );
    let child = build(
        "child",
        Some("parent"),
        vec![
            ("initial", vec![(STATE_ENTER, print_then_change("enter initial", Some("run")))]),
            (
                "run",
                vec![(STATE_ENTER, run_enter), (MSG_X, run_x), (STATE_EXIT, print_then_change("exit run", None))],
            ),
            ("done", vec![(STATE_ENTER, print_then_change("enter done", None))]),
            ("global", vec![(MSG_X, print_then_change("global X", None))]),
        ],
    );
    let parent = build(
        "parent",
        None,
        vec![
            ("done", vec![(STATE_ENTER, print_then_change("parent done", None))]),
            ("extra", vec![(STATE_ENTER, print_then_change("parent extra", None))]),
        ],
    );
    (child, parent)
}

#[test]
fn runner_defers_change_state_and_runs_global_after_the_state() {
    let (child, parent) = test_graph();
    let graph = super::runner::Graph::load(&[(&child.def, &child.bytes), (&parent.def, &parent.bytes)]).unwrap();
    assert!(graph.state_index("extra").is_some());
    let mut runner = Runner::new().unwrap();
    let mut host = TH::default();
    assert!(runner.start(&graph, &mut host, "initial").is_empty());
    assert_eq!(host.log, ["enter initial", "enter run"]);
    assert_eq!(runner.current.as_deref(), Some("run"));
    let Value::Table(vars) = runner.vars else { panic!() };
    assert_eq!(runner.heap.get_field(vars, "entered").unwrap(), Value::Bool(true));

    let snap = snapshot::save(&runner);
    let mut copy = snapshot::load(&snap).unwrap();
    assert_eq!(copy, runner);

    host.log.clear();
    assert!(runner.post(&graph, &mut host, MSG_X, &[("Score", num(5.0))]).is_empty());
    assert_eq!(host.log, ["run X 5", "global X", "exit run", "enter done"]);
    assert_eq!(runner.current.as_deref(), Some("done"));

    let mut host2 = TH::default();
    assert!(copy.post(&graph, &mut host2, MSG_X, &[("Score", num(5.0))]).is_empty());
    assert_eq!(host2.log, host.log);
    assert_eq!(snapshot::save(&copy), snapshot::save(&runner));

    host.log.clear();
    assert!(runner.post(&graph, &mut host, MSG_X, &[]).is_empty());
    assert_eq!(host.log, ["global X"]);
    let live = runner.heap.live_tables();
    for _ in 0..10 {
        runner.post(&graph, &mut host, MSG_X, &[("Score", num(1.0))]);
    }
    assert_eq!(runner.heap.live_tables(), live);
}

#[test]
fn a_failing_handler_is_reported_and_the_others_still_run() {
    let bad = handler(3, 4, vec![abc(ADD, 3, 0, K), abc(RETURN, 0, 1, 0)], vec![n(1.0)]);
    let g = build(
        "g",
        None,
        vec![("initial", vec![(MSG_X, bad)]), ("global", vec![(MSG_X, print_then_change("global X", Some("nowhere")))])],
    );
    let graph = super::runner::Graph::load(&[(&g.def, &g.bytes)]).unwrap();
    let mut runner = Runner::new().unwrap();
    let mut host = TH::default();
    runner.start(&graph, &mut host, "initial");
    let errors = runner.post(&graph, &mut host, MSG_X, &[]);
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(host.log.contains(&"global X".to_string()));
    assert_eq!(runner.current.as_deref(), Some("initial"));
}

#[test]
fn a_world_handler_gets_the_message_and_a_table_kept_between_handlers() {
    const MSG_Y: u32 = 0x9ABC_DEF0;
    // MSG_X: r2.k = r1.v (hom_dwtn_05 stateenter stores its spawn function and period this way)
    let store = handler(5, 7, vec![abc(GETTABLE, 5, 1, K), abc(SETTABLE, 2, K + 1, 5), abc(RETURN, 0, 1, 0)], vec![s("v"), s("k")]);
    // MSG_Y: print(r2.k) (its timerexpired reads them back)
    let read = handler(5, 7, vec![abx(GETGLOBAL, 5, 0), abc(GETTABLE, 6, 2, K + 1), abc(CALL, 5, 2, 1), abc(RETURN, 0, 1, 0)], vec![s("print"), s("k")]);
    let g = build("w", None, vec![("initial", vec![(MSG_X, store), (MSG_Y, read)])]);
    let graph = super::runner::Graph::load_world(&[(&g.def, &g.bytes)]).unwrap();
    let mut runner = Runner::new().unwrap();
    let mut host = TH::default();
    runner.start(&graph, &mut host, "initial");
    assert!(runner.post(&graph, &mut host, MSG_X, &[("v", Value::Str("kept".into()))]).is_empty());
    assert!(runner.post(&graph, &mut host, MSG_Y, &[]).is_empty());
    assert_eq!(host.log, vec!["kept".to_string()]);
}

type Stats = (usize, Vec<String>, std::collections::BTreeSet<String>);

fn scan_chunks(bytes: &[u8], from_index: bool, stats: &mut Stats) {
    let mut at = 0;
    while at + 12 <= bytes.len() {
        if !from_index && bytes[at..at + 12] != HEADER {
            at += 1;
            continue;
        }
        match chunk::load(&bytes[at..]) {
            Ok(c) => {
                if let Err(e) = c.handler() {
                    stats.1.push(format!("@{at}: {e}"));
                }
                stats.0 += 1;
                for p in &c.protos {
                    for k in &p.consts {
                        if let Const::Str(t) = k {
                            collect_specs(t, &mut stats.2);
                        }
                    }
                }
                at += c.len;
            }
            Err(e) => {
                stats.1.push(format!("@{at}: {e}"));
                if from_index {
                    return;
                }
                at += 1;
            }
        }
    }
}

fn collect_specs(t: &str, out: &mut std::collections::BTreeSet<String>) {
    let cs: Vec<char> = t.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        if cs[i] == '%' {
            let mut j = i + 1;
            while j < cs.len() && "-+ #0123456789.".contains(cs[j]) {
                j += 1;
            }
            if j < cs.len() && (cs[j].is_ascii_alphabetic() || cs[j] == '%') {
                out.insert(cs[i..=j].iter().collect());
            }
            i = j;
        }
        i += 1;
    }
}

/// Loads every exported handler chunk. SKATE3_CHALLENGE_GRAPHS = the export folder (`<graph>.chunks`), or
/// SKATE3_DB_DIR = an extracted db folder (`challenge_stategraph/*.bin`, chunks found by their header).
#[test]
#[ignore]
fn every_retail_chunk_loads() {
    let (dir, ext, from_index) = if let Ok(d) = std::env::var("SKATE3_CHALLENGE_GRAPHS") {
        (std::path::PathBuf::from(d), "chunks", true)
    } else if let Ok(d) = std::env::var("SKATE3_DB_DIR") {
        (std::path::PathBuf::from(d).join("challenge_stategraph"), "bin", false)
    } else {
        panic!("set SKATE3_CHALLENGE_GRAPHS or SKATE3_DB_DIR");
    };
    let mut stats: Stats = (0, Vec::new(), std::collections::BTreeSet::new());
    let mut files = 0;
    for e in std::fs::read_dir(&dir).unwrap() {
        let path = e.unwrap().path();
        if path.extension().and_then(|x| x.to_str()) != Some(ext) {
            continue;
        }
        files += 1;
        scan_chunks(&std::fs::read(&path).unwrap(), from_index, &mut stats);
    }
    println!("files {files}, chunks {}, errors {}", stats.0, stats.1.len());
    println!("format specs: {:?}", stats.2);
    assert!(stats.0 > 0);
    assert!(stats.1.is_empty(), "{:?}", &stats.1[..stats.1.len().min(20)]);
}

const CLASS_HEATS: u64 = 0xE933_655B_7553_D1DE;

/// A challenge data host: DataProvider 1, its RaceHeats array 10 (one RefSpec 21) and SignUpIndicator RefSpec 20.
struct UH;

impl Host for UH {
    fn call(&mut self, name: &str, _args: &[Value], _heap: &mut Heap) -> Result<Vec<Value>, VmError> {
        Err(VmError::UnknownNative(name.into()))
    }
    fn index(&mut self, ud: Userdata, key: &Value, heap: &mut Heap) -> Result<Value, VmError> {
        Ok(match (ud.kind, ud.handle) {
            (UserdataKind::DataProvider, 1) => match field_name(key).as_deref() {
                Some("Name") => st("race_x"),
                Some("TimeLimit") => num(90.0),
                Some("IsCoop") => Value::Bool(false),
                Some("RaceHeats") => heap.new_userdata(UserdataKind::Array, 10),
                Some("SignUpIndicator") => heap.new_userdata(UserdataKind::RefSpec, 20),
                Some("Location") => heap.new_userdata(UserdataKind::Light, 0xABC0),
                _ => Value::Nil,
            },
            (UserdataKind::Array, 10) => match array_key(key) {
                ArrayKey::Index(0) => heap.new_userdata(UserdataKind::RefSpec, 21),
                ArrayKey::Index(_) => Value::Nil,
                ArrayKey::Count => num(1.0),
                ArrayKey::Other => key.clone(),
            },
            (UserdataKind::RefSpec, h) => match field_name(key).as_deref() {
                Some("ClassKey") => heap.new_userdata(UserdataKind::UInt64, CLASS_HEATS),
                Some("CollectionKey") => heap.new_userdata(UserdataKind::UInt64, h),
                Some("KilledItTime") if h == 21 => num(42.5),
                _ => Value::Nil,
            },
            _ => return Err(VmError::Runtime(format!("unknown userdata {ud:?}"))),
        })
    }
}

fn run_ud(h: P, args: impl FnOnce(&mut Heap) -> Vec<Value>) -> Result<Vec<Value>, VmError> {
    let (prog, f) = load_program(h);
    let mut heap = setup_heap();
    let args = args(&mut heap);
    let mut host = UH;
    let mut it = Interp::new(&prog, &mut heap, &mut host, 100_000);
    it.call(&f, args)
}

fn ud_kind(v: &Value) -> (UserdataKind, u64) {
    match v {
        Value::Userdata(u) => (u.kind, u.handle),
        v => panic!("not a userdata: {v:?}"),
    }
}

#[test]
fn userdata_reads_go_to_the_host_and_writes_are_dropped() {
    let h = p(
        3,
        16,
        vec![
            abc(GETTABLE, 3, 0, K),
            abc(GETTABLE, 4, 0, K + 1),
            abc(GETTABLE, 5, 0, K + 2),
            abc(GETTABLE, 6, 0, K + 3),
            abc(GETTABLE, 7, 0, K + 4),
            abc(GETTABLE, 8, 7, K + 5),
            abc(GETTABLE, 9, 7, K + 6),
            abc(GETTABLE, 10, 9, K + 7),
            abc(SETTABLE, 0, K, K + 8),
            abc(SETTABLE, 7, K + 6, K + 8),
            abc(GETTABLE, 11, 0, K),
            abc(GETTABLE, 12, 7, K + 9),
            abc(GETTABLE, 13, 9, K + 10),
            abc(GETTABLE, 14, 13, K + 11),
            abc(GETTABLE, 15, 7, K + 12),
            abc(RETURN, 3, 14, 0),
        ],
        vec![
            s("Name"),
            s("TimeLimit"),
            s("IsCoop"),
            s("Missing"),
            s("RaceHeats"),
            s("Count"),
            n(1.0),
            s("KilledItTime"),
            n(5.0),
            s("foo"),
            s("ClassKey"),
            s("Anything"),
            n(2.0),
        ],
    );
    let r = run_ud(h, |heap| vec![heap.new_userdata(UserdataKind::DataProvider, 1)]).unwrap();
    assert_eq!(r.len(), 13);
    assert_eq!(r[..4], [st("race_x"), num(90.0), Value::Bool(false), Value::Nil]);
    assert_eq!(ud_kind(&r[4]), (UserdataKind::Array, 10));
    assert_eq!(r[5], num(1.0));
    assert_eq!(ud_kind(&r[6]), (UserdataKind::RefSpec, 21));
    assert_eq!(r[7], num(42.5));
    assert_eq!(r[8], st("race_x"));
    assert_eq!(r[9], st("foo"));
    assert_eq!(ud_kind(&r[10]), (UserdataKind::UInt64, CLASS_HEATS));
    assert_eq!(r[11], Value::Nil);
    assert_eq!(r[12], Value::Nil);
    assert!(r[4].truthy());
    assert_eq!(array_key(&st("3")), ArrayKey::Index(2));
    assert_eq!(array_key(&num(1.9)), ArrayKey::Index(0));
    assert_eq!(field_name(&num(3.0)).as_deref(), Some("3"));
    assert_eq!(field_name(&Value::Bool(true)), None);
}

fn eq_fn() -> P {
    p(
        2,
        3,
        vec![abc(EQ, 1, 0, 1), asbx(JMP, 0, 1), abc(LOADBOOL, 2, 0, 1), abc(LOADBOOL, 2, 1, 0), abc(RETURN, 2, 2, 0)],
        vec![],
    )
}

#[test]
fn userdata_equality_follows_51_equalval_and_the_retail_eq_metamethods() {
    let eq = |mk: &dyn Fn(&mut Heap) -> (Value, Value)| -> bool {
        let r = run_ud(eq_fn(), |heap| {
            let (a, b) = mk(heap);
            vec![a, b]
        });
        r.unwrap()[0] == Value::Bool(true)
    };
    use UserdataKind::*;
    assert!(eq(&|h| {
        let a = h.new_userdata(DataProvider, 1);
        (a.clone(), a)
    }));
    assert!(!eq(&|h| (h.new_userdata(DataProvider, 1), h.new_userdata(DataProvider, 1))));
    assert!(!eq(&|h| (h.new_userdata(RefSpec, 20), h.new_userdata(RefSpec, 20))));
    assert!(!eq(&|h| (h.new_userdata(Array, 10), h.new_userdata(Array, 10))));
    assert!(eq(&|h| (h.new_userdata(UInt64, 7), h.new_userdata(UInt64, 7))));
    assert!(!eq(&|h| (h.new_userdata(UInt64, 7), h.new_userdata(UInt64, 8))));
    assert!(!eq(&|h| (h.new_userdata(UInt64, 7), h.new_userdata(RefSpec, 7))));
    assert!(eq(&|h| (h.new_userdata(Light, 0xABC0), h.new_userdata(Light, 0xABC0))));
    assert!(!eq(&|h| (h.new_userdata(Light, 0xABC0), h.new_userdata(Light, 0xABC4))));
    assert!(!eq(&|h| (h.new_userdata(Light, 7), h.new_userdata(UInt64, 7))));
    assert!(!eq(&|h| (h.new_userdata(UInt64, 0), num(0.0))));

    let (prog, f) = load_program(eq_fn());
    let mut heap = setup_heap();
    let (a, b) = (heap.new_userdata(UInt64, 5), heap.new_userdata(UInt64, 5));
    let t = heap.new_table(0, 0);
    heap.set(t, &a, num(1.0)).unwrap();
    assert_eq!(heap.get(t, &a).unwrap(), num(1.0));
    assert_eq!(heap.get(t, &b).unwrap(), Value::Nil, "table keys are raw identity, not __eq");
    let mut host = UH;
    let mut it = Interp::new(&prog, &mut heap, &mut host, 1000);
    assert_eq!(it.call(&f, vec![a, b]).unwrap(), vec![Value::Bool(true)]);
}

#[test]
fn userdata_errors() {
    let dp = |h: &mut Heap| h.new_userdata(UserdataKind::DataProvider, 1);
    let rte = |m: &str| VmError::Runtime(m.into());
    let e = run_ud(compare_fn(), |h| vec![dp(h), dp(h)]).unwrap_err();
    assert_eq!(e, rte("attempt to compare two userdata values"));
    let add = p(1, 2, vec![abc(ADD, 1, 0, K), abc(RETURN, 1, 2, 0)], vec![n(1.0)]);
    assert_eq!(run_ud(add, |h| vec![dp(h)]).unwrap_err(), rte("attempt to perform arithmetic on a userdata value"));
    let cat = p(1, 3, vec![abx(LOADK, 1, 0), abc(MOVE, 2, 0, 0), abc(CONCAT, 1, 1, 2), abc(RETURN, 1, 2, 0)], vec![s("x")]);
    assert_eq!(run_ud(cat, |h| vec![dp(h)]).unwrap_err(), rte("attempt to concatenate a userdata value"));
    let call = p(1, 2, vec![abc(CALL, 0, 1, 1), abc(RETURN, 0, 1, 0)], vec![]);
    assert_eq!(run_ud(call, |h| vec![dp(h)]).unwrap_err(), rte("attempt to call a userdata value"));

    let get = p(1, 2, vec![abc(GETTABLE, 1, 0, K), abc(RETURN, 1, 2, 0)], vec![s("Name")]);
    let light = |h: &mut Heap| h.new_userdata(UserdataKind::Light, 0xABC0);
    assert_eq!(
        run_ud(get.clone(), |h| vec![light(h)]).unwrap_err(),
        rte("attempt to index a userdata value (light userdata)")
    );
    let set = p(1, 2, vec![abc(SETTABLE, 0, K, K), abc(RETURN, 0, 1, 0)], vec![s("Name")]);
    assert_eq!(run_ud(set.clone(), |h| vec![light(h)]).unwrap_err(), rte("attempt to index a userdata value"));
    assert_eq!(run_ud(set, |h| vec![h.new_userdata(UserdataKind::UInt64, 1)]).unwrap(), vec![]);
    let e = run(get, vec![Value::Userdata(Userdata { kind: UserdataKind::RefSpec, handle: 3, serial: 1 })]);
    assert_eq!(e.unwrap_err(), rte("no host reads RefSpec userdata"));

    let mut heap = setup_heap();
    let u = dp(&mut heap);
    let e = lib_call(&mut heap, "table.getn", vec![u.clone()]).unwrap_err();
    assert_eq!(e, rte("bad argument #1 to 'getn' (table expected, got userdata)"));
    let e = lib_call(&mut heap, "string.format", vec![st("%s"), u.clone()]).unwrap_err();
    assert_eq!(e, rte("bad argument #2 to 'format' (string expected, got userdata)"));
    assert_eq!(lib::to_display(&u), "userdata: DataProvider 0000000000000001 #1");
}

fn eq_into(r: u32, b: u32, c: u32) -> [u32; 4] {
    [abc(EQ, 1, b, c), asbx(JMP, 0, 1), abc(LOADBOOL, r, 0, 1), abc(LOADBOOL, r, 1, 0)]
}

#[test]
fn runner_r0_is_a_new_provider_per_message_and_snapshots_keep_userdata() {
    let enter = handler(
        3,
        6,
        vec![
            abc(SETTABLE, 0, K, K + 1),
            abc(GETTABLE, 3, 0, K),
            abc(SETTABLE, 2, K + 2, 3),
            abc(SETTABLE, 2, K + 3, 0),
            abc(GETTABLE, 3, 0, K + 4),
            abc(SETTABLE, 2, K + 5, 3),
            abc(RETURN, 0, 1, 0),
        ],
        vec![s("Name"), n(5.0), s("name"), s("saved"), s("SignUpIndicator"), s("sign")],
    );
    let mut code = vec![abc(GETTABLE, 3, 2, K)];
    code.extend(eq_into(4, 3, 0));
    code.push(abc(SETTABLE, 2, K + 1, 4));
    code.extend(eq_into(4, 0, 0));
    code.push(abc(SETTABLE, 2, K + 2, 4));
    code.push(abc(RETURN, 0, 1, 0));
    let on_x = handler(3, 6, code, vec![s("saved"), s("same_as_saved"), s("self_eq")]);
    let g = build("g", None, vec![("initial", vec![(STATE_ENTER, enter), (MSG_X, on_x)])]);
    let graph = super::runner::Graph::load(&[(&g.def, &g.bytes)]).unwrap();

    let mut runner = Runner::with_provider(1).unwrap();
    assert!(runner.start(&graph, &mut UH, "initial").is_empty());
    let Value::Table(vars) = runner.vars else { panic!() };
    assert_eq!(runner.heap.get_field(vars, "name").unwrap(), st("race_x"));
    let saved = runner.heap.get_field(vars, "saved").unwrap();
    assert_eq!(ud_kind(&saved), (UserdataKind::DataProvider, 1));
    assert_ne!(saved, runner.challenge);
    assert_eq!(ud_kind(&runner.heap.get_field(vars, "sign").unwrap()), (UserdataKind::RefSpec, 20));

    let snap = snapshot::save(&runner);
    let mut copy = snapshot::load(&snap).unwrap();
    assert_eq!(copy, runner);

    assert!(runner.post(&graph, &mut UH, MSG_X, &[]).is_empty());
    assert_eq!(runner.heap.get_field(vars, "same_as_saved").unwrap(), Value::Bool(false));
    assert_eq!(runner.heap.get_field(vars, "self_eq").unwrap(), Value::Bool(true));
    assert!(copy.post(&graph, &mut UH, MSG_X, &[]).is_empty());
    assert_eq!(snapshot::save(&copy), snapshot::save(&runner));
}
