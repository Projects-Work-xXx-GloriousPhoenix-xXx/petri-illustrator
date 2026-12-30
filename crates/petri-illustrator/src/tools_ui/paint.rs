//! Small icons drawn by hand.

use eframe::egui::{Color32, Painter, Rect, Stroke, Vec2};

/// Paints an icon in a rect, in a colour.
pub(crate) type PaintFn = fn(&Painter, Rect, Color32);

pub(super) type Paint = PaintFn;

/// An arrow cursor.
pub(crate) fn paint_select(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::SELECT, rect, ink);
}

/// A place with a token.
pub(crate) fn paint_place(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::PLACE, rect, ink);
}

/// A transition: a bar.
pub(crate) fn paint_transition(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::TRANSITION, rect, ink);
}

/// An arc of `kind`, drawn as the canvas draws it, from bottom left to top right.
pub(crate) fn paint_arc(painter: &Painter, rect: Rect, ink: Color32, kind: &str, back: Color32) {
    let from = rect.left_bottom() + Vec2::new(1.0, -1.0);
    let to = rect.right_top() + Vec2::new(-1.0, 1.0);
    crate::canvas::draw_arc_line(
        painter,
        vec![from, to],
        (to - from).normalized(),
        kind,
        1,
        0.8,
        Stroke::new(1.6, ink),
        back,
    );
}

/// A Petri object: a dashed frame.
pub(crate) fn paint_object(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::OBJECT, rect, ink);
}

/// Arrange: a grid of four blocks.
pub(crate) fn paint_arrange(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::GRID, rect, ink);
}

/// The zoom: a magnifier.
pub(crate) fn paint_zoom(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::ZOOM, rect, ink);
}

/// Home: the view centred on the origin.
pub(crate) fn paint_home(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::HOME, rect, ink);
}

/// Edit: a pencil.
pub(super) fn paint_edit(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::PENCIL, rect, ink);
}

/// Token game: a hand, firing by hand.
pub(super) fn paint_play(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::HAND, rect, ink);
}

/// Simulation: a play triangle.
pub(super) fn paint_simulate(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::PLAY, rect, ink);
}

/// Run: a play triangle.
pub(crate) fn paint_run(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::PLAY, rect, ink);
}

/// Pause: two bars.
pub(crate) fn paint_pause(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::PAUSE, rect, ink);
}

/// Step: a triangle against a bar.
pub(crate) fn paint_step(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::STEP, rect, ink);
}

/// Step back: the same the other way.
pub(crate) fn paint_step_back(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint_turned(painter, crate::icons::STEP, rect, ink, 2);
}

/// Reset: a circular arrow.
pub(crate) fn paint_reset(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::RESET, rect, ink);
}

/// A plus: place an instance.
pub(crate) fn paint_plus(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::PLUS, rect, ink);
}

/// A warning, in amber: a pale one where the ink is light, on the dark theme.
pub(crate) fn paint_warning(painter: &Painter, rect: Rect, ink: Color32) {
    let amber = if ink.r() > 128 {
        Color32::from_rgb(255, 190, 60)
    } else {
        Color32::from_rgb(180, 95, 0)
    };
    crate::icons::paint(painter, crate::icons::WARNING, rect, amber);
}

/// A cross: remove.
pub(crate) fn paint_cross(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::CROSS, rect, ink);
}

/// Two arrows: one thing in place of another.
pub(crate) fn paint_swap(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::SWAP, rect, ink);
}

/// An arrow out of a tray: write to a file.
pub(crate) fn paint_export(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::EXPORT, rect, ink);
}

/// A bookmark: keep in the library.
pub(crate) fn paint_bookmark(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::BOOKMARK, rect, ink);
}
