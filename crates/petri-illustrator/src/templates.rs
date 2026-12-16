//! Templates: Petri objects kept alike. Objects with the same template are its instances; an
//! edit of one instance is made in the others by [`sync`]. Corresponding nodes share a role.
//!
//! What instances share: their nodes, the nodes' parameters, the arcs, and the layout relative to
//! the instance. What each keeps: its name, priority, folding and place on the canvas, and the
//! place each reference to *another* object's place stands for, so that copies of a server can
//! each serve their own queue.

use std::collections::{HashMap, HashSet};

use eframe::egui::{Pos2, Vec2};
use petri_core::{Arc, Direction, Net, ObjectId, PlaceId, TransitionId};

use crate::diagram::{self, Node, Selection};

/// Nodes a [`sync`] removed, by their ids before it.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Removed {
    pub(crate) places: Vec<PlaceId>,
    pub(crate) transitions: Vec<TransitionId>,
}

impl Removed {
    pub(crate) fn is_empty(&self) -> bool {
        self.places.is_empty() && self.transitions.is_empty()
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

/// The instances of `template`, in object order.
pub(crate) fn instances(net: &Net, template: &str) -> Vec<ObjectId> {
    net.objects
        .iter()
        .enumerate()
        .filter(|(_, o)| o.template.as_deref() == Some(template))
        .map(|(i, _)| object_id(i))
        .collect()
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

/// Gives the nodes of `object` that have none a role not used in its template yet.
fn give_roles(net: &mut Net, object: ObjectId, template: &str) {
    let mut next = instances(net, template)
        .into_iter()
        .flat_map(|o| diagram::members(net, o))
        .filter_map(|n| role(net, n))
        .max()
        .map_or(0, |r| r + 1);
    let mut seen = HashSet::new();
    for node in diagram::members(net, object) {
        let key = (matches!(node, Node::Place(_)), role(net, node));
        // A role used twice in one object (after a copy and paste) is given anew.
        if key.1.is_none() || !seen.insert(key) {
            set_role(net, node, Some(next));
            next += 1;
        }
    }
}

/// Makes `object` a template of its own, named after it, unless it is an instance already.
/// Returns the template's name.
pub(crate) fn make_template(net: &mut Net, object: ObjectId) -> Option<String> {
    let o = net.objects.get(object.0 as usize)?;
    let template = o.template.clone().unwrap_or_else(|| o.name.clone());
    net.objects[object.0 as usize].template = Some(template.clone());
    give_roles(net, object, &template);
    Some(template)
}

/// A new instance of the template of `object` (made one if it is not), moved by `offset`.
pub(crate) fn add_instance(net: &mut Net, object: ObjectId, offset: Vec2) -> Option<ObjectId> {
    let template = make_template(net, object)?;
    let copy = diagram::duplicate_object(net, object, offset)?;
    net.objects[copy.0 as usize].template = Some(template);
    // The copy got free names: give it the template's.
    sync(net, object);
    Some(copy)
}

/// Stops `object` being an instance; its nodes keep their roles in case it is linked again.
pub(crate) fn unlink(net: &mut Net, object: ObjectId) {
    if let Some(o) = net.objects.get_mut(object.0 as usize) {
        o.template = None;
    }
}

/// The instance an edit of `items` is made in: the object of the first item in one.
pub(crate) fn instance_of(net: &Net, items: &[Selection]) -> Option<ObjectId> {
    items.iter().find_map(|item| {
        let object = match *item {
            Selection::Object(o) => Some(o),
            Selection::Node(n) if n.exists(net) => n.object(net),
            Selection::Arc(i) => net.arcs.get(i).and_then(|a| {
                Node::Transition(a.transition)
                    .object(net)
                    .or_else(|| Node::Place(a.place).object(net))
            }),
            Selection::Node(_) => None,
        }?;
        net.objects
            .get(object.0 as usize)
            .is_some_and(|o| o.template.is_some())
            .then_some(object)
    })
}

/// Makes every other instance of the template of `source` like `source`. Returns the nodes it
/// removed, so that a selection can follow.
pub(crate) fn sync(net: &mut Net, source: ObjectId) -> Removed {
    let Some(template) = net
        .objects
        .get(source.0 as usize)
        .and_then(|o| o.template.clone())
    else {
        return Removed::default();
    };
    give_roles(net, source, &template);
    let mut orphans = Vec::new();
    for target in instances(net, &template) {
        if target != source {
            orphans.extend(sync_one(net, source, target));
        }
    }
    remove(net, &orphans)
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

/// Makes `target` like `source`. Returns its nodes that have no counterpart, to remove.
fn sync_one(net: &mut Net, source: ObjectId, target: ObjectId) -> Vec<Node> {
    let source_nodes = diagram::members(net, source);
    let target_nodes = diagram::members(net, target);
    let key = |net: &Net, n: Node| (matches!(n, Node::Place(_)), role(net, n));
    let mut by_role: HashMap<(bool, Option<u32>), Node> = HashMap::new();
    for &n in &target_nodes {
        if role(net, n).is_some() {
            by_role.entry(key(net, n)).or_insert(n);
        }
    }

    // The target keeps its place: it is laid out like the source around a node both have.
    let offset = source_nodes
        .iter()
        .find_map(|&s| {
            by_role
                .get(&key(net, s))
                .map(|&t| t.position(net) - s.position(net))
        })
        .unwrap_or(Vec2::new(0.0, 200.0));

    let mut counterpart: HashMap<Node, Node> = HashMap::new();
    for &s in &source_nodes {
        let t = match by_role.get(&key(net, s)) {
            Some(&t) => t,
            None => {
                let t = match s {
                    Node::Place(_) => Node::Place(net.add_place("", 0)),
                    Node::Transition(_) => Node::Transition(net.add_transition("", 0)),
                };
                t.set_object(net, Some(target));
                set_role(net, t, role(net, s));
                t
            }
        };
        counterpart.insert(s, t);
    }

    for (&s, &t) in &counterpart {
        let at: Pos2 = s.position(net) + offset;
        match (s, t) {
            (Node::Place(s), Node::Place(t)) => {
                let from = net.places[s.0 as usize].clone();
                let own = net.places[t.0 as usize].reference;
                let reference = match from.reference {
                    None => None,
                    Some(r) if Node::Place(r).object(net) == Some(source) => {
                        match counterpart.get(&Node::Place(r)) {
                            Some(Node::Place(c)) => Some(*c),
                            _ => Some(r),
                        }
                    }
                    // A place of another object: the target keeps its own choice.
                    Some(r) => own
                        .filter(|o| Node::Place(*o).object(net) != Some(target))
                        .or(Some(r)),
                };
                let place = &mut net.places[t.0 as usize];
                place.name = from.name;
                place.initial_tokens = from.initial_tokens;
                place.label = from.label;
                place.reference = reference;
                place.position = [at.x, at.y];
            }
            (Node::Transition(s), Node::Transition(t)) => {
                let from = net.transitions[s.0 as usize].clone();
                let transition = &mut net.transitions[t.0 as usize];
                transition.name = from.name;
                transition.priority = from.priority;
                transition.label = from.label;
                transition.orientation = from.orientation;
                transition.delay = from.delay;
                transition.channels = from.channels;
                transition.position = [at.x, at.y];
            }
            _ => {}
        }
    }

    sync_arcs(net, &source_nodes, &target_nodes, &counterpart);

    let kept: HashSet<Node> = counterpart.values().copied().collect();
    target_nodes
        .into_iter()
        .filter(|n| !kept.contains(n))
        .collect()
}

/// Makes the arcs of the target's nodes the arcs of the source's nodes, mapped. Arcs that stay
/// keep their place in the list, so that a selected arc stays selected.
fn sync_arcs(net: &mut Net, source: &[Node], target: &[Node], counterpart: &HashMap<Node, Node>) {
    let map_place = |p: PlaceId| match counterpart.get(&Node::Place(p)) {
        Some(Node::Place(c)) => *c,
        _ => p,
    };
    let map_transition = |t: TransitionId| match counterpart.get(&Node::Transition(t)) {
        Some(Node::Transition(c)) => *c,
        _ => t,
    };
    let touches = |nodes: &[Node], a: &Arc| {
        nodes.contains(&Node::Place(a.place)) || nodes.contains(&Node::Transition(a.transition))
    };
    let mut wanted: Vec<Option<Arc>> = net
        .arcs
        .iter()
        .filter(|a| touches(source, a))
        .map(|a| {
            Some(Arc {
                place: map_place(a.place),
                transition: map_transition(a.transition),
                ..a.clone()
            })
        })
        .collect();
    let same = |a: &Arc, b: &Arc| {
        (a.place, a.transition, a.direction, &a.kind)
            == (b.place, b.transition, b.direction, &b.kind)
    };
    // New nodes of the target have no arcs yet, so look at those too.
    let mut target: Vec<Node> = target.to_vec();
    target.extend(counterpart.values().copied());
    let mut keep = Vec::with_capacity(net.arcs.len());
    for arc in &mut net.arcs {
        if !touches(&target, arc) {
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

/// Arcs are kept in the selection by their ends and kind, as their indices may change.
pub(crate) fn arc_key(net: &Net, i: usize) -> Option<(PlaceId, TransitionId, Direction, String)> {
    net.arcs
        .get(i)
        .map(|a| (a.place, a.transition, a.direction, a.kind.clone()))
}

#[cfg(test)]
mod tests {
    use petri_core::{ArcKindRegistry, Delay};

    use super::*;
    use crate::diagram::{add_place, add_reference, add_transition, connect, make_object};

    /// A dispatcher with two queues, and a cashier object serving the first one.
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

    #[test]
    fn an_instance_is_a_copy_in_the_same_template() {
        let (mut net, cashier, q1, _) = bank();
        let second = add_instance(&mut net, cashier, Vec2::new(0.0, 200.0)).unwrap();
        assert_eq!(net.objects[second.0 as usize].name, "Cashier1");
        assert_eq!(instances(&net, "Cashier"), [cashier, second]);
        let members = diagram::members(&net, second);
        assert_eq!(members.len(), 3);
        assert!(members.iter().all(|&n| role(&net, n).is_some()));
        let reference = members
            .iter()
            .find_map(|&n| match n {
                Node::Place(p) if net.places[p.0 as usize].reference.is_some() => Some(p),
                _ => None,
            })
            .unwrap();
        assert_eq!(net.resolve(reference), q1);
        net.validate(&ArcKindRegistry::with_builtins()).unwrap();
    }

    #[test]
    fn an_edit_of_one_instance_is_made_in_the_others() {
        let (mut net, cashier, ..) = bank();
        let second = add_instance(&mut net, cashier, Vec2::new(0.0, 200.0)).unwrap();
        // Edit the second: a new delay, a new place with an arc, and a moved node.
        let serve = diagram::members(&net, second)
            .into_iter()
            .find(|n| matches!(n, Node::Transition(_)))
            .unwrap();
        let Node::Transition(t) = serve else {
            unreachable!()
        };
        net.transitions[t.0 as usize].delay = Delay::Exponential { mean: 3.0 };
        let below = serve.position(&net) + Vec2::new(0.0, 60.0);
        let extra = add_place(&mut net, below);
        extra.set_object(&mut net, Some(second));
        connect(&mut net, serve, extra, "standard");

        let removed = sync(&mut net, second);
        assert!(removed.is_empty());
        let first = diagram::members(&net, cashier);
        assert_eq!(first.len(), 4);
        let Some(Node::Transition(t1)) = first
            .iter()
            .find(|n| matches!(n, Node::Transition(_)))
            .copied()
        else {
            unreachable!()
        };
        assert_eq!(
            net.transitions[t1.0 as usize].delay,
            Delay::Exponential { mean: 3.0 }
        );
        assert_eq!(net.arcs.iter().filter(|a| a.transition == t1).count(), 3);
        // Laid out the same around the transition, 200 units higher.
        let new_place = first.iter().copied().find(|&n| {
            n.position(&net) - Node::Transition(t1).position(&net) == Vec2::new(0.0, 60.0)
        });
        assert!(new_place.is_some());
        // Syncing again changes nothing.
        let before = net.clone();
        sync(&mut net, cashier);
        assert_eq!(net, before);
    }

    #[test]
    fn deleting_in_one_instance_deletes_in_the_others() {
        let (mut net, cashier, ..) = bank();
        let second = add_instance(&mut net, cashier, Vec2::new(0.0, 200.0)).unwrap();
        let done = diagram::members(&net, second)
            .into_iter()
            .find(|&n| matches!(n, Node::Place(p) if net.places[p.0 as usize].reference.is_none()))
            .unwrap();
        diagram::delete_all(&mut net, &[Selection::Node(done)]);
        let removed = sync(&mut net, second);
        assert_eq!(removed.places.len(), 1);
        assert_eq!(diagram::members(&net, cashier).len(), 2);
        net.validate(&ArcKindRegistry::with_builtins()).unwrap();
    }

    #[test]
    fn each_instance_keeps_the_outside_place_its_reference_stands_for() {
        let (mut net, cashier, q1, q2) = bank();
        let second = add_instance(&mut net, cashier, Vec2::new(0.0, 200.0)).unwrap();
        let reference_of = |net: &Net, o: ObjectId| {
            diagram::members(net, o)
                .into_iter()
                .find_map(|n| match n {
                    Node::Place(p) if net.places[p.0 as usize].reference.is_some() => Some(p),
                    _ => None,
                })
                .unwrap()
        };
        let r2 = reference_of(&net, second);
        net.places[r2.0 as usize].reference = Some(q2);
        sync(&mut net, second);
        sync(&mut net, cashier);
        assert_eq!(net.resolve(reference_of(&net, cashier)), q1);
        assert_eq!(net.resolve(reference_of(&net, second)), q2);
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
        let t = Node::Transition(TransitionId(5));
        assert_eq!(removed.remap(t), Some(t));
    }
}
