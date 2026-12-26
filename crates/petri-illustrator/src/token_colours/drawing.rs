//! The dots of tokens in places and beside arcs.

use crate::canvas::Transform;
use crate::colors_ui::shown;
use crate::geometry::PLACE_RADIUS;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Shape, Stroke, Vec2};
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
            [Part { tokens, of }]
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
}

#[cfg(test)]
impl Part {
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

/// Draws the parts beside the point `at` of an arc, on the side of `normal`: in a row, or in
/// several if it is longer than the part of the line there, `length` pixels long.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_arc_tokens(
    painter: &egui::Painter,
    tf: Transform,
    at: Pos2,
    normal: Vec2,
    length: f32,
    parts: &[Part],
    colours: &[TokenColour],
    ink: Color32,
) {
    let size = tf.scale(11.0).clamp(6.0, 24.0);
    // Along a level line there is room up to its ends; beside a steep one, for a few parts.
    let level = normal.y.abs();
    let room = if level > 0.5 {
        (length * level - tf.scale(16.0)).max(tf.scale(36.0))
    } else {
        tf.scale(56.0)
    };
    let widths: Vec<f32> = (parts.iter())
        .map(|p| row_width(painter, std::slice::from_ref(p), size))
        .collect();
    let mut rows = Vec::new();
    let mut rest = parts;
    for n in in_rows(&widths, APART * size, room) {
        let (row, more) = rest.split_at(n);
        rows.push(row);
        rest = more;
    }
    let width = (rows.iter())
        .map(|row| row_width(painter, row, size))
        .fold(0.0, f32::max);
    let line = size * 1.25;
    #[allow(clippy::cast_precision_loss)]
    let half = line * (rows.len() - 1) as f32 / 2.0;
    // Clear of the line, however large the rows are together.
    let away = tf.scale(9.0) + (width / 2.0 - size * 0.4).max(0.0) * normal.x.abs() + half * level;
    let any: Vec<Rgb> = colours.iter().map(|c| c.color).collect();
    let middle = at + normal * away;
    for (i, row) in rows.into_iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let y = line * i as f32 - half;
        draw_parts(painter, middle + Vec2::new(0.0, y), row, size, ink, &any);
    }
}

/// How many of the parts of these widths go in each row no wider than `room`: as few rows as
/// can be, and those about as wide as each other.
pub(super) fn in_rows(widths: &[f32], apart: f32, room: f32) -> Vec<usize> {
    let fill = |room: f32| {
        let mut rows: Vec<usize> = Vec::new();
        let mut used = f32::INFINITY;
        for &width in widths {
            if used + apart + width > room {
                rows.push(0);
                used = -apart;
            }
            if let Some(n) = rows.last_mut() {
                *n += 1;
            }
            used += apart + width;
        }
        rows
    };
    let least = fill(room);
    (4_u8..10)
        .map(|k| fill(room * f32::from(k) / 10.0))
        .find(|rows| rows.len() == least.len())
        .unwrap_or(least)
}

const DOT: f32 = 0.36;

/// The room between a number and its dot, and between two parts.
const NEAR: f32 = 0.28;
const APART: f32 = 0.45;

fn row_width(painter: &egui::Painter, parts: &[Part], size: f32) -> f32 {
    let widths = parts.iter().map(|part| {
        let dot = 2.0 * DOT * size;
        if part.tokens.is_empty() {
            return dot;
        }
        let font = FontId::proportional(size);
        let text = painter.layout_no_wrap(part.tokens.clone(), font, Color32::PLACEHOLDER);
        text.size().x + NEAR * size + dot
    });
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
        x += 2.0 * radius + APART * size;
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
