//! A runner snapshot as bytes (multiplayer state sync, save states): the whole heap with its table ids, free list and
//! native names, the current and pending state and the r0 / r2 values. Deterministic: the hash parts are written in
//! key order. The loaded program is not part of it (it is the same graph data on every machine).
use super::runner::Runner;
use super::value::{FuncRef, Heap, Key, NativeId, Table, TableId, Userdata, UserdataKind, Value};
use super::VmError;
use std::collections::BTreeMap;
use std::sync::Arc;

const MAGIC: &[u8; 6] = b"SGVM\x03\x00";

struct W(Vec<u8>);

impl W {
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn str(&mut self, s: &str) {
        self.u32(s.len() as u32);
        self.0.extend_from_slice(s.as_bytes());
    }
    fn opt_str(&mut self, s: &Option<Arc<str>>) {
        match s {
            Some(s) => {
                self.0.push(1);
                self.str(s);
            }
            None => self.0.push(0),
        }
    }
    fn value(&mut self, v: &Value) {
        match v {
            Value::Nil => self.0.push(0),
            Value::Bool(false) => self.0.push(1),
            Value::Bool(true) => self.0.push(2),
            Value::Num(n) => {
                self.0.push(3);
                self.u32(n.to_bits());
            }
            Value::Str(s) => {
                self.0.push(4);
                self.str(s);
            }
            Value::Table(t) => {
                self.0.push(5);
                self.u32(t.0);
            }
            Value::Func(f) => {
                self.0.push(6);
                self.u32(f.chunk);
                self.u32(f.proto);
            }
            Value::Native(n) => {
                self.0.push(7);
                self.u32(n.0);
            }
            Value::Userdata(u) => {
                self.0.push(8);
                self.0.push(u.kind as u8);
                self.0.extend_from_slice(&u.handle.to_le_bytes());
                self.u32(u.serial);
            }
        }
    }
}

struct R<'a> {
    b: &'a [u8],
    p: usize,
}

fn bad<T>(m: &str) -> Result<T, VmError> {
    Err(VmError::Snapshot(m.into()))
}

impl R<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], VmError> {
        if self.b.len() - self.p < n {
            return bad("truncated");
        }
        self.p += n;
        Ok(&self.b[self.p - n..self.p])
    }
    fn u8(&mut self) -> Result<u8, VmError> {
        Ok(self.take(1)?[0])
    }
    fn u32(&mut self) -> Result<u32, VmError> {
        let s = self.take(4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn str(&mut self) -> Result<Arc<str>, VmError> {
        let n = self.u32()? as usize;
        match std::str::from_utf8(self.take(n)?) {
            Ok(s) => Ok(s.into()),
            Err(_) => bad("string is not UTF-8"),
        }
    }
    fn opt_str(&mut self) -> Result<Option<Arc<str>>, VmError> {
        Ok(if self.u8()? == 1 { Some(self.str()?) } else { None })
    }
    fn value(&mut self) -> Result<Value, VmError> {
        Ok(match self.u8()? {
            0 => Value::Nil,
            1 => Value::Bool(false),
            2 => Value::Bool(true),
            3 => Value::Num(f32::from_bits(self.u32()?)),
            4 => Value::Str(self.str()?),
            5 => Value::Table(TableId(self.u32()?)),
            6 => Value::Func(FuncRef { chunk: self.u32()?, proto: self.u32()? }),
            7 => Value::Native(NativeId(self.u32()?)),
            8 => {
                let Some(kind) = UserdataKind::from_u8(self.u8()?) else { return bad("bad userdata kind") };
                let handle = self.u64()?;
                let serial = self.u32()?;
                if (kind == UserdataKind::Light) != (serial == 0) {
                    return bad("bad userdata serial");
                }
                Value::Userdata(Userdata { kind, handle, serial })
            }
            _ => return bad("bad value tag"),
        })
    }
    fn u64(&mut self) -> Result<u64, VmError> {
        let b = self.take(8)?;
        Ok(u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
    }
}

pub fn save(r: &Runner) -> Vec<u8> {
    let mut w = W(MAGIC.to_vec());
    let h = &r.heap;
    w.u32(h.natives.len() as u32);
    for n in &h.natives {
        w.str(n);
    }
    w.u32(h.globals.0);
    w.u32(h.userdata_serial);
    w.u32(h.free.len() as u32);
    for f in &h.free {
        w.u32(*f);
    }
    w.u32(h.tables.len() as u32);
    for t in &h.tables {
        match t {
            None => w.0.push(0),
            Some(t) => {
                w.0.push(1);
                w.u32(t.array.len() as u32);
                for v in &t.array {
                    w.value(v);
                }
                w.u32(t.node_cap as u32);
                w.u32(t.hash.len() as u32);
                for (k, v) in &t.hash {
                    w.value(&k.to_value());
                    w.value(v);
                }
            }
        }
    }
    w.opt_str(&r.current);
    w.opt_str(&r.pending);
    w.value(&r.challenge);
    w.value(&r.vars);
    w.value(&r.graph_locals);
    w.0.extend_from_slice(&r.budget.to_le_bytes());
    w.0
}

pub fn load(bytes: &[u8]) -> Result<Runner, VmError> {
    let mut r = R { b: bytes, p: 0 };
    if r.take(MAGIC.len())? != MAGIC {
        return bad("not a graph VM snapshot");
    }
    let mut natives = Vec::new();
    for _ in 0..r.u32()? {
        natives.push(r.str()?);
    }
    let globals = TableId(r.u32()?);
    let userdata_serial = r.u32()?;
    let mut free = Vec::new();
    for _ in 0..r.u32()? {
        free.push(r.u32()?);
    }
    let mut tables = Vec::new();
    for _ in 0..r.u32()? {
        if r.u8()? == 0 {
            tables.push(None);
            continue;
        }
        let mut array = Vec::new();
        for _ in 0..r.u32()? {
            array.push(r.value()?);
        }
        let node_cap = r.u32()? as usize;
        let mut hash = BTreeMap::new();
        for _ in 0..r.u32()? {
            let k = Key::from_value(&r.value()?).or_else(|_| bad("bad table key"))?;
            hash.insert(k, r.value()?);
        }
        tables.push(Some(Table { array, hash, node_cap }));
    }
    let heap = Heap { tables, free, globals, natives, userdata_serial };
    let current = r.opt_str()?;
    let pending = r.opt_str()?;
    let challenge = r.value()?;
    let vars = r.value()?;
    let graph_locals = r.value()?;
    let budget = r.u64()?;
    if r.p != bytes.len() {
        return bad("trailing bytes");
    }
    Ok(Runner { heap, current, pending, challenge, vars, graph_locals, budget })
}
