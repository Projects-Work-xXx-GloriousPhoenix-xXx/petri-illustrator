//! Single tokens, in the places where something is known of each: when it started on the way that
//! is measured (see [`petri_core::TokenTime`]).

use super::{Firing, Simulation};
use crate::collected::Collected;
use petri_core::{Net, PlaceId};
use std::collections::VecDeque;

/// What is known of a token.
#[derive(Debug, Clone, Default)]
pub(super) struct Token {
    /// When it started on each way measured; not a number if it is not on it. Empty if none is
    /// measured.
    starts: Vec<f64>,
}

impl Token {
    fn same(&self, other: &Self) -> bool {
        let bits = |t: &Self| t.starts.iter().map(|s| s.to_bits()).collect::<Vec<_>>();
        self.starts.len() == other.starts.len() && bits(self) == bits(other)
    }
}

/// The same tokens one after another.
#[derive(Debug, Clone)]
pub(super) struct Row {
    count: u64,
    token: Token,
}

/// The tokens of a place in the order they are taken: as they came.
#[derive(Debug, Clone, Default)]
pub(super) struct Queue(VecDeque<Row>);

impl Queue {
    fn put(&mut self, count: u64, token: Token) {
        if count == 0 {
            return;
        }
        match self.0.back_mut() {
            Some(last) if last.token.same(&token) => last.count = last.count.saturating_add(count),
            _ => self.0.push_back(Row { count, token }),
        }
    }

    fn take(&mut self, mut count: u64) -> Vec<Row> {
        let mut taken = Vec::new();
        while count > 0 {
            let Some(mut row) = self.0.pop_front() else {
                break;
            };
            if row.count > count {
                let left = Row {
                    count: row.count - count,
                    token: row.token.clone(),
                };
                self.0.push_front(left);
                row.count = count;
            }
            count -= row.count;
            taken.push(row);
        }
        taken
    }

    /// Puts tokens that were taken back where they were: before all the others.
    fn give_back(&mut self, rows: Vec<Row>) {
        for row in rows.into_iter().rev() {
            self.0.push_front(row);
        }
    }
}

/// A way that is measured, by the places of the net given.
#[derive(Debug, Clone)]
struct Way {
    from: usize,
    to: usize,
    /// For each place whether its tokens carry their start on.
    carries: Vec<bool>,
    times: Collected,
}

/// The queues of the places, and what is measured.
#[derive(Debug, Clone, Default)]
pub(super) struct Tokens {
    /// For each place of the net written out; `None` where nothing is known of the tokens.
    queues: Vec<Option<Queue>>,
    ways: Vec<Way>,
}

impl Tokens {
    pub(super) fn new(given: &Net) -> Self {
        let ways = given.token_times.iter().map(|time| {
            let mut carries = vec![false; given.places.len()];
            for on in given.way(time) {
                carries[on.place.0 as usize] = on.carries;
            }
            let from = given.resolve(time.from).0 as usize;
            carries[from] = true;
            Way {
                from,
                to: given.resolve(time.to).0 as usize,
                carries,
                times: Collected::default(),
            }
        });
        Self {
            queues: Vec::new(),
            ways: ways.collect(),
        }
    }
}

impl Simulation {
    /// Makes the queues of the places and puts the first tokens into them.
    pub(super) fn queue_tokens(&mut self) {
        let all = self.colours.places();
        self.single.queues = (0..self.net.places.len())
            .map(|i| {
                // In a net with colours the first places are of all kinds of tokens together.
                let real = !self.colours.is_coloured() || i >= all;
                let of = self.given_place(i);
                let known = self.single.ways.iter().any(|w| w.carries[of]);
                (real && known).then(Queue::default)
            })
            .collect();
        for i in 0..self.net.places.len() {
            let tokens = self.tokens.as_slice()[i];
            self.arrive(i, tokens, self.unknown());
        }
    }

    /// The place of the net given that place `i` is of, for any kind of tokens.
    fn given_place(&self, i: usize) -> usize {
        self.places.of(i % self.colours.places())
    }

    /// A token nothing is known of.
    fn unknown(&self) -> Token {
        Token {
            starts: vec![f64::NAN; self.single.ways.len()],
        }
    }

    /// The tokens a firing that starts takes from these places, in the order they are taken.
    pub(super) fn take_single(&mut self, taken: &[(PlaceId, u64)]) -> Vec<(PlaceId, Vec<Row>)> {
        let mut rows = Vec::new();
        for &(place, count) in taken {
            if let Some(Some(queue)) = self.single.queues.get_mut(place.0 as usize) {
                rows.push((place, queue.take(count)));
            }
        }
        rows
    }

    /// Puts the tokens of an interrupted firing back.
    pub(super) fn give_back_single(&mut self, taken: Vec<(PlaceId, Vec<Row>)>) {
        // The last taken goes back first, so that those of one place keep their order.
        for (place, rows) in taken.into_iter().rev() {
            if let Some(Some(queue)) = self.single.queues.get_mut(place.0 as usize) {
                queue.give_back(rows);
            }
        }
    }

    /// What a firing makes of the tokens it took: the earliest start of each way.
    pub(super) fn made_by(&self, firing: &Firing) -> Token {
        let mut token = self.unknown();
        for row in firing.single.iter().flat_map(|(_, rows)| rows) {
            for (start, own) in token.starts.iter_mut().zip(&row.token.starts) {
                *start = start.min(*own);
            }
        }
        token
    }

    /// Notes that `count` such tokens came into place `i` of the net written out.
    pub(super) fn arrive(&mut self, i: usize, count: u64, mut token: Token) {
        if count == 0 || self.single.ways.is_empty() {
            return;
        }
        if self.colours.is_coloured() && i < self.colours.places() {
            return;
        }
        let (place, time, counting) = (self.given_place(i), self.time, self.counting());
        for (way, start) in self.single.ways.iter_mut().zip(&mut token.starts) {
            if place == way.to {
                if counting && !start.is_nan() {
                    (0..count).for_each(|_| way.times.push(time - *start));
                }
                *start = f64::NAN;
            }
            if place == way.from && start.is_nan() {
                *start = time;
            }
            if !way.carries[place] {
                *start = f64::NAN;
            }
        }
        if let Some(queue) = &mut self.single.queues[i] {
            queue.put(count, token);
        }
    }

    /// The times tokens took, for each of [`Net::token_times`], from the end of the warm-up to now.
    #[must_use]
    pub fn token_times(&self) -> Vec<&Collected> {
        self.single.ways.iter().map(|w| &w.times).collect()
    }
}
