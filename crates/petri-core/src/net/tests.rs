//! Tests of [`super`].

use super::Net;
use super::arc::{Arc, ArcBends, Direction};
use super::node::{Delay, PlaceId, Transition, TransitionId, empirical_quantile};
use super::object::ObjectId;
use super::view::{Orientation, View};
use crate::{ArcKindRegistry, Error};

/// The mean of many samples, with a fixed stream of uniform numbers.
fn sample_mean(delay: &Delay) -> f64 {
    let mut x = 0x2545_f491_4f6c_dd1d_u64;
    let mut unit = || {
        // xorshift64*: enough for a test.
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        #[allow(clippy::cast_precision_loss)]
        let u = (x.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11) as f64 / (1_u64 << 53) as f64;
        u
    };
    let n = 200_000;
    (0..n).map(|_| delay.sample(&mut unit)).sum::<f64>() / f64::from(n)
}

#[test]
fn samples_of_each_law_average_to_its_mean() {
    let laws = [
        Delay::Uniform {
            mean: 4.0,
            spread: 1.0,
        },
        Delay::Exponential { mean: 2.0 },
        Delay::Normal {
            mean: 10.0,
            deviation: 2.0,
        },
        Delay::Erlang {
            mean: 6.0,
            shape: 3,
        },
        Delay::Empirical {
            points: vec![[1.0, 0.0], [2.0, 0.5], [6.0, 1.0]],
        },
    ];
    for law in laws {
        assert!(law.is_valid(), "{law:?}");
        let mean = sample_mean(&law);
        assert!(
            (mean - law.mean()).abs() < 0.02 * law.mean(),
            "{law:?}: {mean} against {}",
            law.mean()
        );
    }
}

#[test]
fn an_empirical_law_follows_its_points() {
    let points = vec![[1.0, 0.0], [2.0, 0.5], [6.0, 1.0]];
    let delay = Delay::Empirical {
        points: points.clone(),
    };
    // The mean: half between 1 and 2, half between 2 and 6.
    assert!((delay.mean() - (0.5 * 1.5 + 0.5 * 4.0)).abs() < 1e-12);
    for (u, x) in [(0.0, 1.0), (0.25, 1.5), (0.5, 2.0), (0.75, 4.0)] {
        assert!((empirical_quantile(&points, u) - x).abs() < 1e-12, "{u}");
    }
    let bad = |points: Vec<[f64; 2]>| !Delay::Empirical { points }.is_valid();
    assert!(bad(vec![[1.0, 0.0]]), "one point");
    assert!(bad(vec![[1.0, 0.1], [2.0, 1.0]]), "not from 0");
    assert!(bad(vec![[1.0, 0.0], [2.0, 0.9]]), "not to 1");
    assert!(bad(vec![[2.0, 0.0], [1.0, 1.0]]), "values go down");
    assert!(
        bad(vec![[1.0, 0.0], [2.0, 0.6], [3.0, 0.5], [4.0, 1.0]]),
        "F goes down"
    );
    assert!(
        !Delay::Erlang {
            mean: 1.0,
            shape: 0
        }
        .is_valid()
    );
}

#[test]
fn new_laws_are_written_with_their_names() {
    let json = serde_json::to_string(&Delay::Erlang {
        mean: 2.0,
        shape: 4,
    })
    .unwrap();
    assert_eq!(json, r#"{"law":"erlang","mean":2.0,"shape":4}"#);
    let normal: Delay =
        serde_json::from_str(r#"{"law":"normal","mean":1.0,"deviation":0.5}"#).unwrap();
    assert_eq!(
        normal,
        Delay::Normal {
            mean: 1.0,
            deviation: 0.5
        }
    );
}

/// P0 --2--> T0 --1--> P1, with an inhibitor arc from P1 to T0.
fn sample() -> (Net, PlaceId, PlaceId, TransitionId) {
    let mut net = Net::new("sample");
    let p0 = net.add_place("P0", 4);
    let p1 = net.add_place("P1", 0);
    let t0 = net.add_transition("T0", 0);
    net.add_input(p0, t0, 2, "standard");
    net.add_input(p1, t0, 2, "inhibitor");
    net.add_output(t0, p1, 1);
    (net, p0, p1, t0)
}

#[test]
fn fires_until_inhibited() {
    let registry = ArcKindRegistry::with_builtins();
    let (net, p0, p1, t0) = sample();
    net.validate(&registry).unwrap();
    let mut m = net.initial_marking();

    net.fire(t0, &mut m, &registry).unwrap();
    assert_eq!((m.get(p0), m.get(p1)), (Some(2), Some(1)));

    net.fire(t0, &mut m, &registry).unwrap();
    assert_eq!((m.get(p0), m.get(p1)), (Some(0), Some(2)));

    assert_eq!(net.fire(t0, &mut m, &registry), Err(Error::NotEnabled(t0)));
}

#[test]
fn dynamic_priority_counts_weighted_tokens() {
    let registry = ArcKindRegistry::with_builtins();
    let (mut net, p0, _, t0) = sample();
    net.add_input(p0, t0, 3, "dynamic-priority");
    let m = net.initial_marking();
    assert_eq!(net.dynamic_priority(t0, &m, &registry), Ok(12));
}

#[test]
fn only_dynamic_priority_arcs_may_have_negative_weight() {
    let registry = ArcKindRegistry::with_builtins();
    let (mut net, p0, _, t0) = sample();
    net.add_input(p0, t0, -2, "dynamic-priority");
    net.validate(&registry).unwrap();
    assert_eq!(
        net.dynamic_priority(t0, &net.initial_marking(), &registry),
        Ok(-8)
    );

    net.add_input(p0, t0, -1, "inhibitor");
    assert!(matches!(
        net.validate(&registry),
        Err(Error::InvalidWeight { .. })
    ));
    net.arcs.pop();
    net.add_input(p0, t0, 0, "dynamic-priority");
    assert!(matches!(
        net.validate(&registry),
        Err(Error::InvalidWeight { .. })
    ));
}

#[test]
fn removing_nodes_drops_their_arcs_and_shifts_ids() {
    let registry = ArcKindRegistry::with_builtins();
    let (mut net, p0, p1, t0) = sample();
    let t1 = net.add_transition("T1", 0);
    net.add_input(p1, t1, 1, "standard");
    net.add_output(t1, p0, 1);

    net.remove_place(p0).unwrap();
    // Only the arcs of P1 are left, and P1 is now place 0.
    assert!(net.arcs.iter().all(|a| a.place == PlaceId(0)));
    assert_eq!(net.arcs.len(), 3);

    net.remove_transition(t0).unwrap();
    assert_eq!(net.transitions.len(), 1);
    assert_eq!(net.arcs.len(), 1);
    assert_eq!(net.arcs[0].transition, TransitionId(0));
    net.validate(&registry).unwrap();

    assert_eq!(
        net.remove_place(PlaceId(5)),
        Err(Error::UnknownPlace(PlaceId(5)))
    );
}

#[test]
fn rejects_unknown_kind_and_non_standard_output() {
    let registry = ArcKindRegistry::with_builtins();
    let (mut net, p0, _, t0) = sample();
    net.add_input(p0, t0, 1, "teleport");
    assert_eq!(
        net.validate(&registry),
        Err(Error::UnknownArcKind("teleport".into()))
    );

    let (mut net, p0, _, t0) = sample();
    net.arcs.push(Arc {
        place: p0,
        transition: t0,
        direction: Direction::Output,
        weight: 1,
        kind: "inhibitor".into(),
        colours: crate::ArcColours::default(),
        number: None,
        weight_symbol: None,
        bends: ArcBends::default(),
        color: None,
        order: 0,
    });
    assert_eq!(
        net.validate(&registry),
        Err(Error::NonStandardOutputArc("inhibitor".into()))
    );
}

/// Two objects sharing `Queue` through a reference place.
fn two_objects() -> (Net, PlaceId, PlaceId, PlaceId) {
    let mut net = Net::new("objects");
    let source = net.add_object("Source", 0);
    let sink = net.add_object("Sink", 1);
    let queue = net.add_place("Queue", 2);
    let done = net.add_place("Done", 0);
    let reference = net.add_place("ignored", 7);
    net.places[queue.0 as usize].object = Some(source);
    net.places[reference.0 as usize].object = Some(sink);
    net.places[reference.0 as usize].reference = Some(queue);
    let serve = net.add_transition("Serve", 0);
    net.transitions[serve.0 as usize].object = Some(sink);
    net.add_input(reference, serve, 1, "standard");
    net.add_output(serve, done, 1);
    (net, queue, done, reference)
}

#[test]
fn a_reference_place_uses_the_tokens_of_its_place() {
    let registry = ArcKindRegistry::with_builtins();
    let (mut net, queue, done, reference) = two_objects();
    net.validate(&registry).unwrap();
    let mut m = net.initial_marking();
    assert_eq!(m.get(reference), Some(0));
    let serve = TransitionId(0);
    net.fire(serve, &mut m, &registry).unwrap();
    net.fire(serve, &mut m, &registry).unwrap();
    assert_eq!((m.get(queue), m.get(done)), (Some(0), Some(2)));
    assert!(!net.is_enabled(serve, &m, &registry).unwrap());
    // "ignored" is the reference's own name: it is called so in its object.
    assert_eq!(net.place_name(reference), "ignored");
    net.places[reference.0 as usize].name.clear();
    assert_eq!(net.place_name(reference), "Queue");
    assert_eq!(net.qualified_place_name(reference), "Source.Queue");
    assert_eq!(net.qualified_transition_name(serve), "Sink.Serve");
    assert_eq!(net.object_priority(serve), 1);
}

#[test]
fn removing_a_place_removes_its_references() {
    let (mut net, queue, ..) = two_objects();
    net.remove_place(queue).unwrap();
    assert_eq!(net.places.len(), 1);
    assert_eq!(net.places[0].name, "Done");
    assert!(net.arcs.iter().all(|a| a.direction == Direction::Output));
}

#[test]
fn nested_objects_have_paths_and_lose_no_children_when_one_goes() {
    let mut net = Net::default();
    let bank = net.add_object("Bank", 0);
    let hall = net.add_object("Hall", 0);
    let cashier = net.add_object("Cashier 1", 2);
    net.objects[hall.0 as usize].parent = Some(bank);
    net.objects[cashier.0 as usize].parent = Some(hall);
    let p = net.add_place("Queue", 0);
    net.places[p.0 as usize].object = Some(hall);
    net.validate(&ArcKindRegistry::default()).unwrap();
    assert_eq!(net.object_path(cashier), "Bank.Hall.Cashier 1");
    assert_eq!(net.ancestors(cashier), vec![hall, bank]);
    assert!(net.within(cashier, bank) && !net.within(bank, cashier));
    assert_eq!(net.children(Some(bank)), vec![hall]);
    assert_eq!(net.children(None), vec![bank]);
    // The hall goes: its place and its cashier are now in the bank.
    net.remove_object(hall).unwrap();
    assert_eq!(net.places[p.0 as usize].object, Some(bank));
    assert_eq!(net.objects[1].name, "Cashier 1");
    assert_eq!(net.objects[1].parent, Some(bank));
    assert_eq!(net.object_path(ObjectId(1)), "Bank.Cashier 1");
}

#[test]
fn an_object_inside_itself_is_refused() {
    let mut net = Net::default();
    let a = net.add_object("A", 0);
    let b = net.add_object("B", 0);
    net.objects[a.0 as usize].parent = Some(b);
    net.objects[b.0 as usize].parent = Some(a);
    let registry = ArcKindRegistry::default();
    assert!(matches!(
        net.validate(&registry),
        Err(Error::ObjectCycle(_))
    ));
    assert_eq!(net.ancestors(a), vec![b]);
    net.objects[b.0 as usize].parent = Some(ObjectId(7));
    assert_eq!(
        net.validate(&registry),
        Err(Error::UnknownObject(ObjectId(7)))
    );
}

#[test]
fn removing_an_object_keeps_its_nodes() {
    let (mut net, queue, _, reference) = two_objects();
    net.remove_object(ObjectId(0)).unwrap();
    assert_eq!(net.places[queue.0 as usize].object, None);
    assert_eq!(net.places[reference.0 as usize].object, Some(ObjectId(0)));
    assert_eq!(net.objects[0].name, "Sink");
}

#[test]
fn bad_references_and_objects_are_refused() {
    let registry = ArcKindRegistry::with_builtins();
    let (mut net, _, done, reference) = two_objects();
    net.places[done.0 as usize].reference = Some(reference);
    assert_eq!(net.validate(&registry), Err(Error::BadReference(done)));
    net.places[done.0 as usize].reference = None;
    net.transitions[0].object = Some(ObjectId(9));
    assert_eq!(
        net.validate(&registry),
        Err(Error::UnknownObject(ObjectId(9)))
    );
}

#[test]
fn a_net_has_the_views_it_says_or_those_it_has_a_layout_for() {
    let mut net = Net::new("views");
    let p = net.add_place("P", 0);
    assert_eq!(net.views_made(), [View::Net]);

    let o = net.add_object("O", 0);
    assert_eq!(net.views_made(), [View::Objects]);
    net.objects[o.0 as usize].folded_offset = Some([0.0, 0.0]);
    assert_eq!(net.views_made(), [View::Objects, View::Folded]);
    net.places[p.0 as usize].layouts.net = Some([1.0, 2.0]);
    assert_eq!(net.views_made(), View::ALL);

    // What it says goes before what it has a layout for; objects are never without theirs.
    net.views = vec![View::Net];
    assert_eq!(net.views_made(), [View::Net, View::Objects]);
    assert!(!net.has_view(View::Folded));
}

#[test]
fn a_transition_is_turned_in_one_view_only() {
    let mut net = Net::new("turns");
    let t = net.add_transition("T", 0);
    let t = &mut net.transitions[t.0 as usize];
    let turns = |t: &Transition| View::ALL.map(|v| t.turn(v));
    let (up, flat) = (Orientation::Vertical, Orientation::Horizontal);
    t.set_turn(View::Objects, &View::ALL, flat);
    assert_eq!(turns(t), [up, flat, up]);
    t.set_turn(View::Net, &View::ALL, flat);
    assert_eq!(turns(t), [flat, flat, up]);
    t.set_turn(View::Folded, &View::ALL, flat);
    assert!(t.layouts.is_empty(), "nothing kept where all are alike");
    // Views the net does not have go along.
    t.set_turn(View::Net, &[View::Net], up);
    assert_eq!(turns(t), [up; 3]);
    assert!(t.layouts.is_empty());
}

#[test]
fn two_arcs_from_one_place_need_the_tokens_of_both() {
    let registry = ArcKindRegistry::with_builtins();
    let mut net = Net::new("n");
    let t = net.add_transition("t", 0);
    // More places than are kept without memory of its own.
    let places: Vec<PlaceId> = (0..8).map(|i| net.add_place(format!("p{i}"), 3)).collect();
    for &p in &places {
        net.add_input(p, t, 2, "standard");
        net.add_input(p, t, 1, "standard");
        net.add_input(p, t, 3, "information");
    }
    let marking = net.initial_marking();
    assert!(net.is_enabled(t, &marking, &registry).unwrap());
    for p in [places[0], places[7]] {
        let mut less = net.clone();
        less[p].initial_tokens = 2;
        less.arcs.retain(|a| a.kind == "standard");
        let marking = less.initial_marking();
        assert!(!less.is_enabled(t, &marking, &registry).unwrap());
    }
}
