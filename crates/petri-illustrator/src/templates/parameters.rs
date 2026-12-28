//! Parameters of templates: what they set, and their values.

use super::{place_in, role, transition_in};
use crate::diagram::Node;
use petri_core::{Direction, Net, Parameter, ParameterTarget, ParameterValue, Template};

/// Where a parameter's nodes are: the template itself, or each of its objects.
pub(super) fn scopes(parameter: &Parameter) -> Vec<Option<u32>> {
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
            | ParameterTarget::Channels { transition }
            | ParameterTarget::Probability { transition } => {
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

/// Whether `target` is a field of nodes the template has in `object` (`None`: itself).
pub(super) fn target_in(net: &Net, object: Option<u32>, target: ParameterTarget) -> bool {
    match target {
        ParameterTarget::Delay { transition }
        | ParameterTarget::Priority { transition }
        | ParameterTarget::Channels { transition }
        | ParameterTarget::Probability { transition } => {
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
        ParameterTarget::Probability { transition: r } => {
            ParameterValue::Probability(transition(r)?.probability)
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
pub(super) fn apply(net: &mut Net, nodes: &[Node], target: ParameterTarget, value: ParameterValue) {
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
        (ParameterTarget::Probability { transition }, ParameterValue::Probability(p)) => {
            if let Some(Node::Transition(t)) = find(net, false, transition) {
                net.transitions[t.0 as usize].probability = p;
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
        ParameterTarget::Probability { transition } => format!("{} probability", t(transition)),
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
