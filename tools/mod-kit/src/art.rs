//! Pictures for boards: one upright picture, or a GIF / folder of pictures as a sheet of frames.
use image::codecs::gif::GifDecoder;
use image::imageops::{self, FilterType};
use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageReader, RgbaImage};
use std::path::{Path, PathBuf};

/// crates/skate-game/src/modding/board.rs
pub const MAX_SIDE: u32 = 4096;
pub const MAX_BYTES: u64 = 16 * 1024 * 1024;
const MAX_CELLS: u32 = skate_mods::board::MAX_SHEET_SIDE;
/// The deck's width and length in meters.
const DECK: (f32, f32) = (0.224, 0.902);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Area {
    /// Underneath.
    Graphic,
    /// The top.
    Grip,
}

impl Area {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "graphic" => Some(Self::Graphic),
            "grip" => Some(Self::Grip),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Graphic => "graphic",
            Self::Grip => "grip",
        }
    }

    /// From nose up to the way the deck lays its pictures out.
    fn turn(self, picture: &RgbaImage) -> RgbaImage {
        match self {
            Self::Graphic => imageops::rotate270(picture),
            Self::Grip => imageops::rotate90(picture),
        }
    }
}

pub struct SheetOptions {
    pub area: Option<Area>,
    /// Share of the deck's width, 0 to 1.
    pub size: f32,
    /// 0 at the nose, 1 at the tail.
    pub along: f32,
    pub frames: usize,
    pub fps: Option<f32>,
    pub max_side: u32,
}

impl Default for SheetOptions {
    fn default() -> Self {
        Self { area: None, size: 0.8, along: 0.5, frames: 128, fps: None, max_side: MAX_SIDE }
    }
}

impl SheetOptions {
    fn check(&self) -> Result<(), String> {
        let max = skate_mods::board::MAX_FPS;
        if !(self.size > 0.0 && self.size <= 1.0) || !(0.0..=1.0).contains(&self.along) {
            return Err("The size and the place along the board go from 0 to 1.".into());
        }
        if self.frames == 0 || self.max_side == 0 || self.fps.is_some_and(|f| !(f > 0.0 && f <= max)) {
            return Err(format!("Frames and size must be above 0, and the speed at most {max} frames a second."));
        }
        Ok(())
    }
}

fn open(path: &Path) -> Result<RgbaImage, String> {
    let say = |e: String| format!("{} cannot be opened: {e}", path.display());
    let reader = ImageReader::open(path).and_then(|r| r.with_guessed_format()).map_err(|e| say(e.to_string()))?;
    let mut decoder = reader.into_decoder().map_err(|e| say(e.to_string()))?;
    let turned = decoder.orientation().map_err(|e| say(e.to_string()))?;
    let mut picture = DynamicImage::from_decoder(decoder).map_err(|e| say(e.to_string()))?;
    picture.apply_orientation(turned);
    Ok(picture.into_rgba8())
}

pub fn is_picture(path: &Path) -> bool {
    path.extension().is_some_and(|e| ["png", "jpg", "jpeg", "webp"].iter().any(|k| e.eq_ignore_ascii_case(k)))
}

/// Which of `count` frames stay when at most `limit` may, evenly spread.
fn kept(count: usize, limit: usize) -> Vec<usize> {
    let n = count.min(limit);
    (0..n).map(|i| i * count / n).collect()
}

/// The frames, thinned to `limit`, and the seconds the whole loop takes.
fn frames_of(source: &Path, limit: usize) -> Result<(Vec<RgbaImage>, Option<f32>), String> {
    let (frames, seconds) = if source.is_dir() {
        let mut files: Vec<PathBuf> = std::fs::read_dir(source)
            .map_err(|e| e.to_string())?
            .filter_map(|f| f.ok().map(|f| f.path()))
            .filter(|p| is_picture(p))
            .collect();
        files.sort_by(|a, b| natural(a).cmp(&natural(b)));
        if files.is_empty() {
            return Err(format!("{} has no pictures in it.", source.display()));
        }
        let kept = kept(files.len(), limit);
        (kept.into_iter().map(|i| open(&files[i])).collect::<Result<Vec<_>, _>>()?, None)
    } else if source.extension().is_some_and(|e| e.eq_ignore_ascii_case("gif")) {
        let file = std::fs::File::open(source).map_err(|e| e.to_string())?;
        let decoder = GifDecoder::new(std::io::BufReader::new(file)).map_err(|e| e.to_string())?;
        let mut seconds = 0.0;
        let mut all = Vec::new();
        for frame in decoder.into_frames() {
            let frame = frame.map_err(|e| e.to_string())?;
            let (n, d) = frame.delay().numer_denom_ms();
            seconds += if n == 0 { 0.1 } else { n as f32 / d as f32 / 1000.0 };
            all.push(Some(frame.into_buffer()));
        }
        let kept = kept(all.len(), limit);
        (kept.into_iter().filter_map(|i| all[i].take()).collect(), Some(seconds))
    } else {
        (vec![open(source)?], None)
    };
    if frames.windows(2).any(|f| f[0].dimensions() != f[1].dimensions()) {
        return Err("All pictures must have the same size.".into());
    }
    if frames.is_empty() {
        return Err("There are no frames in it.".into());
    }
    Ok((frames, seconds))
}

/// Sorts `frame2` before `frame10`.
fn natural(path: &Path) -> Vec<(u64, String)> {
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let mut out = vec![(0, String::new())];
    let mut digits = String::new();
    for c in name.chars().chain(Some('\0')) {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        if !digits.is_empty() {
            out.push((digits.parse().unwrap_or(u64::MAX), String::new()));
            digits.clear();
        }
        out.last_mut().expect("starts with one").1.push(c);
    }
    out
}

/// Columns, rows and frame size that keep each frame largest.
fn grid(count: u32, size: (u32, u32), max_side: u32) -> Result<(u32, u32, (u32, u32)), String> {
    let mut best: Option<((u64, i64), u32, u32, (u32, u32))> = None;
    for columns in 1..=count.min(MAX_CELLS) {
        let rows = count.div_ceil(columns);
        if rows > MAX_CELLS {
            continue;
        }
        let fit = |cells: u32, side: u32| f64::from(max_side) / f64::from(cells) / f64::from(side);
        let scale = fit(columns, size.0).min(fit(rows, size.1)).min(1.0);
        let cell = (((f64::from(size.0) * scale) as u32).max(1), ((f64::from(size.1) * scale) as u32).max(1));
        let key = (u64::from(cell.0) * u64::from(cell.1), -i64::from(columns * rows));
        if best.is_none_or(|b| key > b.0) {
            best = Some((key, columns, rows, cell));
        }
    }
    best.map(|(_, c, r, cell)| (c, r, cell)).ok_or_else(|| format!("{count} frames are too many for one sheet."))
}

/// Resizes with clear parts kept from bleeding their hidden color into the edges.
fn resize(picture: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    if picture.dimensions() == (width, height) {
        return picture.clone();
    }
    // `imageops::resize` keeps float channels within 0 to 1.
    let mut premultiplied = image::Rgba32FImage::new(picture.width(), picture.height());
    for (out, p) in premultiplied.pixels_mut().zip(picture.pixels()) {
        let a = f32::from(p[3]) / 255.0;
        *out = image::Rgba([0, 1, 2, 3].map(|i| if i == 3 { a } else { f32::from(p[i]) / 255.0 * a }));
    }
    let small = imageops::resize(&premultiplied, width, height, FilterType::Lanczos3);
    let mut out = RgbaImage::new(width, height);
    for (out, p) in out.pixels_mut().zip(small.pixels()) {
        let a = p[3].clamp(0.0, 1.0);
        let color = |v: f32| if a > 0.0 { (v / a * 255.0).round().clamp(0.0, 255.0) as u8 } else { 0 };
        *out = image::Rgba([color(p[0]), color(p[1]), color(p[2]), (a * 255.0).round() as u8]);
    }
    out
}

fn deck_width(length: u32) -> u32 {
    (length as f32 * DECK.0 / DECK.1).round() as u32
}

/// An upright picture on an empty deck area.
fn on_deck(picture: &RgbaImage, area: Area, size: f32, along: f32, length: u32) -> RgbaImage {
    let width = deck_width(length);
    let (w, h) = (picture.width() as f32, picture.height() as f32);
    let scale = (width as f32 * size / w).min(length as f32 / h);
    let art = resize(picture, ((w * scale).round() as u32).max(1), ((h * scale).round() as u32).max(1));
    let mut deck = RgbaImage::new(width, length);
    let y = (length.saturating_sub(art.height()) as f32 * along).round() as i64;
    imageops::overlay(&mut deck, &art, i64::from(width.saturating_sub(art.width()) / 2), y);
    area.turn(&deck)
}

fn save(picture: &RgbaImage, out: &Path) -> Result<(), String> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let mut bytes = Vec::new();
    picture
        .write_with_encoder(PngEncoder::new_with_quality(&mut bytes, CompressionType::Best, FilterType::Adaptive))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(format!(
            "The picture came out at {} MB and the game takes {}. Use fewer frames or a smaller size.",
            bytes.len() / 1024 / 1024,
            MAX_BYTES / 1024 / 1024
        ));
    }
    std::fs::write(out, bytes).map_err(|e| format!("{} cannot be written: {e}", out.display()))
}

fn file_name(out: &Path) -> String {
    out.file_name().unwrap_or_default().to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"")
}

/// `name_suffix.png` beside the source.
pub fn beside(source: &Path, suffix: &str) -> PathBuf {
    let stem = source.file_stem().unwrap_or_default().to_string_lossy();
    source.with_file_name(format!("{stem}_{suffix}.png"))
}

/// Crops an upright picture to the deck. Returns the Lua value for `main.lua`.
pub fn deck(source: &Path, out: &Path, area: Area) -> Result<String, String> {
    const LENGTH: u32 = 2048;
    let art = open(source)?;
    let (w, h) = (art.width() as f32, art.height() as f32);
    let width = deck_width(LENGTH);
    let scale = (width as f32 / w).max(LENGTH as f32 / h);
    let part = ((width as f32 / scale).round().min(w) as u32, (LENGTH as f32 / scale).round().min(h) as u32);
    let part = (part.0.max(1), part.1.max(1));
    let cut = imageops::crop_imm(&art, (art.width() - part.0) / 2, (art.height() - part.1) / 2, part.0, part.1).to_image();
    save(&area.turn(&resize(&cut, width, LENGTH)), out)?;
    Ok(format!("{{ picture = \"{}\" }}", file_name(out)))
}

/// How a sheet plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Play {
    pub columns: u32,
    pub rows: u32,
    pub frames: u32,
    pub fps: f32,
}

pub struct Sheet {
    pub size: (u32, u32),
    pub play: Play,
    /// The Lua value for `main.lua`.
    pub lua: String,
}

pub fn sheet(source: &Path, out: &Path, options: &SheetOptions) -> Result<Sheet, String> {
    options.check()?;
    let (mut frames, seconds) = frames_of(source, options.frames.min((MAX_CELLS * MAX_CELLS) as usize))?;
    if let Some(area) = options.area {
        for frame in &mut frames {
            *frame = on_deck(frame, area, options.size, options.along, 1024);
        }
    }
    let count = frames.len() as u32;
    let (columns, rows, cell) = grid(count, frames[0].dimensions(), options.max_side.min(MAX_SIDE))?;
    let mut all = RgbaImage::new(columns * cell.0, rows * cell.1);
    for (i, frame) in (0u32..).zip(&frames) {
        let at = (i % columns * cell.0, i / columns * cell.1);
        imageops::replace(&mut all, &resize(frame, cell.0, cell.1), i64::from(at.0), i64::from(at.1));
    }
    save(&all, out)?;
    let fps = options.fps.or(seconds.filter(|s| *s > 0.0).map(|s| count as f32 / s)).unwrap_or(12.0).min(skate_mods::board::MAX_FPS);
    let fps = (fps * 100.0).round() / 100.0;
    let lua = format!("{{ picture = \"{}\", columns = {columns}, rows = {rows}, frames = {count}, fps = {fps} }}", file_name(out));
    Ok(Sheet { size: all.dimensions(), play: Play { columns, rows, frames: count, fps }, lua })
}

#[cfg(test)]
#[path = "art_tests.rs"]
mod tests;
