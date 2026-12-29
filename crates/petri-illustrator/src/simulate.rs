//! The Simulation mode: a timed run of the net with its statistics.

mod back;
mod fields;
mod results;

#[cfg(test)]
mod tests;

use crate::i18n::{tr, trf};
use eframe::egui;
use petri_core::{ArcKindRegistry, Marking, Measure, Net, ObjectId, Quantity, TransitionId};
use petri_sim::{EventKind, SimError, Simulation, Sought};

pub(crate) use fields::{channels_editor, delay_editor, probability_editor};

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
    /// The times of tokens the run collects.
    measured: Vec<petri_core::TokenTime>,
    trace: Vec<String>,
    /// For steps back.
    past: back::Past,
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
    /// How wide its part of the toolbar is in one row.
    pub(crate) bar_width: f32,
    /// How large the buttons at its right end are together.
    pub(crate) buttons_size: eframe::egui::Vec2,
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
            measured: Vec::new(),
            trace: Vec::new(),
            past: back::Past::default(),
            stopped: None,
            running: false,
            winding: None,
            outcome: None,
            speed: crate::speed::Speed::default(),
            bar_width: 0.0,
            buttons_size: eframe::egui::Vec2::ZERO,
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
        self.past.clear();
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

    /// The same with the copy of `o` after the one shown.
    pub(crate) fn marking_next(&self, net: &Net, o: ObjectId) -> Option<Marking> {
        let count = net.objects[o.0 as usize].count.max(1);
        // From 0, so that the number from 1 of the copy shown is that of the next.
        let next = self.copy(net, o) % count;
        let chosen = self.chosen();
        let run = self.run.as_ref()?;
        Some(run.marking_in(&|x| if x == o { next } else { chosen(x) }))
    }

    /// The same as [`Self::times`] of tokens of one kind, if it is given.
    pub(crate) fn times_of(&self, i: usize, kind: Option<usize>) -> Option<&petri_sim::Collected> {
        let Some(kind) = kind else {
            return self.times(i);
        };
        let kinds = self.run.as_ref()?.token_times_by_kind();
        kinds.get(kind)?.get(i).copied()
    }

    /// The same as [`Self::times`] by the kind of the tokens: the plain ones, then each colour.
    pub(crate) fn times_by_kind(&self, i: usize) -> Vec<petri_sim::Summary> {
        let run = self.run.as_ref();
        (run.map(petri_sim::Simulation::token_times_by_kind)
            .iter()
            .flatten())
        .filter_map(|times| times.get(i).map(|t| t.summary()))
        .collect()
    }

    /// The times collected for time `i` of the net, if a run has started.
    pub(crate) fn times(&self, i: usize) -> Option<&petri_sim::Collected> {
        self.run.as_ref()?.token_times().get(i).copied()
    }

    /// The tokens of `place` with their numbers in the run (see [`Simulation::numbers_in`]), in
    /// the copy shown, but of `next` in the one after it.
    pub(crate) fn numbers(
        &self,
        net: &Net,
        place: petri_core::PlaceId,
        next: Option<ObjectId>,
    ) -> Option<Vec<(u64, f64, usize)>> {
        let chosen = self.chosen();
        let after = next.map(|o| {
            (
                o,
                self.copy(net, o) % net.objects[o.0 as usize].count.max(1),
            )
        });
        let copy = |x| match after {
            Some((o, copy)) if o == x => copy,
            _ => chosen(x),
        };
        self.run.as_ref()?.numbers_in(place, &copy)
    }

    /// Forgets a run that does not collect the times `net` asks for now.
    pub(crate) fn measure(&mut self, net: &Net) {
        if self.run.is_some() && self.measured != net.token_times {
            self.reset();
        }
    }

    /// How many firings of `t` are in progress, in the copy shown.
    pub(crate) fn firing_count(&self, t: TransitionId) -> usize {
        (self.run.as_ref()).map_or(0, |run| run.firing_count_in(t, &self.chosen()))
    }

    /// The same for each kind of tokens it takes (see [`Simulation::firing_kinds_in`]).
    pub(crate) fn firing_kinds(&self, t: TransitionId) -> Vec<(Option<usize>, usize)> {
        (self.run.as_ref()).map_or_else(Vec::new, |run| run.firing_kinds_in(t, &self.chosen()))
    }

    /// The copies shown as the engine counts them, from 0.
    fn chosen(&self) -> impl Fn(ObjectId) -> u32 {
        |o| self.copies.get(&o).map_or(0, |n| n.saturating_sub(1))
    }

    fn start(&mut self, net: &Net, registry: &ArcKindRegistry) -> Result<(), SimError> {
        if self.run.is_none() {
            let mut run = Simulation::new(net, registry, self.seed)?;
            run.set_warmup(self.warmup);
            run.set_trace(true);
            self.measured.clone_from(&net.token_times);
            self.trace.clear();
            self.past.clear();
            self.past.keep(&run, &self.trace);
            self.run = Some(run);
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
            move |measure: &Measure| {
                let what = match measure.what {
                    Quantity::Tokens(p) => Quantity::Tokens(real[p.0 as usize]),
                    other => other,
                };
                run.quantity(&Measure {
                    what,
                    colour: measure.colour.clone(),
                })
            }
        });
        let value = value.as_ref().map(|f| f as &dyn Fn(&Measure) -> f64);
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

    /// Whether there is a step to take back.
    pub(crate) fn can_step_back(&self) -> bool {
        !self.running && (self.run.as_ref()).is_some_and(|run| run.steps() > 0 || run.waited())
    }

    /// Goes back to before the last step, or from the end of a run to its last step. Returns the
    /// time there.
    pub(crate) fn step_back(
        &mut self,
        net: &Net,
        registry: &ArcKindRegistry,
    ) -> Result<Option<f64>, SimError> {
        let Some(run) = &self.run else {
            return Ok(None);
        };
        let gather = |run: &mut Simulation, trace: &mut Vec<String>| gather(run, trace, net);
        let Some((run, trace)) = self.past.before(run, registry, gather)? else {
            return Ok(None);
        };
        let time = run.time();
        (self.run, self.trace) = (Some(run), trace);
        (self.stopped, self.winding, self.shown_at) = (None, None, None);
        (self.showing, self.owed) = (0.0, 0.0);
        Ok(Some(time))
    }

    fn collect(&mut self, net: &Net) {
        if let Some(run) = &mut self.run {
            gather(run, &mut self.trace, net);
            self.past.keep(run, &self.trace);
        }
    }
}

/// Takes the events of a run into its trace.
fn gather(run: &mut Simulation, trace: &mut Vec<String>, net: &Net) {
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
        let mut copy = event.copy.map_or(String::new(), |n| format!(" #{n}"));
        if let Some(kind) = event.kind_of_tokens {
            let colour = crate::token_colours::kind_name(&net.colours, kind);
            copy.push_str(&format!(" ({colour})"));
        }
        trace.push(format!("{:>10.3}  {name}{copy} {what}", event.time));
    }
    if trace.len() > TRACE_LIMIT {
        trace.drain(..trace.len() - TRACE_LIMIT);
    }
}
