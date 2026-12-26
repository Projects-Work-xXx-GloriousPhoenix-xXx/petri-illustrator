//! The ring inside a place that holds tokens of many colours: an arc for each, as long as its
//! share of the tokens.

use super::drawing::Dot;
use crate::colors_ui::shown;
use eframe::egui::{self, Color32, Pos2, Shape, Stroke, Vec2};
use std::f32::consts::{FRAC_PI_2, TAU};

/// The least part of the ring a colour has: a few tokens among millions are seen too.
const LEAST: f32 = 0.05;

/// The part of the ring of each of `dots`; together they are 1.
#[allow(clippy::cast_precision_loss)]
pub(super) fn shares(dots: &[Dot]) -> Vec<f32> {
    let total: f64 = dots.iter().map(|d| d.tokens as f64).sum();
    let least = LEAST.min(0.5 / dots.len().max(1) as f32);
    let rest = 1.0 - least * dots.len() as f32;
    (dots.iter())
        .map(|d| {
            #[allow(clippy::cast_possible_truncation)]
            let share = (d.tokens as f64 / total.max(1.0)) as f32;
            least + rest * share
        })
        .collect()
}

/// Draws it from the top, clockwise, the middle of its line at `radius`.
pub(super) fn paint_ring(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    width: f32,
    dots: &[Dot],
    ink: Color32,
) {
    // Between two arcs the place shows through.
    let gap = 0.35 * width / radius;
    let mut from = -FRAC_PI_2;
    for (dot, share) in dots.iter().zip(shares(dots)) {
        let to = from + TAU * share;
        let (start, end) = (from + gap / 2.0, to - gap / 2.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let steps = (share * 48.0).ceil().max(3.0) as u8;
        let points = (0..=steps)
            .map(|k| {
                let angle = egui::lerp(start..=end, f32::from(k) / f32::from(steps));
                center + Vec2::angled(angle) * radius
            })
            .collect();
        let color = dot.color.map_or(ink, shown);
        painter.add(Shape::line(points, Stroke::new(width, color)));
        from = to;
    }
}
