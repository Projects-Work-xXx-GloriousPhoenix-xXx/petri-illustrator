//! Drawing copies that follow each other in a ring, and the gap of those not drawn.

use super::{Palette, Transform};
use crate::app::App;
use crate::diagram::rings;
use crate::export::{Anchor, Text};
use crate::geometry::PLACE_RADIUS;
use crate::i18n::trf;
use crate::links::Hopped;
use crate::net_copies::edge;
use eframe::egui;
use eframe::egui::{Align2, FontId, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};
use petri_core::{ObjectId, PlaceId};

/// The radius of the dots for the copies not drawn.
const DOT: f32 = 1.8;

impl App {
    /// In the box of a folded object whose copies follow each other in a ring, under its name at
    /// `name`: the first copies and the last, as cards of one size.
    pub(super) fn draw_ring_cards(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        object: ObjectId,
        name: Pos2,
        palette: &Palette,
        mut texts: Option<&mut Vec<Text>>,
    ) {
        let Some(ring) = rings::cards(&self.net, object, name) else {
            return;
        };
        let ink = Stroke::new(1.2, palette.ink);
        for (rect, number) in ring.cards {
            painter.rect(
                Rect::from_min_max(tf.to_screen(rect.min), tf.to_screen(rect.max)),
                tf.scale(4.0),
                palette.background,
                ink,
                StrokeKind::Inside,
            );
            let at = tf.to_screen(rect.center());
            let number = number.to_string();
            write(
                painter,
                tf,
                at,
                &number,
                10.5,
                palette.ink,
                texts.as_deref_mut(),
            );
        }
        for way in ring.arrows {
            let way: Vec<Pos2> = way.into_iter().map(|p| tf.to_screen(p)).collect();
            if let [.., before, end] = way[..] {
                arrow(painter, tf, [before, end], palette.ink);
            }
            painter.line(way, ink);
        }
        for dot in ring.dots {
            painter.circle_filled(tf.to_screen(dot), tf.scale(DOT), palette.ink);
        }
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
        arrow(painter, tf, [before, end], color);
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

    /// Where copies are left out in the view of the net, a box that says which.
    pub(super) fn draw_gaps(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        palette: &Palette,
        mut texts: Option<&mut Vec<Text>>,
    ) {
        const HALF: Vec2 = Vec2::new(70.0, 20.0);
        let Some(from) = self.copies_from.as_ref() else {
            return;
        };
        for gap in &from.gaps {
            let [a, b] = gap.ends;
            if !a.exists(&self.net) || !b.exists(&self.net) {
                continue;
            }
            let (a, b) = (a.position(&self.net), b.position(&self.net));
            let middle = a.lerp(b, 0.5);
            let label = trf!(
                "copies {from} … {to}",
                from = gap.copies[0],
                to = gap.copies[1]
            );
            let r = Rect::from_center_size(middle, HALF * 2.0);
            let corners = [
                r.left_top(),
                r.right_top(),
                r.right_bottom(),
                r.left_bottom(),
                r.left_top(),
            ]
            .map(|p| tf.to_screen(p));
            let dashed = Stroke::new(1.2, palette.ink);
            painter.extend(Shape::dashed_line(&corners, dashed, 5.0, 4.0));
            if gap.ring {
                let ink = Stroke::new(1.5, palette.ink);
                for (from, to, room) in [
                    (a, edge(middle, HALF, a), [PLACE_RADIUS, 0.0]),
                    (edge(middle, HALF, b), b, [0.0, PLACE_RADIUS]),
                ] {
                    let along = to - from;
                    // Too near each other for a line.
                    if along.length() < room[0] + room[1] + 10.0 {
                        continue;
                    }
                    let way = along.normalized();
                    let ends = [from + way * room[0], to - way * room[1]].map(|p| tf.to_screen(p));
                    painter.line_segment(ends, ink);
                    arrow(painter, tf, ends, palette.ink);
                }
            }
            let at = tf.to_screen(middle);
            write(
                painter,
                tf,
                at,
                &label,
                12.0,
                palette.ink,
                texts.as_deref_mut(),
            );
        }
    }
}

/// The head of an arrow at the second of `ends`, on the screen.
fn arrow(painter: &egui::Painter, tf: Transform, [from, to]: [Pos2; 2], color: egui::Color32) {
    let along = (to - from).normalized();
    let base = to - along * tf.scale(9.0);
    let across = along.rot90() * tf.scale(4.0);
    painter.add(Shape::convex_polygon(
        vec![to, base + across, base - across],
        color,
        Stroke::NONE,
    ));
}

/// `text` in the middle of `at`, on the screen; for a picture into `texts`.
fn write(
    painter: &egui::Painter,
    tf: Transform,
    at: Pos2,
    text: &str,
    size: f32,
    color: egui::Color32,
    texts: Option<&mut Vec<Text>>,
) {
    if let Some(texts) = texts {
        let at = at + Vec2::new(0.0, size * 0.35);
        let mut text = Text::new(at, text.to_owned(), size, Anchor::Middle);
        text.color = color;
        texts.push(text);
    } else {
        let font = FontId::proportional(tf.scale(size).clamp(5.0, 2.2 * size));
        painter.text(at, Align2::CENTER_CENTER, text, font, color);
    }
}
