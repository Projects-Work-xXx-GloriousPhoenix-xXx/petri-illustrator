//! The Simulation mode: a timed run of the net with its statistics.

use eframe::egui::{self, RichText};
use petri_core::{ArcKindRegistry, Delay, Marking, Net, TransitionId};
use petri_sim::{EventKind, SimError, Simulation};

/// Events kept for the trace in the panel.
const TRACE_LIMIT: usize = 500;
/// Time a long run may take per frame, so the window keeps responding.
const FRAME_BUDGET: std::time::Duration = std::time::Duration::from_millis(12);
/// Steps between looks at the clock.
const CHUNK: u64 = 2000;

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
    /// How fast Run goes.
    speed: crate::speed::Speed,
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
            speed: crate::speed::Speed::default(),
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
    }

    pub(crate) fn is_running(&self) -> bool {
        self.running
    }

    pub(crate) fn stop(&mut self) {
        self.running = false;
    }

    /// The marking to draw, if a run has started.
    pub(crate) fn marking(&self) -> Option<&Marking> {
        self.run.as_ref().map(Simulation::marking)
    }

    /// How many firings of `t` are in progress.
    pub(crate) fn firing_count(&self, t: TransitionId) -> usize {
        self.run.as_ref().map_or(0, |run| run.firing_count(t))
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
        Ok(())
    }

    /// Does a piece of a run: `seconds` of real time at the chosen speed (at Max, as much as fits
    /// in [`FRAME_BUDGET`]). Returns `Ok(true)` when the run has reached the end time.
    pub(crate) fn tick(
        &mut self,
        net: &Net,
        registry: &ArcKindRegistry,
        seconds: f64,
    ) -> Result<bool, SimError> {
        let end = self.end;
        let Some(run) = &mut self.run else {
            self.running = false;
            return Ok(true);
        };
        // At a set speed the clock moves on by speed × real time, but never past the end.
        let target = self
            .speed
            .rate()
            .map_or(end, |rate| (run.time() + rate * seconds).min(end));
        let deadline = std::time::Instant::now() + FRAME_BUDGET;
        let result = loop {
            match run.run_until_bounded(target, registry, CHUNK) {
                Ok(false) if std::time::Instant::now() < deadline => {}
                other => break other,
            }
        };
        let result = result.map(|_| run.time() >= end);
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
                EventKind::Start => "starts",
                EventKind::End => "ends",
                EventKind::Interrupt => "is interrupted",
            };
            self.trace
                .push(format!("{:>10.3}  {name} {what}", event.time));
        }
        if self.trace.len() > TRACE_LIMIT {
            self.trace.drain(..self.trace.len() - TRACE_LIMIT);
        }
    }

    /// The settings in the toolbar.
    pub(crate) fn settings(&mut self, ui: &mut egui::Ui) {
        ui.label("Until");
        ui.add(
            egui::DragValue::new(&mut self.end)
                .speed(1.0)
                .range(0.0..=f64::MAX),
        )
        .on_hover_text("Model time to run to");
        ui.label("Warm-up");
        ui.add(
            egui::DragValue::new(&mut self.warmup)
                .speed(1.0)
                .range(0.0..=f64::MAX),
        )
        .on_hover_text("Statistics are kept only after this time");
        ui.label("Seed");
        ui.add(egui::DragValue::new(&mut self.seed).speed(1.0))
            .on_hover_text("The same seed repeats the same run");
        ui.separator();
        self.speed.ui(ui);
    }

    /// The results in the side panel.
    pub(crate) fn results(&self, ui: &mut egui::Ui, net: &Net) {
        let Some(run) = &self.run else {
            ui.heading("Simulation");
            ui.label(
                RichText::new(
                    "Run goes to the end time; Step goes from one event to the next. \
                     Delays are set on transitions in Edit mode.",
                )
                .weak(),
            );
            return;
        };
        let stats = run.statistics();
        ui.heading(format!("Time {:.3}", run.time()));
        if self.running && self.end > 0.0 {
            #[allow(clippy::cast_possible_truncation)]
            let done = (run.time() / self.end).clamp(0.0, 1.0) as f32;
            ui.add(egui::ProgressBar::new(done).show_percentage());
        }
        if let Some(reason) = &self.stopped {
            ui.colored_label(ui.visuals().error_fg_color, format!("Stopped: {reason}."));
            ui.label(
                RichText::new("Reset to start again after changing the net.")
                    .weak()
                    .small(),
            );
        }
        ui.label(RichText::new(format!("Statistics over {:.3} time units", stats.period)).weak());
        ui.separator();

        ui.strong("Places");
        egui::Grid::new("place-stats").striped(true).show(ui, |ui| {
            ui.label(RichText::new("Name").weak());
            ui.label(RichText::new("Now").weak());
            ui.label(RichText::new("Mean").weak());
            ui.label(RichText::new("Max").weak());
            ui.end_row();
            // Grouped by object; reference places share the row of their place.
            let mut rows: Vec<usize> = (0..net.places.len())
                .filter(|&i| net.places[i].reference.is_none())
                .collect();
            rows.sort_by_key(|&i| net.places[i].object);
            for i in rows {
                let now = run.marking().as_slice().get(i).copied().unwrap_or(0);
                let s = stats.places.get(i).copied().unwrap_or_default();
                ui.label(net.qualified_place_name(crate::diagram::place_id(i)));
                ui.label(now.to_string());
                ui.label(format!("{:.4}", s.mean));
                ui.label(s.max.to_string());
                ui.end_row();
            }
        });
        ui.separator();

        ui.strong("Transitions");
        egui::Grid::new("transition-stats")
            .striped(true)
            .show(ui, |ui| {
                ui.label(RichText::new("Name").weak());
                ui.label(RichText::new("Busy").weak()).on_hover_text(
                    "Mean number of firings in progress; with one channel, the share of the \
                     time it was firing",
                );
                ui.label(RichText::new("Ended").weak());
                ui.label(RichText::new("Interrupted").weak());
                ui.end_row();
                let mut rows: Vec<usize> = (0..net.transitions.len()).collect();
                rows.sort_by_key(|&i| net.transitions[i].object);
                for i in rows {
                    let s = stats.transitions.get(i).copied().unwrap_or_default();
                    ui.label(net.qualified_transition_name(crate::diagram::transition_id(i)));
                    ui.label(format!("{:.4}", s.busy));
                    ui.label(s.ends.to_string());
                    ui.label(s.interrupts.to_string());
                    ui.end_row();
                }
            });
        ui.separator();

        egui::CollapsingHeader::new(format!("Trace (last {TRACE_LIMIT})"))
            .default_open(false)
            .show(ui, |ui| {
                for line in &self.trace {
                    ui.monospace(line);
                }
            });
    }
}

/// The delay of a transition: the law and its parameters.
pub(crate) fn delay_editor(ui: &mut egui::Ui, delay: &mut Delay) {
    ui.vertical(|ui| {
        let mean = delay.mean();
        egui::ComboBox::from_id_salt("delay-law")
            .selected_text(law_name(*delay))
            .show_ui(ui, |ui| {
                for law in [
                    Delay::Constant { value: mean },
                    Delay::Uniform { mean, spread: 0.0 },
                    Delay::Exponential { mean },
                ] {
                    let same = std::mem::discriminant(&law) == std::mem::discriminant(delay);
                    if ui.selectable_label(same, law_name(law)).clicked() && !same {
                        *delay = law;
                    }
                }
            });
        let number = |ui: &mut egui::Ui, label: &str, value: &mut f64| {
            ui.horizontal(|ui| {
                ui.label(label);
                ui.add(
                    egui::DragValue::new(value)
                        .speed(0.1)
                        .range(0.0..=f64::MAX)
                        .max_decimals(4),
                );
            });
        };
        match delay {
            Delay::Constant { value } => number(ui, "value", value),
            Delay::Uniform { mean, spread } => {
                number(ui, "mean", mean);
                number(ui, "± spread", spread);
            }
            Delay::Exponential { mean } => number(ui, "mean", mean),
        }
    });
}

/// The channels of a transition: unlimited, or a number from 1.
pub(crate) fn channels_editor(ui: &mut egui::Ui, channels: &mut Option<u32>) {
    ui.horizontal(|ui| {
        let mut unlimited = channels.is_none();
        if ui
            .checkbox(&mut unlimited, "unlimited")
            .on_hover_text("As many firings at once as the tokens allow")
            .changed()
        {
            *channels = if unlimited { None } else { Some(1) };
        }
        if let Some(n) = channels {
            ui.add(egui::DragValue::new(n).speed(0.1).range(1..=u32::MAX));
        }
    });
}

fn law_name(delay: Delay) -> &'static str {
    match delay {
        Delay::Constant { .. } => "constant",
        Delay::Uniform { .. } => "uniform",
        Delay::Exponential { .. } => "exponential",
    }
}
