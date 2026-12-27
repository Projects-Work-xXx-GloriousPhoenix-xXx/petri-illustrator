//! A net with its counted objects (see [`petri_core::PetriObject::count`]) written out in full.
//!
//! A place belongs to every object it is joined with: the one it lies in, those of its references
//! and those of the transitions its arcs go to. It is copied with the objects around all of them,
//! so a place shared with something outside a counted object is one place for all the copies,
//! whichever side it is drawn on.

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
    Some(WrittenOut {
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
        for (_, value) in own_values(Element::Place(PlaceId(crate::id(i))), &places, i, k) {
            value.set_place(&mut place);
            place.tokens_symbol = None;
        }
        if place.reference.take().is_some() {
            place.initial_tokens = 0;
            place.coloured.clear();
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
        for (k, copy) in from.clone().enumerate() {
            let to = if differ {
                let place = net.resolve_in(arc.place, |o| transitions.copy_in(t, k, o));
                places.copies(place.0 as usize)
            } else {
                usual.clone()
            };
            // The place is copied with the outer ones of the objects the transition is copied
            // with, so each copy of it goes with as many copies of the transition, one after
            // another.
            let each = from.len() / to.len().max(1);
            let mut arc = Arc {
                place: PlaceId(crate::id(to.start + k / each.max(1))),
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
    Some(Expanded {
        net: full,
        places,
        transitions,
        arcs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bank ×2 with a cashier ×3 inside: one queue outside, a till of each bank, a token of each
    /// cashier.
    #[test]
    fn a_place_is_copied_with_the_objects_around_all_it_is_joined_with() {
        let mut net = Net::new("n");
        let bank = net.add_object("Bank", 0);
        let cashier = net.add_object("Cashier", 0);
        net.objects[cashier.0 as usize].parent = Some(bank);
        net.objects[bank.0 as usize].count = 2;
        net.objects[cashier.0 as usize].count = 3;
        let queue = net.add_place("Queue", 7);
        let till = net.add_place("Till", 1);
        net.places[till.0 as usize].object = Some(bank);
        let free = net.add_place("Free", 1);
        net.places[free.0 as usize].object = Some(cashier);
        let mut references = Vec::new();
        for place in [queue, till] {
            let r = net.add_place("", 0);
            net.places[r.0 as usize].reference = Some(place);
            net.places[r.0 as usize].object = Some(cashier);
            references.push(r);
        }
        let serve = net.add_transition("Serve", 0);
        net.transitions[serve.0 as usize].object = Some(cashier);
        for place in [references[0], references[1], free] {
            net.add_input(place, serve, 1, "standard");
        }
        net.add_output(serve, free, 1);

        let full = expand(&net).unwrap();
        assert_eq!(full.places.first, [0, 1, 3, 9, 10, 11]);
        assert_eq!(full.transitions.first, [0, 6]);
        assert_eq!(full.net.arcs.len(), 4 * 6);
        let places_of = |t: u32| -> Vec<u32> {
            (full.net.arcs.iter())
                .filter(|a| a.transition.0 == t)
                .map(|a| a.place.0)
                .collect()
        };
        assert_eq!(places_of(0), [0, 1, 3, 3]);
        assert_eq!(places_of(2), [0, 1, 5, 5]);
        assert_eq!(places_of(3), [0, 2, 6, 6]);
        assert_eq!(places_of(5), [0, 2, 8, 8]);
        assert_eq!(full.transitions.number(4), Some(5));
        assert_eq!(full.places.number(0), None);
        // The third cashier of the second bank, that bank's till, and the one queue.
        let chosen = |o: ObjectId| if o == bank { 1 } else { 2 };
        assert_eq!(full.transitions.within(0, &chosen), Some(5));
        assert_eq!(full.places.within(2, &chosen), Some(8));
        assert_eq!(full.places.within(1, &chosen), Some(2));
        assert_eq!(full.places.within(0, &chosen), Some(0));
        assert_eq!(full.transitions.within(0, &|_| 99), Some(5));

        // The same model with the shared places drawn inside the objects that use them.
        net.objects[bank.0 as usize].count = u32::MAX;
        assert!(expand(&net).is_none());
    }

    /// Desk ×3 inside a bank ×2: each desk serves at its own speed, takes from the one queue and
    /// puts into a tray of its own, one of the bank's or one outside it.
    #[test]
    fn copies_have_values_and_links_of_their_own() {
        use petri_core::{Delay, ParameterTarget, ParameterValue, Template};
        let mut net = Net::new("n");
        let bank = net.add_object("Bank", 0);
        let desk = net.add_object("Desk", 0);
        net.objects[desk.0 as usize].parent = Some(bank);
        net.objects[bank.0 as usize].count = 2;
        net.objects[desk.0 as usize].count = 3;
        let [queue, north, south] = ["Queue", "North", "South"].map(|n| net.add_place(n, 0));
        net.places[south.0 as usize].object = Some(bank);
        let free = net.add_place("Free", 1);
        let input = net.add_place("", 0);
        let output = net.add_place("", 0);
        for (role, p) in [(0, free), (1, input), (2, output)] {
            net.places[p.0 as usize].object = Some(desk);
            net.places[p.0 as usize].role = Some(role);
        }
        net.places[input.0 as usize].reference = Some(queue);
        net.places[output.0 as usize].reference = Some(north);
        // A place inside the desk itself is no place to link its copies to.
        net.places[output.0 as usize].copy_references = vec![None, Some(south), Some(free)];
        let serve = net.add_transition("Serve", 0);
        net.transitions[serve.0 as usize].object = Some(desk);
        net.transitions[serve.0 as usize].role = Some(3);
        net.add_input(input, serve, 1, "standard");
        net.add_input(free, serve, 1, "standard");
        net.add_output(serve, output, 1);
        let parameter = |name: &str, target| petri_core::Parameter {
            name: name.to_owned(),
            target,
            objects: Vec::new(),
        };
        net.templates.push(Template {
            name: "Desk".to_owned(),
            parameters: vec![
                parameter("t", ParameterTarget::Delay { transition: 3 }),
                parameter("free", ParameterTarget::Tokens { place: 0 }),
                parameter(
                    "out",
                    ParameterTarget::Weight {
                        place: 2,
                        transition: 3,
                        direction: petri_core::Direction::Output,
                    },
                ),
            ],
            ..Template::default()
        });
        let own = |name: &str, value| (name.to_owned(), value);
        let o = &mut net.objects[desk.0 as usize];
        o.template = Some("Desk".to_owned());
        let slow = Delay::Constant { value: 5.0 };
        o.copies = vec![
            [own("t", ParameterValue::Delay(slow.clone()))].into(),
            [own("free", ParameterValue::Tokens(4))].into(),
            [own("out", ParameterValue::Number(7))].into(),
            // Past the count: not used.
            [own("free", ParameterValue::Tokens(9))].into(),
        ];
        let registry = petri_core::ArcKindRegistry::with_builtins();
        net.validate(&registry).unwrap();

        let full = expand(&net).unwrap();
        // One queue and one North, two Souths, six desks.
        let all = |p: PlaceId| full.places.copies(p.0 as usize);
        assert_eq!([queue, north, south].map(|p| all(p).len()), [1, 1, 2]);
        let slow_ones: Vec<bool> = (full.net.transitions.iter())
            .map(|t| t.delay == slow)
            .collect();
        assert_eq!(slow_ones, [true, false, false, true, false, false]);
        let tokens: Vec<u64> = (all(free))
            .map(|p| full.net.places[p].initial_tokens)
            .collect();
        assert_eq!(tokens, [1, 4, 1, 1, 4, 1]);
        let out: Vec<(usize, i64)> = (full.net.arcs.iter())
            .filter(|a| a.direction == petri_core::Direction::Output)
            .map(|a| (a.place.0 as usize, a.weight))
            .collect();
        let (n, s) = (all(north).start, all(south).start);
        assert_eq!(out, [(n, 1), (s, 1), (n, 7), (n, 1), (s + 1, 1), (n, 7)]);
        full.net.validate(&registry).unwrap();

        net.objects[desk.0 as usize].copies[0].insert("out".to_owned(), ParameterValue::Number(-1));
        assert!(net.validate(&registry).is_err());
        // As one object it has what it has by itself.
        net.objects[desk.0 as usize].count = 1;
        net.validate(&registry).unwrap();
        let one = expand(&net).unwrap();
        assert!(one.net.transitions.iter().all(|t| t.delay != slow));
    }

    /// A buffer drawn in a port ×4 as one for all the copies: as a place outside it would be,
    /// also when the ports are in a node ×2, which has a buffer of its own in each copy.
    #[test]
    fn a_shared_place_is_one_for_all_the_copies() {
        let mut net = Net::new("n");
        let node = net.add_object("Node", 0);
        let port = net.add_object("Port", 0);
        net.objects[port.0 as usize].parent = Some(node);
        net.objects[port.0 as usize].count = 4;
        let ready = net.add_place("Ready", 1);
        let buffer = net.add_place("Buffer", 3);
        let send = net.add_transition("Send", 0);
        for p in [ready, buffer] {
            net.places[p.0 as usize].object = Some(port);
        }
        net.transitions[send.0 as usize].object = Some(port);
        net.add_input(ready, send, 1, "standard");
        net.add_input(buffer, send, 1, "standard");
        net.add_output(send, buffer, 1);
        let count = |net: &Net, p: PlaceId| expand(net).unwrap().places.copies(p.0 as usize).len();
        assert_eq!(count(&net, buffer), 4);
        net.places[buffer.0 as usize].shared = true;
        assert_eq!((count(&net, ready), count(&net, buffer)), (4, 1));
        net.objects[node.0 as usize].count = 2;
        assert_eq!((count(&net, ready), count(&net, buffer)), (8, 2));
        // The ports of a node take from its own buffer.
        let full = expand(&net).unwrap();
        let first = full.places.copies(buffer.0 as usize).start;
        let from: Vec<usize> = (full.net.arcs.iter())
            .filter(|a| a.direction == petri_core::Direction::Output)
            .map(|a| a.place.0 as usize - first)
            .collect();
        assert_eq!(from, [0, 0, 0, 0, 1, 1, 1, 1]);
    }

    /// A place in the counted object that another object refers to is one for all copies too.
    #[test]
    fn it_does_not_matter_on_which_side_a_shared_place_is_drawn() {
        let mut net = Net::new("n");
        let camera = net.add_object("Camera", 0);
        let server = net.add_object("Server", 0);
        net.objects[camera.0 as usize].count = 200;
        let frames = net.add_place("Frames", 0);
        net.places[frames.0 as usize].object = Some(camera);
        let own = net.add_place("Own", 1);
        net.places[own.0 as usize].object = Some(camera);
        let reference = net.add_place("", 0);
        net.places[reference.0 as usize].reference = Some(frames);
        net.places[reference.0 as usize].object = Some(server);
        let full = expand(&net).unwrap();
        assert_eq!(full.places.copies(0).len(), 1);
        assert_eq!(full.places.copies(1).len(), 200);
    }
}
