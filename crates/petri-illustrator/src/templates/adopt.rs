//! What is moved or drawn in an instance, taken into it or its template.

use super::turn::{Turn, pattern_center, turned_bends};
use super::{
    inside_instance, instance_root, instances, object_id, object_role, role, tidy_template,
};
use crate::diagram;
use crate::diagram::Node;
use eframe::egui::Vec2;
use petri_core::{Arc, Direction, Net, ObjectId, PlaceId, Template, TransitionId};
use std::collections::{HashMap, HashSet};

/// The key a node of an instance shares with its node in the template: its kind, the role of
/// its object inside the instance (none for the instance's own nodes) and its own role.
pub(super) type NodeKey = (bool, Option<u32>, Option<u32>);

pub(super) fn instance_key(net: &Net, instance: ObjectId, n: Node) -> NodeKey {
    let home = if n.object(net) == Some(instance) {
        None
    } else {
        object_role(net, n)
    };
    (matches!(n, Node::Place(_)), home, role(net, n))
}

pub(super) fn pattern_node_key(pattern: &Net, n: Node) -> NodeKey {
    (
        matches!(n, Node::Place(_)),
        object_role(pattern, n),
        role(pattern, n),
    )
}

/// Nodes of an instance that moved apart from the rest of it (since `before`, the same net with
/// the nodes elsewhere) move in its template instead: every instance of it changes its layout
/// alike, each turned its own way. Returns whether a template changed.
pub(crate) fn adopt_moves(net: &mut Net, before: &Net) -> bool {
    if net.view != before.view
        || net.places.len() != before.places.len()
        || net.transitions.len() != before.transitions.len()
        || net.objects.len() != before.objects.len()
    {
        return false;
    }
    let close = |a: Vec2, b: Vec2| (a - b).length() < 0.01;
    let mut changed = false;
    // Instances that followed a moved node here: their nodes moved by the template.
    let mut followed: HashSet<ObjectId> = HashSet::new();
    for i in 0..net.objects.len() {
        let object = object_id(i);
        let Some(name) = net.objects[i].template.clone() else {
            continue;
        };
        if net.view == petri_core::View::Net
            || followed.contains(&object)
            || inside_instance(net, object)
            || before.objects[i].template.as_ref() != Some(&name)
            || before.objects[i].rotation != net.objects[i].rotation
        {
            continue;
        }
        let nodes = diagram::nodes_within(net, object);
        let deltas: Vec<Vec2> = nodes
            .iter()
            .map(|&n| n.position(net) - n.position(before))
            .collect();
        // What the instance as a whole did: the delta most of its nodes share, staying put when
        // it is a tie.
        let count = |d: Vec2| deltas.iter().filter(|&&e| close(d, e)).count();
        let mut whole = Vec2::ZERO;
        for &d in &deltas {
            if count(d) > count(whole) {
                whole = d;
            }
        }
        let moved: Vec<(Node, Vec2)> = nodes
            .iter()
            .zip(&deltas)
            .filter(|&(_, &d)| !close(d, whole))
            .map(|(&n, &d)| (n, d - whole))
            .collect();
        let Some(t) = net.templates.iter().position(|t| t.name == name) else {
            continue;
        };
        let turn = Turn::new(net.objects[i].rotation);
        for (n, d) in moved {
            let key = instance_key(net, object, n);
            let pattern = &net.templates[t].net;
            let Some(s) = diagram::nodes(pattern).find(|&s| pattern_node_key(pattern, s) == key)
            else {
                continue;
            };
            let from = s.position(pattern);
            let to = turn.snap((from + turn.undo(d)).to_vec2()).to_pos2();
            let step = to - from;
            if step == Vec2::ZERO {
                // Too short a move for the template's grid: the node stays where it was.
                n.set_position(net, n.position(before) + whole);
                continue;
            }
            s.set_position(&mut net.templates[t].net, to);
            changed = true;
            for j in instances(net, &name) {
                if inside_instance(net, j) {
                    continue;
                }
                followed.insert(j);
                let turn = Turn::new(net.objects[j.0 as usize].rotation);
                for m in diagram::nodes_within(net, j) {
                    if instance_key(net, j, m) == key {
                        let start = if j == object {
                            m.position(before) + whole
                        } else {
                            m.position(net)
                        };
                        m.set_position(net, start + turn.snap(turn.apply(step)));
                    }
                }
            }
        }
    }
    changed
}

/// Sets where the name of `n`, a node of `instance`, is drawn: in the template it comes from, so in
/// every instance of it. Returns whether there is one.
pub(crate) fn set_template_label(
    net: &mut Net,
    instance: ObjectId,
    n: Node,
    label: petri_core::LabelPosition,
) -> bool {
    let Some((t, s)) = node_in_template(net, instance, n) else {
        return false;
    };
    s.set_label(&mut net.templates[t].net, label);
    true
}

/// Sets whether `p`, a place of `instance`, is one for all the copies of its object: in the
/// template it comes from. Returns whether there is one.
pub(crate) fn set_template_shared(
    net: &mut Net,
    instance: ObjectId,
    p: PlaceId,
    shared: bool,
) -> bool {
    let Some((t, Node::Place(s))) = node_in_template(net, instance, Node::Place(p)) else {
        return false;
    };
    net.templates[t].net.places[s.0 as usize].shared = shared;
    true
}

/// The template that `n`, a node of `instance`, is drawn in, and the node there it comes from.
fn node_in_template(net: &Net, instance: ObjectId, n: Node) -> Option<(usize, Node)> {
    let template = |net: &Net, name: &Option<String>| {
        (net.templates.iter()).position(|t| Some(&t.name) == name.as_ref())
    };
    let mut t = template(net, &net.objects[instance.0 as usize].template)?;
    let mut key = instance_key(net, instance, n);
    // A template may hold instances of others: down to the one the node is drawn in.
    for _ in 0..=net.templates.len() {
        let pattern = &net.templates[t].net;
        let s = diagram::nodes(pattern).find(|&s| pattern_node_key(pattern, s) == key)?;
        let inner = s.object(pattern).and_then(|o| instance_root(pattern, o));
        let deeper =
            inner.and_then(|o| Some((o, template(net, &pattern.objects[o.0 as usize].template)?)));
        let Some((o, next)) = deeper else {
            return Some((t, s));
        };
        key = instance_key(pattern, o, s);
        t = next;
    }
    None
}

/// Colours of an instance's nodes changed since `before` go to the templates they are drawn in;
/// `derive` brings them to all the instances.
fn adopt_colors(net: &mut Net, before: &Net) -> bool {
    if net.places.len() != before.places.len() || net.transitions.len() != before.transitions.len()
    {
        return false;
    }
    let mut changed = false;
    let all: Vec<Node> = diagram::nodes(net).collect();
    for n in all {
        let color = n.color(net);
        if color == n.color(before) || n.object(net) != n.object(before) {
            continue;
        }
        let Some(object) = n.object(net).and_then(|o| instance_root(net, o)) else {
            continue;
        };
        if net.objects[object.0 as usize].template != before.objects[object.0 as usize].template {
            continue;
        }
        if let Some((t, s)) = node_in_template(net, object, n) {
            *s.color_mut(&mut net.templates[t].net) = color;
            changed = true;
        }
    }
    changed
}

/// Bends, colours and orders of an instance's arcs changed since `before` go to its template, and from
/// there to all its instances; the view of the net has bends of its own. Returns whether a
/// template changed.
pub(crate) fn adopt_arcs(net: &mut Net, before: &Net) -> bool {
    if net.view != before.view
        || net.arcs.len() != before.arcs.len()
        || net.objects.len() != before.objects.len()
    {
        return false;
    }
    let mut changed = adopt_colors(net, before);
    for i in 0..net.arcs.len() {
        let (arc, old) = (&net.arcs[i], &before.arcs[i]);
        let bent = net.view != petri_core::View::Net
            && (&arc.bends.objects, arc.bends.objects_ends)
                != (&old.bends.objects, old.bends.objects_ends);
        let painted = (arc.color, arc.order) != (old.color, old.order);
        if !(bent || painted) || (arc.place, arc.transition) != (old.place, old.transition) {
            continue;
        }
        let Some(object) =
            (Node::Transition(arc.transition).object(net)).and_then(|o| instance_root(net, o))
        else {
            continue;
        };
        let o = &net.objects[object.0 as usize];
        let was = &before.objects[object.0 as usize];
        if o.template != was.template || o.rotation != was.rotation {
            continue;
        }
        let name = o.template.clone();
        let Some(t) = (net.templates.iter()).position(|t| Some(&t.name) == name.as_ref()) else {
            continue;
        };
        // An arc by the keys of its ends, its direction and kind.
        let key = |net: &Net, o: ObjectId, a: &Arc| {
            (
                instance_key(net, o, Node::Place(a.place)),
                instance_key(net, o, Node::Transition(a.transition)),
                a.direction,
                a.kind.clone(),
            )
        };
        let wanted = key(net, object, arc);
        let pattern = &net.templates[t].net;
        let Some(s) = pattern.arcs.iter().position(|a| {
            (
                pattern_node_key(pattern, Node::Place(a.place)),
                pattern_node_key(pattern, Node::Transition(a.transition)),
                a.direction,
                a.kind.clone(),
            ) == wanted
        }) else {
            continue;
        };
        let turn = Turn::new(o.rotation);
        let back = |b: &[f32; 2]| {
            let v = turn.undo(Vec2::new(b[0], b[1]));
            [v.x, v.y]
        };
        let bends: Vec<[f32; 2]> = arc.bends.objects.iter().map(back).collect();
        let ends = arc.bends.objects_ends.map(|b| back(&b));
        let (color, order) = (arc.color, arc.order);
        let source = &mut net.templates[t].net.arcs[s];
        if bent {
            source.bends.objects = bends;
            source.bends.objects_ends = ends;
        }
        if painted {
            source.color = color;
            source.order = order;
        }
        changed = true;
        // Every instance at once, as `derive` makes them.
        for j in 0..net.arcs.len() {
            let Some(root) = (Node::Transition(net.arcs[j].transition).object(net))
                .and_then(|o| instance_root(net, o))
                .filter(|r| net.objects[r.0 as usize].template == name)
            else {
                continue;
            };
            if key(net, root, &net.arcs[j]) == wanted {
                let turn = Turn::new(net.objects[root.0 as usize].rotation);
                let source = &net.templates[t].net.arcs[s];
                if bent {
                    let turned = turned_bends(source, turn);
                    net.arcs[j].bends.objects = turned.objects;
                    net.arcs[j].bends.objects_ends = turned.objects_ends;
                }
                if painted {
                    net.arcs[j].color = source.color;
                    net.arcs[j].order = source.order;
                }
            }
        }
    }
    changed
}

/// Makes templates of linked copies from older files (objects naming a template the net does not
/// have): the first copy becomes the template, keeping the roles.
pub(crate) fn adopt_linked_copies(net: &mut Net) {
    let names: Vec<String> = net
        .objects
        .iter()
        .filter_map(|o| o.template.clone())
        .filter(|t| net.template(t).is_none())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    for name in names {
        let Some(&first) = instances(net, &name).first() else {
            continue;
        };
        let mut template = Template {
            name: name.clone(),
            ..Template::default()
        };
        let mine = diagram::members(net, first);
        let mut map = HashMap::new();
        for &n in &mine {
            match n {
                Node::Place(p) => {
                    let mut place = net.places[p.0 as usize].clone();
                    place.object = None;
                    place.copy_references.clear();
                    place.line = petri_core::LinkLine::default();
                    if let Some(r) = place.reference
                        && Node::Place(r).object(net) != Some(first)
                    {
                        place.reference = None;
                        place.name = net.place_name(p).to_owned();
                        if let Some(role) = place.role {
                            template.inputs.push(role);
                        }
                    }
                    template.net.places.push(place);
                    map.insert(
                        n,
                        Node::Place(diagram::place_id(template.net.places.len() - 1)),
                    );
                }
                Node::Transition(t) => {
                    let mut transition = net.transitions[t.0 as usize].clone();
                    transition.object = None;
                    template.net.transitions.push(transition);
                    map.insert(
                        n,
                        Node::Transition(diagram::transition_id(
                            template.net.transitions.len() - 1,
                        )),
                    );
                }
            }
        }
        for place in &mut template.net.places {
            if let Some(r) = place.reference
                && let Some(Node::Place(c)) = map.get(&Node::Place(r))
            {
                place.reference = Some(*c);
            }
        }
        for arc in &net.arcs {
            if let (Some(Node::Place(p)), Some(Node::Transition(t))) = (
                map.get(&Node::Place(arc.place)),
                map.get(&Node::Transition(arc.transition)),
            ) {
                template.net.arcs.push(Arc {
                    place: *p,
                    transition: *t,
                    ..arc.clone()
                });
            }
        }
        template.net.move_number_sources(&|p| {
            let to = |p| map.get(&Node::Place(p));
            match to(p).or_else(|| to(net.resolve(p)))? {
                Node::Place(p) => Some(*p),
                Node::Transition(_) => None,
            }
        });
        let center = pattern_center(&template.net);
        for place in &mut template.net.places {
            place.position = [place.position[0] - center.x, place.position[1] - center.y];
        }
        for t in &mut template.net.transitions {
            t.position = [t.position[0] - center.x, t.position[1] - center.y];
        }
        tidy_template(&mut template);
        net.templates.push(template);
    }
}

/// Arcs are kept in the selection by their ends and kind, as their indices may change.
pub(crate) fn arc_key(net: &Net, i: usize) -> Option<(PlaceId, TransitionId, Direction, String)> {
    net.arcs
        .get(i)
        .map(|a| (a.place, a.transition, a.direction, a.kind.clone()))
}
