//! Drawing the grid, and the frames, boxes and ports of objects.

use super::{Drag, GRID, Palette, Transform};
use crate::app::{App, Mode};
use crate::diagram;
use crate::diagram::{Frame, Node, Selection};
use crate::geometry::PLACE_RADIUS;
use crate::i18n::trf;
use crate::links::{Drawing, Handle, Port};
use eframe::egui;
use eframe::egui::{Align2, Color32, FontId, Pos2, Rect, Stroke, StrokeKind, Vec2};

impl App {
    /// The corners of the selected folded object's box, to stretch it by.
    pub(super) fn draw_box_corners(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        frames: &[Frame],
        palette: &Palette,
    ) {
        let Some(Selection::Object(object)) = self.single() else {
            return;
        };
        if self.mode != Mode::Edit {
            return;
        }
        let Some(frame) = (frames.iter()).find(|f| f.object == object && f.collapsed) else {
            return;
        };
        let r = frame.rect;
        for p in [
            r.left_top(),
            r.right_top(),
            r.left_bottom(),
            r.right_bottom(),
        ] {
            painter.rect(
                Rect::from_center_size(tf.to_screen(p), Vec2::splat(7.0)),
                1.0,
                palette.background,
                Stroke::new(1.5, palette.accent),
                StrokeKind::Middle,
            );
        }
    }

    /// On the selected arc its bends; on the selected link, what can be dragged; while its end is, the places it can go to.
    pub(super) fn draw_link_ends(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        links: &Drawing,
        pointer: Option<Pos2>,
        palette: &Palette,
    ) {
        let selected = self.selected_bend().map(|(_, i)| i);
        // `first` of the points is the first bend; the one selected is larger and filled.
        let handles = |points: &[Pos2], first: usize| {
            for (i, &p) in points.iter().enumerate() {
                let chosen = selected.is_some_and(|s| s + first == i);
                let (side, fill) = if chosen {
                    (11.0, palette.accent)
                } else {
                    (7.0, palette.background)
                };
                painter.rect(
                    Rect::from_center_size(tf.to_screen(p), Vec2::splat(side)),
                    1.0,
                    fill,
                    Stroke::new(1.5, palette.accent),
                    StrokeKind::Middle,
                );
            }
        };
        let reference = match self.single() {
            Some(Selection::Link(reference)) => reference,
            Some(Selection::Arc(arc)) if arc < self.net.arcs.len() => {
                handles(&diagram::bends(&self.net, &self.net.arcs[arc]), 0);
                return;
            }
            _ => return,
        };
        let Some(line) = links.line(reference) else {
            return;
        };
        // Before the bends is the end at the reference place.
        handles(&line.points, 1);
        let dragging = matches!(self.drag, Some(Drag::Link))
            && self.link_drag.as_slice() == [(reference, Handle::To)];
        if !dragging {
            return;
        }
        if let Some(pointer) = pointer {
            painter.line_segment(
                [tf.to_screen(line.points[0]), tf.to_screen(pointer)],
                Stroke::new(1.0, palette.accent.gamma_multiply(0.5)),
            );
        }
        let ring = Stroke::new(2.0, palette.accent);
        let target = self.net.resolve(reference);
        for i in 0..self.net.places.len() {
            let p = diagram::place_id(i);
            let node = Node::Place(p);
            if p != reference && self.net.resolve(p) == target && node.visible(&self.net) {
                let at = tf.to_screen(node.position(&self.net));
                painter.circle_stroke(at, tf.scale(PLACE_RADIUS + 5.0), ring);
            }
        }
        for port in &links.ports {
            if port.place != reference && self.net.resolve(port.place) == target {
                let at = tf.to_screen(port.at);
                painter.circle_stroke(at, tf.scale(diagram::PORT_RADIUS + 4.0), ring);
            }
        }
    }

    /// The handles at the ends of the selected arc, full where the user has chosen the place.
    pub(super) fn draw_arc_ends(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        paths: &[diagram::ArcPath],
        palette: &Palette,
    ) {
        let arc = match self.single() {
            Some(Selection::Arc(arc)) if self.mode == Mode::Edit && arc < paths.len() => arc,
            _ => return,
        };
        let points = &paths[arc].points;
        let (Some(&start), Some(&end)) = (points.first(), points.last()) else {
            return;
        };
        let arc = &self.net.arcs[arc];
        let ends = diagram::ends(&self.net, arc);
        for (at, target) in [(start, false), (end, true)] {
            let chosen = match diagram::end_node(arc, target) {
                Node::Place(_) => ends.place,
                Node::Transition(_) => ends.transition,
            };
            let fill = if chosen.is_some() {
                palette.accent
            } else {
                palette.background
            };
            let ring = Stroke::new(1.5, palette.accent);
            painter.circle(tf.to_screen(at), 4.5, fill, ring);
        }
    }

    /// Behind the box of an object ×N the edges of one or two more, as in a stack of cards; under
    /// the arcs and links, which end at the box itself.
    fn draw_stacks(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        frames: &[Frame],
        palette: &Palette,
    ) {
        for frame in frames.iter().filter(|f| f.collapsed) {
            // Of a ring the box itself shows the copies.
            if diagram::rings::in_ring(&self.net, frame.object) {
                continue;
            }
            let color = if self.is_selected(Selection::Object(frame.object)) {
                palette.accent
            } else {
                palette.ink
            };
            let count = self.net.objects[frame.object.0 as usize].count;
            for rect in diagram::stacked(frame.rect, count) {
                painter.rect(
                    Rect::from_min_max(tf.to_screen(rect.min), tf.to_screen(rect.max)),
                    tf.scale(6.0),
                    palette.node_fill,
                    Stroke::new(1.2, color),
                    StrokeKind::Inside,
                );
            }
        }
    }

    /// Frames of open objects (`collapsed` false, under the arcs), or the boxes of collapsed
    /// ones (`collapsed` true, over the arcs that reach them).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_frames(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        frames: &[Frame],
        palette: &Palette,
        collapsed: bool,
        ports: &[Port],
        mut texts: Option<&mut Vec<crate::export::Text>>,
    ) {
        use crate::export::{Anchor, Text};
        let font = FontId::proportional(tf.scale(13.0).clamp(7.0, 28.0));
        let small = FontId::proportional(tf.scale(10.5).clamp(6.0, 23.0));
        if !collapsed {
            self.draw_stacks(painter, tf, frames, palette);
        }
        for frame in frames.iter().filter(|f| f.collapsed == collapsed) {
            let object = &self.net.objects[frame.object.0 as usize];
            let name = self.object_title(object);
            let selected = self.is_selected(Selection::Object(frame.object));
            let color = if selected {
                palette.accent
            } else {
                palette.weak
            };
            let stroke = Stroke::new(if selected { 2.0 } else { 1.2 }, color);
            let rect =
                Rect::from_min_max(tf.to_screen(frame.rect.min), tf.to_screen(frame.rect.max));
            let title =
                Rect::from_min_max(tf.to_screen(frame.title.min), tf.to_screen(frame.title.max));
            let radius = tf.scale(6.0);
            let mut priority = if object.priority != 0
                || self.show_zero_parameters
                || diagram::object_priority_decides(&self.net, frame.object)
            {
                format!("p = {}", object.priority)
            } else {
                String::new()
            };
            if let Some(template) = &object.template {
                let sep = if priority.is_empty() { "" } else { ", " };
                priority = format!("{template}{sep}{priority}");
            }
            if self.mode == Mode::Simulate && object.count > 1 {
                let copy = trf!("copy {n}", n = self.sim.copy(&self.net, frame.object));
                let sep = if priority.is_empty() { "" } else { ", " };
                priority = format!("{priority}{sep}{copy}");
            }
            if frame.collapsed {
                painter.rect(
                    rect,
                    radius,
                    palette.node_fill,
                    Stroke::new(
                        stroke.width + 0.5,
                        if selected {
                            palette.accent
                        } else {
                            palette.ink
                        },
                    ),
                    StrokeKind::Inside,
                );
                let name_at = crate::links::name_center(&self.net, frame.object, frame.rect, ports);
                let (object_id, texts_of) = (frame.object, texts.as_deref_mut());
                self.draw_ring_cards(painter, tf, object_id, name_at, palette, texts_of);
                let middle = tf.to_screen(name_at);
                let up = if priority.is_empty() {
                    0.0
                } else {
                    tf.scale(7.0)
                };
                if let Some(texts) = texts.as_deref_mut() {
                    // For a picture: SVG text, centred whatever font draws it.
                    let at = middle + Vec2::new(0.0, 4.5 - up);
                    texts.push(Text::new(at, name.clone(), 13.0, Anchor::Middle));
                    if !priority.is_empty() {
                        let mut kind = Text::new(
                            middle + Vec2::new(0.0, 14.0),
                            priority,
                            10.5,
                            Anchor::Middle,
                        );
                        kind.color = palette.weak;
                        texts.push(kind);
                    }
                    continue;
                }
                painter.text(
                    middle - Vec2::new(0.0, up),
                    Align2::CENTER_CENTER,
                    &name,
                    font.clone(),
                    palette.ink,
                );
                if !priority.is_empty() {
                    painter.text(
                        middle + Vec2::new(0.0, tf.scale(10.0)),
                        Align2::CENTER_CENTER,
                        priority,
                        small.clone(),
                        palette.weak,
                    );
                }
            } else {
                // White in a figure, tinted on the canvas.
                let fill = if self.textbook {
                    Color32::WHITE
                } else {
                    palette.accent.gamma_multiply(0.04)
                };
                painter.rect(rect, radius, fill, stroke, StrokeKind::Inside);
                let pad = tf.scale(6.0);
                if let Some(texts) = texts.as_deref_mut() {
                    // For a picture: the name and the template in one line of SVG text, so
                    // that a wider font does not run them together.
                    let at = Pos2::new(title.min.x + pad, title.center().y + 4.5);
                    let mut heading = Text::new(at, name.clone(), 13.0, Anchor::Start);
                    heading.color = if selected {
                        palette.accent
                    } else {
                        palette.ink
                    };
                    if !priority.is_empty() {
                        heading.suffix = Some((priority, 10.5, palette.weak));
                    }
                    texts.push(heading);
                    continue;
                }
                let left = painter.text(
                    Pos2::new(title.min.x + pad, title.center().y),
                    Align2::LEFT_CENTER,
                    &name,
                    font.clone(),
                    if selected {
                        palette.accent
                    } else {
                        palette.ink
                    },
                );
                if !priority.is_empty() {
                    painter.text(
                        Pos2::new(left.max.x + pad, title.center().y),
                        Align2::LEFT_CENTER,
                        priority,
                        small.clone(),
                        palette.weak,
                    );
                }
            }
        }
    }

    pub(super) fn draw_ports(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        ports: &[Port],
        palette: &Palette,
        mut texts: Option<&mut Vec<crate::export::Text>>,
    ) {
        use crate::export::{Anchor, Text};
        let small = FontId::proportional(tf.scale(10.5).clamp(6.0, 23.0));
        for port in ports {
            let at = tf.to_screen(port.at);
            let r = tf.scale(diagram::PORT_RADIUS);
            let fill = if self.textbook {
                Color32::from_gray(0xc8)
            } else {
                palette.node_fill
            };
            // In the colours of its place, as that is drawn.
            let own = self.net.place_color(port.place);
            let fill = own.fill.map_or(fill, crate::colors_ui::shown);
            let edge = own.outline.map_or(palette.ink, crate::colors_ui::shown);
            painter.circle(at, r, fill, Stroke::new(1.3, edge));
            // Coloured as the links, apart from the object's name; grey in a figure.
            let ink = if self.textbook {
                Color32::from_gray(0x60)
            } else {
                palette.accent
            };
            // Inside the box, clear of the lines outside.
            let gap = r + tf.scale(crate::links::LABEL_GAP);
            let row = tf.scale(3.0);
            let (offset, align) = if port.outward.x < 0.0 {
                (Vec2::new(gap, 0.0), Align2::LEFT_CENTER)
            } else if port.outward.x > 0.0 {
                (Vec2::new(-gap, 0.0), Align2::RIGHT_CENTER)
            } else if port.outward.y < 0.0 {
                (Vec2::new(gap, row), Align2::LEFT_TOP)
            } else {
                (Vec2::new(gap, -row), Align2::LEFT_BOTTOM)
            };
            if let Some(texts) = texts.as_deref_mut() {
                // For a picture: SVG text, held at the port whatever font draws it.
                let baseline = match align.y() {
                    egui::Align::Min => 9.5,
                    egui::Align::Center => 3.8,
                    egui::Align::Max => -2.0,
                };
                let anchor = if align.x() == egui::Align::Max {
                    Anchor::End
                } else {
                    Anchor::Start
                };
                let at = at + offset + Vec2::new(0.0, baseline);
                let mut label = Text::new(at, port.label.clone(), crate::links::SMALL_SIZE, anchor);
                label.color = ink;
                texts.push(label);
                continue;
            }
            painter.text(at + offset, align, &port.label, small.clone(), ink);
        }
    }
}

pub(super) fn draw_grid(painter: &egui::Painter, rect: Rect, tf: Transform, palette: &Palette) {
    let step = tf.scale(GRID);
    if step < 8.0 {
        return;
    }
    let stroke = Stroke::new(1.0, palette.grid);
    let top_left = tf.to_diagram(rect.min);
    let mut x = (top_left.x / GRID).floor() * GRID;
    while tf.to_screen(Pos2::new(x, 0.0)).x <= rect.max.x {
        let sx = tf.to_screen(Pos2::new(x, 0.0)).x;
        painter.vline(sx, rect.y_range(), stroke);
        x += GRID;
    }
    let mut y = (top_left.y / GRID).floor() * GRID;
    while tf.to_screen(Pos2::new(0.0, y)).y <= rect.max.y {
        let sy = tf.to_screen(Pos2::new(0.0, y)).y;
        painter.hline(rect.x_range(), sy, stroke);
        y += GRID;
    }
}

/// The origin of the grid: its two axes a little stronger than the grid, and a small sight at
/// (0, 0), drawn at any zoom.
pub(super) fn draw_origin(painter: &egui::Painter, rect: Rect, tf: Transform, palette: &Palette) {
    let o = tf.to_screen(Pos2::ZERO);
    let axis = Stroke::new(1.0, palette.weak.gamma_multiply(0.3));
    if rect.x_range().contains(o.x) {
        painter.vline(o.x, rect.y_range(), axis);
    }
    if rect.y_range().contains(o.y) {
        painter.hline(rect.x_range(), o.y, axis);
    }
    if rect.expand(12.0).contains(o) {
        let sight = Stroke::new(1.5, palette.weak);
        painter.circle_stroke(o, 5.0, sight);
        painter.hline((o.x - 10.0)..=(o.x + 10.0), o.y, sight);
        painter.vline(o.x, (o.y - 10.0)..=(o.y + 10.0), sight);
    }
}
