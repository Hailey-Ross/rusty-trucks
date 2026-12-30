//! The world script bindings (doc 42 "World scripts", research b1194): Location / Spline transforms from the exported
//! places, and Pedestrian / Vehicle spawns as requests the game carries out. Handles are `uint64_tMetaTable` userdata
//! (retail pushes the params block pointer; ours count up from 1, 0 = a failed spawn). Transforms are opaque: retail
//! pushes an 80-byte userdata with no metatable that no disc chunk reads, so ours is a light userdata indexing
//! `Bindings::transforms`.

use std::collections::BTreeMap;

use super::graph_vm::interp::Host;
use super::graph_vm::value::{Heap, UserdataKind, Value};
use super::graph_vm::VmError;
use super::spline_follow::{DistanceEvents, EndMode, Follower};
use crate::living_world::rng::Rng;

pub type Matrix = [[f32; 4]; 4];

pub const IDENTITY: Matrix = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
/// Spline.GetTransform clamps the distance (a percentage of the whole spline) here (b1194, 82D01D88).
pub const SPLINE_PERCENT_MAX: f32 = 100.0;
/// The in-segment scale 82D01D88 loads from 820D71E8 (0x3C23D70A, dumped 2026-12-29).
pub const SPLINE_T_SCALE: f32 = 0.01;
pub const SEGMENT_FLOATS: usize = 36;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Pedestrian,
    Vehicle,
}

/// What a script asked of the world, in call order (serializable for the authority).
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    Spawn { guid: u64, handle: u64, kind: Kind, model: String, transform: Matrix },
    Unspawn { guid: u64, handle: u64, kind: Kind },
    ShowIndicator { handle: u64, indicator: String, color: String, value: i32 },
    /// Dmo.Spawn (828A65F0): a dynamic prop by name (hashed, 82B73AC0) at the transform.
    SpawnDmo { guid: u64, handle: u64, name: String, transform: Matrix },
    /// Dmo.Unspawn (828A6918): that prop goes; an unknown handle does nothing.
    UnspawnDmo { guid: u64, handle: u64 },
}

/// The exported locators (by name) and splines (by record key, raw 0x90-byte segments), and GetAvailableModel's lists.
#[derive(Clone, Debug, Default)]
pub struct Places {
    pub locators: BTreeMap<String, Matrix>,
    pub splines: BTreeMap<u64, Vec<[f32; SEGMENT_FLOATS]>>,
    pub available: Available,
}

/// GetAvailableModel's lists (828A60E0, research b1197): the `livingworld_entities` rows under the root ("regular" for
/// peds, "vehicles" for cars) whose model is resident.
#[derive(Clone, Debug, Default)]
pub struct Available {
    pub peds: Vec<String>,
    pub vehicles: Vec<String>,
}

/// One manager's pick table (peds, cars): every world step (828A80F8, called by the step 82859E70) resets the counter
/// and fills the 8 words with world RNG draws (slot 2 = 8285C540 -> 82970628); each GetAvailableModel steps the
/// counter first (wrapping after 7) and takes `table[counter] % n` (research b1199, main checked). Ours draws from a
/// seeded generator: the same outcome (uniform picks), a session replays from its seed.
#[derive(Clone, Debug, Default)]
pub struct PickTable {
    pub table: [u32; 8],
    pub counter: u32,
}

impl PickTable {
    pub fn refill(&mut self, rng: &mut Rng) {
        self.counter = 0;
        for w in &mut self.table {
            *w = rng.next_u32();
        }
    }

    pub fn pick<'a>(&mut self, list: &'a [String]) -> Option<&'a str> {
        if list.is_empty() {
            return None;
        }
        self.counter = (self.counter + 1) % 8;
        Some(list[(self.table[self.counter as usize] as usize) % list.len()].as_str())
    }
}

/// The per-world state the bindings keep between calls: handles and GetAvailableModel's counters (peds, vehicles).
#[derive(Clone, Debug, Default)]
pub struct ScriptState {
    pub next_handle: u64,
    /// GetAvailableModel's tables: peds, cars.
    pub picks: [PickTable; 2],
    /// The draws [`ScriptState::refill`] takes; None until seeded (the tables stay as they are).
    pub rng: Option<Rng>,
    /// Spline attach handle -> the follower (Spline.AttachVehicle / AttachPedestrian, research b1196).
    pub followers: BTreeMap<u64, Attached>,
    /// One counter for every instance's distance events (828A7A68).
    pub events: DistanceEvents,
    /// Event id -> (instance guid, attach handle).
    pub event_owner: BTreeMap<u32, (u64, u64)>,
    /// ChallengeTimer countdowns of every instance (hom_dwtn_05) and the instance each belongs to.
    pub timers: super::timers::Timers,
    pub timer_owner: BTreeMap<u32, u64>,
}

/// A follower and what it moves.
#[derive(Clone, Debug)]
pub struct Attached {
    pub guid: u64,
    pub spline: u64,
    pub target: u64,
    pub kind: Kind,
    pub follower: Follower,
    /// A ped's mover speed in m/s (ped +0x172C): [`ATTACH_PED_SPEED`] after Attach, |Start's speed| / 3.6 after Start.
    pub ped_speed: f32,
}

/// AttachPedestrian's walk to the path start, m/s (82060C50, b1196).
pub const ATTACH_PED_SPEED: f32 = 2.0;
/// Start runs a ped's point at this times the script speed, so the point leads the ped (b1196).
pub const PED_POINT_FACTOR: f32 = 2.0;

/// One update's result for the game: where each attached object goes, and the distance events to post.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tick {
    pub poses: Vec<(Kind, u64, Matrix)>,
    /// Every attached ped's mover goal (its follower point) and speed in m/s, by target handle.
    pub ped_goals: Vec<(u64, [f32; 3], f32)>,
    /// (instance guid, event id): the script's splinedistanceevent with `msg.EventId`.
    pub events: Vec<(u64, u32)>,
    /// (instance guid, timer id): the script's timerexpired with `msg.TimerID`.
    pub timers: Vec<(u64, u32)>,
}

impl ScriptState {
    /// The world step's refill of both pick tables (828A80F8).
    pub fn refill(&mut self) {
        if let Some(rng) = self.rng.as_mut() {
            for p in &mut self.picks {
                p.refill(rng);
            }
        }
    }

    /// UpdateFollowers (828A6E30): step every follower one fixed step, then the distance events. A ped's point waits
    /// while the host sets `hold` (the ped is over 2.5 m behind).
    pub fn tick(&mut self, places: &Places) -> Tick {
        let mut out = Tick::default();
        let mut crossed = Vec::new();
        for (handle, a) in &mut self.followers {
            let segments = places.splines.get(&a.spline).map_or(&[][..], Vec::as_slice);
            let was_moving = a.follower.moving;
            a.follower.step(segments);
            if a.kind == Kind::Pedestrian {
                out.ped_goals.push((a.target, a.follower.position, a.ped_speed));
            }
            if was_moving {
                let f = &a.follower;
                let up = [0.0, 1.0, 0.0];
                let fwd = f.direction;
                let right = [up[1] * fwd[2] - up[2] * fwd[1], up[2] * fwd[0] - up[0] * fwd[2], up[0] * fwd[1] - up[1] * fwd[0]];
                let up2 = [fwd[1] * right[2] - fwd[2] * right[1], fwd[2] * right[0] - fwd[0] * right[2], fwd[0] * right[1] - fwd[1] * right[0]];
                let p = f.position;
                out.poses.push((a.kind, a.target, [[right[0], right[1], right[2], 0.0], [up2[0], up2[1], up2[2], 0.0], [fwd[0], fwd[1], fwd[2], 0.0], [p[0], p[1], p[2], 1.0]]));
                crossed.push((*handle, f.distance_last, f.distance, f.forward));
            }
        }
        for (handle, last, now, forward) in crossed {
            for id in self.events.crossed_for(handle, last, now, forward) {
                if let Some(&(guid, _)) = self.event_owner.get(&id) {
                    out.events.push((guid, id));
                }
            }
        }
        for id in self.timers.tick() {
            if let Some(&guid) = self.timer_owner.get(&id.0) {
                out.timers.push((guid, id.0));
            }
        }
        out
    }

    /// Spline.DetachVehicle / DetachPedestrian (828A7898 -> 828A7750): the record and its distance events go; the
    /// object stays where it is (a ped keeps its last goal). An unknown handle does nothing.
    pub fn detach(&mut self, handle: u64) {
        if self.followers.remove(&handle).is_none() {
            return;
        }
        self.events.entries.retain(|e| e.handle != handle);
        self.event_owner.retain(|_, (_, h)| *h != handle);
    }

    /// The instance stopped: its followers and events go.
    pub fn drop_instance(&mut self, guid: u64) {
        self.followers.retain(|_, a| a.guid != guid);
        let gone: Vec<u32> = self.event_owner.iter().filter(|(_, (g, _))| *g == guid).map(|(id, _)| *id).collect();
        for id in gone {
            self.event_owner.remove(&id);
            self.events.entries.retain(|e| e.id != id);
        }
        let timers: Vec<u32> = self.timer_owner.iter().filter(|(_, g)| **g == guid).map(|(id, _)| *id).collect();
        for id in timers {
            self.timer_owner.remove(&id);
            self.timers.remove(super::timers::TimerId(id));
        }
    }
}

impl Available {
    /// The counter steps first (wrapping after 7), then indexes the table; the entry is table[counter] % n.
    pub fn list(&self, kind: Kind) -> &[String] {
        match kind {
            Kind::Pedestrian => &self.peds,
            Kind::Vehicle => &self.vehicles,
        }
    }
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Spline.GetTransform (828A7988 -> 82D01D88, b1194): `d` percent of the spline split evenly over the segments, the
/// segment's cubic A t^3 + B t^2 + C t + D at t = the distance into the segment x 0.01 (820D71E8), so t runs 0 to 1/n
/// over each of n segments, its derivative as forward, rows (up x fwd, fwd x right, fwd, position). At 100 % retail's
/// index is n (one past the list); ours stays on the last segment. A missing or empty spline gives identity rotation and
/// a zero position.
pub fn spline_transform(segments: &[[f32; SEGMENT_FLOATS]], d: f32, forward: bool) -> Matrix {
    if segments.is_empty() {
        return [IDENTITY[0], IDENTITY[1], IDENTITY[2], [0.0, 0.0, 0.0, 1.0]];
    }
    let d = d.abs().min(SPLINE_PERCENT_MAX);
    let length = SPLINE_PERCENT_MAX / segments.len() as f32;
    let index = ((d / length).floor() as usize).min(segments.len() - 1);
    let t = (d - index as f32 * length) * SPLINE_T_SCALE;
    let s = &segments[index];
    let v = |k: usize| [s[k * 4], s[k * 4 + 1], s[k * 4 + 2]];
    let (a, b, c, d0) = (v(0), v(1), v(2), v(3));
    let pos: [f32; 3] = std::array::from_fn(|i| ((a[i] * t + b[i]) * t + c[i]) * t + d0[i]);
    let mut dir: [f32; 3] = std::array::from_fn(|i| (3.0 * a[i] * t + 2.0 * b[i]) * t + c[i]);
    let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    dir = if len > 0.0 { dir.map(|x| x / len) } else { [1.0, 0.0, 0.0] };
    if !forward {
        dir = dir.map(|x| -x);
    }
    let right = cross([0.0, 1.0, 0.0], dir);
    let up = cross(dir, right);
    [[right[0], right[1], right[2], 0.0], [up[0], up[1], up[2], 0.0], [dir[0], dir[1], dir[2], 0.0], [pos[0], pos[1], pos[2], 1.0]]
}

/// The bindings for one instance's command.
pub struct Bindings<'a> {
    pub places: &'a Places,
    pub guid: u64,
    pub state: &'a mut ScriptState,
    pub transforms: Vec<Matrix>,
    pub requests: Vec<Request>,
    pub unported: Vec<String>,
}

impl<'a> Bindings<'a> {
    pub fn new(places: &'a Places, guid: u64, state: &'a mut ScriptState) -> Bindings<'a> {
        Bindings { places, guid, state, transforms: Vec::new(), requests: Vec::new(), unported: Vec::new() }
    }

    fn transform(&mut self, heap: &mut Heap, m: Matrix) -> Value {
        self.transforms.push(m);
        heap.new_userdata(UserdataKind::Light, self.transforms.len() as u64 - 1)
    }

    fn matrix(&self, v: Option<&Value>, name: &str) -> Result<Matrix, VmError> {
        match v {
            Some(Value::Userdata(u)) if u.kind == UserdataKind::Light => {
                self.transforms.get(u.handle as usize).copied().ok_or_else(|| VmError::Runtime(format!("{name}: stale transform")))
            }
            _ => Err(VmError::Runtime(format!("{name}: argument 2 is not a transform"))),
        }
    }

    fn handle(v: Option<&Value>, name: &str) -> Result<u64, VmError> {
        match v {
            Some(Value::Userdata(u)) if u.kind == UserdataKind::UInt64 => Ok(u.handle),
            _ => Err(VmError::Runtime(format!("{name}: argument 1 is not a handle"))),
        }
    }

    fn string(v: Option<&Value>, name: &str, n: usize) -> Result<String, VmError> {
        match v {
            Some(Value::Str(s)) => Ok(s.to_string()),
            Some(Value::Num(x)) => Ok(format!("{x}")),
            _ => Err(VmError::Runtime(format!("{name}: argument {n} is not a string"))),
        }
    }
}

impl Host for Bindings<'_> {
    fn call(&mut self, name: &str, args: &[Value], heap: &mut Heap) -> Result<Vec<Value>, VmError> {
        match name {
            "Location.GetTransform" => {
                let key = Self::string(args.first(), name, 1)?;
                // A missing name: retail's fallback at locsys+0xD0E0, identity at the origin (doc 42 "World scripts").
                let m = self.places.locators.get(&key).copied().unwrap_or(IDENTITY);
                Ok(vec![self.transform(heap, m)])
            }
            "Spline.GetTransform" => {
                let key = Self::handle(args.first(), name)?;
                let d = args.get(1).and_then(Value::to_number).unwrap_or(0.0);
                let forward = args.get(2).map_or(true, |v| matches!(v, Value::Nil) || v.truthy());
                let m = spline_transform(self.places.splines.get(&key).map_or(&[][..], Vec::as_slice), d, forward);
                Ok(vec![self.transform(heap, m)])
            }
            "Pedestrian.Spawn" | "Vehicle.Spawn" => {
                let kind = if name.starts_with('P') { Kind::Pedestrian } else { Kind::Vehicle };
                let model = Self::string(args.first(), name, 1)?;
                let transform = self.matrix(args.get(1), name)?;
                self.state.next_handle += 1;
                let handle = self.state.next_handle;
                self.requests.push(Request::Spawn { guid: self.guid, handle, kind, model, transform });
                Ok(vec![heap.new_userdata(UserdataKind::UInt64, handle)])
            }
            "Pedestrian.Unspawn" | "Vehicle.Unspawn" => {
                let kind = if name.starts_with('P') { Kind::Pedestrian } else { Kind::Vehicle };
                let handle = Self::handle(args.first(), name)?;
                self.requests.push(Request::Unspawn { guid: self.guid, handle, kind });
                Ok(vec![])
            }
            "Dmo.Spawn" => {
                let name = Self::string(args.first(), name, 1)?;
                let transform = self.matrix(args.get(1), "Dmo.Spawn")?;
                self.state.next_handle += 1;
                let handle = self.state.next_handle;
                self.requests.push(Request::SpawnDmo { guid: self.guid, handle, name, transform });
                Ok(vec![heap.new_userdata(UserdataKind::UInt64, handle)])
            }
            "Dmo.Unspawn" => {
                let handle = Self::handle(args.first(), name)?;
                self.requests.push(Request::UnspawnDmo { guid: self.guid, handle });
                Ok(vec![])
            }
            "Spline.AttachVehicle" | "Spline.AttachPedestrian" => {
                let kind = if name.ends_with("Vehicle") { Kind::Vehicle } else { Kind::Pedestrian };
                let spline = Self::handle(args.first(), name)?;
                let target = Self::handle(args.get(1), name).map_err(|_| VmError::Runtime(format!("{name}: argument 2 is not a handle")))?;
                let forward = args.get(2).map_or(true, |v| matches!(v, Value::Nil) || v.truthy());
                let Some(segments) = self.places.splines.get(&spline) else { return Ok(vec![Value::Nil]) };
                self.state.next_handle += 1;
                let handle = self.state.next_handle;
                let follower = Follower::attach(segments, forward);
                self.state.followers.insert(handle, Attached { guid: self.guid, spline, target, kind, follower, ped_speed: ATTACH_PED_SPEED });
                Ok(vec![heap.new_userdata(UserdataKind::UInt64, handle)])
            }
            "Spline.Start" => {
                let handle = Self::handle(args.first(), name)?;
                let kmh = args.get(1).and_then(Value::to_number).unwrap_or(30.0);
                let mode = EndMode::from_start_type(args.get(2).and_then(Value::to_number).unwrap_or(0.0).round() as i64);
                if let Some(a) = self.state.followers.get_mut(&handle) {
                    let segments = self.places.splines.get(&a.spline).map_or(&[][..], Vec::as_slice);
                    if a.kind == Kind::Pedestrian {
                        a.ped_speed = kmh.abs() / 3.6;
                        a.follower.start(segments, kmh * PED_POINT_FACTOR, mode);
                    } else {
                        a.follower.start(segments, kmh, mode);
                    }
                }
                Ok(vec![])
            }
            "Spline.DetachVehicle" | "Spline.DetachPedestrian" => {
                let handle = Self::handle(args.first(), name)?;
                self.state.detach(handle);
                Ok(vec![])
            }
            "Spline.AddDistanceEvent" => {
                let handle = Self::handle(args.first(), name)?;
                let d = args.get(1).and_then(Value::to_number).unwrap_or(0.0);
                let remove = args.get(2).map_or(true, |v| matches!(v, Value::Nil) || v.truthy());
                let id = self.state.events.add_for(handle, d, remove, self.state.followers.contains_key(&handle));
                self.state.event_owner.insert(id, (self.guid, handle));
                Ok(vec![Value::Num(id as f32)])
            }
            "ChallengeTimer.AddCountdownTimer" => {
                let seconds = args.first().and_then(Value::to_number).unwrap_or(0.0);
                let id = self.state.timers.add_countdown(seconds);
                self.state.timer_owner.insert(id.0, self.guid);
                Ok(vec![Value::Num(id.0 as f32)])
            }
            "ChallengeTimer.ResetCountdownTimer" => {
                let id = args.first().and_then(Value::to_number).unwrap_or(0.0) as u32;
                let seconds = args.get(1).and_then(Value::to_number).unwrap_or(0.0);
                if self.state.timer_owner.get(&id) == Some(&self.guid) {
                    self.state.timers.reset(super::timers::TimerId(id), seconds);
                }
                Ok(vec![])
            }
            "ChallengeTimer.RemoveCountdownTimer" => {
                let id = args.first().and_then(Value::to_number).unwrap_or(0.0) as u32;
                if self.state.timer_owner.get(&id) == Some(&self.guid) {
                    self.state.timer_owner.remove(&id);
                    self.state.timers.remove(super::timers::TimerId(id));
                }
                Ok(vec![])
            }
            "Pedestrian.GetAvailableModel" | "Vehicle.GetAvailableModel" => {
                let kind = if name.starts_with('P') { Kind::Pedestrian } else { Kind::Vehicle };
                let i = if kind == Kind::Pedestrian { 0 } else { 1 };
                Ok(vec![match self.state.picks[i].pick(self.places.available.list(kind)) {
                    Some(m) => Value::Str(m.into()),
                    None => Value::Nil,
                }])
            }
            "Pedestrian.ShowVI" | "Vehicle.ShowVI" => {
                let handle = Self::handle(args.first(), name)?;
                let indicator = Self::string(args.get(1), name, 2)?;
                let color = Self::string(args.get(2), name, 3)?;
                let value = args.get(3).and_then(Value::to_number).unwrap_or(0.0) as i32;
                self.requests.push(Request::ShowIndicator { handle, indicator, color, value });
                Ok(vec![])
            }
            _ => {
                if !self.unported.iter().any(|n| n == name) {
                    self.unported.push(name.into());
                }
                Ok(vec![])
            }
        }
    }
}

/// The instance's definition provider (handler param 0) as a table, as 82D00E28 builds it (research b1206): per group,
/// a scalar item (index 0xFFFF) as a field, and the items of one array name as a table with each element at its own
/// index and `Count` = the element count (`p0.Model.Spline[1]`). Values by type (82D00D00, main read 2026-12-29), from the
/// value's high word (big-endian): 0 a boolean (word != 0), 1 a number (the word as a signed int), 2 the whole value as
/// a uint64 handle. NOT RETAIL YET: type 3 (a string through a pointer fixed up at load; no disc instance has one, so
/// the file layout is not known) is left out.
pub fn provider(heap: &mut Heap, parameters: &BTreeMap<String, BTreeMap<String, Vec<(u64, u32)>>>) -> Result<Value, VmError> {
    let root = heap.new_table(0, parameters.len());
    for (group, fields) in parameters {
        let g = heap.new_table(0, fields.len());
        for (field, items) in fields {
            let value = |heap: &mut Heap, value: u64, flags: u32| match flags >> 16 {
                0 => Some(Value::Bool(value >> 32 != 0)),
                1 => Some(Value::Num((value >> 32) as u32 as i32 as f32)),
                2 => Some(heap.new_userdata(UserdataKind::UInt64, value)),
                _ => None,
            };
            if let [(v, flags)] = items.as_slice() {
                if flags & 0xFFFF == 0xFFFF {
                    if let Some(v) = value(heap, *v, *flags) {
                        heap.set_field(g, field, v)?;
                    }
                    continue;
                }
            }
            let list = heap.new_table(0, 1);
            for &(v, flags) in items {
                if let Some(v) = value(heap, v, flags) {
                    heap.set(list, &Value::Num(f32::from((flags & 0xFFFF) as i16)), v)?;
                }
            }
            heap.set_field(list, "Count", Value::Num(items.len() as f32))?;
            heap.set_field(g, field, Value::Table(list))?;
        }
        heap.set_field(root, group, Value::Table(g))?;
    }
    Ok(Value::Table(root))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_builds_arrays_at_their_slots_with_a_count_and_scalars_as_fields() {
        let mut heap = Heap::new();
        let params = BTreeMap::from([("Model".to_owned(), BTreeMap::from([
            ("Spline".to_owned(), vec![(0xA, 0x2_0001), (0xC, 0x2_0004)]),
            ("Flag".to_owned(), vec![(1 << 32, 0xFFFF)]),
            ("Low".to_owned(), vec![(1, 0xFFFF)]),
            ("Speed".to_owned(), vec![(u64::from(-5i32 as u32) << 32, 0x1_FFFF)]),
        ]))]);
        let Value::Table(root) = provider(&mut heap, &params).unwrap() else { panic!("a table") };
        let Value::Table(model) = heap.get(root, &Value::Str("Model".into())).unwrap() else { panic!("Model") };
        let Value::Table(spline) = heap.get(model, &Value::Str("Spline".into())).unwrap() else { panic!("Spline") };
        let handle = |v: Value| match v { Value::Userdata(u) => Some(u.handle), _ => None };
        assert_eq!(handle(heap.get(spline, &Value::Num(1.0)).unwrap()), Some(0xA));
        assert_eq!(handle(heap.get(spline, &Value::Num(4.0)).unwrap()), Some(0xC), "an element sits at its own index");
        assert_eq!(heap.get(spline, &Value::Str("Count".into())).unwrap(), Value::Num(2.0));
        assert_eq!(heap.get(model, &Value::Str("Flag".into())).unwrap(), Value::Bool(true));
        assert_eq!(heap.get(model, &Value::Str("Low".into())).unwrap(), Value::Bool(false));
        assert_eq!(heap.get(model, &Value::Str("Speed".into())).unwrap(), Value::Num(-5.0));
    }

    fn line(from: [f32; 3], to: [f32; 3]) -> [f32; SEGMENT_FLOATS] {
        let mut s = [0.0; SEGMENT_FLOATS];
        for i in 0..3 {
            s[8 + i] = to[i] - from[i];
            s[12 + i] = from[i];
        }
        s[15] = 1.0;
        s
    }

    #[test]
    fn spline_transform_walks_the_segments_by_percent() {
        let segs = [line([0.0, 0.0, 0.0], [10.0, 0.0, 0.0]), line([10.0, 0.0, 0.0], [10.0, 0.0, 10.0])];
        let start = spline_transform(&segs, 0.0, true);
        assert_eq!(start[3], [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(start[2], [1.0, 0.0, 0.0, 0.0], "forward along the first segment");
        assert_eq!(start[0], [0.0, 0.0, -1.0, 0.0], "up x forward");
        let near = |d: f32, want: [f32; 4]| {
            let got = spline_transform(&segs, d, true)[3];
            assert!(got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-4), "{d}: {got:?} vs {want:?}");
        };
        near(25.0, [2.5, 0.0, 0.0, 1.0]);
        near(75.0, [10.0, 0.0, 2.5, 1.0]);
        near(250.0, [10.0, 0.0, 5.0, 1.0]);
        near(-25.0, [2.5, 0.0, 0.0, 1.0]);
        assert_eq!(spline_transform(&segs, 0.0, false)[2], [-1.0, 0.0, 0.0, 0.0]);
        assert_eq!(spline_transform(&[], 50.0, true)[3], [0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn spawns_return_handles_and_queue_requests() {
        let mut places = Places::default();
        let mut at = IDENTITY;
        at[3] = [1.0, 2.0, 3.0, 1.0];
        places.locators.insert("spot".into(), at);
        let mut state = ScriptState::default();
        let mut heap = Heap::new();
        let mut b = Bindings::new(&places, 7, &mut state);
        let t = b.call("Location.GetTransform", &[Value::Str("spot".into())], &mut heap).unwrap();
        let h = b.call("Pedestrian.Spawn", &[Value::Str("female_granny_2".into()), t[0].clone()], &mut heap).unwrap();
        assert!(matches!(h[0], Value::Userdata(u) if u.kind == UserdataKind::UInt64 && u.handle == 1));
        b.call("Pedestrian.ShowVI", &[h[0].clone(), Value::Str("arrow_small".into()), Value::Str("default".into()), Value::Num(4.0)], &mut heap).unwrap();
        b.call("Pedestrian.Unspawn", &[h[0].clone()], &mut heap).unwrap();
        assert!(b.call("Pedestrian.Spawn", &[Value::Str("x".into()), Value::Num(1.0)], &mut heap).is_err());
        b.call("Pedestrian.Detach", &[], &mut heap).unwrap();
        assert_eq!(b.unported, ["Pedestrian.Detach"]);
        assert_eq!(b.requests, vec![
            Request::Spawn { guid: 7, handle: 1, kind: Kind::Pedestrian, model: "female_granny_2".into(), transform: at },
            Request::ShowIndicator { handle: 1, indicator: "arrow_small".into(), color: "default".into(), value: 4 },
            Request::Unspawn { guid: 7, handle: 1, kind: Kind::Pedestrian },
        ]);
    }

    #[test]
    fn get_available_model_steps_the_counter_then_reads_the_table_each_step_refills() {
        let peds: Vec<String> = vec!["a".into(), "b".into(), "c".into()];
        let mut p = PickTable::default();
        assert_eq!(p.pick(&[]), None);
        p.table = [0, 1, 2, 3, 4, 5, 6, 7];
        p.counter = 0;
        let got: Vec<_> = (0..8).map(|_| p.pick(&peds).unwrap().to_string()).collect();
        assert_eq!(got, ["b", "c", "a", "b", "c", "a", "b", "a"], "the first call reads slot 1, the eighth wraps to slot 0");
        let mut state = ScriptState { rng: Some(Rng::new(5)), ..Default::default() };
        state.picks[0].counter = 3;
        state.refill();
        assert_eq!(state.picks[0].counter, 0, "the step resets the counter");
        assert_ne!(state.picks[0].table, state.picks[1].table, "each manager draws its own 8 words");
        let mut many = std::collections::BTreeSet::new();
        for _ in 0..20 {
            state.refill();
            for _ in 0..8 {
                many.insert(state.picks[0].pick(&peds).unwrap().to_string());
            }
        }
        assert_eq!(many.len(), 3, "random draws reach every row");
    }

    #[test]
    fn a_started_follower_moves_its_vehicle_and_posts_distance_events() {
        let mut places = Places::default();
        places.splines.insert(0xAB, vec![line([0.0; 3], [10.0, 0.0, 0.0])]);
        let mut state = ScriptState::default();
        let mut heap = Heap::new();
        let (spline, car, attach) = {
            let mut b = Bindings::new(&places, 7, &mut state);
            let spline = heap.new_userdata(UserdataKind::UInt64, 0xAB);
            b.transforms.push(IDENTITY);
            let at = heap.new_userdata(UserdataKind::Light, 0);
            let car = b.call("Vehicle.Spawn", &[Value::Str("suv01".into()), at], &mut heap).unwrap()[0].clone();
            let attach = b.call("Spline.AttachVehicle", &[spline.clone(), car.clone()], &mut heap).unwrap()[0].clone();
            b.call("Spline.Start", &[attach.clone(), Value::Num(36.0), Value::Num(0.0)], &mut heap).unwrap();
            let id = b.call("Spline.AddDistanceEvent", &[attach.clone(), Value::Num(150.0)], &mut heap).unwrap();
            assert_eq!(id, [Value::Num(0.0)]);
            let missing = heap.new_userdata(UserdataKind::UInt64, 0xCD);
            assert_eq!(b.call("Spline.AttachVehicle", &[missing, car.clone()], &mut heap).unwrap(), [Value::Nil]);
            (spline, car, attach)
        };
        let _ = (spline, attach);
        let Value::Userdata(car) = car else { panic!() };
        let first = state.tick(&places);
        assert_eq!(first.poses.len(), 1);
        assert_eq!((first.poses[0].0, first.poses[0].1), (Kind::Vehicle, car.handle));
        assert!((first.poses[0].2[3][0] - 10.0 / 60.0).abs() < 1e-3, "{:?}", first.poses[0].2[3]);
        let mut fired = Vec::new();
        for _ in 0..120 {
            fired.extend(state.tick(&places).events);
        }
        assert_eq!(fired, [(7, 0)], "the 99.999 event fires once, at the end");
        assert!(state.tick(&places).poses.is_empty(), "stopped at the end");
        state.drop_instance(7);
        assert!(state.followers.is_empty() && state.events.entries.is_empty());
    }

    #[test]
    fn script_countdowns_expire_to_their_instance_and_go_with_it() {
        let places = Places::default();
        let mut state = ScriptState::default();
        let mut heap = Heap::new();
        let id = Bindings::new(&places, 7, &mut state)
            .call("ChallengeTimer.AddCountdownTimer", &[Value::Num(1.0 / 60.0)], &mut heap).unwrap()[0].to_number().unwrap() as u32;
        Bindings::new(&places, 8, &mut state).call("ChallengeTimer.RemoveCountdownTimer", &[Value::Num(id as f32)], &mut heap).unwrap();
        assert!(state.tick(&places).timers.is_empty());
        assert_eq!(state.tick(&places).timers, vec![(7, id)]);
        Bindings::new(&places, 7, &mut state)
            .call("ChallengeTimer.ResetCountdownTimer", &[Value::Num(id as f32), Value::Num(1.0)], &mut heap).unwrap();
        assert_eq!(state.timers.remaining(super::super::timers::TimerId(id)), Some(60));
        state.drop_instance(7);
        assert!(state.timer_owner.is_empty() && state.timers.remaining(super::super::timers::TimerId(id)).is_none());
    }

    #[test]
    fn a_ped_walks_to_the_path_start_then_at_the_script_speed_behind_a_point_at_twice_it() {
        let mut places = Places::default();
        places.splines.insert(0xAB, vec![line([4.0, 0.0, 0.0], [104.0, 0.0, 0.0])]);
        let mut state = ScriptState::default();
        let mut heap = Heap::new();
        let (ped, attach) = {
            let mut b = Bindings::new(&places, 7, &mut state);
            let spline = heap.new_userdata(UserdataKind::UInt64, 0xAB);
            b.transforms.push(IDENTITY);
            let at = heap.new_userdata(UserdataKind::Light, 0);
            let ped = b.call("Pedestrian.Spawn", &[Value::Str("adult_female01".into()), at], &mut heap).unwrap()[0].clone();
            let attach = b.call("Spline.AttachPedestrian", &[spline, ped.clone()], &mut heap).unwrap()[0].clone();
            (ped, attach)
        };
        let Value::Userdata(p) = ped else { panic!() };
        let t = state.tick(&places);
        assert!(t.poses.is_empty(), "attached, not started: the point stays");
        assert_eq!(t.ped_goals, [(p.handle, [4.0, 0.0, 0.0], ATTACH_PED_SPEED)], "the ped walks to the path start");
        Bindings::new(&places, 7, &mut state).call("Spline.Start", &[attach, Value::Num(7.2), Value::Num(0.0)], &mut heap).unwrap();
        let t = state.tick(&places);
        let (_, at, speed) = t.ped_goals[0];
        assert!((speed - 2.0).abs() < 1e-5, "7.2 km/h = 2 m/s");
        assert!((at[0] - (4.0 + 4.0 / 60.0)).abs() < 1e-3, "the point moves at twice that: {at:?}");
    }

    #[test]
    fn detach_drops_the_follower_and_its_events_and_the_car_stays() {
        let mut places = Places::default();
        places.splines.insert(0xAB, vec![line([0.0; 3], [10.0, 0.0, 0.0])]);
        let mut state = ScriptState::default();
        let mut heap = Heap::new();
        let mut b = Bindings::new(&places, 7, &mut state);
        let spline = heap.new_userdata(UserdataKind::UInt64, 0xAB);
        b.transforms.push(IDENTITY);
        let at = heap.new_userdata(UserdataKind::Light, 0);
        let car = b.call("Vehicle.Spawn", &[Value::Str("suv01".into()), at], &mut heap).unwrap()[0].clone();
        let attach = b.call("Spline.AttachVehicle", &[spline, car], &mut heap).unwrap()[0].clone();
        b.call("Spline.Start", &[attach.clone(), Value::Num(36.0), Value::Num(0.0)], &mut heap).unwrap();
        b.call("Spline.AddDistanceEvent", &[attach.clone(), Value::Num(50.0)], &mut heap).unwrap();
        b.call("Spline.DetachVehicle", &[attach.clone()], &mut heap).unwrap();
        b.call("Spline.DetachVehicle", &[attach], &mut heap).unwrap();
        assert!(b.unported.is_empty());
        assert!(state.followers.is_empty() && state.events.entries.is_empty() && state.event_owner.is_empty());
        assert_eq!(state.tick(&places), Tick::default(), "nothing moves the car any more");
    }

    #[test]
    fn dmo_spawn_and_unspawn_post_requests_with_a_handle() {
        let mut places = Places::default();
        places.locators.insert("Pylon_DMO_1003".into(), IDENTITY);
        let mut state = ScriptState::default();
        let mut heap = Heap::new();
        let mut b = Bindings::new(&places, 7, &mut state);
        let at = b.call("Location.GetTransform", &[Value::Str("Pylon_DMO_1003".into())], &mut heap).unwrap()[0].clone();
        let h = b.call("Dmo.Spawn", &[Value::Str("pylon_dmo".into()), at], &mut heap).unwrap()[0].clone();
        b.call("Dmo.Unspawn", &[h], &mut heap).unwrap();
        assert!(b.unported.is_empty());
        assert_eq!(
            b.requests,
            [Request::SpawnDmo { guid: 7, handle: 1, name: "pylon_dmo".into(), transform: IDENTITY }, Request::UnspawnDmo { guid: 7, handle: 1 }]
        );
    }
}
