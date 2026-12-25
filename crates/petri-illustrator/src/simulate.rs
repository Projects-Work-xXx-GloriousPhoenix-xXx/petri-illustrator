//! The Simulation mode: a timed run of the net with its statistics.

use crate::i18n::{tr, trf};
use eframe::egui::{self, RichText};
use petri_core::{ArcKindRegistry, Delay, Marking, Net, ObjectId, Quantity, TransitionId};
use petri_sim::{EventKind, SimError, Simulation, Sought};

/// Events kept for the trace in the panel.
const TRACE_LIMIT: usize = 500;
/// Time a long run may take per frame, so the window keeps responding.
const FRAME_BUDGET: std::time::Duration = std::time::Duration::from_millis(12);
/// Steps between looks at the clock.
const CHUNK: u64 = 256;
/// Real time, in seconds, a run at a set speed stops for when firings end: their output tokens
/// are shown in the places, even those that a firing starting at the same moment takes again.
const SHOW_ENDS: f64 = 0.2;
/// Least real time between two such stops, so that a fast run does not crawl.
const SHOW_GAP: f64 = 0.4;

/// Settings and the current run.
#[derive(Debug)]
pub(crate) struct SimPanel {
    pub(crate) end: f64,
    pub(crate) warmup: f64,
    pub(crate) seed: u64,
    run: Option<Simulation>,
    trace: Vec<String>,
    /// Why the run stopped, if it did.
    stopped: Option<String>,
    /// Whether Run is going on (a piece every frame).
    running: bool,
    /// Whether the run goes to the net's condition, not to the end time; and whether that was
    /// false since (see [`Simulation::run_until_true`]).
    winding: Option<bool>,
    /// How the last winding ended, to be told once.
    outcome: Option<String>,
    /// How fast Run goes.
    speed: crate::speed::Speed,
    /// Whether a run at a set speed stops where firings end (View → Show every token move).
    pub(crate) exact_moves: bool,
    /// Real time left to show the state between firings (see [`SHOW_ENDS`]).
    showing: f64,
    /// Model time that went by while it was shown, to make up afterwards.
    owed: f64,
    /// The model time of the last such stop.
    shown_at: Option<f64>,
    /// Which copy of a counted object the canvas shows, from 1; the first where none is chosen.
    copies: std::collections::BTreeMap<ObjectId, u32>,
}

impl Default for SimPanel {
    fn default() -> Self {
        Self {
            end: 1000.0,
            warmup: 0.0,
            seed: 1,
            run: None,
            trace: Vec::new(),
            stopped: None,
            running: false,
            winding: None,
            outcome: None,
            speed: crate::speed::Speed::default(),
            exact_moves: true,
            showing: 0.0,
            owed: 0.0,
            shown_at: None,
            copies: std::collections::BTreeMap::new(),
        }
    }
}

impl SimPanel {
    /// Forgets the run (the net changed, or the user asked).
    pub(crate) fn reset(&mut self) {
        self.run = None;
        self.trace.clear();
        self.stopped = None;
        self.running = false;
        self.showing = 0.0;
        self.owed = 0.0;
        self.shown_at = None;
    }

    pub(crate) fn is_running(&self) -> bool {
        self.running
    }

    pub(crate) fn stop(&mut self) {
        self.running = false;
    }

    /// Which copy of object `o` the canvas shows, from 1.
    pub(crate) fn copy(&self, net: &Net, o: ObjectId) -> u32 {
        let count = net.objects.get(o.0 as usize).map_or(1, |o| o.count);
        let chosen = self.copies.get(&o).copied().unwrap_or(1);
        chosen.clamp(1, count.max(1))
    }

    /// The marking to draw, if a run has started: of a counted object, that of the copy shown.
    pub(crate) fn marking(&self) -> Option<Marking> {
        self.run.as_ref().map(|run| run.marking_in(&self.chosen()))
    }

    /// How many firings of `t` are in progress, in the copy shown.
    pub(crate) fn firing_count(&self, t: TransitionId) -> usize {
        (self.run.as_ref()).map_or(0, |run| run.firing_count_in(t, &self.chosen()))
    }

    /// The copies shown as the engine counts them, from 0.
    fn chosen(&self) -> impl Fn(ObjectId) -> u32 {
        |o| self.copies.get(&o).map_or(0, |n| n.saturating_sub(1))
    }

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
                if crate::tools_ui::number(ui, number).changed() {
                    self.copies.insert(o, copy);
                }
                ui.weak(trf!("of {count}", count));
                ui.end_row();
            }
        });
        ui.separator();
    }

    fn start(&mut self, net: &Net, registry: &ArcKindRegistry) -> Result<(), SimError> {
        if self.run.is_none() {
            let mut run = Simulation::new(net, registry, self.seed)?;
            run.set_warmup(self.warmup);
            run.set_trace(true);
            self.run = Some(run);
            self.trace.clear();
        }
        Ok(())
    }

    /// Starts running to the end time from where the run is (from the start if there is none);
    /// [`SimPanel::tick`] then does it a piece per frame.
    pub(crate) fn run(&mut self, net: &Net, registry: &ArcKindRegistry) -> Result<(), SimError> {
        self.start(net, registry)?;
        self.stopped = None;
        self.running = true;
        self.winding = None;
        Ok(())
    }

    /// Starts running, at full speed, until the net's condition comes true (see
    /// [`Net::stop_when`]) or to the end time. A new run stops at once if it is true at the
    /// start; one going on, at the next time it comes true.
    pub(crate) fn wind(&mut self, net: &Net, registry: &ArcKindRegistry) -> Result<(), SimError> {
        let fresh = self.run.is_none();
        self.run(net, registry)?;
        self.showing = 0.0;
        self.owed = 0.0;
        self.winding = Some(fresh);
        Ok(())
    }

    /// How the last winding ended, once.
    pub(crate) fn take_outcome(&mut self) -> Option<String> {
        self.outcome.take()
    }

    /// The editor of the net's condition; returns whether to wind the run on to it.
    pub(crate) fn condition(&self, ui: &mut egui::Ui, net: &mut Net) -> bool {
        let value = (self.run.as_ref()).map(|run| {
            let real: Vec<_> = (0..net.places.len())
                .map(|i| net.resolve(petri_core::PlaceId(u32::try_from(i).unwrap_or(u32::MAX))))
                .collect();
            move |what| {
                run.quantity(match what {
                    Quantity::Tokens(p) => Quantity::Tokens(real[p.0 as usize]),
                    other => other,
                })
            }
        });
        let value = value.as_ref().map(|f| f as &dyn Fn(Quantity) -> f64);
        crate::stop_ui::editor(ui, net, value, self.running)
    }

    /// A piece of winding, as much as fits in [`FRAME_BUDGET`].
    fn wind_on(&mut self, net: &Net, registry: &ArcKindRegistry) -> Result<bool, SimError> {
        let (Some(run), Some(was_false)) = (&mut self.run, &mut self.winding) else {
            return Ok(true);
        };
        let condition = crate::stop_ui::resolved(net);
        let deadline = std::time::Instant::now() + FRAME_BUDGET;
        loop {
            match run.run_until_true(&condition, was_false, self.end, registry, CHUNK)? {
                Sought::More if std::time::Instant::now() < deadline => {}
                Sought::More => return Ok(false),
                Sought::Found => {
                    let time = format!("{:.3}", run.time());
                    self.outcome = Some(trf!("The condition came true at time {time}", time));
                    return Ok(true);
                }
                Sought::End => {
                    self.outcome = Some(trf!(
                        "The condition did not come true until time {end}",
                        end = self.end
                    ));
                    return Ok(true);
                }
            }
        }
    }

    /// Does a piece of a run: `seconds` of real time at the chosen speed (at Max, as much as fits
    /// in [`FRAME_BUDGET`]). Returns `Ok(true)` when the run has reached the end time.
    pub(crate) fn tick(
        &mut self,
        net: &Net,
        registry: &ArcKindRegistry,
        seconds: f64,
    ) -> Result<bool, SimError> {
        if self.winding.is_some() {
            let result = self.wind_on(net, registry);
            return self.after_piece(net, result);
        }
        let end = self.end;
        let Some(run) = &mut self.run else {
            self.running = false;
            return Ok(true);
        };
        let rate = self.speed.rate();
        // At a set speed the clock moves on by speed × real time, but never past the end.
        let mut advance = rate.map_or(f64::INFINITY, |rate| rate * seconds);
        // Whether to stop where firings have ended: at a set speed, not while making up time.
        let mut show = rate.is_some() && self.exact_moves;
        if self.showing > 0.0 {
            self.showing -= seconds;
            self.owed += advance;
            if self.showing > 0.0 {
                return Ok(false);
            }
            advance = std::mem::take(&mut self.owed);
            show = false;
        }
        let target = (run.time() + advance).min(end);
        let deadline = std::time::Instant::now() + FRAME_BUDGET;
        let result = loop {
            if show {
                // One step at a time, to stop between firings.
                match run.run_until_bounded(target, registry, 1) {
                    Ok(false) => {
                        let gap = rate.unwrap_or_default() * SHOW_GAP;
                        if run.between_firings()
                            && self.shown_at.is_none_or(|at| run.time() - at >= gap)
                        {
                            self.shown_at = Some(run.time());
                            self.showing = SHOW_ENDS;
                            break Ok(false);
                        }
                        if std::time::Instant::now() >= deadline {
                            break Ok(false);
                        }
                    }
                    other => break other,
                }
                continue;
            }
            match run.run_until_bounded(target, registry, CHUNK) {
                Ok(false) if std::time::Instant::now() < deadline => {}
                other => break other,
            }
        };
        let result = result.map(|_| run.time() >= end);
        self.after_piece(net, result)
    }

    /// Gathers what a piece of the run did; `result` says whether it was the last one.
    fn after_piece(&mut self, net: &Net, result: Result<bool, SimError>) -> Result<bool, SimError> {
        self.collect(net);
        match result {
            Ok(done) => {
                self.running = !done;
                Ok(done)
            }
            Err(e) => {
                self.running = false;
                self.stopped = Some(e.to_string());
                Err(e)
            }
        }
    }

    /// Does the next single thing (one firing starts or ends). Returns what happened, or
    /// `None` if the net is dead.
    pub(crate) fn step(
        &mut self,
        net: &Net,
        registry: &ArcKindRegistry,
    ) -> Result<Option<String>, SimError> {
        self.start(net, registry)?;
        let Some(run) = &mut self.run else {
            return Ok(None);
        };
        let before = self.trace.len();
        let result = run.step(registry);
        self.collect(net);
        if let Err(e) = &result {
            self.stopped = Some(e.to_string());
        }
        let happened: Vec<&str> = self.trace[before.min(self.trace.len())..]
            .iter()
            .map(|line| line.trim())
            .collect();
        Ok(result?.then(|| happened.join("; ")))
    }

    fn collect(&mut self, net: &Net) {
        let Some(run) = &mut self.run else {
            return;
        };
        let events = run.take_events();
        // Only the last ones are kept: do not format the rest.
        let skip = events.len().saturating_sub(TRACE_LIMIT);
        for event in &events[skip..] {
            let name = net.qualified_transition_name(event.transition);
            let what = match event.kind {
                EventKind::Start => tr("starts"),
                EventKind::End => tr("ends"),
                EventKind::Interrupt => tr("is interrupted"),
            };
            let copy = event.copy.map_or(String::new(), |n| format!(" #{n}"));
            self.trace
                .push(format!("{:>10.3}  {name}{copy} {what}", event.time));
        }
        if self.trace.len() > TRACE_LIMIT {
            self.trace.drain(..self.trace.len() - TRACE_LIMIT);
        }
    }

    /// The settings in the toolbar.
    pub(crate) fn settings(&mut self, ui: &mut egui::Ui) {
        self.fields(ui);
        ui.separator();
        self.speed.ui(ui);
    }

    /// Until, Warm-up and Seed, as input boxes (see [`crate::tools_ui::number`]).
    fn fields(&mut self, ui: &mut egui::Ui) {
        ui.label(tr("Until"));
        crate::tools_ui::number(
            ui,
            egui::DragValue::new(&mut self.end)
                .speed(1.0)
                .range(0.0..=f64::MAX),
        )
        .on_hover_text(tr("Model time to run to"));
        ui.label(tr("Warm-up"));
        crate::tools_ui::number(
            ui,
            egui::DragValue::new(&mut self.warmup)
                .speed(1.0)
                .range(0.0..=f64::MAX),
        )
        .on_hover_text(tr("Statistics are kept only after this time"));
        ui.label(tr("Seed"));
        crate::tools_ui::number(ui, egui::DragValue::new(&mut self.seed).speed(1.0))
            .on_hover_text(tr("The same seed repeats the same run"));
    }

    /// The results in the side panel.
    pub(crate) fn results(&mut self, ui: &mut egui::Ui, net: &Net) {
        self.copy_choice(ui, net);
        let Some(run) = &self.run else {
            ui.heading(tr("Simulation"));
            ui.label(
                RichText::new(tr(
                    "Run goes to the end time; Step goes from one event to the next. \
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
                }
            });
        ui.separator();

        egui::CollapsingHeader::new(trf!("Trace (last {TRACE_LIMIT})", TRACE_LIMIT))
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

/// The head of the row for one copy.
fn each(ui: &mut egui::Ui) {
    ui.weak(format!("    {}", tr("one copy")));
}

/// The mean over `count` copies of a value that is `total` in all, and its range among them.
fn spread(total: f64, count: u32, range: petri_sim::Range, decimals: usize) -> String {
    let mean = total / f64::from(count.max(1));
    let petri_sim::Range { least, most } = range;
    format!("{mean:.decimals$} ({least:.decimals$}–{most:.decimals$})")
}

/// The delay of a transition: the law and its parameters.
pub(crate) fn delay_editor(ui: &mut egui::Ui, delay: &mut Delay) {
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
        let number = |ui: &mut egui::Ui, label: &str, value: &mut f64| {
            ui.horizontal(|ui| {
                ui.label(label);
                crate::tools_ui::number(
                    ui,
                    egui::DragValue::new(value)
                        .speed(0.1)
                        .range(0.0..=f64::MAX)
                        .max_decimals(4),
                );
            });
        };
        match delay {
            Delay::Constant { value } => number(ui, tr("value"), value),
            Delay::Uniform { mean, spread } => {
                number(ui, tr("mean"), mean);
                number(ui, tr("± spread"), spread);
            }
            Delay::Exponential { mean } => number(ui, tr("mean"), mean),
            Delay::Normal { mean, deviation } => {
                number(ui, tr("mean"), mean);
                number(ui, tr("deviation"), deviation);
            }
            Delay::Erlang { mean, shape } => {
                number(ui, tr("mean"), mean);
                ui.horizontal(|ui| {
                    ui.label(tr("phases")).on_hover_text(tr(
                        "The shape k: k exponential phases one after another. 1 is the \
                         exponential law; more phases, less spread.",
                    ));
                    crate::tools_ui::number(
                        ui,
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
            for (i, [x, p]) in points.iter_mut().enumerate() {
                crate::tools_ui::number(
                    ui,
                    egui::DragValue::new(x)
                        .speed(0.1)
                        .range(0.0..=f64::MAX)
                        .max_decimals(4),
                );
                crate::tools_ui::number(
                    ui,
                    egui::DragValue::new(p)
                        .speed(0.01)
                        .range(0.0..=1.0)
                        .max_decimals(4),
                );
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
fn add_point(points: &mut Vec<[f64; 2]>) {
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
            crate::tools_ui::number(ui, egui::DragValue::new(n).speed(0.1).range(1..=u32::MAX));
        }
    });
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

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ctx: &egui::Context, events: Vec<egui::Event>, delay: &mut Delay) -> egui::FullOutput {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| delay_editor(ui, delay));
        out.textures_delta.clear();
        out
    }

    /// Clicks the button labelled `label`, as the user would.
    fn click(ctx: &egui::Context, label: &str, nth: usize, delay: &mut Delay) {
        let out = frame(ctx, Vec::new(), delay);
        let update = out
            .platform_output
            .accesskit_update
            .expect("accesskit is on");
        let mut buttons: Vec<egui::Pos2> = update
            .nodes
            .iter()
            .filter(|(_, n)| n.label() == Some(label))
            .filter_map(|(_, n)| n.bounds())
            .map(|b| {
                #[allow(clippy::cast_possible_truncation)]
                egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)
            })
            .collect();
        buttons.sort_by(|a, b| a.y.total_cmp(&b.y));
        let at = buttons[nth];
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        frame(ctx, vec![egui::Event::PointerMoved(at)], delay);
        frame(ctx, vec![press(true)], delay);
        frame(ctx, vec![press(false)], delay);
    }

    /// The net in the picture: T1 takes P2's token for 0.25, then puts it back and one in P1.
    fn loop_net() -> Net {
        let mut net = Net::new("loop");
        let p2 = net.add_place("P2", 1);
        let p1 = net.add_place("P1", 0);
        let t1 = net.add_transition("T1", 0);
        net.add_input(p2, t1, 1, "standard");
        net.add_output(t1, p2, 1);
        net.add_output(t1, p1, 1);
        net.transitions[t1.0 as usize].delay = Delay::Constant { value: 0.25 };
        net
    }

    #[test]
    fn a_run_at_a_set_speed_shows_the_tokens_put_out_before_they_are_taken_again() {
        let registry = ArcKindRegistry::with_builtins();
        let net = loop_net();
        let mut sim = SimPanel::default(); // 1×
        sim.run(&net, &registry).unwrap();
        let frame = 0.05;
        let mut seen = None;
        for _ in 0..40 {
            sim.tick(&net, &registry, frame).unwrap();
            if sim.firing_count(TransitionId(0)) == 0 {
                seen = Some(sim.marking().unwrap().as_slice().to_vec());
                break;
            }
        }
        // The token went back to P2 and one is in P1; T1 has not taken it yet.
        assert_eq!(seen, Some(vec![1, 1]));
        // The model clock keeps its pace: after a second of real time, 4 firings have ended.
        for _ in 0..20 {
            sim.tick(&net, &registry, frame).unwrap();
        }
        let p1 = sim.marking().unwrap().as_slice()[1];
        assert!((4..=5).contains(&p1), "{p1} tokens in P1");
    }

    #[test]
    fn without_exact_moves_a_run_does_not_stop_between_firings() {
        let registry = ArcKindRegistry::with_builtins();
        let net = loop_net();
        let mut sim = SimPanel {
            exact_moves: false,
            ..SimPanel::default()
        };
        sim.run(&net, &registry).unwrap();
        for _ in 0..40 {
            sim.tick(&net, &registry, 0.05).unwrap();
            assert_eq!(sim.firing_count(TransitionId(0)), 1);
        }
    }

    #[test]
    fn the_buttons_of_an_empirical_law_add_and_remove_points() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut delay = Delay::Empirical {
            points: vec![[1.0, 0.0], [2.0, 0.5], [6.0, 1.0]],
        };
        frame(&ctx, Vec::new(), &mut delay);
        click(&ctx, "＋ point", 0, &mut delay);
        assert_eq!(
            delay,
            Delay::Empirical {
                points: vec![[1.0, 0.0], [2.0, 0.5], [4.0, 0.75], [6.0, 1.0]],
            }
        );
        click(&ctx, "Remove", 1, &mut delay);
        assert_eq!(
            delay,
            Delay::Empirical {
                points: vec![[1.0, 0.0], [4.0, 0.75], [6.0, 1.0]],
            }
        );
    }

    #[test]
    fn a_new_point_puts_back_a_missing_end_and_then_splits_the_widest_step() {
        // The point with probability 1 was removed: it comes back first.
        let mut points = vec![[1.0, 0.0], [2.0, 0.5]];
        add_point(&mut points);
        assert_eq!(points, vec![[1.0, 0.0], [2.0, 0.5], [3.0, 1.0]]);
        // The one with probability 0 too.
        let mut points = vec![[2.0, 0.5], [3.0, 1.0]];
        add_point(&mut points);
        assert_eq!(points, vec![[2.0, 0.0], [2.0, 0.5], [3.0, 1.0]]);
        // Then the widest step is split, so repeated points spread out.
        let mut points = vec![[0.0, 0.0], [4.0, 1.0]];
        for _ in 0..3 {
            add_point(&mut points);
        }
        let probabilities: Vec<f64> = points.iter().map(|p| p[1]).collect();
        assert_eq!(probabilities, vec![0.0, 0.25, 0.5, 0.75, 1.0]);
        assert!(
            Delay::Empirical {
                points: points.clone()
            }
            .is_valid()
        );
    }

    /// 200 of the loop: the canvas shows one of them, the first unless another is chosen.
    #[test]
    fn the_canvas_shows_one_copy_of_a_counted_object() {
        let registry = ArcKindRegistry::with_builtins();
        let mut net = loop_net();
        let o = net.add_object("Camera", 0);
        net.objects[o.0 as usize].count = 200;
        for place in &mut net.places {
            place.object = Some(o);
        }
        net.transitions[0].object = Some(o);
        let mut sim = SimPanel::default();
        let started = |sim: &mut SimPanel, copy: u32| {
            sim.copies.insert(o, copy);
            let firing = sim.firing_count(TransitionId(0));
            let tokens = sim.marking().unwrap().as_slice()[0];
            assert_eq!(tokens, u64::from(firing == 0));
            firing
        };
        for steps in 1..=3 {
            sim.step(&net, &registry).unwrap();
            let all: usize = (1..=200).map(|copy| started(&mut sim, copy)).sum();
            assert_eq!(all, steps);
        }
        sim.copies.clear();
        assert_eq!(sim.copy(&net, o), 1);
        sim.copies.insert(o, 500);
        assert_eq!(sim.copy(&net, o), 200, "fewer since it was chosen");
    }
}
