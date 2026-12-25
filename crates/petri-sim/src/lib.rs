//! Simulation of Petri nets: the order of preference for the token game, and the timed,
//! event-driven [`Simulation`] with delays, hold arcs, multi-channel transitions, Petri objects,
//! statistics and seeded random choice.

mod copies;
mod engine;
mod rng;
mod tree;

pub use engine::{
    Event, EventKind, PlaceCopies, PlaceStats, Range, SimError, Simulation, Sought, Statistics,
    TransitionCopies, TransitionStats,
};
pub use tree::{After, OMEGA, ReachabilityTree, TreeNode};

use petri_core::{ArcKindRegistry, Error, Marking, Net, TransitionId};

/// An index as the number of an id.
pub(crate) fn id(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

/// Transitions enabled in `marking`, most preferred first: by the priority of their Petri object,
/// then by dynamic priority, then by static priority, then by id. Ties after the priorities are to be broken at random by the engine.
///
/// # Errors
/// An unknown transition, place or arc kind in `net`.
pub fn enabled_by_preference(
    net: &Net,
    marking: &Marking,
    registry: &ArcKindRegistry,
) -> Result<Vec<TransitionId>, Error> {
    let mut enabled = Vec::new();
    for i in 0..net.transitions.len() {
        let t = TransitionId(u32::try_from(i).unwrap_or(u32::MAX));
        if net.is_enabled(t, marking, registry)? {
            let dynamic = net.dynamic_priority(t, marking, registry)?;
            let fixed = net.transition(t)?.priority;
            enabled.push(((net.object_priority(t), dynamic, fixed), t));
        }
    }
    enabled.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    Ok(enabled.into_iter().map(|(_, t)| t).collect())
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
