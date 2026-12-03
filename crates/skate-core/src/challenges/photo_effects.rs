//! The photo effect layers (research b1074): a photo layout's PhotoEffectLayer list composes the taken photo for the
//! MagazinePromo page and the saved career photo (`guess_PhotoEffects_ComposeLayers` 827E2020). Layers draw in the
//! 1280x720 frame space scaled to the photo; op 1 picks the output rect, op 8 the output size.

/// Retail's frame space for the layer rects (the constants 827E2020 scales by the surface size).
pub const FRAME: [f32; 2] = [1280.0, 720.0];

/// One layer (the export: `challenges.py` `photo_effects`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layer {
    /// crop, texture, rect, text, team_logo, player_name, team_name, output_size.
    pub op: String,
    pub font: u32,
    pub align: u32,
    /// x, y, w, h on the 1280x720 frame.
    pub rect: [f32; 4],
    pub color: [f32; 4],
    /// The texture name (op texture), e.g. `magazine_photo_univ_04`.
    pub texture: String,
    pub value: f32,
}

/// An RGBA8 image.
#[derive(Clone, Debug, PartialEq)]
pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl Rgba {
    fn px(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [self.data[i], self.data[i + 1], self.data[i + 2], self.data[i + 3]]
    }
    fn blend(&mut self, x: u32, y: u32, src: [f32; 4]) {
        let i = ((y * self.width + x) * 4) as usize;
        let a = src[3].clamp(0.0, 1.0);
        for c in 0..3 {
            let d = f32::from(self.data[i + c]) / 255.0;
            self.data[i + c] = ((src[c] * a + d * (1.0 - a)) * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// What a layer needs from outside: the texture by name and the team logo. Text layers (text, player_name,
/// team_name) need the front end's fonts and are not drawn here.
pub trait Sources {
    fn texture(&self, name: &str) -> Option<Rgba>;
    fn team_logo(&self) -> Option<Rgba>;
}

/// The result and the layers it could not draw (for the log).
pub struct Composed {
    pub image: Rgba,
    pub skipped: Vec<String>,
}

fn pixel_rect(rect: [f32; 4], scale: [f32; 2], limit: [u32; 2]) -> [u32; 4] {
    let x0 = (rect[0] * scale[0]).round().clamp(0.0, limit[0] as f32) as u32;
    let y0 = (rect[1] * scale[1]).round().clamp(0.0, limit[1] as f32) as u32;
    let x1 = ((rect[0] + rect[2]) * scale[0]).round().clamp(0.0, limit[0] as f32) as u32;
    let y1 = ((rect[1] + rect[3]) * scale[1]).round().clamp(0.0, limit[1] as f32) as u32;
    [x0, y0, x1, y1]
}

fn draw_image(canvas: &mut Rgba, image: &Rgba, at: [u32; 4], tint: [f32; 4]) {
    let [x0, y0, x1, y1] = at;
    if x1 <= x0 || y1 <= y0 || image.width == 0 || image.height == 0 {
        return;
    }
    for y in y0..y1 {
        let v = ((y - y0) * image.height / (y1 - y0)).min(image.height - 1);
        for x in x0..x1 {
            let u = ((x - x0) * image.width / (x1 - x0)).min(image.width - 1);
            let p = image.px(u, v);
            let src = std::array::from_fn(|c| f32::from(p[c]) / 255.0 * tint[c]);
            canvas.blend(x, y, src);
        }
    }
}

/// Composes `photo` with `layers` in order (827E2020): crop records the output rect, texture / team_logo draw an
/// image over their rect, rect fills its color, output_size sets the final size; then the output rect is cut out and
/// scaled to the output size (its own size without one).
pub fn compose(photo: &Rgba, layers: &[Layer], sources: &dyn Sources) -> Composed {
    let mut canvas = photo.clone();
    let limit = [photo.width, photo.height];
    let scale = [photo.width as f32 / FRAME[0], photo.height as f32 / FRAME[1]];
    let mut out_rect = [0, 0, photo.width, photo.height];
    let mut out_size = None;
    let mut skipped = Vec::new();
    for layer in layers {
        let at = pixel_rect(layer.rect, scale, limit);
        match layer.op.as_str() {
            "crop" => out_rect = at,
            "texture" => match sources.texture(&layer.texture) {
                Some(image) => draw_image(&mut canvas, &image, at, layer.color),
                None => skipped.push(format!("texture {}", layer.texture)),
            },
            "team_logo" => match sources.team_logo() {
                Some(image) => draw_image(&mut canvas, &image, at, layer.color),
                None => skipped.push("team_logo".into()),
            },
            "rect" => {
                for y in at[1]..at[3] {
                    for x in at[0]..at[2] {
                        canvas.blend(x, y, layer.color);
                    }
                }
            }
            "output_size" => out_size = Some([layer.rect[2].max(1.0) as u32, layer.rect[3].max(1.0) as u32]),
            other => skipped.push(other.to_string()),
        }
    }
    let [x0, y0, x1, y1] = out_rect;
    let (cw, ch) = (x1.saturating_sub(x0).max(1), y1.saturating_sub(y0).max(1));
    let [w, h] = out_size.unwrap_or([cw, ch]);
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let sy = (y0 + y * ch / h).min(photo.height.saturating_sub(1));
        for x in 0..w {
            let sx = (x0 + x * cw / w).min(photo.width.saturating_sub(1));
            data.extend_from_slice(&canvas.px(sx, sy));
        }
    }
    Composed { image: Rgba { width: w, height: h, data }, skipped }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed(Option<Rgba>);
    impl Sources for Fixed {
        fn texture(&self, _: &str) -> Option<Rgba> {
            self.0.clone()
        }
        fn team_logo(&self) -> Option<Rgba> {
            None
        }
    }
    fn layer(op: &str, rect: [f32; 4], color: [f32; 4]) -> Layer {
        Layer { op: op.into(), rect, color, ..Default::default() }
    }
    fn solid(width: u32, height: u32, p: [u8; 4]) -> Rgba {
        Rgba { width, height, data: p.repeat((width * height) as usize) }
    }

    #[test]
    fn a_single_page_crops_to_its_window_and_draws_its_page_over_it() {
        // magazine_singlepage_*: op 1 crop 360,0 560x720, op 2 the page art over the same rect.
        let photo = solid(1280, 720, [10, 20, 30, 255]);
        let mut page = solid(2, 2, [0, 0, 0, 0]);
        page.data[0..4].copy_from_slice(&[255, 0, 0, 255]); // top-left opaque red, the rest see-through
        let got = compose(&photo, &[layer("crop", [360., 0., 560., 720.], [0.; 4]),
            layer("texture", [360., 0., 560., 720.], [1.; 4])], &Fixed(Some(page)));
        assert_eq!((got.image.width, got.image.height), (560, 720));
        assert_eq!(got.image.px(0, 0), [255, 0, 0, 255], "the page's opaque part covers the photo");
        assert_eq!(got.image.px(559, 719), [10, 20, 30, 255], "the window shows the photo");
        assert!(got.skipped.is_empty());
    }

    #[test]
    fn rects_scale_with_the_photo_and_fill_their_color() {
        // billboard: op 3 white strip 0,553 1280x105 on a 640x360 photo lands at y 276..329.
        let photo = solid(640, 360, [0, 0, 0, 255]);
        let got = compose(&photo, &[layer("rect", [0., 553., 1280., 105.], [1., 1., 1., 1.])], &Fixed(None));
        assert_eq!(got.image.px(10, 300), [255, 255, 255, 255]);
        assert_eq!(got.image.px(10, 200), [0, 0, 0, 255]);
    }

    #[test]
    fn missing_sources_and_text_layers_are_reported_not_drawn() {
        let photo = solid(4, 4, [1, 2, 3, 255]);
        let got = compose(&photo, &[layer("texture", [0., 0., 1280., 720.], [1.; 4]),
            layer("team_name", [0., 0., 10., 10.], [1.; 4]), layer("output_size", [0., 0., 2., 2.], [0.; 4])], &Fixed(None));
        assert_eq!(got.skipped.len(), 2);
        assert_eq!((got.image.width, got.image.height), (2, 2));
        assert_eq!(got.image.px(1, 1), [1, 2, 3, 255]);
    }
}
