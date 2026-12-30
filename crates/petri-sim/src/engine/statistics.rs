//! What is measured in a run.

use super::Simulation;
use crate::id;

/// The least and the most of a value among the copies of a node.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Range {
    pub least: f64,
    pub most: f64,
}

impl Range {
    pub(super) fn of(values: impl Iterator<Item = f64>) -> Self {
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
    /// The share of the time with no tokens in it (in none of its copies).
    pub empty: f64,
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
    /// The same by the kind of tokens: the plain ones, then each colour of the net. Empty in a net
    /// without coloured tokens.
    pub kinds: Vec<KindStats>,
}

/// Statistics of the tokens of one kind.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct KindStats {
    pub places: Vec<PlaceStats>,
    /// Of the transitions that take tokens of any colour; `None` for the others.
    pub transitions: Vec<Option<TransitionStats>>,
}

impl Simulation {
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
        let ended = |i: usize| -> u64 {
            let variants = self.colours.variants(i).iter();
            variants.map(|&v| self.ends[v]).sum()
        };
        #[allow(clippy::cast_precision_loss)]
        let ends = |i: usize| ended(i) as f64;
        let busy = |i: usize| {
            let variants = self.colours.variants(i).iter();
            share(variants.map(|&v| self.busy[v]).sum())
        };
        let kind = |k: usize| KindStats {
            places: (0..self.places.len())
                .map(|i| PlaceStats {
                    mean: (self.places.copies(i))
                        .map(|copy| mean(self.colours.place(copy, k)))
                        .sum(),
                    max: self.total_max[self.places.len() * (k + 1) + i],
                    empty: share(self.empty[self.places.len() * (k + 1) + i]),
                    copies: None,
                })
                .collect(),
            transitions: (0..self.transitions.len())
                .map(|i| {
                    let of: Vec<usize> = (self.written(i))
                        .filter(|&v| self.colours.kind(v) == Some(k))
                        .collect();
                    (!of.is_empty()).then(|| TransitionStats {
                        busy: share(of.iter().map(|&v| self.busy[v]).sum()),
                        ends: of.iter().map(|&v| self.ends[v]).sum(),
                        interrupts: of.iter().map(|&v| self.interrupts[v]).sum(),
                        copies: None,
                    })
                })
                .collect(),
        };
        Statistics {
            period,
            kinds: (0..self.colours.kinds()).map(kind).collect(),
            places: (0..self.places.len())
                .map(|i| {
                    let copies = self.places.copies(i);
                    PlaceStats {
                        mean: copies.clone().map(mean).sum(),
                        max: self.total_max[i],
                        empty: share(self.empty[i]),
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
                        ends: copies.clone().map(ended).sum(),
                        interrupts: (self.written(i)).map(|v| self.interrupts[v]).sum(),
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

    /// Moves the clock to `until`, adding the time after the warm-up to the statistics.
    pub(super) fn advance_to(&mut self, until: f64) {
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
            for (empty, &tokens) in self.empty.iter_mut().zip(self.marking.as_slice()) {
                if tokens == 0 {
                    *empty += dt;
                }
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

    pub(super) fn counting(&self) -> bool {
        self.time >= self.warmup
    }

    pub(super) fn update_max(&mut self) {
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
}
