//! The NIS player (in-engine cutscenes: the Skate School lesson demos, the story scenes): plays a scene of the scene
//! table (`private/hud/scene/scene_000.bin`) for the presentation's NIS event. The scene's actor wears its character
//! on the player rig (as FE 62's preview does) and poses with its clip; the scene ends after its length.
//! Details: docs/hails-additions/43-career.md#nis-scenes
use crate::{animation::AnimationStatus, faces::{ClipFace, load_scene_clip}, presentation_run::Presenter, world::PlayerRoot};
use bevy::prelude::*;
use skate_data::{scene_clip::SceneClip, scene_table::Scene};
use std::{collections::HashMap, path::PathBuf, sync::Arc};

static PLAYING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A scene is running (the gameplay HUD hides meanwhile).
pub(crate) fn playing() -> bool {
    PLAYING.load(std::sync::atomic::Ordering::Relaxed)
}

/// The overlay number that opens the end dialog over the running scene (825F0028).
const END_DIALOG: u32 = 17;

/// The end dialog over a win scene, between the challenge hosts and the player: doc 43 "Win scenes and the photo flash".
#[derive(Resource, Default)]
pub(crate) struct SceneEndDialog {
    host: Option<String>,
    due: bool,
}

impl SceneEndDialog {
    /// Set with the scene's request by a host that opens the dialog when [`Self::take_due`] says so, and stops the scene
    /// with the player's choice. Only such a scene goes round and cannot be skipped; without a host it plays to its end.
    pub(crate) fn host(&mut self, scene: &str) {
        self.host = Some(scene.to_owned());
        self.due = false;
    }

    /// The scene reached the point that opens the dialog (once).
    pub(crate) fn take_due(&mut self) -> bool {
        std::mem::take(&mut self.due)
    }

    /// The player starts `scene`: whether its dialog is hosted.
    fn begin(&mut self, scene: &str) -> bool {
        self.due = false;
        self.host.take().is_some_and(|h| h == scene)
    }
}

/// Where a take's points leave the scene as it goes from `from` to `to` (seconds of its `length`): the seconds to hold,
/// and the scene time to go to. NOT RETAIL YET: 2 (stop), 5 (sequence shot), 6 (notify), 8 (the next trick).
fn point_events(points: &[skate_data::ice_camera::FreezePoint], length: f32, from: f32, to: f32) -> (f32, Option<f32>) {
    let hold = crate::nis_camera::passed(points, length, from, to).filter_map(|p| p.hold_seconds()).last().unwrap_or(0.0);
    (hold, crate::nis_camera::seek(points, from / length, to / length))
}

#[derive(Default)]
struct Player {
    /// The scene table by name (loaded once; `None` = no table in the install).
    scenes: Option<Option<Arc<HashMap<String, Scene>>>>,
    running: Option<Running>,
}

struct Running {
    scene: Scene,
    /// `None`: a flyover, a camera without actors.
    clip: Option<Arc<SceneClip>>,
    /// The clip's own actor's face (`None`: no face bones, the face rests).
    face: Option<ClipFace>,
    time: f32,
    /// The player's character before the scene, put back at the end.
    saved: Option<Option<String>>,
    swapped: bool,
    bindings: Option<AnimationStatus>,
    skins: usize,
    /// The scene's ICE camera takes and its edit (ice_camera::scene_edit; empty: take 0 straight through).
    tracks: Vec<skate_core::camera_track::CameraTrack>,
    edit: Vec<skate_data::ice_camera::Shot>,
    /// Where the edit ends (the scene length without an edit).
    end: f32,
    /// The scene time the current shot shows (actors and camera pose at it) and its take.
    source: f32,
    take: usize,
    /// Per take, its depth of field (nis_dof.rs).
    focus: Vec<Option<skate_data::ice_camera::TakeFocusKeys>>,
    /// Per take, its fisheye keys (nis_fisheye.rs).
    fisheye: Vec<Option<skate_data::ice_camera::TakeFisheye>>,
    /// Per take, its bloom and radial blur keys (retail_bloom.rs).
    bloom: Vec<skate_data::ice_camera::TakeBloom>,
    /// Per take, its lens, time scale and shake (nis_camera.rs).
    channels: crate::nis_camera::Channels,
    /// Its colors, sun, shadow and fade (nis_looks.rs) and its lines (nis_take_speech.rs).
    looks: crate::nis_looks::Looks,
    speech: crate::nis_take_speech::Speech,
    /// Its captions, against the scene time.
    subtitles: Option<skate_data::subtitles::Subtitler>,
    /// The scene seconds this frame advanced, and the rate the take sets for the next one.
    step: f32,
    rate: f32,
    /// Per take, its post-audio points (research b1177) and the (take, point) pairs already played.
    posts: Vec<Vec<skate_data::ice_camera::PostEvent>>,
    posted: Vec<(usize, usize)>,
    /// Per take, its FREEZE_CMD points, the take time they were read up to, and the seconds left of a hold.
    freezes: Vec<Vec<skate_data::ice_camera::FreezePoint>>,
    read_to: Option<f32>,
    hold: f32,
    /// The end dialog opens over the scene (`SceneEndDialog`): `Some(true)` once it was asked for.
    end_dialog: Option<bool>,
    /// Per take, the cards its camera shows (nis_overlays.rs).
    overlays: Vec<Vec<skate_data::ice_camera::OverlayPoint>>,
    /// The gameplay camera's field of view before the scene.
    fov: Option<f32>,
    /// Its near clip distance before the scene.
    near: Option<f32>,
    /// The scene's other marquee actors, each on its own rig (despawned at the end).
    extras: Vec<Extra>,
    /// The start allowed skipping (retail +0x4D, arg5 of the basic NIS start 8285E968: 1 from the presentation
    /// event and Lua EnterBasicNIS, research b1028).
    skippable: bool,
    /// The camera eye and look this frame (NIS_TRACE: how far the shot points off the actor).
    aim: Option<(Vec3, Vec3)>,
    /// The scene frame: the record's origin, or a located playback definition's place (`NisHost::placement`).
    frame: Mat4,
    /// The located place (SPACE 3 camera keys sit in it).
    located: Option<(Vec3, Vec3)>,
}

/// A further actor: its look under `root` (at the map origin), posed with its own clip in the scene frame.
struct Extra {
    character: String,
    clip: Arc<SceneClip>,
    face: Option<ClipFace>,
    root: Entity,
    scene: Entity,
    bindings: Option<AnimationStatus>,
    /// A `livingworld` actor (a ped look): posed in its GLB's joint frames with this bone basis once bound.
    ped: Option<Mat4>,
    /// Where its hips were last posed (the `SKATE_NIS_LOOK_AT` test aid).
    hips: Option<Vec3>,
}

/// Record kinds whose skip also waits for a minimum clip time (82820068: 0x0C, 0x0F, 0x12; research b1028).
const TIMED_SKIP_KINDS: [u32; 3] = [0x0C, 0x0F, 0x12];
/// That minimum (float 82060C50 = 2.0, research b1029; read as seconds of clip time).
const SKIP_MIN_SECONDS: f32 = 2.0;

/// Whether a skip request ends the running scene: skippable at its start, and past the minimum time for the timed
/// kinds. NOT RETAIL YET: the scene table's own "can skip" answer (vt+0x14) is not read.
fn may_skip(skippable: bool, kind: u32, time: f32) -> bool {
    skippable && (!TIMED_SKIP_KINDS.contains(&(kind >> 24)) || time >= SKIP_MIN_SECONDS)
}

const PAD_A: u16 = 0x1000;

/// The scene frame in the map (scene record floats 0..6): the clip and the camera keys are authored in it.
fn scene_frame(scene: &Scene) -> Mat4 {
    let (at, facing) = scene.origin();
    frame_at(Vec3::from_array(at), Vec3::from_array(facing))
}

/// A located playback definition's frame (guess_NIS_SnapVecBody 825316E8, research b1078 §7): a look-at frame, scene
/// -Z along the normalized facing (pitch kept), X level with world up (guess_NISMan_UpdateLoad 8281EF88 passes the
/// request's position and direction as they are and up (0, 1, 0) for a located definition).
fn located_frame(at: Vec3, facing: Vec3) -> Mat4 {
    if facing.length_squared() <= 1e-6 || facing.normalize().cross(Vec3::Y).length_squared() <= 1e-6 {
        return frame_at(at, facing);
    }
    Transform::from_translation(at).looking_to(facing, Vec3::Y).to_matrix()
}

/// A frame at `at` turned from (0, 0, -1) to `facing` (no turn for a zero facing).
fn frame_at(at: Vec3, facing: Vec3) -> Mat4 {
    let turn = if facing.length_squared() > 1e-6 { Quat::from_rotation_arc(Vec3::NEG_Z, facing.normalize()) } else { Quat::IDENTITY };
    Mat4::from_rotation_translation(turn, at)
}

/// The scene's camera takes and cuts from `ice_000.bin` (none: the gameplay camera stays).
type Takes = (Vec<skate_core::camera_track::CameraTrack>, Option<(Vec<skate_data::ice_camera::Shot>, f32)>, Vec<Option<skate_data::ice_camera::TakeFocusKeys>>,
    Vec<Option<skate_data::ice_camera::TakeFisheye>>, Vec<Vec<skate_data::ice_camera::PostEvent>>,
    Vec<Vec<skate_data::ice_camera::OverlayPoint>>, Vec<skate_data::ice_camera::TakeBloom>, crate::nis_camera::Channels,
    crate::nis_looks::Looks, crate::nis_take_speech::Speech, Vec<Vec<skate_data::ice_camera::FreezePoint>>);

fn cameras(root: &std::path::Path, scene: &Scene) -> Takes {
    let Ok(ice) = std::fs::read(root.join("ice_000.bin")) else { return Default::default() };
    let tracks = skate_data::ice_camera::scene_tracks(&ice, scene.hash)
        .inspect_err(|e| warn!("NIS {} camera: {e}", scene.name)).unwrap_or_default();
    let edit = skate_data::ice_camera::scene_edit(&ice, scene.hash).ok().flatten();
    let focus = skate_data::ice_camera::take_focus(&ice, scene.hash).unwrap_or_default();
    let fisheye = skate_data::ice_camera::take_fisheye(&ice, scene.hash).unwrap_or_default();
    let posts = skate_data::ice_camera::post_events(&ice, scene.hash).unwrap_or_default();
    let overlays = skate_data::ice_camera::overlay_points(&ice, scene.hash).unwrap_or_default();
    let bloom = skate_data::ice_camera::take_bloom(&ice, scene.hash).unwrap_or_default();
    (tracks, edit, focus, fisheye, posts, overlays, bloom, crate::nis_camera::Channels::read(&ice, scene.hash),
        crate::nis_looks::Looks::read(&ice, scene.hash), crate::nis_take_speech::Speech::read(&ice, scene.hash),
        skate_data::ice_camera::freeze_points(&ice, scene.hash).unwrap_or_default())
}

pub(crate) struct NisPlayerPlugin;
/// The cutscene player's frame, for what follows it (nis_overlays.rs).
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct NisDrive;

impl Plugin for NisPlayerPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(crate::nis_looks::plugin).init_resource::<crate::nis_take_speech::NisSpeechTuning>()
            .init_resource::<crate::nis_camera::NisCameraTuning>().init_resource::<crate::nis_camera::NisFlashTuning>()
            .init_resource::<crate::nis_camera::NisFlash>().init_resource::<SceneEndDialog>()
            .add_systems(Update, (skip_input, crate::nis_camera::run_flash, drive).chain().in_set(NisDrive).after(crate::app::FrameSet::Animation).after(crate::camera::present)
            .before(crate::app::FrameSet::Verification));
    }
}

/// A (AptNext, key 2) on FE screen 1's key handler 825EFF98 asks for the skip while a scene plays (research b1029);
/// Enter on the keyboard.
fn skip_input(keys: Res<ButtonInput<KeyCode>>, pads: Option<Res<crate::input::ControllerInput>>, presenter: Option<Res<Presenter>>,
              mut previous: Local<u16>) {
    let buttons = pads.map_or(0, |c| c.raw_input().buttons);
    let pressed = buttons & PAD_A != 0 && *previous & PAD_A == 0;
    *previous = buttons;
    if playing() && (pressed || keys.just_pressed(KeyCode::Enter)) {
        if let Some(Ok(mut h)) = presenter.as_ref().map(|p| p.nis.lock()) {
            h.skip = true;
        }
    }
}

fn scene_root(world: &World) -> PathBuf {
    world.resource::<crate::config::Config>().asset_root.join("private/hud/scene")
}

fn load_scenes(root: &std::path::Path) -> Option<Arc<HashMap<String, Scene>>> {
    let bytes = std::fs::read(root.join("scene_000.bin")).inspect_err(|e| warn!("NIS no scene table: {e}")).ok()?;
    let scenes = skate_data::scene_table::parse(&bytes).inspect_err(|e| warn!("NIS scene table: {e}")).ok()?;
    info!("NIS scene table: {} scenes", scenes.len());
    Some(Arc::new(scenes.into_iter().map(|s| (s.name.clone(), s)).collect()))
}

/// The scene's first actor with a clip on disk: its clip (`scene/anim/<file>` -> `anim/<file>`).
fn actor_clip(root: &std::path::Path, scene: &Scene) -> Option<(usize, Arc<SceneClip>, Option<ClipFace>)> {
    scene.actors.iter().enumerate().find_map(|(i, a)| {
        let file = a.clip.rsplit('/').next()?;
        let path = root.join("anim").join(file);
        load_scene_clip(&path)
            .inspect_err(|e| warn!("NIS {} actor {}: clip {}: {e}", scene.name, a.character, path.display()))
            .ok().map(|(clip, face)| (i, Arc::new(clip), face))
    })
}

fn report_finished(world: &World) {
    if let Ok(mut h) = world.resource::<Presenter>().nis.lock() {
        h.finished = true;
    }
}

fn drive(world: &mut World, mut player: Local<Player>) {
    let Some(rig) = world.query_filtered::<Entity, With<PlayerRoot>>().iter(world).next() else { return };
    let (request, placement, cast, slot_looks, stop, skip) = match world.get_resource::<Presenter>().and_then(|p| p.nis.lock().ok()
        .map(|mut h| (h.request.take(), h.placement.take(), std::mem::take(&mut h.cast), std::mem::take(&mut h.slot_looks),
            std::mem::take(&mut h.stop), std::mem::take(&mut h.skip)))) {
        Some(v) => v,
        None => return,
    };
    if stop && player.running.is_some() {
        end(world, &mut player, "stopped");
    }
    if skip {
        match player.running.as_ref().map(|r| may_skip(r.skippable, r.scene.kind, r.time)) {
            Some(true) => end(world, &mut player, "skipped"),
            Some(false) => info!("NIS skip refused"),
            None => {}
        }
    }
    if let Some(name) = request {
        if player.running.is_some() {
            end(world, &mut player, "replaced");
        }
        let root = scene_root(world);
        let scenes = player.scenes.get_or_insert_with(|| load_scenes(&root)).clone();
        let scene = scenes.as_ref().and_then(|s| s.get(&name)).cloned();
        let takes = scene.as_ref().map(|s| cameras(&root, s));
        match scene.as_ref().zip(takes).map(|(s, takes)| (s, takes, actor_clip(&root, s))) {
            Some((scene, takes, led)) if led.is_some() || !takes.0.is_empty() => {
                let (actor, clip, face) = led.map_or((usize::MAX, None, None), |(actor, clip, face)| (actor, Some(clip), face));
                // A `dynamic` actor with a submitted slot wears that competitor's own look (NISMan_FindDynamicPlayerEntry
                // 82823F88: actor i takes cast[i], research b1082); slot 0 is the player (offline, inferred).
                let character = match (scene.actors.get(actor), cast.get(actor)) {
                    (None, _) => "current_player".to_string(),
                    (Some(a), Some(0)) if a.kind == "dynamic" => "current_player".to_string(),
                    (Some(a), _) => a.character.clone(),
                };
                let at = clip.as_ref().and_then(|clip| {
                    let hips = clip.bone_names.iter().position(|n| n == "HIPS").unwrap_or(0);
                    crate::trick_guide_scene::pose(clip, 0.0).map(|g| crate::animation::native_matrix(g[hips]).w_axis.truncate())
                });
                info!("NIS play {name}: {:.2} s, actor {character} ({}), clip {:?} (frames, fps), hips at {at:?}, player at {:?}",
                    scene.length(), scene.actors.get(actor).map_or("camera only", |a| a.kind.as_str()), clip.as_ref().map(|c| (c.frames.len(), c.fps)),
                    world.get::<GlobalTransform>(rig).map(|t| t.translation()));
                let (tracks, edit, focus, fisheye, posts, overlays, bloom, channels, looks, speech, freezes) = takes;
                let (edit, end) = edit.unwrap_or_else(|| (Vec::new(), scene.length()));
                let first = tracks.first().and_then(|t| t.sample(0.0)).map(|s| ([s.eye[1], s.eye[2], s.eye[0]], [s.look[1], s.look[2], s.look[0]]));
                info!("NIS {name} camera: {} takes, edit {edit:?} ending at {end:.2} s, first eye / look {first:?}, actor hips in the map {:?}",
                    tracks.len(), at.map(|p| scene_frame(scene).transform_point3(p)));
                let located = placement.map(|(at, facing)| (Vec3::from_array(at), Vec3::from_array(facing)));
                let frame = located.map_or_else(|| scene_frame(scene), |(at, facing)| located_frame(at, facing));
                if let Some((at, facing)) = located {
                    info!("NIS {name} located at {at:?} facing {facing:?}");
                }
                let hosted = world.get_resource_mut::<SceneEndDialog>().is_some_and(|mut d| d.begin(&name))
                    && overlays.iter().flatten().any(|p| p.id == END_DIALOG);
                let mut running = Running { scene: scene.clone(), clip, face, time: 0.0, saved: None, swapped: false, bindings: None,
                    skins: 0, tracks, edit, end, source: 0.0, take: 0, focus, fisheye, bloom, channels, looks, speech,
                    subtitles: world.get_resource::<crate::movie_player::MovieSubtitles>().and_then(|s| crate::movie_player::scene_subtitler(s, &scene.name)), step: 0.0, rate: 1.0, posts, posted: Vec::new(), freezes, read_to: None, hold: 0.0,
                    // The end scenes start with arg 4 of EnterNISUsingDefinition false (race_shared outro_nis, contest_shared end_options).
                    end_dialog: hosted.then_some(false), skippable: !hosted, overlays, fov: None, near: None, extras: Vec::new(), aim: None,
                    frame, located };
                running.extras = spawn_extras(world, &root, scene, actor, &cast, &slot_looks);
                // `current_player` keeps the player's own character.
                if character != "current_player" {
                    if let Some(mut models) = world.get_resource_mut::<crate::custom_models::CustomModels>() {
                        running.saved = Some(models.active.clone());
                        if models.request_preview(Some(&character)) {
                            running.swapped = true;
                        } else {
                            warn!("NIS {name}: no character {character}, the player's stands in");
                        }
                    }
                }
                if let Some(mut cards) = world.get_resource_mut::<crate::nis_overlays::NisOverlays>() {
                    cards.begin(running.overlays.iter().flatten().map(|p| p.id).collect());
                }
                player.running = Some(running);
                PLAYING.store(true, std::sync::atomic::Ordering::Relaxed);
                // Basic NIS start (8285E968): pause mode 12, which stops the world step while the scene plays.
                if let Some(mut pause) = world.get_resource_mut::<crate::pause_man::ThePauseMan>() {
                    pause.push(skate_core::pause_man::mode::NIS);
                }
            }
            Some((scene, ..)) => {
                info!("NIS {name}: no actor clip ({} actors) and no camera: done at once", scene.actors.len());
                report_finished(world);
            }
            None => {
                warn!("NIS {name}: not in the scene table: done at once");
                report_finished(world);
            }
        }
    }
    let Some(running) = player.running.as_mut() else { return };
    if world.get_resource::<crate::custom_models::CustomModels>().is_some_and(|m| m.swapping()) {
        return;
    }
    let skins = world.query::<&bevy::mesh::skinning::SkinnedMesh>().iter(world).count();
    if running.bindings.is_none() || running.skins != skins {
        running.bindings = running.clip.as_ref().and_then(|clip| crate::trick_guide_scene::bind(world, rig, clip));
        running.skins = skins;
    }
    // 8282BA80 advances the scene by the rate its take set last frame (828F1B38); a hold counts real time (8281EC58).
    let dt = world.resource::<Time>().delta_secs();
    running.hold = (running.hold - dt).max(0.0);
    running.step = if running.hold > 0.0 { 0.0 } else { dt * running.rate };
    // The captions see the time before this frame's step (8263E6B0).
    let cue = running.subtitles.as_mut().and_then(|s| s.due(running.time * 1000.0));
    running.time += running.step;
    if let Some(cue) = cue {
        info!("NIS_SUBTITLE {:.2} {}", running.time, cue.as_deref().unwrap_or("-"));
        if let Some(mut line) = world.get_resource_mut::<crate::movie_player::MovieSubtitle>() {
            line.set(cue);
        }
    }
    // Test aid (no simulated input): SKATE_NIS_SKIP_AT=<seconds> sends a skip request at that scene time.
    if let Some(at) = std::env::var("SKATE_NIS_SKIP_AT").ok().and_then(|v| v.parse::<f32>().ok()) {
        if running.time >= at && running.time - running.step < at {
            if let Ok(mut h) = world.resource::<Presenter>().nis.lock() {
                h.skip = true;
            }
        }
    }
    let Some(running) = player.running.as_mut() else { return };
    (running.take, running.source) = skate_data::ice_camera::edit_at(&running.edit, running.time).unwrap_or((0, running.time));
    take_points(world, running);
    if running.time >= running.end {
        end(world, &mut player, "ended");
        return;
    }
    let tuning = *world.resource::<crate::nis_camera::NisCameraTuning>();
    let rate = running.channels.rate(running.take, running.source, &tuning);
    if rate != running.rate {
        info!("NIS_RATE t {:.2} take {} x{rate:.2}", running.time, running.take);
        running.rate = rate;
    }
    camera(world, player.running.as_mut().unwrap(), &tuning);
    post_audio(world, player.running.as_mut().unwrap());
    let running = player.running.as_mut().unwrap();
    crate::nis_looks::show(world, &running.looks, running.take, running.source);
    let length = running.tracks.get(running.take).map_or(running.end, |t| t.length).max(f32::EPSILON);
    crate::nis_take_speech::speak(world, &mut running.speech, running.take, running.source / length);
    show_card(world, player.running.as_mut().unwrap());
    pose_extras(world, player.running.as_mut().unwrap());
    let Some(running) = player.running.as_mut() else { return };
    let Some(clip) = running.clip.as_ref() else {
        if trace_tick(running.time, running.step) {
            info!("NIS_TRACE t {:.2} take {} camera {:?}", running.time, running.take, running.aim);
        }
        return;
    };
    let Some(globals) = crate::trick_guide_scene::pose(clip, running.source.min(clip.duration())) else { return };
    // The clip is in the scene frame (record floats 0..6), drawn through the player rig.
    let root = world.get::<GlobalTransform>(rig).copied().unwrap_or_default().to_matrix();
    let place = root.inverse() * running.frame;
    if trace_tick(running.time, running.step) {
        let hips = clip.bone_names.iter().position(|n| n == "HIPS").unwrap_or(0);
        let at = globals.get(hips).map(|g| running.frame.transform_point3(crate::animation::native_matrix(*g).w_axis.truncate()));
        let off = at.zip(running.aim).map(|(at, (eye, look))| (look - eye).angle_between(at - eye).to_degrees());
        info!("NIS_TRACE t {:.2} actor {} hips {at:?} rig at {:?} camera off the actor {off:?} deg", running.time,
            running.scene.actors.first().map_or("", |a| a.character.as_str()), root.w_axis.truncate());
    }
    if let Some(bindings) = &mut running.bindings {
        let matrices: Vec<Mat4> = globals.iter().map(|g| place * crate::animation::native_matrix(*g)).collect();
        for (entity, transform) in bindings.pose_transforms(&matrices) {
            if let Some(mut node) = world.get_mut::<Transform>(entity) {
                *node = transform;
            }
        }
        crate::faces::pose_scene(world, &mut bindings.face, running.face.as_ref(), &globals);
    }
}

/// The scene's other marquee actors (82824610 queues a load of each marquee character): their look as the living
/// world's NPC skaters wear it (`npc_skaters::look_path`); `livingworld` actors as the ped look of that recipe
/// (`peds::glb_path`; the `zprop_` world props are livingworld models on the same skeleton). NOT RETAIL YET: the ped tint.
fn spawn_extras(world: &mut World, root: &std::path::Path, scene: &Scene, first: usize, cast: &[i32], slot_looks: &[Option<String>])
    -> Vec<Extra> {
    let mut extras = Vec::new();
    for (i, a) in scene.actors.iter().enumerate() {
        // A `dynamic` actor's own name (even `current_player`) is not used: its slot decides (b1082).
        if i == first || (a.character == "current_player" && a.kind != "dynamic") {
            continue;
        }
        // A `dynamic` actor plays its submitted slot's competitor in that competitor's look (82823F88 / 8282C788,
        // b1082); no slot, -1 or an empty slot leaves it out.
        let worn = if a.kind == "dynamic" {
            match dynamic_look(cast, slot_looks, i) {
                Some(look) => Some(look),
                None => {
                    info!("NIS {} actor {} (dynamic): no competitor in slot {:?}, left out", scene.name, a.character, cast.get(i));
                    continue;
                }
            }
        } else {
            None
        };
        let Some(ped) = worn.as_ref().map(|_| false).or_else(|| extra_look(a)) else {
            info!("NIS {} actor {} ({}): NOT RETAIL YET, not drawn", scene.name, a.character, a.kind);
            continue;
        };
        let character = worn.unwrap_or_else(|| a.character.clone());
        let Some(file) = a.clip.rsplit('/').next() else { continue };
        let (clip, face) = match load_scene_clip(&root.join("anim").join(file)) {
            Ok((clip, face)) => (Arc::new(clip), face),
            Err(e) => {
                warn!("NIS {} actor {}: clip {file}: {e}", scene.name, a.character);
                continue;
            }
        };
        let path = if ped {
            match world.get_resource::<crate::living_world::peds::PedLooks>() {
                Some(looks) => crate::living_world::peds::glb_path(looks, &character),
                None => crate::living_world::peds::glb_path(&Default::default(), &character),
            }
        } else {
            match (world.get_resource::<crate::living_world::npc_skaters::NpcSkaterLooks>(), world.get_resource::<crate::custom_models::CustomModels>()) {
                (Some(looks), Some(models)) => crate::living_world::npc_skaters::look_path(looks, models, &character),
                _ => "private/skater.glb".to_owned(),
            }
        };
        let handle = world.resource::<AssetServer>().load(bevy::gltf::GltfAssetLabel::Scene(0).from_asset(path.clone()));
        let actor_root = world.spawn((Transform::default(), Visibility::Visible, Name::new(format!("NIS actor {character}")))).id();
        let look = world.spawn((SceneRoot(handle), Transform::default(), Visibility::Hidden, ChildOf(actor_root))).id();
        info!("NIS {} actor {} ({}): look {character} {path}", scene.name, a.character, a.kind);
        extras.push(Extra { character, clip, face, root: actor_root, scene: look, bindings: None, ped: ped.then_some(Mat4::IDENTITY), hips: None });
    }
    extras
}

/// The look of the competitor in a `dynamic` actor's slot: actor `i` takes `cast[i]`; a negative slot, a slot past the
/// cast, the player's slot 0 (its look is on the player's rig) or an empty slot has none.
fn dynamic_look(cast: &[i32], slot_looks: &[Option<String>], i: usize) -> Option<String> {
    let slot = usize::try_from(*cast.get(i)?).ok().filter(|s| *s > 0)?;
    slot_looks.get(slot).cloned().flatten()
}

/// How a further actor is drawn: `Some(false)` a skater look, `Some(true)` a ped look, `None` not drawn.
fn extra_look(a: &skate_data::scene_table::SceneActor) -> Option<bool> {
    match a.kind.as_str() {
        "marquee" => Some(false),
        "livingworld" => Some(true),
        _ => None,
    }
}

/// Binds each further actor once its look is loaded, then poses it with its clip in the scene frame.
fn pose_extras(world: &mut World, running: &mut Running) {
    let frame = running.frame;
    for extra in &mut running.extras {
        if extra.bindings.is_none() {
            let ready = world.get::<bevy::scene::SceneInstance>(extra.scene)
                .is_some_and(|i| world.resource::<SceneSpawner>().instance_is_ready(**i));
            if !ready {
                continue;
            }
            extra.bindings = crate::trick_guide_scene::bind(world, extra.scene, &extra.clip);
            if extra.bindings.is_some() {
                world.entity_mut(extra.scene).insert(Visibility::Inherited);
                // Its skinned meshes keep the bind pose's bounds at the map origin: no frustum culling, as the living
                // world's NPC looks (`npc_skaters::present_looks`).
                let meshes: Vec<Entity> = world.query_filtered::<Entity, With<bevy::mesh::skinning::SkinnedMesh>>().iter(world)
                    .filter(|&m| {
                        let mut at = m;
                        while let Some(parent) = world.get::<ChildOf>(at).map(|c| c.parent()) {
                            if parent == extra.scene {
                                return true;
                            }
                            at = parent;
                        }
                        false
                    })
                    .collect();
                for mesh in meshes {
                    world.entity_mut(mesh).insert(bevy::camera::visibility::NoFrustumCulling);
                }
                if extra.ped.is_some() {
                    extra.ped = Some(crate::living_world::peds::look_basis(world, extra.scene));
                    // 82784DD0 (research b1065): the record's first palette entries, no rand; the living world's tint
                    // system bakes them like an ambient ped's pair.
                    let (tint_a, tint_b) = world.get_resource::<crate::living_world::peds::PedData>()
                        .map(|d| skate_core::living_world::peds::choice::presentation_tints(&d.catalog, &extra.character))
                        .unwrap_or((skate_core::living_world::peds::choice::PRESENTATION_DEFAULT_TINT, skate_core::living_world::peds::choice::PRESENTATION_DEFAULT_TINT));
                    info!("NIS actor {} tints {tint_a:?} / {tint_b:?}", extra.character);
                    world.entity_mut(extra.root).insert(crate::living_world::peds::NisPedTint {
                        scene: extra.scene, recipe: extra.character.clone(), tint_a, tint_b });
                }
                info!("NIS actor {} bound{}", extra.character, if extra.ped.is_some() { " (ped look)" } else { "" });
            }
        }
        let Some(bindings) = &mut extra.bindings else { continue };
        let Some(globals) = crate::trick_guide_scene::pose(&extra.clip, running.source.min(extra.clip.duration())) else { continue };
        let mut matrices: Vec<Mat4> = globals.iter().map(|g| frame * crate::animation::native_matrix(*g)).collect();
        if let Some(basis) = extra.ped {
            matrices = crate::living_world::peds::ped_joint_globals(&matrices, basis);
        }
        let hips = extra.clip.bone_names.iter().position(|n| n == "HIPS").unwrap_or(0);
        extra.hips = matrices.get(hips).map(|m| m.w_axis.truncate());
        if trace_tick(running.time, running.step) {
            info!("NIS_TRACE t {:.1} actor {} hips {:?}", running.time, extra.character, extra.hips);
        }
        for (entity, transform) in bindings.pose_transforms(&matrices) {
            if let Some(mut node) = world.get_mut::<Transform>(entity) {
                *node = transform;
            }
        }
        crate::faces::pose_scene(world, &mut bindings.face, extra.face.as_ref(), &globals);
    }
}

/// Every 2 s of scene time, or SKATE_NIS_TRACE_STEP seconds (NIS_TRACE lines: where the camera and each actor are).
fn trace_tick(time: f32, dt: f32) -> bool {
    let step = std::env::var("SKATE_NIS_TRACE_STEP").ok().and_then(|s| s.parse::<f32>().ok()).filter(|s| *s > 0.0).unwrap_or(2.0);
    (time / step).floor() != ((time - dt) / step).floor()
}

/// The take's FREEZE_CMD points (8267ECC0, 8267F168): holds, photo flashes, and the jump back that keeps an end scene
/// going behind the end dialog.
fn take_points(world: &mut World, running: &mut Running) {
    let take = running.take;
    let length = running.tracks.get(take).map_or(running.end, |t| t.length).max(f32::EPSILON);
    let from = running.read_to.map_or(-1.0, |_| running.source - running.step);
    running.read_to = Some(running.source);
    let Some(points) = running.freezes.get(take) else { return };
    let look = world.get_resource::<crate::nis_camera::NisFlashTuning>()
        .and_then(|t| crate::nis_camera::passed(points, length, from, running.source).filter_map(|p| t.of(p.command)).last());
    if let Some(look) = look {
        let now = world.get_resource::<crate::nis_looks::NisLook>().map(|l| l.colour).unwrap_or_default();
        if let Some(mut flash) = world.get_resource_mut::<crate::nis_camera::NisFlash>() {
            flash.fire(&look, &now);
        }
        info!("NIS_FLASH t {:.2} take {take}", running.time);
    }
    let (hold, to) = point_events(points, length, from, running.source);
    if hold > 0.0 {
        info!("NIS_HOLD t {:.2} take {take} for {hold:.2} s", running.time);
        running.hold = hold;
    }
    if let Some(to) = to.filter(|_| running.end_dialog.is_some()) {
        info!("NIS {} back from {:.2} to {to:.2} s", running.scene.name, running.time);
        running.time = to;
        (running.take, running.source) = skate_data::ice_camera::edit_at(&running.edit, to).unwrap_or((0, to));
        // The points past the new time come round again (8267E688).
        let (take, source, posts) = (running.take, running.source, &running.posts);
        running.posted.retain(|&(t, i)| t != take || posts.get(t).and_then(|p| p.get(i)).is_some_and(|p| p.at * length <= source));
        running.speech.rewind(take, source / length);
    }
}

/// The take's AUDIO_POST_CMD points (8267E688, research b1177): command 2 plays SFXPost (99) line AUDIO_POST_ID, a
/// stinger or a story post, on the speech stream once the take reaches the point.
fn post_audio(world: &mut World, running: &mut Running) {
    let take = running.take;
    let length = running.tracks.get(take).map_or(running.end, |t| t.length);
    let due: Vec<(usize, u32)> = running.posts.get(take).into_iter().flatten().enumerate()
        .filter(|(i, p)| p.command == 2 && p.at * length <= running.source && !running.posted.contains(&(take, *i)))
        .map(|(i, p)| (i, p.id)).collect();
    for (i, id) in due {
        running.posted.push((take, i));
        let played = running.speech.play(world, (99, id));
        info!("NIS {} post {id} (take {take}) played {played}", running.scene.name);
    }
}

/// The card at the take's time (82675B68, research b1224).
fn show_card(world: &mut World, running: &mut Running) {
    let length = running.tracks.get(running.take).map_or(running.end, |t| t.length);
    let card = running.overlays.get(running.take).map_or(0, |p| skate_data::ice_camera::overlay_at(p, running.source / length.max(f32::EPSILON)));
    if card == END_DIALOG && running.end_dialog == Some(false) {
        info!("NIS {} end dialog at {:.2} s", running.scene.name, running.time);
        running.end_dialog = Some(true);
        if let Some(mut dialog) = world.get_resource_mut::<SceneEndDialog>() {
            dialog.due = true;
        }
    }
    if let Some(mut cards) = world.get_resource_mut::<crate::nis_overlays::NisOverlays>() {
        cards.show(card);
    }
}

fn gameplay_camera(world: &mut World) -> Option<Entity> {
    world.query_filtered::<Entity, With<crate::camera::GameplayCamera>>().iter(world).next()
}

/// The take's bloom channels at take time `t`: keyed where its overrides are on (82678780, 8267C9A0), else the base
/// block's.
fn scene_bloom(take: Option<&skate_data::ice_camera::TakeBloom>, t: f32) -> crate::retail_bloom::SceneBloom {
    let mut scene = crate::retail_bloom::SceneBloom::default();
    if let Some((threshold, intensity)) = take.and_then(|b| b.bloom_at(t)) {
        (scene.threshold, scene.intensity) = (threshold, intensity);
    }
    if let Some(amount) = take.and_then(|b| b.radial_at(t)) {
        scene.radial_blur = amount;
    }
    scene
}

/// The take the cut list shows at the scene time, sampled on scene time. SPACE 1 (every key of the lesson scenes) is
/// a point fixed in the scene's frame (828F36B0 has no case for it); NOT RETAIL YET: that frame is taken as the map's.
fn camera(world: &mut World, running: &mut Running, tuning: &crate::nis_camera::NisCameraTuning) {
    let take = running.take;
    // 82676778 measures from the take's own keys, before the camera's shake.
    let looking = running.tracks.get(take).and_then(|t| skate_data::ice_camera::look_distance(t, running.source));
    let focus = running.focus.get(take).and_then(|f| f.as_ref()?.at(running.source)).map(|f| looking.map_or(f, |d| f.looking(d)));
    if let Some(mut f) = world.get_resource_mut::<crate::nis_dof::NisTakeFocus>() {
        if f.0 != focus {
            f.0 = focus;
        }
    }
    let lens = running.fisheye.get(take).and_then(|f| f.as_ref()).and_then(|f| f.strength(running.source));
    if let Some(mut l) = world.get_resource_mut::<crate::nis_fisheye::NisTakeLens>() {
        if l.0 != lens {
            l.0 = lens;
        }
    }
    let bloom = scene_bloom(running.bloom.get(take), running.source);
    if let Some(mut b) = world.get_resource_mut::<crate::retail_bloom::NisBloom>() {
        let rest = crate::retail_bloom::SceneBloom::default();
        if (b.0.unwrap_or(rest) == rest) != (bloom == rest) {
            info!("NIS_BLOOM t {:.2} take {take} {bloom:?}", running.time);
        }
        b.set_if_neq(crate::retail_bloom::NisBloom(Some(bloom)));
    }
    running.channels.picture(take, running.source).show(world);
    let Some(mut sample) = running.tracks.get(take).and_then(|t| t.sample(running.source)) else { return };
    // Retail shakes by the take's own lens, before the handler 82676D48 puts the second one on.
    let shake = world.get_resource::<crate::replay::Replay>()
        .and_then(|r| running.channels.shake(take, running.source, sample.fov_radians(), &r.shake_clips, tuning));
    if let Some(mm) = running.channels.lens_mm(take, running.source) {
        sample.lens_mm = mm;
    }
    let point = |[x, y, z]: [f32; 3]| Vec3::new(y, z, x);
    // The keys are map space (an offset by the scene frame put 04_ProChallenge_ChrisCole's camera ~30 m up); SPACE 3
    // keys sit in a located definition's place (828F36B0, as the highlight reel's ReelShot).
    let placed = |p: [f32; 3], space: skate_core::camera_track::CameraSpace| match (space.mode, running.located) {
        (3, Some(_)) => running.frame.transform_point3(point(p)),
        _ => point(p),
    };
    let (mut eye, mut look) = (placed(sample.eye, sample.eye_space), placed(sample.look, sample.look_space));
    // Test aid: SKATE_NIS_LOOK_AT=<actor> frames that actor from 3 m (a shot of each look up close).
    if let Some(at) = std::env::var("SKATE_NIS_LOOK_AT").ok().and_then(|n| running.extras.iter().find(|x| x.character == n)?.hips) {
        let back = (eye - at).with_y(0.0).normalize_or(Vec3::X);
        (eye, look) = (at + back * 3.0 + Vec3::Y * 0.4, at);
    }
    if trace_tick(running.time, running.step) {
        info!("NIS_TRACE t {:.2} camera take {take} eye {eye:?} look {look:?} fov {:.1} deg", running.time, sample.fov_radians().to_degrees());
    }
    running.aim = Some((eye, look));
    let Some(camera) = gameplay_camera(world) else { return };
    if let Some(mut transform) = world.get_mut::<Transform>(camera) {
        *transform = Transform::from_translation(eye).looking_at(look, Vec3::Y);
        transform.rotate_local_z(-sample.dutch * std::f32::consts::TAU);
        if let Some(shake) = shake {
            *transform = *transform * shake;
        }
    }
    if let Some(mut projection) = world.get_mut::<Projection>(camera) {
        if let Projection::Perspective(p) = &mut *projection {
            running.fov.get_or_insert(p.fov);
            p.fov = skate_core::camera_track::projected_fov(sample.fov_radians());
            let near = running.channels.near(take, running.source).unwrap_or(crate::nis_camera::TAKE_NEAR);
            crate::nis_camera::hold_near(p, Some(near), &mut running.near);
        }
    }
}

fn end(world: &mut World, player: &mut Player, why: &str) {
    let Some(running) = player.running.take() else { return };
    info!("NIS {} {why} at {:.2} s", running.scene.name, running.time);
    PLAYING.store(false, std::sync::atomic::Ordering::Relaxed);
    if let Some(mut cards) = world.get_resource_mut::<crate::nis_overlays::NisOverlays>() {
        cards.leave();
    }
    if let Some(mut line) = world.get_resource_mut::<crate::movie_player::MovieSubtitle>() {
        line.set(None);
    }
    if let Some(mut f) = world.get_resource_mut::<crate::nis_dof::NisTakeFocus>() {
        f.0 = None;
    }
    if let Some(mut l) = world.get_resource_mut::<crate::nis_fisheye::NisTakeLens>() {
        l.0 = None;
    }
    if let Some(mut b) = world.get_resource_mut::<crate::retail_bloom::NisBloom>() {
        b.0 = None;
    }
    crate::nis_camera::NisPicture::default().show(world);
    crate::nis_looks::clear(world);
    if let Some(mut flash) = world.get_resource_mut::<crate::nis_camera::NisFlash>() {
        flash.set_if_neq(Default::default());
    }
    if let Some(mut dialog) = world.get_resource_mut::<SceneEndDialog>() {
        dialog.due = false;
    }
    // A scene that follows at once leaves the line playing (8282B348 asks for a waiting scene first).
    if why != "replaced" {
        crate::nis_take_speech::end(world, &running.speech);
    }
    for extra in &running.extras {
        if let Ok(e) = world.get_entity_mut(extra.root) {
            e.despawn();
        }
    }
    // NIS complete (8285F720) pops mode 12.
    if let Some(mut pause) = world.get_resource_mut::<crate::pause_man::ThePauseMan>() {
        pause.pop(skate_core::pause_man::mode::NIS);
    }
    if let (Some(fov), Some(camera)) = (running.fov, gameplay_camera(world)) {
        if let Some(mut projection) = world.get_mut::<Projection>(camera) {
            if let Projection::Perspective(p) = &mut *projection {
                p.fov = fov;
                p.near = running.near.unwrap_or(p.near);
            }
        }
    }
    if let Some(mut gameplay) = world.get_resource_mut::<AnimationStatus>() {
        gameplay.face.rebind();
    }
    if running.swapped {
        let saved = running.saved.flatten();
        if let Some(mut models) = world.get_resource_mut::<crate::custom_models::CustomModels>() {
            if models.previewing() {
                models.request_preview(saved.as_deref());
            }
        }
    }
    report_finished(world);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SKATE3_ASSET_ROOT=<install>\assets: the stinger scenes post their stinger at the take's start (research b1177).
    #[test]
    #[ignore]
    fn the_installed_stinger_scenes_post_their_stingers() {
        let root = PathBuf::from(std::env::var("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT")).join("private/hud/scene");
        let scenes = load_scenes(&root).expect("scene table");
        for (name, id) in [("dom_intro", 9105), ("Goofy_vs_Regular", 9127), ("Online_Celeb_01", 9101)] {
            let posts = cameras(&root, &scenes[name]).4;
            let plays: Vec<u32> = posts.iter().flatten().filter(|p| p.command == 2).map(|p| p.id).collect();
            assert!(plays.contains(&id), "{name}: {posts:?}");
        }
    }

    /// SKATE3_ASSET_ROOT=<install>\assets: every contest round's flyover has camera takes (doc 42 "Contest round start").
    #[test]
    #[ignore]
    fn the_installed_round_flyovers_have_a_camera() {
        let root = PathBuf::from(std::env::var("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT")).join("private/hud/scene");
        let scenes = load_scenes(&root).expect("scene table");
        let round = |n: &str| ["_r1", "_r2", "_r3"].iter().any(|e| n.ends_with(e)) || n.starts_with("contest_") || n.contains("Flythrough");
        let mut names: Vec<_> = scenes.keys().filter(|n| round(n)).cloned().collect();
        names.sort();
        let mut without = Vec::new();
        for name in &names {
            let scene = &scenes[name];
            let takes = cameras(&root, scene);
            println!("FLYOVER {name}: kind {:?} length {:.2} actors {:?} clip {} takes {} edit {:?}", scene.kind, scene.length(),
                scene.actors.iter().map(|a| (&a.character, &a.kind, &a.clip)).collect::<Vec<_>>(), actor_clip(&root, scene).is_some(), takes.0.len(), takes.1);
            if takes.0.is_empty() {
                without.push(name.clone());
            }
        }
        assert!(names.len() > 50, "{names:?}");
        assert!(without.is_empty(), "no camera: {without:?}");
    }

    /// SKATE3_ASSET_ROOT=<install>\assets: every scene a challenge asks for is in the table and has an actor or a camera.
    #[test]
    #[ignore]
    fn the_installed_challenges_scenes_all_play() {
        fn names(v: &serde_json::Value, out: &mut std::collections::BTreeSet<String>) {
            if v["type"] == "NIS" {
                out.extend(v["args"][0].as_str().map(str::to_owned));
            }
            match v {
                serde_json::Value::Array(a) => a.iter().for_each(|v| names(v, out)),
                serde_json::Value::Object(o) => o.values().for_each(|v| names(v, out)),
                _ => {}
            }
        }
        let assets = PathBuf::from(std::env::var("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT"));
        let root = assets.join("private/hud/scene");
        let scenes = load_scenes(&root).expect("scene table");
        let challenges = serde_json::from_slice(&std::fs::read(assets.join("private/challenges.json")).unwrap()).unwrap();
        let mut wanted = Default::default();
        names(&challenges, &mut wanted);
        let (mut camera_only, mut missing, mut silent) = (Vec::new(), Vec::new(), Vec::new());
        for name in &wanted {
            let Some(scene) = scenes.get(name) else {
                missing.push((name, scenes.keys().find(|k| k.eq_ignore_ascii_case(name))));
                continue;
            };
            match (actor_clip(&root, scene).is_some(), cameras(&root, scene).0.is_empty()) {
                (false, true) => silent.push(name),
                (false, false) => camera_only.push(name),
                _ => {}
            }
        }
        println!("SCENES wanted {} camera only {} {camera_only:?}", wanted.len(), camera_only.len());
        println!("SCENES missing {missing:?}");
        println!("SCENES neither {silent:?}");
        assert!(silent.is_empty(), "{silent:?}");
    }

    /// SKATE3_ASSET_ROOT=<install>\assets: the team intro shows both team cards (research b1224). Prints every scene's.
    #[test]
    #[ignore]
    fn the_installed_scenes_show_their_overlays() {
        let root = PathBuf::from(std::env::var("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT")).join("private/hud/scene");
        let scenes = load_scenes(&root).expect("scene table");
        let ice = std::fs::read(root.join("ice_000.bin")).unwrap();
        let mut shown = std::collections::BTreeMap::new();
        for (name, scene) in scenes.iter() {
            for (take, points) in skate_data::ice_camera::overlay_points(&ice, scene.hash).unwrap_or_default().iter().enumerate() {
                let list: Vec<(f32, u32)> = points.iter().map(|p| (p.at, p.id)).collect();
                if list.iter().any(|&(_, id)| id != 0) {
                    println!("OVERLAY {name} take {take}: {list:?}");
                    shown.entry(name.to_string()).or_insert_with(Vec::new).extend(list.iter().map(|&(_, id)| id));
                }
            }
        }
        // Which scenes key the bloom override (82678780).
        for (name, scene) in scenes.iter() {
            let read = |element| skate_data::ice_camera::raw_element(&ice, scene.hash, element).unwrap_or_default();
            for over in ["BLOOM_OVERRIDE", "RADIALBLUR_OVERRIDE"] {
                if read(over).iter().any(|(_, _, v)| v.iter().any(|&v| v != 0)) {
                    println!("{over} {name}: threshold {:?} intensity {:?} radial {:?}", read("BLOOM_THRESHOLD"), read("BLOOM_INTENSITY"), read("RADIALBLUR"));
                }
            }
        }
        let intro = &shown["dom_intro"];
        assert!(intro.contains(&20) && intro.contains(&21), "{intro:?}");
    }

    fn point(at: f32, command: u32, frames: u32) -> skate_data::ice_camera::FreezePoint {
        skate_data::ice_camera::FreezePoint { at, command, frames }
    }

    #[test]
    fn an_end_scene_goes_back_every_time_it_reaches_its_point() {
        // Sk3_Win_Med_3_Stoked: 29.19 s, the point at 27 s goes to 372 / 30.
        let (points, length) = ([point(27.0 / 29.19, 7, 372)], 29.19);
        assert_eq!(point_events(&points, length, -1.0, 0.0), (0.0, None));
        for _ in 0..2 {
            assert_eq!(point_events(&points, length, 12.4, 26.9), (0.0, None));
            assert_eq!(point_events(&points, length, 26.9, 27.1), (0.0, Some(12.4)));
        }
        assert_eq!(point_events(&points, length, 26.9, 40.0).1, Some(12.4), "a long frame does not run past it");
    }

    #[test]
    fn a_hold_starts_once() {
        let points = [point(0.322, 3, 30), point(0.607, 3, 30), point(0.8, 2, 0)];
        assert_eq!(point_events(&points, 10.0, 3.2, 3.23), (1.0, None));
        assert_eq!(point_events(&points, 10.0, 3.23, 3.23), (0.0, None));
        assert_eq!(point_events(&points, 10.0, 7.9, 8.1), (0.0, None), "2 has no time");
    }

    #[test]
    fn only_the_hosted_scene_gets_the_end_dialog() {
        let mut dialog = SceneEndDialog::default();
        assert!(!dialog.begin("Win_med_4"));
        dialog.host("Win_med_4");
        assert!(!dialog.begin("dom_intro"));
        assert!(!dialog.begin("Win_med_4"), "asked for once, for the next scene");
        dialog.host("Win_med_4");
        assert!(dialog.begin("Win_med_4") && !dialog.take_due());
        dialog.due = true;
        assert!(dialog.take_due() && !dialog.take_due());
    }

    /// SKATE3_ASSET_ROOT=<install>\assets: the takes that go back are the ones that open the end dialog.
    #[test]
    #[ignore]
    fn the_installed_end_scenes_open_the_end_dialog_and_go_back() {
        let root = PathBuf::from(std::env::var("SKATE3_ASSET_ROOT").expect("SKATE3_ASSET_ROOT")).join("private/hud/scene");
        let ice = std::fs::read(root.join("ice_000.bin")).unwrap();
        let mut count = 0;
        for (name, scene) in load_scenes(&root).expect("scene table").iter().filter(|(n, _)| *n != "ViewScene") {
            let opens = skate_data::ice_camera::overlay_points(&ice, scene.hash).unwrap_or_default().iter().flatten().any(|p| p.id == END_DIALOG);
            let back = skate_data::ice_camera::freeze_points(&ice, scene.hash).unwrap_or_default().iter().flatten().any(|p| p.command == 7);
            assert_eq!(opens, back, "{name}");
            count += usize::from(opens);
        }
        assert_eq!(count, 20);
    }

    #[test]
    fn a_take_without_bloom_keys_shows_the_base_blocks_bloom() {
        let rest = crate::retail_bloom::SceneBloom { threshold: 1.4, intensity: 0.5, radial_blur: 0.0 };
        assert_eq!(scene_bloom(None, 1.0), rest);
        assert_eq!(scene_bloom(Some(&Default::default()), 1.0), rest);
    }

    #[test]
    fn marquee_actors_get_skater_looks_and_livingworld_peds_ped_looks() {
        let actor = |character: &str, kind: &str| skate_data::scene_table::SceneActor { character: character.into(), kind: kind.into(), clip: String::new() };
        assert_eq!(extra_look(&actor("chris_cole", "marquee")), Some(false));
        assert_eq!(extra_look(&actor("male_adult_2", "livingworld")), Some(true));
        assert_eq!(extra_look(&actor("zprop_ghettoBlaster", "livingworld")), Some(true), "a world prop: a livingworld model on the ped skeleton");
        assert_eq!(extra_look(&actor("x", "other")), None);
        // The ped look follows the recipe key (a mod's override first).
        assert_eq!(crate::living_world::peds::glb_path(&Default::default(), "female_adult_1"), "private/living_world/models/female_adult_1.glb");
    }

    #[test]
    fn a_scene_plays_in_its_frame() {
        let scene = |floats| Scene { name: "s".into(), hash: 0, kind: 0, floats, actors: Vec::new() };
        let lesson = scene_frame(&scene([0.0, 0.0, 0.0, 0.0, 0.0, -1.0, 22.3]));
        assert!(lesson.abs_diff_eq(Mat4::IDENTITY, 1e-6), "the lesson demos are in map space");
        let pro = scene_frame(&scene([-169.5, 30.5, 271.7, 0.0, 0.0, -1.0, 14.7]));
        assert!(pro.transform_point3(Vec3::new(-8.7, 0.9, -1.6)).abs_diff_eq(Vec3::new(-178.2, 31.4, 270.1), 1e-3));
        let turned = scene_frame(&scene([0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0]));
        assert!(turned.transform_vector3(Vec3::NEG_Z).abs_diff_eq(Vec3::X, 1e-6), "the facing turns the scene");
    }

    #[test]
    fn a_located_definition_places_the_scene_frame() {
        let placed = located_frame(Vec3::new(-106.6, -2.1, -38.15), Vec3::X);
        assert!(placed.transform_point3(Vec3::ZERO).abs_diff_eq(Vec3::new(-106.6, -2.1, -38.15), 1e-4));
        assert!(placed.transform_vector3(Vec3::NEG_Z).abs_diff_eq(Vec3::X, 1e-6));
        assert!(frame_at(Vec3::ONE, Vec3::ZERO).transform_vector3(Vec3::NEG_Z).abs_diff_eq(Vec3::NEG_Z, 1e-6), "no facing: no turn");
        // street_indu_03's short, pitched facing: normalized, -Z along it, X stays level.
        let pitched = located_frame(Vec3::ZERO, Vec3::new(-0.346, -0.097, -0.058));
        let dir = Vec3::new(-0.346, -0.097, -0.058).normalize();
        assert!(pitched.transform_vector3(Vec3::NEG_Z).abs_diff_eq(dir, 1e-5));
        assert!(pitched.transform_vector3(Vec3::X).y.abs() < 1e-6, "no roll");
    }

    #[test]
    fn a_dynamic_actor_wears_its_slots_competitor() {
        let looks = vec![None, Some("rob_dyrdek".to_string()), None];
        let cast = [0, 1, -1, 2];
        assert_eq!(dynamic_look(&cast, &looks, 0), None, "slot 0: the player's rig");
        assert_eq!(dynamic_look(&cast, &looks, 1).as_deref(), Some("rob_dyrdek"));
        assert_eq!(dynamic_look(&cast, &looks, 2), None, "-1 leaves the actor out");
        assert_eq!(dynamic_look(&cast, &looks, 3), None, "an empty slot");
        assert_eq!(dynamic_look(&cast, &looks, 4), None, "past the cast");
    }

    #[test]
    fn skippable_starts_skip_except_the_timed_kinds() {
        assert!(may_skip(true, 0x1300_0000, 0.0));
        assert!(!may_skip(false, 0x1300_0000, 5.0));
        for kind in TIMED_SKIP_KINDS {
            assert!(!may_skip(true, kind << 24, 1.9));
            assert!(may_skip(true, kind << 24, 2.0));
        }
    }
}
