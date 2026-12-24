//! The interpreter: Lua 5.1's lvm.c for the 26 opcodes the retail chunks use, on f32 numbers.
use super::chunk::{Chunk, Const, Op, Proto};
use super::value::{fb2int, FuncRef, Heap, Userdata, UserdataKind, Value};
use super::{lib, rt, VmError};
use std::cmp::Ordering;
use std::sync::Arc;

/// The engine side of the scripts: every native the scripts call by global name (`AbandonChallenge`) or field of a
/// global table (`HUD2.ShowMessage`) reaches `call` with that full name. A mod can register more names on the heap.
pub trait Host {
    fn call(&mut self, name: &str, args: &[Value], heap: &mut Heap) -> Result<Vec<Value>, VmError>;
    fn log(&mut self, _line: &str) {}
    /// A read of a DataProvider, RefSpec or Array userdata (`ud[key]`, b1115 sections 2 to 4); new userdata come
    /// from `heap.new_userdata`. `value::field_name` and `value::array_key` give retail's key rules.
    fn index(&mut self, ud: Userdata, _key: &Value, _heap: &mut Heap) -> Result<Value, VmError> {
        rt(format!("no host reads {:?} userdata", ud.kind))
    }
}

/// The loaded chunks a heap's function values point into.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Program {
    pub chunks: Vec<Chunk>,
}

impl Program {
    pub fn proto(&self, f: FuncRef) -> Result<&Proto, VmError> {
        self.chunks
            .get(f.chunk as usize)
            .and_then(|c| c.protos.get(f.proto as usize))
            .ok_or_else(|| VmError::Runtime(format!("no function {}:{}", f.chunk, f.proto)))
    }
}

const MAX_DEPTH: u32 = 200;
const FIELDS_PER_FLUSH: usize = 50;

pub struct Interp<'a> {
    pub program: &'a Program,
    pub heap: &'a mut Heap,
    pub host: &'a mut dyn Host,
    /// Instructions left; reaching zero stops the call with `VmError::Budget`.
    pub budget: u64,
    /// The last `ChangeState` name the scripts asked for.
    pub change_state: Option<Arc<str>>,
    depth: u32,
}

fn konst(c: &Const) -> Value {
    match c {
        Const::Nil => Value::Nil,
        Const::Bool(b) => Value::Bool(*b),
        Const::Num(n) => Value::Num(*n),
        Const::Str(s) => Value::Str(s.clone()),
    }
}

fn arith_operand(v: &Value) -> Result<f32, VmError> {
    v.to_number().ok_or_else(|| VmError::Runtime(format!("attempt to perform arithmetic on a {} value", v.type_name())))
}

/// lvm.c luaV_lessthan / lessequal without metamethods: numbers, or two strings (l_strcmp; byte order here).
pub fn compare(a: &Value, b: &Value, or_equal: bool) -> Result<bool, VmError> {
    match (a, b) {
        (Value::Num(x), Value::Num(y)) => Ok(if or_equal { x <= y } else { x < y }),
        (Value::Str(x), Value::Str(y)) => {
            let o = x.chars().cmp(y.chars());
            Ok(if or_equal { o != Ordering::Greater } else { o == Ordering::Less })
        }
        _ if a.type_name() == b.type_name() => rt(format!("attempt to compare two {} values", a.type_name())),
        _ => rt(format!("attempt to compare {} with {}", a.type_name(), b.type_name())),
    }
}

/// The name an error should give a called register: the GETGLOBAL / GETTABLE chain that last wrote it.
fn reg_name(p: &Proto, before: usize, reg: u32) -> Option<String> {
    for pc in (0..before).rev() {
        let i = p.code[pc];
        let writes = match i.op {
            Op::LoadNil => i.a <= reg && reg <= i.b,
            Op::Jmp | Op::Eq | Op::Lt | Op::Le | Op::Test | Op::SetTable | Op::SetGlobal | Op::Return
            | Op::SetList => false,
            Op::Call => reg >= i.a,
            Op::ForLoop | Op::ForPrep => reg >= i.a && reg <= i.a + 3,
            _ => i.a == reg,
        };
        if !writes {
            continue;
        }
        return match i.op {
            Op::GetGlobal => match &p.consts[i.bx as usize] {
                Const::Str(s) => Some(s.to_string()),
                _ => None,
            },
            Op::GetTable if i.c >= 256 => match &p.consts[(i.c - 256) as usize] {
                Const::Str(s) => Some(format!("{}.{}", reg_name(p, pc, i.b).unwrap_or_else(|| "?".into()), s)),
                _ => None,
            },
            Op::Move => reg_name(p, pc, i.b),
            _ => None,
        };
    }
    None
}

impl<'a> Interp<'a> {
    pub fn new(program: &'a Program, heap: &'a mut Heap, host: &'a mut dyn Host, budget: u64) -> Interp<'a> {
        Interp { program, heap, host, budget, change_state: None, depth: 0 }
    }

    pub fn call(&mut self, f: &Value, args: Vec<Value>) -> Result<Vec<Value>, VmError> {
        match f {
            Value::Func(r) => {
                if self.depth >= MAX_DEPTH {
                    return rt("stack overflow");
                }
                self.depth += 1;
                let out = self.execute(*r, args);
                self.depth -= 1;
                out
            }
            Value::Native(id) => {
                let name = self.heap.native_name(*id).to_string();
                match lib::call(self, &name, &args) {
                    Some(r) => r,
                    None => self.host.call(&name, &args, self.heap),
                }
            }
            v => rt(format!("attempt to call a {} value", v.type_name())),
        }
    }

    pub fn log(&mut self, line: &str) {
        self.host.log(line);
    }

    fn index(&mut self, base: &Value, key: &Value) -> Result<Value, VmError> {
        match base {
            Value::Table(t) => self.heap.get(*t, key),
            Value::Str(_) => match self.heap.global("string") {
                Value::Table(t) => self.heap.get(t, key),
                _ => Ok(Value::Nil),
            },
            Value::Userdata(u) => match u.kind {
                UserdataKind::UInt64 => Ok(Value::Nil),
                UserdataKind::Light => rt("attempt to index a userdata value (light userdata)"),
                _ => self.host.index(*u, key, self.heap),
            },
            v => rt(format!("attempt to index a {} value", v.type_name())),
        }
    }

    /// Writes to a table; the userdata kinds with a metatable have the `__newindex` stub 8274CA90, so the write is
    /// dropped (b1115 sections 2 and 4). Light userdata have no metatable: Lua's index error.
    fn set_index(&mut self, base: &Value, key: &Value, val: Value) -> Result<(), VmError> {
        match base {
            Value::Table(t) => self.heap.set(*t, key, val),
            Value::Userdata(u) if u.kind != UserdataKind::Light => Ok(()),
            v => rt(format!("attempt to index a {} value", v.type_name())),
        }
    }

    fn execute(&mut self, fref: FuncRef, args: Vec<Value>) -> Result<Vec<Value>, VmError> {
        let program = self.program;
        let p = program.proto(fref)?;
        let mut regs = vec![Value::Nil; (p.max_stack as usize).max(p.num_params as usize)];
        for (slot, a) in regs.iter_mut().zip(args.into_iter().take(p.num_params as usize)) {
            *slot = a;
        }
        let mut top = 0usize;
        let mut pc = 0usize;
        macro_rules! rk {
            ($x:expr) => {
                if $x >= 256 {
                    konst(&p.consts[($x - 256) as usize])
                } else {
                    regs[$x as usize].clone()
                }
            };
        }
        loop {
            if self.budget == 0 {
                return Err(VmError::Budget);
            }
            self.budget -= 1;
            let i = *p.code.get(pc).ok_or_else(|| VmError::Runtime("pc ran off the code".into()))?;
            pc += 1;
            let a = i.a as usize;
            match i.op {
                Op::Move => regs[a] = regs[i.b as usize].clone(),
                Op::LoadK => regs[a] = konst(&p.consts[i.bx as usize]),
                Op::LoadBool => {
                    regs[a] = Value::Bool(i.b != 0);
                    if i.c != 0 {
                        pc += 1;
                    }
                }
                Op::LoadNil => {
                    for r in &mut regs[a..=i.b as usize] {
                        *r = Value::Nil;
                    }
                }
                Op::GetGlobal => {
                    let k = konst(&p.consts[i.bx as usize]);
                    regs[a] = self.heap.get(self.heap.globals, &k)?;
                }
                Op::SetGlobal => {
                    let k = konst(&p.consts[i.bx as usize]);
                    let g = self.heap.globals;
                    self.heap.set(g, &k, regs[a].clone())?;
                }
                Op::GetTable => {
                    let key = rk!(i.c);
                    regs[a] = self.index(&regs[i.b as usize], &key)?;
                }
                Op::SetTable => {
                    let (key, val) = (rk!(i.b), rk!(i.c));
                    let base = regs[a].clone();
                    self.set_index(&base, &key, val)?;
                }
                Op::NewTable => regs[a] = Value::Table(self.heap.new_table(fb2int(i.b), fb2int(i.c))),
                Op::Add | Op::Sub | Op::Mul | Op::Div => {
                    let (x, y) = (rk!(i.b), rk!(i.c));
                    let x = arith_operand(&x)?;
                    let y = arith_operand(&y)?;
                    regs[a] = Value::Num(match i.op {
                        Op::Add => x + y,
                        Op::Sub => x - y,
                        Op::Mul => x * y,
                        _ => x / y,
                    });
                }
                Op::Not => regs[a] = Value::Bool(!regs[i.b as usize].truthy()),
                Op::Concat => {
                    let mut s = String::new();
                    for r in &regs[i.b as usize..=i.c as usize] {
                        match r.to_str() {
                            Some(t) => s.push_str(&t),
                            None => return rt(format!("attempt to concatenate a {} value", r.type_name())),
                        }
                    }
                    regs[a] = Value::Str(s.into());
                }
                Op::Jmp => pc = (pc as i64 + i.sbx as i64) as usize,
                Op::Eq | Op::Lt | Op::Le | Op::Test => {
                    let hit = match i.op {
                        Op::Eq => rk!(i.b).lua_eq(&rk!(i.c)) == (i.a != 0),
                        Op::Lt => compare(&rk!(i.b), &rk!(i.c), false)? == (i.a != 0),
                        Op::Le => compare(&rk!(i.b), &rk!(i.c), true)? == (i.a != 0),
                        _ => (!regs[a].truthy()) != (i.c != 0),
                    };
                    if hit {
                        pc = (pc as i64 + p.code[pc].sbx as i64) as usize;
                    }
                    pc += 1;
                }
                Op::Call => {
                    let nargs = if i.b != 0 { i.b as usize - 1 } else { top.saturating_sub(a + 1) };
                    let f = regs[a].clone();
                    let args = regs[a + 1..a + 1 + nargs].to_vec();
                    let out = match (&f, self.call(&f, args)) {
                        (Value::Nil, Err(_)) => {
                            let name = reg_name(p, pc - 1, i.a).unwrap_or_else(|| "?".into());
                            return Err(VmError::UnknownNative(name));
                        }
                        (_, r) => r?,
                    };
                    if i.c == 0 {
                        top = a + out.len();
                        if regs.len() < top {
                            regs.resize(top, Value::Nil);
                        }
                        for (k, v) in out.into_iter().enumerate() {
                            regs[a + k] = v;
                        }
                    } else {
                        let want = i.c as usize - 1;
                        let mut out = out.into_iter();
                        for k in 0..want {
                            regs[a + k] = out.next().unwrap_or(Value::Nil);
                        }
                    }
                }
                Op::Return => {
                    let n = if i.b != 0 { i.b as usize - 1 } else { top.saturating_sub(a) };
                    return Ok(regs[a..a + n].to_vec());
                }
                Op::ForPrep => {
                    let init = regs[a].to_number().ok_or_else(|| VmError::Runtime("'for' initial value must be a number".into()))?;
                    let limit = regs[a + 1].to_number().ok_or_else(|| VmError::Runtime("'for' limit must be a number".into()))?;
                    let step = regs[a + 2].to_number().ok_or_else(|| VmError::Runtime("'for' step must be a number".into()))?;
                    regs[a] = Value::Num(init - step);
                    regs[a + 1] = Value::Num(limit);
                    regs[a + 2] = Value::Num(step);
                    pc = (pc as i64 + i.sbx as i64) as usize;
                }
                Op::ForLoop => {
                    let num = |v: &Value| if let Value::Num(n) = v { *n } else { f32::NAN };
                    let step = num(&regs[a + 2]);
                    let idx = num(&regs[a]) + step;
                    let limit = num(&regs[a + 1]);
                    if if step > 0.0 { idx <= limit } else { limit <= idx } {
                        pc = (pc as i64 + i.sbx as i64) as usize;
                        regs[a] = Value::Num(idx);
                        regs[a + 3] = Value::Num(idx);
                    }
                }
                Op::SetList => {
                    let n = if i.b != 0 { i.b as usize } else { top.saturating_sub(a + 1) };
                    let c = if i.c != 0 {
                        i.c as usize
                    } else {
                        pc += 1;
                        p.code[pc - 1].raw as usize
                    };
                    let Value::Table(t) = regs[a] else { return rt("SETLIST on a non-table") };
                    let base = (c.max(1) - 1) * FIELDS_PER_FLUSH;
                    let last = base + n;
                    let table = self.heap.table_mut(t)?;
                    if last > table.array.len() {
                        let cap = table.node_cap;
                        table.resize(last, cap);
                    }
                    for j in 1..=n {
                        table.set_int((base + j) as i64, regs[a + j].clone());
                    }
                }
                Op::Closure => {
                    regs[a] = Value::Func(FuncRef { chunk: fref.chunk, proto: p.children[i.bx as usize] });
                }
            }
        }
    }
}
