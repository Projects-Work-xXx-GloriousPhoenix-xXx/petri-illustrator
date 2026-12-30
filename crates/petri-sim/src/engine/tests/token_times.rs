//! Tests of the times tokens take from one place to another.

use crate::{Simulation, Summary};
use petri_core::{ArcKindRegistry, Delay, Net, PlaceId, TokenColour, TokenTime};

fn put(net: &mut Net, from: &[PlaceId], to: &[PlaceId], delay: Delay, channels: u32) {
    let t = net.add_transition("", 0);
    net.transitions[t.0 as usize].delay = delay;
    net.transitions[t.0 as usize].channels = Some(channels);
    from.iter()
        .for_each(|&p| net.add_input(p, t, 1, "standard"));
    to.iter().for_each(|&p| net.add_output(t, p, 1));
}

fn after(value: f64) -> Delay {
    Delay::Constant { value }
}

fn run(net: &Net, end: f64, warmup: f64) -> Vec<Summary> {
    let registry = ArcKindRegistry::with_builtins();
    let mut sim = Simulation::new(net, &registry, 5).unwrap();
    sim.set_warmup(warmup);
    sim.run_until(end, &registry).unwrap();
    sim.token_times().iter().map(|t| t.summary()).collect()
}

/// Two servers in a row, the first free as soon as it is done: customers come each 2 by `arrival`,
/// and are served for 1 and then `second`.
fn line(arrival: Delay, second: Delay) -> Net {
    let mut net = Net::new("line");
    let [source, queue, free, between, free2, done] =
        [1, 0, 1, 0, 1, 0].map(|n| net.add_place("", n));
    put(&mut net, &[source], &[source, queue], arrival, 1);
    put(&mut net, &[queue, free], &[between, free], after(1.0), 1);
    put(&mut net, &[between, free2], &[done, free2], second, 1);
    net.token_times = vec![TokenTime::new(queue, done), TokenTime::new(between, done)];
    net
}

#[test]
fn a_time_is_exact_where_nothing_is_random() {
    // The second server lags by 1 more for each customer: 1 + 3, 1 + 4, 1 + 5.
    let net = line(after(2.0), after(3.0));
    let [whole, second] = run(&net, 12.5, 0.0)[..] else {
        panic!()
    };
    assert_eq!((whole.count, whole.least, whole.most), (3, 4.0, 6.0));
    assert!((whole.mean - 5.0).abs() < 1e-12);
    assert!((whole.deviation - 1.0).abs() < 1e-12);
    assert!((second.mean - 4.0).abs() < 1e-12);
    // Of those that end after the warm-up.
    assert_eq!(run(&net, 12.5, 10.0)[0].count, 1);
}

/// Customers in an M/M/1 queue spend 1 / (μ − λ) there, exponential.
#[test]
fn the_mean_time_in_a_queue_with_service_is_that_of_the_theory() {
    let mut net = Net::new("");
    let [source, queue, free, done] = [1, 0, 1, 0].map(|n| net.add_place("", n));
    let law = |mean| Delay::Exponential { mean };
    put(&mut net, &[source], &[source, queue], law(2.0), 1);
    put(&mut net, &[queue, free], &[done, free], law(1.0), 1);
    net.token_times = vec![TokenTime::new(queue, done)];
    let of = run(&net, 400_000.0, 1000.0)[0];
    assert!((of.mean - 2.0).abs() < 0.05, "{of:?}");
    assert!((of.deviation - 2.0).abs() < 0.08, "{of:?}");
}

/// A kit counts from its first part; the time back to a place is from one visit to the next.
#[test]
fn a_join_counts_from_the_earliest_and_a_cycle_from_the_last_visit() {
    let mut net = Net::new("");
    let [a, b, start, kits, done] = [1, 1, 0, 0, 0].map(|n| net.add_place("", n));
    put(&mut net, &[a], &[start], after(1.0), 1);
    put(&mut net, &[b], &[start], after(4.0), 1);
    let t = net.add_transition("", 0);
    net.add_input(start, t, 2, "standard");
    net.add_output(t, kits, 3);
    put(&mut net, &[kits], &[done], after(2.0), 3);
    net.token_times = vec![TokenTime::new(start, done)];
    let of = run(&net, 100.0, 0.0)[0];
    assert_eq!((of.count, of.least, of.most), (3, 5.0, 5.0));

    let mut net = Net::new("");
    let [idle, busy] = [1, 0].map(|n| net.add_place("", n));
    put(&mut net, &[idle], &[busy], after(3.0), 1);
    put(&mut net, &[busy], &[idle], after(2.0), 1);
    net.token_times = vec![TokenTime::new(idle, idle)];
    let of = run(&net, 50.0, 0.0)[0];
    assert_eq!((of.count, of.least, of.most), (10, 5.0, 5.0));
}

/// The colour of the token stays with its start, and so does the copy of the object.
#[test]
fn coloured_tokens_and_copies_are_followed_too() {
    let mut net = Net::new("");
    net.colours = vec![TokenColour {
        name: "red".into(),
        color: petri_core::Rgb([255, 0, 0]),
    }];
    let object = net.add_object("Machine", 0);
    net.objects[0].count = 3;
    let [first, work, done] = [0, 0, 0].map(|n| net.add_place("", n));
    net.places[first.0 as usize]
        .coloured
        .insert("red".into(), 1);
    for p in [first, work, done] {
        net.places[p.0 as usize].object = Some(object);
    }
    put(&mut net, &[first], &[work], after(1.0), 1);
    put(&mut net, &[work], &[done], after(2.5), 1);
    for t in &mut net.transitions {
        t.object = Some(object);
    }
    for arc in &mut net.arcs {
        arc.colours.any = true;
    }
    net.token_times = vec![TokenTime::new(first, done)];
    let of = run(&net, 50.0, 0.0)[0];
    assert_eq!((of.count, of.least, of.most), (3, 3.5, 3.5));
}

/// From the place of what brings the customers it is from one of them to the next, and then the
/// service; not from the start of the run.
#[test]
fn a_time_from_the_source_starts_anew_for_each_customer() {
    let mut net = line(after(2.0), after(0.5));
    let [source, done] = [PlaceId(0), PlaceId(5)];
    net.token_times = vec![TokenTime::new(source, done)];
    let of = run(&net, 100.0, 0.0)[0];
    assert_eq!((of.least, of.most), (3.5, 3.5));
    assert!(of.count > 40);
    // Unless it is told to keep it.
    net.token_times[0].carries = vec![(source, true)];
    assert!(run(&net, 100.0, 0.0)[0].most > 90.0);
}

/// Each colour has its own times, and its own share of the time a place is without it.
#[test]
fn times_and_emptiness_are_told_by_colour() {
    let mut net = Net::new("");
    let red = TokenColour {
        name: "red".into(),
        color: petri_core::Rgb([255, 0, 0]),
    };
    net.colours = vec![red];
    let [first, done] = [2, 0].map(|n| net.add_place("", n));
    net[first].coloured.insert("red".into(), 1);
    // One at a time: the plain ones for 1, the red one for 4.
    put(&mut net, &[first], &[done], after(1.0), 1);
    net.arcs.iter_mut().for_each(|a| a.colours.any = true);
    net.transitions[0].by_colour.insert(
        "red".into(),
        petri_core::ColourValues {
            delay: Some(after(4.0)),
            ..Default::default()
        },
    );
    net.token_times = vec![TokenTime::new(first, done)];
    let registry = ArcKindRegistry::with_builtins();
    let mut sim = Simulation::new(&net, &registry, 5).unwrap();
    sim.run_until(8.0, &registry).unwrap();
    let kinds = sim.token_times_by_kind();
    let [plain, red] = [0, 1].map(|k: usize| kinds[k][0].summary());
    assert_eq!((plain.count, red.count), (2, 1));
    assert_eq!(sim.token_times()[0].count(), 3);
    assert!(red.least >= 4.0 && red.most <= 6.0, "{red:?}");
    let stats = sim.statistics();
    // The last of all comes at 6; the place `done` waits for its first red one till then at most.
    assert_eq!(stats.places[done.0 as usize].empty, {
        let first_end = plain.least.min(red.least);
        first_end / 8.0
    });
    assert_eq!(
        stats.kinds[1].places[done.0 as usize].empty,
        red.least / 8.0
    );
}

/// Measuring changes nothing in the run.
#[test]
fn a_run_is_the_same_whether_measured_or_not() {
    let registry = ArcKindRegistry::with_builtins();
    let net = line(
        Delay::Exponential { mean: 2.0 },
        Delay::Exponential { mean: 1.5 },
    );
    let mut plain = net.clone();
    plain.token_times.clear();
    let [a, b] = [&net, &plain].map(|net| {
        let mut sim = Simulation::new(net, &registry, 3).unwrap();
        sim.run_until(1000.0, &registry).unwrap();
        sim.statistics()
    });
    assert_eq!(a, b);
}

#[test]
fn a_time_goes_on_while_a_token_comes_back_through_another_place() {
    let mut net = Net::new("");
    let [queue, ticket, aside, done] = [0, 1, 0, 0].map(|n| net.add_place("", n));
    // Once round, 3 + 5, and then the service of 2.
    for (takes, puts, delay, priority) in [
        (vec![queue, ticket], aside, 3.0, 1),
        (vec![aside], queue, 5.0, 0),
        (vec![queue], done, 2.0, 0),
    ] {
        let t = net.add_transition("", priority);
        net.transitions[t.0 as usize].delay = after(delay);
        for place in takes {
            net.add_input(place, t, 1, "standard");
        }
        net.add_output(t, puts, 1);
    }
    // Tokens there at first have no start: the client comes at 1.
    let source = net.add_place("", 1);
    let come = net.add_transition("", 0);
    net.transitions[come.0 as usize].delay = after(1.0);
    net.add_input(source, come, 1, "standard");
    net.add_output(come, queue, 1);
    net.token_times = vec![TokenTime::new(queue, done)];
    let of = &run(&net, 100.0, 0.0)[0];
    assert_eq!((of.count, of.least, of.most), (1, 10.0, 10.0));
}
