//! What a run says of its state: markings, firings in progress and conditions.

use super::{Firing, Simulation};
use petri_core::{Group, Marking, Measure, ObjectId, OfColour, Quantity, TransitionId};

impl Simulation {
    /// The tokens in each place, in its copies together. In a net with coloured tokens those of
    /// each kind come after them (see [`Marking::of_kind`]).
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
            (0..=self.colours.kinds())
                .flat_map(|k| (0..self.places.len()).map(move |i| (k, i)))
                .map(|(k, i)| {
                    let from = k * self.colours.places();
                    (self.places.within(i, chosen)).map_or(0, |copy| tokens[from + copy])
                })
                .collect(),
        )
    }

    /// How many firings of `t` are in progress in one copy of its object (see
    /// [`Simulation::marking_in`]).
    #[must_use]
    pub fn firing_count_in(&self, t: TransitionId, chosen: &dyn Fn(ObjectId) -> u32) -> usize {
        (self.transitions.within(t.0 as usize, chosen)).map_or(0, |copy| {
            let variants = self.colours.variants(copy).iter();
            variants.map(|&v| self.firings[v].len()).sum()
        })
    }

    /// The same for each kind of tokens it takes, if it takes tokens of any colour (0: plain, then
    /// the colours of the net).
    #[must_use]
    pub fn firing_kinds_in(
        &self,
        t: TransitionId,
        chosen: &dyn Fn(ObjectId) -> u32,
    ) -> Vec<(Option<usize>, usize)> {
        let Some(copy) = self.transitions.within(t.0 as usize, chosen) else {
            return Vec::new();
        };
        (self.colours.variants(copy).iter())
            .map(|&v| (self.colours.kind(v), self.firings[v].len()))
            .collect()
    }

    /// The firings in progress of all copies of `t`.
    fn firings_of(&self, t: TransitionId) -> impl Iterator<Item = &Firing> {
        self.written(t.0 as usize).flat_map(|i| &self.firings[i])
    }

    /// What transition `t` of the net given is written out as: its copies, for each colour.
    pub(super) fn written(&self, t: usize) -> impl Iterator<Item = usize> {
        (self.transitions.copies(t)).flat_map(|copy| self.colours.variants(copy).iter().copied())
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
            .flat_map(|f| &f.taken)
            // Not again as those of their colour.
            .filter(|(p, _)| (p.0 as usize) < self.colours.places())
            .map(|&(_, n)| n)
            .sum()
    }

    /// What `measure` is now; as in the statistics, firings are counted from the warm-up on.
    #[must_use]
    pub fn quantity(&self, measure: &Measure) -> f64 {
        let kind = match &measure.colour {
            OfColour::All => None,
            OfColour::Plain => Some(0),
            // Of a colour there is not there are none.
            OfColour::Colour(name) => Some(self.net.colour(name).map_or(usize::MAX, |k| k + 1)),
        };
        // Without coloured tokens all are plain.
        let kind = kind.filter(|&k| k > 0 || self.colours.is_coloured());
        #[allow(clippy::cast_precision_loss)]
        match measure.what {
            Quantity::Unset => 0.0,
            Quantity::Time => self.time,
            Quantity::Tokens(p) => {
                let all = self.marking.get(p);
                let tokens = match kind {
                    None => all,
                    Some(_) if !self.colours.is_coloured() => None,
                    Some(usize::MAX) => None,
                    Some(k) => self.marking.of_kind(p, k, self.places.len()),
                };
                tokens.unwrap_or(0) as f64
            }
            Quantity::Ended(t) | Quantity::Firing(t) => {
                let written = self.written(t.0 as usize);
                let of_kind = written.filter(|&i| kind.is_none() || self.colours.kind(i) == kind);
                if matches!(measure.what, Quantity::Ended(_)) {
                    of_kind.map(|i| self.ends[i]).sum::<u64>() as f64
                } else {
                    of_kind.map(|i| self.firings[i].len()).sum::<usize>() as f64
                }
            }
        }
    }

    /// Whether `condition` is true now.
    #[must_use]
    pub fn meets(&self, condition: &Group) -> bool {
        condition.holds(&|measure| self.quantity(measure))
    }
}
