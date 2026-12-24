//! Values and the table arena. Tables keep Lua 5.1's array / hash split (ltable.c: luaH_new, rehash, computesizes,
//! luaH_resizearray) so the `#` / `table.getn` border is the one Lua 5.1 finds. The hash part's iteration order is
//! never exposed to scripts (no `next` / `pairs`).
use super::{rt, VmError};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TableId(pub u32);

/// A Lua function: a prototype of a loaded chunk (no upvalues exist in the retail chunks).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FuncRef {
    pub chunk: u32,
    pub proto: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NativeId(pub u32);

/// The userdata retail pushes for challenge data (b1115 sections 2 to 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UserdataKind {
    /// r0, `MultiDataProviderMetaTable`: field reads go to the host.
    DataProvider = 1,
    /// `RefSpecMetaTable`: `ClassKey` / `CollectionKey` / `IsDynamic`, else a field of the referenced row.
    RefSpec = 2,
    /// `LuaAttribArrayInfoMetaTable`: `[n]` 1-based and `Count`.
    Array = 3,
    /// `uint64_tMetaTable`: `handle` is the value itself; `==` compares values.
    UInt64 = 4,
    /// Light userdata: an opaque pointer to raw vault bytes, only passed on to bindings.
    Light = 5,
}

impl UserdataKind {
    pub fn from_u8(v: u8) -> Option<UserdataKind> {
        Some(match v {
            1 => UserdataKind::DataProvider,
            2 => UserdataKind::RefSpec,
            3 => UserdataKind::Array,
            4 => UserdataKind::UInt64,
            5 => UserdataKind::Light,
            _ => return None,
        })
    }
}

/// A userdata value. `handle` is the host's reference (or the u64 itself); `serial` is the object identity: retail
/// pushes a new full userdata on every read, so two reads are different objects. Light userdata have no object, only
/// the pointer (serial 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Userdata {
    pub kind: UserdataKind,
    pub handle: u64,
    pub serial: u32,
}

impl Userdata {
    pub fn light(ptr: u64) -> Userdata {
        Userdata { kind: UserdataKind::Light, handle: ptr, serial: 0 }
    }
}

/// How an Array userdata reads a key (b1115 section 4, `82D9EF00`).
#[derive(Clone, Debug, PartialEq)]
pub enum ArrayKey {
    /// Zero-based element index: `(int)key - 1`.
    Index(i64),
    Count,
    /// Any other key: retail returns the key itself.
    Other,
}

pub fn array_key(key: &Value) -> ArrayKey {
    if let Some(n) = key.to_number() {
        return ArrayKey::Index(n as i32 as i64 - 1);
    }
    match key {
        Value::Str(s) if &**s == "Count" => ArrayKey::Count,
        _ => ArrayKey::Other,
    }
}

/// The field name a DataProvider read hashes (b1115 section 2: numbers go through luaV_tostring; any other key
/// hashes to 0, given here as None).
pub fn field_name(key: &Value) -> Option<Arc<str>> {
    key.to_str()
}

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Value {
    #[default]
    Nil,
    Bool(bool),
    Num(f32),
    Str(Arc<str>),
    Table(TableId),
    Func(FuncRef),
    Native(NativeId),
    Userdata(Userdata),
}

impl Value {
    pub fn truthy(&self) -> bool {
        !matches!(self, Value::Nil | Value::Bool(false))
    }

    pub fn str(s: &str) -> Value {
        Value::Str(s.into())
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Nil => "nil",
            Value::Bool(_) => "boolean",
            Value::Num(_) => "number",
            Value::Str(_) => "string",
            Value::Table(_) => "table",
            Value::Func(_) | Value::Native(_) => "function",
            Value::Userdata(_) => "userdata",
        }
    }

    /// luaV_tonumber: numbers, and strings that read as one.
    pub fn to_number(&self) -> Option<f32> {
        match self {
            Value::Num(n) => Some(*n),
            Value::Str(s) => str_to_number(s),
            _ => None,
        }
    }

    /// luaV_tostring: strings, and numbers formatted as LUA_NUMBER_FMT.
    pub fn to_str(&self) -> Option<Arc<str>> {
        match self {
            Value::Str(s) => Some(s.clone()),
            Value::Num(n) => Some(number_to_string(*n).into()),
            _ => None,
        }
    }

    /// Lua 5.1 raw equality.
    pub fn raw_eq(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::Nil, Value::Nil) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Num(a), Value::Num(b)) => a == b,
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::Table(a), Value::Table(b)) => a == b,
            (Value::Func(a), Value::Func(b)) => a == b,
            (Value::Native(a), Value::Native(b)) => a == b,
            (Value::Userdata(a), Value::Userdata(b)) => a == b,
            _ => false,
        }
    }

    /// lvm.c luaV_equalval: raw equality, then `__eq` only for two full userdata whose metatables share it. Only
    /// `uint64_tMetaTable` has a real `__eq` (829256C8, compares the values); the other kinds' `__eq` is the stub
    /// 8274CA90 that returns nothing, which reads as false. Mixed kinds never share an `__eq` that answers true.
    pub fn lua_eq(&self, other: &Value) -> bool {
        if self.raw_eq(other) {
            return true;
        }
        match (self, other) {
            (Value::Userdata(a), Value::Userdata(b)) => {
                a.kind == UserdataKind::UInt64 && b.kind == UserdataKind::UInt64 && a.handle == b.handle
            }
            _ => false,
        }
    }
}

/// `%.14g` of the f32 widened to f64 (b869 section 5).
pub fn number_to_string(n: f32) -> String {
    super::lib::format_g(n as f64, 14, false, false)
}

/// luaO_str2d: strtod, then a hex integer fallback; surrounding white space allowed.
pub fn str_to_number(s: &str) -> Option<f32> {
    let t = s.trim_matches(|c: char| matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c'));
    if t.is_empty() {
        return None;
    }
    if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return u32::from_str_radix(h, 16).ok().map(|v| v as f32);
    }
    let ok = t.bytes().all(|c| c.is_ascii_digit() || matches!(c, b'+' | b'-' | b'.' | b'e' | b'E'));
    if !ok {
        let l = t.to_ascii_lowercase();
        let body = l.trim_start_matches(['+', '-']);
        if !matches!(body, "inf" | "infinity" | "nan") {
            return None;
        }
    }
    t.parse::<f64>().ok().map(|v| v as f32)
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Key {
    Bool(bool),
    Num(u32),
    Str(Arc<str>),
    Table(TableId),
    Func(FuncRef),
    Native(NativeId),
    Userdata(Userdata),
}

impl Key {
    pub fn from_value(v: &Value) -> Result<Key, VmError> {
        Ok(match v {
            Value::Nil => return rt("table index is nil"),
            Value::Num(n) if n.is_nan() => return rt("table index is NaN"),
            Value::Num(n) => Key::Num(if *n == 0.0 { 0 } else { n.to_bits() }),
            Value::Bool(b) => Key::Bool(*b),
            Value::Str(s) => Key::Str(s.clone()),
            Value::Table(t) => Key::Table(*t),
            Value::Func(f) => Key::Func(*f),
            Value::Native(n) => Key::Native(*n),
            Value::Userdata(u) => Key::Userdata(*u),
        })
    }

    pub fn to_value(&self) -> Value {
        match self {
            Key::Bool(b) => Value::Bool(*b),
            Key::Num(n) => Value::Num(f32::from_bits(*n)),
            Key::Str(s) => Value::Str(s.clone()),
            Key::Table(t) => Value::Table(*t),
            Key::Func(f) => Value::Func(*f),
            Key::Native(n) => Value::Native(*n),
            Key::Userdata(u) => Value::Userdata(*u),
        }
    }

    fn int(&self) -> Option<i64> {
        match self {
            Key::Num(b) => {
                let n = f32::from_bits(*b);
                let i = n as i32;
                (i as f32 == n).then_some(i as i64)
            }
            _ => None,
        }
    }
}

const MAXBITS: usize = 26;
const MAXASIZE: i64 = 1 << MAXBITS;

fn ceil_log2(x: usize) -> usize {
    if x <= 1 {
        0
    } else {
        (usize::BITS - (x - 1).leading_zeros()) as usize
    }
}

fn node_size(n: usize) -> usize {
    if n == 0 {
        0
    } else {
        1 << ceil_log2(n)
    }
}

/// A Lua 5.1 table: the array part, and the hash part as its keys (a key set to nil keeps its node, as in ltable.c,
/// until the next rehash) with the node vector's size.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Table {
    pub(crate) array: Vec<Value>,
    pub(crate) hash: BTreeMap<Key, Value>,
    pub(crate) node_cap: usize,
}

impl Table {
    pub fn new(narray: usize, nhash: usize) -> Table {
        Table { array: vec![Value::Nil; narray], hash: BTreeMap::new(), node_cap: node_size(nhash) }
    }

    pub fn get(&self, key: &Value) -> Value {
        let Ok(k) = Key::from_value(key) else { return Value::Nil };
        self.get_key(&k)
    }

    fn array_slot(&self, k: &Key) -> Option<usize> {
        k.int().filter(|&i| i >= 1 && (i as usize) <= self.array.len()).map(|i| i as usize - 1)
    }

    fn get_key(&self, k: &Key) -> Value {
        if let Some(i) = self.array_slot(k) {
            return self.array[i].clone();
        }
        self.hash.get(k).cloned().unwrap_or(Value::Nil)
    }

    pub fn get_int(&self, i: i64) -> Value {
        if i >= 1 && (i as usize) <= self.array.len() {
            return self.array[i as usize - 1].clone();
        }
        self.hash.get(&Key::Num((i as f32).to_bits())).cloned().unwrap_or(Value::Nil)
    }

    pub fn get_str(&self, s: &str) -> Value {
        self.hash.get(&Key::Str(s.into())).cloned().unwrap_or(Value::Nil)
    }

    pub fn set(&mut self, key: &Value, val: Value) -> Result<(), VmError> {
        let k = Key::from_value(key)?;
        self.set_key(k, val);
        Ok(())
    }

    pub fn set_int(&mut self, i: i64, val: Value) {
        self.set_key(Key::Num(if i == 0 { 0 } else { (i as f32).to_bits() }), val);
    }

    fn set_key(&mut self, k: Key, val: Value) {
        if let Some(i) = self.array_slot(&k) {
            self.array[i] = val;
            return;
        }
        if let Some(slot) = self.hash.get_mut(&k) {
            *slot = val;
            return;
        }
        if self.hash.len() >= self.node_cap {
            self.rehash(&k);
            return self.set_key(k, val);
        }
        self.hash.insert(k, val);
    }

    fn rehash(&mut self, extra: &Key) {
        let mut nums = [0usize; MAXBITS + 1];
        let mut nasize = 0;
        for (i, v) in self.array.iter().enumerate() {
            if *v != Value::Nil {
                nums[ceil_log2(i + 1)] += 1;
                nasize += 1;
            }
        }
        let mut total = nasize;
        let count_int = |k: &Key, nums: &mut [usize; MAXBITS + 1]| match k.int() {
            Some(i) if (1..=MAXASIZE).contains(&i) => {
                nums[ceil_log2(i as usize)] += 1;
                1
            }
            _ => 0,
        };
        for (k, v) in &self.hash {
            if *v != Value::Nil {
                total += 1;
                nasize += count_int(k, &mut nums);
            }
        }
        nasize += count_int(extra, &mut nums);
        total += 1;
        let (narray, na) = compute_sizes(&nums, nasize);
        self.resize(narray, total - na);
    }

    pub(crate) fn resize(&mut self, narray: usize, nhash: usize) {
        let old_hash = std::mem::take(&mut self.hash);
        let mut moved = Vec::new();
        if narray < self.array.len() {
            for (i, v) in self.array.drain(narray..).enumerate() {
                if v != Value::Nil {
                    moved.push((narray + i + 1, v));
                }
            }
        } else {
            self.array.resize(narray, Value::Nil);
        }
        self.node_cap = node_size(nhash);
        for (i, v) in moved {
            self.hash.insert(Key::Num((i as f32).to_bits()), v);
        }
        for (k, v) in old_hash {
            if v != Value::Nil {
                self.set_key(k, v);
            }
        }
    }

    /// luaH_getn.
    pub fn border(&self) -> i64 {
        let mut j = self.array.len();
        if j > 0 && self.array[j - 1] == Value::Nil {
            let mut i = 0;
            while j - i > 1 {
                let m = (i + j) / 2;
                if self.array[m - 1] == Value::Nil {
                    j = m;
                } else {
                    i = m;
                }
            }
            return i as i64;
        }
        if self.node_cap == 0 {
            return j as i64;
        }
        let mut i = j as i64;
        let mut j = i + 1;
        while self.get_int(j) != Value::Nil {
            i = j;
            j *= 2;
            if j > i32::MAX as i64 {
                let mut i = 1;
                while self.get_int(i) != Value::Nil {
                    i += 1;
                }
                return i - 1;
            }
        }
        while j - i > 1 {
            let m = (i + j) / 2;
            if self.get_int(m) == Value::Nil {
                j = m;
            } else {
                i = m;
            }
        }
        i
    }

    pub(crate) fn values(&self) -> impl Iterator<Item = Value> + '_ {
        self.array.iter().cloned().chain(self.hash.iter().flat_map(|(k, v)| [k.to_value(), v.clone()]))
    }
}

fn compute_sizes(nums: &[usize; MAXBITS + 1], narray: usize) -> (usize, usize) {
    let (mut a, mut na, mut n) = (0, 0, 0);
    let mut i = 0;
    let mut twotoi = 1usize;
    while twotoi / 2 < narray && i <= MAXBITS {
        if nums[i] > 0 {
            a += nums[i];
            if a > twotoi / 2 {
                n = twotoi;
                na = a;
            }
        }
        i += 1;
        twotoi *= 2;
    }
    (n, na)
}

/// lobject.c luaO_fb2int: NEWTABLE's size operands.
pub fn fb2int(x: u32) -> usize {
    let e = (x >> 3) & 31;
    if e == 0 {
        x as usize
    } else {
        (((x & 7) + 8) as usize) << (e - 1)
    }
}

/// The table arena and the native registry of one VM instance. Ids stay stable while a table is reachable;
/// freed slots are reused last-freed first, so the same run allocates the same ids.
#[derive(Clone, Debug, PartialEq)]
pub struct Heap {
    pub(crate) tables: Vec<Option<Table>>,
    pub(crate) free: Vec<u32>,
    pub globals: TableId,
    pub(crate) natives: Vec<Arc<str>>,
    /// The last full userdata serial handed out.
    pub(crate) userdata_serial: u32,
}

impl Default for Heap {
    fn default() -> Self {
        Heap::new()
    }
}

impl Heap {
    pub fn new() -> Heap {
        let mut h =
            Heap { tables: Vec::new(), free: Vec::new(), globals: TableId(0), natives: Vec::new(), userdata_serial: 0 };
        h.globals = h.new_table(0, 0);
        h
    }

    /// Pushes a new userdata (retail's lua_newuserdata: a new object each time). Light userdata get no object.
    pub fn new_userdata(&mut self, kind: UserdataKind, handle: u64) -> Value {
        if kind == UserdataKind::Light {
            return Value::Userdata(Userdata::light(handle));
        }
        self.userdata_serial = self.userdata_serial.wrapping_add(1).max(1);
        Value::Userdata(Userdata { kind, handle, serial: self.userdata_serial })
    }

    pub fn new_table(&mut self, narray: usize, nhash: usize) -> TableId {
        let t = Table::new(narray, nhash);
        if let Some(id) = self.free.pop() {
            self.tables[id as usize] = Some(t);
            TableId(id)
        } else {
            self.tables.push(Some(t));
            TableId(self.tables.len() as u32 - 1)
        }
    }

    pub fn table(&self, id: TableId) -> Result<&Table, VmError> {
        match self.tables.get(id.0 as usize) {
            Some(Some(t)) => Ok(t),
            _ => rt(format!("table {} was freed", id.0)),
        }
    }

    pub fn table_mut(&mut self, id: TableId) -> Result<&mut Table, VmError> {
        match self.tables.get_mut(id.0 as usize) {
            Some(Some(t)) => Ok(t),
            _ => rt(format!("table {} was freed", id.0)),
        }
    }

    pub fn get(&self, t: TableId, key: &Value) -> Result<Value, VmError> {
        Ok(self.table(t)?.get(key))
    }

    pub fn set(&mut self, t: TableId, key: &Value, val: Value) -> Result<(), VmError> {
        self.table_mut(t)?.set(key, val)
    }

    pub fn get_field(&self, t: TableId, name: &str) -> Result<Value, VmError> {
        Ok(self.table(t)?.get_str(name))
    }

    pub fn set_field(&mut self, t: TableId, name: &str, val: Value) -> Result<(), VmError> {
        self.set(t, &Value::str(name), val)
    }

    pub fn global(&self, name: &str) -> Value {
        self.table(self.globals).map(|t| t.get_str(name)).unwrap_or(Value::Nil)
    }

    pub fn set_global(&mut self, name: &str, val: Value) -> Result<(), VmError> {
        self.set_field(self.globals, name, val)
    }

    pub fn native_name(&self, id: NativeId) -> &str {
        self.natives.get(id.0 as usize).map(|s| &**s).unwrap_or("?")
    }

    pub fn native_id(&self, name: &str) -> Option<NativeId> {
        self.natives.iter().position(|n| &**n == name).map(|i| NativeId(i as u32))
    }

    /// Walks `A.B.C` from the globals, creating missing tables, and returns the table holding the last segment.
    fn path_parent(&mut self, path: &str) -> Result<(TableId, String), VmError> {
        let mut parts: Vec<&str> = path.split('.').collect();
        let last = parts.pop().unwrap_or("").to_string();
        let mut t = self.globals;
        for p in parts {
            t = match self.get_field(t, p)? {
                Value::Table(id) => id,
                Value::Nil => {
                    let id = self.new_table(0, 0);
                    self.set_field(t, p, Value::Table(id))?;
                    id
                }
                _ => return rt(format!("'{p}' in '{path}' is not a table")),
            };
        }
        Ok((t, last))
    }

    /// Makes `path` (a plain global or a dotted field like `HUD2.ShowMessage`) callable; calls reach the host's
    /// binding with this full name.
    pub fn register_native(&mut self, path: &str) -> Result<NativeId, VmError> {
        let id = match self.native_id(path) {
            Some(id) => id,
            None => {
                self.natives.push(path.into());
                NativeId(self.natives.len() as u32 - 1)
            }
        };
        let (t, last) = self.path_parent(path)?;
        self.set_field(t, &last, Value::Native(id))?;
        Ok(id)
    }

    /// An enum table (`Challenge.eChallengeFlow`): a global table path of name -> number.
    pub fn register_enum(&mut self, path: &str, values: &[(&str, f32)]) -> Result<TableId, VmError> {
        let (parent, last) = self.path_parent(path)?;
        let t = match self.get_field(parent, &last)? {
            Value::Table(id) => id,
            _ => {
                let id = self.new_table(0, 0);
                self.set_field(parent, &last, Value::Table(id))?;
                id
            }
        };
        for (name, v) in values {
            self.set_field(t, name, Value::Num(*v))?;
        }
        Ok(t)
    }

    pub fn live_tables(&self) -> usize {
        self.tables.iter().filter(|t| t.is_some()).count()
    }

    /// Frees every table not reachable from the globals or `roots`.
    pub fn collect(&mut self, roots: &[Value]) {
        let mut marked = vec![false; self.tables.len()];
        let mut stack: Vec<u32> = vec![self.globals.0];
        stack.extend(roots.iter().filter_map(|v| match v {
            Value::Table(t) => Some(t.0),
            _ => None,
        }));
        while let Some(id) = stack.pop() {
            let i = id as usize;
            if i >= marked.len() || marked[i] {
                continue;
            }
            marked[i] = true;
            if let Some(Some(t)) = self.tables.get(i) {
                stack.extend(t.values().filter_map(|v| match v {
                    Value::Table(t) => Some(t.0),
                    _ => None,
                }));
            }
        }
        for (i, m) in marked.iter().enumerate() {
            if !m && self.tables[i].is_some() {
                self.tables[i] = None;
                self.free.push(i as u32);
            }
        }
    }
}
