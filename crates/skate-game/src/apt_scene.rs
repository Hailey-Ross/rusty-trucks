//! Retained movie traversal. All geometry and glyphs come from the owned APT.
//!
//! Shapes are the retail GEO units (pre-tessellated, one render type each; doc 31 "Milestone 4"):
//! `solid` units draw their unit color, `texture_clamped` / `texture_wrapped` units sample the
//! bitmap character the unit names (GEO unit +0x14 -> bitmap character -> texture resource) with
//! UVs from the unit's UV matrix (GEO unit +0x18, divided by the texture size at export). The
//! texture a unit draws with comes from a `ShapeSource`, so menus can resolve imported shapes and
//! mod-supplied bitmaps by stable id while the HUD keeps its own table.
use crate::{apt_movie::Movie, apt_vm::Vm};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Clone, Deserialize)]
pub struct Vertex {
    pub position: [f32; 2],
    /// Absent on solid units (no texture).
    #[serde(default)]
    pub uv: [f32; 2],
}
#[derive(Clone, Deserialize)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub rgba: String,
}
/// GEO unit render type (unit +0x00): 0 line, 1 solid, 2 texture clamped, 3 texture wrapped.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Fill {
    Line,
    Solid,
    #[default]
    TextureClamped,
    TextureWrapped,
}
impl Fill {
    pub fn textured(self) -> bool {
        matches!(self, Self::TextureClamped | Self::TextureWrapped)
    }
}
#[derive(Clone, Deserialize)]
pub struct Shape {
    /// None on solid / line units.
    #[serde(default)]
    pub texture: Option<Texture>,
    pub triangles: Vec<[Vertex; 3]>,
    pub color: [f32; 4],
    #[serde(default, rename = "render_type")]
    pub fill: Fill,
    /// Bitmap character the unit samples (GEO unit +0x14), in the movie that defines the shape.
    #[serde(default)]
    pub bitmap: Option<i32>,
}
pub type Shapes = BTreeMap<i32, Vec<Shape>>;
/// Where the scene finds a shape character's units and the texture each unit draws with.
pub trait ShapeSource {
    fn shape(&self, character: i32) -> Option<&[Shape]>;
    /// Texture key for a unit ("" = untextured); defaults to the exported retail RGBA payload.
    fn texture(&self, _character: i32, shape: &Shape) -> String {
        shape.texture.as_ref().map_or_else(String::new, |t| t.rgba.clone())
    }
    /// Retail unit color rule (825D5580: unit color * multiply + add as one color, skip at
    /// alpha <= 0). The HUD keeps its earlier `texel * multiply + add` until it is checked in game.
    fn retail_unit_colour(&self) -> bool {
        false
    }
}
impl ShapeSource for Shapes {
    fn shape(&self, character: i32) -> Option<&[Shape]> {
        self.get(&character).map(Vec::as_slice)
    }
}
pub struct Draw {
    /// Texture key ("" for solid units: draw the color only).
    pub texture: String,
    pub vertices: Vec<Vertex>,
    pub multiply: [f32; 4],
    pub add: [f32; 4],
    /// Shapes: the unit's render type (clamp or wrap addressing); text draws are `TextureClamped`.
    pub fill: Fill,
}
pub fn compose(a: [f32; 6], b: [f32; 6]) -> [f32; 6] {
    [
        a[0] * b[0] + a[2] * b[1],
        a[1] * b[0] + a[3] * b[1],
        a[0] * b[2] + a[2] * b[3],
        a[1] * b[2] + a[3] * b[3],
        a[0] * b[4] + a[2] * b[5] + a[4],
        a[1] * b[4] + a[3] * b[5] + a[5],
    ]
}
fn transform(m: [f32; 6], v: &Vertex) -> Vertex {
    Vertex {
        position: [
            m[0] * v.position[0] + m[2] * v.position[1] + m[4],
            m[1] * v.position[0] + m[3] * v.position[1] + m[5],
        ],
        uv: v.uv,
    }
}
pub fn draw(movie: &Movie, vm: &Vm, shapes: &dyn ShapeSource) -> Result<Vec<Draw>, String> {
    draw_from(movie, vm, shapes, IDENTITY, [1.; 4], [0.; 4])
}
pub const IDENTITY: [f32; 6] = [1., 0., 0., 1., 0., 0.];
/// Draws a movie whose root sits under `parent` (a movie loaded into a clip of another movie on the
/// front-end stage), with the parent's color transform.
pub fn draw_from(
    movie: &Movie,
    vm: &Vm,
    shapes: &dyn ShapeSource,
    parent: [f32; 6],
    multiply: [f32; 4],
    add: [f32; 4],
) -> Result<Vec<Draw>, String> {
    let mut draws = Vec::new();
    visit(movie, vm, shapes, movie.root, parent, multiply, add, &mut draws)?;
    Ok(draws)
}
fn visit(
    movie: &Movie,
    vm: &Vm,
    shapes: &dyn ShapeSource,
    id: usize,
    parent: [f32; 6],
    pm: [f32; 4],
    pa: [f32; 4],
    out: &mut Vec<Draw>,
) -> Result<(), String> {
    if !vm.get(id, "_visible").truth() {
        return Ok(());
    }
    let instance = &movie.instances[&id];
    let matrix = compose(parent, crate::apt_movie::clip_matrix(movie, vm, id));
    if matrix.iter().any(|x| !x.is_finite()) {
        return Err(format!(
            "Nonfinite HUD transform on character {} ({} _x {} _y {})",
            instance.character,
            instance.placement.as_ref().map_or("", |p| p.name.as_str()),
            vm.get(id, "_x").text(),
            vm.get(id, "_y").text()
        ));
    }
    let color = instance
        .placement
        .as_ref()
        .map_or([255, 255, 255, 255, 0, 0, 0, 0], |p| p.color);
    let rgba = [1, 2, 3, 0];
    let mut multiply = std::array::from_fn(|i| pm[i] * color[rgba[i]] as f32 / 255.);
    let mut add = std::array::from_fn(|i| pa[i] + pm[i] * color[4 + rgba[i]] as f32 / 255.);
    let alpha = (vm.get(id, "_alpha").number() as f32 / 100.).clamp(0., 1.);
    multiply[3] *= alpha;
    add[3] *= alpha;
    if multiply[3] <= 0. && add[3] <= 0. {
        return Ok(());
    }
    let character = &movie.characters[&instance.character];
    // Native components by `_type` (CustomButton: one quad with `prompt/<button>`); others draw nothing yet.
    if let crate::apt_vm::Value::Text(kind) = vm.get(id, "_type") {
        // Every retail button name resolves to the connected pad's glyph (prompt_glyphs); "Unknown" = an unused item.
        let button = vm.get(id, "_test").text();
        // ImageRenderComponent (research b258 section 3, retail 825E2028): the slot is the last run of decimal digits in
        // the clip's name (its Init renames it to the reserved index), below 40; the host resolves `slot/<n>` to the
        // slot's image, stretched over the placeholder (the Challenge Map never locks the aspect).
        let texture = match kind.as_str() {
            "CustomButton" if crate::prompt_glyphs::known(&button) => Some(format!("prompt/{button}")),
            "ImageRenderComponent" => last_digits(&vm.get(id, "_name").text())
                .filter(|slot| *slot < crate::image_renderer_host::SLOTS)
                .map(|slot| format!("{}{slot}", crate::image_renderer_host::SLOT_TEXTURE_PREFIX)),
            // SwatchRenderComponent (swatch_renderer: Init renames the clip to its SwatchRenderer_ReserveIndex slot): a
            // flat quad of the slot's color, resolved by the stage.
            "SwatchRenderComponent" => last_digits(&vm.get(id, "_name").text())
                .filter(|slot| *slot < crate::image_renderer_host::SWATCH_SLOTS)
                .map(|slot| format!("{}{slot}", crate::image_renderer_host::SWATCH_TEXTURE_PREFIX)),
            _ => None,
        };
        // MapRenderComponent (b262 / b263) and CustomTimeline (b403) placeholders carry the clip transform for the stage.
        if kind == "CustomTimeline" {
            let point = |x: f32, y: f32| transform(matrix, &Vertex { position: [x, y], uv: [0., 0.] });
            out.push(Draw { texture: REPLAY_TIMELINE.to_owned(), fill: Fill::TextureClamped, vertices: vec![point(0., 0.), point(1., 0.), point(0., 1.)], multiply, add });
        }
        if kind == "MapRenderComponent" {
            let point = |x: f32, y: f32| transform(matrix, &Vertex { position: [x, y], uv: [0., 0.] });
            out.push(Draw { texture: MAP_MARKERS.to_owned(), fill: Fill::TextureClamped, vertices: vec![point(0., 0.), point(1., 0.), point(0., 1.)], multiply, add });
        }
        if let Some(texture) = texture {
            if let Some(b) = movie.character_bounds(instance.character, 0) {
                let corner = |x: f32, y: f32, u: f32, v: f32| transform(matrix, &Vertex { position: [x, y], uv: [u, v] });
                let (a, bb, c, d) =
                    (corner(b[0], b[1], 0., 0.), corner(b[2], b[1], 1., 0.), corner(b[2], b[3], 1., 1.), corner(b[0], b[3], 0., 1.));
                out.push(Draw {
                    texture,
                    fill: Fill::TextureClamped,
                    vertices: vec![a.clone(), bb, c.clone(), a, c, d],
                    multiply,
                    add,
                });
            }
        }
        if !kind.is_empty() {
            return Ok(());
        }
    }
    if character.type_name == "shape" {
        for shape in shapes
            .shape(character.id)
            .ok_or("Missing original shape geometry")?
        {
            // Retail sub_825D5DC8 builds draw objects for unit types 1, 2 and 3 only.
            if shape.fill == Fill::Line {
                continue;
            }
            let (unit_multiply, unit_add) = if shapes.retail_unit_colour() {
                // Retail draw 825D5580: color = unit color * cxform multiply + add, one color
                // for the whole unit (TheSimpleDraw sub_82805368); nothing drawn when its alpha <= 0.
                let colour: [f32; 4] = std::array::from_fn(|i| shape.color[i].mul_add(multiply[i], add[i]));
                if colour[3] <= 0. {
                    continue;
                }
                (colour, [0.; 4])
            } else {
                (std::array::from_fn(|i| multiply[i] * shape.color[i]), add)
            };
            out.push(Draw {
                texture: shapes.texture(character.id, shape),
                fill: shape.fill,
                vertices: shape
                    .triangles
                    .iter()
                    .flatten()
                    .map(|v| transform(matrix, v))
                    .collect(),
                multiply: unit_multiply,
                add: unit_add,
            });
        }
    } else if let Some(text) = &character.text {
        let font = &movie.text_assets.fonts
            [&(text["font_id"].as_i64().ok_or("Invalid text font")? as i32)];
        // Native shadow text uses a black atlas pass followed by the sharp
        // futuraheavy glyphs translated +1 in text X (825D6B68/82CA1FD8).
        let passes = if let Some(foreground) = &font.foreground {
            vec![
                (font, true, 0.),
                (&**foreground, false, 1.),
            ]
        } else {
            vec![(font, false, 0.)]
        };
        let tags = vm.get(id, crate::apt_movie::BUTTON_TAGS).text();
        let tags: Vec<&str> = if tags.is_empty() { Vec::new() } else { tags.split('\n').collect() };
        let field_height = text["font_height"].as_f64().ok_or("Invalid text height")? as f32;
        let (cap, middle) = capital(font, field_height);
        for (pass, (font, shadow, advance_x)) in passes.into_iter().enumerate() {
            let mut tag = 0;
            let height = text["font_height"].as_f64().ok_or("Invalid text height")? as f32;
            let sx = font.scale[0] * height;
            let sy = font.scale[1] * height;
            let value = vm.get(id, "_displayText").text();
            let bounds = character.bounds.ok_or("Missing text bounds")?;
            let alignment = text["alignment"].as_u64().unwrap_or(0);
            let autosize = vm.get(id, "autoSize").text();
            let alignment = if autosize == "left" { 0 } else { alignment };
            // Word-wrapped fields break into lines (82CA14D0, 82CA2118); wrap flag from word_wrap (NOT RETAIL YET).
            let lines = if text["word_wrap"].as_bool() == Some(true) || vm.get(id, "wordWrap") == crate::apt_vm::Value::Bool(true) {
                font.wrap(&value, height, bounds[2] - bounds[0])
            } else {
                vec![value]
            };
            let mut vertices = Vec::new();
            for (row, value) in lines.iter().enumerate() {
            let width = font.width(value, height);
            // 82CA23B4: 1 right, 2 and 3 centered (factor 0.5 at 0x8209975C), else left.
            let mut x = bounds[0]
                + advance_x
                + font.offset[0] * sx
                + match alignment {
                    1 => bounds[2] - bounds[0] - width,
                    2 | 3 => (bounds[2] - bounds[0] - width) * 0.5,
                    _ => 0.,
                };
            let y = bounds[1] + font.offset[1] * sy + row as f32 * font.line_advance(height);
            let mut chars = value.chars().peekable();
            while let Some(c) = chars.next() {
                // An inline button tag (82808708): its `||` pair draws the icon and advances one icon cell.
                if c == '|' && tag < tags.len() && chars.peek() == Some(&'|') {
                    chars.next();
                    if pass == 0 && crate::prompt_glyphs::known(tags[tag]) {
                        out.push(button_icon(tags[tag], x, y + middle, cap, matrix, multiply[3]));
                    }
                    tag += 1;
                    x += (BUTTON_ICON_LEAD + BUTTON_ICON_SIZE + BUTTON_ICON_TRAIL) * cap;
                    continue;
                }
                if let Some(g) = font.glyph(c) {
                    let x0 = x + g.x_offset * sx;
                    let y0 = y + (font.ascent - g.y_offset) * sy;
                    let x1 = x0 + g.width * sx;
                    let y1 = y0 + g.height * sy;
                    let [u0, v0, u1, v1] = g.atlas_bounds;
                    let points = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
                    let uvs = [[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
                    for i in [0, 1, 2, 0, 2, 3] {
                        vertices.push(transform(
                            matrix,
                            &Vertex {
                                position: points[i],
                                uv: [
                                    uvs[i][0] / font.size[0] as f32,
                                    uvs[i][1] / font.size[1] as f32,
                                ],
                            },
                        ));
                    }
                    x = g.x_advance.mul_add(sx, x);
                }
            }
            }
            let argb = u32::from_str_radix(
                text["color_argb"]
                    .as_str()
                    .ok_or("Missing text color")?
                    .trim_start_matches('#'),
                16,
            )
            .map_err(|e| e.to_string())?;
            // Script `TextField.textColor` replaces the authored color (alpha kept); settings rows set it per state.
            let rgb = match vm.get(id, "textColor") {
                crate::apt_vm::Value::Undefined => argb & 0xFF_FFFF,
                v => crate::apt_vm::to_integer(&v) as u32 & 0xFF_FFFF,
            };
            let color = [
                ((rgb >> 16) & 255) as f32 / 255.,
                ((rgb >> 8) & 255) as f32 / 255.,
                (rgb & 255) as f32 / 255.,
                (argb >> 24) as f32 / 255.,
            ];
            if !vertices.is_empty() {
                out.push(Draw {
                    texture: font.texture.clone(),
                    fill: Fill::TextureClamped,
                    vertices,
                    multiply: std::array::from_fn(|i| {
                        if shadow && i < 3 {
                            0.
                        } else {
                            multiply[i] * color[i]
                        }
                    }),
                    add,
                });
            }
        }
    }
    // A mask covers the depths up to its clip depth.
    let mut mask: Option<(i32, Vec<[[f32; 2]; 3]>)> = None;
    for (&depth, &child) in &instance.children {
        if mask.as_ref().is_some_and(|(last, _)| depth > *last) {
            mask = None;
        }
        let covers = movie.instances.get(&child).and_then(|i| i.placement.as_ref()).map_or(-1, |p| p.clip_depth);
        if movie.masks && covers >= 0 {
            let mut shape = Vec::new();
            visit(movie, vm, shapes, child, matrix, [1.; 4], [0.; 4], &mut shape)?;
            let triangles = shape.iter().flat_map(|d| d.vertices.chunks_exact(3)).map(|t| [t[0].position, t[1].position, t[2].position]);
            mask = Some((covers, triangles.collect()));
            continue;
        }
        let Some((_, triangles)) = &mask else {
            visit(movie, vm, shapes, child, matrix, multiply, add, out)?;
            continue;
        };
        let mut masked = Vec::new();
        visit(movie, vm, shapes, child, matrix, multiply, add, &mut masked)?;
        out.extend(masked.into_iter().filter_map(|mut draw| {
            draw.vertices = draw.vertices.chunks_exact(3).flat_map(|t| triangles.iter().flat_map(move |m| cut(t, m))).collect();
            (!draw.vertices.is_empty()).then_some(draw)
        }));
    }
    Ok(())
}

/// The part of triangle `t` inside triangle `mask`, as triangles.
fn cut(t: &[Vertex], mask: &[[f32; 2]; 3]) -> Vec<Vertex> {
    let side = |a: [f32; 2], b: [f32; 2], p: [f32; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let turn = side(mask[0], mask[1], mask[2]);
    if turn == 0. {
        return Vec::new();
    }
    let mut kept = t.to_vec();
    for i in 0..3 {
        let inside = |v: &Vertex| side(mask[i], mask[(i + 1) % 3], v.position) * turn.signum();
        let all = std::mem::take(&mut kept);
        for (n, v) in all.iter().enumerate() {
            let next = &all[(n + 1) % all.len()];
            let (here, there) = (inside(v), inside(next));
            if here >= 0. {
                kept.push(v.clone());
            }
            if (here >= 0.) != (there >= 0.) {
                let at = here / (here - there);
                let mix = |a: [f32; 2], b: [f32; 2]| std::array::from_fn(|k| a[k] + (b[k] - a[k]) * at);
                kept.push(Vertex { position: mix(v.position, next.position), uv: mix(v.uv, next.uv) });
            }
        }
        if kept.len() < 3 {
            return Vec::new();
        }
    }
    (1..kept.len() - 1).flat_map(|i| [kept[0].clone(), kept[i].clone(), kept[i + 1].clone()]).collect()
}

/// Inline icon layout in units of the line's capital height, measured from the PS3 skip chyron (RPCS3 frame
/// 2026-11-16, `.local/research/rpcs3-new-profile-2026-11-16/skip-chyron-1080p.png`): space from the pen to the icon,
/// the icon's side, and the pen move after it. The frame's gaps (word to icon 0.90, icon to word 0.69) include the
/// space character the strings put around a tag (`<B:A> Skip`, our space = 0.82), hence the negative trail. NOT
/// RETAIL YET: retail's 82808E58 offsets and its button texture size are not decoded (b491).
const BUTTON_ICON_LEAD: f32 = 0.08;
const BUTTON_ICON_SIZE: f32 = 1.57;
const BUTTON_ICON_TRAIL: f32 = -0.13;

/// The capital height and middle inline icons are laid out from, the same in both passes: the sharp glyphs' X, as a
/// glow font's X includes its blur (39 units against 29). With it the pen moves retail's `48 x sx - 2`.
fn capital(font: &crate::apt_text::Font, height: f32) -> (f32, f32) {
    let font = font.foreground.as_deref().unwrap_or(font);
    let sy = font.scale[1] * height;
    font.glyph('X').map_or((font.ascent * 0.7 * sy, font.ascent * 0.5 * sy), |g| {
        (g.height * sy, (font.ascent - g.y_offset + g.height * 0.5) * sy)
    })
}

/// One inline button icon: white, centered on the line's middle `cy`. The field alpha on the icon is ours
/// (824FA608 not read).
fn button_icon(name: &str, x: f32, cy: f32, cap: f32, matrix: [f32; 6], alpha: f32) -> Draw {
    let (cx, h) = (x + (BUTTON_ICON_LEAD + BUTTON_ICON_SIZE * 0.5) * cap, BUTTON_ICON_SIZE * cap * 0.5);
    let corner = |px: f32, py: f32, u: f32, v: f32| transform(matrix, &Vertex { position: [px, py], uv: [u, v] });
    let (a, b, c, d) = (corner(cx - h, cy - h, 0., 0.), corner(cx + h, cy - h, 1., 0.), corner(cx + h, cy + h, 1., 1.), corner(cx - h, cy + h, 0., 1.));
    Draw {
        texture: format!("prompt/{name}"),
        fill: Fill::TextureClamped,
        vertices: vec![a.clone(), b, c.clone(), a, c, d],
        multiply: [1., 1., 1., alpha],
        add: [0.; 4],
    }
}

/// The last run of decimal digits in a clip name (`mRenderComponent7` -> 7), as retail 825E2028 reads the slot.
fn last_digits(name: &str) -> Option<usize> {
    let end = name.rfind(|c: char| c.is_ascii_digit())? + 1;
    let start = name[..end].rfind(|c: char| !c.is_ascii_digit()).map_or(0, |i| i + 1);
    name[start..end].parse().ok()
}

/// Texture key of the MapRenderComponent placeholder draw (three transformed points, expanded by the host).
pub(crate) const MAP_MARKERS: &str = "map-markers/";
/// The replay editor timeline placeholder (`CustomTimeline`), expanded by the stage from the replay screen's feed.
pub(crate) const REPLAY_TIMELINE: &str = "replay-timeline/";

#[cfg(test)]
mod mask_tests {
    use super::{Vertex, cut};

    fn triangle(p: [[f32; 2]; 3]) -> Vec<Vertex> {
        p.map(|position| Vertex { position, uv: [position[0] / 10., position[1] / 10.] }).to_vec()
    }
    fn area(v: &[Vertex]) -> f32 {
        v.chunks_exact(3).map(|t| {
            let [a, b, c] = [t[0].position, t[1].position, t[2].position];
            ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / 2.
        }).sum()
    }

    #[test]
    fn a_mask_keeps_what_lies_inside_it() {
        // A 10 by 10 square under a mask 4 wide, both in two triangles and turned either way.
        let square = [[[0., 0.], [10., 0.], [10., 10.]], [[0., 0.], [10., 10.], [0., 10.]]];
        let mask = [[[0., 0.], [4., 0.], [4., 10.]], [[0., 10.], [4., 10.], [0., 0.]]];
        let kept: Vec<Vertex> = square.iter().flat_map(|t| mask.iter().flat_map(|m| cut(&triangle(*t), m))).collect();
        assert!((area(&kept) - 40.).abs() < 1e-3, "{}", area(&kept));
        assert!(kept.iter().all(|v| v.position[0] <= 4.001 && (v.uv[0] - v.position[0] / 10.).abs() < 1e-5));
    }

    #[test]
    fn a_mask_without_width_or_elsewhere_keeps_nothing() {
        let t = triangle([[0., 0.], [10., 0.], [10., 10.]]);
        assert!(cut(&t, &[[0., 0.], [0., 0.], [0., 10.]]).is_empty());
        assert!(cut(&t, &[[20., 0.], [30., 0.], [30., 10.]]).is_empty());
    }
}

#[cfg(test)]
mod icon_tests {
    use crate::apt_text::{Font, Glyph};

    fn font(cap: f32, foreground: Option<Box<Font>>) -> Font {
        let x = Glyph { glyph_index: 0, width: 1., height: cap, x_offset: 0., y_offset: 30., x_advance: 20., atlas_bounds: [0.; 4] };
        Font {
            foreground, texture: String::new(), size: [1, 1], scale: [0.028; 2], offset: [0.; 2], ascent: 37., line_height: 50.,
            line_spacing: 1., glyphs: [('X' as u32, x)].into_iter().collect(),
        }
    }

    #[test]
    fn a_glow_texts_icon_is_sized_by_the_sharp_letters() {
        let sharp = super::capital(&font(29., None), 20.);
        assert_eq!(super::capital(&font(39., Some(Box::new(font(29., None)))), 20.), sharp);
        let pen = (super::BUTTON_ICON_LEAD + super::BUTTON_ICON_SIZE + super::BUTTON_ICON_TRAIL) * sharp.0;
        assert!((pen - (48. * 0.028 * 20. - 2.)).abs() < 0.3, "retail's pen move: {pen}");
    }
}
