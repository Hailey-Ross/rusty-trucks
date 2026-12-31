//! The mods' own Object Dropper props: what each is made of, and adding and removing them while the game runs.
//! docs/hails-additions/59-custom-props.md
use crate::grind_world::props::PropRail;
use crate::object_dropper::{self, park_save};
use crate::physics::prop_dynamics::RuntimeProp;
use bevy::prelude::*;
use skate_core::math::{Basis3, Vector3};
use skate_mods::dropper::DropperProp;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

const MAX_PER_MOD: usize = 64;
const MAX_TOTAL: usize = 256;
/// Thinner boxes have no usable inertia.
const MIN_THICKNESS: f32 = 0.01;

#[derive(Clone, Debug)]
pub(crate) struct CustomProp {
    pub owner: String,
    /// `<mod id>:<prop id>`, the name placed ones are saved under.
    pub name: String,
    pub options: DropperProp,
    triangles: Vec<[[f32; 3]; 3]>,
    model: String,
    rails: Arc<[PropRail]>,
    scene: Option<Handle<Scene>>,
}

impl CustomProp {
    pub(crate) fn new(owner: &str, id: &str, options: DropperProp, triangles: Vec<[[f32; 3]; 3]>, model: String) -> Self {
        let name = format!("{owner}:{id}");
        let sized = |p: &[f32; 3]| p.map(|v| v * options.size());
        let triangles = triangles.iter().map(|t| [sized(&t[0]), sized(&t[1]), sized(&t[2])]).collect();
        let rails = options.grind_edges.iter().enumerate()
            .map(|(i, line)| crate::living_world::vehicle_shapes::rail(&name, i, &line.iter().map(sized).collect::<Vec<_>>())).collect();
        Self { owner: owner.into(), name, options, triangles, model, rails, scene: None }
    }

    fn size(&self) -> [f32; 3] {
        let points = || self.triangles.iter().flatten();
        std::array::from_fn(|i| {
            let (lo, hi) = points().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p[i]), hi.max(p[i])));
            hi - lo
        })
    }

    /// The body to place, over the game's prop `like` names.
    pub(crate) fn spec(&self, like: Option<(RuntimeProp, u32)>) -> (RuntimeProp, u32) {
        let (mut physics, mut type_data, mut surface) = match like {
            Some((spec, surface)) => (spec.physics, spec.type_data, surface),
            None => Default::default(),
        };
        if let Some(mass) = self.options.own_mass() {
            physics.density = mass / self.size().iter().product::<f32>();
            if let Some(t) = &mut type_data {
                t.blocks.mass = Some(mass);
            }
        }
        if let Some(tag) = self.options.surface_tag() {
            surface = surface & !0x7F | tag;
        }
        let spec = RuntimeProp {
            template: self.name.clone(),
            local: self.triangles.iter().map(|t| t.map(|p| Vector3::new(p[0], p[1], p[2]))).collect(),
            physics,
            type_data,
            origin: Vector3::ZERO,
            basis: Basis3 { columns: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]] },
            linear_velocity: Vector3::ZERO,
            angular_velocity: Vector3::ZERO,
            rails: (!self.rails.is_empty()).then(|| self.rails.clone()),
            fixed: self.options.is_fixed(),
        };
        (spec, surface)
    }
}

#[derive(Resource, Default)]
pub(crate) struct CustomProps(pub BTreeMap<String, CustomProp>);

impl CustomProps {
    fn check_room(&self, prop: &CustomProp) -> Result<(), String> {
        let others = |mine: bool| self.0.values().filter(|p| p.name != prop.name && (!mine || p.owner == prop.owner)).count();
        if others(true) >= MAX_PER_MOD || others(false) >= MAX_TOTAL {
            return Err(format!("dropper: at most {MAX_PER_MOD} props per mod and {MAX_TOTAL} in all"));
        }
        Ok(())
    }
}

fn get<'a>(world: &'a World, name: &str) -> Option<&'a CustomProp> {
    world.get_resource::<CustomProps>()?.0.get(name)
}

/// The mod asked for this prop with the same options before (its files are read again when it reloads).
pub(crate) fn unchanged(world: &World, owner: &str, id: &str, options: &DropperProp) -> bool {
    get(world, &format!("{owner}:{id}")).is_some_and(|p| p.options == *options)
}

/// Places `name` takes in the object budget.
pub(crate) fn slots(world: &World, name: &str) -> usize {
    get(world, name).map_or(1, |p| p.options.slots() as usize)
}

/// The body of custom prop `name`; `None` for a name that is no mod's.
pub(crate) fn spec(world: &World, name: &str) -> Option<Result<(RuntimeProp, u32), String>> {
    let prop = get(world, name)?;
    let like = match &prop.options.like {
        Some(like) => match world.get_resource::<crate::physics::GamePhysics>().and_then(|p| p.dropper_spec(like)) {
            Some(found) => Some(found),
            None => return Some(Err(format!("{name}: like: no catalog prop {like}"))),
        },
        None => None,
    };
    Some(Ok(prop.spec(like)))
}

/// A custom prop's scene whose meshes do not cast shadows yet.
#[derive(Component)]
pub(crate) struct NewModel;

/// The dynamic shadow map draws layer 28.
pub(crate) fn finish_models(
    mut commands: Commands,
    new: Query<(Entity, &bevy::scene::SceneInstance), With<NewModel>>,
    meshes: Query<(), With<Mesh3d>>,
    spawner: Res<SceneSpawner>,
) {
    for (entity, instance) in &new {
        if !spawner.instance_is_ready(**instance) {
            continue;
        }
        for part in spawner.iter_instance_entities(**instance).filter(|e| meshes.contains(*e)) {
            commands.entity(part).insert(bevy::camera::visibility::RenderLayers::from_layers(&[0, 28]));
        }
        commands.entity(entity).remove::<NewModel>();
    }
}

/// The visible copy of custom prop `name` for body `id`; its pose follows the body.
pub(crate) fn spawn_model(world: &mut World, name: &str, id: u32) -> Option<Entity> {
    let prop = get(world, name)?;
    let (scene, scale) = (prop.scene.clone()?, prop.options.size());
    let root = world.spawn((
        Name::new(format!("dropped {name} {id}")),
        crate::skate_world::PropInstance { id, template: name.to_owned(), name: format!("{name}#{id}") },
        Transform::default(),
        Visibility::default(),
    )).id();
    world.spawn((SceneRoot(scene), NewModel, Transform::from_scale(Vec3::splat(scale)), Visibility::default(), ChildOf(root)));
    Some(root)
}

/// Add a prop, or put it in place of the one with its name; placed ones are made again.
pub(crate) fn add(world: &mut World, mut prop: CustomProp) -> Result<(), String> {
    let id = prop.name.split_once(':').map_or("", |n| n.1).to_owned();
    if prop.size().iter().any(|s| *s < MIN_THICKNESS) {
        return Err(format!("dropper {id}: the solid shape is flat; make it at least {MIN_THICKNESS} m thick"));
    }
    world.get_resource_or_init::<CustomProps>().check_room(&prop)?;
    prop.scene = world.get_resource::<AssetServer>().map(|s| s.load(GltfAssetLabel::Scene(0).from_asset(prop.model.clone())));
    let name = prop.name.clone();
    let placed = object_dropper::remove_named(world, &[name.clone()].into());
    world.resource_mut::<CustomProps>().0.insert(name.clone(), prop);
    object_dropper::refresh_custom(world);
    let left = object_dropper::place_again(world, placed);
    park_save::keep_unknown(world, left);
    park_save::place_unknown(world, &name);
    Ok(())
}

pub(crate) fn remove(world: &mut World, owner: &str, id: &str) {
    remove_names(world, [format!("{owner}:{id}")].into());
}

pub(crate) fn clear_owner(world: &mut World, owner: &str) {
    let Some(props) = world.get_resource::<CustomProps>() else { return };
    let names = props.0.values().filter(|p| p.owner == owner).map(|p| p.name.clone()).collect();
    remove_names(world, names);
}

fn remove_names(world: &mut World, mut names: BTreeSet<String>) {
    let Some(props) = world.get_resource::<CustomProps>() else { return };
    names.retain(|n| props.0.contains_key(n));
    if names.is_empty() {
        return;
    }
    let placed = object_dropper::remove_named(world, &names);
    park_save::keep_unknown(world, placed);
    crate::modding::remove_props_of(world, &names);
    world.resource_mut::<CustomProps>().0.retain(|n, _| !names.contains(n));
    if let Some(mut materials) = world.get_resource_mut::<crate::custom_prop_material::PropMaterials>() {
        materials.forget();
    }
    object_dropper::refresh_custom(world);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn cube(owner: &str, id: &str, extra: serde_json::Value) -> CustomProp {
        let mut v = json!({"name": "Cube", "model": "cube.glb"});
        v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        let (a, b, c, d) = ([0., 0., 0.], [2., 0., 0.], [0., 1., 0.], [0., 0., 1.]);
        CustomProp::new(owner, id, serde_json::from_value(v).unwrap(), vec![[a, b, c], [a, c, d]], "mods://m/cube.glb".into())
    }

    #[test]
    fn a_prop_becomes_a_body_with_its_mass_surface_and_rails() {
        let prop = cube("me", "cube", json!({"mass": 60, "surface": "metal", "grind_edges": [[[0, 1, 0], [2, 1, 0]]]}));
        let (spec, surface) = prop.spec(None);
        assert_eq!((spec.template.as_str(), spec.physics.density, surface, spec.fixed), ("me:cube", 30.0, 9, false));
        assert!(cube("me", "cube", json!({})).spec(None).0.fixed, "no mass");
        assert_eq!(spec.rails.as_ref().map(|r| r[0].segments.len()), Some(1));
        let mut like = prop.spec(None);
        (like.0.physics.density, like.1) = (7.0, 3 << 12 | 5);
        let taken = cube("me", "cube", json!({"like": "bin"})).spec(Some(like.clone()));
        assert_eq!((taken.0.physics.density, taken.1), (7.0, 3 << 12 | 5));
        assert!(taken.0.rails.is_none(), "the rails are its own");
        let over = cube("me", "cube", json!({"like": "bin", "surface": 6, "fixed": true})).spec(Some(like));
        assert_eq!((over.1, over.0.fixed), (3 << 12 | 6, true), "only the sound changes");
    }

    #[test]
    fn the_scale_sizes_the_solid_shape_and_the_rails() {
        let prop = cube("me", "cube", json!({"mass": 60, "scale": 0.5, "grind_edges": [[[0, 1, 0], [2, 1, 0]]]}));
        assert_eq!(prop.size(), [1.0, 0.5, 0.5]);
        let (spec, _) = prop.spec(None);
        assert_eq!(spec.physics.density, 240.0, "the mass stays");
        let edge = &spec.rails.unwrap()[0].segments[0];
        assert_eq!((edge.start, edge.end), ([0.0, 0.5, 0.0, 1.0], [1.0, 0.5, 0.0, 1.0]));
    }

    #[test]
    fn a_mod_has_64_places_and_may_replace_its_own() {
        let mut props = CustomProps::default();
        for i in 0..MAX_PER_MOD {
            let p = cube("me", &format!("p{i}"), json!({}));
            props.0.insert(p.name.clone(), p);
        }
        assert!(props.check_room(&cube("me", "more", json!({}))).is_err());
        assert!(props.check_room(&cube("me", "p3", json!({}))).is_ok());
        assert!(props.check_room(&cube("you", "more", json!({}))).is_ok());
    }

    #[test]
    fn removing_a_mod_leaves_the_others() {
        let mut world = World::new();
        world.init_resource::<object_dropper::Session>();
        let mut props = CustomProps::default();
        for p in [cube("me", "a", json!({})), cube("you", "a", json!({"cost": 3}))] {
            props.0.insert(p.name.clone(), p);
        }
        world.insert_resource(props);
        clear_owner(&mut world, "me");
        assert_eq!(world.resource::<CustomProps>().0.keys().collect::<Vec<_>>(), ["you:a"]);
        assert_eq!((slots(&world, "you:a"), slots(&world, "me:a")), (3, 1));
        let you: DropperProp = serde_json::from_value(json!({"name": "Cube", "model": "cube.glb", "cost": 3})).unwrap();
        assert!(unchanged(&world, "you", "a", &you) && !unchanged(&world, "me", "a", &you));
        clear_owner(&mut world, "nobody");
    }
}
