//! Color and style of the placed skate.PARK pieces: the targeted piece, its changes, their collision and rails.
//! docs/hails-additions/31-retail-menus.md#color-and-style-of-park-pieces
use super::park_quick_menu::Lists;
use crate::map_render::{SceneCommands, StagedAssets};
use crate::park_layout::{ParkPiece, PieceRails, Pieces};
use crate::retail_render::{ParkDraw, WorldMaterial};
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use skate_core::physics::board_world::{BoardWorld, WorldMark};
use skate_core::physics::contact::RetailContactMaterial;
use skate_data::skate_map::{SkateMap, StaticObject};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::{mpsc, Arc, Mutex};

/// The hidden root of one unplaced style variant while its render parts are read.
#[derive(Component)]
pub(crate) struct ParkVariant {
    pub template: String,
}

/// What a piece can change. Its id and placement stay.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Look {
    pub template: String,
    pub tint: [f32; 3],
    /// None: where the layout put it. An added piece always has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stand: Option<Stand>,
    /// The layout's piece was deleted.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gone: bool,
}

/// Where a piece was put: its bare placement, without the template's own matrix.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Stand {
    pub position: [f32; 3],
    pub basis: [[f32; 3]; 3],
}

impl Stand {
    fn matrix(&self) -> Mat4 {
        Mat4::from_translation(Vec3::from_array(self.position)) * Mat4::from_mat3(Mat3::from_cols_array_2d(&self.basis))
    }

    fn of(placement: &Mat4) -> Self {
        Self { position: placement.w_axis.truncate().to_array(), basis: Mat3::from_mat4(*placement).to_cols_array_2d() }
    }

    fn valid(&self) -> bool {
        self.position.iter().chain(self.basis.iter().flatten()).all(|v| v.is_finite())
            && (Mat3::from_cols_array_2d(&self.basis).determinant() - 1.0).abs() < 0.01
    }
}

/// Added pieces count up from here: park scripts hold ids as 32-bit floats, exact below 2^24.
pub(crate) const FIRST_ADDED: u32 = 0x10_0000;
const WHITE: [f32; 3] = [1.0; 3];

/// What a saved park keeps of one piece: only what differs from the layout.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedPiece {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stand: Option<Stand>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gone: bool,
}

pub(crate) type SavedPieces = BTreeMap<u32, SavedPiece>;

/// Pieces that differ from the loaded layout, by piece id.
pub(crate) type Looks = BTreeMap<u32, Look>;
/// The pieces that differ from the layout in physics; None: not there.
type Templates = BTreeMap<u32, Option<Solid>>;

#[derive(Clone, Debug, PartialEq)]
struct Solid {
    template: String,
    stand: Option<Stand>,
}

/// 828689F0: rows naming pieces that take no color.
const UNTINTED_CLASS: &str = "Hash_B318DCD18A1EDA42";
const UNTINTED_PIECE: &str = "Hash_D11EA890B771D093";
/// 828667C8: the teleporters and the spawner.
const SPECIAL_CLASS: &str = "Hash_D01B99210BA7323C";
const SPECIAL_PIECE: &str = "Hash_BCFAA75D7A7A5918";

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Rules {
    untinted: BTreeSet<u64>,
    special: BTreeSet<u64>,
}

impl Rules {
    pub(crate) fn from_collections(data: &skate_data::collections::Collections) -> Self {
        use skate_data::attrib_hash::numeric_name;
        let ids = |class: &str, field: &str| {
            let (class, field) = (numeric_name(class), numeric_name(field));
            let rows: Vec<_> = data.entries().iter().filter(|r| numeric_name(&r.class_name) == class).collect();
            rows.iter()
                .filter(|r| super::reaches_default(&rows, &r.key))
                .filter_map(|r| r.fields.iter().find(|(k, _)| numeric_name(k) == field))
                .filter_map(|(_, f)| u64::from_str_radix(&f.data, 16).ok())
                .filter(|id| *id != 0)
                .collect()
        };
        Self { untinted: ids(UNTINTED_CLASS, UNTINTED_PIECE), special: ids(SPECIAL_CLASS, SPECIAL_PIECE) }
    }

    /// The tint setter 8287E460 acts on it (Apply to all asks no more than this).
    pub(crate) fn tintable(&self, template: &str) -> bool {
        u64::from_str_radix(template, 16).is_ok_and(|id| !self.untinted.contains(&id))
    }

    /// 825D0D18.
    pub(crate) fn takes_color(&self, template: &str) -> bool {
        self.tintable(template) && u64::from_str_radix(template, 16).is_ok_and(|id| !self.special.contains(&id))
    }
}

/// One recipe piece of a style group (`<layout>.variants.json` `pieces`), in recipe order.
#[derive(Clone, Debug, Deserialize, PartialEq)]
struct Row {
    template_id: String,
    name: String,
    comp: String,
}

/// 8287E980: a name's base and its style, the index of the filter its last '_' field matches.
fn split_style<'a>(name: &'a str, filters: &[String]) -> Option<(&'a str, usize)> {
    let (base, suffix) = name.rsplit_once('_')?;
    Some((base, filters.iter().position(|f| f.eq_ignore_ascii_case(suffix))?))
}

struct Base {
    look: Look,
    /// The loaded transform, and the bare placement its template's own matrix is applied under.
    transform: [f32; 12],
    placement: Mat4,
}

/// The layout as data; stays for as long as the map does.
#[derive(Default)]
struct Table {
    rules: Rules,
    filters: Vec<String>,
    styles: Vec<String>,
    rows: Vec<Row>,
    /// Authored names of the placed templates.
    names: HashMap<String, String>,
    pieces: BTreeMap<u32, Base>,
    /// Each template's own matrix.
    locals: HashMap<String, Mat4>,
}

impl Table {
    fn style_of(&self, template: &str) -> Option<usize> {
        let row = self.rows.iter().find(|r| r.template_id == template).map(|r| &r.name);
        split_style(row.or_else(|| self.names.get(template))?, &self.filters).map(|(_, style)| style)
    }

    /// 825D0BA8; never without the variant data, which leaves nothing to change to.
    fn takes_style(&self, template: &str) -> bool {
        !self.rows.is_empty() && self.style_of(template).is_some()
    }

    /// 82877098: the piece of the same comp and name in another style; None leaves the piece as it is.
    fn restyled(&self, template: &str, style: usize) -> Option<&str> {
        let from = self.rows.iter().find(|r| r.template_id == template)?;
        let (base, now) = split_style(&from.name, &self.filters)?;
        let same = |r: &&Row| {
            r.comp.eq_ignore_ascii_case(&from.comp)
                && split_style(&r.name, &self.filters).is_some_and(|(b, s)| s == style && b.eq_ignore_ascii_case(base))
        };
        (now != style).then(|| self.rows.iter().find(same)).flatten().map(|r| r.template_id.as_str())
    }

    /// Where piece `id` stands as `template`: the loaded transform for its own, so nothing moves by a rounding.
    #[cfg(test)]
    fn transform(&self, id: u32, template: &str) -> Option<[f32; 12]> {
        self.pose(id, template, None)
    }

    fn pose(&self, id: u32, template: &str, stand: Option<Stand>) -> Option<[f32; 12]> {
        let base = self.pieces.get(&id);
        if let Some(base) = base.filter(|b| stand.is_none() && b.look.template == template) {
            return Some(base.transform);
        }
        let placement = stand.map(|s| s.matrix()).or_else(|| Some(base?.placement))?;
        let m = (placement * *self.locals.get(template)?).to_cols_array_2d();
        Some(std::array::from_fn(|i| m[i / 3][i % 3]))
    }

    fn stand(&self, id: u32, look: &Look) -> Option<Stand> {
        look.stand.or_else(|| Some(Stand::of(&self.pieces.get(&id)?.placement)))
    }

    fn original(&self) -> Looks {
        self.pieces.iter().map(|(id, b)| (*id, b.look.clone())).collect()
    }
}

/// A template's triangles in model space, for the pick.
struct PickMesh {
    triangles: Vec<[Vec3; 3]>,
    min: Vec3,
    max: Vec3,
}

impl PickMesh {
    fn new(triangles: Vec<[Vec3; 3]>) -> Self {
        let points = || triangles.iter().flatten().copied();
        let (min, max) = (points().fold(Vec3::MAX, Vec3::min), points().fold(Vec3::MIN, Vec3::max));
        Self { triangles, min, max }
    }

    /// The nearest hit of `origin + direction * t`, 0 <= t < `limit`.
    fn hit(&self, origin: Vec3, direction: Vec3, limit: f32) -> Option<f32> {
        let inverse = direction.recip();
        let (a, b) = ((self.min - origin) * inverse, (self.max - origin) * inverse);
        // A direction component of zero gives infinities (or NaN on the face itself, which min / max drop).
        let (near, far) = (a.min(b).max_element().max(0.0), a.max(b).min_element().min(limit));
        if near > far {
            return None;
        }
        let mut best = limit;
        for [p, q, r] in &self.triangles {
            let (e, f) = (*q - *p, *r - *p);
            let h = direction.cross(f);
            let det = e.dot(h);
            if det.abs() < 1e-12 {
                continue;
            }
            let s = origin - *p;
            let u = s.dot(h) / det;
            let k = s.cross(e);
            let (v, t) = (direction.dot(k) / det, f.dot(k) / det);
            if u >= 0.0 && v >= 0.0 && u + v <= 1.0 && (0.0..best).contains(&t) {
                best = t;
            }
        }
        (best < limit).then_some(best)
    }
}

fn template_of(object: &StaticObject) -> &str {
    object.name.split('/').next().unwrap_or_default()
}

struct Package {
    map: SkateMap,
    objects: Vec<StaticObject>,
    shapes: BTreeMap<String, crate::skate_world::PropShape>,
    rails: BTreeMap<String, Vec<crate::grind_world::props::PropRail>>,
    /// Templates that stay out of the fused set (`IgnoreFuser`).
    unfused: BTreeSet<String>,
    /// Templates with `AllowCollision`.
    yielding: BTreeSet<String>,
    meshes: HashMap<String, PickMesh>,
}

impl Package {
    fn load(path: &Path) -> Option<(Self, serde_json::Value)> {
        let (map, objects) = crate::park_layout::read_package(path)?;
        let sidecar = path.with_extension("json");
        let value: serde_json::Value = serde_json::from_slice(&std::fs::read(&sidecar).ok()?).ok()?;
        let rails = crate::skate_world::load_grind_rails(&sidecar).unwrap_or_else(|error| {
            warn!("SKATE_PARK_EDIT rails: {error}");
            None
        });
        let with_cap = |cap: &str| value["instances"].as_array().into_iter().flatten()
            .filter(|i| crate::park_layout::cap_set(&i["caps"][cap]))
            .filter_map(|i| i["template_id"].as_str().map(str::to_owned))
            .collect();
        let (unfused, yielding) = (with_cap("IgnoreFuser"), with_cap("AllowCollision"));
        let mut meshes = HashMap::new();
        for object in &objects {
            meshes.entry(template_of(object).to_owned()).or_insert_with(|| {
                let range = object.first_index as usize..(object.first_index + object.index_count) as usize;
                let point = |i: u32| Vec3::from_array(map.geometry.vertices[i as usize].position);
                PickMesh::new(map.geometry.indices[range].chunks_exact(3).map(|t| [point(t[0]), point(t[1]), point(t[2])]).collect())
            });
        }
        let shapes = crate::skate_world::load_collision_shapes(&sidecar);
        Some((Self { map, objects, shapes, rails: rails.unwrap_or_default(), unfused, yielding, meshes }, value))
    }

    /// An empty park: no pieces, and the textures of the layout it takes its lightmap from.
    fn empty(directory: &Path, layout: &str) -> Option<(Self, serde_json::Value)> {
        let sidecar: serde_json::Value = serde_json::from_slice(&std::fs::read(directory.join(format!("{layout}.json"))).ok()?).ok()?;
        let (map, _) = crate::park_layout::read_package(&directory.join(format!("{}.skate", sidecar["lightmap_from"].as_str()?)))?;
        let package = Self {
            map, objects: Vec::new(), shapes: BTreeMap::new(), rails: BTreeMap::new(), unfused: BTreeSet::new(), yielding: BTreeSet::new(),
            meshes: HashMap::new(),
        };
        Some((package, sidecar))
    }

    fn model(&self, template: &str) -> Option<&StaticObject> {
        self.objects.iter().find(|o| template_of(o) == template)
    }
}

/// The layout's packages, held while something can still change.
struct Source {
    placed: Package,
    variants: Option<Package>,
    /// Every terrain piece of the dropper's catalog.
    terrain: Option<Package>,
    fuse: crate::park_layout::FuseRules,
}

impl Source {
    fn packages(&self) -> impl Iterator<Item = &Package> {
        std::iter::once(&self.placed).chain(&self.variants).chain(&self.terrain)
    }

    fn solid(&self, table: &Table, id: u32, solid: &Solid) -> Option<(&Package, StaticObject)> {
        let (package, model) = self.packages().find_map(|p| Some((p, p.model(&solid.template)?)))?;
        let transform = table.pose(id, &solid.template, solid.stand)?;
        Some((package, StaticObject { id, transform, ..model.clone() }))
    }

    /// The layout's pieces for physics with `changed` ones replaced, in layout order (the fuse depends on it).
    fn pieces(&self, table: &Table, changed: &Templates) -> Pieces {
        let mut out = Pieces {
            collision: Vec::new(), ranges: Vec::new(), materials: self.placed.map.materials.iter().map(copy_material).collect(),
            rails: Vec::new(), fuse: self.fuse, unfused: Vec::new(), tags: Vec::new(),
        };
        let mut offsets: Vec<(*const Package, u32)> = vec![(&self.placed, 0)];
        for package in self.packages().skip(1) {
            offsets.push((package, out.materials.len() as u32));
            out.materials.extend(package.map.materials.iter().map(copy_material));
        }
        let mut runs: Vec<(&Package, Vec<StaticObject>)> = Vec::new();
        let own = self.placed.objects.iter().filter_map(|object| match changed.get(&object.id) {
            Some(None) => None,
            Some(Some(solid)) => Some(self.solid(table, object.id, solid).unwrap_or_else(|| (&self.placed, object.clone()))),
            None => Some((&self.placed, object.clone())),
        });
        let added = changed.iter().filter(|(id, _)| !table.pieces.contains_key(*id));
        for (package, object) in own.chain(added.filter_map(|(id, solid)| self.solid(table, *id, solid.as_ref()?))) {
            if let Some(rails) = package.rails.get(template_of(&object)) {
                out.rails.push(PieceRails { piece: object.id, segments: crate::park_layout::pose_rails(object.id, &object.transform, rails) });
            }
            match runs.last_mut() {
                Some((last, objects)) if std::ptr::eq(*last, package) => objects.push(object),
                _ => runs.push((package, vec![object])),
            }
        }
        for (package, objects) in runs {
            let (mut collision, instances, tags) = crate::skate_world::posed_collision(&package.map, &objects, &package.shapes);
            let first = offsets.iter().find(|(p, _)| std::ptr::eq(*p, package)).map_or(0, |(_, first)| *first);
            collision.iter_mut().filter(|c| c.material != 0).for_each(|c| c.material += first);
            let offset = out.collision.len();
            out.tags.resize(offset, Default::default());
            out.tags.extend(tags);
            out.collision.extend(collision);
            for instance in instances {
                out.unfused.push(package.unfused.contains(template_of(&objects[instance.object])));
                out.ranges.push(instance.range.start + offset..instance.range.end + offset);
            }
        }
        out
    }
}

fn copy_material(m: &skate_data::skate_map::Material) -> skate_data::skate_map::Material {
    skate_data::skate_map::Material {
        name: m.name.clone(), flags: m.flags, friction: m.friction, restitution: m.restitution, color: m.color,
        roughness: m.roughness, emissive: m.emissive, textures: m.textures, indirect_strength: m.indirect_strength,
        alpha_mode: m.alpha_mode, alpha_cutoff: m.alpha_cutoff, audio: m.audio, physics: m.physics, pattern: m.pattern,
        depth_layer: m.depth_layer, retail_definition: m.retail_definition.clone(),
    }
}

struct Loaded {
    source: Source,
    table: Table,
    draw: ParkDraw,
}

/// Give the terrain library's materials the park's projected lightmap, which the layout's own pieces come with.
fn bind_lightmap(library: &mut SkateMap, park: &SkateMap, name: Option<&str>) {
    let Some(texture) = name.and_then(|n| park.textures.iter().find(|t| t.name == n)) else { return };
    library.textures.push(skate_data::skate_map::Texture {
        name: texture.name.clone(), width: texture.width, height: texture.height, color_space: texture.color_space, rgba: texture.rgba.clone(),
    });
    let index = library.textures.len() as u32;
    library.materials.iter_mut().for_each(|m| m.textures[1] = index);
}

fn load(assets: &Path, layout: &str) -> Result<Loaded, String> {
    let directory = crate::park_layout::directory(assets);
    let path = directory.join(format!("{layout}.skate"));
    let read = if path.is_file() { Package::load(&path) } else { Package::empty(&directory, layout) };
    let (placed, sidecar) = read.ok_or_else(|| format!("{}: not read", path.display()))?;
    let variants = directory.join(format!("{layout}.variants.skate"));
    // Absent on an install from before the variants were exported: colors only.
    let variants = variants.is_file().then(|| Package::load(&variants)).flatten();
    let data = skate_data::collections::Collections::load(assets)?;
    let lists = Lists::from_collections(&data);
    let mut table = Table { rules: Rules::from_collections(&data), filters: lists.filters, styles: lists.styles, ..Default::default() };
    let draws = crate::park_layout::draws_of(&sidecar);
    let mut placements = HashMap::new();
    for instance in sidecar["instances"].as_array().into_iter().flatten() {
        let matrix: Option<[[f32; 4]; 4]> = serde_json::from_value(instance["matrix"].clone()).ok();
        if let (Some(id), Some(matrix)) = (crate::park_layout::instance_id(instance), matrix) {
            placements.insert(id, Mat4::from_cols_array_2d(&matrix));
        }
    }
    for object in &placed.objects {
        let (template, name) = object.name.split_once('/').unwrap_or((object.name.as_str(), ""));
        let whole = crate::skate_world::prop_affine(&object.transform);
        let placement = placements.get(&object.id).copied().unwrap_or(whole);
        table.names.entry(template.to_owned()).or_insert_with(|| name.to_owned());
        table.locals.entry(template.to_owned()).or_insert_with(|| placement.inverse() * whole);
        let tint = draws.get(&object.id).map_or([1.0; 3], |d| d.tint.truncate().to_array());
        table.pieces.insert(object.id, Base { look: Look { template: template.to_owned(), tint, ..Default::default() }, transform: object.transform, placement });
    }
    let variants = variants.map(|(package, sidecar)| {
        for object in &package.objects {
            table.locals.insert(template_of(object).to_owned(), crate::skate_world::prop_affine(&object.transform));
        }
        table.rows = serde_json::from_value(sidecar["pieces"].clone()).unwrap_or_default();
        package
    });
    let terrain = super::directory(assets).join("object-dropper.terrain.skate");
    let terrain = terrain.is_file().then(|| Package::load(&terrain)).flatten().map(|(mut package, rows)| {
        bind_lightmap(&mut package.map, &placed.map, sidecar["projected_lightmap"]["texture_id"].as_str());
        for object in &package.objects {
            let (template, name) = object.name.split_once('/').unwrap_or((object.name.as_str(), ""));
            table.names.entry(template.to_owned()).or_insert_with(|| name.to_owned());
            table.locals.entry(template.to_owned()).or_insert_with(|| crate::skate_world::prop_affine(&object.transform));
        }
        // The whole recipe: added pieces have styles that no piece of this layout has.
        if let Ok(rows) = serde_json::from_value(rows["pieces"].clone()) {
            table.rows = rows;
        }
        package
    });
    let draw = draws.values().next().copied().unwrap_or_else(|| {
        let world = serde_json::json!({ "shadow_colours": sidecar["shadow_colours"], "projected_lightmap": sidecar["projected_lightmap"],
            "instances": [{ "instance_id": "0" }] });
        crate::park_layout::draws_of(&world).remove(&0).unwrap_or_default()
    });
    let fuse = crate::park_layout::fuse_rules(&path.with_extension("json"));
    info!("SKATE_PARK_EDIT {layout}: pieces={} styled_templates={} variants={}", table.pieces.len(), table.rows.len(),
        variants.as_ref().map_or(0, |v| v.objects.len()));
    Ok(Loaded { source: Source { placed, variants, terrain, fuse }, table, draw })
}

#[derive(Clone)]
struct Part {
    mesh: Mesh3d,
    material: Handle<WorldMaterial>,
    aabb: Option<Aabb>,
    layers: Option<RenderLayers>,
}

/// The pieces' collision and rails with `templates` replaced.
struct Built {
    templates: Templates,
    world: BoardWorld,
    props_only: Option<BoardWorld>,
    rails: Vec<PieceRails>,
    /// The pieces as loaded: finds where they start in the live world the first time.
    loaded: Option<BoardWorld>,
}

fn build(source: &Source, table: &Table, templates: Templates, first: bool, material: RetailContactMaterial) -> Result<Built, String> {
    use crate::skate_world::{pieces_world, props_only_world};
    let pieces = source.pieces(table, &templates);
    let loaded = first.then(|| pieces_world(&source.pieces(table, &Templates::new()), material)).transpose()?;
    Ok(Built {
        world: pieces_world(&pieces, material)?,
        props_only: props_only_world(&pieces, material)?,
        rails: pieces.rails,
        loaded,
        templates,
    })
}

/// One mod's change to one piece, and what to put back when the mod ends.
struct ModLook {
    owner: String,
    id: u32,
    before: Look,
    set: Look,
}

struct Waiting {
    owner: String,
    id: u32,
    tint: Option<[f32; 3]>,
    style: Option<String>,
}

type Receiver<T> = Mutex<mpsc::Receiver<Result<T, String>>>;

#[derive(Resource, Default)]
pub(crate) struct ParkEdit {
    generation: Option<u64>,
    layout: Option<String>,
    open: bool,
    /// A park tutorial needs the layout's data with the dropper closed.
    keep: bool,
    /// The style page is up: its previews keep the old collision until the page is left.
    pub previewing: bool,
    source: Option<Arc<Source>>,
    loading: Option<Receiver<Loaded>>,
    failed: bool,
    table: Arc<Table>,
    draw: ParkDraw,
    /// Every piece as it is now; empty until the layout was read.
    looks: Looks,
    parts: HashMap<String, Arc<[Part]>>,
    mods: Vec<ModLook>,
    waiting: Vec<Waiting>,
    /// A saved park's pieces until the layout's data is read; they stay here when it can not be.
    wanted: Option<SavedPieces>,
    /// Saved pieces this install can not show: written back with the next save.
    unknown: SavedPieces,
    /// The player's changes as last loaded or saved.
    saved: Looks,
    /// The templates may differ from the ones in physics.
    dirty: bool,
    installed: Templates,
    /// Pieces in the dropper's hand: out of physics until they are placed.
    hand: BTreeSet<u32>,
    /// Counts the changes of the pieces outside the hand, and of the hand.
    revision: u64,
    terrain_shown: bool,
    mark: Option<WorldMark>,
    job: Option<Receiver<Built>>,
    built: Option<Box<Built>>,
}

impl ParkEdit {
    fn base(&self, id: u32) -> Option<&Look> {
        self.table.pieces.get(&id).map(|b| &b.look)
    }

    fn changed(&self) -> Looks {
        self.looks.iter().filter(|(id, look)| self.base(**id) != Some(*look)).map(|(id, l)| (*id, l.clone())).collect()
    }

    fn templates(&self) -> Templates {
        fn solid(l: &Look) -> Option<Solid> {
            (!l.gone).then(|| Solid { template: l.template.clone(), stand: l.stand })
        }
        let mut out: Templates = self.changed().into_iter()
            .map(|(id, l)| (id, solid(&l)))
            .filter(|(id, now)| self.base(*id).map(solid).as_ref() != Some(now))
            .collect();
        for id in &self.hand {
            if self.table.pieces.contains_key(id) {
                out.insert(*id, None);
            } else {
                out.remove(id);
            }
        }
        out
    }

    /// The pieces that are there.
    fn standing(&self) -> impl Iterator<Item = (u32, &Look)> {
        self.looks.iter().filter(|(_, l)| !l.gone).map(|(id, l)| (*id, l))
    }

    fn drawn(&self, look: &Look) -> ParkDraw {
        ParkDraw { tint: Vec3::from_array(look.tint).extend(1.0), ..self.draw }
    }

    fn free_id(&self) -> u32 {
        (FIRST_ADDED..).find(|id| !self.looks.contains_key(id) && !self.unknown.contains_key(id)).unwrap_or(FIRST_ADDED)
    }

    fn working(&self) -> bool {
        self.loading.is_some() || self.job.is_some() || self.built.is_some() || self.dirty || !self.waiting.is_empty()
            || (self.wanted.is_some() && !self.failed)
    }

    /// The pieces the player changed: a mod's look counts as the one it covers.
    fn players(&self) -> Looks {
        self.looks.iter()
            .filter_map(|(id, look)| {
                let own = self.mods.iter().rev().filter(|m| m.id == *id).fold(look, |now, m| if m.set == *now { &m.before } else { now });
                (self.base(*id) != Some(own)).then(|| (*id, own.clone()))
            })
            .collect()
    }

    /// The look a saved piece stands for; None when the piece, its model or its color is not there.
    fn resolve(&self, id: u32, saved: &SavedPiece) -> Option<Look> {
        let base = self.base(id);
        if saved.stand.is_some_and(|s| !s.valid()) || (base.is_none() && saved.stand.is_none()) {
            return None;
        }
        let template = saved.template.as_ref().or(base.map(|b| &b.template))?;
        if base.is_none_or(|b| b.template != *template)
            && !(self.parts.contains_key(template) && self.table.pose(id, template, saved.stand).is_some()) {
            return None;
        }
        if saved.color.is_some_and(|c| !self.table.rules.tintable(template) || c.iter().any(|v| !v.is_finite() || *v < 0.0)) {
            return None;
        }
        let tint = saved.color.or(base.map(|b| b.tint)).unwrap_or(WHITE);
        Some(Look { template: template.clone(), tint, stand: saved.stand, gone: saved.gone && base.is_some() })
    }
}

/// Run `f` on the edit state beside the world; None without one.
fn with<R>(world: &mut World, f: impl FnOnce(&mut World, &mut ParkEdit) -> R) -> Option<R> {
    let mut edit = world.remove_resource::<ParkEdit>()?;
    let out = f(world, &mut edit);
    world.insert_resource(edit);
    Some(out)
}

/// A new map brings its own pieces, collision and layout; nothing carries over.
fn sync(world: &World, edit: &mut ParkEdit) {
    let Some(map) = world.get_resource::<crate::map_transition::CurrentMap>() else { return };
    if edit.generation != Some(map.generation) {
        *edit = ParkEdit { generation: Some(map.generation), layout: map.layout.clone(), open: edit.open, keep: edit.keep, ..Default::default() };
    }
}

fn start_load(world: &World, edit: &mut ParkEdit) {
    let (Some(layout), None, None, false) = (&edit.layout, &edit.source, &edit.loading, edit.failed) else { return };
    let (assets, layout) = (world.resource::<crate::config::Config>().asset_root.clone(), layout.clone());
    edit.loading = spawn("park edit", move || load(&assets, &layout));
    edit.failed = edit.loading.is_none();
}

fn spawn<T: Send + 'static>(name: &str, work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Option<Receiver<T>> {
    let (send, receive) = mpsc::channel();
    match std::thread::Builder::new().name(name.into()).spawn(move || {
        let _ = send.send(work());
    }) {
        Ok(_) => Some(Mutex::new(receive)),
        Err(error) => {
            warn!("SKATE_PARK_EDIT: {error}");
            None
        }
    }
}

fn receive<T>(slot: &mut Option<Receiver<T>>) -> Option<Result<T, String>> {
    let result = match slot.as_ref()?.lock().map(|r| r.try_recv()) {
        Ok(Err(mpsc::TryRecvError::Empty)) => return None,
        Ok(Ok(result)) => result,
        _ => Err("the worker stopped".into()),
    };
    *slot = None;
    Some(result)
}

/// The dropper opened: read the layout's data in the background.
pub(crate) fn begin(world: &mut World) {
    world.get_resource_or_init::<ParkEdit>();
    with(world, |world, edit| {
        edit.open = true;
        sync(world, edit);
        start_load(world, edit);
    });
}

pub(crate) fn end(world: &mut World) {
    with(world, |_, edit| (edit.open, edit.previewing) = (false, false));
}

/// Keep the layout's data in memory with the dropper closed, or let it go again. True once the park's pieces are known
/// and stand as they should, or when this map has none.
pub(crate) fn keep(world: &mut World, on: bool) -> bool {
    world.get_resource_or_init::<ParkEdit>();
    with(world, |world, edit| {
        edit.keep = on;
        sync(world, edit);
        if on {
            start_load(world, edit);
        }
        edit.failed || edit.layout.is_none() || (edit.source.is_some() && edit.wanted.is_none())
    })
    .unwrap_or(true)
}

pub(crate) fn busy(edit: Option<Res<ParkEdit>>) -> bool {
    edit.is_some_and(|e| e.working() || (e.source.is_some() && !e.open && !e.keep))
}

pub(crate) fn update(world: &mut World) {
    with(world, |world, edit| {
        sync(world, edit);
        match receive(&mut edit.loading) {
            Some(Ok(loaded)) => take_loaded(world, edit, loaded),
            Some(Err(error)) => {
                warn!("SKATE_PARK_EDIT: {error}");
                edit.failed = true;
            }
            None => {}
        }
        if edit.failed || edit.layout.is_none() {
            edit.waiting.clear();
            edit.dirty = false;
        }
        if edit.source.is_none() {
            if edit.dirty || edit.wanted.is_some() || !edit.waiting.is_empty() {
                start_load(world, edit);
            }
            return;
        }
        take_wanted(world, edit);
        for w in std::mem::take(&mut edit.waiting) {
            if let Err(error) = change(world, edit, &w.owner, w.id, w.tint, w.style.as_deref()) {
                warn!("SKATE_PARK_EDIT {}: {error}", w.owner);
            }
        }
        rebuild(world, edit);
        if !edit.open && !edit.keep && !edit.working() {
            edit.source = None;
        }
    });
}

fn take_loaded(world: &mut World, edit: &mut ParkEdit, loaded: Loaded) {
    if edit.looks.is_empty() {
        edit.revision += 1;
        edit.looks = loaded.table.original();
        edit.draw = loaded.draw;
        edit.table = Arc::new(loaded.table);
        let mut roots: Vec<(String, Entity)> = world.query::<(Entity, &ParkPiece)>().iter(world).map(|(e, p)| (p.template.clone(), e)).collect();
        let shown = loaded.source.variants.as_ref().map(|v| spawn_variants(world, v)).unwrap_or_default();
        roots.extend(shown.iter().cloned());
        for (template, root) in roots {
            if !edit.parts.contains_key(&template) {
                edit.parts.insert(template, parts_of(world, root));
            }
        }
        for (_, root) in shown {
            world.despawn(root);
        }
    }
    edit.source = Some(Arc::new(loaded.source));
}

/// Lay a saved park's pieces over the loaded layout, before any mod's change.
fn take_wanted(world: &mut World, edit: &mut ParkEdit) {
    let Some(wanted) = edit.wanted.take() else { return };
    show_terrain(world, edit, wanted.values().filter_map(|p| p.template.as_deref()));
    let mut looks = Looks::new();
    for (id, piece) in wanted {
        match edit.resolve(id, &piece) {
            Some(look) => {
                looks.insert(id, look);
            }
            None => {
                edit.unknown.insert(id, piece);
            }
        }
    }
    info!("SKATE_PARK_SAVE pieces: {} restored, {} not in this install", looks.len(), edit.unknown.len());
    apply(world, edit, looks);
    edit.saved = edit.players();
}

/// Restore a saved park's pieces on the map that just loaded, once the layout's data is read.
pub(crate) fn restore_saved(world: &mut World, pieces: SavedPieces) {
    if pieces.is_empty() {
        return;
    }
    world.get_resource_or_init::<ParkEdit>();
    with(world, |world, edit| {
        sync(world, edit);
        edit.wanted = Some(pieces);
        start_load(world, edit);
    });
}

/// The player's pieces for a save, the ones this install can not show included.
pub(crate) fn saved_pieces(world: &World) -> SavedPieces {
    let Some(edit) = world.get_resource::<ParkEdit>() else { return SavedPieces::new() };
    let mut out = edit.unknown.clone();
    out.extend(edit.wanted.iter().flatten().map(|(id, piece)| (*id, piece.clone())));
    for (id, look) in edit.players() {
        let base = edit.base(id);
        out.insert(id, SavedPiece {
            color: (look.tint != base.map_or(WHITE, |b| b.tint)).then_some(look.tint),
            template: base.is_none_or(|b| b.template != look.template).then_some(look.template),
            stand: look.stand,
            gone: look.gone,
        });
    }
    out
}

/// The player changed a piece since the park was loaded or saved.
pub(crate) fn unsaved(world: &World) -> bool {
    world.get_resource::<ParkEdit>().is_some_and(|e| e.players() != e.saved)
}

pub(crate) fn mark_saved(world: &mut World) {
    with(world, |_, edit| edit.saved = edit.players());
}

fn spawn_variants(world: &mut World, package: &Package) -> Vec<(String, Entity)> {
    let assets = world.resource::<crate::config::Config>().asset_root.clone();
    let district = world.get_resource::<crate::map_transition::CurrentMap>().map(|m| m.name.clone()).unwrap_or_default();
    let environment = crate::retail_sky::SkyPackage::load(&assets, &district).map(|s| s.environment()).unwrap_or_default();
    let tuning = crate::retail_render::MaterialTuning::load(&assets);
    let mut meshes = StagedAssets::<Mesh>::staged(world);
    let mut materials = StagedAssets::<WorldMaterial>::staged(world);
    let mut images = StagedAssets::<Image>::staged(world);
    let mut buffers = StagedAssets::<bevy::render::storage::ShaderStorageBuffer>::staged(world);
    let mut commands = SceneCommands::default();
    crate::skate_world::spawn_instances(&package.map, &package.objects, &tuning, &environment, &mut commands, &mut meshes,
        &mut materials, &mut images, &mut buffers, crate::skate_world::InstanceKind::ParkVariants);
    meshes.publish_now(world);
    images.publish_now(world);
    materials.publish_now(world);
    buffers.publish_now(world);
    commands.apply_now(world);
    world.query::<(Entity, &ParkVariant)>().iter(world).map(|(e, v)| (v.template.clone(), e)).collect()
}

/// Read the terrain library's render parts the first time one of `templates` has none.
fn show_terrain<'a>(world: &mut World, edit: &mut ParkEdit, mut templates: impl Iterator<Item = &'a str>) {
    if edit.terrain_shown || templates.all(|t| edit.parts.contains_key(t)) {
        return;
    }
    let Some(source) = edit.source.clone() else { return };
    let Some(terrain) = &source.terrain else { return };
    edit.terrain_shown = true;
    for (template, root) in spawn_variants(world, terrain) {
        if !edit.parts.contains_key(&template) {
            edit.parts.insert(template, parts_of(world, root));
        }
        world.despawn(root);
    }
}

/// `template`'s bare model in the park's look, for the catalog's preview.
pub(crate) fn spawn_model(world: &mut World, template: &str) -> Option<Entity> {
    with(world, |world, edit| {
        show_terrain(world, edit, std::iter::once(template));
        let parts = edit.parts.get(template)?.clone();
        let draw = edit.drawn(&Look { template: template.to_owned(), tint: [1.0; 3], ..Default::default() });
        let mut made = Tinted::new();
        let root = world.spawn((AddedPiece, Transform::default(), Visibility::default())).id();
        for part in parts.iter() {
            let material = tinted(world, &mut made, &part.material, draw);
            let mut child = world.spawn((part.mesh.clone(), MeshMaterial3d(material), Transform::default(), ChildOf(root)));
            if let Some(aabb) = part.aabb {
                child.insert(aabb);
            }
        }
        Some(root)
    })?
}

/// An added piece's root; it goes with its map ([`forget_added`]).
#[derive(Component)]
struct AddedPiece;

pub(crate) fn forget_added(world: &mut World) {
    let roots: Vec<Entity> = world.query_filtered::<Entity, With<AddedPiece>>().iter(world).collect();
    for root in roots {
        world.despawn(root);
    }
}

fn children(world: &World, root: Entity) -> Vec<Entity> {
    world.get::<Children>(root).map(|c| c.iter().collect()).unwrap_or_default()
}

fn parts_of(world: &World, root: Entity) -> Arc<[Part]> {
    children(world, root)
        .into_iter()
        .filter_map(|child| {
            let e = world.get_entity(child).ok()?;
            Some(Part {
                mesh: e.get::<Mesh3d>()?.clone(),
                material: e.get::<MeshMaterial3d<WorldMaterial>>()?.0.clone(),
                aabb: e.get::<Aabb>().copied(),
                layers: e.get::<RenderLayers>().cloned(),
            })
        })
        .collect()
}

/// One material per base and tint in one change, so pieces keep sharing them.
type Tinted = HashMap<(AssetId<WorldMaterial>, [u32; 3]), Handle<WorldMaterial>>;

fn tinted(world: &mut World, made: &mut Tinted, base: &Handle<WorldMaterial>, draw: ParkDraw) -> Handle<WorldMaterial> {
    let key = (base.id(), draw.tint.truncate().to_array().map(f32::to_bits));
    if let Some(handle) = made.get(&key) {
        return handle.clone();
    }
    let mut materials = world.resource_mut::<Assets<WorldMaterial>>();
    let Some(mut material) = materials.get(base).cloned() else { return base.clone() };
    material.shared.park = draw;
    let handle = materials.add(material);
    made.insert(key, handle.clone());
    handle
}

/// Give pieces new looks: tint and model at once, collision and rails through [`rebuild`].
fn apply(world: &mut World, edit: &mut ParkEdit, looks: Looks) {
    show_terrain(world, edit, looks.values().map(|l| l.template.as_str()));
    let mut entities: HashMap<u32, Entity> = world.query::<(Entity, &ParkPiece)>().iter(world).map(|(e, p)| (p.id, e)).collect();
    let mut made = Tinted::new();
    for (id, look) in looks {
        let now = edit.looks.get(&id).cloned();
        if now.as_ref() == Some(&look) {
            continue;
        }
        let Some(transform) = edit.table.pose(id, &look.template, look.stand) else { continue };
        let root = match (entities.get(&id), &now) {
            (Some(root), _) => *root,
            (None, None) if edit.parts.contains_key(&look.template) => {
                let name = Name::new(format!("added {} {id}", look.template));
                let root = world.spawn((name, ParkPiece { id, template: look.template.clone() }, AddedPiece, Transform::default(), Visibility::default())).id();
                entities.insert(id, root);
                root
            }
            _ => continue,
        };
        let draw = edit.drawn(&look);
        let place = Transform::from_matrix(crate::skate_world::prop_affine(&transform));
        if now.as_ref().is_none_or(|now| now.template != look.template) {
            let Some(parts) = edit.parts.get(&look.template).cloned() else { continue };
            for child in children(world, root) {
                world.despawn(child);
            }
            for part in parts.iter() {
                let material = tinted(world, &mut made, &part.material, draw);
                let mut child = world.spawn((part.mesh.clone(), MeshMaterial3d(material), Transform::default(), ChildOf(root)));
                if let Some(aabb) = part.aabb {
                    child.insert(aabb);
                }
                if let Some(layers) = part.layers.clone() {
                    child.insert(layers);
                }
            }
            let mut entity = world.entity_mut(root);
            entity.insert(place);
            if let Some(mut piece) = entity.get_mut::<ParkPiece>() {
                piece.template.clone_from(&look.template);
            }
            edit.dirty = true;
        } else if now.as_ref().is_some_and(|now| now.tint != look.tint) {
            paint(world, &mut made, root, draw);
        }
        if let Some(now) = now.filter(|now| now.stand != look.stand || now.gone != look.gone) {
            let mut entity = world.entity_mut(root);
            entity.insert(place);
            if now.gone != look.gone {
                entity.insert(if look.gone { Visibility::Hidden } else { Visibility::Inherited });
            }
            // In hand it is out of physics already.
            edit.dirty |= !edit.hand.contains(&id);
        }
        edit.revision += u64::from(!edit.hand.contains(&id));
        edit.looks.insert(id, look);
    }
}

fn paint(world: &mut World, made: &mut Tinted, root: Entity, draw: ParkDraw) {
    for child in children(world, root) {
        let Some(base) = world.get::<MeshMaterial3d<WorldMaterial>>(child).map(|m| m.0.clone()) else { continue };
        let material = tinted(world, made, &base, draw);
        world.entity_mut(child).insert(MeshMaterial3d(material));
    }
}

/// Take added pieces away for good.
fn discard(world: &mut World, edit: &mut ParkEdit, ids: &[u32]) {
    let roots: Vec<Entity> = world.query::<(Entity, &ParkPiece)>().iter(world).filter(|(_, p)| ids.contains(&p.id)).map(|(e, _)| e).collect();
    for root in roots {
        world.despawn(root);
    }
    for id in ids {
        edit.looks.remove(id);
        edit.hand.remove(id);
    }
    edit.dirty |= !ids.is_empty();
    edit.revision += u64::from(!ids.is_empty());
}

/// Whether the dropper can place terrain here: a park, with the terrain library read.
pub(crate) fn has_terrain(world: &World) -> bool {
    world.get_resource::<ParkEdit>().is_some_and(|e| e.source.as_ref().is_some_and(|s| s.terrain.is_some()))
}

/// A new piece of `template` at `stand`.
pub(crate) fn add(world: &mut World, template: &str, tint: Option<[f32; 3]>, stand: Stand) -> Result<u32, String> {
    with(world, |world, edit| {
        if edit.source.is_none() {
            return Err("the park pieces are not read yet".to_owned());
        }
        let id = edit.free_id();
        let look = Look { template: template.to_owned(), tint: tint.unwrap_or(WHITE), stand: Some(stand), gone: false };
        apply(world, edit, [(id, look)].into());
        edit.looks.contains_key(&id).then_some(id).ok_or_else(|| format!("no terrain model {template}"))
    })
    .unwrap_or_else(|| Err("no park pieces".into()))
}

pub(crate) fn move_piece(world: &mut World, id: u32, stand: Stand) {
    with(world, |world, edit| {
        if let Some(look) = edit.looks.get(&id).cloned() {
            apply(world, edit, [(id, Look { stand: Some(stand), ..look })].into());
        }
    });
}

/// Delete a piece: an added one is forgotten, one of the layout's stays known as gone.
pub(crate) fn remove(world: &mut World, id: u32) -> bool {
    with(world, |world, edit| {
        let Some(look) = edit.looks.get(&id).filter(|l| !l.gone).cloned() else { return false };
        if edit.table.pieces.contains_key(&id) {
            edit.hand.remove(&id);
            apply(world, edit, [(id, Look { gone: true, ..look })].into());
            edit.dirty = true;
        } else {
            discard(world, edit, &[id]);
        }
        true
    })
    .unwrap_or(false)
}

/// The pieces in the dropper's hand now.
pub(crate) fn set_hand(world: &mut World, ids: impl Iterator<Item = u32>) {
    let Some(mut edit) = world.get_resource_mut::<ParkEdit>() else { return };
    let hand: BTreeSet<u32> = ids.filter(|id| edit.looks.contains_key(id)).collect();
    if edit.hand != hand {
        edit.hand = hand;
        edit.dirty = true;
        edit.revision += 1;
    }
}

/// The same as long as the map, the pieces outside the hand and the hand are.
pub(crate) type Stamp = (Option<u64>, u64);

pub(crate) fn stamp(world: &World) -> Stamp {
    world.get_resource::<ParkEdit>().map_or((None, 0), |e| (e.generation, e.revision))
}

/// Collision has caught up with the pieces.
pub(crate) fn settled(world: &World) -> bool {
    world.get_resource::<ParkEdit>().is_none_or(|e| !e.dirty && e.job.is_none() && e.built.is_none())
}

pub(crate) fn is_piece(world: &World, id: u32) -> bool {
    world.get_resource::<ParkEdit>().is_some_and(|e| e.looks.get(&id).is_some_and(|l| !l.gone))
}

/// The pieces that are there, as the dropper keeps its items: the name is the recipe id.
pub(crate) fn placed(world: &World) -> Vec<super::Placed> {
    let Some(edit) = world.get_resource::<ParkEdit>() else { return Vec::new() };
    edit.standing()
        .filter_map(|(id, l)| {
            let Stand { position, basis } = edit.table.stand(id, l)?;
            Some(super::Placed { id, name: l.template.clone(), position, basis, tint: Some(l.tint) })
        })
        .collect()
}

/// The templates of the pieces that are there, one entry per piece.
pub(crate) fn templates_of(world: &World) -> impl Iterator<Item = (u32, &str)> {
    world.get_resource::<ParkEdit>().into_iter().flat_map(|e| e.standing().map(|(id, l)| (id, l.template.as_str())))
}

/// The pieces as the placement test reads them; None until the layout's data is read.
pub(crate) struct Solids<'a> {
    edit: &'a ParkEdit,
    source: &'a Source,
}

pub(crate) fn solids(world: &World) -> Option<Solids<'_>> {
    let edit = world.get_resource::<ParkEdit>()?;
    Some(Solids { edit, source: edit.source.as_deref()? })
}

impl<'a> Solids<'a> {
    pub(crate) fn template(&self, id: u32) -> Option<&'a str> {
        self.edit.looks.get(&id).filter(|l| !l.gone).map(|l| l.template.as_str())
    }

    /// 828662B8.
    pub(crate) fn flags(&self, template: &str) -> u32 {
        let special = u64::from_str_radix(template, 16).is_ok_and(|id| self.edit.table.rules.special.contains(&id));
        skate_core::park_placement::piece_flags(self.source.packages().any(|p| p.yielding.contains(template)), special)
    }

    /// The collision in the template's own frame.
    pub(crate) fn triangles(&self, template: &str) -> &'a [skate_core::park_placement::Triangle] {
        self.source.packages().find_map(|p| p.shapes.get(template)).map(|s| s.triangles.as_slice()).unwrap_or_default()
    }

    /// The middle of the template's box.
    pub(crate) fn center(&self, template: &str) -> Option<Vec3> {
        self.source.packages().find_map(|p| p.meshes.get(template)).map(|m| (m.min + m.max) * 0.5)
    }

    pub(crate) fn pose(&self, id: u32, template: &str, stand: Option<Stand>) -> Option<Mat4> {
        self.edit.table.pose(id, template, stand).map(|t| crate::skate_world::prop_affine(&t))
    }

    pub(crate) fn standing(&self) -> impl Iterator<Item = (u32, &'a str, Mat4)> + '_ {
        self.edit.standing().filter_map(|(id, l)| Some((id, l.template.as_str(), self.pose(id, &l.template, l.stand)?)))
    }
}

/// The boxes of the pieces `ids`.
pub(crate) fn boxes(world: &World, ids: &[u32]) -> Vec<(u32, super::ObjectBox)> {
    let Some((edit, source)) = world.get_resource::<ParkEdit>().and_then(|e| Some((e, e.source.as_ref()?))) else { return Vec::new() };
    ids.iter()
        .filter_map(|id| {
            let look = edit.looks.get(id)?;
            let mesh = source.packages().find_map(|p| p.meshes.get(&look.template))?;
            let m = crate::skate_world::prop_affine(&edit.table.pose(*id, &look.template, look.stand)?);
            let half = ((mesh.max - mesh.min) * 0.5).to_array();
            let columns = [m.x_axis.truncate(), m.y_axis.truncate(), m.z_axis.truncate()];
            Some((*id, super::ObjectBox {
                center: m.transform_point3((mesh.min + mesh.max) * 0.5).to_array(),
                axes: columns.map(|c| c.normalize_or_zero().to_array()),
                half: std::array::from_fn(|i| half[i] * columns[i].length()),
            }))
        })
        .collect()
}

/// Bring collision and rails after the templates: built off-thread, laid in one step once ready. The old ones stay until
/// then, and a result for templates that changed meanwhile is dropped.
fn rebuild(world: &mut World, edit: &mut ParkEdit) {
    match receive(&mut edit.job) {
        Some(Ok(built)) => edit.built = Some(Box::new(built)),
        Some(Err(error)) => {
            warn!("SKATE_PARK_EDIT collision: {error}; the old one stays");
            edit.dirty = false;
        }
        None => {}
    }
    if let Some(mut built) = edit.built.take().filter(|b| b.templates == edit.templates()) {
        match install(world, edit, &mut built) {
            Ok(true) => {
                info!("SKATE_PARK_EDIT collision: {} pieces replaced, {} triangles", built.templates.len(), built.world.triangles().len());
                edit.installed = built.templates;
            }
            Ok(false) => edit.built = Some(built),
            Err(error) => {
                warn!("SKATE_PARK_EDIT collision: {error}; the old one stays");
                edit.dirty = false;
            }
        }
    }
    if !edit.dirty || edit.previewing || edit.job.is_some() || edit.built.is_some() {
        return;
    }
    let templates = edit.templates();
    if templates == edit.installed {
        edit.dirty = false;
        return;
    }
    let Some(material) = world.get_resource::<crate::physics::GamePhysics>().map(|p| p.settings.floor_material) else { return };
    let Some(source) = edit.source.clone() else { return };
    let (table, first) = (edit.table.clone(), edit.mark.is_none());
    edit.job = spawn("park edit collision", move || build(&source, &table, templates, first, material));
    edit.dirty = edit.job.is_some();
}

/// False: not now (an NPC worker shares the world, or a challenge course lies over it).
fn install(world: &mut World, edit: &mut ParkEdit, built: &mut Built) -> Result<bool, String> {
    if world.get_resource::<crate::course_hulls::CourseHulls>().is_some_and(|c| !c.off_the_world()) {
        return Ok(false);
    }
    let mut physics = world.get_resource_mut::<crate::physics::GamePhysics>().ok_or("no physics")?;
    let mark = match (edit.mark, &built.loaded) {
        (Some(mark), _) => mark,
        (None, Some(loaded)) => physics.world().mark_before(loaded).ok_or("the world does not end with the placed pieces")?,
        (None, None) => return Err("no loaded pieces to compare".into()),
    };
    let rails = physics.grind_world().replace_pieces(&built.rails)?;
    built.world.query_metadata()?;
    match physics.truncate_courses(mark) {
        None => return Ok(false),
        Some(result) => result?,
    }
    edit.mark = Some(mark);
    physics.append_course(&built.world).ok_or("the world is shared")??;
    physics.set_grind_world(Arc::new(rails));
    if let Some(dynamics) = physics.prop_dynamics_mut() {
        dynamics.set_props_only_world(built.props_only.take());
    }
    Ok(true)
}

/// The nearest placed piece on the view ray within `reach` meters, and how far. Neither the map nor a `locked` piece hides
/// one behind it.
pub(crate) fn pick(world: &World, eye: Vec3, look: Vec3, reach: f32, locked: impl Fn(u32) -> bool) -> Option<(f32, u32)> {
    let edit = world.get_resource::<ParkEdit>()?;
    let source = edit.source.as_ref()?;
    let mut best = (reach, None);
    for (id, look_now) in edit.standing().filter(|(id, _)| !edit.hand.contains(id) && !locked(*id)) {
        let Some(mesh) = source.packages().find_map(|p| p.meshes.get(&look_now.template)) else { continue };
        let Some(transform) = edit.table.pose(id, &look_now.template, look_now.stand) else { continue };
        let inverse = crate::skate_world::prop_affine(&transform).inverse();
        if let Some(t) = mesh.hit(inverse.transform_point3(eye), inverse.transform_vector3(look), best.0) {
            best = (t, Some(id));
        }
    }
    best.1.map(|id| (best.0, id))
}

/// Whether piece `id` takes a color / a style.
pub(crate) fn takes(world: &World, id: u32) -> (bool, bool) {
    let Some(edit) = world.get_resource::<ParkEdit>() else { return (false, false) };
    edit.looks.get(&id).map_or((false, false), |l| (edit.table.rules.takes_color(&l.template), edit.table.takes_style(&l.template)))
}

pub(crate) fn look(world: &World, id: u32) -> Option<Look> {
    world.get_resource::<ParkEdit>()?.looks.get(&id).cloned()
}

/// The pieces that differ from the loaded layout, for the undo history.
pub(crate) fn changed(world: &World) -> Looks {
    world.get_resource::<ParkEdit>().map(ParkEdit::changed).unwrap_or_default()
}

/// Put every piece back to `looks`, the ones it does not name to the loaded layout.
pub(crate) fn restore(world: &mut World, looks: &Looks) {
    with(world, |world, edit| {
        let mut target = edit.table.original();
        target.extend(looks.iter().map(|(id, l)| (*id, l.clone())));
        let extra: Vec<u32> = edit.looks.keys().copied().filter(|id| !target.contains_key(id)).collect();
        discard(world, edit, &extra);
        apply(world, edit, target);
    });
}

/// Tint `id`, or every piece (825CF1A0).
pub(crate) fn color(world: &mut World, id: Option<u32>, tint: [f32; 3]) {
    with(world, |world, edit| {
        let looks = edit.standing()
            .filter(|(i, l)| id.is_none_or(|id| id == *i) && edit.table.rules.tintable(&l.template))
            .map(|(i, l)| (i, Look { tint, ..l.clone() }))
            .collect();
        apply(world, edit, looks);
    });
}

/// Turn `id`, or every piece, into its variant of style row `style` (828772A8); pieces without one stay.
pub(crate) fn style(world: &mut World, id: Option<u32>, style: usize) {
    with(world, |world, edit| {
        let looks = edit.standing()
            .filter(|(i, _)| id.is_none_or(|id| id == *i))
            .filter_map(|(i, l)| Some((i, Look { template: edit.table.restyled(&l.template, style)?.to_owned(), ..l.clone() })))
            .collect();
        apply(world, edit, looks);
    });
}

fn change(world: &mut World, edit: &mut ParkEdit, owner: &str, id: u32, tint: Option<[f32; 3]>, style: Option<&str>) -> Result<(), String> {
    let before = edit.looks.get(&id).filter(|l| !l.gone).cloned().ok_or_else(|| format!("no park piece {id}"))?;
    let mut set = before.clone();
    if let Some(tint) = tint {
        if !edit.table.rules.tintable(&before.template) {
            return Err(format!("park piece {id} takes no color"));
        }
        set.tint = tint;
    }
    if let Some(style) = style {
        let named = |list: &[String]| list.iter().position(|s| s.eq_ignore_ascii_case(style));
        let index = named(&edit.table.filters).or_else(|| named(&edit.table.styles)).ok_or_else(|| format!("unknown style {style}"))?;
        if edit.table.style_of(&before.template) != Some(index) {
            set.template = edit.table.restyled(&before.template, index).ok_or_else(|| format!("park piece {id} has no {style} variant"))?.to_owned();
        }
    }
    apply(world, edit, [(id, set.clone())].into());
    if edit.looks.get(&id) != Some(&set) {
        return Err(format!("park piece {id}: no model for the change"));
    }
    match edit.mods.iter_mut().rev().find(|m| m.id == id) {
        Some(last) if last.owner == owner && last.set == before => last.set = set,
        _ => edit.mods.push(ModLook { owner: owner.to_owned(), id, before, set }),
    }
    Ok(())
}

/// A mod's change to one piece by its stable id: a color (0..1 each) and / or a style by name. Applies once the layout's
/// data is read (a later failure is logged), and ends with the mod ([`clear_owner`]).
pub(crate) fn set_piece(world: &mut World, owner: &str, id: u32, tint: Option<[f32; 3]>, style: Option<&str>) -> Result<(), String> {
    if tint.is_some_and(|t| t.iter().any(|v| !v.is_finite() || *v < 0.0)) {
        return Err("color: three numbers from 0".into());
    }
    world.get_resource_or_init::<ParkEdit>();
    with(world, |world, edit| {
        sync(world, edit);
        if edit.layout.is_none() {
            return Err("no park pieces on this map".into());
        }
        if edit.source.is_some() {
            return change(world, edit, owner, id, tint, style);
        }
        if edit.failed {
            return Err("the park pieces were not read".into());
        }
        start_load(world, edit);
        edit.waiting.push(Waiting { owner: owner.to_owned(), id, tint, style: style.map(str::to_owned) });
        Ok(())
    })
    .unwrap_or_else(|| Err("no park pieces".into()))
}

/// The placed pieces for a mod, by id; their color and style once the layout's data was read.
pub(crate) fn list(world: &World) -> serde_json::Value {
    let Some(mut query) = world.try_query::<(&ParkPiece, &Transform)>() else { return serde_json::json!([]) };
    let edit = world.get_resource::<ParkEdit>();
    let gone = |id: u32| edit.is_some_and(|e| e.looks.get(&id).is_some_and(|l| l.gone));
    let mut pieces: Vec<_> = query.iter(world).filter(|(p, _)| !gone(p.id)).collect();
    pieces.sort_by_key(|(p, _)| p.id);
    pieces.into_iter().map(|(p, at)| {
        let mut row = serde_json::json!({ "id": p.id, "template": p.template, "position": at.translation.to_array() });
        if let Some((edit, look)) = edit.and_then(|e| Some((e, e.looks.get(&p.id)?))) {
            row["color"] = serde_json::json!(look.tint);
            if let Some(style) = edit.table.style_of(&look.template) {
                row["style"] = serde_json::json!(edit.table.filters[style]);
            }
        }
        row
    }).collect()
}

/// Take back `owner`'s changes to one piece, or to all.
pub(crate) fn reset_pieces(world: &mut World, owner: &str, id: Option<u32>) {
    let undone = with(world, |world, edit| {
        sync(world, edit);
        let mine = |o: &str, i: u32| o == owner && id.is_none_or(|id| id == i);
        edit.waiting.retain(|w| !mine(&w.owner, w.id));
        let mut undone = Vec::new();
        while let Some(at) = edit.mods.iter().rposition(|m| mine(&m.owner, m.id)) {
            let gone = edit.mods.remove(at);
            if let Some(later) = edit.mods[at..].iter_mut().find(|m| m.id == gone.id && m.before == gone.set) {
                later.before = gone.before.clone();
            } else if edit.looks.get(&gone.id) == Some(&gone.set) {
                apply(world, edit, [(gone.id, gone.before.clone())].into());
            }
            undone.push((gone.id, gone.set, gone.before));
        }
        undone
    });
    // The undo steps must not bring the mod's look back.
    let Some(mut session) = world.get_resource_mut::<super::Session>() else { return };
    for (id, set, before) in undone.into_iter().flatten() {
        session.replace_look(id, &set, &before);
    }
}

/// Everything `owner` changed goes back when its mod stops.
pub(crate) fn clear_owner(world: &mut World, owner: &str) {
    reset_pieces(world, owner, None);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const CURB: &str = "2C70170300000001";
    const CURB_PLAZA: &str = "2C70170300000002";
    const BENCH: &str = "2C70170300000003";

    fn row(template: &str, name: &str, comp: &str) -> Row {
        Row { template_id: template.into(), name: name.into(), comp: comp.into() }
    }

    fn table() -> Table {
        let base = |template: &str, x: f32| {
            let placement = Mat4::from_translation(Vec3::new(x, 0.0, 0.0));
            Base { look: Look { template: template.into(), tint: [1.0; 3], ..Default::default() }, transform: [1., 0., 0., 0., 1., 0., 0., 0., 1., x, 0., 0.], placement }
        };
        Table {
            rules: Rules { untinted: [0x2C70170300000003].into(), special: [0x2C70170300000009].into() },
            filters: vec!["university".into(), "downtown".into()],
            styles: vec!["university".into(), "plaza".into()],
            rows: vec![
                row(CURB, "sp_Curb_University", "Street"),
                row("2C70170300000004", "sp_Curb_Downtown", "Plaza"),
                row(CURB_PLAZA, "sp_curb_DownTown", "street"),
            ],
            names: [(CURB.to_owned(), "sp_Curb_University".to_owned()), (BENCH.to_owned(), "sp_Bench".to_owned())].into(),
            pieces: [(1, base(CURB, 0.0)), (2, base(CURB, 10.0)), (3, base(BENCH, 20.0))].into(),
            locals: [(CURB.to_owned(), Mat4::IDENTITY), (CURB_PLAZA.to_owned(), Mat4::from_translation(Vec3::Y))].into(),
        }
    }

    /// Pieces without render children: the bookkeeping needs no assets.
    pub(crate) fn world() -> World {
        let mut world = World::new();
        let table = table();
        for (id, base) in &table.pieces {
            world.spawn((ParkPiece { id: *id, template: base.look.template.clone() }, Transform::default()));
        }
        let mut edit = ParkEdit { looks: table.original(), table: Arc::new(table), ..Default::default() };
        edit.parts = [CURB, CURB_PLAZA, BENCH].into_iter().map(|t| (t.to_owned(), Arc::from([]))).collect();
        world.insert_resource(edit);
        world.init_resource::<super::super::Session>();
        world
    }

    /// [`world`] with the layout's data read: every curb has the box `low` to `high`.
    pub(crate) fn world_with_boxes(low: [f32; 3], high: [f32; 3]) -> World {
        let mut world = world();
        let map = SkateMap::parse(include_bytes!("../../../maps/format-demo.skate")).unwrap();
        let (low, high) = (Vec3::from_array(low), Vec3::from_array(high));
        let placed = Package {
            map, objects: Vec::new(), shapes: BTreeMap::new(), rails: BTreeMap::new(), unfused: BTreeSet::new(), yielding: BTreeSet::new(),
            meshes: [(CURB.to_owned(), PickMesh::new(vec![[low, high, low]]))].into(),
        };
        let source = Source { placed, variants: None, terrain: None, fuse: Default::default() };
        world.resource_mut::<ParkEdit>().source = Some(Arc::new(source));
        world
    }

    /// Give the curbs the collision `triangles`; `yielding`: with `AllowCollision`.
    pub(crate) fn make_solid(world: &mut World, triangles: Vec<[[f32; 3]; 3]>, yielding: bool) {
        let mut edit = world.resource_mut::<ParkEdit>();
        let placed = &mut Arc::get_mut(edit.source.as_mut().unwrap()).unwrap().placed;
        placed.shapes = [(CURB.to_owned(), crate::skate_world::PropShape { triangles, edges: Vec::new(), surfaces: Vec::new(), fuse: Vec::new() })].into();
        placed.yielding = yielding.then(|| CURB.to_owned()).into_iter().collect();
    }

    fn by_mod(world: &mut World, owner: &str, id: u32, tint: Option<[f32; 3]>, style: Option<&str>) -> Result<(), String> {
        with(world, |world, edit| change(world, edit, owner, id, tint, style)).unwrap()
    }

    #[test]
    fn color_and_style_follow_the_collections_and_the_name() {
        let world = world();
        assert_eq!(takes(&world, 1), (true, true));
        assert_eq!(takes(&world, 3), (false, false), "the exception row, and a name without a style");
        assert_eq!(takes(&world, 9), (false, false));
        let rules = table().rules;
        assert!(rules.tintable("2C70170300000009") && !rules.takes_color("2C70170300000009"), "a special piece only takes Apply to all");
        let old = Table { rows: Vec::new(), ..table() };
        assert!(!old.takes_style(CURB), "no variant data: no style change");
    }

    #[test]
    fn the_rules_are_read_from_rows_that_reach_default() {
        use serde_json::json;
        let row = |class: &str, key: &str, parent: &str, field: &str, id: &str| {
            json!({ "class": class, "key": key, "parent": parent, "source": "t", "sha256": "",
                "fields": { field: { "type": "EA::Reflection::UInt64", "data": id } } })
        };
        let data: skate_data::collections::Collections = serde_json::from_value(json!({ "version": 1, "collections": [
            row(UNTINTED_CLASS, "default", "", UNTINTED_PIECE, "0000000000000000"),
            row(UNTINTED_CLASS, "a", "default", UNTINTED_PIECE, "2C701703000305E7"),
            row(UNTINTED_CLASS, "b", "gone", UNTINTED_PIECE, "2C70170300000001"),
            row(SPECIAL_CLASS, "default", "", SPECIAL_PIECE, "0000000000000000"),
            row(SPECIAL_CLASS, "s", "default", SPECIAL_PIECE, "2C70170300030210"),
        ] })).unwrap();
        assert_eq!(Rules::from_collections(&data), Rules { untinted: [0x2C701703000305E7].into(), special: [0x2C70170300030210].into() });
    }

    #[test]
    fn a_variant_has_the_same_comp_and_name() {
        let t = table();
        assert_eq!(t.restyled(CURB, 1), Some(CURB_PLAZA), "not the one of another comp");
        assert_eq!(t.restyled(CURB_PLAZA, 0), Some(CURB));
        assert_eq!(t.restyled(CURB, 0), None, "already that style");
        assert_eq!(t.restyled(BENCH, 1), None);
        assert_eq!(t.transform(2, CURB_PLAZA).unwrap()[9..], [10.0, 1.0, 0.0], "the variant's own matrix under the placement");
        assert_eq!(t.transform(2, CURB).unwrap(), t.pieces[&2].transform);
    }

    #[test]
    fn one_piece_or_all_change_and_a_snapshot_brings_them_back() {
        let mut world = world();
        color(&mut world, Some(1), [0.5, 0.0, 0.0]);
        let one = changed(&world);
        assert_eq!(one.keys().copied().collect::<Vec<_>>(), [1]);
        color(&mut world, None, [0.0, 1.0, 0.0]);
        assert_eq!(changed(&world).keys().copied().collect::<Vec<_>>(), [1, 2], "the exception keeps its color");
        assert!(!world.resource::<ParkEdit>().dirty, "a color leaves collision alone");
        style(&mut world, None, 1);
        assert!(world.resource::<ParkEdit>().dirty);
        assert_eq!(world.resource::<ParkEdit>().templates().len(), 2);
        assert_eq!(look(&world, 2).unwrap(), Look { template: CURB_PLAZA.into(), tint: [0.0, 1.0, 0.0], ..Default::default() }, "the color stays");
        let template = |world: &mut World, id: u32| world.query::<&ParkPiece>().iter(world).find(|p| p.id == id).unwrap().template.clone();
        assert_eq!(template(&mut world, 2), CURB_PLAZA);
        restore(&mut world, &one);
        assert_eq!(changed(&world), one);
        assert_eq!(template(&mut world, 2), CURB);
        restore(&mut world, &Looks::new());
        assert!(changed(&world).is_empty());
    }

    #[test]
    fn an_edited_park_is_back_after_a_reload_and_a_restart() {
        use super::super::park_save;
        let dir = std::env::temp_dir().join(format!("skate-park-edit-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let on_the_lot = |generation: u64| {
            let mut world = world();
            world.insert_resource(crate::map_transition::CurrentMap { path: None, name: "Lot".into(), spawn: [0.0; 3], heading: 0.0,
                generation, audio_tag: None, layout: Some("Lot_Full".into()) });
            let mut edit = world.resource_mut::<ParkEdit>();
            (edit.generation, edit.layout) = (Some(generation), Some("Lot_Full".into()));
            // The layout's data counts as read: these tests have no installed park.
            edit.failed = true;
            world.insert_resource(park_save::ParkSaves::open(dir.clone()));
            park_save::arrive(&mut world);
            with(&mut world, take_wanted);
            world
        };
        let mut world = on_the_lot(0);
        assert!(changed(&world).is_empty());
        color(&mut world, Some(1), [0.5, 0.25, 0.0]);
        style(&mut world, Some(2), 1);
        by_mod(&mut world, "m", 1, Some([0.9; 3]), None).unwrap();
        assert!(park_save::dirty(&world));
        assert_eq!(park_save::save(&mut world, Some("Mine"), false), Ok("park-1".into()));
        assert!(!park_save::dirty(&world), "a save leaves nothing unsaved");
        color(&mut world, Some(2), [0.1; 3]);
        assert!(park_save::dirty(&world));

        let mut again = on_the_lot(1);
        let back = changed(&again);
        assert_eq!(back[&1], Look { template: CURB.into(), tint: [0.5, 0.25, 0.0], ..Default::default() }, "the player's color, not the mod's");
        assert_eq!(back[&2], Look { template: CURB_PLAZA.into(), tint: [1.0; 3], ..Default::default() }, "the change after the save is gone");
        assert!(again.resource::<ParkEdit>().dirty, "the style's collision is rebuilt");
        assert!(!park_save::dirty(&again));
        park_save::new_park(&mut again, "Lot_Full");
        assert!(changed(&on_the_lot(2)).is_empty(), "New Park starts from the layout");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn saved_pieces_this_install_lacks_are_skipped_and_kept() {
        let mut world = world();
        let color = |c: [f32; 3]| SavedPiece { color: Some(c), ..Default::default() };
        let pieces: SavedPieces = [
            (1, color([0.5; 3])),
            (2, SavedPiece { template: Some("2C701703000000FF".into()), ..Default::default() }),
            (3, color([0.5; 3])),
            (77, color([0.5; 3])),
        ].into();
        with(&mut world, |world, edit| {
            edit.wanted = Some(pieces.clone());
            take_wanted(world, edit);
        });
        assert_eq!(changed(&world).into_keys().collect::<Vec<_>>(), [1]);
        assert!(!unsaved(&world));
        assert_eq!(saved_pieces(&world), pieces, "nothing is lost by saving again");
    }

    fn at(x: f32) -> Stand {
        Stand { position: [x, 2.0, 0.0], basis: [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]] }
    }

    fn put(world: &mut World, template: &str, tint: [f32; 3], x: f32) -> u32 {
        with(world, |world, edit| {
            let id = edit.free_id();
            apply(world, edit, [(id, Look { template: template.into(), tint, stand: Some(at(x)), gone: false })].into());
            id
        })
        .unwrap()
    }

    #[test]
    fn a_piece_is_added_moved_and_deleted_and_a_snapshot_undoes_it() {
        let mut world = world();
        let id = put(&mut world, CURB, [1.0; 3], 30.0);
        let shown = |world: &mut World, id: u32| world.query::<(&ParkPiece, &Transform, Option<&Visibility>)>().iter(world)
            .find(|(p, ..)| p.id == id).map(|(_, t, v)| (t.translation.x, v == Some(&Visibility::Hidden)));
        assert_eq!(shown(&mut world, id), Some((30.0, false)));
        assert_eq!((id, world.resource::<ParkEdit>().free_id()), (FIRST_ADDED, FIRST_ADDED + 1));
        let added = changed(&world);
        move_piece(&mut world, id, at(31.0));
        move_piece(&mut world, 1, at(5.0));
        assert_eq!((shown(&mut world, id), shown(&mut world, 1)), (Some((31.0, false)), Some((5.0, false))));
        assert!(remove(&mut world, 2) && remove(&mut world, id));
        assert!(!remove(&mut world, 2) && !is_piece(&world, 2));
        assert_eq!((shown(&mut world, id), shown(&mut world, 2)), (None, Some((10.0, true))), "a piece of the layout only hides");
        let templates = world.resource::<ParkEdit>().templates();
        assert_eq!(templates[&1], Some(Solid { template: CURB.into(), stand: Some(at(5.0)) }));
        assert_eq!((templates[&2].as_ref(), templates.contains_key(&id)), (None, false));
        restore(&mut world, &added);
        assert_eq!(changed(&world), added);
        assert_eq!((shown(&mut world, id), shown(&mut world, 2)), (Some((30.0, false)), Some((10.0, false))));
        restore(&mut world, &Looks::new());
        assert_eq!((changed(&world), shown(&mut world, id)), (Looks::new(), None));
    }

    #[test]
    fn pieces_in_hand_are_out_of_physics() {
        let mut world = world();
        let id = put(&mut world, CURB, [1.0; 3], 3.0);
        set_hand(&mut world, [1, id, 99].into_iter());
        assert_eq!(world.resource::<ParkEdit>().templates(), Templates::from([(1, None)]), "the layout's is left out, the new one not in yet");
        world.resource_mut::<ParkEdit>().dirty = false;
        move_piece(&mut world, 1, at(4.0));
        assert!(settled(&world), "moving it starts no build");
        set_hand(&mut world, std::iter::empty());
        assert!(!settled(&world));
        assert_eq!(world.resource::<ParkEdit>().templates().len(), 2);
    }

    #[test]
    fn a_saved_park_keeps_added_moved_and_deleted_pieces() {
        let mut first = world();
        put(&mut first, CURB_PLAZA, [0.5; 3], 3.0);
        move_piece(&mut first, 1, at(4.0));
        remove(&mut first, 3);
        assert!(unsaved(&first));
        let text = serde_json::to_string(&saved_pieces(&first)).unwrap();
        let mut again = world();
        with(&mut again, |world, edit| {
            edit.wanted = serde_json::from_str(&text).ok();
            take_wanted(world, edit);
        });
        assert_eq!(changed(&again), changed(&first));
        assert!(!unsaved(&again));
        let old: SavedPiece = serde_json::from_str(r#"{"color":[0.1,0.2,0.3]}"#).unwrap();
        assert_eq!((old.stand, old.gone), (None, false), "a park from before still reads");
        let bad = SavedPiece { template: Some(CURB.into()), stand: Some(Stand { position: [0.0; 3], basis: [[0.0; 3]; 3] }), ..Default::default() };
        assert_eq!(again.resource::<ParkEdit>().resolve(FIRST_ADDED + 1, &bad), None);
    }

    #[test]
    fn a_mods_change_ends_with_it_and_leaves_later_ones() {
        let mut world = world();
        by_mod(&mut world, "a", 1, Some([0.1; 3]), None).unwrap();
        by_mod(&mut world, "a", 1, None, Some("plaza")).unwrap();
        by_mod(&mut world, "b", 1, Some([0.2; 3]), None).unwrap();
        by_mod(&mut world, "a", 2, Some([0.3; 3]), None).unwrap();
        assert!(by_mod(&mut world, "a", 3, Some([0.3; 3]), None).is_err());
        assert!(by_mod(&mut world, "a", 1, None, Some("nowhere")).is_err());
        assert!(by_mod(&mut world, "a", 77, Some([0.3; 3]), None).is_err());
        color(&mut world, Some(2), [0.9; 3]);
        assert_eq!(list(&world)[0]["style"], "downtown");
        assert_eq!((list(&world)[1]["id"].as_u64(), list(&world)[2].get("style")), (Some(2), None));
        clear_owner(&mut world, "a");
        assert_eq!(look(&world, 1).unwrap(), Look { template: CURB_PLAZA.into(), tint: [0.2; 3], ..Default::default() }, "b's look stands while b runs");
        assert_eq!(look(&world, 2).unwrap().tint, [0.9; 3], "the player changed it since");
        clear_owner(&mut world, "b");
        assert_eq!(look(&world, 1).unwrap(), Look { template: CURB.into(), tint: [1.0; 3], ..Default::default() });
        assert!(world.resource::<ParkEdit>().mods.is_empty());
    }

    #[test]
    fn the_pick_takes_the_nearest_face_in_reach() {
        let square = |z: f32| vec![[Vec3::new(-1., -1., z), Vec3::new(1., -1., z), Vec3::new(1., 1., z)], [Vec3::new(-1., -1., z), Vec3::new(1., 1., z), Vec3::new(-1., 1., z)]];
        let mesh = PickMesh::new([square(6.0), square(5.0)].concat());
        assert_eq!(mesh.hit(Vec3::ZERO, Vec3::Z, 40.0), Some(5.0));
        assert_eq!(mesh.hit(Vec3::ZERO, Vec3::Z, 4.0), None);
        assert_eq!(mesh.hit(Vec3::new(3.0, 0.0, 0.0), Vec3::Z, 40.0), None);
        assert_eq!(mesh.hit(Vec3::ZERO, Vec3::NEG_Z, 40.0), None);
    }

    /// `SKATE_PARK_ASSETS` = an install's assets folder. The rebuilt pieces must be the ones the map loads with.
    #[test]
    #[ignore = "needs converted park layouts (SKATE_PARK_ASSETS)"]
    fn installed_layouts_rebuild_as_they_load() {
        let assets = std::path::PathBuf::from(std::env::var("SKATE_PARK_ASSETS").expect("SKATE_PARK_ASSETS"));
        let loaded = load(&assets, "MegaPark_Fullpark").unwrap();
        let mut map = SkateMap::parse(include_bytes!("../../../maps/format-demo.skate")).unwrap();
        map.extensions.push(skate_data::skate_map::Extension { tag: crate::park_layout::EXTENSION_TAG, schema: 1, payload: b"MegaPark_Fullpark".to_vec() });
        let direct = crate::park_layout::load_pieces(&assets, &map).unwrap();
        let ours = loaded.source.pieces(&loaded.table, &Templates::new());
        assert_eq!((&ours.collision, &ours.ranges, &ours.unfused, &ours.tags), (&direct.collision, &direct.ranges, &direct.unfused, &direct.tags));
        assert_eq!(ours.rails.len(), direct.rails.len());
        if loaded.table.rows.is_empty() {
            return;
        }
        // Every piece of this park has the same style, so one of the first two replaces them.
        let restyle = |style: usize| -> Templates {
            loaded.table.pieces.iter()
                .filter_map(|(id, b)| Some((*id, Some(Solid { template: loaded.table.restyled(&b.look.template, style)?.to_owned(), stand: None })))).collect()
        };
        let changed = (0..loaded.table.filters.len()).map(restyle).find(|c| !c.is_empty()).expect("a style the pieces do not have");
        let restyled = loaded.source.pieces(&loaded.table, &changed);
        assert_eq!(restyled.ranges.len(), direct.ranges.len(), "every replaced piece still collides");
        assert_ne!(restyled.collision, direct.collision);
    }
}
