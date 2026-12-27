//! Tests of [`super`].

use super::fields::{Of, of, set_of};
use super::*;
use crate::app::{App, Mode};
use petri_core::{ColourValues, TransitionId};

/// Two red orders and a blue one, and a desk that takes any.
fn shop() -> Net {
    let mut net = Net::new("shop");
    for _ in 0..2 {
        let colour = next_colour(&net);
        net.colours.push(colour);
    }
    let queue = net.add_place("queue", 1);
    let done = net.add_place("done", 0);
    let serve = net.add_transition("serve", 0);
    net[queue].coloured = [("red".into(), 2), ("blue".into(), 1)].into();
    net.add_input(queue, serve, 1, "standard");
    net.add_output(serve, done, 1);
    net.arcs[0].colours.any = true;
    net.arcs[1].colours.any = true;
    net
}

fn app(net: Net) -> App {
    let mut app = App::default();
    app.load_new(net);
    app
}

fn held(dots: &[Dot]) -> Vec<u64> {
    dots.iter().map(|d| d.tokens).collect()
}

#[test]
fn new_colours_have_names_of_their_own() {
    let mut net = Net::new("n");
    for _ in 0..20 {
        let colour = next_colour(&net);
        assert!(net.colour(&colour.name).is_none(), "{}", colour.name);
        net.colours.push(colour);
    }
}

#[test]
fn what_an_arc_takes_is_chosen_from_the_list_and_keeps_its_number() {
    let mut net = shop();
    let colours = net.colours.clone();
    let arc = &mut net.arcs[0];
    arc.weight = 3;
    arc.weight_symbol = Some("n".into());
    assert_eq!(of(arc), Of::Any);
    set_of(arc, &Of::One("blue".into()), &colours);
    assert_eq!((arc.weight, arc.colours.of["blue"]), (0, 3));
    assert_eq!(arc.weight_symbol, None);
    set_of(arc, &Of::Several, &colours);
    assert_eq!((of(arc), arc.colours.of["red"]), (Of::Several, 1));
    set_of(arc, &Of::Plain, &colours);
    assert_eq!((of(arc), arc.colours.is_empty()), (Of::Plain, true));
}

fn net_order(parts: &[super::drawing::Part], colours: &[TokenColour]) {
    let shown: Vec<_> = parts.iter().map(super::drawing::Part::color).collect();
    let list: Vec<_> = colours.iter().map(|c| Some(c.color)).collect();
    assert_eq!(shown, list);
}

#[test]
fn the_label_of_an_arc_shows_the_colours_and_not_ones() {
    let net = shop();
    let parts = arc_parts(&net.arcs[0], &net.colours);
    assert_eq!(parts.len(), 1);
    let mut arc = net.arcs[0].clone();
    arc.colours.any = false;
    assert!(arc_parts(&arc, &net.colours).is_empty());
    arc.colours.of = [("blue".into(), 2), ("red".into(), 1)].into();
    assert_eq!(arc_parts(&arc, &net.colours).len(), 3);
    arc.weight = 0;
    // In the order of the list, not of the names.
    let red_first = arc_parts(&arc, &net.colours);
    net_order(&red_first, &net.colours);
}

#[test]
fn the_token_game_fires_with_the_colour_chosen_and_shows_it() {
    let mut app = app(shop());
    app.set_mode(Mode::Play);
    let done = PlaceId(1);
    assert_eq!(held(&app.dots_in(&app.marking, PlaceId(0))), [1, 2, 1]);
    app.fire(TransitionId(0));
    assert_eq!(held(&app.dots_in(&app.marking, done)), [1, 0, 0]);
    app.fire(TransitionId(0));
    assert_eq!(held(&app.dots_in(&app.marking, done)), [1, 1, 0]);
}

#[test]
fn a_colour_preferred_by_the_transition_goes_first() {
    let mut net = shop();
    let own = ColourValues {
        priority: Some(5),
        ..ColourValues::default()
    };
    net.transitions[0].by_colour = [("blue".into(), own)].into();
    let mut app = app(net);
    app.set_mode(Mode::Play);
    app.fire(TransitionId(0));
    assert_eq!(held(&app.dots_in(&app.marking, PlaceId(1))), [0, 0, 1]);
}

#[test]
fn a_copy_brings_the_colours_it_uses() {
    let net = shop();
    let all = crate::diagram::select_all(&net);
    let fragment = crate::diagram::extract(&net, &all);
    assert_eq!(fragment.colours, net.colours);
    let mut other = Net::new("other");
    other.colours.push(TokenColour {
        name: "blue".into(),
        color: Rgb([1, 2, 3]),
    });
    crate::diagram::merge(&mut other, &fragment, Vec2::ZERO);
    // Its own blue stays as it is.
    assert_eq!(other.colours[0].color, Rgb([1, 2, 3]));
    assert_eq!(other.colours[1].name, "red");
    assert_eq!(other.places[0].coloured["red"], 2);
}

#[test]
fn the_switch_hides_colours_and_makes_the_tokens_plain() {
    let mut app = App::default();
    assert!(!app.colours_shown());
    app.colours_on = true;
    app.load_new(Net::new("another"));
    assert!(!app.colours_shown());

    let mut net = shop();
    net.arcs[1].colours.any = false;
    net.arcs[1].colours.of = [("red".into(), 2), ("blue".into(), 1)].into();
    net.transitions[0].by_colour = [("red".into(), ColourValues::default())].into();
    app.load_new(net.clone());
    assert!(app.colours_shown());
    app.colours_off();
    assert!(!app.colours_shown() && !app.net.knows_colours());
    assert_eq!(app.net.places[0].initial_tokens, 4);
    assert_eq!((app.net.arcs[0].weight, app.net.arcs[1].weight), (1, 4));
    assert!(app.net.transitions[0].by_colour.is_empty());
    assert!(app.net.validate(&app.registry).is_ok());
    // One step of undo brings everything back, the switch too.
    assert!(app.step_history(false));
    assert_eq!(app.net.places, net.places);
    assert!(app.colours_shown());
}

#[test]
fn every_colour_of_many_has_a_part_of_the_ring() {
    let dots = [1, u64::MAX, 40, 0].map(|tokens| Dot {
        color: None,
        tokens,
    });
    let shares = ring::shares(&dots);
    assert!((shares.iter().sum::<f32>() - 1.0).abs() < 1e-3);
    assert!(shares.iter().all(|&s| s >= 0.049));
    assert!(shares[1] > 0.7);
    // However many there are, the parts make one ring.
    let many = [dots[0]; 40];
    assert!((ring::shares(&many).iter().sum::<f32>() - 1.0).abs() < 1e-3);
}

#[test]
fn several_colours_are_those_of_the_list_and_all_are_needed() {
    let mut net = shop();
    let colours = net.colours.clone();
    set_of(&mut net.arcs[0], &Of::Several, &colours);
    let arc = &net.arcs[0];
    assert!(!arc.colours.any && arc.weight == 0);
    assert_eq!(
        arc.colours.of,
        [("red".into(), 1), ("blue".into(), 1)].into()
    );
    set_of(&mut net.arcs[1], &Of::Plain, &colours);

    let fires = |net: &Net| {
        let mut app = app(net.clone());
        app.set_mode(Mode::Play);
        app.fire(TransitionId(0));
        app.fired
    };
    assert_eq!(fires(&net), 1);
    net.places[0].coloured = [("red".into(), 5)].into();
    assert_eq!(fires(&net), 0, "a blue one is missing");
    // One of any colour besides a red one: the only red is not counted twice.
    net.arcs[0].weight = 1;
    net.arcs[0].colours.any = true;
    net.arcs[0].colours.of = [("red".into(), 1)].into();
    net.places[0].initial_tokens = 0;
    net.places[0].coloured = [("red".into(), 1)].into();
    assert_eq!(fires(&net), 0);
    net.places[0].coloured = [("red".into(), 2)].into();
    assert_eq!(fires(&net), 1);
}

#[test]
fn a_long_label_of_an_arc_goes_in_even_rows() {
    use super::placing::in_rows;
    assert_eq!(in_rows(&[10.0; 3], 5.0, 60.0), [3]);
    // Not four and one.
    assert_eq!(in_rows(&[10.0; 5], 5.0, 60.0), [3, 2]);
    assert_eq!(in_rows(&[10.0; 8], 5.0, 60.0), [4, 4]);
    // One too wide for any row has a row of its own.
    assert_eq!(in_rows(&[90.0, 10.0], 5.0, 60.0), [1, 1]);
}

#[test]
fn a_label_of_an_arc_keeps_clear_of_names_and_other_lines() {
    use super::placing::{Beside, Sizes, Taken, place};
    use eframe::egui::{Pos2, Rect};
    let beside = Beside {
        arc: 0,
        line: [Pos2::ZERO, Pos2::new(200.0, 0.0)],
        at: Pos2::new(100.0, 0.0),
        side: Vec2::Y,
    };
    let sizes = Sizes {
        widths: &[20.0; 6],
        apart: 5.0,
        row: 14.0,
        away: 10.0,
    };
    let mut taken = Taken::default();
    let (at, rows) = place(beside, sizes, &taken);
    assert_eq!((at, rows), (Pos2::new(100.0, 10.0), vec![6]));

    // The names of the nodes at both ends: between them, in narrower rows. On the other side
    // there is another arc.
    let name = |x: f32| Rect::from_center_size(Pos2::new(x, 22.0), Vec2::new(120.0, 16.0));
    taken.boxes = vec![name(0.0), name(200.0)];
    taken.lines = vec![(1, [Pos2::new(0.0, -8.0), Pos2::new(200.0, -8.0)])];
    let (at, rows) = place(beside, sizes, &taken);
    assert!(at.y > 0.0 && rows.len() > 1);
    let width = 25.0 * f32::from(u8::try_from(*rows.iter().max().unwrap()).unwrap()) - 5.0;
    assert!(at.x - width / 2.0 >= 60.0 && at.x + width / 2.0 <= 140.0);

    // With no room between the names, the other side if nothing is there.
    taken.boxes.push(name(100.0));
    taken.lines.clear();
    assert!(place(beside, sizes, &taken).0.y < 0.0);
}

#[test]
fn the_names_of_colours_are_beside_their_dots_for_print() {
    let mut net = shop();
    net.arcs[0].colours = petri_core::ArcColours {
        any: false,
        of: [("blue".to_owned(), 1), ("red".to_owned(), 2)].into(),
    };
    let parts = arc_parts(&net.arcs[0], &net.colours);
    assert!(parts.iter().all(|p| p.name().is_empty()));
    let named = with_names(parts, &net.arcs[0], &net.colours);
    let names: Vec<&str> = named.iter().map(super::drawing::Part::name).collect();
    assert_eq!(names, ["", "red", "blue"], "the plain ones have none");
    let app = app(net);
    let queue = app.tokens_named(PlaceId(0)).unwrap();
    assert_eq!(queue, "1 plain, 2 red, 1 blue");
    assert_eq!(app.tokens_named(PlaceId(1)), None);
}
