//! Laying the tree out and drawing it.

use super::TreeScreen;
use crate::canvas::{MIN_ZOOM, Palette, Transform};
use eframe::egui;
use eframe::egui::{Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};
use petri_core::ArcKindRegistry;
use petri_sim::{After, SimError};

/// Sizes of the drawing.
const BOX_HEIGHT: f32 = 26.0;

const LABEL_HEIGHT: f32 = 18.0;

const LEVEL_HEIGHT: f32 = 110.0;

const GAP: f32 = 16.0;

pub(super) const BADGE: f32 = 8.0;

/// A state as drawn.
#[derive(Debug, Clone)]
pub(super) struct Drawn {
    pub(super) node: usize,
    pub(super) rect: Rect,
    pub(super) text: String,
    /// The transition that led to it, above its box.
    pub(super) by: String,
}

impl TreeScreen {
    /// Places the nodes: a level under a level, every node over the middle of its children.
    pub(super) fn lay_out(&mut self, painter: &egui::Painter) {
        self.number();
        let width = |text: &str, size: f32| {
            let font = FontId::proportional(size);
            painter
                .layout_no_wrap(text.to_owned(), font, Color32::WHITE)
                .size()
                .x
        };
        let count = self.tree.nodes().len();
        // The nodes shown, their boxes at the origin for now.
        let mut shown: Vec<usize> = vec![0];
        let mut next = 0;
        while let Some(&node) = shown.get(next) {
            shown.extend_from_slice(self.children(node));
            next += 1;
        }
        let mut drawn = Vec::with_capacity(shown.len());
        let mut wide = vec![0.0_f32; count];
        for &node in &shown {
            let state = &self.tree.nodes()[node];
            let same = matches!(state.after, After::Again(_));
            let sign = if same { "= " } else { "" };
            let text = format!("{sign}M{} {}", self.numbers[node], self.marking(node));
            let by = (state.by)
                .map_or_else(String::new, |(t, _)| self.transitions[t.0 as usize].clone());
            let size = Vec2::new(width(&text, 13.0) + 16.0, BOX_HEIGHT);
            wide[node] = size.x.max(width(&by, 12.0)) + GAP;
            drawn.push(Drawn {
                node,
                rect: Rect::from_min_size(Pos2::ZERO, size),
                text,
                by,
            });
        }
        // From the last level up: the children side by side, each branch as near to the ones
        // before it as no level of theirs forbids. `edges` holds, for each level of a branch, how
        // far it reaches left and right of its top node.
        let mut edges: Vec<Vec<(f32, f32)>> = vec![Vec::new(); count];
        let mut shift = vec![0.0_f32; count];
        for &node in shown.iter().rev() {
            let children = self.children(node);
            let mut all: Vec<(f32, f32)> = Vec::new();
            for &c in children {
                let branch = std::mem::take(&mut edges[c]);
                let x = (all.iter().zip(&branch))
                    .map(|(before, own)| before.1 - own.0)
                    .fold(f32::NEG_INFINITY, f32::max);
                shift[c] = if x.is_finite() { x } else { 0.0 };
                for (level, own) in branch.iter().enumerate() {
                    let (left, right) = (own.0 + shift[c], own.1 + shift[c]);
                    match all.get_mut(level) {
                        Some(edge) => *edge = (edge.0.min(left), edge.1.max(right)),
                        None => all.push((left, right)),
                    }
                }
            }
            // The node over the middle between its first and last child.
            let middle = match children {
                [first, .., last] => f32::midpoint(shift[*first], shift[*last]),
                _ => 0.0,
            };
            for &c in children {
                shift[c] -= middle;
            }
            let half = wide[node] / 2.0;
            let below = all.into_iter().map(|(l, r)| (l - middle, r - middle));
            edges[node] = std::iter::once((-half, half)).chain(below).collect();
        }
        // Down again, from shifts to places.
        let mut x = vec![0.0_f32; count];
        for d in &mut drawn {
            let state = &self.tree.nodes()[d.node];
            x[d.node] = shift[d.node] + state.parent.map_or(0.0, |p| x[p]);
            #[allow(clippy::cast_precision_loss)]
            let y = state.level as f32 * LEVEL_HEIGHT;
            d.rect = Rect::from_center_size(Pos2::new(x[d.node], y), d.rect.size());
        }
        self.drawn = drawn;
    }

    pub(super) fn drawn(&self, node: usize) -> Option<&Drawn> {
        self.drawn.iter().find(|d| d.node == node)
    }

    pub(super) fn bounds(&self) -> Rect {
        let all = |r: Rect, d: &Drawn| r.union(d.rect);
        self.drawn.iter().fold(Rect::NOTHING, all).expand(30.0)
    }

    pub(super) fn fit(&mut self, rect: Rect) {
        let bounds = self.bounds();
        let zoom = (rect.width() / bounds.width()).min(rect.height() / bounds.height());
        self.view.zoom = zoom.clamp(MIN_ZOOM, 1.5);
        self.view.pan = rect.size() / 2.0 - bounds.center().to_vec2() * self.view.zoom;
    }

    /// At first the root is at the top; a big tree goes out of the window rather than being too
    /// small to read.
    pub(super) fn start_view(&mut self, rect: Rect) {
        self.fit(rect);
        self.view.zoom = self.view.zoom.clamp(0.7, 1.2);
        self.view.pan = Vec2::new(rect.width() / 2.0, 50.0);
    }

    /// Opens or folds `node`; a repeated marking leads to its first. What was clicked stays where
    /// it is on the screen.
    pub(super) fn click(
        &mut self,
        node: usize,
        painter: &egui::Painter,
        rect: Rect,
        registry: &ArcKindRegistry,
    ) -> Result<(), SimError> {
        let before = self.drawn(node).map(|d| d.rect.center());
        let mut stays = node;
        match self.tree.nodes()[node].after {
            After::More => self.tree.open(node, registry)?,
            After::Children => {
                if !self.folded.remove(&node) {
                    self.folded.insert(node);
                }
            }
            After::Again(first) => {
                stays = first;
                let mut at = self.tree.nodes()[first].parent;
                while let Some(parent) = at {
                    self.folded.remove(&parent);
                    at = self.tree.nodes()[parent].parent;
                }
            }
            After::Dead => return Ok(()),
        }
        self.lay_out(painter);
        if let (Some(before), Some(after)) = (before, self.drawn(stays).map(|d| d.rect.center())) {
            if stays == node {
                self.view.pan -= (after - before) * self.view.zoom;
            } else {
                self.view.pan = rect.size() / 2.0 - after.to_vec2() * self.view.zoom;
            }
        }
        Ok(())
    }

    pub(super) fn draw(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        palette: &Palette,
        hovered: Option<usize>,
    ) {
        let tf = Transform {
            origin: rect.min,
            view: self.view,
        };
        let red = painter.ctx().global_style().visuals.error_fg_color;
        let zoom = self.view.zoom;
        let texts = zoom > 0.25;
        let mut at = vec![Pos2::ZERO; self.tree.nodes().len()];
        let first = hovered.map(|h| match self.tree.nodes()[h].after {
            After::Again(first) => first,
            _ => h,
        });
        for d in &self.drawn {
            let state = &self.tree.nodes()[d.node];
            let shape = Rect::from_min_max(tf.to_screen(d.rect.min), tf.to_screen(d.rect.max));
            at[d.node] = shape.center_bottom();
            if let Some(parent) = state.parent {
                let from = at[parent];
                let to = shape.center_top() - Vec2::new(0.0, tf.scale(LABEL_HEIGHT));
                if rect.intersects(Rect::from_two_pos(from, to).expand(2.0)) {
                    painter.line_segment([from, to], Stroke::new(1.0, palette.weak));
                }
            }
            if !rect.intersects(shape.expand(tf.scale(LABEL_HEIGHT + BADGE))) {
                continue;
            }
            let again = matches!(state.after, After::Again(_));
            let dead = state.after == After::Dead;
            let ink = if again { palette.weak } else { palette.ink };
            let line = match first {
                Some(f) if f == d.node || hovered == Some(d.node) => {
                    Stroke::new(2.0, palette.accent)
                }
                _ if dead => Stroke::new(2.0, red),
                _ => Stroke::new(1.0, ink),
            };
            painter.rect_filled(shape, tf.scale(6.0), palette.node_fill);
            if again {
                let [a, b, c, e] = [
                    shape.left_top(),
                    shape.right_top(),
                    shape.right_bottom(),
                    shape.left_bottom(),
                ];
                let (dash, gap) = (tf.scale(5.0).max(1.0), tf.scale(4.0).max(1.0));
                painter.extend(Shape::dashed_line(&[a, b, c, e, a], line, dash, gap));
            } else {
                painter.rect_stroke(shape, tf.scale(6.0), line, StrokeKind::Middle);
            }
            if texts {
                let big = FontId::proportional(tf.scale(13.0));
                painter.text(shape.center(), Align2::CENTER_CENTER, &d.text, big, ink);
                let above = shape.center_top() - Vec2::new(0.0, tf.scale(3.0));
                let small = FontId::proportional(tf.scale(12.0));
                painter.text(above, Align2::CENTER_BOTTOM, &d.by, small, palette.weak);
            }
            // A plus where there is more; a minus only under the pointer, to keep the rest calm.
            let opens = self.opens(d.node);
            if opens == Some(true) || (opens.is_some() && hovered == Some(d.node)) {
                let radius = tf.scale(BADGE);
                let middle = shape.center_bottom() + Vec2::new(0.0, radius);
                painter.circle(
                    middle,
                    radius,
                    palette.accent,
                    Stroke::new(1.0, palette.node_fill),
                );
                let bar = Stroke::new(tf.scale(1.6), palette.node_fill);
                painter.hline(
                    middle.x - radius * 0.5..=middle.x + radius * 0.5,
                    middle.y,
                    bar,
                );
                if opens == Some(true) {
                    painter.vline(
                        middle.x,
                        middle.y - radius * 0.5..=middle.y + radius * 0.5,
                        bar,
                    );
                }
            }
        }
    }
}
