//! The timed, event-driven simulation of one net.
//!
//! The rules follow the coursework engine (`PetriObj`):
//! - a firing takes its input tokens when it starts, and puts its output tokens when its delay
//!   has passed; a transition may have several firings in progress, up to its channels (no limit
//!   by default; the coursework engine has one), but only one if it takes no tokens;
//! - at every moment, after the firings that end then have put their tokens, the engine starts
//!   firings while any transition is enabled and idle: the most preferred one first (the
//!   priority of its Petri object, then dynamic priority, then static priority), chosen at
//!   random among equals by their probabilities (as in PetriObjModelPaint: a probability of 1
//!   is an equal share, and probabilities are taken in proportion); firings of zero delay
//!   started then end in the next round at the same moment; a run whose zero delays never let
//!   time move on (a cycle of them, or ones that make more tokens than they take) stops with
//!   [`SimError::ZeroDelayLoop`];
//! - after a firing starts, a firing in progress whose hold arc no longer allows it is
//!   interrupted and its tokens go back.

use petri_core::{ArcKindRegistry, Error, Marking, Net, PlaceId, TransitionId};

use crate::rng::Rng;

/// Rounds of ending and starting firings at one moment before the run gives up: a cycle of zero
/// delays never lets time move on.
const MAX_ROUNDS_AT_ONE_MOMENT: u32 = 100_000;
/// Firings started at one moment before the run gives up: zero delays that make more tokens than
/// they take never let time move on either, though some transition can always start.
const MAX_STARTS_AT_ONE_MOMENT: u64 = 1_000_000;

/// Why a simulation could not go on.
#[derive(Debug, Clone, PartialEq)]
pub enum SimError {
    /// The net is not valid.
    Net(Error),
    /// Transitions with zero delay keep firing at this moment, so time cannot move on.
    /// `transitions` names the ones that were still firing when the run gave up.
    ZeroDelayLoop { time: f64, transitions: Vec<String> },
}

impl std::fmt::Display for SimError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Net(e) => e.fmt(f),
            Self::ZeroDelayLoop { time, transitions } => write!(
                f,
                "{} keep firing with zero delay at time {time}, so time cannot move on; \
                 give one of them a delay",
                transitions.join(", ")
            ),
        }
    }
}

impl std::error::Error for SimError {}

impl From<Error> for SimError {
    fn from(e: Error) -> Self {
        Self::Net(e)
    }
}

/// What happened to a transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    /// A firing started: the input tokens were taken.
    Start,
    /// A firing ended: the output tokens were put.
    End,
    /// A firing was interrupted by a hold arc: the input tokens went back.
    Interrupt,
}

/// One step of the run, for a trace.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Event {
    pub time: f64,
    pub transition: TransitionId,
    pub kind: EventKind,
}

/// Statistics of a place over the measured time.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlaceStats {
    /// Time-weighted mean number of tokens.
    pub mean: f64,
    /// Largest number of tokens.
    pub max: u64,
}

/// Statistics of a transition over the measured time.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TransitionStats {
    /// Mean number of firings in progress; for one channel, the share of the time it was firing.
    pub busy: f64,
    /// Firings that ended.
    pub ends: u64,
    /// Firings that were interrupted.
    pub interrupts: u64,
}

/// Statistics of a run, from the end of the warm-up to the current time.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Statistics {
    /// Length of the measured time.
    pub period: f64,
    pub places: Vec<PlaceStats>,
    pub transitions: Vec<TransitionStats>,
}

/// Which half of a round the run is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Starting firings while any transition can start.
    Starting,
    /// Ending the firings due now.
    Ending,
}

/// A firing in progress.
#[derive(Debug, Clone)]
struct Firing {
    end: f64,
    taken: Vec<(PlaceId, u64)>,
}

/// A run of a net in model time. Owns a copy of the net, so the original may change meanwhile.
#[derive(Debug, Clone)]
pub struct Simulation {
    net: Net,
    marking: Marking,
    time: f64,
    phase: Phase,
    /// Firings in progress, per transition.
    firings: Vec<Vec<Firing>>,
    rng: Rng,
    /// Statistics are kept from this time on.
    warmup: f64,
    area: Vec<f64>,
    max: Vec<u64>,
    busy: Vec<f64>,
    ends: Vec<u64>,
    interrupts: Vec<u64>,
    events: Vec<Event>,
    /// Whether to keep the events.
    trace: bool,
    /// Rounds handled at the current time, to catch zero-delay cycles.
    rounds: u32,
    /// Whether a firing ended at the current time and none has started since.
    just_ended: bool,
    /// How many firings in progress end at the current time or before (are due).
    due: usize,
    /// Firings started at the current time.
    starts_now: u64,
}

impl Simulation {
    /// A run of `net` from its initial marking at time 0, with random choices from `seed`.
    ///
    /// # Errors
    /// The net is not valid.
    pub fn new(net: &Net, registry: &ArcKindRegistry, seed: u64) -> Result<Self, SimError> {
        net.validate(registry)?;
        let marking = net.initial_marking();
        let (p, t) = (net.places.len(), net.transitions.len());
        Ok(Self {
            max: marking.as_slice().to_vec(),
            marking,
            net: net.clone(),
            time: 0.0,
            phase: Phase::Starting,
            firings: vec![Vec::new(); t],
            rng: Rng::new(seed),
            warmup: 0.0,
            area: vec![0.0; p],
            busy: vec![0.0; t],
            ends: vec![0; t],
            interrupts: vec![0; t],
            events: Vec::new(),
            trace: false,
            rounds: 0,
            just_ended: false,
            due: 0,
            starts_now: 0,
        })
    }

    /// Keep the events of the run (see [`Simulation::take_events`]).
    pub fn set_trace(&mut self, trace: bool) {
        self.trace = trace;
    }

    /// Statistics start at `warmup`; what happens before it is not counted.
    pub fn set_warmup(&mut self, warmup: f64) {
        self.warmup = warmup.max(0.0);
    }

    #[must_use]
    pub fn time(&self) -> f64 {
        self.time
    }

    #[must_use]
    pub fn marking(&self) -> &Marking {
        &self.marking
    }

    /// When the first of the firings of `t` in progress ends, if `t` is firing.
    #[must_use]
    pub fn firing_until(&self, t: TransitionId) -> Option<f64> {
        self.firings
            .get(t.0 as usize)?
            .iter()
            .map(|f| f.end)
            .min_by(f64::total_cmp)
    }

    /// How many firings of `t` are in progress.
    #[must_use]
    pub fn firing_count(&self, t: TransitionId) -> usize {
        self.firings.get(t.0 as usize).map_or(0, Vec::len)
    }

    /// Tokens the firings of `t` in progress have taken (they come back if interrupted).
    #[must_use]
    pub fn held_tokens(&self, t: TransitionId) -> u64 {
        self.firings.get(t.0 as usize).map_or(0, |firings| {
            firings
                .iter()
                .flat_map(|f| f.taken.iter().map(|&(_, n)| n))
                .sum()
        })
    }

    /// The events since the last call, if tracing is on.
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// Whether the run is between firings: the firings due now have all ended and none has
    /// started since. Their output tokens are in the places, even those that a firing starting at
    /// the same moment takes again: the state that lasts no model time, which a continuous run
    /// stops at to show (see [`Simulation::step`]).
    #[must_use]
    pub fn between_firings(&self) -> bool {
        self.just_ended && self.due == 0
    }

    /// When the next firing ends, if any is in progress.
    #[must_use]
    pub fn next_time(&self) -> Option<f64> {
        self.firings
            .iter()
            .flatten()
            .map(|f| f.end)
            .min_by(f64::total_cmp)
    }

    /// Runs until time `end` (firings that end later stay in progress).
    ///
    /// # Errors
    /// See [`SimError`].
    pub fn run_until(&mut self, end: f64, registry: &ArcKindRegistry) -> Result<(), SimError> {
        while !self.run_until_bounded(end, registry, u64::MAX)? {}
        Ok(())
    }

    /// Like [`Simulation::run_until`], but stops after `max_steps` steps (see
    /// [`Simulation::step`]), so that a caller can show progress and let the user stop a long
    /// run. Returns whether time `end` was reached.
    ///
    /// # Errors
    /// See [`SimError`].
    pub fn run_until_bounded(
        &mut self,
        end: f64,
        registry: &ArcKindRegistry,
        max_steps: u64,
    ) -> Result<bool, SimError> {
        for _ in 0..max_steps {
            if self.phase == Phase::Starting
                && self.candidates(registry)?.is_empty()
                && self.next_time().is_none_or(|n| n > end)
            {
                self.advance_to(end);
                return Ok(true);
            }
            if !self.step(registry)? {
                self.advance_to(end);
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Does the next single thing: starts one firing, or ends one, moving the clock on when
    /// nothing more happens at the current moment. Returns `false` if nothing is firing and
    /// nothing can start (the net is dead).
    ///
    /// # Errors
    /// See [`SimError`].
    pub fn step(&mut self, registry: &ArcKindRegistry) -> Result<bool, SimError> {
        loop {
            match self.phase {
                Phase::Starting => {
                    if let Some(t) = self.choose(registry)? {
                        self.start(t, registry)?;
                        return Ok(true);
                    }
                    let Some(next) = self.next_time() else {
                        return Ok(false);
                    };
                    if next > self.time {
                        self.advance_to(next);
                    } else {
                        // Zero-delay firings: another round at the same moment.
                        self.rounds += 1;
                        if self.rounds > MAX_ROUNDS_AT_ONE_MOMENT {
                            return Err(self.zero_delay_loop());
                        }
                    }
                    self.phase = Phase::Ending;
                }
                Phase::Ending => {
                    let due = if self.due == 0 {
                        None
                    } else {
                        self.firings.iter().enumerate().find_map(|(i, firings)| {
                            firings
                                .iter()
                                .position(|f| f.end <= self.time)
                                .map(|j| (i, j))
                        })
                    };
                    if let Some((i, j)) = due {
                        self.end(TransitionId(id(i)), j)?;
                        return Ok(true);
                    }
                    self.phase = Phase::Starting;
                }
            }
        }
    }

    /// Statistics from the end of the warm-up to now.
    #[must_use]
    pub fn statistics(&self) -> Statistics {
        let period = (self.time - self.warmup).max(0.0);
        let share = |x: f64| if period > 0.0 { x / period } else { 0.0 };
        let current = self.marking.as_slice();
        Statistics {
            period,
            places: (0..self.area.len())
                .map(|i| PlaceStats {
                    #[allow(clippy::cast_precision_loss)]
                    mean: if period > 0.0 {
                        self.area[i] / period
                    } else {
                        current[i] as f64
                    },
                    max: self.max[i],
                })
                .collect(),
            transitions: (0..self.busy.len())
                .map(|i| TransitionStats {
                    busy: share(self.busy[i]),
                    ends: self.ends[i],
                    interrupts: self.interrupts[i],
                })
                .collect(),
        }
    }

    /// Moves the clock to `until`, adding the time after the warm-up to the statistics.
    fn advance_to(&mut self, until: f64) {
        if until <= self.time {
            return;
        }
        self.rounds = 0;
        self.just_ended = false;
        self.starts_now = 0;
        if self.time < self.warmup && until >= self.warmup {
            // The warm-up ends within this stretch: counting starts from the state at its end.
            self.max = self.marking.as_slice().to_vec();
        }
        let from = self.time.max(self.warmup);
        if until > from {
            let dt = until - from;
            for (area, &tokens) in self.area.iter_mut().zip(self.marking.as_slice()) {
                #[allow(clippy::cast_precision_loss)]
                let tokens = tokens as f64;
                *area += tokens * dt;
            }
            for (busy, firings) in self.busy.iter_mut().zip(&self.firings) {
                #[allow(clippy::cast_precision_loss)]
                let count = firings.len() as f64;
                *busy += count * dt;
            }
        }
        self.time = until;
        self.due = self
            .firings
            .iter()
            .flatten()
            .filter(|f| f.end <= until)
            .count();
    }

    fn counting(&self) -> bool {
        self.time >= self.warmup
    }

    /// Starts a firing of `t`: takes its tokens, then interrupts the firings whose hold arcs no
    /// longer allow them.
    fn start(&mut self, t: TransitionId, registry: &ArcKindRegistry) -> Result<(), SimError> {
        self.starts_now += 1;
        if self.starts_now > MAX_STARTS_AT_ONE_MOMENT {
            return Err(self.zero_delay_loop());
        }
        let taken = self.net.start_firing(t, &mut self.marking, registry)?;
        self.just_ended = false;
        let rng = &mut self.rng;
        let delay = self.net.transition(t)?.delay.sample(&mut || rng.unit());
        let end = self.time + delay;
        if end <= self.time {
            self.due += 1;
        }
        self.firings[t.0 as usize].push(Firing { end, taken });
        self.record(t, EventKind::Start);
        self.interrupt_holders(registry)
    }

    /// Ends firing number `j` of `t`: puts its output tokens.
    fn end(&mut self, t: TransitionId, j: usize) -> Result<(), SimError> {
        let firings = &mut self.firings[t.0 as usize];
        if j < firings.len() {
            // The order of the firings does not matter, and a transition may have many.
            let firing = firings.swap_remove(j);
            if firing.end <= self.time {
                self.due -= 1;
            }
            self.net.finish_firing(t, &mut self.marking)?;
            if self.counting() {
                self.ends[t.0 as usize] += 1;
            }
            self.record(t, EventKind::End);
            self.update_max();
            self.just_ended = true;
        }
        Ok(())
    }

    /// The error for a cycle of zero delays: the transitions due now are the ones in it.
    fn zero_delay_loop(&self) -> SimError {
        let transitions = self
            .firings
            .iter()
            .enumerate()
            .filter(|(_, f)| f.iter().any(|f| f.end <= self.time))
            .map(|(i, _)| self.net.qualified_transition_name(TransitionId(id(i))))
            .collect();
        SimError::ZeroDelayLoop {
            time: self.time,
            transitions,
        }
    }

    /// The idle enabled transitions that are most preferred now.
    fn candidates(&self, registry: &ArcKindRegistry) -> Result<Vec<TransitionId>, SimError> {
        let mut best: Vec<TransitionId> = Vec::new();
        let mut best_key = (i64::MIN, i64::MIN, i64::MIN);
        for i in 0..self.net.transitions.len() {
            let t = TransitionId(id(i));
            if !self.has_free_channel(i) || !self.net.is_enabled(t, &self.marking, registry)? {
                continue;
            }
            let key = (
                self.net.object_priority(t),
                self.net.dynamic_priority(t, &self.marking, registry)?,
                self.net.transitions[i].priority,
            );
            if best.is_empty() || key > best_key {
                best.clear();
                best_key = key;
            }
            if key == best_key {
                best.push(t);
            }
        }
        Ok(best)
    }

    /// Whether transition `i` may start another firing: below its channels, and not already
    /// firing if it takes no tokens (it would start without end at one moment).
    fn has_free_channel(&self, i: usize) -> bool {
        let firings = &self.firings[i];
        let limit = self.net.transitions[i]
            .channels
            .map_or(usize::MAX, |c| c as usize);
        firings.len() < limit && firings.first().is_none_or(|f| !f.taken.is_empty())
    }

    /// The idle enabled transition to start now: the most preferred, at random among equals by
    /// their probabilities.
    fn choose(&mut self, registry: &ArcKindRegistry) -> Result<Option<TransitionId>, SimError> {
        let best = self.candidates(registry)?;
        let n = best.len();
        if n < 2 {
            return Ok(best.first().copied());
        }
        // A probability of 1 is an equal share of the choice.
        #[allow(clippy::cast_precision_loss, clippy::float_cmp)]
        let weights: Vec<f64> = best
            .iter()
            .map(|&t| match self.net.transitions[t.0 as usize].probability {
                1.0 => 1.0 / n as f64,
                p => p,
            })
            .collect();
        let total: f64 = weights.iter().sum();
        #[allow(clippy::float_cmp)]
        let all_equal = weights.iter().all(|&w| w == weights[0]);
        if all_equal || total <= 0.0 {
            return Ok(Some(best[self.rng.below(n)]));
        }
        let mut at = self.rng.unit() * total;
        for (&t, w) in best.iter().zip(&weights) {
            if at < *w {
                return Ok(Some(t));
            }
            at -= w;
        }
        Ok(best.last().copied())
    }

    /// Interrupts the firings in progress whose hold arcs no longer allow them.
    fn interrupt_holders(&mut self, registry: &ArcKindRegistry) -> Result<(), SimError> {
        for i in 0..self.firings.len() {
            if self.firings[i].is_empty() {
                continue;
            }
            let t = TransitionId(id(i));
            if !self.net.is_interrupted(t, &self.marking, registry)? {
                continue;
            }
            // The held condition is the transition's, so every firing of it stops.
            for firing in std::mem::take(&mut self.firings[i]) {
                if firing.end <= self.time {
                    self.due -= 1;
                }
                for (place, tokens) in firing.taken {
                    self.marking.give(place, tokens)?;
                }
                if self.counting() {
                    self.interrupts[i] += 1;
                }
                self.record(t, EventKind::Interrupt);
            }
            self.update_max();
        }
        Ok(())
    }

    fn update_max(&mut self) {
        if !self.counting() {
            return;
        }
        for (max, &tokens) in self.max.iter_mut().zip(self.marking.as_slice()) {
            *max = (*max).max(tokens);
        }
    }

    fn record(&mut self, transition: TransitionId, kind: EventKind) {
        if self.trace {
            self.events.push(Event {
                time: self.time,
                transition,
                kind,
            });
        }
    }
}

fn id(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use petri_core::Delay;

    use super::*;

    fn constant(net: &mut Net, t: TransitionId, value: f64) {
        net.transitions[t.0 as usize].delay = Delay::Constant { value };
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    /// One token goes round P0 → T0 (2) → P1 → T1 (3) → P0.
    fn cycle() -> (Net, TransitionId, TransitionId) {
        let mut net = Net::new("cycle");
        let p0 = net.add_place("P0", 1);
        let p1 = net.add_place("P1", 0);
        let t0 = net.add_transition("T0", 0);
        let t1 = net.add_transition("T1", 0);
        net.add_input(p0, t0, 1, "standard");
        net.add_output(t0, p1, 1);
        net.add_input(p1, t1, 1, "standard");
        net.add_output(t1, p0, 1);
        constant(&mut net, t0, 2.0);
        constant(&mut net, t1, 3.0);
        (net, t0, t1)
    }

    #[test]
    fn a_run_is_between_firings_after_the_ends_due_and_before_the_next_start() {
        let registry = ArcKindRegistry::with_builtins();
        let (net, _, _) = cycle();
        let mut sim = Simulation::new(&net, &registry, 1).unwrap();
        assert!(!sim.between_firings());
        sim.step(&registry).unwrap(); // T0 starts at 0
        assert!(!sim.between_firings());
        sim.step(&registry).unwrap(); // T0 ends at 2: its token is in P1
        assert!(sim.between_firings());
        assert!(close(sim.time(), 2.0));
        assert_eq!(sim.marking().as_slice(), &[0, 1]);
        sim.step(&registry).unwrap(); // T1 takes it at once
        assert!(!sim.between_firings());
        assert_eq!(sim.marking().as_slice(), &[0, 0]);
    }

    #[test]
    fn zero_delays_that_make_tokens_stop_the_run_instead_of_running_forever() {
        // T0 takes one token and puts two back at once: some transition can always start, and
        // time never moves on.
        let registry = ArcKindRegistry::with_builtins();
        let mut net = Net::new("growing");
        let p0 = net.add_place("P0", 1);
        let t0 = net.add_transition("T0", 0);
        net.add_input(p0, t0, 1, "standard");
        net.add_output(t0, p0, 2);
        let mut sim = Simulation::new(&net, &registry, 1).unwrap();
        let started = std::time::Instant::now();
        let error = sim.run_until(1.0, &registry).unwrap_err();
        assert!(matches!(error, SimError::ZeroDelayLoop { .. }), "{error}");
        assert!(close(sim.time(), 0.0));
        assert!(started.elapsed() < std::time::Duration::from_secs(30));
    }

    #[test]
    fn constant_delays_give_exact_statistics() {
        let registry = ArcKindRegistry::with_builtins();
        let (net, _, _) = cycle();
        let mut sim = Simulation::new(&net, &registry, 1).unwrap();
        sim.run_until(100.0, &registry).unwrap();
        let stats = sim.statistics();
        assert!(close(stats.period, 100.0));
        // T0 fires 2 of every 5 time units, T1 the other 3; the token is in neither place.
        assert!(close(stats.transitions[0].busy, 0.4));
        assert!(close(stats.transitions[1].busy, 0.6));
        assert_eq!(stats.transitions[0].ends, 20);
        assert_eq!(stats.transitions[1].ends, 20);
        assert!(close(stats.places[0].mean, 0.0));
        assert_eq!(stats.places[0].max, 1);
    }

    #[test]
    fn warmup_is_not_counted() {
        let registry = ArcKindRegistry::with_builtins();
        let (net, _, _) = cycle();
        let mut sim = Simulation::new(&net, &registry, 1).unwrap();
        sim.set_warmup(50.0);
        sim.run_until(100.0, &registry).unwrap();
        let stats = sim.statistics();
        assert!(close(stats.period, 50.0));
        assert!(close(stats.transitions[0].busy, 0.4));
        assert_eq!(stats.transitions[0].ends, 10);
    }

    #[test]
    fn steps_go_from_moment_to_moment() {
        let registry = ArcKindRegistry::with_builtins();
        let (net, t0, t1) = cycle();
        let mut sim = Simulation::new(&net, &registry, 1).unwrap();
        sim.set_trace(true);
        // One thing per step: T0 starts; at 2 it ends (the token is in P1); then T1 starts.
        assert!(sim.step(&registry).unwrap());
        assert_eq!(sim.firing_until(t0), Some(2.0));
        assert!(sim.step(&registry).unwrap());
        assert!(close(sim.time(), 2.0));
        assert_eq!(sim.marking().as_slice(), [0, 1]);
        assert_eq!(sim.firing_until(t1), None);
        assert!(sim.step(&registry).unwrap());
        assert_eq!(sim.firing_until(t1), Some(5.0));
        let kinds: Vec<_> = sim.take_events().iter().map(|e| e.kind).collect();
        assert_eq!(kinds, [EventKind::Start, EventKind::End, EventKind::Start]);
    }

    #[test]
    fn losing_a_held_token_interrupts_the_firing() {
        let registry = ArcKindRegistry::with_builtins();
        let mut net = Net::new("hold");
        let work = net.add_place("work", 1);
        let condition = net.add_place("condition", 1);
        let done = net.add_place("done", 0);
        let start = net.add_place("start", 1);
        let go = net.add_place("go", 0);
        let long = net.add_transition("long", 0);
        let timer = net.add_transition("timer", 0);
        let kill = net.add_transition("kill", 0);
        net.add_input(work, long, 1, "standard");
        net.add_input(condition, long, 1, "hold");
        net.add_output(long, done, 1);
        net.add_input(start, timer, 1, "standard");
        net.add_output(timer, go, 1);
        net.add_input(go, kill, 1, "standard");
        net.add_input(condition, kill, 1, "standard");
        constant(&mut net, long, 10.0);
        constant(&mut net, timer, 5.0);
        constant(&mut net, kill, 1.0);

        let mut sim = Simulation::new(&net, &registry, 1).unwrap();
        sim.run_until(20.0, &registry).unwrap();
        let stats = sim.statistics();
        // At 5 `kill` takes the condition: `long` stops and gives its token back.
        assert_eq!(stats.transitions[long.0 as usize].interrupts, 1);
        assert_eq!(stats.transitions[long.0 as usize].ends, 0);
        assert!(close(stats.transitions[long.0 as usize].busy, 5.0 / 20.0));
        assert_eq!(sim.marking().get(work), Some(1));
        assert_eq!(sim.marking().get(done), Some(0));
    }

    /// Two transitions compete for the token of one place, again and again.
    fn conflict(first: i64, second: i64) -> (Net, TransitionId, TransitionId) {
        let mut net = Net::new("conflict");
        let shared = net.add_place("shared", 1);
        let a = net.add_transition("A", first);
        let b = net.add_transition("B", second);
        for t in [a, b] {
            net.add_input(shared, t, 1, "standard");
            net.add_output(t, shared, 1);
            constant(&mut net, t, 1.0);
        }
        (net, a, b)
    }

    #[test]
    fn higher_priority_always_wins() {
        let registry = ArcKindRegistry::with_builtins();
        let (net, a, b) = conflict(0, 1);
        let mut sim = Simulation::new(&net, &registry, 3).unwrap();
        sim.run_until(50.0, &registry).unwrap();
        let stats = sim.statistics();
        assert_eq!(stats.transitions[a.0 as usize].ends, 0);
        assert_eq!(stats.transitions[b.0 as usize].ends, 50);
    }

    #[test]
    fn equals_are_chosen_at_random_and_a_seed_repeats_the_run() {
        let registry = ArcKindRegistry::with_builtins();
        let (net, a, b) = conflict(0, 0);
        let run = |seed| {
            let mut sim = Simulation::new(&net, &registry, seed).unwrap();
            sim.run_until(1000.0, &registry).unwrap();
            sim.statistics()
        };
        let stats = run(5);
        let (na, nb) = (
            stats.transitions[a.0 as usize].ends,
            stats.transitions[b.0 as usize].ends,
        );
        assert_eq!(na + nb, 1000);
        assert!((400..=600).contains(&na), "{na} of 1000");
        assert_eq!(run(5), stats);
        assert_ne!(run(6), stats);
    }

    #[test]
    fn equals_are_chosen_by_their_probabilities() {
        let registry = ArcKindRegistry::with_builtins();
        let (mut net, a, b) = conflict(0, 0);
        net.transitions[a.0 as usize].probability = 0.2;
        net.transitions[b.0 as usize].probability = 0.8;
        let mut sim = Simulation::new(&net, &registry, 11).unwrap();
        sim.run_until(5000.0, &registry).unwrap();
        let stats = sim.statistics();
        let na = stats.transitions[a.0 as usize].ends;
        assert_eq!(na + stats.transitions[b.0 as usize].ends, 5000);
        assert!((900..=1100).contains(&na), "{na} of 5000");

        // Probabilities that do not add up to 1 count in proportion: 0.1 against 0.3.
        net.transitions[a.0 as usize].probability = 0.1;
        net.transitions[b.0 as usize].probability = 0.3;
        let mut sim = Simulation::new(&net, &registry, 12).unwrap();
        sim.run_until(4000.0, &registry).unwrap();
        let na = sim.statistics().transitions[a.0 as usize].ends;
        assert!((900..=1100).contains(&na), "{na} of 4000");

        // A higher priority still wins whatever the probabilities.
        net.transitions[a.0 as usize].priority = 1;
        let mut sim = Simulation::new(&net, &registry, 13).unwrap();
        sim.run_until(100.0, &registry).unwrap();
        assert_eq!(sim.statistics().transitions[a.0 as usize].ends, 100);
    }

    #[test]
    fn random_delays_have_the_right_mean() {
        let registry = ArcKindRegistry::with_builtins();
        let (mut net, t0, t1) = cycle();
        net.transitions[t0.0 as usize].delay = Delay::Exponential { mean: 2.0 };
        net.transitions[t1.0 as usize].delay = Delay::Uniform {
            mean: 3.0,
            spread: 1.0,
        };
        let mut sim = Simulation::new(&net, &registry, 11).unwrap();
        sim.run_until(100_000.0, &registry).unwrap();
        let busy = sim.statistics().transitions[0].busy;
        assert!((busy - 0.4).abs() < 0.01, "{busy}");
    }

    #[test]
    fn zero_delays_end_in_the_next_round_of_the_same_moment() {
        let registry = ArcKindRegistry::with_builtins();
        let (mut net, t0, t1) = cycle();
        constant(&mut net, t0, 0.0);
        let mut sim = Simulation::new(&net, &registry, 1).unwrap();
        sim.set_trace(true);
        for _ in 0..3 {
            assert!(sim.step(&registry).unwrap());
        }
        assert!(close(sim.time(), 0.0));
        let events: Vec<_> = sim
            .take_events()
            .iter()
            .map(|e| (e.transition, e.kind))
            .collect();
        assert_eq!(
            events,
            [
                (t0, EventKind::Start),
                (t0, EventKind::End),
                (t1, EventKind::Start)
            ]
        );
    }

    #[test]
    fn a_run_in_pieces_is_the_same_as_in_one_go() {
        let registry = ArcKindRegistry::with_builtins();
        let (mut net, t0, _) = cycle();
        net.transitions[t0.0 as usize].delay = Delay::Exponential { mean: 2.0 };
        let mut whole = Simulation::new(&net, &registry, 9).unwrap();
        whole.run_until(500.0, &registry).unwrap();
        let mut pieces = Simulation::new(&net, &registry, 9).unwrap();
        let mut calls = 0;
        while !pieces.run_until_bounded(500.0, &registry, 7).unwrap() {
            calls += 1;
        }
        assert!(calls > 10);
        assert_eq!(pieces.statistics(), whole.statistics());
        assert!(close(pieces.time(), 500.0));
    }

    /// Nine tokens wait for a transition of delay 1 that moves them to a sink.
    fn queue(channels: Option<u32>) -> (Net, TransitionId) {
        let mut net = Net::new("queue");
        let waiting = net.add_place("waiting", 9);
        let done = net.add_place("done", 0);
        let t = net.add_transition("T", 0);
        net.add_input(waiting, t, 1, "standard");
        net.add_output(t, done, 1);
        constant(&mut net, t, 1.0);
        net.transitions[t.0 as usize].channels = channels;
        (net, t)
    }

    #[test]
    fn without_a_limit_a_transition_fires_as_often_as_the_tokens_allow() {
        let registry = ArcKindRegistry::with_builtins();
        let (net, t) = queue(None);
        let mut sim = Simulation::new(&net, &registry, 1).unwrap();
        sim.run_until(0.5, &registry).unwrap();
        assert_eq!(sim.firing_count(t), 9);
        assert_eq!(sim.held_tokens(t), 9);
        sim.run_until(1.0, &registry).unwrap();
        assert_eq!(sim.marking().as_slice(), [0, 9]);
        // Nine firings at once for one time unit: 9 on average over it.
        assert!(close(sim.statistics().transitions[0].busy, 9.0));
    }

    #[test]
    fn channels_limit_the_firings_in_progress() {
        let registry = ArcKindRegistry::with_builtins();
        let (net, t) = queue(Some(2));
        let mut sim = Simulation::new(&net, &registry, 1).unwrap();
        sim.run_until(0.5, &registry).unwrap();
        assert_eq!(sim.firing_count(t), 2);
        // Two at a time: 2, 4, 6, 8 done at times 1 to 4, the ninth at 5.
        sim.run_until(4.5, &registry).unwrap();
        assert_eq!(sim.marking().as_slice(), [0, 8]);
        sim.run_until(5.0, &registry).unwrap();
        assert_eq!(sim.marking().as_slice(), [0, 9]);
    }

    #[test]
    fn a_transition_that_takes_nothing_fires_once_at_a_time() {
        let registry = ArcKindRegistry::with_builtins();
        let mut net = Net::new("source");
        let out = net.add_place("out", 0);
        let t = net.add_transition("source", 0);
        net.add_output(t, out, 1);
        constant(&mut net, t, 1.0);
        let mut sim = Simulation::new(&net, &registry, 1).unwrap();
        sim.run_until(10.0, &registry).unwrap();
        assert_eq!(sim.firing_count(t), 1);
        assert_eq!(sim.marking().as_slice(), [10]);
    }

    #[test]
    fn zero_channels_are_refused() {
        let registry = ArcKindRegistry::with_builtins();
        let (net, _) = queue(Some(0));
        assert!(matches!(
            Simulation::new(&net, &registry, 1),
            Err(SimError::Net(Error::NoChannels(_)))
        ));
    }

    #[test]
    fn a_dead_net_stops() {
        let registry = ArcKindRegistry::with_builtins();
        let mut net = Net::new("dead");
        let p = net.add_place("P", 1);
        let t = net.add_transition("T", 0);
        net.add_input(p, t, 1, "standard");
        let mut sim = Simulation::new(&net, &registry, 1).unwrap();
        assert!(sim.step(&registry).unwrap());
        assert!(sim.step(&registry).unwrap());
        assert!(!sim.step(&registry).unwrap());
        sim.run_until(10.0, &registry).unwrap();
        assert!(close(sim.time(), 10.0));
    }

    #[test]
    fn a_cycle_of_zero_delays_is_reported() {
        let registry = ArcKindRegistry::with_builtins();
        let (mut net, t0, t1) = cycle();
        constant(&mut net, t0, 0.0);
        constant(&mut net, t1, 0.0);
        let mut sim = Simulation::new(&net, &registry, 1).unwrap();
        // The one token is in one of the two transitions when the run gives up.
        match sim.run_until(10.0, &registry) {
            Err(SimError::ZeroDelayLoop { time, transitions }) => {
                assert!(close(time, 0.0));
                assert_eq!(transitions.len(), 1);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn an_invalid_delay_is_refused() {
        let registry = ArcKindRegistry::with_builtins();
        let (mut net, t0, _) = cycle();
        constant(&mut net, t0, -1.0);
        assert!(matches!(
            Simulation::new(&net, &registry, 1),
            Err(SimError::Net(Error::InvalidDelay(_)))
        ));
    }

    #[test]
    fn the_object_with_higher_priority_wins_a_shared_token() {
        let registry = ArcKindRegistry::with_builtins();
        let mut net = Net::new("objects");
        let low = net.add_object("Low", 0);
        let high = net.add_object("High", 5);
        let shared = net.add_place("Shared", 1);
        let reference = net.add_place("", 0);
        net.places[shared.0 as usize].object = Some(low);
        net.places[reference.0 as usize].object = Some(high);
        net.places[reference.0 as usize].reference = Some(shared);
        let a = net.add_place("A", 0);
        let b = net.add_place("B", 0);
        // The transition of Low has the higher priority of its own; the object priority wins.
        let take_low = net.add_transition("Take", 10);
        net.transitions[take_low.0 as usize].object = Some(low);
        let take_high = net.add_transition("Take", 0);
        net.transitions[take_high.0 as usize].object = Some(high);
        net.add_input(shared, take_low, 1, "standard");
        net.add_output(take_low, a, 1);
        net.add_input(reference, take_high, 1, "standard");
        net.add_output(take_high, b, 1);
        for seed in 1..20 {
            let mut sim = Simulation::new(&net, &registry, seed).unwrap();
            sim.run_until(1.0, &registry).unwrap();
            assert_eq!(
                (sim.marking().get(a), sim.marking().get(b)),
                (Some(0), Some(1))
            );
        }
    }
}
