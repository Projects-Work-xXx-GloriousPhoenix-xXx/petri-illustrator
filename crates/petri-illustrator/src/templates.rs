//! Templates of Petri objects, and their instances in the net.
//!
//! A template is a small net of its own ([`Template`]). An instance is a Petri object whose
//! `template` names it; its nodes have the roles of the template's nodes. [`derive()`] makes an
//! instance what its template says: the same nodes, arcs and layout (around where the instance
//! is), with the template's parameters set to the instance's values. What an instance keeps of its
//! own: its name, priority, folding, position, parameter values, and where its inputs are
//! connected (an input is a place of the template that each instance connects to a place outside
//! it, making it a reference place there).

mod adopt;
mod derive;
mod make;
mod merge;
mod merge_ring;
mod parameters;
mod turn;

#[cfg(test)]
mod tests;

use crate::diagram;
use crate::diagram::Node;
use eframe::egui::Pos2;
use parameters::target_in;
use petri_core::{Net, ObjectId, ParameterTarget, PlaceId, Template, TransitionId};
use std::collections::{HashMap, HashSet};

use adopt::NodeKey;
pub(crate) use adopt::{
    adopt_arcs, adopt_linked_copies, adopt_moves, arc_key, set_template_label, set_template_shared,
};
pub(crate) use derive::{derive, derive_all, rotate};
pub(crate) use make::{
    bring_colours, from_object, remove_template, rename_template, template_name, unlink,
};
pub(crate) use merge::{merge, take_in, why_not_merged};
pub(crate) use parameters::{parameter_for, parameter_items, set_parameter, template_value};
pub(crate) use turn::{crossing_look, pattern_center};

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

/// How many instances of the template there are in a run: an object ×N is N of them, and one inside
/// other counted objects is there in each of their copies.
pub(crate) fn how_many(net: &Net, template: &str) -> u64 {
    let copies = |o: ObjectId| u64::from(net.objects[o.0 as usize].count);
    (instances(net, template).into_iter())
        .map(|o| {
            (net.ancestors(o).into_iter())
                .fold(copies(o), |n, outer| n.saturating_mul(copies(outer)))
        })
        .fold(0, u64::saturating_add)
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
            | ParameterTarget::Channels { transition }
            | ParameterTarget::Probability { transition } => transitions.contains(&transition),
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

/// The template's own place with this role, as an input is.
pub(crate) fn own_place(template: &Template, role: u32) -> Option<PlaceId> {
    place_in(&template.net, None, role)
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
