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
    Arc, Direction, Net, ObjectId, Orientation, Parameter, ParameterTarget, ParameterValue,
    PlaceId, Template, TransitionId,
};

use crate::diagram::{self, Node};

/// Nodes a change removed, by their ids before it.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Removed {
    pub(crate) places: Vec<PlaceId>,
    pub(crate) transitions: Vec<TransitionId>,
    /// Objects inside instances that their templates no longer have.
    pub(crate) objects: Vec<ObjectId>,
}

impl Removed {
    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.places.is_empty() && self.transitions.is_empty() && self.objects.is_empty()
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
        let objects: Vec<u32> = self.objects.iter().map(|o| o.0).collect();
        self.places
            .extend(other.places.iter().map(|p| PlaceId(back(&places, p.0))));
        self.transitions.extend(
            other
                .transitions
                .iter()
                .map(|t| TransitionId(back(&transitions, t.0))),
        );
        self.objects
            .extend(other.objects.iter().map(|o| ObjectId(back(&objects, o.0))));
        self.places.sort_unstable();
        self.transitions.sort_unstable();
        self.objects.sort_unstable();
    }

    /// Where object `o` is after the removal, if it is still there.
    pub(crate) fn remap_object(&self, o: ObjectId) -> Option<ObjectId> {
        if self.objects.contains(&o) {
            return None;
        }
        let below = self.objects.iter().filter(|g| g.0 < o.0).count();
        Some(ObjectId(o.0 - u32::try_from(below).unwrap_or(0)))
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

/// Whether `node` is a node of an instance (or of an object inside one): its structure comes
/// from a template.
pub(crate) fn in_instance(net: &Net, node: Node) -> bool {
    node.exists(net)
        && node
            .object(net)
            .and_then(|o| instance_root(net, o))
            .is_some()
}

/// The outermost instance among `object` and the objects around it: what moves and is derived
/// as a whole.
pub(crate) fn instance_root(net: &Net, object: ObjectId) -> Option<ObjectId> {
    std::iter::once(object)
        .chain(net.ancestors(object))
        .rfind(|o| {
            net.objects
                .get(o.0 as usize)
                .is_some_and(|o| o.template.is_some())
        })
}

/// Whether `object` lies inside an instance: it is part of it, made by its template.
pub(crate) fn inside_instance(net: &Net, object: ObjectId) -> bool {
    instance_root(net, object).is_some_and(|root| root != object)
}

/// The names of the templates whose instances lie in `net`, at any depth.
fn used_templates(net: &Net) -> HashSet<String> {
    net.objects
        .iter()
        .filter_map(|o| o.template.clone())
        .collect()
}

/// The names of the templates among `templates` whose instances template `name` holds, at any
/// depth, inner ones first; `name` itself is not among them.
pub(crate) fn inner_templates(templates: &[Template], name: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut todo = vec![name.to_owned()];
    while let Some(next) = todo.pop() {
        let Some(t) = templates.iter().find(|t| t.name == next) else {
            continue;
        };
        for inner in used_templates(&t.net) {
            if inner != name && !found.contains(&inner) {
                found.push(inner.clone());
                todo.push(inner);
            }
        }
    }
    found.reverse();
    found
}

/// Whether template `outer` holds an instance of `inner`, at any depth, or is it.
pub(crate) fn depends_on(net: &Net, outer: &str, inner: &str) -> bool {
    let mut seen: HashSet<String> = HashSet::new();
    let mut todo = vec![outer.to_owned()];
    while let Some(name) = todo.pop() {
        if name == inner {
            return true;
        }
        if !seen.insert(name.clone()) {
            continue;
        }
        if let Some(t) = net.template(&name) {
            todo.extend(used_templates(&t.net));
        }
    }
    false
}

/// The templates in an order where a template comes after those whose instances it holds.
/// Templates in a cycle (one holding an instance of itself, through others) are left out.
fn template_order(net: &Net) -> Vec<usize> {
    let names: HashMap<&str, usize> = net
        .templates
        .iter()
        .enumerate()
        .map(|(i, t)| (t.name.as_str(), i))
        .collect();
    let needs: Vec<Vec<usize>> = net
        .templates
        .iter()
        .map(|t| {
            used_templates(&t.net)
                .iter()
                .filter_map(|n| names.get(n.as_str()).copied())
                .collect()
        })
        .collect();
    let mut done = vec![false; net.templates.len()];
    let mut order = Vec::new();
    loop {
        let ready: Vec<usize> = (0..needs.len())
            .filter(|&i| !done[i] && needs[i].iter().all(|&j| done[j]))
            .collect();
        if ready.is_empty() {
            return order;
        }
        for i in ready {
            done[i] = true;
            order.push(i);
        }
    }
}

/// The instance `object` is, with its template, if it is one.
pub(crate) fn template_of(net: &Net, object: ObjectId) -> Option<&Template> {
    let name = net.objects.get(object.0 as usize)?.template.as_deref()?;
    net.template(name)
}

/// Whether the link of reference place `p` is the net's own and not made by a template: it is in
/// no instance, or it is where an input of an instance is connected.
pub(crate) fn may_unlink(net: &Net, p: PlaceId) -> bool {
    let place = &net.places[p.0 as usize];
    let Some(root) = place.object.and_then(|o| instance_root(net, o)) else {
        return true;
    };
    place.object == Some(root)
        && template_of(net, root).is_some_and(|t| place.role.is_some_and(|r| t.inputs.contains(&r)))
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

/// Gives the objects and nodes of a template's net that have none (new ones) a role of their own,
/// and drops the inputs and parameters whose nodes are gone. Roles of nodes are told apart within
/// one object; the nodes of an instance inside the template keep its template's roles.
pub(crate) fn tidy_template(template: &mut Template) {
    let net = &mut template.net;
    net.templates.clear();
    // Objects: known parents, no cycles, roles of their own.
    let count = net.objects.len();
    for object in &mut net.objects {
        if object.parent.is_some_and(|p| p.0 as usize >= count) {
            object.parent = None;
        }
    }
    for i in 0..count {
        let id = object_id(i);
        let mut at = net.objects[i].parent;
        for _ in 0..=count {
            match at {
                Some(o) if o == id => {
                    net.objects[i].parent = None;
                    break;
                }
                Some(o) => at = net.objects[o.0 as usize].parent,
                None => break,
            }
        }
    }
    let mut next = net
        .objects
        .iter()
        .filter_map(|o| o.role)
        .max()
        .map_or(0, |r| r + 1);
    let mut seen = HashSet::new();
    for object in &mut net.objects {
        if object.role.is_none_or(|r| !seen.insert(r)) {
            object.role = Some(next);
            seen.insert(next);
            next += 1;
        }
    }
    for place in &mut net.places {
        place.object = place.object.filter(|o| (o.0 as usize) < count);
    }
    for t in &mut net.transitions {
        t.object = t.object.filter(|o| (o.0 as usize) < count);
    }
    // Nodes: a role of their own within their object.
    let mut next = net
        .places
        .iter()
        .filter_map(|p| p.role)
        .chain(net.transitions.iter().filter_map(|t| t.role))
        .max()
        .map_or(0, |r| r + 1);
    let mut seen = HashSet::new();
    for node in diagram::nodes(net).collect::<Vec<_>>() {
        let key = (
            matches!(node, Node::Place(_)),
            object_role(net, node),
            role(net, node),
        );
        if key.2.is_none() || !seen.insert(key) {
            set_role(net, node, Some(next));
            next += 1;
        }
    }
    let places: HashSet<u32> = (0..net.places.len())
        .filter(|&i| net.places[i].object.is_none())
        .filter_map(|i| net.places[i].role)
        .collect();
    let transitions: HashSet<u32> = (0..net.transitions.len())
        .filter(|&i| net.transitions[i].object.is_none())
        .filter_map(|i| net.transitions[i].role)
        .collect();
    template.inputs.retain(|r| places.contains(r));
    template.inputs.sort_unstable();
    template.inputs.dedup();
    let net = &template.net;
    for parameter in &mut template.parameters {
        let target = parameter.target;
        parameter
            .objects
            .retain(|&r| target_in(net, Some(r), target));
        parameter.objects.sort_unstable();
        parameter.objects.dedup();
    }
    template.parameters.retain(|p| {
        if !p.objects.is_empty() {
            return true;
        }
        match p.target {
            ParameterTarget::Delay { transition }
            | ParameterTarget::Priority { transition }
            | ParameterTarget::Channels { transition } => transitions.contains(&transition),
            ParameterTarget::Tokens { place } => places.contains(&place),
            ParameterTarget::Weight { .. } => target_in(net, None, p.target),
        }
    });
}

/// The role of the object `node` is in, within a template's net or an instance: `None` for a
/// node of the template (or instance) itself.
fn object_role(net: &Net, node: Node) -> Option<u32> {
    node.object(net)
        .and_then(|o| net.objects.get(o.0 as usize))
        .and_then(|o| o.role)
}

/// The place with this role in the template's object with role `object` (`None`: in the
/// template itself).
fn place_in(net: &Net, object: Option<u32>, role: u32) -> Option<PlaceId> {
    (0..net.places.len()).map(diagram::place_id).find(|&p| {
        net.places[p.0 as usize].role == Some(role)
            && home_role(net, Node::Place(p)) == Some(object)
    })
}

/// The transition with this role in the template's object with role `object`.
fn transition_in(net: &Net, object: Option<u32>, role: u32) -> Option<TransitionId> {
    (0..net.transitions.len())
        .map(diagram::transition_id)
        .find(|&t| {
            net.transitions[t.0 as usize].role == Some(role)
                && home_role(net, Node::Transition(t)) == Some(object)
        })
}

/// `Some(None)` for a node of the template itself, `Some(Some(r))` for one in its object with
/// role `r`, `None` for one in an object without a role.
fn home_role(net: &Net, node: Node) -> Option<Option<u32>> {
    match node.object(net) {
        None => Some(None),
        Some(o) => net.objects.get(o.0 as usize)?.role.map(Some),
    }
}

/// Where a parameter's nodes are: the template itself, or each of its objects.
fn scopes(parameter: &Parameter) -> Vec<Option<u32>> {
    if parameter.objects.is_empty() {
        vec![None]
    } else {
        parameter.objects.iter().map(|&r| Some(r)).collect()
    }
}

/// The elements of a template's net whose field `parameter` is, one in each of its objects (or
/// the template's own): `p3`, `t1` or `a2`.
pub(crate) fn parameter_items(template: &Template, parameter: &Parameter) -> Vec<String> {
    let net = &template.net;
    scopes(parameter)
        .into_iter()
        .filter_map(|at| match parameter.target {
            ParameterTarget::Delay { transition }
            | ParameterTarget::Priority { transition }
            | ParameterTarget::Channels { transition } => {
                transition_in(net, at, transition).map(|t| format!("t{}", t.0))
            }
            ParameterTarget::Tokens { place } => {
                place_in(net, at, place).map(|p| format!("p{}", p.0))
            }
            ParameterTarget::Weight {
                place,
                transition,
                direction,
            } => arc_in(net, at, place, transition, direction).map(|a| format!("a{a}")),
        })
        .collect()
}

/// The template's own place with this role, as an input is.
pub(crate) fn own_place(template: &Template, role: u32) -> Option<PlaceId> {
    place_in(&template.net, None, role)
}

/// Whether `target` is a field of nodes the template has in `object` (`None`: itself).
fn target_in(net: &Net, object: Option<u32>, target: ParameterTarget) -> bool {
    match target {
        ParameterTarget::Delay { transition }
        | ParameterTarget::Priority { transition }
        | ParameterTarget::Channels { transition } => {
            transition_in(net, object, transition).is_some()
        }
        ParameterTarget::Tokens { place } => place_in(net, object, place).is_some(),
        ParameterTarget::Weight {
            place,
            transition,
            direction,
        } => arc_in(net, object, place, transition, direction).is_some(),
    }
}

/// The arc between the nodes with these roles in the template's object with role `object`.
fn arc_in(
    net: &Net,
    object: Option<u32>,
    place: u32,
    transition: u32,
    direction: Direction,
) -> Option<usize> {
    let p = place_in(net, object, place)?;
    let t = transition_in(net, object, transition)?;
    net.arcs
        .iter()
        .position(|a| a.place == p && a.transition == t && a.direction == direction)
}

/// The value `parameter` has in the template itself.
pub(crate) fn template_value(template: &Template, parameter: &Parameter) -> Option<ParameterValue> {
    let net = &template.net;
    // The value in the first of its objects stands for all.
    let at = scopes(parameter)[0];
    let transition = |r| transition_in(net, at, r).map(|t| &net.transitions[t.0 as usize]);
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
            ParameterValue::Tokens(net.places[place_in(net, at, place)?.0 as usize].initial_tokens)
        }
        ParameterTarget::Weight {
            place,
            transition,
            direction,
        } => {
            ParameterValue::Number(net.arcs[arc_in(net, at, place, transition, direction)?].weight)
        }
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
    let turn = Turn::new(net.objects[object.0 as usize].rotation);
    let center = pattern_center(pattern);
    let (from, to) = match origin {
        Some(at) => (center, at),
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
                (
                    center,
                    if bounds.is_finite() {
                        bounds.center()
                    } else {
                        center
                    },
                )
            }),
    };
    let at = |s: Pos2| turn.snap(to + turn.apply(s - from));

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
                    // Connected by the instance, to a place outside it (or not at all).
                    net.places[t.0 as usize].reference.filter(|r| {
                        !Node::Place(*r)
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
                } else if reference.is_none() {
                    place.copy_references.clear();
                }
                if same {
                    place.name.clear();
                } else {
                    place.name.clone_from(&from.name);
                }
                place.initial_tokens = from.initial_tokens;
                place.tokens_symbol.clone_from(&from.tokens_symbol);
                place.shared = from.shared;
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
                let bar = turn.orientation(from.orientation);
                if created.contains(&Node::Transition(t)) {
                    transition.orientation = bar;
                } else {
                    // The view of the net keeps its own.
                    transition.set_turn(petri_core::View::Objects, &made, bar);
                }
                transition.delay = from.delay.clone();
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

/// The key a node of an instance shares with its node in the template: its kind, the role of
/// its object inside the instance (none for the instance's own nodes) and its own role.
type NodeKey = (bool, Option<u32>, Option<u32>);

fn instance_key(net: &Net, instance: ObjectId, n: Node) -> NodeKey {
    let home = if n.object(net) == Some(instance) {
        None
    } else {
        object_role(net, n)
    };
    (matches!(n, Node::Place(_)), home, role(net, n))
}

fn pattern_node_key(pattern: &Net, n: Node) -> NodeKey {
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
            let to = turn.snap(from + turn.undo(d));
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
                        m.set_position(net, turn.snap(start + turn.apply(step)));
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

/// The turn of an instance's layout: a rotation by whole degrees, clockwise on the screen.
#[derive(Clone, Copy)]
pub(crate) struct Turn {
    degrees: f32,
    cos: f32,
    sin: f32,
}

impl Turn {
    pub(crate) fn new(degrees: f32) -> Self {
        let degrees = degrees.rem_euclid(360.0);
        let (sin, cos) = match degrees {
            // Quarter turns exactly, without rounding errors.
            0.0 => (0.0, 1.0),
            90.0 => (1.0, 0.0),
            180.0 => (0.0, -1.0),
            270.0 => (-1.0, 0.0),
            _ => degrees.to_radians().sin_cos(),
        };
        Self { degrees, cos, sin }
    }

    /// `v` turned (y points down, so a positive angle turns clockwise on the screen).
    pub(crate) fn apply(self, v: Vec2) -> Vec2 {
        Vec2::new(
            v.x * self.cos - v.y * self.sin,
            v.x * self.sin + v.y * self.cos,
        )
    }

    /// `v` turned back.
    pub(crate) fn undo(self, v: Vec2) -> Vec2 {
        Vec2::new(
            v.x * self.cos + v.y * self.sin,
            -v.x * self.sin + v.y * self.cos,
        )
    }

    /// A turned node lies on the grid, rounded to the nearest point; an unturned one stays
    /// where its template puts it.
    pub(crate) fn snap(self, p: Pos2) -> Pos2 {
        if self.degrees == 0.0 {
            p
        } else {
            (p / GRID).round() * GRID
        }
    }

    /// A transition's bar turned to the nearest of the two orientations.
    pub(crate) fn orientation(self, o: Orientation) -> Orientation {
        let quarters = (self.degrees / 90.0).round() as i32;
        match (quarters % 2 == 1, o) {
            (false, o) => o,
            (true, Orientation::Vertical) => Orientation::Horizontal,
            (true, Orientation::Horizontal) => Orientation::Vertical,
        }
    }
}

/// The grid that turned instances lie on.
const GRID: f32 = 20.0;

pub(crate) fn pattern_center(pattern: &Net) -> Pos2 {
    diagram::center(pattern).unwrap_or(Pos2::ZERO)
}

/// The bends an instance turned by `turn` gives its arc for `arc` of the template. The view of the
/// net has bends of its own.
fn turned_bends(arc: &Arc, turn: Turn) -> petri_core::ArcBends {
    let turned = |b: &[f32; 2]| {
        let v = turn.apply(Vec2::new(b[0], b[1]));
        [v.x, v.y]
    };
    petri_core::ArcBends {
        objects: arc.bends.objects.iter().map(turned).collect(),
        net: None,
    }
}

/// What the template of an instance chooses for a crossing of two of the instance's arcs.
pub(crate) fn crossing_look(
    net: &Net,
    lines: [petri_core::LineId; 2],
    nth: u32,
) -> Option<petri_core::CrossingLook> {
    use petri_core::LineId;
    if net.view == petri_core::View::Net || net.templates.iter().all(|t| t.net.crossings.is_empty())
    {
        return None;
    }
    let root = |line: LineId| match line {
        LineId::Arc { transition, .. } => {
            (Node::Transition(transition).object(net)).and_then(|object| instance_root(net, object))
        }
        LineId::Link(_) => None,
    };
    let instance = root(lines[0]).filter(|_| root(lines[0]) == root(lines[1]))?;
    let name = net.objects[instance.0 as usize].template.as_ref()?;
    let pattern = &net.templates.iter().find(|t| t.name == *name)?.net;
    // An arc by the keys of its ends and its direction.
    let keys = |line: LineId, key: &dyn Fn(Node) -> NodeKey| match line {
        LineId::Arc {
            place,
            transition,
            direction,
        } => Some((
            key(Node::Place(place)),
            key(Node::Transition(transition)),
            direction,
        )),
        LineId::Link(_) => None,
    };
    let wanted = lines.map(|l| keys(l, &|n| instance_key(net, instance, n)));
    (pattern.crossings.iter())
        .filter(|c| c.nth == nth && c.view == pattern.view)
        .find(|c| {
            let [a, b] = c.lines.map(|l| keys(l, &|n| pattern_node_key(pattern, n)));
            a.is_some() && b.is_some() && (wanted == [a, b] || wanted == [b, a])
        })
        .copied()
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
    let mut changed = false;
    for i in 0..net.arcs.len() {
        let (arc, old) = (&net.arcs[i], &before.arcs[i]);
        let bent = net.view != petri_core::View::Net && arc.bends.objects != old.bends.objects;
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
        let (color, order) = (arc.color, arc.order);
        let source = &mut net.templates[t].net.arcs[s];
        if bent {
            source.bends.objects = bends;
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
                    net.arcs[j].bends.objects = turned_bends(source, turn).objects;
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
        Some(Arc {
            place,
            transition,
            bends: turned_bends(a, turn),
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
                    arc.bends.objects = w.bends.objects;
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
        objects: Vec::new(),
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

/// Arcs are kept in the selection by their ends and kind, as their indices may change.
pub(crate) fn arc_key(net: &Net, i: usize) -> Option<(PlaceId, TransitionId, Direction, String)> {
    net.arcs
        .get(i)
        .map(|a| (a.place, a.transition, a.direction, a.kind.clone()))
}

/// A default name for a parameter of `target` in `template`.
pub(crate) fn parameter_name(
    template: &Template,
    target: ParameterTarget,
    object: Option<u32>,
) -> String {
    let net = &template.net;
    let t = |r| {
        transition_in(net, object, r).map_or("?", |t| net.transitions[t.0 as usize].name.as_str())
    };
    let p = |r| place_in(net, object, r).map_or("?", |p| net.places[p.0 as usize].name.as_str());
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

/// The parameter of `template` for `target` in the template's own nodes (`objects` empty), or
/// in every object with a role among `objects`, if it has one.
pub(crate) fn parameter_for(
    template: &Template,
    target: ParameterTarget,
    objects: &[u32],
) -> Option<usize> {
    template.parameters.iter().position(|p| {
        p.target == target
            && if objects.is_empty() {
                p.objects.is_empty()
            } else {
                objects.iter().all(|r| p.objects.contains(r))
            }
    })
}

/// Makes `target` a parameter of `template`, or not: of its own nodes (`objects` empty), or of
/// the nodes in its objects with these roles. Objects join the parameter of the same field in
/// other objects, so one value sets them all.
pub(crate) fn set_parameter(
    template: &mut Template,
    target: ParameterTarget,
    objects: &[u32],
    on: bool,
) {
    if objects.is_empty() {
        match (parameter_for(template, target, &[]), on) {
            (None, true) => {
                let name = parameter_name(template, target, None);
                template.parameters.push(Parameter {
                    name,
                    target,
                    objects: Vec::new(),
                });
            }
            (Some(i), false) => {
                template.parameters.remove(i);
            }
            _ => {}
        }
        return;
    }
    let shared = template
        .parameters
        .iter()
        .position(|p| p.target == target && !p.objects.is_empty());
    match (shared, on) {
        (Some(i), true) => {
            let p = &mut template.parameters[i];
            p.objects.extend_from_slice(objects);
            p.objects.sort_unstable();
            p.objects.dedup();
        }
        (None, true) => {
            let name = parameter_name(template, target, Some(objects[0]));
            let mut objects = objects.to_vec();
            objects.sort_unstable();
            objects.dedup();
            template.parameters.push(Parameter {
                name,
                target,
                objects,
            });
        }
        (Some(i), false) => {
            template.parameters[i]
                .objects
                .retain(|r| !objects.contains(r));
            if template.parameters[i].objects.is_empty() {
                template.parameters.remove(i);
            }
        }
        (None, false) => {}
    }
}

/// The roles of the objects of a template's net that a parameter set on a node of `object`
/// reaches: every instance of the same template, or the object alone.
pub(crate) fn kin(net: &Net, object: ObjectId) -> Vec<u32> {
    let o = &net.objects[object.0 as usize];
    match &o.template {
        Some(t) => net
            .objects
            .iter()
            .filter(|x| x.template.as_ref() == Some(t))
            .filter_map(|x| x.role)
            .collect(),
        None => o.role.into_iter().collect(),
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

    /// Where the cashier's place after the service lies, from its service.
    fn done_from_serve(net: &Net, o: ObjectId) -> Vec2 {
        let serve = serve_of(net, o);
        let done = net
            .arcs
            .iter()
            .find(|a| a.transition == serve && a.direction == Direction::Output)
            .unwrap()
            .place;
        Node::Place(done).position(net) - Node::Transition(serve).position(net)
    }

    #[test]
    fn a_turned_instance_keeps_its_centre_and_lies_on_the_grid() {
        let (mut net, cashier, _, _) = bank();
        let (index, _) = from_object(&mut net, cashier).unwrap();
        let second = place_instance(&mut net, index, Pos2::new(300.0, 300.0)).unwrap();
        let centre = |net: &Net| {
            let mut r = Rect::NOTHING;
            for n in diagram::nodes_within(net, second) {
                r.extend_with(n.position(net));
            }
            r.center()
        };
        let before = centre(&net);
        rotate(&mut net, second, 90.0);
        assert_eq!(done_from_serve(&net, second), Vec2::new(0.0, 80.0));
        let serve = serve_of(&net, second);
        assert_eq!(
            net.transitions[serve.0 as usize].orientation,
            Orientation::Horizontal
        );
        assert!((centre(&net) - before).length() <= GRID);
        // The first instance is as its template says.
        assert_eq!(done_from_serve(&net, cashier), Vec2::new(80.0, 0.0));

        rotate(&mut net, second, 72.0);
        assert_eq!(net.objects[second.0 as usize].rotation, 72.0);
        for n in diagram::nodes_within(&net, second) {
            let p = n.position(&net);
            assert_eq!(p, (p / GRID).round() * GRID);
        }
        // Deriving again changes nothing.
        let turned = net.clone();
        derive_all(&mut net);
        assert_eq!(net, turned);
        net.validate(&ArcKindRegistry::with_builtins()).unwrap();
    }

    #[test]
    fn a_node_moved_in_an_instance_moves_in_its_template() {
        let (mut net, cashier, _, _) = bank();
        let (index, _) = from_object(&mut net, cashier).unwrap();
        let second = place_instance(&mut net, index, Pos2::new(300.0, 300.0)).unwrap();
        rotate(&mut net, second, 90.0);

        // The whole instance moved: the template stays.
        let before = net.clone();
        for n in diagram::nodes_within(&net, cashier) {
            let p = n.position(&net);
            n.set_position(&mut net, p + Vec2::new(20.0, 40.0));
        }
        assert!(!adopt_moves(&mut net, &before));

        // One node moved: the template and every instance, each turned its own way.
        let before = net.clone();
        let serve = serve_of(&net, cashier);
        let done = Node::Transition(serve).position(&net) + done_from_serve(&net, cashier);
        let node = diagram::nodes_within(&net, cashier)
            .into_iter()
            .find(|n| matches!(n, Node::Place(_)) && n.position(&net) == done)
            .unwrap();
        node.set_position(&mut net, done + Vec2::new(40.0, 0.0));
        assert!(adopt_moves(&mut net, &before));
        assert_eq!(done_from_serve(&net, cashier), Vec2::new(120.0, 0.0));
        assert_eq!(done_from_serve(&net, second), Vec2::new(0.0, 120.0));
        let moved = net.clone();
        derive_all(&mut net);
        assert_eq!(net, moved);
        net.validate(&ArcKindRegistry::with_builtins()).unwrap();
    }

    #[test]
    fn an_arc_bent_in_an_instance_bends_in_every_one_turned_its_way() {
        let (mut net, cashier, _, _) = bank();
        let (index, _) = from_object(&mut net, cashier).unwrap();
        let second = place_instance(&mut net, index, Pos2::new(300.0, 300.0)).unwrap();
        rotate(&mut net, second, 90.0);
        let arc_of = |net: &Net, o: ObjectId| {
            let serve = serve_of(net, o);
            (net.arcs.iter())
                .position(|a| a.transition == serve && a.direction == Direction::Output)
                .unwrap()
        };
        let (mine, other) = (arc_of(&net, cashier), arc_of(&net, second));
        let before = net.clone();
        net.arcs[mine].bends.objects = vec![[40.0, 30.0]];
        assert!(adopt_arcs(&mut net, &before));
        assert_eq!(net.arcs[other].bends.objects, [[-30.0, 40.0]]);
        let bent = net.clone();
        derive_all(&mut net);
        assert_eq!(net, bent);

        // A colour too, from any view.
        let before = net.clone();
        net.arcs[other].color = Some(petri_core::Rgb([200, 0, 0]));
        net.arcs[other].order = 3;
        net.view = petri_core::View::Net;
        let before = Net {
            view: net.view,
            ..before
        };
        assert!(adopt_arcs(&mut net, &before));
        net.view = petri_core::View::Objects;
        assert_eq!(net.arcs[mine].color, net.arcs[other].color);
        assert_eq!(net.arcs[mine].order, 3);
        assert_eq!(net.arcs[mine].bends, bent.arcs[mine].bends);
        let painted = net.clone();
        derive_all(&mut net);
        assert_eq!(net, painted);

        // In the view of the net it is that instance's own, and stays.
        net.arcs[mine].bends.net = Some(vec![[0.0, 50.0]]);
        derive_all(&mut net);
        assert_eq!(net.arcs[mine].bends.net, Some(vec![[0.0, 50.0]]));
        assert_eq!(net.arcs[other].bends.net, None);
    }

    #[test]
    fn a_crossing_in_a_template_looks_alike_in_every_instance() {
        use petri_core::{CrossingStyle, LineId};
        let (mut net, cashier, _, _) = bank();
        let (index, _) = from_object(&mut net, cashier).unwrap();
        let second = place_instance(&mut net, index, Pos2::new(300.0, 300.0)).unwrap();
        let pattern = &mut net.templates[index].net;
        let lines = [0, 1].map(|i| LineId::from(&pattern.arcs[i]));
        pattern.set_crossing(lines, 0, Some(CrossingStyle::Plain));
        derive_all(&mut net);
        for instance in [cashier, second] {
            let serve = serve_of(&net, instance);
            let mut arcs: Vec<LineId> = (net.arcs.iter())
                .filter(|a| a.transition == serve)
                .map(LineId::from)
                .collect();
            arcs.sort_unstable();
            let mut found = Vec::new();
            for (i, &a) in arcs.iter().enumerate() {
                for &b in &arcs[i + 1..] {
                    found.extend(crossing_look(&net, [a, b], 0).and_then(|l| l.style));
                    assert_eq!(crossing_look(&net, [a, b], 1), None);
                }
            }
            assert_eq!(found, [CrossingStyle::Plain]);
        }
    }

    #[test]
    fn a_place_of_an_instance_is_made_shared_in_the_template() {
        let (mut net, cashier, _, _) = bank();
        let (index, _) = from_object(&mut net, cashier).unwrap();
        place_instance(&mut net, index, Pos2::new(300.0, 300.0)).unwrap();
        let own = |net: &Net| {
            (0..net.places.len())
                .map(diagram::place_id)
                .filter(|p| net.places[p.0 as usize].reference.is_none())
                .find(|p| net.places[p.0 as usize].object == Some(cashier))
                .unwrap()
        };
        let p = own(&net);
        for shared in [true, false] {
            assert!(set_template_shared(&mut net, cashier, p, shared));
            derive_all(&mut net);
            // Both instances, and nothing else.
            let marked = net.places.iter().filter(|p| p.shared).count();
            assert_eq!(marked, if shared { 2 } else { 0 });
        }
        // A place outside is of no template.
        let outside = net.add_place("Out", 0);
        assert!(!set_template_shared(&mut net, cashier, outside, true));
    }

    #[test]
    fn a_name_is_placed_in_the_template_but_by_each_node_in_the_net() {
        use petri_core::{LabelPosition as L, View};
        let (mut net, cashier, _, _) = bank();
        let (index, _) = from_object(&mut net, cashier).unwrap();
        let second = place_instance(&mut net, index, Pos2::new(300.0, 300.0)).unwrap();
        let mine = Node::Transition(serve_of(&net, cashier));
        let other = Node::Transition(serve_of(&net, second));
        assert!(set_template_label(&mut net, cashier, mine, L::West));
        derive_all(&mut net);
        assert_eq!((mine.label(&net), other.label(&net)), (L::West, L::West));

        // The view of the net: only that node, and derived again it stays.
        crate::views::show(&mut net, View::Net);
        assert_eq!(mine.label(&net), L::West);
        mine.set_label(&mut net, L::North);
        derive_all(&mut net);
        assert_eq!((mine.label(&net), other.label(&net)), (L::North, L::West));
        crate::views::show(&mut net, View::Objects);
        assert_eq!(mine.label(&net), L::West);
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
        set_parameter(
            template,
            ParameterTarget::Delay { transition: role },
            &[],
            true,
        );
        let weight = ParameterTarget::Weight {
            place,
            transition: role,
            direction: Direction::Output,
        };
        set_parameter(template, weight, &[], true);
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

    /// A hall: a queue and two cashiers taking from it, both instances of a template `Cashier`.
    /// Returns the net, the hall and the Cashier template's index.
    fn hall() -> (Net, ObjectId, usize) {
        let mut net = Net::new("bank");
        let queue = add_place(&mut net, Pos2::new(0.0, 0.0));
        let Node::Place(q) = queue else {
            unreachable!()
        };
        let serve = add_transition(&mut net, Pos2::new(200.0, 0.0));
        let done = add_place(&mut net, Pos2::new(300.0, 0.0));
        let cashier = make_object(&mut net, &[serve, done]);
        let take = add_reference(&mut net, q, Some(cashier));
        connect(&mut net, Node::Place(take), serve, "standard");
        connect(&mut net, serve, done, "standard");
        net.transitions[0].name = "Serve".into();
        net.objects[cashier.0 as usize].name = "Cashier".into();
        let (cashier_template, _) = from_object(&mut net, cashier).unwrap();
        let other = place_instance(&mut net, cashier_template, Pos2::new(250.0, 200.0)).unwrap();
        let input = net.templates[cashier_template].inputs[0];
        connect_inputs(&mut net, other, &[(input, q)]);
        derive_all(&mut net);
        let hall = diagram::group(&mut net, &[cashier, other], &[queue]);
        net.objects[hall.0 as usize].name = "Hall".into();
        (net, hall, cashier_template)
    }

    #[test]
    fn a_template_of_objects_has_instances_with_objects_inside() {
        let (mut net, hall, _) = hall();
        let (t, _) = from_object(&mut net, hall).unwrap();
        let template = &net.templates[t];
        assert_eq!(template.name, "Hall");
        // Its cashiers are instances inside it; the queue is its own, no input.
        assert_eq!(template.net.objects.len(), 2);
        assert!(
            template
                .net
                .objects
                .iter()
                .all(|o| o.template.as_deref() == Some("Cashier"))
        );
        assert!(template.inputs.is_empty());
        assert!(depends_on(&net, "Hall", "Cashier") && !depends_on(&net, "Cashier", "Hall"));
        assert_eq!(inner_templates(&net.templates, "Hall"), ["Cashier"]);
        assert!(inner_templates(&net.templates, "Cashier").is_empty());

        let second = place_instance(&mut net, t, Pos2::new(0.0, 600.0)).unwrap();
        derive_all(&mut net);
        net.validate(&ArcKindRegistry::with_builtins()).unwrap();
        let cashiers = net.children(Some(second));
        assert_eq!(cashiers.len(), 2);
        for &c in &cashiers {
            let o = &net.objects[c.0 as usize];
            assert_eq!(o.template.as_deref(), Some("Cashier"));
            assert!(inside_instance(&net, c));
            // Each takes from the second hall's own queue.
            let reference = diagram::members(&net, c)
                .into_iter()
                .find_map(|n| match n {
                    Node::Place(p) if net.places[p.0 as usize].reference.is_some() => Some(p),
                    _ => None,
                })
                .unwrap();
            let queue = net.resolve(reference);
            assert_eq!(Node::Place(queue).object(&net), Some(second));
        }
        assert_eq!(diagram::nodes_within(&net, second).len(), 7);
        let serve = net
            .transitions
            .iter()
            .position(|t| t.object == Some(cashiers[0]) && t.name == "Serve")
            .unwrap();
        assert!(in_instance(
            &net,
            Node::Transition(diagram::transition_id(serve))
        ));
        assert_eq!(
            instance_root(&net, cashiers[0]),
            Some(second),
            "a cashier of the hall moves with the hall"
        );
    }

    #[test]
    fn a_change_of_an_inner_template_reaches_every_instance_through_the_outer_one() {
        let (mut net, hall, cashier) = hall();
        let (t, _) = from_object(&mut net, hall).unwrap();
        place_instance(&mut net, t, Pos2::new(0.0, 600.0)).unwrap();
        derive_all(&mut net);
        let serve = net.templates[cashier]
            .net
            .transitions
            .iter()
            .position(|t| t.name == "Serve")
            .unwrap();
        net.templates[cashier].net.transitions[serve].delay = Delay::Constant { value: 5.0 };
        derive_all(&mut net);
        let serves: Vec<_> = net
            .transitions
            .iter()
            .filter(|t| t.name == "Serve")
            .collect();
        assert_eq!(serves.len(), 4);
        assert!(
            serves
                .iter()
                .all(|t| t.delay == Delay::Constant { value: 5.0 })
        );
        // The hall's template follows too.
        assert!(
            net.templates[t]
                .net
                .transitions
                .iter()
                .filter(|t| t.name == "Serve")
                .all(|t| t.delay == Delay::Constant { value: 5.0 })
        );
    }

    #[test]
    fn a_parameter_of_the_whole_sets_the_objects_inside_each_instance() {
        let (mut net, hall, _) = hall();
        let (t, _) = from_object(&mut net, hall).unwrap();
        let second = place_instance(&mut net, t, Pos2::new(0.0, 600.0)).unwrap();
        derive_all(&mut net);
        // The delay of Serve in a cashier of the hall's template, for every cashier.
        let pattern = &net.templates[t].net;
        let serve = pattern
            .transitions
            .iter()
            .position(|t| t.name == "Serve")
            .unwrap();
        let role = pattern.transitions[serve].role.unwrap();
        let cashier = pattern.transitions[serve].object.unwrap();
        let objects = kin(pattern, cashier);
        assert_eq!(objects.len(), 2);
        let target = ParameterTarget::Delay { transition: role };
        set_parameter(&mut net.templates[t], target, &objects[..1], true);
        set_parameter(&mut net.templates[t], target, &objects[1..], true);
        // Both cashiers join one parameter.
        assert_eq!(net.templates[t].parameters.len(), 1);
        let name = net.templates[t].parameters[0].name.clone();
        assert_eq!(name, "Serve delay");
        net.objects[second.0 as usize].values.insert(
            name.clone(),
            ParameterValue::Delay(Delay::Constant { value: 9.0 }),
        );
        derive_all(&mut net);
        let delays = |o: ObjectId| -> Vec<Delay> {
            diagram::nodes_within(&net, o)
                .into_iter()
                .filter_map(|n| match n {
                    Node::Transition(t) => Some(net.transitions[t.0 as usize].delay.clone()),
                    Node::Place(_) => None,
                })
                .collect()
        };
        assert_eq!(delays(second), vec![Delay::Constant { value: 9.0 }; 2]);
        // The first hall keeps the template's value.
        assert!(
            delays(hall)
                .iter()
                .all(|d| *d != Delay::Constant { value: 9.0 })
        );
        assert_eq!(
            template_value(&net.templates[t], &net.templates[t].parameters[0]),
            Some(ParameterValue::Delay(net.transitions[0].delay.clone()))
        );
        // Turned off in both, it is gone.
        set_parameter(&mut net.templates[t], target, &objects, false);
        assert!(net.templates[t].parameters.is_empty());
    }

    #[test]
    fn an_object_the_template_drops_goes_from_its_instances() {
        let (mut net, hall, _) = hall();
        let (t, _) = from_object(&mut net, hall).unwrap();
        let second = place_instance(&mut net, t, Pos2::new(0.0, 600.0)).unwrap();
        derive_all(&mut net);
        let before = net.objects.len();
        // The template loses its second cashier and the nodes in it.
        let pattern = &mut net.templates[t].net;
        let places: Vec<PlaceId> = (0..pattern.places.len())
            .filter(|&i| pattern.places[i].object == Some(ObjectId(1)))
            .map(diagram::place_id)
            .collect();
        pattern.remove_places(&places);
        while let Some(i) = pattern
            .transitions
            .iter()
            .position(|t| t.object == Some(ObjectId(1)))
        {
            pattern
                .remove_transition(diagram::transition_id(i))
                .unwrap();
        }
        pattern.remove_object(ObjectId(1)).unwrap();
        let removed = derive_all(&mut net);
        assert_eq!(net.objects.len(), before - 2);
        assert_eq!(removed.objects.len(), 2);
        net.validate(&ArcKindRegistry::with_builtins()).unwrap();
        let second = removed.remap_object(second).unwrap();
        assert_eq!(net.children(Some(second)).len(), 1);
        assert_eq!(diagram::nodes_within(&net, second).len(), 4);
    }

    #[test]
    fn removed_nodes_shift_the_ids_after_them() {
        let removed = Removed {
            places: vec![PlaceId(1), PlaceId(3)],
            transitions: Vec::new(),
            objects: Vec::new(),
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
            objects: Vec::new(),
        };
        // Then place 1 of what is left: place 2 before.
        more.extend(Removed {
            places: vec![PlaceId(1)],
            transitions: Vec::new(),
            objects: Vec::new(),
        });
        assert_eq!(more.places, [PlaceId(1), PlaceId(2)]);
        // Objects too, by their ids before.
        let gone = Removed {
            objects: vec![ObjectId(1), ObjectId(4)],
            ..Removed::default()
        };
        assert_eq!(gone.remap_object(ObjectId(0)), Some(ObjectId(0)));
        assert_eq!(gone.remap_object(ObjectId(1)), None);
        assert_eq!(gone.remap_object(ObjectId(5)), Some(ObjectId(3)));
    }
}
