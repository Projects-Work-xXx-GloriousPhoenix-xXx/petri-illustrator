//! Tests of [`super`].

use super::{TreeScreen, amount};
use crate::app::App;
use eframe::egui;
use eframe::egui::{Key, Modifiers, Pos2, Rect, Vec2};
use petri_core::{ArcKindRegistry, Net, PlaceId};
use petri_sim::OMEGA;

fn show(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>) {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0))),
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| app.tree_screen(ui));
    output.textures_delta.clear();
}

/// Two tokens that go one by one from `P` to `Q`, where they stay, and a source beside.
fn net() -> Net {
    let mut net = Net::new("n");
    let (p, q) = (net.add_place("P", 2), net.add_place("Q", 0));
    let go = net.add_transition("go", 0);
    net.add_input(p, go, 1, "standard");
    net.add_output(go, q, 1);
    net
}

fn click_on(screen: &mut TreeScreen, ctx: &egui::Context, node: usize) {
    let painter = ctx.debug_painter();
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0));
    let registry = ArcKindRegistry::with_builtins();
    screen.click(node, &painter, rect, &registry).unwrap();
}

#[test]
fn the_tree_takes_the_window_until_escape() {
    let ctx = egui::Context::default();
    let mut app = App::default();
    app.net = net();
    app.open_tree(false);
    show(&mut app, &ctx, Vec::new());
    let screen = app.tree.as_ref().unwrap();
    let texts: Vec<&str> = screen.drawn.iter().map(|d| d.text.as_str()).collect();
    assert_eq!(texts, ["M0 (2, 0)", "M1 (1, 1)", "M2 (0, 2)"]);
    assert!(screen.summary().contains("states: 3, dead ends: 1"));

    // Another net: another tree.
    app.net.places[0].initial_tokens = 1;
    show(&mut app, &ctx, Vec::new());
    assert_eq!(app.tree.as_ref().unwrap().drawn.len(), 2);

    let escape = egui::Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    show(&mut app, &ctx, vec![escape]);
    assert!(app.tree.is_none());
}

#[test]
fn a_click_folds_opens_and_goes_to_the_first() {
    let ctx = egui::Context::default();
    let mut app = App::default();
    app.net = net();
    // A token may come back, too.
    let back = app.net.add_transition("back", 0);
    app.net.add_input(PlaceId(1), back, 1, "standard");
    app.net.add_output(back, PlaceId(0), 1);
    app.open_tree(false);
    show(&mut app, &ctx, Vec::new());
    let screen = app.tree.as_mut().unwrap();
    let all = screen.drawn.len();
    let on_screen = |s: &TreeScreen, node| {
        s.view.pan + s.drawn(node).unwrap().rect.center().to_vec2() * s.view.zoom
    };
    let before = on_screen(screen, 1);
    click_on(screen, &ctx, 1);
    assert_eq!(screen.opens(1), Some(true));
    assert!(screen.drawn.len() < all);
    assert!((on_screen(screen, 1) - before).length() < 0.01);
    click_on(screen, &ctx, 1);
    assert_eq!(screen.drawn.len(), all);
    let again = (screen.drawn.iter()).find(|d| d.text.starts_with("= M0"));
    let again = again.unwrap().node;
    click_on(screen, &ctx, again);
    assert_eq!(on_screen(screen, 0), Vec2::new(600.0, 400.0));
    // No two boxes of a level overlap.
    for a in &screen.drawn {
        for b in &screen.drawn {
            assert!(a.node == b.node || !a.rect.intersects(b.rect));
        }
    }
}

#[test]
fn tokens_of_copies_are_given_together() {
    assert_eq!(amount(&[3]), "3");
    assert_eq!(amount(&[1, 1, 0]), "2");
    assert_eq!(amount(&[2, 1, 1]), "4 [2 + 2×1]");
    assert_eq!(amount(&[2, 2, 0]), "4 [2×2]");
    assert_eq!(amount(&[3, 0]), "3 [3]");
    assert_eq!(amount(&[OMEGA, 0]), "ω [ω]");
}
