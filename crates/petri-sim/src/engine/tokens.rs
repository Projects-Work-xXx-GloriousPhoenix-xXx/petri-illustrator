//! Single tokens, in the places where something is known of each: when it started on the way that
//! is measured (see [`petri_core::TokenTime`]), and its number (see [`petri_core::Numbers`]).

use super::{Firing, Simulation};
use crate::collected::Collected;
use petri_core::{Net, NumberSource, PlaceId, TakenFirst, TransitionId};
use std::collections::VecDeque;

/// What is known of a token.
#[derive(Debug, Clone, Default)]
pub(super) struct Token {
    /// When it started on each way measured; not a number if it is not on it. Empty if none is
    /// measured.
    starts: Vec<f64>,
    /// Its number; 0 where tokens have none.
    number: f64,
}

impl Token {
    fn same(&self, other: &Self) -> bool {
        let bits = |t: &Self| t.starts.iter().map(|s| s.to_bits()).collect::<Vec<_>>();
        self.number.to_bits() == other.number.to_bits()
            && self.starts.len() == other.starts.len()
            && bits(self) == bits(other)
    }
}

/// The same tokens one after another.
#[derive(Debug, Clone)]
pub(super) struct Row {
    pub(super) count: u64,
    pub(super) token: Token,
}

/// The tokens of a place in the order they are taken.
#[derive(Debug, Clone, Default)]
pub(super) struct Queue {
    rows: VecDeque<Row>,
    first: TakenFirst,
}

impl Queue {
    fn put(&mut self, count: u64, token: Token) {
        if count == 0 {
            return;
        }
        // After all that are taken before it, those with the same number too.
        let n = token.number;
        let at = match self.first {
            TakenFirst::Arrival => self.rows.len(),
            TakenFirst::Smallest => self.rows.partition_point(|r| r.token.number <= n),
            TakenFirst::Largest => self.rows.partition_point(|r| r.token.number >= n),
        };
        match at.checked_sub(1).and_then(|last| self.rows.get_mut(last)) {
            Some(last) if last.token.same(&token) => last.count = last.count.saturating_add(count),
            _ => self.rows.insert(at, Row { count, token }),
        }
    }

    fn take(&mut self, mut count: u64) -> Vec<Row> {
        let mut taken = Vec::new();
        while count > 0 {
            let Some(mut row) = self.rows.pop_front() else {
                break;
            };
            if row.count > count {
                let left = Row {
                    count: row.count - count,
                    token: row.token.clone(),
                };
                self.rows.push_front(left);
                row.count = count;
            }
            count -= row.count;
            taken.push(row);
        }
        taken
    }

    /// Puts tokens that were taken back where they were: before all the others, or those with the
    /// same number.
    fn give_back(&mut self, rows: Vec<Row>) {
        for row in rows.into_iter().rev() {
            let n = row.token.number;
            let at = match self.first {
                TakenFirst::Arrival => 0,
                TakenFirst::Smallest => self.rows.partition_point(|r| r.token.number < n),
                TakenFirst::Largest => self.rows.partition_point(|r| r.token.number > n),
            };
            self.rows.insert(at, row);
        }
    }
}

/// A way that is measured, by the places of the net given.
#[derive(Debug, Clone)]
struct Way {
    from: usize,
    to: usize,
    /// Whether a token that comes back to the first place starts anew.
    anew: bool,
    /// For each place whether its tokens carry their start on.
    carries: Vec<bool>,
    times: Collected,
    /// The same by the kind of the tokens that came: plain, then each colour. Empty in a net
    /// without coloured tokens.
    by_kind: Vec<Collected>,
}

/// The queues of the places, and what is measured.
#[derive(Debug, Clone, Default)]
pub(super) struct Tokens {
    /// For each place of the net written out; `None` where nothing is known of the tokens.
    queues: Vec<Option<Queue>>,
    ways: Vec<Way>,
    /// Whether some tokens have numbers.
    numbered: bool,
}

impl Tokens {
    pub(super) fn new(given: &Net) -> Self {
        let ways = given.token_times.iter().map(|time| {
            let mut carries = vec![false; given.places.len()];
            for on in given.way(time) {
                carries[on.place.0 as usize] = on.carries;
            }
            let from = given.resolve(time.from).0 as usize;
            let anew =
                !carries[from] && given.way(time).iter().any(|on| on.place.0 as usize == from);
            carries[from] = true;
            Way {
                from,
                anew,
                to: given.resolve(time.to).0 as usize,
                carries,
                times: Collected::default(),
                by_kind: Vec::new(),
            }
        });
        Self {
            queues: Vec::new(),
            ways: ways.collect(),
            numbered: given.has_numbers(),
        }
    }
}

impl Simulation {
    /// Makes the queues of the places and puts the first tokens into them.
    pub(super) fn queue_tokens(&mut self) {
        let all = self.colours.places();
        if self.colours.is_coloured() {
            for way in &mut self.single.ways {
                way.by_kind = vec![Collected::default(); self.colours.kinds()];
            }
        }
        self.single.queues = (0..self.net.places.len())
            .map(|i| {
                // In a net with colours the first places are of all kinds of tokens together.
                let real = !self.colours.is_coloured() || i >= all;
                let of = self.given_place(i);
                let known = self.single.ways.iter().any(|w| w.carries[of]);
                let numbers = self.net.places[i].numbers.as_ref();
                (real && (known || numbers.is_some())).then(|| Queue {
                    first: numbers.map(|n| n.first).unwrap_or_default(),
                    ..Queue::default()
                })
            })
            .collect();
        // How many tokens of the kinds before have got their numbers, for each place.
        let mut before = vec![0; all];
        for i in 0..self.net.places.len() {
            let mut tokens = self.tokens.as_slice()[i];
            if self.single.queues[i].is_some()
                && let Some(numbers) = self.net.places[i].numbers.clone()
            {
                for &number in numbers.initial.iter().skip(before[i % all]) {
                    if tokens == 0 {
                        break;
                    }
                    tokens -= 1;
                    before[i % all] += 1;
                    let token = self.unknown();
                    self.arrive(i, 1, Token { number, ..token });
                }
            }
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
            number: 0.0,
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

    /// The tokens taken whose number counts if that of place `wanted` is chosen (one of the net
    /// written out by copies): of the first place with numbers if there is none from it.
    fn counted<'a>(
        &self,
        taken: &'a [(PlaceId, Vec<Row>)],
        wanted: Option<PlaceId>,
    ) -> Option<&'a [Row]> {
        let all = self.colours.places();
        let mut numbered = (taken.iter())
            .filter(|(p, rows)| self.net.places[p.0 as usize].numbers.is_some() && !rows.is_empty())
            .peekable();
        let first = numbered.peek().copied();
        (numbered.find(|(p, _)| wanted.is_some_and(|w| w.0 as usize == p.0 as usize % all)))
            .or(first)
            .map(|(_, rows)| rows.as_slice())
    }

    /// What the numbers of the tokens a firing of `t` takes add to its delay.
    pub(super) fn delay_by_number(&self, t: TransitionId, taken: &[(PlaceId, Vec<Row>)]) -> f64 {
        let Some(per_unit) = &self.net.transitions[t.0 as usize].per_unit else {
            return 0.0;
        };
        let rows = self.counted(taken, per_unit.of);
        per_unit.factor * rows.and_then(|r| r.first()).map_or(0.0, |r| r.token.number)
    }

    /// The `count` tokens that arc number `arc` puts at the end of `firing`, which made `made` of
    /// those it took: each token has the number of the one taken in its turn, and those past the
    /// last one, its number.
    pub(super) fn put_by(
        &mut self,
        firing: &Firing,
        arc: usize,
        mut count: u64,
        made: &Token,
    ) -> Vec<Row> {
        let arc = &self.net.arcs[arc];
        let of = |number| Token {
            number,
            ..made.clone()
        };
        let wanted = match &arc.number {
            _ if self.net.places[arc.place.0 as usize].numbers.is_none() => {
                return vec![Row {
                    count,
                    token: made.clone(),
                }];
            }
            Some(NumberSource::Law(law)) => {
                let rng = &mut self.rng;
                return (0..count)
                    .map(|_| Row {
                        count: 1,
                        token: of(law.sample(&mut || rng.unit())),
                    })
                    .collect();
            }
            Some(NumberSource::Of(place)) => Some(*place),
            None => None,
        };
        let taken = self.counted(&firing.single, wanted).unwrap_or_default();
        let mut rows = Vec::new();
        for row in taken {
            let n = row.count.min(count);
            count -= n;
            rows.push(Row {
                count: n,
                token: of(row.token.number),
            });
        }
        rows.push(Row {
            count,
            token: of(taken.last().map_or(0.0, |r| r.token.number)),
        });
        rows
    }

    /// Whether anything is known of single tokens.
    pub(super) fn knows_tokens(&self) -> bool {
        self.single.numbered || !self.single.ways.is_empty()
    }

    /// The tokens of `place` with their numbers, in the order they are taken, as one copy of each
    /// object sees it (see [`Simulation::marking_in`]): how many, their number, and their kind (0:
    /// plain, then the colours of the net). `None` if its tokens have no numbers.
    #[must_use]
    pub fn numbers_in(
        &self,
        place: PlaceId,
        chosen: &dyn Fn(petri_core::ObjectId) -> u32,
    ) -> Option<Vec<(u64, f64, usize)>> {
        let copy = self.places.within(place.0 as usize, chosen)?;
        let first = self.net.places[copy].numbers.as_ref()?.first;
        let kinds: Vec<usize> = if self.colours.is_coloured() {
            (1..=self.colours.kinds()).collect()
        } else {
            vec![0]
        };
        let mut all = Vec::new();
        for block in kinds {
            let queue = self.single.queues.get(block * self.colours.places() + copy);
            let rows = queue
                .and_then(Option::as_ref)
                .into_iter()
                .flat_map(|q| &q.rows);
            all.extend(rows.map(|r| (r.count, r.token.number, block.saturating_sub(1))));
        }
        match first {
            TakenFirst::Arrival => {}
            TakenFirst::Smallest => all.sort_by(|a, b| a.1.total_cmp(&b.1)),
            TakenFirst::Largest => all.sort_by(|a, b| b.1.total_cmp(&a.1)),
        }
        Some(all)
    }

    /// Notes that `count` such tokens came into place `i` of the net written out.
    pub(super) fn arrive(&mut self, i: usize, count: u64, mut token: Token) {
        if count == 0 || (self.single.ways.is_empty() && !self.single.numbered) {
            return;
        }
        if self.colours.is_coloured() && i < self.colours.places() {
            return;
        }
        // The first places are of all kinds together.
        let kind = (i / self.colours.places()).checked_sub(1);
        let (place, time, counting) = (self.given_place(i), self.time, self.counting());
        for (way, start) in self.single.ways.iter_mut().zip(&mut token.starts) {
            if place == way.to {
                if counting && !start.is_nan() {
                    let of_kind = kind.and_then(|k| way.by_kind.get_mut(k));
                    for times in of_kind.into_iter().chain([&mut way.times]) {
                        (0..count).for_each(|_| times.push(time - *start));
                    }
                }
                *start = f64::NAN;
            }
            if place == way.from && (way.anew || start.is_nan()) {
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

    /// The same for each kind of tokens: the plain ones, then each colour of the net. Empty in a
    /// net without coloured tokens.
    #[must_use]
    pub fn token_times_by_kind(&self) -> Vec<Vec<&Collected>> {
        let kinds = self.single.ways.first().map_or(0, |w| w.by_kind.len());
        (0..kinds)
            .map(|k| self.single.ways.iter().map(|w| &w.by_kind[k]).collect())
            .collect()
    }
}
