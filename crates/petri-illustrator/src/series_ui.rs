//! The window of a series of runs: parameters of the model go through values, the net runs
//! several times with each, and the results are shown with their errors in a table and a chart.

mod columns;
mod file;
mod job;
mod keep;
mod measure;
mod results;
mod search;
mod settings;
mod settling;

pub(crate) use job::{named, threads};
pub(crate) use keep::Keeping;
pub(crate) use measure::{Kind, Of, Quantity};
pub(crate) use results::Results;
pub(crate) use search::{Axis, Failed, Goal, MOST_AXES, Progress, Search, values};

use crate::app::{App, Mode};
use crate::chart::View;
use crate::i18n::{tr, trf};
use crate::token_times_ui::Distribution;
use crate::tools_ui::{dropdown, field, quiet_button};
use columns::next_quantity;
use eframe::egui::{self, RichText, Vec2};
use job::Job;
use keep::Reading;
use petri_core::Net;
use results::Setup;
use search::MOST_POINTS;
use settings::Wanted;
use settling::Settled;
use std::path::PathBuf;
use std::sync::Arc;

/// The settings of a series and its results.
#[derive(Debug)]
pub(crate) struct SeriesWindow {
    pub(crate) open: bool,
    axes: Vec<Axis>,
    runs: u32,
    columns: Vec<Quantity>,
    wanted: Wanted,
    /// Which of the columns the chart is of.
    shown: usize,
    /// Which map, with three parameters; the one with the best point if none is chosen.
    slice: Option<usize>,
    /// The part of the map shown, if not the whole.
    view: Option<View>,
    job: Option<Job<Results>>,
    results: Option<Arc<Results>>,
    /// Whether they are kept with the net, and where they are already.
    to_keep: bool,
    kept_at: Option<PathBuf>,
    reading: Option<Reading>,
    /// Results read that are not of the open net.
    other: Option<Arc<Results>>,
    /// Of these results and this net, whether the net has changed since.
    compared: Option<(Arc<Results>, Net, bool)>,
    settling: Option<Job<Settled>>,
    settled: Option<Settled>,
    problem: Option<String>,
}

impl Default for SeriesWindow {
    fn default() -> Self {
        Self {
            open: false,
            axes: Vec::new(),
            runs: settings::USUAL_RUNS,
            columns: Vec::new(),
            wanted: Wanted::default(),
            shown: 0,
            slice: None,
            view: None,
            job: None,
            results: None,
            to_keep: false,
            kept_at: None,
            reading: None,
            other: None,
            compared: None,
            settling: None,
            settled: None,
            problem: None,
        }
    }
}

/// What the user asked for in the results.
#[derive(Default)]
struct Asked {
    saved: Option<Result<PathBuf, String>>,
    /// To write the results to a file.
    save: bool,
    distribution: Option<Distribution>,
}

impl SeriesWindow {
    fn goal(&self) -> Option<Goal> {
        let quantity = *self.columns.get(self.wanted.column)?;
        (!self.axes.is_empty()).then_some(Goal {
            quantity,
            greatest: self.wanted.greatest?,
            rounds: self.wanted.rounds,
            runs: self.wanted.runs,
        })
    }

    fn names(&self) -> Vec<String> {
        self.axes.iter().map(|a| a.name.clone()).collect()
    }

    /// The results shown.
    pub(crate) fn results(&self) -> Option<&Results> {
        self.results.as_deref()
    }

    /// Takes what is ready; whether there are new results.
    fn receive(&mut self) -> bool {
        if let Some(outcome) = self.settling.as_ref().and_then(Job::outcome) {
            self.settling = None;
            match outcome {
                Ok(settled) => self.settled = Some(settled),
                Err(e) => self.problem = job::problem(&self.names(), &e),
            }
        }
        let Some(outcome) = self.job.as_ref().and_then(Job::outcome) else {
            return false;
        };
        self.job = None;
        match outcome {
            Ok(results) => {
                self.results = Some(Arc::new(results));
                (self.to_keep, self.kept_at, self.other) = (true, None, None);
                (self.slice, self.view) = (None, None);
                true
            }
            Err(e) => {
                self.problem = job::problem(&self.names(), &e);
                false
            }
        }
    }

    /// How far the runs are, with a button to stop them; whether there are any.
    fn progress(&mut self, ui: &mut egui::Ui) -> bool {
        let (part, round) = match (&self.job, &self.settling) {
            (Some(job), _) => job.part(),
            (None, Some(job)) => job.part(),
            (None, None) => return false,
        };
        ui.horizontal(|ui| {
            if ui.button(tr("Stop")).clicked() {
                (self.job, self.settling) = (None, None);
            }
            if round > 0 {
                ui.label(trf!(
                    "Look nearer {round} of {all}",
                    round,
                    all = self.wanted.rounds
                ));
            }
            ui.add(egui::ProgressBar::new(part).show_percentage());
        });
        true
    }

    /// The chart, the table and what can be done with them.
    fn results_ui(&mut self, ui: &mut egui::Ui, open: Option<&Distribution>) -> Asked {
        let mut asked = Asked::default();
        let Some(results) = &self.results else {
            return asked;
        };
        let columns: Vec<Quantity> = (self.columns.iter().copied())
            .filter(|c| c.exists(&results.net))
            .collect();
        if columns.is_empty() {
            return asked;
        }
        self.shown = self.shown.min(columns.len() - 1);
        if let Some(found) = results.found_text() {
            ui.strong(found);
        }
        let slices = results.slices();
        let mut slice = self.slice.unwrap_or_else(|| results.usual_slice());
        if slices.len() > 1 {
            let name = |i: usize| {
                slices.get(i).map_or_else(String::new, |rest| {
                    named(results.parameters.get(2..).unwrap_or_default(), rest)
                })
            };
            field(ui, |ui| {
                dropdown("series-slice")
                    .height(360.0)
                    .selected_text(name(slice))
                    .show_ui(ui, |ui| {
                        for i in 0..slices.len() {
                            if ui.selectable_value(&mut slice, i, name(i)).clicked() {
                                self.slice = Some(i);
                            }
                        }
                    });
            });
        }
        let column = columns[self.shown];
        let timed = column.kind.of() == Of::Way;
        let mut chart = results.chart(&columns, self.shown, slice);
        if let Some(chart) = &mut chart {
            chart.picks = timed;
            chart.view = self.view;
            chart.picked = (open.filter(|d| timed && d.which == column.of))
                .and_then(|d| results.place_of(d.series?, slice));
            let height = if chart.cells.is_empty() { 280.0 } else { 340.0 };
            let size = Vec2::new(ui.available_width().max(420.0), height);
            let clicked = chart.ui(ui, size);
            self.view = chart.view;
            if let Some(point) = clicked.and_then(|clicked| results.point_at(clicked, slice)) {
                let of = Distribution::of_series(point, column.of, column.colour);
                asked.distribution = Some(of);
            }
        }
        ui.horizontal_wrapped(|ui| {
            if let Some(chart) = chart.as_ref().filter(|c| !c.cells.is_empty()) {
                if let Some(best) = chart.around_the_best()
                    && quiet_button(ui, true, tr("To the best"))
                        .on_hover_text(tr("Shows the finest cells around it. The wheel zooms too"))
                        .clicked()
                {
                    self.view = Some(best);
                }
                if quiet_button(ui, self.view.is_some(), tr("Whole map")).clicked() {
                    self.view = None;
                }
                crate::chart::Colouring::ui(ui, chart.extent()[0]);
            }
            if let Some(chart) = &chart
                && quiet_button(ui, true, tr("Save the chart")).clicked()
            {
                asked.saved = chart.save(ui.ctx(), &results.net.name);
            }
            let hint = tr("The histogram of the times of all the runs, and the law that fits");
            if timed
                && quiet_button(ui, true, tr("Distribution"))
                    .on_hover_text(hint)
                    .clicked()
            {
                let point = results.found.map_or(0, |f| f.best);
                let of = Distribution::of_series(point, column.of, column.colour);
                asked.distribution = Some(of);
            }
            if quiet_button(ui, true, tr("Save the table")).clicked() {
                asked.saved = results.save(&columns);
            }
            let hint = tr("The map, the table and the distributions as a file to open here again");
            asked.save = quiet_button(ui, true, tr("Save the results"))
                .on_hover_text(hint)
                .clicked();
        });
        results.table(ui, &columns, &mut self.shown);
        let about = tr(
            "± is half the interval that covers the true mean with a probability of 95 %, by the \
             difference between the runs.",
        );
        ui.label(RichText::new(about).weak().small());
        asked
    }
}

impl App {
    /// Starts the runs that the window asks for.
    fn start_series(&mut self) {
        let series = &mut self.series;
        series.problem = None;
        let points = series.grid_size();
        if points > MOST_POINTS {
            series.problem = Some(trf!(
                "Too many choices of the values: at most {points}",
                points = MOST_POINTS
            ));
            return;
        }
        let search = Search {
            names: self.series.names(),
            values: self.series.axes.iter().map(Axis::values).collect(),
            goal: self.series.goal(),
            runs: self.series.runs,
            seed: self.sim.seed,
            end: self.sim.end,
            warmup: self.sim.warmup,
            most_steps: u64::MAX,
            net: self.document(),
        };
        if let Err(e) = search.check(&self.registry) {
            self.series.problem = job::problem(&search.names, &e);
            return;
        }
        let setup = Setup {
            axes: self.series.axes.clone(),
            runs: self.series.runs,
            columns: self.series.columns.clone(),
            wanted: self.series.wanted,
            end: search.end,
            warmup: search.warmup,
            seed: search.seed,
            when: std::time::SystemTime::now(),
        };
        self.series.job = Some(Job::start(move |registry, progress, stopped| {
            let results = search.run(registry, progress, stopped)?;
            Ok(results.condensed(setup))
        }));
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

    fn points_are_others(&mut self) {
        if let Some(shown) = self.distribution.as_mut().filter(|d| d.series.is_some()) {
            shown.series = Some(0);
            shown.forget();
        }
    }

    /// The window of the series, while it is open.
    pub(crate) fn series_window(&mut self, ctx: &egui::Context) {
        self.receive_kept();
        if self.series.receive() {
            self.points_are_others();
            self.keep_runs();
        }
        if !self.series.open || self.mode != Mode::Simulate {
            return;
        }
        let series = &self.series;
        if series.job.is_some() || series.settling.is_some() || series.reading.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let mut open = true;
        let mut asked = Asked::default();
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
                    .show(ui, |ui| asked = self.series_contents(ui));
            });
        if asked.distribution.is_some() {
            self.distribution = asked.distribution;
        }
        if asked.save {
            asked.saved = self.save_runs();
        }
        if let Some(result) = asked.saved {
            self.say_saved(result);
        }
        self.series.open = open;
    }

    fn series_contents(&mut self, ui: &mut egui::Ui) -> Asked {
        self.series.settings(ui, &self.net);
        let mut settle = false;
        let busy = self.series.job.is_some() || self.series.settling.is_some();
        ui.horizontal_wrapped(|ui| {
            self.sim.fields(ui);
            let can = !busy && !self.series.columns.is_empty();
            settle = (ui.add_enabled(can, egui::Button::new(tr("Find the warm-up"))))
                .on_hover_text(tr(
                    "Follows the quantities below from the start, in many runs, and finds from \
                     when on they no longer depend on it",
                ))
                .clicked();
        });
        ui.add_space(4.0);
        self.series.choose_columns(ui, &mut self.net);
        self.series.choose_wanted(ui, &self.net);
        ui.separator();
        let (mut start, mut open) = (false, false);
        if !self.series.progress(ui) {
            ui.horizontal(|ui| {
                start = ui.button(tr("Run")).clicked();
                ui.weak(self.series.runs_text());
                if let Some(text) = self.series.memory_text(&self.net) {
                    ui.colored_label(ui.visuals().warn_fg_color, text);
                }
                let hint = tr(
                    "From a file, instead of those here. The last results of a net that \
                     is saved are kept without that and come back with it",
                );
                open = quiet_button(ui, self.series.reading.is_none(), tr("Open results"))
                    .on_hover_text(hint)
                    .clicked();
            });
        }
        if let Some(problem) = &self.series.problem {
            ui.colored_label(ui.visuals().error_fg_color, problem);
        }
        if let Some(warmup) = self.series.settled_ui(ui) {
            self.sim.warmup = warmup;
        }
        if start {
            self.start_series();
        }
        if settle {
            self.start_settling();
        }
        if open {
            self.open_runs();
        }
        let changed = self.changed_since_runs();
        if self.series.about_results(ui, changed) {
            self.ask_for_net_of_runs(&ui.ctx().clone());
        }
        self.series.results_ui(ui, self.distribution.as_ref())
    }
}

#[cfg(test)]
mod tests;
