//! Tests of [`super`].

use super::nodes::firings_label;
use eframe::egui;
use eframe::egui::{Color32, Pos2, Rect, Vec2};

/// The rectangles of the label of `text` in bars of these sizes.
fn labels(text: &str, bars: &[Vec2]) -> Vec<(Rect, Rect)> {
    let ctx = egui::Context::default();
    let mut found = Vec::new();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        for &size in bars {
            let bar = Rect::from_center_size(Pos2::new(200.0, 200.0), size);
            let label = firings_label(ui.painter(), bar, text.into(), 24.0, Color32::BLACK);
            found.push((bar, label.visual_bounding_rect()));
        }
    });
    output.textures_delta.clear();
    found
}

#[test]
fn the_count_of_firings_stays_inside_the_bar() {
    // Upright and lying bars, from the usual size to a small one, and a short count.
    let bars = [
        Vec2::new(15.0, 50.0),
        Vec2::new(8.0, 30.0),
        Vec2::new(50.0, 15.0),
        Vec2::new(30.0, 8.0),
    ];
    for text in ["456", "1.2k", "999E", "8"] {
        for (bar, label) in labels(text, &bars) {
            assert!(
                label.width() > 0.0 && label.height() > 0.0,
                "{text} not drawn"
            );
            assert!(
                bar.contains_rect(label),
                "{text}: {label:?} outside {bar:?}"
            );
        }
    }
}

#[test]
fn the_count_runs_along_an_upright_bar() {
    let [(_, label)] = labels("456", &[Vec2::new(15.0, 50.0)])[..] else {
        unreachable!()
    };
    assert!(label.height() > label.width(), "{label:?}");
}
