//! Loader for retail's Lua 5.1 binary chunks (lundump.c layout): little-endian, int / size_t / Instruction 4 bytes,
//! lua_Number a 4-byte float. Anything the interpreter does not run is rejected here, so a chunk never runs half
//! supported.
use super::VmError;
use std::sync::Arc;

pub const HEADER: [u8; 12] = [0x1b, b'L', b'u', b'a', 0x51, 0, 1, 4, 4, 4, 4, 0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Move,
    LoadK,
    LoadBool,
    LoadNil,
    GetGlobal,
    GetTable,
    SetGlobal,
    SetTable,
    NewTable,
    Add,
    Sub,
    Mul,
    Div,
    Not,
    Concat,
    Jmp,
    Eq,
    Lt,
    Le,
    Test,
    Call,
    Return,
    ForLoop,
    ForPrep,
    SetList,
    Closure,
}

pub const OPCODE_NAMES: [&str; 38] = [
    "MOVE", "LOADK", "LOADBOOL", "LOADNIL", "GETUPVAL", "GETGLOBAL", "GETTABLE", "SETGLOBAL", "SETUPVAL", "SETTABLE",
    "NEWTABLE", "SELF", "ADD", "SUB", "MUL", "DIV", "MOD", "POW", "UNM", "NOT", "LEN", "CONCAT", "JMP", "EQ", "LT", "LE",
    "TEST", "TESTSET", "CALL", "TAILCALL", "RETURN", "FORLOOP", "FORPREP", "TFORLOOP", "SETLIST", "CLOSE", "CLOSURE",
    "VARARG",
];

fn op_of(code: u32) -> Option<Op> {
    Some(match code {
        0 => Op::Move,
        1 => Op::LoadK,
        2 => Op::LoadBool,
        3 => Op::LoadNil,
        5 => Op::GetGlobal,
        6 => Op::GetTable,
        7 => Op::SetGlobal,
        9 => Op::SetTable,
        10 => Op::NewTable,
        12 => Op::Add,
        13 => Op::Sub,
        14 => Op::Mul,
        15 => Op::Div,
        19 => Op::Not,
        21 => Op::Concat,
        22 => Op::Jmp,
        23 => Op::Eq,
        24 => Op::Lt,
        25 => Op::Le,
        26 => Op::Test,
        28 => Op::Call,
        30 => Op::Return,
        31 => Op::ForLoop,
        32 => Op::ForPrep,
        34 => Op::SetList,
        36 => Op::Closure,
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ins {
    pub op: Op,
    pub a: u32,
    pub b: u32,
    pub c: u32,
    pub bx: u32,
    pub sbx: i32,
    /// The raw word (SETLIST with C = 0 reads the next word as a number).
    pub raw: u32,
}

pub fn decode(raw: u32) -> Option<Ins> {
    let bx = raw >> 14;
    Some(Ins {
        op: op_of(raw & 0x3f)?,
        a: (raw >> 6) & 0xff,
        c: (raw >> 14) & 0x1ff,
        b: raw >> 23,
        bx,
        sbx: bx as i32 - 131071,
        raw,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub enum Const {
    Nil,
    Bool(bool),
    Num(f32),
    Str(Arc<str>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Proto {
    pub num_params: u8,
    pub max_stack: u8,
    pub code: Vec<Ins>,
    pub consts: Vec<Const>,
    /// Indices of the nested prototypes in the chunk's flat list.
    pub children: Vec<u32>,
}

/// One chunk's prototypes, flattened in load order: index 0 is the main function.
#[derive(Clone, Debug, PartialEq)]
pub struct Chunk {
    pub protos: Vec<Proto>,
    pub len: usize,
}

impl Chunk {
    /// The handler: the closure the main function assigns to its one `h_<hex>` global, and that global's name.
    pub fn handler(&self) -> Result<(u32, Arc<str>), VmError> {
        let (proto, name, others) = self.handler_and_globals()?;
        if !others.is_empty() {
            return Err(VmError::Load("main does more than define one h_ closure".into()));
        }
        Ok((proto, name))
    }

    /// [`Self::handler`], plus the other closures main assigns to globals (a world script's helpers, b1192: the
    /// hom_dwtn_05 stop chunk also defines `DetachVehicle` / `UnspawnVehicle`).
    pub fn handler_and_globals(&self) -> Result<(u32, Arc<str>, Vec<(Arc<str>, u32)>), VmError> {
        let main = &self.protos[0];
        let mut found = None;
        let mut others = Vec::new();
        for (pc, ins) in main.code.iter().enumerate() {
            match ins.op {
                Op::Closure | Op::Return => {}
                Op::SetGlobal => {
                    let name = match &main.consts[ins.bx as usize] {
                        Const::Str(s) => s.clone(),
                        _ => return Err(VmError::Load("main assigns a global with a non-string name".into())),
                    };
                    let proto = match main.code[..pc].iter().rev().find(|p| p.a == ins.a) {
                        Some(p) if p.op == Op::Closure => main.children[p.bx as usize],
                        _ => return Err(VmError::Load("main assigns a global that is not a closure".into())),
                    };
                    if !name.starts_with("h_") {
                        others.push((name, proto));
                    } else if found.is_none() {
                        found = Some((proto, name));
                    } else {
                        return Err(VmError::Load("main defines more than one h_ closure".into()));
                    }
                }
                _ => return Err(VmError::Load("main does more than define one h_ closure".into())),
            }
        }
        let (proto, name) = found.ok_or_else(|| VmError::Load("main defines no h_ closure".into()))?;
        Ok((proto, name, others))
    }
}

struct Reader<'a> {
    b: &'a [u8],
    p: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], VmError> {
        let end = self.p.checked_add(n).filter(|&e| e <= self.b.len());
        let end = end.ok_or_else(|| VmError::Load(format!("truncated chunk at byte {}", self.p)))?;
        let s = &self.b[self.p..end];
        self.p = end;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, VmError> {
        Ok(self.take(1)?[0])
    }
    fn u32(&mut self) -> Result<u32, VmError> {
        let s = self.take(4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn count(&mut self) -> Result<usize, VmError> {
        let n = self.u32()? as i32;
        if n < 0 {
            return Err(VmError::Load("negative count".into()));
        }
        Ok(n as usize)
    }
    fn string(&mut self) -> Result<Option<Arc<str>>, VmError> {
        let n = self.u32()? as usize;
        if n == 0 {
            return Ok(None);
        }
        let s = self.take(n)?;
        let body = &s[..n - 1];
        Ok(Some(body.iter().map(|&c| c as char).collect::<String>().into()))
    }
}

/// Loads one chunk from the start of `bytes`; `Chunk::len` is how many bytes it used.
pub fn load(bytes: &[u8]) -> Result<Chunk, VmError> {
    if bytes.len() < 12 || bytes[..12] != HEADER {
        return Err(VmError::Load("not a retail Lua 5.1 chunk header (LuaQ, LE, 4/4/4, float lua_Number)".into()));
    }
    let mut r = Reader { b: bytes, p: 12 };
    let mut protos = Vec::new();
    function(&mut r, &mut protos, true)?;
    Ok(Chunk { protos, len: r.p })
}

fn function(r: &mut Reader, protos: &mut Vec<Proto>, main: bool) -> Result<u32, VmError> {
    let index = protos.len() as u32;
    protos.push(Proto { num_params: 0, max_stack: 0, code: Vec::new(), consts: Vec::new(), children: Vec::new() });
    r.string()?;
    r.u32()?;
    r.u32()?;
    let nups = r.u8()?;
    let num_params = r.u8()?;
    let vararg = r.u8()?;
    let max_stack = r.u8()?;
    if nups != 0 {
        return Err(VmError::Load(format!("function {index} has {nups} upvalues")));
    }
    if vararg != 0 && !main {
        return Err(VmError::Load(format!("function {index} is vararg")));
    }
    let n = r.count()?;
    let mut raw = Vec::with_capacity(n);
    for _ in 0..n {
        raw.push(r.u32()?);
    }
    let mut consts = Vec::new();
    for _ in 0..r.count()? {
        consts.push(match r.u8()? {
            0 => Const::Nil,
            1 => Const::Bool(r.u8()? != 0),
            3 => Const::Num(f32::from_le_bytes(r.take(4)?.try_into().unwrap_or([0; 4]))),
            4 => Const::Str(r.string()?.unwrap_or_else(|| "".into())),
            t => return Err(VmError::Load(format!("constant type {t}"))),
        });
    }
    let mut children = Vec::new();
    for _ in 0..r.count()? {
        children.push(function(r, protos, false)?);
    }
    for _ in 0..r.count()? {
        r.u32()?;
    }
    for _ in 0..r.count()? {
        r.string()?;
        r.u32()?;
        r.u32()?;
    }
    for _ in 0..r.count()? {
        r.string()?;
    }
    let mut code = Vec::with_capacity(raw.len());
    let mut skip_next = false;
    for (pc, &w) in raw.iter().enumerate() {
        if skip_next {
            skip_next = false;
            code.push(Ins { op: Op::Jmp, a: 0, b: 0, c: 0, bx: w >> 14, sbx: 0, raw: w });
            continue;
        }
        let ins = decode(w).ok_or_else(|| {
            let name = OPCODE_NAMES.get((w & 0x3f) as usize).copied().unwrap_or("?");
            VmError::Load(format!("function {index} pc {pc}: opcode {name} ({}) is not supported", w & 0x3f))
        })?;
        if ins.op == Op::SetList && ins.c == 0 {
            skip_next = true;
        }
        code.push(ins);
    }
    let p = Proto { num_params, max_stack, code, consts, children };
    validate(&p, &raw, index)?;
    protos[index as usize] = p;
    Ok(index)
}

fn validate(p: &Proto, raw: &[u32], index: u32) -> Result<(), VmError> {
    let err = |pc: usize, m: &str| Err(VmError::Load(format!("function {index} pc {pc}: {m}")));
    let n = p.code.len();
    let stack = p.max_stack as u32;
    let k = p.consts.len() as u32;
    let rk = |x: u32| if x >= 256 { x - 256 < k } else { x < stack };
    if n == 0 || p.code[n - 1].op != Op::Return {
        return err(n, "does not end in RETURN");
    }
    let mut pc = 0;
    while pc < n {
        let i = p.code[pc];
        let jump_ok = |off: i32| {
            let t = pc as i64 + 1 + off as i64;
            t >= 0 && (t as usize) <= n
        };
        let ok = match i.op {
            Op::Move | Op::Not => i.a < stack && i.b < stack,
            Op::LoadK => i.a < stack && i.bx < k,
            Op::GetGlobal | Op::SetGlobal => {
                i.a < stack && matches!(p.consts.get(i.bx as usize), Some(Const::Str(_)))
            }
            Op::LoadBool | Op::NewTable | Op::Test => i.a < stack,
            Op::LoadNil => i.a <= i.b && i.b < stack,
            Op::GetTable => i.a < stack && i.b < stack && rk(i.c),
            Op::SetTable | Op::Add | Op::Sub | Op::Mul | Op::Div => i.a < stack && rk(i.b) && rk(i.c),
            Op::Eq | Op::Lt | Op::Le => rk(i.b) && rk(i.c),
            Op::Concat => i.b < i.c && i.c < stack && i.a < stack,
            Op::Jmp => jump_ok(i.sbx),
            Op::ForLoop | Op::ForPrep => i.a + 3 < stack && jump_ok(i.sbx),
            Op::Call => i.a < stack && (i.b == 0 || i.a + i.b - 1 < stack),
            Op::Return => i.b == 0 || i.a + i.b - 1 <= stack,
            Op::SetList => i.a < stack && (i.b == 0 || i.a + i.b < stack),
            Op::Closure => i.a < stack && (i.bx as usize) < p.children.len(),
        };
        if !ok {
            return err(pc, &format!("{:?} operands out of range", i.op));
        }
        if matches!(i.op, Op::Eq | Op::Lt | Op::Le | Op::Test) {
            let next = raw.get(pc + 1).and_then(|&w| decode(w));
            match next {
                Some(j) if j.op == Op::Jmp && {
                    let t = pc as i64 + 2 + j.sbx as i64;
                    t >= 0 && t as usize <= n
                } => {}
                _ => return err(pc, "test not followed by a JMP"),
            }
        }
        pc += if i.op == Op::SetList && i.c == 0 { 2 } else { 1 };
    }
    Ok(())
}
