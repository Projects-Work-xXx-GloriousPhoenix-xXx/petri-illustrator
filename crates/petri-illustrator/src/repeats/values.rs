//! In what the found parts differ, and the names of the parameters for it.

use super::{Found, Part, base};
use crate::diagram::Node;
use crate::i18n::trf;
use eframe::egui::Vec2;
use petri_core::{Direction, Net, ParameterValue, PlaceId};
use std::collections::HashSet;

impl Found {
    /// Which places of the sample are of the template's own, and which places of each of `parts`
    /// lie in its object; an object has reference places for the others.
    pub(super) fn homes(&self, net: &Net, parts: &[&Part]) -> (Vec<bool>, Vec<Vec<bool>>) {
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
    pub(super) fn values(&self, net: &Net, part: &Part) -> Vec<(Field, ParameterValue)> {
        let mut values = Vec::new();
        for (i, &t) in part.transitions.iter().enumerate() {
            let t = &net.transitions[t.0 as usize];
            values.push((Field::Delay(i), ParameterValue::Delay(t.delay.clone())));
            values.push((Field::Priority(i), ParameterValue::Number(t.priority)));
            values.push((Field::Channels(i), ParameterValue::Channels(t.channels)));
            values.push((
                Field::Probability(i),
                ParameterValue::Probability(t.probability),
            ));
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
    pub(super) fn varying(&self, net: &Net, ticks: &[bool]) -> Vec<Field> {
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
    pub(super) fn ways(&self, net: &Net, parts: &[&Part]) -> Vec<Vec2> {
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
                Field::Probability(i) => trf!("{name}: probability", name = t(i)),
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
pub(super) enum Field {
    Delay(usize),
    Priority(usize),
    Channels(usize),
    Probability(usize),
    Tokens(usize),
    Weight(usize),
}

fn base_name(name: &str) -> String {
    let short = base(name);
    if short.is_empty() { name } else { short }.to_owned()
}

/// The names of the template's nodes, in the order of `names`: where the parts' names differ only
/// by a number at the end, they lose it, unless two nodes would then be called the same.
pub(super) fn common_names(names: &[Vec<String>]) -> Vec<String> {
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
