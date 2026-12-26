//! Coloured tokens.

use super::close;
use crate::{Simulation, choices, fire, initial_marking};
use petri_core::{
    ArcKindRegistry, ColourValues, Condition, Delay, Error, Group, Measure, Net, OfColour, PlaceId,
    Quantity, Rgb, Test, TokenColour, TransitionId,
};

/// Red and blue orders in one queue, a server that takes them, and what it has served.
fn shop(red: u64, blue: u64) -> (Net, [PlaceId; 3], TransitionId) {
    let mut net = Net::new("shop");
    for (name, color) in [("red", [255, 0, 0]), ("blue", [0, 0, 255])] {
        net.colours.push(TokenColour {
            name: name.into(),
            color: Rgb(color),
        });
    }
    let queue = net.add_place("queue", 0);
    let free = net.add_place("free", 1);
    let done = net.add_place("done", 0);
    let serve = net.add_transition("serve", 0);
    net[queue].coloured = [("red".into(), red), ("blue".into(), blue)].into();
    net[serve].delay = Delay::Constant { value: 1.0 };
    net.add_input(queue, serve, 1, "standard");
    net.add_input(free, serve, 1, "standard");
    net.add_output(serve, done, 1);
    net.add_output(serve, free, 1);
    net.arcs[0].colours.any = true;
    net.arcs[2].colours.any = true;
    (net, [queue, free, done], serve)
}

fn run(net: &Net, time: f64, seed: u64) -> Simulation {
    let registry = ArcKindRegistry::with_builtins();
    let mut run = Simulation::new(net, &registry, seed).unwrap();
    run.run_until(time, &registry).unwrap();
    run
}

#[test]
fn a_token_leaves_in_the_colour_it_came_in() {
    let (net, [queue, free, done], serve) = shop(3, 2);
    let run = run(&net, 10.0, 1);
    let of = |p, kind| run.marking().of_kind(p, kind, 3).unwrap();
    assert_eq!([0, 1, 2].map(|k| of(done, k)), [0, 3, 2]);
    assert_eq!([0, 1, 2].map(|k| of(free, k)), [1, 0, 0]);
    assert_eq!(run.marking().get(done), Some(5));
    assert_eq!(run.marking().get(queue), Some(0));
    // One server: one at a time, five in all.
    let stats = run.statistics();
    assert_eq!(stats.transitions[serve.0 as usize].ends, 5);
    assert!(close(stats.transitions[0].busy, 0.5));
    let ends = |k: usize| stats.kinds[k].transitions[0].unwrap().ends;
    assert_eq!([0, 1, 2].map(ends), [0, 3, 2]);
    let mean: f64 = stats.kinds.iter().map(|k| k.places[0].mean).sum();
    assert!(close(mean, stats.places[0].mean));
}

#[test]
fn a_colour_may_have_a_delay_and_a_priority_of_its_own() {
    let (mut net, [_, _, done], serve) = shop(2, 2);
    net[serve].by_colour = [(
        "blue".into(),
        ColourValues {
            delay: Some(Delay::Constant { value: 3.0 }),
            priority: Some(1),
        },
    )]
    .into();
    for seed in 0..10 {
        // The blue ones first, three hours each, then a red one.
        let run = run(&net, 7.0, seed);
        let of = |kind| run.marking().of_kind(done, kind, 3).unwrap();
        assert_eq!([of(1), of(2)], [1, 2], "{seed}");
    }
}

#[test]
fn the_channels_are_for_all_colours_together() {
    let (mut net, _, serve) = shop(5, 5);
    net[PlaceId(1)].initial_tokens = 10;
    net[serve].channels = Some(3);
    let registry = ArcKindRegistry::with_builtins();
    let mut run = Simulation::new(&net, &registry, 1).unwrap();
    run.run_until(0.5, &registry).unwrap();
    assert_eq!(run.firing_count(serve), 3);
    assert_eq!(run.held_tokens(serve), 6);
}

#[test]
fn every_token_is_as_likely_to_be_taken() {
    let (net, [_, _, done], _) = shop(3, 1);
    let registry = ArcKindRegistry::with_builtins();
    let mut blue = 0;
    for seed in 0..2000 {
        let mut run = Simulation::new(&net, &registry, seed).unwrap();
        run.run_until(1.0, &registry).unwrap();
        blue += run.marking().of_kind(done, 2, 3).unwrap();
    }
    assert!((400..600).contains(&blue), "{blue}");
}

#[test]
fn an_arc_takes_and_tests_tokens_of_the_colours_it_names() {
    // Two red and a plain one make a blue; not while there are three tokens in the store.
    let (mut net, [queue, free, done], _) = shop(5, 0);
    net.arcs.clear();
    let make = TransitionId(0);
    net[make].channels = Some(1);
    net[free].initial_tokens = 9;
    net.add_input(queue, make, 0, "standard");
    net.arcs[0].colours.of = [("red".into(), 2)].into();
    net.add_input(free, make, 1, "standard");
    net.add_output(make, done, 0);
    net.arcs[2].colours.of = [("blue".into(), 1)].into();
    let end = run(&net, 100.0, 1);
    assert_eq!(end.marking().of_kind(done, 2, 3), Some(2));
    assert_eq!(end.marking().get(queue), Some(1));
    // An inhibitor arc of any colour counts them all.
    net.add_input(done, make, 1, "inhibitor");
    net.arcs[3].colours.any = true;
    let end = run(&net, 100.0, 1);
    assert_eq!(end.marking().get(done), Some(1));
    // One of a colour does not see the others.
    net.arcs[3].colours.any = false;
    net.arcs[3].colours.of = [("red".into(), 1)].into();
    net.arcs[3].weight = 0;
    let end = run(&net, 100.0, 1);
    assert_eq!(end.marking().get(done), Some(2));
}

#[test]
fn a_counted_object_keeps_the_colours_apart() {
    let (mut net, [queue, free, done], serve) = shop(3, 3);
    let desk = net.add_object("Desk", 0);
    net.objects[desk.0 as usize].count = 2;
    net[free].object = Some(desk);
    net[serve].object = Some(desk);
    let run = run(&net, 1.5, 1);
    assert_eq!(run.marking().get(done), Some(2));
    assert_eq!(run.marking().get(queue), Some(2));
    let by_kind = |p: PlaceId| {
        (0..3)
            .map(|k| run.marking().of_kind(p, k, 3).unwrap())
            .sum()
    };
    let all: u64 = by_kind(done);
    assert_eq!(all, 2);
    assert_eq!(run.statistics().transitions[0].copies.unwrap().count, 2);
}

#[test]
fn firing_by_hand_takes_the_colour_chosen() {
    let (net, [_, _, done], serve) = shop(1, 1);
    let registry = ArcKindRegistry::with_builtins();
    let mut marking = initial_marking(&net, &registry);
    let kinds: Vec<_> = (choices(&net, &marking, &registry).unwrap().iter())
        .map(|c| (c.transition, c.kind))
        .collect();
    assert_eq!(kinds, [(serve, Some(1)), (serve, Some(2))]);
    fire(&net, serve, Some(2), &mut marking, &registry).unwrap();
    assert_eq!(marking.of_kind(done, 2, 3), Some(1));
    assert!(fire(&net, serve, Some(2), &mut marking, &registry).is_err());
}

#[test]
fn colours_that_are_not_there_are_refused() {
    let registry = ArcKindRegistry::with_builtins();
    let (mut net, _, serve) = shop(1, 1);
    net.arcs[0].colours.any = false;
    assert_eq!(net.validate(&registry), Err(Error::NoColourTaken(serve)));
    net.arcs[0].colours.any = true;
    net.places[0].coloured.insert("green".into(), 1);
    assert_eq!(
        net.validate(&registry),
        Err(Error::UnknownColour("green".into()))
    );
    net.remove_colour("green");
    net.rename_colour("red", "scarlet");
    assert_eq!(net.validate(&registry), Ok(()));
    assert_eq!(net.places[0].coloured["scarlet"], 1);
}

#[test]
fn a_condition_may_count_one_colour() {
    let (net, [queue, _, done], serve) = shop(5, 3);
    let registry = ArcKindRegistry::with_builtins();
    let blue = OfColour::Colour("blue".into());
    for what in [Quantity::Tokens(done), Quantity::Ended(serve)] {
        let measure = |colour: &OfColour| Measure {
            what,
            colour: colour.clone(),
        };
        let test = Test {
            left: measure(&blue),
            value: 2.0,
            ..Test::default()
        };
        let condition = Group {
            any: false,
            of: vec![Condition::Test(test)],
        };
        let mut run = Simulation::new(&net, &registry, 4).unwrap();
        run.run_until_true(&condition, &mut false, 100.0, &registry, u64::MAX)
            .unwrap();
        let of = |colour| run.quantity(&measure(&colour));
        assert!(close(of(blue.clone()), 2.0));
        assert!(close(of(OfColour::Plain), 0.0));
        assert!(close(of(OfColour::Colour("green".into())), 0.0));
        let red = of(OfColour::Colour("red".into()));
        assert!(close(of(OfColour::All), red + 2.0));
    }
    // Without coloured tokens all are plain.
    let mut plain = Net::new("plain");
    plain.add_place("P", 4);
    let run = Simulation::new(&plain, &registry, 1).unwrap();
    for (colour, tokens) in [(OfColour::Plain, 4.0), (blue, 0.0)] {
        let what = Quantity::Tokens(queue);
        let measure = Measure { what, colour };
        assert!(close(run.quantity(&measure), tokens));
    }
}

#[test]
fn a_condition_may_compare_colours_and_look_at_firings_in_progress() {
    let (mut net, [queue, free, _], serve) = shop(5, 2);
    net[free].initial_tokens = 2;
    let registry = ArcKindRegistry::with_builtins();
    let of = |what, colour: &str| Measure {
        what,
        colour: OfColour::Colour(colour.into()),
    };
    let until = |test: Test| {
        let condition = Group {
            any: false,
            of: vec![Condition::Test(test)],
        };
        let mut run = Simulation::new(&net, &registry, 2).unwrap();
        let found = run
            .run_until_true(&condition, &mut false, 50.0, &registry, u64::MAX)
            .unwrap();
        assert_eq!(found, crate::Sought::Found);
        run
    };
    // No more red in the queue than blue.
    let tokens = Quantity::Tokens(queue);
    let run = until(Test {
        left: of(tokens, "blue"),
        than: Some(of(tokens, "red")),
        ..Test::default()
    });
    assert!(run.quantity(&of(tokens, "red")) <= run.quantity(&of(tokens, "blue")));
    assert!(run.time() > 0.0);
    // Both servers busy with red.
    let firing = Quantity::Firing(serve);
    let run = until(Test {
        left: of(firing, "red"),
        value: 2.0,
        ..Test::default()
    });
    assert!(close(run.quantity(&Measure::new(firing)), 2.0));
    assert!(close(run.quantity(&of(firing, "blue")), 0.0));
}
