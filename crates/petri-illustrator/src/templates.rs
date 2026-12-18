//! Templates of Petri objects, and their instances in the net.
//!
//! A template is a small net of its own ([`Template`]). An instance is a Petri object whose
//! `template` names it; its nodes have the roles of the template's nodes. [`derive()`] makes an
//! instance what its template says: the same nodes, arcs and layout (around where the instance
//! is), with the template's parameters set to the instance's values. What an instance keeps of its
//! own: its name, priority, folding, position, parameter values, and where its inputs are
//! connected (an input is a place of the template that each instance connects to a place outside
//! it, making it a reference place there).

use std::collections::{BTreeMap, HashMap, HashSet};

use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::{
    Arc, Direction, Net, ObjectId, Parameter, ParameterTarget, ParameterValue, PlaceId, Template,
    TransitionId,
};

use crate::diagram::{self, Node};

/// Nodes a change removed, by their ids before it.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Removed {
    pub(crate) places: Vec<PlaceId>,
    pub(crate) transitions: Vec<TransitionId>,
}

impl Removed {
    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.places.is_empty() && self.transitions.is_empty()
    }

    fn extend(&mut self, other: Self) {
        // Later removals count ids after the earlier ones: bring them back to the ids before.
        let back = |gone: &[u32], mut id: u32| {
            let mut sorted: Vec<u32> = gone.to_vec();
            sorted.sort_unstable();
            for g in sorted {
                if g <= id {
                    id += 1;
                }
            }
            id
        };
        let places: Vec<u32> = self.places.iter().map(|p| p.0).collect();
        let transitions: Vec<u32> = self.transitions.iter().map(|t| t.0).collect();
        self.places
            .extend(other.places.iter().map(|p| PlaceId(back(&places, p.0))));
        self.transitions.extend(
            other
                .transitions
                .iter()
                .map(|t| TransitionId(back(&transitions, t.0))),
        );
        self.places.sort_unstable();
        self.transitions.sort_unstable();
    }

    /// Where `node` is after the removal, if it is still there.
    pub(crate) fn remap(&self, node: Node) -> Option<Node> {
        let shift = |gone: &[u32], id: u32| {
            (!gone.contains(&id))
                .then(|| id - u32::try_from(gone.iter().filter(|&&g| g < id).count()).unwrap_or(0))
        };
        match node {
            Node::Place(p) => {
                let gone: Vec<u32> = self.places.iter().map(|p| p.0).collect();
                shift(&gone, p.0).map(|id| Node::Place(PlaceId(id)))
            }
            Node::Transition(t) => {
                let gone: Vec<u32> = self.transitions.iter().map(|t| t.0).collect();
                shift(&gone, t.0).map(|id| Node::Transition(TransitionId(id)))
            }
        }
    }
}

fn object_id(i: usize) -> ObjectId {
    ObjectId(u32::try_from(i).unwrap_or(u32::MAX))
}

/// The instances of the template named `template`, in object order.
pub(crate) fn instances(net: &Net, template: &str) -> Vec<ObjectId> {
    net.objects
        .iter()
        .enumerate()
        .filter(|(_, o)| o.template.as_deref() == Some(template))
        .map(|(i, _)| object_id(i))
        .collect()
}

/// Whether `node` is a node of an instance: its structure comes from a template.
pub(crate) fn in_instance(net: &Net, node: Node) -> bool {
    node.exists(net)
        && node
            .object(net)
            .and_then(|o| net.objects.get(o.0 as usize))
            .is_some_and(|o| o.template.is_some())
}

/// The instance `object` is, with its template, if it is one.
pub(crate) fn template_of(net: &Net, object: ObjectId) -> Option<&Template> {
    let name = net.objects.get(object.0 as usize)?.template.as_deref()?;
    net.template(name)
}

fn role(net: &Net, node: Node) -> Option<u32> {
    match node {
        Node::Place(p) => net.places[p.0 as usize].role,
        Node::Transition(t) => net.transitions[t.0 as usize].role,
    }
}

fn set_role(net: &mut Net, node: Node, role: Option<u32>) {
    match node {
        Node::Place(p) => net.places[p.0 as usize].role = role,
        Node::Transition(t) => net.transitions[t.0 as usize].role = role,
    }
}

/// Gives the nodes of a template's net that have none (new ones) a role of their own, and drops
/// the inputs and parameters whose nodes are gone.
pub(crate) fn tidy_template(template: &mut Template) {
    let net = &mut template.net;
    let mut next = net
        .places
        .iter()
        .filter_map(|p| p.role)
        .chain(net.transitions.iter().filter_map(|t| t.role))
        .max()
        .map_or(0, |r| r + 1);
    let mut seen = HashSet::new();
    for node in diagram::nodes(net).collect::<Vec<_>>() {
        let key = (matches!(node, Node::Place(_)), role(net, node));
        if key.1.is_none() || !seen.insert(key) {
            set_role(net, node, Some(next));
            next += 1;
        }
    }
    let places: HashSet<u32> = net.places.iter().filter_map(|p| p.role).collect();
    let transitions: HashSet<u32> = net.transitions.iter().filter_map(|t| t.role).collect();
    template.inputs.retain(|r| places.contains(r));
    template.inputs.sort_unstable();
    template.inputs.dedup();
    template.parameters.retain(|p| match p.target {
        ParameterTarget::Delay { transition }
        | ParameterTarget::Priority { transition }
        | ParameterTarget::Channels { transition } => transitions.contains(&transition),
        ParameterTarget::Tokens { place } => places.contains(&place),
        ParameterTarget::Weight {
            place,
            transition,
            direction,
        } => arc_of(&template.net, place, transition, direction).is_some(),
    });
    // A template has no objects or templates of its own, and inputs are plain places in it.
    template.net.objects.clear();
    template.net.templates.clear();
    for place in &mut template.net.places {
        place.object = None;
    }
    for t in &mut template.net.transitions {
        t.object = None;
    }
}

fn place_by_role(net: &Net, role: u32) -> Option<PlaceId> {
    net.places
        .iter()
        .position(|p| p.role == Some(role))
        .map(diagram::place_id)
}

fn transition_by_role(net: &Net, role: u32) -> Option<TransitionId> {
    net.transitions
        .iter()
        .position(|t| t.role == Some(role))
        .map(diagram::transition_id)
}

fn arc_of(net: &Net, place: u32, transition: u32, direction: Direction) -> Option<usize> {
    let p = place_by_role(net, place)?;
    let t = transition_by_role(net, transition)?;
    net.arcs
        .iter()
        .position(|a| a.place == p && a.transition == t && a.direction == direction)
}

/// The value `parameter` has in the template itself.
pub(crate) fn template_value(template: &Template, parameter: &Parameter) -> Option<ParameterValue> {
    let net = &template.net;
    let transition = |r| transition_by_role(net, r).map(|t| &net.transitions[t.0 as usize]);
    Some(match parameter.target {
        ParameterTarget::Delay { transition: r } => {
            ParameterValue::Delay(transition(r)?.delay.clone())
        }
        ParameterTarget::Priority { transition: r } => {
            ParameterValue::Number(transition(r)?.priority)
        }
        ParameterTarget::Channels { transition: r } => {
            ParameterValue::Channels(transition(r)?.channels)
        }
        ParameterTarget::Tokens { place } => {
            ParameterValue::Tokens(net.places[place_by_role(net, place)?.0 as usize].initial_tokens)
        }
        ParameterTarget::Weight {
            place,
            transition,
            direction,
        } => ParameterValue::Number(net.arcs[arc_of(net, place, transition, direction)?].weight),
    })
}

/// Sets `value` in `net` (an instance's nodes, found by role among `nodes`).
fn apply(net: &mut Net, nodes: &[Node], target: ParameterTarget, value: ParameterValue) {
    let find = |net: &Net, place: bool, r: u32| {
        nodes
            .iter()
            .copied()
            .find(|&n| matches!(n, Node::Place(_)) == place && role(net, n) == Some(r))
    };
    match (target, value) {
        (ParameterTarget::Delay { transition }, ParameterValue::Delay(d)) => {
            if let Some(Node::Transition(t)) = find(net, false, transition) {
                net.transitions[t.0 as usize].delay = d;
            }
        }
        (ParameterTarget::Priority { transition }, ParameterValue::Number(p)) => {
            if let Some(Node::Transition(t)) = find(net, false, transition) {
                net.transitions[t.0 as usize].priority = p;
            }
        }
        (ParameterTarget::Channels { transition }, ParameterValue::Channels(c)) => {
            if let Some(Node::Transition(t)) = find(net, false, transition) {
                net.transitions[t.0 as usize].channels = c;
            }
        }
        (ParameterTarget::Tokens { place }, ParameterValue::Tokens(n)) => {
            if let Some(Node::Place(p)) = find(net, true, place) {
                net.places[p.0 as usize].initial_tokens = n;
            }
        }
        (
            ParameterTarget::Weight {
                place,
                transition,
                direction,
            },
            ParameterValue::Number(w),
        ) => {
            if let (Some(Node::Place(p)), Some(Node::Transition(t))) =
                (find(net, true, place), find(net, false, transition))
                && let Some(arc) = net
                    .arcs
                    .iter_mut()
                    .find(|a| a.place == p && a.transition == t && a.direction == direction)
            {
                arc.weight = w;
            }
        }
        _ => {}
    }
}

/// Makes every instance what its template says. Instances of a template that is gone become
/// plain objects. Returns the nodes it removed, so that a selection can follow.
pub(crate) fn derive_all(net: &mut Net) -> Removed {
    let mut removed = Removed::default();
    for i in 0..net.objects.len() {
        let object = object_id(i);
        let Some(name) = net.objects[i].template.clone() else {
            continue;
        };
        if net.template(&name).is_none() {
            net.objects[i].template = None;
            net.objects[i].values.clear();
            continue;
        }
        removed.extend(derive(net, object, None));
    }
    // Fields bound to symbols take their values last, over the instances' own values. A
    // problem (a missing symbol) leaves the field as it is; validation reports it.
    let _ = net.apply_symbols();
    removed
}

/// Makes `object` what its template says. `origin`, if given, is where the template's centre goes;
/// otherwise the instance stays where it is.
pub(crate) fn derive(net: &mut Net, object: ObjectId, origin: Option<Pos2>) -> Removed {
    let Some(template) = template_of(net, object).cloned() else {
        return Removed::default();
    };
    let pattern = &template.net;
    let mine = diagram::members(net, object);
    let key = |net: &Net, n: Node| (matches!(n, Node::Place(_)), role(net, n));
    let mut by_role: HashMap<(bool, Option<u32>), Node> = HashMap::new();
    for &n in &mine {
        if role(net, n).is_some() {
            by_role.entry(key(net, n)).or_insert(n);
        }
    }
    let template_nodes: Vec<Node> = diagram::nodes(pattern).collect();

    // Where the instance is: around a node it shares with the template, or at `origin`.
    let offset = match origin {
        Some(at) => at - pattern_center(pattern),
        None => template_nodes
            .iter()
            .find_map(|&s| {
                by_role
                    .get(&key(pattern, s))
                    .map(|&t| t.position(net) - s.position(pattern))
            })
            .unwrap_or_else(|| {
                // No node in common (all were replaced): keep the instance's centre.
                let mut bounds = Rect::NOTHING;
                for &n in &mine {
                    bounds.extend_with(n.position(net));
                }
                if bounds.is_finite() {
                    bounds.center() - pattern_center(pattern)
                } else {
                    Vec2::ZERO
                }
            }),
    };

    // A node of the instance for every node of the template.
    let mut counterpart: HashMap<Node, Node> = HashMap::new();
    for &s in &template_nodes {
        let t = match by_role.get(&key(pattern, s)) {
            Some(&t) => t,
            None => {
                let t = match s {
                    Node::Place(_) => Node::Place(net.add_place("", 0)),
                    Node::Transition(_) => Node::Transition(net.add_transition("", 0)),
                };
                t.set_object(net, Some(object));
                set_role(net, t, role(pattern, s));
                t
            }
        };
        counterpart.insert(s, t);
    }

    for (&s, &t) in &counterpart {
        let at = s.position(pattern) + offset;
        match (s, t) {
            (Node::Place(s), Node::Place(t)) => {
                let from = &pattern.places[s.0 as usize];
                let input = from.role.is_some_and(|r| template.inputs.contains(&r));
                let reference = if input {
                    // Connected by the instance, to a place outside it (or not at all).
                    net.places[t.0 as usize]
                        .reference
                        .filter(|r| Node::Place(*r).object(net) != Some(object))
                } else {
                    from.reference
                        .and_then(|r| counterpart.get(&Node::Place(r)))
                        .and_then(|n| match n {
                            Node::Place(p) => Some(*p),
                            Node::Transition(_) => None,
                        })
                };
                let place = &mut net.places[t.0 as usize];
                place.name.clone_from(&from.name);
                place.initial_tokens = from.initial_tokens;
                place.tokens_symbol.clone_from(&from.tokens_symbol);
                place.label = from.label;
                place.reference = reference;
                place.position = [at.x, at.y];
            }
            (Node::Transition(s), Node::Transition(t)) => {
                let from = &pattern.transitions[s.0 as usize];
                let transition = &mut net.transitions[t.0 as usize];
                transition.name.clone_from(&from.name);
                transition.priority = from.priority;
                transition.label = from.label;
                transition.orientation = from.orientation;
                transition.delay = from.delay.clone();
                transition.channels = from.channels;
                transition.probability = from.probability;
                transition.symbols.clone_from(&from.symbols);
                transition.position = [at.x, at.y];
            }
            _ => {}
        }
    }

    derive_arcs(net, pattern, &mine, &counterpart);

    // The instance's own values of the parameters.
    let nodes: Vec<Node> = counterpart.values().copied().collect();
    let values: BTreeMap<String, ParameterValue> = net.objects[object.0 as usize].values.clone();
    for parameter in &template.parameters {
        if let Some(value) = values.get(&parameter.name) {
            apply(net, &nodes, parameter.target, value.clone());
        }
    }

    let kept: HashSet<Node> = counterpart.values().copied().collect();
    let extra: Vec<Node> = mine.into_iter().filter(|n| !kept.contains(n)).collect();
    remove(net, &extra)
}

fn pattern_center(pattern: &Net) -> Pos2 {
    diagram::center(pattern).unwrap_or(Pos2::ZERO)
}

/// Makes the arcs of the instance's nodes the template's arcs. Arcs that stay keep their place in
/// the list.
fn derive_arcs(net: &mut Net, pattern: &Net, mine: &[Node], counterpart: &HashMap<Node, Node>) {
    let wanted_from = |a: &Arc| {
        let place = match counterpart.get(&Node::Place(a.place))? {
            Node::Place(p) => *p,
            Node::Transition(_) => return None,
        };
        let transition = match counterpart.get(&Node::Transition(a.transition))? {
            Node::Transition(t) => *t,
            Node::Place(_) => return None,
        };
        Some(Arc {
            place,
            transition,
            ..a.clone()
        })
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
                    arc.weight_symbol = w.weight_symbol;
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
fn remove(net: &mut Net, nodes: &[Node]) -> Removed {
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
    }
}

/// A name `Prefix N` not used by any object.
fn instance_name(net: &Net, template: &str) -> String {
    diagram::unique_name(
        &format!("{template} "),
        net.objects.iter().map(|o| o.name.as_str()),
    )
}

/// Adds an instance of template `index` with its centre at `at`. Returns it.
pub(crate) fn place_instance(net: &mut Net, index: usize, at: Pos2) -> Option<ObjectId> {
    let name = net.templates.get(index)?.name.clone();
    let object = net.add_object(instance_name(net, &name), 0);
    net.objects[object.0 as usize].template = Some(name);
    derive(net, object, Some(at));
    Some(object)
}

/// A template name `base`, or `base 2`, … if taken.
fn template_name(net: &Net, base: &str) -> String {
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

/// Makes a template of `object`'s nodes and makes `object` its first instance. Places outside
/// it that its transitions use (directly, or through reference places) become inputs, connected
/// to those places in this instance. Returns the template's index.
pub(crate) fn from_object(net: &mut Net, object: ObjectId) -> Option<(usize, Carried)> {
    let o = net.objects.get(object.0 as usize)?;
    if o.template.is_some() {
        return None;
    }
    let name = template_name(net, &o.name.clone());
    let mine = diagram::members(net, object);
    let inside = |net: &Net, p: PlaceId| Node::Place(p).object(net) == Some(object);

    let mut template = Template {
        name: name.clone(),
        ..Template::default()
    };
    let pattern = &mut template.net;
    pattern.name.clone_from(&name);
    let mut map: HashMap<Node, Node> = HashMap::new();
    let mut next_role = 0;
    let mut connections: Vec<(u32, PlaceId)> = Vec::new();
    for &n in &mine {
        let copy = match n {
            Node::Place(p) => {
                let mut place = net.places[p.0 as usize].clone();
                place.object = None;
                place.role = Some(next_role);
                if let Some(target) = place.reference
                    && !inside(net, target)
                {
                    // A reference to another object's place: an input.
                    place.name = net.place_name(target).to_owned();
                    place.reference = None;
                    template.inputs.push(next_role);
                    connections.push((next_role, target));
                }
                pattern.places.push(place);
                Node::Place(diagram::place_id(pattern.places.len() - 1))
            }
            Node::Transition(t) => {
                let mut transition = net.transitions[t.0 as usize].clone();
                transition.object = None;
                transition.role = Some(next_role);
                pattern.transitions.push(transition);
                Node::Transition(diagram::transition_id(pattern.transitions.len() - 1))
            }
        };
        set_role(net, n, Some(next_role));
        next_role += 1;
        map.insert(n, copy);
    }
    // References inside the object, to the copies.
    for place in &mut pattern.places {
        if let Some(r) = place.reference
            && let Some(Node::Place(c)) = map.get(&Node::Place(r))
        {
            place.reference = Some(*c);
        }
    }
    let mut carried = Carried::default();
    let mut outside_inputs: HashMap<PlaceId, PlaceId> = HashMap::new();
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
                let outside = net.resolve(arc.place);
                let input = *outside_inputs.entry(outside).or_insert_with(|| {
                    let mut place = net.places[outside.0 as usize].clone();
                    place.object = None;
                    place.reference = None;
                    place.role = Some(next_role);
                    place.position = [
                        net.places[arc.place.0 as usize].position[0],
                        net.places[arc.place.0 as usize].position[1],
                    ];
                    template.inputs.push(next_role);
                    connections.push((next_role, outside));
                    next_role += 1;
                    pattern.places.push(place);
                    diagram::place_id(pattern.places.len() - 1)
                });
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
    // The pattern is centred on the origin.
    let center = pattern_center(pattern);
    for place in &mut pattern.places {
        place.position = [place.position[0] - center.x, place.position[1] - center.y];
    }
    for t in &mut pattern.transitions {
        t.position = [t.position[0] - center.x, t.position[1] - center.y];
    }
    tidy_template(&mut template);
    net.templates.push(template);
    net.objects[object.0 as usize].template = Some(name);
    derive(net, object, None);
    connect_inputs(net, object, &connections);
    derive(net, object, None);
    Some((net.templates.len() - 1, carried))
}

/// Connects the inputs of `object` with these roles to these places.
fn connect_inputs(net: &mut Net, object: ObjectId, connections: &[(u32, PlaceId)]) {
    for &(r, target) in connections {
        let node = diagram::members(net, object)
            .into_iter()
            .find(|&n| matches!(n, Node::Place(_)) && role(net, n) == Some(r));
        if let Some(Node::Place(p)) = node {
            net.places[p.0 as usize].reference = Some(net.resolve(target));
        }
    }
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
                    if let Some(r) = place.reference
                        && Node::Place(r).object(net) != Some(first)
                    {
                        place.reference = None;
                        place.name = net.place_name(r).to_owned();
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

/// Removes template `index`; its instances stay as plain objects.
pub(crate) fn remove_template(net: &mut Net, index: usize) {
    if index >= net.templates.len() {
        return;
    }
    let name = net.templates.remove(index).name;
    for object in &mut net.objects {
        if object.template.as_deref() == Some(name.as_str()) {
            object.template = None;
            object.values.clear();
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
    for object in &mut net.objects {
        if object.template.as_deref() == Some(old.as_str()) {
            object.template = Some(name.to_owned());
        }
    }
}

/// Stops `object` being an instance: it keeps its nodes, as a plain object.
pub(crate) fn unlink(net: &mut Net, object: ObjectId) {
    if let Some(o) = net.objects.get_mut(object.0 as usize) {
        o.template = None;
        o.values.clear();
    }
}

/// Arcs are kept in the selection by their ends and kind, as their indices may change.
pub(crate) fn arc_key(net: &Net, i: usize) -> Option<(PlaceId, TransitionId, Direction, String)> {
    net.arcs
        .get(i)
        .map(|a| (a.place, a.transition, a.direction, a.kind.clone()))
}

/// A default name for a parameter of `target` in `template`.
pub(crate) fn parameter_name(template: &Template, target: ParameterTarget) -> String {
    let net = &template.net;
    let t =
        |r| transition_by_role(net, r).map_or("?", |t| net.transitions[t.0 as usize].name.as_str());
    let p = |r| place_by_role(net, r).map_or("?", |p| net.places[p.0 as usize].name.as_str());
    let base = match target {
        ParameterTarget::Delay { transition } => format!("{} delay", t(transition)),
        ParameterTarget::Priority { transition } => format!("{} priority", t(transition)),
        ParameterTarget::Channels { transition } => format!("{} channels", t(transition)),
        ParameterTarget::Tokens { place } => format!("{} tokens", p(place)),
        ParameterTarget::Weight {
            place,
            transition,
            direction,
        } => match direction {
            Direction::Input => format!("{} → {} weight", p(place), t(transition)),
            Direction::Output => format!("{} → {} weight", t(transition), p(place)),
        },
    };
    if template.parameters.iter().all(|q| q.name != base) {
        return base;
    }
    (2..)
        .map(|n| format!("{base} {n}"))
        .find(|n| template.parameters.iter().all(|q| &q.name != n))
        .unwrap_or(base)
}

/// The parameter of `template` for `target`, if it has one.
pub(crate) fn parameter_for(template: &Template, target: ParameterTarget) -> Option<usize> {
    template.parameters.iter().position(|p| p.target == target)
}

/// Makes `target` a parameter of `template`, or not.
pub(crate) fn set_parameter(template: &mut Template, target: ParameterTarget, on: bool) {
    match (parameter_for(template, target), on) {
        (None, true) => {
            let name = parameter_name(template, target);
            template.parameters.push(Parameter { name, target });
        }
        (Some(i), false) => {
            template.parameters.remove(i);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use petri_core::{ArcKindRegistry, Delay};

    use super::*;
    use crate::diagram::{add_place, add_reference, add_transition, connect, make_object};

    /// A dispatcher with two queues, and a cashier object serving the first one through a
    /// reference place.
    fn bank() -> (Net, ObjectId, PlaceId, PlaceId) {
        let mut net = Net::new("bank");
        let q1 = add_place(&mut net, Pos2::new(0.0, 0.0));
        let q2 = add_place(&mut net, Pos2::new(0.0, 100.0));
        make_object(&mut net, &[q1, q2]);
        let (Node::Place(q1), Node::Place(q2)) = (q1, q2) else {
            unreachable!()
        };
        let serve = add_transition(&mut net, Pos2::new(300.0, 0.0));
        let done = add_place(&mut net, Pos2::new(380.0, 0.0));
        let cashier = make_object(&mut net, &[serve, done]);
        let queue = add_reference(&mut net, q1, Some(cashier));
        connect(&mut net, Node::Place(queue), serve, "standard");
        connect(&mut net, serve, done, "standard");
        net.objects[cashier.0 as usize].name = "Cashier".into();
        (net, cashier, q1, q2)
    }

    fn serve_of(net: &Net, o: ObjectId) -> TransitionId {
        diagram::members(net, o)
            .into_iter()
            .find_map(|n| match n {
                Node::Transition(t) => Some(t),
                Node::Place(_) => None,
            })
            .unwrap()
    }

    fn input_of(net: &Net, o: ObjectId) -> PlaceId {
        let template = template_of(net, o).unwrap();
        let r = template.inputs[0];
        diagram::members(net, o)
            .into_iter()
            .find_map(|n| match n {
                Node::Place(p) if net.places[p.0 as usize].role == Some(r) => Some(p),
                _ => None,
            })
            .unwrap()
    }

    #[test]
    fn a_template_from_an_object_has_its_references_as_inputs() {
        let (mut net, cashier, q1, _) = bank();
        let (index, carried) = from_object(&mut net, cashier).unwrap();
        assert_eq!(carried, Carried::default());
        let template = &net.templates[index];
        assert_eq!(template.name, "Cashier");
        assert_eq!(template.net.places.len(), 2);
        assert_eq!(template.inputs.len(), 1);
        assert!(template.net.places.iter().all(|p| p.reference.is_none()));
        // The object is the first instance, still connected to the same queue.
        assert_eq!(instances(&net, "Cashier"), [cashier]);
        assert_eq!(net.resolve(input_of(&net, cashier)), q1);
        net.validate(&ArcKindRegistry::with_builtins()).unwrap();
    }

    #[test]
    fn an_arc_to_an_outside_place_becomes_an_input() {
        let mut net = Net::new("arcs");
        let outside = add_place(&mut net, Pos2::new(0.0, 0.0));
        let t = add_transition(&mut net, Pos2::new(100.0, 0.0));
        let inner = add_place(&mut net, Pos2::new(200.0, 0.0));
        let o = make_object(&mut net, &[t, inner]);
        connect(&mut net, outside, t, "standard");
        connect(&mut net, t, inner, "standard");
        let (index, _) = from_object(&mut net, o).unwrap();
        assert_eq!(net.templates[index].inputs.len(), 1);
        let Node::Place(outside) = outside else {
            unreachable!()
        };
        assert_eq!(net.resolve(input_of(&net, o)), outside);
        assert_eq!(net.arcs.len(), 2);
        net.validate(&ArcKindRegistry::with_builtins()).unwrap();
    }

    #[test]
    fn instances_follow_their_template_and_keep_their_own() {
        let (mut net, cashier, q1, q2) = bank();
        let (index, _) = from_object(&mut net, cashier).unwrap();
        let second = place_instance(&mut net, index, Pos2::new(300.0, 300.0)).unwrap();
        assert_eq!(net.objects[second.0 as usize].name, "Cashier 1");
        // The new instance's input is not connected yet; connect it to the second queue.
        let input = input_of(&net, second);
        assert_eq!(net.places[input.0 as usize].reference, None);
        net.places[input.0 as usize].reference = Some(q2);

        // Edit the template: a new delay and a new place with an arc.
        let template = &mut net.templates[index];
        template.net.transitions[0].delay = Delay::Exponential { mean: 3.0 };
        let extra = template.net.add_place("Extra", 0);
        template.net.add_output(TransitionId(0), extra, 2);
        tidy_template(template);
        let removed = derive_all(&mut net);
        assert!(removed.is_empty());

        for o in [cashier, second] {
            assert_eq!(diagram::members(&net, o).len(), 4);
            let serve = serve_of(&net, o);
            assert_eq!(
                net.transitions[serve.0 as usize].delay,
                Delay::Exponential { mean: 3.0 }
            );
            assert_eq!(net.arcs.iter().filter(|a| a.transition == serve).count(), 3);
        }
        assert_eq!(net.resolve(input_of(&net, cashier)), q1);
        assert_eq!(net.resolve(input_of(&net, second)), q2);
        // Deriving again changes nothing.
        let before = net.clone();
        derive_all(&mut net);
        assert_eq!(net, before);
        net.validate(&ArcKindRegistry::with_builtins()).unwrap();
    }

    #[test]
    fn instances_take_probabilities_and_bindings_of_their_template() {
        let (mut net, cashier, _, _) = bank();
        let (index, _) = from_object(&mut net, cashier).unwrap();
        let second = place_instance(&mut net, index, Pos2::new(300.0, 300.0)).unwrap();
        net.symbols.push(petri_core::Symbol {
            name: "service".into(),
            value: 7.0,
        });
        let template = &mut net.templates[index];
        let serve = &mut template.net.transitions[0];
        serve.probability = 0.5;
        serve.delay = Delay::Exponential { mean: 1.0 };
        serve.symbols.delay = Some("service".into());
        tidy_template(template);
        derive_all(&mut net);
        for o in [cashier, second] {
            let serve = &net.transitions[serve_of(&net, o).0 as usize];
            assert_eq!(serve.delay, Delay::Exponential { mean: 7.0 });
            assert!((serve.probability - 0.5).abs() < 1e-12);
        }

        // A new value of the parameter reaches every instance.
        net.symbols[0].value = 2.0;
        derive_all(&mut net);
        for o in [cashier, second] {
            let serve = &net.transitions[serve_of(&net, o).0 as usize];
            assert_eq!(serve.delay, Delay::Exponential { mean: 2.0 });
        }
    }

    #[test]
    fn an_edit_of_an_instance_itself_is_undone() {
        let (mut net, cashier, ..) = bank();
        from_object(&mut net, cashier).unwrap();
        let before = net.clone();
        let serve = serve_of(&net, cashier);
        net.transitions[serve.0 as usize].priority = 9;
        let stray = add_place(&mut net, Pos2::ZERO);
        stray.set_object(&mut net, Some(cashier));
        let removed = derive_all(&mut net);
        assert_eq!(removed.places.len(), 1);
        assert_eq!(net, before);
    }

    #[test]
    fn parameters_take_each_instance_value() {
        let (mut net, cashier, ..) = bank();
        let (index, _) = from_object(&mut net, cashier).unwrap();
        let second = place_instance(&mut net, index, Pos2::new(300.0, 300.0)).unwrap();
        let template = &mut net.templates[index];
        let role = template.net.transitions[0].role.unwrap();
        let place = template
            .net
            .places
            .iter()
            .find(|p| !template.inputs.contains(&p.role.unwrap()))
            .unwrap()
            .role
            .unwrap();
        set_parameter(template, ParameterTarget::Delay { transition: role }, true);
        let weight = ParameterTarget::Weight {
            place,
            transition: role,
            direction: Direction::Output,
        };
        set_parameter(template, weight, true);
        assert_eq!(template.parameters[0].name, "T1 delay");
        assert_eq!(
            template_value(template, &template.parameters[1]),
            Some(ParameterValue::Number(1))
        );
        let delay = template.parameters[0].name.clone();
        let w = template.parameters[1].name.clone();
        let values = &mut net.objects[second.0 as usize].values;
        values.insert(delay, ParameterValue::Delay(Delay::Constant { value: 7.0 }));
        values.insert(w, ParameterValue::Number(3));
        derive_all(&mut net);

        let serve = serve_of(&net, second);
        assert_eq!(
            net.transitions[serve.0 as usize].delay,
            Delay::Constant { value: 7.0 }
        );
        let out = net
            .arcs
            .iter()
            .find(|a| a.transition == serve && a.direction == Direction::Output)
            .unwrap();
        assert_eq!(out.weight, 3);
        // The first instance keeps the template's values.
        let serve = serve_of(&net, cashier);
        assert_eq!(
            net.transitions[serve.0 as usize].delay,
            Delay::Constant { value: 0.0 }
        );
    }

    #[test]
    fn removing_a_template_leaves_plain_objects() {
        let (mut net, cashier, ..) = bank();
        let (index, _) = from_object(&mut net, cashier).unwrap();
        remove_template(&mut net, index);
        assert!(net.templates.is_empty());
        assert_eq!(net.objects[cashier.0 as usize].template, None);
        assert_eq!(diagram::members(&net, cashier).len(), 3);
    }

    #[test]
    fn linked_copies_of_older_files_get_a_template() {
        let (mut net, cashier, ..) = bank();
        net.objects[cashier.0 as usize].template = Some("Old".into());
        for (role, node) in diagram::members(&net, cashier).into_iter().enumerate() {
            set_role(&mut net, node, Some(u32::try_from(role).unwrap()));
        }
        let before = net.clone();
        adopt_linked_copies(&mut net);
        assert_eq!(net.templates.len(), 1);
        assert_eq!(net.templates[0].inputs.len(), 1);
        derive_all(&mut net);
        // Nothing moves or changes: the copy already is what the template says.
        assert_eq!(net.places, before.places);
        assert_eq!(net.arcs, before.arcs);
    }

    #[test]
    fn removed_nodes_shift_the_ids_after_them() {
        let removed = Removed {
            places: vec![PlaceId(1), PlaceId(3)],
            transitions: Vec::new(),
        };
        assert_eq!(
            removed.remap(Node::Place(PlaceId(0))),
            Some(Node::Place(PlaceId(0)))
        );
        assert_eq!(removed.remap(Node::Place(PlaceId(1))), None);
        assert_eq!(
            removed.remap(Node::Place(PlaceId(4))),
            Some(Node::Place(PlaceId(2)))
        );
        let mut more = Removed {
            places: vec![PlaceId(1)],
            transitions: Vec::new(),
        };
        // Then place 1 of what is left: place 2 before.
        more.extend(Removed {
            places: vec![PlaceId(1)],
            transitions: Vec::new(),
        });
        assert_eq!(more.places, [PlaceId(1), PlaceId(2)]);
    }
}
