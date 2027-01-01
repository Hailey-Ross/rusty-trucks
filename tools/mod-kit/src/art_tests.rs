use super::*;
use image::{Frame, Rgba};

#[test]
fn the_grid_keeps_every_frame_inside_the_limits() {
    for (count, size) in [(1, (100, 100)), (110, (1024, 254)), (7, (5000, 40)), (4096, (64, 64)), (128, (254, 1024))] {
        let (columns, rows, cell) = grid(count, size, MAX_SIDE).unwrap();
        assert!(columns * rows >= count && columns.max(rows) <= MAX_CELLS);
        assert!((columns * cell.0).max(rows * cell.1) <= MAX_SIDE);
    }
    assert!(grid(MAX_CELLS * MAX_CELLS + 1, (8, 8), MAX_SIDE).is_err());
}

#[test]
fn a_gif_becomes_a_sheet_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let colors = [[250, 0, 0], [0, 250, 0], [0, 0, 250], [250, 250, 0], [0, 250, 250]];
    let gif = dir.path().join("a.gif");
    let mut encoder = image::codecs::gif::GifEncoder::new(std::fs::File::create(&gif).unwrap());
    for [r, g, b] in colors {
        let delay = image::Delay::from_numer_denom_ms(50, 1);
        encoder.encode_frame(Frame::from_parts(RgbaImage::from_pixel(40, 20, Rgba([r, g, b, 255])), 0, 0, delay)).unwrap();
    }
    drop(encoder);
    let out = beside(&gif, "sheet");
    let made = sheet(&gif, &out, &SheetOptions::default()).unwrap();
    let (columns, rows, cell) = grid(5, (40, 20), MAX_SIDE).unwrap();
    assert_eq!(made.size, (columns * cell.0, rows * cell.1));
    assert_eq!(made.lua, format!("{{ picture = \"a_sheet.png\", columns = {columns}, rows = {rows}, frames = 5, fps = 20 }}"));
    let picture = open(&out).unwrap();
    for (i, color) in (0u32..).zip(colors) {
        let p = picture.get_pixel(i % columns * cell.0 + 5, i / columns * cell.1 + 5);
        assert!((0..3).all(|k| p[k].abs_diff(color[k]) < 12), "{i} {p:?}");
    }
    let three = sheet(&gif, &out, &SheetOptions { frames: 3, ..Default::default() }).unwrap();
    assert!(three.lua.contains("frames = 3") && three.lua.contains("fps = 12"), "{}", three.lua);
}

#[test]
fn the_nose_ends_up_where_each_side_has_it() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("art.png");
    // Red at the nose, blue at the tail.
    RgbaImage::from_fn(224, 902, |_, y| if y < 451 { Rgba([255, 0, 0, 255]) } else { Rgba([0, 0, 255, 255]) }).save(&source).unwrap();
    for (area, nose_left) in [(Area::Graphic, true), (Area::Grip, false)] {
        let out = beside(&source, area.name());
        deck(&source, &out, area).unwrap();
        let made = open(&out).unwrap();
        assert_eq!(made.width(), 2048);
        assert_eq!(made.get_pixel(20, 100)[0] > 200, nose_left, "{area:?}");
        assert_eq!(made.get_pixel(2020, 100)[0] > 200, !nose_left, "{area:?}");
    }
}

#[test]
fn clear_parts_do_not_darken_the_edges() {
    let half = RgbaImage::from_fn(64, 64, |x, _| if x < 32 { Rgba([255, 255, 255, 255]) } else { Rgba([0, 0, 0, 0]) });
    assert!(resize(&half, 21, 21).pixels().filter(|p| p[3] > 8).all(|p| p[0] > 245));
}

#[test]
fn frames_sort_by_their_number() {
    let mut names = ["f10.png", "f2.png", "f1.png"].map(PathBuf::from);
    names.sort_by_key(|n| natural(n));
    assert_eq!(names, ["f1.png", "f2.png", "f10.png"].map(PathBuf::from));
}
