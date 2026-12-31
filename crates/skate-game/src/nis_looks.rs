//! The cutscene takes' look channels: colors, tint, sun, shadow, fade (doc 43 "Cutscene look channels and speech").
use crate::nis_camera::of;
use bevy::{light::CascadeShadowConfig, prelude::*};
use skate_data::ice_camera::{ColourAt, LaneKeys, TakeColour, TakeFade, take_colours, take_fade, take_shadow, take_sun};

/// Retail's constants as defaults (a mod may change them).
#[derive(Resource, Clone, Debug, PartialEq)]
pub(crate) struct NisLookTuning {
    /// The sun lanes become (degrees - center) * scale (8267CD88: 90, 1 / 90, 1 / 180).
    pub sun_center: Vec3,
    pub sun_scale: Vec3,
    /// The three shadow cascades' far bounds per unit of SHADOW_SCALE (827FFFB0).
    pub shadow_levels: [f32; 3],
    /// FADE_TO_COLOR 0 to 4: black, white, red, green, blue (82677318).
    pub fade_colors: [Vec3; 5],
    pub fade_scale: f32,
}

impl Default for NisLookTuning {
    fn default() -> Self {
        Self { sun_center: Vec3::new(90.0, 0.0, 90.0), sun_scale: Vec3::new(1.0 / 90.0, 1.0 / 180.0, 1.0 / 90.0), shadow_levels: [1.0, 4.0, 16.0],
            fade_colors: [Vec3::ZERO, Vec3::ONE, Vec3::X, Vec3::Y, Vec3::Z], fade_scale: 0.01 }
    }
}

/// A take's shadow values. NOT RETAIL YET: `offset` (it moves the boxes along the view) has no place in our cascades.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ShadowAt {
    pub scale: f32,
    pub offset: Vec3,
}

/// What the running scene's take shows now; the default (nothing) outside scenes.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct NisLook {
    pub colour: ColourAt,
    /// Replaces `ViewDotLightParams::light` (828012D0).
    pub sun: Option<Vec3>,
    pub shadow: Option<ShadowAt>,
    /// rgb and how much of it covers the picture.
    pub fade: Option<Vec4>,
}

/// Per take of the running scene.
#[derive(Default)]
pub(crate) struct Looks {
    colour: Vec<TakeColour>,
    sun: Vec<Option<LaneKeys>>,
    shadow: Vec<Option<LaneKeys>>,
    fade: Vec<Option<TakeFade>>,
}

impl Looks {
    pub(crate) fn read(ice: &[u8], scene: u32) -> Self {
        Self {
            colour: take_colours(ice, scene).unwrap_or_default(),
            sun: take_sun(ice, scene).unwrap_or_default(),
            shadow: take_shadow(ice, scene).unwrap_or_default(),
            fade: take_fade(ice, scene).unwrap_or_default(),
        }
    }

    /// The look at take time `t`. `before` is the last one: the shadow keeps its values while no override is on
    /// (8267BAA8 writes nothing then), and an unknown fade color changes nothing.
    fn at(&self, take: usize, t: f32, before: &NisLook, tuning: &NisLookTuning) -> NisLook {
        let fade = of(&self.fade, take).and_then(|f| f.at(t));
        NisLook {
            colour: self.colour.get(take).map(|c| c.at(t)).unwrap_or_default(),
            sun: of(&self.sun, take).and_then(|k| k.at(t)).and_then(|v| ((Vec3::from_array(v) - tuning.sun_center) * tuning.sun_scale).try_normalize()),
            shadow: of(&self.shadow, take).and_then(|k| k.at(t)).map(|[scale, x, y, z]| ShadowAt { scale, offset: Vec3::new(x, y, z) }).or(before.shadow),
            fade: fade.and_then(|(percent, colour)| match tuning.fade_colors.get(colour as usize) {
                Some(rgb) => Some(rgb.extend((percent * tuning.fade_scale).clamp(0.0, 1.0))),
                None => before.fade,
            }),
        }
    }
}

/// Shows the take's look (nis_player.rs, each frame of a scene).
pub(crate) fn show(world: &mut World, looks: &Looks, take: usize, t: f32) {
    let Some(tuning) = world.get_resource::<NisLookTuning>() else { return };
    let Some(before) = world.get_resource::<NisLook>().copied() else { return };
    let look = looks.at(take, t, &before, tuning);
    if look != before {
        let on = |l: &NisLook| (l.colour != ColourAt::default(), l.sun.is_some(), l.shadow.is_some(), l.fade.is_some_and(|f| f.w > 0.0));
        if on(&look) != on(&before) {
            info!("NIS_LOOK take {take} t {t:.2} {look:?}");
        }
        world.insert_resource(look);
    }
}

/// The scene ended, however it did.
pub(crate) fn clear(world: &mut World) {
    if let Some(mut look) = world.get_resource_mut::<NisLook>() {
        look.set_if_neq(NisLook::default());
    }
}

/// The sun's own cascade bounds while a take replaces them.
#[derive(Component, Clone, Debug, PartialEq)]
struct RestBounds(Vec<f32>);

/// A take's SHADOW_SCALE on the sun's cascades (827FFFB0). Only retail's three cascades take it.
fn scale_shadows(mut commands: Commands, look: Res<NisLook>, tuning: Res<NisLookTuning>,
                 mut suns: Query<(Entity, &DirectionalLight, &mut CascadeShadowConfig, Option<&RestBounds>), With<crate::retail_character::ShadowSource>>) {
    for (entity, light, mut cascades, rest) in &mut suns {
        if light.illuminance <= 0.0 {
            continue;
        }
        let wanted = match (look.shadow, rest) {
            (Some(shadow), _) if cascades.bounds.len() == tuning.shadow_levels.len() => {
                if rest.is_none() {
                    commands.entity(entity).insert(RestBounds(cascades.bounds.clone()));
                }
                tuning.shadow_levels.map(|level| shadow.scale * level).to_vec()
            }
            (None, Some(rest)) => {
                commands.entity(entity).remove::<RestBounds>();
                rest.0.clone()
            }
            _ => continue,
        };
        if cascades.bounds != wanted {
            cascades.bounds = wanted;
        }
    }
}

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<NisLookTuning>().init_resource::<NisLook>()
        .add_systems(Update, scale_shadows.after(crate::nis_player::NisDrive));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Values that hold for the first second (override on), then a second with the override off.
    fn keys(values: &[f32]) -> Option<LaneKeys> {
        Some(LaneKeys::linear(&[0.0, 1.0, 2.0], &[0, 1], &[1, 0], values.iter().map(|&v| vec![v; 3]).collect()))
    }

    #[test]
    fn a_take_without_the_groups_changes_nothing() {
        let looks = Looks { colour: vec![TakeColour::default()], sun: vec![None], shadow: vec![None], fade: vec![None] };
        for take in [0, 7] {
            assert_eq!(looks.at(take, 0.5, &NisLook::default(), &NisLookTuning::default()), NisLook::default());
        }
    }

    #[test]
    fn a_sun_key_becomes_a_direction_and_goes_with_its_override() {
        let at = |v: [f32; 3], t| Looks { sun: vec![keys(&v)], ..default() }.at(0, t, &NisLook::default(), &NisLookTuning::default()).sun;
        assert!((at([180.0, 180.0, 90.0], 0.5).unwrap() - Vec3::new(1.0, 1.0, 0.0).normalize()).length() < 1e-5);
        assert!((at([0.0, 0.0, 90.0], 0.5).unwrap() - Vec3::NEG_X).length() < 1e-5);
        assert_eq!(at([0.0, 0.0, 90.0], 1.5), None);
        assert_eq!(at([90.0, 0.0, 90.0], 0.5), None, "no direction");
    }

    #[test]
    fn the_shadow_keeps_its_last_values_until_the_scene_ends() {
        let looks = Looks { shadow: vec![keys(&[5.0, 1.0, 2.0, 3.0]), None], ..default() };
        let tuning = NisLookTuning::default();
        let first = looks.at(0, 0.5, &NisLook::default(), &tuning);
        assert_eq!(first.shadow, Some(ShadowAt { scale: 5.0, offset: Vec3::new(1.0, 2.0, 3.0) }));
        assert_eq!(looks.at(0, 1.5, &first, &tuning).shadow, first.shadow);
        assert_eq!(looks.at(1, 0.0, &first, &tuning).shadow, first.shadow);
    }

    #[test]
    fn a_fade_covers_in_its_color_and_skips_unknown_ones() {
        let fade = TakeFade::new(vec![0.0, 1.0, 2.0], vec![0, 1], vec![2, 7], vec![50.0, 50.0, 0.0]);
        let looks = Looks { fade: vec![Some(fade)], ..default() };
        let red = looks.at(0, 0.5, &NisLook::default(), &NisLookTuning::default());
        assert_eq!(red.fade, Some(Vec4::new(1.0, 0.0, 0.0, 0.5)));
        assert_eq!(looks.at(0, 1.5, &red, &NisLookTuning::default()).fade, red.fade);
    }

    #[test]
    fn the_suns_cascades_follow_the_take_and_go_back() {
        let mut app = App::new();
        plugin(&mut app);
        let config = |bounds: &[f32]| CascadeShadowConfig { bounds: bounds.to_vec(), overlap_proportion: 0.2, minimum_distance: 0.1 };
        let mut light = |illuminance: f32, bounds: &[f32]| {
            app.world_mut().spawn((crate::retail_character::ShadowSource, DirectionalLight { illuminance, ..default() }, config(bounds))).id()
        };
        let (sun, other, engine) = (light(1.0, &[1.8, 7.2, 28.8]), light(0.0, &[24.0]), light(1.0, &[10.0, 100.0]));
        let bounds = |app: &App, e| app.world().get::<CascadeShadowConfig>(e).unwrap().bounds.clone();
        for scale in [5.0, 2.0] {
            app.world_mut().resource_mut::<NisLook>().shadow = Some(ShadowAt { scale, offset: Vec3::ONE });
            app.update();
            assert_eq!(bounds(&app, sun), [scale, scale * 4.0, scale * 16.0]);
        }
        assert_eq!((bounds(&app, other), bounds(&app, engine)), (vec![24.0], vec![10.0, 100.0]));
        clear(app.world_mut());
        app.update();
        app.update();
        assert_eq!(bounds(&app, sun), [1.8, 7.2, 28.8]);
    }

    #[test]
    fn a_shown_look_is_gone_after_the_scene() {
        let mut world = World::new();
        world.init_resource::<NisLook>();
        world.init_resource::<NisLookTuning>();
        let looks = Looks { sun: vec![keys(&[0.0, 0.0, 90.0])], shadow: vec![keys(&[5.0, 1.0, 1.0, 1.0])], ..default() };
        show(&mut world, &looks, 0, 0.5);
        assert!(world.resource::<NisLook>().sun.is_some() && world.resource::<NisLook>().shadow.is_some());
        clear(&mut world);
        assert_eq!(*world.resource::<NisLook>(), NisLook::default());
    }
}
