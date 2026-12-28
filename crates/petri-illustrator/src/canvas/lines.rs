//! Drawing arcs, links and their crossings.

mod arc_line;

pub(crate) use arc_line::draw_arc_line;
use arc_line::{circle_radius, draw_arc, draw_hops};

use super::{Drag, PICK_DISTANCE, Palette, Transform};
use crate::app::{App, Mode, Tool};
use crate::diagram::{ArcPath, Node, Selection};
use crate::links::{Crossing, Drawing, Hopped, Line};
use crate::token_colours::{Beside, Taken, arc_parts, draw_arc_tokens, with_names};
use crate::{diagram, geometry};
use eframe::egui;
use eframe::egui::{Pos2, Rect, Shape, Stroke};
use petri_core::{Arc, CrossingStyle, Direction, PlaceId};

/// The lines of the net as they are drawn.
pub(super) struct Lines {
    /// Those of the arcs, by arc index.
    pub(super) arcs: Vec<Hopped>,
    /// Those of the links shown, by reference place.
    pub(super) links: Vec<(PlaceId, Hopped)>,
    /// Where they cross, each with the arc or link whose colour a mark there has.
    pub(super) crossings: Vec<(Crossing, Selection)>,
}

impl App {
    /// Whether the line of a link is drawn: always between boxes in the folded view, else with
    /// "Show links", or if it or one of the things it joins is selected or hovered.
    pub(crate) fn link_shown(&self, line: &Line, hovered: Option<Node>) -> bool {
        if self.show_links
            || self.net.view == petri_core::View::Folded
            || self.net.next_copy_of(line.reference).is_some()
            || self.is_selected(Selection::Link(line.reference))
            || (self.selected_crossing())
                .is_some_and(|(ids, _)| ids.contains(&petri_core::LineId::Link(line.reference)))
        {
            return true;
        }
        [line.reference, line.to].into_iter().any(|p| {
            let node = Node::Place(p);
            hovered == Some(node)
                || self.is_selected(Selection::Node(node))
                || (node.object(&self.net)).is_some_and(|o| self.is_selected(Selection::Object(o)))
        })
    }

    /// The lines of the arcs and of the links shown, with their crossings.
    pub(super) fn lines(&self, paths: &[ArcPath], links: &Drawing, hovered: Option<Node>) -> Lines {
        let shown: Vec<&Line> = (links.lines.iter())
            .filter(|l| self.link_shown(l, hovered))
            .collect();
        let tracks = crate::links::tracks(&self.net, paths, &shown);
        let mut crossings =
            crate::links::styled_crossings(&self.net, &tracks, self.usual_crossings());
        self.leave_seen(&mut crossings, paths);
        let mut arcs = crate::links::hopping(&tracks, &crossings);
        let lines = arcs.split_off(paths.len());
        let marks = (crossings.into_iter())
            .map(|c| {
                let line = c.marked(&tracks);
                let line = (line.checked_sub(paths.len())).map_or(Selection::Arc(line), |i| {
                    Selection::Link(shown[i].reference)
                });
                (c, line)
            })
            .collect();
        Lines {
            arcs,
            links: shown.iter().map(|l| l.reference).zip(lines).collect(),
            crossings: marks,
        }
    }

    /// Takes out the crossings under the circles of dynamic-priority arcs, which are not seen: a
    /// mark there would lie on the number.
    pub(crate) fn leave_seen(&self, crossings: &mut Vec<Crossing>, paths: &[ArcPath]) {
        let circles: Vec<(Pos2, f32)> = (self.net.arcs.iter().zip(paths))
            .filter(|(a, _)| a.kind == "dynamic-priority" && a.direction == Direction::Input)
            .filter_map(|(arc, path)| {
                let (middle, _) = geometry::middle(&path.points)?;
                let weight = match self.weight_parameter(arc) {
                    Some(_) => 1,
                    None => *arc.clone().only_weight(),
                };
                Some((middle, circle_radius(weight)))
            })
            .collect();
        crossings.retain(|c| circles.iter().all(|(at, r)| at.distance(c.at) > *r));
    }

    /// The marks where lines cross, over the lines.
    pub(super) fn draw_crossings(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        lines: &Lines,
        palette: &Palette,
    ) {
        for (crossing, line) in &lines.crossings {
            let color = match *line {
                Selection::Arc(i) => self.arc_stroke(i, palette).color,
                Selection::Link(r) => self.link_stroke(r, palette).color,
                Selection::Node(_) | Selection::Object(_) => continue,
            };
            let at = tf.to_screen(crossing.at);
            let radius = tf.scale(crossing.size / 2.0);
            match crossing.style {
                CrossingStyle::Hops | CrossingStyle::Plain => {}
                CrossingStyle::Dots => {
                    painter.circle_filled(at, radius, color);
                }
                // Not filled: the lines show in it.
                CrossingStyle::Circles => {
                    painter.circle_stroke(at, radius, Stroke::new(1.4, color));
                }
                // Halfway between the lines, not to be taken for one of them.
                CrossingStyle::Crosses => {
                    let arm = crossing.axis * (1.5 * radius);
                    for arm in [arm, arm.rot90()] {
                        painter.line_segment([at - arm, at + arm], Stroke::new(1.8, color));
                    }
                }
            }
        }
    }

    /// Rings round the crossing selected and the one under the pointer, which a click selects.
    pub(super) fn draw_crossing_rings(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        lines: &Lines,
        pointer: Option<Pos2>,
        palette: &Palette,
    ) {
        let all = || lines.crossings.iter().map(|(c, _)| c);
        let ring = |c: &Crossing, stroke: Stroke| {
            painter.circle_stroke(tf.to_screen(c.at), tf.scale(c.size / 2.0) + 5.0, stroke);
        };
        let selected = self.selected_crossing();
        if let Some(c) = all().find(|c| selected == Some((c.ids, c.nth))) {
            ring(c, Stroke::new(2.0, palette.accent));
        }
        let picks = self.mode == Mode::Edit && self.tool == Tool::Select && self.drag.is_none();
        if let Some(p) = pointer.filter(|_| picks)
            && let Some(c) =
                crate::crossings_ui::crossing_at(all(), p, PICK_DISTANCE / self.view.zoom)
        {
            ring(c, Stroke::new(1.0, palette.accent));
        }
    }

    fn arc_stroke(&self, i: usize, palette: &Palette) -> Stroke {
        let selected = self.is_selected(Selection::Arc(i));
        let color = match self.net.arcs[i].color {
            None if selected => palette.accent,
            None => palette.ink,
            Some(color) => crate::colors_ui::shown(color),
        };
        Stroke::new(if selected { 2.5 } else { 1.4 }, color)
    }

    pub(super) fn link_stroke(&self, reference: PlaceId, palette: &Palette) -> Stroke {
        let own = self.net.places[reference.0 as usize].line.color;
        let own = own.map(crate::colors_ui::shown);
        if self.is_selected(Selection::Link(reference)) {
            Stroke::new(2.5, own.unwrap_or(palette.accent))
        } else {
            // Paler than what is selected, but opaque: the marks of crossings lie on the lines.
            let usual = palette.background.lerp_to_gamma(palette.accent, 0.8);
            Stroke::new(1.5, own.unwrap_or(usual))
        }
    }

    pub(super) fn draw_links(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        lines: &[(PlaceId, Hopped)],
        palette: &Palette,
        mut texts: Option<&mut Vec<crate::export::Text>>,
    ) {
        for (reference, line) in lines {
            self.draw_ring_order(painter, tf, *reference, line, palette, texts.as_deref_mut());
            let stroke = self.link_stroke(*reference, palette);
            let points: Vec<Pos2> = line.points.iter().map(|&p| tf.to_screen(p)).collect();
            // As a selected arc: on a wide band, its own colour kept.
            if self.is_selected(Selection::Link(*reference))
                && self.net.places[reference.0 as usize].line.color.is_some()
            {
                let band = Stroke::new(9.0, palette.accent.gamma_multiply(0.3));
                painter.line(points.clone(), band);
            }
            draw_hops(painter, line, &points, stroke);
            painter.extend(Shape::dashed_line(
                &points,
                stroke,
                tf.scale(3.0),
                tf.scale(4.0),
            ));
        }
    }

    pub(super) fn draw_arcs(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        paths: &[ArcPath],
        lines: &[Hopped],
        palette: &Palette,
    ) {
        for i in diagram::drawing_order(&self.net.arcs) {
            let (arc, path) = (&self.net.arcs[i], &paths[i]);
            if path.points.len() < 2 {
                continue;
            }
            let selected = self.is_selected(Selection::Arc(i));
            // A selected arc with a colour of its own keeps it, on a wide band: the colour is
            // chosen while the arc is selected.
            if selected && arc.color.is_some() {
                let band = Stroke::new(9.0, palette.accent.gamma_multiply(0.3));
                let points = lines[i].points.iter().map(|&p| tf.to_screen(p)).collect();
                painter.line(points, band);
            }
            let stroke = self.arc_stroke(i, palette);
            let parameter = self.weight_parameter(arc);
            draw_arc(
                painter, tf, arc, path, &lines[i], parameter, stroke, palette,
            );
        }
    }

    /// Draws which tokens the arcs are about, those with coloured ones: over the lines, clear of
    /// the nodes and their names `labels`.
    pub(super) fn draw_arc_colours(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        paths: &[ArcPath],
        labels: &[crate::labels::Label],
        palette: &Palette,
    ) {
        if self.net.arcs.iter().all(|a| a.colours.is_empty()) {
            return;
        }
        let on_screen = |r: Rect| Rect::from_min_max(tf.to_screen(r.min), tf.to_screen(r.max));
        let mut taken = Taken::default();
        for node in diagram::nodes(&self.net) {
            if node.visible(&self.net) {
                let bounds = node.shape(&self.net).bounds();
                taken.boxes.push(on_screen(bounds));
            }
        }
        taken.boxes.extend(labels.iter().map(|l| on_screen(l.rect)));
        for (i, path) in paths.iter().enumerate() {
            let parts = path.points.windows(2);
            (taken.lines).extend(parts.map(|w| (i, [w[0], w[1]].map(|p| tf.to_screen(p)))));
        }
        let colours = self.token_colours();
        for (i, (arc, path)) in self.net.arcs.iter().zip(paths).enumerate() {
            let mut parts = arc_parts(arc, colours);
            if self.colour_names {
                parts = with_names(parts, arc, colours);
            }
            let off = |w: &[Pos2]| geometry::distance_to_segment(path.label, w[0], w[1]);
            let line = (path.points.windows(2)).min_by(|a, b| off(a).total_cmp(&off(b)));
            let (Some(line), false) = (line, parts.is_empty()) else {
                continue;
            };
            let beside = Beside {
                arc: i,
                line: [line[0], line[1]].map(|p| tf.to_screen(p)),
                at: tf.to_screen(path.label),
                side: path.label_side,
            };
            let ink = palette.ink;
            let own = draw_arc_tokens(painter, tf, beside, &parts, colours, ink, &taken);
            taken.boxes.push(own);
        }
    }

    /// In the view of the net, the arcs of copies that go to places of their own: weak ones.
    pub(super) fn draw_arcs_of_copies(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        palette: &Palette,
    ) {
        if self.net.view != petri_core::View::Net {
            return;
        }
        let (from, arcs): (Vec<usize>, Vec<Arc>) =
            diagram::arcs_of_copies(&self.net).into_iter().unzip();
        if arcs.is_empty() {
            return;
        }
        let mut net = self.net.clone();
        net.arcs = arcs;
        let paths = diagram::arc_paths(&net);
        for (i, (arc, path)) in net.arcs.iter().zip(&paths).enumerate() {
            if path.points.len() < 2 {
                continue;
            }
            let selected = self.is_selected(Selection::Arc(from[i]));
            let color = if selected {
                palette.accent
            } else {
                (arc.color).map_or(palette.ink, crate::colors_ui::shown)
            };
            let stroke = Stroke::new(1.4, color.gamma_multiply(0.45));
            let line = Hopped {
                points: path.points.clone(),
                arcs: Vec::new(),
            };
            let parameter = self.weight_parameter(arc);
            draw_arc(painter, tf, arc, path, &line, parameter, stroke, palette);
        }
    }

    pub(super) fn draw_arc_preview(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        links: &Drawing,
        pointer: Option<Pos2>,
        palette: &Palette,
    ) {
        let from = match self.drag {
            Some(Drag::Arc { from }) => Some(from),
            _ => self.arc_from,
        };
        let (Some(from), Some(pointer)) = (from, pointer) else {
            return;
        };
        if !from.exists(&self.net) {
            return;
        }
        // A place in a folded object: from its port.
        let port = (links.ports.iter())
            .filter(|p| !from.visible(&self.net) && from == Node::Place(p.place))
            .map(|p| p.at)
            .min_by(|a, b| (a.distance_sq(pointer)).total_cmp(&b.distance_sq(pointer)));
        let start = port.unwrap_or_else(|| from.shape(&self.net).boundary_toward(pointer));
        let points = [tf.to_screen(start), tf.to_screen(pointer)];
        painter.extend(Shape::dashed_line(
            &points,
            Stroke::new(1.5, palette.accent),
            6.0,
            4.0,
        ));
    }
}
