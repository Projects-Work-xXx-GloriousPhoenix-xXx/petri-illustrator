//! Fields of delays and channels.

use crate::i18n::tr;
use eframe::egui;
use petri_core::Delay;

/// The delay of a transition: the law and its parameters. Cleared, they go back to those of
/// `usual`.
pub(crate) fn delay_editor(ui: &mut egui::Ui, delay: &mut Delay, usual: &Delay) {
    ui.vertical(|ui| {
        let mean = delay.mean();
        crate::tools_ui::field(ui, |ui| {
            crate::tools_ui::dropdown("delay-law")
                .selected_text(law_name(delay))
                .show_ui(ui, |ui| {
                    // A new law keeps the mean.
                    for law in [
                        Delay::Constant { value: mean },
                        Delay::Uniform { mean, spread: 0.0 },
                        Delay::Exponential { mean },
                        Delay::Normal {
                            mean,
                            deviation: 0.0,
                        },
                        Delay::Erlang { mean, shape: 2 },
                        Delay::Empirical {
                            // Uniform from 0 to twice the mean (to 1 when there is no mean yet).
                            points: vec![
                                [0.0, 0.0],
                                [if mean > 0.0 { 2.0 * mean } else { 1.0 }, 1.0],
                            ],
                        },
                    ] {
                        let same = std::mem::discriminant(&law) == std::mem::discriminant(delay);
                        if ui.selectable_label(same, law_name(&law)).clicked() && !same {
                            *delay = law;
                        }
                    }
                });
        });
        let mean_of = usual.mean();
        let spread_of = match usual {
            Delay::Uniform { spread, .. } => *spread,
            Delay::Normal { deviation, .. } => *deviation,
            _ => 0.0,
        };
        let shape_of = match usual {
            Delay::Erlang { shape, .. } => f64::from(*shape),
            _ => 2.0,
        };
        let number = |ui: &mut egui::Ui, label: &str, base: f64, value: &mut f64| {
            ui.horizontal(|ui| {
                ui.label(label);
                crate::tools_ui::number(
                    ui,
                    base,
                    egui::DragValue::new(value)
                        .speed(0.1)
                        .range(0.0..=f64::MAX)
                        .max_decimals(4),
                );
            });
        };
        match delay {
            Delay::Constant { value } => number(ui, tr("value"), mean_of, value),
            Delay::Uniform { mean, spread } => {
                number(ui, tr("mean"), mean_of, mean);
                number(ui, tr("± spread"), spread_of, spread);
            }
            Delay::Exponential { mean } => number(ui, tr("mean"), mean_of, mean),
            Delay::Normal { mean, deviation } => {
                number(ui, tr("mean"), mean_of, mean);
                number(ui, tr("deviation"), spread_of, deviation);
            }
            Delay::Erlang { mean, shape } => {
                number(ui, tr("mean"), mean_of, mean);
                ui.horizontal(|ui| {
                    ui.label(tr("phases")).on_hover_text(tr(
                        "The shape k: k exponential phases one after another. 1 is the \
                         exponential law; more phases, less spread.",
                    ));
                    crate::tools_ui::number(
                        ui,
                        shape_of,
                        egui::DragValue::new(shape).speed(0.1).range(1..=1000),
                    );
                });
            }
            Delay::Empirical { points } => empirical_editor(ui, points),
        }
        if !delay.is_valid() {
            ui.colored_label(
                ui.visuals().error_fg_color,
                tr("Values and probabilities must not decrease; probabilities go from 0 to 1."),
            );
        }
    });
}

/// The points of an empirical law: value and cumulative probability, a row each.
fn empirical_editor(ui: &mut egui::Ui, points: &mut Vec<[f64; 2]>) {
    let mut remove = None;
    egui::Grid::new("empirical-points")
        .num_columns(3)
        .spacing([6.0, 2.0])
        .show(ui, |ui| {
            ui.label(tr("value"));
            ui.label(tr("P(d ≤ value)"));
            ui.end_row();
            let n = points.len();
            // Cleared: as the point before, the last one with probability 1.
            let mut before = [0.0, 0.0];
            for (i, [x, p]) in points.iter_mut().enumerate() {
                crate::tools_ui::number(
                    ui,
                    before[0],
                    egui::DragValue::new(x)
                        .speed(0.1)
                        .range(0.0..=f64::MAX)
                        .max_decimals(4),
                );
                crate::tools_ui::number(
                    ui,
                    if i + 1 == n { 1.0 } else { before[1] },
                    egui::DragValue::new(p)
                        .speed(0.01)
                        .range(0.0..=1.0)
                        .max_decimals(4),
                );
                before = [*x, *p];
                if n > 2
                    && crate::tools_ui::quiet_icon(ui, crate::tools_ui::paint_cross, tr("Remove"))
                        .on_hover_text(tr("Remove the point"))
                        .clicked()
                {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
    if let Some(i) = remove {
        points.remove(i);
    }
    if crate::tools_ui::quiet_button(ui, true, tr("＋ point"))
        .on_hover_text(tr(
            "Puts back a missing end (probability 0 or 1), or else a point halfway across the \
             widest step of probability",
        ))
        .clicked()
    {
        add_point(points);
    }
}

/// A new point for an empirical law: a missing end first (probability 1 at the end, 0 at the
/// start), else the middle of the widest step of probability (the later one of equal steps).
pub(super) fn add_point(points: &mut Vec<[f64; 2]>) {
    let (Some(&first), Some(&last)) = (points.first(), points.last()) else {
        points.extend([[0.0, 0.0], [1.0, 1.0]]);
        return;
    };
    if last[1] < 1.0 {
        // A step on as long as the last one, or 1.
        let step = match points.as_slice() {
            [.., a, b] if b[0] > a[0] => b[0] - a[0],
            _ => 1.0,
        };
        points.push([last[0] + step, 1.0]);
    } else if first[1] > 0.0 {
        points.insert(0, [first[0], 0.0]);
    } else if points.len() == 1 {
        points.insert(0, [0.0, 0.0]);
    } else {
        let mut widest = 0;
        for i in 0..points.len() - 1 {
            let width = |i: usize| points[i + 1][1] - points[i][1];
            if width(i) >= width(widest) {
                widest = i;
            }
        }
        let (a, b) = (points[widest], points[widest + 1]);
        points.insert(widest + 1, [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]);
    }
}

/// The channels of a transition: unlimited, or a number from 1.
pub(crate) fn channels_editor(ui: &mut egui::Ui, channels: &mut Option<u32>) {
    ui.horizontal(|ui| {
        let mut unlimited = channels.is_none();
        if crate::tools_ui::check(ui, &mut unlimited, tr("unlimited"))
            .on_hover_text(tr("As many firings at once as the tokens allow"))
            .changed()
        {
            *channels = if unlimited { None } else { Some(1) };
        }
        if let Some(n) = channels {
            crate::tools_ui::number(
                ui,
                1.0,
                egui::DragValue::new(n).speed(0.1).range(1..=u32::MAX),
            );
        }
    });
}

/// The field of a transition's probability.
pub(crate) fn probability_editor(ui: &mut egui::Ui, usual: f64, probability: &mut f64) {
    let field = egui::DragValue::new(probability)
        .speed(0.01)
        .range(0.0..=1.0)
        .max_decimals(4);
    crate::tools_ui::number(ui, usual, field);
}

fn law_name(delay: &Delay) -> &'static str {
    match delay {
        Delay::Constant { .. } => tr("constant"),
        Delay::Uniform { .. } => tr("uniform"),
        Delay::Exponential { .. } => tr("exponential"),
        Delay::Normal { .. } => tr("normal"),
        Delay::Erlang { .. } => tr("Erlang"),
        Delay::Empirical { .. } => tr("empirical"),
    }
}
