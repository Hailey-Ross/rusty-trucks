//! Skater faces: the clips' FACE keys over each character's own head. docs/hails-additions/56-faces.md#engine
use crate::{
    animation::{AnimationStatus, native_matrix, render_basis},
    custom_models::NativeModelRoot,
    living_world::npc_skaters::{NpcPuppet, NpcSkater},
};
use bevy::{mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes}, prelude::*};
use skate_core::animation::{
    face_mix::{self, FaceMix, FaceOverrides, FaceSource, FaceTarget},
    output::{NativeMatrix, Sqt, sqt_to_matrix},
    playback_tree::PoseCommand,
};
use skate_data::{
    face_banks::{CREATED_FEMALE, CREATED_MALE, FaceBank, MAX_BONES},
    scene_clip::{SceneClip, sqt},
};
use std::{collections::{HashMap, HashSet}, path::Path, sync::Arc};

/// The face joints a skater head may carry (the export's list, `character_glb.py` `FACE`).
const FACE_BONES: [&str; 33] = [
    "FACE", "OFFSET_JAW", "JAW", "OFFSET_CHIN", "CHIN", "TONGUE", "TONGUETIP", "LOWERLIP", "UPPERLIP",
    "LEFTLOWERLIP", "LEFTCHEEK", "LEFTCREASE", "LEFTEYE", "LEFTINNEREYEBROW", "LEFTLOWEYELID", "LEFTMOUTH", "LEFTNOSE",
    "LEFTOUTEREYEBROW", "LEFTUPCHEEK", "LEFTUPEYELID", "LEFTUPPERLIP",
    "RIGHTLOWERLIP", "RIGHTCHEEK", "RIGHTCREASE", "RIGHTEYE", "RIGHTINNEREYEBROW", "RIGHTLOWEYELID", "RIGHTMOUTH", "RIGHTNOSE",
    "RIGHTOUTEREYEBROW", "RIGHTUPCHEEK", "RIGHTUPEYELID", "RIGHTUPPERLIP",
];
const EMPTY: Sqt = Sqt { scale: [1.0; 4], rotation: [0.0, 0.0, 0.0, 1.0], translation: [0.0, 0.0, 0.0, 1.0] };

/// Face mixes that replace the clips' own, by owner (mods, engine systems).
#[derive(Resource, Default)]
pub(crate) struct Faces(pub FaceOverrides);

/// A character's bank and its bind globals relative to HEAD.
struct Rig {
    bank: FaceBank,
    rest: [Mat4; MAX_BONES],
}

impl Rig {
    fn new(bank: FaceBank) -> Self {
        let mut rest = [Mat4::IDENTITY; MAX_BONES];
        compose(&bank.parents, bank.bind.iter().copied(), &mut rest);
        Self { bank, rest }
    }

    fn bone(&self, name: &str) -> Option<usize> {
        self.bank.names.iter().position(|n| n == name)
    }
}

fn compose(parents: &[i32], locals: impl Iterator<Item = Sqt>, out: &mut [Mat4]) {
    for (i, (&parent, local)) in parents.iter().zip(locals).enumerate() {
        let local = native_matrix(sqt_to_matrix(local));
        out[i] = usize::try_from(parent).map_or(local, |p| out[p] * local);
    }
}

/// A scene clip's face bones and their bind relative to HEAD: docs/hails-additions/56-faces.md#cutscenes
pub(crate) struct ClipFace {
    head: usize,
    bones: Vec<(&'static str, usize, Mat4)>,
}

impl ClipFace {
    /// `bind`: the clip file's stored pose. `None` without face bones (a ped rig's Jaw alone is none).
    pub(crate) fn new(bind: &SceneClip) -> Option<Self> {
        let head = bind.bone_names.iter().position(|n| n.eq_ignore_ascii_case("HEAD"))?;
        let mut globals = vec![Mat4::IDENTITY; bind.bone_names.len()];
        compose(&bind.parents, bind.frames.first()?.iter().map(|w| sqt(*w)), &mut globals);
        let to_head = globals[head].inverse();
        let bones: Vec<_> = bind.bone_names.iter().enumerate().filter_map(|(i, n)| Some((face_bone(n)?, i, to_head * globals[i]))).collect();
        bones.iter().any(|b| b.0 != "JAW").then_some(Self { head, bones })
    }
}

/// A scene clip file and its actor's face.
pub(crate) fn load_scene_clip(path: &Path) -> Result<(SceneClip, Option<ClipFace>), String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let bind = SceneClip::parse_bind(bytes.clone())?;
    Ok((SceneClip::parse(bytes)?, ClipFace::new(&bind)))
}

/// The banks loaded so far (`None`: unavailable, one warning) and the native characters' bank names.
#[derive(Resource, Default)]
pub(crate) struct FaceBanks {
    rigs: HashMap<String, Option<Arc<Rig>>>,
    recipes: Option<HashMap<String, String>>,
}

impl FaceBanks {
    fn rig(&mut self, root: &Path, name: &str) -> Option<Arc<Rig>> {
        if let Some(rig) = self.rigs.get(name) {
            return rig.clone();
        }
        let rig = match FaceBank::load(root, name) {
            Ok(bank) => {
                info!("FACE_BANK {name} bones={} poses={}", bank.names.len(), bank.pose_count());
                Some(Arc::new(Rig::new(bank)))
            }
            Err(e) => {
                warn!("Face bank unavailable: {e}");
                None
            }
        };
        self.rigs.insert(name.to_owned(), rig.clone());
        rig
    }

    /// The native character's face bank: its recipe name.
    fn recipe(&mut self, root: &Path, key: &str) -> Option<&str> {
        self.recipes.get_or_insert_with(|| {
            let entries = crate::customiser_parts::asset_directory(root).join("native-roster/entries");
            std::fs::read_dir(entries).into_iter().flatten().flatten()
                .filter_map(|e| serde_json::from_slice::<serde_json::Value>(&std::fs::read(e.path().join("manifest.json")).ok()?).ok())
                .filter_map(|m| Some((m["native"]["key"].as_str()?.to_owned(), m["native"]["recipe"].as_str()?.to_owned())))
                .collect()
        }).get(key).map(String::as_str)
    }
}

struct FaceJoint {
    entity: Entity,
    name: &'static str,
    /// The skin's inverse binds with this joint's and HEAD's index: the joint's rest, whatever pose it holds now.
    binds: Handle<SkinnedMeshInverseBindposes>,
    index: usize,
    head: Option<usize>,
    /// The face joint it hangs on; `None`: HEAD.
    parent: Option<usize>,
}

/// A joint on a rig: `offset` takes the bone's bank frame to the joint's own frame, so the bank's rest pose is the
/// character's own bind.
struct BoundJoint {
    entity: Entity,
    parent: Option<usize>,
    bone: Option<usize>,
    offset: Mat4,
}

#[derive(Default)]
enum State {
    #[default]
    Waiting,
    Still,
    Bound(Arc<Rig>, Vec<BoundJoint>),
    /// On a scene clip's bones, with the clip's HEAD index.
    Scene(usize, Vec<BoundJoint>),
}

/// One skater's face joints and what drives them.
#[derive(Default)]
pub(crate) struct Face {
    joints: Vec<FaceJoint>,
    state: State,
    mix: Option<FaceMix>,
}

fn face_bone(name: &str) -> Option<&'static str> {
    FACE_BONES.iter().copied().find(|b| b.eq_ignore_ascii_case(name))
}

impl Face {
    /// Take a skin's face joints (under HEAD through face joints only) and mark them seen, so the body binding leaves
    /// them alone. A ped head carries a Jaw but none of the others: it stays with its own rig.
    pub(crate) fn take(&mut self, skin: &SkinnedMesh, nodes: &Query<(&Name, &Transform)>, parents: &Query<&ChildOf>, seen: &mut HashSet<Entity>) {
        let bone = |e: Entity| nodes.get(e).ok().and_then(|(n, _)| face_bone(n.as_str()));
        let is_head = |e: Entity| nodes.get(e).is_ok_and(|(n, _)| n.as_str().eq_ignore_ascii_case("HEAD"));
        if !skin.joints.iter().any(|&j| bone(j).is_some_and(|b| b != "JAW")) {
            return;
        }
        let head = skin.joints.iter().position(|&j| is_head(j));
        let first = self.joints.len();
        for (index, &entity) in skin.joints.iter().enumerate() {
            let Some(name) = bone(entity) else { continue };
            if !seen.contains(&entity) && parents.iter_ancestors(entity).find(|&p| bone(p).is_none()).is_some_and(is_head) {
                seen.insert(entity);
                self.joints.push(FaceJoint { entity, name, binds: skin.inverse_bindposes.clone(), index, head, parent: None });
            }
        }
        for i in first..self.joints.len() {
            let above = parents.get(self.joints[i].entity).ok().map(|c| c.parent());
            self.joints[i].parent = self.joints.iter().position(|j| Some(j.entity) == above);
        }
    }

    fn waiting(&self) -> bool {
        matches!(self.state, State::Waiting) && !self.joints.is_empty()
    }

    /// Each joint's own rest relative to HEAD, in the skin's frame. `None` until the skins' binds are loaded.
    fn rests(&self, binds: &Assets<SkinnedMeshInverseBindposes>) -> Option<Vec<Mat4>> {
        self.joints.iter().map(|j| {
            let binds = binds.get(&j.binds)?;
            Some(*binds.get(j.head?)? * binds.get(j.index)?.inverse())
        }).collect()
    }

    fn bind(&mut self, rig: Arc<Rig>, rests: &[Mat4]) {
        let joints = self.bound(rests, |name| rig.bone(name).map(|b| (b, rig.rest[b])));
        self.state = State::Bound(rig, joints);
    }

    /// The joints on the bones `bone` names, with each bone's rest relative to HEAD.
    fn bound(&self, rests: &[Mat4], bone: impl Fn(&str) -> Option<(usize, Mat4)>) -> Vec<BoundJoint> {
        let basis = render_basis();
        self.joints.iter().zip(rests).map(|(j, rest)| {
            let own = basis * *rest;
            let bone = bone(j.name);
            BoundJoint { entity: j.entity, parent: j.parent, bone: bone.map(|b| b.0), offset: bone.map_or(own, |(_, rest)| rest.inverse() * own) }
        }).collect()
    }

    /// Bind to a scene clip's face bones once the skins' binds are loaded; without face bones the face rests.
    fn bind_scene(&mut self, clip: Option<&ClipFace>, binds: &Assets<SkinnedMeshInverseBindposes>) {
        if !self.waiting() {
            return;
        }
        let Some(rests) = self.rests(binds) else { return };
        let joints = self.bound(&rests, |name| clip?.bones.iter().find(|b| b.0 == name).map(|b| (b.1, b.2)));
        info!("FACE_SCENE joints={} clip_bones={}", joints.len(), clip.map_or(0, |c| c.bones.len()));
        self.state = State::Scene(clip.map_or(0, |c| c.head), joints);
    }

    /// Bind the gameplay face again after a scene moved its joints (a face without a bank goes back to rest).
    pub(crate) fn rebind(&mut self) {
        self.state = State::Waiting;
    }

    /// The largest distance between a joint's own rest and the rig's.
    fn distance(&self, rig: &Rig, rests: &[Mat4]) -> f32 {
        let basis = render_basis();
        self.joints.iter().zip(rests)
            .filter_map(|(j, rest)| Some((rig.rest[rig.bone(j.name)?].w_axis - basis * rest.w_axis).truncate().length()))
            .fold(0.0, f32::max)
    }

    /// The face joints' locals for the body's pose commands (or the override's mix), appended to `out`. The joints
    /// keep their own bind: the bank's poses move them from there.
    pub(crate) fn transforms_into(&self, commands: &[PoseCommand], source: &impl FaceSource, out: &mut Vec<(Entity, Transform)>) {
        let State::Bound(rig, joints) = &self.state else { return };
        let evaluated;
        let mix = match &self.mix {
            Some(mix) => mix,
            None => {
                let Some(mix) = face_mix::evaluate(commands, source) else { return };
                evaluated = mix;
                &evaluated
            }
        };
        let mut locals = [EMPTY; MAX_BONES];
        rig.bank.locals(mix.poses(), &mut locals);
        let mut posed = [Mat4::IDENTITY; MAX_BONES];
        compose(&rig.bank.parents, locals.into_iter(), &mut posed);
        out.extend(joint_transforms(joints, |b| posed[b]));
    }
}

/// The joints' locals for their bones' posed globals relative to HEAD.
fn joint_transforms<'a>(joints: &'a [BoundJoint], posed: impl Fn(usize) -> Mat4 + 'a) -> impl Iterator<Item = (Entity, Transform)> + 'a {
    let global = move |j: &BoundJoint| j.bone.map_or(Mat4::IDENTITY, &posed) * j.offset;
    let to_skin = render_basis().inverse();
    joints.iter().map(move |j| {
        let above = j.parent.map_or(to_skin, |p| global(&joints[p]).inverse());
        (j.entity, Transform::from_matrix(above * global(j)))
    })
}

/// Pose a scene actor's face from its clip's globals; `face` belongs to the scene's own binding.
pub(crate) fn pose_scene(world: &mut World, face: &mut Face, clip: Option<&ClipFace>, globals: &[NativeMatrix]) {
    if let Some(binds) = world.get_resource::<Assets<SkinnedMeshInverseBindposes>>() {
        face.bind_scene(clip, binds);
    }
    let State::Scene(head, joints) = &face.state else { return };
    let Some(to_head) = globals.get(*head).map(|g| native_matrix(*g).inverse()) else { return };
    for (entity, local) in joint_transforms(joints, |b| globals.get(b).map_or(Mat4::IDENTITY, |g| to_head * native_matrix(*g))) {
        if let Some(mut node) = world.get_mut::<Transform>(entity) {
            *node = local;
        }
    }
}

/// Gives each newly bound skater its face bank, and the overrides to every face when they change.
#[allow(clippy::too_many_arguments)]
pub(crate) fn attach_faces(
    config: Res<crate::config::Config>,
    binds: Option<Res<Assets<SkinnedMeshInverseBindposes>>>,
    overrides: Res<Faces>,
    mut banks: ResMut<FaceBanks>,
    mut player: ResMut<AnimationStatus>,
    mut npcs: Query<(&NpcSkater, &mut NpcPuppet)>,
    natives: Query<&NativeModelRoot>,
    parents: Query<&ChildOf>,
    mut nodes: Query<&mut Transform>,
) {
    let Some(binds) = binds else { return };
    let changed = overrides.is_changed();
    let root = &config.asset_root;
    if player.face.waiting() || changed {
        let key = player.face.joints.first().and_then(|j| parents.iter_ancestors(j.entity).find_map(|p| natives.get(p).ok()));
        let name = key.map(|k| banks.recipe(root, &k.0).unwrap_or(&k.0).to_owned());
        attach(&mut player.face, name, overrides.0.get(FaceTarget::Player), root, &binds, &mut banks, &mut nodes);
    }
    for (npc, mut puppet) in &mut npcs {
        if !puppet.bindings.as_ref().is_some_and(|b| b.face.waiting() || changed) {
            continue;
        }
        // A teammate wears a created skater: no native character of that name.
        let name = banks.recipe(root, &npc.character).map(str::to_owned);
        if let Some(bindings) = puppet.bindings.as_mut() {
            attach(&mut bindings.face, name, overrides.0.get(FaceTarget::Npc(npc.id.serial)), root, &binds, &mut banks, &mut nodes);
        }
    }
}

/// `name`: the character's bank; `None`: a created skater, whose bank is the one its head was built on.
fn attach(
    face: &mut Face,
    name: Option<String>,
    mix: Option<&FaceMix>,
    root: &Path,
    binds: &Assets<SkinnedMeshInverseBindposes>,
    banks: &mut FaceBanks,
    nodes: &mut Query<&mut Transform>,
) {
    face.mix = mix.cloned();
    if !face.waiting() {
        return;
    }
    let Some(rests) = face.rests(binds) else { return };
    let rig = match name {
        Some(name) => banks.rig(root, &name),
        None => [CREATED_MALE, CREATED_FEMALE].into_iter().filter_map(|n| banks.rig(root, n))
            .min_by(|a, b| face.distance(a, &rests).total_cmp(&face.distance(b, &rests))),
    };
    if let Some(rig) = rig {
        face.bind(rig, &rests);
        return;
    }
    // No bank: a still face, also when these joints showed another pose before.
    face.state = State::Still;
    for (j, rest) in face.joints.iter().zip(&rests) {
        if let Ok(mut node) = nodes.get_mut(j.entity) {
            *node = Transform::from_matrix(j.parent.map_or(*rest, |p| rests[p].inverse() * *rest));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::SystemState;
    use skate_core::animation::face_mix::FaceKeys;
    use skate_data::hand_banks::HandBank;

    struct Shows(usize);
    impl FaceSource for Shows {
        fn face(&self, _clip: &str, _time: f32) -> FaceKeys {
            [(self.0, 1.0), (0, 0.0)]
        }
    }

    fn at(x: f32) -> Sqt {
        Sqt { translation: [x, 0.0, 0.0, 1.0], ..EMPTY }
    }

    /// FACE > OFFSET_JAW > JAW (at x 1) > LOWERLIP (at x 2); pose 1 turns the jaw a quarter about z.
    fn rig() -> Arc<Rig> {
        let half = std::f32::consts::FRAC_PI_4.sin();
        let turned = Sqt { rotation: [0.0, 0.0, half, half], ..at(1.0) };
        let library = HandBank { names: vec!["JAW".into(), "LOWERLIP".into()], parents: vec![-1, -1], clip: "A".into(), fps: 60.0,
            poses: vec![vec![at(1.0), at(1.0)], vec![turned, at(1.0)]] };
        let word = |x: f32| [1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0, x, 0.0, 0.0].map(f32::to_bits);
        let bind = SceneClip { name: "A".into(), bone_names: ["FACE", "OFFSET_JAW", "JAW", "LOWERLIP"].map(String::from).to_vec(),
            parents: vec![-1, 0, 1, 2], fps: 30.0, frames: vec![vec![word(0.0), word(0.0), word(1.0), word(1.0)]] };
        Arc::new(Rig::new(FaceBank::new(library, &[at(1.0), at(1.0)], bind).unwrap()))
    }

    /// A native point in the skin's frame.
    fn skin(p: Vec3) -> Vec3 {
        render_basis().inverse().transform_point3(p)
    }

    /// HEAD with JAW and LOWERLIP right under it (as most pro heads have them), the lip off the bank's place.
    fn head(world: &mut World, jaw: &str, lip: &str) -> (Face, Entity, Entity, Assets<SkinnedMeshInverseBindposes>, HashSet<Entity>) {
        let head = world.spawn((Name::new("HEAD"), Transform::default())).id();
        let jaw = world.spawn((Name::new(jaw.to_owned()), Transform::default(), ChildOf(head))).id();
        let lip = world.spawn((Name::new(lip.to_owned()), Transform::default(), ChildOf(head))).id();
        let place = Mat4::from_translation(Vec3::new(0.0, 1.6, 0.0));
        let mut binds = Assets::default();
        let inverse = [Vec3::ZERO, skin(Vec3::X), skin(Vec3::new(2.0, 0.0, 1.0))].map(|p| (place * Mat4::from_translation(p)).inverse());
        let mesh = SkinnedMesh { inverse_bindposes: binds.add(SkinnedMeshInverseBindposes::from(inverse.to_vec())), joints: vec![head, jaw, lip] };
        let (mut face, mut seen) = (Face::default(), HashSet::new());
        let mut queries: SystemState<(Query<(&Name, &Transform)>, Query<&ChildOf>)> = SystemState::new(world);
        let (nodes, parents) = queries.get(world);
        face.take(&mesh, &nodes, &parents, &mut seen);
        (face, jaw, lip, binds, seen)
    }

    #[test]
    fn a_pose_moves_the_joints_from_the_characters_own_bind() {
        let mut world = World::new();
        let (mut face, jaw, lip, binds, seen) = head(&mut world, "Jaw", "LowerLip");
        assert_eq!(seen, HashSet::from([jaw, lip]));
        let rests = face.rests(&binds).unwrap();
        face.bind(rig(), &rests);
        let commands = [PoseCommand::Clip { name: "A".into(), previous_time: 0.0, time: 0.0, loops: 0 }];
        let lip_at = |face: &Face, pose: usize| {
            let mut out = Vec::new();
            face.transforms_into(&commands, &Shows(pose), &mut out);
            assert_eq!(out.iter().map(|(e, _)| *e).collect::<Vec<_>>(), vec![jaw, lip]);
            out[1].1.translation
        };
        assert!(lip_at(&face, 0).abs_diff_eq(skin(Vec3::new(2.0, 0.0, 1.0)), 1e-5), "pose 0 keeps the own bind");
        assert!(lip_at(&face, 1).abs_diff_eq(skin(Vec3::new(1.0, 1.0, 1.0)), 1e-5), "the lip swings with the jaw");
        face.mix = Some(FaceMix::from_poses(&[(1, 1.0)]));
        assert!(lip_at(&face, 0).abs_diff_eq(skin(Vec3::new(1.0, 1.0, 1.0)), 1e-5), "an override replaces the clip's pose");
        assert!((face.distance(&rig(), &rests) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn a_face_without_a_bank_rests_and_a_ped_jaw_is_left_to_its_rig() {
        let mut world = World::new();
        let (mut face, _, lip, binds, _) = head(&mut world, "JAW", "LOWERLIP");
        world.get_mut::<Transform>(lip).unwrap().translation = Vec3::splat(9.0);
        let mut nodes: SystemState<Query<&mut Transform>> = SystemState::new(&mut world);
        let mut banks = FaceBanks::default();
        attach(&mut face, Some("nobody".into()), None, Path::new("no-such-install"), &binds, &mut banks, &mut nodes.get_mut(&mut world));
        assert!(matches!(face.state, State::Still));
        assert!(world.get::<Transform>(lip).unwrap().translation.abs_diff_eq(skin(Vec3::new(2.0, 0.0, 1.0)), 1e-5));
        let mut out = Vec::new();
        face.transforms_into(&[], &Shows(1), &mut out);
        assert!(out.is_empty());

        let (ped, _, _, _, seen) = head(&mut World::new(), "Jaw", "Eyelids");
        assert!(ped.joints.is_empty() && seen.is_empty());
    }

    /// HIPS > HEAD > FACE > JAW (at x 1) > LOWERLIP (at x 2): the clip's own actor, its hips turned and away from the origin.
    fn scene_clip(jaw_turned: bool) -> SceneClip {
        let half = std::f32::consts::FRAC_PI_4.sin();
        let word = |x: f32, turned: bool| {
            let (y, z, w) = if turned { (0.0, half, half) } else { (0.0, 0.0, 1.0) };
            [1.0, 1.0, 1.0, 0.0, y, z, w, x, 0.0, 0.0].map(f32::to_bits)
        };
        SceneClip { name: "S".into(), bone_names: ["HIPS", "HEAD", "FACE", "JAW", "LOWERLIP"].map(String::from).to_vec(),
            parents: vec![-1, 0, 1, 2, 3], fps: 30.0,
            frames: vec![vec![word(40.0, true), word(3.0, true), word(0.0, false), word(1.0, jaw_turned), word(1.0, false)]] }
    }

    fn scene_globals(clip: &SceneClip) -> Vec<NativeMatrix> {
        let mut globals: Vec<_> = clip.frames[0].iter().map(|w| sqt_to_matrix(sqt(*w))).collect();
        skate_core::animation::output::compose_hierarchy_in_place(globals.len() as i32, &clip.parents, -1, &mut globals).unwrap();
        globals
    }

    #[test]
    fn a_scene_clip_moves_another_head_from_its_own_bind() {
        let mut world = World::new();
        let (mut face, jaw, lip, binds, _) = head(&mut world, "JAW", "LOWERLIP");
        world.insert_resource(binds);
        let clip = ClipFace::new(&scene_clip(false)).unwrap();
        let at = |world: &World, e: Entity| world.get::<Transform>(e).unwrap().translation;
        pose_scene(&mut world, &mut face, Some(&clip), &scene_globals(&scene_clip(false)));
        assert!(at(&world, jaw).abs_diff_eq(skin(Vec3::X), 1e-4), "{:?}", at(&world, jaw));
        assert!(at(&world, lip).abs_diff_eq(skin(Vec3::new(2.0, 0.0, 1.0)), 1e-4), "the clip's bind keeps the own bind");
        pose_scene(&mut world, &mut face, Some(&clip), &scene_globals(&scene_clip(true)));
        assert!(at(&world, jaw).abs_diff_eq(skin(Vec3::X), 1e-4));
        assert!(at(&world, lip).abs_diff_eq(skin(Vec3::new(1.0, 1.0, 1.0)), 1e-4), "the lip swings with the jaw: {:?}", at(&world, lip));

        // The gameplay binding does not play a scene, and the scene's does not play a bank.
        let mut out = Vec::new();
        face.transforms_into(&[], &Shows(1), &mut out);
        assert!(out.is_empty());
        face.rebind();
        assert!(face.waiting());
    }

    #[test]
    fn a_clip_without_face_bones_rests_the_face() {
        let mut bare = scene_clip(true);
        for (name, new) in bare.bone_names.iter_mut().zip(["HIPS", "HEAD", "HEADEND", "JAW", "EYELIDS"]) {
            *name = new.into();
        }
        assert!(ClipFace::new(&bare).is_none(), "a ped rig");
        let mut world = World::new();
        let (mut face, _, lip, binds, _) = head(&mut world, "JAW", "LOWERLIP");
        world.insert_resource(binds);
        world.get_mut::<Transform>(lip).unwrap().translation = Vec3::splat(9.0);
        pose_scene(&mut world, &mut face, None, &scene_globals(&bare));
        assert!(world.get::<Transform>(lip).unwrap().translation.abs_diff_eq(skin(Vec3::new(2.0, 0.0, 1.0)), 1e-4));
    }

    /// SKATE3_ASSET_ROOT=<install>\assets: 78 of the 353 cutscene clips with a face move it, and Coach Frank's welcome
    /// blinks at frame 66 (values decoded with a separate reader, doc 56).
    #[test]
    #[ignore]
    fn the_installed_scene_clips_move_faces() {
        let root = std::path::PathBuf::from(std::env::var("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT")).join("private/hud/scene/anim");
        let posed = |clip: &SceneClip, face: &ClipFace, frame: usize| -> Vec<Mat4> {
            let mut globals = vec![Mat4::IDENTITY; clip.bone_names.len()];
            compose(&clip.parents, clip.frames[frame].iter().map(|w| sqt(*w)), &mut globals);
            let to_head = globals[face.head].inverse();
            face.bones.iter().map(|b| to_head * globals[b.1]).collect()
        };
        let turn = |a: Mat4, b: Mat4| a.to_scale_rotation_translation().1.angle_between(b.to_scale_rotation_translation().1).to_degrees();
        let (mut faces, mut moving) = (0, 0);
        for file in std::fs::read_dir(&root).unwrap().flatten() {
            let Ok((clip, Some(face))) = load_scene_clip(&file.path()) else { continue };
            faces += 1;
            let first = posed(&clip, &face, 0);
            moving += usize::from((1..clip.frames.len()).any(|f| posed(&clip, &face, f).iter().zip(&first)
                .any(|(a, b)| turn(*a, *b) > 1.0 || a.w_axis.distance(b.w_axis) > 0.0008)));
        }
        assert_eq!((faces, moving), (353, 78));

        let (clip, face) = load_scene_clip(&root.join("06_CoachIntro_Frank1.abin")).unwrap();
        let face = face.unwrap();
        let from_bind = |frame, name| {
            let i = face.bones.iter().position(|b| b.0 == name).unwrap();
            turn(posed(&clip, &face, frame)[i], face.bones[i].2)
        };
        assert!((from_bind(60, "LEFTUPEYELID") - 4.70).abs() < 0.1 && (from_bind(66, "LEFTUPEYELID") - 29.69).abs() < 0.1);
        assert!((from_bind(66, "JAW") - 4.63).abs() < 0.1);
    }
}
