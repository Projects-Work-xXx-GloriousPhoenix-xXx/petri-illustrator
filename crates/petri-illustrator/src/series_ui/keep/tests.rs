//! Tests of [`super`].

use super::super::tests::{app, finish, over};
use super::*;
use crate::series_ui::{Axis, Kind, Quantity};

/// A series of the queue, with red clients too, over two values.
fn ran() -> App {
    let mut app = app();
    let net = &mut app.net;
    net.colours.push(petri_core::TokenColour {
        name: "red".into(),
        color: petri_core::Rgb([255, 0, 0]),
    });
    net.places[1].coloured.insert("red".into(), 1);
    for arc in &mut net.arcs {
        arc.colours.any = [arc.place.0, arc.transition.0] == [1, 1] || arc.place.0 == 3;
    }
    app.series.axes = vec![Axis::of(&app.net, "mean")];
    over(&mut app, 0, [0.1, 0.3, 0.1]);
    app.series.columns = vec![Quantity::new(Kind::TokenTime, 0)];
    app.series.wanted.greatest = Some(false);
    (app.series.runs, app.series.wanted.rounds) = (3, 1);
    (app.sim.warmup, app.sim.seed) = (10.0, 7);
    app.start_series();
    finish(&mut app);
    assert_eq!(app.series.problem, None);
    app
}

/// All that is shown of the results.
fn told(results: &Results) -> String {
    let times: Vec<_> = (0..results.points.len())
        .flat_map(|i| [None, Some(0), Some(1)].map(|k| results.times(i, 0, k).summary()))
        .collect();
    let points: Vec<_> = (results.points.iter())
        .map(|p| (&p.at, &p.steps, &p.areas, p.round, p.count))
        .collect();
    let best = results.found.unwrap().best;
    format!(
        "{:?} {:?} {:?} {:?} {:?} {times:?} {:?} {:?}",
        results.parameters,
        results.goal,
        results.found,
        results.setup,
        results.known(),
        points,
        results.times(best, 0, None).values()
    )
}

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("petri-runs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn read(app: &mut App) {
    while app.series.reading.is_some() {
        app.receive_kept();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

#[test]
fn results_are_read_as_they_were_written() {
    let app = ran();
    let results = app.series.results().unwrap();
    let all = file::write(results).unwrap();
    let again = file::read(&all).unwrap();
    assert_eq!(again.net, results.net);
    assert!(told(&again) == told(results));
    assert!(results.points.iter().all(|p| p.runs.is_empty()));
    // What is not such a file, or a part of one, is told of and no more.
    for part in [&b"PK"[..], &[], &all[..all.len() / 2]] {
        assert!(file::read(part).is_err());
    }
}

#[test]
fn many_times_are_thinned_but_those_of_the_best_point() {
    let mut app = app();
    app.sim.end = 15_000.0;
    app.series.axes = vec![Axis::of(&app.net, "mean")];
    over(&mut app, 0, [0.1, 0.2, 0.1]);
    app.series.columns = vec![Quantity::new(Kind::TokenTime, 0)];
    app.series.wanted.greatest = Some(false);
    (app.series.runs, app.series.wanted.rounds) = (1, 0);
    app.start_series();
    finish(&mut app);
    let results = app.series.results().unwrap();
    let again = file::read(&file::write(results).unwrap()).unwrap();
    let kept = |of: &Results, i| of.times(i, 0, None).values().len();
    assert!(kept(results, 1) > 10_000);
    assert_eq!(again.found.unwrap().best, 0);
    assert_eq!(
        [kept(&again, 0), kept(&again, 1)],
        [kept(results, 0), 10_000]
    );
    let of = |r: &Results| r.times(1, 0, None).summary();
    assert_eq!(of(&again), of(results));
}

#[test]
fn the_last_results_come_back_with_the_net() {
    let folder = folder("back");
    let net = folder.join("queue.pnml");
    let mut app = ran();
    app.keep_runs_in(folder.join("runs"));
    // Not saved yet: there is nothing to keep them with.
    app.keep_runs();
    assert!(app.keeping.writing.is_none());
    app.save_file(net.clone()).unwrap();
    let was = told(app.series.results().unwrap());
    app.finish_keeping();

    let mut next = App::default();
    next.keep_runs_in(folder.join("runs"));
    next.open_file(net.clone()).unwrap();
    // What is measured is not asked to be saved with the net.
    next.net.token_times.clear();
    read(&mut next);
    assert!(told(next.series.results().unwrap()) == was);
    assert_eq!(next.series.columns, app.series.columns);
    assert_eq!(next.series.axes, app.series.axes);
    assert_eq!(next.net.token_times, app.net.token_times);
    let sim = &next.sim;
    assert_eq!((sim.end, sim.warmup, sim.seed), (2000.0, 10.0, 7));

    // Moved, it is the same model; with another delay it is not.
    assert!(!next.changed_since_runs());
    next.net.places[0].position = [500.0, 20.0];
    next.net.symbols[0].value = 0.25;
    assert!(!next.changed_since_runs());
    next.net.transitions[0].delay = petri_core::Delay::Exponential { mean: 2.0 };
    assert!(next.changed_since_runs());

    // Under another name it has them too.
    let copy = folder.join("copy.pnml");
    next.save_file(copy.clone()).unwrap();
    next.finish_keeping();
    next.open_file(copy).unwrap();
    read(&mut next);
    assert!(next.series.results().is_some());
    // With other nodes they are offered with their own net.
    next.net.add_place("New", 0);
    next.save_file(net.clone()).unwrap();
    next.open_file(net).unwrap();
    read(&mut next);
    assert!(next.series.results().is_none() && next.series.other.is_some());
    next.open_net_of_runs();
    assert_eq!(next.net.places.len(), 4);
    assert!(told(next.series.results().unwrap()) == was);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_file_of_results_is_opened_in_the_window() {
    let folder = folder("file");
    let at = folder.join("one.runs");
    let mut app = ran();
    std::fs::write(&at, file::write(app.series.results().unwrap()).unwrap()).unwrap();
    app.series.results = None;
    app.read_runs(at.clone());
    read(&mut app);
    assert!(app.series.results().is_some() && !app.series.to_keep);
    std::fs::write(&at, "no").unwrap();
    app.read_runs(at);
    read(&mut app);
    let problem = app.series.problem.as_deref();
    assert_eq!(problem, Some("This is not a file of results of a series"));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_oldest_results_go_when_there_are_too_many() {
    let folder = folder("tidy");
    let at = ["a", "b", "c"].map(|n| folder.join(format!("{n}.runs")));
    for (i, at) in at.iter().enumerate() {
        std::fs::write(at, [0; 100]).unwrap();
        let when = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(i as u64);
        (std::fs::File::options().write(true).open(at).unwrap())
            .set_modified(when)
            .unwrap();
    }
    // The one just written stays, though it is the oldest by its time.
    tidy(&folder, &at[0], 200);
    assert_eq!(at.each_ref().map(|at| at.exists()), [true, false, true]);
    std::fs::remove_dir_all(folder).unwrap();
}
