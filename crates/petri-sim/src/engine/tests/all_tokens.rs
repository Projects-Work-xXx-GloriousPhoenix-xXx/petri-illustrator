//! Tests of the arcs of all tokens.

use crate::Simulation;
use petri_core::{ArcKindRegistry, Delay, Error, Net, PlaceId, TokenColour, TransitionId};

/// A shop: sold goods come one by one each 1, and an order each 10 (delivered in 4) is of as many
/// as were sold.
fn shop() -> (Net, [PlaceId; 3], TransitionId) {
    let mut net = Net::new("shop");
    let stock = net.add_place("Stock", 100);
    let sold = net.add_place("Sold", 0);
    let time = net.add_place("Time", 1);
    let waits = net.add_place("Waits", 0);
    let sell = net.add_transition("Sell", 0);
    let clock = net.add_transition("Clock", 0);
    let order = net.add_transition("Order", 0);
    net.transitions[0].delay = Delay::Constant { value: 1.0 };
    net.transitions[0].channels = Some(1);
    net.transitions[1].delay = Delay::Constant { value: 10.5 };
    net.transitions[2].delay = Delay::Constant { value: 4.0 };
    net.add_input(stock, sell, 1, "standard");
    net.add_output(sell, sold, 1);
    net.add_input(time, clock, 1, "standard");
    net.add_output(clock, waits, 1);
    net.add_input(waits, order, 1, "standard");
    net.add_input(sold, order, 1, "all");
    net.add_output(order, stock, 1);
    net.arcs.last_mut().unwrap().kind = "all".into();
    (net, [stock, sold, waits], order)
}

#[test]
fn an_order_is_of_as_many_as_were_sold() {
    let registry = ArcKindRegistry::with_builtins();
    let (net, [stock, sold, _], _) = shop();
    let mut sim = Simulation::new(&net, &registry, 1).unwrap();
    sim.run_until(10.75, &registry).unwrap();
    assert_eq!(sim.marking().get(sold), Some(0), "all 10 are ordered");
    assert_eq!(sim.marking().get(stock), Some(89), "one is being sold");
    sim.run_until(14.75, &registry).unwrap();
    assert_eq!(sim.marking().get(sold), Some(4), "sold since");
    assert_eq!(sim.marking().get(stock), Some(95));
}

#[test]
fn it_needs_its_weight_and_the_output_multiplies_by_its_own() {
    let registry = ArcKindRegistry::with_builtins();
    let mut net = Net::new("");
    let from = net.add_place("", 2);
    let to = net.add_place("", 0);
    let t = net.add_transition("", 0);
    net.add_input(from, t, 3, "all");
    net.add_output(t, to, 2);
    net.arcs[1].kind = "all".into();
    let mut marking = net.initial_marking();
    assert!(!net.is_enabled(t, &marking, &registry).unwrap());
    marking.give(from, 5).unwrap();
    net.fire(t, &mut marking, &registry).unwrap();
    assert_eq!(marking.as_slice(), [0, 14]);
    net.arcs.remove(0);
    assert_eq!(net.validate(&registry), Err(Error::NothingTakenWhole(t)));
}

#[test]
fn of_coloured_tokens_it_takes_all_of_the_colour() {
    let registry = ArcKindRegistry::with_builtins();
    let mut net = Net::new("");
    net.colours = vec![TokenColour {
        name: "red".into(),
        color: petri_core::Rgb([255, 0, 0]),
    }];
    let from = net.add_place("", 2);
    let to = net.add_place("", 0);
    net.places[0].coloured.insert("red".into(), 3);
    let t = net.add_transition("", 0);
    net.add_input(from, t, 0, "all");
    net.arcs[0].colours.of.insert("red".into(), 1);
    net.add_output(t, to, 1);
    net.arcs[1].kind = "all".into();
    let mut sim = Simulation::new(&net, &registry, 1).unwrap();
    sim.run_until(1.0, &registry).unwrap();
    assert_eq!(sim.marking().get(from), Some(2), "the plain ones stay");
    assert_eq!(sim.marking().get(to), Some(3), "plain ones, as many");
}

/// An interrupted firing gives back every token it took.
#[test]
fn an_interrupted_firing_gives_all_back() {
    let registry = ArcKindRegistry::with_builtins();
    let mut net = Net::new("");
    let from = net.add_place("", 7);
    let on = net.add_place("", 1);
    let off = net.add_place("", 0);
    let work = net.add_transition("", 0);
    let stop = net.add_transition("", 0);
    net.transitions[0].delay = Delay::Constant { value: 5.0 };
    net.add_input(from, work, 1, "all");
    net.add_input(on, work, 1, "hold");
    net.add_output(work, off, 1);
    net.add_input(on, stop, 1, "standard");
    net.add_output(stop, off, 1);
    net.transitions[0].priority = 1;
    let mut sim = Simulation::new(&net, &registry, 1).unwrap();
    sim.run_until(6.0, &registry).unwrap();
    assert_eq!(sim.marking().get(from), Some(7));
    assert_eq!(sim.marking().get(off), Some(1));
}
