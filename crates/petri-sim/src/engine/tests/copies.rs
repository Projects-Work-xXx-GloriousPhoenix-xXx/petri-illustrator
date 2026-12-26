//! Objects with a count.

use super::super::{SimError, Simulation};
use super::close;
use petri_core::{ArcKindRegistry, Delay, Error, Net, PlaceId, TransitionId};

/// Cameras that each make a frame in an exponential time and put it into a queue of a server.
fn cameras(count: u32) -> Net {
    let mut net = Net::new("cameras");
    let camera = net.add_object("Camera", 0);
    let server = net.add_object("Server", 0);
    net.objects[camera.0 as usize].count = count;
    let ready = net.add_place("Ready", 1);
    let shoot = net.add_transition("Shoot", 0);
    let queue = net.add_place("Queue", 0);
    let output = net.add_place("", 0);
    let free = net.add_place("Free", 1);
    let serve = net.add_transition("Serve", 0);
    net.places[output.0 as usize].reference = Some(queue);
    for place in [ready, output] {
        net.places[place.0 as usize].object = Some(camera);
    }
    for place in [queue, free] {
        net.places[place.0 as usize].object = Some(server);
    }
    net.transitions[shoot.0 as usize].object = Some(camera);
    net.transitions[serve.0 as usize].object = Some(server);
    net.add_input(ready, shoot, 1, "standard");
    net.add_output(shoot, ready, 1);
    net.add_output(shoot, output, 1);
    net.add_input(queue, serve, 1, "standard");
    net.add_input(free, serve, 1, "standard");
    net.add_output(serve, free, 1);
    net.transitions[shoot.0 as usize].delay = Delay::Exponential {
        mean: f64::from(count) / 20.0,
    };
    net.transitions[serve.0 as usize].delay = Delay::Exponential { mean: 0.04 };
    net
}

/// The same net with the copies of the first object drawn one by one.
fn drawn(count: u32) -> Net {
    let mut net = cameras(1);
    net.transitions[0].delay = Delay::Exponential {
        mean: f64::from(count) / 20.0,
    };
    for _ in 1..count {
        let ready = net.add_place("Ready", 1);
        let shoot = net.add_transition("Shoot", 0);
        net.transitions[shoot.0 as usize].delay = Delay::Exponential {
            mean: f64::from(count) / 20.0,
        };
        net.add_input(ready, shoot, 1, "standard");
        net.add_output(shoot, ready, 1);
        net.add_output(shoot, PlaceId(1), 1);
    }
    net
}

#[test]
fn a_counted_object_runs_as_that_many_drawn_ones() {
    let registry = ArcKindRegistry::with_builtins();
    let (time, runs) = (400.0, 20);
    // Mean queue, share of time serving and frames made, over the runs.
    let measure = |net: &Net| {
        let mut sums = [0.0; 3];
        for seed in 0..runs {
            let mut sim = Simulation::new(net, &registry, seed).unwrap();
            sim.run_until(time, &registry).unwrap();
            let stats = sim.statistics();
            let frames: u64 = (stats.transitions.iter().enumerate())
                .filter(|(i, _)| *i != 1)
                .map(|(_, t)| t.ends)
                .sum();
            sums[0] += stats.places[1].mean;
            sums[1] += stats.transitions[1].busy;
            #[allow(clippy::cast_precision_loss)]
            {
                sums[2] += frames as f64;
            }
        }
        #[allow(clippy::cast_precision_loss)]
        sums.map(|x| x / runs as f64)
    };
    let [queue, busy, frames] = measure(&cameras(20));
    let [queue2, busy2, frames2] = measure(&drawn(20));
    // 20 cameras, a frame in 1 each: 20 a time unit, 0.04 to serve one. An M/M/1 queue
    // with load 0.8 has 3.2 waiting on average.
    assert!(
        (busy - 0.8).abs() < 0.02 && (busy2 - 0.8).abs() < 0.02,
        "{busy} {busy2}"
    );
    assert!((frames / 8000.0 - 1.0).abs() < 0.02, "{frames} {frames2}");
    assert!(
        (queue - 3.2).abs() < 0.5 && (queue2 - 3.2).abs() < 0.5,
        "{queue} {queue2}"
    );
}

#[test]
fn the_copies_are_told_together_and_one_by_one() {
    let registry = ArcKindRegistry::with_builtins();
    let mut sim = Simulation::new(&cameras(200), &registry, 1).unwrap();
    sim.set_trace(true);
    assert_eq!(sim.marking().as_slice(), [200, 0, 0, 1]);
    sim.step(&registry).unwrap();
    assert_eq!(sim.marking().as_slice(), [199, 0, 0, 1]);
    assert_eq!(sim.firing_count(TransitionId(0)), 1);
    // One camera at a time: one of them has started.
    let started = |k: u32| {
        let marking = sim.marking_in(&|_| k);
        let firing = sim.firing_count_in(TransitionId(0), &|_| k);
        assert_eq!(marking.as_slice()[0], if firing == 1 { 0 } else { 1 });
        firing
    };
    assert_eq!((0..200).map(started).sum::<usize>(), 1);
    sim.run_until(100.0, &registry).unwrap();
    assert_eq!(sim.firing_count(TransitionId(0)), 200);
    assert_eq!(sim.held_tokens(TransitionId(0)), 200);
    let mut numbers: Vec<Option<u32>> = (sim.take_events().iter())
        .filter(|e| e.transition == TransitionId(0))
        .map(|e| e.copy)
        .collect();
    numbers.sort_unstable();
    numbers.dedup();
    assert_eq!(numbers.first(), Some(&Some(1)));
    assert_eq!((numbers.len(), numbers.last()), (200, Some(&Some(200))));

    let stats = sim.statistics();
    assert_eq!(stats.transitions.len(), 2);
    let shoot = stats.transitions[0];
    let copies = shoot.copies.unwrap();
    assert_eq!(copies.count, 200);
    assert!(close(shoot.busy, 200.0) && close(copies.busy.least, 1.0));
    #[allow(clippy::cast_precision_loss)]
    let mean = shoot.ends as f64 / 200.0;
    assert!(copies.ends.least < mean && mean < copies.ends.most);
    assert_eq!(stats.places[0].copies.unwrap().max, 1);
    assert_eq!(stats.places[1].copies, None, "the queue is one for all");
    assert_eq!(stats.transitions[1].copies, None);
}

#[test]
fn too_many_copies_are_refused() {
    let registry = ArcKindRegistry::with_builtins();
    assert_eq!(
        Simulation::new(&cameras(u32::MAX), &registry, 1).err(),
        Some(SimError::TooManyCopies)
    );
    assert!(matches!(
        Simulation::new(&cameras(0), &registry, 1).err(),
        Some(SimError::Net(Error::NoObjects(_)))
    ));
}
