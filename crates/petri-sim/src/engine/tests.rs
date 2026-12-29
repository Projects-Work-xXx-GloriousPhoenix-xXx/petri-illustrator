//! Tests of [`super`].

mod all_tokens;
mod choice;
mod colours;
mod copies;
mod numbers;
mod token_times;

use super::{EventKind, SimError, Simulation, Sought};
use petri_core::{
    ArcKindRegistry, Condition, Delay, Error, Group, Measure, Net, PlaceId, Quantity, Sign, Test,
    TransitionId,
};

fn all(tests: &[(Quantity, Sign, f64)]) -> Group {
    let test = |&(what, sign, value)| Condition::Test(Test::new(what, sign, value));
    Group {
        any: false,
        of: tests.iter().map(test).collect(),
    }
}

/// The token is in P0 for no time, at 0, 5, 10…, and in P1 for none, at 2, 7, 12….
#[test]
fn a_run_stops_where_a_condition_comes_true() {
    let registry = ArcKindRegistry::with_builtins();
    let (net, t0, t1) = cycle();
    let mut run = Simulation::new(&net, &registry, 1).unwrap();
    let mut seek = |condition: &Group, end: f64, at_once: bool| {
        let mut was_false = at_once;
        loop {
            match run.run_until_true(condition, &mut was_false, end, &registry, 1) {
                Ok(Sought::More) => {}
                other => return (other.unwrap(), run.time()),
            }
        }
    };
    let in_p1 = all(&[(Quantity::Tokens(PlaceId(1)), Sign::Equal, 1.0)]);
    let start = all(&[(Quantity::Tokens(PlaceId(0)), Sign::Equal, 1.0)]);
    assert_eq!(seek(&start, 100.0, true), (Sought::Found, 0.0));
    assert_eq!(seek(&in_p1, 100.0, false), (Sought::Found, 2.0));
    assert_eq!(seek(&in_p1, 100.0, false), (Sought::Found, 7.0), "the next");
    let ended = all(&[
        (Quantity::Ended(t0), Sign::AtLeast, 3.0),
        (Quantity::Ended(t1), Sign::AtLeast, 3.0),
    ]);
    assert_eq!(seek(&ended, 100.0, false), (Sought::Found, 15.0));
    // Between events (17 and 20), at the moment itself.
    let time = all(&[
        (Quantity::Time, Sign::AtLeast, 18.5),
        (Quantity::Ended(t0), Sign::Equal, 4.0),
    ]);
    assert_eq!(seek(&time, 100.0, false), (Sought::Found, 18.5));
    let after = all(&[(Quantity::Time, Sign::More, 19.0)]);
    assert_eq!(
        seek(&after, 100.0, false),
        (Sought::Found, 19.0_f64.next_up())
    );
    let never = all(&[(Quantity::Tokens(PlaceId(1)), Sign::AtLeast, 2.0)]);
    assert_eq!(seek(&never, 30.0, false), (Sought::End, 30.0));
    assert_eq!(run.quantity(&Measure::new(Quantity::Ended(t1))), 6.0);
}

/// Looking for a condition changes nothing in what happens.
#[test]
fn a_run_wound_on_is_the_same_run() {
    let registry = ArcKindRegistry::with_builtins();
    let (mut net, t0, t1) = cycle();
    for t in [t0, t1] {
        net.transitions[t.0 as usize].delay = Delay::Exponential { mean: 1.0 };
    }
    let mut plain = Simulation::new(&net, &registry, 7).unwrap();
    plain.run_until(200.0, &registry).unwrap();
    let mut wound = Simulation::new(&net, &registry, 7).unwrap();
    let time = all(&[(Quantity::Time, Sign::Equal, 50.0)]);
    for _ in 0..2 {
        let mut was_false = false;
        wound
            .run_until_true(&time, &mut was_false, 200.0, &registry, u64::MAX)
            .unwrap();
    }
    let (a, b) = (plain.statistics(), wound.statistics());
    for (a, b) in a.transitions.iter().zip(&b.transitions) {
        assert_eq!(a.ends, b.ends);
        assert!(close(a.busy, b.busy));
    }
}

fn constant(net: &mut Net, t: TransitionId, value: f64) {
    net.transitions[t.0 as usize].delay = Delay::Constant { value };
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// One token goes round P0 → T0 (2) → P1 → T1 (3) → P0.
fn cycle() -> (Net, TransitionId, TransitionId) {
    let mut net = Net::new("cycle");
    let p0 = net.add_place("P0", 1);
    let p1 = net.add_place("P1", 0);
    let t0 = net.add_transition("T0", 0);
    let t1 = net.add_transition("T1", 0);
    net.add_input(p0, t0, 1, "standard");
    net.add_output(t0, p1, 1);
    net.add_input(p1, t1, 1, "standard");
    net.add_output(t1, p0, 1);
    constant(&mut net, t0, 2.0);
    constant(&mut net, t1, 3.0);
    (net, t0, t1)
}

#[test]
fn a_run_is_between_firings_after_the_ends_due_and_before_the_next_start() {
    let registry = ArcKindRegistry::with_builtins();
    let (net, _, _) = cycle();
    let mut sim = Simulation::new(&net, &registry, 1).unwrap();
    assert!(!sim.between_firings());
    sim.step(&registry).unwrap(); // T0 starts at 0
    assert!(!sim.between_firings());
    sim.step(&registry).unwrap(); // T0 ends at 2: its token is in P1
    assert!(sim.between_firings());
    assert!(close(sim.time(), 2.0));
    assert_eq!(sim.marking().as_slice(), &[0, 1]);
    sim.step(&registry).unwrap(); // T1 takes it at once
    assert!(!sim.between_firings());
    assert_eq!(sim.marking().as_slice(), &[0, 0]);
}

#[test]
fn zero_delays_that_make_tokens_stop_the_run_instead_of_running_forever() {
    // T0 takes one token and puts two back at once: some transition can always start, and
    // time never moves on.
    let registry = ArcKindRegistry::with_builtins();
    let mut net = Net::new("growing");
    let p0 = net.add_place("P0", 1);
    let t0 = net.add_transition("T0", 0);
    net.add_input(p0, t0, 1, "standard");
    net.add_output(t0, p0, 2);
    let mut sim = Simulation::new(&net, &registry, 1).unwrap();
    let started = std::time::Instant::now();
    let error = sim.run_until(1.0, &registry).unwrap_err();
    assert!(matches!(error, SimError::ZeroDelayLoop { .. }), "{error}");
    assert!(close(sim.time(), 0.0));
    assert!(started.elapsed() < std::time::Duration::from_secs(30));
}

#[test]
fn too_many_firings_at_once_are_refused_by_the_name_of_the_transition() {
    let registry = ArcKindRegistry::with_builtins();
    let mut net = Net::new("crowd");
    let p0 = net.add_place("P0", u64::MAX);
    let t0 = net.add_transition("T0", 0);
    net[t0].delay = Delay::Constant { value: 1.0 };
    net.add_input(p0, t0, 1, "standard");
    let mut sim = Simulation::new(&net, &registry, 1).unwrap();
    let error = sim.run_until(1.0, &registry).unwrap_err();
    assert!(
        error.to_string().starts_with("`T0` starts more than"),
        "{error}"
    );
}

#[test]
fn constant_delays_give_exact_statistics() {
    let registry = ArcKindRegistry::with_builtins();
    let (net, _, _) = cycle();
    let mut sim = Simulation::new(&net, &registry, 1).unwrap();
    sim.run_until(100.0, &registry).unwrap();
    let stats = sim.statistics();
    assert!(close(stats.period, 100.0));
    // T0 fires 2 of every 5 time units, T1 the other 3; the token is in neither place.
    assert!(close(stats.transitions[0].busy, 0.4));
    assert!(close(stats.transitions[1].busy, 0.6));
    assert_eq!(stats.transitions[0].ends, 20);
    assert_eq!(stats.transitions[1].ends, 20);
    assert!(close(stats.places[0].mean, 0.0));
    assert_eq!(stats.places[0].max, 1);
}

#[test]
fn warmup_is_not_counted() {
    let registry = ArcKindRegistry::with_builtins();
    let (net, _, _) = cycle();
    let mut sim = Simulation::new(&net, &registry, 1).unwrap();
    sim.set_warmup(50.0);
    sim.run_until(100.0, &registry).unwrap();
    let stats = sim.statistics();
    assert!(close(stats.period, 50.0));
    assert!(close(stats.transitions[0].busy, 0.4));
    assert_eq!(stats.transitions[0].ends, 10);
}

#[test]
fn steps_go_from_moment_to_moment() {
    let registry = ArcKindRegistry::with_builtins();
    let (net, t0, t1) = cycle();
    let mut sim = Simulation::new(&net, &registry, 1).unwrap();
    sim.set_trace(true);
    // One thing per step: T0 starts; at 2 it ends (the token is in P1); then T1 starts.
    assert!(sim.step(&registry).unwrap());
    assert_eq!(sim.firing_until(t0), Some(2.0));
    assert!(sim.step(&registry).unwrap());
    assert!(close(sim.time(), 2.0));
    assert_eq!(sim.marking().as_slice(), [0, 1]);
    assert_eq!(sim.firing_until(t1), None);
    assert!(sim.step(&registry).unwrap());
    assert_eq!(sim.firing_until(t1), Some(5.0));
    let kinds: Vec<_> = sim.take_events().iter().map(|e| e.kind).collect();
    assert_eq!(kinds, [EventKind::Start, EventKind::End, EventKind::Start]);
}

#[test]
fn losing_a_held_token_interrupts_the_firing() {
    let registry = ArcKindRegistry::with_builtins();
    let mut net = Net::new("hold");
    let work = net.add_place("work", 1);
    let condition = net.add_place("condition", 1);
    let done = net.add_place("done", 0);
    let start = net.add_place("start", 1);
    let go = net.add_place("go", 0);
    let long = net.add_transition("long", 0);
    let timer = net.add_transition("timer", 0);
    let kill = net.add_transition("kill", 0);
    net.add_input(work, long, 1, "standard");
    net.add_input(condition, long, 1, "hold");
    net.add_output(long, done, 1);
    net.add_input(start, timer, 1, "standard");
    net.add_output(timer, go, 1);
    net.add_input(go, kill, 1, "standard");
    net.add_input(condition, kill, 1, "standard");
    constant(&mut net, long, 10.0);
    constant(&mut net, timer, 5.0);
    constant(&mut net, kill, 1.0);

    let mut sim = Simulation::new(&net, &registry, 1).unwrap();
    sim.run_until(20.0, &registry).unwrap();
    let stats = sim.statistics();
    // At 5 `kill` takes the condition: `long` stops and gives its token back.
    assert_eq!(stats.transitions[long.0 as usize].interrupts, 1);
    assert_eq!(stats.transitions[long.0 as usize].ends, 0);
    assert!(close(stats.transitions[long.0 as usize].busy, 5.0 / 20.0));
    assert_eq!(sim.marking().get(work), Some(1));
    assert_eq!(sim.marking().get(done), Some(0));
}

#[test]
fn random_delays_have_the_right_mean() {
    let registry = ArcKindRegistry::with_builtins();
    let (mut net, t0, t1) = cycle();
    net.transitions[t0.0 as usize].delay = Delay::Exponential { mean: 2.0 };
    net.transitions[t1.0 as usize].delay = Delay::Uniform {
        mean: 3.0,
        spread: 1.0,
    };
    let mut sim = Simulation::new(&net, &registry, 11).unwrap();
    sim.run_until(100_000.0, &registry).unwrap();
    let busy = sim.statistics().transitions[0].busy;
    assert!((busy - 0.4).abs() < 0.01, "{busy}");
}

#[test]
fn zero_delays_end_in_the_next_round_of_the_same_moment() {
    let registry = ArcKindRegistry::with_builtins();
    let (mut net, t0, t1) = cycle();
    constant(&mut net, t0, 0.0);
    let mut sim = Simulation::new(&net, &registry, 1).unwrap();
    sim.set_trace(true);
    for _ in 0..3 {
        assert!(sim.step(&registry).unwrap());
    }
    assert!(close(sim.time(), 0.0));
    let events: Vec<_> = sim
        .take_events()
        .iter()
        .map(|e| (e.transition, e.kind))
        .collect();
    assert_eq!(
        events,
        [
            (t0, EventKind::Start),
            (t0, EventKind::End),
            (t1, EventKind::Start)
        ]
    );
}

#[test]
fn a_run_in_pieces_is_the_same_as_in_one_go() {
    let registry = ArcKindRegistry::with_builtins();
    let (mut net, t0, _) = cycle();
    net.transitions[t0.0 as usize].delay = Delay::Exponential { mean: 2.0 };
    let mut whole = Simulation::new(&net, &registry, 9).unwrap();
    whole.run_until(500.0, &registry).unwrap();
    let mut pieces = Simulation::new(&net, &registry, 9).unwrap();
    let mut calls = 0;
    while !pieces.run_until_bounded(500.0, &registry, 7).unwrap() {
        calls += 1;
    }
    assert!(calls > 10);
    assert_eq!(pieces.statistics(), whole.statistics());
    assert!(close(pieces.time(), 500.0));
}

#[test]
fn a_dead_net_stops() {
    let registry = ArcKindRegistry::with_builtins();
    let mut net = Net::new("dead");
    let p = net.add_place("P", 1);
    let t = net.add_transition("T", 0);
    net.add_input(p, t, 1, "standard");
    let mut sim = Simulation::new(&net, &registry, 1).unwrap();
    assert!(sim.step(&registry).unwrap());
    assert!(sim.step(&registry).unwrap());
    assert!(!sim.step(&registry).unwrap());
    sim.run_until(10.0, &registry).unwrap();
    assert!(close(sim.time(), 10.0));
}

#[test]
fn a_cycle_of_zero_delays_is_reported() {
    let registry = ArcKindRegistry::with_builtins();
    let (mut net, t0, t1) = cycle();
    constant(&mut net, t0, 0.0);
    constant(&mut net, t1, 0.0);
    let mut sim = Simulation::new(&net, &registry, 1).unwrap();
    // The one token is in one of the two transitions when the run gives up.
    match sim.run_until(10.0, &registry) {
        Err(SimError::ZeroDelayLoop { time, transitions }) => {
            assert!(close(time, 0.0));
            assert_eq!(transitions.len(), 1);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_invalid_delay_is_refused() {
    let registry = ArcKindRegistry::with_builtins();
    let (mut net, t0, _) = cycle();
    constant(&mut net, t0, -1.0);
    assert!(matches!(
        Simulation::new(&net, &registry, 1),
        Err(SimError::Net(Error::InvalidDelay(_)))
    ));
}

/// Also if the last thing before it is the end of a firing after which nothing starts.
#[test]
fn a_run_stops_at_the_time_asked_for() {
    let registry = ArcKindRegistry::with_builtins();
    let mut net = Net::new("");
    let p = net.add_place("", 2);
    let done = net.add_place("", 0);
    for value in [2.0, 9.0] {
        let t = net.add_transition("", 0);
        net.transitions[t.0 as usize].delay = Delay::Constant { value };
        net.transitions[t.0 as usize].channels = Some(1);
        net.add_input(p, t, 1, "standard");
        net.add_output(t, done, 1);
    }
    let mut sim = Simulation::new(&net, &registry, 1).unwrap();
    for end in [2.0, 3.0, 5.0] {
        sim.run_until(end, &registry).unwrap();
        assert_eq!(sim.time().to_bits(), end.to_bits());
    }
}
