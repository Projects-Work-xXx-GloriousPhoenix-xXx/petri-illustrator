//! Petri objects: made, joined, taken apart, duplicated.

use super::editing::{extract, free_name, merge, unique_name};
use super::frames::{Frame, member_bounds};
use super::{Node, OUTSIDE, Selection, nodes_within, place_id};
use crate::geometry;
use eframe::egui::{Pos2, Vec2};
use petri_core::{Net, ObjectId, PlaceId};
use std::collections::HashMap;

/// Places that reference places stand for, or one for all the copies of their object, to be
/// marked as shared. The view of the net draws them
/// as any other: it has no objects to share them.
pub(crate) fn shared_places(net: &Net) -> std::collections::HashSet<PlaceId> {
    if net.view == petri_core::View::Net {
        return std::collections::HashSet::new();
    }
    let of_copies = (net.places.iter().enumerate())
        .filter(|(_, p)| p.shared && p.reference.is_none())
        .map(|(i, _)| place_id(i));
    stood_for(net).into_iter().chain(of_copies).collect()
}

/// Places that reference places stand for, in any copy of their objects.
pub(crate) fn stood_for(net: &Net) -> std::collections::HashSet<PlaceId> {
    (net.places.iter())
        .filter_map(|p| p.reference)
        .chain((0..net.places.len()).flat_map(|i| net.other_references(place_id(i))))
        .collect()
}

/// Places linked by a reference: (the reference, the place its line goes to: the one it stands
/// for, or another standing for the same).
pub(crate) fn links(net: &Net) -> impl Iterator<Item = (PlaceId, PlaceId)> + '_ {
    (0..net.places.len())
        .map(place_id)
        .filter_map(|p| Some((p, net.link_end(p)?)))
}

/// The object whose name band (or collapsed box) is at `p`; the topmost one.
pub(crate) fn object_at(frames: &[Frame], p: Pos2) -> Option<ObjectId> {
    frames
        .iter()
        .rev()
        .find(|f| f.title.contains(p))
        .map(|f| f.object)
}

/// Puts `nodes` into a new object and returns it. It lies in the innermost object around all of
/// them, if any.
pub(crate) fn make_object(net: &mut Net, nodes: &[Node]) -> ObjectId {
    group(net, &[], nodes)
}

/// Makes a new object holding `objects` (now inside it) and `nodes` (now its own), and returns
/// it. It lies in the innermost object around all of them, if any. An object among `objects`
/// that would end up inside itself is left where it is.
pub(crate) fn group(net: &mut Net, objects: &[ObjectId], nodes: &[Node]) -> ObjectId {
    // The objects around each item, nearest first.
    let mut chains: Vec<Vec<ObjectId>> = objects.iter().map(|&o| net.ancestors(o)).collect();
    for node in nodes {
        chains.push(match node.object(net) {
            Some(o) => std::iter::once(o).chain(net.ancestors(o)).collect(),
            None => Vec::new(),
        });
    }
    let around = chains.first().and_then(|first| {
        first
            .iter()
            .copied()
            .find(|o| chains.iter().all(|c| c.contains(o)) && !objects.contains(o))
    });
    let name = unique_name("Object", net.objects.iter().map(|o| o.name.as_str()));
    let object = net.add_object(name, 0);
    net.objects[object.0 as usize].parent = around;
    for &o in objects {
        if !net.within(object, o) {
            net.objects[o.0 as usize].parent = Some(object);
        }
    }
    for &node in nodes {
        node.set_object(net, Some(object));
    }
    object
}

/// Adds a reference place for `place` to object `object`, at the right of the object's nodes
/// (or next to the place when outside objects). Returns it.
pub(crate) fn add_reference(net: &mut Net, place: PlaceId, object: Option<ObjectId>) -> PlaceId {
    let place = net.resolve(place);
    let near = match object.and_then(|o| member_bounds(net, o)) {
        Some(bounds) => Pos2::new(bounds.max.x + 60.0, bounds.center().y),
        None => Node::Place(place).position(net) + Vec2::new(60.0, 60.0),
    };
    // No name of its own: it is called as the place it stands for.
    let reference = net.add_place(String::new(), 0);
    let r = &mut net.places[reference.0 as usize];
    r.reference = Some(place);
    r.object = object;
    let at = geometry::snap(near, 10.0);
    r.position = [at.x, at.y];
    reference
}

/// Makes `from`, a place of its own, a reference place standing for `to`, a place of its own in
/// another object: one place, called in each object as before. Its tokens go to `to`, and the
/// reference places that stood for it stand for `to`.
pub(super) fn join(net: &mut Net, from: PlaceId, to: PlaceId) -> Link {
    let (a, b) = (&net.places[from.0 as usize], &net.places[to.0 as usize]);
    if from == to || a.object == b.object {
        return Link::BothReal;
    }
    let marked = |p: &petri_core::Place| p.initial_tokens > 0 || p.tokens_symbol.is_some();
    if marked(a) && marked(b) {
        return Link::BothMarked;
    }
    if marked(a) {
        let (tokens, symbol) = (a.initial_tokens, a.tokens_symbol.clone());
        let b = &mut net.places[to.0 as usize];
        b.initial_tokens = tokens;
        b.tokens_symbol = symbol;
    }
    for place in &mut net.places {
        if place.reference == Some(from) {
            place.reference = Some(to);
            // Its line stays where it went.
            place.line.to = place.line.to.or(Some(from));
        }
        for own in &mut place.copy_references {
            if *own == Some(from) {
                *own = Some(to);
            }
        }
    }
    let same_name = net.places[to.0 as usize].name == net.places[from.0 as usize].name;
    let a = &mut net.places[from.0 as usize];
    a.reference = Some(to);
    a.line = petri_core::LinkLine::default();
    a.initial_tokens = 0;
    a.tokens_symbol = None;
    a.shared = false;
    if same_name {
        a.name.clear();
    }
    Link::Joined {
        reference: from,
        place: to,
    }
}

/// Takes the link of reference place `p` apart: it becomes a place of its own, without tokens,
/// called as it was. The reference places whose lines go to it stand for it from now on, so what
/// was drawn joined with it stays so. The reverse of linking two places.
pub(crate) fn unlink(net: &mut Net, p: PlaceId) {
    let target = net.resolve(p);
    if target == p {
        return;
    }
    let through = |net: &Net, mut at: PlaceId| {
        for _ in 0..net.places.len() {
            match net.link_end(at) {
                Some(next) if next == p => return true,
                Some(next) => at = next,
                None => break,
            }
        }
        false
    };
    let followers: Vec<usize> = (0..net.places.len())
        .filter(|&i| place_id(i) != p && net.resolve(place_id(i)) == target)
        .filter(|&i| through(net, place_id(i)))
        .collect();
    let name = net.place_name(p).to_owned();
    let original = net.places[target.0 as usize].name.clone();
    for i in followers {
        let place = &mut net.places[i];
        // One called as the place it stood for keeps that name.
        if place.name.trim().is_empty() && original != name {
            place.name.clone_from(&original);
        }
        place.reference = Some(p);
        place.line.to = place.line.to.filter(|&to| to != p);
    }
    let place = &mut net.places[p.0 as usize];
    place.reference = None;
    place.copy_references.clear();
    place.next_copy = false;
    place.line = petri_core::LinkLine::default();
    place.name = name;
    place.initial_tokens = 0;
    place.tokens_symbol = None;
    crate::views::part(net, p);
}

/// What drawing a line from one place to another did. Places are linked through reference
/// places, not arcs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Link {
    /// `reference` now stands for `place`.
    Linked { reference: PlaceId, place: PlaceId },
    /// Two places of their own in different objects: the first became a reference place
    /// standing for the second, keeping its name (and giving it its tokens).
    Joined { reference: PlaceId, place: PlaceId },
    /// Two places of their own in one object, or both outside objects: nothing changed.
    BothReal,
    /// Two places of their own that both have tokens: nothing changed.
    BothMarked,
    /// The two were one place already: the line of `reference` now goes to `place`.
    Redrawn { reference: PlaceId, place: PlaceId },
    /// The same place, or joined by a line already.
    Already,
}

/// Links two places by making the reference place among them stand for the other one (for
/// the other's place, if both are references). Two places of their own in different objects
/// become one: `from` a reference place standing for `to`.
pub(crate) fn link(net: &mut Net, from: PlaceId, to: PlaceId) -> Link {
    let is_reference = |p: PlaceId| net.places[p.0 as usize].reference.is_some();
    let (reference, target) = match (is_reference(from), is_reference(to)) {
        (false, false) => return join(net, from, to),
        (true, _) => (from, net.resolve(to)),
        (false, true) => (to, from),
    };
    if reference == target || net.resolve(reference) == target {
        return match net.draw_link(from, to) {
            Some(reference) => Link::Redrawn {
                reference,
                place: net.link_end(reference).unwrap_or(target),
            },
            None => Link::Already,
        };
    }
    // Between two references, to the one the line was drawn to.
    connect_reference(net, reference, if reference == from { to } else { target });
    Link::Linked {
        reference,
        place: target,
    }
}

/// Makes `reference` stand for the place `to` is or stands for, with its line to `to`.
pub(crate) fn connect_reference(net: &mut Net, reference: PlaceId, to: PlaceId) {
    let target = net.resolve(to);
    let place = &mut net.places[reference.0 as usize];
    place.reference = Some(target);
    place.next_copy = false;
    place.line = place
        .line
        .redrawn((to != target && to != reference).then_some(to));
}

/// Makes `reference` stand for place `to` of the same object ×N in the next copy (see
/// [`petri_core::Place::next_copy`]). A place of its own becomes a reference place and gives `to`
/// its tokens. Returns whether it can be.
pub(crate) fn link_next(net: &mut Net, reference: PlaceId, to: PlaceId) -> bool {
    let from = &net.places[reference.0 as usize];
    let target = &net.places[to.0 as usize];
    let plain = from.reference.is_none();
    let marked = |p: &petri_core::Place| {
        p.initial_tokens > 0 || p.tokens_symbol.is_some() || !p.coloured.is_empty()
    };
    if net.next_copy_between(reference, to).is_none()
        || (plain && (marked(from) && marked(target) || stood_for(net).contains(&reference)))
    {
        return false;
    }
    if plain && marked(from) {
        let from = from.clone();
        let target = &mut net.places[to.0 as usize];
        target.initial_tokens = from.initial_tokens;
        target.tokens_symbol = from.tokens_symbol;
        target.coloured = from.coloured;
        target.numbers = from.numbers.or(target.numbers.take());
    }
    connect_reference(net, reference, to);
    let place = &mut net.places[reference.0 as usize];
    place.next_copy = true;
    place.copy_references.clear();
    place.initial_tokens = 0;
    place.tokens_symbol = None;
    place.coloured.clear();
    place.numbers = None;
    place.shared = false;
    true
}

/// Copies object `o` with its nodes and the arcs between them, moved by `offset`, as a new
/// object named like it with the next free number. References to places of other objects stay
/// references to the same places. Returns the new object.
pub(crate) fn duplicate_object(net: &mut Net, o: ObjectId, offset: Vec2) -> Option<ObjectId> {
    net.objects.get(o.0 as usize)?;
    let items: Vec<Selection> = nodes_within(net, o)
        .into_iter()
        .map(Selection::Node)
        .collect();
    let mut fragment = extract(net, &items);
    // A reference to a place outside may have a name of its own; pasting knows the place by its
    // name, so it is called so on the way.
    let mut names = Vec::new();
    for place in &mut fragment.places {
        if let Some(r) = place.reference.filter(|r| r.0 & OUTSIDE != 0) {
            let there = net.places[(r.0 & !OUTSIDE) as usize].name.clone();
            let own = std::mem::replace(&mut place.name, there);
            names.push((own != place.name).then_some(own));
        } else {
            names.push(None);
        }
    }
    let first = net.places.len();
    // The copies keep the ids of the objects they came from, for now.
    let added = merge(net, &fragment, offset);
    for (place, own) in net.places[first..].iter_mut().zip(names) {
        if let Some(own) = own {
            place.name = own;
        }
    }
    // A copy of the object and of each object inside it, outer ones first; the copy lies
    // beside the original, the ones inside it inside the copy.
    let mut inner: Vec<ObjectId> = (0..net.objects.len())
        .map(|i| ObjectId(u32::try_from(i).unwrap_or(u32::MAX)))
        .filter(|&x| net.within(x, o))
        .collect();
    inner.sort_by_key(|&x| net.ancestors(x).len());
    let mut copies: HashMap<ObjectId, ObjectId> = HashMap::new();
    for old in inner {
        let object = net.objects[old.0 as usize].clone();
        let name = if old == o {
            free_name(&object.name, net.objects.iter().map(|o| o.name.as_str()))
        } else {
            object.name.clone()
        };
        let copy = net.add_object(name, object.priority);
        net.objects[copy.0 as usize].count = object.count;
        net.objects[copy.0 as usize].count_symbol = object.count_symbol;
        net.objects[copy.0 as usize].parent = if old == o {
            object.parent
        } else {
            object.parent.and_then(|p| copies.get(&p).copied())
        };
        copies.insert(old, copy);
    }
    for item in added {
        if let Selection::Node(node) = item
            && let Some(copy) = node.object(net).and_then(|old| copies.get(&old).copied())
        {
            node.set_object(net, Some(copy));
        }
    }
    copies.get(&o).copied()
}
