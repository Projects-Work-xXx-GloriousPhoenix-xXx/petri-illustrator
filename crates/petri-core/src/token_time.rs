//! What is measured of single tokens: how long they are on the way from one place to another.

use crate::{Arc, Direction, Net, PlaceId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The time tokens take from a place to another one, collected in a timed run.
///
/// A token that comes into `from` starts to count, unless it does already. A firing passes the
/// earliest start of the tokens it takes on to those it puts, and one that comes into `to` is
/// measured and counts no more. If both are one place, it is the time until a token comes back.
///
/// Only the tokens of places on the way carry a start (see [`Net::way`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenTime {
    /// What it is called; empty: by its places.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub from: PlaceId,
    pub to: PlaceId,
    /// For places on the way whether their tokens carry a start, where it is not as usual.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub carries: Vec<(PlaceId, bool)>,
}

/// A place tokens may go through from the start of a [`TokenTime`] to its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnTheWay {
    pub place: PlaceId,
    /// Whether its tokens carry the start on.
    pub carries: bool,
}

impl TokenTime {
    #[must_use]
    pub fn new(from: PlaceId, to: PlaceId) -> Self {
        Self {
            name: String::new(),
            from,
            to,
            carries: Vec::new(),
        }
    }

    /// The same of other places, those `place` gives; `None` if one of its ends has none.
    #[must_use]
    pub fn moved(&self, place: &dyn Fn(PlaceId) -> Option<PlaceId>) -> Option<Self> {
        Some(Self {
            name: self.name.clone(),
            from: place(self.from)?,
            to: place(self.to)?,
            carries: (self.carries.iter())
                .filter_map(|&(p, carries)| Some((place(p)?, carries)))
                .collect(),
        })
    }

    /// Whether the tokens of `place`, which is on the way, carry the start on: as was chosen, or
    /// if it is empty at first. Tokens that are there from the start are most often of a resource
    /// (a free machine), which goes from one token served to the next.
    fn carries(&self, net: &Net, place: PlaceId) -> bool {
        (self.carries.iter())
            .find(|&&(p, _)| net.resolve(p) == place)
            .map_or_else(|| net.all_tokens(place) == 0, |&(_, carries)| carries)
    }
}

impl Net {
    /// Whether tokens can get from the start of `time` to its end.
    #[must_use]
    pub fn leads(&self, time: &TokenTime) -> bool {
        let from = self.resolve(time.from);
        (self.reached(time, from, true)).contains(&self.resolve(time.to))
    }

    /// The places tokens may go through from the start of `time` to its end, in the order of the
    /// net: not the end, and the start only if tokens come back to it. There `carries` tells
    /// whether they keep the start they had (a client served again) or start anew (what brings
    /// the clients, which goes round for each of them).
    #[must_use]
    pub fn way(&self, time: &TokenTime) -> Vec<OnTheWay> {
        let (from, to) = (self.resolve(time.from), self.resolve(time.to));
        let ahead = self.reached(time, from, true);
        // Tokens that come back to the start may do so through other places.
        let again = ahead.contains(&from) && time.carries(self, from);
        let mut behind = self.reached(time, to, false);
        if again {
            behind.extend(self.reached(time, from, false));
        }
        behind.insert(from);
        (ahead.intersection(&behind).copied())
            .filter(|&p| p != to)
            .map(|place| OnTheWay {
                place,
                carries: time.carries(self, place),
            })
            .collect()
    }

    /// The places tokens that carry the start of `time` may come to from `start`, or if not
    /// `forward`, come from to it; `start` only if they come back.
    fn reached(&self, time: &TokenTime, start: PlaceId, forward: bool) -> BTreeSet<PlaceId> {
        let end = self.resolve(if forward { time.to } else { time.from });
        // The place of an arc, of all the copies.
        let places = |arc: &Arc| {
            let mut places = self.other_references(arc.place);
            places.push(self.resolve(arc.place));
            places
        };
        let steps: Vec<(Vec<PlaceId>, Vec<PlaceId>)> = (0..self.transitions.len())
            .map(|t| {
                let of = |wanted: fn(&Arc) -> bool| {
                    (self.arcs.iter())
                        .filter(|a| a.transition.0 as usize == t && wanted(a))
                        .flat_map(places)
                        .collect()
                };
                let takes = of(Arc::takes_tokens);
                (takes, of(|a| a.direction == Direction::Output))
            })
            .collect();
        let mut found = BTreeSet::new();
        let mut next = vec![start];
        while let Some(place) = next.pop() {
            for (takes, puts) in &steps {
                let (a, b) = if forward {
                    (takes, puts)
                } else {
                    (puts, takes)
                };
                if !a.contains(&place) {
                    continue;
                }
                for &p in b {
                    if found.insert(p) && p != end && time.carries(self, p) {
                        next.push(p);
                    }
                }
            }
        }
        found
    }

    /// What `time` is called: its name, or those of its places.
    #[must_use]
    pub fn token_time_name(&self, time: &TokenTime) -> String {
        if !time.name.is_empty() {
            return time.name.clone();
        }
        let name = |p| self.qualified_place_name(self.resolve(p));
        format!("{} → {}", name(time.from), name(time.to))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A queue, two machines one after another, each with its place while it is free.
    fn line() -> (Net, [PlaceId; 6]) {
        let mut net = Net::new("");
        let p = ["Queue", "Free 1", "Between", "Free 2", "Done", "Aside"]
            .map(|name| net.add_place(name, u64::from(name.starts_with("Free"))));
        for (i, next) in [(0, 2), (2, 4)] {
            let t = net.add_transition("", 0);
            net.add_input(p[i], t, 1, "standard");
            net.add_input(p[i + 1], t, 1, "standard");
            net.add_output(t, p[next], 1);
            net.add_output(t, p[i + 1], 1);
            net.add_output(t, p[5], 1);
        }
        (net, p)
    }

    #[test]
    fn free_machines_are_on_the_way_but_do_not_carry_a_start() {
        let (net, [queue, free, between, free2, done, _]) = line();
        let mut time = TokenTime::new(queue, done);
        let on = |place, carries| OnTheWay { place, carries };
        let way = net.way(&time);
        assert_eq!(
            way,
            [on(free, false), on(between, true), on(free2, false)],
            "not the one aside"
        );
        time.carries.push((free, true));
        assert_eq!(net.way(&time)[0], on(free, true));
    }

    #[test]
    fn a_start_that_tokens_come_back_to_is_on_the_way() {
        let mut net = Net::new("");
        let [source, queue, done] = [1, 0, 0].map(|n| net.add_place("", n));
        let [come, serve] = [0, 0].map(|p| net.add_transition("", p));
        net.add_input(source, come, 1, "standard");
        net.add_output(come, source, 1);
        net.add_output(come, queue, 1);
        net.add_input(queue, serve, 1, "standard");
        net.add_output(serve, done, 1);
        let on = |place, carries| OnTheWay { place, carries };
        let way = net.way(&TokenTime::new(source, done));
        assert_eq!(way, [on(source, false), on(queue, true)]);
        // Some are served again: the start is the first one.
        net.add_output(serve, queue, 1);
        assert_eq!(net.way(&TokenTime::new(queue, done)), [on(queue, true)]);
        // Some come back through a place of their own.
        let aside = net.add_place("", 0);
        let [leave, back] = [0, 0].map(|p| net.add_transition("", p));
        net.add_input(queue, leave, 1, "standard");
        net.add_output(leave, aside, 1);
        net.add_input(aside, back, 1, "standard");
        net.add_output(back, queue, 1);
        let way = net.way(&TokenTime::new(queue, done));
        assert_eq!(way, [on(queue, true), on(aside, true)]);
    }

    #[test]
    fn it_follows_the_places_as_they_are_removed() {
        let (mut net, [queue, free, between, _, done, _]) = line();
        let mut time = TokenTime::new(between, done);
        time.carries = vec![(free, true)];
        net.token_times = vec![time, TokenTime::new(queue, done)];
        net.remove_places(&[queue]);
        assert_eq!(net.token_times.len(), 1);
        let time = &net.token_times[0];
        assert_eq!((time.from, time.to), (PlaceId(1), PlaceId(3)));
        assert_eq!(time.carries, [(PlaceId(0), true)]);
        assert_eq!(net.token_time_name(time), "Between → Done");
    }
}
