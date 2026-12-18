//! Editing symbolic parameters: the table of the net's parameters, and the picker beside a field
//! that binds it to one.

use eframe::egui::{self, RichText};
use petri_core::{Net, Symbol};

/// The table of the net's parameters: name, value, how many fields use it, remove.
pub(crate) fn parameters_section(ui: &mut egui::Ui, net: &mut Net) {
    let title = if net.symbols.is_empty() {
        "Parameters".to_owned()
    } else {
        format!("Parameters ({})", net.symbols.len())
    };
    egui::CollapsingHeader::new(title)
        .id_salt("net-parameters")
        .default_open(!net.symbols.is_empty())
        .show(ui, |ui| {
            ui.label(
                RichText::new(
                    "Named numbers of the model. Bind a field to one (the ⚙ beside tokens, \
                     delay, priority, probability, channels or weight) and it takes the \
                     parameter's value.",
                )
                .weak(),
            );
            let mut remove = None;
            if !net.symbols.is_empty() {
                egui::Grid::new("parameters")
                    .num_columns(4)
                    .striped(true)
                    .show(ui, |ui| {
                        ui.label(RichText::new("Name").weak());
                        ui.label(RichText::new("Value").weak());
                        ui.label(RichText::new("Used").weak());
                        ui.label("");
                        ui.end_row();
                        for i in 0..net.symbols.len() {
                            let old = net.symbols[i].name.clone();
                            let mut name = old.clone();
                            let clash = name.trim().is_empty()
                                || net.symbols.iter().filter(|s| s.name == name).count() > 1;
                            let edit = egui::TextEdit::singleline(&mut name)
                                .desired_width(90.0)
                                .text_color_opt(clash.then(|| ui.visuals().error_fg_color));
                            ui.add(edit).on_hover_text(if clash {
                                "Give every parameter a name of its own"
                            } else {
                                "Renaming keeps the fields bound to it"
                            });
                            if name != old {
                                net.rename_symbol(&old, &name);
                            }
                            ui.add(
                                egui::DragValue::new(&mut net.symbols[i].value)
                                    .speed(0.1)
                                    .max_decimals(6),
                            );
                            let uses = net.uses_of_symbol(&net.symbols[i].name).count();
                            ui.label(uses.to_string())
                                .on_hover_text("Nodes and arcs with a field bound to it");
                            if ui
                                .small_button("✕")
                                .on_hover_text("Remove; its fields keep the value")
                                .clicked()
                            {
                                remove = Some(i);
                            }
                            ui.end_row();
                        }
                    });
            }
            if let Some(i) = remove {
                let name = net.symbols[i].name.clone();
                net.remove_symbol(&name);
            }
            if ui.button("＋ parameter").clicked() {
                let name = free_name(net);
                net.symbols.push(Symbol { name, value: 1.0 });
            }
        });
}

/// A name no parameter has yet: k1, k2…
fn free_name(net: &Net) -> String {
    (1..)
        .map(|i| format!("k{i}"))
        .find(|n| net.symbol(n).is_none())
        .unwrap_or_default()
}

/// A field with its binding: `editor` draws the field (disabled while bound, unless
/// `editable_when_bound`), then a ⚙ picker binds it to one of `names` or frees it. With no
/// parameters and nothing bound, just the field.
pub(crate) fn bound_field(
    ui: &mut egui::Ui,
    id: &str,
    names: &[String],
    binding: &mut Option<String>,
    editable_when_bound: bool,
    editor: impl FnOnce(&mut egui::Ui),
) {
    if names.is_empty() && binding.is_none() {
        editor(ui);
        return;
    }
    // Aligned at the top: a field of several lines (a delay) grows downwards, beside the picker.
    ui.horizontal_top(|ui| {
        ui.add_enabled_ui(binding.is_none() || editable_when_bound, editor);
        let text = match binding {
            Some(name) => RichText::new(format!("⚙ {name}")).strong(),
            None => RichText::new("⚙").weak(),
        };
        egui::ComboBox::from_id_salt(id)
            .selected_text(text)
            .width(30.0)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(binding.is_none(), "Own value")
                    .clicked()
                {
                    *binding = None;
                }
                for name in names {
                    if ui
                        .selectable_label(binding.as_deref() == Some(name), name)
                        .clicked()
                    {
                        *binding = Some(name.clone());
                    }
                }
            })
            .response
            .on_hover_text("Bind to a parameter of the model: the field takes its value");
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bounds (top, bottom) of the text `label` in a grid of a delay and a row below it.
    fn rows(names: &[String], binding: Option<String>) -> ((f64, f64), (f64, f64)) {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut delay = petri_core::Delay::default();
        let mut binding = binding;
        let mut out = None;
        for _ in 0..3 {
            let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| {
                egui::Grid::new("g").num_columns(2).show(ui, |ui| {
                    ui.label("Delay");
                    bound_field(ui, "d", names, &mut binding, true, |ui| {
                        crate::simulate::delay_editor(ui, &mut delay);
                    });
                    ui.end_row();
                    ui.label("Below");
                    ui.label("next row");
                    ui.end_row();
                });
            });
            frame.textures_delta.clear();
            out = Some(frame);
        }
        let update = out.unwrap().platform_output.accesskit_update.unwrap();
        let span = |label: &str| {
            update
                .nodes
                .iter()
                .find(|(_, n)| n.role() == egui::accesskit::Role::Label && n.value() == Some(label))
                .and_then(|(_, n)| n.bounds())
                .map(|b| (b.y0, b.y1))
                .unwrap_or_else(|| panic!("no {label}"))
        };
        (span("value"), span("Below"))
    }

    #[test]
    fn a_delay_of_several_lines_stays_above_the_next_row() {
        for (names, binding) in [
            (vec![], None),
            (vec!["k1".to_owned()], None),
            (vec!["k1".to_owned()], Some("k1".to_owned())),
        ] {
            let (value, below) = rows(&names, binding.clone());
            assert!(
                below.0 >= value.1,
                "{names:?} {binding:?}: the next row starts at {} inside the delay (to {})",
                below.0,
                value.1
            );
        }
    }

    #[test]
    fn new_parameters_get_free_names() {
        let mut net = Net::new("n");
        assert_eq!(free_name(&net), "k1");
        net.symbols.push(Symbol {
            name: "k1".into(),
            value: 1.0,
        });
        net.symbols.push(Symbol {
            name: "k3".into(),
            value: 1.0,
        });
        assert_eq!(free_name(&net), "k2");
    }
}
