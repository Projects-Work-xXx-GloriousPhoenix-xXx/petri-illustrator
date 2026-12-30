//! Making templates, renaming and removing them.

use super::derive::derive;
use super::turn::pattern_center;
use super::{
    connect_inputs, inside_instance, instance_root, object_id, role, set_role, tidy_template,
};
use crate::diagram;
use crate::diagram::Node;
use petri_core::{Arc, Net, ObjectId, PlaceId, Template};
use std::collections::HashMap;

/// A template name `base`, or `base 2`, … if taken.
pub(crate) fn template_name(net: &Net, base: &str) -> String {
    if net.template(base).is_none() {
        return base.to_owned();
    }
    (2..)
        .map(|n| format!("{base} {n}"))
        .find(|n| net.template(n).is_none())
        .unwrap_or_else(|| base.to_owned())
}

/// What [`from_object`] could not carry over.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Carried {
    /// Arcs from the object's places to transitions outside it: a template cannot hold them.
    pub(crate) dropped_arcs: usize,
}

/// Makes a template of `object`, with the objects inside it (instances of other templates
/// among them), and makes `object` its first instance. Places outside it that its nodes use
/// (through arcs or reference places) become inputs of the template, connected to those places in
/// this instance. Returns the template's index.
pub(crate) fn from_object(net: &mut Net, object: ObjectId) -> Option<(usize, Carried)> {
    let o = net.objects.get(object.0 as usize)?;
    if o.template.is_some() || inside_instance(net, object) {
        return None;
    }
    let name = template_name(net, &o.name.clone());
    let mine = diagram::nodes_within(net, object);
    let inside = |net: &Net, p: PlaceId| {
        Node::Place(p)
            .object(net)
            .is_some_and(|m| net.within(m, object))
    };

    let mut template = Template {
        name: name.clone(),
        ..Template::default()
    };
    let pattern = &mut template.net;
    pattern.name.clone_from(&name);

    // The objects inside it, outer ones first, with roles; the template has a copy of each.
    let mut inner: Vec<ObjectId> = (0..net.objects.len())
        .map(object_id)
        .filter(|&x| x != object && net.within(x, object))
        .collect();
    inner.sort_by_key(|&x| net.ancestors(x).len());
    let mut copies: HashMap<ObjectId, ObjectId> = HashMap::new();
    for (k, &x) in inner.iter().enumerate() {
        let role = u32::try_from(k).unwrap_or(u32::MAX);
        let mut copy = net.objects[x.0 as usize].clone();
        copy.parent = copy.parent.and_then(|p| copies.get(&p).copied());
        copy.role = Some(role);
        net.objects[x.0 as usize].role = Some(role);
        pattern.objects.push(copy);
        copies.insert(x, object_id(pattern.objects.len() - 1));
    }
    // Nodes of an instance inside keep the roles its template gave them.
    let keeps_role = |net: &Net, n: Node| {
        n.object(net)
            .and_then(|m| instance_root(net, m))
            .is_some_and(|root| root != object)
    };
    let mut next_role = mine
        .iter()
        .filter(|&&n| keeps_role(net, n))
        .filter_map(|&n| role(net, n))
        .max()
        .map_or(0, |r| r + 1);

    let mut map: HashMap<Node, Node> = HashMap::new();
    let mut connections: Vec<(u32, PlaceId)> = Vec::new();
    // An input of the template for each place outside it, by that place.
    let mut outside_inputs: HashMap<PlaceId, PlaceId> = HashMap::new();
    let mut input_for = |net: &Net,
                         pattern: &mut Net,
                         inputs: &mut Vec<u32>,
                         connections: &mut Vec<(u32, PlaceId)>,
                         next_role: &mut u32,
                         outside: PlaceId,
                         near: PlaceId| {
        *outside_inputs.entry(outside).or_insert_with(|| {
            let mut place = net.places[outside.0 as usize].clone();
            place.object = None;
            place.reference = None;
            place.copy_references.clear();
            place.next_copy = false;
            place.line = petri_core::LinkLine::default();
            place.role = Some(*next_role);
            place.position = net.places[near.0 as usize].position;
            inputs.push(*next_role);
            connections.push((*next_role, outside));
            *next_role += 1;
            pattern.places.push(place);
            diagram::place_id(pattern.places.len() - 1)
        })
    };
    // References to places inside it, fixed once every place has its copy.
    let mut references: Vec<(PlaceId, PlaceId, PlaceId)> = Vec::new();
    for &n in &mine {
        let home = n.object(net).and_then(|m| copies.get(&m).copied());
        let node_role = if keeps_role(net, n) {
            role(net, n)
        } else {
            let r = next_role;
            next_role += 1;
            set_role(net, n, Some(r));
            Some(r)
        };
        let copy = match n {
            Node::Place(p) => {
                let mut place = net.places[p.0 as usize].clone();
                place.object = home;
                place.role = node_role;
                place.reference = None;
                place.copy_references.clear();
                place.line = petri_core::LinkLine::default();
                let at = diagram::place_id(pattern.places.len());
                match net.places[p.0 as usize].reference {
                    Some(target) if inside(net, target) => references.push((at, target, p)),
                    Some(target) if home.is_none() => {
                        // A place of its own that stands for a place outside: an input, called
                        // as the reference was (its own name, or its place's).
                        place.name = net.place_name(p).to_owned();
                        place.next_copy = false;
                        if let Some(r) = node_role {
                            template.inputs.push(r);
                            connections.push((r, net.resolve(target)));
                        }
                    }
                    Some(target) => {
                        // Deeper inside: it stands for an input of the template.
                        pattern.places.push(place);
                        let input = input_for(
                            net,
                            pattern,
                            &mut template.inputs,
                            &mut connections,
                            &mut next_role,
                            net.resolve(target),
                            p,
                        );
                        pattern.places[at.0 as usize].reference = Some(input);
                        map.insert(n, Node::Place(at));
                        continue;
                    }
                    None => {}
                }
                pattern.places.push(place);
                Node::Place(at)
            }
            Node::Transition(t) => {
                let mut transition = net.transitions[t.0 as usize].clone();
                transition.object = home;
                transition.role = node_role;
                pattern.transitions.push(transition);
                Node::Transition(diagram::transition_id(pattern.transitions.len() - 1))
            }
        };
        map.insert(n, copy);
    }
    for (at, target, from) in references {
        let inside = |p: PlaceId| match map.get(&Node::Place(p)) {
            Some(Node::Place(c)) => Some(*c),
            _ => None,
        };
        let place = &mut pattern.places[at.0 as usize];
        place.reference = inside(target);
        place.copy_references = (net.places[from.0 as usize].copy_references.iter())
            .map(|own| own.and_then(inside))
            .collect();
    }
    let mut carried = Carried::default();
    for arc in &net.arcs {
        let p = map.get(&Node::Place(arc.place)).copied();
        let t = map.get(&Node::Transition(arc.transition)).copied();
        match (p, t) {
            (Some(Node::Place(p)), Some(Node::Transition(t))) => pattern.arcs.push(Arc {
                place: p,
                transition: t,
                ..arc.clone()
            }),
            (None, Some(Node::Transition(t))) => {
                // An arc to a place outside: through a new input of the template.
                let input = input_for(
                    net,
                    pattern,
                    &mut template.inputs,
                    &mut connections,
                    &mut next_role,
                    net.resolve(arc.place),
                    arc.place,
                );
                pattern.arcs.push(Arc {
                    place: input,
                    transition: t,
                    ..arc.clone()
                });
            }
            (Some(_), None) => carried.dropped_arcs += 1,
            _ => {}
        }
    }
    let inputs: HashMap<PlaceId, PlaceId> = (connections.iter())
        .filter_map(|&(role, outside)| {
            let of = |p: &petri_core::Place| p.object.is_none() && p.role == Some(role);
            Some((
                outside,
                diagram::place_id(pattern.places.iter().position(of)?),
            ))
        })
        .collect();
    pattern.move_number_sources(&|p| {
        let real = net.resolve(p);
        [p, real]
            .iter()
            .find_map(|p| match map.get(&Node::Place(*p))? {
                Node::Place(c) => Some(*c),
                Node::Transition(_) => None,
            })
            .or_else(|| inputs.get(&real).copied())
    });
    // The pattern is centred on the origin.
    let center = pattern_center(pattern);
    for place in &mut pattern.places {
        place.position = [place.position[0] - center.x, place.position[1] - center.y];
    }
    for t in &mut pattern.transitions {
        t.position = [t.position[0] - center.x, t.position[1] - center.y];
        t.layouts.net_turn = None;
        t.layouts.folded_turn = None;
    }
    for arc in &mut pattern.arcs {
        arc.bends.net = None;
        arc.bends.net_ends = None;
    }
    tidy_template(&mut template);
    net.templates.push(template);
    net.objects[object.0 as usize].template = Some(name);
    derive(net, object, None);
    connect_inputs(net, object, &connections);
    derive(net, object, None);
    Some((net.templates.len() - 1, carried))
}

/// Gives `net` the colours of tokens that a template from the library brings, and it lacks.
pub(crate) fn bring_colours(net: &mut Net, template: &mut Template) {
    for colour in std::mem::take(&mut template.net.colours) {
        if net.colour(&colour.name).is_none() {
            net.colours.push(colour);
        }
    }
}

/// Removes template `index`; its instances stay as plain objects.
pub(crate) fn remove_template(net: &mut Net, index: usize) {
    if index >= net.templates.len() {
        return;
    }
    let name = net.templates.remove(index).name;
    let nets = std::iter::once(&mut net.objects)
        .chain(net.templates.iter_mut().map(|t| &mut t.net.objects));
    for objects in nets {
        for object in objects.iter_mut() {
            if object.template.as_deref() == Some(name.as_str()) {
                object.template = None;
                object.values.clear();
                object.copies.clear();
                object.copy_symbols.clear();
            }
        }
    }
}

/// Renames template `index`, and its instances' references to it.
pub(crate) fn rename_template(net: &mut Net, index: usize, name: &str) {
    let name = name.trim();
    if name.is_empty() || net.template(name).is_some() {
        return;
    }
    let Some(template) = net.templates.get_mut(index) else {
        return;
    };
    let old = std::mem::replace(&mut template.name, name.to_owned());
    template.net.name = name.to_owned();
    let nets = std::iter::once(&mut net.objects)
        .chain(net.templates.iter_mut().map(|t| &mut t.net.objects));
    for objects in nets {
        for object in objects.iter_mut() {
            if object.template.as_deref() == Some(old.as_str()) {
                object.template = Some(name.to_owned());
            }
        }
    }
}

/// Stops `object` being an instance: it keeps its nodes, as a plain object.
pub(crate) fn unlink(net: &mut Net, object: ObjectId) {
    if let Some(o) = net.objects.get_mut(object.0 as usize) {
        o.template = None;
        o.values.clear();
        o.copies.clear();
        o.copy_symbols.clear();
    }
}
