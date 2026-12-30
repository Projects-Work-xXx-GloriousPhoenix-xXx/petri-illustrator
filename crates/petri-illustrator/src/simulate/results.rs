//! The panel of a run: its settings and statistics.

use super::{SimPanel, TRACE_LIMIT};
use crate::diagram::place_id;
use crate::i18n::{tr, trf};
use eframe::egui;
use eframe::egui::RichText;
use petri_core::{Net, ObjectId};

impl SimPanel {
    /// The choice of the copy the canvas shows, for each counted object.
    fn copy_choice(&mut self, ui: &mut egui::Ui, net: &Net) {
        let counted: Vec<ObjectId> = (0..net.objects.len())
            .filter(|&i| net.objects[i].count > 1)
            .map(|i| ObjectId(u32::try_from(i).unwrap_or(u32::MAX)))
            .collect();
        if counted.is_empty() {
            return;
        }
        ui.strong(tr("Copy on the canvas")).on_hover_text(tr(
            "Of an object ×N the canvas shows one copy, as in Edit mode: its own tokens and \
             firings. The run has them all",
        ));
        egui::Grid::new("shown-copies").show(ui, |ui| {
            for o in counted {
                ui.label(net.object_label(o));
                let mut copy = self.copy(net, o);
                let count = net.objects[o.0 as usize].count;
                let number = egui::DragValue::new(&mut copy).speed(0.1).range(1..=count);
                if crate::tools_ui::number(ui, 1.0, number).changed() {
                    self.copies.insert(o, copy);
                }
                ui.weak(trf!("of {count}", count));
                ui.end_row();
            }
        });
        ui.separator();
    }

    /// The settings in the toolbar.
    pub(crate) fn settings(&mut self, ui: &mut egui::Ui) {
        self.fields(ui);
        ui.separator();
        self.speed.ui(ui);
    }

    /// Warm-up, Until and Seed, as input boxes (see [`crate::tools_ui::number`]).
    pub(crate) fn fields(&mut self, ui: &mut egui::Ui) {
        let usual = Self::default();
        ui.label(tr("Warm-up"));
        crate::tools_ui::number(
            ui,
            usual.warmup,
            egui::DragValue::new(&mut self.warmup)
                .speed(1.0)
                .range(0.0..=f64::MAX),
        )
        .on_hover_text(tr("Statistics are kept only after this time"));
        ui.label(tr("Until"));
        crate::tools_ui::number(
            ui,
            usual.end,
            egui::DragValue::new(&mut self.end)
                .speed(1.0)
                .range(0.0..=f64::MAX),
        )
        .on_hover_text(tr("Model time to run to"));
        ui.label(tr("Seed"));
        crate::tools_ui::number(ui, 1.0, egui::DragValue::new(&mut self.seed).speed(1.0))
            .on_hover_text(tr("The same seed repeats the same run"));
    }

    /// The results in the side panel.
    pub(crate) fn results(&mut self, ui: &mut egui::Ui, net: &Net) {
        self.copy_choice(ui, net);
        let Some(run) = &self.run else {
            ui.heading(tr("Simulation"));
            ui.label(
                RichText::new(tr(
                    "Run goes to the end time; Forward goes from one event to the next. \
                     Delays are set on transitions in Edit mode.",
                ))
                .weak(),
            );
            return;
        };
        let stats = run.statistics();
        ui.heading(trf!("Time {time}", time = format!("{:.3}", run.time())));
        if self.running && self.end > 0.0 {
            #[allow(clippy::cast_possible_truncation)]
            let done = (run.time() / self.end).clamp(0.0, 1.0) as f32;
            ui.add(egui::ProgressBar::new(done).show_percentage());
        }
        if let Some(reason) = &self.stopped {
            ui.colored_label(
                ui.visuals().error_fg_color,
                trf!("Stopped: {reason}.", reason = crate::i18n::problem(&reason)),
            );
            ui.label(
                RichText::new(tr("Reset to start again after changing the net."))
                    .weak()
                    .small(),
            );
        }
        ui.label(
            RichText::new(trf!(
                "Statistics over {period} time units",
                period = format!("{:.3}", stats.period)
            ))
            .weak(),
        );
        if net.objects.iter().any(|o| o.count > 1) {
            ui.label(
                RichText::new(tr(
                    "Of an object ×N a row is for all its copies together; the one below it is \
                     for one copy: the mean and, in brackets, the least and the most.",
                ))
                .weak()
                .small(),
            );
        }
        ui.separator();

        ui.strong(tr("Places"));
        egui::Grid::new("place-stats").striped(true).show(ui, |ui| {
            ui.label(RichText::new(tr("Name")).weak());
            ui.label(RichText::new(tr("Now")).weak());
            ui.label(RichText::new(tr("Mean")).weak());
            ui.label(RichText::new(tr("Max")).weak());
            ui.end_row();
            // Grouped by object; reference places share the row of their place.
            let mut rows: Vec<usize> = (0..net.places.len())
                .filter(|&i| net.places[i].reference.is_none())
                .collect();
            rows.sort_by_key(|&i| net.places[i].object);
            for i in rows {
                let now = run.marking().as_slice().get(i).copied().unwrap_or(0);
                let s = stats.places.get(i).copied().unwrap_or_default();
                let place = &net.places[i];
                ui.label(counted_name(net, place.object, &place.name));
                ui.label(now.to_string());
                ui.label(format!("{:.4}", s.mean));
                ui.label(s.max.to_string());
                ui.end_row();
                if let Some(c) = s.copies {
                    each(ui);
                    ui.label("");
                    ui.weak(spread(s.mean, c.count, c.mean, 4));
                    ui.weak(c.max.to_string());
                    ui.end_row();
                }
                // What it is made of, if tokens of a colour have been in it.
                let coloured = (stats.kinds.iter().skip(1)).any(|k| k.places[i].max > 0);
                for (kind, of) in stats.kinds.iter().enumerate().filter(|_| coloured) {
                    let s = of.places[i];
                    if s.max == 0 {
                        continue;
                    }
                    let now = run.marking().of_kind(place_id(i), kind, net.places.len());
                    of_kind(ui, net, kind);
                    ui.weak(now.unwrap_or(0).to_string());
                    ui.weak(format!("{:.4}", s.mean));
                    ui.weak(s.max.to_string());
                    ui.end_row();
                }
            }
        });
        ui.separator();

        ui.strong(tr("Transitions"));
        egui::Grid::new("transition-stats")
            .striped(true)
            .show(ui, |ui| {
                ui.label(RichText::new(tr("Name")).weak());
                ui.label(RichText::new(tr("Busy")).weak()).on_hover_text(tr(
                    "Mean number of firings in progress; with one channel, the share of the \
                     time it was firing",
                ));
                ui.label(RichText::new(tr("Ended")).weak());
                ui.label(RichText::new(tr("Interrupted")).weak());
                ui.end_row();
                let mut rows: Vec<usize> = (0..net.transitions.len()).collect();
                rows.sort_by_key(|&i| net.transitions[i].object);
                for i in rows {
                    let s = stats.transitions.get(i).copied().unwrap_or_default();
                    let transition = &net.transitions[i];
                    ui.label(counted_name(net, transition.object, &transition.name));
                    ui.label(format!("{:.4}", s.busy));
                    ui.label(s.ends.to_string());
                    ui.label(s.interrupts.to_string());
                    ui.end_row();
                    if let Some(c) = s.copies {
                        each(ui);
                        ui.weak(spread(s.busy, c.count, c.busy, 4));
                        #[allow(clippy::cast_precision_loss)]
                        ui.weak(spread(s.ends as f64, c.count, c.ends, 1));
                        ui.label("");
                        ui.end_row();
                    }
                    for (kind, of) in stats.kinds.iter().enumerate() {
                        let Some(s) = of.transitions[i].filter(|s| s.ends > 0 || s.busy > 0.0)
                        else {
                            continue;
                        };
                        of_kind(ui, net, kind);
                        ui.weak(format!("{:.4}", s.busy));
                        ui.weak(s.ends.to_string());
                        ui.weak(s.interrupts.to_string());
                        ui.end_row();
                    }
                }
            });
        ui.separator();

        crate::tools_ui::section(trf!("Trace (last {TRACE_LIMIT})", TRACE_LIMIT))
            .default_open(false)
            .show(ui, |ui| {
                for line in &self.trace {
                    ui.monospace(line);
                }
            });
    }
}

/// The name of a node of `object` in the statistics: with how many there are of the objects
/// around it, `Camera ×200.Ready`.
fn counted_name(net: &Net, object: Option<petri_core::ObjectId>, name: &str) -> String {
    match object {
        Some(o) => format!("{}.{name}", net.object_label(o)),
        None => name.to_owned(),
    }
}

/// The head of the row for the tokens of one kind.
fn of_kind(ui: &mut egui::Ui, net: &Net, kind: usize) {
    use crate::token_colours::{kind_color, kind_name, named};
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        named(
            ui,
            kind_name(&net.colours, kind),
            kind_color(&net.colours, kind),
        );
    });
}

/// The head of the row for one copy.
fn each(ui: &mut egui::Ui) {
    ui.weak(format!("    {}", tr("one copy")));
}

/// The mean over `count` copies of a value that is `total` in all, and its range among them.
pub(super) fn spread(total: f64, count: u32, range: petri_sim::Range, decimals: usize) -> String {
    let mean = total / f64::from(count.max(1));
    let petri_sim::Range { least, most } = range;
    format!("{mean:.decimals$} ({least:.decimals$}–{most:.decimals$})")
}
