//! Instances of one template made one object ×N (see [`petri_core::PetriObject::count`]): what
//! they differ in, values and the outside places they use, becomes what its copies differ in.

use std::collections::{BTreeMap, HashMap, HashSet};

use petri_core::{
    ArcLook, CopyLook, Direction, Net, ObjectId, ParameterValue, PlaceId, TransitionId, View,
};

use super::adopt::{NodeKey, instance_key};
use super::derive::remove;
use super::merge_ring::ring;
use super::{inside_instance, template_value};
use crate::diagram::{self, Node};
use crate::i18n::{tr, trf};

/// The nodes of an instance, by what they are in its template.
type Nodes = HashMap<NodeKey, Node>;

/// The arcs of an instance, by their ends, direction and kind.
type ArcKey = (NodeKey, NodeKey, bool, String);

fn nodes_of(net: &Net, object: ObjectId) -> Vec<Node> {
    (diagram::nodes(net))
        .filter(|n| n.object(net).is_some_and(|o| net.within(o, object)))
        .collect()
}

pub(super) fn by_key(net: &Net, object: ObjectId) -> Nodes {
    (nodes_of(net, object).into_iter())
        .map(|n| (instance_key(net, object, n), n))
        .collect()
}

fn arcs_of(net: &Net, object: ObjectId) -> HashMap<ArcKey, usize> {
    (net.arcs.iter().enumerate())
        .filter(|(_, a)| {
            (net.transitions[a.transition.0 as usize].object).is_some_and(|o| net.within(o, object))
        })
        .map(|(i, a)| {
            let key = |n| instance_key(net, object, n);
            let input = a.direction == Direction::Input;
            let ends = (
                key(Node::Place(a.place)),
                key(Node::Transition(a.transition)),
            );
            ((ends.0, ends.1, input, a.kind.clone()), i)
        })
        .collect()
}

/// What keeps `objects` from being one object ×N that works as they do, as a sentence.
pub(crate) fn why_not_merged(net: &Net, objects: &[ObjectId]) -> Option<String> {
    let of = |o: ObjectId| net.objects.get(o.0 as usize);
    let (Some(first), true) = (objects.first().and_then(|&o| of(o)), objects.len() > 1) else {
        return Some(tr("Select two objects or more.").to_owned());
    };
    let known = (first.template.as_ref()).is_some_and(|name| net.template(name).is_some());
    if !known
        || objects
            .iter()
            .any(|&o| of(o).map(|o| &o.template) != Some(&first.template))
    {
        return Some(tr("Only instances of one template can be made one object ×N.").to_owned());
    }
    if objects.iter().any(|&o| inside_instance(net, o)) {
        return Some(tr("They are parts of an instance: change its template.").to_owned());
    }
    if (objects.iter()).any(|&o| net.objects[o.0 as usize].parent != first.parent) {
        return Some(tr("They lie in different objects.").to_owned());
    }
    if net.counted_around(first.parent).is_some() {
        return Some(tr("They lie in an object ×N.").to_owned());
    }
    if (objects.iter()).any(|&o| net.objects[o.0 as usize].priority != first.priority) {
        return Some(
            tr("Their priorities differ, and all copies of an object have one.").to_owned(),
        );
    }
    let all: HashSet<Node> = objects.iter().flat_map(|&o| nodes_of(net, o)).collect();
    // One place for each of them is not one for all the copies.
    for &n in &all {
        if let Node::Place(p) = n
            && net.places[p.0 as usize].shared
        {
            return Some(trf!(
                "{place} is shared by the copies: each of these objects has one, and the object ×N \
                 would have one for all.",
                place = net.qualified_place_name(p)
            ));
        }
    }
    let in_ring = ring(net, objects).is_some();
    for (i, place) in net.places.iter().enumerate() {
        // From one to the next, as the copies of an object can.
        if in_ring && all.contains(&Node::Place(diagram::place_id(i))) {
            continue;
        }
        let used = (place.reference.into_iter())
            .chain(place.copy_references.iter().copied().flatten())
            .find(|&p| all.contains(&Node::Place(p)));
        if let Some(used) = used {
            return Some(trf!(
                "{place} is used outside its object ({by}): one for all the copies, it would join \
                 them.",
                place = net.qualified_place_name(used),
                by = net.qualified_place_name(diagram::place_id(i))
            ));
        }
    }
    if watched(net, &all) {
        return Some(
            tr("The condition to wind to looks at one of them: take it out first.").to_owned(),
        );
    }
    let timed = |p| all.contains(&Node::Place(net.resolve(p)));
    if (net.token_times.iter()).any(|t| timed(t.from) || timed(t.to)) {
        return Some(
            tr("A time of tokens is measured from or to one of them: remove it first.").to_owned(),
        );
    }
    let parts: Vec<Nodes> = objects.iter().map(|&o| by_key(net, o)).collect();
    let sample = &parts[0];
    let alike =
        |part: &Nodes| part.len() == sample.len() && part.keys().all(|k| sample.contains_key(k));
    if !parts.iter().all(alike) {
        return Some(tr("They are not built the same.").to_owned());
    }
    // The places of an object ×N inside them are numbered by its own copies.
    for (key, &node) in sample {
        let Node::Place(p) = node else { continue };
        let own = net.places[p.0 as usize].object;
        let inner = net.counted_around(own).is_some_and(|o| o != objects[0]);
        let other = |part: &Nodes| match part[key] {
            Node::Place(q) => {
                net.places[q.0 as usize].reference != net.places[p.0 as usize].reference
            }
            Node::Transition(_) => true,
        };
        if inner && parts.iter().any(other) {
            return Some(trf!(
                "{place} is in an object ×N inside them, and stands for different places.",
                place = net.qualified_place_name(p)
            ));
        }
    }
    None
}

/// Whether the condition of the net looks at one of `nodes`.
fn watched(net: &Net, nodes: &HashSet<Node>) -> bool {
    let mut found = false;
    let mut condition = net.stop_when.clone();
    condition.change(&mut |what| {
        found |= match what {
            petri_core::Quantity::Tokens(p) => nodes.contains(&Node::Place(net.resolve(p))),
            petri_core::Quantity::Ended(t) | petri_core::Quantity::Firing(t) => {
                nodes.contains(&Node::Transition(t))
            }
            _ => false,
        };
        what
    });
    found
}

/// The values and the symbols of each copy, all in one list, where they are not those of the
/// first object.
#[derive(Default)]
struct Values {
    copies: Vec<BTreeMap<String, ParameterValue>>,
    symbols: Vec<BTreeMap<String, String>>,
}

fn values(net: &Net, objects: &[ObjectId]) -> Values {
    let mut all = Values::default();
    let first = &net.objects[objects[0].0 as usize];
    let Some(template) = first.template.as_ref().and_then(|name| net.template(name)) else {
        return all;
    };
    let none = BTreeMap::new();
    let base_symbols = first.copy_symbols.first().unwrap_or(&none);
    for (i, &o) in objects.iter().enumerate() {
        let object = &net.objects[o.0 as usize];
        let own_symbols = object.copy_symbols.first().unwrap_or(&none);
        for k in 0..object.count as usize {
            let own = object.copies.get(k).unwrap_or(&BTreeMap::new()).clone();
            let bound = (k > 0).then(|| object.copy_symbols.get(k)).flatten();
            if i == 0 {
                all.copies.push(own);
                all.symbols.push(if k == 0 {
                    base_symbols.clone()
                } else {
                    bound.cloned().unwrap_or_default()
                });
                continue;
            }
            let (mut copy, mut symbols) = (BTreeMap::new(), BTreeMap::new());
            for parameter in &template.parameters {
                let name = &parameter.name;
                let usual = || template_value(template, parameter);
                let (value, symbol) = match own.get(name) {
                    Some(value) => (Some(value.clone()), bound.and_then(|b| b.get(name))),
                    None => match object.values.get(name) {
                        Some(value) => (Some(value.clone()), own_symbols.get(name)),
                        None => (usual(), None),
                    },
                };
                let base = first.values.get(name).cloned().or_else(usual);
                if value == base && symbol == base_symbols.get(name) {
                    continue;
                }
                copy.extend(value.map(|v| (name.clone(), v)));
                symbols.extend(symbol.map(|s| (name.clone(), s.clone())));
            }
            all.copies.push(copy);
            all.symbols.push(symbols);
        }
    }
    while all.copies.last().is_some_and(BTreeMap::is_empty) {
        all.copies.pop();
    }
    while all.symbols.last().is_some_and(BTreeMap::is_empty) {
        all.symbols.pop();
    }
    all
}

/// How each copy of `node`s, one of each object, is drawn in the view of the net.
fn looks(net: &Net, nodes: &[Node], counts: &[usize]) -> Vec<CopyLook> {
    let mut looks = Vec::new();
    for (&node, &count) in nodes.iter().zip(counts) {
        let (layouts, turn) = match node {
            Node::Place(p) => (&net.places[p.0 as usize].layouts, None),
            Node::Transition(t) => {
                let t = &net.transitions[t.0 as usize];
                (&t.layouts, Some(t.turn(View::Net)))
            }
        };
        let label = |n: Node| match n {
            Node::Place(p) => net.places[p.0 as usize]
                .layouts
                .net_label
                .unwrap_or(net.places[p.0 as usize].label),
            Node::Transition(t) => (net.transitions[t.0 as usize].layouts.net_label)
                .unwrap_or(net.transitions[t.0 as usize].label),
        };
        let color = |n: Node| match n {
            Node::Place(p) => net.places[p.0 as usize].color,
            Node::Transition(t) => net.transitions[t.0 as usize].color,
        };
        for k in 0..count {
            let own = layouts.copies.get(k).cloned().unwrap_or_default();
            looks.push(CopyLook {
                at: own.at.or(layouts.net.filter(|_| k == 0)),
                label: own.label.or(Some(label(node))),
                turn: own.turn.or(turn),
                name: own.name,
                // The object left has the colour of the first.
                color: own.color.or(color(node).unlike(color(nodes[0]))),
            });
        }
    }
    looks
}

/// The name of all of them: what they are called without a number at the end, or that of the
/// template.
fn common_name(net: &Net, objects: &[ObjectId]) -> String {
    let short = |o: ObjectId| {
        let name = &net.objects[o.0 as usize].name;
        name.trim_end_matches(|c: char| c.is_ascii_digit() || c.is_whitespace() || c == '#')
    };
    let first = short(objects[0]);
    if !first.is_empty() && objects.iter().all(|&o| short(o) == first) {
        return first.to_owned();
    }
    let template = net.objects[objects[0].0 as usize].template.clone();
    template.unwrap_or_default()
}

/// Makes the first of `objects` as many as all of them are, with what the others have of their own.
/// The others are then to be removed with their nodes. Returns the objects in the order of the
/// copies, the one left first: those of a ring or a chain follow each other.
///
/// # Errors
/// What keeps them from it (see [`why_not_merged`]).
pub(crate) fn take_in(net: &mut Net, objects: &[ObjectId]) -> Result<Vec<ObjectId>, String> {
    if let Some(why) = why_not_merged(net, objects) {
        return Err(why);
    }
    let (order, ends) =
        ring(net, objects).map_or((objects.to_vec(), HashMap::new()), |r| (r.order, r.ends));
    let objects = &order[..];
    let first = objects[0];
    let counts: Vec<usize> = (objects.iter())
        .map(|o| net.objects[o.0 as usize].count as usize)
        .collect();
    let count = (objects.iter()).fold(0_u32, |n, o| {
        n.saturating_add(net.objects[o.0 as usize].count)
    });
    let Values { copies, symbols } = values(net, objects);
    let name = common_name(net, objects);
    let parts: Vec<Nodes> = objects.iter().map(|&o| by_key(net, o)).collect();
    let has_net = net.has_view(View::Net);

    let mut places: Vec<(PlaceId, Vec<Option<PlaceId>>, Vec<CopyLook>)> = Vec::new();
    let mut transitions: Vec<(TransitionId, Vec<CopyLook>)> = Vec::new();
    for (key, &node) in &parts[0] {
        // What is in an object ×N inside them has copies of its own.
        let whole = net
            .counted_around(node.object(net))
            .is_none_or(|o| o == first);
        let same: Vec<Node> = parts.iter().map(|part| part[key]).collect();
        let drawn = if has_net && whole {
            looks(net, &same, &counts)
        } else {
            Vec::new()
        };
        match node {
            Node::Transition(t) => transitions.push((t, drawn)),
            Node::Place(p) => {
                let usual = net.places[p.0 as usize].reference;
                let mut to = Vec::new();
                for (n, &count) in same.iter().zip(&counts) {
                    let Node::Place(q) = *n else { continue };
                    let place = &net.places[q.0 as usize];
                    let own = |k: usize| place.copy_references.get(k).copied().flatten();
                    to.extend((0..count).map(|k| own(k).or(place.reference)));
                }
                if !whole || to.iter().all(|&t| t == usual) {
                    to.clone_from(&net.places[p.0 as usize].copy_references);
                    if whole {
                        to.clear();
                    }
                }
                if ends.contains_key(key) {
                    // Each leads to the next copy, the last of a chain out of it.
                    let last = to.pop().flatten();
                    let out = last.filter(|&r| {
                        !net.places[r.0 as usize]
                            .object
                            .is_some_and(|o| objects.iter().any(|&own| net.within(o, own)))
                    });
                    to.clear();
                    if out.is_some() {
                        to.resize(objects.len() - 1, None);
                        to.push(out);
                    }
                }
                places.push((p, to, drawn));
            }
        }
    }
    let mut arcs: Vec<(usize, Vec<Option<ArcLook>>)> = Vec::new();
    let of_parts: Vec<HashMap<ArcKey, usize>> = objects.iter().map(|&o| arcs_of(net, o)).collect();
    for (key, &i) in &of_parts[0] {
        let t = Node::Transition(net.arcs[i].transition);
        let whole = net.counted_around(t.object(net)).is_none_or(|o| o == first);
        if !has_net || !whole {
            continue;
        }
        let mut drawn = Vec::new();
        for (part, &count) in of_parts.iter().zip(&counts) {
            let arc = part.get(key).map(|&i| &net.arcs[i]);
            for k in 0..count {
                let own = arc.and_then(|a| a.bends.copies.get(k).cloned().flatten());
                drawn.push(own.or_else(|| {
                    let arc = arc.filter(|_| k == 0)?;
                    Some(ArcLook {
                        bends: arc.bends.get(View::Net).to_vec(),
                        ends: arc.bends.ends(View::Net),
                        color: arc.color,
                        order: arc.order,
                    })
                }));
            }
        }
        arcs.push((i, drawn));
    }

    for (p, to, drawn) in places {
        let place = &mut net.places[p.0 as usize];
        place.copy_references = to;
        if !drawn.is_empty() {
            place.layouts.copies = drawn;
        }
    }
    for (end, start) in &ends {
        if let (Node::Place(end), Node::Place(start)) = (parts[0][end], parts[0][start]) {
            let place = &mut net.places[end.0 as usize];
            place.reference = Some(start);
            place.next_copy = true;
            place.line = petri_core::LinkLine::default();
        }
    }
    for (t, drawn) in transitions {
        if !drawn.is_empty() {
            net.transitions[t.0 as usize].layouts.copies = drawn;
        }
    }
    for (i, drawn) in arcs {
        net.arcs[i].bends.copies = drawn;
    }
    let object = &mut net.objects[first.0 as usize];
    object.count = count;
    object.count_symbol = None;
    object.copies = copies;
    object.copy_symbols = symbols;
    object.name = name;
    Ok(order)
}

/// Makes `objects` one object ×N, in the place of the first of them; the net works as before.
/// Returns it.
///
/// # Errors
/// What keeps them from it (see [`why_not_merged`]).
pub(crate) fn merge(net: &mut Net, objects: &[ObjectId]) -> Result<ObjectId, String> {
    let objects = &take_in(net, objects)?[..];
    let first = objects[0];
    let gone: Vec<Node> = (objects[1..].iter())
        .flat_map(|&o| nodes_of(net, o))
        .collect();
    let mut emptied: Vec<ObjectId> = (0..net.objects.len())
        .map(super::object_id)
        .filter(|&o| objects[1..].iter().any(|&outer| net.within(o, outer)))
        .collect();
    remove(net, &gone);
    emptied.sort_unstable();
    for &o in emptied.iter().rev() {
        let _ = net.remove_object(o);
    }
    let before = emptied.iter().filter(|o| **o < first).count();
    Ok(super::object_id(first.0 as usize - before))
}

#[cfg(test)]
#[path = "merge_tests.rs"]
mod tests;
