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
//!   interrupted and its tokens go back;
//! - of a counted object the run has as many copies (see [`crate::copies`]). A caller sees the
//!   net it gave: its markings, firings and statistics are of all the copies of a node together.

mod events;

use crate::copies::{Expanded, Origins, expand};
use crate::id;
use crate::rng::Rng;
use petri_core::{
    ArcKind, ArcKindRegistry, Direction, Group, Marking, Net, PlaceId, Quantity, TransitionId,
    Unfolded,
};

pub use events::{Event, EventKind, SimError, Sought};
mod firing;
mod reading;
mod statistics;
#[cfg(test)]
mod tests;
mod tokens;
pub use statistics::{
    KindStats, PlaceCopies, PlaceStats, Range, Statistics, TransitionCopies, TransitionStats,
};

/// Rounds of ending and starting firings at one moment before the run gives up: a cycle of zero
/// delays never lets time move on.
const MAX_ROUNDS_AT_ONE_MOMENT: u32 = 100_000;

/// Firings started at one moment before the run gives up: zero delays that make more tokens than
/// they take never let time move on either, though some transition can always start.
const MAX_STARTS_AT_ONE_MOMENT: u64 = 1_000_000;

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
    /// How many were taken by the arcs that take all tokens of a place.
    all: u64,
    /// The tokens themselves, where something is known of each.
    single: Vec<(PlaceId, Vec<tokens::Row>)>,
}

/// The arcs of a transition by index, and what is known of it in the current marking.
#[derive(Debug, Clone, Default)]
struct Local {
    inputs: Vec<usize>,
    outputs: Vec<usize>,
    /// Whether a hold arc is among its inputs.
    holds: bool,
    /// Its preference (the priority of its object, dynamic, static), if its arcs allow it.
    enabled: Option<(i64, i64, i64)>,
    /// Whether the marking of one of its input places changed since.
    stale: bool,
}

/// A run of a net in model time. Owns a copy of the net, so the original may change meanwhile.
///
/// Its own state is of the net with all copies written out; what it shows is of the net it was
/// given.
#[derive(Debug, Clone)]
pub struct Simulation {
    /// With the copies written out, and then the colours of tokens.
    net: Net,
    /// How the colours are written out (its own net is taken out of it).
    colours: Unfolded,
    places: Origins,
    transitions: Origins,
    locals: Vec<Local>,
    /// For each place, the transitions with an input arc from it.
    readers: Vec<Vec<usize>>,
    /// The transitions whose `enabled` is out of date.
    stale: Vec<usize>,
    /// The tokens in each copy of each place.
    tokens: Marking,
    /// The marking of the given net: the copies of a place together.
    marking: Marking,
    /// The tokens one by one, where something is known of each.
    single: tokens::Tokens,
    total_max: Vec<u64>,
    /// How long each place of `marking` was empty.
    empty: Vec<f64>,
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
    /// The steps done, and the time of the last one.
    steps: u64,
    stepped_at: f64,
}

impl Simulation {
    /// A run of `net` from its initial marking at time 0, with random choices from `seed`.
    ///
    /// # Errors
    /// The net is not valid.
    pub fn new(net: &Net, registry: &ArcKindRegistry, seed: u64) -> Result<Self, SimError> {
        net.validate(registry)?;
        let single = tokens::Tokens::new(net);
        let Expanded {
            net,
            places,
            transitions,
            ..
        } = expand(net).ok_or(SimError::TooManyCopies)?;
        let mut colours = Unfolded::new(&net, registry);
        let net = std::mem::take(&mut colours.net);
        let marking = net.initial_marking();
        // Of all kinds of tokens together, then of each.
        let total: Vec<u64> = (0..=colours.kinds())
            .flat_map(|k| (0..places.len()).map(move |i| (k, i)))
            .map(|(k, i)| {
                let copies = places.copies(i);
                let from = k * colours.places();
                marking.as_slice()[from + copies.start..from + copies.end]
                    .iter()
                    .sum()
            })
            .collect();
        let (p, t) = (net.places.len(), net.transitions.len());
        let mut locals = vec![Local::default(); t];
        let mut readers = vec![Vec::new(); p];
        for (i, arc) in net.arcs.iter().enumerate() {
            let transition = arc.transition.0 as usize;
            let local = &mut locals[transition];
            if arc.direction == Direction::Output {
                local.outputs.push(i);
                continue;
            }
            local.inputs.push(i);
            local.holds |= registry.get(&arc.kind).is_some_and(ArcKind::holds);
            let readers: &mut Vec<usize> = &mut readers[arc.place.0 as usize];
            if !readers.contains(&transition) {
                readers.push(transition);
            }
        }
        for local in &mut locals {
            local.stale = true;
        }
        let mut run = Self {
            single,
            max: marking.as_slice().to_vec(),
            total_max: total.clone(),
            empty: vec![0.0; total.len()],
            marking: Marking::new(total),
            tokens: marking,
            places,
            transitions,
            locals,
            readers,
            stale: (0..t).collect(),
            net,
            colours,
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
            steps: 0,
            stepped_at: 0.0,
        };
        run.queue_tokens();
        Ok(run)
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

    fn stepped(&mut self) {
        self.steps += 1;
        self.stepped_at = self.time;
    }

    /// How many steps (see [`Simulation::step`]) were done, from the start of the run.
    #[must_use]
    pub fn steps(&self) -> u64 {
        self.steps
    }

    /// Whether the clock has gone on since the last step, as at the end of a run.
    #[must_use]
    pub fn waited(&self) -> bool {
        self.time > self.stepped_at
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
            self.ended_all();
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

    /// Runs until `condition` comes true, step by step (see [`Simulation::step`]), so that a
    /// state that lasts no time is seen too, but not past time `end`. A comparison with the time
    /// is met at that very moment, not at the next event.
    ///
    /// The condition comes true when it was false before: `was_false` keeps that between calls.
    /// Give false at first to go to the next time it comes true, true to stop at once if it is.
    ///
    /// # Errors
    /// See [`SimError`].
    pub fn run_until_true(
        &mut self,
        condition: &Group,
        was_false: &mut bool,
        end: f64,
        registry: &ArcKindRegistry,
        max_steps: u64,
    ) -> Result<Sought, SimError> {
        // The moments at which a comparison with the time may change, and just after them.
        let mut moments = Vec::new();
        condition.each(&mut |test| {
            if test.left.what == Quantity::Time && test.than.is_none() {
                moments.extend([test.value, test.value.next_up()]);
            }
        });
        moments.retain(|&m| m <= end);
        moments.sort_by(f64::total_cmp);
        let mut came_true = |run: &Self| {
            let now = run.meets(condition);
            let came = now && *was_false;
            *was_false |= !now;
            came
        };
        if came_true(self) {
            return Ok(Sought::Found);
        }
        for _ in 0..max_steps {
            self.ended_all();
            if self.phase == Phase::Starting && self.candidates(registry)?.is_empty() {
                // Nothing more happens before `next`.
                let next = self.next_time().unwrap_or(f64::INFINITY);
                for &moment in &moments {
                    if moment > self.time && moment < next {
                        self.advance_to(moment);
                        if came_true(self) {
                            return Ok(Sought::Found);
                        }
                    }
                }
                if next > end {
                    self.advance_to(end);
                    return Ok(Sought::End);
                }
            }
            self.step(registry)?;
            if came_true(self) {
                return Ok(Sought::Found);
            }
        }
        Ok(Sought::More)
    }

    /// Goes on to starting firings if all those due now have ended: a step would do so only while
    /// moving the clock on, past the end of a run that is asked for.
    fn ended_all(&mut self) {
        if self.phase == Phase::Ending && self.due == 0 {
            self.phase = Phase::Starting;
        }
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
                        self.stepped();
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
                        self.stepped();
                        return Ok(true);
                    }
                    self.phase = Phase::Starting;
                }
            }
        }
    }
}
