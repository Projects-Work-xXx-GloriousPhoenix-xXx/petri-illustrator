//! Looking for parts alike to the sample.

use super::{Link, Part, base};
use crate::diagram::Node;
use petri_core::{Direction, Net, NumberSource, PlaceId, TransitionId};
use std::collections::HashSet;

/// How many steps the search takes from one transition before it settles for the best so far.
const STEPS: usize = 5000;

/// The arcs of a net by their ends, with reference places taken for the places they stand for.
pub(super) struct Index<'a> {
    pub(super) net: &'a Net,
    pub(super) of_transition: Vec<Vec<usize>>,
    of_place: Vec<Vec<usize>>,
}

impl<'a> Index<'a> {
    pub(super) fn new(net: &'a Net) -> Self {
        let mut index = Self {
            net,
            of_transition: vec![Vec::new(); net.transitions.len()],
            of_place: vec![Vec::new(); net.places.len()],
        };
        for (i, a) in net.arcs.iter().enumerate() {
            if let Some(list) = index.of_transition.get_mut(a.transition.0 as usize) {
                list.push(i);
            }
            if let Some(list) = index.of_place.get_mut(net.resolve(a.place).0 as usize) {
                list.push(i);
            }
        }
        index
    }

    pub(super) fn place(&self, arc: usize) -> PlaceId {
        self.net.resolve(self.net.arcs[arc].place)
    }

    /// The arcs like `link` between `t` and `p`.
    fn between(&self, link: &Link, t: TransitionId, p: PlaceId) -> Option<usize> {
        self.of_transition[t.0 as usize]
            .iter()
            .copied()
            .find(|&i| self.like(link, i) && self.place(i) == p)
    }

    fn like(&self, link: &Link, arc: usize) -> bool {
        let a = &self.net.arcs[arc];
        a.direction == link.direction && a.kind == link.kind
    }

    /// The directions and kinds of the arcs of `t`, in order, and where numbers of tokens are from.
    fn signature(&self, t: TransitionId) -> Vec<(bool, &'a str, String)> {
        let source = |p: Option<PlaceId>| {
            let chosen = self.net.number_source(t, p);
            (self.net.number_sources(t).iter()).position(|p| Some(*p) == chosen)
        };
        let per_unit = (self.net.transitions[t.0 as usize].per_unit.as_ref())
            .map(|p| format!("{} {:?}", p.factor, source(p.of)));
        let mut arcs: Vec<_> = self.of_transition[t.0 as usize]
            .iter()
            .map(|&i| {
                let a = &self.net.arcs[i];
                let number = match &a.number {
                    Some(NumberSource::Law(law)) => format!("{law:?}"),
                    Some(NumberSource::Of(p)) => format!("{:?}", source(Some(*p))),
                    None => format!("{:?}", source(None)),
                };
                (a.direction == Direction::Input, a.kind.as_str(), number)
            })
            .collect();
        arcs.sort_unstable();
        arcs.extend(per_unit.map(|p| (false, "", p)));
        arcs
    }
}

/// The search for one part, starting from one transition.
pub(super) struct Search<'a> {
    pub(super) index: &'a Index<'a>,
    pub(super) sample: &'a Part,
    pub(super) selected: &'a [bool],
    pub(super) links: &'a [Link],
    /// Transitions of parts found already.
    pub(super) used: &'a HashSet<TransitionId>,
    pub(super) transitions: Vec<Option<TransitionId>>,
    pub(super) places: Vec<Option<PlaceId>>,
    pub(super) best: Option<(f32, Part)>,
    pub(super) steps: usize,
}

impl Search<'_> {
    /// How unlike `mine` of the sample `other` is, or `None` if they cannot be a pair. Of parts
    /// that can be paired in several ways, the way with fewest differences is taken: in the
    /// numbers, then the names, then where the nodes lie.
    pub(super) fn transition_cost(&self, mine: usize, other: TransitionId) -> Option<f32> {
        let net = self.index.net;
        let id = self.sample.transitions[mine];
        let (a, b) = (
            &net.transitions[id.0 as usize],
            &net.transitions[other.0 as usize],
        );
        // What an instance cannot have of its own must be equal.
        let same = a.symbols == b.symbols
            && a.by_colour == b.by_colour
            && self.index.signature(id) == self.index.signature(other);
        if b.object.is_some()
            || self.used.contains(&other)
            || self.transitions.contains(&Some(other))
            || !same
        {
            return None;
        }
        #[allow(clippy::float_cmp)]
        let numbers = u8::from(a.delay != b.delay)
            + u8::from(a.probability != b.probability)
            + u8::from(a.priority != b.priority)
            + u8::from(a.channels != b.channels);
        Some(self.cost(
            numbers,
            &a.name,
            &b.name,
            Node::Transition(id),
            Node::Transition(other),
        ))
    }

    fn place_cost(&self, mine: usize, other: PlaceId) -> Option<f32> {
        let net = self.index.net;
        let id = self.sample.places[mine];
        let (a, b) = (&net.places[id.0 as usize], &net.places[other.0 as usize]);
        if self.places.contains(&Some(other))
            || (self.selected[mine]
                && (a.tokens_symbol != b.tokens_symbol
                    || a.coloured != b.coloured
                    || a.numbers != b.numbers))
        {
            return None;
        }
        let numbers = u8::from(self.selected[mine] && a.initial_tokens != b.initial_tokens);
        Some(self.cost(
            numbers,
            &a.name,
            &b.name,
            Node::Place(id),
            Node::Place(other),
        ))
    }

    pub(super) fn cost(&self, numbers: u8, a: &str, b: &str, mine: Node, other: Node) -> f32 {
        let net = self.index.net;
        let start = |t: TransitionId| Node::Transition(t).position(net);
        let from = start(self.sample.transitions[0]);
        let to = self.transitions[0].map_or_else(|| other.position(net), start);
        let off = ((other.position(net) - to) - (mine.position(net) - from)).length();
        let names = if base(a) == base(b) { 0.0 } else { 5.0 };
        f32::from(numbers) * 10.0 + names + off / (off + 500.0)
    }

    /// Whether arc `other` can be the pair of `link`, whose pair in the sample is `mine`.
    fn arc_cost(&self, link: &Link, other: usize) -> Option<f32> {
        let net = self.index.net;
        let mine = self.index.between(
            link,
            self.sample.transitions[link.transition],
            self.sample.places[link.place],
        )?;
        let (a, b) = (&net.arcs[mine], &net.arcs[other]);
        if a.weight_symbol != b.weight_symbol || a.colours != b.colours {
            return None;
        }
        if a.weight == b.weight {
            return Some(0.0);
        }
        // A parameter for a weight does not tell arcs of different kinds between the same ends.
        let alone = |l: &Link| {
            (l.transition, l.place, l.direction) != (link.transition, link.place, link.direction)
                || l == link
        };
        self.links.iter().all(alone).then_some(10.0)
    }

    pub(super) fn run(&mut self, at: usize, cost: f32) {
        self.steps += 1;
        if self.steps > STEPS || self.best.as_ref().is_some_and(|(best, _)| cost >= *best) {
            return;
        }
        let links = self.links;
        let Some(link) = links.get(at) else {
            let transitions: Option<Vec<_>> = self.transitions.iter().copied().collect();
            let places: Option<Vec<_>> = self.places.iter().copied().collect();
            if let (Some(transitions), Some(places)) = (transitions, places) {
                self.best = Some((
                    cost,
                    Part {
                        transitions,
                        places,
                    },
                ));
            }
            return;
        };
        let index = self.index;
        match (self.transitions[link.transition], self.places[link.place]) {
            (Some(t), Some(p)) => {
                if let Some(c) = index
                    .between(link, t, p)
                    .and_then(|other| self.arc_cost(link, other))
                {
                    self.run(at + 1, cost + c);
                }
            }
            (Some(t), None) => {
                let mut ways: Vec<(f32, PlaceId)> = index.of_transition[t.0 as usize]
                    .iter()
                    .filter(|&&i| index.like(link, i))
                    .filter_map(|&i| {
                        let p = index.place(i);
                        Some((self.arc_cost(link, i)? + self.place_cost(link.place, p)?, p))
                    })
                    .collect();
                ways.sort_by(|a, b| a.0.total_cmp(&b.0));
                for (c, p) in ways {
                    self.places[link.place] = Some(p);
                    self.run(at + 1, cost + c);
                }
                self.places[link.place] = None;
            }
            (None, Some(p)) => {
                let mut ways: Vec<(f32, TransitionId)> = index.of_place[p.0 as usize]
                    .iter()
                    .filter(|&&i| index.like(link, i))
                    .filter_map(|&i| {
                        let t = index.net.arcs[i].transition;
                        let c = self.arc_cost(link, i)?;
                        Some((c + self.transition_cost(link.transition, t)?, t))
                    })
                    .collect();
                ways.sort_by(|a, b| a.0.total_cmp(&b.0));
                for (c, t) in ways {
                    self.transitions[link.transition] = Some(t);
                    self.run(at + 1, cost + c);
                }
                self.transitions[link.transition] = None;
            }
            // Every link has an end met before it.
            (None, None) => {}
        }
    }
}
