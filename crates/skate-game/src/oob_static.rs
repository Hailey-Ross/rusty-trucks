//! The out-of-bounds static (retail `Effects.StartEffect(eChallengeEffect.OOB, seconds)`): grows from nothing to full
//! over the given time, then goes away; `ResetEffect` drops it at once. Doc 42 "Out-of-bounds static".

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

const NOISE_SIZE: (u32, u32) = (192, 108);

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct OobStatic {
    ramp: Option<(f32, f32)>,
}

impl OobStatic {
    pub fn start(&mut self, seconds: f32) {
        self.ramp = Some((0.0, seconds.max(f32::EPSILON)));
    }

    pub fn reset(&mut self) {
        self.ramp = None;
    }

    pub fn active(&self) -> bool {
        self.ramp.is_some()
    }

    pub fn amount(&self) -> f32 {
        self.ramp.map_or(0.0, |(elapsed, total)| (elapsed / total).clamp(0.0, 1.0))
    }

    pub fn advance(&mut self, seconds: f32) {
        if let Some((elapsed, total)) = self.ramp.as_mut() {
            *elapsed += seconds;
            if *elapsed >= *total {
                self.ramp = None;
            }
        }
    }
}

#[derive(Component)]
struct StaticLayer;

#[derive(Resource)]
struct StaticImage {
    image: Handle<Image>,
    seed: u32,
}

pub fn register(app: &mut App) {
    app.init_resource::<OobStatic>().add_systems(Startup, spawn).add_systems(Update, draw);
}

fn spawn(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let mut image = Image::new_fill(Extent3d { width: NOISE_SIZE.0, height: NOISE_SIZE.1, depth_or_array_layers: 1 },
        TextureDimension::D2, &[0, 0, 0, 255], TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
    image.sampler = ImageSampler::nearest();
    let image = images.add(image);
    commands.spawn((StaticLayer, GlobalZIndex(4), Visibility::Hidden, Pickable::IGNORE,
        Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() },
        ImageNode::new(image.clone()).with_color(Color::srgba(1.0, 1.0, 1.0, 0.0))));
    commands.insert_resource(StaticImage { image, seed: 0x9E37_79B9 });
}

fn draw(time: Res<Time>, mut oob: ResMut<OobStatic>, mut noise: ResMut<StaticImage>, mut images: ResMut<Assets<Image>>,
    mut layer: Query<(&mut ImageNode, &mut Visibility), With<StaticLayer>>) {
    if oob.active() {
        oob.advance(time.delta_secs());
    }
    let amount = oob.amount();
    let Ok((mut node, mut visibility)) = layer.single_mut() else { return };
    let shown = amount > 0.0;
    if (*visibility == Visibility::Visible) != shown {
        *visibility = if shown { Visibility::Visible } else { Visibility::Hidden };
    }
    if !shown {
        return;
    }
    node.color.set_alpha(amount);
    let seed = noise.seed;
    if let Some(data) = images.get_mut(&noise.image).and_then(|i| i.data.as_mut()) {
        noise.seed = fill_noise(data, seed);
    }
}

fn fill_noise(data: &mut [u8], mut seed: u32) -> u32 {
    for px in data.chunks_exact_mut(4) {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let v = (seed >> 24) as u8;
        px.copy_from_slice(&[v, v, v, 255]);
    }
    seed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_static_grows_over_its_time_then_goes_away() {
        let mut oob = OobStatic::default();
        assert_eq!(oob.amount(), 0.0);
        oob.start(5.0);
        oob.advance(2.5);
        assert!((oob.amount() - 0.5).abs() < 1e-6);
        oob.advance(2.4);
        assert!(oob.amount() > 0.97);
        oob.advance(0.2);
        assert!(!oob.active());
        assert_eq!(oob.amount(), 0.0);
    }

    #[test]
    fn a_reset_drops_the_static_at_once() {
        let mut oob = OobStatic::default();
        oob.start(5.0);
        oob.advance(1.0);
        oob.reset();
        assert_eq!(oob.amount(), 0.0);
    }

    #[test]
    fn the_noise_changes_every_frame() {
        let mut a = vec![0u8; 64];
        let seed = fill_noise(&mut a, 7);
        let mut b = a.clone();
        fill_noise(&mut b, seed);
        assert_ne!(a, b);
        assert!(a.chunks_exact(4).all(|p| p[3] == 255 && p[0] == p[1] && p[1] == p[2]));
    }
}
