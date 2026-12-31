//! The results of a series: the table, the chart and the file of them.

use super::Quantity;
use super::job::named;
use super::search::{Axis, Found, Goal, Point};
use super::settings::{Wanted, title};
use crate::chart::{Cell, Chart, Line, short, within};
use crate::i18n::{tr, trf};
use eframe::egui::{self, RichText};
use petri_core::Net;
use petri_sim::{Collected, Estimate, RunOutcome};
use std::sync::{Arc, Mutex};

/// The most rows of the table in the window; the file has them all.
const MOST_ROWS: usize = 100;

/// What is known of a quantity at each of the points.
pub(super) type Known = (Quantity, Arc<Vec<Estimate>>);

/// What was asked for in the window when the runs began.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Setup {
    pub(super) axes: Vec<Axis>,
    pub(super) runs: u32,
    pub(super) columns: Vec<Quantity>,
    pub(super) wanted: Wanted,
    pub(super) end: f64,
    pub(super) warmup: f64,
    pub(super) seed: u64,
    pub(super) when: std::time::SystemTime,
}

/// The runs that are over, and the net they were of.
#[derive(Debug)]
pub(crate) struct Results {
    pub(crate) net: Net,
    pub(crate) parameters: Vec<String>,
    /// In the order of the values.
    pub(crate) points: Vec<Point>,
    pub(crate) goal: Option<Goal>,
    pub(crate) found: Option<Found>,
    /// Of a series of the window.
    pub(super) setup: Option<Setup>,
    /// Asked every frame.
    estimates: Mutex<Vec<Known>>,
}

fn together(runs: &[RunOutcome], which: usize, kind: usize) -> Collected {
    let all: Vec<&Collected> = (runs.iter())
        .filter_map(|run| run.collected.get(kind)?.get(which))
        .collect();
    Collected::together(all.into_iter())
}

impl Results {
    pub(super) fn new(
        net: Net,
        parameters: Vec<String>,
        points: Vec<Point>,
        goal: Option<Goal>,
        found: Option<Found>,
    ) -> Self {
        Self {
            net,
            parameters,
            points,
            goal,
            found,
            setup: None,
            estimates: Mutex::default(),
        }
    }

    /// Puts the runs together: all that can be asked of them stays, but not each by itself.
    pub(super) fn condensed(mut self, setup: Setup) -> Self {
        let known = (Quantity::all(&self.net).into_iter())
            .map(|quantity| {
                let of = self.points.iter().map(|p| quantity.estimate(&p.runs));
                (quantity, of.collect::<Vec<_>>())
            })
            // Nothing is told of the colours where only plain tokens go.
            .filter(|(_, of)| of.iter().any(|e| e.runs > 0))
            .collect();
        for point in &mut self.points {
            let kinds = point.runs.first().map_or(0, |run| run.collected.len());
            point.collected = (0..kinds)
                .map(|kind| {
                    (0..self.net.token_times.len())
                        .map(|which| together(&point.runs, which, kind))
                        .collect()
                })
                .collect();
            point.runs = Vec::new();
        }
        self.setup = Some(setup);
        self.with_known(known)
    }

    /// With what is known of the quantities, instead of the runs.
    pub(super) fn with_known(mut self, known: Vec<(Quantity, Vec<Estimate>)>) -> Self {
        let known = known.into_iter().map(|(q, of)| (q, Arc::new(of))).collect();
        self.estimates = Mutex::new(known);
        self
    }

    /// The quantities asked for so far; of runs put together, all there are.
    pub(super) fn known(&self) -> Vec<Known> {
        (self.estimates.lock()).map_or_else(|_| Vec::new(), |known| known.clone())
    }

    /// `quantity` at each of the points.
    pub(crate) fn estimates(&self, quantity: Quantity) -> Arc<Vec<Estimate>> {
        let count = || {
            let of = self.points.iter().map(|p| quantity.estimate(&p.runs));
            Arc::new(of.collect::<Vec<_>>())
        };
        let Ok(mut known) = self.estimates.lock() else {
            return count();
        };
        if let Some((_, of)) = known.iter().find(|(q, _)| *q == quantity) {
            return Arc::clone(of);
        }
        let of = count();
        known.push((quantity, Arc::clone(&of)));
        of
    }

    /// The times of way `which` in all the runs of point number `point`, of one kind of tokens if
    /// it is given.
    pub(crate) fn times(&self, point: usize, which: usize, kind: Option<usize>) -> Collected {
        let kind = kind.map_or(0, |k| k + 1);
        let Some(point) = self.points.get(point) else {
            return Collected::default();
        };
        if point.collected.is_empty() {
            return together(&point.runs, which, kind);
        }
        (point.collected.get(kind).and_then(|of| of.get(which)))
            .cloned()
            .unwrap_or_default()
    }

    /// The choice of a point, by its number, if there are several.
    pub(crate) fn choose_value(&self, ui: &mut egui::Ui, point: &mut usize) {
        *point = (*point).min(self.points.len().saturating_sub(1));
        if self.points.len() < 2 {
            return;
        }
        let text = |i: usize| named(&self.parameters, &self.points[i].at);
        crate::tools_ui::field(ui, |ui| {
            crate::tools_ui::dropdown("distribution-value")
                .width(150.0)
                .height(360.0)
                .selected_text(text(*point))
                .show_ui(ui, |ui| {
                    for i in 0..self.points.len() {
                        ui.selectable_value(point, i, text(i));
                    }
                });
        });
    }

    /// The best point found, in words, and of what: the chart may show another quantity.
    pub(super) fn found_text(&self) -> Option<String> {
        let (goal, found) = (self.goal?, self.found?);
        let of = self.estimates(goal.quantity)[found.best];
        let at = named(&self.parameters, &self.points[found.best].at);
        let value = within(of.mean, of.error);
        let mut text = title(goal.quantity, &self.net) + ". ";
        text += &if goal.greatest {
            trf!("The greatest is {value}, with {at}", value, at)
        } else {
            trf!("The least is {value}, with {at}", value, at)
        };
        text.push('.');
        if found.alike > 0 {
            text.push(' ');
            text.push_str(&trf!(
                "Points near it that the runs do not tell from it: {n}.",
                n = found.alike
            ));
        }
        if found.edge {
            text.push(' ');
            text.push_str(tr(
                "It is at the end of the values: beyond it there may be better ones.",
            ));
        }
        Some(text)
    }

    /// The choices of the values of the parameters after the second: each is a map of its own.
    pub(super) fn slices(&self) -> Vec<Vec<f64>> {
        let mut all: Vec<Vec<f64>> = Vec::new();
        for point in &self.points {
            let rest = point.at.get(2..).unwrap_or_default();
            if all.iter().all(|known| known != rest) {
                all.push(rest.to_vec());
            }
        }
        all.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        all
    }

    /// The slice with the best point, else the first.
    pub(super) fn usual_slice(&self) -> usize {
        let best = self.found.map(|f| self.points[f.best].at.get(2..));
        (self.slices().iter())
            .position(|s| best == Some(Some(s)))
            .unwrap_or(0)
    }

    /// The columns of the kind of column `shown` over the values of the parameter; with several
    /// parameters, a map of the column over the first two.
    pub(super) fn chart(&self, columns: &[Quantity], shown: usize, slice: usize) -> Option<Chart> {
        if self.points.len() < 2 {
            return None;
        }
        if self.parameters.len() > 1 {
            return self.map(*columns.get(shown)?, slice);
        }
        let kind = columns.get(shown)?.kind;
        let mut same: Vec<Quantity> = Vec::new();
        for column in columns.iter().filter(|c| c.kind == kind) {
            if !same.contains(column) && same.len() < 4 {
                same.push(*column);
            }
        }
        let lines: Vec<Line> = (same.iter())
            .map(|column| {
                let mut line = Line {
                    name: column.name(&self.net),
                    marks: true,
                    ..Line::default()
                };
                for (point, of) in self.points.iter().zip(&*self.estimates(*column)) {
                    if of.runs > 0 {
                        line.points.push([point.at[0], of.mean]);
                        line.errors.push(of.error);
                    }
                }
                line
            })
            .collect();
        let y_name = match &lines[..] {
            [one] => format!("{}: {}", kind.name(), one.name),
            _ => kind.name().to_owned(),
        };
        Some(Chart {
            x_name: self.parameters.first()?.clone(),
            y_name,
            lines,
            mark: self.found.map(|f| self.points[f.best].at[0]),
            ..Chart::default()
        })
    }

    /// The number of the point of the chart at these values.
    pub(super) fn point_at(&self, at: [f64; 2], slice: usize) -> Option<usize> {
        let several = self.parameters.len() > 1;
        let slices = self.slices();
        let rest = slices.get(slice).or(slices.first())?;
        self.points.iter().position(|p| {
            let same = p.at[0] == at[0] && (!several || p.at[1] == at[1]);
            same && p.at.get(2..).unwrap_or_default() == rest
        })
    }

    /// Where a point is in the chart, if it is in this one.
    pub(super) fn place_of(&self, point: usize, slice: usize) -> Option<[f64; 2]> {
        let values = &self.points.get(point)?.at;
        let at = [*values.first()?, values.get(1).copied().unwrap_or(0.0)];
        (self.point_at(at, slice) == Some(point)).then_some(at)
    }

    fn map(&self, column: Quantity, slice: usize) -> Option<Chart> {
        let slices = self.slices();
        let slice = slices.get(slice).or(slices.first())?;
        let of = self.estimates(column);
        let mut cells = Vec::new();
        for (i, (point, of)) in self.points.iter().zip(&*of).enumerate() {
            if of.runs == 0 || point.at.get(2..) != Some(slice) {
                continue;
            }
            // One run again nearer still stands for all the piece it did in the grid.
            for (k, steps) in point.areas.iter().enumerate() {
                let half = |step: f64| if step > 0.0 { step / 2.0 } else { 0.5 };
                cells.push(Cell {
                    at: [point.at[0], point.at[1]],
                    half: [half(steps[0]), half(steps[1])],
                    value: of.mean,
                    error: of.error,
                    best: k + 1 == point.areas.len() && self.found.is_some_and(|f| f.best == i),
                });
            }
        }
        // The finer ones over the others.
        cells.sort_by(|a, b| {
            let size = |c: &Cell| c.half[0] * c.half[1];
            size(b).total_cmp(&size(a))
        });
        let title = format!("{}: {}", column.kind.name(), column.name(&self.net));
        Some(Chart {
            x_name: self.parameters[0].clone(),
            y_name: self.parameters[1].clone(),
            title,
            cells,
            ..Chart::default()
        })
    }

    /// The numbers of the points in the order of the table: the best first, if one was looked for.
    fn order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.points.len()).collect();
        if let (Some(goal), Some(found)) = (self.goal, self.found) {
            let of = self.estimates(goal.quantity);
            order.sort_by(|&a, &b| {
                let means = of[a].mean.total_cmp(&of[b].mean);
                let means = if goal.greatest {
                    means.reverse()
                } else {
                    means
                };
                // The best is the one with the most runs, whatever chance gave to the others.
                (b == found.best)
                    .cmp(&(a == found.best))
                    .then((of[a].runs == 0).cmp(&(of[b].runs == 0)))
                    .then(means)
            });
        }
        order
    }

    pub(super) fn table(&self, ui: &mut egui::Ui, columns: &[Quantity], shown: &mut usize) {
        egui::ScrollArea::horizontal()
            .auto_shrink([false, true])
            .show(ui, |ui| {
                egui::Grid::new("series-table")
                    .striped(true)
                    .show(ui, |ui| self.rows(ui, columns, shown));
            });
        if self.points.len() > MOST_ROWS {
            ui.weak(trf!(
                "The first {shown} rows of {all}: the file of the table has them all",
                shown = MOST_ROWS,
                all = self.points.len()
            ));
        }
    }

    fn rows(&self, ui: &mut egui::Ui, columns: &[Quantity], shown: &mut usize) {
        for parameter in &self.parameters {
            ui.label(RichText::new(parameter).weak());
        }
        if self.parameters.is_empty() {
            ui.label("");
        }
        for (i, column) in columns.iter().enumerate() {
            let title = format!("{}\n{}", column.kind.name(), column.name(&self.net));
            let title = RichText::new(title).small();
            if ui
                .selectable_label(i == *shown, title)
                .on_hover_text(tr("Show it in the chart"))
                .clicked()
            {
                *shown = i;
            }
        }
        ui.end_row();
        let of: Vec<_> = columns.iter().map(|c| self.estimates(*c)).collect();
        for i in self.order().into_iter().take(MOST_ROWS) {
            let best = self.found.is_some_and(|f| f.best == i);
            for value in &self.points[i].at {
                let mut text = RichText::new(value.to_string());
                if best {
                    text = text.strong();
                }
                ui.label(text);
            }
            if self.parameters.is_empty() {
                ui.label("");
            }
            for of in &of {
                let of = of[i];
                let mut text = RichText::new(match of.runs {
                    0 => "–".to_owned(),
                    1 => short(of.mean),
                    _ => within(of.mean, of.error),
                });
                if best {
                    text = text.strong();
                }
                ui.label(text).on_hover_text(trf!(
                    "{runs} runs: mean {mean}, deviation between them {deviation}",
                    runs = of.runs,
                    mean = short(of.mean),
                    deviation = short(of.deviation)
                ));
            }
            ui.end_row();
        }
    }

    /// The table as a file for a spreadsheet: of every quantity its mean, error and deviation.
    pub(super) fn save(&self, columns: &[Quantity]) -> Option<Result<std::path::PathBuf, String>> {
        let mut head = self.parameters.clone();
        head.push(tr("Runs").into());
        for column in columns {
            let name = format!("{}: {}", column.kind.name(), column.name(&self.net));
            head.push(name.clone());
            head.push(format!("{name}, ± 95 %"));
            head.push(format!("{name}, {}", tr("deviation")));
        }
        let of: Vec<_> = columns.iter().map(|c| self.estimates(*c)).collect();
        let rows: Vec<Vec<f64>> = (self.points.iter().enumerate())
            .map(|(i, point)| {
                let mut row = point.at.clone();
                #[allow(clippy::cast_precision_loss)]
                row.push(point.count as f64);
                for of in &of {
                    row.extend([of[i].mean, of[i].error, of[i].deviation]);
                }
                row
            })
            .collect();
        crate::spreadsheet::save(&self.net.name, &head, &rows)
    }
}
