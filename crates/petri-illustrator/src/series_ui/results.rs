//! The results of a series: the table, the chart and the file of them.

use super::Quantity;
use crate::chart::{Chart, Line, short};
use crate::i18n::{tr, trf};
use eframe::egui::{self, RichText};
use petri_core::Net;
use petri_sim::RunOutcome;

/// The runs that are over, and the net they were of.
#[derive(Debug)]
pub(super) struct Results {
    pub(super) net: Net,
    pub(super) parameter: Option<String>,
    pub(super) values: Vec<f64>,
    pub(super) outcomes: Vec<Vec<RunOutcome>>,
}

impl Results {
    /// The columns of the kind of column `shown`, over the values of the parameter.
    pub(super) fn chart(&self, columns: &[Quantity], shown: usize) -> Option<Chart> {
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
                for (&value, runs) in self.values.iter().zip(&self.outcomes) {
                    let of = column.estimate(runs);
                    if of.runs > 0 {
                        line.points.push([value, of.mean]);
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
            x_name: self.parameter.clone()?,
            y_name,
            lines,
            ..Chart::default()
        })
    }

    pub(super) fn table(&self, ui: &mut egui::Ui, columns: &[Quantity], shown: &mut usize) {
        egui::ScrollArea::both()
            .max_height(260.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                egui::Grid::new("series-table")
                    .striped(true)
                    .show(ui, |ui| {
                        let parameter = self.parameter.as_deref().unwrap_or("");
                        ui.label(RichText::new(parameter).weak());
                        for (i, column) in columns.iter().enumerate() {
                            let title =
                                format!("{}\n{}", column.kind.name(), column.name(&self.net));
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
                        for (value, runs) in self.values.iter().zip(&self.outcomes) {
                            if self.parameter.is_some() {
                                ui.label(value.to_string());
                            } else {
                                ui.label("");
                            }
                            for column in columns {
                                let of = column.estimate(runs);
                                let text = match of.runs {
                                    0 => "–".to_owned(),
                                    1 => short(of.mean),
                                    _ => format!("{} ± {}", short(of.mean), short(of.error)),
                                };
                                ui.label(text).on_hover_text(trf!(
                                    "{runs} runs: mean {mean}, deviation between them {deviation}",
                                    runs = of.runs,
                                    mean = short(of.mean),
                                    deviation = short(of.deviation)
                                ));
                            }
                            ui.end_row();
                        }
                    });
            });
    }

    /// The table as a file for a spreadsheet: of every quantity its mean, error and deviation.
    pub(super) fn save(&self, columns: &[Quantity]) -> Option<Result<std::path::PathBuf, String>> {
        let mut head = vec![
            self.parameter.clone().unwrap_or_default(),
            tr("Runs").into(),
        ];
        for column in columns {
            let name = format!("{}: {}", column.kind.name(), column.name(&self.net));
            head.push(name.clone());
            head.push(format!("{name}, ± 95 %"));
            head.push(format!("{name}, {}", tr("deviation")));
        }
        let rows: Vec<Vec<f64>> = (self.values.iter().zip(&self.outcomes))
            .map(|(&value, runs)| {
                let mut row = vec![value];
                #[allow(clippy::cast_precision_loss)]
                row.push(runs.len() as f64);
                for column in columns {
                    let of = column.estimate(runs);
                    row.extend([of.mean, of.error, of.deviation]);
                }
                row
            })
            .collect();
        crate::spreadsheet::save(&self.net.name, &head, &rows)
    }
}
