//! Simulation of Petri nets: the order of preference for the token game, and the timed,
//! event-driven [`Simulation`] with delays, hold arcs, multi-channel transitions, Petri objects,
//! statistics and seeded random choice.

mod copies;
mod engine;
mod rng;
mod tree;

pub use engine::{
    Event, EventKind, KindStats, PlaceCopies, PlaceStats, Range, SimError, Simulation, Sought,
    Statistics, TransitionCopies, TransitionStats,
};
pub use tree::{After, OMEGA, ReachabilityTree, TreeNode};

use petri_core::{ArcKindRegistry, Error, Marking, Net, TransitionId, Unfolded};

/// An index as the number of an id.
pub(crate) fn id(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

/// The enabled transitions in the order they would be chosen in: by the priority of their object,
/// then dynamic, then static priority; ties go in id order. In a net with coloured tokens the
/// marking is of the net written out (see [`Unfolded`]).
///
/// # Errors
/// An unknown place or arc kind.
pub fn enabled_by_preference(
    net: &Net,
    marking: &Marking,
    registry: &ArcKindRegistry,
) -> Result<Vec<TransitionId>, Error> {
    let mut found: Vec<TransitionId> = Vec::new();
    for (t, _) in enabled_kinds(net, marking, registry)? {
        if !found.contains(&t) {
            found.push(t);
        }
    }
    Ok(found)
}

/// Like [`enabled_by_preference`], each transition that takes tokens of any colour once for every
/// kind it may fire with (0: plain, then the colours of the net).
///
/// # Errors
/// An unknown place or arc kind.
pub fn enabled_kinds(
    net: &Net,
    marking: &Marking,
    registry: &ArcKindRegistry,
) -> Result<Vec<(TransitionId, Option<usize>)>, Error> {
    let colours = net
        .has_coloured_tokens()
        .then(|| Unfolded::new(net, registry));
    let net = colours.as_ref().map_or(net, |c| &c.net);
    let mut enabled = Vec::new();
    for i in 0..net.transitions.len() {
        let t = TransitionId(id(i));
        if net.is_enabled(t, marking, registry)? {
            let dynamic = net.dynamic_priority(t, marking, registry)?;
            let fixed = net.transition(t)?.priority;
            let of = colours
                .as_ref()
                .map_or((t, None), |c| (TransitionId(id(c.base(i))), c.kind(i)));
            enabled.push(((net.object_priority(t), dynamic, fixed), of));
        }
    }
    enabled.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    Ok(enabled.into_iter().map(|(_, t)| t).collect())
}

/// Fires `t` by hand, with tokens of `kind` if it takes tokens of any colour (see
/// [`enabled_kinds`]).
///
/// # Errors
/// [`Error::NotEnabled`] if it may not fire so, or an unknown place or arc kind.
pub fn fire(
    net: &Net,
    t: TransitionId,
    kind: Option<usize>,
    marking: &mut Marking,
    registry: &ArcKindRegistry,
) -> Result<(), Error> {
    if !net.has_coloured_tokens() {
        return net.fire(t, marking, registry);
    }
    let colours = Unfolded::new(net, registry);
    let variant = (colours.variants(t.0 as usize).iter())
        .find(|&&v| colours.kind(v) == kind)
        .ok_or(Error::NotEnabled(t))?;
    (colours.net).fire(TransitionId(id(*variant)), marking, registry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dynamic_priority_beats_static_priority() {
        let registry = ArcKindRegistry::with_builtins();
        let mut net = Net::new("conflict");
        let shared = net.add_place("shared", 1);
        let queue = net.add_place("queue", 3);
        let low_static = net.add_transition("dynamic", 0);
        let high_static = net.add_transition("static", 5);
        let idle = net.add_transition("idle", 9);
        net.add_input(shared, low_static, 1, "standard");
        net.add_input(queue, low_static, 1, "dynamic-priority");
        net.add_input(shared, high_static, 1, "standard");
        net.add_input(queue, idle, 1, "inhibitor");

        let order = enabled_by_preference(&net, &net.initial_marking(), &registry).unwrap();
        assert_eq!(order, [low_static, high_static]);
    }
}
