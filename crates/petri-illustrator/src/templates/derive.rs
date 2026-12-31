//! Making the instances equal to their templates.

use super::parameters::{apply, scopes};
use super::turn::{Turn, pattern_center, turned_bends};
use super::{
    Removed, home_role, inside_instance, object_id, object_role, role, set_role, template_of,
    template_order, tidy_template, used_templates,
};
use crate::diagram;
use crate::diagram::Node;
use eframe::egui::{Pos2, Rect};
use petri_core::{Arc, Net, ObjectId, ParameterValue, PlaceId, TransitionId};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Makes every instance what its template says: first the instances inside templates' nets
/// (a template holding instances of another follows it), then those of the net. Instances of a
/// template that is gone become plain objects. Returns the nodes and objects it removed, so that
/// a selection can follow.
pub(crate) fn derive_all(net: &mut Net) -> Removed {
    // First of the values of parameters, which the instances then take.
    let _ = net.apply_symbols();
    derive_templates(net);
    let removed = derive_instances(net);
    // Fields bound to symbols take their values last, over the instances' own values. A
    // problem (a missing symbol) leaves the field as it is; validation reports it.
    let _ = net.apply_symbols();
    removed
}

/// Makes the instances in the nets of the templates what their templates say, a template after
/// those whose instances it holds.
fn derive_templates(net: &mut Net) {
    for i in template_order(net) {
        if used_templates(&net.templates[i].net).is_empty() {
            continue;
        }
        let mut inner = std::mem::take(&mut net.templates[i].net);
        inner.templates = net.templates.clone();
        derive_instances(&mut inner);
        inner.templates.clear();
        net.templates[i].net = inner;
        tidy_template(&mut net.templates[i]);
    }
}

/// Makes the instances of `net` (not those inside another instance, which their instance makes)
/// what their templates say.
fn derive_instances(net: &mut Net) -> Removed {
    let mut removed = Removed::default();
    let mut i = 0;
    while i < net.objects.len() {
        let object = object_id(i);
        if let Some(name) = net.objects[i].template.clone()
            && !inside_instance(net, object)
        {
            if net.template(&name).is_none() {
                net.objects[i].template = None;
                net.objects[i].values.clear();
                net.objects[i].copies.clear();
                net.objects[i].copy_symbols.clear();
            } else {
                let gone = derive(net, object, None);
                // Objects removed before this one moved it down.
                let below = gone.objects.iter().filter(|o| (o.0 as usize) < i).count();
                removed.extend(gone);
                i -= below;
            }
        }
        i += 1;
    }
    removed
}

/// Makes `object` what its template says, with the objects inside it. `origin`, if given, is
/// where the template's centre goes; otherwise the instance stays where it is. Objects it removes
/// are reported by their ids before; `object` moves down by those before it.
pub(crate) fn derive(net: &mut Net, object: ObjectId, origin: Option<Pos2>) -> Removed {
    let Some(template) = template_of(net, object).cloned() else {
        return Removed::default();
    };
    let pattern = &template.net;

    // An object inside the instance for every object of the template, by role, outer ones first.
    let inner: Vec<ObjectId> = (0..net.objects.len())
        .map(object_id)
        .filter(|&o| o != object && net.within(o, object))
        .collect();
    let mut by_object_role: HashMap<u32, ObjectId> = HashMap::new();
    for &o in &inner {
        if let Some(r) = net.objects[o.0 as usize].role {
            by_object_role.entry(r).or_insert(o);
        }
    }
    let mut outer_first: Vec<usize> = (0..pattern.objects.len()).collect();
    outer_first.sort_by_key(|&k| pattern.ancestors(object_id(k)).len());
    let mut objects: HashMap<ObjectId, ObjectId> = HashMap::new();
    for k in outer_first {
        let from = &pattern.objects[k];
        let o = match from.role.and_then(|r| by_object_role.get(&r)) {
            Some(&o) => o,
            None => {
                let o = net.add_object(from.name.clone(), from.priority);
                net.objects[o.0 as usize].collapsed = from.collapsed;
                o
            }
        };
        let parent = from
            .parent
            .and_then(|p| objects.get(&p).copied())
            .unwrap_or(object);
        let to = &mut net.objects[o.0 as usize];
        to.name.clone_from(&from.name);
        to.priority = from.priority;
        to.count = from.count;
        to.count_symbol.clone_from(&from.count_symbol);
        to.role = from.role;
        to.parent = Some(parent);
        to.template.clone_from(&from.template);
        to.values.clone_from(&from.values);
        to.copies.clone_from(&from.copies);
        to.copy_symbols.clone_from(&from.copy_symbols);
        objects.insert(object_id(k), o);
    }

    let mine = diagram::nodes_within(net, object);
    // A node is known by its kind, the role of its object (none for the instance's own nodes, as
    // for the template's) and its own role.
    let key = |net: &Net, n: Node| {
        let home = if n.object(net) == Some(object) {
            None
        } else {
            object_role(net, n)
        };
        (matches!(n, Node::Place(_)), home, role(net, n))
    };
    let pattern_key = |n: Node| {
        (
            matches!(n, Node::Place(_)),
            object_role(pattern, n),
            role(pattern, n),
        )
    };
    let mut by_role: HashMap<(bool, Option<u32>, Option<u32>), Node> = HashMap::new();
    for &n in &mine {
        if role(net, n).is_some() {
            by_role.entry(key(net, n)).or_insert(n);
        }
    }
    let template_nodes: Vec<Node> = diagram::nodes(pattern).collect();

    // Where the instance is: around a node it shares with the template, or at `origin`. Its
    // template's layout is turned by its rotation: a node of the template goes where `at` says.
    // A turned layout is rounded to the grid from that node on, not on the sheet: it is the same
    // wherever the instance is moved.
    let turn = Turn::new(net.objects[object.0 as usize].rotation);
    let center = pattern_center(pattern);
    let first = (template_nodes.first()).map_or(center, |s| s.position(pattern));
    let around = |at: Pos2| {
        let to = at + turn.apply(first - center);
        (first, turn.snap(to.to_vec2()).to_pos2())
    };
    let (from, to) = match origin {
        Some(at) => around(at),
        None => template_nodes
            .iter()
            .find_map(|&s| {
                by_role
                    .get(&pattern_key(s))
                    .map(|&t| (s.position(pattern), t.position(net)))
            })
            .unwrap_or_else(|| {
                // No node in common (all were replaced): keep the instance's centre.
                let mut bounds = Rect::NOTHING;
                for &n in &mine {
                    bounds.extend_with(n.position(net));
                }
                around(if bounds.is_finite() {
                    bounds.center()
                } else {
                    center
                })
            }),
    };
    let at = |s: Pos2| to + turn.snap(turn.apply(s - from));

    let mut created: HashSet<Node> = HashSet::new();
    // A node of the instance for every node of the template, in the object it belongs in.
    let mut counterpart: HashMap<Node, Node> = HashMap::new();
    for &s in &template_nodes {
        let home = s
            .object(pattern)
            .and_then(|o| objects.get(&o).copied())
            .unwrap_or(object);
        let t = match by_role.get(&pattern_key(s)) {
            Some(&t) => t,
            None => {
                let t = match s {
                    Node::Place(_) => Node::Place(net.add_place("", 0)),
                    Node::Transition(_) => Node::Transition(net.add_transition("", 0)),
                };
                set_role(net, t, role(pattern, s));
                created.insert(t);
                t
            }
        };
        t.set_object(net, Some(home));
        counterpart.insert(s, t);
    }

    // The view of the net has a layout of its own: the template sets only where new nodes go.
    let keep = net.view == petri_core::View::Net;
    let made = net.views_made();
    for (&s, &t) in &counterpart {
        let at = if keep && !created.contains(&t) {
            t.position(net)
        } else {
            at(s.position(pattern))
        };
        match (s, t) {
            (Node::Place(s), Node::Place(t)) => {
                let from = &pattern.places[s.0 as usize];
                let input = from.object.is_none()
                    && from.role.is_some_and(|r| template.inputs.contains(&r));
                let reference = if input {
                    // Connected by the instance, to a place outside it (or not at all), or to one
                    // of its own in the next copy.
                    let next = net.places[t.0 as usize].next_copy;
                    net.places[t.0 as usize].reference.filter(|r| {
                        (next && net.places[r.0 as usize].reference.is_none())
                            || !Node::Place(*r)
                                .object(net)
                                .is_some_and(|m| net.within(m, object))
                    })
                } else {
                    from.reference
                        .and_then(|r| counterpart.get(&Node::Place(r)))
                        .and_then(|n| match n {
                            Node::Place(p) => Some(*p),
                            Node::Transition(_) => None,
                        })
                };
                // An input is called as in the template; without a name of its own where that is
                // the name of the place it stands for.
                let same = reference.is_some_and(|r| net.place_name(r) == from.name);
                let place = &mut net.places[t.0 as usize];
                if !input {
                    place.copy_references = (from.copy_references.iter())
                        .map(|own| match counterpart.get(&Node::Place((*own)?))? {
                            Node::Place(p) => Some(*p),
                            Node::Transition(_) => None,
                        })
                        .collect();
                    place.next_copy = from.next_copy;
                } else if reference.is_none() {
                    place.copy_references.clear();
                    place.next_copy = false;
                }
                if same {
                    place.name.clear();
                } else {
                    place.name.clone_from(&from.name);
                }
                place.initial_tokens = from.initial_tokens;
                place.coloured.clone_from(&from.coloured);
                place.tokens_symbol.clone_from(&from.tokens_symbol);
                place.numbers = from.numbers.clone().filter(|_| reference.is_none());
                place.shared = from.shared;
                place.label = from.label;
                place.color = from.color;
                place.reference = reference;
                place.position = [at.x, at.y];
            }
            (Node::Transition(s), Node::Transition(t)) => {
                let from = &pattern.transitions[s.0 as usize];
                let transition = &mut net.transitions[t.0 as usize];
                transition.name.clone_from(&from.name);
                transition.priority = from.priority;
                transition.label = from.label;
                transition.color = from.color;
                let bar = turn.orientation(from.orientation);
                if created.contains(&Node::Transition(t)) {
                    transition.orientation = bar;
                } else {
                    // The view of the net keeps its own.
                    transition.set_turn(petri_core::View::Objects, &made, bar);
                }
                transition.delay = from.delay.clone();
                transition.by_colour.clone_from(&from.by_colour);
                transition.per_unit.clone_from(&from.per_unit);
                transition.move_number_source(&|p| place_for(&counterpart, p));
                transition.channels = from.channels;
                transition.probability = from.probability;
                transition.symbols.clone_from(&from.symbols);
                transition.position = [at.x, at.y];
            }
            _ => {}
        }
    }

    derive_arcs(net, pattern, &mine, &counterpart, turn);

    // The instance's own values of the parameters, which set its own nodes, or those of the
    // objects inside it, over what those objects' templates say.
    let mut homes: HashMap<Option<u32>, Vec<Node>> = HashMap::new();
    for (&s, &t) in &counterpart {
        if let Some(home) = home_role(pattern, s) {
            homes.entry(home).or_default().push(t);
        }
    }
    let values: BTreeMap<String, ParameterValue> = net.objects[object.0 as usize].values.clone();
    for parameter in &template.parameters {
        if let Some(value) = values.get(&parameter.name) {
            for scope in scopes(parameter) {
                if let Some(nodes) = homes.get(&scope) {
                    apply(net, nodes, parameter.target, value.clone());
                }
            }
        }
    }

    let kept: HashSet<Node> = counterpart.values().copied().collect();
    let extra: Vec<Node> = mine.into_iter().filter(|n| !kept.contains(n)).collect();
    let mut removed = remove(net, &extra);
    // Objects the template no longer has; what was in them is gone with them.
    let wanted: HashSet<ObjectId> = objects.values().copied().collect();
    let mut gone: Vec<ObjectId> = inner.into_iter().filter(|o| !wanted.contains(o)).collect();
    gone.sort_unstable();
    for &o in gone.iter().rev() {
        let _ = net.remove_object(o);
    }
    removed.objects = gone;
    removed
}

/// Turns instance `object` to `degrees` (clockwise on the screen) around its centre.
pub(crate) fn rotate(net: &mut Net, object: ObjectId, degrees: f32) -> Removed {
    let Some(o) = net.objects.get_mut(object.0 as usize) else {
        return Removed::default();
    };
    o.rotation = degrees.rem_euclid(360.0);
    if o.rotation >= 359.995 {
        o.rotation = 0.0;
    }
    let mut bounds = Rect::NOTHING;
    for n in diagram::nodes_within(net, object) {
        bounds.extend_with(n.position(net));
    }
    let center = if bounds.is_finite() {
        Some(bounds.center())
    } else {
        None
    };
    derive(net, object, center)
}

/// The place of the instance for place `p` of the template.
fn place_for(counterpart: &HashMap<Node, Node>, p: PlaceId) -> Option<PlaceId> {
    match counterpart.get(&Node::Place(p))? {
        Node::Place(p) => Some(*p),
        Node::Transition(_) => None,
    }
}

/// Makes the arcs of the instance's nodes the template's arcs. Arcs that stay keep their place in
/// the list.
fn derive_arcs(
    net: &mut Net,
    pattern: &Net,
    mine: &[Node],
    counterpart: &HashMap<Node, Node>,
    turn: Turn,
) {
    let wanted_from = |a: &Arc| {
        let place = match counterpart.get(&Node::Place(a.place))? {
            Node::Place(p) => *p,
            Node::Transition(_) => return None,
        };
        let transition = match counterpart.get(&Node::Transition(a.transition))? {
            Node::Transition(t) => *t,
            Node::Place(_) => return None,
        };
        let mut arc = Arc {
            place,
            transition,
            bends: turned_bends(a, turn),
            ..a.clone()
        };
        arc.move_number_source(&|p| place_for(counterpart, p));
        Some(arc)
    };
    let mut wanted: Vec<Option<Arc>> = pattern.arcs.iter().map(wanted_from).collect();
    let mut instance: Vec<Node> = mine.to_vec();
    instance.extend(counterpart.values().copied());
    let touches = |a: &Arc| {
        instance.contains(&Node::Place(a.place))
            || instance.contains(&Node::Transition(a.transition))
    };
    let same = |a: &Arc, b: &Arc| {
        (a.place, a.transition, a.direction, &a.kind)
            == (b.place, b.transition, b.direction, &b.kind)
    };
    let mut keep = Vec::with_capacity(net.arcs.len());
    for arc in &mut net.arcs {
        if !touches(arc) {
            keep.push(true);
            continue;
        }
        match wanted
            .iter_mut()
            .find(|w| w.as_ref().is_some_and(|w| same(w, arc)))
        {
            Some(w) => {
                if let Some(w) = w.take() {
                    arc.weight = w.weight;
                    arc.colours = w.colours;
                    arc.number = w.number;
                    arc.weight_symbol = w.weight_symbol;
                    arc.bends.objects = w.bends.objects;
                    arc.bends.objects_ends = w.bends.objects_ends;
                    arc.color = w.color;
                    arc.order = w.order;
                }
                keep.push(true);
            }
            None => keep.push(false),
        }
    }
    let mut flags = keep.into_iter();
    net.arcs.retain(|_| flags.next().unwrap_or(true));
    net.arcs.extend(wanted.into_iter().flatten());
}

/// Removes `nodes` and reports what went, reference places of removed places included.
pub(super) fn remove(net: &mut Net, nodes: &[Node]) -> Removed {
    let places: Vec<PlaceId> = nodes
        .iter()
        .filter_map(|n| match n {
            Node::Place(p) => Some(*p),
            Node::Transition(_) => None,
        })
        .collect();
    let mut transitions: Vec<TransitionId> = nodes
        .iter()
        .filter_map(|n| match n {
            Node::Transition(t) => Some(*t),
            Node::Place(_) => None,
        })
        .collect();
    let mut gone: Vec<PlaceId> = (0..net.places.len())
        .map(diagram::place_id)
        .filter(|p| {
            places.contains(p)
                || net.places[p.0 as usize]
                    .reference
                    .is_some_and(|r| places.contains(&r))
        })
        .collect();
    net.remove_places(&places);
    transitions.sort_unstable();
    transitions.dedup();
    for &t in transitions.iter().rev() {
        let _ = net.remove_transition(t);
    }
    gone.sort_unstable();
    Removed {
        places: gone,
        transitions,
        objects: Vec::new(),
    }
}
