//! Adding, deleting, copying and pasting nodes.

use super::objects::unlink;
use super::{Node, OUTSIDE, Selection, nodes, place_id, selected_nodes, transition_id};
use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::{Arc, Net, ObjectId, PlaceId};
use std::collections::HashMap;

/// The first name `prefix1`, `prefix2`, … not used by any of `names`.
pub(crate) fn unique_name<'a>(
    prefix: &str,
    names: impl Iterator<Item = &'a str> + Clone,
) -> String {
    (1..)
        .map(|n| format!("{prefix}{n}"))
        .find(|candidate| !names.clone().any(|name| name == candidate))
        .unwrap_or_else(|| prefix.to_owned())
}

pub(crate) fn add_place(net: &mut Net, at: Pos2) -> Node {
    let name = unique_name("P", net.places.iter().map(|p| p.name.as_str()));
    let node = Node::Place(net.add_place(name, 0));
    node.set_position(net, at);
    node
}

pub(crate) fn add_transition(net: &mut Net, at: Pos2) -> Node {
    let name = unique_name("T", net.transitions.iter().map(|t| t.name.as_str()));
    let node = Node::Transition(net.add_transition(name, 0));
    node.set_position(net, at);
    node
}

/// Removes all `items`: arcs, and nodes with their arcs.
pub(crate) fn delete_all(net: &mut Net, items: &[Selection]) {
    let mut arcs = Vec::new();
    let mut places = Vec::new();
    let mut transitions = Vec::new();
    let mut objects = Vec::new();
    for node in selected_nodes(net, items) {
        match node {
            Node::Place(id) => places.push(id),
            Node::Transition(id) => transitions.push(id),
        }
    }
    for item in items {
        match *item {
            Selection::Arc(i) => arcs.push(i),
            // With the objects inside it.
            Selection::Object(o) => objects.extend(
                (0..net.objects.len())
                    .map(|i| ObjectId(u32::try_from(i).unwrap_or(u32::MAX)))
                    .filter(|&x| net.within(x, o)),
            ),
            // The nodes stay; no id shifts.
            Selection::Link(p) => {
                if (p.0 as usize) < net.places.len() {
                    unlink(net, p);
                }
            }
            Selection::Node(_) => {}
        }
    }
    // Highest index first, so that removing one does not shift the ones still to remove.
    arcs.sort_unstable();
    arcs.dedup();
    for i in arcs.into_iter().rev() {
        if i < net.arcs.len() {
            net.arcs.remove(i);
        }
    }
    // Removed together: removing one place may remove reference places with lower ids.
    net.remove_places(&places);
    transitions.sort_unstable();
    transitions.dedup();
    for id in transitions.into_iter().rev() {
        // An error only means it is already gone.
        let _ = net.remove_transition(id);
    }
    objects.sort_unstable();
    objects.dedup();
    for id in objects.into_iter().rev() {
        let _ = net.remove_object(id);
    }
}

/// Nodes touching `rect`, and the arcs whose both ends are among them.
pub(crate) fn select_in_rect(net: &Net, rect: Rect) -> Vec<Selection> {
    let inside: Vec<Node> = nodes(net)
        .filter(|n| n.visible(net) && n.shape(net).hits_rect(rect))
        .collect();
    let mut items: Vec<Selection> = inside.iter().copied().map(Selection::Node).collect();
    for (i, arc) in net.arcs.iter().enumerate() {
        if inside.contains(&Node::Place(drawn_at(net, arc.place)))
            && inside.contains(&Node::Transition(arc.transition))
        {
            items.push(Selection::Arc(i));
        }
    }
    items
}

/// The place an arc of `p` is drawn to: in the view of the net a reference is its place.
fn drawn_at(net: &Net, p: PlaceId) -> PlaceId {
    if net.view == petri_core::View::Net {
        net.resolve(p)
    } else {
        p
    }
}

/// `items` with the references that their arcs go to and that the view of the net draws as their
/// places: without them a copy would lose these arcs.
pub(crate) fn with_references(net: &Net, items: &[Selection]) -> Vec<Selection> {
    let mut all = items.to_vec();
    let chosen = selected_nodes(net, items);
    for arc in &net.arcs {
        let reference = Node::Place(arc.place);
        if drawn_at(net, arc.place) != arc.place
            && chosen.contains(&Node::Place(drawn_at(net, arc.place)))
            && chosen.contains(&Node::Transition(arc.transition))
            && !all.contains(&Selection::Node(reference))
        {
            all.push(Selection::Node(reference));
        }
    }
    all
}

/// Every node and arc; in the view of the net without the references, which it does not draw.
pub(crate) fn select_all(net: &Net) -> Vec<Selection> {
    nodes(net)
        .filter(|n| net.view != petri_core::View::Net || n.visible(net))
        .map(Selection::Node)
        .chain((0..net.arcs.len()).map(Selection::Arc))
        .collect()
}

/// The selected nodes and the arcs between them, as a net of their own (for copying).
pub(crate) fn extract(net: &Net, items: &[Selection]) -> Net {
    let mut fragment = Net::new(net.name.clone());
    // Object ids stay as they are; pasting keeps them where the object has the same name.
    fragment.objects.clone_from(&net.objects);
    let mut places = HashMap::new();
    let mut transitions = HashMap::new();
    let chosen = selected_nodes(net, items);
    for node in nodes(net) {
        if !chosen.contains(&node) {
            continue;
        }
        match node {
            Node::Place(id) => {
                fragment.places.push(net.places[id.0 as usize].clone());
                places.insert(id, place_id(fragment.places.len() - 1));
            }
            Node::Transition(id) => {
                fragment
                    .transitions
                    .push(net.transitions[id.0 as usize].clone());
                transitions.insert(id, transition_id(fragment.transitions.len() - 1));
            }
        }
    }
    for arc in &net.arcs {
        if let (Some(&place), Some(&transition)) =
            (places.get(&arc.place), transitions.get(&arc.transition))
        {
            fragment.arcs.push(Arc {
                place,
                transition,
                ..arc.clone()
            });
        }
    }
    fragment.move_number_sources(&|p| places.get(&net.resolve(p)).or(places.get(&p)).copied());
    fragment.crossings.clone_from(&net.crossings);
    fragment.move_crossings(&|p| places.get(&p).copied(), &|t| {
        transitions.get(&t).copied()
    });
    for place in &mut fragment.places {
        for own in place.copy_references.iter_mut().flatten() {
            *own = (places.get(own).copied()).unwrap_or(PlaceId(OUTSIDE | own.0));
        }
        if let Some(target) = place.reference {
            if !places.contains_key(&target) && place.name.trim().is_empty() {
                // Standing for a place outside the copy: named after it, so that pasting can
                // tell whether that place is still there.
                place.name = net.place_name(target).to_owned();
            }
            place.reference = Some(
                places
                    .get(&target)
                    .copied()
                    .unwrap_or(PlaceId(OUTSIDE | target.0)),
            );
            // A line to a place that is not copied goes to the one stood for.
            if let Some(to) = place.line.to {
                match places.get(&to) {
                    Some(&copy) => place.line.to = Some(copy),
                    None => place.line = place.line.redrawn(None),
                }
            } else if !places.contains_key(&target) {
                place.line = place.line.redrawn(None);
            }
        }
    }
    // The parameters its fields are bound to go with it, for pasting into another net.
    fragment.symbols = net
        .symbols
        .iter()
        .filter(|s| fragment.uses_of_symbol(&s.name).count() > 0)
        .cloned()
        .collect();
    fragment.add_missing_colours(&net.colours);
    fragment
}

/// `name`, or if it is taken, the first free name with the same prefix (`P3` → `P4`, …).
pub(super) fn free_name<'a>(name: &str, taken: impl Iterator<Item = &'a str> + Clone) -> String {
    if !taken.clone().any(|t| t == name) {
        return name.to_owned();
    }
    let prefix = name.trim_end_matches(|c: char| c.is_ascii_digit());
    unique_name(if prefix.is_empty() { "N" } else { prefix }, taken)
}

/// Adds `fragment` to `net`, moved by `offset`. Taken names get the next free number. Returns
/// the added nodes and arcs, to select them.
pub(crate) fn merge(net: &mut Net, fragment: &Net, offset: Vec2) -> Vec<Selection> {
    let shifted = |p: [f32; 2]| [p[0] + offset.x, p[1] + offset.y];
    let (place_base, transition_base) = (net.places.len(), net.transitions.len());
    // An object of the fragment is kept if this net has one of the same name at the same id.
    let object = |o: Option<ObjectId>, net: &Net| {
        o.filter(|o| {
            let theirs = fragment.objects.get(o.0 as usize).map(|x| &x.name);
            let ours = net.objects.get(o.0 as usize).map(|x| &x.name);
            theirs.is_some() && theirs == ours
        })
    };
    // Parameters the fragment's fields are bound to and this net lacks come with it; this
    // net's own keep their values.
    for symbol in &fragment.symbols {
        if net.symbol(&symbol.name).is_none() {
            net.symbols.push(symbol.clone());
        }
    }
    net.colours.extend(
        (fragment.colours.iter())
            .filter(|c| net.colour(&c.name).is_none())
            .cloned()
            .collect::<Vec<_>>(),
    );
    let mut added = Vec::new();
    for place in &fragment.places {
        let reference = place.reference.and_then(|r| {
            if r.0 & OUTSIDE == 0 {
                Some(place_id(place_base + r.0 as usize))
            } else {
                // A place outside the copy: still there if this is the net it came from.
                let outside = PlaceId(r.0 & !OUTSIDE);
                net.places
                    .get(outside.0 as usize)
                    .is_some_and(|p| p.reference.is_none() && p.name == place.name)
                    .then_some(outside)
            }
        });
        let name = if let Some(r) = reference {
            // No name of its own where it is the name of its place.
            if net
                .places
                .get(r.0 as usize)
                .is_some_and(|p| p.name == place.name)
            {
                String::new()
            } else {
                place.name.clone()
            }
        } else {
            free_name(&place.name, net.places.iter().map(|p| p.name.as_str()))
        };
        // The links of copies: to places of the copy, or outside it as the reference itself.
        let there = reference.is_some_and(|r| (r.0 as usize) < place_base);
        let copy_references = (place.copy_references.iter())
            .map(|own| {
                own.and_then(|r| {
                    let outside = PlaceId(r.0 & !OUTSIDE);
                    if r.0 & OUTSIDE != 0 {
                        (there && (outside.0 as usize) < place_base).then_some(outside)
                    } else {
                        ((r.0 as usize) < fragment.places.len())
                            .then(|| place_id(place_base + r.0 as usize))
                    }
                })
            })
            .collect();
        let object = object(place.object, net);
        let mut line = place.line.clone();
        line.to = line.to.map(|p| place_id(place_base + p.0 as usize));
        for route in [&mut line.objects, &mut line.folded] {
            for bend in &mut route.bends {
                *bend = shifted(*bend);
            }
        }
        net.places.push(petri_core::Place {
            name,
            line,
            position: shifted(place.position),
            layouts: petri_core::Layouts {
                net_label: place.layouts.net_label,
                ..petri_core::Layouts::default()
            },
            reference,
            copy_references,
            object,
            ..place.clone()
        });
        added.push(Selection::Node(Node::Place(place_id(net.places.len() - 1))));
    }
    for transition in &fragment.transitions {
        let name = free_name(
            &transition.name,
            net.transitions.iter().map(|t| t.name.as_str()),
        );
        let object = object(transition.object, net);
        net.transitions.push(petri_core::Transition {
            name,
            position: shifted(transition.position),
            layouts: petri_core::Layouts {
                net_label: transition.layouts.net_label,
                net_turn: transition.layouts.net_turn,
                folded_turn: transition.layouts.folded_turn,
                ..petri_core::Layouts::default()
            },
            object,
            ..transition.clone()
        });
        if let Some(own) = net.transitions.last_mut() {
            own.move_number_source(&|p| Some(place_id(place_base + p.0 as usize)));
        }
        added.push(Selection::Node(Node::Transition(transition_id(
            net.transitions.len() - 1,
        ))));
    }
    for arc in &fragment.arcs {
        let (p, t) = (arc.place.0 as usize, arc.transition.0 as usize);
        if p >= fragment.places.len() || t >= fragment.transitions.len() {
            continue;
        }
        net.arcs.push(Arc {
            place: place_id(place_base + p),
            transition: transition_id(transition_base + t),
            ..arc.clone()
        });
        if let Some(own) = net.arcs.last_mut() {
            own.move_number_source(&|p| Some(place_id(place_base + p.0 as usize)));
        }
        added.push(Selection::Arc(net.arcs.len() - 1));
    }
    net.crossings
        .extend(fragment.crossings.iter().filter_map(|c| {
            c.moved(&|p| Some(place_id(place_base + p.0 as usize)), &|t| {
                Some(transition_id(transition_base + t.0 as usize))
            })
        }));
    added
}
