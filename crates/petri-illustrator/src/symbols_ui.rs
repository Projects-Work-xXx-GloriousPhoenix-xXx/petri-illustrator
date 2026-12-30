//! Editing symbolic parameters: the table of the net's parameters, and the picker beside a field
//! that binds it to one.

use crate::i18n::{tr, trf};
use eframe::egui::{self, Pos2, RichText, Sense, Shape, Stroke, Vec2};
use petri_core::{Net, Symbol};

/// The table of the net's parameters: name, value, how many fields use it, remove.
pub(crate) fn parameters_section(ui: &mut egui::Ui, net: &mut Net) {
    let title = if net.symbols.is_empty() {
        tr("Parameters").to_owned()
    } else {
        trf!("Parameters ({a})", a = net.symbols.len())
    };
    crate::tools_ui::section(title)
        .id_salt("net-parameters")
        .default_open(!net.symbols.is_empty())
        .show(ui, |ui| {
            ui.label(
                RichText::new(tr(
                    "Named numbers of the model. Bind a field to one (the gear beside \
                     tokens, delay, priority, probability, channels or weight) and it takes \
                     the parameter's value.",
                ))
                .weak(),
            );
            let mut remove = None;
            if !net.symbols.is_empty() {
                egui::Grid::new("parameters")
                    .num_columns(4)
                    .striped(true)
                    .show(ui, |ui| {
                        ui.label(RichText::new(tr("Name")).weak());
                        ui.label(RichText::new(tr("Value")).weak());
                        ui.label(RichText::new(tr("Used")).weak());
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
                            crate::tools_ui::field(ui, |ui| ui.add(edit)).on_hover_text(if clash {
                                tr("Give every parameter a name of its own")
                            } else {
                                tr("Renaming keeps the fields bound to it")
                            });
                            if name != old {
                                net.rename_symbol(&old, &name);
                            }
                            crate::tools_ui::number(
                                ui,
                                1.0,
                                egui::DragValue::new(&mut net.symbols[i].value)
                                    .speed(0.1)
                                    .max_decimals(6),
                            );
                            let uses = net.uses_of_symbol(&net.symbols[i].name).count();
                            ui.label(uses.to_string())
                                .on_hover_text(tr("Nodes and arcs with a field bound to it"));
                            if crate::tools_ui::quiet_icon(
                                ui,
                                crate::tools_ui::paint_cross,
                                tr("Remove"),
                            )
                            .on_hover_text(tr("Remove; its fields keep the value"))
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
            if crate::tools_ui::quiet_button(ui, true, tr("＋ parameter")).clicked() {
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
/// `editable_when_bound`), then a gear picker binds it to one of `names` or frees it. With no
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
        ui.push_id(id, |ui| {
            let response = gear_button(ui, binding.as_deref()).on_hover_text(tr(
                "Bind to a parameter of the model: the field takes its value",
            ));
            egui::Popup::menu(&response)
                .style(crate::tools_ui::flush_list())
                .show(|ui| {
                    if ui
                        .selectable_label(binding.is_none(), tr("Own value"))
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
                });
        });
    });
}

/// A button with a gear, and the name of the parameter bound, if any.
fn gear_button(ui: &mut egui::Ui, bound: Option<&str>) -> egui::Response {
    const ICON: f32 = 14.0;
    let padding = ui.spacing().button_padding;
    let galley = bound.map(|name| {
        ui.painter().layout_no_wrap(
            name.to_owned(),
            egui::TextStyle::Button.resolve(ui.style()),
            ui.visuals().strong_text_color(),
        )
    });
    let text = galley.as_ref().map_or(0.0, |g| g.size().x + padding.x);
    let size = Vec2::new(2.0 * padding.x + ICON + text, ui.spacing().interact_size.y);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        // No fill and no border: the gear (and the parameter's name) is in the accent when
        // bound or under the pointer, else weak, as the icons of the side lists.
        let painter = ui.painter();
        let center = Pos2::new(rect.left() + padding.x + ICON / 2.0, rect.center().y);
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let color = if bound.is_some() || response.hovered() {
            ui.visuals().hyperlink_color
        } else {
            ui.visuals().weak_text_color()
        };
        paint_gear(painter, center, ICON / 2.0, Stroke::new(1.2, color));
        if let Some(galley) = galley {
            let at = Pos2::new(
                rect.left() + 2.0 * padding.x + ICON,
                rect.center().y - galley.size().y / 2.0,
            );
            painter.galley(at, galley, color);
        }
    }
    response
}

/// An outline gear: eight flat teeth around a ring with a hole, of radius `radius`.
fn paint_gear(painter: &egui::Painter, center: Pos2, radius: f32, stroke: Stroke) {
    const TEETH: usize = 8;
    let (outer, inner) = (radius, radius * 0.72);
    let at = |turn: f32, r: f32| {
        let a = turn * std::f32::consts::TAU;
        center + Vec2::new(a.cos(), a.sin()) * r
    };
    let mut points = Vec::with_capacity(TEETH * 6);
    for k in 0..TEETH {
        #[allow(clippy::cast_precision_loss)]
        let k = k as f32;
        let step = 1.0 / TEETH as f32;
        // A valley along the ring, then a tooth with a flat top.
        for (f, r) in [
            (0.0, inner),
            (0.25, inner),
            (0.42, inner),
            (0.52, outer),
            (0.80, outer),
            (0.90, inner),
        ] {
            points.push(at((k + f) * step, r));
        }
    }
    painter.add(Shape::closed_line(points, stroke));
    painter.circle_stroke(center, radius * 0.32, stroke);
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
                        crate::simulate::delay_editor(
                            ui,
                            &mut delay,
                            &petri_core::Delay::default(),
                        );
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
