//! A net with its counted objects (see [`petri_core::PetriObject::count`]) written out in full.
//!
//! A place belongs to every object it is joined with: the one it lies in, those of its references
//! and those of the transitions its arcs go to. It is copied with the objects around all of them,
//! so a place shared with something outside a counted object is one place for all the copies,
//! whichever side it is drawn on.

use petri_core::{Arc, Net, ObjectId, PlaceId, TransitionId};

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
        join(arc.place, net.transitions[arc.transition.0 as usize].object);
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

    let mut full = Net::new(net.name.clone());
    full.objects.clone_from(&net.objects);
    for &i in &places.of {
        let mut place = net.places[i as usize].clone();
        if place.reference.take().is_some() {
            place.initial_tokens = 0;
        }
        full.places.push(place);
    }
    for &i in &transitions.of {
        full.transitions.push(net.transitions[i as usize].clone());
    }
    for arc in &net.arcs {
        let from = transitions.copies(arc.transition.0 as usize);
        let to = places.copies(net.resolve(arc.place).0 as usize);
        // The place is copied with the outer ones of the objects the transition is copied with,
        // so each copy of it goes with as many copies of the transition, one after another.
        let each = from.len() / to.len().max(1);
        for (k, t) in from.enumerate() {
            full.arcs.push(Arc {
                place: PlaceId(crate::id(to.start + k / each.max(1))),
                transition: TransitionId(crate::id(t)),
                ..arc.clone()
            });
        }
    }
    Some(Expanded {
        net: full,
        places,
        transitions,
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
