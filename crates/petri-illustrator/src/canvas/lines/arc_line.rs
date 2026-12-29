//! The line of one arc, drawn in the way of its kind.

use crate::canvas::{Palette, Transform};
use crate::diagram::ArcPath;
use crate::geometry;
use crate::links::Hopped;
use eframe::egui;
use eframe::egui::{Align2, Color32, FontId, Pos2, Shape, Stroke, Vec2};
use petri_core::{All, Arc};

/// The arcs of `line` over the lines it crosses, solid on a dashed line too; `points` are its
/// points on the screen.
pub(super) fn draw_hops(painter: &egui::Painter, line: &Hopped, points: &[Pos2], stroke: Stroke) {
    for arc in &line.arcs {
        painter.line(points[arc.clone()].to_vec(), stroke);
    }
}

/// Draws one arc, its kind shown by the line and the end (see [`draw_arc_line`]); a kind the
/// editor has no style for is drawn as standard with its name next to it.
/// `parameter` is what the weight is written by in place of its number, if anything.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_arc(
    painter: &egui::Painter,
    tf: Transform,
    arc: &Arc,
    path: &ArcPath,
    line: &Hopped,
    parameter: Option<&str>,
    stroke: Stroke,
    palette: &Palette,
) {
    let kind = arc.kind.as_str();
    let points: Vec<Pos2> = line.points.iter().map(|&p| tf.to_screen(p)).collect();
    draw_hops(painter, line, &points, stroke);
    let dir = path.end_direction;
    let normal = path.label_side;
    // With the parameter beside the line, the circle of a dynamic priority has only a plus.
    let weight = match parameter {
        Some(_) => 1,
        None => arc.clone().only_weight().to_owned(),
    };
    let styled = draw_arc_line(
        painter,
        points,
        dir,
        kind,
        weight,
        tf.view.zoom,
        stroke,
        palette.node_fill,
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
    let number = (arc.weight != 1 && kind != "dynamic-priority").then(|| arc.weight.to_string());
    if let Some(text) = parameter.map(str::to_owned).or(number) {
        painter.text(
            tf.to_screen(path.label) + normal * tf.scale(10.0),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(tf.scale(12.0).clamp(7.0, 24.0)),
            stroke.color,
        );
    }
}

/// The radius of the circle a dynamic-priority arc has its weight in, in diagram units.
pub(super) fn circle_radius(weight: i64) -> f32 {
    if weight.unsigned_abs() == 1 { 6.5 } else { 9.0 }
}

/// Draws an arc's line and end in the style of its kind; `points` in screen pixels, `dir` the
/// unit direction at the end, `scale` the zoom. Returns `false` for a kind without its own style
/// (drawn as standard).
///
/// standard – solid, filled arrowhead; inhibitor – solid, small open circle;
/// information – dashed, filled arrowhead; hold – dashed, two open chevrons;
/// all – solid, two filled arrowheads; dynamic-priority – dash-dot, open arrowhead, the signed weight in a circle in the middle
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
    // A filled one.
    let filled_head = |painter: &egui::Painter, at: Pos2| {
        let back = at - dir * head;
        painter.add(Shape::convex_polygon(
            vec![at, back + normal * wing, back - normal * wing],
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
            filled_head(painter, tip);
        }
        "hold" => {
            dashed(painter, &points);
            chevron(painter, tip);
            chevron(painter, tip - dir * 6.0 * scale);
        }
        All::ID => {
            set_end(&mut points, base - dir * head * 0.8);
            painter.line(points, stroke);
            filled_head(painter, tip);
            filled_head(painter, tip - dir * head * 0.8);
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
            let middle = halfway.map_or(start, |(p, _)| p);
            let (short, radius) = (weight.unsigned_abs() == 1, circle_radius(weight) * scale);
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
            filled_head(painter, tip);
            return other == "standard";
        }
    }
    true
}
