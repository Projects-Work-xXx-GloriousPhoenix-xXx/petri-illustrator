//! The icon of the program: a place with a token before a transition, from `assets/app/icon.svg`.

use eframe::egui;
use resvg::{tiny_skia, usvg};

const SVG: &str = include_str!("../assets/app/icon.svg");

/// The size the window gives to the system, which makes the smaller ones it needs.
const SIZE: u32 = 128;

fn drawn(size: u32) -> Option<tiny_skia::Pixmap> {
    let tree =
        usvg::Tree::from_str(SVG, &usvg::Options::default(), &usvg::Resolvers::default()).ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(size, size)?;
    #[allow(clippy::cast_precision_loss)] // A size in pixels.
    let scale = size as f32 / tree.size().width();
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Some(pixmap)
}

/// Red, green, blue and alpha of each pixel, row by row.
fn pixels(pixmap: &tiny_skia::Pixmap) -> Vec<u8> {
    let colours = pixmap.pixels().iter().map(|p| p.demultiply());
    colours
        .flat_map(|c| [c.red(), c.green(), c.blue(), c.alpha()])
        .collect()
}

/// The icon of the window and its button on the taskbar.
pub(crate) fn window() -> egui::IconData {
    drawn(SIZE).map_or_else(egui::IconData::default, |pixmap| egui::IconData {
        rgba: pixels(&pixmap),
        width: SIZE,
        height: SIZE,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sizes in `icon.ico`: the largest as PNG, the others as bitmaps, as Windows expects.
    const SIZES: [u8; 6] = [16, 24, 32, 48, 64, 0];

    fn side(size: u8) -> u32 {
        if size == 0 { 256 } else { size.into() }
    }

    fn bitmap(size: u8) -> Vec<u8> {
        let side = side(size);
        let rgba = pixels(&drawn(side).unwrap());
        let mut data = Vec::new();
        for n in [40, side, 2 * side] {
            data.extend(n.to_le_bytes());
        }
        data.extend([1, 0, 32, 0]);
        data.extend([0; 24]);
        for row in rgba.chunks(4 * side as usize).rev() {
            data.extend(row.chunks(4).flat_map(|p| [p[2], p[1], p[0], p[3]]));
        }
        // The old mask of one bit a pixel: the alpha above says all.
        data.extend(vec![0; (side.div_ceil(32) * 4 * side) as usize]);
        data
    }

    fn ico() -> Vec<u8> {
        let images: Vec<Vec<u8>> = (SIZES.iter())
            .map(|&s| match s {
                0 => drawn(side(s)).unwrap().encode_png().unwrap(),
                _ => bitmap(s),
            })
            .collect();
        let mut file = vec![0, 0, 1, 0, 6, 0];
        let mut at = 6 + 16 * u32::try_from(images.len()).unwrap();
        for (&size, image) in SIZES.iter().zip(&images) {
            let length = u32::try_from(image.len()).unwrap();
            file.extend([size, size, 0, 0, 1, 0, 32, 0]);
            file.extend(length.to_le_bytes());
            file.extend(at.to_le_bytes());
            at += length;
        }
        file.extend(images.concat());
        file
    }

    /// Writes the files made from the SVG, after it is changed: `cargo test -- --ignored icon`.
    #[test]
    #[ignore = "writes to assets/app"]
    fn write_the_icon_files() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/app/");
        std::fs::write(format!("{folder}icon.ico"), ico()).unwrap();
        let png = drawn(1024).unwrap().encode_png().unwrap();
        std::fs::write(format!("{folder}icon.png"), png).unwrap();
    }

    #[test]
    fn the_window_has_an_icon() {
        let icon = window();
        assert_eq!(icon.rgba.len(), (4 * SIZE * SIZE) as usize);
        // The corner is clear, the middle of the token white.
        assert_eq!(icon.rgba[3], 0);
        let token = 4 * (SIZE * (SIZE / 2) + SIZE * 24 / 64) as usize;
        assert_eq!(icon.rgba[token..token + 4], [255; 4]);
    }
}
