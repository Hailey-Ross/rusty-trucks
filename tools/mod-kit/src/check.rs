//! Finds the mistakes in a mod folder or ZIP that the game would refuse or show wrong. The rules of `mod.json`, the
//! script and `audio.json` are the game's own (`skate_mods`).
use crate::art;
use skate_dynamics::ModelColliderOptions;
use skate_mods::model::{ModelGeometry, read_geometry_file};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

const MAX_MODEL_BYTES: u64 = 64 * 1024 * 1024;
/// How far the ground may be from 0 and still count as the ground, and how tall a front edge is a curb, in meters.
const GROUND: f32 = 0.002;
const CURB: std::ops::RangeInclusive<f32> = 0.002..=0.06;

#[derive(Default, Debug, PartialEq)]
pub struct Report {
    /// Something will not work.
    pub problems: Vec<String>,
    /// Worth a look.
    pub hints: Vec<String>,
}

pub fn check(package: &Path) -> Report {
    let mut report = Report::default();
    let root = match skate_mods::validate_package_content_at(package) {
        Ok((_, _, root)) => Some(root),
        Err(e) => {
            report.problems.push(e);
            None
        }
    };
    let folder = match &root {
        Some(root) => root.as_path(),
        None if package.is_dir() => package,
        None => return report,
    };
    let mut files = Vec::new();
    walk(folder, 0, &mut files);
    files.sort();
    let named: Vec<(String, &PathBuf)> = files.iter().map(|f| (relative(folder, f), f)).collect();
    for (name, file) in &named {
        let kind = file.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        match kind.as_str() {
            "glb" => model(name, file, &mut report),
            "png" | "jpg" | "jpeg" => picture(name, file, &kind, &mut report),
            _ => {}
        }
    }
    let names: BTreeSet<&str> = named.iter().map(|(n, _)| n.as_str()).collect();
    for (script, file) in named.iter().filter(|(n, _)| n.to_lowercase().ends_with(".lua")) {
        if let Ok(text) = std::fs::read_to_string(file) {
            missing_files(script, &text, &names, &mut report);
        }
    }
    report
}

fn walk(folder: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() && depth < 16 {
            walk(&entry.path(), depth + 1, out);
        } else if kind.is_file() {
            out.push(entry.path());
        }
    }
}

fn relative(root: &Path, file: &Path) -> String {
    file.strip_prefix(root).unwrap_or(file).to_string_lossy().replace('\\', "/")
}

fn picture(name: &str, file: &Path, kind: &str, report: &mut Report) {
    let read = image::ImageReader::open(file).and_then(|r| r.with_guessed_format());
    let format = read.as_ref().ok().and_then(|r| r.format());
    let wanted = if kind == "png" { image::ImageFormat::Png } else { image::ImageFormat::Jpeg };
    match format {
        Some(f) if f != wanted => report.problems.push(format!("{name} is really a {} file. Save it as {}.", label(f), label(wanted))),
        Some(_) => {}
        None => return report.problems.push(format!("{name} is not a picture that can be opened.")),
    }
    match read.map_err(|e| e.to_string()).and_then(|r| r.into_dimensions().map_err(|e| e.to_string())) {
        Ok((w, h)) if w.max(h) > art::MAX_SIDE => {
            report.problems.push(format!("{name} is {w} x {h}. The longest side can be {}.", art::MAX_SIDE));
        }
        Ok(_) => {}
        Err(_) => report.problems.push(format!("{name} is damaged. Save it again.")),
    }
    if std::fs::metadata(file).is_ok_and(|m| m.len() > art::MAX_BYTES) {
        report.problems.push(format!("{name} is over {} MB.", art::MAX_BYTES / 1024 / 1024));
    }
}

fn label(format: image::ImageFormat) -> String {
    format.extensions_str().first().map_or("different".into(), |e| if *e == "jpg" { "JPEG".into() } else { e.to_uppercase() })
}

fn model(name: &str, file: &Path, report: &mut Report) {
    if std::fs::metadata(file).is_ok_and(|m| m.len() > MAX_MODEL_BYTES) {
        return report.problems.push(format!("{name} is over {} MB.", MAX_MODEL_BYTES / 1024 / 1024));
    }
    let gltf = match std::fs::read(file).map_err(|e| e.to_string()).and_then(|b| gltf::Gltf::from_slice(&b).map_err(|e| e.to_string())) {
        Ok(gltf) => gltf,
        Err(e) => return report.problems.push(format!("{name} is not a GLB the game can read ({e}). Export it again.")),
    };
    let outside = gltf
        .buffers()
        .filter_map(|b| match b.source() {
            gltf::buffer::Source::Uri(uri) => Some(uri.to_owned()),
            gltf::buffer::Source::Bin => None,
        })
        .chain(gltf.images().filter_map(|i| match i.source() {
            gltf::image::Source::Uri { uri, .. } => Some(uri.to_owned()),
            gltf::image::Source::View { .. } => None,
        }))
        .next();
    if let Some(uri) = outside {
        let uri: String = uri.chars().take(40).collect();
        return report.problems.push(format!("{name} needs another file ({uri}). Export it with everything inside."));
    }
    // Only a model to ride on (`<name>_solid.glb`) goes through the game's collision reader.
    if !name.to_lowercase().ends_with("_solid.glb") {
        return;
    }
    match read_geometry_file(file, "", &ModelColliderOptions::default()) {
        Err(e) => report.problems.push(format!("{name} cannot be ridden on: {e}.")),
        Ok(geometry) => {
            if let Some(height) = curb(&geometry) {
                report.hints.push(format!(
                    "{name} has an upright edge {:.0} mm tall where the slope meets the ground. It stops the wheels like a curb. Start the slope a few millimeters under the ground instead.",
                    height * 1000.0
                ));
            }
            let size = (0..3)
                .map(|i| {
                    let along = geometry.vertices.iter().map(|v| v[i]);
                    along.clone().fold(f32::MIN, f32::max) - along.fold(f32::MAX, f32::min)
                })
                .fold(0.0, f32::max);
            if !(0.05..=200.0).contains(&size) {
                report.hints.push(format!("{name} is {size:.3} m long. Models are in meters: check the scale."));
            }
        }
    }
}

/// The tallest flat front edge at the ground that leads onto a slope.
fn curb(geometry: &ModelGeometry) -> Option<f32> {
    let key = |i: u32| geometry.vertices[i as usize].map(|v| (v * 10_000.0).round() as i64);
    let edge = |a: u32, b: u32| {
        let (a, b) = (key(a), key(b));
        if a <= b { (a, b) } else { (b, a) }
    };
    let mut slopes = BTreeSet::new();
    let mut fronts = Vec::new();
    for &[a, b, c] in &geometry.triangles {
        let p = [a, b, c].map(|i| geometry.vertices[i as usize]);
        let u: [f32; 3] = std::array::from_fn(|i| p[1][i] - p[0][i]);
        let v: [f32; 3] = std::array::from_fn(|i| p[2][i] - p[0][i]);
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let length = n.iter().map(|k| k * k).sum::<f32>().sqrt();
        if length < 1e-9 {
            continue;
        }
        let up = n[1].abs() / length;
        let edges = [(a, b), (b, c), (c, a)];
        if up > 0.5 {
            slopes.extend(edges.map(|(a, b)| edge(a, b)));
        } else if up < 0.17 && p.iter().any(|p| p[1] < GROUND) {
            for (a, b) in edges {
                let (ya, yb) = (geometry.vertices[a as usize][1], geometry.vertices[b as usize][1]);
                if ya > *CURB.start() && ya <= *CURB.end() && (ya - yb).abs() < 0.0005 {
                    fronts.push((edge(a, b), ya));
                }
            }
        }
    }
    fronts.into_iter().filter(|(e, _)| slopes.contains(e)).map(|(_, y)| y).reduce(f32::max)
}

/// The texts in a Lua script; comments left out.
fn lua_texts(script: &str) -> Vec<String> {
    let bytes = script.as_bytes();
    // `[[` or `[=[`: how many `=`, when `at` opens a long bracket.
    let long = |at: usize| {
        let level = bytes.get(at + 1..)?.iter().take_while(|b| **b == b'=').count();
        (bytes.get(at) == Some(&b'[') && bytes.get(at + 1 + level) == Some(&b'[')).then_some(level)
    };
    let close = |from: usize, level: usize| {
        let end = format!("]{}]", "=".repeat(level));
        script.get(from..).and_then(|rest| rest.find(&end)).map_or(bytes.len(), |i| from + i + end.len())
    };
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'-' if bytes.get(at + 1) == Some(&b'-') => {
                at = match long(at + 2) {
                    Some(level) => close(at + 4 + level, level),
                    None => script[at..].find('\n').map_or(bytes.len(), |i| at + i),
                };
            }
            b'[' if long(at).is_some() => {
                let level = long(at).unwrap_or(0);
                at = close(at + 2 + level, level);
            }
            quote @ (b'"' | b'\'') => {
                let start = at + 1;
                at = start;
                while at < bytes.len() && bytes[at] != quote && bytes[at] != b'\n' {
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
                if let Some(text) = script.get(start..at.min(bytes.len())) {
                    out.push(text.to_owned());
                }
                at += 1;
            }
            _ => at += 1,
        }
    }
    out
}

/// Files a script names that are not in the package. A name put together from pieces cannot be seen.
fn missing_files(script: &str, text: &str, names: &BTreeSet<&str>, report: &mut Report) {
    let last = |n: &str| n.rsplit('/').next().unwrap_or(n).to_owned();
    let short: BTreeSet<String> = names.iter().map(|n| last(n)).collect();
    let mut lower: HashMap<String, &str> = HashMap::new();
    for name in names {
        lower.insert(last(name).to_lowercase(), name);
        lower.insert(name.to_lowercase(), name);
    }
    let mut seen = BTreeMap::new();
    for text in lua_texts(text) {
        let whole = text.rsplit("://").next().unwrap_or(&text);
        let is_file = whole.rsplit_once('.').is_some_and(|(stem, kind)| {
            ["png", "jpg", "jpeg", "glb", "wav", "lua"].contains(&kind.to_lowercase().as_str())
                && !stem.is_empty()
                && stem.chars().all(|c| c.is_alphanumeric() || "_-./ ".contains(c))
        });
        if !is_file || whole.starts_with(['.', '_', '/', ' ']) || names.contains(whole) || short.contains(whole) {
            continue;
        }
        seen.entry(whole.to_owned()).or_insert(lower.get(&whole.to_lowercase()).copied());
    }
    for (name, other) in seen {
        report.hints.push(match other {
            Some(other) => format!("{script} names {name}, but the file is called {other}. Linux needs the same capital letters."),
            None => format!("{script} names {name}, which is not in the folder."),
        });
    }
}

#[cfg(test)]
#[path = "check_tests.rs"]
mod tests;
