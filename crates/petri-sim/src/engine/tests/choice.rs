//! Which transition fires, and in how many channels.

use super::super::{SimError, Simulation};
use super::{close, constant};
use petri_core::{ArcKindRegistry, Error, Net, TransitionId};

/// Two transitions compete for the token of one place, again and again.
fn conflict(first: i64, second: i64) -> (Net, TransitionId, TransitionId) {
    let mut net = Net::new("conflict");
    let shared = net.add_place("shared", 1);
    let a = net.add_transition("A", first);
    let b = net.add_transition("B", second);
    for t in [a, b] {
        net.add_input(shared, t, 1, "standard");
        net.add_output(t, shared, 1);
        constant(&mut net, t, 1.0);
    }
    (net, a, b)
}

#[test]
fn higher_priority_always_wins() {
    let registry = ArcKindRegistry::with_builtins();
    let (net, a, b) = conflict(0, 1);
    let mut sim = Simulation::new(&net, &registry, 3).unwrap();
    sim.run_until(50.0, &registry).unwrap();
    let stats = sim.statistics();
    assert_eq!(stats.transitions[a.0 as usize].ends, 0);
    assert_eq!(stats.transitions[b.0 as usize].ends, 50);
}

#[test]
fn equals_are_chosen_at_random_and_a_seed_repeats_the_run() {
    let registry = ArcKindRegistry::with_builtins();
    let (net, a, b) = conflict(0, 0);
    let run = |seed| {
        let mut sim = Simulation::new(&net, &registry, seed).unwrap();
        sim.run_until(1000.0, &registry).unwrap();
        sim.statistics()
    };
    let stats = run(5);
    let (na, nb) = (
        stats.transitions[a.0 as usize].ends,
        stats.transitions[b.0 as usize].ends,
    );
    assert_eq!(na + nb, 1000);
    assert!((400..=600).contains(&na), "{na} of 1000");
    assert_eq!(run(5), stats);
    assert_ne!(run(6), stats);
}

#[test]
fn equals_are_chosen_by_their_probabilities() {
    let registry = ArcKindRegistry::with_builtins();
    let (mut net, a, b) = conflict(0, 0);
    net.transitions[a.0 as usize].probability = 0.2;
    net.transitions[b.0 as usize].probability = 0.8;
    let mut sim = Simulation::new(&net, &registry, 11).unwrap();
    sim.run_until(5000.0, &registry).unwrap();
    let stats = sim.statistics();
    let na = stats.transitions[a.0 as usize].ends;
    assert_eq!(na + stats.transitions[b.0 as usize].ends, 5000);
    assert!((900..=1100).contains(&na), "{na} of 5000");

    // Probabilities that do not add up to 1 count in proportion: 0.1 against 0.3.
    net.transitions[a.0 as usize].probability = 0.1;
    net.transitions[b.0 as usize].probability = 0.3;
    let mut sim = Simulation::new(&net, &registry, 12).unwrap();
    sim.run_until(4000.0, &registry).unwrap();
    let na = sim.statistics().transitions[a.0 as usize].ends;
    assert!((900..=1100).contains(&na), "{na} of 4000");

    // A higher priority still wins whatever the probabilities.
    net.transitions[a.0 as usize].priority = 1;
    let mut sim = Simulation::new(&net, &registry, 13).unwrap();
    sim.run_until(100.0, &registry).unwrap();
    assert_eq!(sim.statistics().transitions[a.0 as usize].ends, 100);
}

/// Nine tokens wait for a transition of delay 1 that moves them to a sink.
pub(super) fn queue(channels: Option<u32>) -> (Net, TransitionId) {
    let mut net = Net::new("queue");
    let waiting = net.add_place("waiting", 9);
    let done = net.add_place("done", 0);
    let t = net.add_transition("T", 0);
    net.add_input(waiting, t, 1, "standard");
    net.add_output(t, done, 1);
    constant(&mut net, t, 1.0);
    net.transitions[t.0 as usize].channels = channels;
    (net, t)
}

#[test]
fn without_a_limit_a_transition_fires_as_often_as_the_tokens_allow() {
    let registry = ArcKindRegistry::with_builtins();
    let (net, t) = queue(None);
    let mut sim = Simulation::new(&net, &registry, 1).unwrap();
    sim.run_until(0.5, &registry).unwrap();
    assert_eq!(sim.firing_count(t), 9);
    assert_eq!(sim.held_tokens(t), 9);
    sim.run_until(1.0, &registry).unwrap();
    assert_eq!(sim.marking().as_slice(), [0, 9]);
    // Nine firings at once for one time unit: 9 on average over it.
    assert!(close(sim.statistics().transitions[0].busy, 9.0));
}

#[test]
fn channels_limit_the_firings_in_progress() {
    let registry = ArcKindRegistry::with_builtins();
    let (net, t) = queue(Some(2));
    let mut sim = Simulation::new(&net, &registry, 1).unwrap();
    sim.run_until(0.5, &registry).unwrap();
    assert_eq!(sim.firing_count(t), 2);
    // Two at a time: 2, 4, 6, 8 done at times 1 to 4, the ninth at 5.
    sim.run_until(4.5, &registry).unwrap();
    assert_eq!(sim.marking().as_slice(), [0, 8]);
    sim.run_until(5.0, &registry).unwrap();
    assert_eq!(sim.marking().as_slice(), [0, 9]);
}

#[test]
fn a_transition_that_takes_nothing_fires_once_at_a_time() {
    let registry = ArcKindRegistry::with_builtins();
    let mut net = Net::new("source");
    let out = net.add_place("out", 0);
    let t = net.add_transition("source", 0);
    net.add_output(t, out, 1);
    constant(&mut net, t, 1.0);
    let mut sim = Simulation::new(&net, &registry, 1).unwrap();
    sim.run_until(10.0, &registry).unwrap();
    assert_eq!(sim.firing_count(t), 1);
    assert_eq!(sim.marking().as_slice(), [10]);
}

#[test]
fn zero_channels_are_refused() {
    let registry = ArcKindRegistry::with_builtins();
    let (net, _) = queue(Some(0));
    assert!(matches!(
        Simulation::new(&net, &registry, 1),
        Err(SimError::Net(Error::NoChannels(_)))
    ));
}

#[test]
fn the_object_with_higher_priority_wins_a_shared_token() {
    let registry = ArcKindRegistry::with_builtins();
    let mut net = Net::new("objects");
    let low = net.add_object("Low", 0);
    let high = net.add_object("High", 5);
    let shared = net.add_place("Shared", 1);
    let reference = net.add_place("", 0);
    net.places[shared.0 as usize].object = Some(low);
    net.places[reference.0 as usize].object = Some(high);
    net.places[reference.0 as usize].reference = Some(shared);
    let a = net.add_place("A", 0);
    let b = net.add_place("B", 0);
    // The transition of Low has the higher priority of its own; the object priority wins.
    let take_low = net.add_transition("Take", 10);
    net.transitions[take_low.0 as usize].object = Some(low);
    let take_high = net.add_transition("Take", 0);
    net.transitions[take_high.0 as usize].object = Some(high);
    net.add_input(shared, take_low, 1, "standard");
    net.add_output(take_low, a, 1);
    net.add_input(reference, take_high, 1, "standard");
    net.add_output(take_high, b, 1);
    for seed in 1..20 {
        let mut sim = Simulation::new(&net, &registry, seed).unwrap();
        sim.run_until(1.0, &registry).unwrap();
        assert_eq!(
            (sim.marking().get(a), sim.marking().get(b)),
            (Some(0), Some(1))
        );
    }
}
