//! Drawing places and transitions.

use super::node_labels::{delay_named, delay_text, signed};
use super::{Palette, Transform};
use crate::app::{App, Mode};
use crate::diagram::{Node, Selection};
use crate::geometry::PLACE_RADIUS;
use crate::{diagram, geometry};
use eframe::egui;
use eframe::egui::{Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};
use petri_core::TransitionId;

impl App {
    pub(super) fn draw_nodes(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        hovered: Option<Node>,
        palette: &Palette,
    ) {
        let enabled = if self.mode == Mode::Play {
            self.enabled()
        } else {
            Vec::new()
        };
        let running = if self.mode == Mode::Simulate {
            self.sim.marking()
        } else {
            None
        };
        let shared = diagram::shared_places(&self.net);
        for node in diagram::nodes(&self.net) {
            if !node.visible(&self.net) {
                continue;
            }
            let selected = self.is_selected(Selection::Node(node)) || self.arc_from == Some(node);
            let width = match (selected, hovered == Some(node)) {
                (true, _) => 2.5,
                (false, true) => 2.2,
                _ => 1.5,
            };
            let outline = Stroke::new(
                width,
                if selected {
                    palette.accent
                } else {
                    palette.ink
                },
            );
            let center = tf.to_screen(node.position(&self.net));

            match node {
                Node::Place(id) => {
                    let radius = tf.scale(PLACE_RADIUS);
                    let reference =
                        self.net.places[id.0 as usize].reference.is_some() || self.is_input(id);
                    if self.textbook {
                        // Places shared with other objects (ports) are shaded.
                        let port = reference || shared.contains(&id);
                        let fill = if port {
                            Color32::from_gray(0xc8)
                        } else {
                            palette.node_fill
                        };
                        painter.circle(center, radius, fill, Stroke::new(1.6, palette.ink));
                    } else if reference {
                        // A template's inputs are reference places in its instances.
                        // A reference place: a dashed circle, with the tokens of its place.
                        painter.circle_filled(center, radius, palette.node_fill);
                        painter.extend(dashed_circle(center, radius, outline, tf.scale(5.0)));
                    } else {
                        painter.circle(center, radius, palette.node_fill, outline);
                        if shared.contains(&id) {
                            // A place other objects use through reference places: a double
                            // outline.
                            let inner = Stroke::new(outline.width * 0.8, outline.color);
                            painter.circle_stroke(center, radius - tf.scale(2.2), inner);
                        }
                    }
                    let id = if self.mode == Mode::Simulate {
                        let shown = |o| self.sim.copy(&self.net, o) as usize - 1;
                        self.net.resolve_in(id, |o| Some(shown(o)))
                    } else {
                        self.net.resolve(id)
                    };
                    let tokens = match self.mode {
                        // In a figure the tokens of a shared place are drawn at its owner.
                        Mode::Edit if self.textbook && reference => 0,
                        Mode::Edit => self.net.places[id.0 as usize].initial_tokens,
                        Mode::Play => self.marking.get(id).unwrap_or(0),
                        Mode::Simulate => running
                            .as_ref()
                            .map_or(self.net.places[id.0 as usize].initial_tokens, |m| {
                                m.get(id).unwrap_or(0)
                            }),
                    };
                    draw_tokens(painter, tf, center, tokens, palette.ink);
                }
                Node::Transition(id) => {
                    let size = match node.shape(&self.net) {
                        geometry::NodeShape::Box { half, .. } => half * 2.0,
                        geometry::NodeShape::Circle { radius, .. } => Vec2::splat(radius * 2.0),
                    };
                    let rect = Rect::from_center_size(center, size * tf.view.zoom);
                    let rank = enabled.iter().position(|&t| t == id);
                    let fill = match rank {
                        Some(0) => palette.preferred,
                        Some(_) => palette.enabled,
                        None if self.mode == Mode::Simulate && self.sim.firing_count(id) > 0 => {
                            palette.preferred
                        }
                        None => palette.bar,
                    };
                    painter.rect_filled(rect, tf.scale(1.5), fill);
                    if palette.bar_outlined && fill == palette.bar {
                        painter.rect_stroke(
                            rect,
                            tf.scale(1.5),
                            Stroke::new(1.5, palette.ink),
                            StrokeKind::Inside,
                        );
                    }
                    if self.mode == Mode::Simulate {
                        draw_firings(painter, tf, rect, self.sim.firing_count(id) as u64, palette);
                    }
                    if selected || hovered == Some(node) {
                        painter.rect_stroke(
                            rect.expand(tf.scale(2.0)),
                            tf.scale(2.5),
                            outline,
                            StrokeKind::Outside,
                        );
                    }
                }
            }
        }
    }

    /// Lines of a node's label: its name, and for a transition with a priority, the priority.
    pub(super) fn label_lines(&self, node: Node) -> Vec<(String, bool)> {
        let mut lines = vec![(node.name(&self.net).to_owned(), false)];
        if let Node::Transition(id) = node {
            let transition = &self.net.transitions[id.0 as usize];
            let all = self.show_zero_parameters;
            // What the copies of its object differ in is called by the parameter's name, or in
            // a run, has the value of the copy shown.
            let (delay, priority) = self.of_copies(id);
            if let Some(delay) = delay {
                lines.push((delay, true));
            } else if all || transition.delay.mean() != 0.0 {
                lines.push((delay_text(&transition.delay), true));
            }
            // A priority of 0 too where it decides a conflict, as against a higher one.
            if let Some(priority) = priority {
                lines.push((priority, true));
            } else if all || transition.priority != 0 || diagram::priority_decides(&self.net, id) {
                lines.push((format!("p = {}", transition.priority), true));
            }
            #[allow(clippy::float_cmp)]
            if all || transition.probability != 1.0 {
                lines.push((format!("r = {}", transition.probability), true));
            }
            if let Some(dynamic) = self.dynamic_priority(id) {
                lines.push((format!("D = {}", signed(dynamic)), true));
            }
        }
        lines
    }

    /// The lines of the delay and the priority of `t` where the copies of an object around it
    /// have some of their own.
    fn of_copies(&self, t: TransitionId) -> (Option<String>, Option<String>) {
        use petri_core::{Element, ParameterTarget, ParameterValue};
        let (mut delay, mut priority) = (None, None);
        let transition = &self.net.transitions[t.0 as usize];
        let around = (transition.object.into_iter()).chain(
            transition
                .object
                .into_iter()
                .flat_map(|o| self.net.ancestors(o)),
        );
        for o in around {
            if self.net.objects[o.0 as usize].copies.is_empty() {
                continue;
            }
            for (parameter, own) in self.net.copy_values(o) {
                if own.element != Element::Transition(t) {
                    continue;
                }
                let shown = (self.mode == Mode::Simulate).then(|| {
                    let copy = self.sim.copy(&self.net, o) as usize - 1;
                    own.values.get(copy).copied().flatten()
                });
                match parameter.target {
                    ParameterTarget::Delay { .. } => {
                        let laws: Vec<_> = std::iter::once(&transition.delay)
                            .chain(own.values.iter().flatten().filter_map(|v| match v {
                                ParameterValue::Delay(d) => Some(d),
                                _ => None,
                            }))
                            .collect();
                        delay = Some(match shown {
                            None => delay_named(&laws, &parameter.name),
                            Some(Some(ParameterValue::Delay(d))) => delay_text(d),
                            Some(_) => delay_text(&transition.delay),
                        });
                    }
                    ParameterTarget::Priority { .. } => {
                        priority = Some(match shown {
                            None => format!("p = {}", parameter.name),
                            Some(Some(ParameterValue::Number(n))) => format!("p = {n}"),
                            Some(_) => format!("p = {}", transition.priority),
                        });
                    }
                    _ => {}
                }
            }
        }
        (delay, priority)
    }
}

/// Firings in progress, drawn on the transition's bar: one dot each, up to three along the bar,
/// more as a number. (A firing takes tokens from all its input places at once, so it is one
/// dot, however many tokens it took.)
fn draw_firings(
    painter: &egui::Painter,
    tf: Transform,
    bar: Rect,
    firings: u64,
    palette: &Palette,
) {
    if firings == 0 {
        return;
    }
    let along = if bar.height() >= bar.width() {
        Vec2::Y
    } else {
        Vec2::X
    };
    if firings <= 3 {
        #[allow(clippy::cast_precision_loss)]
        let first = -(firings as f32 - 1.0) / 2.0;
        for i in 0..firings {
            #[allow(clippy::cast_precision_loss)]
            let offset = (first + i as f32) * tf.scale(9.0);
            painter.circle_filled(
                bar.center() + along * offset,
                tf.scale(2.6),
                palette.background,
            );
        }
    } else {
        let size = tf.scale(10.0).clamp(6.0, 24.0);
        let count = crate::numbers::compact(firings);
        painter.add(firings_label(painter, bar, count, size, palette.background));
    }
}

/// The number of firings in progress inside a transition's bar: short (`456`, `1.2k`), along the
/// bar (read upwards in an upright one), and smaller than `size` if it would not fit.
pub(super) fn firings_label(
    painter: &egui::Painter,
    bar: Rect,
    text: String,
    size: f32,
    color: Color32,
) -> egui::epaint::TextShape {
    let upright = bar.height() > bar.width();
    let (long, short) = if upright {
        (bar.height(), bar.width())
    } else {
        (bar.width(), bar.height())
    };
    // Glyphs a little smaller than the font's line keep clear of the bar's sides.
    let mut size = size.min(short * 0.9);
    let mut galley = painter.layout_no_wrap(text.clone(), FontId::proportional(size), color);
    let room = long * 0.85;
    if galley.size().x > room {
        size *= room / galley.size().x;
        galley = painter.layout_no_wrap(text, FontId::proportional(size), color);
    }
    let angle = if upright {
        -std::f32::consts::FRAC_PI_2
    } else {
        0.0
    };
    egui::epaint::TextShape::new(bar.center() - galley.size() / 2.0, galley, color)
        .with_angle_and_anchor(angle, Align2::CENTER_CENTER)
}

/// Where the dots of `tokens` tokens go, relative to the place's centre, in diagram units;
/// empty above nine (then the number is drawn instead).
fn token_dots(tokens: u64) -> Vec<Vec2> {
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

/// Up to nine tokens are drawn as dots, more as a number.
fn draw_tokens(painter: &egui::Painter, tf: Transform, center: Pos2, tokens: u64, color: Color32) {
    if tokens == 0 {
        return;
    }
    let dots = token_dots(tokens);
    if dots.is_empty() {
        // Short text, so that it fits the circle: 1.5k, 100M, …
        let text = crate::numbers::compact(tokens);
        let size = match text.chars().count() {
            0..=2 => 13.0,
            3 => 11.5,
            _ => 10.0,
        };
        painter.text(
            center,
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(tf.scale(size).clamp(6.0, 30.0)),
            color,
        );
        return;
    }
    let radius = if tokens > 5 { 2.6 } else { 3.2 };
    for dot in dots {
        painter.circle_filled(center + dot * tf.view.zoom, tf.scale(radius), color);
    }
}

/// A dashed circle, for reference places.
fn dashed_circle(center: Pos2, radius: f32, stroke: Stroke, dash: f32) -> Vec<Shape> {
    let circumference = std::f32::consts::TAU * radius;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let steps = ((circumference / dash).round() as usize).max(8) * 2;
    let points: Vec<Pos2> = (0..=steps)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)]
            let angle = i as f32 / steps as f32 * std::f32::consts::TAU;
            center + Vec2::angled(angle) * radius
        })
        .collect();
    points
        .windows(2)
        .step_by(2)
        .map(|w| Shape::line_segment([w[0], w[1]], stroke))
        .collect()
}
