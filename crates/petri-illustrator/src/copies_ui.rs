//! What the copies of an object ×N have of their own: a window with a table, a row for each copy
//! and a column for each parameter and outside place that differs between them.
//!
//! The first row is the object itself: its values and links are those its panel shows, and the
//! copies without some of their own have them too.

pub(crate) mod columns;

#[cfg(test)]
pub(crate) mod tests;

use crate::app::App;
use crate::diagram;
use crate::diagram::{Node, Selection};
use crate::i18n::{tr, trf};
use columns::{
    Column, bound, columns, differs, family, link_in_turn, parse_list, set_differs, target, title,
    value,
};
use eframe::egui;
use eframe::egui::{RichText, Vec2};
use petri_core::{Net, ObjectId, ParameterValue, PlaceId};

pub(crate) use columns::{bind, fill, set_symbol, set_target, set_value};

const COLUMN_WIDTH: f32 = 136.0;

const NUMBER_WIDTH: f32 = 26.0;

/// What place `p` of the next copy of its object is called in a list of places.
pub(crate) fn next_copy_name(net: &Net, p: PlaceId) -> String {
    trf!("{place} of the next copy", place = net.place_name(p))
}

/// The number a field of `value` goes back to when it is cleared.
pub(crate) fn base_of(value: &ParameterValue) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    match value {
        ParameterValue::Delay(d) => d.mean(),
        ParameterValue::Number(n) => *n as f64,
        ParameterValue::Tokens(n) => *n as f64,
        ParameterValue::Channels(c) => c.map_or(1.0, f64::from),
        ParameterValue::Probability(p) => *p,
    }
}

/// What a cell of a value was changed to.
enum Change {
    Value(ParameterValue),
    /// Bound to this model parameter, or freed.
    Bound(Option<String>),
}

/// The field for one value, bound to a model parameter if `bound`; `symbols` are those there are.
/// Cleared, it goes back to the `usual` value.
fn cell(
    ui: &mut egui::Ui,
    mut value: ParameterValue,
    usual: &ParameterValue,
    bound: Option<&String>,
    symbols: &[String],
) -> Option<Change> {
    let before = value.clone();
    let base = base_of(usual);
    let more = if let Some(name) = bound {
        ui.button(name)
            .on_hover_text(tr("The value of this model parameter"))
    } else {
        match &mut value {
            ParameterValue::Delay(delay) => {
                let mut mean = delay.mean();
                if delay.with_mean(mean).is_some() {
                    let field = egui::DragValue::new(&mut mean)
                        .speed(0.1)
                        .range(0.0..=f64::MAX)
                        .max_decimals(4);
                    if crate::tools_ui::number(ui, base, field).changed()
                        && let Some(new) = delay.with_mean(mean)
                    {
                        *delay = new;
                    }
                }
            }
            ParameterValue::Number(n) => {
                crate::tools_ui::number(ui, base, egui::DragValue::new(n).speed(0.1));
            }
            ParameterValue::Tokens(n) => {
                crate::tools_ui::count(ui, base, egui::DragValue::new(n).speed(0.1));
            }
            ParameterValue::Channels(c) => crate::simulate::channels_editor(ui, c),
            ParameterValue::Probability(p) => crate::simulate::probability_editor(ui, base, p),
        }
        let delay = match &value {
            ParameterValue::Delay(d) => Some(crate::canvas::delay_text(d)),
            _ if symbols.is_empty() => {
                return (value != before).then_some(Change::Value(value));
            }
            _ => None,
        };
        let more = ui.button("…");
        match delay {
            Some(text) => more.on_hover_text(text),
            None => more,
        }
    };
    let mut change = None;
    egui::Popup::menu(&more)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_min_width(180.0);
            if bound.is_none()
                && let ParameterValue::Delay(delay) = &mut value
            {
                let usual = match usual {
                    ParameterValue::Delay(d) => d.clone(),
                    _ => petri_core::Delay::default(),
                };
                crate::simulate::delay_editor(ui, delay, &usual);
            }
            if !symbols.is_empty() {
                ui.label(RichText::new(tr("Model parameter")).strong());
                if ui.selectable_label(bound.is_none(), tr("none")).clicked() {
                    change = Some(Change::Bound(None));
                }
                for name in symbols {
                    if ui.selectable_label(bound == Some(name), name).clicked() {
                        change = Some(Change::Bound(Some(name.clone())));
                    }
                }
            }
        });
    change.or_else(|| (value != before).then_some(Change::Value(value)))
}

/// Room of a column, so that the rows line up.
fn slot(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui)) {
    let size = Vec2::new(width, ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(
        size,
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_size(size);
            ui.set_max_width(width);
            add(ui);
        },
    );
}

impl App {
    /// The button of the copies' table in the panel of `o`, and what differs between them.
    pub(crate) fn copies_section(&mut self, ui: &mut egui::Ui, o: ObjectId) {
        let own: Vec<String> = columns(&self.net, o)
            .iter()
            .filter(|c| differs(&self.net, o, c))
            .map(|c| title(&self.net, o, c))
            .collect();
        if ui
            .button(tr("Differences between copies"))
            .on_hover_text(tr(
                "A table of the copies: values of parameters and outside places that each has \
                 of its own",
            ))
            .clicked()
        {
            self.copies_open = !self.copies_open;
        }
        let note = if own.is_empty() {
            tr("The copies are alike. A place shared with other objects is one for all of them.")
                .to_owned()
        } else {
            trf!(
                "Each copy has its own: {list}. The panel and the canvas show the first copy.",
                list = own.join(", ")
            )
        };
        ui.label(RichText::new(note).weak().small());
    }

    /// The table of the copies of the selected object.
    pub(crate) fn copies_window(&mut self, ctx: &egui::Context) {
        let object = match self.selection.as_slice() {
            &[Selection::Object(o)] if self.mode == crate::app::Mode::Edit => o,
            _ => return,
        };
        if !self.copies_open || self.net.objects[object.0 as usize].count < 2 {
            return;
        }
        let mut open = true;
        let screen = ctx.content_rect();
        // Room for all the columns, if the screen has it.
        let shown = columns(&self.net, object);
        let shown = shown.iter().filter(|c| differs(&self.net, object, c));
        #[allow(clippy::cast_precision_loss)]
        let width = (NUMBER_WIDTH + (COLUMN_WIDTH + 24.0) * shown.count() as f32)
            .clamp(300.0, (screen.width() - 80.0).max(300.0));
        egui::Window::new(trf!(
            "Copies of {name}",
            name = self.net.object_label(object)
        ))
        .id(egui::Id::unique("copies-of-object"))
        .open(&mut open)
        .collapsible(false)
        .min_width(width)
        // At the bottom of the canvas, off the object itself.
        .pivot(egui::Align2::LEFT_BOTTOM)
        .default_pos(screen.left_bottom() + Vec2::new(310.0, -50.0))
        .show(ctx, |ui| self.copies_table(ui, object));
        self.copies_open = open;
    }

    fn copies_table(&mut self, ui: &mut egui::Ui, o: ObjectId) {
        let columns = columns(&self.net, o);
        if columns.is_empty() {
            ui.label(tr(
                "Nothing can differ yet: copies differ in the parameters of a template (make one \
                 of this object) and in the places of other objects it is connected to.",
            ));
            return;
        }
        let net = &mut self.net;
        ui.label(tr("What differs between the copies:"));
        ui.horizontal_wrapped(|ui| {
            for column in &columns {
                let own = differs(net, o, column);
                if ui.selectable_label(own, title(net, o, column)).clicked() {
                    set_differs(net, o, column, !own);
                }
            }
        });
        let columns: Vec<Column> = (columns.into_iter())
            .filter(|c| differs(net, o, c))
            .collect();
        if columns.is_empty() {
            return;
        }
        ui.separator();
        let targets: Vec<(PlaceId, String)> = (0..net.places.len())
            .map(diagram::place_id)
            .filter(|&q| net.places[q.0 as usize].reference.is_none())
            .filter(|&q| !(Node::Place(q).object(net)).is_some_and(|t| net.within(t, o)))
            .map(|q| (q, net.qualified_place_name(q)))
            .collect();
        let symbols: Vec<String> = net.symbols.iter().map(|s| s.name.clone()).collect();
        egui::ScrollArea::horizontal().show(ui, |ui| {
            ui.vertical(|ui| {
                copies_header(ui, net, o, &columns);
                let count = net.objects[o.0 as usize].count as usize;
                let height = ui.spacing().interact_size.y;
                egui::ScrollArea::vertical()
                    .id_salt("copies-rows")
                    .max_height(360.0)
                    .show_rows(ui, height, count, |ui, rows| {
                        for k in rows {
                            ui.push_id(k, |ui| {
                                copies_row(ui, net, o, &columns, k, &targets, &symbols)
                            });
                        }
                    });
            });
        });
    }
}

/// The names of the columns, and what fills a whole one.
fn copies_header(ui: &mut egui::Ui, net: &mut Net, o: ObjectId, columns: &[Column]) {
    ui.horizontal(|ui| {
        slot(ui, NUMBER_WIDTH, |_| {});
        for column in columns {
            slot(ui, COLUMN_WIDTH, |ui| {
                let name = RichText::new(title(net, o, column)).strong();
                ui.add(egui::Label::new(name).truncate());
            });
        }
    });
    ui.horizontal(|ui| {
        slot(ui, NUMBER_WIDTH, |_| {});
        for column in columns {
            slot(ui, COLUMN_WIDTH, |ui| match column {
                Column::Parameter(name) => {
                    let id = ui.scope_id().with(("copies-list", o, name));
                    let mut text: String = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
                    let list = crate::tools_ui::field(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut text)
                                .hint_text(tr("list: 2; 3.5; 4"))
                                .desired_width(COLUMN_WIDTH - 12.0),
                        )
                    })
                    .on_hover_text(tr(
                        "Values of all the copies at once, one after another: numbers (of a delay, its \
                         mean) or names of model parameters",
                    ));
                    if list.changed()
                        && let Some(items) = parse_list(net, &text)
                    {
                        fill(net, o, name, &items);
                    }
                    if list.lost_focus() {
                        text.clear();
                    }
                    ui.data_mut(|d| d.insert_temp(id, text));
                }
                Column::Place(p) => {
                    let several = net.next_copy_of(*p).is_none()
                        && family(net, target(net, *p, 0)).len() > 1;
                    if ui
                        .add_enabled(several, egui::Button::new(tr("In turn")))
                        .on_hover_text(tr(
                            "From the first copy's place on, the places numbered like it, going \
                             round: Output 2, Output 3, Output 1",
                        ))
                        .clicked()
                    {
                        link_in_turn(net, o, *p);
                    }
                }
            });
        }
    });
}

fn copies_row(
    ui: &mut egui::Ui,
    net: &mut Net,
    o: ObjectId,
    columns: &[Column],
    k: usize,
    targets: &[(PlaceId, String)],
    symbols: &[String],
) {
    ui.horizontal(|ui| {
        slot(ui, NUMBER_WIDTH, |ui| {
            ui.weak((k + 1).to_string());
        });
        for (i, column) in columns.iter().enumerate() {
            slot(ui, COLUMN_WIDTH, |ui| match column {
                Column::Parameter(name) => {
                    let Some(now) = value(net, o, name, k) else {
                        return;
                    };
                    let usual = value(net, o, name, 0).unwrap_or_else(|| now.clone());
                    match cell(ui, now, &usual, bound(net, o, name, k), symbols) {
                        Some(Change::Value(value)) => set_value(net, o, name, k, value),
                        Some(Change::Bound(symbol)) => bind(net, o, name, k, symbol.as_deref()),
                        None => {}
                    }
                }
                Column::Place(p) => {
                    let now = target(net, *p, k);
                    let next = (net.next_copy_of(*p)).map(|_| net.resolve(*p));
                    let mut chosen = now;
                    crate::tools_ui::field(ui, |ui| {
                        crate::tools_ui::dropdown(("copy-place", i))
                            .width(COLUMN_WIDTH - 12.0)
                            .truncate()
                            .selected_text(match next {
                                Some(place) if place == now => next_copy_name(net, now),
                                _ => net.qualified_place_name(now),
                            })
                            .show_ui(ui, |ui| {
                                if let Some(place) = next {
                                    let name = next_copy_name(net, place);
                                    ui.selectable_value(&mut chosen, place, name);
                                }
                                for (q, name) in targets {
                                    ui.selectable_value(&mut chosen, *q, name);
                                }
                            });
                    });
                    if chosen != now {
                        set_target(net, *p, k, chosen);
                    }
                }
            });
        }
    });
}
