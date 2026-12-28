//! What competes in a conflict, and what keeps an object from being finished.

use super::Node;
use petri_core::{Arc, Direction, Net, ObjectId, PlaceId, TransitionId};

/// Pairs of a transition `mine` holds and another one that takes tokens from the same place (the
/// same through reference places too): they may compete.
fn rivals(net: &Net, mine: impl Fn(TransitionId) -> bool) -> Vec<(TransitionId, TransitionId)> {
    let takes = |a: &&Arc| a.direction == Direction::Input && a.kind == "standard";
    let mut pairs = Vec::new();
    for a in net.arcs.iter().filter(takes).filter(|a| mine(a.transition)) {
        let place = net.resolve(a.place);
        for b in net.arcs.iter().filter(takes) {
            if b.transition != a.transition && net.resolve(b.place) == place {
                pairs.push((a.transition, b.transition));
            }
        }
    }
    pairs
}

/// Whether the priority of `t` decides a conflict: a transition with a different priority takes
/// tokens from a place `t` takes from, and the priorities of their objects do not decide first.
pub(crate) fn priority_decides(net: &Net, t: TransitionId) -> bool {
    let own = |t: TransitionId| net.transitions.get(t.0 as usize).map(|x| x.priority);
    // With one priority everywhere, nothing to look for.
    if (net.transitions.iter()).all(|x| Some(x.priority) == own(t)) {
        return false;
    }
    rivals(net, |x| x == t)
        .into_iter()
        .any(|(a, b)| net.object_priority(a) == net.object_priority(b) && own(a) != own(b))
}

/// Whether the priority of object `o` decides a conflict: a transition of an object with a
/// different priority (or of none) takes tokens from a place one of its own takes from.
pub(crate) fn object_priority_decides(net: &Net, o: ObjectId) -> bool {
    // Without a priority anywhere, nothing to look for.
    if net.objects.iter().all(|x| x.priority == 0) {
        return false;
    }
    let mine = |t: TransitionId| Node::Transition(t).object(net) == Some(o);
    (rivals(net, mine).into_iter()).any(|(a, b)| net.object_priority(a) != net.object_priority(b))
}

/// What keeps `nodes` from being a finished Petri object, in words, or nothing. A finished one
/// has nodes; every transition takes tokens by an input arc that consumes them (an information,
/// inhibitor, hold or dynamic-priority arc takes none) and puts tokens out by an output arc;
/// every place has an arc, or is used through a reference place that has one.
pub(crate) fn unfinished(
    net: &Net,
    registry: &petri_core::ArcKindRegistry,
    nodes: &[Node],
) -> Vec<String> {
    if nodes.is_empty() {
        return vec!["it has no places or transitions".to_owned()];
    }
    let takes = |a: &Arc| {
        a.direction == Direction::Input
            && registry
                .get(&a.kind)
                .is_some_and(|k| k.consumes(a.weight.max(1), u64::MAX) > 0)
    };
    let mut no_input = Vec::new();
    let mut no_output = Vec::new();
    let mut loose = Vec::new();
    for &node in nodes {
        match node {
            Node::Transition(t) => {
                let Some(transition) = net.transitions.get(t.0 as usize) else {
                    continue;
                };
                let arcs = || net.arcs.iter().filter(|a| a.transition == t);
                if !arcs().any(takes) {
                    no_input.push(transition.name.clone());
                }
                if !arcs().any(|a| a.direction == Direction::Output) {
                    no_output.push(transition.name.clone());
                }
            }
            Node::Place(p) => {
                let Some(place) = net.places.get(p.0 as usize) else {
                    continue;
                };
                // A reference place and the place it stands for are one place.
                let real = place.reference.unwrap_or(p);
                let same = |q: PlaceId| {
                    q == real
                        || net.places.get(q.0 as usize).and_then(|x| x.reference) == Some(real)
                };
                if !net.arcs.iter().any(|a| same(a.place)) {
                    loose.push(place.name.clone());
                }
            }
        }
    }
    let list = |names: &[String]| names.join(", ");
    let mut problems = Vec::new();
    if !no_input.is_empty() {
        problems.push(format!(
            "{} {} no tokens (an input arc that consumes them, not an information or a special one)",
            list(&no_input),
            if no_input.len() == 1 { "takes" } else { "take" }
        ));
    }
    if !no_output.is_empty() {
        problems.push(format!(
            "{} {} no tokens out (an output arc)",
            list(&no_output),
            if no_output.len() == 1 { "puts" } else { "put" }
        ));
    }
    if !loose.is_empty() {
        problems.push(format!(
            "{} {} connected to nothing",
            list(&loose),
            if loose.len() == 1 { "is" } else { "are" }
        ));
    }
    problems
}
