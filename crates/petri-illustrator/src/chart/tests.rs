//! Tests of the charts.

use super::*;

#[test]
fn marks_are_round_and_ranges_end_at_them() {
    assert_eq!(steps([0.0, 10.0], 5.0), (0.0, 2.0));
    assert_eq!(steps([3.0, 97.0], 5.0), (20.0, 20.0));
    assert_eq!(rounded([0.0, 9.3], 5.0), [0.0, 10.0]);
    let [a, b] = rounded([4.0, 4.0], 5.0);
    assert!(a < 4.0 && 4.0 < b, "one value has room around it");
    let texts = [0.0, 1234.6, 12.5, 0.012_345, -3.0, 1e-7].map(short);
    assert_eq!(texts, ["0", "1235", "12.5", "0.01235", "-3", "1.00e-7"]);
}

#[test]
fn an_error_says_how_many_digits_are_true() {
    assert_eq!(within(8.623, 1.846), "8.6 ± 1.8");
    assert_eq!(within(0.252_61, 0.004_463), "0.2526 ± 0.0045");
    assert_eq!(within(1204.4, 37.2), "1204 ± 37");
    assert_eq!(within(5.0, 0.0), "5");
}

#[test]
fn a_picture_has_the_values_and_their_errors() {
    let chart = Chart {
        x_name: "n".into(),
        y_name: "Queue".into(),
        lines: vec![Line {
            points: vec![[1.0, 4.0], [2.0, 2.5], [3.0, 2.0]],
            errors: vec![0.5, 0.2, 0.0],
            marks: true,
            ..Line::default()
        }],
        ..Chart::default()
    };
    let ctx = egui::Context::default();
    let mut svg = String::new();
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let picture = chart.picture(ui.ctx(), "c").expect("something is drawn");
        svg = picture.svg(Some(Color32::WHITE));
    });
    out.textures_delta.clear();
    assert_eq!(svg.matches("<circle").count(), 3);
    assert!(svg.contains(">Queue<") && svg.contains(">2.5<"), "{svg}");
    let (at, told) = chart.told(2.2).expect("a point is near");
    assert_eq!((at, told), (2.0, vec!["n = 2".into(), "2.5 ± 0.2".into()]));
}

/// Clicks in the middle of `chart`, 400 by 300, after `move_by`; what it says.
fn click(chart: &mut Chart, move_by: Vec2) -> Option<[f64; 2]> {
    let ctx = egui::Context::default();
    let mut found = None;
    let mut at = Pos2::ZERO;
    for step in 0..4 {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        let events = match step {
            0 => vec![],
            1 => vec![egui::Event::PointerMoved(at)],
            2 => vec![button(true)],
            _ => vec![button(false)],
        };
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            at = ui.cursor().min + Vec2::new(200.0, 150.0) + move_by;
            found = found.or(chart.ui(ui, Vec2::new(400.0, 300.0)));
        });
        out.textures_delta.clear();
    }
    found
}

#[test]
fn a_click_tells_the_point_under_it() {
    let cell = |x: f64, half: f64| Cell {
        at: [x, 1.0],
        half: [half, half],
        value: x,
        error: 0.0,
        best: false,
    };
    // The small one lies over the edge of the first large one.
    let mut map = Chart {
        cells: vec![cell(1.0, 0.5), cell(2.0, 0.5), cell(1.25, 0.125)],
        picks: true,
        picked: Some([2.0, 1.0]),
        ..Chart::default()
    };
    assert_eq!(click(&mut map, Vec2::new(60.0, 0.0)), Some([2.0, 1.0]));
    assert_eq!(click(&mut map, Vec2::new(-35.0, 0.0)), Some([1.25, 1.0]));
    map.picks = false;
    assert_eq!(click(&mut map, Vec2::new(60.0, 0.0)), None);

    let mut lines = Chart {
        lines: vec![Line {
            marks: true,
            points: vec![[1.0, 5.0], [2.0, 6.0], [3.0, 7.0]],
            ..Line::default()
        }],
        picks: true,
        picked: Some([1.0, 0.0]),
        ..Chart::default()
    };
    assert_eq!(click(&mut lines, Vec2::new(150.0, 0.0)), Some([3.0, 0.0]));
}

#[test]
fn the_wheel_zooms_a_map_and_a_drag_moves_it() {
    let cell = |x: f64, y: f64| Cell {
        at: [x, y],
        half: [0.5, 0.5],
        value: x + y,
        error: 0.0,
        best: false,
    };
    let mut map = Chart {
        cells: vec![
            cell(1.0, 1.0),
            cell(2.0, 1.0),
            cell(1.0, 2.0),
            cell(2.0, 2.0),
        ],
        picks: true,
        ..Chart::default()
    };
    let ctx = egui::Context::default();
    let mut at = Pos2::ZERO;
    // What is left of the scroll for the window around.
    let mut left = 0.0;
    let mut pass = |map: &mut Chart, events: &dyn Fn(Pos2) -> Vec<egui::Event>| {
        let input = egui::RawInput {
            events: events(at),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            at = ui.cursor().min + Vec2::new(200.0, 150.0);
            map.ui(ui, Vec2::new(400.0, 300.0));
            left = ui.input(|i| i.smooth_scroll_delta.y);
        });
        out.textures_delta.clear();
        left
    };
    let wheel = |y: f32| {
        move |_: Pos2| {
            vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: Vec2::new(0.0, y),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: egui::Modifiers::default(),
            }]
        }
    };
    pass(&mut map, &|_| vec![]);
    pass(&mut map, &|at| vec![egui::Event::PointerMoved(at)]);
    // Back from the whole map: the window scrolls.
    let mut passed = pass(&mut map, &wheel(-60.0));
    for _ in 0..30 {
        passed += pass(&mut map, &|_| vec![]);
    }
    assert!(passed < 0.0 && map.view.is_none());
    let mut passed = pass(&mut map, &wheel(100.0));
    for _ in 0..30 {
        passed += pass(&mut map, &|_| vec![]);
    }
    assert!(passed.abs() < 1e-3, "{passed}");
    let near = map.view.expect("it is zoomed");
    assert!(near.x[1] - near.x[0] < 1.5 && near.x[0] > 0.5 && near.x[1] < 2.5);
    let button = |pos: Pos2, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    pass(&mut map, &|at| vec![button(at, true)]);
    for by in [15.0, 30.0] {
        pass(&mut map, &|at| {
            vec![egui::Event::PointerMoved(at + Vec2::new(by, 0.0))]
        });
    }
    let moved = map.view.unwrap();
    assert!(moved.x[0] < near.x[0], "{moved:?} after {near:?}");
    assert_eq!(moved.y, near.y);
}
