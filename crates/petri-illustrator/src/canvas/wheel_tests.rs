//! Tests of [`super`].

use crate::app::{App, Tool};
use eframe::egui;
use eframe::egui::{Key, Modifiers, Pos2, Rect, Vec2};

/// Runs the canvas for one frame at `time` with `events`.
fn frame(app: &mut App, ctx: &egui::Context, time: f64, events: Vec<egui::Event>) {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 700.0))),
        time: Some(time),
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| app.canvas(ui));
    output.textures_delta.clear();
}

fn key(pressed: bool) -> egui::Event {
    egui::Event::Key {
        key: Key::A,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

/// Presses A at the middle, moves to `to` (from the wheel's middle) and releases A after
/// `held` seconds. Returns the app.
fn hold_a(held: f64, to: impl Fn(Pos2, usize) -> Pos2) -> App {
    let ctx = egui::Context::default();
    let mut app = App::new(egui::ThemePreference::Light, Vec::new());
    let start = Pos2::new(500.0, 350.0);
    frame(&mut app, &ctx, 0.0, vec![egui::Event::PointerMoved(start)]);
    frame(&mut app, &ctx, 0.01, vec![key(true)]);
    let center = app.wheel.expect("A brings up the wheel").center;
    let kinds = app.registry.ids().count();
    let target = to(center, kinds);
    frame(
        &mut app,
        &ctx,
        held / 2.0,
        vec![egui::Event::PointerMoved(target)],
    );
    frame(&mut app, &ctx, held, Vec::new());
    frame(&mut app, &ctx, held + 0.01, vec![key(false)]);
    assert!(app.wheel.is_none(), "the wheel goes when A is released");
    app
}

#[test]
fn releasing_a_over_a_kind_of_the_wheel_chooses_it() {
    let kinds: Vec<&str> = petri_core::ArcKindRegistry::with_builtins().ids().collect();
    let i = kinds.iter().position(|&k| k == "inhibitor").unwrap();
    let app = hold_a(0.5, |c, n| crate::arc_wheel::slot(c, i, n));
    assert_eq!(app.arc_kind, "inhibitor");
    assert_eq!(app.tool, Tool::Arc);
}

#[test]
fn releasing_a_in_the_middle_or_a_tap_keeps_the_kind() {
    let kinds: Vec<&str> = petri_core::ArcKindRegistry::with_builtins().ids().collect();
    let i = kinds.iter().position(|&k| k == "inhibitor").unwrap();
    let middle = hold_a(0.5, |c, _| c);
    assert_eq!(middle.arc_kind, "standard");
    // A tap is too short for the wheel: the pointer's way does not count.
    let tap = hold_a(0.1, |c, n| crate::arc_wheel::slot(c, i, n));
    assert_eq!(tap.arc_kind, "standard");
    assert_eq!(tap.tool, Tool::Arc);
}
