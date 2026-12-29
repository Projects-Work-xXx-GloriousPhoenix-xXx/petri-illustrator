//! The rows in which one chooses what a series tells of its runs.

use super::{Kind, Of, Quantity, SeriesWindow};
use crate::i18n::tr;
use crate::token_colours::{kind_color, kind_name, named};
use crate::token_times_ui::{pick, places, way};
use crate::tools_ui::{dropdown, field, paint_cross, quiet_button, quiet_icon};
use eframe::egui;
use petri_core::{Net, TokenTime};

impl SeriesWindow {
    /// What is told of the runs, as rows to change. A time of tokens that is not measured yet is
    /// added to the net.
    pub(super) fn choose_columns(&mut self, ui: &mut egui::Ui, net: &mut Net) {
        self.columns.retain(|c| c.exists(net));
        let mut remove = None;
        for i in 0..self.columns.len() {
            let mut column = self.columns[i];
            ui.horizontal(|ui| {
                choose_kind(ui, i, net, &mut column);
                if column.kind.of() == Of::Way {
                    self.choose_way(ui, i, net, &mut column);
                } else {
                    choose_node(ui, i, net, &mut column);
                }
                choose_colour(ui, i, net, &mut column);
                if quiet_icon(ui, paint_cross, tr("Remove")).clicked() {
                    remove = Some(i);
                }
            });
            // Where the time goes, once for the rows of one way.
            let shown = |c: &Quantity| c.kind.of() == Of::Way && c.of == column.of;
            if column.kind.of() == Of::Way
                && !self.columns[..i].iter().any(shown)
                && let Some(mut time) = net.token_times.get(column.of).cloned()
            {
                way(ui, egui::Id::unique(("series-way", i)), net, &mut time);
                net.token_times[column.of] = time;
            }
            self.columns[i] = column;
        }
        if let Some(i) = remove {
            self.columns.remove(i);
        }
        if quiet_button(ui, true, tr("＋ quantity")).clicked()
            && let Some(next) = next_quantity(net, &self.columns)
        {
            self.columns.push(next);
        }
    }

    /// The two places of a time.
    fn choose_way(&self, ui: &mut egui::Ui, i: usize, net: &mut Net, column: &mut Quantity) {
        let Some(time) = net.token_times.get(column.of) else {
            return;
        };
        let mut chosen = time.clone();
        let places = places(net);
        let salt = egui::Id::unique(("series-time", i));
        pick(ui, salt.with("from"), &mut chosen.from, &places);
        ui.label("→");
        pick(ui, salt.with("to"), &mut chosen.to, &places);
        if (chosen.from, chosen.to) == (time.from, time.to) {
            return;
        }
        let used = (self.columns.iter().enumerate())
            .any(|(k, c)| k != i && c.kind.of() == Of::Way && c.of == column.of);
        let same =
            (net.token_times.iter()).position(|t| (t.from, t.to) == (chosen.from, chosen.to));
        if let Some(same) = same {
            column.of = same;
        } else {
            let new = TokenTime::new(chosen.from, chosen.to);
            // The other rows keep theirs.
            if used {
                column.of = net.token_times.len();
                net.token_times.push(new);
            } else {
                net.token_times[column.of] = new;
            }
        }
    }
}

fn choose_kind(ui: &mut egui::Ui, i: usize, net: &mut Net, column: &mut Quantity) {
    let before = column.kind;
    field(ui, |ui| {
        dropdown(("series-kind", i))
            .width(220.0)
            .height(360.0)
            .selected_text(column.kind.name())
            .show_ui(ui, |ui| {
                for kind in Kind::ALL {
                    ui.selectable_value(&mut column.kind, kind, kind.name());
                }
            });
    });
    if column.kind.of() == before.of() {
        return;
    }
    if column.kind.of() == Of::Way
        && net.token_times.is_empty()
        && let (Some((first, _)), Some((last, _))) = (places(net).first(), places(net).last())
    {
        net.token_times.push(TokenTime::new(*first, *last));
    }
    match column.kind.choices(net).first() {
        Some((of, _)) => {
            column.of = *of;
            column.colour = column.colour.filter(|_| column.may_be_of_a_colour(net));
        }
        // There is no such thing in the net.
        None => column.kind = before,
    }
}

fn choose_node(ui: &mut egui::Ui, i: usize, net: &Net, column: &mut Quantity) {
    let choices = column.kind.choices(net);
    let name =
        (choices.iter().find(|(of, _)| *of == column.of)).map_or("?", |(_, name)| name.as_str());
    field(ui, |ui| {
        dropdown(("series-of", i))
            .width(200.0)
            .height(360.0)
            .selected_text(name)
            .show_ui(ui, |ui| {
                for (of, name) in &choices {
                    ui.selectable_value(&mut column.of, *of, name);
                }
            });
    });
}

/// Which tokens count, where there are colours.
fn choose_colour(ui: &mut egui::Ui, i: usize, net: &Net, column: &mut Quantity) {
    if !column.may_be_of_a_colour(net) {
        column.colour = None;
        return;
    }
    let text = |k: Option<usize>| k.map_or(tr("all colours"), |k| kind_name(&net.colours, k));
    field(ui, |ui| {
        dropdown(("series-colour", i))
            .width(110.0)
            .height(360.0)
            .selected_text(text(column.colour))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut column.colour, None, text(None));
                for k in 0..=net.colours.len() {
                    ui.horizontal(|ui| {
                        named(ui, "", kind_color(&net.colours, k));
                        ui.selectable_value(&mut column.colour, Some(k), text(Some(k)));
                    });
                }
            });
    });
}

/// What to add to the `columns`: first the times of tokens, then the next of the same kind as the
/// last one, of the same colour.
pub(super) fn next_quantity(net: &Net, columns: &[Quantity]) -> Option<Quantity> {
    let (kinds, colour) = match columns.last() {
        Some(last) => (vec![last.kind], last.colour),
        None => (vec![Kind::TokenTime, Kind::MeanTokens, Kind::Busy], None),
    };
    let mut all = (kinds.iter())
        .flat_map(|&kind| {
            (kind.choices(net).into_iter()).map(move |(of, _)| Quantity { kind, of, colour })
        })
        .peekable();
    let first = all.peek().copied();
    all.find(|q| !columns.contains(q)).or(first)
}
