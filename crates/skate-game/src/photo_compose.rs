//! The photo effect layers on a captured photo (research b1074): the MagazinePromo page and the saved career photo.
//! Textures come from the menu set's named images by asset name, so a mod's `set_named_image` replaces them.

use bevy::prelude::*;
use skate_core::challenges::photo_effects::{compose, Layer, Rgba, Sources};

use crate::retail_menu_movies::{MenuImage, RetailMenuMovies};

/// A layer as the challenge export writes it (`challenges.py` `photo_effects`).
#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub(crate) struct LayerJson {
    pub op: String,
    pub font: u32,
    pub align: u32,
    pub rect: [f32; 4],
    pub color: [f32; 4],
    pub texture: String,
    pub value: f32,
}

impl From<&LayerJson> for Layer {
    fn from(l: &LayerJson) -> Self {
        Layer { op: l.op.clone(), font: l.font, align: l.align, rect: l.rect, color: l.color, texture: l.texture.clone(), value: l.value }
    }
}

pub(crate) fn layers(json: &[LayerJson]) -> Vec<Layer> {
    json.iter().map(Layer::from).collect()
}

struct MenuSources<'a> {
    movies: &'a RetailMenuMovies,
    root: std::path::PathBuf,
}

impl Sources for MenuSources<'_> {
    fn texture(&self, name: &str) -> Option<Rgba> {
        let key = format!("{}{}", crate::image_renderer_host::ASSET_TEXTURE_PREFIX, name.to_ascii_lowercase());
        match self.movies.image(&key)? {
            MenuImage::Retail { path, width, height } => std::fs::read(self.root.join(path))
                .ok()
                .filter(|b| b.len() == width as usize * height as usize * 4)
                .map(|data| Rgba { width, height, data }),
            MenuImage::Mod(m) => Some(Rgba { width: m.width, height: m.height, data: m.rgba.clone() }),
        }
    }
    fn team_logo(&self) -> Option<Rgba> {
        None
    }
}

/// `image` with `layers` composed on it; the image itself when there are no layers or it is not convertible.
pub(crate) fn composed(image: &Image, layers: &[Layer], movies: Option<&RetailMenuMovies>, config: &crate::config::Config, id: &str) -> Image {
    let Some(movies) = movies.filter(|_| !layers.is_empty()) else { return image.clone() };
    let Ok(dynamic) = image.clone().try_into_dynamic() else { return image.clone() };
    let rgba = dynamic.to_rgba8();
    let photo = Rgba { width: rgba.width(), height: rgba.height(), data: rgba.into_raw() };
    let sources = MenuSources { movies, root: crate::retail_menu_movies::set_root(config) };
    let out = compose(&photo, layers, &sources);
    if !out.skipped.is_empty() {
        info!("SKATE_PHOTO {id} photo layers not drawn: {}", out.skipped.join(", "));
    }
    Image::new(
        bevy::render::render_resource::Extent3d { width: out.image.width, height: out.image.height, depth_or_array_layers: 1 },
        bevy::render::render_resource::TextureDimension::D2,
        out.image.data,
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        bevy::asset::RenderAssetUsages::RENDER_WORLD | bevy::asset::RenderAssetUsages::MAIN_WORLD,
    )
}
