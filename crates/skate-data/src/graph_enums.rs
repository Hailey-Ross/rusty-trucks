//! The enum tables the retail challenge state graphs read as Lua globals (`Contest.eContestType.Air_Spin`), from an
//! unpacked retail executable, written by setup as `assets/private/challenge_graphs/enums.json`
//! (`skate3rust --extract-graph-enums`; research b1116, doc 42 "Challenge state graphs as data").
//!
//! Retail registers each library with one registrar call (r4 = library name, r7 = a row table of 16-byte rows
//! {kind, name, value, 0}, ended by a null name). Kind 3 rows point at a pusher: straight-line code that pushes each
//! entry name (`pushlstring(r4 = name, r5 = length)`), stores an `lfs` float constant at the stack top and sets it
//! (a few non-enum tables such as `Broadcasters.Ports` push a second string as the value instead).
//! Everything is located by content, never by a fixed address: the row tables by their rows, the registrar as the
//! call target most of the table loads lead to, the library names from r4 at those calls. Kind 1 rows (number
//! constants, the f32 at +12) go to `constants`; kind 2 rows (C functions) are skipped.
//!
//! No game data lives in this module: the JSON is produced from the user's disc.
use crate::xex::XexImage;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub const FORMAT: &str = "skate3rust.challenge-graph-enums";
pub const VERSION: u32 = 1;
const ROW: u32 = 16;
const BLR: u32 = 0x4e80_0020;
const MFLR_R12: u32 = 0x7d88_02a6;
/// Instructions after a `r7` table load searched for the registrar call.
const CALL_WINDOW: u32 = 12;
/// Instructions walked back from a registrar call to the function start.
const FUNCTION_LIMIT: u32 = 1024;
/// Instructions a pusher may run before it must end.
const PUSHER_LIMIT: u32 = 8192;
const VOLATILE: [usize; 11] = [0, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
/// Floating-point registers a call may change (f14..f31 are preserved).
const VOLATILE_FPRS: usize = 14;

type Library = BTreeMap<String, BTreeMap<String, Entry>>;

/// A table entry's value: an `lfs` constant, or a second `pushlstring` (string tables such as `Broadcasters.Ports`).
#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    Number(f32),
    Text(String),
}

#[derive(Debug, Default, PartialEq)]
pub struct GraphEnums {
    /// Library -> enum -> entry -> value.
    pub libraries: BTreeMap<String, Library>,
    /// Library -> number constant (kind 1 rows) -> value.
    pub constants: BTreeMap<String, BTreeMap<String, f32>>,
}

fn number(v: f32) -> Value {
    if v.fract() == 0.0 && v.abs() < 2f32.powi(53) {
        Value::from(v as i64)
    } else {
        // The f32's shortest decimal form, not its widened f64 digits.
        Value::from(format!("{v}").parse::<f64>().unwrap_or(v as f64))
    }
}

impl GraphEnums {
    pub fn to_json(&self) -> String {
        let entry = |e: &Entry| match e {
            Entry::Number(v) => number(*v),
            Entry::Text(t) => Value::from(t.as_str()),
        };
        let table = |t: &BTreeMap<String, Entry>| Value::Object(t.iter().map(|(k, v)| (k.clone(), entry(v))).collect::<Map<_, _>>());
        let libraries: Map<String, Value> = self
            .libraries
            .iter()
            .map(|(lib, enums)| (lib.clone(), Value::Object(enums.iter().map(|(e, t)| (e.clone(), table(t))).collect())))
            .collect();
        let constants: Map<String, Value> = self
            .constants
            .iter()
            .map(|(lib, t)| (lib.clone(), Value::Object(t.iter().map(|(k, v)| (k.clone(), number(*v))).collect())))
            .collect();
        let mut root = Map::new();
        root.insert("format".into(), FORMAT.into());
        root.insert("version".into(), VERSION.into());
        root.insert("libraries".into(), Value::Object(libraries));
        root.insert("constants".into(), Value::Object(constants));
        let mut text = serde_json::to_string_pretty(&Value::Object(root)).expect("graph enums serialize");
        text.push('\n');
        text
    }
}

struct Image<'a> {
    base: u32,
    bytes: &'a [u8],
}

impl Image<'_> {
    fn word(&self, address: u32) -> Option<u32> {
        let at = address.checked_sub(self.base)? as usize;
        self.bytes.get(at..at.checked_add(4)?).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn code(&self, address: u32) -> bool {
        address % 4 == 0 && self.word(address).is_some()
    }
    /// A NUL-terminated Lua identifier.
    fn name(&self, address: u32) -> Option<String> {
        let at = address.checked_sub(self.base)? as usize;
        let tail = self.bytes.get(at..)?;
        let end = tail.iter().take(128).position(|b| *b == 0)?;
        let text = &tail[..end];
        (!text.is_empty() && text.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_'))
            .then(|| String::from_utf8_lossy(text).into_owned())
    }
    /// `len` printable ASCII bytes followed by a NUL (a `pushlstring` argument pair).
    fn text(&self, address: u32, len: u32) -> Option<String> {
        let at = address.checked_sub(self.base)? as usize;
        let bytes = self.bytes.get(at..at.checked_add(len as usize + 1)?)?;
        let (text, nul) = bytes.split_at(len as usize);
        (nul == [0] && text.iter().all(|b| (0x20..0x7f).contains(b))).then(|| String::from_utf8_lossy(text).into_owned())
    }
    fn float(&self, address: u32) -> Option<f32> {
        self.word(address).map(f32::from_bits).filter(|v| v.is_finite())
    }
    /// A row table row: (kind, name, word +8, word +12).
    fn row(&self, at: u32) -> Option<(u32, String, u32, u32)> {
        let kind = self.word(at)?;
        let name = self.name(self.word(at + 4)?)?;
        let (value, last) = (self.word(at + 8)?, self.word(at + 12)?);
        match kind {
            1 => Some((kind, name, value, last)),
            2 | 3 if self.code(value) && last == 0 => Some((kind, name, value, last)),
            _ => None,
        }
    }
}

fn simm(w: u32) -> u32 {
    (w & 0xffff) as u16 as i16 as i32 as u32
}

fn branch_target(w: u32, at: u32) -> u32 {
    let offset = ((w & 0x03ff_fffc) << 6) as i32 >> 6;
    at.wrapping_add(offset as u32)
}

enum Event {
    /// A call: the register file at the call.
    Call([Option<u32>; 32]),
    /// `stfs` of a floating-point register loaded from this address (None = not from an `lfs` the walk saw).
    StoreFloat(Option<u32>),
}

/// Walks straight-line code from `start`, tracking `lis` / `addi` / `ori` / `mr` and `lfs` addresses. Ends at `blr`,
/// an unconditional `b`, or `stop`. `strict` rejects conditional and register branches (pushers have none).
fn walk(img: &Image, start: u32, stop: Option<u32>, limit: u32, strict: bool, mut event: impl FnMut(Event) -> Result<(), String>) -> Result<[Option<u32>; 32], String> {
    let mut regs: [Option<u32>; 32] = [None; 32];
    let mut fprs: [Option<u32>; 32] = [None; 32];
    for k in 0..limit {
        let at = start + k * 4;
        if Some(at) == stop {
            return Ok(regs);
        }
        let w = img.word(at).ok_or_else(|| format!("code at 0x{at:08X} leaves the image"))?;
        if w == BLR {
            return Ok(regs);
        }
        let (op, rd, ra, rb) = (w >> 26, ((w >> 21) & 31) as usize, ((w >> 16) & 31) as usize, ((w >> 11) & 31) as usize);
        let base = |regs: &[Option<u32>; 32]| if ra == 0 { Some(0) } else { regs[ra] };
        match op {
            14 => regs[rd] = base(&regs).map(|v| v.wrapping_add(simm(w))),
            15 => regs[rd] = base(&regs).map(|v| v.wrapping_add(simm(w) << 16)),
            24 => regs[ra] = regs[rd].map(|v| v | (w & 0xffff)),
            25 => regs[ra] = regs[rd].map(|v| v | ((w & 0xffff) << 16)),
            48 => fprs[rd] = base(&regs).map(|v| v.wrapping_add(simm(w))),
            52 => event(Event::StoreFloat(fprs[rd]))?,
            18 => {
                if w & 1 == 1 {
                    event(Event::Call(regs))?;
                    for r in VOLATILE {
                        regs[r] = None;
                    }
                    fprs[..VOLATILE_FPRS].fill(None);
                } else {
                    return Ok(regs);
                }
            }
            16 | 19 if strict && w != BLR => {
                return Err(format!("unexpected branch 0x{w:08X} at 0x{at:08X}"));
            }
            16 | 19 => {
                if w & 1 == 1 {
                    for r in VOLATILE {
                        regs[r] = None;
                    }
                    fprs[..VOLATILE_FPRS].fill(None);
                }
            }
            // Stores, compares, traps, floating point and vector: no general register written.
            10 | 11 | 3 | 4 | 36..=39 | 44 | 45 | 47 | 49..=51 | 53..=55 | 59 | 62 | 63 => {
                if matches!(op, 49 | 50 | 51) {
                    fprs[rd] = None;
                }
                // Update forms write the base register.
                if matches!(op, 37 | 39 | 45 | 53 | 55) {
                    regs[ra] = None;
                }
            }
            20 | 21 | 23 | 26..=30 => regs[ra] = None,
            31 => match (w >> 1) & 1023 {
                444 if rd == rb => regs[ra] = regs[rd],
                28 | 60 | 124 | 284 | 316 | 412 | 444 | 476 | 24 | 536 | 792 | 824 | 26 | 922 | 954 | 986 | 27 | 539 | 794 | 58 => regs[ra] = None,
                0 | 32 | 144 | 467 | 149 | 151 | 181 | 183 | 215 | 247 | 407 | 439 | 661 | 663 | 695 | 727 | 759 | 918 | 983 => {}
                // lfsx / lfsux / lfdx / lfdux and friends write a floating-point register.
                535 | 567 | 599 | 631 => fprs[rd] = None,
                _ => regs[rd] = None,
            },
            _ => regs[rd] = None,
        }
    }
    Err(format!("code at 0x{start:08X} runs past {limit} instructions"))
}

/// Every row table (start -> rows), found through its kind 3 rows.
fn row_tables(img: &Image) -> BTreeMap<u32, Vec<(u32, String, u32, u32)>> {
    let mut tables = BTreeMap::new();
    let words = img.bytes.len() as u32 / 4;
    for i in 0..words {
        let at = img.base + i * 4;
        if img.word(at) != Some(3) || img.row(at).is_none_or(|r| r.0 != 3) {
            continue;
        }
        let mut start = at;
        while start >= img.base + ROW && img.row(start - ROW).is_some() {
            start -= ROW;
        }
        if tables.contains_key(&start) {
            continue;
        }
        let rows: Vec<_> = (0..).map_while(|k| img.row(start + k * ROW)).collect();
        // The table ends with a null name.
        if img.word(start + rows.len() as u32 * ROW + 4) == Some(0) {
            tables.insert(start, rows);
        }
    }
    tables
}

/// Where a function containing `at` starts: its `mflr r12`, or the word after a `blr`, an unconditional `b` or padding.
fn function_start(img: &Image, at: u32) -> u32 {
    let mut start = at;
    for _ in 0..FUNCTION_LIMIT {
        if img.word(start) == Some(MFLR_R12) {
            return start;
        }
        match img.word(start.wrapping_sub(4)) {
            None | Some(0) | Some(BLR) => return start,
            Some(w) if w >> 26 == 18 && w & 3 == 0 => return start,
            _ => start -= 4,
        }
    }
    start
}

/// (library name, table) per registrar call, and the registrar's address.
fn libraries(img: &Image, tables: &BTreeMap<u32, Vec<(u32, String, u32, u32)>>) -> Result<(u32, Vec<(String, u32)>), String> {
    let lows: BTreeSet<u32> = tables.keys().map(|t| t & 0xffff).collect();
    let mut calls: Vec<(u32, u32, Option<u32>)> = Vec::new();
    let words = img.bytes.len() as u32 / 4;
    for i in 0..words {
        let at = img.base + i * 4;
        let w = img.word(at).unwrap_or(0);
        // addi r7, rX, lo with lo the low half of a table address.
        if w >> 26 != 14 || (w >> 21) & 31 != 7 || (w >> 16) & 31 == 0 || !lows.contains(&(w & 0xffff)) {
            continue;
        }
        let Some((call, target)) = (1..=CALL_WINDOW).find_map(|k| {
            let site = at + k * 4;
            img.word(site).filter(|v| v >> 26 == 18).map(|v| (site, branch_target(v, site)))
        }) else {
            continue;
        };
        let mut regs = [None; 32];
        if let Ok(r) = walk(img, function_start(img, at), Some(call), FUNCTION_LIMIT * 2, false, |_| Ok(())) {
            regs = r;
        }
        if let Some(table) = regs[7].filter(|t| tables.contains_key(t)) {
            calls.push((target, table, regs[4]));
        }
    }
    let mut counts: HashMap<u32, usize> = HashMap::new();
    for (target, _, _) in &calls {
        *counts.entry(*target).or_default() += 1;
    }
    let registrar = counts
        .iter()
        .max_by_key(|(target, n)| (**n, std::cmp::Reverse(**target)))
        .map(|(t, _)| *t)
        .ok_or("no library registrar found (no row table is loaded into r7 before a call)")?;
    let mut found: BTreeSet<(String, u32)> = BTreeSet::new();
    for (target, table, name) in calls {
        if target == registrar {
            if let Some(name) = name.and_then(|p| img.name(p)) {
                found.insert((name, table));
            }
        }
    }
    Ok((registrar, found.into_iter().collect()))
}

/// One kind 3 row's entries: name from each `pushlstring(r4, r5)` (r4 a string of length r5), value from the next
/// `stfs` of an `lfs` constant, or from a second `pushlstring` (a string value).
fn pusher(img: &Image, function: u32) -> Result<Vec<(String, Entry)>, String> {
    let mut entries = Vec::new();
    let mut pending: Option<String> = None;
    walk(img, function, None, PUSHER_LIMIT, true, |event| {
        match event {
            Event::Call(regs) => {
                if let Some(text) = regs[4].zip(regs[5]).and_then(|(p, len)| img.text(p, len)) {
                    match pending.take() {
                        Some(name) => entries.push((name, Entry::Text(text))),
                        None => pending = Some(text),
                    }
                }
            }
            Event::StoreFloat(address) => {
                let name = pending.take().ok_or("a value is stored before any entry name")?;
                let value = address
                    .and_then(|a| img.float(a))
                    .ok_or_else(|| format!("entry {name}: the value is not an lfs constant"))?;
                entries.push((name, Entry::Number(value)));
            }
        }
        Ok(())
    })
    .map_err(|e| format!("pusher 0x{function:08X}: {e}"))?;
    if let Some(name) = pending {
        return Err(format!("pusher 0x{function:08X}: entry {name} has no value"));
    }
    if entries.is_empty() {
        return Err(format!("pusher 0x{function:08X}: no entries"));
    }
    Ok(entries)
}

/// The tables from an image mapped at `base`.
pub fn extract_image(base: u32, bytes: &[u8]) -> Result<GraphEnums, String> {
    let img = Image { base, bytes };
    let tables = row_tables(&img);
    if tables.is_empty() {
        return Err("no Lua library row tables found".into());
    }
    let (_, libraries) = libraries(&img, &tables)?;
    if libraries.is_empty() {
        return Err("no Lua library registrations found".into());
    }
    let mut out = GraphEnums::default();
    for (library, table) in libraries {
        for (kind, name, value, last) in &tables[&table] {
            match kind {
                3 => {
                    let entries = pusher(&img, *value).map_err(|e| format!("{library}.{name}: {e}"))?;
                    let target = out.libraries.entry(library.clone()).or_default().entry(name.clone()).or_default();
                    for (entry, value) in entries {
                        match target.insert(entry.clone(), value.clone()) {
                            Some(old) if old != value => {
                                return Err(format!("{library}.{name}.{entry}: two values ({old:?} and {value:?})"));
                            }
                            _ => {}
                        }
                    }
                }
                1 => {
                    if let Some(v) = Some(f32::from_bits(*last)).filter(|v| v.is_finite()) {
                        out.constants.entry(library.clone()).or_default().insert(name.clone(), v);
                    }
                }
                _ => {}
            }
        }
    }
    Ok(out)
}

pub fn extract(image: &XexImage) -> Result<GraphEnums, String> {
    extract_image(image.base_address, &image.image)
}

/// Unpacks `xex`, extracts the tables and returns the JSON.
pub fn json_from_xex(xex: &[u8]) -> Result<String, String> {
    let image = XexImage::parse(xex)?;
    Ok(extract(&image)?.to_json())
}

#[cfg(test)]
mod tests;
