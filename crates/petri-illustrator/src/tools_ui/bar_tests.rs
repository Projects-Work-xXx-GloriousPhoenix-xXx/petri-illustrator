//! Tests of [`super`].

use super::floating;
use super::paint::{paint_edit, paint_home, paint_plus, paint_run, paint_step};
use super::segments::{FLOATING, action_button, measure, segment};
use eframe::egui;
use eframe::egui::{Pos2, Rect, Vec2};

/// Runs one frame of a top bar like the editor's, with `events`; returns whether the button
/// at the right was clicked, and its rectangle.
fn frame(ctx: &egui::Context, events: Vec<egui::Event>) -> (bool, Rect) {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 600.0))),
        events,
        ..Default::default()
    };
    let mut clicked = false;
    let mut rect = Rect::NOTHING;
    let mut output = ctx.run_ui(input, |ui| {
        egui::Panel::top("bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                let _ = segment(ui, true, "Edit", paint_edit, egui::CornerRadius::ZERO);
                ui.separator();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let r = segment(ui, false, "", paint_plus, egui::CornerRadius::ZERO);
                    clicked = r.clicked();
                    rect = r.rect;
                });
            });
        });
    });
    output.textures_delta.clear();
    (clicked, rect)
}

#[test]
fn a_button_at_the_right_of_the_bar_is_clicked() {
    let ctx = egui::Context::default();
    let (_, rect) = frame(&ctx, Vec::new());
    let at = rect.center();
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let _ = frame(&ctx, vec![egui::Event::PointerMoved(at)]);
    let _ = frame(&ctx, vec![press(true)]);
    let (clicked, _) = frame(&ctx, vec![press(false)]);
    assert!(clicked, "{rect:?}");
}
/// Clicks the middle of an action button, `enabled` or not; returns whether it was clicked
/// and its height.
fn click_action(enabled: bool) -> (bool, f32) {
    let ctx = egui::Context::default();
    let run = |events: Vec<egui::Event>| {
        let mut result = (false, Rect::NOTHING);
        let mut output = ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                let r = action_button(ui, enabled, false, "Step", paint_step);
                result = (r.clicked(), r.rect);
            },
        );
        output.textures_delta.clear();
        result
    };
    let (_, rect) = run(Vec::new());
    let at = rect.center();
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let _ = run(vec![egui::Event::PointerMoved(at)]);
    let _ = run(vec![press(true)]);
    let (clicked, _) = run(vec![press(false)]);
    (clicked, rect.height())
}

#[test]
fn an_action_button_is_clicked_only_when_enabled() {
    assert!(click_action(true).0);
    assert!(!click_action(false).0);
}

#[test]
fn a_floating_button_is_padded_alike_all_round() {
    let ctx = egui::Context::default();
    let mut found = Vec::new();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        let canvas = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(800.0, 600.0));
        let home = floating(ui, canvas, egui::Align2::RIGHT_TOP, "", paint_home).rect;
        let m = measure(ui, "Arrange", FLOATING);
        found.push((home, m.pad));
    });
    output.textures_delta.clear();
    let (home, pad) = found[0];
    assert!((home.width() - home.height()).abs() < 0.01, "{home:?}");
    assert!((pad.x - pad.y).abs() < 0.01, "{pad:?}");
}

#[test]
fn an_action_button_is_as_high_as_the_mode_switch() {
    let ctx = egui::Context::default();
    let mut heights = (0.0, 0.0);
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        let switch = segment(ui, true, "Edit", paint_edit, egui::CornerRadius::ZERO);
        let action = action_button(ui, true, true, "Run", paint_run);
        heights = (switch.rect.height(), action.rect.height());
    });
    output.textures_delta.clear();
    assert!((heights.0 - heights.1).abs() < 0.01, "{heights:?}");
    assert!(click_action(true).1 > 0.0);
}
