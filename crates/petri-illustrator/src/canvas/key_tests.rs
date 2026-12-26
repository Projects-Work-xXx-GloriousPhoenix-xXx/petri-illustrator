//! Tests of [`super`].

use crate::app::App;
use crate::diagram;
use crate::diagram::{Node, Selection, add_place, add_transition, connect};
use eframe::egui;
use eframe::egui::{Key, Modifiers, Pos2};
use petri_core::Direction;

fn press(app: &mut App, key: Key, modifiers: Modifiers) {
    let input = egui::RawInput {
        events: vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }],
        ..Default::default()
    };
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(input, |ui| app.canvas(ui));
    output.textures_delta.clear();
}

/// P1 → T1 → P2.
fn chain() -> App {
    let mut app = App::default();
    let p = add_place(&mut app.net, Pos2::new(0.0, 0.0));
    let t = add_transition(&mut app.net, Pos2::new(100.0, 0.0));
    let q = add_place(&mut app.net, Pos2::new(200.0, 0.0));
    connect(&mut app.net, p, t, "standard");
    connect(&mut app.net, t, q, "standard");
    app
}

#[test]
fn r_reverses_arcs_and_turns_transitions() {
    let mut app = chain();
    app.selection = vec![Selection::Arc(0)];
    press(&mut app, Key::R, Modifiers::NONE);
    assert_eq!(app.net.arcs[0].direction, Direction::Output);
    press(&mut app, Key::R, Modifiers::NONE);
    assert_eq!(app.net.arcs[0].direction, Direction::Input);

    // With nodes selected the arcs stay as they are.
    let before = app.net.transitions[0].orientation;
    app.selection = diagram::select_all(&app.net);
    press(&mut app, Key::R, Modifiers::NONE);
    assert_ne!(app.net.transitions[0].orientation, before);
    assert_eq!(app.net.arcs[0].direction, Direction::Input);
}

#[test]
fn plus_and_minus_change_tokens_and_weights() {
    let mut app = chain();
    app.selection = vec![Selection::Node(Node::Place(petri_core::PlaceId(0)))];
    press(&mut app, Key::Plus, Modifiers::NONE);
    press(&mut app, Key::Plus, Modifiers::SHIFT);
    press(&mut app, Key::Equals, Modifiers::NONE);
    assert_eq!(app.net.places[0].initial_tokens, 3);
    for _ in 0..5 {
        press(&mut app, Key::Minus, Modifiers::NONE);
    }
    assert_eq!(app.net.places[0].initial_tokens, 0);
    assert_eq!(app.net.arcs[0].weight, 1);

    app.selection = vec![Selection::Arc(0), Selection::Arc(1)];
    press(&mut app, Key::Plus, Modifiers::NONE);
    assert_eq!((app.net.arcs[0].weight, app.net.arcs[1].weight), (2, 2));
    press(&mut app, Key::Minus, Modifiers::NONE);
    press(&mut app, Key::Minus, Modifiers::NONE);
    assert_eq!(app.net.arcs[0].weight, 1, "at least 1");

    // A dynamic priority may be negative, and is never zero.
    app.net.arcs[0].kind = "dynamic-priority".into();
    press(&mut app, Key::Minus, Modifiers::NONE);
    assert_eq!((app.net.arcs[0].weight, app.net.arcs[1].weight), (-1, 1));

    // A value taken from a parameter is not changed here.
    app.net.places[0].tokens_symbol = Some("N".into());
    app.selection = vec![Selection::Node(Node::Place(petri_core::PlaceId(0)))];
    press(&mut app, Key::Plus, Modifiers::NONE);
    assert_eq!(app.net.places[0].initial_tokens, 0);
}
