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

pub type Matrix = [[f32; 4]; 4];

pub const IDENTITY: Matrix = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
/// Spline.GetTransform clamps the distance (a percentage of the whole spline) here (b1194, 82D01D88).
pub const SPLINE_PERCENT_MAX: f32 = 100.0;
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
}

/// The exported locators (by name) and splines (by record key, raw 0x90-byte segments), and GetAvailableModel's lists.
#[derive(Clone, Debug, Default)]
pub struct Places {
    pub locators: BTreeMap<String, Matrix>,
    pub splines: BTreeMap<u64, Vec<[f32; SEGMENT_FLOATS]>>,
    pub available: Available,
}

/// GetAvailableModel (828A60E0, research b1197): the `livingworld_entities` rows under the root ("regular" for peds,
/// "vehicles" for cars) whose model is resident, and the pick table. Retail's constructor zeroes the table and nothing
/// in the manager writes it, so every call returns the list's first entry; a mod can fill it.
#[derive(Clone, Debug, Default)]
pub struct Available {
    pub peds: Vec<String>,
    pub vehicles: Vec<String>,
    pub table: [u32; 8],
}

/// The per-world state the bindings keep between calls: handles and GetAvailableModel's counters (peds, vehicles).
#[derive(Clone, Debug, Default)]
pub struct ScriptState {
    pub next_handle: u64,
    pub counters: [u32; 2],
    /// Spline attach handle -> the follower (Spline.AttachVehicle / AttachPedestrian, research b1196).
    pub followers: BTreeMap<u64, Attached>,
    /// One counter for every instance's distance events (828A7A68).
    pub events: DistanceEvents,
    /// Event id -> (instance guid, attach handle).
    pub event_owner: BTreeMap<u32, (u64, u64)>,
}

/// A follower and what it moves.
#[derive(Clone, Debug)]
pub struct Attached {
    pub guid: u64,
    pub spline: u64,
    pub target: u64,
    pub kind: Kind,
    pub follower: Follower,
}

/// One update's result for the game: where each attached object goes, and the distance events to post.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tick {
    pub poses: Vec<(Kind, u64, Matrix)>,
    /// (instance guid, event id): the script's splinedistanceevent with `msg.EventId`.
    pub events: Vec<(u64, u32)>,
}

impl ScriptState {
    /// UpdateFollowers (828A6E30): step every follower one fixed step, then the distance events. NOT RETAIL YET: a
    /// ped's follower point does not wait for the ped (retail holds it while the ped is over 2.5 m behind).
    pub fn tick(&mut self, places: &Places) -> Tick {
        let mut out = Tick::default();
        let mut crossed = Vec::new();
        for (handle, a) in &mut self.followers {
            let segments = places.splines.get(&a.spline).map_or(&[][..], Vec::as_slice);
            let was_moving = a.follower.moving;
            a.follower.step(segments);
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
        out
    }

    /// The instance stopped: its followers and events go.
    pub fn drop_instance(&mut self, guid: u64) {
        self.followers.retain(|_, a| a.guid != guid);
        let gone: Vec<u32> = self.event_owner.iter().filter(|(_, (g, _))| *g == guid).map(|(id, _)| *id).collect();
        for id in gone {
            self.event_owner.remove(&id);
            self.events.entries.retain(|e| e.id != id);
        }
    }
}

impl Available {
    /// The counter steps first (wrapping after 7), then indexes the table; the entry is table[counter] % n.
    pub fn pick(&self, kind: Kind, counters: &mut [u32; 2]) -> Option<&str> {
        let (list, c) = match kind {
            Kind::Pedestrian => (&self.peds, &mut counters[0]),
            Kind::Vehicle => (&self.vehicles, &mut counters[1]),
        };
        if list.is_empty() {
            return None;
        }
        *c = (*c + 1) % 8;
        Some(list[(self.table[*c as usize] as usize) % list.len()].as_str())
    }
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Spline.GetTransform (828A7988 -> 82D01D88, b1194): `d` percent of the spline split evenly over the segments, the
/// segment's cubic A t^3 + B t^2 + C t + D, its derivative as forward, rows (up x fwd, fwd x right, fwd, position).
/// NOT RETAIL YET: retail scales the in-segment distance by the constant at 820D71E8 (value not checked); ours runs t
/// from 0 to 1 over each segment, where the disc's segments join (hom_indu_02: gap 0). At d = 0, the distance every disc
/// call but hom_dwtn_05's passes, both agree. A missing or empty spline gives identity rotation and a zero position.
pub fn spline_transform(segments: &[[f32; SEGMENT_FLOATS]], d: f32, forward: bool) -> Matrix {
    if segments.is_empty() {
        return [IDENTITY[0], IDENTITY[1], IDENTITY[2], [0.0, 0.0, 0.0, 1.0]];
    }
    let d = d.abs().min(SPLINE_PERCENT_MAX);
    let length = SPLINE_PERCENT_MAX / segments.len() as f32;
    let index = ((d / length).floor() as usize).min(segments.len() - 1);
    let t = ((d - index as f32 * length) / length).clamp(0.0, 1.0);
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
                // NOT RETAIL YET: a missing name gets retail's fallback matrix at locsys+0xD0E0 (contents not checked);
                // ours is identity.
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
            "Spline.AttachVehicle" | "Spline.AttachPedestrian" => {
                let kind = if name.ends_with("Vehicle") { Kind::Vehicle } else { Kind::Pedestrian };
                let spline = Self::handle(args.first(), name)?;
                let target = Self::handle(args.get(1), name).map_err(|_| VmError::Runtime(format!("{name}: argument 2 is not a handle")))?;
                let forward = args.get(2).map_or(true, |v| matches!(v, Value::Nil) || v.truthy());
                let Some(segments) = self.places.splines.get(&spline) else { return Ok(vec![Value::Nil]) };
                self.state.next_handle += 1;
                let handle = self.state.next_handle;
                let follower = Follower::attach(segments, forward);
                self.state.followers.insert(handle, Attached { guid: self.guid, spline, target, kind, follower });
                Ok(vec![heap.new_userdata(UserdataKind::UInt64, handle)])
            }
            "Spline.Start" => {
                let handle = Self::handle(args.first(), name)?;
                let kmh = args.get(1).and_then(Value::to_number).unwrap_or(30.0);
                let mode = EndMode::from_start_type(args.get(2).and_then(Value::to_number).unwrap_or(0.0).round() as i64);
                if let Some(a) = self.state.followers.get_mut(&handle) {
                    let segments = self.places.splines.get(&a.spline).map_or(&[][..], Vec::as_slice);
                    a.follower.start(segments, kmh, mode);
                }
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
            "Pedestrian.GetAvailableModel" | "Vehicle.GetAvailableModel" => {
                let kind = if name.starts_with('P') { Kind::Pedestrian } else { Kind::Vehicle };
                Ok(vec![match self.places.available.pick(kind, &mut self.state.counters) {
                    Some(m) => Value::Str(m.into()),
                    None => Value::Nil,
                }])
            }
            "Pedestrian.ShowVI" => {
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

/// The instance's definition provider (handler param 0) as a table: `p0.Model.Spline[1]` = the spline key as a handle.
/// Groups and fields from the instance parameters; a parameter whose flags count more than one item (hom_dwtn_05,
/// 0x20004) holds a reference to a key list that is not decoded (b1194 main's check), so it is left out.
pub fn provider(heap: &mut Heap, parameters: &BTreeMap<String, BTreeMap<String, (u64, u32)>>) -> Result<Value, VmError> {
    let root = heap.new_table(0, parameters.len());
    for (group, fields) in parameters {
        let g = heap.new_table(0, fields.len());
        for (field, &(value, flags)) in fields {
            if flags & 0xFFFF != 1 {
                continue;
            }
            let list = heap.new_table(1, 0);
            let key = heap.new_userdata(UserdataKind::UInt64, value);
            heap.table_mut(list)?.set_int(1, key);
            heap.set_field(g, field, Value::Table(list))?;
        }
        heap.set_field(root, group, Value::Table(g))?;
    }
    Ok(Value::Table(root))
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(spline_transform(&segs, 25.0, true)[3], [5.0, 0.0, 0.0, 1.0]);
        assert_eq!(spline_transform(&segs, 75.0, true)[3], [10.0, 0.0, 5.0, 1.0]);
        assert_eq!(spline_transform(&segs, 250.0, true)[3], [10.0, 0.0, 10.0, 1.0], "clamped to 100 %, last segment's end");
        assert_eq!(spline_transform(&segs, -25.0, true)[3], [5.0, 0.0, 0.0, 1.0], "negative distance made positive");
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
    fn get_available_model_steps_the_counter_then_reads_the_table() {
        let mut a = Available { peds: vec!["a".into(), "b".into(), "c".into()], ..Default::default() };
        let mut counters = [0; 2];
        assert_eq!((0..9).map(|_| a.pick(Kind::Pedestrian, &mut counters).unwrap()).collect::<Vec<_>>(), ["a"; 9], "retail's zero table");
        assert_eq!(a.pick(Kind::Vehicle, &mut counters), None);
        a.table = [0, 1, 2, 3, 4, 5, 6, 7];
        let mut counters = [0; 2];
        let got: Vec<_> = (0..8).map(|_| a.pick(Kind::Pedestrian, &mut counters).unwrap().to_string()).collect();
        assert_eq!(got, ["b", "c", "a", "b", "c", "a", "b", "a"], "the first call reads slot 1, the eighth wraps to slot 0");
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
}
