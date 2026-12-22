//! The wheel of arc kinds: hold `A` and the kinds come up round the pointer; release `A` over one
//! to draw arcs of that kind, or in the middle to keep the kind you had. A tap of `A` only takes
//! the Arc tool.

use eframe::egui::{self, Color32, FontId, Painter, Pos2, Rect, Stroke, Vec2};

/// How long `A` is held, in seconds, before the wheel comes up.
pub(crate) const HOLD: f64 = 0.2;
/// The radius of the wheel.
const OUTER: f32 = 130.0;
/// The radius of the middle: releasing `A` within it keeps the current kind.
const INNER: f32 = 36.0;
/// The distance of a kind's slot from the middle: halfway across its sector.
const RADIUS: f32 = (OUTER + INNER) / 2.0;
/// Room around the wheel kept inside the canvas.
const MARGIN: f32 = OUTER + 8.0;
/// Straight pieces an arc of the wheel is drawn with.
const STEPS: usize = 48;

/// A wheel being held: where it is (on the screen) and when `A` went down.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Wheel {
    pub(crate) center: Pos2,
    since: f64,
}

impl Wheel {
    /// A wheel round `pointer` (or the canvas's middle without one), kept whole inside `canvas`,
    /// held since `now`.
    pub(crate) fn new(pointer: Option<Pos2>, canvas: Rect, now: f64) -> Self {
        let at = pointer.unwrap_or(canvas.center());
        let room = canvas.shrink(MARGIN);
        let center = if room.is_positive() {
            room.clamp(at)
        } else {
            canvas.center()
        };
        Self { center, since: now }
    }

    /// Whether `A` has been held long enough for the wheel to show.
    pub(crate) fn shown(&self, now: f64) -> bool {
        // A hair of slack, so that exactly HOLD later counts despite rounding.
        now - self.since + 1e-9 >= HOLD
    }

    /// Seconds left until it shows.
    pub(crate) fn left(&self, now: f64) -> f64 {
        (HOLD - (now - self.since)).max(0.0)
    }
}

/// Where slot `i` of `n` lies round `center`: the first at the top, then clockwise.
pub(crate) fn slot(center: Pos2, i: usize, n: usize) -> Pos2 {
    center + RADIUS * direction(i, n)
}

/// The unit vector from the middle to slot `i` of `n`.
fn direction(i: usize, n: usize) -> Vec2 {
    #[expect(clippy::cast_precision_loss, reason = "a handful of kinds")]
    let turn = i as f32 / n.max(1) as f32;
    let angle = turn * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
    Vec2::angled(angle)
}

/// The slot of `n` that `pointer` points at from `center`: the one whose direction is nearest,
/// or none in the middle.
pub(crate) fn pick(center: Pos2, pointer: Pos2, n: usize) -> Option<usize> {
    let offset = pointer - center;
    if n == 0 || offset.length() < INNER {
        return None;
    }
    let along = offset.normalized();
    (0..n).max_by(|&a, &b| {
        along
            .dot(direction(a, n))
            .total_cmp(&along.dot(direction(b, n)))
    })
}

/// The angle (clockwise from the x axis, as on the screen) of the middle of sector `i` of `n`.
fn angle(i: f32, n: usize) -> f32 {
    #[expect(clippy::cast_precision_loss, reason = "a handful of kinds")]
    let n = n.max(1) as f32;
    i / n * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2
}

/// The ring between `INNER` and `OUTER` from angle `from` to `to`, filled with `fill`.
fn sector(painter: &Painter, center: Pos2, from: f32, to: f32, fill: Color32) {
    let mut mesh = egui::Mesh::default();
    for k in 0..=STEPS {
        #[expect(clippy::cast_precision_loss, reason = "a few dozen steps")]
        let a = from + (to - from) * k as f32 / STEPS as f32;
        let d = Vec2::angled(a);
        mesh.colored_vertex(center + d * INNER, fill);
        mesh.colored_vertex(center + d * OUTER, fill);
        if k > 0 {
            #[expect(clippy::cast_possible_truncation, reason = "a hundred vertices")]
            let v = (2 * k) as u32;
            mesh.add_triangle(v - 2, v - 1, v);
            mesh.add_triangle(v - 1, v + 1, v);
        }
    }
    painter.add(mesh);
}

/// Draws the wheel: a ring cut into one sector per kind, each with an arc of its kind pointing
/// outwards and its name along it; the `hovered` sector filled, the `current` one tinted.
pub(crate) fn draw(
    painter: &Painter,
    visuals: &egui::Visuals,
    center: Pos2,
    kinds: &[&str],
    current: &str,
    hovered: Option<usize>,
) {
    let n = kinds.len();
    let border = Stroke::new(1.0, visuals.widgets.noninteractive.bg_stroke.color);
    let accent = visuals.hyperlink_color;
    let (fill, ink) = if visuals.dark_mode {
        (accent.gamma_multiply(0.25), accent)
    } else {
        (visuals.selection.bg_fill, visuals.selection.stroke.color)
    };
    let text = visuals.strong_text_color();
    let background = visuals.panel_fill;
    painter.circle_filled(center, OUTER, background);
    #[expect(clippy::cast_precision_loss, reason = "a handful of kinds")]
    for (i, &kind) in kinds.iter().enumerate() {
        let (from, to) = (angle(i as f32 - 0.5, n), angle(i as f32 + 0.5, n));
        let chosen = hovered == Some(i);
        let back = if chosen {
            fill
        } else if kind == current {
            fill.gamma_multiply(0.35)
        } else {
            background
        };
        if back != background {
            sector(painter, center, from, to, back);
        }
        // The arc, from near the middle outwards.
        let d = direction(i, n);
        let ink = if chosen { ink } else { text };
        crate::canvas::draw_arc_line(
            painter,
            vec![center + d * (INNER + 14.0), center + d * (OUTER - 16.0)],
            d,
            kind,
            1,
            1.0,
            Stroke::new(1.6, ink),
            back,
        );
        // The name along the arc, upright: on the left half it reads from the rim inwards.
        let along = angle(i as f32, n);
        let reading = if d.x < -1e-3 {
            along + std::f32::consts::PI
        } else {
            along
        };
        let galley = painter.layout_no_wrap(
            crate::i18n::kind(kind).to_owned(),
            FontId::proportional(12.0),
            ink,
        );
        let up = Vec2::angled(reading - std::f32::consts::FRAC_PI_2);
        let middle = slot(center, i, n) + up * 11.0;
        painter.add(
            egui::epaint::TextShape::new(middle - galley.size() / 2.0, galley, ink)
                .with_angle_and_anchor(reading, egui::Align2::CENTER_CENTER),
        );
        // The line between this sector and the next.
        let edge = Vec2::angled(to);
        painter.line_segment([center + edge * INNER, center + edge * OUTER], border);
    }
    painter.circle_stroke(center, OUTER, border);
    painter.circle(center, INNER, background, border);
}

#[cfg(test)]
mod tests {
    use super::*;

    const KINDS: usize = 5;

    #[test]
    fn the_first_kind_is_at_the_top_and_the_rest_go_clockwise() {
        let c = Pos2::new(300.0, 300.0);
        let top = slot(c, 0, KINDS);
        assert!((top.x - c.x).abs() < 0.01 && top.y < c.y);
        // The second one is to the right (y grows downwards on the screen).
        assert!(slot(c, 1, KINDS).x > c.x);
        assert!(slot(c, KINDS - 1, KINDS).x < c.x);
    }

    #[test]
    fn the_pointer_picks_the_kind_it_points_at_and_none_in_the_middle() {
        let c = Pos2::new(300.0, 300.0);
        for i in 0..KINDS {
            // Anywhere along the way to a slot, and past it.
            for k in [0.5, 1.0, 1.6] {
                let p = c + (slot(c, i, KINDS) - c) * k;
                assert_eq!(pick(c, p, KINDS), Some(i), "slot {i} at {k}");
            }
        }
        assert_eq!(pick(c, c + Vec2::new(5.0, -8.0), KINDS), None);
        assert_eq!(pick(c, c + Vec2::new(50.0, 0.0), 0), None);
    }

    #[test]
    fn the_wheel_shows_after_the_hold_and_stays_inside_the_canvas() {
        let canvas = Rect::from_min_size(Pos2::new(200.0, 60.0), Vec2::new(900.0, 600.0));
        let wheel = Wheel::new(Some(Pos2::new(205.0, 65.0)), canvas, 10.0);
        assert!(!wheel.shown(10.1));
        assert!(wheel.shown(10.0 + HOLD));
        assert!((wheel.left(10.05) - 0.15).abs() < 1e-9);
        // Near a corner it moves in so that every kind shows.
        assert!(canvas.shrink(RADIUS).contains(wheel.center));
        let middle = Wheel::new(None, canvas, 0.0);
        assert_eq!(middle.center, canvas.center());
    }
}
