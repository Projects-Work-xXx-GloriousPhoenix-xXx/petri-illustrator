//! Making Petri objects of the repeats in a plain net: the parts of the net built as a sample the
//! user selected, and turning them into instances of one template.
//!
//! A part is its transitions, with all the places their arcs reach. Two parts are the same when
//! their transitions and places can be paired so that the arcs match, with their kinds; delays,
//! priorities, channels, tokens and weights may differ, and become parameters of the template.
//!
//! What the user selected goes into the object, and the like of it into the others. Petri objects
//! are joined only by places, so a place in several parts is in one of the objects, and the
//! others have reference places for it; what uses it outside them gets a reference place too.
//! Places the user did not select stay outside, with reference places in the objects.

mod convert;
mod search;
mod values;

#[cfg(test)]
pub(crate) mod tests;

use crate::diagram;
use crate::diagram::Node;
use crate::labels::Label;
use eframe::egui::{Pos2, Rect};
use petri_core::{Direction, Net, PlaceId, TransitionId};
use search::{Index, Search};
use std::collections::HashSet;

pub(crate) use convert::convert;

/// Why a selection cannot be a sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Problem {
    /// Nothing in it fires.
    NoTransitions,
    /// Some of it is in a Petri object already.
    InObject,
    /// It is in parts with nothing between them.
    Apart,
}

/// A part of the net built as the sample: its nodes in the order of the sample's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Part {
    pub(crate) transitions: Vec<TransitionId>,
    pub(crate) places: Vec<PlaceId>,
}

impl Part {
    pub(crate) fn nodes(&self) -> impl Iterator<Item = Node> + '_ {
        let transitions = self.transitions.iter().map(|&t| Node::Transition(t));
        transitions.chain(self.places.iter().map(|&p| Node::Place(p)))
    }

    /// The box around its nodes that are not `outside`, with their names where `labels` has
    /// them.
    pub(crate) fn bounds(&self, net: &Net, outside: &[bool], labels: &[Label]) -> Rect {
        let whole = |n: Node| {
            (labels.iter().filter(|l| l.node == n))
                .fold(n.shape(net).bounds(), |all, l| all.union(l.rect))
        };
        let mut bounds = Rect::NOTHING;
        for &t in &self.transitions {
            bounds = bounds.union(whole(Node::Transition(t)));
        }
        for (&p, _) in self.places.iter().zip(outside).filter(|(_, out)| !**out) {
            bounds = bounds.union(whole(Node::Place(p)));
        }
        bounds
    }

    fn center(&self, net: &Net) -> Pos2 {
        let mut bounds = Rect::NOTHING;
        for n in self.nodes() {
            bounds.extend_with(n.position(net));
        }
        bounds.center()
    }
}

/// The parts of a net that are the same, the sample among them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    /// In the order they lie in the net.
    pub(crate) parts: Vec<Part>,
    /// Which of them is the sample.
    pub(crate) sample: usize,
    /// Which places of a part the user selected; the others stay outside the objects.
    selected: Vec<bool>,
    arcs: Vec<Link>,
}

/// An arc of the sample, between nodes given by their places in the [`Part`].
#[derive(Debug, Clone, PartialEq, Eq)]
struct Link {
    transition: usize,
    place: usize,
    direction: Direction,
    kind: String,
}

/// `name` without the number at its end: "Serve 2" and "Serve 13" are both "Serve".
fn base(name: &str) -> &str {
    name.trim_end_matches(|c: char| c.is_ascii_digit() || c.is_whitespace() || "_-#№.".contains(c))
}

/// The sample that `nodes` make: their transitions with every place these use; the arcs in an
/// order in which each has an end met before.
fn sample(index: &Index, nodes: &[Node]) -> Result<(Part, Vec<bool>, Vec<Link>), Problem> {
    let net = index.net;
    let transitions: Vec<TransitionId> = nodes
        .iter()
        .filter_map(|n| match n {
            Node::Transition(t) => Some(*t),
            Node::Place(_) => None,
        })
        .collect();
    let first = *transitions.first().ok_or(Problem::NoTransitions)?;
    if nodes.iter().any(|n| n.object(net).is_some()) {
        return Err(Problem::InObject);
    }
    let chosen: HashSet<PlaceId> = nodes
        .iter()
        .filter_map(|n| match n {
            // One that stands for a place of an object is outside, as that place is.
            Node::Place(p) if net.places[p.0 as usize].reference.is_none() => Some(*p),
            _ => None,
        })
        .collect();
    let mut part = Part {
        transitions: vec![first],
        places: Vec::new(),
    };
    let mut links: Vec<Link> = Vec::new();
    let mut waiting: Vec<usize> = (transitions.iter())
        .flat_map(|t| index.of_transition[t.0 as usize].iter().copied())
        .collect();
    // Arcs with both ends met first: they only check. Then those of a transition met.
    while !waiting.is_empty() {
        let rank = |&i: &usize| {
            let t = part.transitions.contains(&net.arcs[i].transition);
            let p = part.places.contains(&index.place(i));
            match (t, p) {
                (true, true) => 0,
                (true, false) => 1,
                (false, true) => 2,
                (false, false) => 3,
            }
        };
        let k = (0..waiting.len())
            .min_by_key(|&k| rank(&waiting[k]))
            .unwrap_or(0);
        if rank(&waiting[k]) == 3 {
            return Err(Problem::Apart);
        }
        let i = waiting.remove(k);
        let arc = &net.arcs[i];
        let mut at = |n: Node| match n {
            Node::Transition(t) => {
                let at = part.transitions.iter().position(|&x| x == t);
                at.unwrap_or_else(|| {
                    part.transitions.push(t);
                    part.transitions.len() - 1
                })
            }
            Node::Place(p) => part.places.iter().position(|&x| x == p).unwrap_or_else(|| {
                part.places.push(p);
                part.places.len() - 1
            }),
        };
        links.push(Link {
            transition: at(Node::Transition(arc.transition)),
            place: at(Node::Place(index.place(i))),
            direction: arc.direction,
            kind: arc.kind.clone(),
        });
    }
    // Places or transitions no arc led to.
    if part.transitions.len() != transitions.len()
        || chosen.iter().any(|p| !part.places.contains(p))
    {
        return Err(Problem::Apart);
    }
    let selected = part.places.iter().map(|p| chosen.contains(p)).collect();
    Ok((part, selected, links))
}

/// Finds the parts of `net` built as `nodes`, outside Petri objects and with no transition in
/// common.
pub(crate) fn find(net: &Net, nodes: &[Node]) -> Result<Found, Problem> {
    let index = Index::new(net);
    let (sample, selected, links) = sample(&index, nodes)?;
    let mut used: HashSet<TransitionId> = sample.transitions.iter().copied().collect();
    let mut parts = vec![sample.clone()];
    loop {
        let mut ways: Vec<(f32, Part)> = Vec::new();
        for i in 0..net.transitions.len() {
            let start = diagram::transition_id(i);
            let mut search = Search {
                index: &index,
                sample: &sample,
                selected: &selected,
                links: &links,
                used: &used,
                transitions: vec![None; sample.transitions.len()],
                places: vec![None; sample.places.len()],
                best: None,
                steps: 0,
            };
            if let Some(cost) = search.transition_cost(0, start) {
                search.transitions[0] = Some(start);
                search.run(0, cost);
                ways.extend(search.best);
            }
        }
        // The most alike first; what overlaps them is looked for again without their transitions.
        ways.sort_by(|a, b| a.0.total_cmp(&b.0));
        let before = parts.len();
        for (_, part) in ways {
            if part.transitions.iter().all(|t| !used.contains(t)) {
                used.extend(part.transitions.iter().copied());
                parts.push(part);
            }
        }
        if parts.len() == before {
            break;
        }
    }
    // In the order they lie: along the way they are spread more.
    let mut centers = Rect::NOTHING;
    for part in &parts {
        centers.extend_with(part.center(net));
    }
    let wide = centers.width() > centers.height();
    parts.sort_by(|a, b| {
        let (a, b) = (a.center(net), b.center(net));
        let (x, y) = (a.x.total_cmp(&b.x), a.y.total_cmp(&b.y));
        if wide { x.then(y) } else { y.then(x) }
    });
    let at = parts.iter().position(|p| *p == sample).unwrap_or(0);
    Ok(Found {
        parts,
        sample: at,
        selected,
        arcs: links,
    })
}

impl Found {
    /// The nodes the user selected.
    pub(crate) fn selected(&self) -> Vec<Node> {
        let part = &self.parts[self.sample];
        let places = part.places.iter().zip(&self.selected).filter(|(_, s)| **s);
        (part.transitions.iter().map(|&t| Node::Transition(t)))
            .chain(places.map(|(&p, _)| Node::Place(p)))
            .collect()
    }

    /// The parts with a tick, the sample always among them.
    fn ticked<'a>(&'a self, ticks: &'a [bool]) -> impl Iterator<Item = (usize, &'a Part)> + 'a {
        (self.parts.iter().enumerate())
            .filter(|&(i, _)| i == self.sample || ticks.get(i).copied().unwrap_or(false))
    }

    /// Which places stay outside the objects: those not selected in the sample.
    pub(crate) fn outside(&self) -> Vec<bool> {
        self.selected.iter().map(|s| !s).collect()
    }

    /// Whether a place that goes into an object is used by something outside its part.
    pub(crate) fn shares(&self, net: &Net, ticks: &[bool]) -> bool {
        self.ticked(ticks).any(|(_, part)| {
            let selected = part.places.iter().zip(&self.selected).filter(|(_, s)| **s);
            selected.into_iter().any(|(&p, _)| {
                net.arcs
                    .iter()
                    .any(|a| net.resolve(a.place) == p && !part.transitions.contains(&a.transition))
            })
        })
    }
}
