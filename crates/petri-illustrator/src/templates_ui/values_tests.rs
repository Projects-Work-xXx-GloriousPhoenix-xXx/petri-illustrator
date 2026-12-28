//! Tests of the values of an instance in its panel.

use crate::app::App;
use eframe::egui;

/// Whether `shape` has the warning of egui of two widgets with one id.
fn warned(shape: &egui::Shape) -> bool {
    match shape {
        egui::Shape::Text(t) => t.galley.text().contains("use of widget ID"),
        egui::Shape::Vec(all) => all.iter().any(warned),
        _ => false,
    }
}

#[test]
fn two_delays_have_fields_of_their_own() {
    let (mut net, port, _) = crate::copies_ui::tests::ports();
    let template = &mut net.templates[0];
    let mut second = template.parameters[0].clone();
    second.name = "second".to_owned();
    template.parameters.push(second);
    let template = template.clone();
    let mut app = App::default();
    app.load_new(net);
    let ctx = egui::Context::default();
    ctx.options_mut(|o| o.warn_on_id_clash = true);
    for _ in 0..3 {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.values_editor(ui, port, &template, &[0, 1]);
        });
        out.textures_delta.clear();
        assert!(!out.shapes.iter().any(|s| warned(&s.shape)));
    }
}
