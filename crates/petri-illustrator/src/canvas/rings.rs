//! Drawing copies that follow each other in a ring, and the gap of those not drawn.

use super::{Palette, Transform};
use crate::app::App;
use crate::diagram::{Frame, Selection, rings};
use crate::export::{Anchor, Text};
use crate::links::Hopped;
use eframe::egui;
use eframe::egui::{Align2, FontId, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};
use petri_core::PlaceId;

/// The dots for the copies not drawn.
const DOT: f32 = 2.4;

impl App {
    /// Around the box of an object whose copies follow each other in a ring, the cards of the
    /// others and dots between them. Returns whether it is one.
    pub(super) fn draw_ring_cards(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        frame: &Frame,
        palette: &Palette,
        mut texts: Option<&mut Vec<Text>>,
    ) -> bool {
        if !rings::in_ring(&self.net, frame.object) {
            return false;
        }
        let color = if self.is_selected(Selection::Object(frame.object)) {
            palette.accent
        } else {
            palette.ink
        };
        let ring = rings::cards(frame.rect, self.net.objects[frame.object.0 as usize].count);
        for (rect, number) in ring.cards {
            painter.rect(
                Rect::from_min_max(tf.to_screen(rect.min), tf.to_screen(rect.max)),
                tf.scale(6.0),
                palette.node_fill,
                Stroke::new(1.2, color),
                StrokeKind::Inside,
            );
            let at = tf.to_screen(rect.center());
            if let Some(texts) = texts.as_deref_mut() {
                let at = at + Vec2::new(0.0, 4.0);
                let mut text = Text::new(at, number.to_string(), 11.5, Anchor::Middle);
                text.color = palette.weak;
                texts.push(text);
            } else {
                let font = FontId::proportional(tf.scale(11.5).clamp(6.0, 25.0));
                painter.text(at, Align2::CENTER_CENTER, number, font, palette.weak);
            }
        }
        for dot in ring.dots {
            painter.circle_filled(tf.to_screen(dot), tf.scale(DOT), color);
        }
        true
    }

    /// On the line that leads to the next copy, an arrow at its end and the order of the copies
    /// under the frame.
    pub(super) fn draw_ring_order(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        reference: PlaceId,
        line: &Hopped,
        palette: &Palette,
        texts: Option<&mut Vec<Text>>,
    ) {
        let Some(order) = rings::order(&self.net, reference) else {
            return;
        };
        let points: Vec<Pos2> = line.points.iter().map(|&p| tf.to_screen(p)).collect();
        let [.., before, end] = points[..] else {
            return;
        };
        let color = self.link_stroke(reference, palette).color;
        let (along, side) = ((end - before).normalized(), tf.scale(4.0));
        let base = end - along * tf.scale(9.0);
        let across = along.rot90() * side;
        painter.add(Shape::convex_polygon(
            vec![end, base + across, base - across],
            color,
            Stroke::NONE,
        ));
        // On its longest part, where it is under the frame.
        let Some(part) = (points.windows(2))
            .max_by(|a, b| a[0].distance_sq(a[1]).total_cmp(&b[0].distance_sq(b[1])))
        else {
            return;
        };
        let at = part[0].lerp(part[1], 0.5) + Vec2::new(0.0, tf.scale(6.0));
        if let Some(texts) = texts {
            let mut text = Text::new(at + Vec2::new(0.0, 9.0), order, 10.5, Anchor::Middle);
            text.color = palette.weak;
            texts.push(text);
        } else {
            let font = FontId::proportional(tf.scale(10.5).clamp(6.0, 23.0));
            painter.text(at, Align2::CENTER_TOP, order, font, palette.weak);
        }
    }

    /// Dots where copies are left out in the view of the net.
    pub(super) fn draw_gaps(&self, painter: &egui::Painter, tf: Transform, palette: &Palette) {
        let Some(from) = self.copies_from.as_ref() else {
            return;
        };
        for [a, b] in &from.gaps {
            if !a.exists(&self.net) || !b.exists(&self.net) {
                continue;
            }
            let (a, b) = (a.position(&self.net), b.position(&self.net));
            let way = (b - a).normalized() * 18.0;
            for k in [-1.0, 0.0, 1.0] {
                let at = a.lerp(b, 0.5) + way * k;
                painter.circle_filled(tf.to_screen(at), tf.scale(4.0), palette.ink);
            }
        }
    }
}
