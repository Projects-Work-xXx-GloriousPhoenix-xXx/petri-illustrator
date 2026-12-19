//! Icons drawn from SVG files in `assets/icons`: white on transparent, rasterised with resvg at
//! the size they are shown (and the screen's pixel density), kept as textures, and tinted with
//! the colour they are painted in.

use eframe::egui::{self, Color32, ColorImage, Rect, TextureHandle, TextureOptions};

/// An icon: its name (the key of its texture) and its SVG.
#[derive(Clone, Copy)]
pub(crate) struct Icon {
    name: &'static str,
    svg: &'static str,
}

/// An (i) in a circle: what something is.
pub(crate) const INFO: Icon = Icon {
    name: "info",
    svg: include_str!("../assets/icons/info.svg"),
};

/// The Select tool: an arrow cursor.
pub(crate) const SELECT: Icon = Icon {
    name: "select",
    svg: include_str!("../assets/icons/select.svg"),
};

/// The Place tool: a place with a token.
pub(crate) const PLACE: Icon = Icon {
    name: "place",
    svg: include_str!("../assets/icons/place.svg"),
};

/// The Transition tool: a bar.
pub(crate) const TRANSITION: Icon = Icon {
    name: "transition",
    svg: include_str!("../assets/icons/transition.svg"),
};

/// Make Petri object: a dashed frame.
pub(crate) const OBJECT: Icon = Icon {
    name: "object",
    svg: include_str!("../assets/icons/object.svg"),
};

/// Edit mode: a pencil.
pub(crate) const PENCIL: Icon = Icon {
    name: "pencil",
    svg: include_str!("../assets/icons/pencil.svg"),
};

/// Token game: a hand, firing by hand.
pub(crate) const HAND: Icon = Icon {
    name: "hand",
    svg: include_str!("../assets/icons/hand.svg"),
};

/// Simulation: a play triangle.
pub(crate) const PLAY: Icon = Icon {
    name: "play",
    svg: include_str!("../assets/icons/play.svg"),
};

/// Arrange: a grid of four blocks.
pub(crate) const GRID: Icon = Icon {
    name: "grid",
    svg: include_str!("../assets/icons/grid.svg"),
};

/// Home: the view centred on the origin.
pub(crate) const HOME: Icon = Icon {
    name: "home",
    svg: include_str!("../assets/icons/home.svg"),
};

/// The zoom: a magnifier with a plus.
pub(crate) const ZOOM: Icon = Icon {
    name: "zoom",
    svg: include_str!("../assets/icons/zoom.svg"),
};

/// A plus: place an instance.
pub(crate) const PLUS: Icon = Icon {
    name: "plus",
    svg: include_str!("../assets/icons/plus.svg"),
};

/// A cross: remove.
pub(crate) const CROSS: Icon = Icon {
    name: "cross",
    svg: include_str!("../assets/icons/cross.svg"),
};

/// A bookmark: keep in the library.
pub(crate) const BOOKMARK: Icon = Icon {
    name: "bookmark",
    svg: include_str!("../assets/icons/bookmark.svg"),
};

/// Paints `icon` in `rect`, in `tint`.
pub(crate) fn paint(painter: &egui::Painter, icon: Icon, rect: Rect, tint: Color32) {
    let ctx = painter.ctx();
    let scale = ctx.pixels_per_point();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "an icon is a few dozen pixels"
    )]
    let side = (rect.width().max(rect.height()) * scale).round().max(1.0) as u32;
    let id = egui::Id::unique(("svg-icon", icon.name, side));
    let texture = ctx.data_mut(|d| d.get_temp::<TextureHandle>(id));
    let texture = match texture {
        Some(t) => t,
        None => {
            let Some(image) = rasterise(icon.svg, side) else {
                return;
            };
            let t = ctx.load_texture(
                format!("icon-{}-{side}", icon.name),
                image,
                TextureOptions::LINEAR,
            );
            ctx.data_mut(|d| d.insert_temp(id, t.clone()));
            t
        }
    };
    let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    painter.image(texture.id(), rect, uv, tint);
}

/// The SVG as a square image `side` pixels wide.
fn rasterise(svg: &str, side: u32) -> Option<ColorImage> {
    let options = resvg::usvg::Options::default();
    let tree =
        resvg::usvg::Tree::from_str(svg, &options, &resvg::usvg::Resolvers::default()).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(side, side)?;
    let size = tree.size();
    #[expect(clippy::cast_precision_loss, reason = "a few dozen pixels")]
    let k = side as f32 / size.width().max(size.height());
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(k, k),
        &mut pixmap.as_mut(),
    );
    let side = side as usize;
    Some(ColorImage::from_rgba_premultiplied(
        [side, side],
        pixmap.data(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_drawn() {
        for icon in [
            INFO, SELECT, PLACE, TRANSITION, OBJECT, PENCIL, HAND, PLAY, GRID, HOME, ZOOM, PLUS,
            CROSS, BOOKMARK,
        ] {
            let image = rasterise(icon.svg, 24).unwrap_or_else(|| panic!("{}", icon.name));
            let inked = image.pixels().iter().filter(|p| p.a() > 0).count();
            assert!(inked > 10, "{} is blank", icon.name);
        }
    }

    #[test]
    fn the_info_icon_is_drawn() {
        let image = rasterise(INFO.svg, 32).unwrap();
        assert_eq!(image.resolution(), [32, 32]);
        // Something is drawn, and not everywhere.
        let inked = image.pixels().iter().filter(|p| p.a() > 0).count();
        assert!(inked > 30 && inked < 32 * 32 / 2, "{inked}");
    }
}
