//! The time tokens take from one place to another: what is measured, in the panel of the
//! Simulation mode, and its distribution with the laws that fit it, in a window.

use crate::app::{App, Mode};
use crate::chart::{Bar, Chart, Line, short};
use crate::diagram::place_id;
use crate::i18n::{tr, trf};
use crate::token_colours::{kind_color, kind_name, named};
use crate::tools_ui::{dropdown, field, paint_cross, quiet_button, quiet_icon, section_heading};
use eframe::egui::{self, RichText, Vec2};
use petri_core::{Delay, Net, PlaceId, TokenTime};
use petri_sim::{Collected, Fitted, Law, Summary, density, histogram};

/// The window with the distribution of one of the times.
#[derive(Debug, Clone, Default)]
pub(crate) struct Distribution {
    /// Of the runs of a series with the value of this number; else of the run in the window.
    pub(crate) series: Option<usize>,
    /// Which of the times of the net it is of, and of which kind of tokens, if not of all.
    pub(crate) which: usize,
    pub(crate) kind: Option<usize>,
    /// The law whose curve is drawn; the best one if none is chosen.
    chosen: Option<usize>,
    /// The laws, and for how many values they were found.
    laws: Option<(u64, Vec<Fitted>)>,
    /// The times of the runs of a series together.
    together: Option<Collected>,
    /// Asked for just now: its window goes over the others.
    raise: bool,
}

impl Distribution {
    /// That of a time in the runs of a series.
    pub(crate) fn of_series(value: usize, which: usize, kind: Option<usize>) -> Self {
        Self {
            series: Some(value),
            which,
            kind,
            raise: true,
            ..Self::default()
        }
    }

    /// What was found for other values is of no use.
    pub(crate) fn forget(&mut self) {
        *self = Self {
            series: self.series,
            which: self.which,
            kind: self.kind,
            ..Self::default()
        };
    }
}

/// The places to choose from, by name.
pub(crate) fn places(net: &Net) -> Vec<(PlaceId, String)> {
    let places: Vec<PlaceId> = (0..net.places.len())
        .filter(|&i| net.places[i].reference.is_none())
        .map(place_id)
        .collect();
    let names = crate::tree_ui::names(
        (places.iter().map(|&p| net.place_name(p).to_owned())).collect(),
        (places.iter().map(|&p| net.qualified_place_name(p))).collect(),
    );
    places.into_iter().zip(names).collect()
}

pub(crate) fn pick(
    ui: &mut egui::Ui,
    salt: egui::Id,
    width: f32,
    place: &mut PlaceId,
    places: &[(PlaceId, String)],
) {
    let name = (places.iter().find(|(p, _)| p == place)).map_or("?", |(_, name)| name);
    field(ui, |ui| {
        ui.set_max_width(width);
        dropdown(salt)
            .width(width)
            .height(360.0)
            .truncate()
            .selected_text(name)
            .show_ui(ui, |ui| {
                for (p, name) in places {
                    ui.selectable_value(place, *p, name);
                }
            })
            .response
            .on_hover_text(name);
    });
}

/// The places on the way of `time`, each with whether its tokens carry their start on.
pub(crate) fn way(ui: &mut egui::Ui, salt: egui::Id, net: &Net, time: &mut TokenTime) {
    if !net.leads(time) {
        let text = tr("Tokens cannot get from the first place to the second one");
        ui.colored_label(ui.visuals().warn_fg_color, text);
        return;
    }
    let way = net.way(time);
    if way.is_empty() {
        return;
    }
    crate::tools_ui::section(trf!("On the way: {n}", n = way.len()))
        .id_salt(salt)
        .show(ui, |ui| {
            for on in way {
                let mut carries = on.carries;
                let name = net.qualified_place_name(on.place);
                crate::tools_ui::check(ui, &mut carries, &name).on_hover_text(tr(
                    "Whether the tokens of this place carry the time on. Not those of a resource, \
                     such as a free machine: it goes from one token served to the next. At first a \
                     place that holds tokens at the start is taken for one",
                ));
                if carries != on.carries {
                    time.carries.retain(|&(p, _)| net.resolve(p) != on.place);
                    time.carries.push((on.place, carries));
                }
            }
        });
}

/// The mean, spread and range of `of` in a line.
fn summary_text(of: &Summary) -> String {
    trf!(
        "{n} tokens: mean {mean}, deviation {deviation}, from {least} to {most}",
        n = of.count,
        mean = short(of.mean),
        deviation = short(of.deviation),
        least = short(of.least),
        most = short(of.most)
    )
}

/// The law with its parameters, as it is written under a transition.
fn law_text(law: &Law) -> String {
    let law = match law {
        Law::Delay(law) => law,
        Law::Gamma { mean, shape } => return format!("gamma({}, {})", short(*mean), short(*shape)),
        Law::Lognormal { mean, deviation } => {
            return format!("lognorm({}, {})", short(*mean), short(*deviation));
        }
        Law::Weibull { scale, shape } => {
            return format!("weib({}, {})", short(*scale), short(*shape));
        }
    };
    match law {
        Delay::Uniform { mean, spread } => format!("unif({}, {})", short(*mean), short(*spread)),
        Delay::Exponential { mean } => format!("exp({})", short(*mean)),
        Delay::Normal { mean, deviation } => {
            format!("norm({}, {})", short(*mean), short(*deviation))
        }
        Delay::Erlang { mean, shape } => format!("erl({}, {shape})", short(*mean)),
        Delay::Constant { .. } | Delay::Empirical { .. } => String::new(),
    }
}

/// What the parameters of a law are, if it is none of those of a delay.
fn about_law(law: &Law) -> Option<&'static str> {
    match law {
        Law::Delay(_) => None,
        Law::Gamma { .. } => Some(tr("Gamma: the mean and the shape, which need not be whole")),
        Law::Lognormal { .. } => Some(tr("Lognormal: the mean and the deviation of the logarithm")),
        Law::Weibull { .. } => Some(tr("Weibull: the scale and the shape")),
    }
}

/// The histogram of `times` with the curve of `law` over it.
fn chart(times: &Collected, law: Option<&Law>) -> Chart {
    let of = times.summary();
    let values = times.values();
    #[allow(clippy::cast_precision_loss)]
    let n = values.len() as f64;
    let (least, most) = if of.most - of.least > 1e-9 * of.most.abs() {
        (of.least, of.most)
    } else {
        (of.least - 0.5, of.least + 0.5)
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let bins = (2.0 * n.cbrt()).ceil().clamp(5.0, 50.0) as u32;
    let width = (most - least) / f64::from(bins);
    let bars = (histogram(values, least, most, bins as usize).into_iter())
        .zip(0_u32..)
        .map(|(count, i)| {
            #[allow(clippy::cast_precision_loss)]
            let height = count as f64 / n;
            Bar {
                from: least + f64::from(i) * width,
                to: least + f64::from(i + 1) * width,
                height,
            }
        })
        .collect();
    let curve = law.map(|law| Line {
        name: law_text(law),
        points: (0..=200)
            .map(|i| {
                let x = least + f64::from(i) / 200.0 * (most - least);
                [x, density(law, x) * width]
            })
            .collect(),
        ..Line::default()
    });
    Chart {
        x_name: tr("Time of a token").to_owned(),
        y_name: tr("Share of the tokens").to_owned(),
        bars_name: tr("Collected").to_owned(),
        bars,
        lines: curve.into_iter().collect(),
        ..Chart::default()
    }
}

impl App {
    /// The times that are measured, in the panel of the Simulation mode.
    pub(crate) fn token_times(&mut self, ui: &mut egui::Ui) {
        section_heading(
            ui,
            tr("Time of tokens"),
            tr(
                "How long tokens take from one place to another: a client from the queue to the \
                 way out. Where a transition takes several tokens, the earliest of them counts. \
                 The tokens of a place are taken in the order they came",
            ),
        );
        let places = places(&self.net);
        let mut times = std::mem::take(&mut self.net.token_times);
        let mut remove = None;
        for (i, time) in times.iter_mut().enumerate() {
            let salt = egui::Id::unique(("token-time", i));
            ui.horizontal(|ui| {
                pick(ui, salt.with("from"), 96.0, &mut time.from, &places);
                ui.label("→");
                pick(ui, salt.with("to"), 96.0, &mut time.to, &places);
                if quiet_icon(ui, paint_cross, tr("Remove")).clicked() {
                    remove = Some(i);
                }
            });
            way(ui, salt.with("way"), &self.net, time);
            if let Some(times) = self.sim.times(i) {
                if times.count() == 0 {
                    ui.weak(tr("No token has come yet"));
                } else {
                    ui.label(summary_text(&times.summary()));
                    // By the colour of the tokens, if there are several.
                    let kinds = self.sim.times_by_kind(i);
                    let told: Vec<_> = kinds
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| s.count > 0)
                        .collect();
                    if told.len() > 1 {
                        for (k, of) in told {
                            let colours = &self.net.colours;
                            named(ui, kind_name(colours, k), kind_color(colours, k));
                            ui.label(summary_text(of));
                        }
                    }
                    if quiet_button(ui, true, tr("Distribution")).clicked() {
                        self.distribution = Some(Distribution {
                            which: i,
                            ..Distribution::default()
                        });
                    }
                }
            }
        }
        if let Some(i) = remove {
            times.remove(i);
            self.distribution = None;
        }
        if let (Some((first, _)), Some((last, _))) = (places.first(), places.last())
            && quiet_button(ui, true, tr("＋ time between places")).clicked()
        {
            times.push(TokenTime::new(*first, *last));
        }
        self.net.token_times = times;
        self.sim.measure(&self.net);
        ui.separator();
    }

    /// The window with the distribution of a time.
    pub(crate) fn distribution_window(&mut self, ctx: &egui::Context) {
        let Some(mut shown) = self.distribution.take() else {
            return;
        };
        let results = self.series.results();
        let net = match (shown.series, results) {
            (Some(_), Some(results)) => &results.net,
            (Some(_), None) => return,
            (None, _) => &self.net,
        };
        let Some(time) = net.token_times.get(shown.which) else {
            return;
        };
        if self.mode != Mode::Simulate {
            return;
        }
        let name = net.token_time_name(time);
        let running = shown.series.is_none() && self.sim.is_running();
        let mut open = true;
        let mut saved = None;
        let window = egui::Window::new(trf!("Time {name}", name))
            .id(egui::Id::unique("token-time-distribution"))
            .open(&mut open)
            .collapsible(false)
            .default_width(560.0)
            .show(ctx, |ui| {
                let before = (shown.series, shown.kind);
                ui.horizontal(|ui| {
                    if let (Some(value), Some(results)) = (&mut shown.series, results) {
                        results.choose_value(ui, value);
                    }
                    if net.has_coloured_tokens() {
                        let salt = egui::Id::unique("distribution-colour");
                        crate::token_colours::choose_kind(ui, salt, &mut shown.kind, &net.colours);
                    } else {
                        shown.kind = None;
                    }
                });
                if before != (shown.series, shown.kind) {
                    shown.forget();
                }
                if let (Some(value), Some(results), None) = (shown.series, results, &shown.together)
                {
                    shown.together = Some(results.times(value, shown.which, shown.kind));
                }
                let times = match shown.series {
                    Some(_) => shown.together.as_ref(),
                    None => self.sim.times_of(shown.which, shown.kind),
                };
                let Some(times) = times.filter(|t| t.count() > 0) else {
                    ui.weak(tr("No token has come yet"));
                    return;
                };
                ui.label(summary_text(&times.summary()));
                if running {
                    shown.laws = None;
                } else if shown.laws.as_ref().is_none_or(|(n, _)| *n != times.count()) {
                    shown.laws = Some((times.count(), petri_sim::fit(times.values())));
                }
                let laws = shown.laws.as_ref().map_or(&[][..], |(_, laws)| laws);
                let chosen = shown.chosen.unwrap_or(0);
                let mut chart = chart(times, laws.get(chosen).map(|l| &l.law));
                chart.ui(ui, Vec2::new(ui.available_width().max(420.0), 300.0));
                ui.horizontal(|ui| {
                    if quiet_button(ui, true, tr("Save the chart")).clicked() {
                        saved = chart.save(ctx, &name);
                    }
                    if quiet_button(ui, true, tr("Save the values")).clicked() {
                        let rows: Vec<Vec<f64>> = times.values().iter().map(|v| vec![*v]).collect();
                        saved = crate::spreadsheet::save(&name, std::slice::from_ref(&name), &rows);
                    }
                });
                ui.separator();
                if running {
                    ui.weak(tr("The laws are fitted when the run stops"));
                } else {
                    laws_table(ui, laws, chosen, &mut shown.chosen);
                }
            });
        if std::mem::take(&mut shown.raise)
            && let Some(window) = window
        {
            ctx.move_to_top(window.response.layer_id);
        }
        if let Some(result) = saved {
            self.say_saved(result);
        }
        if open {
            self.distribution = Some(shown);
        }
    }

    /// Tells that a file was written, or why it was not.
    pub(crate) fn say_saved(&mut self, result: Result<std::path::PathBuf, String>) {
        match result {
            Ok(path) => self.info(trf!("Exported {a}.", a = path.display())),
            Err(e) => self.error(e),
        }
    }
}

fn laws_table(ui: &mut egui::Ui, laws: &[Fitted], now: usize, chosen: &mut Option<usize>) {
    let Some(best) = laws.first() else {
        ui.weak(tr("Too few values, or all alike, to look for a law"));
        return;
    };
    ui.strong(if best.fits() {
        trf!("The best law: {law}", law = law_text(&best.law))
    } else {
        trf!("None fits; the nearest is {law}", law = law_text(&best.law))
    });
    egui::Grid::new("fitted-laws").striped(true).show(ui, |ui| {
        for (text, about) in [
            (
                tr("Law"),
                tr("Its parameters are taken from the values. Click one to see its curve"),
            ),
            ("χ²", tr("Pearson's statistic, with its degrees of freedom")),
            (
                tr("Probability"),
                tr(
                    "How likely values of this law would be at least as far from it: from 0.05 \
                    on, the law is said to fit",
                ),
            ),
            (
                tr("Distance"),
                tr("The largest difference between the distribution functions"),
            ),
        ] {
            ui.label(RichText::new(text).weak()).on_hover_text(about);
        }
        ui.label("");
        ui.end_row();
        for (i, of) in laws.iter().enumerate() {
            let mut law = ui.selectable_label(i == now, law_text(&of.law));
            if let Some(about) = about_law(&of.law) {
                law = law.on_hover_text(about);
            }
            if law.clicked() {
                *chosen = Some(i);
            }
            ui.label(format!("{} ({})", short(of.chi_squared), of.degrees));
            ui.label(format!("{:.3}", of.probability));
            ui.label(format!("{:.3}", of.distance));
            ui.label(if of.fits() {
                tr("fits")
            } else {
                tr("does not fit")
            });
            ui.end_row();
        }
    });
    ui.label(
        RichText::new(tr(
            "A time that is a sum of several delays and waits need not follow any of these laws. \
             With thousands of tokens the test refuses even a curve that is close: look at the \
             distance; one under 0.05 is a small difference.",
        ))
        .weak()
        .small(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A client every time unit, served for a random time by as many as come.
    fn app() -> App {
        let mut app = App::default();
        let net = &mut app.net;
        let [source, queue, done] = [1, 0, 0].map(|n| net.add_place("", n));
        let (come, serve) = (net.add_transition("", 0), net.add_transition("", 0));
        net.transitions[come.0 as usize].delay = Delay::Constant { value: 1.0 };
        net.transitions[serve.0 as usize].delay = Delay::Erlang {
            mean: 8.0,
            shape: 4,
        };
        net.add_input(source, come, 1, "standard");
        net.add_output(come, source, 1);
        net.add_output(come, queue, 1);
        net.add_input(queue, serve, 1, "standard");
        net.add_output(serve, done, 1);
        net.token_times = vec![TokenTime::new(queue, done)];
        app.set_mode(Mode::Simulate);
        app
    }

    #[test]
    fn the_law_of_a_time_is_found_and_shown() {
        let mut app = app();
        app.sim.end = 3000.0;
        app.sim.run(&app.net, &app.registry).unwrap();
        while !app.sim.tick(&app.net, &app.registry, 1.0).unwrap() {}
        app.distribution = Some(Distribution::default());
        let ctx = egui::Context::default();
        for _ in 0..2 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                app.token_times(ui);
                app.distribution_window(&ui.ctx().clone());
            });
            out.textures_delta.clear();
        }
        let shown = app.distribution.as_ref().expect("the window stays open");
        let (_, laws) = shown.laws.as_ref().expect("the run is over");
        assert!(
            matches!(laws[0].law, Law::Delay(Delay::Erlang { shape: 4, .. })),
            "{laws:?}"
        );
        let times = app.sim.times(0).unwrap();
        let chart = chart(times, Some(&laws[0].law));
        let sum: f64 = chart.bars.iter().map(|b| b.height).sum();
        assert!((sum - 1.0).abs() < 1e-9, "every token is in a bar");
    }

    /// Another place to measure needs another run; a run of the same times goes on.
    #[test]
    fn a_change_of_what_is_measured_starts_the_run_anew() {
        let mut app = app();
        app.sim.end = 10.0;
        app.sim.run(&app.net, &app.registry).unwrap();
        while !app.sim.tick(&app.net, &app.registry, 1.0).unwrap() {}
        app.sim.measure(&app.net);
        assert!(app.sim.times(0).is_some());
        app.net.token_times[0].from = PlaceId(0);
        app.sim.measure(&app.net);
        assert!(app.sim.times(0).is_none());
    }
}
