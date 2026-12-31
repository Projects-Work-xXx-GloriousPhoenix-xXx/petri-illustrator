//! Tests of [`super`].

use super::*;
use petri_core::{Delay, Symbol, TokenTime};

/// A queue whose server takes `mean`, a parameter, for clients that come every 1 on average.
pub(super) fn app() -> App {
    let mut app = App::default();
    let net = &mut app.net;
    net.symbols.push(Symbol {
        name: "mean".into(),
        value: 0.2,
    });
    let [ready, line, free, done] =
        [("Ready", 1), ("Line", 0), ("Free", 1), ("Done", 0)].map(|(n, k)| net.add_place(n, k));
    let (come, serve) = (
        net.add_transition("Come", 0),
        net.add_transition("Serve", 0),
    );
    net[come].delay = Delay::Exponential { mean: 1.0 };
    net[serve].delay = Delay::Exponential { mean: 0.2 };
    net[serve].symbols.delay = Some("mean".into());
    net.add_input(ready, come, 1, "standard");
    net.add_output(come, ready, 1);
    net.add_output(come, line, 1);
    net.add_input(line, serve, 1, "standard");
    net.add_input(free, serve, 1, "standard");
    net.add_output(serve, free, 1);
    net.add_output(serve, done, 1);
    net.token_times = vec![TokenTime::new(line, done)];
    app.set_mode(Mode::Simulate);
    app.sim.end = 2000.0;
    app
}

fn frame(app: &mut App) {
    let mut out = egui::Context::default().run_ui(egui::RawInput::default(), |ui| {
        app.series_button(ui);
        app.series_window(&ui.ctx().clone());
    });
    out.textures_delta.clear();
}

/// Sets the values of axis `i`: from, to and step.
pub(super) fn over(app: &mut App, i: usize, [from, to, step]: [f64; 3]) {
    let axis = &mut app.series.axes[i];
    (axis.from, axis.to, axis.step) = (from, to, step);
}

pub(super) fn finish(app: &mut App) {
    while app.series.job.is_some() || app.series.settling.is_some() {
        app.series.receive();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[test]
fn values_go_from_one_to_the_other_and_no_further() {
    assert_eq!(values(0.1, 0.4, 0.1, 200), [0.1, 0.2, 0.3, 0.4]);
    assert_eq!(values(1.0, 2.0, 0.3, 200), [1.0, 1.3, 1.6, 1.9]);
    assert_eq!(values(3.0, 1.0, 1.0, 200), [3.0, 2.0, 1.0]);
    assert_eq!(values(1.0, 2.0, 0.0, 200), [1.0]);
    assert_eq!(values(0.0, 1.0, 1e-6, 200).len(), 200);
}

#[test]
fn a_parameter_goes_through_its_values() {
    let mut app = app();
    app.series.open = true;
    app.series.axes = vec![Axis::of(&app.net, "mean")];
    over(&mut app, 0, [0.2, 0.6, 0.2]);
    app.series.columns = [
        (Kind::TokenTime, 0),
        (Kind::Busy, 1),
        (Kind::MeanTokens, 1),
        (Kind::MeanTokens, 2),
    ]
    .map(|(kind, of)| Quantity::new(kind, of))
    .to_vec();
    app.start_series();
    frame(&mut app);
    finish(&mut app);
    frame(&mut app);
    assert_eq!(app.series.problem, None);
    let results = app.series.results.as_ref().expect("the runs are over");
    let at: Vec<f64> = results.points.iter().map(|p| p.at[0]).collect();
    assert_eq!(at, [0.2, 0.4, 0.6]);
    for (i, mean) in at.iter().enumerate() {
        assert_eq!(results.points[i].count, 10);
        let load = results.estimates(app.series.columns[1])[i];
        assert!((load.mean - mean).abs() < 0.05, "{load:?}");
        let time = results.estimates(app.series.columns[0])[i];
        assert!((time.mean - mean / (1.0 - mean)).abs() < 0.3, "{time:?}");
    }
    let chart = |shown| results.chart(&app.series.columns, shown, 0).unwrap();
    assert_eq!(chart(1).y_name, "Mean firings in progress: Serve");
    // Two of a kind are in one chart, each with its name.
    let two = chart(3);
    assert_eq!((two.lines.len(), two.y_name.as_str()), (2, "Mean tokens"));
    assert_eq!(two.lines[1].name, "Free");
    // The model itself is as it was.
    assert_eq!(app.net.symbols[0].value, 0.2);
}

#[test]
fn a_value_that_does_not_fit_is_told_of() {
    let mut app = app();
    app.net.places[0].tokens_symbol = Some("mean".into());
    app.net.transitions[1].symbols.delay = None;
    app.series.axes = vec![Axis::of(&app.net, "mean")];
    app.start_series();
    assert!(app.series.job.is_none());
    let problem = app.series.problem.as_ref().unwrap();
    assert!(problem.starts_with("With mean = 0.2: "), "{problem}");
    // Without a parameter the net runs as it is.
    app.net.places[0].tokens_symbol = None;
    app.series.axes.clear();
    app.start_series();
    finish(&mut app);
    assert_eq!(app.series.results.as_ref().unwrap().points.len(), 1);
}

#[test]
fn what_a_net_has_can_be_told_by_colour() {
    let mut app = app();
    let net = &mut app.net;
    let plain = Quantity::new(Kind::MeanTokens, 1);
    assert!(!plain.may_be_of_a_colour(net));
    net.colours.push(petri_core::TokenColour {
        name: "red".into(),
        color: petri_core::Rgb([255, 0, 0]),
    });
    // The red one comes and is served like the others.
    net.places[1].coloured.insert("red".into(), 1);
    for arc in &mut net.arcs {
        arc.colours.any = [arc.place.0, arc.transition.0] == [1, 1] || arc.place.0 == 3;
    }
    app.series.runs = 3;
    app.start_series();
    finish(&mut app);
    assert_eq!(app.series.problem, None);
    let results = app.series.results.as_ref().unwrap();
    let of = |kind, of, colour| {
        let quantity = Quantity {
            colour,
            ..Quantity::new(kind, of)
        };
        assert!(quantity.exists(&results.net));
        results.estimates(quantity)[0]
    };
    assert_eq!(of(Kind::MostTokens, 3, Some(1)).mean, 1.0);
    assert_eq!(of(Kind::Ended, 1, Some(1)).mean, 1.0);
    // Nothing is told of the colours of a transition that takes only plain tokens.
    assert_eq!(of(Kind::Ended, 0, Some(1)).runs, 0);
    let [all, plain, red] = [None, Some(0), Some(1)].map(|k| of(Kind::TokenTime, 0, k).mean);
    assert!(
        red > 0.0 && (all - plain).abs() < 0.01,
        "{all} {plain} {red}"
    );
    let [least, most] = [Kind::ShortestTime, Kind::LongestTime].map(|k| of(k, 0, None).mean);
    assert!(least < all && all < most);
    // The line is empty as often as in the theory, but for the start.
    let load = 0.2_f64;
    let empty = of(Kind::Empty, 1, None).mean;
    assert!((empty - (1.0 - load * load)).abs() < 0.02, "{empty}");
    let name = Quantity {
        colour: Some(1),
        ..Quantity::new(Kind::Empty, 1)
    }
    .name(&results.net);
    assert_eq!(name, "Line, red");
}

#[test]
fn the_times_of_all_runs_have_a_distribution_with_its_law() {
    let mut app = app();
    app.series.open = true;
    app.series.axes = vec![Axis::of(&app.net, "mean")];
    over(&mut app, 0, [0.2, 0.5, 0.3]);
    app.series.columns = vec![Quantity::new(Kind::TokenTime, 0)];
    app.start_series();
    finish(&mut app);
    let results = app.series.results().unwrap();
    for (value, mean) in [(0, 0.25), (1, 1.0)] {
        let times = results.times(value, 0, None);
        assert!(times.count() > 15_000);
        assert!((times.summary().mean - mean).abs() < 0.1 * mean);
        // The time in such a queue is exponential.
        let law = petri_sim::fit(times.values())[0].law.clone();
        let fits = match law {
            petri_sim::Law::Delay(Delay::Exponential { .. }) => true,
            petri_sim::Law::Gamma { shape, .. } => (shape - 1.0).abs() < 0.05,
            _ => false,
        };
        assert!(fits, "{law:?}");
    }
    app.distribution = Some(Distribution::of_series(1, 0, None));
    let ctx = egui::Context::default();
    for _ in 0..2 {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.series_window(&ui.ctx().clone());
            app.distribution_window(&ui.ctx().clone());
        });
        out.textures_delta.clear();
    }
    assert!(app.distribution.is_some());
}

/// Two servers one after another, which take `a` and `b`, each with `n` places.
fn shared() -> App {
    let mut app = App::default();
    let net = &mut app.net;
    for (name, value) in [("a", 0.2), ("b", 0.2), ("n", 1.0)] {
        net.symbols.push(Symbol {
            name: name.into(),
            value,
        });
    }
    let [ready, first, second, done] = [1, 0, 0, 0].map(|k| net.add_place("", k));
    let come = net.add_transition("Come", 0);
    net[come].delay = Delay::Exponential { mean: 1.0 };
    net.add_input(ready, come, 1, "standard");
    net.add_output(come, ready, 1);
    net.add_output(come, first, 1);
    for (from, to, name) in [(first, second, "a"), (second, done, "b")] {
        let serve = net.add_transition(name, 0);
        net[serve].delay = Delay::Exponential { mean: 0.2 };
        net[serve].symbols.delay = Some(name.into());
        let free = net.add_place("Free", 1);
        net.places[free.0 as usize].tokens_symbol = Some("n".into());
        net.add_input(from, serve, 1, "standard");
        net.add_input(free, serve, 1, "standard");
        net.add_output(serve, free, 1);
        net.add_output(serve, to, 1);
    }
    net.token_times = vec![TokenTime::new(first, done)];
    app.set_mode(Mode::Simulate);
    app.sim.end = 500.0;
    app.series.columns = vec![Quantity::new(Kind::TokenTime, 0)];
    app
}

#[test]
fn the_least_is_looked_for_nearer_and_nearer() {
    let mut app = shared();
    app.series.open = true;
    app.series.axes = ["a", "b"].map(|name| Axis::of(&app.net, name)).to_vec();
    over(&mut app, 0, [0.2, 0.6, 0.2]);
    over(&mut app, 1, [0.2, 0.6, 0.2]);
    app.series.wanted.greatest = Some(false);
    (app.series.wanted.rounds, app.series.wanted.runs) = (2, 12);
    app.start_series();
    frame(&mut app);
    finish(&mut app);
    frame(&mut app);
    assert_eq!(app.series.problem, None);
    let results = app.series.results().unwrap();
    let found = results.found.expect("there is a least");
    let best = &results.points[found.best];
    // The faster both are, the better, as far as the values go.
    assert_eq!((best.at.as_slice(), best.round), (&[0.2, 0.2][..], 2));
    assert_eq!(best.steps, [0.05, 0.05]);
    assert_eq!(best.count, 12);
    assert!(found.edge);
    let text = results.found_text().unwrap();
    assert!(
        text.contains("with a = 0.2, b = 0.2.") && text.contains("end of the values"),
        "{text}"
    );
    // The grid, less what was run again nearer, and what is nearer: none outside, none twice.
    let at: Vec<&Vec<f64>> = results.points.iter().map(|p| &p.at).collect();
    for (i, a) in at.iter().enumerate() {
        assert!(a.iter().all(|v| (0.2..=0.6).contains(v)), "{a:?}");
        assert!(!at[..i].contains(a), "{a:?} twice");
    }
    let chart = results.chart(&app.series.columns, 0, 0).unwrap();
    // Those run again nearer have a cell of each size: the map has no holes.
    // A click on a cell is of its point.
    for i in 0..results.points.len() {
        let at = results.place_of(i, 0).unwrap();
        assert!(chart.cells.iter().any(|c| c.at == at));
        assert_eq!(results.point_at(at, 0), Some(i));
    }
    let areas: usize = results.points.iter().map(|p| p.areas.len()).sum();
    assert!(areas > results.points.len());
    assert_eq!(chart.cells.len(), areas);
    assert!(chart.cells.is_sorted_by(|a, b| a.half[0] >= b.half[0]));
    assert_eq!(chart.cells.iter().filter(|c| c.best).count(), 1);
}

/// Clients go to one of two equal servers, to the first with a chance of `a` against a half: they
/// take the least time where both get as many.
#[test]
fn a_least_value_between_those_of_the_grid_is_found() {
    let mut app = App::default();
    let net = &mut app.net;
    net.symbols.push(Symbol {
        name: "a".into(),
        value: 0.5,
    });
    let [ready, come_in, done] = [1, 0, 0].map(|k| net.add_place("", k));
    let come = net.add_transition("Come", 0);
    net[come].delay = Delay::Exponential { mean: 1.0 };
    net.add_input(ready, come, 1, "standard");
    net.add_output(come, ready, 1);
    net.add_output(come, come_in, 1);
    for i in 0..2 {
        let [line, free] = [0, 1].map(|k| net.add_place("", k));
        let (go, serve) = (net.add_transition("", 0), net.add_transition("", 0));
        net[go].probability = 0.5;
        if i == 0 {
            net[go].symbols.probability = Some("a".into());
        }
        net[serve].delay = Delay::Exponential { mean: 1.4 };
        net.add_input(come_in, go, 1, "standard");
        net.add_output(go, line, 1);
        net.add_input(line, serve, 1, "standard");
        net.add_input(free, serve, 1, "standard");
        net.add_output(serve, free, 1);
        net.add_output(serve, done, 1);
    }
    net.token_times = vec![TokenTime::new(come_in, done)];
    app.set_mode(Mode::Simulate);
    (app.sim.end, app.sim.warmup) = (3000.0, 100.0);
    app.series.columns = vec![Quantity::new(Kind::TokenTime, 0)];
    app.series.axes = vec![Axis::of(&app.net, "a")];
    over(&mut app, 0, [0.2, 1.0, 0.4]);
    app.series.wanted.greatest = Some(false);
    (app.series.wanted.rounds, app.series.wanted.runs) = (3, 60);
    app.start_series();
    finish(&mut app);
    assert_eq!(app.series.problem, None);
    let results = app.series.results().unwrap();
    let found = results.found.unwrap();
    let best = results.points[found.best].at[0];
    assert!((best - 0.5).abs() <= 0.1 + 1e-9, "{best}: {found:?}");
    assert!(!found.edge);
    // Each has half the clients: 1.4 / (1 - 0.7).
    let time = results.estimates(app.series.columns[0])[found.best].mean;
    assert!((time - 4.67).abs() < 0.3, "{time}");
}

#[test]
fn the_greatest_is_looked_for_too() {
    let mut app = shared();
    app.series.axes = vec![Axis::of(&app.net, "a")];
    over(&mut app, 0, [0.1, 0.9, 0.2]);
    app.series.columns = vec![Quantity::new(Kind::Busy, 1)];
    app.series.wanted.greatest = Some(true);
    app.start_series();
    finish(&mut app);
    let results = app.series.results().unwrap();
    let found = results.found.unwrap();
    assert_eq!(results.points[found.best].at, [0.9]);
    let busy = results.estimates(app.series.columns[0])[found.best].mean;
    assert!((busy - 0.9).abs() < 0.05, "{busy}");
    // It says of what, as the chart may show another quantity.
    let text = results.found_text().unwrap();
    let start = "Mean firings in progress: a. The greatest is 0.";
    assert!(text.starts_with(start), "{text}");
}

#[test]
fn what_is_counted_keeps_whole_values() {
    let mut app = shared();
    app.series.axes = ["n", "a", "b"]
        .map(|name| Axis::of(&app.net, name))
        .to_vec();
    over(&mut app, 0, [1.0, 5.0, 2.0]);
    over(&mut app, 1, [0.5, 0.7, 0.2]);
    over(&mut app, 2, [0.5, 0.5, 0.0]);
    app.series.runs = 4;
    app.series.wanted.greatest = Some(false);
    app.series.wanted.runs = 6;
    app.start_series();
    finish(&mut app);
    assert_eq!(app.series.problem, None);
    let results = app.series.results().unwrap();
    assert!(results.points.iter().all(|p| p.at[0].fract() == 0.0));
    assert!(results.points.iter().any(|p| p.at[1] == 0.55));
    // The third parameter has one value: one map.
    assert_eq!(results.slices(), [[0.5]]);
}

/// Work that comes every 1 on average to `n` desks, each with a line of its own copy: a desk
/// takes 0.8 for a client and gets the next one by itself.
#[test]
fn the_count_of_an_object_goes_through_its_values() {
    let mut app = app();
    let net = &mut app.net;
    let desk = net.add_object("Desk", 0);
    net[petri_core::PlaceId(2)].object = Some(desk);
    net[petri_core::TransitionId(1)].object = Some(desk);
    net[petri_core::TransitionId(1)].symbols.delay = None;
    net[petri_core::TransitionId(1)].delay = Delay::Exponential { mean: 0.8 };
    net[desk].count_symbol = Some("n".into());
    net.symbols.push(Symbol {
        name: "n".into(),
        value: 1.0,
    });
    app.series.axes = vec![Axis::of(&app.net, "n")];
    over(&mut app, 0, [1.0, 4.0, 1.0]);
    app.series.runs = 8;
    app.start_series();
    finish(&mut app);
    assert_eq!(app.series.problem, None);
    let results = app.series.results().unwrap();
    let all = Quantity::new(Kind::Busy, 1);
    let one = Quantity {
        one_copy: true,
        ..all
    };
    assert!(one.exists(&results.net) && !Quantity { of: 0, ..one }.exists(&results.net));
    assert_eq!(one.name(&results.net), "Desk.Serve, one copy");
    let desks = [1.0, 2.0, 3.0, 4.0];
    for ((n, all), one) in (desks.iter())
        .zip(results.estimates(all).iter())
        .zip(results.estimates(one).iter())
    {
        assert!((all.mean - 0.8).abs() < 0.05, "{n}: {all:?}");
        assert!((one.mean * n - all.mean).abs() < 1e-9, "{n}: {one:?}");
    }
    // The model keeps its own number of desks.
    assert_eq!(app.net[desk].count, 1);
}

#[test]
fn a_grid_too_large_is_refused() {
    let mut app = shared();
    app.series.axes = ["a", "b"].map(|name| Axis::of(&app.net, name)).to_vec();
    over(&mut app, 0, [0.0, 1.0, 0.01]);
    over(&mut app, 1, [0.0, 1.0, 0.01]);
    app.start_series();
    assert!(app.series.job.is_none());
    assert!(app.series.problem.as_ref().unwrap().starts_with("Too many"));
}

#[test]
fn the_warm_up_is_found_and_a_net_that_does_not_keep_up_is_told_of() {
    let mut app = app();
    app.series.open = true;
    app.series.columns = vec![Quantity::new(Kind::LongestTime, 0)];
    app.series.axes = vec![Axis::of(&app.net, "mean")];
    over(&mut app, 0, [0.2, 0.8, 0.2]);
    app.start_settling();
    frame(&mut app);
    finish(&mut app);
    frame(&mut app);
    let settled = app.series.settled.as_ref().expect("the runs are over");
    let at = settled.at().expect("it settles");
    assert!((0.0..=600.0).contains(&at), "{at}");
    let chart = settled.chart(0).unwrap();
    assert_eq!((chart.lines.len(), chart.mark), (2, Some(at)));
    // Clients come faster than they are served.
    over(&mut app, 0, [0.5, 1.5, 0.5]);
    app.start_settling();
    finish(&mut app);
    let (_, with) = app.series.settled.as_ref().unwrap().at().unwrap_err();
    assert_eq!(with, [1.5]);
    frame(&mut app);
}

#[test]
fn looking_nearer_ends_where_there_is_nothing_nearer() {
    let mut app = shared();
    app.sim.end = 20.0;
    app.series.open = true;
    app.series.runs = 2;
    app.series.axes = vec![Axis::of(&app.net, "n")];
    over(&mut app, 0, [1.0, 4.0, 1.0]);
    app.series.wanted.greatest = Some(false);
    (app.series.wanted.rounds, app.series.wanted.runs) = (100, 3);
    app.start_series();
    finish(&mut app);
    let results = app.series.results().unwrap();
    // Whole numbers next to one another: the grid is all there is, but its best is run again.
    assert_eq!(results.points.iter().map(|p| p.round).max(), Some(1));

    app.series.axes = vec![Axis::of(&app.net, "a")];
    over(&mut app, 0, [0.2, 0.4, 0.1]);
    app.start_series();
    finish(&mut app);
    let results = app.series.results().unwrap();
    let last = results.points.iter().map(|p| p.round).max().unwrap();
    assert!((20..30).contains(&last), "{last}");
}

#[test]
fn many_runs_are_allowed_with_a_word_about_the_memory() {
    let mut app = shared();
    app.series.axes = vec![Axis::of(&app.net, "a")];
    app.series.runs = 1000;
    assert_eq!(app.series.memory_text(&app.net), None);
    app.series.runs = 5_000_000;
    let text = app.series.memory_text(&app.net).unwrap();
    assert!(text.contains("GB"), "{text}");
}
