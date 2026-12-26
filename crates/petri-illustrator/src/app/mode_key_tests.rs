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
