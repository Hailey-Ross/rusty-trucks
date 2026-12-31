//! Saved skate.PARKs: what the player changed on a lot, kept in `settings/parks` and laid over the layout again.
//! docs/hails-additions/39-skatepark-layouts.md#saved-parks
use super::park_edit::{self, SavedPieces};
use super::{Dropped, Placed, Session};
use crate::challenge_map::ChallengeMapTravel;
use crate::map_transition::{CurrentMap, MapTransition};
use crate::my_parks_host::{self, MyParks, Request};
use crate::popup_host::PopupMods;
use crate::retail_menus::RetailMenus;
use crate::welcome_host::BootTextEntry;
use bevy::prelude::*;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use skate_core::fe_popup::PopupRequest;
use skate_core::menus::facts;
use skate_core::text_entry::TextEntryRequest;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

const FORMAT: &str = "skate3rust.park";
const INDEX_FORMAT: &str = "skate3rust.park-index";
const VERSION: u32 = 1;
const INDEX: &str = "current.json";
/// 825232B0: every lot together.
const MAX_PARKS: usize = 100;
/// 82511FC0.
const NAME_LENGTH: usize = 16;
/// Frames the save tag's guard is held, so the menu stage sees it.
const TAG_FRAMES: u8 = 2;
const NAME_CALLBACK: &str = "engine:park.name";
const OVERWRITE_POPUP: &str = "engine:park.overwrite";
const NOTICE_POPUP: &str = "engine:park.notice";
const FULL_POPUP: &str = "engine:park.full";

/// A dropped object: its library name and where it stood.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct SavedObject {
    name: String,
    position: [f32; 3],
    basis: [[f32; 3]; 3],
}

impl From<Placed> for SavedObject {
    fn from(p: Placed) -> Self {
        Self { name: p.name, position: p.position, basis: p.basis }
    }
}

impl SavedObject {
    fn valid(&self) -> bool {
        self.position.iter().chain(self.basis.iter().flatten()).all(|v| v.is_finite())
            && (Mat3::from_cols_array_2d(&self.basis).determinant() - 1.0).abs() < 0.01
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Park {
    format: String,
    version: u32,
    name: String,
    /// The layout the changes lie on.
    layout: String,
    #[serde(default)]
    pieces: SavedPieces,
    #[serde(default)]
    objects: Vec<SavedObject>,
}

/// The park each layout opens with.
#[derive(Default, Serialize, Deserialize)]
struct Index {
    format: String,
    version: u32,
    current: BTreeMap<String, String>,
}

#[derive(Debug, PartialEq)]
pub(crate) enum SaveError {
    /// The map has no skate.PARK layout.
    NotAPark,
    /// A map is loading, or the park's own load has not run yet.
    Busy,
    /// Another park has the name: ask, then save with `overwrite`.
    Exists(String),
    /// All 100 places are taken.
    Full,
    Write(String),
}

#[derive(Resource, Default)]
pub(crate) struct ParkSaves {
    dir: PathBuf,
    parks: BTreeMap<String, Park>,
    current: BTreeMap<String, String>,
    /// The map generation [`arrive`] ran for.
    generation: Option<u64>,
    /// The saved park on the current map.
    loaded: Option<String>,
    /// The name the Save row's keyboard starts with (retail record +58): the park's own, or the last one typed.
    name: String,
    /// Its objects this install can not place: written back with the next save.
    unknown: Vec<SavedObject>,
    /// Body ids of the dropped objects as last loaded or saved.
    objects: Vec<u32>,
    /// `unknown` got objects no save has yet.
    unsaved_unknown: bool,
    /// The destination [`load`] travels to: that fresh map load is not a New Park.
    opening: Option<String>,
    tag: Option<(crate::save_tag::Writing, u8)>,
    /// `park_saved` events for the mods.
    events: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct Header {
    format: String,
    version: u32,
}

/// None for a missing file, and for a damaged or newer one with a log line; the file stays as it is.
fn read<T: DeserializeOwned>(path: &Path, format: &str) -> Option<T> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        Err(error) => {
            warn!("SKATE_PARK_SAVE {}: {error}", path.display());
            return None;
        }
    };
    let parsed = serde_json::from_slice::<Header>(&bytes).map_err(|e| e.to_string()).and_then(|h| {
        if h.format != format || h.version != VERSION {
            return Err(format!("unsupported {} v{}", h.format, h.version));
        }
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())
    });
    parsed.map_err(|error| warn!("SKATE_PARK_SAVE {}: {error}; not used", path.display())).ok()
}

fn write(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    let part = path.with_extension("json.part");
    let store = || -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut file = std::fs::File::create(&part)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&part, path)
    };
    store().map_err(|error| format!("{}: {error}", path.display()))
}

/// A name as the save keeps it; None when nothing is left.
fn clean(name: &str) -> Option<String> {
    let name: String = name.trim().chars().filter(|c| !c.is_control()).take(NAME_LENGTH).collect();
    let name = name.trim_end();
    (!name.is_empty()).then(|| name.to_owned())
}

impl ParkSaves {
    /// The parks in `dir`. A file that can not be read is left alone and its place stays taken.
    pub(crate) fn open(dir: PathBuf) -> Self {
        let mut parks = BTreeMap::new();
        for path in std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()) {
            let Some(id) = path.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".json")) else { continue };
            if !id.starts_with("park-") {
                continue;
            }
            if let Some(park) = read::<Park>(&path, FORMAT) {
                parks.insert(id.to_owned(), park);
            }
        }
        let current = read::<Index>(&dir.join(INDEX), INDEX_FORMAT).map(|i| i.current).unwrap_or_default();
        Self { dir, parks, current, ..Default::default() }
    }

    fn path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }

    fn free_number(&self) -> usize {
        (1..).find(|n| {
            let id = format!("park-{n}");
            !self.parks.contains_key(&id) && !self.path(&id).exists()
        }).unwrap_or(1)
    }

    fn set_current(&mut self, layout: &str, id: Option<&str>) -> Result<(), String> {
        if self.current.get(layout).map(String::as_str) == id {
            return Ok(());
        }
        match id {
            Some(id) => self.current.insert(layout.to_owned(), id.to_owned()),
            None => self.current.remove(layout),
        };
        write(&self.dir.join(INDEX), &Index { format: INDEX_FORMAT.into(), version: VERSION, current: self.current.clone() })
    }

    /// Where a save goes: the id and the name. `name` None: the loaded park again, else a numbered one.
    fn target(&self, name: Option<&str>, overwrite: bool) -> Result<(String, String), SaveError> {
        let name = name.and_then(clean);
        if name.is_none() {
            if let Some((id, park)) = self.loaded.as_ref().and_then(|id| self.parks.get_key_value(id)) {
                return Ok((id.clone(), park.name.clone()));
            }
        }
        // 82512500: the exact name.
        if let Some((id, park)) = name.as_ref().and_then(|name| self.parks.iter().find(|(_, p)| p.name == *name)) {
            return if overwrite { Ok((id.clone(), park.name.clone())) } else { Err(SaveError::Exists(id.clone())) };
        }
        if self.parks.len() >= MAX_PARKS {
            return Err(SaveError::Full);
        }
        let number = self.free_number();
        Ok((format!("park-{number}"), name.unwrap_or_else(|| format!("Skate Park {number}"))))
    }

    /// Write `park`, then make it the one its layout opens with. Nothing changes here when the file can not be written.
    fn store(&mut self, id: &str, park: Park) -> Result<(), String> {
        write(&self.path(id), &park)?;
        let layout = park.layout.clone();
        self.current.retain(|l, i| i != id || *l == layout);
        self.parks.insert(id.to_owned(), park);
        self.set_current(&layout, Some(id))
    }

    /// The file of park `id`, only when it is one a save wrote: `park-<n>.json` right in the folder, no link, still a park.
    fn own_file(&self, id: &str) -> Result<PathBuf, String> {
        let number = id.strip_prefix("park-").filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        if number.is_none() || !self.parks.contains_key(id) {
            return Err(format!("{id} is not a saved park"));
        }
        let path = self.path(id);
        let plain = std::fs::symlink_metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?.file_type().is_file();
        if !plain || read::<Park>(&path, FORMAT).is_none() {
            return Err(format!("{} is not a file a save wrote", path.display()));
        }
        Ok(path)
    }

    /// Delete park `id`. Its lot opens with the stock park again; the park the player stands in stays as it is.
    fn delete(&mut self, id: &str) -> Result<(), String> {
        let path = self.own_file(id)?;
        std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        self.parks.remove(id);
        if self.loaded.as_deref() == Some(id) {
            self.loaded = None;
        }
        let layout = self.current.iter().find(|(_, i)| *i == id).map(|(l, _)| l.clone());
        layout.map_or(Ok(()), |layout| self.set_current(&layout, None))
    }

    /// The parks for the My Parks screen, oldest number first.
    fn rows(&self, worlds: &BTreeMap<String, crate::park_layout::WorldLayout>) -> Vec<my_parks_host::Row> {
        let number = |id: &str| id.strip_prefix("park-").and_then(|n| n.parse::<u64>().ok()).unwrap_or(u64::MAX);
        let mut rows: Vec<_> = self.parks.iter().map(|(id, park)| my_parks_host::Row {
            id: id.clone(),
            name: park.name.clone(),
            worlds: worlds.iter().filter(|(_, w)| w.layout == park.layout).map(|(key, _)| key.clone()).collect(),
        }).collect();
        rows.sort_by_key(|r| number(&r.id));
        rows
    }
}

fn multiplayer(world: &World) -> bool {
    world.get_resource::<crate::multiplayer::Multiplayer>().is_some_and(|m| m.active())
}

fn placed_ids(world: &World) -> Vec<u32> {
    let session = world.get_resource::<Session>();
    world.get_resource::<Dropped>().map(|d| d.objects.iter().map(|o| o.0).filter(|id| !session.is_some_and(|s| s.in_hand(*id))).collect()).unwrap_or_default()
}

/// Save the park the player stands in and return its id. Retail does this only from the Save row (82511FC0).
pub(crate) fn save(world: &mut World, name: Option<&str>, overwrite: bool) -> Result<String, SaveError> {
    let map = world.get_resource::<CurrentMap>().ok_or(SaveError::NotAPark)?;
    let (layout, generation) = (map.layout.clone().ok_or(SaveError::NotAPark)?, map.generation);
    let saves = world.get_resource::<ParkSaves>().ok_or(SaveError::Busy)?;
    if saves.generation != Some(generation) || world.get_resource::<MapTransition>().is_some_and(MapTransition::busy) {
        return Err(SaveError::Busy);
    }
    let (id, name) = saves.target(name, overwrite)?;
    let mut objects: Vec<SavedObject> = super::layout(world, true).into_iter().map(Into::into).collect();
    objects.extend(saves.unknown.iter().cloned());
    let park = Park { format: FORMAT.into(), version: VERSION, name, layout, pieces: park_edit::saved_pieces(world), objects };
    info!("SKATE_PARK_SAVE {id} on {}: {} pieces, {} objects", park.layout, park.pieces.len(), park.objects.len());
    let ids = placed_ids(world);
    let mut saves = world.resource_mut::<ParkSaves>();
    saves.tag = Some((crate::save_tag::Writing::begin(), TAG_FRAMES));
    saves.store(&id, park).map_err(|error| {
        warn!("SKATE_PARK_SAVE {error}");
        SaveError::Write(error)
    })?;
    saves.name = saves.parks.get(&id).map(|p| p.name.clone()).unwrap_or_default();
    saves.loaded = Some(id.clone());
    saves.objects = ids;
    saves.unsaved_unknown = false;
    let event = saves.parks.get(&id).map(|p| serde_json::json!({"name": "park_saved", "id": id, "park_name": p.name, "layout": p.layout}));
    saves.events.extend(event);
    park_edit::mark_saved(world);
    Ok(id)
}

/// A mod's save: always a new park, so it can not touch one the player made.
pub(crate) fn save_for_mod(world: &mut World, name: &str) -> Result<(), String> {
    let name = clean(name).ok_or("a park needs a name")?;
    if world.get_resource::<ParkSaves>().is_some_and(|s| s.parks.values().any(|p| p.name == name)) {
        return Err(format!("a park named {name} exists"));
    }
    save(world, Some(&name), false).map(|_| ()).map_err(|e| match e {
        SaveError::NotAPark => "the player is not in a skate.PARK layout".into(),
        SaveError::Busy => "the park is still loading".into(),
        SaveError::Exists(name) => format!("a park named {name} exists"),
        SaveError::Full => "all places for parks are taken".into(),
        SaveError::Write(e) => e,
    })
}

pub(crate) fn load_for_mod(world: &mut World, id: &str, discard: bool) -> Result<(), String> {
    if !discard && dirty(world) {
        return Err("the park has unsaved changes".into());
    }
    load(world, id)
}

pub(crate) fn take_events(world: &mut World) -> Vec<serde_json::Value> {
    world.get_resource_mut::<ParkSaves>().filter(|s| !s.events.is_empty()).map(|mut s| std::mem::take(&mut s.events)).unwrap_or_default()
}

/// The park has changes a map load would lose (retail park manager +0x295).
pub(crate) fn dirty(world: &World) -> bool {
    let Some(map) = world.get_resource::<CurrentMap>().filter(|m| m.layout.is_some()) else { return false };
    let Some(saves) = world.get_resource::<ParkSaves>().filter(|s| s.generation == Some(map.generation)) else { return false };
    let (mut placed, mut saved) = (placed_ids(world), saves.objects.clone());
    placed.sort_unstable();
    saved.sort_unstable();
    park_edit::unsaved(world) || saves.unsaved_unknown || placed != saved
}

/// The saved parks, for a menu or a mod.
pub(crate) fn list(world: &World) -> serde_json::Value {
    let Some(saves) = world.get_resource::<ParkSaves>() else { return serde_json::json!([]) };
    saves.parks.iter().map(|(id, p)| serde_json::json!({
        "id": id, "name": p.name, "layout": p.layout, "pieces": p.pieces.len(), "objects": p.objects.len(),
        "loaded": saves.loaded.as_ref() == Some(id),
    })).collect()
}

/// Travel to saved park `id`, giving up what is unsaved: the caller asks first (ID_SKATEPARK_LOAD_PARK_CONFIRM).
pub(crate) fn load(world: &mut World, id: &str) -> Result<(), String> {
    let layout = world.get_resource::<ParkSaves>().and_then(|s| s.parks.get(id)).map(|p| p.layout.clone()).ok_or_else(|| format!("no saved park {id}"))?;
    if multiplayer(world) {
        return Err("not while in multiplayer".into());
    }
    let assets = world.get_resource::<crate::config::Config>().ok_or("no assets")?.asset_root.clone();
    let worlds = crate::park_layout::worlds(&assets);
    let destinations = crate::teleport_menu::load(&assets)?;
    let to = worlds.iter().filter(|(_, w)| w.layout == layout)
        .find_map(|(key, _)| crate::park_setup::destination(key, &destinations))
        .ok_or_else(|| format!("no way to {layout} in this install"))?;
    if !world.contains_resource::<ChallengeMapTravel>() {
        return Err("no travel".into());
    }
    let mut saves = world.resource_mut::<ParkSaves>();
    saves.set_current(&layout, Some(id))?;
    saves.opening = Some(to.to_owned());
    let mut travel = world.resource_mut::<ChallengeMapTravel>();
    travel.requested.push(to.to_owned());
    travel.fresh = true;
    Ok(())
}

/// `layout` starts over from the disc's pieces (825D26C8 lets go of the saved park). The file stays.
pub(crate) fn new_park(world: &mut World, layout: &str) {
    let Some(mut saves) = world.get_resource_mut::<ParkSaves>() else { return };
    if let Err(error) = saves.set_current(layout, None) {
        warn!("SKATE_PARK_SAVE {error}");
    }
}

/// A fresh map load was asked for: New Park, unless [`load`] did it.
fn note_fresh(world: &mut World) {
    let opening = world.resource_mut::<ParkSaves>().opening.take();
    let Some(key) = world.get_resource::<ChallengeMapTravel>().filter(|t| t.fresh).and_then(|t| t.requested.last().cloned()) else { return };
    if opening.as_ref() == Some(&key) {
        return;
    }
    let Some(assets) = world.get_resource::<crate::config::Config>().map(|c| c.asset_root.clone()).filter(|_| !multiplayer(world)) else { return };
    let row = crate::teleport_menu::load(&assets).unwrap_or_default().into_iter().find(|d| d.id == key).and_then(|d| d.world);
    let Some(layout) = row.and_then(|row| crate::park_layout::worlds(&assets).remove(&row)).map(|w| w.layout) else { return };
    new_park(world, &layout);
}

/// The object budget, also before the dropper was opened.
fn tuning(world: &World) -> super::Tuning {
    let catalog = || super::Catalog::load(&world.get_resource::<crate::config::Config>()?.asset_root);
    world.get_resource::<super::Tuning>().cloned().or_else(|| catalog().map(|c| super::Tuning::from_catalog(&c))).unwrap_or_default()
}

/// A map was loaded: put its saved park over the layout.
pub(crate) fn arrive(world: &mut World) {
    let Some((generation, layout)) = world.get_resource::<CurrentMap>().map(|m| (m.generation, m.layout.clone())) else { return };
    // The bodies went with the old map; their ids may name others now.
    for entity in world.remove_resource::<Dropped>().into_iter().flat_map(|d| d.objects).filter_map(|(.., entity)| entity) {
        if let Ok(entity) = world.get_entity_mut(entity) {
            entity.despawn();
        }
    }
    park_edit::forget_added(world);
    let alone = !multiplayer(world);
    let mut saves = world.resource_mut::<ParkSaves>();
    saves.generation = Some(generation);
    saves.loaded = None;
    // 82511D60: a new park has no name.
    saves.name.clear();
    saves.unknown.clear();
    saves.unsaved_unknown = false;
    saves.objects.clear();
    let Some(id) = layout.as_ref().and_then(|l| saves.current.get(l)).cloned() else { return };
    let park = saves.parks.get(&id).filter(|p| Some(&p.layout) == layout.as_ref()).cloned();
    let Some(park) = park.filter(|_| alone) else {
        warn!("SKATE_PARK_SAVE {id} not laid out ({}): the stock park stays", if alone { "no readable save" } else { "multiplayer" });
        return;
    };
    saves.loaded = Some(id.clone());
    saves.name = park.name.clone();
    info!("SKATE_PARK_SAVE {id} on {}: {} pieces, {} objects", park.layout, park.pieces.len(), park.objects.len());
    park_edit::restore_saved(world, park.pieces);
    if !park.objects.is_empty() {
        restore_objects(world, park.objects);
    }
}

fn restore_objects(world: &mut World, objects: Vec<SavedObject>) {
    let (ids, unknown) = place_saved(world, objects);
    let mut saves = world.resource_mut::<ParkSaves>();
    (saves.objects, saves.unknown) = (ids, unknown);
}

/// The body ids of the objects now placed, and those that could not be.
fn place_saved(world: &mut World, objects: Vec<SavedObject>) -> (Vec<u32>, Vec<SavedObject>) {
    use skate_core::math::{Basis3, Vector3};
    let tuning = tuning(world);
    let mut taken = super::used(world, |_| true).objects;
    let (mut placed, mut unknown) = (Vec::new(), Vec::new());
    let mut skipped = BTreeMap::<(String, String), usize>::new();
    for object in objects {
        let [x, y, z] = object.position;
        let slots = crate::custom_props::slots(world, &object.name);
        let result = if !object.valid() {
            Err("no valid place".into())
        } else if !tuning.fits(taken, slots) {
            Err("too many objects".into())
        } else {
            super::place_prop(world, &object.name, Vector3::new(x, y, z), Basis3 { columns: object.basis })
        };
        match result {
            Ok((id, entity)) => {
                taken += slots;
                placed.push((id, object.name, entity));
            }
            Err(error) => {
                *skipped.entry((object.name.clone(), error)).or_default() += 1;
                unknown.push(object);
            }
        }
    }
    let ids = placed.iter().map(|o| o.0).collect();
    world.get_resource_or_init::<Dropped>().objects.extend(placed);
    for ((name, error), count) in skipped {
        warn!("SKATE_PARK_SAVE object {name} x{count} left out and kept in the save: {error}");
    }
    (ids, unknown)
}

/// The saves, while the park they are laid out on is the current map.
fn here(world: &mut World) -> Option<Mut<'_, ParkSaves>> {
    let generation = world.get_resource::<CurrentMap>().filter(|m| m.layout.is_some())?.generation;
    if world.get_resource::<MapTransition>().is_some_and(MapTransition::busy) {
        return None;
    }
    world.get_resource_mut::<ParkSaves>().filter(|s| s.generation == Some(generation))
}

/// Objects whose mod ended: the park keeps where they stood.
pub(crate) fn keep_unknown(world: &mut World, objects: Vec<Placed>) {
    if objects.is_empty() {
        return;
    }
    let Some(mut saves) = here(world) else { return };
    for object in objects {
        match saves.objects.iter().position(|id| *id == object.id) {
            Some(at) => {
                saves.objects.remove(at);
            }
            None => saves.unsaved_unknown = true,
        }
        saves.unknown.push(object.into());
    }
}

/// Object `old` was made again as `new`.
pub(crate) fn replaced(world: &mut World, old: u32, new: u32) {
    if let Some(id) = here(world).and_then(|s| s.into_inner().objects.iter_mut().find(|id| **id == old)) {
        *id = new;
    }
}

/// A mod brought prop `name`: the park's objects of it are placed.
pub(crate) fn place_unknown(world: &mut World, name: &str) {
    let Some(mut saves) = here(world).filter(|s| s.unknown.iter().any(|o| o.name == name)) else { return };
    let (back, rest) = std::mem::take(&mut saves.unknown).into_iter().partition(|o| o.name == name);
    saves.unknown = rest;
    let (ids, left) = place_saved(world, back);
    let mut saves = world.resource_mut::<ParkSaves>();
    saves.objects.extend(ids);
    saves.unknown.extend(left);
}

fn arrived(world: &World) -> bool {
    world.get_resource::<CurrentMap>().is_some_and(|m| world.get_resource::<ParkSaves>().is_none_or(|s| s.generation != Some(m.generation)))
        && world.contains_resource::<crate::physics::GamePhysics>()
        && !world.get_resource::<MapTransition>().is_some_and(MapTransition::busy)
}

fn waiting(world: &World) -> bool {
    arrived(world)
        || world.get_resource::<ParkSaves>().is_some_and(|s| s.tag.is_some())
        || world.get_resource::<ChallengeMapTravel>().is_some_and(|t| t.fresh)
}

fn update(world: &mut World) {
    if !world.contains_resource::<ParkSaves>() {
        let Some(config) = world.get_resource::<crate::config::Config>() else { return };
        let saves = ParkSaves::open(crate::user_settings::file(&config.asset_root, "parks"));
        world.insert_resource(saves);
    }
    let mut saves = world.resource_mut::<ParkSaves>();
    saves.tag = saves.tag.take().filter(|(_, frames)| *frames > 0).map(|(tag, frames)| (tag, frames - 1));
    note_fresh(world);
    if arrived(world) {
        arrive(world);
    }
}

/// 8261B1F0: in a skate.PARK the pause menu is its mode's park variant.
fn park_mode(mode: &str) -> &str {
    match mode {
        "Career" => "CareerPark",
        "FreePlay" => "FreePlayPark",
        other => other,
    }
}

/// The mode a park variant belongs to.
pub(crate) fn base_mode(mode: &str) -> &str {
    match mode {
        "CareerPark" => "Career",
        "FreePlayPark" => "FreePlay",
        other => other,
    }
}

/// The menu mode and the [`PAGE_FACTS`] as they should be now.
fn menu_context(world: &World, menus: &RetailMenus) -> (String, [f64; 4]) {
    let fact = |on: bool| if on { 1.0 } else { 0.0 };
    let base = menus.base_mode();
    if let Some(rows) = challenge_rows(world, menus) {
        return (crate::challenge_menu::MODE.to_owned(), [0.0, 0.0, fact(rows.restart), fact(rows.objectives)]);
    }
    // A challenge and an online session have pause menus of their own, without the park rows.
    let park = world.get_resource::<CurrentMap>().is_some_and(|m| m.layout.is_some())
        && !multiplayer(world) && !super::challenge_running(world);
    let mode = Some(park_mode(base)).filter(|m| park && menus.registry.data().mode(m).is_some()).unwrap_or(base);
    // Only a menu asks: the comparison goes over every changed piece.
    let open = world.get_resource::<crate::fe_backdrop::FeBackdrop>().is_some_and(|b| b.top_key().is_some());
    let dirty = open && dirty(world);
    // 8261FB18 grays the row only without a loaded profile (8251A940, 82710570); ours is always there.
    (mode.to_owned(), [fact(park && world.contains_resource::<ParkSaves>()), fact(dirty), 0.0, 0.0])
}

const PAGE_FACTS: [&str; 4] = [facts::PARK_SAVEABLE, facts::PARK_DIRTY, facts::CHALLENGE_RESTART, facts::CHALLENGE_OBJECTIVES];

/// The page the running challenge puts up (8261B1F0: ahead of the career, free skate and park pages).
fn challenge_rows(world: &World, menus: &RetailMenus) -> Option<crate::challenge_menu::Rows> {
    let known = menus.registry.data().mode(crate::challenge_menu::MODE).is_some() && !multiplayer(world);
    known.then(|| crate::challenge_menu::running(world)).flatten()
}

fn context_is(menus: &RetailMenus, (mode, values): &(String, [f64; 4])) -> bool {
    let fact = |name: &str| menus.context.facts.get(name).copied().unwrap_or(0.0);
    menus.context.mode == *mode && PAGE_FACTS.iter().zip(values).all(|(name, value)| fact(name) == *value)
}

fn menu_waiting(world: &World) -> bool {
    let Some(menus) = world.get_resource::<RetailMenus>() else { return false };
    menus.save_park || menus.left_park
        || world.get_resource::<BootTextEntry>().is_some_and(|b| b.callback == NAME_CALLBACK && b.result.is_some())
        || world.get_resource::<PopupMods>().is_some_and(|p| p.engine_choices.iter().any(|(c, _)| [OVERWRITE_POPUP, NOTICE_POPUP, FULL_POPUP].contains(&c.as_str())))
        || !context_is(menus, &menu_context(world, menus))
}

/// The Save row and the answers to its keyboard and questions, and what the pause menu reads about the park.
fn menu(world: &mut World) {
    let Some(mut menus) = world.get_resource_mut::<RetailMenus>() else { return };
    let (asked, left) = (std::mem::take(&mut menus.save_park), std::mem::take(&mut menus.left_park));
    if left {
        let_go(world);
    }
    if asked {
        ask_name(world);
    }
    if let Some(typed) = take_name(world).and_then(|text| clean(&text)) {
        if let Some(mut saves) = world.get_resource_mut::<ParkSaves>() {
            saves.name = typed;
        }
        save_named(world, false);
    }
    match super::popup_answer(world, OVERWRITE_POPUP) {
        Some(0) => save_named(world, true),
        // 82709F60 posts flow message 120, which is the Save row again (8261BC30, 8270B3D0).
        Some(_) => ask_name(world),
        None => {}
    }
    super::popup_answer(world, NOTICE_POPUP);
    // 82523528, kind 4: the browser on the saved parks.
    if super::popup_answer(world, FULL_POPUP) == Some(0)
        && let Some(mut parks) = world.get_resource_mut::<MyParks>()
    {
        parks.wanted = true;
    }
    let wanted = {
        let world: &World = world;
        menu_context(world, world.resource::<RetailMenus>())
    };
    let mut menus = world.resource_mut::<RetailMenus>();
    if !context_is(&menus, &wanted) {
        let (mode, values) = wanted;
        menus.set_mode(mode);
        for (name, value) in PAGE_FACTS.iter().zip(values) {
            menus.context.facts.insert((*name).into(), value);
        }
    }
}

/// 82620530: Yes on leaving forgets the changes and which saved park this is; the park stays as it stands until a map
/// loads.
fn let_go(world: &mut World) {
    let ids = placed_ids(world);
    let Some(mut saves) = world.get_resource_mut::<ParkSaves>() else { return };
    saves.loaded = None;
    saves.objects = ids;
    saves.unsaved_unknown = false;
    park_edit::mark_saved(world);
}

/// 8270A278: 16 characters, checked against the keyboard's set, an empty name is not taken.
fn name_request(name: &str) -> TextEntryRequest {
    TextEntryRequest {
        title: "ID_SKATEPARK_NAME_PARK".into(),
        default: name.to_owned(),
        max_len: NAME_LENGTH,
        allow_empty: false,
        mode: 0,
        callback: NAME_CALLBACK.into(),
    }
}

fn ask_name(world: &mut World) {
    let Some(request) = world.get_resource::<ParkSaves>().map(|s| name_request(&s.name)) else { return };
    match world.get_resource_mut::<BootTextEntry>().filter(|b| !b.waiting || b.callback == NAME_CALLBACK) {
        Some(mut entry) => entry.ask(request),
        None => warn!("SKATE_PARK_SAVE no keyboard for the park's name"),
    }
}

/// The name keyboard's answer, once; None also for a cancel.
fn take_name(world: &mut World) -> Option<String> {
    let mut entry = world.get_resource_mut::<BootTextEntry>().filter(|b| b.callback == NAME_CALLBACK && b.result.is_some())?;
    std::mem::take(&mut *entry).result.flatten()
}

/// 8270A398 / 82709F60: save under the typed name; an existing one asks unless `overwrite`.
fn save_named(world: &mut World, overwrite: bool) {
    let Some(name) = world.get_resource::<ParkSaves>().map(|s| s.name.clone()) else { return };
    let popup = match save(world, Some(&name), overwrite) {
        Ok(_) => return,
        Err(SaveError::Exists(_)) => overwrite_popup(),
        Err(SaveError::Full) => full_popup(),
        Err(SaveError::Write(_)) => notice("#The park could not be saved."),
        Err(error) => {
            warn!("SKATE_PARK_SAVE {name:?} not saved: {error:?}");
            return;
        }
    };
    super::raise_popup(world, popup);
}

fn overwrite_popup() -> PopupRequest {
    PopupRequest {
        title: "ID_COMMON_WARNING_TITLE".into(),
        description: "ID_SKATEPARK_ALREADY_EXISTS".into(),
        options: vec!["ID_COMMON_YES".into(), "ID_COMMON_NO".into()],
        callback: OVERWRITE_POPUP.into(),
        ..Default::default()
    }
}

/// 825232B0: open the browser, or go on without saving.
fn full_popup() -> PopupRequest {
    PopupRequest {
        title: "ID_COMMON_WARNING_TITLE".into(),
        description: "ID_MEMCARD_MAX_SLOTS_REACHED_SKATEPARK".into(),
        options: vec!["ID_SKATE_REEL_BROWSER".into(), "ID_COMMON_CONTINUE_NO_SAVE".into()],
        callback: FULL_POPUP.into(),
        ..Default::default()
    }
}

fn notice(text: &str) -> PopupRequest {
    PopupRequest {
        title: "ID_COMMON_WARNING_TITLE".into(),
        description: text.into(),
        options: vec!["ID_COMMON_OK".into()],
        callback: NOTICE_POPUP.into(),
        ..Default::default()
    }
}

fn browse_waiting(world: &World) -> bool {
    let ours = [my_parks_host::LOAD_POPUP, my_parks_host::DIRTY_POPUP, my_parks_host::DELETE_POPUP];
    world.get_resource::<MyParks>().is_some_and(|s| s.request.is_some())
        || world.get_resource::<PopupMods>().is_some_and(|p| p.engine_choices.iter().any(|(c, _)| ours.contains(&c.as_str())))
}

/// The My Parks screen's requests and the answers to its questions.
fn browse(world: &mut World) {
    if !world.contains_resource::<MyParks>() {
        return;
    }
    world.resource_scope(|world, mut screen: Mut<MyParks>| {
        match screen.request.take() {
            Some(Request::List) => {
                let worlds = world.get_resource::<crate::config::Config>().map(|c| crate::park_layout::worlds(&c.asset_root)).unwrap_or_default();
                screen.show(world.get_resource::<ParkSaves>().map(|s| s.rows(&worlds)).unwrap_or_default());
            }
            Some(Request::Load(id)) => {
                let in_park = world.get_resource::<CurrentMap>().is_some_and(|m| m.layout.is_some());
                match my_parks_host::load_question(in_park, dirty(world)) {
                    Some(popup) => ask(world, &mut screen, id, popup),
                    None => open_saved(world, &mut screen, &id),
                }
            }
            Some(Request::Delete(id)) => ask(world, &mut screen, id, my_parks_host::delete_question()),
            None => {}
        }
        // 8262BB60: Yes is choice 0 here, choice 1 of the other two.
        for (callback, yes) in [(my_parks_host::LOAD_POPUP, 0), (my_parks_host::DIRTY_POPUP, 1)] {
            if let Some(id) = super::popup_answer(world, callback).and_then(|choice| screen.answer(choice == yes)) {
                open_saved(world, &mut screen, &id);
            }
        }
        if let Some(id) = super::popup_answer(world, my_parks_host::DELETE_POPUP).and_then(|choice| screen.answer(choice == 1)) {
            let deleted = world.get_resource_mut::<ParkSaves>().ok_or_else(|| "no saves".to_owned()).and_then(|mut s| s.delete(&id));
            match deleted {
                Ok(()) => info!("SKATE_PARK_SAVE {id} deleted"),
                Err(error) => refuse(world, &error, "#The park could not be deleted."),
            }
            screen.resume();
        }
    });
}

fn ask(world: &mut World, screen: &mut MyParks, id: String, popup: PopupRequest) {
    screen.ask(id);
    if !super::raise_popup(world, popup) {
        screen.answer(false);
    }
}

fn open_saved(world: &mut World, screen: &mut MyParks, id: &str) {
    match load(world, id) {
        Ok(()) => screen.leave = true,
        Err(error) => {
            refuse(world, &error, "#The park could not be loaded.");
            screen.resume();
        }
    }
}

fn refuse(world: &mut World, error: &str, text: &str) {
    warn!("SKATE_PARK_SAVE {error}");
    super::raise_popup(world, notice(text));
}

/// Between the menu that asks for a New Park and the travel that takes the request.
pub(super) fn plugin(app: &mut App) {
    app.init_resource::<MyParks>();
    // `browse` first: `update` tells its load from a New Park.
    app.add_systems(Update, (browse.run_if(browse_waiting), update.run_if(waiting), menu.run_if(menu_waiting),
        crate::challenge_menu::apply.run_if(crate::challenge_menu::waiting)).chain()
        .after(crate::retail_menu_stage::MenuStageSet)
        .before(crate::challenge_map::start_requested));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("skate-park-save-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn park(name: &str, layout: &str) -> Park {
        let object = SavedObject { name: "bench".into(), position: [1.5, 0.1, -2.0], basis: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]] };
        let piece = park_edit::SavedPiece { template: None, color: Some([0.1, 0.2, 0.3]), ..Default::default() };
        Park { format: FORMAT.into(), version: VERSION, name: name.into(), layout: layout.into(), pieces: [(7, piece)].into(), objects: vec![object] }
    }

    #[test]
    fn a_park_and_the_lots_choice_survive_a_restart() {
        let dir = folder("restart");
        let mut saves = ParkSaves::open(dir.clone());
        assert!(saves.parks.is_empty());
        saves.store("park-1", park("One", "Mega_Full")).unwrap();
        saves.store("park-2", park("Two", "Mega_Full")).unwrap();
        saves.store("park-3", park("Three", "Zen_Full")).unwrap();
        let mut back = ParkSaves::open(dir.clone());
        assert_eq!(back.parks, saves.parks);
        assert_eq!(back.current["Mega_Full"], "park-2", "the last one saved on the lot");
        back.set_current("Mega_Full", None).unwrap();
        back.store("park-3", park("Three", "Start_Full")).unwrap();
        let back = ParkSaves::open(dir.clone());
        assert_eq!(back.current.into_iter().collect::<Vec<_>>(), [("Start_Full".to_owned(), "park-3".to_owned())]);
        assert_eq!(back.parks.len(), 3, "New Park keeps the files");
        assert!(!std::fs::read_dir(&dir).unwrap().flatten().any(|e| e.path().extension().is_some_and(|x| x == "part")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_damaged_or_newer_file_is_no_park_and_is_never_written_over() {
        let dir = folder("damaged");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("park-1.json"), b"{\"format\":\"skate3rust.park\",\"ver").unwrap();
        std::fs::write(dir.join("park-2.json"), serde_json::to_vec(&Park { version: 9, ..park("New", "Mega_Full") }).unwrap()).unwrap();
        std::fs::write(dir.join(INDEX), b"junk").unwrap();
        let saves = ParkSaves::open(dir.clone());
        assert!(saves.parks.is_empty() && saves.current.is_empty());
        assert_eq!(saves.target(None, false), Ok(("park-3".into(), "Skate Park 3".into())));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_lot_whose_save_is_gone_stays_stock() {
        let dir = folder("gone");
        let mut world = World::new();
        let mut saves = ParkSaves::open(dir.clone());
        saves.set_current("Mega_Full", Some("park-1")).unwrap();
        world.insert_resource(saves);
        world.insert_resource(CurrentMap { path: None, name: "Mega".into(), spawn: [0.0; 3], heading: 0.0, generation: 4,
            audio_tag: None, layout: Some("Mega_Full".into()) });
        assert_eq!(save(&mut world, None, false), Err(SaveError::Busy), "not before the map's own load");
        arrive(&mut world);
        assert_eq!(world.resource::<ParkSaves>().loaded, None);
        assert!(!dirty(&world));
        world.resource_mut::<CurrentMap>().layout = None;
        assert_eq!(save(&mut world, None, false), Err(SaveError::NotAPark));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn names_follow_the_save_rows_rules() {
        let mut saves = ParkSaves { dir: folder("names"), ..Default::default() };
        assert_eq!(saves.target(Some("  A very long park name "), false), Ok(("park-1".into(), "A very long park".into())));
        assert_eq!(saves.target(Some(" \n "), false), Ok(("park-1".into(), "Skate Park 1".into())));
        saves.parks.insert("park-1".into(), park("Mine", "Mega_Full"));
        assert_eq!(saves.target(Some("Mine"), false), Err(SaveError::Exists("park-1".into())));
        assert_eq!(saves.target(Some("Mine"), true), Ok(("park-1".into(), "Mine".into())));
        assert_eq!(saves.target(Some("mine"), false), Ok(("park-2".into(), "mine".into())), "the exact name");
        saves.loaded = Some("park-1".into());
        assert_eq!(saves.target(None, false), Ok(("park-1".into(), "Mine".into())));
        for n in 2..=MAX_PARKS {
            saves.parks.insert(format!("park-{n}"), park(&format!("P{n}"), "Mega_Full"));
        }
        assert_eq!(saves.target(Some("One more"), false), Err(SaveError::Full));
        assert!(saves.target(Some("P100"), true).is_ok(), "a full list still takes an overwrite");
    }

    /// A lot with the pause menu's data: free play and its park variant.
    fn lot(dir: &Path) -> World {
        use skate_core::menus::{Icon, Item, MenuData, Mode, Tab};
        let mode = |key: &str| Mode { key: key.into(), title: "T".into(), slots: 9,
            tabs: vec![Tab { category: "Create".into(), items: vec!["SavePark".into()] }] };
        let data = MenuData {
            items: vec![Item { id: "SavePark".into(), label: "L".into(), icon: Icon::Retail("savepark".into()), help: String::new(), sub_option_kind: -1 }],
            modes: vec![mode("FreePlay"), mode("FreePlayPark")],
            ..Default::default()
        };
        let mut world = World::new();
        world.insert_resource(RetailMenus::new(data, true));
        world.insert_resource(PopupMods { stage_ready: true, ..Default::default() });
        world.init_resource::<BootTextEntry>();
        world.init_resource::<Session>();
        world.insert_resource(ParkSaves::open(dir.to_owned()));
        world.insert_resource(CurrentMap { path: None, name: "Mega".into(), spawn: [0.0; 3], heading: 0.0, generation: 0,
            audio_tag: None, layout: Some("Mega_Full".into()) });
        arrive(&mut world);
        world
    }

    fn select_save(world: &mut World) -> TextEntryRequest {
        world.resource_mut::<RetailMenus>().save_park = true;
        assert!(menu_waiting(world));
        menu(world);
        world.resource_mut::<BootTextEntry>().request.take().expect("the keyboard")
    }

    fn type_name(world: &mut World, name: Option<&str>) {
        world.resource_mut::<BootTextEntry>().result = Some(name.map(str::to_owned));
        assert!(menu_waiting(world));
        menu(world);
    }

    fn choose(world: &mut World, callback: &str, choice: i32) {
        let popup = world.resource_mut::<PopupMods>().engine_requests.pop().expect("a popup");
        assert_eq!(popup.callback, callback);
        world.resource_mut::<PopupMods>().engine_choices.push((callback.into(), choice));
        menu(world);
        assert!(world.resource::<PopupMods>().engine_choices.is_empty());
    }

    #[test]
    fn the_save_row_names_the_park_and_asks_before_overwriting() {
        let dir = folder("row");
        let mut world = lot(&dir);
        let request = select_save(&mut world);
        assert_eq!((request.title.as_str(), request.default.as_str(), request.max_len, request.allow_empty), ("ID_SKATEPARK_NAME_PARK", "", 16, false));
        type_name(&mut world, None);
        assert!(world.resource::<ParkSaves>().parks.is_empty(), "cancel saves nothing");
        assert!(!world.resource::<BootTextEntry>().waiting, "the keyboard is free again");
        select_save(&mut world);
        type_name(&mut world, Some("Mine"));
        assert_eq!(world.resource::<ParkSaves>().parks["park-1"].name, "Mine");
        // The same name again asks, also for the park's own.
        assert_eq!(select_save(&mut world).default, "Mine");
        type_name(&mut world, Some("Mine"));
        choose(&mut world, OVERWRITE_POPUP, 1);
        assert_eq!(world.resource_mut::<BootTextEntry>().request.take().expect("No names it again").default, "Mine");
        type_name(&mut world, Some("Other"));
        assert_eq!(world.resource::<ParkSaves>().parks.len(), 2);
        select_save(&mut world);
        type_name(&mut world, Some("Mine"));
        choose(&mut world, OVERWRITE_POPUP, 0);
        let saves = world.resource::<ParkSaves>();
        assert_eq!((saves.parks.len(), saves.loaded.as_deref()), (2, Some("park-1")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_full_list_offers_my_parks() {
        let mut world = lot(&folder("full"));
        for n in 1..=MAX_PARKS {
            world.resource_mut::<ParkSaves>().parks.insert(format!("park-{n}"), park(&format!("P{n}"), "Mega_Full"));
        }
        select_save(&mut world);
        world.init_resource::<MyParks>();
        type_name(&mut world, Some("One more"));
        choose(&mut world, FULL_POPUP, 1);
        assert!(!world.resource::<MyParks>().wanted);
        select_save(&mut world);
        type_name(&mut world, Some("One more"));
        choose(&mut world, FULL_POPUP, 0);
        assert!(world.resource::<MyParks>().wanted);
        assert_eq!(world.resource::<ParkSaves>().parks.len(), MAX_PARKS);
    }

    #[test]
    fn the_pause_menu_follows_the_lot() {
        let mut world = lot(&folder("context"));
        assert!(menu_waiting(&world));
        menu(&mut world);
        assert!(!menu_waiting(&world), "settled");
        let row = skate_core::menus::EntryRef::item("SavePark");
        let menus = world.resource::<RetailMenus>();
        assert_eq!(menus.context.mode, "FreePlayPark");
        assert!(menus.registry.enabled(&row, &menus.context));
        world.resource_mut::<CurrentMap>().layout = None;
        menu(&mut world);
        let menus = world.resource::<RetailMenus>();
        assert_eq!(menus.context.mode, "FreePlay");
        assert!(!menus.registry.enabled(&row, &menus.context));
        // A build without the park menus keeps the mode it has.
        assert_eq!((park_mode("Career"), base_mode("CareerPark"), park_mode("RANKED_LOBBY")), ("CareerPark", "Career", "RANKED_LOBBY"));
    }

    #[test]
    fn yes_on_leaving_forgets_the_changes() {
        let mut world = lot(&folder("leave"));
        world.resource_mut::<ParkSaves>().loaded = Some("park-1".into());
        world.resource_mut::<ParkSaves>().objects = vec![7];
        assert!(dirty(&world), "an object is gone");
        world.resource_mut::<RetailMenus>().left_park = true;
        menu(&mut world);
        assert!(!dirty(&world));
        assert_eq!(world.resource::<ParkSaves>().loaded, None);
    }

    #[test]
    fn only_a_file_a_save_wrote_is_deleted() {
        let dir = folder("delete");
        let mut saves = ParkSaves::open(dir.clone());
        saves.store("park-1", park("One", "Mega_Full")).unwrap();
        saves.store("park-2", park("Two", "Zen_Full")).unwrap();
        saves.loaded = Some("park-1".into());
        std::fs::write(dir.join("park-x.json"), std::fs::read(dir.join("park-2.json")).unwrap()).unwrap();
        let outside = dir.with_extension("outside.json");
        std::fs::write(&outside, std::fs::read(dir.join("park-2.json")).unwrap()).unwrap();
        let up = format!("../{}", outside.file_stem().unwrap().to_str().unwrap());
        // A list that names other files: still nothing but `park-<n>` goes.
        for id in ["park-x", up.as_str(), "current", "park-"] {
            saves.parks.insert(id.into(), park("Bad", "Zen_Full"));
            assert!(saves.delete(id).is_err(), "{id}");
        }
        assert!(outside.exists() && dir.join("park-x.json").exists() && dir.join(INDEX).exists());
        assert!(saves.delete("park-9").is_err(), "not in the list");
        // Replaced behind our back.
        std::fs::write(dir.join("park-2.json"), b"{\"mine\":1}").unwrap();
        assert!(saves.delete("park-2").is_err());
        assert!(dir.join("park-2.json").exists());
        saves.delete("park-1").unwrap();
        assert!(!dir.join("park-1.json").exists());
        assert_eq!(saves.loaded, None);
        let back = ParkSaves::open(dir.clone());
        assert!(!back.current.contains_key("Mega_Full") && back.current.contains_key("Zen_Full"));
        std::fs::remove_file(&outside).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn my_parks_lists_asks_and_deletes() {
        let dir = folder("browse");
        let mut world = lot(&dir);
        world.init_resource::<MyParks>();
        for n in [10, 2, 1] {
            world.resource_mut::<ParkSaves>().store(&format!("park-{n}"), park(&format!("P{n}"), "Zen_Full")).unwrap();
        }
        assert!(!browse_waiting(&world));
        world.resource_mut::<MyParks>().start(&[]);
        world.resource_mut::<MyParks>().loaded();
        assert!(browse_waiting(&world));
        browse(&mut world);
        let rows = world.resource::<ParkSaves>().rows(&BTreeMap::new());
        assert_eq!(rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["park-1", "park-2", "park-10"]);
        let answer = |world: &mut World, callback: &str, choice: i32| {
            let popup = world.resource_mut::<PopupMods>().engine_requests.pop().expect("a question");
            assert_eq!(popup.callback, callback);
            world.resource_mut::<PopupMods>().engine_choices.push((callback.into(), choice));
            assert!(browse_waiting(world));
            browse(world);
        };
        for (choice, left) in [(0, 3), (1, 2)] {
            world.resource_mut::<MyParks>().request = Some(Request::Delete("park-2".into()));
            browse(&mut world);
            answer(&mut world, my_parks_host::DELETE_POPUP, choice);
            assert_eq!(world.resource::<ParkSaves>().parks.len(), left);
        }
        assert_eq!(world.resource_mut::<MyParks>().request.take(), Some(Request::List), "the list is read again");
        // In a park a load asks; No stays, Yes without the park's lot says so and keeps the screen.
        for choice in [1, 0] {
            world.resource_mut::<MyParks>().request = Some(Request::Load("park-1".into()));
            browse(&mut world);
            answer(&mut world, my_parks_host::LOAD_POPUP, choice);
            assert!(!world.resource::<MyParks>().leave);
        }
        assert_eq!(world.resource_mut::<PopupMods>().engine_requests.pop().unwrap().callback, NOTICE_POPUP);
        // Unsaved changes ask the park question instead.
        world.resource_mut::<ParkSaves>().objects = vec![7];
        world.resource_mut::<MyParks>().request = Some(Request::Load("park-1".into()));
        browse(&mut world);
        answer(&mut world, my_parks_host::DIRTY_POPUP, 0);
        assert!(world.resource::<PopupMods>().engine_requests.is_empty(), "No does nothing");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn objects_this_install_lacks_are_kept() {
        let dir = folder("objects");
        let mut world = World::new();
        world.init_resource::<Session>();
        let mut saves = ParkSaves::open(dir.clone());
        let mut bad = park("One", "Mega_Full");
        bad.objects.push(SavedObject { basis: [[0.0; 3]; 3], ..bad.objects[0].clone() });
        saves.store("park-1", bad.clone()).unwrap();
        world.insert_resource(saves);
        world.insert_resource(CurrentMap { path: None, name: "Mega".into(), spawn: [0.0; 3], heading: 0.0, generation: 0,
            audio_tag: None, layout: Some("Mega_Full".into()) });
        // No physics: nothing can be placed.
        restore_objects(&mut world, bad.objects.clone());
        let mut saves = world.resource_mut::<ParkSaves>();
        assert_eq!(saves.unknown, bad.objects);
        (saves.generation, saves.loaded) = (Some(0), Some("park-1".into()));
        assert_eq!(save(&mut world, None, false), Ok("park-1".into()));
        assert_eq!(ParkSaves::open(dir.clone()).parks["park-1"].objects, bad.objects);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_stopped_mods_objects_stay_in_the_save() {
        let dir = folder("mod-objects");
        let mut world = lot(&dir);
        let at = |id: u32, name: &str| Placed { id, name: name.into(), position: [id as f32, 0.0, 0.0],
            basis: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], tint: None };
        world.insert_resource(Dropped { objects: vec![(5, "bin".into(), None), (6, "me:ramp".into(), None)] });
        world.resource_mut::<ParkSaves>().objects = vec![6, 5];
        assert!(!dirty(&world), "the order does not matter");
        world.resource_mut::<Dropped>().objects.pop();
        keep_unknown(&mut world, vec![at(6, "me:ramp")]);
        assert!(!dirty(&world), "the save has it already");
        assert_eq!(world.resource::<ParkSaves>().unknown, [SavedObject::from(at(6, "me:ramp"))]);
        // No physics here: it can not be placed again and stays kept.
        place_unknown(&mut world, "me:ramp");
        place_unknown(&mut world, "me:other");
        assert_eq!(world.resource::<ParkSaves>().unknown.len(), 1);
        keep_unknown(&mut world, vec![at(7, "me:ramp")]);
        assert!(dirty(&world), "one the save lacks");
        let id = save(&mut world, Some("Mods"), false).unwrap();
        assert!(!dirty(&world));
        let names: Vec<_> = ParkSaves::open(dir.clone()).parks[&id].objects.iter().map(|o| (o.name.clone(), o.position[0])).collect();
        assert_eq!(names, [("me:ramp".to_owned(), 6.0), ("me:ramp".to_owned(), 7.0)]);
        replaced(&mut world, 5, 9);
        assert_eq!(world.resource::<ParkSaves>().objects, [9]);
        world.resource_mut::<CurrentMap>().generation = 3;
        keep_unknown(&mut world, vec![at(8, "me:ramp")]);
        assert_eq!(world.resource::<ParkSaves>().unknown.len(), 2, "another map's objects are not the park's");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
