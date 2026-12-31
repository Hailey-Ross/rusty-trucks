//! `sdk.board`: a mod's board files, checked before the look is taken (docs/hails-additions/58-custom-boards.md).
//! A map change keeps the board: it belongs to the player, not to the map.
use super::Mods;
use crate::board_look::{BoardFiles, BoardLook};
use bevy::prelude::*;
use skate_mods::board::{png_size, BoardOptions, AREAS, SLOTS};
use std::path::Path;

const MAX_PICTURE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_PICTURE_SIDE: u32 = 4096;
const MAX_MODEL_BYTES: u64 = 64 * 1024 * 1024;

pub(super) fn set(world: &mut World, mods: &Mods, owner: &str, options: Option<BoardOptions>) -> Result<(), String> {
    let Some(written) = options else {
        clear_owner(world, owner);
        return Ok(());
    };
    written.check()?;
    let mut board = world.get_resource_mut::<BoardLook>().ok_or("board: not available")?;
    if board.unchanged(owner, &written) {
        return Ok(());
    }
    let root = &mods.manager.packages.get(owner).ok_or("board: missing package")?.root;
    let (resolved, files) = resolve(root, &super::package_root(), &written, |key| board.has_picture(key))?;
    board.set(owner, written, resolved, files);
    Ok(())
}

pub(super) fn clear_owner(world: &mut World, owner: &str) {
    if let Some(mut board) = world.get_resource_mut::<BoardLook>() {
        board.clear_owner(owner);
    }
}

/// `mods://` path of a file in the mod's folder, and its bytes.
fn read(root: &Path, reader_root: &Path, field: &str, path: &str, limit: u64) -> Result<(String, Vec<u8>), String> {
    let failed = |e: String| format!("board {field}: \"{path}\": {e}");
    let bytes = skate_mods::read_bounded(root, path, limit).map_err(failed)?;
    let full = root.join(path).canonicalize().map_err(|e| failed(e.to_string()))?;
    let reader_root = reader_root.canonicalize().map_err(|e| failed(e.to_string()))?;
    let relative = full.strip_prefix(&reader_root).map_err(|_| failed("outside the mods folder".into()))?;
    Ok((format!("mods://{}", relative.to_string_lossy().replace('\\', "/")), bytes))
}

fn read_picture(root: &Path, reader_root: &Path, field: &str, path: &str) -> Result<(String, Vec<u8>, (u32, u32)), String> {
    let (asset, bytes) = read(root, reader_root, field, path, MAX_PICTURE_BYTES)?;
    let (width, height) = png_size(&bytes).ok_or_else(|| format!("board {field}: \"{path}\" is not a PNG"))?;
    if !(1..=MAX_PICTURE_SIDE).contains(&width) || !(1..=MAX_PICTURE_SIDE).contains(&height) {
        return Err(format!("board {field}: \"{path}\" is {width} x {height} pixels, at most {MAX_PICTURE_SIDE} each way"));
    }
    Ok((asset, bytes, (width, height)))
}

/// The options with asset paths, and the files they name; pictures `loaded` already are not kept again.
fn resolve(
    root: &Path,
    reader_root: &Path,
    written: &BoardOptions,
    loaded: impl Fn(&(String, bool)) -> bool,
) -> Result<(BoardOptions, BoardFiles), String> {
    let mut resolved = written.clone();
    let mut files = BoardFiles::default();
    let keep = |files: &mut BoardFiles, key: (String, bool), bytes: Vec<u8>| {
        if !loaded(&key) && !files.pictures.iter().any(|(k, _)| *k == key) {
            files.pictures.push((key, bytes));
        }
    };
    for (slot, part) in resolved.parts_mut().into_iter().enumerate() {
        let (Some(part), name) = (part.as_mut(), SLOTS[slot]) else { continue };
        if let Some(path) = &mut part.model {
            let field = format!("{name}.model");
            let (asset, bytes) = read(root, reader_root, &field, path, MAX_MODEL_BYTES)?;
            let pieces = crate::board_look::read_model(&bytes, slot).map_err(|e| format!("board {field}: \"{path}\": {e}"))?;
            files.models.push((asset.clone(), pieces));
            *path = asset;
        }
        for (field, path, colors) in [("picture", &mut part.picture, true), ("normal", &mut part.normal, false)] {
            let Some(path) = path else { continue };
            let (asset, bytes, _) = read_picture(root, reader_root, &format!("{name}.{field}"), path)?;
            keep(&mut files, (asset.clone(), colors), bytes);
            *path = asset;
        }
        for (area, look) in AREAS.iter().zip(part.areas_mut()) {
            let Some(look) = look else { continue };
            let field = format!("{name}.{area}");
            let (asset, bytes, (width, height)) = read_picture(root, reader_root, &field, &look.picture)?;
            look.check_size(&field, width, height)?;
            look.picture = asset;
            let mut more = [None, None];
            for ((part, path), bytes) in [("cut", &mut look.cut), ("gap_picture", &mut look.gap_picture)].into_iter().zip(&mut more) {
                let Some(path) = path else { continue };
                let (asset, read, _) = read_picture(root, reader_root, &format!("{field}.{part}"), path)?;
                (*path, *bytes) = (asset, Some(read));
            }
            let key = (look.source(), true);
            if key.0 == look.picture {
                keep(&mut files, key, bytes);
            } else if !loaded(&key) && !files.areas.iter().any(|(k, ..)| *k == key) {
                let [cut, gap] = more;
                files.areas.push((key, look.clone(), (bytes, cut, gap)));
            }
        }
    }
    Ok((resolved, files))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        b.extend(width.to_be_bytes());
        b.extend(height.to_be_bytes());
        b
    }

    #[test]
    fn files_become_asset_paths_and_mistakes_name_the_field() {
        let mods = std::env::temp_dir().join(format!("skate-board-files-{}", std::process::id()));
        let root = mods.join("my_board");
        std::fs::create_dir_all(root.join("art")).unwrap();
        std::fs::write(root.join("art/sheet.png"), png(512, 128)).unwrap();
        std::fs::write(root.join("big.png"), png(8192, 128)).unwrap();
        std::fs::write(root.join("fake.png"), b"GIF89a").unwrap();
        std::fs::write(root.join("bad.glb"), b"nothing").unwrap();
        let run = |v: serde_json::Value| {
            let written: BoardOptions = serde_json::from_value(v).unwrap();
            written.check().unwrap();
            resolve(&root, &mods, &written, |_| false)
        };
        let sheet = json!({"picture": "art/sheet.png", "columns": 4});
        let (resolved, files) = run(json!({"deck": {"picture": "art/sheet.png", "graphic": sheet}, "wheels": {"normal": "art/sheet.png"}})).unwrap();
        let path = "mods://my_board/art/sheet.png".to_string();
        assert_eq!(resolved.deck.unwrap().graphic.unwrap().picture, path);
        let keys: Vec<_> = files.pictures.into_iter().map(|(k, _)| k).collect();
        assert_eq!(keys, [(path.clone(), true), (path, false)], "one copy per use as colors and as normals");

        let cut = json!({"picture": "art/sheet.png", "cut": "art/sheet.png", "gap": [1, 0, 0]});
        let (resolved, files) = run(json!({"deck": {"grip": cut}})).unwrap();
        let grip = resolved.deck.unwrap().grip.unwrap();
        assert_eq!(grip.cut.as_deref(), Some("mods://my_board/art/sheet.png"));
        assert_eq!((files.pictures.len(), files.areas.len()), (0, 1));
        assert_eq!(files.areas[0].0, (grip.source(), true));
        assert!(files.areas[0].2 .1.is_some() && files.areas[0].2 .2.is_none());

        for (v, part) in [
            (json!({"deck": {"grip": {"picture": "art/sheet.png", "cut": "none.png"}}}), "deck.grip.cut"),
            (json!({"deck": {"picture": "none.png"}}), "deck.picture"),
            (json!({"deck": {"picture": "big.png"}}), "8192 x 128"),
            (json!({"wheels": {"picture": "fake.png"}}), "is not a PNG"),
            (json!({"deck": {"model": "bad.glb"}}), "deck.model"),
            (json!({"deck": {"grip": {"picture": "art/sheet.png", "columns": 3}}}), "3 columns"),
        ] {
            let said = run(v.clone()).err().unwrap();
            assert!(said.contains(part), "{v}: {said}");
        }
        std::fs::remove_dir_all(mods).unwrap();
    }
}
