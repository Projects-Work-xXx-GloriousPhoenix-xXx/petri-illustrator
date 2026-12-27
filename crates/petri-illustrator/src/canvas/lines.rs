//! Drawing arcs, links and their crossings.

use super::{Drag, PICK_DISTANCE, Palette, Transform};
use crate::app::{App, Mode, Tool};
use crate::diagram::{ArcPath, Node, Selection};
use crate::links::{Crossing, Drawing, Hopped, Line};
use crate::token_colours::{Beside, Taken, arc_parts, draw_arc_tokens, with_names};
use crate::{diagram, geometry};
use eframe::egui;
use eframe::egui::{Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, Vec2};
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
        let crossings = crate::links::styled_crossings(&self.net, &tracks, self.usual_crossings());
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

    fn link_stroke(&self, reference: PlaceId, palette: &Palette) -> Stroke {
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
    ) {
        for (reference, line) in lines {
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
            draw_arc(painter, tf, arc, path, &lines[i], stroke, palette);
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
            draw_arc(painter, tf, arc, path, &line, stroke, palette);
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

/// The arcs of `line` over the lines it crosses, solid on a dashed line too; `points` are its
/// points on the screen.
fn draw_hops(painter: &egui::Painter, line: &Hopped, points: &[Pos2], stroke: Stroke) {
    for arc in &line.arcs {
        painter.line(points[arc.clone()].to_vec(), stroke);
    }
}

/// Draws one arc, its kind shown by the line and the end (see [`draw_arc_line`]); a kind the
/// editor has no style for is drawn as standard with its name next to it.
#[allow(clippy::too_many_arguments)]
fn draw_arc(
    painter: &egui::Painter,
    tf: Transform,
    arc: &Arc,
    path: &ArcPath,
    line: &Hopped,
    stroke: Stroke,
    palette: &Palette,
) {
    let kind = match arc.direction {
        Direction::Input => arc.kind.as_str(),
        Direction::Output => "standard",
    };
    let points: Vec<Pos2> = line.points.iter().map(|&p| tf.to_screen(p)).collect();
    draw_hops(painter, line, &points, stroke);
    let dir = path.end_direction;
    let normal = path.label_side;
    let styled = draw_arc_line(
        painter,
        points,
        dir,
        kind,
        arc.clone().only_weight().to_owned(),
        tf.view.zoom,
        stroke,
        palette.background,
    );
    if !styled {
        painter.text(
            tf.to_screen(path.label) - normal * tf.scale(10.0),
            Align2::CENTER_CENTER,
            kind,
            FontId::proportional(tf.scale(11.0).clamp(7.0, 20.0)),
            palette.weak,
        );
    }

    // One about colours has a label of dots (see `draw_arc_colours`).
    if !arc.colours.is_empty() {
        return;
    }
    // A dynamic-priority arc shows its weight in the circle on the line.
    if arc.weight != 1 && kind != "dynamic-priority" {
        painter.text(
            tf.to_screen(path.label) + normal * tf.scale(10.0),
            Align2::CENTER_CENTER,
            arc.weight.to_string(),
            FontId::proportional(tf.scale(12.0).clamp(7.0, 24.0)),
            stroke.color,
        );
    }
}

/// Draws an arc's line and end in the style of its kind; `points` in screen pixels, `dir` the
/// unit direction at the end, `scale` the zoom. Returns `false` for a kind without its own style
/// (drawn as standard).
///
/// standard — solid, filled arrowhead; inhibitor — solid, small open circle;
/// information — dashed, filled arrowhead; hold — dashed, two open chevrons;
/// dynamic-priority — dash-dot, open arrowhead, the signed weight in a circle in the middle
/// (`+` and `−` for ±1).
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_arc_line(
    painter: &egui::Painter,
    mut points: Vec<Pos2>,
    dir: Vec2,
    kind: &str,
    weight: i64,
    scale: f32,
    stroke: Stroke,
    background: Color32,
) -> bool {
    let (Some(&start), Some(&tip)) = (points.first(), points.last()) else {
        return true;
    };
    let halfway = geometry::middle(&points);
    let normal = dir.rot90();
    let head = 10.0 * scale;
    let wing = 4.5 * scale;
    let base = tip - dir * head;
    let filled_head = |painter: &egui::Painter| {
        painter.add(Shape::convex_polygon(
            vec![tip, base + normal * wing, base - normal * wing],
            stroke.color,
            Stroke::NONE,
        ));
    };
    // An open arrowhead with its point at `at`.
    let chevron = |painter: &egui::Painter, at: Pos2| {
        let back = at - dir * head;
        painter.add(Shape::line(
            vec![back + normal * wing * 1.2, at, back - normal * wing * 1.2],
            stroke,
        ));
    };
    let dashed = |painter: &egui::Painter, points: &[Pos2]| {
        painter.extend(Shape::dashed_line(points, stroke, 4.5 * scale, 3.5 * scale));
    };
    let set_end = |points: &mut Vec<Pos2>, end: Pos2| {
        if let Some(last) = points.last_mut() {
            *last = end;
        }
    };

    match kind {
        "inhibitor" => {
            let radius = 4.5 * scale;
            let center = tip - dir * radius;
            set_end(&mut points, center - dir * radius);
            painter.line(points, stroke);
            painter.circle(center, radius, background, stroke);
        }
        "information" => {
            set_end(&mut points, base);
            dashed(painter, &points);
            filled_head(painter);
        }
        "hold" => {
            dashed(painter, &points);
            chevron(painter, tip);
            chevron(painter, tip - dir * 6.0 * scale);
        }
        "dynamic-priority" => {
            painter.extend(Shape::dashed_line_with_offset(
                &points,
                stroke,
                &[8.0 * scale, 1.5 * scale],
                &[3.0 * scale, 3.0 * scale],
                0.0,
            ));
            chevron(painter, tip);
            let sign = if weight < 0 { '\u{2212}' } else { '+' };
            let text = match weight.unsigned_abs() {
                1 => sign.to_string(),
                n => format!("{sign}{n}"),
            };
            let short = text.chars().count() == 1;
            let middle = halfway.map_or(start, |(p, _)| p);
            let radius = if short { 6.5 } else { 9.0 } * scale;
            painter.circle(
                middle,
                radius,
                background,
                Stroke::new(stroke.width * 0.8, stroke.color),
            );
            painter.text(
                middle,
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(if short { 11.0 } else { 9.0 } * scale),
                stroke.color,
            );
        }
        other => {
            set_end(&mut points, base);
            painter.line(points, stroke);
            filled_head(painter);
            return other == "standard";
        }
    }
    true
}
