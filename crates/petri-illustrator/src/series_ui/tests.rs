//! Tests of [`super`].

use super::*;
use petri_core::{Delay, Symbol, TokenTime};

/// A queue whose server takes `mean`, a parameter, for clients that come every 1 on average.
fn app() -> App {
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

fn finish(app: &mut App) {
    while app.series.job.is_some() {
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
    app.series.choose(&app.net.clone(), "mean");
    (app.series.from, app.series.to, app.series.step) = (0.2, 0.6, 0.2);
    app.series.columns = [
        (Kind::TokenTime, 0),
        (Kind::Busy, 1),
        (Kind::MeanTokens, 1),
        (Kind::MeanTokens, 2),
    ]
    .map(|(kind, of)| Quantity { kind, of })
    .to_vec();
    app.start_series();
    frame(&mut app);
    finish(&mut app);
    frame(&mut app);
    assert_eq!(app.series.problem, None);
    let results = app.series.results.as_ref().expect("the runs are over");
    assert_eq!(results.values, [0.2, 0.4, 0.6]);
    for (mean, runs) in results.values.iter().zip(&results.outcomes) {
        assert_eq!(runs.len(), 10);
        let load = app.series.columns[1].estimate(runs);
        assert!((load.mean - mean).abs() < 0.05, "{load:?}");
        let time = app.series.columns[0].estimate(runs);
        assert!((time.mean - mean / (1.0 - mean)).abs() < 0.3, "{time:?}");
    }
    let chart = |shown| results.chart(&app.series.columns, shown).unwrap();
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
    app.series.choose(&app.net.clone(), "mean");
    app.start_series();
    assert!(app.series.job.is_none());
    let problem = app.series.problem.as_ref().unwrap();
    assert!(problem.starts_with("With mean = 0.2: "), "{problem}");
    // Without a parameter the net runs as it is.
    app.net.places[0].tokens_symbol = None;
    app.series.parameter = None;
    app.start_series();
    finish(&mut app);
    assert_eq!(app.series.results.as_ref().unwrap().outcomes.len(), 1);
}
