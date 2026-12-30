//! From when on what a net shows does not depend on how it began, and the chart of that.

use super::job::{Job, named};
use super::measure::{Kind, Quantity};
use super::search::{failed, grid, nets};
use super::{SeriesWindow, threads};
use crate::app::App;
use crate::chart::{Chart, Line, short};
use crate::i18n::{tr, trf};
use crate::tools_ui::quiet_button;
use eframe::egui::{self, Vec2};
use petri_core::Net;
use petri_sim::{Series, Settling, settling};
use std::sync::atomic::Ordering;

/// Into how many parts the time is cut.
const PARTS: u32 = 200;
/// The fewest runs with each of the values: the curve of few is mostly chance.
const LEAST_RUNS: u32 = 60;

/// What was found of the quantities, with the parameters at the ends of their values.
#[derive(Debug)]
pub(super) struct Settled {
    net: Net,
    names: Vec<String>,
    points: Vec<Vec<f64>>,
    quantities: Vec<Quantity>,
    /// Of each point, for each of the quantities.
    of: Vec<Vec<Settling>>,
    end: f64,
}

/// Up to two digits: 347 is 350, and 0.123 is 0.13.
fn round_up(value: f64) -> f64 {
    if value <= 0.0 {
        return 0.0;
    }
    let unit = 10_f64.powf(value.log10().floor() - 1.0);
    let up = (value / unit - 1e-9).ceil() * unit;
    format!("{up:.10}").parse().unwrap_or(up)
}

impl Settled {
    fn part(&self) -> f64 {
        self.end / f64::from(PARTS)
    }

    /// The time from which on all of it is settled; or what is not, and with which values.
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn at(&self) -> Result<f64, (Quantity, &[f64])> {
        let mut latest = 0;
        for (at, of) in self.points.iter().zip(&self.of) {
            for (quantity, settling) in self.quantities.iter().zip(of) {
                latest = latest.max(settling.from.ok_or((*quantity, at.as_slice()))?);
            }
        }
        Ok(round_up(latest as f64 * self.part()))
    }

    /// Quantity `which` in time, a line for each choice of the values; smoothed a little.
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn chart(&self, which: usize) -> Option<Chart> {
        const AROUND: usize = 3;
        let quantity = *self.quantities.get(which)?;
        let lines = (self.points.iter().zip(&self.of).take(4))
            .map(|(at, of)| {
                let curve = &of[which].curve;
                let points = (0..curve.len()).filter_map(|k| {
                    let near = &curve[k.saturating_sub(AROUND)..(k + AROUND + 1).min(curve.len())];
                    let near: Vec<f64> = near.iter().copied().filter(|v| v.is_finite()).collect();
                    let mean = near.iter().sum::<f64>() / near.len() as f64;
                    (!near.is_empty()).then_some([(k as f64 + 0.5) * self.part(), mean])
                });
                Line {
                    name: named(&self.names, at),
                    points: points.collect(),
                    ..Line::default()
                }
            })
            .collect();
        Some(Chart {
            x_name: tr("Time").to_owned(),
            y_name: format!("{}: {}", quantity.kind.name(), quantity.name(&self.net)),
            lines,
            mark: self.at().ok(),
            ..Chart::default()
        })
    }

    /// What was found, in words.
    fn text(&self) -> String {
        match self.at() {
            Ok(at) if at <= 0.0 => tr("It is settled from the start: no warm-up is needed").into(),
            Ok(at) => trf!("Settled from about {at} on", at = short(at)),
            Err((quantity, at)) => {
                let mut what = format!("{}: {}", quantity.kind.name(), quantity.name(&self.net));
                if !at.is_empty() {
                    what = format!("{what}, {}", named(&self.names, at));
                }
                trf!(
                    "Not settled by {end}: {what}. Run longer; if it goes on growing, the net \
                     does not keep up, and there is no steady state",
                    end = short(self.end),
                    what
                )
            }
        }
    }
}

impl App {
    /// Starts looking for the time from which on the quantities chosen are settled.
    pub(super) fn start_settling(&mut self) {
        let net = self.document();
        let series = &mut self.series;
        let names: Vec<String> = series.axes.iter().map(|a| a.name.clone()).collect();
        // The longest to settle is at one end or the other: with the greatest load.
        let ends: Vec<Vec<f64>> = (series.axes.iter())
            .map(|axis| {
                let values = axis.values();
                match (values.first(), values.last()) {
                    (Some(a), Some(b)) if a.total_cmp(b).is_ne() => vec![*a, *b],
                    _ => values,
                }
            })
            .collect();
        let points = grid(&ends);
        series.problem = None;
        let nets = match nets(&net, &names, &points, &self.registry) {
            Ok(nets) => nets,
            Err((i, e)) => {
                let failed = super::search::Failed::Net(points[i].clone(), e);
                series.problem = super::job::problem(&names, &failed);
                return;
            }
        };
        let mut quantities: Vec<Quantity> = Vec::new();
        for column in &series.columns {
            let quantity = Quantity {
                kind: column.kind.settles_as(),
                ..*column
            };
            if !quantities.contains(&quantity) {
                quantities.push(quantity);
            }
        }
        let runs = Series {
            nets,
            runs: series.runs.clamp(LEAST_RUNS, 1000),
            seed: self.sim.seed,
            end: self.sim.end,
            warmup: 0.0,
            most_steps: u64::MAX,
        };
        series.settled = None;
        series.settling = Some(Job::start(move |registry, progress, stopped| {
            let all = runs.nets.len() * runs.runs as usize;
            progress.all.store(all, Ordering::Relaxed);
            let tell = |run: &petri_sim::RunOutcome| -> Vec<[f64; 2]> {
                quantities.iter().map(|q| q.come_to(run)).collect()
            };
            let told = runs
                .follow(PARTS, registry, threads(), &progress.done, stopped, &tell)
                .map_err(|e| failed(e, &points))?;
            let of = (told.iter())
                .map(|told| {
                    (0..quantities.len())
                        .map(|q| {
                            let of = |run: &Vec<Vec<[f64; 2]>>| run.iter().map(|p| p[q]).collect();
                            settling(&told.iter().map(of).collect::<Vec<_>>())
                        })
                        .collect()
                })
                .collect();
            Ok(Settled {
                net,
                names,
                points,
                quantities,
                of,
                end: runs.end,
            })
        }));
    }
}

impl SeriesWindow {
    /// What was found of the warm-up; returns the one the user takes.
    pub(super) fn settled_ui(&mut self, ui: &mut egui::Ui) -> Option<f64> {
        let settled = self.settled.as_ref()?;
        let (mut taken, mut hide) = (None, false);
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.label(settled.text());
            if let Ok(at) = settled.at() {
                let text = trf!("Set the warm-up to {at}", at = short(at));
                if quiet_button(ui, true, &text).clicked() {
                    taken = Some(at);
                }
            }
            hide = quiet_button(ui, true, tr("Hide")).clicked();
        });
        let shown = self.columns.get(self.shown).and_then(|c| {
            let of = Quantity {
                kind: c.kind.settles_as(),
                ..*c
            };
            settled.quantities.iter().position(|q| *q == of)
        });
        if let Some(mut chart) = settled.chart(shown.unwrap_or(0)) {
            chart.ui(ui, Vec2::new(ui.available_width().max(420.0), 220.0));
        }
        if hide || taken.is_some() {
            self.settled = None;
        }
        taken
    }
}

impl Kind {
    /// What tells when it is settled: an extreme or a deviation is as the mean.
    pub(super) fn settles_as(self) -> Self {
        match self {
            Self::MostTokens => Self::MeanTokens,
            Self::TimeDeviation | Self::ShortestTime | Self::LongestTime => Self::TokenTime,
            other => other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_rounded_up_to_two_digits() {
        let up = [347.0, 0.123, 100.0, 1001.0, 0.0].map(round_up);
        assert_eq!(up, [350.0, 0.13, 100.0, 1100.0, 0.0]);
    }
}
