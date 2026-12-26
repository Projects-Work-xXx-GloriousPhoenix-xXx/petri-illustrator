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

use std::collections::{HashMap, HashSet};

use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::{
    Direction, Net, ObjectId, ParameterTarget, ParameterValue, PlaceId, TransitionId, View,
};

use crate::diagram::{self, Node};
use crate::i18n::trf;
use crate::labels::Label;
use crate::templates;

/// How many steps the search takes from one transition before it settles for the best so far.
const STEPS: usize = 5000;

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

/// The arcs of a net by their ends, with reference places taken for the places they stand for.
struct Index<'a> {
    net: &'a Net,
    of_transition: Vec<Vec<usize>>,
    of_place: Vec<Vec<usize>>,
}

impl<'a> Index<'a> {
    fn new(net: &'a Net) -> Self {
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

    fn place(&self, arc: usize) -> PlaceId {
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

    /// The directions and kinds of the arcs of `t`, in order.
    fn signature(&self, t: TransitionId) -> Vec<(bool, &'a str)> {
        let mut arcs: Vec<_> = self.of_transition[t.0 as usize]
            .iter()
            .map(|&i| {
                let a = &self.net.arcs[i];
                (a.direction == Direction::Input, a.kind.as_str())
            })
            .collect();
        arcs.sort_unstable();
        arcs
    }
}

/// `name` without the number at its end: "Serve 2" and "Serve 13" are both "Serve".
fn base(name: &str) -> &str {
    name.trim_end_matches(|c: char| c.is_ascii_digit() || c.is_whitespace() || "_-#№.".contains(c))
}

/// The search for one part, starting from one transition.
struct Search<'a> {
    index: &'a Index<'a>,
    sample: &'a Part,
    selected: &'a [bool],
    links: &'a [Link],
    /// Transitions of parts found already.
    used: &'a HashSet<TransitionId>,
    transitions: Vec<Option<TransitionId>>,
    places: Vec<Option<PlaceId>>,
    best: Option<(f32, Part)>,
    steps: usize,
}

impl Search<'_> {
    /// How unlike `mine` of the sample `other` is, or `None` if they cannot be a pair. Of parts
    /// that can be paired in several ways, the way with fewest differences is taken: in the
    /// numbers, then the names, then where the nodes lie.
    fn transition_cost(&self, mine: usize, other: TransitionId) -> Option<f32> {
        let net = self.index.net;
        let id = self.sample.transitions[mine];
        let (a, b) = (
            &net.transitions[id.0 as usize],
            &net.transitions[other.0 as usize],
        );
        // What an instance cannot have of its own must be equal.
        #[allow(clippy::float_cmp)]
        let same = a.probability == b.probability
            && a.symbols == b.symbols
            && self.index.signature(id) == self.index.signature(other);
        if b.object.is_some()
            || self.used.contains(&other)
            || self.transitions.contains(&Some(other))
            || !same
        {
            return None;
        }
        let numbers = u8::from(a.delay != b.delay)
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
            || (self.selected[mine] && a.tokens_symbol != b.tokens_symbol)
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

    fn cost(&self, numbers: u8, a: &str, b: &str, mine: Node, other: Node) -> f32 {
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
        if a.weight_symbol != b.weight_symbol {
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

    fn run(&mut self, at: usize, cost: f32) {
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

    /// Which places of the sample are of the template's own, and which places of each of `parts`
    /// lie in its object; an object has reference places for the others.
    fn homes(&self, net: &Net, parts: &[&Part]) -> (Vec<bool>, Vec<Vec<bool>>) {
        let count = self.selected.len();
        let mut taken: HashSet<PlaceId> = HashSet::new();
        let free = |p: PlaceId| net.places[p.0 as usize].object.is_none();
        // A place that a part takes tokens from is its own before one it only puts them in: a
        // queue is of the object it is served by.
        let takes =
            |i: usize| (self.arcs.iter()).any(|l| l.place == i && l.direction == Direction::Input);
        let mut order: Vec<usize> = (0..count).filter(|&i| self.selected[i]).collect();
        order.sort_by_key(|&i| !takes(i));
        let mut own = vec![false; count];
        for &i in &order {
            let places: HashSet<PlaceId> = parts.iter().map(|p| p.places[i]).collect();
            if places.len() == parts.len() && places.iter().all(|&p| free(p) && !taken.contains(&p))
            {
                own[i] = true;
                taken.extend(places);
            }
        }
        // The rest, not the same in every part, are inputs of the template: each place lies in
        // the first object that has it.
        let homes = (parts.iter())
            .map(|part| {
                let mut home = own.clone();
                for &i in &order {
                    let p = part.places[i];
                    home[i] = own[i] || (free(p) && taken.insert(p));
                }
                home
            })
            .collect();
        (own, homes)
    }

    /// The value of every number of `part` that an instance may have of its own, in one order for
    /// all parts, with what it is called in the net.
    fn values(&self, net: &Net, part: &Part) -> Vec<(Field, ParameterValue)> {
        let mut values = Vec::new();
        for (i, &t) in part.transitions.iter().enumerate() {
            let t = &net.transitions[t.0 as usize];
            values.push((Field::Delay(i), ParameterValue::Delay(t.delay.clone())));
            values.push((Field::Priority(i), ParameterValue::Number(t.priority)));
            values.push((Field::Channels(i), ParameterValue::Channels(t.channels)));
        }
        let places = part.places.iter().zip(&self.selected).enumerate();
        for (i, (&p, _)) in places.filter(|(_, (_, selected))| **selected) {
            let tokens = net.places[p.0 as usize].initial_tokens;
            values.push((Field::Tokens(i), ParameterValue::Tokens(tokens)));
        }
        for (i, link) in self.arcs.iter().enumerate() {
            let (t, p) = (part.transitions[link.transition], part.places[link.place]);
            let arc = net.arcs.iter().find(|a| {
                a.transition == t
                    && net.resolve(a.place) == p
                    && a.direction == link.direction
                    && a.kind == link.kind
            });
            let weight = arc.map_or(1, |a| a.weight);
            values.push((Field::Weight(i), ParameterValue::Number(weight)));
        }
        values
    }

    /// The numbers that differ between the parts with a tick: the parameters of the template.
    fn varying(&self, net: &Net, ticks: &[bool]) -> Vec<Field> {
        let mine = self.values(net, &self.parts[self.sample]);
        let mut varies = vec![false; mine.len()];
        for (_, part) in self.ticked(ticks) {
            for (k, other) in self.values(net, part).iter().enumerate() {
                varies[k] |= other.1 != mine[k].1;
            }
        }
        (mine.into_iter().zip(varies))
            .filter_map(|((field, _), varies)| varies.then_some(field))
            .collect()
    }

    /// Where each place lies from the first transition it is joined to, on average over `parts`.
    fn ways(&self, net: &Net, parts: &[&Part]) -> Vec<Vec2> {
        (0..self.selected.len())
            .map(|i| {
                let Some(link) = self.arcs.iter().find(|l| l.place == i) else {
                    return Vec2::ZERO;
                };
                (parts.iter()).fold(Vec2::ZERO, |sum, part| {
                    let t = Node::Transition(part.transitions[link.transition]).position(net);
                    sum + (Node::Place(part.places[i]).position(net) - t)
                })
            })
            .collect()
    }

    /// What the numbers that differ are called.
    pub(crate) fn varying_names(&self, net: &Net, ticks: &[bool]) -> Vec<String> {
        let part = &self.parts[self.sample];
        let t = |i: usize| base_name(&net.transitions[part.transitions[i].0 as usize].name);
        let p = |i: usize| base_name(net.place_name(part.places[i]));
        (self.varying(net, ticks).into_iter())
            .map(|field| match field {
                Field::Delay(i) => trf!("{name}: delay", name = t(i)),
                Field::Priority(i) => trf!("{name}: priority", name = t(i)),
                Field::Channels(i) => trf!("{name}: channels", name = t(i)),
                Field::Tokens(i) => trf!("{name}: tokens", name = p(i)),
                Field::Weight(i) => {
                    let link = &self.arcs[i];
                    let (t, p) = (t(link.transition), p(link.place));
                    match link.direction {
                        Direction::Input => trf!("{a} → {b}: weight", a = p, b = t),
                        Direction::Output => trf!("{a} → {b}: weight", a = t, b = p),
                    }
                }
            })
            .collect()
    }
}

/// A number of a part, by its place there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Delay(usize),
    Priority(usize),
    Channels(usize),
    Tokens(usize),
    Weight(usize),
}

fn base_name(name: &str) -> String {
    let short = base(name);
    if short.is_empty() { name } else { short }.to_owned()
}

/// The names of the template's nodes, in the order of `names`: where the parts' names differ only
/// by a number at the end, they lose it, unless two nodes would then be called the same.
fn common_names(names: &[Vec<String>]) -> Vec<String> {
    let Some(first) = names.first() else {
        return Vec::new();
    };
    let short: Vec<String> = (0..first.len())
        .map(|i| {
            let mine = base(&first[i]);
            let numbered = names.iter().any(|n| n[i] != first[i]);
            if numbered && !mine.is_empty() && names.iter().all(|n| base(&n[i]) == mine) {
                mine.to_owned()
            } else {
                first[i].clone()
            }
        })
        .collect();
    (0..first.len())
        .map(|i| {
            let twice = short.iter().filter(|n| **n == short[i]).count() > 1;
            if twice { &first[i] } else { &short[i] }.clone()
        })
        .collect()
}

/// Adds a reference place for `p` at `position`, in `object`.
fn refer(net: &mut Net, p: PlaceId, object: Option<ObjectId>, position: [f32; 2]) -> PlaceId {
    // No name of its own: it is called as the place it stands for.
    let r = net.add_place(String::new(), 0);
    let place = &mut net.places[r.0 as usize];
    (place.reference, place.object, place.position) = (Some(p), object, position);
    r
}

/// Gives the transitions outside the parts (`inside` are those of the parts) reference places for
/// the places that go into objects: no arc goes from one object to another, or from outside, but
/// to a place. Returns the new places, each with where it is among the parts.
fn open_doors(
    net: &mut Net,
    parts: &[&Part],
    homes: &[Vec<bool>],
    inside: &HashSet<TransitionId>,
) -> Vec<(PlaceId, Pos2)> {
    const AWAY: f32 = 100.0;
    let going: HashSet<PlaceId> = (parts.iter().zip(homes))
        .flat_map(|(part, home)| part.places.iter().zip(home))
        .filter_map(|(&p, &home)| home.then_some(p))
        .collect();
    let mut doors: HashMap<(PlaceId, Option<ObjectId>), PlaceId> = HashMap::new();
    let mut made = Vec::new();
    for i in 0..net.arcs.len() {
        let (p, t) = (net.arcs[i].place, net.arcs[i].transition);
        if !going.contains(&p) || inside.contains(&t) {
            continue;
        }
        let object = net.transitions[t.0 as usize].object;
        let door = *doors.entry((p, object)).or_insert_with(|| {
            let from = Node::Transition(t).position(net);
            let way = Node::Place(p).position(net) - from;
            let at = from + way * (AWAY / way.length().max(AWAY));
            let r = refer(net, p, object, at.into());
            made.push((r, from + way / 2.0));
            r
        });
        net.arcs[i].place = door;
    }
    made
}

/// Moves the frames of the new `objects`, and all beyond them, apart along the way the parts lie
/// one after another (`centers`), so that nothing lies over anything else and the order stays.
fn make_way(net: &mut Net, objects: &[ObjectId], centers: &[Pos2], doors: &[(PlaceId, Pos2)]) {
    const GAP: f32 = 40.0;
    let mut spread = Rect::NOTHING;
    for &c in centers {
        spread.extend_with(c);
    }
    let axis = usize::from(spread.height() > spread.width());
    let mut items: Vec<(f32, Rect, Vec<Node>, Option<ObjectId>)> = Vec::new();
    for frame in diagram::frames(net) {
        let o = frame.object;
        if net.objects[o.0 as usize].parent.is_some() {
            continue;
        }
        let rect = frame.rect.union(frame.title);
        let new = objects.iter().position(|&x| x == o);
        let at = new.map_or(rect.center(), |i| centers[i]);
        items.push((at[axis], rect, diagram::nodes_within(net, o), Some(o)));
    }
    for n in diagram::nodes(net).filter(|n| n.object(net).is_none()) {
        let door = doors.iter().find(|(p, _)| n == Node::Place(*p));
        let at = door.map_or(n.position(net), |d| d.1);
        items.push((at[axis], n.shape(net).bounds(), vec![n], None));
    }
    items.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut far = 0.0_f32;
    let mut placed: Vec<(Rect, bool)> = Vec::new();
    for (_, rect, nodes, object) in items {
        let cross = 1 - axis;
        for (other, framed) in &placed {
            let beside = rect.min[cross] < other.max[cross] + GAP / 2.0
                && other.min[cross] < rect.max[cross] + GAP / 2.0;
            // Nodes outside objects lie as the user put them.
            if beside && (*framed || object.is_some()) {
                far = far.max(other.max[axis] + GAP - rect.min[axis]);
            }
        }
        far = (far / diagram::FRAME_GRID).ceil() * diagram::FRAME_GRID;
        let mut by = Vec2::ZERO;
        by[axis] = far;
        for n in nodes {
            let at = n.position(net) + by;
            n.set_position(net, at);
        }
        if let Some(offset) = object.and_then(|o| net.objects[o.0 as usize].folded_offset.as_mut())
        {
            // Its box stays where it is in the folded view.
            offset[axis] -= far;
        }
        placed.push((rect.translate(by), object.is_some()));
    }
}

/// Draws the inputs of `template` beside its own nodes: each on the side of the transition it is
/// joined to where, over all the parts, its place lies (`ways`). At the place itself the frame
/// would reach over all that is between.
fn draw_inputs_near(
    template: &mut petri_core::Template,
    links: &[Link],
    (transition_roles, place_roles): (&[u32], &[u32]),
    outside: &[bool],
    ways: &[Vec2],
) {
    const AWAY: f32 = 100.0;
    const APART: f32 = 80.0;
    let net = &mut template.net;
    let input = |p: &petri_core::Place| {
        let i = place_roles.iter().position(|r| p.role == Some(*r));
        i.is_some_and(|i| outside[i])
    };
    let mut own = Rect::NOTHING;
    for t in &net.transitions {
        own.extend_with(t.position.into());
    }
    let mut taken: Vec<Pos2> = net.transitions.iter().map(|t| t.position.into()).collect();
    for p in net.places.iter().filter(|p| !input(p)) {
        own.extend_with(p.position.into());
        taken.push(p.position.into());
    }
    for (i, way) in ways.iter().enumerate().filter(|(i, _)| outside[*i]) {
        let Some(link) = links.iter().find(|l| l.place == i) else {
            continue;
        };
        let role = Some(transition_roles[link.transition]);
        let Some(t) = net.transitions.iter().find(|t| t.role == role) else {
            continue;
        };
        let t = Pos2::from(t.position);
        let sideways = way.x.abs() >= way.y.abs();
        let start = match (sideways, way.x < 0.0, way.y < 0.0) {
            (true, true, _) => Pos2::new(own.min.x - AWAY, t.y),
            (true, false, _) => Pos2::new(own.max.x + AWAY, t.y),
            (false, _, true) => Pos2::new(t.x, own.min.y - AWAY),
            (false, _, false) => Pos2::new(t.x, own.max.y + AWAY),
        };
        let along = if sideways {
            Vec2::new(0.0, APART)
        } else {
            Vec2::new(APART, 0.0)
        };
        // The nearest free spot along that side.
        let at = (0..64_u8)
            .map(|k| {
                let steps = f32::from(k.div_ceil(2));
                start + along * if k % 2 == 1 { steps } else { -steps }
            })
            .find(|at| taken.iter().all(|o| o.distance(*at) > APART - 1.0))
            .unwrap_or(start);
        taken.push(at);
        let role = Some(place_roles[i]);
        for p in net.places.iter_mut().filter(|p| p.role == role) {
            p.position = at.into();
        }
    }
}

/// An arc by what stays when its place is replaced by a reference to it.
type ArcKey = (TransitionId, PlaceId, bool, String);

fn arc_key(net: &Net, a: &petri_core::Arc) -> ArcKey {
    (
        a.transition,
        net.resolve(a.place),
        a.direction == Direction::Input,
        a.kind.clone(),
    )
}

/// Makes the parts with a tick instances of a new template called `name`, in the view of the
/// objects (added if the net has none). The net works as before. Returns the objects, in the
/// order of the parts.
pub(crate) fn convert(net: &mut Net, found: &Found, ticks: &[bool], name: &str) -> Vec<ObjectId> {
    crate::views::add(net, View::Objects);
    let parts: Vec<&Part> = found.ticked(ticks).map(|(_, p)| p).collect();
    let sample = &found.parts[found.sample];
    let at_sample = parts.iter().position(|p| *p == sample).unwrap_or(0);
    let (own, homes) = found.homes(net, &parts);
    let varying = found.varying(net, ticks);
    let values: Vec<_> = parts.iter().map(|part| found.values(net, part)).collect();
    let starts: Vec<Pos2> = (parts.iter())
        .map(|part| Node::Transition(part.transitions[0]).position(net))
        .collect();
    let centers: Vec<Pos2> = parts.iter().map(|part| part.center(net)).collect();
    let ways = found.ways(net, &parts);
    let tokens: Vec<(u64, Option<String>)> = (sample.places.iter())
        .map(|p| &net.places[p.0 as usize])
        .map(|p| (p.initial_tokens, p.tokens_symbol.clone()))
        .collect();
    let names: Vec<Vec<String>> = std::iter::once(&sample)
        .chain(&parts)
        .map(|part| {
            part.nodes()
                .map(|n| match n {
                    Node::Transition(t) => net.transitions[t.0 as usize].name.clone(),
                    Node::Place(p) => net.place_name(p).to_owned(),
                })
                .collect()
        })
        .collect();
    let bends: HashMap<ArcKey, Option<Vec<[f32; 2]>>> = (net.arcs.iter())
        .map(|a| (arc_key(net, a), a.bends.net.clone()))
        .collect();

    // Reference places outside objects give way to the ones the objects get.
    let inside: HashSet<TransitionId> = (parts.iter())
        .flat_map(|p| p.transitions.iter().copied())
        .collect();
    let mut left: HashSet<PlaceId> = HashSet::new();
    for i in 0..net.arcs.len() {
        let place = net.arcs[i].place;
        if inside.contains(&net.arcs[i].transition) && net.resolve(place) != place {
            net.arcs[i].place = net.resolve(place);
            left.insert(place);
        }
    }

    let doors = open_doors(net, &parts, &homes, &inside);
    // The places of each object: those that lie in it, and references to the others.
    let places: Vec<Vec<PlaceId>> = (parts.iter().zip(&homes))
        .map(|(part, home)| {
            (part.places.iter().zip(home))
                .map(|(&p, &home)| {
                    if home {
                        return p;
                    }
                    let position = net.places[p.0 as usize].position;
                    let r = refer(net, p, None, position);
                    for a in &mut net.arcs {
                        if a.place == p && part.transitions.contains(&a.transition) {
                            a.place = r;
                        }
                    }
                    r
                })
                .collect()
        })
        .collect();

    let mine = &places[at_sample];
    let nodes: Vec<Node> = (sample.transitions.iter().map(|&t| Node::Transition(t)))
        .chain(mine.iter().map(|&p| Node::Place(p)))
        .collect();
    let first = diagram::make_object(net, &nodes);
    let name = templates::template_name(net, name);
    net.objects[first.0 as usize].name.clone_from(&name);
    let Some((index, _)) = templates::from_object(net, first) else {
        return Vec::new();
    };

    // The roles the template gave the sample's nodes, in their order.
    let transition_roles: Vec<u32> = (sample.transitions.iter())
        .map(|t| net.transitions[t.0 as usize].role.unwrap_or_default())
        .collect();
    let place_roles: Vec<u32> = (mine.iter())
        .map(|p| net.places[p.0 as usize].role.unwrap_or_default())
        .collect();
    let outside: Vec<bool> = own.iter().map(|own| !own).collect();

    let template = &mut net.templates[index];
    let common = common_names(&names);
    for (role, name) in transition_roles.iter().zip(&common) {
        for t in &mut template.net.transitions {
            if t.role == Some(*role) {
                t.name.clone_from(name);
            }
        }
    }
    let place_names = &common[transition_roles.len()..];
    for (i, role) in place_roles.iter().enumerate() {
        for p in template
            .net
            .places
            .iter_mut()
            .filter(|p| p.role == Some(*role))
        {
            p.name.clone_from(&place_names[i]);
            (p.initial_tokens, p.tokens_symbol) = tokens[i].clone();
        }
        // One that lies in some of the objects only is an input: in those, joined to nothing.
        if !own[i] && !template.inputs.contains(role) {
            template.inputs.push(*role);
        }
    }
    templates::tidy_template(template);
    draw_inputs_near(
        template,
        &found.arcs,
        (&transition_roles, &place_roles),
        &outside,
        &ways,
    );
    let from_start = {
        let start = (template.net.transitions.iter())
            .find(|t| t.role == transition_roles.first().copied())
            .map_or(Pos2::ZERO, |t| Pos2::from(t.position));
        templates::pattern_center(&template.net) - start
    };
    let parameters: Vec<(Field, String)> = (varying.into_iter())
        .filter_map(|field| {
            let target = match field {
                Field::Delay(i) => ParameterTarget::Delay {
                    transition: transition_roles[i],
                },
                Field::Priority(i) => ParameterTarget::Priority {
                    transition: transition_roles[i],
                },
                Field::Channels(i) => ParameterTarget::Channels {
                    transition: transition_roles[i],
                },
                Field::Tokens(i) => ParameterTarget::Tokens {
                    place: place_roles[i],
                },
                Field::Weight(i) => ParameterTarget::Weight {
                    place: place_roles[found.arcs[i].place],
                    transition: transition_roles[found.arcs[i].transition],
                    direction: found.arcs[i].direction,
                },
            };
            templates::set_parameter(template, target, &[], true);
            let i = templates::parameter_for(template, target, &[])?;
            Some((field, template.parameters[i].name.clone()))
        })
        .collect();

    // Their names are numbered in the order they lie.
    net.objects[first.0 as usize].name.clear();
    let mut objects = Vec::new();
    for (((part, places), start), values) in (parts.iter().zip(&places)).zip(starts).zip(values) {
        let center = start + from_start;
        let number = diagram::unique_name(
            &format!("{name} "),
            net.objects.iter().map(|o| o.name.as_str()),
        );
        let object = if *part == sample {
            net.objects[first.0 as usize].name = number;
            first
        } else {
            let object = net.add_object(number, 0);
            net.objects[object.0 as usize].template = Some(name.clone());
            for (&t, &role) in part.transitions.iter().zip(&transition_roles) {
                let t = &mut net.transitions[t.0 as usize];
                (t.object, t.role) = (Some(object), Some(role));
            }
            for (&p, &role) in places.iter().zip(&place_roles) {
                let p = &mut net.places[p.0 as usize];
                (p.object, p.role) = (Some(object), Some(role));
            }
            object
        };
        net.objects[object.0 as usize].values = (values.into_iter())
            .filter_map(|(field, value)| {
                let (_, name) = parameters.iter().find(|(f, _)| *f == field)?;
                Some((name.clone(), value))
            })
            .collect();
        templates::derive(net, object, Some(center));
        objects.push(object);
    }

    // The lines of the net keep their bends there.
    for i in 0..net.arcs.len() {
        if let Some(old) = bends.get(&arc_key(net, &net.arcs[i])) {
            net.arcs[i].bends.net.clone_from(old);
        }
    }
    make_way(net, &objects, &centers, &doors);
    let left: Vec<PlaceId> = (left.into_iter())
        .filter(|&p| {
            net.places[p.0 as usize].object.is_none() && net.arcs.iter().all(|a| a.place != p)
        })
        .collect();
    net.remove_places(&left);
    crate::views::settle(net, &objects);
    if !net.views_made().contains(&View::Folded) {
        // That view starts from this one when it is made.
        for object in &mut net.objects {
            object.folded_offset = None;
        }
    }
    objects
}

#[cfg(test)]
pub(crate) mod tests {
    use petri_core::{Arc, ArcKindRegistry, Delay};

    use super::*;

    fn arc(net: &mut Net, p: PlaceId, t: TransitionId, direction: Direction) {
        net.arcs.push(Arc {
            place: p,
            transition: t,
            direction,
            weight: 1,
            kind: "standard".to_owned(),
            weight_symbol: None,
            bends: petri_core::ArcBends::default(),
            color: None,
            order: 0,
        });
    }

    /// Arrivals into one queue, `n` cashiers taking from it, each with its own free place, delay
    /// and number of clerks, all putting into Done.
    pub(crate) fn shop(n: usize) -> Net {
        let mut net = Net::new("Shop");
        let source = net.add_place("Source", 1);
        let queue = net.add_place("Queue", 0);
        let done = net.add_place("Done", 0);
        let arrive = net.add_transition("Arrive", 0);
        net.transitions[0].delay = Delay::Exponential { mean: 1.0 };
        net.places[queue.0 as usize].position = [300.0, 200.0];
        net.places[done.0 as usize].position = [700.0, 200.0];
        net.transitions[0].position = [150.0, 200.0];
        arc(&mut net, source, arrive, Direction::Input);
        arc(&mut net, source, arrive, Direction::Output);
        arc(&mut net, queue, arrive, Direction::Output);
        for i in 0..n {
            #[allow(clippy::cast_precision_loss)]
            let (k, y) = (i as f64 + 1.0, i as f32 * 150.0);
            let free = net.add_place(format!("Free {}", i + 1), i as u64 + 1);
            let serve = net.add_transition(format!("Serve {}", i + 1), 0);
            net.transitions[serve.0 as usize].delay = Delay::Exponential { mean: k };
            net.transitions[serve.0 as usize].position = [500.0, y];
            net.places[free.0 as usize].position = [500.0, y + 70.0];
            arc(&mut net, queue, serve, Direction::Input);
            arc(&mut net, free, serve, Direction::Input);
            arc(&mut net, free, serve, Direction::Output);
            arc(&mut net, done, serve, Direction::Output);
        }
        net.views = vec![View::Net];
        net.view = View::Net;
        net
    }

    pub(crate) fn cashier(net: &Net, i: usize) -> Vec<Node> {
        let name = |p: &str| format!("{p} {i}");
        let t = net.transitions.iter().position(|t| t.name == name("Serve"));
        let p = net.places.iter().position(|p| p.name == name("Free"));
        vec![
            Node::Transition(diagram::transition_id(t.unwrap())),
            Node::Place(diagram::place_id(p.unwrap())),
        ]
    }

    /// Every arc between real places, and every number: what the net does.
    pub(crate) fn meaning(net: &Net) -> (Vec<String>, Vec<String>) {
        let mut arcs: Vec<String> = net
            .arcs
            .iter()
            .map(|a| {
                let p = net.resolve(a.place);
                format!(
                    "{p:?} {:?} {:?} {} {}",
                    a.transition, a.direction, a.kind, a.weight
                )
            })
            .collect();
        arcs.sort();
        let numbers = (net.transitions.iter())
            .map(|t| format!("{:?} {} {:?}", t.delay, t.priority, t.channels))
            .chain(
                (net.places.iter().filter(|p| p.reference.is_none()))
                    .map(|p| p.initial_tokens.to_string()),
            )
            .collect();
        (arcs, numbers)
    }

    #[test]
    fn equal_parts_are_found_whatever_their_numbers() {
        let net = shop(3);
        let found = find(&net, &cashier(&net, 2)).unwrap();
        assert_eq!(found.parts.len(), 3);
        assert_eq!(found.sample, 1, "in the order they lie");
        let ticks = [true; 3];
        // Queue and Done were not selected; each cashier has its own Free.
        assert_eq!(found.outside().iter().filter(|o| **o).count(), 2);
        assert_eq!(
            found.varying_names(&net, &ticks),
            ["Serve: delay", "Free: tokens"]
        );
        // The arrivals have another shape.
        let arrive = [Node::Transition(TransitionId(0)), Node::Place(PlaceId(0))];
        assert_eq!(find(&net, &arrive).unwrap().parts.len(), 1);
    }

    #[test]
    fn another_kind_direction_or_probability_is_another_part() {
        for change in 0..3 {
            let mut net = shop(2);
            let last = net.arcs.len() - 1;
            match change {
                0 => net.arcs[last - 3].kind = "information".to_owned(),
                1 => net.arcs[last].direction = Direction::Input,
                _ => net.transitions[2].probability = 0.5,
            }
            let found = find(&net, &cashier(&net, 1)).unwrap();
            assert_eq!(found.parts.len(), 1, "{change}");
        }
    }

    #[test]
    fn what_is_no_sample_is_said() {
        let mut net = shop(2);
        let queue = [Node::Place(PlaceId(1))];
        assert_eq!(find(&net, &queue), Err(Problem::NoTransitions));
        let far = [cashier(&net, 1), vec![Node::Place(PlaceId(0))]].concat();
        assert_eq!(find(&net, &far), Err(Problem::Apart));
        let mine = cashier(&net, 1);
        diagram::make_object(&mut net, &mine);
        assert_eq!(find(&net, &mine), Err(Problem::InObject));
        // Those in an object already are not found again.
        assert_eq!(find(&net, &cashier(&net, 2)).unwrap().parts.len(), 1);
    }

    #[test]
    fn objects_made_of_repeats_keep_the_net_as_it_was() {
        let before = shop(3);
        let mut net = before.clone();
        net.arcs[3].bends.net = Some(vec![[400.0, 50.0]]);
        let found = find(&net, &cashier(&net, 2)).unwrap();
        let objects = convert(&mut net, &found, &[true; 3], "Cashier");

        assert_eq!(meaning(&net), meaning(&before));
        let names: Vec<&str> = net.objects.iter().map(|o| o.name.as_str()).collect();
        assert_eq!(objects.len(), 3);
        for name in ["Cashier 1", "Cashier 2", "Cashier 3"] {
            assert!(names.contains(&name), "{names:?}");
        }
        assert_eq!(net.templates.len(), 1);
        assert_eq!(net.templates[0].name, "Cashier");
        assert_eq!(net.templates[0].parameters.len(), 2);
        assert_eq!(net.templates[0].inputs.len(), 2);
        let registry = ArcKindRegistry::with_builtins();
        assert_eq!(net.validate(&registry), before.validate(&registry));
        // Each is an object of its own, called without the numbers.
        for &o in &objects {
            let nodes = diagram::object_nodes(&net, o);
            assert_eq!(nodes.len(), 4);
            let registry = ArcKindRegistry::with_builtins();
            assert!(diagram::unfinished(&net, &registry, &nodes).is_empty());
        }
        assert_eq!(net.transitions[1].name, "Serve");
        // No arc goes from an object to another's place.
        for a in &net.arcs {
            assert_eq!(
                net.places[a.place.0 as usize].object,
                net.transitions[a.transition.0 as usize].object
            );
        }
        // The template says just what is there.
        let mut again = net.clone();
        assert!(templates::derive_all(&mut again).is_empty());
        assert_eq!(meaning(&again), meaning(&net));
        // The drawing of the net is as it was.
        crate::views::show(&mut net, View::Net);
        for n in diagram::nodes(&before) {
            assert_eq!(n.position(&net), n.position(&before));
        }
        assert!(
            net.arcs
                .iter()
                .any(|a| a.bends.net == Some(vec![[400.0, 50.0]]))
        );
    }

    #[test]
    fn the_frame_of_a_part_holds_its_names() {
        let net = shop(2);
        let found = find(&net, &cashier(&net, 1)).unwrap();
        let labels =
            crate::labels::place(&net, &diagram::arc_paths(&net), |_| Vec2::new(80.0, 16.0));
        let outside = found.outside();
        for part in &found.parts {
            let bounds = part.bounds(&net, &outside, &labels);
            let own = part.places.iter().zip(&outside).filter(|(_, o)| !**o);
            for n in (part.transitions.iter().map(|&t| Node::Transition(t)))
                .chain(own.map(|(&p, _)| Node::Place(p)))
            {
                let label = labels.iter().find(|l| l.node == n).unwrap();
                assert!(bounds.contains_rect(label.rect));
            }
        }
    }

    #[test]
    fn a_part_without_a_tick_stays_in_the_net() {
        let before = shop(3);
        let mut net = before.clone();
        let found = find(&net, &cashier(&net, 1)).unwrap();
        let objects = convert(&mut net, &found, &[true, false, true], "Cashier");
        assert_eq!(objects.len(), 2);
        assert_eq!(meaning(&net), meaning(&before));
        let loose = net.transitions.iter().filter(|t| t.object.is_none());
        assert_eq!(loose.count(), 2);
    }

    /// Arrivals into a line of `n` machines, the place between two the output of one and the
    /// input of the next, each with its own free place.
    fn line(n: u16) -> Net {
        let mut net = Net::new("Line");
        let source = net.add_place("P0", 1);
        let arrive = net.add_transition("T0", 0);
        let mut last = net.add_place("P1", 5);
        net.transitions[0].position[0] = 100.0;
        net.places[1].position[0] = 200.0;
        arc(&mut net, source, arrive, Direction::Input);
        arc(&mut net, source, arrive, Direction::Output);
        arc(&mut net, last, arrive, Direction::Output);
        for i in 1..=n {
            let x = f32::from(i) * 200.0;
            let t = net.add_transition(format!("T{i}"), i64::from(i));
            let free = net.add_place(format!("F{i}"), u64::from(i));
            let next = net.add_place(format!("P{}", i + 1), 0);
            net.transitions[t.0 as usize].position[0] = x + 100.0;
            net.places[next.0 as usize].position[0] = x + 200.0;
            net.places[free.0 as usize].position =
                [x + 100.0, if i % 2 == 0 { 120.0 } else { -120.0 }];
            arc(&mut net, last, t, Direction::Input);
            arc(&mut net, free, t, Direction::Input);
            arc(&mut net, free, t, Direction::Output);
            arc(&mut net, next, t, Direction::Output);
            last = next;
        }
        net.views = vec![View::Net];
        net.view = View::Net;
        net
    }

    /// All that is selected goes into the object: a place in two of them lies in the one it is
    /// taken from, and the other has a reference to it.
    #[test]
    fn parts_in_a_chain_take_the_places_between_them() {
        let before = line(3);
        for first in 0..3_u32 {
            let t = TransitionId(first + 1);
            let mut nodes = vec![Node::Transition(t)];
            for a in before.arcs.iter().filter(|a| a.transition == t) {
                if !nodes.contains(&Node::Place(a.place)) {
                    nodes.push(Node::Place(a.place));
                }
            }
            let found = find(&before, &nodes).unwrap();
            assert_eq!(found.parts.len(), 3);
            assert!(found.shares(&before, &[true; 3]));
            let mut net = before.clone();
            let objects = convert(&mut net, &found, &[true; 3], "Machine");
            assert_eq!(meaning(&net), meaning(&before));
            assert_eq!(net.templates[0].inputs.len(), 1, "the output");
            // Nothing is left outside but the arrivals, with a reference to the first queue.
            let loose: Vec<_> = net.places.iter().filter(|p| p.object.is_none()).collect();
            assert_eq!(loose.len(), 2);
            assert_eq!(loose[1].reference, Some(PlaceId(1)));
            for (i, &o) in objects.iter().enumerate() {
                let mine = net.places.iter().filter(|p| p.object == Some(o));
                let own = mine.clone().filter(|p| p.reference.is_none()).count();
                assert_eq!(mine.count(), 3);
                assert_eq!(own, if i == 2 { 3 } else { 2 });
            }
            for a in &net.arcs {
                assert_eq!(
                    net.places[a.place.0 as usize].object,
                    net.transitions[a.transition.0 as usize].object
                );
            }
            // The template says just what is there, and the frames lie in a row.
            let mut again = net.clone();
            assert!(templates::derive_all(&mut again).is_empty());
            assert_eq!(meaning(&again), meaning(&net));
            assert!(crate::views::overlaps(&net).is_empty());
            let y = |i: u32| net.transitions[i as usize].position[1];
            assert!((1..4).all(|i| (y(i) - y(0)).abs() < 0.1));
        }
    }

    /// A queue of several, selected, lies in the first of them.
    #[test]
    fn a_place_all_parts_share_lies_in_one_of_them() {
        let before = shop(3);
        let nodes = [
            cashier(&before, 2),
            vec![Node::Place(PlaceId(1)), Node::Place(PlaceId(2))],
        ]
        .concat();
        let found = find(&before, &nodes).unwrap();
        assert_eq!(found.parts.len(), 3);
        let mut net = before.clone();
        let objects = convert(&mut net, &found, &[true; 3], "Cashier");
        assert_eq!(meaning(&net), meaning(&before));
        let home = |p: usize| net.places[p].object;
        assert_eq!((home(1), home(2)), (Some(objects[0]), Some(objects[0])));
        let to_queue = |p: &&petri_core::Place| p.reference == Some(PlaceId(1));
        // Two cashiers and the arrivals.
        assert_eq!(net.places.iter().filter(to_queue).count(), 3);
        assert!(crate::views::overlaps(&net).is_empty());
        let mut again = net.clone();
        assert!(templates::derive_all(&mut again).is_empty());
        assert_eq!(meaning(&again), meaning(&net));
    }

    /// Two branches alike but for their delays: each is paired with its like.
    #[test]
    fn of_several_ways_the_one_with_equal_numbers_is_taken() {
        let mut net = Net::new("Pairs");
        for swapped in [false, true] {
            let start = net.add_place("Start", 1);
            let end = net.add_place("End", 0);
            for fast in [!swapped, swapped] {
                let t = net.add_transition("Way", 0);
                let value = if fast { 1.0 } else { 9.0 };
                net.transitions[t.0 as usize].delay = Delay::Constant { value };
                arc(&mut net, start, t, Direction::Input);
                arc(&mut net, end, t, Direction::Output);
            }
        }
        let nodes = [
            Node::Transition(TransitionId(0)),
            Node::Transition(TransitionId(1)),
            Node::Place(PlaceId(0)),
            Node::Place(PlaceId(1)),
        ];
        let found = find(&net, &nodes).unwrap();
        assert_eq!(found.parts.len(), 2);
        assert!(found.varying_names(&net, &[true; 2]).is_empty());
    }

    /// Weights and priorities differ; the arcs went through a loose reference place.
    #[test]
    fn weights_are_values_and_loose_references_go() {
        let mut before = shop(2);
        before.transitions[2].priority = 4;
        let n = before.arcs.len();
        before.arcs[n - 1].weight = 3;
        let reference = diagram::add_reference(&mut before, PlaceId(1), None);
        before.arcs[n - 4].place = reference;
        let found = find(&before, &cashier(&before, 1)).unwrap();
        assert_eq!(found.parts.len(), 2);
        let mut net = before.clone();
        convert(&mut net, &found, &[true; 2], "Cashier");
        assert_eq!(meaning(&net), meaning(&before));
        assert_eq!(net.templates[0].parameters.len(), 4);
        assert!(
            (net.places.iter()).all(|p| p.reference.is_none() || p.object.is_some()),
            "the reference nothing uses is gone"
        );
    }

    #[test]
    fn names_lose_their_numbers_only_when_they_stay_apart() {
        let names = |list: &[&[&str]]| -> Vec<String> {
            let all: Vec<Vec<String>> = (list.iter())
                .map(|l| l.iter().map(|s| (*s).to_owned()).collect())
                .collect();
            common_names(&all)
        };
        assert_eq!(names(&[&["Free 1"], &["Free 2"]]), ["Free"]);
        assert_eq!(names(&[&["Free 1"], &["Free 1"]]), ["Free 1"]);
        assert_eq!(names(&[&["P1", "P2"], &["P3", "P4"]]), ["P1", "P2"]);
        assert_eq!(names(&[&["1"], &["2"]]), ["1"]);
        assert_eq!(names(&[&["Buffer"], &["Stock"]]), ["Buffer"]);
    }
}
