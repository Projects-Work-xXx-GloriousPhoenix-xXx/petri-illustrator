//! A net with its counted objects (see [`petri_core::PetriObject::count`]) written out in full.
//!
//! A place belongs to every object it is joined with: the one it lies in, those of its references
//! and those of the transitions its arcs go to. It is copied with the objects around all of them,
//! so a place shared with something outside a counted object is one place for all the copies,
//! whichever side it is drawn on.

mod sample;
pub use sample::write_out_ends;

use std::collections::HashMap;

use petri_core::{Arc, CopyValues, Element, Net, ObjectId, Parameter, PlaceId, TransitionId};

/// The most nodes a net may have once its copies are written out.
pub(crate) const MOST_NODES: usize = 200_000;

/// Which node of the net a run was given each node of the written out net is a copy of. The
/// copies of a node lie one after another, in the order of the nodes.
#[derive(Debug, Clone)]
pub(crate) struct Origins {
    /// For each copy, its node.
    of: Vec<u32>,
    /// For each node, its first copy; and the number of all copies at the end.
    first: Vec<usize>,
    /// For each node, the counted objects it is copied with, outermost first, and their counts.
    around: Vec<Vec<(ObjectId, u32)>>,
}

impl Origins {
    fn new(counts: &[usize], around: Vec<Vec<(ObjectId, u32)>>) -> Self {
        let mut of = Vec::new();
        let mut first = vec![0];
        for (i, &n) in counts.iter().enumerate() {
            of.extend(std::iter::repeat_n(crate::id(i), n));
            first.push(of.len());
        }
        Self { of, first, around }
    }

    pub(crate) fn of(&self, copy: usize) -> usize {
        self.of[copy] as usize
    }

    /// The copies of node `i`; none if there is no such node.
    pub(crate) fn copies(&self, i: usize) -> std::ops::Range<usize> {
        match (self.first.get(i), self.first.get(i + 1)) {
            (Some(&a), Some(&b)) => a..b,
            _ => 0..0,
        }
    }

    /// The copy of node `i` in the copies of the objects around it that `chosen` gives, from 0
    /// (the last one of an object that has fewer).
    pub(crate) fn within(&self, i: usize, chosen: &dyn Fn(ObjectId) -> u32) -> Option<usize> {
        let number = self.around.get(i)?.iter().fold(0, |k, &(o, count)| {
            k * count as usize + chosen(o).min(count - 1) as usize
        });
        self.copies(i).nth(number)
    }

    /// The counted objects node `i` is copied with, outermost first, and their counts.
    pub(crate) fn around(&self, i: usize) -> &[(ObjectId, u32)] {
        &self.around[i]
    }

    /// Which copy of `object`, from 0, copy `k` of node `i` is in.
    fn copy_in(&self, i: usize, mut k: usize, object: ObjectId) -> Option<usize> {
        for &(o, count) in self.around[i].iter().rev() {
            if o == object {
                return Some(k % count as usize);
            }
            k /= count as usize;
        }
        None
    }

    pub(crate) fn len(&self) -> usize {
        self.first.len() - 1
    }

    /// The number of `copy` among those of its node, from 1; `None` for a node of which there
    /// is one.
    pub(crate) fn number(&self, copy: usize) -> Option<u32> {
        let all = self.copies(self.of(copy));
        (all.len() > 1).then(|| crate::id(copy - all.start + 1))
    }
}

/// A net without counts and references, and where its nodes come from.
#[derive(Debug, Clone)]
pub(crate) struct Expanded {
    pub(crate) net: Net,
    pub(crate) places: Origins,
    pub(crate) transitions: Origins,
    /// For each arc, the one it is a copy of.
    pub(crate) arcs: Vec<usize>,
}

/// A net with the copies of its counted objects written out, and for each of its places,
/// transitions and arcs the index of the one it is a copy of; the copies of one lie one after
/// another.
#[derive(Debug, Clone)]
pub struct WrittenOut {
    pub net: Net,
    pub places: Vec<usize>,
    pub transitions: Vec<usize>,
    pub arcs: Vec<usize>,
    /// Of each place, which copy it is, from 0, and how many there are.
    pub place_copies: Vec<(usize, usize)>,
    /// The same of each transition.
    pub transition_copies: Vec<(usize, usize)>,
}

/// Writes out the copies of `net`, which is valid, as a run has them. Reference places stay, empty
/// and without arcs. `None` if it would have more than `most` nodes.
#[must_use]
pub fn write_out(net: &Net, most: usize) -> Option<WrittenOut> {
    let full = expand(net)?;
    if full.net.places.len() + full.net.transitions.len() > most {
        return None;
    }
    let of = |origins: &Origins| origins.of.iter().map(|&i| i as usize).collect();
    let copies = |origins: &Origins| {
        (0..origins.len())
            .flat_map(|i| {
                let of = origins.copies(i).len();
                (0..of).map(move |copy| (copy, of))
            })
            .collect()
    };
    Some(WrittenOut {
        place_copies: copies(&full.places),
        transition_copies: copies(&full.transitions),
        places: of(&full.places),
        transitions: of(&full.transitions),
        arcs: full.arcs,
        net: full.net,
    })
}

/// Writes out the copies of `net`, which is valid. `None` if there would be more than
/// [`MOST_NODES`] nodes. A net without counts keeps its nodes as they are.
pub(crate) fn expand(net: &Net) -> Option<Expanded> {
    // The objects around a node, outermost first.
    let path = |object: Option<ObjectId>| -> Vec<ObjectId> {
        let Some(o) = object else {
            return Vec::new();
        };
        let mut path = net.ancestors(o);
        path.reverse();
        path.push(o);
        path
    };
    let paths: Vec<Vec<ObjectId>> = (0..net.objects.len())
        .map(|i| path(Some(ObjectId(crate::id(i)))))
        .collect();
    let path_of =
        |object: Option<ObjectId>| object.map_or(&[][..], |o| paths[o.0 as usize].as_slice());
    let counted = |path: &[ObjectId]| {
        path.iter().fold(1_usize, |n, o| {
            n.saturating_mul(net.objects[o.0 as usize].count as usize)
        })
    };

    // How many of the objects around each place it is copied with.
    let mut depth: Vec<usize> = net.places.iter().map(|p| path_of(p.object).len()).collect();
    for (place, depth) in net.places.iter().zip(&mut depth) {
        // One for all the copies: copied only with the objects around the counted one.
        if place.shared
            && let Some(counted) = net.counted_around(place.object)
        {
            *depth = net.ancestors(counted).len();
        }
    }
    let mut join = |place: PlaceId, object: Option<ObjectId>| {
        let place = net.resolve(place).0 as usize;
        let common = path_of(net.places[place].object)
            .iter()
            .zip(path_of(object))
            .take_while(|(a, b)| a == b)
            .count();
        depth[place] = depth[place].min(common);
    };
    for p in &net.places {
        if let Some(target) = p.reference {
            join(target, p.object);
        }
    }
    for arc in &net.arcs {
        let object = net.transitions[arc.transition.0 as usize].object;
        join(arc.place, object);
        // Where the copies of the arc go each to a place of its own, each of those is joined.
        for place in net.other_references(arc.place) {
            join(place, object);
        }
    }
    for i in 0..net.places.len() {
        for place in net.other_references(PlaceId(crate::id(i))) {
            join(place, net.places[i].object);
        }
    }

    let place_counts: Vec<usize> = (net.places.iter().zip(&depth))
        .map(|(p, &depth)| match p.reference {
            Some(_) => 1,
            None => counted(&path_of(p.object)[..depth]),
        })
        .collect();
    let transition_counts: Vec<usize> = (net.transitions.iter())
        .map(|t| counted(path_of(t.object)))
        .collect();
    let nodes = (place_counts.iter().chain(&transition_counts))
        .fold(0_usize, |sum, &n| sum.saturating_add(n));
    // The nodes drawn are the user's own, however many.
    if nodes > MOST_NODES.max(net.places.len() + net.transitions.len()) {
        return None;
    }
    let counted_in = |path: &[ObjectId]| -> Vec<(ObjectId, u32)> {
        path.iter()
            .map(|&o| (o, net.objects[o.0 as usize].count))
            .filter(|&(_, count)| count > 1)
            .collect()
    };
    let places = Origins::new(
        &place_counts,
        (net.places.iter().zip(&depth))
            .map(|(p, &depth)| match p.reference {
                Some(_) => Vec::new(),
                None => counted_in(&path_of(p.object)[..depth]),
            })
            .collect(),
    );
    let transitions = Origins::new(
        &transition_counts,
        (net.transitions.iter())
            .map(|t| counted_in(path_of(t.object)))
            .collect(),
    );

    // What the copies have of their own, by the element it is of.
    let mut own: HashMap<Element, Vec<(&Parameter, CopyValues)>> = HashMap::new();
    for i in 0..net.objects.len() {
        for (parameter, values) in net.copy_values(ObjectId(crate::id(i))) {
            (own.entry(values.element).or_default()).push((parameter, values));
        }
    }
    // Those of copy `k` of `element`, which is copied as node `i` of `origins` is.
    let own_values = |element: Element, origins: &Origins, i: usize, k: usize| -> Vec<_> {
        (own.get(&element).into_iter().flatten())
            .filter_map(|(parameter, values)| {
                let copy = origins.copy_in(i, k, values.object)?;
                Some((parameter.target, (*values.values.get(copy)?)?))
            })
            .collect()
    };

    let mut full = Net::new(net.name.clone());
    full.objects.clone_from(&net.objects);
    full.colours.clone_from(&net.colours);
    for (copy, &i) in places.of.iter().enumerate() {
        let (i, k) = (i as usize, copy - places.first[i as usize]);
        let mut place = net.places[i].clone();
        place.copy_references.clear();
        place.next_copy = false;
        for (_, value) in own_values(Element::Place(PlaceId(crate::id(i))), &places, i, k) {
            value.set_place(&mut place);
            place.tokens_symbol = None;
        }
        if place.reference.take().is_some() {
            place.initial_tokens = 0;
            place.coloured.clear();
            place.numbers = None;
        }
        full.places.push(place);
    }
    for (copy, &i) in transitions.of.iter().enumerate() {
        let (i, k) = (i as usize, copy - transitions.first[i as usize]);
        let mut transition = net.transitions[i].clone();
        let element = Element::Transition(TransitionId(crate::id(i)));
        for (target, value) in own_values(element, &transitions, i, k) {
            value.set_transition(target, &mut transition);
            transition.symbols = petri_core::TransitionSymbols::default();
        }
        full.transitions.push(transition);
    }
    let mut arcs = Vec::new();
    for (a, arc) in net.arcs.iter().enumerate() {
        let t = arc.transition.0 as usize;
        let from = transitions.copies(t);
        let usual = places.copies(net.resolve_in(arc.place, |_| None).0 as usize);
        let differ = !net.other_references(arc.place).is_empty()
            || (net.places[arc.place.0 as usize].reference)
                .is_some_and(|r| !net.other_references(r).is_empty());
        let next = net.next_copy_of(arc.place);
        for (k, copy) in from.clone().enumerate() {
            let place = if differ {
                net.resolve_in(arc.place, |o| transitions.copy_in(t, k, o))
            } else {
                net.resolve(arc.place)
            };
            let to = if differ {
                places.copies(place.0 as usize)
            } else {
                usual.clone()
            };
            // The place is copied with the outer ones of the objects the transition is copied
            // with, so each copy of it goes with as many copies of the transition, one after
            // another.
            let each = from.len() / to.len().max(1);
            let number = match next {
                // The same place in the copy after this one.
                Some(object) if place == net.resolve(arc.place) => {
                    let around = places.around(place.0 as usize);
                    around.iter().fold(0, |number, &(o, count)| {
                        let mine = transitions.copy_in(t, k, o).unwrap_or(0);
                        let step = usize::from(o == object);
                        number * count as usize + (mine + step) % count as usize
                    })
                }
                _ => k / each.max(1),
            };
            let mut arc = Arc {
                place: PlaceId(crate::id(to.start + number)),
                transition: TransitionId(crate::id(copy)),
                ..arc.clone()
            };
            for (_, value) in own_values(Element::Arc(a), &transitions, t, k) {
                value.set_arc(&mut arc);
                arc.weight_symbol = None;
            }
            full.arcs.push(arc);
            arcs.push(a);
        }
    }
    find_number_sources(net, &mut full, &arcs);
    Some(Expanded {
        net: full,
        places,
        transitions,
        arcs,
    })
}

/// Makes the numbers of tokens in `full`, whose arcs are copies of the `arcs` of `net`, come from
/// the places that each copy of a transition takes tokens from.
fn find_number_sources(net: &Net, full: &mut Net, arcs: &[usize]) {
    use petri_core::NumberSource::Of;
    let chosen = net.arcs.iter().any(|a| matches!(a.number, Some(Of(_))))
        || (net.transitions.iter()).any(|t| t.per_unit.as_ref().is_some_and(|p| p.of.is_some()));
    if !chosen {
        return;
    }
    // For each copy of a transition, the places of the net it takes from, and their copies.
    let mut taken: HashMap<TransitionId, Vec<(PlaceId, PlaceId)>> = HashMap::new();
    for (arc, &a) in full.arcs.iter().zip(arcs) {
        if arc.takes_tokens() {
            let of = net.resolve(net.arcs[a].place);
            taken
                .entry(arc.transition)
                .or_default()
                .push((of, arc.place));
        }
    }
    let find = |t: TransitionId, p: PlaceId| {
        let of = net.resolve(p);
        (taken.get(&t)?.iter()).find_map(|&(place, copy)| (place == of).then_some(copy))
    };
    for arc in &mut full.arcs {
        let t = arc.transition;
        arc.move_number_source(&|p| find(t, p));
    }
    for (i, transition) in full.transitions.iter_mut().enumerate() {
        transition.move_number_source(&|p| find(TransitionId(crate::id(i)), p));
    }
}

#[cfg(test)]
mod tests;
