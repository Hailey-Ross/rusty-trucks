//! The photo effect layers on a captured photo (research b1074): the MagazinePromo page and the saved career photo.
//! Textures come from the menu set's named images by asset name, so a mod's `set_named_image` replaces them.

use bevy::prelude::*;
use skate_core::challenges::photo_effects::{compose, BitmapFont, GlyphBox, Layer, Rgba, Sources};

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
        // Exports before 2026-12-03 named ops 6 / 7 by an older guess (photo_effects::TEXT_OPS).
        let op = match l.op.as_str() {
            "player_name" => "brand_team".into(),
            "team_name" => "brand_teammate".into(),
            op => op.to_owned(),
        };
        Layer { op, font: l.font, align: l.align, rect: l.rect, color: l.color, texture: l.texture.clone(), value: l.value }
    }
}

pub(crate) fn layers(json: &[LayerJson]) -> Vec<Layer> {
    json.iter().map(Layer::from).collect()
}

struct MenuSources<'a> {
    movies: &'a RetailMenuMovies,
    root: std::path::PathBuf,
    /// The career team's logo asset (op 5, guess_TeamBrand_ReleaseImageRef: the team's logo image); empty = none.
    logo: String,
    texts: &'a PhotoTexts,
}

/// The text layers' strings: the team name and the photo's skater (`PhotoTexts::new`).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PhotoTexts {
    pub team_logo: Option<String>,
    pub team: String,
    pub teammate: String,
}

/// The texts for a photo of the running career: `skater` = the challenge's byte 0AF3 (`FtlData::photo_skater`).
pub(crate) fn photo_texts(career: Option<&crate::career::CareerState>, net: Option<&crate::multiplayer::Multiplayer>, skater: u8) -> PhotoTexts {
    let profile = net.map(|n| n.player_name.clone()).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "The Legend".into());
    career.map(|c| PhotoTexts::new(&c.career.team, &profile, skater)).unwrap_or_default()
}

impl PhotoTexts {
    /// PostMsg_PresTeamBrandTeammate (827C7418) with the challenge's byte 0AF3: 0 the profile name, n teammate n's
    /// name (1..5; any other n reads teammate 1's record, as retail's table base does).
    pub(crate) fn new(team: &skate_core::career::team::Team, profile: &str, skater: u8) -> Self {
        let teammate = match skater {
            0 => profile.to_owned(),
            n => team.teammates.get(if (1..=5).contains(&n) { usize::from(n) - 1 } else { 0 }).map(|t| t.name.clone()).unwrap_or_default(),
        };
        Self { team_logo: team.logo.clone(), team: team.name.clone(), teammate }
    }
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
        (!self.logo.is_empty()).then(|| self.texture(&self.logo)).flatten()
    }
    fn text(&self, op: &str) -> Option<String> {
        match op {
            "brand_team" => Some(self.texts.team.clone()),
            "brand_teammate" => Some(self.texts.teammate.clone()),
            _ => None,
        }
    }
    /// The menu set's native font by file name (FontManager row `file_name`), its atlas from the set.
    fn font(&self, name: &str) -> Option<BitmapFont> {
        let json: serde_json::Value = serde_json::from_slice(&std::fs::read(self.root.join("shared.json")).ok()?).ok()?;
        let apt = json["font_mappings"].as_object()?.iter()
            .find(|(apt, m)| m["file_name"] == name && m.get("fallback_of").is_none() && !json["fonts"][apt.as_str()].is_null())?.0.clone();
        let font = crate::apt_text::native_font(&json, &apt).ok()?;
        let atlas = match self.movies.image(&font.texture)? {
            MenuImage::Retail { path, width, height } => std::fs::read(self.root.join(path))
                .ok()
                .filter(|b| b.len() == width as usize * height as usize * 4)
                .map(|data| Rgba { width, height, data })?,
            MenuImage::Mod(m) => Rgba { width: m.width, height: m.height, data: m.rgba.clone() },
        };
        let glyphs = font.glyphs.iter().map(|(c, g)| (*c, GlyphBox { x_offset: g.x_offset, y_offset: g.y_offset, width: g.width,
            height: g.height, x_advance: g.x_advance, atlas: g.atlas_bounds })).collect();
        Some(BitmapFont { atlas, glyphs, scale: font.scale, offset: font.offset, ascent: font.ascent })
    }
}

/// `image` with `layers` composed on it; the image itself when there are no layers or it is not convertible.
pub(crate) fn composed(image: &Image, layers: &[Layer], movies: Option<&RetailMenuMovies>, config: &crate::config::Config, id: &str,
    texts: &PhotoTexts) -> Image {
    let Some(movies) = movies.filter(|_| !layers.is_empty()) else { return image.clone() };
    let Ok(dynamic) = image.clone().try_into_dynamic() else { return image.clone() };
    let rgba = dynamic.to_rgba8();
    let photo = Rgba { width: rgba.width(), height: rgba.height(), data: rgba.into_raw() };
    let root = crate::retail_menu_movies::set_root(config);
    let logo = if layers.iter().any(|l| l.op == "team_logo") {
        crate::team_management_host::team_logo_asset(&crate::retail_menu_movies::team_logos(&root), texts.team_logo.as_deref())
    } else {
        String::new()
    };
    let sources = MenuSources { movies, root, logo, texts };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_skater_byte_names_the_player_or_a_teammate_and_old_op_names_map_to_retails() {
        let mut team = skate_core::career::team::Team::default();
        team.name = "mtnbound".into();
        team.teammates[1].name = "Second".into();
        assert_eq!(PhotoTexts::new(&team, "Me", 0).teammate, "Me");
        assert_eq!(PhotoTexts::new(&team, "Me", 2).teammate, "Second");
        assert_eq!(PhotoTexts::new(&team, "Me", 9).teammate, team.teammates[0].name);
        assert_eq!(PhotoTexts::new(&team, "Me", 0).team, "mtnbound");
        let old = [LayerJson { op: "player_name".into(), ..Default::default() }, LayerJson { op: "team_name".into(), ..Default::default() }];
        assert_eq!(layers(&old).iter().map(|l| l.op.as_str()).collect::<Vec<_>>(), ["brand_team", "brand_teammate"]);
    }
}
