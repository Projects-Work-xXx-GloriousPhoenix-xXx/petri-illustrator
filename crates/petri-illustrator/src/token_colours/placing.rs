//! Where the label of an arc with coloured tokens goes: beside its line, in as many rows as
//! needed, clear of the nodes, their names and the other lines and labels, if there is such a
//! place.

use crate::geometry::segment_hits_rect;
use eframe::egui::{Pos2, Rect, Vec2};

/// What a label is to be clear of, in pixels.
#[derive(Debug, Default)]
pub(crate) struct Taken {
    /// Nodes, their names, labels placed before.
    pub(crate) boxes: Vec<Rect>,
    /// The parts of the lines of all arcs, each with the arc it is of.
    pub(crate) lines: Vec<(usize, [Pos2; 2])>,
}

/// The part of an arc's line its label is beside.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Beside {
    /// Which arc it is.
    pub(crate) arc: usize,
    pub(crate) line: [Pos2; 2],
    /// The point the label is at, if nothing is in the way.
    pub(crate) at: Pos2,
    /// Across the line, to the side the label is on, if nothing is in the way.
    pub(crate) side: Vec2,
}

/// The measures of a label, in pixels.
#[derive(Debug, Clone, Copy)]
pub(super) struct Sizes<'a> {
    /// The widths of the parts.
    pub(super) widths: &'a [f32],
    pub(super) apart: f32,
    /// The height of a row.
    pub(super) row: f32,
    /// From the line to the middle of a row beside it.
    pub(super) away: f32,
}

/// The middle of the label and how many parts are in each row.
pub(super) fn place(beside: Beside, sizes: Sizes, taken: &Taken) -> (Pos2, Vec<usize>) {
    let [a, b] = beside.line;
    let length = a.distance(b).max(1.0);
    let at = (beside.at - a).dot(b - a) / (length * length);
    let level = beside.side.y.abs();
    // Along a level line there is room up to its ends; beside a steep one, for a few parts.
    let room = if level > 0.5 {
        (length * level - 1.5 * sizes.row).max(3.0 * sizes.row)
    } else {
        4.5 * sizes.row
    };
    let mut ways: Vec<(Vec<usize>, f32)> = Vec::new();
    for share in [1.0, 0.75, 0.55, 0.4, 0.2] {
        let rows = in_rows(sizes.widths, sizes.apart, room * share);
        if ways.last().is_none_or(|(last, _)| *last != rows) {
            let width = widest(&rows, sizes);
            ways.push((rows, width));
        }
    }
    let mut best: Option<(f32, Pos2, usize)> = None;
    for (way, (rows, width)) in ways.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let size = Vec2::new(*width, rows.len() as f32 * sizes.row);
        // Clear of its own line, however large the rows are together.
        let away = sizes.away
            + (size.x / 2.0 - sizes.row * 0.3).max(0.0) * beside.side.x.abs()
            + (size.y - sizes.row) / 2.0 * level;
        for (side, other) in [(1.0, 0.0), (-1.0, 1.0)] {
            for step in [0.0, 0.08, -0.08, 0.16, -0.16, 0.24, -0.24, 0.32, -0.32_f32] {
                let along = (at + step).clamp(0.1, 0.9);
                let middle = a + (b - a) * along + beside.side * side * away;
                let label = Rect::from_center_size(middle, size);
                #[allow(clippy::cast_precision_loss)]
                let less_good = 0.5 * way as f32 + 1.5 * other + 4.0 * (along - at).abs();
                // Any overlap is worse than any place without one.
                let cost = less_good + 100.0 * overlap(label, beside.arc, sizes.row, taken);
                if best.is_none_or(|(least, ..)| cost < least) {
                    best = Some((cost, middle, way));
                }
            }
        }
    }
    let (_, middle, way) = best.unwrap_or((0.0, beside.at, 0));
    (middle, ways.swap_remove(way).0)
}

/// How much of `label` is over something else: in squares as high as a row.
fn overlap(label: Rect, arc: usize, row: f32, taken: &Taken) -> f32 {
    let boxes: f32 = (taken.boxes.iter())
        .map(|other| label.intersect(*other))
        .filter(|common| common.is_positive())
        .map(|common| common.area() / (row * row))
        .sum();
    let crossed = (taken.lines.iter())
        .filter(|(of, [a, b])| *of != arc && segment_hits_rect(*a, *b, label))
        .count();
    #[allow(clippy::cast_precision_loss)]
    let lines = crossed as f32;
    boxes + lines
}

fn widest(rows: &[usize], sizes: Sizes) -> f32 {
    let mut rest = sizes.widths;
    let mut widest = 0.0_f32;
    for &n in rows {
        let (row, more) = rest.split_at(n);
        #[allow(clippy::cast_precision_loss)]
        let between = sizes.apart * n.saturating_sub(1) as f32;
        widest = widest.max(row.iter().sum::<f32>() + between);
        rest = more;
    }
    widest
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
