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

use petri_core::{
    Arc, ArcKind, ArcKindRegistry, Direction, Error, Group, Marking, Net, ObjectId, PlaceId,
    Quantity, TransitionId,
};

use crate::copies::{Expanded, MOST_NODES, Origins, expand};
use crate::id;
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
    /// With all copies of the counted objects the net would have too many nodes.
    TooManyCopies,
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
            Self::TooManyCopies => write!(
                f,
                "with all the copies of its objects the net would have more than {MOST_NODES} \
                 places and transitions"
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

/// How far a search for a condition got (see [`Simulation::run_until_true`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sought {
    /// The condition has just come true.
    Found,
    /// It did not until the end time.
    End,
    /// The steps ran out: call again.
    More,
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
    /// Which copy of the transition it was, from 1, if there are several.
    pub copy: Option<u32>,
    pub kind: EventKind,
}

/// The least and the most of a value among the copies of a node.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Range {
    pub least: f64,
    pub most: f64,
}

impl Range {
    fn of(values: impl Iterator<Item = f64>) -> Self {
        let (least, most) = values.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| {
            (a.min(x), b.max(x))
        });
        Self { least, most }
    }
}

/// How the copies of a place differ; their mean is that of all together by their number.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlaceCopies {
    pub count: u32,
    /// The mean numbers of tokens of the copies.
    pub mean: Range,
    /// Largest number of tokens in one copy.
    pub max: u64,
}

/// How the copies of a transition differ; their mean is that of all together by their number.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TransitionCopies {
    pub count: u32,
    pub busy: Range,
    pub ends: Range,
}

/// Statistics of a place over the measured time. Of its copies together, if there are several.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlaceStats {
    /// Time-weighted mean number of tokens.
    pub mean: f64,
    /// Largest number of tokens.
    pub max: u64,
    /// The copies one by one, if there are several.
    pub copies: Option<PlaceCopies>,
}

/// Statistics of a transition over the measured time. Of its copies together, if there are
/// several.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TransitionStats {
    /// Mean number of firings in progress; for one channel, the share of the time it was firing.
    pub busy: f64,
    /// Firings that ended.
    pub ends: u64,
    /// Firings that were interrupted.
    pub interrupts: u64,
    /// The copies one by one, if there are several.
    pub copies: Option<TransitionCopies>,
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
    /// With the copies written out.
    net: Net,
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
    total_max: Vec<u64>,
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
        let Expanded {
            net,
            places,
            transitions,
        } = expand(net).ok_or(SimError::TooManyCopies)?;
        let marking = net.initial_marking();
        let total: Vec<u64> = (0..places.len())
            .map(|i| marking.as_slice()[places.copies(i)].iter().sum())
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
        Ok(Self {
            max: marking.as_slice().to_vec(),
            total_max: total.clone(),
            marking: Marking::new(total),
            tokens: marking,
            places,
            transitions,
            locals,
            readers,
            stale: (0..t).collect(),
            net,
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

    /// The tokens in each place, in its copies together.
    #[must_use]
    pub fn marking(&self) -> &Marking {
        &self.marking
    }

    /// The marking as one copy of each object sees it: `chosen` gives which copy of an object,
    /// from 0. A place that is one for all the copies has all its tokens.
    #[must_use]
    pub fn marking_in(&self, chosen: &dyn Fn(ObjectId) -> u32) -> Marking {
        let tokens = self.tokens.as_slice();
        Marking::new(
            (0..self.places.len())
                .map(|i| self.places.within(i, chosen).map_or(0, |copy| tokens[copy]))
                .collect(),
        )
    }

    /// How many firings of `t` are in progress in one copy of its object (see
    /// [`Simulation::marking_in`]).
    #[must_use]
    pub fn firing_count_in(&self, t: TransitionId, chosen: &dyn Fn(ObjectId) -> u32) -> usize {
        (self.transitions.within(t.0 as usize, chosen)).map_or(0, |copy| self.firings[copy].len())
    }

    /// The firings in progress of all copies of `t`.
    fn firings_of(&self, t: TransitionId) -> impl Iterator<Item = &Firing> {
        self.firings[self.transitions.copies(t.0 as usize)]
            .iter()
            .flatten()
    }

    /// When the first of the firings of `t` in progress ends, if `t` is firing.
    #[must_use]
    pub fn firing_until(&self, t: TransitionId) -> Option<f64> {
        self.firings_of(t).map(|f| f.end).min_by(f64::total_cmp)
    }

    /// How many firings of `t` are in progress.
    #[must_use]
    pub fn firing_count(&self, t: TransitionId) -> usize {
        self.firings_of(t).count()
    }

    /// Tokens the firings of `t` in progress have taken (they come back if interrupted).
    #[must_use]
    pub fn held_tokens(&self, t: TransitionId) -> u64 {
        self.firings_of(t)
            .flat_map(|f| f.taken.iter().map(|&(_, n)| n))
            .sum()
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

    /// What `quantity` is now; as in the statistics, firings are counted from the warm-up on.
    #[must_use]
    pub fn quantity(&self, quantity: Quantity) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        match quantity {
            Quantity::Unset => 0.0,
            Quantity::Time => self.time,
            Quantity::Tokens(p) => self.marking.get(p).unwrap_or(0) as f64,
            Quantity::Ended(t) => {
                let copies = self.transitions.copies(t.0 as usize);
                self.ends[copies].iter().sum::<u64>() as f64
            }
        }
    }

    /// Whether `condition` is true now.
    #[must_use]
    pub fn meets(&self, condition: &Group) -> bool {
        condition.holds(&|quantity| self.quantity(quantity))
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
            if test.what == Quantity::Time {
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
        let current = self.tokens.as_slice();
        // Of each copy.
        #[allow(clippy::cast_precision_loss)]
        let mean = |i: usize| {
            if period > 0.0 {
                self.area[i] / period
            } else {
                current[i] as f64
            }
        };
        #[allow(clippy::cast_precision_loss)]
        let ends = |i: usize| self.ends[i] as f64;
        let busy = |i: usize| share(self.busy[i]);
        Statistics {
            period,
            places: (0..self.places.len())
                .map(|i| {
                    let copies = self.places.copies(i);
                    PlaceStats {
                        mean: copies.clone().map(mean).sum(),
                        max: self.total_max[i],
                        copies: (copies.len() > 1).then(|| PlaceCopies {
                            count: id(copies.len()),
                            mean: Range::of(copies.clone().map(mean)),
                            max: self.max[copies].iter().copied().max().unwrap_or(0),
                        }),
                    }
                })
                .collect(),
            transitions: (0..self.transitions.len())
                .map(|i| {
                    let copies = self.transitions.copies(i);
                    TransitionStats {
                        busy: copies.clone().map(busy).sum(),
                        ends: self.ends[copies.clone()].iter().sum(),
                        interrupts: self.interrupts[copies.clone()].iter().sum(),
                        copies: (copies.len() > 1).then(|| TransitionCopies {
                            count: id(copies.len()),
                            busy: Range::of(copies.clone().map(busy)),
                            ends: Range::of(copies.map(ends)),
                        }),
                    }
                })
                .collect(),
        }
    }

    /// The arcs `indices` of the net.
    fn arcs<'a>(net: &'a Net, indices: &'a [usize]) -> impl Iterator<Item = &'a Arc> {
        indices.iter().map(|&i| &net.arcs[i])
    }

    /// Notes that the tokens of `place` changed.
    fn changed(&mut self, place: PlaceId) {
        for &t in &self.readers[place.0 as usize] {
            if !self.locals[t].stale {
                self.locals[t].stale = true;
                self.stale.push(t);
            }
        }
    }

    /// Puts `tokens` into `place`, in the marking of all together too.
    fn put(&mut self, place: PlaceId, tokens: u64) -> Result<(), SimError> {
        self.tokens.give(place, tokens)?;
        self.marking.give(self.original(place), tokens)?;
        self.changed(place);
        Ok(())
    }

    /// The place of the given net `place` is a copy of.
    fn original(&self, place: PlaceId) -> PlaceId {
        PlaceId(id(self.places.of(place.0 as usize)))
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
            self.max = self.tokens.as_slice().to_vec();
            self.total_max = self.marking.as_slice().to_vec();
        }
        let from = self.time.max(self.warmup);
        if until > from {
            let dt = until - from;
            for (area, &tokens) in self.area.iter_mut().zip(self.tokens.as_slice()) {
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
        let i = t.0 as usize;
        let inputs = Self::arcs(&self.net, &self.locals[i].inputs);
        let taken = self.net.take(inputs, &mut self.tokens, registry)?;
        for &(place, tokens) in &taken {
            self.marking.take(self.original(place), tokens)?;
            self.changed(place);
        }
        self.just_ended = false;
        let rng = &mut self.rng;
        let delay = self.net.transition(t)?.delay.sample(&mut || rng.unit());
        let end = self.time + delay;
        if end <= self.time {
            self.due += 1;
        }
        self.firings[i].push(Firing { end, taken });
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
            for k in 0..self.locals[t.0 as usize].outputs.len() {
                let arc = &self.net.arcs[self.locals[t.0 as usize].outputs[k]];
                self.put(arc.place, u64::try_from(arc.weight).unwrap_or(0))?;
            }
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
        let mut copies: Vec<usize> = (self.firings.iter().enumerate())
            .filter(|(_, f)| f.iter().any(|f| f.end <= self.time))
            .map(|(i, _)| i)
            .collect();
        copies.dedup_by_key(|i| self.transitions.of(*i));
        let transitions = (copies.into_iter())
            .map(|i| self.net.qualified_transition_name(TransitionId(id(i))))
            .collect();
        SimError::ZeroDelayLoop {
            time: self.time,
            transitions,
        }
    }

    /// The idle enabled transitions that are most preferred now.
    fn candidates(&mut self, registry: &ArcKindRegistry) -> Result<Vec<TransitionId>, SimError> {
        while let Some(i) = self.stale.pop() {
            let t = TransitionId(id(i));
            let inputs = || Self::arcs(&self.net, &self.locals[i].inputs);
            let enabled = if self.net.allow(inputs(), &self.tokens, registry)? {
                Some((
                    self.net.object_priority(t),
                    self.net.bonus(inputs(), &self.tokens, registry)?,
                    self.net.transitions[i].priority,
                ))
            } else {
                None
            };
            self.locals[i].enabled = enabled;
            self.locals[i].stale = false;
        }
        let mut best: Vec<TransitionId> = Vec::new();
        let mut best_key = (i64::MIN, i64::MIN, i64::MIN);
        for (i, local) in self.locals.iter().enumerate() {
            let Some(key) = local.enabled else {
                continue;
            };
            if !self.has_free_channel(i) {
                continue;
            }
            if best.is_empty() || key > best_key {
                best.clear();
                best_key = key;
            }
            if key == best_key {
                best.push(TransitionId(id(i)));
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
            if !self.locals[i].holds || self.firings[i].is_empty() {
                continue;
            }
            let t = TransitionId(id(i));
            let inputs = Self::arcs(&self.net, &self.locals[i].inputs);
            if !self.net.interrupt(inputs, &self.tokens, registry)? {
                continue;
            }
            // The held condition is the transition's, so every firing of it stops.
            for firing in std::mem::take(&mut self.firings[i]) {
                if firing.end <= self.time {
                    self.due -= 1;
                }
                for (place, tokens) in firing.taken {
                    self.put(place, tokens)?;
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
        for (max, &tokens) in self.max.iter_mut().zip(self.tokens.as_slice()) {
            *max = (*max).max(tokens);
        }
        for (max, &tokens) in self.total_max.iter_mut().zip(self.marking.as_slice()) {
            *max = (*max).max(tokens);
        }
    }

    fn record(&mut self, transition: TransitionId, kind: EventKind) {
        if self.trace {
            let i = transition.0 as usize;
            self.events.push(Event {
                time: self.time,
                transition: TransitionId(id(self.transitions.of(i))),
                copy: self.transitions.number(i),
                kind,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use petri_core::{Condition, Delay, Sign, Test};

    use super::*;

    fn all(tests: &[(Quantity, Sign, f64)]) -> Group {
        let test = |&(what, sign, value)| Condition::Test(Test { what, sign, value });
        Group {
            any: false,
            of: tests.iter().map(test).collect(),
        }
    }

    /// The token is in P0 for no time, at 0, 5, 10…, and in P1 for none, at 2, 7, 12….
    #[test]
    fn a_run_stops_where_a_condition_comes_true() {
        let registry = ArcKindRegistry::with_builtins();
        let (net, t0, t1) = cycle();
        let mut run = Simulation::new(&net, &registry, 1).unwrap();
        let mut seek = |condition: &Group, end: f64, at_once: bool| {
            let mut was_false = at_once;
            loop {
                match run.run_until_true(condition, &mut was_false, end, &registry, 1) {
                    Ok(Sought::More) => {}
                    other => return (other.unwrap(), run.time()),
                }
            }
        };
        let in_p1 = all(&[(Quantity::Tokens(PlaceId(1)), Sign::Equal, 1.0)]);
        let start = all(&[(Quantity::Tokens(PlaceId(0)), Sign::Equal, 1.0)]);
        assert_eq!(seek(&start, 100.0, true), (Sought::Found, 0.0));
        assert_eq!(seek(&in_p1, 100.0, false), (Sought::Found, 2.0));
        assert_eq!(seek(&in_p1, 100.0, false), (Sought::Found, 7.0), "the next");
        let ended = all(&[
            (Quantity::Ended(t0), Sign::AtLeast, 3.0),
            (Quantity::Ended(t1), Sign::AtLeast, 3.0),
        ]);
        assert_eq!(seek(&ended, 100.0, false), (Sought::Found, 15.0));
        // Between events (17 and 20), at the moment itself.
        let time = all(&[
            (Quantity::Time, Sign::AtLeast, 18.5),
            (Quantity::Ended(t0), Sign::Equal, 4.0),
        ]);
        assert_eq!(seek(&time, 100.0, false), (Sought::Found, 18.5));
        let after = all(&[(Quantity::Time, Sign::More, 19.0)]);
        assert_eq!(
            seek(&after, 100.0, false),
            (Sought::Found, 19.0_f64.next_up())
        );
        let never = all(&[(Quantity::Tokens(PlaceId(1)), Sign::AtLeast, 2.0)]);
        assert_eq!(seek(&never, 30.0, false), (Sought::End, 30.0));
        assert_eq!(run.quantity(Quantity::Ended(t1)), 6.0);
    }

    /// Looking for a condition changes nothing in what happens.
    #[test]
    fn a_run_wound_on_is_the_same_run() {
        let registry = ArcKindRegistry::with_builtins();
        let (mut net, t0, t1) = cycle();
        for t in [t0, t1] {
            net.transitions[t.0 as usize].delay = Delay::Exponential { mean: 1.0 };
        }
        let mut plain = Simulation::new(&net, &registry, 7).unwrap();
        plain.run_until(200.0, &registry).unwrap();
        let mut wound = Simulation::new(&net, &registry, 7).unwrap();
        let time = all(&[(Quantity::Time, Sign::Equal, 50.0)]);
        for _ in 0..2 {
            let mut was_false = false;
            wound
                .run_until_true(&time, &mut was_false, 200.0, &registry, u64::MAX)
                .unwrap();
        }
        let (a, b) = (plain.statistics(), wound.statistics());
        for (a, b) in a.transitions.iter().zip(&b.transitions) {
            assert_eq!(a.ends, b.ends);
            assert!(close(a.busy, b.busy));
        }
    }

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

    /// Cameras that each make a frame in an exponential time and put it into a queue of a server.
    fn cameras(count: u32) -> Net {
        let mut net = Net::new("cameras");
        let camera = net.add_object("Camera", 0);
        let server = net.add_object("Server", 0);
        net.objects[camera.0 as usize].count = count;
        let ready = net.add_place("Ready", 1);
        let shoot = net.add_transition("Shoot", 0);
        let queue = net.add_place("Queue", 0);
        let output = net.add_place("", 0);
        let free = net.add_place("Free", 1);
        let serve = net.add_transition("Serve", 0);
        net.places[output.0 as usize].reference = Some(queue);
        for place in [ready, output] {
            net.places[place.0 as usize].object = Some(camera);
        }
        for place in [queue, free] {
            net.places[place.0 as usize].object = Some(server);
        }
        net.transitions[shoot.0 as usize].object = Some(camera);
        net.transitions[serve.0 as usize].object = Some(server);
        net.add_input(ready, shoot, 1, "standard");
        net.add_output(shoot, ready, 1);
        net.add_output(shoot, output, 1);
        net.add_input(queue, serve, 1, "standard");
        net.add_input(free, serve, 1, "standard");
        net.add_output(serve, free, 1);
        net.transitions[shoot.0 as usize].delay = Delay::Exponential {
            mean: f64::from(count) / 20.0,
        };
        net.transitions[serve.0 as usize].delay = Delay::Exponential { mean: 0.04 };
        net
    }

    /// The same net with the copies of the first object drawn one by one.
    fn drawn(count: u32) -> Net {
        let mut net = cameras(1);
        net.transitions[0].delay = Delay::Exponential {
            mean: f64::from(count) / 20.0,
        };
        for _ in 1..count {
            let ready = net.add_place("Ready", 1);
            let shoot = net.add_transition("Shoot", 0);
            net.transitions[shoot.0 as usize].delay = Delay::Exponential {
                mean: f64::from(count) / 20.0,
            };
            net.add_input(ready, shoot, 1, "standard");
            net.add_output(shoot, ready, 1);
            net.add_output(shoot, PlaceId(1), 1);
        }
        net
    }

    #[test]
    fn a_counted_object_runs_as_that_many_drawn_ones() {
        let registry = ArcKindRegistry::with_builtins();
        let (time, runs) = (400.0, 20);
        // Mean queue, share of time serving and frames made, over the runs.
        let measure = |net: &Net| {
            let mut sums = [0.0; 3];
            for seed in 0..runs {
                let mut sim = Simulation::new(net, &registry, seed).unwrap();
                sim.run_until(time, &registry).unwrap();
                let stats = sim.statistics();
                let frames: u64 = (stats.transitions.iter().enumerate())
                    .filter(|(i, _)| *i != 1)
                    .map(|(_, t)| t.ends)
                    .sum();
                sums[0] += stats.places[1].mean;
                sums[1] += stats.transitions[1].busy;
                #[allow(clippy::cast_precision_loss)]
                {
                    sums[2] += frames as f64;
                }
            }
            #[allow(clippy::cast_precision_loss)]
            sums.map(|x| x / runs as f64)
        };
        let [queue, busy, frames] = measure(&cameras(20));
        let [queue2, busy2, frames2] = measure(&drawn(20));
        // 20 cameras, a frame in 1 each: 20 a time unit, 0.04 to serve one. An M/M/1 queue
        // with load 0.8 has 3.2 waiting on average.
        assert!(
            (busy - 0.8).abs() < 0.02 && (busy2 - 0.8).abs() < 0.02,
            "{busy} {busy2}"
        );
        assert!((frames / 8000.0 - 1.0).abs() < 0.02, "{frames} {frames2}");
        assert!(
            (queue - 3.2).abs() < 0.5 && (queue2 - 3.2).abs() < 0.5,
            "{queue} {queue2}"
        );
    }

    #[test]
    fn the_copies_are_told_together_and_one_by_one() {
        let registry = ArcKindRegistry::with_builtins();
        let mut sim = Simulation::new(&cameras(200), &registry, 1).unwrap();
        sim.set_trace(true);
        assert_eq!(sim.marking().as_slice(), [200, 0, 0, 1]);
        sim.step(&registry).unwrap();
        assert_eq!(sim.marking().as_slice(), [199, 0, 0, 1]);
        assert_eq!(sim.firing_count(TransitionId(0)), 1);
        // One camera at a time: one of them has started.
        let started = |k: u32| {
            let marking = sim.marking_in(&|_| k);
            let firing = sim.firing_count_in(TransitionId(0), &|_| k);
            assert_eq!(marking.as_slice()[0], if firing == 1 { 0 } else { 1 });
            firing
        };
        assert_eq!((0..200).map(started).sum::<usize>(), 1);
        sim.run_until(100.0, &registry).unwrap();
        assert_eq!(sim.firing_count(TransitionId(0)), 200);
        assert_eq!(sim.held_tokens(TransitionId(0)), 200);
        let mut numbers: Vec<Option<u32>> = (sim.take_events().iter())
            .filter(|e| e.transition == TransitionId(0))
            .map(|e| e.copy)
            .collect();
        numbers.sort_unstable();
        numbers.dedup();
        assert_eq!(numbers.first(), Some(&Some(1)));
        assert_eq!((numbers.len(), numbers.last()), (200, Some(&Some(200))));

        let stats = sim.statistics();
        assert_eq!(stats.transitions.len(), 2);
        let shoot = stats.transitions[0];
        let copies = shoot.copies.unwrap();
        assert_eq!(copies.count, 200);
        assert!(close(shoot.busy, 200.0) && close(copies.busy.least, 1.0));
        #[allow(clippy::cast_precision_loss)]
        let mean = shoot.ends as f64 / 200.0;
        assert!(copies.ends.least < mean && mean < copies.ends.most);
        assert_eq!(stats.places[0].copies.unwrap().max, 1);
        assert_eq!(stats.places[1].copies, None, "the queue is one for all");
        assert_eq!(stats.transitions[1].copies, None);
    }

    #[test]
    fn too_many_copies_are_refused() {
        let registry = ArcKindRegistry::with_builtins();
        assert_eq!(
            Simulation::new(&cameras(u32::MAX), &registry, 1).err(),
            Some(SimError::TooManyCopies)
        );
        assert!(matches!(
            Simulation::new(&cameras(0), &registry, 1).err(),
            Some(SimError::Net(Error::NoObjects(_)))
        ));
    }
}
