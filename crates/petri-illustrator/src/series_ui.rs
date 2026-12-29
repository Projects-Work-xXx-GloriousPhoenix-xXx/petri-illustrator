//! The window of a series of runs: a parameter of the model goes through values, the net runs
//! several times with each, and the results are shown with their errors in a table and a chart.

mod job;
mod measure;
mod results;

pub(crate) use job::{nets, threads, values};
pub(crate) use measure::{Kind, Quantity};

use crate::app::{App, Mode};
use crate::i18n::{tr, trf};
use crate::tools_ui::{dropdown, field, number, paint_cross, quiet_button, quiet_icon};
use eframe::egui::{self, RichText, Vec2};
use job::Job;
use petri_core::Net;
use petri_sim::{Series, SeriesError};
use results::Results;

/// The most values of the parameter.
const MOST_VALUES: usize = 200;

/// The settings of a series and its results.
#[derive(Debug)]
pub(crate) struct SeriesWindow {
    pub(crate) open: bool,
    parameter: Option<String>,
    from: f64,
    to: f64,
    step: f64,
    runs: u32,
    columns: Vec<Quantity>,
    /// Which of the columns the chart is of.
    shown: usize,
    job: Option<(Job, Results)>,
    results: Option<Results>,
    problem: Option<String>,
}

impl Default for SeriesWindow {
    fn default() -> Self {
        Self {
            open: false,
            parameter: None,
            from: 1.0,
            to: 2.0,
            step: 0.25,
            runs: 10,
            columns: Vec::new(),
            shown: 0,
            job: None,
            results: None,
            problem: None,
        }
    }
}

impl SeriesWindow {
    /// Chooses the parameter to change, from its value now to twice that.
    fn choose(&mut self, net: &Net, name: &str) {
        self.parameter = Some(name.to_owned());
        let value = net.symbol(name).map_or(0.0, |s| s.value);
        let size = if value == 0.0 { 1.0 } else { value };
        (self.from, self.to) = (value, value + size);
        self.step = size / 5.0;
        // Of whole numbers, such as machines, whole steps.
        if value.fract() == 0.0 && value != 0.0 {
            self.step = self.step.abs().ceil();
        }
    }

    fn settings(&mut self, ui: &mut egui::Ui, net: &Net) {
        ui.horizontal(|ui| {
            ui.label(tr("Parameter")).on_hover_text(tr(
                "A parameter of the model that nodes and arcs are bound to. Without one the net \
                 runs as it is",
            ));
            let name = self.parameter.as_deref().unwrap_or(tr("none")).to_owned();
            let mut chosen = None;
            field(ui, |ui| {
                dropdown("series-parameter")
                    .selected_text(name)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(self.parameter.is_none(), tr("none"))
                            .clicked()
                        {
                            self.parameter = None;
                        }
                        for symbol in &net.symbols {
                            let now = self.parameter.as_ref() == Some(&symbol.name);
                            if ui.selectable_label(now, &symbol.name).clicked() {
                                chosen = Some(symbol.name.clone());
                            }
                        }
                    });
            });
            if let Some(name) = chosen {
                self.choose(net, &name);
            }
            if self.parameter.is_some() {
                for (label, value) in [
                    (tr("from"), &mut self.from),
                    (tr("to"), &mut self.to),
                    (tr("step"), &mut self.step),
                ] {
                    ui.label(label);
                    number(ui, egui::DragValue::new(value).speed(0.05).max_decimals(6));
                }
            }
        });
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
            number(
                ui,
                egui::DragValue::new(&mut self.runs)
                    .speed(0.1)
                    .range(1..=1000),
            );
        });
    }

    fn sought(&self) -> Vec<f64> {
        if self.parameter.is_some() {
            values(self.from, self.to, self.step, MOST_VALUES)
        } else {
            vec![0.0]
        }
    }

    /// What is told of the runs, as rows to change.
    fn choose_columns(&mut self, ui: &mut egui::Ui, net: &Net) {
        self.columns.retain(|c| c.exists(net));
        let mut remove = None;
        for (i, column) in self.columns.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                field(ui, |ui| {
                    dropdown(("series-kind", i))
                        .width(220.0)
                        .selected_text(column.kind.name())
                        .show_ui(ui, |ui| {
                            for kind in Kind::ALL {
                                let choices = kind.choices(net);
                                let Some((first, _)) = choices.first() else {
                                    continue;
                                };
                                let now = kind == column.kind;
                                if ui.selectable_label(now, kind.name()).clicked() && !now {
                                    let same = choices.iter().any(|(of, _)| *of == column.of);
                                    let alike = kind.choices(net) == column.kind.choices(net);
                                    if !(same && alike) {
                                        column.of = *first;
                                    }
                                    column.kind = kind;
                                }
                            }
                        });
                });
                let choices = column.kind.choices(net);
                let name = (choices.iter().find(|(of, _)| *of == column.of))
                    .map_or("?", |(_, name)| name.as_str());
                field(ui, |ui| {
                    dropdown(("series-of", i))
                        .width(180.0)
                        .height(360.0)
                        .selected_text(name)
                        .show_ui(ui, |ui| {
                            for (of, name) in &choices {
                                ui.selectable_value(&mut column.of, *of, name);
                            }
                        });
                });
                if quiet_icon(ui, paint_cross, tr("Remove")).clicked() {
                    remove = Some(i);
                }
            });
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

    /// Takes the results of the runs that are over.
    fn receive(&mut self) {
        let Some(outcome) = self.job.as_ref().and_then(|(job, _)| job.outcome()) else {
            return;
        };
        let Some((_, mut results)) = self.job.take() else {
            return;
        };
        let problem = |i: usize, e: &dyn std::fmt::Display| {
            let value = results.values.get(i).copied().unwrap_or(0.0);
            job::problem(results.parameter.as_deref(), value, &e)
        };
        match outcome {
            Ok(outcomes) => {
                results.outcomes = outcomes;
                self.results = Some(results);
            }
            Err(SeriesError::Stopped) => {}
            Err(SeriesError::Run(i, e)) => self.problem = Some(problem(i, &e)),
            Err(SeriesError::TooLong(i)) => {
                self.problem = Some(problem(i, &tr("the run takes too many steps")));
            }
        }
    }
}

/// What to add to the `columns`: first the times of tokens, then the next of the same kind as the
/// last one.
fn next_quantity(net: &Net, columns: &[Quantity]) -> Option<Quantity> {
    let kinds = match columns.last() {
        Some(last) => vec![last.kind],
        None => vec![Kind::TokenTime, Kind::MeanTokens, Kind::Busy],
    };
    let mut all = (kinds.iter())
        .flat_map(|&kind| (kind.choices(net).into_iter()).map(move |(of, _)| Quantity { kind, of }))
        .peekable();
    let first = all.peek().copied();
    all.find(|q| !columns.contains(q)).or(first)
}

impl App {
    /// Starts the runs that the window asks for.
    fn start_series(&mut self) {
        let net = self.document();
        let values = self.series.sought();
        let parameter = self.series.parameter.clone();
        self.series.problem = None;
        let name = parameter.clone().unwrap_or_default();
        match nets(&net, &name, &values, &self.registry) {
            Err((value, e)) => {
                self.series.problem = Some(job::problem(parameter.as_deref(), value, &e));
            }
            Ok(nets) => {
                let series = Series {
                    nets,
                    runs: self.series.runs,
                    seed: self.sim.seed,
                    end: self.sim.end,
                    warmup: self.sim.warmup,
                    most_steps: u64::MAX,
                };
                let results = Results {
                    net,
                    parameter,
                    values,
                    outcomes: Vec::new(),
                };
                self.series.job = Some((Job::start(series), results));
            }
        }
    }

    /// The button that opens the window, in the panel of the Simulation mode.
    pub(crate) fn series_button(&mut self, ui: &mut egui::Ui) {
        let hint = tr(
            "Run the net many times, with different values of a parameter if it has one, and \
             compare the results with their errors",
        );
        if quiet_button(ui, true, tr("Series of runs"))
            .on_hover_text(hint)
            .clicked()
        {
            self.series.open = true;
            if self.series.columns.is_empty() {
                (self.series.columns).extend(next_quantity(&self.net, &[]));
            }
        }
    }

    /// The window of the series, while it is open.
    pub(crate) fn series_window(&mut self, ctx: &egui::Context) {
        self.series.receive();
        if !self.series.open || self.mode != Mode::Simulate {
            return;
        }
        if self.series.job.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        if (self.series.parameter.as_ref()).is_some_and(|name| self.net.symbol(name).is_none()) {
            self.series.parameter = None;
        }
        let mut open = true;
        let (mut start, mut saved) = (false, None);
        egui::Window::new(tr("Series of runs"))
            .id(egui::Id::unique("series-of-runs"))
            .open(&mut open)
            .collapsible(true)
            .default_width(600.0)
            .resizable([true, false])
            .show(ctx, |ui| {
                // As high as what is in it, if the main window has room for that.
                let most = ctx.content_rect().height() - 90.0;
                egui::ScrollArea::vertical()
                    .max_height(most)
                    .min_scrolled_height(most)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let series = &mut self.series;
                        series.settings(ui, &self.net);
                        ui.add_space(4.0);
                        series.choose_columns(ui, &self.net);
                        ui.separator();
                        let values = series.sought();
                        if let Some((job, _)) = &series.job {
                            let mut stop = false;
                            ui.horizontal(|ui| {
                                stop = ui.button(tr("Stop")).clicked();
                                ui.add(egui::ProgressBar::new(job.part()).show_percentage());
                            });
                            if stop {
                                series.job = None;
                            }
                        } else {
                            ui.horizontal(|ui| {
                                start = ui.button(tr("Run")).clicked();
                                ui.weak(trf!(
                                    "{all} runs until {end}, warm-up {warmup}",
                                    all = values.len() * series.runs as usize,
                                    end = self.sim.end,
                                    warmup = self.sim.warmup
                                ))
                                .on_hover_text(tr("As in the toolbar, the first seed too"));
                            });
                        }
                        if let Some(problem) = &series.problem {
                            ui.colored_label(ui.visuals().error_fg_color, problem);
                        }
                        let Some(results) = &series.results else {
                            return;
                        };
                        let columns: Vec<Quantity> = (series.columns.iter().copied())
                            .filter(|c| c.exists(&results.net))
                            .collect();
                        if columns.is_empty() {
                            return;
                        }
                        series.shown = series.shown.min(columns.len() - 1);
                        let chart = (results.chart(&columns, series.shown))
                            .filter(|_| results.values.len() > 1);
                        if let Some(chart) = &chart {
                            chart.ui(ui, Vec2::new(ui.available_width().max(420.0), 280.0));
                        }
                        ui.horizontal(|ui| {
                            if let Some(chart) = &chart
                                && quiet_button(ui, true, tr("Save the chart")).clicked()
                            {
                                saved = chart.save(ctx, &results.net.name);
                            }
                            if quiet_button(ui, true, tr("Save the table")).clicked() {
                                saved = results.save(&columns);
                            }
                        });
                        results.table(ui, &columns, &mut series.shown);
                        ui.label(
                    RichText::new(tr(
                        "± is half the interval that covers the true mean with a probability of \
                         95 %, by the difference between the runs.",
                    ))
                    .weak()
                    .small(),
                );
                    });
            });
        if start {
            self.start_series();
        }
        if let Some(result) = saved {
            self.say_saved(result);
        }
        self.series.open = open;
    }
}

#[cfg(test)]
mod tests;
