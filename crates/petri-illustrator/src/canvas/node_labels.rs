//! Drawing the labels of nodes.

use super::{Palette, Transform};
use crate::app::{App, Mode};
use crate::diagram::{self, ArcPath, Node};
use crate::labels;
use eframe::egui;
use eframe::egui::{FontId, Pos2, Rect, Vec2};
use petri_core::{Delay, Direction, TransitionId};
use std::collections::HashMap;
use std::sync::Arc;

impl App {
    /// The dynamic priority of `t` in the marking shown, while running and if an arc gives it
    /// one. It decides a conflict before the static priority.
    pub(super) fn dynamic_priority(&self, t: TransitionId) -> Option<i64> {
        let running;
        let marking = match self.mode {
            Mode::Edit => return None,
            Mode::Play => &self.marking,
            Mode::Simulate => {
                running = self.sim.marking()?;
                &running
            }
        };
        let weighs = self.net.arcs.iter().any(|a| {
            a.transition == t
                && a.direction == Direction::Input
                && self
                    .registry
                    .get(&a.kind)
                    .is_some_and(|k| k.signed_weight())
        });
        if !weighs {
            return None;
        }
        petri_sim::dynamic_priority(&self.net, t, marking, &self.registry).ok()
    }

    /// Draws the labels, or with `texts`, puts them there (for a picture: SVG text keeps its
    /// alignment whatever font draws it). Returns where they are.
    pub(super) fn draw_labels(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        paths: &[ArcPath],
        palette: &Palette,
        mut texts: Option<&mut Vec<crate::export::Text>>,
    ) -> Vec<labels::Label> {
        let (big, little) = if self.textbook {
            (11.5, 10.5)
        } else {
            (13.0, 10.5)
        };
        let font = FontId::proportional(tf.scale(big).clamp(7.0, 28.0));
        // Delay and priority are smaller than the name.
        let small = FontId::proportional(tf.scale(little).clamp(6.0, 23.0));
        // The lines of each label, and whether they are small.
        let galleys: HashMap<Node, Vec<(Arc<egui::Galley>, bool)>> = diagram::nodes(&self.net)
            .filter(|n| n.visible(&self.net))
            .map(|node| {
                let lines = self.label_lines(node).into_iter().map(|(text, weak)| {
                    let (color, font) = if weak {
                        (palette.weak, small.clone())
                    } else {
                        (palette.ink, font.clone())
                    };
                    (painter.layout_no_wrap(text, font, color), weak)
                });
                (node, lines.collect())
            })
            .collect();
        let size_of = |node: Node| {
            let lines = &galleys[&node];
            let width = lines.iter().map(|(g, _)| g.size().x).fold(0.0, f32::max);
            let height: f32 = lines.iter().map(|(g, _)| g.size().y).sum();
            Vec2::new(width, height) / tf.view.zoom
        };
        let labels = (self.labels.borrow_mut()).place(&self.net, paths, size_of);
        for label in &labels {
            let rect =
                Rect::from_min_max(tf.to_screen(label.rect.min), tf.to_screen(label.rect.max));
            let mut y = rect.min.y;
            for (galley, weak) in galleys[&label.node].iter().cloned() {
                let width = galley.size().x;
                let x = if label.direction.x < 0.0 {
                    rect.max.x - width
                } else if label.direction.x > 0.0 {
                    rect.min.x
                } else {
                    rect.center().x - width / 2.0
                };
                let height = galley.size().y;
                if let Some(texts) = texts.as_deref_mut() {
                    let (anchor, at) = if label.direction.x < 0.0 {
                        (crate::export::Anchor::End, rect.max.x)
                    } else if label.direction.x > 0.0 {
                        (crate::export::Anchor::Start, rect.min.x)
                    } else {
                        (crate::export::Anchor::Middle, rect.center().x)
                    };
                    let baseline = galley
                        .rows
                        .first()
                        .and_then(|r| r.row.glyphs.first().map(|g| r.pos.y + g.pos.y))
                        .unwrap_or(height * 0.8);
                    texts.push(crate::export::Text {
                        at: Pos2::new(at, y + baseline),
                        text: galley.job.text.clone(),
                        size: galley
                            .job
                            .sections
                            .first()
                            .map_or(13.0, |s| s.format.font_id.size),
                        anchor,
                        bold: false,
                        italic: weak && self.textbook,
                        color: if weak { palette.weak } else { palette.ink },
                        suffix: None,
                    });
                } else {
                    painter.galley(Pos2::new(x, y), galley, palette.ink);
                }
                y += height;
            }
        }
        labels
    }
}

/// The delay under a transition, as in the coursework figures: `d = 2`, `d = exp(2)`,
/// `d = unif(3, 1)`, `d = norm(5, 1)`, `d = erl(4, 3)` (mean, phases), `d = emp(0…10)`.
pub(crate) fn delay_text(delay: &Delay) -> String {
    match delay {
        Delay::Constant { value } => format!("d = {value}"),
        Delay::Uniform { mean, spread: 0.0 } => format!("d = {mean}"),
        Delay::Uniform { mean, spread } => format!("d = unif({mean}, {spread})"),
        Delay::Exponential { mean } => format!("d = exp({mean})"),
        Delay::Normal {
            mean,
            deviation: 0.0,
        } => format!("d = {mean}"),
        Delay::Normal { mean, deviation } => format!("d = norm({mean}, {deviation})"),
        Delay::Erlang { mean, shape } => format!("d = erl({mean}, {shape})"),
        Delay::Empirical { points } => match (points.first(), points.last()) {
            (Some(a), Some(b)) => format!("d = emp({}…{})", a[0], b[0]),
            _ => "d = emp()".to_owned(),
        },
    }
}

/// The delay of a transition whose copies have laws `laws`: with the name of the parameter in
/// place of the mean where they differ in nothing else, as `d = exp(t)`.
pub(super) fn delay_named(laws: &[&Delay], name: &str) -> String {
    let first = laws.first().and_then(|d| d.with_mean(0.0));
    let alike = first.is_some() && laws.iter().all(|d| d.with_mean(0.0) == first);
    match laws.first() {
        Some(Delay::Uniform { spread, .. }) if alike && *spread != 0.0 => {
            format!("d = unif({name}, {spread})")
        }
        Some(Delay::Exponential { .. }) if alike => format!("d = exp({name})"),
        Some(Delay::Normal { deviation, .. }) if alike && *deviation != 0.0 => {
            format!("d = norm({name}, {deviation})")
        }
        Some(Delay::Erlang { shape, .. }) if alike => format!("d = erl({name}, {shape})"),
        _ => format!("d = {name}"),
    }
}

/// `n` with a real minus sign.
pub(super) fn signed(n: i64) -> String {
    if n < 0 {
        format!("\u{2212}{}", n.unsigned_abs())
    } else {
        n.to_string()
    }
}
