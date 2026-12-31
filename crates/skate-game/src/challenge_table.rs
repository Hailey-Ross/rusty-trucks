//! The exported challenge table (`challenge_graphs/data.json` + `vaults.bin`, doc 42 "Challenge state graphs as
//! data", research b1115): the vault rows a state graph's r0 reads, and the VM's userdata reads over them. A later
//! folder (a mod's) replaces classes, rows and challenges with the same keys.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;
use skate_core::challenges::graph_vm::interp::Host;
use skate_core::challenges::graph_vm::value::{array_key, field_name, ArrayKey, Heap, Userdata, UserdataKind, Value};
use skate_core::challenges::graph_vm::VmError;
use skate_data::attrib_hash::hash;

const FORMAT: &str = "skate3rust.challenge-table";
pub(crate) const DATA: &str = "data.json";
const MAX_CHAIN: usize = 64;

#[derive(Deserialize)]
struct DataFile {
    format: String,
    version: u32,
    classes: HashMap<String, ClassFile>,
    rows: HashMap<String, HashMap<String, RowFile>>,
    challenges: HashMap<String, ChallengeFile>,
    vaults: Vec<VaultFile>,
    bins: String,
}

#[derive(Deserialize)]
struct ClassFile {
    fields: HashMap<String, FieldDefFile>,
}

#[derive(Deserialize)]
struct FieldDefFile {
    array: bool,
}

#[derive(Deserialize)]
struct RowFile {
    parent: Option<String>,
    vault: usize,
    fields: HashMap<String, ValueFile>,
    #[serde(default)]
    layout: HashMap<String, ValueFile>,
}

#[derive(Deserialize)]
struct ValueFile {
    #[serde(rename = "type")]
    ty: String,
    hex: Option<String>,
    items: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct ChallengeFile {
    name: Option<String>,
    providers: Vec<[String; 2]>,
    rows: HashMap<String, HashMap<String, RowFile>>,
}

#[derive(Deserialize)]
struct VaultFile {
    offset: usize,
    size: usize,
}

type RowId = (u64, u64);

struct FieldDef {
    array: bool,
}

enum Data {
    One(Vec<u8>),
    Many(Vec<Vec<u8>>),
}

struct Field {
    ty: Arc<str>,
    data: Data,
}

struct Row {
    parent: u64,
    vault: usize,
    fields: HashMap<u64, Field>,
    layout: HashMap<u64, Field>,
}

struct Challenge {
    name: Option<String>,
    providers: Vec<RowId>,
    rows: HashMap<RowId, Row>,
}

/// Where a field's value lives: `scope` is the challenge whose own rows are searched first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Slot {
    scope: u64,
    row: RowId,
    layout: bool,
    field: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lookup {
    /// The row's class does not define the field.
    Undefined,
    /// Defined, but no row in the chain and no layout holds a value.
    Unset,
    Found(Slot),
}

pub(crate) struct ChallengeTable {
    classes: HashMap<u64, HashMap<u64, FieldDef>>,
    rows: HashMap<RowId, Row>,
    challenges: HashMap<u64, Challenge>,
    vaults: Vec<(usize, usize)>,
    bins: Vec<u8>,
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

fn key(text: &str) -> Result<u64, String> {
    u64::from_str_radix(text, 16).map_err(|_| format!("bad key {text}"))
}

fn unhex(text: &str) -> Result<Vec<u8>, String> {
    if text.len() % 2 != 0 {
        return Err(format!("odd hex length: {text}"));
    }
    (0..text.len()).step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).map_err(|_| format!("bad hex: {text}")))
        .collect()
}

fn value(v: &ValueFile) -> Result<Field, String> {
    let data = match (&v.items, &v.hex) {
        (Some(items), _) => Data::Many(items.iter().map(|i| unhex(i)).collect::<Result<_, _>>()?),
        (None, Some(hex)) => Data::One(unhex(hex)?),
        (None, None) => return Err(format!("{} value without hex or items", v.ty)),
    };
    Ok(Field { ty: v.ty.as_str().into(), data })
}

fn rows(table: &HashMap<String, HashMap<String, RowFile>>, base: usize, vaults: usize) -> Result<HashMap<RowId, Row>, String> {
    let mut out = HashMap::new();
    for (cls, keys) in table {
        let cls = key(cls)?;
        for (k, r) in keys {
            if r.vault >= vaults {
                return Err(format!("row {cls:016X}/{k}: vault {} not in the file", r.vault));
            }
            let fields = r.fields.iter().map(|(f, v)| Ok((key(f)?, value(v)?))).collect::<Result<_, String>>()?;
            let layout = r.layout.iter().map(|(f, v)| Ok((key(f)?, value(v)?))).collect::<Result<_, String>>()?;
            let parent = r.parent.as_deref().map(key).transpose()?.unwrap_or(0);
            out.insert((cls, key(k)?), Row { parent, vault: base + r.vault, fields, layout });
        }
    }
    Ok(out)
}

impl ChallengeTable {
    /// The retail table lives beside the graphs (`GraphLibrary::retail_folder`); a mod's folder comes after it.
    pub(crate) fn load(folders: &[PathBuf]) -> Result<ChallengeTable, String> {
        let mut t = ChallengeTable {
            classes: HashMap::new(),
            rows: HashMap::new(),
            challenges: HashMap::new(),
            vaults: Vec::new(),
            bins: Vec::new(),
        };
        for dir in folders {
            let doc: DataFile = read_json(&dir.join(DATA))?;
            if doc.format != FORMAT || doc.version != 1 {
                return Err(format!("{}: format {} version {}", dir.display(), doc.format, doc.version));
            }
            let path = crate::challenge_graphs::inside(dir, &doc.bins)?;
            let bins = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let (base, offset) = (t.vaults.len(), t.bins.len());
            for v in &doc.vaults {
                if v.offset.checked_add(v.size).is_none_or(|end| end > bins.len()) {
                    return Err(format!("{}: vault at {} size {} past the end", path.display(), v.offset, v.size));
                }
                t.vaults.push((offset + v.offset, v.size));
            }
            t.bins.extend_from_slice(&bins);
            let err = |e: String| format!("{}: {e}", dir.display());
            for (cls, c) in &doc.classes {
                let fields = c.fields.iter()
                    .map(|(f, d)| Ok((key(f)?, FieldDef { array: d.array })))
                    .collect::<Result<_, String>>().map_err(err)?;
                t.classes.insert(key(cls).map_err(err)?, fields);
            }
            t.rows.extend(rows(&doc.rows, base, doc.vaults.len()).map_err(err)?);
            for (k, c) in &doc.challenges {
                let providers = c.providers.iter()
                    .map(|[cls, k]| Ok((key(cls)?, key(k)?)))
                    .collect::<Result<_, String>>().map_err(err)?;
                let rows = rows(&c.rows, base, doc.vaults.len()).map_err(err)?;
                t.challenges.insert(key(k).map_err(err)?, Challenge { name: c.name.clone(), providers, rows });
            }
        }
        Ok(t)
    }

    /// The DataProvider handle (r0) of a challenge: its key hash; None when the table has no such challenge.
    pub(crate) fn provider(&self, challenge: &str) -> Option<u64> {
        let k = hash(challenge);
        self.challenges.contains_key(&k).then_some(k)
    }

    /// The key of the state graph a challenge runs: its `StateGraph` tVaultedRefSpec (class, key), read through r0's
    /// provider rule; doc 42 names the same field for challenges.json's `graph`.
    pub(crate) fn state_graph(&self, challenge: u64) -> Option<u64> {
        let (_, Lookup::Found(slot)) = self.provider_lookup(challenge, hash("StateGraph"))? else { return None };
        let (_, f) = self.field(&slot)?;
        let Data::One(b) = &f.data else { return None };
        Some(be(b, 8, 8)).filter(|&k| k != 0)
    }

    pub(crate) fn challenge_name(&self, handle: u64) -> Option<&str> {
        self.challenges.get(&handle)?.name.as_deref()
    }

    /// Rows by (class, key): the challenge's own rows first, then the shared rows (the export puts every row it
    /// found in the challenge's local vault into the challenge, everything else into the shared rows).
    fn row(&self, scope: u64, id: RowId) -> Option<&Row> {
        self.challenges.get(&scope).and_then(|c| c.rows.get(&id)).or_else(|| self.rows.get(&id))
    }

    /// A field of a row: its own value, then its parent chain, then the row's layout (b1115 section 5).
    pub(crate) fn lookup(&self, scope: u64, id: RowId, field: u64) -> Lookup {
        if !self.classes.get(&id.0).is_some_and(|c| c.contains_key(&field)) {
            return Lookup::Undefined;
        }
        let mut k = id.1;
        for _ in 0..MAX_CHAIN {
            let Some(row) = (k != 0).then(|| self.row(scope, (id.0, k))).flatten() else { break };
            if row.fields.contains_key(&field) {
                return Lookup::Found(Slot { scope, row: (id.0, k), layout: false, field });
            }
            k = row.parent;
        }
        if self.row(scope, id).is_some_and(|r| r.layout.contains_key(&field)) {
            return Lookup::Found(Slot { scope, row: id, layout: true, field });
        }
        Lookup::Unset
    }

    /// r0's read: the first provider whose class defines the field answers (b1115 section 2); None = no provider.
    pub(crate) fn provider_lookup(&self, challenge: u64, field: u64) -> Option<(RowId, Lookup)> {
        let c = self.challenges.get(&challenge)?;
        c.providers.iter().find_map(|&p| match self.lookup(challenge, p, field) {
            Lookup::Undefined => None,
            l => Some((p, l)),
        })
    }

    fn def(&self, id: RowId, field: u64) -> Option<&FieldDef> {
        self.classes.get(&id.0)?.get(&field)
    }

    fn field(&self, slot: &Slot) -> Option<(&Row, &Field)> {
        let row = self.row(slot.scope, slot.row)?;
        let f = if slot.layout { row.layout.get(&slot.field) } else { row.fields.get(&slot.field) }?;
        Some((row, f))
    }

    /// The C string at `ptr` in a vault's .bin; 0 = null.
    fn text(&self, vault: usize, ptr: u32) -> Result<Option<&[u8]>, VmError> {
        if ptr == 0 {
            return Ok(None);
        }
        let (start, size) = self.vaults[vault];
        let bytes = self.bins[start..start + size].get(ptr as usize..)
            .ok_or_else(|| VmError::Runtime(format!("text pointer {ptr:#x} outside vault {vault}")))?;
        let end = bytes.iter().position(|&b| b == 0)
            .ok_or_else(|| VmError::Runtime(format!("unterminated text at {ptr:#x} in vault {vault}")))?;
        Ok(Some(&bytes[..end]))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Push {
    Float,
    Double,
    Int(usize),
    UInt(usize),
    Bool,
    Char,
    Text,
    Ref,
    KeyRef(u64),
    TriggerId,
    Spectator,
    Light,
}

const REF_TYPES: [&str; 8] = ["tRaceHeatDefinition", "tRaceLegDefinition", "tRaceBranchDefinition",
    "tRaceGroupDefinition", "tRaceGateDefinition", "tRaceMusicPaceDefinition", "tContestRoundDefinition",
    "tOneUpObjectSelectorDefinition"];
const ENUM_TYPES: [&str; 11] = ["ETrickType", "eSceneType", "eNISChallengeNotification", "ObjectiveType", "eLayerID",
    "eRaceGateAudio", "eRaceMusicProgress", "eRunType", "eGlobalType", "eSk8ChallengeIndicators", "eContestType"];
const LIGHT_TYPES: [&str; 21] = ["tLocationID", "tWorldLocationID", "tTrickSequenceInfo", "tTrickTypeBonus",
    "PointNegGraphData4", "PointNegGraphData8", "PointNegGraphData16", "tFollowTheLeaderWarningInfo", "tRoundPaths",
    "tSpeechInfo", "tOwnSpotSpeechInfo", "tContestCalloutDefinition", "tVisualEditorData", "tSplineBankObject",
    "tHighlightDefinition", "tUnlockableItemInfo", "tNISPlaybackDefinition", "cChallengePresentationGroup",
    "tChallengePresentationEvent", "tLargeCrowd", "tRequiredChallengeHull"];

/// b1115 section 3's pusher for an Attrib type name. Names b1115 gives without a namespace match on the last part.
fn push_kind(ty: &str) -> Option<Push> {
    let last = ty.rsplit("::").next().unwrap_or(ty);
    Some(match ty {
        "EA::Reflection::Float" => Push::Float,
        "EA::Reflection::Double" => Push::Double,
        "EA::Reflection::Int8" => Push::Int(1),
        "EA::Reflection::Int16" => Push::Int(2),
        "EA::Reflection::Int32" => Push::Int(4),
        "EA::Reflection::Int64" => Push::Int(8),
        "EA::Reflection::UInt8" => Push::UInt(1),
        "EA::Reflection::UInt16" => Push::UInt(2),
        "EA::Reflection::UInt32" => Push::UInt(4),
        "EA::Reflection::UInt64" => Push::UInt(8),
        "EA::Reflection::Bool" => Push::Bool,
        "EA::Reflection::Char" => Push::Char,
        "EA::Reflection::Text" => Push::Text,
        "Attrib::RefSpec" | "AttribSysUtils::tVaultedRefSpec" => Push::Ref,
        "Attrib::Gen::ClassRefSpec_world" => Push::KeyRef(hash("world")),
        "Attrib::Gen::ClassRefSpec_challenges" => Push::KeyRef(hash("challenges")),
        _ if ty.starts_with("Sk8::Challenge::e") || ENUM_TYPES.contains(&last) => Push::Int(4),
        _ if REF_TYPES.contains(&last) => Push::Ref,
        _ if last == "tTriggerVolumeInstanceID" => Push::TriggerId,
        _ if last == "tSpectatorSpawnInfo" => Push::Spectator,
        _ if LIGHT_TYPES.contains(&last) => Push::Light,
        _ => return None,
    })
}

/// A missing value reads the zero block (b1115 section 3): short bytes are padded with zeros.
fn be(bytes: &[u8], at: usize, n: usize) -> u64 {
    (0..n).fold(0u64, |v, i| (v << 8) | u64::from(bytes.get(at + i).copied().unwrap_or(0)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Target {
    Ref { scope: u64, row: RowId },
    /// `slot` None: the class defines the array but nothing holds a value.
    Array { slot: Option<Slot> },
    Light { slot: Slot, index: Option<usize> },
}

/// The graph VM's reads of r0 and the userdata it hands out. Handles of RefSpec, Array and Light userdata are
/// indexes into this reader (1-based, so a Light handle 0 is NULL); a DataProvider handle is the challenge key hash
/// (`ChallengeTable::provider`), a UInt64 handle the value itself.
pub(crate) struct TableReader<'a> {
    table: TableRef<'a>,
    targets: Vec<Target>,
    ids: HashMap<Target, u64>,
}

enum TableRef<'a> {
    Borrowed(&'a ChallengeTable),
    Shared(Arc<ChallengeTable>),
}

impl std::ops::Deref for TableRef<'_> {
    type Target = ChallengeTable;
    fn deref(&self) -> &ChallengeTable {
        match self {
            TableRef::Borrowed(t) => t,
            TableRef::Shared(t) => t,
        }
    }
}

impl<'a> TableReader<'a> {
    pub(crate) fn new(table: &'a ChallengeTable) -> TableReader<'a> {
        TableReader { table: TableRef::Borrowed(table), targets: Vec::new(), ids: HashMap::new() }
    }

    /// A reader that owns its share of the table (a runner kept across frames).
    pub(crate) fn shared(table: Arc<ChallengeTable>) -> TableReader<'static> {
        TableReader { table: TableRef::Shared(table), targets: Vec::new(), ids: HashMap::new() }
    }

    /// The array element a Light userdata came from (0-based), None for a plain field or an unknown handle.
    pub(crate) fn light_index(&self, handle: u64) -> Option<usize> {
        match self.target(handle) {
            Ok(Target::Light { index, .. }) => index,
            _ => None,
        }
    }

    /// The field hash a Light userdata was read from (which r0 field a speech call passed).
    pub(crate) fn light_field(&self, handle: u64) -> Option<u64> {
        match self.target(handle) {
            Ok(Target::Light { slot, .. }) => Some(slot.field),
            _ => None,
        }
    }

    /// A `tWorldLocationID` behind a Light userdata: the world row key (u64 at +8) and the locator name (text
    /// pointer at +0x18 into the row's vault), as setup's teleporters.py reads them.
    pub(crate) fn world_location(&self, handle: u64) -> Option<(u64, Option<String>)> {
        let Ok(Target::Light { slot, index }) = self.target(handle) else { return None };
        let (row, f) = self.table.field(&slot)?;
        let bytes = match (&f.data, index) {
            (Data::One(b), None) => b.as_slice(),
            (Data::Many(items), Some(i)) => items.get(i)?.as_slice(),
            _ => return None,
        };
        let name = self.table.text(row.vault, be(bytes, 24, 4) as u32).ok().flatten()
            .map(|s| String::from_utf8_lossy(s).into_owned());
        Some((be(bytes, 8, 8), name))
    }

    fn handle(&mut self, t: Target) -> u64 {
        *self.ids.entry(t).or_insert_with(|| {
            self.targets.push(t);
            self.targets.len() as u64
        })
    }

    fn target(&self, handle: u64) -> Result<Target, VmError> {
        handle.checked_sub(1).and_then(|i| self.targets.get(i as usize)).copied()
            .ok_or_else(|| VmError::Runtime(format!("unknown challenge table handle {handle}")))
    }

    /// The type name and raw vault bytes behind a Light userdata (for the bindings); None for NULL.
    pub(crate) fn light(&self, handle: u64) -> Option<(&str, &[u8])> {
        let Ok(Target::Light { slot, index }) = self.target(handle) else { return None };
        let (_, f) = self.table.field(&slot)?;
        let bytes = match (&f.data, index) {
            (Data::One(b), None) => b.as_slice(),
            (Data::Many(items), Some(i)) => items.get(i)?.as_slice(),
            _ => return None,
        };
        Some((&*f.ty, bytes))
    }

    /// b1115 section 2 (`82D9D420`): an array field is an Array userdata even without a value; else nil or the
    /// type's pusher.
    fn read(&mut self, row: RowId, field: u64, lookup: Lookup, heap: &mut Heap) -> Result<Value, VmError> {
        let slot = match lookup {
            Lookup::Undefined => return Ok(Value::Nil),
            Lookup::Unset => None,
            Lookup::Found(s) => Some(s),
        };
        if self.table.def(row, field).is_some_and(|d| d.array) {
            let h = self.handle(Target::Array { slot });
            return Ok(heap.new_userdata(UserdataKind::Array, h));
        }
        match slot {
            Some(s) => self.element(s, None, heap),
            None => Ok(Value::Nil),
        }
    }

    fn element(&mut self, slot: Slot, index: Option<usize>, heap: &mut Heap) -> Result<Value, VmError> {
        let shared;
        let t: &ChallengeTable = match &self.table {
            TableRef::Borrowed(t) => *t,
            TableRef::Shared(a) => {
                shared = a.clone();
                &shared
            }
        };
        let Some((row, f)) = t.field(&slot) else { return Ok(Value::Nil) };
        let Some(kind) = push_kind(&f.ty) else { return Ok(Value::Nil) };
        let b: &[u8] = match (&f.data, index) {
            (Data::One(b), _) => b,
            (Data::Many(items), Some(i)) => match items.get(i) {
                Some(b) => b,
                None if kind == Push::Spectator => return Ok(Value::Userdata(Userdata::light(0))),
                None => return Ok(Value::Nil),
            },
            (Data::Many(_), None) => return Ok(Value::Nil),
        };
        Ok(match kind {
            Push::Float => Value::Num(f32::from_bits(be(b, 0, 4) as u32)),
            Push::Double => Value::Num(f64::from_bits(be(b, 0, 8)) as f32),
            Push::Int(n) => {
                let shift = 64 - 8 * n as u32;
                Value::Num(((be(b, 0, n) << shift) as i64 >> shift) as f32)
            }
            Push::UInt(8) => Value::Num(be(b, 0, 8) as f64 as f32),
            Push::UInt(n) => Value::Num(be(b, 0, n) as f32),
            Push::Bool => Value::Bool(be(b, 0, 1) != 0),
            Push::Char => Value::Str(String::from_utf8_lossy(&[be(b, 0, 1) as u8]).into()),
            Push::Text => match t.text(row.vault, be(b, 0, 4) as u32)? {
                Some(s) => Value::Str(String::from_utf8_lossy(s).into()),
                None => Value::Nil,
            },
            Push::Ref => {
                let h = self.handle(Target::Ref { scope: slot.scope, row: (be(b, 0, 8), be(b, 8, 8)) });
                heap.new_userdata(UserdataKind::RefSpec, h)
            }
            Push::KeyRef(class) => {
                let h = self.handle(Target::Ref { scope: slot.scope, row: (class, be(b, 0, 8)) });
                heap.new_userdata(UserdataKind::RefSpec, h)
            }
            Push::TriggerId => heap.new_userdata(UserdataKind::UInt64, be(b, 8, 8)),
            Push::Spectator | Push::Light => {
                Value::Userdata(Userdata::light(self.handle(Target::Light { slot, index })))
            }
        })
    }

    pub(crate) fn read_index(&mut self, ud: Userdata, key: &Value, heap: &mut Heap) -> Result<Value, VmError> {
        let field = || field_name(key).map(|n| hash(&n)).unwrap_or(0);
        match ud.kind {
            UserdataKind::DataProvider => {
                let f = field();
                match self.table.provider_lookup(ud.handle, f) {
                    Some((row, lookup)) => self.read(row, f, lookup, heap),
                    None => Ok(Value::Nil),
                }
            }
            UserdataKind::RefSpec => {
                let Target::Ref { scope, row } = self.target(ud.handle)? else {
                    return Err(VmError::Runtime("challenge table: RefSpec handle is not a reference".into()));
                };
                let f = field();
                if f == hash("ClassKey") {
                    Ok(heap.new_userdata(UserdataKind::UInt64, row.0))
                } else if f == hash("CollectionKey") {
                    Ok(heap.new_userdata(UserdataKind::UInt64, row.1))
                } else if f == hash("IsDynamic") {
                    Ok(Value::Bool(false))
                } else {
                    let lookup = self.table.lookup(scope, row, f);
                    self.read(row, f, lookup, heap)
                }
            }
            UserdataKind::Array => {
                let Target::Array { slot } = self.target(ud.handle)? else {
                    return Err(VmError::Runtime("challenge table: Array handle is not an array".into()));
                };
                let len = slot.and_then(|s| self.table.field(&s)).map_or(0, |(_, f)| match &f.data {
                    Data::Many(items) => items.len(),
                    Data::One(_) => 0,
                });
                match array_key(key) {
                    ArrayKey::Count => Ok(Value::Num(len as f32)),
                    ArrayKey::Other => Ok(key.clone()),
                    ArrayKey::Index(i) => match slot {
                        Some(s) if i >= 0 => self.element(s, Some(i as usize), heap),
                        Some(s) if self.table.field(&s).is_some_and(|(_, f)| push_kind(&f.ty) == Some(Push::Spectator)) => {
                            Ok(Value::Userdata(Userdata::light(0)))
                        }
                        _ => Ok(Value::Nil),
                    },
                }
            }
            k => Err(VmError::Runtime(format!("challenge table: {k:?} userdata has no fields"))),
        }
    }
}

impl Host for TableReader<'_> {
    fn call(&mut self, name: &str, _args: &[Value], _heap: &mut Heap) -> Result<Vec<Value>, VmError> {
        Err(VmError::UnknownNative(name.into()))
    }

    fn index(&mut self, ud: Userdata, key: &Value, heap: &mut Heap) -> Result<Value, VmError> {
        self.read_index(ud, key, heap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn hx(name: &str) -> String {
        format!("{:016X}", hash(name))
    }

    fn reference(class: &str, key: &str) -> String {
        format!("{}{}{}", hx(class), hx(key), "0".repeat(16))
    }

    fn write_folder(dir: &Path, doc: serde_json::Value, bins: &[u8]) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("data.json"), doc.to_string()).unwrap();
        std::fs::write(dir.join("vaults.bin"), bins).unwrap();
    }

    fn def(ty: &str, array: bool) -> serde_json::Value {
        json!({"type": ty, "array": array, "size": 4, "flags": 4})
    }

    fn val(ty: &str, hex: &str) -> serde_json::Value {
        json!({"type": ty, "hex": hex})
    }

    /// vault 0: "\0race_x\0Hello\0" (race_x at 1, Hello at 8); vault 1: "\0a\0" (a at 1).
    fn sample() -> serde_json::Value {
        let classes = json!({
            hx("ca"): {"layout_size": 0, "static": null, "fields": {
                hx("Name"): def("EA::Reflection::Text", false), hx("Shared"): def("EA::Reflection::Float", false)}},
            hx("cg"): {"layout_size": 4, "static": null, "fields": {
                hx("Title"): def("EA::Reflection::Text", false), hx("Shared"): def("EA::Reflection::Int32", false),
                hx("Unset"): def("EA::Reflection::Float", false), hx("Flag"): def("EA::Reflection::Bool", false),
                hx("Small"): def("EA::Reflection::Int16", false), hx("Lay"): def("EA::Reflection::Float", false),
                hx("Empty"): def("EA::Reflection::Int32", true)}},
            hx("cl"): {"layout_size": 0, "static": null, "fields": {
                hx("Heats"): def("Sk8::Challenge::tRaceHeatDefinition", true),
                hx("Spot"): def("Sk8::Challenge::tTriggerVolumeInstanceID", false),
                hx("Names"): def("EA::Reflection::Text", true), hx("Speech"): def("Sk8::Challenge::tSpeechInfo", false),
                hx("Odd"): def("Sk8::Challenge::tMadeUp", false)}},
            hx("ch"): {"layout_size": 0, "static": null, "fields": {hx("KilledItTime"): def("EA::Reflection::Float", false)}},
        });
        let rows = json!({
            hx("ca"): {hx("race_x"): {"parent": hx("pa"), "vault": 0, "fields": {hx("Name"): val("EA::Reflection::Text", "00000001")}},
                       hx("pa"): {"parent": null, "vault": 0, "fields": {}}},
            hx("cg"): {hx("race_x"): {"parent": hx("pg"), "vault": 0,
                                      "fields": {hx("Title"): val("EA::Reflection::Text", "00000008"),
                                                 hx("Shared"): val("EA::Reflection::Int32", "00000005")},
                                      "layout": {hx("Lay"): val("EA::Reflection::Float", "3F800000")}},
                       hx("pg"): {"parent": null, "vault": 0, "fields": {hx("Flag"): val("EA::Reflection::Bool", "01"),
                                                                       hx("Small"): val("EA::Reflection::Int16", "FFFE")},
                                  "layout": {hx("Unset"): val("EA::Reflection::Float", "40000000")}}},
        });
        let local = json!({
            hx("cl"): {hx("race_x"): {"parent": null, "vault": 1, "fields": {
                hx("Heats"): {"type": "Sk8::Challenge::tRaceHeatDefinition",
                              "items": [reference("ch", "heat_1"), reference("ch", "heat_gone")]},
                hx("Spot"): val("Sk8::Challenge::tTriggerVolumeInstanceID", "00000000000000001122334455667788"),
                hx("Names"): {"type": "EA::Reflection::Text", "items": ["00000001", "00000000"]},
                hx("Speech"): val("Sk8::Challenge::tSpeechInfo", "0102030405060708"),
                hx("Odd"): val("Sk8::Challenge::tMadeUp", "00000000")}}},
            hx("ch"): {hx("heat_1"): {"parent": null, "vault": 1, "fields": {
                hx("KilledItTime"): val("EA::Reflection::Float", "42C80000")}}},
        });
        json!({
            "format": FORMAT, "version": 1, "classes": classes, "rows": rows,
            "challenges": {hx("race_x"): {"name": "race_x",
                "providers": [[hx("ca"), hx("race_x")], [hx("cg"), hx("race_x")], [hx("cl"), hx("race_x")]],
                "rows": local}},
            "missing": [], "vaults": [{"name": "v0", "offset": 0, "size": 14, "sha256": ""},
                                      {"name": "v1", "offset": 14, "size": 3, "sha256": ""}],
            "bins": "vaults.bin",
        })
    }

    const BINS: &[u8] = b"\0race_x\0Hello\0\0a\0";

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("skate-table-{name}-{}", std::process::id()))
    }

    fn get(reader: &mut TableReader, heap: &mut Heap, ud: &Value, key: &str) -> Value {
        let Value::Userdata(u) = ud else { panic!("not userdata: {ud:?}") };
        reader.read_index(*u, &Value::str(key), heap).unwrap()
    }

    fn with_sample(name: &str, test: impl FnOnce(&ChallengeTable, PathBuf)) {
        let dir = temp(name);
        write_folder(&dir, sample(), BINS);
        let table = ChallengeTable::load(std::slice::from_ref(&dir)).unwrap();
        test(&table, dir.clone());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn provider_rule_parents_and_layout() {
        with_sample("rule", |table, _| {
            let mut heap = Heap::new();
            let mut reader = TableReader::new(table);
            let r0 = heap.new_userdata(UserdataKind::DataProvider, table.provider("race_x").unwrap());
            assert_eq!(get(&mut reader, &mut heap, &r0, "Name"), Value::str("race_x"));
            assert_eq!(get(&mut reader, &mut heap, &r0, "Shared"), Value::Nil, "class ca defines it first, unset");
            assert_eq!(get(&mut reader, &mut heap, &r0, "Title"), Value::str("Hello"));
            assert_eq!(get(&mut reader, &mut heap, &r0, "Flag"), Value::Bool(true), "from the parent");
            assert_eq!(get(&mut reader, &mut heap, &r0, "Small"), Value::Num(-2.0));
            assert_eq!(get(&mut reader, &mut heap, &r0, "Lay"), Value::Num(1.0), "own row's layout");
            assert_eq!(get(&mut reader, &mut heap, &r0, "Unset"), Value::Nil, "a parent's layout is not read");
            assert_eq!(get(&mut reader, &mut heap, &r0, "NoSuchField"), Value::Nil);
            let empty = get(&mut reader, &mut heap, &r0, "Empty");
            assert_eq!(get(&mut reader, &mut heap, &empty, "Count"), Value::Num(0.0));
            assert_eq!(get(&mut reader, &mut heap, &empty, "1"), Value::Nil);
            let Value::Userdata(u) = r0 else { unreachable!() };
            assert_eq!(reader.read_index(u, &Value::Bool(true), &mut heap).unwrap(), Value::Nil);
        });
    }

    #[test]
    fn arrays_refspecs_and_handles() {
        with_sample("arrays", |table, _| {
            let mut heap = Heap::new();
            let mut reader = TableReader::new(table);
            let r0 = heap.new_userdata(UserdataKind::DataProvider, hash("race_x"));
            let heats = get(&mut reader, &mut heap, &r0, "Heats");
            assert_eq!(get(&mut reader, &mut heap, &heats, "Count"), Value::Num(2.0));
            let Value::Userdata(h) = heats else { unreachable!() };
            let first = reader.read_index(h, &Value::Num(1.0), &mut heap).unwrap();
            assert!(matches!(first, Value::Userdata(u) if u.kind == UserdataKind::RefSpec));
            let class = get(&mut reader, &mut heap, &first, "ClassKey");
            assert!(matches!(class, Value::Userdata(u) if u.kind == UserdataKind::UInt64 && u.handle == hash("ch")));
            assert!(matches!(get(&mut reader, &mut heap, &first, "CollectionKey"),
                Value::Userdata(u) if u.handle == hash("heat_1")));
            assert_eq!(get(&mut reader, &mut heap, &first, "IsDynamic"), Value::Bool(false));
            assert_eq!(get(&mut reader, &mut heap, &first, "KilledItTime"), Value::Num(100.0));
            let gone = reader.read_index(h, &Value::Num(2.0), &mut heap).unwrap();
            assert_eq!(get(&mut reader, &mut heap, &gone, "KilledItTime"), Value::Nil, "row not in the table");
            assert_eq!(reader.read_index(h, &Value::Num(3.0), &mut heap).unwrap(), Value::Nil);
            assert_eq!(reader.read_index(h, &Value::Num(0.0), &mut heap).unwrap(), Value::Nil);
            assert_eq!(get(&mut reader, &mut heap, &heats, "other"), Value::str("other"));
            let names = get(&mut reader, &mut heap, &r0, "Names");
            assert_eq!(get(&mut reader, &mut heap, &names, "1"), Value::str("a"));
            assert_eq!(get(&mut reader, &mut heap, &names, "2"), Value::Nil, "null text");
            assert!(matches!(get(&mut reader, &mut heap, &r0, "Spot"),
                Value::Userdata(u) if u.kind == UserdataKind::UInt64 && u.handle == 0x1122334455667788));
            let Value::Userdata(speech) = get(&mut reader, &mut heap, &r0, "Speech") else { panic!() };
            assert_eq!(speech.kind, UserdataKind::Light);
            assert_eq!(reader.light(speech.handle), Some(("Sk8::Challenge::tSpeechInfo", &[1u8, 2, 3, 4, 5, 6, 7, 8][..])));
            let n = reader.targets.len();
            get(&mut reader, &mut heap, &r0, "Heats");
            assert_eq!(reader.targets.len(), n, "repeated reads reuse handles");
            let Value::Userdata(u) = r0 else { unreachable!() };
            assert_eq!(reader.read_index(u, &Value::str("Odd"), &mut heap).unwrap(), Value::Nil, "a type with no pusher reads as nil (b1115)");
        });
    }

    #[test]
    fn later_folder_replaces_rows() {
        with_sample("mod", |_, dir| {
            let mut doc = sample();
            let mut row = doc["rows"][hx("cg")][hx("race_x")].clone();
            row["fields"][hx("Title")] = val("EA::Reflection::Text", "00000001");
            doc["rows"] = json!({hx("cg"): {hx("race_x"): row}});
            doc["challenges"] = json!({});
            doc["vaults"] = json!([{"name": "mod", "offset": 0, "size": 8, "sha256": ""}]);
            let modded = temp("mod-2");
            write_folder(&modded, doc, b"\0Modded\0");
            let table = ChallengeTable::load(&[dir, modded.clone()]).unwrap();
            let mut heap = Heap::new();
            let mut reader = TableReader::new(&table);
            let r0 = heap.new_userdata(UserdataKind::DataProvider, hash("race_x"));
            assert_eq!(get(&mut reader, &mut heap, &r0, "Title"), Value::str("Modded"));
            assert_eq!(get(&mut reader, &mut heap, &r0, "Name"), Value::str("race_x"), "first folder's row and vault");
            assert_eq!(get(&mut reader, &mut heap, &r0, "Flag"), Value::Bool(true), "parent from the first folder");
            std::fs::remove_dir_all(&modded).ok();
        });
    }

    #[test]
    fn bad_files_are_errors() {
        let dir = temp("bad");
        let mut doc = sample();
        doc["vaults"][1]["size"] = json!(99);
        write_folder(&dir, doc, BINS);
        assert!(ChallengeTable::load(std::slice::from_ref(&dir)).err().unwrap().contains("past the end"));
        let mut doc = sample();
        doc["format"] = json!("other");
        write_folder(&dir, doc, BINS);
        assert!(ChallengeTable::load(std::slice::from_ref(&dir)).err().unwrap().contains("format other"));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The 198 r0 keys the 41 retail graphs read (research b1115 section 7).
    const R0_KEYS: &[&str] = &[
        "ServiceType", "ServiceDynamicHullUnlockValue", "kActivityID", "UseDemoSponsorCompetitors",
        "SignUpIndicator", "Objectives", "ObjectivesKilledIt", "ObjectivesOwned", "Teams", "IsGVR", "EndTeleport",
        "Title", "ChallengeType", "FreeskateSurvivalType", "FreeskateActivityType", "Competitors", "Location",
        "OTSTriggerBoundary", "RibbonColourNeutral", "RibbonIndicatorNeutral", "RibbonIndicatorOwned",
        "ObjectivesForPlayer", "RibbonColoursPlayers", "RibbonColoursTeams",
        "RaceGateSkipable", "ContestElimination", "IsCoop", "DisableHOM", "AllowPlayerBail", "AllowObjectiveFailure",
        "UseFilmSetupTime", "SpawnOffboard", "CumulativeScoring", "ResetAILinesOnPlayerUseSessionMarker",
        "HighlightKillOnlyInMasterObjective", "AllowAltStartLocation", "AIOnline", "AIAutoBalanceTeams",
        "TurnOnFollowTheLeaderTrail", "UseLineTimer", "ContestPhoto", "AllowSessionMarkersToBeSet",
        "ResetAILinesOnBail", "ResetObjectivesOnPlayerUseSessionMarker", "IsMCZCappingInstance", "UseStaticCameras",
        "ProGoesFirst", "DisableTimeLimitForSinglePlayer", "IsServiceableByUser", "IgnoreInitialTutorialReposition",
        "Persistent",
        "TotalFilmTime", "TimeLimit", "CountdownDelay", "OwnedItHUDDisplayTime", "KilledItHUDDisplayTime",
        "TeamIntroductionDelay", "TimeToWaitBeforeReplay", "FreeskateTolerance", "PrefilmTime", "ScaleFactorScore",
        "FTLMaxFollowDistance", "AudioDefineHighSequenceScoreFraction", "AIScoreMultiplierHard", "ScaleFactorTime",
        "ObjectiveSharedTime", "RaceRefreshTime",
        "FilmTimerLowLimit", "HighlightKillItObjectiveNum", "PlaceHigherToWin", "RaceTrickForTimeMultiplier",
        "OutOfBoundsTime", "AudioDefineChallengeWinLowTime", "KilledItScore", "NumRounds", "FreeskateRequiredTime",
        "FreeskateRequiredPoints", "PointRequirement", "AudioDefineHighMargin", "AudioDefineMediumMargin",
        "AudioDefineSecondsLeftBeforeLastChance", "AudioDefineSecondsLeftBeforeIdle", "AudioDefineLowScore",
        "AudioDefineEpicRunCount", "NumSequencesToEndTurn",
        "ABDListItemLimit",
        "CentralMessageHALIDReturnToChallengeArea", "CentralMessageHALIDChallengeComplete",
        "CentralMessageHALIDTeamIndication", "CentralMessageHALIDChallengeFailed",
        "CentralMessageHALIDBonusObjectiveComplete", "RaceGateGreyIcon", "CentralMessageHALIDNameBailed",
        "CentralMessageHALIDYourTurn", "ModifiedCentralMessageHALIDScoredLow", "ModifiedCentralMessageHALIDOneUpped",
        "ModifiedCentralMessageHALIDBailed", "CentralMessageHALIDRoundOver", "CentralMessageHALIDOutOfTime",
        "CentralMessageHALIDYourTurnTeam", "ModifiedCentralMessageHALIDTimeUp",
        "ModifiedCentralMessageHALIDOutOfBounds", "ModifiedCentralMessageHALIDLineTimerExpired",
        "CentralMessageHALIDNameCopiedTrick", "CentralMessageHALIDSetScore",
        "CentralMessageHALIDNameDidNotTrickValidArea", "CentralMessageHALIDDidNotBeatHighScore",
        "CentralMessageHALIDFinalRound", "CentralMessageHALIDRoundNum", "CentralMessageHALIDNewLeadYou",
        "CentralMessageHALIDNameSetTrick", "CentralMessageHALIDNewLead", "CentralMessageHALIDNameCopyTrickName",
        "CentralMessageHALIDNameHasSetTrickName", "CentralMessageHALIDNameGetsALetter",
        "CentralMessageHALIDNameNotCopyTrick", "CentralMessageHALIDNameRepeatedTrick", "CentralMessageHALIDSpotOwned",
        "TeamNames", "TeleportExitTitles", "MaxMiniMapIcons", "FreeskateAccumulationType", "RaceType",
        "IntroPresentationEvents", "OutroPresentationEvents", "RestartPresentationEvents", "GotoPresentationEvents",
        "ContestRounds",
        "HighlightDefinition", "HighlightBestVoted", "HighlightBestScore", "HOMHighlightGreat", "HOMHighlightGood",
        "HOMHighlightAverage",
        "StartLocation", "TurnBasedWaitingLocation", "TurnBasedAttemptSpawnPoint", "AltStartLocation",
        "OnlineEndCameraLocation", "WaitLocationRotation", "CameraLocations", "StartLocationRotation", "RaceHeats",
        "SkateChallengePaths",
        "AudioPlayerQuitChallenge", "AudioPlayerSucceedChallenge", "AudioPlayerFailedChallenge",
        "AudioLoseTimerExpired", "AudioWipeout", "AudioTimeLimitLowSpeech", "AudioReinforcePlayerOnObjectiveOnFail",
        "AudioPlayerFailedAttemptOneObj", "AudioWonProChallenge", "AudioLostProChallenge", "AudioPlayerLeftChallenge",
        "AudioPlayerWonChallengeLimitedTime", "AudioPlayerNotEnoughPoint", "AudioPhotographerSetupPlayerSpeech",
        "AudioPlayerRestartChallenge", "AudioLineTimerExpired", "AudioPlayerCompleteAnObjective", "AudioBeginReplay",
        "AudioPlayerWonChallenge", "AudioPlayerBailed", "AudioAILandsTrick", "AudioAICommentsOnPlayerLandsTrick",
        "AudioAISlams", "AudioAICommentsOnPlayerSlam", "AudioAICommentsChallengeOver", "FilmReplayStartingSpeech",
        "AudioPhotoPickAShot", "AudioServiceSecurityStart", "AudioServiceCompletedService",
        "AudioAICommentsOnPlayerRepeatingTrick", "AudioAINeedsToSetTrick", "AudioAICommentsOnPlayerToSetTrick",
        "AudioAIFailsToCopy", "AudioAICommentsOnPlayerFailsToCopy",
        "RaceGateGreyRibbon", "RaceFinalGateRibbon", "RaceLegFinishGateRibbon",
        "ChallengeBoundary", "ScoringBoundary", "PhotoChallengeBoundary", "TeleporterTrigger", "FTLEndVolume",
        "TurnBasedStartVolume", "OTSScoringBoundary", "SpotVolumes", "VisualIndicators", "TeleportExitLocation",
        "IntroNIS", "OnlineOutroNIS", "NISFlythroughDefinition", "OutroNIS", "OnlineIntroNIS", "OnlineOutroSoloNIS",
        "Name",
    ];

    /// The retail table resolves the graphs' keys like the exporter's resolver (`SKATE3_CHALLENGE_TABLE` = a folder
    /// with data.json + vaults.bin).
    #[test]
    #[ignore = "needs an exported challenge table (SKATE3_CHALLENGE_TABLE)"]
    fn retail_table_resolves_the_graph_keys() {
        let dir = PathBuf::from(std::env::var("SKATE3_CHALLENGE_TABLE").expect("SKATE3_CHALLENGE_TABLE"));
        let table = ChallengeTable::load(&[dir]).unwrap();
        let mut unique = R0_KEYS.to_vec();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!((R0_KEYS.len(), unique.len()), (198, 198));
        for (name, defined, valued) in [("race_dwtn_01", 194, 47), ("ots_dwtn_02_ol", 194, 40), ("ots_indu_02", 194, 43)] {
            let handle = table.provider(name).unwrap_or_else(|| panic!("no {name}"));
            assert_eq!(table.challenge_name(handle), Some(name));
            let looks: Vec<_> = R0_KEYS.iter().filter_map(|k| table.provider_lookup(handle, hash(k))).collect();
            let found = looks.iter().filter(|(_, l)| matches!(l, Lookup::Found(_))).count();
            println!("{name}: {} defined, {found} with a value", looks.len());
            assert_eq!((looks.len(), found), (defined, valued), "{name}");
            let mut heap = Heap::new();
            let mut reader = TableReader::new(&table);
            let r0 = heap.new_userdata(UserdataKind::DataProvider, handle);
            assert_eq!(get(&mut reader, &mut heap, &r0, "Name"), Value::str(name));
            if name == "race_dwtn_01" {
                let heats = get(&mut reader, &mut heap, &r0, "RaceHeats");
                assert_eq!(get(&mut reader, &mut heap, &heats, "Count"), Value::Num(1.0));
            }
        }
        let mut errors = std::collections::BTreeSet::new();
        let mut heap = Heap::new();
        let mut reader = TableReader::new(&table);
        for &handle in table.challenges.keys() {
            let Value::Userdata(r0) = heap.new_userdata(UserdataKind::DataProvider, handle) else { unreachable!() };
            for k in R0_KEYS {
                match reader.read_index(r0, &Value::str(k), &mut heap) {
                    Err(e) => { errors.insert(format!("{k}: {e}")); }
                    Ok(Value::Userdata(a)) if a.kind == UserdataKind::Array => {
                        if let Err(e) = reader.read_index(a, &Value::Num(1.0), &mut heap) {
                            errors.insert(format!("{k}[1]: {e}"));
                        }
                    }
                    Ok(_) => {}
                }
            }
        }
        println!("element type errors over {} challenges: {errors:?}", table.challenges.len());
    }
}
