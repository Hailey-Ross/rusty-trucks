//! The highlighted catalog object in the middle of the Object Dropper's menu, over the darkened world.
//! docs/hails-additions/31-retail-menus.md#object-dropper-backdrop-and-preview
use crate::object_dropper::{Catalog, EditorState, Session, Tuning};
use bevy::camera::{primitives::Aabb, visibility::RenderLayers, RenderTarget};
use bevy::prelude::*;
use bevy::render::view::Hdr;

const LAYER: usize = 24;

#[derive(Resource, Default)]
pub(crate) struct Preview {
    shown: Option<Shown>,
    screen: Option<Screen>,
    /// Radians; the next object goes on where the last one was.
    angle: f32,
}

struct Shown {
    name: String,
    root: Entity,
    /// Middle and size of the model's box, once its meshes are there.
    bounds: Option<(Vec3, Vec3)>,
}

/// The camera, its image and the node that puts it between the world and the menus.
struct Screen {
    camera: Entity,
    node: Entity,
    image: Handle<Image>,
    size: UVec2,
}

/// Retail 828877A0: the object's middle stands on the view axis at its box's diagonal over tan(`angle`).
fn distance(size: Vec3, angle: f32) -> f32 {
    size.length() / angle.tan()
}

/// The root's place so that the box's middle is at `at` with the model turned by `angle`.
fn place(middle: Vec3, at: Vec3, angle: f32) -> Transform {
    let turn = Quat::from_rotation_y(angle);
    Transform::from_translation(at - turn * middle).with_rotation(turn)
}

pub(crate) fn update(world: &mut World) {
    let wanted = wanted(world);
    if wanted.is_none() && world.resource::<Preview>().shown.is_none() && world.resource::<Preview>().screen.is_none() {
        return;
    }
    let mut state = std::mem::take(&mut *world.resource_mut::<Preview>());
    // The map takes its entities along.
    state.shown = state.shown.filter(|s| world.get_entity(s.root).is_ok());
    if state.shown.as_ref().map(|s| &s.name) != wanted.as_ref().map(|w| &w.0) {
        if let Some(old) = state.shown.take() {
            world.despawn(old.root);
        }
        state.shown = wanted.and_then(|(name, terrain)| {
            let root = if terrain { crate::object_dropper::park_edit::spawn_model(world, &name) } else { crate::object_dropper::show_model(world, &name, u32::MAX) }?;
            world.entity_mut(root).remove::<crate::skate_world::PropInstance>().insert((Name::new(format!("previewed {name}")), Visibility::Hidden));
            Some(Shown { name, root, bounds: None })
        });
    }
    let session_open = world.resource::<Session>().open;
    if session_open && state.shown.is_some() {
        screen(world, &mut state.screen);
    } else if !session_open {
        if let Some(old) = state.screen.take() {
            world.despawn(old.camera);
            world.despawn(old.node);
            world.resource_mut::<Assets<Image>>().remove(old.image.id());
        }
    }
    if let Some(shown) = &mut state.shown {
        pose(world, shown, &mut state.angle);
    }
    let locked = {
        let session = world.resource::<Session>();
        session.view.unlocked.get(session.editor.item) == Some(&false)
    };
    let shade = if locked { world.get_resource::<Tuning>().map_or(0.0, |t| t.catalog_tint / 255.0) } else { 1.0 };
    let visible = state.shown.as_ref().is_some_and(|s| s.bounds.is_some());
    if let Some(screen) = &state.screen {
        if let Some(mut camera) = world.get_mut::<Camera>(screen.camera).filter(|c| c.is_active != visible) {
            camera.is_active = visible;
        }
        if let Some(mut node) = world.get_mut::<Visibility>(screen.node) {
            node.set_if_neq(if visible { Visibility::Inherited } else { Visibility::Hidden });
        }
        // A locked object is darkened with the world.
        let color = Color::srgb(shade, shade, shade);
        if let Some(mut picture) = world.get_mut::<ImageNode>(screen.node).filter(|p| p.color != color) {
            picture.color = color;
        }
    }
    *world.resource_mut::<Preview>() = state;
}

/// The catalog item under the cursor (what to spawn, and whether it is a park piece).
fn wanted(world: &World) -> Option<(String, bool)> {
    let session = world.get_resource::<Session>().filter(|s| s.open && s.editor.state == EditorState::Catalog && s.editor.in_items)?;
    let catalog = world.get_resource::<Catalog>()?;
    let item = catalog.selected(&session.editor)?;
    let terrain = catalog.is_terrain(item);
    Some((if terrain { item.piece.clone() } else { item.name.clone() }, terrain))
}

fn pose(world: &mut World, shown: &mut Shown, angle: &mut f32) {
    let meshes = models(world, shown.root);
    for (entity, _) in &meshes {
        let layer = RenderLayers::layer(LAYER);
        if world.get::<RenderLayers>(*entity) != Some(&layer) {
            world.entity_mut(*entity).insert(layer);
        }
    }
    if shown.bounds.is_none() {
        let boxes: Option<Vec<(Vec3, Vec3)>> = meshes.iter().map(|(e, m)| world.get::<Aabb>(*e).map(|b| turned(b, *m))).collect();
        shown.bounds = boxes.filter(|b| !b.is_empty()).map(|boxes| {
            let (lo, hi) = boxes.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), b| (lo.min(b.0), hi.max(b.1)));
            ((lo + hi) * 0.5, hi - lo)
        });
    }
    let Some((middle, size)) = shown.bounds else { return };
    let tuning = world.get_resource::<Tuning>().map(|t| (t.preview_turn, t.preview_angle)).unwrap_or_default();
    *angle = (*angle + tuning.0 * crate::object_dropper::UPDATES_PER_SECOND * world.resource::<Time>().delta_secs()) % std::f32::consts::TAU;
    let Some(view) = gameplay_view(world) else { return };
    let at = view.translation + view.forward() * distance(size, tuning.1);
    world.entity_mut(shown.root).insert((place(middle, at, *angle), Visibility::Inherited));
}

fn gameplay_view(world: &mut World) -> Option<Transform> {
    world.query_filtered::<&Transform, With<crate::camera::GameplayCamera>>().iter(world).next().copied()
}

/// The meshes under `root` with their matrices in its space.
fn models(world: &World, root: Entity) -> Vec<(Entity, Mat4)> {
    let mut out = Vec::new();
    let mut open = vec![(root, Mat4::IDENTITY)];
    while let Some((entity, matrix)) = open.pop() {
        for child in world.get::<Children>(entity).into_iter().flat_map(|c| c.iter()) {
            let own = matrix * world.get::<Transform>(child).map_or(Mat4::IDENTITY, Transform::to_matrix);
            if world.get::<Mesh3d>(child).is_some() {
                out.push((child, own));
            }
            open.push((child, own));
        }
    }
    out
}

fn turned(b: &Aabb, matrix: Mat4) -> (Vec3, Vec3) {
    let (lo, hi) = (Vec3::from(b.min()), Vec3::from(b.max()));
    (0..8).fold((Vec3::MAX, Vec3::MIN), |(min, max), i| {
        let corner = Vec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z });
        let p = matrix.transform_point3(corner);
        (min.min(p), max.max(p))
    })
}

fn screen(world: &mut World, screen: &mut Option<Screen>) {
    let Some(target) = world.get_resource::<crate::graphics_menu::SceneTarget>().map(|t| t.0.clone()) else { return };
    let Some((size, format)) = world.resource::<Assets<Image>>().get(&target).map(|i| (i.size(), i.texture_descriptor.format)) else { return };
    let mut cameras = world.query_filtered::<(&Transform, &Projection, Has<Hdr>, Has<crate::retail_render::RetailTone>), With<crate::camera::GameplayCamera>>();
    let Some((at, projection, hdr, tone)) = cameras.iter(world).next().map(|(t, p, h, r)| (*t, p.clone(), h, r)) else { return };
    if let Some(old) = screen.take_if(|s| s.size != size || world.get::<Hdr>(s.camera).is_some() != hdr) {
        world.despawn(old.camera);
        world.despawn(old.node);
        world.resource_mut::<Assets<Image>>().remove(old.image.id());
    }
    if let Some(screen) = screen {
        world.entity_mut(screen.camera).insert((at, projection));
        return;
    }
    let mut output = world.query_filtered::<Entity, With<IsDefaultUiCamera>>();
    let Some(output) = output.iter(world).next() else { return };
    let mut image = Image::new_target_texture(size.x, size.y, format, None);
    image.sampler = bevy::image::ImageSampler::linear();
    let image = world.resource_mut::<Assets<Image>>().add(image);
    let mut camera = world.spawn((
        // Depth the tone pass can sample: what was drawn covers the world, the rest stays see-through.
        Camera3d {
            depth_texture_usages: (bevy::render::render_resource::TextureUsages::RENDER_ATTACHMENT
                | bevy::render::render_resource::TextureUsages::TEXTURE_BINDING)
                .into(),
            ..default()
        },
        // After the world's camera (-1 pairs with the menu canvas), before the output one.
        Camera { order: -4, clear_color: ClearColorConfig::Custom(Color::NONE), ..default() },
        RenderTarget::Image(image.clone().into()),
        projection,
        at,
        Msaa::Off,
        RenderLayers::layer(LAYER),
    ));
    if hdr {
        camera.insert((Hdr, bevy::core_pipeline::tonemapping::Tonemapping::None));
    }
    if tone {
        camera.insert((crate::retail_render::RetailTone, crate::retail_render::ToneOnly, crate::retail_render::SeeThrough));
    }
    let camera = camera.id();
    let node = world.spawn((
        Name::new("object preview"),
        ImageNode::new(image.clone()),
        UiTargetCamera(output),
        // Over the world's picture, under the menus (`GlobalZIndex(1)`).
        ZIndex(1),
        Pickable::IGNORE,
        Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() },
    )).id();
    *screen = Some(Screen { camera, node, image, size });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_middle_stays_on_the_view_axis_while_it_turns() {
        let (middle, at) = (Vec3::new(0.4, 1.0, -0.2), Vec3::new(3.0, 2.0, 1.0));
        for angle in [0.0, 1.0, 4.0] {
            assert!(place(middle, at, angle).transform_point(middle).distance(at) < 1e-5);
        }
    }

    #[test]
    fn a_bigger_object_stands_further_away() {
        let angle = Tuning::default().preview_angle;
        assert!((distance(Vec3::X, angle) - 2.4142).abs() < 1e-3);
        assert!((distance(Vec3::X * 3.0, angle) - 7.2426).abs() < 1e-3);
    }

    #[test]
    fn a_nested_models_box_counts_its_parents() {
        let mut world = World::new();
        let root = world.spawn(Transform::from_xyz(50.0, 0.0, 0.0)).id();
        let scaled = world.spawn((Transform::from_scale(Vec3::splat(2.0)), ChildOf(root))).id();
        let mesh = world.spawn((Transform::from_xyz(1.0, 0.0, 0.0), Mesh3d::default(), ChildOf(scaled))).id();
        let found = models(&world, root);
        assert_eq!(found.iter().map(|f| f.0).collect::<Vec<_>>(), [mesh]);
        let (lo, hi) = turned(&Aabb::from_min_max(Vec3::ZERO, Vec3::ONE), found[0].1);
        assert_eq!((lo, hi), (Vec3::new(2.0, 0.0, 0.0), Vec3::new(4.0, 2.0, 2.0)));
    }
}
