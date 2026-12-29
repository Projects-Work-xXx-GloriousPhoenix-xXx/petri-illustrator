//! Tests of [`super`].

use super::{App, Mode, Tool};
use eframe::egui;
use eframe::egui::{Key, Modifiers};

fn press(app: &mut App, ctx: &egui::Context, key: Key) {
    let input = egui::RawInput {
        events: vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::SHIFT,
        }],
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| app.shortcuts(ui.ctx()));
    output.textures_delta.clear();
}

#[test]
fn shift_and_a_mode_letter_switch_the_mode() {
    let ctx = egui::Context::default();
    let mut app = App::default();
    press(&mut app, &ctx, Key::S);
    assert_eq!(app.mode, Mode::Simulate);
    press(&mut app, &ctx, Key::T);
    assert_eq!(app.mode, Mode::Play);
    assert_eq!(app.tool, Tool::Select, "Shift+T is not the Transition tool");
    press(&mut app, &ctx, Key::E);
    assert_eq!(app.mode, Mode::Edit);
}

/// Where the words of the toolbar end in a window this wide.
fn toolbar_words(app: &mut App, width: f32) -> Vec<(String, egui::Rect)> {
    let ctx = egui::Context::default();
    let mut words = Vec::new();
    for _ in 0..2 {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 600.0));
        let input = egui::RawInput {
            screen_rect: Some(screen),
            ..egui::RawInput::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.toolbar(ui));
        out.textures_delta.clear();
        words = (out.shapes.iter())
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => {
                    Some((t.galley.text().to_owned(), t.visual_bounding_rect()))
                }
                _ => None,
            })
            .collect();
    }
    words
}

#[test]
fn run_and_step_stay_in_a_narrow_window() {
    let mut app = App::default();
    app.set_mode(Mode::Simulate);
    let row = |words: &[(String, egui::Rect)], word: &str| {
        let (_, rect) = words.iter().find(|(w, _)| w == word).expect(word);
        *rect
    };
    let wide = toolbar_words(&mut app, 1900.0);
    let step = |a: &egui::Rect, b: &egui::Rect| (a.center().y - b.center().y).abs();
    assert!(step(&row(&wide, "Reset"), &row(&wide, "Speed")) < 4.0);
    let narrow = toolbar_words(&mut app, 900.0);
    for word in ["Run", "Step", "Reset", "Speed"] {
        assert!(row(&narrow, word).right() < 900.0, "{word}");
    }
    assert!(step(&row(&narrow, "Reset"), &row(&narrow, "Speed")) > 15.0);
    // And back.
    let wide = toolbar_words(&mut app, 1900.0);
    assert!(step(&row(&wide, "Reset"), &row(&wide, "Speed")) < 4.0);
}
