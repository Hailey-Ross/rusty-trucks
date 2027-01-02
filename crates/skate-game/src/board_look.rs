//! A mod's look for the local player's skateboard (`sdk.board`), drawn in place of the player's own parts:
//! docs/hails-additions/58-custom-boards.md
use crate::customiser_material::{SkaterMaterial, SkinStamp};
use crate::retail_character::CharacterMaterial;
use crate::skate1_character::Skate1CharacterMaterial;
use crate::skate2_character::Skate2CharacterMaterial;
use crate::skater_ghost::GhostSaved;
use bevy::{
    asset::{RenderAssetUsages, UntypedAssetId},
    camera::visibility::{NoFrustumCulling, RenderLayers},
    gltf::{Gltf, GltfMaterialName, GltfMesh},
    image::{CompressedImageFormats, ImageSampler, ImageType},
    mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
    prelude::*,
};
use skate_mods::board::{AreaLook, BoardOptions, PartLook, SLOTS};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// How much a mod's picture shines in the game's board shading: the game keeps that in its pictures' alpha (0.1 to 0.25
/// on average), a mod's picture has none.
const PICTURE_SHINE: f32 = 0.15;
/// `SkinStamp::board` w: the shine comes from the model's own roughness.
const MODEL_SHINE: f32 = 2.0;
const DECK_BONE: &str = "SKATEBOARD_ROOT";
const BONES: [&str; 6] = ["TRUCK_FRONT", "TRUCK_BACK", "LEFT_WHEELFRONT", "RIGHT_WHEELFRONT", "LEFT_WHEELBACK", "RIGHT_WHEELBACK"];
const MAX_MODEL_PIECES: usize = 64;
const RESCAN_SECONDS: f64 = 0.5;

/// A mesh drawn in place of a board part; the outfit code leaves it alone.
#[derive(Component)]
pub(crate) struct BoardPiece;

/// The board part a stock mesh draws, by the material name its GLB keeps.
fn slot_of(material: &str) -> Option<usize> {
    match material {
        "Retail_SkateBoard" => Some(0),
        "Retail_SkateTruck" => Some(1),
        "Retail_SkateWheel" => Some(2),
        _ => None,
    }
}

/// One mesh of a mod's GLB and the bone it hangs on.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ModelPiece {
    pub bone: &'static str,
    pub mesh: usize,
    pub primitive: usize,
    pub transform: Mat4,
}

/// The bone a node name means (Blender's `.001` endings ignored).
fn bone_named(name: &str) -> Option<&'static str> {
    let name = match name.rsplit_once('.') {
        Some((stem, digits)) if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) => stem,
        _ => name,
    };
    BONES.into_iter().chain([DECK_BONE]).find(|b| b.eq_ignore_ascii_case(name))
}

pub(crate) fn read_model(bytes: &[u8], slot: usize) -> Result<Vec<ModelPiece>, String> {
    use gltf::Semantic;
    let gltf = gltf::Gltf::from_slice(bytes).map_err(|e| format!("not a readable GLB: {e}"))?;
    let scene = gltf.default_scene().or_else(|| gltf.scenes().next()).ok_or("the GLB has no scene")?;
    let mut nodes: Vec<(gltf::Node, Mat4, Option<&'static str>)> = scene.nodes().map(|n| (n, Mat4::IDENTITY, None)).collect();
    let mut pieces = Vec::new();
    while let Some((node, parent, bone)) = nodes.pop() {
        let transform = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
        let bone = node.name().and_then(bone_named).or(bone);
        let name = node.name().unwrap_or("(no name)");
        for primitive in node.mesh().into_iter().flat_map(|m| m.primitives().collect::<Vec<_>>()) {
            if primitive.mode() != gltf::mesh::Mode::Triangles {
                return Err(format!("node {name}: only triangle meshes"));
            }
            if primitive.get(&Semantic::Joints(0)).is_some() || primitive.morph_targets().next().is_some() {
                return Err(format!("node {name}: export it without a rig and without shape keys"));
            }
            if primitive.get(&Semantic::Positions).is_none() || primitive.get(&Semantic::TexCoords(0)).is_none() {
                return Err(format!("node {name}: the mesh needs positions and a UV map"));
            }
            if slot == 2 && !bone.is_some_and(|b| b.contains("WHEEL")) {
                return Err(format!("node {name}: name each wheel's node LEFT_WHEELFRONT, RIGHT_WHEELFRONT, LEFT_WHEELBACK or RIGHT_WHEELBACK"));
            }
            let mesh = node.mesh().map_or(0, |m| m.index());
            pieces.push(ModelPiece { bone: bone.unwrap_or(DECK_BONE), mesh, primitive: primitive.index(), transform });
            if pieces.len() > MAX_MODEL_PIECES {
                return Err(format!("more than {MAX_MODEL_PIECES} meshes"));
            }
        }
        nodes.extend(node.children().map(|child| (child, transform, bone)));
    }
    if pieces.is_empty() {
        return Err("the GLB has no meshes".into());
    }
    Ok(pieces)
}

type Decoded = Arc<Mutex<Option<Result<Image, String>>>>;

enum Picture {
    Decoding(Decoded),
    Ready(Handle<Image>),
    Failed,
}

/// Asset path and whether it holds colors (false: a normal map).
type PictureKey = (String, bool);

fn decode(bytes: &[u8], srgb: bool) -> Result<Image, String> {
    Image::from_buffer(
        bytes,
        ImageType::MimeType("image/png"),
        CompressedImageFormats::NONE,
        srgb,
        ImageSampler::default(),
        RenderAssetUsages::RENDER_WORLD,
    )
    .map_err(|e| e.to_string())
}

/// The files of one area picture that is colored or cut: the picture, the cut mask, what shows in the cuts.
pub(crate) type AreaFiles = (Vec<u8>, Option<Vec<u8>>, Option<Vec<u8>>);

/// The tint and the cuts worked into one picture.
fn bake(look: &AreaLook, (picture, cut, gap): &AreaFiles) -> Result<Image, String> {
    let pixels = |bytes: &[u8]| Ok::<_, String>(decode(bytes, true)?.try_into_dynamic().map_err(|e| e.to_string())?.to_rgba8());
    let times = |c: u8, by: f32| (f32::from(c) * by).round() as u8;
    let mut out = pixels(picture)?;
    if let Some(tint) = look.tint {
        for p in out.pixels_mut() {
            (0..3).for_each(|i| p.0[i] = times(p.0[i], tint[i]));
        }
    }
    if let Some(cut) = cut {
        let (cut, gap) = (pixels(cut)?, gap.as_deref().map(pixels).transpose()?);
        let (width, height) = out.dimensions();
        let at = |x: u32, y: u32, (w, h): (u32, u32)| ((u64::from(x) * u64::from(w) / u64::from(width)) as u32, (u64::from(y) * u64::from(h) / u64::from(height)) as u32);
        let color = look.gap.unwrap_or([1.0; 3]);
        let see_through = gap.is_none() && look.gap.is_none();
        for (x, y, p) in out.enumerate_pixels_mut() {
            let (mx, my) = at(x, y, cut.dimensions());
            let share = f32::from(cut.get_pixel(mx, my).0[0]) / 255.0;
            if see_through {
                p.0[3] = times(p.0[3], 1.0 - share);
                continue;
            }
            let below = gap.as_ref().map_or([255; 4], |g| {
                let (gx, gy) = at(x, y, g.dimensions());
                g.get_pixel(gx, gy).0
            });
            for i in 0..4 {
                let b = f32::from(below[i]) * color.get(i).copied().unwrap_or(1.0);
                p.0[i] = (f32::from(p.0[i]) * (1.0 - share) + b * share).round() as u8;
            }
        }
    }
    Ok(Image::from_dynamic(out.into(), true, RenderAssetUsages::RENDER_WORLD))
}

/// The pictures a board needs: (asset path, holds colors).
fn pictures(options: &BoardOptions) -> Vec<PictureKey> {
    (0..SLOTS.len())
        .filter_map(|s| options.part(s))
        .flat_map(|p| {
            let areas = p.areas().into_iter().flatten().map(|a| (a.source(), true));
            let own = p.picture.iter().map(|p| (p.clone(), true)).chain(p.normal.iter().map(|p| (p.clone(), false)));
            own.chain(areas).collect::<Vec<_>>()
        })
        .collect()
}

struct Entry {
    owner: String,
    /// As the mod wrote it, and with asset paths in place of its file names.
    written: BoardOptions,
    resolved: BoardOptions,
}

/// The files of one `sdk.board.set`, read and checked.
#[derive(Default)]
pub(crate) struct BoardFiles {
    pub pictures: Vec<(PictureKey, Vec<u8>)>,
    pub areas: Vec<(PictureKey, AreaLook, AreaFiles)>,
    pub models: Vec<(String, Vec<ModelPiece>)>,
}

#[derive(Resource, Default)]
pub(crate) struct BoardLook {
    entries: Vec<Entry>,
    merged: BoardOptions,
    pieces: HashMap<String, Arc<Vec<ModelPiece>>>,
    pictures: HashMap<PictureKey, Picture>,
    models: HashMap<String, Handle<Gltf>>,
    warned: HashSet<String>,
    revision: u64,
    /// When the moving pictures began; None = at the next frame.
    started: Option<f64>,
    sources: Vec<(Entity, usize)>,
    scanned: Option<(u64, f64)>,
    live: HashMap<Entity, Live>,
}

impl BoardLook {
    pub(crate) fn active(&self) -> bool {
        !self.entries.is_empty() || !self.live.is_empty()
    }

    /// `owner` already shows exactly this.
    pub(crate) fn unchanged(&self, owner: &str, written: &BoardOptions) -> bool {
        self.entries.iter().any(|e| e.owner == owner && e.written == *written)
    }

    pub(crate) fn set(&mut self, owner: &str, written: BoardOptions, resolved: BoardOptions, files: BoardFiles) {
        let mut start = |key: PictureKey, work: Box<dyn FnOnce() -> Result<Image, String> + Send>| {
            let slot = Decoded::default();
            let out = slot.clone();
            std::thread::spawn(move || {
                let image = work();
                *out.lock().unwrap_or_else(|e| e.into_inner()) = Some(image);
            });
            self.pictures.insert(key, Picture::Decoding(slot));
        };
        for (key, bytes) in files.pictures {
            let srgb = key.1;
            start(key, Box::new(move || decode(&bytes, srgb)));
        }
        for (key, look, files) in files.areas {
            start(key, Box::new(move || bake(&look, &files)));
        }
        for (path, pieces) in files.models {
            self.pieces.insert(path, Arc::new(pieces));
        }
        match self.entries.iter_mut().find(|e| e.owner == owner) {
            Some(e) => (e.written, e.resolved) = (written, resolved),
            None => self.entries.push(Entry { owner: owner.to_owned(), written, resolved }),
        }
        self.rebuild();
    }

    pub(crate) fn has_picture(&self, key: &PictureKey) -> bool {
        self.pictures.contains_key(key)
    }

    pub(crate) fn clear_owner(&mut self, owner: &str) {
        let before = self.entries.len();
        self.entries.retain(|e| e.owner != owner);
        if self.entries.len() != before {
            self.rebuild();
        }
    }

    /// Truck tightness and wheel hardness over the player's own.
    pub(crate) fn equipment(&self, truck: f32, wheel: f32) -> (f32, f32) {
        self.merged.equipment(truck, wheel)
    }

    fn rebuild(&mut self) {
        let mut merged = BoardOptions::default();
        for e in &self.entries {
            merged.merge(&e.resolved);
        }
        let areas = |o: &BoardOptions| o.deck.as_ref().map(|d| [d.grip.clone(), d.graphic.clone(), d.edge.clone()]);
        if areas(&merged) != areas(&self.merged) {
            self.started = None;
        }
        self.merged = merged;
        self.revision += 1;
        self.warned.clear();
        let used: HashSet<PictureKey> = self.entries.iter().flat_map(|e| pictures(&e.resolved)).collect();
        self.pictures.retain(|k, _| used.contains(k));
        let models: HashSet<&String> =
            self.entries.iter().flat_map(|e| (0..SLOTS.len()).filter_map(move |s| e.resolved.part(s)?.model.as_ref())).collect();
        self.pieces.retain(|k, _| models.contains(k));
        self.models.retain(|k, _| models.contains(k));
    }

    /// Decoded pictures become assets, and the shown models start loading.
    fn request(&mut self, server: &AssetServer, images: &mut Assets<Image>) {
        for ((path, _), picture) in &mut self.pictures {
            let Picture::Decoding(slot) = picture else { continue };
            let Some(done) = slot.lock().unwrap_or_else(|e| e.into_inner()).take() else { continue };
            *picture = match done {
                Ok(image) => Picture::Ready(images.add(image)),
                Err(e) => {
                    warn!("Custom board: {path}: {e}; the player's own part stays");
                    Picture::Failed
                }
            };
        }
        for path in (0..SLOTS.len()).filter_map(|s| self.merged.part(s)?.model.clone()) {
            self.models.entry(path).or_insert_with_key(|p| server.load(p.clone()));
        }
    }

    fn picture(&self, path: &str, srgb: bool) -> Option<Handle<Image>> {
        match self.pictures.get(&(path.to_owned(), srgb)) {
            Some(Picture::Ready(h)) => Some(h.clone()),
            _ => None,
        }
    }

    fn state(&mut self, slot: usize, server: &AssetServer) -> Files {
        let Some(look) = self.merged.part(slot) else { return Files::Failed };
        let one = BoardOptions { deck: Some(look.clone()), ..default() };
        let mut state = Files::Ready;
        for key in pictures(&one) {
            match self.pictures.get(&key) {
                Some(Picture::Ready(_)) => {}
                Some(Picture::Decoding(_)) => state = Files::Loading,
                _ => return Files::Failed,
            }
        }
        if let Some(path) = look.model.clone() {
            let Some(handle) = self.models.get(&path) else { return Files::Loading };
            if server.load_state(handle.id()).is_failed() || server.recursive_dependency_load_state(handle.id()).is_failed() {
                if self.warned.insert(path.clone()) {
                    warn!("Custom board: {path} did not load; the player's own part stays");
                }
                return Files::Failed;
            }
            if !server.is_loaded_with_dependencies(handle.id()) {
                state = Files::Loading;
            }
        }
        state
    }

    /// `sdk.board.read`.
    fn describe(&self) -> serde_json::Value {
        let shown = |slot: usize| self.live.values().any(|l| l.slot == slot);
        serde_json::json!({
            "look": self.merged,
            "shown": {"deck": shown(0), "trucks": shown(1), "wheels": shown(2)},
        })
    }
}

pub(crate) fn inspect(world: &World) -> serde_json::Value {
    let Some(board) = world.get_resource::<BoardLook>() else { return serde_json::Value::Null };
    let mut out = board.describe();
    if let Some(physics) = world.get_resource::<crate::physics::GamePhysics>() {
        let (truck, wheel, _) = physics.preferences();
        out["truck_tightness"] = truck.into();
        out["wheel_hardness"] = wheel.into();
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Files {
    Ready,
    Loading,
    Failed,
}

struct Piece {
    entity: Entity,
    material: Handle<SkaterMaterial>,
    /// A mod GLB's own material, before the look goes on; None = the stock part's.
    own: Option<SkaterMaterial>,
}

/// What stands in for one stock mesh.
struct Live {
    slot: usize,
    model: Option<String>,
    revision: u64,
    source: SourceKey,
    frames: [u32; 3],
    pieces: Vec<Piece>,
    visibility: Visibility,
}

/// What of the stock part's material shows in ours. Its light is left out: that changes every frame and reaches our
/// materials by itself (`retail_character::update`).
#[derive(Clone, PartialEq)]
struct SourceKey {
    id: UntypedAssetId,
    images: [Option<AssetId<Image>>; 7],
    values: [Vec4; 10],
}

impl SourceKey {
    fn of(id: UntypedAssetId, m: &SkaterMaterial) -> Self {
        let (b, e) = (&m.base, &m.extension);
        let image = |h: &Option<Handle<Image>>| h.as_ref().map(Handle::id);
        Self {
            id,
            images: [
                image(&b.base_color_texture),
                image(&b.normal_map_texture),
                image(&b.metallic_roughness_texture),
                image(&e.texture),
                image(&e.hair_opacity),
                image(&e.retail_mask),
                image(&e.dirt_texture),
            ],
            values: [
                Vec4::from_array(b.base_color.to_linear().to_f32_array()),
                e.retail.tint,
                e.retail.options,
                e.retail.highlight_tint,
                e.transform,
                e.rectangle,
                e.enabled,
                e.row_x,
                e.row_y,
                e.dirt,
            ],
        }
    }
}

/// A mod model's material under the light the game's own part has, so it is as bright as the board around it.
fn light_as(m: &mut SkaterMaterial, stock: &SkaterMaterial) {
    if !crate::retail_character::customiser_retail_enabled(&stock.extension.retail) {
        return;
    }
    let (base, ext) = (&m.base, &mut m.extension);
    let color = base.base_color.to_linear();
    ext.retail = stock.extension.retail.clone();
    ext.retail.tint = Vec4::new(color.red, color.green, color.blue, 1.0);
    ext.retail.options = Vec4::new(f32::from(base.normal_map_texture.is_some()), 0.0, -1.0, 0.0);
    ext.board.w = MODEL_SHINE;
}

/// The look over a part's material. `own_model`: the material came with the mod's GLB.
fn dress(m: &mut SkaterMaterial, look: &PartLook, own_model: bool, frames: [u32; 3], image: impl Fn(&str, bool) -> Option<Handle<Image>>) {
    let (base, ext) = (&mut m.base, &mut m.extension);
    let mut tint = look.tint;
    if let Some(path) = &look.picture {
        base.base_color_texture = image(path, true);
        ext.enabled.x = 0.0;
        ext.retail_mask = None;
        ext.retail.options.y = 0.0;
        ext.board.w = PICTURE_SHINE;
        // The player's own color was picked for the player's own picture.
        tint = tint.or(Some([1.0; 3]));
    }
    if let Some([r, g, b]) = tint {
        base.base_color = Color::srgb(r, g, b).with_alpha(base.base_color.alpha());
        let linear = base.base_color.to_linear();
        ext.retail.tint = Vec4::new(linear.red, linear.green, linear.blue, ext.retail.tint.w);
    }
    if let Some(path) = &look.normal {
        base.normal_map_texture = image(path, false);
        ext.retail.options.x = 1.0;
    }
    if look.metal.is_some() || look.roughness.is_some() {
        let textured = base.metallic_roughness_texture.take().is_some();
        base.metallic = look.metal.unwrap_or(if textured { 0.0 } else { base.metallic });
        base.perceptual_roughness = look.roughness.unwrap_or(if textured { 0.5 } else { base.perceptual_roughness });
        // The game's board shading knows neither: the engine's takes over.
        ext.retail.tint.w = 0.0;
        ext.retail.options.z = 0.0;
        ext.retail.light = Vec4::ZERO;
    }
    let retail = ext.retail.options.z < 0.0 || ext.retail.tint.w > 0.0;
    if !retail {
        // Board meshes have no tangents, which the engine's shading needs for a normal map; the shader works without.
        let normal = base.normal_map_texture.is_some() && (look.normal.is_some() || !own_model);
        ext.retail.options.x = f32::from(normal);
        ext.board.w = if normal { -1.0 } else { 0.0 };
    }
    for (i, area) in look.areas().into_iter().enumerate() {
        let Some(area) = area else { continue };
        let picture = image(&area.source(), true);
        ext.board[i] = f32::from(picture.is_some());
        match i {
            0 => ext.board_grip_texture = picture,
            1 => ext.board_graphic_texture = picture,
            _ => ext.board_edge_texture = picture,
        }
    }
    set_cells(ext, look, frames);
}

fn set_cells(ext: &mut SkinStamp, look: &PartLook, frames: [u32; 3]) {
    let cells = [&mut ext.board_grip, &mut ext.board_graphic, &mut ext.board_edge];
    for ((cell, area), frame) in cells.into_iter().zip(look.areas()).zip(frames) {
        if let Some(area) = area {
            *cell = Vec4::from_array(area.cell(frame));
        }
    }
}

fn frames_at(look: &PartLook, seconds: f64) -> [u32; 3] {
    look.areas().map(|a| a.as_ref().map_or(0, |a| a.frame_at(seconds)))
}

/// The placement fade draws a copy of a material: keep the copy's alpha, take the rest.
fn write_faded(copy: &mut SkaterMaterial, material: &SkaterMaterial) {
    let (mode, alpha) = (copy.base.alpha_mode, copy.base.base_color.alpha());
    *copy = material.clone();
    copy.base.alpha_mode = mode;
    copy.base.base_color.set_alpha(alpha);
}

pub(crate) struct BoardLookPlugin;

impl Plugin for BoardLookPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BoardLook>().add_systems(
            Update,
            present
                .run_if(|board: Res<BoardLook>| board.active())
                .after(crate::customiser_parts::update)
                .after(crate::retail_character::CharacterUpdateSet)
                .before(crate::skater_ghost::present::<SkaterMaterial>),
        );
    }
}

type Source = (
    &'static Mesh3d,
    &'static SkinnedMesh,
    &'static ChildOf,
    (Option<&'static MeshMaterial3d<SkaterMaterial>>, Option<&'static GhostSaved<SkaterMaterial>>),
    (Option<&'static MeshMaterial3d<CharacterMaterial>>, Option<&'static GhostSaved<CharacterMaterial>>),
    (Option<&'static MeshMaterial3d<StandardMaterial>>, Option<&'static GhostSaved<StandardMaterial>>),
    (Option<&'static MeshMaterial3d<Skate1CharacterMaterial>>, Option<&'static GhostSaved<Skate1CharacterMaterial>>),
    (Option<&'static MeshMaterial3d<Skate2CharacterMaterial>>, Option<&'static GhostSaved<Skate2CharacterMaterial>>),
);

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn present(
    mut commands: Commands,
    mut board: ResMut<BoardLook>,
    editors: (Option<Res<crate::customiser::Customiser>>, Option<Res<crate::cas_host::CasScreen>>),
    server: Res<AssetServer>,
    time: Res<Time<Real>>,
    (roots, children): (Query<Entity, With<crate::world::PlayerRoot>>, Query<&Children>),
    names: Query<&GltfMaterialName, (With<SkinnedMesh>, Without<BoardPiece>)>,
    fresh: Query<(), Added<SkinnedMesh>>,
    sources: Query<Source, Without<BoardPiece>>,
    shown: Query<&MeshMaterial3d<SkaterMaterial>, With<BoardPiece>>,
    joints: Query<&Name>,
    mut visibility: Query<&mut Visibility>,
    (mut materials, mut images): (ResMut<Assets<SkaterMaterial>>, ResMut<Assets<Image>>),
    (standard, character): (Res<Assets<StandardMaterial>>, Res<Assets<CharacterMaterial>>),
    (first, second): (Res<Assets<Skate1CharacterMaterial>>, Res<Assets<Skate2CharacterMaterial>>),
    (gltfs, gltf_meshes, binds): (Res<Assets<Gltf>>, Res<Assets<GltfMesh>>, Res<Assets<SkinnedMeshInverseBindposes>>),
) {
    let board = &mut *board;
    let now = time.elapsed_secs_f64();
    board.request(&server, &mut images);
    let revision = board.revision;
    let stale = board.scanned.is_none_or(|(r, at)| r != revision || now - at > RESCAN_SECONDS)
        || !fresh.is_empty()
        || board.sources.iter().any(|(e, _)| !sources.contains(*e));
    if stale {
        board.sources.clear();
        for root in &roots {
            board.sources.extend(children.iter_descendants(root).filter_map(|e| Some((e, slot_of(&names.get(e).ok()?.0)?))));
        }
        board.scanned = Some((revision, now));
    }
    let known: HashSet<Entity> = board.sources.iter().map(|(e, _)| *e).collect();
    let gone: Vec<Entity> = board.live.keys().filter(|e| !known.contains(*e)).copied().collect();
    for e in gone {
        take_off(&mut commands, &mut board.live, e, &mut visibility);
    }
    // The player sees their own board while editing it.
    let editing = editors.0.is_some_and(|c| c.open) || editors.1.is_some_and(|c| c.open);
    let seconds = now - *board.started.get_or_insert(now);
    let states: [Files; 3] = std::array::from_fn(|slot| if editing { Files::Failed } else { board.state(slot, &server) });
    for (entity, slot) in board.sources.clone() {
        let look = board.merged.part(slot).filter(|l| !l.is_empty()).cloned();
        let Some(look) = look.filter(|_| states[slot] != Files::Failed) else {
            take_off(&mut commands, &mut board.live, entity, &mut visibility);
            continue;
        };
        if states[slot] == Files::Loading {
            continue;
        }
        let Ok((mesh, skin, parent, skater, retail, plain, one, two)) = sources.get(entity) else { continue };
        let own = |h: Option<UntypedAssetId>, m: Option<SkaterMaterial>| Some((h?, m?));
        let stock = if let (Some(h), saved) = skater {
            let h = GhostSaved::own(saved, &h.0);
            own(Some(h.id().untyped()), materials.get(h).cloned())
        } else if let (Some(h), saved) = retail {
            let h = GhostSaved::own(saved, &h.0);
            own(Some(h.id().untyped()), character.get(h).map(CharacterMaterial::to_skater))
        } else if let (Some(h), saved) = one {
            let h = GhostSaved::own(saved, &h.0);
            own(Some(h.id().untyped()), first.get(h).map(Skate1CharacterMaterial::to_skater))
        } else if let (Some(h), saved) = two {
            let h = GhostSaved::own(saved, &h.0);
            own(Some(h.id().untyped()), second.get(h).map(Skate2CharacterMaterial::to_skater))
        } else if let (Some(h), saved) = plain {
            let h = GhostSaved::own(saved, &h.0);
            own(Some(h.id().untyped()), standard.get(h).map(|m| SkaterMaterial { base: m.clone(), extension: default() }))
        } else {
            None
        };
        let Some((id, stock)) = stock else { continue };
        let source = SourceKey::of(id, &stock);
        let frames = frames_at(&look, seconds);
        let dressed = |board: &BoardLook, own: Option<&SkaterMaterial>| {
            let mut m = own.unwrap_or(&stock).clone();
            if own.is_some() {
                light_as(&mut m, &stock);
            }
            dress(&mut m, &look, own.is_some(), frames, |path, srgb| board.picture(path, srgb));
            m
        };

        if board.live.get(&entity).is_none_or(|l| l.model != look.model) {
            let mut pieces = Vec::new();
            let layers = RenderLayers::from_layers(&[0, 28]);
            if let Some(path) = &look.model {
                let parts = board.pieces.get(path).cloned();
                let gltf = board.models.get(path).and_then(|h| gltfs.get(h));
                let (Some(parts), Some(gltf), Some(binds)) = (parts, gltf, binds.get(&skin.inverse_bindposes)) else { continue };
                for part in parts.iter() {
                    let joint = skin.joints.iter().position(|j| joints.get(*j).is_ok_and(|n| n.as_str().eq_ignore_ascii_case(part.bone)));
                    let bound = joint.and_then(|j| Some((skin.joints[j], *binds.get(j)?)));
                    let primitive = gltf.meshes.get(part.mesh).and_then(|h| gltf_meshes.get(h))
                        .and_then(|m| m.primitives.iter().find(|p| p.index == part.primitive));
                    let (Some((joint, bind)), Some(primitive)) = (bound, primitive) else {
                        if board.warned.insert(format!("{path}#{}", part.bone)) {
                            warn!("Custom board: {path}: no {} on this skater, that piece is left out", part.bone);
                        }
                        continue;
                    };
                    let base = primitive.material.as_ref().and_then(|h| standard.get(h)).cloned().unwrap_or_default();
                    let own = SkaterMaterial { base, extension: default() };
                    let material = materials.add(dressed(&*board, Some(&own)));
                    // A skinned vertex is joint * inverse bind * position, so a child of the joint draws the same.
                    let piece = commands.spawn((
                        BoardPiece,
                        Mesh3d(primitive.mesh.clone()),
                        MeshMaterial3d(material.clone()),
                        Transform::from_matrix(bind * part.transform),
                        Visibility::Inherited,
                        layers.clone(),
                        ChildOf(joint),
                    )).id();
                    pieces.push(Piece { entity: piece, material, own: Some(own) });
                }
                if pieces.is_empty() {
                    take_off(&mut commands, &mut board.live, entity, &mut visibility);
                    continue;
                }
            } else {
                let material = materials.add(dressed(&*board, None));
                let piece = commands.spawn((
                    BoardPiece,
                    Mesh3d(mesh.0.clone()),
                    skin.clone(),
                    MeshMaterial3d(material.clone()),
                    Transform::default(),
                    Visibility::Inherited,
                    layers,
                    NoFrustumCulling,
                    ChildOf(parent.parent()),
                )).id();
                pieces.push(Piece { entity: piece, material, own: None });
            }
            take_off(&mut commands, &mut board.live, entity, &mut visibility);
            let Ok(mut visible) = visibility.get_mut(entity) else {
                for piece in &pieces {
                    commands.entity(piece.entity).try_despawn();
                }
                continue;
            };
            let before = std::mem::replace(&mut *visible, Visibility::Hidden);
            board.live.insert(entity, Live { slot, model: look.model.clone(), revision, source, frames, pieces, visibility: before });
            continue;
        }

        let Some(live) = board.live.get(&entity) else { continue };
        let whole = live.revision != revision || live.source != source;
        if !whole && live.frames == frames {
            continue;
        }
        for piece in &live.pieces {
            let faded = shown.get(piece.entity).ok().map(|m| m.0.clone()).filter(|h| *h != piece.material);
            if whole {
                let m = dressed(&*board, piece.own.as_ref());
                if let Some(copy) = faded.as_ref().and_then(|h| materials.get_mut(h)) {
                    write_faded(copy, &m);
                }
                if let Some(material) = materials.get_mut(&piece.material) {
                    *material = m;
                }
            } else {
                for handle in [Some(&piece.material), faded.as_ref()].into_iter().flatten() {
                    if let Some(material) = materials.get_mut(handle) {
                        set_cells(&mut material.extension, &look, frames);
                    }
                }
            }
        }
        if let Some(live) = board.live.get_mut(&entity) {
            (live.revision, live.source, live.frames) = (revision, source, frames);
        }
    }
}

/// The player's own part again.
fn take_off(commands: &mut Commands, live: &mut HashMap<Entity, Live>, entity: Entity, visibility: &mut Query<&mut Visibility>) {
    let Some(was) = live.remove(&entity) else { return };
    for piece in &was.pieces {
        commands.entity(piece.entity).try_despawn();
    }
    if let Ok(mut v) = visibility.get_mut(entity) {
        *v = was.visibility;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn options(v: serde_json::Value) -> BoardOptions {
        serde_json::from_value(v).unwrap()
    }

    fn set(board: &mut BoardLook, owner: &str, v: serde_json::Value) {
        board.set(owner, options(v.clone()), options(v), BoardFiles::default());
    }

    fn glb(nodes: serde_json::Value, attributes: serde_json::Value) -> Vec<u8> {
        let mut json = json!({
            "asset": {"version": "2.0"},
            "scene": 0,
            "scenes": [{"nodes": [0]}],
            "nodes": nodes,
            "meshes": [{"primitives": [{"attributes": attributes}]}],
            "buffers": [{"byteLength": 36}],
            "bufferViews": [{"buffer": 0, "byteLength": 36}],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0, 0, 0], "max": [0, 0, 0]},
                {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC2"},
                {"bufferView": 0, "componentType": 5121, "count": 3, "type": "VEC4"}
            ]
        })
        .to_string()
        .into_bytes();
        while json.len() % 4 != 0 {
            json.push(b' ');
        }
        let bin = [0u8; 36];
        let mut out = b"glTF".to_vec();
        out.extend(2u32.to_le_bytes());
        out.extend((28 + json.len() as u32 + bin.len() as u32).to_le_bytes());
        out.extend((json.len() as u32).to_le_bytes());
        out.extend(b"JSON");
        out.extend(json);
        out.extend((bin.len() as u32).to_le_bytes());
        out.extend(b"BIN\0");
        out.extend(bin);
        out
    }

    #[test]
    fn model_nodes_hang_on_the_named_bones() {
        let mapped = json!({"POSITION": 0, "TEXCOORD_0": 1});
        let nodes = json!([
            {"name": "board", "children": [1, 3], "translation": [0, 1, 0]},
            {"name": "truck_front.001", "children": [2]},
            {"name": "axle", "mesh": 0, "translation": [0, 0, 2]},
            {"name": "plate", "mesh": 0}
        ]);
        let mut pieces = read_model(&glb(nodes, mapped.clone()), 1).unwrap();
        pieces.sort_by_key(|p| p.bone);
        assert_eq!(pieces.iter().map(|p| p.bone).collect::<Vec<_>>(), [DECK_BONE, "TRUCK_FRONT"]);
        assert_eq!(pieces[1].transform.w_axis, Vec4::new(0.0, 1.0, 2.0, 1.0));

        let one = |name: &str| json!([{"name": name, "mesh": 0}]);
        assert_eq!(read_model(&glb(one("Left_WheelBack"), mapped.clone()), 2).unwrap()[0].bone, "LEFT_WHEELBACK");
        assert!(read_model(&glb(one("tire"), mapped.clone()), 2).unwrap_err().contains("LEFT_WHEELFRONT"));
        assert!(read_model(&glb(one("deck"), json!({"POSITION": 0})), 0).unwrap_err().contains("UV map"));
        assert!(read_model(&glb(one("deck"), json!({"POSITION": 0, "TEXCOORD_0": 1, "JOINTS_0": 2})), 0).unwrap_err().contains("rig"));
        assert!(read_model(&glb(json!([{"name": "empty"}]), mapped), 0).unwrap_err().contains("no meshes"));
        assert!(read_model(b"not a glb", 0).is_err());
    }

    #[test]
    fn griptape_is_colored_and_cut() {
        let png = |pixels: &[[u8; 4]]| {
            let image = Image::new(
                bevy::render::render_resource::Extent3d { width: pixels.len() as u32, height: 1, depth_or_array_layers: 1 },
                bevy::render::render_resource::TextureDimension::D2,
                pixels.concat(),
                bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::RENDER_WORLD,
            );
            let mut out = std::io::Cursor::new(Vec::new());
            image.try_into_dynamic().unwrap().write_to(&mut out, image::ImageFormat::Png).unwrap();
            out.into_inner()
        };
        let tape = png(&[[200, 100, 40, 255]; 4]);
        let cut = png(&[[0, 0, 0, 255], [255, 255, 255, 255]]);
        let run = |v: serde_json::Value, gap: Option<Vec<u8>>| {
            let look: AreaLook = serde_json::from_value(v).unwrap();
            let image = bake(&look, &(tape.clone(), look.cut.is_some().then(|| cut.clone()), gap)).unwrap();
            let data = image.data.unwrap();
            [data[..4].to_vec(), data[12..].to_vec()]
        };
        assert_eq!(run(json!({"picture": "t.png", "tint": [0.5, 1, 0]}), None), [[100, 100, 0, 255], [100, 100, 0, 255]]);
        assert_eq!(run(json!({"picture": "t.png", "cut": "c.png"}), None), [[200, 100, 40, 255], [200, 100, 40, 0]], "the deck shows through");
        assert_eq!(run(json!({"picture": "t.png", "cut": "c.png", "gap": [1, 0, 0]}), None)[1], [255, 0, 0, 255]);
        let wood = Some(png(&[[100, 80, 60, 255]]));
        assert_eq!(run(json!({"picture": "t.png", "cut": "c.png", "gap_picture": "w.png"}), wood)[1], [100, 80, 60, 255]);
    }

    #[test]
    fn a_look_changes_only_what_it_names() {
        let mut images = Assets::<Image>::default();
        let (stock_picture, new_picture) = (images.add(Image::default()), images.add(Image::default()));
        let mut stock = SkaterMaterial::default();
        stock.base.base_color_texture = Some(stock_picture.clone());
        stock.base.base_color = Color::srgb(0.2, 0.3, 0.4);
        stock.extension.enabled.x = 1.0;
        stock.extension.retail.tint = Vec4::new(0.1, 0.2, 0.3, 1.0);
        stock.extension.retail.options.z = -1.0;
        let worn = |v: serde_json::Value| {
            let mut m = stock.clone();
            let look: PartLook = serde_json::from_value(v).unwrap();
            dress(&mut m, &look, false, [0, 5, 0], |_, _| Some(new_picture.clone()));
            m
        };
        let tinted = worn(json!({"tint": [1, 0, 0]}));
        assert!(tinted.extension.retail.tint.abs_diff_eq(Vec4::new(1.0, 0.0, 0.0, 1.0), 1e-5));
        assert_eq!((tinted.base.base_color_texture, tinted.extension.enabled.x), (Some(stock_picture.clone()), 1.0));

        let pictured = worn(json!({"picture": "a.png"}));
        assert_eq!((pictured.base.base_color_texture, pictured.extension.enabled.x), (Some(new_picture.clone()), 0.0));
        assert!(pictured.extension.retail.tint.abs_diff_eq(Vec4::ONE, 1e-5), "the player's color does not tint it");
        assert_eq!(pictured.extension.board.w, PICTURE_SHINE);

        let metal = worn(json!({"metal": 1, "roughness": 0.25}));
        assert_eq!((metal.base.metallic, metal.base.perceptual_roughness), (1.0, 0.25));
        assert_eq!((metal.extension.retail.tint.w, metal.extension.retail.options.z), (0.0, 0.0), "the engine shades it");

        let mut model = SkaterMaterial::default();
        model.base.base_color = Color::linear_rgb(0.5, 0.25, 1.0);
        light_as(&mut model, &SkaterMaterial::default());
        assert_eq!(model.extension.board.w, 0.0, "nothing to take over from a part the engine shades");
        let mut lit = stock.clone();
        lit.extension.retail.light = Vec4::new(0.0, 1.0, 0.0, 0.5);
        light_as(&mut model, &lit);
        assert!(model.extension.retail.tint.abs_diff_eq(Vec4::new(0.5, 0.25, 1.0, 1.0), 1e-5), "its own color");
        assert_eq!((model.extension.retail.light, model.extension.board.w), (lit.extension.retail.light, MODEL_SHINE));
        let look: PartLook = serde_json::from_value(json!({"roughness": 0.25})).unwrap();
        dress(&mut model, &look, true, [0; 3], |_, _| None);
        assert_eq!((model.extension.retail.tint.w, model.extension.board.w), (0.0, 0.0), "the engine shades it when asked");

        let sheet = worn(json!({"graphic": {"picture": "a.png", "columns": 4, "rows": 2}}));
        assert_eq!(sheet.extension.board, Vec4::new(0.0, 1.0, 0.0, 0.0));
        assert_eq!(sheet.extension.board_graphic, Vec4::new(0.25, 0.5, 0.25, 0.5), "frame 5 of 4 x 2");
        assert_eq!((sheet.extension.board_graphic_texture, sheet.base.base_color_texture), (Some(new_picture.clone()), Some(stock_picture)));
    }

    #[test]
    fn a_mods_board_ends_with_the_mod_and_moving_pictures_keep_their_place() {
        let mut board = BoardLook::default();
        assert!(!board.active());
        set(&mut board, "dev.a", json!({"deck": {"tint": [1, 0, 0]}, "truck_tightness": 9}));
        set(&mut board, "dev.b", json!({"deck": {"tint": [0, 1, 0]}, "wheel_hardness": 0.1}));
        assert!(board.active());
        assert_eq!(board.equipment(0.7, 0.7), (1.0, 0.1));
        assert_eq!(board.merged.deck.as_ref().unwrap().tint, Some([1.0, 0.0, 0.0]));
        board.started = Some(3.0);
        set(&mut board, "dev.b", json!({"wheels": {"tint": [0, 0, 1]}}));
        assert_eq!(board.started, Some(3.0));
        set(&mut board, "dev.b", json!({"deck": {"grip": {"picture": "a.png"}}}));
        assert_eq!(board.started, None, "a new picture begins at its first frame");
        assert!(board.unchanged("dev.b", &options(json!({"deck": {"grip": {"picture": "a.png"}}}))));
        board.clear_owner("dev.a");
        assert_eq!((board.equipment(0.7, 0.7), board.merged.deck.as_ref().unwrap().tint), ((0.7, 0.7), None));
        board.clear_owner("dev.b");
        assert_eq!(board.merged, BoardOptions::default());
        assert!(!board.active());
    }

    #[test]
    fn a_part_is_drawn_in_place_of_the_stock_one_and_given_back() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<Gltf>()
            .init_asset::<GltfMesh>()
            .init_asset::<SkinnedMeshInverseBindposes>()
            .init_asset::<StandardMaterial>()
            .init_asset::<SkaterMaterial>()
            .init_asset::<CharacterMaterial>()
            .init_asset::<Skate1CharacterMaterial>()
            .init_asset::<Skate2CharacterMaterial>()
            .init_resource::<BoardLook>()
            .add_systems(Update, present);
        let stock = app.world_mut().resource_mut::<Assets<SkaterMaterial>>().add(SkaterMaterial::default());
        let root = app.world_mut().spawn(crate::world::PlayerRoot).id();
        let holder = app.world_mut().spawn_empty().id();
        let [trucks, wheels, remote] = [(root, "Retail_SkateTruck"), (root, "Retail_SkateWheel"), (holder, "Retail_SkateTruck")].map(|(parent, material)| {
            app.world_mut().spawn((
                GltfMaterialName(material.into()),
                Mesh3d::default(),
                SkinnedMesh::default(),
                MeshMaterial3d(stock.clone()),
                Visibility::Inherited,
                ChildOf(parent),
            )).id()
        });
        let seen = |app: &App, e: Entity| *app.world().get::<Visibility>(e).unwrap();

        set(&mut app.world_mut().resource_mut::<BoardLook>(), "dev.a", json!({"trucks": {"tint": [1, 0, 0]}}));
        app.update();
        app.update();
        assert_eq!([trucks, wheels, remote].map(|e| seen(&app, e)), [Visibility::Hidden, Visibility::Inherited, Visibility::Inherited]);
        let mut pieces = app.world_mut().query_filtered::<(&ChildOf, &MeshMaterial3d<SkaterMaterial>), With<BoardPiece>>();
        let drawn: Vec<_> = pieces.iter(app.world()).map(|(p, m)| (p.parent(), m.0.clone())).collect();
        assert_eq!(drawn.len(), 1);
        assert_eq!(drawn[0].0, root);
        let materials = app.world().resource::<Assets<SkaterMaterial>>();
        assert_eq!(materials.get(&drawn[0].1).unwrap().base.base_color, Color::srgb(1.0, 0.0, 0.0));
        assert_eq!(materials.get(&stock).unwrap().base.base_color, SkaterMaterial::default().base.base_color, "the player's own is untouched");

        app.world_mut().resource_mut::<BoardLook>().clear_owner("dev.a");
        app.update();
        assert_eq!(seen(&app, trucks), Visibility::Inherited);
        assert_eq!(pieces.iter(app.world()).count(), 0);
        assert!(!app.world().resource::<BoardLook>().active());
    }
}
