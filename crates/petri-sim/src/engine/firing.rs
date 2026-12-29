//! Which transitions start, and what a firing does.

use super::{Event, EventKind, Firing, MAX_STARTS_AT_ONE_MOMENT, SimError, Simulation};
use crate::id;
use petri_core::{Arc, ArcKindRegistry, Net, PlaceId, TransitionId};

impl Simulation {
    /// The arcs `indices` of the net.
    pub(super) fn arcs<'a>(net: &'a Net, indices: &'a [usize]) -> impl Iterator<Item = &'a Arc> {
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
        let (all, i) = (self.colours.places(), place.0 as usize);
        PlaceId(id(i / all * self.places.len() + self.places.of(i % all)))
    }

    /// Starts a firing of `t`: takes its tokens, then interrupts the firings whose hold arcs no
    /// longer allow them.
    pub(super) fn start(
        &mut self,
        t: TransitionId,
        registry: &ArcKindRegistry,
    ) -> Result<(), SimError> {
        self.starts_now += 1;
        if self.starts_now > MAX_STARTS_AT_ONE_MOMENT {
            return Err(if self.due == 0 {
                SimError::TooManyFirings {
                    time: self.time,
                    transition: self.net.qualified_transition_name(t),
                }
            } else {
                self.zero_delay_loop()
            });
        }
        let i = t.0 as usize;
        let inputs = Self::arcs(&self.net, &self.locals[i].inputs);
        let petri_core::Taken { tokens: taken, all } =
            self.net.take(inputs, &mut self.tokens, registry)?;
        for &(place, tokens) in &taken {
            self.marking.take(self.original(place), tokens)?;
            self.changed(place);
        }
        let single = self.take_single(&taken);
        self.just_ended = false;
        let rng = &mut self.rng;
        let delay = self.net.transition(t)?.delay.sample(&mut || rng.unit());
        let end = self.time + delay + self.delay_by_number(t, &single);
        if end <= self.time {
            self.due += 1;
        }
        self.firings[i].push(Firing {
            end,
            taken,
            all,
            single,
        });
        self.record(t, EventKind::Start);
        self.interrupt_holders(registry)
    }

    /// Ends firing number `j` of `t`: puts its output tokens.
    pub(super) fn end(&mut self, t: TransitionId, j: usize) -> Result<(), SimError> {
        let firings = &mut self.firings[t.0 as usize];
        if j < firings.len() {
            // The order of the firings does not matter, and a transition may have many.
            let firing = firings.swap_remove(j);
            if firing.end <= self.time {
                self.due -= 1;
            }
            let made = self.made_by(&firing);
            for k in 0..self.locals[t.0 as usize].outputs.len() {
                let arc = &self.net.arcs[self.locals[t.0 as usize].outputs[k]];
                let (place, count) = (arc.place, arc.puts(firing.all));
                self.put(place, count)?;
                if self.knows_tokens() {
                    let arc = self.locals[t.0 as usize].outputs[k];
                    for row in self.put_by(&firing, arc, count, &made) {
                        self.arrive(place.0 as usize, row.count, row.token);
                    }
                }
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
    pub(super) fn zero_delay_loop(&self) -> SimError {
        let mut copies: Vec<usize> = (self.firings.iter().enumerate())
            .filter(|(_, f)| f.iter().any(|f| f.end <= self.time))
            .map(|(i, _)| i)
            .collect();
        copies.sort_by_key(|&i| self.of(i));
        copies.dedup_by_key(|i| self.of(*i));
        let transitions = (copies.into_iter())
            .map(|i| self.net.qualified_transition_name(TransitionId(id(i))))
            .collect();
        SimError::ZeroDelayLoop {
            time: self.time,
            transitions,
        }
    }

    /// The transition of the net given that transition `i` is a copy of, for some colour.
    fn of(&self, i: usize) -> usize {
        self.transitions.of(self.colours.base(i))
    }

    /// The idle enabled transitions that are most preferred now.
    pub(super) fn candidates(
        &mut self,
        registry: &ArcKindRegistry,
    ) -> Result<Vec<TransitionId>, SimError> {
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
        let limit = self.net.transitions[i]
            .channels
            .map_or(usize::MAX, |c| c as usize);
        // The channels are for tokens of all colours.
        let variants = self.colours.variants(self.colours.base(i));
        let busy: usize = variants.iter().map(|&v| self.firings[v].len()).sum();
        busy < limit && (self.firings[i].first()).is_none_or(|f| !f.taken.is_empty())
    }

    /// The idle enabled transition to start now: the most preferred, at random among equals by
    /// their probabilities.
    pub(super) fn choose(
        &mut self,
        registry: &ArcKindRegistry,
    ) -> Result<Option<TransitionId>, SimError> {
        let mut best = self.candidates(registry)?;
        if self.colours.is_coloured() {
            self.choose_colours(&mut best);
        }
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

    /// Leaves one of the colours each transition may fire with, at random: every token that it
    /// could take is as likely.
    fn choose_colours(&mut self, best: &mut Vec<TransitionId>) {
        let colours = &self.colours;
        let base = |t: &TransitionId| colours.base(t.0 as usize);
        best.sort_by_key(base);
        let all = std::mem::take(best);
        for same in all.chunk_by(|a, b| base(a) == base(b)) {
            if let [one] = same {
                best.push(*one);
                continue;
            }
            let shares: Vec<u64> = (same.iter())
                .map(|t| colours.share(t.0 as usize, &self.tokens))
                .collect();
            #[allow(clippy::cast_precision_loss)]
            let mut at = self.rng.unit() * shares.iter().sum::<u64>() as f64;
            let mut chosen = same[same.len() - 1];
            for (&t, &share) in same.iter().zip(&shares) {
                #[allow(clippy::cast_precision_loss)]
                let share = share as f64;
                if at < share {
                    chosen = t;
                    break;
                }
                at -= share;
            }
            best.push(chosen);
        }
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
                self.give_back_single(firing.single);
                if self.counting() {
                    self.interrupts[i] += 1;
                }
                self.record(t, EventKind::Interrupt);
            }
            self.update_max();
        }
        Ok(())
    }

    fn record(&mut self, transition: TransitionId, kind: EventKind) {
        if self.trace {
            let i = transition.0 as usize;
            self.events.push(Event {
                time: self.time,
                transition: TransitionId(id(self.of(i))),
                copy: self.transitions.number(self.colours.base(i)),
                kind_of_tokens: self.colours.kind(i),
                kind,
            });
        }
    }
}
