use super::*;
use serde_json::json;

fn glb(path: &Path, points: &[[f32; 3]], faces: &[[u16; 3]], image: Option<&str>) {
    let mut data: Vec<u8> = points.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
    data.extend(faces.iter().flatten().flat_map(|v| v.to_le_bytes()));
    data.resize(data.len().next_multiple_of(4), 0);
    let split = points.len() * 12;
    let edge = |f: fn(f32, f32) -> f32| -> Vec<f32> { (0..3).map(|i| points.iter().map(|p| p[i]).reduce(f).unwrap()).collect() };
    let mut scene = json!({
        "asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}], "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": points.len(), "type": "VEC3", "min": edge(f32::min), "max": edge(f32::max)},
            {"bufferView": 1, "componentType": 5123, "count": faces.len() * 3, "type": "SCALAR"}],
        "bufferViews": [{"buffer": 0, "byteLength": split}, {"buffer": 0, "byteOffset": split, "byteLength": faces.len() * 6}],
        "buffers": [{"byteLength": data.len()}]});
    if let Some(uri) = image {
        scene["images"] = json!([{"uri": uri}]);
    }
    let mut text = scene.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let mut out = b"glTF".to_vec();
    out.extend(2u32.to_le_bytes());
    out.extend((28 + text.len() as u32 + data.len() as u32).to_le_bytes());
    for (kind, part) in [(0x4E4F_534Au32, &text), (0x004E_4942, &data)] {
        out.extend((part.len() as u32).to_le_bytes());
        out.extend(kind.to_le_bytes());
        out.extend(part);
    }
    std::fs::write(path, out).unwrap();
}

fn starter() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let made = crate::starter::make(dir.path(), "My First Mod", "Someone \"Ace\"", "skate3").unwrap();
    (dir, made)
}

fn has(lines: &[String], word: &str) -> bool {
    lines.iter().any(|l| l.contains(word))
}

#[test]
fn a_new_mod_and_our_examples_have_no_mistakes() {
    let (_dir, made) = starter();
    assert_eq!(check(&made), Report::default());
    let manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(made.join("mod.json")).unwrap()).unwrap();
    assert_eq!((&manifest["id"], &manifest["author"]), (&json!("mymods.myfirstmod"), &json!("Someone \"Ace\"")));
    let mods = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mods");
    for name in ["BetterCarsExample", "CustomBoardsExample", "CustomPropsExample"] {
        assert_eq!(check(&mods.join(name)), Report::default(), "{name}");
    }
}

#[test]
fn names_that_do_not_work_as_a_folder_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["", "9 lives", "a/b", "a\"b", "..", "dots."] {
        assert!(crate::starter::make(dir.path(), name, "", "skate3").is_err(), "{name}");
    }
    crate::starter::make(dir.path(), "Twice", "", "skate3").unwrap();
    assert!(crate::starter::make(dir.path(), "Twice", "", "skate3").unwrap_err().contains("already exists"));
}

#[test]
fn a_broken_manifest_or_script_is_a_problem() {
    let (_dir, made) = starter();
    std::fs::write(made.join("main.lua"), "return {").unwrap();
    assert_eq!(check(&made).problems.len(), 1);
    std::fs::write(made.join("mod.json"), "{").unwrap();
    assert_eq!(check(&made).problems.len(), 1);
    std::fs::remove_file(made.join("mod.json")).unwrap();
    assert_eq!(check(&made).problems.len(), 1);
}

#[test]
fn an_upright_front_edge_of_a_slope_is_found() {
    let (_dir, made) = starter();
    let ramp = [[-1., 0., 0.], [1., 0., 0.], [-1., 0.02, 0.], [1., 0.02, 0.], [-1., 0.5, 2.], [1., 0.5, 2.]];
    let faces = [[0, 1, 2], [1, 3, 2], [2, 3, 4], [3, 5, 4]];
    glb(&made.join("ramp_solid.glb"), &ramp, &faces, None);
    let report = check(&made);
    assert!(report.problems.is_empty() && has(&report.hints, "20 mm"), "{report:?}");
    glb(&made.join("ramp_solid.glb"), &ramp.map(|[x, y, z]| [x, y - 0.02, z]), &faces, None);
    assert_eq!(check(&made), Report::default());
}

#[test]
fn broken_files_and_wrong_names_are_found() {
    let (_dir, made) = starter();
    std::fs::write(made.join("a.glb"), b"nope").unwrap();
    glb(&made.join("b.glb"), &[[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]], &[[0, 1, 2]], Some("paint.png"));
    image::RgbImage::new(5000, 4).save(made.join("wide.png")).unwrap();
    image::RgbImage::new(8, 8).save_with_format(made.join("photo.png"), image::ImageFormat::Jpeg).unwrap();
    std::fs::write(made.join("main.lua"), "local a, b = \"Wide.png\", 'gone.wav' -- \"old.png\"\n--[[ \"older.png\" ]]\nreturn {}\n").unwrap();
    let report = check(&made);
    assert_eq!((report.problems.len(), report.hints.len()), (4, 2), "{report:?}");
    for word in ["a.glb is not a GLB", "paint.png", "5000 x 4", "really a JPEG"] {
        assert!(has(&report.problems, word), "{word}: {report:?}");
    }
    assert!(has(&report.hints, "called wide.png") && has(&report.hints, "names gone.wav"), "{report:?}");
}

#[test]
fn lua_texts_skip_comments_and_long_brackets() {
    let script = "a = 'x\\'y' -- 'no'\nb = [==[ 'no' ]] ]==] .. \"z -- z\" --[=[ 'no'\n'no' ]=] c = \"é\"";
    assert_eq!(lua_texts(script), ["x\\'y", "z -- z", "é"]);
    assert_eq!(lua_texts("a = \"open\\"), ["open\\"]);
}
