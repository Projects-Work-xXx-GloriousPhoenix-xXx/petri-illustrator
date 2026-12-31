//! What a series is to run: the parameters with their values, how many runs, and what is looked for.

use super::search::{Axis, MOST_AXES};

/// More never happen: by then the steps are as short as numbers can be told apart.
const MOST_ROUNDS: u32 = 100;

use super::{Quantity, SeriesWindow};
use crate::i18n::{tr, trf};
use crate::tools_ui::{dropdown, field, number, quiet_button};
use eframe::egui;
use petri_core::Net;

/// How many runs of each choice of the values there are at first.
pub(super) const USUAL_RUNS: u32 = 10;

/// What is looked for in the columns.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Wanted {
    /// The number of the column.
    pub(super) column: usize,
    /// `None` to look for nothing.
    pub(super) greatest: Option<bool>,
    pub(super) rounds: u32,
    pub(super) runs: u32,
}

impl Default for Wanted {
    fn default() -> Self {
        Self {
            column: 0,
            greatest: None,
            rounds: 2,
            runs: 40,
        }
    }
}

/// How a quantity is called where only its text tells which it is.
pub(super) fn title(quantity: Quantity, net: &Net) -> String {
    format!("{}: {}", quantity.kind.name(), quantity.name(net))
}

impl SeriesWindow {
    pub(super) fn settings(&mut self, ui: &mut egui::Ui, net: &Net) {
        self.axes.retain(|axis| net.symbol(&axis.name).is_some());
        let mut chosen = None;
        for i in 0..self.axes.len().max(1) {
            ui.horizontal(|ui| {
                ui.label(tr("Parameter")).on_hover_text(tr(
                    "A parameter of the model that nodes and arcs are bound to. Without one the \
                     net runs as it is",
                ));
                if let Some(new) = self.choose_parameter(ui, i, net) {
                    chosen = Some((i, new));
                }
                let Some(axis) = self.axes.get_mut(i) else {
                    return;
                };
                let usual = Axis::of(net, &axis.name);
                for (label, value, base) in [
                    (tr("from"), &mut axis.from, usual.from),
                    (tr("to"), &mut axis.to, usual.to),
                    (tr("step"), &mut axis.step, usual.step),
                ] {
                    ui.label(label);
                    number(
                        ui,
                        base,
                        egui::DragValue::new(value).speed(0.05).max_decimals(6),
                    );
                }
            });
        }
        match chosen {
            Some((i, None)) if i < self.axes.len() => {
                self.axes.remove(i);
            }
            Some((i, Some(name))) => {
                let axis = Axis::of(net, &name);
                match self.axes.get_mut(i) {
                    Some(old) => *old = axis,
                    None => self.axes.push(axis),
                }
            }
            _ => {}
        }
        let next = (net.symbols.iter()).find(|s| self.axes.iter().all(|a| a.name != s.name));
        if let Some(next) = next
            && !self.axes.is_empty()
            && self.axes.len() < MOST_AXES
            && quiet_button(ui, true, tr("＋ parameter"))
                .on_hover_text(tr(
                    "Every value of one with every value of the other: a grid of them",
                ))
                .clicked()
        {
            self.axes.push(Axis::of(net, &next.name));
        }
        if net.symbols.is_empty() {
            ui.weak(tr(
                "To compare values, add a parameter of the model in Edit mode and bind a delay, \
                 tokens or another field to it.",
            ));
        }
        ui.horizontal(|ui| {
            ui.label(tr("Runs of each")).on_hover_text(tr(
                "Each with a seed of its own, the same ones for every value. More runs, smaller \
                 errors: four times as many halve them",
            ));
            let runs = egui::DragValue::new(&mut self.runs);
            number(
                ui,
                f64::from(USUAL_RUNS),
                runs.speed(0.1).range(1..=u32::MAX),
            );
        });
    }

    /// The choice of parameter `i`: `Some(None)` for none.
    fn choose_parameter(&self, ui: &mut egui::Ui, i: usize, net: &Net) -> Option<Option<String>> {
        let now = self.axes.get(i).map(|a| a.name.as_str());
        let mut chosen = None;
        field(ui, |ui| {
            dropdown(("series-parameter", i))
                .selected_text(now.unwrap_or(tr("none")))
                .show_ui(ui, |ui| {
                    if ui.selectable_label(now.is_none(), tr("none")).clicked() {
                        chosen = Some(None);
                    }
                    for symbol in &net.symbols {
                        let mine = now == Some(&symbol.name);
                        if !mine && self.axes.iter().any(|a| a.name == symbol.name) {
                            continue;
                        }
                        if ui.selectable_label(mine, &symbol.name).clicked() && !mine {
                            chosen = Some(Some(symbol.name.clone()));
                        }
                    }
                });
        });
        chosen
    }

    /// What is looked for, if there are values to choose from.
    pub(super) fn choose_wanted(&mut self, ui: &mut egui::Ui, net: &Net) {
        if self.axes.is_empty() || self.columns.is_empty() {
            return;
        }
        let wanted = &mut self.wanted;
        wanted.column = wanted.column.min(self.columns.len() - 1);
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Look for")).on_hover_text(tr(
                "The values with which a quantity is the least or the greatest: after the grid, \
                 the runs go on around the best of its points, with steps half as long",
            ));
            let name = |greatest: Option<bool>| match greatest {
                None => tr("nothing"),
                Some(false) => tr("the least"),
                Some(true) => tr("the greatest"),
            };
            field(ui, |ui| {
                dropdown("series-wanted")
                    .selected_text(name(wanted.greatest))
                    .show_ui(ui, |ui| {
                        for of in [None, Some(false), Some(true)] {
                            ui.selectable_value(&mut wanted.greatest, of, name(of));
                        }
                    });
            });
            if wanted.greatest.is_none() {
                return;
            }
            if self.columns.len() > 1 {
                field(ui, |ui| {
                    dropdown("series-wanted-column")
                        .width(300.0)
                        .selected_text(title(self.columns[wanted.column], net))
                        .show_ui(ui, |ui| {
                            for (i, column) in self.columns.iter().enumerate() {
                                ui.selectable_value(&mut wanted.column, i, title(*column, net));
                            }
                        });
                });
            }
            ui.label(tr("Looks nearer")).on_hover_text(tr(
                "How many times the step is halved around the best values. Parameters that count \
                 something keep whole values",
            ));
            let rounds = egui::DragValue::new(&mut wanted.rounds);
            let usual = Wanted::default();
            number(
                ui,
                f64::from(usual.rounds),
                rounds.speed(0.05).range(0..=MOST_ROUNDS),
            );
            ui.label(tr("Runs there"));
            let runs = egui::DragValue::new(&mut wanted.runs);
            number(
                ui,
                f64::from(usual.runs),
                runs.speed(0.2).range(2..=u32::MAX),
            );
        });
    }

    /// How many points the grid has.
    pub(super) fn grid_size(&self) -> usize {
        (self.axes.iter().map(|a| a.values().len())).fold(1, usize::saturating_mul)
    }

    pub(super) fn runs_text(&self) -> String {
        let all = trf!(
            "Runs in all: {all}",
            all = self.grid_size().saturating_mul(self.runs as usize)
        );
        if self.goal().is_some_and(|g| g.rounds > 0) {
            format!("{all}, {}", tr("and more near the best values"))
        } else {
            all
        }
    }

    /// About how many gigabytes the results take, if that is worth a warning.
    pub(super) fn memory_text(&self, net: &Net) -> Option<String> {
        let near = self.goal().map_or(0, |g| {
            // Five values of each parameter around one point.
            let points = 5_usize.pow(u32::try_from(self.axes.len()).unwrap_or(0));
            (points * g.rounds.min(30) as usize).saturating_mul(g.runs as usize)
        });
        let runs = (self.grid_size().saturating_mul(self.runs as usize)).saturating_add(near);
        #[allow(clippy::cast_precision_loss)]
        let size = runs.saturating_mul(petri_sim::Series::bytes_of_a_run(net)) as f64 / 1e9;
        (size >= 1.0).then(|| {
            trf!(
                "The results take about {n} GB of memory",
                n = crate::chart::short(size)
            )
        })
    }
}
