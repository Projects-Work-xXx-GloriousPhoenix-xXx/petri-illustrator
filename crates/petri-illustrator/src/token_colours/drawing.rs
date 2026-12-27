//! The dots of tokens in places and beside arcs.

use super::placing::{Beside, Sizes, Taken, place};
use crate::canvas::Transform;
use crate::colors_ui::shown;
use crate::geometry::PLACE_RADIUS;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, Vec2};
use petri_core::{Arc, Rgb, TokenColour};

/// So many tokens of one colour; plain ones have none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Dot {
    pub(crate) color: Option<Rgb>,
    pub(crate) tokens: u64,
}

/// The colour called `name`; a grey if there is none.
pub(super) fn color_of(colours: &[TokenColour], name: &str) -> Rgb {
    (colours.iter().find(|c| c.name == name)).map_or(Rgb([0x80; 3]), |c| c.color)
}

/// What is said of each colour, in the order of the model's list.
pub(super) fn in_order<T: Copy>(
    of: &std::collections::BTreeMap<String, T>,
    colours: &[TokenColour],
) -> Vec<(Rgb, T)> {
    let mut all: Vec<(&String, T)> = of.iter().map(|(name, &value)| (name, value)).collect();
    all.sort_by_key(|(name, _)| colours.iter().position(|c| c.name == **name));
    (all.into_iter())
        .map(|(name, value)| (color_of(colours, name), value))
        .collect()
}

/// One token. A coloured one has a thin outline, so that it is seen on any background; with it,
/// it is as large as a plain one.
pub(crate) fn paint_dot(
    painter: &egui::Painter,
    at: Pos2,
    radius: f32,
    color: Option<Rgb>,
    ink: Color32,
) {
    match color {
        None => painter.circle_filled(at, radius, ink),
        Some(color) => {
            let edge = Stroke::new((radius * 0.2).max(0.5), ink);
            painter.circle(at, radius - edge.width / 2.0, shown(color), edge)
        }
    };
}

/// Where the dots of `tokens` tokens go, relative to the place's centre, in diagram units;
/// empty above nine (then the number is drawn instead).
pub(super) fn token_dots(tokens: u64) -> Vec<Vec2> {
    let fixed: &[(f32, f32)] = match tokens {
        1 => &[(0.0, 0.0)],
        2 => &[(-5.0, 0.0), (5.0, 0.0)],
        3 => &[(0.0, -5.0), (-5.0, 4.0), (5.0, 4.0)],
        4 => &[(-5.0, -5.0), (5.0, -5.0), (-5.0, 5.0), (5.0, 5.0)],
        5 => &[
            (-6.0, -6.0),
            (6.0, -6.0),
            (0.0, 0.0),
            (-6.0, 6.0),
            (6.0, 6.0),
        ],
        _ => &[],
    };
    if !fixed.is_empty() {
        return fixed.iter().map(|&(x, y)| Vec2::new(x, y)).collect();
    }
    // 6–9: a ring (six or eight dots, starting at the top), with one in the middle for 7 and 9.
    let (ring, middle, radius) = match tokens {
        6 => (6, false, 8.5),
        7 => (6, true, 9.0),
        8 => (8, false, 9.5),
        9 => (8, true, 10.0),
        _ => return Vec::new(),
    };
    let mut dots: Vec<Vec2> = (0..ring)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)]
            let angle =
                std::f32::consts::TAU * i as f32 / ring as f32 - std::f32::consts::FRAC_PI_2;
            Vec2::angled(angle) * radius
        })
        .collect();
    if middle {
        dots.push(Vec2::ZERO);
    }
    dots
}

/// Up to nine tokens are drawn as dots, more as a number, of each colour if there are several.
pub(crate) fn draw_place_tokens(
    painter: &egui::Painter,
    tf: Transform,
    center: Pos2,
    dots: &[Dot],
    ink: Color32,
) {
    let dots: Vec<Dot> = dots.iter().copied().filter(|d| d.tokens > 0).collect();
    let total = dots.iter().fold(0_u64, |a, d| a.saturating_add(d.tokens));
    if total == 0 {
        return;
    }
    let places = token_dots(total);
    if !places.is_empty() {
        let radius = if total > 5 { 2.6 } else { 3.2 };
        let colors = dots.iter().flat_map(|d| (0..d.tokens).map(|_| d.color));
        for (at, color) in places.into_iter().zip(colors) {
            let at = center + at * tf.view.zoom;
            paint_dot(painter, at, tf.scale(radius), color, ink);
        }
        return;
    }
    if let [Dot { color: None, .. }] = dots[..] {
        // Short text, so that it fits the circle: 1.5K, 1.2e4, …
        let text = crate::numbers::compact(total);
        let size = match text.chars().count() {
            0..=2 => 13.0,
            3 => 11.5,
            4 => 10.0,
            5 => 9.0,
            _ => 8.0,
        };
        let font = FontId::proportional(tf.scale(size).clamp(6.0, 30.0));
        painter.text(center, Align2::CENTER_CENTER, text, font, ink);
        return;
    }
    // A line for each colour, if they fit; else all together in a ring of their shares.
    if dots.len() > 3 {
        let (radius, width) = (tf.scale(PLACE_RADIUS - 4.0), tf.scale(3.2));
        super::ring::paint_ring(painter, center, radius, width, &dots, ink);
        let text = crate::numbers::compact(total);
        let size = match text.chars().count() {
            0..=2 => 12.0,
            3 => 10.5,
            4 => 9.0,
            5 => 7.5,
            _ => 6.5,
        };
        let font = FontId::proportional(tf.scale(size).clamp(5.0, 26.0));
        painter.text(center, Align2::CENTER_CENTER, text, font, ink);
        return;
    }
    let (size, line, room) = match dots.len() {
        1 => (11.0, 0.0, 30.0),
        2 => (9.5, 10.0, 29.0),
        _ => (8.0, 8.5, 27.0),
    };
    #[allow(clippy::cast_precision_loss)]
    let first = -line * (dots.len() - 1) as f32 / 2.0;
    let rows: Vec<[Part; 1]> = (dots.iter())
        .map(|dot| {
            let tokens = crate::numbers::compact(dot.tokens);
            let of = Of::Colour(dot.color);
            let name = String::new();
            [Part { tokens, of, name }]
        })
        .collect();
    // Long text is made smaller, to stay inside the circle, all lines alike.
    let size = tf.scale(size);
    let widest = (rows.iter())
        .map(|row| row_width(painter, row, size))
        .fold(1.0, f32::max);
    let size = size * (tf.scale(room) / widest).min(1.0);
    for (i, row) in rows.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let y = first + line * i as f32;
        let at = center + Vec2::new(0.0, y) * tf.view.zoom;
        draw_parts(painter, at, row, size, ink, &[]);
    }
}

/// Which tokens a part of an arc's weight is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Of {
    Colour(Option<Rgb>),
    Any,
}

/// A part of an arc's weight, as its label shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Part {
    tokens: String,
    of: Of,
    /// What its colour is called, where names are drawn too.
    name: String,
}

#[cfg(test)]
impl Part {
    pub(super) fn name(&self) -> &str {
        &self.name
    }

    pub(super) fn color(&self) -> Option<Rgb> {
        match self.of {
            Of::Colour(color) => color,
            Of::Any => None,
        }
    }
}

/// What the label of `arc` shows, if it is about more than plain tokens.
pub(crate) fn arc_parts(arc: &Arc, colours: &[TokenColour]) -> Vec<Part> {
    if arc.colours.is_empty() {
        return Vec::new();
    }
    let part = |weight: i64, of: Of| Part {
        // One is said by the dot alone.
        tokens: match weight {
            1 => String::new(),
            w if w < 0 => format!("\u{2212}{}", w.unsigned_abs()),
            w => w.to_string(),
        },
        of,
        name: String::new(),
    };
    let mut parts = Vec::new();
    if arc.colours.any {
        parts.push(part(arc.weight, Of::Any));
    } else if arc.weight != 0 {
        parts.push(part(arc.weight, Of::Colour(None)));
    }
    let of = in_order(&arc.colours.of, colours).into_iter();
    parts.extend(of.map(|(color, w)| part(w, Of::Colour(Some(color)))));
    parts
}

/// `parts` of `arc` with the names of their colours.
pub(crate) fn with_names(mut parts: Vec<Part>, arc: &Arc, colours: &[TokenColour]) -> Vec<Part> {
    let mut names: Vec<&String> = arc.colours.of.keys().collect();
    names.sort_by_key(|name| colours.iter().position(|c| c.name == **name));
    for (part, name) in parts.iter_mut().rev().zip(names.into_iter().rev()) {
        part.name.clone_from(name);
    }
    parts
}

/// Draws the parts of an arc's label beside its line, clear of what is `taken` if there is room.
/// Returns the box they are in.
pub(crate) fn draw_arc_tokens(
    painter: &egui::Painter,
    tf: Transform,
    beside: Beside,
    parts: &[Part],
    colours: &[TokenColour],
    ink: Color32,
    taken: &Taken,
) -> Rect {
    let size = tf.scale(11.0).min(24.0);
    if size < SMALLEST {
        return Rect::NOTHING;
    }
    let widths: Vec<f32> = (parts.iter())
        .map(|p| row_width(painter, std::slice::from_ref(p), size))
        .collect();
    let sizes = Sizes {
        widths: &widths,
        apart: APART * size,
        row: size * 1.25,
        away: tf.scale(9.0),
    };
    let (middle, rows) = place(beside, sizes, taken);
    let any: Vec<Rgb> = colours.iter().map(|c| c.color).collect();
    #[allow(clippy::cast_precision_loss)]
    let mut y = middle.y - sizes.row * (rows.len() - 1) as f32 / 2.0;
    let mut rest = parts;
    let mut drawn = Rect::NOTHING;
    for n in rows {
        let (row, more) = rest.split_at(n);
        let at = Pos2::new(middle.x, y);
        draw_parts(painter, at, row, size, ink, &any);
        let own = Vec2::new(row_width(painter, row, size), sizes.row);
        drawn = drawn.union(Rect::from_center_size(at, own));
        y += sizes.row;
        rest = more;
    }
    drawn
}

/// Labels of arcs are not drawn smaller than this, in pixels: nobody reads them.
const SMALLEST: f32 = 3.5;

const DOT: f32 = 0.36;

/// The room between a number and its dot, and between two parts.
const NEAR: f32 = 0.28;
const APART: f32 = 0.45;

fn row_width(painter: &egui::Painter, parts: &[Part], size: f32) -> f32 {
    let width = |text: &String| {
        if text.is_empty() {
            return 0.0;
        }
        let font = FontId::proportional(size);
        let text = painter.layout_no_wrap(text.clone(), font, Color32::PLACEHOLDER);
        text.size().x + NEAR * size
    };
    let widths =
        (parts.iter()).map(|part| width(&part.tokens) + 2.0 * DOT * size + width(&part.name));
    #[allow(clippy::cast_precision_loss)]
    let between = APART * size * parts.len().saturating_sub(1) as f32;
    widths.sum::<f32>() + between
}

/// A row of numbers with dots, centred at `at`. `any` are the colours any of which may be meant.
fn draw_parts(
    painter: &egui::Painter,
    at: Pos2,
    parts: &[Part],
    size: f32,
    ink: Color32,
    any: &[Rgb],
) {
    let mut x = at.x - row_width(painter, parts, size) / 2.0;
    let radius = DOT * size;
    for part in parts {
        if !part.tokens.is_empty() {
            let font = FontId::proportional(size);
            let left = Pos2::new(x, at.y);
            let text = part.tokens.clone();
            x += painter
                .text(left, Align2::LEFT_CENTER, text, font, ink)
                .width()
                + NEAR * size;
        }
        let dot = Pos2::new(x + radius, at.y);
        match part.of {
            Of::Colour(color) => paint_dot(painter, dot, radius, color, ink),
            Of::Any => paint_any(painter, dot, radius, any, ink),
        }
        x += 2.0 * radius;
        if !part.name.is_empty() {
            let font = FontId::proportional(size);
            let left = Pos2::new(x + NEAR * size, at.y);
            let text = part.name.clone();
            x += painter
                .text(left, Align2::LEFT_CENTER, text, font, ink)
                .width()
                + NEAR * size;
        }
        x += APART * size;
    }
}

/// A token of any colour: a dot with a sector of each, the plain one first.
pub(super) fn paint_any(
    painter: &egui::Painter,
    at: Pos2,
    radius: f32,
    colours: &[Rgb],
    ink: Color32,
) {
    const STEPS: usize = 12;
    // More would not be told apart.
    let fills: Vec<Color32> = std::iter::once(ink)
        .chain(colours.iter().take(5).map(|&c| shown(c)))
        .collect();
    #[allow(clippy::cast_precision_loss)]
    let sector = std::f32::consts::TAU / fills.len() as f32;
    if fills.len() > 1 {
        for (i, &fill) in fills.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let from = sector * i as f32 - std::f32::consts::FRAC_PI_2;
            let mut points = Vec::with_capacity(STEPS + 2);
            if fills.len() > 2 {
                points.push(at);
            }
            points.extend((0..=STEPS).map(|k| {
                #[allow(clippy::cast_precision_loss)]
                let angle = from + sector * k as f32 / STEPS as f32;
                at + Vec2::angled(angle) * (radius * 0.95)
            }));
            painter.add(Shape::convex_polygon(points, fill, Stroke::NONE));
        }
    }
    let edge = Stroke::new((radius * 0.2).max(0.5), ink);
    painter.circle_stroke(at, radius - edge.width / 2.0, edge);
}
